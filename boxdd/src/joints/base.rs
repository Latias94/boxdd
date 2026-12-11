use std::sync::OnceLock;

use boxdd_sys::ffi;

use crate::id::WorldToken;
use crate::{BodyId, ConstraintTuning, Error, Position, Result, Rot, Transform, Vec2, World};

/// Common joint configuration. Frames are relative to each body's origin.
///
/// The default has unassigned body IDs. Use [`JointBase::new`] to specify the bodies.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct JointBase {
    pub body_a: BodyId,
    pub body_b: BodyId,
    pub local_frame_a: Transform,
    pub local_frame_b: Transform,
    /// Force threshold for joint events, in newtons.
    pub force_threshold: f32,
    /// Torque threshold for joint events, in newton-metres.
    pub torque_threshold: f32,
    pub constraint_hertz: f32,
    pub constraint_damping_ratio: f32,
    pub draw_scale: f32,
    pub collide_connected: bool,
}

impl Default for JointBase {
    fn default() -> Self {
        Self::from_native_default(unsafe { ffi::b2DefaultFilterJointDef() }.base)
    }
}

impl JointBase {
    /// Attach two bodies using identity local frames and Box2D's default tuning.
    #[must_use]
    pub fn new(body_a: BodyId, body_b: BodyId) -> Self {
        Self::from_native(
            unsafe { ffi::b2DefaultFilterJointDef() }.base,
            body_a,
            body_b,
        )
    }

    /// Place both frames at a shared world point with their axes aligned to the world axes.
    pub fn from_world_anchor(
        world: &World,
        body_a: BodyId,
        body_b: BodyId,
        anchor: impl Into<Position>,
    ) -> Result<Self> {
        let anchor = anchor.into();
        Self::from_world_anchors(world, body_a, body_b, anchor, anchor)
    }

    /// Place the frames at separate world points with their axes aligned to the world axes.
    pub fn from_world_anchors(
        world: &World,
        body_a: BodyId,
        body_b: BodyId,
        anchor_a: impl Into<Position>,
        anchor_b: impl Into<Position>,
    ) -> Result<Self> {
        Self::from_world_frames(
            world,
            body_a,
            body_b,
            [anchor_a.into(), anchor_b.into()],
            |body| Rot::from(unsafe { ffi::b2Body_GetTransform(body) }.q).inverse(),
            "JointBase::from_world_anchors",
        )
    }

    /// Place both frames at a shared world point and align their x axes with a world direction.
    pub fn from_world_anchor_and_axis(
        world: &World,
        body_a: BodyId,
        body_b: BodyId,
        anchor: impl Into<Position>,
        axis: impl Into<Vec2>,
    ) -> Result<Self> {
        let operation = "JointBase::from_world_anchor_and_axis";
        let anchor = anchor.into();
        let axis = axis.into();
        let scale = axis.x.abs().max(axis.y.abs());
        if !axis.is_finite() || scale == 0.0 {
            return Err(Error::invalid_argument(
                operation,
                "expected a finite nonzero axis",
            ));
        }
        let axis = (axis / scale).normalize_or_zero();
        Self::from_world_frames(
            world,
            body_a,
            body_b,
            [anchor; 2],
            |body| {
                let local = unsafe { ffi::b2Body_GetLocalVector(body, axis.into()) };
                Rot::from_cos_sin(local.x, local.y).normalize()
            },
            operation,
        )
    }

    fn from_world_frames(
        world: &World,
        body_a: BodyId,
        body_b: BodyId,
        [anchor_a, anchor_b]: [Position; 2],
        rotation: impl Fn(ffi::b2BodyId) -> Rot,
        operation: &'static str,
    ) -> Result<Self> {
        let (raw_a, raw_b) = check_bodies(world, body_a, body_b, operation)?;
        let point_a = Vec2::from(unsafe { ffi::b2Body_GetLocalPoint(raw_a, anchor_a.into()) });
        let point_b = Vec2::from(unsafe { ffi::b2Body_GetLocalPoint(raw_b, anchor_b.into()) });
        if !point_a.is_finite() || !point_b.is_finite() {
            return Err(Error::invalid_argument(
                operation,
                "anchors must produce finite local positions",
            ));
        }
        Ok(Self::new(body_a, body_b).local_frames(
            Transform::new(point_a, rotation(raw_a)),
            Transform::new(point_b, rotation(raw_b)),
        ))
    }

    #[must_use]
    pub const fn local_frames(mut self, frame_a: Transform, frame_b: Transform) -> Self {
        self.local_frame_a = frame_a;
        self.local_frame_b = frame_b;
        self
    }

    #[must_use]
    pub const fn local_frame_a(mut self, frame: Transform) -> Self {
        self.local_frame_a = frame;
        self
    }

    #[must_use]
    pub const fn local_frame_b(mut self, frame: Transform) -> Self {
        self.local_frame_b = frame;
        self
    }

    #[must_use]
    pub const fn force_threshold(mut self, threshold: f32) -> Self {
        self.force_threshold = threshold;
        self
    }

    #[must_use]
    pub const fn torque_threshold(mut self, threshold: f32) -> Self {
        self.torque_threshold = threshold;
        self
    }

    #[must_use]
    pub const fn constraint_tuning(mut self, tuning: ConstraintTuning) -> Self {
        self.constraint_hertz = tuning.hertz;
        self.constraint_damping_ratio = tuning.damping_ratio;
        self
    }

    #[must_use]
    pub const fn draw_scale(mut self, scale: f32) -> Self {
        self.draw_scale = scale;
        self
    }

    #[must_use]
    pub const fn collide_connected(mut self, flag: bool) -> Self {
        self.collide_connected = flag;
        self
    }

    fn from_native(raw: ffi::b2JointDef, body_a: BodyId, body_b: BodyId) -> Self {
        Self {
            body_a,
            body_b,
            local_frame_a: raw.localFrameA.into(),
            local_frame_b: raw.localFrameB.into(),
            force_threshold: raw.forceThreshold,
            torque_threshold: raw.torqueThreshold,
            constraint_hertz: raw.constraintHertz,
            constraint_damping_ratio: raw.constraintDampingRatio,
            draw_scale: raw.drawScale,
            collide_connected: raw.collideConnected,
        }
    }

    pub(super) fn from_native_default(raw: ffi::b2JointDef) -> Self {
        static UNASSIGNED: OnceLock<WorldToken> = OnceLock::new();
        let world = *UNASSIGNED.get_or_init(WorldToken::next);
        Self::from_native(
            raw,
            BodyId::from_raw(raw.bodyIdA, world),
            BodyId::from_raw(raw.bodyIdB, world),
        )
    }

    pub(super) fn to_raw(self, world: &World, operation: &'static str) -> Result<ffi::b2JointDef> {
        let (body_a, body_b) = check_bodies(world, self.body_a, self.body_b, operation)?;
        let local_frame_a = self.local_frame_a.into();
        let local_frame_b = self.local_frame_b.into();
        if !unsafe {
            ffi::b2IsValidTransform(local_frame_a) && ffi::b2IsValidTransform(local_frame_b)
        } {
            return Err(Error::invalid_argument(
                operation,
                "expected valid joint frames",
            ));
        }
        if ![
            self.force_threshold,
            self.torque_threshold,
            self.constraint_hertz,
            self.constraint_damping_ratio,
        ]
        .into_iter()
        .all(is_non_negative)
            || !self.draw_scale.is_finite()
        {
            return Err(Error::invalid_argument(
                operation,
                "invalid joint tuning or thresholds",
            ));
        }
        Ok(ffi::b2JointDef {
            userData: core::ptr::null_mut(),
            bodyIdA: body_a,
            bodyIdB: body_b,
            localFrameA: local_frame_a,
            localFrameB: local_frame_b,
            forceThreshold: self.force_threshold,
            torqueThreshold: self.torque_threshold,
            constraintHertz: self.constraint_hertz,
            constraintDampingRatio: self.constraint_damping_ratio,
            drawScale: self.draw_scale,
            collideConnected: self.collide_connected,
        })
    }
}

fn check_bodies(
    world: &World,
    body_a: BodyId,
    body_b: BodyId,
    operation: &'static str,
) -> Result<(ffi::b2BodyId, ffi::b2BodyId)> {
    let raw_a = world.check_body(body_a)?;
    let raw_b = world.check_body(body_b)?;
    if body_a == body_b {
        return Err(Error::invalid_argument(
            operation,
            "expected two distinct bodies",
        ));
    }
    Ok((raw_a, raw_b))
}

pub(super) fn is_non_negative(value: f32) -> bool {
    value.is_finite() && value >= 0.0
}
