//! Shared cursor state and the renderer’s borrowed viewport. The mouse owner
//! and renderer share an Arc so neither needs a pointer into the other's fields.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

use ee_base::math::types::{Ge2DPoint, GeRectangle};

use crate::ge::viewport::GeViewport;
use crate::gfx::mouse;

/// Position and its constraints change together. Keep this lock local to
/// arithmetic, never across input callbacks, logging, or rendering.
#[derive(Debug, Default)]
struct Motion {
    position: Ge2DPoint,
    bounds: GeRectangle,
    sensitivity: f32,
}

/// Independent signals use relaxed atomics. The overlay picture is fixed at construction.
#[derive(Debug, Default)]
pub struct MouseSignals {
    pointer: AtomicI32,
    frozen: AtomicBool,
    shift: AtomicBool,
    wheel: AtomicI32,
    overlay: i32,
    motion: Mutex<Motion>,
}

impl MouseSignals {
    pub fn new(overlay: i32, sensitivity: f32) -> Self {
        Self { overlay, motion: Mutex::new(Motion { sensitivity, ..Motion::default() }), ..Self::default() }
    }
    pub fn position(&self) -> Ge2DPoint {
        self.motion.lock().unwrap().position
    }
    pub fn set_position(&self, position: Ge2DPoint) {
        let mut motion = self.motion.lock().unwrap();
        motion.position = mouse::clamp_position(position, &motion.bounds);
    }
    pub fn set_bounds(&self, bounds: GeRectangle, clamp: bool) {
        let mut motion = self.motion.lock().unwrap();
        motion.bounds = bounds;
        if clamp {
            motion.position = mouse::clamp_position(motion.position, &bounds);
        }
    }
    pub fn sensitivity(&self) -> f32 {
        self.motion.lock().unwrap().sensitivity
    }
    pub fn set_sensitivity(&self, sensitivity: f32) {
        self.motion.lock().unwrap().sensitivity = sensitivity;
    }
    pub fn move_by(
        &self,
        desktop: [u32; 2],
        axes: [i32; 2],
        min_x: &mut i32,
        min_y: &mut i32,
    ) -> mouse::EeGfxMouseMove {
        let mut motion = self.motion.lock().unwrap();
        let input = mouse::EeGfxMouseInput {
            position: motion.position,
            bounds: motion.bounds,
            sensitivity: motion.sensitivity,
            desktop_width: desktop[0],
            desktop_height: desktop[1],
            move_x: axes[0],
            move_y: axes[1],
        };
        let movement = mouse::update_move(&input, min_x, min_y);
        if movement.moved {
            motion.position = movement.position;
        }
        movement
    }
    pub fn wheel(&self) -> i32 {
        self.wheel.load(Ordering::Relaxed)
    }
    pub fn set_wheel(&self, value: i32) {
        self.wheel.store(value, Ordering::Relaxed);
    }
    pub fn overlay(&self) -> i32 {
        self.overlay
    }
    pub fn pointer(&self) -> i32 {
        self.pointer.load(Ordering::Relaxed)
    }
    pub fn frozen(&self) -> bool {
        self.frozen.load(Ordering::Relaxed)
    }
    pub fn shift_mode(&self) -> bool {
        self.shift.load(Ordering::Relaxed)
    }

    pub fn set_pointer(&self, shape: i32) {
        self.pointer.store(shape, Ordering::Relaxed);
    }
    pub fn set_frozen(&self, frozen: bool) {
        self.frozen.store(frozen, Ordering::Relaxed);
    }
    pub fn set_shift_mode(&self, shift: bool) {
        self.shift.store(shift, Ordering::Relaxed);
    }
}

struct ViewportAt(*mut GeViewport);
// SAFETY: the viewport owner keeps this viewport live for readers until
// unregistering it, which waits for active reads via the viewport mutex.
unsafe impl Send for ViewportAt {}

static MOUSE: Mutex<Option<Arc<MouseSignals>>> = Mutex::new(None);
static VIEWPORT: Mutex<Option<ViewportAt>> = Mutex::new(None);

pub fn register_mouse(signals: Arc<MouseSignals>) {
    *MOUSE.lock().unwrap() = Some(signals);
}

pub fn unregister_mouse() {
    *MOUSE.lock().unwrap() = None;
}

/// The main viewport registered (NULL: none).
///
/// # Safety
/// `viewport` is NULL or a `GEViewport` that lives until the next call.
pub unsafe fn ee_gfx_main_viewport_set(viewport: *mut GeViewport) {
    *VIEWPORT.lock().unwrap() = (!viewport.is_null()).then_some(ViewportAt(viewport));
}

fn with_mouse<T>(f: impl FnOnce(&MouseSignals) -> T) -> Option<T> {
    MOUSE.lock().unwrap().as_deref().map(f)
}

/// One frame cannot mix a position from an old mouse with replacement cursor signals.
pub fn pointer_state() -> Option<([f32; 2], u32, u32, bool)> {
    with_mouse(|m| {
        let at = m.position();
        ([at.x, at.y], m.pointer().max(0) as u32, m.overlay().max(0) as u32, m.shift_mode())
    })
}

pub fn mouse_position() -> Option<Ge2DPoint> {
    with_mouse(MouseSignals::position)
}

pub fn set_mouse_position(position: Ge2DPoint) {
    with_mouse(|m| m.set_position(position));
}

/// The simulation fixture can place the pointer outside the current client area.
pub fn restore_mouse_position(position: Ge2DPoint) {
    with_mouse(|m| m.motion.lock().unwrap().position = position);
}

pub fn set_mouse_bounds(bounds: GeRectangle, clamp: bool) {
    with_mouse(|m| m.set_bounds(bounds, clamp));
}

pub fn set_mouse_sensitivity(value: f32) {
    with_mouse(|m| m.set_sensitivity(value));
}

pub fn mouse_wheel() -> Option<i32> {
    with_mouse(MouseSignals::wheel)
}

/// `gMouse->mPointer` (the pointer picture: RTSMouse.cpp's and EEMouse.cpp's tables).
pub fn mouse_pointer() -> Option<i32> {
    with_mouse(MouseSignals::pointer)
}

/// `gMouse->mPointer = pointer`.
pub fn set_mouse_pointer(pointer: i32) {
    with_mouse(|m| m.set_pointer(pointer));
}

pub fn set_mouse_shift_mode(enabled: bool) {
    with_mouse(|m| m.set_shift_mode(enabled));
}

pub fn set_mouse_frozen(frozen: bool) {
    with_mouse(|m| m.set_frozen(frozen));
}

/// `gMouse->mOverlay`.
pub fn mouse_overlay() -> Option<i32> {
    with_mouse(MouseSignals::overlay)
}

/// `gMouse->mIsFrozen`.
pub fn mouse_frozen() -> Option<bool> {
    with_mouse(MouseSignals::frozen)
}

/// `gMouse->mSensitivity`.
pub fn mouse_sensitivity() -> Option<f32> {
    with_mouse(MouseSignals::sensitivity)
}

/// A copy of `gViewport` (its rectangles, planes, camera and clipping distances).
pub fn main_viewport() -> Option<GeViewport> {
    VIEWPORT.lock().unwrap().as_ref().map(|v| {
        // SAFETY: viewport registration guarantees validity throughout this read.
        unsafe { std::ptr::read_volatile(v.0) }
    })
}

#[cfg(test)]
#[path = "input_views_tests.rs"]
mod tests;
