//! TEST ONLY: the app profile's cheat sweep (EE-SIM --app-sweep at five game minutes; was EEAppCaptureWorld.cpp's
//! `EEAppCaptureCheatSweepImpl`, `kCheatLines` and `CheatEffect`; tools/sim_capture.py).
//!
//! With the cheats on, each chat line of [`CHEAT_LINES`] is parsed (CHET: the line, its code and parameter); an
//! applied one runs for the local player (and another player when the line names one), then CHEF records every
//! player's state a cheat changes: its five resources, instant build and seeing all, its epoch, an FNV-1a of its units'
//! ids, hit points, resource amounts and (a complex unit's) flight time, power and commandable flag, one of its
//! upgrades' improvement levels, and the camera's location. Last, a code applied with the cheats off (it does
//! nothing). The world is read through the views; the cheats' parse and dispatch, the switch, the upgrades' levels
//! and the camera are the C++'s ([`EeAppCheatSweepHost`]).
#![allow(clippy::unnecessary_cast)] // c_long is 32 bits on Windows, 64 on LP64

use ee_sim::world::{PlayerView, WorldView};

use crate::app::map_capture::{tag, Fnv, Payload};

/// A parsed cheat invocation.
#[derive(Clone, Copy)]
pub struct CheatCall {
    pub code: i32,
    pub player: i32,
    pub parameter: i32,
}

/// The host calls of the cheat sweep.
pub trait CheatSweepHost {
    /// Use the same session for parsed lines, nested chat and post-command player snapshots.
    fn recording_active(&self) -> bool;
    fn record(&mut self, tag: u32, bytes: &[u8]);
    /// `gCheatCodes->ParseCheatCode(line)` -> `(code, parameter)`
    fn parse(&mut self, line: &str) -> (i32, i32);
    /// `gCheatCodes->ApplyCheatCode(code, player, parameter)`
    fn apply(&mut self, cheat: CheatCall);
    /// `gWorld.mCheatsEnabled = on`; returns the value before.
    fn set_enabled(&mut self, on: bool) -> bool;
    /// Upgrade `index` of player `player` (an `EEPlayer*`): `Some(Some(levels))` if present,
    /// `Some(None)` if empty slot, `None` past the last.
    fn levels(&mut self, player: u64, index: u32) -> Option<Option<[i32; 16]>>;
    /// The camera's location at its fraction (x, y, z).
    fn camera(&mut self) -> [f32; 3];
}

/// One chat line of the sweep: whether it is applied, and another player to apply it for (-1 none).
struct Line {
    text: &'static str,
    apply: bool,
    other: i32,
}

const fn line(text: &'static str, apply: bool, other: i32) -> Line {
    Line { text, apply, other }
}

/// The two that end the game ("somebody set up us the bomb", "ahhhcool") are parsed only.
const CHEAT_LINES: [Line; 42] = [
    line("atm", true, 2),
    line("ATM", true, -1),
    line("boston food sucks", true, -1),
    line("you said wood", true, 3),
    line("rock&roll", true, -1),
    line("creatine", true, -1),
    line("all your base are belong to us", true, -1),
    line("bam", true, -1),
    line("bam 3", true, 2),
    line("bam 12", true, -1),
    line("brainstorm", true, -1),
    line("BrainStorm", true, 3),
    line("boston rent", true, -1),
    line("uh, smoke?", true, -1),
    line("slimfast", true, 2),
    line("mine your own business", true, -1),
    line("girlyman", true, -1),
    line("the big dig", true, 3),
    line("columbus", true, -1),
    line("asus drivers", true, -1),
    line("the quotable patella", true, 2),
    line("display cheats", true, -1),
    line("i have the power", true, 2),
    line("coffee train", true, 3),
    line("friendly skies", true, -1),
    line("atm 0", true, -1),
    line("atm 77", true, -1),
    line("goto 40 50", true, -1),
    line("goto 100000 5", true, -1),
    line("goto 12", true, -1),
    line("find 2 5", true, -1),
    line("find 33554440", true, -1),
    line("find", true, -1),
    line("find x y z", true, -1),
    line("nothing here", true, -1),
    line("", true, -1),
    line("a", true, -1),
    line("9", true, -1),
    line("somebody set up us the bomb", false, -1),
    line("ahhhcool", false, -1),
    line("headshot 10", true, -1),
    line("my name is methos", true, -1),
];

/// `kResourceFood` .. `kResourceIron`
const RESOURCES: std::ops::RangeInclusive<usize> = 2..=6;

/// A player's part of CHEF.
fn player_state(h: &mut impl CheatSweepHost, r: &mut Payload, p: &PlayerView<'_>) {
    let caps: [i32; 7] = p.player().saved.mResourceCaps;
    for i in RESOURCES {
        r.i32(caps[i]);
    }
    let instant: bool = p.player().fields.mInstantBuild;
    r.u32(u32::from(instant) | u32::from(p.sees_all()) << 1);
    r.i32(p.tech_tree().map_or(-1, |t| t.current_epoch() as i32));
    let mut units = Fnv::default();
    let mut count = 0u32;
    crate::gamecpp::records::visit_player_units(p, |_, u| {
        count += 1;
        units.i32(u.id() as i32);
        let hit_points: i32 = u.hit_points() as i32;
        units.bytes(&hit_points.to_le_bytes());
        let amount: i32 = u.resource_amount() as i32;
        units.i32(amount);
        if let Some(x) = u.complex_unit() {
            let cf = x.complex_fields();
            let flight: i32 = cf.mFlightTime;
            let power: i32 = cf.mPower;
            let commandable: bool = cf.mIsCommandable;
            units.bytes(&flight.to_le_bytes());
            units.bytes(&power.to_le_bytes());
            units.i32(i32::from(commandable));
        }
    });
    r.u32(count).hash64(units.0);
    let mut levels = Fnv::default();
    let mut index = 0;
    while let Some(slot) = h.levels(p.handle(), index) {
        if let Some(values) = slot {
            values.iter().for_each(|v| levels.i32(*v));
        }
        index += 1;
    }
    r.hash64(levels.0);
}

/// CHEF: after line `text`, every player's state and the camera.
fn effect(h: &mut impl CheatSweepHost, world: Option<WorldView<'_>>, text: &str) {
    let mut r = Payload::default();
    r.0.extend_from_slice(text.as_bytes());
    r.u32(0);
    if let Some(w) = world {
        for i in 0..w.num_players() as usize {
            if let Some(p) = w.player(i) {
                player_state(h, &mut r, &p);
            }
        }
    }
    let camera = h.camera();
    r.f32(camera[0]).f32(camera[1]).f32(camera[2]);
    h.record(tag(b"CHEF"), &r.0);
}

/// The sweep (the caller checks there are cheat codes).
pub fn capture_cheat_sweep(h: &mut impl CheatSweepHost, world: Option<WorldView<'_>>) {
    if !h.recording_active() {
        return;
    }
    let enabled = h.set_enabled(true);
    let local = world.and_then(|w| w.current_player()).map_or(0, |p| p.id() as i32);
    for l in &CHEAT_LINES {
        let (code, parameter) = h.parse(l.text);
        let mut r = Payload::default();
        r.0.extend_from_slice(l.text.as_bytes());
        r.u32(0).i32(code).i32(parameter);
        h.record(tag(b"CHET"), &r.0);
        if !l.apply || code == 0 {
            continue;
        }
        h.apply(CheatCall { code, player: local, parameter });
        if l.other >= 0 {
            h.apply(CheatCall { code, player: l.other, parameter });
        }
        effect(h, world, l.text);
    }
    // a code applied with cheats off does nothing
    h.set_enabled(false);
    h.apply(CheatCall { code: 5, player: local, parameter: 0 });
    effect(h, world, "(cheats off) atm");
    h.set_enabled(enabled);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Trace {
        active: bool,
        enabled: bool,
        calls: Vec<(bool, i32, i32)>,
        records: Vec<(u32, usize, Vec<u8>)>,
    }
    impl CheatSweepHost for Trace {
        fn recording_active(&self) -> bool {
            self.active
        }
        fn record(&mut self, tag: u32, bytes: &[u8]) {
            self.records.push((tag, self.calls.len(), bytes.to_vec()));
        }
        fn parse(&mut self, text: &str) -> (i32, i32) {
            (if text == "atm" { 5 } else { 0 }, 0)
        }
        fn apply(&mut self, call: CheatCall) {
            self.calls.push((self.enabled, call.code, call.player));
        }
        fn set_enabled(&mut self, enabled: bool) -> bool {
            std::mem::replace(&mut self.enabled, enabled)
        }
        fn levels(&mut self, _: u64, _: u32) -> Option<Option<[i32; 16]>> {
            None
        }
        fn camera(&mut self) -> [f32; 3] {
            [0.0; 3]
        }
    }

    #[test]
    fn the_lines() {
        assert_eq!(CHEAT_LINES.iter().filter(|l| !l.apply).count(), 2);
        assert_eq!(CHEAT_LINES.iter().filter(|l| l.other >= 0).count(), 9);
        assert!(CHEAT_LINES.iter().all(|l| !l.text.contains('\0')));
        let mut inactive = Trace::default();
        capture_cheat_sweep(&mut inactive, None);
        assert!(inactive.records.is_empty() && inactive.calls.is_empty());
    }

    #[test]
    fn parsed_line_precedes_both_players_and_effect_follows_them() {
        let mut trace = Trace { active: true, enabled: true, ..Trace::default() };
        capture_cheat_sweep(&mut trace, None);
        assert_eq!(trace.calls, [(true, 5, 0), (true, 5, 2), (false, 5, 0)]);
        assert!(trace.enabled);
        assert_eq!(trace.records.len(), CHEAT_LINES.len() + 2);
        let mut parsed = b"atm".to_vec();
        parsed.extend_from_slice(&[0; 4]);
        parsed.extend_from_slice(&5i32.to_le_bytes());
        parsed.extend_from_slice(&[0; 4]);
        assert_eq!(trace.records[0], (tag(b"CHET"), 0, parsed));
        let effect = |text: &str, count| {
            let mut bytes = text.as_bytes().to_vec();
            bytes.extend_from_slice(&[0; 16]); // four zero bytes and three camera floats
            (tag(b"CHEF"), count, bytes)
        };
        assert_eq!(trace.records[1], effect("atm", 2));
        assert_eq!(trace.records.last().unwrap(), &effect("(cheats off) atm", 3));
    }
}
