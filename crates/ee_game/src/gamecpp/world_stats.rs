//! Post-game scores, history order and play times. Collect owned player data
//! before the physics draws and publish the final statistics before archiving.

use ee_sim::app::statistics::{record_statistics, ScoreData, Scoring, StatsPlayer, StatsRecord as Score, StatsWorld};
use ee_sim::units::player::{with_player, with_player_mut};
use ee_sim::units::player_stats::{
    EeUnitsStatsRecordTail, EE_UNITS_STATS_EDITOR, EE_UNITS_STATS_LOADING, EE_UNITS_STATS_SHUTDOWN,
};

use super::preferences::get_text;
use super::stats_history::{self, StatsRecord};
use super::{global_objects as gobj, P};

/// A HUD or trigger read before the player has a statistics record yields zero.
pub(crate) fn player_last(player: P, series: usize) -> u32 {
    with_player(player as u64, |pl| pl.stats_store.last(series)).unwrap_or_default()
}

/// The record's name suffix (the C++'s `sprintf(" #%ld")`; none for 0).
pub fn world_stats_suffix(suffix: i32) -> String {
    if suffix != 0 {
        format!(" #{suffix}")
    } else {
        String::new()
    }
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
fn record_of(w: P, o: &Score, history_end_time: i32) -> StatsRecord {
    let pl = crate::gamecpp::records::world_player(w, o.slot);
    let (saved, color, series, statistics_end_time, id, mut name, slot) = with_player(pl as u64, |pl| {
        let c = pl.objects.mColor;
        (
            pl.saved,
            [c.red, c.green, c.blue],
            (*pl.stats_store).clone(),
            pl.statistics.mEndTime,
            pl.rts.mPlayerID,
            pl.names.mName.bytes_vec(),
            pl.rts.mSlot,
        )
    })
    .expect("history player");
    let options = super::records::world_options_ptr(w);
    name.extend_from_slice(world_stats_suffix(o.suffix.unwrap_or(0)).as_bytes());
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
            slot,
            is_local: o.is_local,
            is_human: o.is_human,
        },
    }
}

/// EEWorld::RecordStatistics on `world`.
pub fn ee_gamecpp_world_record_statistics(world: P, random: &ee_base::random::RandomStream) {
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
    let mut stats_world = StatsWorld {
        players: Vec::with_capacity(count),
        current: super::records::world(w).mCurrentPlayer,
        is_scenario: scenario,
        end_time,
        ..Default::default()
    };
    let mut scoring = Scoring {
        slots: Vec::with_capacity(count),
        time: end_time as u32,
        flags: record_flags(w),
        random: |low: f32, high: f32| random.generate() * (high - low) + low,
    };
    for i in 0..count {
        let handle = super::records::g_player(i) as u64;
        let (player, data) = with_player(handle, |pl| {
            let name = &pl.names.mName;
            let default_name = match default_text.as_ref() {
                Some(text) => !name.is_null() && name.bytes() == text.as_bytes(),
                None => name.is_null(),
            };
            let player = StatsPlayer {
                id: pl.rts.mPlayerID,
                human: pl.kind.mKind == ee_sim::units::player_kind::EeUnitsPlayerKindTag::Human,
                default_name,
                observer: pl.rts.mObserverMode,
                disconnected: pl.saved.mDisconnected,
                result: pl.saved.mGameResult,
            };
            let data = ScoreData { stats: (*pl.stats_store).clone(), caps: pl.saved.mResourceCaps };
            (player, data)
        })
        .expect("score player");
        stats_world.players.push(player);
        scoring.slots.push(data);
    }
    for r in 0..5 {
        // SAFETY: the world's options record
        let level = super::records::world_options_mut(w).mResources as usize;
        stats_world.base[r] = super::app_direct::resource_level_amount(level, r) as i32;
        stats_world.level[r] = stats_world.base[r];
    }
    let result = record_statistics(&mut scoring, &stats_world);
    // Only the physics RNG runs during scoring. No player reference or
    // history lock spans it, and the play-time change below is archive-only.
    for (i, data) in scoring.slots.into_iter().enumerate() {
        with_player_mut(super::records::g_player(i) as u64, |pl| {
            *pl.stats_store = data.stats;
            pl.saved.mResourceCaps = data.caps;
        })
        .expect("scored player");
    }
    let order = result.records;
    let mut records: Vec<StatsRecord> = order.iter().map(|o| record_of(w, o, end_time)).collect();
    let (time, flags) = ((crate::gamecpp::records::g_physics_saved().mGameTime as i64) as u32, record_flags(w));
    for (record, o) in records.iter_mut().zip(&order) {
        if let Some(time_played) = o.play_time {
            record.statistics.set(0x18, time_played as u32, time, flags);
        }
    }
    stats_history::with(|s| {
        s.records = records;
        if let Some(current) = result.current_index {
            s.tail.current_record_index = current as i32;
        }
        s.tail.is_scenario = result.is_scenario;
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
