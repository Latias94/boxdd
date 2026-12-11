use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};

use super::*;
use crate::{BodyDef, BodyId, BodyType, Circle, Filter, Polygon, Rot, ShapeDef, WorldDef};

fn make_body(world: &mut World, position: impl Into<Position>, body_type: BodyType) -> BodyId {
    world.create_body(BodyDef::default().body_type(body_type).position(position))
}

fn make_circle(world: &mut World, body: BodyId, category: u64) -> ShapeId {
    let def = ShapeDef::default().filter(Filter::default().category_bits(category));
    world
        .create_circle_shape(body, def, Circle::unit(1.0))
        .unwrap()
}

fn circles(origin: Position) -> (World, ShapeId, ShapeId) {
    let mut world = World::new(WorldDef::default());
    let static_body = make_body(&mut world, origin + 2.0 * Vec2::X, BodyType::Static);
    let dynamic_body = make_body(&mut world, origin + 6.0 * Vec2::X, BodyType::Dynamic);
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
fn spatial_callbacks_can_inspect_shapes_and_bodies() {
    let (world, near, far) = circles(Position::ZERO);
    let filter = QueryFilter::all();
    let translation = 10.0 * Vec2::X;
    let bounds = Aabb::new([0.0, -2.0], [8.0, 2.0]);
    let probe = ShapeProxy::from_circle(&Circle::unit(0.25));
    let inspect = |id| {
        assert!(world.is_shape_valid(id));
        let shape = world.shape(id).unwrap();
        let body = world.body(shape.body_id()).unwrap();
        assert_eq!(shape.body().id(), body.id());
        assert_eq!(body.shapes(), [id]);
        assert!(world.gravity().is_finite());
    };
    let mut ray_hits = Vec::new();
    world.cast_ray(Position::ZERO, translation, filter, |hit| {
        inspect(hit.shape_id);
        ray_hits.push(hit.shape_id);
        CastControl::Continue
    });
    assert_eq!(ray_hits, [near, far]);

    let overlaps = world.overlap_aabb(Position::ZERO, bounds, filter, |id| {
        inspect(id);
        true
    });
    assert_eq!(overlaps.leaf_visits, 2);
    world.overlap_shape(2.0 * Vec2::X, &probe, filter, |id| {
        inspect(id);
        true
    });
    world.cast_shape(Position::ZERO, &probe, translation, filter, |hit| {
        inspect(hit.shape_id);
        CastControl::Continue
    });
    let mover = Capsule::new([1.5, 1.2], [6.5, 1.2], 0.5);
    world.collide_mover(Position::ZERO, &mover, filter, |id, _| {
        inspect(id);
        true
    });
    assert_eq!(
        world
            .collide_mover_all(Position::ZERO, &mover, filter)
            .len(),
        2
    );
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
fn invalid_clip_values_cannot_extend_a_cast_to_another_body_type() {
    let (mut world, _, far) = circles(Position::ZERO);
    let body = make_body(&mut world, [4.0_f32, 0.0], BodyType::Static);
    make_circle(&mut world, body, 1);
    for continuation in [
        CastControl::Continue,
        CastControl::Clip(f32::NAN),
        CastControl::Clip(100.0),
    ] {
        let mut seen = Vec::new();
        world.cast_ray(Position::ZERO, [10.0, 0.0], QueryFilter::all(), |hit| {
            seen.push(hit.shape_id);
            if seen.len() == 1 {
                CastControl::Clip(0.4)
            } else {
                continuation
            }
        });
        assert_eq!(seen.len(), 2);
        assert!(!seen.contains(&far));
    }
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
fn mover_and_plane_solver_reject_invalid_inputs() {
    let (world, _, _) = circles(Position::ZERO);
    let filter = QueryFilter::all();
    let invalid_center = Capsule::new([f32::NAN, 0.0], Vec2::Y, 0.5);
    let negative_radius = Capsule::new(Vec2::ZERO, Vec2::Y, -0.5);
    assert!(
        catch_unwind(AssertUnwindSafe(|| {
            world.cast_mover(Position::ZERO, &invalid_center, Vec2::X, filter)
        }))
        .is_err()
    );
    for mover in [invalid_center, negative_radius] {
        assert!(
            catch_unwind(AssertUnwindSafe(|| {
                world.collide_mover_all(Position::ZERO, &mover, filter)
            }))
            .is_err()
        );
    }
    let plane = CollisionPlane::rigid(Plane::new(Vec2::Y, 0.0));
    for invalid in [
        CollisionPlane {
            push_limit: -1.0,
            ..plane
        },
        CollisionPlane {
            plane: Plane::new(Vec2::Y, f32::NAN),
            ..plane
        },
    ] {
        assert!(catch_unwind(|| solve_planes(Vec2::Y, &mut [invalid])).is_err());
    }
    assert!(catch_unwind(|| solve_planes([f32::NAN, 0.0], &mut [plane])).is_err());
    assert!(catch_unwind(|| clip_vector([f32::INFINITY, 0.0], &[plane])).is_err());
}

#[cfg(feature = "double-precision")]
#[test]
fn broad_phase_queries_reject_an_origin_that_narrows_to_infinity() {
    let world = World::default();
    let origin = Position::new(1.0e40, 0.0);
    let filter = QueryFilter::all();
    let proxy = ShapeProxy::from_circle(&Circle::unit(0.5));
    let mover = Capsule::new(Vec2::ZERO, Vec2::Y, 0.5);
    let aabb = Aabb::new(-Vec2::X, Vec2::Y);
    for query in [
        catch_unwind(AssertUnwindSafe(|| {
            drop(world.overlap_aabb_all(origin, aabb, filter))
        })),
        catch_unwind(AssertUnwindSafe(|| {
            drop(world.overlap_shape_all(origin, &proxy, filter))
        })),
        catch_unwind(AssertUnwindSafe(|| {
            drop(world.cast_ray_all(origin, Vec2::X, filter))
        })),
        catch_unwind(AssertUnwindSafe(|| {
            drop(world.cast_shape_all(origin, &proxy, Vec2::X, filter))
        })),
        catch_unwind(AssertUnwindSafe(|| {
            drop(world.collide_mover_all(origin, &mover, filter))
        })),
    ] {
        assert!(query.is_err());
    }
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
