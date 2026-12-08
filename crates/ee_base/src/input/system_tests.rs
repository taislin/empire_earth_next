use super::*;

#[test]
fn initialize_and_shutdown() {
    let _guard = test_system();
    RELATIVE_CALLS.lock().unwrap().clear();
    assert_eq!(unsafe { initialize_globals(0x40 as *mut c_void, false, 0, 300) }, 0);
    let k = system_keyboard();
    let m = system_mouse();
    assert!(!k.is_null() && !m.is_null());
    ee_input_mouse_resume_window(m);
    ee_input_keyboard_refresh_now(k);
    ee_input_mouse_refresh_now(m);
    ee_input_shutdown(false);
    assert!(system_keyboard().is_null() && system_mouse().is_null());
    ee_input_shutdown(false); // nothing left: only the devices again
    assert_eq!(*RELATIVE_CALLS.lock().unwrap(), vec![(0x40, 1), (0x40, 0), (0x40, 1), (0x40, 0)]);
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
