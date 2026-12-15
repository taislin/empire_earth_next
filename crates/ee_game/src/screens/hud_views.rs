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
use ee_sim::units::group_host::GameGroups;
use ee_sim::units::group_obj::{GroupHost, PlayerGroups};
use ee_sim::world::{GroupView, PlayerView, UnitView, WorldRead};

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
pub(super) const CATEGORY_GATE: u64 = 0x19;
/// `kUnitTypeAirport`, `kUnitTypeMarketCP`.
const TYPE_AIRPORT: u64 = 0x42;
const TYPE_MARKET_CP: u64 = 0x321;
/// `kTechEpochAtomicWW2` (ee/EETechTreeTechID.h).
const EPOCH_ATOMIC_WW2: i64 = 10;
/// `kResourceFood` (ee/EEResourceType.h): the first of the five resources in `mResourceCaps`.
const RESOURCE_FOOD: usize = 2;

use crate::sim_world::WorldScope;

/// One synchronous HUD read or game action. The published world is a
/// fixed-address object. Its player slots, map and units may all be replaced
/// during dispatch, so read them at the point of use.
pub(super) struct ScreenWorld<'t> {
    pub(super) owner: Option<&'t crate::sim_world::WorldCell>,
    pub(super) token: &'t WorldRead,
    pub(super) live: Option<ee_sim::world::WorldView<'t>>,
    /// Only queued actions run with the UI thread’s session.
    #[cfg(not(test))]
    pub(super) queued_session: Option<&'t ee_sim::world::game_hooks::SharedWorld>,
}

impl<'t> ScreenWorld<'t> {
    pub(super) fn new(scope: &'t WorldScope) -> Self {
        Self {
            owner: scope.owner,
            token: scope.token(),
            live: scope.view(),
            #[cfg(not(test))]
            queued_session: None,
        }
    }

    pub(super) fn in_cinematic(&self) -> bool {
        self.hud().is_some_and(|w| w.in_cinematic())
    }

    #[cfg(not(test))]
    fn hud(&self) -> Option<ee_sim::world::WorldView<'t>> {
        self.live
    }

    #[cfg(test)]
    fn hud(&self) -> Option<HudWorld<'t>> {
        let (rts, fields) = TEST_WORLD.get()?;
        Some(HudWorld { rts, fields, token: self.token })
    }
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

/// One invocation owns its token, including when a nested game action reenters
/// the HUD. Drop the host before returning to the outer action or releasing the frame.
pub(super) fn dispatch<R>(run: impl FnOnce(&mut ScreenWorld<'_>) -> R) -> R {
    WorldScope::with_current(|scope| run(&mut ScreenWorld::new(scope)))
}

/// `gWorld.GetCurrentPlayer()`.
fn current(t: &WorldScope) -> Option<PlayerView<'_>> {
    ScreenWorld::new(t).hud()?.current_player()
}

fn current_handle(t: &WorldScope) -> u64 {
    current(t).map_or(0, |p| p.handle())
}

/// Resolve the saved player-local ID and its arena generation in one read.
pub(super) fn local_unit(t: &WorldScope, id: u32) -> Option<(u64, ee_sim::ids::UnitId)> {
    let player = current_handle(t);
    t.owner?.inspect(std::panic::Location::caller(), |world| {
        let handle = ee_sim::units::player_units::player_unit_in(world, player, id)?.as_handle();
        Some((handle, world.units().id_of_handle(handle)?))
    })
}

/// Snapshot the local selection before picking can re-enter the HUD.
pub(crate) fn cursor_selection(t: &WorldScope) -> Option<super::hud_direct::EeScreensCursorRead<'_>> {
    let player = current(t)?;
    let selected = player.selected_group(t.token())?;
    let player = player.handle() as *mut _;
    let group = selected.handle() as *mut _;
    let first = selected.first_unit_handle() as *mut _;
    Some(super::hud_direct::EeScreensCursorRead {
        owner: t.owner,
        token: t.token(),
        player,
        group,
        first,
        target: core::ptr::null_mut(),
    })
}

pub(crate) fn local_player_id() -> i32 {
    WorldScope::with_current(|t| current(t).map_or(0, |player| player.id() as i32))
}

pub(crate) fn hot_key_group(index: u32) -> usize {
    WorldScope::with_current(|t| current(t).map_or(0, |player| player.hot_key_group_handle(index as usize) as usize))
}

pub(crate) fn computer_player(index: u32) -> Option<u64> {
    WorldScope::with_current(|t| {
        let player = ScreenWorld::new(t).hud()?.player(index as usize)?;
        player.has_computer_player().then(|| player.computer_player_handle())
    })
}

/// The timer can still be nonzero after the final improvement leaves the queue.
pub(crate) fn portrait_queue(handle: usize) -> (Option<u32>, f32) {
    unit_owner(crate::gamecpp::records::UnitKey::Handle(handle), |world, unit, owner| {
        let key = unit.unit.mUnitClass.and_then(|id| world.class(id)).map_or(0, |c| c.fields.mUnitType as u32);
        let (timer, items) = owner.player().fields.mQueued.map.get(&key)?;
        Some((items.first().copied(), *timer))
    })
    .unwrap_or((None, 0.0))
}

/// The current player's `mSelectedGroup`.
fn group(t: &WorldScope) -> Option<GroupView<'_>> {
    current(t)?.selected_group(t.token())
}

fn unit(t: &WorldScope, handle: i64) -> Option<UnitView<'_>> {
    UnitView::of(t.token(), handle as u64)
}

/// The unit's `mPlayer == gWorld.GetCurrentPlayer()`.
fn is_local(t: &WorldScope, u: &UnitView<'_>) -> bool {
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
    WorldScope::with_current(|t| ScreenWorld::new(t).hud().map_or(0, |w| w.current_player_index()))
}

/// The unit `handle`'s `GetUnitID()` (0 for none).
pub(crate) fn unit_id(handle: i64) -> i64 {
    WorldScope::with_current(|t| unit(t, handle).map_or(0, |u| u.id() as i64))
}

/// The main panel group's host (`ee_screenscpp_main_group`): its world reads.
pub(crate) fn main_group(t: &WorldScope, op: u32, a: i64, b: i64, c: i64) -> Option<i64> {
    let complex = || unit(t, a).and_then(|u| u.complex_unit());
    Some(match op {
        EE_SCREENS_MGR_OP_PLAYER_UNIT => local_unit(t, a as u32).map_or(0, |(handle, _)| handle as i64),
        EE_SCREENS_MGR_OP_IN_CINEMATIC => ScreenWorld::new(t).in_cinematic() as i64,
        EE_SCREENS_MGR_OP_SELECTED_COUNT => group(t).map_or(0, |g| g.len() as i64),
        EE_SCREENS_MGR_OP_SELECTED_UNIT => group(t).map_or(0, |g| g.unit_handle(a as usize) as i64),
        EE_SCREENS_MGR_OP_VIEWED_UNIT => current(t).map_or(0, |p| p.selected_viewed_unit_handle() as i64),
        EE_SCREENS_MGR_OP_UNIT_HP => unit(t, a).map_or(0, |u| u.hit_points()),
        EE_SCREENS_MGR_OP_UNIT_ID => unit(t, a).map_or(0, |u| u.id() as i64),
        EE_SCREENS_MGR_OP_UNIT_KIND => {
            let local = current_handle(t);
            crate::gamecpp::records::read_unit_in(
                t.owner?,
                crate::gamecpp::records::UnitKey::Handle(a as usize),
                |world, u| {
                    let owner = u.rts.mPlayer.map_or(0, |id| world.player_handle(id));
                    let class = u.unit.mUnitClass.and_then(|id| world.class(id));
                    let citizen = class.is_some_and(|c| c.fields.mCategory as u64 == CATEGORY_LAND_CITIZEN);
                    let market = class.is_some_and(|c| c.fields.mUnitType as u64 == TYPE_MARKET_CP);
                    Some(
                        (world.units().handle_of_opt(u.unit.mComplexUnit) != 0) as i64
                            | ((owner == local) as i64) << 1
                            | (citizen as i64) << 2
                            | (market as i64) << 3,
                    )
                },
            )?
        }
        EE_SCREENS_MGR_OP_UNIT_L294 => {
            unit(t, a).and_then(|u| u.class()).map_or(0, |cl| cl.unit_class().fields.mL294 as i64)
        }
        EE_SCREENS_MGR_OP_AIRPORT => complex().is_some_and(|u| unit_type(&u) == TYPE_AIRPORT) as i64,
        EE_SCREENS_MGR_OP_COMPLEX_LOCAL => complex().is_some_and(|u| is_local(t, &u)) as i64,
        EE_SCREENS_MGR_OP_COMMAND => complex()
            .and_then(|u| u.class())
            .map_or(0, |cl| cl.unit_class().fields.mCommands.get(b as usize).map_or(0, |&k| k as i64)),
        EE_SCREENS_MGR_OP_BEFORE_WW2 => complex()
            .and_then(|u| u.player())
            .and_then(|p| p.tech_tree())
            .is_some_and(|tree| tree.current_epoch() < EPOCH_ATOMIC_WW2) as i64,
        EE_SCREENS_MGR_OP_ON_MAP_LOCAL => unit(t, a).is_some_and(|u| u.has_tile_node() && is_local(t, &u)) as i64,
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
    WorldScope::with_current(|t| {
        Some(match op {
            EE_SCREENS_IB_OP_GROUP_COUNT => group(t).map_or(-1, |g| g.len() as i64),
            EE_SCREENS_IB_OP_GROUP_UNIT => group(t).map_or(0, |g| g.unit_handle(a as usize) as i64),
            EE_SCREENS_IB_OP_CARGO_COUNT => unit(t, a).map_or(0, |u| u.cargo_len() as i64),
            EE_SCREENS_IB_OP_CARGO => unit(t, a).map_or(0, |u| u.cargo_handle(b as usize) as i64),
            EE_SCREENS_IB_OP_UNIT_ID => unit(t, a).map_or(0, |u| u.id() as i64),
            EE_SCREENS_IB_OP_UNIT_TYPE => unit(t, a).map_or(0, |u| unit_type(&u) as i64),
            EE_SCREENS_IB_OP_TILE => unit(t, a).map_or(0, |u| {
                let (x, y) = u.tile_xy();
                (x as u32) as i64 | y << 32
            }),
            EE_SCREENS_IB_OP_HIT_POINTS => unit(t, a).map_or(0, |u| u.hit_points()),
            EE_SCREENS_IB_OP_MAX_HIT_POINTS => unit(t, a).and_then(|u| u.stats()).map_or(0, |s| s.max_hit_points()),
            EE_SCREENS_IB_OP_BUTTON => unit(t, a).and_then(|u| u.stats()).map_or(0, |s| s.button_handle() as i64),
            _ => return None,
        })
    })
}

/// The portrait's own ops (`EEUICPortrait::RustOp`, `op` without `EE_SCREENS_HC_CLASS`): its reads of the unit `a`
/// (an `EEComplexUnit*`).
pub(crate) fn portrait(op: u32, a: i64) -> Option<i64> {
    WorldScope::with_current(|t| {
        Some(match op {
            EE_SCREENS_PT_OP_LOCAL => unit(t, a).is_some_and(|u| is_local(t, &u)) as i64,
            EE_SCREENS_PT_OP_PRODUCTION => unit(t, a).map_or(0, |u| u.complex_fields().mProductionTime as i64),
            EE_SCREENS_PT_OP_RESEARCH => unit(t, a).map_or(0, |u| u.current_research()),
            _ => return None,
        })
    })
}

/// The improvement button's host (`ee_screenscpp_upgrade`): the selection's reads.
pub(crate) fn upgrade(op: u32) -> Option<i64> {
    WorldScope::with_current(|t| {
        Some(match op {
            EE_SCREENS_UP_OP_HAS_GROUP => group(t).is_some() as i64,
            EE_SCREENS_UP_OP_FIRST_UNIT => group(t).map_or(0, |g| g.first_unit_handle() as i64),
            EE_SCREENS_UP_OP_GROUP_COUNT => group(t).map_or(0, |g| g.len() as i64),
            EE_SCREENS_UP_OP_GROUP_UNIT => group(t).map_or(0, |g| g.unit_handle(0) as i64),
            _ => return None,
        })
    })
}

/// The command buttons' part of the form's host (`EEStatusButtonOp`): the selection's reads.
pub(crate) fn status_button(t: &WorldScope, op: u32, a: i64) -> Option<i64> {
    let selected = || group(t).and_then(|g| unit(t, g.unit_handle(a as usize) as i64));
    Some(match op {
        EE_SCREENS_SB_OP_GROUP_COUNT => group(t).map_or(-1, |g| g.len() as i64),
        EE_SCREENS_SB_OP_UNIT => selected().is_some() as i64,
        EE_SCREENS_SB_OP_UNIT_TYPE => selected().map_or(0, |u| unit_type(&u) as i64),
        _ => return None,
    })
}

/// The mouse modes' reads of the picked unit (`picked`, an `EEUnit*`) and of the first selected unit (`first`, an
/// `EEComplexUnit*`): `EE_SCREENS_MF_OP_MD_UNIT` and `EE_SCREENS_MF_OP_MD_FIRST_FIELD`'s plain fields (the main game
/// form's `EEMouseModeOp`; the visibility, attack, wonder set, range and caster reads stay the C++'s).
pub(crate) fn mouse_mode(call: &super::hud_direct::FormCallHead, op: u32, a: i64) -> Option<i64> {
    use crate::screens::mouse_modes::*;
    let picked = || UnitView::of(call.scope.token(), call.o.mPicked?);
    let first = || UnitView::of(call.scope.token(), call.o.mFirst?);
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
            let first = first().and_then(|u| u.complex_unit());
            (player(first) == player(complex())) as i64
        }
        (EE_SCREENS_MF_OP_MD_FIRST_FIELD, EE_SCREENS_MF_FIRST_ALIVE) => {
            first().is_some_and(|u| u.hit_points() > 0) as i64
        }
        (EE_SCREENS_MF_OP_MD_FIRST_FIELD, EE_SCREENS_MF_FIRST_HAS_COMPLEX) => {
            first().is_some_and(|u| u.complex_unit_handle() != 0) as i64
        }
        (EE_SCREENS_MF_OP_MD_FIRST_FIELD, EE_SCREENS_MF_FIRST_CAN_RALLY) => {
            first().and_then(|u| u.class()).is_some_and(|c| c.unit_class().fields.mCanSetRallyPoint) as i64
        }
        _ => return None,
    })
}

pub(crate) fn own_live(handle: usize) -> bool {
    WorldScope::with_current(|t| unit(t, handle as i64).is_some_and(|u| u.hit_points() > 0 && is_local(t, &u)))
}

/// The box selection's reads (`EEUICSelectUnits::RustOp`): of the unit `a` (an `EEUnit*`).
#[cfg(test)]
pub(crate) fn select_units(op: u32, a: i64) -> Option<i64> {
    use crate::screens::select_units::{EE_SCREENS_SU_HAS_COMPLEX, EE_SCREENS_SU_OWN_LIVE};
    WorldScope::with_current(|t| {
        Some(match op {
            EE_SCREENS_SU_OWN_LIVE => own_live(a as usize) as i64,
            EE_SCREENS_SU_HAS_COMPLEX => unit(t, a).is_some_and(|u| u.complex_unit_handle() != 0) as i64,
            _ => return None,
        })
    })
}

pub(crate) fn selection_takes_facing() -> bool {
    WorldScope::with_current(|t| {
        let Some(owner) = t.owner else { return false };
        let Some(player) = current(t) else { return false };
        GameGroups::for_owner(owner).inspect(|world, _| {
            PlayerGroups::in_world(world, player.handle()).is_some_and(|groups| {
                groups
                    .selected_units()
                    .any(|u| super::command_units::FACING_CATEGORIES.contains(&(category(&u) as i64)))
            })
        })
    })
}

/// The right-drag command's reads (`EEUICCommandUnits::RustOp`): the selection's count and its unit `a`'s class
/// category.
#[cfg(test)]
pub(crate) fn command_units(op: u32, a: i64) -> Option<i64> {
    use crate::screens::command_units::{EE_SCREENS_CU_CATEGORY, EE_SCREENS_CU_GROUP_COUNT};
    WorldScope::with_current(|t| {
        Some(match op {
            EE_SCREENS_CU_GROUP_COUNT => group(t).map_or(0, |g| g.len() as i64),
            EE_SCREENS_CU_CATEGORY => {
                group(t).and_then(|g| unit(t, g.unit_handle(a as usize) as i64)).map_or(0, |u| category(&u) as i64)
            }
            _ => return None,
        })
    })
}

/// The main game form's host (`EEUIFMainGame::HostOp`): its reads of the world and the local player.
pub(crate) fn main_form(t: &WorldScope, op: u32, a: i64) -> Option<i64> {
    Some(match op {
        EE_SCREENS_MF_OP_HAS_PLAYER => current(t).is_some() as i64,
        EE_SCREENS_MF_OP_GROUP_HAS_FIRST => group(t).is_some_and(|g| g.first_unit_handle() != 0) as i64,
        EE_SCREENS_MF_OP_HAS_VIEWED => current(t).is_some_and(|p| p.selected_viewed_unit_handle() != 0) as i64,
        EE_SCREENS_MF_OP_RESOURCE => {
            current(t).map_or(0, |p| p.player().saved.mResourceCaps[(a + 2).clamp(0, 6) as usize] as i64)
        }
        EE_SCREENS_MF_OP_VICTORY_ENABLED => ScreenWorld::new(t).hud().is_some_and(|w| w.victory_enabled()) as i64,
        EE_SCREENS_MF_OP_IN_CINEMATIC => ScreenWorld::new(t).in_cinematic() as i64,
        EE_SCREENS_MF_OP_GAME_RESULT => current(t).map_or(0, |p| p.player().saved.mGameResult as i64),
        _ => return None,
    })
}

/// `ee_screenscpp_hot_key_units`' snapshot: the current player's units (its `mFirstUnit` list) as the hot keys see
/// them, the aircraft's (`aircraft`) with the squared distances from `target` (the map point under the view's
/// centre, z 0); `complexes` retains matching arena IDs, including empty slots, for centring.
pub(crate) fn hot_key_units(
    aircraft: bool,
    target: [f32; 2],
    complexes: &mut Vec<Option<ee_sim::ids::UnitId>>,
) -> Vec<EeScreensHotKeyUnit> {
    use crate::gamecpp::records::{read_unit_in, UnitKey};
    complexes.clear();
    WorldScope::with_current(|t| {
        let Some(owner) = t.owner else { return Vec::new() };
        let Some(player) = current(t) else { return Vec::new() };
        let first = player.player().objects.mFirstUnit.raw();
        let group = player.selected_group_handle();
        let target = Ge3DPoint { x: target[0], y: target[1], z: 0.0 };
        // The selection, unit chain and all related views belong to one world.
        // No host calls or world reacquisition during the walk.
        read_unit_in(owner, UnitKey::Handle(first), |world, head| {
            let selected = world.groups().get_raw(group).map_or(&[][..], |g| g.units.as_slice());
            let mut out = Vec::new();
            let chain = std::iter::successors(Some(head), |u| world.units().get(u.rts.mNext?));
            for u in chain {
                let mut r = EeScreensHotKeyUnit { unit_id: u.rts.mUnitID, ..Default::default() };
                let complex = u.unit.mComplexUnit.and_then(|id| UnitView::from_world_id(world, id));
                complexes.push(complex.and(u.unit.mComplexUnit));
                let Some(c) = complex else {
                    out.push(r);
                    continue;
                };
                r.flags |= EE_SCREENS_HK_F_COMPLEX;
                if u.unit.mHitPoints > 0 {
                    r.flags |= EE_SCREENS_HK_F_ALIVE;
                }
                if u.rts.mTile.and_then(|pos| world.map()?.tile_at_pos(pos)).is_some() {
                    r.flags |= EE_SCREENS_HK_F_ON_TILE;
                }
                if r.flags & (EE_SCREENS_HK_F_ALIVE | EE_SCREENS_HK_F_ON_TILE)
                    == EE_SCREENS_HK_F_ALIVE | EE_SCREENS_HK_F_ON_TILE
                {
                    // the unit selection's fields
                    r.complex_id = c.id();
                    if let Some(class) = u.unit.mUnitClass.and_then(|id| world.class(id)) {
                        r.unit_type = class.fields.mUnitType as i32;
                        r.category = class.fields.mCategory as u32;
                    }
                    r.command = c.command_type();
                    r.max_velocity = u
                        .unit
                        .mStats
                        .and_then(|id| world.upgrade(id.raw() as u64))
                        .map_or(0, |s| s.fields.mMaxVelocity.to_bits());
                }
                if selected.contains(&c.handle()) {
                    r.flags |= EE_SCREENS_HK_F_SELECTED;
                }
                // the aircraft's fields (of the complex unit)
                let cc = c.class();
                r.c_category = cc.map_or(0, |k| k.category() as u32);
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
                r.c_family = cc.map_or(0, |k| k.family() as u32);
                r.c_ammo = cc.map_or(0, |k| k.unit_class().fields.mAmmoType as u32);
                r.c_type = cc.map_or(0, |k| k.unit_type() as i32);
                r.c_max_hit_points = c
                    .unit_fields()
                    .mStats
                    .and_then(|id| world.upgrade(id.raw() as u64))
                    .map_or(0, |s| s.fields.mMaxHitPoints as i32);
                if aircraft {
                    let at = c.container().unwrap_or(c).location();
                    r.distance = Ge3DPoint { x: at[0], y: at[1], z: 0.0 }.distance_to_squared(target).to_bits();
                }
                out.push(r);
            }
            Some(out)
        })
        .unwrap_or_default()
    })
}

/// `ee_screenscpp_diplomacy_player`'s fill: player `index` of the world as the diplomacy form reads it (`human`:
/// `IsHuman()`, a virtual the C++ answers); None for an empty entry.
pub(crate) fn diplomacy_player(index: u32, human: impl FnOnce() -> bool) -> Option<EeScreensDiplomacyPlayer> {
    WorldScope::with_current(|t| {
        let p = ScreenWorld::new(t).hud()?.player(index as usize)?;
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
    })
}

/// Resolve the assigned or staged player from the same arena as its unit.
/// Copy the requested fields before any action that can reenter the game.
pub(crate) fn unit_owner<R>(
    key: crate::gamecpp::records::UnitKey,
    read: impl FnOnce(&ee_sim::World, &ee_sim::world::unit::Unit, PlayerView<'_>) -> Option<R>,
) -> Option<R> {
    crate::gamecpp::records::read_unit(key, |world, unit| {
        let player = PlayerView::from_slot_in(world, unit.rts.mPlayer?)?;
        read(world, unit, player)
    })
}

impl ScreenWorld<'_> {
    /// The game view and the HUD use the same published roster. Read each world record
    /// once for the world group and resolve just the requested slot for the player group.
    pub(super) fn fill_game_view(&self, group: u32, arg: u32, v: &mut super::game_view::EeScreensGameView) {
        use super::game_view::{EE_SCREENS_VIEW_CURRENT, EE_SCREENS_VIEW_WORLD};
        let Some(w) = self.hud() else { return };
        if group == EE_SCREENS_VIEW_WORLD {
            v.ghosts = self
                .owner
                .map_or(0, |owner| owner.inspect(std::panic::Location::caller(), ee_sim::app::ghosts::count_in) as u32);
            #[cfg(not(test))]
            let (rts, fields) = (w.rts().get(), w.fields().get());
            #[cfg(test)]
            let (rts, fields) = (&w.rts, &w.fields);
            v.current = fields.mCurrentPlayer;
            v.has_player =
                usize::try_from(v.current).ok().and_then(|i| rts.mPlayers.get(i)).is_some_and(|p| !p.is_null());
            v.game_speed = rts.mGameSpeed;
            v.cinematic = fields.mInCinematic;
            v.user_paused = fields.mUserPaused;
            v.players = rts.mNumPlayers;
            v.teams_locked = fields.mTeamsLocked;
            v.cheats = fields.mCheatsEnabled;
        } else if let Some(p) = if arg == EE_SCREENS_VIEW_CURRENT { w.current_player() } else { w.player(arg as usize) }
        {
            v.present = true;
            v.observer = p.observer();
            v.chat_type = p.player().saved.mChatType;
            v.colour = p.color();
            v.airport_selected = airport_selected(self.owner, p);
        }
    }
}

/// Inspect the selection of the player already resolved by the game view.
fn airport_selected(owner: Option<&crate::sim_world::WorldCell>, player: PlayerView<'_>) -> bool {
    let Some(owner) = owner else { return false };
    GameGroups::for_owner(owner).inspect(|world, _| {
        PlayerGroups::in_world(world, player.handle())
            .is_some_and(|groups| groups.selected_units().any(|u| unit_type(&u) == TYPE_AIRPORT))
    })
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
    WorldScope::with_current(|t| {
        Some(match op {
            EE_SCREENS_UG_OP_NUM_PLAYERS => ScreenWorld::new(t).hud().map_or(0, |w| w.num_players() as i64),
            EE_SCREENS_UG_OP_PLAYER if b == EE_SCREENS_UG_PLAYER_EXISTS => {
                ScreenWorld::new(t).hud().and_then(|w| w.player(a as usize)).is_some() as i64
            }
            EE_SCREENS_UG_OP_PLAYER if b == EE_SCREENS_UG_PLAYER_COMPUTER => {
                ScreenWorld::new(t).hud().and_then(|w| w.player(a as usize)).is_some_and(|p| p.has_computer_player())
                    as i64
            }
            EE_SCREENS_UG_OP_CIV_CHOSEN => current(t).is_some_and(|p| p.player().saved.mCivilizationChosen) as i64,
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
    })
}

/// `EEStatusBoxView`: the unit `handle`'s values the status box shows (`two_bars`: the box has its third and fourth
/// bars; `fill`: the owner's friendliness is read, only when the class carries or garrisons).
pub(crate) fn status_box_view(handle: i64, two_bars: bool, fill: bool) -> EeScreensHudUnit {
    use crate::gamecpp::records::{read_unit_in, UnitKey};
    WorldScope::with_current(|t| {
        let Some(owner) = t.owner else { return EeScreensHudUnit::default() };
        let published = ScreenWorld::new(t).hud();
        read_unit_in(owner, UnitKey::Handle(handle as usize), |world, u| {
            let class = world.class(u.unit.mUnitClass?)?;
            let stats = world.upgrade(u.unit.mStats?.raw() as u64)?;
            let sc = stats.class_id().and_then(|id| world.class(id));
            let c = &class.fields;
            let s = &stats.fields;
            let mut v = EeScreensHudUnit {
                category: c.mCategory,
                unit_type: c.mUnitType,
                class_hit_points: c.mHitPoints,
                hit_points: u.unit.mHitPoints,
                max_hit_points: s.mMaxHitPoints,
                ..Default::default()
            };
            macro_rules! scf {
                ($f:ident, $d:expr) => {
                    sc.map_or($d, |x| x.fields.$f)
                };
            }
            v.stats_class_hit_points = scf!(mHitPoints, 0);
            v.class_attack = c.mAttack;
            v.stats_attack = s.mAttack;
            v.stats_class_attack = scf!(mAttack, 0);
            v.class_range = c.mRange;
            v.stats_range = s.mRange;
            v.stats_class_range = scf!(mRange, 0.0);
            v.class_speed = c.mMaxVelocity;
            v.stats_speed = s.mMaxVelocity;
            v.stats_class_speed = scf!(mMaxVelocity, 0.0);
            v.class_area_effect = c.mAreaEffect;
            v.stats_area_effect = s.mAreaEffect;
            v.stats_class_area_effect = scf!(mAreaEffect, 0.0);
            v.class_repair = c.mRepairRate;
            v.stats_repair = s.mRepairRate;
            v.stats_class_repair = scf!(mRepairRate, 0);
            v.upgrades_range = c.mUpgradesRange;
            v.upgrades_area_effect = c.mUpgradesAreaEffect;
            v.upgrades_repair = c.mUpgradesRepair;
            v.upgrades_armor = [
                c.mUpgradesShockArmor,
                c.mUpgradesPierceArmor,
                c.mUpgradesArrowArmor,
                c.mUpgradesGunArmor,
                c.mUpgradesMissileArmor,
                c.mUpgradesLaserArmor,
            ];
            v.class_transport = c.mTransportCapacity;
            v.class_flight_time = c.mFlightTime;
            v.class_garrison = c.mGarrisonCapacity;
            if fill && (v.class_transport > 0 || v.class_garrison > 0) {
                let me = published.and_then(|w| w.current_player());
                let owner = u.rts.mPlayer.and_then(|id| PlayerView::of(t.token(), world.player_handle(id)));
                v.friendly = owner.map_or(0, |p| p.handle()) == me.map_or(0, |p| p.handle())
                    || match (owner, me) {
                        (Some(o), Some(m)) => o.enemy(m.id() as usize) == 0,
                        _ => false,
                    };
            }
            if let Some(cu) = u.unit.mComplexUnit.and_then(|id| world.units().get(id)) {
                let cc = cu.unit.mUnitClass.and_then(|id| world.class(id));
                let x = &cu.complex;
                v.complex = true;
                v.complex_class_transport = cc.map_or(0, |k| k.fields.mTransportCapacity);
                v.complex_class_garrison = cc.map_or(0, |k| k.fields.mGarrisonCapacity);
                v.cargo_room = x.mCargoRoom;
                v.flight_time = x.mFlightTime;
                v.stats_flight_time = s.mFlightTime;
                v.stats_class_flight_time = scf!(mFlightTime, 0);
                v.power = x.mPower;
                v.stats_power = s.mPower;
                v.stats_class_power = scf!(mPower, 0);
                v.garrison_count = x.mGarrisonCount;
            }
            v.two_bars = two_bars;
            v.resource_type = u.unit.mResourceType;
            v.resource_amount = u.unit.mResourceAmount;
            v.carry_amount = s.mCarryAmount;
            v.using_carbon = published.is_some_and(|w| w.using_carbon());
            Some(v)
        })
        .unwrap_or_default()
    })
}

#[cfg(test)]
#[path = "hud_views_tests.rs"]
mod tests;
