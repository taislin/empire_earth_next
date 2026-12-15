//! `EEPlayer`'s pointer members (and, round 6, its two colours) as a Rust record ([`EeUnitsPlayerObjects`], the data records pilot, player/tech
//! round 5): the fourth record base of `class EEPlayer` (ee/EEPlayer.h), after [`EeUnitsRtsPlayerFields`],
//! [`EeUnitsPlayerSaved`] and [`EeUnitsPlayerFields`] (world player_fields.rs). The members keep their C++ names,
//! types (cbindgen writes the opaque `EeCxx*` as `class X`) and order; C++ reads and writes them as before.
//!
//! [`EePlayerHead`] is the start of every `EEPlayer` (the vtable pointer, then the four record bases): Rust reads a
//! player's records through it instead of registered offsets. `EEWorldLayout.cpp` checks at start-up that the
//! compiler put the bases where the head says (`ee_world_record_bases_check`, world heads.rs).

#![allow(non_snake_case)]

use crate::units::obj_fields::EeCxxPlayer;
use crate::wide_text::WideText;
use crate::world::unit_fields::{
    EeCxxComputerPlayer, EeCxxGroup, EeCxxRtsUnit, EeCxxSelectedGroup, EeCxxUnit, EeCxxUnitClassUpgrade, EeCxxUnitSet,
};
use ee_base::math::types::GeColor;
use ee_base::ustring::{ustring_load, ustring_save, EeUString};

/// The saved (hot-key) groups: one per digit key and the extra ones (`mGroups`)
pub const EE_UNITS_PLAYER_HOT_KEY_GROUPS: usize = 20;
/// The air traffic controls, one per airport kind (`mAirTraffic`, indexed by a class's `mAirTrafficType - 1`)
pub const EE_UNITS_PLAYER_AIR_TRAFFIC: usize = 4;

pub(crate) use crate::world::unit_class_fields::define_opaque_handle as define_player_handle;

define_player_handle! {
    /// Opaque handle to a player's linked `EEUnit` (`mFirstUnit`, `mLastUnit`).
    UnitPtrHandle => EeCxxUnit;
    /// Opaque handle to a player hot-key `EEGroup`.
    GroupHandle => EeCxxGroup;
    /// Opaque handle to a `EEComputerPlayer`.
    ComputerPlayerHandle => EeCxxComputerPlayer;
    /// Opaque handle to a human `EEPlayer`.
    HumanPlayerHandle => EeCxxPlayer;
    /// Opaque handle to a `EESelectedGroup`.
    SelectedGroupHandle => EeCxxSelectedGroup;
    /// A unit set's id (`app::unit_sets::set_handle`: its table index + 1; not an address).
    UnitSetHandle => EeCxxUnitSet;
    /// Opaque handle to an `RTSUnit` (`mViewedUnit`, `mSelectedViewedUnit`).
    RtsUnitHandle => EeCxxRtsUnit;
    /// Opaque handle to the player's `mUnitClassUpgrades` array.
    UnitClassUpgradesHandle => *mut EeCxxUnitClassUpgrade;
}

/// A player's owned narrow civilization filename. A missing record in an
/// unconstructed player ignores writes and consumes no file data.
#[derive(Debug, Default)]
pub struct CivilizationFile(Option<Vec<u8>>);

impl CivilizationFile {
    pub fn allocated() -> Self {
        Self(Some(Vec::new()))
    }

    pub fn assign_bytes(&mut self, bytes: &[u8]) {
        if let Some(text) = self.0.as_mut() {
            text.clear();
            text.extend_from_slice(bytes.split(|b| *b == 0).next().unwrap_or_default());
        }
    }

    pub fn bytes_vec(&self) -> Vec<u8> {
        self.0.clone().unwrap_or_default()
    }

    pub fn load(&mut self, file: &mut dyn ee_base::fs::FsFile) -> i32 {
        let Some(text) = self.0.as_mut() else { return 0 };
        let mut record = EeUString::new();
        let status = ustring_load(&mut record, file);
        text.clear();
        text.extend_from_slice(record.as_bytes());
        record.free_buffer();
        status
    }

    pub fn save(&self, file: &mut dyn ee_base::fs::FsWrite) -> i32 {
        let Some(text) = self.0.as_ref() else { return 0 };
        let mut record = EeUString::from_bytes(text);
        let status = ustring_save(&record, file);
        record.free_buffer();
        status
    }
}

/// `EEPlayer`'s plain handle members.
#[derive(Clone, Debug, PartialEq)]
pub struct EeUnitsPlayerObjects {
    /// its units, linked through `RTSUnit::mNext` (`RTSPlayer::RemoveKilledUnits` fixes both ends)
    pub mFirstUnit: UnitPtrHandle,
    pub mLastUnit: UnitPtrHandle,
    /// the saved (hot-key) groups, indexed by a byte
    pub mGroups: [GroupHandle; EE_UNITS_PLAYER_HOT_KEY_GROUPS],
    /// non-null for a computer player (its `EEComputerPlayer`), for a human player (itself; player/tech round 9:
    /// EEHumanPlayer is folded into EEPlayer)
    pub mComputerPlayer: ComputerPlayerHandle,
    pub mHumanPlayer: HumanPlayerHandle,
    /// the selection the messages act on, the selected group
    pub mActiveGroup: SelectedGroupHandle,
    pub mSelectedGroup: SelectedGroupHandle,
    /// the unit types its healing heals (`ComputeLoadDistance`)
    pub mHealedUnitSet: UnitSetHandle,
    /// the air traffic controls (atc.rs)
    pub mAirTraffic: [Option<crate::ids::AtcId>; EE_UNITS_PLAYER_AIR_TRAFFIC],
    /// its tech tree
    pub mTechnologies: Option<crate::ids::TechTreeId>,
    /// the unit the interface views, and the selected one (referenced)
    pub mViewedUnit: RtsUnitHandle,
    pub mSelectedViewedUnit: RtsUnitHandle,
    /// the player's colour (saved; `SetColor`), and its shade (0.6 of it): `GEColor`s, (1, 1, 1) as constructed
    pub mColor: GeColor,
    pub mShadeColor: GeColor,
    /// one stats object per unit class (`mUnitClassUpgrades[i]`, `EEUnitClassUpgrade*`; was a `std::vector`),
    /// resized by `Reset` and cleared on destroy.
    pub upgrades: Vec<u64>,
}

/// `GEColor()`: (1, 1, 1)
const WHITE: GeColor = GeColor { red: 1.0, green: 1.0, blue: 1.0 };

impl Default for EeUnitsPlayerObjects {
    /// every handle null, the colours white (the constructors' state before `Reset`)
    fn default() -> Self {
        EeUnitsPlayerObjects {
            mFirstUnit: UnitPtrHandle::NONE,
            mLastUnit: UnitPtrHandle::NONE,
            mGroups: [GroupHandle::NONE; EE_UNITS_PLAYER_HOT_KEY_GROUPS],
            mComputerPlayer: ComputerPlayerHandle::NONE,
            mHumanPlayer: HumanPlayerHandle::NONE,
            mActiveGroup: SelectedGroupHandle::NONE,
            mSelectedGroup: SelectedGroupHandle::NONE,
            mHealedUnitSet: UnitSetHandle::NONE,
            mAirTraffic: [None; EE_UNITS_PLAYER_AIR_TRAFFIC],
            mTechnologies: None,
            mViewedUnit: RtsUnitHandle::NONE,
            mSelectedViewedUnit: RtsUnitHandle::NONE,
            mColor: WHITE,
            mShadeColor: WHITE,
            upgrades: Vec::new(),
        }
    }
}

/// `EEPlayer`'s strings (player/tech round 7).
#[repr(C)]
#[derive(Debug)]
pub struct EeUnitsPlayerNames {
    /// the player's name (saved; the chat log compares senders with it)
    pub mName: WideText,
    /// the civilization file it plays (saved)
    pub mCivilizationFile: CivilizationFile,
    /// a human player's own name ("" as made; was EEHumanPlayer's member: the network's player name)
    pub mHumanName: WideText,
}

impl Default for EeUnitsPlayerNames {
    /// null handles (no text: the test fakes' state; the constructors make the records)
    fn default() -> Self {
        EeUnitsPlayerNames {
            mName: WideText::null(),
            mCivilizationFile: CivilizationFile::default(),
            mHumanName: WideText::null(),
        }
    }
}

/// `RTSUnitBucket`: the first unit of the bucket's chain and its count.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRtsUnitBucket {
    pub first: usize,
    pub count: u32,
}

/// `EEPlayer::mUnitBuckets`: the units whose id & 0x7f is the bucket's index (a head's member type: one name).
pub type EePlayerUnitBuckets = [EeRtsUnitBucket; EE_UNITS_PLAYER_UNIT_BUCKETS];

/// The number of `EEPlayer::mUnitBuckets`.
pub const EE_UNITS_PLAYER_UNIT_BUCKETS: usize = 128;

/// Reset the series owned by this player without following the compatibility
/// pointer exported to the game.
pub(crate) fn clear_statistics(pl: &mut crate::world::Player) {
    pl.statistics.mName.assign_str("");
    pl.statistics.mEndTime = 0;
    pl.stats_store.clear();
}

/// Debit a human directly. Return true when the computer-player virtual must
/// run instead, after the caller releases its mutable player borrow.
pub(crate) fn take_resource(pl: &mut crate::world::Player, resource: i64, amount: i32) -> bool {
    if !pl.objects.mComputerPlayer.is_null() {
        return true;
    }
    pl.saved.mResourceCaps[resource as usize] -= amount;
    false
}

/// The denial chat and the synchronization draw belong to the same game.
/// Keep owned names and the stream across both reentrant sends.
pub struct CivRefusal {
    pub requester: Vec<u8>,
    pub local: Vec<u8>,
    pub random: std::sync::Arc<ee_base::random::RandomStream>,
}

struct RefusalNames(u64);

impl super::player::PlayerQuery for RefusalNames {
    type Output = CivRefusal;
    fn read(self, world: &crate::World, requester: u64) -> CivRefusal {
        let name = |handle| world.player_by_handle(handle).map(|p| p.names.mName.bytes_vec()).unwrap_or_default();
        CivRefusal { requester: name(requester), local: name(self.0), random: world.shared.random.clone() }
    }
}

impl CivRefusal {
    pub fn snapshot(requester: u64, local: u64) -> Self {
        use super::player::PlayerQuery;
        RefusalNames(local).query(requester)
    }
}

enum PlayerText {
    Name,
    HumanName,
    Civilization,
    CivilizationFile,
}

impl PlayerText {
    fn copy(self, player: u64) -> Vec<u8> {
        crate::units::player::with_player(player, |pl| match self {
            Self::Name => pl.names.mName.bytes_vec(),
            Self::HumanName => pl.names.mHumanName.bytes_vec(),
            Self::Civilization => pl.civilization.mName.bytes_vec(),
            Self::CivilizationFile => pl.names.mCivilizationFile.bytes_vec(),
        })
        .unwrap_or_default()
    }
}

/// Resolve the world-owned player once. The returned value cannot borrow
/// the player's records. Finish the update before applying game callbacks.
fn edit_profile<R>(player: u64, edit: impl FnOnce(&mut crate::world::player::Player) -> R) -> Option<R> {
    crate::units::player::with_player_mut(player, edit)
}

/// Read a snapshot without lending out any part of the player.
pub fn with_player_civ<R>(
    player: u64,
    read: impl FnOnce(u32, &crate::units::player_civ::EeGameCivFields) -> R,
) -> Option<R> {
    crate::units::player::with_player(player, |pl| read(pl.rts.mPlayerID, &pl.civilization))
}

/// The civilization's owner id and its data come from the same live player.
pub fn with_player_civ_mut<R>(
    player: u64,
    edit: impl FnOnce(u32, &mut crate::units::player_civ::EeGameCivFields) -> R,
) -> Option<R> {
    edit_profile(player, |pl| edit(pl.rts.mPlayerID, &mut pl.civilization))
}

/// Player `p`'s name (`GetName()`; empty for 0 or a player the world does not hold).
pub fn player_name(p: u64) -> Vec<u8> {
    PlayerText::Name.copy(p)
}

/// The human participant name, independent of the scenario player name.
pub fn human_name(p: u64) -> Vec<u8> {
    PlayerText::HumanName.copy(p)
}

/// The civilization's display name is independent of the scenario filename.
pub fn civilization_name(p: u64) -> Vec<u8> {
    PlayerText::Civilization.copy(p)
}

/// Change the saved scenario name of a world-owned player.
pub fn set_player_name(p: u64, name: &[u8]) {
    edit_profile(p, |pl| pl.names.mName.assign_bytes(name));
}

/// Copy the scenario civilization filename while the player is borrowed.
pub fn player_civ_file(p: u64) -> Vec<u8> {
    PlayerText::CivilizationFile.copy(p)
}

/// Store the editor's choice. Clearing a civilization also refunds its purchased upgrades.
pub fn set_player_civ_file(p: u64, file: &[u8]) {
    edit_profile(p, |pl| assign_civ_file(pl, file));
}

fn assign_civ_file(pl: &mut crate::world::player::Player, file: &[u8]) {
    if file.is_empty() {
        let civ = &mut pl.civilization;
        crate::units::player_civ::ee_civ_upgrades_clear(&mut civ.mPurchasedUpgrades);
        civ.mAvailablePoints = civ.mMaxPoints;
    }
    pl.names.mCivilizationFile.assign_bytes(file);
}

/// Player `p`'s strings in place.
pub fn names_of(p: u64) -> *mut EeUnitsPlayerNames {
    (p as usize).wrapping_add(std::mem::offset_of!(EePlayerHead, names)) as *mut EeUnitsPlayerNames
}

/// The start of an `EEPlayer`: its vtable pointer, then the five record bases (world heads.rs `PlayerHead`, which
/// `EEWorldLayoutRegister` checks at start-up).
pub use crate::world::heads::PlayerHead as EePlayerHead;

/// Player `p`'s head (`p` an `EEPlayer*` address, a [`crate::world::PlayerView`]'s handle).
pub fn head_of(p: u64) -> *mut EePlayerHead {
    p as usize as *mut EePlayerHead
}

/// Player `p`'s pointer members in place.
pub fn objects_of(p: u64) -> *mut EeUnitsPlayerObjects {
    (p as usize).wrapping_add(std::mem::offset_of!(EePlayerHead, objects)) as *mut EeUnitsPlayerObjects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_statistics_resets_the_owned_store_with_no_legacy_pointer() {
        let mut player = crate::world::Player::new();
        player.statistics.mName = crate::wide_text::WideText::from_bytes(b"player");
        player.statistics.mEndTime = 12;
        player.stats_store.set(3, 17, 5, 0);
        assert_eq!(player.stats_store.last(3), 17);
        clear_statistics(&mut player);
        assert_eq!(player.stats_store.last(3), 0);
        assert_eq!(player.statistics.mName.length(), 0);
        assert_eq!(player.statistics.mEndTime, 0);
    }

    #[test]
    fn only_the_human_resource_path_debits_before_dispatch() {
        let mut player = crate::world::Player::new();
        player.saved.mResourceCaps[2] = 43;
        assert!(!take_resource(&mut player, 2, 7));
        assert_eq!(player.saved.mResourceCaps[2], 36);
        player.objects.mComputerPlayer = ComputerPlayerHandle::from_raw(1);
        assert!(take_resource(&mut player, 2, 7));
        assert_eq!(player.saved.mResourceCaps[2], 36);
    }

    #[test]
    fn civilization_filename_saves_narrow_bytes_and_decodes_legacy_text_on_load() {
        #[derive(Default)]
        struct NameFile {
            size: u32,
            text: Vec<u8>,
        }
        impl ee_base::fs::FsWrite for NameFile {
            fn write_u32(&mut self, n: u32) -> i32 {
                self.size = n;
                0
            }
            fn write_bytes(&mut self, data: &[u8]) -> (i32, u32) {
                self.text = data.to_vec();
                (0, data.len() as u32)
            }
        }
        impl ee_base::fs::FsFile for NameFile {
            fn read_u32(&mut self, n: &mut u32) -> i32 {
                *n = self.size;
                0
            }
            fn read_bytes(&mut self, out: &mut [u8]) -> (i32, u32) {
                out[..self.text.len()].copy_from_slice(&self.text);
                (0, self.text.len() as u32)
            }
        }
        let mut file = NameFile::default();
        let mut name = CivilizationFile::default();
        name.assign_bytes(b"ignored");
        assert_eq!(name.save(&mut file), 0);
        assert_eq!(file.size, 0);
        let mut name = CivilizationFile::allocated();
        name.assign_bytes(b"a\xff\0ignored");
        assert_eq!(name.save(&mut file), 0);
        assert_eq!(file.size, 3);
        assert_eq!(file.text, b"a\xff\0");
        name.assign_bytes(b"other");
        assert_eq!(name.load(&mut file), 0);
        // UString decodes invalid UTF-8 as Windows-1252 on load.
        assert_eq!(name.bytes_vec(), "aÿ".as_bytes());
        file.text.pop();
        assert_ne!(name.load(&mut file), 0);
        assert!(name.bytes_vec().is_empty());
    }

    #[test]
    fn clearing_the_civilization_refunds_purchased_upgrades_only() {
        let mut player = crate::world::player::Player::default();
        player.civilization.mMaxPoints = 100;
        player.civilization.mAvailablePoints = 40;
        player.civilization.mPurchasedUpgrades.push(10);
        player.civilization.mDeferredUpgrades.push(11);
        assign_civ_file(&mut player, b"new.civ");
        assert_eq!(player.civilization.mAvailablePoints, 40);
        assert_eq!(player.civilization.mPurchasedUpgrades.as_slice(), &[10]);
        assign_civ_file(&mut player, b"");
        assert_eq!(player.civilization.mAvailablePoints, 100);
        assert_eq!(player.civilization.mPurchasedUpgrades.mCount, 0);
        assert!(player.civilization.mPurchasedUpgrades.as_slice().is_empty());
        assert_eq!(player.civilization.mDeferredUpgrades.as_slice(), &[11]);
    }

    #[test]
    fn refusal_keeps_the_names_and_stream_across_chat_callbacks() {
        use crate::units::player::PlayerQuery;
        let mut game = crate::World::new();
        let mut requester = Box::<crate::world::Player>::default();
        requester.names.mName = WideText::new();
        requester.names.mName.assign_bytes(b"requester");
        let remote = game.register_unplaced_player(requester);
        let mut local = Box::<crate::world::Player>::default();
        local.names.mName = WideText::new();
        local.names.mName.assign_bytes(b"local");
        let current = game.register_unplaced_player(local);
        let snapshot = RefusalNames(current).read(&game, remote);
        let random = game.shared.random.clone();
        drop(game);
        assert_eq!(snapshot.requester, b"requester");
        assert_eq!(snapshot.local, b"local");
        assert!(std::sync::Arc::ptr_eq(&snapshot.random, &random));
    }

    #[test]
    fn missing_player_text_is_empty_and_ignores_assignments() {
        assert!(with_player_civ_mut::<()>(0, |_, _| panic!("missing player")).is_none());
        set_player_name(0, b"absent");
        set_player_civ_file(0, b"absent.civ");
        assert!(player_name(0).is_empty());
        assert!(human_name(0).is_empty());
        assert!(civilization_name(0).is_empty());
        assert!(player_civ_file(0).is_empty());
    }

    #[test]
    fn default_player_objects_have_white_colors() {
        let o = EeUnitsPlayerObjects::default();
        assert_eq!(o.mColor, WHITE);
        assert_eq!(o.mShadeColor, WHITE);
        assert!(o.mFirstUnit.is_null());
        assert!(o.mComputerPlayer.is_null());
    }
}
