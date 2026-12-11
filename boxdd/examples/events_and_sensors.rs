//! Read move, contact, sensor, and joint threshold events after stepping.

use boxdd::{BodyDef, Circle, JointBase, Polygon, Position, ShapeDef, WeldJointDef, World};

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let ground = world.create_body(BodyDef::static_body());
    world.create_polygon_shape(ground, ShapeDef::default(), Polygon::box_(3.0, 0.25))?;
    let sensor = world.create_circle_shape(
        ground,
        ShapeDef::default()
            .is_sensor(true)
            .enable_sensor_events(true),
        Circle::new([0.0, 1.0], 0.8),
    )?;

    let ball = world.create_body(
        BodyDef::dynamic()
            .position(Position::new(0.0, 0.65))
            .linear_velocity([0.0, -5.0]),
    );
    let visitor = world.create_circle_shape(
        ball,
        ShapeDef::default()
            .enable_sensor_events(true)
            .enable_contact_events(true)
            .enable_hit_events(true),
        Circle::unit(0.5),
    )?;

    // The weld's reaction force supporting this weight exceeds the event threshold.
    let anchor = Position::new(4.0, 2.0);
    let weight = world.create_body(BodyDef::dynamic().position(anchor));
    world.create_circle_shape(weight, ShapeDef::default(), Circle::unit(0.3))?;
    let base = JointBase::from_world_anchor(&world, ground, weight, anchor)?.force_threshold(0.1);
    let weld = world.create_weld_joint(WeldJointDef::new(base))?;

    world.step(1.0 / 60.0, 4);
    let moves = world.body_events();
    let contacts = world.contact_events();
    let sensors = world.sensor_events();
    let joints = world.joint_events();
    assert!(moves.iter().any(|event| event.body_id == ball));
    assert!(
        sensors
            .begin
            .iter()
            .any(|event| event.sensor_shape == sensor && event.visitor_shape == visitor)
    );
    assert!(joints.iter().any(|event| event.joint_id == weld));
    let impact = contacts.hit.first().expect("ball hit the floor");
    println!(
        "Moves {}, contact begins {}, impact {:.1} m/s, sensor begins {}, joint events {}",
        moves.len(),
        contacts.begin.len(),
        impact.approach_speed,
        sensors.begin.len(),
        joints.len(),
    );

    // End events can carry IDs whose objects were destroyed between steps.
    world.destroy_body(ball);
    world.step(1.0 / 60.0, 4);
    let ended_contacts = world.contact_events().end;
    let ended_overlaps = world.sensor_events().end;
    assert!(
        ended_contacts
            .iter()
            .any(|event| event.contact_id == impact.contact_id)
    );
    assert!(
        ended_overlaps
            .iter()
            .any(|event| event.visitor_shape == visitor)
    );
    println!(
        "Removal produced {} contact end and {} sensor end events",
        ended_contacts.len(),
        ended_overlaps.len()
    );
    Ok(())
}
