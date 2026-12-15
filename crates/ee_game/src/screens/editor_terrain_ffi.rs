//! Terrain palette discovery and the editor's game canvas.
#![allow(clippy::unnecessary_cast)] // c_long is 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use crate::screens::editor_players::SeplHost;
use crate::screens::editor_terrain::{
    TerrainTab, EE_SCREENS_SETN_ENTER, EE_SCREENS_SETN_LEAVE, EE_SCREENS_SETN_MOUSE_MOVE, EE_SCREENS_SETN_UPDATE,
};

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        use super::editor_tabsx::{seel, seelx};
        match op {
            super::editor_terrain::EE_SCREENS_SETN_OP_POST => {
                super::editor_selt_direct::post_editor(i[0] as u32, i[1] as isize as usize, 0);
                0
            }
            900.. => seel(&mut seelx, op, p, i, f),
            _ => super::editor_world::host(op, i, f, |i, f| super::editor_direct::sepl(op, p, i, f)),
        }
    }
}

use std::sync::Arc;

/// Load the terrain palette.
pub fn ee_screens_setn_new(form: *mut c_void, index: &mut u32) -> Arc<TerrainTab> {
    let model = crate::screens::editor_form_ffi::building_model(form as usize);
    let mut t = TerrainTab::from_tables(super::editor_setnx::load(), form as usize, model);
    t.mount(index);
    t.load_previews(|table| {
        let name = crate::gamecpp::db_media::terrain_preview_name(table)?;
        crate::iced_ui::theme::texture(&name).ok()
    });
    t.load_palette(terrain_entry, colour_ramp);

    Arc::new(t)
}

fn terrain_entry(table: usize) -> (String, String) {
    use ee_data::tables::{ee_data_list_count, ee_data_list_get, EeDataList::TerrainTypes};
    let resource = |id: i32| {
        ee_base::util::strings::resource_string_for_get(id as u16)
            .map(|b| String::from_utf8_lossy(&b).trim_end_matches('\0').to_owned())
    };
    let terrain = crate::gamecpp::records::terrain(table);
    let Some(name) = resource(terrain.mNameID) else { return Default::default() };
    let index = terrain.mTerrainType as usize;
    let category = (index < ee_data_list_count(TerrainTypes))
        .then(|| ee_data_list_get(TerrainTypes, index))
        .filter(|p| !p.is_null())
        .and_then(|p| resource(crate::gamecpp::records::terrain_type(p as usize).mNameID))
        .unwrap_or_default();
    (name, category)
}

fn colour_ramp(table: usize) -> Vec<[f32; 3]> {
    let ty = crate::gamecpp::records::terrain_type(table);
    (ty.mFirstColor..=ty.mLastColor).map(|i| crate::gamecpp::db_media::terrain_color_at(i as u32)).collect()
}

/// The lifecycle and mouse callbacks of the game canvas.
pub fn ee_screens_setn_call(tab: &TerrainTab, what: u32, x: f32, y: f32) {
    match what {
        EE_SCREENS_SETN_UPDATE => {
            tab.update(&mut Host);
            tab.canvas.tick();
        }
        EE_SCREENS_SETN_MOUSE_MOVE => {
            tab.mouse_move(&mut Host, [x, y]);
            tab.canvas.input([x, y], Some(tab));
        }
        EE_SCREENS_SETN_ENTER => tab.enter(&mut Host),
        EE_SCREENS_SETN_LEAVE => {
            tab.canvas.cancel();
            tab.leave(&mut Host);
        }
        _ => {}
    }
}

/// The gate's reads (`EE_SCREENS_SETN_GET_*`, `k` an index).
pub fn ee_screens_setn_get(tab: &TerrainTab, what: u32, k: u32) -> i32 {
    tab.get(what, k)
}

pub(crate) fn active_tab() -> Option<Arc<TerrainTab>> {
    let group = crate::screens::editor_form_ffi::editor_handle(crate::screens::editor_form::EE_SCREENS_SEFM_GROUP + 2);
    crate::screens::editor_groups_ffi::terrain_tab(group)
}

/// Select a row without synthesizing a toolkit list event.
pub(crate) fn pick_terrain(row: u32, colour: bool) {
    if let Some(tab) = active_tab() {
        if colour {
            tab.pick_colour(row);
        } else {
            tab.pick_type(&mut Host, row);
        }
    }
}
