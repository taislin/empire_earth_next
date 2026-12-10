//! `EEPlayer::Load`'s and `Save`'s member objects (the player/tech lane, round 11: were `EEPlayerSaveOperation`'s
//! cases in EEPlayer.cpp): the statistics (`mSavedGroups`: the name, then the series), the air traffic, the active
//! and hot-key groups, the civilization, the civilization file's name, the event list and a patrol group's load, each
//! a call of its Rust body over the saved game's `FSFile` and its primitives (`EESavePrimitive`). Also the base
//! player's parts (`RTSPlayer::Load`/`Save`, rts_player_save.rs): the colour (the shade from it), the name, the
//! pending units and the units' save.

use std::ffi::c_void;

use crate::units::player_save::{
    EeUnitsPlayerSaveIo, SaveFile, EE_UNITS_PLAYER_SAVE_ACTIVE_LOAD, EE_UNITS_PLAYER_SAVE_ACTIVE_SAVE,
    EE_UNITS_PLAYER_SAVE_AIR_LOAD, EE_UNITS_PLAYER_SAVE_AIR_SAVE, EE_UNITS_PLAYER_SAVE_CIVFILE_LOAD,
    EE_UNITS_PLAYER_SAVE_CIVFILE_SAVE, EE_UNITS_PLAYER_SAVE_CIV_LOAD, EE_UNITS_PLAYER_SAVE_CIV_SAVE,
    EE_UNITS_PLAYER_SAVE_EVENTS_LOAD, EE_UNITS_PLAYER_SAVE_EVENTS_SAVE, EE_UNITS_PLAYER_SAVE_GROUP_LOAD,
    EE_UNITS_PLAYER_SAVE_GROUP_SAVE, EE_UNITS_PLAYER_SAVE_PATROL_SAVE, EE_UNITS_PLAYER_SAVE_RTS_LOAD,
    EE_UNITS_PLAYER_SAVE_RTS_SAVE, EE_UNITS_PLAYER_SAVE_SAVED_GROUPS_LOAD, EE_UNITS_PLAYER_SAVE_SAVED_GROUPS_SAVE,
};
use crate::units::rts_player_save::{
    ee_units_rts_player_load, ee_units_rts_player_save, EE_UNITS_RTS_PLAYER_SAVE_ADD_PENDING,
    EE_UNITS_RTS_PLAYER_SAVE_COLOR_LOAD, EE_UNITS_RTS_PLAYER_SAVE_COLOR_SAVE, EE_UNITS_RTS_PLAYER_SAVE_LOAD_UNIT,
    EE_UNITS_RTS_PLAYER_SAVE_NAME_LOAD, EE_UNITS_RTS_PLAYER_SAVE_NAME_SAVE, EE_UNITS_RTS_PLAYER_SAVE_SAVE_UNITS,
    EE_UNITS_RTS_PLAYER_SAVE_SHADE,
};

/// cbindgen:ignore
mod game_calls {

    // ee_game's and ee_render's bodies (resolved in the game's library: they are above ee_sim)
}

/// `EESaveFilePrimitive`: the file's primitives over the C++ `FSFile` in `file`.
pub fn file_primitive(file: crate::units::player_save::SaveCtx, op: i32, _: u32, io: &mut EeUnitsPlayerSaveIo) -> i32 {
    crate::units::save_prim::game::ee_units_save_primitive(file, op, io)
}

/// A unit's id (`GetUnitID()`: the air traffic's save).
fn unit_id(unit: *mut c_void) -> u32 {
    crate::units::player_lists::unit_id(unit as u64) as u32
}

/// `EEPlayerStatistics::Load` (`save` false) or `Save` of `s` / `stats` over `file`: the name, then the series and
/// the end time; the first error.
pub fn ee_units_statistics_file(
    s: &mut crate::units::player_stats::EeUnitsPlayerStatistics,
    stats: &mut crate::units::player_stats::EeUnitsPlayerStats,
    file: crate::units::player_save::SaveCtx,
    save: bool,
) -> i32 {
    let f = file.as_ptr();
    let mut cpp_file = ee_base::fs::CppFile(f);
    let r = if save { s.mName.save(&mut cpp_file) } else { s.mName.load(&mut cpp_file) };
    if r != 0 {
        r
    } else if save {
        crate::units::player_stats::save(stats, s.mEndTime, |op, io| file_primitive(file, op, 0, io))
    } else {
        crate::units::player_stats::load(stats, &mut s.mEndTime, |op, io| file_primitive(file, op, 0, io))
    }
}

/// The answer of `EEPlayerSaveOperation`'s member operation `op` of player `p` (None: another operation); `ctx` the
/// C++ save's context (`EEPlayerSaveContext`: a unit's load, `EEPlayerUnitOperation`, takes it).
pub fn answer(
    op: i32,
    p: u64,
    index: u32,
    io: &mut EeUnitsPlayerSaveIo,
    ctx: crate::units::player_save::SaveCtx,
    file: SaveFile,
) -> Option<i32> {
    let (f, major, minor) = (file.file as *mut c_void, file.major, file.minor);
    if p == 0 || f.is_null() {
        return None;
    }
    let save = matches!(
        op,
        EE_UNITS_PLAYER_SAVE_SAVED_GROUPS_SAVE
            | EE_UNITS_PLAYER_SAVE_AIR_SAVE
            | EE_UNITS_PLAYER_SAVE_ACTIVE_SAVE
            | EE_UNITS_PLAYER_SAVE_GROUP_SAVE
            | EE_UNITS_PLAYER_SAVE_CIVFILE_SAVE
            | EE_UNITS_PLAYER_SAVE_EVENTS_SAVE
    );
    if matches!(op, EE_UNITS_PLAYER_SAVE_AIR_LOAD | EE_UNITS_PLAYER_SAVE_AIR_SAVE) {
        let atc_id = crate::units::player::with_player(p, |pl| pl.objects.mAirTraffic[index as usize])??;
        return Some(if op == EE_UNITS_PLAYER_SAVE_AIR_LOAD {
            let mut loaded = crate::units::atc::EeUnitsAtc::default();
            let rc = crate::units::atc_save::ee_units_atc_load(&mut loaded, f, file_primitive);
            crate::units::atc::AtcRef::new(atc_id).with(|atc| *atc = loaded);
            rc
        } else {
            let snapshot = crate::units::atc::with_atc(atc_id, Clone::clone)?;
            crate::units::atc_save::ee_units_atc_save(&snapshot, f, file_primitive, unit_id)
        });
    }
    if matches!(op, EE_UNITS_PLAYER_SAVE_RTS_LOAD | EE_UNITS_PLAYER_SAVE_RTS_SAVE) {
        if op == EE_UNITS_PLAYER_SAVE_RTS_LOAD {
            ee_units_rts_player_load(ctx.as_ptr(), crate::host::game().EEPlayerUnitOperation, p, (major, minor), f);
        } else {
            ee_units_rts_player_save(ctx.as_ptr(), crate::host::game().EEPlayerUnitOperation, p, (major, minor), f);
        }
        return Some(0);
    }
    // the groups' and patrol groups' files: their bodies reach their units and groups through the World, so they run
    // outside the player's borrow (on the group read from it first)
    match op {
        EE_UNITS_PLAYER_SAVE_ACTIVE_LOAD | EE_UNITS_PLAYER_SAVE_ACTIVE_SAVE => {
            let g = crate::units::player::with_player(p, |pl| pl.objects.mActiveGroup.cast())?;
            return Some(crate::units::group_host::ee_units_group_file(g, save, f, file_primitive));
        }
        EE_UNITS_PLAYER_SAVE_GROUP_LOAD | EE_UNITS_PLAYER_SAVE_GROUP_SAVE => {
            let g = crate::units::player::with_player(p, |pl| pl.objects.mGroups[index as usize].cast())?;
            return Some(crate::units::group_host::ee_units_group_file(g, save, f, file_primitive));
        }
        crate::units::player_save_split::EE_UNITS_PLAYER_SAVE_X_PATROL_LOAD => {
            return Some(crate::units::patrol_group::game_load(io.i as u64, major, minor, f as usize as u64));
        }
        EE_UNITS_PLAYER_SAVE_PATROL_SAVE => {
            return Some(crate::units::patrol_group::game_save(io.i as u64, major, minor, f as usize as u64));
        }
        _ => {}
    }
    crate::units::player::with_player_mut(p, |pl| {
        Some(match op {
            // the statistics' result is not checked (the original's `mSavedGroups.Load(...)` statement)
            EE_UNITS_PLAYER_SAVE_SAVED_GROUPS_LOAD | EE_UNITS_PLAYER_SAVE_SAVED_GROUPS_SAVE => {
                ee_units_statistics_file(
                    &mut pl.statistics,
                    &mut pl.stats_store,
                    crate::units::player_save::SaveCtx::from_ptr(f),
                    save,
                );
                0
            }
            #[allow(clippy::unnecessary_cast)]
            EE_UNITS_PLAYER_SAVE_CIV_LOAD => (crate::host::game().ee_gamecpp_civ_load)(
                std::ptr::from_mut(&mut pl.civilization).cast(),
                major as u32,
                minor as u32,
                f,
            ) as i32,
            #[allow(clippy::unnecessary_cast)]
            EE_UNITS_PLAYER_SAVE_CIV_SAVE => {
                (crate::host::game().ee_gamecpp_civ_save)(std::ptr::from_mut(&mut pl.civilization).cast(), f) as i32
            }
            EE_UNITS_PLAYER_SAVE_CIVFILE_LOAD => pl
                .names
                .mCivilizationFile
                .with_record_mut(|rec| ee_base::ustring::ustring_load(rec, &mut ee_base::fs::CppFile(f)))
                .unwrap_or(0),
            EE_UNITS_PLAYER_SAVE_CIVFILE_SAVE => pl
                .names
                .mCivilizationFile
                .with_record(|rec| ee_base::ustring::ustring_save(rec, &mut ee_base::fs::CppFile(f)))
                .unwrap_or(0),
            EE_UNITS_PLAYER_SAVE_EVENTS_LOAD | EE_UNITS_PLAYER_SAVE_EVENTS_SAVE => {
                crate::units::player_events::ee_units_events_file(&mut pl.events, f, file_primitive, save)
            }
            _ => return None,
        })
    })
    .flatten()
}

/// The answer of `RTSPlayer::Load`'s or `Save`'s part `op` (rts_player_save.rs) of player `p` over `file` (None: a
/// unit's load, the C++'s).
///
/// # Safety
/// `p` is the live player being loaded or saved; `file` its saved game's open file.
pub fn rts_answer(op: i32, p: u64, io: &mut EeUnitsPlayerSaveIo, file: SaveFile) -> Option<i32> {
    let (f, pv) = (file.file as *mut c_void, p as usize as *mut c_void);
    if op == EE_UNITS_RTS_PLAYER_SAVE_ADD_PENDING {
        (crate::host::game().ee_rts_eeplayer_add_pending_units)(pv, true, false);
        return Some(0);
    }
    // the units' save, a unit's load and the file's primitives outside the player's borrow (the units' save reads
    // the units through the World)
    match op {
        #[allow(clippy::unnecessary_cast)]
        EE_UNITS_RTS_PLAYER_SAVE_SAVE_UNITS => {
            return Some(
                (crate::host::game().ee_rts_player_save_units)(pv, file.major as u32, file.minor as u32, f) as i32
            );
        }
        EE_UNITS_RTS_PLAYER_SAVE_LOAD_UNIT => return None,
        EE_UNITS_RTS_PLAYER_SAVE_COLOR_LOAD
        | EE_UNITS_RTS_PLAYER_SAVE_COLOR_SAVE
        | EE_UNITS_RTS_PLAYER_SAVE_SHADE
        | EE_UNITS_RTS_PLAYER_SAVE_NAME_LOAD
        | EE_UNITS_RTS_PLAYER_SAVE_NAME_SAVE => {}
        _ => {
            return Some(crate::units::save_prim::game::ee_units_save_primitive(
                crate::units::player_save::SaveCtx::from_ptr(f),
                op,
                io,
            ))
        }
    }
    crate::units::player::with_player_mut(p, |pl| {
        Some(match op {
            EE_UNITS_RTS_PLAYER_SAVE_COLOR_LOAD => {
                let mut rgb = [pl.objects.mColor.red, pl.objects.mColor.green, pl.objects.mColor.blue];
                let r = ee_data::value_codecs::color_load(&mut rgb, ee_base::fs::CppFile(f));
                pl.objects.mColor.red = rgb[0];
                pl.objects.mColor.green = rgb[1];
                pl.objects.mColor.blue = rgb[2];
                r
            }
            EE_UNITS_RTS_PLAYER_SAVE_COLOR_SAVE => {
                let rgb = [pl.objects.mColor.red, pl.objects.mColor.green, pl.objects.mColor.blue];
                ee_data::value_codecs::color_save(&rgb, ee_base::fs::CppFile(f))
            }
            EE_UNITS_RTS_PLAYER_SAVE_SHADE => {
                let c = pl.objects.mColor;
                pl.objects.mShadeColor.red = c.red * 0.6;
                pl.objects.mShadeColor.green = c.green * 0.6;
                pl.objects.mShadeColor.blue = c.blue * 0.6;
                0
            }
            EE_UNITS_RTS_PLAYER_SAVE_NAME_LOAD => pl.names.mName.load(&mut ee_base::fs::CppFile(f)),
            EE_UNITS_RTS_PLAYER_SAVE_NAME_SAVE => pl.names.mName.save(&mut ee_base::fs::CppFile(f)),
            _ => return None,
        })
    })
    .flatten()
}
