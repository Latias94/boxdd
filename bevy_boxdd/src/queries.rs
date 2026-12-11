//! Spatial queries and debug drawing in Bevy-local coordinates.

use bevy_ecs::prelude::Entity;
use bevy_math::Vec2;
use bevy_shape::Aabb2d;
use bevy_transform::components::Transform;
use boxdd::{Aabb, Capsule, DebugDrawCmd, ExplosionDef, Position, ShapeId, ShapeProxy};

use crate::{
    BoxddPhysicsWorld, BoxddWorldRead,
    math::{bevy, native, pose, project},
};

pub use boxdd::{DebugDrawOptions, HexColor, QueryFilter};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxddCastHit {
    pub shape_id: ShapeId,
    pub entity: Option<Entity>,
    /// Witness projected into `origin` at query time.
    pub point: Vec2,
    pub world_point: Position,
    pub origin: Position,
    pub normal: Vec2,
    pub fraction: f32,
}

impl BoxddCastHit {
    pub fn local_point(&self, origin: Position) -> Vec2 {
        project(self.world_point, origin)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxddMoverHit {
    pub shape_id: ShapeId,
    pub entity: Option<Entity>,
    /// Witness in Bevy-local coordinates.
    pub point: Vec2,
    /// Absolute origin of the Bevy frame at query time.
    pub origin: Position,
    pub normal: Vec2,
    /// Plane offset relative to the mover's query origin.
    pub offset: f32,
}

impl BoxddMoverHit {
    /// The origin-relative plane for Box2D's capsule mover solver.
    pub fn plane(&self) -> boxdd::Plane {
        boxdd::Plane::new(native(self.normal), self.offset)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxddExplosion {
    pub position: Vec2,
    pub radius: f32,
    pub falloff: f32,
    pub impulse_per_length: f32,
    pub mask_bits: u64,
}

impl Default for BoxddExplosion {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            radius: 0.0,
            falloff: 0.0,
            impulse_per_length: 0.0,
            mask_bits: u64::MAX,
        }
    }
}

/// An owned Box2D drawing primitive. Polygon vertices and solid circle centers are local to
/// their transform. Other positions are expressed in the Bevy scene frame.
#[derive(Clone, Debug, PartialEq)]
pub enum BoxddDebugDrawCommand {
    Polygon {
        transform: Transform,
        vertices: Vec<Vec2>,
        color: HexColor,
    },
    SolidPolygon {
        transform: Transform,
        vertices: Vec<Vec2>,
        radius: f32,
        color: HexColor,
    },
    Circle {
        center: Vec2,
        radius: f32,
        color: HexColor,
    },
    SolidCircle {
        transform: Transform,
        center: Vec2,
        radius: f32,
        color: HexColor,
    },
    SolidCapsule {
        start: Vec2,
        end: Vec2,
        radius: f32,
        color: HexColor,
    },
    Line {
        start: Vec2,
        end: Vec2,
        color: HexColor,
    },
    Transform(Transform),
    Point {
        position: Vec2,
        size: f32,
        color: HexColor,
    },
    String {
        position: Vec2,
        text: String,
        color: HexColor,
    },
    Bounds {
        bounds: Aabb2d,
        color: HexColor,
    },
}

impl BoxddPhysicsWorld {
    pub fn cast_ray_closest(
        &self,
        origin: Vec2,
        translation: Vec2,
        filter: QueryFilter,
    ) -> Option<BoxddCastHit> {
        self.world().cast_ray_closest(origin, translation, filter)
    }

    /// All hits in Box2D traversal order.
    pub fn cast_ray_all(
        &self,
        origin: Vec2,
        translation: Vec2,
        filter: QueryFilter,
    ) -> Vec<BoxddCastHit> {
        self.world().cast_ray_all(origin, translation, filter)
    }

    /// Broad-phase overlaps with a Bevy-local AABB.
    pub fn overlap_aabb(&self, bounds: Aabb2d, filter: QueryFilter) -> Vec<ShapeId> {
        self.world().overlap_aabb(bounds, filter)
    }

    /// Exact overlaps with a proxy whose vertices are relative to `origin`.
    pub fn overlap_shape(
        &self,
        origin: Vec2,
        proxy: &ShapeProxy,
        filter: QueryFilter,
    ) -> Vec<ShapeId> {
        self.world().overlap_shape(origin, proxy, filter)
    }

    /// Sweep an origin-relative proxy and collect hits in traversal order.
    pub fn cast_shape(
        &self,
        origin: Vec2,
        proxy: &ShapeProxy,
        translation: Vec2,
        filter: QueryFilter,
    ) -> Vec<BoxddCastHit> {
        self.world().cast_shape(origin, proxy, translation, filter)
    }

    /// Returns the fraction of `translation` allowed for the origin-relative capsule.
    ///
    /// # Panics
    ///
    /// `capsule.radius` must be finite and strictly greater than `2.0 * linear_slop`, where
    /// `linear_slop` is `0.005 * boxdd::length_units_per_meter()`. See also [`Self::world`].
    pub fn cast_mover(
        &self,
        origin: Vec2,
        capsule: &Capsule,
        translation: Vec2,
        filter: QueryFilter,
    ) -> f32 {
        self.world()
            .cast_mover(origin, capsule, translation, filter)
    }

    pub fn collide_mover(
        &self,
        origin: Vec2,
        capsule: &Capsule,
        filter: QueryFilter,
    ) -> Vec<BoxddMoverHit> {
        self.world().collide_mover(origin, capsule, filter)
    }

    pub fn explode(&mut self, explosion: BoxddExplosion) {
        let def = ExplosionDef {
            position: self.to_world(explosion.position),
            radius: explosion.radius,
            falloff: explosion.falloff,
            impulse_per_length: explosion.impulse_per_length,
            mask_bits: explosion.mask_bits,
        };
        self.parts_mut().0.explode(def);
    }

    /// Collect diagnostic geometry. Optional culling bounds in `options` are Box2D broad-phase
    /// bounds, as in the native debug-draw API.
    pub fn debug_draw_collect(&self, options: DebugDrawOptions) -> Vec<BoxddDebugDrawCommand> {
        self.world().debug_draw_collect(options)
    }
}

impl BoxddWorldRead<'_> {
    pub fn cast_ray_closest(
        &self,
        origin: Vec2,
        translation: Vec2,
        filter: QueryFilter,
    ) -> Option<BoxddCastHit> {
        let hit =
            self.raw()
                .cast_ray_closest(self.to_world(origin), native(translation), filter)?;
        Some(self.cast_hit(hit.shape_id, hit.point, hit.normal, hit.fraction))
    }

    /// All hits in Box2D traversal order.
    pub fn cast_ray_all(
        &self,
        origin: Vec2,
        translation: Vec2,
        filter: QueryFilter,
    ) -> Vec<BoxddCastHit> {
        self.raw()
            .cast_ray_all(self.to_world(origin), native(translation), filter)
            .into_iter()
            .map(|hit| self.cast_hit(hit.shape_id, hit.point, hit.normal, hit.fraction))
            .collect()
    }

    /// Broad-phase overlaps with a Bevy-local AABB.
    pub fn overlap_aabb(&self, bounds: Aabb2d, filter: QueryFilter) -> Vec<ShapeId> {
        self.raw()
            .overlap_aabb_all(self.physics.origin, native_aabb(bounds), filter)
    }

    /// Exact overlaps with a proxy whose vertices are relative to `origin`.
    pub fn overlap_shape(
        &self,
        origin: Vec2,
        proxy: &ShapeProxy,
        filter: QueryFilter,
    ) -> Vec<ShapeId> {
        self.raw()
            .overlap_shape_all(self.to_world(origin), proxy, filter)
    }

    /// Sweep an origin-relative proxy and collect hits in traversal order.
    pub fn cast_shape(
        &self,
        origin: Vec2,
        proxy: &ShapeProxy,
        translation: Vec2,
        filter: QueryFilter,
    ) -> Vec<BoxddCastHit> {
        self.raw()
            .cast_shape_all(self.to_world(origin), proxy, native(translation), filter)
            .into_iter()
            .map(|hit| self.cast_hit(hit.shape_id, hit.point, hit.normal, hit.fraction))
            .collect()
    }

    /// Returns the fraction of `translation` allowed for the origin-relative capsule.
    ///
    /// # Panics
    ///
    /// `capsule.radius` must be finite and strictly greater than `2.0 * linear_slop`, where
    /// `linear_slop` is `0.005 * boxdd::length_units_per_meter()`.
    pub fn cast_mover(
        &self,
        origin: Vec2,
        capsule: &Capsule,
        translation: Vec2,
        filter: QueryFilter,
    ) -> f32 {
        self.raw()
            .cast_mover(self.to_world(origin), capsule, native(translation), filter)
    }

    pub fn collide_mover(
        &self,
        origin: Vec2,
        capsule: &Capsule,
        filter: QueryFilter,
    ) -> Vec<BoxddMoverHit> {
        let mut hits = Vec::new();
        self.raw().collide_mover(
            self.to_world(origin),
            capsule,
            filter,
            |shape_id, result| {
                if result.hit {
                    hits.push(BoxddMoverHit {
                        shape_id,
                        entity: self.shape_entity(shape_id),
                        point: origin + bevy(result.point),
                        origin: self.physics.origin,
                        normal: bevy(result.plane.normal),
                        offset: result.plane.offset,
                    });
                }
                true
            },
        );
        hits
    }

    /// Collect diagnostic geometry. Optional culling bounds in `options` are Box2D broad-phase
    /// bounds, as in the native debug-draw API.
    pub fn debug_draw_collect(&self, options: DebugDrawOptions) -> Vec<BoxddDebugDrawCommand> {
        let commands = self.raw().debug_draw_collect(options);
        commands
            .into_iter()
            .map(|command| self.debug_command(command))
            .collect()
    }

    fn cast_hit(
        &self,
        shape_id: ShapeId,
        point: boxdd::Position,
        normal: boxdd::Vec2,
        fraction: f32,
    ) -> BoxddCastHit {
        BoxddCastHit {
            shape_id,
            entity: self.shape_entity(shape_id),
            point: self.to_local(point),
            world_point: point,
            origin: self.physics.origin,
            normal: bevy(normal),
            fraction,
        }
    }

    fn debug_command(&self, command: DebugDrawCmd) -> BoxddDebugDrawCommand {
        use BoxddDebugDrawCommand as Draw;
        let origin = self.physics.origin;
        match command {
            DebugDrawCmd::Polygon {
                transform,
                vertices,
                color,
            } => Draw::Polygon {
                transform: pose(transform, origin),
                vertices: vertices.into_iter().map(bevy).collect(),
                color,
            },
            DebugDrawCmd::SolidPolygon {
                transform,
                vertices,
                radius,
                color,
            } => Draw::SolidPolygon {
                transform: pose(transform, origin),
                vertices: vertices.into_iter().map(bevy).collect(),
                radius,
                color,
            },
            DebugDrawCmd::Circle {
                center,
                radius,
                color,
            } => Draw::Circle {
                center: self.to_local(center),
                radius,
                color,
            },
            DebugDrawCmd::SolidCircle {
                transform,
                center,
                radius,
                color,
            } => Draw::SolidCircle {
                transform: pose(transform, origin),
                center: bevy(center),
                radius,
                color,
            },
            DebugDrawCmd::SolidCapsule {
                p1,
                p2,
                radius,
                color,
            } => Draw::SolidCapsule {
                start: self.to_local(p1),
                end: self.to_local(p2),
                radius,
                color,
            },
            DebugDrawCmd::Line { p1, p2, color } => Draw::Line {
                start: self.to_local(p1),
                end: self.to_local(p2),
                color,
            },
            DebugDrawCmd::Transform(transform) => Draw::Transform(pose(transform, origin)),
            DebugDrawCmd::Point {
                position,
                size,
                color,
            } => Draw::Point {
                position: self.to_local(position),
                size,
                color,
            },
            DebugDrawCmd::String {
                position,
                text,
                color,
            } => Draw::String {
                position: self.to_local(position),
                text,
                color,
            },
            DebugDrawCmd::Bounds { bounds, color } => Draw::Bounds {
                bounds: Aabb2d {
                    min: project(bounds.lower.into(), origin),
                    max: project(bounds.upper.into(), origin),
                },
                color,
            },
        }
    }
}

fn native_aabb(bounds: Aabb2d) -> Aabb {
    Aabb::new(native(bounds.min), native(bounds.max))
}
