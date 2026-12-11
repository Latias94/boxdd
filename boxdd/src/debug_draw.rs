//! Read-only world debug drawing with precision-aware callbacks.

use core::cell::Cell;
use core::ffi::{CStr, c_char, c_void};
use core::{ptr, slice};

use boxdd_sys::ffi;

use crate::core::callback_guard::{SyncPanicSlot, assert_not_in_callback};
use crate::core::global::ensure_native_hooks_initialized;
use crate::{Aabb, Position, Vec2, World, WorldTransform};

/// Packed RGB color in `0xRRGGBB` order.
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HexColor(pub u32);

impl HexColor {
    pub const BLACK: Self = Self::from_raw(ffi::b2HexColor_b2_colorBlack);
    pub const WHITE: Self = Self::from_raw(ffi::b2HexColor_b2_colorWhite);
    pub const RED: Self = Self::from_raw(ffi::b2HexColor_b2_colorRed);
    pub const GREEN: Self = Self::from_rgb(0, 255, 0);
    pub const BLUE: Self = Self::from_raw(ffi::b2HexColor_b2_colorBlue);
    pub const YELLOW: Self = Self::from_raw(ffi::b2HexColor_b2_colorYellow);
    pub const CYAN: Self = Self::from_raw(ffi::b2HexColor_b2_colorCyan);
    pub const MAGENTA: Self = Self::from_raw(ffi::b2HexColor_b2_colorMagenta);
    pub const GRAY: Self = Self::from_raw(ffi::b2HexColor_b2_colorGray);
    pub const BOX2D_RED: Self = Self::from_raw(ffi::b2HexColor_b2_colorBox2DRed);
    pub const BOX2D_GREEN: Self = Self::from_raw(ffi::b2HexColor_b2_colorBox2DGreen);
    pub const BOX2D_BLUE: Self = Self::from_raw(ffi::b2HexColor_b2_colorBox2DBlue);
    pub const BOX2D_YELLOW: Self = Self::from_raw(ffi::b2HexColor_b2_colorBox2DYellow);

    #[inline]
    #[allow(clippy::unnecessary_cast)]
    const fn from_raw(raw: ffi::b2HexColor) -> Self {
        Self(raw as u32)
    }

    #[must_use]
    pub const fn from_rgb(red: u8, green: u8, blue: u8) -> Self {
        Self(((red as u32) << 16) | ((green as u32) << 8) | blue as u32)
    }

    #[must_use]
    pub const fn to_rgb_u8(self) -> [u8; 3] {
        [(self.0 >> 16) as u8, (self.0 >> 8) as u8, self.0 as u8]
    }

    #[must_use]
    pub fn to_rgb_f32(self) -> [f32; 3] {
        self.to_rgb_u8().map(|channel| f32::from(channel) / 255.0)
    }

    /// Return a Box2D graph color, including the overflow color at index 23.
    #[must_use]
    pub fn graph_color(index: usize) -> Option<Self> {
        if index >= ffi::B2_GRAPH_COLOR_COUNT as usize {
            return None;
        }
        ensure_native_hooks_initialized();
        Some(Self::from_raw(unsafe {
            ffi::b2GetGraphColor(index as i32)
        }))
    }
}

/// Select geometry and diagnostics to draw. Defaults come from Box2D.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DebugDrawOptions {
    pub drawing_bounds: Aabb,
    pub use_drawing_bounds: bool,
    pub force_scale: f32,
    pub joint_scale: f32,
    pub draw_shapes: bool,
    pub draw_chain_normals: bool,
    pub draw_joints: bool,
    /// Box2D's extras renderer is unsupported for mover and pogo joints; drawings suppress it
    /// whenever either tracked joint type is present in the world.
    pub draw_joint_extras: bool,
    pub draw_bounds: bool,
    pub draw_mass: bool,
    pub draw_body_names: bool,
    pub draw_contacts: bool,
    pub draw_anchor_a: bool,
    pub draw_graph_colors: bool,
    pub draw_contact_normals: bool,
    pub draw_contact_features: bool,
    pub draw_contact_forces: bool,
    pub draw_friction_forces: bool,
    pub draw_islands: bool,
}

impl Default for DebugDrawOptions {
    fn default() -> Self {
        let raw = unsafe { ffi::b2DefaultDebugDraw() };
        Self {
            drawing_bounds: raw.drawingBounds.into(),
            use_drawing_bounds: false,
            force_scale: raw.forceScale,
            joint_scale: raw.jointScale,
            draw_shapes: raw.drawShapes,
            draw_chain_normals: raw.drawChainNormals,
            draw_joints: raw.drawJoints,
            draw_joint_extras: raw.drawJointExtras,
            draw_bounds: raw.drawBounds,
            draw_mass: raw.drawMass,
            draw_body_names: raw.drawBodyNames,
            draw_contacts: raw.drawContacts,
            draw_anchor_a: raw.drawAnchorA,
            draw_graph_colors: raw.drawGraphColors,
            draw_contact_normals: raw.drawContactNormals,
            draw_contact_features: raw.drawContactFeatures,
            draw_contact_forces: raw.drawContactForces,
            draw_friction_forces: raw.drawFrictionForces,
            draw_islands: raw.drawIslands,
        }
    }
}

macro_rules! draw_toggles {
    ($($method:ident => $field:ident),* $(,)?) => {
        $(
            #[must_use]
            pub const fn $method(mut self, enabled: bool) -> Self {
                self.$field = enabled;
                self
            }
        )*
    };
}

impl DebugDrawOptions {
    draw_toggles! {
        shapes => draw_shapes,
        chain_normals => draw_chain_normals,
        joints => draw_joints,
        bounds => draw_bounds,
        mass => draw_mass,
        body_names => draw_body_names,
        contacts => draw_contacts,
        anchor_a => draw_anchor_a,
        graph_colors => draw_graph_colors,
        contact_normals => draw_contact_normals,
        contact_features => draw_contact_features,
        contact_forces => draw_contact_forces,
        friction_forces => draw_friction_forces,
        islands => draw_islands,
        use_drawing_bounds => use_drawing_bounds,
    }

    /// Draw additional joint diagnostics. Box2D 3.3 has no extras implementation for mover or
    /// pogo joints, so a world containing either joint type suppresses all joint extras.
    #[must_use]
    pub const fn joint_extras(mut self, flag: bool) -> Self {
        self.draw_joint_extras = flag;
        self
    }

    /// Set and enable the world AABB used to select visible shapes.
    #[must_use]
    pub const fn drawing_bounds(mut self, bounds: Aabb) -> Self {
        self.drawing_bounds = bounds;
        self.use_drawing_bounds = true;
        self
    }

    #[must_use]
    pub const fn force_scale(mut self, scale: f32) -> Self {
        self.force_scale = scale;
        self
    }

    #[must_use]
    pub const fn joint_scale(mut self, scale: f32) -> Self {
        self.joint_scale = scale;
        self
    }

    fn apply(self, draw: &mut ffi::b2DebugDraw) {
        assert!(
            self.force_scale.is_finite()
                && self.force_scale >= 0.0
                && self.joint_scale.is_finite()
                && self.joint_scale >= 0.0,
            "debug draw scales must be finite and non-negative"
        );
        if self.use_drawing_bounds {
            assert!(
                self.drawing_bounds.is_valid(),
                "invalid debug drawing bounds"
            );
            draw.drawingBounds = self.drawing_bounds.into();
        }
        draw.forceScale = self.force_scale;
        draw.jointScale = self.joint_scale;
        draw.drawShapes = self.draw_shapes;
        draw.drawChainNormals = self.draw_chain_normals;
        draw.drawJoints = self.draw_joints;
        draw.drawJointExtras = self.draw_joint_extras;
        draw.drawBounds = self.draw_bounds;
        draw.drawMass = self.draw_mass;
        draw.drawBodyNames = self.draw_body_names;
        draw.drawContacts = self.draw_contacts;
        draw.drawAnchorA = self.draw_anchor_a;
        draw.drawGraphColors = self.draw_graph_colors;
        draw.drawContactNormals = self.draw_contact_normals;
        draw.drawContactFeatures = self.draw_contact_features;
        draw.drawContactForces = self.draw_contact_forces;
        draw.drawFrictionForces = self.draw_friction_forces;
        draw.drawIslands = self.draw_islands;
    }
}

/// Synchronous callbacks for rendering Box2D diagnostics. Methods default to no-ops.
/// Positions and transforms keep world precision. Vertices are local to their transform.
pub trait DebugDraw {
    fn draw_polygon(&mut self, _transform: WorldTransform, _vertices: &[Vec2], _color: HexColor) {}

    fn draw_solid_polygon(
        &mut self,
        _transform: WorldTransform,
        _vertices: &[Vec2],
        _radius: f32,
        _color: HexColor,
    ) {
    }

    fn draw_circle(&mut self, _center: Position, _radius: f32, _color: HexColor) {}

    fn draw_solid_circle(
        &mut self,
        _transform: WorldTransform,
        _center: Vec2,
        _radius: f32,
        _color: HexColor,
    ) {
    }

    fn draw_solid_capsule(&mut self, _p1: Position, _p2: Position, _radius: f32, _color: HexColor) {
    }

    fn draw_line(&mut self, _p1: Position, _p2: Position, _color: HexColor) {}

    fn draw_transform(&mut self, _transform: WorldTransform) {}

    fn draw_point(&mut self, _position: Position, _size: f32, _color: HexColor) {}

    fn draw_string(&mut self, _position: Position, _text: &str, _color: HexColor) {}

    /// Draw an AABB in Box2D's `f32` broad-phase coordinates.
    fn draw_bounds(&mut self, _bounds: Aabb, _color: HexColor) {}
}

/// Owned drawing command emitted by [`DebugDrawRecorder`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DebugDrawCmd {
    Polygon {
        transform: WorldTransform,
        vertices: Vec<Vec2>,
        color: HexColor,
    },
    SolidPolygon {
        transform: WorldTransform,
        vertices: Vec<Vec2>,
        radius: f32,
        color: HexColor,
    },
    Circle {
        center: Position,
        radius: f32,
        color: HexColor,
    },
    SolidCircle {
        transform: WorldTransform,
        center: Vec2,
        radius: f32,
        color: HexColor,
    },
    SolidCapsule {
        p1: Position,
        p2: Position,
        radius: f32,
        color: HexColor,
    },
    Line {
        p1: Position,
        p2: Position,
        color: HexColor,
    },
    Transform(WorldTransform),
    Point {
        position: Position,
        size: f32,
        color: HexColor,
    },
    String {
        position: Position,
        text: String,
        color: HexColor,
    },
    Bounds {
        bounds: Aabb,
        color: HexColor,
    },
}

/// A debug drawer that appends owned commands to a vector.
#[derive(Debug, Default)]
pub struct DebugDrawRecorder {
    pub commands: Vec<DebugDrawCmd>,
}

impl DebugDrawRecorder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn into_commands(self) -> Vec<DebugDrawCmd> {
        self.commands
    }
}

trait RecordCommands {
    fn record(&mut self, capture: impl FnOnce(Option<&mut DebugDrawCmd>) -> DebugDrawCmd);
}

impl RecordCommands for DebugDrawRecorder {
    fn record(&mut self, capture: impl FnOnce(Option<&mut DebugDrawCmd>) -> DebugDrawCmd) {
        self.commands.push(capture(None));
    }
}

struct ReuseCommands<'a> {
    out: &'a mut Vec<DebugDrawCmd>,
    written: usize,
}

impl RecordCommands for ReuseCommands<'_> {
    fn record(&mut self, capture: impl FnOnce(Option<&mut DebugDrawCmd>) -> DebugDrawCmd) {
        if let Some(previous) = self.out.get_mut(self.written) {
            *previous = capture(Some(previous));
        } else {
            self.out.push(capture(None));
        }
        self.written += 1;
    }
}

impl Drop for ReuseCommands<'_> {
    fn drop(&mut self) {
        self.out.truncate(self.written);
    }
}

fn record_vertices(previous: Option<&mut DebugDrawCmd>, vertices: &[Vec2]) -> Vec<Vec2> {
    let mut buffer = match previous {
        Some(
            DebugDrawCmd::Polygon { vertices, .. } | DebugDrawCmd::SolidPolygon { vertices, .. },
        ) => core::mem::take(vertices),
        _ => Vec::new(),
    };
    buffer.clear();
    buffer.extend_from_slice(vertices);
    buffer
}

impl<Buffer: RecordCommands> DebugDraw for Buffer {
    fn draw_polygon(&mut self, transform: WorldTransform, vertices: &[Vec2], color: HexColor) {
        self.record(|previous| DebugDrawCmd::Polygon {
            transform,
            vertices: record_vertices(previous, vertices),
            color,
        });
    }

    fn draw_solid_polygon(
        &mut self,
        transform: WorldTransform,
        vertices: &[Vec2],
        radius: f32,
        color: HexColor,
    ) {
        self.record(|previous| DebugDrawCmd::SolidPolygon {
            transform,
            vertices: record_vertices(previous, vertices),
            radius,
            color,
        });
    }

    fn draw_circle(&mut self, center: Position, radius: f32, color: HexColor) {
        self.record(|_| DebugDrawCmd::Circle {
            center,
            radius,
            color,
        });
    }

    fn draw_solid_circle(
        &mut self,
        transform: WorldTransform,
        center: Vec2,
        radius: f32,
        color: HexColor,
    ) {
        self.record(|_| DebugDrawCmd::SolidCircle {
            transform,
            center,
            radius,
            color,
        });
    }

    fn draw_solid_capsule(&mut self, p1: Position, p2: Position, radius: f32, color: HexColor) {
        self.record(|_| DebugDrawCmd::SolidCapsule {
            p1,
            p2,
            radius,
            color,
        });
    }

    fn draw_line(&mut self, p1: Position, p2: Position, color: HexColor) {
        self.record(|_| DebugDrawCmd::Line { p1, p2, color });
    }

    fn draw_transform(&mut self, transform: WorldTransform) {
        self.record(|_| DebugDrawCmd::Transform(transform));
    }

    fn draw_point(&mut self, position: Position, size: f32, color: HexColor) {
        self.record(|_| DebugDrawCmd::Point {
            position,
            size,
            color,
        });
    }

    fn draw_string(&mut self, position: Position, text: &str, color: HexColor) {
        self.record(|previous| {
            let mut buffer = match previous {
                Some(DebugDrawCmd::String { text, .. }) => core::mem::take(text),
                _ => String::new(),
            };
            buffer.clear();
            buffer.push_str(text);
            DebugDrawCmd::String {
                position,
                text: buffer,
                color,
            }
        });
    }

    fn draw_bounds(&mut self, bounds: Aabb, color: HexColor) {
        self.record(|_| DebugDrawCmd::Bounds { bounds, color });
    }
}

impl World {
    /// Draw geometry and diagnostics from a shared world borrow. Callback panics resume here.
    ///
    /// # Panics
    /// Panics on invalid options or a nested debug draw of this same world.
    pub fn debug_draw<D: DebugDraw>(&self, drawer: &mut D, options: DebugDrawOptions) {
        assert_not_in_callback("World::debug_draw");
        assert!(
            !self.debug_draw_active.replace(true),
            "nested debug drawing on the same World is not supported"
        );
        let _active = DebugDrawActiveGuard(&self.debug_draw_active);
        let mut context = DrawContext {
            drawer,
            panic: SyncPanicSlot::default(),
        };
        let mut draw = unsafe { ffi::b2DefaultDebugDraw() };
        options.apply(&mut draw);
        if draw.drawJoints && draw.drawJointExtras && !self.joints_without_draw_extras.is_empty() {
            draw.drawJointExtras = false;
        }
        draw.DrawPolygonFcn = Some(draw_polygon::<D>);
        draw.DrawSolidPolygonFcn = Some(draw_solid_polygon::<D>);
        draw.DrawCircleFcn = Some(draw_circle::<D>);
        draw.DrawSolidCircleFcn = Some(draw_solid_circle::<D>);
        draw.DrawSolidCapsuleFcn = Some(draw_solid_capsule::<D>);
        draw.DrawLineFcn = Some(draw_line::<D>);
        draw.DrawTransformFcn = Some(draw_transform::<D>);
        draw.DrawPointFcn = Some(draw_point::<D>);
        draw.DrawStringFcn = Some(draw_string::<D>);
        draw.DrawBoundsFcn = Some(draw_bounds::<D>);
        draw.context = ptr::from_mut(&mut context).cast();
        // SAFETY: Box2D invokes drawing callbacks synchronously and does not retain the context.
        unsafe { ffi::b2World_Draw(self.raw(), &mut draw) };
        context.panic.resume_if_panicked();
    }

    /// Collect owned commands for later rendering.
    #[must_use]
    pub fn debug_draw_collect(&self, options: DebugDrawOptions) -> Vec<DebugDrawCmd> {
        let mut recorder = DebugDrawRecorder::new();
        self.debug_draw(&mut recorder, options);
        recorder.into_commands()
    }

    /// Collect commands, replacing the contents of `out` and reusing its capacity. Polygon
    /// vertex buffers and strings are reused when a matching command recurs at the same index.
    pub fn debug_draw_collect_into(&self, options: DebugDrawOptions, out: &mut Vec<DebugDrawCmd>) {
        let mut recorder = ReuseCommands { out, written: 0 };
        self.debug_draw(&mut recorder, options);
    }
}

struct DebugDrawActiveGuard<'a>(&'a Cell<bool>);

impl Drop for DebugDrawActiveGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

struct DrawContext<'a, D> {
    drawer: &'a mut D,
    panic: SyncPanicSlot,
}

unsafe fn with_drawer<D: DebugDraw>(context: *mut c_void, draw: impl FnOnce(&mut D)) {
    // SAFETY: Each trampoline is paired with its DrawContext and called during b2World_Draw.
    let context = unsafe { &mut *context.cast::<DrawContext<'_, D>>() };
    context.panic.catch((), || draw(context.drawer));
}

unsafe extern "C" fn draw_polygon<D: DebugDraw>(
    transform: ffi::b2WorldTransform,
    vertices: *const ffi::b2Vec2,
    count: i32,
    color: ffi::b2HexColor,
    context: *mut c_void,
) {
    unsafe {
        with_drawer::<D>(context, |drawer| {
            let vertices = if count <= 0 || vertices.is_null() {
                &[]
            } else {
                Vec2::from_ffi_slice(slice::from_raw_parts(vertices, count as usize))
            };
            drawer.draw_polygon(transform.into(), vertices, HexColor::from_raw(color));
        });
    }
}

unsafe extern "C" fn draw_solid_polygon<D: DebugDraw>(
    transform: ffi::b2WorldTransform,
    vertices: *const ffi::b2Vec2,
    count: i32,
    radius: f32,
    color: ffi::b2HexColor,
    context: *mut c_void,
) {
    unsafe {
        with_drawer::<D>(context, |drawer| {
            let vertices = if count <= 0 || vertices.is_null() {
                &[]
            } else {
                Vec2::from_ffi_slice(slice::from_raw_parts(vertices, count as usize))
            };
            drawer.draw_solid_polygon(
                transform.into(),
                vertices,
                radius,
                HexColor::from_raw(color),
            );
        });
    }
}

unsafe extern "C" fn draw_circle<D: DebugDraw>(
    center: ffi::b2Pos,
    radius: f32,
    color: ffi::b2HexColor,
    context: *mut c_void,
) {
    unsafe {
        with_drawer::<D>(context, |drawer| {
            drawer.draw_circle(center.into(), radius, HexColor::from_raw(color))
        })
    };
}

unsafe extern "C" fn draw_solid_circle<D: DebugDraw>(
    transform: ffi::b2WorldTransform,
    center: ffi::b2Vec2,
    radius: f32,
    color: ffi::b2HexColor,
    context: *mut c_void,
) {
    unsafe {
        with_drawer::<D>(context, |drawer| {
            drawer.draw_solid_circle(
                transform.into(),
                center.into(),
                radius,
                HexColor::from_raw(color),
            )
        });
    }
}

unsafe extern "C" fn draw_solid_capsule<D: DebugDraw>(
    p1: ffi::b2Pos,
    p2: ffi::b2Pos,
    radius: f32,
    color: ffi::b2HexColor,
    context: *mut c_void,
) {
    unsafe {
        with_drawer::<D>(context, |drawer| {
            drawer.draw_solid_capsule(p1.into(), p2.into(), radius, HexColor::from_raw(color))
        })
    };
}

unsafe extern "C" fn draw_line<D: DebugDraw>(
    p1: ffi::b2Pos,
    p2: ffi::b2Pos,
    color: ffi::b2HexColor,
    context: *mut c_void,
) {
    unsafe {
        with_drawer::<D>(context, |drawer| {
            drawer.draw_line(p1.into(), p2.into(), HexColor::from_raw(color))
        })
    };
}

unsafe extern "C" fn draw_transform<D: DebugDraw>(
    transform: ffi::b2WorldTransform,
    context: *mut c_void,
) {
    unsafe { with_drawer::<D>(context, |drawer| drawer.draw_transform(transform.into())) };
}

unsafe extern "C" fn draw_point<D: DebugDraw>(
    position: ffi::b2Pos,
    size: f32,
    color: ffi::b2HexColor,
    context: *mut c_void,
) {
    unsafe {
        with_drawer::<D>(context, |drawer| {
            drawer.draw_point(position.into(), size, HexColor::from_raw(color))
        })
    };
}

unsafe extern "C" fn draw_string<D: DebugDraw>(
    position: ffi::b2Pos,
    text: *const c_char,
    color: ffi::b2HexColor,
    context: *mut c_void,
) {
    unsafe {
        with_drawer::<D>(context, |drawer| {
            let text = if text.is_null() {
                std::borrow::Cow::Borrowed("")
            } else {
                CStr::from_ptr(text).to_string_lossy()
            };
            drawer.draw_string(position.into(), &text, HexColor::from_raw(color));
        });
    }
}

unsafe extern "C" fn draw_bounds<D: DebugDraw>(
    bounds: ffi::b2AABB,
    color: ffi::b2HexColor,
    context: *mut c_void,
) {
    unsafe {
        with_drawer::<D>(context, |drawer| {
            drawer.draw_bounds(bounds.into(), HexColor::from_raw(color))
        })
    };
}

#[cfg(feature = "bytemuck")]
mod bytemuck_interop {
    use super::HexColor;

    unsafe impl bytemuck::Zeroable for HexColor {}
    unsafe impl bytemuck::Pod for HexColor {}
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind, panic_any};

    use super::*;
    use crate::{
        BodyDef, Capsule, Circle, FilterJointDef, JointBase, MoverJointDef, PogoJointDef, Polygon,
        RevoluteJointDef, Segment, ShapeDef, ShapeId, SurfaceMaterial, WeldJointDef,
    };

    fn scene(origin: Position) -> World {
        let mut world = World::default();
        let ground = world.create_body(BodyDef::static_body().position(origin));
        let actor = world.create_body(
            BodyDef::dynamic()
                .position(origin + 5.0 * Vec2::X)
                .name("actor"),
        );
        let circle = Circle::new([0.25, 0.0], 0.5);
        let capsule = Capsule::new([0.0, -0.5], [0.0, 0.5], 0.25);
        let segment = Segment::new([-2.0, -1.0], [2.0, -1.0]);
        let polygon = Polygon::rounded_box(1.0, 0.5, 0.1);
        let def = ShapeDef::default()
            .material(SurfaceMaterial::default().custom_color(HexColor::BOX2D_BLUE.0));
        world.create_polygon_shape(ground, def, polygon).unwrap();
        world.create_segment_shape(ground, def, segment).unwrap();
        world.create_circle_shape(actor, def, circle).unwrap();
        world.create_capsule_shape(actor, def, capsule).unwrap();
        let base = JointBase::new(ground, actor);
        world.create_weld_joint(WeldJointDef::new(base)).unwrap();
        world
            .create_revolute_joint(RevoluteJointDef::new(base))
            .unwrap();
        world
            .create_filter_joint(FilterJointDef::new(base))
            .unwrap();
        world
    }

    #[test]
    fn rgb_channels_and_options_match_the_native_interface() {
        let color = HexColor::from_rgb(255, 128, 64);
        assert_eq!(color.0, 0xff8040);
        assert_eq!(color.to_rgb_u8(), [255, 128, 64]);
        assert_eq!(color.to_rgb_f32(), [1.0, 128.0 / 255.0, 64.0 / 255.0]);
        let mut raw = unsafe { ffi::b2DefaultDebugDraw() };
        let options = DebugDrawOptions::default();
        assert_eq!(options.draw_shapes, raw.drawShapes);
        assert_eq!(options.draw_joints, raw.drawJoints);
        assert_eq!(options.drawing_bounds, raw.drawingBounds.into());

        let aabb = Aabb::new([-2.0, -3.0], [2.0, 3.0]);
        options
            .shapes(false)
            .joints(true)
            .joint_extras(true)
            .bounds(true)
            .mass(true)
            .body_names(true)
            .contacts(true)
            .graph_colors(true)
            .contact_normals(true)
            .contact_forces(true)
            .contact_features(true)
            .friction_forces(true)
            .islands(true)
            .drawing_bounds(aabb)
            .apply(&mut raw);
        assert!(!raw.drawShapes);
        assert!(
            raw.drawJoints
                && raw.drawJointExtras
                && raw.drawBounds
                && raw.drawMass
                && raw.drawBodyNames
        );
        assert!(
            raw.drawContacts
                && raw.drawGraphColors
                && raw.drawContactNormals
                && raw.drawContactFeatures
        );
        assert!(raw.drawContactForces && raw.drawFrictionForces && raw.drawIslands);
        assert_eq!(Aabb::from(raw.drawingBounds), aabb);
    }

    #[test]
    fn records_world_geometry_annotations_and_joint_primitives() {
        let origin = Position::new(8.0, 3.0);
        let world = scene(origin);
        let options = DebugDrawOptions::default()
            .bounds(true)
            .joints(true)
            .mass(true)
            .body_names(true);
        let actor = origin + 5.0 * Vec2::X;
        let mut recorder = DebugDrawRecorder::new();
        world.debug_draw(&mut recorder, options);
        let commands = recorder.into_commands();
        assert_eq!(commands, world.debug_draw_collect(options));
        assert!(commands.iter().any(|cmd| matches!(cmd,
            DebugDrawCmd::SolidPolygon { transform, vertices, radius, color }
            if transform.p == origin && vertices.len() == 4 && *radius == 0.1 && *color == HexColor::BOX2D_BLUE
        )));
        assert!(commands.iter().any(|cmd| matches!(cmd,
            DebugDrawCmd::SolidCircle { transform, center, radius, .. }
            if transform.p == actor && *center == Vec2::new(0.25, 0.0) && *radius == 0.5
        )));
        assert!(commands.iter().any(|cmd| matches!(cmd,
            DebugDrawCmd::SolidCapsule { p1, p2, radius, .. }
            if *p1 == actor - 0.5 * Vec2::Y && *p2 == actor + 0.5 * Vec2::Y && *radius == 0.25
        )));
        assert!(commands.iter().any(|cmd| matches!(cmd,
            DebugDrawCmd::Line { p1, p2, .. }
            if *p1 == origin + Vec2::new(-2.0, -1.0) && *p2 == origin + Vec2::new(2.0, -1.0)
        )));
        assert!(
            commands
                .iter()
                .any(|cmd| matches!(cmd, DebugDrawCmd::Transform(_)))
        );
        assert!(
            commands
                .iter()
                .any(|cmd| matches!(cmd, DebugDrawCmd::Bounds { .. }))
        );
        assert!(commands.iter().any(|cmd| matches!(cmd,
            DebugDrawCmd::Point { position, size, .. } if *position == actor && *size == 8.0
        )));
        assert!(
            commands
                .iter()
                .any(|cmd| matches!(cmd, DebugDrawCmd::String { text, .. } if text == "actor"))
        );
        assert!(commands.iter().any(
            |cmd| matches!(cmd, DebugDrawCmd::Polygon { vertices, .. } if vertices.len() == 4)
        ));
        assert!(
            commands
                .iter()
                .any(|cmd| matches!(cmd, DebugDrawCmd::Circle { center, .. } if *center == actor))
        );
    }

    #[test]
    fn draw_regions_and_reusable_command_buffer() {
        let world = scene(Position::ZERO);
        let options = DebugDrawOptions::default();
        let mut out = Vec::with_capacity(32);
        let capacity = out.capacity();
        world.debug_draw_collect_into(options, &mut out);
        assert_eq!(out.len(), 4);
        let region = Aabb::new([-3.0, -2.0], [3.0, 2.0]);
        let clipped = options.drawing_bounds(region);
        world.debug_draw_collect_into(clipped, &mut out);
        assert_eq!(out.len(), 2);
        assert!(
            out.iter()
                .any(|cmd| matches!(cmd, DebugDrawCmd::SolidPolygon { .. }))
        );
        world.debug_draw_collect_into(clipped.use_drawing_bounds(false), &mut out);
        assert_eq!(out.len(), 4);
        world.debug_draw_collect_into(options.shapes(false), &mut out);
        assert!(out.is_empty());
        assert_eq!(out.capacity(), capacity);
    }

    #[test]
    fn repeated_draws_retain_polygon_and_string_capacity() {
        let world = scene(Position::ZERO);
        let options = DebugDrawOptions::default().body_names(true);
        let mut out = world.debug_draw_collect(options);
        for command in &mut out {
            match command {
                DebugDrawCmd::SolidPolygon { vertices, .. } => vertices.reserve(128),
                DebugDrawCmd::String { text, .. } => text.reserve(128),
                _ => {}
            }
        }
        world.debug_draw_collect_into(options, &mut out);
        assert!(out.iter().any(|cmd| matches!(cmd, DebugDrawCmd::SolidPolygon { vertices, .. } if vertices.capacity() >= 128)));
        assert!(out.iter().any(|cmd| matches!(cmd, DebugDrawCmd::String { text, .. } if text == "actor" && text.capacity() >= 128)));
    }

    #[test]
    fn a_draw_panic_skips_later_callbacks_and_drawing_recovers() {
        struct PanickingDrawer(usize);
        impl DebugDraw for PanickingDrawer {
            fn draw_solid_polygon(&mut self, _: WorldTransform, _: &[Vec2], _: f32, _: HexColor) {
                self.0 += 1;
                panic_any(17_u8);
            }

            fn draw_solid_circle(&mut self, _: WorldTransform, _: Vec2, _: f32, _: HexColor) {
                self.0 += 1;
            }
        }
        let world = scene(Position::ZERO);
        let mut drawer = PanickingDrawer(0);
        let options = DebugDrawOptions::default();
        let err =
            catch_unwind(AssertUnwindSafe(|| world.debug_draw(&mut drawer, options))).unwrap_err();
        assert_eq!(*err.downcast::<u8>().unwrap(), 17);
        assert_eq!(drawer.0, 1);
        assert_eq!(world.debug_draw_collect(options).len(), 4);
    }

    #[test]
    fn draw_callback_can_read_world_and_draw_another_world() {
        struct Inspect<'a> {
            world: &'a World,
            other: &'a World,
            shape: ShapeId,
            calls: usize,
        }

        impl DebugDraw for Inspect<'_> {
            fn draw_solid_circle(&mut self, _: WorldTransform, _: Vec2, _: f32, _: HexColor) {
                assert!(self.world.is_shape_valid(self.shape));
                let shape = self.world.shape(self.shape).unwrap();
                assert_eq!(self.world.body(shape.body_id()).unwrap().name(), "marker");
                assert_eq!(
                    self.other
                        .debug_draw_collect(DebugDrawOptions::default())
                        .len(),
                    4
                );
                self.calls += 1;
            }
        }

        let mut world = World::default();
        let marker = world.create_body(BodyDef::static_body().name("marker"));
        let shape = world
            .create_circle_shape(marker, ShapeDef::default(), Circle::unit(1.0))
            .unwrap();
        let other = scene(Position::ZERO);
        let mut drawer = Inspect {
            world: &world,
            other: &other,
            shape,
            calls: 0,
        };
        world.debug_draw(&mut drawer, DebugDrawOptions::default());
        assert_eq!(drawer.calls, 1);
    }

    #[test]
    fn nested_draw_of_same_world_panics_and_resets_the_draw_guard() {
        struct NestedDraw<'a>(&'a World);

        impl DebugDraw for NestedDraw<'_> {
            fn draw_solid_polygon(&mut self, _: WorldTransform, _: &[Vec2], _: f32, _: HexColor) {
                let _ = self.0.debug_draw_collect(DebugDrawOptions::default());
            }
        }

        let world = scene(Position::ZERO);
        let options = DebugDrawOptions::default();
        let error = catch_unwind(AssertUnwindSafe(|| {
            world.debug_draw(&mut NestedDraw(&world), options)
        }))
        .unwrap_err();
        assert_eq!(
            error.downcast_ref::<&str>(),
            Some(&"nested debug drawing on the same World is not supported")
        );
        assert_eq!(world.debug_draw_collect(options).len(), 4);
    }

    #[test]
    fn invalid_draw_scales_are_rejected_without_leaving_draw_active() {
        let world = scene(Position::ZERO);
        let options = DebugDrawOptions::default();
        for invalid in [options.force_scale(f32::NAN), options.joint_scale(-1.0)] {
            assert!(catch_unwind(AssertUnwindSafe(|| world.debug_draw_collect(invalid))).is_err());
        }
        assert_eq!(world.debug_draw_collect(options).len(), 4);
    }

    #[test]
    fn mover_and_pogo_disable_joint_extras_until_destroyed() {
        let mut world = scene(Position::ZERO);
        let anchor = world.create_body(BodyDef::static_body());
        let actor = world.create_body(BodyDef::dynamic().position([2.0, 0.0]));
        let base = JointBase::new(anchor, actor);
        let options = DebugDrawOptions::default().joints(true).joint_extras(true);
        let extras = world.debug_draw_collect(options);
        let mover = world.create_mover_joint(MoverJointDef::new(base)).unwrap();
        let pogo = world.create_pogo_joint(PogoJointDef::new(base)).unwrap();
        assert_eq!(
            world.debug_draw_collect(options),
            world.debug_draw_collect(options.joint_extras(false))
        );
        assert!(world.destroy_joint(mover));
        assert_eq!(world.joints_without_draw_extras, [pogo]);
        assert!(world.destroy_body(actor));
        assert!(world.joints_without_draw_extras.is_empty());
        assert_eq!(world.debug_draw_collect(options), extras);
    }

    #[cfg(feature = "double-precision")]
    #[test]
    fn draw_preserves_fractional_positions_far_from_the_origin() {
        let origin = Position::new(10_000_000.25, 10_000_000.25);
        let world = scene(origin);
        let commands = world.debug_draw_collect(DebugDrawOptions::default());
        assert!(commands.iter().any(|cmd| matches!(cmd,
            DebugDrawCmd::SolidCircle { transform, .. } if transform.p == origin + 5.0 * Vec2::X
        )));
        assert!(commands.iter().any(|cmd| matches!(cmd,
            DebugDrawCmd::SolidCapsule { p2, .. } if *p2 == origin + Vec2::new(5.0, 0.5)
        )));
    }
}
