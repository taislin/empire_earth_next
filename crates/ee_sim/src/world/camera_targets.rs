//! Camera flags used by both rendering and simulation. A slot owns one unit
//! reference. The holder releases it before publishing the empty slot.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::geom::viewport::GeViewport;

const NONE: u32 = u32::MAX;

/// The scene copies the game viewport once per frame, then changes the
/// frame's depth range between passes. Keep the game projection separate.
#[derive(Debug, Default)]
pub struct FrameViewport(std::sync::RwLock<GeViewport>);

impl FrameViewport {
    pub fn snapshot(&self) -> GeViewport {
        *self.0.read().unwrap()
    }

    pub fn publish(&self, viewport: GeViewport) {
        *self.0.write().unwrap() = viewport;
    }

    pub fn set_depth_range(&self, near: f32, far: f32) -> GeViewport {
        let mut viewport = self.0.write().unwrap();
        viewport.near_depth = near;
        viewport.far_depth = far;
        *viewport
    }
}

#[derive(Debug)]
pub struct CameraTargets {
    pub frame: FrameViewport,
    zoom: AtomicU32,
    ids: [AtomicU32; 2],
    free: AtomicBool,
    following: AtomicBool,
    reset_target: AtomicBool,
    projection: std::sync::RwLock<(GeViewport, bool)>,
}

impl Default for CameraTargets {
    fn default() -> Self {
        Self {
            frame: Default::default(),
            zoom: AtomicU32::new(0),
            ids: [AtomicU32::new(NONE), AtomicU32::new(NONE)],
            free: AtomicBool::new(false),
            following: AtomicBool::new(false),
            reset_target: AtomicBool::new(false),
            projection: Default::default(),
        }
    }
}

impl CameraTargets {
    pub fn set_zoom(&self, value: f32) {
        self.zoom.store(value.to_bits(), Ordering::Relaxed);
    }

    pub fn zoom(&self) -> f32 {
        f32::from_bits(self.zoom.load(Ordering::Relaxed))
    }

    pub fn clipping_and_mode(&self) -> (f32, bool) {
        let (viewport, ortho) = &*self.projection.read().unwrap();
        (viewport.y_clipping_plane, *ortho)
    }

    /// The game viewport and projection mode are changed together. Readers
    /// never retain a lock while accessing models, sound or the world.
    pub fn projection(&self) -> (GeViewport, bool) {
        *self.projection.read().unwrap()
    }

    pub fn set_projection(&self, viewport: GeViewport, orthographic: bool) {
        *self.projection.write().unwrap() = (viewport, orthographic);
    }

    pub fn free(&self) -> bool {
        self.free.load(Ordering::Relaxed)
    }
    pub fn set_free(&self, on: bool) {
        self.free.store(on, Ordering::Relaxed);
    }
    pub fn following(&self) -> bool {
        self.following.load(Ordering::Relaxed)
    }
    pub fn set_following(&self, on: bool) {
        self.following.store(on, Ordering::Relaxed);
    }
    pub fn unit(&self, slot: u32) -> u32 {
        self.ids[usize::from(slot != 0)].load(Ordering::Relaxed)
    }
    pub fn set_unit(&self, slot: u32, id: u32) {
        self.ids[usize::from(slot != 0)].store(id, Ordering::Relaxed);
    }

    /// The physics thread drops the reference immediately. The camera owner
    /// clears its facing point before next reading the camera record.
    pub fn release(&self, slot: u32, drop_reference: impl FnOnce(u32)) {
        let id = self.unit(slot);
        if id != NONE {
            drop_reference(id);
            self.set_unit(slot, NONE);
        }
        if slot != 0 {
            self.reset_target.store(true, Ordering::Release);
        }
    }

    pub fn take_target_reset(&self) -> bool {
        self.reset_target.swap(false, Ordering::AcqRel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_is_local_to_the_camera_and_keeps_the_matching_mode() {
        let a = CameraTargets::default();
        let b = CameraTargets::default();
        let mut view = GeViewport::default();
        view.set_rear_clipping_distance(300.);
        a.set_projection(view, true);
        assert_eq!(a.projection(), (view, true));
        assert_eq!(b.projection(), (GeViewport::default(), false));
        let snapshot = a.projection();
        a.set_projection(GeViewport::default(), false);
        assert_eq!(snapshot, (view, true));
    }

    #[test]
    fn release_keeps_the_reference_visible_until_dropped_and_resets_only_the_second_target() {
        let a = crate::World::new();
        let b = crate::World::new();
        let targets = &a.shared.camera;
        targets.set_following(true);
        targets.set_free(true);
        targets.set_unit(0, 12);
        targets.set_unit(1, 12);
        targets.release(0, |id| assert_eq!((id, targets.unit(0)), (12, 12)));
        assert!(!targets.take_target_reset());
        assert_eq!(targets.unit(1), 12);
        targets.release(1, |id| assert_eq!((id, targets.unit(1)), (12, 12)));
        assert!(targets.take_target_reset());
        assert!(!targets.take_target_reset());
        assert_eq!((targets.unit(0), targets.unit(1)), (NONE, NONE));
        assert!(!b.shared.camera.free() && !b.shared.camera.following());
    }
}
