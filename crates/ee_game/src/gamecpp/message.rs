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
use ee_sim::units::player_lists::{player_list, PlayerList};
use ee_sim::world::player_fields::{EeUnitsPlayerFields, EeUnitsPlayerSaved, EeUnitsRtsPlayerFields};
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields};

use super::msg_direct as md;
use super::session_objs::{with_client_tail, with_server_tail};
use super::wstr::{self, WStr};
use super::{cptr, pa, ptr, P};
use ee_net::net::ffi_comms::EeNetCommsField;
use ee_net::net::ffi_server::EeNetSvSet;
use ee_sim::unit_ids::EEUnitGoalKind as GK;

use super::records::UnitKey;
use ee_sim::units::group_obj::EeUnitsGroup;
use ee_sim::units::{group_host as gh, group_obj, selection};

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
fn message_sound_id(sound: MessageSound) -> i64 {
    match sound {
        MessageSound::ClockTick => 0x3a8,
        MessageSound::CashRegister => 0xe,
    }
}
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

pub(crate) fn group(g: P) -> *mut EeUnitsGroup {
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

/// Selection and viewed unit are read together before copying the group.
fn selected_group_and_viewed(pl: P) -> (P, u64) {
    ee_sim::units::player::with_player(pl as u64, |p| {
        (p.objects.mSelectedGroup.raw() as P, p.objects.mViewedUnit.raw() as u64)
    })
    .unwrap_or_default()
}

pub(crate) fn selected_group(pl: P) -> P {
    selected_group_and_viewed(pl).0
}

/// A unit's `mUnitID` (`u` a live unit), read from the `Units` arena (the game actions' host's).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn unit_id(u: P) -> u32 {
    crate::gamecpp::records::try_with_unit(u, |v| v.rts.mUnitID as u32).unwrap_or(0)
}

/// Validate both identities and the cargo link in one arena read. Copy just the
/// two handles needed by the unload action, which can re-enter the simulation.
fn unload_pair(units: &ee_sim::world::unit::Units, transport: P, cargo: P) -> Option<(P, P)> {
    let carrier = units.get_by_handle(transport as u64)?;
    if carrier.unit.mHitPoints <= 0 {
        return None;
    }
    let transport_id = carrier.unit.mComplexUnit?;
    let hold = &units.get(transport_id)?.complex;
    if hold.mIsDisabled {
        return None;
    }
    let cargo_id = units.get_by_handle(cargo as u64)?.unit.mComplexUnit?;
    if !hold.mCargo.contains(&Some(cargo_id)) {
        return None;
    }
    Some((units.handle_of(transport_id)? as P, units.handle_of(cargo_id)? as P))
}

#[test]
fn unload_requires_a_live_enabled_carrier_and_matching_complex_cargo() {
    use ee_sim::world::unit::{Unit, Units};
    let mut units = Units::new();
    let (carrier_id, carrier) = units.insert(Box::new(Unit::new(true)), false);
    let (cargo_id, cargo) = units.insert(Box::new(Unit::new(true)), false);
    let (carrier, cargo) = (carrier as P, cargo as P);
    units.get_mut(cargo_id).unwrap().unit.mComplexUnit = Some(cargo_id);
    let unit = units.get_mut(carrier_id).unwrap();
    unit.unit.mComplexUnit = Some(carrier_id);
    unit.unit.mHitPoints = 1;
    unit.complex.mCargo = vec![None, Some(carrier_id)];
    assert_eq!(unload_pair(&units, carrier, cargo), None);
    units.get_mut(carrier_id).unwrap().complex.mCargo.push(Some(cargo_id));
    assert_eq!(unload_pair(&units, carrier, cargo), Some((carrier, cargo)));
    units.get_mut(carrier_id).unwrap().complex.mIsDisabled = true;
    assert_eq!(unload_pair(&units, carrier, cargo), None);
    units.get_mut(carrier_id).unwrap().complex.mIsDisabled = false;
    units.get_mut(carrier_id).unwrap().unit.mHitPoints = 0;
    assert_eq!(unload_pair(&units, carrier, cargo), None);
}

/// `EEEffect::SetLocalTo(player)` on effect `e` (an `EEEffect*`: its head's record).
fn set_local(e: P, player: i32) {
    // SAFETY: a live effect (its head, ee_gfx effect_obj.rs)
    let record = super::records::at_head_mut::<ee_render::gfx::effect_obj::EeGfxEffectHead>(e, 0).record;
    super::fx_world::ee_gamecpp_fw_set_local(record, player);
}

// ---- the records

pub(super) fn rts<'a>(u: P) -> &'a mut EeUnitsRtsUnitFields {
    // SAFETY: a live unit's record, used before the next C++ call
    crate::gamecpp::records::un_rts_mut(u)
}

pub(super) fn cf<'a>(cx: P) -> &'a mut EeUnitsComplexUnitFields {
    // SAFETY: as rts
    crate::gamecpp::records::cx(cx)
}

pub(super) fn ucf<'a>(uc: P) -> &'a mut EeUnitsUnitClassFields {
    // SAFETY: as rts
    crate::gamecpp::records::uc_mut(uc)
}

pub(super) fn prts<'a>(pl: P) -> &'a mut EeUnitsRtsPlayerFields {
    // SAFETY: a live player's record, as rts
    crate::gamecpp::records::pl_rts_mut(pl)
}

pub(super) fn psaved<'a>(pl: P) -> &'a mut EeUnitsPlayerSaved {
    // SAFETY: as prts
    crate::gamecpp::records::saved(pl)
}

pub(super) fn pfields<'a>(pl: P) -> &'a mut EeUnitsPlayerFields {
    // SAFETY: as prts
    crate::gamecpp::records::pl_fields_mut(pl)
}

fn get_i32(m: P, index: u32) -> i32 {
    i32::from_le_bytes(super::mrecord::field(m, index))
}
fn get_byte(m: P, index: u32) -> u8 {
    super::mrecord::field::<1>(m, index)[0]
}
fn get_bool(m: P, index: u32) -> bool {
    get_byte(m, index) != 0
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

/// `EEReplaceUnit(unit, player, class)`: the unit replaced by one of `class` for the player.
fn replace_unit(unit: P, player: i64, class: P) -> P {
    ee_sim::units::uu_body::game::replace_for_player(
        ee_sim::units::uu_body::Replacement { unit: unit as u64, class: class as u64, player: player as u32 as i64 },
        super::unit_ai_host::apply_unit_action,
    ) as P
}

/// ee_sim units' exports of private modules, and the C++ formation's.
/// cbindgen:ignore
mod units_sys {}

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
fn format_s(out: P, format: P, arg: &[u8]) {
    format_into(out, &wstr::bytes(format), &[arg]);
}

/// Localized string IDs from EEStringIDs.h.
fn chat_text_id(text: ChatText) -> i64 {
    match text {
        ChatText::RunningOut => 31811,
        ChatText::SelectionExpired => 31812,
        ChatText::MayNotUnpack => 10067,
        ChatText::SetupAll => 7174,
        ChatText::SetupAllies => 7171,
        ChatText::SetupEnemies => 7172,
        ChatText::SetupCustom => 7173,
        ChatText::Observers => 7202,
    }
}

/// A game line in white (`AddChatLogEntry(GEColor(1, 1, 1), "Game", text, the display time * 2, 0)`).
fn chat_game_line(text: P) {
    let name = new_str();
    res(&name, IDS_MSG_GAME);
    wstr::add_chat_game_line(text, name.0);
}

// ---- the Execute bodies the C++ kept (kNetMsgBodies' order; ee_sim netmsg's GameMessage)

/// The sender's selection (and its saved group) given a new formation of the requested type.
fn change_formation(m: P) {
    use ee_sim::units::group_obj::{set_player_formation, FormationOrder};
    set_player_formation(sender(m) as u64, FormationOrder::Network { kind: get_i32(m, 1) as i32, b5c: get_bool(m, 2) });
}

/// A player's civilization (its name and upgrades) validated by the server applied, once only when civilizations
/// are bought; the choice locked for players other than the local one.
fn civ_upgrades_purchased(m: P) {
    let name = new_str();
    let index = get_byte(m, 1) as i64;
    let pl = world_player(index);
    let apply = if md::can_buy_civilization() { !psaved(pl).mCivUpgradesPurchased } else { true };
    if apply {
        // name = m->mString
        wstr::assign(name.0, &super::mrecord::string(m));
        if get_i32(m, 2) != 0 {
            res(&name, get_i32(m, 2) as i64);
        }
        super::pl_civ_set_name(pl, name.0);
        // mCivilization.AddUpgrades(the message's list, index, true) (the list copied, as GetList did)
        let upgrades = civ_upgrades(m);
        crate::civilization::ee_gamecpp_civ_add_upgrades(pl as u64, &upgrades, index as i32, true);
        psaved(pl).mCivUpgradesPurchased = true;
        if pl != current() {
            psaved(pl).mCivilizationChosen = true;
            psaved(pl).mCivilizationLocked = true;
        }
    }
}

/// A message's list as civilization upgrades (`GetList<EECivUpgrade>()`).
fn civ_upgrades(m: P) -> Vec<u32> {
    super::mrecord::with_list(m, |bytes| bytes.as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes).collect())
}

#[cfg(test)]
fn civ_upgrades_requested(_m: P) {
    unreachable!("live civilization request in a message replay")
}

#[cfg(not(test))]
use crate::screens::game_cpp::{Cpp, Ffi};

/// Validate the same immutable message snapshot used for grant or refusal.
#[cfg(not(test))]
pub(crate) fn civ_upgrades_requested(m: P) {
    let index = get_byte(m, 1);
    let mut request = CivRequest {
        index,
        player: world_player(i64::from(index)),
        name: super::mrecord::string(m),
        upgrades: civ_upgrades(m),
    };
    ee_sim::tech::civ_file::request_upgrades(&mut request);
}

#[cfg(not(test))]
struct CivRequest {
    index: u8,
    player: P,
    name: std::sync::Arc<[u8]>,
    upgrades: Vec<u32>,
}

#[cfg(not(test))]
impl ee_sim::tech::civ_file::UpgradeRequest for CivRequest {
    fn can_buy(&mut self) -> bool {
        Ffi.civf_can_buy()
    }
    fn purchased(&mut self) -> bool {
        psaved(self.player).mCivUpgradesPurchased
    }
    fn accepts_custom(&mut self) -> bool {
        Ffi.civf_custom_civs() || Ffi.civf_scenario_game() || Ffi.civf_in_scenario_editor()
    }
    fn details(&self) -> (&[u8], u32, &[u32]) {
        (&self.name, ee_base::plat_core::utf8::char_len(&self.name) as u32, &self.upgrades)
    }
    fn can_afford_all(&mut self) -> bool {
        crate::civilization::ee_gamecpp_civ_can_afford_all(self.player as u64, &self.upgrades)
    }
    fn grant(&mut self, name_id: i32) {
        use super::mrecord::{new_record, EeGamecppMrValue as V};
        let list = V::ids(crate::gamecpp::mrecord::Ids::Upgrades(&self.upgrades));
        let message = new_record(
            ee_sim::message_ids::EEMessageID::kMessageCivUpgradesPurchased as u8,
            &[V::integer(i64::from(self.index)), V::integer(i64::from(name_id)), list, V::string(&self.name)],
        );
        if Ffi.civf_multiplayer() {
            Ffi.civf_send(message);
        } else {
            civ_upgrades_purchased(message);
            Ffi.civf_release(message);
        }
    }

    fn refuse(&mut self) {
        use crate::screens::scratch::WideSlot as S;
        use crate::screens::str_direct::scratch;
        Ffi.civf_strings_clear();
        Ffi.civf_text_clear();
        Ffi.civf_refuse_format();
        let format = super::records::ref_of(scratch(S::kScratchCFFormat)).as_bytes().to_vec();
        let refusal = ee_sim::units::player_objects::CivRefusal::snapshot(self.player as u64, current() as u64);
        let names = [refusal.requester, self.name.to_vec(), refusal.local];
        use crate::screens::editor_selt::{c_format, EeScreensSeltArg};
        let args: Vec<EeScreensSeltArg> = names.iter().map(|n| EeScreensSeltArg::Text(n)).collect();
        let text = c_format(&format, &args);
        super::records::ref_mut(scratch(S::kScratchCFText)).assign_bytes(&text);
        Ffi.civf_chat_type();
        Ffi.civf_chat();
        refusal.random.generate_int(0, 1);
    }
}

/// One cargo unit unloaded from a living, enabled transport at once; if that fails, the transport class's
/// unload-failed event posted to its owner.
fn immediate_cargo_unload(owner: &dyn ee_sim::world::game_hooks::GameWorld, m: P) {
    let Some(transport) = UnitKey::message(get_i32(m, 1) as u32) else { return };
    let Some(cargo) = UnitKey::message(get_i32(m, 2) as u32) else { return };
    let Some((transport, (carrier, passenger))) = super::records::read_unit_in(owner, transport, |world, unit| {
        let handle = unit.as_handle() as P;
        let cargo = cargo.resolve(world)?.as_handle() as P;
        Some((handle, unload_pair(world.units(), handle, cargo)?))
    }) else {
        return;
    };
    if !ee_sim::units::cu_cargo::unload_cargo_now(
        &mut ee_sim::units::cu_body::game::Game::default(),
        carrier as u64,
        passenger as u64,
    ) {
        let mut text: i32 = 0;
        if ee_sim::units::uc_is::is_transport(unit_class(transport) as u64) {
            text = ee_sim::units::cls_dispatch::unload_failed_text(unit_class(transport) as u64);
        }
        let (x, y) = (rts(transport).mTileX, rts(transport).mTileY);
        let owner = crate::gamecpp::gameops_direct::un_player(transport, &[], &[]) as usize;
        add_event(owner, x as i64, y as i64, 2, owner, text as i64, false);
    }
}

/// With the flag set, the graphics thread restarted and waited for; otherwise paused, the game (or scenario editor)
/// screen shown and the server answered with a load-main-screen response.
fn load_main_screen(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    m: P,
    session: &ee_sim::world::game_hooks::SharedWorld,
) {
    if get_byte(m, 1) != 0 {
        super::globals::graphics_post_resume();
        loop {
            if !crate::rts::graphics::is_paused() {
                break;
            }
            ee_base::plat_core::time::PlatSleep(1);
        }
    } else {
        super::globals::graphics_post_pause();
        let mut started = crate::rts::graphics::is_paused();
        while !started {
            ee_base::plat_core::time::PlatSleep(1);
            started = crate::rts::graphics::is_paused();
        }
        if crate::gamecpp::records::world(world()).mGameScreenActive {
            md::ui_swap_to_main_game();
            super::records::with_main_form(|f| {
                f.mInfoBlinking = false;
                f.mIsButtonBlinking = false;
            });
            md::main_form_set_ui_state(0x11);
        } else {
            md::ui_swap_to_scenario_editor();
        }
        super::camera_host::update(owner, session, 1.0);
        // gCommunications->ProcessLocalUserInput(new EEMRecord(kMessageLoadMainScreenResponse, {the local
        // player's slot, its index}), kSlotServer)
        let response = super::mrecord::new_record(
            ee_sim::message_ids::EEMessageID::kMessageLoadMainScreenResponse as u8,
            &[
                super::mrecord::EeGamecppMrValue::integer(prts(current()).mSlot as i64),
                super::mrecord::EeGamecppMrValue::integer(super::records::g_fields().mCurrentPlayer as i64),
            ],
        );
        super::net::global().local_input(response, MSG_SLOT_SERVER);
    }
}

/// A single-player server's load: the saved game loaded and the response logged; anything else queues the save
/// with the physics thread; the chat log told, and the error box shown if loading failed.
fn load_or_save_game(m: P) {
    let text = new_str();
    let format = new_str();
    let result;
    if get_byte(m, 1) != 0 && crate::gamecpp::net::global().is_server() && !super::cheats::multiplayer_session() {
        res(&format, IDS_LOADING);
        format_s(text.0, format.0, &super::mrecord::string(m));
        chat(text.0, 0);
        result = with_save_names(m, |name, directory| {
            super::persist_save::ee_gamecpp_ps_load_from_directory(name, true, get_bool(m, 2), directory, true)
        }) as i64;
        let response = super::mrecord::new_record(
            ee_sim::message_ids::EEMessageID::kMessageLoadOrSaveGameResponse as u8,
            &[super::mrecord::EeGamecppMrValue::integer(get_i32(m, 3) as i64)],
        );
        crate::lle::nemsg::set_originating_slot(response, prts(current()).mSlot);
        ee_net::net::ffi_server::ee_net_sv_log_response(super::net::global().server, response);
    } else {
        crate::physics::ee_physics_queue_message(super::globals::get!(gPhysics), m);
        res(&format, IDS_SAVING_GAME_AS);
        format_s(text.0, format.0, &super::mrecord::string(m));
        chat(text.0, 0);
        result = 0;
    }
    if result != 0 {
        md::ui_show_load_save_error();
    }
}

/// The sender's cheat unit class changed: the old class's data unloaded for every player and the new one preloaded.
fn load_unit_data(m: P, shared: &ee_sim::world::game_hooks::SharedWorld) {
    let pl = sender(m);
    let class = get_i32(m, 1) as u32;
    if pfields(pl).mHackUnitClass != class {
        let preload = |load: bool, hack: u32| {
            if crate::tech_tree::objects::class_at(i64::from(hack)) == 0 {
                return;
            }
            let players = super::records::PublishedWorld::capture();
            for i in 1..players.count {
                shared.preload.post_media(
                    ee_sim::world::preload::MediaPost::class(load),
                    prts(players.at(i64::from(i))).mPlayerID as i32,
                    hack as i32,
                );
            }
        };
        preload(false, pfields(pl).mHackUnitClass);
        pfields(pl).mHackUnitClass = class;
        preload(true, class);
    }
}

/// After a host migration, a player moved to its new slot; one left without a slot announced as dropped and (unless
/// observing) removed as defeated; the local client told a new host is set.
fn migration_slot_info(m: P) {
    let text = new_str();
    let format = new_str();
    let index = get_byte(m, 1) as i64;
    if get_byte(m, 2) == MSG_SLOT_NONE {
        let slot = prts(world_player(index)).mSlot;
        if slot != MSG_SLOT_NONE && slot != MSG_SLOT_SERVER {
            res(&format, IDS_PLAYER_HAS_DROPPED_OUT_OF_GAME);
            format_into(text.0, &wstr::bytes(format.0), &[&crate::gamecpp::player_name(world_player(index))]);
            chat(text.0, 1);
        }
        if !prts(world_player(index)).mObserverMode {
            super::world::ee_gamecpp_world_remove_player(world() as *mut c_void, false, index as u32);
            set_game_result(world_player(index), 2);
        }
    }
    prts(world_player(index)).mSlot = get_byte(m, 2);
    if index as u32 == prts(current()).mPlayerID && super::net::global().is_client() {
        res(&text, IDS_NEW_HOST_ESTABLISHED);
        chat(text.0, 0);
    }
}

/// Extend the owned goal queue at the current simulation time.
fn queue_add_time(cx: P, i: i64, ms: i32) {
    use ee_sim::units::goals::{change_timer, TimerUpdate};
    assert!(change_timer(cx as u64, i as usize, TimerUpdate::Extend { delay: ms }), "live goal queue");
}

/// An unload goal's `GetUnloadTransport()`.
fn unload_transport(goal: P) -> P {
    ee_sim::units::goal_calls::unload_transport(goal as u64) as P
}

/// Borrow the requested file name and the fixed saved-game directory for the duration of the request.
fn with_save_names(m: P, f: impl FnOnce(&[u8], &[u8]) -> i32) -> i32 {
    f(&super::mrecord::string(m), b"data\\Saved Games\\")
}

/// `pl->mEvents.AddEvent(U2DPoint<long>(x, y), kind, from, text, force)`.
fn add_event(pl: P, x: i64, y: i64, kind: i32, from: P, text: i64, force: bool) {
    // SAFETY: live players, on the simulation thread
    ee_sim::units::player_events::player_add(pl as u64, (x as i32, y as i32), kind, from as u64, text as i32, force);
}

/// The sender's saved group selected; for the local player the command panel reset, the camera centred on it when
/// asked and its selection sound played.
fn saved_group_select(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    m: P,
    shared: &ee_sim::world::game_hooks::SharedWorld,
) {
    use ee_sim::units::group_obj::GroupHost;
    let mut location = Ge3DPoint::default();
    let pl = sender(m);
    let form = crate::screens::ui_objects::main_game_form() as usize;
    let main_group = crate::screens::main_form_fields::main_group_key(form);
    let slot = i64::from(crate::lle::nemsg::originating_slot(m));
    let local_slot = prts(current()).mSlot as i64;
    let mut groups = gh::GameGroups::for_owner(owner);
    group_obj::select_saved_group(
        &mut groups,
        group(pobj(pl).mActiveGroup.raw()),
        group(md::saved_group(pl, get_byte(m, 1) as i64)),
        true,
    );
    if slot == local_slot && groups.inspect(|world, _| world.executing_local_selection) {
        ee_render::gfx::input_views::set_mouse_pointer(0);
        md::game_ui_show_commands(main_group);
        md::main_group_reset(main_group);
        md::main_form_set_ui_state(0);
        super::records::with_main_form(|f| {
            f.mIsCursorLocked = false;
        });
        let unit = group_unit(selected_group(pl), 0);
        if unit != 0 {
            if get_bool(m, 2) {
                crate::gamecpp::gameops_direct::un_position(unit, &[ptr(&mut location)], &[]);
                let mut camera = super::camera_io::CameraIoHost::new(owner, &shared.camera);
                camera.set_changed();
                camera.set_location(location, false, true);
                super::minimap::ee_gamecpp_minimap_refresh();
                shared.camera.set_following(false);
            }
            // The UI and camera callbacks may have changed the selection.
            ee_sim::units::upgrade_media::GroupCue::SavedSelection(unit as u64).play(pl as u64);
        }
    }
}

/// A flare shown at the tile to the sender and each ally, and each ally told it received one.
fn send_flare(m: P) {
    let pl = sender(m);
    let allies = player_list(pl as u64, PlayerList::Allies);
    let (x, y) = (get_i32(m, 1) as i64, get_i32(m, 2) as i64);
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
        get_i32(m, 1) as i32,
        get_i32(m, 2) as i32,
    );
    res(&ally, IDS_HOSTILE);
    res(&enemy, IDS_FRIENDLY);
    res(&is_now, IDS_CHANGES_DIPLOMATIC_STANCE_TO);
    let stance = if get_i32(m, 2) == 0 { enemy.0 } else { ally.0 };
    let (name, is_now, stance) = (crate::gamecpp::player_name(pl), wstr::bytes(is_now.0), wstr::bytes(stance));
    format_into(text.0, b"%s %s %s", &[&name, &is_now, &stance]);
    wstr::add_chat_player_line(pl, &wstr::bytes(text.0));
}

/// Seed the game that received the record, including the local interface
/// when it still belongs to this session. Zero is a valid protocol seed.
fn apply_start_seed(
    shared: &ee_sim::world::game_hooks::SharedWorld,
    ui: Option<&crate::screens::ui_objects::EeScreensUserInterfaceFields>,
    seed: u32,
) {
    shared.random.set_seed(seed);
    if let Some(ui) = ui.filter(|ui| std::ptr::eq(ui.session.as_ref(), shared)) {
        ui.set_seed(seed);
    }
}

/// The loading started: the random generator seeded, the human player count and the multiplayer flag set (members:
/// the humans, the seed). Out of line: the legacy harness's seed pin breaks at its entry and writes the seed into the
/// record (tools/harness/game_session.py SEED_SYMBOL).
#[inline(never)]
pub fn msg_start_loading(m: P, shared: &ee_sim::world::game_hooks::SharedWorld) {
    if ee_base::plat_core::sim::gPlatSimSeedSet.get() != 0 {
        // TEST ONLY: the headless simulation's seed (platform/PlatSim.h; the harness's --seed pin)
        let seed = ee_base::plat_core::sim::gPlatSimSeed.get() as i32;
        super::mrecord::set_field(m, 2, &seed.to_le_bytes());
    }
    md::lobby_read_lock();
    md::lobby_read_unlock();
    apply_start_seed(shared, crate::screens::ui_objects::ui().as_deref(), get_i32(m, 2) as u32);
    let comms = super::net::global();
    comms.set(EeNetCommsField::NumHumanPlayers, get_byte(m, 1) as u32);
    comms.set(EeNetCommsField::IsMultiplayerSession, (get_byte(m, 1) > 1) as u32);
    if !crate::won_glue::defer_join_loading() {
        crate::screens::ui_objects::ui_post_start_loading();
    }
}

/// The improvement queued for the unit's type if its owner can buy it; otherwise the local owner hears an error
/// click and sees the reason in the chat log.
fn improve_unit(owner: &dyn ee_sim::world::game_hooks::GameWorld, m: P) {
    let mut text = new_str();
    let Some(key) = UnitKey::message(get_i32(m, 1) as u32) else { return };
    if let Some((owner, ty)) = super::records::read_unit_in(owner, key, |world, unit| {
        if unit.unit.mHitPoints <= 0 {
            return None;
        }
        let owner = world.player_handle(unit.rts.mPlayer?) as P;
        Some((owner, world.class(unit.unit.mUnitClass?)?.fields.mUnitType))
    }) {
        let kind = get_i32(m, 2);
        if md::player_refs(owner).is_some_and(|refs| refs.economy(|e| e.can_buy(ty, kind, Some(text.output())))) {
            if let Some(refs) = md::player_refs(owner) {
                refs.economy(|e| e.queue(ty, kind as u32, false, false));
            }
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

/// The record type's body the C++ kept, by GameMessage (ee_sim netmsg bodies.rs).
pub fn msg_body(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    index: GameMessage,
    m: P,
    shared: &ee_sim::world::game_hooks::SharedWorld,
) {
    match index {
        GameMessage::CivUpgradesPurchased => civ_upgrades_purchased(m),
        GameMessage::CivUpgradesRequested => civ_upgrades_requested(m),
        GameMessage::ImmediateCargoUnload => immediate_cargo_unload(owner, m),
        GameMessage::ImproveUnit => improve_unit(owner, m),
        GameMessage::LoadMainScreen => load_main_screen(owner, m, shared),
        GameMessage::LoadOrSaveGame => load_or_save_game(m),
        GameMessage::LoadUnitData => load_unit_data(m, shared),
        GameMessage::MigrationSlotInfo => migration_slot_info(m),
        GameMessage::SavedGroupSelect => saved_group_select(owner, m, shared),
        GameMessage::SendFlare => send_flare(m),
        GameMessage::SetDiplomaticStance => set_diplomatic_stance(m),
        GameMessage::StartLoading => {
            // Start loading (the legacy harness's seed pin breaks at its entry)
            msg_start_loading(m, shared);
        }
        GameMessage::ChangeFormation => change_formation(m),
    }
}

/// The saved game's request (the old EEMLoadOrSaveGame::LoadOrSave; EEPhysics::ServeLoadSaveRequests): the game
/// saved under the requested name, the auto-saves rotated for an auto-save, the mouse restored and an error box
/// shown on failure; the request's tick.
pub fn ee_gamecpp_msg_load_or_save(owner: &crate::sim_world::WorldCell, m: P) -> i32 {
    let position = md::mouse_position();
    md::system_mouse_buffered(false);
    let result = with_save_names(m, |name, directory| {
        super::persist_save::ee_gamecpp_ps_save_game(owner, name, get_i32(m, 4) as u32, get_bool(m, 2), directory)
    }) as i64;
    if get_byte(m, 5) == 1 {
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
    get_i32(m, 3) as i32
}

// ---- the messages' host's actions

/// the lobby's, the loading's, the chat's and the world's one calls (a the sender, b the
/// local player where the act names them).
///
pub fn msg_world_act(
    m: P,
    command: WorldCommand,
    shared: &ee_sim::world::game_hooks::SharedWorld,
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
) {
    match command {
        WorldCommand::AttackPlayers { unit_id, target } => {
            super::startup::ee_gamecpp_startup_attack_players(unit_id as i32, target as u8);
        }
        WorldCommand::BuildGate { gate, start, end, x, y } => {
            ee_sim::units::ucb_gate::game::build(
                owner,
                [x as i32, y as i32],
                gate as i32,
                start as i32,
                end as i32,
                super::unit_ai_host::apply_unit_action,
            );
        }
        WorldCommand::Edict { edict } => {
            md::voting_propose(edict as u16);
            super::records::physics_obj(super::globals::get!(gPhysics) as usize).shared.clock.update(|s| s.mF84 = 0.0);
        }
        WorldCommand::EndCinematic => {
            super::world::direct::end_cinematic();
        }
        WorldCommand::GameSpeed { speed } => {
            super::app_direct::set_game_speed(world(), speed);
        }
        WorldCommand::MigratingOff => {
            // the host migration over as the game restarts
            if super::net::present() && super::net::global().is_client() {
                with_client_tail(super::globals::get!(gCommunications) as P, |t| t.mIsMigrating = false);
            } else if super::net::present() {
                with_host_tail(|t| t.mIsMigrating = false);
            }
        }
        WorldCommand::Lag { status, detail } => {
            // SAFETY: the world's member
            crate::gamecpp::records::world(world()).mLagStatus = status as u16;
            md::ui_set_lag_status(status as u16, detail as u8);
        }
        WorldCommand::LoadPercent { player, percent } => {
            md::ui_set_load_percent(player as i32, percent as u32);
        }
        WorldCommand::PostPhysics { event } => {
            md::physics_post(event as u32);
        }
        WorldCommand::CollisionUnit { unit } => {
            super::globals::set!(gCollisionDetectionUnit, unit as u32);
        }
        WorldCommand::CollisionFlags => {
            // SAFETY: the world's member
            let flags = &mut crate::gamecpp::records::world(world()).mCollisionDetectionFlags;
            *flags = (flags.wrapping_add(1)) % 16;
        }
        WorldCommand::Zoom { zoom } => {
            super::camera_io::CameraIoHost::new(owner, &shared.camera).set_zoom(zoom);
        }
        WorldCommand::RecordFrames { slow } => {
            // slow or normal playback
            md::graphics_post_flag_5b(slow);
            md::physics_set_slow_playback(slow);
            if super::net::global().is_client() && slow {
                ee_net::net::ffi_client::ee_net_cl_set_slow_playback(super::net::global().client);
            } else if super::net::global().is_client() {
                ee_net::net::ffi_client::ee_net_cl_set_normal_playback(super::net::global().client);
            }
        }
        WorldCommand::OptionsLock { lock } => {
            if lock {
                super::entry_options_write_lock(true);
            } else {
                super::entry_options_write_lock(false);
                md::ui_lobby_update_options();
            }
        }
        WorldCommand::PlayerInfo { slot_index, field, raw, ping } => {
            // lobby slot i1's field i2 (6 a computer's engine) set to i3, the ping f0
            let slot = super::OwnedPtr::new(super::options_player_new(), super::options_player_delete);
            let value = raw as u32;
            super::entry_options_write_lock(true);
            super::opt_player_assign(slot.0, md::lobby_slot(slot_index));
            // SAFETY: the slot's plain members
            let s = crate::gamecpp::records::opt_player_mut(slot.0);
            match field {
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
                1 => s.mPing = ping,
                0 => s.mType = value as u32,
                _ => {}
            }
            super::opt_player_assign(md::lobby_slot(slot_index), slot.0);
            super::entry_options_write_lock(false);
            md::ui_lobby_update_player(slot_index, field);
        }
        WorldCommand::TimerExpired => {
            let event = super::server_direct::new_screen_event(crate::screens::cpp_events::EE_SCREENS_EV_TIMER_EXPIRED);
            md::ui_post_event(event);
            crate::screens::game_event::release(event);
        }
        WorldCommand::StartGame => {
            // every human has shown the main screen: the start at the offset time
            let time = ee_base::time::ee_time_get() as i64;
            // new NEMRecord(kNetMessageStartGame, {(unsigned long)time})
            let message =
                crate::lle::nemsg::make_fixed(ee_net::msgid::NEMessageID::kNetMessageStartGame as u8, &[(time as u32)]);
            with_host_tail(|t| t.mLoadState = 0);
            super::net::global().local_input(message, MSG_SLOT_NONE);
            super::net::global().sv_set(EeNetSvSet::GameState, 2);
        }
        WorldCommand::ClearSendToSlots => {
            ee_net::net::ffi_server::ee_net_sv_clear_send_to_slot_array(super::net::global().server);
        }
        WorldCommand::LoadResponses { count } => {
            with_host_tail(|t| t.mNumLoadResponses = count);
        }
        WorldCommand::SendToSlot { player, index } => {
            let to = super::session_objs::ee_gamecpp_server_send_to_slot(index as u8) as i64;
            let server = super::net::global().server;
            ee_net::net::ffi_server::ee_net_sv_set_send_to_slot_for_player(server, player as u8, to as u8);
        }
        WorldCommand::AllLoaded => {
            // every human has loaded: the slots sent, the main screen shown everywhere
            // EEServer::SendPlayerSlotInfo: the session's member on the host's server
            let server = super::globals::get!(gCommunications) as P;
            super::session_objs::send_slot_info(server);
            with_host_tail(|t| t.mLoadState = 2);
            let message = super::mrecord::new_record(
                ee_sim::message_ids::EEMessageID::kMessageLoadMainScreen as u8,
                &[super::mrecord::EeGamecppMrValue::integer(0)],
            );
            super::net::global().local_input(message, MSG_SLOT_NONE);
        }
        WorldCommand::ChatLog { sender } => {
            let text = super::mrecord::string(m);
            crate::game_log::ee_game_log_chat(&shared.log, prts(sender as P).mPlayerID as u32, &text);
        }
        WorldCommand::ShowChat { sender, local, text, observers } => {
            // the sender's chat target's text (an observer's: the observers'), the line
            let kind = new_str();
            for label in [text, observers].into_iter().flatten() {
                wstr::resource(kind.0, chat_text_id(label));
            }
            if wstr::len(kind.0) != 0 {
                wstr::append(kind.0, b" ");
            }
            let mut line = wstr::bytes(kind.0);
            line.extend_from_slice(&super::mrecord::string(m));
            wstr::add_chat_player_line(sender as P, &line);
            let sound = if sender != local {
                crate::gamecpp::gameops_direct::sound_object_get(0, &[SOUND_INCOMING_CHAT], &[]) as usize
            } else {
                0
            };
            if sound != 0 {
                md::sound_play(sound);
            }
        }
        WorldCommand::LastChat => {
            md::scenario_set_last_chat(&super::mrecord::string(m));
        }
        WorldCommand::TributeText { from, to_player, viewer, order, amounts } => {
            // "<you tribute> <to> " (viewer 1) or "<from> <tributes you> ", the amounts
            let you = new_str();
            let name = new_str();
            let text = WStr::with_characters(0x400);
            res(&you, if viewer == 1 { IDS_YOU_TRIBUTE } else { IDS_TRIBUTES_YOU });
            if viewer == 1 {
                let (you, to) = (wstr::bytes(you.0), crate::gamecpp::player_name(to_player as P));
                format_into(text.0, b"%s %s ", &[&you, &to]);
            } else {
                let (from, you) = (crate::gamecpp::player_name(from as P), wstr::bytes(you.0));
                format_into(text.0, b"%s %s ", &[&from, &you]);
            }
            for resource in order {
                let r = resource as usize;
                // wood's name is carbon's on the carbon maps
                let carbon = crate::gamecpp::records::world(world()).mUsingCarbon;
                res(&name, if r == 3 && carbon { IDS_CARBON } else { RESOURCE_NAMES[r] });
                // PlatIToA's decimal digits
                wstr::append(text.0, (amounts[r]).to_string().as_bytes());
                wstr::append(text.0, b" ");
                wstr::append(text.0, &wstr::bytes(name.0));
                wstr::append(text.0, b" ");
            }
            wstr::add_chat_player_line(from as P, &wstr::bytes(text.0));
        }
        WorldCommand::ResignText { player } => {
            // "<name> has resigned" for the others
            let text = new_str();
            let format = new_str();
            res(&format, IDS_PLAYER_HAS_RESIGNED_FROM_GAME);
            format_into(text.0, &wstr::bytes(format.0), &[&crate::gamecpp::player_name(player as P)]);
            chat_game_line(text.0);
        }
        WorldCommand::Flush => {
            crate::physics::flush_with_camera(&shared.camera);
        }
    }
}

/// Post a game notice, optionally skipping an empty localized string.
pub fn msg_chat_text(text: ChatText, unless_empty: bool) {
    let s = new_str();
    wstr::resource(s.0, chat_text_id(text));
    if !unless_empty || wstr::len(s.0) > 0 {
        chat(s.0, 0);
    }
}

/// Play a loaded notice sound.
pub fn msg_sound(cue: MessageSound) {
    let sound = crate::gamecpp::gameops_direct::sound_object_get(0, &[message_sound_id(cue)], &[]) as usize;
    if sound != 0 {
        md::sound_play(sound);
    }
}

/// EE_NETMSG_OP_SELECT_LIST: the ids added to and removed from (0), added to (1) or made (2) the player's selection.
pub fn msg_select_list(owner: &dyn ee_sim::world::game_hooks::GameWorld, pl: P, how: SelectionList, ids: &[i32]) {
    let mut groups = gh::GameGroups::for_owner(owner);
    match how {
        SelectionList::Toggle => selection::add_units(&mut groups, pl as u64, ids, true),
        SelectionList::Add => selection::add_units(&mut groups, pl as u64, ids, false),
        SelectionList::Replace => selection::select_units(&mut groups, pl as u64, ids),
    }
}

/// The network message uses a signed ID for removal and an unsigned ID for addition.
pub fn msg_select(owner: &dyn ee_sim::world::game_hooks::GameWorld, pl: P, how: SingleSelection, id: i64) {
    let mut groups = gh::GameGroups::for_owner(owner);
    match how {
        SingleSelection::Remove => selection::remove_unit_from_selected(&mut groups, pl as u64, id as i32 as i64),
        SingleSelection::Add => selection::add_unit_to_selected(&mut groups, pl as u64, id as u32 as i64, true),
        SingleSelection::Replace => selection::select_unit(&mut groups, pl as u64, id as u32 as i64, true, true),
        SingleSelection::Clear => unselect_all(owner, pl),
    }
}

/// EEPlayer::SetGameResult.
fn set_game_result(pl: P, state: i64) {
    // SAFETY: the live player
    ee_sim::units::player_rest::set_game_result(&mut ee_sim::units::player_rest::game::Game, pl as u64, state as i32);
}

/// EEPlayer::UnselectAllUnits.
fn unselect_all(owner: &dyn ee_sim::world::game_hooks::GameWorld, pl: P) {
    ee_sim::units::player_body::unselect_all_units(
        &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
        pl as u64,
    );
}

/// a resource added (0), taken (1), traded (2) or a tribute recorded.
pub fn msg_resource(pl: P, how: ResourceChange, r: i64, amount: i64) {
    match how {
        ResourceChange::Add => {
            // SAFETY: a live player
            ee_sim::units::player_kind::ee_units_player_add_resource(pl as *mut c_void, r as i32, amount as i32);
        }
        ResourceChange::Take => {
            // SAFETY: a live player
            ee_sim::units::player_kind::ee_units_player_take_resource(pl as *mut c_void, r as i32, amount as i32);
        }
        ResourceChange::Trade => {
            let trade = &mut psaved(pl).mResourceTrade[(r - 2) as usize];
            *trade = trade.wrapping_add(amount as i32);
        }
        ResourceChange::Tribute { received } => {
            ee_sim::units::player_stats::Tribute { resource: r as i32, amount: amount as i32 }
                .record(pl as u64, received);
        }
    }
}

/// the unit's technology refunded at the factor, the disband emitter played and the unit
/// killed.
pub fn msg_disband(pl: P, u: P, factor: f32, shared: &ee_sim::world::game_hooks::SharedWorld) {
    let class = ucf(unit_class(u));
    let (technology, unit_type) = (class.mTechnology, class.mUnitType);
    let tech = crate::tech_tree::objects::get(crate::tech_tree::objects::player_tree(pl), technology as i32);
    md::refund_technology(pl, crate::tech_tree::objects::handle_of(tech), unit_type as i32, factor);
    let effect = shared.graphic_effects.get(EFFECT_DISBAND as u32);
    crate::gamecpp::gameops_direct::eff_unit(u, &[pa(effect), 0, 1, 0, 0], &[]);
    crate::gamecpp::gameops_direct::un_kill(u, &[0, 0, 0], &[]);
}

/// a deleted unit's technology refunded at the delete refund factor.
pub fn msg_delete_refund(u: P) {
    // u->GetPlayer()->GetTechTree()->Get(u->GetUnitClass()->GetTechnology())
    let owner = crate::gamecpp::gameops_direct::un_player(u, &[], &[]) as usize;
    let tree = crate::tech_tree::objects::player_tree(owner);
    let tech = crate::tech_tree::objects::handle_of(crate::tech_tree::objects::get(
        tree,
        ucf(unit_class(u)).mTechnology as i32,
    ));
    if tech != 0 {
        // RefundTechnology(tech, 0x20, gWorldTable.GetFloatValue(kWorldDeleteRefundFactor))
        let factor = ee_data::tables::ee_data_world_entry(
            ee_data::world_constants::EEWorldConstant::kWorldDeleteRefundFactor as u32,
        )
        .mFloatValue;
        md::refund_technology(owner, tech, 0x20, factor);
    }
}

/// a unit's one action (`class` the unit class or player the act names, `u` the unit).
pub fn msg_unit_act(command: UnitCommand, u: P) {
    match command {
        UnitCommand::Halt => {
            crate::gamecpp::gameops_direct::cx_clear_goals(u, &[0], &[]);
            crate::gamecpp::gameops_direct::cx_start_action(u, &[MSG_ACTION_IDLE], &[]);
            crate::gamecpp::gameops_direct::uc_action_changed(unit_class(u), &[pa(u)], &[]);
        }
        UnitCommand::GoFanatic => {
            ee_sim::units::cu_world::go_fanatic(&mut ee_sim::units::cu_body::game::Game::default(), u as u64);
        }
        UnitCommand::Jit => {
            ee_sim::units::cu_cargo::toggle_jit(&mut ee_sim::units::cu_body::game::Game::default(), u as u64);
            ee_sim::units::cu_cargo::update_jit(&mut ee_sim::units::cu_body::game::Game::default(), u as u64);
        }
        UnitCommand::JitToggle => {
            ee_sim::units::cu_cargo::toggle_jit(&mut ee_sim::units::cu_body::game::Game::default(), u as u64);
        }
        UnitCommand::RemoveResearch { technology } => {
            ee_sim::units::cu_cargo::remove_research(
                &mut ee_sim::units::cu_body::game::Game::default(),
                u as u64,
                technology as i32 as i64,
                0,
            );
        }
        UnitCommand::LockGate { locked } => {
            // a gate built as one piece (scenario Create effect) has no second or fourth part
            cf(u).mIsLocked = locked;
            let part = ee_sim::units::uc_rest::game::second_part(u as u64) as P;
            if part != 0 {
                cf(part).mIsLocked = locked;
            }
            let part = ee_sim::units::uc_rest::game::fourth_part(u as u64) as P;
            if part != 0 {
                cf(part).mIsLocked = locked;
            }
        }
        UnitCommand::RallyTime { queue } => {
            if !super::goal_queue(u, queue as usize).is_empty() {
                queue_add_time(u, queue, 60000);
            }
        }
        UnitCommand::Behavior { index } => {
            // EEUnitBehavior::sTable[i1]
            let behavior = ee_sim::world::unit_fields::behavior_id_from_index(index as usize);
            if cf(u).mBehavior != behavior {
                cf(u).mBehavior = behavior;
            }
        }
        UnitCommand::Replant { player } => {
            ee_sim::units::uc_create::game::replant(u as u64, player);
        }
        UnitCommand::HomeBase { base } => {
            ee_sim::units::cu_world::set_home_base(&mut ee_sim::units::cu_body::game::Game::default(), u as u64, base);
        }
        UnitCommand::Land => {
            crate::gamecpp::gameops_direct::cx_set_flight_time(u, &[0], &[]);
        }
        UnitCommand::Scramble { x, y } => {
            // `EEUGRust::NewLocation(GE2DPoint(i1, i2), false, false, false, 0.0f, false, false)`
            let goal = ee_sim::units::goal_calls::ee_units_goal_new_location(
                false,
                x as i32 as f32,
                y as i32 as f32,
                0.0,
                false,
                false,
                0.0,
                false,
                0,
            );
            ee_sim::units::cu_small::clear_all_goal_queues(
                &mut ee_sim::units::cu_body::game::Game::default(),
                u as u64,
            );
            ee_sim::units::goals::ee_units_unit_queue_goal(u as u64, goal, 0);
            ee_sim::units::goals::ee_units_unit_queue_goal(u as u64, ee_sim::units::goal_obj::clone_goal(goal), 1);
            queue_add_time(u, 1, 1000);
        }
        UnitCommand::Pack { class, player_id } => {
            let new = replace_unit(u, player_id, class as P);
            cf(new).mIsPacked = true;
        }
        UnitCommand::Unpack { class, player_id, owner } => {
            let new = replace_unit(u, player_id, class as P);
            let (x, y) = (rts(u).mTileX, rts(u).mTileY);
            // EEPlaceUnit(new, its class, player i2, the tile, true)
            ee_sim::units::uu_ffi::ee_units_uu_step_aside(
                new as u64,
                unit_class(new) as u64,
                owner,
                x as i32,
                y as i32,
                1,
            );
            cf(new).mIsPacked = false;
        }
        UnitCommand::Sphere { mode, grow } => {
            // grown or shrunk by 0.05, the inner (mode 9) or the outer (10)
            let class = ucf(unit_class(u));
            let step = if grow { 0.05f32 } else { -0.05f32 };
            if mode == 9 {
                class.mInnerCollisionSphere += step;
            } else {
                class.mOuterCollisionSphere += step;
            }
            let inner = class.mInnerCollisionSphere;
            cf(u).mCollisionRadius = inner;
        }
        UnitCommand::Radius { source } => {
            cf(u).mCollisionRadius = ucf(unit_class(source as P)).mInnerCollisionSphere;
        }
    }
}

/// a player's one action.
pub fn msg_player_act(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    command: PlayerCommand,
    pl: P,
    recording: &ee_sim::app::capture::Recording,
) {
    match command {
        PlayerCommand::ShiftMode { enabled } => {
            pfields(pl).mShiftMode = enabled;
            if pl == current() {
                ee_render::gfx::input_views::set_mouse_shift_mode(enabled);
            }
        }
        PlayerCommand::SeesAll => {
            prts(pl).mSeesAll = !prts(pl).mSeesAll;
            if pl == current() {
                super::minimap::ee_gamecpp_minimap_redraw();
            }
        }
        PlayerCommand::IncrementEpic => {
            // pl->mTechnologies->Walk(AdvanceEpoch)
            crate::tech_tree::host::Game.tree(crate::tech_tree::objects::player_tree(pl)).advance_epoch();
        }
        PlayerCommand::Jit | PlayerCommand::UpdateJit => {
            // (JIT falls through)
            if command == PlayerCommand::Jit {
                pfields(pl).mJITManufacturing = !pfields(pl).mJITManufacturing;
            }
            if pl == current() {
                md::ui_update_jit();
            }
        }
        PlayerCommand::Cheat { code, arg } => {
            let cheats = super::records::ref_of(super::cheats::game_cheats());
            super::cheats::ee_gamecpp_cheats_apply(
                cheats,
                code as i32,
                prts(pl).mPlayerID as i32,
                arg as i32,
                recording,
            );
        }
        PlayerCommand::ChatType { kind } => psaved(pl).mChatType = kind as u32,
        PlayerCommand::SendChat { target, enabled } => psaved(pl).mSendChatMessage[target as usize] = enabled,
        PlayerCommand::Report { first, second } => {
            // SAFETY: the live player (`mSavedGroups.Set(0x14, ..)`, `Set(0x15, ..)`)
            {
                ee_sim::units::player_stats::series(pl as u64, 0x14).set(first as i32);
                ee_sim::units::player_stats::series(pl as u64, 0x15).set(second as i32);
            }
        }
        PlayerCommand::ClearSaved { index } => {
            // SAFETY: the live player (EEPlayer::ClearSavedGroup)
            ee_sim::units::player_body::clear_saved_group(
                &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
                pl as u64,
                index as u8 as i32,
            );
        }
        PlayerCommand::AssignSaved { index } => {
            group_obj::assign(
                &mut gh::GameGroups::for_owner(owner),
                group(md::saved_group(pl, index)),
                group(crate::gamecpp::pobj(pl).mActiveGroup.raw()),
            );
        }
        PlayerCommand::Acknowledge { unit } => {
            selection::play_acknowledgement(&mut gh::GameGroups::for_owner(owner), pl as u64, unit as u64);
        }
        PlayerCommand::LockCiv => psaved(pl).mCivilizationLocked = true,
        PlayerCommand::Remove => {
            super::world::ee_gamecpp_world_remove_player(world() as *mut c_void, false, prts(pl).mPlayerID);
            set_game_result(pl, 2);
        }
        PlayerCommand::RemoveImprovement { category, item } => {
            if let Some(refs) = md::player_refs(pl) {
                let (ty, index) = (category as u32, item as i32);
                let queued = refs.economy(|e| e.queued(ty, index)) != 0;
                refs.economy(|e| e.remove_queued(ty, index, queued));
            }
        }
        // Iced refreshes the hovered command's cost with the next HUD snapshot.
        PlayerCommand::UpdateHelp => {}
        PlayerCommand::PatrolGroup { unit_id } => {
            let unit = crate::gamecpp::gameops_direct::un_cast_complex(
                crate::gamecpp::gameops_direct::world_unit(0, &[unit_id], &[]) as usize,
                &[],
                &[],
            ) as usize;
            if unit != 0 {
                use super::records::{read_unit_in, UnitKey};
                // Selection can change the group. Visit the original points in order.
                let points = read_unit_in(owner, UnitKey::Handle(unit), |world, unit| {
                    Some(world.patrol_groups().get_raw(unit.complex.mPatrolGroup?.to_raw())?.points().to_vec())
                })
                .unwrap_or_default();
                let mut groups = gh::GameGroups::for_owner(owner);
                for point in points {
                    if !selection::try_select_unit(&mut groups, pl as u64, point, true) {
                        break;
                    }
                }
            }
        }
    }
}

/// The host's server's plain tail (`gCommunications`).
fn with_host_tail<R>(f: impl FnOnce(&mut super::session_objs::EeGamecppServerTail) -> R) -> R {
    with_server_tail(super::globals::get!(gCommunications) as P, f)
}

pub(super) fn copy_local_selection(owner: &dyn ee_sim::world::game_hooks::GameWorld, pl: P) {
    let (selection, viewed) = selected_group_and_viewed(pl);
    let mut groups = gh::GameGroups::for_owner(owner);
    group_obj::copy_selection(&mut groups, group(selection), group(crate::gamecpp::pobj(pl).mActiveGroup.raw()));
    ee_sim::units::player_body::set_selected_viewed_unit(&mut groups, pl as u64, viewed);
}

pub(super) fn reset_local_selection(owner: &dyn ee_sim::world::game_hooks::GameWorld, pl: P) {
    unselect_all(owner, pl);
    group_obj::copy_selection(
        &mut gh::GameGroups::for_owner(owner),
        group(selected_group(pl)),
        group(crate::gamecpp::pobj(pl).mActiveGroup.raw()),
    );
}

pub(super) fn disable_player_jit(pl: P) {
    if pfields(pl).mJITManufacturing {
        pfields(pl).mJITManufacturing = false;
        if pl == current() {
            md::ui_update_jit();
        }
    }
}

/// EESendGroupCommand: the local command markers of a group order (move 0xb8, attack 0xb9, target 0xba, unload
/// 0xbb) shown on the goal the units just queued, else on the first unit whose last goal fits.
pub(crate) fn group_marker(marker: ee_sim::units::ag::GroupMarker) {
    let ee_sim::units::ag::GroupMarker { group, target, player_id, command, queue: goal_queue } = marker;
    let (group, target) = (group as P, target as P);
    let mut location;
    let mut ground;
    let mut index = goal_queue as u32;
    use ee_sim::units::group_obj::GroupHost;
    let (mut formation, effects) = gh::GameGroups.inspect(|world, _| group_obj::marker_assets(world, group as u64));
    let mut best_time: u32 = 0;
    let mut markers: i32 = 0;
    let mut done = false;
    let mut handle: u32 = 0;
    if super::net::global().get(EeNetCommsField::IsGamePaused) != 0 {
        return;
    }
    let attack_effect = effects.get(EFFECT_ATTACK as u32);
    let move_effect = effects.get(EFFECT_MOVE as u32);
    let target_effect = effects.get(EFFECT_TARGET as u32);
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
            && !super::goal_queue(u, q as usize).is_empty()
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
                if super::goal_queue(unit, j as usize).is_empty() {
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
            location = super::goal_location(goal);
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
                ground = super::goal_location(goal);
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
            ground = super::goal_location(goal);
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
            ground = super::goal_location(goal);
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
            if !super::goal_queue(unit, index as usize).is_empty() { md::queue_back(unit, index as i64) } else { 0 };
        if goal == 0
            || command == 0xb8
            || ((command != 0xb9 || !md::goal_has_location(goal)) && (command != 0xba || !md::goal_has_location(goal)))
        {
            i += 1;
            continue;
        }
        location = super::goal_location(goal);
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
    fn loading_seeds_only_the_receiving_game_and_its_interface() {
        let physics = crate::physics::EePhysicsObject::default();
        let ui =
            crate::screens::ui_objects::construct(physics.owner, None, 5, Default::default(), physics.shared.clone());
        let other = crate::physics::EePhysicsObject::default();
        apply_start_seed(&physics.shared, Some(&ui), 0);
        assert_eq!((physics.shared.random.seed(), ui.seed()), (0, 0));
        apply_start_seed(&other.shared, Some(&ui), u32::MAX);
        assert_eq!(other.shared.random.seed(), u32::MAX);
        assert_eq!((physics.shared.random.seed(), ui.seed()), (0, 0));
        apply_start_seed(&physics.shared, None, 17);
        assert_eq!(physics.shared.random.seed(), 17);
        assert_eq!(other.shared.random.seed(), u32::MAX);
    }

    #[test]
    fn the_tribute_names_and_sounds_are_the_tables() {
        assert_eq!(RESOURCE_NAMES[2..].len(), 5);
        assert_eq!(message_sound_id(MessageSound::ClockTick), 0x3a8);
        assert_eq!(message_sound_id(MessageSound::CashRegister), 0xe);
        assert_eq!(
            [
                ChatText::RunningOut,
                ChatText::SelectionExpired,
                ChatText::MayNotUnpack,
                ChatText::SetupAll,
                ChatText::SetupAllies,
                ChatText::SetupEnemies,
                ChatText::SetupCustom,
                ChatText::Observers
            ]
            .map(chat_text_id),
            [31811, 31812, 10067, 7174, 7171, 7172, 7173, 7202]
        );
        assert_eq!(EFFECT_MOVE + 1, EFFECT_ATTACK);
        assert_eq!(EFFECT_ATTACK + 1, EFFECT_TARGET);
    }
}
