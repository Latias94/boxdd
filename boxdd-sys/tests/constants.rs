use boxdd_sys::{IS_DOUBLE_PRECISION, ffi};

const _: u64 = ffi::B2_DEFAULT_MASK_BITS;
const _: u32 = ffi::B2_ENABLE_VALIDATION;

#[test]
fn stable_constants_and_precision_match_native_library() {
    assert_eq!(ffi::B2_DEFAULT_MASK_BITS, u64::MAX);
    assert_eq!(
        ffi::B2_ENABLE_VALIDATION,
        u32::from(cfg!(feature = "validate"))
    );
    assert_eq!(unsafe { ffi::b2IsDoublePrecision() }, IS_DOUBLE_PRECISION);
}
