//! A player's statistics (`EEPlayerStatistics`, EEPlayerStatistics.cpp 0x56d346..0x56dadc): the 31 series of
//! (value, time) points, each with its largest value and whether it keeps its history, as one Rust object the C++
//! class holds (`mStats`; its name and end time stay C++ members). Every body is here: the point pushed by `Set`
//! (the C++ passes its gate and the game time), `Reset`/`Lower` (raise or lower the last value), the readers
//! (`GetValue`, `GetLastValue`, `CountIncreases`, a series' points for `GetSeries`), `Clear`, the copy, the epoch
//! series' compaction and the saved game's Load and Save over the player save's primitives.
//!
//! Kept: `Set` replaces the last point unless the series keeps its history (12..16 after a clear), the maximum
//! compared unsigned, a value pushed as the C++ `long`'s bits; `Lower` only when the last value is at least the
//! amount (unsigned); the load's history flag read and dropped, a count past 31 read into a scratch series (the
//! original wrote past its array), its points resized before they are read (a failed read leaves zero points).
//! Defined where the original read past a vector: the last value of a series with no point (a load of zero points)
//! is 0.
//!
//! Determinism: integer arithmetic wrapping as the C++ `unsigned long`'s, no float, no random draw.

#![allow(clippy::unnecessary_cast)]

use crate::units::save_prim::SaveIo;

/// The series of a player's statistics.
pub const EE_UNITS_STATS_SERIES: usize = 31;
/// The series that keep their history after a clear.
const KEPT: [usize; 5] = [12, 13, 14, 15, 16];
/// The series the scenario editor still records (outside the game screen).
const EDITOR: [usize; 6] = [12, 13, 14, 15, 16, 19];

/// `Set`'s gate (the C++ reads the world): bit 0 a shutdown in progress, bit 1 a saved game loading, bit 2 the
/// scenario editor without the game screen.
pub const EE_UNITS_STATS_SHUTDOWN: u32 = 1;
pub const EE_UNITS_STATS_LOADING: u32 = 2;
pub const EE_UNITS_STATS_EDITOR: u32 = 4;

/// One point (`EEStatisticsPoint`: the value, the game time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsStatPoint {
    pub value: u32,
    pub time: u32,
}

/// One series (`EEStatisticsSeries`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    pub points: Vec<EeUnitsStatPoint>,
    /// `mMaxValue`
    pub max: u32,
    /// `mKeepHistory`
    pub keep: bool,
}

impl Default for Series {
    /// `Reset`: one zero point, no maximum, no history.
    fn default() -> Self {
        Series { points: vec![EeUnitsStatPoint::default()], max: 0, keep: false }
    }
}

use crate::wide_text::WideText;

/// End time and name metadata. The series are owned directly by `Player::stats_store`.
#[allow(non_snake_case)]
#[derive(Debug)]
pub struct EeUnitsPlayerStatistics {
    pub mEndTime: u32,
    pub mName: WideText,
}

impl Default for EeUnitsPlayerStatistics {
    fn default() -> Self {
        EeUnitsPlayerStatistics { mEndTime: 0, mName: WideText::null() }
    }
}

/// The 31 series (the C++ `mStats`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EeUnitsPlayerStats {
    pub series: Vec<Series>,
}

impl Default for EeUnitsPlayerStats {
    fn default() -> Self {
        let mut s = EeUnitsPlayerStats { series: Vec::new() };
        s.clear();
        s
    }
}

impl EeUnitsPlayerStats {
    /// `Clear`'s series: each reset, 12..16 keeping their history.
    pub fn clear(&mut self) {
        self.series = vec![Series::default(); EE_UNITS_STATS_SERIES];
        for s in KEPT {
            self.series[s].keep = true;
        }
    }

    /// `Set(index, value)` at game time `time` under the gate `flags`.
    pub fn set(&mut self, index: usize, value: u32, time: u32, flags: u32) {
        if flags & EE_UNITS_STATS_SHUTDOWN != 0 {
            return;
        }
        let record = flags & EE_UNITS_STATS_EDITOR == 0 || EDITOR.contains(&index);
        if flags & EE_UNITS_STATS_LOADING != 0 || !record {
            return;
        }
        let Some(s) = self.series.get_mut(index) else { return };
        if !s.keep {
            s.points.pop();
        }
        if value > s.max {
            s.max = value;
        }
        s.points.push(EeUnitsStatPoint { value, time });
    }

    /// `GetLastValue`: the last point's value, 0 without one.
    pub fn last(&self, index: usize) -> u32 {
        self.series.get(index).and_then(|s| s.points.last()).map_or(0, |p| p.value)
    }

    /// `Reset(series, amount)`: the last value raised by `amount`.
    pub fn raise(&mut self, index: usize, amount: u32, time: u32, flags: u32) {
        let value = self.last(index).wrapping_add(amount);
        self.set(index, value, time, flags);
    }

    /// `Lower(series, amount)`: the last value lowered by `amount` unless it is smaller.
    pub fn lower(&mut self, index: usize, amount: u32, time: u32, flags: u32) {
        let value = self.last(index);
        if value >= amount {
            self.set(index, value - amount, time, flags);
        }
    }

    /// `GetValue`: the series' maximum.
    pub fn max(&self, index: usize) -> u32 {
        self.series.get(index).map_or(0, |s| s.max)
    }

    /// `CountIncreases`: the points whose next point is larger.
    pub fn count_increases(&self, index: usize) -> u32 {
        let Some(s) = self.series.get(index) else { return 0 };
        s.points.windows(2).filter(|w| w[0].value < w[1].value).count() as u32
    }

    /// `CompactEpochHistory`: the epoch series (12) without its repeats and zeros; a point is kept when it is not 0
    /// and differs from the next one, the last one when it differs from the kept series' last value; a kept point
    /// at time 0 replaces a kept one at time 0 once there are two.
    pub fn compact_epochs(&mut self) {
        let old = &self.series[12];
        if old.points.len() <= 1 {
            return;
        }
        let mut new = Series { points: vec![EeUnitsStatPoint::default()], max: 0, keep: old.keep };
        let n = old.points.len();
        for j in 0..n {
            let point = old.points[j];
            if j == n - 1 {
                if new.points.last().is_some_and(|p| p.value == point.value) {
                    continue;
                }
            } else {
                let next = old.points[j + 1];
                if point.value == 0 || next.value == point.value {
                    continue;
                }
            }
            if new.points.len() > 1 && new.points.last().is_some_and(|p| p.time == point.time && p.time == 0) {
                new.points.pop();
            }
            new.points.push(point);
            if point.value > new.max {
                new.max = point.value;
            }
        }
        self.series[12] = new;
    }
}

/// `Load` after the name: the end time, the count, each series' maximum, flag (dropped) and points.
pub fn load(stats: &mut EeUnitsPlayerStats, end_time: &mut u32, prim: &mut impl SaveIo) -> i32 {
    let mut result = prim.read_ulong(end_time);
    let mut count: u32 = 0;
    if result == 0 {
        result = prim.read_ulong(&mut count);
    }
    let mut points: u32 = 0;
    let mut scratch = Series::default();
    let mut i: u32 = 0;
    while i < count && result == 0 {
        let s = stats.series.get_mut(i as usize).unwrap_or(&mut scratch);
        result = prim.read_ulong(&mut s.max);
        if result == 0 {
            result = prim.read_bool(&mut false);
        }
        if result == 0 {
            result = prim.read_ulong(&mut points);
        }
        if result == 0 {
            s.points.resize(points as usize, EeUnitsStatPoint::default());
        }
        let mut p: u32 = 0;
        while p < points && result == 0 {
            let s = stats.series.get_mut(i as usize).unwrap_or(&mut scratch);
            let mut point = s.points.get(p as usize).copied().unwrap_or_default();
            result = prim.read_ulong(&mut point.value);
            if result == 0 {
                result = prim.read_ulong(&mut point.time);
            }
            if let Some(slot) = s.points.get_mut(p as usize) {
                *slot = point;
            }
            p += 1;
        }
        i += 1;
    }
    result
}

/// `Save` after the name: the end time, 31, each series' maximum, flag and points.
pub fn save(stats: &EeUnitsPlayerStats, end_time: u32, prim: &mut impl SaveIo) -> i32 {
    let mut result = prim.write_ulong(end_time);
    if result == 0 {
        result = prim.write_ulong(EE_UNITS_STATS_SERIES as u32);
    }
    for s in &stats.series {
        if result != 0 {
            break;
        }
        result = prim.write_ulong(s.max);
        if result == 0 {
            result = prim.write_bool(s.keep);
        }
        if result == 0 {
            result = prim.write_ulong(s.points.len() as u32);
        }
        for p in &s.points {
            if result != 0 {
                break;
            }
            result = prim.write_ulong(p.value);
            if result == 0 {
                result = prim.write_ulong(p.time);
            }
        }
    }
    result
}

/// One resource transfer, recorded separately for the sender and recipient.
#[derive(Clone, Copy, Debug)]
pub struct Tribute {
    pub resource: i32,
    pub amount: i32,
}

impl Tribute {
    /// The five resources start at food (id 2), followed by the same five received.
    fn credit(self, tributes: &mut [u32; 10], received: bool) {
        let at = (i32::from(received) * 5 + self.resource - 2) as usize;
        tributes[at] = tributes[at].wrapping_add(self.amount as u32);
    }

    /// Update the lifetime total even when gameplay statistics are suppressed.
    #[cfg(not(test))]
    pub fn record(self, player: u64, received: bool) {
        series(player, 0x11 + i32::from(received)).write(SeriesChange::Tribute(self, received));
    }
}

enum SeriesChange {
    Set(u32),
    Raise(u32),
    Lower(u32),
    Tribute(Tribute, bool),
}

impl SeriesChange {
    fn record(self, pl: &mut crate::world::Player, index: usize, time: u32, flags: u32) {
        let stats = &mut pl.stats_store;
        match self {
            Self::Set(value) => stats.set(index, value, time, flags),
            Self::Raise(amount) => stats.raise(index, amount, time, flags),
            Self::Lower(amount) => stats.lower(index, amount, time, flags),
            Self::Tribute(transfer, received) => {
                transfer.credit(&mut pl.saved.mTributes, received);
                stats.raise(index, transfer.amount as u32, time, flags);
            }
        }
    }
}

#[cfg(not(test))]
pub struct PlayerSeries {
    player: super::player_units::Roster,
    index: usize,
}

#[cfg(not(test))]
pub fn series(player: impl Into<super::player_units::Roster>, index: i32) -> PlayerSeries {
    PlayerSeries { player: player.into(), index: index as usize }
}

#[cfg(not(test))]
impl PlayerSeries {
    pub fn set(self, value: i32) {
        self.write(SeriesChange::Set(value as u32));
    }
    pub fn raise(self, amount: i32) {
        self.write(SeriesChange::Raise(amount as u32));
    }
    pub fn lower(self, amount: i32) {
        self.write(SeriesChange::Lower(amount as u32));
    }

    fn write(self, change: SeriesChange) {
        use super::player_native::PlayerMutation;
        use super::player_units::Roster;
        if matches!(self.player, Roster::Player(0) | Roster::OwnerOf(0)) {
            return;
        }
        Record { series: self, change }.apply();
    }
}

#[cfg(not(test))]
struct Record {
    series: PlayerSeries,
    change: SeriesChange,
}

#[cfg(not(test))]
impl super::player_native::PlayerMutation for Record {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        let player = self.series.player.resolve(world);
        if player == 0 {
            return;
        }
        // Endpoint::current releases its registration lock before the atomic read.
        // No UI callback runs inside the player mutation.
        let editor = world.shared.editor.in_editor();
        let state = crate::world::WorldView::from_world(world);
        let flags = if world.shared.shutting_down() {
            EE_UNITS_STATS_SHUTDOWN
        } else if state.as_ref().is_some_and(|v| v.loading_saved_game()) {
            EE_UNITS_STATS_LOADING
        } else if editor && !state.as_ref().is_some_and(|v| v.game_screen_active()) {
            EE_UNITS_STATS_EDITOR
        } else {
            0
        };
        let time = state.map_or(0, |v| v.game_time() as u32);
        if let Some(pl) = world.player_by_handle_mut(player) {
            self.change.record(pl, self.series.index, time, flags);
        }
    }
}

// ---- the end-of-game record's and the history's plain members (ee/EEStatisticsRecord.h, ee/EEStatisticsHistory.h)

/// `EEStatisticsRecord`'s members from `mColor` (+0x318) to `mIsHuman` (+0x362): the C++ static_asserts the offsets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsStatsRecordTail {
    pub color: [f32; 3],
    pub result: i32,
    pub team: u32,
    pub end_time: u32,
    pub resources: [u32; 7],
    pub score: u32,
    pub economy_score: u32,
    pub epoch_score: u32,
    pub military_score: u32,
    pub tech_score: u32,
    pub slot: u8,
    pub is_local: bool,
    pub is_human: bool,
}

/// `EEStatisticsRecord::Clear`'s plain part: white, no result, team, end time, resources or scores, no slot (0xff),
/// neither local nor human.
pub const STATS_RECORD_CLEAR: EeUnitsStatsRecordTail = EeUnitsStatsRecordTail {
    color: [1.0, 1.0, 1.0],
    result: 0,
    team: 0,
    end_time: 0,
    resources: [0; 7],
    score: 0,
    economy_score: 0,
    epoch_score: 0,
    military_score: 0,
    tech_score: 0,
    slot: 0xff,
    is_local: false,
    is_human: false,
};

/// `EEStatisticsHistory`'s members from `mStartTime` (+0x24) to `mIsCampaign` (+0x37).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsStatsHistoryTail {
    pub start_time: i32,
    pub current_record_index: i32,
    pub end_time: i32,
    pub tile_count: i32,
    pub teams_locked: bool,
    pub victory_enabled: bool,
    pub is_scenario: bool,
    pub is_campaign: bool,
}

#[cfg(test)]
#[path = "player_stats_tests.rs"]
mod tests;
