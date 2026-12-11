//! Optional Bevy gizmo rendering of Box2D diagnostics.

use bevy_app::{App, Plugin, PostUpdate};
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_gizmos::{
    AppGizmoBuilder,
    prelude::{GizmoConfigGroup, GizmoPrimitive2d, Gizmos},
};
use bevy_math::{Isometry2d, Rot2, Vec2, primitives::Capsule2d};
use bevy_reflect::Reflect;
use bevy_transform::components::Transform;

use crate::{BoxddDebugDrawCommand as Draw, BoxddPhysicsWorld, DebugDrawOptions, HexColor};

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
    if !gizmos.config.enabled {
        return;
    }
    for command in physics.debug_draw_collect(options.draw) {
        match command {
            Draw::Polygon {
                transform,
                vertices,
                color,
            } => polygon(&mut gizmos, transform, &vertices, 0.0, color),
            Draw::SolidPolygon {
                transform,
                vertices,
                radius,
                color,
            } => polygon(&mut gizmos, transform, &vertices, radius, color),
            Draw::Circle {
                center,
                radius,
                color,
            } => {
                gizmos.circle_2d(center, radius, rgb(color));
            }
            Draw::SolidCircle {
                transform,
                center,
                radius,
                color,
            } => {
                let center = point(transform, center);
                gizmos.circle_2d(center, radius, rgb(color));
                gizmos.line_2d(
                    center,
                    center + (transform.rotation * Vec2::X.extend(0.0)).truncate() * radius,
                    rgb(color),
                );
            }
            Draw::SolidCapsule {
                start,
                end,
                radius,
                color,
            } => {
                let delta = end - start;
                if delta.length_squared() <= f32::EPSILON * f32::EPSILON {
                    gizmos.circle_2d(start, radius, rgb(color));
                    continue;
                }
                let rotation = Rot2::radians(Vec2::Y.angle_to(delta));
                let frame = Isometry2d::new(start.midpoint(end), rotation);
                gizmos.primitive_2d(&Capsule2d::new(radius, delta.length()), frame, rgb(color));
            }
            Draw::Line { start, end, color } => gizmos.line_2d(start, end, rgb(color)),
            Draw::Transform(transform) => {
                let start = transform.translation.truncate();
                let length = 10.0 * options.annotation_unit;
                gizmos.line_2d(
                    start,
                    point(transform, Vec2::X * length),
                    Color::srgb(1.0, 0.0, 0.0),
                );
                gizmos.line_2d(
                    start,
                    point(transform, Vec2::Y * length),
                    Color::srgb(0.0, 1.0, 0.0),
                );
            }
            Draw::Point {
                position,
                size,
                color,
            } => gizmos.cross_2d(position, options.annotation_unit * size, rgb(color)),
            Draw::String {
                position,
                text,
                color,
            } => gizmos.text_2d(
                position,
                &text,
                12.0 * options.annotation_unit,
                Vec2::ZERO,
                rgb(color),
            ),
            Draw::Bounds { bounds, color } => gizmos.rect_2d(
                bounds.min.midpoint(bounds.max),
                bounds.max - bounds.min,
                rgb(color),
            ),
        }
    }
}

fn polygon(
    gizmos: &mut Gizmos<BoxddGizmoConfigGroup>,
    transform: Transform,
    vertices: &[Vec2],
    radius: f32,
    color: HexColor,
) {
    if radius <= 0.0 || vertices.len() < 2 {
        gizmos.lineloop_2d(vertices.iter().map(|&v| point(transform, v)), rgb(color));
        return;
    }
    let len = vertices.len();
    let outward = |edge: Vec2| -edge.perp().normalize_or_zero();
    let outline = vertices.iter().enumerate().flat_map(|(i, &vertex)| {
        let start = outward(vertex - vertices[(i + len - 1) % len]);
        let end = outward(vertices[(i + 1) % len] - vertex);
        let arc = start.angle_to(end);
        (0..=6).map(move |sample| {
            let offset = Rot2::radians(arc * sample as f32 / 6.0) * start * radius;
            point(transform, vertex + offset)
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
