//! `EEComputerPlayer`'s plain bodies over its record: the per-difficulty scales (`mDifficulty` 0 easy, 1 medium,
//! 2 hard), their scenario setters, `ScaleCost`, `SetNextAttackTime` and the field part of `RestoreManagers`.
//!
//! The arithmetic is the C++'s in f32 (`long * 0.01f`), the roundings `UMFloatToLong` (`lrintf`), the times and the
//! minutes wrapping 32-bit words.

#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast)]

use ee_base::random::float_to_long;

use super::fields::EeCpFields;

pub const EASY: u32 = 0;
pub const MEDIUM: u32 = 1;
pub const HARD: u32 = 2;

/// Copy just the difficulty input needed after the game's cost capture.
#[derive(Clone, Copy)]
pub(crate) struct CostScale(Option<f32>);

impl CostScale {
    pub(crate) fn apply(self, cost: i32) -> i32 {
        self.0.map_or(cost, |factor| float_to_long(factor * cost as f32) as i32).max(0)
    }
}

impl EeCpFields {
    /// `GetAttackDelayModifier` 0x2eafc: easy or hard's percent / 100, else 1.
    pub fn attack_delay_modifier(&self) -> f32 {
        match self.mDifficulty {
            EASY => self.mAttackDelayModifierEasy as f32 * 0.01,
            HARD => self.mAttackDelayModifierHard as f32 * 0.01,
            _ => 1.0,
        }
    }
    /// `GetAttackFrequencyModifier` 0x2eb26.
    pub fn attack_frequency_modifier(&self) -> f32 {
        match self.mDifficulty {
            EASY => self.mAttackFrequencyModifierEasy as f32 * 0.01,
            HARD => self.mAttackFrequencyModifierHard as f32 * 0.01,
            _ => 1.0,
        }
    }
    /// `GetUnitCostModifier` 0x2eb7c: the difficulty's percent / 100 (medium's a float).
    pub fn unit_cost_modifier(&self) -> f32 {
        match self.mDifficulty {
            EASY => self.mUnitCostReductionEasy as f32 * 0.01,
            HARD => self.mUnitCostReductionHard as f32 * 0.01,
            _ => self.mUnitCostMedium * 0.01,
        }
    }
    /// `GetDMAttackFrequencyModifier` 0x2eba8: the difficulty's, else 1.
    pub fn dm_attack_frequency_modifier(&self) -> f32 {
        match self.mDifficulty {
            EASY => self.mDMAttackFrequencyModifierEasy,
            MEDIUM => self.mDMAttackFrequencyModifierMedium,
            HARD => self.mDMAttackFrequencyModifierHard,
            _ => 1.0,
        }
    }
    /// `GetDMInitialAttackModifier` 0x2ebd9.
    pub fn dm_initial_attack_modifier(&self) -> f32 {
        match self.mDifficulty {
            EASY => self.mDMInitialAttackModifierEasy,
            MEDIUM => self.mDMInitialAttackModifierMedium,
            HARD => self.mDMInitialAttackModifierHard,
            _ => 1.0,
        }
    }
    /// `GetPopLimitAdjustment` 0x2ec74: the difficulty's percent / 100 (medium's for any other).
    pub fn pop_limit_adjustment(&self) -> f32 {
        match self.mDifficulty {
            EASY => self.mPopLimitAdjustmentEasy as f32 * 0.01,
            HARD => self.mPopLimitAdjustmentHard as f32 * 0.01,
            _ => self.mPopLimitAdjustmentMedium as f32 * 0.01,
        }
    }
    /// `GetIslandExpansionTimer` 0x2ed01: the difficulty's, else 60 s.
    pub fn island_expansion_timer(&self) -> u32 {
        match self.mDifficulty {
            EASY => self.mIslandExpansionTimerEasy as u32,
            MEDIUM => self.mIslandExpansionTimerMedium as u32,
            HARD => self.mIslandExpansionTimerHard as u32,
            _ => 60000,
        }
    }
    /// `ScaleCost` 0x2eace: scaled by the unit cost modifier while cheating, never below 0.
    pub fn scale_cost(&self, cost: i32) -> i32 {
        self.cost_scale().apply(cost)
    }

    pub(crate) fn cost_scale(&self) -> CostScale {
        CostScale(self.mIsCheating.then(|| self.unit_cost_modifier()))
    }

    /// `SetDMAttackFrequencyModifier` 0x3ec9d: the difficulty's slot.
    pub fn set_dm_attack_frequency_modifier(&mut self, v: f32) {
        match self.mDifficulty {
            EASY => self.mDMAttackFrequencyModifierEasy = v,
            MEDIUM => self.mDMAttackFrequencyModifierMedium = v,
            HARD => self.mDMAttackFrequencyModifierHard = v,
            _ => {}
        }
    }
    /// `SetDMInitialAttackModifier` 0x3ecd6.
    pub fn set_dm_initial_attack_modifier(&mut self, v: f32) {
        match self.mDifficulty {
            EASY => self.mDMInitialAttackModifierEasy = v,
            MEDIUM => self.mDMInitialAttackModifierMedium = v,
            HARD => self.mDMInitialAttackModifierHard = v,
            _ => {}
        }
    }
    /// `SetIslandExpansionTimer` 0x3ed0f.
    pub fn set_island_expansion_timer(&mut self, v: u32) {
        match self.mDifficulty {
            EASY => self.mIslandExpansionTimerEasy = v as i32,
            MEDIUM => self.mIslandExpansionTimerMedium = v as i32,
            HARD => self.mIslandExpansionTimerHard = v as i32,
            _ => {}
        }
    }

    /// `SetNextAttackTime` 0x3d4cd: a random number of minutes (`random(min, max)`, the game's generator: the
    /// initial delay before the first attack, the frequency after), plus the epoch span's share, scaled by the
    /// deathmatch or difficulty modifier, clamped to the bounds, added to `time`; the later ones mark the attack
    /// started.
    pub fn set_next_attack_time(
        &mut self,
        time: u32,
        epochs: i32,
        deathmatch: bool,
        random: &mut dyn FnMut(i32, i32) -> i32,
    ) {
        let (lo, hi) = self.attack_interval();
        self.apply_attack_time(time, epochs, deathmatch, random(lo, hi));
    }

    pub(super) fn attack_interval(&self) -> (i32, i32) {
        if self.mIsStarted {
            (self.mAttackFrequencyMin, self.mAttackFrequencyMax)
        } else {
            (self.mInitialAttackDelayMin, self.mInitialAttackDelayMax)
        }
    }

    pub(super) fn apply_attack_time(&mut self, time: u32, epochs: i32, deathmatch: bool, mut minutes: i32) {
        let (low, high);
        if !self.mIsStarted {
            minutes = minutes.wrapping_add((self.mInitialAttackDelayPerEpoch as i32).wrapping_mul(epochs as i32));
            let scale = if deathmatch { self.dm_initial_attack_modifier() } else { self.attack_delay_modifier() };
            minutes = float_to_long(scale * minutes as f32);
            low = self.mAttackDelayFloor as i32;
            high = self.mAttackDelayCeiling as i32;
        } else {
            minutes = minutes.wrapping_add(float_to_long(self.mAttackFrequencyPerEpoch * epochs as f32));
            let scale = if deathmatch { self.dm_attack_frequency_modifier() } else { self.attack_frequency_modifier() };
            minutes = float_to_long(scale * minutes as f32);
            low = self.mAttackFrequencyFloor as i32;
            high = self.mAttackFrequencyCeiling as i32;
        }
        if minutes < low {
            minutes = low;
        }
        if minutes > high {
            minutes = high;
        }
        self.mNextAttackTime = (minutes.wrapping_mul(60000) as u32).wrapping_add(time as u32) as u32;
        if self.mIsStarted {
            self.mAttackStarted = true;
        }
    }

    /// `RestoreManagers`' rebase of the saved relative times to the game clock (after the placement's restore,
    /// `rebase_expansion` once the centres' restores succeeded too).
    pub fn rebase_attack_time(&mut self, game_time: u32) {
        self.mNextAttackTime = (self.mNextAttackTime as u32).wrapping_add(game_time as u32) as u32;
    }
    pub fn rebase_expansion_time(&mut self, game_time: u32) {
        self.mNextExpansionTime = (self.mNextExpansionTime as u32).wrapping_add(game_time as u32) as u32;
    }

    /// `RestoreManagers`' fixes after the restores (`ok`: they succeeded): the attack bounds in order, an old
    /// save's squared drop-off distance (above 25) to its root, a regroup asked for.
    pub fn after_restore(&mut self, ok: bool) {
        self.mAttackFrequencyMin = self.mAttackFrequencyMin.min(self.mAttackFrequencyMax);
        self.mAttackFrequencyMax = self.mAttackFrequencyMin.max(self.mAttackFrequencyMax);
        self.mAttackFrequencyFloor = self.mAttackFrequencyFloor.min(self.mAttackFrequencyCeiling);
        self.mAttackFrequencyCeiling = self.mAttackFrequencyFloor.max(self.mAttackFrequencyCeiling);
        if ok && self.mDropOffDistance > 25 {
            self.mDropOffDistance = float_to_long((self.mDropOffDistance as f64).sqrt() as f32) as i32;
        }
        self.mRegroupPending = true;
    }

    /// `RestoreManagers`' last step: a save before 0.229 had one expansion timer (never reached: `Load` refuses it).
    pub fn old_expansion_timers(&mut self, major: u32, minor: u32) {
        if major == 0 && minor < 0xe5 {
            self.mExpansionTimerMedium = self.mExpansionTimerEasy;
            self.mExpansionTimerHard = self.mExpansionTimerEasy;
        }
    }
}

#[cfg(test)]
#[path = "player_tests.rs"]
mod tests;
