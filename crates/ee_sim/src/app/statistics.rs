//! `EEWorld::RecordStatistics` (0x13a845): the post-game statistics. The computer players' gathered totals topped up
//! against the best human's, every player scored, the players sorted by score, the records' order, local and human
//! flags and the computers' play times (scaled from the longest human one). The C++ (EEWorld.cpp) gathers the players,
//! keeps the history's records (names, colours, the statistics' copies) and applies the result.
//!
//! Integer arithmetic is the C++'s: `long` and `unsigned long` (`c_long`, `c_ulong`) with their wrapping mixes; the
//! floats are the C++'s `float` and `double` steps in order; `UMFloatToLong` is `lrintf`. The random draws
//! (`gPhysics->GetRandom`) are made in the C++'s order and count.

/// One player of the world (`mPlayers[slot]`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatsPlayer {
    /// `GetPlayerID()`
    pub id: u32,
    /// `IsHuman()`
    pub human: bool,
    /// a computer whose name is the resource's "Computer" (numbered " #n")
    pub default_name: bool,
    /// `mObserverMode`
    pub observer: bool,
    /// `mGameResult`
    pub result: u32,
    /// `mDisconnected`
    pub disconnected: bool,
}

/// What the statistics read and write of the players (a slot is the world's player index).
pub trait StatsHost {
    /// `gPhysics->GetRandom(lo, hi)`
    fn random(&mut self, lo: f32, hi: f32) -> f32;
    /// The peak value recorded for this player and series.
    fn max(&self, slot: usize, series: u32) -> u32;
    fn last(&self, slot: usize, series: u32) -> u32;
    fn count_increases(&self, slot: usize, series: u32) -> u32;
    /// `mSavedGroups.GetSeries(series).mPoints`: (time, value)
    fn points(&self, slot: usize, series: u32) -> Vec<(u32, u32)>;
    /// `mSavedGroups.CompactEpochHistory()`
    fn compact(&mut self, slot: usize);
    /// `mSavedGroups.Set(series, value)`
    fn set(&mut self, slot: usize, series: i32, value: i32);
    /// `mResourceCaps[r]`
    fn cap(&self, slot: usize, r: usize) -> i32;
    fn set_cap(&mut self, slot: usize, r: usize, value: i32);
}

/// Working data for scoring. Top-ups must be visible to subsequent score
/// calculations. The caller publishes the results when scoring finishes.
#[derive(Clone, Debug, Default)]
pub struct ScoreData {
    pub stats: crate::units::player_stats::EeUnitsPlayerStats,
    pub caps: [i32; 7],
}

/// All series and resource operations use the same owned working data.
/// Random draws occur in simulation order without a live player borrow.
pub struct Scoring<F> {
    pub slots: Vec<ScoreData>,
    pub time: u32,
    pub flags: u32,
    pub random: F,
}
impl<F: FnMut(f32, f32) -> f32> StatsHost for Scoring<F> {
    fn random(&mut self, lo: f32, hi: f32) -> f32 {
        (self.random)(lo, hi)
    }
    fn max(&self, slot: usize, series: u32) -> u32 {
        self.slots[slot].stats.max(series as usize)
    }
    fn last(&self, slot: usize, series: u32) -> u32 {
        self.slots[slot].stats.last(series as usize)
    }
    fn count_increases(&self, slot: usize, series: u32) -> u32 {
        self.slots[slot].stats.count_increases(series as usize)
    }
    fn points(&self, slot: usize, series: u32) -> Vec<(u32, u32)> {
        let s = &self.slots[slot].stats;
        s.series.get(series as usize).map_or_else(Vec::new, |x| x.points.iter().map(|p| (p.time, p.value)).collect())
    }
    fn compact(&mut self, slot: usize) {
        self.slots[slot].stats.compact_epochs();
    }
    fn set(&mut self, slot: usize, series: i32, value: i32) {
        self.slots[slot].stats.set(series as usize, value as u32, self.time, self.flags);
    }
    fn cap(&self, slot: usize, r: usize) -> i32 {
        self.slots[slot].caps[r]
    }
    fn set_cap(&mut self, slot: usize, r: usize, value: i32) {
        self.slots[slot].caps[r] = value;
    }
}

/// The world's part of the statistics.
#[derive(Clone, Debug, Default)]
pub struct StatsWorld {
    /// `mPlayers[0 .. mNumPlayers]`
    pub players: Vec<StatsPlayer>,
    /// `mCurrentPlayer`
    pub current: i32,
    /// `mStatistics.mIsScenario` (already set by the C++)
    pub is_scenario: bool,
    /// `mStatistics.mEndTime` (the game ms)
    pub end_time: i32,
    /// `EEStartingResources::sTable[mGameOptions.mResources]->mAmounts` (food, wood, stone, gold, iron)
    pub base: [i32; 5],
    /// `EEGetResourceLevel(mGameOptions.mResources)->mAmounts`
    pub level: [i32; 5],
}

/// A record in the history's order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatsRecord {
    /// the player's world slot
    pub slot: usize,
    pub score: u32,
    pub economy_score: u32,
    pub epoch_score: u32,
    pub military_score: u32,
    pub tech_score: u32,
    /// the name's suffix number (" #n"; None: no suffix)
    pub suffix: Option<i32>,
    pub is_local: bool,
    pub is_human: bool,
    /// the record's statistics' series 0x18 (the play time) set to this after its copy (None: kept)
    pub play_time: Option<i32>,
}

/// The statistics' result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatsResult {
    pub records: Vec<StatsRecord>,
    /// `mCurrentRecordIndex` set to this (None: kept)
    pub current_index: Option<usize>,
    /// `mIsScenario` after (a scenario with more than one human is none)
    pub is_scenario: bool,
}

fn float_to_long(v: f32) -> i32 {
    ee_base::math::um::lrintf(v) as i32
}

/// `(long)` of a `double`: `cvttsd2si` (the integer indefinite, `c_long::MIN`, for NaN and out of range: a long
/// game's epoch score overflows it).
pub fn trunc_long_f64(v: f64) -> i32 {
    let min = i32::MIN as f64;
    if v.is_nan() || v < min || v >= -min {
        i32::MIN
    } else {
        v as i32
    }
}

/// The resource series a computer's total is topped up in (food, wood, stone, gold, iron by `mResourceCaps` index).
fn series_of(r: usize) -> u32 {
    match r {
        2 => 7,
        3 => 8,
        4 => 10,
        5 => 9,
        _ => 11,
    }
}

/// A computer's gathered totals topped up against the recorded human with the most of each.
fn top_up(h: &mut dyn StatsHost, w: &StatsWorld, players: &[usize], slot: usize) {
    for r in 2..7usize {
        let base = w.base[r - 2];
        let series = series_of(r);
        let mut best: Option<usize> = None;
        for &j in players {
            if w.players[j].human && best.is_none_or(|b| h.max(b, series) < h.max(j, series)) {
                best = Some(j);
            }
        }
        // no human among the recorded players: there is no one to top up against
        let Some(best) = best else { continue };
        let best_value = h.max(best, series) as i32;
        let gathered = best_value.wrapping_sub(h.cap(best, r)).wrapping_add(base);
        let factor = h.random(0.5, 1.5);
        let (mut value, target): (u32, u32) = if best_value < 1 {
            let v = h.max(slot, series);
            (v, v)
        } else {
            (float_to_long(best_value as f32 * factor) as u32, float_to_long(gathered as f32 * factor) as u32)
        };
        let excess = target.wrapping_sub(base as u32).wrapping_sub(value) as i32;
        if excess > 0 {
            value = value.wrapping_add(excess as u32);
        }
        let spent_part = float_to_long(h.random(0.03, 0.06) * target as f32);
        let spent = target.wrapping_sub(spent_part as u32) as i32;
        if h.max(slot, series) < value {
            h.set(slot, series as i32, value as i32);
        } else {
            value = h.max(slot, series);
        }
        h.set_cap(slot, r, (base.wrapping_sub(spent) as u32).wrapping_add(value) as i32);
    }
}

/// A player's score parts: (score, the "military" (economy record), "units" (epoch record), "economy" (military
/// record), tech), named as the C++'s locals.
fn score(h: &mut dyn StatsHost, w: &StatsWorld, slot: usize) -> (u32, i32, i32, i32, i32) {
    let mut score: u32 = 0;
    let (mut military, mut units, mut economy, mut tech, mut gathered, mut start): (i32, i32, i32, i32, i32, i32) =
        (0, 0, 0, 0, 0, 0);
    if w.players[slot].id == 0 {
        return (0x7fffffff, 0, 0, 0, 0);
    }
    h.compact(slot);
    let add = |a: i32, b: u32| (a as u32).wrapping_add(b) as i32;
    for s in 0..31_u32 {
        let value = h.max(slot, s);
        let points = h.points(slot, s);
        let resource = |r: usize,
                        at: usize,
                        shift: bool,
                        h: &dyn StatsHost,
                        military: &mut i32,
                        score: &mut u32,
                        gathered: &mut i32,
                        start: &mut i32| {
            *gathered = add(*gathered, value);
            *military = add(*military, if shift { value >> 3 } else { value / 10 });
            *score = score.wrapping_add(h.cap(slot, r) as u32);
            *start = start.wrapping_add(w.level[at]);
        };
        match s {
            1 => economy = add(economy, value.wrapping_mul((-15i32) as u32)),
            2 => economy = add(economy, value.wrapping_mul(50)),
            3 | 5 => economy = add(economy, value.wrapping_mul(20)),
            4 => economy = add(economy, value.wrapping_mul((-5i32) as u32)),
            7 => resource(2, 0, false, h, &mut military, &mut score, &mut gathered, &mut start),
            8 => resource(3, 1, false, h, &mut military, &mut score, &mut gathered, &mut start),
            9 => resource(5, 3, true, h, &mut military, &mut score, &mut gathered, &mut start),
            10 => resource(4, 2, false, h, &mut military, &mut score, &mut gathered, &mut start),
            11 => resource(6, 4, true, h, &mut military, &mut score, &mut gathered, &mut start),
            12 => {
                let first = if points.len() <= 1 { 0 } else { points[1].1 };
                for &(time, value) in &points {
                    let epoch = time.wrapping_add(1);
                    let at = if value < first { first } else { value };
                    let part = (w.end_time as u32) as f64 / epoch as f64 * at.wrapping_sub(first) as f64 * 100.0 + 0.5;
                    units = units.wrapping_add(trunc_long_f64(part));
                }
            }
            13 => economy = add(economy, value.wrapping_mul(10)),
            14 => tech = add(tech, value.wrapping_mul(10)),
            15 => tech = add(tech, h.count_increases(slot, s).wrapping_mul(100)),
            16 => tech = add(tech, value.wrapping_mul(500)),
            18 => gathered = add(gathered, value),
            19 => tech = add(tech, value.wrapping_mul(2)),
            _ => {}
        }
    }
    let bonus = (gathered as u32).wrapping_sub(score).wrapping_add(start as u32) as i32 / 4;
    let floor = if w.is_scenario { score as i32 } else { 0 };
    let bonus = if bonus <= floor { floor } else { bonus };
    military = military.wrapping_add(bonus);
    let score = (tech.wrapping_add(economy).wrapping_add(units).wrapping_add(military)) as u32;
    (score, military, units, economy, tech)
}

/// `RecordStatistics` after the history's own fields.
pub fn record_statistics(h: &mut dyn StatsHost, w: &StatsWorld) -> StatsResult {
    // the recorded players: every player not observing or with a result, and the disconnected observers; the local
    // player observing (without a result) takes the first record that is not its own
    let mut players = Vec::new();
    let mut local_pending = false;
    for (i, p) in w.players.iter().enumerate() {
        if !p.observer || p.result != 0 {
            players.push(i);
        } else {
            if w.current >= 0 && w.current as usize == i {
                local_pending = true;
            }
            if p.disconnected {
                players.push(i);
            }
        }
    }
    let mut computers: i32 = 0;
    // (score key, slot, record) in insertion order; sorted by the key (signed, descending), stable
    let mut scored: Vec<(i32, StatsRecord)> = Vec::new();
    for &slot in &players {
        let p = &w.players[slot];
        let mut suffix = None;
        if !p.human {
            if p.default_name {
                computers += 1;
                suffix = Some(computers);
            }
            top_up(h, w, &players, slot);
        }
        let (score, military, units, economy, tech) = score(h, w, slot);
        scored.push((
            score as i32,
            StatsRecord {
                slot,
                score,
                economy_score: military as u32,
                epoch_score: units as u32,
                military_score: economy as u32,
                tech_score: tech as u32,
                suffix,
                ..StatsRecord::default()
            },
        ));
    }
    scored.sort_by_key(|s| std::cmp::Reverse(s.0)); // (stable: equal scores keep their order)
    let mut result = StatsResult { records: Vec::new(), current_index: None, is_scenario: w.is_scenario };
    let mut humans = 0;
    let mut max_time: u32 = 0;
    for (index, (_, mut record)) in scored.into_iter().enumerate() {
        let slot = record.slot;
        let p = &w.players[slot];
        let last14 = h.last(slot, 14);
        h.set(slot, 14, last14 as i32);
        let last13 = h.last(slot, 13);
        h.set(slot, 13, last13 as i32);
        if w.current >= 0 && p.id == w.current as u32 {
            record.is_local = true;
            result.current_index = Some(index);
        } else if local_pending {
            local_pending = false;
            record.is_local = true;
            result.current_index = Some(index);
        }
        if p.human {
            record.is_human = true;
            if index > 0 {
                humans += 1;
            }
            max_time = max_time.max(h.max(slot, 0x18));
        }
        result.records.push(record);
    }
    for record in result.records.iter_mut() {
        let p = &w.players[record.slot];
        if p.human {
            continue;
        }
        let factor = match p.result {
            1 => h.random(0.75, 0.9),
            2 => h.random(0.6, 0.75),
            _ => h.random(0.6, 0.9),
        };
        record.play_time = Some(crate::units::player::trunc_long(factor * max_time as f32 + 0.5));
    }
    if humans > 1 && result.is_scenario {
        result.is_scenario = false;
    }
    result
}
