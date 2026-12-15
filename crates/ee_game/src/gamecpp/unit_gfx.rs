//! Graphic point lookup for the game renderer.

use crate::preload_media;

/// `EEGraphicObject::mTopPoint` (`top`) / `mDefaultPoint` (`!top`).
pub fn ee_units_gobj_point(gobj: u64, top: bool) -> [f32; 3] {
    preload_media::with_graphic(gobj as usize, |r| {
        let point = if top { r.mTopPoint } else { r.mDefaultPoint };
        [point.x, point.y, point.z]
    })
    .unwrap_or_default()
}
