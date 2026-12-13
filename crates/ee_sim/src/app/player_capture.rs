//! TEST ONLY: the capture's PLST record, a player's state after its tick (was EEPlayer.cpp's `EEPlayerCaptureState`;
//! tools/sim_capture.py): the player's id and the game time, FNV-1a digests of its statistics, events, queued
//! improvements and plain members, then its resources and counts. Read through the world views and the Rust objects
//! the player holds (the statistics, the events, the queue).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use crate::units::player::ee_units_queued_digest;
use crate::units::player_events::ee_units_events_digest;
use crate::units::player_stats::EeUnitsPlayerStats;
use crate::world::player::Player;

/// The FNV-1a of the C++ digest (`EEPlayerDigest`).
pub struct Digest(pub u64);

impl Default for Digest {
    fn default() -> Self {
        Digest(0xcbf29ce484222325)
    }
}

impl Digest {
    pub fn u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    pub fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }
}

/// The statistics' digest: the end time, then every series but the local player's reports (0x14, 0x15, kept by the
/// wall clock): its maximum, history flag, point count and points.
pub fn statistics_digest(stats: &EeUnitsPlayerStats, end_time: u32) -> u64 {
    let mut d = Digest::default();
    d.u32(end_time as u32);
    for (s, series) in stats.series.iter().enumerate().take(31) {
        if s == 0x14 || s == 0x15 {
            continue;
        }
        d.u32(series.max as u32);
        d.u32(series.keep as u32);
        d.u32(series.points.len() as u32);
        for p in &series.points {
            d.u32(p.value as u32);
            d.u32(p.time as u32);
        }
    }
    d.0
}

fn put(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_hash(out: &mut Vec<u8>, h: u64) {
    put(out, h as u32);
    put(out, (h >> 32) as u32);
}

/// The plain members' digest (the C++'s order).
fn fields_digest(p: &Player) -> u64 {
    let f = &p.fields;
    let mut d = Digest::default();
    d.u32(f.mHackUnitClass as u32);
    d.f32(f.mConversionFactor);
    d.f32(f.mTributeFee);
    d.u32(f.mMaxStartingCitizens as u32);
    for v in f.mDamageFrom {
        d.u32(v as u32);
    }
    let longs = [
        f.mNumAttacks,
        f.mHeroLimit,
        f.mMiningLimit,
        f.mLAF0,
        f.mShareBonus,
        f.mPopulationLimitBonus,
        f.mNumHeroes,
        f.mNumHeroesInProduction,
        f.mNumTeleporters,
    ];
    for v in longs {
        d.u32(v as u32);
    }
    let bools = [
        f.mAreaConversion,
        f.mBB42,
        f.mBB44,
        f.mInstantBuild,
        f.mHealsUnits,
        f.mBehindFirewall,
        f.mEarthquakeShaken,
        f.mShiftMode,
        f.mJITManufacturing,
    ];
    for v in bools {
        d.u32(v as u32);
    }
    d.0
}

/// Record the player, statistics and events from a single world snapshot.
/// The economy records (PLEC) come from this same tick thread.
pub fn capture_player_state_in(w: &crate::World, player: u64, game_time: u32) {
    let owner = &w.recording;
    if !owner.active() {
        return;
    }
    owner.with_economy(crate::units::player_econ::EconCapture::note_tick);
    let Some(pl) = w.player_by_handle(player) else { return };
    let Some(events) = pl.events.events.as_deref() else { return };
    let mut r = Vec::new();
    put(&mut r, pl.rts.mPlayerID as u32);
    put(&mut r, game_time);
    put_hash(&mut r, statistics_digest(&pl.stats_store, pl.statistics.mEndTime));
    put_hash(&mut r, ee_units_events_digest(events));
    put_hash(&mut r, ee_units_queued_digest(&pl.fields.mQueued));
    put_hash(&mut r, fields_digest(pl));
    let s = &pl.saved;
    for v in &s.mResourceCaps[2..7] {
        put(&mut r, *v as u32);
    }
    let counts = [s.mPopulationCount, s.mEndOfGameCount, s.mNumVitalBuildings, s.mNumCapitols, s.mPopLimit];
    for v in counts {
        put(&mut r, v as u32);
    }
    owner.commit(u32::from_le_bytes(*b"PLST"), &r);
}

/// Physics calls this before updating the player. All input data stays
/// borrowed from its owning world until the record is complete.
pub fn capture_player_state(player: u64, game_time: u32) {
    crate::world::game_hooks::with_world(|w| capture_player_state_in(w, player, game_time));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digests() {
        let mut d = Digest::default();
        d.u32(0);
        let mut e = Digest(0xcbf29ce484222325);
        for _ in 0..4 {
            e.0 = e.0.wrapping_mul(0x100000001b3);
        }
        assert_eq!(d.0, e.0);
        let stats = EeUnitsPlayerStats::default();
        let a = statistics_digest(&stats, 0);
        assert_ne!(a, statistics_digest(&stats, 1));
        let mut other = stats.clone();
        other.series[0x14].max = 99;
        assert_eq!(a, statistics_digest(&other, 0));
        other.series[0].max = 99;
        assert_ne!(a, statistics_digest(&other, 0));
    }
}
