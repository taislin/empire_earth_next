use super::super::devices::{KeyKind, ERROR_OK};
use super::*;
use std::ffi::CStr;

#[test]
fn system_keyboard_and_mouse_through_the_c_abi() {
    let _guard = test_system();
    ee_input_system_init();
    let k = keyboard_create(None, 0);
    let m = ee_input_mouse_create();
    assert_eq!(keyboard_lock().as_ref().map(|kb| kb.kind(0xe1)), Some(KeyKind::Extended(0x2a, 0x36)));
    let mut shift: *const EeInputEntity = ptr::null();
    let mut none: *const EeInputEntity = &KEY_ENTITIES[0];
    unsafe {
        assert_eq!(ee_input_keyboard_entity(k, 0xe1, &mut shift), ERROR_OK);
        assert_eq!(ee_input_keyboard_entity(k, 0, &mut none), ERROR_OK);
        assert!(none.is_null());
        assert_eq!(ee_input_keyboard_entity(k, 300, &mut none), ERROR_BEYOND_END);
        let name = CStr::from_ptr(ee_input_entity_name(shift));
        assert_eq!(name.to_str().unwrap(), "SHIFT key (left) and SHIFT key (right)");
        ee_input_keyboard_resume(k, 0);
        ee_input_handle_event(super::super::event::KEY_DOWN, 0x36, 0, 0, 0, 0.0);
        ee_input_keyboard_refresh(k, 10);
        assert!(ee_input_entity_just_pressed(shift) && ee_input_entity_value(shift) == 1);
        assert_eq!(ee_input_keyboard_modifiers(k), 1);
        assert!(ee_input_keyboard_should_update(k));
        // a NULL entity reads as released
        assert!(!ee_input_entity_just_pressed(ptr::null()) && ee_input_entity_value(ptr::null()) == 0);

        let mut left: *const EeInputEntity = ptr::null();
        assert_eq!(ee_input_mouse_entity(m, 3, &mut left), ERROR_OK);
        ee_input_mouse_resume(m);
        ee_input_handle_event(super::super::event::MOUSE_DOWN, 0, 0, 0, 1, 0.0);
        ee_input_mouse_refresh(m, 10);
        assert!(ee_input_entity_just_pressed(left) && ee_input_entity_index(left) == 3);
        let name = CStr::from_ptr(ee_input_entity_name(left));
        assert_eq!(name.to_str().unwrap(), "Left button");
    }

    ee_input_mouse_suspend(m);
    ee_input_mouse_destroy(m);
    ee_input_keyboard_suspend(k);
    ee_input_keyboard_destroy(k);
    ee_input_system_shutdown();
    assert_eq!(ee_input_entity_value(shift), 0);
}
