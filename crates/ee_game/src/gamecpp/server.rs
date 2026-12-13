//! The session host (was EEServer.cpp's `EESessionHost` and its helpers): what ee_sim's session decisions
//! (`netmsg::session`, the server's and client's members) ask of the C++ world, the lobby, the UI and the network
//! engine. The C++ calls and members were one-statement cases of EEServer.cpp's `EECore9OpD` / `EECore9OpD2`
//! (game core round 24: now made directly, server_direct.rs; six that `new` C++ objects are Empire Earth.cpp's
//! EEGameStateOp `Ss` ops). The session frame implements the simulation host directly.
//!
//! Network code: single-player games never run it; only a LAN game (the lead's gates) does.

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
use ee_net::net::ffi_server::{EeNetSvGet, EeNetSvSet};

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

fn rw_bool(at: &mut bool, set: bool, v: i64) -> i64 {
    if set {
        *at = v != 0;
    }
    *at as i64
}

fn rw_u8(at: &mut u8, set: bool, v: i64) -> i64 {
    if set {
        *at = v as u8;
    }
    *at as i64
}

fn rw_u16(at: &mut u16, set: bool, v: i64) -> i64 {
    if set {
        *at = v as u16;
    }
    *at as i64
}

/// Whether member `which` is the server's: the four both classes have are the frame's object's, the votes, loads
/// and lag mask the server's, the rest the client's.
fn server_member(which: i64, frame_server: bool) -> bool {
    match which {
        EE_NETMSG_SESS_SELF_HAS_LEFT
        | EE_NETMSG_SESS_SELF_MIGRATING
        | EE_NETMSG_SESS_SELF_FAST_ID
        | EE_NETMSG_SESS_SELF_EXECUTING => frame_server,
        _ => which < EE_NETMSG_SESS_SELF_UI_SLOT,
    }
}

/// The server's and client's members (EESessionMember) in their plain tails (session_objs.rs): the voted flags by
/// index (a negative index set clears all 256), the others by id; the four both classes have are the frame's
/// object's, the others the server's or the client's.
fn member(f: &session_objs::Frame, which: i64, index: i64, set: bool, v: i64) -> i64 {
    let comms = f.comms;
    if server_member(which, f.server) {
        session_objs::with_server_tail(comms, |t| match which {
            EE_NETMSG_SESS_SELF_VOTED => {
                if set && index < 0 {
                    t.mVoted = [false; 256];
                    return 0;
                }
                rw_bool(&mut t.mVoted[(index & 0xff) as usize], set, v)
            }
            EE_NETMSG_SESS_SELF_HAS_LEFT => rw_bool(&mut t.mHasLeftGame, set, v),
            EE_NETMSG_SESS_SELF_MIGRATING => rw_bool(&mut t.mIsMigrating, set, v),
            EE_NETMSG_SESS_SELF_FAST_ID => rw_u8(&mut t.mFastSelectionID, set, v),
            EE_NETMSG_SESS_SELF_EXECUTING => rw_bool(&mut t.mIsExecutingSelection, set, v),
            EE_NETMSG_SESS_SELF_LOAD_STATE => rw_u8(&mut t.mLoadState, set, v),
            EE_NETMSG_SESS_SELF_DROPPED_LOADERS => rw_u8(&mut t.mNumDroppedLoaders, set, v),
            EE_NETMSG_SESS_SELF_VOTE_EDICT => rw_u16(&mut t.mVoteEdict, set, v),
            EE_NETMSG_SESS_SELF_YES_VOTES => rw_u16(&mut t.mYesVotes, set, v),
            EE_NETMSG_SESS_SELF_NO_VOTES => rw_u16(&mut t.mNoVotes, set, v),
            EE_NETMSG_SESS_SELF_NUM_VOTES => rw_u8(&mut t.mNumVotes, set, v),
            _ => rw_u16(&mut t.mLagMask, set, v),
        })
    } else {
        session_objs::with_client_tail(comms, |t| match which {
            EE_NETMSG_SESS_SELF_HAS_LEFT => rw_bool(&mut t.mHasLeftGame, set, v),
            EE_NETMSG_SESS_SELF_MIGRATING => rw_bool(&mut t.mIsMigrating, set, v),
            EE_NETMSG_SESS_SELF_FAST_ID => rw_u8(&mut t.mFastSelectionID, set, v),
            EE_NETMSG_SESS_SELF_EXECUTING => rw_bool(&mut t.mIsExecutingSelection, set, v),
            EE_NETMSG_SESS_SELF_UI_SLOT => rw_u8(&mut t.mUISlotNumber, set, v),
            EE_NETMSG_SESS_SELF_ALLOW_MIGRATION => rw_bool(&mut t.mAllowServerMigration, set, v),
            EE_NETMSG_SESS_SELF_IGNORE_TIMEOUT => rw_bool(&mut t.mIgnoreConnectionTimeout, set, v),
            EE_NETMSG_SESS_SELF_SERVER_LOST => rw_bool(&mut t.mIsServerLost, set, v),
            EE_NETMSG_SESS_SELF_HAS_LOADED => rw_bool(&mut t.mHasLoaded, set, v),
            EE_NETMSG_SESS_SELF_LOST_AFTER_LOADING => rw_bool(&mut t.mServerLostAfterLoading, set, v),
            _ => rw_bool(&mut t.mWasBooted, set, v),
        })
    }
}

/// A lobby slot player's plain member (EESessionPlayerField): read, or written then read (the ping as its float's bits).
pub fn player_field(r: &mut EeAppOptionsPlayerFields, field: i64, set: bool, v: i64) -> i64 {
    match field {
        EE_NETMSG_SESS_FIELD_TYPE => {
            if set {
                r.mType = v as u32;
            }
            r.mType as i64
        }
        EE_NETMSG_SESS_FIELD_LOADED_TYPE => {
            if set {
                r.mLoadedType = v as i32;
            }
            r.mLoadedType as i64
        }
        EE_NETMSG_SESS_FIELD_PING => {
            if set {
                r.mPing = f32::from_bits(v as u32);
            }
            r.mPing.to_bits() as i64
        }
        EE_NETMSG_SESS_FIELD_SLOT => {
            if set {
                r.mSlot = v as u32;
            }
            r.mSlot as i64
        }
        EE_NETMSG_SESS_FIELD_COLOR => {
            if set {
                r.mColor = v as u32;
            }
            r.mColor as i64
        }
        EE_NETMSG_SESS_FIELD_TEAM => {
            if set {
                r.mTeam = v as u32;
            }
            r.mTeam as i64
        }
        EE_NETMSG_SESS_FIELD_CITIZENS => {
            if set {
                r.mStartingCitizens = v as u32;
            }
            r.mStartingCitizens as i64
        }
        EE_NETMSG_SESS_FIELD_TRANSFER_ID => {
            if set {
                r.mTransferID = v as u32;
            }
            r.mTransferID as i64
        }
        EE_NETMSG_SESS_FIELD_LOCAL => {
            if set {
                r.mIsLocal = v != 0;
            }
            r.mIsLocal as i64
        }
        EE_NETMSG_SESS_FIELD_READY => {
            if set {
                r.mIsReady = v != 0;
            }
            r.mIsReady as i64
        }
        EE_NETMSG_SESS_FIELD_B36 => {
            if set {
                r.mB36 = v != 0;
            }
            r.mB36 as i64
        }
        _ => {
            if set {
                r.mEngine = v as u32;
            }
            r.mEngine as i64
        }
    }
}

fn lock(f: &session_objs::Frame, v: &[i64; 8]) -> i64 {
    let on = v[1] != 0;
    use session_objs::SessionLock;
    let kind = match v[0] {
        EE_NETMSG_SESS_LOCK_CT => {
            let server = n(f).server;
            if on {
                ee_net::net::ffi_server::ee_net_sv_lock_send_communications_tick(server);
            } else {
                ee_net::net::ffi_server::ee_net_sv_unlock_send_communications_tick(server);
            }
            return 0;
        }
        EE_NETMSG_SESS_LOCK_OPTIONS_WRITE => {
            super::entry_options_write_lock(on);
            return 0;
        }
        EE_NETMSG_SESS_LOCK_WORLD_WRITE => {
            super::world_write_lock(on);
            return 0;
        }
        EE_NETMSG_SESS_LOCK_PING => {
            n(f).sv_set(EeNetSvSet::Ping, !on as u32);
            return 0;
        }
        EE_NETMSG_SESS_LOCK_SEARCH => SessionLock::Search,
        EE_NETMSG_SESS_LOCK_ATTEMPT => SessionLock::Attempt,
        EE_NETMSG_SESS_LOCK_FAST => SessionLock::Fast,
        _ => {
            let sec = super::records::g_physics_rts().mServerMessageQueueLock.as_ref().expect("live server queue lock");
            if on {
                sec.enter();
            } else {
                sec.leave();
            }
            return 0;
        }
    };
    session_objs::session_lock(f.comms, kind, on);
    0
}

fn fact(f: &session_objs::Frame, v: &[i64; 8]) -> i64 {
    match v[0] {
        // EEIsMultiplayerGame(true)
        EE_NETMSG_SESS_FACT_MULTIPLAYER_GAME => lobby_options().mIsMultiplayer as i64,
        EE_NETMSG_SESS_FACT_OPTIONS_MULTIPLAYER => lobby_options().mIsMultiplayer as i64,
        EE_NETMSG_SESS_FACT_LOAD_TYPE => lobby_options().mLoadType as i64,
        EE_NETMSG_SESS_FACT_GAME_STATE => n(f).sv_get(EeNetSvGet::GameState) as u8 as i64,
        EE_NETMSG_SESS_FACT_DEFAULT_COLOR => super::globals::get!(gDefaultPlayerColors)[v[1] as usize] as i64,
        EE_NETMSG_SESS_FACT_CITIZENS_DEFAULT => session_objs::citizens_default(),
        EE_NETMSG_SESS_FACT_VERSION_MATCH => sd::mbs_equal(&f.version, &sd::game_version()) as i64,
        EE_NETMSG_SESS_FACT_BINARY_CHECKSUM => super::globals::get!(gBinaryChecksum) as i64,
        EE_NETMSG_SESS_FACT_CURRENT_CT => n(f).current_ct() as i64,
        EE_NETMSG_SESS_FACT_CTS_IN_PHYSICS => net::global().get(EeNetCommsField::CtsProcessed) as i64,
        EE_NETMSG_SESS_FACT_HUMANS => net::global().get(EeNetCommsField::NumHumanPlayers) as u8 as i64,
        EE_NETMSG_SESS_FACT_MP_SESSION => (n(f).get(EeNetCommsField::IsMultiplayerSession) != 0) as i64,
        EE_NETMSG_SESS_FACT_PLAYER_NUMBER => n(f).get(EeNetCommsField::PlayerNumber) as i64,
        EE_NETMSG_SESS_FACT_CURRENT_PT => ee_net::net::ffi_client::ee_net_cl_current_physics_tick(n(f).client) as i64,
        EE_NETMSG_SESS_FACT_MY_SEND_TO_SLOT => ee_net::net::ffi_client::ee_net_cl_my_send_to_slot(n(f).client) as i64,
        EE_NETMSG_SESS_FACT_NUM_PLAYERS => n(f).sv_get(EeNetSvGet::NumberOfPlayers) as u8 as i64,
        EE_NETMSG_SESS_FACT_WORLD_PLAYERS => super::message::num_players() as i64,
        EE_NETMSG_SESS_FACT_TIME => i64::from(ee_base::time::ee_time_get()),
        EE_NETMSG_SESS_FACT_WON => 0,
        EE_NETMSG_SESS_FACT_SCREEN_ACTIVE => {
            crate::gamecpp::records::world(super::message::world()).mGameScreenActive as i64
        }
        EE_NETMSG_SESS_FACT_ENGINE_CHOICES => crate::cp_engine::ee_cp_engine_choice_count() as u32 as i64,
        // the original looked the form up first (v2 0) or the current form first: the same answer
        EE_NETMSG_SESS_FACT_FORM_IS_CURRENT => sd::form_is_current(v[1]) as i64,
        EE_NETMSG_SESS_FACT_FORM_VISIBLE => sd::form_visible(v[1]) as i64,
        EE_NETMSG_SESS_FACT_SEND_TO_SLOT => ee_gamecpp_server_send_to_slot(v[1] as u8) as i64,
        // GetPlayerSendToSlot: the world player's network slot, 0xff when the player is not present
        _ => session_objs::player_send_to_slot(v[1] as u8) as i64,
    }
}

fn reg(f: &mut session_objs::Frame, v: &[i64; 8]) -> i64 {
    let (r, kind, x) = (v[0] as usize, v[1], v[2]);
    let slots = &mut f.registers;
    match kind {
        EE_NETMSG_SESS_REG_LOAD_OPTIONS | EE_NETMSG_SESS_REG_LOAD_LOBBY => {
            super::global_objects::with_lobby_options(|options| {
                let (fields, name) = options.lobby_slot_mut(x as usize);
                slots[r].fields = *fields;
                slots[r].name = name.bytes().to_vec();
            });
        }
        EE_NETMSG_SESS_REG_LOAD_REG => slots[r] = slots[x as usize].clone(),
        EE_NETMSG_SESS_REG_STORE_OPTIONS | EE_NETMSG_SESS_REG_STORE_LOBBY => {
            super::global_objects::with_lobby_options(|options| {
                let (fields, name) = options.lobby_slot_mut(x as usize);
                *fields = slots[r].fields;
                name.assign_bytes(&slots[r].name);
            });
        }
        EE_NETMSG_SESS_REG_GET | EE_NETMSG_SESS_REG_SET => {
            return player_field(&mut slots[r].fields, x, kind == EE_NETMSG_SESS_REG_SET, v[3]);
        }
        EE_NETMSG_SESS_REG_NAME_CLEAR => slots[r].name.clear(),
        EE_NETMSG_SESS_REG_NAME_COPY => slots[r].name = slots[x as usize].name.clone(),
        EE_NETMSG_SESS_REG_NAME_ICMP => return sd::mbs_iequal(&slots[r].name, &slots[x as usize].name) as i64,
        EE_NETMSG_SESS_REG_NAME_EQ => return sd::mbs_equal(&slots[r].name, &slots[x as usize].name) as i64,
        EE_NETMSG_SESS_REG_NAME_FROM_MSG => slots[r].name = super::mrecord::string(x as P).to_vec(),
        _ => {
            let _world = super::WorldReadGuard::acquire();
            return sd::mbs_iequal(&slots[r].name, &super::player_name(x as P)) as i64;
        }
    }
    0
}

fn send(f: &session_objs::Frame, v: &[i64; 8]) -> i64 {
    match v[0] {
        EE_NETMSG_SESS_SEND_RESPONSE => {
            let server = f.comms;
            session_objs::send_connection_response(
                server,
                v[1] as u8 as i64,
                v[2] as i32 as i64,
                v[3] as u8 as i64,
                v[4] as u8 as i64,
                v[5] != 0,
            );
            0
        }
        EE_NETMSG_SESS_SEND_LOCAL_RESPONSE => {
            let response = sd::new_connection_response(f.comms, v[1], v[2], v[3]);
            n(f).local_input(response, v[4] as u8);
            0
        }
        EE_NETMSG_SESS_SEND_FULL_OPTIONS => {
            let message = super::mrecord::new_full_options();
            net::global().local_input(message, v[1] as u8);
            0
        }
        EE_NETMSG_SESS_SEND_PLAYER_INFO => {
            let player = &f.registers[v[1] as usize];
            let info = super::mrecord::new_full_player(&player.fields, &player.name);
            if v[3] != 0 {
                crate::lle::nemsg::set_originating_slot(info as usize, session_objs::SLOT_SERVER);
            }
            n(f).local_input(info, v[2] as u8);
            0
        }
        EE_NETMSG_SESS_SEND_NEW_RECORD => {
            // the values' count (0, 2, 3, else 4)
            let n = match v[2] {
                0 | 2 | 3 => v[2] as usize,
                _ => 4,
            };
            let values: Vec<_> = v[3..3 + n].iter().map(|&x| super::mrecord::EeGamecppMrValue::integer(x)).collect();
            super::mrecord::new_record(v[1] as u8, &values) as i64
        }
        EE_NETMSG_SESS_SEND_PING_STAT => {
            session_objs::send_ping_stat(f.comms, v[1] as u8 as i64, f32::from_bits(v[2] as u32));
            0
        }
        EE_NETMSG_SESS_SEND_SLOT_INFO => {
            // player v1 at send-to slot v2: the host's address, none, a client's
            let (index, slot) = (v[1] as u8 as i64, v[2] as u8 as i64);
            let message = if slot == SS_SLOT_SERVER {
                sd::new_slot_info(index as u8, slot as u8, sd::local_address(f.protocol))
            } else {
                let address = WStr::new();
                if slot != SS_SLOT_NONE {
                    sd::client_address(f.comms, slot as u8, address.0);
                }
                sd::new_slot_info(index as u8, slot as u8, address.0)
            };
            net::global().local_input(message, SS_SLOT_NONE as u8);
            0
        }
        // new NEMRecord(kNetMessagePhysicsTick, {the five members})
        EE_NETMSG_SESS_SEND_PHYSICS_TICK => {
            let values = [v[1] as u32, v[2] as u32, v[3] as u32, v[4] as u32, v[5] as u32];
            crate::lle::nemsg::make_fixed(NEMessageID::kNetMessagePhysicsTick as u8, &values) as i64
        }
        // ProcessLocalUserInput(new NEMRecord(kNetMessagePlayerConnectionCheckResponse, {id}), kSlotNone)
        _ => {
            let id = v[1] as u32;
            let response =
                crate::lle::nemsg::make_fixed(NEMessageID::kNetMessagePlayerConnectionCheckResponse as u8, &[id]);
            n(f).local_input(response, 0xff);
            0
        }
    }
}

fn message(f: &session_objs::Frame, v: &[i64; 8]) -> i64 {
    let m = v[1];
    match v[0] {
        EE_NETMSG_SESS_MSG_TYPE => i64::from(crate::lle::nemsg::message_type(m as P)),
        EE_NETMSG_SESS_MSG_ORIGIN => i64::from(crate::lle::nemsg::originating_slot(m as P)),
        EE_NETMSG_SESS_MSG_FOR_SLOT => i64::from(crate::lle::nemsg::for_specific_slot(m as P)),
        // NEMRecord::Value(member)
        EE_NETMSG_SESS_MSG_NE_VALUE => crate::lle::netrecord::value(m as usize, v[2] as u32) as i64,
        EE_NETMSG_SESS_MSG_INPUT_COUNT => crate::lle::netrecord::input_count(m as usize) as i64,
        EE_NETMSG_SESS_MSG_INPUT => {
            // GetPlayerInput(index, out): out set when it is found
            let mut input = 0usize;
            let index = v[2] as u32;
            if crate::lle::netrecord::player_input(m as usize, index, &mut input) != 0 {
                input = 0;
            }
            input as i64
        }
        EE_NETMSG_SESS_MSG_REFERENCE => {
            crate::lle::nemsg::reference(m as usize);
            0
        }
        EE_NETMSG_SESS_MSG_DEREFERENCE => {
            crate::lle::nemsg::release(m as P);
            0
        }
        EE_NETMSG_SESS_MSG_EXECUTE => {
            let _world = super::WorldReadGuard::acquire();
            crate::lle::nemsg::execute(m as P);
            0
        }
        EE_NETMSG_SESS_MSG_SET_FAST_ID => {
            // SAFETY: a live game message's selection id
            super::mrecord::set_fast_id(m as P, v[2] as u8);
            0
        }
        // EEGameMessageCast(message) != NULL: a game type's message
        EE_NETMSG_SESS_MSG_IS_GAME => (m != 0 && crate::lle::nemsg::is_game(m as usize)) as i64,
        EE_NETMSG_SESS_MSG_QUEUE => {
            crate::rts::physics::server_queue_push(super::globals::get!(gPhysics) as usize, m as usize);
            0
        }
        EE_NETMSG_SESS_MSG_LOG_RESPONSE => {
            ee_net::net::ffi_server::ee_net_sv_log_response(n(f).server, m as usize);
            0
        }
        EE_NETMSG_SESS_MSG_LOCAL => {
            n(f).local_input(m as P, v[2] as u8);
            0
        }
        EE_NETMSG_SESS_MSG_BROADCAST => {
            crate::lle::nemsg::set_originating_slot(m as usize, session_objs::SLOT_SERVER);
            ee_net::net::ffi_server::ee_net_sv_broadcast_message(n(f).server, m as usize);
            0
        }
        EE_NETMSG_SESS_MSG_SEND_ALL => {
            crate::lle::nemsg::set_originating_slot(m as usize, session_objs::SLOT_SERVER);
            ee_net::net::ffi_server::ee_net_sv_send_message_to_all(n(f).server, m as usize, false);
            {
                crate::lle::nemsg::release(m as P);
                0
            }
        }
        _ => {
            session_objs::take_connection_request(f.comms, m as P);
            0
        }
    }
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

fn ui(f: &session_objs::Frame, v: &[i64; 8]) -> i64 {
    match v[0] {
        EE_NETMSG_SESS_UI_LOBBY_PLAYER => super::msg_direct::ui_lobby_update_player(v[1], 8),
        EE_NETMSG_SESS_UI_ACTION_REMOVE => post(super::app_direct::remove_player_action(v[1] as u8, v[2] != 0)),
        EE_NETMSG_SESS_UI_ACTION_BOOT => post(super::app_direct::boot_client_action(v[1] as i32)),
        EE_NETMSG_SESS_UI_ACTION_MIGRATION => post(super::app_direct::server_migration_action()),
        EE_NETMSG_SESS_UI_PAUSE_EVENT => {
            let event = sd::new_screen_event(crate::screens::main_game::EE_SCREENS_MG_PAUSE);
            super::msg_direct::ui_post_event(event);
            crate::screens::game_event::release(event);
        }
        EE_NETMSG_SESS_UI_DISPLAY => display(v[1], v[2] != 0, v[3] != 0),
        EE_NETMSG_SESS_UI_CHAT_PLAYER => {
            // the game's line about player v2 (string v1 formats its name)
            let (text, format, name) = (WStr::new(), WStr::new(), WStr::new());
            wstr::resource(format.0, v[1]);
            sd::sprintf(text.0, &wstr::bytes(format.0), &[Arg::Text(&super::player_name(v[2] as P))]);
            wstr::resource(name.0, SS_IDS_MSG_GAME);
            wstr::add_chat_game_line(text.0, name.0);
        }
        EE_NETMSG_SESS_UI_CHAT_TEXT => {
            let text = WStr::new();
            wstr::resource(text.0, v[1]);
            wstr::add_chat(text.0);
        }
        EE_NETMSG_SESS_UI_CLOSE_FORM => super::msg_direct::ui_close_form(),
        EE_NETMSG_SESS_UI_OPEN_FORM => sd::ui_open_form(v[1]),
        EE_NETMSG_SESS_UI_PUSH_FORM => sd::push_form(v[1]),
        // the cancel-game callback (its argument not read) posts the same
        EE_NETMSG_SESS_UI_CANCEL_GAME | EE_NETMSG_SESS_UI_CANCEL_CALLBACK => sd::ui_cancel_game(),
        EE_NETMSG_SESS_UI_LOBBY_FORM => sd::ui_lobby_form(),
        EE_NETMSG_SESS_UI_HOST_MIGRATED => sd::ui_host_migrated(),
        EE_NETMSG_SESS_UI_TRANSFER => sd::ui_transfer(v[1], v[2]),
        EE_NETMSG_SESS_UI_CONNECT_STATUS => sd::lobby_connect_status(v[1] != 0),
        EE_NETMSG_SESS_UI_RETRY => {
            // the connecting box with the retries ("%s Retry: %ld times")
            let format = WStr::new();
            wstr::resource(format.0, v[1]);
            let tries = ee_net::net::ffi_client::ee_net_cl_num_connection_trys(n(f).client);
            let mut line = wstr::bytes(format.0);
            line.extend_from_slice(format!(" Retry: {} times", tries as i32).as_bytes());
            sd::display_message(&line, false, false);
        }
        EE_NETMSG_SESS_UI_LEAVE => {
            // back to the game list, the reason shown (with the host's version and ours) or the boot posted, then
            // disconnected
            let (text, format) = (WStr::new(), WStr::new());
            if v[2] == EE_NETMSG_SESS_LEAVE_BOOT {
                post(super::app_direct::boot_client_action(v[1] as i32));
            } else if v[2] != EE_NETMSG_SESS_LEAVE_QUIET {
                super::msg_direct::ui_close_form();
                wstr::resource(format.0, v[1]);
                let versions = v[2] == EE_NETMSG_SESS_LEAVE_SHOW_VERSIONS;
                if versions {
                    let host = crate::lle::netrecord::string(v[3] as P, 4);
                    let ours = sd::game_version();
                    sd::sprintf(text.0, &wstr::bytes(format.0), &[Arg::Text(&host), Arg::Text(&ours)]);
                }
                let shown = if versions { text.0 } else { format.0 };
                sd::display_message(&wstr::bytes(shown), false, true);
            }
            ee_net::net::ffi_client::ee_net_cl_disconnect(n(f).client);
        }
        _ => {
            let player = &f.registers[v[2] as usize].fields;
            ee_gamecpp_client_slot_update(v[1] as u8, player);
        }
    }
    0
}

fn sound(v: &[i64; 8]) {
    if v[0] == 0 {
        // the server's: loaded and played
        if sd::server_sound_load(v[1] != 0) != u32::MAX {
            sd::server_sound_play();
        }
    } else {
        sd::load_session_sound(v[0] == 1);
    }
}

fn world(v: &[i64; 8]) -> i64 {
    let pl = v[1] as P;
    match v[0] {
        EE_NETMSG_SESS_WORLD_PLAYER => crate::gamecpp::records::g_player(v[1] as usize) as i64,
        EE_NETMSG_SESS_WORLD_PLAYER_BY_SLOT => super::message::player_by_slot(v[1]) as i64,
        // StartGame checks slotless players after physics starts. Only the kind lookup
        // enters World here. Keep the send thread's raw RTS field reads nonblocking.
        EE_NETMSG_SESS_WORLD_IS_HUMAN => {
            let _world = super::WorldReadGuard::acquire();
            i64::from(crate::gamecpp::records::player_is_human(pl))
        }
        EE_NETMSG_SESS_WORLD_SLOT => prts(pl).mSlot as i64,
        EE_NETMSG_SESS_WORLD_HAS_HUMAN => (!pobj(pl).mHumanPlayer.is_null()) as i64,
        EE_NETMSG_SESS_WORLD_ID => prts(pl).mPlayerID as i64,
        _ => {
            let _world = super::WorldReadGuard::acquire();
            match v[0] {
                EE_NETMSG_SESS_WORLD_SET_SLOT => {
                    prts(pl).mSlot = v[2] as u8;
                }
                EE_NETMSG_SESS_WORLD_SET_FIREWALL => {
                    super::message::pfields(pl).mBehindFirewall = v[2] != 0;
                }
                // the player's mHumanName = the message's mString
                EE_NETMSG_SESS_WORLD_NAME_FROM_MSG => {
                    let name = std::ptr::addr_of_mut!(
                        super::records::ref_mut(ee_sim::units::player_objects::names_of(pl as u64)).mHumanName
                    ) as P;
                    super::wstr::assign(name, &super::mrecord::string(v[2] as P));
                }
                // gWorld.GetPlayer(player)->mSlot = slot
                EE_NETMSG_SESS_WORLD_RECONNECT => {
                    super::message::prts(crate::gamecpp::records::g_player(v[1] as usize)).mSlot = v[2] as u8;
                }
                EE_NETMSG_SESS_WORLD_REMOVE => {
                    super::world::ee_gamecpp_world_remove_disconnected(
                        super::records::g_world() as *mut c_void,
                        v[1] as u32,
                    );
                }
                _ => {
                    use ee_sim::units::player_body::{
                        game::ee_units_player_body, EE_UNITS_PLAYER_DO_EXECUTE_SELECTION,
                    };
                    let cur = super::records::world_current_player(super::records::g_world());
                    // SAFETY: the current player; the selection message
                    ee_units_player_body(
                        cur as *mut c_void,
                        EE_UNITS_PLAYER_DO_EXECUTE_SELECTION,
                        v[1] as u64,
                        0,
                        0,
                        0.0,
                    );
                }
            }
            0
        }
    }
}

/// A header's versions set to the game's (`kSaveGameMajorVersion`, `kSaveGameMinorVersion`).
fn set_header_versions(header: P) {
    let (major, minor) = (super::global_objects::kSaveGameMajorVersion, super::global_objects::kSaveGameMinorVersion);
    let f = super::records::ref_mut(super::persist_parts::hdr(header));
    f.mMajorVersion = major;
    f.mMinorVersion = minor;
}

/// Load type v1's file (the map type) sent to lobby slot v2's client (a saved game or a scenario).
fn xfer_game_file(f: &session_objs::Frame, load_type: i64, slot: i64) {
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

fn comms(f: &mut session_objs::Frame, v: &[i64; 8]) {
    use ee_net::net::ffi_server as sv;
    match v[0] {
        EE_NETMSG_SESS_COMMS_SET_CT => net::global().set_current_ct(v[1] as u32),
        EE_NETMSG_SESS_COMMS_SET_CTS_IN_PHYSICS => net::global().set(EeNetCommsField::CtsProcessed, v[1] as u32),
        EE_NETMSG_SESS_COMMS_INCREMENT_CTS => net::global().increment_cts(),
        EE_NETMSG_SESS_COMMS_SET_MP_SESSION => {
            net::global().set(EeNetCommsField::IsMultiplayerSession, (v[1] != 0) as u32);
        }
        EE_NETMSG_SESS_COMMS_SET_HUMANS => n(f).set(EeNetCommsField::NumHumanPlayers, v[1] as u8 as u32),
        EE_NETMSG_SESS_COMMS_SET_PT => {
            ee_net::net::ffi_client::ee_net_cl_set_current_physics_tick(n(f).client, v[1] as u32);
        }
        EE_NETMSG_SESS_COMMS_REGISTER => sv::ee_net_sv_register_slot(n(f).server, v[1] as u8),
        EE_NETMSG_SESS_COMMS_UNREGISTER => sv::ee_net_sv_unregister_slot(n(f).server, v[1] as u8),
        EE_NETMSG_SESS_COMMS_SEND_TO_CLEAR => send_to_clear(),
        EE_NETMSG_SESS_COMMS_SEND_TO_INSERT => send_to_insert(v[1] as u8, v[2] as u8),
        EE_NETMSG_SESS_COMMS_SEND_TO_ERASE => send_to_erase(v[1] as u8),
        EE_NETMSG_SESS_COMMS_ABORT_XFER => sv::ee_net_sv_abort_xfer(n(f).server, v[1] as u32),
        EE_NETMSG_SESS_COMMS_REMOVE_IN_PROGRESS => {
            sv::ee_net_sv_remove_player_from_game_in_progress(n(f).server, v[1] as u8, v[2] != 0, false, v[3] != 0);
        }
        EE_NETMSG_SESS_COMMS_XFER_GAME_FILE => xfer_game_file(f, v[1], v[2]),
        EE_NETMSG_SESS_COMMS_START_GAME => sv::ee_net_sv_set_event(n(f).server, sv::EeNetSvEvent::StartGame),
        EE_NETMSG_SESS_COMMS_PAUSE_GAME => sv::ee_net_sv_pause_game(n(f).server, true),
        EE_NETMSG_SESS_COMMS_BECOME_CLIENT => {
            // the host removed: the server deleted, a client in its place
            let host = net::global();
            host.sv_set(EeNetSvSet::Ping, 0);
            // ResetXfer: protocol 0's reset of the published server's transfer
            let (protocol, published) = (sv::ee_net_sv_protocol(host.server), sv::ee_net_sv_server(host.server));
            ee_net::net::ffi_protocol::ee_net_pr_reset(protocol, published, true, 0);
            sv::ee_net_sv_unregister_slot(n(f).server, SS_SLOT_SERVER as u8);
            sv::ee_net_sv_register_slot(n(f).server, SS_SLOT_SERVER as u8);
            if net::present() {
                super::comm_delete(false);
                super::entry_new_client();
                ee_net::net::ffi_client::ee_net_cl_start_threads(net::global().client);
            }
        }
        EE_NETMSG_SESS_COMMS_LOWEST_CTS => {
            sv::ee_net_sv_set_message_manager_lowest_cts(net::global().server, v[1] as u32);
        }
        EE_NETMSG_SESS_COMMS_DISCONNECT => {
            ee_net::net::ffi_client::ee_net_cl_disconnect(n(f).client);
        }
        EE_NETMSG_SESS_COMMS_LOCAL_OUT => super::globals::set!(gLocalPlayerOut, v[1] != 0),
        EE_NETMSG_SESS_COMMS_SLEEP => ee_base::plat_core::time::PlatSleep(v[1] as u32),
        _ => {
            // protocol 0 into the frame (the slot info's local address)
            protocol_0(&mut f.protocol);
        }
    }
}

/// `NEProtocol::GetProtocol(0, out)` (`out` kept past the end).
fn protocol_0(out: &mut P) {
    let mut p: usize = 0;
    if ee_net::net::ffi_protocol::ee_net_pr_get(0, &mut p) == 0 {
        *out = p as P;
    }
}

fn start(v: &[i64; 8]) {
    if v[0] == EE_NETMSG_SESS_START_PREP {
        // the offset start time, the physics' draw, the protocol's status
        let mut protocol: P = 0;
        // gWorld.mStartTime = the start message's first member
        let start = crate::lle::netrecord::value(v[1] as usize, 0) as u32;
        crate::gamecpp::records::world(crate::gamecpp::records::g_world()).mStartTime = start as i32;
        // gPhysics->GetRandom(0L, 0x7fffffffL) (a draw)
        #[cfg(not(test))]
        {
            let physics = super::globals::get!(gPhysics);
            // SAFETY: the live physics
            crate::rts::physics::physics_random_range(physics as usize, (0, 0x7fff_ffff));
        }
        protocol_0(&mut protocol);
        ee_net::net::ffi_protocol::ee_net_pr_status(protocol);
    } else if v[0] == EE_NETMSG_SESS_START_RESUME {
        super::globals::graphics_post_resume();
        while crate::rts::graphics::is_paused() {
            ee_base::plat_core::time::PlatSleep(1);
        }
    } else {
        super::msg_direct::physics_post(0x404);
        while !crate::gamecpp::records::g_physics_rts().timer_running() {
            ee_base::plat_core::time::PlatSleep(1);
        }
        super::msg_direct::main_form_set_ui_state(0);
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

    fn op(&mut self, op: u32, v: [i64; 8]) -> i64 {
        match op {
            EE_NETMSG_SESS_OP_LOCK => lock(self, &v),
            EE_NETMSG_SESS_OP_FACT => fact(self, &v),
            EE_NETMSG_SESS_OP_SELF_GET => member(self, v[0], v[1], false, 0),
            EE_NETMSG_SESS_OP_SELF_SET => member(self, v[0], v[1], true, v[2]),
            EE_NETMSG_SESS_OP_REG => reg(self, &v),
            EE_NETMSG_SESS_OP_SEND => send(self, &v),
            EE_NETMSG_SESS_OP_MSG => message(self, &v),
            EE_NETMSG_SESS_OP_UI => ui(self, &v),
            // The original EE1 network service is absent in AoC.
            EE_NETMSG_SESS_OP_WON => 0,
            EE_NETMSG_SESS_OP_SOUND => {
                sound(&v);
                0
            }
            EE_NETMSG_SESS_OP_WORLD => world(&v),
            EE_NETMSG_SESS_OP_COMMS => {
                comms(self, &v);
                0
            }
            _ => {
                start(&v);
                0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_registers_copy_names_and_fields_without_sharing_their_storage() {
        let mut frame = session_objs::Frame::new(0, true);
        let incoming = EE_NETMSG_SESS_R_IN;
        let player = EE_NETMSG_SESS_R_PLAYER;
        let other = EE_NETMSG_SESS_R_OTHER;
        frame.registers[incoming as usize].name = b"Player".to_vec();
        frame.registers[incoming as usize].fields.mTeam = 3;
        let mut op = |r, code, arg| frame.op(EE_NETMSG_SESS_OP_REG, [r, code, arg, 0, 0, 0, 0, 0]);
        op(player, EE_NETMSG_SESS_REG_LOAD_REG, incoming);
        op(other, EE_NETMSG_SESS_REG_NAME_COPY, player);
        op(player, EE_NETMSG_SESS_REG_NAME_CLEAR, 0);
        assert_eq!(op(other, EE_NETMSG_SESS_REG_NAME_EQ, incoming), 1);
        assert_eq!(op(player, EE_NETMSG_SESS_REG_NAME_EQ, incoming), 0);
        assert_eq!(frame.registers[player as usize].fields.mTeam, 3);
        assert_eq!(frame.registers[other as usize].fields.mTeam, 0);
    }

    #[test]
    fn the_player_fields_read_and_write_as_the_cpp_did() {
        let mut r = EeAppOptionsPlayerFields::default();
        assert_eq!(player_field(&mut r, EE_NETMSG_SESS_FIELD_TYPE, true, 2), 2);
        assert_eq!(r.mType, 2);
        let bits = 0.25f32.to_bits() as i64;
        assert_eq!(player_field(&mut r, EE_NETMSG_SESS_FIELD_PING, true, bits), bits);
        assert_eq!(r.mPing, 0.25);
        assert_eq!(player_field(&mut r, EE_NETMSG_SESS_FIELD_READY, true, 7), 1);
        assert!(r.mIsReady);
        assert_eq!(player_field(&mut r, EE_NETMSG_SESS_FIELD_LOADED_TYPE, true, -1), -1);
        // the default is the engine (the port's member)
        assert_eq!(player_field(&mut r, 99, true, 3), 3);
        assert_eq!(r.mEngine, 3);
        assert_eq!(player_field(&mut r, EE_NETMSG_SESS_FIELD_TEAM, false, 9), 0);
    }

    #[test]
    fn the_members_pick_the_server_or_the_client() {
        assert!(server_member(EE_NETMSG_SESS_SELF_HAS_LEFT, true));
        assert!(!server_member(EE_NETMSG_SESS_SELF_HAS_LEFT, false));
        assert!(!server_member(EE_NETMSG_SESS_SELF_FAST_ID, false));
        assert!(server_member(EE_NETMSG_SESS_SELF_LAG_MASK, false));
        assert!(server_member(EE_NETMSG_SESS_SELF_VOTED, false));
        assert!(!server_member(EE_NETMSG_SESS_SELF_UI_SLOT, true));
        assert!(!server_member(1000, true));
    }

    #[test]
    fn the_members_read_and_write_as_their_types() {
        let (mut b, mut c, mut s) = (false, 0u8, 0u16);
        assert_eq!(rw_bool(&mut b, true, 5), 1);
        assert_eq!(rw_bool(&mut b, false, 0), 1);
        assert_eq!(rw_u8(&mut c, true, 0x1ff), 0xff);
        assert_eq!(rw_u16(&mut s, true, 0x1_0002), 2);
        assert_eq!(rw_u16(&mut s, false, 9), 2);
    }
}
