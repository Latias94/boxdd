//! Use shared world queries with visitors and reusable result buffers.

use boxdd::{
    Aabb, BodyDef, CastControl, Circle, Filter, Position, QueryFilter, ShapeDef, ShapeProxy, Vec2,
    World,
};

fn inspect(world: &World, origin: Position) {
    let filter = QueryFilter::all();
    let bounds = Aabb::new([0.0, -1.5], [8.0, 1.5]);
    let probe = ShapeProxy::from_circle(&Circle::unit(0.4));
    let near_center = origin + 2.0 * Vec2::X;

    // AABBs test broad-phase bounds. A shape overlap tests the actual geometry.
    let mut broad_count = 0;
    world.overlap_aabb(origin, bounds, filter, |_| {
        broad_count += 1;
        true
    });
    let mut exact_count = 0;
    world.overlap_shape(near_center, &probe, filter, |_| {
        exact_count += 1;
        true
    });

    let mut overlaps = Vec::with_capacity(4);
    world.overlap_aabb_into(origin, bounds, filter.mask_bits(0b10), &mut overlaps);
    let far_count = overlaps.len();
    world.overlap_shape_into(near_center, &probe, filter, &mut overlaps);
    assert_eq!(overlaps.len(), exact_count);

    let translation = 10.0 * Vec2::X;
    let closest = world
        .cast_ray_closest(origin, translation, filter)
        .expect("near circle");
    let mut other_hit = None;
    world.cast_ray(origin, translation, filter, |hit| {
        let shape = world.shape(hit.shape_id).expect("live ray hit");
        if shape.id() == closest.shape_id {
            CastControl::Ignore
        } else {
            other_hit = Some((hit.fraction, shape.body().name()));
            CastControl::Terminate
        }
    });

    let mut sweep_fraction = 1.0_f32;
    world.cast_shape(origin, &probe, translation, filter, |hit| {
        // Shorten the remaining sweep each time it finds a closer hit.
        sweep_fraction = sweep_fraction.min(hit.fraction);
        CastControl::Clip(sweep_fraction)
    });

    let mut hits = Vec::with_capacity(4);
    world.cast_ray_into(origin, translation, filter, &mut hits);
    let ray_count = hits.len();
    world.cast_shape_into(origin, &probe, translation, filter, &mut hits);
    println!(
        "Found {broad_count} bounds overlaps, {exact_count} exact, and {far_count} after masking"
    );
    let (other_fraction, name) = other_hit.expect("far circle");
    println!(
        "Ray fractions {:.2} and {other_fraction:.2} ({name}, {ray_count} hits). Closest sweep {sweep_fraction:.2} ({} hits).",
        closest.fraction,
        hits.len(),
    );
}

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let origin = Position::new(12.0, -3.0);
    for (category, offset, name) in [(0b01, 2.0, "near"), (0b10, 6.0, "far")] {
        let body = world.create_body(
            BodyDef::static_body()
                .position(origin + offset * Vec2::X)
                .name(name),
        );
        let shape = ShapeDef::default().filter(Filter::default().category_bits(category));
        world.create_circle_shape(body, shape, Circle::unit(1.0))?;
    }

    inspect(&world, origin);
    Ok(())
}
