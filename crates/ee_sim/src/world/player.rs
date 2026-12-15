//! Owned simulation player and computer-player types (Phase 3 WP-B).
//!
//! Replaces the C-layout `PlayerHead` and `ComputerPlayerHead` heap allocations with plain Rust structs stored in
//! [`crate::World`] (`[Option<Box<Player>>; PlayerId::MAX_SLOTS]`), indexed by [`crate::ids::PlayerId`].

use crate::cp::fields::EeCpFields;
use crate::cp::objects::EeCpObjects;
use crate::ids::PlayerId;
use crate::units::player_civ::EeGameCivFields;
use crate::units::player_events::EeUnitsPlayerEventList;
use crate::units::player_kind::{EeUnitsPlayerKind, EeUnitsPlayerKindTag};
use crate::units::player_objects::{
    EePlayerUnitBuckets, EeUnitsPlayerNames, EeUnitsPlayerObjects, EE_UNITS_PLAYER_UNIT_BUCKETS,
};
use crate::units::player_stats::EeUnitsPlayerStatistics;
use crate::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved, EeUnitsRtsPlayerFields};

/// Computer-player state owned by a [`Player`] when AI-controlled.
#[derive(Debug, Default)]
pub struct ComputerPlayer {
    pub fields: EeCpFields,
    pub objects: EeCpObjects,
}

impl ComputerPlayer {
    /// Creates a fresh computer-player record with default fields and engine state.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Owned simulation player state (replaces the old `PlayerHead` and `ComputerPlayerHead` layouts).
#[derive(Debug)]
pub struct Player {
    /// Shared with the owning world on registration. Player callbacks may
    /// already hold a world borrow when they write a decision trace.
    pub(super) ai_session: Option<std::sync::Arc<crate::ai::Session>>,
    /// The same installation binds the game's records. AI reactions can
    /// run before a script opens or while the arena is already borrowed.
    pub(super) published_rts: Option<super::view::PublishedWorld>,
    pub kind: EeUnitsPlayerKind,
    pub rts: EeUnitsRtsPlayerFields,
    pub saved: EeUnitsPlayerSaved,
    pub fields: EeUnitsPlayerFields,
    pub objects: EeUnitsPlayerObjects,
    pub names: EeUnitsPlayerNames,
    pub buckets: EePlayerUnitBuckets,
    pub civilization: EeGameCivFields,
    pub statistics: EeUnitsPlayerStatistics,
    /// Owned player statistics series.
    pub stats_store: Box<crate::units::player_stats::EeUnitsPlayerStats>,
    pub events: EeUnitsPlayerEventList,
    /// Player-owned lists, including off-map units.
    pub lists: Option<Box<crate::units::player_lists::EeUnitsPlayerLists>>,
    /// Running, pending and finished groups in command order.
    pub group_lists: Option<crate::units::group_obj::EeUnitsPlayerGroups>,
    /// Present for computer players (`kind.mKind == EeUnitsPlayerKindTag::Computer`).
    pub computer: Option<Box<ComputerPlayer>>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            ai_session: None,
            published_rts: None,
            kind: EeUnitsPlayerKind::default(),
            rts: EeUnitsRtsPlayerFields::default(),
            saved: EeUnitsPlayerSaved::default(),
            fields: EeUnitsPlayerFields::default(),
            objects: EeUnitsPlayerObjects::default(),
            names: EeUnitsPlayerNames::default(),
            buckets: [Default::default(); EE_UNITS_PLAYER_UNIT_BUCKETS],
            civilization: EeGameCivFields::default(),
            statistics: EeUnitsPlayerStatistics::default(),
            stats_store: Box::default(),
            events: EeUnitsPlayerEventList::default(),
            lists: None,
            group_lists: None,
            computer: None,
        }
    }
}

impl Player {
    /// The configured AI switches used by this registered player's decisions and game log.
    pub fn ai_switches(&self) -> &crate::ai::switches::Switches {
        self.ai_session().switches()
    }

    pub(crate) fn ai_session(&self) -> &std::sync::Arc<crate::ai::Session> {
        self.ai_session.as_ref().expect("AI callback on unregistered player")
    }

    /// Staged and installed players share the recording of their owner.
    /// Detached construction records do not yet participate in a capture.
    pub(crate) fn recording(&self) -> Option<&std::sync::Arc<crate::app::capture::Recording>> {
        self.ai_session.as_ref().map(|session| &session.shared.recording)
    }

    /// Creates a fresh default player (plain kind, no computer-player state).
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a fresh player with computer-player state attached.
    pub fn new_computer() -> Self {
        Self { computer: Some(Box::new(ComputerPlayer::new())), ..Self::default() }
    }

    /// The player's slot id (`mPlayerID`), if within the valid `0..17` range.
    pub fn player_id(&self) -> Option<PlayerId> {
        PlayerId::new(self.rts.mPlayerID as u8)
    }

    /// Stable address of this `Box<Player>` for transitional handle callers.
    #[inline]
    pub fn as_handle(&self) -> u64 {
        std::ptr::from_ref(self) as usize as u64
    }

    /// Raw `mPlayerID` value.
    #[allow(clippy::unnecessary_cast)]
    pub fn raw_id(&self) -> u32 {
        self.rts.mPlayerID as u32
    }

    /// Whether this player is human-controlled.
    pub fn is_human(&self) -> bool {
        self.kind.mKind == EeUnitsPlayerKindTag::Human
    }

    /// Whether this player is computer-controlled.
    pub fn is_computer(&self) -> bool {
        self.kind.mKind == EeUnitsPlayerKindTag::Computer
    }

    /// Shared reference to the computer-player state, if present.
    pub fn computer(&self) -> Option<&ComputerPlayer> {
        self.computer.as_deref()
    }

    /// Mutable reference to the computer-player state, if present.
    pub fn computer_mut(&mut self) -> Option<&mut ComputerPlayer> {
        self.computer.as_deref_mut()
    }

    /// Whether this player is allied with `other` (same player, or neither is at war with the other).
    pub fn is_allied_with(&self, other: &Player) -> bool {
        let my_id = self.rts.mPlayerID as usize;
        let other_id = other.rts.mPlayerID as usize;
        std::ptr::eq(self, other)
            || (my_id < self.saved.mEnemies.len()
                && other_id < self.saved.mEnemies.len()
                && self.saved.mEnemies[other_id] == 0
                && other.saved.mEnemies[my_id] == 0)
    }

    /// Whether this player is active (not an observer, or already has a game result).
    pub fn is_active(&self) -> bool {
        !self.rts.mObserverMode || self.saved.mGameResult != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_default_and_computer() {
        let p = Player::new();
        assert!(!p.is_human());
        assert!(!p.is_computer());
        assert!(p.computer().is_none());

        let mut cp = Player::new_computer();
        cp.kind.mKind = EeUnitsPlayerKindTag::Computer;
        assert!(cp.is_computer());
        assert!(cp.computer().is_some());
        assert_eq!(cp.computer().unwrap().objects.mEngine, 1);
    }

    #[test]
    fn player_alliance_check() {
        let mut p1 = Player::new();
        p1.rts.mPlayerID = 1;
        let mut p2 = Player::new();
        p2.rts.mPlayerID = 2;
        assert!(p1.is_allied_with(&p1));
        assert!(p1.is_allied_with(&p2));
        p1.saved.mEnemies[2] = 1;
        assert!(!p1.is_allied_with(&p2));
        assert!(!p2.is_allied_with(&p1));
    }
}
