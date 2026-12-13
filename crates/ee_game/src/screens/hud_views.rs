//! The HUD hosts' plain world reads answered from `ee_sim::world`'s views (the UI thread lane, round 1) instead of
//! their C++ cases: the main panel group's (`EEUIFMGMainGroup.cpp`, `ee_screenscpp_main_group`), the icon bar's and
//! the portrait's (`EEUICUnitIconBar.cpp`, `EEUICPortrait.cpp`: their `RustOp`s), the improvement button's
//! (`EEUIBUpgrade.cpp`), the command buttons' (`EEUIFMGStatusButton.cpp`'s `EEStatusButtonOp`), the main game form's
//! (`EEUIFMainGame.cpp`) and the status box's view of the selected unit (`EEUIFMGStatusBox.cpp`'s
//! `EEStatusBoxView`). Each answer is its C++ case's statement over the views; an op that is not here goes on to the
//! C++ host (`None`).
//!
//! Units come as handles (`EEUnit*` or `EEComplexUnit*`: the same address, the views' unit handle). The C++ ran on a
//! NULL pointer where a view finds none; the views answer 0 there.
//!
//! Threads: the HUD runs on the UI thread, under the world's read lock (`UpdateUI`, the forms' updates) or its write
//! lock (an action); the token takes no lock, so it is right in both.

// (the casts of the records' `long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

use super::world_stack;
#[cfg(test)]
use ee_sim::records::{EeRtsWorldFields, EeWorldFields};
use ee_sim::world::{ClassView, GroupView, PlayerView, UnitView, WorldRead};

use ee_base::math::types::Ge3DPoint;

use crate::screens::diplomacy::EeScreensDiplomacyPlayer;
use crate::screens::hot_keys::*;
use crate::screens::hud::EeScreensHudUnit;
use crate::screens::icon_bar::*;
use crate::screens::main_form::*;
use crate::screens::main_group::*;
use crate::screens::portrait::*;
use crate::screens::status_button::*;
use crate::screens::upgrade::*;

/// `kUnitCategoryLandCitizen`, `kUnitCategoryNavalCitizen`, `kUnitCategoryGate` (ee/EEUnitClassIDs.h).
const CATEGORY_LAND_CITIZEN: u64 = 6;
const CATEGORY_NAVAL_CITIZEN: u64 = 0x16;
const CATEGORY_GATE: u64 = 0x19;
/// `kUnitTypeAirport`, `kUnitTypeMarketCP`.
const TYPE_AIRPORT: u64 = 0x42;
const TYPE_MARKET_CP: u64 = 0x321;
/// `kTechEpochAtomicWW2` (ee/EETechTreeTechID.h).
const EPOCH_ATOMIC_WW2: i64 = 10;
/// `kResourceFood` (ee/EEResourceType.h): the first of the five resources in `mResourceCaps`.
const RESOURCE_FOOD: usize = 2;

/// The token of one read (the caller holds the world: see the module's threads).
fn token() -> WorldRead {
    // SAFETY: the HUD's hosts run on the UI thread holding the world's read or write lock
    crate::gamecpp::records::world_read()
}

#[cfg(not(test))]
fn world(t: &WorldRead) -> Option<ee_sim::world::WorldView<'_>> {
    ee_sim::world::WorldView::global(t)
}

#[cfg(test)]
#[derive(Clone, Copy)]
struct HudWorld<'t> {
    rts: EeRtsWorldFields,
    fields: EeWorldFields,
    token: &'t WorldRead,
}

#[cfg(test)]
impl<'t> HudWorld<'t> {
    fn num_players(&self) -> u64 {
        self.rts.mNumPlayers as u64
    }
    fn current_player_index(&self) -> i64 {
        self.fields.mCurrentPlayer as i64
    }
    fn player(&self, index: usize) -> Option<PlayerView<'t>> {
        let p = *self.rts.mPlayers.get(index)?;
        PlayerView::of(self.token, p as u64)
    }
    fn current_player(&self) -> Option<PlayerView<'t>> {
        usize::try_from(self.current_player_index()).ok().and_then(|i| self.player(i))
    }
    fn victory_enabled(&self) -> bool {
        self.fields.mVictoryEnabled
    }
    fn in_cinematic(&self) -> bool {
        self.fields.mInCinematic
    }
    fn using_carbon(&self) -> bool {
        self.fields.mUsingCarbon
    }
}

#[cfg(test)]
thread_local! {
    static TEST_WORLD: std::cell::Cell<Option<(EeRtsWorldFields, EeWorldFields)>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
struct TestWorldGuard(Option<(EeRtsWorldFields, EeWorldFields)>);

#[cfg(test)]
impl Drop for TestWorldGuard {
    fn drop(&mut self) {
        TEST_WORLD.set(self.0);
    }
}

#[cfg(test)]
fn with_test_world(rts: &EeRtsWorldFields, fields: &EeWorldFields) -> TestWorldGuard {
    TestWorldGuard(TEST_WORLD.replace(Some((*rts, *fields))))
}

#[cfg(test)]
fn world(t: &WorldRead) -> Option<HudWorld<'_>> {
    let (rts, fields) = TEST_WORLD.get()?;
    Some(HudWorld { rts, fields, token: t })
}

/// `gWorld.GetCurrentPlayer()`.
fn current(t: &WorldRead) -> Option<PlayerView<'_>> {
    world(t)?.current_player()
}

fn current_handle(t: &WorldRead) -> u64 {
    current(t).map_or(0, |p| p.handle())
}

/// Snapshot the local selection before picking can re-enter the HUD.
pub(crate) fn cursor_selection() -> Option<super::hud_direct::EeScreensCursorRead> {
    let t = token();
    let player = current(&t)?;
    let selected = player.selected_group()?;
    Some(super::hud_direct::EeScreensCursorRead::new(
        player.handle() as *mut _,
        player.selected_group_handle() as *mut _,
        selected.first_unit_handle() as *mut _,
    ))
}

pub(crate) fn local_player_id() -> i32 {
    current(&token()).map_or(0, |player| player.id() as i32)
}

pub(crate) fn hot_key_group(index: u32) -> usize {
    current(&token()).map_or(0, |player| player.hot_key_group_handle(index as usize) as usize)
}

pub(crate) fn computer_player(index: u32) -> Option<u64> {
    let t = token();
    let player = world(&t)?.player(index as usize)?;
    player.has_computer_player().then(|| player.computer_player_handle())
}

/// The timer can still be nonzero after the final improvement leaves the queue.
pub(crate) fn portrait_queue(handle: usize) -> (Option<u32>, f32) {
    let t = token();
    let Some(unit) = unit(&t, handle as i64) else { return (None, 0.0) };
    let Some(owner) = unit.player() else { return (None, 0.0) };
    let key = unit_type(&unit) as u32;
    owner.player().fields.mQueued.map.get(&key).map_or((None, 0.0), |(timer, items)| (items.first().copied(), *timer))
}

/// The current player's `mSelectedGroup`.
fn group(t: &WorldRead) -> Option<GroupView<'_>> {
    current(t)?.selected_group()
}

/// The unit `handle` (resolved via `Units` arena when registered, falling back to `UnitView::of` for synthetic tests).
fn unit(t: &WorldRead, handle: i64) -> Option<UnitView<'_>> {
    if let Some(u) = crate::gamecpp::records::arena_unit_view(t, handle as u64) {
        return Some(u);
    }
    // SAFETY: synthetic non-arena unit handles in tests
    {
        UnitView::of(t, handle as u64)
    }
}

/// The unit's `mPlayer == gWorld.GetCurrentPlayer()`.
fn is_local(t: &WorldRead, u: &UnitView<'_>) -> bool {
    u.player().map_or(0, |p| p.handle()) == current_handle(t)
}

/// The unit's class's `mCategory` and `mUnitType` (0 without a class).
fn category(u: &UnitView<'_>) -> u64 {
    u.class().map_or(0, |c| c.category())
}

fn unit_type(u: &UnitView<'_>) -> u64 {
    u.class().map_or(0, |c| c.unit_type())
}

/// `gWorld.mCurrentPlayer` (0 without a world).
pub(crate) fn current_player_index() -> i64 {
    let t = token();
    world(&t).map_or(0, |w| w.current_player_index())
}

/// The unit `handle`'s `GetUnitID()` (0 for none).
pub(crate) fn unit_id(handle: i64) -> i64 {
    let t = token();
    unit(&t, handle).map_or(0, |u| u.id() as i64)
}

/// The main panel group's host (`ee_screenscpp_main_group`): its world reads.
pub(crate) fn main_group(op: u32, a: i64, b: i64, c: i64) -> Option<i64> {
    let t = token();
    let complex = || unit(&t, a).and_then(|u| u.complex_unit());
    Some(match op {
        EE_SCREENS_MGR_OP_IN_CINEMATIC => world(&t).is_some_and(|w| w.in_cinematic()) as i64,
        EE_SCREENS_MGR_OP_SELECTED_COUNT => group(&t).map_or(0, |g| g.len() as i64),
        EE_SCREENS_MGR_OP_SELECTED_UNIT => group(&t).map_or(0, |g| g.unit_handle(a as usize) as i64),
        EE_SCREENS_MGR_OP_VIEWED_UNIT => current(&t).map_or(0, |p| p.selected_viewed_unit_handle() as i64),
        EE_SCREENS_MGR_OP_UNIT_HP => unit(&t, a).map_or(0, |u| u.hit_points()),
        EE_SCREENS_MGR_OP_UNIT_ID => unit(&t, a).map_or(0, |u| u.id() as i64),
        EE_SCREENS_MGR_OP_UNIT_KIND => {
            let u = unit(&t, a)?;
            (u.complex_unit_handle() != 0) as i64
                | (is_local(&t, &u) as i64) << 1
                | ((category(&u) == CATEGORY_LAND_CITIZEN) as i64) << 2
                | ((unit_type(&u) == TYPE_MARKET_CP) as i64) << 3
        }
        EE_SCREENS_MGR_OP_UNIT_L294 => {
            unit(&t, a).and_then(|u| u.class()).map_or(0, |cl| cl.unit_class().fields.mL294 as i64)
        }
        EE_SCREENS_MGR_OP_AIRPORT => complex().is_some_and(|u| unit_type(&u) == TYPE_AIRPORT) as i64,
        EE_SCREENS_MGR_OP_COMPLEX_LOCAL => complex().is_some_and(|u| is_local(&t, &u)) as i64,
        EE_SCREENS_MGR_OP_COMMAND => complex()
            .and_then(|u| u.class())
            .map_or(0, |cl| cl.unit_class().fields.mCommands.get(b as usize).map_or(0, |&k| k as i64)),
        EE_SCREENS_MGR_OP_BEFORE_WW2 => complex()
            .and_then(|u| u.player())
            .and_then(|p| p.tech_tree())
            .is_some_and(|tree| tree.current_epoch() < EPOCH_ATOMIC_WW2) as i64,
        EE_SCREENS_MGR_OP_ON_MAP_LOCAL => unit(&t, a).is_some_and(|u| u.has_tile_node() && is_local(&t, &u)) as i64,
        EE_SCREENS_MGR_OP_WORKER => complex().is_some_and(|u| {
            let k = category(&u);
            k == CATEGORY_LAND_CITIZEN || k == CATEGORY_NAVAL_CITIZEN
        }) as i64,
        // the production queue (the citizen's build queue stays the C++'s)
        EE_SCREENS_MGR_OP_QUEUE_SIZE if b == 0 => complex().map_or(0, |u| u.build_queue_len() as i64),
        EE_SCREENS_MGR_OP_QUEUE_KEY if b == 0 => {
            complex().and_then(|u| u.build_queue_technology(c as usize)).unwrap_or(0)
        }
        _ => return None,
    })
}

/// The icon bar's own ops (`EEUICUnitIconBar::RustOp`, `op` without `EE_SCREENS_HC_CLASS`): its world reads.
pub(crate) fn icon_bar(op: u32, a: i64, b: i64) -> Option<i64> {
    let t = token();
    Some(match op {
        EE_SCREENS_IB_OP_GROUP_COUNT => group(&t).map_or(-1, |g| g.len() as i64),
        EE_SCREENS_IB_OP_GROUP_UNIT => group(&t).map_or(0, |g| g.unit_handle(a as usize) as i64),
        EE_SCREENS_IB_OP_CARGO_COUNT => unit(&t, a).map_or(0, |u| u.cargo_len() as i64),
        EE_SCREENS_IB_OP_CARGO => unit(&t, a).map_or(0, |u| u.cargo_handle(b as usize) as i64),
        EE_SCREENS_IB_OP_UNIT_ID => unit(&t, a).map_or(0, |u| u.id() as i64),
        EE_SCREENS_IB_OP_UNIT_TYPE => unit(&t, a).map_or(0, |u| unit_type(&u) as i64),
        EE_SCREENS_IB_OP_TILE => unit(&t, a).map_or(0, |u| {
            let (x, y) = u.tile_xy();
            (x as u32) as i64 | y << 32
        }),
        EE_SCREENS_IB_OP_HIT_POINTS => unit(&t, a).map_or(0, |u| u.hit_points()),
        EE_SCREENS_IB_OP_MAX_HIT_POINTS => unit(&t, a).and_then(|u| u.stats()).map_or(0, |s| s.max_hit_points()),
        EE_SCREENS_IB_OP_BUTTON => unit(&t, a).and_then(|u| u.stats()).map_or(0, |s| s.button_handle() as i64),
        _ => return None,
    })
}

/// The portrait's own ops (`EEUICPortrait::RustOp`, `op` without `EE_SCREENS_HC_CLASS`): its reads of the unit `a`
/// (an `EEComplexUnit*`).
pub(crate) fn portrait(op: u32, a: i64) -> Option<i64> {
    let t = token();
    Some(match op {
        EE_SCREENS_PT_OP_LOCAL => unit(&t, a).is_some_and(|u| is_local(&t, &u)) as i64,
        EE_SCREENS_PT_OP_PRODUCTION => unit(&t, a).map_or(0, |u| u.complex_fields().mProductionTime as i64),
        EE_SCREENS_PT_OP_RESEARCH => unit(&t, a).map_or(0, |u| u.current_research()),
        _ => return None,
    })
}

/// The improvement button's host (`ee_screenscpp_upgrade`): the selection's reads.
pub(crate) fn upgrade(op: u32) -> Option<i64> {
    let t = token();
    Some(match op {
        EE_SCREENS_UP_OP_HAS_GROUP => group(&t).is_some() as i64,
        EE_SCREENS_UP_OP_FIRST_UNIT => group(&t).map_or(0, |g| g.first_unit_handle() as i64),
        EE_SCREENS_UP_OP_GROUP_COUNT => group(&t).map_or(0, |g| g.len() as i64),
        EE_SCREENS_UP_OP_GROUP_UNIT => group(&t).map_or(0, |g| g.unit_handle(0) as i64),
        _ => return None,
    })
}

/// The command buttons' part of the form's host (`EEStatusButtonOp`): the selection's and the class table's reads.
pub(crate) fn status_button(op: u32, a: i64) -> Option<i64> {
    let t = token();
    let class = || ClassView::by_index(&t, a as usize);
    let selected = || group(&t).and_then(|g| unit(&t, g.unit_handle(a as usize) as i64));
    Some(match op {
        EE_SCREENS_SB_OP_GROUP_COUNT => group(&t).map_or(-1, |g| g.len() as i64),
        EE_SCREENS_SB_OP_UNIT => selected().is_some() as i64,
        EE_SCREENS_SB_OP_UNIT_TYPE => selected().map_or(0, |u| unit_type(&u) as i64),
        EE_SCREENS_SB_OP_CLASS_PRESENT => class().is_some() as i64,
        EE_SCREENS_SB_OP_CLASS_GATE => class().is_some_and(|c| c.category() == CATEGORY_GATE) as i64,
        EE_SCREENS_SB_OP_CLASS_NAME_ID => class().map_or(0, |c| c.unit_class().fields.mNameStringID as i64),
        _ => return None,
    })
}

/// The mouse modes' reads of the picked unit (`picked`, an `EEUnit*`) and of the first selected unit (`first`, an
/// `EEComplexUnit*`): `EE_SCREENS_MF_OP_MD_UNIT` and `EE_SCREENS_MF_OP_MD_FIRST_FIELD`'s plain fields (the main game
/// form's `EEMouseModeOp`; the visibility, attack, wonder set, range and caster reads stay the C++'s).
pub(crate) fn mouse_mode(op: u32, a: i64, picked: u64, first: u64) -> Option<i64> {
    use crate::screens::mouse_modes::*;
    let t = token();
    // the C++ read through NULL pointers here; the views answer 0
    let picked = || unit(&t, picked as i64);
    let complex = || picked().and_then(|u| u.complex_unit());
    let capacity = |u: &UnitView<'_>| u.class().map_or(0, |c| c.unit_class().fields.mGarrisonCapacity);
    let player = |u: Option<UnitView<'_>>| u.and_then(|u| u.player()).map_or(0, |p| p.handle());
    Some(match (op, a) {
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_ID) => picked().map_or(0, |u| u.id() as i64),
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_FAMILY) => {
            picked().and_then(|u| u.class()).map_or(0, |c| c.family() as u32 as i64)
        }
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_IS_WALL) => {
            picked().and_then(|u| u.class()).is_some_and(|c| c.wall()) as i64
        }
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_TILE_X) => picked().map_or(0, |u| u.tile_xy().0),
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_TILE_Y) => picked().map_or(0, |u| u.tile_xy().1),
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_HAS_COMPLEX) => complex().is_some() as i64,
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_COMPLEX_BUILT) => complex().is_some_and(|u| u.is_built()) as i64,
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_COMPLEX_CAPACITY) => {
            complex().is_some_and(|u| capacity(&u) != 0) as i64
        }
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_COMPLEX_ROOM) => {
            complex().is_some_and(|u| capacity(&u) != u.complex_fields().mGarrisonCount) as i64
        }
        (EE_SCREENS_MF_OP_MD_UNIT, EE_SCREENS_MF_UNIT_SAME_PLAYER) => {
            let first = unit(&t, first as i64).and_then(|u| u.complex_unit());
            (player(first) == player(complex())) as i64
        }
        (EE_SCREENS_MF_OP_MD_FIRST_FIELD, EE_SCREENS_MF_FIRST_ALIVE) => {
            unit(&t, first as i64).is_some_and(|u| u.hit_points() > 0) as i64
        }
        (EE_SCREENS_MF_OP_MD_FIRST_FIELD, EE_SCREENS_MF_FIRST_HAS_COMPLEX) => {
            unit(&t, first as i64).is_some_and(|u| u.complex_unit_handle() != 0) as i64
        }
        (EE_SCREENS_MF_OP_MD_FIRST_FIELD, EE_SCREENS_MF_FIRST_CAN_RALLY) => {
            unit(&t, first as i64).and_then(|u| u.class()).is_some_and(|c| c.unit_class().fields.mCanSetRallyPoint)
                as i64
        }
        _ => return None,
    })
}

pub(crate) fn own_live(handle: usize) -> bool {
    let t = token();
    unit(&t, handle as i64).is_some_and(|u| u.hit_points() > 0 && is_local(&t, &u))
}

/// The box selection's reads (`EEUICSelectUnits::RustOp`): of the unit `a` (an `EEUnit*`).
#[cfg(test)]
pub(crate) fn select_units(op: u32, a: i64) -> Option<i64> {
    use crate::screens::select_units::{EE_SCREENS_SU_HAS_COMPLEX, EE_SCREENS_SU_OWN_LIVE};
    let t = token();
    Some(match op {
        EE_SCREENS_SU_OWN_LIVE => own_live(a as usize) as i64,
        EE_SCREENS_SU_HAS_COMPLEX => unit(&t, a).is_some_and(|u| u.complex_unit_handle() != 0) as i64,
        _ => return None,
    })
}

pub(crate) fn selection_takes_facing() -> bool {
    let t = token();
    group(&t).is_some_and(|g| {
        (0..g.len()).any(|i| {
            unit(&t, g.unit_handle(i as usize) as i64)
                .is_some_and(|u| super::command_units::FACING_CATEGORIES.contains(&(category(&u) as i64)))
        })
    })
}

/// The right-drag command's reads (`EEUICCommandUnits::RustOp`): the selection's count and its unit `a`'s class
/// category.
#[cfg(test)]
pub(crate) fn command_units(op: u32, a: i64) -> Option<i64> {
    use crate::screens::command_units::{EE_SCREENS_CU_CATEGORY, EE_SCREENS_CU_GROUP_COUNT};
    let t = token();
    Some(match op {
        EE_SCREENS_CU_GROUP_COUNT => group(&t).map_or(0, |g| g.len() as i64),
        EE_SCREENS_CU_CATEGORY => {
            group(&t).and_then(|g| unit(&t, g.unit_handle(a as usize) as i64)).map_or(0, |u| category(&u) as i64)
        }
        _ => return None,
    })
}

/// The main game form's host (`EEUIFMainGame::HostOp`): its reads of the world and the local player.
pub(crate) fn main_form(op: u32, a: i64) -> Option<i64> {
    let t = token();
    Some(match op {
        EE_SCREENS_MF_OP_HAS_PLAYER => current(&t).is_some() as i64,
        EE_SCREENS_MF_OP_GROUP_HAS_FIRST => group(&t).is_some_and(|g| g.first_unit_handle() != 0) as i64,
        EE_SCREENS_MF_OP_HAS_VIEWED => current(&t).is_some_and(|p| p.selected_viewed_unit_handle() != 0) as i64,
        EE_SCREENS_MF_OP_RESOURCE => {
            current(&t).map_or(0, |p| p.player().saved.mResourceCaps[(a + 2).clamp(0, 6) as usize] as i64)
        }
        EE_SCREENS_MF_OP_VICTORY_ENABLED => world(&t).is_some_and(|w| w.victory_enabled()) as i64,
        EE_SCREENS_MF_OP_IN_CINEMATIC => world(&t).is_some_and(|w| w.in_cinematic()) as i64,
        EE_SCREENS_MF_OP_GAME_RESULT => current(&t).map_or(0, |p| p.player().saved.mGameResult as i64),
        _ => return None,
    })
}

/// `ee_screenscpp_hot_key_units`' snapshot: the current player's units (its `mFirstUnit` list) as the hot keys see
/// them, the aircraft's (`aircraft`) with the squared distances from `target` (the map point under the view's
/// centre, z 0); `complexes` gets each unit's complex unit handle (the C++'s `sHotKeyUnits`, for `HK_CENTER`).
pub(crate) fn hot_key_units(aircraft: bool, target: [f32; 2], complexes: &mut Vec<u64>) -> Vec<EeScreensHotKeyUnit> {
    let t = token();
    let mut out = Vec::new();
    complexes.clear();
    let Some(player) = current(&t) else { return out };
    let group = player.selected_group();
    let target = Ge3DPoint { x: target[0], y: target[1], z: 0.0 };
    for u in player.units() {
        let mut r = EeScreensHotKeyUnit { unit_id: u.id(), ..Default::default() };
        complexes.push(u.complex_unit_handle());
        out.push(r);
        let Some(c) = u.complex_unit() else { continue };
        r.flags |= EE_SCREENS_HK_F_COMPLEX;
        if u.hit_points() > 0 {
            r.flags |= EE_SCREENS_HK_F_ALIVE;
        }
        if u.tile().is_some() {
            r.flags |= EE_SCREENS_HK_F_ON_TILE;
        }
        if r.flags & (EE_SCREENS_HK_F_ALIVE | EE_SCREENS_HK_F_ON_TILE)
            == EE_SCREENS_HK_F_ALIVE | EE_SCREENS_HK_F_ON_TILE
        {
            // the unit selection's fields
            r.complex_id = c.id();
            r.unit_type = unit_type(&u) as i32;
            r.category = category(&u) as u32;
            r.command = c.command_type();
            r.max_velocity = u.stats().map_or(0, |s| s.upgrade().fields.mMaxVelocity.to_bits());
        }
        if group.is_some_and(|g| g.contains(c.handle())) {
            r.flags |= EE_SCREENS_HK_F_SELECTED;
        }
        // the aircraft's fields (of the complex unit)
        r.c_category = category(&c) as u32;
        r.c_hit_points = c.hit_points() as i32;
        if c.commandable() {
            r.flags |= EE_SCREENS_HK_F_C_COMMANDABLE;
        }
        if c.tile_xy().0 != -10000 {
            r.flags |= EE_SCREENS_HK_F_C_TILE;
        }
        if c.container_id().is_some() {
            r.flags |= EE_SCREENS_HK_F_C_CONTAINER;
        }
        if c.complex_fields().mIsDisabled {
            r.flags |= EE_SCREENS_HK_F_C_DISABLED;
        }
        if c.previous_part_handle() != 0 {
            r.flags |= EE_SCREENS_HK_F_C_PREVIOUS_PART;
        }
        if let Some((kind, _)) = c.goal() {
            r.flags |= EE_SCREENS_HK_F_C_GOAL;
            r.c_goal_kind = kind as u32;
        }
        let cc = c.class();
        r.c_family = cc.map_or(0, |k| k.family() as u32);
        r.c_ammo = cc.map_or(0, |k| k.unit_class().fields.mAmmoType as u32);
        r.c_type = cc.map_or(0, |k| k.unit_type() as i32);
        r.c_max_hit_points = c.stats().map_or(0, |s| s.max_hit_points() as i32);
        if aircraft {
            let at = c.container().unwrap_or(c).location();
            r.distance = Ge3DPoint { x: at[0], y: at[1], z: 0.0 }.distance_to_squared(target).to_bits();
        }
        *out.last_mut().unwrap() = r;
    }
    out
}

/// `ee_screenscpp_diplomacy_player`'s fill: player `index` of the world as the diplomacy form reads it (`human`:
/// `IsHuman()`, a virtual the C++ answers); None for an empty entry.
pub(crate) fn diplomacy_player(index: u32, human: impl FnOnce() -> bool) -> Option<EeScreensDiplomacyPlayer> {
    let t = token();
    let p = world(&t)?.player(index as usize)?;
    let saved = &p.player().saved;
    let caps: [i32; 7] = saved.mResourceCaps;
    let enemies: [u32; 17] = saved.mEnemies;
    Some(EeScreensDiplomacyPlayer {
        player_id: p.id(),
        game_result: saved.mGameResult,
        observer: p.observer(),
        human: human(),
        slot: p.slot(),
        resources: std::array::from_fn(|r| caps[RESOURCE_FOOD + r]),
        enemies,
        send_chat: saved.mSendChatMessage,
        tribute_fee: p.player().fields.mTributeFee,
    })
}

/// The read view's `PLAYER` group's airport question: the player `index`'s selected group holds an airport.
pub(crate) fn airport_selected(index: Option<usize>) -> bool {
    let t = token();
    let Some(w) = world(&t) else { return false };
    let p = match index {
        Some(i) if i < 17 => w.player(i),
        Some(_) => None,
        None => w.current_player(),
    };
    let Some(g) = p.and_then(|p| p.selected_group()) else { return false };
    (0..g.len()).any(|i| unit(&t, g.unit_handle(i) as i64).is_some_and(|u| unit_type(&u) == TYPE_AIRPORT))
}

/// The main game form `form`'s toolkit calls of its host (`EEUIFMainGame::HostOp`), on the toolkit's Rust objects.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn main_form_toolkit(form: world_stack::Handle, op: u32, a: i64, b: i64) -> Option<i64> {
    Some(match op {
        EE_SCREENS_MF_OP_SET_MODE => {
            crate::iced_ui::hud_model::record_visible(a as u32, b == 1);
            0
        }
        // Chat uses its own FormHost. This form only asks about the scenario message.
        EE_SCREENS_MF_OP_MODE => {
            debug_assert_eq!(a, EE_SCREENS_MF_CTL_DIALOG_MESSAGE);
            crate::iced_ui::hud_model::dialog::shown() as i64
        }
        // The HUD refreshes the minimap every frame.
        EE_SCREENS_MF_OP_SET_DIRTY => 0,
        EE_SCREENS_MF_OP_IS_CURRENT => {
            let current = world_stack::current_form_ptr();
            (current == form) as i64
        }
        _ => return None,
    })
}

/// Main panel visibility lives in the HUD model.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn main_group_visibility(op: u32, a: i64, b: i64) -> Option<i64> {
    match op {
        EE_SCREENS_MGR_OP_SET_MODE => crate::iced_ui::hud_model::record_visible(a as u32, b == 1),
        EE_SCREENS_MGR_OP_PANELS_OFF => {
            // the behaviours' (9, background 0x97) and the formations' (8, 0x98) panels closed
            for (group, bg) in [(9, 0x97), (8, 0x98)] {
                crate::iced_ui::hud_model::record_group(group, false);
                crate::iced_ui::hud_model::record_background(bg, false);
            }
        }
        _ => return None,
    }
    Some(0)
}

/// `kFormSplash` (ee/EEUIManager.h).
const FORM_SPLASH: u32 = 23;

/// The UI thread's message host's ops on a form by its id (`EE_SCREENS_UI_OP_*_ID`: the loading screen's), decoded
/// once from the host's `(op, [a, b, c])`; a model-backed screen answers from the screen stack and its model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ById {
    Swap(u32),
    Push(u32),
    Visible(u32),
    StatusValue { form: u32, control: u32, value: i64 },
}

impl TryFrom<(u32, [i64; 3])> for ById {
    type Error = ();

    fn try_from((op, [a, b, c]): (u32, [i64; 3])) -> Result<Self, ()> {
        use crate::screens::ui_thread::*;
        Ok(match op {
            EE_SCREENS_UI_OP_SWAP_ID => ById::Swap(a as u32),
            EE_SCREENS_UI_OP_PUSH_ID => ById::Push(a as u32),
            EE_SCREENS_UI_OP_VISIBLE_ID => ById::Visible(a as u32),
            EE_SCREENS_UI_OP_STATUS_VALUE_ID => ById::StatusValue { form: a as u32, control: b as u32, value: c },
            _ => return Err(()),
        })
    }
}

/// One [`ById`] op -> its answer.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn ui_message_by_id(by_id: ById) -> i64 {
    match by_id {
        ById::Swap(form) | ById::Push(form) => {
            crate::iced_ui::navigate(form, matches!(by_id, ById::Swap(_)));
            0
        }
        // Progress and visibility by id are only requested for the model-backed loading screen.
        ById::Visible(form) => crate::iced_ui::nav_drawn(form) as i64,
        ById::StatusValue { form, control, value } => {
            crate::iced_ui::with_nav_model(form, |m| m.set_bar_value(control, value as i32));
            0
        }
    }
}

/// The UI manager's calls of the UI thread's message host (`ee_screenscpp_ui_message`, `EE_SCREENS_UI_OP_*`;
/// `a` the message's form or id), on the manager's Rust object: the copy lock (`LOCK`/`UNLOCK` 0; the world's
/// locks, 1 and 2, stay the C++'s), the forms' stack and lookups.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn ui_message_manager(op: u32, a: i64) -> Option<i64> {
    use crate::screens::ui_thread::*;
    Some(match op {
        EE_SCREENS_UI_OP_LOCK | EE_SCREENS_UI_OP_UNLOCK if a == 0 => {
            if op == EE_SCREENS_UI_OP_LOCK {
                crate::frame::enter();
            } else {
                crate::frame::leave();
            }
            0
        }
        EE_SCREENS_UI_OP_HAS_MANAGER => super::ui_objects::manager().is_some() as i64,
        EE_SCREENS_UI_OP_CURRENT_FORM => world_stack::current_form_ptr() as i64,
        EE_SCREENS_UI_OP_CURRENT_FORM_IS => crate::iced_ui::current_form_is(a as u32) as i64,
        // a model-backed form (iced_ui::nav) has no object: while its screen is the top one, the toolkit's current
        // form stands for it (the loading screen swaps the lobby's screen as it swapped its form)
        EE_SCREENS_UI_OP_FORM_BY_ID if !crate::iced_ui::creates_toolkit_form(a as u32) => {
            if crate::iced_ui::nav_top_form() == Some(a as u32) {
                world_stack::current_form_ptr() as i64
            } else {
                0
            }
        }
        EE_SCREENS_UI_OP_FORM_BY_ID => world_stack::form_by_id(a as u32) as i64,
        EE_SCREENS_UI_OP_SWAP => {
            crate::iced_ui::swap_toolkit_form(a as world_stack::Handle);
            0
        }
        EE_SCREENS_UI_OP_PUSH => {
            world_stack::push(a as world_stack::Handle);
            0
        }
        EE_SCREENS_UI_OP_POP => {
            crate::iced_ui::close_top();
            0
        }
        EE_SCREENS_UI_OP_SCREEN_REQUEST => {
            if let Some((form, swap)) = crate::iced_ui::take_screen_request() {
                crate::iced_ui::navigate(form, swap);
            }
            0
        }
        EE_SCREENS_UI_OP_POP_TO => {
            // the form the toolkit's top: the model-backed screens over it close (the chat input over the main game
            // form), as the toolkit's forms over it did
            if world_stack::current_form_ptr() as i64 == a {
                crate::iced_ui::nav_pop_over_toolkit();
            }
            world_stack::pop_to(a as world_stack::Handle);
            0
        }
        EE_SCREENS_UI_OP_ON_STACK => world_stack::on_stack(a as world_stack::Handle) as i64,
        EE_SCREENS_UI_OP_VISIBLE => world_stack::is_visible(a as world_stack::Handle) as i64,
        EE_SCREENS_UI_OP_REDRAW => {
            crate::frame::request_redraw();
            0
        }
        _ => return None,
    })
}

/// The UI thread's game starts' host (`ee_screenscpp_ui_game`, `EE_SCREENS_UG_OP_*`): its world reads and the
/// UI manager's calls (the forms' stack, lookups and the copy lock).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn ui_game(op: u32, a: i64, b: i64) -> Option<i64> {
    use crate::screens::ui_game::*;
    let t = token();
    Some(match op {
        EE_SCREENS_UG_OP_NUM_PLAYERS => world(&t).map_or(0, |w| w.num_players() as i64),
        EE_SCREENS_UG_OP_PLAYER if b == EE_SCREENS_UG_PLAYER_EXISTS => {
            world(&t).and_then(|w| w.player(a as usize)).is_some() as i64
        }
        EE_SCREENS_UG_OP_PLAYER if b == EE_SCREENS_UG_PLAYER_COMPUTER => {
            world(&t).and_then(|w| w.player(a as usize)).is_some_and(|p| p.has_computer_player()) as i64
        }
        EE_SCREENS_UG_OP_CIV_CHOSEN => current(&t).is_some_and(|p| p.player().saved.mCivilizationChosen) as i64,
        // the loading screen is model-backed: the screens' swap and push by its id put it on the screen stack
        EE_SCREENS_UG_OP_SWAP_SPLASH => {
            crate::iced_ui::navigate(FORM_SPLASH, true);
            0
        }
        EE_SCREENS_UG_OP_SWAP_ID | EE_SCREENS_UG_OP_PUSH_ID => {
            if op == EE_SCREENS_UG_OP_SWAP_ID && a == EE_SCREENS_UG_FORM_POST_GAME_SUMMARY {
                // Drop pause/chat overlays first so the swap removes the HUD itself without resuming play.
                while crate::iced_ui::nav_pop_swapped() {}
            }
            crate::iced_ui::navigate(a as u32, op == EE_SCREENS_UG_OP_SWAP_ID);
            0
        }
        EE_SCREENS_UG_OP_POP => {
            world_stack::pop();
            0
        }
        EE_SCREENS_UG_OP_SWAP => {
            // leave_map has unwound the toolkit to the game form. Discard its model-backed
            // overlays without resuming play, then replace the game form itself. A push
            // would reopen the HUD on summary exit after the world has been cleared.
            while crate::iced_ui::nav_pop_swapped() {}
            world_stack::swap(a as world_stack::Handle);
            0
        }
        EE_SCREENS_UG_OP_FORM => world_stack::form_by_id(a as u32) as i64,
        EE_SCREENS_UG_OP_PUSH => {
            world_stack::push(a as world_stack::Handle);
            0
        }
        EE_SCREENS_UG_OP_COPY_LOCK => {
            if a != 0 {
                crate::frame::enter();
            } else {
                crate::frame::leave();
            }
            0
        }
        _ => return None,
    })
}

/// `EEStatusBoxView`: the unit `handle`'s values the status box shows (`two_bars`: the box has its third and fourth
/// bars; `fill`: the owner's friendliness is read, only when the class carries or garrisons).
pub(crate) fn status_box_view(handle: i64, two_bars: bool, fill: bool) -> EeScreensHudUnit {
    let t = token();
    let mut v = EeScreensHudUnit::default();
    let Some(u) = unit(&t, handle) else { return v };
    let (Some(class), Some(stats)) = (u.class(), u.stats()) else { return v };
    let sc = stats.class();
    let c = &class.unit_class().fields;
    let s = &stats.upgrade().fields;
    macro_rules! cf {
        ($f:ident) => {
            c.$f
        };
    }
    macro_rules! sf {
        ($f:ident) => {
            s.$f
        };
    }
    macro_rules! scf {
        ($f:ident, $d:expr) => {
            sc.map_or($d, |x| x.unit_class().fields.$f)
        };
    }
    v.category = cf!(mCategory);
    v.unit_type = cf!(mUnitType);
    v.class_hit_points = cf!(mHitPoints);
    v.hit_points = u.hit_points() as i32;
    v.max_hit_points = sf!(mMaxHitPoints);
    v.stats_class_hit_points = scf!(mHitPoints, 0);
    v.class_attack = cf!(mAttack);
    v.stats_attack = sf!(mAttack);
    v.stats_class_attack = scf!(mAttack, 0);
    v.class_range = cf!(mRange);
    v.stats_range = sf!(mRange);
    v.stats_class_range = scf!(mRange, 0.0);
    v.class_speed = cf!(mMaxVelocity);
    v.stats_speed = sf!(mMaxVelocity);
    v.stats_class_speed = scf!(mMaxVelocity, 0.0);
    v.class_area_effect = cf!(mAreaEffect);
    v.stats_area_effect = sf!(mAreaEffect);
    v.stats_class_area_effect = scf!(mAreaEffect, 0.0);
    v.class_repair = cf!(mRepairRate);
    v.stats_repair = sf!(mRepairRate);
    v.stats_class_repair = scf!(mRepairRate, 0);
    v.upgrades_range = cf!(mUpgradesRange);
    v.upgrades_area_effect = cf!(mUpgradesAreaEffect);
    v.upgrades_repair = cf!(mUpgradesRepair);
    v.upgrades_armor = [
        cf!(mUpgradesShockArmor),
        cf!(mUpgradesPierceArmor),
        cf!(mUpgradesArrowArmor),
        cf!(mUpgradesGunArmor),
        cf!(mUpgradesMissileArmor),
        cf!(mUpgradesLaserArmor),
    ];
    v.class_transport = cf!(mTransportCapacity);
    v.class_flight_time = cf!(mFlightTime);
    v.class_garrison = cf!(mGarrisonCapacity);
    if fill && (v.class_transport > 0 || v.class_garrison > 0) {
        let me = current(&t);
        let owner = u.player();
        v.friendly = owner.map_or(0, |p| p.handle()) == me.map_or(0, |p| p.handle())
            || match (owner, me) {
                (Some(o), Some(m)) => o.enemy(m.id() as usize) == 0,
                _ => false,
            };
    }
    if let Some(cu) = u.complex_unit() {
        let cc = cu.class();
        let x = cu.complex_fields();
        v.complex = true;
        v.complex_class_transport = cc.map_or(0, |k| k.unit_class().fields.mTransportCapacity);
        v.complex_class_garrison = cc.map_or(0, |k| k.unit_class().fields.mGarrisonCapacity);
        v.cargo_room = x.mCargoRoom;
        v.flight_time = x.mFlightTime;
        v.stats_flight_time = sf!(mFlightTime);
        v.stats_class_flight_time = scf!(mFlightTime, 0);
        v.power = x.mPower;
        v.stats_power = sf!(mPower);
        v.stats_class_power = scf!(mPower, 0);
        v.garrison_count = x.mGarrisonCount;
    }
    v.two_bars = two_bars;
    v.resource_type = u.resource_type() as u32;
    v.resource_amount = u.resource_amount() as i32;
    v.carry_amount = sf!(mCarryAmount);
    v.using_carbon = world(&t).is_some_and(|w| w.using_carbon());
    v
}

#[cfg(test)]
#[path = "hud_views_tests.rs"]
mod tests;
