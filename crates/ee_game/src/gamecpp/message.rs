//! The game messages' own bodies that called the game's C++ (was EEMessage.cpp: the record types' Execute bodies
//! the C++ kept, the world's, the units' and the players' actions and the fast selection of the messages' host,
//! the group command's markers, the saved game's request). Most of their C++ calls are Rust since game core round 24
//! (msg_direct.rs, wstr.rs); the rest are cases of Empire Earth.cpp's `EEGameStateOp` ([`super::EeGameCpp`]). The
//! decisions of the other types are ee_sim netmsg's (bodies.rs), which asks the C++ host for these.
//!
//! Single-player games execute these too (the local server hands the records straight to the physics); the network
//! halves (the lobby's, the loading's, the migration's) only a LAN game runs.

#![allow(non_snake_case)]
// the C++'s own casts, kept as written
#![allow(
    clippy::unnecessary_cast,
    clippy::bool_comparison,
    clippy::nonminimal_bool,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::manual_is_multiple_of
)]

use crate::gamecpp::pobj;
use std::ffi::c_void;

use ee_base::math::types::Ge3DPoint;
use ee_sim::netmsg::bodies::*;
use ee_sim::units::player_lists::{player_list, EE_UNITS_LISTS_ALLIES};
use ee_sim::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved, EeUnitsRtsPlayerFields};
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

use super::msg_direct as md;
use super::session_objs::{with_client_tail, with_server_tail};
use super::wstr::{self, WStr};
use super::{cptr, h, hp, pa, ptr, Owned, O, P};
use crate::screens::main_form_fields::EeScreensMainFormObjects as MfObjects;
use ee_net::net::ffi_comms::EeNetCommsField;
use ee_net::net::ffi_server::EeNetSvSet;
use ee_sim::netmsg::session::EE_NETMSG_SESS_DO_SLOT_INFO;
use ee_sim::unit_ids::EEUnitGoalKind as GK;
use ee_sim::units::cu_cargo::{
    EE_UNITS_CU_DO_REMOVE_RESEARCH, EE_UNITS_CU_DO_TOGGLE_JIT, EE_UNITS_CU_DO_UNLOAD_CARGO_NOW,
    EE_UNITS_CU_DO_UPDATE_JIT,
};
use ee_sim::units::cu_small::EE_UNITS_CU_S_DO_CLEAR_ALL_GOAL_QUEUES;
use ee_sim::units::cu_world::{EE_UNITS_CU_DO_GO_FANATIC, EE_UNITS_CU_DO_SET_HOME_BASE};
use ee_sim::units::group_host::{self as gh, ee_units_selection};
use ee_sim::units::group_obj::EeUnitsGroup;
use ee_sim::units::player_body::game::ee_units_player_body;
use ee_sim::units::player_body::{
    EE_UNITS_PLAYER_DO_CLEAR_SAVED_GROUP, EE_UNITS_PLAYER_DO_SET_SELECTED_VIEWED, EE_UNITS_PLAYER_DO_UNSELECT_ALL,
};
use ee_sim::units::player_econ::{
    EE_UNITS_ECON_CAN_BUY, EE_UNITS_ECON_COUNT_QUEUED, EE_UNITS_ECON_QUEUE_IMPROVEMENT, EE_UNITS_ECON_REMOVE_QUEUED,
};
use ee_sim::units::player_rest::game::ee_units_player_rest;
use ee_sim::units::player_rest::EE_UNITS_PLAYER_REST_SET_GAME_RESULT;
use ee_sim::world::view::PlayerView;

// ---- the constants the bodies pass (EEMessage.cpp static_asserts them)
/// `kGraphicEffectCommandConfirmationMove`, `...Attack`, `...GatherOther`, `kGraphicEffectDisbandUnitEmitter`.
const EFFECT_MOVE: i64 = 0xb8;
const EFFECT_ATTACK: i64 = 0xb9;
const EFFECT_TARGET: i64 = 0xba;
const EFFECT_DISBAND: i64 = 0xbc;
/// `kAIKindAircraftCarrier`, `kAIKindSpaceCarrier`, `kUnitTypeAirport`, `kGoalUnloadTransport`,
/// `kUnitCategoryFortress`.
const AI_KIND_AIRCRAFT_CARRIER: u32 = 0xf;
const AI_KIND_SPACE_CARRIER: u32 = 0x27;
const UNIT_TYPE_AIRPORT: u32 = 0x42;
const MSG_GOAL_UNLOAD_TRANSPORT: i64 = 8;
const UNIT_CATEGORY_FORTRESS: u32 = 0x1d;
/// `kActionIdle`.
const MSG_ACTION_IDLE: i64 = 5000;
/// `kSoundButton2`, `kSoundIncomingChatMessage`, `kSoundClockTick`, `kSoundCashRegister`.
const SOUND_BUTTON2: i64 = 0x208;
const SOUND_INCOMING_CHAT: i64 = 0x3ae;
const SOUNDS: [i64; 2] = [0x3a8, 0xe];
/// `kSlotNone`, `kSlotServer`.
const MSG_SLOT_NONE: u8 = 0xff;
const MSG_SLOT_SERVER: u8 = 0xfe;
/// `kEECPChoiceClassic`.
const ENGINE_CLASSIC: u32 = 0;
/// the resource strings (ee/EEStringIDs.h; EEMessage.cpp static_asserts them)
const IDS_LOADING: i64 = 30663;
const IDS_SAVING_GAME_AS: i64 = 30661;
const IDS_PLAYER_HAS_DROPPED_OUT_OF_GAME: i64 = 30612;
const IDS_NEW_HOST_ESTABLISHED: i64 = 30634;
const IDS_HOSTILE: i64 = 29514;
const IDS_FRIENDLY: i64 = 29513;
const IDS_CHANGES_DIPLOMATIC_STANCE_TO: i64 = 31601;
const IDS_YOU_TRIBUTE: i64 = 31602;
const IDS_TRIBUTES_YOU: i64 = 31600;
const IDS_CARBON: i64 = 30121;
const IDS_PLAYER_HAS_RESIGNED_FROM_GAME: i64 = 31808;
const IDS_MSG_GAME: i64 = 31813;
/// `kNames`: the tribute's resource names (food, wood, stone, gold, iron by resource 2..6)
const RESOURCE_NAMES: [i64; 7] = [0, 0, 30116, 30117, 30118, 30119, 30120];

// ---- the unit groups: Rust objects (ee_sim units group_host.rs), called by path as EEGroup's inline members call
// them (ee/EEPlayer.h; `g` an EEGroup*, EESelectedGroup* or EEActiveGroup*, all at the record's address)

fn group(g: P) -> *mut EeUnitsGroup {
    g as *mut EeUnitsGroup
}

/// `GetNumUnits()`.
pub(crate) fn group_len(g: P) -> u32 {
    // SAFETY: a live group of the world
    gh::ee_units_group_len(group(g))
}

/// `GetUnit(i)` (an `EEComplexUnit*`; 0 past the end).
pub(crate) fn group_unit(g: P, i: i32) -> P {
    // SAFETY: as group_len
    gh::ee_units_group_unit(group(g), i) as P
}

/// `Contains(unit)`.
pub(crate) fn group_contains(g: P, unit: P) -> bool {
    // SAFETY: as group_len
    gh::ee_units_group_contains(group(g), unit as *mut c_void)
}

/// The members of a unit or none (`ee_units_group_do`'s `op`: 0 `Add`, 2 `Clear`, 7 `ShowSelectionAreas`).
pub(crate) fn group_do(g: P, op: i32, unit: P) {
    // SAFETY: as group_len; `unit` a live complex unit where `op` names one
    gh::ee_units_group_do(group(g), op, unit as *mut c_void)
}

/// The members between two groups (`ee_units_group_with`'s `op`: 2 `CopySelection`, 3 `Assign`, 4
/// `SelectSavedGroup(other, true)`).
pub(crate) fn group_with(g: P, op: i32, other: P) {
    // SAFETY: two live groups
    gh::ee_units_group_with(group(g), op, group(other))
}

/// The members that answer a value (`ee_units_group_get`'s `op`; the game actions' host's, absent from a test build).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn group_get(g: P, op: i32, a: i64) -> i64 {
    // SAFETY: as group_len
    gh::ee_units_group_get(group(g), op, a)
}

/// `SetFormation(formation)`.
fn group_set_formation(g: P, formation: P) {
    // SAFETY: a live group and formation
    gh::ee_units_group_set_formation(group(g), formation as *mut c_void)
}

/// A player's `mSelectedGroup` (an `EESelectedGroup*`), read through the world view.
pub(crate) fn selected_group(pl: P) -> P {
    // SAFETY: the world's thread; `pl` a live player
    let token = crate::gamecpp::records::world_read();
    // SAFETY: as above
    unsafe { PlayerView::of(&token, pl as u64) }.map_or(0, |v| v.selected_group_handle() as P)
}

/// A player's `mViewedUnit` (an `RTSUnit*`), read through the world view.
fn viewed_unit(pl: P) -> u64 {
    // SAFETY: the world's thread; `pl` a live player
    let token = crate::gamecpp::records::world_read();
    // SAFETY: as above
    unsafe { PlayerView::of(&token, pl as u64) }.map_or(0, |v| v.viewed_unit_handle())
}

/// A complex unit's patrol group (`mPatrolGroup`), read from the `Units` arena.
fn patrol_group(u: P) -> u64 {
    crate::gamecpp::records::try_with_unit(u, |v| v.complex.mPatrolGroup.map_or(0, ee_sim::ids::PatrolGroupId::to_raw))
        .unwrap_or(0)
}

/// A unit's `mUnitID` (`u` a live unit), read from the `Units` arena (the game actions' host's).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn unit_id(u: P) -> u32 {
    crate::gamecpp::records::try_with_unit(u, |v| v.rts.mUnitID as u32).unwrap_or(0)
}

// ---- the complex units' bodies (ee_sim units cu_body.rs, cu_small.rs: EEComplexUnit's inline members call them)

/// `EEComplexUnit`'s body `what` (`EE_UNITS_CU_DO_*`) on the live unit `u`.
pub(super) fn cu(what: i32, u: P, a: i64) -> i64 {
    // SAFETY: a live complex unit, on the thread that runs the world
    ee_sim::units::cu_body::game::ee_units_cu_body(what, u as *mut c_void, a, 0, 0)
}

/// A complex unit's cargo (`mCargo`: the world view's).
fn cargo(u: P) -> Vec<u64> {
    // SAFETY: the world's thread; `u` a live complex unit
    let token = crate::gamecpp::records::world_read();
    let v = crate::gamecpp::records::arena_unit_view(&token, u as u64).expect("a unit");
    (0..v.cargo_len()).map(|i| v.cargo_handle(i)).collect()
}

/// `EEEffect::SetLocalTo(player)` on effect `e` (an `EEEffect*`: its head's record).
fn set_local(e: P, player: i32) {
    // SAFETY: a live effect (its head, ee_gfx effect_obj.rs)
    let record = unsafe { (*(e as *const ee_render::gfx::effect_obj::EeGfxEffectHead)).record };
    super::fx_world::ee_gamecpp_fw_set_local(record, player);
}

// ---- the records

pub(super) fn rts<'a>(u: P) -> &'a mut EeUnitsRtsUnitFields {
    // SAFETY: a live unit's record, used before the next C++ call
    unsafe { &mut *crate::gamecpp::records::un_rts(u) }
}

pub(super) fn uf<'a>(u: P) -> &'a mut EeUnitsUnitFields {
    // SAFETY: as rts
    unsafe { &mut *crate::gamecpp::records::un_fields(u) }
}

pub(super) fn cf<'a>(cx: P) -> &'a mut EeUnitsComplexUnitFields {
    // SAFETY: as rts
    unsafe { &mut *crate::gamecpp::records::cx_fields(cx) }
}

pub(super) fn ucf<'a>(uc: P) -> &'a mut EeUnitsUnitClassFields {
    // SAFETY: as rts
    unsafe { &mut *crate::gamecpp::records::uc_fields(uc) }
}

pub(super) fn prts<'a>(pl: P) -> &'a mut EeUnitsRtsPlayerFields {
    // SAFETY: a live player's record, as rts
    unsafe { &mut *crate::gamecpp::records::pl_rts(pl) }
}

pub(super) fn psaved<'a>(pl: P) -> &'a mut EeUnitsPlayerSaved {
    // SAFETY: as prts
    unsafe { &mut *crate::gamecpp::records::pl_saved(pl) }
}

pub(super) fn pfields<'a>(pl: P) -> &'a mut EeUnitsPlayerFields {
    // SAFETY: as prts
    unsafe { &mut *crate::gamecpp::records::pl_fields(pl) }
}

/// A record's member `i` (1 = the first after the selection id) as T.
fn get<T: Copy>(m: P, i: i64) -> T {
    let at =
        super::mrecord::ee_gamecpp_mrecord_field(m as *const c_void, i as u32, std::mem::size_of::<T>()) as *const T;
    // SAFETY: the record's bytes of the member (its size verified by the C++)
    unsafe { at.read_unaligned() }
}

fn get_bool(m: P, i: i64) -> bool {
    get::<u8>(m, i) != 0
}

pub(super) fn world() -> P {
    crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize
}

fn current() -> P {
    crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize
}

fn world_player(i: i64) -> P {
    crate::gamecpp::records::g_player(i as usize)
}

fn sender(m: P) -> P {
    player_by_slot(i64::from(crate::lle::nemsg::originating_slot(m)))
}

/// `gWorld.GetPlayerBySlot(slot)` (gamecpp world.rs, which the inline member calls).
pub(super) fn player_by_slot(slot: i64) -> P {
    super::world::ee_gamecpp_world_player_by_slot(world() as *mut c_void, slot as u8) as P
}

pub(super) fn num_players() -> u32 {
    // SAFETY: the world's member
    crate::gamecpp::records::world_rts(world()).mNumPlayers
}

fn complex(u: P) -> P {
    crate::gamecpp::records::complex_of(u)
}

/// `EEReplaceUnit(unit, player, class)`: the unit replaced by one of `class` for the player.
fn replace_unit(unit: P, player: i64, class: P) -> P {
    // SAFETY: the live unit and class, on the simulation thread
    {
        units_sys::ee_units_ub_body(
            ee_sim::units::uu_body::EE_UNITS_UB_DO_REPLACE_UNIT,
            unit as u64,
            class as u64,
            player as u32 as i64,
            0,
            0,
        ) as P
    }
}

/// `EEUnitClassOfKind<EE_CLASS_KIND_GATE>(class)`: the class when it is a gate's, else 0.
fn gate_class(class: P) -> P {
    use ee_sim::units::kinds::{EE_CLASS_KIND_GATE, EE_UNIT_CLASS_KINDS};
    let is_gate = class != 0 && {
        let c = ucf(class).mCategory as u32;
        c < 256 && EE_UNIT_CLASS_KINDS[c as usize] & EE_CLASS_KIND_GATE != 0
    };
    if is_gate {
        class
    } else {
        0
    }
}

/// A gate's second or fourth part of `unit` (`what`: `EE_UNITS_UC_DO_R_*_PART`), or 0.
fn gate_part(what: i32, gate: P, unit: P) -> P {
    units_sys::uc_rest_call(what, (gate as u64, 0), (unit as u64, 0, 0)) as P
}

/// ee_sim units' exports of private modules, and the C++ formation's.
/// cbindgen:ignore
mod units_sys {
    pub(crate) use ee_sim::units::ucb_gate::game::ee_units_ucb_gate;

    pub(crate) use ee_sim::units::uc_create::game::call as ee_units_uc_call;
    pub(crate) use ee_sim::units::uc_rest::game::call as uc_rest_call;
    pub(crate) use ee_sim::units::uck_dispatch::game::ee_units_uck_dispatch;
    pub(crate) use ee_sim::units::uu_body::game::ee_units_ub_body;
}

fn unit_class(u: P) -> P {
    crate::gamecpp::records::unit_class(u)
}

fn new_str() -> WStr {
    WStr::new()
}

fn res(s: &WStr, id: i64) -> i64 {
    wstr::resource(s.0, id)
}

/// `gUserInterface->AddChatLogEntry(text, kind)` (the kind unused: ee/EEUserInterface.h).
fn chat(text: P, _kind: i64) {
    wstr::add_chat(text);
}

/// `sprintf(out, format, args...)` over `%s` texts.
fn format_into(out: P, format: &[u8], args: &[&[u8]]) {
    use crate::screens::editor_selt::{c_format, EeScreensSeltArg};
    let args: Vec<EeScreensSeltArg> = args.iter().map(|a| EeScreensSeltArg::Text(a)).collect();
    wstr::assign(out, &c_format(format, &args));
}

/// `sprintf(out, format, (const char*)arg)` (three live strings).
fn format_s(out: P, format: P, arg: P) {
    format_into(out, &wstr::bytes(format), &[&wstr::bytes(arg)]);
}

/// The chat texts EE_NETMSG_OP_CHAT_TEXT and EE_NETMSG_WACT_SHOW_CHAT name by index (ee/EEStringIDs.h:
/// IDS_WARNING_YOU_ARE_RUNNING_OUT, IDS_CIVILIZATION_SELECTION_TIME_HAS_EXPIRED, IDS_YOU_MAY_NOT_UNPACK_ALL_UNITS,
/// IDS_SETUP_ALL, IDS_SETUP_ALLIES, IDS_SETUP_ENEMIES, IDS_SETUP_CUSTOM, IDS_OBSERVERS).
const NET_MSG_TEXTS: [i64; 8] = [31811, 31812, 10067, 7174, 7171, 7172, 7173, 7202];

/// A game line in white (`AddChatLogEntry(GEColor(1, 1, 1), "Game", text, the display time * 2, 0)`).
fn chat_game_line(text: P) {
    let name = new_str();
    res(&name, IDS_MSG_GAME);
    wstr::add_chat_game_line(text, name.0);
}

// ---- the Execute bodies the C++ kept (kNetMsgBodies' order; ee_sim netmsg's EE_NETMSG_BODY_*)

/// The sender's selection (and its saved group) given a new formation of the requested type.
fn change_formation(m: P) {
    let group = pobj(sender(m)).mActiveGroup.raw();
    let formation = ee_sim::formations::units::formation_new(get::<i32>(m, 1) as i32) as P;
    md::formation_set_b5c(formation, get_bool(m, 2));
    group_set_formation(group, formation);
    // SAFETY: the live selection's head (EESelectedGroup::GetSavedGroup)
    let saved = ee_sim::units::group_obj::saved_group_of(group as u64) as P;
    if saved != 0 {
        group_set_formation(saved, formation);
    }
    ee_sim::formations::units::formation_dereference(formation as u64);
}

/// A player's civilization (its name and upgrades) validated by the server applied, once only when civilizations
/// are bought; the choice locked for players other than the local one.
fn civ_upgrades_purchased(m: P) {
    let name = new_str();
    let index = get::<u8>(m, 1) as i64;
    let pl = world_player(index);
    let apply = if md::can_buy_civilization() { !psaved(pl).mCivUpgradesPurchased } else { true };
    if apply {
        // name = m->mString
        wstr::assign_from(name.0, super::mrecord::string(m));
        if get::<i32>(m, 2) != 0 {
            res(&name, get::<i32>(m, 2) as i64);
        }
        h(O::PlCivSetName, pl, &[pa(name.0)]);
        // mCivilization.AddUpgrades(the message's list, index, true) (the list copied, as GetList did)
        let upgrades = civ_upgrades(m);
        crate::civilization::ee_gamecpp_civ_add_upgrades(
            ee_sim::units::player_objects::civilization_of(pl as u64) as *mut c_void,
            upgrades.as_ptr(),
            upgrades.len(),
            index as i32,
            true,
        );
        psaved(pl).mCivUpgradesPurchased = true;
        if pl != current() {
            psaved(pl).mCivilizationChosen = true;
            psaved(pl).mCivilizationLocked = true;
        }
    }
}

/// A message's list as civilization upgrades (`GetList<EECivUpgrade>()`).
fn civ_upgrades(m: P) -> Vec<u32> {
    let (bytes, size) = super::mrecord::list_bytes(m);
    let mut v = vec![0u32; size / std::mem::size_of::<u32>()];
    if !v.is_empty() {
        // SAFETY: the record's list bytes, at least v's
        unsafe { std::ptr::copy_nonoverlapping(bytes, v.as_mut_ptr().cast::<u8>(), v.len() * 4) };
    }
    v
}

/// The server validates a player's requested civilization upgrades (`EECBRequestUpgrades`: ee_sim tech civ_file.rs
/// `request_upgrades` over [`CivRequest`]).
fn civ_upgrades_requested(m: P) {
    let index = get::<u8>(m, 1);
    let mut request = CivRequest {
        index,
        player: world_player(i64::from(index)),
        name: super::mrecord::string(m),
        upgrades: civ_upgrades(m),
    };
    ee_sim::tech::civ_file::request_upgrades(&mut request);
}

/// A player's civilization upgrade request (was EECBRequestUpgrades' C++ context, EECivFileContext, until game core
/// round 26): the player and its index, the request's name (the record's string, read in place) and upgrades.
struct CivRequest {
    index: u8,
    player: P,
    name: P,
    upgrades: Vec<u32>,
}

#[cfg(test)]
impl ee_sim::tech::civ_file::CivFileHost for CivRequest {
    fn call(&mut self, op: u32, _: i64) -> ee_sim::tech::civ_file::EeTechCivFileReply {
        unreachable!(
            "civ request op {op}: no C++ in the tests ({}, {}, {}, {})",
            self.index,
            self.player,
            self.name,
            self.upgrades.len()
        )
    }
}

#[cfg(not(test))]
impl ee_sim::tech::civ_file::CivFileHost for CivRequest {
    fn call(&mut self, op: u32, a: i64) -> ee_sim::tech::civ_file::EeTechCivFileReply {
        use crate::screens::game_cpp::{Cpp, Ffi};
        use ee_sim::tech::civ_file::*;
        let mut r = EeTechCivFileReply::default();
        match op {
            EE_TECH_CIVF_OP_CAN_BUY => r.value = Ffi.civf_can_buy() as i64,
            EE_TECH_CIVF_OP_PURCHASED => r.value = psaved(self.player).mCivUpgradesPurchased as i64,
            EE_TECH_CIVF_OP_ANY_CIV => {
                r.value = (Ffi.civf_custom_civs() || Ffi.civf_scenario_game() || Ffi.civf_in_scenario_editor()) as i64
            }
            EE_TECH_CIVF_OP_STATE => {
                r.text = wstr::obj(self.name).string();
                r.characters = wstr::len(self.name) as u32;
                r.upgrades = self.upgrades.as_ptr();
                r.count = self.upgrades.len();
            }
            EE_TECH_CIVF_OP_CAN_AFFORD_ALL => {
                let civilization = ee_sim::units::player_objects::civilization_of(self.player as u64) as *mut c_void;
                r.value = crate::civilization::ee_gamecpp_civ_can_afford_all(
                    civilization,
                    self.upgrades.as_ptr(),
                    self.upgrades.len(),
                ) as i64
            }
            // `new EEMRecord(kMessageCivUpgradesPurchased, {index, points, upgrades, name})`, sent in multiplayer
            EE_TECH_CIVF_OP_GRANT => {
                use super::mrecord::{new_record, EeGamecppMrValue as V};
                let list = V {
                    list: self.upgrades.as_ptr().cast::<u8>(),
                    list_count: self.upgrades.len(),
                    list_element: std::mem::size_of::<u32>(),
                    ..V::integer(0)
                };
                let message = new_record(
                    ee_sim::message_ids::EEMessageID::kMessageCivUpgradesPurchased as u8,
                    &[V::integer(i64::from(self.index)), V::integer(a as i32 as i64), list, V::string(self.name)],
                );
                if Ffi.civf_multiplayer() {
                    Ffi.civf_send(message);
                } else {
                    Ffi.civf_execute(message);
                    Ffi.civf_release(message);
                }
            }
            // the chat line naming the refused civilization (`sprintf(text, format, player's name, the request's,
            // the local player's)`), then the original's random draw
            EE_TECH_CIVF_OP_REFUSE => {
                use crate::screens::scratch::EeScreensScratch as S;
                use crate::screens::str_direct::scratch;
                Ffi.civf_strings_clear();
                Ffi.civf_text_clear();
                Ffi.civf_refuse_format();
                // SAFETY: the scratch string's live record
                let format = unsafe { (*scratch(S::kScratchCFFormat)).as_bytes().to_vec() };
                let names = [
                    wstr::bytes(crate::gamecpp::player_name(self.player)),
                    wstr::bytes(self.name),
                    wstr::bytes(crate::gamecpp::player_name(current())),
                ];
                use crate::screens::editor_selt::{c_format, EeScreensSeltArg};
                let args: Vec<EeScreensSeltArg> = names.iter().map(|n| EeScreensSeltArg::Text(n)).collect();
                let text = c_format(&format, &args);
                // SAFETY: the scratch text's live record
                unsafe { (*scratch(S::kScratchCFText)).assign_bytes(&text) };
                Ffi.civf_chat_type();
                Ffi.civf_chat();
                Ffi.civf_random();
            }
            _ => {}
        }
        r
    }
}

/// One cargo unit unloaded from a living, enabled transport at once; if that fails, the transport class's
/// unload-failed event posted to its owner.
fn immediate_cargo_unload(m: P) {
    let transport = crate::gamecpp::gameops_direct::world_unit(0, &[get::<i32>(m, 1) as i64], &[]) as usize;
    let cargo = crate::gamecpp::gameops_direct::world_unit(0, &[get::<i32>(m, 2) as i64], &[]) as usize;
    let mut text: i32 = 0;
    if transport != 0
        && cargo != 0
        && uf(transport).mHitPoints > 0
        && !cf(complex(transport)).mIsDisabled
        && !self::cargo(complex(transport)).is_empty()
        && self::cargo(crate::gamecpp::gameops_direct::un_get_complex(transport, &[], &[]) as usize)
            .contains(&(crate::gamecpp::gameops_direct::un_get_complex(cargo, &[], &[]) as usize as u64))
        && cu(
            EE_UNITS_CU_DO_UNLOAD_CARGO_NOW,
            crate::gamecpp::gameops_direct::un_get_complex(transport, &[], &[]) as usize,
            pa(crate::gamecpp::gameops_direct::un_get_complex(cargo, &[], &[]) as usize),
        ) == 0
    {
        if ee_sim::units::uc_is::ee_units_uc_is(
            unit_class(transport) as u64,
            ee_sim::units::uc_is::EE_UNITS_UC_IS_TRANSPORT,
        ) {
            // SAFETY: the live transport class (GetUnloadFailedTextID)
            text = unsafe {
                units_sys::ee_units_uck_dispatch(
                    ee_sim::units::cls_dispatch::EE_UNITS_BODY_GET_UNLOAD_FAILED_TEXT_ID,
                    unit_class(transport) as *mut c_void,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                )
            } as i32;
        }
        let (x, y) = (rts(transport).mTileX, rts(transport).mTileY);
        let owner = crate::gamecpp::gameops_direct::un_player(transport, &[], &[]) as usize;
        add_event(owner, x as i64, y as i64, 2, owner, text as i64, false);
    }
}

/// With the flag set, the graphics thread restarted and waited for; otherwise paused, the game (or scenario editor)
/// screen shown and the server answered with a load-main-screen response.
fn load_main_screen(m: P) {
    if get::<u8>(m, 1) != 0 {
        super::globals::graphics_post_resume();
        loop {
            if (crate::gamecpp::records::g_graphics_rts().mIsPaused as i64) == 0 {
                break;
            }
            ee_base::plat_core::time::PlatSleep(1);
        }
    } else {
        super::globals::graphics_post_pause();
        let mut started = (crate::gamecpp::records::g_graphics_rts().mIsPaused as i64) != 0;
        while !started {
            ee_base::plat_core::time::PlatSleep(1);
            started = (crate::gamecpp::records::g_graphics_rts().mIsPaused as i64) != 0;
        }
        if crate::gamecpp::records::world(world()).mGameScreenActive {
            md::ui_swap_to_main_game();
            if let Some(f) = super::records::main_form() {
                f.mInfoBlinking = false;
                f.mIsButtonBlinking = false;
            }
            md::main_form_set_ui_state(0x11);
        } else {
            md::ui_swap_to_scenario_editor();
        }
        super::camera_io::update(1.0);
        // gCommunications->ProcessLocalUserInput(new EEMRecord(kMessageLoadMainScreenResponse, {the local
        // player's slot, its index}), kSlotServer)
        let response = super::mrecord::new_record(
            ee_sim::message_ids::EEMessageID::kMessageLoadMainScreenResponse as u8,
            &[
                super::mrecord::EeGamecppMrValue::integer(prts(current()).mSlot as i64),
                super::mrecord::EeGamecppMrValue::integer(super::records::g_fields().mCurrentPlayer as i64),
            ],
        );
        super::net::global().local_input(response as *mut c_void, MSG_SLOT_SERVER);
    }
}

/// A single-player server's load: the saved game loaded and the response logged; anything else queues the save
/// with the physics thread; the chat log told, and the error box shown if loading failed.
fn load_or_save_game(m: P) {
    let text = new_str();
    let format = new_str();
    let result;
    if get::<u8>(m, 1) != 0 && crate::gamecpp::net::global().is_server() && !super::cheats::multiplayer_session() {
        res(&format, IDS_LOADING);
        format_s(text.0, format.0, super::mrecord::string(m));
        chat(text.0, 0);
        result = with_save_names(m, |name, directory| {
            super::persist_save::ee_gamecpp_ps_load_from_directory(name, true, get_bool(m, 2), directory, true)
        }) as i64;
        let response = super::mrecord::new_record(
            ee_sim::message_ids::EEMessageID::kMessageLoadOrSaveGameResponse as u8,
            &[super::mrecord::EeGamecppMrValue::integer(get::<i32>(m, 3) as i64)],
        );
        crate::lle::nemsg::set_originating_slot(response, prts(current()).mSlot);
        ee_net::net::ffi_server::ee_net_sv_log_response(super::net::global().server, response);
    } else {
        crate::physics::ee_physics_queue_message(super::globals::get!(gPhysics), m as *mut c_void);
        res(&format, IDS_SAVING_GAME_AS);
        format_s(text.0, format.0, super::mrecord::string(m));
        chat(text.0, 0);
        result = 0;
    }
    if result != 0 {
        md::ui_show_load_save_error();
    }
}

/// The sender's cheat unit class changed: the old class's data unloaded for every player and the new one preloaded.
fn load_unit_data(m: P) {
    let pl = sender(m);
    let class = get::<i32>(m, 1) as u32;
    if pfields(pl).mHackUnitClass != class {
        let preload = |load: bool, pl: P| {
            for i in 1..num_players() {
                let hack = pfields(pl).mHackUnitClass;
                if (hack as i64) < crate::tech_tree::objects::class_count()
                    && crate::tech_tree::objects::class_at(hack as i64) != 0
                {
                    md::preload_post_class(load, prts(world_player(i as i64)).mPlayerID, hack);
                }
            }
        };
        preload(false, pl);
        pfields(pl).mHackUnitClass = get::<i32>(m, 1) as i32 as u32;
        preload(true, pl);
    }
}

/// After a host migration, a player moved to its new slot; one left without a slot announced as dropped and (unless
/// observing) removed as defeated; the local client told a new host is set.
fn migration_slot_info(m: P) {
    let text = new_str();
    let format = new_str();
    let index = get::<u8>(m, 1) as i64;
    if get::<u8>(m, 2) == MSG_SLOT_NONE {
        let slot = prts(world_player(index)).mSlot;
        if slot != MSG_SLOT_NONE && slot != MSG_SLOT_SERVER {
            res(&format, IDS_PLAYER_HAS_DROPPED_OUT_OF_GAME);
            format_s(text.0, format.0, crate::gamecpp::player_name(world_player(index)));
            chat(text.0, 1);
        }
        if !prts(world_player(index)).mObserverMode {
            super::world::ee_gamecpp_world_remove_player(world() as *mut c_void, false, index as u32);
            set_game_result(world_player(index), 2);
        }
    }
    prts(world_player(index)).mSlot = get::<u8>(m, 2);
    if index as u32 == prts(current()).mPlayerID && super::net::global().is_client() {
        res(&text, IDS_NEW_HOST_ESTABLISHED);
        chat(text.0, 0);
    }
}

/// `cx->mGoalQueues[i].mGoals` timer's `AddTime(ms)` (an `EEUnitVectorItem` is its Rust queue's pointer).
fn queue_add_time(cx: P, i: i64, ms: i32) {
    // SAFETY: a live complex unit's queue vector (its first word the elements' start), the caller's index
    unsafe {
        let begin = (*(cx as *const ee_sim::world::unit::Unit)).goal_queues().as_ptr();
        let queue = *begin.add(i as usize) as *mut ee_sim::units::goals::EeUnitsGoalQueue;
        (*queue).add_time_now(ms);
    }
}

/// `goal->Clone()`: the kind's clone with the goal's `mB1C`.
fn goal_clone(goal: u64) -> u64 {
    let b1c = ee_sim::units::goal_obj::goal_b1c(goal);
    // SAFETY: a live goal
    {
        ee_sim::units::goal_obj::call(
            ee_sim::units::rust_goal::EE_UNITS_GOAL_CLONE,
            goal,
            0,
            b1c as u64,
            std::ptr::null_mut(),
        ) as u64
    }
}

/// An unload goal's `GetUnloadTransport()`.
fn unload_transport(goal: P) -> P {
    ee_sim::units::goal_calls::ee_units_goal_unload_transport(
        ee_sim::units::rust_goal::EE_UNITS_GOAL_UNLOAD_FIELDS,
        goal as *const _,
        None,
        None,
    ) as P
}

/// `f(UString(m->mString), UString("data\\Saved Games\\"))`: the record's file name and the saved games'
/// directory as C++ `UString`s, for the saved games' load and save.
fn with_save_names(m: P, f: impl FnOnce(*const c_void, *const c_void) -> i32) -> i32 {
    let name = wstr::obj(super::mrecord::string(m)).string();
    wstr::with_ustrings(name, c"data\\Saved Games\\".as_ptr(), f)
}

/// `pl->mEvents.AddEvent(U2DPoint<long>(x, y), kind, from, text, force)`.
fn add_event(pl: P, x: i64, y: i64, kind: i32, from: P, text: i64, force: bool) {
    // SAFETY: live players, on the simulation thread
    ee_sim::units::player_events::player_add(pl as u64, (x as i32, y as i32), kind, from as u64, text as i32, force);
}

/// The sender's saved group selected; for the local player the command panel reset, the camera centred on it when
/// asked and its selection sound played.
fn saved_group_select(m: P) {
    let mut location = Ge3DPoint::default();
    let pl = sender(m);
    let form = crate::screens::ui_objects::main_game_form() as usize;
    let main_group = crate::screens::uit_direct::with_rec!(form, MainFormObjects, MfObjects, |r| r.mMainGroup) as P;
    let slot = i64::from(crate::lle::nemsg::originating_slot(m));
    let local_slot = prts(current()).mSlot as i64;
    group_with(pobj(pl).mActiveGroup.raw(), 4, md::saved_group(pl, get::<u8>(m, 1) as i64));
    if slot == local_slot && crate::gamecpp::records::world(world()).mExecutingLocalSelection {
        super::records::g_mouse_rts().mPointer = 0;
        md::game_ui_show_commands(main_group);
        md::main_group_reset(main_group);
        md::main_form_set_ui_state(0);
        if let Some(f) = super::records::main_form() {
            f.mIsCursorLocked = false;
        }
        let unit = group_unit(selected_group(pl), 0);
        if unit != 0 {
            if get_bool(m, 2) {
                crate::gamecpp::gameops_direct::un_position(unit, &[ptr(&mut location)], &[]);
                super::camera_io::set_changed();
                super::camera_io::set_location(&location, false, true);
                super::minimap::ee_gamecpp_minimap_refresh(super::globals::get!(gMiniMap));
                crate::gamecpp::globals::set!(gCameraFollowing, false);
            }
            if crate::gamecpp::records::world(world()).mExecutingLocalSelection {
                let stats = ee_sim::ids::StatsHandle::opt_raw(uf(unit).mStats);
                // SAFETY: the unit's live upgrade: its eight media members from mButton
                // (EEUnitClassUpgrade::Media(EE_UNITS_UPGRADE_MEDIA_SELECTION_SOUND, -1))
                let sound = unsafe {
                    let slots = std::ptr::addr_of_mut!(
                        (*(stats as *mut ee_sim::world::stats_fields::EeUnitsUnitClassUpgradeLinks)).mButton
                    ) as *mut *mut c_void;
                    *slots.add(ee_sim::units::upgrade_media::sound_slot(true, -1))
                };
                super::utilities::ee_gamecpp_play_for_local(pl as *mut c_void, sound);
            }
        }
    }
}

/// A flare shown at the tile to the sender and each ally, and each ally told it received one.
fn send_flare(m: P) {
    let pl = sender(m);
    let allies = player_list(pl as u64, EE_UNITS_LISTS_ALLIES);
    let (x, y) = (get::<i32>(m, 1) as i64, get::<i32>(m, 2) as i64);
    add_event(pl, x, y, 3, pl, -1, true);
    for ally in allies {
        let ally = ally as P;
        add_event(ally, x, y, 3, ally, -1, true);
        // SAFETY: two live players
        ee_sim::units::player_kind::ee_units_player_flare_received(
            ally as *mut c_void,
            pl as *mut c_void,
            x as i32,
            y as i32,
        );
    }
}

/// The sender's stance toward a player set, and "<name> changes diplomatic stance to" friendly (stance 0) or
/// hostile posted to the chat log.
fn set_diplomatic_stance(m: P) {
    let ally = new_str();
    let enemy = new_str();
    let is_now = new_str();
    let text = WStr::with_characters(0x400);
    let pl = sender(m);
    super::world::ee_gamecpp_world_set_stance(
        world() as *mut c_void,
        prts(pl).mPlayerID,
        get::<i32>(m, 1) as i32,
        get::<i32>(m, 2) as i32,
    );
    res(&ally, IDS_HOSTILE);
    res(&enemy, IDS_FRIENDLY);
    res(&is_now, IDS_CHANGES_DIPLOMATIC_STANCE_TO);
    let stance = if get::<i32>(m, 2) == 0 { enemy.0 } else { ally.0 };
    let (name, is_now, stance) =
        (wstr::bytes(crate::gamecpp::player_name(pl)), wstr::bytes(is_now.0), wstr::bytes(stance));
    format_into(text.0, b"%s %s %s", &[&name, &is_now, &stance]);
    wstr::add_chat_player_line(pl, &wstr::bytes(text.0));
}

/// The loading started: the random generator seeded, the human player count and the multiplayer flag set (members:
/// the humans, the seed). Out of line: the legacy harness's seed pin breaks at its entry and writes the seed into the
/// record (tools/harness/game_session.py SEED_SYMBOL).
#[inline(never)]
pub fn ee_gamecpp_msg_start_loading(m: *mut c_void) {
    let m = m as P;
    if ee_base::plat_core::sim::gPlatSimSeedSet.get() != 0 {
        // TEST ONLY: the headless simulation's seed (platform/PlatSim.h; the harness's --seed pin)
        let seed = ee_base::plat_core::sim::gPlatSimSeed.get() as i32;
        // SAFETY: the record's member 2 (an int32)
        unsafe {
            (super::mrecord::ee_gamecpp_mrecord_field(m as *const c_void, 2, 4) as *mut i32).write_unaligned(seed)
        };
    }
    md::lobby_read_lock();
    md::lobby_read_unlock();
    crate::physics::set_random_seed(super::globals::get!(gPhysics), get::<i32>(m, 2) as i32 as u32);
    super::world::set_ui_seed(get::<i32>(m, 2) as i32);
    let comms = super::net::global();
    comms.set(EeNetCommsField::NumHumanPlayers, get::<u8>(m, 1) as u32);
    comms.set(EeNetCommsField::IsMultiplayerSession, (get::<u8>(m, 1) > 1) as u32);
    crate::screens::ui_objects::ui_post_start_loading();
}

/// The improvement queued for the unit's type if its owner can buy it; otherwise the local owner hears an error
/// click and sees the reason in the chat log.
fn improve_unit(m: P) {
    let text = new_str();
    let unit = crate::gamecpp::gameops_direct::world_unit(0, &[get::<i32>(m, 1) as i64], &[]) as usize;
    if unit != 0 && uf(unit).mHitPoints > 0 {
        let owner = crate::gamecpp::gameops_direct::un_player(unit, &[], &[]) as usize;
        let kind = get::<i32>(m, 2) as i64;
        let unit_type = ucf(unit_class(unit)).mUnitType as i64;
        if md::player_econ(owner, EE_UNITS_ECON_CAN_BUY, 0, unit_type as i32 as i64, kind as i32 as i64, 0, 0.0, text.0)
            != 0
        {
            let unit_type = ucf(unit_class(unit)).mUnitType as i32 as i64;
            md::player_econ(owner, EE_UNITS_ECON_QUEUE_IMPROVEMENT, 0, unit_type, kind as i32 as i64, 0, 0.0, 0);
        } else {
            if owner == current() {
                let button = crate::gamecpp::gameops_direct::sound_object_get(0, &[SOUND_BUTTON2], &[]) as usize;
                crate::gamecpp::gameops_direct::so_play_once(button, &[], &[1.0, 0.0, 1.0]);
            }
            if wstr::len(text.0) > 0 && owner == current() {
                chat(text.0, 0);
            }
        }
    }
}

/// The record type's body the C++ kept, by its EE_NETMSG_BODY_* index (ee_sim netmsg bodies.rs).
pub fn ee_gamecpp_msg_body(index: i64, m: *mut c_void) {
    let m = m as P;
    match index {
        EE_NETMSG_BODY_CIV_UPGRADES_PURCHASED => civ_upgrades_purchased(m),
        EE_NETMSG_BODY_CIV_UPGRADES_REQUESTED => civ_upgrades_requested(m),
        EE_NETMSG_BODY_IMMEDIATE_CARGO_UNLOAD => immediate_cargo_unload(m),
        EE_NETMSG_BODY_IMPROVE_UNIT => improve_unit(m),
        EE_NETMSG_BODY_LOAD_MAIN_SCREEN => load_main_screen(m),
        EE_NETMSG_BODY_LOAD_OR_SAVE_GAME => load_or_save_game(m),
        EE_NETMSG_BODY_LOAD_UNIT_DATA => load_unit_data(m),
        EE_NETMSG_BODY_MIGRATION_SLOT_INFO => migration_slot_info(m),
        EE_NETMSG_BODY_SAVED_GROUP_SELECT => saved_group_select(m),
        EE_NETMSG_BODY_SEND_FLARE => send_flare(m),
        EE_NETMSG_BODY_SET_DIPLOMATIC_STANCE => set_diplomatic_stance(m),
        11 => {
            // EE_NETMSG_BODY_START_LOADING (the legacy harness's seed pin breaks at its entry)
            ee_gamecpp_msg_start_loading(m as *mut c_void);
        }
        _ => change_formation(m),
    }
}

/// The saved game's request (the old EEMLoadOrSaveGame::LoadOrSave; EEPhysics::ServeLoadSaveRequests): the game
/// saved under the requested name, the auto-saves rotated for an auto-save, the mouse restored and an error box
/// shown on failure; the request's tick.
pub fn ee_gamecpp_msg_load_or_save(m: *mut c_void) -> i32 {
    let m = m as P;
    let position = md::mouse_position();
    md::system_mouse_buffered(false);
    let result = with_save_names(m, |name, directory| {
        super::persist_save::ee_gamecpp_ps_save_game(name, get::<i32>(m, 4) as u32, get_bool(m, 2), directory)
    }) as i64;
    if get::<u8>(m, 5) == 1 {
        super::persist_save::trim_auto_saves_now();
    }
    if crate::gamecpp::net::global().is_server() && !get_bool(m, 2) && result == 0 {
        md::ui_close_form();
    }
    md::system_mouse_refresh();
    md::system_mouse_buffered(true);
    md::mouse_update();
    md::mouse_set_position(position);
    if result != 0 {
        md::ui_show_load_save_error();
    }
    get::<i32>(m, 3) as i32
}

// ---- the messages' host's actions (EENetMsgHost's EE_NETMSG_OP_*; i the host's integers, f its floats)

/// EE_NETMSG_OP_WORLD_ACT: the lobby's, the loading's, the chat's and the world's one calls (a the sender, b the
/// local player where the act names them).
///
/// # Safety
/// `i` points to the host call's integers, `f` to its floats.
pub unsafe fn ee_gamecpp_msg_world_act(m: *mut c_void, i: *const i64, f: *const f32, a: *mut c_void, b: *mut c_void) {
    let (m, a, b) = (m as P, a as P, b as P);
    // SAFETY: the host's arrays (at least five integers and two floats)
    let (i, f) = unsafe { (std::slice::from_raw_parts(i, 8), std::slice::from_raw_parts(f, 2)) };
    match i[0] {
        EE_NETMSG_WACT_ATTACK_PLAYERS => {
            super::startup::ee_gamecpp_startup_attack_players(i[1] as i32, i[2] as u8);
        }
        EE_NETMSG_WACT_BUILD_GATE => {
            // the EETileCoordinate (two longs) the C++ takes by reference
            let tile: [i32; 2] = [f[0] as i32, f[1] as i32];
            // EEBuildGate(tile, player, technology, direction)
            units_sys::ee_units_ucb_gate(
                ee_sim::units::ucb_gate::EE_UNITS_UCB_DO_BUILD_GATE,
                (0, 0),
                (
                    i[1] as i32 as u64,
                    (tile[0] as u32 as i64) | ((tile[1] as u32 as i64) << 32),
                    (i[2] as i32 as u32 as i64) | ((i[3] as i32 as u32 as i64) << 32),
                ),
                0.0,
                None,
            );
        }
        EE_NETMSG_WACT_EDICT => {
            md::voting_propose(i[1] as u16);
            super::records::g_physics_saved().mF84 = 0.0;
        }
        EE_NETMSG_WACT_END_CINEMATIC => {
            super::world::direct::scenario_round(ee_sim::scenario::entry::EE_SCENARIO_MN_END_CINEMATIC);
        }
        EE_NETMSG_WACT_GAME_SPEED => {
            super::app_direct::set_game_speed(world(), f[0]);
        }
        EE_NETMSG_WACT_MIGRATING_OFF => {
            // the host migration over as the game restarts
            if super::net::present() && super::net::global().is_client() {
                with_client_tail(super::globals::get!(gCommunications) as P, |t| t.mIsMigrating = false);
            } else if super::net::present() {
                with_host_tail(|t| t.mIsMigrating = false);
            }
        }
        EE_NETMSG_WACT_LAG => {
            // SAFETY: the world's member
            crate::gamecpp::records::world(world()).mLagStatus = i[1] as u16;
            md::ui_set_lag_status(i[1] as u16, i[2] as u8);
        }
        EE_NETMSG_WACT_LOAD_PERCENT => {
            md::ui_set_load_percent(i[1] as i32, i[2] as u32);
        }
        EE_NETMSG_WACT_POST_PHYSICS => {
            md::physics_post(i[1] as u32);
        }
        EE_NETMSG_WACT_COLLISION_UNIT => {
            super::globals::set!(gCollisionDetectionUnit, i[1] as u32);
        }
        EE_NETMSG_WACT_COLLISION_FLAGS => {
            // SAFETY: the world's member
            let flags = &mut crate::gamecpp::records::world(world()).mCollisionDetectionFlags;
            *flags = (flags.wrapping_add(1)) % 16;
        }
        EE_NETMSG_WACT_ZOOM => {
            super::camera_io::set_zoom(f[0]);
        }
        EE_NETMSG_WACT_RECORD_FRAMES => {
            // slow or normal playback
            md::graphics_post_flag_5b(i[1] != 0);
            md::physics_set_slow_playback(i[1] != 0);
            if super::net::global().is_client() && i[1] != 0 {
                ee_net::net::ffi_client::ee_net_cl_set_slow_playback(super::net::global().client);
            } else if super::net::global().is_client() {
                ee_net::net::ffi_client::ee_net_cl_set_normal_playback(super::net::global().client);
            }
        }
        EE_NETMSG_WACT_OPTIONS_LOCK => {
            if i[1] != 0 {
                h(O::EntryOptionsWriteLock, 0, &[]);
            } else {
                h(O::EntryOptionsWriteUnlock, 0, &[]);
                md::ui_lobby_update_options();
            }
        }
        EE_NETMSG_WACT_PLAYER_INFO => {
            // lobby slot i1's field i2 (6 a computer's engine) set to i3, the ping f0
            let slot = Owned::new(O::OptionsPlayerNew, O::OptionsPlayerDelete);
            let value = i[3] as u32;
            h(O::EntryOptionsWriteLock, 0, &[]);
            h(O::OptPlayerAssign, slot.0, &[pa(md::lobby_slot(i[1]))]);
            // SAFETY: the slot's plain members
            let s = unsafe { &mut *crate::gamecpp::records::opt_player_fields(slot.0) };
            match i[2] {
                6 => {
                    s.mEngine = if (value as i64) < crate::cp_engine::ee_cp_engine_choice_count() as u32 as i64 {
                        value as u32
                    } else {
                        ENGINE_CLASSIC
                    };
                }
                5 => s.mIsReady = value > 0,
                4 => s.mStartingCitizens = value as u32,
                3 => s.mTeam = value as u32,
                2 => s.mColor = value as u32,
                1 => s.mPing = f[0],
                0 => s.mType = value as u32,
                _ => {}
            }
            h(O::OptPlayerAssign, md::lobby_slot(i[1]), &[pa(slot.0)]);
            h(O::EntryOptionsWriteUnlock, 0, &[]);
            md::ui_lobby_update_player(i[1], i[2]);
        }
        EE_NETMSG_WACT_POST_CHAT => {
            let action = hp(O::NewChatAction, m, &[(i[1] != 0) as i64]);
            h(O::EntryPostAction, action, &[]);
            h(O::EntryDereferenceAction, action, &[]);
        }
        EE_NETMSG_WACT_TIMER_EXPIRED => {
            let event = super::server_direct::new_screen_event(crate::screens::cpp_events::EE_SCREENS_EV_TIMER_EXPIRED);
            md::ui_post_event(event);
            h(O::EntryDereferenceEvent, event, &[]);
        }
        EE_NETMSG_WACT_START_GAME => {
            // every human has shown the main screen: the start at the offset time
            let time = ee_base::time::ee_time_get() as i64;
            // new NEMRecord(kNetMessageStartGame, {(unsigned long)time})
            let message = crate::lle::nemsg::make_fixed(
                ee_net::msgid::NEMessageID::kNetMessageStartGame as u8,
                &(time as u32),
                1,
            );
            with_host_tail(|t| t.mLoadState = 0);
            super::net::global().local_input(message as *mut c_void, MSG_SLOT_NONE);
            super::net::global().sv_set(EeNetSvSet::GameState, 2);
        }
        EE_NETMSG_WACT_CLEAR_SEND_TO_SLOTS => {
            ee_net::net::ffi_server::ee_net_sv_clear_send_to_slot_array(super::net::global().server);
        }
        EE_NETMSG_WACT_LOAD_RESPONSES => {
            with_host_tail(|t| t.mNumLoadResponses = i[1] as u8);
        }
        EE_NETMSG_WACT_SEND_TO_SLOT => {
            let to = super::session_objs::ee_gamecpp_server_send_to_slot(i[2] as u8) as i64;
            let server = super::net::global().server;
            ee_net::net::ffi_server::ee_net_sv_set_send_to_slot_for_player(server, i[1] as u8, to as u8);
        }
        EE_NETMSG_WACT_ALL_LOADED => {
            // every human has loaded: the slots sent, the main screen shown everywhere
            // EEServer::SendPlayerSlotInfo: the session's member on the host's server
            let server = super::globals::get!(gCommunications) as *mut c_void;
            let none = core::ptr::null();
            // SAFETY: the live server, no join request
            unsafe {
                super::session_objs::ee_gamecpp_session(
                    server,
                    true,
                    EE_NETMSG_SESS_DO_SLOT_INFO,
                    0,
                    0,
                    0,
                    0,
                    none,
                    none,
                )
            };
            with_host_tail(|t| t.mLoadState = 2);
            let message = super::mrecord::new_record(
                ee_sim::message_ids::EEMessageID::kMessageLoadMainScreen as u8,
                &[super::mrecord::EeGamecppMrValue::integer(0)],
            );
            super::net::global().local_input(message as *mut c_void, MSG_SLOT_NONE);
        }
        EE_NETMSG_WACT_CHAT_LOG => {
            let text = std::ffi::CString::new(wstr::bytes(super::mrecord::string(m))).unwrap_or_default();
            // SAFETY: a C string for the call
            unsafe { crate::game_log::ee_game_log_chat(prts(a).mPlayerID as u32, text.as_ptr()) };
        }
        EE_NETMSG_WACT_SHOW_CHAT => {
            // the sender a's chat target's text (an observer's: the observers'), the line
            let kind = new_str();
            for k in 1..=2 {
                if i[k] >= 0 {
                    wstr::resource(kind.0, NET_MSG_TEXTS[i[k] as usize]);
                }
            }
            if wstr::len(kind.0) != 0 {
                wstr::append(kind.0, b" ");
            }
            let mut line = wstr::bytes(kind.0);
            line.extend_from_slice(&wstr::bytes(super::mrecord::string(m)));
            wstr::add_chat_player_line(a, &line);
            let sound = if a != b {
                crate::gamecpp::gameops_direct::sound_object_get(0, &[SOUND_INCOMING_CHAT], &[]) as usize
            } else {
                0
            };
            if sound != 0 {
                md::sound_play(sound);
            }
        }
        EE_NETMSG_WACT_LAST_CHAT => {
            md::scenario_set_last_chat(super::mrecord::string(m));
        }
        EE_NETMSG_WACT_TRIBUTE_TEXT => {
            // "<you tribute> <to> " (viewer 1) or "<from> <tributes you> ", the amounts
            let you = new_str();
            let name = new_str();
            let text = WStr::with_characters(0x400);
            res(&you, if i[1] == 1 { IDS_YOU_TRIBUTE } else { IDS_TRIBUTES_YOU });
            if i[1] == 1 {
                let (you, to) = (wstr::bytes(you.0), wstr::bytes(crate::gamecpp::player_name(b)));
                format_into(text.0, b"%s %s ", &[&you, &to]);
            } else {
                let (from, you) = (wstr::bytes(crate::gamecpp::player_name(a)), wstr::bytes(you.0));
                format_into(text.0, b"%s %s ", &[&from, &you]);
            }
            for k in 0..i[2] {
                let r = ((i[3] >> (8 * k)) & 0xff) as usize;
                // wood's name is carbon's on the carbon maps
                let carbon = crate::gamecpp::records::world(world()).mUsingCarbon;
                res(&name, if r == 3 && carbon { IDS_CARBON } else { RESOURCE_NAMES[r] });
                // PlatIToA's decimal digits
                wstr::append(text.0, (i[4 + r - 2] as u32).to_string().as_bytes());
                wstr::append(text.0, b" ");
                wstr::append(text.0, &wstr::bytes(name.0));
                wstr::append(text.0, b" ");
            }
            wstr::add_chat_player_line(a, &wstr::bytes(text.0));
        }
        EE_NETMSG_WACT_RESIGN_TEXT => {
            // "<name> has resigned" for the others
            let text = new_str();
            let format = new_str();
            res(&format, IDS_PLAYER_HAS_RESIGNED_FROM_GAME);
            format_s(text.0, format.0, crate::gamecpp::player_name(a));
            chat_game_line(text.0);
        }
        EE_NETMSG_WACT_FLUSH => {
            crate::physics::ee_physics_flush_world(super::globals::get!(gPhysics));
        }
        _ => {}
    }
}

/// EE_NETMSG_OP_CHAT_TEXT: text `i0` of the chat table posted as kind `i1` (when `i2`, only a non-empty one).
pub fn ee_gamecpp_msg_chat_text(text: i64, kind: i64, nonempty: i64) {
    let s = new_str();
    wstr::resource(s.0, NET_MSG_TEXTS[text as usize]);
    if nonempty == 0 || wstr::len(s.0) > 0 {
        chat(s.0, kind);
    }
}

/// EE_NETMSG_OP_SOUND: sound `index` of the host's table played, if it is loaded.
pub fn ee_gamecpp_msg_sound(index: i64) {
    let sound = crate::gamecpp::gameops_direct::sound_object_get(0, &[SOUNDS[index as usize]], &[]) as usize;
    if sound != 0 {
        md::sound_play(sound);
    }
}

/// EE_NETMSG_OP_SELECT_LIST: the ids added to and removed from (0), added to (1) or made (2) the player's selection.
///
/// # Safety
/// `ids` points to `count` ids.
pub unsafe fn ee_gamecpp_msg_select_list(pl: *mut c_void, how: i64, ids: *const i32, count: i64) {
    // the ids as the player's std::vector<long> held them
    // SAFETY: the caller's `count` ids
    let list: Vec<i32> =
        unsafe { std::slice::from_raw_parts(ids, count as usize) }.iter().map(|&id| id as i32).collect();
    // AddAndRemoveUnitsFromSelectedGroup, AddUnitsToSelectedGroup, SelectUnits
    let op = match how {
        0 => 5,
        1 => 4,
        _ => 6,
    };
    ee_units_selection(pl, op, core::ptr::null_mut(), 0, &list, false, false);
}

/// EE_NETMSG_OP_SELECT: one unit removed from (0), added to (1) or made (2) the selection, or none selected.
pub fn ee_gamecpp_msg_select(pl: *mut c_void, how: i64, id: i64) {
    let pl = pl as P;
    // RemoveUnitFromSelectedGroup's long id, AddUnitToSelectedGroup's and SelectUnit's unsigned long
    match how {
        0 => select(pl, 8, id as i32 as i64, false, false),
        1 => select(pl, 3, id as u32 as i64, true, false),
        2 => select(pl, 2, id as u32 as i64, true, true),
        _ => unselect_all(pl),
    }
}

/// EEPlayer's one-unit selection members by id (ee_sim group_host.rs `ee_units_selection`).
fn select(pl: P, op: i32, id: i64, flag: bool, flag2: bool) {
    ee_units_selection(pl as *mut c_void, op, core::ptr::null_mut(), id, &[], flag, flag2);
}

/// EEPlayer::SetGameResult.
fn set_game_result(pl: P, state: i64) {
    // SAFETY: the live player
    ee_units_player_rest(pl as *mut c_void, EE_UNITS_PLAYER_REST_SET_GAME_RESULT, 0, state as i32 as i64, 0);
}

/// The player's member `what` with one argument (EEPlayer's one-call members over ee_sim player_body.rs).
///
/// # Safety
/// `pl` is a live player.
unsafe fn player_body(pl: P, what: u32, a: u64) {
    ee_units_player_body(pl as *mut c_void, what, a, 0, 0, 0.0);
}

/// EEPlayer::UnselectAllUnits.
fn unselect_all(pl: P) {
    // SAFETY: the live player
    unsafe { player_body(pl, EE_UNITS_PLAYER_DO_UNSELECT_ALL, 0) };
}

/// EE_NETMSG_OP_RESOURCE: a resource added (0), taken (1), traded (2) or a tribute recorded.
pub fn ee_gamecpp_msg_resource(pl: *mut c_void, how: i64, r: i64, amount: i64, from: i64) {
    let pl = pl as P;
    match how {
        0 => {
            // SAFETY: a live player
            ee_sim::units::player_kind::ee_units_player_add_resource(pl as *mut c_void, r as i32, amount as i32);
        }
        1 => {
            // SAFETY: a live player
            ee_sim::units::player_kind::ee_units_player_take_resource(pl as *mut c_void, r as i32, amount as i32);
        }
        2 => {
            let trade = &mut psaved(pl).mResourceTrade[(r - 2) as usize];
            *trade = trade.wrapping_add(amount as i32);
        }
        _ => {
            md::add_tribute(pl, from as i32, r as i32, amount as i32);
        }
    }
}

/// EE_NETMSG_OP_DISBAND: the unit's technology refunded at the factor, the disband emitter played and the unit
/// killed.
pub fn ee_gamecpp_msg_disband(pl: *mut c_void, u: *mut c_void, factor: f32) {
    let (pl, u) = (pl as P, u as P);
    let class = ucf(unit_class(u));
    let (technology, unit_type) = (class.mTechnology, class.mUnitType);
    let tech = crate::tech_tree::objects::get(crate::tech_tree::objects::player_tree(pl), technology as i32);
    md::refund_technology(pl, tech, unit_type as i32, factor);
    let effect = crate::gamecpp::gameops_direct::gfx_effect_get(0, &[EFFECT_DISBAND], &[]) as usize;
    crate::gamecpp::gameops_direct::eff_unit(u, &[pa(effect), 0, 1, 0, 0], &[]);
    crate::gamecpp::gameops_direct::un_kill(u, &[0, 0, 0], &[]);
}

/// EE_NETMSG_OP_DELETE_REFUND: a deleted unit's technology refunded at the delete refund factor.
pub fn ee_gamecpp_msg_delete_refund(u: *mut c_void) {
    let u = u as P;
    // u->GetPlayer()->GetTechTree()->Get(u->GetUnitClass()->GetTechnology())
    let owner = crate::gamecpp::gameops_direct::un_player(u, &[], &[]) as usize;
    let tree = crate::tech_tree::objects::player_tree(owner);
    let tech = crate::tech_tree::objects::get(tree, ucf(unit_class(u)).mTechnology as i32);
    if tech != 0 {
        // RefundTechnology(tech, 0x20, gWorldTable.GetFloatValue(kWorldDeleteRefundFactor))
        let factor = ee_data::tables::ee_data_world_entry(
            ee_data::world_constants::EEWorldConstant::kWorldDeleteRefundFactor as u32,
        )
        .mFloatValue;
        md::refund_technology(owner, tech, 0x20, factor);
    }
}

/// EE_NETMSG_OP_UNIT_ACT: a unit's one action (`class` the unit class or player the act names, `u` the unit).
///
/// # Safety
/// `i` points to the host call's integers.
pub unsafe fn ee_gamecpp_msg_unit_act(i: *const i64, a: *mut c_void, u: *mut c_void) {
    let (a, u) = (a as P, u as P);
    // SAFETY: the host's integers
    let i = unsafe { std::slice::from_raw_parts(i, 3) };
    match i[0] {
        EE_NETMSG_ACT_HALT => {
            crate::gamecpp::gameops_direct::cx_clear_goals(u, &[0], &[]);
            crate::gamecpp::gameops_direct::cx_start_action(u, &[MSG_ACTION_IDLE], &[]);
            crate::gamecpp::gameops_direct::uc_action_changed(unit_class(u), &[pa(u)], &[]);
        }
        EE_NETMSG_ACT_GO_FANATIC => {
            cu(EE_UNITS_CU_DO_GO_FANATIC, u, 0);
        }
        EE_NETMSG_ACT_JIT => {
            cu(EE_UNITS_CU_DO_TOGGLE_JIT, u, 0);
            cu(EE_UNITS_CU_DO_UPDATE_JIT, u, 0);
        }
        EE_NETMSG_ACT_JIT_TOGGLE => {
            cu(EE_UNITS_CU_DO_TOGGLE_JIT, u, 0);
        }
        EE_NETMSG_ACT_REMOVE_RESEARCH => {
            cu(EE_UNITS_CU_DO_REMOVE_RESEARCH, u, i[1] as i32 as i64);
        }
        EE_NETMSG_ACT_LOCK_GATE => {
            // a gate built as one piece (scenario Create effect) has no second or fourth part
            let gate = gate_class(unit_class(u));
            cf(u).mIsLocked = i[1] != 0;
            let part = gate_part(ee_sim::units::uc_rest::EE_UNITS_UC_DO_R_SECOND_PART, gate, u);
            if part != 0 {
                cf(part).mIsLocked = i[1] != 0;
            }
            let part = gate_part(ee_sim::units::uc_rest::EE_UNITS_UC_DO_R_FOURTH_PART, gate, u);
            if part != 0 {
                cf(part).mIsLocked = i[1] != 0;
            }
        }
        EE_NETMSG_ACT_RALLY_TIME => {
            if h(O::FxQueueGoalCount, u, &[i[1]]) > 0 {
                queue_add_time(u, i[1], 60000);
            }
        }
        EE_NETMSG_ACT_BEHAVIOR => {
            // EEUnitBehavior::sTable[i1]
            let behavior = ee_sim::world::unit_fields::behavior_id_from_index(i[1] as usize);
            if cf(u).mBehavior != behavior {
                cf(u).mBehavior = behavior;
            }
        }
        EE_NETMSG_ACT_REPLANT => {
            units_sys::ee_units_uc_call(
                ee_sim::units::uc_create::EE_UNITS_UC_DO_REPLANT_FARM,
                [unit_class(u) as u64, u as u64, a as u64],
                [0, 0],
                None,
                None,
            );
        }
        EE_NETMSG_ACT_HOME_BASE => {
            cu(EE_UNITS_CU_DO_SET_HOME_BASE, u, pa(a));
        }
        EE_NETMSG_ACT_LAND => {
            crate::gamecpp::gameops_direct::cx_set_flight_time(u, &[0], &[]);
        }
        EE_NETMSG_ACT_SCRAMBLE => {
            // `EEUGRust::NewLocation(GE2DPoint(i1, i2), false, false, false, 0.0f, false, false)`
            let goal = ee_sim::units::goal_calls::ee_units_goal_new_location(
                false,
                i[1] as i32 as f32,
                i[2] as i32 as f32,
                0.0,
                false,
                false,
                0.0,
                false,
                0,
            ) as P;
            // SAFETY: the live unit (EEComplexUnit::ClearAllGoalQueues)
            ee_sim::units::cu_small::game::ee_units_cu_small(
                EE_UNITS_CU_S_DO_CLEAR_ALL_GOAL_QUEUES,
                u as *mut c_void,
                std::ptr::null_mut(),
                0,
            );
            ee_sim::units::goals::ee_units_unit_queue_goal(u as u64, goal as u64, 0);
            ee_sim::units::goals::ee_units_unit_queue_goal(u as u64, goal_clone(goal as u64), 1);
            queue_add_time(u, 1, 1000);
        }
        EE_NETMSG_ACT_PACK => {
            let new = replace_unit(u, i[1], a);
            cf(new).mIsPacked = true;
        }
        EE_NETMSG_ACT_UNPACK => {
            let new = replace_unit(u, i[1], a);
            let (x, y) = (rts(u).mTileX, rts(u).mTileY);
            // EEPlaceUnit(new, its class, player i2, the tile, true)
            ee_sim::units::uu_ffi::ee_units_uu_step_aside(
                new as u64,
                unit_class(new) as u64,
                i[2] as u64,
                x as i32,
                y as i32,
                1,
            );
            cf(new).mIsPacked = false;
        }
        EE_NETMSG_ACT_SPHERE => {
            // grown or shrunk by 0.05, the inner (mode 9) or the outer (10)
            let class = ucf(unit_class(u));
            let step = if i[2] != 0 { 0.05f32 } else { -0.05f32 };
            if i[1] == 9 {
                class.mInnerCollisionSphere += step;
            } else {
                class.mOuterCollisionSphere += step;
            }
            let inner = class.mInnerCollisionSphere;
            cf(u).mCollisionRadius = inner;
        }
        EE_NETMSG_ACT_RADIUS => {
            cf(u).mCollisionRadius = ucf(unit_class(a)).mInnerCollisionSphere;
        }
        _ => {}
    }
}

/// EE_NETMSG_OP_PLAYER_ACT: a player's one action.
///
/// # Safety
/// `i` points to the host call's integers.
pub unsafe fn ee_gamecpp_msg_player_act(i: *const i64, pl: *mut c_void) {
    let pl = pl as P;
    // SAFETY: the host's integers
    let i = unsafe { std::slice::from_raw_parts(i, 3) };
    match i[0] {
        EE_NETMSG_PACT_SHIFT_MODE => {
            pfields(pl).mShiftMode = i[1] != 0;
            if pl == current() {
                super::records::g_mouse_rts().mShiftMode = i[1] != 0;
            }
        }
        EE_NETMSG_PACT_SEES_ALL => {
            prts(pl).mSeesAll = !prts(pl).mSeesAll;
            if pl == current() {
                super::minimap::ee_gamecpp_minimap_redraw(super::globals::get!(gMiniMap));
            }
        }
        EE_NETMSG_PACT_INCREMENT_EPIC => {
            // pl->mTechnologies->Walk(AdvanceEpoch)
            crate::tech_tree::objects::tree_walk(
                crate::tech_tree::objects::player_tree(pl),
                ee_sim::tech::nodes::EeTechTreeOp::AdvanceEpoch,
                0,
                0,
            );
        }
        EE_NETMSG_PACT_JIT | EE_NETMSG_PACT_UPDATE_JIT => {
            // (JIT falls through)
            if i[0] == EE_NETMSG_PACT_JIT {
                pfields(pl).mJITManufacturing = !pfields(pl).mJITManufacturing;
            }
            if pl == current() {
                md::ui_update_jit();
            }
        }
        EE_NETMSG_PACT_CHEAT => {
            let cheats = super::cheats::game_cheats();
            // SAFETY: the game's cheats
            unsafe {
                super::cheats::ee_gamecpp_cheats_apply(cheats, i[1] as i32, prts(pl).mPlayerID as i32, i[2] as i32)
            };
        }
        EE_NETMSG_PACT_CHAT_TYPE => psaved(pl).mChatType = i[1] as u32,
        EE_NETMSG_PACT_SEND_CHAT => psaved(pl).mSendChatMessage[i[1] as usize] = i[2] != 0,
        EE_NETMSG_PACT_REPORT => {
            // SAFETY: the live player (`mSavedGroups.Set(0x14, ..)`, `Set(0x15, ..)`)
            {
                ee_sim::units::player_stats::player_record(pl as u64, 0, 0x14, i[1]);
                ee_sim::units::player_stats::player_record(pl as u64, 0, 0x15, i[2]);
            }
        }
        EE_NETMSG_PACT_CLEAR_SAVED => {
            // SAFETY: the live player (EEPlayer::ClearSavedGroup)
            unsafe { player_body(pl, EE_UNITS_PLAYER_DO_CLEAR_SAVED_GROUP, i[1] as u8 as u64) };
        }
        EE_NETMSG_PACT_ASSIGN_SAVED => {
            group_with(md::saved_group(pl, i[1]), 3, crate::gamecpp::pobj(pl).mActiveGroup.raw());
        }
        EE_NETMSG_PACT_ACKNOWLEDGE => {
            ee_units_selection(pl as *mut c_void, 9, i[1] as P as *mut c_void, 0, &[], false, false);
        }
        EE_NETMSG_PACT_LOCK_CIV => psaved(pl).mCivilizationLocked = true,
        EE_NETMSG_PACT_REMOVE => {
            super::world::ee_gamecpp_world_remove_player(world() as *mut c_void, false, prts(pl).mPlayerID);
            set_game_result(pl, 2);
        }
        EE_NETMSG_PACT_REMOVE_IMPROVEMENT => {
            let queued =
                md::player_econ(pl, EE_UNITS_ECON_COUNT_QUEUED, 0, i[1] as i32 as i64, i[2] as i32 as i64, 0, 0.0, 0)
                    as i32
                    != 0;
            md::player_econ(
                pl,
                EE_UNITS_ECON_REMOVE_QUEUED,
                0,
                i[1] as i32 as i64,
                i[2] as i32 as i64,
                queued as i64,
                0.0,
                0,
            );
        }
        EE_NETMSG_PACT_UPDATE_HELP => {
            let index = crate::gamecpp::records::world(world()).mCurrentPlayer as i64;
            if prts(world_player(index)).mPlayerID == prts(pl).mPlayerID {
                md::main_form_update_help();
            }
        }
        EE_NETMSG_PACT_PATROL_GROUP => {
            let unit = crate::gamecpp::gameops_direct::un_cast_complex(
                crate::gamecpp::gameops_direct::world_unit(0, &[i[1]], &[]) as usize,
                &[],
                &[],
            ) as usize;
            if unit != 0 {
                // SAFETY: the live unit's patrol group and the player (EEPPatrolGroup's select)
                ee_sim::units::patrol_group::ee_units_pg_select(patrol_group(unit) as *mut _, pl as *mut c_void, true);
            }
        }
        _ => {}
    }
}

/// `gCommunications`' fast-selection id and its 16 last ids (the server's or the client's plain tail).
fn fast_selection(server: bool) -> (*mut u8, *mut u8) {
    let comms = super::globals::get!(gCommunications) as P;
    if server {
        with_server_tail(comms, |t| (&raw mut t.mFastSelectionID, t.mFastSelection.as_mut_ptr()))
    } else {
        with_client_tail(comms, |t| (&raw mut t.mFastSelectionID, t.mFastSelection.as_mut_ptr()))
    }
}

/// The host's server's plain tail (`gCommunications`).
fn with_host_tail<R>(f: impl FnOnce(&mut super::session_objs::EeGamecppServerTail) -> R) -> R {
    with_server_tail(super::globals::get!(gCommunications) as P, f)
}

/// EE_NETMSG_OP_SELECTION: the communications object's fast-selection state (the server's or the client's).
///
/// # Safety
/// `i` points to the host call's integers.
pub unsafe fn ee_gamecpp_msg_selection(i: *const i64, pl: *mut c_void) -> i64 {
    let pl = pl as P;
    // SAFETY: the host's integers
    let i = unsafe { std::slice::from_raw_parts(i, 2) };
    let server = crate::gamecpp::net::global().is_server();
    match i[0] {
        EE_NETMSG_SEL_LOCK => {
            if i[1] != 0 {
                md::fast_selection_lock(server, true);
            } else {
                md::fast_selection_lock(server, false);
            }
        }
        EE_NETMSG_SEL_MARK_LOCAL => {
            crate::gamecpp::records::world(world()).mExecutingLocalSelection = i[1] != 0;
        }
        EE_NETMSG_SEL_CURRENT_ID => return unsafe { *fast_selection(server).0 } as i64,
        EE_NETMSG_SEL_LAST_ID => {
            let ids = fast_selection(server).1;
            // SAFETY: the communications object's 16 last ids
            return unsafe { *ids.add(prts(pl).mPlayerID as u8 as usize) } as i64;
        }
        EE_NETMSG_SEL_SET_LAST_ID => {
            let ids = fast_selection(server).1;
            // SAFETY: as above
            unsafe { *ids.add(prts(pl).mPlayerID as u8 as usize) = i[1] as u8 };
        }
        EE_NETMSG_SEL_COPY => {
            group_with(selected_group(pl), 2, crate::gamecpp::pobj(pl).mActiveGroup.raw());
            // SAFETY: the live player (EEPlayer::SetSelectedViewedUnit(mViewedUnit))
            unsafe { player_body(pl, EE_UNITS_PLAYER_DO_SET_SELECTED_VIEWED, viewed_unit(pl)) };
        }
        EE_NETMSG_SEL_RESET => {
            unselect_all(pl);
            group_with(selected_group(pl), 2, crate::gamecpp::pobj(pl).mActiveGroup.raw());
        }
        EE_NETMSG_SEL_JIT_OFF => {
            if pfields(pl).mJITManufacturing {
                pfields(pl).mJITManufacturing = false;
                if pl == current() {
                    md::ui_update_jit();
                }
            }
        }
        _ => {}
    }
    0
}

/// EE_NETMSG_OP_CAN_PLACE: whether the player can place the unit type at the tile (none off the map).
pub fn ee_gamecpp_msg_can_place(pl: *mut c_void, unit_type: i64, x: i64, y: i64, tx: i64, ty: i64) -> bool {
    let location = Ge3DPoint::new(x as f32, y as f32, 0.0);
    if crate::gamecpp::gameops_direct::map_tile(0, &[tx, ty], &[]) as usize != 0 {
        // EECanPlace(player, type, location, x, y, false, 0)
        let free_camera = super::globals::get!(gFreeCamera);
        ee_sim::units::uu_adapt::ee_units_uu_can_place_at(
            free_camera,
            pl as u64,
            unit_type as i32,
            [location.x, location.y, location.z],
            tx as i32,
            ty as i32,
            false,
            0,
        )
    } else {
        false
    }
}

/// EESendGroupCommand: the local command markers of a group order (move 0xb8, attack 0xb9, target 0xba, unload
/// 0xbb) shown on the goal the units just queued, else on the first unit whose last goal fits.
pub fn ee_gamecpp_msg_group_command(
    group: *mut c_void,
    target: *mut c_void,
    player_id: u32,
    command: i32,
    goal_queue: i32,
) {
    let (group, target) = (group as P, target as P);
    let mut location = Ge3DPoint::default();
    let mut ground = Ge3DPoint::default();
    let mut index = goal_queue as u32;
    let mut formation = md::group_formation_type(group);
    let mut best_time: u32 = 0;
    let mut markers: i32 = 0;
    let mut done = false;
    let mut handle: u32 = 0;
    if super::net::global().get(EeNetCommsField::IsGamePaused) != 0 {
        return;
    }
    let attack_effect = crate::gamecpp::gameops_direct::gfx_effect_get(0, &[EFFECT_ATTACK], &[]) as usize;
    let move_effect = crate::gamecpp::gameops_direct::gfx_effect_get(0, &[EFFECT_MOVE], &[]) as usize;
    let target_effect = crate::gamecpp::gameops_direct::gfx_effect_get(0, &[EFFECT_TARGET], &[]) as usize;
    let count = || group_len(group);
    let fraction = count() as f32 * 0.05f32;
    let mut rounded = ee_base::math::um::lrintf(fraction) as i32;
    if (rounded as f32) < fraction {
        rounded += 1;
    }
    let step = if rounded == 0 { 1 } else { rounded };
    if (1..=5).contains(&formation) {
        formation = 1;
    }
    let local = |handle: u32| {
        let e = crate::gamecpp::gameops_direct::eff_get(0, &[handle as i64], &[]) as usize;
        set_local(e, player_id as i32);
    };
    let last_goal = |u: P, q: u32| -> P {
        if (q as i64) < crate::gamecpp::gameops_direct::cx_num_goal_queues(u, &[], &[])
            && h(O::FxQueueGoalCount, u, &[q as i64]) != 0
        {
            md::queue_back(u, q as i64)
        } else {
            0
        }
    };
    let mut i: u32 = 0;
    while i < count() {
        let unit = group_unit(group, i as i32);
        let slot = cf(unit).mFormationSlot;
        if (formation != 0 || !(slot < 15))
            && (formation != 1 || !(slot < 20))
            && ((formation != 6 && formation != 7) || i % step as u32 != 0)
        {
            i += 1;
            continue;
        }
        let class = ucf(unit_class(unit));
        if class.mAIKind == AI_KIND_AIRCRAFT_CARRIER
            || class.mAIKind == AI_KIND_SPACE_CARRIER
            || class.mUnitType == UNIT_TYPE_AIRPORT
        {
            let mut j: u32 = 0;
            while (j as i64) < crate::gamecpp::gameops_direct::cx_num_goal_queues(unit, &[], &[]) {
                if h(O::FxQueueGoalCount, unit, &[j as i64]) == 0 {
                    j += 1;
                    continue;
                }
                let queued = md::queue_back(unit, j as i64);
                if queued != 0 && best_time <= md::goal_creation_time(queued) {
                    best_time = md::goal_creation_time(queued);
                    index = j;
                }
                j += 1;
            }
        } else {
            index = goal_queue as u32;
        }
        let goal = last_goal(unit, index);
        if goal == 0 {
            done = true;
            i += 1;
            continue;
        }
        if command == 0xb8 && md::goal_has_location(goal) {
            h(O::FxGoalLocation, goal, &[ptr(&mut location)]);
            if crate::gamecpp::gameops_direct::map_tile(0, &[location.x as i32 as i64, location.y as i32 as i64], &[])
                as usize
                != 0
            {
                ground = super::map::world_ground_point(&location);
                crate::gamecpp::gameops_direct::uc_ground_location(unit_class(unit), &[ptr(&mut ground)], &[]);
                if ground.z < 0.0 {
                    ground.z = 0.0;
                }
                crate::gamecpp::gameops_direct::eff_at(
                    unit,
                    &[cptr(&ground), pa(move_effect), ptr(&mut handle), index as i64],
                    &[],
                );
                local(handle);
                done = true;
            }
            i += 1;
            continue;
        }
        if command == 0xb9 {
            if md::goal_is(goal, GK::kGoalAttackUnit) {
                break;
            }
            if md::goal_is(goal, GK::kGoalAttackGround) {
                h(O::FxGoalLocation, goal, &[ptr(&mut ground)]);
                crate::gamecpp::gameops_direct::eff_at(
                    0,
                    &[cptr(&ground), pa(attack_effect), ptr(&mut handle), index as i64],
                    &[],
                );
                local(handle);
                return;
            }
        }
        if command == 0xbb {
            h(O::FxGoalLocation, goal, &[ptr(&mut ground)]);
            if (ee_sim::units::goal_obj::goal_kind_at(goal) as i64) == MSG_GOAL_UNLOAD_TRANSPORT {
                let unload = if md::goal_is(goal, GK::kGoalUnloadTransport) { goal } else { 0 };
                if unload != 0 {
                    let transport = unload_transport(unload);
                    if transport != 0 && ucf(unit_class(transport)).mCategory == UNIT_CATEGORY_FORTRESS {
                        crate::gamecpp::gameops_direct::un_position(unload_transport(unload), &[ptr(&mut ground)], &[]);
                    }
                }
            }
            crate::gamecpp::gameops_direct::eff_at(
                unit,
                &[cptr(&ground), pa(move_effect), ptr(&mut handle), index as i64],
                &[],
            );
            let e = crate::gamecpp::gameops_direct::eff_get(0, &[handle as i64], &[]) as usize;
            markers += 1;
            set_local(e, player_id as i32);
            done = true;
            if markers == 10 {
                return;
            }
            i += 1;
            continue;
        }
        if target != 0 {
            if md::goal_is(goal, GK::kGoalBuildRepair)
                || md::goal_is(goal, GK::kGoalGather)
                || md::goal_is(goal, GK::kGoalLoadGarrison)
            {
                break;
            }
            crate::gamecpp::gameops_direct::eff_unit(
                target,
                &[pa(target_effect), ptr(&mut handle), 0, 0, index as i64],
                &[],
            );
        } else {
            h(O::FxGoalLocation, goal, &[ptr(&mut ground)]);
            crate::gamecpp::gameops_direct::eff_at(
                0,
                &[cptr(&ground), pa(target_effect), ptr(&mut handle), index as i64],
                &[],
            );
        }
        local(handle);
        done = true;
        break;
    }
    if done {
        return;
    }
    let mut i: u32 = 0;
    while i < count() {
        let unit = group_unit(group, i as i32);
        if !((index as i64) < crate::gamecpp::gameops_direct::cx_num_goal_queues(unit, &[], &[])) {
            i += 1;
            continue;
        }
        let goal =
            if h(O::FxQueueGoalCount, unit, &[index as i64]) > 0 { md::queue_back(unit, index as i64) } else { 0 };
        if goal == 0
            || command == 0xb8
            || ((command != 0xb9 || !md::goal_has_location(goal)) && (command != 0xba || !md::goal_has_location(goal)))
        {
            i += 1;
            continue;
        }
        h(O::FxGoalLocation, goal, &[ptr(&mut location)]);
        ground = super::map::world_ground_point(&location);
        crate::gamecpp::gameops_direct::uc_ground_location(unit_class(unit), &[ptr(&mut ground)], &[]);
        crate::gamecpp::gameops_direct::eff_at(
            unit,
            &[cptr(&ground), pa(move_effect), ptr(&mut handle), index as i64],
            &[],
        );
        local(handle);
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tribute_names_and_sounds_are_the_tables() {
        assert_eq!(RESOURCE_NAMES[2..].len(), 5);
        assert_eq!(SOUNDS, [0x3a8, 0xe]);
        assert_eq!(EFFECT_MOVE + 1, EFFECT_ATTACK);
        assert_eq!(EFFECT_ATTACK + 1, EFFECT_TARGET);
    }
}
