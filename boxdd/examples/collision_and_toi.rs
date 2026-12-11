//! Run narrow-phase collision and time-of-impact queries without a world.

use boxdd::{
    Circle, DistanceInput, Polygon, RayCastInput, Rot, ShapeCastPairInput, ShapeProxy,
    SimplexCache, Sweep, ToiInput, ToiState, Transform, Vec2, cast_ray_polygon, cast_shape,
    collide_polygon_and_circle, collide_polygons, shape_distance, time_of_impact,
};

fn main() {
    let block = Polygon::square(0.5);
    let disk = Circle::unit(0.5);
    let touching = Transform::new([-0.85, 0.0], Rot::IDENTITY);
    // The pose of the second shape and the resulting manifold use the block's frame.
    let disk_contact = collide_polygon_and_circle(&block, &disk, touching);
    let block_contact = collide_polygons(&block, &block, touching);

    let block_proxy = ShapeProxy::from_polygon(&block);
    let disk_proxy = ShapeProxy::from_circle(&disk);
    let start = Transform::new([-3.0, 0.0], Rot::IDENTITY);
    let input = DistanceInput::new(block_proxy, disk_proxy, start).with_radii(true);
    let mut cache = SimplexCache::new();
    let far = shape_distance(input, &mut cache);
    // Keep one cache per shape pair as the poses change.
    let closer = shape_distance(
        DistanceInput {
            transform_b_in_a: Transform::new([-2.5, 0.0], Rot::IDENTITY),
            ..input
        },
        &mut cache,
    );

    let translation = Vec2::new(4.0, 0.0);
    let ray = cast_ray_polygon(&block, RayCastInput::new(start.p, translation));
    let cast = cast_shape(ShapeCastPairInput::new(
        block_proxy,
        disk_proxy,
        start,
        translation,
    ));
    let fixed = Sweep::new(
        Vec2::ZERO,
        Vec2::ZERO,
        Vec2::ZERO,
        Rot::IDENTITY,
        Rot::IDENTITY,
    );
    let moving = Sweep::new(
        Vec2::ZERO,
        start.p,
        start.p + translation,
        Rot::IDENTITY,
        Rot::IDENTITY,
    );
    let toi = time_of_impact(ToiInput::new(block_proxy, disk_proxy, fixed, moving));
    assert!(ray.hit && cast.hit);
    assert_eq!(toi.state, ToiState::Hit);

    println!(
        "Contact points for disk and box: {} and {}",
        disk_contact.points().len(),
        block_contact.points().len()
    );
    println!(
        "Surface gap shrank from {:.2} to {:.2} m",
        far.distance, closer.distance
    );
    println!(
        "Ray {:.3}, shape cast {:.3}, TOI {:.3}",
        ray.fraction, cast.fraction, toi.fraction
    );
}
