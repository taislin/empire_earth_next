//! The game's lock-step server and client (`EEServer.cpp`, `EEClient.cpp`; game messages round 6): the connection
//! handling (the join request's refusals and acceptance, the boots, the removals), the lobby's slots and players, the
//! communications ticks' inputs, the edict votes, the laggers, the slot info, the host migration's restart and the
//! client responses. The host provides the world, lobby, UI and engine calls.
//!
//! Each session keeps private copies of its lobby players. A new connection
//! brings its own name and version and cannot overwrite a nested call's slots.

use crate::app::options_fields::EeAppOptionsPlayerFields;
use crate::netmsg::records::EE_NETMSG_RECORD_BYTES;

/// Session synchronization points. Pausing ping is paired with restarting it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    CommunicationsTick,
    WriteOptions,
    WriteWorld,
    Ping,
    SlotSearch,
    Removal,
    FastSelection,
    PhysicsQueue,
}
/// The fields and the name must travel together when copying lobby slots.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct LobbyPlayer {
    pub fields: EeAppOptionsPlayerFields,
    pub name: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Leave {
    Show,
    Versions,
    Boot,
    Quiet,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ConnectionReply {
    pub slot: u8,
    pub error: i32,
    pub send_to: u8,
    pub lobby_slot: u8,
    pub unregister: bool,
}

pub struct ResponseSlots {
    pub send_to: i64,
    pub lobby: i64,
    pub origin: u8,
}

// ---- the strings and codes ----
const IDS_PLAYER_NAME_ALREADY_EXIST_IN_GAME: i64 = 10001;
const IDS_NO_OPEN_SLOTS_LEFT_IN_GAME: i64 = 10002;
const IDS_SERVER_HAS_REMOVED_YOU_FROM_GAME: i64 = 10007;
const IDS_TO_JOIN_THIS_GAME_YOU: i64 = 10008;
const IDS_HOST_OF_THIS_GAME_HAS_GONE: i64 = 10011;
const IDS_COULD_NOT_CONNECT_TO_SELECTED: i64 = 10012;
const IDS_FILE_TRANSFER_FAILED: i64 = 10064;
const IDS_GAME_IS_IN_PROGRESS: i64 = 10065;
const IDS_ONE_OR_MORE_OF_YOUR_FILES: i64 = 30445;
const IDS_PLAYER_HAS_DROPPED_OUT_OF_GAME: i64 = 30612;
const IDS_HOST_IS_NOT_RESPONDING_PLEASE_WAIT: i64 = 30621;
const IDS_NEW_HOST_ESTABLISHED: i64 = 30634;
const IDS_PLAYER_IS_OUT_OF_SYNCH: i64 = 31708;
const IDS_HOST_IS_OUT_OF_SYNCH: i64 = 31709;
const IDS_YOU_ARE_OUT_OF_SYNCH: i64 = 31710;
const IDS_YOU_HAVE_BEEN_BOOTED_DUE: i64 = 31711;
const IDS_CONNECTING_TO_SERVER: i64 = 31848;

const CONNECTION_PLAYER_JOINED: i64 = 0;
const CONNECTION_ACCEPTED: i64 = 1;
const CONNECTION_NAME_IN_USE: i64 = 2;
const CONNECTION_GAME_FULL: i64 = 3;
const CONNECTION_VERSION_MISMATCH: i64 = 4;
const CONNECTION_REMOVED_BY_HOST: i64 = 5;
const CONNECTION_GAME_EXITING: i64 = 6;
const CONNECTION_HOST_GONE: i64 = 7;
const CONNECTION_BAD_CHECKSUM: i64 = 8;
const CONNECTION_GAME_IN_PROGRESS: i64 = 9;
const CONNECTION_GAME_IN_PROGRESS_AS_SENT: i64 = 0x2751;

const SLOT_SERVER: u8 = 0xfe;
const SLOT_NONE: u8 = 0xff;
const FORM_MAIN_GAME: i64 = 11;
const FORM_LOBBY: i64 = 26;

// the message types read here
const NE_CONNECTION_REQUEST: u8 = 0x22;
const NE_CONNECTION_RESPONSE: u8 = 0x23;
const NE_DISCONNECTION: u8 = 0x24;
const NE_COMMUNICATIONS_TICK: u8 = 0x26;
const NE_CONNECTION_CHECK: u8 = 0x29;
const NE_CONNECTION_CHECK_RESPONSE: u8 = 0x2a;
const NE_START_GAME: u8 = 0x2d;
const NE_RECONNECTION_REQUEST: u8 = 0x37;
const NE_RECONNECTION_RESPONSE: u8 = 0x38;
const NE_REQUEST_PAUSE: u8 = 0x39;
const NE_XFER_STATUS: u8 = 0x3c;
const MSG_EDICT_PROPOSAL: u8 = 0x41;
const MSG_EDICT_VOTE: u8 = 0x42;
const MSG_NEW_EDICT_ENACTED: u8 = 0x43;
const MSG_FULL_PLAYER_INFORMATION: u8 = 0x5b;
const MSG_GAME_OPTIONS: u8 = 0x60;
const MSG_TOGGLE_DAY_NIGHT: u8 = 0x62;
const MSG_SNAP_TO_DAYLIGHT: u8 = 0x63;
const MSG_LOAD_OR_SAVE: u8 = 0x64;
const MSG_PLAYER_SLOT_INFO: u8 = 0x6a;
const MSG_MIGRATION_SLOT_INFO: u8 = 0x7c;
const MSG_GAME_RESTARTING: u8 = 0x91;
const MSG_LOAD_MAIN_SCREEN_RESPONSE: u8 = 0x98;
const MSG_LOAD_OR_SAVE_RESPONSE: u8 = 0x9a;
const MSG_START_LOADING_RESPONSE: u8 = 0x5e;
const MSG_LAG_STATUS: u8 = 0xa8;
const MSG_PLAYER_INFORMATION: u8 = 0xaa;

/// The selection messages: they take a new selection id and run at once (`PrepareLocalInput`, `HandleUserInput`).
const SELECTION_TYPES: [u8; 11] = [0x48, 0x49, 0x4a, 0x4b, 0x4e, 0x4f, 0x50, 0x76, 0x82, 0x84, 0x96];

use crate::records::{EeClientFields, EeServerFields};
pub fn server_record() -> EeServerFields {
    EeServerFields {
        mVoted: [false; 256],
        mVoteEdict: 0,
        mYesVotes: 0,
        mNoVotes: 0,
        mLagMask: 0,
        mNumVotes: 0,
        mNumLoadResponses: 0,
        mLoadState: 0,
        mNumDroppedLoaders: 0,
        mFastSelection: [0; 16],
        mU348: 0,
        mFastSelectionID: 0,
        mIsExecutingSelection: false,
        mIsMigrating: false,
        mHasLeftGame: false,
    }
}

pub fn client_record() -> EeClientFields {
    EeClientFields {
        mHasLeftGame: false,
        mUISlotNumber: 0,
        mFastSelection: [0; 16],
        mUF2: 0,
        mFastSelectionID: 0,
        mIsExecutingSelection: false,
        mIsMigrating: false,
        mAllowServerMigration: false,
        mIgnoreConnectionTimeout: false,
        mIsServerLost: false,
        mHasLoaded: false,
        mServerLostAfterLoading: false,
        mWasBooted: false,
    }
}

/// The host as the bodies see it (the game's session frame; the tests': a script).
pub trait SessHost {
    /// Snapshot the fixed payload before any further dispatch into the game.
    fn record_bytes(&self, message: u64) -> [u8; EE_NETMSG_RECORD_BYTES];
    /// The callback borrows only the live tail. Release it before any other host call.
    fn server<R>(&mut self, edit: impl FnOnce(&mut EeServerFields) -> R) -> R;
    fn client<R>(&mut self, edit: impl FnOnce(&mut EeClientFields) -> R) -> R;
    fn lock(&mut self, lock: Lock, on: bool);
    fn multiplayer_game(&self) -> bool;
    fn load_type(&self) -> u32;
    fn game_state(&self) -> u8;
    fn default_color(&self, index: usize) -> i32;
    fn citizens_default(&self) -> u32;
    fn version_match(&self) -> bool;
    fn binary_checksum(&self) -> u32;
    fn current_ct(&self) -> u32;
    fn cts_in_physics(&self) -> u32;
    fn humans(&self) -> u8;
    fn mp_session(&self) -> bool;
    fn player_number(&self) -> u32;
    fn current_pt(&self) -> u32;
    fn my_send_to_slot(&self) -> u8;
    fn num_players(&self) -> u8;
    fn world_players(&self) -> u32;
    fn time(&self) -> u32;
    fn screen_active(&self) -> bool;
    fn engine_choices(&self) -> u32;
    fn form_is_current(&self, form: i64) -> bool;
    fn send_to_slot(&self, slot: u8) -> u8;
    fn player_send_to(&self, slot: u8) -> u8;
    fn default_player(&self) -> LobbyPlayer;
    fn incoming(&self) -> &LobbyPlayer;
    fn load_slot(&self, slot: usize) -> LobbyPlayer;
    fn store_slot(&mut self, slot: usize, player: &LobbyPlayer);
    fn same_name(&self, a: &[u8], b: &[u8], ignore_case: bool) -> bool;
    fn player_name_matches(&self, name: &[u8], player: u64) -> bool;
    fn record_name(&self, message: u64) -> Vec<u8>;
    fn send_player(&mut self, player: &LobbyPlayer, slot: u8, from_server: bool);
    fn slot_update(&mut self, slot: u8, player: &EeAppOptionsPlayerFields);

    // Connection responses and message creation

    fn respond(&mut self, reply: ConnectionReply);
    fn local_response(&mut self, error: i64, slots: ResponseSlots);
    fn send_options(&mut self, slot: u8);
    fn new_record(&mut self, message_type: u8, values: &[i64]) -> u64;
    fn ping_stat(&mut self, slot: u8, quality: f32);
    fn slot_info(&mut self, player: u8, send_to: u8);
    fn physics_tick(&mut self, values: [u32; 5]) -> u64;
    fn check_response(&mut self, id: u32);

    // Network messages and selection ordering

    fn message_type(&mut self, m: u64) -> u8;
    fn origin(&mut self, m: u64) -> u8;
    fn destination(&mut self, m: u64) -> u8;
    fn value(&mut self, m: u64, index: u32) -> usize;
    fn input_count(&mut self, m: u64) -> usize;
    fn input(&mut self, m: u64, index: usize) -> u64;
    fn retain(&mut self, m: u64);
    fn release(&mut self, m: u64);
    fn execute(&mut self, m: u64);
    fn queue(&mut self, m: u64);
    fn log_response(&mut self, m: u64);
    fn broadcast(&mut self, m: u64);
    fn send_all(&mut self, m: u64);
    fn set_fast_id(&mut self, m: u64, id: u8);
    fn is_game(&mut self, m: u64) -> bool;
    fn local_input(&mut self, m: u64, slot: u8);
    fn take_request(&mut self, m: u64);

    // Player lookups and world updates

    fn player(&mut self, index: usize) -> u64;
    fn player_by_slot(&mut self, slot: i64) -> u64;
    fn human(&mut self, player: u64) -> bool;
    fn player_slot(&mut self, player: u64) -> u8;
    fn has_human(&mut self, player: u64) -> bool;
    fn player_id(&mut self, player: u64) -> u32;
    fn set_slot(&mut self, player: u64, slot: u8);
    fn set_firewall(&mut self, player: u64, behind: bool);
    fn set_player_name(&mut self, player: u64, m: u64);
    fn reconnect(&mut self, index: usize, slot: u8);
    fn remove_player(&mut self, index: u32);
    fn execute_selection(&mut self, m: u64);

    // Session lifecycle

    fn set_ct(&mut self, tick: u32);
    fn set_cts_in_physics(&mut self, tick: u32);
    fn increment_cts(&mut self);
    fn set_mp_session(&mut self, active: bool);
    fn set_humans(&mut self, count: u8);
    fn set_pt(&mut self, tick: u32);
    fn register(&mut self, slot: u8);
    fn unregister(&mut self, slot: u8);
    fn clear_slots(&mut self);
    fn insert_slot(&mut self, lobby: u8, slot: u8);
    fn erase_slot(&mut self, lobby: u8);
    fn abort_transfer(&mut self, id: u32);
    fn remove_in_progress(&mut self, slot: u8, booted: bool, exiting: bool);
    fn transfer_game_file(&mut self, load_type: u32, slot: i64);
    fn start_game(&mut self);
    fn pause_game(&mut self);
    fn become_client(&mut self);
    fn set_lowest_cts(&mut self, tick: u32);
    fn disconnect(&mut self);
    fn set_local_out(&mut self, out: bool);
    fn sleep(&mut self, ms: u32);
    fn load_protocol(&mut self);
    fn prepare_start(&mut self, m: u64);
    fn resume_graphics(&mut self);
    fn start_physics(&mut self);

    // Lobby and game UI

    fn lobby_player(&mut self, slot: i64);
    fn post_remove(&mut self, slot: u8, exiting: bool);
    fn post_boot(&mut self, text: i32);
    fn post_migration(&mut self);
    fn post_pause(&mut self);
    fn display(&mut self, text: i64, cancel: bool, flag: bool);
    fn chat_player(&mut self, text_id: i64, player: u64);
    fn chat_text(&mut self, text_id: i64);
    fn close_form(&mut self);
    fn open_form(&mut self, id: i64);
    fn push_form(&mut self, id: i64);
    fn cancel_game(&mut self);
    fn lobby_form(&mut self);
    fn host_migrated(&mut self);
    fn transfer_progress(&mut self, slot: i64, percent: i64);
    fn connect_status(&mut self, connected: bool);
    fn retry(&mut self, text: i64);
    fn leave(&mut self, text_id: i64, how: Leave, message: u64);
    fn play_server_sound(&mut self, out_of_sync: bool);
    fn load_sound(&mut self, out_of_sync: bool);
}

/// Scratch player copies stay local to one synchronous session operation.
pub struct Session<'a, H: SessHost + ?Sized> {
    h: &'a mut H,
    server: bool,
    player: LobbyPlayer,
    other: LobbyPlayer,
}

impl<'a, H: SessHost + ?Sized> Session<'a, H> {
    pub fn new(h: &'a mut H, server: bool) -> Self {
        Self { player: h.default_player(), other: h.default_player(), h, server }
    }

    fn migrating(&mut self) -> bool {
        if self.server {
            self.h.server(|t| t.mIsMigrating)
        } else {
            self.h.client(|t| t.mIsMigrating)
        }
    }
    fn fast_id(&mut self, advance: bool) -> u8 {
        let next = |id: &mut u8| {
            if advance {
                *id = id.wrapping_add(1);
            }
            *id
        };
        if self.server {
            self.h.server(|t| next(&mut t.mFastSelectionID))
        } else {
            self.h.client(|t| next(&mut t.mFastSelectionID))
        }
    }
    fn executing(&mut self, on: bool) {
        if self.server {
            self.h.server(|t| t.mIsExecutingSelection = on)
        } else {
            self.h.client(|t| t.mIsExecutingSelection = on)
        }
    }
    fn record(&mut self, m: u64) -> Record {
        let message_type = self.h.message_type(m);
        let bytes = self.h.record_bytes(m);
        Record { message_type, bytes }
    }
    fn multiplayer(&mut self) -> bool {
        self.h.multiplayer_game()
    }
    fn send_to(&mut self, lobby_slot: i64) -> u8 {
        self.h.send_to_slot(lobby_slot as u8)
    }
    fn game_state(&mut self) -> u8 {
        self.h.game_state()
    }
    fn for_me(&mut self, input: u64) -> bool {
        let slot = self.h.destination(input);
        if slot == SLOT_NONE {
            return true;
        }
        if self.server {
            slot == SLOT_SERVER
        } else {
            slot == self.h.my_send_to_slot()
        }
    }
}

/// A game message's record (`EEMRecord::mRecord`) read by member (1 = the first after the selection id).
struct Record {
    message_type: u8,
    bytes: [u8; crate::netmsg::records::EE_NETMSG_RECORD_BYTES],
}

impl Record {
    fn raw(&self, index: u32) -> u64 {
        let f = crate::netmsg::records::record_member(self.message_type, index);
        let mut v = [0u8; 8];
        let n = (f.size as usize).min(8);
        v[..n].copy_from_slice(&self.bytes[f.offset as usize..f.offset as usize + n]);
        u64::from_le_bytes(v)
    }
    fn i32(&self, index: u32) -> i32 {
        self.raw(index) as i32
    }
    fn u8(&self, index: u32) -> u8 {
        self.raw(index) as u8
    }
    fn u16(&self, index: u32) -> u16 {
        self.raw(index) as u16
    }
    fn bool(&self, index: u32) -> bool {
        self.raw(index) as u8 != 0
    }
    /// a float member's bits
    fn f32_bits(&self, index: u32) -> u32 {
        self.raw(index) as u32
    }
}

// ---- the server (EEServer.cpp) ----

/// `EEServer::ProcessConnectionRequest`: refuses a wrong version or checksum, a closed game, a name in use or a full
/// game; else gives the client a slot, sends it the options and players and starts the saved game's or scenario's
/// transfer (the join request's player is `SessHost::incoming`).
pub fn connection_request<H: SessHost + ?Sized>(s: &mut Session<H>, slot: i64, checksum: i64) {
    let mut ok = true;
    s.h.lock(Lock::CommunicationsTick, true);
    s.h.lock(Lock::WriteOptions, true);
    s.h.lock(Lock::Ping, true);
    s.h.lock(Lock::SlotSearch, true);
    if !s.h.version_match() {
        s.h.respond(ConnectionReply {
            slot: slot as u8,
            error: CONNECTION_VERSION_MISMATCH as i32,
            send_to: slot as u8,
            lobby_slot: 0xff,
            unregister: true,
        });
        ok = false;
    } else if checksum != i64::from(s.h.binary_checksum()) {
        s.h.respond(ConnectionReply {
            slot: slot as u8,
            error: CONNECTION_BAD_CHECKSUM as i32,
            send_to: slot as u8,
            lobby_slot: 0xff,
            unregister: true,
        });
        ok = false;
    }
    if slot == i64::from(SLOT_SERVER) {
        s.h.clear_slots();
        s.h.set_local_out(false);
        let count = if s.h.multiplayer_game() { 16 } else { 2 };
        s.player.fields.mType = 3;
        if !s.multiplayer() {
            for i in 0..16i64 {
                s.player = s.h.load_slot(i as usize);
                let color = s.h.default_color(i as usize);
                s.player.fields.mColor = color as u32;
                s.player.fields.mIsLocal = false;
                s.player.fields.mSlot = i as u32;
                let citizens = s.h.citizens_default();
                s.player.fields.mStartingCitizens = citizens;
                s.player.fields.mIsReady = false;
                s.player.fields.mPing = 0.;
                s.player.name.clear();
                s.player.fields.mTeam = 0;
                if i + 1 > count || i >= 8 {
                    s.player.fields.mType = 4;
                } else if i == 1 && !s.h.multiplayer_game() {
                    s.player.fields.mTeam = 0;
                } else {
                    s.player.fields.mType = 3;
                }
                s.h.store_slot(i as usize, &s.player);
            }
        }
    }
    if ok && s.game_state() == 1 {
        s.h.respond(ConnectionReply {
            slot: slot as u8,
            error: CONNECTION_GAME_IN_PROGRESS_AS_SENT as i32,
            send_to: slot as u8,
            lobby_slot: 0xff,
            unregister: true,
        });
        ok = false;
    }
    'done: {
        if !s.multiplayer() {
            if !ok {
                break 'done;
            }
            for i in 0..16i64 {
                s.player = s.h.load_slot(i as usize);
                let t = i64::from(s.player.fields.mType);
                if (t == 1 || t == 2) && s.h.same_name(&s.player.name, &s.h.incoming().name, true) {
                    s.h.respond(ConnectionReply {
                        slot: slot as u8,
                        error: CONNECTION_NAME_IN_USE as i32,
                        send_to: slot as u8,
                        lobby_slot: 0xff,
                        unregister: true,
                    });
                    break 'done;
                }
            }
            if s.h.load_type() == 2 {
                ok = false;
                for i in 0..16i64 {
                    s.player = s.h.load_slot(i as usize);
                    if s.h.same_name(&s.player.name, &s.h.incoming().name, false)
                        && i64::from(s.player.fields.mType) == 3
                    {
                        ok = true;
                        break;
                    }
                }
                if !ok {
                    s.h.respond(ConnectionReply {
                        slot: slot as u8,
                        error: CONNECTION_GAME_FULL as i32,
                        send_to: slot as u8,
                        lobby_slot: 0xff,
                        unregister: true,
                    });
                }
            }
        }
        if !ok {
            break 'done;
        }
        let mut index = (slot != i64::from(SLOT_SERVER)) as i64;
        while index < 16 {
            s.player = s.h.load_slot(index as usize);
            let t = i64::from(s.player.fields.mType);
            if s.multiplayer() {
                if t != 1 && t != 2 {
                    index += 1;
                    continue;
                }
            } else {
                if t != 3 {
                    index += 1;
                    continue;
                }
                if s.h.load_type() != 2 {
                    break;
                }
            }
            if s.h.same_name(&s.player.name, &s.h.incoming().name, false) {
                break;
            }
            index += 1;
        }
        if index >= 16 {
            s.h.respond(ConnectionReply {
                slot: slot as u8,
                error: CONNECTION_GAME_FULL as i32,
                send_to: slot as u8,
                lobby_slot: 0xff,
                unregister: true,
            });
            break 'done;
        }
        s.h.respond(ConnectionReply {
            slot: slot as u8,
            error: CONNECTION_ACCEPTED as i32,
            send_to: slot as u8,
            lobby_slot: index as u8,
            unregister: false,
        });
        if !s.multiplayer() {
            let load_type = s.h.load_type();
            let loaded = i64::from(s.player.fields.mLoadedType);
            if load_type == 0 {
                s.player.fields.mType = s.h.incoming().fields.mType;
                let color = s.h.default_color(index as usize);
                s.player.fields.mColor = color as u32;
                s.player.name.clone_from(&s.h.incoming().name);
                let incoming = &s.h.incoming().fields;
                s.player.fields.mTeam = incoming.mTeam;
                s.player.fields.mPing = incoming.mPing;
                s.player.fields.mIsReady = incoming.mIsReady;
                s.player.fields.mSlot = index as u32;
                s.player.fields.mIsLocal = index == 0;
            } else if load_type == 2 && (loaded == 1 || loaded == 2) {
                s.player.fields.mType = loaded as u32;
            } else {
                s.player.fields.mType = s.h.incoming().fields.mType;
                s.player.name.clone_from(&s.h.incoming().name);
            }
        } else {
            s.player.fields.mIsReady = true;
        }
        s.h.insert_slot(index as u8, slot as u8);
        s.h.current_ct();
        s.h.send_options(slot as u8);
        for i in 0..16i64 {
            if i != index {
                s.other = s.h.load_slot(i as usize);
            } else {
                s.other = s.player.clone();
            }
            s.h.current_ct();
            s.h.send_player(&s.other, slot as u8, false);
            let other_slot = i64::from(s.other.fields.mSlot);
            s.h.lobby_player(other_slot);
        }
        for i in 0..16i64 {
            let send_slot = s.send_to(i);
            if send_slot != SLOT_NONE {
                s.h.send_player(&s.player, send_slot, false);
                let player_slot = i64::from(s.player.fields.mSlot);
                s.h.lobby_player(player_slot);
            }
        }
        let player_slot = i64::from(s.player.fields.mSlot);
        let send_slot = s.send_to(player_slot);
        s.h.register(send_slot);
        s.h.local_response(CONNECTION_PLAYER_JOINED, ResponseSlots { send_to: slot, lobby: index, origin: slot as u8 });
        let load_type = s.h.load_type();
        if load_type == 2 || load_type == 1 {
            s.h.transfer_game_file(load_type, player_slot);
        }
        let player_slot = i64::from(s.player.fields.mSlot);
        s.h.store_slot(player_slot as usize, &s.player);
    }
    s.h.lock(Lock::SlotSearch, false);
    s.h.lock(Lock::Ping, false);
    s.h.lock(Lock::WriteOptions, false);
    s.h.lock(Lock::CommunicationsTick, false);
}

/// `EEServer::BootPlayer`: in a running game drops the player; the host leaving tells every client the host is gone;
/// in the lobby reopens the slot, tells the client why and stands in for its load response.
pub fn boot<H: SessHost + ?Sized>(s: &mut Session<H>, slot: i64, booted: bool, exiting: bool) {
    let in_game = s.game_state() != 2 && (s.game_state() != 0 || s.migrating()) && s.game_state() != 1;
    if in_game {
        s.h.remove_in_progress(slot as u8, booted, exiting);
    } else if slot == i64::from(SLOT_SERVER) {
        for i in 1..16i64 {
            let send_slot = s.send_to(i);
            if send_slot == SLOT_NONE {
                continue;
            }
            s.h.respond(ConnectionReply {
                slot: send_slot,
                error: CONNECTION_HOST_GONE as i32,
                send_to: send_slot,
                lobby_slot: 0xff,
                unregister: true,
            });
        }
        let error = if exiting { CONNECTION_GAME_EXITING } else { CONNECTION_REMOVED_BY_HOST };
        s.h.local_response(error, ResponseSlots { send_to: i64::from(SLOT_SERVER), lobby: 0xff, origin: SLOT_SERVER });
    } else {
        s.h.lock(Lock::Removal, true);
        for i in 0..16i64 {
            if i64::from(s.send_to(i)) != slot {
                continue;
            }
            if s.game_state() == 0 {
                s.h.lock(Lock::WriteOptions, true);
                s.player = s.h.load_slot(i as usize);
                let xfer = s.player.fields.mTransferID;
                s.h.abort_transfer(xfer);
                s.player.fields.mIsReady = false;
                s.player.fields.mIsLocal = false;
                s.player.fields.mTransferID = 0;
                s.player.fields.mType = 3;
                if s.h.load_type() == 0 {
                    s.player.fields.mLoadedType = 3;
                    s.player.name.clear();
                    s.player.fields.mPing = 0.;
                    let color = s.h.default_color(i as usize);
                    s.player.fields.mColor = color as u32;
                    s.player.fields.mTeam = 0;
                    s.player.fields.mB36 = false;
                    let citizens = s.h.citizens_default();
                    s.player.fields.mStartingCitizens = citizens;
                    s.player.fields.mEngine = 0;
                    // port: kEECPChoiceClassic
                }
                s.h.send_player(&s.player, SLOT_NONE, true);
                let player_slot = i64::from(s.player.fields.mSlot);
                s.h.lobby_player(player_slot);
                s.h.store_slot(player_slot as usize, &s.player);
                s.h.lock(Lock::WriteOptions, false);
            }
            if exiting {
                s.h.respond(ConnectionReply {
                    slot: slot as u8,
                    error: CONNECTION_GAME_EXITING as i32,
                    send_to: slot as u8,
                    lobby_slot: 0xff,
                    unregister: false,
                });
            } else if booted {
                s.h.respond(ConnectionReply {
                    slot: slot as u8,
                    error: CONNECTION_REMOVED_BY_HOST as i32,
                    send_to: slot as u8,
                    lobby_slot: 0xff,
                    unregister: false,
                });
            }
            if s.game_state() == 1 || s.game_state() == 2 {
                let m = match s.h.server(|t| t.mLoadState) {
                    2 => s.h.new_record(MSG_LOAD_MAIN_SCREEN_RESPONSE, &[slot, 0xff]),
                    1 => s.h.new_record(MSG_START_LOADING_RESPONSE, &[slot, 0xff, 0]),
                    _ => 0,
                };
                if m != 0 {
                    s.h.local_input(m, SLOT_SERVER);
                    s.h.server(|t| t.mNumDroppedLoaders = t.mNumDroppedLoaders.wrapping_add(1));
                }
            }
            s.h.unregister(slot as u8);
            s.h.erase_slot(i as u8);
            break;
        }
        s.h.lock(Lock::Removal, false);
    }
}

/// `EEServer::ExecuteRemovePlayer`: ours shows the booted or out-of-sync box and ends the game, another's is
/// announced in the chat log, unregistered and removed; the matching sound.
pub fn server_remove<H: SessHost + ?Sized>(s: &mut Session<H>, player: i64, booted: bool, oos: bool, exiting: bool) {
    if s.h.server(|t| t.mHasLeftGame) {
        return;
    }
    if player == i64::from(SLOT_SERVER) {
        s.h.server(|t| t.mHasLeftGame = true);
        if exiting {
            s.h.cancel_game();
        } else {
            let text = if oos { IDS_YOU_ARE_OUT_OF_SYNCH } else { IDS_YOU_HAVE_BEEN_BOOTED_DUE };
            s.h.display(text, true, true);
        }
    } else {
        let text = if oos { IDS_PLAYER_IS_OUT_OF_SYNCH } else { IDS_PLAYER_HAS_DROPPED_OUT_OF_GAME };
        let p = s.h.player(player as usize);
        s.h.chat_player(text, p);
        if !booted {
            s.h.lock(Lock::CommunicationsTick, true);
            let send_slot = s.h.player_send_to(player as u8);
            s.h.unregister(send_slot);
            s.h.lock(Lock::CommunicationsTick, false);
        }
        s.h.remove_player(player as u32);
    }
    if !booted {
        let humans = i64::from(s.h.humans());
        s.h.set_humans(((humans - 1) & 0xff) as u8);
    }
    if !exiting {
        s.h.play_server_sound(oos);
    }
}

/// The connection quality of a ping's answer time (ms; half the round trip)
pub fn ping_quality(ping: u32) -> f32 {
    if ping > 750 {
        0.0
    } else if ping > 500 {
        0.2
    } else if ping > 250 {
        0.4
    } else if ping > 150 {
        0.6
    } else if ping > 50 {
        0.8
    } else {
        1.0
    }
}

/// The communications tick (the server's `ProcessSystemMessage`, the client's `HandleMessage`): its inputs for this
/// side to the physics with a physics tick, or to the lobby before the game (ticks to perform 0xff).
fn communications_tick<H: SessHost + ?Sized>(s: &mut Session<H>, m: u64) {
    let count = s.h.input_count(m);
    let ticks = s.h.value(m, 1) & 0xff;
    let mut inputs = 0u32;
    for i in 0..count {
        let input = s.h.input(m, i);
        if s.for_me(input) {
            inputs += 1;
        }
    }
    if ticks != 0xff {
        if !s.server {
            let pt = s.h.current_pt();
            s.h.set_pt(pt.wrapping_add(ticks as u32));
        }
        let checksum = u32::from(s.h.value(m, 3) != 0);
        let dump = u32::from(s.h.value(m, 4) != 0);
        let rate = s.h.value(m, 2) & 0xff;
        let tick = s.h.physics_tick([inputs, ticks as u32, checksum, dump, rate as u32]);
        s.h.lock(Lock::PhysicsQueue, true);
        s.h.queue(tick);
        for i in 0..count {
            let input = s.h.input(m, i);
            if s.for_me(input) {
                if s.server {
                    s.h.queue(input);
                    s.h.retain(input);
                } else {
                    s.h.retain(input);
                    s.h.queue(input);
                }
            }
        }
        s.h.lock(Lock::PhysicsQueue, false);
    } else {
        s.h.lock(Lock::PhysicsQueue, true);
        if s.server {
            s.h.increment_cts();
            s.h.lock(Lock::PhysicsQueue, false);
            s.h.cts_in_physics(); // the original reads it and drops it
        } else {
            s.h.cts_in_physics();
            s.h.increment_cts();
            s.h.lock(Lock::PhysicsQueue, false);
        }
        for i in 0..count {
            let input = s.h.input(m, i);
            if s.for_me(input) {
                lobby_input(s, input);
            }
        }
    }
}

/// `EEServer::ProcessSystemMessage`: ping answers (sent on as quality stats), communications ticks, join requests,
/// disconnections (the player removed), reconnections; load/save and lag messages execute.
pub fn system_message<H: SessHost + ?Sized>(s: &mut Session<H>, m: u64) {
    match s.h.message_type(m) {
        NE_CONNECTION_CHECK_RESPONSE => {
            s.h.lock(Lock::SlotSearch, true);
            let origin = s.h.origin(m);
            let mut i = 0i64;
            while i < 16 {
                if s.send_to(i) == origin {
                    break;
                }
                i += 1;
            }
            if i < 16 {
                let start = s.h.value(m, 0) as u32;
                let ping = s.h.time().wrapping_sub(start) / 2;
                let quality = ping_quality(ping);
                s.h.ping_stat(i as u8, quality);
            }
            s.h.lock(Lock::SlotSearch, false);
        }
        NE_COMMUNICATIONS_TICK => communications_tick(s, m),
        NE_CONNECTION_REQUEST => {
            s.h.take_request(m);
        }
        NE_DISCONNECTION => {
            let origin = s.h.origin(m);
            let exiting = s.h.value(m, 0) != 0;
            s.h.post_remove(origin, exiting);
            s.h.release(m);
        }
        NE_RECONNECTION_REQUEST => {
            let player = s.h.value(m, 1);
            let origin = s.h.origin(m);
            s.h.reconnect(player, origin);
        }
        MSG_NEW_EDICT_ENACTED => {}
        MSG_LOAD_OR_SAVE | MSG_LAG_STATUS => {
            s.h.execute(m);
        }
        _ => {}
    }
}

/// `EEServer::FilterPlayerInput`: takes votes, pause and join requests; when the host itself is removed it turns
/// into a client. Whether to pass the message on.
pub fn filter_input<H: SessHost + ?Sized>(s: &mut Session<H>, m: u64) -> bool {
    match s.h.message_type(m) {
        MSG_LOAD_OR_SAVE_RESPONSE => {
            s.h.log_response(m);
            s.h.release(m);
            false
        }
        MSG_EDICT_VOTE => {
            let r = s.record(m);
            let origin = s.h.origin(m);
            cast_vote(s, origin, r.bool(2), r.u8(3));
            false
        }
        MSG_EDICT_PROPOSAL => {
            let r = s.record(m);
            start_vote(s, r.u16(1))
        }
        NE_REQUEST_PAUSE => {
            s.h.post_pause();
            s.h.release(m);
            false
        }
        NE_CONNECTION_RESPONSE => {
            if s.h.destination(m) != SLOT_SERVER {
                return true;
            }
            let error = i64::from(s.h.value(m, 0) as i32);
            if error == CONNECTION_REMOVED_BY_HOST || error == CONNECTION_GAME_EXITING {
                // the server is deleted here: nothing of it is touched after
                s.h.become_client();
                false
            } else if error == CONNECTION_PLAYER_JOINED {
                if !s.multiplayer() {
                    s.h.push_form(FORM_LOBBY);
                }
                true
            } else {
                false
            }
        }
        NE_CONNECTION_REQUEST => {
            s.h.take_request(m);
            false
        }
        _ => true,
    }
}

/// `EEServer::PrepareLocalInput`, `EEClient::HandleUserInput`: stamps the local input with the fast-selection
/// number; a selection message takes a new number and runs at once.
pub fn local_input<H: SessHost + ?Sized>(s: &mut Session<H>, m: u64) {
    let message_type = s.h.message_type(m);
    if SELECTION_TYPES.contains(&message_type) {
        if !s.migrating() {
            s.h.lock(Lock::FastSelection, true);
            let id = s.fast_id(true);
            s.h.set_fast_id(m, id);
            s.executing(true);
            s.h.execute_selection(m);
            s.executing(false);
            s.h.lock(Lock::FastSelection, false);
        }
    } else if s.h.is_game(m) {
        s.h.lock(Lock::FastSelection, true);
        let id = s.fast_id(false);
        s.h.set_fast_id(m, id);
        s.h.lock(Lock::FastSelection, false);
    }
}

/// a lobby slot's full player information into `LobbyPlayer` (the record's members: slot 1, type 2, loaded type 3,
/// the name, ping 5, colour 6, team 7, citizens 8, ready 9, local 10, mB36 11, engine 12), the server's order
fn player_from_record<H: SessHost + ?Sized>(s: &mut Session<H>, m: u64, r: &Record) {
    s.player.fields.mColor = r.i32(6) as u32;
    s.player.fields.mType = r.i32(2) as u32;
    s.player.fields.mTeam = r.i32(7) as u32;
    s.player.name = s.h.record_name(m);
}

/// The game start (the start game message): the server starts its loop and pauses outside the game screen; the
/// client starts its own; humans without a slot are dropped (the server's only in a multiplayer session).
fn start_game<H: SessHost + ?Sized>(s: &mut Session<H>, m: u64) {
    s.h.prepare_start(m);
    if s.server {
        let humans = i64::from(s.h.humans());
        s.h.set_mp_session(humans != 1);
        s.h.resume_graphics();
        s.h.start_game();
        if !s.h.screen_active() {
            s.h.pause_game();
        } else {
            s.h.start_physics();
        }
        if s.h.mp_session() {
            drop_slotless(s);
        }
    } else {
        s.h.set_mp_session(true);
        client_start_game(s);
    }
}

/// the humans without a slot dropped, each announced
fn drop_slotless<H: SessHost + ?Sized>(s: &mut Session<H>) {
    let mut k = 1u32;
    while k < s.h.world_players() {
        let p = s.h.player(k as usize);
        if !s.h.human(p) || s.h.player_slot(p) != SLOT_NONE {
            k += 1;
            continue;
        }
        s.h.chat_player(IDS_PLAYER_HAS_DROPPED_OUT_OF_GAME, p);
        s.h.remove_player(k);
        k += 1;
    }
}

/// `EEClient::HandleStartGame`: the graphics resumed, the physics loop started, the main game UI, the humans without
/// a slot dropped.
pub fn client_start_game<H: SessHost + ?Sized>(s: &mut Session<H>) {
    s.h.resume_graphics();
    s.h.start_physics();
    drop_slotless(s);
}

/// The player slot info (the player, its send-to slot, its firewall flag, its address) applied to the world's player
fn slot_info<H: SessHost + ?Sized>(s: &mut Session<H>, m: u64) {
    let r = s.record(m);
    s.h.lock(Lock::WriteWorld, true);
    let p = s.h.player(r.u8(1) as usize);
    if p != 0 {
        s.h.set_slot(p, r.u8(2));
        if s.h.human(p) {
            s.h.set_player_name(p, m);
            s.h.set_firewall(p, r.bool(3));
        }
    }
    s.h.lock(Lock::WriteWorld, false);
}

/// `EEServer::HandleLobbyInput`, `EEClient::HandleLobbyInput`: player info (the server also refreshes WON's game
/// info), transfer status, the game start, a connection check (the client answers), a joined player, a player's slot
/// info; the options and player info from others and the rest execute.
fn lobby_input<H: SessHost + ?Sized>(s: &mut Session<H>, m: u64) {
    let message_type = s.h.message_type(m);
    match message_type {
        MSG_FULL_PLAYER_INFORMATION => {
            let origin = s.h.origin(m);
            if s.server {
                if origin != SLOT_SERVER {
                    let r = s.record(m);
                    s.h.lock(Lock::WriteOptions, true);
                    player_from_record(s, m, &r);
                    let ping = r.f32_bits(5);
                    s.player.fields.mStartingCitizens = r.i32(8) as u32;
                    s.player.fields.mLoadedType = r.i32(3);
                    s.player.fields.mIsReady = r.bool(9);
                    s.player.fields.mIsLocal = r.bool(10);
                    s.player.fields.mB36 = r.bool(11);
                    s.player.fields.mSlot = r.i32(1) as u32;
                    let slot = i64::from(s.player.fields.mSlot);
                    s.other = s.h.load_slot(slot as usize);
                    let xfer = i64::from(s.other.fields.mTransferID);
                    s.player.fields.mTransferID = xfer as u32;
                    let engine = i64::from(s.other.fields.mEngine); // port: the host's choice
                    s.player.fields.mEngine = engine as u32;
                    s.player.fields.mPing = f32::from_bits(ping);
                    let local = !(slot != 0 && s.send_to(slot) != SLOT_SERVER);
                    s.player.fields.mIsLocal = local;
                    s.h.store_slot(slot as usize, &s.player);
                    s.h.lock(Lock::WriteOptions, false);
                    s.h.lobby_player(slot);
                }
            } else if origin != s.h.my_send_to_slot() {
                let r = s.record(m);
                player_from_record(s, m, &r);
                s.player.fields.mPing = f32::from_bits(r.f32_bits(5));
                s.player.fields.mLoadedType = r.i32(3);
                s.player.fields.mStartingCitizens = r.i32(8) as u32;
                let engine = r.i32(12);
                let choices = s.h.engine_choices();
                let engine = if (engine as u64) < (choices as u64) { engine } else { 0 }; // port: kEECPChoiceClassic
                s.player.fields.mEngine = engine as u32;
                s.player.fields.mB36 = r.bool(11);
                s.player.fields.mIsReady = r.bool(9);
                s.player.fields.mSlot = r.i32(1) as u32;
                let ui_slot = s.h.client(|t| i32::from(t.mUISlotNumber));
                s.player.fields.mIsLocal = r.i32(1) == ui_slot;
                s.h.lock(Lock::WriteOptions, true);
                let slot = i64::from(s.player.fields.mSlot);
                s.h.store_slot(slot as usize, &s.player);
                s.h.lock(Lock::WriteOptions, false);
                s.h.slot_update(r.i32(1) as u8, &s.player.fields);
            }
        }
        NE_XFER_STATUS => {
            let slot = s.h.value(m, 0) as u8;
            if s.server {
                let origin = s.h.origin(m);
                if origin != SLOT_SERVER && s.h.value(m, 3) & 0xff == 3 {
                    s.h.lock(Lock::WriteOptions, true);
                    s.player = s.h.load_slot(slot as usize);
                    let mut xfer = s.h.value(m, 2) as u32;
                    if xfer == 0xffff {
                        xfer = s.player.fields.mTransferID;
                    }
                    s.h.abort_transfer(xfer);
                    s.player.fields.mTransferID = 0;
                    let player_slot = i64::from(s.player.fields.mSlot);
                    s.h.store_slot(player_slot as usize, &s.player);
                    s.h.lock(Lock::WriteOptions, false);
                }
                if s.h.value(m, 3) & 0xff == 4 {
                    s.h.display(IDS_FILE_TRANSFER_FAILED, false, true);
                }
                let percent = s.h.value(m, 1) as u8;
                s.h.transfer_progress(i64::from(slot), i64::from(percent));
            } else {
                let percent = s.h.value(m, 1) as u8;
                s.h.transfer_progress(i64::from(slot), i64::from(percent));
                if s.h.value(m, 3) & 0xff == 4 {
                    s.h.display(IDS_FILE_TRANSFER_FAILED, false, true);
                }
            }
        }
        NE_START_GAME => start_game(s, m),
        NE_CONNECTION_CHECK if !s.server => {
            let start = s.h.value(m, 0);
            s.h.check_response(start as u32);
        }
        NE_CONNECTION_RESPONSE => {
            if i64::from(s.h.value(m, 0) as i32) == CONNECTION_PLAYER_JOINED {
                s.h.lobby_form();
            }
        }
        MSG_PLAYER_INFORMATION | MSG_GAME_OPTIONS => {
            let origin = s.h.origin(m);
            let mine = if s.server { SLOT_SERVER } else { s.h.my_send_to_slot() };
            if origin != mine {
                s.h.execute(m);
            }
        }
        MSG_PLAYER_SLOT_INFO => slot_info(s, m),
        _ => {
            s.h.execute(m);
        }
    }
}

/// `EEServer::StartVote`: a running vote is first closed with yes votes for those who have not voted; the votes
/// reset for the edict. True.
fn start_vote<H: SessHost + ?Sized>(s: &mut Session<H>, edict: u16) -> bool {
    let mut index: u8 = 0;
    if s.h.server(|t| t.mVoteEdict != 0) {
        let mut i = s.h.server(|t| t.mNumVotes);
        while s.h.world_players().wrapping_sub(1) > i as u32 {
            let mut j = index.wrapping_add(1) as u16;
            while j < 0x100 {
                if s.h.server(|t| t.mVoted[j as usize]) {
                    j += 1;
                    continue;
                }
                index = j as u8;
                cast_vote(s, index, true, 0);
                i = i.wrapping_add(1);
                break;
            }
        }
    }
    s.h.server(|t| {
        t.mVoteEdict = edict;
        t.mNumVotes = 0;
        t.mNoVotes = 0;
        t.mYesVotes = 0;
        t.mVoted.fill(false);
    });
    true
}

/// The vote's result: enacted on a yes majority (no votes at all and ties fail)
pub fn vote_passes(yes: u16, no: u16) -> bool {
    !((no == 0 && yes == 0) || yes == no) && yes > no
}

/// `EEServer::CastVote`: a slot's vote on the edict; once all have voted the result is broadcast and the vote reset.
fn cast_vote<H: SessHost + ?Sized>(s: &mut Session<H>, index: u8, yes: bool, count: u8) {
    let index = usize::from(index);
    let Some(votes) = s.h.server(|t| {
        if t.mVoted[index] {
            return None;
        }
        t.mNumVotes = t.mNumVotes.wrapping_add(1);
        t.mVoted[index] = true;
        if count > 0 {
            let total = if yes { &mut t.mYesVotes } else { &mut t.mNoVotes };
            *total = total.wrapping_add(count as u16);
        }
        Some(t.mNumVotes)
    }) else {
        return;
    };
    if i64::from(votes) != i64::from(s.h.num_players()) {
        return;
    }
    let (yes_votes, no_votes, edict) = s.h.server(|t| (t.mYesVotes, t.mNoVotes, t.mVoteEdict));
    let passes = vote_passes(yes_votes, no_votes);
    let m = s.h.new_record(MSG_NEW_EDICT_ENACTED, &[edict as i64, yes_votes as i64, no_votes as i64, passes as i64]);
    s.h.broadcast(m);
    system_message(s, m);
    s.h.release(m);
    s.h.server(|t| {
        t.mNumVotes = 0;
        t.mYesVotes = 0;
        t.mNoVotes = 0;
        t.mVoteEdict = 0;
    });
}

/// `EEServer::HandleReconnectWaitTimedOut`: the game restarts with this host: the humans' migration slots, the new
/// host announced, the restart.
pub fn reconnect_wait_timed_out<H: SessHost + ?Sized>(s: &mut Session<H>) {
    let ct = s.h.current_ct();
    s.h.set_lowest_cts(ct.wrapping_sub(1));
    let mut i = 1u32;
    while i < s.h.world_players() {
        let p = s.h.player(i as usize);
        if s.h.has_human(p) {
            let id = s.h.player_id(p);
            let slot = s.h.player_slot(p);
            let m = s.h.new_record(MSG_MIGRATION_SLOT_INFO, &[i64::from(id), i64::from(slot)]);
            s.h.local_input(m, SLOT_NONE);
        }
        i += 1;
    }
    let humans = i64::from(s.h.humans());
    s.h.set_mp_session(humans != 1);
    s.h.chat_text(IDS_NEW_HOST_ESTABLISHED);
    s.h.host_migrated();
    let m = s.h.new_record(MSG_GAME_RESTARTING, &[]);
    s.h.local_input(m, SLOT_NONE);
    s.h.start_game();
}

/// A lagging player's bit (`(unsigned char)(1 << ((unsigned char)id - 1))`: the shift count as x86 masks it)
pub fn lag_bit(player_id: i64) -> u16 {
    let shift = (player_id as u8) as i32 - 1;
    1u32.wrapping_shl(shift as u32) as u8 as u16
}

/// `EEServer::ReportLaggers`: in multiplayer on the main game form the lagging players as a bit mask (when it changed
/// or forced), else in the lobby their count.
pub fn report_laggers<H: SessHost + ?Sized>(h: &mut H, slots: &[u8], flag: bool) {
    let mut s = Session::new(h, true);
    let mut mask: u16 = 0;
    if s.h.mp_session() {
        if s.h.form_is_current(FORM_MAIN_GAME) {
            for &slot in slots {
                let p = s.h.player_by_slot(slot as i64);
                if p != 0 {
                    let id = s.h.player_id(p);
                    mask |= lag_bit(i64::from(id));
                }
            }
            if mask != s.h.server(|t| t.mLagMask) || flag {
                s.h.server(|t| t.mLagMask = mask);
                let m = s.h.new_record(MSG_LAG_STATUS, &[mask as i64, flag as i64]);
                s.h.send_all(m);
            }
        }
    } else if s.game_state() == 0 || s.game_state() == 1 {
        let m = s.h.new_record(MSG_LAG_STATUS, &[slots.len() as i64, flag as i64]);
        s.h.send_all(m);
    }
}

/// `EEServer::SendPlayerSlotInfo`: every human player's network slot, address and firewall flag, when more than one
/// human is left.
pub fn send_slot_info<H: SessHost + ?Sized>(s: &mut Session<H>) {
    let humans = i64::from(s.h.humans());
    let dropped = s.h.server(|t| i64::from(t.mNumDroppedLoaders));
    if humans - dropped <= 1 {
        return;
    }
    let mut index: u8 = 1;
    s.h.load_protocol();
    let mut i = 1u32;
    while i < s.h.world_players() {
        let p = s.h.player(i as usize);
        if s.h.has_human(p) {
            for j in 0..16i64 {
                s.player = s.h.load_slot(j as usize);
                if !s.h.player_name_matches(&s.player.name, p) {
                    continue;
                }
                let t = i64::from(s.player.fields.mType);
                if t != 1 && t != 2 {
                    continue;
                }
                let send_slot = s.send_to(j);
                s.h.slot_info(index, send_slot);
                break;
            }
        }
        index = index.wrapping_add(1);
        i += 1;
    }
}

// ---- the client (EEClient.cpp) ----

/// `EEClient::SetConnectionState`: 0 could not connect (back to the game list), 1 connecting, 4 connecting with
/// retries.
pub fn connection_state<H: SessHost + ?Sized>(s: &mut Session<H>, state: i64) {
    match state {
        0 => {
            if s.multiplayer() {
                s.h.connect_status(false);
            } else {
                s.h.close_form();
                s.h.display(IDS_COULD_NOT_CONNECT_TO_SELECTED, false, true);
            }
        }
        1 => {
            if !s.multiplayer() {
                s.h.display(IDS_CONNECTING_TO_SERVER, false, false);
            }
        }
        4 => {
            s.h.close_form();
            s.h.retry(IDS_CONNECTING_TO_SERVER);
        }
        _ => {}
    }
}

/// `EEClient::ExecuteRemovePlayer`: the host's starts the server migration, ours shows the booted or out-of-sync box
/// and cancels the game, anyone else's is announced and removed; the matching sound.
pub fn client_remove<H: SessHost + ?Sized>(s: &mut Session<H>, player: i64, oos: bool, exiting: bool) {
    if s.h.client(|t| t.mWasBooted) || s.h.client(|t| t.mHasLeftGame) {
        return;
    }
    if player == i64::from(SLOT_SERVER) {
        if oos {
            let p = s.h.player_by_slot(i64::from(SLOT_SERVER));
            s.h.chat_player(IDS_HOST_IS_OUT_OF_SYNCH, p);
        }
        if !s.h.client(|t| t.mAllowServerMigration) {
            s.h.client(|t| t.mIsServerLost = true);
        }
        connection_lost(s);
    } else if player as u64 == u64::from(s.h.player_number()) {
        if exiting {
            s.h.client(|t| t.mHasLeftGame = true);
            s.h.cancel_game();
        } else {
            s.h.client(|t| t.mIgnoreConnectionTimeout = true);
            s.h.client(|t| t.mWasBooted = true);
            s.h.client(|t| t.mHasLeftGame = true);
            let text = if oos { IDS_YOU_ARE_OUT_OF_SYNCH } else { IDS_YOU_HAVE_BEEN_BOOTED_DUE };
            s.h.display(text, true, true);
        }
    } else {
        let text = if oos { IDS_PLAYER_IS_OUT_OF_SYNCH } else { IDS_PLAYER_HAS_DROPPED_OUT_OF_GAME };
        let p = s.h.player(player as usize);
        s.h.chat_player(text, p);
        s.h.remove_player(player as u32);
    }
    if !exiting {
        s.h.load_sound(oos);
    }
}

/// The client's answer to a connection response's error: the string and the way it leaves (a refusal while
/// joining, a removal, the host gone), or None (accepted; or the error has no case)
pub fn refusal(error: i64, joining: bool) -> Option<(i64, Leave)> {
    if joining {
        return match error {
            CONNECTION_NAME_IN_USE => Some((IDS_PLAYER_NAME_ALREADY_EXIST_IN_GAME, Leave::Show)),
            CONNECTION_BAD_CHECKSUM => Some((IDS_ONE_OR_MORE_OF_YOUR_FILES, Leave::Show)),
            CONNECTION_GAME_FULL => Some((IDS_NO_OPEN_SLOTS_LEFT_IN_GAME, Leave::Show)),
            CONNECTION_VERSION_MISMATCH => Some((IDS_TO_JOIN_THIS_GAME_YOU, Leave::Versions)),
            // the game in progress also under the code the host sends (a fix: the original had no case for either
            // while joining and left the player waiting)
            CONNECTION_GAME_IN_PROGRESS | CONNECTION_GAME_IN_PROGRESS_AS_SENT => {
                Some((IDS_GAME_IS_IN_PROGRESS, Leave::Show))
            }
            _ => None,
        };
    }
    match error {
        CONNECTION_REMOVED_BY_HOST => Some((IDS_SERVER_HAS_REMOVED_YOU_FROM_GAME, Leave::Boot)),
        CONNECTION_HOST_GONE => Some((IDS_HOST_OF_THIS_GAME_HAS_GONE, Leave::Boot)),
        CONNECTION_GAME_IN_PROGRESS => Some((IDS_GAME_IS_IN_PROGRESS, Leave::Versions)),
        CONNECTION_GAME_EXITING => Some((0, Leave::Quiet)),
        _ => None,
    }
}

/// `EEClient::HandleMessage`: connection responses (the lobby, or a refusal shown), reconnection, communications
/// ticks; load/save and lag messages execute at once.
pub fn client_message<H: SessHost + ?Sized>(s: &mut Session<H>, m: u64) {
    match s.h.message_type(m) {
        NE_RECONNECTION_RESPONSE => {
            let tick = s.h.value(m, 2);
            s.h.set_cts_in_physics(tick as u32);
            s.h.set_ct(tick as u32);
            s.h.cts_in_physics(); // the original reads it and drops it
            s.h.current_ct();
        }
        NE_COMMUNICATIONS_TICK => communications_tick(s, m),
        NE_CONNECTION_RESPONSE => {
            let error = i64::from(s.h.value(m, 0) as i32);
            if error == CONNECTION_ACCEPTED {
                let ui_slot = s.h.value(m, 1) & 0xff;
                s.h.client(|t| t.mUISlotNumber = ui_slot as u8);
                s.h.set_local_out(false);
                if s.multiplayer() {
                    s.h.connect_status(true);
                } else {
                    s.h.open_form(FORM_LOBBY);
                }
                let tick = s.h.value(m, 3);
                s.h.set_cts_in_physics(tick as u32);
                s.h.set_ct(tick as u32);
                s.h.cts_in_physics();
            } else if s.h.client(|t| i64::from(t.mUISlotNumber)) == 0xff {
                if s.multiplayer() {
                    s.h.connect_status(false);
                } else if let Some((text, how)) = refusal(error, true) {
                    s.h.leave(text, how, m);
                }
            } else if let Some((text, how)) = refusal(error, false) {
                s.h.leave(text, how, m);
            }
        }
        MSG_NEW_EDICT_ENACTED => {}
        MSG_LOAD_OR_SAVE | MSG_LAG_STATUS => {
            s.h.execute(m);
            s.h.release(m);
        }
        MSG_TOGGLE_DAY_NIGHT | MSG_SNAP_TO_DAYLIGHT => {
            s.h.execute(m);
        }
        _ => {}
    }
}

/// `EEClient::HandleConnectionLost`: in a game the server migration (if allowed); after loading the game cancelled;
/// in the lobby back to the game list.
pub fn connection_lost<H: SessHost + ?Sized>(s: &mut Session<H>) {
    if s.h.current_pt() > 0 {
        if s.h.client(|t| t.mAllowServerMigration) {
            s.h.chat_text(IDS_HOST_IS_NOT_RESPONDING_PLEASE_WAIT);
            s.h.sleep(500);
            s.h.post_migration();
        }
    } else if !s.h.client(|t| t.mHasLeftGame) {
        if s.h.client(|t| t.mHasLoaded) {
            s.h.client(|t| t.mServerLostAfterLoading = true);
            s.h.client(|t| t.mHasLeftGame = true);
            s.h.cancel_game();
        } else if s.h.form_is_current(FORM_LOBBY) {
            s.h.post_boot(IDS_HOST_OF_THIS_GAME_HAS_GONE as i32);
            s.h.disconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum Event {
        Retain(u64),
        Release(u64),
        Execute(u64),
        Queue(u64),
        LogResponse(u64),
        Broadcast(u64),
        FastId(u64, u8),
        Selection(u64),
        BecomeClient,
        Leave(i64, Leave, u64),
    }
    struct Script {
        events: Vec<Event>,
        records: Vec<(u8, Vec<i64>)>,
        responses: Vec<ConnectionReply>,
        sent_players: Vec<(LobbyPlayer, u8)>,
        registered: Option<u8>,
        saved_player: Option<(usize, LobbyPlayer)>,
        slots: [u8; 16],
        open_slot: Option<usize>,
        new_message: u64,
        tick: Option<[u32; 5]>,
        physics_time: u32,
        inputs: Vec<u64>,
        destination: u8,
        message_type: u8,
        values: [usize; 5],
        version_match: bool,
        multiplayer: bool,
        playing: bool,
        incoming: LobbyPlayer,
        checksum: u32,
        players: u8,
        locks: Vec<(Lock, bool)>,
        client: EeClientFields,
        server: EeServerFields,
    }

    impl SessHost for Script {
        fn record_bytes(&self, _: u64) -> [u8; EE_NETMSG_RECORD_BYTES] {
            [0; EE_NETMSG_RECORD_BYTES]
        }
        fn server<R>(&mut self, edit: impl FnOnce(&mut EeServerFields) -> R) -> R {
            edit(&mut self.server)
        }
        fn client<R>(&mut self, edit: impl FnOnce(&mut EeClientFields) -> R) -> R {
            edit(&mut self.client)
        }
        fn lock(&mut self, lock: Lock, on: bool) {
            self.locks.push((lock, on));
        }
        fn multiplayer_game(&self) -> bool {
            self.multiplayer
        }
        fn load_type(&self) -> u32 {
            0
        }
        fn game_state(&self) -> u8 {
            0
        }
        fn default_color(&self, _: usize) -> i32 {
            0
        }
        fn citizens_default(&self) -> u32 {
            0
        }
        fn version_match(&self) -> bool {
            self.version_match
        }
        fn binary_checksum(&self) -> u32 {
            self.checksum
        }
        fn current_ct(&self) -> u32 {
            0
        }
        fn cts_in_physics(&self) -> u32 {
            0
        }
        fn humans(&self) -> u8 {
            0
        }
        fn mp_session(&self) -> bool {
            self.playing
        }
        fn player_number(&self) -> u32 {
            0
        }
        fn current_pt(&self) -> u32 {
            self.physics_time
        }
        fn my_send_to_slot(&self) -> u8 {
            0
        }
        fn num_players(&self) -> u8 {
            self.players
        }
        fn world_players(&self) -> u32 {
            0
        }
        fn time(&self) -> u32 {
            0
        }
        fn screen_active(&self) -> bool {
            false
        }
        fn engine_choices(&self) -> u32 {
            0
        }
        fn form_is_current(&self, _: i64) -> bool {
            self.playing
        }
        fn send_to_slot(&self, slot: u8) -> u8 {
            self.slots[slot as usize]
        }
        fn player_send_to(&self, _: u8) -> u8 {
            0
        }
        fn default_player(&self) -> LobbyPlayer {
            LobbyPlayer::default()
        }
        fn incoming(&self) -> &LobbyPlayer {
            &self.incoming
        }
        fn load_slot(&self, slot: usize) -> LobbyPlayer {
            let mut p = LobbyPlayer::default();
            p.fields.mType = if self.open_slot == Some(slot) { 3 } else { 1 };
            p.fields.mSlot = slot as u32;
            p.name = format!("Player {slot}").into_bytes();
            p
        }
        fn store_slot(&mut self, index: usize, player: &LobbyPlayer) {
            self.saved_player = Some((index, player.clone()));
        }
        fn same_name(&self, a: &[u8], b: &[u8], ignore: bool) -> bool {
            if ignore {
                a.eq_ignore_ascii_case(b)
            } else {
                a == b
            }
        }
        fn player_name_matches(&self, _: &[u8], _: u64) -> bool {
            false
        }
        fn record_name(&self, _: u64) -> Vec<u8> {
            Vec::new()
        }
        fn send_player(&mut self, player: &LobbyPlayer, slot: u8, _: bool) {
            self.sent_players.push((player.clone(), slot));
        }
        fn slot_update(&mut self, _: u8, _: &EeAppOptionsPlayerFields) {}

        fn respond(&mut self, reply: ConnectionReply) {
            self.responses.push(reply);
        }
        fn local_response(&mut self, _: i64, _: ResponseSlots) {}
        fn send_options(&mut self, _: u8) {}
        fn new_record(&mut self, message_type: u8, values: &[i64]) -> u64 {
            self.records.push((message_type, values.to_vec()));
            self.new_message
        }
        fn ping_stat(&mut self, _: u8, _: f32) {}
        fn slot_info(&mut self, _: u8, _: u8) {}
        fn physics_tick(&mut self, values: [u32; 5]) -> u64 {
            self.tick = Some(values);
            self.new_message
        }
        fn check_response(&mut self, _: u32) {}

        fn message_type(&mut self, _: u64) -> u8 {
            self.message_type
        }
        fn origin(&mut self, _: u64) -> u8 {
            0
        }
        fn destination(&mut self, _: u64) -> u8 {
            self.destination
        }
        fn value(&mut self, _: u64, index: u32) -> usize {
            self.values[index as usize]
        }
        fn input_count(&mut self, _: u64) -> usize {
            self.inputs.len()
        }
        fn input(&mut self, _: u64, index: usize) -> u64 {
            self.inputs[index]
        }
        fn retain(&mut self, m: u64) {
            self.events.push(Event::Retain(m));
        }
        fn release(&mut self, m: u64) {
            self.events.push(Event::Release(m));
        }
        fn execute(&mut self, m: u64) {
            self.events.push(Event::Execute(m));
        }
        fn queue(&mut self, m: u64) {
            self.events.push(Event::Queue(m));
        }
        fn log_response(&mut self, m: u64) {
            self.events.push(Event::LogResponse(m));
        }
        fn broadcast(&mut self, m: u64) {
            self.events.push(Event::Broadcast(m));
        }
        fn send_all(&mut self, _: u64) {}
        fn set_fast_id(&mut self, m: u64, id: u8) {
            self.events.push(Event::FastId(m, id));
        }
        fn is_game(&mut self, _: u64) -> bool {
            false
        }
        fn local_input(&mut self, _: u64, _: u8) {}
        fn take_request(&mut self, _: u64) {}

        fn player(&mut self, _: usize) -> u64 {
            0
        }
        fn player_by_slot(&mut self, slot: i64) -> u64 {
            if self.playing {
                slot as u64 + 10
            } else {
                0
            }
        }
        fn human(&mut self, _: u64) -> bool {
            false
        }
        fn player_slot(&mut self, _: u64) -> u8 {
            0
        }
        fn has_human(&mut self, _: u64) -> bool {
            false
        }
        fn player_id(&mut self, player: u64) -> u32 {
            player as u32 - 10
        }
        fn set_slot(&mut self, _: u64, _: u8) {}
        fn set_firewall(&mut self, _: u64, _: bool) {}
        fn set_player_name(&mut self, _: u64, _: u64) {}
        fn reconnect(&mut self, _: usize, _: u8) {}
        fn remove_player(&mut self, _: u32) {}
        fn execute_selection(&mut self, m: u64) {
            self.events.push(Event::Selection(m));
        }

        fn set_ct(&mut self, _: u32) {}
        fn set_cts_in_physics(&mut self, _: u32) {}
        fn increment_cts(&mut self) {}
        fn set_mp_session(&mut self, _: bool) {}
        fn set_humans(&mut self, _: u8) {}
        fn set_pt(&mut self, tick: u32) {
            self.physics_time = tick;
        }
        fn register(&mut self, slot: u8) {
            self.registered = Some(slot);
        }
        fn unregister(&mut self, _: u8) {}
        fn clear_slots(&mut self) {}
        fn insert_slot(&mut self, lobby: u8, slot: u8) {
            self.slots[lobby as usize] = slot;
        }
        fn erase_slot(&mut self, _: u8) {}
        fn abort_transfer(&mut self, _: u32) {}
        fn remove_in_progress(&mut self, _: u8, _: bool, _: bool) {}
        fn transfer_game_file(&mut self, _: u32, _: i64) {}
        fn start_game(&mut self) {}
        fn pause_game(&mut self) {}
        fn become_client(&mut self) {
            self.events.push(Event::BecomeClient);
        }
        fn set_lowest_cts(&mut self, _: u32) {}
        fn disconnect(&mut self) {}
        fn set_local_out(&mut self, _: bool) {}
        fn sleep(&mut self, _: u32) {}
        fn load_protocol(&mut self) {}
        fn prepare_start(&mut self, _: u64) {}
        fn resume_graphics(&mut self) {}
        fn start_physics(&mut self) {}

        fn lobby_player(&mut self, _: i64) {}
        fn post_remove(&mut self, _: u8, _: bool) {}
        fn post_boot(&mut self, _: i32) {}
        fn post_migration(&mut self) {}
        fn post_pause(&mut self) {}
        fn display(&mut self, _: i64, _: bool, _: bool) {}
        fn chat_player(&mut self, _: i64, _: u64) {}
        fn chat_text(&mut self, _: i64) {}
        fn close_form(&mut self) {}
        fn open_form(&mut self, _: i64) {}
        fn push_form(&mut self, _: i64) {}
        fn cancel_game(&mut self) {}
        fn lobby_form(&mut self) {}
        fn host_migrated(&mut self) {}
        fn transfer_progress(&mut self, _: i64, _: i64) {}
        fn connect_status(&mut self, _: bool) {}
        fn retry(&mut self, _: i64) {}
        fn leave(&mut self, text_id: i64, how: Leave, message: u64) {
            self.events.push(Event::Leave(text_id, how, message));
        }
        fn play_server_sound(&mut self, _: bool) {}
        fn load_sound(&mut self, _: bool) {}
    }
    fn script() -> Script {
        Script {
            events: Vec::new(),
            records: Vec::new(),
            responses: Vec::new(),
            sent_players: Vec::new(),
            registered: None,
            saved_player: None,
            slots: [0xff; 16],
            open_slot: None,
            new_message: 0,
            tick: None,
            physics_time: 0,
            inputs: Vec::new(),
            destination: 0,
            message_type: 0,
            values: [0; 5],
            version_match: false,
            multiplayer: false,
            playing: false,
            incoming: LobbyPlayer::default(),
            checksum: 0,
            players: 0,
            locks: Vec::new(),

            client: client_record(),
            server: server_record(),
        }
    }

    #[test]
    fn lag_reports_send_the_slot_count_in_the_lobby_and_player_bits_in_game() {
        let mut lobby = script();
        report_laggers(&mut lobby, &[4, 7], false);
        report_laggers(&mut lobby, &[], true);
        assert_eq!(lobby.records, [(MSG_LAG_STATUS, vec![2, 0]), (MSG_LAG_STATUS, vec![0, 1])]);
        let mut game = script();
        game.playing = true;
        report_laggers(&mut game, &[4, 7, 4], false);
        assert_eq!(game.records, [(MSG_LAG_STATUS, vec![0x48, 0])]);
    }

    #[test]
    fn the_tables() {
        assert_eq!(ping_quality(0), 1.0);
        assert_eq!(ping_quality(50), 1.0);
        assert_eq!(ping_quality(51), 0.8);
        assert_eq!(ping_quality(150), 0.8);
        assert_eq!(ping_quality(250), 0.6);
        assert_eq!(ping_quality(500), 0.4);
        assert_eq!(ping_quality(750), 0.2);
        assert_eq!(ping_quality(751), 0.0);
        assert!(!vote_passes(0, 0));
        assert!(!vote_passes(2, 2));
        assert!(vote_passes(3, 2));
        assert!(!vote_passes(1, 2));
        assert_eq!(lag_bit(1), 1);
        assert_eq!(lag_bit(8), 0x80);
        assert_eq!(lag_bit(9), 0); // the byte cast drops the bit
        assert_eq!(lag_bit(0), 0); // a shift of -1 is x86's 31
        assert_eq!(refusal(CONNECTION_NAME_IN_USE, true), Some((IDS_PLAYER_NAME_ALREADY_EXIST_IN_GAME, Leave::Show)));
        assert_eq!(refusal(CONNECTION_GAME_IN_PROGRESS_AS_SENT, true), Some((IDS_GAME_IS_IN_PROGRESS, Leave::Show)));
        assert_eq!(refusal(CONNECTION_GAME_IN_PROGRESS, false), Some((IDS_GAME_IS_IN_PROGRESS, Leave::Versions)));
        assert_eq!(refusal(CONNECTION_GAME_IN_PROGRESS_AS_SENT, false), None);
        assert_eq!(refusal(CONNECTION_GAME_EXITING, false), Some((0, Leave::Quiet)));
        assert_eq!(refusal(CONNECTION_REMOVED_BY_HOST, true), None);
    }

    #[test]
    fn a_wrong_version_is_refused_and_unregistered() {
        // multiplayer, the version different: one response, the slot unregistered, the locks left in reverse
        let mut h = script();
        h.multiplayer = true;
        connection_request(&mut Session::new(&mut h, true), 3, 0x1234);
        assert_eq!(
            h.responses,
            [ConnectionReply {
                slot: 3,
                error: CONNECTION_VERSION_MISMATCH as i32,
                send_to: 3,
                lobby_slot: 0xff,
                unregister: true
            }]
        );
        assert_eq!(
            h.locks,
            vec![
                (Lock::CommunicationsTick, true),
                (Lock::WriteOptions, true),
                (Lock::Ping, true),
                (Lock::SlotSearch, true),
                (Lock::SlotSearch, false),
                (Lock::Ping, false),
                (Lock::WriteOptions, false),
                (Lock::CommunicationsTick, false),
            ]
        );
    }

    #[test]
    fn a_join_sends_the_complete_lobby_in_order_before_publishing_the_new_player() {
        let mut h = script();
        h.version_match = true;
        h.open_slot = Some(4);
        h.incoming.name = b"Robin".to_vec();
        h.incoming.fields.mType = 1;
        h.incoming.fields.mTeam = 3;
        h.incoming.fields.mPing = 0.25;
        h.incoming.fields.mIsReady = true;
        connection_request(&mut Session::new(&mut h, true), 7, 0);
        assert_eq!(
            h.responses,
            [ConnectionReply {
                slot: 7,
                error: CONNECTION_ACCEPTED as i32,
                send_to: 7,
                lobby_slot: 4,
                unregister: false
            }]
        );
        assert_eq!(h.registered, Some(7));
        let mut expected = h.incoming;
        expected.fields.mSlot = 4;
        assert_eq!(h.sent_players.len(), 17);
        for (index, (player, slot)) in h.sent_players[..16].iter().enumerate() {
            assert_eq!(player.fields.mSlot, index as u32);
            assert_eq!(*slot, 7);
        }
        assert_eq!(h.sent_players[4], (expected.clone(), 7));
        assert_eq!(h.sent_players[16], (expected.clone(), 7));
        assert_eq!(h.saved_player, Some((4, expected)));
    }

    #[test]
    fn a_full_game_is_refused() {
        // a single player lobby, every slot a human with another name: no name in use, no open slot
        let mut h = script();
        h.version_match = true;
        h.checksum = 0x1234;
        connection_request(&mut Session::new(&mut h, true), 2, 0x1234);
        assert_eq!(
            h.responses,
            [ConnectionReply {
                slot: 2,
                error: CONNECTION_GAME_FULL as i32,
                send_to: 2,
                lobby_slot: 0xff,
                unregister: true
            }]
        );
    }

    #[test]
    fn the_host_removed_becomes_a_client_and_stops() {
        let mut h = script();
        h.message_type = NE_CONNECTION_RESPONSE;
        h.destination = SLOT_SERVER;
        h.values[0] = CONNECTION_REMOVED_BY_HOST as usize;
        assert!(!filter_input(&mut Session::new(&mut h, true), 77));
        assert_eq!(h.events.last(), Some(&Event::BecomeClient));
    }

    #[test]
    fn a_vote_closes_when_everyone_voted() {
        // two players voted yes and no before; the third yes passes it, the votes reset
        let mut h = script();
        h.new_message = 0x1000;
        h.players = 3;
        h.server.mNumVotes = 2;
        h.server.mYesVotes = 1;
        h.server.mNoVotes = 1;
        h.server.mVoteEdict = 7;
        cast_vote(&mut Session::new(&mut h, true), 4, true, 2);
        assert!(h.server.mVoted[4]);
        assert_eq!((h.server.mVoteEdict, h.server.mNumVotes, h.server.mYesVotes, h.server.mNoVotes), (0, 0, 0, 0));
        assert_eq!(h.records, [(MSG_NEW_EDICT_ENACTED, vec![7, 3, 1, 1])]);
        assert_eq!(h.events.first(), Some(&Event::Broadcast(0x1000)));
        assert_eq!(h.events.last(), Some(&Event::Release(0x1000)));
    }

    #[test]
    fn a_refusal_while_joining_leaves() {
        for (error, text, how) in [
            (CONNECTION_BAD_CHECKSUM, IDS_ONE_OR_MORE_OF_YOUR_FILES, Leave::Show),
            (CONNECTION_VERSION_MISMATCH, IDS_TO_JOIN_THIS_GAME_YOU, Leave::Versions),
        ] {
            let mut h = script();
            h.message_type = NE_CONNECTION_RESPONSE;
            h.values[0] = error as usize;
            h.client.mUISlotNumber = 0xff;
            client_message(&mut Session::new(&mut h, false), 9);
            assert_eq!(h.events, [Event::Leave(text, how, 9)]);
        }
    }

    #[test]
    fn a_selection_takes_a_new_id() {
        let mut h = script();
        h.message_type = 0x4e;
        h.client.mFastSelectionID = 0xff;
        h.server.mFastSelectionID = 7;
        local_input(&mut Session::new(&mut h, false), 5);
        assert_eq!(h.client.mFastSelectionID, 0);
        assert!(!h.client.mIsExecutingSelection);
        assert_eq!(h.server.mFastSelectionID, 7);
        assert_eq!(h.events, [Event::FastId(5, 0), Event::Selection(5)]);
    }

    #[test]
    fn client_tick_wraps_the_physics_clock_and_uses_the_wire_bytes() {
        let mut h = script();
        h.physics_time = u32::MAX - 1;
        h.values = [0, 0x103, 0x113, 1, 1];
        communications_tick(&mut Session::new(&mut h, false), 55);
        assert_eq!(h.physics_time, 1);
        assert_eq!(h.tick, Some([0, 3, 1, 1, 19]));
    }

    #[test]
    fn physics_tick_preserves_wire_fields_and_side_specific_reference_order() {
        for server in [true, false] {
            let mut h = script();
            h.inputs = vec![71];
            h.destination = SLOT_NONE;
            h.values = [0, 3, 19, 1, 0];
            h.new_message = 70;
            communications_tick(&mut Session::new(&mut h, server), 55);
            assert_eq!(h.tick, Some([1, 3, 1, 0, 19]));
            let mut expected = [Event::Queue(70), Event::Queue(71), Event::Retain(71)];
            if !server {
                expected.swap(1, 2);
            }
            assert_eq!(h.events, expected);
        }
    }
}
