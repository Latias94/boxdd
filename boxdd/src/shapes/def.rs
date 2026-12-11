use boxdd_sys::ffi;

use crate::core::global::ensure_runtime_initialized;
use crate::filter::Filter;
use crate::tuning::SurfaceMaterial;

/// Parameters shared by the shapes that can be attached to a body.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ShapeDef {
    pub material: SurfaceMaterial,
    pub density: f32,
    pub filter: Filter,
    /// Opt into the world's custom filter callback for pairs involving this shape.
    pub enable_custom_filtering: bool,
    pub is_sensor: bool,
    /// Overlap events require this flag on both the sensor and the visiting shape.
    pub enable_sensor_events: bool,
    pub enable_contact_events: bool,
    pub enable_hit_events: bool,
    pub enable_pre_solve_events: bool,
    pub invoke_contact_creation: bool,
    /// If disabled, update the body's mass from its shapes before stepping the world.
    pub update_body_mass: bool,
}

impl Default for ShapeDef {
    fn default() -> Self {
        ensure_runtime_initialized();
        let raw = unsafe { ffi::b2DefaultShapeDef() };
        Self {
            material: raw.material.into(),
            density: raw.density,
            filter: raw.filter.into(),
            enable_custom_filtering: raw.enableCustomFiltering,
            is_sensor: raw.isSensor,
            enable_sensor_events: raw.enableSensorEvents,
            enable_contact_events: raw.enableContactEvents,
            enable_hit_events: raw.enableHitEvents,
            enable_pre_solve_events: raw.enablePreSolveEvents,
            invoke_contact_creation: raw.invokeContactCreation,
            update_body_mass: raw.updateBodyMass,
        }
    }
}

impl ShapeDef {
    #[must_use]
    pub const fn material(mut self, material: SurfaceMaterial) -> Self {
        self.material = material;
        self
    }

    #[must_use]
    pub const fn density(mut self, density: f32) -> Self {
        self.density = density;
        self
    }

    #[must_use]
    pub const fn filter(mut self, filter: Filter) -> Self {
        self.filter = filter;
        self
    }

    #[must_use]
    pub const fn enable_custom_filtering(mut self, flag: bool) -> Self {
        self.enable_custom_filtering = flag;
        self
    }

    #[must_use]
    pub const fn is_sensor(mut self, flag: bool) -> Self {
        self.is_sensor = flag;
        self
    }

    #[must_use]
    pub const fn enable_sensor_events(mut self, flag: bool) -> Self {
        self.enable_sensor_events = flag;
        self
    }

    #[must_use]
    pub const fn enable_contact_events(mut self, flag: bool) -> Self {
        self.enable_contact_events = flag;
        self
    }

    #[must_use]
    pub const fn enable_hit_events(mut self, flag: bool) -> Self {
        self.enable_hit_events = flag;
        self
    }

    #[must_use]
    pub const fn enable_pre_solve_events(mut self, flag: bool) -> Self {
        self.enable_pre_solve_events = flag;
        self
    }

    #[must_use]
    pub const fn invoke_contact_creation(mut self, flag: bool) -> Self {
        self.invoke_contact_creation = flag;
        self
    }

    #[must_use]
    pub const fn update_body_mass(mut self, flag: bool) -> Self {
        self.update_body_mass = flag;
        self
    }

    pub(super) fn to_raw(self) -> ffi::b2ShapeDef {
        let mut raw = unsafe { ffi::b2DefaultShapeDef() };
        raw.material = self.material.into();
        raw.density = self.density;
        raw.filter = self.filter.into();
        raw.enableCustomFiltering = self.enable_custom_filtering;
        raw.isSensor = self.is_sensor;
        raw.enableSensorEvents = self.enable_sensor_events;
        raw.enableContactEvents = self.enable_contact_events;
        raw.enableHitEvents = self.enable_hit_events;
        raw.enablePreSolveEvents = self.enable_pre_solve_events;
        raw.invokeContactCreation = self.invoke_contact_creation;
        raw.updateBodyMass = self.update_body_mass;
        raw
    }
}
