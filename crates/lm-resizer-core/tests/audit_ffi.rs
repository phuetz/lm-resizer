use lm_resizer_core::{
    lm_resizer_alloc, lm_resizer_compress_json, lm_resizer_free, lm_resizer_string_free,
};
#[test]
fn allocation_rejects_zero_and_oversized_lengths_without_aborting() {
    assert!(lm_resizer_alloc(0).is_null());
    assert!(lm_resizer_alloc(usize::MAX).is_null());
    let ptr = lm_resizer_alloc(32);
    assert!(!ptr.is_null());
    unsafe {
        std::ptr::write_bytes(ptr, 42, 32);
        lm_resizer_free(ptr, 32);
        lm_resizer_free(std::ptr::null_mut(), 0);
    }
}
#[test]
fn invalid_utf8_returns_an_owned_error_string() {
    unsafe {
        let ptr = lm_resizer_compress_json([255u8].as_ptr(), 1, std::ptr::null(), 0);
        assert!(!ptr.is_null());
        let value: serde_json::Value =
            serde_json::from_slice(std::ffi::CStr::from_ptr(ptr).to_bytes()).unwrap();
        assert!(value["error"].is_string());
        lm_resizer_string_free(ptr);
    }
}
