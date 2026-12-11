//! World worker callbacks (custom filter, pre-solve, pre-continuous, friction/restitution mixing).
//!
//! Stub filled in by Wave 1B Worker 1.

use crate::core::callback_guard::WorkerPanicSlot;
use crate::id::WorldToken;

/// Placeholder alias preserved for Wave 1B Worker 1.
pub type WorldCallbacksState = WorldCallbacks;

/// Heap-allocated callback state owned by [`crate::World`].
pub struct WorldCallbacks {
    #[allow(dead_code)]
    pub(crate) token: WorldToken,
    pub(crate) panic_slot: WorkerPanicSlot,
}

impl WorldCallbacks {
    pub(crate) fn new(token: WorldToken) -> Self {
        Self {
            token,
            panic_slot: WorkerPanicSlot::default(),
        }
    }

    pub(crate) fn resume_if_panicked(&self) {
        self.panic_slot.resume_if_panicked();
    }
}
