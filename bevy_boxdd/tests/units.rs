use bevy_app::App;
use bevy_boxdd::{boxdd, prelude::*};

// Box2D freezes the length scale when its runtime is initialized.
#[test]
fn length_units_scale_box2d_defaults_at_world_creation() {
    let _settings = BodySettings::default();
    let _material = PhysicsMaterial::default();
    let _explosion = BoxddExplosion::default();
    let mut ecs = bevy_ecs::world::World::new();
    let a = ecs.spawn_empty().id();
    let b = ecs.spawn_empty().id();
    let _joint = RevoluteJoint::new(a, b);
    let mut app = App::new();
    app.add_plugins(BoxddPhysicsPlugin::default().with_length_units_per_meter(20.0));
    assert_eq!(boxdd::length_units_per_meter(), 20.0);
    let world = app.world().resource::<BoxddPhysicsWorld>().world();
    assert_eq!(world.max_linear_speed(), 8_000.0);
    assert_eq!(world.hit_event_threshold(), 20.0);

    let mut second = App::new();
    second.add_plugins(BoxddPhysicsPlugin::default().with_length_units_per_meter(20.0));
    assert_eq!(
        second
            .world()
            .resource::<BoxddPhysicsWorld>()
            .world()
            .hit_event_threshold(),
        20.0
    );
}
