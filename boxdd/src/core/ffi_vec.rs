//! Sound FFI output buffer helper using `Vec::spare_capacity_mut`.

/// Allocate a `Vec<T>` with `capacity` elements, let `fill` write up to `capacity` items via
/// a raw pointer, validate `0 <= written <= capacity`, and return the initialized `Vec<T>`.
#[inline]
pub(crate) fn collect_ffi_vec<T, F>(capacity: i32, fill: F) -> Vec<T>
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
    // SAFETY: Box2D initialized the first `written` elements of `spare_capacity_mut()`.
    unsafe { vec.set_len(written as usize) };
    vec
}
