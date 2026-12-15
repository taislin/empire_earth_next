//! The player's saved state (`EEPlayer::Load` 0x565cfa, `EEPlayer::Save` 0x569c46): the plain numbers as a record the
//! C++ class derives from (`class EEPlayer : public RTSPlayer, public EeUnitsPlayerSaved`, ee/EEPlayer.h; the fields
//! keep their C++ names and types). The simulation owns the active file, stand-in upgrades
//! and units, player queues and member records. File primitives still use the
//! original FSFile overloads and read into the previous value for each
//! operation. The original's four load bodies (one per save era: minor < 0xd7, < 0xe1, < 0xe8, later) were the
//! same reads, each later era appending its own; [`load`] is that one sequence with the era's returns.
//!
//! Primitive reads operate on copies, so no player borrow survives a callback.
//! Diplomacy and chat flags are committed together with the combat table,
//! including the successfully read prefix when a file ends early.
//! Kept quirks: the results the original ignored (the upgrades' count, a real upgrade's load, `RTSPlayer`'s
//! record, the saved groups, the population count, the save's air traffic and per-id writes), `theCount`,
//! `theColumns` and the scratch words carried from one read to the next, the queued improvements' loop that runs
//! on after a failed read, the tribute rows' unsigned bounds. One difference: a count from the file past an
//! array's size (resource caps 7, tributes 10, trade and refunds 5) reads its extra words into a scratch word
//! where the original wrote past the array (every save writes 7, 2 x 5 and 5).

#![allow(non_snake_case)]
// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts to and from the i64 slot are needed there
#![allow(clippy::unnecessary_cast)]

pub use crate::world::player_fields::EeUnitsPlayerSaved;

#[cfg(not(test))]
use crate::units::player::{load_list, save_list, EeUnitsQueued};

/// One operation's values: a number (`long`/`unsigned long`/an id/a count), a float, a bool (0 or 1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsPlayerSaveIo {
    pub i: i64,
    pub f: f32,
    pub b: u8,
}

/// Address of an open save stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaveCtx(pub usize);

impl SaveCtx {
    #[inline]
    pub fn from_ptr<T>(p: *mut T) -> Self {
        Self(p as usize)
    }
    #[inline]
    pub fn as_ptr<T>(self) -> *mut T {
        core::ptr::with_exposed_provenance_mut(self.0)
    }
}

const OK: i32 = 0;
use crate::units::patrol_group::PatrolSave;

/// Slots, points and counter must all belong to the same player archive.
/// An empty list slot is absent. A nonzero but missing handle still emits
/// the default record, matching the original lookup during a partial load.
struct SavedPatrols;
impl crate::units::player::PlayerQuery for SavedPatrols {
    type Output = Vec<PatrolSave>;

    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        use crate::units::player_lists::PlayerList;
        let lists = world.player_by_handle(player).and_then(|p| p.lists.as_deref()).expect("live player for mLists");
        lists[PlayerList::Patrols]
            .iter()
            .copied()
            .filter(|&handle| handle != 0)
            .map(|handle| world.patrol_groups().get_raw(handle).map(|g| g.snapshot(world)).unwrap_or_default())
            .collect()
    }
}

/// Snapshot after saving the RTS player. The two intervening primitive
/// writes have no simulation callbacks. Release the borrow before writing
/// either field or entering the technology tree file handler.
struct SavedTree;
impl crate::units::player::PlayerQuery for SavedTree {
    type Output = (u32, Option<crate::ids::TechTreeId>);
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        (world.goal_counter(), world.player_by_handle(player).and_then(|p| p.objects.mTechnologies))
    }
}

/// Resolve the tree at each archive boundary. Delete and copy callbacks
/// may re-enter the simulation, so no tree borrow survives either call.
enum ArchiveTree {
    BeforeDelete { player: u64, goal_counter: Option<u32> },
    AfterCopy { player: u64 },
}

impl ArchiveTree {
    fn resolve(self, world: &mut crate::World) -> Option<crate::ids::TechTreeId> {
        match self {
            Self::BeforeDelete { player, goal_counter } => {
                if let Some(value) = goal_counter {
                    world.goals_mut().set_counter(value);
                }
                world.player_by_handle(player)?.objects.mTechnologies
            }
            Self::AfterCopy { player } => {
                let p = world.player_by_handle(player).expect("loading player");
                let index = p.rts.mPlayerID as i32;
                let tree = p.objects.mTechnologies.expect("live tech tree");
                let fields = world.tech_mut().tree_fields_mut(tree);
                fields.mPlayerIndex = index;
                fields.mPlayer = crate::units::player_objects::HumanPlayerHandle::from_ptr(
                    std::ptr::with_exposed_provenance_mut(player as usize),
                );
                Some(tree)
            }
        }
    }
}

/// The member records owned by the player. Keep their file order in load and save.
pub trait PlayerArchive: PlayerSaveHost {
    fn load_saved_groups(&mut self) -> i32;
    fn save_saved_groups(&mut self) -> i32;
    fn load_rts(&mut self) -> i32;
    fn save_rts(&mut self) -> i32;
    fn load_air(&mut self, index: u32) -> i32;
    fn save_air(&mut self, index: u32) -> i32;
    fn load_active(&mut self) -> i32;
    fn save_active(&mut self) -> i32;
    fn load_civ(&mut self) -> i32;
    fn save_civ(&mut self) -> i32;
    fn load_group(&mut self, index: u32) -> i32;
    fn save_group(&mut self, index: u32) -> i32;
    fn load_civfile(&mut self) -> i32;
    fn save_civfile(&mut self) -> i32;
    fn load_events(&mut self) -> i32;
    fn save_events(&mut self) -> i32;
    fn load_herd(&mut self, index: u32) -> i32;
    fn save_herd(&mut self, index: u32) -> i32;
    fn load_offmap(&mut self, index: u32) -> i32;
    fn save_offmap(&mut self, index: u32) -> i32;
    fn begin_upgrades(&mut self, line: u32);
    fn end_upgrades(&mut self);
    fn load_upgrade(&mut self, index: u32) -> i32;
    fn upgrade_slots(&mut self) -> usize;
    fn has_upgrade(&mut self, index: u32) -> bool;
    fn save_upgrade(&mut self, index: u32) -> i32;
    type Technology;
    fn tech_header(&mut self) -> (u32, Option<Self::Technology>);
    fn reset_tech(&mut self, goal_counter: Option<u32>);
    type TreeGame;
    fn load_tech(&mut self, game: Self::TreeGame) -> i32;
    fn save_tech(&mut self, tree: Self::Technology) -> i32;
    fn store_player_table(&mut self, rec: &mut Rec<'_>, enemies: [u32; 17], send_chat: [bool; 17]);
    fn clear_patrols(&mut self);
    fn load_patrol(&mut self) -> i32;
    fn patrols(&mut self) -> Vec<PatrolSave>;
    fn save_patrol(&mut self, patrol: PatrolSave) -> i32;
    fn construction_count(&mut self) -> u32;
    fn wonder_count(&mut self) -> u32;
    fn herd_count(&mut self) -> u32;
    fn construction_id(&mut self, index: u32) -> u32;
    fn push_construction(&mut self, value: i32);
    fn wonder_id(&mut self, index: u32) -> u32;
    fn push_wonder(&mut self, value: i32);
    fn clear_wonders(&mut self);
    fn resize_herds(&mut self, value: u32);
    fn resize_off_map(&mut self, value: u32);
    fn offmap_count(&mut self) -> u32;
    fn load_queue(&mut self, id: u32) -> i32;
    fn queue_len(&mut self) -> u32;
    fn queue_entry(&mut self, index: u32) -> (u32, f32);
    fn save_queue_list(&mut self, index: u32) -> i32;
}

/// Sparse class tables can have gaps at the beginning.
fn first_class(mut slot: impl FnMut(usize) -> Option<u64>) -> Option<u64> {
    (0..).map_while(&mut slot).find(|&h| h != 0)
}

/// Only the substitute upgrade propagates its read error.
fn read_upgrade(real: u64, stand_in: u64, read: impl FnOnce(u64) -> i32) -> i32 {
    if real == 0 {
        read(stand_in)
    } else {
        read(real);
        OK
    }
}

/// A successful load adds the patrol to the player before the loader drops
/// its reference. A failed load still releases the temporary group.
fn finish_patrol(result: i32, add: impl FnOnce(), release: impl FnOnce()) -> i32 {
    if result == OK {
        add();
    }
    release();
    result
}

const TYPE_PATH_POINT: u32 = 0xdf;
fn class_fits(details: Option<(u32, i32)>, complex: bool) -> bool {
    details.is_some_and(
        |(ty, flag)| if complex { ty == TYPE_PATH_POINT || flag == 1 } else { ty != TYPE_PATH_POINT && flag == 0 },
    )
}

pub trait UnitArchive: PlayerSaveHost {
    fn read_unit(&mut self, ty: u32, complex: bool) -> i32;
    /// Type id, path point flag, complex unit flag.
    fn unit_kind(&self) -> (u32, bool, bool);
    fn write_unit(&mut self) -> i32;
}

/// File primitives shared by the save readers and writers.
pub trait PlayerSaveHost {
    fn read_ulong(&mut self, v: &mut u32) -> i32;
    fn write_ulong(&mut self, v: u32) -> i32;
    fn read_long(&mut self, v: &mut i32) -> i32;
    fn write_long(&mut self, v: i32) -> i32;
    fn read_float(&mut self, v: &mut f32) -> i32;
    fn write_float(&mut self, v: f32) -> i32;
    fn read_bool(&mut self, v: &mut bool) -> i32;
    fn write_bool(&mut self, v: bool) -> i32;
}

/// Access to a player's `EeUnitsPlayerSaved` record: either via `World` by player handle (game path, releasing the
/// `World` borrow around every host call) or directly via `&mut` (unit tests).
pub enum Rec<'a> {
    Player(&'a dyn crate::world::game_hooks::GameWorld, u64),
    Direct(&'a mut EeUnitsPlayerSaved),
}

impl<'a> Rec<'a> {
    pub fn new(p: &'a mut EeUnitsPlayerSaved) -> Self {
        Rec::Direct(p)
    }
    fn get(&self) -> EeUnitsPlayerSaved {
        match self {
            Rec::Player(owner, p) => owner.inspect(|w| w.player_by_handle(*p).map(|pl| pl.saved).unwrap_or_default()),
            Rec::Direct(r) => **r,
        }
    }
    fn put(&mut self, v: &EeUnitsPlayerSaved) {
        match self {
            Rec::Player(owner, p) => {
                owner.update(|w| {
                    if let Some(pl) = w.player_by_handle_mut(*p) {
                        pl.saved = *v
                    }
                });
            }
            Rec::Direct(r) => **r = *v,
        }
    }
    /// One primitive read into a field of the record (the host call reads the file only).
    fn read<H: PlayerSaveHost + ?Sized>(
        &mut self,
        h: &mut H,
        f: impl FnOnce(&mut H, &mut EeUnitsPlayerSaved) -> i32,
    ) -> i32 {
        let mut copy = self.get();
        let r = f(h, &mut copy);
        self.put(&copy);
        r
    }
}

/// `EESaveHasLiveState` (ee/EESaveGameFiles.h): from 0.254 a save keeps every patrol group in order.
fn has_live_state(major: u32, minor: u32) -> bool {
    major > 0 || minor >= 254
}

/// `EEPlayer::Load`: the player's saved state; the read status (some reads' errors ignored, as in the original).
pub fn load<H: PlayerArchive + ?Sized>(h: &mut H, mut rec: Rec<'_>, major: u32, minor: u32, game: H::TreeGame) -> i32 {
    // the original's four bodies: era 1 < 0xd7, 2 < 0xe1, 3 < 0xe8, 4 the rest (any later major)
    let era = match (major, minor) {
        (0, m) if m < 0xd7 => 1,
        (0, m) if m < 0xe1 => 2,
        (0, m) if m < 0xe8 => 3,
        _ => 4,
    };
    let verify_line: u32 = [4282, 4610, 4960, 5331][era - 1];
    let mut rows: i32 = 0;
    let mut columns: i32 = 0;
    let mut count: u32 = 0;
    let mut goal_counter: u32 = 0;
    let mut format_version: u32 = 0;
    let mut id: u32 = 0;
    let mut scratch_long: i32 = 0;
    let mut scratch_ulong: u32 = 0;
    let mut result = OK;

    let mut i: u32 = 0;
    while i < 10 && result == OK {
        result = rec.read(h, |h, s| h.read_ulong(&mut s.mScenarioVariables[i as usize]));
        i += 1;
    }
    // the class upgrades: a real one's result is ignored, the stand-in's ends the loop
    h.read_ulong(&mut count);
    let mut upgrade_result = h.read_ulong(&mut format_version);
    h.begin_upgrades(verify_line);
    i = 0;
    while upgrade_result == OK && i < count {
        upgrade_result = h.read_ulong(&mut id);
        if upgrade_result == OK {
            upgrade_result = h.load_upgrade(id);
        }
        i += 1;
    }
    h.end_upgrades();
    h.load_rts();
    result = h.read_ulong(&mut goal_counter);
    h.reset_tech((result == OK).then_some(goal_counter));
    let mut have_tech_tree = false;
    result = h.read_bool(&mut have_tech_tree);
    if result == OK {
        if have_tech_tree {
            result = h.load_tech(game);
        }
        if result == OK {
            result = rec.read(h, |h, s| h.read_long(&mut s.mPopLimit));
        }
        if result == OK {
            result = h.read_ulong(&mut count);
        }
        if result == OK {
            i = 0;
            while i < count && result == OK {
                result = if i < 7 {
                    rec.read(h, |h, s| h.read_long(&mut s.mResourceCaps[i as usize]))
                } else {
                    h.read_long(&mut scratch_long)
                };
                i += 1;
            }
            if result == OK {
                let mut patrol_result = h.read_ulong(&mut count);
                if patrol_result == OK && count > 0 {
                    h.clear_patrols();
                    i = 0;
                    while i < count && patrol_result == OK {
                        patrol_result = h.load_patrol();
                        i += 1;
                    }
                }
            }
        }
    }
    // the original discards these results, even after a failed record
    h.load_saved_groups();
    rec.read(h, |h, s| h.read_long(&mut s.mPopulationCount));
    result = rec.read(h, |h, s| h.read_long(&mut s.mEndOfGameCount));
    let saved = rec.get();
    let mut enemies = saved.mEnemies;
    let mut send_chat = saved.mSendChatMessage;
    for (stance, chat) in enemies.iter_mut().zip(&mut send_chat) {
        if result != OK {
            break;
        }
        result = h.read_ulong(stance);
        if result == OK {
            result = h.read_bool(chat);
        }
    }
    h.store_player_table(&mut rec, enemies, send_chat);
    if result == OK {
        result = h.read_ulong(&mut count);
    }
    if result == OK {
        i = 0;
        while i < count && result == OK {
            result = h.load_air(i as u32);
            i += 1;
        }
        if result == OK {
            result = h.load_active();
        }
        if result == OK {
            result = rec.read(h, |h, s| h.read_ulong(&mut s.mCombatState));
        }
        if result == OK {
            // the saved mNumCapitols word, read and dropped
            result = h.read_ulong(&mut format_version);
        }
        if result == OK {
            result = rec.read(h, |h, s| h.read_bool(&mut s.mSharedLOS));
        }
        if result == OK {
            result = rec.read(h, |h, s| h.read_ulong(&mut s.mChatType));
        }
        if result == OK {
            result = h.load_civ();
        }
    }
    for g in 0..20 {
        if result == OK {
            result = h.load_group(g);
        }
    }
    if result == OK {
        result = h.load_civfile();
    }
    if result == OK {
        result = h.read_ulong(&mut count);
    }
    if result == OK {
        // no result test in the loop's condition: a failed read goes on to the next entry
        i = 0;
        while i < count {
            result = h.read_ulong(&mut id);
            if result == OK {
                result = h.load_queue(id);
            }
            i += 1;
        }
    }
    if result == OK {
        result = h.read_ulong(&mut count);
    }
    if result == OK {
        i = 0;
        while i < count && result == OK {
            let mut unit_id: i32 = 0;
            result = h.read_long(&mut unit_id);
            if result == OK {
                h.push_construction(unit_id);
            }
            i += 1;
        }
    }
    if result == OK {
        count = 0;
        result = h.read_ulong(&mut count);
        if result == OK {
            h.resize_herds(count);
            i = 0;
            while i < count && result == OK {
                result = h.load_herd(i as u32);
                i += 1;
            }
        }
    }
    if result == OK {
        result = h.read_long(&mut rows);
        if result == OK {
            result = h.read_long(&mut columns);
            // `unsigned long r < long theRows`: the bounds compare unsigned
            let mut r: u32 = 0;
            while r < rows as u32 {
                let mut c: u32 = 0;
                while c < columns as u32 && result == OK {
                    let at = r.wrapping_mul(5).wrapping_add(c);
                    result = if at < 10 {
                        rec.read(h, |h, s| h.read_ulong(&mut s.mTributes[at as usize]))
                    } else {
                        h.read_ulong(&mut scratch_ulong)
                    };
                    c += 1;
                }
                r = r.wrapping_add(1);
            }
        }
    }
    if result == OK {
        result = rec.read(h, |h, s| h.read_ulong(&mut s.mGameResult));
    }
    if result == OK {
        result = h.load_events();
    }
    if result == OK {
        result = rec.read(h, |h, s| h.read_float(&mut s.mHighGroundBonus));
    }
    if result == OK {
        result = rec.read(h, |h, s| h.read_float(&mut s.mHealTimer));
    }
    if result == OK {
        result = rec.read(h, |h, s| h.read_bool(&mut s.mDisconnected));
    }
    if result == OK {
        result = rec.read(h, |h, s| h.read_bool(&mut s.mCivilizationLocked));
    }
    if result == OK {
        result = rec.read(h, |h, s| h.read_bool(&mut s.mCivilizationChosen));
    }
    if result == OK {
        result = rec.read(h, |h, s| h.read_bool(&mut s.mCivUpgradesPurchased));
    }
    if era == 1 {
        return result;
    }
    if result == OK {
        count = 0;
        result = h.read_ulong(&mut count);
        if result == OK {
            h.resize_off_map(count);
            i = 0;
            while i < count && result == OK {
                result = h.load_offmap(i as u32);
                i += 1;
            }
        }
    }
    if era == 2 {
        return result;
    }
    if result == OK {
        count = 0;
        result = h.read_ulong(&mut count);
        if result == OK {
            i = 0;
            while i < count && result == OK {
                let mut unit_id: i32 = 0;
                result = h.read_long(&mut unit_id);
                if result == OK {
                    h.push_wonder(unit_id);
                }
                i += 1;
            }
        }
    }
    if major == 0 && minor < 0xe2 {
        h.clear_wonders();
    }
    if era == 3 {
        return result;
    }
    if major == 0 && minor < 0xe9 {
        let mut s = rec.get();
        s.mFreeUnitCounter = 0;
        rec.put(&s);
    } else {
        result = rec.read(h, |h, s| h.read_ulong(&mut s.mFreeUnitCounter));
    }
    if result == OK {
        if major != 0 || minor > 0xf0 {
            i = 0;
            while i < columns as u32 && result == OK {
                result = if i < 5 {
                    rec.read(h, |h, s| h.read_long(&mut s.mResourceTrade[i as usize]))
                } else {
                    h.read_long(&mut scratch_long)
                };
                i += 1;
            }
        }
        if major != 0 || minor > 0xf1 {
            i = 0;
            while i < columns as u32 && result == OK {
                result = if i < 5 {
                    rec.read(h, |h, s| h.read_long(&mut s.mInsuranceRefunds[i as usize]))
                } else {
                    h.read_long(&mut scratch_long)
                };
                i += 1;
            }
        }
        if result == OK && (major != 0 || minor >= 0xf5) {
            result = rec.read(h, |h, s| h.read_long(&mut s.mNumVitalBuildings));
        }
        if result == OK && (major != 0 || minor > 0xf5) {
            result = rec.read(h, |h, s| h.read_ulong(&mut s.mFreeUnitInterval));
        }
    }
    result
}

/// `EEPlayer::Save`: the player's state; the write status (some writes' errors ignored, as in the original).
pub fn save<H: PlayerArchive + ?Sized>(h: &mut H, rec: Rec<'_>, major: u32, minor: u32) -> i32 {
    let mut result = OK;
    let mut i: u32 = 0;
    while i < 10 && result == OK {
        result = h.write_ulong(rec.get().mScenarioVariables[i as usize]);
        i += 1;
    }
    let slots = h.upgrade_slots() as u64;
    let mut count: u64 = 0;
    for j in 0..slots {
        if h.has_upgrade(j as u32) {
            count += 1;
        }
    }
    h.write_ulong(count as u32);
    result = h.write_ulong(0x10);
    if result == OK {
        let mut u: u64 = 0;
        while u < slots && result == OK {
            if h.has_upgrade(u as u32) {
                result = h.write_ulong(u as u32);
                if result == OK {
                    result = h.save_upgrade(u as u32);
                }
            }
            u += 1;
        }
    }
    h.save_rts();
    let (goal_counter, tree) = h.tech_header();
    result = h.write_ulong(goal_counter);
    if result == OK {
        result = h.write_bool(tree.is_some());
    }
    if result == OK {
        if let Some(tree) = tree {
            result = h.save_tech(tree);
        }
        if result == OK {
            result = h.write_long(rec.get().mPopLimit);
        }
        if result == OK {
            result = h.write_ulong(7);
            if result == OK {
                let mut r = 0;
                while r < 7 && result == OK {
                    result = h.write_long(rec.get().mResourceCaps[r]);
                    r += 1;
                }
            }
            if result == OK {
                let mut patrols = h.patrols();
                if !has_live_state(major, minor) {
                    // Before 0.254, omit town routes and emit ordinary routes backwards.
                    patrols.retain(|route| !route.fields.is_town_patrol);
                    patrols.reverse();
                }
                result = h.write_ulong(patrols.len() as u32);
                for patrol in patrols {
                    if result != OK {
                        break;
                    }
                    result = h.save_patrol(patrol);
                }
            }
        }
    }
    h.save_saved_groups();
    h.write_long(rec.get().mPopulationCount);
    h.write_long(rec.get().mEndOfGameCount);
    for e in 0..17 {
        h.write_ulong(rec.get().mEnemies[e]);
        h.write_bool(rec.get().mSendChatMessage[e]);
    }
    result = h.write_ulong(4);
    if result != OK {
        return result;
    }
    i = 0;
    while i < 4 && result == OK {
        result = h.save_air(i);
        i += 1;
    }
    if result == OK {
        result = h.save_active();
    }
    if result == OK {
        result = h.write_ulong(rec.get().mCombatState);
    }
    if result == OK {
        result = h.write_long(rec.get().mNumCapitols);
    }
    if result == OK {
        result = h.write_bool(rec.get().mSharedLOS);
    }
    if result == OK {
        result = h.write_ulong(rec.get().mChatType);
    }
    if result == OK {
        result = h.save_civ();
    }
    if result == OK {
        for g in 0..20 {
            if result == OK {
                result = h.save_group(g);
            }
        }
    }
    if result == OK {
        result = h.save_civfile();
    }
    if result == OK {
        let size = h.queue_len();
        result = h.write_ulong(size as u32);
        if result == OK {
            for k in 0..size as u32 {
                let (id, value) = h.queue_entry(k);
                result = h.write_ulong(id);
                if result != OK {
                    continue;
                }
                result = h.write_float(value);
                if result == OK {
                    result = h.save_queue_list(k);
                }
            }
        }
    }
    if result == OK {
        let size = h.construction_count();
        result = h.write_ulong(size as u32);
        if result == OK {
            // every id written, the last write's result kept
            for k in 0..size as u32 {
                let unit_id = h.construction_id(k);
                result = h.write_ulong(unit_id as u32);
            }
        }
    }
    if result == OK {
        let herds = h.herd_count() as u64;
        result = h.write_ulong(herds as u32);
        let mut k = 0;
        while k < herds && result == OK {
            result = h.save_herd(k as u32);
            k += 1;
        }
    }
    if result == OK {
        result = h.write_ulong(2);
    }
    if result == OK {
        result = h.write_ulong(5);
        for direction in 0..2 {
            let mut c = 0;
            while c < 5 && result == OK {
                result = h.write_ulong(rec.get().mTributes[direction * 5 + c]);
                c += 1;
            }
        }
    }
    if result == OK {
        result = h.write_ulong(rec.get().mGameResult);
    }
    if result == OK {
        result = h.save_events();
    }
    if result == OK {
        result = h.write_float(rec.get().mHighGroundBonus);
    }
    if result == OK {
        result = h.write_float(rec.get().mHealTimer);
    }
    if result == OK {
        result = h.write_bool(rec.get().mDisconnected);
    }
    if result == OK {
        result = h.write_bool(rec.get().mCivilizationLocked);
    }
    if result == OK {
        result = h.write_bool(rec.get().mCivilizationChosen);
    }
    if result == OK {
        result = h.write_bool(rec.get().mCivUpgradesPurchased);
    }
    if result == OK {
        let offmap = h.offmap_count() as u64;
        result = h.write_ulong(offmap as u32);
        let mut k = 0;
        while k < offmap && result == OK {
            result = h.save_offmap(k as u32);
            k += 1;
        }
    }
    if result == OK {
        let wonders = h.wonder_count() as u64;
        result = h.write_ulong(wonders as u32);
        let mut k = 0;
        while k < wonders && result == OK {
            let unit_id = h.wonder_id(k as u32);
            result = h.write_ulong(unit_id as u32);
            k += 1;
        }
    }
    if result == OK {
        result = h.write_ulong(rec.get().mFreeUnitCounter);
    }
    if result == OK {
        let mut k = 0;
        while k < 5 && result == OK {
            result = h.write_long(rec.get().mResourceTrade[k]);
            k += 1;
        }
    }
    if result == OK {
        let mut k = 0;
        while k < 5 && result == OK {
            result = h.write_long(rec.get().mInsuranceRefunds[k]);
            k += 1;
        }
    }
    if result == OK {
        result = h.write_long(rec.get().mNumVitalBuildings);
    }
    if result == OK {
        result = h.write_ulong(rec.get().mFreeUnitInterval);
    }
    result
}

/// `EEPlayer::LoadUnit`: the unit's type, from 0.223 whether it was saved (none: done), whether it is complex, then the
/// unit: made on the player when its class fits the kind, else loaded into a stand-in whose id is kept. (The original's
/// two bodies by era, the earlier one passing major 0, which is its major.)
pub fn load_unit<H: UnitArchive + ?Sized>(h: &mut H, major: u32, minor: u32) -> i32 {
    let mut unit_type: u32 = 0;
    let mut result = h.read_ulong(&mut unit_type);
    if result != OK {
        return result;
    }
    if !(major == 0 && minor < 0xdf) {
        let mut saved = true;
        result = h.read_bool(&mut saved);
        if !saved || result != OK {
            return result;
        }
    }
    let mut complex = false;
    result = h.read_bool(&mut complex);
    if result != OK {
        return result;
    }

    h.read_unit(unit_type, complex)
}

/// `EEPlayer::SaveUnit`: the type, whether it is saved (not a path point before 0.254's live state), whether it is
/// complex, then the unit's own save.
pub fn save_unit<H: UnitArchive + ?Sized>(h: &mut H, major: u32, minor: u32) -> i32 {
    let (unit_type, path_point, complex) = h.unit_kind();
    let mut result = h.write_ulong(unit_type);
    if result != OK {
        return result;
    }
    let saved = !path_point || has_live_state(major, minor);
    result = h.write_bool(saved);
    if !saved {
        return result;
    }
    result = h.write_bool(complex);
    if result == OK {
        result = h.write_unit();
    }
    result
}

/// The active saved game's file and version.
#[derive(Clone, Copy)]
pub struct SaveFile {
    pub file: usize,
    pub major: u32,
    pub minor: u32,
}

#[cfg(not(test))]
struct PlayerFile<'a> {
    owner: &'a dyn crate::world::game_hooks::GameWorld,
    queued: Option<&'a mut EeUnitsQueued>,
    player: u64,
    file: SaveFile,
    dummy: u64,
    unit: u64,
}

#[cfg(not(test))]
impl PlayerSaveHost for PlayerFile<'_> {
    fn read_ulong(&mut self, v: &mut u32) -> i32 {
        crate::units::save_prim::SaveIo::read_ulong(&mut SaveCtx(self.file.file), v)
    }
    fn write_ulong(&mut self, v: u32) -> i32 {
        crate::units::save_prim::SaveIo::write_ulong(&mut SaveCtx(self.file.file), v)
    }
    fn read_long(&mut self, v: &mut i32) -> i32 {
        crate::units::save_prim::SaveIo::read_long(&mut SaveCtx(self.file.file), v)
    }
    fn write_long(&mut self, v: i32) -> i32 {
        crate::units::save_prim::SaveIo::write_long(&mut SaveCtx(self.file.file), v)
    }
    fn read_float(&mut self, v: &mut f32) -> i32 {
        crate::units::save_prim::SaveIo::read_float(&mut SaveCtx(self.file.file), v)
    }
    fn write_float(&mut self, v: f32) -> i32 {
        crate::units::save_prim::SaveIo::write_float(&mut SaveCtx(self.file.file), v)
    }
    fn read_bool(&mut self, v: &mut bool) -> i32 {
        crate::units::save_prim::SaveIo::read_bool(&mut SaveCtx(self.file.file), v)
    }
    fn write_bool(&mut self, v: bool) -> i32 {
        crate::units::save_prim::SaveIo::write_bool(&mut SaveCtx(self.file.file), v)
    }
}
#[cfg(not(test))]
#[path = "player_archive.rs"]
mod archive;
#[cfg(not(test))]
fn verify(value: u32) {
    ee_base::error::verify(r"C:\EEX\Empire Earth\Player\EEPlayer.cpp", value, "false");
}

/// Load into a detached queue, then publish it even on a partial load. No
/// world borrow survives entry to a member's own file transfer.
#[cfg(not(test))]
pub fn player_load(
    owner: &dyn crate::world::game_hooks::GameWorld,
    player: u64,
    file: SaveFile,
    game: impl crate::tech::nodes::TechGame + 'static,
) -> i32 {
    let mut queued =
        owner.inspect(|w| w.player_by_handle(player).map(|pl| pl.fields.mQueued.clone()).unwrap_or_default());
    let r = load(
        &mut PlayerFile { owner, queued: Some(&mut queued), player, file, dummy: 0, unit: 0 },
        Rec::Player(owner, player),
        file.major,
        file.minor,
        std::sync::Arc::new(game),
    );
    owner.update(|w| {
        if let Some(pl) = w.player_by_handle_mut(player) {
            pl.fields.mQueued = queued
        }
    });
    r
}

#[cfg(not(test))]
pub fn player_save(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, file: SaveFile) -> i32 {
    let mut queued =
        owner.inspect(|w| w.player_by_handle(player).map(|pl| pl.fields.mQueued.clone()).unwrap_or_default());
    save(
        &mut PlayerFile { owner, queued: Some(&mut queued), player, file, dummy: 0, unit: 0 },
        Rec::Player(owner, player),
        file.major,
        file.minor,
    )
}

/// Save a selected unit or load a new unit into the player's pending list.
#[cfg(not(test))]
pub(super) fn player_unit(
    owner: &dyn crate::world::game_hooks::GameWorld,
    player: u64,
    file: SaveFile,
    unit: Option<u64>,
) -> i32 {
    let mut h = PlayerFile { owner, queued: None, player, file, dummy: 0, unit: unit.unwrap_or(0) };
    if unit.is_some() {
        save_unit(&mut h, file.major, file.minor)
    } else {
        load_unit(&mut h, file.major, file.minor)
    }
}

#[cfg(test)]
#[path = "player_save_tests.rs"]
mod tests;
