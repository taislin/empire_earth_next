//! The player's plain members as Rust records the C++ classes derive from: `RTSPlayer`'s
//! ([`EeUnitsRtsPlayerFields`], R5b.4 round 29: `class RTSPlayer : public EeUnitsRtsPlayerFields`), `EEPlayer`'s
//! saved numbers ([`EeUnitsPlayerSaved`]) and its other members ([`EeUnitsPlayerFields`], the player lane's round 1:
//! `class EEPlayer : public RTSPlayer, public EeUnitsPlayerSaved, public EeUnitsPlayerFields`, ee/EEPlayer.h), with
//! the two Rust objects the last one points to ([`EeUnitsQueued`], [`EeUnitsPlayerWonders`]). The fields keep their
//! C++ names, types and order. The loads, saves and bodies over them are ee_sim::units' (rts_player_save.rs,
//! player_save.rs, player.rs, player_units.rs).

#![allow(non_snake_case)]

use std::collections::BTreeMap;
use std::mem::offset_of;

/// Player `p`'s records in place (`p` an `EEPlayer*` address, as a [`crate::world::PlayerView`]'s handle), through
/// its head ([`EePlayerHead`]): the Rust callers that write a player's plain members, or read them outside a view,
/// take these (no host case, no bridge, no registered offset).
pub fn rts_of(p: u64) -> *mut EeUnitsRtsPlayerFields {
    std::ptr::with_exposed_provenance_mut((p as usize).wrapping_add(offset_of!(EePlayerHead, rts)))
}

/// Read a live player's RTS and saved fields without retaining the world borrow.
/// The callback must not call back into the world.
pub fn with_player_fields<R>(
    player: u64,
    visit: impl FnOnce(&EeUnitsRtsPlayerFields, &EeUnitsPlayerSaved) -> R,
) -> Option<R> {
    crate::units::player::with_player(player, |p| visit(&p.rts, &p.saved))
}

/// Visit the computer state owned by this player while its AI is linked.
/// The callback must not call back into the world.
pub fn with_computer_fields_mut<R>(
    player: u64,
    visit: impl FnOnce(&mut crate::cp::fields::EeCpFields) -> R,
) -> Option<R> {
    crate::units::player::with_player_mut(player, |p| {
        if p.objects.mComputerPlayer.raw() as u64 != player {
            return None;
        }
        Some(visit(&mut p.computer_mut()?.fields))
    })
    .flatten()
}

/// Borrow the player's saved and transient fields together for one local operation.
/// The callback must not call back into the world.
pub fn with_player_fields_mut<R>(
    player: u64,
    visit: impl FnOnce(&mut EeUnitsPlayerSaved, &mut EeUnitsPlayerFields) -> R,
) -> Option<R> {
    crate::units::player::with_player_mut(player, |p| visit(&mut p.saved, &mut p.fields))
}

pub fn saved_of(p: u64) -> *mut EeUnitsPlayerSaved {
    std::ptr::with_exposed_provenance_mut((p as usize).wrapping_add(offset_of!(EePlayerHead, saved)))
}
pub use crate::units::player_objects::{objects_of, EePlayerHead};

/// The directed enemy flag and bilateral alliance are separate. A player
/// may see shared terrain only when both players have enabled it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Relation {
    pub allied: bool,
    pub enemy: bool,
    pub shared_sight: bool,
}

struct Toward(u64);
impl crate::units::player::PlayerQuery for Toward {
    type Output = Relation;
    fn read(self, w: &crate::World, player: u64) -> Relation {
        let Some((a, b)) = w.player_by_handle(player).zip(w.player_by_handle(self.0)) else {
            return Relation { allied: player == self.0, ..Relation::default() };
        };
        let allied = a.is_allied_with(b);
        Relation {
            allied,
            enemy: a.saved.mEnemies.get(b.rts.mPlayerID as usize).is_some_and(|&value| value != 0),
            shared_sight: allied && a.saved.mSharedLOS && b.saved.mSharedLOS,
        }
    }
}

pub fn relation(player: u64, other: u64) -> Relation {
    use crate::units::player::PlayerQuery;
    Toward(other).query(player)
}

/// `RTSPlayer`'s plain members, in the class's order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsRtsPlayerFields {
    /// the next unit id's low 24 bits (saved)
    pub mNextUniqueID: u32,
    /// the player's index (saved)
    pub mPlayerID: u32,
    /// its units (saved)
    pub mUnitCount: u32,
    /// the lobby slot (0xff none; not saved)
    pub mSlot: u8,
    /// sees the whole map (saved; cleared for 0.207 and older)
    pub mSeesAll: bool,
    /// keeps a visibility map (saved)
    pub mSaveVisMap: bool,
    /// an observer (saved)
    pub mObserverMode: bool,
}

/// `EEPlayer`'s saved numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsPlayerSaved {
    /// the scenario's player variables (zeroed together; saved)
    pub mScenarioVariables: [u32; 10],
    /// non-zero: at war with that player (calamity targets; the store's diplomacy table)
    pub mEnemies: [u32; 17],
    /// the tributes given and received by resource (two rows of 5)
    pub mTributes: [u32; 10],
    /// 0..3 (the chat form's radio buttons 3, 2, 4, 5)
    pub mChatType: u32,
    pub mCombatState: u32,
    pub mGameResult: u32,
    pub mFreeUnitCounter: u32,
    pub mFreeUnitInterval: u32,
    /// indexed by a resource (2..6 used)
    pub mResourceCaps: [i32; 7],
    pub mPopLimit: i32,
    pub mPopulationCount: i32,
    pub mEndOfGameCount: i32,
    /// written, never read back (a load reads and drops the word)
    pub mNumCapitols: i32,
    /// indexed by a resource 2..6 as `[resource - 2]`
    pub mResourceTrade: [i32; 5],
    pub mInsuranceRefunds: [i32; 5],
    pub mNumVitalBuildings: i32,
    pub mHighGroundBonus: f32,
    pub mHealTimer: f32,
    pub mSendChatMessage: [bool; 17],
    pub mSharedLOS: bool,
    pub mDisconnected: bool,
    pub mCivilizationLocked: bool,
    pub mCivilizationChosen: bool,
    pub mCivUpgradesPurchased: bool,
}

/// The queued improvements: per unit type the running timer (`first`) and the improvements in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EeUnitsQueued {
    pub map: BTreeMap<u32, (f32, Vec<u32>)>,
}

impl EeUnitsQueued {
    /// `operator[]`: the entry, made (0, empty) if absent.
    pub fn entry(&mut self, key: u32) -> &mut (f32, Vec<u32>) {
        self.map.entry(key).or_insert((0.0, Vec::new()))
    }
}

/// `EEPlayer`'s other members.
#[derive(Clone, Debug, PartialEq)]
pub struct EeUnitsPlayerFields {
    /// `kNoUnitClass` (0xffffffff): none; a unit class table index
    pub mHackUnitClass: u32,
    pub mConversionFactor: f32,
    /// the tribute fee (0.4)
    pub mTributeFee: f32,
    pub mMaxStartingCitizens: i32,
    /// the damage taken from each player
    pub mDamageFrom: [i32; 17],
    pub mNumAttacks: i32,
    pub mLastAcknowledgementTime: i32,
    pub mLastAcknowledgedGroup: i32,
    pub mHeroLimit: i32,
    pub mMiningLimit: i32,
    pub mLAF0: i32,
    pub mShareBonus: i32,
    pub mPopulationLimitBonus: i32,
    pub mNumHeroes: i32,
    pub mNumHeroesInProduction: i32,
    pub mNumTeleporters: i32,
    pub mAreaConversion: bool,
    pub mBB42: bool,
    pub mBB44: bool,
    pub mInstantBuild: bool,
    pub mHealsUnits: bool,
    pub mBehindFirewall: bool,
    pub mEarthquakeShaken: bool,
    pub mShiftMode: bool,
    pub mJITManufacturing: bool,
    /// the queued improvements
    pub mQueued: EeUnitsQueued,
    /// the wonders' types and powers (player_units.rs)
    pub mWonderState: EeUnitsPlayerWonders,
}

impl Default for EeUnitsPlayerFields {
    /// zeros and empty queue/wonders (`Reset` sets the C++ values)
    fn default() -> Self {
        EeUnitsPlayerFields {
            mHackUnitClass: 0,
            mConversionFactor: 0.0,
            mTributeFee: 0.0,
            mMaxStartingCitizens: 0,
            mDamageFrom: [0; 17],
            mNumAttacks: 0,
            mLastAcknowledgementTime: 0,
            mLastAcknowledgedGroup: 0,
            mHeroLimit: 0,
            mMiningLimit: 0,
            mLAF0: 0,
            mShareBonus: 0,
            mPopulationLimitBonus: 0,
            mNumHeroes: 0,
            mNumHeroesInProduction: 0,
            mNumTeleporters: 0,
            mAreaConversion: false,
            mBB42: false,
            mBB44: false,
            mInstantBuild: false,
            mHealsUnits: false,
            mBehindFirewall: false,
            mEarthquakeShaken: false,
            mShiftMode: false,
            mJITManufacturing: false,
            mQueued: EeUnitsQueued::default(),
            mWonderState: EeUnitsPlayerWonders::default(),
        }
    }
}

/// The wonders' Rust state: the count of the player's wonders per unit type (`mWonderTypeCounts`) and the powers
/// they grant, in the order granted (`mWonderPowers`: a power once per wonder type that grants it).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EeUnitsPlayerWonders {
    pub counts: BTreeMap<i32, i32>,
    pub powers: Vec<i32>,
}

#[cfg(test)]
mod tests {
    use super::relation;
    use crate::ids::PlayerId;
    use crate::world::game_hooks::with_world_mut;
    use crate::world::player::Player;

    #[test]
    fn saved_allies_are_resolved_before_install_even_when_slots_are_occupied() {
        let one = PlayerId::new(1).unwrap();
        let two = PlayerId::new(2).unwrap();
        let (a, b) = with_world_mut(|w| {
            let mut a = Box::new(Player::new());
            a.rts.mPlayerID = 1;
            let mut b = Box::new(Player::new_computer());
            b.rts.mPlayerID = 2;
            (w.register_unplaced_player(a), w.register_unplaced_player(b))
        });
        assert!(relation(a, b).allied);
        with_world_mut(|w| {
            let mut old = Box::new(Player::new());
            old.rts.mPlayerID = 1;
            old.saved.mEnemies[2] = 1;
            w.set_player(one, old);
            w.stage_player(one, a as usize);
            w.stage_player(two, b as usize);
        });
        assert!(relation(b, a).allied);
        with_world_mut(|w| {
            w.install_player_from_handle(one, a);
            w.install_player_from_handle(two, b);
        });
        assert!(relation(a, b).allied);
        with_world_mut(|w| w.player_mut(two).unwrap().saved.mEnemies[1] = 1);
        assert!(!relation(a, b).allied);
        assert!(!relation(a, b).enemy);
        assert!(relation(b, a).enemy);
        assert!(relation(0, 0).allied);
        with_world_mut(|w| {
            w.player_mut(two).unwrap().saved.mEnemies[1] = 0;
            w.player_mut(two).unwrap().saved.mSharedLOS = true;
            w.player_mut(one).unwrap().saved.mSharedLOS = false;
        });
        assert!(!relation(a, b).shared_sight);
        with_world_mut(|w| w.player_mut(one).unwrap().saved.mSharedLOS = true);
        assert!(relation(a, b).shared_sight);
        with_world_mut(|w| w.clear());
    }
}
