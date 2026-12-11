//! Sound FFI output buffer helper using `Vec::spare_capacity_mut`.

/// Allocate a `Vec<T>` with `capacity` elements, let `fill` write up to `capacity` items via
/// a raw pointer, validate `0 <= written <= capacity`, and return the initialized `Vec<T>`.
///
/// # Safety
/// `fill` must write only within the supplied capacity and initialize the first `written`
/// elements with valid values of `T` before returning `written`.
#[inline]
pub(crate) unsafe fn collect_ffi_vec<T, F>(capacity: i32, fill: F) -> Vec<T>
where
    F: FnOnce(*mut T, i32) -> i32,
{
    if capacity <= 0 {
        return Vec::new();
    }
    let cap = capacity as usize;
    let mut vec = Vec::<T>::with_capacity(cap);
    let written = fill(vec.spare_capacity_mut().as_mut_ptr().cast::<T>(), capacity);
    assert!(
        written >= 0 && (written as usize) <= cap,
        "Box2D FFI returned out-of-bounds element count {written} for capacity {capacity}"
    );
    // SAFETY: The caller guarantees that `fill` initialized these elements.
    unsafe { vec.set_len(written as usize) };
    vec
}
