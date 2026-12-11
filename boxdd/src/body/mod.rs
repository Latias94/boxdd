//! Rigid body definitions and borrowed handles.

mod def;
mod runtime;

pub use def::{BodyDef, BodyType};
pub use runtime::{BodyMut, BodyRef};
