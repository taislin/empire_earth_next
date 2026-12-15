use super::*;

#[test]
fn initialize_and_shutdown() {
    let _guard = test_system();
    RELATIVE_CALLS.lock().unwrap().clear();
    assert_eq!(initialize_globals(true, false, 0, 300), 0);
    let k = system_keyboard();
    let m = system_mouse();
    assert!(!k.is_null() && !m.is_null());
    use crate::input::bindings::{
        fetch_shift_key, initialize_mouse_buttons, key, set_mouse_left_handed, shift_key_up, UiKey,
    };
    use crate::input::hotkey::ScanCode;
    assert!(shift_key_up());
    fetch_shift_key();
    initialize_mouse_buttons(true);
    let left = key(UiKey::LeftMouse);
    let right = key(UiKey::RightMouse);
    assert_ne!(left, 0);
    assert_ne!(right, 0);
    assert_ne!(left, right);
    set_mouse_left_handed(true);
    assert_eq!((key(UiKey::LeftMouse), key(UiKey::RightMouse)), (left, right));
    set_mouse_left_handed(false);
    assert_eq!((key(UiKey::LeftMouse), key(UiKey::RightMouse)), (right, left));
    set_mouse_left_handed(true);
    initialize_mouse_buttons(false);
    assert_eq!((key(UiKey::LeftMouse), key(UiKey::RightMouse)), (left, right));
    let cached = crate::input::bindings::CachedBinding::empty();
    assert!(!cached.is_bound());
    assert_eq!(cached.bind_key(ScanCode(0x1e)), 0);
    assert!(cached.is_bound());
    assert_eq!(cached.value(), 0);
    ee_input_keyboard_resume(k, 0);
    ee_input_handle_event(crate::input::event::KEY_DOWN, 0x36, 0, 0, 0, 0.0);
    ee_input_handle_event(crate::input::event::KEY_DOWN, 0x1e, 0, 0, 0, 0.0);
    ee_input_keyboard_refresh(k, 20);
    assert!(cached.test(crate::input::hotkey::HotKeyEvent::JustPressed));
    assert_eq!(cached.value(), 1);
    assert_eq!(cached.normalized_value(), 0x7fff);
    assert!(cached.test(crate::input::hotkey::HotKeyEvent::Pressed));
    assert_ne!(cached.bind_key(ScanCode(256)), 0);
    assert!(!cached.is_bound());
    cached.bind_mouse(3);
    assert!(cached.is_bound());
    cached.clear();
    assert!(!cached.is_bound());
    assert_eq!(UiKey::Shift.value(), 1);
    assert!(!shift_key_up());
    ee_input_mouse_resume_window(m);
    ee_input_keyboard_refresh_now(k);
    ee_input_mouse_refresh_now(m);
    ee_input_shutdown(false);
    assert!(system_keyboard().is_null() && system_mouse().is_null());
    assert_eq!(UiKey::Shift.value(), 0);
    assert!(!shift_key_up());
    fetch_shift_key();
    assert_eq!(key(UiKey::Shift), 0);
    assert_eq!(UiKey::LeftMouse.value(), 0);
    assert_eq!(UiKey::RightMouse.value(), 0);
    ee_input_shutdown(false); // nothing left: only the devices again
    assert_eq!(*RELATIVE_CALLS.lock().unwrap(), vec![1, 0, 1, 0]);
    ee_input_set_double_press_delay(250);
}

#[test]
fn the_key_names_come_from_the_strings_and_a_missing_one_repeats() {
    let names = key_names(100);
    assert_eq!(names.len(), crate::input::devices::KEY_CODES.len());
    for (i, n) in names.iter().enumerate() {
        assert_eq!(n.last(), Some(&0), "NUL-terminated");
        match crate::util::strings::resource_string_for_get(100 + i as u16) {
            Some(text) => assert_eq!(*n, text),
            None if i > 0 => assert_eq!(*n, names[i - 1]),
            None => assert_eq!(*n, [0]),
        }
    }
    // past the table: every name is the empty first one
    assert!(key_names(60000).iter().all(|n| *n == [0]));
}

#[test]
fn headless_input_never_changes_window_capture() {
    let _guard = test_system();
    RELATIVE_CALLS.lock().unwrap().clear();
    assert_eq!(initialize_globals(false, false, 0, 250), 0);
    ee_input_mouse_resume_window(system_mouse());
    ee_input_shutdown(false);
    assert!(RELATIVE_CALLS.lock().unwrap().is_empty());
}
