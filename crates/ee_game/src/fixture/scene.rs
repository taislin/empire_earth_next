//! The reference scenes' holds (TEST ONLY; docs/progress/renderer-simplification-plan.md R1): what makes a frame
//! reproducible from run to run, so that two renderers (or two runs of one) can be compared pixel for pixel.
//!
//! - `halt <form> 0 <pt>`: the simulation runs no tick past physics tick `pt` (`mNumTicksDone`); 0 lets it run again.
//!   The graphics thread keeps drawing the halted world.
//! - `freeze <form> <on> <ms>`: the graphics thread's clock (`TMGetTime`) pinned to `ms` from its next frame (the
//!   water's, the sky's and the effects' animation phases); `on` 0 lets it run again.
//! - `camera <form> <x> <y>`: the camera's focus moved at once to world point (x / 100, y / 100), on the terrain, and
//!   the camera updated until it settled (the halted simulation runs no camera update).
//!
//! - `loadhold <form> 0 <on>` (test profile): the game's load (preload.rs `load_game`) stops once it has loaded and
//!   reported 100 percent, before it tells the server so (`kMessageStartLoadingResponse`): in a multiplayer game
//!   every end stands on the loading screen, its bars full and "Waiting for players", until `on` 0 lets it go on.
//!   The ui-state line `loadhold <set> <reached>`.
//! - `loadhold <form> 1 <on>` (test profile): the load stops before it begins, before its first progress or status
//!   text: the loading screen stands as it opens (the bar empty, no status), until `on` 0 lets it go on. The iced
//!   exercise's `splash` milestone is captured there (the frozen toolkit capture's state). The ui-state line
//!   `loadstart <set> <reached>`.
//!
//! - `commhold <form> 0 <pt>` (test profile): the server's communications ticks let the physics run no further than
//!   the server's physics tick `pt` (the tick that reaches it carries only the PTs up to it, the ticks after it
//!   none; they still go out, with their inputs); 0 lets them carry ticks again. An input given while the
//!   simulation is halted is a message for the server's latest communications tick, which runs on in real time:
//!   under this hold that tick stands at `pt`, so the input executes at `pt` in every run (the iced exercise's quit
//!   to the post-game summary: the summary's end time and timeline). The ui-state line `commhold <pt> <server pt>`.
//!
//! The verdicts: `halted`, `frozen`, `camera-moved`, `load-held`, `comm-held` (poll.rs).

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

/// The tick the simulation stops at (`u64::MAX`: none).
static HALT_AT: AtomicU64 = AtomicU64::new(u64::MAX);
/// The graphics thread's pinned clock (-1: the clock runs).
static FROZEN_MS: AtomicI64 = AtomicI64::new(-1);

/// `halt`: the simulation stops before tick `pt` is exceeded (0: runs again).
pub fn halt(pt: u64) {
    HALT_AT.store(if pt == 0 { u64::MAX } else { pt }, Ordering::SeqCst);
}

/// Whether the physics thread is to run no tick now: a halt is set and `ticks_done` reached it.
pub fn holds(ticks_done: u64) -> bool {
    ticks_done >= HALT_AT.load(Ordering::SeqCst)
}

/// Whether the live game's physics is held (its own tick count read here).
#[cfg(not(test))]
pub fn physics_held() -> bool {
    HALT_AT.load(Ordering::SeqCst) != u64::MAX && crate::physics::ticks_done().is_some_and(holds)
}

/// `commhold`: the server's physics tick the communications ticks stop at (`u64::MAX`: none).
static COMM_HOLD_AT: AtomicU64 = AtomicU64::new(u64::MAX);
/// The server's physics tick at its last communications tick under a hold (`u64::MAX`: none seen).
static COMM_SERVER_PT: AtomicU64 = AtomicU64::new(u64::MAX);

/// `commhold`: the communications ticks let the physics run no further than the server's tick `pt` (0: no hold).
/// Only the test profile's fixture sets it.
pub fn comm_hold(pt: u64) {
    COMM_HOLD_AT.store(if pt == 0 { u64::MAX } else { pt }, Ordering::SeqCst);
    COMM_SERVER_PT.store(u64::MAX, Ordering::SeqCst);
}

/// On the server's send thread, before each communications tick, the server standing at physics tick `server_pt`:
/// the tick the hold stops it at (`None`: no hold, always in a production game).
pub fn comm_hold_at(server_pt: u32) -> Option<u32> {
    let at = COMM_HOLD_AT.load(Ordering::SeqCst);
    if at == u64::MAX {
        return None;
    }
    COMM_SERVER_PT.store(u64::from(server_pt), Ordering::SeqCst);
    Some(u32::try_from(at).unwrap_or(u32::MAX))
}

/// The ui-state line: `commhold <pt> <server pt>` (-1: none).
pub fn comm_hold_line() -> String {
    let show = |v: u64| if v == u64::MAX { -1 } else { v as i64 };
    format!("commhold {} {}\n", show(COMM_HOLD_AT.load(Ordering::SeqCst)), show(COMM_SERVER_PT.load(Ordering::SeqCst)))
}

/// Where the fixture's `loadhold` stops the load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadPoint {
    /// `loadhold <form> 1`: before the load begins (the loading screen as it opens: no progress, no status).
    Start,
    /// `loadhold <form> 0`: once loaded, before it reports itself loaded.
    Loaded,
}

impl LoadPoint {
    /// Its hold, and its ui-state line's name.
    fn hold(self) -> (&'static LoadHold, &'static str) {
        match self {
            LoadPoint::Start => (&LOAD_HOLDS[0], "loadstart"),
            LoadPoint::Loaded => (&LOAD_HOLDS[1], "loadhold"),
        }
    }
}

/// One hold: set by the fixture, reached by the loading thread (cleared when it goes on).
struct LoadHold {
    set: AtomicBool,
    reached: AtomicBool,
}

impl LoadHold {
    const fn new() -> LoadHold {
        LoadHold { set: AtomicBool::new(false), reached: AtomicBool::new(false) }
    }
}

/// The holds, by [`LoadPoint`].
static LOAD_HOLDS: [LoadHold; 2] = [LoadHold::new(), LoadHold::new()];

/// `loadhold`: the load stops (`true`) at `at`, or goes on (`false`).
pub fn load_hold(at: LoadPoint, on: bool) {
    at.hold().0.set.store(on, Ordering::SeqCst);
}

/// On the loading thread, at `at`: waits while its hold is set (the frames go on drawing).
#[cfg_attr(not(any(test, feature = "test_profile")), allow(dead_code))]
pub fn wait_load_hold(at: LoadPoint) {
    let (hold, _) = at.hold();
    if !hold.set.load(Ordering::SeqCst) {
        return;
    }
    hold.reached.store(true, Ordering::SeqCst);
    while hold.set.load(Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    hold.reached.store(false, Ordering::SeqCst);
}

/// The ui-state line: `loadhold <set> <reached>` (the load's end), `loadstart <set> <reached>` (its start).
pub fn load_hold_line(at: LoadPoint) -> String {
    let (hold, name) = at.hold();
    format!(
        "{name} {} {}\n",
        i32::from(hold.set.load(Ordering::SeqCst)),
        i32::from(hold.reached.load(Ordering::SeqCst))
    )
}

/// A freeze not yet seen by the graphics thread: its frame clocks are to restart.
static RESTART: AtomicBool = AtomicBool::new(false);

/// `freeze`: the graphics thread's clock pinned to `ms` (None: runs again).
pub fn freeze(ms: Option<u32>) {
    FROZEN_MS.store(ms.map_or(-1, i64::from), Ordering::SeqCst);
    RESTART.store(ms.is_some(), Ordering::SeqCst);
}

/// At the start of each frame on the graphics thread: its clock pinned or let run, as `freeze` asked; at the first
/// frozen frame the frame clocks restart (the clouds', the water's and the grid's phases: they accumulate the
/// frames' times since the game began), and the water's animation runs again from time 0 and frame 0 (its last
/// step time is shared by every mesh the process made: the menu's, an earlier game's), so its frame is the frozen
/// time's own.
pub fn pin_render_clock() {
    let ms = FROZEN_MS.load(Ordering::SeqCst);
    ee_base::time::ee_time_pin(ms);
    if ms >= 0 && RESTART.swap(false, Ordering::SeqCst) {
        restart_frame_clocks(ms as u32);
    }
}

#[cfg(not(test))]
fn restart_frame_clocks(now: u32) {
    crate::gamecpp::render_object::restart_frame_clocks(now);
}
#[cfg(test)]
fn restart_frame_clocks(_: u32) {}

/// The camera updates a `camera` command runs: the halted simulation runs none (the camera's update is the tick's),
/// and a zoom or a move eases in over several.
#[cfg(not(test))]
const CAMERA_UPDATES: u32 = 100;

/// `camera`: the camera's focus at once at world point (x, y), following the terrain, and the camera's updates run
/// until it has settled there (and at the zoom set before).
#[cfg(not(test))]
pub fn camera(x: f32, y: f32) {
    let Some(ui) = crate::screens::ui_objects::ui() else { return };
    let _ = super::host::with_read_lock(|_| {
        let point = ee_base::math::types::Ge3DPoint { x, y, z: 0.0 };
        crate::gamecpp::camera_io::CameraIoHost::new(ui.owner, &ui.session.camera).set_location(point, true, true);
        for _ in 0..CAMERA_UPDATES {
            crate::gamecpp::camera_host::update(ui.owner, &ui.session, 1.0);
        }
    });
}

/// (tests: no camera)
#[cfg(test)]
pub fn camera(_x: f32, _y: f32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_halt_holds_from_its_tick_and_zero_releases_it() {
        halt(100);
        assert!(!holds(99));
        assert!(holds(100));
        assert!(holds(101));
        halt(0);
        assert!(!holds(u64::MAX - 1));
    }

    #[test]
    fn a_comm_hold_names_its_tick_and_reports_the_server_tick() {
        assert_eq!(comm_hold_at(10), None);
        assert_eq!(comm_hold_line(), "commhold -1 -1\n");
        comm_hold(4400);
        assert_eq!(comm_hold_line(), "commhold 4400 -1\n");
        assert_eq!(comm_hold_at(4392), Some(4400));
        assert_eq!(comm_hold_line(), "commhold 4400 4392\n");
        comm_hold(0);
        assert_eq!(comm_hold_at(4400), None);
        assert_eq!(comm_hold_line(), "commhold -1 -1\n");
    }

    /// The load's two holds stand apart: each waits until released, and the other's line stays unset.
    #[test]
    fn each_load_hold_waits_until_released() {
        for (at, name, other) in
            [(LoadPoint::Start, "loadstart", LoadPoint::Loaded), (LoadPoint::Loaded, "loadhold", LoadPoint::Start)]
        {
            assert_eq!(load_hold_line(at), format!("{name} 0 0\n"));
            wait_load_hold(at); // no hold: returns at once
            load_hold(at, true);
            let loader = std::thread::spawn(move || wait_load_hold(at));
            while !at.hold().0.reached.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert_eq!(load_hold_line(at), format!("{name} 1 1\n"));
            assert!(load_hold_line(other).ends_with(" 0 0\n"), "the other hold is not set");
            load_hold(at, false);
            loader.join().unwrap();
            assert_eq!(load_hold_line(at), format!("{name} 0 0\n"));
        }
    }

    #[test]
    fn a_frozen_clock_reads_the_pinned_time_on_this_thread_only() {
        freeze(Some(123_456));
        pin_render_clock();
        assert_eq!(ee_base::time::ee_time_get(), 123_456);
        let other = std::thread::spawn(ee_base::time::ee_time_get).join().unwrap();
        assert_ne!(other, 123_456);
        freeze(None);
        pin_render_clock();
        assert_ne!(ee_base::time::ee_time_get(), 123_456);
    }
}
