//! Minimal FFI callback re-entrancy guard and panic containment helpers.
//!
//! Every `extern "C"` callback catches Rust panics before returning to Box2D C code, records the
//! first panic payload, and re-raises it once control returns to the Rust caller.

use core::any::Any;
use core::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Mutex;

use crate::error::{Error, Result};

thread_local! {
    static CALLBACK_DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// RAII guard tracking active Box2D callback depth on the current thread.
pub(crate) struct CallbackGuard;

impl CallbackGuard {
    #[inline]
    pub(crate) fn enter() -> Self {
        CALLBACK_DEPTH.with(|depth| depth.set(depth.get().saturating_add(1)));
        Self
    }
}

impl Drop for CallbackGuard {
    #[inline]
    fn drop(&mut self) {
        CALLBACK_DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    }
}

/// Returns `true` if the current thread is executing inside a Box2D C→Rust callback.
#[inline]
pub(crate) fn is_in_callback() -> bool {
    CALLBACK_DEPTH.with(|depth| depth.get() > 0)
}

/// Return [`Error::InCallback`] if invoked recursively from a Box2D callback.
#[inline]
pub(crate) fn check_not_in_callback() -> Result<()> {
    if is_in_callback() {
        Err(Error::InCallback)
    } else {
        Ok(())
    }
}

/// Assert the current thread is not inside a Box2D callback (for infallible world operations).
#[inline]
pub(crate) fn assert_not_in_callback(operation: &str) {
    assert!(
        !is_in_callback(),
        "boxdd::{operation} cannot be called recursively from inside a Box2D callback"
    );
}

/// Owner-thread panic slot for synchronous query / debug-draw / dynamic-tree callbacks.
#[derive(Default)]
pub(crate) struct SyncPanicSlot {
    payload: Option<Box<dyn Any + Send>>,
}

impl SyncPanicSlot {
    #[inline]
    pub(crate) fn catch<R>(&mut self, fallback: R, f: impl FnOnce() -> R) -> R {
        if self.payload.is_some() {
            return fallback;
        }
        let _guard = CallbackGuard::enter();
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(value) => value,
            Err(err) => {
                self.payload = Some(err);
                fallback
            }
        }
    }

    #[inline]
    pub(crate) fn resume_if_panicked(&mut self) {
        if let Some(payload) = self.payload.take() {
            resume_unwind(payload);
        }
    }
}

/// Thread-safe panic slot shared with worker-thread callbacks during `World::step`.
#[derive(Default)]
pub(crate) struct WorkerPanicSlot {
    payload: Mutex<Option<Box<dyn Any + Send>>>,
}

impl WorkerPanicSlot {
    #[inline]
    pub(crate) fn catch<R>(&self, fallback: R, f: impl FnOnce() -> R) -> R {
        let _guard = CallbackGuard::enter();
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(value) => value,
            Err(err) => {
                let mut slot = self
                    .payload
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if slot.is_none() {
                    *slot = Some(err);
                }
                fallback
            }
        }
    }

    #[inline]
    pub(crate) fn resume_if_panicked(&self) {
        if let Some(payload) = self.take() {
            resume_unwind(payload);
        }
    }

    pub(crate) fn take(&self) -> Option<Box<dyn Any + Send>> {
        self.payload
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
}
