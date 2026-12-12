//! The developer unit tool keeps the hidden lists' selections beside the class table.
//! The game still supplies the class data, key state, map queries and messages.

use crate::screens::game_cpp::{Cpp, EeScreensShimOut as Out};
use crate::screens::unit_hack::{ClassFlags, HackKey, HackList, UnitHack, UnitHackHost};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct UnitHackState {
    pub(crate) units: UnitHack,
    pub(crate) lists: UnitLists,
}

/// Rows retain their order in UnitHack::names and class_ids. Only a selection and a count
/// are needed here, without duplicating every name in an invisible combo box.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct UnitLists {
    object_count: usize,
    object: Option<u32>,
    player: Option<u32>,
}

pub(crate) struct FormHost<'a, C: Cpp + ?Sized> {
    pub(crate) c: &'a mut C,
    pub(crate) lists: &'a mut UnitLists,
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
        self.lists.object_count = 0;
        self.lists.object = None;
    }
    fn combo_append(&mut self, _line: &[u8]) {
        self.lists.object_count += 1;
    }
    fn combo_select_first(&mut self) {
        // Refilling is silent. Only an explicit reload may send a class message.
        self.lists.object = (self.lists.object_count != 0).then_some(0);
    }
    fn combo_selection(&mut self) -> Option<u32> {
        self.lists.object
    }
    fn list_selection(&mut self, list: HackList, selection: &mut u32) -> i32 {
        let chosen = match list {
            HackList::Objects => self.lists.object,
            HackList::Players => self.lists.player,
        };
        *selection = chosen.unwrap_or_default();
        if chosen.is_some() {
            0
        } else {
            0xd
        }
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

    #[test]
    fn class_flags_and_name() {
        let mut fake = Fake::default();
        fake.answer("uh_class_exists", &[0, 1]).answer("uh_class_placeable", &[1]);
        fake.text("uh_class_name", b"Archer");
        let mut h = FormHost { c: &mut fake, lists: &mut UnitLists::default() };
        assert_eq!(h.class(3), None);
        assert_eq!(h.class(3), Some(ClassFlags { enabled: false, placeable: true }));
        assert_eq!(h.class_name(3), b"Archer");
    }

    #[test]
    fn first_selection_goes_without_the_change_event() {
        let mut fake = Fake::default();
        let mut lists = UnitLists::default();
        let mut host = FormHost { c: &mut fake, lists: &mut lists };
        let mut units = UnitHack::default();
        units.fill_combo_box(&mut host);
        assert_eq!(host.combo_selection(), None);
        units.names = vec![b"Arch".to_vec(), b"Market".to_vec()];
        units.class_ids = vec![9, 11];
        units.fill_combo_box(&mut host);
        assert_eq!(host.combo_selection(), Some(0));
        assert_eq!(host.lists.object_count, 2);
        assert!(host.c.calls().is_empty());
        units.load_unit_data(&mut host);
        assert_eq!(host.c.calls(), "uh_send_load(9)");
        let mut out = 9;
        assert_eq!(host.list_selection(HackList::Players, &mut out), 0xd);
        assert_eq!(out, 0);
    }

    #[test]
    fn selections_keys_place_and_point() {
        let mut fake = Fake::default();
        fake.answer("uh_point", &[1]);
        fake.answer("uh_point_x", &[7]).answer("uh_point_y", &[8]);
        let mut lists = UnitLists { object_count: 5, object: Some(4), player: Some(2) };
        let mut h = FormHost { c: &mut fake, lists: &mut lists };
        assert_eq!(h.combo_selection(), Some(4));
        let mut out = 9;
        assert_eq!(h.list_selection(HackList::Players, &mut out), 0);
        assert_eq!(out, 2);
        assert_eq!(h.list_selection(HackList::Objects, &mut out), 0);
        assert_eq!(out, 4);
        h.key(HackKey::Shift);
        h.key(HackKey::Control);
        h.send_place(12, 3, [1.5, 2.5]);
        assert_eq!(h.point_under([1.5, 2.5]), Some([7.0, 8.0]));
        assert_eq!(
            fake.calls(),
            "key_shift_value()\nuh_control_value()\nuh_send_place(12, 1.5, 2.5, 3)\n\
             uh_point_reset()\nuh_point(1.5, 2.5)\nuh_point_x()\nuh_point_y()"
        );
    }

    #[test]
    fn no_point_found_is_none() {
        let mut fake = Fake::default();
        assert_eq!(FormHost { c: &mut fake, lists: &mut UnitLists::default() }.point_under([1.0, 2.0]), None);
    }

    #[test]
    fn the_one_call_ops() {
        let mut fake = Fake::default();
        fake.answer("uh_class_count", &[40]).answer("uh_tile", &[1]).answer("mouse_left_just_unpressed", &[1]);
        let mut h = FormHost { c: &mut fake, lists: &mut UnitLists::default() };
        assert_eq!(h.class_count(), 40);
        assert!(h.has_tile([3.5, 4.5]));
        h.send_load(7);
        assert!(h.left_just_released());
        assert_eq!(fake.calls(), "uh_class_count()\nuh_tile(3.5, 4.5)\nuh_send_load(7)\nmouse_left_just_unpressed()");
    }
}
