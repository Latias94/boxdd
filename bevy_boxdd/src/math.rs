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

pub(crate) fn rotation(value: Quat) -> Option<Rot> {
    let length = value.length();
    if !length.is_finite() || length <= 0.0 {
        return None;
    }
    let rotation = Rot::from_radians((value / length).to_euler(EulerRot::XYZ).2);
    rotation.is_valid().then_some(rotation)
}

pub(crate) fn project(point: Position, origin: Position) -> Vec2 {
    bevy(point.relative_to(origin))
}

pub(crate) fn pose(transform: WorldTransform, origin: Position) -> Transform {
    Transform::from_translation(project(transform.p, origin).extend(0.0))
        .with_rotation(Quat::from_rotation_z(transform.q.radians()))
}
