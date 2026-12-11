//! Error types for safe `boxdd` operations.

use crate::joints::JointType;
use crate::shapes::ShapeType;

/// Result alias for fallible `boxdd` operations.
pub type Result<T> = core::result::Result<T, Error>;

/// Errors returned by fallible `boxdd` operations.
#[non_exhaustive]
#[derive(Debug, thiserror::Error, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A `boxdd` API was called recursively from inside an active Box2D callback.
    #[error("boxdd API called from inside a Box2D callback; the world is locked")]
    InCallback,

    /// An identifier belongs to a different [`crate::World`].
    #[error("identifier belongs to a different World")]
    WrongWorld,

    /// An identifier refers to a destroyed, stale, or null native Box2D object.
    #[error("invalid or stale Box2D identifier")]
    InvalidId,

    /// A joint handle did not have the requested concrete joint type.
    #[error("wrong joint type: expected {expected:?}, got {actual:?}")]
    WrongJointType {
        expected: JointType,
        actual: JointType,
    },

    /// A shape handle did not have the requested concrete shape type.
    #[error("wrong shape type: expected {expected:?}, got {actual:?}")]
    WrongShapeType {
        expected: ShapeType,
        actual: ShapeType,
    },

    /// Attempted to mutate or destroy a shape owned by a chain independently.
    #[error("shape is owned by a chain and cannot be modified or destroyed independently")]
    ChainOwnedShape,

    /// An input argument or definition failed validation before crossing FFI.
    #[error("invalid argument for `{operation}`: {message}")]
    InvalidArgument {
        operation: &'static str,
        message: &'static str,
    },

    /// A Rust string passed to C contained an interior NUL byte.
    #[error("string contains an interior NUL byte")]
    NulByte,
}

impl Error {
    #[inline]
    pub const fn invalid_argument(operation: &'static str, message: &'static str) -> Self {
        Self::InvalidArgument { operation, message }
    }
}
