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

use ee_base::time::EeTimePoll;
use ee_sim::message_ids::EEMessageID as M;
use ee_sim::units::group_obj::EeUnitsGroup;
use ee_sim::units::uc_is::{
    ee_units_uc_is, EE_UNITS_UC_IS_AIR_BASE, EE_UNITS_UC_IS_CRUSADER, EE_UNITS_UC_IS_PRIEST, EE_UNITS_UC_IS_TRANSPORT,
};

use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
use crate::gamecpp::records as r;
use crate::screens::es_direct;
use crate::screens::hud_direct::{BoxCallHead, EeScreensCursorRead, FormCallHead};
use crate::screens::main_form_ffi;
use crate::screens::main_form_fields::{
    EeScreensMainFormObjects as MfO, EeScreensStatusBoxFields, EeScreensStatusButtonFields as SbbF,
};
use crate::screens::main_group::{EE_SCREENS_MGR_DO_OPEN, EE_SCREENS_MGR_DO_REFRESH, EE_SCREENS_MGR_DO_WANTS_REFRESH};
use crate::screens::main_group_ffi::ee_screens_main_group_member;
use crate::screens::uit_direct::{rec, with_rec, Rec};

// ---- the objects the shims' arguments name

/// The main game form's call record (`EEUIFMGFormCall`).
fn fc<'a>(rec: usize) -> &'a mut FormCallHead {
    // SAFETY: the host's live call record
    unsafe { &mut *(rec as *mut FormCallHead) }
}
/// The call's form (`R(inRec)->mForm`, the `EEUIFMainGame*`).
fn form(rec: usize) -> *mut c_void {
    fc(rec).o.mForm
}
/// The form's objects record (`EeScreensMainFormObjects`).
fn objects<'a>(form: *mut c_void) -> &'a mut MfO {
    // SAFETY: a live main game form's record at its registered offset
    unsafe { &mut *rec::<MfO>(form as usize, Rec::MainFormObjects) }
}
/// `gUIManager->GetMainGameForm()`.
fn main_game_form() -> *mut c_void {
    r::ui_manager().mMainGameForm
}
/// The cursor's read state (`EeScreensCursorRead`).
fn cur<'a>(ctx: usize) -> &'a EeScreensCursorRead {
    // SAFETY: the host's live read state
    unsafe { &*(ctx as *const EeScreensCursorRead) }
}
/// The status box's call record (`EEUIFMGStatusBoxCall`).
fn bc<'a>(call: usize) -> &'a mut BoxCallHead {
    // SAFETY: the host's live call record
    unsafe { &mut *(call as *mut BoxCallHead) }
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
fn id_of(unit: usize) -> V {
    V::integer(r::rts(unit).mUnitID as i64)
}
/// The cursor's selected unit `i` (`ee_units_group_unit(mGroup, i)`, an `EEComplexUnit*`).
fn selected(ctx: usize, i: u32) -> usize {
    let group = rec::<EeUnitsGroup>(cur(ctx).group as usize, Rec::SelectedGroup);
    // SAFETY: the local player's live selected group
    ee_sim::units::group_host::ee_units_group_unit(group, i as i32) as usize
}
/// `ee_units_uc_is(EEUnitClass::H(unit->GetUnitClass()), which)`.
fn unit_is(unit: usize, which: i32) -> bool {
    ee_units_uc_is(class_of(unit) as u64, which)
}
/// A `(long)` message value of a 64-bit argument.
fn long(v: i64) -> V {
    V::integer(v as i32 as i64)
}
/// A `GE2DPoint` message value.
fn point(x: f32, y: f32) -> V {
    V { floats: [x, y, 0.0], is_float: true, ..V::integer(0) }
}
/// `gCommunications->ProcessLocalUserInput(EENewMRecord(kind, {values}), kSlotNone)`.
fn send(kind: M, values: &[V]) {
    es_direct::send_local(new_record(kind as u8, values) as *mut c_void);
}

// ---- the cursor's reads (EEUIFMainGame.cpp's; cursor_calls.rs)

/// `mTarget->mComplexUnit->IsProtected()`.
pub(crate) fn cur_t_protected(ctx: usize) -> bool {
    let c = r::cx(complex_of(cur(ctx).target as usize));
    c.mIsDisabled && (c.mDisabledReason == 0x1a || c.mDisabledReason == 0x1c)
}
pub(crate) fn cur_t_has_complex(ctx: usize) -> bool {
    complex_of(cur(ctx).target as usize) != 0
}
/// `mTarget->mStats->GetScale()`.
pub(crate) fn cur_t_scale(ctx: usize) -> f32 {
    r::stats(ee_sim::ids::StatsHandle::opt_raw(r::un(cur(ctx).target as usize).mStats)).mScale
}
pub(crate) fn cur_t_tile_x(ctx: usize) -> i32 {
    r::rts(cur(ctx).target as usize).mTileX as i32
}
pub(crate) fn cur_t_tile_y(ctx: usize) -> i32 {
    r::rts(cur(ctx).target as usize).mTileY as i32
}
pub(crate) fn cur_sel_air_base(ctx: usize, index: u32) -> bool {
    unit_is(selected(ctx, index), EE_UNITS_UC_IS_AIR_BASE)
}
pub(crate) fn cur_sel_crusader(ctx: usize, index: u32) -> bool {
    unit_is(selected(ctx, index), EE_UNITS_UC_IS_CRUSADER)
}
pub(crate) fn cur_sel_priest(ctx: usize, index: u32) -> bool {
    unit_is(selected(ctx, index), EE_UNITS_UC_IS_PRIEST)
}

// ---- the main game form's calls (main_form_calls.rs)

/// `mForm->SetUIState(state)`.
pub(crate) fn mf_set_ui_state(rec: usize, state: i32) {
    main_form_ffi::set_ui_state_of(form(rec), state as i32 as i64)
}
/// `gWorld.GetCurrentPlayer() == mPicked->mPlayer`.
pub(crate) fn picked_owned_by_current(rec: usize) -> bool {
    es_direct::current_player() == r::unit_player(fc(rec).o.mPicked as usize)
}
/// `mFirst->GetUnitClass()->mMinRange`.
pub(crate) fn first_min_range(rec: usize) -> f32 {
    r::uc(class_of(fc(rec).o.mFirst as usize)).mMinRange
}
pub(crate) fn mf_group_reset(rec: usize) {
    group_fields(objects(form(rec)).mMainGroup.cast()).mReset = true
}
pub(crate) fn mf_group_refresh(rec: usize) {
    ee_screens_main_group_member(
        objects(form(rec)).mMainGroup.cast(),
        EE_SCREENS_MGR_DO_REFRESH,
        core::ptr::null_mut(),
        0,
    );
}
pub(crate) fn mf_group_wants_refresh(rec: usize) -> bool {
    let group = objects(form(rec)).mMainGroup.cast();
    ee_screens_main_group_member(group, EE_SCREENS_MGR_DO_WANTS_REFRESH, core::ptr::null_mut(), 0) != 0
}
pub(crate) fn mf_main_group_open(rec: usize) {
    ee_screens_main_group_member(
        objects(form(rec)).mMainGroup.cast(),
        EE_SCREENS_MGR_DO_OPEN,
        core::ptr::null_mut(),
        0,
    );
}
pub(crate) fn mf_main_group_clear_l20(rec: usize) {
    group_fields(objects(form(rec)).mMainGroup.cast()).mL20 = 0
}
/// The main group's record (the `EEUIFMGMainGroup`'s base).
fn group_fields<'a>(group: *mut c_void) -> &'a mut crate::screens::main_form_fields::EeScreensMainGroupFields {
    // SAFETY: the form's live main group, made before any of these calls
    unsafe { &mut *crate::screens::main_form_fields::group_record(group).expect("the main group's record") }
}
/// `mPoll = new TMPoll(milliseconds, 0, false)` (a `TMPoll` is its record: Rust's own).
pub(crate) fn mf_poll_new(rec: usize, milliseconds: u32) {
    let poll = Box::into_raw(Box::new(EeTimePoll::default()));
    // SAFETY: the new poll
    unsafe { ee_base::time::ee_time_poll_init(poll, milliseconds, 0, false) };
    objects(form(rec)).mPoll = poll.cast();
}
pub(crate) fn mf_poll_start(rec: usize) {
    // SAFETY: the form's poll
    unsafe { ee_base::time::ee_time_poll_start(objects(form(rec)).mPoll.cast()) }
}
/// `(int64_t)mPoll->Poll()`.
pub(crate) fn mf_poll(rec: usize) -> i64 {
    // SAFETY: the form's poll
    unsafe { ee_base::time::ee_time_poll_poll(objects(form(rec)).mPoll.cast()) as u32 as i64 }
}
/// `delete mPoll`.
pub(crate) fn mfb_poll_delete(form: usize) {
    let poll = objects(form as *mut c_void).mPoll as *mut EeTimePoll;
    if !poll.is_null() {
        // SAFETY: the poll mf_poll_new made, deleted once (the form's destructor)
        drop(unsafe { Box::from_raw(poll) });
    }
}
pub(crate) fn mf_pause_text(rec: usize, value: i64) {
    main_form_ffi::member_of(form(rec), crate::screens::main_form::EE_SCREENS_MF_DO_PAUSE_TEXT, value);
}
pub(crate) fn mf_chat_top(rec: usize, value: i64) {
    main_form_ffi::member_of(form(rec), crate::screens::main_form::EE_SCREENS_MF_DO_CHAT_TOP, value);
}
pub(crate) fn mf_hide_messages(rec: usize) {
    main_form_ffi::member_of(form(rec), crate::screens::main_form::EE_SCREENS_MF_DO_HIDE_MESSAGES, 0);
}
pub(crate) fn mf_update_cursor(rec: usize) {
    // SAFETY: the call's live form
    unsafe { crate::screens::cursor_ffi::ee_screens_update_cursor_kind(form(rec)) }
}
pub(crate) fn mf_create_group(rec: usize, index: i64) {
    crate::screens::hud_bodies_ffi::ee_screens_mfb_create_group(form(rec) as usize, index as u32 as u32)
}
/// `mPicked->GetUnitClass()->CanBeAttacked()` (`!mIsFlare`).
pub(crate) fn md_can_be_attacked(rec: usize) -> bool {
    !r::uc(class_of(fc(rec).o.mPicked as usize)).mIsFlare
}
/// `gUnitSetManager.Contains(mPicked->mComplexUnit->GetUnitClass()->GetUnitType(), mFirst->mStats->mWonderUnitSet)`.
pub(crate) fn md_in_wonder_set(rec: usize) -> bool {
    let o = &fc(rec).o;
    let unit_type = r::uc(class_of(complex_of(o.mPicked as usize))).mUnitType;
    let set = r::stats(ee_sim::ids::StatsHandle::opt_raw(r::un(o.mFirst as usize).mStats)).mWonderUnitSet;
    ee_sim::app::unit_sets::ee_unit_sets_contains(set as u32 as usize, unit_type as u32)
}
pub(crate) fn md_send_load_garrison(rec: usize) {
    let o = &fc(rec).o;
    send(M::kMessageLoadGarrison, &[id_of(o.mPicked as usize), id_of(complex_of(o.mFirst as usize)), V::integer(0)]);
}
pub(crate) fn md_send_unload(rec: usize, x: i64, y: i64) {
    send(M::kMessageUnloadTransport, &[id_of(complex_of(fc(rec).o.mFirst as usize)), long(x), long(y)]);
}
pub(crate) fn md_send_heal(rec: usize) {
    send(M::kMessageHealUnit, &[id_of(complex_of(fc(rec).o.mPicked as usize))]);
}
pub(crate) fn md_send_convert(rec: usize, shielded: bool) {
    let target = id_of(complex_of(fc(rec).o.mPicked as usize));
    send(M::kMessageAttackUnit, &[target, V::integer(shielded as i64), V::integer(1)]);
}
pub(crate) fn md_send_rally(rec: usize, x: f32, y: f32, kind: i64, flag: i64) {
    let first = id_of(complex_of(fc(rec).o.mFirst as usize));
    send(M::kMessageSetRallyGoal, &[point(x, y), long(kind), first, V::integer(flag as u8 as i64)]);
}
pub(crate) fn md_in_game_view(rec: usize, x: f32, y: f32) -> bool {
    crate::screens::hud_bodies_ffi::ee_screens_mfb_in_game_view(form(rec) as usize, x, y)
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
    // SAFETY: the world's live current player
    unsafe { (*ee_sim::world::player_fields::rts_of(es_direct::current_player() as u64)).mPlayerID as i32 }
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
pub(crate) fn sb_is_gate(call: usize) -> bool {
    r::uc(class_of(bc(call).o.mUnit as usize)).mCategory == ee_sim::unit_ids::EEUnitCategory::kUnitCategoryGate as u32
}
pub(crate) fn sb_class_armor(call: usize, index: i64) -> i64 {
    r::uc(class_of(bc(call).o.mUnit as usize)).mArmor[index as usize] as i64
}
pub(crate) fn sb_complex_unit_type(call: usize) -> i64 {
    r::uc(class_of(bc(call).o.mComplex as usize)).mUnitType as i64
}
/// The box's portrait (`mBox->mC8C`, an `EEUICPortrait*`).
fn box_portrait(call: usize) -> *mut c_void {
    // SAFETY: the call's live box (its record)
    unsafe { (*(bc(call).o.mBox as *const EeScreensStatusBoxFields)).mC8C }
}
pub(crate) fn sb_portrait_set_unit(call: usize) {
    crate::screens::portrait_ffi::ee_screens_portrait_set_unit(box_portrait(call), bc(call).o.mUnit)
}
pub(crate) fn sb_portrait_clear(call: usize) {
    crate::screens::portrait_ffi::ee_screens_portrait_set_unit(box_portrait(call), core::ptr::null_mut())
}
pub(crate) fn sb_portrait_update(call: usize) {
    crate::screens::portrait_ffi::ee_screens_portrait_update(box_portrait(call))
}

// ---- the command buttons' (EEUIFMGStatusButton.cpp)

/// The call's button's record (`SBRB(inRec)`: `mButton`, an `EEUIFMGStatusButton*`).
fn call_button<'a>(rec: usize) -> &'a mut SbbF {
    with_rec!(fc(rec).o.mButton as usize, StatusButton, SbbF, |r| r)
}
pub(crate) fn sbt_unit_get_power(unit: usize) -> i64 {
    r::cx(unit).mPower as i64
}
pub(crate) fn sbt_unit_cloaked(unit: usize) -> bool {
    r::cx(unit).mCloaked > 0
}
pub(crate) fn sbt_unit_is_priest(unit: usize) -> bool {
    unit_is(unit, EE_UNITS_UC_IS_PRIEST)
}
pub(crate) fn sbt_first_category(rec: usize) -> i64 {
    r::uc(class_of(fc(rec).o.mFirst as usize)).mCategory as i64
}
pub(crate) fn sbt_first_type(rec: usize) -> i64 {
    r::uc(class_of(fc(rec).o.mFirst as usize)).mUnitType as i64
}
pub(crate) fn sbt_send_unload(rec: usize) {
    let first = fc(rec).o.mFirst as usize;
    let u = r::rts(first);
    send(M::kMessageUnloadTransport, &[id_of(first), V::integer(u.mTileX as i64), V::integer(u.mTileY as i64)]);
}
pub(crate) fn sbt_send_research(rec: usize, shift: bool) {
    let b = call_button(rec);
    let values = [V::integer(b.mUnitID as i64), V::integer(b.mTechnology as i64), V::integer(shift as i64)];
    send(M::kMessageResearchTechnology, &values);
}
pub(crate) fn sbt_send_remove(rec: usize, shift: bool) {
    let b = call_button(rec);
    let values =
        [V::integer(b.mUnitID as i64), V::integer(b.mTechnology as i64), V::integer(0), V::integer(shift as i64)];
    send(M::kMessageRemoveTechnology, &values);
}
/// `gUnitClassTable[index]`.
pub(crate) fn sbt_class(index: i64) -> usize {
    r::uc_at(index as usize)
}
/// `class->IsLandBuilding()` (the class kinds' dispatch).
pub(crate) fn sbt_class_is_land_building(class: usize) -> bool {
    // cbindgen:ignore
    use ee_sim::units::uck_dispatch::game::ee_units_uck_dispatch;
    let (row, none) = (ee_sim::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING, core::ptr::null_mut());
    // SAFETY: the live class
    unsafe { ee_units_uck_dispatch(row, class as *mut c_void, none, 0, 0, 0, core::ptr::null_mut()) != 0 }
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
    group_fields(objects(main_game_form()).mMainGroup.cast()).mL1C = value as i32
}
pub(crate) fn sbt_main_group_reset() {
    group_fields(objects(main_game_form()).mMainGroup.cast()).mReset = true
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
pub(crate) fn mm_form_ui_state_clear(map: usize) {
    let form = crate::screens::uit_direct::sh_control_form(map);
    main_form_ffi::set_ui_state_of(form as *mut c_void, 0)
}
/// `EENewMRecord(kMessageEndCinematic, {gWorld.mSavedGameSpeed})`.
pub(crate) fn ev_end_cinematic() {
    send(M::kMessageEndCinematic, &[V::float(r::g_fields().mSavedGameSpeed)]);
}
pub(crate) fn send_saved_group_select(group: u32, add: bool) {
    send(M::kMessageSavedGroupSelect, &[V::integer(group as i64), V::integer(add as i64)]);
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

use crate::gamecpp::db_media::EeGameButton;
use crate::screens::game_actions::{
    EeScreensGaFields as GaF, EE_SCREENS_GA_BUILD, EE_SCREENS_GA_CALAMITY, EE_SCREENS_GA_LASSO, EE_SCREENS_GA_MINI_MAP,
    EE_SCREENS_GA_MOUSE_CLICK, EE_SCREENS_GA_SCROLL,
};
use crate::screens::hud_fields::{EeScreensMiniMapFields as MmF, EeScreensStatusButtonObjects as SboF};

fn action_new(kind: u32) -> *mut c_void {
    // SAFETY: allocates Rust-owned `EEARust(kind)`
    crate::gamecpp::game_actions_cpp_host::ga_new(kind)
}
/// The action's record (`EeScreensGaFields`).
fn ga<'a>(action: *mut c_void) -> &'a mut GaF {
    // SAFETY: a live `EEARust`'s record at its registered offset
    unsafe { &mut *rec::<GaF>(action as usize, Rec::Action) }
}
pub(crate) fn mf_scroll_new(rec: usize) {
    objects(form(rec)).mScroll = action_new(EE_SCREENS_GA_SCROLL)
}
pub(crate) fn mf_mouse_click_new(rec: usize) {
    objects(form(rec)).mMouseClick = action_new(EE_SCREENS_GA_MOUSE_CLICK)
}
pub(crate) fn mf_lasso_new(rec: usize) {
    objects(form(rec)).mLasso = action_new(EE_SCREENS_GA_LASSO)
}
pub(crate) fn mf_build_new(rec: usize) {
    objects(form(rec)).mBuild = action_new(EE_SCREENS_GA_BUILD)
}
pub(crate) fn mf_calamity_new(rec: usize) {
    objects(form(rec)).mCalamity = action_new(EE_SCREENS_GA_CALAMITY)
}
pub(crate) fn mm_action_new(map: usize) {
    with_rec!(map, MiniMap, MmF, |r| r.mAction = action_new(EE_SCREENS_GA_MINI_MAP))
}
/// `mBuild->mTechnology = value`.
pub(crate) fn mf_set_build_tech(rec: usize, value: i64) {
    ga(objects(form(rec)).mBuild).mTechnology = value as i32
}
/// `mCalamity->SetCalamity(calamity, the call's class)`.
pub(crate) fn mf_calamity_set(rec: usize, calamity: i32) {
    let a = ga(objects(form(rec)).mCalamity);
    a.mTechnology = calamity;
    a.mCalamityClass = fc(rec).o.mCalamity;
}
/// `mCalamity->SetCasterID(mCaster->mUnitID)`.
pub(crate) fn mf_calamity_set_caster(rec: usize) {
    ga(objects(form(rec)).mCalamity).mCasterID = r::rts(fc(rec).o.mCaster as usize).mUnitID as i32 as i32
}
/// `(mFirst = the selected group's first unit) != NULL`.
pub(crate) fn mf_first_from_group(rec: usize) -> bool {
    let first = crate::screens::uit_world::selected_first_unit();
    fc(rec).o.mFirst = first as *mut c_void;
    first != 0
}
pub(crate) fn mf_caster_first(rec: usize) {
    fc(rec).o.mCaster = crate::screens::uit_world::selected_first_unit() as *mut c_void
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
pub(crate) fn sb_count_queued(call: usize, improvement: i64, kind: i64) -> i64 {
    let player = r::unit_player(bc(call).o.mComplex as usize);
    let a = improvement as u32 as i32 as i64;
    econ(player, ee_sim::units::player_econ::EE_UNITS_ECON_COUNT_QUEUED, a, kind as i32 as i64) as i32 as i64
}

// ---- the button objects (`EEButtonObject`: a view of gamecpp db_media.rs `EeGameButton`)

/// `EEButtonObject::Get(index)` (NULL past the table).
fn button_at(index: u32) -> usize {
    ee_data::db_tables::buttons().at(index as usize) as usize
}
fn button<'a>(b: usize) -> &'a EeGameButton {
    // SAFETY: a live button object
    unsafe { &*(b as *const EeGameButton) }
}
/// `ee_gamecpp_db_hot_key(button->mHotKeyIndex)` (a `UIHotKey*`).
fn hot_key_of(b: usize) -> usize {
    crate::gamecpp::db_media::ee_gamecpp_db_hot_key(button(b).fields.mHotKeyIndex) as usize
}
pub(crate) fn mg_button_object(index: u32) -> usize {
    button_at(index as u32)
}
pub(crate) fn mg_object_has_hot_key(index: u32) -> bool {
    hot_key_of(button_at(index as u32)) != 0
}
pub(crate) fn mg_object_hot_key(index: u32) -> usize {
    hot_key_of(button_at(index as u32))
}
pub(crate) fn sbt_object_hot_key(object: usize) -> usize {
    hot_key_of(object)
}
pub(crate) fn sbt_button_object_of(rec: usize) -> usize {
    button_at(call_button(rec).mButton)
}
pub(crate) fn sbt_set_object(button: usize, index: u32) {
    with_rec!(button, StatusButtonObjects, SboF, |r| r.mButtonObject = button_at(index as u32) as *mut c_void)
}
pub(crate) fn button_cell_u(b: usize) -> f32 {
    button(b).members.mCellU
}
pub(crate) fn button_cell_v(b: usize) -> f32 {
    button(b).members.mCellV
}
pub(crate) fn button_texture(b: usize) -> usize {
    button(b).members.mTexture as usize
}

// ---- the events, the players, the mini map's flare, the texts

pub(crate) fn end_cinematic_event_new() -> usize {
    crate::screens::cpp_direct::screen_event_new(crate::screens::cpp_events::EE_SCREENS_EV_END_CINEMATIC)
}
pub(crate) fn um_new_load_unit() -> usize {
    crate::screens::cpp_direct::screen_event_new(crate::screens::cpp_events::EE_SCREENS_EV_LOAD_UNIT)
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
    // SAFETY: the live player's references
    unsafe { ee_sim::units::player_areas::ee_units_player_areas(&refs, what, core::ptr::null_mut()) };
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
    let p = r::g_player(player as usize) as u64;
    // SAFETY: the world's live player and its computer player
    unsafe {
        let cp = (*ee_sim::units::player_objects::objects_of(p)).mComputerPlayer;
        ee_sim::cp::player_game::ee_cp_pl_refresh_resource_centers(cp.raw() as u64)
    }
}
/// `gMiniMap`'s record.
fn mini_map<'a>() -> &'a crate::rts::minimap::EeRtsMiniMapFields {
    let map = crate::gamecpp::globals::get!(gMiniMap) as *const crate::rts::minimap::EeRtsMiniMapFields;
    // SAFETY: the live mini map (its record is its first base)
    unsafe { &*map }
}
pub(crate) fn mm_flare_on() -> bool {
    mini_map().mB12185
}
pub(crate) fn mm_flare_point_x() -> f32 {
    mini_map().mU1216C.x
}
pub(crate) fn mm_flare_point_y() -> f32 {
    mini_map().mU1216C.y
}
/// `gResource->GetString(id, text)`: the text left alone without the string.
fn load_string(id: i64, text: *mut crate::screens::hud_direct::CppWide) {
    if let Some(s) = crate::screens::hud_direct::resource_string(id) {
        // SAFETY: the call record's live text
        unsafe { crate::screens::hud_direct::wide_assign(text, s) }
    }
}
pub(crate) fn sbt_text_string(rec: usize, id: i64) {
    load_string(id as u32 as i64, &mut fc(rec).text)
}
/// `gResource->GetString(mUnit->GetUnitClass()->mNameStringID, mText)`.
pub(crate) fn sb_text_class_name(call: usize) {
    let id = r::uc(class_of(bc(call).o.mUnit as usize)).mNameStringID as i64;
    load_string(id, &mut bc(call).text)
}
/// `unit->GetUnitID()`.
pub(crate) fn sh_unit_id(unit: usize) -> u32 {
    r::rts(unit).mUnitID as u32
}

// ---- the unit hack (`EEUIFMGUnitHack`: the form's [`UnitHack`], Rust-made since UI round 14)

use crate::screens::game_cpp::Ffi;
use crate::screens::unit_hack::UnitHack;
use crate::screens::unit_hack_calls::FormHost;

/// `mUnitHack = new EEUIFMGUnitHack(form)`.
pub(crate) fn mf_new_unit_hack(rec: usize) {
    let form = form(rec);
    let hack = UnitHack::new(&mut FormHost { c: &mut Ffi, form: form as usize });
    objects(form).mUnitHack = Box::into_raw(Box::new(hack));
}
/// `delete mUnitHack`.
pub(crate) fn mfb_unit_hack_delete(form: usize) {
    let hack = core::mem::replace(&mut objects(form as *mut c_void).mUnitHack, core::ptr::null_mut());
    if !hack.is_null() {
        // SAFETY: the Box mf_new_unit_hack made, taken out of the form once (its destructor)
        drop(unsafe { Box::from_raw(hack) });
    }
}
/// The form's hack with its host, taken out of the form for the call (a call the host's ops re-enter finds none,
/// as the handle table's `with` had it).
fn with_hack(form: *mut c_void, f: impl FnOnce(&UnitHack, &mut FormHost<'_, Ffi>)) {
    let hack = core::mem::replace(&mut objects(form).mUnitHack, core::ptr::null_mut());
    // SAFETY: the Box mf_new_unit_hack made, out of the form while it is borrowed here
    if let Some(h) = unsafe { hack.as_ref() } {
        f(h, &mut FormHost { c: &mut Ffi, form: form as usize });
        objects(form).mUnitHack = hack;
    }
}
pub(crate) fn hack_update(rec: usize, x: f32, y: f32) {
    with_hack(form(rec), |hack, host| hack.update(host, [x, y]))
}
/// (`EEUIFMGUnitHack::Fn157269`: an empty body)
pub(crate) fn hack_point(_rec: usize, _x: f32, _y: f32) {}
pub(crate) fn hack_place(rec: usize, x: f32, y: f32) {
    with_hack(form(rec), |hack, host| hack.place_unit(host, [x, y]))
}
pub(crate) fn mf_fill_hack(rec: usize) {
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
    // SAFETY: the world's live current player
    unsafe {
        (*ee_sim::units::player_objects::objects_of(es_direct::current_player() as u64)).mGroups[group as usize].raw()
    }
}

// ---- the placements' world calls (placement_ffi.rs; were EEUIBuildGate.cpp's and EEUIBuildWall.cpp's shims)

/// `gUIManager->GetMainGameForm()->mIsCursorLocked = false`.
pub(crate) fn pl_unlock_cursor() {
    if let Some(form) = r::main_form() {
        form.mIsCursorLocked = false;
    }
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
pub(crate) fn uim_select_server(_ui: usize) {
    uic::ee_screens_ui_open_select_server()
}
pub(crate) fn uim_motd(_ui: usize, a: usize, b: usize) {
    uic::ee_screens_ui_show_motd(a as *const c_void, b as *const c_void)
}
/// `gUserInterface->Post(message, p1, p2)`.
fn ui_post(message: u32, p1: usize, p2: usize) -> i32 {
    let ui = crate::gamecpp::globals::get!(gUserInterface) as *const _;
    // SAFETY: the live UI object
    unsafe { crate::screens::ui_objects_ffi::ee_screens_ui_post(ui, message, p1 as *mut c_void, p2 as *mut c_void) }
}
/// `gUserInterface->OpenForm(form)`.
pub(crate) fn ev_open_form(form: usize) -> i32 {
    ui_post(0x40d, form, 0)
}
/// `gUserInterface->PostSelectEditorTab(tab, page)`.
pub(crate) fn sh_post_select_tab(tab: u8, page: i32) {
    ui_post(0x421, tab as usize, page as isize as usize);
}
/// `gUserInterface->PostAction(mAction)`.
pub(crate) fn mm_post_action(map: usize) {
    es_direct::post_action(with_rec!(map, MiniMap, MmF, |r| r.mAction) as usize)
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
/// `gUserInterface->PostErrorClosed(dialog, new EEUIFErrorCallbackData{callback, data})` (the data two words, Rust's
/// own: [`uim_delete_error_data`] frees it).
pub(crate) fn dlg_post_closed(dialog: usize, callback: usize, data: usize) {
    ui_post(0x417, dialog, Box::into_raw(Box::new([callback, data])) as usize);
}
/// `delete data` (an `EEUIFErrorCallbackData*`).
pub(crate) fn uim_delete_error_data(data: usize) {
    if data != 0 {
        // SAFETY: the data dlg_post_closed made, deleted once
        drop(unsafe { Box::from_raw(data as *mut [usize; 2]) });
    }
}

// ---- the main game form's members on a call record of the form alone (`EEUIFMGFormCall(form)`)

/// `f` over a new call record of `form` (its three strings empty).
fn with_form_call<R>(form: *mut c_void, f: impl FnOnce(*mut c_void) -> R) -> R {
    use crate::screens::hud_direct::EeScreensFormCallObjects;
    use ee_base::ustring::{ee_uwstring_delete, ee_uwstring_new, EeUWideStringObj};
    let wide = || EeUWideStringObj { rec: ee_uwstring_new() };
    // SAFETY: the objects are pointers and integers (all NULL / 0 but the form)
    let mut o: EeScreensFormCallObjects = unsafe { core::mem::zeroed() };
    o.mForm = form;
    let mut call = FormCallHead { o, text: wide(), name: wide(), chat: wide() };
    let result = f(core::ptr::from_mut(&mut call).cast());
    // SAFETY: the three records made above, not used again
    unsafe {
        ee_uwstring_delete(call.text.rec);
        ee_uwstring_delete(call.name.rec);
        ee_uwstring_delete(call.chat.rec);
    }
    result
}
/// `SBRF(rec)`: the call's button's form.
fn button_form(rec: usize) -> *mut c_void {
    crate::screens::uit_direct::sh_control_form(fc(rec).o.mButton as usize) as *mut c_void
}
fn start_mode(rec: usize, mode: u32, technology: i64) {
    with_form_call(button_form(rec), |call| main_form_ffi::ee_screens_main_form_start(call, mode, technology))
}
pub(crate) fn sbt_start_gate(rec: usize) {
    start_mode(rec, 0, call_button(rec).mTechnology as i64)
}
pub(crate) fn sbt_start_wall(rec: usize) {
    start_mode(rec, 1, call_button(rec).mTechnology as i64)
}
pub(crate) fn sbt_start_calamity(rec: usize) {
    start_mode(rec, 2, call_button(rec).mTechnology as i64)
}
pub(crate) fn sbt_start_flare(rec: usize) {
    start_mode(rec, 3, 0)
}
pub(crate) fn sbt_start_patrol(rec: usize) {
    start_mode(rec, 4, 0)
}
pub(crate) fn sbt_build_unit(rec: usize) {
    let (unit, technology) = (call_button(rec).mUnitID as i64, call_button(rec).mTechnology as i64);
    with_form_call(button_form(rec), |call| main_form_ffi::ee_screens_main_form_build_unit(call, unit, technology))
}
pub(crate) fn md_set_entity_group(rec: usize, group: i64) {
    let group = group as i32 as i64;
    with_form_call(form(rec), |call| main_form_ffi::ee_screens_main_form_entity_group(call, group))
}

// ---- the improvement button's host (EEUIBUpgrade.cpp: the call record's button, the unit `a`)

/// `EEUIBUpgradeCall`: the pointers' record, then the held text and the reason.
#[repr(C)]
struct UpCall {
    o: crate::screens::hud_fields::EeScreensUpgradeCallObjects,
    text: crate::screens::hud_direct::CppWide,
    reason: crate::screens::hud_direct::CppWide,
}
fn upc<'a>(call: usize) -> &'a mut UpCall {
    // SAFETY: the host's live call record
    unsafe { &mut *(call as *mut UpCall) }
}
/// `(long)UPX_BUTTON->mAttribute`.
fn up_attribute(call: usize) -> i64 {
    with_rec!(upc(call).o.mButton as usize, Upgrade, crate::screens::hud_fields::EeScreensUpgradeFields, |r| r
        .mAttribute) as i64
}
/// `ee_units_player_econ(EEPlayerRefs(unit->mPlayer), kind, NULL, unit type, attribute, 0, 0, 0, 0.0f, text)`.
fn up_econ(call: usize, unit: i64, kind: u32, unit_type: i64, text: *mut c_void) -> i64 {
    let refs = ee_sim::units::player::ee_units_player_refs(core::ptr::with_exposed_provenance::<c_void>(
        r::unit_player(unit as usize),
    ));
    let none = core::ptr::null_mut();
    ee_sim::units::player_econ::game::ee_units_player_econ(
        &refs,
        kind,
        none,
        unit_type,
        up_attribute(call),
        0,
        0,
        0,
        0.0,
        text,
    )
}
pub(crate) fn upx_can_buy(call: usize, a: i64, _b: i64) -> i64 {
    let unit_type = r::uc(class_of(a as usize)).mUnitType as i32 as i64;
    (up_econ(call, a, ee_sim::units::player_econ::EE_UNITS_ECON_CAN_BUY, unit_type, upc(call).o.mOut) != 0) as i64
}
pub(crate) fn upx_can_raise(call: usize, a: i64, _b: i64) -> i64 {
    // SAFETY: a read of the unit's stats
    let t = crate::gamecpp::records::world_read();
    // SAFETY: the unit's live stats
    let class =
        unsafe { ee_sim::world::view::StatsView::of(&t, ee_sim::ids::StatsHandle::opt_u64(r::un(a as usize).mStats)) }
            .map_or(0, |s| s.class_handle() as usize);
    ee_sim::units::improve::ee_units_improve_can_upgrade_class(r::uc(class), up_attribute(call) as i32) as i64
}
pub(crate) fn upx_maxed(call: usize, a: i64, _b: i64) -> i64 {
    let unit_type = r::uc(class_of(a as usize)).mUnitType as i32 as i64;
    let kind = ee_sim::units::player_econ::EE_UNITS_ECON_IS_IMPROVEMENT_MAXED;
    (up_econ(call, a, kind, unit_type, core::ptr::null_mut()) != 0) as i64
}
pub(crate) fn upx_level(call: usize, a: i64, _b: i64) -> i64 {
    let unit_type = r::uc(class_of(a as usize)).mUnitType as i32 as i64;
    let kind = ee_sim::units::player_econ::EE_UNITS_ECON_IMPROVEMENT_LEVEL;
    up_econ(call, a, kind, unit_type, core::ptr::null_mut()) as i32 as i64
}
pub(crate) fn upx_text_string(call: usize, a: i64, _b: i64) {
    load_string(a as i32 as i64, &mut upc(call).text)
}

// ---- the command buttons' production and calamity reads

/// `ee_units_player_can_produce(gWorld.GetCurrentPlayer(), technology, class, count, true, 3, reason)`.
fn can_produce(technology: i32, class: i32, count: i32, reason: *mut c_void) -> bool {
    let player = es_direct::current_player() as *mut c_void;
    // SAFETY: the world's live current player; the call's live text (or NULL)
    {
        ee_sim::units::player_kind::ee_units_player_can_produce(player, technology, class, count, true, 3, reason)
    }
}
pub(crate) fn sbt_can_produce(rec: usize, count: i64) -> bool {
    let b = call_button(rec);
    let reason = &mut fc(rec).text as *mut _ as *mut c_void;
    can_produce(b.mTechnology, b.mUnitType as i32, count as i32, reason)
}
pub(crate) fn sbt_can_produce_quiet(rec: usize) -> bool {
    let b = call_button(rec);
    can_produce(b.mTechnology, b.mUnitType as i32, 1, core::ptr::null_mut())
}
pub(crate) fn mf_can_produce(rec: usize, technology: i64) -> i64 {
    let class = r::uc(class_of(complex_of(fc(rec).o.mUnit as usize))).mUnitType as i32;
    let reason = &mut fc(rec).text as *mut _ as *mut c_void;
    can_produce(technology as i32, class, 1, reason) as i64
}
/// `calamity->GetCost()` (an `EECalamityClass*`).
pub(crate) fn sbt_calamity_cost(calamity: usize) -> i64 {
    // SAFETY: the live calamity class
    unsafe { (*r::kl_fields(calamity)).mCost as i64 }
}
pub(crate) fn mf_calamity_target_kind(rec: usize) -> i64 {
    // SAFETY: the call's live calamity class
    let class = unsafe { (*r::kl_fields(fc(rec).o.mCalamity as usize)).mClassEnum as i32 };
    ee_sim::tech::calamity_class::ee_calamity_class_target_kind(class) as i32 as i64
}
/// `ee_netmsg_player_trade_price(gWorld.GetCurrentPlayer(), resource, buy)`.
pub(crate) fn sbt_trade_price(resource: i64, buy: bool) -> i64 {
    let player = es_direct::current_player() as *mut c_void;
    // SAFETY: the world's live current player
    unsafe { ee_sim::netmsg::execute::ffi::ee_netmsg_player_trade_price(player, resource as i32, buy as u8) as i64 }
}

// ---- the tech tree's (ee_game tech_tree objects.rs: a tree's and a node's members as the C++ inline ones made them)

use crate::tech_tree::objects as tt;
use ee_sim::tech::nodes::EeTechNodeOp;

/// `gWorld.GetCurrentPlayer()->GetTechTree()`.
fn current_tree() -> usize {
    tt::player_tree(es_direct::current_player())
}
pub(crate) fn mg_node_available(node: usize) -> bool {
    tt::is_available(node)
}
pub(crate) fn sbt_node(rec: usize) -> usize {
    tt::get(current_tree(), call_button(rec).mTechnology)
}
pub(crate) fn mf_node_load(rec: usize, technology: i64) {
    fc(rec).o.mNode = tt::get(current_tree(), technology as i32) as *mut c_void
}
/// `node->Contains(unit)`.
pub(crate) fn sbt_node_contains(node: usize, unit: i64) -> bool {
    // SAFETY: the live node's data
    unsafe { &*tt::node_data(node) }.contains_class(unit as i32)
}
pub(crate) fn sbt_set_node_object(button: usize, technology: i64) {
    let object = tt::button(tt::get(current_tree(), technology as i32)) as *mut c_void;
    with_rec!(button, StatusButtonObjects, SboF, |r| r.mButtonObject = object)
}
/// `mBuildGate.mWallType = the node's first unit class`.
pub(crate) fn mf_gate_wall_type_from_node(rec: usize) {
    objects(form(rec)).mBuildGate.wall_type = tt::unit_class(fc(rec).o.mNode as usize, 0) as i32
}
pub(crate) fn sh_tree_depends(tree: usize, technology: i64, on: i64) -> i64 {
    let node = tt::get(tree, technology as i32);
    (tt::walk(node, EeTechNodeOp::DependsOn, on as i32 as i32, false, 0) != 0) as i64
}
pub(crate) fn sh_tree_set_obsoleted(tree: usize, technology: i64, obsoleted: bool) {
    tt::walk(tt::get(tree, technology as i32), EeTechNodeOp::SetEditorObsoleted, obsoleted as i32, true, 0);
}
/// `tree->Get(technology)->mEpoch <= tree->mCurrentEpoch`.
pub(crate) fn sh_tree_epoch_reached(tree: usize, technology: i64) -> bool {
    // SAFETY: the tree's live node
    let epoch = unsafe { (*tt::node_fields(tt::get(tree, technology as i32))).mEpoch };
    epoch as i64 <= tt::current_epoch(tree)
}
pub(crate) fn sh_tree_obsoleted(tree: usize, technology: i64) -> i64 {
    // SAFETY: the tree's live node
    unsafe { (*tt::node_fields(tt::get(tree, technology as i32))).mScenEditorObsoleted as i64 }
}
/// The portrait's name being built (`EEScratch<UWideString>(kScratchPTName)`).
fn pt_name() -> *mut crate::screens::hud_direct::CppWide {
    crate::screens::str_direct::scratch_handle(crate::screens::scratch::EeScreensScratch::kScratchPTName)
}
pub(crate) fn pt_name_node(node: usize) {
    // SAFETY: the live node's data
    load_string(unsafe { (*tt::node_data(node)).mNameID } as i64, pt_name())
}
pub(crate) fn pt_name_unit_class(node: usize) {
    // SAFETY: the live node's data
    let class = r::uc_at(unsafe { (*tt::node_data(node)).mUnitClass } as usize);
    load_string(r::uc(class).mNameStringID as i64, pt_name())
}
pub(crate) fn mf_text_epoch_title(rec: usize) {
    let id = ee_sim::tech::tech_ids::ee_tech_epoch_title_id(tt::current_epoch(current_tree()) as i32);
    load_string(id as i32 as i64, &mut fc(rec).text)
}
pub(crate) fn sbt_text_node_cost(rec: usize, node: usize) {
    let out = &mut fc(rec).text as *mut _ as *mut c_void;
    crate::tech_tree::host::ee_gamecpp_tech_cost_string(
        node as *mut c_void,
        call_button(rec).mUnitType as i32,
        1.0,
        out,
    )
}
pub(crate) fn up_text_cost(call: usize, node: usize, unit: usize, factor: f32) {
    let out = &mut upc(call).text as *mut _ as *mut c_void;
    let class = r::uc(class_of(unit)).mUnitType as i32;
    crate::tech_tree::host::ee_gamecpp_tech_cost_string(node as *mut c_void, class, factor, out)
}

// ---- the media and the sounds (`EEMedia::Get`, `EESoundObject::Get`: the db tables' rows)

fn row(table: &ee_data::db_tables::EeDbPtrTable, index: u32) -> *mut c_void {
    table.at(index as usize)
}
pub(crate) fn mf_media_get(rec: usize, media: i64) {
    fc(rec).o.mMedia = row(ee_data::db_tables::media(), media as i32 as u32)
}
/// `mOldMedia = EEMedia::Get(mForm->mMediaID)`.
pub(crate) fn mf_media_old_load(rec: usize) {
    // SAFETY: the call's live form's record
    let id =
        unsafe { (*crate::screens::main_form_fields::record(form(rec)).expect("the main form's record")).mMediaID };
    fc(rec).o.mOldMedia = row(ee_data::db_tables::media(), id as u32)
}
pub(crate) fn mf_media_load(rec: usize) {
    // SAFETY: the call's live media
    unsafe { crate::preload_media::ee_media_load(fc(rec).o.mMedia, true) };
}
pub(crate) fn mf_old_media_unload(rec: usize) {
    // SAFETY: the call's live media
    unsafe { crate::preload_media::ee_media_load(fc(rec).o.mOldMedia, false) };
}
pub(crate) fn sf_sound(id: u32) -> usize {
    row(ee_data::db_tables::sounds(), id as u32) as usize
}
pub(crate) fn sf_sound_load(sound: usize) {
    // SAFETY: a live sound object
    unsafe { crate::preload_media::ee_preload_sound_load_media(sound as *mut c_void) };
}
pub(crate) fn sound_unload_media(sound: usize) {
    // SAFETY: a live sound object
    unsafe { crate::preload_media::ee_preload_sound_unload_media(sound as *mut c_void) };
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
    es_direct::send_local(message as *mut c_void);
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
/// `PT_UNIT(p)`: the portrait's unit (NULL: none or gone).
fn portrait_unit(p: usize) -> usize {
    let id = with_rec!(p, Portrait, crate::screens::hud_fields::EeScreensPortraitFields, |r| r.mUnitID);
    crate::rts::units::ee_rts_unit_resolve(id) as usize
}
pub(crate) fn pt_unit_complex(p: usize) -> usize {
    complex_of(portrait_unit(p))
}
pub(crate) fn pt_researched(unit: usize) -> i64 {
    let unit_type = r::uc(class_of(unit)).mUnitType;
    // SAFETY: the unit's live player and its queued improvements
    let queued = unsafe { &mut (*r::pl_fields(r::unit_player(unit))).mQueued };
    ee_sim::units::player::ee_units_queued_op(queued, 2, unit_type, 0) as i32 as i64
}
pub(crate) fn pt_progress(unit: usize) -> f32 {
    // SAFETY: the unit's live player and its queued improvements
    let queued = unsafe { &(*r::pl_fields(r::unit_player(unit))).mQueued };
    ee_sim::units::player::ee_units_queued_timer(queued, r::uc(class_of(unit)).mUnitType)
}
/// `PT_UNIT(p)->GetPlayer()->mUnitClassUpgrades[node->mData->mUnitClass]`.
pub(crate) fn pt_node_upgrade(p: usize, node: usize) -> usize {
    // SAFETY: the live node's data
    let class = unsafe { (*tt::node_data(node)).mUnitClass } as u32;
    r::player_upgrade(r::unit_player(portrait_unit(p)), class)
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
use crate::screens::hud_fields::EeScreensSelectUnitsObjects as SuO;
use ee_base::math::types::{Ge2DPoint, GeRectangle};

/// The main game form's build action (`gUIManager->GetMainGameForm()->mBuild`).
fn main_build<'a>() -> &'a mut GaF {
    ga(objects(main_game_form()).mBuild)
}
pub(crate) fn pl_main_build_gate(x: f32, y: f32, direction: i32) {
    gaf::ee_screens_ga_build_gate(main_build(), x, y, direction)
}
pub(crate) fn pl_main_build_wall(start_x: f32, start_y: f32, end_x: f32, end_y: f32) {
    gaf::ee_screens_ga_build_wall(main_build(), start_x, start_y, end_x, end_y)
}
pub(crate) fn build_at(rec: usize, x: f32, y: f32) {
    gaf::ee_screens_ga_build(ga(objects(form(rec)).mBuild), x, y)
}
pub(crate) fn md_calamity_check(rec: usize, x: f32, y: f32) -> i64 {
    gaf::ee_screens_ga_check(ga(objects(form(rec)).mCalamity), x, y) as i64
}
/// `mCalamity->Cast(mForm->GetMouseLocation())`.
pub(crate) fn mf_calamity_cast(rec: usize) {
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form(rec) as usize);
    gaf::ee_screens_ga_cast(ga(objects(form(rec)).mCalamity), x, y)
}
/// `mScroll->Update(gMouse->mPosition)`.
pub(crate) fn mf_scroll(rec: usize) {
    let mut p = Ge2DPoint { x: 0.0, y: 0.0 };
    crate::rts::ge_direct::mouse_position(crate::gamecpp::globals::get!(gMouse) as usize, &mut p);
    // SAFETY: the form's live scroll action
    unsafe { gaf::ee_screens_ga_scroll_update(ga(objects(form(rec)).mScroll), p.x, p.y) };
}
/// The selection control's handlers (`mClick`, `mLasso`).
fn su<'a>(ctl: usize) -> &'a SuO {
    with_rec!(ctl, SelectUnits, SuO, |r| r)
}
/// `mClick->Execute(x, y, true, 1, false, 0.0f, false)`.
pub(crate) fn su_click_execute(ctl: usize, x: f32, y: f32) {
    // SAFETY: the control's live click action
    unsafe { gaf::ee_screens_ga_click_execute(ga(su(ctl).mClick), x, y, true, 1, false, 0.0, false) }
}
pub(crate) fn su_click(ctl: usize, mode: u32) {
    gaf::ee_screens_ga_select_at_mouse(ga(su(ctl).mClick), mode)
}
/// `mLasso->SelectInRectangle(GERectangle(left, top, right, bottom), mode)`.
pub(crate) fn su_lasso_in_rect(ctl: usize, left: f32, top: f32, right: f32, bottom: f32, _mode: i64) {
    let rect = GeRectangle { bottom, left, right, top };
    // SAFETY: the control's live lasso action; the rectangle lives for the call
    unsafe { gaf::ee_screens_ga_select_in_rectangle(ga(su(ctl).mLasso), core::ptr::from_ref(&rect).cast()) }
}
/// The lasso's `SelectUnits` of every type in the rectangle.
pub(crate) fn su_lasso_box(ctl: usize, left: f32, top: f32, right: f32, bottom: f32, mode: i64) {
    let rect = GeRectangle { bottom, left, right, top };
    let (rect, mode) = (core::ptr::from_ref(&rect).cast(), mode as i32 as i32);
    // SAFETY: the control's live lasso action; the rectangle lives for the call (`kAnyUnitType`, no patrol group)
    unsafe { gaf::ee_screens_ga_select_units(ga(su(ctl).mLasso), rect, mode, 0xffff_ffff, 0) }
}
/// `ee_screens_ga_paint_set_area(paint, left, top, right, bottom)` (an `EESEAPaint*`: an `EEARust`).
pub(crate) fn sh_paint_area(paint: usize, left: i32, top: i32, right: i32, bottom: i32) -> i64 {
    // SAFETY: the live paint action
    unsafe { gaf::ee_screens_ga_paint_set_area(ga(paint as *mut c_void), left, top, right, bottom) as i64 }
}

// ---- the gate's ghost, the goal queues, the target's tile

/// `ee_units_ghost_create_gate(0.0f, gate.mUnitClass, gWorld.GetPlayer(gate.mPlayer))`.
fn gate_ghost(gate: &crate::screens::mouse_modes::EeScreensBuildGateFields) {
    // cbindgen:ignore
    use ee_sim::units::ghost_make::game::ee_units_ghost_create_gate;
    // SAFETY: the placement's live class; the world's live player
    ee_units_ghost_create_gate(0.0, gate.unit_class, r::g_player(gate.player as usize) as *mut c_void)
}
pub(crate) fn mf_gate_create_ghost(rec: usize) {
    // SAFETY: the call's live gate placement
    gate_ghost(unsafe { &*(fc(rec).o.mGate as *const crate::screens::mouse_modes::EeScreensBuildGateFields) })
}
pub(crate) fn mf_form_gate_create_ghost(rec: usize) {
    gate_ghost(&objects(form(rec)).mBuildGate)
}
/// `unit->mGoalQueues[queue].mGoals` (the complex unit's Rust queue; NULL past the queues).
fn goal_queue(complex: usize, queue: usize) -> *mut ee_sim::units::goals::EeUnitsGoalQueue {
    crate::gamecpp::records::try_with_unit(complex, |u| u.goal_queues().get(queue).copied()).flatten().unwrap_or(0)
        as *mut _
}
pub(crate) fn mg_time_left(unit: usize, queue: i64) -> i64 {
    // SAFETY: the unit's live queue
    unsafe { (*goal_queue(complex_of(unit), queue as usize)).time_left_now() as i64 }
}
pub(crate) fn ib_goals_empty(unit: usize) -> bool {
    // SAFETY: the unit's live queue
    unsafe { (*goal_queue(unit, 1)).is_empty() }
}
pub(crate) fn ib_goal_front_none(unit: usize) -> bool {
    // SAFETY: the unit's live queue
    unsafe { (*goal_queue(unit, 1)).goal(0).unwrap_or(0) == 0 }
}
/// `mTarget->mTile->GetHeight()`.
pub(crate) fn cur_t_tile_height(ctx: usize) -> f32 {
    // SAFETY: a read of the live target's tile
    let t = crate::gamecpp::records::world_read();
    crate::gamecpp::records::arena_unit_view(&t, cur(ctx).target as u64)
        .and_then(|u| u.tile())
        .map_or(0.0, |tile| tile.height())
}

// ---- the improvement button's members on a call record of the button alone (`EEUIBUpgradeCall(button, out)`)

fn with_up_call<R>(button: usize, out: *mut c_void, f: impl FnOnce(*mut c_void) -> R) -> R {
    use ee_base::ustring::{ee_uwstring_delete, ee_uwstring_new, EeUWideStringObj};
    let wide = || EeUWideStringObj { rec: ee_uwstring_new() };
    let o = crate::screens::hud_fields::EeScreensUpgradeCallObjects {
        mButton: button as *mut c_void,
        mOut: out,
        mLocation: core::ptr::null(),
    };
    let mut call = UpCall { o, text: wide(), reason: wide() };
    let result = f(core::ptr::from_mut(&mut call).cast());
    // SAFETY: the two records made above, not used again
    unsafe {
        ee_uwstring_delete(call.text.rec);
        ee_uwstring_delete(call.reason.rec);
    }
    result
}
/// `button->GetDisabled()`.
pub(crate) fn upb_disabled(button: usize) -> bool {
    with_up_call(button, core::ptr::null_mut(), crate::screens::upgrade_ffi::ee_screens_upgrade_disabled)
}
/// `button->GetCanUpgrade(*unit, NULL)`.
pub(crate) fn upb_can_upgrade(button: usize, unit: crate::screens::game_cpp::EeScreensShimPtrOut) -> bool {
    // SAFETY: the call record; the caller's out unit
    with_up_call(button, core::ptr::null_mut(), |call| unsafe {
        crate::screens::upgrade_ffi::ee_screens_upgrade_can_upgrade(call, unit.0 as *mut i64)
    })
}
/// The box's control `ctl` (`SBX(call, ctl)`).
fn box_control(call: usize, ctl: i64) -> usize {
    // SAFETY: the call's live box (its record)
    unsafe { (*(bc(call).o.mBox as *const EeScreensStatusBoxFields)).control(ctl) as usize }
}
/// `button ctl->mCostLabel = label`.
pub(crate) fn sb_upgrade_cost_label(call: usize, ctl: i64, label: i64) {
    let label = box_control(call, label) as *mut c_void;
    with_rec!(box_control(call, ctl), Upgrade, crate::screens::hud_fields::EeScreensUpgradeFields, |r| r.mCostLabel =
        label)
}
/// `button ctl->UpdateCost(mText)`.
pub(crate) fn sb_upgrade_update_cost(call: usize, ctl: i64) {
    let out = &mut bc(call).text as *mut _ as *mut c_void;
    with_up_call(box_control(call, ctl), out, crate::screens::upgrade_ffi::ee_screens_upgrade_update_cost)
}

/// `gCommunications != NULL ? gCommunications->GetNumHumanPlayers() : 0`.
pub(crate) fn ui_humans() -> i64 {
    if crate::gamecpp::globals::have!(gCommunications) {
        comms().get(EeNetCommsField::NumHumanPlayers) as u8 as i64
    } else {
        0
    }
}
