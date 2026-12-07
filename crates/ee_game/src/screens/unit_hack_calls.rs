//! The unit hack's host ([`UnitHackHost`]) on the main game form `form` over the screens' shims (`EEUIFMainGame.cpp`'s
//! host cases, UI lane rounds 10 and 16): the class list, the object combo box (its first selection without its
//! change event), the lists' selections, the keys, the place and load messages and the point under the mouse.

use crate::screens::game_cpp::{
    Cpp, EeScreensShimOut as Out, EeScreensShimText as Text, EeScreensShimULongOut as ULongOut,
};
use crate::screens::unit_hack::{ClassFlags, HackKey, HackList, UnitHackHost};

/// The hack's host: the shims `c` on the main game form `form`.
pub(crate) struct FormHost<'a, C: Cpp + ?Sized> {
    pub(crate) c: &'a mut C,
    pub(crate) form: usize,
}

impl<C: Cpp + ?Sized> UnitHackHost for FormHost<'_, C> {
    fn class_count(&mut self) -> i32 {
        self.c.uh_class_count()
    }
    fn class(&mut self, id: i32) -> Option<ClassFlags> {
        if !self.c.uh_class_exists(id) {
            return None;
        }
        let enabled = self.c.uh_class_enabled(id);
        Some(ClassFlags { enabled, placeable: self.c.uh_class_placeable(id) })
    }
    fn class_category(&mut self, id: i32) -> i32 {
        self.c.uh_class_category(id)
    }
    fn class_type(&mut self, id: i32) -> i32 {
        self.c.uh_class_type(id)
    }
    fn class_name(&mut self, id: i32) -> Vec<u8> {
        let mut name = Vec::new();
        self.c.uh_class_name(id, Out::of(&mut name));
        name
    }
    fn combo_clear(&mut self) {
        self.c.uh_combo_clear(self.form);
    }
    fn combo_append(&mut self, line: &[u8]) {
        self.c.uh_combo_append(self.form, Text::of(line));
    }
    fn combo_select_first(&mut self) {
        // port: the first line is selected without the box's change event (round 7's note in the C++ of old: the
        // original's event raced the game's start)
        let (c, form) = (&mut *self.c, self.form);
        let event = c.uh_combo_trigger(form);
        if event != 0 {
            c.event_reference(event);
            c.uh_combo_set_trigger(form, 0);
        }
        c.uh_combo_select_first(form);
        if event != 0 {
            c.uh_combo_set_trigger(form, event);
            c.event_dereference(event);
        }
    }
    fn combo_selection(&mut self) -> Option<u32> {
        let mut selection: u32 = 0;
        self.c.uh_combo_selection(self.form, ULongOut::of(&mut selection));
        Some(selection).filter(|&s| s != u32::MAX)
    }
    fn list_selection(&mut self, list: HackList, selection: &mut u32) -> i32 {
        let mut chosen = *selection;
        let result = match list {
            HackList::Objects => self.c.uh_object_list_selection(self.form, ULongOut::of(&mut chosen)),
            HackList::Players => self.c.uh_player_list_selection(self.form, ULongOut::of(&mut chosen)),
        };
        *selection = chosen;
        result
    }
    fn has_tile(&mut self, point: [f32; 2]) -> bool {
        self.c.uh_tile(point[0], point[1])
    }
    fn key(&mut self, key: HackKey) -> i32 {
        match key {
            HackKey::Shift => self.c.key_shift_value(),
            HackKey::Control => self.c.uh_control_value(),
        }
    }
    fn player_skipped(&mut self, player: i32) -> bool {
        self.c.uh_player_skipped(player)
    }
    fn local_player(&mut self) -> i32 {
        self.c.uh_local_player()
    }
    fn send_place(&mut self, unit_type: i32, player: i32, tile: [f32; 2]) {
        self.c.uh_send_place(unit_type, tile[0], tile[1], player);
    }
    fn send_load(&mut self, class: i32) {
        self.c.uh_send_load(class);
    }
    fn in_view(&mut self, point: [f32; 2]) -> bool {
        self.c.uh_in_view(point[0], point[1])
    }
    fn left_just_pressed(&mut self) -> bool {
        self.c.mouse_left_just_pressed()
    }
    fn left_just_released(&mut self) -> bool {
        self.c.mouse_left_just_unpressed()
    }
    fn point_under(&mut self, point: [f32; 2]) -> Option<[f32; 2]> {
        self.c.uh_point_reset();
        let found = self.c.uh_point(point[0], point[1]);
        let at = [self.c.uh_point_x(), self.c.uh_point_y()];
        found.then_some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    const FORM: usize = 0x100;

    #[test]
    fn class_flags_and_name() {
        let mut fake = Fake::default();
        fake.answer("uh_class_exists", &[0, 1]).answer("uh_class_placeable", &[1]);
        fake.text("uh_class_name", b"Archer");
        let mut h = FormHost { c: &mut fake, form: FORM };
        assert_eq!(h.class(3), None);
        assert_eq!(h.class(3), Some(ClassFlags { enabled: false, placeable: true }));
        assert_eq!(h.class_name(3), b"Archer");
    }

    #[test]
    fn first_selection_goes_without_the_change_event() {
        let mut fake = Fake::default();
        fake.answer("uh_combo_trigger", &[0x40]);
        FormHost { c: &mut fake, form: FORM }.combo_select_first();
        assert_eq!(
            fake.calls(),
            "uh_combo_trigger(256)\nevent_reference(64)\nuh_combo_set_trigger(256, 0)\nuh_combo_select_first(256)\n\
             uh_combo_set_trigger(256, 64)\nevent_dereference(64)"
        );
        let mut fake = Fake::default();
        FormHost { c: &mut fake, form: FORM }.combo_select_first();
        assert_eq!(fake.calls(), "uh_combo_trigger(256)\nuh_combo_select_first(256)");
    }

    #[test]
    fn selections_keys_place_and_point() {
        let mut fake = Fake::default();
        fake.out("uh_combo_selection", 4).out("uh_player_list_selection", 2).answer("uh_point", &[1]);
        fake.answer("uh_point_x", &[7]).answer("uh_point_y", &[8]);
        let mut h = FormHost { c: &mut fake, form: FORM };
        assert_eq!(h.combo_selection(), Some(4));
        let mut out = 9;
        assert_eq!(h.list_selection(HackList::Players, &mut out), 0);
        assert_eq!(out, 2);
        h.list_selection(HackList::Objects, &mut out);
        h.key(HackKey::Shift);
        h.key(HackKey::Control);
        h.combo_append(b"ab");
        h.send_place(12, 3, [1.5, 2.5]);
        assert_eq!(h.point_under([1.5, 2.5]), Some([7.0, 8.0]));
        assert_eq!(
            fake.calls(),
            "uh_combo_selection(256, out)\nuh_player_list_selection(256, out)\nuh_object_list_selection(256, out)\n\
             key_shift_value()\nuh_control_value()\nuh_combo_append(256, \"ab\")\nuh_send_place(12, 1.5, 2.5, 3)\n\
             uh_point_reset()\nuh_point(1.5, 2.5)\nuh_point_x()\nuh_point_y()"
        );
    }

    #[test]
    fn no_point_found_is_none() {
        let mut fake = Fake::default();
        assert_eq!(FormHost { c: &mut fake, form: FORM }.point_under([1.0, 2.0]), None);
    }

    #[test]
    fn the_one_call_ops() {
        let mut fake = Fake::default();
        fake.answer("uh_class_count", &[40]).answer("uh_tile", &[1]).answer("mouse_left_just_unpressed", &[1]);
        let mut h = FormHost { c: &mut fake, form: FORM };
        assert_eq!(h.class_count(), 40);
        assert!(h.has_tile([3.5, 4.5]));
        h.send_load(7);
        assert!(h.left_just_released());
        assert_eq!(fake.calls(), "uh_class_count()\nuh_tile(3.5, 4.5)\nuh_send_load(7)\nmouse_left_just_unpressed()");
    }
}
