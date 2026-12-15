//! TEST ONLY: the civilization builder lane's records of the simulation capture (`ee/EECivCapture.h`;
//! tools/sim_capture.py, every profile; was `EECivCapture.cpp`'s bodies, UI lane round 12) in Rust over the
//! one-statement shims of that unit. With `EE_SIM_CAPTURE` set:
//!   CVMG  once, at the first ApplyUpgrade: the manager's and the powers' data and every query over it
//!         (`CivilizationFiles::manager`), then each premade civilization's file loaded and matched (and matched
//!         again with an upgrade added), then a match of no file
//!   CVAP  around one `ApplyUpgrade`: the upgrade, the player, the player's fields the levels change and every class
//!         upgrade of the category's unit set, before and after; a power level adds the player's loaded media count,
//!         `HasPower` of every power, its tech tree and each node's flags
//!   CVLD  after one `EELoadCivilization`: the name, the directory (1 for the user's), the result, the name read,
//!         the upgrades
//!   CVAF  after one `EEApplyCivilizationFile`: the name, the player's fields, the result, its civilization after

use crate::screens::game_cpp::{Cpp, EeScreensShimOut};
use ee_sim::tech::capture_rec::{civilization_fields, civilization_upgrades, CivilizationFiles, UpgradePhase};

const LEVEL_MASK: u32 = 0xffff;
/// A record's payload.
#[derive(Default)]
pub(crate) struct Record(pub Vec<u8>);

impl Record {
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i64) {
        self.0.extend_from_slice(&(v as i32).to_le_bytes());
    }
    /// A text: its length, its bytes.
    fn text(&mut self, bytes: &[u8]) {
        self.u32(bytes.len() as u32);
        self.0.extend_from_slice(bytes);
    }
    fn upgrades(&mut self, list: &[u32]) {
        self.u32(list.len() as u32);
        for &u in list {
            self.u32(u);
        }
    }
}

/// The player of index `index` (0 for none: outside 0..17).
fn player_of<C: Cpp + ?Sized>(c: &mut C, index: i32) -> usize {
    if (0..17).contains(&index) {
        c.civc_player(index as i64)
    } else {
        0
    }
}

/// The NUL-terminated name read last and its character count.
fn loaded_name<C: Cpp + ?Sized>(c: &mut C) -> (Vec<u8>, u32) {
    let mut name = Vec::new();
    c.civc_name(EeScreensShimOut::of(&mut name));
    name.push(0);
    (name, c.civc_name_length())
}

/// CVMG. File loads may produce their own records before this one.
fn manager<C: Cpp + ?Sized>(c: &mut C, capture: &CivilizationFiles) {
    let Some((head, civs)) = capture.manager() else { return };
    let mut r = Record(head);
    for civ in &civs {
        let file = ee_sim::tech::civ::c_bytes(&civ.mFileName);
        c.civc_name_clear();
        let mut list = Vec::new();
        let out_name = c.civc_name_at();
        r.i32(crate::screens::civ_load::load_civilization(c, capture, &file, false, out_name, &mut list) as i64);
        let (name, characters) = loaded_name(c);
        let (m, id) = capture.tables().match_file(&file, &name, characters, &list);
        r.u32(m as u32);
        r.i32(id as i64);
        list.push(1);
        let (m, id) = capture.tables().match_file(&file, &name, characters, &list);
        r.u32(m as u32);
        r.i32(id as i64);
    }
    let (m, id) = capture.tables().match_file(b"no such file", b"x\0", 1, &[]);
    r.u32(m as u32);
    r.i32(id as i64);
    capture.commit(b"CVMG", &r.0);
}

/// CVAP's state between `ApplyUpgrade`'s two halves.
pub(crate) struct Apply<'a> {
    upgrade: u32,
    player: i32,
    types: &'a [u32],
    record: Record,
}

pub(crate) fn apply_begin<'a, C: Cpp + ?Sized>(
    c: &mut C,
    upgrade: u32,
    player: i32,
    plan: &'a ee_sim::tech::civ::UpgradePlan,
) -> Option<Apply<'a>> {
    manager(c, plan.capture.as_ref()?);
    Some(before(c, upgrade, player, plan.unit_types()))
}

#[track_caller]
fn inspect_world<R>(f: impl FnOnce(&ee_sim::World) -> R) -> R {
    let caller = std::panic::Location::caller();
    crate::sim_world::WorldScope::with_current(|scope| {
        scope.owner.expect("live civilization capture world").inspect(caller, f)
    })
}

fn before<'a, C: Cpp + ?Sized>(c: &mut C, upgrade: u32, player: i32, types: &'a [u32]) -> Apply<'a> {
    let mut record = Record::default();
    record.u32(upgrade);
    record.i32(player.into());
    let p = player_of(c, player);
    let types = if p == 0 { &[] } else { types };
    if p == 0 {
        record.i32(-1);
        record.u32(0);
    } else {
        record.0.extend(inspect_world(|world| civilization_upgrades(world, p, types, UpgradePhase::Before)).bytes());
    }
    Apply { upgrade, player, types, record }
}

/// CVAP's second half reads the updated player after all host calls finish.
pub(crate) fn apply_end<C: Cpp + ?Sized>(c: &mut C, mut a: Apply<'_>, result: bool) -> Vec<u8> {
    a.record.u32(result as u32);
    let p = player_of(c, a.player);
    if p == 0 {
        a.record.i32(-1);
        for _ in a.types {
            a.record.u32(0);
        }
    } else {
        let phase = if ee_sim::tech::civ::ee_tech_civ_is_power_level(a.upgrade & LEVEL_MASK) {
            UpgradePhase::AfterPower
        } else {
            UpgradePhase::After
        };
        a.record.0.extend(inspect_world(|world| civilization_upgrades(world, p, a.types, phase)).bytes());
    }
    a.record.0
}

/// CVLD after `EELoadCivilization(name, EEGetCivilizationDirectory(user))`.
pub(crate) fn load<C: Cpp + ?Sized>(
    c: &mut C,
    name: &[u8],
    user: bool,
    result: i32,
    civ_name: &[u8],
    upgrades: &[u32],
) -> Vec<u8> {
    let mut r = Record::default();
    r.text(name);
    r.u32(user as u32);
    if !user {
        let mut directory = Vec::new();
        c.civl_directory(false, EeScreensShimOut::of(&mut directory));
        r.text(&directory);
    }
    r.i32(result as i64);
    r.text(civ_name);
    r.upgrades(upgrades);
    r.0
}

/// CVAF after `EEApplyCivilizationFile(name, player)`.
pub(crate) fn apply_file(name: &[u8], player: usize, result: i32) -> Vec<u8> {
    let mut r = Record::default();
    r.text(name);
    let found = player != 0
        && inspect_world(|world| {
            let p = world.player_by_handle(player as u64)?;
            let (fields, upgrades_purchased) = civilization_fields(Some(p));
            r.0.extend(fields);
            r.i32(result.into());
            let civ = &p.civilization;
            r.upgrades(civ.mPurchasedUpgrades.as_slice());
            r.upgrades(civ.mDeferredUpgrades.as_slice());
            r.text(&civ.mName.bytes_vec());
            r.u32(civ.mAvailablePoints);
            r.u32(civ.mMaxPoints);
            r.u32(civ.mNoPointsAdded as u32 | (civ.mUnchanged as u32) << 1);
            r.u32(u32::from(upgrades_purchased));
            Some(())
        })
        .is_some();
    if !found {
        r.i32(-1);
        r.i32(result.into());
    }
    r.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn a_record_appends_little_endian() {
        let mut r = Record::default();
        r.i32(-1);
        r.u32(2);
        r.0.push(7);
        assert_eq!(r.0, vec![0xff, 0xff, 0xff, 0xff, 2, 0, 0, 0, 7]);
    }

    #[test]
    fn a_load_names_the_user_directory_by_a_flag() {
        let mut fake = Fake::default();
        fake.text("civl_directory", b"dir");
        let user = load(&mut fake, b"ab", true, 3, b"N", &[7]);
        assert_eq!(fake.calls(), "");
        let game = load(&mut fake, b"ab", false, 3, b"N", &[]);
        assert_eq!(user, [2, 0, 0, 0, b'a', b'b', 1, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0, b'N', 1, 0, 0, 0, 7, 0, 0, 0]);
        assert_eq!(game[6..17], [0, 0, 0, 0, 3, 0, 0, 0, b'd', b'i', b'r'][..]);
    }

    #[test]
    fn a_file_without_a_player_has_its_hook_record_only() {
        assert_eq!(apply_file(b"x", 0, -2), [1, 0, 0, 0, b'x', 0xff, 0xff, 0xff, 0xff, 0xfe, 0xff, 0xff, 0xff]);
    }

    #[test]
    fn the_apply_halves_of_a_player_outside_the_table() {
        let mut fake = Fake::default();
        let a = before(&mut fake, 0x10002, 20, &[2, 3]);
        let bytes = apply_end(&mut fake, a, true);
        assert_eq!(bytes, [2, 0, 1, 0, 20, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 1, 0, 0, 0, 255, 255, 255, 255]);
        assert!(!fake.calls().contains("civc_player("));
    }
}
