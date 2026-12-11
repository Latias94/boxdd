use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use boxdd::body::{BodyDef, BodyRef, BodyType};
use boxdd::events::{SensorBeginTouchEvent, SensorEndTouchEvent};
use boxdd::shapes::{ChainDef, ChainRef, ChainStatus, ShapeDef, ShapeRef, compute_chains};
use boxdd::world::extras::ExplosionDef;
use boxdd::{
    Capsule, ChainSegment, Circle, Error, Filter, MassData, Polygon, Position, Rot, Segment,
    ShapeType, SurfaceMaterial, Transform, Vec2, World, WorldDef, WorldTransform,
};

const DT: f32 = 1.0 / 60.0;

static_assertions::assert_impl_all!(BodyRef<'static>: Copy);
static_assertions::assert_impl_all!(ShapeRef<'static>: Copy);
static_assertions::assert_impl_all!(ChainRef<'static>: Copy);

#[test]
fn bodies_share_reads_and_expose_motion_and_mass_properties() {
    let mut world = World::new(WorldDef::default().gravity(Vec2::ZERO));
    let body = world.create_body(
        BodyDef::dynamic()
            .position((2.0_f32, 3.0))
            .name("123456789é")
            .is_bullet(true)
            .enable_sleeping(false)
            .safety_factor(0.25),
    );
    let platform = world.create_body(BodyDef::kinematic().position(Position::new(10.0, 0.0)));
    let shape = world
        .create_circle_shape(body, ShapeDef::default(), Circle::unit(0.5))
        .unwrap();

    let dynamic = world.body(body).unwrap();
    let kinematic = world.body(platform).unwrap();
    let circle = world.shape(shape).unwrap();
    assert_eq!(dynamic.body_type(), BodyType::Dynamic);
    assert_eq!(kinematic.body_type(), BodyType::Kinematic);
    assert_eq!(dynamic.name(), "123456789");
    assert_eq!(dynamic.position(), Position::new(2.0, 3.0));
    assert_eq!(dynamic.world_point([1.0, 0.0]), Position::new(3.0, 3.0));
    assert_eq!(dynamic.local_point(Position::new(3.0, 3.0)), Vec2::X);
    assert_eq!(dynamic.local_vector([0.0, 1.0]), Vec2::Y);
    assert_eq!(dynamic.world_vector([1.0, 0.0]), Vec2::X);
    assert_eq!(dynamic.local_center_of_mass(), Vec2::ZERO);
    assert_eq!(dynamic.world_center_of_mass(), dynamic.position());
    assert_eq!(dynamic.safety_factor(), 0.25);
    assert!(dynamic.is_bullet() && dynamic.is_awake() && dynamic.is_enabled());
    assert!(!dynamic.is_sleeping_enabled());
    assert_eq!(dynamic.shape_count(), 1);
    assert_eq!(dynamic.shapes(), [shape]);
    assert_eq!(circle.body_id(), dynamic.id());
    assert_eq!(dynamic.mass_data(), circle.mass_data());
    assert!(dynamic.compute_bounds().is_valid());
    assert_eq!(dynamic.max_extent_from_origin(), 0.5);

    let mut dynamic = world.body_mut(body).unwrap();
    assert_eq!(dynamic.set_name("bad\0name"), Err(Error::NulByte));
    dynamic.set_name("payload").unwrap();
    dynamic.set_transform([3.0_f32, 4.0], Rot::IDENTITY);
    dynamic.set_linear_velocity((1.0_f32, 0.0));
    dynamic.set_angular_velocity(2.0);
    assert_eq!(
        dynamic.local_point_velocity([1.0, 0.0]),
        Vec2::new(1.0, 2.0)
    );
    assert_eq!(
        dynamic.world_point_velocity([4.0_f32, 4.0]),
        Vec2::new(1.0, 2.0)
    );
    dynamic.set_fixed_rotation(true);
    assert!(dynamic.is_fixed_rotation());
    assert_eq!(dynamic.angular_velocity(), 0.0);
    dynamic.set_mass_data(MassData::new(2.0, Vec2::ZERO, 1.0));
    dynamic.apply_linear_impulse_to_center([2.0, 0.0], true);
    dynamic.apply_force([10.0, 0.0], [3.0_f32, 4.0], true);
    dynamic.clear_forces();
    assert_eq!(dynamic.linear_velocity(), Vec2::new(2.0, 0.0));
    assert_eq!(dynamic.rotational_inertia(), 1.0);
    dynamic.update_mass_from_shapes();
    assert!((dynamic.mass() - std::f32::consts::FRAC_PI_4).abs() < 1e-5);
    dynamic.set_gravity_scale(0.0);
    dynamic.set_linear_damping(0.2);
    dynamic.set_angular_damping(0.3);
    dynamic.set_sleep_threshold(0.1);
    dynamic.set_safety_factor(0.15);
    dynamic.set_bullet(false);
    dynamic.enable_contact_recycling(false);
    dynamic.set_enabled(false);
    assert!(!dynamic.is_enabled());
    dynamic.set_enabled(true);
    assert!(dynamic.is_enabled());
    assert_eq!(dynamic.name(), "payload");
    assert_eq!(dynamic.gravity_scale(), 0.0);
    assert_eq!(dynamic.linear_damping(), 0.2);
    assert_eq!(dynamic.angular_damping(), 0.3);
    assert_eq!(dynamic.sleep_threshold(), 0.1);
    assert_eq!(dynamic.safety_factor(), 0.15);
    assert!(!dynamic.is_contact_recycling_enabled());
    assert!(!dynamic.is_bullet());

    let target = WorldTransform::new([10.0_f32, 1.0], Rot::IDENTITY);
    world
        .body_mut(platform)
        .unwrap()
        .set_target_transform(target, DT, true);
    world.step(DT, 4);
    let moves = world.body_events();
    let event = moves
        .iter()
        .find(|event| event.body_id == platform)
        .unwrap();
    assert!((event.transform.p - target.p).length() < 1e-5);
    assert_eq!(event.transform, world.body(platform).unwrap().transform());
    assert!(!event.fell_asleep);
    assert!(world.joint_events().is_empty());
}

struct DropCount(Arc<AtomicUsize>);

impl Drop for DropCount {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn user_data_is_typed_and_destroying_a_body_cleans_its_shapes() {
    let mut world = World::default();
    let mut other = World::default();
    let body = world.create_body(BodyDef::dynamic());
    let shape = world
        .create_circle_shape(body, ShapeDef::default(), Circle::unit(1.0))
        .unwrap();
    assert!(matches!(other.try_body(body), Err(Error::WrongWorld)));
    assert!(matches!(other.try_shape(shape), Err(Error::WrongWorld)));
    assert!(!other.destroy_body(body));
    assert_eq!(other.destroy_shape(shape, true), Err(Error::WrongWorld));

    let mut body_mut = world.body_mut(body).unwrap();
    body_mut.set_user_data(String::from("body"));
    body_mut
        .user_data_mut::<String>()
        .unwrap()
        .push_str(" data");
    assert_eq!(body_mut.take_user_data::<u32>(), None);
    assert_eq!(
        body_mut.user_data::<String>().map(String::as_str),
        Some("body data")
    );
    assert_eq!(
        body_mut.take_user_data::<String>().as_deref(),
        Some("body data")
    );

    let drops = Arc::new(AtomicUsize::new(0));
    body_mut.set_user_data(DropCount(Arc::clone(&drops)));
    let mut shape_mut = world.shape_mut(shape).unwrap();
    shape_mut.set_user_data(3_u32);
    *shape_mut.user_data_mut::<u32>().unwrap() += 1;
    assert_eq!(shape_mut.take_user_data::<u32>(), Some(4));
    shape_mut.set_user_data(DropCount(Arc::clone(&drops)));

    assert!(world.destroy_body(body));
    assert_eq!(drops.load(Ordering::Relaxed), 2);
    assert!(!world.destroy_body(body));
    assert_eq!(world.destroy_shape(shape, true), Err(Error::InvalidId));

    let recycled = world.create_body(BodyDef::dynamic());
    assert_ne!(recycled, body);
    assert!(matches!(world.try_body(body), Err(Error::InvalidId)));
    assert!(
        world
            .body(recycled)
            .unwrap()
            .user_data::<DropCount>()
            .is_none()
    );
}

#[test]
fn shape_geometry_mutation_and_queries_use_world_coordinates() {
    let mut world = World::default();
    #[cfg(feature = "double-precision")]
    let origin = Position::new(1.0e10 + 0.25, -1.0e10 + 0.125);
    #[cfg(not(feature = "double-precision"))]
    let origin = Position::new(12.25, -9.125);
    let body = world.create_body(BodyDef::static_body().position(origin));
    let filter = Filter::default().category_bits(4);
    let def = ShapeDef::default().filter(filter);
    let circle = Circle::unit(0.5);
    let id = world.create_circle_shape(body, def, circle).unwrap();
    let shape = world.shape(id).unwrap();

    assert_eq!(shape.circle(), Some(circle));
    assert!(shape.capsule().is_none());
    assert_eq!(shape.filter(), filter);
    assert!(shape.test_point(origin));
    let hit = shape.cast_ray(origin - Vec2::new(2.0, 0.0), [4.0, 0.0]);
    assert!(hit.hit);
    assert_eq!(hit.normal, -Vec2::X);
    assert_eq!(hit.point, origin - Vec2::new(0.5, 0.0));
    assert!((hit.fraction - 0.375).abs() < 1e-5);
    assert!(!shape.cast_ray(origin + Vec2::Y, [4.0, 0.0]).hit);
    assert_eq!(
        shape.closest_point(origin + Vec2::X),
        origin + Vec2::new(0.5, 0.0)
    );
    assert!(shape.bounds().is_valid());

    let capsule = Capsule::new([0.0, -0.5], [0.0, 0.5], 0.2);
    let segment = Segment::new([-1.0, 0.0], [1.0, 0.0]);
    let edge = ChainSegment::new([-2.0, 0.0], [-1.0, 0.0], [1.0, 0.0], [2.0, 0.0]);
    let polygon = Polygon::square(0.5);
    let mut shape = world.shape_mut(id).unwrap();
    shape.set_capsule(capsule).unwrap();
    assert_eq!(shape.shape_type(), ShapeType::Capsule);
    assert_eq!(shape.capsule(), Some(capsule));
    shape.set_segment(segment).unwrap();
    assert_eq!(shape.segment(), Some(segment));
    shape.set_chain_segment(edge).unwrap();
    assert_eq!(shape.chain_segment(), Some(edge));
    assert_eq!(shape.parent_chain(), None);
    shape.set_polygon(polygon).unwrap();
    assert_eq!(shape.polygon().unwrap().vertex_count(), 4);
    shape.set_circle(circle).unwrap();
    shape.set_density(2.0, true);
    shape.set_friction(0.2);
    shape.set_restitution(0.3);
    shape.set_user_material_id(12);
    assert_eq!(shape.density(), 2.0);
    assert_eq!(shape.friction(), 0.2);
    assert_eq!(shape.restitution(), 0.3);
    assert_eq!(shape.user_material_id(), 12);
    let material = SurfaceMaterial::default()
        .user_material_id(7)
        .tangent_speed(0.5);
    shape.set_surface_material(material);
    shape.set_filter(Filter::default());
    shape.enable_sensor_events(true);
    shape.enable_contact_events(true);
    shape.enable_hit_events(true);
    shape.enable_pre_solve_events(true);
    assert_eq!(shape.surface_material(), material);
    assert_eq!(shape.filter(), Filter::default());
    assert!(shape.are_sensor_events_enabled());
    assert!(shape.are_contact_events_enabled());
    assert!(shape.are_hit_events_enabled());
    assert!(shape.are_pre_solve_events_enabled());
    assert!(matches!(
        shape.set_segment(Segment::new(Vec2::ZERO, Vec2::ZERO)),
        Err(Error::InvalidArgument { .. })
    ));
    shape.destroy(true).unwrap();

    let mut body = world.body_mut(body).unwrap();
    body.create_capsule_shape(def, capsule).unwrap();
    body.create_polygon_shape(def, polygon).unwrap();
    body.create_segment_shape(def, segment).unwrap();
    let orphan = body.create_chain_segment_shape(def, edge).unwrap();
    assert_eq!(body.shape_count(), 4);
    assert_eq!(world.shape(orphan).unwrap().parent_chain(), None);
    world.destroy_shape(orphan, false).unwrap();
}

#[test]
fn chain_native_segment_order_and_ownership() {
    let mut world = World::default();
    let body = world.create_body(BodyDef::static_body());
    let points = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
    let materials = [0, 1, 2].map(|id| SurfaceMaterial::default().user_material_id(id));
    let def = ChainDef::new(points)
        .materials(materials)
        .ghost1([-1.0, 0.0])
        .enable_sensor_events(true);
    let chain = world.create_chain(body, &def).unwrap();
    let access = world.chain(chain).unwrap();
    assert_eq!(access.world().token(), world.token());
    assert_eq!(access.segment_count(), 3);
    let segments = access.segments();
    for (index, &segment) in segments.iter().enumerate() {
        let shape = world.shape(segment).unwrap();
        assert_eq!(shape.parent_chain(), Some(chain));
        assert_eq!(shape.body_id(), body);
        assert!(shape.are_sensor_events_enabled());
        assert_eq!(
            shape.chain_segment().unwrap().segment,
            Segment::new(points[index], points[index + 1])
        );
        assert_eq!(access.surface_material(index), Some(materials[index]));
    }
    let first = segments[0];
    assert_eq!(
        world.shape(first).unwrap().chain_segment().unwrap().ghost1,
        Vec2::new(-1.0, 0.0)
    );
    assert_eq!(access.surface_material(3), None);
    assert_eq!(
        world.destroy_shape(first, false),
        Err(Error::ChainOwnedShape)
    );
    assert_eq!(
        world
            .shape_mut(first)
            .unwrap()
            .set_circle(Circle::unit(1.0)),
        Err(Error::ChainOwnedShape)
    );

    let mut access = world.chain_mut(chain).unwrap();
    let material = SurfaceMaterial::default().user_material_id(10);
    access.set_surface_material(1, material).unwrap();
    assert_eq!(access.surface_material(1), Some(material));
    assert!(matches!(
        access.set_surface_material(usize::MAX, material),
        Err(Error::InvalidArgument { .. })
    ));
    access.set_all_surface_materials(material).unwrap();
    assert!((0..3).all(|index| access.surface_material(index) == Some(material)));

    let drops = Arc::new(AtomicUsize::new(0));
    world
        .shape_mut(first)
        .unwrap()
        .set_user_data(DropCount(Arc::clone(&drops)));
    assert!(world.destroy_chain(chain));
    assert!(!world.destroy_chain(chain));
    assert_eq!(drops.load(Ordering::Relaxed), 1);
    assert!(segments.iter().all(|&id| world.shape(id).is_none()));
    assert!(matches!(
        world.create_chain(body, ChainDef::new(points[..1].iter().copied())),
        Err(Error::InvalidArgument { .. })
    ));
    assert!(matches!(
        world.create_chain(
            body,
            ChainDef::new(points[..2].iter().copied()).is_loop(true)
        ),
        Err(Error::InvalidArgument { .. })
    ));
    assert!(matches!(
        world.create_chain(body, def.is_loop(true)),
        Err(Error::InvalidArgument { .. })
    ));
    assert!(matches!(
        world.create_chain(body, ChainDef::new(points).ghost1(points[0])),
        Err(Error::InvalidArgument { .. })
    ));

    let chain = world
        .body_mut(body)
        .unwrap()
        .create_chain(ChainDef::new(points).is_loop(true).material(material))
        .unwrap();
    assert_eq!(world.chain(chain).unwrap().segment_count(), 4);
    assert!(world.destroy_body(body));
    assert!(world.chain(chain).is_none());
}

#[test]
fn chain_builder_welds_adjacent_polygons() {
    let left = Polygon::square(0.5);
    let right = Polygon::offset_box(0.5, 0.5, [1.0, 0.0], Rot::IDENTITY);
    let result = compute_chains(&[left, right], 0.01).unwrap();
    assert_eq!(result.status, ChainStatus::Success);
    assert_eq!(result.chains.len(), 1);
    let points = &result.chains[0].points;
    assert_eq!(points.len(), 4);
    for point in [[-0.5, -0.5], [1.5, -0.5], [1.5, 0.5], [-0.5, 0.5]] {
        assert!(points.contains(&point.into()));
    }
    assert_eq!(
        compute_chains(&[], 0.01).unwrap().status,
        ChainStatus::Success
    );
    assert!(compute_chains(&[], 0.01).unwrap().chains.is_empty());
    assert_eq!(
        compute_chains(&[left, left], 0.01).unwrap().status,
        ChainStatus::Overlap
    );
}

#[test]
fn contact_events_and_contact_queries_agree() {
    let mut world = World::default();
    assert!(world.contact_events().is_empty());
    let ground = world.create_body(BodyDef::static_body());
    let floor = world
        .create_polygon_shape(ground, ShapeDef::default(), Polygon::box_(4.0, 0.25))
        .unwrap();
    let body = world.create_body(
        BodyDef::dynamic()
            .position([0.0_f32, 0.65])
            .linear_velocity([0.0, -5.0]),
    );
    let ball = world
        .create_circle_shape(
            body,
            ShapeDef::default()
                .enable_contact_events(true)
                .enable_hit_events(true),
            Circle::unit(0.5),
        )
        .unwrap();
    world.step(DT, 4);

    let events = world.contact_events();
    assert_eq!(events.begin.len(), 1);
    let begin = events.begin[0];
    assert!([begin.shape_a, begin.shape_b].contains(&floor));
    assert!([begin.shape_a, begin.shape_b].contains(&ball));
    let data = world.contact_data(begin.contact_id).unwrap();
    assert_eq!(data.shape_a, begin.shape_a);
    assert_eq!(data.shape_b, begin.shape_b);
    assert_eq!(data.manifold.points().len(), 1);
    let body = world.body(body).unwrap();
    let shape = world.shape(ball).unwrap();
    assert!(shape.contact_capacity() >= 1 && body.contact_capacity() >= 1);
    assert_eq!(shape.contact_data(), [data]);
    assert_eq!(body.contact_data(), [data]);
    assert_eq!(events.hit.len(), 1);
    assert_eq!(events.hit[0].contact_id, begin.contact_id);
    assert!(events.hit[0].approach_speed > 1.0);
    assert!(events.hit[0].point.is_finite());

    let other = World::default();
    assert!(other.contact_data(begin.contact_id).is_none());
    world.destroy_shape(ball, true).unwrap();
    world.step(DT, 4);
    let end = world.contact_events().end;
    assert_eq!(end.len(), 1);
    assert_eq!(end[0].contact_id, begin.contact_id);
    assert!(world.contact_data(end[0].contact_id).is_none());
    assert!(world.shape(ball).is_none());
}

#[test]
fn sensor_events_keep_branded_ids_after_visitor_destruction() {
    let mut world = World::new(WorldDef::default().gravity(Vec2::ZERO));
    let base = world.create_body(BodyDef::static_body());
    let visitor = world.create_body(BodyDef::dynamic());
    let def = ShapeDef::default().enable_sensor_events(true);
    let sensor = world
        .create_circle_shape(base, def.is_sensor(true), Circle::unit(2.0))
        .unwrap();
    let visitor_shape = world
        .create_circle_shape(visitor, def, Circle::unit(0.5))
        .unwrap();
    world.step(DT, 4);

    let events = world.sensor_events();
    assert_eq!(
        events.begin,
        [SensorBeginTouchEvent {
            sensor_shape: sensor,
            visitor_shape
        }]
    );
    let sensor_ref = world.shape(sensor).unwrap();
    assert!(sensor_ref.is_sensor());
    assert_eq!(sensor_ref.sensor_capacity(), 1);
    assert_eq!(sensor_ref.sensor_data(), [visitor_shape]);
    assert!(sensor_ref.contact_data().is_empty());

    assert!(world.destroy_body(visitor));
    world.step(DT, 4);
    assert_eq!(
        world.sensor_events().end,
        [SensorEndTouchEvent {
            sensor_shape: sensor,
            visitor_shape
        }]
    );
    assert!(world.shape(visitor_shape).is_none());
    assert!(world.shape(sensor).unwrap().sensor_data().is_empty());
    assert_eq!(events.begin[0].visitor_shape.world_token(), world.token());
}

#[test]
fn wind_buoyancy_and_explosion_apply_physics() {
    let mut world = World::default();
    let body = world.create_body(BodyDef::dynamic().position(Position::new(2.0, -2.0)));
    let shape = world
        .create_circle_shape(body, ShapeDef::default(), Circle::unit(0.5))
        .unwrap();
    world.step(DT, 4);
    let mut shape = world.shape_mut(shape).unwrap();
    shape.apply_wind([45.0, 0.0], 1.0, 0.0, true);
    shape.apply_buoyancy(Vec2::Y, Position::ZERO, 4.0, Vec2::ZERO, 0.0, 0.0, true);
    world.step(DT, 4);
    let before = world.body(body).unwrap().linear_velocity();
    assert!(before.x > 0.0 && before.y > 0.0, "{before:?}");

    let blast = ExplosionDef::default()
        .position([0.0_f32, -2.0])
        .radius(3.0)
        .falloff(0.5)
        .impulse_per_length(3.0);
    world.explode(blast.mask_bits(0));
    assert_eq!(world.body(body).unwrap().linear_velocity(), before);
    world.explode(blast);
    assert!(world.body(body).unwrap().linear_velocity().x > before.x);
}

#[test]
fn invalid_mass_properties_never_replace_live_shape_mass() {
    let circle = Circle::unit(1.0);
    let capsule = Capsule::new(-Vec2::X, Vec2::X, 1.0);
    let polygon = Polygon::square(1.0);
    for density in [-1.0, f32::NAN, f32::MAX] {
        assert!(catch_unwind(|| circle.compute_mass(density)).is_err());
        assert!(catch_unwind(|| capsule.compute_mass(density)).is_err());
        assert!(catch_unwind(|| polygon.compute_mass(density)).is_err());
    }
    assert!(catch_unwind(|| Circle::new([f32::NAN, 0.0], 1.0).compute_mass(1.0)).is_err());
    assert!(catch_unwind(|| Capsule::new(Vec2::ZERO, Vec2::X, -1.0).compute_mass(1.0)).is_err());

    let mut world = World::default();
    let body = world.create_body(BodyDef::dynamic());
    let invalid = ShapeDef::default().density(f32::MAX);
    assert!(world.create_circle_shape(body, invalid, circle).is_err());
    assert!(world.create_capsule_shape(body, invalid, capsule).is_err());
    assert!(world.create_polygon_shape(body, invalid, polygon).is_err());
    assert_eq!(world.body(body).unwrap().shape_count(), 0);

    let shape = world
        .create_circle_shape(body, ShapeDef::default(), circle)
        .unwrap();
    let mut shape = world.shape_mut(shape).unwrap();
    let mass = shape.body().mass_data();
    let density = shape.density();
    shape.set_density(f32::MAX, true);
    assert_eq!(shape.density(), density);
    assert_eq!(shape.body().mass_data(), mass);
}

#[test]
fn broad_phase_rejects_oversized_geometry_and_transforms() {
    let mut world = World::default();
    let body = world.create_body(BodyDef::static_body());
    let def = ShapeDef::default().density(0.0);
    let circle = Circle::unit(1.0);
    let oversized = Circle::unit(1.0e8);
    assert!(world.create_circle_shape(body, def, oversized).is_err());
    let shape = world.create_circle_shape(body, def, circle).unwrap();
    assert!(
        world
            .shape_mut(shape)
            .unwrap()
            .set_circle(oversized)
            .is_err()
    );
    assert_eq!(world.shape(shape).unwrap().circle(), Some(circle));

    for position in [
        Position::new(f32::MAX as boxdd::WorldScalar, 0.0),
        Position::new(boxdd::WorldScalar::NAN, 0.0),
    ] {
        assert!(
            world
                .try_create_body(BodyDef::static_body().position(position))
                .is_err()
        );
        world
            .body_mut(body)
            .unwrap()
            .set_transform(position, Rot::IDENTITY);
        assert_eq!(world.body(body).unwrap().position(), Position::ZERO);
    }

    let axis_span = if cfg!(feature = "double-precision") {
        8.0e7
    } else {
        8.0e4
    };
    let diagonal = Segment::new(Vec2::ZERO, [axis_span, axis_span]);
    world.create_segment_shape(body, def, diagonal).unwrap();
    world.body_mut(body).unwrap().set_transform(
        Position::ZERO,
        Rot::from_radians(-std::f32::consts::FRAC_PI_4),
    );
    assert_eq!(world.body(body).unwrap().rotation(), Rot::IDENTITY);
}

#[cfg(feature = "double-precision")]
#[test]
fn broad_phase_rejects_bounds_inflated_by_outward_float_rounding() {
    let mut world = World::default();
    let unsafe_origin = Position::new(2.0e15 + 0.25, 0.0);
    assert!(unsafe_origin.to_vec2_lossy().is_finite());
    assert!(
        world
            .try_create_body(BodyDef::static_body().position(unsafe_origin))
            .is_err()
    );
    let unrepresentable_origin = Position::new(1.0e40, 0.0);
    assert!(
        world
            .try_create_body(BodyDef::static_body().position(unrepresentable_origin))
            .is_err()
    );

    let safe_origin = Position::new(10_000_000.25, -10_000_000.25);
    let anchor = world.create_body(BodyDef::static_body().position(safe_origin));
    let shape = world
        .create_circle_shape(anchor, ShapeDef::default(), Circle::unit(0.5))
        .unwrap();
    world
        .body_mut(anchor)
        .unwrap()
        .set_transform(unsafe_origin, Rot::IDENTITY);
    assert_eq!(world.body(anchor).unwrap().position(), safe_origin);
    assert!(world.shape(shape).unwrap().bounds().is_valid());
}

#[test]
fn shape_local_queries_reject_invalid_rays_and_distance_overflow() {
    let mut world = World::default();
    let body = world.create_body(BodyDef::static_body());
    let shape = world
        .create_circle_shape(body, ShapeDef::default(), Circle::unit(1.0))
        .unwrap();
    let shape = world.shape(shape).unwrap();
    for origin in [
        Position::new(0.0, boxdd::WorldScalar::INFINITY),
        Position::new(boxdd::WorldScalar::NAN, 0.0),
    ] {
        assert!(catch_unwind(AssertUnwindSafe(|| shape.cast_ray(origin, Vec2::X))).is_err());
    }
    assert!(
        catch_unwind(AssertUnwindSafe(
            || shape.cast_ray(Position::ZERO, [0.0, f32::NAN])
        ))
        .is_err()
    );
    let distant = Position::new(1.0e20, 0.0);
    assert!(catch_unwind(AssertUnwindSafe(|| shape.closest_point(distant))).is_err());
    assert_eq!(
        shape.closest_point(Position::new(2.0, 0.0)),
        Position::new(1.0, 0.0)
    );
}

#[test]
fn overflowing_fluid_forces_leave_body_motion_unchanged() {
    let mut world = World::default();
    let body = world.create_body(BodyDef::dynamic().position(Position::new(0.0, -4.0)));
    let shape = world
        .create_circle_shape(body, ShapeDef::default(), Circle::unit(2.0))
        .unwrap();
    world.step(DT, 4);
    let mut shape = world.shape_mut(shape).unwrap();
    let velocity = shape.body().linear_velocity();
    shape.apply_wind([f32::MAX, 0.0], 1.0, 0.0, true);
    shape.apply_wind([1.0e18, 0.0], 1.0, f32::MAX, true);
    shape.apply_buoyancy(
        Vec2::Y,
        Position::ZERO,
        f32::MAX,
        Vec2::ZERO,
        0.0,
        0.0,
        true,
    );
    shape.apply_buoyancy(
        Vec2::Y,
        Position::ZERO,
        f32::MAX / 32.0,
        Vec2::ZERO,
        0.0,
        0.0,
        true,
    );
    world.set_gravity(Vec2::ZERO);
    world.step(DT, 4);
    assert_eq!(world.body(body).unwrap().linear_velocity(), velocity);
    assert_eq!(world.body(body).unwrap().angular_velocity(), 0.0);
}

#[test]
fn fallible_polygon_constructors_reject_invalid_geometry() {
    assert!(Polygon::try_box(0.0, 1.0).is_err());
    assert!(Polygon::try_square(f32::INFINITY).is_err());
    assert!(Polygon::try_rounded_box(1.0, 1.0, -1.0).is_err());
    assert!(Polygon::try_offset_box(1.0, 1.0, [f32::NAN, 0.0], Rot::IDENTITY).is_err());
    assert!(
        Polygon::try_offset_rounded_box(1.0, 1.0, Vec2::ZERO, Rot::IDENTITY, f32::MAX).is_err()
    );
    assert!(
        Polygon::square(1.0)
            .try_transformed(Transform::new([f32::MAX, 0.0], Rot::IDENTITY))
            .is_err()
    );
}
