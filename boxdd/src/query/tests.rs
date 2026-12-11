use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};

use super::*;
use crate::{BodyId, Circle, Polygon, Rot, WorldDef};

pub(crate) fn make_body(
    world: &mut World,
    position: impl Into<Position>,
    body_type: ffi::b2BodyType,
) -> BodyId {
    let mut def = unsafe { ffi::b2DefaultBodyDef() };
    def.position = position.into().into();
    def.type_ = body_type;
    world.wrap_body(unsafe { ffi::b2CreateBody(world.raw(), &def) })
}

fn make_circle(world: &mut World, body: BodyId, category: u64) -> ShapeId {
    let mut def = unsafe { ffi::b2DefaultShapeDef() };
    def.filter.categoryBits = category;
    let circle = Circle::unit(1.0);
    world.wrap_shape(unsafe { ffi::b2CreateCircleShape(body.into_raw(), &def, &circle.into()) })
}

fn circles(origin: Position) -> (World, ShapeId, ShapeId) {
    let mut world = World::new(WorldDef::default());
    let static_body = make_body(
        &mut world,
        origin + 2.0 * Vec2::X,
        ffi::b2BodyType_b2_staticBody,
    );
    let dynamic_body = make_body(
        &mut world,
        origin + 6.0 * Vec2::X,
        ffi::b2BodyType_b2_dynamicBody,
    );
    let near = make_circle(&mut world, static_body, 0b01);
    let far = make_circle(&mut world, dynamic_body, 0b10);
    (world, near, far)
}

#[test]
fn world_overlap_filter_and_proxy_geometry() {
    let origin = Position::new(12.0, -3.0);
    let (world, near, far) = circles(origin);
    let aabb = Aabb::new([0.0, -1.5], [8.0, 1.5]);
    let filter = QueryFilter::all();
    let mut out = Vec::with_capacity(8);
    let capacity = out.capacity();

    let stats = world.overlap_aabb_into(origin, aabb, filter, &mut out);
    assert_eq!(out.len(), 2);
    assert!(out.contains(&near) && out.contains(&far));
    assert_eq!(stats.leaf_visits, 2);
    assert!(stats.node_visits > 0);
    assert_eq!(
        world.overlap_aabb_all(origin, aabb, filter.mask_bits(0b10)),
        [far]
    );

    let proxy = ShapeProxy::from_circle(&Circle::unit(0.2));
    let center = origin + 2.0 * Vec2::X;
    world.overlap_shape_into(center, &proxy, filter, &mut out);
    assert_eq!(out, [near]);
    assert_eq!(out.capacity(), capacity);
    assert_eq!(world.overlap_shape_all(center, &proxy, filter), [near]);

    let corner = center + Vec2::splat(0.9);
    let corner_bounds = Aabb::from_center_half_extents(Vec2::ZERO, [0.2, 0.2]);
    assert_eq!(
        world.overlap_aabb_all(corner, corner_bounds, filter),
        [near]
    );
    assert!(world.overlap_shape_all(corner, &proxy, filter).is_empty());
}

#[test]
fn stopping_world_queries_stops_user_callbacks_across_body_types() {
    let (world, _, _) = circles(Position::ZERO);
    let aabb = Aabb::new([0.0, -2.0], [8.0, 2.0]);
    let proxy = ShapeProxy::from_polygon(&Polygon::offset_box(4.0, 2.0, [4.0, 0.0], Rot::IDENTITY));
    let mut visits = 0;
    world.overlap_aabb([0.0_f32, 0.0], aabb, QueryFilter::all(), |_| {
        visits += 1;
        false
    });
    assert_eq!(visits, 1);
    assert_eq!(
        world
            .overlap_shape_all(Position::ZERO, &proxy, QueryFilter::all())
            .len(),
        2
    );
    visits = 0;
    world.overlap_shape(Position::ZERO, &proxy, QueryFilter::all(), |_| {
        visits += 1;
        false
    });
    assert_eq!(visits, 1);

    let mover = Capsule::new([1.5, 1.2], [6.5, 1.2], 0.5);
    let mut planes = Vec::new();
    world.collide_mover_into(Position::ZERO, &mover, QueryFilter::all(), &mut planes);
    assert_eq!(planes.len(), 2);
    visits = 0;
    world.collide_mover(Position::ZERO, &mover, QueryFilter::all(), |_, _| {
        visits += 1;
        false
    });
    assert_eq!(visits, 1);
}

#[test]
fn world_ray_controls_and_closest_stats() {
    let (world, near, far) = circles(Position::ZERO);
    let translation = (10.0, 0.0);
    let filter = QueryFilter::all();
    let (hit, stats) = world.cast_ray_closest_with_stats(Vec2::ZERO, translation, filter);
    let hit = hit.unwrap();
    assert_eq!(hit.shape_id, near);
    assert_eq!(hit.normal, -Vec2::X);
    assert_eq!(hit.point, Position::new(1.0, 0.0));
    assert_eq!(hit.fraction, 0.1);
    assert_eq!(hit.node_visits, stats.node_visits);
    assert_eq!(hit.leaf_visits, stats.leaf_visits);
    assert!(stats.leaf_visits > 0);
    let (miss, stats) = world.cast_ray_closest_with_stats([0.0_f32, 3.0], translation, filter);
    assert!(miss.is_none());
    assert!(stats.node_visits > 0);
    assert_eq!(stats.leaf_visits, 0);

    let hits = world.cast_ray_all(Position::ZERO, translation, filter);
    assert_eq!(hits.len(), 2);
    assert!(
        hits.iter()
            .any(|hit| hit.shape_id == far && hit.fraction == 0.5)
    );
    assert_eq!(
        world
            .cast_ray_closest([2.0_f32, 0.0], translation, filter)
            .unwrap()
            .shape_id,
        far
    );
    assert!(
        world
            .cast_ray_all([2.0_f32, 0.0], translation, filter)
            .iter()
            .any(|hit| { hit.shape_id == near && hit.fraction == 0.0 && hit.normal == Vec2::ZERO })
    );

    let mut visited = Vec::new();
    world.cast_ray(Position::ZERO, translation, filter, |hit| {
        visited.push(hit.shape_id);
        if hit.shape_id == near {
            CastControl::Ignore
        } else {
            CastControl::Terminate
        }
    });
    assert_eq!(visited, [near, far]);
    for control in [CastControl::Terminate, CastControl::Clip(0.15)] {
        visited.clear();
        world.cast_ray(Position::ZERO, translation, filter, |hit| {
            visited.push(hit.shape_id);
            control
        });
        assert_eq!(visited, [near]);
    }
}

#[test]
fn continuing_after_a_clip_preserves_it_across_body_types() {
    let (mut world, _, far) = circles(Position::ZERO);
    let body = make_body(&mut world, [4.0_f32, 0.0], ffi::b2BodyType_b2_staticBody);
    make_circle(&mut world, body, 1);
    let mut seen = Vec::new();
    world.cast_ray(Position::ZERO, [10.0, 0.0], QueryFilter::all(), |hit| {
        seen.push(hit.shape_id);
        if seen.len() == 1 {
            CastControl::Clip(0.4)
        } else {
            CastControl::Continue
        }
    });
    assert_eq!(seen.len(), 2);
    assert!(!seen.contains(&far));
}

#[test]
fn world_shape_cast_reuses_the_ray_buffer() {
    let origin = Position::new(8.0, 5.0);
    let (world, near, far) = circles(origin);
    let proxy = ShapeProxy::from_circle(&Circle::unit(0.5));
    let mut hits = Vec::with_capacity(8);
    let capacity = hits.capacity();
    world.cast_ray_into(origin, [10.0, 0.0], QueryFilter::all(), &mut hits);
    assert_eq!(hits.len(), 2);
    let stats = world.cast_shape_into(
        origin,
        &proxy,
        [10.0, 0.0],
        QueryFilter::all().mask_bits(2),
        &mut hits,
    );
    assert_eq!(stats.leaf_visits, 1);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].shape_id, far);
    assert_eq!(hits[0].point, origin + 5.0 * Vec2::X);
    assert_eq!(hits[0].normal, -Vec2::X);
    assert!((hits[0].fraction - 0.45).abs() < 0.002);
    assert_eq!(hits.capacity(), capacity);
    let all = world.cast_shape_all(origin, &proxy, [10.0, 0.0], QueryFilter::all());
    assert_eq!(all.len(), 2);
    assert!(
        all.iter()
            .any(|hit| hit.shape_id == near && hit.fraction < 0.1)
    );
}

#[test]
fn mover_cast_collision_and_plane_solver() {
    let (world, near, _) = circles(Position::new(10.0, 1.0));
    let mover = Capsule::new([0.0, -0.5], [0.0, 0.5], 0.5);
    let filter = QueryFilter::all().mask_bits(1);
    let fraction = world.cast_mover((8.0_f32, 1.0), &mover, [10.0, 0.0], filter);
    assert!((fraction - 0.25).abs() < 0.002);
    assert_eq!(
        world.cast_mover([8.0_f32, 1.0], &mover, [-10.0, 0.0], filter),
        1.0
    );

    let mut collisions = Vec::with_capacity(4);
    let capacity = collisions.capacity();
    world.collide_mover_into([10.75_f32, 1.0], &mover, filter, &mut collisions);
    assert_eq!(collisions.len(), 1);
    let (shape, collision) = collisions[0];
    assert_eq!(shape, near);
    assert!(collision.hit);
    assert_eq!(collision.plane.normal, -Vec2::X);
    assert_eq!(collision.point, 1.25 * Vec2::X);
    let mut planes = [CollisionPlane::rigid(collision.plane)];
    let result = solve_planes((0.5, 2.0), &mut planes);
    assert!((result.translation.x + 0.25).abs() < 0.01);
    assert_eq!(result.translation.y, 2.0);
    assert!(planes[0].push > 0.5);
    assert_eq!(clip_vector([4.0, 2.0], &planes), Vec2::new(0.0, 2.0));
    planes[0].clip_velocity = false;
    assert_eq!(clip_vector([4.0, 2.0], &planes), Vec2::new(4.0, 2.0));
    assert_eq!(
        solve_planes([0.5, 2.0], &mut []).translation,
        Vec2::new(0.5, 2.0)
    );

    world.collide_mover_into(Position::ZERO, &mover, filter, &mut collisions);
    assert!(collisions.is_empty());
    assert_eq!(collisions.capacity(), capacity);
}

#[test]
fn world_callbacks_resume_the_first_panic_and_leave_the_world_usable() {
    let (world, near, _) = circles(Position::ZERO);
    let filter = QueryFilter::all();
    let aabb = Aabb::new([0.0, -2.0], [8.0, 2.0]);
    let proxy = ShapeProxy::from_circle(&Circle::unit(0.5));
    let mover = Capsule::new([0.0, -0.5], [0.0, 0.5], 0.5);
    let assert_panic = |result: std::thread::Result<()>| {
        assert_eq!(*result.unwrap_err().downcast::<u32>().unwrap(), 101);
        assert_eq!(
            world.overlap_aabb_all(Position::ZERO, aabb, filter).len(),
            2
        );
    };
    let mut calls = 0;
    assert_panic(catch_unwind(AssertUnwindSafe(|| {
        world.overlap_aabb(Position::ZERO, aabb, filter, |_| {
            calls += 1;
            panic_any(101_u32);
        });
    })));
    assert_eq!(calls, 1);
    assert_panic(catch_unwind(AssertUnwindSafe(|| {
        world.overlap_shape([2.0_f32, 0.0], &proxy, filter, |_| panic_any(101_u32));
    })));
    assert_panic(catch_unwind(AssertUnwindSafe(|| {
        world.cast_ray(Position::ZERO, [10.0, 0.0], filter, |_| panic_any(101_u32));
    })));
    assert_panic(catch_unwind(AssertUnwindSafe(|| {
        world.cast_shape(Position::ZERO, &proxy, [10.0, 0.0], filter, |_| {
            panic_any(101_u32)
        });
    })));
    assert_panic(catch_unwind(AssertUnwindSafe(|| {
        world.collide_mover([0.75_f32, 0.0], &mover, filter, |shape, _| {
            assert_eq!(shape, near);
            panic_any(101_u32);
        });
    })));
}

#[cfg(feature = "double-precision")]
#[test]
fn world_cast_hit_preserves_a_far_origin() {
    let origin = Position::new(10_000_000.25, -10_000_000.25);
    let (world, near, _) = circles(origin);
    let filter = QueryFilter::all().mask_bits(1);
    let hit = world
        .cast_ray_closest(origin.to_array(), [10.0, 0.0], filter)
        .unwrap();
    assert_eq!(hit.shape_id, near);
    assert_eq!(hit.point, origin + Vec2::X);
    assert_eq!(
        world.cast_ray_all(origin, [10.0, 0.0], filter)[0].point,
        hit.point
    );
    let proxy = ShapeProxy::from_circle(&Circle::unit(0.5));
    assert_eq!(
        world.overlap_shape_all(origin + 2.0 * Vec2::X, &proxy, filter),
        [near]
    );
}
