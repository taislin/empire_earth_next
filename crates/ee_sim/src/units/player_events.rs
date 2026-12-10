//! A player's events (`EEPPlayerEventList` and `EEPPlayerEvent`, EEPPlayerEventList.cpp 0x56e5b9..0x56eea6,
//! EEPPlayerEvent.cpp 0x56e1a2..0x56e5b9): the alerts at a map location (1 under attack, 2 a garrison's message, 3 a
//! flare) with their time left, as one Rust object the C++ list holds (`mList`). Every decision is here: the event
//! made or folded into a recent one of its type near it, the newest first, the local player's sound, mini-map ping
//! and chat text, the ping's and the events' timers, the attack event's sight shared at its location while it is
//! active (on, then off five seconds after it started and when it ends), the trim of expired events past 15, the
//! next event to jump to, the saved game's Load and Save. The C++ host does the world's parts: the sight and the
//! local view at the location, whether the player is the local one, the alert sounds, the ping, the chat text.
//!
//! The current event (`mCurrent`, a pointer in the original) is an event's serial number here; the original could
//! compare it with a deleted event's address, which a serial does the same way.
//!
//! Kept: the duration (5 s for type 2, else 15 s), the fold distance (squared 110), the new event made and announced
//! before the old one is looked at, an old event replaced only once it has expired (else the new one stays
//! silently), the event saved counts, an event's failed load pushed anyway and the loop going on. Defined where the
//! original was not: a count or coordinates read from a short file start at 0 (the original's were uninitialised).
//!
//! Determinism: the original's `float` operations in order, no random draw. The host never calls back into the list.

#![allow(clippy::unnecessary_cast)]

use std::collections::VecDeque;
use std::ffi::c_void;

use crate::world::unit_class_fields::SoundObjectHandle;
use crate::world::unit_fields::EeCxxSoundInstance;

use crate::units::player_events_split::{
    EE_UNITS_EVENTS_SOUNDS, EE_UNITS_EVENTS_X_CURRENT_SET, EE_UNITS_EVENTS_X_HAS_CURRENT, EE_UNITS_EVENTS_X_HAS_PLAYED,
    EE_UNITS_EVENTS_X_HAS_SOUND,
};
use crate::units::player_save::{
    EeUnitsPlayerSaveFn, EeUnitsPlayerSaveIo, EE_UNITS_PLAYER_SAVE_READ_BOOL, EE_UNITS_PLAYER_SAVE_READ_FLOAT,
    EE_UNITS_PLAYER_SAVE_READ_LONG, EE_UNITS_PLAYER_SAVE_READ_ULONG, EE_UNITS_PLAYER_SAVE_WRITE_BOOL,
    EE_UNITS_PLAYER_SAVE_WRITE_FLOAT, EE_UNITS_PLAYER_SAVE_WRITE_LONG, EE_UNITS_PLAYER_SAVE_WRITE_ULONG,
};

/// One event (`EEPPlayerEvent`'s members).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsPlayerEvent {
    /// `mSource` (the tile the event is about: the camera jumps there)
    pub source_x: i32,
    pub source_y: i32,
    /// `mLocation` (an attack: the attacker's tile, where the sight is shared)
    pub x: i32,
    pub y: i32,
    /// `mType`
    pub kind: i32,
    /// `mTimeRemaining` (ms)
    pub time: f32,
    /// `mTextID` (-1 none)
    pub text: i32,
    /// `mActive`
    pub active: bool,
}

impl Default for EeUnitsPlayerEvent {
    /// `Reset`: no type, no time, both locations off the map, inactive, no text.
    fn default() -> Self {
        EeUnitsPlayerEvent {
            source_x: -10000,
            source_y: -10000,
            x: -10000,
            y: -10000,
            kind: 0,
            time: 0.0,
            text: -1,
            active: false,
        }
    }
}

// ---- the host's operations (the event passed with each)
/// the sight at the event's location on for the player (`AddSharedSightAt`), and the local player's mini-map cell and
/// terrain tile when it sees the player's sight
pub const EE_UNITS_EVENTS_SHOW: i32 = 1;
/// the same off (`RemoveSharedSightAt`, `CountCellOff`, `DereferenceTile`)
pub const EE_UNITS_EVENTS_HIDE: i32 = 2;
/// 1 when the player is the local player
pub const EE_UNITS_EVENTS_IS_LOCAL: i32 = 3;
/// 1 while the last alert sound plays
pub const EE_UNITS_EVENTS_PLAYING: i32 = 4;
/// the alert sound of the event's type played (and kept as the one playing)
pub const EE_UNITS_EVENTS_SOUND: i32 = 5;
/// the mini map pings the event's source
pub const EE_UNITS_EVENTS_PING: i32 = 6;
/// the event's text into the chat log
pub const EE_UNITS_EVENTS_TEXT: i32 = 7;
/// the local mini map's ping off
pub const EE_UNITS_EVENTS_STOP_PING: i32 = 8;

/// The list's C++ side: one call per operation.
pub trait EventHost {
    /// Whether the call has a player (the destructor's clear has none: the events are dropped without the world).
    fn has_player(&self) -> bool;
    fn op(&mut self, op: i32, event: &EeUnitsPlayerEvent) -> i32;
}

/// The duration of an event's type (`GetDuration`).
pub fn duration(kind: i32) -> f32 {
    if kind == 2 {
        5000.0
    } else {
        15000.0
    }
}

/// The events (`EEPPlayerEventList`'s state).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EeUnitsPlayerEvents {
    /// the events, the newest first, each with its serial number
    pub events: VecDeque<(u64, EeUnitsPlayerEvent)>,
    /// `mPingTimeLeft`
    pub ping: f32,
    /// `mCurrent`'s serial number
    pub current: Option<u64>,
    /// `mNextIndex`
    pub next_index: u32,
    serial: u64,
}

/// `Activate`: an attack event shares its location's sight.
fn activate<H: EventHost + ?Sized>(h: &mut H, e: &mut EeUnitsPlayerEvent) {
    if e.kind != 1 {
        return;
    }
    h.op(EE_UNITS_EVENTS_SHOW, e);
    e.active = true;
}

/// `Deactivate`: an active attack event stops sharing it (without a player, the flag only).
fn deactivate<H: EventHost + ?Sized>(h: &mut H, e: &mut EeUnitsPlayerEvent) {
    if h.has_player() {
        if e.kind != 1 || !e.active {
            return;
        }
        h.op(EE_UNITS_EVENTS_HIDE, e);
    }
    e.active = false;
}

/// `Reactivate`.
fn reactivate<H: EventHost + ?Sized>(h: &mut H, e: &mut EeUnitsPlayerEvent) {
    e.active = false;
    activate(h, e);
}

/// `Update`: the time counted down; an attack event's sight ends five seconds after it started and when it expires.
fn update<H: EventHost + ?Sized>(h: &mut H, e: &mut EeUnitsPlayerEvent, elapsed: f32) {
    if e.kind == 1 {
        let warning = duration(1) - 5000.0;
        if warning < e.time && e.time - elapsed < warning {
            deactivate(h, e);
        }
    }
    if e.time >= 0.0 {
        e.time -= elapsed;
    }
    if e.kind == 1 && e.time <= 0.0 && e.active {
        deactivate(h, e);
    }
}

impl EeUnitsPlayerEvents {
    /// `MakeEvent`: an event at `source` about `location`, reactivated, at the front; its serial number.
    fn make<H: EventHost + ?Sized>(
        &mut self,
        h: &mut H,
        source: (i32, i32),
        location: (i32, i32),
        kind: i32,
        text: i32,
    ) -> u64 {
        let mut e = EeUnitsPlayerEvent {
            source_x: source.0,
            source_y: source.1,
            x: location.0,
            y: location.1,
            kind,
            time: duration(kind),
            text,
            active: false,
        };
        reactivate(h, &mut e);
        self.serial += 1;
        self.events.push_front((self.serial, e));
        self.serial
    }

    /// `RemoveEvent`: the event at `at` dropped (deactivated first when asked and active).
    fn remove<H: EventHost + ?Sized>(&mut self, h: &mut H, at: usize, deactivate_it: bool) {
        if let Some((_, mut e)) = self.events.remove(at) {
            if deactivate_it && e.active {
                deactivate(h, &mut e);
            }
        }
    }

    /// `StopPing`: the local player's ping off.
    fn stop_ping<H: EventHost + ?Sized>(h: &mut H) {
        if h.op(EE_UNITS_EVENTS_IS_LOCAL, &EeUnitsPlayerEvent::default()) != 0 {
            h.op(EE_UNITS_EVENTS_STOP_PING, &EeUnitsPlayerEvent::default());
        }
    }

    /// `Announce`: for the local player, the event's alert unless one plays, then the ping (attack, flare) or the
    /// text (garrison).
    fn announce<H: EventHost + ?Sized>(&mut self, h: &mut H, e: &EeUnitsPlayerEvent) {
        if h.op(EE_UNITS_EVENTS_IS_LOCAL, e) == 0 {
            return;
        }
        let playing = h.op(EE_UNITS_EVENTS_PLAYING, e) != 0;
        if !(1..=3).contains(&e.kind) {
            return;
        }
        if !playing {
            h.op(EE_UNITS_EVENTS_SOUND, e);
        }
        if e.kind == 2 {
            h.op(EE_UNITS_EVENTS_TEXT, e);
        } else {
            h.op(EE_UNITS_EVENTS_PING, e);
            self.ping = if e.kind == 3 { 20000.0 } else { 10000.0 };
        }
    }

    /// `AddPlayerEvent`: an event of `kind` at `tile` about `from`. Unless `force`, the first event of the type within
    /// squared 110 tiles of `tile` is looked at after the new one is made: replaced (dropped) once it has expired,
    /// else the new one is kept silently; otherwise the new event becomes the current one and is announced.
    pub fn add<H: EventHost + ?Sized>(
        &mut self,
        h: &mut H,
        tile: (i32, i32),
        from: (i32, i32),
        kind: i32,
        text: i32,
        force: bool,
    ) {
        let mut found = force;
        let mut i = 0usize;
        while !found && i < self.events.len() {
            let e = &self.events[i].1;
            found = e.kind == kind && {
                let dx = e.source_x.wrapping_sub(tile.0);
                let dy = e.source_y.wrapping_sub(tile.1);
                dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) <= 110
            };
            if !found {
                i += 1;
            }
        }
        let new = self.make(h, tile, from, kind, text);
        if found && !force {
            let at = i + 1;
            let (old, old_time) = (self.events[at].0, self.events[at].1.time);
            let mut removed = false;
            if old_time <= 0.0 {
                removed = true;
                self.remove(h, at, false);
            }
            if self.current == Some(old) {
                self.current = Some(new);
            }
            if !removed {
                self.next_index = 0;
                return;
            }
        }
        self.next_index = 0;
        self.current = Some(new);
        Self::stop_ping(h);
        let e = self.events[0].1;
        self.announce(h, &e);
    }

    /// `TrimEvents`: expired events dropped from the back while there are more than 15.
    fn trim<H: EventHost + ?Sized>(&mut self, h: &mut H) {
        while self.events.len() > 15 {
            let (serial, e) = *self.events.back().expect("more than 15");
            if e.time > 0.0 {
                break;
            }
            if self.current == Some(serial) {
                self.current = None;
            }
            self.remove(h, self.events.len() - 1, false);
        }
    }

    /// `Clear`: every event dropped from the back, deactivated.
    pub fn clear<H: EventHost + ?Sized>(&mut self, h: &mut H) {
        while let Some(&(serial, _)) = self.events.back() {
            if self.current == Some(serial) {
                self.current = None;
            }
            self.remove(h, self.events.len() - 1, true);
        }
        self.current = None;
    }

    /// `ShowEvents` (`show`) or `HideEvents`: every event activated, or every active one deactivated.
    pub fn show<H: EventHost + ?Sized>(&mut self, h: &mut H, show: bool) {
        if !h.has_player() {
            return;
        }
        for (_, e) in self.events.iter_mut() {
            if show {
                activate(h, e);
            } else if e.active {
                deactivate(h, e);
            }
        }
    }

    /// `RepairEvents`: the active events reactivated.
    pub fn repair<H: EventHost + ?Sized>(&mut self, h: &mut H) {
        for (_, e) in self.events.iter_mut() {
            if e.active {
                reactivate(h, e);
            }
        }
    }

    /// `TickEvents`: the ping and every event counted down, then the trim.
    pub fn tick<H: EventHost + ?Sized>(&mut self, h: &mut H, elapsed: f32) {
        self.ping -= elapsed;
        if self.ping <= 0.0 {
            Self::stop_ping(h);
        }
        for (_, e) in self.events.iter_mut() {
            update(h, e, elapsed);
        }
        self.trim(h);
    }

    /// `GetNextEvent`: the current event, else the next of the 15 newest in turn (none without events).
    pub fn next_event(&mut self) -> Option<EeUnitsPlayerEvent> {
        if self.next_index >= 15 || self.next_index as usize >= self.events.len() {
            self.next_index = 0;
        }
        let event = if self.events.is_empty() {
            None
        } else if let Some(serial) = self.current.take() {
            self.events.iter().find(|(s, _)| *s == serial).map(|&(_, e)| e)
        } else {
            Some(self.events[self.next_index as usize].1)
        };
        self.next_index = self.next_index.wrapping_add(1);
        event
    }

    /// The capture's digest (PLST): FNV-1a 64 of the count, each event's members as words, the current event's index
    /// (-1 none), the next index and the ping.
    pub fn digest(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut word = |w: u32| {
            for b in w.to_le_bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
            }
        };
        word(self.events.len() as u32);
        let mut current: i32 = if self.current.is_none() { -1 } else { -2 };
        for (i, (serial, e)) in self.events.iter().enumerate() {
            if Some(*serial) == self.current {
                current = i as i32;
            }
            for w in [e.source_x, e.source_y, e.x, e.y, e.kind] {
                word(w as u32);
            }
            word(e.time.to_bits());
            word(e.text as u32);
            word(u32::from(e.active));
        }
        word(current as u32);
        word(self.next_index as u32);
        word(self.ping.to_bits());
        h
    }
}

/// `EEPPlayerEvent::Load`: the source, type, time, flag, location and text, each read stopping at the first error.
fn load_event<F: FnMut(i32, &mut EeUnitsPlayerSaveIo) -> i32>(e: &mut EeUnitsPlayerEvent, prim: &mut F) -> i32 {
    let long = |v: &mut i32, prim: &mut F| {
        let mut io = EeUnitsPlayerSaveIo { i: *v as i64, ..Default::default() };
        let r = prim(EE_UNITS_PLAYER_SAVE_READ_LONG, &mut io);
        *v = io.i as i32;
        r
    };
    let (mut x, mut y): (i32, i32) = (0, 0);
    let mut r = long(&mut x, prim);
    if r != 0 {
        return r;
    }
    r = long(&mut y, prim);
    (e.source_x, e.source_y) = (x, y);
    if r != 0 {
        return r;
    }
    r = long(&mut e.kind, prim);
    if r != 0 {
        return r;
    }
    let mut io = EeUnitsPlayerSaveIo { f: e.time, ..Default::default() };
    r = prim(EE_UNITS_PLAYER_SAVE_READ_FLOAT, &mut io);
    e.time = io.f;
    if r != 0 {
        return r;
    }
    let mut io = EeUnitsPlayerSaveIo { b: u8::from(e.active), ..Default::default() };
    r = prim(EE_UNITS_PLAYER_SAVE_READ_BOOL, &mut io);
    e.active = io.b != 0;
    if r != 0 {
        return r;
    }
    r = long(&mut x, prim);
    if r != 0 {
        return r;
    }
    r = long(&mut y, prim);
    (e.x, e.y) = (x, y);
    if r == 0 {
        r = long(&mut e.text, prim);
    }
    r
}

/// `EEPPlayerEventList::Load`: the count, then each event (pushed at the back whatever its load gave).
pub fn load<F: FnMut(i32, &mut EeUnitsPlayerSaveIo) -> i32>(list: &mut EeUnitsPlayerEvents, mut prim: F) -> i32 {
    let mut io = EeUnitsPlayerSaveIo::default();
    let r = prim(EE_UNITS_PLAYER_SAVE_READ_ULONG, &mut io);
    if r == 0 {
        for _ in 0..io.i as u32 {
            let mut e = EeUnitsPlayerEvent::default();
            load_event(&mut e, &mut prim);
            list.serial += 1;
            list.events.push_back((list.serial, e));
        }
    }
    r
}

/// `EEPPlayerEventList::Save`: the count, then each event's words until a write fails.
pub fn save<F: FnMut(i32, &mut EeUnitsPlayerSaveIo) -> i32>(list: &EeUnitsPlayerEvents, mut prim: F) -> i32 {
    let long = |v: i32, prim: &mut F| {
        prim(EE_UNITS_PLAYER_SAVE_WRITE_LONG, &mut EeUnitsPlayerSaveIo { i: v as i64, ..Default::default() })
    };
    let mut r = prim(
        EE_UNITS_PLAYER_SAVE_WRITE_ULONG,
        &mut EeUnitsPlayerSaveIo { i: list.events.len() as i64, ..Default::default() },
    );
    for (_, e) in &list.events {
        if r != 0 {
            break;
        }
        r = long(e.source_x, &mut prim);
        if r == 0 {
            r = long(e.source_y, &mut prim);
        }
        if r == 0 {
            r = long(e.kind, &mut prim);
        }
        if r == 0 {
            r = prim(EE_UNITS_PLAYER_SAVE_WRITE_FLOAT, &mut EeUnitsPlayerSaveIo { f: e.time, ..Default::default() });
        }
        if r == 0 {
            r = prim(
                EE_UNITS_PLAYER_SAVE_WRITE_BOOL,
                &mut EeUnitsPlayerSaveIo { b: u8::from(e.active), ..Default::default() },
            );
        }
        if r == 0 {
            r = long(e.x, &mut prim);
        }
        if r == 0 {
            r = long(e.y, &mut prim);
        }
        if r == 0 {
            r = long(e.text, &mut prim);
        }
    }
    r
}

// ---- the C ABI
crate::units::player_objects::define_player_handle! {
    /// `Send`-safe opaque handle to [`EeCxxSoundInstance`].
    EventSoundInstHandle => EeCxxSoundInstance;
}

/// `EEPPlayerEventList`'s members: the owned events queue, the alert playing and the one just played (referenced),
/// and the five alert sounds (loaded with the list).
#[allow(non_snake_case)]
#[derive(Debug, Default)]
pub struct EeUnitsPlayerEventList {
    pub events: Option<Box<EeUnitsPlayerEvents>>,
    pub mSound: EventSoundInstHandle,
    pub mPlayed: EventSoundInstHandle,
    pub mSounds: [SoundObjectHandle; EE_UNITS_EVENTS_SOUNDS as usize],
    /// Set on the World's placeholder while the list itself is out of the World ([`with_list_out`]): the adds made
    /// meanwhile, made on the list once it is back (in order).
    pub deferred: Option<Vec<DeferredAdd>>,
}

/// An add made while the player's list was out of the World ([`EeUnitsPlayerEventList::deferred`]).
#[derive(Debug, Clone, Copy)]
pub struct DeferredAdd {
    tile: (i32, i32),
    from: (i32, i32),
    kind: i32,
    player: u64,
    text: i32,
    force: bool,
}

/// The host callback: `(list, player, op, event) -> the answer`.
pub type EeUnitsEventsFn = fn(&mut EeUnitsPlayerEventList, u64, i32, &EeUnitsPlayerEvent) -> i32;

/// The list's operations on its own members (`None`: the host's).
fn list_op(l: &mut EeUnitsPlayerEventList, op: i32, e: &EeUnitsPlayerEvent) -> Option<i32> {
    Some(match op {
        EE_UNITS_EVENTS_X_HAS_SOUND => i32::from(!l.mSounds[(e.kind - 1) as usize].is_null()),
        EE_UNITS_EVENTS_X_HAS_CURRENT => i32::from(!l.mSound.is_null()),
        EE_UNITS_EVENTS_X_CURRENT_SET => {
            l.mSound = l.mPlayed;
            0
        }
        EE_UNITS_EVENTS_X_HAS_PLAYED => i32::from(!l.mPlayed.is_null()),
        _ => return None,
    })
}

/// One operation: the list's own, else the host's.
fn list_call_inner(player: u64, op: i32, e: &EeUnitsPlayerEvent) -> Option<i32> {
    // the player's shared sight at the event's tile (were EEPlayer's AddSharedSightAt, RemoveSharedSightAt)
    #[cfg(not(test))]
    if op == crate::units::player_events_split::EE_UNITS_EVENTS_X_SIGHT_ON
        || op == crate::units::player_events_split::EE_UNITS_EVENTS_X_SIGHT_OFF
    {
        use crate::units::tile_sight_host as ts;
        let on = op == crate::units::player_events_split::EE_UNITS_EVENTS_X_SIGHT_ON;
        let scope = if on { ts::EE_UNITS_SIGHT_PLAYER_ADD_SHARED } else { ts::EE_UNITS_SIGHT_PLAYER_REMOVE_SHARED };
        ts::player_sight_at(scope, player, e.x as i64, e.y as i64);
        return Some(0);
    }
    // whether the list's player is the local one
    #[cfg(not(test))]
    if op == EE_UNITS_EVENTS_IS_LOCAL {
        let local = crate::units::rec::with_read(|t| {
            crate::world::WorldView::global(t).and_then(|w| w.current_player()).map_or(0, |c| c.handle())
        });
        return Some(i32::from(local == player));
    }
    let _ = (player, op, e);
    None
}

struct FnHost<'a> {
    list: &'a mut EeUnitsPlayerEventList,
    player: u64,
    f: EeUnitsEventsFn,
}

impl EventHost for FnHost<'_> {
    fn has_player(&self) -> bool {
        self.player != 0
    }
    fn op(&mut self, op: i32, event: &EeUnitsPlayerEvent) -> i32 {
        let (list, player, f) = (&mut *self.list, self.player, self.f);
        let mut call = |op: i32, e: &EeUnitsPlayerEvent| {
            list_call_inner(player, op, e)
                .unwrap_or_else(|| list_op(list, op, e).unwrap_or_else(|| f(list, player, op, e)))
        };
        // the compound operations as their one-statement ones (player_events_split.rs)
        let mut shared = || shared_sight(player);
        if let Some(r) = crate::units::player_events_split::split(op, event, &mut call, &mut shared) {
            return r;
        }
        call(op, event)
    }
}

/// Whether the local player sees player `player`'s sight: it is the local player, or the two are allied
/// (`IsAlliedWith`: neither at war with the other) and both share their line of sight (`mSharedLOS`).
fn shared_sight(player: u64) -> bool {
    let Some(local) = crate::units::rec::with_read(|t| {
        crate::world::WorldView::global(t).and_then(|w| w.current_player()).map(|p| p.handle())
    }) else {
        return false;
    };
    if local == player {
        return true;
    }
    crate::world::game_hooks::with_world(|w| {
        let l = w.player_id_of_addr(local as usize).and_then(|id| w.player(id))?;
        let p = w.player_id_of_addr(player as usize).and_then(|id| w.player(id))?;
        Some(
            l.saved.mEnemies[p.raw_id() as usize] == 0
                && p.saved.mEnemies[l.raw_id() as usize] == 0
                && l.saved.mSharedLOS
                && p.saved.mSharedLOS,
        )
    })
    .unwrap_or(false)
}

/// `EEPPlayerEventList`'s constructor: a new, empty list of events, no alert playing, the alert sounds got and
/// loaded.
pub fn ee_units_events_init(list: &mut EeUnitsPlayerEventList, f: EeUnitsEventsFn) {
    let _ = EVENTS_HOST.set(f);
    *list = EeUnitsPlayerEventList {
        events: Some(Box::default()),
        mSound: EventSoundInstHandle::NONE,
        mPlayed: EventSoundInstHandle::NONE,
        mSounds: [SoundObjectHandle::NONE; EE_UNITS_EVENTS_SOUNDS as usize],
        deferred: None,
    };
    let mut call = |op: i32, e: &EeUnitsPlayerEvent| {
        list_call_inner(0, op, e).unwrap_or_else(|| list_op(list, op, e).unwrap_or_else(|| f(list, 0, op, e)))
    };
    crate::units::player_events_split::load_sounds(&mut call);
}

/// `EEPPlayerEventList`'s destructor: the events freed, then the alert sounds unloaded and the one playing released.
pub fn ee_units_events_destroy(list: &mut EeUnitsPlayerEventList, f: EeUnitsEventsFn) {
    list.events = None;
    let mut call = |op: i32, e: &EeUnitsPlayerEvent| {
        list_call_inner(0, op, e).unwrap_or_else(|| list_op(list, op, e).unwrap_or_else(|| f(list, 0, op, e)))
    };
    crate::units::player_events_split::unload_sounds(&mut call);
}

/// The calls on a list: `what` 0 `Clear`, 1 `ShowEvents`, 2 `HideEvents`, 3 `RepairEvents`, 4 `TickEvents(elapsed)`.
pub const EE_UNITS_EVENTS_CLEAR: u32 = 0;
pub const EE_UNITS_EVENTS_SHOW_ALL: u32 = 1;
pub const EE_UNITS_EVENTS_HIDE_ALL: u32 = 2;
pub const EE_UNITS_EVENTS_REPAIR: u32 = 3;
pub const EE_UNITS_EVENTS_TICK: u32 = 4;

/// `AddPlayerEvent` (see [`EeUnitsPlayerEvents::add`]) with the host on `list` and `player`.
#[allow(clippy::too_many_arguments)]
pub fn ee_units_events_add(
    list: &mut EeUnitsPlayerEventList,
    player: u64,
    f: EeUnitsEventsFn,
    tile_x: i32,
    tile_y: i32,
    from_x: i32,
    from_y: i32,
    kind: i32,
    text: i32,
    force: bool,
) {
    let Some(mut events) = list.events.take() else {
        return;
    };
    events.add(&mut FnHost { list, player, f }, (tile_x, tile_y), (from_x, from_y), kind, text, force);
    list.events = Some(events);
}

/// The lists' host (`EEPPlayerEventList::Host`), kept by [`ee_units_events_init`]: the player's own calls on
/// its list ([`player_call`]) need no C++ statement (player/tech round 10).
static EVENTS_HOST: std::sync::OnceLock<EeUnitsEventsFn> = std::sync::OnceLock::new();

fn events_host() -> Option<EeUnitsEventsFn> {
    EVENTS_HOST.get().copied()
}

/// Runs `body` on player `p`'s event list taken out of the World: the body runs host calls that take the World
/// themselves, so the list cannot stay borrowed from it. The World keeps a placeholder meanwhile; an add on `p` made
/// during the body (a host call's) is queued on it and made once the list is back, so none is lost. None for no
/// such player, or when `p`'s list is already out (a nested list operation, which the original never made).
fn with_list_out<R>(p: u64, body: impl FnOnce(&mut EeUnitsPlayerEventList) -> R) -> Option<R> {
    let mut list = crate::units::player::with_player_mut(p, |pl| {
        if pl.events.deferred.is_some() {
            return None;
        }
        let list = std::mem::take(&mut pl.events);
        pl.events.deferred = Some(Vec::new());
        Some(list)
    })??;
    let r = body(&mut list);
    let deferred = crate::units::player::with_player_mut(p, |pl| {
        let deferred = pl.events.deferred.take();
        pl.events = list;
        deferred
    })
    .flatten()
    .unwrap_or_default();
    for add in deferred {
        add_event(p, add);
    }
    Some(r)
}

/// An add on player `p`'s list: made now, or queued when the list is out of the World ([`with_list_out`]).
fn add_event(p: u64, add: DeferredAdd) -> Option<()> {
    let f = events_host()?;
    let queued = crate::units::player::with_player_mut(p, |pl| match pl.events.deferred.as_mut() {
        Some(queue) => {
            queue.push(add);
            true
        }
        None => false,
    })?;
    if queued {
        return Some(());
    }
    let DeferredAdd { tile, from, kind, player, text, force } = add;
    with_list_out(p, |list| ee_units_events_add(list, player, f, tile.0, tile.1, from.0, from.1, kind, text, force))
}

/// `mEvents.Clear(player)` .. `mEvents.TickEvents(elapsed)` of player `p`'s
/// list (the player's `mEvents`) with `player` the host's player (0: NULL); None before a list was made.
pub fn player_call(p: u64, player: u64, what: u32, elapsed: f32) -> Option<()> {
    let f = events_host()?;
    with_list_out(p, |list| {
        if let Some(mut events) = list.events.take() {
            let mut h = FnHost { list: &mut *list, player, f };
            match what {
                EE_UNITS_EVENTS_CLEAR => events.clear(&mut h),
                EE_UNITS_EVENTS_SHOW_ALL => events.show(&mut h, true),
                EE_UNITS_EVENTS_HIDE_ALL => events.show(&mut h, false),
                EE_UNITS_EVENTS_REPAIR => events.repair(&mut h),
                _ => events.tick(&mut h, elapsed),
            }
            list.events = Some(events);
        }
    })
}

/// `p->mEvents.AddEvent(tile, kind, player, text, force)` (`AddPlayerEvent` from no location) on player `p`'s list;
/// None before a list was made (game core round 26: was Empire Earth.cpp's PlAddEvent).
pub fn player_add(p: u64, tile: (i32, i32), kind: i32, player: u64, text: i32, force: bool) -> Option<()> {
    add_event(p, DeferredAdd { tile, from: (-10000, -10000), kind, player, text, force })
}

/// `ee_gamecpp_player_add_event(&p->mEvents, p, tile, from, kind, text, false)` on player `p`'s own list (the unit
/// hosts' events: sim round 1); None before a list was made.
pub fn player_add_from(p: u64, tile: (i32, i32), from: (i32, i32), kind: i32, text: i32) -> Option<()> {
    add_event(p, DeferredAdd { tile, from, kind, player: p, text, force: false })
}

/// `GetNextEvent`'s source tile, or `None` without an event.
pub fn ee_units_events_next(events: &mut EeUnitsPlayerEvents) -> Option<(i32, i32)> {
    events.next_event().map(|e| (e.source_x, e.source_y))
}

/// `Load` (`save` false) or `Save` (true) of the list through the save's primitives `f` on `ctx`.
pub fn ee_units_events_file(
    list: &mut EeUnitsPlayerEventList,
    ctx: *mut c_void,
    f: EeUnitsPlayerSaveFn,
    save_it: bool,
) -> i32 {
    let prim = move |op, io: &mut EeUnitsPlayerSaveIo| f(crate::units::player_save::SaveCtx::from_ptr(ctx), op, 0, io);
    list.events.as_deref_mut().map_or(0, |events| if save_it { save(events, prim) } else { load(events, prim) })
}

/// TEST ONLY: the capture's digest of the list ([`EeUnitsPlayerEvents::digest`]).
pub fn ee_units_events_digest(events: &EeUnitsPlayerEvents) -> u64 {
    events.digest()
}

#[cfg(test)]
#[path = "player_events_tests.rs"]
mod tests;
