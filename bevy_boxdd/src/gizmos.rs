//! Optional Bevy gizmo rendering of Box2D diagnostics.

use bevy_app::{App, Plugin, PostUpdate};
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_gizmos::{
    AppGizmoBuilder,
    prelude::{GizmoConfigGroup, GizmoPrimitive2d, Gizmos},
};
use bevy_math::{Isometry2d, Rot2, Vec2};
use bevy_reflect::Reflect;
use bevy_shape::Capsule2d;
use bevy_transform::components::Transform;
use boxdd::{Aabb, DebugDraw, Position, WorldTransform};

use crate::{
    BoxddPhysicsWorld, DebugDrawOptions, HexColor,
    math::{bevy, pose, project},
};

/// Bevy gizmo visibility and line configuration for Box2D diagnostics.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct BoxddGizmoConfigGroup;

/// Native debug flags and the world-space size of an annotation unit.
#[derive(Resource, Clone, Copy, Debug)]
pub struct BoxddGizmoOptions {
    pub draw: DebugDrawOptions,
    pub annotation_unit: f32,
}

impl Default for BoxddGizmoOptions {
    fn default() -> Self {
        Self {
            draw: DebugDrawOptions::default().joints(true),
            annotation_unit: 0.015,
        }
    }
}

/// Draws wireframe physics diagnostics through Bevy's `GizmoPlugin`.
/// Add this plugin alongside `BoxddPhysicsPlugin` to an app with Bevy gizmos enabled.
#[derive(Clone, Copy, Debug, Default)]
pub struct BoxddDebugDrawPlugin;

impl Plugin for BoxddDebugDrawPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<BoxddGizmoConfigGroup>()
            .init_resource::<BoxddGizmoOptions>()
            .add_systems(PostUpdate, draw_physics);
    }
}

fn draw_physics(
    physics: Res<BoxddPhysicsWorld>,
    options: Res<BoxddGizmoOptions>,
    mut gizmos: Gizmos<BoxddGizmoConfigGroup>,
) {
    draw(&physics, &options, &mut gizmos);
}

fn draw(
    physics: &BoxddPhysicsWorld,
    options: &BoxddGizmoOptions,
    gizmos: &mut Gizmos<BoxddGizmoConfigGroup>,
) {
    if !gizmos.config.enabled {
        return;
    }
    let mut drawer = GizmoDrawer {
        gizmos,
        origin: physics.origin,
        annotation_unit: options.annotation_unit,
    };
    physics.world().raw().debug_draw(&mut drawer, options.draw);
}

struct GizmoDrawer<'w, 's, 'a> {
    gizmos: &'a mut Gizmos<'w, 's, BoxddGizmoConfigGroup>,
    origin: Position,
    annotation_unit: f32,
}

impl DebugDraw for GizmoDrawer<'_, '_, '_> {
    fn draw_polygon(
        &mut self,
        transform: WorldTransform,
        vertices: &[boxdd::Vec2],
        color: HexColor,
    ) {
        self.draw_solid_polygon(transform, vertices, 0.0, color);
    }

    fn draw_solid_polygon(
        &mut self,
        transform: WorldTransform,
        vertices: &[boxdd::Vec2],
        radius: f32,
        color: HexColor,
    ) {
        polygon(
            self.gizmos,
            pose(transform, self.origin),
            vertices,
            radius,
            color,
        );
    }

    fn draw_circle(&mut self, center: Position, radius: f32, color: HexColor) {
        self.gizmos
            .circle_2d(project(center, self.origin), radius, rgb(color));
    }

    fn draw_solid_circle(
        &mut self,
        transform: WorldTransform,
        center: boxdd::Vec2,
        radius: f32,
        color: HexColor,
    ) {
        let transform = pose(transform, self.origin);
        let center = point(transform, bevy(center));
        self.gizmos.circle_2d(center, radius, rgb(color));
        self.gizmos.line_2d(
            center,
            center + (transform.rotation * Vec2::X.extend(0.0)).truncate() * radius,
            rgb(color),
        );
    }

    fn draw_solid_capsule(&mut self, start: Position, end: Position, radius: f32, color: HexColor) {
        let start = project(start, self.origin);
        let end = project(end, self.origin);
        let delta = end - start;
        if delta.length_squared() <= f32::EPSILON * f32::EPSILON {
            self.gizmos.circle_2d(start, radius, rgb(color));
            return;
        }
        let rotation = Rot2::radians(Vec2::Y.angle_to(delta));
        let frame = Isometry2d::new(start.midpoint(end), rotation);
        self.gizmos
            .primitive_2d(&Capsule2d::new(radius, delta.length()), frame, rgb(color));
    }

    fn draw_line(&mut self, start: Position, end: Position, color: HexColor) {
        self.gizmos.line_2d(
            project(start, self.origin),
            project(end, self.origin),
            rgb(color),
        );
    }

    fn draw_transform(&mut self, transform: WorldTransform) {
        let transform = pose(transform, self.origin);
        let start = transform.translation.truncate();
        let length = 10.0 * self.annotation_unit;
        self.gizmos.line_2d(
            start,
            point(transform, Vec2::X * length),
            Color::srgb(1.0, 0.0, 0.0),
        );
        self.gizmos.line_2d(
            start,
            point(transform, Vec2::Y * length),
            Color::srgb(0.0, 1.0, 0.0),
        );
    }

    fn draw_point(&mut self, position: Position, size: f32, color: HexColor) {
        self.gizmos.cross_2d(
            project(position, self.origin),
            self.annotation_unit * size,
            rgb(color),
        );
    }

    fn draw_string(&mut self, position: Position, text: &str, color: HexColor) {
        self.gizmos.text_2d(
            project(position, self.origin),
            text,
            12.0 * self.annotation_unit,
            Vec2::ZERO,
            rgb(color),
        );
    }

    fn draw_bounds(&mut self, bounds: Aabb, color: HexColor) {
        let min = project(bounds.lower.into(), self.origin);
        let max = project(bounds.upper.into(), self.origin);
        self.gizmos
            .rect_2d(min.midpoint(max), max - min, rgb(color));
    }
}

fn polygon(
    gizmos: &mut Gizmos<BoxddGizmoConfigGroup>,
    transform: Transform,
    vertices: &[boxdd::Vec2],
    radius: f32,
    color: HexColor,
) {
    if radius <= 0.0 || vertices.len() < 2 {
        gizmos.lineloop_2d(
            vertices
                .iter()
                .map(|&vertex| point(transform, bevy(vertex))),
            rgb(color),
        );
        return;
    }
    let len = vertices.len();
    let outward = |edge: Vec2| -edge.perp().normalize_or_zero();
    let outline = vertices.iter().enumerate().flat_map(|(i, &vertex)| {
        let start = outward(bevy(vertex - vertices[(i + len - 1) % len]));
        let end = outward(bevy(vertices[(i + 1) % len] - vertex));
        let arc = start.angle_to(end);
        (0..=6).map(move |sample| {
            let offset = Rot2::radians(arc * sample as f32 / 6.0) * start * radius;
            point(transform, bevy(vertex) + offset)
        })
    });
    gizmos.lineloop_2d(outline, rgb(color));
}

fn point(transform: Transform, point: Vec2) -> Vec2 {
    transform.transform_point(point.extend(0.0)).truncate()
}

fn rgb(color: HexColor) -> Color {
    let [r, g, b] = color.to_rgb_u8();
    Color::srgb_u8(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use bevy_app::FixedUpdate;

    #[test]
    fn streams_shapes_and_joint_extras() {
        let mut app = App::new();
        app.add_plugins((BoxddPhysicsPlugin::default(), BoxddDebugDrawPlugin));
        let ground = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                ChainCollider::open([Vec2::X, Vec2::NEG_X]),
            ))
            .id();
        let shapes = [
            Collider::circle(0.25),
            Collider::square(0.5),
            Collider::rounded_rectangle(0.5, 0.5, 0.1),
            Collider::capsule(Vec2::NEG_Y, Vec2::Y, 0.25),
            Collider::capsule(Vec2::ZERO, Vec2::ZERO, 0.25),
            Collider::segment(Vec2::NEG_X, Vec2::X),
            Collider::convex_polygon([Vec2::NEG_X, Vec2::X, Vec2::Y], 0.0),
        ];
        let mut bodies = Vec::new();
        for (i, shape) in shapes.into_iter().enumerate() {
            bodies.push(
                app.world_mut()
                    .spawn((
                        RigidBody::Dynamic,
                        shape,
                        Transform::from_xyz(3.0 * i as f32, 4.0, 0.0),
                    ))
                    .id(),
            );
        }
        app.world_mut().spawn(MoverJoint::new(ground, bodies[0]));
        app.world_mut().spawn(PogoJoint::new(ground, bodies[1]));
        app.world_mut().spawn(RevoluteJoint::new(ground, bodies[2]));
        app.world_mut().resource_mut::<BoxddGizmoOptions>().draw =
            DebugDrawOptions::default().joints(true).joint_extras(true);
        app.add_systems(
            PostUpdate,
            |physics: Res<BoxddPhysicsWorld>,
             options: Res<BoxddGizmoOptions>,
             mut gizmos: Gizmos<BoxddGizmoConfigGroup>| {
                draw(&physics, &options, &mut gizmos);
                assert!(!gizmos.buffer().list_positions.is_empty());
                assert!(!gizmos.buffer().strip_positions.is_empty());
                let mut drawer = GizmoDrawer {
                    gizmos: &mut gizmos,
                    origin: Position::ZERO,
                    annotation_unit: 0.015,
                };
                drawer.draw_solid_capsule(Position::ZERO, Position::ZERO, 0.25, HexColor::WHITE);
            },
        );
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut().run_schedule(PostUpdate);
    }
}
