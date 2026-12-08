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
//! The verdicts: `halted`, `frozen`, `camera-moved` (poll.rs).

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
    let point = ee_base::math::types::Ge3DPoint { x, y, z: 0.0 };
    crate::gamecpp::camera_io::set_location(&point, true, true);
    for _ in 0..CAMERA_UPDATES {
        crate::gamecpp::camera_io::update(1.0);
    }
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
