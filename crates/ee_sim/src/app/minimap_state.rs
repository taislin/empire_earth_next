//! The minimap owns its CPU layers, camera geometry, and battle flags.
//! The graphics thread builds its GPU image from those same layers.

use ee_base::math::types::{Ge2DPoint, GeTransformation};

use crate::app::minimap::EeAppMiniMap;

use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;

/// World state shared by the minimap renderer and game simulation.
#[allow(non_snake_case)]
#[derive(Default)]
pub struct EeRtsMiniMapFields {
    /// the view trapezoid's corners (bottom left, bottom right, top left, top right; EEMiniMap::Refresh)
    pub mCorner0: Ge2DPoint,
    pub mCorner1: Ge2DPoint,
    pub mCorner2: Ge2DPoint,
    pub mCorner3: Ge2DPoint,
    pub layers: Box<EeAppMiniMap>,
    /// the 0x40 x 0x40 battle-flag grid (Rust's allocation)
    pub mBattleFlags: Option<Box<[u8; FLAGS_BYTES]>>,
    /// the battle grid's row length and height (0x40)
    pub mBattleFlagsWidth: i32,
    pub mBattleFlagsHeight: i32,
    /// The active flare in world coordinates.
    pub mU1216C: Ge2DPoint,
    /// SetMap's map (RefreshView refreshes only with one)
    pub has_map: bool,
    pub mB12185: bool,
}

const FLAGS_BYTES: usize = 64 * 64;

impl EeRtsMiniMapFields {
    fn new() -> Self {
        Self {
            mBattleFlags: Some(Box::new([0; FLAGS_BYTES])),
            mBattleFlagsWidth: 64,
            mBattleFlagsHeight: 64,
            ..Self::default()
        }
    }
}

// Each world gets a separate owner. A callback can close or replace the world
// without invalidating its in-flight map or restoring it over a newer one.
#[derive(Default)]
pub struct MiniMap {
    active: Mutex<Option<Arc<Owner>>>,
}

impl std::fmt::Debug for MiniMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MiniMap").field("installed", &self.installed()).finish()
    }
}

struct Owner {
    state: Mutex<State>,
    ready: Condvar,
}

enum State {
    Available(Box<EeRtsMiniMapFields>),
    Busy(ThreadId),
}

struct Loan<'a> {
    owner: &'a Owner,
    map: Option<Box<EeRtsMiniMapFields>>,
}

impl Drop for Loan<'_> {
    fn drop(&mut self) {
        *self.owner.state.lock().unwrap() = State::Available(self.map.take().unwrap());
        self.owner.ready.notify_one();
    }
}

impl Owner {
    fn new() -> Self {
        Self { state: Mutex::new(State::Available(Box::new(EeRtsMiniMapFields::new()))), ready: Condvar::new() }
    }

    fn visit<R>(&self, visit: impl FnOnce(&mut EeRtsMiniMapFields) -> R) -> Option<R> {
        let thread = std::thread::current().id();
        let mut state = self.state.lock().unwrap();
        while let State::Busy(writer) = *state {
            // A nested call on the same thread cannot borrow the map twice.
            if writer == thread {
                return None;
            }
            state = self.ready.wait(state).unwrap();
        }
        let State::Available(map) = std::mem::replace(&mut *state, State::Busy(thread)) else { unreachable!() };
        drop(state);
        // No lock spans terrain, unit or renderer callbacks. Return the map even on unwind.
        let mut loan = Loan { owner: self, map: Some(map) };
        loan.map.as_deref_mut().map(visit)
    }
}

impl MiniMap {
    pub fn install(&self) {
        let next = Arc::new(Owner::new());
        *self.active.lock().unwrap() = Some(next);
    }
    pub fn remove(&self) {
        self.active.lock().unwrap().take();
    }
    pub fn installed(&self) -> bool {
        self.active.lock().unwrap().is_some()
    }
    pub fn visit<R>(&self, visit: impl FnOnce(&mut EeRtsMiniMapFields) -> R) -> Option<R> {
        let owner = self.active.lock().unwrap().clone()?;
        owner.visit(visit)
    }
    pub fn ping(&self, [x, y]: [f32; 2]) {
        self.visit(|m| ping(m, Ge2DPoint { x, y }));
    }
}

/// `GETransformation::Apply(const GE2DPoint&, GE2DPoint&)` (the header's inline arithmetic, in its order).
fn apply(t: &GeTransformation, p: Ge2DPoint) -> Ge2DPoint {
    let m = &t.m;
    Ge2DPoint { x: p.y * m[0][1] + p.x * m[0][0] + m[0][3], y: p.x * m[1][0] + p.y * m[1][1] + m[1][3] }
}

/// `RTSMiniMap::Ping`: the cell under a map point (its centre through the map-to-cell transformation, truncated to
/// bytes) flagged as a fresh battle (8). (The original also queued a newly flagged cell in a list nothing read; the
/// list is gone.)
fn ping(m: &mut EeRtsMiniMapFields, point: Ge2DPoint) {
    let center = Ge2DPoint { x: point.x + 0.5, y: point.y + 0.5 };
    let cell = apply(&m.layers.map_to_cell, center);
    // Check both coordinates before flattening. Off-map pings must not
    // wrap into the next row or touch an already destroyed grid.
    if !(0.0..m.mBattleFlagsWidth as f32).contains(&cell.x) || !(0.0..m.mBattleFlagsHeight as f32).contains(&cell.y) {
        return;
    }
    let index = cell.y as usize * m.mBattleFlagsWidth as usize + cell.x as usize;
    if let Some(flag) = m.mBattleFlags.as_mut().and_then(|grid| grid.get_mut(index)) {
        *flag = 8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> GeTransformation {
        let mut m = [[0.0f32; 4]; 4];
        for (i, row) in m.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        GeTransformation { m }
    }

    fn record() -> EeRtsMiniMapFields {
        let mut map = EeRtsMiniMapFields::new();
        map.layers.map_to_cell = identity();
        map
    }

    #[test]
    fn replacing_a_map_during_a_loan_preserves_the_new_layers() {
        let map = MiniMap::default();
        assert!(map.visit(|_| ()).is_none());
        map.install();
        map.visit(|old| {
            old.layers.width = 23;
            map.remove();
            assert!(!map.installed());
            map.install();
            map.visit(|new| new.layers.width = 42).unwrap();
        })
        .unwrap();
        assert_eq!(map.visit(|m| m.layers.width), Some(42));
    }

    #[test]
    fn a_new_map_owns_its_pixels_and_flags() {
        let map = record();
        assert!(map.mBattleFlags.as_ref().unwrap().iter().all(|&b| b == 0));
        assert_eq!((map.mBattleFlagsWidth, map.mBattleFlagsHeight), (64, 64));
        assert!(map.layers.cell_pixels.iter().all(|&cell| cell == 0xf000));
    }

    #[test]
    fn exclusive_loans_reject_recursion_and_restore_the_map_after_unwind() {
        let owner = Owner::new();
        owner
            .visit(|map| {
                map.has_map = true;
                assert!(owner.visit(|_| ()).is_none());
            })
            .unwrap();
        assert!(std::panic::catch_unwind(|| owner.visit(|_| panic!("interrupted"))).is_err());
        assert_eq!(owner.visit(|map| map.has_map), Some(true));
    }

    #[test]
    fn readers_wait_for_the_complete_update_without_holding_the_state_mutex() {
        let owner = Owner::new();
        let (ready, started) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let mut reader = None;
            owner
                .visit(|map| {
                    assert!(owner.state.try_lock().is_ok());
                    map.layers.width = 80;
                    reader = Some(scope.spawn(|| {
                        ready.send(()).unwrap();
                        owner.visit(|m| (m.layers.width, m.layers.height))
                    }));
                    started.recv().unwrap();
                    map.layers.height = 120;
                })
                .unwrap();
            assert_eq!(reader.unwrap().join().unwrap(), Some((80, 120)));
        });
    }

    #[test]
    fn ping_flags_the_cell_under_the_point() {
        let mut r = record();
        // the cell transformation halves the map coordinates
        r.layers.map_to_cell.m[0][0] = 0.5;
        r.layers.map_to_cell.m[1][1] = 0.5;
        ping(&mut r, Ge2DPoint { x: 6.0, y: 9.0 });
        // (6.5 / 2, 9.5 / 2) -> (3, 4)
        let flags = r.mBattleFlags.as_ref().unwrap();
        assert_eq!(flags[4 * 0x40 + 3], 8);
        assert_eq!(flags.iter().filter(|&&b| b != 0).count(), 1);
    }

    #[test]
    fn off_map_pings_do_not_alias_live_cells() {
        let mut r = record();
        for (x, y) in [(64.0, 0.0), (0.0, 64.0), (-1.0, 0.0), (1.0, -1.0), (256.0, 0.0), (f32::NAN, 1.0)] {
            ping(&mut r, Ge2DPoint { x, y });
        }
        ping(&mut r, Ge2DPoint { x: 63.0, y: 63.0 });
        let flags = r.mBattleFlags.as_ref().unwrap();
        assert_eq!(flags[FLAGS_BYTES - 1], 8);
        assert_eq!(flags.iter().filter(|&&b| b != 0).count(), 1);
    }
}
