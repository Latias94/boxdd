//! Minimal namespaced allocator/abort bridge backing Box2D C code on `wasm32-unknown-unknown`.
//!
//! All symbols are prefixed with `boxdd_wasm_` via `wasm-shim/stdlib.h` so `boxdd-sys` never
//! collides with global C `malloc`/`free` symbols from other crates linked into the same Wasm
//! binary.

use core::ffi::c_void;
use core::mem::size_of;
use std::alloc::{Layout, alloc, alloc_zeroed, dealloc};

#[repr(C)]
#[derive(Clone, Copy)]
struct AllocHeader {
    total_size: usize,
    align: usize,
}

const MIN_ALIGN: usize = 16;

unsafe fn alloc_impl(alignment: usize, size: usize, zeroed: bool) -> *mut c_void {
    let Some(align) = alignment.max(MIN_ALIGN).checked_next_power_of_two() else {
        return core::ptr::null_mut();
    };
    let payload_size = size.max(1);
    let Some(total_size) = payload_size.checked_add(align) else {
        return core::ptr::null_mut();
    };
    let Ok(layout) = Layout::from_size_align(total_size, align) else {
        return core::ptr::null_mut();
    };
    // SAFETY: `layout` has non-zero size and power-of-two alignment.
    let base = unsafe {
        if zeroed {
            alloc_zeroed(layout)
        } else {
            alloc(layout)
        }
    };
    if base.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: `align >= MIN_ALIGN >= size_of::<AllocHeader>()` and `base` is `align`-aligned,
    // so `payload` is `align`-aligned and `header_ptr` sits inside `[base, payload)` with natural
    // alignment (`align_of::<AllocHeader>() == 4 <= 16`).
    unsafe {
        let payload = base.add(align);
        let header_ptr = payload.sub(size_of::<AllocHeader>()).cast::<AllocHeader>();
        header_ptr.write(AllocHeader { total_size, align });
        payload.cast::<c_void>()
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn boxdd_wasm_aligned_alloc(alignment: usize, size: usize) -> *mut c_void {
    unsafe { alloc_impl(alignment, size, false) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn boxdd_wasm_malloc(size: usize) -> *mut c_void {
    unsafe { alloc_impl(MIN_ALIGN, size, false) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn boxdd_wasm_calloc(count: usize, elem_size: usize) -> *mut c_void {
    let Some(size) = count.checked_mul(elem_size) else {
        return core::ptr::null_mut();
    };
    unsafe { alloc_impl(MIN_ALIGN, size, true) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn boxdd_wasm_realloc(ptr: *mut c_void, new_size: usize) -> *mut c_void {
    if ptr.is_null() {
        return unsafe { boxdd_wasm_malloc(new_size) };
    }
    if new_size == 0 {
        unsafe { boxdd_wasm_free(ptr) };
        return core::ptr::null_mut();
    }
    unsafe {
        let payload = ptr.cast::<u8>();
        let header = payload
            .sub(size_of::<AllocHeader>())
            .cast::<AllocHeader>()
            .read();
        let old_payload_size = header.total_size - header.align;
        let new_ptr = alloc_impl(header.align, new_size, false);
        if new_ptr.is_null() {
            return core::ptr::null_mut();
        }
        core::ptr::copy_nonoverlapping(
            payload,
            new_ptr.cast::<u8>(),
            old_payload_size.min(new_size),
        );
        boxdd_wasm_free(ptr);
        new_ptr
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn boxdd_wasm_free(ptr: *mut c_void) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        let payload = ptr.cast::<u8>();
        let header = payload
            .sub(size_of::<AllocHeader>())
            .cast::<AllocHeader>()
            .read();
        let base = payload.sub(header.align);
        let layout = Layout::from_size_align_unchecked(header.total_size, header.align);
        dealloc(base, layout);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn boxdd_wasm_abort() -> ! {
    core::arch::wasm32::unreachable()
}
