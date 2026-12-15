//! The message bodies make their decisions in execution order. GameHost
//! reads simulation records through the borrowed World and dispatches unit
//! orders directly. The game supplies network state and effects through MsgHost.
//!
//! Simulation code (RUST_PLAN 2.1): the original's world calls in its order, its reads where it read them; the
//! conversions the C++ made (`(long)` of a float, a member's type) are made as it made them.

use crate::netmsg::decisions::DecisionKind;
use crate::netmsg::execute::ffi as decide;
use crate::netmsg::records::{record_member, EE_NETMSG_RECORD_FIELD_NONE};
use crate::netmsg::units;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameMessage {
    CivUpgradesPurchased,
    CivUpgradesRequested,
    ImmediateCargoUnload,
    ImproveUnit,
    LoadMainScreen,
    LoadOrSaveGame,
    LoadUnitData,
    MigrationSlotInfo,
    SavedGroupSelect,
    SendFlare,
    SetDiplomaticStance,
    StartLoading,
    ChangeFormation,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionList {
    Toggle,
    Add,
    Replace,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleSelection {
    Remove,
    Add,
    Replace,
    Clear,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceChange {
    Add,
    Take,
    Trade,
    Tribute { received: bool },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitCommand {
    Halt,
    GoFanatic,
    Jit,
    JitToggle,
    RemoveResearch { technology: i64 },
    LockGate { locked: bool },
    RallyTime { queue: i64 },
    Behavior { index: i64 },
    Replant { player: u64 },
    HomeBase { base: u64 },
    Land,
    Scramble { x: i64, y: i64 },
    Pack { class: u64, player_id: i64 },
    Unpack { class: u64, player_id: i64, owner: u64 },
    Sphere { mode: i32, grow: bool },
    Radius { source: u64 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerCommand {
    ShiftMode { enabled: bool },
    SeesAll,
    IncrementEpic,
    Jit,
    Cheat { code: i64, arg: i64 },
    ChatType { kind: i64 },
    SendChat { target: i64, enabled: bool },
    Report { first: i64, second: i64 },
    ClearSaved { index: i64 },
    AssignSaved { index: i64 },
    Acknowledge { unit: u64 },
    LockCiv,
    Remove,
    RemoveImprovement { category: i64, item: i64 },
    UpdateHelp,
    UpdateJit,
    PatrolGroup { unit_id: i64 },
}
#[derive(Clone, Debug, PartialEq)]
pub enum WorldCommand {
    AttackPlayers { unit_id: i64, target: i64 },
    BuildGate { gate: i64, start: i64, end: i64, x: f32, y: f32 },
    Edict { edict: i64 },
    EndCinematic,
    GameSpeed { speed: f32 },
    MigratingOff,
    Lag { status: i64, detail: i64 },
    LoadPercent { player: i64, percent: i64 },
    PostPhysics { event: i64 },
    CollisionUnit { unit: i64 },
    CollisionFlags,
    Zoom { zoom: f32 },
    RecordFrames { slow: bool },
    OptionsLock { lock: bool },
    PlayerInfo { slot_index: i64, field: i64, raw: i64, ping: f32 },
    TimerExpired,
    StartGame,
    ClearSendToSlots,
    LoadResponses { count: u8 },
    SendToSlot { player: i64, index: i64 },
    AllLoaded,
    ChatLog { sender: u64 },
    ShowChat { sender: u64, local: u64, text: Option<ChatText>, observers: Option<ChatText> },
    LastChat,
    TributeText { from: u64, to_player: u64, viewer: i64, order: Vec<u8>, amounts: [u32; 7] },
    ResignText { player: u64 },
    Flush,
}
/// Localized message labels. The game owns the translated string IDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChatText {
    RunningOut,
    SelectionExpired,
    MayNotUnpack,
    SetupAll,
    SetupAllies,
    SetupEnemies,
    SetupCustom,
    Observers,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MessageSound {
    ClockTick,
    CashRegister,
}

const SLOT_NONE: u8 = 0xff;
const RESOURCE_GOLD: i64 = 5;
const UNIT_TYPE_GRANARY: u32 = 0x34;
const UNIT_TYPE_AIRPORT: u32 = 0x42;
const UNIT_TYPE_PATH_POINT: u32 = 0xdf;
const UNIT_TYPE_GRANARY_IMPROVED: u32 = 0x2ba;
const CATEGORY_AIRPLANE: u32 = 3;
const CATEGORY_PLANET_SPACESHIP: u32 = 0x22;
const MOVEMENT_SEA: u8 = 4;
const UNIT_SET_FANATICS: usize = 0x2f;

// the message types (ee/EEMessageID.h)
mod t {
    pub const EDICT_PROPOSAL: u8 = 0x41;
    pub const PAY_TRIBUTE: u8 = 0x44;
    pub const SELECT_UNIT: u8 = 0x48;
    pub const ADD_UNIT_TO_SELECTED_GROUP: u8 = 0x49;
    pub const REMOVE_UNIT_FROM_SELECTED_GROUP: u8 = 0x4a;
    pub const UNSELECT_ALL_UNITS: u8 = 0x4b;
    pub const ATTACK_UNIT: u8 = 0x4c;
    pub const PATH_TO: u8 = 0x4d;
    pub const SELECT_UNITS: u8 = 0x4e;
    pub const ADD_UNITS_TO_SELECTED_GROUP: u8 = 0x4f;
    pub const ADD_AND_REMOVE_UNITS_FROM_SELECTED_GROUP: u8 = 0x50;
    pub const GATHER_RESOURCE: u8 = 0x51;
    pub const RESEARCH_TECHNOLOGY: u8 = 0x52;
    pub const REMOVE_TECHNOLOGY: u8 = 0x53;
    pub const MAKE_WORLD_VISIBLE: u8 = 0x55;
    pub const BUILD_UNIT: u8 = 0x56;
    pub const REPAIR_UNIT: u8 = 0x57;
    pub const HALT_SELECTED_GROUP: u8 = 0x58;
    pub const BUILD_WALL: u8 = 0x59;
    pub const CHAT: u8 = 0x5a;
    pub const KILL_UNIT: u8 = 0x5c;
    pub const START_LOADING: u8 = 0x5d;
    pub const START_LOADING_RESPONSE: u8 = 0x5e;
    pub const GAME_SPEED: u8 = 0x5f;
    pub const GAME_OPTIONS: u8 = 0x60;
    pub const DROPOFF_RESOURCE: u8 = 0x61;
    pub const TOGGLE_DAY_NIGHT: u8 = 0x62;
    pub const SNAP_TO_DAYLIGHT: u8 = 0x63;
    pub const LOAD_OR_SAVE_GAME: u8 = 0x64;
    pub const TOGGLE_COLLISION_DETECTION: u8 = 0x65;
    pub const SET_RALLY_GOAL: u8 = 0x66;
    pub const LOAD_TRANSPORT: u8 = 0x67;
    pub const UNLOAD_TRANSPORT: u8 = 0x68;
    pub const HACK_A_NEW_UNIT: u8 = 0x6b;
    pub const INCREMENT_EPIC: u8 = 0x6c;
    pub const RECORD_FRAMES: u8 = 0x6d;
    pub const ZOOM_INFO: u8 = 0x6f;
    pub const ATTACK_PLAYERS: u8 = 0x70;
    pub const LOAD_UNIT_DATA: u8 = 0x71;
    pub const ADD_PATROL_POINT: u8 = 0x72;
    pub const PATROL: u8 = 0x73;
    pub const SELECT_PATROL_GROUP: u8 = 0x74;
    pub const CAST_CALAMITY: u8 = 0x75;
    pub const ALWAYS_ADD_UNIT_TO_SELECTED_GROUP: u8 = 0x76;
    pub const IMPROVE_UNIT: u8 = 0x77;
    pub const CHANGE_FORMATION: u8 = 0x78;
    pub const EXPLORE: u8 = 0x79;
    pub const UPDATE_PING_STAT: u8 = 0x7a;
    pub const LOAD_GARRISON: u8 = 0x7b;
    pub const MIGRATION_SLOT_INFO: u8 = 0x7c;
    pub const IN_GAME_CHAT: u8 = 0x7d;
    pub const CIV_UPGRADES_REQUESTED: u8 = 0x7e;
    pub const CIV_UPGRADES_PURCHASED: u8 = 0x7f;
    pub const SET_AIRPORT_COMMAND: u8 = 0x80;
    pub const REPLANT_FARMS: u8 = 0x81;
    pub const SAVED_GROUP_ADD_SELECTION: u8 = 0x82;
    pub const SAVED_GROUP_CREATE: u8 = 0x83;
    pub const SAVED_GROUP_SELECT: u8 = 0x84;
    pub const CHEAT_CODE: u8 = 0x85;
    pub const BUILD_GATE: u8 = 0x86;
    pub const CLEAR_AIRPORT_COMMANDS: u8 = 0x87;
    pub const ENTER_SHIFT_MODE: u8 = 0x88;
    pub const EXIT_SHIFT_MODE: u8 = 0x89;
    pub const STOP_ACTIVE_GROUP: u8 = 0x8a;
    pub const REMOVE_IMPROVEMENT: u8 = 0x8b;
    pub const LOCK_UNLOCK: u8 = 0x8c;
    pub const CHANGE_SELECTED_UNIT_COLLISION_SPHERE: u8 = 0x8d;
    pub const INCREMENT_RALLY_TIMER: u8 = 0x8e;
    pub const SMART_FARMERS: u8 = 0x8f;
    pub const RETURN_TO_BASE: u8 = 0x90;
    pub const GAME_RESTARTING: u8 = 0x91;
    pub const HEAL_UNIT: u8 = 0x92;
    pub const SAVED_GROUP_CLEAR: u8 = 0x93;
    pub const LOAD_PERCENT: u8 = 0x94;
    pub const IMMEDIATE_CARGO_UNLOAD: u8 = 0x95;
    pub const SELECT_THESE_UNITS: u8 = 0x96;
    pub const LOAD_MAIN_SCREEN: u8 = 0x97;
    pub const LOAD_MAIN_SCREEN_RESPONSE: u8 = 0x98;
    pub const SET_DIPLOMATIC_STANCE: u8 = 0x99;
    pub const ADD_REMOVE_RESOURCES: u8 = 0x9b;
    pub const SEND_FLARE: u8 = 0x9c;
    pub const END_CINEMATIC: u8 = 0x9d;
    pub const SET_UNIT_BEHAVIOR: u8 = 0x9e;
    pub const ATTACK_GROUND: u8 = 0x9f;
    pub const SCRAMBLE_AIRCRAFT: u8 = 0xa0;
    pub const SELECT_PLAYER_CHAT_TYPE: u8 = 0xa1;
    pub const SELECT_CUSTOM_PLAYER_FOR_CHAT: u8 = 0xa2;
    pub const RESIGN: u8 = 0xa3;
    pub const DISBAND: u8 = 0xa4;
    pub const SELF_DESTRUCT: u8 = 0xa5;
    pub const REPORT_STATISTICS: u8 = 0xa6;
    pub const CIV_TIMER_EXPIRED: u8 = 0xa7;
    pub const LAG_STATUS: u8 = 0xa8;
    pub const FULL_GAME_OPTIONS: u8 = 0xa9;
    pub const PLAYER_INFORMATION: u8 = 0xaa;
    pub const PACK_UNPACK: u8 = 0xab;
    pub const GO_FANATIC: u8 = 0xac;
    pub const JIT_MANUFACTURING: u8 = 0xad;
    pub const EXCHANGE_RESOURCES: u8 = 0xae;
}

/// A unit order: the units lane's body (ee_units' `ee_units_*`) with the message's members.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    AddPatrolPoint { x: f32, y: f32 },
    AttackGround { x: f32, y: f32 },
    AttackUnit { target: u32, queued: bool, convert: bool },
    BuildUnit { technology: i32, x: i64, y: i64, queued: bool },
    BuildWall { technology: i32, start: (f32, f32), end: (f32, f32) },
    CastCalamity { caster: u32, target: i32, x: i32, y: i32, technology: i32 },
    ClearAirportCommands,
    DropoffResource { target: u32 },
    Explore,
    Gather { target: u32, queued: bool },
    HackNewUnit { unit_type: i32, x: f32, y: f32, player_id: i64 },
    HealUnit { target: u32 },
    LoadGarrison { target: u32 },
    LoadTransport { transport: u32, passenger: i32 },
    PathTo { x: f32, y: f32, facing: f32, forced: bool, rotating: bool, queued: bool, group_movement: bool },
    Patrol { target: i32 },
    Repair { target: u32, queued: bool },
    Research { building: u32, technology: i32, five: u8 },
    SetAirportCommand { x: f32, y: f32, command: i32, target: i32, queued: u8 },
    SetRallyGoal { building: u32, x: f32, y: f32, target: i32, queued: u8 },
    SmartFarmers { target: u32 },
    StopActiveGroup,
    UnloadTransport { x: i64, y: i64 },
}

/// Only pathing and unit creation write a result back into the message record.
#[derive(Debug, PartialEq)]
pub enum OrderResult {
    Done,
    Moved { x: f32, y: f32 },
    Created(i32),
}

/// Duplicate response suppression belongs to the session that accepted the
/// response. A replacement server starts with empty tallies.
#[derive(Default)]
pub struct LoadingReplies {
    main_slots: Vec<u8>,
    main_count: u8,
    loading_slots: Vec<u8>,
}

impl LoadingReplies {
    fn main(&mut self, slot: u8, count: bool) -> Option<u8> {
        if self.main_count == 0 {
            self.main_slots.clear();
        }
        if self.main_slots.contains(&slot) {
            return None;
        }
        self.main_slots.push(slot);
        if count {
            self.main_count = self.main_count.wrapping_add(1);
        }
        Some(self.main_count)
    }

    fn loading(&mut self, slot: u8, first: bool) -> bool {
        if first {
            self.loading_slots.clear();
        }
        if self.loading_slots.contains(&slot) {
            return false;
        }
        self.loading_slots.push(slot);
        true
    }
}

/// What the bodies ask of the world.
pub trait MsgHost {
    type Server: Copy;
    fn loading_server(&mut self) -> Self::Server;
    /// Borrow only while updating the slot bookkeeping, never over a network command.
    fn with_replies<R>(&mut self, server: Self::Server, edit: impl FnOnce(&mut LoadingReplies) -> R) -> Option<R>;

    #[cfg(test)]
    fn inspect<R>(&mut self, read: impl FnOnce(&mut dyn Simulation) -> R) -> R;

    #[cfg(not(test))]
    fn inspect<R>(&mut self, read: impl FnOnce(&mut dyn Simulation) -> R) -> R {
        use crate::units::{group_host::GameGroups, group_obj::GroupHost};
        GameGroups.inspect(|world, _| read(&mut View(world)))
    }
    fn executing_selection(&mut self) -> bool;
    fn is_server(&mut self) -> bool;
    fn is_playback(&mut self) -> bool;
    fn collision_mode(&mut self) -> i32;
    fn loaded_humans(&mut self) -> i16;
    fn load_responses(&mut self) -> u8;
    fn humans(&mut self) -> u8;

    fn sender(&mut self, message: u64) -> u64;
    fn player(&mut self, index: i64) -> u64;
    fn current(&mut self) -> u64;
    fn group(&mut self, player: u64) -> u64;
    fn saved_group(&mut self, player: u64, index: i64) -> u64;
    fn group_add(&mut self, handle: u64, unit: u64);
    fn group_clear(&mut self, handle: u64);
    fn kill(&mut self, unit: u64);
    fn can_delete(&mut self, unit: u64) -> bool;
    fn as_complex(&mut self, unit: u64) -> u64;
    fn decision(&mut self, kind: DecisionKind, values: &[i64]);
    fn chat_text(&mut self, text: ChatText, unless_empty: bool);
    fn sound(&mut self, sound: MessageSound);
    fn game_message(&mut self, message: u64, body: GameMessage);
    fn select_list(&mut self, player: u64, how: SelectionList, ids: &[i32]);
    fn select(&mut self, player: u64, how: SingleSelection, id: i64);
    fn resource(&mut self, player: u64, change: ResourceChange, resource: i64, amount: i64);
    fn disband(&mut self, player: u64, unit: u64, fraction: f32);
    fn delete_refund(&mut self, unit: u64);
    fn unit_command(&mut self, unit: u64, command: UnitCommand);
    fn player_command(&mut self, player: u64, command: PlayerCommand);
    fn world_command(&mut self, message: u64, command: WorldCommand);
    fn option(&mut self, message: u64, key: i64, value: i64);
    fn lock_selection(&mut self, lock: bool);
    fn mark_local_selection(&mut self, local: bool);
    fn selection_id(&mut self) -> u8;
    fn last_selection_id(&mut self, player: u64) -> u8;
    fn set_last_selection_id(&mut self, player: u64, id: u8);
    fn copy_selection(&mut self, player: u64);
    fn reset_selection(&mut self, player: u64);
    fn disable_jit(&mut self, player: u64);

    fn can_place(&mut self, player: u64, kind: i64, at: [i64; 2], tile: [i64; 2]) -> bool;
    fn order(&mut self, player: u64, group: u64, order: Order) -> OrderResult;
}

/// A record's members by wire index (ee_netmsg records.rs: `EEMRecord::Get<T>(i)`).
pub struct Record<'a> {
    message_type: u8,
    bytes: &'a mut [u8],
}

impl<'a> Record<'a> {
    pub fn new(message_type: u8, bytes: &'a mut [u8]) -> Self {
        Record { message_type, bytes }
    }

    fn at(&self, index: u32, size: usize) -> usize {
        let f = record_member(self.message_type, index);
        assert!(
            f.kind != EE_NETMSG_RECORD_FIELD_NONE && f.size as usize == size,
            "ee_netmsg: member {index} of {:#x} is not {size} bytes",
            self.message_type
        );
        f.offset as usize
    }

    fn get<const N: usize>(&self, index: u32) -> [u8; N] {
        let at = self.at(index, N);
        self.bytes[at..at + N].try_into().unwrap()
    }

    pub fn u8(&self, index: u32) -> u8 {
        self.get::<1>(index)[0]
    }
    pub fn bool(&self, index: u32) -> bool {
        self.u8(index) != 0
    }
    pub fn u16(&self, index: u32) -> u16 {
        u16::from_le_bytes(self.get(index))
    }
    pub fn i32(&self, index: u32) -> i32 {
        i32::from_le_bytes(self.get(index))
    }
    pub fn u32(&self, index: u32) -> u32 {
        u32::from_le_bytes(self.get(index))
    }
    pub fn f32(&self, index: u32) -> f32 {
        f32::from_le_bytes(self.get(index))
    }
    pub fn point(&self, index: u32) -> (f32, f32) {
        let b: [u8; 8] = self.get(index);
        (f32::from_le_bytes(b[..4].try_into().unwrap()), f32::from_le_bytes(b[4..].try_into().unwrap()))
    }
    fn set(&mut self, index: u32, value: &[u8]) {
        let at = self.at(index, value.len());
        self.bytes[at..at + value.len()].copy_from_slice(value);
    }
    pub fn set_i32(&mut self, index: u32, value: i32) {
        self.set(index, &value.to_le_bytes());
    }
    pub fn set_u32(&mut self, index: u32, value: u32) {
        self.set(index, &value.to_le_bytes());
    }
    pub fn set_f32(&mut self, index: u32, value: f32) {
        self.set(index, &value.to_le_bytes());
    }
}

/// The C++ `(long)` of a float: truncation, the conversion's "indefinite" value out of range (`long` is 32 bits on
/// Windows, 64 on LP64).
pub fn i32(value: f32) -> i64 {
    if cfg!(windows) {
        if value > -2_147_483_904.0 && value < 2_147_483_648.0 {
            value as i64
        } else {
            i32::MIN as i64
        }
    } else if value > -9.223_373e18 && value < 9.223_372e18 {
        value as i64
    } else {
        i64::MIN
    }
}

/// The box selection's ids from its compressed bytes (`DecompressUnits`; `EESelectUnitsIDs`).
pub fn box_ids(list: &[u8]) -> Vec<i32> {
    let mut buffer = [0u8; 256];
    let n = list.len().min(256);
    buffer[..n].copy_from_slice(&list[..n]);
    let mut ids = Vec::new();
    units::decompress(&buffer, list.len() as u8, &mut ids);
    ids.truncate(0x100);
    ids
}

/// One body's context: the host, the message, its originating slot, its record, its list.
struct Body<'h, 'r, H: MsgHost + ?Sized> {
    h: &'h mut H,
    message: u64,
    slot: u8,
    m: Record<'r>,
    list: &'r [u8],
}

impl<H: MsgHost + ?Sized> Body<'_, '_, H> {
    fn sender(&mut self) -> u64 {
        self.h.sender(self.message)
    }
    fn player(&mut self, index: i64) -> u64 {
        self.h.player(index)
    }
    fn current(&mut self) -> u64 {
        self.h.current()
    }
    fn group(&mut self, player: u64) -> u64 {
        self.h.group(player)
    }
    fn count(&mut self, group: u64) -> u32 {
        self.h.inspect(|v| v.group_count(group))
    }
    fn first(&mut self, group: u64) -> u64 {
        self.h.inspect(|v| v.group_unit(group, 0))
    }
    fn decision(&mut self, kind: DecisionKind, values: &[i64]) {
        self.h.decision(kind, values);
    }
    fn chat_text(&mut self, text: ChatText, unless_empty: bool) {
        self.h.chat_text(text, unless_empty);
    }
    fn sound(&mut self, sound: MessageSound) {
        self.h.sound(sound);
    }
    fn body(&mut self, body: GameMessage) {
        self.h.game_message(self.message, body);
    }
    /// The sender's order on its selection.
    fn order(&mut self, order: Order) -> OrderResult {
        let player = self.sender();
        let group = self.group(player);
        self.h.order(player, group, order)
    }

    /// The selection toggles' passes (twice while a selection is replayed), recorded.
    fn passes(&mut self) -> u32 {
        let executing = self.h.executing_selection() as u8;
        let passes = decide::ee_netmsg_selection_passes(executing);
        self.decision(DecisionKind::SelectionPasses, &[executing as i64, passes as i64]);
        passes
    }

    /// Project each member and the facts needed for its order in one read.
    /// A command can modify the group. Resolve the next index after it returns.
    fn each_selected<R>(
        &mut self,
        group: u64,
        recount: bool,
        mut select: impl FnMut(&mut dyn Simulation, u64) -> R,
        mut apply: impl FnMut(&mut Self, u64, R),
    ) {
        let n = self.count(group);
        let mut i = 0;
        while recount || i < n {
            let Some((u, facts)) = self.h.inspect(|v| {
                if recount && i >= v.group_count(group) {
                    return None;
                }
                let u = v.group_unit(group, i);
                Some((u, select(v, u)))
            }) else {
                break;
            };
            apply(self, u, facts);
            i += 1;
        }
    }

    fn each_unit(&mut self, group: u64, recount: bool, mut f: impl FnMut(&mut Self, u64)) {
        self.each_selected(group, recount, |_, _| (), |b, u, ()| f(b, u));
    }

    /// `ExecuteMessage`'s and the playback bodies' test: a recorded game playing back, the sender the local player.
    fn local_playback(&mut self) -> bool {
        if !self.h.is_playback() {
            return false;
        }
        let local = self.current();
        self.slot == self.h.inspect(|v| v.slot(local))
    }
}

fn is_granary(unit_type: u32) -> bool {
    unit_type == UNIT_TYPE_GRANARY_IMPROVED || unit_type == UNIT_TYPE_GRANARY
}

fn is_aircraft(category: u32) -> bool {
    category == CATEGORY_AIRPLANE || category == CATEGORY_PLANET_SPACESHIP
}

/// `EEMessage::ExecuteSelectionMessage` (0x4b8cf7, `selection`) and `ExecuteMessage` (0x4b8e86): the physics' two
/// ways to run a message. A selection runs under the fast-selection lock, marked local on a client for the local
/// sender, records its selection id for the sender and copies into the local selected group when its id is current;
/// the sender's JIT flag is cleared. A command runs when its selection id is the sender's last one (Game Restarting
/// always; on a client Migration Slot Info too), else the sender's selection is undone. Each decision recorded.
#[allow(clippy::too_many_arguments)]
pub fn execute_framed<H: MsgHost + ?Sized>(
    h: &mut H,
    message: u64,
    message_type: u8,
    slot: u8,
    fast_id: u8,
    record: &mut [u8],
    list: &[u8],
    selection: bool,
) {
    let mut b = Body { h, message, slot, m: Record::new(message_type, record), list };
    let p = b.sender();
    if p == 0 {
        return;
    }
    let server = b.h.is_server() as u8;
    if selection {
        let current = b.current();
        let local = b.h.inspect(|v| v.player_id(p) == v.player_id(current)) as u8;
        b.h.lock_selection(true);
        let marks = decide::ee_netmsg_selection_marks_local(server, local);
        b.decision(DecisionKind::SelectionMarksLocal, &[server as i64, local as i64, marks as i64]);
        if marks != 0 {
            b.h.mark_local_selection(true);
        }
        let Body { h, m, list, .. } = &mut b;
        execute(*h, message, message_type, slot, m.bytes, list);
        if marks != 0 {
            b.h.mark_local_selection(false);
        }
        let current_id = b.h.selection_id();
        let copies = decide::ee_netmsg_selection_copies(local, fast_id, current_id);
        b.decision(DecisionKind::SelectionCopies, &[local as i64, fast_id as i64, current_id as i64, copies as i64]);
        if copies != 0 {
            b.h.copy_selection(p);
        }
        b.h.set_last_selection_id(p, fast_id);
        b.h.lock_selection(false);
        b.h.disable_jit(p);
    } else {
        b.h.lock_selection(true);
        let last = b.h.last_selection_id(p);
        let runs = decide::ee_netmsg_command_runs(server, message_type, fast_id, last);
        b.decision(
            DecisionKind::CommandRuns,
            &[server as i64, message_type as i64, fast_id as i64, last as i64, runs as i64],
        );
        if runs == 0 {
            b.h.reset_selection(p);
        } else {
            let Body { h, m, list, .. } = &mut b;
            execute(*h, message, message_type, slot, m.bytes, list);
        }
        b.h.lock_selection(false);
    }
}

/// Runs the type's body (a type with none does nothing): `EEMRecord::Execute`.
pub fn execute<H: MsgHost + ?Sized>(
    h: &mut H,
    message: u64,
    message_type: u8,
    slot: u8,
    record: &mut [u8],
    list: &[u8],
) {
    let mut b = Body { h, message, slot, m: Record::new(message_type, record), list };
    if !selection(&mut b, message_type) && !orders(&mut b, message_type) && !units_bodies(&mut b, message_type) {
        players(&mut b, message_type);
    }
}

/// The selection's messages.
fn selection<H: MsgHost + ?Sized>(b: &mut Body<'_, '_, H>, message_type: u8) -> bool {
    match message_type {
        // EEMSelectUnits (0x4c606b), EEMAddUnitsToSelectedGroup (0x4bb44b): the box selection's units
        t::SELECT_UNITS | t::ADD_UNITS_TO_SELECTED_GROUP => {
            let p = b.sender();
            let ids = box_ids(b.list);
            b.h.select_list(
                p,
                if message_type == t::SELECT_UNITS { SelectionList::Replace } else { SelectionList::Add },
                &ids,
            );
        }
        // EEMAddAndRemoveUnitsFromSelectedGroup (0x4badd0): toggles them (twice while a selection is replayed)
        t::ADD_AND_REMOVE_UNITS_FROM_SELECTED_GROUP => {
            let p = b.sender();
            let ids = box_ids(b.list);
            for _ in 0..b.passes() {
                b.h.select_list(p, SelectionList::Toggle, &ids);
            }
        }
        // EEMAddUnitToSelectedGroup (0x4bb2a2): toggles one unit (twice while a selection is replayed)
        t::ADD_UNIT_TO_SELECTED_GROUP => {
            let p = b.sender();
            let id = b.m.u32(1) as i64;
            let u = b.h.inspect(|v| v.unit_by_id(id as u32));
            if u != 0 {
                for _ in 0..b.passes() {
                    let g = b.group(p);
                    let holds = b.h.inspect(|v| {
                        let c = v.complex(u);
                        v.group_contains(g, c)
                    });
                    b.h.select(p, if holds { SingleSelection::Remove } else { SingleSelection::Add }, id);
                }
            }
        }
        // EEMAlwaysAddUnitToSelectedGroup (0x4bb479): adds the unit if it still exists (never removes it)
        t::ALWAYS_ADD_UNIT_TO_SELECTED_GROUP => {
            let p = b.sender();
            let id = b.m.u32(1) as i64;
            if b.h.inspect(|v| v.unit_by_id(id as u32)) != 0 {
                b.h.select(p, SingleSelection::Add, id);
            }
        }
        // EEMRemoveUnitFromSelectedGroup (0x4c3d36), EEMSelectUnit (0x4c5c80), EEMUnselectAllUnits (0x4c889e)
        t::REMOVE_UNIT_FROM_SELECTED_GROUP | t::SELECT_UNIT | t::UNSELECT_ALL_UNITS => {
            let p = b.sender();
            let (which, id) = match message_type {
                t::REMOVE_UNIT_FROM_SELECTED_GROUP => (SingleSelection::Remove, b.m.i32(1) as i64),
                t::SELECT_UNIT => (SingleSelection::Replace, b.m.u32(1) as i64),
                _ => (SingleSelection::Clear, 0),
            };
            b.h.select(p, which, id);
        }
        // EEMSelectTheseUnits (0x4c5aaa): the selection replaced by the listed units that still exist
        t::SELECT_THESE_UNITS => {
            let p = b.sender();
            let g = b.group(p);
            b.h.group_clear(g);
            let ids: Vec<i32> = b.list.as_chunks::<4>().0.iter().map(|c| i32::from_le_bytes(*c)).collect();
            for id in ids {
                // a listed unit may have died between sending and executing (it used to be read through NULL)
                let complex = b.h.inspect(|v| {
                    let u = v.unit_by_id(id as u32);
                    (u != 0).then(|| v.complex(u))
                });
                if let Some(c) = complex {
                    b.h.group_add(g, c);
                }
            }
        }
        // EEMSavedGroupAddSelection (0x4c4fd1): the saved group's units the selection lacks
        t::SAVED_GROUP_ADD_SELECTION => {
            let p = b.sender();
            let saved = b.h.saved_group(p, b.m.u8(1) as i64);
            let active = b.group(p);
            b.each_selected(
                saved,
                true,
                |v, u| u != 0 && !v.group_contains(active, u),
                |b, u, missing| {
                    if missing {
                        b.h.group_add(active, u);
                    }
                },
            );
        }
        // EEMSavedGroupClear (0x4c5117): a saved group with units emptied
        t::SAVED_GROUP_CLEAR => {
            let p = b.sender();
            let k = b.m.u8(1) as i64;
            let saved = b.h.saved_group(p, k);
            if saved != 0 && b.count(saved) > 0 {
                b.h.player_command(p, PlayerCommand::ClearSaved { index: k });
            }
        }
        // EEMSavedGroupCreate (0x4c522e): the selection saved (when anything is selected)
        t::SAVED_GROUP_CREATE => {
            let p = b.sender();
            let g = b.group(p);
            if b.count(g) > 0 {
                b.h.player_command(p, PlayerCommand::AssignSaved { index: b.m.u8(1) as i64 });
            }
        }
        // EEMSelectPatrolGroup (0x4c587f)
        t::SELECT_PATROL_GROUP => {
            let p = b.sender();
            b.h.player_command(p, PlayerCommand::PatrolGroup { unit_id: b.m.i32(1) as i64 });
        }
        _ => return false,
    }
    true
}

/// The unit orders (ee_units' bodies).
fn orders<H: MsgHost + ?Sized>(b: &mut Body<'_, '_, H>, message_type: u8) -> bool {
    let m = &b.m;
    let order = match message_type {
        t::ADD_PATROL_POINT => {
            let (x, y) = m.point(1);
            Order::AddPatrolPoint { x, y }
        }
        t::ATTACK_GROUND => Order::AttackGround { x: m.f32(1), y: m.f32(2) },
        t::ATTACK_UNIT => Order::AttackUnit { target: m.i32(1) as u32, queued: m.bool(2), convert: m.bool(3) },
        t::BUILD_UNIT => {
            // the tile: the point's (long) casts, as the original's
            let (x, y) = m.point(1);
            Order::BuildUnit { technology: m.i32(2), x: i32(x), y: i32(y), queued: m.u8(3) != 0 }
        }
        t::CAST_CALAMITY => Order::CastCalamity {
            caster: m.i32(1) as u32,
            target: m.i32(2),
            x: m.i32(3),
            y: m.i32(4),
            technology: m.i32(5),
        },
        t::CLEAR_AIRPORT_COMMANDS => Order::ClearAirportCommands,
        t::DROPOFF_RESOURCE => Order::DropoffResource { target: m.i32(1) as u32 },
        t::EXPLORE => Order::Explore,
        t::GATHER_RESOURCE => Order::Gather { target: m.i32(1) as u32, queued: m.bool(2) },
        t::HEAL_UNIT => Order::HealUnit { target: m.i32(1) as u32 },
        t::LOAD_GARRISON => Order::LoadGarrison { target: m.i32(1) as u32 },
        t::LOAD_TRANSPORT => Order::LoadTransport { transport: m.i32(1) as u32, passenger: m.i32(2) },
        t::PATH_TO => Order::PathTo {
            facing: m.f32(1),
            x: m.f32(2),
            y: m.f32(3),
            forced: m.bool(4),
            rotating: m.bool(5),
            queued: m.bool(6),
            group_movement: m.bool(7),
        },
        t::PATROL => Order::Patrol { target: m.i32(1) },
        t::REPAIR_UNIT => Order::Repair { target: m.i32(1) as u32, queued: m.bool(2) },
        t::RESEARCH_TECHNOLOGY => {
            Order::Research { building: m.i32(1) as u32, technology: m.i32(2), five: m.bool(3) as u8 }
        }
        t::SET_AIRPORT_COMMAND => {
            let (x, y) = m.point(1);
            Order::SetAirportCommand { x, y, command: m.i32(2), target: m.i32(3), queued: m.u8(4) }
        }
        t::SMART_FARMERS => Order::SmartFarmers { target: m.i32(1) as u32 },
        t::STOP_ACTIVE_GROUP => Order::StopActiveGroup,
        t::UNLOAD_TRANSPORT => Order::UnloadTransport { x: m.i32(2) as i64, y: m.i32(3) as i64 },
        // the wall: the message's player's selection
        t::BUILD_WALL => {
            let o = Order::BuildWall { technology: m.i32(3), start: m.point(1), end: m.point(2) };
            let p = b.player(b.m.i32(4) as i64);
            let g = b.group(p);
            b.h.order(p, g, o);
            return true;
        }
        // the rally goal and the cheat's unit: the sender alone
        t::SET_RALLY_GOAL => {
            let (x, y) = m.point(1);
            let o = Order::SetRallyGoal { building: m.i32(3) as u32, x, y, target: m.i32(2), queued: m.u8(4) };
            let p = b.sender();
            b.h.order(p, 0, o);
            return true;
        }
        t::HACK_A_NEW_UNIT => {
            // the message keeps the class made
            let (x, y) = m.point(2);
            let o = Order::HackNewUnit { unit_type: m.i32(1), x, y, player_id: m.u8(3) as i64 };
            let p = b.sender();
            if let OrderResult::Created(class) = b.h.order(p, 0, o) {
                b.m.set_i32(1, class);
            }
            return true;
        }
        _ => return false,
    };
    if let OrderResult::Moved { x, y } = b.order(order) {
        // the Rust may move the point: the record keeps it
        b.m.set_f32(2, x);
        b.m.set_f32(3, y);
    }
    true
}

/// The bodies over the sender's selected units.
fn units_bodies<H: MsgHost + ?Sized>(b: &mut Body<'_, '_, H>, message_type: u8) -> bool {
    match message_type {
        // EEMDisband (0x4bd82a): the living, disbandable units refunded 75% of their cost scaled by health, killed;
        // the cash register for the local player
        t::DISBAND => {
            let p = b.sender();
            let g = b.group(p);
            if b.first(g) != 0 {
                b.each_selected(
                    g,
                    false,
                    |v, u| {
                        let hp = i64::from(v.hp(u));
                        if hp > 0 {
                            (hp, i64::from(v.max_hp(u)), v.can_disband(u))
                        } else {
                            (hp, 1, false)
                        }
                    },
                    |b, u, (hp, max, can)| {
                        let (refund, fraction) = match crate::netmsg::execute::disband_refund(hp, max, can) {
                            Some(f) => (1u8, f),
                            None => (0u8, 0.0f32),
                        };
                        b.decision(
                            DecisionKind::DisbandRefund,
                            &[hp, max, can as i64, refund as i64, fraction.to_bits() as i64],
                        );
                        if refund != 0 {
                            b.h.disband(p, u, fraction);
                        }
                    },
                );
                if p == b.current() {
                    b.sound(MessageSound::CashRegister);
                }
            }
        }
        // EEMGoFanatic (0x4bf3ba): the living units of unit set 0x2f, last first
        t::GO_FANATIC => {
            let p = b.sender();
            let g = b.group(p);
            for i in (0..b.count(g)).rev() {
                let fanatic = b.h.inspect(|v| {
                    let u = v.group_unit(g, i);
                    (v.in_set(u, UNIT_SET_FANATICS) && v.hp(u) > 0).then_some(u)
                });
                if let Some(u) = fanatic {
                    b.h.unit_command(u, UnitCommand::GoFanatic);
                }
            }
        }
        // EEMHaltSelectedGroup (0x4bf8c8): every unit's goals cleared, idle
        t::HALT_SELECTED_GROUP => {
            let p = b.sender();
            let g = b.group(p);
            b.each_unit(g, false, |b, u| b.h.unit_command(u, UnitCommand::Halt));
        }
        // EEMIncrementRallyTimer (0x4c0170): 60 s more on the queue of every selected airport that holds goals
        t::INCREMENT_RALLY_TIMER => {
            let p = b.sender();
            let g = b.group(p);
            let queue = b.m.u8(1) as i64;
            b.each_selected(
                g,
                true,
                |v, u| u != 0 && v.unit_type(u) == UNIT_TYPE_AIRPORT,
                |b, u, airport| {
                    if airport {
                        b.h.unit_command(u, UnitCommand::RallyTime { queue });
                    }
                },
            );
        }
        // EEMJITManufacturing (0x4c036f): JIT toggled on the living units and on the player
        t::JIT_MANUFACTURING => {
            let p = b.sender();
            let g = b.group(p);
            b.each_selected(
                g,
                false,
                |v, u| (v.complex(u), v.hp(u)),
                |b, _, (c, hp)| {
                    if hp > 0 && c != 0 {
                        b.h.unit_command(c, UnitCommand::Jit);
                    }
                },
            );
            b.h.player_command(p, PlayerCommand::Jit);
        }
        // EEMKillUnit (0x4c051c): the first unit (or every unit) that may be deleted, unfinished buildings refunded
        t::KILL_UNIT => {
            let p = b.sender();
            let g = b.group(p);
            if g != 0 {
                if b.m.u8(1) == 0 {
                    let f = b.first(g);
                    let u = if f != 0 { b.h.as_complex(f) } else { 0 };
                    delete_unit(b, u);
                } else {
                    b.each_unit(g, false, |b, u| delete_unit(b, u));
                }
            }
        }
        // EEMLockUnlock (0x4c1fb6): every selected gate (with its second and fourth parts) locked or unlocked
        t::LOCK_UNLOCK => {
            let p = b.sender();
            let g = b.group(p);
            let lock = b.m.bool(1) as i64;
            if b.first(g) != 0 {
                b.each_unit(g, false, |b, u| b.h.unit_command(u, UnitCommand::LockGate { locked: lock != 0 }));
            }
        }
        // EEMPackUnpack (0x4c2683): the living units replaced by their packed or unpacked class; a unit with no
        // room to unpack stays packed, and the local player is told
        t::PACK_UNPACK => {
            let p = b.sender();
            let g = b.group(p);
            let pack = b.m.bool(1);
            let mut no_room = false;
            if b.first(g) != 0 {
                let id = i64::from(b.h.inspect(|v| v.player_id(p)));
                b.each_selected(
                    g,
                    false,
                    |v, u| {
                        if v.hp(u) <= 0 || v.packed(u) == pack {
                            return None;
                        }
                        let class = v.packed_class(u);
                        if class == 0 {
                            return None;
                        }
                        let at = (!pack).then(|| (i64::from(v.tile_x(u)), i64::from(v.tile_y(u))));
                        Some((class, at))
                    },
                    |b, u, plan| {
                        let Some((class, at)) = plan else {
                            return;
                        };
                        if let Some((x, y)) = at {
                            if can_unpack(b, class, p, x, y) {
                                b.h.unit_command(u, UnitCommand::Unpack { class, player_id: id, owner: p });
                            } else {
                                no_room = true;
                            }
                        } else {
                            b.h.unit_command(u, UnitCommand::Pack { class, player_id: id });
                        }
                    },
                );
            }
            if no_room && p == b.current() {
                b.chat_text(ChatText::MayNotUnpack, true);
            }
        }
        // EEMRemoveImprovement (0x4c45b8): the improvement out of the queue of every living selected building of
        // the clicked unit's type
        t::REMOVE_IMPROVEMENT => {
            let p = b.sender();
            let g = b.group(p);
            let id = b.m.i32(1) as u32;
            if let Some(kind) = b.h.inspect(|v| v.living_type(id)) {
                let improvement = b.m.i32(2) as i64;
                b.each_selected(
                    g,
                    false,
                    |v, o| {
                        let other = v.unit_type(o);
                        v.hp(o) > 0 && other == kind && v.complex(o) != 0
                    },
                    |b, _, matches| {
                        if matches {
                            b.h.player_command(
                                p,
                                PlayerCommand::RemoveImprovement { category: i64::from(kind), item: improvement },
                            );
                        }
                    },
                );
            }
        }
        // EEMRemoveTechnology (0x4c4766): the research cancelled (five times if asked) or JIT toggled at each
        // living selected building of the clicked building's type; the JIT button refreshed for the local player
        t::REMOVE_TECHNOLOGY => {
            let p = b.sender();
            let g = b.group(p);
            let id = b.m.i32(1) as u32;
            let (technology, jit, five) = (b.m.i32(2) as i64, b.m.bool(3), b.m.bool(4));
            if let Some(kind) = b.h.inspect(|v| v.living_type(id)) {
                b.each_selected(
                    g,
                    false,
                    |v, o| {
                        let c = v.complex(o);
                        (v.hp(o) > 0 && v.unit_type(o) == kind && c != 0).then_some(c)
                    },
                    |b, _, building| {
                        if let Some(c) = building {
                            if five {
                                for _ in 0..5 {
                                    b.h.unit_command(c, UnitCommand::RemoveResearch { technology });
                                }
                            } else if jit {
                                b.h.unit_command(c, UnitCommand::JitToggle);
                            } else {
                                b.h.unit_command(c, UnitCommand::RemoveResearch { technology });
                            }
                            b.h.player_command(p, PlayerCommand::UpdateJit);
                        }
                    },
                );
            }
        }
        // EEMReplantFarms (0x4c41da): the granary replanted (-1: every selected granary, when the first is one)
        t::REPLANT_FARMS => {
            let id = b.m.i32(1);
            if id == -1 {
                let p = b.sender();
                let g = b.group(p);
                if b.h.inspect(|v| {
                    let f = v.group_unit(g, 0);
                    f != 0 && is_granary(v.unit_type(f))
                }) {
                    b.each_selected(
                        g,
                        false,
                        |v, u| is_granary(v.unit_type(u)),
                        |b, u, granary| {
                            if granary {
                                b.h.unit_command(u, UnitCommand::Replant { player: p });
                            }
                        },
                    );
                    b.h.world_command(b.message, WorldCommand::Flush);
                }
            } else {
                if let Some((farm, owner)) = b.h.inspect(|v| {
                    let u = v.unit_by_id(id as u32);
                    if u == 0 || !v.has_tile(u) {
                        return None;
                    }
                    let farm = v.complex(u);
                    is_granary(v.unit_type(farm)).then(|| (farm, v.owner(farm)))
                }) {
                    b.h.unit_command(farm, UnitCommand::Replant { player: owner });
                    b.h.world_command(b.message, WorldCommand::Flush);
                }
            }
        }
        // EEMReturnToBase (0x4c4e02): the target the home base of the selected aircraft in flight (their flight
        // time reset unless kept); the last one acknowledges
        t::RETURN_TO_BASE => {
            let p = b.sender();
            let g = b.group(p);
            let id = b.m.i32(1) as u32;
            let keep = b.m.bool(2);
            let base = b.h.inspect(|v| {
                let unit = v.unit_by_id(id);
                if unit == 0 {
                    0
                } else {
                    v.complex(unit)
                }
            });
            if base != 0 {
                let mut last = 0;
                b.each_selected(
                    g,
                    true,
                    |v, u| u != 0 && is_aircraft(v.category(u)) && v.flight_time(u) > 0,
                    |b, u, flying| {
                        if flying {
                            b.h.unit_command(u, UnitCommand::HomeBase { base });
                            if !keep {
                                b.h.unit_command(u, UnitCommand::Land);
                            }
                            last = u;
                        }
                    },
                );
                if last != 0 {
                    b.h.player_command(p, PlayerCommand::Acknowledge { unit: last });
                }
            }
        }
        // EEMScrambleAircraft (0x4c5587): an airplane sent to the point
        t::SCRAMBLE_AIRCRAFT => {
            let id = b.m.i32(3) as u32;
            if let Some(a) = b.h.inspect(|v| {
                let u = v.unit_by_id(id);
                if u == 0 {
                    return None;
                }
                let a = v.complex(u);
                (a != 0 && is_aircraft(v.category(a))).then_some(a)
            }) {
                let (x, y) = (b.m.i32(1) as i64, b.m.i32(2) as i64);
                b.h.unit_command(a, UnitCommand::Scramble { x, y });
            }
        }
        // EEMSelfDestruct (0x4c626c): the living units with a death-spawn class killed; the first acknowledges
        t::SELF_DESTRUCT => {
            let p = b.sender();
            let g = b.group(p);
            if b.first(g) != 0 {
                b.each_selected(
                    g,
                    false,
                    |v, u| v.hp(u) > 0 && v.death_spawn(u),
                    |b, u, spawn| {
                        if spawn {
                            b.h.kill(u);
                        }
                    },
                );
                let f = b.first(g);
                b.h.player_command(p, PlayerCommand::Acknowledge { unit: f });
            }
        }
        // EEMSetUnitBehavior (0x4c8df1): the stance of the units that can change it
        t::SET_UNIT_BEHAVIOR => {
            let p = b.sender();
            let g = b.group(p);
            let behavior = b.m.i32(1) as i64;
            b.each_selected(
                g,
                true,
                |v, u| v.can_change_behavior(u),
                |b, u, can_change| {
                    if can_change {
                        b.h.unit_command(u, UnitCommand::Behavior { index: behavior });
                    }
                },
            );
        }
        // EEMChangeSelectedUnitCollisionSphere (0x4bcb62), debug: the first unit's class's inner or outer sphere
        // (collision sphere mode 9/10) grown or shrunk by 0.05, its radius refreshed; for a sea unit the other units
        // of its type take the radius too
        t::CHANGE_SELECTED_UNIT_COLLISION_SPHERE => {
            let p = b.sender();
            let g = b.group(p);
            if g == 0 {
                return true;
            }
            let (u, sea) = b.h.inspect(|v| {
                let u = v.group_unit(g, 0);
                (u, (u != 0 && v.domains(u) & MOVEMENT_SEA != 0).then(|| (v.unit_type(u), v.player_count())))
            });
            if u == 0 {
                return true;
            }
            let mut others = Vec::new();
            if let Some((kind, count)) = sea {
                for i in 1..count {
                    let pl = b.player(i as i64);
                    if pl == 0 {
                        continue;
                    }
                    b.h.inspect(|v| {
                        let mut o = v.first_unit(pl);
                        while o != 0 {
                            let c = v.complex(o);
                            if c != 0 && v.unit_type(o) == kind {
                                others.push(c);
                            }
                            o = v.next(o);
                        }
                    });
                }
            }
            let mode = b.h.collision_mode();
            if mode != 9 && mode != 10 {
                return true;
            }
            b.h.unit_command(u, UnitCommand::Sphere { mode, grow: b.m.bool(1) });
            for o in others {
                b.h.unit_command(o, UnitCommand::Radius { source: u });
            }
        }
        _ => return false,
    }
    true
}

/// `EEMKillUnit`'s test for one unit: alive (or a path point) and deletable; an unfinished, paid-for land building
/// that is not a granary refunded first (`IsRefundable` 0x4c04d0).
fn delete_unit<H: MsgHost + ?Sized>(b: &mut Body<'_, '_, H>, u: u64) {
    if u == 0 || !b.h.inspect(|v| v.unit_type(u) == UNIT_TYPE_PATH_POINT || v.hp(u) > 0) || !b.h.can_delete(u) {
        return;
    }
    let refundable = b.h.inspect(|v| {
        let c = v.complex(u);
        if c == 0 || !v.land_building(c) || !v.paid(c) {
            return false;
        }
        let cc = v.complex(c);
        !v.built(cc) && !is_granary(v.unit_type(c))
    });
    if refundable {
        b.h.delete_refund(u);
    }
    b.h.kill(u);
}

/// `CanUnpack` (0x4c259d): the class fits for the player on every tile of its footprint around (x, y).
fn can_unpack<H: MsgHost + ?Sized>(b: &mut Body<'_, '_, H>, class: u64, player: u64, x: i64, y: i64) -> bool {
    let (kind, mut size) = b.h.inspect(|v| (i64::from(v.class_type(class)), i64::from(v.tile_size(class))));
    let (start_x, start_y);
    if size <= 1 {
        (start_x, start_y) = (x, y);
        size = 1;
    } else {
        let half = i32(size as f32 * 0.5);
        (start_x, start_y) = (x - half, y - half);
    }
    let (end_x, end_y) = (start_x + size, start_y + size);
    let mut fits = true;
    for tx in start_x..=end_x {
        for ty in start_y..=end_y {
            let ok = b.h.can_place(player, kind, [x, y], [tx, ty]);
            if tx < end_x && ty < end_y && !ok {
                fits = false;
            }
        }
    }
    fits
}

/// The players', the lobby's and the world's bodies.
fn players<H: MsgHost + ?Sized>(b: &mut Body<'_, '_, H>, message_type: u8) {
    match message_type {
        // EEMAddRemoveResources (0x4bb264): one resource given, or taken if positive and no more than the stock
        t::ADD_REMOVE_RESOURCES => {
            let p = b.player(b.m.i32(2) as i64);
            let (amount, resource, add) = (b.m.u32(1), b.m.i32(3) as i64, b.m.u8(4));
            // the take's test compares unsigned, as on Windows (the decision); an add reads nothing
            let have = if add != 0 { 0 } else { i64::from(b.h.inspect(|v| v.resource(p, resource as usize))) };
            let decision = decide::ee_netmsg_add_remove(add, amount, have);
            b.decision(DecisionKind::AddRemove, &[add as i64, amount as i64, have, decision as i64]);
            if decision == 1 || decision == 2 {
                b.h.resource(
                    p,
                    if decision == 1 { ResourceChange::Add } else { ResourceChange::Take },
                    resource,
                    amount as i64,
                );
            }
        }
        // EEMExchangeResources (0x4be3b1): 100 of a resource sold for gold or bought with gold at the market
        // price, once or five times (partly when short), the traded amount tallied; the help refreshed
        t::EXCHANGE_RESOURCES => {
            let p = b.sender();
            let (sell, resource) = (b.m.u8(1), b.m.i32(2) as i64);
            let count = if b.m.u8(3) != 0 { 5 } else { 1 };
            for _ in 0..count {
                let (price, have) = b.h.inspect(|v| {
                    (
                        i64::from(v.price(p as usize, resource as i32, sell != 0)),
                        i64::from(v.resource(p, (if sell != 0 { resource } else { RESOURCE_GOLD }) as usize)),
                    )
                });
                let s = decide::ee_netmsg_exchange_step(sell, price, have);
                b.decision(DecisionKind::ExchangeStep, &[sell as i64, price, have, s.apply as i64, s.cost, s.amount]);
                if s.apply != 0 {
                    let (cost, amount) = (s.cost, s.amount);
                    if sell != 0 {
                        b.h.resource(p, ResourceChange::Take, resource, cost);
                        b.h.resource(p, ResourceChange::Add, RESOURCE_GOLD, amount);
                        b.h.resource(p, ResourceChange::Trade, resource, cost.wrapping_neg());
                    } else {
                        b.h.resource(p, ResourceChange::Add, resource, cost);
                        b.h.resource(p, ResourceChange::Take, RESOURCE_GOLD, amount);
                        b.h.resource(p, ResourceChange::Trade, resource, cost);
                    }
                }
            }
            b.h.player_command(p, PlayerCommand::UpdateHelp);
        }
        // EEMPayTribute (0x4c315b): the resources given and tallied for both; the giver and the receiver get a chat
        // line listing the amounts
        t::PAY_TRIBUTE => {
            let from = b.sender();
            let to = b.player(b.m.u8(6) as i64);
            let m = &b.m;
            let amounts = [0, 0, m.u32(1), m.u32(5), m.u32(4), m.u32(2), m.u32(3)];
            let order = tribute_order(b, &amounts, false);
            for &r in &order {
                let amount = amounts[r as usize] as i64;
                b.h.resource(from, ResourceChange::Tribute { received: false }, r as i64, amount);
                b.h.resource(to, ResourceChange::Add, r as i64, amount);
                b.h.resource(to, ResourceChange::Tribute { received: true }, r as i64, amount);
            }
            let local = b.current();
            let viewer = decide::ee_netmsg_tribute_viewer((local == from) as u8, (local == to) as u8);
            b.decision(DecisionKind::TributeViewer, &[(local == from) as i64, (local == to) as i64, viewer as i64]);
            if viewer == 1 || viewer == 2 {
                let order = tribute_order(b, &amounts, true);
                b.h.world_command(
                    b.message,
                    WorldCommand::TributeText { from, to_player: to, viewer: viewer as i64, order, amounts },
                );
            }
        }
        // EEMCheatCode (0x4bced6), EEMIncrementEpic (0x4c0150), EEMMakeWorldVisible (0x4c212b), the shift mode
        // (0x4be076, 0x4be185)
        t::CHEAT_CODE => {
            let p = b.sender();
            b.h.player_command(p, PlayerCommand::Cheat { code: b.m.i32(1) as i64, arg: b.m.i32(2) as i64 });
        }
        t::INCREMENT_EPIC => {
            let p = b.sender();
            b.h.player_command(p, PlayerCommand::IncrementEpic);
        }
        t::MAKE_WORLD_VISIBLE => {
            let p = b.sender();
            b.h.player_command(p, PlayerCommand::SeesAll);
        }
        t::ENTER_SHIFT_MODE | t::EXIT_SHIFT_MODE => {
            let p = b.sender();
            b.h.player_command(p, PlayerCommand::ShiftMode { enabled: message_type == t::ENTER_SHIFT_MODE });
        }
        // EEMReportStatistics (0x4c42c8), the chat settings (0x4c5755, 0x4c59ac): a sender that is a player
        t::REPORT_STATISTICS | t::SELECT_CUSTOM_PLAYER_FOR_CHAT | t::SELECT_PLAYER_CHAT_TYPE => {
            let p = b.sender();
            if p != 0 {
                let action = match message_type {
                    t::REPORT_STATISTICS => {
                        PlayerCommand::Report { first: b.m.i32(1) as i64, second: b.m.i32(2) as i64 }
                    }
                    t::SELECT_CUSTOM_PLAYER_FOR_CHAT => {
                        PlayerCommand::SendChat { target: b.m.i32(1) as i64, enabled: b.m.bool(2) }
                    }
                    _ => PlayerCommand::ChatType { kind: b.m.i32(1) as i64 },
                };
                b.h.player_command(p, action);
            }
        }
        // EEMResign (0x4c44bb): the sender out as resigned (observers excepted); the others see it in the chat
        t::RESIGN => {
            let p = b.sender();
            if !b.h.inspect(|v| v.observer(p)) {
                b.h.player_command(p, PlayerCommand::Remove);
                if p != b.current() {
                    b.h.world_command(b.message, WorldCommand::ResignText { player: p });
                }
            }
        }
        // EEMCivTimerExpired (0x4bd008): for a local player still choosing: the warning (a clock tick), or the end
        // of the choice (the timer-expired event; every other player's civilization locked)
        t::CIV_TIMER_EXPIRED => {
            let local = b.current();
            if b.h.inspect(|v| !v.civ_chosen(local) && !v.observer(local)) {
                if b.m.u8(1) != 0 {
                    b.sound(MessageSound::ClockTick);
                    b.chat_text(ChatText::RunningOut, false);
                } else {
                    b.h.world_command(b.message, WorldCommand::TimerExpired);
                    b.chat_text(ChatText::SelectionExpired, false);
                    let (current, count) = b.h.inspect(|v| (v.current_index(), v.player_count() as i64));
                    for i in 1..count {
                        if i != i64::from(current) {
                            let pl = b.player(i);
                            b.h.player_command(pl, PlayerCommand::LockCiv);
                        }
                    }
                }
            }
        }
        // EEMChat (0x4bcd63): the multiplayer lobby's chat line, which nothing sends any more (no game opens that
        // lobby; PORT_LEARNINGS, p3-2c)
        t::CHAT => {}
        // EEMInGameChat (0x4bfdd2): the chat line shown if the sender's chat target (all, allies, enemies, chosen
        // players) takes the local player and observers reach only observers; the game log and the scenario's last
        // chat line take it
        t::IN_GAME_CHAT => {
            let s = b.sender();
            let l = b.current();
            if s != 0 {
                b.h.world_command(b.message, WorldCommand::ChatLog { sender: s });
            }
            if s != 0 && l != 0 {
                let chat = b.h.inspect(|v| {
                    let local_id = v.player_id(l) as usize;
                    let kind = v.chat_type(s);
                    let reaches = l == s
                        || (v.slot(s) != SLOT_NONE
                            && match kind {
                                0 => true,
                                1 => v.enemy(s, local_id) == 0,
                                2 => v.enemy(s, local_id) != 0,
                                3 => v.sends_chat(s, local_id),
                                _ => false,
                            });
                    if !reaches {
                        return None;
                    }
                    let observer = v.observer(s);
                    (!observer || v.observer(l)).then_some((kind, observer))
                });
                if let Some((kind, observer)) = chat {
                    let text = match kind {
                        3 => Some(ChatText::SetupCustom),
                        2 => Some(ChatText::SetupEnemies),
                        1 => Some(ChatText::SetupAllies),
                        0 => Some(ChatText::SetupAll),
                        _ => None,
                    };
                    let observers = observer.then_some(ChatText::Observers);
                    b.h.world_command(b.message, WorldCommand::ShowChat { sender: s, local: l, text, observers });
                }
                b.h.world_command(b.message, WorldCommand::LastChat);
            }
        }
        // the lobby: EEMGameOptions (0x4bec38) one option, EEMFullGameOptions (0x4be7b7) all but the B53 flag;
        // EEMPlayerInformation (0x4c3589) and EEMUpdatePingStat (0x4c8972) a slot's field
        t::GAME_OPTIONS => {
            b.h.world_command(b.message, WorldCommand::OptionsLock { lock: true });
            let (k, v) = (b.m.i32(1) as i64, b.m.u32(2) as i64);
            match k {
                0..=10 => b.h.option(b.message, k, v),
                11..=17 => b.h.option(b.message, k, (v > 0) as i64),
                _ => (),
            };
            b.h.world_command(b.message, WorldCommand::OptionsLock { lock: false });
        }
        t::FULL_GAME_OPTIONS => {
            b.h.world_command(b.message, WorldCommand::OptionsLock { lock: true });
            // (option, member, a bool): the original's order
            const FULL: [(i64, u32, bool); 18] = [
                (0, 7, false),
                (2, 0, false),
                (1, 11, false),
                (3, 13, false),
                (4, 15, false),
                (5, 5, false),
                (6, 16, false),
                (7, 18, false),
                (8, 8, false),
                (9, 4, false),
                (10, 6, false),
                (11, 12, true),
                (12, 1, true),
                (13, 14, true),
                (14, 10, true),
                (15, 9, true),
                (16, 3, true),
                (17, 17, true),
            ];
            for (k, member, flag) in FULL {
                let v = match (member, flag) {
                    (0, _) => 0,
                    (_, true) => b.m.bool(member) as i64,
                    _ => b.m.i32(member) as i64,
                };
                b.h.option(b.message, k, v);
            }
            b.h.world_command(b.message, WorldCommand::OptionsLock { lock: false });
        }
        t::PLAYER_INFORMATION => {
            let (slot, field, value) = (b.m.i32(4) as i64, b.m.i32(2) as i64, b.m.u32(1) as i64);
            b.h.world_command(
                b.message,
                WorldCommand::PlayerInfo { slot_index: slot, field, raw: value, ping: b.m.f32(3) },
            );
        }
        t::UPDATE_PING_STAT => {
            b.h.world_command(
                b.message,
                WorldCommand::PlayerInfo { slot_index: b.m.u8(1) as i64, field: 1, raw: 0, ping: b.m.f32(2) },
            );
        }
        // the loading: EEMLoadMainScreenResponse (0x4c0b60) and EEMStartLoadingResponse (0x4c7e84) count each slot's
        // first answer on the server; when all have answered the game starts, or every player shows the main screen
        t::LOAD_MAIN_SCREEN_RESPONSE => {
            if !b.h.is_server() {
                return;
            }
            let slot = b.m.u8(1);
            let count_this = b.m.u8(2) != 0xff;
            let server = b.h.loading_server();
            let Some(Some(start)) = b.h.with_replies(server, |s| s.main(slot, count_this)) else {
                return;
            };
            if i16::from(start) == b.h.loaded_humans() {
                b.h.world_command(b.message, WorldCommand::StartGame);
                // StartGame can close the session. Never reset a new server's tally.
                b.h.with_replies(server, |s| s.main_count = 0);
            }
        }
        t::START_LOADING_RESPONSE => {
            if !b.h.is_server() {
                return;
            }
            let server = b.h.loading_server();
            let n = b.h.load_responses();
            if n == 0 {
                b.h.world_command(b.message, WorldCommand::ClearSendToSlots);
            }
            let slot = b.m.u8(1);
            if b.h.with_replies(server, |s| s.loading(slot, n == 0)) != Some(true) {
                return;
            }
            b.h.world_command(b.message, WorldCommand::LoadResponses { count: n.wrapping_add(1) });
            if b.m.u8(2) != 0xff {
                b.h.world_command(
                    b.message,
                    WorldCommand::SendToSlot { player: b.m.u8(2) as i64, index: b.m.u8(3) as i64 },
                );
            }
            if u16::from(n) + 1 == u16::from(b.h.humans()) {
                b.h.world_command(b.message, WorldCommand::AllLoaded);
            }
        }
        // EEMLoadPercent (0x4c142a): a slot's loading progress, capped at 100 (the message keeps the cap)
        t::LOAD_PERCENT => {
            if b.m.u32(2) > 100 {
                b.m.set_u32(2, 100);
            }
            b.h.world_command(
                b.message,
                WorldCommand::LoadPercent { player: b.m.i32(1) as i64, percent: b.m.u32(2) as i64 },
            );
        }
        // the playback's (0x4c3bbc, 0x4c8cbb): the local sender's slow motion and zoom while a recorded game plays
        t::RECORD_FRAMES => {
            if b.local_playback() {
                b.h.world_command(b.message, WorldCommand::RecordFrames { slow: b.m.bool(1) });
            }
        }
        t::ZOOM_INFO => {
            if b.local_playback() {
                b.h.world_command(b.message, WorldCommand::Zoom { zoom: b.m.f32(1) });
            }
        }
        // EEMToggleCollisionDetection (0x4c840a), debug: with a negative mode, the collision cell size (if
        // positive) or the next of the collision flags 0..15
        t::TOGGLE_COLLISION_DETECTION => {
            if b.m.i32(2) < 0 {
                if b.m.i32(1) > 0 {
                    b.h.world_command(b.message, WorldCommand::CollisionUnit { unit: b.m.i32(1) as i64 });
                } else {
                    b.h.world_command(b.message, WorldCommand::CollisionFlags);
                }
            }
        }
        // the world's one-call bodies
        t::ATTACK_PLAYERS => b.h.world_command(
            b.message,
            WorldCommand::AttackPlayers { unit_id: b.m.i32(1) as i64, target: b.m.u8(2) as i64 },
        ),
        t::BUILD_GATE => {
            let (x, y) = b.m.point(1);
            b.h.world_command(
                b.message,
                WorldCommand::BuildGate {
                    gate: b.m.i32(4) as i64,
                    start: b.m.i32(2) as i64,
                    end: b.m.i32(3) as i64,
                    x,
                    y,
                },
            );
        }
        t::EDICT_PROPOSAL => b.h.world_command(b.message, WorldCommand::Edict { edict: b.m.u16(1) as i64 }),
        t::END_CINEMATIC => b.h.world_command(b.message, WorldCommand::EndCinematic),
        t::GAME_SPEED => b.h.world_command(b.message, WorldCommand::GameSpeed { speed: b.m.f32(1) }),
        t::GAME_RESTARTING => b.h.world_command(b.message, WorldCommand::MigratingOff),
        t::LAG_STATUS => {
            b.h.world_command(b.message, WorldCommand::Lag { status: b.m.u16(1) as i64, detail: b.m.u8(2) as i64 })
        }
        t::SNAP_TO_DAYLIGHT => b.h.world_command(b.message, WorldCommand::PostPhysics { event: 0x503 }),
        t::TOGGLE_DAY_NIGHT => b.h.world_command(b.message, WorldCommand::PostPhysics { event: 0x502 }),
        // the bodies the C++ keeps
        t::CIV_UPGRADES_PURCHASED => b.body(GameMessage::CivUpgradesPurchased),
        t::CIV_UPGRADES_REQUESTED => b.body(GameMessage::CivUpgradesRequested),
        t::IMMEDIATE_CARGO_UNLOAD => b.body(GameMessage::ImmediateCargoUnload),
        t::IMPROVE_UNIT => b.body(GameMessage::ImproveUnit),
        t::LOAD_MAIN_SCREEN => b.body(GameMessage::LoadMainScreen),
        t::LOAD_OR_SAVE_GAME => b.body(GameMessage::LoadOrSaveGame),
        t::LOAD_UNIT_DATA => b.body(GameMessage::LoadUnitData),
        t::MIGRATION_SLOT_INFO => b.body(GameMessage::MigrationSlotInfo),
        t::SAVED_GROUP_SELECT => b.body(GameMessage::SavedGroupSelect),
        t::SEND_FLARE => b.body(GameMessage::SendFlare),
        t::SET_DIPLOMATIC_STANCE => b.body(GameMessage::SetDiplomaticStance),
        t::START_LOADING => b.body(GameMessage::StartLoading),
        t::CHANGE_FORMATION => b.body(GameMessage::ChangeFormation),
        _ => {}
    }
}

/// `EEMPayTribute`'s order of the resources (the decision), recorded.
fn tribute_order<H: MsgHost + ?Sized>(b: &mut Body<'_, '_, H>, amounts: &[u32; 7], text: bool) -> Vec<u8> {
    let order = crate::netmsg::execute::tribute_order(amounts, text);
    let n = order.len();
    let mut v = vec![amounts[2] as i64, amounts[3] as i64, amounts[4] as i64, amounts[5] as i64, amounts[6] as i64];
    v.push(text as i64);
    v.push(n as i64);
    v.extend((0..5).map(|i| if i < n { order[i] as i64 } else { 0 }));
    b.decision(DecisionKind::TributeOrder, &v);
    order
}

#[cfg(not(test))]
pub use crate::units::ffi::unit_order;

/// A message may inspect several facts under one world borrow. Mutation and
/// command execution are deliberately excluded from the view.
pub trait Simulation {
    fn unit_by_id(&mut self, id: u32) -> u64;
    fn in_set(&mut self, unit: u64, set: usize) -> bool;
    fn land_building(&mut self, unit: u64) -> bool;
    fn living_type(&mut self, id: u32) -> Option<u32> {
        let unit = self.unit_by_id(id);
        (unit != 0 && self.hp(unit) > 0).then(|| self.unit_type(unit))
    }
    fn group_count(&mut self, handle: u64) -> u32;
    fn group_unit(&mut self, handle: u64, index: u32) -> u64;
    fn group_contains(&mut self, handle: u64, unit: u64) -> bool;
    fn hp(&mut self, handle: u64) -> i32;
    fn unit_type(&mut self, handle: u64) -> u32;
    fn category(&mut self, handle: u64) -> u32;
    fn max_hp(&mut self, handle: u64) -> i32;
    fn can_disband(&mut self, handle: u64) -> bool;
    fn packed(&mut self, handle: u64) -> bool;
    fn packed_class(&mut self, handle: u64) -> u64;
    fn flight_time(&mut self, handle: u64) -> i32;
    fn death_spawn(&mut self, handle: u64) -> bool;
    fn can_change_behavior(&mut self, handle: u64) -> bool;
    fn complex(&mut self, handle: u64) -> u64;
    fn has_tile(&mut self, handle: u64) -> bool;
    fn owner(&mut self, handle: u64) -> u64;
    fn paid(&mut self, handle: u64) -> bool;
    fn built(&mut self, handle: u64) -> bool;
    fn tile_x(&mut self, handle: u64) -> i32;
    fn tile_y(&mut self, handle: u64) -> i32;
    fn domains(&mut self, handle: u64) -> u8;
    fn next(&mut self, handle: u64) -> u64;
    fn observer(&mut self, handle: u64) -> bool;
    fn civ_chosen(&mut self, handle: u64) -> bool;
    fn slot(&mut self, handle: u64) -> u8;
    fn chat_type(&mut self, handle: u64) -> u32;
    fn enemy(&mut self, handle: u64, index: usize) -> u32;
    fn sends_chat(&mut self, handle: u64, index: usize) -> bool;
    fn player_id(&mut self, handle: u64) -> u32;
    fn resource(&mut self, handle: u64, index: usize) -> i32;
    fn first_unit(&mut self, handle: u64) -> u64;
    fn class_type(&mut self, handle: u64) -> u32;
    fn tile_size(&mut self, handle: u64) -> i32;

    fn player_count(&mut self) -> u64;
    fn current_index(&mut self) -> i32;
    fn price(&mut self, player: usize, resource: i32, buy: bool) -> i32;
}

struct View<'a>(&'a crate::World);
impl Simulation for View<'_> {
    fn unit_by_id(&mut self, id: u32) -> u64 {
        let slot = (id >> 24) as usize;
        let Some(view) = crate::world::WorldView::from_world(self.0) else { return 0 };
        if slot as u64 >= view.num_players() {
            return 0;
        }
        let Some(player) = view.player(slot) else { return 0 };
        crate::units::player_units::UnitQuery::ById { player: player.handle(), id }.resolve(self.0).unwrap_or(0)
    }
    fn in_set(&mut self, unit: u64, set: usize) -> bool {
        let kind = self.unit_type(unit);
        crate::app::unit_sets::contains_in(self.0, set, kind)
    }
    fn land_building(&mut self, unit: u64) -> bool {
        self.0
            .units()
            .get_by_handle(unit)
            .and_then(|u| self.0.class(u.unit.mUnitClass?))
            .is_some_and(|class| crate::units::cls_dispatch::is_land_building(class.fields.mCategory as usize))
    }
    fn group_count(&mut self, handle: u64) -> u32 {
        self.0.groups().get_raw(handle).map_or(0, |g| g.units.len() as u32)
    }
    fn group_unit(&mut self, handle: u64, index: u32) -> u64 {
        self.0.groups().get_raw(handle).and_then(|g| g.units.get(index as usize)).copied().unwrap_or(0)
    }
    fn group_contains(&mut self, handle: u64, unit: u64) -> bool {
        self.0.groups().get_raw(handle).is_some_and(|g| g.units.contains(&unit))
    }
    fn hp(&mut self, handle: u64) -> i32 {
        self.0.units().get_by_handle(handle).map_or(0, |u| u.unit.mHitPoints)
    }
    fn unit_type(&mut self, handle: u64) -> u32 {
        self.0
            .units()
            .get_by_handle(handle)
            .and_then(|u| Some(self.0.class(u.unit.mUnitClass?)?.fields.mUnitType))
            .unwrap_or_default()
    }
    fn category(&mut self, handle: u64) -> u32 {
        self.0
            .units()
            .get_by_handle(handle)
            .and_then(|u| Some(self.0.class(u.unit.mUnitClass?)?.fields.mCategory))
            .unwrap_or_default()
    }
    fn max_hp(&mut self, handle: u64) -> i32 {
        self.0
            .units()
            .get_by_handle(handle)
            .and_then(|u| {
                Some(self.0.upgrade(crate::ids::StatsHandle::opt_raw(u.unit.mStats) as u64)?.fields.mMaxHitPoints)
            })
            .unwrap_or_default()
    }
    fn can_disband(&mut self, handle: u64) -> bool {
        self.0
            .units()
            .get_by_handle(handle)
            .and_then(|u| Some(self.0.class(u.unit.mUnitClass?)?.fields.mCanDisband))
            .unwrap_or_default()
    }
    fn packed(&mut self, handle: u64) -> bool {
        self.0.units().get_by_handle(handle).is_some_and(|u| u.complex.mIsPacked)
    }
    fn packed_class(&mut self, handle: u64) -> u64 {
        self.0
            .units()
            .get_by_handle(handle)
            .and_then(|u| Some(self.0.class(self.0.class(u.unit.mUnitClass?)?.links.mPackedClass?)?.as_handle()))
            .unwrap_or_default()
    }
    fn flight_time(&mut self, handle: u64) -> i32 {
        self.0.units().get_by_handle(handle).map_or(0, |u| u.complex.mFlightTime)
    }
    fn death_spawn(&mut self, handle: u64) -> bool {
        self.0
            .units()
            .get_by_handle(handle)
            .and_then(|u| Some(self.0.class(u.unit.mUnitClass?)?.links.mDeathSpawnClass.is_some()))
            .unwrap_or_default()
    }
    fn can_change_behavior(&mut self, handle: u64) -> bool {
        self.0
            .units()
            .get_by_handle(handle)
            .and_then(|u| Some(self.0.class(u.unit.mUnitClass?)?.fields.mCanChangeBehavior))
            .unwrap_or_default()
    }
    fn complex(&mut self, handle: u64) -> u64 {
        self.0.units().get_by_handle(handle).map_or(0, |u| self.0.units().handle_of_opt(u.unit.mComplexUnit))
    }
    fn has_tile(&mut self, handle: u64) -> bool {
        self.0.units().get_by_handle(handle).is_some_and(|u| u.rts.mTileNode.is_some())
    }
    fn owner(&mut self, handle: u64) -> u64 {
        self.0
            .units()
            .get_by_handle(handle)
            .and_then(|u| Some(self.0.player_handle(u.rts.mPlayer?)))
            .unwrap_or_default()
    }
    fn paid(&mut self, handle: u64) -> bool {
        self.0.units().get_by_handle(handle).is_some_and(|u| u.complex.mIsPaidFor)
    }
    fn built(&mut self, handle: u64) -> bool {
        self.0.units().get_by_handle(handle).is_some_and(|u| u.complex.mIsBuilt)
    }
    fn tile_x(&mut self, handle: u64) -> i32 {
        self.0.units().get_by_handle(handle).map_or(0, |u| u.rts.mTileX)
    }
    fn tile_y(&mut self, handle: u64) -> i32 {
        self.0.units().get_by_handle(handle).map_or(0, |u| u.rts.mTileY)
    }
    fn domains(&mut self, handle: u64) -> u8 {
        self.0
            .units()
            .get_by_handle(handle)
            .and_then(|u| Some(self.0.class(u.unit.mUnitClass?)?.fields.mDomains))
            .unwrap_or_default()
    }
    fn next(&mut self, handle: u64) -> u64 {
        self.0.units().get_by_handle(handle).map_or(0, |u| self.0.units().handle_of_opt(u.rts.mNext))
    }
    fn observer(&mut self, handle: u64) -> bool {
        self.0.player_by_handle(handle).is_some_and(|p| p.rts.mObserverMode)
    }
    fn civ_chosen(&mut self, handle: u64) -> bool {
        self.0.player_by_handle(handle).is_some_and(|p| p.saved.mCivilizationChosen)
    }
    fn slot(&mut self, handle: u64) -> u8 {
        self.0.player_by_handle(handle).map_or(0, |p| p.rts.mSlot)
    }
    fn chat_type(&mut self, handle: u64) -> u32 {
        self.0.player_by_handle(handle).map_or(0, |p| p.saved.mChatType)
    }
    fn enemy(&mut self, handle: u64, index: usize) -> u32 {
        self.0.player_by_handle(handle).and_then(|p| p.saved.mEnemies.get(index).copied()).unwrap_or_default()
    }
    fn sends_chat(&mut self, handle: u64, index: usize) -> bool {
        self.0.player_by_handle(handle).and_then(|p| p.saved.mSendChatMessage.get(index).copied()).unwrap_or_default()
    }
    fn player_id(&mut self, handle: u64) -> u32 {
        self.0.player_by_handle(handle).map_or(0, |p| p.rts.mPlayerID)
    }
    fn resource(&mut self, handle: u64, index: usize) -> i32 {
        self.0.player_by_handle(handle).and_then(|p| p.saved.mResourceCaps.get(index).copied()).unwrap_or_default()
    }
    fn first_unit(&mut self, handle: u64) -> u64 {
        self.0.player_by_handle(handle).map_or(0, |p| p.objects.mFirstUnit.raw() as u64)
    }
    fn class_type(&mut self, handle: u64) -> u32 {
        self.0.unit_classes().by_handle(handle).map_or(0, |c| c.fields.mUnitType)
    }
    fn tile_size(&mut self, handle: u64) -> i32 {
        self.0.unit_classes().by_handle(handle).map_or(0, |c| c.fields.mTileSize)
    }

    fn player_count(&mut self) -> u64 {
        crate::world::WorldView::from_world(self.0).map_or(0, |v| v.num_players())
    }
    fn current_index(&mut self) -> i32 {
        crate::world::WorldView::from_world(self.0).map_or(0, |v| v.fields().get().mCurrentPlayer)
    }
    fn price(&mut self, player: usize, resource: i32, buy: bool) -> i32 {
        decide::player_trade_price_in(self.0, player, resource, buy)
    }
}

/// `EEMRecord::Execute` (`framing` 0), `EEMessage::ExecuteSelectionMessage` (1) or `ExecuteMessage` (2): the type's
/// body over the caller's private copy of the record and list. The host commits changes after callbacks return.
#[allow(clippy::too_many_arguments)]
pub fn ee_netmsg_execute(
    h: &mut impl MsgHost,
    message: u64,
    message_type: u8,
    slot: u8,
    fast_id: u8,
    record: &mut [u8; crate::netmsg::records::EE_NETMSG_RECORD_BYTES],
    list: &[u8],
    framing: u8,
) {
    match framing {
        0 => execute(h, message, message_type, slot, record, list),
        f => execute_framed(h, message, message_type, slot, fast_id, record, list, f == 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netmsg::records::EE_NETMSG_RECORD_BYTES;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum UnitField {
        HitPoints,
        Type,
        Category,
        MaxHitPoints,
        CanDisband,
        IsPacked,
        PackedClass,
        FlightTime,
        DeathSpawn,
        CanChangeBehavior,
        Complex,
        TileNode,
        Owner,
        PaidFor,
        Built,
        TileX,
        TileY,
        Domains,
        Next,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum PlayerField {
        Observer,
        CivChosen,
        Slot,
        ChatType,
        Enemy,
        SendsChat,
        Id,
        Resource,
        FirstUnit,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum ClassField {
        Type,
        TileSize,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum NetworkField {
        ExecutingSelection,
        IsServer,
        Playback,
        CollisionSphereMode,
        LoadedHumans,
        LoadResponses,
        Humans,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum FastSelection {
        Lock { lock: bool },
        MarkLocal { local: bool },
        CurrentId,
        LastId,
        SetLastId { id: u8 },
        Copy,
        Reset,
        JitOff,
    }
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Question {
        Unit(UnitField),
        Player(PlayerField),
        Class(ClassField),
        Network(NetworkField),
        Selection(FastSelection),
        Sender,
        Current,
        ByIndex,
        Group,
        Count,
        At(u32),
        FindUnit,
        CanPlace,
    }
    #[derive(Default)]
    struct Script {
        inspections: usize,
        commands: Vec<(u64, UnitCommand)>,
        replies: LoadingReplies,
        answers: Vec<(Question, i64)>,
        reads: Vec<Question>,
        world: Vec<WorldCommand>,
        selection: Vec<FastSelection>,
        selected: Vec<(u64, SelectionList, Vec<i32>)>,
        single: Vec<SingleSelection>,
        orders: Vec<(u64, u64, Order)>,
        options: Vec<(i64, i64)>,
        disbands: Vec<(u64, u64, f32)>,
        resources: Vec<(u64, ResourceChange, i64, i64)>,
        sounds: Vec<MessageSound>,
        decisions: Vec<(DecisionKind, Vec<i64>)>,
        tiles: Vec<(i64, i64)>,
    }
    impl Script {
        fn on(mut self, q: Question, v: i64) -> Self {
            self.answers.push((q, v));
            self
        }
        fn answer(&mut self, q: Question) -> i64 {
            self.reads.push(q);
            self.answers.iter().rev().find(|a| a.0 == q).map_or(0, |a| a.1)
        }
    }
    impl Simulation for Script {
        fn unit_by_id(&mut self, _id: u32) -> u64 {
            self.answer(Question::FindUnit) as u64
        }
        fn in_set(&mut self, _unit: u64, _set: usize) -> bool {
            false
        }
        fn land_building(&mut self, _unit: u64) -> bool {
            false
        }
        fn group_count(&mut self, _handle: u64) -> u32 {
            self.answer(Question::Count) as u32
        }
        fn group_unit(&mut self, _handle: u64, index: u32) -> u64 {
            self.answer(Question::At(index)) as u64
        }
        fn group_contains(&mut self, _handle: u64, _unit: u64) -> bool {
            false
        }
        fn hp(&mut self, _handle: u64) -> i32 {
            self.answer(Question::Unit(UnitField::HitPoints)) as i32
        }
        fn unit_type(&mut self, _handle: u64) -> u32 {
            self.answer(Question::Unit(UnitField::Type)) as u32
        }
        fn category(&mut self, _handle: u64) -> u32 {
            self.answer(Question::Unit(UnitField::Category)) as u32
        }
        fn max_hp(&mut self, _handle: u64) -> i32 {
            self.answer(Question::Unit(UnitField::MaxHitPoints)) as i32
        }
        fn can_disband(&mut self, _handle: u64) -> bool {
            self.answer(Question::Unit(UnitField::CanDisband)) != 0
        }
        fn packed(&mut self, _handle: u64) -> bool {
            self.answer(Question::Unit(UnitField::IsPacked)) != 0
        }
        fn packed_class(&mut self, _handle: u64) -> u64 {
            self.answer(Question::Unit(UnitField::PackedClass)) as u64
        }
        fn flight_time(&mut self, _handle: u64) -> i32 {
            self.answer(Question::Unit(UnitField::FlightTime)) as i32
        }
        fn death_spawn(&mut self, _handle: u64) -> bool {
            self.answer(Question::Unit(UnitField::DeathSpawn)) != 0
        }
        fn can_change_behavior(&mut self, _handle: u64) -> bool {
            self.answer(Question::Unit(UnitField::CanChangeBehavior)) != 0
        }
        fn complex(&mut self, _handle: u64) -> u64 {
            self.answer(Question::Unit(UnitField::Complex)) as u64
        }
        fn has_tile(&mut self, _handle: u64) -> bool {
            self.answer(Question::Unit(UnitField::TileNode)) != 0
        }
        fn owner(&mut self, _handle: u64) -> u64 {
            self.answer(Question::Unit(UnitField::Owner)) as u64
        }
        fn paid(&mut self, _handle: u64) -> bool {
            self.answer(Question::Unit(UnitField::PaidFor)) != 0
        }
        fn built(&mut self, _handle: u64) -> bool {
            self.answer(Question::Unit(UnitField::Built)) != 0
        }
        fn tile_x(&mut self, _handle: u64) -> i32 {
            self.answer(Question::Unit(UnitField::TileX)) as i32
        }
        fn tile_y(&mut self, _handle: u64) -> i32 {
            self.answer(Question::Unit(UnitField::TileY)) as i32
        }
        fn domains(&mut self, _handle: u64) -> u8 {
            self.answer(Question::Unit(UnitField::Domains)) as u8
        }
        fn next(&mut self, _handle: u64) -> u64 {
            self.answer(Question::Unit(UnitField::Next)) as u64
        }
        fn observer(&mut self, _handle: u64) -> bool {
            self.answer(Question::Player(PlayerField::Observer)) != 0
        }
        fn civ_chosen(&mut self, _handle: u64) -> bool {
            self.answer(Question::Player(PlayerField::CivChosen)) != 0
        }
        fn slot(&mut self, _handle: u64) -> u8 {
            self.answer(Question::Player(PlayerField::Slot)) as u8
        }
        fn chat_type(&mut self, _handle: u64) -> u32 {
            self.answer(Question::Player(PlayerField::ChatType)) as u32
        }
        fn enemy(&mut self, _handle: u64, _index: usize) -> u32 {
            self.answer(Question::Player(PlayerField::Enemy)) as u32
        }
        fn sends_chat(&mut self, _handle: u64, _index: usize) -> bool {
            self.answer(Question::Player(PlayerField::SendsChat)) != 0
        }
        fn player_id(&mut self, _handle: u64) -> u32 {
            self.answer(Question::Player(PlayerField::Id)) as u32
        }
        fn resource(&mut self, _handle: u64, _index: usize) -> i32 {
            self.answer(Question::Player(PlayerField::Resource)) as i32
        }
        fn first_unit(&mut self, _handle: u64) -> u64 {
            self.answer(Question::Player(PlayerField::FirstUnit)) as u64
        }
        fn class_type(&mut self, _handle: u64) -> u32 {
            self.answer(Question::Class(ClassField::Type)) as u32
        }
        fn tile_size(&mut self, _handle: u64) -> i32 {
            self.answer(Question::Class(ClassField::TileSize)) as i32
        }

        fn player_count(&mut self) -> u64 {
            0
        }
        fn current_index(&mut self) -> i32 {
            0
        }
        fn price(&mut self, _player: usize, _resource: i32, _buy: bool) -> i32 {
            0
        }
    }
    impl MsgHost for Script {
        type Server = ();
        fn loading_server(&mut self) {}
        fn with_replies<R>(&mut self, _: (), edit: impl FnOnce(&mut LoadingReplies) -> R) -> Option<R> {
            Some(edit(&mut self.replies))
        }

        fn inspect<R>(&mut self, read: impl FnOnce(&mut dyn Simulation) -> R) -> R {
            self.inspections += 1;
            read(self)
        }
        fn executing_selection(&mut self) -> bool {
            self.answer(Question::Network(NetworkField::ExecutingSelection)) != 0
        }
        fn is_server(&mut self) -> bool {
            self.answer(Question::Network(NetworkField::IsServer)) != 0
        }
        fn is_playback(&mut self) -> bool {
            self.answer(Question::Network(NetworkField::Playback)) != 0
        }
        fn collision_mode(&mut self) -> i32 {
            self.answer(Question::Network(NetworkField::CollisionSphereMode)) as i32
        }
        fn loaded_humans(&mut self) -> i16 {
            self.answer(Question::Network(NetworkField::LoadedHumans)) as i16
        }
        fn load_responses(&mut self) -> u8 {
            self.answer(Question::Network(NetworkField::LoadResponses)) as u8
        }
        fn humans(&mut self) -> u8 {
            self.answer(Question::Network(NetworkField::Humans)) as u8
        }

        fn sender(&mut self, _message: u64) -> u64 {
            self.answer(Question::Sender) as u64
        }
        fn player(&mut self, _index: i64) -> u64 {
            self.answer(Question::ByIndex) as u64
        }
        fn current(&mut self) -> u64 {
            self.answer(Question::Current) as u64
        }
        fn group(&mut self, _player: u64) -> u64 {
            self.answer(Question::Group) as u64
        }
        fn saved_group(&mut self, _player: u64, _index: i64) -> u64 {
            0
        }
        fn group_add(&mut self, _handle: u64, _unit: u64) {}
        fn group_clear(&mut self, _handle: u64) {}
        fn kill(&mut self, _unit: u64) {}
        fn can_delete(&mut self, _unit: u64) -> bool {
            false
        }
        fn as_complex(&mut self, _unit: u64) -> u64 {
            0
        }
        fn decision(&mut self, kind: DecisionKind, values: &[i64]) {
            self.decisions.push((kind, values.to_vec()));
        }
        fn chat_text(&mut self, _text: ChatText, _unless_empty: bool) {}
        fn sound(&mut self, sound: MessageSound) {
            self.sounds.push(sound);
        }
        fn game_message(&mut self, _message: u64, _body: GameMessage) {}
        fn select_list(&mut self, player: u64, how: SelectionList, ids: &[i32]) {
            self.selected.push((player, how, ids.to_vec()));
        }
        fn select(&mut self, _player: u64, how: SingleSelection, _id: i64) {
            self.single.push(how);
        }
        fn resource(&mut self, player: u64, change: ResourceChange, resource: i64, amount: i64) {
            self.resources.push((player, change, resource, amount));
        }
        fn disband(&mut self, player: u64, unit: u64, fraction: f32) {
            self.disbands.push((player, unit, fraction));
        }
        fn delete_refund(&mut self, _unit: u64) {}
        fn unit_command(&mut self, unit: u64, command: UnitCommand) {
            self.commands.push((unit, command));
        }
        fn player_command(&mut self, _player: u64, _command: PlayerCommand) {}
        fn world_command(&mut self, _message: u64, command: WorldCommand) {
            self.world.push(command);
        }
        fn option(&mut self, _message: u64, key: i64, value: i64) {
            self.options.push((key, value));
        }
        fn lock_selection(&mut self, lock: bool) {
            let command = FastSelection::Lock { lock };
            self.selection.push(command);
            self.answer(Question::Selection(command));
        }
        fn mark_local_selection(&mut self, local: bool) {
            let command = FastSelection::MarkLocal { local };
            self.selection.push(command);
            self.answer(Question::Selection(command));
        }
        fn selection_id(&mut self) -> u8 {
            let command = FastSelection::CurrentId;
            self.selection.push(command);
            self.answer(Question::Selection(command)) as u8
        }
        fn last_selection_id(&mut self, _player: u64) -> u8 {
            let command = FastSelection::LastId;
            self.selection.push(command);
            self.answer(Question::Selection(command)) as u8
        }
        fn set_last_selection_id(&mut self, _player: u64, id: u8) {
            let command = FastSelection::SetLastId { id };
            self.selection.push(command);
            self.answer(Question::Selection(command));
        }
        fn copy_selection(&mut self, _player: u64) {
            let command = FastSelection::Copy;
            self.selection.push(command);
            self.answer(Question::Selection(command));
        }
        fn reset_selection(&mut self, _player: u64) {
            let command = FastSelection::Reset;
            self.selection.push(command);
            self.answer(Question::Selection(command));
        }
        fn disable_jit(&mut self, _player: u64) {
            let command = FastSelection::JitOff;
            self.selection.push(command);
            self.answer(Question::Selection(command));
        }

        fn can_place(&mut self, _player: u64, _kind: i64, _at: [i64; 2], tile: [i64; 2]) -> bool {
            self.tiles.push((tile[0], tile[1]));
            self.answer(Question::CanPlace) != 0
        }
        fn order(&mut self, player: u64, group: u64, order: Order) -> OrderResult {
            self.orders.push((player, group, order));
            match order {
                Order::PathTo { x, y, .. } => OrderResult::Moved { x: x + 1.0, y: y - 1.0 },
                Order::HackNewUnit { .. } => OrderResult::Created(77),
                _ => OrderResult::Done,
            }
        }
    }
    fn record(message_type: u8, members: &[(u32, &[u8])]) -> [u8; EE_NETMSG_RECORD_BYTES] {
        let mut r = [0u8; EE_NETMSG_RECORD_BYTES];
        for &(i, bytes) in members {
            let f = record_member(message_type, i);
            assert_eq!(f.size as usize, bytes.len());
            r[f.offset as usize..f.offset as usize + bytes.len()].copy_from_slice(bytes);
        }
        r
    }

    fn run(h: &mut Script, message_type: u8, r: &mut [u8; EE_NETMSG_RECORD_BYTES], list: &[u8]) {
        execute(h, 0x1000, message_type, 3, r, list);
    }

    #[test]
    fn every_record_type_runs_on_an_empty_world() {
        for t in 0x41..=0xfdu8 {
            if crate::netmsg::records::ee_netmsg_record_class(t) == u32::MAX {
                continue;
            }
            let mut h = Script::default();
            let mut r = [0u8; EE_NETMSG_RECORD_BYTES];
            run(&mut h, t, &mut r, &[]);
        }
    }

    #[test]
    fn the_orders_go_to_the_units_lane_with_the_members() {
        let mut h = Script::default().on(Question::Sender, 0x50).on(Question::Group, 0x60);
        let x = 3.5f32.to_le_bytes();
        let y = (-2.25f32).to_le_bytes();
        let mut r = record(t::PATH_TO, &[(1, &1.0f32.to_le_bytes()), (2, &x), (3, &y), (4, &[1]), (7, &[1])]);
        run(&mut h, t::PATH_TO, &mut r, &[]);
        let path = Order::PathTo {
            x: 3.5,
            y: -2.25,
            facing: 1.0,
            forced: true,
            rotating: false,
            queued: false,
            group_movement: true,
        };
        assert_eq!(h.orders[0], (0x50, 0x60, path));
        // the moved point back in the record
        let m = Record::new(t::PATH_TO, &mut r);
        assert_eq!((m.f32(2), m.f32(3)), (4.5, -3.25));
        // the cheat's unit: the sender alone, the class made kept
        let mut h = Script::default().on(Question::Sender, 0x50);
        let mut r = record(t::HACK_A_NEW_UNIT, &[(1, &9i32.to_le_bytes()), (3, &[2])]);
        run(&mut h, t::HACK_A_NEW_UNIT, &mut r, &[]);
        assert_eq!(h.orders[0].1, 0);
        assert_eq!(Record::new(t::HACK_A_NEW_UNIT, &mut r).i32(1), 77);
        assert!(!h.reads.contains(&Question::Group));
        // the build: the tile through (long)
        let mut h = Script::default();
        let mut p = [0u8; 8];
        p[..4].copy_from_slice(&7.9f32.to_le_bytes());
        p[4..].copy_from_slice(&(-0.5f32).to_le_bytes());
        let mut r = record(t::BUILD_UNIT, &[(1, &p), (2, &5i32.to_le_bytes()), (3, &[2])]);
        run(&mut h, t::BUILD_UNIT, &mut r, &[]);
        assert_eq!(h.orders[0].2, Order::BuildUnit { technology: 5, x: 7, y: 0, queued: true });
    }

    #[test]
    fn the_long_cast() {
        assert_eq!(i32(7.9), 7);
        assert_eq!(i32(-7.9), -7);
        assert_eq!(i32(f32::NAN), if cfg!(windows) { i32::MIN as i64 } else { i64::MIN });
        assert_eq!(i32(3e9), if cfg!(windows) { i32::MIN as i64 } else { 3_000_000_000 });
    }

    #[test]
    fn the_load_percent_keeps_its_cap() {
        let mut h = Script::default();
        let mut r = record(t::LOAD_PERCENT, &[(1, &4i32.to_le_bytes()), (2, &250u32.to_le_bytes())]);
        run(&mut h, t::LOAD_PERCENT, &mut r, &[]);
        assert_eq!(Record::new(t::LOAD_PERCENT, &mut r).u32(2), 100);
        assert_eq!(h.world, [WorldCommand::LoadPercent { player: 4, percent: 100 }]);
    }

    #[test]
    fn tribute_transfers_follow_the_ledger_order_and_chat_uses_the_display_order() {
        let mut h =
            Script::default().on(Question::Sender, 0x50).on(Question::ByIndex, 0x60).on(Question::Current, 0x60);
        let mut r = record(
            t::PAY_TRIBUTE,
            &[
                (1, &21u32.to_le_bytes()),
                (2, &52u32.to_le_bytes()),
                (3, &63u32.to_le_bytes()),
                (4, &44u32.to_le_bytes()),
                (5, &35u32.to_le_bytes()),
                (6, &[2]),
            ],
        );
        run(&mut h, t::PAY_TRIBUTE, &mut r, &[]);
        let amounts = [0, 0, 21, 35, 44, 52, 63];
        let mut ledger = Vec::new();
        for resource in [2, 5, 6, 4, 3] {
            let amount = i64::from(amounts[resource as usize]);
            ledger.push((0x50, ResourceChange::Tribute { received: false }, resource, amount));
            ledger.push((0x60, ResourceChange::Add, resource, amount));
            ledger.push((0x60, ResourceChange::Tribute { received: true }, resource, amount));
        }
        assert_eq!(h.resources, ledger);
        assert_eq!(
            h.world,
            [WorldCommand::TributeText { from: 0x50, to_player: 0x60, viewer: 2, order: vec![2, 3, 4, 5, 6], amounts }]
        );
    }

    #[test]
    fn a_take_is_tested_and_recorded() {
        let mut h = Script::default().on(Question::ByIndex, 0x70).on(Question::Player(PlayerField::Resource), 500);
        let members: [(u32, &[u8]); 3] =
            [(1, &200u32.to_le_bytes()), (2, &1i32.to_le_bytes()), (3, &4i32.to_le_bytes())];
        let mut r = record(t::ADD_REMOVE_RESOURCES, &members);
        run(&mut h, t::ADD_REMOVE_RESOURCES, &mut r, &[]);
        assert_eq!(h.decisions[0], (DecisionKind::AddRemove, vec![0, 200, 500, 2]));
        assert_eq!(h.resources[0], (0x70, ResourceChange::Take, 4, 200));
        // more than the stock: nothing
        let mut h = Script::default().on(Question::Player(PlayerField::Resource), 100);
        run(&mut h, t::ADD_REMOVE_RESOURCES, &mut r, &[]);
        assert!(h.resources.is_empty());
    }

    #[test]
    fn replant_resolves_the_linked_unit_and_owner_in_one_read() {
        let mut r = record(t::REPLANT_FARMS, &[(1, &7u32.to_le_bytes())]);
        let mut h = Script::default()
            .on(Question::FindUnit, 0x11)
            .on(Question::Unit(UnitField::TileNode), 1)
            .on(Question::Unit(UnitField::Complex), 0x22)
            .on(Question::Unit(UnitField::Type), i64::from(UNIT_TYPE_GRANARY))
            .on(Question::Unit(UnitField::Owner), 0x33);
        run(&mut h, t::REPLANT_FARMS, &mut r, &[]);
        assert_eq!(h.inspections, 1);
        assert_eq!(h.commands, [(0x22, UnitCommand::Replant { player: 0x33 })]);
        assert_eq!(h.world, [WorldCommand::Flush]);
        let mut missing = Script::default();
        run(&mut missing, t::REPLANT_FARMS, &mut r, &[]);
        assert_eq!(missing.reads, [Question::FindUnit]);
        assert!(missing.commands.is_empty() && missing.world.is_empty());
    }

    #[test]
    fn a_disband_refunds_the_living_scaled_by_health() {
        let mut h = Script::default()
            .on(Question::Sender, 0x50)
            .on(Question::Current, 0x50)
            .on(Question::Group, 0x60)
            .on(Question::Count, 1)
            .on(Question::At(0), 0x80)
            .on(Question::Unit(UnitField::HitPoints), 50)
            .on(Question::Unit(UnitField::MaxHitPoints), 100)
            .on(Question::Unit(UnitField::CanDisband), 1);
        let mut r = [0u8; EE_NETMSG_RECORD_BYTES];
        run(&mut h, t::DISBAND, &mut r, &[]);
        assert_eq!(h.disbands, [(0x50, 0x80, 0.375)]);
        assert_eq!(h.decisions[0], (DecisionKind::DisbandRefund, vec![50, 100, 1, 1, 0.375f32.to_bits() as i64]));
        assert_eq!(h.sounds[0], MessageSound::CashRegister);
    }

    #[test]
    fn the_full_options_in_the_original_order() {
        let mut h = Script::default();
        let members: [(u32, &[u8]); 3] = [(7, &3i32.to_le_bytes()), (17, &[1]), (4, &(-1i32).to_le_bytes())];
        let mut r = record(t::FULL_GAME_OPTIONS, &members);
        run(&mut h, t::FULL_GAME_OPTIONS, &mut r, &[]);
        let o = &h.options;
        assert_eq!(o.len(), 18);
        assert_eq!(o[0], (0, 3));
        assert_eq!(o[9], (9, -1));
        assert_eq!(o[17], (17, 1));
        assert_eq!(h.world, [WorldCommand::OptionsLock { lock: true }, WorldCommand::OptionsLock { lock: false }]);
    }

    #[test]
    fn an_allies_chat_reaches_allies_only() {
        // the sender 0x50 chats to allies; the local player 0x51 (id 2) is its enemy or not
        let script = |enemy: i64| {
            Script::default()
                .on(Question::Sender, 0x50)
                .on(Question::Current, 0x51)
                .on(Question::Player(PlayerField::Id), 2)
                .on(Question::Player(PlayerField::ChatType), 1)
                .on(Question::Player(PlayerField::Slot), 1)
                .on(Question::Player(PlayerField::Enemy), enemy)
        };
        let mut r = [0u8; EE_NETMSG_RECORD_BYTES];
        let shown = |h: &Script| h.world.iter().any(|c| matches!(c, WorldCommand::ShowChat { .. }));
        let mut h = script(1);
        run(&mut h, t::IN_GAME_CHAT, &mut r, &[]);
        assert!(!shown(&h));
        let mut h = script(0);
        run(&mut h, t::IN_GAME_CHAT, &mut r, &[]);
        assert!(shown(&h));
        assert_eq!(
            h.world,
            [
                WorldCommand::ChatLog { sender: 0x50 },
                WorldCommand::ShowChat {
                    sender: 0x50,
                    local: 0x51,
                    text: Some(ChatText::SetupAllies),
                    observers: None
                },
                WorldCommand::LastChat
            ]
        );
    }

    #[test]
    fn the_box_selection_decodes_its_ids() {
        let mut buffer = [0u8; 256];
        let n = units::compress(&[0x0102_0304, 0x0102_0305], 9, &mut buffer);
        let mut h = Script::default().on(Question::Sender, 0x50);
        let mut r = record(t::SELECT_UNITS, &[(1, &[n])]);
        execute(&mut h, 1, t::SELECT_UNITS, 0, &mut r, &buffer[..n as usize]);
        assert_eq!(h.selected[0], (0x50, SelectionList::Replace, vec![0x0902_0304, 0x0902_0305]));
        assert_eq!(box_ids(&buffer[..n as usize]), [0x0902_0304, 0x0902_0305]);
        // an empty list reads nothing past its end
        assert!(box_ids(&[]).len() <= 0x100);
    }

    #[test]
    fn the_unpack_room_test() {
        // a 3-tile class around (10, 10): tiles 9..=12 asked, the last row and column not counted
        let mut h = Script::default().on(Question::Class(ClassField::TileSize), 3).on(Question::CanPlace, 1);
        let mut r = [0u8; EE_NETMSG_RECORD_BYTES];
        let mut b = Body { h: &mut h, message: 0, slot: 0, m: Record::new(t::PACK_UNPACK, &mut r), list: &[] };
        assert!(can_unpack(&mut b, 0x90, 0x50, 10, 10));
        let tiles = &h.tiles;
        assert_eq!(tiles.len(), 16);
        assert_eq!((tiles[0], tiles[15]), ((9, 9), (12, 12)));
    }

    #[test]
    fn selected_facts_and_optional_recount_are_refreshed_after_each_command() {
        for recount in [false, true] {
            let mut h = Script::default()
                .on(Question::Count, 2)
                .on(Question::At(0), 10)
                .on(Question::At(1), 20)
                .on(Question::Unit(UnitField::HitPoints), 15);
            let mut record = [0; EE_NETMSG_RECORD_BYTES];
            let mut b = Body { h: &mut h, message: 0, slot: 0, m: Record::new(t::DISBAND, &mut record), list: &[] };
            let mut visited = Vec::new();
            b.each_selected(
                1,
                recount,
                |v, u| v.hp(u),
                |b, u, hp| {
                    visited.push((u, hp));
                    b.h.answers.extend([
                        (Question::Count, 1),
                        (Question::At(1), 30),
                        (Question::Unit(UnitField::HitPoints), 5),
                    ]);
                },
            );
            if recount {
                assert_eq!(visited, [(10, 15)]);
            } else {
                assert_eq!(visited, [(10, 15), (30, 5)]);
            }
        }
    }

    #[test]
    fn message_group_lookups_recheck_membership_and_reject_stale_handles() {
        let mut world = crate::World::new();
        let id = world.groups_mut().alloc(crate::world::group::Group { units: vec![11, 22], ..Default::default() });
        let handle = id.to_raw();
        assert_eq!(View(&world).group_count(handle), 2);
        assert_eq!(View(&world).group_unit(handle, 1), 22);
        assert!(View(&world).group_contains(handle, 11));
        world.groups_mut().get_mut(id).unwrap().units.remove(0);
        assert_eq!(View(&world).group_unit(handle, 0), 22);
        assert_eq!(View(&world).group_unit(handle, 1), 0);
        assert!(!View(&world).group_contains(handle, 11));
        world.groups_mut().remove(id);
        assert_eq!(View(&world).group_count(handle), 0);
        assert_eq!(View(&world).group_unit(handle, 0), 0);
        assert!(!View(&world).group_contains(handle, 22));
    }

    #[test]
    fn message_facts_use_the_supplied_world_and_check_indices() {
        let mut world = crate::World::new();
        let player_id = crate::ids::PlayerId::new(2).unwrap();
        let mut player = Box::new(crate::world::Player::new());
        player.saved.mResourceCaps[4] = 750;
        let handle = player.as_handle();
        assert!(world.set_player(player_id, player).is_none());
        assert_eq!(View(&world).resource(handle, 4), 750);
        assert_eq!(View(&world).resource(handle, usize::MAX), 0);
        assert_eq!(View(&crate::World::new()).resource(handle, 4), 0);

        let mut unit = Box::new(crate::world::unit::Unit::new(true));
        unit.rts.mPlayer = Some(player_id);
        let (_, handle) = world.units_mut().insert(unit, false);
        assert_eq!(View(&world).owner(handle), world.player_handle(player_id));
        assert_eq!(View(&crate::World::new()).owner(handle), 0);
    }

    #[test]
    fn loading_response_byte_wraps_but_the_completion_check_does_not() {
        let mut host = Script::default()
            .on(Question::Network(NetworkField::IsServer), 1)
            .on(Question::Network(NetworkField::LoadResponses), 255)
            .on(Question::Network(NetworkField::Humans), 0);
        let mut r = record(t::START_LOADING_RESPONSE, &[(1, &[211]), (2, &[0xff])]);
        run(&mut host, t::START_LOADING_RESPONSE, &mut r, &[]);
        assert_eq!(host.world, [WorldCommand::LoadResponses { count: 0 }]);
    }

    #[test]
    fn duplicate_loading_slots_are_ignored_until_the_next_round() {
        let mut host = Script::default()
            .on(Question::Network(NetworkField::IsServer), 1)
            .on(Question::Network(NetworkField::Humans), 2);
        let mut respond = |count| {
            host.answers.push((Question::Network(NetworkField::LoadResponses), count));
            let mut r = record(t::START_LOADING_RESPONSE, &[(1, &[5]), (2, &[1]), (3, &[2])]);
            run(&mut host, t::START_LOADING_RESPONSE, &mut r, &[]);
            std::mem::take(&mut host.world)
        };
        let first = [
            WorldCommand::ClearSendToSlots,
            WorldCommand::LoadResponses { count: 1 },
            WorldCommand::SendToSlot { player: 1, index: 2 },
        ];
        assert_eq!(respond(0), first);
        assert!(respond(1).is_empty());
        assert_eq!(respond(0), first);
    }

    #[test]
    fn the_server_starts_when_every_slot_answered() {
        let script = || {
            Script::default()
                .on(Question::Network(NetworkField::IsServer), 1)
                .on(Question::Network(NetworkField::LoadedHumans), 2)
        };
        let started = |h: &Script| h.world.contains(&WorldCommand::StartGame);
        let mut r = record(t::LOAD_MAIN_SCREEN_RESPONSE, &[(1, &[4]), (2, &[1])]);
        let mut h = script();
        run(&mut h, t::LOAD_MAIN_SCREEN_RESPONSE, &mut r, &[]);
        assert!(!started(&h));
        // the same slot again counts nothing
        run(&mut h, t::LOAD_MAIN_SCREEN_RESPONSE, &mut r, &[]);
        assert!(!started(&h));
        let mut r = record(t::LOAD_MAIN_SCREEN_RESPONSE, &[(1, &[5]), (2, &[1])]);
        let mut replacement = script();
        run(&mut replacement, t::LOAD_MAIN_SCREEN_RESPONSE, &mut r, &[]);
        assert!(!started(&replacement));
        run(&mut h, t::LOAD_MAIN_SCREEN_RESPONSE, &mut r, &[]);
        assert!(started(&h));
        assert_eq!(h.replies.main_count, 0);
        assert_eq!(replacement.replies.main_count, 1);
    }

    #[test]
    fn a_command_runs_on_its_selection_id_else_undoes_the_selection() {
        let script = |last: i64| {
            Script::default()
                .on(Question::Sender, 0x50)
                .on(Question::Selection(FastSelection::LastId), last)
                .on(Question::FindUnit, 0x80)
        };

        let mut r = record(t::SELECT_UNIT, &[(1, &7u32.to_le_bytes())]);
        let mut h = script(4);
        execute_framed(&mut h, 1, t::SELECT_UNIT, 0, 4, &mut r, &[], false);
        assert_eq!(
            h.selection,
            [FastSelection::Lock { lock: true }, FastSelection::LastId, FastSelection::Lock { lock: false }]
        );
        assert_eq!(h.single.len(), 1);
        assert_eq!(h.decisions[0], (DecisionKind::CommandRuns, vec![0, 0x48, 4, 4, 1]));
        let mut h = script(5);
        execute_framed(&mut h, 1, t::SELECT_UNIT, 0, 4, &mut r, &[], false);
        assert_eq!(
            h.selection,
            [
                FastSelection::Lock { lock: true },
                FastSelection::LastId,
                FastSelection::Reset,
                FastSelection::Lock { lock: false }
            ]
        );
        assert!(h.single.is_empty());
    }

    #[test]
    fn a_local_selection_on_a_client_is_marked_and_copied() {
        let mut h = Script::default()
            .on(Question::Sender, 0x50)
            .on(Question::Current, 0x50)
            .on(Question::Selection(FastSelection::CurrentId), 9);
        let mut r = [0u8; EE_NETMSG_RECORD_BYTES];
        execute_framed(&mut h, 1, t::UNSELECT_ALL_UNITS, 0, 9, &mut r, &[], true);
        assert_eq!(
            h.selection,
            [
                FastSelection::Lock { lock: true },
                FastSelection::MarkLocal { local: true },
                FastSelection::MarkLocal { local: false },
                FastSelection::CurrentId,
                FastSelection::Copy,
                FastSelection::SetLastId { id: 9 },
                FastSelection::Lock { lock: false },
                FastSelection::JitOff
            ]
        );
        assert_eq!(h.single[0], SingleSelection::Clear);
        // no sender: nothing
        let mut h = Script::default();
        execute_framed(&mut h, 1, t::UNSELECT_ALL_UNITS, 0, 9, &mut r, &[], true);
        assert_eq!(h.reads, [Question::Sender]);
    }
}
