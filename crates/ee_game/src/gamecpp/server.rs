//! Game-side implementation of the lockstep session host. The frame keeps
//! network handles and the incoming join request local to a single call.
//! Session decisions and message order live in ee_sim::netmsg::session.

use crate::app::game_options::EeAppOptionsPlayerFields;
use crate::gamecpp::pobj;
use std::ffi::c_void;

use ee_sim::netmsg::session::*;

use super::message::prts;
use super::server_direct as sd;
use super::session_objs::{ee_gamecpp_server_send_to_slot, send_to_clear, send_to_erase, send_to_insert};
use super::wstr::{self, WStr};
use super::{net, session_objs, P};
use crate::screens::editor_selt::EeScreensSeltArg as Arg;
use ee_net::msgid::NEMessageID;
use ee_net::net::ffi_comms::EeNetCommsField;
use ee_net::net::ffi_server::{self as sv, EeNetSvGet, EeNetSvSet};

/// The network engine's handles of the session's communications object (the frame's).
fn n(f: &session_objs::Frame) -> net::Net {
    session_objs::handles(f.comms)
}

/// `kSlotServer`, `kSlotNone` (rust/net/msgid.h).
pub const SS_SLOT_SERVER: i64 = 0xfe;
pub const SS_SLOT_NONE: i64 = 0xff;
/// The strings the session's lines show (ee/EEStringIDs.h; cpp_consts_tests.rs checks them): `IDS_MSG_GAME`,
/// `IDS_HOST_IS_NOT_RESPONDING_PLEASE_WAIT`, `IDS_SECONDS`.
pub const SS_IDS_MSG_GAME: i64 = 31813;
pub const SS_IDS_HOST_IS_NOT_RESPONDING: i64 = 30621;
pub const SS_IDS_SECONDS: i64 = 30379;

/// The lobby's game options' plain members (`gWorld.mLobbyOptions`).
fn lobby_options<'a>() -> &'a crate::app::game_options::EeAppOptionsFields {
    // SAFETY: the world's lobby options record, read before the next C++ call
    super::records::lobby_options()
}

/// An action posted to the UI thread, then the poster's reference dropped (EESessionPost).
fn post(action: P) {
    super::post_action(action);
    super::game_actions_cpp_host::release(action);
}

/// A string resource shown in the UI manager's message box (`cancel`: the cancel-game callback).
fn display(text: i64, cancel: bool, flag: bool) {
    let s = WStr::new();
    wstr::resource(s.0, text);
    sd::display_message(&wstr::bytes(s.0), cancel, flag);
}

/// A header's versions set to the game's (`kSaveGameMajorVersion`, `kSaveGameMinorVersion`).
fn set_header_versions(header: P) {
    let (major, minor) = (super::global_objects::kSaveGameMajorVersion, super::global_objects::kSaveGameMinorVersion);
    let f = super::records::ref_mut(super::persist_parts::hdr(header));
    f.mMajorVersion = major;
    f.mMinorVersion = minor;
}

/// Send a saved game or scenario to the client occupying this lobby slot.
fn xfer_game_file(f: &session_objs::Frame, load_type: u32, slot: i64) {
    let mut file: P = 0;
    if sd::open_lobby_game_file(load_type == 2, &mut file) {
        let header = super::persist_parts::Header::new();
        set_header_versions(header.0);
        let loaded =
            super::persist_parts::ee_gamecpp_hdr_load_from_file(header.0 as *mut c_void, file as *mut c_void) == 0;
        if loaded && !lobby_options().mIsMultiplayer {
            let mut xfer_id: u32 = 0;
            let send_to = ee_gamecpp_server_send_to_slot(slot as u8);
            // SAFETY: the live header's mL4E4, mNumPlayers, mChecksum
            let checksum = super::records::ref_of(super::persist_parts::hdr(header.0)).mChecksum as u32;
            ee_net::net::ffi_server::ee_net_sv_xfer_file_to_client(n(f).server, file, checksum, send_to, &mut xfer_id);
        }
    }
}

fn protocol_0(out: &mut P) {
    let mut p: usize = 0;
    if ee_net::net::ffi_protocol::ee_net_pr_get(0, &mut p) == 0 {
        *out = p as P;
    }
}

/// EEClient::HandleSlotUpdate: this client booted from the canceled game when the host's slot (0) has become open
/// (closed), else the slot's line refreshed.
pub fn ee_gamecpp_client_slot_update(slot: u8, player: &EeAppOptionsPlayerFields) {
    if player.mSlot == 0 && player.mType == 3 {
        // new EEABootClientFromCanceledGame (no string)
        post(super::app_direct::boot_client_action(0));
    } else {
        super::msg_direct::ui_lobby_update_player(slot as i64, 8);
    }
}

/// EEClient::CreateXferFile: the file a transfer writes (a saved game, scenario or campaign by its extension, under
/// the data folder); zero for another extension, a name under five characters, a file already there with the same
/// checksum, or one that cannot be created and opened for writing.
pub(crate) fn create_transfer_file(name: &[u8], size: u32) -> P {
    let wide = WStr::from_text(name);
    let name = wide.0;
    let length = wstr::len(name);
    if length < 5 {
        return 0;
    }
    let extension = sd::last_characters(name, length);
    let file = super::file_spec_new();
    sd::file_set_volume_startup(file);
    let folder: &[u8] = match sd::extension_kind(&extension) {
        Some(folder) => folder,
        None => {
            sd::file_free(file);
            return 0;
        }
    };
    sd::file_set_data_directory(file, folder);
    sd::file_set_file(file, &wstr::bytes(name));
    let ok = if sd::file_open(file, 1) {
        sd::file_close(file);
        let header = super::persist_parts::Header::new();
        set_header_versions(header.0);
        super::persist_parts::ee_gamecpp_hdr_load_from_file(header.0 as *mut c_void, file as *mut c_void);
        // SAFETY: the live header's mL4E4, mNumPlayers, mChecksum
        if super::records::ref_of(super::persist_parts::hdr(header.0)).mChecksum == size {
            false
        } else {
            sd::file_delete_on_disk(file);
            sd::file_create_write(file)
        }
    } else {
        sd::file_delete_on_disk(file);
        sd::file_create_write(file)
    };
    if !ok {
        sd::file_free(file);
        return 0;
    }
    file
}

/// EEClient::HandleConnectionTimeoutWarning: the server migration's countdown in the chat log ("host not
/// responding (%d seconds)").
pub fn ee_gamecpp_client_timeout_warning(remaining: u32) {
    let (text, seconds) = (WStr::new(), WStr::new());
    wstr::resource(text.0, SS_IDS_HOST_IS_NOT_RESPONDING);
    wstr::resource(seconds.0, SS_IDS_SECONDS);
    // text + "  (%d " + seconds + ")", formatted with the seconds left
    let mut format = wstr::bytes(text.0);
    format.extend_from_slice(b"  (%d ");
    format.extend_from_slice(&wstr::bytes(seconds.0));
    format.push(b')');
    sd::sprintf(text.0, &format, &[Arg::Number((remaining / 1000) as i64)]);
    wstr::add_chat(text.0);
}

impl SessHost for session_objs::Frame {
    fn record_bytes(&self, message: u64) -> [u8; ee_sim::netmsg::records::EE_NETMSG_RECORD_BYTES] {
        super::mrecord::fixed_fields(message as P)
    }

    fn server<R>(&mut self, edit: impl FnOnce(&mut ee_sim::records::EeServerFields) -> R) -> R {
        session_objs::with_server_tail(self.comms, edit)
    }
    fn client<R>(&mut self, edit: impl FnOnce(&mut ee_sim::records::EeClientFields) -> R) -> R {
        session_objs::with_client_tail(self.comms, edit)
    }
    fn lock(&mut self, lock: Lock, on: bool) {
        use session_objs::SessionLock;
        let kind = match lock {
            Lock::CommunicationsTick => {
                let server = n(self).server;
                if on {
                    ee_net::net::ffi_server::ee_net_sv_lock_send_communications_tick(server);
                } else {
                    ee_net::net::ffi_server::ee_net_sv_unlock_send_communications_tick(server);
                }
                return;
            }
            Lock::WriteOptions => {
                super::entry_options_write_lock(on);
                return;
            }
            Lock::WriteWorld => {
                super::world_write_lock(on);
                return;
            }
            Lock::Ping => {
                n(self).sv_set(EeNetSvSet::Ping, !on as u32);
                return;
            }
            Lock::SlotSearch => SessionLock::Search,
            Lock::Removal => SessionLock::Attempt,
            Lock::FastSelection => SessionLock::Fast,
            Lock::PhysicsQueue => {
                let sec =
                    super::records::g_physics_rts().mServerMessageQueueLock.as_ref().expect("live server queue lock");
                if on {
                    sec.enter();
                } else {
                    sec.leave();
                }
                return;
            }
        };
        session_objs::session_lock(self.comms, kind, on);
    }

    fn multiplayer_game(&self) -> bool {
        lobby_options().mIsMultiplayer
    }
    fn load_type(&self) -> u32 {
        lobby_options().mLoadType
    }
    fn game_state(&self) -> u8 {
        n(self).sv_get(EeNetSvGet::GameState) as u8
    }
    fn default_color(&self, index: usize) -> i32 {
        super::globals::get!(gDefaultPlayerColors)[index]
    }
    fn citizens_default(&self) -> u32 {
        session_objs::citizens_default()
    }
    fn version_match(&self) -> bool {
        sd::mbs_equal(&self.version, &sd::game_version())
    }
    fn binary_checksum(&self) -> u32 {
        super::globals::get!(gBinaryChecksum)
    }
    fn current_ct(&self) -> u32 {
        n(self).current_ct()
    }
    fn cts_in_physics(&self) -> u32 {
        net::global().get(EeNetCommsField::CtsProcessed)
    }
    fn humans(&self) -> u8 {
        net::global().get(EeNetCommsField::NumHumanPlayers) as u8
    }
    fn mp_session(&self) -> bool {
        n(self).get(EeNetCommsField::IsMultiplayerSession) != 0
    }
    fn player_number(&self) -> u32 {
        n(self).get(EeNetCommsField::PlayerNumber)
    }
    fn current_pt(&self) -> u32 {
        ee_net::net::ffi_client::ee_net_cl_current_physics_tick(n(self).client)
    }
    fn my_send_to_slot(&self) -> u8 {
        ee_net::net::ffi_client::ee_net_cl_my_send_to_slot(n(self).client)
    }
    fn num_players(&self) -> u8 {
        n(self).sv_get(EeNetSvGet::NumberOfPlayers) as u8
    }
    fn world_players(&self) -> u32 {
        super::message::num_players()
    }
    fn time(&self) -> u32 {
        ee_base::time::ee_time_get()
    }
    fn screen_active(&self) -> bool {
        crate::gamecpp::records::world(super::message::world()).mGameScreenActive
    }
    fn engine_choices(&self) -> u32 {
        crate::cp_engine::ee_cp_engine_choice_count() as u32
    }
    fn form_is_current(&self, form: i64) -> bool {
        sd::form_is_current(form)
    }
    fn send_to_slot(&self, slot: u8) -> u8 {
        ee_gamecpp_server_send_to_slot(slot)
    }
    fn player_send_to(&self, slot: u8) -> u8 {
        session_objs::player_send_to_slot(slot)
    }
    fn default_player(&self) -> LobbyPlayer {
        LobbyPlayer { fields: crate::app::game_options::player_default(), name: Vec::new() }
    }
    fn incoming(&self) -> &LobbyPlayer {
        &self.incoming
    }
    fn load_slot(&self, slot: usize) -> LobbyPlayer {
        super::global_objects::with_lobby_options(|options| {
            let (fields, name) = options.lobby_slot_mut(slot);
            LobbyPlayer { fields: *fields, name: name.bytes().to_vec() }
        })
    }
    fn store_slot(&mut self, slot: usize, player: &LobbyPlayer) {
        super::global_objects::with_lobby_options(|options| {
            let (fields, name) = options.lobby_slot_mut(slot);
            *fields = player.fields;
            name.assign_bytes(&player.name);
        });
    }
    fn same_name(&self, a: &[u8], b: &[u8], ignore: bool) -> bool {
        if ignore {
            sd::mbs_iequal(a, b)
        } else {
            sd::mbs_equal(a, b)
        }
    }
    fn player_name_matches(&self, name: &[u8], player: u64) -> bool {
        let _world = super::WorldReadGuard::acquire();
        sd::mbs_iequal(name, &super::player_name(player as P))
    }
    fn record_name(&self, message: u64) -> Vec<u8> {
        super::mrecord::string(message as P).to_vec()
    }
    fn send_player(&mut self, player: &LobbyPlayer, slot: u8, from_server: bool) {
        let info = super::mrecord::new_full_player(&player.fields, &player.name);
        if from_server {
            crate::lle::nemsg::set_originating_slot(info as usize, session_objs::SLOT_SERVER);
        }
        n(self).local_input(info, slot);
    }
    fn slot_update(&mut self, slot: u8, player: &EeAppOptionsPlayerFields) {
        ee_gamecpp_client_slot_update(slot, player);
    }

    fn respond(&mut self, reply: ConnectionReply) {
        session_objs::send_connection_response(
            self.comms,
            i64::from(reply.slot),
            i64::from(reply.error),
            i64::from(reply.send_to),
            i64::from(reply.lobby_slot),
            reply.unregister,
        );
    }
    fn local_response(&mut self, error: i64, slots: ResponseSlots) {
        let response = sd::new_connection_response(self.comms, error, slots.send_to, slots.lobby);
        n(self).local_input(response, slots.origin);
    }
    fn send_options(&mut self, slot: u8) {
        net::global().local_input(super::mrecord::new_full_options(), slot);
    }
    fn new_record(&mut self, message_type: u8, values: &[i64]) -> u64 {
        let fields: Vec<_> = values.iter().copied().map(super::mrecord::EeGamecppMrValue::integer).collect();
        super::mrecord::new_record(message_type, &fields) as u64
    }
    fn ping_stat(&mut self, slot: u8, quality: f32) {
        session_objs::send_ping_stat(self.comms, i64::from(slot), quality);
    }
    fn slot_info(&mut self, player: u8, send_to: u8) {
        let message = if send_to == SS_SLOT_SERVER as u8 {
            sd::new_slot_info(player, send_to, sd::local_address(self.protocol))
        } else {
            let address = WStr::new();
            if send_to != SS_SLOT_NONE as u8 {
                sd::client_address(self.comms, send_to, address.0);
            }
            sd::new_slot_info(player, send_to, address.0)
        };
        net::global().local_input(message, SS_SLOT_NONE as u8);
    }
    fn physics_tick(&mut self, values: [u32; 5]) -> u64 {
        crate::lle::nemsg::make_fixed(NEMessageID::kNetMessagePhysicsTick as u8, &values) as u64
    }
    fn check_response(&mut self, id: u32) {
        let response =
            crate::lle::nemsg::make_fixed(NEMessageID::kNetMessagePlayerConnectionCheckResponse as u8, &[id]);
        n(self).local_input(response, 0xff);
    }

    fn message_type(&mut self, m: u64) -> u8 {
        crate::lle::nemsg::message_type(m as P)
    }
    fn origin(&mut self, m: u64) -> u8 {
        crate::lle::nemsg::originating_slot(m as P)
    }
    fn destination(&mut self, m: u64) -> u8 {
        crate::lle::nemsg::for_specific_slot(m as P)
    }
    fn value(&mut self, m: u64, index: u32) -> usize {
        crate::lle::netrecord::value(m as usize, index)
    }
    fn input_count(&mut self, m: u64) -> usize {
        crate::lle::netrecord::input_count(m as usize)
    }
    fn input(&mut self, m: u64, index: usize) -> u64 {
        let mut input = 0;
        if crate::lle::netrecord::player_input(m as usize, index as u32, &mut input) != 0 {
            return 0;
        }
        input as u64
    }
    fn retain(&mut self, m: u64) {
        crate::lle::nemsg::reference(m as usize);
    }
    fn release(&mut self, m: u64) {
        crate::lle::nemsg::release(m as P);
    }
    fn execute(&mut self, m: u64) {
        let scope = crate::sim_world::WorldScope::read();
        let Some(owner) = scope.owner else { return };
        if let Some(shared) = self.message_world(&owner.shared()) {
            crate::lle::nemsg::execute(owner, m as P, &shared);
        }
    }
    fn queue(&mut self, m: u64) {
        crate::rts::physics::server_queue_push(super::globals::get!(gPhysics) as usize, m as usize);
    }
    fn log_response(&mut self, m: u64) {
        ee_net::net::ffi_server::ee_net_sv_log_response(n(self).server, m as usize);
    }
    fn broadcast(&mut self, m: u64) {
        crate::lle::nemsg::set_originating_slot(m as usize, session_objs::SLOT_SERVER);
        ee_net::net::ffi_server::ee_net_sv_broadcast_message(n(self).server, m as usize);
    }
    fn send_all(&mut self, m: u64) {
        crate::lle::nemsg::set_originating_slot(m as usize, session_objs::SLOT_SERVER);
        ee_net::net::ffi_server::ee_net_sv_send_message_to_all(n(self).server, m as usize, false);
        crate::lle::nemsg::release(m as P);
    }
    fn set_fast_id(&mut self, m: u64, id: u8) {
        super::mrecord::set_fast_id(m as P, id);
    }
    fn is_game(&mut self, m: u64) -> bool {
        m != 0 && crate::lle::nemsg::is_game(m as usize)
    }
    fn local_input(&mut self, m: u64, slot: u8) {
        n(self).local_input(m as P, slot);
    }
    fn take_request(&mut self, m: u64) {
        session_objs::take_connection_request(self.comms, m as P);
    }

    fn player(&mut self, index: usize) -> u64 {
        crate::gamecpp::records::g_player(index) as u64
    }
    fn player_by_slot(&mut self, slot: i64) -> u64 {
        super::message::player_by_slot(slot) as u64
    }
    fn human(&mut self, player: u64) -> bool {
        let _world = super::WorldReadGuard::acquire();
        crate::gamecpp::records::player_is_human(player as P)
    }
    fn player_slot(&mut self, player: u64) -> u8 {
        prts(player as P).mSlot
    }
    fn has_human(&mut self, player: u64) -> bool {
        !pobj(player as P).mHumanPlayer.is_null()
    }
    fn player_id(&mut self, player: u64) -> u32 {
        prts(player as P).mPlayerID
    }
    fn set_slot(&mut self, player: u64, slot: u8) {
        let _world = super::WorldReadGuard::acquire();
        prts(player as P).mSlot = slot;
    }
    fn set_firewall(&mut self, player: u64, behind: bool) {
        let _world = super::WorldReadGuard::acquire();
        super::message::pfields(player as P).mBehindFirewall = behind;
    }
    fn set_player_name(&mut self, player: u64, m: u64) {
        let _world = super::WorldReadGuard::acquire();
        let name =
            std::ptr::addr_of_mut!(super::records::ref_mut(ee_sim::units::player_objects::names_of(player)).mHumanName)
                as P;
        super::wstr::assign(name, &super::mrecord::string(m as P));
    }
    fn reconnect(&mut self, index: usize, slot: u8) {
        let _world = super::WorldReadGuard::acquire();
        prts(crate::gamecpp::records::g_player(index)).mSlot = slot;
    }
    fn remove_player(&mut self, index: u32) {
        let _world = super::WorldReadGuard::acquire();
        super::world::ee_gamecpp_world_remove_disconnected(super::records::g_world() as *mut c_void, index);
    }
    fn execute_selection(&mut self, m: u64) {
        let scope = crate::sim_world::WorldScope::read();
        let Some(owner) = scope.owner else { return };
        let Some(shared) = self.message_world(&owner.shared()) else { return };
        let cur = super::records::world_current_player(super::records::g_world());
        ee_sim::units::player_body::execute_selection_message(
            &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
            cur as u64,
            |_| crate::lle::nemsg::execute(owner, m as usize, &shared),
        );
    }

    fn set_ct(&mut self, tick: u32) {
        net::global().set_current_ct(tick);
    }
    fn set_cts_in_physics(&mut self, tick: u32) {
        net::global().set(EeNetCommsField::CtsProcessed, tick);
    }
    fn increment_cts(&mut self) {
        net::global().increment_cts();
    }
    fn set_mp_session(&mut self, active: bool) {
        net::global().set(EeNetCommsField::IsMultiplayerSession, active as u32);
    }
    fn set_humans(&mut self, count: u8) {
        n(self).set(EeNetCommsField::NumHumanPlayers, u32::from(count));
    }
    fn set_pt(&mut self, tick: u32) {
        ee_net::net::ffi_client::ee_net_cl_set_current_physics_tick(n(self).client, tick);
    }
    fn register(&mut self, slot: u8) {
        sv::ee_net_sv_register_slot(n(self).server, slot);
    }
    fn unregister(&mut self, slot: u8) {
        sv::ee_net_sv_unregister_slot(n(self).server, slot);
    }
    fn clear_slots(&mut self) {
        send_to_clear();
    }
    fn insert_slot(&mut self, lobby: u8, slot: u8) {
        send_to_insert(lobby, slot);
    }
    fn erase_slot(&mut self, lobby: u8) {
        send_to_erase(lobby);
    }
    fn abort_transfer(&mut self, id: u32) {
        sv::ee_net_sv_abort_xfer(n(self).server, id);
    }
    fn remove_in_progress(&mut self, slot: u8, booted: bool, exiting: bool) {
        sv::ee_net_sv_remove_player_from_game_in_progress(n(self).server, slot, booted, false, exiting);
    }
    fn transfer_game_file(&mut self, load_type: u32, slot: i64) {
        xfer_game_file(self, load_type, slot);
    }
    fn start_game(&mut self) {
        sv::ee_net_sv_set_event(n(self).server, sv::EeNetSvEvent::StartGame);
    }
    fn pause_game(&mut self) {
        sv::ee_net_sv_pause_game(n(self).server, true);
    }
    fn become_client(&mut self) {
        // the host removed: the server deleted, a client in its place
        let host = net::global();
        host.sv_set(EeNetSvSet::Ping, 0);
        // ResetXfer: protocol 0's reset of the published server's transfer
        let (protocol, published) = (sv::ee_net_sv_protocol(host.server), sv::ee_net_sv_server(host.server));
        ee_net::net::ffi_protocol::ee_net_pr_reset(protocol, published, true, 0);
        sv::ee_net_sv_unregister_slot(n(self).server, SS_SLOT_SERVER as u8);
        sv::ee_net_sv_register_slot(n(self).server, SS_SLOT_SERVER as u8);
        if net::present() {
            super::comm_delete(false);
            super::entry_new_client();
            ee_net::net::ffi_client::ee_net_cl_start_threads(net::global().client);
        }
    }
    fn set_lowest_cts(&mut self, tick: u32) {
        sv::ee_net_sv_set_message_manager_lowest_cts(net::global().server, tick);
    }
    fn disconnect(&mut self) {
        ee_net::net::ffi_client::ee_net_cl_disconnect(n(self).client);
    }
    fn set_local_out(&mut self, out: bool) {
        super::globals::set!(gLocalPlayerOut, out);
    }
    fn sleep(&mut self, ms: u32) {
        ee_base::plat_core::time::PlatSleep(ms);
    }
    fn load_protocol(&mut self) {
        protocol_0(&mut self.protocol);
    }
    fn prepare_start(&mut self, m: u64) {
        // the offset start time, the physics' draw, the protocol's status
        let mut protocol: P = 0;
        // gWorld.mStartTime = the start message's first member
        let start = crate::lle::netrecord::value(m as usize, 0) as u32;
        crate::gamecpp::records::world(crate::gamecpp::records::g_world()).mStartTime = start as i32;
        self.start_draw();
        protocol_0(&mut protocol);
        ee_net::net::ffi_protocol::ee_net_pr_status(protocol);
    }
    fn resume_graphics(&mut self) {
        super::globals::graphics_post_resume();
        while crate::rts::graphics::is_paused() {
            ee_base::plat_core::time::PlatSleep(1);
        }
    }
    fn start_physics(&mut self) {
        super::msg_direct::physics_post(0x404);
        while !crate::gamecpp::records::g_physics_rts().timer_running() {
            ee_base::plat_core::time::PlatSleep(1);
        }
        super::msg_direct::main_form_set_ui_state(0);
    }

    fn lobby_player(&mut self, slot: i64) {
        super::msg_direct::ui_lobby_update_player(slot, 8);
    }
    fn post_remove(&mut self, slot: u8, exiting: bool) {
        post(super::app_direct::remove_player_action(slot, exiting));
    }
    fn post_boot(&mut self, text: i32) {
        post(super::app_direct::boot_client_action(text));
    }
    fn post_migration(&mut self) {
        post(super::app_direct::server_migration_action());
    }
    fn post_pause(&mut self) {
        let event = sd::new_screen_event(crate::screens::main_game::EE_SCREENS_MG_PAUSE);
        super::msg_direct::ui_post_event(event);
        crate::screens::game_event::release(event);
    }
    fn display(&mut self, text: i64, cancel: bool, flag: bool) {
        display(text, cancel, flag);
    }
    fn chat_player(&mut self, text_id: i64, player: u64) {
        // Format the lobby line using the player's name.
        let (text, format, name) = (WStr::new(), WStr::new(), WStr::new());
        wstr::resource(format.0, text_id);
        sd::sprintf(text.0, &wstr::bytes(format.0), &[Arg::Text(&super::player_name(player as P))]);
        wstr::resource(name.0, SS_IDS_MSG_GAME);
        wstr::add_chat_game_line(text.0, name.0);
    }
    fn chat_text(&mut self, text_id: i64) {
        let text = WStr::new();
        wstr::resource(text.0, text_id);
        wstr::add_chat(text.0);
    }
    fn close_form(&mut self) {
        super::msg_direct::ui_close_form();
    }
    fn open_form(&mut self, id: i64) {
        sd::ui_open_form(id);
    }
    fn push_form(&mut self, id: i64) {
        sd::push_form(id);
    }
    fn cancel_game(&mut self) {
        sd::ui_cancel_game();
    }
    fn lobby_form(&mut self) {
        sd::ui_lobby_form();
    }
    fn host_migrated(&mut self) {
        sd::ui_host_migrated();
    }
    fn transfer_progress(&mut self, slot: i64, percent: i64) {
        sd::ui_transfer(slot, percent);
    }
    fn connect_status(&mut self, connected: bool) {
        sd::lobby_connect_status(connected);
    }
    fn retry(&mut self, text: i64) {
        // the connecting box with the retries ("%s Retry: %ld times")
        let format = WStr::new();
        wstr::resource(format.0, text);
        let tries = ee_net::net::ffi_client::ee_net_cl_num_connection_trys(n(self).client);
        let mut line = wstr::bytes(format.0);
        line.extend_from_slice(format!(" Retry: {} times", tries as i32).as_bytes());
        sd::display_message(&line, false, false);
    }
    fn leave(&mut self, text_id: i64, how: Leave, message: u64) {
        // back to the game list, the reason shown (with the host's version and ours) or the boot posted, then
        // disconnected
        let (text, format) = (WStr::new(), WStr::new());
        if how == Leave::Boot {
            post(super::app_direct::boot_client_action(text_id as i32));
        } else if how != Leave::Quiet {
            super::msg_direct::ui_close_form();
            wstr::resource(format.0, text_id);
            let versions = how == Leave::Versions;
            if versions {
                let host = crate::lle::netrecord::string(message as P, 4);
                let ours = sd::game_version();
                sd::sprintf(text.0, &wstr::bytes(format.0), &[Arg::Text(&host), Arg::Text(&ours)]);
            }
            let shown = if versions { text.0 } else { format.0 };
            sd::display_message(&wstr::bytes(shown), false, true);
        }
        ee_net::net::ffi_client::ee_net_cl_disconnect(n(self).client);
    }
    fn play_server_sound(&mut self, out_of_sync: bool) {
        if sd::server_sound_load(out_of_sync) != u32::MAX {
            sd::server_sound_play();
        }
    }
    fn load_sound(&mut self, out_of_sync: bool) {
        sd::load_session_sound(out_of_sync);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lobby_player_copies_own_their_names_and_keep_typed_fields() {
        let frame = session_objs::Frame::new(0, true);
        let mut player = frame.default_player();
        player.name = b"Player".to_vec();
        player.fields.mTeam = 3;
        player.fields.mPing = 0.25;
        player.fields.mLoadedType = -1;
        player.fields.mIsReady = true;
        player.fields.mEngine = 3;
        let other = player.clone();
        player.name.clear();
        player.fields.mTeam = 0;
        assert!(frame.same_name(&other.name, b"Player", false));
        assert!(!frame.same_name(&player.name, &other.name, false));
        assert_eq!(other.fields.mTeam, 3);
        assert_eq!(other.fields.mPing, 0.25);
        assert_eq!(other.fields.mLoadedType, -1);
        assert!(other.fields.mIsReady);
        assert_eq!(other.fields.mEngine, 3);
    }
}
