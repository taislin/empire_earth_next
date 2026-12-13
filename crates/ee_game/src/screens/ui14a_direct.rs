//! `EEUserInterface.cpp`'s one-statement shims answered in Rust (UI round 14): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= ui14a_direct::name` in game_cpp.rs. Each was a C++ shim whose
//! statement read a plain member of a unit, a class, a player or the main game form (all Rust records), made a game
//! message from such members, or forwarded to a Rust export: the statement is made here in place. The logic over
//! `Cpp` and its tests on the recording fake are unchanged.
//!
//! As the other direct modules do, a NULL object the C++ would have crashed on is the caller's contract.

// (the casts of `long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;

use ee_base::time::{EeTimePoll, PlatClock, TIME};
use ee_sim::message_ids::EEMessageID as M;
use ee_sim::units::uc_is::{
    ee_units_uc_is, EE_UNITS_UC_IS_AIR_BASE, EE_UNITS_UC_IS_CRUSADER, EE_UNITS_UC_IS_PRIEST, EE_UNITS_UC_IS_TRANSPORT,
};

use super::main_form_fields::{main_group_key, with_group, with_objects};
use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
use crate::gamecpp::records as r;
use crate::screens::es_direct;
use crate::screens::hud_direct::{BoxCallHead, CppWide, EeScreensCursorRead as CursorRead, FormCallHead};
use crate::screens::main_form_ffi;
use crate::screens::main_form_fields::EeScreensMainFormObjects as MfO;
use crate::screens::main_group::{EE_SCREENS_MGR_DO_OPEN, EE_SCREENS_MGR_DO_REFRESH, EE_SCREENS_MGR_DO_WANTS_REFRESH};
use crate::screens::main_group_ffi::ee_screens_main_group_member;

// ---- the objects the shims' arguments name

/// The call's form (`R(inRec)->mForm`, the `EEUIFMainGame*`).
fn form(rec: &FormCallHead) -> *mut c_void {
    rec.o.mForm
}
/// Extract a slot before invoking any game callbacks. A nested call may tear
/// down the form or install a replacement action. Neither may be overwritten.
fn dispatch_action<R>(
    form: *mut c_void,
    slot: fn(&mut MfO) -> &mut GameAction,
    run: impl FnOnce(&mut GaF) -> R,
) -> Option<R> {
    let mut action = with_objects(form as usize, |objects| core::mem::take(slot(objects)))?;
    if action.handle() == 0 {
        return None;
    }
    let result = run(&mut action.fields());
    with_objects(form as usize, |objects| {
        let target = slot(objects);
        if target.handle() == 0 {
            core::mem::swap(target, &mut action);
        }
    });
    Some(result)
}

/// Keep all form-record access scoped to the operation. Firing a shortcut can
/// issue a new selection and synchronously replace the command group.
#[derive(Clone, Copy)]
pub(crate) struct Shortcuts(pub(super) *mut super::ui_make::RustMainGameForm);
impl Shortcuts {
    pub(super) fn with<R>(&self, f: impl FnOnce(&mut super::hud_shortcuts::Groups) -> R) -> R {
        super::main_form_fields::with_shortcuts(self.0 as usize, |slot| f(slot.get_or_insert_with(Default::default)))
            .expect("live shortcut HUD")
    }

    pub(super) fn release(self) {
        if let Some(groups) = super::main_form_fields::with_shortcuts(self.0 as usize, Option::take).flatten() {
            super::hud_shortcuts::live::destroy(*groups);
        }
    }
}

/// `gUIManager->GetMainGameForm()`.
fn main_game_form() -> *mut c_void {
    super::ui_objects::main_game_form()
}
/// `unit->mUnitClass` (`GetUnitClass()`, `GetClass()`).
fn class_of(unit: usize) -> usize {
    r::unit_class(unit)
}
/// `unit->mComplexUnit` (`GetComplexUnit()`).
fn complex_of(unit: usize) -> usize {
    r::complex_of(unit)
}
/// `unit->mUnitID` as a message value (an `unsigned long`).
fn id_of(unit: usize) -> V<'static> {
    V::integer(r::rts(unit).mUnitID as i64)
}
/// The cursor's selected unit `i` (`ee_units_group_unit(mGroup, i)`, an `EEComplexUnit*`).
fn selected(ctx: &CursorRead, i: u32) -> usize {
    crate::gamecpp::message::group_unit(ctx.group as usize, i as i32)
}
/// `ee_units_uc_is(EEUnitClass::H(unit->GetUnitClass()), which)`.
fn unit_is(unit: usize, which: i32) -> bool {
    ee_units_uc_is(class_of(unit) as u64, which)
}
/// A `(long)` message value of a 64-bit argument.
fn long(v: i64) -> V<'static> {
    V::integer(v as i32 as i64)
}
/// A `GE2DPoint` message value.
fn point(x: f32, y: f32) -> V<'static> {
    V { floats: [x, y, 0.0], is_float: true, ..V::integer(0) }
}
/// `gCommunications->ProcessLocalUserInput(EENewMRecord(kind, {values}), kSlotNone)`.
fn send(kind: M, values: &[V]) {
    es_direct::send_local(new_record(kind as u8, values));
}

// ---- the cursor's reads (EEUIFMainGame.cpp's; cursor_calls.rs)

/// `mTarget->mComplexUnit->IsProtected()`.
pub(crate) fn cur_t_protected(ctx: &CursorRead) -> bool {
    let c = r::cx(complex_of(ctx.target as usize));
    c.mIsDisabled && (c.mDisabledReason == 0x1a || c.mDisabledReason == 0x1c)
}
pub(crate) fn cur_t_has_complex(ctx: &CursorRead) -> bool {
    complex_of(ctx.target as usize) != 0
}
/// `mTarget->mStats->GetScale()`.
pub(crate) fn cur_t_scale(ctx: &CursorRead) -> f32 {
    r::stats(ee_sim::ids::StatsHandle::opt_raw(r::un(ctx.target as usize).mStats)).mScale
}
pub(crate) fn cur_t_tile_x(ctx: &CursorRead) -> i32 {
    r::rts(ctx.target as usize).mTileX as i32
}
pub(crate) fn cur_t_tile_y(ctx: &CursorRead) -> i32 {
    r::rts(ctx.target as usize).mTileY as i32
}
pub(crate) fn cur_sel_air_base(ctx: &CursorRead, index: u32) -> bool {
    unit_is(selected(ctx, index), EE_UNITS_UC_IS_AIR_BASE)
}
pub(crate) fn cur_sel_crusader(ctx: &CursorRead, index: u32) -> bool {
    unit_is(selected(ctx, index), EE_UNITS_UC_IS_CRUSADER)
}
pub(crate) fn cur_sel_priest(ctx: &CursorRead, index: u32) -> bool {
    unit_is(selected(ctx, index), EE_UNITS_UC_IS_PRIEST)
}

// ---- the main game form's calls (main_form_calls.rs)

/// `mForm->SetUIState(state)`.
pub(crate) fn mf_set_ui_state(rec: &FormCallHead, state: i32) {
    main_form_ffi::set_ui_state_of(form(rec), state as i32 as i64)
}
/// `gWorld.GetCurrentPlayer() == mPicked->mPlayer`.
pub(crate) fn picked_owned_by_current(rec: &FormCallHead) -> bool {
    es_direct::current_player() == r::unit_player(r::unit_handle_opt(rec.o.mPicked))
}
/// `mFirst->GetUnitClass()->mMinRange`.
pub(crate) fn first_min_range(rec: &FormCallHead) -> f32 {
    r::uc(class_of(r::unit_handle_opt(rec.o.mFirst))).mMinRange
}
pub(crate) fn mf_group_reset(rec: &FormCallHead) {
    update_group(form(rec), |group| group.mReset = true)
}
pub(crate) fn mf_group_refresh(rec: &FormCallHead) {
    ee_screens_main_group_member(main_group_key(form(rec) as usize), EE_SCREENS_MGR_DO_REFRESH, 0, 0);
}
pub(crate) fn mf_group_wants_refresh(rec: &FormCallHead) -> bool {
    let group = main_group_key(form(rec) as usize);
    ee_screens_main_group_member(group, EE_SCREENS_MGR_DO_WANTS_REFRESH, 0, 0) != 0
}
pub(crate) fn mf_main_group_open(rec: &FormCallHead) {
    ee_screens_main_group_member(main_group_key(form(rec) as usize), EE_SCREENS_MGR_DO_OPEN, 0, 0);
}
pub(crate) fn mf_main_group_clear_l20(rec: &FormCallHead) {
    update_group(form(rec), |group| group.mL20 = 0)
}
/// An update may synchronously replace the main group. Mutate only the
/// selected field, with no retained reference to the old group.
fn update_group(form: *mut c_void, set: impl FnOnce(&mut crate::screens::main_form_fields::EeScreensMainGroupFields)) {
    with_group(main_group_key(form as usize), |group| set(&mut group.fields));
}
/// The form owns its timer. Replacing or clearing it releases the previous poll.
pub(crate) fn mf_poll_new(rec: &FormCallHead, milliseconds: u32) {
    let poll = EeTimePoll::new(&TIME, &PlatClock, milliseconds, 0, false);
    with_objects(form(rec) as usize, |o| o.mPoll = Some(Box::new(poll)));
}
pub(crate) fn mf_poll_start(rec: &FormCallHead) {
    with_objects(form(rec) as usize, |o| {
        if let Some(poll) = o.mPoll.as_mut() {
            poll.start(&PlatClock);
        }
    });
}
pub(crate) fn mf_poll(rec: &FormCallHead) -> i64 {
    with_objects(form(rec) as usize, |o| o.mPoll.as_mut().map_or(0, |poll| i64::from(poll.poll(&TIME, &PlatClock))))
        .unwrap_or_default()
}
pub(crate) fn mfb_poll_delete(form: usize) {
    drop(with_objects(form, |o| o.mPoll.take()));
}
pub(crate) fn mf_pause_text(rec: &FormCallHead, value: i64) {
    main_form_ffi::member_of(form(rec), crate::screens::main_form::EE_SCREENS_MF_DO_PAUSE_TEXT, value);
}
pub(crate) fn mf_chat_top(rec: &FormCallHead, value: i64) {
    main_form_ffi::member_of(form(rec), crate::screens::main_form::EE_SCREENS_MF_DO_CHAT_TOP, value);
}
pub(crate) fn mf_hide_messages(rec: &FormCallHead) {
    main_form_ffi::member_of(form(rec), crate::screens::main_form::EE_SCREENS_MF_DO_HIDE_MESSAGES, 0);
}
pub(crate) fn mf_update_cursor(_rec: &FormCallHead) {
    crate::screens::cursor_ffi::ee_screens_update_cursor_kind()
}
pub(crate) fn mf_create_group(rec: &FormCallHead, index: i64) {
    crate::screens::hud_bodies_ffi::ee_screens_mfb_create_group(form(rec) as usize, index as u32 as u32)
}
/// `mPicked->GetUnitClass()->CanBeAttacked()` (`!mIsFlare`).
pub(crate) fn md_can_be_attacked(rec: &FormCallHead) -> bool {
    !r::uc(class_of(r::unit_handle_opt(rec.o.mPicked))).mIsFlare
}
/// `gUnitSetManager.Contains(mPicked->mComplexUnit->GetUnitClass()->GetUnitType(), mFirst->mStats->mWonderUnitSet)`.
pub(crate) fn md_in_wonder_set(rec: &FormCallHead) -> bool {
    let (picked, first) = (r::unit_handle_opt(rec.o.mPicked), r::unit_handle_opt(rec.o.mFirst));
    let unit_type = r::uc(class_of(complex_of(picked))).mUnitType;
    let set = r::stats(ee_sim::ids::StatsHandle::opt_raw(r::un(first).mStats)).mWonderUnitSet;
    ee_sim::app::unit_sets::ee_unit_sets_contains(set as u32 as usize, unit_type as u32)
}
pub(crate) fn md_send_load_garrison(rec: &FormCallHead) {
    let (picked, first) = (r::unit_handle_opt(rec.o.mPicked), r::unit_handle_opt(rec.o.mFirst));
    send(M::kMessageLoadGarrison, &[id_of(picked), id_of(complex_of(first)), V::integer(0)]);
}
pub(crate) fn md_send_unload(rec: &FormCallHead, x: i64, y: i64) {
    send(M::kMessageUnloadTransport, &[id_of(complex_of(r::unit_handle_opt(rec.o.mFirst))), long(x), long(y)]);
}
pub(crate) fn md_send_heal(rec: &FormCallHead) {
    send(M::kMessageHealUnit, &[id_of(complex_of(r::unit_handle_opt(rec.o.mPicked)))]);
}
pub(crate) fn md_send_convert(rec: &FormCallHead, shielded: bool) {
    let target = id_of(complex_of(r::unit_handle_opt(rec.o.mPicked)));
    send(M::kMessageAttackUnit, &[target, V::integer(shielded as i64), V::integer(1)]);
}
pub(crate) fn md_send_rally(rec: &FormCallHead, x: f32, y: f32, kind: i64, flag: i64) {
    let first = id_of(complex_of(r::unit_handle_opt(rec.o.mFirst)));
    send(M::kMessageSetRallyGoal, &[point(x, y), long(kind), first, V::integer(flag as u8 as i64)]);
}
pub(crate) fn md_in_game_view(_rec: &FormCallHead, x: f32, y: f32) -> bool {
    crate::screens::obj_direct::view_contains(x, y) && !crate::iced_ui::hud_model::unit_info_contains(x, y)
}

// ---- the unit hack's (EEUIFMGUnitHack.cpp)

pub(crate) fn uh_send_place(unit_type: i32, x: f32, y: f32, flag: i32) {
    send(M::kMessageHackANewUnit, &[V::integer(unit_type as i64), point(x, y), V::integer(flag as u8 as i64)]);
}
pub(crate) fn uh_send_load(unit_type: i32) {
    send(M::kMessageLoadUnitData, &[V::integer(unit_type as i64), V::integer(1)]);
}
/// `EEUnitClassCount()`.
pub(crate) fn uh_class_count() -> i32 {
    unit_class_count() as i32
}
/// `gWorld.GetCurrentPlayer()->mPlayerID`.
pub(crate) fn uh_local_player() -> i32 {
    super::hud_views::local_player_id()
}
pub(crate) fn unit_class_count() -> u32 {
    // SAFETY: a read of the class table
    let t = crate::gamecpp::records::world_read();
    ee_sim::world::view::ClassView::count(&t) as u32
}
/// `gUnitClassTable[kind] != NULL`.
pub(crate) fn unit_class_exists(kind: u32) -> bool {
    r::uc_at(kind as usize) != 0
}

// ---- the improvement button's (EEUIBUpgrade.cpp)

/// `unit->mUnitClass->GetUnitType()` (a `long`).
pub(crate) fn up_unit_type(unit: usize) -> i64 {
    r::uc(class_of(unit)).mUnitType as i32 as i64
}
pub(crate) fn up_class_exists(unit_type: i64) -> bool {
    r::uc_at(unit_type as i32 as usize) != 0
}
/// `gUnitClassTable[unit_type]->GetTechnology()`.
pub(crate) fn up_class_technology(unit_type: i64) -> i64 {
    r::uc(r::uc_at(unit_type as i32 as usize)).mTechnology as i64
}

// ---- the status box's (EEUIFMGStatusBox.cpp)

/// `mUnit->GetUnitClass()->mCategory == kUnitCategoryGate`.
pub(crate) fn sb_is_gate(call: &BoxCallHead) -> bool {
    r::uc(class_of(r::unit_handle_opt(call.o.mUnit))).mCategory
        == ee_sim::unit_ids::EEUnitCategory::kUnitCategoryGate as u32
}
pub(crate) fn sb_class_armor(call: &BoxCallHead, index: i64) -> i64 {
    r::uc(class_of(r::unit_handle_opt(call.o.mUnit))).mArmor[index as usize] as i64
}
pub(crate) fn sb_complex_unit_type(call: &BoxCallHead) -> i64 {
    r::uc(class_of(r::unit_handle_opt(call.o.mComplex))).mUnitType as i64
}
// ---- the command buttons' (EEUIFMGStatusButton.cpp)

pub(crate) fn sbt_unit_get_power(unit: usize) -> i64 {
    r::cx(unit).mPower as i64
}
pub(crate) fn sbt_unit_cloaked(unit: usize) -> bool {
    r::cx(unit).mCloaked > 0
}
pub(crate) fn sbt_unit_is_priest(unit: usize) -> bool {
    unit_is(unit, EE_UNITS_UC_IS_PRIEST)
}
pub(crate) fn sbt_first_category(rec: &FormCallHead) -> i64 {
    r::uc(class_of(r::unit_handle_opt(rec.o.mFirst))).mCategory as i64
}
pub(crate) fn sbt_first_type(rec: &FormCallHead) -> i64 {
    r::uc(class_of(r::unit_handle_opt(rec.o.mFirst))).mUnitType as i64
}
pub(crate) fn sbt_send_unload(rec: &FormCallHead) {
    let first = r::unit_handle_opt(rec.o.mFirst);
    let u = r::rts(first);
    send(M::kMessageUnloadTransport, &[id_of(first), V::integer(u.mTileX as i64), V::integer(u.mTileY as i64)]);
}
pub(crate) fn send_research(unit: u32, technology: i32, shift: bool) {
    let values = [V::integer(unit as i64), V::integer(technology as i64), V::integer(shift as i64)];
    send(M::kMessageResearchTechnology, &values);
}
pub(crate) fn send_remove_research(unit: u32, technology: i32, shift: bool) {
    let values = [V::integer(unit as i64), V::integer(technology as i64), V::integer(0), V::integer(shift as i64)];
    send(M::kMessageRemoveTechnology, &values);
}
/// `gUnitClassTable[index]`.
pub(crate) fn sbt_class(index: i64) -> usize {
    r::uc_at(index as usize)
}
/// `class->IsLandBuilding()` (the class kinds' dispatch).
pub(crate) fn sbt_class_is_land_building(class: usize) -> bool {
    crate::gamecpp::gameops_direct::uc_is_land_building(class, &[], &[]) != 0
}
/// `class->GetPopulationCost()` (`mWeight`).
pub(crate) fn sbt_class_population(class: usize) -> i64 {
    r::uc(class).mWeight as i64
}
/// `gUnitSetManager.GetSet(0x2f)->Contains(unit)` (false without the set).
pub(crate) fn sbt_in_fanatic_set(unit: i64) -> bool {
    ee_sim::app::unit_sets::ee_unit_sets_contains(0x2f, unit as u32 as u32)
}
pub(crate) fn sbt_main_group_l1c(value: i64) {
    update_group(main_game_form(), |group| group.mL1C = value as i32)
}
pub(crate) fn sbt_main_group_reset() {
    update_group(main_game_form(), |group| group.mReset = true)
}

// ---- the main panel group's (EEUIFMGMainGroup.cpp)

pub(crate) fn mg_unit_in_fanatic_set(unit: usize) -> bool {
    ee_sim::app::unit_sets::ee_unit_sets_contains(0x2f, r::uc(class_of(unit)).mUnitType as u32)
}
pub(crate) fn mg_player_human(player: usize) -> bool {
    r::player_is_human(player)
}

// ---- the icon bar's (EEUICUnitIconBar.cpp)

pub(crate) fn ib_class_transport(unit: usize) -> bool {
    unit_is(unit, EE_UNITS_UC_IS_TRANSPORT)
}
pub(crate) fn ib_class_air_base(unit: usize) -> bool {
    unit_is(unit, EE_UNITS_UC_IS_AIR_BASE)
}
pub(crate) fn ib_class_paratrooper_bomber(unit: usize) -> bool {
    r::uc(class_of(unit)).mIsParatrooperBomber
}
pub(crate) fn ib_class_family(unit: usize) -> i64 {
    r::uc(class_of(unit)).mFamily as i64
}

// ---- the mini map's and the events' sends

pub(crate) fn mm_send_flare(x: i64, y: i64) {
    send(M::kMessageSendFlare, &[long(x), long(y)]);
}
/// `EENewMRecord(kMessageEndCinematic, {gWorld.mSavedGameSpeed})`.
pub(crate) fn ev_end_cinematic() {
    send(M::kMessageEndCinematic, &[V::float(r::g_fields().mSavedGameSpeed)]);
}
pub(crate) fn send_saved_group_select(group: u32, center_camera: bool) {
    send(M::kMessageSavedGroupSelect, &[V::integer(group as i64), V::integer(center_camera as i64)]);
}
pub(crate) fn send_saved_group_add_selection(group: u32) {
    send(M::kMessageSavedGroupAddSelection, &[V::integer(group as i64)]);
}
pub(crate) fn send_saved_group_create(group: u32) {
    send(M::kMessageSavedGroupCreate, &[V::integer(group as i64)]);
}
pub(crate) fn send_saved_group_clear(group: u32) {
    send(M::kMessageSavedGroupClear, &[V::integer(group as i64)]);
}
/// `((EEUIFMainGame*)main)->Rust(which, a)`.
pub(crate) fn uim_main_rust(main: usize, which: u32, a: i64) {
    main_form_ffi::member_of(main as *mut c_void, which, a);
}

// ---- the actions the HUD makes (`new EEAScroll`, ...: each an `EEARust` of its kind and nothing more)

use crate::gamecpp::game_actions_cpp_host::GameAction;
use crate::screens::game_actions::{
    EeScreensGaFields as GaF, EE_SCREENS_GA_BUILD, EE_SCREENS_GA_CALAMITY, EE_SCREENS_GA_LASSO,
    EE_SCREENS_GA_MOUSE_CLICK, EE_SCREENS_GA_SCROLL,
};

pub(crate) fn mf_scroll_new(rec: &FormCallHead) {
    let action = GameAction::new(EE_SCREENS_GA_SCROLL);
    drop(with_objects(form(rec) as usize, |o| core::mem::replace(&mut o.mScroll, action)));
}
pub(crate) fn mf_mouse_click_new(rec: &FormCallHead) {
    let action = GameAction::new(EE_SCREENS_GA_MOUSE_CLICK);
    drop(with_objects(form(rec) as usize, |o| core::mem::replace(&mut o.mMouseClick, action)));
}
pub(crate) fn mf_lasso_new(rec: &FormCallHead) {
    let action = GameAction::new(EE_SCREENS_GA_LASSO);
    drop(with_objects(form(rec) as usize, |o| core::mem::replace(&mut o.mLasso, action)));
}
pub(crate) fn mf_build_new(rec: &FormCallHead) {
    let action = GameAction::new(EE_SCREENS_GA_BUILD);
    drop(with_objects(form(rec) as usize, |o| core::mem::replace(&mut o.mBuild, action)));
}
pub(crate) fn mf_calamity_new(rec: &FormCallHead) {
    let action = GameAction::new(EE_SCREENS_GA_CALAMITY);
    drop(with_objects(form(rec) as usize, |o| core::mem::replace(&mut o.mCalamity, action)));
}
/// `mBuild->mTechnology = value`.
pub(crate) fn mf_set_build_tech(rec: &FormCallHead, value: i64) {
    with_objects(form(rec) as usize, |o| {
        if o.mBuild.handle() != 0 {
            o.mBuild.fields().mTechnology = value as i32;
        }
    });
}
/// `mCalamity->SetCalamity(calamity, the call's class)`.
pub(crate) fn mf_calamity_set(rec: &FormCallHead, calamity: i32) {
    with_objects(form(rec) as usize, |o| {
        if o.mCalamity.handle() == 0 {
            return;
        }
        let mut a = o.mCalamity.fields();
        a.mTechnology = calamity;
        a.mCalamityClass = core::num::NonZeroUsize::new(rec.o.mCalamity as usize);
    });
}
/// `mCalamity->SetCasterID(mCaster->mUnitID)`.
pub(crate) fn mf_calamity_set_caster(rec: &FormCallHead) {
    let id = r::rts(r::unit_handle_opt(rec.o.mCaster)).mUnitID as i32;
    with_objects(form(rec) as usize, |o| {
        if o.mCalamity.handle() != 0 {
            o.mCalamity.fields().mCasterID = id;
        }
    });
}
/// `(mFirst = the selected group's first unit) != NULL`.
pub(crate) fn mf_first_from_group(rec: &mut FormCallHead) -> bool {
    let first = crate::screens::uit_world::selected_first_unit();
    rec.o.mFirst = r::arena_unit_id(first as u64);
    first != 0
}
pub(crate) fn mf_caster_first(rec: &mut FormCallHead) {
    let first = crate::screens::uit_world::selected_first_unit();
    rec.o.mCaster = r::arena_unit_id(first as u64)
}
/// `gCommunications->GetIsGamePaused()`.
pub(crate) fn mf_comms_paused() -> bool {
    es_direct::server_paused(crate::gamecpp::globals::get!(gCommunications) as usize)
}
/// `(long)the local player's total population`.
pub(crate) fn mf_population() -> i64 {
    econ(es_direct::current_player(), ee_sim::units::player_econ::EE_UNITS_ECON_TOTAL_POPULATION, 0, 0) as i32 as i64
}
/// `ee_units_player_econ(EEPlayerRefs(player), kind, NULL, a, b, 0, 0, 0, 0.0f, NULL)`.
fn econ(player: usize, kind: u32, a: i64, b: i64) -> i64 {
    let refs = ee_sim::units::player::ee_units_player_refs(player as *const c_void);
    ee_sim::units::player_econ::game::ee_units_player_econ(
        &refs,
        kind,
        core::ptr::null_mut(),
        a,
        b,
        0,
        0,
        0,
        0.0,
        core::ptr::null_mut(),
    )
}
/// `mComplex->GetPlayer()`'s count of queued improvements.
pub(crate) fn sb_count_queued(call: &BoxCallHead, improvement: i64, kind: i64) -> i64 {
    let player = r::unit_player(r::unit_handle_opt(call.o.mComplex));
    let a = improvement as u32 as i32 as i64;
    econ(player, ee_sim::units::player_econ::EE_UNITS_ECON_COUNT_QUEUED, a, kind as i32 as i64) as i32 as i64
}

// ---- the button objects (`EEButtonObject`: a view of gamecpp db_media.rs `EeGameButton`)

/// `EEButtonObject::Get(index)` (NULL past the table).
fn button_at(index: u32) -> usize {
    ee_data::db_tables::buttons().at(index as usize) as usize
}
use super::uit_direct::button_fields;
pub(crate) fn mg_button_object(index: u32) -> usize {
    button_at(index as u32)
}
pub(crate) fn mg_object_has_hot_key(index: u32) -> bool {
    mg_object_hot_key(index) != 0
}
pub(crate) fn mg_object_hot_key(index: u32) -> usize {
    button_fields(button_at(index)).map_or(0, |button| super::hotkeyobj::database_key(button.mHotKeyIndex).0)
}
pub(crate) fn command_icon(target: super::status_button::CommandTarget) -> Option<i32> {
    use super::status_button::CommandTarget;
    let object = match target {
        CommandTarget::Button(index) => button_at(index),
        CommandTarget::Research(research) => {
            let node = tt::get(current_tree(), research.technology)?;
            tt::button(node) as usize
        }
    };
    button_fields(object).map(|button| button.mID)
}

// ---- the events, the players, the mini map's flare, the texts

pub(crate) fn end_cinematic_event_new() -> usize {
    crate::screens::cpp_direct::screen_event_new(crate::screens::cpp_events::EE_SCREENS_EV_END_CINEMATIC)
}
/// `ee_units_player_rest(gWorld.mPlayers[player], EE_UNITS_PLAYER_REST_REGISTER, 0, herds, 0)`.
fn player_register(player: u32, herds: i64) {
    use ee_sim::units::player_rest as pr;
    let p = r::g_player(player as usize) as *mut c_void;
    // SAFETY: the world's live player
    pr::game::ee_units_player_rest(p, pr::EE_UNITS_PLAYER_REST_REGISTER, 0, herds, 0);
}
/// `ee_units_player_areas(EEPlayerRefs(gWorld.mPlayers[player]), what, NULL)`.
fn player_areas(player: u32, what: u32) {
    let refs = ee_sim::units::player::ee_units_player_refs(r::g_player(player as usize) as *const c_void);
    ee_sim::units::player_areas::ee_units_player_areas(&refs, what, core::ptr::null_mut());
}
pub(crate) fn player_register_herds(player: u32) {
    player_register(player, 1)
}
pub(crate) fn player_assign_herds(player: u32) {
    player_areas(player, 5)
}
pub(crate) fn player_register_towns(player: u32) {
    player_register(player, 0)
}
pub(crate) fn player_assign_towns(player: u32) {
    player_areas(player, 4)
}
pub(crate) fn player_refresh_resource_centres(player: u32) {
    if let Some(cp) = super::hud_views::computer_player(player) {
        ee_sim::cp::player_game::ee_cp_pl_refresh_resource_centers(cp);
    }
}
/// `gResource->GetString(id, text)`: the text left alone without the string.
fn load_string(id: i64, text: &mut CppWide) {
    if let Some(s) = crate::screens::hud_direct::resource_string(id) {
        text.assign_bytes(s);
    }
}
pub(crate) fn sbt_text_string(rec: &mut FormCallHead, id: i64) {
    rec.text.with_wide(|text| load_string(id as u32 as i64, text))
}
/// `gResource->GetString(mUnit->GetUnitClass()->mNameStringID, mText)`.
pub(crate) fn sb_text_class_name(call: &mut BoxCallHead) {
    let id = r::uc(class_of(r::unit_handle_opt(call.o.mUnit))).mNameStringID as i64;
    if let Some(s) = crate::screens::hud_direct::resource_string(id) {
        call.text.assign_bytes(s);
    }
}
/// `unit->GetUnitID()`.
pub(crate) fn sh_unit_id(unit: usize) -> u32 {
    r::rts(unit).mUnitID as u32
}

// ---- the unit hack (`EEUIFMGUnitHack`: the form's [`UnitHack`], Rust-made since UI round 14)

use crate::screens::game_cpp::Ffi;
use crate::screens::unit_hack::UnitHack;
use crate::screens::unit_hack_calls::{FormHost, UnitHackState, UnitLists};

pub(crate) fn mf_new_unit_hack(rec: &FormCallHead) {
    let mut lists = UnitLists::default();
    let units = UnitHack::new(&mut FormHost { c: &mut Ffi, lists: &mut lists });
    with_objects(form(rec) as usize, |o| o.mUnitHack = Some(Box::new(UnitHackState { units, lists })));
}

pub(crate) fn mfb_unit_hack_delete(form: usize) {
    drop(with_objects(form, |o| o.mUnitHack.take()));
}

/// A reentrant call finds no active tool, as with the original form host.
fn with_hack(form: *mut c_void, f: impl FnOnce(&UnitHack, &mut FormHost<'_, Ffi>)) {
    if let Some(mut state) = with_objects(form as usize, |o| o.mUnitHack.take()).flatten() {
        f(&state.units, &mut FormHost { c: &mut Ffi, lists: &mut state.lists });
        with_objects(form as usize, |o| {
            o.mUnitHack.get_or_insert(state);
        });
    }
}
pub(crate) fn hack_update(rec: &FormCallHead, x: f32, y: f32) {
    with_hack(form(rec), |hack, host| hack.update(host, [x, y]))
}
/// (`EEUIFMGUnitHack::Fn157269`: an empty body)
pub(crate) fn hack_point(_rec: &FormCallHead, _x: f32, _y: f32) {}
pub(crate) fn hack_place(rec: &FormCallHead, x: f32, y: f32) {
    with_hack(form(rec), |hack, host| hack.place_unit(host, [x, y]))
}
pub(crate) fn mf_fill_hack(rec: &FormCallHead) {
    with_hack(form(rec), |hack, host| hack.fill_combo_box(host))
}
pub(crate) fn ev_load_unit(form: usize) {
    with_hack(form as *mut c_void, |hack, host| hack.load_unit_data(host))
}

// ---- the session's and the local player's

/// `static_cast<EEServer*>(gCommunications)->mNumLoadResponses = 0`.
pub(crate) fn server_clear_load_responses() {
    let comms = crate::gamecpp::globals::get!(gCommunications) as usize;
    crate::gamecpp::session_objs::with_server_tail(comms, |t| t.mNumLoadResponses = 0);
}
/// `static_cast<EEClient*>(gCommunications)->mServerLostAfterLoading`.
pub(crate) fn ug_server_lost_after_loading() -> bool {
    let comms = crate::gamecpp::globals::get!(gCommunications) as usize;
    crate::gamecpp::session_objs::with_client_tail(comms, |t| t.mServerLostAfterLoading)
}
/// `gWorld.GetCurrentPlayer()->mGroups[group]`.
pub(crate) fn player_group(group: u32) -> usize {
    super::hud_views::hot_key_group(group)
}

// ---- the placements' world calls (placement_ffi.rs; were EEUIBuildGate.cpp's and EEUIBuildWall.cpp's shims)

/// `gUIManager->GetMainGameForm()->mIsCursorLocked = false`.
pub(crate) fn pl_unlock_cursor() {
    super::main_form_fields::with_fields(main_game_form() as usize, |form| form.mIsCursorLocked = false);
}
/// `gUIManager->GetMainGameForm()->SetUIState(0)`.
pub(crate) fn pl_main_cancel() {
    main_form_ffi::set_ui_state_of(main_game_form(), 0)
}
/// `ee_units_ucb_gate(what, NULL, NULL, gWorld.GetPlayer(player), wall_type, 0, 0.0f)`.
fn gate_walls(what: i32, player: i32, wall_type: i32) {
    let p = r::g_player(player as usize) as u64;
    ee_sim::units::ucb_gate::game::ee_units_ucb_gate(what, (0, 0), (p, wall_type as i64, 0), 0.0, None);
}
pub(crate) fn pl_gate_highlight(player: i32, wall_type: i32) {
    gate_walls(ee_sim::units::ucb_gate::EE_UNITS_UCB_DO_HIGHLIGHT_GATE_WALLS, player, wall_type)
}
pub(crate) fn pl_gate_unhighlight(player: i32, wall_type: i32) {
    gate_walls(ee_sim::units::ucb_gate::EE_UNITS_UCB_DO_CLEAR_GATE_HIGHLIGHTS, player, wall_type)
}

// ---- the UI object's members (`EEUserInterface`'s: each a Rust export; the `ui` argument is `gUserInterface`)

use crate::screens::ui_calls_ffi as uic;

pub(crate) fn uim_pause(_ui: usize) {
    uic::ee_screens_ui_pause_graphics()
}
pub(crate) fn uim_resume(_ui: usize) {
    crate::screens::ui_objects_ffi::ee_screens_ui_resume_graphics()
}
pub(crate) fn ui_resume_graphics(_ui: usize) {
    crate::screens::ui_objects_ffi::ee_screens_ui_resume_graphics()
}
pub(crate) fn ug_update_interface(_ui: usize) {
    uic::ee_screens_ui_update_interface()
}
pub(crate) fn uim_change_rasterizer(_ui: usize, a: i64, b: i64) {
    uic::ee_screens_ui_change_rasterizer(a as i32, b as i32)
}
/// `gUserInterface->Post(message, p1, p2)`.
fn ui_post(message: u32, p1: usize, p2: usize) -> i32 {
    crate::screens::ui_objects::ui_post(message, p1 as *mut c_void, p2 as *mut c_void)
}
/// `gUserInterface->OpenForm(form)`.
pub(crate) fn ev_open_form(form: usize) -> i32 {
    ui_post(0x40d, form, 0)
}
/// `gUserInterface->PostSelectEditorTab(tab, page)`.
pub(crate) fn sh_post_select_tab(tab: u8, page: i32) {
    ui_post(0x421, tab as usize, page as isize as usize);
}
/// `ResizeGameScreen(gGameWindowWidth, gGameWindowHeight, a, b)`.
fn resize_game(a: bool, b: bool) {
    let s = r::settings();
    uic::ee_screens_ui_resize_game_screen(s.mGameWindowWidth as u32, s.mGameWindowHeight as u32, a, b)
}
pub(crate) fn uim_resize_game(_ui: usize) {
    resize_game(true, true)
}
pub(crate) fn ug_resize_game(_ui: usize, a: bool, b: bool) {
    resize_game(a, b)
}
pub(crate) fn uim_resize_menu(_ui: usize) {
    es_direct::rc_resize_menu()
}
/// `ResizeGameScreen(ee_gamecpp_menu_width(gGameWindowWidth, gGameWindowHeight), EEMenuHeight(), a, b)`.
pub(crate) fn ug_resize_menu(_ui: usize, a: bool, b: bool) {
    let s = r::settings();
    let width = crate::gamecpp::posix_main::ee_gamecpp_menu_width(s.mGameWindowWidth, s.mGameWindowHeight);
    uic::ee_screens_ui_resize_game_screen(width as u32, menu_height(), a, b)
}
/// `(uint32_t)EEMenuHeight()`.
pub(crate) fn menu_height() -> u32 {
    crate::gamecpp::posix_main::menu_height() as u32
}
pub(crate) fn uim_delete_error_data(data: usize) {
    if let Some(ui) = super::ui_objects::ui() {
        drop(ui.take_answer(data));
    }
}

// ---- the main game form's members on a call record of the form alone (`EEUIFMGFormCall(form)`)

/// Each HUD action owns its temporary text and starts with no picked object.
pub(crate) fn with_form_call<R>(form: *mut c_void, f: impl FnOnce(&mut FormCallHead) -> R) -> R {
    with_form_args(form, |_| {}, f)
}

pub(crate) fn with_form_args<R>(
    form: *mut c_void,
    init: impl FnOnce(&mut super::hud_direct::EeScreensFormCallObjects),
    f: impl FnOnce(&mut FormCallHead) -> R,
) -> R {
    let mut o = super::hud_direct::EeScreensFormCallObjects { mForm: form, ..Default::default() };
    init(&mut o);
    f(&mut FormCallHead { o, text: Default::default() })
}

pub(crate) fn md_set_entity_group(rec: &FormCallHead, group: i64) {
    let group = group as i32 as i64;
    with_form_call(form(rec), |call| main_form_ffi::ee_screens_main_form_entity_group(call, group))
}

// ---- HUD improvement costs and eligibility

/// `ee_units_player_econ(EEPlayerRefs(unit->mPlayer), kind, NULL, unit type, attribute, 0, 0, 0, 0.0f, text)`.
fn up_econ(attribute: i64, unit: i64, kind: u32, text: *mut c_void) -> i64 {
    let unit_type = r::uc(class_of(unit as usize)).mUnitType as i32 as i64;
    let refs = ee_sim::units::player::ee_units_player_refs(core::ptr::with_exposed_provenance::<c_void>(
        r::unit_player(unit as usize),
    ));
    let none = core::ptr::null_mut();
    ee_sim::units::player_econ::game::ee_units_player_econ(&refs, kind, none, unit_type, attribute, 0, 0, 0, 0.0, text)
}

pub(crate) fn can_buy_improvement(unit: i64, attribute: i64, reason: &mut ee_base::ustring::EeUWideStringObj) -> i64 {
    let kind = ee_sim::units::player_econ::EE_UNITS_ECON_CAN_BUY;
    (up_econ(attribute, unit, kind, core::ptr::from_mut(reason).cast()) != 0) as i64
}

pub(crate) fn improvement_maxed(unit: i64, attribute: i64) -> i64 {
    let kind = ee_sim::units::player_econ::EE_UNITS_ECON_IS_IMPROVEMENT_MAXED;
    (up_econ(attribute, unit, kind, core::ptr::null_mut()) != 0) as i64
}
pub(crate) fn improvement_level(unit: i64, attribute: i64) -> i64 {
    let kind = ee_sim::units::player_econ::EE_UNITS_ECON_IMPROVEMENT_LEVEL;
    up_econ(attribute, unit, kind, core::ptr::null_mut()) as i32 as i64
}

// ---- the command buttons' production and calamity reads

/// `ee_units_player_can_produce(gWorld.GetCurrentPlayer(), technology, class, count, true, 3, reason)`.
fn can_produce(technology: i32, class: i32, count: i32, reason: Option<&mut CppWide>) -> bool {
    let player = es_direct::current_player() as *mut c_void;
    let reason = reason.map_or(core::ptr::null_mut(), |text| core::ptr::from_mut(text).cast());
    ee_sim::units::player_kind::ee_units_player_can_produce(player, technology, class, count, true, 3, reason)
}
pub(crate) fn can_produce_research(
    rec: &mut FormCallHead,
    research: super::status_button::Research,
    count: i64,
) -> bool {
    rec.text.with_wide(|text| can_produce(research.technology, research.unit_type as i32, count as i32, Some(text)))
}
pub(crate) fn can_produce_quiet(r: super::status_button::Research) -> bool {
    can_produce(r.technology, r.unit_type as i32, 1, None)
}
pub(crate) fn mf_can_produce(rec: &mut FormCallHead, technology: i64) -> i64 {
    let unit = r::unit_handle_opt(rec.o.mUnit);
    let class = r::uc(class_of(complex_of(unit))).mUnitType as i32;
    rec.text.with_wide(|text| can_produce(technology as i32, class, 1, Some(text))) as i64
}
/// `calamity->GetCost()` (an `EECalamityClass*`).
pub(crate) fn sbt_calamity_cost(calamity: usize) -> i64 {
    crate::gamecpp::calamity_objects::calamity_class_fields(calamity as u64).map_or(0, |class| class.mCost as i64)
}
pub(crate) fn mf_calamity_target_kind(rec: &FormCallHead) -> i64 {
    let calamity = rec.o.mCalamity;
    crate::gamecpp::calamity_objects::calamity_class_fields(calamity as u64)
        .map_or(0, |class| ee_sim::tech::calamity_class::target_kind(class.mClassEnum as i32) as i32 as i64)
}
pub(crate) fn sbt_trade_price(resource: i64, buy: bool) -> i64 {
    ee_sim::netmsg::bodies::player_trade_price(es_direct::current_player(), resource as i32, buy)
}

// ---- the tech tree's (ee_game tech_tree objects.rs: a tree's and a node's members as the C++ inline ones made them)

use crate::tech_tree::objects as tt;
use ee_sim::tech::nodes::EeTechNodeOp;

/// `gWorld.GetCurrentPlayer()->GetTechTree()`.
fn current_tree() -> usize {
    tt::player_tree(es_direct::current_player())
}
pub(crate) fn mg_node_available(node: usize) -> bool {
    tt::is_available(tt::live(node))
}
pub(crate) fn research_node(technology: i32) -> usize {
    tt::handle_of(tt::get(current_tree(), technology))
}
pub(crate) fn mf_node_load(rec: &mut FormCallHead, technology: i64) {
    let node = tt::get(current_tree(), technology as i32);
    rec.o.mNode = node
}
/// `node->Contains(unit)`.
pub(crate) fn sbt_node_contains(node: usize, unit: i64) -> bool {
    let contains = ee_sim::tech::tree_objects::with_node_data(tt::live(node), |d| d.contains_class(unit as i32));
    contains.expect("a loaded tech node's data")
}
/// The current tree's node of a technology (the buttons and the shell ask for the tree's own).
fn tree_node(tree: usize, technology: i64) -> ee_sim::ids::TechNodeId {
    tt::get(tree, technology as i32).expect("the tree's tech node")
}
/// `mBuildGate.mWallType = the node's first unit class`.
pub(crate) fn mf_gate_wall_type_from_node(rec: &FormCallHead) {
    let node = rec.o.mNode.expect("the form's tech node");
    let wall_type = tt::unit_class(node, 0);
    if let Some(gate) = super::main_form_fields::gate(form(rec) as usize) {
        gate.set(|g| g.wall_type = wall_type);
    }
}
pub(crate) fn sh_tree_depends(tree: usize, technology: i64, on: i64) -> i64 {
    let node = tree_node(tree, technology);
    (tt::walk(node, EeTechNodeOp::DependsOn, on as i32, false, 0) != 0) as i64
}
pub(crate) fn sh_tree_set_obsoleted(tree: usize, technology: i64, obsoleted: bool) {
    tt::walk(tree_node(tree, technology), EeTechNodeOp::SetEditorObsoleted, obsoleted as i32, true, 0);
}
/// `tree->Get(technology)->mEpoch <= tree->mCurrentEpoch`.
pub(crate) fn sh_tree_epoch_reached(tree: usize, technology: i64) -> bool {
    tt::nf(tree_node(tree, technology)).mEpoch as i64 <= tt::current_epoch(tree)
}
pub(crate) fn sh_tree_obsoleted(tree: usize, technology: i64) -> i64 {
    tt::nf(tree_node(tree, technology)).mScenEditorObsoleted as i64
}
/// The portrait's name being built (`EEScratch<UWideString>(kScratchPTName)`).
fn pt_name() -> CppWide {
    CppWide { rec: crate::screens::str_direct::scratch(crate::screens::scratch::WideSlot::kScratchPTName) }
}
pub(crate) fn pt_name_node(node: usize) {
    load_string(tt::nd(tt::live(node)).mNameID as i64, &mut pt_name())
}
pub(crate) fn pt_name_unit_class(node: usize) {
    let class = r::uc_at(tt::nd(tt::live(node)).mUnitClass as usize);
    load_string(r::uc(class).mNameStringID as i64, &mut pt_name())
}
pub(crate) fn mf_text_epoch_title(rec: &mut FormCallHead) {
    let id = ee_sim::tech::tech_ids::ee_tech_epoch_title_id(tt::current_epoch(current_tree()) as i32);
    rec.text.with_wide(|text| load_string(id as i32 as i64, text))
}
pub(crate) fn hud_node_cost(rec: &mut FormCallHead, r: super::status_button::Research) {
    let node = tt::live(research_node(r.technology));
    rec.text.with_wide(|text| {
        crate::tech_tree::host::ee_gamecpp_tech_cost_string(
            node,
            r.unit_type as i32,
            1.0,
            core::ptr::from_mut(text).cast(),
        )
    })
}
pub(crate) fn improvement_cost(node: usize, unit: usize, factor: f32, out: &mut CppWide) {
    let class = r::uc(class_of(unit)).mUnitType as i32;
    crate::tech_tree::host::ee_gamecpp_tech_cost_string(tt::live(node), class, factor, core::ptr::from_mut(out).cast())
}

// ---- the media and the sounds (`EEMedia::Get`, `EESoundObject::Get`: the db tables' rows)

fn row(table: &ee_data::db_tables::EeDbPtrTable, index: u32) -> *mut c_void {
    table.at(index as usize)
}
pub(crate) fn mf_media_get(rec: &mut FormCallHead, media: i64) {
    let media = row(ee_data::db_tables::media(), media as i32 as u32);
    rec.o.mMedia = media
}
/// `mOldMedia = EEMedia::Get(mForm->mMediaID)`.
pub(crate) fn mf_media_old_load(rec: &mut FormCallHead) {
    use super::main_form::{EE_SCREENS_MF_FIELD_MEDIA_ID, EE_SCREENS_MF_OP_FIELD};
    let id = main_form_ffi::op(rec, EE_SCREENS_MF_OP_FIELD, EE_SCREENS_MF_FIELD_MEDIA_ID, 0, &mut Default::default());
    let media = row(ee_data::db_tables::media(), id as u32);
    rec.o.mOldMedia = media
}
pub(crate) fn mf_media_load(rec: &FormCallHead) {
    let media = rec.o.mMedia;
    if ee_data::db_tables::media().contains(media as u64) {
        crate::preload_media::media_load(media as usize, true);
    }
}
pub(crate) fn mf_old_media_unload(rec: &FormCallHead) {
    let media = rec.o.mOldMedia;
    if ee_data::db_tables::media().contains(media as u64) {
        crate::preload_media::media_load(media as usize, false);
    }
}
pub(crate) fn sound_unload_media(sound: usize) {
    crate::preload_media::sound_unload_media(sound);
}

// ---- the session (`gCommunications`' members: each a call on its Rust object)

use ee_net::net::ffi_comms::EeNetCommsField;

fn comms() -> crate::gamecpp::net::Net {
    crate::gamecpp::net::net(crate::gamecpp::globals::get!(gCommunications) as *const c_void)
}
/// `server->UnpauseGame()`.
pub(crate) fn server_unpause(server: usize) {
    ee_net::net::ffi_server::ee_net_sv_pause_game(crate::gamecpp::net::net(server as *const c_void).server, false)
}
pub(crate) fn server_set_humans(humans: u32) {
    comms().set(EeNetCommsField::NumHumanPlayers, humans as u8 as u32)
}
pub(crate) fn server_set_multiplayer(multiplayer: bool) {
    comms().set(EeNetCommsField::IsMultiplayerSession, multiplayer as u32)
}
pub(crate) fn client_disconnect() {
    ee_net::net::ffi_client::ee_net_cl_disconnect(comms().client);
}
pub(crate) fn client_start_threads() {
    ee_net::net::ffi_client::ee_net_cl_start_threads(comms().client)
}
/// `gCommunications->ProcessLocalUserInput(message, kSlotNone)`.
pub(crate) fn ib_send(message: usize) {
    es_direct::send_local(message);
}

// ---- the main panel group's and the portrait's unit reads

use ee_sim::tech_consts::EECivPowerID;

pub(crate) fn mg_player_fanaticism(player: usize) -> bool {
    crate::screens::civ_manager_ffi::ee_screens_civm_has_power(player, EECivPowerID::kCivPowerFanaticism as i32)
}
pub(crate) fn mg_player_jit(player: usize) -> bool {
    let power = EECivPowerID::kCivPowerJustInTimeManufacturing as i32;
    crate::screens::civ_manager_ffi::ee_screens_civm_has_power(player, power)
}
/// `unit->GetComplexUnit()->mCitizenBuildQueue.len()`.
pub(crate) fn mg_queue_size(unit: usize) -> i64 {
    r::cx(complex_of(unit)).mCitizenBuildQueue.len() as i64
}
/// `unit->GetComplexUnit()->GetCitizenBuildTarget(index)->GetClass()->GetTechnology()`.
pub(crate) fn mg_queue_key(unit: usize, index: u32) -> i64 {
    let target = r::unit_handle_opt(r::cx(complex_of(unit)).mCitizenBuildQueue[index as usize]);
    r::uc(class_of(target)).mTechnology as i64
}
fn cloak(what: i32, unit: usize) {
    // cbindgen:ignore
    use ee_sim::units::uu_cloak::game::ee_units_ck_body;
    // SAFETY: the live unit
    ee_units_ck_body(what, unit as u64, 0, 0, 0);
}
pub(crate) fn mg_remove_cloak(unit: usize) {
    cloak(ee_sim::units::uu_cloak::EE_UNITS_CK_DO_REMOVE_CLOAK_EFFECT, unit)
}
pub(crate) fn mg_add_cloak(unit: usize) {
    cloak(ee_sim::units::uu_cloak::EE_UNITS_CK_DO_ADD_CLOAK_EFFECT, unit)
}
pub(crate) fn pt_researched(unit: usize) -> i64 {
    super::hud_views::portrait_queue(unit).0.unwrap_or(0x10) as i32 as i64
}
pub(crate) fn pt_progress(unit: usize) -> f32 {
    super::hud_views::portrait_queue(unit).1
}

pub(crate) fn portrait_upgrade(unit: usize, node: usize) -> usize {
    let class = tt::nd(tt::live(node)).mUnitClass as u32;
    r::player_upgrade(r::unit_player(unit), class)
}

// ---- the map's tiles

/// `gWorld.mMap->GetTile(x, y) != NULL` (the unsigned compare: none off the map).
fn tile_exists(x: i32, y: i32) -> bool {
    // SAFETY: a read of the world's map
    let t = crate::gamecpp::records::world_read();
    ee_sim::world::view::WorldView::global(&t).and_then(|w| w.map()).and_then(|m| m.tile(x as i64, y as i64)).is_some()
}
/// `(long)f` as the x86 conversion makes it (the indefinite integer past a `long`).
fn long_of(f: f32) -> i32 {
    if (-2147483648.0..2147483648.0).contains(&f) {
        f as i32
    } else {
        i32::MIN
    }
}
pub(crate) fn uh_tile(x: f32, y: f32) -> bool {
    tile_exists(long_of(x), long_of(y))
}
pub(crate) fn mm_tile_exists(x: i64, y: i64) -> bool {
    tile_exists(x as i32, y as i32)
}

// ---- the actions' members (`EEARust`'s: each a Rust export on the action's record)

use crate::screens::game_actions_ffi as gaf;
use ee_base::math::types::{Ge2DPoint, GeRectangle};

pub(crate) fn pl_main_build_gate(x: f32, y: f32, direction: i32) {
    dispatch_action(main_game_form(), |o| &mut o.mBuild, |a| gaf::ee_screens_ga_build_gate(a, x, y, direction));
}
pub(crate) fn pl_main_build_wall(start_x: f32, start_y: f32, end_x: f32, end_y: f32) {
    dispatch_action(
        main_game_form(),
        |o| &mut o.mBuild,
        |a| gaf::ee_screens_ga_build_wall(a, start_x, start_y, end_x, end_y),
    );
}
pub(crate) fn build_at(rec: &FormCallHead, x: f32, y: f32) {
    dispatch_action(form(rec), |o| &mut o.mBuild, |a| gaf::ee_screens_ga_build(a, x, y));
}
pub(crate) fn md_calamity_check(rec: &FormCallHead, x: f32, y: f32) -> i64 {
    dispatch_action(form(rec), |o| &mut o.mCalamity, |a| gaf::ee_screens_ga_check(a, x, y)).unwrap_or_default() as i64
}
/// `mCalamity->Cast(mForm->GetMouseLocation())`.
pub(crate) fn mf_calamity_cast(rec: &FormCallHead) {
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form(rec));
    dispatch_action(form(rec), |o| &mut o.mCalamity, |a| gaf::ee_screens_ga_cast(a, x, y));
}
/// `mScroll->Update(gMouse->mPosition)`.
pub(crate) fn mf_scroll(rec: &FormCallHead) {
    let p = ee_render::gfx::input_views::mouse_position().unwrap_or_default();
    dispatch_action(form(rec), |o| &mut o.mScroll, |a| gaf::ee_screens_ga_scroll_update(a, p.x, p.y));
}
/// Each trigger selection transfers a separate action to the queue. Reentrant
/// gestures cannot overwrite the coordinates of a previously posted action.
pub(super) fn trigger_selection(gesture: super::editor_object::selection::Gesture) {
    use super::editor_object::selection::{Button, Gesture};
    use super::game_actions::{EE_SCREENS_GA_TRIGGER_CLICK, EE_SCREENS_GA_TRIGGER_LASSO};
    match gesture {
        Gesture::Click(Button::Left, _) => {
            select_at_mouse(&mut GameAction::new(EE_SCREENS_GA_TRIGGER_CLICK).fields(), 1)
        }
        Gesture::Box(Button::Left, rect) => {
            select_in_rect(&mut GameAction::new(EE_SCREENS_GA_TRIGGER_LASSO).fields(), rect, 1)
        }
        Gesture::Box(Button::Right, rect) => {
            deselect_in_rect(&mut GameAction::new(EE_SCREENS_GA_TRIGGER_LASSO).fields(), rect)
        }
        _ => {}
    }
}
pub(super) fn trigger_remove(x: f32, y: f32) {
    click_execute(&mut GameAction::new(super::game_actions::EE_SCREENS_GA_TRIGGER_CLICK).fields(), x, y)
}
pub(super) fn trigger_add_visible_type(unit: usize) {
    super::ui15a_direct::select_visible_type(
        &mut GameAction::new(super::game_actions::EE_SCREENS_GA_TRIGGER_LASSO).fields(),
        unit,
        1,
    )
}
fn click_execute(click: &mut GaF, x: f32, y: f32) {
    gaf::ee_screens_ga_click_execute(click, x, y, true, 1, false, 0.0, false)
}
pub(crate) fn cancel_command() {
    let mut drag = crate::iced_ui::hud_model::command_drag();
    if drag.active {
        drag.cancel();
        crate::iced_ui::hud_model::publish_drag(drag);
    }
}

/// A missed pick still sends the no-target action. A drag retains the original world
/// height for the arrow and rechecks the target beneath the press on release.
pub(crate) fn update_command(form: *mut c_void, begin: bool) {
    use crate::iced_ui::{hud::CTL_COMMAND_UNITS, hud_model};
    use crate::screens::{command_units::gesture::Gesture, cu_direct as cu, hud_views, input_direct, obj_direct};
    let at = crate::gamecpp::msg_direct::mouse_position();
    let mut drag = hud_model::command_drag();
    let execute = |point, angle, dragged| {
        dispatch_action(
            form,
            |o| &mut o.mMouseClick,
            |a| cu::execute_fields(a, point, ee_base::input::ffi::keyboard_modifiers(), angle, dragged),
        );
    };
    if begin {
        let Some(point) = cu::point_at(at) else {
            execute(None, None, false);
            return;
        };
        if drag.slot.is_none() {
            drag = Gesture::new(CTL_COMMAND_UNITS, obj_direct::view_rect());
        }
        drag.begin(at, point, hud_views::selection_takes_facing());
    } else if input_direct::mouse_right_just_unpressed() {
        let point = cu::point_at(drag.down).map(|p| Ge2DPoint { x: p.x, y: p.y });
        let dragged = drag.facing.is_some();
        let angle = drag.facing.or_else(|| {
            drag.can_face.then(|| {
                cu::cu_bounds_reset();
                cu::cu_group_bounds();
                cu::cu_bounds_center();
                drag.group_facing(Ge2DPoint { x: cu::cu_center_x(), y: cu::cu_center_y() })
            })
        });
        drag.cancel();
        hud_model::publish_drag(drag);
        execute(point, angle, dragged);
        return;
    } else if !input_direct::mouse_right_down() {
        drag.cancel();
    } else if drag.can_face {
        let target = cu::ground(at, drag.point.z);
        drag.update(at, target, obj_direct::window_size(false) as f32);
    }
    hud_model::publish_drag(drag);
}

fn release_bounds() {
    use crate::screens::{obj_direct, tk_direct};
    tk_direct::mouse_set_bounds(0.0, 0.0, obj_direct::window_size(false) as f32, obj_direct::window_size(true) as f32);
}

pub(crate) fn cancel_selection() {
    if crate::iced_ui::hud_model::with_selection(|s| s.cancel()) {
        release_bounds();
    }
}

/// Advance the captured map gesture before routing any input to the HUD panels.
/// Run the simulation actions only after releasing the HUD lock.
pub(crate) fn update_selection(form: *mut c_void, begin: bool) {
    use crate::screens::{
        editor_object::selection::{Button, Gesture, Pointer},
        input_direct, obj_direct, tk_direct,
    };
    let at = crate::gamecpp::msg_direct::mouse_position();
    let view = obj_direct::view_rect();
    let input = Pointer {
        view,
        press: begin.then_some(Button::Left),
        released: [input_direct::mouse_left_just_unpressed(), false],
        held: [input_direct::mouse_left_down(), false],
        double: begin && input_direct::mouse_left_just_double_pressed(),
    };
    let Some(gesture) = crate::iced_ui::hud_model::with_selection(|s| s.update(at, input)) else {
        return;
    };
    let mode = ee_base::input::ffi::keyboard_modifiers() as u32;
    match gesture {
        Gesture::Begin => {
            tk_direct::mouse_set_bounds(view.left, view.top, view.right, view.bottom);
            return;
        }
        Gesture::SameType => {
            let unit = tk_direct::su_pick();
            if unit != 0 {
                if crate::screens::hud_views::own_live(unit) {
                    dispatch_action(
                        form,
                        |o| &mut o.mLasso,
                        |a| super::ui15a_direct::select_visible_type(a, unit, mode as i64),
                    );
                }
                obj_direct::su_unit_release(unit);
            }
        }
        Gesture::Box(_, rect) => {
            dispatch_action(form, |o| &mut o.mLasso, |a| select_in_rect(a, rect, mode as i32));
        }
        Gesture::Click(_, _) => {
            dispatch_action(form, |o| &mut o.mMouseClick, |a| select_at_mouse(a, mode));
        }
        Gesture::Cancel => {}
    }
    release_bounds();
}

pub(crate) fn select_world(action: &mut GaF, rect: Option<GeRectangle>, mode: u32) {
    if let Some(rect) = rect {
        select_in_rect(action, rect, mode as i32)
    } else {
        select_at_mouse(action, mode)
    }
}
fn select_at_mouse(click: &mut GaF, mode: u32) {
    gaf::ee_screens_ga_select_at_mouse(click, mode)
}
fn deselect_in_rect(lasso: &mut GaF, rect: GeRectangle) {
    gaf::ee_screens_ga_select_in_rectangle(lasso, &rect)
}
fn select_in_rect(lasso: &mut GaF, rect: GeRectangle, mode: i32) {
    gaf::ee_screens_ga_select_units(lasso, &rect, mode, 0xffff_ffff, 0)
}
// ---- the gate's ghost, the goal queues, the target's tile

/// `ee_units_ghost_create_gate(0.0f, gate.mUnitClass, gWorld.GetPlayer(gate.mPlayer))`.
fn gate_ghost(gate: &crate::screens::mouse_modes::EeScreensBuildGateFields) {
    // cbindgen:ignore
    use ee_sim::units::ghost_make::game::ee_units_ghost_create_gate;
    // SAFETY: the placement's live class; the world's live player
    ee_units_ghost_create_gate(0.0, gate.unit_class as *mut c_void, r::g_player(gate.player as usize) as *mut c_void)
}
pub(crate) fn mf_gate_create_ghost(rec: &FormCallHead) {
    gate_ghost(&rec.o.mGate.as_ref().expect("active gate placement").snapshot())
}
pub(crate) fn mf_form_gate_create_ghost(rec: &FormCallHead) {
    if let Some(gate) = super::main_form_fields::gate(form(rec) as usize).map(|p| p.snapshot()) {
        gate_ghost(&gate);
    }
}
pub(crate) fn mg_time_left(unit: usize, queue: i64) -> i64 {
    let now = ee_sim::units::goals::game_time_now();
    ee_sim::units::goals::with_queue(complex_of(unit) as u64, queue as usize, |q| q.time_left(now)).unwrap_or(0) as i64
}
pub(crate) fn ib_goals_empty(unit: usize) -> bool {
    ee_sim::units::goals::with_queue(unit as u64, 1, |q| q.is_empty()).unwrap_or(true)
}
pub(crate) fn ib_goal_front_none(unit: usize) -> bool {
    ee_sim::units::goals::with_queue(unit as u64, 1, |q| q.goal(0).unwrap_or(0) == 0).unwrap_or(true)
}
/// `mTarget->mTile->GetHeight()`.
pub(crate) fn cur_t_tile_height(ctx: &CursorRead) -> f32 {
    // SAFETY: a read of the live target's tile
    let t = crate::gamecpp::records::world_read();
    crate::gamecpp::records::arena_unit_view(&t, ctx.target as u64)
        .and_then(|u| u.tile())
        .map_or(0.0, |tile| tile.height())
}

/// `gCommunications != NULL ? gCommunications->GetNumHumanPlayers() : 0`.
pub(crate) fn ui_humans() -> i64 {
    if crate::gamecpp::globals::have!(gCommunications) {
        comms().get(EeNetCommsField::NumHumanPlayers) as u8 as i64
    } else {
        0
    }
}

/// Keep the stroke's payload alongside the initial action reference.
pub(crate) struct PaintActionOwner {
    pub(crate) owner: GameAction,
    pub(crate) paint: super::editor_actions::PaintRef,
}
pub(crate) fn editor_paint(kind: super::editor_actions::SePaintKind) -> PaintActionOwner {
    let paint = super::editor_actions::PaintRef::new(kind);
    let owner = GameAction::new_with(crate::screens::game_actions::EE_SCREENS_GA_EDITOR_PAINT, |owner| {
        owner.mPaint = Some(paint.clone())
    });
    PaintActionOwner { owner, paint }
}
