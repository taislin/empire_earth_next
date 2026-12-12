//! Map tab initialization, elevation file discovery and submission to the world.
use core::ffi::c_void;

use crate::screens::editor_map::{MapRow, MapTab};
use crate::screens::editor_players::SeplHost;

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        use super::editor_tabsx::{semp, sempx};
        semp(&mut sempx, op, i).unwrap_or_else(|| sempx(op, p, i, f))
    }
}

use std::sync::Arc;

/// Reserve stable script indices for the map panel without allocating toolkit controls.
pub fn ee_screens_semp_new(form: *mut c_void, index: &mut u32) -> Arc<MapTab> {
    let model = crate::screens::editor_form_ffi::building_model(form as usize);
    model.lock().map_start = Some(*index);
    *index += MapRow::ALL.len() as u32;
    let tab = MapTab::from_tables(&mut Host, model.clone());
    let styles = crate::gamecpp::with_world_read_lock(|| {
        use ee_sim::rmap::object::{ee_rmap_generator_count, generator_text};
        (0..ee_rmap_generator_count()).map(|i| generator_text(i, true).to_string_lossy().into_owned()).collect()
    });
    let sizes = ee_data::ffi::game_rules().game_options.map_sizes.iter().map(|s| s.name_id as u32).collect();
    {
        let mut model = model.lock();
        let draft = model.map_mut();
        draft.styles = styles;
        draft.sizes = sizes;
    }
    refresh_files(&tab);
    Arc::new(tab)
}

pub(super) fn refresh_files(tab: &MapTab) {
    use crate::screens::startup_files::{directory, file_names};
    let names = file_names(&directory(b"data\\Scenarios\\Elevation Maps\\"));
    tab.model.lock().map_mut().refresh_files(names);
}

pub(crate) fn select_elevation_file(name: &str) -> bool {
    let group = crate::screens::editor_form_ffi::editor_handle(crate::screens::editor_form::EE_SCREENS_SEFM_GROUP);
    let Some(tab) = crate::screens::editor_groups_ffi::map_tab(group) else { return false };
    refresh_files(&tab);
    let mut model = tab.model.lock();
    let Some(index) = model.map.files.iter().position(|f| f.eq_ignore_ascii_case(name.as_bytes())) else {
        return false;
    };
    model.map_mut().pick(0x75, index + 1);
    true
}

/// The scripted editor's `blank` command bypasses the button after setting the file and levels.
pub(crate) fn capture_blank_map_inputs() {
    let group = crate::screens::editor_form_ffi::editor_handle(crate::screens::editor_form::EE_SCREENS_SEFM_GROUP);
    if let Some(tab) = crate::screens::editor_groups_ffi::map_tab(group) {
        let mut model = tab.model.lock();
        model.map_elevation = model.map.elevation();
    }
}

pub(crate) fn create_from_model() {
    let group = crate::screens::editor_form_ffi::editor_handle(crate::screens::editor_form::EE_SCREENS_SEFM_GROUP);
    if let Some(tab) = crate::screens::editor_groups_ffi::map_tab(group) {
        tab.create_from_model(&mut Host);
    }
}

/// The map action receives the inputs captured at submission, even when run after another edit.
pub(crate) fn elevation_input() -> Option<crate::screens::editor_map::MapElevation> {
    crate::screens::editor_form_ffi::editor_snapshot().map_elevation
}
