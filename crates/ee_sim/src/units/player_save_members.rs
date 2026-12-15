//! `EEPlayer::Load`'s and `Save`'s member objects (the player/tech lane, round 11: were `EEPlayerSaveOperation`'s
//! cases in EEPlayer.cpp): the statistics (`mSavedGroups`: the name, then the series), the air traffic, the active
//! and hot-key groups, the civilization, the civilization file's name, the event list and a patrol group's load, each
//! a call of its Rust body over the saved game's `FSFile` and its primitives (`EESavePrimitive`). Also the base
//! player's parts (`RTSPlayer::Load`/`Save`, rts_player_save.rs): the colour (the shade from it), the name, the
//! pending units and the units' save.

use std::ffi::c_void;

use crate::units::player_save::SaveFile;
use crate::units::rts_player_save::{ee_units_rts_player_load, ee_units_rts_player_save};

/// `EEPlayerStatistics::Load` (`save` false) or `Save` of `s` / `stats` over `file`: the name, then the series and
/// the end time; the first error.
pub fn ee_units_statistics_file(
    s: &mut crate::units::player_stats::EeUnitsPlayerStatistics,
    stats: &mut crate::units::player_stats::EeUnitsPlayerStats,
    mut file: crate::units::player_save::SaveCtx,
    save: bool,
) -> i32 {
    let f = file.as_ptr();
    let mut cpp_file = ee_base::fs::CppFile(f);
    let r = if save { s.mName.save(&mut cpp_file) } else { s.mName.load(&mut cpp_file) };
    if r != 0 {
        r
    } else if save {
        crate::units::player_stats::save(stats, s.mEndTime, &mut file)
    } else {
        crate::units::player_stats::load(stats, &mut s.mEndTime, &mut file)
    }
}

pub(super) enum Section {
    Air(u32),
    Rts,
    Active,
    Group(u32),
    Statistics,
    Civilization,
    CivilizationFile,
    Events,
}

/// Groups and air traffic may resolve other units. Release the player borrow before dispatch.
pub(super) fn transfer(
    owner: &dyn crate::world::game_hooks::GameWorld,
    p: u64,
    file: SaveFile,
    section: Section,
    save: bool,
) -> i32 {
    let (f, major, minor) = (file.file as *mut c_void, file.major, file.minor);
    if p == 0 || f.is_null() {
        return 0;
    }
    match section {
        Section::Air(index) => {
            if save {
                use super::player::PlayerQuery;
                owner
                    .inspect(|w| super::atc_save::AirTraffic(index as usize).read(w, p))
                    .save(&mut crate::units::player_save::SaveCtx(file.file))
            } else {
                let id = owner
                    .inspect(|w| w.player_by_handle(p).and_then(|pl| pl.objects.mAirTraffic[index as usize]))
                    .expect("player air traffic");
                let mut loaded = crate::units::atc::EeUnitsAtc::default();
                let rc = crate::units::atc_save::load(&mut loaded, &mut crate::units::player_save::SaveCtx(file.file));
                use super::player::PlayerMutation;
                owner.update(|w| super::atc::RestoreControl(id, loaded).apply_in(w));
                rc
            }
        }
        Section::Rts => {
            if save {
                ee_units_rts_player_save(owner, p, file);
            } else {
                ee_units_rts_player_load(owner, p, file);
            }
            0
        }
        Section::Active | Section::Group(_) => {
            let g = owner.inspect(|w| {
                let pl = w.player_by_handle(p).expect("group owner");
                if let Section::Group(i) = section {
                    pl.objects.mGroups[i as usize].cast()
                } else {
                    pl.objects.mActiveGroup.cast()
                }
            });
            crate::units::group_host::ee_units_group_file(g, save, f)
        }
        _ => owner.update(|w| {
            let Some(pl) = w.player_by_handle_mut(p) else { return 0 };
            match section {
                Section::Statistics => {
                    ee_units_statistics_file(
                        &mut pl.statistics,
                        &mut pl.stats_store,
                        crate::units::player_save::SaveCtx::from_ptr(f),
                        save,
                    );
                    0
                }
                Section::Civilization if save => pl.civilization.save(&mut ee_base::fs::CppFile(f)),
                Section::Civilization => pl.civilization.load(major, minor, &mut ee_base::fs::CppFile(f)),
                Section::CivilizationFile if save => pl.names.mCivilizationFile.save(&mut ee_base::fs::CppFile(f)),
                Section::CivilizationFile => pl.names.mCivilizationFile.load(&mut ee_base::fs::CppFile(f)),
                Section::Events => crate::units::player_events::ee_units_events_file(
                    &mut pl.events,
                    &mut crate::units::player_save::SaveCtx(file.file),
                    save,
                ),
                _ => unreachable!(),
            }
        }),
    }
}
