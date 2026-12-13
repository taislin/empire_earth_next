//! Reads and actions on the game UI records.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

type Cpp = *mut core::ffi::c_void;

/// `form->GetMouseLocation()` for the other direct modules.
pub(crate) fn sh_form_mouse(form: Cpp) -> (f32, f32) {
    super::world_form::get(form).map_or((0.0, 0.0), |world| {
        let point = world.mouse_location();
        (point.x, point.y)
    })
}

pub(crate) fn mm_redraw_all() {
    crate::frame::request_redraw();
}
pub(crate) fn manager_lock_for_copy() {
    crate::frame::enter();
}
pub(crate) fn manager_unlock_for_copy() {
    crate::frame::leave();
}

use super::main_form_fields::{with_fields, with_objects};

/// A cancellation must target a living unit on the map.
pub(crate) fn portrait_unit_alive(unit: usize) -> bool {
    with_unit(unit, false, |u| u.hit_points() > 0 && u.has_tile_node())
}

pub(crate) fn um_set_in_editor(manager: usize) {
    if let Some(fields) = super::ui_objects::manager_for(manager) {
        fields.set_in_editor(true);
    }
}
pub(crate) fn um_clear_editor(manager: usize) {
    if let Some(fields) = super::ui_objects::manager_for(manager) {
        fields.set_editor_form(core::ptr::null_mut());
    }
}

// ---- the improvement button's members, through its call record (`UPB(call)`), its pointer (`UPBB(button)`) or
// the status box's control (`SBX(call, ctl)`)

use super::hud_direct::BoxCallHead;

use crate::screens::hud_direct::FormCallHead;

// ---- the main game form's (`R(rec)->mForm`, an `EEUIFMainGame*`), its call record's, its actions' (`EEARust`'s
// record), the mini map's action's, the right-drag command's, the user interface's, the status box call's

/// `R(rec)->mForm`.
pub(crate) fn call_form(rec: &FormCallHead) -> usize {
    rec.o.mForm as usize
}

pub(crate) fn mf_current_group(rec: &FormCallHead) -> u32 {
    with_fields(call_form(rec), |r| r.mCurrentGroup as u32).unwrap_or_default()
}
pub(crate) fn mf_picked_clear(rec: &mut FormCallHead) {
    rec.o.mPicked = None
}
pub(crate) fn mf_caster_clear(rec: &mut FormCallHead) {
    rec.o.mCaster = None
}
/// `MF(rec)->mBuild`'s technology (an `EEABuild`: its `EEARust` record's).
pub(crate) fn mf_build_tech(rec: &FormCallHead) -> i64 {
    with_objects(call_form(rec), |r| if r.mBuild.handle() == 0 { 0 } else { r.mBuild.fields().mTechnology as i64 })
        .unwrap_or_default()
}
pub(crate) fn uim_icon_bar_posted_clear(ui: usize) {
    if let Some(rec) = super::ui_objects::UI.matching(core::ptr::with_exposed_provenance(ui)) {
        rec.mIconBarUpdatePosted.store(false, std::sync::atomic::Ordering::Release);
    }
}
/// The status box call's unit (`(int64_t)mUnit`).
pub(crate) fn status_box_unit(call: &BoxCallHead) -> i64 {
    crate::gamecpp::records::unit_handle_opt(call.o.mUnit) as i64
}
// ---- the engine's subsystems' records (gGraphics', gMouse', gPhysics': each class's plain members, a base the
// RTS class's shim `ee_rts*cpp_fields` upcasts to; the globals are Rust's, gamecpp globals.rs)

use crate::rts::graphics::is_paused as graphics_paused;
use ee_render::gfx::input_views;

pub(crate) fn ug_graphics_paused() -> bool {
    graphics_paused()
}
pub(crate) fn uim_gfx_paused() -> bool {
    graphics_paused()
}
pub(crate) fn gfx_paused() -> bool {
    graphics_paused()
}
/// ResumeGraphics' poll (ui_objects_ffi.rs).
pub(crate) fn ui_graphics_paused() -> bool {
    graphics_paused()
}
/// `gMouse->mPointer = kind` (the cursor's, cursor_ffi.rs).
pub(crate) fn cur_set_pointer(kind: i32) {
    input_views::set_mouse_pointer(kind)
}
pub(crate) fn mouse_shift_off() {
    input_views::set_mouse_shift_mode(false)
}
pub(crate) fn mouse_set_pointer(pointer: i32) {
    input_views::set_mouse_pointer(pointer)
}
pub(crate) fn mm_pointer_clear() {
    input_views::set_mouse_pointer(0)
}
pub(crate) fn mm_pointer() -> i64 {
    i64::from(input_views::mouse_pointer().unwrap_or_default())
}
/// The simulation thread acknowledges stop requests through this flag.
pub(crate) fn ug_timer_running() -> bool {
    crate::gamecpp::records::g_physics_rts().timer_running()
}

// ---- the world's objects: the units, their classes and upgrades, the tech nodes, the players, the options (the
// ee_sim views of their Rust records; a NULL object answers 0)

use ee_sim::world::{ClassView, NodeView, PlayerView, StatsView, UnitView, WorldRead, WorldView};

pub(crate) fn token() -> WorldRead {
    // SAFETY: the UI thread's calls run where the C++ shims read the same objects
    crate::gamecpp::records::world_read()
}

/// The unit `unit`'s view handed to `f` (`default` for 0).
pub(crate) fn with_unit<R>(unit: usize, default: R, f: impl FnOnce(&UnitView<'_>) -> R) -> R {
    let t = token();
    match crate::gamecpp::records::arena_unit_view(&t, unit as u64) {
        Some(u) => f(&u),
        None => default,
    }
}

/// The unit's complex unit's view (`unit->mComplexUnit`) handed to `f`.
fn with_complex<R>(unit: usize, default: R, f: impl FnOnce(&UnitView<'_>) -> R) -> R {
    let t = token();
    match crate::gamecpp::records::arena_unit_view(&t, unit as u64).and_then(|u| u.complex_unit()) {
        Some(c) => f(&c),
        None => default,
    }
}

/// The class upgrade `up`'s view handed to `f`.
fn with_stats<R>(up: usize, default: R, f: impl FnOnce(&StatsView<'_>) -> R) -> R {
    let t = token();
    // SAFETY: a live class upgrade or NULL
    match StatsView::of(&t, up as u64) {
        Some(s) => f(&s),
        None => default,
    }
}

/// The tech node `node`'s view handed to `f`.
fn with_node<R>(node: usize, default: R, f: impl FnOnce(&NodeView<'_>) -> R) -> R {
    let t = token();
    match NodeView::of(&t, node as u64) {
        Some(n) => f(&n),
        None => default,
    }
}

/// The tech node's data (`node->mData`) member `$f`.
macro_rules! node_data {
    ($node:expr, $default:expr, $f:ident) => {
        // SAFETY: live tech node data under WorldRead
        with_node($node, $default, |n| n.data().map_or($default, |d| d.$f))
    };
}

/// The call record's picked unit (`R(rec)->mPicked`).
fn call_picked(rec: &FormCallHead) -> usize {
    crate::gamecpp::records::unit_handle_opt(rec.o.mPicked)
}

/// The status box call's unit (`SBC(call).mUnit`).
fn box_unit(call: &BoxCallHead) -> usize {
    status_box_unit(call) as usize
}

pub(crate) fn mg_unit_complex(unit: usize) -> usize {
    with_unit(unit, 0, |u| u.complex_unit_handle() as usize)
}
pub(crate) fn mg_unit_alive(unit: usize) -> bool {
    with_unit(unit, false, |u| u.hit_points() != 0)
}
pub(crate) fn sh_unit_has_complex(unit: usize) -> bool {
    with_unit(unit, false, |u| u.complex_unit_handle() != 0)
}
pub(crate) fn mg_unit_id(unit: usize) -> u32 {
    with_unit(unit, 0, |u| u.id())
}
pub(crate) fn mg_unit_class_type(unit: usize) -> u32 {
    with_unit(unit, 0, |u| u.class().map_or(0, |c| c.unit_type() as u32))
}
/// `mUnitClass->mCommands[index]` (0 past the nine).
pub(crate) fn mg_class_command(unit: usize, index: u32) -> u64 {
    with_unit(unit, 0, |u| {
        u.class().map_or(0, |c| c.unit_class().fields.mCommands.get(index as usize).map_or(0, |&v| v as u64))
    })
}
pub(crate) fn sh_unit_name_id(unit: usize) -> i64 {
    with_unit(unit, 0, |u| u.class().map_or(0, |c| c.unit_class().fields.mNameStringID as i64))
}
pub(crate) fn mf_picked_is_wall(rec: &FormCallHead) -> bool {
    with_unit(call_picked(rec), false, |u| u.class().is_some_and(|c| c.wall()))
}
pub(crate) fn mf_picked_tile_x(rec: &FormCallHead) -> i64 {
    with_unit(call_picked(rec), 0, |u| u.tile_xy().0)
}
pub(crate) fn mf_picked_tile_y(rec: &FormCallHead) -> i64 {
    with_unit(call_picked(rec), 0, |u| u.tile_xy().1)
}
pub(crate) fn mg_complex_built(complex: usize) -> bool {
    with_unit(complex, false, |u| u.is_built())
}
pub(crate) fn mg_complex_commandable(complex: usize) -> bool {
    with_unit(complex, false, |u| u.commandable())
}
/// `(long)mPower`.
pub(crate) fn sbt_unit_power(unit: usize) -> i64 {
    with_unit(unit, 0, |u| u.power())
}
pub(crate) fn sb_gate_locked(call: &BoxCallHead) -> bool {
    with_complex(box_unit(call), false, |c| c.complex_fields().mIsLocked)
}
/// `mStats->mUnitClass->mArmor[index]` of the status box call's unit (0 past the six).
pub(crate) fn sb_stats_class_armor(call: &BoxCallHead, index: i64) -> i64 {
    with_unit(box_unit(call), 0, |u| {
        u.stats().and_then(|s| s.class()).map_or(0, |c| {
            let armor = c.unit_class().fields.mArmor;
            usize::try_from(index).ok().and_then(|i| armor.get(i).copied()).map_or(0, |v| v as i64)
        })
    })
}
/// `mStats->mArmor[index]` of the status box call's unit (0 past the six).
pub(crate) fn sb_stats_armor(call: &BoxCallHead, index: i64) -> f32 {
    with_unit(box_unit(call), 0.0, |u| {
        u.stats().map_or(0.0, |s| {
            let armor = s.upgrade().fields.mArmor;
            usize::try_from(index).ok().and_then(|i| armor.get(i).copied()).unwrap_or(0.0)
        })
    })
}
pub(crate) fn pt_upgrade_build_scale(up: usize) -> f32 {
    with_stats(up, 0.0, |s| s.upgrade().fields.mBuildTimeScale)
}
/// The complex unit's `mStats->mButton`.
pub(crate) fn unit_stats_button(unit: usize) -> usize {
    with_unit(unit, 0, |u| u.stats().map_or(0, |s| s.button_handle() as usize))
}

pub(crate) fn pt_node_makes_unit(node: usize) -> bool {
    node_data!(node, false, mMakesUnit)
}
/// `(int64_t)R(rec)->mNode->mData->mCalamity` (an `unsigned long`).
pub(crate) fn mf_node_calamity(rec: &FormCallHead) -> i64 {
    let node = crate::tech_tree::objects::handle_of(rec.o.mNode);
    node_data!(node, 0, mCalamity) as i64
}
pub(crate) fn sbt_node_kind(node: usize) -> i64 {
    node_data!(node, 0, mKind) as i64
}
pub(crate) fn sbt_node_class(node: usize) -> i64 {
    node_data!(node, 0, mUnitClass) as i64
}
pub(crate) fn sbt_node_makes_unit(node: usize) -> i64 {
    node_data!(node, false, mMakesUnit) as i64
}
pub(crate) fn sbt_node_calamity(node: usize) -> i64 {
    node_data!(node, 0, mCalamity) as i64
}
pub(crate) fn sbt_node_name_id(node: usize) -> i64 {
    node_data!(node, 0, mNameID) as i64
}
pub(crate) fn mg_node_object(node: usize) -> usize {
    with_node(node, 0, |n| n.fields().mButton.raw())
}
pub(crate) fn mg_node_allowed(node: usize) -> bool {
    with_node(node, false, |n| n.fields().mIsAllowed)
}

pub(crate) fn mg_player_observer(player: usize) -> bool {
    let t = token();
    // SAFETY: a live player or NULL
    { PlayerView::of(&t, player as u64) }.is_some_and(|p| p.observer())
}
pub(crate) fn mg_player_jit_on(player: usize) -> bool {
    let t = token();
    // SAFETY: as above
    { PlayerView::of(&t, player as u64) }.is_some_and(|p| p.player().fields.mJITManufacturing)
}

pub(crate) fn world_options_set_load_type(load_type: i32) {
    if WorldView::global(&token()).is_some() {
        crate::gamecpp::global_objects::with_world_options(|options| options.fields_mut().mLoadType = load_type as u32);
    }
}
/// Clear multiplayer in the game state, separate from the lobby options.
pub(crate) fn um_clear_multiplayer() {
    super::scr_rec::sc_game_state_multiplayer(false)
}
pub(crate) fn ui_mute_in_background() -> bool {
    crate::gamecpp::preferences::mute_in_background()
}

// ---- the button objects', the dialog messages', the selected groups' and the ghosts' records (`EE_REC` rows)

pub(crate) use crate::gamecpp::db_media::button_fields;
use ee_sim::units::obj_fields::EeUnitsGhostFields as GhostF;

pub(crate) fn mg_object_position(object: usize) -> i64 {
    button_fields(object).map_or(0, |r| r.mPosition as i64)
}
pub(crate) fn mg_object_id(object: usize) -> i64 {
    button_fields(object).map_or(0, |r| r.mID as i64)
}

pub(crate) fn mf_info_unit_type(rec: &FormCallHead) -> u32 {
    rec.o.mMessage.and_then(|id| ee_sim::scenario::store::with_message(id, |m| m.mFields.mUnitType as u32)).unwrap_or(0)
}
/// `(int64_t)mDuration` (an `unsigned long`).
pub(crate) fn mf_info_duration(rec: &FormCallHead) -> i64 {
    rec.o.mMessage.and_then(|id| ee_sim::scenario::store::with_message(id, |m| m.mFields.mDuration as i64)).unwrap_or(0)
}

use crate::screens::hud_direct::EeScreensCursorRead as CursorRead;

/// `(int32_t)CR(ctx)->mGroup->mKindFlags` (the selected group's).
pub(crate) fn cur_flags(ctx: &CursorRead) -> i32 {
    let group = ctx.group as u64;
    ee_sim::units::group_obj::kind_flags_of(group)
}
/// `CR(ctx)->mTarget->mComplexUnit->mIsDisabled`.
pub(crate) fn cur_t_disabled(ctx: &CursorRead) -> bool {
    let target = ctx.target as usize;
    with_complex(target, false, |c| c.complex_fields().mIsDisabled)
}

/// `gWorld.GetGhostUnit(ghost)`'s record read by `f` (`default` past the end: the C++ would have crashed).
fn with_ghost<R>(ghost: u32, default: R, f: impl FnOnce(&GhostF) -> R) -> R {
    let Some(g) = ee_sim::app::ghosts::at(ghost as usize).and_then(|g| crate::gamecpp::records::ghost(g.to_raw()))
    else {
        return default;
    };
    f(&g.fields)
}
pub(crate) fn ghost_can_place(ghost: u32) -> bool {
    with_ghost(ghost, false, |g| g.mCanPlace)
}
pub(crate) fn ghost_tile_x(ghost: u32) -> i64 {
    with_ghost(ghost, 0, |g| g.mTileX as i64)
}
pub(crate) fn ghost_tile_y(ghost: u32) -> i64 {
    with_ghost(ghost, 0, |g| g.mTileY as i64)
}
pub(crate) fn ghost_type(ghost: u32) -> u32 {
    let cid = with_ghost(ghost, None, |g| g.mUnitClass);
    let class = crate::gamecpp::records::class_handle(cid);
    let t = token();
    // SAFETY: the ghost's class, a live unit class or NULL
    { ClassView::of(&t, class as u64) }.map_or(0, |c| c.unit_type() as u32)
}

// ---- gWorld's flags and counts, a unit's player and tile node, the form's mouse mode (the world's members the
// layout places; the form's record)

/// Reads a field from `gWorld`'s `WorldView` (`default` without a world).
macro_rules! world_query {
    ($($(#[$meta:meta])* $vis:vis fn $name:ident() -> $ret:ty = $default:expr, |$w:ident| $body:expr;)*) => {
        $(
            $(#[$meta])*
            $vis fn $name() -> $ret {
                let t = token();
                WorldView::global(&t).map_or($default, |$w| $body)
            }
        )*
    };
}

/// `gWorld.mGameScreenActive = active` (the world's record).
fn set_game_screen_active(active: bool) {
    crate::gamecpp::records::g_fields().mGameScreenActive = active;
}

pub(crate) fn ug_screen_active(active: bool) {
    set_game_screen_active(active)
}
pub(crate) fn uim_screen_active() {
    set_game_screen_active(true)
}

world_query! {
    pub(crate) fn sbt_game_resources() -> i64 = 0, |w| i64::from(w.game_options().get().mResources);
    pub(crate) fn ug_custom_civs() -> bool = false, |w| w.game_options().get().mAllowCustomCivs;
    pub(crate) fn loading_saved_game() -> bool = false, |w| w.loading_saved_game();
    pub(crate) fn game_screen_active() -> bool = false, |w| w.game_screen_active();
    pub(crate) fn mf_user_paused() -> bool = false, |w| w.user_paused();
    pub(crate) fn mf_using_carbon() -> bool = false, |w| w.using_carbon();
    /// `(int32_t)gWorld.mNumberOfWondersToWin` (the panel groups' value, panel_groups_ffi.rs).
    pub(crate) fn group_wonders_to_win() -> i32 = 0, |w| w.wonders_to_win() as i32;
    /// `gWorld.mMap`'s RTS record's width (0 without a map).
    pub(crate) fn mm_map_width() -> i32 = 0, |w| w.map().map_or(0, |m| m.as_map().rts.mL195614);
    /// `gWorld.mMap`'s RTS record's height (0 without a map).
    pub(crate) fn mm_map_height() -> i32 = 0, |w| w.map().map_or(0, |m| m.as_map().rts.mL195610);
    /// `gWorld.mMap`'s RTS record's size (0 without a map).
    pub(crate) fn mm_map_size() -> i32 = 0, |w| w.map().map_or(0, |m| m.as_map().rts.mSize);
    /// `(int32_t)gWorld.GetCurrentPlayer()->mPlayerID` (0 without a world or a current player).
    pub(crate) fn current_player_id() -> i32 = 0, |w| w.current_player().map_or(0, |p| p.id() as i32);
}
/// The unit's `mPlayer`.
pub(crate) fn mg_unit_player(unit: usize) -> usize {
    with_unit(unit, 0, |u| u.player().map_or(0, |p| p.handle() as usize))
}
/// `CR(ctx)->mTarget->mTileNode != NULL`.
pub(crate) fn cur_t_on_tile(ctx: &CursorRead) -> bool {
    let target = ctx.target as usize;
    with_unit(target, false, |u| u.has_tile_node())
}
/// `(int64_t)mMouseModes[mUIState]` of the call record's form (0 for a state past the modes).
pub(crate) fn mf_mouse_mode(rec: &FormCallHead) -> i64 {
    with_fields(call_form(rec), |r| {
        usize::try_from(r.mUIState).ok().and_then(|s| r.mMouseModes.get(s)).map_or(0, |&m| m as i64)
    })
    .unwrap_or_default()
}

// ---- the call records' pointers (`R(rec)`, `CR(ctx)`, `UMCALL(call)`), the main group's mode, the form's, the
// improvement button's, the status button's and the mini map's records, the camera's zoom (LLE/UI round 4, fork D)

pub(crate) fn mf_has_wall(rec: &FormCallHead) -> bool {
    rec.o.mWall.is_some()
}
pub(crate) fn mf_first_clear(rec: &mut FormCallHead) {
    rec.o.mFirst = None
}
pub(crate) fn mf_has_first(rec: &FormCallHead) -> bool {
    rec.o.mFirst.is_some()
}
pub(crate) fn mf_unit(rec: &FormCallHead) -> usize {
    crate::gamecpp::records::unit_handle_opt(rec.o.mUnit)
}
pub(crate) fn mf_has_caster(rec: &FormCallHead) -> bool {
    rec.o.mCaster.is_some()
}
pub(crate) fn mf_has_node(rec: &FormCallHead) -> bool {
    rec.o.mNode.is_some()
}
pub(crate) fn mf_has_calamity(rec: &FormCallHead) -> bool {
    !rec.o.mCalamity.is_null()
}
pub(crate) fn mf_has_media_old(rec: &FormCallHead) -> bool {
    !rec.o.mOldMedia.is_null()
}
pub(crate) fn mf_has_media(rec: &FormCallHead) -> bool {
    !rec.o.mMedia.is_null()
}
/// `EEDamageFactor(a, b)`: the damage table's checked read (was EEUserInterface.cpp's ee_screenscpp_md_damage).
pub(crate) fn md_damage(a: i64, b: i64) -> f32 {
    ee_sim::combat::damage_table::ee_combat_damage_factor(a as i32, b as i32)
}
pub(crate) fn md_has_picked(rec: &FormCallHead) -> bool {
    rec.o.mPicked.is_some()
}
/// `CR(ctx)->mTarget != NULL`.
pub(crate) fn cur_has_target(ctx: &CursorRead) -> bool {
    !ctx.target.is_null()
}
/// `MF(rec)->mBuild->mIsQueued = queued` (an `EEABuild`: its `EEARust` record's).
pub(crate) fn build_set_queued(rec: &FormCallHead, queued: bool) {
    with_objects(call_form(rec), |r| {
        if r.mBuild.handle() != 0 {
            r.mBuild.fields().mIsQueued = queued as u8;
        }
    });
}
/// `R(rec)->mFirst->mUnitID == MF(rec)->mCalamity->mCasterID` (false without a first unit or a calamity action).
pub(crate) fn md_is_caster(rec: &FormCallHead) -> bool {
    let first = crate::gamecpp::records::unit_handle_opt(rec.o.mFirst);
    let Some(caster) =
        with_objects(call_form(rec), |r| (r.mCalamity.handle() != 0).then(|| r.mCalamity.fields().mCasterID)).flatten()
    else {
        return false;
    };
    with_unit(first, false, |u| u.id() == caster as u32)
}
/// `gWorld.mCameraControl.mZoom` (0 before the camera exists).
pub(crate) fn cu_camera_zoom() -> f32 {
    crate::gamecpp::camera_io::zoom()
}

// ---- the unit classes' members (`gUnitClassTable[i]`, a unit's or the call's unit's class: ee_sim's class views),
// the map's size (LLE/UI round 4, fork D). A missing class answers 0 (the C++ would have crashed).

use ee_sim::unit_ids::{EEUnitCategory, EEUnitTypeID};

/// `gUnitClassTable[index]`'s view over `f` (`default` for an empty slot or an index past the table).
fn with_class_at<R>(index: i64, default: R, f: impl FnOnce(&ClassView<'_>) -> R) -> R {
    let t = token();
    match usize::try_from(index).ok().and_then(|i| ClassView::by_index(&t, i)) {
        Some(c) => f(&c),
        None => default,
    }
}
/// The unit's class's view over `f`.
fn with_unit_class<R>(unit: usize, default: R, f: impl FnOnce(&ClassView<'_>) -> R) -> R {
    with_unit(unit, None, |u| u.class().map(|c| f(&c))).unwrap_or(default)
}

pub(crate) fn uh_class_exists(index: i32) -> bool {
    with_class_at(index as i64, false, |_| true)
}
pub(crate) fn uh_class_enabled(index: i32) -> bool {
    with_class_at(index as i64, false, |c| c.unit_class().fields.mIsEnabled)
}
pub(crate) fn uh_class_placeable(index: i32) -> bool {
    with_class_at(index as i64, false, |c| c.unit_class().fields.mIsPlayerPlaceable)
}
pub(crate) fn uh_class_category(index: i32) -> i32 {
    with_class_at(index as i64, 0, |c| c.category() as i32)
}
pub(crate) fn uh_class_type(index: i32) -> i32 {
    with_class_at(index as i64, 0, |c| c.unit_type() as i32)
}
/// `(int64_t)gUnitClassTable[(long)class]->mNameStringID`.
pub(crate) fn sh_class_name_id(unit_class: i64) -> i64 {
    with_class_at(unit_class as i32 as i64, 0, |c| c.unit_class().fields.mNameStringID as i64)
}
pub(crate) fn sh_class_epoch(unit_class: i64) -> i64 {
    with_class_at(unit_class as i32 as i64, 0, |c| c.unit_class().fields.mEpoch as i64)
}
/// `(int64_t)mFamily` (an `unsigned long`).
pub(crate) fn sh_class_family(unit_class: i64) -> i64 {
    with_class_at(unit_class as i32 as i64, 0, |c| c.family() as i64)
}
/// The unit's class turns (`mAngularAcceleration > 0`).
pub(crate) fn sh_unit_turns(unit: usize) -> bool {
    with_unit_class(unit, false, |c| c.unit_class().fields.mAngularAcceleration > 0.0)
}
pub(crate) fn mg_complex_airport(complex: usize) -> bool {
    with_unit_class(complex, false, |c| c.unit_type() == EEUnitTypeID::kUnitTypeAirport as u64)
}
/// The status box call's unit is a gate.
pub(crate) fn sb_is_gate_fill(call: &BoxCallHead) -> bool {
    with_unit_class(box_unit(call), false, |c| c.category() == EEUnitCategory::kUnitCategoryGate as u64)
}
pub(crate) fn sbt_class_naval_building(class: usize) -> bool {
    let t = token();
    // SAFETY: the shim's contract: a live unit class or NULL
    { ClassView::of(&t, class as u64) }
        .is_some_and(|c| c.category() == EEUnitCategory::kUnitCategoryNavalBuilding as u64)
}
/// The unit's class's improvement factor of the call's button's attribute (None past the factors or without one).
fn up_factor(attribute: i64, unit: usize) -> Option<ee_data::tables::EeDataUpgradeFactor> {
    let attribute = usize::try_from(attribute).ok()?;
    with_unit_class(unit, None, |c| {
        let improvements = ee_data::tables::upgrade_by_addr(c.links().mImprovements.raw() as usize)?;
        improvements.mFactors.get(attribute).copied()
    })
}
pub(crate) fn improvement_step(unit: usize, attribute: i64) -> f32 {
    up_factor(attribute, unit).map_or(0.0, |f| f.mOffset)
}
pub(crate) fn improvement_cost_factor(unit: usize, attribute: i64) -> f32 {
    up_factor(attribute, unit).map_or(0.0, |f| f.mScale)
}
/// `gUnitClassTable[R(rec)->mNode->mData->mUnitClass] != NULL`.
pub(crate) fn mf_node_class_exists(rec: &FormCallHead) -> bool {
    let node = crate::tech_tree::objects::handle_of(rec.o.mNode);
    let class = node_data!(node, -1, mUnitClass) as i64;
    with_class_at(class, false, |_| true)
}

// A call may point at the editor's tools instead of the main form's own
// placements. Keep both sources distinct and end each borrow before callbacks.
use crate::screens::mouse_modes::Placement;
use crate::screens::mouse_modes::{EeScreensBuildGateFields as GateF, EeScreensBuildWallFields as WallF};
#[cfg(not(test))]
use crate::screens::placement_ffi as placement;

#[cfg(not(test))]
fn call_wall(rec: &FormCallHead) -> Placement<WallF> {
    rec.o.mWall.clone().expect("active wall placement")
}

#[cfg(not(test))]
fn call_gate(rec: &FormCallHead) -> Placement<GateF> {
    rec.o.mGate.clone().expect("active gate placement")
}

#[cfg(not(test))]
pub(crate) fn mf_wall_cancel(rec: &FormCallHead) {
    placement::ee_screens_wall_cancel(&call_wall(rec))
}
#[cfg(not(test))]
pub(crate) fn mf_gate_cancel(rec: &FormCallHead) {
    placement::ee_screens_gate_cancel(&call_gate(rec))
}
#[cfg(not(test))]
pub(crate) fn mf_wall_build(rec: &FormCallHead) {
    placement::ee_screens_wall_build(&call_wall(rec))
}
#[cfg(not(test))]
pub(crate) fn mf_gate_build(rec: &FormCallHead, x: f32, y: f32, direction: i32) {
    placement::ee_screens_gate_build(&call_gate(rec), x, y, direction)
}
#[cfg(not(test))]
pub(crate) fn md_gate_clear(rec: &FormCallHead) {
    placement::ee_screens_gate_clear_ghosts(&call_gate(rec))
}

fn form_wall(form: usize) -> Placement<WallF> {
    super::main_form_fields::wall(form).expect("live placement HUD")
}

fn form_gate(form: usize) -> Placement<GateF> {
    super::main_form_fields::gate(form).expect("live placement HUD")
}

pub(crate) fn mf_wall_start_x(rec: &FormCallHead) -> f32 {
    form_wall(call_form(rec)).get(|w| w.start.x)
}
pub(crate) fn mf_wall_start_y(rec: &FormCallHead) -> f32 {
    form_wall(call_form(rec)).get(|w| w.start.y)
}
pub(crate) fn mf_wall_set_technology(rec: &FormCallHead, technology: i32) {
    form_wall(call_form(rec)).set(|w| w.technology = technology)
}
pub(crate) fn mf_gate_set_technology(rec: &FormCallHead, technology: i32) {
    form_gate(call_form(rec)).set(|g| g.technology = technology)
}
/// `mBuildGate.mUnitClass = gUnitClassTable[R(rec)->mNode->mData->mUnitClass]` (NULL without a node or a class).
pub(crate) fn mf_gate_class_from_node(rec: &FormCallHead) {
    let node = crate::tech_tree::objects::handle_of(rec.o.mNode);
    let class = with_class_at(node_data!(node, -1, mUnitClass) as i64, 0, |c| c.handle() as usize);
    form_gate(call_form(rec)).set(|g| g.unit_class = class)
}
#[cfg(not(test))]
pub(crate) fn mf_wall_initialize(rec: &FormCallHead) {
    let player = current_player_id();
    placement::ee_screens_wall_initialize(&form_wall(call_form(rec)), player)
}
#[cfg(not(test))]
pub(crate) fn mf_gate_initialize(rec: &FormCallHead) {
    let player = current_player_id();
    placement::ee_screens_gate_initialize(&form_gate(call_form(rec)), player)
}
#[cfg(not(test))]
pub(crate) fn mf_wall_terminate(rec: &FormCallHead) {
    placement::ee_screens_wall_terminate(&form_wall(call_form(rec)))
}
#[cfg(not(test))]
pub(crate) fn mf_gate_terminate(rec: &FormCallHead) {
    placement::ee_screens_gate_terminate(&form_gate(call_form(rec)))
}
/// `(int64_t)mBuildGate.mDirection`.
pub(crate) fn mf_gate_direction(rec: &FormCallHead) -> i64 {
    form_gate(call_form(rec)).get(|g| g.direction as i64)
}
pub(crate) fn mf_set_gate_direction(rec: &FormCallHead, value: i64) {
    form_gate(call_form(rec)).set(|g| g.direction = value as i32)
}
/// `(int64_t)mBuildWall.mState` (an unsigned 32-bit state).
pub(crate) fn mf_wall_state(rec: &FormCallHead) -> i64 {
    form_wall(call_form(rec)).get(|w| w.state as i64)
}
pub(crate) fn mf_set_wall_state(rec: &FormCallHead, value: i64) {
    form_wall(call_form(rec)).set(|w| w.state = value as u32)
}
/// The form's gate ghosts cleared (`MGF(form)`: the form, its UIForm base first).
#[cfg(not(test))]
pub(crate) fn sc_mg_clear_gate_ghosts(form: usize) {
    placement::ee_screens_gate_clear_ghosts(&form_gate(form))
}

/// `ee_units_uu_targetable(0, CR(ctx)->mTarget->mUnitClass, 0)` (false without a target).
pub(crate) fn cur_t_targetable(ctx: &CursorRead) -> bool {
    let target = ctx.target as usize;
    let class = with_unit(target, 0, |u| u.class().map_or(0, |c| c.handle()));
    ee_sim::units::uu_ffi::ee_units_uu_targetable(0, class, 0) != 0
}

// ---- the actions' and the chat log's Rust functions, called directly (LLE/UI round 4, fork D)

#[cfg(not(test))]
pub(crate) fn actions_process() {
    crate::screens::actions_ffi::ee_screens_actions_process()
}
#[cfg(not(test))]
pub(crate) fn chat_log_clear() {
    crate::screens::chat_log_ffi::ee_screens_chat_log_clear()
}

#[cfg(test)]
mod button_tests {
    #[test]
    fn command_metadata_ignores_absent_and_unregistered_buttons() {
        for object in [0, usize::MAX] {
            assert_eq!(super::mg_object_id(object), 0);
            assert_eq!(super::mg_object_position(object), 0);
        }
    }
}

#[cfg(test)]
mod record_tests {
    use super::*;

    #[test]
    fn uninitialized_and_retired_hud_slots_do_not_expose_payloads() {
        use super::super::main_form_fields::{register_objects, remove_objects};
        let mut call = FormCallHead::default();
        let key = 0x7211;
        call.o.mForm = core::ptr::with_exposed_provenance_mut(key);
        register_objects(key);
        assert_eq!(mf_build_tech(&call), 0);
        assert!(!md_is_caster(&call));
        build_set_queued(&call, true);
        remove_objects(key);
        assert_eq!(mf_build_tech(&call), 0);
        assert!(!md_is_caster(&call));
        build_set_queued(&call, false);
        assert_eq!(mf_current_group(&call), 0);
        assert_eq!(mf_mouse_mode(&call), 0);
    }
}
