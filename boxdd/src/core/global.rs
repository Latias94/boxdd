//! Process-global Box2D hooks, length-unit setup, and world-slot lock.

use core::ffi::{CStr, c_char, c_int};
use core::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, Once, PoisonError, RwLock};
use std::thread::{self, ThreadId};

use boxdd_sys::ffi;

use crate::core::callback_guard::CallbackGuard;
use crate::error::{Error, Result};

/// Serializes `b2CreateWorld` and `b2DestroyWorld` because upstream Box2D stores worlds in an
/// unlocked process-global `b2_worlds[]` array.
pub(crate) static WORLD_SLOTS_LOCK: WorldSlotsLock = WorldSlotsLock {
    owner: Mutex::new((None, 0)),
    available: Condvar::new(),
};

pub(crate) struct WorldSlotsLock {
    owner: Mutex<(Option<ThreadId>, usize)>,
    available: Condvar,
}

impl WorldSlotsLock {
    pub(crate) fn lock(&self) -> WorldSlotsGuard<'_> {
        let thread = thread::current().id();
        let mut owner = self
            .available
            .wait_while(
                self.owner.lock().unwrap_or_else(PoisonError::into_inner),
                |(owner, _)| owner.is_some_and(|owner| owner != thread),
            )
            .unwrap_or_else(PoisonError::into_inner);
        owner.0 = Some(thread);
        owner.1 += 1;
        WorldSlotsGuard {
            lock: self,
            _thread_bound: PhantomData,
        }
    }
}

pub(crate) struct WorldSlotsGuard<'a> {
    lock: &'a WorldSlotsLock,
    _thread_bound: PhantomData<*mut ()>,
}

impl Drop for WorldSlotsGuard<'_> {
    fn drop(&mut self) {
        let mut owner = self
            .lock
            .owner
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        owner.1 -= 1;
        if owner.1 == 0 {
            owner.0 = None;
            self.lock.available.notify_one();
        }
    }
}

static RUNTIME_INIT: Once = Once::new();
static LENGTH_UNITS_FROZEN: Mutex<bool> = Mutex::new(false);

// Box2D defines B2_HUGE in constants.h as a precision-dependent length in world units.
const HUGE_METERS: f32 = if boxdd_sys::IS_DOUBLE_PRECISION {
    100_000_000.0
} else {
    100_000.0
};

#[inline]
pub(crate) fn ensure_runtime_initialized() {
    RUNTIME_INIT.call_once(|| {
        assert_eq!(
            unsafe { ffi::b2IsDoublePrecision() },
            boxdd_sys::IS_DOUBLE_PRECISION,
            "linked Box2D library precision disagrees with boxdd-sys feature"
        );
        // The macOS and Windows timers lazily write their conversion factor on first use.
        unsafe {
            let _ = ffi::b2GetMilliseconds(0);
        }
        ensure_native_hooks_initialized();
        *LENGTH_UNITS_FROZEN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = true;
    });
}

/// Set the process-global length units per meter used to scale Box2D tuning thresholds.
///
/// Set this before using Box2D defaults, geometry, worlds, or timers that initialize the runtime.
/// Returns [`Error::InvalidArgument`] after initialization or if derived thresholds would be
/// zero or non-finite.
pub fn set_length_units_per_meter(units: f32) -> Result<()> {
    let slop = 0.005 * units;
    // Hull welding uses squared slop. Wind drag converts air density from cubic metres.
    let volume_units = units * units * units;
    if !units.is_finite()
        || units <= 0.0
        || 0.25 * slop * slop <= 0.0
        || !(slop * slop).is_finite()
        || !(HUGE_METERS * units).is_finite()
        || !volume_units.is_finite()
        || !(1.225 / volume_units).is_finite()
    {
        return Err(Error::invalid_argument(
            "set_length_units_per_meter",
            "expected finite positive units and derived thresholds",
        ));
    }
    let frozen = LENGTH_UNITS_FROZEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *frozen {
        return Err(Error::invalid_argument(
            "set_length_units_per_meter",
            "must be configured before initializing Box2D",
        ));
    }
    unsafe { ffi::b2SetLengthUnitsPerMeter(units) };
    Ok(())
}

/// Query the current process-global length units per meter.
#[inline]
#[must_use]
pub fn length_units_per_meter() -> f32 {
    ensure_runtime_initialized();
    unsafe { ffi::b2GetLengthUnitsPerMeter() }
}

pub(crate) fn linear_slop() -> f32 {
    0.005 * length_units_per_meter()
}

pub(crate) fn huge_length() -> f32 {
    HUGE_METERS * length_units_per_meter()
}

type AssertHook = dyn Fn(&str, &str, i32) -> bool + Send + Sync + 'static;
type LogHook = dyn Fn(&str) + Send + Sync + 'static;

static NATIVE_HOOKS_INIT: Once = Once::new();
static ASSERT_HOOK: RwLock<Option<Arc<AssertHook>>> = RwLock::new(None);
static LOG_HOOK: RwLock<Option<Arc<LogHook>>> = RwLock::new(None);

/// Install the fixed native callbacks before entering APIs that may assert or log.
pub(crate) fn ensure_native_hooks_initialized() {
    NATIVE_HOOKS_INIT.call_once(|| unsafe {
        ffi::b2SetAssertCallback(Some(assert_trampoline));
        ffi::b2SetLogCallback(Some(log_trampoline));
    });
}

fn catch_hook<R: Copy>(fallback: R, call: impl FnOnce() -> R) -> R {
    match catch_unwind(AssertUnwindSafe(call)) {
        Ok(value) => value,
        Err(payload) => {
            // A user-defined panic payload can panic in Drop.
            std::mem::forget(payload);
            fallback
        }
    }
}

unsafe extern "C" fn assert_trampoline(
    condition: *const c_char,
    file_name: *const c_char,
    line_number: c_int,
) -> c_int {
    catch_hook(1, || {
        let _guard = CallbackGuard::enter();
        let hook = ASSERT_HOOK
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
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
        if let Some(hook) = hook {
            // Finish catching the invocation before releasing the hook and its captures.
            catch_hook(1, || c_int::from(hook(&cond, &file, line_number)))
        } else {
            eprintln!("BOX2D ASSERTION: {cond}, {file}, line {line_number}");
            1
        }
    })
}

unsafe extern "C" fn log_trampoline(message: *const c_char) {
    catch_hook((), || {
        let _guard = CallbackGuard::enter();
        let hook = LOG_HOOK
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let msg = if message.is_null() {
            std::borrow::Cow::Borrowed("")
        } else {
            unsafe { CStr::from_ptr(message) }.to_string_lossy()
        };
        if let Some(hook) = hook {
            catch_hook((), || hook(&msg));
        } else {
            println!("Box2D: {msg}");
        }
    });
}

/// Install a panic-contained process-global Box2D assertion callback.
///
/// Returning `true` requests a debugger breakpoint; returning `false` continues execution.
pub fn set_assert_callback(cb: impl Fn(&str, &str, i32) -> bool + Send + Sync + 'static) {
    ensure_native_hooks_initialized();
    let cb: Arc<AssertHook> = Arc::new(cb);
    let old = ASSERT_HOOK
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .replace(cb);
    drop(old);
}

/// Restore Box2D's default assertion reporting and breakpoint behavior.
pub fn clear_assert_callback() {
    let old = ASSERT_HOOK
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    drop(old);
}

/// Install a panic-contained process-global Box2D log callback.
pub fn set_log_callback(cb: impl Fn(&str) + Send + Sync + 'static) {
    ensure_native_hooks_initialized();
    let cb: Arc<LogHook> = Arc::new(cb);
    let old = LOG_HOOK
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .replace(cb);
    drop(old);
}

/// Restore Box2D's default log reporting.
pub fn clear_log_callback() {
    let old = LOG_HOOK
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    drop(old);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BodyDef, World};
    use std::sync::atomic::{AtomicBool, Ordering};

    static LOG_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn body_defaults_freeze_length_units() {
        let body = BodyDef::default();
        assert!(body.sleep_threshold > 0.0);
        assert!(matches!(
            set_length_units_per_meter(2.0),
            Err(Error::InvalidArgument { .. })
        ));
    }

    #[test]
    fn replacing_a_log_hook_allows_its_captures_to_reenter() {
        let _test = LOG_TEST_LOCK.lock().unwrap();
        struct ReplaceOnDrop(Arc<AtomicBool>);

        impl Drop for ReplaceOnDrop {
            fn drop(&mut self) {
                let invoked = Arc::clone(&self.0);
                set_log_callback(move |_| {
                    let _ = BodyDef::default();
                    invoked.store(true, Ordering::Relaxed);
                });
            }
        }

        let invoked = Arc::new(AtomicBool::new(false));
        let capture = ReplaceOnDrop(Arc::clone(&invoked));
        set_log_callback(move |_| {
            let _ = &capture;
        });
        set_log_callback(|_| {});
        ensure_runtime_initialized();
        {
            // Match log dispatch from inside b2CreateWorld while the slot lock is held.
            let _slots = WORLD_SLOTS_LOCK.lock();
            unsafe { log_trampoline(c"test log".as_ptr()) };
        }
        assert!(invoked.load(Ordering::Relaxed));

        clear_log_callback();
    }

    #[test]
    fn log_hook_can_drop_another_world_while_world_slots_are_locked() {
        let _test = LOG_TEST_LOCK.lock().unwrap();
        let previous = Arc::new(Mutex::new(Some(World::default())));
        let captured = Arc::clone(&previous);
        set_log_callback(move |message| {
            if message == "reentrant world drop" {
                drop(captured.lock().unwrap().take());
                assert!(matches!(
                    World::try_new(crate::WorldDef::default()),
                    Err(Error::InCallback)
                ));
            }
        });
        {
            let _slots = WORLD_SLOTS_LOCK.lock();
            unsafe { log_trampoline(c"reentrant world drop".as_ptr()) };
        }
        clear_log_callback();
        assert!(previous.lock().unwrap().is_none());
    }
}
