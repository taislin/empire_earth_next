//! Reads and actions on the game UI records.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use crate::gamecpp::records::{self, read_unit, read_unit_in, UnitKey};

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
    read_unit(UnitKey::Handle(unit), |w, u| {
        Some(u.unit.mHitPoints > 0 && u.rts.mTileNode.is_some() && w.units().get(u.unit.mComplexUnit?).is_some())
    })
    .unwrap_or(false)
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
        rec.posts.acknowledge_icon_bar();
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

// Resolve technology IDs in the node store. Unit reads use the arena key directly.
use crate::tech_tree::objects as tt;
use ee_sim::world::ClassView;

macro_rules! node_data {
    ($node:expr, $default:expr, $f:ident) => {
        tt::node_of_handle($node)
            .and_then(|id| ee_sim::tech::tree_objects::with_node_data(id, |data| data.fields.$f))
            .unwrap_or($default)
    };
}

pub(crate) fn mg_unit_complex(unit: usize) -> usize {
    records::complex_of(unit)
}
pub(crate) fn mg_unit_alive(unit: usize) -> bool {
    records::try_with_unit(unit, |u| u.unit.mHitPoints != 0).unwrap_or(false)
}
pub(crate) fn sh_unit_has_complex(unit: usize) -> bool {
    records::complex_of(unit) != 0
}
pub(crate) fn mg_unit_id(unit: usize) -> u32 {
    records::try_with_unit(unit, |u| u.rts.mUnitID).unwrap_or(0)
}
pub(crate) fn mg_unit_class_type(unit: usize) -> u32 {
    records::try_with_unit_class(unit, |c| c.fields.mUnitType as u32).unwrap_or(0)
}
/// `mUnitClass->mCommands[index]` (0 past the nine).
pub(crate) fn mg_class_command(unit: usize, index: u32) -> u64 {
    records::try_with_unit_class(unit, |c| c.fields.mCommands.get(index as usize).copied())
        .flatten()
        .map_or(0, |v| v as u64)
}
pub(crate) fn sh_unit_name_id(unit: usize) -> i64 {
    records::try_with_unit_class(unit, |c| c.fields.mNameStringID as i64).unwrap_or(0)
}
pub(crate) fn mf_picked_is_wall(rec: &FormCallHead) -> bool {
    let Some(owner) = rec.owner.or(rec.scope.owner) else { return false };
    rec.o
        .mPicked
        .and_then(|id| read_unit_in(owner, UnitKey::Id(id), |w, u| Some(w.class(u.unit.mUnitClass?)?.fields.mIsWall)))
        .unwrap_or(false)
}
pub(crate) fn mf_picked_tile_x(rec: &FormCallHead) -> i64 {
    let Some(owner) = rec.owner.or(rec.scope.owner) else { return 0 };
    rec.o.mPicked.and_then(|id| read_unit_in(owner, UnitKey::Id(id), |_, u| Some(u.rts.mTileX as i64))).unwrap_or(0)
}
pub(crate) fn mf_picked_tile_y(rec: &FormCallHead) -> i64 {
    let Some(owner) = rec.owner.or(rec.scope.owner) else { return 0 };
    rec.o.mPicked.and_then(|id| read_unit_in(owner, UnitKey::Id(id), |_, u| Some(u.rts.mTileY as i64))).unwrap_or(0)
}
pub(crate) fn mg_complex_built(complex: usize) -> bool {
    records::try_with_unit(complex, |u| u.complex.mIsBuilt).unwrap_or(false)
}
pub(crate) fn mg_complex_commandable(complex: usize) -> bool {
    records::try_with_unit(complex, |u| u.complex.mIsCommandable).unwrap_or(false)
}
/// `(long)mPower`.
pub(crate) fn sbt_unit_power(unit: usize) -> i64 {
    records::try_with_unit(unit, |u| u.complex.mPower as i64).unwrap_or(0)
}
pub(crate) fn sb_gate_locked(call: &BoxCallHead) -> bool {
    call.o
        .mUnit
        .and_then(|id| read_unit(UnitKey::Id(id), |w, u| Some(w.units().get(u.unit.mComplexUnit?)?.complex.mIsLocked)))
        .unwrap_or(false)
}
/// `mStats->mUnitClass->mArmor[index]` of the status box call's unit (0 past the six).
pub(crate) fn sb_stats_class_armor(call: &BoxCallHead, index: i64) -> i64 {
    let Some(id) = call.o.mUnit else { return 0 };
    read_unit(UnitKey::Id(id), |world, unit| {
        let stats = world.upgrade(unit.unit.mStats?.raw() as u64)?;
        let class = world.class(stats.class_id()?)?;
        class.fields.mArmor.get(usize::try_from(index).ok()?).copied().map(i64::from)
    })
    .unwrap_or(0)
}
/// The upgrade's own armor, independent of the base class.
pub(crate) fn sb_stats_armor(call: &BoxCallHead, index: i64) -> f32 {
    let Some(id) = call.o.mUnit else { return 0.0 };
    read_unit(UnitKey::Id(id), |world, unit| {
        let stats = world.upgrade(unit.unit.mStats?.raw() as u64)?;
        stats.fields.mArmor.get(usize::try_from(index).ok()?).copied()
    })
    .unwrap_or(0.)
}
/// The portrait queries the technology and its owner's upgrade in one world snapshot.
/// A zero build scale is distinct from missing data or a non-production technology.
pub(crate) fn portrait_build_scale(unit: usize, node: usize) -> Option<f32> {
    let node = tt::node_of_handle(node)?;
    super::hud_views::unit_owner(UnitKey::Handle(unit), |w, _, owner| {
        let data = &w.tech().node_data(node)?.fields;
        if !data.mMakesUnit {
            return None;
        }
        let upgrade = *owner.player().objects.upgrades.get(data.mUnitClass as u32 as usize)?;
        Some(w.upgrade(upgrade)?.fields.mBuildTimeScale)
    })
}

/// The complex unit's `mStats->mButton`.
pub(crate) fn unit_stats_button(unit: usize) -> usize {
    read_unit(UnitKey::Handle(unit), |w, u| Some(w.upgrade(u.unit.mStats?.raw() as u64)?.button_handle() as usize))
        .unwrap_or(0)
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
    tt::node_of_handle(node).map_or(0, |id| tt::nf(id).mButton.raw())
}
pub(crate) fn mg_node_allowed(node: usize) -> bool {
    tt::node_of_handle(node).is_some_and(|id| tt::nf(id).mIsAllowed)
}

pub(crate) fn mg_player_observer(player: usize) -> bool {
    ee_sim::units::player::with_player(player as u64, |p| p.rts.mObserverMode).unwrap_or(false)
}
pub(crate) fn mg_player_jit_on(player: usize) -> bool {
    ee_sim::units::player::with_player(player as u64, |p| p.fields.mJITManufacturing).unwrap_or(false)
}

pub(crate) fn select_default_scenario(name: super::game_cpp::EeScreensShimText) {
    // The game's world hook publishes the address of the static WorldM object.
    let published = ee_sim::world::game_hooks::is_installed();
    crate::gamecpp::global_objects::with_world_options(|options| {
        options.select_default_scenario(published, name.bytes())
    });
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
use ee_sim::units::obj_fields::GhostKey;

pub(crate) fn mg_object_position(object: usize) -> i64 {
    button_fields(object).map_or(0, |r| r.mPosition as i64)
}
pub(crate) fn mg_object_id(object: usize) -> i64 {
    button_fields(object).map_or(0, |r| r.mID as i64)
}

/// `(int64_t)mDuration` (an `unsigned long`).
pub(crate) fn mf_info_duration(rec: &FormCallHead) -> i64 {
    rec.o.mMessage.and_then(|id| ee_sim::scenario::store::with_message(id, |m| m.mFields.mDuration as i64)).unwrap_or(0)
}

use crate::screens::hud_direct::EeScreensCursorRead as CursorRead;

/// `(int32_t)CR(ctx)->mGroup->mKindFlags` (the selected group's).
pub(crate) fn cur_flags(ctx: &CursorRead) -> i32 {
    let group = ctx.group as u64;
    ee_sim::world::GroupView::of(ctx.token, group).map_or(0, |g| g.kind_flags())
}
/// `CR(ctx)->mTarget->mComplexUnit->mIsDisabled`.
pub(crate) fn cur_t_disabled(ctx: &CursorRead) -> bool {
    let Some(owner) = ctx.owner else { return false };
    let target = ctx.target as usize;
    read_unit_in(owner, UnitKey::Handle(target), |w, u| Some(w.units().get(u.unit.mComplexUnit?)?.complex.mIsDisabled))
        .unwrap_or(false)
}

pub(crate) fn ghost_can_place(rec: &FormCallHead, ghost: u32) -> bool {
    rec.owner
        .and_then(|owner| {
            owner.inspect(std::panic::Location::caller(), |world| GhostKey::Index(ghost as usize).snapshot_in(world))
        })
        .is_some_and(|g| g.fields.mCanPlace)
}
pub(crate) fn ghost_tile_x(rec: &FormCallHead, ghost: u32) -> i64 {
    rec.owner
        .and_then(|owner| {
            owner.inspect(std::panic::Location::caller(), |world| GhostKey::Index(ghost as usize).snapshot_in(world))
        })
        .map_or(0, |g| i64::from(g.fields.mTileX))
}
pub(crate) fn ghost_tile_y(rec: &FormCallHead, ghost: u32) -> i64 {
    rec.owner
        .and_then(|owner| {
            owner.inspect(std::panic::Location::caller(), |world| GhostKey::Index(ghost as usize).snapshot_in(world))
        })
        .map_or(0, |g| i64::from(g.fields.mTileY))
}
pub(crate) fn ghost_type(rec: &FormCallHead, ghost: u32) -> u32 {
    rec.owner
        .and_then(|owner| {
            owner.inspect(std::panic::Location::caller(), |world| GhostKey::Index(ghost as usize).snapshot_in(world))
        })
        .map_or(0, |g| g.class.kind as u32)
}

// ---- gWorld's flags and counts, a unit's player and tile node, the form's mouse mode (the world's members the
// layout places; the form's record)

/// Reads a field from `gWorld`'s `WorldView` (`default` without a world).
macro_rules! world_query {
    ($($(#[$meta:meta])* $vis:vis fn $name:ident() -> $ret:ty = $default:expr, |$w:ident| $body:expr;)*) => {
        $(
            $(#[$meta])*
            $vis fn $name() -> $ret {
                super::hud_views::dispatch(|screen| screen.live.map_or($default, |$w| $body))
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
}

/// Sample the dimensions together before applying the minimap transformation.
pub(crate) fn map_dimensions() -> super::mini_map::EeScreensMiniMapUpdate {
    super::hud_views::dispatch(|screen| {
        let Some(map) = screen.live.and_then(|world| world.map()) else { return Default::default() };
        let rts = &map.as_map().rts;
        super::mini_map::EeScreensMiniMapUpdate {
            width: rts.mL195614,
            height: rts.mL195610,
            size: rts.mSize,
            ..Default::default()
        }
    })
}

/// The unit's `mPlayer`.
pub(crate) fn mg_unit_player(unit: usize) -> usize {
    records::unit_player(unit)
}
/// `CR(ctx)->mTarget->mTileNode != NULL`.
pub(crate) fn cur_t_on_tile(ctx: &CursorRead) -> bool {
    let target = ctx.target as usize;
    records::try_with_unit(target, |u| u.rts.mTileNode.is_some()).unwrap_or(false)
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
pub(crate) fn md_damage(rec: &FormCallHead, a: i64, b: i64) -> f32 {
    rec.owner.map_or(0.0, |owner| {
        owner.inspect(std::panic::Location::caller(), |world| world.unit_classes().damage_factor(a as i32, b as i32))
    })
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
    records::try_with_unit(first, |u| u.rts.mUnitID == caster as u32).unwrap_or(false)
}

// ---- the unit classes' members (`gUnitClassTable[i]`, a unit's or the call's unit's class: ee_sim's class views),
// the map's size (LLE/UI round 4, fork D). A missing class answers 0 (the C++ would have crashed).

use ee_sim::unit_ids::{EEUnitCategory, EEUnitTypeID};

/// The unit's class's view over `f`.
fn with_unit_class<R>(unit: usize, default: R, f: impl FnOnce(&ClassView<'_>) -> R) -> R {
    records::try_with_unit_class(unit, |c| f(&ClassView::from_class(c))).unwrap_or(default)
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
    call.o
        .mUnit
        .and_then(|id| {
            read_unit(UnitKey::Id(id), |w, u| {
                Some(w.class(u.unit.mUnitClass?)?.fields.mCategory == EEUnitCategory::kUnitCategoryGate as u32)
            })
        })
        .unwrap_or(false)
}
pub(crate) fn sbt_class_naval_building(rec: &FormCallHead, index: i64) -> bool {
    rec.class_at(index, |c| c.fields.mCategory == EEUnitCategory::kUnitCategoryNavalBuilding as u32).unwrap_or(false)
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
    rec.class_at(class, |_| ()).is_some()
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
    if let (Some(owner), Some(session)) = (rec.owner, rec.session.as_deref()) {
        placement::ee_screens_gate_clear_ghosts(&call_gate(rec), owner, session);
    }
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
    let class = rec.class_at(node_data!(node, -1, mUnitClass) as i64, |c| c.as_handle() as usize).unwrap_or(0);
    form_gate(call_form(rec)).set(|g| g.unit_class = class)
}
#[cfg(not(test))]
pub(crate) fn mf_wall_initialize(rec: &FormCallHead) {
    let player = super::hud_views::local_player_id();
    placement::ee_screens_wall_initialize(&form_wall(call_form(rec)), player)
}
#[cfg(not(test))]
pub(crate) fn mf_gate_initialize(rec: &FormCallHead) {
    let player = super::hud_views::local_player_id();
    placement::ee_screens_gate_initialize(&form_gate(call_form(rec)), player)
}
#[cfg(not(test))]
pub(crate) fn mf_wall_terminate(rec: &FormCallHead) {
    placement::ee_screens_wall_terminate(&form_wall(call_form(rec)))
}
#[cfg(not(test))]
pub(crate) fn mf_gate_terminate(rec: &FormCallHead) {
    if let (Some(owner), Some(session)) = (rec.owner, rec.session.as_deref()) {
        placement::ee_screens_gate_terminate(&form_gate(call_form(rec)), owner, session);
    }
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
    let Some(state) = super::world_form::get_by_key(form) else { return };
    let Some(hud) = state.hud.as_ref() else { return };
    placement::ee_screens_gate_clear_ghosts(&hud.gate, hud.owner, &hud.session)
}

/// Retain the dispatching HUD through the clear, including the first ghost count.
#[cfg(not(test))]
pub(crate) fn sc_mg_clear_ghosts(form: usize) {
    let Some(state) = super::world_form::get_by_key(form) else { return };
    let Some(hud) = state.hud.as_ref() else { return };
    let _ghosts = hud.session.ghost_units.section.lock();
    crate::gamecpp::world::clear_ghosts(hud.owner);
}

/// `ee_units_uu_targetable(0, CR(ctx)->mTarget->mUnitClass, 0)` (false without a target).
pub(crate) fn cur_t_targetable(ctx: &CursorRead) -> bool {
    let target = ctx.target as usize;
    let class = records::unit_class(target) as u64;
    ee_sim::units::uu_ffi::ee_units_uu_targetable(0, class, 0) != 0
}

// ---- the actions' and the chat log's Rust functions, called directly (LLE/UI round 4, fork D)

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
        let scope = crate::sim_world::WorldScope::read();
        let mut call = FormCallHead::new(&scope);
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
