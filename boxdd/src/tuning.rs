//! Surface materials, mass properties, and spring/constraint tuning values.

use boxdd_sys::ffi;

use crate::math::{Vec2, is_non_negative};

const MAX_HERTZ: f32 = 1.0e6;
const MAX_DAMPING_RATIO: f32 = 1.0e6;

pub(crate) fn is_valid_hertz(value: f32) -> bool {
    (0.0..=MAX_HERTZ).contains(&value)
}

pub(crate) fn is_valid_damping_ratio(value: f32) -> bool {
    (0.0..=MAX_DAMPING_RATIO).contains(&value)
}

/// Largest duration that leaves headroom for the squared spring coefficients in `f32`.
pub(crate) fn max_soft_step_duration() -> f32 {
    f32::MAX.sqrt() / (4.0 * core::f32::consts::TAU * MAX_HERTZ)
}

/// Stiffness, damping, and maximum push speed for overlap resolution.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ContactTuning {
    /// Contact stiffness in Hertz, from zero through `1.0e6`.
    pub hertz: f32,
    /// Dimensionless contact damping ratio, from zero through `1.0e6`.
    pub damping_ratio: f32,
    /// Maximum overlap resolution speed in world units per second.
    pub push_speed: f32,
}

impl ContactTuning {
    pub(crate) fn is_valid(self) -> bool {
        is_valid_hertz(self.hertz)
            && is_valid_damping_ratio(self.damping_ratio)
            && is_non_negative(self.push_speed)
    }
}

/// Surface material properties attached to a shape or chain segment.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SurfaceMaterial {
    /// Coulomb (dry) friction coefficient, usually in `[0, 1]`.
    pub friction: f32,
    /// Restitution (bounciness), usually in `[0, 1]`.
    pub restitution: f32,
    /// Rolling resistance, usually in `[0, 1]`.
    pub rolling_resistance: f32,
    /// Tangent speed for conveyor belt effects (m/s).
    pub tangent_speed: f32,
    /// Application-defined material identifier passed to friction/restitution mixing callbacks.
    pub user_material_id: u64,
    /// Optional RGB hex color for debug draw (`0` = automatic color).
    pub custom_color: u32,
}

impl Default for SurfaceMaterial {
    #[inline]
    fn default() -> Self {
        Self::from(unsafe { ffi::b2DefaultSurfaceMaterial() })
    }
}

impl SurfaceMaterial {
    #[inline]
    #[must_use]
    pub const fn friction(mut self, friction: f32) -> Self {
        self.friction = friction;
        self
    }

    #[inline]
    #[must_use]
    pub const fn restitution(mut self, restitution: f32) -> Self {
        self.restitution = restitution;
        self
    }

    #[inline]
    #[must_use]
    pub const fn rolling_resistance(mut self, rolling_resistance: f32) -> Self {
        self.rolling_resistance = rolling_resistance;
        self
    }

    #[inline]
    #[must_use]
    pub const fn tangent_speed(mut self, tangent_speed: f32) -> Self {
        self.tangent_speed = tangent_speed;
        self
    }

    #[inline]
    #[must_use]
    pub const fn user_material_id(mut self, id: u64) -> Self {
        self.user_material_id = id;
        self
    }

    #[inline]
    #[must_use]
    pub const fn custom_color(mut self, rgb_hex: u32) -> Self {
        self.custom_color = rgb_hex;
        self
    }
}

impl From<ffi::b2SurfaceMaterial> for SurfaceMaterial {
    #[inline]
    fn from(raw: ffi::b2SurfaceMaterial) -> Self {
        Self {
            friction: raw.friction,
            restitution: raw.restitution,
            rolling_resistance: raw.rollingResistance,
            tangent_speed: raw.tangentSpeed,
            user_material_id: raw.userMaterialId,
            custom_color: raw.customColor,
        }
    }
}

impl From<SurfaceMaterial> for ffi::b2SurfaceMaterial {
    #[inline]
    fn from(mat: SurfaceMaterial) -> Self {
        Self {
            friction: mat.friction,
            restitution: mat.restitution,
            rollingResistance: mat.rolling_resistance,
            tangentSpeed: mat.tangent_speed,
            userMaterialId: mat.user_material_id,
            customColor: mat.custom_color,
        }
    }
}

/// Mass and rotational inertia data computed for a shape or rigid body.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MassData {
    /// Mass in kilograms.
    pub mass: f32,
    /// Center of mass in local coordinates.
    pub center: Vec2,
    /// Rotational inertia about the local origin (`kg * m^2`).
    pub rotational_inertia: f32,
}

impl MassData {
    #[inline]
    #[must_use]
    pub fn new(mass: f32, center: impl Into<Vec2>, rotational_inertia: f32) -> Self {
        Self {
            mass,
            center: center.into(),
            rotational_inertia,
        }
    }

    pub(crate) fn is_valid(self) -> bool {
        is_non_negative(self.mass)
            && self.center.is_finite()
            && is_non_negative(self.rotational_inertia)
    }
}

impl From<ffi::b2MassData> for MassData {
    #[inline]
    fn from(raw: ffi::b2MassData) -> Self {
        Self {
            mass: raw.mass,
            center: Vec2::from(raw.center),
            rotational_inertia: raw.rotationalInertia,
        }
    }
}

impl From<MassData> for ffi::b2MassData {
    #[inline]
    fn from(data: MassData) -> Self {
        Self {
            mass: data.mass,
            center: data.center.into(),
            rotationalInertia: data.rotational_inertia,
        }
    }
}

/// Soft constraint tuning parameters (frequency in Hertz + damping ratio).
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConstraintTuning {
    /// Constraint stiffness in cycles per second (Hz). `0.0` disables softness / spring.
    pub hertz: f32,
    /// Dimensionless damping ratio (`1.0` = critically damped).
    pub damping_ratio: f32,
}

impl ConstraintTuning {
    #[inline]
    #[must_use]
    pub const fn new(hertz: f32, damping_ratio: f32) -> Self {
        Self {
            hertz,
            damping_ratio,
        }
    }
}

impl Default for ConstraintTuning {
    #[inline]
    fn default() -> Self {
        Self {
            hertz: 0.0,
            damping_ratio: 0.0,
        }
    }
}
