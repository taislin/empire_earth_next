//! The groups' host in the game (the groups lane, round 1) and the entry points the C++ names of the groups
//! (`EEGroup`, `EESavedGroup`, `EESelectedGroup`, `EEActiveGroup`; ee/EEPlayer.h) call. The units, classes, stats,
//! players and the world are read through the world views; what is C++ (the reference counts, the formation, the path
//! and continent managers, the user interface, the map's outlines, the saved game's path requests) is one switch,
//! `ee_units_group_host` (EEGroup.cpp). Absent from a test binary.

#![cfg(not(test))]
#![allow(clippy::unnecessary_cast)] // `c_long` is 32 bits on Windows and 64 elsewhere

use std::ffi::c_void;

use crate::astar::pm::{FileIn, FileOut, Item, RequestRecord};
use crate::astar::request;
use crate::formations::units::{formation_place, with_formation_fields};
use crate::units::group_obj::{
    self as go, EeUnitsGroup, EeUnitsPlayerGroups, FormationState, GroupHost, GroupUnit, PathWaits, SavedPaths, G,
};
use crate::units::player_save::{
    EeUnitsPlayerSaveFn, EeUnitsPlayerSaveIo, PlayerSaveHost, EE_UNITS_PLAYER_SAVE_READ_BOOL,
    EE_UNITS_PLAYER_SAVE_READ_LONG, EE_UNITS_PLAYER_SAVE_READ_ULONG, EE_UNITS_PLAYER_SAVE_WRITE_BOOL,
    EE_UNITS_PLAYER_SAVE_WRITE_LONG, EE_UNITS_PLAYER_SAVE_WRITE_ULONG,
};
use crate::world::{UnitView, WorldRead, WorldView};

/// One host operation's values.
#[repr(C)]
pub struct EeUnitsGroupIo {
    pub a: i64,
    pub b: i64,
    pub c: i64,
    pub d: i64,
    pub f: f32,
    pub p: [f32; 3],
    pub flags: [u8; 17],
    /// the items an operation reads (`len` of them)
    pub list: *const c_void,
    pub len: usize,
    /// a second list it reads
    pub list2: *const c_void,
}

impl Default for EeUnitsGroupIo {
    fn default() -> Self {
        EeUnitsGroupIo {
            a: 0,
            b: 0,
            c: 0,
            d: 0,
            f: 0.0,
            p: [0.0; 3],
            flags: [0; 17],
            list: std::ptr::null(),
            len: 0,
            list2: std::ptr::null(),
        }
    }
}

// ---- the operations (`ee_units_group_host`'s `op`; `a`, `b` objects, `c`, `d` values)
// (4-6 were the formations' Create, Reference, Dereference: Rust since units round 21)
// (13 was terrain_flags: Rust since the paths lane's round 2)
/// `gContinentManager.GetContinentID(a)`
pub const EE_UNITS_GROUP_OP_CONTINENT_OF: i32 = 14;
// (19 was path_request: Rust since the paths lane's round 2)
// (20 was path_cancel: Rust since the paths lane's round 2)
// (21 was path_reference: Rust since the paths lane's round 2)
// (22 was path_dereference: Rust since the paths lane's round 2)
// (23 was path_done: Rust since the paths lane's round 2)
// (24 was path_id: Rust since the paths lane's round 2)
// (25 was path_tiles: Rust since the paths lane's round 2)
/// `gUserInterface->PostMessage424Once()`
pub const EE_UNITS_GROUP_OP_POST_SELECTION: i32 = 29;
/// player `a`'s `mGroups[c]` (0 past them)
pub const EE_UNITS_GROUP_OP_PLAYER_GROUP: i32 = 31;
// (34, 35 were the map's area outlines: host_fwd.rs sys, sim round 1)
/// `gAEManager.mTemplates[c]->mRadius` into `io.f`
pub const EE_UNITS_GROUP_OP_AREA_EFFECT_RADIUS: i32 = 36;
// (37 was save_path: Rust since the paths lane's round 2)
// (38 was load_path: Rust since the paths lane's round 2)
// (39 was await_path: Rust since the paths lane's round 2)
/// player `a`'s `mActiveGroup` (c 0) or `mSelectedGroup` (1)
pub const EE_UNITS_GROUP_OP_PLAYER_SELECTION: i32 = 43;
/// player `a`'s `GetUnit(c)`
pub const EE_UNITS_GROUP_OP_PLAYER_UNIT: i32 = 44;
/// unit `b`'s class's `IsSelectable(b)`
pub const EE_UNITS_GROUP_OP_SELECTABLE: i32 = 45;
/// `EEPlayForLocalPlayer(a, b->mStats->GetSelectionSound(-1))` (c 0) or `GetAcknowledgeSound(-1)` (1)
pub const EE_UNITS_GROUP_OP_PLAY_SOUND: i32 = 48;
/// `EEUnitClassCount()`
pub const EE_UNITS_GROUP_OP_CLASS_COUNT: i32 = 51;
/// upgrade `a`'s `Init()`
pub const EE_UNITS_GROUP_OP_UPGRADE_INIT: i32 = 53;
/// unit `a`'s `SetHitPoints(c)`
pub const EE_UNITS_GROUP_OP_SET_HIT_POINTS: i32 = 54;
/// complex unit `a`'s `SetFlightTime(c)`
pub const EE_UNITS_GROUP_OP_SET_FLIGHT_TIME: i32 = 55;
/// player `a`'s `mCivilization.AddUpgrades(mCivilization.GetPurchasedUpgrades(), GetPlayerID(), false)`
pub const EE_UNITS_GROUP_OP_CIVILIZATION_UPGRADES: i32 = 57;
// the compound statements as one-statement operations (the groups lane, round 2)
/// `gUserInterface->PostRefreshSavedGroup(c)`
pub const EE_UNITS_GROUP_OP_POST_SAVED_GROUP_DO: i32 = 71;

// the fill's USFL record (TEST ONLY)
use crate::units::pick_sweep::game::ee_units_fill_capture;

/// The game's world for the groups.
pub struct GameGroups;

impl GameGroups {
    fn io(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64, io: &mut EeUnitsGroupIo) -> i64 {
        if let Some(v) = crate::units::dm_group_view::group_plain(op, a, c) {
            return v;
        }
        if op == EE_UNITS_GROUP_OP_SELECTABLE {
            // the class's selectable body (units round 15, fork D; b the unit)
            return i64::from(
                crate::units::uck_dispatch::game::run_dispatch(
                    crate::units::cls_dispatch::EE_UNITS_BODY_IS_SELECTABLE,
                    (crate::units::rec::unit_class_handle(b), 0),
                    (b, 0, 0),
                    None,
                ) != 0,
            );
        }
        if let Some(v) = crate::units::grp_fwd_view::group_fwd(op, a) {
            return v;
        }
        match op {
            EE_UNITS_GROUP_OP_POST_SELECTION => {
                (crate::host::game().ee_screens_ui_post_icon_bar_once)();
                return 0;
            }
            EE_UNITS_GROUP_OP_PLAYER_UNIT => {
                return (crate::host::game().ee_rts_player_unit)(a as usize as *mut c_void, c as i32 as u32) as usize
                    as i64;
            }
            EE_UNITS_GROUP_OP_PLAY_SOUND => {
                let stats =
                    crate::units::rec::with_unit(b, |u| crate::ids::StatsHandle::opt_raw(u.unit.mStats)).unwrap_or(0);
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let links = unsafe {
                    crate::world::unit_arrays::ref_at::<crate::world::stats_fields::EeUnitsUnitClassUpgradeLinks>(stats)
                };
                let slots =
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    unsafe { crate::world::unit_arrays::slice_at::<*mut c_void>(std::ptr::from_ref(&links.mButton) as usize, 8) };
                let sound = slots[crate::units::upgrade_media::sound_slot(c == 0, -1)];
                (crate::host::game().ee_gamecpp_play_for_local)(a as usize as *mut c_void, sound);
                return 0;
            }
            EE_UNITS_GROUP_OP_CIVILIZATION_UPGRADES => {
                let civ = crate::units::player_objects::civilization_of(a);
                let purchased =
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    &unsafe { crate::world::unit_arrays::ref_at::<crate::units::player_civ::EeGameCivFields>(civ as usize) }
                        .mPurchasedUpgrades;
                (crate::host::game().ee_gamecpp_civ_add_upgrades)(
                    civ.cast(),
                    purchased.as_slice().as_ptr().cast(),
                    purchased.mCount,
                    crate::units::host_fwd::player_id_of(a) as i32,
                    false,
                );
                return 0;
            }
            _ => {}
        }
        (crate::host::game().ee_units_group_host)(op, a, b, c, d, Some(io))
    }
    fn op(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64) -> i64 {
        let mut io = EeUnitsGroupIo::default();
        self.io(op, a, b, c, d, &mut io)
    }
}

fn read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    crate::units::host_fwd::with_world_read(f)
}

/// A unit's fields the bodies read, over the views (zeros for 0).
fn unit_of(v: &UnitView) -> GroupUnit {
    let (x, y) = v.tile_xy();
    let mut u = GroupUnit {
        id: v.id(),
        hit_points: v.hit_points(),
        valid: v.valid(),
        has_tile: v.tile().is_some(),
        has_tile_node: v.has_tile_node(),
        resource_amount: if v.is_unit() { v.resource_amount() } else { 0 },
        tile_x: x,
        tile_y: y,
        player: v.player().map_or(0, |p| p.handle()),
        complex: if v.is_unit() { v.complex_unit_handle() } else { 0 },
        ..GroupUnit::default()
    };
    if v.is_complex() {
        let c = v.complex_fields();
        u.location = v.location();
        u.disabled = c.mIsDisabled;
        u.built = v.is_built();
        u.container = v.container_handle();
        u.active_group = v.active_group_handle();
    }
    if let Some(c) = v.class() {
        let f = &c.unit_class().fields;
        u.class = c.handle();
        u.unit_type = c.unit_type() as u32 as i32 as i64;
        u.kind_flags = f.mKindFlags as i64;
        u.category = c.category() as u32 as i32 as i64;
        u.land_building = c.land_building();
        u.domains = f.mDomains;
        u.melee = f.mIsMelee;
    }
    if let Some(s) = v.stats() {
        let f = &s.upgrade().fields;
        u.stats = s.handle();
        u.max_hit_points = s.max_hit_points();
        u.range = s.range();
        u.scale = s.scale();
        u.attack = f.mAttack;
        u.max_velocity = f.mMaxVelocity;
        let t = f.mAreaEffectTemplates;
        u.ae_templates = [t[0] as i64, t[1] as i64, t[2] as i64, t[3] as i64];
        u.ae_scale = f.mAreaEffectScale;
    }
    u
}

/// Runs `f` on a live player's group lists (`mGroupLists`).
pub(crate) fn with_lists<R>(player: u64, f: impl FnOnce(&mut EeUnitsPlayerGroups) -> R) -> R {
    // SAFETY: a live record (host contract, unverified: census-laundering.md)
    let lists = unsafe {
        crate::world::unit_arrays::ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(
            crate::world::player_fields::objects_of(player) as usize,
        )
    }
    .mGroupLists
    .as_ptr();
    // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
    f(unsafe { crate::world::unit_arrays::mut_at(lists as usize) })
}

/// Runs `f` on a live `PlayerView` for `player`.
fn with_player<R>(player: u64, f: impl FnOnce(crate::world::PlayerView<'_>) -> R) -> Option<R> {
    read(|t| crate::units::host_fwd::player_view(t, player).map(f))
}

/// Runs `f` on a live formation's fields record.
fn with_formation<R>(formation: u64, f: impl FnOnce(&mut crate::formations::units::EeFormationFields) -> R) -> R {
    with_formation_fields(formation, f)
}

/// Runs `f` on a live path request.
fn with_request<R>(path: u64, f: impl FnOnce(&request::PathRequest) -> R) -> R {
    request::with_request(path, |q| f(q)).expect("live path request")
}

/// Runs `f` on a live [`crate::world::Player`] mutably.
fn with_player_mut<R: Default>(player: u64, f: impl FnOnce(&mut crate::world::Player) -> R) -> R {
    crate::world::game_hooks::with_world_mut(|w| {
        w.player_id_of_addr(player as usize).and_then(|id| w.player_mut(id)).map(f)
    })
    .unwrap_or_default()
}

/// Runs `f` on a live player's `EeUnitsPlayerFields`.
fn with_player_fields<R: Default>(
    player: u64,
    f: impl FnOnce(&mut crate::world::player_fields::EeUnitsPlayerFields) -> R,
) -> R {
    with_player_mut(player, |p| f(&mut p.fields))
}

fn read_unit<R>(unit: u64, f: impl FnOnce(&crate::world::unit::Unit) -> R) -> Option<R> {
    crate::units::rec::with_unit(unit, f)
}

fn edit_unit(unit: u64, f: impl FnOnce(&mut crate::world::unit::Unit)) {
    crate::units::rec::with_unit_mut(unit, f);
}

impl GroupHost for GameGroups {
    fn unit(&mut self, unit: u64) -> GroupUnit {
        read(|t| crate::units::rec::unit_view(t, unit).map_or_else(GroupUnit::default, |v| unit_of(&v)))
    }
    fn reference_unit(&mut self, unit: u64) {
        crate::units::cu_fwd_view::add_unit_ref(unit);
    }
    fn dereference_unit(&mut self, unit: u64) {
        crate::units::cu_fwd_view::release_unit_ref(unit);
    }
    fn set_active_group_member(&mut self, unit: u64, group: u64) {
        edit_unit(unit, |u| u.complex.mActiveGroup = crate::ids::GroupId::from_raw(group));
    }
    fn world_unit(&mut self, id: i64) -> u64 {
        crate::world::game_hooks::world_unit(id as i32 as u32)
    }
    fn is_complex(&mut self, unit: u64) -> bool {
        read_unit(unit, |u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT).unwrap_or(false)
    }
    fn formation_new(&mut self, kind: i64) -> u64 {
        crate::formations::units::formation_new(kind as i32)
    }
    fn formation_reference(&mut self, formation: u64) {
        crate::formations::units::formation_reference(formation);
    }
    fn formation_dereference(&mut self, formation: u64) {
        crate::formations::units::formation_dereference(formation);
    }
    // the formation's members: its Rust record (formations/units.rs; units round 14)
    fn formation_kind(&mut self, formation: u64) -> i64 {
        with_formation(formation, |f| f.mType as i64)
    }
    fn formation_center(&mut self, formation: u64) -> [f32; 3] {
        with_formation(formation, |f| f.mCenter)
    }
    fn set_formation_center(&mut self, formation: u64, center: [f32; 3]) {
        with_formation(formation, |f| f.mCenter = center)
    }
    fn formation_place(&mut self, formation: u64, units: &[u64]) -> Vec<[f32; 3]> {
        formation_place(formation, units).into_iter().map(|s| s.position).collect()
    }
    fn formation_state(&mut self, formation: u64) -> FormationState {
        with_formation(formation, |f| {
            let mut orientation = [0.0f32; 16];
            for (k, v) in f.mOrientation.iter().flatten().enumerate() {
                orientation[k] = *v;
            }
            FormationState { orientation, center: f.mCenter, heading: f.mHeading, b5c: f.mB5C }
        })
    }
    fn set_formation_state(&mut self, formation: u64, s: &FormationState) {
        with_formation(formation, |f| {
            for (k, v) in f.mOrientation.iter_mut().flatten().enumerate() {
                *v = s.orientation[k];
            }
            f.mCenter = s.center;
            f.mHeading = s.heading;
            f.mB5C = s.b5c;
        })
    }
    fn terrain_flags(&mut self, unit: u64) -> [u8; 17] {
        // the unit's class's GetTerrainFlags (gather_spot.rs)
        let class = crate::units::rec::unit_class_handle(unit);
        crate::units::gather_spot::class_terrain_flags(class, unit).map(u8::from)
    }
    fn continent_of(&mut self, unit: u64) -> u16 {
        self.op(EE_UNITS_GROUP_OP_CONTINENT_OF, unit, 0, 0, 0) as u16
    }
    fn continent_at(&mut self, x: i64, y: i64) -> u16 {
        // `gContinentManager.GetContinent(EETileCoordinate(x, y), kAIPathNonSpace)` (cm_queries.rs)
        cm().region_id(x as i32, y as i32, 4)
    }
    fn subsector_at(&mut self, x: i64, y: i64) -> (i64, i64) {
        // `gContinentManager.GetPathSubSectorAt(x, y)->GetLocation()` (cm_inline.rs; the C++ read it unchecked)
        let sub = cm().sub_sector_at(x as i32, y as i32);
        let at = sub as usize + crate::astar::objects::LAYOUT.sub_sector;
        // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
        let l =
            unsafe { crate::world::view::Record::<crate::astar::sector_rec::EeAStarSubSectorRecord>::at_offset(at, 0) }
                .get()
                .location;
        (l.x as i64, l.y as i64)
    }
    fn path_area_at(&mut self, x: i64, y: i64) -> u16 {
        path_area_id_at(x as i32, y as i32)
    }
    fn slot_area_at(&mut self, x: i64, y: i64) -> Option<u16> {
        // `(unsigned long)` of the tile's `long` coordinates against the map's size
        let (ux, uy) = (x as i32 as u32, y as i32 as u32);
        let (w, h) = map_dimensions();
        if (ux as u64) < (w as u32 as u64) && (uy as u64) < (h as u32 as u64) {
            Some(self.path_area_at(x, y))
        } else {
            None
        }
    }
    fn path_request(&mut self, player_id: i64, from: (i64, i64), to: (i64, i64), flags: &[u8; 17]) -> u64 {
        // `RequestPath(player, from, to, flags, 1, -1, NULL, 0)` (the flags' player 0)
        let f = request::EePathAsgFlags { player: 0, flags: flags.map(|b| b != 0) };
        request::request_path(player_id as i32 as i64, from, to, &f, 1, -1, 0, false)
    }
    fn path_cancel(&mut self, path: u64) {
        request::cancel(path);
    }
    fn path_reference(&mut self, path: u64) {
        // SAFETY: the group's live request
        request::reference(path);
    }
    fn path_dereference(&mut self, path: u64) {
        // SAFETY: the group's reference
        request::dereference(path);
    }
    fn path_done(&mut self, path: u64) -> bool {
        with_request(path, |r| r.r.done)
    }
    fn path_id(&mut self, path: u64) -> i64 {
        with_request(path, |r| i64::from(r.r.id))
    }
    fn path_tiles(&mut self, path: u64) -> Vec<(i64, i64)> {
        with_request(path, |r| r.path.iter().map(|t| (i64::from(t[0]), i64::from(t[1]))).collect())
    }
    fn set_group_path(&mut self, unit: u64, points: &[[f32; 3]]) {
        // `unit->SetGroupPathGoals(points)` (waypoints.rs)
        crate::units::waypoints::ee_units_waypoints_group_path_goals(unit, points);
    }
    fn clear_build_targets(&mut self, unit: u64) {
        crate::units::cu_body::game::run_body(
            crate::units::cu_world::EE_UNITS_CU_DO_CLEAR_BUILD_TARGETS,
            unit,
            (0, 0, 0),
        );
    }
    fn time(&mut self) -> i32 {
        // `(long)TMGetTime()`
        ee_base::time::ee_time_get() as i32
    }
    fn post_selection(&mut self) {
        self.op(EE_UNITS_GROUP_OP_POST_SELECTION, 0, 0, 0, 0);
    }
    fn post_saved_group(&mut self, index: i32) {
        // (the C++ tests `gUserInterface != NULL` first)
        self.op(EE_UNITS_GROUP_OP_POST_SAVED_GROUP_DO, 0, 0, index as i64, 0);
    }
    fn current_player(&mut self) -> u64 {
        read(|t| WorldView::global(t).and_then(|w| w.current_player()).map_or(0, |p| p.handle()))
    }
    fn selected_group_of(&mut self, player: u64) -> u64 {
        with_player(player, |p| p.selected_group_handle()).unwrap_or(0)
    }
    fn player_group(&mut self, player: u64, index: i64) -> u64 {
        self.op(EE_UNITS_GROUP_OP_PLAYER_GROUP, player, 0, index, 0) as u64
    }
    fn player_id(&mut self, player: u64) -> i64 {
        with_player(player, |p| p.id() as i64).unwrap_or(0)
    }
    fn player_groups(&mut self, player: u64, list: u32) -> Vec<u64> {
        with_lists(player, |l| l.get(list).to_vec())
    }
    fn player_groups_clear(&mut self, player: u64, list: u32) {
        with_lists(player, |l| l.clear(list))
    }
    fn player_groups_erase(&mut self, player: u64, list: u32, group: u64) {
        with_lists(player, |l| l.erase_first(list, group))
    }
    fn player_selection(&mut self, player: u64, which: u32) -> u64 {
        self.op(EE_UNITS_GROUP_OP_PLAYER_SELECTION, player, 0, which as i64, 0) as u64
    }
    fn player_groups_push(&mut self, player: u64, list: u32, group: u64) {
        with_lists(player, |l| l.push(list, group))
    }
    fn compute_values(&mut self, group: u64) {
        crate::units::ag::compute_values(&mut crate::units::ag_host::AgGame, group)
    }
    fn goal_location(&mut self, goal: u64) -> [f32; 3] {
        crate::units::ag::AgHost::goal_location(&mut crate::units::ag_host::AgGame, goal)
    }
    fn delete_goal(&mut self, goal: u64) {
        crate::units::goal_obj::delete_goal(goal);
    }
    fn goal_moves_together(&mut self, goal: u64) -> bool {
        // SAFETY: a live goal's kind byte
        let kind = crate::units::goal_obj::goal_kind_at(goal as usize);
        kind == GOAL_LOCATION && crate::units::location::get(goal).group_movement
    }
    fn keeps(&mut self, test: u32, id: u32) -> bool {
        match test {
            0 => crate::units::ffi::ee_units_keeps_non_citizen(id),
            1 => crate::units::ffi::ee_units_keeps_ground_attacker(id),
            _ => crate::units::ffi::ee_units_keeps_citizen(id),
        }
    }
    fn fill_members(&mut self, player: u64, ids: &[u32], slot: i64) -> Vec<u32> {
        let mut taken = Vec::with_capacity(ids.len());
        crate::units::store::with_store(|s| crate::units::group::fill_members(s, ids, slot, &mut taken));
        ee_units_fill_capture(100, player, ids, slot, &taken);
        taken
    }
    fn clear_area_outlines(&mut self) {
        (crate::host::game().ee_gamecpp_map_clear_runs)(crate::units::host_fwd::world_map() as usize as *mut _);
    }
    fn area_outlines(&mut self, areas: &[[i64; 4]], continents: &[u16]) {
        // (left, right, top, bottom) as `U2DRectangle<long>` holds them: bottom, left, right, top
        let areas: Vec<[i32; 4]> = areas.iter().map(|a| [a[3] as i32, a[0] as i32, a[1] as i32, a[2] as i32]).collect();
        (crate::host::game().ee_gamecpp_map_area_outlines)(&areas, continents);
    }
    fn area_effect_radius(&mut self, template: i64) -> f32 {
        let mut io = EeUnitsGroupIo::default();
        self.io(EE_UNITS_GROUP_OP_AREA_EFFECT_RADIUS, 0, 0, template, 0, &mut io);
        io.f
    }
    fn player_units(&mut self, player: u64) -> Vec<u64> {
        with_player(player, |p| p.units().map(|u| u.handle()).collect()).unwrap_or_default()
    }
    fn world_players(&mut self) -> Vec<u64> {
        read(|t| {
            WorldView::global(t).map_or_else(Vec::new, |w| {
                (0..w.num_players() as usize).map(|i| w.player(i).map_or(0, |p| p.handle())).collect()
            })
        })
    }
}

impl crate::units::selection::SelectionHost for GameGroups {
    fn player_unit(&mut self, player: u64, id: i64) -> u64 {
        self.op(EE_UNITS_GROUP_OP_PLAYER_UNIT, player, 0, id, 0) as u64
    }
    fn selectable(&mut self, unit: u64) -> bool {
        self.op(EE_UNITS_GROUP_OP_SELECTABLE, 0, unit, 0, 0) != 0
    }
    fn has_doppelganger(&mut self, player: u64, unit: u64) -> bool {
        // `gDoppelgangerManager.HasDoppelganger(unit's tile, unit, player's id)` (dm_body.rs)
        let tile = crate::units::rec::unit_tile_handle(unit);
        let id = self.player_id(player);
        crate::units::dm_body::game::run_dm(
            crate::units::dm_body::EE_UNITS_DM_DO_HAS_OF_PLAYER,
            tile,
            (unit as i64, id, 0),
        ) != 0
    }
    fn executing_local_selection(&mut self) -> bool {
        read(|t| WorldView::global(t).is_some_and(|w| w.fields().get().mExecutingLocalSelection))
    }
    fn play_sound(&mut self, player: u64, unit: u64, which: u32) {
        self.op(EE_UNITS_GROUP_OP_PLAY_SOUND, player, unit, which as i64, 0);
    }
    fn acknowledgement_delay(&mut self) -> u32 {
        // `gWorldTable.GetLongValue(kWorldAcknowledgementDelay)`
        ee_data::tables::ee_data_world_entry(
            ee_data::world_constants::EEWorldConstant::kWorldAcknowledgementDelay as u32,
        )
        .mLongValue as u32
    }
    fn viewed_unit(&mut self, player: u64) -> u64 {
        with_player(player, |p| p.viewed_unit_handle()).unwrap_or(0)
    }
    fn set_viewed_unit(&mut self, player: u64, unit: u64) {
        with_player_mut(player, |p| {
            p.objects.mViewedUnit = crate::units::player_objects::RtsUnitHandle::from_raw(unit as usize);
        });
    }
    fn sees_all(&mut self, player: u64) -> bool {
        with_player(player, |p| p.sees_all()).unwrap_or(false)
    }
    fn acknowledged(&mut self, player: u64) -> (i32, i32) {
        with_player_fields(player, |f| (f.mLastAcknowledgedGroup, f.mLastAcknowledgementTime))
    }
    fn set_acknowledged(&mut self, player: u64, group: i32, time: i32) {
        with_player_fields(player, |f| {
            f.mLastAcknowledgedGroup = group;
            f.mLastAcknowledgementTime = time;
        })
    }
    fn select_pick(&mut self, player: u64, ids: &[u32]) -> Vec<u32> {
        let picked = crate::units::ffi::select_pick(player, ids);
        crate::units::pick_sweep::game::ee_units_select_pick_capture(100, player, ids, &picked);
        picked
    }
}

impl crate::units::selection::UpgradesHost for GameGroups {
    fn class_count(&mut self) -> u64 {
        self.op(EE_UNITS_GROUP_OP_CLASS_COUNT, 0, 0, 0, 0) as u64
    }
    fn upgrade(&mut self, player: u64, class: u64) -> u64 {
        // GetUpgrade(class) (player_upgrades.rs: the vector read in place)
        crate::units::player_upgrades::at(player, class as i64 as i32 as usize)
    }
    fn upgrade_values(&mut self, upgrade: u64) -> (i32, i32, i32, i64) {
        // SAFETY: a live upgrade
        read(|t| match crate::units::rec::stats_view(t, upgrade) {
            Some(s) => {
                let f = &s.upgrade().fields;
                let unit_type = s.class().map_or(0, |c| c.unit_type() as u32 as i32 as i64);
                (f.mFlightTime, f.mMaxHitPoints, f.mAreaEffectTemplates[0], unit_type)
            }
            None => (0, 0, 0, 0),
        })
    }
    fn init_upgrade(&mut self, upgrade: u64) {
        self.op(EE_UNITS_GROUP_OP_UPGRADE_INIT, upgrade, 0, 0, 0);
    }
    fn flight_time(&mut self, complex: u64) -> i32 {
        read_unit(complex, |u| u.complex.mFlightTime).unwrap_or(0)
    }
    fn set_hit_points(&mut self, unit: u64, value: i32) {
        self.op(EE_UNITS_GROUP_OP_SET_HIT_POINTS, unit, 0, value as i64, 0);
    }
    fn set_flight_time(&mut self, complex: u64, value: i32) {
        self.op(EE_UNITS_GROUP_OP_SET_FLIGHT_TIME, complex, 0, value as i64, 0);
    }
    fn make_area_effects(&mut self, complex: u64) {
        crate::units::cu_body::game::run_body(
            crate::units::cu_world::EE_UNITS_CU_DO_MAKE_AREA_EFFECTS,
            complex,
            (0, 0, 0),
        );
    }
    fn add_civilization_upgrades(&mut self, player: u64) {
        self.op(EE_UNITS_GROUP_OP_CIVILIZATION_UPGRADES, player, 0, 0, 0);
    }
}

/// Safe internal entry for player selection actions (`ee_units_selection`).
pub(crate) fn selection_call(player: u64, what: i32, target: (u64, i64), list: &[i32], flags: (bool, bool)) -> bool {
    use crate::units::selection as sel;
    let (h, p, (u, id), (flag, flag2)) = (&mut GameGroups, player, target, flags);
    match what {
        0 => sel::update_selection(h, p, u, flag),
        1 => return sel::try_select_unit(h, p, u, flag),
        2 => sel::select_unit(h, p, id, flag, flag2),
        3 => sel::add_unit_to_selected(h, p, id, flag),
        4 | 5 => sel::add_units(h, p, list, what == 5),
        6 => sel::select_units(h, p, list),
        7 => sel::deselect_unit(h, p, u),
        8 => sel::remove_unit_from_selected(h, p, id),
        9 => sel::play_acknowledgement(h, p, u),
        10 => sel::refresh_upgrades(h, p),
        _ => {}
    }
    false
}

/// The player's selection members (`op`, ee_units selection.rs): 0 `UpdateSelection(unit, flag)`, 1
/// `TrySelectUnit(unit, flag)`, 2 `SelectUnit(id, flag, flag2)`, 3 `AddUnitToSelectedGroup(id, flag)`, 4
/// `AddUnitsToSelectedGroup(ids)`, 5 `AddAndRemoveUnitsFromSelectedGroup(ids)`, 6 `SelectUnits(ids)`, 7
/// `DeselectUnit(unit)`, 8 `RemoveUnitFromSelectedGroup(id)`, 9 `PlayAcknowledgement(unit)`, 10 `RefreshUpgrades()`;
/// TrySelectUnit's answer.
#[allow(clippy::too_many_arguments)]
pub fn ee_units_selection(
    player: *mut c_void,
    op: i32,
    unit: *mut c_void,
    id: i64,
    list: &[i32],
    flag: bool,
    flag2: bool,
) -> bool {
    selection_call(player as u64, op, (unit as u64, id), list, (flag, flag2))
}

impl PathWaits for GameGroups {
    fn await_path(&mut self, request_id: i64, group: G, key: i64) {
        // the group referenced for the wait (group_obj.rs restore_active); the attach releases it
        let g = group as u64;
        request::await_request(
            request_id as i32 as i64,
            Box::new(move |r| {
                // SAFETY: the waiting group, referenced until now
                go::path_resolved(&mut GameGroups, g as G, key, r)
            }),
        );
    }
}

/// `kGoalLocation`
const GOAL_LOCATION: u8 = 1;

/// The saved game's file (the player save's primitives, `EESaveFilePrimitive` over the `FSFile`) and its path
/// requests.
struct SaveFile {
    file: *mut c_void,
    f: EeUnitsPlayerSaveFn,
}

impl PlayerSaveHost for SaveFile {
    fn call(&mut self, op: i32, index: u32, io: &mut EeUnitsPlayerSaveIo) -> i32 {
        (self.f)(crate::units::player_save::SaveCtx::from_ptr(self.file), op, index, io)
    }
}

impl SaveFile {
    fn read_value(&mut self, op: i32) -> Result<EeUnitsPlayerSaveIo, i32> {
        let mut io = EeUnitsPlayerSaveIo::default();
        match self.call(op, 0, &mut io) {
            0 => Ok(io),
            e => Err(e),
        }
    }
}

/// A request's record through the file's primitives (`FSFile`'s `long`, `unsigned long` and `bool`: the bytes of
/// the original's typed calls).
impl FileOut for SaveFile {
    fn put(&mut self, item: Item) {
        let mut io = EeUnitsPlayerSaveIo::default();
        let op = match item {
            Item::I32(v) => {
                io.i = i64::from(v);
                EE_UNITS_PLAYER_SAVE_WRITE_LONG
            }
            Item::U32(v) => {
                io.i = i64::from(v);
                EE_UNITS_PLAYER_SAVE_WRITE_ULONG
            }
            Item::Bool(v) => {
                io.b = u8::from(v);
                EE_UNITS_PLAYER_SAVE_WRITE_BOOL
            }
            _ => unreachable!("a request's record is longs, unsigned longs and bools"),
        };
        self.call(op, 0, &mut io);
    }
}

impl FileIn for SaveFile {
    fn u32(&mut self) -> Result<u32, i32> {
        self.read_value(EE_UNITS_PLAYER_SAVE_READ_ULONG).map(|io| io.i as u32)
    }
    fn i32(&mut self) -> Result<i32, i32> {
        self.read_value(EE_UNITS_PLAYER_SAVE_READ_LONG).map(|io| io.i as i32)
    }
    fn u16(&mut self) -> Result<u16, i32> {
        unreachable!("not in a request's record")
    }
    fn bool(&mut self) -> Result<bool, i32> {
        self.read_value(EE_UNITS_PLAYER_SAVE_READ_BOOL).map(|io| io.b != 0)
    }
    fn f32(&mut self) -> Result<f32, i32> {
        unreachable!("not in a request's record")
    }
    fn bytes(&mut self, _len: usize) -> Result<Vec<u8>, i32> {
        unreachable!("not in a request's record")
    }
}

impl SavedPaths for SaveFile {
    fn save_path(&mut self, path: u64) {
        // `EESaveAutoPathRequest`: every field (save 0.277)
        // SAFETY: the group's live request
        let rr = { request::record(path) };
        rr.write(self);
    }
    fn load_path(&mut self) -> (i32, u64) {
        // `EELoadAutoPathRequest`: a new request (one reference, the caller's), none on an error
        match RequestRecord::read(self) {
            Ok(rr) => (0, request::from_record(&rr)),
            Err(e) => (e, 0),
        }
    }
}

// ---- the entry points (the C++ names' members; `g` the group)

/// `new EESavedGroup(player, index)` (kind 0), `new EESelectedGroup(player)` (1), `new EEActiveGroup(player)` (2).
pub fn ee_units_group_new(kind: u8, player: *mut c_void, index: i32) -> *mut EeUnitsGroup {
    go::new(&mut GameGroups, kind, player as u64, index)
}

/// `GetNumUnits()`.
///
/// # Safety
/// `g` is a live group (as for every entry point below).
pub fn ee_units_group_len(g: *mut EeUnitsGroup) -> u32 {
    go::len(g) as u32
}

/// `GetUnit(i)`.
///
/// # Safety
/// As [`ee_units_group_reference`].
pub fn ee_units_group_unit(g: *mut EeUnitsGroup, i: i32) -> *mut c_void {
    go::unit_at(g, i as usize) as usize as *mut c_void
}

/// `Contains(unit)`.
///
/// # Safety
/// As [`ee_units_group_reference`].
pub fn ee_units_group_contains(g: *mut EeUnitsGroup, unit: *mut c_void) -> bool {
    go::contains(g, unit as u64)
}

/// The group members whose arguments are a unit or nothing (`op`): 0 `Add`, 1 `RemoveUnit`, 2 `Clear`, 3
/// `Validate`, 4 `UpdateKindFlags`, 5 `MoveAlongFoundPaths`, 6 `SortUnits`, 7 `ShowSelectionAreas`, 8
/// `RefreshSelectionAreas`, 9 `AddIfAbsent(unit, true)`, 10 `AddIfAbsent(unit, false)`, 11 `AddUnit(unit, true)`, 12
/// `AddUnit(unit, false)`, 13 `AddMember(unit, true)`, 14 `AddMember(unit, false)`, 15 `Finish`, 16 `ClearGoal`, 17
/// `KeepNonCitizens`, 18 `KeepGroundAttackers`, 19 `KeepCitizens`, 20 `ResetUnitsPaths`, 21 `RequestAllPaths`, 22
/// `EEComplexUnit::SetActiveGroup` (the unit's group this one).
///
/// # Safety
/// As [`ee_units_group_reference`]; `unit` a live complex unit where one is named.
pub fn ee_units_group_do(g: *mut EeUnitsGroup, op: i32, unit: *mut c_void) {
    let h = &mut GameGroups;
    let u = unit as u64;
    match op {
        0 => go::add(h, g, u),
        1 => go::remove_unit(h, g, u),
        2 => go::clear(h, g),
        3 => go::validate(h, g),
        4 => go::update_kind_flags(h, g),
        5 => go::move_along_found_paths(h, g),
        6 => go::sort_units(h, g),
        7 => go::show_selection_areas(h, g),
        8 => go::refresh_selection_areas(h, g, u),
        9 | 10 => go::add_if_absent(h, g, u, op == 9),
        11 | 12 => go::add_unit(h, g, u, op == 11),
        13 | 14 => go::add_member(h, g, u, op == 13),
        15 => go::finish(h, g),
        16 => go::clear_goal(h, g),
        17..=19 => go::keep(h, g, (op - 17) as u32),
        20 => go::reset_units_paths(h, g),
        21 => go::request_all_paths(h, g),
        22 => go::unit_set_active_group(h, u, g),
        _ => {}
    }
}

/// The members between two groups (`op`): 0 `CopyUnits(other)`, 1
/// `CopyGroup(other)`, 2 `CopySelection(other)`, 3 `EESavedGroup::Assign(selection other)`, 4
/// `SelectSavedGroup(other, true)`, 5 `SelectSavedGroup(other, false)`.
///
/// # Safety
/// `g` and `other` are live groups.
pub fn ee_units_group_with(g: *mut EeUnitsGroup, op: i32, other: *mut EeUnitsGroup) {
    let h = &mut GameGroups;
    match op {
        0 => go::copy_units(h, g, other),
        1 => go::copy_group(h, g, other),
        2 => go::copy_selection(h, g, other),
        3 => go::assign(h, g, other),
        4 | 5 => go::select_saved_group(h, g, other, op == 4),
        _ => {}
    }
}

/// The members that answer a value (`op`, argument `a`): 0 `CountUnitsOfKind(a)`, 1 `HasUnitType(a)`, 2
/// `GetUnitTypeCount(a)`, 3 `FindUnitOfCategory(a)`, 4 `FindUnitWithFlags(a)`, 5 `GetContinent()`, 6 the path of the
/// request carrying unit id `a` (`FindPathRequest(unit)->mPath`), 7 `RepairPointers()`, 8 the kind.
///
/// # Safety
/// As [`ee_units_group_reference`].
pub fn ee_units_group_get(g: *mut EeUnitsGroup, op: i32, a: i64) -> i64 {
    let h = &mut GameGroups;
    match op {
        0 => go::count_units_of_kind(h, g, a) as i64,
        1 => go::has_unit_type(g, a) as i64,
        2 => go::unit_type_count(g, a),
        3 => go::find_unit_of_category(h, g, a) as i64,
        4 => go::find_unit_with_flags(h, g, a as u32) as i64,
        5 => go::continent(h, g) as i64,
        6 => go::path_of_unit(g, a as u32) as i64,
        7 => go::repair_pointers(h, g) as i64,
        8 => go::kind_of(g as usize as u64) as i64,
        _ => 0,
    }
}

/// `SetFormation(formation)`.
///
/// # Safety
/// As [`ee_units_group_reference`]; `formation` 0 or a live formation.
pub fn ee_units_group_set_formation(g: *mut EeUnitsGroup, formation: *mut c_void) {
    go::set_formation(&mut GameGroups, g, formation as u64)
}

/// `GetBounds(out)`: `out` the rectangle's bottom, left, right, top.
pub fn ee_units_group_bounds(g: *mut EeUnitsGroup, out: &mut [f32; 4]) {
    go::bounds(&mut GameGroups, g, out)
}

/// `GetFlags()`'s 17 flags.
pub fn ee_units_group_flags(g: *mut EeUnitsGroup) -> [u8; 17] {
    go::flags(&mut GameGroups, g)
}

/// `Load(major, minor, file)` / `Save(major, minor, file)` (`save`) over the player save's file primitive `f`.
pub fn ee_units_group_file(g: *mut EeUnitsGroup, save: bool, file: *mut c_void, f: EeUnitsPlayerSaveFn) -> i32 {
    let mut s = SaveFile { file, f };
    if save {
        go::save(&mut GameGroups, g, &mut s)
    } else {
        go::load(&mut GameGroups, g, &mut s)
    }
}

/// `SetGoal(goal, queued)`.
pub fn ee_units_group_set_goal(g: *mut EeUnitsGroup, goal: *mut c_void, queued: bool) {
    go::set_goal(&mut GameGroups, g, goal as u64, queued)
}

/// `TellGroup(unit, location)`.
pub fn ee_units_group_tell(g: *mut EeUnitsGroup, unit: *mut c_void, location: [f32; 3]) {
    go::tell_group(&mut GameGroups, g, unit as u64, location)
}

/// The player's groups (`op`): 0 the running groups emptied, released and cleared (`~EEPlayer`, `Reset`, `Clear`), 1
/// `~EEPlayer`'s other groups released, 2 `Reset`'s and `Clear`'s selection and hot-key groups emptied, 3
/// `RemovalsDone`'s, 4 the tick's validation.
///
/// # Safety
/// `player` a live player whose groups are live.
pub fn ee_units_groups_player(player: *mut c_void, op: i32) {
    let (h, p) = (&mut GameGroups, player as u64);
    match op {
        0 => go::release_running(h, p),
        1 => go::release_others(h, p),
        2 => go::clear_selections(h, p),
        3 => go::removals_done(h, p),
        4 => go::validate_player(h, p),
        _ => {}
    }
}

/// `EESaveActiveGroups(file)` over the player save's primitive `f`.
///
/// # Safety
/// `file` the primitive's open file.
pub fn ee_units_groups_save_active(file: *mut c_void, f: EeUnitsPlayerSaveFn) {
    go::save_all(&mut GameGroups, &mut SaveFile { file, f })
}

/// `EELoadActiveGroups(file)`: the first read error; the groups come back at the loaded game's first tick.
///
/// # Safety
/// As [`ee_units_groups_save_active`].
pub fn ee_units_groups_load_active(file: *mut c_void, f: EeUnitsPlayerSaveFn) -> i32 {
    match go::load_all(&mut GameGroups, &mut SaveFile { file, f }) {
        Err(e) => e as i32,
        Ok(lists) => {
            // at the first tick (the units are back), before the graph searches are resolved (EEAfterLoadLast)
            crate::world::game_hooks::after_load(Box::new(move || go::restore_all(&mut GameGroups, &mut { lists })));
            0
        }
    }
}

/// The registered continent manager's record (`gContinentManager`).
pub(crate) fn cm() -> &'static crate::astar::cm::EeAStarCmRecord {
    crate::astar::world_view::registered()
}

/// `gContinentManager.GetPathAreaIDAt(EETileLocation(x, y))`: the path area's id at the tile, 0 if none (was
/// EEGroup.cpp's C++; units round 20).
pub(crate) fn path_area_id_at(x: i32, y: i32) -> u16 {
    let area = cm().area_at(crate::astar::cm_queries::CmArea::PathArea, x, y);
    if area == 0 {
        return 0;
    }
    crate::astar::objects::with_path_area(area, |pa| pa.id).unwrap_or(0)
}

/// `gMapWidth`, `gMapHeight` (the continent manager's record's: ee_game global_objects.rs)
pub(crate) fn map_dimensions() -> (i64, i64) {
    let r = cm();
    (r.width as i64, r.height as i64)
}
