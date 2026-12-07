//! The skin's maps and its lifetime (the statements themselves: tests/won/won_wonskin_test.cpp).

use super::*;
use crate::shell::tests::{host, take};

fn units(s: &str) -> Vec<u32> {
    s.chars().map(|c| c as u32).collect()
}

#[test]
fn the_windows_look_makes_every_template_and_frees_them_in_reverse() {
    let s = SkinRef::new(Some(host));
    let made = take();
    assert!(made.iter().any(|l| l.starts_with("GetNamedFont")));
    for i in 0..SLOTS {
        assert_eq!(s.slots.borrow()[i], 7, "slot {i}");
    }
    drop(s);
    let freed = take();
    assert_eq!(freed.len(), SLOTS);
    assert!(freed.iter().all(|l| l == "Ref 7 -1 0 0"));
}

#[test]
fn the_type_maps_ignore_case_and_keep_their_order() {
    let s = SkinRef::new(Some(host));
    take();
    s.set_type(false, units("Beta"), 0x31);
    s.set_type(false, units("alpha"), 0x32);
    s.set_type(false, units("ALPHA"), 0x33);
    assert_eq!(take(), ["Ref 49 1 0 0", "Ref 50 1 0 0", "Ref 50 -1 0 0", "Ref 51 1 0 0"]);
    let keys: Vec<isize> = s.button_types.borrow().iter().map(|(_, c)| *c).collect();
    assert_eq!(keys, [0x33, 0x31]);
    assert!(s.copy_type(false, &units("BETA"), 0x40));
    assert_eq!(take(), ["WonBtnCopy 64 49 0 0"]);
    assert!(!s.copy_type(true, &units("beta"), 0x40));
    s.click_sound(0x70);
    assert_eq!(take().len(), 7 + 2);
    drop(s);
    take();
}
