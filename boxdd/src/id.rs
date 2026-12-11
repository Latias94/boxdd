//! Lightweight, copyable, world-branded Box2D v3 object identifiers.
//!
//! Each handle wraps Box2D's native generational ID together with a monotonic [`WorldToken`]
//! so stale handles from destroyed worlds cannot accidentally match a reused native world slot.
//! Liveness and generation checks delegate directly to Box2D's O(1) `b2*_IsValid` functions.

use core::fmt;
use core::num::NonZeroU64;
use core::sync::atomic::{AtomicU64, Ordering};

use boxdd_sys::ffi;

static NEXT_WORLD_TOKEN: AtomicU64 = AtomicU64::new(1);

/// Unique process-local identity token for a [`crate::World`].
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorldToken(NonZeroU64);

impl WorldToken {
    pub(crate) fn next() -> Self {
        let id = NEXT_WORLD_TOKEN.fetch_add(1, Ordering::Relaxed);
        assert!(id != 0 && id != u64::MAX, "world token counter overflow");
        Self(NonZeroU64::new(id).expect("non-zero world token"))
    }

    #[inline]
    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

impl fmt::Debug for WorldToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("WorldToken").field(&self.0.get()).finish()
    }
}

macro_rules! define_object_id {
    ($name:ident, $raw:path, $doc:expr) => {
        #[doc = $doc]
        /// The native 16-bit generation can wrap after repeated reuse of the same slot.
        #[derive(Copy, Clone, PartialEq, Eq, Hash)]
        pub struct $name {
            index1: i32,
            world0: u16,
            generation: u16,
            world: WorldToken,
        }

        impl $name {
            #[inline]
            pub(crate) const fn from_raw(raw: $raw, world: WorldToken) -> Self {
                Self {
                    index1: raw.index1,
                    world0: raw.world0,
                    generation: raw.generation,
                    world,
                }
            }

            #[inline]
            pub(crate) const fn into_raw(self) -> $raw {
                $raw {
                    index1: self.index1,
                    world0: self.world0,
                    generation: self.generation,
                }
            }

            /// Return the unique token of the [`crate::World`] that owns this identifier.
            #[inline]
            pub const fn world_token(self) -> WorldToken {
                self.world
            }

            /// Return the 1-based native slot index (diagnostic / hashing helper).
            #[inline]
            pub const fn index1(self) -> i32 {
                self.index1
            }

            /// Return the native 16-bit slot generation counter (diagnostic helper).
            #[inline]
            pub const fn generation(self) -> u16 {
                self.generation
            }

            /// Pack the native Box2D 64-bit representation (`index1 | world0 | generation`).
            #[inline]
            pub const fn to_raw_bits(self) -> u64 {
                ((self.index1 as u32 as u64) << 32)
                    | ((self.world0 as u64) << 16)
                    | (self.generation as u64)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("index1", &self.index1)
                    .field("generation", &self.generation)
                    .field("world", &self.world.get())
                    .finish()
            }
        }
    };
}

define_object_id!(
    BodyId,
    ffi::b2BodyId,
    "Handle identifying a rigid body inside a [`crate::World`]."
);
define_object_id!(
    ShapeId,
    ffi::b2ShapeId,
    "Handle identifying a collision shape attached to a body."
);
define_object_id!(
    JointId,
    ffi::b2JointId,
    "Handle identifying a constraint joint between two bodies."
);
define_object_id!(
    ChainId,
    ffi::b2ChainId,
    "Handle identifying a chain of connected smooth segments on a body."
);

/// Handle identifying a live contact manifold inside a [`crate::World`].
/// The native 32-bit generation can wrap after repeated reuse of the same slot.
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct ContactId {
    index1: i32,
    world0: u16,
    generation: u32,
    world: WorldToken,
}

impl ContactId {
    #[inline]
    pub(crate) const fn from_raw(raw: ffi::b2ContactId, world: WorldToken) -> Self {
        Self {
            index1: raw.index1,
            world0: raw.world0,
            generation: raw.generation,
            world,
        }
    }

    #[inline]
    pub(crate) const fn into_raw(self) -> ffi::b2ContactId {
        ffi::b2ContactId {
            index1: self.index1,
            world0: self.world0,
            padding: 0,
            generation: self.generation,
        }
    }

    /// Return the unique token of the [`crate::World`] that owns this contact.
    #[inline]
    pub const fn world_token(self) -> WorldToken {
        self.world
    }

    #[inline]
    pub const fn index1(self) -> i32 {
        self.index1
    }

    #[inline]
    /// Return the native 32-bit slot generation counter.
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl fmt::Debug for ContactId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContactId")
            .field("index1", &self.index1)
            .field("generation", &self.generation)
            .field("world", &self.world.get())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_ids_stay_compact() {
        assert_eq!(core::mem::size_of::<BodyId>(), 16);
        assert_eq!(core::mem::size_of::<ShapeId>(), 16);
        assert_eq!(core::mem::size_of::<JointId>(), 16);
        assert_eq!(core::mem::size_of::<ChainId>(), 16);
        assert_eq!(core::mem::size_of::<ContactId>(), 24);
    }
}
