use std::borrow::Borrow;
use std::slice;

use boxdd_sys::ffi;

use super::Polygon;
use super::runtime::{points_separated, valid_material, valid_polygon};
use crate::body::BodyMut;
use crate::core::callback_guard::assert_not_in_callback;
use crate::core::ffi_vec::collect_ffi_vec;
use crate::core::user_data::UserDataKind;
use crate::error::{Error, Result};
use crate::filter::Filter;
use crate::id::{BodyId, ChainId, ShapeId};
use crate::math::Vec2;
use crate::tuning::SurfaceMaterial;
use crate::world::World;

/// Definition of a one-sided chain with at least four body-local points.
/// Closed chains run counterclockwise. Open chains use one ghost point at each end.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ChainDef {
    pub points: Vec<Vec2>,
    /// One material for the whole chain or one for each segment, in order.
    pub materials: Vec<SurfaceMaterial>,
    pub filter: Filter,
    pub is_loop: bool,
    pub enable_sensor_events: bool,
    /// Leading ghost point. By default an open chain extends its first edge.
    pub ghost1: Option<Vec2>,
    /// Trailing ghost point. By default an open chain extends its last edge.
    pub ghost2: Option<Vec2>,
}

impl Default for ChainDef {
    fn default() -> Self {
        let raw = unsafe { ffi::b2DefaultChainDef() };
        Self {
            points: Vec::new(),
            materials: vec![unsafe { *raw.materials }.into()],
            filter: raw.filter.into(),
            is_loop: raw.isLoop,
            enable_sensor_events: raw.enableSensorEvents,
            ghost1: None,
            ghost2: None,
        }
    }
}

impl ChainDef {
    #[must_use]
    pub fn new(points: impl IntoIterator<Item = impl Into<Vec2>>) -> Self {
        Self::default().points(points)
    }

    #[must_use]
    pub fn points(mut self, points: impl IntoIterator<Item = impl Into<Vec2>>) -> Self {
        self.points = points.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn material(mut self, material: SurfaceMaterial) -> Self {
        self.materials.clear();
        self.materials.push(material);
        self
    }

    #[must_use]
    pub fn materials(mut self, materials: impl Into<Vec<SurfaceMaterial>>) -> Self {
        self.materials = materials.into();
        self
    }

    #[must_use]
    pub const fn filter(mut self, filter: Filter) -> Self {
        self.filter = filter;
        self
    }

    #[must_use]
    pub const fn is_loop(mut self, flag: bool) -> Self {
        self.is_loop = flag;
        self
    }

    #[must_use]
    pub const fn enable_sensor_events(mut self, flag: bool) -> Self {
        self.enable_sensor_events = flag;
        self
    }

    #[must_use]
    pub fn ghost1(mut self, point: impl Into<Vec2>) -> Self {
        self.ghost1 = Some(point.into());
        self
    }

    #[must_use]
    pub fn ghost2(mut self, point: impl Into<Vec2>) -> Self {
        self.ghost2 = Some(point.into());
        self
    }
}

/// Shared access to a live chain.
#[derive(Copy, Clone)]
pub struct ChainRef<'w> {
    world: &'w World,
    id: ChainId,
}

/// Exclusive access to a live chain.
pub struct ChainMut<'w> {
    world: &'w mut World,
    id: ChainId,
}

impl World {
    /// Create a chain on a live body in this world.
    pub fn create_chain(&mut self, body: BodyId, def: impl Borrow<ChainDef>) -> Result<ChainId> {
        self.try_body_mut(body)?.create_chain(def)
    }

    /// Destroy a chain and all its segment shapes.
    pub fn destroy_chain(&mut self, id: ChainId) -> bool {
        let Some(chain) = self.chain_mut(id) else {
            return false;
        };
        chain.destroy();
        true
    }

    #[must_use]
    pub fn chain(&self, id: ChainId) -> Option<ChainRef<'_>> {
        self.try_chain(id).ok()
    }

    #[must_use]
    pub fn chain_mut(&mut self, id: ChainId) -> Option<ChainMut<'_>> {
        self.try_chain_mut(id).ok()
    }

    pub fn try_chain(&self, id: ChainId) -> Result<ChainRef<'_>> {
        self.check_chain(id)?;
        Ok(ChainRef { world: self, id })
    }

    pub fn try_chain_mut(&mut self, id: ChainId) -> Result<ChainMut<'_>> {
        self.check_chain(id)?;
        Ok(ChainMut { world: self, id })
    }
}

impl BodyMut<'_> {
    /// Attach a chain to this body. An open chain has one segment per pair of adjacent points.
    pub fn create_chain(&mut self, def: impl Borrow<ChainDef>) -> Result<ChainId> {
        const OPERATION: &str = "BodyMut::create_chain";
        let def = def.borrow();
        let points = &def.points;
        let count = points.len();
        if !(4..=i32::MAX as usize).contains(&count) {
            return Err(Error::invalid_argument(
                OPERATION,
                "expected at least four chain points",
            ));
        }
        let segment_count = if def.is_loop { count } else { count - 1 };
        if (def.materials.len() != 1 && def.materials.len() != segment_count)
            || !def.materials.iter().copied().all(valid_material)
        {
            return Err(Error::invalid_argument(
                OPERATION,
                "expected one valid material or one per segment",
            ));
        }
        if !points
            .windows(2)
            .all(|edge| points_separated(edge[0], edge[1]))
        {
            return Err(Error::invalid_argument(
                OPERATION,
                "chain edges must be finite and longer than linear slop",
            ));
        }
        let first = points[0];
        let last = points[count - 1];
        let mut raw = unsafe { ffi::b2DefaultChainDef() };
        if def.is_loop {
            if !points_separated(last, first) {
                return Err(Error::invalid_argument(
                    OPERATION,
                    "closing edge must be longer than linear slop",
                ));
            }
        } else {
            let ghost1 = def.ghost1.unwrap_or_else(|| first + (first - points[1]));
            let ghost2 = def
                .ghost2
                .unwrap_or_else(|| last + (last - points[count - 2]));
            if !points_separated(ghost1, first) || !points_separated(last, ghost2) {
                return Err(Error::invalid_argument(
                    OPERATION,
                    "ghost edges must be finite and longer than linear slop",
                ));
            }
            raw.ghost1 = ghost1.into();
            raw.ghost2 = ghost2.into();
        }

        let points: Vec<_> = points.iter().copied().map(ffi::b2Vec2::from).collect();
        let materials: Vec<_> = def
            .materials
            .iter()
            .copied()
            .map(ffi::b2SurfaceMaterial::from)
            .collect();
        raw.points = points.as_ptr();
        raw.pointCount = count as i32;
        raw.materials = materials.as_ptr();
        raw.materialCount = materials.len() as i32;
        raw.filter = def.filter.into();
        raw.isLoop = def.is_loop;
        raw.enableSensorEvents = def.enable_sensor_events;
        let chain = unsafe { ffi::b2CreateChain(self.id().into_raw(), &raw) };
        Ok(self.world().wrap_chain(chain))
    }
}

impl<'w> ChainRef<'w> {
    #[must_use]
    pub const fn id(&self) -> ChainId {
        self.id
    }

    #[must_use]
    pub const fn world(&self) -> &'w World {
        self.world
    }

    #[must_use]
    pub fn segment_count(&self) -> usize {
        unsafe { ffi::b2Chain_GetSegmentCount(self.id.into_raw()) as usize }
    }

    /// Segment shape IDs in the same order as the chain's edges.
    #[must_use]
    pub fn segments(&self) -> Vec<ShapeId> {
        collect_ffi_vec(self.segment_count() as i32, |out, capacity| unsafe {
            ffi::b2Chain_GetSegments(self.id.into_raw(), out, capacity)
        })
        .into_iter()
        .map(|raw| self.world.wrap_shape(raw))
        .collect()
    }

    /// Return the indexed segment's material if it exists.
    #[must_use]
    pub fn surface_material(&self, segment_index: usize) -> Option<SurfaceMaterial> {
        (segment_index < self.segment_count()).then(|| {
            unsafe { ffi::b2Chain_GetSurfaceMaterial(self.id.into_raw(), segment_index as i32) }
                .into()
        })
    }
}

impl ChainMut<'_> {
    #[must_use]
    pub fn as_ref(&self) -> ChainRef<'_> {
        ChainRef {
            world: self.world,
            id: self.id,
        }
    }

    #[must_use]
    pub const fn id(&self) -> ChainId {
        self.id
    }

    #[must_use]
    pub const fn world(&self) -> &World {
        self.world
    }

    #[must_use]
    pub fn segment_count(&self) -> usize {
        self.as_ref().segment_count()
    }

    #[must_use]
    pub fn segments(&self) -> Vec<ShapeId> {
        self.as_ref().segments()
    }

    #[must_use]
    pub fn surface_material(&self, segment_index: usize) -> Option<SurfaceMaterial> {
        self.as_ref().surface_material(segment_index)
    }

    pub fn set_surface_material(
        &mut self,
        segment_index: usize,
        material: SurfaceMaterial,
    ) -> Result<()> {
        const OPERATION: &str = "ChainMut::set_surface_material";
        if segment_index >= self.segment_count() {
            return Err(Error::invalid_argument(
                OPERATION,
                "segment index is out of range",
            ));
        }
        if !valid_material(material) {
            return Err(Error::invalid_argument(
                OPERATION,
                "invalid surface material",
            ));
        }
        unsafe {
            ffi::b2Chain_SetSurfaceMaterial(
                self.id.into_raw(),
                &material.into(),
                segment_index as i32,
            )
        };
        Ok(())
    }

    pub fn set_all_surface_materials(&mut self, material: SurfaceMaterial) {
        if valid_material(material) {
            unsafe { ffi::b2Chain_SetAllSurfaceMaterials(self.id.into_raw(), &material.into()) };
        }
    }

    pub fn destroy(self) {
        for id in self.segments() {
            self.world.user_data_store_mut().remove(
                UserDataKind::Shape,
                id.index1(),
                id.generation(),
            );
        }
        unsafe { ffi::b2DestroyChain(self.id.into_raw()) };
    }
}

/// Outcome reported by Box2D when merging polygons into chains.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ChainStatus {
    Success,
    CornerTouch,
    Overlap,
}

/// Closed contour without a repeated closing vertex.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ChainLoop {
    pub points: Vec<Vec2>,
}

/// The chain builder's status and any contours it produced.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ChainBuildResult {
    pub status: ChainStatus,
    pub chains: Vec<ChainLoop>,
}

/// Merge polygons in a common local coordinate frame into closed contours.
///
/// # Panics
/// Panics if the tolerance is non-finite or the polygons cannot be represented by Box2D's grid.
#[must_use]
pub fn compute_chains(polygons: &[Polygon], weld_tolerance: f32) -> ChainBuildResult {
    assert_not_in_callback("compute_chains");
    let tolerance = weld_tolerance.max(0.005 * crate::length_units_per_meter());
    let cell_size = 2.0 * tolerance;
    assert!(
        weld_tolerance.is_finite() && cell_size > 0.0 && (tolerance * tolerance).is_finite(),
        "invalid weld tolerance"
    );

    let mut vertex_count = 0usize;
    let polygons: Vec<_> = polygons
        .iter()
        .map(|&polygon| {
            assert!(
                polygon.vertex_count() >= 3 && valid_polygon(polygon),
                "invalid chain builder polygon"
            );
            let raw = *polygon.as_raw();
            vertex_count += raw.count as usize;
            assert!(
                vertex_count <= i32::MAX as usize,
                "too many chain builder vertices"
            );
            // Keep cell indices strictly inside +/-2^30 so `floorf(x / cellSize) +/- 1` in Box2D's
            // 3x3 spatial-hash lookup can never overflow signed 32-bit `int`.
            const MAX_GRID_COORD: f32 = 1_073_741_824.0;
            assert!(
                raw.vertices[..raw.count as usize].iter().all(|point| {
                    (point.x / cell_size).abs().max((point.y / cell_size).abs()) < MAX_GRID_COORD
                }),
                "polygon vertex outside the chain builder grid"
            );
            raw
        })
        .collect();

    struct NativeChains(ffi::b2ChainResult);

    impl Drop for NativeChains {
        fn drop(&mut self) {
            unsafe { ffi::b2FreeChains(&mut self.0) };
        }
    }

    let raw = NativeChains(unsafe {
        ffi::b2ComputeChains(polygons.as_ptr(), polygons.len() as i32, weld_tolerance)
    });
    let status = match raw.0.status {
        ffi::b2ChainStatus_b2_chainStatusSuccess => ChainStatus::Success,
        ffi::b2ChainStatus_b2_chainStatusCornerTouch => ChainStatus::CornerTouch,
        ffi::b2ChainStatus_b2_chainStatusOverlap => ChainStatus::Overlap,
        _ => unreachable!("unknown Box2D chain status"),
    };
    let chains = if raw.0.chainCount <= 0 || raw.0.chains.is_null() {
        Vec::new()
    } else {
        // SAFETY: The result owns these initialized arrays until NativeChains frees them.
        let chains = unsafe { slice::from_raw_parts(raw.0.chains, raw.0.chainCount as usize) };
        chains
            .iter()
            .map(|chain| {
                let points = if chain.count <= 0 || chain.points.is_null() {
                    &[]
                } else {
                    unsafe { slice::from_raw_parts(chain.points, chain.count as usize) }
                };
                ChainLoop {
                    points: points.iter().copied().map(Vec2::from).collect(),
                }
            })
            .collect()
    };
    ChainBuildResult { status, chains }
}
