//! Process-global Box2D hooks, length-unit setup, and world-slot lock.

use core::ffi::{CStr, c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use boxdd_sys::ffi;

use crate::error::{Error, Result};

/// Serializes `b2CreateWorld` and `b2DestroyWorld` because upstream Box2D stores worlds in an
/// unlocked process-global `b2_worlds[]` array.
pub(crate) static WORLD_SLOTS_LOCK: Mutex<()> = Mutex::new(());

/// Set to `true` as soon as the first [`crate::World`] is created so length-scale mutation is
/// rejected after worlds exist.
static ANY_WORLD_CREATED: AtomicBool = AtomicBool::new(false);

pub(crate) fn mark_world_created() {
    ANY_WORLD_CREATED.store(true, Ordering::Release);
}

/// Set the process-global length units per meter used to scale Box2D tuning thresholds.
///
/// Must be called **before** creating any [`crate::World`]. Calling this with a non-positive or
/// non-finite value, or after a world has been created, returns [`Error::InvalidArgument`].
pub fn set_length_units_per_meter(units: f32) -> Result<()> {
    if !units.is_finite() || units <= 0.0 {
        return Err(Error::invalid_argument(
            "set_length_units_per_meter",
            "expected a finite positive f32",
        ));
    }
    let _guard = WORLD_SLOTS_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if ANY_WORLD_CREATED.load(Ordering::Acquire) {
        return Err(Error::invalid_argument(
            "set_length_units_per_meter",
            "must be configured before creating the first World",
        ));
    }
    unsafe { ffi::b2SetLengthUnitsPerMeter(units) };
    Ok(())
}

/// Query the current process-global length units per meter.
#[inline]
#[must_use]
pub fn length_units_per_meter() -> f32 {
    unsafe { ffi::b2GetLengthUnitsPerMeter() }
}

type AssertHook = dyn Fn(&str, &str, i32) -> bool + Send + Sync + 'static;
type LogHook = dyn Fn(&str) + Send + Sync + 'static;

static ASSERT_HOOK: RwLock<Option<Arc<AssertHook>>> = RwLock::new(None);
static LOG_HOOK: RwLock<Option<Arc<LogHook>>> = RwLock::new(None);

unsafe extern "C" fn assert_trampoline(
    condition: *const c_char,
    file_name: *const c_char,
    line_number: c_int,
) -> c_int {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let hook = ASSERT_HOOK
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(hook) = hook {
            let cond = if condition.is_null() {
                std::borrow::Cow::Borrowed("")
            } else {
                unsafe { CStr::from_ptr(condition) }.to_string_lossy()
            };
            let file = if file_name.is_null() {
                std::borrow::Cow::Borrowed("")
            } else {
                unsafe { CStr::from_ptr(file_name) }.to_string_lossy()
            };
            c_int::from(hook(&cond, &file, line_number))
        } else {
            1
        }
    }));
    res.unwrap_or(1)
}

unsafe extern "C" fn log_trampoline(message: *const c_char) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let hook = LOG_HOOK
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(hook) = hook {
            let msg = if message.is_null() {
                std::borrow::Cow::Borrowed("")
            } else {
                unsafe { CStr::from_ptr(message) }.to_string_lossy()
            };
            hook(&msg);
        }
    }));
}

/// Install a panic-contained process-global Box2D assertion callback.
///
/// Returning `true` requests a debugger breakpoint; returning `false` continues execution.
pub fn set_assert_callback(cb: impl Fn(&str, &str, i32) -> bool + Send + Sync + 'static) {
    let mut slot = ASSERT_HOOK
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *slot = Some(Arc::new(cb));
    unsafe { ffi::b2SetAssertCallback(Some(assert_trampoline)) };
}

/// Install a panic-contained process-global Box2D log callback.
pub fn set_log_callback(cb: impl Fn(&str) + Send + Sync + 'static) {
    let mut slot = LOG_HOOK
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *slot = Some(Arc::new(cb));
    unsafe { ffi::b2SetLogCallback(Some(log_trampoline)) };
}
