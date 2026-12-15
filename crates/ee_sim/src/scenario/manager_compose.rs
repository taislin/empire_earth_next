//! Scenario manager teardown, timed effects, camera control and round capture.
//! The save format and record filtering live in `stream`.
// c_long/c_ulong are 32 bits on Windows
#![allow(clippy::unnecessary_cast)]

use crate::scenario::round::camera_step;
pub trait ManagerOps: crate::scenario::cinematic::Media {
    fn delete_list(&mut self, kind: crate::scenario::lists::ScenarioElementKind);
    fn effect_index(&mut self, effect: crate::ids::ScenarioElementId) -> Option<u32>;
    fn line_start(&mut self) -> [f32; 2];
    fn camera_zoom(&mut self) -> f32;
    fn side_scroll_speed(&mut self) -> f32;
    fn camera_set_start(&mut self, at: [f32; 2]);
}
/// `EEScenarioManager::~EEScenarioManager`: the media unloaded, the element lists deleted, the timed queue freed.
pub fn destroy<H: ManagerOps>(h: &mut H) {
    use crate::scenario::lists::*;
    crate::scenario::cinematic::unload_media(h, false);
    for kind in ScenarioElementKind::EDITABLE {
        h.delete_list(kind);
    }
    h.queue(|q| q.entries.clear());
    h.delete_list(ScenarioElementKind::Pending);
}
pub fn set_timed_has_run<H: ManagerOps>(h: &mut H, effect: Option<crate::ids::ScenarioElementId>, flag: bool) {
    let index = effect.and_then(|id| h.effect_index(id));
    h.queue(|q| q.set_has_run(index, flag));
}
/// `MoveCameraToStart`: the camera one step from the line's start towards the scenario's start (`mStartX`,
/// `mStartY`), the step `(mZoom + 0.5) * gSideScrollSpeed`.
pub fn move_camera_to_start<H: ManagerOps>(h: &mut H) {
    let mut at = h.line_start();
    let zoom = h.camera_zoom();
    let speed = h.side_scroll_speed();
    if !h.fields(|f| camera_step(f, &mut at, (zoom + 0.5) * speed)) {
        return;
    }
    h.camera_set_start(at);
}

#[cfg(test)]
#[path = "manager_compose_tests.rs"]
mod tests;
