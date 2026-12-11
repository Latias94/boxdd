#![allow(non_camel_case_types)]
#![allow(non_snake_case)]
#![allow(non_upper_case_globals)]

mod precision;

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod wasm_libc;

pub mod ffi;

pub use precision::{
    ABI_PRECISION, ActivePrecision, DoublePrecision, IS_DOUBLE_PRECISION, Precision,
    SinglePrecision,
};
