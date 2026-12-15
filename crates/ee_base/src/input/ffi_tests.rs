use super::super::devices::{KeyKind, ERROR_OK};
use super::*;
use crate::input::bindings::EntityHandle;
use crate::input::hotkey::HotKeyEvent::JustPressed;

#[test]
fn system_keyboard_and_mouse_entities() {
    let _guard = test_system();
    ee_input_system_init();
    let k = keyboard_create(None, 0);
    let m = ee_input_mouse_create();
    assert_eq!(keyboard_lock().as_ref().map(|kb| kb.kind(0xe1)), Some(KeyKind::Extended(0x2a, 0x36)));
    let (shift, status) = keyboard_entity(!k.is_null(), 0xe1);
    assert_eq!(status, ERROR_OK);
    let shift = EntityHandle(ptr::from_ref(shift.unwrap()).addr());
    let (none, status) = keyboard_entity(true, 0);
    assert_eq!(status, ERROR_OK);
    assert!(none.is_none());
    let (none, status) = keyboard_entity(true, 300);
    assert_eq!(status, ERROR_BEYOND_END);
    assert!(none.is_none());
    assert_eq!(entity_name(keyboard_lock().as_ref(), shift.0).unwrap(), b"SHIFT key (left) and SHIFT key (right)");
    ee_input_keyboard_resume(k, 0);
    ee_input_handle_event(super::super::event::KEY_DOWN, 0x36, 0, 0, 0, 0.0);
    ee_input_keyboard_refresh(k, 10);
    assert!(shift.test(JustPressed) && shift.value() == 1);
    assert_eq!(ee_input_keyboard_modifiers(k), 1);
    assert!(ee_input_keyboard_should_update(k));
    // a NULL entity reads as released
    assert!(!EntityHandle(0).test(JustPressed) && EntityHandle(0).value() == 0);

    let (left, status) = mouse_entity(!m.is_null(), 3);
    assert_eq!(status, ERROR_OK);
    let left = EntityHandle(ptr::from_ref(left.unwrap()).addr());
    ee_input_mouse_resume(m);
    ee_input_handle_event(super::super::event::MOUSE_DOWN, 0, 0, 0, 1, 0.0);
    ee_input_mouse_refresh(m, 10);
    assert!(left.test(JustPressed) && key_index(left.0).0 == 3);
    assert_eq!(entity_name(None, left.0).unwrap(), b"Left button");

    ee_input_mouse_suspend(m);
    ee_input_mouse_destroy(m);
    ee_input_keyboard_suspend(k);
    ee_input_keyboard_destroy(k);
    ee_input_system_shutdown();
    assert_eq!(shift.value(), 0);
}

#[test]
fn keyboard_names_are_owned_and_require_a_valid_entity() {
    let _guard = test_system();
    keyboard_create(None, 0);
    let handle = |index: usize| ptr::from_ref(&KEY_ENTITIES[index]).addr();
    let modifiers = [handle(0xe1), 0, 0];
    let key = handle(0x1e);
    let label = shortcut_name(modifiers, key);
    assert_eq!(label, b"SHIFT + A");
    for missing in [0, key + 1, usize::MAX] {
        assert!(shortcut_name(modifiers, missing).is_empty());
        let invalid = EntityHandle(missing);
        assert_eq!(invalid.value(), 0);
        assert_eq!(invalid.normalized_value(), 0);
        assert!(!invalid.test(JustPressed));
    }
    ee_input_keyboard_destroy(&SYSTEM_KEYBOARD);
    assert!(shortcut_name(modifiers, key).is_empty());
    assert_eq!(label, b"SHIFT + A");
}
