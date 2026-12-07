//! TEST ONLY: PLCE and CPEV, the computer player's placement, resource centres' and own calls' capture records
//! (ee/EECPPlaceCapture.h, tools/sim_capture.py; whole in Rust since the game's leaves round 2, was
//! EECPPlaceCapture.cpp).
//!
//! Every entry point of EECPPlacement, EECPResourceCenter and their free functions opens a PLCE scope; every
//! EEComputerPlayer event a CPEV scope. Each kind keeps its own thread-local depth: only the outermost scope of a
//! thread records. When it closes, one record holds the method, the player id, the words the call added (inputs,
//! outputs, the placement's state, the centres' digest) and, for CPEV, the computer player's state. CPEV records only
//! on the thread that runs the computer players' Update (noted at its first call); the interface thread asks some of
//! them too, at its own times. Off (no capture file), a scope is the depth's count and no allocation.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::cell::Cell;
use std::mem::offset_of;
use std::sync::OnceLock;
use std::thread::ThreadId;

use super::fields::EeCpFields;
use super::lists::{centers_digest, lists_digest};
use super::placement::{placement_digest, EeCpPlacement};
use crate::app::capture_record::{self, FNV_BASIS};
use crate::world::player::Player;

thread_local! {
    static PLACE_DEPTH: Cell<i32> = const { Cell::new(0) };
    static EVENT_DEPTH: Cell<i32> = const { Cell::new(0) };
}

/// The computer players' Update thread (unset until its first call while capture is on).
static EVENT_THREAD: OnceLock<ThreadId> = OnceLock::new();

/// `EECaptureTag`: the four characters as a little-endian word.
const fn tag(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

/// An open scope that records (one exists only while the capture is on and the scope is its thread's outermost).
pub struct EeCpPlaceScope {
    player: u64,
    events: bool,
    method: u32,
    player_id: u32,
    words: Vec<u32>,
}

fn depth(events: bool) -> &'static std::thread::LocalKey<Cell<i32>> {
    if events {
        &EVENT_DEPTH
    } else {
        &PLACE_DEPTH
    }
}

/// Whether a scope opened now records: it is the outermost of its kind, the capture is on and (CPEV) this is the
/// noted thread. Counts the depth either way.
fn enter(events: bool, active: bool, thread: Option<ThreadId>) -> bool {
    let outer = depth(events).with(|d| {
        let v = d.get();
        d.set(v + 1);
        v == 0
    });
    let noted = EVENT_THREAD.get().copied();
    outer && active && (!events || (noted.is_some() && thread == noted))
}

fn leave(events: bool) {
    depth(events).with(|d| d.set(d.get() - 1));
}

/// The record a closed scope commits (its words already appended).
fn record(scope: &EeCpPlaceScope) -> capture_record::Record {
    let mut r = capture_record::Record::new(if scope.events { tag(b"CPEV") } else { tag(b"PLCE") });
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
    // SAFETY: the record's own bytes, up to and including its last member
    let bytes = unsafe { std::slice::from_raw_parts(std::ptr::from_ref(fields).cast::<u8>(), len) };
    capture_record::fnv(FNV_BASIS, bytes)
}

/// Runs `f` with the placement's town centre tile and Rust data (`EECPPlacement` is `EeCpPlacementObj`).
fn with_placement_parts<R>(placement: u64, f: impl FnOnce([i32; 2], &EeCpPlacement) -> R) -> R {
    let o = std::ptr::with_exposed_provenance::<super::placement::EeCpPlacementObj>(placement as usize);
    // SAFETY: `placement` is a live `EECPPlacement` whose `rust` is initialized by its constructor.
    unsafe { f([(*o).town[0] as i32, (*o).town[1] as i32], &(*o).rust) }
}

/// Reads a live player by stable address through the `cp` world boundary.
fn with_player<R>(player: u64, f: impl FnOnce(&Player) -> R) -> Option<R> {
    if player == 0 {
        return None;
    }
    crate::cp::cp_world(|w| w.player_id_of_addr(player as usize).and_then(|id| w.player(id)).map(f))
}

impl EeCpPlaceScope {
    pub(crate) fn word(&mut self, w: u32) {
        self.words.push(w);
    }
    /// The placement's state: the town centre tile, then its data's digest (placement_digest).
    fn state(&mut self, placement: u64) {
        if placement == 0 {
            return;
        }
        with_placement_parts(placement, |town, rust| {
            self.word(town[0] as u32);
            self.word(town[1] as u32);
            for w in placement_digest(rust) {
                self.word(w);
            }
        });
    }
    /// The computer player's state (CPEV, at the close): the record's hash, the lists' digest, the town centre tile.
    fn player_state(&mut self) {
        let Some((h, lists, placement)) = with_player(self.player, |p| {
            let cp = p.computer()?;
            Some((fields_hash(&cp.fields), lists_digest(cp.fields.lists()), cp.objects.mPlacement.raw() as u64))
        })
        .flatten() else {
            return;
        };
        self.word(h as u32);
        self.word((h >> 32) as u32);
        for w in lists {
            self.word(w);
        }
        if placement != 0 {
            with_placement_parts(placement, |town, _| {
                self.word(town[0] as u32);
                self.word(town[1] as u32);
            });
        }
    }
}

/// Opens a scope of `method` for the computer player `player` (0: none), CPEV when `events`.
/// `None` when it does not record; close it with [`scope_end`] and the same `events` either way.
pub fn scope_begin(player: u64, method: u32, events: bool) -> Option<EeCpPlaceScope> {
    let active = capture_record::active();
    let thread = if events && active { Some(std::thread::current().id()) } else { None };
    if !enter(events, active, thread) {
        return None;
    }
    let player_id = with_player(player, Player::raw_id).unwrap_or(0xffff_ffff);
    Some(EeCpPlaceScope { player, events, method, player_id, words: Vec::new() })
}

/// Closes a scope: a recording one appends the player's state (CPEV) and commits its record.
pub fn scope_end(scope: Option<EeCpPlaceScope>, events: bool) {
    leave(events);
    let Some(mut s) = scope else { return };
    if s.events {
        s.player_state();
    }
    record(&s).commit();
}

impl EeCpPlaceScope {
    /// A unit's id (`unit` its `RTSUnit*`; 0: none, recorded as 0xfffffffe).
    pub fn record_unit(&mut self, unit: u64) {
        let id = crate::cp::cp_world(|w| {
            crate::cp::unit_id_in(w, unit).and_then(|id| w.units().get(id)).map_or(0xffff_fffe, |u| u.rts.mUnitID)
        });
        self.word(id);
    }

    /// The placement's state (`placement` an `EECPPlacement*`; 0: nothing).
    pub fn record_state(&mut self, placement: u64) {
        // SAFETY: `placement` is 0 or a live placement
        self.state(placement);
    }

    /// Every resource centre of the computer player `player`: their count and FNV-1a 64.
    pub fn record_centers(&mut self, player: u64) {
        let Some(digest) = with_player(player, |p| p.computer().map(|cp| centers_digest(cp.fields.lists()))).flatten()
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
pub fn ee_cp_capture_thread() {
    if EVENT_THREAD.get().is_none() && capture_record::active() {
        let _ = EVENT_THREAD.set(std::thread::current().id());
    }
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
        // the capture off: never records, the depths still count
        assert!(!enter(false, false, None));
        assert!(!enter(false, true, None)); // nested
        leave(false);
        leave(false);
        assert!(enter(false, true, None));
        assert!(!enter(false, true, None));
        // the other kind keeps its own depth; CPEV needs the noted thread (none here)
        assert!(!enter(true, true, Some(std::thread::current().id())));
        leave(true);
        leave(false);
        leave(false);
        PLACE_DEPTH.with(|d| assert_eq!(d.get(), 0));
        EVENT_DEPTH.with(|d| assert_eq!(d.get(), 0));
    }

    #[test]
    fn a_record_holds_method_player_and_words() {
        let s = EeCpPlaceScope { player: 0, events: false, method: 7, player_id: 3, words: vec![1, 0xffff_fffe] };
        let r = record(&s);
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
