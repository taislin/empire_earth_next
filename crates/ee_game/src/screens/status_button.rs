//! The main game form's command buttons' presses (`EEUIFMGStatusButton::ButtonUp`, `Command` and `MouseRButtonUp`;
//! `User Interface Thread/EEUIFMGStatusButton.cpp`).
//!
//! A button is either a command (an `EEButtonObject` index) or a tech tree node (a unit to build or train, a
//! technology to research, a calamity). The decisions are here; every read of the world and every call is one host
//! op ([`ButtonHost`], `EE_SCREENS_SB_OP_*`) on the button, asked where and as often as the original asked it. The
//! messages the presses send are one op with their kind (`EE_SCREENS_SB_SEND_*`) and arguments.

use crate::screens::command_panel::{
    self, command_mode, EeScreensButtonFacts, EeScreensButtonUnit, EE_SCREENS_BUTTON_FANATIC, EE_SCREENS_BUTTON_JIT,
    EE_SCREENS_BUTTON_POWER, EE_SCREENS_BUTTON_PRODUCE, EE_SCREENS_BUTTON_TRADE, EE_SCREENS_BUTTON_UNLOAD,
};
use crate::screens::main_form::{
    EeScreensMainFormIo, EE_SCREENS_MF_FIELD_CURSOR_LOCKED, EE_SCREENS_MF_OP_CHAT_LOG_ERROR,
    EE_SCREENS_MF_OP_MAIN_BACKGROUND, EE_SCREENS_MF_OP_MAIN_ENTITY_GROUP, EE_SCREENS_MF_OP_PLAY_SOUND,
    EE_SCREENS_MF_OP_REFRESH_MAIN_FORM, EE_SCREENS_MF_OP_RESOURCE, EE_SCREENS_MF_OP_SET_FIELD,
    EE_SCREENS_MF_OP_TEXT_GET, EE_SCREENS_MF_OP_TEXT_STRING,
};
use crate::screens::mouse_modes::{
    EE_SCREENS_MF_OP_MD_FIRST, EE_SCREENS_MF_OP_MD_POINTER, EE_SCREENS_MF_OP_MD_UI_STATE,
};

/// The host: one op on the button with up to three arguments and its answer.
pub trait ButtonHost {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64;
}

/// The button's `mIsCommand`.
pub const EE_SCREENS_SB_OP_IS_COMMAND: u32 = 1;
/// The button's `mButton` (its `EEButtonObject` index).
pub const EE_SCREENS_SB_OP_BUTTON: u32 = 2;
/// The main game form's entity group a enabled (c != 0) or disabled, then its background b made visible or hidden.
pub const EE_SCREENS_SB_OP_PANEL: u32 = 3;
/// `gUIManager->Fn26FA6A()` (a = 0) or `Fn26FA55()` (a = 1).
pub const EE_SCREENS_SB_OP_MAIN_GROUP: u32 = 4;
/// The local player's selected group's unit count; -1 without a group.
pub const EE_SCREENS_SB_OP_GROUP_COUNT: u32 = 5;
/// Whether the selected group's unit a is set.
pub const EE_SCREENS_SB_OP_UNIT: u32 = 6;
/// The selected unit a's class's `mUnitType`.
pub const EE_SCREENS_SB_OP_UNIT_TYPE: u32 = 7;
/// The selected unit a's `mPower` (b = 0) or `GetPower()` (b = 1).
pub const EE_SCREENS_SB_OP_UNIT_POWER: u32 = 8;
/// `gFortressUnloadCost`.
pub const EE_SCREENS_SB_OP_UNLOAD_COST: u32 = 9;
/// `EEGetFirstSelectedUnit`: 1 when it found one (the host keeps it as the transport).
pub const EE_SCREENS_SB_OP_FIRST_SELECTED: u32 = 10;
/// The transport's class's `mCategory`.
pub const EE_SCREENS_SB_OP_FIRST_CATEGORY: u32 = 11;
/// The transport's class's `mUnitType`.
pub const EE_SCREENS_SB_OP_FIRST_TYPE: u32 = 12;
/// A message sent (`gCommunications->ProcessLocalUserInput`): a = `EE_SCREENS_SB_SEND_*`, b and c its arguments.
pub const EE_SCREENS_SB_OP_SEND: u32 = 13;
/// The form's `mIsCursorLocked = true`.
pub const EE_SCREENS_SB_OP_LOCK_CURSOR: u32 = 14;
/// `gMouse->mPointer = a`.
pub const EE_SCREENS_SB_OP_POINTER: u32 = 15;
/// The form's `SetUIState(a)`.
pub const EE_SCREENS_SB_OP_UI_STATE: u32 = 16;
/// The form's cancel button shown (`kMainGameCancelUIMode`).
pub const EE_SCREENS_SB_OP_SHOW_CANCEL: u32 = 17;
/// The main game form's `mRefreshGroup = true` when there is one.
pub const EE_SCREENS_SB_OP_REFRESH_GROUP: u32 = 18;
/// The form's `StartPatrol()`.
pub const EE_SCREENS_SB_OP_START_PATROL: u32 = 19;
/// The form's `StartFlare()`.
pub const EE_SCREENS_SB_OP_START_FLARE: u32 = 20;
/// `gGameResources`.
pub const EE_SCREENS_SB_OP_GAME_RESOURCES: u32 = 21;
/// `gPhysics->GetGameClock()` (f32 bits).
pub const EE_SCREENS_SB_OP_GAME_CLOCK: u32 = 22;
/// A world table long value (a: the key).
pub const EE_SCREENS_SB_OP_WORLD_LONG: u32 = 23;
/// The string a into the chat log (`gResource->GetString`, `gUserInterface->AddChatLogEntry(..., 0)`).
pub const EE_SCREENS_SB_OP_CHAT_STRING: u32 = 24;
/// Whether the current player can make the market trade of the button a (the original's `EECanAffordTrade`: the
/// adapter's, [`form_op`]).
pub const EE_SCREENS_SB_OP_CAN_AFFORD_TRADE: u32 = 25;
/// The market button a decoded ([`decode_trade`], the original's `EEDecodeTradeButton`): -1 when it is none (b 0),
/// else (or b 1) the resource * 2 + the sell flag.
pub const EE_SCREENS_SB_OP_DECODE_TRADE: u32 = 26;
/// `UIControl::ShiftKeyPressed()`.
pub const EE_SCREENS_SB_OP_SHIFT: u32 = 27;
/// `EESoundObject::Get(a)`'s sample played (`gSoundManager->Play`).
pub const EE_SCREENS_SB_OP_SOUND: u32 = 28;
/// The button's technology's node's data `mKind`.
pub const EE_SCREENS_SB_OP_NODE_KIND: u32 = 29;
/// The node's data `mUnitClass`.
pub const EE_SCREENS_SB_OP_NODE_CLASS: u32 = 30;
/// Whether `gUnitClassTable[a]` is set.
pub const EE_SCREENS_SB_OP_CLASS_PRESENT: u32 = 31;
/// The class a is a land building (`IsLandBuilding()` and not a naval building).
pub const EE_SCREENS_SB_OP_CLASS_LAND_BUILDING: u32 = 32;
/// The class a's `mCategory` is the gate's.
pub const EE_SCREENS_SB_OP_CLASS_GATE: u32 = 33;
/// The node's data `mMakesUnit`.
pub const EE_SCREENS_SB_OP_NODE_MAKES_UNIT: u32 = 34;
/// The form's `BuildUnit(mUnitID, mTechnology)`.
pub const EE_SCREENS_SB_OP_BUILD_UNIT: u32 = 35;
/// The form's `StartWall(mTechnology)`.
pub const EE_SCREENS_SB_OP_START_WALL: u32 = 36;
/// The form's `StartGate(mTechnology)`.
pub const EE_SCREENS_SB_OP_START_GATE: u32 = 37;
/// The current player's `CanProduce(mTechnology, mUnitType, a, true, 3, &reason)` (the host keeps the reason).
pub const EE_SCREENS_SB_OP_CAN_PRODUCE: u32 = 38;
/// `TMGetTime()`.
pub const EE_SCREENS_SB_OP_TIME: u32 = 39;
/// The button's `mLastErrorTime`.
pub const EE_SCREENS_SB_OP_LAST_ERROR: u32 = 40;
/// The button's `mLastErrorTime = a`.
pub const EE_SCREENS_SB_OP_SET_LAST_ERROR: u32 = 41;
/// The kept reason into the chat log (`gUserInterface->AddChatLogEntry(reason, 0)`).
pub const EE_SCREENS_SB_OP_CHAT_REASON: u32 = 42;
/// The string a as the kept reason (`gResource->GetString`).
pub const EE_SCREENS_SB_OP_REASON_STRING: u32 = 43;
/// The node's calamity's class's `GetCost()`.
pub const EE_SCREENS_SB_OP_CALAMITY_COST: u32 = 44;
/// The node's `Contains(a)` (a unit type).
pub const EE_SCREENS_SB_OP_NODE_CONTAINS: u32 = 45;
/// The form's `StartCalamity(mTechnology)`.
pub const EE_SCREENS_SB_OP_START_CALAMITY: u32 = 46;
/// `UIButton::ButtonUp()`.
pub const EE_SCREENS_SB_OP_BASE_BUTTON_UP: u32 = 47;
/// `ReleaseCapturedMouse()`.
pub const EE_SCREENS_SB_OP_RELEASE_MOUSE: u32 = 48;
/// The button's (virtual) `ButtonUp()`.
pub const EE_SCREENS_SB_OP_BUTTON_UP: u32 = 49;
/// The mouse is in the button's rectangle.
pub const EE_SCREENS_SB_OP_MOUSE_INSIDE: u32 = 50;

/// The button's `mShowCount = a != 0`.
pub const EE_SCREENS_SB_OP_SET_SHOW_COUNT: u32 = 51;
/// The button's `mCount`.
pub const EE_SCREENS_SB_OP_COUNT: u32 = 52;
/// The queue count a as the build queue's text ("%ld").
#[cfg(test)]
pub const EE_SCREENS_SB_OP_COUNT_TEXT: u32 = 53;
/// The node's data `GetCalamity()`.
pub const EE_SCREENS_SB_OP_NODE_CALAMITY: u32 = 54;
/// The calamity manager's class a's `GetCost()` (unchecked, as `CopyData`).
pub const EE_SCREENS_SB_OP_CALAMITY_CLASS_COST: u32 = 55;
/// `gUnitSetManager.GetSet(0x2f)->Contains(a)` (the fanatics' set).
pub const EE_SCREENS_SB_OP_IN_FANATIC_SET: u32 = 56;
/// The selected unit a's `IsCloaked()`.
pub const EE_SCREENS_SB_OP_UNIT_CLOAKED: u32 = 57;
/// The button's `mAvailable = a != 0`.
pub const EE_SCREENS_SB_OP_SET_AVAILABLE: u32 = 58;
/// Whether the button has its `mButtonObject`.
pub const EE_SCREENS_SB_OP_HAS_OBJECT: u32 = 59;
/// The button's `GetState()`.
pub const EE_SCREENS_SB_OP_STATE: u32 = 60;
/// The button's bitmaps: 1 normal is pressed, 2 focused is pressed, 4 no pressed bitmap.
pub const EE_SCREENS_SB_OP_BITMAPS: u32 = 61;
/// The icon drawn (a = `EE_SCREENS_BUTTON_ICON_*`): none (`mDrawIcon = false`), or the button object's pressed or
/// face bitmap set to the icon over the button's rectangle and `mDrawIcon = true`.
pub const EE_SCREENS_SB_OP_ICON: u32 = 62;
/// `UIButton::CopyData()`'s result.
pub const EE_SCREENS_SB_OP_BASE_COPY_DATA: u32 = 63;
/// The current player's `CanProduce(mTechnology, mUnitType, 1, true, 3, NULL)` (`CopyData`'s, no reason).
pub const EE_SCREENS_SB_OP_CAN_PRODUCE_QUIET: u32 = 64;

/// `EEMUnloadTransport(the transport's id, tile x, tile y)`.
pub const EE_SCREENS_SB_SEND_UNLOAD: i64 = 1;
/// `EEMStopActiveGroup`.
pub const EE_SCREENS_SB_SEND_STOP: i64 = 2;
/// `EEMDisband`.
pub const EE_SCREENS_SB_SEND_DISBAND: i64 = 3;
/// `EEMSelfDestruct`.
pub const EE_SCREENS_SB_SEND_SELF_DESTRUCT: i64 = 4;
/// `EEMPatrol(-1)`.
pub const EE_SCREENS_SB_SEND_PATROL: i64 = 5;
/// `EEMReplantFarms(-1)`.
pub const EE_SCREENS_SB_SEND_REPLANT: i64 = 6;
/// `EEMClearAirportCommands`.
pub const EE_SCREENS_SB_SEND_CLEAR_AIRPORT: i64 = 7;
/// `EEMExplore`.
pub const EE_SCREENS_SB_SEND_EXPLORE: i64 = 8;
/// `EEMLockUnlock(b != 0)`.
pub const EE_SCREENS_SB_SEND_LOCK: i64 = 9;
/// `EEMPackUnpack(b != 0)`.
pub const EE_SCREENS_SB_SEND_PACK: i64 = 10;
/// `EEMGoFanatic`.
pub const EE_SCREENS_SB_SEND_FANATIC: i64 = 11;
/// `EEMJITManufacturing`.
pub const EE_SCREENS_SB_SEND_JIT: i64 = 12;
/// `EEMExchangeResources(sell, resource, shift)`: b = resource * 2 + sell, c = shift.
pub const EE_SCREENS_SB_SEND_EXCHANGE: i64 = 13;
/// `EEMResearchTechnology(mUnitID, mTechnology, b != 0)`.
pub const EE_SCREENS_SB_SEND_RESEARCH: i64 = 14;
/// `EEMRemoveTechnology(mUnitID, mTechnology, false, b != 0)`.
pub const EE_SCREENS_SB_SEND_REMOVE: i64 = 15;

// the original's constants (the C++ host asserts them against its names)
/// `kUnitTypeTeleporter`.
pub const EE_SCREENS_SB_TYPE_TELEPORTER: i64 = 0x313;
/// `kUnitCategoryFortress`.
pub const EE_SCREENS_SB_CATEGORY_FORTRESS: i64 = 0x1d;
/// `kSoundButton1`, `kSoundButton2`.
pub const EE_SCREENS_SB_SOUND_BUTTON1: i64 = 0x207;
pub const EE_SCREENS_SB_SOUND_BUTTON2: i64 = 0x208;
/// `kWorldDeathmatchJitManufacturingDelay`, `kWorldRefusalMessageInterval`.
pub const EE_SCREENS_SB_WORLD_JIT_DELAY: i64 = 94;
pub const EE_SCREENS_SB_WORLD_REFUSAL_INTERVAL: i64 = 75;
/// `IDS_JUST_IN_TIME_MANUFACTURING_IS_NOT`, `IDS_INSUFFICIENT_POWER`.
pub const EE_SCREENS_SB_IDS_JIT_NOT_YET: i64 = 31892;
pub const EE_SCREENS_SB_IDS_INSUFFICIENT_POWER: i64 = 10062;

struct Ops<'a, H: ButtonHost>(&'a mut H);

impl<H: ButtonHost> Ops<'_, H> {
    fn o(&mut self, op: u32) -> i64 {
        self.0.op(op, 0, 0, 0)
    }
    fn a(&mut self, op: u32, a: i64) -> i64 {
        self.0.op(op, a, 0, 0)
    }
    fn send(&mut self, kind: i64, b: i64, c: i64) {
        self.0.op(EE_SCREENS_SB_OP_SEND, kind, b, c);
    }
    fn sound(&mut self, sound: i64) {
        self.a(EE_SCREENS_SB_OP_SOUND, sound);
    }
    /// The targeting mode's tail: the UI state, the cancel button, the group panel refreshed.
    fn mode(&mut self, ui_state: i64) {
        self.a(EE_SCREENS_SB_OP_UI_STATE, ui_state);
        self.o(EE_SCREENS_SB_OP_SHOW_CANCEL);
        self.o(EE_SCREENS_SB_OP_REFRESH_GROUP);
    }
    /// A refusal: the second sound, and the reason in the chat once per refusal interval.
    fn refuse(&mut self) {
        self.sound(EE_SCREENS_SB_SOUND_BUTTON2);
        let delay = self.a(EE_SCREENS_SB_OP_WORLD_LONG, EE_SCREENS_SB_WORLD_REFUSAL_INTERVAL) as u32;
        let now = self.o(EE_SCREENS_SB_OP_TIME) as u32;
        let last = self.o(EE_SCREENS_SB_OP_LAST_ERROR) as u32;
        if now.wrapping_sub(last) > delay {
            self.o(EE_SCREENS_SB_OP_CHAT_REASON);
            let now = self.o(EE_SCREENS_SB_OP_TIME);
            self.a(EE_SCREENS_SB_OP_SET_LAST_ERROR, now);
        }
    }
}

/// Explicit click modifier overrides passed by callers that captured modifier state at click time
/// (for example the iced HUD), falling back to polling `EE_SCREENS_SB_OP_SHIFT` when `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClickModifiers {
    pub shift: Option<bool>,
}

/// `EEUIFMGStatusButton::Command`: a command button pressed.
pub fn command(host: &mut impl ButtonHost) {
    command_with_modifiers(host, ClickModifiers::default());
}

/// `EEUIFMGStatusButton::Command` with explicit [`ClickModifiers`].
pub fn command_with_modifiers(host: &mut impl ButtonHost, modifiers: ClickModifiers) {
    let mut h = Ops(host);
    let button = h.o(EE_SCREENS_SB_OP_BUTTON) as u32;
    match button {
        0 => {
            h.a(EE_SCREENS_SB_OP_MAIN_GROUP, 0);
        }
        1 => {
            h.a(EE_SCREENS_SB_OP_MAIN_GROUP, 1);
        }
        // unload: a selected unit that can (a teleporter needs the unload cost in power)
        2 => 'unload: {
            let count = h.o(EE_SCREENS_SB_OP_GROUP_COUNT);
            if count < 0 {
                break 'unload;
            }
            let mut found = false;
            let mut i = 0;
            while i < count as u32 as i64 && !found {
                found = h.a(EE_SCREENS_SB_OP_UNIT, i) != 0
                    && !(h.a(EE_SCREENS_SB_OP_UNIT_TYPE, i) == EE_SCREENS_SB_TYPE_TELEPORTER
                        && h.0.op(EE_SCREENS_SB_OP_UNIT_POWER, i, 0, 0) < h.o(EE_SCREENS_SB_OP_UNLOAD_COST));
                i += 1;
            }
            if !found {
                break 'unload;
            }
            if h.o(EE_SCREENS_SB_OP_FIRST_SELECTED) != 0
                && h.o(EE_SCREENS_SB_OP_FIRST_CATEGORY) == EE_SCREENS_SB_CATEGORY_FORTRESS
                && h.o(EE_SCREENS_SB_OP_FIRST_TYPE) != EE_SCREENS_SB_TYPE_TELEPORTER
            {
                h.send(EE_SCREENS_SB_SEND_UNLOAD, 0, 0);
                break 'unload;
            }
            h.o(EE_SCREENS_SB_OP_LOCK_CURSOR);
            h.a(EE_SCREENS_SB_OP_POINTER, 0xc);
            h.mode(3);
        }
        3 | 0x1f | 0x1c => {
            let kind = match button {
                3 => EE_SCREENS_SB_SEND_STOP,
                0x1f => EE_SCREENS_SB_SEND_DISBAND,
                _ => EE_SCREENS_SB_SEND_SELF_DESTRUCT,
            };
            h.send(kind, 0, 0);
            h.a(EE_SCREENS_SB_OP_UI_STATE, 0);
        }
        0x1b | 0x22 => {
            h.o(EE_SCREENS_SB_OP_LOCK_CURSOR);
            h.o(EE_SCREENS_SB_OP_START_PATROL);
        }
        0x14 | 0x23 => {
            h.o(EE_SCREENS_SB_OP_LOCK_CURSOR);
            h.o(EE_SCREENS_SB_OP_START_FLARE);
        }
        0x12 => h.send(EE_SCREENS_SB_SEND_PATROL, 0, 0),
        0x13 => h.send(EE_SCREENS_SB_SEND_REPLANT, 0, 0),
        0x16 => h.send(EE_SCREENS_SB_SEND_CLEAR_AIRPORT, 0, 0),
        0x17 => h.send(EE_SCREENS_SB_SEND_EXPLORE, 0, 0),
        0x19 => h.send(EE_SCREENS_SB_SEND_LOCK, 1, 0),
        0x1a => h.send(EE_SCREENS_SB_SEND_LOCK, 0, 0),
        0x1d => {
            h.0.op(EE_SCREENS_SB_OP_PANEL, 9, 0x97, 1);
        }
        0x1e => {
            h.0.op(EE_SCREENS_SB_OP_PANEL, 8, 0x98, 1);
        }
        0x24 => h.send(EE_SCREENS_SB_SEND_PACK, 1, 0),
        0x25 => h.send(EE_SCREENS_SB_SEND_PACK, 0, 0),
        0x28 => h.send(EE_SCREENS_SB_SEND_FANATIC, 0, 0),
        // just-in-time manufacturing: refused early in a deathmatch
        0x29 | 0x2a => 'jit: {
            if h.o(EE_SCREENS_SB_OP_GAME_RESOURCES) == 4 {
                let clock = f32::from_bits(h.o(EE_SCREENS_SB_OP_GAME_CLOCK) as u32);
                let delay = h.a(EE_SCREENS_SB_OP_WORLD_LONG, EE_SCREENS_SB_WORLD_JIT_DELAY) as i32;
                if clock < delay.wrapping_mul(1000) as f32 {
                    h.a(EE_SCREENS_SB_OP_CHAT_STRING, EE_SCREENS_SB_IDS_JIT_NOT_YET);
                    break 'jit;
                }
            }
            h.send(EE_SCREENS_SB_SEND_JIT, 0, 0);
            h.o(EE_SCREENS_SB_OP_REFRESH_GROUP);
        }
        // the market's trades
        0x5dc..=0x5e3 => {
            if h.a(EE_SCREENS_SB_OP_CAN_AFFORD_TRADE, button as i64) != 0 {
                let decoded = h.a(EE_SCREENS_SB_OP_DECODE_TRADE, button as i64);
                if decoded >= 0 {
                    let shift = shift_pressed(&mut h, modifiers) as i64;
                    h.send(EE_SCREENS_SB_SEND_EXCHANGE, decoded, shift);
                }
            }
        }
        // the targeting modes
        _ => {
            if let Some(mode) = command_mode(button as _) {
                if mode.lock_cursor {
                    h.o(EE_SCREENS_SB_OP_LOCK_CURSOR);
                    h.a(EE_SCREENS_SB_OP_POINTER, mode.pointer as i64);
                }
                h.mode(mode.ui_state as i64);
            }
        }
    }
    h.sound(EE_SCREENS_SB_SOUND_BUTTON1);
}

/// `EEUIFMGStatusButton::CopyData`: the queue count, whether the button is available under its test
/// ([`command_panel`]'s), and its icon; then `UIButton::CopyData`.
pub fn copy_data(host: &mut impl ButtonHost) -> i64 {
    let mut h = Ops(host);
    let mut facts = EeScreensButtonFacts::default();
    let mut units = Vec::new();
    h.a(EE_SCREENS_SB_OP_SET_SHOW_COUNT, 0);
    let test = if h.o(EE_SCREENS_SB_OP_IS_COMMAND) != 0 {
        command_panel::command_test(h.o(EE_SCREENS_SB_OP_BUTTON) as u32)
    } else {
        let count = h.o(EE_SCREENS_SB_OP_COUNT);
        if count != 0 {
            // Iced reads mCount directly. Keep the old text callback only for captured traces.
            #[cfg(test)]
            h.a(EE_SCREENS_SB_OP_COUNT_TEXT, count);
            h.a(EE_SCREENS_SB_OP_SET_SHOW_COUNT, 1);
        }
        let kind = h.o(EE_SCREENS_SB_OP_NODE_KIND) as i32;
        let calamity = h.o(EE_SCREENS_SB_OP_NODE_CALAMITY) as u32;
        let is_calamity = command_panel::tech_is_calamity(kind, calamity);
        if is_calamity {
            facts.calamity_cost = h.a(EE_SCREENS_SB_OP_CALAMITY_CLASS_COST, calamity as i64) as i32;
        }
        command_panel::tech_test(is_calamity, facts.calamity_cost)
    };
    match test {
        EE_SCREENS_BUTTON_FANATIC | EE_SCREENS_BUTTON_UNLOAD | EE_SCREENS_BUTTON_POWER => {
            let count = h.o(EE_SCREENS_SB_OP_GROUP_COUNT);
            facts.has_group = count >= 0;
            facts.unload_cost = h.o(EE_SCREENS_SB_OP_UNLOAD_COST) as i32;
            for i in 0..count.max(0) as u32 as i64 {
                let mut unit =
                    EeScreensButtonUnit { present: h.a(EE_SCREENS_SB_OP_UNIT, i) != 0, ..Default::default() };
                if unit.present {
                    unit.unit_type = h.a(EE_SCREENS_SB_OP_UNIT_TYPE, i) as u32;
                    unit.power = h.0.op(EE_SCREENS_SB_OP_UNIT_POWER, i, 1, 0) as i32;
                    if test == EE_SCREENS_BUTTON_FANATIC {
                        unit.in_set = h.a(EE_SCREENS_SB_OP_IN_FANATIC_SET, unit.unit_type as i64) != 0;
                        unit.cloaked = h.a(EE_SCREENS_SB_OP_UNIT_CLOAKED, i) != 0;
                    } else if test == EE_SCREENS_BUTTON_POWER {
                        unit.in_node = h.a(EE_SCREENS_SB_OP_NODE_CONTAINS, unit.unit_type as i64) != 0;
                    }
                }
                units.push(unit);
            }
        }
        EE_SCREENS_BUTTON_TRADE => {
            let button = h.o(EE_SCREENS_SB_OP_BUTTON);
            facts.affordable = h.a(EE_SCREENS_SB_OP_CAN_AFFORD_TRADE, button) != 0;
        }
        EE_SCREENS_BUTTON_JIT => {
            facts.game_resources = h.o(EE_SCREENS_SB_OP_GAME_RESOURCES) as i32;
            facts.clock = f32::from_bits(h.o(EE_SCREENS_SB_OP_GAME_CLOCK) as u32);
            facts.jit_delay = h.a(EE_SCREENS_SB_OP_WORLD_LONG, EE_SCREENS_SB_WORLD_JIT_DELAY) as u32;
        }
        EE_SCREENS_BUTTON_PRODUCE => facts.can_produce = h.o(EE_SCREENS_SB_OP_CAN_PRODUCE_QUIET) != 0,
        _ => {}
    }
    let available = command_panel::available(test, &facts, &units);
    h.a(EE_SCREENS_SB_OP_SET_AVAILABLE, available as i64);
    let has_object = h.o(EE_SCREENS_SB_OP_HAS_OBJECT) != 0;
    let button = h.o(EE_SCREENS_SB_OP_BUTTON) as u32;
    let state = h.o(EE_SCREENS_SB_OP_STATE) as u32;
    let bitmaps = h.o(EE_SCREENS_SB_OP_BITMAPS);
    let icon = command_panel::icon(has_object, button, state, bitmaps & 1 != 0, bitmaps & 2 != 0, bitmaps & 4 != 0);
    h.a(EE_SCREENS_SB_OP_ICON, icon as i64);
    h.o(EE_SCREENS_SB_OP_BASE_COPY_DATA)
}

/// `EEUIFMGStatusButton::ButtonUp`: a command, or a tech node (build, wall, gate, research with Shift's five,
/// research, or a calamity a selected unit can pay).
pub fn button_up(host: &mut impl ButtonHost) {
    button_up_with_modifiers(host, ClickModifiers::default());
}

/// `EEUIFMGStatusButton::ButtonUp` with explicit [`ClickModifiers`].
pub fn button_up_with_modifiers(host: &mut impl ButtonHost, modifiers: ClickModifiers) {
    let mut h = Ops(host);
    h.0.op(EE_SCREENS_SB_OP_PANEL, 9, 0x97, 0);
    h.0.op(EE_SCREENS_SB_OP_PANEL, 8, 0x98, 0);
    if h.o(EE_SCREENS_SB_OP_IS_COMMAND) != 0 {
        command_with_modifiers(h.0, modifiers);
    } else {
        tech_up(&mut h, modifiers);
    }
    h.o(EE_SCREENS_SB_OP_BASE_BUTTON_UP);
}

fn shift_pressed<H: ButtonHost>(h: &mut Ops<H>, modifiers: ClickModifiers) -> bool {
    modifiers.shift.unwrap_or_else(|| h.o(EE_SCREENS_SB_OP_SHIFT) != 0)
}

fn tech_up<H: ButtonHost>(h: &mut Ops<H>, modifiers: ClickModifiers) {
    let kind = h.o(EE_SCREENS_SB_OP_NODE_KIND);
    if kind == 5 {
        let cost = h.o(EE_SCREENS_SB_OP_CALAMITY_COST);
        let count = h.o(EE_SCREENS_SB_OP_GROUP_COUNT);
        let mut found = false;
        let mut i = 0;
        while count >= 0 && i < count as u32 as i64 && !found {
            found = h.a(EE_SCREENS_SB_OP_UNIT, i) != 0 && h.0.op(EE_SCREENS_SB_OP_UNIT_POWER, i, 1, 0) >= cost && {
                let t = h.a(EE_SCREENS_SB_OP_UNIT_TYPE, i);
                h.a(EE_SCREENS_SB_OP_NODE_CONTAINS, t) != 0
            };
            i += 1;
        }
        if found {
            h.sound(EE_SCREENS_SB_SOUND_BUTTON1);
            h.o(EE_SCREENS_SB_OP_START_CALAMITY);
        } else {
            h.a(EE_SCREENS_SB_OP_REASON_STRING, EE_SCREENS_SB_IDS_INSUFFICIENT_POWER);
            h.refuse();
        }
        return;
    }
    let class = h.o(EE_SCREENS_SB_OP_NODE_CLASS);
    if class > 0 {
        if h.a(EE_SCREENS_SB_OP_CLASS_PRESENT, class) == 0 {
            return;
        }
        if h.a(EE_SCREENS_SB_OP_CLASS_LAND_BUILDING, class) != 0 {
            let gate = |h: &mut Ops<H>| {
                h.o(EE_SCREENS_SB_OP_NODE_MAKES_UNIT) != 0 && h.a(EE_SCREENS_SB_OP_CLASS_GATE, class) != 0
            };
            if kind != 6 && !gate(h) {
                h.o(EE_SCREENS_SB_OP_BUILD_UNIT);
            } else if kind == 6 {
                h.o(EE_SCREENS_SB_OP_START_WALL);
            } else if gate(h) {
                h.o(EE_SCREENS_SB_OP_START_GATE);
            } else if kind == 10 {
                h.o(EE_SCREENS_SB_OP_START_PATROL);
            }
            return;
        }
        if shift_pressed(h, modifiers) {
            if h.a(EE_SCREENS_SB_OP_CAN_PRODUCE, 5) != 0 {
                h.send(EE_SCREENS_SB_SEND_RESEARCH, 1, 0);
                h.sound(EE_SCREENS_SB_SOUND_BUTTON1);
            }
            return;
        }
    }
    if h.a(EE_SCREENS_SB_OP_CAN_PRODUCE, 1) != 0 {
        h.send(EE_SCREENS_SB_SEND_RESEARCH, 0, 0);
        h.sound(EE_SCREENS_SB_SOUND_BUTTON1);
    } else {
        h.refuse();
    }
}

/// `EEUIFMGStatusButton::MouseRButtonUp`: a command runs; a tech node in the button cancels one queued item
/// (Shift: five, for units only).
pub fn right_button_up(host: &mut impl ButtonHost) {
    right_button_up_with_modifiers(host, ClickModifiers::default());
}

/// `EEUIFMGStatusButton::MouseRButtonUp` with explicit [`ClickModifiers`].
pub fn right_button_up_with_modifiers(host: &mut impl ButtonHost, modifiers: ClickModifiers) {
    let mut h = Ops(host);
    h.o(EE_SCREENS_SB_OP_RELEASE_MOUSE);
    if h.o(EE_SCREENS_SB_OP_IS_COMMAND) != 0 {
        h.o(EE_SCREENS_SB_OP_BUTTON_UP);
        return;
    }
    if h.o(EE_SCREENS_SB_OP_MOUSE_INSIDE) != 0 {
        cancel_tech(&mut h, modifiers);
    }
}

fn cancel_tech<H: ButtonHost>(h: &mut Ops<H>, modifiers: ClickModifiers) {
    let kind = h.o(EE_SCREENS_SB_OP_NODE_KIND);
    if kind != 5 {
        let class = h.o(EE_SCREENS_SB_OP_NODE_CLASS);
        let mut shift = false;
        if class > 0 && h.a(EE_SCREENS_SB_OP_CLASS_PRESENT, class) != 0 {
            shift = h.a(EE_SCREENS_SB_OP_CLASS_LAND_BUILDING, class) == 0
                && kind != 6
                && h.a(EE_SCREENS_SB_OP_CLASS_GATE, class) == 0
                && kind != 10;
        }
        let shift = shift && shift_pressed(h, modifiers);
        h.send(EE_SCREENS_SB_SEND_REMOVE, shift as i64, 0);
    }
    h.o(EE_SCREENS_SB_OP_BASE_BUTTON_UP);
}

/// Iced already hit-tested the slot. A right click executes commands just like a left click,
/// but cancels queued research. Don't re-read the toolkit's pointer or keyboard state.
pub(crate) fn dispatch_hud_click(host: &mut impl ButtonHost, right_button: bool, shift: bool) {
    let modifiers = ClickModifiers { shift: Some(shift) };
    if right_button {
        let mut h = Ops(host);
        if h.o(EE_SCREENS_SB_OP_IS_COMMAND) == 0 {
            cancel_tech(&mut h, modifiers);
            return;
        }
    }
    button_up_with_modifiers(host, modifiers);
}

/// The target bound by the command panel when a slot is shown. Identifiers only, so a click
/// can outlive the copy of the icon and never borrows the button or its tech node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandTarget {
    Button(u32),
    Research(Research),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Research {
    pub(crate) technology: i32,
    pub(crate) unit_id: u32,
    pub(crate) unit_type: u32,
}

#[cfg(not(test))]
pub(crate) use live::{dispatch_live_click, hud_command_help, refresh_commands};

#[cfg(not(test))]
mod live {
    use super::*;
    use crate::iced_ui::hud::CommandFace;
    use crate::iced_ui::hud_model;
    use crate::screens::{main_form_ffi, tk_direct, ui14a_direct as game, ui15a_direct, uit_direct, uit_globals};

    struct LiveHost<'a> {
        call: *mut core::ffi::c_void,
        target: CommandTarget,
        last_error: &'a mut u32,
        face: CommandFace,
    }
    impl ButtonHost for LiveHost<'_> {
        fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
            use CommandTarget::{Button, Research};
            match (op, self.target) {
                (EE_SCREENS_SB_OP_IS_COMMAND, target) => return i64::from(matches!(target, Button(_))),
                (EE_SCREENS_SB_OP_BUTTON, Button(index)) => return i64::from(index),
                (EE_SCREENS_SB_OP_BUTTON, Research(_)) => return 0,
                // Hover and pressed styling belong to the Iced button. CopyData decides only
                // whether the object contributes a face and whether that face is dithered.
                (EE_SCREENS_SB_OP_STATE | EE_SCREENS_SB_OP_BITMAPS | EE_SCREENS_SB_OP_BASE_COPY_DATA, _) => {}
                (EE_SCREENS_SB_OP_SET_SHOW_COUNT, _) => {}
                (EE_SCREENS_SB_OP_HAS_OBJECT, _) => return i64::from(self.face.icon_id.is_some()),
                (EE_SCREENS_SB_OP_ICON, _) => {
                    if a == i64::from(command_panel::EE_SCREENS_BUTTON_ICON_NONE) {
                        self.face.icon_id = None;
                        self.face.disabled = false;
                    }
                }
                (EE_SCREENS_SB_OP_SET_AVAILABLE, _) => self.face.disabled = a == 0,
                (EE_SCREENS_SB_OP_COUNT, _) => return i64::from(self.face.queue_count),
                (EE_SCREENS_SB_OP_NODE_CALAMITY, Research(r)) => {
                    return uit_direct::sbt_node_calamity(game::research_node(r.technology))
                }
                (EE_SCREENS_SB_OP_NODE_PRESENT, Research(r)) => {
                    return i64::from(game::research_node(r.technology) != 0)
                }
                (EE_SCREENS_SB_OP_NODE_NAME_ID, Research(r)) => {
                    return uit_direct::sbt_node_name_id(game::research_node(r.technology))
                }
                (EE_SCREENS_SB_OP_CAN_PRODUCE_QUIET, Research(r)) => return i64::from(game::can_produce_quiet(r)),
                (EE_SCREENS_SB_OP_HELP_TEXT, Button(index)) if a == EE_SCREENS_SB_TEXT_OBJECT_HOT_KEY => {
                    let key = game::mg_object_hot_key(index);
                    if key == 0 {
                        return -1;
                    }
                    ui15a_direct::sbt_hot_key_name(self.call as usize, key);
                    return tk_direct::sbt_text_length(self.call as usize);
                }
                (EE_SCREENS_SB_OP_HELP_TEXT, Research(r)) if a == EE_SCREENS_SB_TEXT_NODE_HOT_KEY => {
                    let key = uit_globals::sbt_node_hot_key(game::research_node(r.technology));
                    if key == 0 {
                        return -1;
                    }
                    ui15a_direct::sbt_hot_key_name(self.call as usize, key);
                    return tk_direct::sbt_text_length(self.call as usize);
                }
                (EE_SCREENS_SB_OP_HELP_TEXT, Research(r)) if a == EE_SCREENS_SB_TEXT_COST => {
                    game::hud_node_cost(self.call as usize, r);
                    return tk_direct::sbt_text_length(self.call as usize);
                }
                (EE_SCREENS_SB_OP_SHOW_CANCEL, _) => {
                    hud_model::record_visible(crate::iced_ui::hud::CTL_CANCEL_UI_MODE, true);
                }
                (EE_SCREENS_SB_OP_TIME, _) => return ee_base::time::ee_time_get() as i64,
                (EE_SCREENS_SB_OP_LAST_ERROR, _) => return i64::from(*self.last_error),
                (EE_SCREENS_SB_OP_SET_LAST_ERROR, _) => *self.last_error = a as u32,
                // The command panel's base buttons have no release sound. The widget owns its press.
                (EE_SCREENS_SB_OP_BASE_BUTTON_UP, _) => {}
                (EE_SCREENS_SB_OP_START_FLARE, _) => main_form_ffi::ee_screens_main_form_start(self.call, 3, 0),
                (EE_SCREENS_SB_OP_START_PATROL, _) => main_form_ffi::ee_screens_main_form_start(self.call, 4, 0),
                (
                    EE_SCREENS_SB_OP_START_GATE | EE_SCREENS_SB_OP_START_WALL | EE_SCREENS_SB_OP_START_CALAMITY,
                    Research(r),
                ) => {
                    let mode = match op {
                        EE_SCREENS_SB_OP_START_GATE => 0,
                        EE_SCREENS_SB_OP_START_WALL => 1,
                        _ => 2,
                    };
                    main_form_ffi::ee_screens_main_form_start(self.call, mode, i64::from(r.technology));
                }
                (EE_SCREENS_SB_OP_BUILD_UNIT, Research(r)) => {
                    main_form_ffi::ee_screens_main_form_build_unit(
                        self.call,
                        i64::from(r.unit_id),
                        i64::from(r.technology),
                    );
                }
                (EE_SCREENS_SB_OP_NODE_KIND, Research(r)) => {
                    return uit_direct::sbt_node_kind(game::research_node(r.technology))
                }
                (EE_SCREENS_SB_OP_NODE_CLASS, Research(r)) => {
                    return uit_direct::sbt_node_class(game::research_node(r.technology))
                }
                (EE_SCREENS_SB_OP_NODE_MAKES_UNIT, Research(r)) => {
                    return uit_direct::sbt_node_makes_unit(game::research_node(r.technology))
                }
                (EE_SCREENS_SB_OP_NODE_CONTAINS, Research(r)) => {
                    return i64::from(game::sbt_node_contains(game::research_node(r.technology), a))
                }
                (EE_SCREENS_SB_OP_CALAMITY_COST, Research(r)) => {
                    let calamity = ui15a_direct::sbt_node_calamity_class(game::research_node(r.technology));
                    return if calamity == 0 { 0 } else { game::sbt_calamity_cost(calamity) };
                }
                (EE_SCREENS_SB_OP_CAN_PRODUCE, Research(r)) => {
                    return i64::from(game::can_produce_research(self.call as usize, r, a))
                }
                (EE_SCREENS_SB_OP_SEND, Research(r)) if a == EE_SCREENS_SB_SEND_RESEARCH => {
                    game::send_research(r.unit_id, r.technology, b != 0)
                }
                (EE_SCREENS_SB_OP_SEND, Research(r)) if a == EE_SCREENS_SB_SEND_REMOVE => {
                    game::send_remove_research(r.unit_id, r.technology, b != 0)
                }
                _ => return crate::screens::status_button_ffi::ee_screens_status_button_op(self.call, op, a, b, c),
            }
            0
        }
    }

    pub(crate) fn dispatch_live_click(
        form: *mut core::ffi::c_void,
        target: CommandTarget,
        last_error: &mut u32,
        right_button: bool,
        shift: bool,
    ) {
        game::with_form_call(form, |call| {
            dispatch_hud_click(
                &mut LiveHost { call, target, last_error, face: CommandFace::default() },
                right_button,
                shift,
            )
        });
    }

    pub(crate) fn hud_command_help(target: CommandTarget) -> String {
        game::with_form_call(crate::screens::ui_objects::main_game_form(), |call| {
            let text = help_bytes(&mut LiveHost { call, target, last_error: &mut 0, face: CommandFace::default() });
            String::from_utf8_lossy(&text).into_owned()
        })
    }

    /// Reuse the current form call after its group refresh. Do all game queries outside
    /// the mailbox lock, then publish the command panel as one update.
    pub(crate) fn refresh_commands(call: *mut core::ffi::c_void) {
        let mut buttons = hud_model::command_snapshot();
        for (_, target, face) in &mut buttons {
            face.icon_id = game::command_icon(*target);
            let mut host = LiveHost { call, target: *target, last_error: &mut 0, face: *face };
            copy_data(&mut host);
            *face = host.face;
        }
        hud_model::publish_commands(buttons);
    }
}

/// The help text's held text = a text of kind a (`EE_SCREENS_SB_TEXT_*`) with b; its length in bytes, -1 when there is
/// none (a button without a hot key).
pub const EE_SCREENS_SB_OP_HELP_TEXT: u32 = 65;
/// The held text's bytes copied to a (b bytes at most); its length.
pub const EE_SCREENS_SB_OP_HELP_TEXT_READ: u32 = 66;
/// The help string = the b bytes at a (UTF-8).
pub const EE_SCREENS_SB_OP_HELP_OUT: u32 = 67;
/// `EEGetTradePrice(current player, a, b != 0)`.
pub const EE_SCREENS_SB_OP_TRADE_PRICE: u32 = 68;
/// The selected group's unit a exists and its class is a priest.
pub const EE_SCREENS_SB_OP_UNIT_PRIEST: u32 = 69;
/// `EEGetConversionCost` of the selected group's unit a.
pub const EE_SCREENS_SB_OP_CONVERSION_COST: u32 = 70;
/// The button's tech tree node exists.
pub const EE_SCREENS_SB_OP_NODE_PRESENT: u32 = 71;
/// The node's `mData->mNameID`.
pub const EE_SCREENS_SB_OP_NODE_NAME_ID: u32 = 72;
/// The current player's upgrade of the class at table index a has a name.
pub const EE_SCREENS_SB_OP_CLASS_UPGRADE_NAMED: u32 = 73;
/// The class at table index a's `GetPopulationCost()`.
pub const EE_SCREENS_SB_OP_CLASS_POPULATION: u32 = 74;
/// The class at table index a's `mNameStringID`.
pub const EE_SCREENS_SB_OP_CLASS_NAME_ID: u32 = 75;

/// `gResource->GetString(b)`.
pub const EE_SCREENS_SB_TEXT_STRING: i64 = 1;
/// The command's button object's hot key's name (none without an object or hot key).
pub const EE_SCREENS_SB_TEXT_OBJECT_HOT_KEY: i64 = 2;
/// The node's hot key's name (none without one).
pub const EE_SCREENS_SB_TEXT_NODE_HOT_KEY: i64 = 3;
/// The current player's upgrade name of the class at table index b.
pub const EE_SCREENS_SB_TEXT_UPGRADE_NAME: i64 = 4;
/// The node's `GetCostString(mUnitType, 1.0f)`.
pub const EE_SCREENS_SB_TEXT_COST: i64 = 5;

/// `IDS_TRADE_BUY`, `IDS_TRADE_SELL`, `IDS_TRADE_FOR`, `IDS_RESOURCE_NAME_BASE`, `IDS_RESOURCE_NAME_GOLD`,
/// `IDS_IMPROVEMENT_POWER`, `IDS_POP_COST`.
pub const EE_SCREENS_SB_IDS_TRADE_BUY: i64 = 5538;
pub const EE_SCREENS_SB_IDS_TRADE_SELL: i64 = 5539;
pub const EE_SCREENS_SB_IDS_TRADE_FOR: i64 = 5540;
pub const EE_SCREENS_SB_IDS_RESOURCE_NAME_BASE: i64 = 30114;
pub const EE_SCREENS_SB_IDS_RESOURCE_NAME_GOLD: i64 = 30119;
pub const EE_SCREENS_SB_IDS_IMPROVEMENT_POWER: i64 = 30024;
pub const EE_SCREENS_SB_IDS_POP_COST: i64 = 30469;

impl<H: ButtonHost> Ops<'_, H> {
    /// A text of `kind` with `arg`, `None` when there is none.
    fn text(&mut self, kind: i64, arg: i64) -> Option<Vec<u8>> {
        let len = self.0.op(EE_SCREENS_SB_OP_HELP_TEXT, kind, arg, 0);
        if len < 0 {
            return None;
        }
        let mut out = vec![0u8; len as usize];
        self.0.op(EE_SCREENS_SB_OP_HELP_TEXT_READ, out.as_mut_ptr() as i64, len, 0);
        Some(out)
    }
    fn string(&mut self, id: i64) -> Vec<u8> {
        self.text(EE_SCREENS_SB_TEXT_STRING, id).unwrap_or_default()
    }
}

/// `" (" + name + ")"` after `out` when there is a non-empty hot key name.
fn hot_key(out: &mut Vec<u8>, name: Option<Vec<u8>>) {
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        out.extend_from_slice(b" (");
        out.extend_from_slice(&name);
        out.push(b')');
    }
}

/// `EEUIFMGStatusButton::GetHelpString` (0x26ebdf): the tooltip, handed to the host (`EE_SCREENS_SB_OP_HELP_OUT`);
/// always true. A command: the market's trade and its price, or the command's help (a priest's conversion cost for
/// the flares), then its hot key. A technology: the name, the cost (a calamity's power), the population cost, the
/// unit's name, the hot key.
pub fn help_string(host: &mut impl ButtonHost) -> bool {
    let out = help_bytes(host);
    host.op(EE_SCREENS_SB_OP_HELP_OUT, out.as_ptr() as i64, out.len() as i64, 0);
    true
}

fn help_bytes(host: &mut impl ButtonHost) -> Vec<u8> {
    let mut h = Ops(host);
    let mut out: Vec<u8> = Vec::new();
    if h.o(EE_SCREENS_SB_OP_IS_COMMAND) != 0 {
        let button = h.o(EE_SCREENS_SB_OP_BUTTON) as u32;
        if (0x5dc..=0x5e3).contains(&button) {
            // the decode's outputs, resource * 2 + sell, whether it accepted the button or not (b 1)
            let decoded = h.0.op(EE_SCREENS_SB_OP_DECODE_TRADE, button as i64, 1, 0);
            let (resource, sell) = (decoded >> 1, decoded & 1 != 0);
            let name = h.string(if sell { EE_SCREENS_SB_IDS_TRADE_SELL } else { EE_SCREENS_SB_IDS_TRADE_BUY });
            let price = h.0.op(EE_SCREENS_SB_OP_TRADE_PRICE, resource, sell as i64, 0) as i32;
            let cost = h.string(resource + EE_SCREENS_SB_IDS_RESOURCE_NAME_BASE);
            // "%s %d %s"
            out.extend_from_slice(&name);
            out.extend_from_slice(b" 100 ");
            out.extend_from_slice(&cost);
            let cost = h.string(EE_SCREENS_SB_IDS_TRADE_FOR);
            out.push(b' ');
            out.extend_from_slice(&cost);
            let cost = h.string(EE_SCREENS_SB_IDS_RESOURCE_NAME_GOLD);
            // " %ld %s"
            out.extend_from_slice(format!(" {price} ").as_bytes());
            out.extend_from_slice(&cost);
        } else {
            out = h.string(command_panel::command_help_string(button) as i64);
            if command_panel::command_help_priest(button)
                && h.a(EE_SCREENS_SB_OP_GROUP_COUNT, 0) > 0
                && h.a(EE_SCREENS_SB_OP_UNIT_PRIEST, 0) != 0
            {
                out.extend_from_slice(b": ");
                let power = h.string(EE_SCREENS_SB_IDS_IMPROVEMENT_POWER);
                out.extend_from_slice(&power);
                out.extend_from_slice(b": ");
                let cost = h.a(EE_SCREENS_SB_OP_CONVERSION_COST, 0) as i32;
                out.extend_from_slice(cost.to_string().as_bytes());
            }
        }
        let name = h.text(EE_SCREENS_SB_TEXT_OBJECT_HOT_KEY, 0);
        hot_key(&mut out, name);
    } else if h.o(EE_SCREENS_SB_OP_NODE_PRESENT) != 0 {
        let index = h.o(EE_SCREENS_SB_OP_NODE_CLASS);
        let has_class = index > 0 && h.a(EE_SCREENS_SB_OP_CLASS_PRESENT, index) != 0;
        let (named, population) = if has_class {
            let named = h.a(EE_SCREENS_SB_OP_CLASS_UPGRADE_NAMED, index) != 0;
            (named, h.a(EE_SCREENS_SB_OP_CLASS_POPULATION, index) as i32)
        } else {
            (false, 0)
        };
        let kind = h.o(EE_SCREENS_SB_OP_NODE_KIND) as i32;
        let calamity_cost = if kind == 5 { h.o(EE_SCREENS_SB_OP_CALAMITY_COST) as i32 } else { 0 };
        let makes_unit = h.o(EE_SCREENS_SB_OP_NODE_MAKES_UNIT) != 0;
        let name_id = h.o(EE_SCREENS_SB_OP_NODE_NAME_ID) as i32;
        let plan = command_panel::tech_help(has_class, named, population, kind, calamity_cost, makes_unit, name_id);
        out = match plan.name {
            1 => h.text(EE_SCREENS_SB_TEXT_UPGRADE_NAME, index).unwrap_or_default(),
            0 => {
                let id = h.a(EE_SCREENS_SB_OP_CLASS_NAME_ID, index);
                h.string(id)
            }
            // "%s"
            _ => h.string(name_id as i64),
        };
        out.extend_from_slice(b": ");
        if plan.power {
            let power = h.string(EE_SCREENS_SB_IDS_IMPROVEMENT_POWER);
            out.extend_from_slice(&power);
            out.extend_from_slice(format!(": {calamity_cost}").as_bytes());
        } else {
            let cost = h.text(EE_SCREENS_SB_TEXT_COST, 0).unwrap_or_default();
            out.extend_from_slice(&cost);
        }
        if plan.population {
            // " %s: %ld" of the (unsigned long) count
            let pop = h.string(EE_SCREENS_SB_IDS_POP_COST);
            out.push(b' ');
            out.extend_from_slice(&pop);
            out.extend_from_slice(format!(": {}", population as u32 as i32).as_bytes());
        }
        if plan.unit_name {
            let name = h.string(name_id as i64);
            out.push(b' ');
            out.extend_from_slice(&name);
        }
        let name = h.text(EE_SCREENS_SB_TEXT_NODE_HOT_KEY, 0);
        hot_key(&mut out, name);
    }
    out
}

// ---- the button's ops over the main game form's host (status_button_ffi.rs)

/// The form's host's status button ops: `EE_SCREENS_MF_OP_SB + EE_SCREENS_SB_OP_*`.
pub const EE_SCREENS_MF_OP_SB: u32 = 256;

/// `kResourceGold` (`mResourceCaps`' index).
pub const EE_SCREENS_SB_RESOURCE_GOLD: i64 = 5;

/// `EEDecodeTradeButton` (0x26ddb7): a market button (0x5dc..=0x5e3: buy food, wood, stone, gold, then sell them)
/// as its resource (`mResourceCaps`' index: 2, 3, 4, 6) and whether it sells; `None` for the others.
pub fn decode_trade(button: i64) -> Option<(i64, bool)> {
    if !(0x5dc..=0x5e3).contains(&button) {
        return None;
    }
    let k = button - 0x5dc;
    Some(([2, 3, 4, 6][(k & 3) as usize], k > 3))
}

/// One button op as the form's ops over `form` (the form's host): the shared ones as the form's own, the others as
/// its status button part.
pub fn form_op(
    form: &mut impl FnMut(u32, i64, i64, &mut EeScreensMainFormIo) -> i64,
    op: u32,
    a: i64,
    b: i64,
    c: i64,
) -> i64 {
    let mut io = EeScreensMainFormIo::default();
    match op {
        EE_SCREENS_SB_OP_POINTER => form(EE_SCREENS_MF_OP_MD_POINTER, a, 0, &mut io),
        EE_SCREENS_SB_OP_UI_STATE => form(EE_SCREENS_MF_OP_MD_UI_STATE, a, 0, &mut io),
        EE_SCREENS_SB_OP_LOCK_CURSOR => {
            // (the set answers the field; the button's op answers nothing)
            form(EE_SCREENS_MF_OP_SET_FIELD, EE_SCREENS_MF_FIELD_CURSOR_LOCKED, 1, &mut io);
            0
        }
        EE_SCREENS_SB_OP_REFRESH_GROUP => form(EE_SCREENS_MF_OP_REFRESH_MAIN_FORM, 0, 0, &mut io),
        EE_SCREENS_SB_OP_SOUND => form(EE_SCREENS_MF_OP_PLAY_SOUND, a, 0, &mut io),
        EE_SCREENS_SB_OP_PANEL => {
            form(EE_SCREENS_MF_OP_MAIN_ENTITY_GROUP, a, (c != 0) as i64, &mut io);
            form(EE_SCREENS_MF_OP_MAIN_BACKGROUND, b, (c != 0) as i64, &mut io)
        }
        EE_SCREENS_SB_OP_FIRST_SELECTED => form(EE_SCREENS_MF_OP_MD_FIRST, 0, 0, &mut io) & 1,
        EE_SCREENS_SB_OP_CHAT_REASON => form(EE_SCREENS_MF_OP_CHAT_LOG_ERROR, 0, 0, &mut io),
        EE_SCREENS_SB_OP_REASON_STRING => form(EE_SCREENS_MF_OP_TEXT_STRING, a, 0, &mut io),
        EE_SCREENS_SB_OP_HELP_TEXT_READ => form(EE_SCREENS_MF_OP_TEXT_GET, b, a, &mut io),
        EE_SCREENS_SB_OP_DECODE_TRADE => match decode_trade(a) {
            Some((resource, sell)) => resource * 2 + sell as i64,
            // (the original's outputs are unset then; the presses ask only the market's buttons)
            None => {
                if b == 0 {
                    -1
                } else {
                    0
                }
            }
        },
        EE_SCREENS_SB_OP_CAN_AFFORD_TRADE => match decode_trade(a) {
            // 100 of the resource to sell, or the gold the purchase costs (the price first)
            Some((resource, true)) => (form(EE_SCREENS_MF_OP_RESOURCE, resource - 2, 0, &mut io) >= 100) as i64,
            Some((resource, false)) => {
                io.n[0] = 0;
                let cost = form(EE_SCREENS_MF_OP_SB + EE_SCREENS_SB_OP_TRADE_PRICE, resource, 0, &mut io);
                (form(EE_SCREENS_MF_OP_RESOURCE, EE_SCREENS_SB_RESOURCE_GOLD - 2, 0, &mut io) >= cost) as i64
            }
            None => 0,
        },
        _ => {
            io.n[0] = c;
            form(EE_SCREENS_MF_OP_SB + op, a, b, &mut io)
        }
    }
}

#[cfg(test)]
mod form_tests {

    use super::*;

    /// Each button op's form ops: (op, a, b, io.n[0]) in order, and the answer (each form op answers op * 10 + 3).
    fn ops(op: u32, a: i64, b: i64, c: i64) -> (Vec<(u32, i64, i64, i64)>, i64) {
        let mut log = Vec::new();
        let r = form_op(
            &mut |op, a, b, io| {
                log.push((op, a, b, io.n[0]));
                op as i64 * 10 + 3
            },
            op,
            a,
            b,
            c,
        );
        (log, r)
    }

    #[test]
    fn shared_ops_are_the_forms() {
        assert_eq!(ops(EE_SCREENS_SB_OP_POINTER, 7, 0, 0).0, [(EE_SCREENS_MF_OP_MD_POINTER, 7, 0, 0)]);
        assert_eq!(ops(EE_SCREENS_SB_OP_UI_STATE, 0x15, 0, 0).0, [(EE_SCREENS_MF_OP_MD_UI_STATE, 0x15, 0, 0)]);
        assert_eq!(
            ops(EE_SCREENS_SB_OP_LOCK_CURSOR, 0, 0, 0).0,
            [(EE_SCREENS_MF_OP_SET_FIELD, EE_SCREENS_MF_FIELD_CURSOR_LOCKED, 1, 0)]
        );
        assert_eq!(ops(EE_SCREENS_SB_OP_REFRESH_GROUP, 0, 0, 0).0, [(EE_SCREENS_MF_OP_REFRESH_MAIN_FORM, 0, 0, 0)]);
        assert_eq!(ops(EE_SCREENS_SB_OP_SOUND, 0x208, 0, 0).0, [(EE_SCREENS_MF_OP_PLAY_SOUND, 0x208, 0, 0)]);
        assert_eq!(
            ops(EE_SCREENS_SB_OP_PANEL, 9, 0x97, 2).0,
            [(EE_SCREENS_MF_OP_MAIN_ENTITY_GROUP, 9, 1, 0), (EE_SCREENS_MF_OP_MAIN_BACKGROUND, 0x97, 1, 0)]
        );
        assert_eq!(
            ops(EE_SCREENS_SB_OP_PANEL, 8, 0x98, 0).0,
            [(EE_SCREENS_MF_OP_MAIN_ENTITY_GROUP, 8, 0, 0), (EE_SCREENS_MF_OP_MAIN_BACKGROUND, 0x98, 0, 0)]
        );
        // MD_FIRST answers found | non-null << 1: the button's op keeps the found bit
        let first = EE_SCREENS_MF_OP_MD_FIRST as i64 * 10 + 3;
        assert_eq!(
            ops(EE_SCREENS_SB_OP_FIRST_SELECTED, 0, 0, 0),
            (vec![(EE_SCREENS_MF_OP_MD_FIRST, 0, 0, 0)], first & 1)
        );
        assert_eq!(ops(EE_SCREENS_SB_OP_CHAT_REASON, 0, 0, 0).0, [(EE_SCREENS_MF_OP_CHAT_LOG_ERROR, 0, 0, 0)]);
        assert_eq!(ops(EE_SCREENS_SB_OP_REASON_STRING, 10062, 0, 0).0, [(EE_SCREENS_MF_OP_TEXT_STRING, 10062, 0, 0)]);
        // the read's (destination, capacity) are TEXT_GET's (capacity, destination)
        assert_eq!(ops(EE_SCREENS_SB_OP_HELP_TEXT_READ, 0x1000, 12, 0).0, [(EE_SCREENS_MF_OP_TEXT_GET, 12, 0x1000, 0)]);
    }

    /// The button op's answer over a form host answering `answer(op, a)`.
    fn answered(op: u32, a: i64, answer: impl Fn(u32, i64) -> i64) -> i64 {
        form_op(&mut |op, a, _, _| answer(op, a), op, a, 0, 0)
    }

    #[test]
    fn the_boundaries() {
        // 100 to sell is enough; the gold equal to the price is enough
        assert_eq!(answered(EE_SCREENS_SB_OP_CAN_AFFORD_TRADE, 0x5e0, |_, _| 100), 1);
        assert_eq!(answered(EE_SCREENS_SB_OP_CAN_AFFORD_TRADE, 0x5e0, |_, _| 99), 0);
        assert_eq!(answered(EE_SCREENS_SB_OP_CAN_AFFORD_TRADE, 0x5dc, |_, _| 70), 1);
        let price = EE_SCREENS_MF_OP_SB + EE_SCREENS_SB_OP_TRADE_PRICE;
        assert_eq!(answered(EE_SCREENS_SB_OP_CAN_AFFORD_TRADE, 0x5dc, |op, _| if op == price { 71 } else { 70 }), 0);
        // a unit found but not answered true: not found
        assert_eq!(answered(EE_SCREENS_SB_OP_FIRST_SELECTED, 0, |_, _| 2), 0);
        assert_eq!(answered(EE_SCREENS_SB_OP_FIRST_SELECTED, 0, |_, _| 3), 1);
    }

    #[test]
    fn the_market_buttons() {
        assert_eq!(decode_trade(0x5db), None);
        assert_eq!(decode_trade(0x5e4), None);
        let all: Vec<_> = (0x5dc..=0x5e3).map(|b| decode_trade(b).unwrap()).collect();
        assert_eq!(all, [(2, false), (3, false), (4, false), (6, false), (2, true), (3, true), (4, true), (6, true)]);
        assert_eq!(ops(EE_SCREENS_SB_OP_DECODE_TRADE, 0x5e1, 0, 0), (vec![], 7));
        assert_eq!(ops(EE_SCREENS_SB_OP_DECODE_TRADE, 7, 0, 0), (vec![], -1));
        assert_eq!(ops(EE_SCREENS_SB_OP_DECODE_TRADE, 7, 1, 0), (vec![], 0));
        // each form op answers op * 10 + 3: the resource (63 * 10 + 3) against 100, against the price
        let sell = ops(EE_SCREENS_SB_OP_CAN_AFFORD_TRADE, 0x5e3, 0, 0);
        assert_eq!(sell, (vec![(EE_SCREENS_MF_OP_RESOURCE, 4, 0, 0)], 1));
        let buy = ops(EE_SCREENS_SB_OP_CAN_AFFORD_TRADE, 0x5dd, 0, 0);
        assert_eq!(
            buy.0,
            [(EE_SCREENS_MF_OP_SB + EE_SCREENS_SB_OP_TRADE_PRICE, 3, 0, 0), (EE_SCREENS_MF_OP_RESOURCE, 3, 0, 0)]
        );
        assert_eq!(
            buy.1,
            ((EE_SCREENS_MF_OP_RESOURCE as i64 * 10 + 3)
                >= ((EE_SCREENS_MF_OP_SB + EE_SCREENS_SB_OP_TRADE_PRICE) as i64 * 10 + 3)) as i64
        );
        assert_eq!(ops(EE_SCREENS_SB_OP_CAN_AFFORD_TRADE, 1, 0, 0), (vec![], 0));
    }

    #[test]
    fn the_others_are_the_forms_button_part() {
        let shared = [
            EE_SCREENS_SB_OP_POINTER,
            EE_SCREENS_SB_OP_UI_STATE,
            EE_SCREENS_SB_OP_LOCK_CURSOR,
            EE_SCREENS_SB_OP_REFRESH_GROUP,
            EE_SCREENS_SB_OP_SOUND,
            EE_SCREENS_SB_OP_PANEL,
            EE_SCREENS_SB_OP_FIRST_SELECTED,
            EE_SCREENS_SB_OP_CHAT_REASON,
            EE_SCREENS_SB_OP_REASON_STRING,
            EE_SCREENS_SB_OP_HELP_TEXT_READ,
            EE_SCREENS_SB_OP_DECODE_TRADE,
            EE_SCREENS_SB_OP_CAN_AFFORD_TRADE,
        ];
        for op in (1..=EE_SCREENS_SB_OP_CLASS_NAME_ID).filter(|op| !shared.contains(op)) {
            let (log, r) = ops(op, -5, 6, 77);
            assert_eq!(log, [(EE_SCREENS_MF_OP_SB + op, -5, 6, 77)], "op {op}");
            assert_eq!(r, (EE_SCREENS_MF_OP_SB + op) as i64 * 10 + 3);
        }
    }
}

#[cfg(test)]
mod tests;
