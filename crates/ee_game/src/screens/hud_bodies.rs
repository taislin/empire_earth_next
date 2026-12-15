//! Main game panel creation and destruction. The original button calls
//! remain only for the ordered call-trace tests.

// the forwards are the FFI module's (absent from a test binary)
#![cfg_attr(test, allow(dead_code))]

use crate::screens::game_cpp::Cpp;
#[cfg(test)]
use crate::screens::game_cpp::{EeScreensShimPtrOut, Fake};

/// `EEUIFMainGame::CreateGroup(index)`: the main panel group (0) or one of the five Rust groups.
pub(crate) fn main_create_group<C: Cpp + ?Sized>(c: &mut C, form: usize, index: u32) {
    // the five others are Rust kinds (panel_groups.rs), no object
    if index == 0 {
        c.mfb_group_main(form);
    }
}

/// `~EEUIFMainGame`: the form's actions released, the grab scroll let go, the six
/// panel groups, the poll and the unit hack deleted.
pub(crate) fn main_destroy<C: Cpp + ?Sized>(c: &mut C, form: usize) {
    c.mfb_release_grab_scroll();
    c.mfb_scroll_dereference(form);
    c.mfb_mouse_click_dereference(form);
    c.mfb_lasso_dereference(form);
    c.mfb_group_delete(form);
    c.mfb_poll_delete(form);
    c.mfb_build_dereference(form);
    c.mfb_calamity_dereference(form);
    c.mfb_unit_hack_delete(form);
}

/// `ButtonDown`: pressed unless disabled; the help text updated.
#[cfg(test)]
pub(crate) fn upgrade_button_down(c: &mut Fake, b: usize) {
    if !c.upb_disabled(b) {
        c.upb_base_button_down(b);
    }
    c.upb_update_help(b);
}

/// `CopyData`: the button's, then the cost label's (its rectangle dirtied first).
#[cfg(test)]
pub(crate) fn upgrade_copy_data(c: &mut Fake, b: usize) -> i64 {
    let mut result = c.upb_base_copy_data(b);
    let label = c.upb_cost_label(b);
    if result == 0 && label != 0 {
        c.upb_label_dirty_rect(b, label);
        result = c.upb_label_copy_data(label);
    }
    result
}

/// `MouseOver`: the hover state only when the improvement can be bought.
#[cfg(test)]
pub(crate) fn upgrade_mouse_over(c: &mut Fake, b: usize) {
    let mut unit = 0usize;
    if c.upb_can_upgrade(b, EeScreensShimPtrOut::of(&mut unit)) {
        c.upb_base_mouse_over(b);
    }
}

/// `MouseRButtonDown`: the mouse captured, the button pressed -> 0.
#[cfg(test)]
pub(crate) fn upgrade_right_down(c: &mut Fake, b: usize) -> i64 {
    c.upb_capture(b);
    c.upb_button_down(b);
    0
}

/// `SetDirty(dirty)`: the cost label too when dirtied.
#[cfg(test)]
pub(crate) fn upgrade_set_dirty(c: &mut Fake, b: usize, dirty: bool) {
    if dirty {
        let label = c.upb_cost_label(b);
        if label != 0 {
            c.upb_label_set_dirty(label);
        }
    }
    c.upb_base_set_dirty(b, dirty);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn the_groups() {
        let mut fake = Fake::default();
        main_create_group(&mut fake, 9, 0);
        main_create_group(&mut fake, 9, 5);
        main_create_group(&mut fake, 9, 6);
        assert_eq!(fake.calls(), "mfb_group_main(9)");
    }

    #[test]
    fn the_destructor_deletes_every_group() {
        let mut fake = Fake::default();
        main_destroy(&mut fake, 9);
        let calls = fake.calls();
        assert!(calls.starts_with("mfb_release_grab_scroll()\n"));
        assert!(calls.contains("mfb_group_delete(9)\nmfb_poll_delete(9)"));
        assert!(calls.ends_with("mfb_unit_hack_delete(9)"));
    }

    #[test]
    fn the_upgrade_button() {
        let mut fake = Fake::default();
        fake.answer("upb_disabled", &[1, 0]);
        upgrade_button_down(&mut fake, 4);
        upgrade_button_down(&mut fake, 4);
        assert_eq!(
            fake.calls(),
            "upb_disabled(4)\nupb_update_help(4)\nupb_disabled(4)\nupb_base_button_down(4)\nupb_update_help(4)"
        );
        let mut fake = Fake::default();
        fake.answer("upb_base_copy_data", &[0]).answer("upb_cost_label", &[7]).answer("upb_label_copy_data", &[3]);
        assert_eq!(upgrade_copy_data(&mut fake, 4), 3);
        assert!(fake.calls().contains("upb_label_dirty_rect(4, 7)\nupb_label_copy_data(7)"));
        let mut fake = Fake::default();
        fake.answer("upb_cost_label", &[7]);
        upgrade_set_dirty(&mut fake, 4, true);
        upgrade_set_dirty(&mut fake, 4, false);
        assert_eq!(
            fake.calls(),
            "upb_cost_label(4)\nupb_label_set_dirty(7)\nupb_base_set_dirty(4, true)\nupb_base_set_dirty(4, false)"
        );
        let mut fake = Fake::default();
        fake.answer("upb_can_upgrade", &[1]);
        upgrade_mouse_over(&mut fake, 4);
        assert_eq!(upgrade_right_down(&mut fake, 4), 0);
        assert_eq!(fake.calls(), "upb_can_upgrade(4, out)\nupb_base_mouse_over(4)\nupb_capture(4)\nupb_button_down(4)");
    }
}
