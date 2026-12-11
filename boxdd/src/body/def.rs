use std::ffi::CString;

use boxdd_sys::ffi;

use crate::core::global::WORLD_SLOTS_LOCK;
use crate::error::{Error, Result};
use crate::math::{Position, Rot, Vec2};

/// Determines how a rigid body moves and responds to forces.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BodyType {
    Static,
    Kinematic,
    Dynamic,
}

impl From<ffi::b2BodyType> for BodyType {
    fn from(raw: ffi::b2BodyType) -> Self {
        match raw {
            ffi::b2BodyType_b2_staticBody => Self::Static,
            ffi::b2BodyType_b2_kinematicBody => Self::Kinematic,
            ffi::b2BodyType_b2_dynamicBody => Self::Dynamic,
            _ => unreachable!("unknown Box2D body type"),
        }
    }
}

impl From<BodyType> for ffi::b2BodyType {
    fn from(body_type: BodyType) -> Self {
        match body_type {
            BodyType::Static => ffi::b2BodyType_b2_staticBody,
            BodyType::Kinematic => ffi::b2BodyType_b2_kinematicBody,
            BodyType::Dynamic => ffi::b2BodyType_b2_dynamicBody,
        }
    }
}

/// Parameters for creating a rigid body. Defaults come from Box2D.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BodyDef {
    pub body_type: BodyType,
    pub position: Position,
    pub rotation: Rot,
    pub linear_velocity: Vec2,
    pub angular_velocity: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub gravity_scale: f32,
    pub sleep_threshold: f32,
    pub safety_factor: f32,
    /// Optional debug name, truncated to Box2D's byte limit at a UTF-8 boundary.
    pub name: Option<String>,
    pub fixed_rotation: bool,
    pub enable_sleep: bool,
    pub is_awake: bool,
    pub is_bullet: bool,
    pub is_enabled: bool,
    pub allow_fast_rotation: bool,
    pub enable_contact_recycling: bool,
}

impl Default for BodyDef {
    fn default() -> Self {
        let raw = {
            let _guard = WORLD_SLOTS_LOCK
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            unsafe { ffi::b2DefaultBodyDef() }
        };
        Self {
            body_type: raw.type_.into(),
            position: raw.position.into(),
            rotation: raw.rotation.into(),
            linear_velocity: raw.linearVelocity.into(),
            angular_velocity: raw.angularVelocity,
            linear_damping: raw.linearDamping,
            angular_damping: raw.angularDamping,
            gravity_scale: raw.gravityScale,
            sleep_threshold: raw.sleepThreshold,
            safety_factor: raw.safetyFactor,
            name: None,
            fixed_rotation: raw.fixedRotation,
            enable_sleep: raw.enableSleep,
            is_awake: raw.isAwake,
            is_bullet: raw.isBullet,
            is_enabled: raw.isEnabled,
            allow_fast_rotation: raw.allowFastRotation,
            enable_contact_recycling: raw.enableContactRecycling,
        }
    }
}

impl BodyDef {
    #[must_use]
    pub fn static_body() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn kinematic() -> Self {
        Self::default().body_type(BodyType::Kinematic)
    }

    #[must_use]
    pub fn dynamic() -> Self {
        Self::default().body_type(BodyType::Dynamic)
    }

    #[must_use]
    pub fn body_type(mut self, body_type: BodyType) -> Self {
        self.body_type = body_type;
        self
    }

    #[must_use]
    pub fn position(mut self, position: impl Into<Position>) -> Self {
        self.position = position.into();
        self
    }

    #[must_use]
    pub fn rotation(mut self, rotation: Rot) -> Self {
        self.rotation = rotation;
        self
    }

    #[must_use]
    pub fn linear_velocity(mut self, velocity: impl Into<Vec2>) -> Self {
        self.linear_velocity = velocity.into();
        self
    }

    #[must_use]
    pub fn angular_velocity(mut self, velocity: f32) -> Self {
        self.angular_velocity = velocity;
        self
    }

    #[must_use]
    pub fn linear_damping(mut self, damping: f32) -> Self {
        self.linear_damping = damping;
        self
    }

    #[must_use]
    pub fn angular_damping(mut self, damping: f32) -> Self {
        self.angular_damping = damping;
        self
    }

    #[must_use]
    pub fn gravity_scale(mut self, scale: f32) -> Self {
        self.gravity_scale = scale;
        self
    }

    #[must_use]
    pub fn sleep_threshold(mut self, threshold: f32) -> Self {
        self.sleep_threshold = threshold;
        self
    }

    #[must_use]
    pub fn safety_factor(mut self, factor: f32) -> Self {
        self.safety_factor = factor;
        self
    }

    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    #[must_use]
    pub fn fixed_rotation(mut self, flag: bool) -> Self {
        self.fixed_rotation = flag;
        self
    }

    #[must_use]
    pub fn enable_sleep(mut self, flag: bool) -> Self {
        self.enable_sleep = flag;
        self
    }

    #[must_use]
    pub fn is_awake(mut self, flag: bool) -> Self {
        self.is_awake = flag;
        self
    }

    #[must_use]
    pub fn is_bullet(mut self, flag: bool) -> Self {
        self.is_bullet = flag;
        self
    }

    #[must_use]
    pub fn is_enabled(mut self, flag: bool) -> Self {
        self.is_enabled = flag;
        self
    }

    #[must_use]
    pub fn allow_fast_rotation(mut self, flag: bool) -> Self {
        self.allow_fast_rotation = flag;
        self
    }

    #[must_use]
    pub fn enable_contact_recycling(mut self, flag: bool) -> Self {
        self.enable_contact_recycling = flag;
        self
    }

    pub(super) fn to_raw(&self) -> ffi::b2BodyDef {
        let mut raw = unsafe { ffi::b2DefaultBodyDef() };
        raw.type_ = self.body_type.into();
        raw.position = self.position.into();
        raw.rotation = self.rotation.into();
        raw.linearVelocity = self.linear_velocity.into();
        raw.angularVelocity = self.angular_velocity;
        raw.linearDamping = self.linear_damping;
        raw.angularDamping = self.angular_damping;
        raw.gravityScale = self.gravity_scale;
        raw.sleepThreshold = self.sleep_threshold;
        raw.safetyFactor = self.safety_factor;
        raw.fixedRotation = self.fixed_rotation;
        raw.enableSleep = self.enable_sleep;
        raw.isAwake = self.is_awake;
        raw.isBullet = self.is_bullet;
        raw.isEnabled = self.is_enabled;
        raw.allowFastRotation = self.allow_fast_rotation;
        raw.enableContactRecycling = self.enable_contact_recycling;
        raw
    }
}

pub(super) fn body_name(name: &str) -> Result<CString> {
    if name.as_bytes().contains(&0) {
        return Err(Error::NulByte);
    }
    let end = name.floor_char_boundary(ffi::B2_NAME_LENGTH as usize);
    CString::new(&name[..end]).map_err(|_| Error::NulByte)
}
