//! `EECivilizationManager.cpp`'s C++ logic in Rust over one-statement shims (UI lane round 11): the simulation's
//! host whole (the old `EECivHostCall`: the unit sets, the player's class upgrades read and written, the units'
//! sight, the player's fields, the powers' research, media, sight pulse, camouflage and tech nodes, for
//! `ee_sim::tech::civ_apply`), and `FillCivilizationList` (the premade civilizations' list, one header per era).

use ee_sim::tech::civ_apply::*;
use ee_sim::units::player_units::Roster;
use ee_sim::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved};

use crate::screens::civ_whole::CbHost;
use crate::screens::game_cpp::Cpp;

/// The records are borrowed only for arithmetic and field copies. Host calls
/// must happen before or after the operation, never under a world borrow.
trait Records {
    fn player(&mut self, handle: usize, visit: impl FnOnce(&mut EeUnitsPlayerSaved, &mut EeUnitsPlayerFields));
}

pub(super) struct WorldRecords;

impl Records for WorldRecords {
    fn player(&mut self, handle: usize, visit: impl FnOnce(&mut EeUnitsPlayerSaved, &mut EeUnitsPlayerFields)) {
        ee_sim::world::player_fields::with_player_fields_mut(handle as u64, visit);
    }
}

pub(super) struct Host<'a, C: Cpp + ?Sized, R = WorldRecords> {
    c: &'a mut C,
    records: R,
}
impl<'a, C: Cpp + ?Sized> Host<'a, C> {
    pub(super) fn new(c: &'a mut C) -> Self {
        Self { c, records: WorldRecords }
    }
}
impl<C: Cpp + ?Sized, R: Records> CivHost for Host<'_, C, R> {
    fn class_stats(&mut self, player: i32, unit: i64) -> Option<EeTechCivStats> {
        EeTechCivStats::for_player(Roster::Slot(player as usize), unit)
    }
    fn write_stat(&mut self, player: i32, unit: i64, stat: UpgradeChange) {
        stat.write(Roster::Slot(player as usize), unit);
    }
    fn hit_point_factor(&mut self, player: i32, unit: i64) -> Option<f32> {
        EeTechCivStats::hit_point_factor(Roster::Slot(player as usize), unit)
    }
    fn hit_points(&mut self, player: i32, unit: i64, value: f32) {
        self.c.civh_hit_points(player, unit, value)
    }
    fn sight(&mut self, player: i32, unit: i64, enabled: bool) {
        let ty = unit as u32 as u64;
        let mut current = self.c.civh_first_unit(player);
        while current != 0 {
            if self.c.civh_unit_type(current) == ty {
                if enabled {
                    self.c.civh_sight_on(current);
                } else {
                    self.c.civh_sight_off(current);
                }
            }
            current = self.c.civh_next_unit(current);
        }
    }
    fn conversion(&mut self, player: i32) -> f32 {
        let mut value = 0.;
        self.records.player(self.c.civc_player(i64::from(player)), |_, fields| value = fields.mConversionFactor);
        value
    }
    fn set_conversion(&mut self, player: i32, value: f32) {
        self.records.player(self.c.civc_player(i64::from(player)), |_, fields| fields.mConversionFactor = value);
    }
    fn high_ground(&mut self, player: i32) -> f32 {
        let mut value = 0.;
        self.records.player(self.c.civc_player(i64::from(player)), |saved, _| value = saved.mHighGroundBonus);
        value
    }
    fn set_high_ground(&mut self, player: i32, value: f32) {
        self.records.player(self.c.civc_player(i64::from(player)), |saved, _| saved.mHighGroundBonus = value);
    }
    fn share_bonus(&mut self, player: i32) -> i32 {
        let mut value = 0;
        self.records.player(self.c.civc_player(i64::from(player)), |_, fields| value = fields.mShareBonus);
        value
    }
    fn set_share_bonus(&mut self, player: i32, value: i32) {
        self.records.player(self.c.civc_player(i64::from(player)), |_, fields| fields.mShareBonus = value);
    }
    fn population_limit(&mut self, player: i32) -> i32 {
        self.c.civh_population_limit(player) as i32
    }
    fn area_effects(&mut self, player: i32) {
        self.c.civh_recompute_area_effects(player);
        self.c.civh_show_selection_areas(player);
    }
    fn research(&mut self, player: i32, tech: i64) {
        self.c.civh_research(player, tech);
    }
    fn researched(&mut self, player: i32, tech: i64) -> Option<bool> {
        let node = self.c.civh_node(player, tech);
        (node != 0).then(|| self.c.civh_node_researched(node))
    }
    fn research_node(&mut self, player: i32, tech: i64) {
        let node = self.c.civh_node(player, tech);
        if node != 0 {
            self.c.civh_node_research(node);
        }
    }
    fn load_sound(&mut self, player: i32, id: i64) {
        let sound = self.c.civh_sound(id);
        if sound != 0 {
            self.c.civh_sound_load(sound);
            self.c.civh_add_sound(player, sound);
        }
    }
    fn load_effect(&mut self, player: i32, id: i64) {
        let effect = self.c.civh_load_effect(id);
        if effect != 0 {
            self.c.civh_add_effect(player, effect);
        }
    }
    fn pulse_sight(&mut self, player: i32, unit: i64, radius: f32) {
        self.c.civh_pulse_sight(player, radius, unit);
    }
    fn mining_limit(&mut self, player: i32, value: i32) {
        self.records.player(self.c.civc_player(i64::from(player)), |_, fields| fields.mMiningLimit = value);
    }
    fn camouflage(&mut self, player: i32) {
        self.c.civh_camouflage(player);
    }
    fn allow_tech(&mut self, player: i32, tech: i64, allow: bool) {
        let node = self.c.civh_node(player, tech);
        if node != 0 {
            self.c.civh_node_set_allowed(node, allow);
            if !allow {
                self.c.civh_node_set_obsolete(node);
            }
        }
    }
}

/// `FillCivilizationList` of the eras' name ids and the premade civilizations' era and name ids: the list `list`
/// emptied, then per era with a name its header line (`<era>/0/Category`) and a line per civilization of that era
/// with a name (`<era>/<name>/ / / / / `) (the list's ops through `h`: a model-backed screen's list,
/// `civ_list_state::OwnList`; its line 0 selected by the caller when it takes tabs).
pub(crate) fn fill_civilization_list_of<H: CbHost>(h: &mut H, list: usize, eras: &[i32], civilizations: &[(i32, i32)]) {
    use crate::screens::civ_whole::{Cb, EE_SCREENS_CBW_L_DELETE_ALL};
    h.v(EE_SCREENS_CBW_L_DELETE_ALL, list, 0, 0, 0);
    for &era in eras {
        let (error, category) = h.string(era as i64);
        if error != 0 {
            continue;
        }
        let mut header = category.clone();
        header.extend_from_slice(b"/0/Category");
        crate::screens::civ_list::add_line(h, list, &header);
        for &(_, name_id) in civilizations.iter().filter(|&&(e, _)| e == era) {
            let (error, name) = h.string(name_id as i64);
            if error != 0 {
                continue;
            }
            let mut line = category.clone();
            line.push(b'/');
            line.extend_from_slice(&name);
            line.extend_from_slice(b"/ / / / / ");
            crate::screens::civ_list::add_line(h, list, &line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[derive(Default)]
    struct TestRecords {
        saved: EeUnitsPlayerSaved,
        fields: EeUnitsPlayerFields,
    }

    impl Records for TestRecords {
        fn player(&mut self, handle: usize, visit: impl FnOnce(&mut EeUnitsPlayerSaved, &mut EeUnitsPlayerFields)) {
            assert_eq!(handle, 9);
            visit(&mut self.saved, &mut self.fields);
        }
    }

    #[test]
    fn the_sight_walks_the_units_of_the_type() {
        let mut fake = Fake::default();
        fake.answer("civh_first_unit", &[10]).answer("civh_next_unit", &[11, 0]).answer("civh_unit_type", &[7, 8]);
        Host::new(&mut fake).sight(2, 7, true);
        assert_eq!(
            fake.calls(),
            "civh_first_unit(2)\ncivh_unit_type(10)\ncivh_sight_on(10)\ncivh_next_unit(10)\ncivh_unit_type(11)\n\
             civh_next_unit(11)"
        );
    }

    #[test]
    fn the_nodes_answers_and_the_allowed_tech() {
        let mut fake = Fake::default();
        assert_eq!(Host::new(&mut fake).researched(2, 7), None);
        fake.answer("civh_node", &[40]);
        Host::new(&mut fake).allow_tech(2, 7, false);
        assert!(fake
            .calls()
            .ends_with("civh_node(2, 7)\ncivh_node_set_allowed(40, false)\ncivh_node_set_obsolete(40)"));
    }

    #[test]
    fn a_missing_player_does_not_project_any_records() {
        let mut fake = Fake::default();
        assert_eq!(Host::new(&mut fake).share_bonus(2), 0);
        assert_eq!(fake.calls(), "civc_player(2)");
    }

    #[test]
    fn a_mining_limit_changes_only_the_live_player_field() {
        let mut records = TestRecords::default();
        records.saved.mHighGroundBonus = 3.5;
        let mut fake = Fake::default();
        fake.answer("civc_player", &[9]);
        let mut h = Host { c: &mut fake, records };
        h.mining_limit(2, 12);
        assert_eq!(h.records.fields.mMiningLimit, 12);
        assert_eq!(h.records.saved.mHighGroundBonus, 3.5);
        assert_eq!(fake.calls(), "civc_player(2)");
    }

    #[test]
    fn a_share_bonus_read_and_high_ground_write_are_independent() {
        let mut records = TestRecords::default();
        records.fields.mShareBonus = 3;
        let mut fake = Fake::default();
        fake.answer("civc_player", &[9, 9]);
        let mut h = Host { c: &mut fake, records };
        assert_eq!(h.share_bonus(2), 3);
        h.set_high_ground(2, 1.5);
        assert_eq!(h.records.saved.mHighGroundBonus, 1.5);
        assert_eq!(h.records.fields.mShareBonus, 3);
    }
}
