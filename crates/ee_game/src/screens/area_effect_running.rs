//! `EEAEManager.cpp`'s template load and the area effects' running state in Rust over one-statement shims (UI lane
//! round 11): `Load` (the area-effect file's records into templates), `EEAESaveRunningState` (per unit its own
//! effects' location and morale count and the effects acting on it, then the active list, each effect as its owner
//! unit and index: `ee_sim::tech::area_effect_save`'s record) and `EEAELoadRunningState`'s fix-up after the load
//! (the same put back; the lost references counted).

use ee_sim::tech::area_effect::EE_AREA_EFFECT_MORALE_FROM_BUILDINGS;
use ee_sim::tech::area_effect_save::*;
use ee_sim::tech::calamity_record::EeCalamityIoFfi;

use crate::screens::game_cpp::{Cpp, EeScreensShimULongOut};

/// The effect's record (`EEAreaEffect`'s `EeAreaEffectFields`), read and written in place.
fn fields<'a, C: Cpp + ?Sized>(c: &mut C, effect: usize) -> &'a mut ee_sim::tech::area_effect::EeAreaEffectFields {
    // SAFETY: a live effect's record
    unsafe { &mut *(c.ae_fields(effect) as *mut ee_sim::tech::area_effect::EeAreaEffectFields) }
}

/// `EEAEManager::Load(file)` on the manager: the record count, then each record (an empty slot for an id of 0; 3
/// when a template fails to initialize, as the original, until the next read's result).
pub(crate) fn load_templates<C: Cpp + ?Sized>(c: &mut C, manager: usize, file: usize) -> i32 {
    let mut count: u32 = 0;
    c.aes_file_open(file);
    let mut result = c.aes_file_read_count(file, EeScreensShimULongOut::of(&mut count));
    if result == 0 {
        for _ in 0..count {
            c.aes_data_clear();
            result = c.aes_data_read(file);
            let template = if c.aes_data_id() > 0 {
                let template = c.aes_template_new();
                if !c.aes_template_init(template) {
                    c.aes_template_error();
                    result = 3;
                }
                template
            } else {
                0
            };
            c.aes_templates_push(manager, template);
        }
    }
    c.aes_file_close(file);
    result
}

/// An effect as its owner unit's id and its (last) index in the owner's own list; `(-1, -1)` without an owner.
fn reference<C: Cpp + ?Sized>(c: &mut C, effect: usize) -> EeAreaEffectSavedRef {
    let owner = c.aeh_owner(effect);
    if owner == 0 {
        return EeAreaEffectSavedRef { mOwner: u32::MAX, mIndex: -1 };
    }
    let mut r = EeAreaEffectSavedRef { mOwner: c.aes_unit_id(owner) as u32, mIndex: -1 };
    let own = c.aes_own_count(owner);
    for i in 0..own {
        if c.aes_own_at(owner, i) == effect {
            r.mIndex = i as i32;
        }
    }
    r
}

/// The complex unit of the unit with the id (0 without one).
fn complex_unit<C: Cpp + ?Sized>(c: &mut C, id: u64) -> usize {
    let unit = c.aes_world_unit(id);
    if unit != 0 {
        c.aes_unit_complex(unit)
    } else {
        0
    }
}

/// The effect a saved reference names (0 when its owner or index is gone).
fn effect_of<C: Cpp + ?Sized>(c: &mut C, r: EeAreaEffectSavedRef) -> usize {
    if r.mIndex < 0 {
        return 0;
    }
    let owner = complex_unit(c, r.mOwner as u64);
    if owner == 0 || r.mIndex as usize >= c.aes_own_count(owner) {
        return 0;
    }
    c.aes_own_at(owner, r.mIndex as usize)
}

/// `EEAESaveRunningState`: the record built from the players' units and the active list, written through `io`.
pub(crate) fn save<C: Cpp + ?Sized>(c: &mut C, io: EeCalamityIoFfi) {
    let mut state = EeAreaEffectRunning::default();
    let players = c.cbh_num_players();
    for p in 1..players {
        if c.aeh_player(p as i32) == 0 {
            continue;
        }
        let mut unit = c.civh_first_unit(p as i32);
        while unit != 0 {
            let u = c.aes_unit_complex(unit);
            if u != 0 && !(c.aes_own_count(u) == 0 && c.aes_affecting_count(u) == 0) {
                state.add_unit(c.aes_unit_id(u) as u32);
                for i in 0..c.aes_own_count(u) {
                    let e = c.aes_own_at(u, i);
                    let f = fields(c, e);
                    let morale = f.mKind == EE_AREA_EFFECT_MORALE_FROM_BUILDINGS;
                    let (dirty, count) = (f.mDirty, f.mCount);
                    let own = EeAreaEffectSavedOwn {
                        mX: c.aes_effect_x(e),
                        mY: c.aes_effect_y(e),
                        mIsMorale: morale,
                        mDirty: morale && dirty,
                        mCount: if morale { count } else { 0 },
                    };
                    state.add_own(own);
                }
                for i in 0..c.aes_affecting_count(u) {
                    let e = c.aes_affecting_at(u, i);
                    let r = reference(c, e);
                    state.add_affecting(r);
                }
            }
            unit = c.civh_next_unit(unit);
        }
    }
    let manager = c.aem_manager();
    for i in 0..c.aem_effects_count(manager) {
        let e = c.aem_effects_at(manager, i);
        let r = reference(c, e);
        state.add_active(r);
    }
    // SAFETY: the caller's I/O
    state.save_to(io);
}

#[cfg_attr(test, allow(dead_code))]
/// `EEAELoadRunningState`: the record read through `io`; when read, its fix-up registered for the loaded game's
/// first tick (the record, boxed, owned by it). The read's result.
pub(crate) fn load<C: Cpp + ?Sized>(c: &mut C, io: EeCalamityIoFfi) -> i32 {
    // SAFETY: the caller's I/O
    match EeAreaEffectRunning::load_from(io) {
        Ok(state) => {
            c.aes_after_load(Box::into_raw(Box::new(state)) as usize);
            0
        }
        Err(result) => result,
    }
}

/// The fix-up after a load: each saved unit's own effects' location and morale count (when the unit and its count
/// of effects are the saved ones), then the effects acting on each unit, then the active list, in their saved
/// order; the lost references logged.
pub(crate) fn restore<C: Cpp + ?Sized>(c: &mut C, s: &EeAreaEffectRunning) {
    let mut lost: u64 = 0;
    for saved_unit in &s.units {
        let unit = complex_unit(c, saved_unit.id as u64);
        if unit == 0 || c.aes_own_count(unit) != saved_unit.own.len() {
            lost += 1;
            continue;
        }
        for (i, saved) in saved_unit.own.iter().enumerate() {
            let effect = c.aes_own_at(unit, i);
            c.aes_set_x(effect, saved.mX);
            c.aes_set_y(effect, saved.mY);
            let f = fields(c, effect);
            if f.mKind == EE_AREA_EFFECT_MORALE_FROM_BUILDINGS && saved.mIsMorale {
                f.mDirty = saved.mDirty;
                f.mCount = saved.mCount;
            }
        }
    }
    // the effects acting on each unit (every list is empty after a load), in their saved order
    for saved_unit in &s.units {
        let unit = complex_unit(c, saved_unit.id as u64);
        if unit == 0 {
            continue;
        }
        c.aes_affecting_clear(unit);
        for &r in &saved_unit.affecting {
            let effect = effect_of(c, r);
            if effect != 0 {
                c.aem_affecting_add(unit, effect);
            } else {
                lost += 1;
            }
        }
    }
    c.aes_clear_effects();
    for &r in &s.active {
        let effect = effect_of(c, r);
        if effect != 0 {
            c.aes_add_active(effect);
        } else {
            lost += 1;
        }
    }
    if lost != 0 {
        c.aes_debug_lost(lost);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn the_templates_keep_an_empty_slot_for_id_0_and_3_for_a_bad_one() {
        let mut fake = Fake::default();
        fake.out("aes_file_read_count", 2).answer("aes_data_id", &[0, 4]).answer("aes_template_new", &[70]);
        assert_eq!(load_templates(&mut fake, 1, 9), 3);
        assert!(fake.calls().ends_with(
            "aes_template_new()\naes_template_init(70)\naes_template_error()\naes_templates_push(1, 70)\n\
             aes_file_close(9)"
        ));
        assert!(fake.calls().contains("aes_templates_push(1, 0)"));
    }

    #[test]
    fn a_reference_is_the_owners_id_and_last_index() {
        let mut fake = Fake::default();
        fake.answer("aeh_owner", &[5]).answer("aes_unit_id", &[77]).answer("aes_own_count", &[3]);
        fake.answer("aes_own_at", &[40, 41, 40]);
        let r = reference(&mut fake, 40);
        assert_eq!((r.mOwner, r.mIndex), (77, 2));
        let mut fake = Fake::default();
        let r = reference(&mut fake, 40);
        assert_eq!((r.mOwner, r.mIndex), (u32::MAX, -1));
    }

    #[test]
    fn a_reference_to_a_gone_owner_or_index_is_none() {
        let mut fake = Fake::default();
        assert_eq!(effect_of(&mut fake, EeAreaEffectSavedRef { mOwner: 1, mIndex: -1 }), 0);
        assert_eq!(fake.calls(), "");
        fake.answer("aes_world_unit", &[3]).answer("aes_unit_complex", &[4]).answer("aes_own_count", &[1]);
        assert_eq!(effect_of(&mut fake, EeAreaEffectSavedRef { mOwner: 1, mIndex: 1 }), 0);
    }

    /// A byte buffer behind the calamities' I/O ops (each value as 4 bytes; a bool as 1).
    struct Buf {
        bytes: Vec<u8>,
        at: usize,
    }

    #[allow(clippy::unnecessary_cast)]
    unsafe extern "C" fn buf_io(ctx: *mut core::ffi::c_void, op: u32, value: *mut core::ffi::c_void) -> i32 {
        use ee_sim::tech::calamity_record::*;
        // SAFETY: the test's buffer and the record's value
        let b = unsafe { &mut *(ctx as *mut Buf) };
        let mut take = |n: usize| -> Option<Vec<u8>> {
            let v = b.bytes.get(b.at..b.at + n)?.to_vec();
            b.at += n;
            Some(v)
        };
        unsafe {
            match op {
                EE_CALAMITY_IO_WRITE_ULONG => b.bytes.extend_from_slice(&(*(value as *const u32) as u32).to_le_bytes()),
                EE_CALAMITY_IO_WRITE_LONG => b.bytes.extend_from_slice(&(*(value as *const i32) as i32).to_le_bytes()),
                EE_CALAMITY_IO_WRITE_FLOAT => b.bytes.extend_from_slice(&(*(value as *const f32)).to_le_bytes()),
                EE_CALAMITY_IO_WRITE_BOOL => b.bytes.push(*(value as *const bool) as u8),
                EE_CALAMITY_IO_READ_ULONG => match take(4) {
                    Some(v) => *(value as *mut u32) = u32::from_le_bytes([v[0], v[1], v[2], v[3]]) as u32,
                    None => return 1,
                },
                EE_CALAMITY_IO_READ_LONG => match take(4) {
                    Some(v) => *(value as *mut i32) = i32::from_le_bytes([v[0], v[1], v[2], v[3]]) as i32,
                    None => return 1,
                },
                EE_CALAMITY_IO_READ_FLOAT => match take(4) {
                    Some(v) => *(value as *mut f32) = f32::from_le_bytes([v[0], v[1], v[2], v[3]]),
                    None => return 1,
                },
                EE_CALAMITY_IO_READ_BOOL => match take(1) {
                    Some(v) => *(value as *mut bool) = v[0] != 0,
                    None => return 1,
                },
                _ => return 1,
            }
        }
        0
    }

    #[test]
    fn the_save_and_restore_round_trip_a_units_effects() {
        // the save: one player, one unit with one morale effect acting on itself, active too
        let mut fake = Fake::default();
        fake.answer("cbh_num_players", &[2]).answer("aeh_player", &[100]).answer("civh_first_unit", &[10]);
        fake.answer("aes_unit_complex", &[11]).answer("aes_own_count", &[1; 6]).answer("aes_own_at", &[50; 4]);
        let mut effect = ee_sim::tech::area_effect::EeAreaEffectFields {
            mKind: EE_AREA_EFFECT_MORALE_FROM_BUILDINGS,
            mCount: 4,
            mDirty: true,
            ..Default::default()
        };
        let e = &mut effect as *mut _ as i64;
        fake.answer("ae_fields", &[e]);
        fake.answer("aes_effect_x", &[2]).answer("aes_effect_y", &[3]);
        fake.answer("aes_affecting_count", &[1, 1]).answer("aes_affecting_at", &[50]);
        fake.answer("aeh_owner", &[11, 11]).answer("aes_unit_id", &[77; 3]).answer("aem_manager", &[9]);
        fake.answer("aem_effects_count", &[1]).answer("aem_effects_at", &[50]);
        let mut buf = Buf { bytes: Vec::new(), at: 0 };
        let io = EeCalamityIoFfi { ctx: &mut buf as *mut Buf as *mut core::ffi::c_void, call: Some(buf_io) };
        save(&mut fake, io);
        assert!(!buf.bytes.is_empty());
        // the load registers the fix-up; the fix-up puts the effect back
        let mut fake = Fake::default();
        fake.answer("aes_after_load", &[0]);
        let io = EeCalamityIoFfi { ctx: &mut buf as *mut Buf as *mut core::ffi::c_void, call: Some(buf_io) };
        // SAFETY: the buffer's I/O
        let state = { EeAreaEffectRunning::load_from(io) }.expect("the saved state");
        fake.answer("aes_world_unit", &[10; 4]).answer("aes_unit_complex", &[11; 4]).answer("aes_own_count", &[1; 3]);
        let mut loaded = ee_sim::tech::area_effect::EeAreaEffectFields {
            mKind: EE_AREA_EFFECT_MORALE_FROM_BUILDINGS,
            ..Default::default()
        };
        fake.answer("aes_own_at", &[50; 3]).answer("ae_fields", &[&mut loaded as *mut _ as i64]);
        restore(&mut fake, &state);
        let calls = fake.calls();
        assert!(calls.contains("aes_set_x(50, 2.0)\naes_set_y(50, 3.0)\nae_fields(50)"));
        assert_eq!((loaded.mDirty, loaded.mCount), (true, 4));
        assert!(calls.contains("aes_affecting_clear(11)"));
        assert!(calls.contains("aem_affecting_add(11, 50)"));
        assert!(calls.ends_with("aes_clear_effects()\naes_world_unit(77)\naes_unit_complex(10)\naes_own_count(11)\naes_own_at(11, 0)\naes_add_active(50)"));
    }
}
