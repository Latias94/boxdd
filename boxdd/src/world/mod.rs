//! Physics simulation [`World`], configuration ([`WorldDef`]), profiling metrics, and
//! pull-model parallel task execution ([`StepTask`], [`TaskType`]).

mod callbacks;
pub mod extras;

use core::cell::Cell;
use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};

use boxdd_sys::ffi;

use crate::core::callback_guard::{assert_not_in_callback, check_not_in_callback};
use crate::core::global::{WORLD_SLOTS_LOCK, ensure_runtime_initialized};
use crate::core::user_data::{UserDataKind, UserDataStore};
use crate::dynamic_tree::valid_tree_capacity;
use crate::error::{Error, Result};
use crate::id::{BodyId, ChainId, ContactId, JointId, ShapeId, WorldToken};
use crate::math::{Aabb, Vec2, is_non_negative};
use crate::tuning::{ContactTuning, max_soft_step_duration};

use callbacks::WorldCallbacks;

/// Maximum number of workers supported by Box2D's scheduler.
pub const MAX_WORKERS: u32 = ffi::B2_MAX_WORKERS;

const MAX_SUB_STEPS: i32 = 64;
const MAX_RESTITUTION_ITERATIONS: i32 = ffi::B2_MAX_RESTITUTION_ITERATIONS as i32;

/// Non-negative capacity hints used to pre-size Box2D pools. [`World::try_new`] checks that
/// their combined sizes fit the native indices and allocation arithmetic.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WorldCapacity {
    pub static_shape_count: i32,
    pub dynamic_shape_count: i32,
    pub static_body_count: i32,
    pub dynamic_body_count: i32,
    pub contact_count: i32,
    pub arena_byte_count: i32,
}

impl WorldCapacity {
    fn validate(self) -> Result<()> {
        let invalid = |message| Error::invalid_argument("World::try_new", message);
        if [
            self.static_shape_count,
            self.dynamic_shape_count,
            self.static_body_count,
            self.dynamic_body_count,
            self.contact_count,
            self.arena_byte_count,
        ]
        .into_iter()
        .any(|count| count < 0)
        {
            return Err(invalid("capacity hints must be non-negative"));
        }

        // The native arrays also use signed int byte sizes when reserving or growing. Their
        // private body, shape, and contact element types fit within 512 bytes in both ABIs.
        const MAX_POOL_ELEMENT_BYTES: i32 = 512;
        let pool_bytes = |count: i32| count.checked_mul(MAX_POOL_ELEMENT_BYTES);
        let body_bytes = self
            .static_body_count
            .checked_add(self.dynamic_body_count)
            .and_then(pool_bytes);
        let shape_bytes = self
            .static_shape_count
            .checked_add(self.dynamic_shape_count)
            .and_then(pool_bytes);
        if body_bytes.is_none() || shape_bytes.is_none() || pool_bytes(self.contact_count).is_none()
        {
            return Err(invalid(
                "body, shape, or contact pool size exceeds Box2D's limits",
            ));
        }
        if !valid_tree_capacity(self.static_shape_count)
            || !valid_tree_capacity(self.dynamic_shape_count)
        {
            return Err(invalid("shape tree capacity exceeds Box2D's limits"));
        }

        // The pair table doubles the contact count, rounds it up to a power of two, and
        // reports its byte size as a signed int. Each entry holds one uint64_t key.
        let pair_bytes = self
            .contact_count
            .checked_mul(2)
            .and_then(|count| (count.max(32) as u32).checked_next_power_of_two())
            .and_then(|count| count.checked_mul(size_of::<u64>() as u32));
        if !pair_bytes.is_some_and(|bytes| i32::try_from(bytes).is_ok()) {
            return Err(invalid("contact pair table size exceeds Box2D's limits"));
        }

        // Leave room for the arena's 64-byte alignment and 50% growth calculation.
        if self
            .arena_byte_count
            .checked_add(self.arena_byte_count / 2)
            .and_then(|bytes| bytes.checked_add(63))
            .is_none()
        {
            return Err(invalid("arena size exceeds Box2D's limits"));
        }
        Ok(())
    }
}

impl From<ffi::b2Capacity> for WorldCapacity {
    #[inline]
    fn from(c: ffi::b2Capacity) -> Self {
        Self {
            static_shape_count: c.staticShapeCount,
            dynamic_shape_count: c.dynamicShapeCount,
            static_body_count: c.staticBodyCount,
            dynamic_body_count: c.dynamicBodyCount,
            contact_count: c.contactCount,
            arena_byte_count: c.arenaByteCount,
        }
    }
}

impl From<WorldCapacity> for ffi::b2Capacity {
    #[inline]
    fn from(c: WorldCapacity) -> Self {
        Self {
            staticShapeCount: c.static_shape_count.max(0),
            dynamicShapeCount: c.dynamic_shape_count.max(0),
            staticBodyCount: c.static_body_count.max(0),
            dynamicBodyCount: c.dynamic_body_count.max(0),
            contactCount: c.contact_count.max(0),
            arenaByteCount: c.arena_byte_count.max(0),
        }
    }
}

/// Configuration for creating a [`World`].
///
/// Initialized from Box2D's `b2DefaultWorldDef()` via [`Default::default`].
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WorldDef {
    /// Gravity vector in m/s^2 (default `(0.0, -10.0)`).
    pub gravity: Vec2,
    /// Minimum collision speed for restitution to apply (m/s).
    pub restitution_threshold: f32,
    /// Number of restitution solver iterations, clamped to `0..=63` at creation.
    pub restitution_iterations: i32,
    /// Enable full contact propagation in the restitution solver.
    pub enable_restitution_propagation: bool,
    /// Minimum collision speed for contact hit events (m/s).
    pub hit_event_threshold: f32,
    /// Contact stiffness frequency in Hz.
    pub contact_hertz: f32,
    /// Contact damping ratio (non-dimensional).
    pub contact_damping_ratio: f32,
    /// Maximum overlap resolution push speed (m/s).
    pub contact_speed: f32,
    /// Maximum linear body speed (m/s).
    pub max_linear_speed: f32,
    /// Allow bodies to sleep when at rest.
    pub enable_sleeping: bool,
    /// Enable continuous collision detection (CCD).
    pub enable_continuous: bool,
    /// Number of workers (`1..=MAX_WORKERS`). On `wasm32`, clamped to `1`.
    pub worker_count: u32,
    /// Optional initial pool capacity hints.
    pub capacity: WorldCapacity,
}

impl Default for WorldDef {
    fn default() -> Self {
        ensure_runtime_initialized();
        let raw = unsafe { ffi::b2DefaultWorldDef() };
        Self {
            gravity: Vec2::from(raw.gravity),
            restitution_threshold: raw.restitutionThreshold,
            restitution_iterations: raw.restitutionIterations,
            enable_restitution_propagation: raw.enableRestitutionPropagation,
            hit_event_threshold: raw.hitEventThreshold,
            contact_hertz: raw.contactHertz,
            contact_damping_ratio: raw.contactDampingRatio,
            contact_speed: raw.contactSpeed,
            max_linear_speed: raw.maximumLinearSpeed,
            enable_sleeping: raw.enableSleep,
            enable_continuous: raw.enableContinuous,
            worker_count: raw.workerCount.max(1) as u32,
            capacity: WorldCapacity::from(raw.capacity),
        }
    }
}

impl WorldDef {
    #[inline]
    #[must_use]
    pub fn gravity(mut self, gravity: impl Into<Vec2>) -> Self {
        self.gravity = gravity.into();
        self
    }

    #[inline]
    #[must_use]
    pub const fn restitution_threshold(mut self, value: f32) -> Self {
        self.restitution_threshold = value;
        self
    }

    #[inline]
    #[must_use]
    pub const fn restitution_iterations(mut self, iterations: i32) -> Self {
        self.restitution_iterations = iterations;
        self
    }

    #[inline]
    #[must_use]
    pub const fn enable_restitution_propagation(mut self, flag: bool) -> Self {
        self.enable_restitution_propagation = flag;
        self
    }

    #[inline]
    #[must_use]
    pub const fn hit_event_threshold(mut self, value: f32) -> Self {
        self.hit_event_threshold = value;
        self
    }

    #[inline]
    #[must_use]
    pub const fn contact_tuning(self, tuning: ContactTuning) -> Self {
        self.contact_hertz(tuning.hertz)
            .contact_damping_ratio(tuning.damping_ratio)
            .contact_speed(tuning.push_speed)
    }

    #[must_use]
    pub const fn contact_hertz(mut self, hertz: f32) -> Self {
        self.contact_hertz = hertz;
        self
    }

    #[must_use]
    pub const fn contact_damping_ratio(mut self, damping_ratio: f32) -> Self {
        self.contact_damping_ratio = damping_ratio;
        self
    }

    #[must_use]
    pub const fn contact_speed(mut self, push_speed: f32) -> Self {
        self.contact_speed = push_speed;
        self
    }

    #[inline]
    #[must_use]
    pub const fn max_linear_speed(mut self, speed: f32) -> Self {
        self.max_linear_speed = speed;
        self
    }

    #[inline]
    #[must_use]
    pub const fn enable_sleeping(mut self, flag: bool) -> Self {
        self.enable_sleeping = flag;
        self
    }

    #[inline]
    #[must_use]
    pub const fn enable_continuous(mut self, flag: bool) -> Self {
        self.enable_continuous = flag;
        self
    }

    #[inline]
    #[must_use]
    pub const fn worker_count(mut self, count: u32) -> Self {
        self.worker_count = count;
        self
    }

    #[inline]
    #[must_use]
    pub const fn capacity(mut self, capacity: WorldCapacity) -> Self {
        self.capacity = capacity;
        self
    }

    fn to_raw(self) -> ffi::b2WorldDef {
        let mut raw = unsafe { ffi::b2DefaultWorldDef() };
        raw.gravity = self.gravity.into();
        raw.restitutionThreshold = self.restitution_threshold;
        raw.restitutionIterations = self
            .restitution_iterations
            .clamp(0, MAX_RESTITUTION_ITERATIONS);
        raw.enableRestitutionPropagation = self.enable_restitution_propagation;
        raw.hitEventThreshold = self.hit_event_threshold;
        raw.contactHertz = self.contact_hertz;
        raw.contactDampingRatio = self.contact_damping_ratio;
        raw.contactSpeed = self.contact_speed;
        raw.maximumLinearSpeed = self.max_linear_speed;
        raw.enableSleep = self.enable_sleeping;
        raw.enableContinuous = self.enable_continuous;
        raw.workerCount = clamp_worker_count(self.worker_count);
        raw.capacity = self.capacity.into();
        raw
    }
}

#[inline]
fn clamp_worker_count(count: u32) -> i32 {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = count;
        1
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        count.clamp(1, MAX_WORKERS) as i32
    }
}

fn step_sub_steps(time_step: f32, sub_steps: i32) -> Option<i32> {
    if !is_non_negative(time_step) {
        return None;
    }
    // The solver stores its sync indices in 16 bits. Keep the sum of the graph passes
    // across all sub-steps and the capped restitution passes far below that limit.
    let sub_steps = sub_steps.clamp(1, MAX_SUB_STEPS);
    if time_step > 0.0 {
        let count = sub_steps as f32;
        let sub_step = time_step / count;
        // Box2D computes inv_h as count * inv_dt instead of taking the reciprocal of h.
        if sub_step > max_soft_step_duration()
            || !sub_step.recip().is_finite()
            || !(count * time_step.recip()).is_finite()
        {
            return None;
        }
    }
    Some(sub_steps)
}

/// Per-step timing breakdown in milliseconds returned by [`World::profile`].
#[derive(Copy, Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Profile {
    pub step: f32,
    pub pairs: f32,
    pub collide: f32,
    pub solve: f32,
    pub solver_setup: f32,
    pub constraints: f32,
    pub prepare_constraints: f32,
    pub integrate_velocities: f32,
    pub warm_start: f32,
    pub solve_impulses: f32,
    pub integrate_positions: f32,
    pub relax_impulses: f32,
    pub restitution: f32,
    pub store_impulses: f32,
    pub split_islands: f32,
    pub transforms: f32,
    pub sensor_hits: f32,
    pub joint_events: f32,
    pub hit_events: f32,
    pub refit: f32,
    pub bullets: f32,
    pub sleep_islands: f32,
    pub sensors: f32,
}

impl From<ffi::b2Profile> for Profile {
    fn from(p: ffi::b2Profile) -> Self {
        Self {
            step: p.step,
            pairs: p.pairs,
            collide: p.collide,
            solve: p.solve,
            solver_setup: p.solverSetup,
            constraints: p.constraints,
            prepare_constraints: p.prepareConstraints,
            integrate_velocities: p.integrateVelocities,
            warm_start: p.warmStart,
            solve_impulses: p.solveImpulses,
            integrate_positions: p.integratePositions,
            relax_impulses: p.relaxImpulses,
            restitution: p.restitution,
            store_impulses: p.storeImpulses,
            split_islands: p.splitIslands,
            transforms: p.transforms,
            sensor_hits: p.sensorHits,
            joint_events: p.jointEvents,
            hit_events: p.hitEvents,
            refit: p.refit,
            bullets: p.bullets,
            sleep_islands: p.sleepIslands,
            sensors: p.sensors,
        }
    }
}

/// Simulation object and memory counters returned by [`World::counters`].
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Counters {
    pub byte_count: usize,
    pub body_count: i32,
    pub shape_count: i32,
    pub contact_count: i32,
    pub joint_count: i32,
    pub island_count: i32,
    pub stack_used: i32,
    pub static_tree_height: i32,
    pub tree_height: i32,
    pub task_count: i32,
    pub enqueue_count: i32,
    pub color_counts: [i32; 24],
    pub awake_contact_count: i32,
    pub recycled_contact_count: i32,
}

impl From<ffi::b2Counters> for Counters {
    fn from(c: ffi::b2Counters) -> Self {
        Self {
            byte_count: c.byteCount,
            body_count: c.bodyCount,
            shape_count: c.shapeCount,
            contact_count: c.contactCount,
            joint_count: c.jointCount,
            island_count: c.islandCount,
            stack_used: c.stackUsed,
            static_tree_height: c.staticTreeHeight,
            tree_height: c.treeHeight,
            task_count: c.taskCount,
            enqueue_count: c.enqueueCount,
            color_counts: c.colorCounts,
            awake_contact_count: c.awakeContactCount,
            recycled_contact_count: c.recycledContactCount,
        }
    }
}

/// Informational classification for a pull-model step task.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TaskType {
    Pairs,
    Collide,
    TreeRebuild,
    IslandSplit,
    Solver,
    Finalize,
    Continuous,
    Sensors,
}

impl TaskType {
    fn from_raw(raw: ffi::b2TaskType) -> Self {
        match raw {
            ffi::b2TaskType_b2_taskPairs => Self::Pairs,
            ffi::b2TaskType_b2_taskCollide => Self::Collide,
            ffi::b2TaskType_b2_taskTreeRebuild => Self::TreeRebuild,
            ffi::b2TaskType_b2_taskIslandSplit => Self::IslandSplit,
            ffi::b2TaskType_b2_taskSolver => Self::Solver,
            ffi::b2TaskType_b2_taskFinalize => Self::Finalize,
            ffi::b2TaskType_b2_taskContinuous => Self::Continuous,
            _ => Self::Sensors,
        }
    }
}

/// A single unit of work yielded by [`World::step_with`] (Box2D 3.3 pull-model task API).
///
/// `StepTask` is `Send` and single-use: call [`StepTask::run`] from any worker thread inside a
/// scoped executor (`std::thread::scope`, `rayon::scope`, `bevy_tasks::ComputeTaskPool::scope`,
/// etc.). Any tasks not run by the caller's executor are automatically executed synchronously
/// before advancing to the next stage.
pub struct StepTask<'a> {
    raw: ffi::b2Task,
    done: &'a AtomicBool,
}

// SAFETY: Box2D explicitly designs `b2Task` items within a batch to execute concurrently on
// arbitrary worker threads while the owning `World` is borrowed exclusively for the duration `'a`.
unsafe impl Send for StepTask<'_> {}

impl fmt::Debug for StepTask<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StepTask")
            .field("task_type", &self.task_type())
            .finish_non_exhaustive()
    }
}

impl StepTask<'_> {
    /// Informational category of this task.
    #[inline]
    #[must_use]
    pub fn task_type(&self) -> TaskType {
        TaskType::from_raw(self.raw.type_)
    }

    /// Execute this task exactly once.
    #[inline]
    pub fn run(self) {
        if !self.done.swap(true, Ordering::AcqRel)
            && let Some(fcn) = self.raw.fcn
        {
            unsafe { fcn(self.raw.context) };
        }
    }
}

/// Owns a Box2D v3 physics simulation world.
///
/// `World` is [`Send`] and `!Sync`: it may be moved between threads between simulation steps
/// (for example, stored behind a `Mutex`). Shared `&World` borrows allow queries and handle
/// inspection on the owning thread. Mutations take an exclusive `&mut World` borrow.
pub struct World {
    raw: ffi::b2WorldId,
    token: WorldToken,
    user_data: UserDataStore,
    callbacks: Box<WorldCallbacks>,
    pub(crate) debug_draw_active: Cell<bool>,
    pub(crate) joints_without_draw_extras: Vec<JointId>,
}

// SAFETY: Box2D `b2World` has no thread-local state or thread-ID affinity once idle between steps;
// creation/destruction of the global `b2_worlds[]` array is serialized by `WORLD_SLOTS_LOCK`,
// and `UserDataStore` + `WorldCallbacks` are `Send`.
unsafe impl Send for World {}

impl fmt::Debug for World {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("World")
            .field("token", &self.token)
            .finish_non_exhaustive()
    }
}

impl World {
    /// Create a new physics world with the given configuration.
    ///
    /// # Panics
    /// Panics if [`World::try_new`] returns an error.
    #[must_use]
    pub fn new(def: WorldDef) -> Self {
        Self::try_new(def).expect("failed to create Box2D world")
    }

    /// Create a physics world, checking its configuration and capacity before calling Box2D.
    /// Returns an error if the definition is invalid, all native world slots are in use,
    /// or the call occurs inside a step, assertion, or log callback.
    pub fn try_new(def: WorldDef) -> Result<Self> {
        check_not_in_callback()?;
        ensure_runtime_initialized();
        let tuning = ContactTuning {
            hertz: def.contact_hertz,
            damping_ratio: def.contact_damping_ratio,
            push_speed: def.contact_speed,
        };
        if !def.gravity.is_finite()
            || !is_non_negative(def.restitution_threshold)
            || !is_non_negative(def.hit_event_threshold)
            || !tuning.is_valid()
            || !def.max_linear_speed.is_finite()
            || def.max_linear_speed <= 0.0
        {
            return Err(Error::invalid_argument(
                "World::try_new",
                "invalid WorldDef parameters",
            ));
        }
        def.capacity.validate()?;
        let raw_def = def.to_raw();
        let token = WorldToken::next();
        let raw = {
            let _guard = WORLD_SLOTS_LOCK.lock();
            unsafe { ffi::b2CreateWorld(&raw_def) }
        };
        if raw.index1 == 0 {
            return Err(Error::WorldLimitReached);
        }
        Ok(Self {
            raw,
            token,
            user_data: UserDataStore::default(),
            callbacks: Box::new(WorldCallbacks::new(token)),
            debug_draw_active: Cell::new(false),
            joints_without_draw_extras: Vec::new(),
        })
    }

    /// Return the unique process-local token identifying this world.
    #[inline]
    #[must_use]
    pub const fn token(&self) -> WorldToken {
        self.token
    }

    /// Advance the simulation by `time_step` seconds using `sub_step_count` sub-steps (usually `4`).
    ///
    /// Uses Box2D's built-in thread pool when `worker_count > 1`. The sub-step count is clamped
    /// to `1..=64`. Durations that would overflow the native spring coefficients or the inverse
    /// sub-step duration are ignored.
    pub fn step(&mut self, time_step: f32, sub_step_count: i32) {
        assert_not_in_callback("World::step");
        let Some(sub_steps) = step_sub_steps(time_step, sub_step_count) else {
            return;
        };
        self.callbacks.register_for_step(self.raw);
        unsafe { ffi::b2World_Step(self.raw, time_step, sub_steps) };
        self.callbacks.resume_if_panicked();
    }

    /// Advance the simulation using Box2D 3.3's pull-model task API (`b2World_BeginStep` /
    /// `b2World_ContinueStep`), letting the caller execute each stage's tasks on any custom Rust
    /// executor (`rayon::scope`, `std::thread::scope`, `bevy_tasks::ComputeTaskPool`, etc.) without
    /// C task-system callbacks.
    ///
    /// Every [`StepTask`] passed to `run_batch` may be executed concurrently on worker threads.
    /// Tasks left unexecuted when `run_batch` returns are automatically drained synchronously
    /// before Box2D advances to the next stage. Uses the same duration checks and sub-step
    /// limits as [`World::step`].
    pub fn step_with<F>(&mut self, time_step: f32, sub_step_count: i32, mut run_batch: F)
    where
        F: FnMut(Vec<StepTask<'_>>),
    {
        assert_not_in_callback("World::step_with");
        let Some(sub_steps) = step_sub_steps(time_step, sub_step_count) else {
            return;
        };

        // Guard ensures that even if `run_batch` panics mid-step, Box2D finishes stepping and
        // unlocks the world before unwinding propagates.
        struct StepDrainGuard {
            world: ffi::b2WorldId,
            active: bool,
        }

        impl Drop for StepDrainGuard {
            fn drop(&mut self) {
                if !self.active {
                    return;
                }
                loop {
                    let batch = unsafe { ffi::b2World_ContinueStep(self.world) };
                    if batch.count <= 0 || batch.tasks.is_null() {
                        break;
                    }
                    let slice =
                        unsafe { core::slice::from_raw_parts(batch.tasks, batch.count as usize) };
                    for task in slice {
                        if let Some(fcn) = task.fcn {
                            unsafe { fcn(task.context) };
                        }
                    }
                }
            }
        }

        self.callbacks.register_for_step(self.raw);
        let mut batch = unsafe { ffi::b2World_BeginStep(self.raw, time_step, sub_steps) };
        let mut guard = StepDrainGuard {
            world: self.raw,
            active: batch.count > 0,
        };

        let mut done_flags = Vec::new();
        while batch.count > 0 && !batch.tasks.is_null() {
            let raw_tasks =
                unsafe { core::slice::from_raw_parts(batch.tasks, batch.count as usize) };
            done_flags.clear();
            done_flags.resize_with(raw_tasks.len(), || AtomicBool::new(false));

            // Run the user's batch executor; catch panic only to drain any remaining unexecuted
            // tasks in THIS batch before `StepDrainGuard` drains subsequent stages.
            let batch_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let tasks: Vec<StepTask<'_>> = raw_tasks
                    .iter()
                    .zip(done_flags.iter())
                    .map(|(&raw, done)| StepTask { raw, done })
                    .collect();
                run_batch(tasks);
            }));

            // Synchronously complete any tasks the executor skipped (or didn't reach before panic).
            for (raw, done) in raw_tasks.iter().zip(done_flags.iter()) {
                if !done.swap(true, Ordering::AcqRel)
                    && let Some(fcn) = raw.fcn
                {
                    unsafe { fcn(raw.context) };
                }
            }

            if let Err(payload) = batch_result {
                drop(guard);
                self.callbacks.discard_panic();
                std::panic::resume_unwind(payload);
            }

            batch = unsafe { ffi::b2World_ContinueStep(self.raw) };
        }

        guard.active = false;
        self.callbacks.resume_if_panicked();
    }

    /// Compute Box2D's deterministic simulation state hash (reproduces across worker counts and
    /// ignores struct padding / free slots).
    #[inline]
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        assert_not_in_callback("World::state_hash");
        unsafe { ffi::b2World_GetStateHash(self.raw) }
    }

    #[inline]
    #[must_use]
    pub fn gravity(&self) -> Vec2 {
        assert_not_in_callback("World::gravity");
        Vec2::from(unsafe { ffi::b2World_GetGravity(self.raw) })
    }

    #[inline]
    pub fn set_gravity(&mut self, gravity: impl Into<Vec2>) {
        assert_not_in_callback("World::set_gravity");
        let g = gravity.into();
        if g.is_finite() {
            unsafe { ffi::b2World_SetGravity(self.raw, g.into()) };
        }
    }

    #[inline]
    #[must_use]
    pub fn is_sleeping_enabled(&self) -> bool {
        assert_not_in_callback("World::is_sleeping_enabled");
        unsafe { ffi::b2World_IsSleepingEnabled(self.raw) }
    }

    #[inline]
    pub fn enable_sleeping(&mut self, flag: bool) {
        assert_not_in_callback("World::enable_sleeping");
        unsafe { ffi::b2World_EnableSleeping(self.raw, flag) };
    }

    #[inline]
    #[must_use]
    pub fn is_continuous_enabled(&self) -> bool {
        assert_not_in_callback("World::is_continuous_enabled");
        unsafe { ffi::b2World_IsContinuousEnabled(self.raw) }
    }

    #[inline]
    pub fn enable_continuous(&mut self, flag: bool) {
        assert_not_in_callback("World::enable_continuous");
        unsafe { ffi::b2World_EnableContinuous(self.raw, flag) };
    }

    #[inline]
    #[must_use]
    pub fn is_warm_starting_enabled(&self) -> bool {
        assert_not_in_callback("World::is_warm_starting_enabled");
        unsafe { ffi::b2World_IsWarmStartingEnabled(self.raw) }
    }

    #[inline]
    pub fn enable_warm_starting(&mut self, flag: bool) {
        assert_not_in_callback("World::enable_warm_starting");
        unsafe { ffi::b2World_EnableWarmStarting(self.raw, flag) };
    }

    #[inline]
    #[must_use]
    pub fn restitution_threshold(&self) -> f32 {
        assert_not_in_callback("World::restitution_threshold");
        unsafe { ffi::b2World_GetRestitutionThreshold(self.raw) }
    }

    #[inline]
    pub fn set_restitution_threshold(&mut self, value: f32) {
        assert_not_in_callback("World::set_restitution_threshold");
        if is_non_negative(value) {
            unsafe { ffi::b2World_SetRestitutionThreshold(self.raw, value) };
        }
    }

    #[inline]
    #[must_use]
    pub fn restitution_iterations(&self) -> i32 {
        assert_not_in_callback("World::restitution_iterations");
        unsafe { ffi::b2World_GetRestitutionIterations(self.raw) }
    }

    #[inline]
    pub fn set_restitution_iterations(&mut self, iterations: i32) {
        assert_not_in_callback("World::set_restitution_iterations");
        let iterations = iterations.clamp(0, MAX_RESTITUTION_ITERATIONS);
        unsafe { ffi::b2World_SetRestitutionIterations(self.raw, iterations) };
    }

    #[inline]
    #[must_use]
    pub fn is_restitution_propagation_enabled(&self) -> bool {
        assert_not_in_callback("World::is_restitution_propagation_enabled");
        unsafe { ffi::b2World_IsRestitutionPropagationEnabled(self.raw) }
    }

    #[inline]
    pub fn enable_restitution_propagation(&mut self, flag: bool) {
        assert_not_in_callback("World::enable_restitution_propagation");
        unsafe { ffi::b2World_EnableRestitutionPropagation(self.raw, flag) };
    }

    #[inline]
    #[must_use]
    pub fn hit_event_threshold(&self) -> f32 {
        assert_not_in_callback("World::hit_event_threshold");
        unsafe { ffi::b2World_GetHitEventThreshold(self.raw) }
    }

    #[inline]
    pub fn set_hit_event_threshold(&mut self, value: f32) {
        assert_not_in_callback("World::set_hit_event_threshold");
        if is_non_negative(value) {
            unsafe { ffi::b2World_SetHitEventThreshold(self.raw, value) };
        }
    }

    #[inline]
    #[must_use]
    pub fn contact_tuning(&self) -> ContactTuning {
        assert_not_in_callback("World::contact_tuning");
        let mut tuning = ContactTuning {
            hertz: 0.0,
            damping_ratio: 0.0,
            push_speed: 0.0,
        };
        unsafe {
            ffi::b2World_GetContactTuning(
                self.raw,
                &mut tuning.hertz,
                &mut tuning.damping_ratio,
                &mut tuning.push_speed,
            );
        }
        tuning
    }

    /// Update contact tuning. Values outside the supported ranges are ignored.
    #[inline]
    pub fn set_contact_tuning(&mut self, tuning: ContactTuning) {
        assert_not_in_callback("World::set_contact_tuning");
        if tuning.is_valid() {
            unsafe {
                ffi::b2World_SetContactTuning(
                    self.raw,
                    tuning.hertz,
                    tuning.damping_ratio,
                    tuning.push_speed,
                )
            };
        }
    }

    #[inline]
    #[must_use]
    pub fn contact_recycle_distance(&self) -> f32 {
        assert_not_in_callback("World::contact_recycle_distance");
        unsafe { ffi::b2World_GetContactRecycleDistance(self.raw) }
    }

    #[inline]
    pub fn set_contact_recycle_distance(&mut self, distance: f32) {
        assert_not_in_callback("World::set_contact_recycle_distance");
        if distance.is_finite() && distance >= 0.0 {
            unsafe { ffi::b2World_SetContactRecycleDistance(self.raw, distance) };
        }
    }

    #[inline]
    #[must_use]
    pub fn max_linear_speed(&self) -> f32 {
        assert_not_in_callback("World::max_linear_speed");
        unsafe { ffi::b2World_GetMaxLinearSpeed(self.raw) }
    }

    #[inline]
    pub fn set_max_linear_speed(&mut self, speed: f32) {
        assert_not_in_callback("World::set_max_linear_speed");
        if speed.is_finite() && speed > 0.0 {
            unsafe { ffi::b2World_SetMaxLinearSpeed(self.raw, speed) };
        }
    }

    #[inline]
    #[must_use]
    pub fn worker_count(&self) -> u32 {
        assert_not_in_callback("World::worker_count");
        unsafe { ffi::b2World_GetWorkerCount(self.raw) }.max(1) as u32
    }

    #[inline]
    pub fn set_worker_count(&mut self, count: u32) {
        assert_not_in_callback("World::set_worker_count");
        unsafe { ffi::b2World_SetWorkerCount(self.raw, clamp_worker_count(count)) };
    }

    #[inline]
    pub fn enable_sse2_fallback(&mut self, flag: bool) {
        assert_not_in_callback("World::enable_sse2_fallback");
        unsafe { ffi::b2World_EnableSSE2Fallback(self.raw, flag) };
    }

    #[inline]
    #[must_use]
    pub fn awake_body_count(&self) -> i32 {
        assert_not_in_callback("World::awake_body_count");
        unsafe { ffi::b2World_GetAwakeBodyCount(self.raw) }
    }

    #[inline]
    #[must_use]
    pub fn bounds(&self) -> Aabb {
        assert_not_in_callback("World::bounds");
        Aabb::from(unsafe { ffi::b2World_GetBounds(self.raw) })
    }

    #[inline]
    #[must_use]
    pub fn profile(&self) -> Profile {
        assert_not_in_callback("World::profile");
        Profile::from(unsafe { ffi::b2World_GetProfile(self.raw) })
    }

    #[inline]
    #[must_use]
    pub fn counters(&self) -> Counters {
        assert_not_in_callback("World::counters");
        Counters::from(unsafe { ffi::b2World_GetCounters(self.raw) })
    }

    #[inline]
    #[must_use]
    pub fn max_capacity(&self) -> WorldCapacity {
        assert_not_in_callback("World::max_capacity");
        WorldCapacity::from(unsafe { ffi::b2World_GetMaxCapacity(self.raw) })
    }

    #[inline]
    pub fn rebuild_static_tree(&mut self) {
        assert_not_in_callback("World::rebuild_static_tree");
        unsafe { ffi::b2World_RebuildStaticTree(self.raw) };
    }

    #[inline]
    pub fn dump_memory_stats(&self) {
        assert_not_in_callback("World::dump_memory_stats");
        unsafe { ffi::b2World_DumpMemoryStats(self.raw) };
    }

    /// Attach Rust-owned typed user data to this world.
    #[inline]
    pub fn set_user_data<T: Send + 'static>(&mut self, value: T) {
        self.user_data.set(UserDataKind::World, 0, 0, value);
    }

    /// Borrow Rust-owned typed user data attached to this world.
    #[inline]
    #[must_use]
    pub fn user_data<T: 'static>(&self) -> Option<&T> {
        self.user_data.get(UserDataKind::World, 0, 0)
    }

    /// Mutably borrow Rust-owned typed user data attached to this world.
    #[inline]
    #[must_use]
    pub fn user_data_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.user_data.get_mut(UserDataKind::World, 0, 0)
    }

    /// Remove and return typed user data attached to this world.
    #[inline]
    #[must_use]
    pub fn take_user_data<T: 'static>(&mut self) -> Option<T> {
        self.user_data.take(UserDataKind::World, 0, 0)
    }

    /// Clear any typed user data attached to this world.
    #[inline]
    pub fn clear_user_data(&mut self) {
        self.user_data.remove(UserDataKind::World, 0, 0);
    }

    // -----------------------------------------------------------------------
    // Crate-internal FFI and ID validation helpers
    // -----------------------------------------------------------------------

    #[inline]
    pub(crate) const fn raw(&self) -> ffi::b2WorldId {
        self.raw
    }

    #[inline]
    pub(crate) fn user_data_store(&self) -> &UserDataStore {
        &self.user_data
    }

    #[inline]
    pub(crate) fn user_data_store_mut(&mut self) -> &mut UserDataStore {
        &mut self.user_data
    }

    #[inline]
    pub(crate) const fn wrap_body(&self, raw: ffi::b2BodyId) -> BodyId {
        BodyId::from_raw(raw, self.token)
    }

    #[inline]
    pub(crate) const fn wrap_shape(&self, raw: ffi::b2ShapeId) -> ShapeId {
        ShapeId::from_raw(raw, self.token)
    }

    #[inline]
    pub(crate) const fn wrap_joint(&self, raw: ffi::b2JointId) -> JointId {
        JointId::from_raw(raw, self.token)
    }

    #[inline]
    pub(crate) const fn wrap_chain(&self, raw: ffi::b2ChainId) -> ChainId {
        ChainId::from_raw(raw, self.token)
    }

    #[inline]
    pub(crate) const fn wrap_contact(&self, raw: ffi::b2ContactId) -> ContactId {
        ContactId::from_raw(raw, self.token)
    }

    #[inline]
    pub(crate) fn check_body(&self, id: BodyId) -> Result<ffi::b2BodyId> {
        check_not_in_callback()?;
        if id.world_token() != self.token {
            return Err(Error::WrongWorld);
        }
        let raw = id.into_raw();
        if unsafe { ffi::b2Body_IsValid(raw) } {
            Ok(raw)
        } else {
            Err(Error::InvalidId)
        }
    }

    #[inline]
    pub(crate) fn check_shape(&self, id: ShapeId) -> Result<ffi::b2ShapeId> {
        check_not_in_callback()?;
        if id.world_token() != self.token {
            return Err(Error::WrongWorld);
        }
        let raw = id.into_raw();
        if unsafe { ffi::b2Shape_IsValid(raw) } {
            Ok(raw)
        } else {
            Err(Error::InvalidId)
        }
    }

    #[inline]
    pub(crate) fn check_joint(&self, id: JointId) -> Result<ffi::b2JointId> {
        check_not_in_callback()?;
        if id.world_token() != self.token {
            return Err(Error::WrongWorld);
        }
        let raw = id.into_raw();
        if unsafe { ffi::b2Joint_IsValid(raw) } {
            Ok(raw)
        } else {
            Err(Error::InvalidId)
        }
    }

    #[inline]
    pub(crate) fn check_chain(&self, id: ChainId) -> Result<ffi::b2ChainId> {
        check_not_in_callback()?;
        if id.world_token() != self.token {
            return Err(Error::WrongWorld);
        }
        let raw = id.into_raw();
        if unsafe { ffi::b2Chain_IsValid(raw) } {
            Ok(raw)
        } else {
            Err(Error::InvalidId)
        }
    }

    #[inline]
    pub(crate) fn check_contact(&self, id: ContactId) -> Result<ffi::b2ContactId> {
        check_not_in_callback()?;
        if id.world_token() != self.token {
            return Err(Error::WrongWorld);
        }
        let raw = id.into_raw();
        if unsafe { ffi::b2Contact_IsValid(raw) } {
            Ok(raw)
        } else {
            Err(Error::InvalidId)
        }
    }

    /// Fast liveness check for a [`BodyId`].
    /// Its 16-bit native generation can wrap after repeated reuse of the same slot.
    #[inline]
    #[must_use]
    pub fn is_body_valid(&self, id: BodyId) -> bool {
        self.check_body(id).is_ok()
    }

    /// Fast liveness check for a [`ShapeId`].
    /// Its 16-bit native generation can wrap after repeated reuse of the same slot.
    #[inline]
    #[must_use]
    pub fn is_shape_valid(&self, id: ShapeId) -> bool {
        self.check_shape(id).is_ok()
    }

    /// Fast liveness check for a [`JointId`].
    /// Its 16-bit native generation can wrap after repeated reuse of the same slot.
    #[inline]
    #[must_use]
    pub fn is_joint_valid(&self, id: JointId) -> bool {
        self.check_joint(id).is_ok()
    }

    /// Fast liveness check for a [`ChainId`].
    /// Its 16-bit native generation can wrap after repeated reuse of the same slot.
    #[inline]
    #[must_use]
    pub fn is_chain_valid(&self, id: ChainId) -> bool {
        self.check_chain(id).is_ok()
    }

    /// Fast liveness check for a [`ContactId`].
    /// Its 32-bit native generation can wrap after repeated reuse of the same slot.
    #[inline]
    #[must_use]
    pub fn is_contact_valid(&self, id: ContactId) -> bool {
        self.check_contact(id).is_ok()
    }
}

impl Default for World {
    #[inline]
    fn default() -> Self {
        Self::new(WorldDef::default())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _guard = WORLD_SLOTS_LOCK.lock();
        unsafe { ffi::b2DestroyWorld(self.raw) };
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Arc;

    use super::*;
    use crate::{BodyDef, Circle, Polygon, Position, ShapeDef};

    static_assertions::assert_impl_all!(World: Send);
    static_assertions::assert_not_impl_any!(World: Sync);
    static_assertions::assert_impl_all!(StepTask<'static>: Send);

    #[test]
    fn world_create_step_and_pull_model_work() {
        let mut world = World::new(WorldDef::default().gravity([0.0, -9.81]));
        assert_eq!(world.gravity(), Vec2::new(0.0, -9.81));

        let body = world.create_body(BodyDef::dynamic());
        world
            .create_polygon_shape(body, ShapeDef::default(), Polygon::square(0.5))
            .unwrap();

        world.step(1.0 / 60.0, 4);

        let mut batches = 0usize;
        let mut tasks_run = 0usize;
        world.step_with(1.0 / 60.0, 4, |tasks| {
            batches += 1;
            for task in tasks {
                tasks_run += 1;
                task.run();
            }
        });
        assert!(batches > 0);
        assert!(tasks_run > 0);
        assert_ne!(world.state_hash(), 0);
    }

    #[test]
    fn world_can_be_moved_across_threads() {
        let mut world = World::new(WorldDef::default().gravity([0.0, -10.0]));
        world.set_user_data(String::from("physics"));
        let handle = std::thread::spawn(move || {
            world.step(1.0 / 60.0, 4);
            assert_eq!(
                world.user_data::<String>().map(String::as_str),
                Some("physics")
            );
            world
        });
        let world = handle.join().unwrap();
        assert_eq!(world.gravity(), Vec2::new(0.0, -10.0));
    }

    #[test]
    fn invalid_world_capacities_are_rejected_before_allocation() {
        let capacities = [
            WorldCapacity {
                static_body_count: i32::MAX,
                dynamic_body_count: 1,
                ..Default::default()
            },
            WorldCapacity {
                static_shape_count: i32::MAX,
                dynamic_shape_count: 1,
                ..Default::default()
            },
            WorldCapacity {
                contact_count: i32::MAX,
                ..Default::default()
            },
            WorldCapacity {
                arena_byte_count: i32::MAX,
                ..Default::default()
            },
            WorldCapacity {
                static_body_count: -1,
                ..Default::default()
            },
        ];
        for capacity in capacities {
            assert!(matches!(
                World::try_new(WorldDef::default().capacity(capacity)),
                Err(Error::InvalidArgument { .. })
            ));
        }
    }

    #[test]
    fn invalid_contact_tuning_is_rejected_without_changing_world_state() {
        let mut world = World::default();
        let initial = world.contact_tuning();
        for tuning in [
            ContactTuning {
                hertz: -1.0,
                ..initial
            },
            ContactTuning {
                hertz: f32::MAX,
                ..initial
            },
            ContactTuning {
                damping_ratio: -1.0,
                ..initial
            },
            ContactTuning {
                damping_ratio: f32::MAX,
                ..initial
            },
            ContactTuning {
                push_speed: -1.0,
                ..initial
            },
            ContactTuning {
                push_speed: f32::NAN,
                ..initial
            },
        ] {
            assert!(matches!(
                World::try_new(WorldDef::default().contact_tuning(tuning)),
                Err(Error::InvalidArgument { .. })
            ));
            world.set_contact_tuning(tuning);
            assert_eq!(world.contact_tuning(), initial);
        }
    }

    #[test]
    fn both_step_apis_reject_durations_with_overflowing_reciprocals() {
        let mut world = World::default();
        let body = world.create_body(BodyDef::dynamic());
        world
            .create_circle_shape(body, ShapeDef::default(), Circle::unit(0.5))
            .unwrap();
        let state = world.state_hash();
        let time_step = f32::MIN_POSITIVE;
        world.step(time_step, 64);
        world.step_with(time_step, 64, |_| panic!("invalid step should be skipped"));
        assert_eq!(world.state_hash(), state);

        let tuning = ContactTuning {
            hertz: 0.0,
            damping_ratio: 1.0,
            push_speed: 2.0,
        };
        world.set_contact_tuning(tuning);
        assert_eq!(world.contact_tuning(), tuning);
        world.set_restitution_iterations(i32::MAX);
        world.step(1.0 / 60.0, i32::MAX);
        assert!(world.body(body).unwrap().position().y < 0.0);
    }

    #[test]
    fn executor_panic_drains_callbacks_before_resuming() {
        struct CallbackPanic;

        impl Drop for CallbackPanic {
            fn drop(&mut self) {
                panic!("panic while dropping callback payload");
            }
        }

        let mut world = World::new(WorldDef::default().gravity(Vec2::ZERO));
        let floor = world.create_body(BodyDef::static_body());
        world
            .create_polygon_shape(floor, ShapeDef::default(), Polygon::box_(4.0, 0.25))
            .unwrap();
        let body = world.create_body(BodyDef::dynamic().position(Position::new(0.0, 0.65)));
        let ball = world
            .create_circle_shape(
                body,
                ShapeDef::default().enable_pre_solve_events(true),
                Circle::unit(0.5),
            )
            .unwrap();

        let called = Arc::new(AtomicBool::new(false));
        let observed = Arc::clone(&called);
        world.set_pre_solve_callback(move |_, _, _| {
            observed.store(true, Ordering::Relaxed);
            std::panic::panic_any(CallbackPanic);
        });

        let result = catch_unwind(AssertUnwindSafe(|| {
            world.step_with(1.0 / 60.0, 4, |_| panic!("executor panic"));
        }));
        assert_eq!(
            result.unwrap_err().downcast_ref::<&str>(),
            Some(&"executor panic")
        );
        assert!(called.load(Ordering::Relaxed));
        assert_eq!(world.shape(ball).unwrap().contact_data().len(), 1);

        world.clear_pre_solve_callback();
        world.step_with(1.0 / 60.0, 4, |_| {});
    }
}
