//! Standalone dynamic AABB tree for broad-phase spatial queries.

use core::ffi::c_void;
use core::fmt;
use core::num::NonZeroU64;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicU64, Ordering};
use std::collections::HashMap;

use boxdd_sys::ffi;

pub use crate::collision::RayCastInput as TreeRayCastInput;
pub use crate::query::TreeStats;

use crate::core::callback_guard::SyncPanicSlot;
use crate::core::global::{ensure_runtime_initialized, huge_length};
use crate::{Aabb, Vec2};

static NEXT_PROXY_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn valid_tree_capacity(capacity: i32) -> bool {
    // Box2D stores two 32-byte nodes per proxy and uses 30-bit node indices.
    let max_capacity = (isize::MAX as usize / 64).min((1 << 29) - 1);
    capacity as usize <= max_capacity
}

fn valid_proxy_bounds(aabb: Aabb) -> bool {
    let span = aabb.upper - aabb.lower;
    aabb.is_valid() && span.x.max(span.y) < huge_length()
}

/// A proxy handle valid until that proxy is destroyed. Tree rebuilds preserve handles.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TreeProxyId(NonZeroU64);

/// Sweep an AABB from its starting bounds along a translation in the tree's frame.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TreeBoxCastInput {
    pub aabb: Aabb,
    pub translation: Vec2,
    pub max_fraction: f32,
}

impl TreeBoxCastInput {
    #[must_use]
    pub fn new(aabb: Aabb, translation: impl Into<Vec2>) -> Self {
        Self {
            aabb,
            translation: translation.into(),
            max_fraction: 1.0,
        }
    }

    #[must_use]
    pub const fn max_fraction(mut self, max_fraction: f32) -> Self {
        self.max_fraction = max_fraction;
        self
    }
}

/// Controls traversal after a broad-phase cast reports a candidate.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TreeCastControl {
    Ignore,
    Terminate,
    /// Shorten the sweep to a fraction of the original translation.
    Clip(f32),
    Continue,
}

impl TreeCastControl {
    fn into_raw(self, max_fraction: f32) -> f32 {
        match self {
            // Negative results keep the current maxFraction, including a zero-length cast.
            Self::Ignore | Self::Continue => -1.0,
            Self::Terminate => 0.0,
            Self::Clip(fraction) if fraction.is_finite() => fraction.clamp(0.0, max_fraction),
            Self::Clip(_) => -1.0,
        }
    }
}

/// Owns an independent Box2D dynamic tree. Coordinates are `f32` in the tree's frame.
/// A tree can be transferred between threads and accessed from one thread at a time.
pub struct DynamicTree {
    raw: NonNull<ffi::b2DynamicTree>,
    slots: HashMap<TreeProxyId, i32>,
    ids: Vec<Option<TreeProxyId>>,
    needs_rebuild: bool,
}

// SAFETY: The native allocation is exclusively owned and has no thread affinity or callbacks
// that outlive a call. NonNull keeps DynamicTree !Sync.
unsafe impl Send for DynamicTree {}

impl fmt::Debug for DynamicTree {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DynamicTree")
            .field("proxy_count", &self.proxy_count())
            .finish()
    }
}

impl DynamicTree {
    /// Create an empty tree with an initial proxy capacity hint.
    #[must_use]
    pub fn new(proxy_capacity: i32) -> Self {
        ensure_runtime_initialized();
        assert!(
            valid_tree_capacity(proxy_capacity),
            "invalid proxy capacity"
        );
        let raw = unsafe { ffi::b2CreateDynamicTree(proxy_capacity) };
        Self {
            raw: NonNull::new(raw).expect("Box2D allocates a dynamic tree"),
            slots: HashMap::new(),
            ids: Vec::new(),
            needs_rebuild: false,
        }
    }

    /// Return whether `proxy` currently belongs to this tree.
    #[must_use]
    pub fn is_valid(&self, proxy: TreeProxyId) -> bool {
        self.slots.contains_key(&proxy)
    }

    /// Insert a proxy with the given bounds, category bits, and application data.
    pub fn create_proxy(&mut self, aabb: Aabb, category_bits: u64, user_data: u64) -> TreeProxyId {
        assert!(valid_proxy_bounds(aabb), "invalid proxy bounds");
        let raw = NEXT_PROXY_ID
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .expect("tree proxy ID space exhausted");
        let id = TreeProxyId(NonZeroU64::new(raw).expect("tree proxy IDs start at one"));
        self.insert_proxy(id, aabb, category_bits, user_data);
        self.needs_rebuild = true;
        id
    }

    fn insert_proxy(&mut self, id: TreeProxyId, bounds: Aabb, category_bits: u64, user_data: u64) {
        let slot = unsafe {
            ffi::b2CreateTreeProxy(self.raw.as_ptr(), bounds.into(), category_bits, user_data)
        };
        if slot as usize >= self.ids.len() {
            self.ids.resize(slot as usize + 1, None);
        }
        self.ids[slot as usize] = Some(id);
        self.slots.insert(id, slot);
    }

    fn slot(&self, proxy: TreeProxyId) -> i32 {
        *self
            .slots
            .get(&proxy)
            .expect("proxy must be live in this tree")
    }

    /// Remove a proxy and invalidate its handle.
    pub fn destroy_proxy(&mut self, proxy: TreeProxyId) {
        let slot = self
            .slots
            .remove(&proxy)
            .expect("proxy must be live in this tree");
        unsafe { ffi::b2DestroyTreeProxy(self.raw.as_ptr(), slot) };
        self.ids[slot as usize] = None;
        self.needs_rebuild = true;
    }

    /// Replace a proxy's bounds, reinserting the leaf in the tree.
    pub fn move_proxy(&mut self, proxy: TreeProxyId, aabb: Aabb) {
        assert!(valid_proxy_bounds(aabb), "invalid proxy bounds");
        unsafe { ffi::b2DynamicTree_MoveProxy(self.raw.as_ptr(), self.slot(proxy), aabb.into()) };
        self.needs_rebuild = true;
    }

    /// Grow a proxy so its bounds include both the original bounds and `aabb`.
    pub fn enlarge_proxy(&mut self, proxy: TreeProxyId, aabb: Aabb) {
        assert!(valid_proxy_bounds(aabb), "invalid proxy bounds");
        let old = self.bounds(proxy);
        let enlarged = old.union(aabb);
        if enlarged != old {
            self.move_proxy(proxy, enlarged);
        }
    }

    /// Change the bits considered by filtered overlaps and casts.
    pub fn set_category_bits(&mut self, proxy: TreeProxyId, category_bits: u64) {
        unsafe {
            ffi::b2DynamicTree_SetCategoryBits(self.raw.as_ptr(), self.slot(proxy), category_bits)
        };
    }

    #[must_use]
    pub fn category_bits(&self, proxy: TreeProxyId) -> u64 {
        unsafe { ffi::b2DynamicTree_GetCategoryBits(self.raw.as_ptr(), self.slot(proxy)) }
    }

    #[must_use]
    pub fn user_data(&self, proxy: TreeProxyId) -> u64 {
        unsafe { ffi::b2DynamicTree_GetUserData(self.raw.as_ptr(), self.slot(proxy)) }
    }

    #[must_use]
    pub fn bounds(&self, proxy: TreeProxyId) -> Aabb {
        unsafe { ffi::b2DynamicTree_GetProxyBounds(self.raw.as_ptr(), self.slot(proxy)) }.into()
    }

    /// Visit overlapping proxies that share bits with `mask_bits`. Return `false` to stop.
    pub fn overlap_aabb<F: FnMut(TreeProxyId, u64) -> bool>(
        &self,
        aabb: Aabb,
        mask_bits: u64,
        callback: F,
    ) -> TreeStats {
        assert!(aabb.is_valid(), "invalid overlap AABB");
        let mut context = TreeCallback::new(&self.ids, callback);
        let stats = unsafe {
            ffi::b2DynamicTree_OverlapAABB(
                self.raw.as_ptr(),
                aabb.into(),
                mask_bits,
                Some(overlap_callback::<F>),
                ptr::from_mut(&mut context).cast(),
            )
        };
        context.panic.resume_if_panicked();
        stats.into()
    }

    /// Visit all overlapping proxies regardless of their category bits. Return `false` to stop.
    pub fn overlap_aabb_unfiltered<F: FnMut(TreeProxyId, u64) -> bool>(
        &self,
        aabb: Aabb,
        callback: F,
    ) -> TreeStats {
        assert!(aabb.is_valid(), "invalid overlap AABB");
        let mut context = TreeCallback::new(&self.ids, callback);
        let stats = unsafe {
            ffi::b2DynamicTree_OverlapAABBAll(
                self.raw.as_ptr(),
                aabb.into(),
                Some(overlap_callback::<F>),
                ptr::from_mut(&mut context).cast(),
            )
        };
        context.panic.resume_if_panicked();
        stats.into()
    }

    /// Collect filtered overlaps, replacing the contents of `out`.
    pub fn overlap_aabb_into(
        &self,
        aabb: Aabb,
        mask_bits: u64,
        out: &mut Vec<(TreeProxyId, u64)>,
    ) -> TreeStats {
        out.clear();
        self.overlap_aabb(aabb, mask_bits, |id, data| {
            out.push((id, data));
            true
        })
    }

    /// Collect unfiltered overlaps, replacing the contents of `out`.
    pub fn overlap_aabb_unfiltered_into(
        &self,
        aabb: Aabb,
        out: &mut Vec<(TreeProxyId, u64)>,
    ) -> TreeStats {
        out.clear();
        self.overlap_aabb_unfiltered(aabb, |id, data| {
            out.push((id, data));
            true
        })
    }

    /// Visit candidates for a ray cast. The callback receives the currently clipped ray input.
    pub fn cast_ray<F: FnMut(TreeRayCastInput, TreeProxyId, u64) -> TreeCastControl>(
        &self,
        input: TreeRayCastInput,
        mask_bits: u64,
        callback: F,
    ) -> TreeStats {
        assert!(
            input.origin.is_finite()
                && input.translation.is_finite()
                && input.max_fraction.is_finite()
                && input.max_fraction >= 0.0
                && (input.origin + input.translation * input.max_fraction).is_finite(),
            "invalid tree ray input"
        );
        let input = input.into_raw();
        let mut context = TreeCallback::new(&self.ids, callback);
        let stats = unsafe {
            ffi::b2DynamicTree_CastRay(
                self.raw.as_ptr(),
                &input,
                mask_bits,
                Some(ray_callback::<F>),
                ptr::from_mut(&mut context).cast(),
            )
        };
        context.panic.resume_if_panicked();
        stats.into()
    }

    /// Visit candidates for a box sweep. The callback receives the currently clipped sweep input.
    pub fn cast_box<F: FnMut(TreeBoxCastInput, TreeProxyId, u64) -> TreeCastControl>(
        &self,
        input: TreeBoxCastInput,
        mask_bits: u64,
        callback: F,
    ) -> TreeStats {
        let shift = input.translation * input.max_fraction;
        let shifted = Aabb::new(input.aabb.lower + shift, input.aabb.upper + shift);
        assert!(
            input.aabb.is_valid()
                && valid_proxy_bounds(input.aabb)
                && input.translation.is_finite()
                && input.max_fraction.is_finite()
                && input.max_fraction >= 0.0
                && shift.is_finite()
                && valid_proxy_bounds(shifted),
            "invalid box cast input"
        );
        let input = ffi::b2BoxCastInput {
            box_: input.aabb.into(),
            translation: input.translation.into(),
            maxFraction: input.max_fraction,
        };
        let mut context = TreeCallback::new(&self.ids, callback);
        let stats = unsafe {
            ffi::b2DynamicTree_CastBox(
                self.raw.as_ptr(),
                &input,
                mask_bits,
                Some(box_callback::<F>),
                ptr::from_mut(&mut context).cast(),
            )
        };
        context.panic.resume_if_panicked();
        stats.into()
    }

    /// Collect ray cast candidates, replacing the contents of `out`.
    pub fn cast_ray_into(
        &self,
        input: TreeRayCastInput,
        mask_bits: u64,
        out: &mut Vec<(TreeProxyId, u64)>,
    ) -> TreeStats {
        out.clear();
        self.cast_ray(input, mask_bits, |_, id, data| {
            out.push((id, data));
            TreeCastControl::Continue
        })
    }

    /// Collect box sweep candidates, replacing the contents of `out`.
    pub fn cast_box_into(
        &self,
        input: TreeBoxCastInput,
        mask_bits: u64,
        out: &mut Vec<(TreeProxyId, u64)>,
    ) -> TreeStats {
        out.clear();
        self.cast_box(input, mask_bits, |_, id, data| {
            out.push((id, data));
            TreeCastControl::Continue
        })
    }

    #[must_use]
    pub fn height(&self) -> i32 {
        unsafe { ffi::b2DynamicTree_GetHeight(self.raw.as_ptr()) }
    }

    #[must_use]
    pub fn area_ratio(&self) -> f32 {
        unsafe { ffi::b2DynamicTree_GetAreaRatio(self.raw.as_ptr()) }
    }

    /// Return the combined proxy bounds. An empty tree returns a zero-sized box at the origin.
    #[must_use]
    pub fn root_bounds(&self) -> Aabb {
        unsafe { ffi::b2DynamicTree_GetRootBounds(self.raw.as_ptr()) }.into()
    }

    #[must_use]
    pub fn proxy_count(&self) -> i32 {
        unsafe { ffi::b2DynamicTree_GetProxyCount(self.raw.as_ptr()) }
    }

    /// Reinsert live proxies into a fresh tree, preserving handles, categories, and user data.
    /// Returns the number of proxies inserted. `full_build` also rebuilds an unchanged tree.
    pub fn rebuild(&mut self, full_build: bool) -> i32 {
        let count = self.proxy_count();
        if count == 0 || (!full_build && !self.needs_rebuild) {
            return 0;
        }

        // The public opaque-tree API has no rebuild operation. Insert in spatial order so the
        // new tree is independent of proxy movement history and HashMap iteration order.
        let root = self.root_bounds();
        let extent = root.upper - root.lower;
        let x_axis = extent.x >= extent.y;
        let mut proxies: Vec<_> = self.slots.keys().map(|&id| (id, self.bounds(id))).collect();
        proxies.sort_unstable_by(|(id_a, a), (id_b, b)| {
            let (a, b) = if x_axis {
                (a.lower.x, b.lower.x)
            } else {
                (a.lower.y, b.lower.y)
            };
            a.total_cmp(&b).then_with(|| id_a.0.cmp(&id_b.0))
        });
        let mut rebuilt = Self::new(count);
        for (id, bounds) in proxies {
            rebuilt.insert_proxy(id, bounds, self.category_bits(id), self.user_data(id));
        }
        *self = rebuilt;
        count
    }

    /// Return the bytes allocated by the native tree.
    #[must_use]
    pub fn byte_count(&self) -> usize {
        unsafe { ffi::b2DynamicTree_GetByteCount(self.raw.as_ptr()) }
    }

    /// Change the coordinate origin by subtracting `new_origin` from every proxy's bounds.
    pub fn shift_origin(&mut self, new_origin: impl Into<Vec2>) {
        let new_origin = new_origin.into();
        assert!(new_origin.is_finite(), "invalid tree origin shift");
        let slots = self
            .ids
            .iter()
            .enumerate()
            .filter_map(|(slot, id)| id.map(|_| slot as i32));
        let shifted = |slot| {
            let aabb =
                Aabb::from(unsafe { ffi::b2DynamicTree_GetProxyBounds(self.raw.as_ptr(), slot) });
            Aabb::new(aabb.lower - new_origin, aabb.upper - new_origin)
        };
        // Rounding after the shift can expand a leaf's span. Validate all leaves before moving any.
        assert!(
            slots.clone().all(|slot| valid_proxy_bounds(shifted(slot))),
            "invalid tree origin shift"
        );
        for slot in slots {
            unsafe { ffi::b2DynamicTree_MoveProxy(self.raw.as_ptr(), slot, shifted(slot).into()) };
        }
        self.needs_rebuild = true;
    }

    /// Run Box2D's tree invariant checks when the `validate` feature is enabled.
    pub fn validate(&self) {
        unsafe { ffi::b2DynamicTree_Validate(self.raw.as_ptr()) };
    }
}

impl Drop for DynamicTree {
    fn drop(&mut self) {
        unsafe { ffi::b2DestroyDynamicTree(self.raw.as_ptr()) };
    }
}

impl Default for DynamicTree {
    fn default() -> Self {
        Self::new(0)
    }
}

struct TreeCallback<'a, F> {
    ids: &'a [Option<TreeProxyId>],
    callback: F,
    panic: SyncPanicSlot,
}

impl<'a, F> TreeCallback<'a, F> {
    fn new(ids: &'a [Option<TreeProxyId>], callback: F) -> Self {
        Self {
            ids,
            callback,
            panic: SyncPanicSlot::default(),
        }
    }

    fn visit<R>(
        &mut self,
        slot: i32,
        fallback: R,
        call: impl FnOnce(&mut F, TreeProxyId) -> R,
    ) -> R {
        self.panic.catch(fallback, || {
            let id = self.ids[slot as usize].expect("Box2D visited a live tree proxy");
            call(&mut self.callback, id)
        })
    }
}

unsafe extern "C" fn overlap_callback<F: FnMut(TreeProxyId, u64) -> bool>(
    slot: i32,
    user_data: u64,
    context: *mut c_void,
) -> bool {
    // SAFETY: The query supplies the context for this synchronous callback.
    let context = unsafe { &mut *context.cast::<TreeCallback<'_, F>>() };
    context.visit(slot, false, |callback, id| callback(id, user_data))
}

unsafe extern "C" fn ray_callback<
    F: FnMut(TreeRayCastInput, TreeProxyId, u64) -> TreeCastControl,
>(
    input: *const ffi::b2RayCastInput,
    slot: i32,
    user_data: u64,
    context: *mut c_void,
) -> f32 {
    // SAFETY: Box2D provides the clipped input and the Rust context for this callback only.
    let context = unsafe { &mut *context.cast::<TreeCallback<'_, F>>() };
    context.visit(slot, 0.0, |callback, id| {
        let input = unsafe { &*input };
        callback(
            TreeRayCastInput {
                origin: input.origin.into(),
                translation: input.translation.into(),
                max_fraction: input.maxFraction,
            },
            id,
            user_data,
        )
        .into_raw(input.maxFraction)
    })
}

unsafe extern "C" fn box_callback<
    F: FnMut(TreeBoxCastInput, TreeProxyId, u64) -> TreeCastControl,
>(
    input: *const ffi::b2BoxCastInput,
    slot: i32,
    user_data: u64,
    context: *mut c_void,
) -> f32 {
    // SAFETY: Box2D provides the clipped input and the Rust context for this callback only.
    let context = unsafe { &mut *context.cast::<TreeCallback<'_, F>>() };
    context.visit(slot, 0.0, |callback, id| {
        let input = unsafe { &*input };
        callback(
            TreeBoxCastInput {
                aabb: input.box_.into(),
                translation: input.translation.into(),
                max_fraction: input.maxFraction,
            },
            id,
            user_data,
        )
        .into_raw(input.maxFraction)
    })
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};

    use super::*;

    static_assertions::assert_impl_all!(DynamicTree: Send);
    static_assertions::assert_not_impl_any!(DynamicTree: Sync);

    fn box_at(x: f32, y: f32) -> Aabb {
        Aabb::from_center_half_extents([x, y], [0.5, 0.5])
    }

    #[test]
    fn opaque_tree_preserves_proxy_identity_through_updates_and_rebuild() {
        let mut tree = DynamicTree::new(0);
        assert_eq!(tree.proxy_count(), 0);
        assert_eq!(tree.rebuild(true), 0);
        assert_eq!(tree.root_bounds(), Aabb::default());
        assert_eq!(tree.area_ratio(), 0.0);
        assert!(tree.byte_count() > 0);

        let first = tree.create_proxy(box_at(2.0, 1.0), 0b01, u64::MAX);
        let second = tree.create_proxy(box_at(6.0, 1.0), 0b10, 21);
        let removed = tree.create_proxy(box_at(8.0, 1.0), 0b10, 22);
        tree.destroy_proxy(removed);
        tree.set_category_bits(second, 0b100);
        assert_eq!(tree.category_bits(second), 0b100);
        assert_eq!(tree.user_data(first), u64::MAX);
        tree.move_proxy(first, box_at(3.0, 1.0));
        tree.enlarge_proxy(first, Aabb::new([3.0, 0.0], [4.0, 2.0]));
        assert_eq!(tree.bounds(first), Aabb::new([2.5, 0.0], [4.0, 2.0]));
        tree.enlarge_proxy(first, box_at(3.0, 1.0));
        assert_eq!(tree.bounds(first), Aabb::new([2.5, 0.0], [4.0, 2.0]));
        assert!(tree.height() > 0);
        assert!(tree.area_ratio() >= 0.0);
        assert_eq!(
            tree.root_bounds(),
            tree.bounds(first).union(tree.bounds(second))
        );

        assert_eq!(tree.rebuild(false), 2);
        assert_eq!(tree.rebuild(false), 0);
        assert_eq!(tree.rebuild(true), 2);
        tree.shift_origin((2.0, 1.0));
        assert_eq!(tree.bounds(first), Aabb::new([0.5, -1.0], [2.0, 1.0]));
        assert_eq!(tree.bounds(second), box_at(4.0, 0.0));
        assert_eq!(tree.user_data(second), 21);
        assert_eq!(tree.category_bits(second), 0b100);
        let mut hits = Vec::new();
        tree.overlap_aabb_into(box_at(4.0, 0.0), 0b100, &mut hits);
        assert_eq!(hits, [(second, 21)]);
        tree.validate();
        tree.destroy_proxy(first);
        tree.destroy_proxy(second);
        assert_eq!(tree.proxy_count(), 0);
        assert_eq!(tree.root_bounds(), Aabb::default());
    }

    #[test]
    fn stale_and_foreign_proxy_handles_cannot_address_native_slots() {
        let mut a = DynamicTree::new(1);
        let mut b = DynamicTree::new(1);
        let stale = a.create_proxy(box_at(0.0, 0.0), 1, 10);
        let foreign = b.create_proxy(box_at(0.0, 0.0), 1, 20);
        a.destroy_proxy(stale);
        let current = a.create_proxy(box_at(0.0, 0.0), 1, 30);
        for invalid in [stale, foreign] {
            assert!(catch_unwind(AssertUnwindSafe(|| a.destroy_proxy(invalid))).is_err());
            assert!(catch_unwind(AssertUnwindSafe(|| a.bounds(invalid))).is_err());
        }
        assert_eq!(a.user_data(current), 30);
        assert_eq!(b.user_data(foreign), 20);
    }

    #[test]
    fn overlaps_distinguish_filtered_and_unfiltered_queries() {
        let mut tree = DynamicTree::new(2);
        let first = tree.create_proxy(box_at(2.0, 0.0), 0b01, 7);
        let second = tree.create_proxy(box_at(4.0, 0.0), 0b10, 8);
        let zero = tree.create_proxy(box_at(6.0, 0.0), 0, 9);
        let aabb = Aabb::new([0.0, -1.0], [8.0, 1.0]);
        let mut out = Vec::with_capacity(4);
        let capacity = out.capacity();
        let stats = tree.overlap_aabb_into(aabb, 0b10, &mut out);
        assert_eq!(out, [(second, 8)]);
        assert_eq!(stats.leaf_visits, 1);
        assert!(stats.node_visits > 0);
        let stats = tree.overlap_aabb_unfiltered_into(aabb, &mut out);
        assert_eq!(stats.leaf_visits, 3);
        assert_eq!(out.len(), 3);
        assert!(
            out.contains(&(first, 7)) && out.contains(&(second, 8)) && out.contains(&(zero, 9))
        );
        assert_eq!(out.capacity(), capacity);
        let mut visits = 0;
        tree.overlap_aabb_unfiltered(aabb, |_, _| {
            visits += 1;
            false
        });
        assert_eq!(visits, 1);
    }

    #[test]
    fn tree_casts_report_clipped_inputs_and_apply_masks() {
        let mut tree = DynamicTree::new(2);
        let first = tree.create_proxy(box_at(2.0, 0.0), 0b01, 7);
        let second = tree.create_proxy(box_at(4.0, 0.0), 0b10, 8);
        let ray = TreeRayCastInput::new([0.0, 0.0], (10.0, 0.0)).max_fraction(0.75);
        let sweep = TreeBoxCastInput::new(box_at(0.0, 0.0), [10.0, 0.0]).max_fraction(0.75);
        let mut out = Vec::with_capacity(4);
        let capacity = out.capacity();
        let stats = tree.cast_ray_into(ray, 0b01, &mut out);
        assert_eq!(stats.leaf_visits, 1);
        assert_eq!(out, [(first, 7)]);
        let stats = tree.cast_box_into(sweep, 0b10, &mut out);
        assert_eq!(stats.leaf_visits, 1);
        assert_eq!(out, [(second, 8)]);
        assert_eq!(out.capacity(), capacity);

        let mut fractions = Vec::new();
        tree.cast_ray(ray, u64::MAX, |input, _, _| {
            assert_eq!(input.origin, ray.origin);
            assert_eq!(input.translation, ray.translation);
            fractions.push(input.max_fraction);
            TreeCastControl::Clip(0.6)
        });
        assert_eq!(fractions, [0.75, 0.6]);
        fractions.clear();
        tree.cast_box(sweep, u64::MAX, |input, _, _| {
            assert_eq!(input.aabb, sweep.aabb);
            assert_eq!(input.translation, sweep.translation);
            fractions.push(input.max_fraction);
            TreeCastControl::Clip(0.6)
        });
        assert_eq!(fractions, [0.75, 0.6]);
        let stats = tree.cast_ray(ray, u64::MAX, |_, _, _| TreeCastControl::Ignore);
        assert_eq!(stats.leaf_visits, 2);
        let stats = tree.cast_box(sweep, u64::MAX, |_, _, _| TreeCastControl::Terminate);
        assert_eq!(stats.leaf_visits, 1);
    }

    #[test]
    fn zero_fraction_casts_can_continue_past_the_first_candidate() {
        let aabb = box_at(0.0, 0.0);
        let mut tree = DynamicTree::new(2);
        let first = tree.create_proxy(aabb, 1, 10);
        let second = tree.create_proxy(aabb, 1, 20);
        let mut hits = Vec::new();

        let ray = TreeRayCastInput::new(Vec2::ZERO, Vec2::X).max_fraction(0.0);
        assert_eq!(tree.cast_ray_into(ray, 1, &mut hits).leaf_visits, 2);
        assert!(hits.contains(&(first, 10)) && hits.contains(&(second, 20)));

        let sweep = TreeBoxCastInput::new(aabb, Vec2::X).max_fraction(0.0);
        assert_eq!(tree.cast_box_into(sweep, 1, &mut hits).leaf_visits, 2);
        assert!(hits.contains(&(first, 10)) && hits.contains(&(second, 20)));
    }

    #[test]
    fn tree_callbacks_can_query_worlds_and_preserve_clip_limits() {
        use crate::{BodyDef, Circle, Position, QueryFilter, ShapeDef, World};

        let mut world = World::default();
        let body = world.create_body(BodyDef::static_body().position([2.0, 0.0]));
        let shape = world
            .create_circle_shape(body, ShapeDef::default(), Circle::unit(1.0))
            .unwrap();
        let mut tree = DynamicTree::default();
        let aabb = Aabb::new([1.0, -1.0], [3.0, 1.0]);
        let proxy = tree.create_proxy(aabb, 1, 42);
        assert!(tree.is_valid(proxy));
        for fraction in [f32::NAN, 100.0] {
            let mut visits = 0;
            tree.cast_ray(
                TreeRayCastInput::new(Vec2::ZERO, [6.0, 0.0]).max_fraction(0.5),
                1,
                |input, id, user_data| {
                    assert_eq!((input.max_fraction, id, user_data), (0.5, proxy, 42));
                    assert_eq!(
                        world
                            .cast_ray_closest(Position::ZERO, [6.0, 0.0], QueryFilter::all())
                            .unwrap()
                            .shape_id,
                        shape
                    );
                    assert!(world.is_body_valid(body));
                    visits += 1;
                    TreeCastControl::Clip(fraction)
                },
            );
            assert_eq!(visits, 1);
        }
        tree.destroy_proxy(proxy);
        assert!(!tree.is_valid(proxy));
    }

    #[test]
    fn box_cast_rejects_overflowing_motion_and_shifted_bounds() {
        let tree = DynamicTree::default();
        let at_limit = Aabb::new([f32::MAX, 0.0], [f32::MAX, 1.0]);
        for input in [
            TreeBoxCastInput::new(box_at(0.0, 0.0), [f32::MAX, 0.0]).max_fraction(2.0),
            TreeBoxCastInput::new(at_limit, [f32::MAX, 0.0]),
        ] {
            assert!(
                catch_unwind(AssertUnwindSafe(|| {
                    tree.cast_box(input, 1, |_, _, _| unreachable!())
                }))
                .is_err()
            );
        }
    }

    #[test]
    fn tree_callbacks_resume_panics_and_leave_the_tree_usable() {
        let mut tree = DynamicTree::new(1);
        let aabb = box_at(0.0, 0.0);
        let proxy = tree.create_proxy(aabb, 1, 9);
        let assert_panic = |result: std::thread::Result<TreeStats>| {
            assert_eq!(*result.unwrap_err().downcast::<u32>().unwrap(), 42);
            assert_eq!(tree.user_data(proxy), 9);
        };
        assert_panic(catch_unwind(AssertUnwindSafe(|| {
            tree.overlap_aabb(aabb, 1, |_, _| panic_any(42_u32))
        })));
        assert_panic(catch_unwind(AssertUnwindSafe(|| {
            tree.overlap_aabb_unfiltered(aabb, |_, _| panic_any(42_u32))
        })));
        let ray = TreeRayCastInput::new([-1.0, 0.0], [2.0, 0.0]);
        assert_panic(catch_unwind(AssertUnwindSafe(|| {
            tree.cast_ray(ray, 1, |_, _, _| panic_any(42_u32))
        })));
        let sweep = TreeBoxCastInput::new(box_at(-1.0, 0.0), [2.0, 0.0]);
        assert_panic(catch_unwind(AssertUnwindSafe(|| {
            tree.cast_box(sweep, 1, |_, _, _| panic_any(42_u32))
        })));
        let mut out = Vec::new();
        tree.cast_ray_into(ray, 1, &mut out);
        assert_eq!(out, [(proxy, 9)]);
    }
}
