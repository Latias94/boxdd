//! Author one-sided terrain and weld polygon tiles into a closed contour.

use boxdd::{
    BodyDef, ChainDef, ChainStatus, Polygon, Position, QueryFilter, Rot, SurfaceMaterial, World,
    compute_chains,
};

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let ground = world.create_body(BodyDef::static_body());

    // Walk right to left to put the solid face above the terrain. Open chains
    // extend the end edges with ghost vertices for smooth transitions.
    let terrain = ChainDef::new([[6.0, 0.0], [2.0, 0.0], [-1.0, 1.0], [-6.0, 1.0]])
        .material(SurfaceMaterial::default().friction(0.8));
    let terrain_id = world.create_chain(ground, terrain)?;

    // The tiles overlap by 0.002 m at the seam. Welding within 0.01 m makes
    // the two inner edges coincide so the builder can cancel them.
    let tile = Polygon::try_box(1.0, 0.5)?;
    let neighbor = Polygon::try_offset_box(1.0, 0.5, [1.998, 0.0], Rot::IDENTITY)?;
    let result = compute_chains(&[tile, neighbor], 0.01)?;
    assert_eq!(result.status, ChainStatus::Success);
    assert_eq!(result.chains.len(), 1);
    let contour = result
        .chains
        .into_iter()
        .next()
        .expect("one welded contour");
    let base = world.create_body(BodyDef::static_body().position(Position::new(12.0, 0.0)));
    let loop_id = world.create_chain(base, ChainDef::new(contour.points).is_loop(true))?;

    let hit = world
        .cast_ray_closest(Position::new(12.0, 3.0), [0.0, -6.0], QueryFilter::all())
        .expect("ray hit the top of the loop");
    assert_eq!(
        world
            .shape(hit.shape_id)
            .expect("chain segment")
            .parent_chain(),
        Some(loop_id)
    );

    // Same-direction duplicate edges report Overlap instead of canceling.
    let duplicate_status = compute_chains(&[tile, tile], 0.01)?.status;
    assert_eq!(duplicate_status, ChainStatus::Overlap);
    println!(
        "Terrain has {} segments. Welded loop has {} segments. Duplicate tiles report {duplicate_status:?}.",
        world.chain(terrain_id).expect("terrain").segment_count(),
        world.chain(loop_id).expect("welded loop").segment_count(),
    );
    Ok(())
}
