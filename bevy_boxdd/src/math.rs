use bevy_math::{EulerRot, Quat, Vec2};
use bevy_transform::components::Transform;
use boxdd::{Position, Rot, WorldTransform};

pub(crate) fn native(value: Vec2) -> boxdd::Vec2 {
    boxdd::Vec2::new(value.x, value.y)
}

pub(crate) fn bevy(value: boxdd::Vec2) -> Vec2 {
    Vec2::new(value.x, value.y)
}

pub(crate) fn nonnegative(value: f32) -> bool {
    value.is_finite() && value >= 0.0
}

pub(crate) fn rotation(transform: &Transform) -> Rot {
    Rot::from_radians(transform.rotation.to_euler(EulerRot::XYZ).2)
}

pub(crate) fn project(point: Position, origin: Position) -> Vec2 {
    bevy(point.relative_to(origin))
}

pub(crate) fn pose(transform: WorldTransform, origin: Position) -> Transform {
    Transform::from_translation(project(transform.p, origin).extend(0.0))
        .with_rotation(Quat::from_rotation_z(transform.q.radians()))
}
