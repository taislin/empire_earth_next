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
        let p = p.map(|x| x as *mut c_void);
        let (p, i, f) = (p.as_ptr(), i.as_mut_ptr(), f.as_mut_ptr());
        unsafe {
            match op {
                // a terrain type's `mID` (its record at its address)
                crate::screens::editor_terrain::EE_SCREENS_SETN_OP_COLOR_TYPE => {
                    crate::gamecpp::records::terrain_type(*p as usize).mID as i32
                }
                1000.. => {
                    // the statement sequences composed in Rust (editor_setnx.rs) over the C++'s single statements
                    let mut x = statement;
                    let q = [*p as usize, *p.add(1) as usize, *p.add(2) as usize];
                    crate::screens::editor_setnx::compose(
                        &mut x,
                        op,
                        q,
                        &mut *(i as *mut [i32; 4]),
                        &mut *(f as *mut [f32; 4]),
                    )
                    .unwrap_or_else(|| {
                        let (i, f) = (&mut *(i as *mut [i32; 4]), &mut *(f as *mut [f32; 4]));
                        crate::screens::editor_sefmx_direct::setnx(op, q, i, f).unwrap_or(0)
                    })
                }
                900.. => crate::screens::editor_tabsx::seel_host(op, p, i, f),

                _ => crate::screens::editor_world::host(
                    op,
                    &mut *(i as *mut [i32; 4]),
                    &mut *(f as *mut [f32; 4]),
                    |i, f| crate::screens::editor_direct::sepl(op, p, i, f),
                ),
            }
        }
    }
}

/// Terrain table reads and media requests.
fn statement(op: u32, q: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    if let Some(r) = crate::screens::editor_sefmx_direct::setnx(op, q, i, f) {
        return r;
    }
    // a terrain's record (p1 the terrain)
    use crate::screens::editor_setnx::{EE_SCREENS_SETNX_T_COLOR_TYPE, EE_SCREENS_SETNX_T_ID};
    match op {
        EE_SCREENS_SETNX_T_ID => crate::gamecpp::records::terrain(q[1]).mID as i32,
        EE_SCREENS_SETNX_T_COLOR_TYPE => crate::gamecpp::records::terrain(q[1]).mColorType as i32,
        _ => 0,
    }
}

/// `EESETerrainNameLess` (std::sort's order of the editor's terrains): string `first` before string `second`.
pub fn ee_screens_setnx_terrain_less(first: i32, second: i32) -> bool {
    crate::screens::editor_setnx::terrain_less(&mut statement, first, second)
}

use std::sync::Arc;

/// Load the terrain palette.
pub fn ee_screens_setn_new(form: *mut c_void, index: &mut u32) -> Arc<TerrainTab> {
    let model = crate::screens::editor_form_ffi::building_model(form as usize);
    let mut t = TerrainTab::from_tables(&mut Host, form as usize, model);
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
