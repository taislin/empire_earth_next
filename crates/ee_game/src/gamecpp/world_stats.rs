//! EEWorld::RecordStatistics (game core round 10): the post-game history's fields, the players as ee_sim app
//! statistics.rs reads them, its scores, top-ups, order and play times, then the records filled. The C++ calls and
//! members are EEWorld.cpp's EECore10OpE3 cases (p: the world); the history and its records are stats_history.rs's.

use ee_sim::app::statistics_ffi::{
    record_world_statistics, EeAppStatsHost, EeAppStatsPlayer, EeAppStatsRecord, EeAppStatsWorld,
};

use ee_sim::units::player_stats::{
    EeUnitsStatsRecordTail, EE_UNITS_STATS_EDITOR, EE_UNITS_STATS_LOADING, EE_UNITS_STATS_SHUTDOWN,
};

use super::preferences::get_text;
use super::stats_history::{self, StatsRecord};
use super::{global_objects as gobj, P};

/// A HUD or trigger read before the player has a statistics record yields zero.
pub(crate) fn player_last(player: P, series: usize) -> u32 {
    if player == 0 {
        return 0;
    }
    let record = super::records::ref_of(ee_sim::units::player_objects::statistics_of(player as u64));
    let stats = record.mStats.as_ptr();
    if stats.is_null() {
        0
    } else {
        super::records::ref_of(stats).last(series)
    }
}

/// The record's name suffix (the C++'s `sprintf(" #%ld")`; none for 0).
pub fn world_stats_suffix(suffix: i32) -> String {
    if suffix != 0 {
        format!(" #{suffix}")
    } else {
        String::new()
    }
}

// the statistics' host calls (statistics.rs's host): the physics random draw, a player's statistics Set and resources
fn random(low: f32, high: f32) -> f32 {
    crate::gamecpp::gameops_direct::phys_random_range_f(0, &[], &[low, high]) as f32
}

fn set(slot: u32, series: i32, value: i32) {
    super::msg_direct::statistics_record(super::records::g_player(slot as usize), 0, series, value);
}

fn cap(slot: u32, resource: u32) -> i32 {
    // SAFETY: the world's player `slot`'s record
    super::records::saved(super::records::g_player(slot as usize)).mResourceCaps[resource as usize]
}

fn set_cap(slot: u32, resource: u32, value: i32) {
    super::records::pl_saved_mut(super::records::g_player(slot as usize)).mResourceCaps[resource as usize] = value;
}

/// `EEPlayerStatistics::Record`'s gate: a shutdown, a saved game loading, the scenario editor outside the game
/// screen.
fn record_flags(w: P) -> u32 {
    if ee_base::util::system::ee_util_shutdown_in_progress() {
        EE_UNITS_STATS_SHUTDOWN
    } else if crate::gamecpp::records::world(w).mLoadingSavedGame {
        EE_UNITS_STATS_LOADING
    } else if crate::screens::ui_objects::in_scenario_editor() && !crate::gamecpp::records::world(w).mGameScreenActive {
        EE_UNITS_STATS_EDITOR
    } else {
        0
    }
}

/// The record of the player in the world's slot `slot` (`mPlayers[slot]`), `o` its place's scores and flags.
fn record_of(w: P, o: &EeAppStatsRecord, history_end_time: i32) -> StatsRecord {
    let pl = crate::gamecpp::records::world_player(w, o.slot as usize);
    let statistics = ee_sim::units::player_objects::statistics_of(pl as u64);
    let st = super::records::ref_of(statistics);
    let (saved, color, series, statistics_end_time) = (
        *super::records::ref_of(crate::gamecpp::records::pl_saved(pl)),
        super::pcolor(pl),
        super::records::ref_of(st.mStats.as_ptr()).clone(),
        st.mEndTime,
    );
    let id = super::player_id(pl) as u32;
    let options = super::records::world_options_ptr(w);
    let mut name = crate::gamecpp::player_name(pl);
    name.extend_from_slice(world_stats_suffix(o.suffix).as_bytes());
    let mut resources = [0; 7];
    for r in 2..7 {
        resources[r] = saved.mResourceCaps[r] as u32;
    }
    StatsRecord {
        statistics: series,
        statistics_end_time,
        name,
        name_suffix: Vec::new(),
        tail: EeUnitsStatsRecordTail {
            color,
            result: saved.mGameResult as i32,
            // SAFETY: the options' slot of the player, its plain members
            team: if id > 0 { super::records::opt_player_mut(gobj::opt_slot(options, id as u32 - 1)).mTeam } else { 0 },
            end_time: if statistics_end_time != 0 { statistics_end_time } else { history_end_time as u32 },
            resources,
            score: o.score as u32,
            economy_score: o.economy_score as u32,
            epoch_score: o.epoch_score as u32,
            military_score: o.military_score as u32,
            tech_score: o.tech_score as u32,
            slot: super::message::prts(pl).mSlot,
            is_local: o.is_local,
            is_human: o.is_human,
        },
    }
}

/// EEWorld::RecordStatistics on `world`.
pub fn ee_gamecpp_world_record_statistics(world: P) {
    let w = world;
    let options = super::records::world_options_ptr(w);
    // SAFETY: the options' plain members, copied
    let fields = *super::records::opt_mut(options);
    let campaign = !super::wstr::bytes(options + gobj::OPT_CAMPAIGN_NAME).is_empty() && fields.mCampaignChecksum > 0;
    let scenario = fields.mIsScenarioGame || campaign;
    let end_time = (crate::gamecpp::records::g_physics_saved().mGameTime as i64) as i32;
    let world = crate::gamecpp::records::world(w);
    let (start_time, victory_enabled, teams_locked) = (world.mStartTime, world.mVictoryEnabled, world.mTeamsLocked);
    let tile_count = crate::gamecpp::map::map_tile_count(crate::gamecpp::records::world_rts(w).mMap as P) as i32;
    let campaign_name = if campaign { Some(get_text(options + gobj::OPT_CAMPAIGN_NAME, true)) } else { None };
    stats_history::with(|s| {
        s.tail.start_time = start_time;
        s.tail.tile_count = tile_count;
        s.tail.victory_enabled = victory_enabled;
        s.tail.teams_locked = teams_locked;
        s.tail.is_scenario = scenario;
        s.tail.is_campaign = campaign;
        s.tail.end_time = end_time;
        if let Some(name) = campaign_name {
            s.campaign_name = name;
        }
    });
    let default_name = super::OwnedPtr::new(super::str_new(), super::str_free);
    super::wstr::resource(default_name.0, ee_base::string_ids::IDS_COMPUTER as i64);
    let default_text = super::wstr::c_string(default_name.0);
    let count = super::records::world_rts(w).mNumPlayers as usize;
    let mut players: Vec<EeAppStatsPlayer> = (0..count)
        .map(|_| EeAppStatsPlayer {
            id: 0,
            human: false,
            default_name: false,
            observer: false,
            disconnected: false,
            result: 0,
            stats: std::ptr::null_mut(),
        })
        .collect();
    for (i, player) in players.iter_mut().enumerate() {
        let pl = super::records::g_player(i);
        let pl_name = super::records::ref_of(ee_sim::units::player_objects::names_of(pl as u64)).mName.clone();
        let same_name = match default_text.as_ref() {
            Some(text) => !pl_name.is_null() && pl_name.bytes() == text.as_bytes(),
            None => pl_name.is_null(),
        };
        // the player's statistics record's series (`mStats`), read as its field (the record is not laid out in C)
        let stats_ptr = super::records::ref_of(ee_sim::units::player_objects::statistics_of(pl as u64)).mStats.as_ptr();
        let prts = super::records::ref_of(super::records::pl_rts(pl));
        let psaved = super::records::ref_of(super::records::pl_saved(pl));
        *player = EeAppStatsPlayer {
            id: prts.mPlayerID,
            human: ee_sim::units::player_kind::kind_of(pl as u64)
                == ee_sim::units::player_kind::EeUnitsPlayerKindTag::Human,
            default_name: same_name,
            observer: prts.mObserverMode,
            disconnected: psaved.mDisconnected,
            result: psaved.mGameResult,
            stats: stats_ptr,
        };
    }
    let mut stats_world = EeAppStatsWorld {
        current: super::records::world(w).mCurrentPlayer,
        is_scenario: scenario,
        end_time,
        ..Default::default()
    };
    for r in 0..5 {
        // SAFETY: the world's options record
        let level = super::records::world_options_mut(w).mResources as usize;
        stats_world.base[r] = super::app_direct::resource_level_amount(level, r) as i32;
        stats_world.level[r] = stats_world.base[r];
    }
    let host = EeAppStatsHost { random, set, cap, set_cap };
    // SAFETY: each player's statistics pointer is distinct and live through the call
    let mut stats: Vec<&mut ee_sim::units::player_stats::EeUnitsPlayerStats> =
        players.iter().map(|p| super::records::at_head_mut(p.stats as usize, 0)).collect();
    let (order, current, scenario_after) = record_world_statistics(&stats_world, &players, &mut stats, &host);
    let mut records: Vec<StatsRecord> = order.iter().map(|o| record_of(w, o, end_time)).collect();
    let (time, flags) = ((crate::gamecpp::records::g_physics_saved().mGameTime as i64) as u32, record_flags(w));
    for (record, o) in records.iter_mut().zip(&order) {
        if o.has_play_time {
            record.statistics.set(0x18, o.play_time as u32, time, flags);
        }
    }
    stats_history::with(|s| {
        s.records = records;
        if current >= 0 {
            s.tail.current_record_index = current;
        }
        s.tail.is_scenario = scenario_after;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_players_have_no_statistics() {
        assert_eq!(super::player_last(0, 5), 0);
    }

    #[test]
    fn the_suffix_is_a_number_after_a_hash_or_nothing() {
        assert_eq!(world_stats_suffix(0), "");
        assert_eq!(world_stats_suffix(2), " #2");
        assert_eq!(world_stats_suffix(-1), " #-1");
    }
}
