//! World worker callbacks for filtering, contact modification, and material mixing.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicPtr, Ordering};

use boxdd_sys::ffi;

use super::World;
use crate::contact::{MAX_MANIFOLD_POINTS, Manifold};
use crate::core::callback_guard::{WorkerPanicSlot, assert_not_in_callback};
use crate::id::{ShapeId, WorldToken};
use crate::math::{Position, Vec2};

type CustomFilter = dyn Fn(ShapeId, ShapeId) -> bool + Send + Sync + 'static;
type PreSolve = dyn Fn(ShapeId, ShapeId, &mut Manifold) + Send + Sync + 'static;
type PreContinuous = dyn Fn(ShapeId, ShapeId, Position, Vec2) -> bool + Send + Sync + 'static;
type MixCallback = dyn Fn(f32, u64, f32, u64) -> f32 + Send + Sync + 'static;

type FilterContext = CallbackContext<Box<CustomFilter>>;

type SolveContext = CallbackContext<PreSolveCallbacks>;

struct CallbackContext<F> {
    token: WorldToken,
    panic_slot: Arc<WorkerPanicSlot>,
    callbacks: F,
}

impl<F> CallbackContext<F> {
    fn shapes(&self, shape_a: ffi::b2ShapeId, shape_b: ffi::b2ShapeId) -> (ShapeId, ShapeId) {
        (
            ShapeId::from_raw(shape_a, self.token),
            ShapeId::from_raw(shape_b, self.token),
        )
    }
}

struct PreSolveCallbacks {
    pre_solve: Option<Box<PreSolve>>,
    pre_continuous: Option<Box<PreContinuous>>,
}

/// Callback state owned by a [`World`].
pub(crate) struct WorldCallbacks {
    token: WorldToken,
    panic_slot: Arc<WorkerPanicSlot>,
    custom_filter: Option<Box<FilterContext>>,
    solve: Box<SolveContext>,
    mixers: Option<MaterialRegistration>,
}

impl WorldCallbacks {
    pub(crate) fn new(token: WorldToken) -> Self {
        let panic_slot = Arc::new(WorkerPanicSlot::default());
        Self {
            token,
            panic_slot: Arc::clone(&panic_slot),
            custom_filter: None,
            solve: Box::new(SolveContext {
                token,
                panic_slot,
                callbacks: PreSolveCallbacks {
                    pre_solve: None,
                    pre_continuous: None,
                },
            }),
            mixers: None,
        }
    }

    pub(crate) fn resume_if_panicked(&self) {
        self.panic_slot.resume_if_panicked();
    }

    pub(crate) fn discard_panic(&self) {
        let Some(payload) = self.panic_slot.take() else {
            return;
        };
        // Keep the executor panic primary even if the callback payload panics in Drop.
        if let Err(secondary) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
            std::mem::forget(secondary);
        }
    }

    /// Refresh the native borrows of the boxed contexts before running any worker tasks.
    pub(crate) fn register_for_step(&self, world: ffi::b2WorldId) {
        if let Some(context) = self.custom_filter.as_deref() {
            unsafe {
                ffi::b2World_SetCustomFilterCallback(
                    world,
                    Some(custom_filter),
                    ptr::from_ref(context).cast_mut().cast(),
                )
            };
        }
        let context = self.solve.as_ref();
        let pre_solve = context.callbacks.pre_solve.as_ref().map(|_| solve as _);
        let pre_continuous = context
            .callbacks
            .pre_continuous
            .as_ref()
            .map(|_| continuous as _);
        if pre_solve.is_some() || pre_continuous.is_some() {
            unsafe {
                ffi::b2World_SetPreSolveCallback(
                    world,
                    pre_solve,
                    pre_continuous,
                    ptr::from_ref(context).cast_mut().cast(),
                )
            };
        }
    }
}

impl World {
    /// Filter candidate collision pairs when either shape enables custom filtering.
    /// The callback can run concurrently on physics workers. Return `false` to skip the pair.
    pub fn set_custom_filter_callback(
        &mut self,
        callback: impl Fn(ShapeId, ShapeId) -> bool + Send + Sync + 'static,
    ) {
        assert_not_in_callback("World::set_custom_filter_callback");
        let context = Box::new(CallbackContext {
            token: self.callbacks.token,
            panic_slot: Arc::clone(&self.callbacks.panic_slot),
            callbacks: Box::new(callback) as Box<CustomFilter>,
        });
        drop(self.callbacks.custom_filter.replace(context));
    }

    pub fn clear_custom_filter_callback(&mut self) {
        assert_not_in_callback("World::clear_custom_filter_callback");
        unsafe { ffi::b2World_SetCustomFilterCallback(self.raw(), None, ptr::null_mut()) };
        drop(self.callbacks.custom_filter.take());
    }

    /// Inspect or edit a manifold before the solver uses it. Set `point_count` to zero to skip
    /// the contact. Runs on qualifying shapes with pre-solve events enabled. Invalid edits
    /// leave the original manifold in place, and a valid normal is normalized before use.
    pub fn set_pre_solve_callback(
        &mut self,
        pre_solve: impl Fn(ShapeId, ShapeId, &mut Manifold) + Send + Sync + 'static,
    ) {
        assert_not_in_callback("World::set_pre_solve_callback");
        let old = self
            .callbacks
            .solve
            .callbacks
            .pre_solve
            .replace(Box::new(pre_solve));
        drop(old);
    }

    /// Clear the pre-solve manifold callback.
    pub fn clear_pre_solve_callback(&mut self) {
        assert_not_in_callback("World::clear_pre_solve_callback");
        let old = self.callbacks.solve.callbacks.pre_solve.take();
        self.clear_native_solve_if_unused();
        drop(old);
    }

    /// Inspect a continuous collision for a shape with pre-solve events enabled. The callback
    /// receives a world point and normal. Return `false` to skip the time-of-impact response.
    pub fn set_pre_continuous_callback(
        &mut self,
        pre_continuous: impl Fn(ShapeId, ShapeId, Position, Vec2) -> bool + Send + Sync + 'static,
    ) {
        assert_not_in_callback("World::set_pre_continuous_callback");
        let old = self
            .callbacks
            .solve
            .callbacks
            .pre_continuous
            .replace(Box::new(pre_continuous));
        drop(old);
    }

    /// Clear the continuous collision callback.
    pub fn clear_pre_continuous_callback(&mut self) {
        assert_not_in_callback("World::clear_pre_continuous_callback");
        let old = self.callbacks.solve.callbacks.pre_continuous.take();
        self.clear_native_solve_if_unused();
        drop(old);
    }

    fn clear_native_solve_if_unused(&mut self) {
        let callbacks = &self.callbacks.solve.callbacks;
        if callbacks.pre_solve.is_none() && callbacks.pre_continuous.is_none() {
            unsafe { ffi::b2World_SetPreSolveCallback(self.raw(), None, None, ptr::null_mut()) };
        }
    }

    /// Set the friction mixer. It receives each coefficient followed by its user material ID.
    /// A panic or an invalid coefficient falls back to Box2D's default mix for this contact.
    /// Box2D mixes coefficients on contact creation and manifold refresh. Recycled contacts
    /// retain the previous mix until refreshed.
    pub fn set_friction_callback(
        &mut self,
        callback: impl Fn(f32, u64, f32, u64) -> f32 + Send + Sync + 'static,
    ) {
        self.configure_material_mixers(Some(Arc::new(callback)), self.restitution_mixer());
    }

    /// Restore the default geometric mean for friction.
    /// Recycled contacts retain the previous mix until refreshed.
    pub fn clear_friction_callback(&mut self) {
        self.configure_material_mixers(None, self.restitution_mixer());
    }

    /// Set the restitution mixer. It receives each coefficient followed by its user material ID.
    /// A panic or an invalid coefficient falls back to Box2D's default mix for this contact.
    /// Box2D mixes coefficients on contact creation and manifold refresh. Recycled contacts
    /// retain the previous mix until refreshed.
    pub fn set_restitution_callback(
        &mut self,
        callback: impl Fn(f32, u64, f32, u64) -> f32 + Send + Sync + 'static,
    ) {
        self.configure_material_mixers(self.friction_mixer(), Some(Arc::new(callback)));
    }

    /// Restore the default maximum of the two restitution coefficients.
    /// Recycled contacts retain the previous mix until refreshed.
    pub fn clear_restitution_callback(&mut self) {
        self.configure_material_mixers(self.friction_mixer(), None);
    }

    fn friction_mixer(&self) -> Option<Arc<MixCallback>> {
        self.callbacks
            .mixers
            .as_ref()
            .and_then(|reg| reg.context.friction.clone())
    }

    fn restitution_mixer(&self) -> Option<Arc<MixCallback>> {
        self.callbacks
            .mixers
            .as_ref()
            .and_then(|reg| reg.context.restitution.clone())
    }

    fn configure_material_mixers(
        &mut self,
        friction: Option<Arc<MixCallback>>,
        restitution: Option<Arc<MixCallback>>,
    ) {
        assert_not_in_callback("World material mix callbacks");
        let world = self.raw();
        if friction.is_none() && restitution.is_none() {
            unsafe {
                ffi::b2World_SetFrictionCallback(world, None);
                ffi::b2World_SetRestitutionCallback(world, None);
            }
            drop(self.callbacks.mixers.take());
            return;
        }
        let index = (world.index1 - 1) as usize;
        let context = Arc::new(MaterialMixers {
            friction,
            restitution,
            panic_slot: Arc::clone(&self.callbacks.panic_slot),
        });
        MATERIAL_SLOTS[index].store(Arc::as_ptr(&context).cast_mut(), Ordering::Release);
        let (friction_fcn, restitution_fcn) = MIXER_TRAMPOLINES[index];
        unsafe {
            ffi::b2World_SetFrictionCallback(world, context.friction.as_ref().and(friction_fcn));
            ffi::b2World_SetRestitutionCallback(
                world,
                context.restitution.as_ref().and(restitution_fcn),
            );
        }
        drop(
            self.callbacks
                .mixers
                .replace(MaterialRegistration { index, context }),
        );
    }
}

/// Box2D invokes this while the owning world keeps the context alive.
unsafe extern "C" fn custom_filter(
    shape_a: ffi::b2ShapeId,
    shape_b: ffi::b2ShapeId,
    context: *mut c_void,
) -> bool {
    let state = unsafe { &*context.cast::<FilterContext>() };
    catch_callback(&state.panic_slot, true, || {
        let (shape_a, shape_b) = state.shapes(shape_a, shape_b);
        (state.callbacks)(shape_a, shape_b)
    })
}

unsafe extern "C" fn solve(
    shape_a: ffi::b2ShapeId,
    shape_b: ffi::b2ShapeId,
    manifold: *mut ffi::b2Manifold,
    context: *mut c_void,
) {
    let state = unsafe { &*context.cast::<SolveContext>() };
    catch_callback(&state.panic_slot, (), || {
        let (shape_a, shape_b) = state.shapes(shape_a, shape_b);
        let mut edited = Manifold::from(unsafe { *manifold });
        if let Some(callback) = &state.callbacks.pre_solve {
            callback(shape_a, shape_b, &mut edited);
            if edited.point_count == 0 {
                unsafe { (*manifold).pointCount = 0 };
            } else if validate_manifold_edit(&mut edited) {
                unsafe { manifold.write(edited.into()) };
            }
        }
    });
}

fn validate_manifold_edit(edited: &mut Manifold) -> bool {
    edited.normal = edited.normal.normalize_or_zero();
    edited.point_count <= MAX_MANIFOLD_POINTS
        && edited.normal != Vec2::ZERO
        && edited.rolling_impulse.is_finite()
        && edited.points().iter().all(|point| {
            point.anchor_a.is_finite()
                && point.anchor_b.is_finite()
                && [
                    point.separation,
                    point.normal_impulse,
                    point.tangent_impulse,
                    point.total_normal_impulse,
                    point.normal_velocity,
                    point.base_separation,
                ]
                .into_iter()
                .all(f32::is_finite)
        })
}

unsafe extern "C" fn continuous(
    shape_a: ffi::b2ShapeId,
    shape_b: ffi::b2ShapeId,
    point: ffi::b2Pos,
    normal: ffi::b2Vec2,
    context: *mut c_void,
) -> bool {
    let state = unsafe { &*context.cast::<SolveContext>() };
    catch_callback(&state.panic_slot, true, || {
        let (shape_a, shape_b) = state.shapes(shape_a, shape_b);
        state
            .callbacks
            .pre_continuous
            .as_ref()
            .is_none_or(|callback| callback(shape_a, shape_b, point.into(), normal.into()))
    })
}

/// Contain a secondary panic from dropping a payload that the worker slot already recorded.
fn catch_callback<R: Copy>(slot: &WorkerPanicSlot, fallback: R, callback: impl FnOnce() -> R) -> R {
    match catch_unwind(AssertUnwindSafe(|| slot.catch(fallback, callback))) {
        Ok(value) => value,
        Err(payload) => {
            std::mem::forget(payload);
            fallback
        }
    }
}

struct MaterialMixers {
    friction: Option<Arc<MixCallback>>,
    restitution: Option<Arc<MixCallback>>,
    panic_slot: Arc<WorkerPanicSlot>,
}

const WORLD_SLOTS: usize = ffi::B2_MAX_WORLDS as usize;
static MATERIAL_SLOTS: [AtomicPtr<MaterialMixers>; WORLD_SLOTS] =
    [const { AtomicPtr::new(ptr::null_mut()) }; WORLD_SLOTS];

/// Box2D destroys the world before releasing this registration. Compare its pointer before
/// clearing the slot in case a new world has already reused it.
struct MaterialRegistration {
    index: usize,
    context: Arc<MaterialMixers>,
}

impl Drop for MaterialRegistration {
    fn drop(&mut self) {
        let _ = MATERIAL_SLOTS[self.index].compare_exchange(
            Arc::as_ptr(&self.context).cast_mut(),
            ptr::null_mut(),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
}

/// The trampoline encodes the native world slot because Box2D gives mixers no context.
unsafe extern "C" fn mix<const INDEX: usize, const FRICTION: bool>(
    coefficient_a: f32,
    id_a: u64,
    coefficient_b: f32,
    id_b: u64,
) -> f32 {
    unsafe { mix_materials(INDEX, FRICTION, coefficient_a, id_a, coefficient_b, id_b) }
}

/// A live mixer points at an owned registration that can change only between steps.
#[inline(never)]
unsafe fn mix_materials(
    index: usize,
    friction: bool,
    coefficient_a: f32,
    id_a: u64,
    coefficient_b: f32,
    id_b: u64,
) -> f32 {
    let context = unsafe { &*MATERIAL_SLOTS[index].load(Ordering::Acquire) };
    let callback = if friction {
        context.friction.as_deref()
    } else {
        context.restitution.as_deref()
    };
    let mixed = catch_callback(&context.panic_slot, None, || {
        let value = callback?(coefficient_a, id_a, coefficient_b, id_b);
        (value.is_finite() && value >= 0.0).then_some(value)
    });
    mixed.unwrap_or_else(|| {
        if friction {
            (coefficient_a * coefficient_b).sqrt()
        } else {
            coefficient_a.max(coefficient_b)
        }
    })
}

macro_rules! mixer_trampolines {
    ($($index:literal),* $(,)?) => {
        [$( (Some(mix::<$index, true>), Some(mix::<$index, false>)), )*]
    };
}

const MIXER_TRAMPOLINES: [(ffi::b2FrictionCallbackFcn, ffi::b2RestitutionCallbackFcn);
    WORLD_SLOTS] = mixer_trampolines![
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49,
    50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73,
    74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97,
    98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116,
    117, 118, 119, 120, 121, 122, 123, 124, 125, 126, 127,
];
