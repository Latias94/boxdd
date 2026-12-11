//! Components that author bodies, shapes, and body controls.

use bevy_ecs::prelude::*;
use bevy_math::Vec2;
use bevy_transform::components::Transform;
use boxdd::{BodyType, ChainStatus, Filter, Polygon, ShapeDef, SurfaceMaterial};

use crate::{bodies, colliders, math::bevy};

/// A physics body on a root entity. Its [`Transform`] is the 2D pose in Bevy coordinates.
#[derive(Component, Copy, Clone, Debug, Default, Eq, PartialEq)]
#[require(Transform)]
#[component(on_remove = bodies::remove_body)]
pub enum RigidBody {
    Static,
    Kinematic,
    #[default]
    Dynamic,
}

impl From<RigidBody> for BodyType {
    fn from(value: RigidBody) -> Self {
        match value {
            RigidBody::Static => Self::Static,
            RigidBody::Kinematic => Self::Kinematic,
            RigidBody::Dynamic => Self::Dynamic,
        }
    }
}

/// Optional body tuning. Changes apply to the existing body.
#[derive(Component, Copy, Clone, Debug, PartialEq)]
#[component(on_remove = bodies::body_changed)]
pub struct BodySettings {
    pub gravity_scale: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub sleep_enabled: bool,
    pub bullet: bool,
    pub fixed_rotation: bool,
}

impl Default for BodySettings {
    fn default() -> Self {
        Self {
            gravity_scale: 1.0,
            linear_damping: 0.0,
            angular_damping: 0.0,
            sleep_enabled: true,
            bullet: false,
            fixed_rotation: false,
        }
    }
}

/// Shape geometry on a body or one of its immediate children. Child XY translation and Z
/// rotation are local to the body. Edit the geometry itself to resize a collider.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Transform)]
#[component(on_remove = colliders::remove_shape)]
pub enum Collider {
    Circle {
        center: Vec2,
        radius: f32,
    },
    Capsule {
        point_a: Vec2,
        point_b: Vec2,
        radius: f32,
    },
    Segment {
        point_a: Vec2,
        point_b: Vec2,
    },
    Rectangle {
        half_extents: Vec2,
        radius: f32,
    },
    ConvexPolygon {
        points: Vec<Vec2>,
        radius: f32,
    },
}

impl Collider {
    pub const fn circle(radius: f32) -> Self {
        Self::circle_at(Vec2::ZERO, radius)
    }

    pub const fn circle_at(center: Vec2, radius: f32) -> Self {
        Self::Circle { center, radius }
    }

    /// A rectangle with the same full dimensions as a Bevy rectangle or sprite.
    pub const fn rectangle(width: f32, height: f32) -> Self {
        Self::from_size(Vec2::new(width, height))
    }

    pub const fn from_size(size: Vec2) -> Self {
        Self::from_half_extents(Vec2::new(0.5 * size.x, 0.5 * size.y))
    }

    pub const fn from_half_extents(half_extents: Vec2) -> Self {
        Self::Rectangle {
            half_extents,
            radius: 0.0,
        }
    }

    pub const fn square(size: f32) -> Self {
        Self::rectangle(size, size)
    }

    /// A box core with full dimensions and an additional rounded skin radius.
    pub const fn rounded_rectangle(width: f32, height: f32, radius: f32) -> Self {
        Self::Rectangle {
            half_extents: Vec2::new(0.5 * width, 0.5 * height),
            radius,
        }
    }

    pub const fn capsule(point_a: Vec2, point_b: Vec2, radius: f32) -> Self {
        Self::Capsule {
            point_a,
            point_b,
            radius,
        }
    }

    pub const fn segment(point_a: Vec2, point_b: Vec2) -> Self {
        Self::Segment { point_a, point_b }
    }

    /// Creates a shape from the convex hull of local points.
    pub fn convex_polygon(points: impl IntoIterator<Item = Vec2>, radius: f32) -> Self {
        Self::ConvexPolygon {
            points: points.into_iter().collect(),
            radius,
        }
    }
}

/// Surface and collision tuning for a [`Collider`]. Toggling `is_sensor` replaces the shape.
#[derive(Component, Copy, Clone, Debug, PartialEq)]
#[component(on_remove = colliders::material_removed)]
pub struct PhysicsMaterial {
    pub density: f32,
    pub surface: SurfaceMaterial,
    pub filter: Filter,
    pub is_sensor: bool,
    /// Enables the native world's custom contact filter for this shape.
    pub enable_custom_filtering: bool,
    pub enable_sensor_events: bool,
    /// Generates contact begin and end events for newly created contacts. Toggling this flag
    /// leaves contacts that already exist with their current event setting.
    pub enable_contact_events: bool,
    pub enable_hit_events: bool,
    pub enable_pre_solve_events: bool,
}

impl Default for PhysicsMaterial {
    fn default() -> Self {
        Self {
            density: 1.0,
            surface: SurfaceMaterial {
                friction: 0.6,
                restitution: 0.0,
                rolling_resistance: 0.0,
                tangent_speed: 0.0,
                user_material_id: 0,
                custom_color: 0,
            },
            filter: Filter::new(1, u64::MAX, 0),
            is_sensor: false,
            enable_custom_filtering: false,
            enable_sensor_events: false,
            enable_contact_events: false,
            enable_hit_events: false,
            enable_pre_solve_events: false,
        }
    }
}

impl From<PhysicsMaterial> for ShapeDef {
    fn from(material: PhysicsMaterial) -> Self {
        Self::default()
            .material(material.surface)
            .density(material.density)
            .filter(material.filter)
            .is_sensor(material.is_sensor)
            .enable_custom_filtering(material.enable_custom_filtering)
            .enable_sensor_events(material.enable_sensor_events)
            .enable_contact_events(material.enable_contact_events)
            .enable_hit_events(material.enable_hit_events)
            .enable_pre_solve_events(material.enable_pre_solve_events)
    }
}

/// One-sided terrain with at least two points for open chains and at least three for closed loops.
/// Points are body-local. An open chain has one segment per adjacent pair of points and extends
/// its first and last edges for ghosts.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Transform)]
#[component(on_remove = colliders::remove_chain)]
pub struct ChainCollider {
    pub points: Vec<Vec2>,
    pub is_loop: bool,
    /// One material for all segments or one per segment in edge order.
    pub materials: Vec<SurfaceMaterial>,
    pub filter: Filter,
    pub enable_sensor_events: bool,
}

impl ChainCollider {
    /// An open chain with at least two points.
    pub fn open(points: impl IntoIterator<Item = Vec2>) -> Self {
        Self {
            points: points.into_iter().collect(),
            is_loop: false,
            materials: vec![SurfaceMaterial::default()],
            filter: Filter::default(),
            enable_sensor_events: false,
        }
    }

    /// A closed loop with at least three points. The front face is to the right of each edge.
    pub fn closed(points: impl IntoIterator<Item = Vec2>) -> Self {
        Self {
            is_loop: true,
            ..Self::open(points)
        }
    }

    /// Build closed contours from polygons in a common local frame, preserving Box2D's status.
    pub fn from_polygons(
        polygons: &[Polygon],
        weld_tolerance: f32,
    ) -> boxdd::Result<(ChainStatus, Vec<Self>)> {
        let result = boxdd::compute_chains(polygons, weld_tolerance)?;
        let chains = result
            .chains
            .into_iter()
            .map(|contour| Self::closed(contour.points.into_iter().map(bevy)))
            .collect();
        Ok((result.status, chains))
    }
}

/// Center-of-mass velocity. Edits are sent once, and each fixed step writes the result back.
#[derive(Component, Copy, Clone, Debug, Default, PartialEq)]
pub struct LinearVelocity(pub Vec2);

/// Angular velocity in radians per second, with the same synchronization as [`LinearVelocity`].
#[derive(Component, Copy, Clone, Debug, Default, PartialEq)]
pub struct AngularVelocity(pub f32);

/// Force at the center of mass, applied every fixed step while present.
#[derive(Component, Copy, Clone, Debug, Default, PartialEq)]
pub struct ExternalForce(pub Vec2);

/// Torque applied every fixed step while present.
#[derive(Component, Copy, Clone, Debug, Default, PartialEq)]
pub struct ExternalTorque(pub f32);

/// One-shot impulse at the center of mass. The impulse is zeroed after application.
#[derive(Component, Copy, Clone, Debug, PartialEq)]
pub struct LinearImpulse {
    pub impulse: Vec2,
    pub wake: bool,
}

impl LinearImpulse {
    pub const fn new(impulse: Vec2) -> Self {
        Self {
            impulse,
            wake: true,
        }
    }

    /// Applies an impulse only while the body is awake.
    pub const fn without_waking(impulse: Vec2) -> Self {
        Self {
            impulse,
            wake: false,
        }
    }
}

impl Default for LinearImpulse {
    fn default() -> Self {
        Self::new(Vec2::ZERO)
    }
}

/// One-shot angular impulse. The impulse is zeroed after application.
#[derive(Component, Copy, Clone, Debug, PartialEq)]
pub struct AngularImpulse {
    pub impulse: f32,
    pub wake: bool,
}

impl AngularImpulse {
    pub const fn new(impulse: f32) -> Self {
        Self {
            impulse,
            wake: true,
        }
    }

    /// Applies an impulse only while the body is awake.
    pub const fn without_waking(impulse: f32) -> Self {
        Self {
            impulse,
            wake: false,
        }
    }
}

impl Default for AngularImpulse {
    fn default() -> Self {
        Self::new(0.0)
    }
}
