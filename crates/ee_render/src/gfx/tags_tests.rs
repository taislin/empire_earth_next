use super::*;

#[test]
fn no_store_answers_none() {
    // SAFETY: NULL stores
    unsafe {
        assert!(
            ee_gfx_tags_find(std::ptr::null(), Some(ModelHandle::new(0x100, std::num::NonZeroU32::MIN)), 0).is_null()
        );
    }
}
