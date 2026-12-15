//! TEST ONLY: PLCE and CPEV, the computer player's placement, resource centres' and own calls' capture records
//! (ee/EECPPlaceCapture.h, tools/sim_capture.py; whole in Rust since the game's leaves round 2, was
//! EECPPlaceCapture.cpp).
//!
//! Every entry point of EECPPlacement, EECPResourceCenter and their free functions opens a PLCE scope; every
//! EEComputerPlayer event a CPEV scope. Each recording tracks open scopes by kind and thread: only the outermost scope of a
//! thread records. When it closes, one record holds the method, the player id, the words the call added (inputs,
//! outputs, the placement's state, the centres' digest) and, for CPEV, the computer player's state. CPEV records only
//! on the thread that runs the computer players' Update (noted at its first call); the interface thread asks some of
//! them too, at its own times. Off (no capture file), no scope is allocated.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::app::capture::Recording;
use crate::cp::Selection;
use std::collections::HashSet;
use std::mem::offset_of;
use std::sync::Arc;
use std::thread::ThreadId;

use super::fields::EeCpFields;
use super::lists::{centers_digest, lists_digest};
use super::placement::placement_digest;
use crate::app::capture_record::{self, FNV_BASIS};
use crate::world::player::Player;

/// Only the outer scope owns an entry. Nested calls receive None and leave it untouched.
#[derive(Default)]
pub(crate) struct Scopes {
    event_thread: Option<ThreadId>,
    open: HashSet<(ThreadId, bool)>,
}

impl Scopes {
    fn enter(&mut self, events: bool, thread: ThreadId) -> bool {
        (!events || self.event_thread == Some(thread)) && self.open.insert((thread, events))
    }

    fn leave(&mut self, events: bool, thread: ThreadId) {
        self.open.remove(&(thread, events));
    }
}

/// `EECaptureTag`: the four characters as a little-endian word.
const fn tag(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

/// An open scope that records (one exists only while the capture is on and the scope is its thread's outermost).
pub struct EeCpPlaceScope {
    owner: Arc<Recording>,
    player: u64,
    events: bool,
    method: u32,
    player_id: u32,
    words: Vec<u32>,
}

/// The record a closed scope commits (its words already appended).
fn record(scope: EeCpPlaceScope) -> capture_record::Record {
    let mut r =
        capture_record::Record::for_recording(if scope.events { tag(b"CPEV") } else { tag(b"PLCE") }, scope.owner);
    r.u32(scope.method);
    r.u32(scope.player_id);
    r.u32(scope.words.len() as u32);
    for w in &scope.words {
        r.u32(*w);
    }
    r
}

/// FNV-1a 64 of the computer player's record up to its last member (the tail padding after the closing bools is
/// whatever the allocation left).
fn fields_hash(fields: &EeCpFields) -> u64 {
    let len = offset_of!(EeCpFields, mAttackStarted) + std::mem::size_of::<bool>();
    let bytes = &crate::combat::captured::bytes_of(fields)[..len];
    capture_record::fnv(FNV_BASIS, bytes)
}

/// Reads a live player by stable address through `owner`.
fn with_player_in<R>(
    owner: &dyn crate::world::game_hooks::GameWorld,
    player: u64,
    f: impl FnOnce(&Player) -> R,
) -> Option<R> {
    owner.inspect(|w| super::Owner::Installed(player).select_in(w).map(f))
}

impl EeCpPlaceScope {
    pub(crate) fn word(&mut self, w: u32) {
        self.words.push(w);
    }
    /// The placement's state: the town centre tile, then its data's digest (placement_digest).
    fn state(&mut self, placement: Option<&super::placement::EeCpPlacementObj>) {
        let Some(o) = placement else {
            return;
        };
        let town = o.town_tile();
        self.word(town[0] as u32);
        self.word(town[1] as u32);
        let rust = o.rust.lock().unwrap_or_else(|e| e.into_inner());
        for w in placement_digest(&rust) {
            self.word(w);
        }
    }
    /// The computer player's state (CPEV, at the close): the record's hash, the lists' digest, the town centre tile.
    fn player_state(&mut self, world: &dyn crate::world::game_hooks::GameWorld) {
        let Some((h, lists, town)) = with_player_in(world, self.player, |p| {
            let cp = p.computer()?;
            Some((
                fields_hash(&cp.fields),
                lists_digest(cp.fields.lists()),
                cp.objects.placement.as_deref().map(super::placement::EeCpPlacementObj::town_tile),
            ))
        })
        .flatten() else {
            return;
        };
        self.word(h as u32);
        self.word((h >> 32) as u32);
        for w in lists {
            self.word(w);
        }
        if let Some(town) = town {
            self.word(town[0] as u32);
            self.word(town[1] as u32);
        }
    }
}

/// Opens a scope of `method` for the computer player `player` against an explicit simulation owner.
pub(crate) fn scope_begin_in(
    world: &dyn crate::world::game_hooks::GameWorld,
    owner: &Arc<Recording>,
    player: u64,
    method: u32,
    events: bool,
) -> Option<EeCpPlaceScope> {
    if !owner.with_placement(|scopes| scopes.enter(events, std::thread::current().id()))? {
        return None;
    }
    let player_id = with_player_in(world, player, Player::raw_id).unwrap_or(0xffff_ffff);
    Some(EeCpPlaceScope { owner: owner.clone(), player, events, method, player_id, words: Vec::new() })
}

/// Opens a scope of `method` for the computer player `player` (0: none), CPEV when `events`.
/// `None` when it does not record; close it with [`scope_end`] and the same `events` either way.
pub fn scope_begin(owner: &Arc<Recording>, player: u64, method: u32, events: bool) -> Option<EeCpPlaceScope> {
    scope_begin_in(&crate::astar::world_view::RegisteredWorld, owner, player, method, events)
}

pub(crate) fn scope_end_in(
    world: &dyn crate::world::game_hooks::GameWorld,
    scope: Option<EeCpPlaceScope>,
    events: bool,
) {
    let Some(mut s) = scope else { return };
    debug_assert_eq!(events, s.events);
    s.owner.with_placement(|scopes| scopes.leave(s.events, std::thread::current().id()));
    if s.events {
        s.player_state(world);
    }
    record(s).commit();
}

/// Closes a scope: a recording one appends the player's state (CPEV) and commits its record.
pub fn scope_end(scope: Option<EeCpPlaceScope>, events: bool) {
    scope_end_in(&crate::astar::world_view::RegisteredWorld, scope, events);
}

impl EeCpPlaceScope {
    /// A unit's id (`unit` its `RTSUnit*`; 0: none, recorded as 0xfffffffe).
    pub fn record_unit(&mut self, unit: u64) {
        self.record_unit_in(&crate::astar::world_view::RegisteredWorld, unit);
    }

    pub(crate) fn record_unit_in(&mut self, world: &dyn crate::world::game_hooks::GameWorld, unit: u64) {
        let id = world.inspect(|w| crate::cp::read_unit_in(w, unit, |_, u| u.id())).unwrap_or(0xffff_fffe);
        self.word(id);
    }

    /// The placement's state (`None`: nothing).
    pub fn record_state(&mut self, placement: Option<&super::placement::EeCpPlacementObj>) {
        self.state(placement);
    }

    /// Every resource centre of the computer player `player`: their count and FNV-1a 64.
    pub fn record_centers(&mut self, player: u64) {
        self.record_centers_in(&crate::astar::world_view::RegisteredWorld, player);
    }

    pub(crate) fn record_centers_in(&mut self, world: &dyn crate::world::game_hooks::GameWorld, player: u64) {
        let Some(digest) =
            with_player_in(world, player, |p| p.computer().map(|cp| centers_digest(cp.fields.lists()))).flatten()
        else {
            return;
        };
        for w in digest {
            self.word(w);
        }
    }
}

/// Notes the thread that runs the computer players' Update (CPEV records only there): its first call while the
/// capture is on.
pub fn ee_cp_capture_thread(owner: &Recording) {
    owner.with_placement(|scopes| {
        scopes.event_thread.get_or_insert_with(|| std::thread::current().id());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_little_endian_words() {
        assert_eq!(tag(b"PLCE"), 0x4543_4c50);
        assert_eq!(tag(b"CPEV"), 0x5645_5043);
    }

    #[test]
    fn only_the_outermost_scope_of_a_kind_records() {
        let mut scopes = Scopes::default();
        let thread = std::thread::current().id();
        let other = std::thread::spawn(|| std::thread::current().id()).join().unwrap();
        assert!(!scopes.enter(true, thread));
        scopes.event_thread = Some(thread);
        assert!(scopes.enter(false, thread));
        assert!(!scopes.enter(false, thread));
        assert!(scopes.enter(true, thread));
        assert!(!scopes.enter(true, other));
        assert!(scopes.enter(false, other));
        scopes.leave(false, thread);
        assert!(scopes.enter(false, thread));
        assert!(!scopes.enter(true, thread));
        assert!(!scopes.enter(false, other));
    }

    #[test]
    fn a_record_holds_method_player_and_words() {
        let s = EeCpPlaceScope {
            owner: Arc::default(),
            player: 0,
            events: false,
            method: 7,
            player_id: 3,
            words: vec![1, 0xffff_fffe],
        };
        let r = record(s);
        assert_eq!(r.tag, tag(b"PLCE"));
        let words: Vec<u32> = r.data.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(words, vec![7, 3, 2, 1, 0xffff_fffe]);
    }

    #[test]
    fn the_fields_hash_covers_the_record_to_its_last_member() {
        let mut f = EeCpFields::default();
        let a = fields_hash(&f);
        f.mAttackStarted = true;
        assert_ne!(fields_hash(&f), a);
    }
}
