//! World-level simulation effects.

use core::borrow::Borrow;

use boxdd_sys::ffi;

use super::World;
use crate::core::callback_guard::assert_not_in_callback;
use crate::math::{Position, is_non_negative};

/// A radial impulse applied to dynamic shapes in a region of the world.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ExplosionDef {
    pub mask_bits: u64,
    pub position: Position,
    pub radius: f32,
    pub falloff: f32,
    /// Impulse per unit of exposed shape length. A negative value pulls shapes inward.
    pub impulse_per_length: f32,
}

impl Default for ExplosionDef {
    fn default() -> Self {
        let raw = unsafe { ffi::b2DefaultExplosionDef() };
        Self {
            mask_bits: raw.maskBits,
            position: raw.position.into(),
            radius: raw.radius,
            falloff: raw.falloff,
            impulse_per_length: raw.impulsePerLength,
        }
    }
}

impl ExplosionDef {
    #[must_use]
    pub const fn mask_bits(mut self, bits: u64) -> Self {
        self.mask_bits = bits;
        self
    }

    #[must_use]
    pub fn position(mut self, position: impl Into<Position>) -> Self {
        self.position = position.into();
        self
    }

    #[must_use]
    pub const fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    #[must_use]
    pub const fn falloff(mut self, falloff: f32) -> Self {
        self.falloff = falloff;
        self
    }

    #[must_use]
    pub const fn impulse_per_length(mut self, impulse: f32) -> Self {
        self.impulse_per_length = impulse;
        self
    }
}

impl World {
    /// Apply a radial impulse to circles, capsules, and polygons matching the mask.
    pub fn explode(&mut self, def: impl Borrow<ExplosionDef>) {
        assert_not_in_callback("World::explode");
        let def = def.borrow();
        if !def.position.is_finite()
            || !is_non_negative(def.radius)
            || !is_non_negative(def.falloff)
            || !(def.radius + def.falloff).is_finite()
            || !def.impulse_per_length.is_finite()
        {
            return;
        }
        let raw = ffi::b2ExplosionDef {
            maskBits: def.mask_bits,
            position: def.position.into(),
            radius: def.radius,
            falloff: def.falloff,
            impulsePerLength: def.impulse_per_length,
        };
        unsafe { ffi::b2World_Explode(self.raw(), &raw) };
    }
}
