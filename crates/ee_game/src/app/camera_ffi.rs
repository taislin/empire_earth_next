//! Followed-unit handle storage for `EECameraControl` (`ee_app_camera_unit` is imported by `ee_sim`).

use crate::app::camera::{EE_APP_CAMERA_NO_UNIT, EE_APP_CAMERA_UNIT_A};
use std::sync::atomic::{AtomicU32, Ordering};

/// The world's camera's followed units' ids (were `EECameraControl::mUnitA`, `mUnitB`, two `EEUnitHandle<EEUnit>`s:
/// read on the graphics and the physics threads). One camera (gWorld's).
static UNITS: [AtomicU32; 2] = [AtomicU32::new(EE_APP_CAMERA_NO_UNIT), AtomicU32::new(EE_APP_CAMERA_NO_UNIT)];

/// The followed unit's saved id in `slot` (`mUnitA` 0, `mUnitB` 1), resolved or not.
pub fn ee_app_camera_unit(slot: u32) -> u32 {
    UNITS[(slot != EE_APP_CAMERA_UNIT_A) as usize].load(Ordering::Relaxed)
}

/// The followed unit's id in `slot` stored.
pub fn set_unit(slot: u32, id: u32) {
    UNITS[(slot != EE_APP_CAMERA_UNIT_A) as usize].store(id, Ordering::Relaxed);
}
