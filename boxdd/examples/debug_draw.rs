//! Inspect draw callbacks and collect owned commands for a renderer.

use boxdd::{
    BodyDef, Circle, DebugDraw, DebugDrawCmd, DebugDrawOptions, DebugDrawRecorder, HexColor,
    Polygon, Position, ShapeDef, Vec2, World, WorldTransform,
};

#[derive(Default)]
struct ShapeCounter {
    circles: usize,
    polygons: usize,
}

impl DebugDraw for ShapeCounter {
    fn draw_solid_polygon(&mut self, _: WorldTransform, _: &[Vec2], _: f32, _: HexColor) {
        self.polygons += 1;
    }

    fn draw_solid_circle(&mut self, _: WorldTransform, _: Vec2, _: f32, _: HexColor) {
        self.circles += 1;
    }
}

fn inspect(world: &mut World) {
    let options = DebugDrawOptions::default().shapes(true);
    let mut counter = ShapeCounter::default();
    world.debug_draw(&mut counter, options);

    // Keep the command vector between frames so polygon vertices can reuse their buffers.
    let mut recorder = DebugDrawRecorder::new();
    world.debug_draw(&mut recorder, options);
    let mut commands = recorder.into_commands();
    world.step(1.0 / 60.0, 4);
    world.debug_draw_collect_into(options, &mut commands);
    let center = commands
        .iter()
        .find_map(|command| match command {
            DebugDrawCmd::SolidCircle {
                transform, center, ..
            } => Some(transform.transform_point(*center)),
            _ => None,
        })
        .expect("solid circle command");
    println!(
        "Drew {} polygon and {} circle. Recorded {} commands with a circle center at {center:?}.",
        counter.polygons,
        counter.circles,
        commands.len(),
    );
}

fn main() -> boxdd::Result<()> {
    let mut world = World::default();
    let ground = world.create_body(BodyDef::static_body());
    world.create_polygon_shape(ground, ShapeDef::default(), Polygon::box_(4.0, 0.25))?;
    let ball = world.create_body(BodyDef::dynamic().position(Position::new(1.0, 2.0)));
    world.create_circle_shape(ball, ShapeDef::default(), Circle::unit(0.5))?;
    inspect(&mut world);
    Ok(())
}
