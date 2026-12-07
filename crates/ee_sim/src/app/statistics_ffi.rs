//! `RecordStatistics` host bridge, called by `ee_game::gamecpp::world_stats`.

use super::statistics::{record_statistics, StatsHost, StatsPlayer, StatsWorld};
use crate::units::player_stats::EeUnitsPlayerStats;

/// A player of the world (`mPlayers[slot]`).
#[derive(Clone, Copy, Debug)]
pub struct EeAppStatsPlayer {
    pub id: u32,
    pub human: bool,
    /// a computer named as the resource's "Computer"
    pub default_name: bool,
    pub observer: bool,
    pub disconnected: bool,
    pub result: u32,
    /// `mSavedGroups.mStats`
    pub stats: *mut EeUnitsPlayerStats,
}

/// The world's part (see `StatsWorld`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAppStatsWorld {
    pub current: i32,
    pub is_scenario: bool,
    pub end_time: i32,
    pub base: [i32; 5],
    pub level: [i32; 5],
}

/// A record in the history's order.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeAppStatsRecord {
    pub slot: u32,
    pub score: u32,
    pub economy_score: u32,
    pub epoch_score: u32,
    pub military_score: u32,
    pub tech_score: u32,
    /// the name's suffix number (" #n"); 0 none
    pub suffix: i32,
    pub is_local: bool,
    pub is_human: bool,
    /// the record's play time (series 0x18) set after its copy
    pub has_play_time: bool,
    pub play_time: i32,
}

/// The host calls: the physics random draw, `mSavedGroups.Set`, `mResourceCaps` read and written.
#[derive(Clone, Copy)]
pub struct EeAppStatsHost {
    pub random: fn(f32, f32) -> f32,
    pub set: fn(u32, i32, i32),
    pub cap: fn(u32, u32) -> i32,
    pub set_cap: fn(u32, u32, i32),
}

struct Host<'a, 'b> {
    host: EeAppStatsHost,
    stats: &'a mut [&'b mut EeUnitsPlayerStats],
}

impl StatsHost for Host<'_, '_> {
    fn random(&mut self, lo: f32, hi: f32) -> f32 {
        (self.host.random)(lo, hi)
    }
    fn value(&self, slot: usize, what: u32, series: u32) -> u32 {
        let s = &*self.stats[slot];
        let i = series as usize;
        match what {
            0 => s.max(i),
            1 => s.last(i),
            2 => s.count_increases(i),
            3 => s.series.get(i).map_or(0, |x| x.points.len() as u32),
            _ => u32::from(s.series.get(i).is_some_and(|x| x.keep)),
        }
    }
    fn points(&self, slot: usize, series: u32) -> Vec<(u32, u32)> {
        let s = &*self.stats[slot];
        s.series.get(series as usize).map_or_else(Vec::new, |x| x.points.iter().map(|p| (p.time, p.value)).collect())
    }
    fn compact(&mut self, slot: usize) {
        self.stats[slot].compact_epochs();
    }
    fn set(&mut self, slot: usize, series: i32, value: i32) {
        (self.host.set)(slot as u32, series, value)
    }
    fn cap(&self, slot: usize, r: usize) -> i32 {
        (self.host.cap)(slot as u32, r as u32)
    }
    fn set_cap(&mut self, slot: usize, r: usize, value: i32) {
        (self.host.set_cap)(slot as u32, r as u32, value)
    }
}

/// `EEWorld::RecordStatistics`' decisions over the world's players: returns `(records, current_index, is_scenario)`.
pub fn record_world_statistics(
    w: &EeAppStatsWorld,
    players: &[EeAppStatsPlayer],
    stats: &mut [&mut EeUnitsPlayerStats],
    host: &EeAppStatsHost,
) -> (Vec<EeAppStatsRecord>, i32, bool) {
    let world = StatsWorld {
        players: players
            .iter()
            .map(|p| StatsPlayer {
                id: p.id,
                human: p.human,
                default_name: p.default_name,
                observer: p.observer,
                result: p.result,
                disconnected: p.disconnected,
            })
            .collect(),
        current: w.current,
        is_scenario: w.is_scenario,
        end_time: w.end_time,
        base: w.base,
        level: w.level,
    };
    let r = record_statistics(&mut Host { host: *host, stats }, &world);
    let current_index = r.current_index.map_or(-1, |i| i as i32);
    let records = r
        .records
        .iter()
        .map(|rec| EeAppStatsRecord {
            slot: rec.slot as u32,
            score: rec.score,
            economy_score: rec.economy_score,
            epoch_score: rec.epoch_score,
            military_score: rec.military_score,
            tech_score: rec.tech_score,
            suffix: rec.suffix.unwrap_or(0),
            is_local: rec.is_local,
            is_human: rec.is_human,
            has_play_time: rec.play_time.is_some(),
            play_time: rec.play_time.unwrap_or(0),
        })
        .collect();
    (records, current_index, r.is_scenario)
}
