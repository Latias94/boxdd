/// The native Box2D world-coordinate precision selected for this crate build.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Precision {
    /// Single-precision world coordinates (`f32`).
    Single,
    /// Double-precision world coordinates (`f64`) for large worlds.
    Double,
}

impl Precision {
    /// The precision selected by this crate's Cargo features.
    pub const ACTIVE: Self = if cfg!(feature = "double-precision") {
        Self::Double
    } else {
        Self::Single
    };

    /// Return the stable spelling for this precision.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Double => "double",
        }
    }

    /// Return whether this is the double-precision ABI.
    pub const fn is_double(self) -> bool {
        matches!(self, Self::Double)
    }
}

/// Marker type for the single-precision native ABI.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SinglePrecision;

/// Marker type for the double-precision native ABI.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct DoublePrecision;

/// Marker type for the native ABI selected by this crate build.
#[cfg(not(feature = "double-precision"))]
pub type ActivePrecision = SinglePrecision;

/// Marker type for the native ABI selected by this crate build.
#[cfg(feature = "double-precision")]
pub type ActivePrecision = DoublePrecision;

/// Compile-time identity of the selected native ABI.
pub const ABI_PRECISION: Precision = Precision::ACTIVE;

/// Whether this crate was compiled for the double-precision native ABI.
pub const IS_DOUBLE_PRECISION: bool = ABI_PRECISION.is_double();
