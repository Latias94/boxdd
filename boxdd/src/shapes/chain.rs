use core::fmt;
use std::borrow::Borrow;
use std::slice;

use boxdd_sys::ffi;

use super::Polygon;
use super::runtime::{points_separated, valid_material, valid_world_bounds};
use crate::body::BodyMut;
use crate::core::ffi_vec::collect_ffi_vec;
use crate::core::global::{ensure_runtime_initialized, linear_slop};
use crate::core::user_data::UserDataKind;
use crate::error::{Error, Result};
use crate::filter::Filter;
use crate::id::{BodyId, ChainId, ShapeId};
use crate::math::{Vec2, is_non_negative};
use crate::tuning::SurfaceMaterial;
use crate::world::World;

/// Definition of a one-sided chain in body-local coordinates.
/// Closed chains need at least three counterclockwise points. Open chains need at least two
/// points and use one ghost point at each end.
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
        ensure_runtime_initialized();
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

impl fmt::Debug for ChainRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ChainRef")
            .field("id", &self.id)
            .finish()
    }
}

impl fmt::Debug for ChainMut<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ChainMut")
            .field("id", &self.id)
            .finish()
    }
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
        let min_points = if def.is_loop { 3 } else { 2 };
        // The native loop indexes the second following vertex with `i + 2`.
        if !(min_points..i32::MAX as usize).contains(&count) {
            return Err(Error::invalid_argument(
                OPERATION,
                "expected at least two points for an open chain or three for a closed loop",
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

        let transform = self.transform();
        let edges = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .take(segment_count);
        if !edges
            .into_iter()
            .all(|(&first, &second)| valid_world_bounds(&[first, second], 0.0, transform))
        {
            return Err(Error::invalid_argument(
                OPERATION,
                "chain bounds exceed the broad-phase range",
            ));
        }

        let points = Vec2::as_ffi_slice(points);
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
        if chain.index1 == 0 {
            return Err(Error::invalid_argument(
                OPERATION,
                "chain definition rejected",
            ));
        }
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
        // SAFETY: Box2D fills the prefix it reports, up to `capacity` segment IDs.
        unsafe {
            collect_ffi_vec(self.segment_count() as i32, |out, capacity| {
                ffi::b2Chain_GetSegments(self.id.into_raw(), out, capacity)
            })
        }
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

    /// Replace one segment's material, invalidating recycled contacts and waking touching bodies.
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
        let segment = self.segments()[segment_index];
        Self::apply_material(&[segment], material);
        Ok(())
    }

    /// Replace every segment's material, invalidating recycled contacts and waking touching bodies.
    pub fn set_all_surface_materials(&mut self, material: SurfaceMaterial) -> Result<()> {
        if !valid_material(material) {
            return Err(Error::invalid_argument(
                "ChainMut::set_all_surface_materials",
                "invalid surface material",
            ));
        }
        Self::apply_material(&self.segments(), material);
        Ok(())
    }

    fn apply_material(segments: &[ShapeId], material: SurfaceMaterial) {
        let raw_material = material.into();
        for &segment in segments {
            unsafe { ffi::b2Shape_SetSurfaceMaterial(segment.into_raw(), &raw_material) };
        }
        if let Some(first) = segments.first() {
            unsafe { ffi::b2Body_WakeTouching(ffi::b2Shape_GetBody(first.into_raw())) };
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
/// The effective tolerance is at least Box2D's linear slop. Returns [`Error::InvalidArgument`]
/// for invalid tolerances, polygons, or vertices outside the builder's grid.
pub fn compute_chains(polygons: &[Polygon], weld_tolerance: f32) -> Result<ChainBuildResult> {
    const OPERATION: &str = "compute_chains";
    let tolerance = weld_tolerance.max(linear_slop());
    let cell_size = 2.0 * tolerance;
    if !is_non_negative(weld_tolerance) || !(tolerance * tolerance).is_finite() {
        return Err(Error::invalid_argument(OPERATION, "invalid weld tolerance"));
    }

    // Box2D sums all vertices and allocates growing arrays of points and edge pairs.
    const MAX_VERTICES: i32 = i32::MAX / (2 * size_of::<Vec2>() as i32);
    let too_many_vertices =
        || Error::invalid_argument(OPERATION, "too many chain builder vertices");
    if polygons.len() > (MAX_VERTICES / 3) as usize {
        return Err(too_many_vertices());
    }
    let mut vertex_count = 0i32;
    let mut raw_polygons = Vec::with_capacity(polygons.len());
    for polygon in polygons {
        if !polygon.is_valid() {
            return Err(Error::invalid_argument(
                OPERATION,
                "invalid chain builder polygon",
            ));
        }
        let raw = polygon.as_raw();
        vertex_count = vertex_count
            .checked_add(raw.count)
            .filter(|&count| count <= MAX_VERTICES)
            .ok_or_else(too_many_vertices)?;
        // The next smaller f32 leaves room for adjacent cells. The splitting pass uses
        // cells at least twice as large as the welding pass.
        const MAX_GRID_COORD: f32 = i32::MAX as f32;
        if polygon.vertices().iter().any(|point| {
            (point.x / cell_size).abs().max((point.y / cell_size).abs()) >= MAX_GRID_COORD
        }) {
            return Err(Error::invalid_argument(
                OPERATION,
                "polygon vertex outside the chain builder grid",
            ));
        }
        raw_polygons.push(*raw);
    }

    struct NativeChains(ffi::b2ChainResult);

    impl Drop for NativeChains {
        fn drop(&mut self) {
            unsafe { ffi::b2FreeChains(&mut self.0) };
        }
    }

    let raw = NativeChains(unsafe {
        ffi::b2ComputeChains(raw_polygons.as_ptr(), raw_polygons.len() as i32, tolerance)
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
    Ok(ChainBuildResult { status, chains })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BodyDef, Circle, Position, Rot, ShapeDef};

    #[test]
    fn two_point_open_chain_and_welded_triangle_create_native_segments() {
        let mut world = World::default();
        let ground = world.create_body(BodyDef::static_body());
        let open = world
            .create_chain(ground, ChainDef::new([[2.0, 0.0], [1.0, 0.0]]))
            .unwrap();
        assert_eq!(world.chain(open).unwrap().segment_count(), 1);

        let triangle = Polygon::from_points(&[Vec2::ZERO, Vec2::X, Vec2::Y], 0.0).unwrap();
        let result = compute_chains(&[triangle], 0.0).unwrap();
        assert_eq!(result.status, ChainStatus::Success);
        let [contour]: [ChainLoop; 1] = result.chains.try_into().unwrap();
        assert_eq!(contour.points.len(), 3);
        let closed = world
            .create_chain(ground, ChainDef::new(contour.points).is_loop(true))
            .unwrap();
        assert_eq!(world.chain(closed).unwrap().segment_count(), 3);
    }

    #[test]
    fn chain_builder_reports_invalid_tolerance_and_grid_coordinates() {
        let tile = Polygon::square(1.0);
        for tolerance in [-1.0, f32::NAN, f32::MAX] {
            assert!(matches!(
                compute_chains(&[tile], tolerance),
                Err(Error::InvalidArgument { .. })
            ));
        }
        let distant = Polygon::offset_box(512.0, 1.0, [1.0e9, 0.0], Rot::IDENTITY);
        assert!(matches!(
            compute_chains(&[distant], 0.01),
            Err(Error::InvalidArgument { .. })
        ));
    }

    #[test]
    fn updating_chain_material_wakes_resting_contacts_and_changes_tangent_speed() {
        for update_all in [false, true] {
            let mut world = World::default();
            let ground = world.create_body(BodyDef::static_body());
            let material = SurfaceMaterial::default().friction(1.0);
            let chain = world
                .create_chain(
                    ground,
                    ChainDef::new([[10.0, 0.0], [-10.0, 0.0]]).material(material),
                )
                .unwrap();
            let rider = world.create_body(
                BodyDef::dynamic()
                    .position(Position::new(0.0, 1.0))
                    .fixed_rotation(true),
            );
            world
                .create_circle_shape(
                    rider,
                    ShapeDef::default().material(material),
                    Circle::unit(0.5),
                )
                .unwrap();
            for _ in 0..180 {
                world.step(1.0 / 60.0, 4);
            }
            let resting = world.body(rider).unwrap();
            assert!(!resting.is_awake());
            assert_eq!(resting.contact_data().len(), 1);

            let mut chain = world.chain_mut(chain).unwrap();
            let conveyor = material.tangent_speed(3.0);
            if update_all {
                chain.set_all_surface_materials(conveyor).unwrap();
            } else {
                chain.set_surface_material(0, conveyor).unwrap();
            }
            assert!(world.body(rider).unwrap().is_awake());
            world.step(1.0 / 60.0, 4);
            assert!(world.body(rider).unwrap().linear_velocity().x.abs() > 0.01);
        }
    }
}
