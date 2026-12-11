//! Maintain opaque broad-phase proxies and query them without a physics world.

use boxdd::{Aabb, DynamicTree, TreeBoxCastInput, TreeRayCastInput, Vec2};

fn main() {
    let mut tree = DynamicTree::default();
    let solid = 0b01;
    let decoration = 0b10;
    let half_size = Vec2::splat(0.5);
    let fixed = tree.create_proxy(
        Aabb::from_center_half_extents([2.0, 0.0], half_size),
        solid,
        101,
    );
    let moving = tree.create_proxy(
        Aabb::from_center_half_extents([5.0, 3.0], half_size),
        decoration,
        202,
    );

    tree.move_proxy(
        moving,
        Aabb::from_center_half_extents([5.0, 0.65], half_size),
    );
    tree.set_category_bits(moving, solid);
    let rebuilt = tree.rebuild(true);
    // The opaque proxy IDs and associated payloads survive the rebuild.
    assert_eq!(tree.user_data(fixed), 101);
    assert_eq!(tree.user_data(moving), 202);

    let mut candidates = Vec::with_capacity(8);
    tree.overlap_aabb_into(Aabb::new([0.0, -1.0], [8.0, 2.0]), solid, &mut candidates);
    let overlaps = candidates.len();
    tree.overlap_aabb_unfiltered_into(Aabb::new([0.0, -1.0], [8.0, 2.0]), &mut candidates);
    assert_eq!(candidates.len(), overlaps);

    // Casts return AABB candidates. An application can then test its actual geometry.
    let translation = 8.0 * Vec2::X;
    tree.cast_ray_into(
        TreeRayCastInput::new(Vec2::ZERO, translation),
        solid,
        &mut candidates,
    );
    let ray_candidates = candidates.len();
    let start_box = Aabb::from_center_half_extents(Vec2::ZERO, [0.25, 0.25]);
    tree.cast_box_into(
        TreeBoxCastInput::new(start_box, translation),
        solid,
        &mut candidates,
    );
    let box_candidates = candidates.len();

    tree.destroy_proxy(moving);
    assert!(!tree.is_valid(moving));
    println!(
        "Rebuilt {rebuilt} leaves and retained {} proxy after deletion",
        tree.proxy_count()
    );
    println!(
        "Found {overlaps} overlap, {ray_candidates} ray, and {box_candidates} box cast candidates"
    );
}
