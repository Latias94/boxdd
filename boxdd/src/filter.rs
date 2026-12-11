//! Collision filtering and query filtering masks.

use boxdd_sys::ffi;

/// Collision filter assigned to shapes and chains.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Filter {
    /// Collision category bits. Normally one bit is set.
    pub category_bits: u64,
    /// Collision mask bits specifying which categories this shape collides with.
    pub mask_bits: u64,
    /// Collision group index. Positive groups always collide; negative groups never collide; 0 ignores group.
    pub group_index: i32,
}

impl Default for Filter {
    #[inline]
    fn default() -> Self {
        Self::from(unsafe { ffi::b2DefaultFilter() })
    }
}

impl Filter {
    #[inline]
    #[must_use]
    pub const fn new(category_bits: u64, mask_bits: u64, group_index: i32) -> Self {
        Self {
            category_bits,
            mask_bits,
            group_index,
        }
    }

    #[inline]
    #[must_use]
    pub const fn category_bits(mut self, bits: u64) -> Self {
        self.category_bits = bits;
        self
    }

    #[inline]
    #[must_use]
    pub const fn mask_bits(mut self, bits: u64) -> Self {
        self.mask_bits = bits;
        self
    }

    #[inline]
    #[must_use]
    pub const fn group_index(mut self, group: i32) -> Self {
        self.group_index = group;
        self
    }

    /// Test Box2D's group and mask rules for a pair of shape filters.
    #[must_use]
    pub const fn should_collide(self, other: Self) -> bool {
        if self.group_index != 0 && self.group_index == other.group_index {
            self.group_index > 0
        } else {
            self.mask_bits & other.category_bits != 0 && other.mask_bits & self.category_bits != 0
        }
    }
}

impl From<ffi::b2Filter> for Filter {
    #[inline]
    fn from(raw: ffi::b2Filter) -> Self {
        Self {
            category_bits: raw.categoryBits,
            mask_bits: raw.maskBits,
            group_index: raw.groupIndex,
        }
    }
}

impl From<Filter> for ffi::b2Filter {
    #[inline]
    fn from(filter: Filter) -> Self {
        Self {
            categoryBits: filter.category_bits,
            maskBits: filter.mask_bits,
            groupIndex: filter.group_index,
        }
    }
}

/// Filter used for world spatial queries (overlaps, ray casts, shape casts, mover casts).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct QueryFilter {
    /// Category bits of the query itself.
    pub category_bits: u64,
    /// Mask bits matching target shapes' category bits.
    pub mask_bits: u64,
}

impl Default for QueryFilter {
    #[inline]
    fn default() -> Self {
        Self::from(unsafe { ffi::b2DefaultQueryFilter() })
    }
}

impl QueryFilter {
    #[inline]
    #[must_use]
    pub const fn new(category_bits: u64, mask_bits: u64) -> Self {
        Self {
            category_bits,
            mask_bits,
        }
    }

    #[inline]
    #[must_use]
    pub const fn all() -> Self {
        Self {
            category_bits: u64::MAX,
            mask_bits: u64::MAX,
        }
    }

    /// Test both category masks. Spatial queries do not use collision groups.
    #[must_use]
    pub const fn matches(self, filter: Filter) -> bool {
        self.mask_bits & filter.category_bits != 0 && filter.mask_bits & self.category_bits != 0
    }

    #[inline]
    #[must_use]
    pub const fn category_bits(mut self, bits: u64) -> Self {
        self.category_bits = bits;
        self
    }

    #[inline]
    #[must_use]
    pub const fn mask_bits(mut self, bits: u64) -> Self {
        self.mask_bits = bits;
        self
    }
}

impl From<ffi::b2QueryFilter> for QueryFilter {
    #[inline]
    fn from(raw: ffi::b2QueryFilter) -> Self {
        Self {
            category_bits: raw.categoryBits,
            mask_bits: raw.maskBits,
        }
    }
}

impl From<QueryFilter> for ffi::b2QueryFilter {
    #[inline]
    fn from(filter: QueryFilter) -> Self {
        Self {
            categoryBits: filter.category_bits,
            maskBits: filter.mask_bits,
        }
    }
}
