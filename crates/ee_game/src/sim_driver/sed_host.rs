//! Scripted scenario editor operations. Read editor and tab state through the same
//! live models as the UI. The numbered operations below access world objects and actions.

use crate::gamecpp as gc;
use std::ffi::{c_void, CStr, CString};

/// The host operations (`p` the object, `a` and `f` the integer and float arguments, `s` a text).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeSimDriverSed {
    // Preserve fixture operation numbers after retiring form, selection and load thread queries.
    TriggerStoring = 10,
    /// `&mBuildWall`, `&mBuildGate` (an EESEUnit)
    UnitBuildWall = 98,
    UnitBuildGate,
    // the actions and messages
    SeaNew,
    PaintNew,
    PaintSetArea,
    PostAction,
    ClickNew,
    TsClickNew,
    ClickSetMessage,
    ClickExecute,
    LassoNew,
    LassoSetSelect,
    LassoSelectInRectangle,
    QuickSaveNew,
    MouseSetPosition,
    // the world
    /// the world's map (0 without one): its terrain for the digest and the ghosts
    WorldMap,
    MapGetTile = Self::WorldMap as u32 + 2,
    TerrainColorType,
    OptionsPlayerColor = Self::TerrainColorType as u32 + 2,
    OptionsPlayerB36,
    PlayerName,
    PlayerCivilizationFile,
    PlayerResourceCap,
    PlayerEnemy,
    NodeUnitPlayer,
    // the ghosts
    GhostsChanged,
    GhostCount,
    GhostAt,
    GhostCreate,
    GhostUnitType,
    GhostTileSize,
    GhostSetFarmSlot,
    GhostSetPosition,
    GhostSetTransformation,
    GhostFillSquare,
    GhostLocationToTile,
    // the scenario manager
    SmTimedCount,
    SmTimedEffect,
    SmTimedTime,
    SmFindCondition = Self::SmTimedTime as u32 + 2,
    SmFindEffect,
    SmFindObject,
    SmObjectIndex,
    SmGetTrigger,
    SmGetObject,
    SmGetArea,
    SmExportText,
    SmImportText,
    SmClearImportErrors,
    SmImportErrorCount,
    SmImportError,
    SmMediaSection,
    SmExportFileName,
    SmAddTimedEffect,
    SmAddPendingCopy,
    SmNewEntry,
    SmSortList,
    SmMoveEntry,
    SmDeleteEntry,
    SmDuplicateEntry,
    TriggerName,
    TriggerText,
    TriggerConditionCount,
    TriggerConditionAt,
    TriggerEffectCount,
    TriggerEffectAt,
    TriggerGetConditionCount,
    TriggerGetConditionAt,
    TriggerGetEffectCount,
    TriggerGetEffectAt,
    TriggerSetIsOn,
    TriggerSetIsLooping,
    TriggerSetConditionDuration,
    TriggerSetName,
    TriggerSetText,
    ConditionName,
    ConditionText,
    ConditionChatText,
    ConditionSetChatText,
    EffectName,
    EffectText,
    EffectMessage,
    EffectNewName,
    EffectFileName,
    EffectDescription,
    EffectSetDescription,
    EffectSetMessage,
    EffectSetNewName,
    EffectObjectCount,
    EffectObjectAt,
    EffectClearObjects,
    EffectPushObject,
    ObjectName,
    ObjectUnitCount,
    ObjectUnitAt,
    AreaName,
    AreaText,
    AreaSelectMode,
    AreaHasRectangle,
    AreaHasAnchor = Self::AreaHasRectangle as u32 + 2,
    AreaAnchorX,
    AreaAnchorY,
    AreaSetRectangle,
    AreaSetAnchor,
    // the files and the save
    StartupPath,
    SaveTextName,
    EditorSaveName,
    SpecNew,
    SpecSetDirectoryStartup,
    SpecSetFile,
    SpecOpenWrite,
    /// the spec's FOpen(s): its open mode ("r", "w") -> 0 opened
    SpecFOpen,
    SpecWrite,
    SpecGets,
    SpecPuts,
    MemNew,
    MemFree,
    MemLoad,
    MemLength,
    ChunkNew,
    ChunkFree,
    ChunkSavePersistent,
    ChunkSaveToFile,
    ChunkLoadFromFile,
    // The civilization builder uses its own model. Keep the step operation IDs stable.
    C12ActionNew = Self::ChunkLoadFromFile as u32 + 27,
}

use EeSimDriverSed as O;

/// The condition form reserves this index for the model-owned hour slider.
pub(crate) const CONDITION_HOUR_INDEX: u32 = 173;

/// cbindgen:ignore
mod sys {
    pub(crate) use ee_sim::units::ghost_body::game::ee_units_ghost_body;
}

// the editor's Rust objects (ee_screens; their declarations with plain pointers)
pub use screens_sys::*;

/// Direct Rust wrappers into `crate::screens::*` and `crate::rts::world` (replaces the old `extern "C"` block).
#[allow(clippy::too_many_arguments, clippy::missing_safety_doc)]
mod screens_sys {
    #[cfg(not(test))]
    use crate::screens::hud_ctl::Rec;
    #[cfg(not(test))]
    use core::ffi::c_void;

    macro_rules! fwd {
        ($body:expr) => {{
            #[cfg(not(test))]
            {
                $body
            }
            #[cfg(test)]
            {
                unreachable!("screens_sys is not called in unit tests")
            }
        }};
    }

    macro_rules! fwd_unsafe {
        ($body:expr) => {
            fwd!(unsafe { $body })
        };
    }

    pub fn ee_screens_segr_tab(g: usize) -> usize {
        let _ = g;
        fwd!(crate::screens::editor_groups_ffi::initialized(g))
    }
    pub fn ee_screens_segr_parts(g: usize) -> usize {
        let _ = g;
        fwd!(crate::screens::editor_groups_ffi::unit_parts(g))
    }
    pub fn ee_screens_segr_call(g: usize, slot: i32, x: f32, y: f32) {
        let _ = (g, slot, x, y);
        fwd!(crate::screens::editor_groups_ffi::dispatch(g, slot, x, y))
    }
    pub fn ee_screens_sets_call(tab: usize, what: u32, a: u32, x: f32, y: f32, p: usize) {
        let _ = (tab, what, a, x, y, p);
        fwd!({
            if let Some(tab) = crate::screens::editor_groups_ffi::trigger_tab(tab) {
                tab.call(what, a, x, y);
            }
        })
    }
    pub fn ee_screens_sets_sub(tab: usize, k: u32, selection: Option<&mut i32>, has: Option<&mut bool>) -> usize {
        let _ = (tab, k, &selection, &has);
        fwd!({
            let Some(tab) = crate::screens::editor_groups_ffi::trigger_tab(tab) else { return 0 };
            let Some((object, index, selected)) = tab.sub(k) else { return 0 };
            if let Some(out) = selection {
                *out = index;
            }
            if let Some(out) = has {
                *out = selected;
            }
            object
        })
    }
    pub fn ee_screens_sets_sub_op(tab: usize, k: u32, what: u32, a: u32, b: u32) -> u32 {
        let _ = (tab, k, what, a, b);
        fwd!(crate::screens::editor_groups_ffi::trigger_tab(tab).map_or(0, |tab| tab.sub_op(k, what, a, b)))
    }
    pub fn ee_screens_sets_sub_call(tab: usize, k: u32, slot: i32, x: f32, y: f32) {
        let _ = (tab, k, slot, x, y);
        fwd!({
            if let Some(tab) = crate::screens::editor_groups_ffi::trigger_tab(tab) {
                tab.sub_call(k, slot, x, y);
            }
        })
    }
    pub fn ee_screens_seun_call(tab: usize, what: u32, a: i32, x: f32, y: f32, p: usize) {
        let _ = (tab, what, a, x, y, p);
        fwd!({
            use crate::screens::editor_unit_ffi::{send_unit_event, UnitEvent};
            if let Some(event) = UnitEvent::decode(what, a != 0, [x, y], p) {
                send_unit_event(tab, event);
            }
        })
    }
    pub fn ee_screens_seun_get(tab: usize, what: u32) -> i32 {
        let _ = (tab, what);
        fwd!(crate::screens::editor_unit_ffi::ee_screens_seun_get(tab, what))
    }
    pub fn ee_screens_seun_angle(tab: usize) -> f32 {
        let _ = tab;
        fwd!(crate::screens::editor_unit_ffi::ee_screens_seun_angle(tab))
    }
    pub fn ee_screens_seun_set_under_mouse(tab: usize, unit: i32) {
        let _ = (tab, unit);
        fwd!(crate::screens::editor_unit_ffi::ee_screens_seun_set_under_mouse(tab, unit))
    }
    pub fn terrain_paint() -> crate::screens::editor_terrain::PaintAction {
        fwd!(crate::screens::editor_terrain_ffi::active_tab()
            .map_or(crate::screens::editor_terrain::PaintAction::None, |t| t.begin_paint()))
    }

    pub fn ee_screens_setn_get(tab: usize, what: u32, k: u32) -> i32 {
        let _ = (tab, what, k);
        fwd!(crate::screens::editor_groups_ffi::terrain_tab(tab)
            .map_or(0, |t| crate::screens::editor_terrain_ffi::ee_screens_setn_get(&t, what, k)))
    }
    #[cfg(not(test))]
    fn sew_ref(action: usize) -> Option<crate::screens::editor_whole::SewActionRef> {
        if action == 0 {
            return None;
        }
        let f: &crate::screens::game_actions::EeScreensGaFields =
            crate::gamecpp::records::at_head_mut(crate::screens::editor_seax::ga_fields(action) as usize, 0);
        f.mAction.clone()
    }
    pub fn ee_screens_sew_area_corner(action: usize, x: i32, y: i32) {
        let _ = (action, x, y);
        fwd!(if let Some(a) = sew_ref(action) {
            crate::screens::editor_whole_ffi::ee_screens_sew_area_corner(&a, x, y);
        })
    }
    pub fn ee_screens_sew_place_push(action: usize, player: i32, unit_type: i32, t: &[[f32; 4]; 4], animation: i32) {
        let _ = (action, player, unit_type, t, animation);
        fwd_unsafe!(if let Some(a) = sew_ref(action) {
            crate::screens::editor_whole_ffi::ee_screens_sew_place_push(
                &a,
                player,
                unit_type,
                t.as_ptr().cast(),
                animation,
            );
        })
    }
    pub fn ee_screens_sew_rotate(action: usize, yaw: f32) {
        let _ = (action, yaw);
        fwd!(if let Some(a) = sew_ref(action) {
            crate::screens::editor_whole_ffi::ee_screens_sew_rotate(&a, yaw);
        })
    }
    pub fn ee_screens_sew_pick_up(action: usize, id: u32) {
        let _ = (action, id);
        fwd!(if let Some(a) = sew_ref(action) {
            crate::screens::editor_whole_ffi::ee_screens_sew_pick_up(&a, id);
        })
    }
    pub fn ee_screens_sew_put_down(action: usize) {
        let _ = action;
        fwd!(if let Some(a) = sew_ref(action) {
            crate::screens::editor_whole_ffi::ee_screens_sew_put_down(&a);
        })
    }
    pub fn ee_screens_sew_wall(action: usize, x0: f32, y0: f32, x1: f32, y1: f32, player: i32, technology: i32) {
        let _ = (action, x0, y0, x1, y1, player, technology);
        fwd!(if let Some(a) = sew_ref(action) {
            crate::screens::editor_whole_ffi::ee_screens_sew_wall(&a, x0, y0, x1, y1, player, technology);
        })
    }
    pub fn ee_screens_sew_gate(action: usize, x: i32, y: i32, player: i32, technology: i32, direction: i32) -> u8 {
        let _ = (action, x, y, player, technology, direction);
        fwd!(sew_ref(action).map_or(0, |a| {
            crate::screens::editor_whole_ffi::ee_screens_sew_gate(&a, x, y, player, technology, direction)
        }))
    }
    pub fn ee_screens_sew_place_unit(action: usize, player: i32) -> u8 {
        let _ = (action, player);
        fwd!(sew_ref(action).map_or(0, |a| crate::screens::editor_whole_ffi::ee_screens_sew_place_unit(&a, player)))
    }
    pub fn ee_screens_sew_cancel(action: usize) {
        let _ = action;
        fwd!(if let Some(a) = sew_ref(action) {
            crate::screens::editor_whole_ffi::ee_screens_sew_cancel(&a);
        })
    }
    pub fn ee_screens_cb_civilization_query(what: u32, index: u32) -> i64 {
        let _ = (what, index);
        fwd!(crate::screens::civ_whole_ffi::ee_screens_cb_civilization_query(what, index))
    }
    pub fn ee_screens_cb_civilization_name(out: &mut [u8]) -> usize {
        let _ = &out;
        fwd_unsafe!({
            let ptr = if out.is_empty() { std::ptr::null_mut() } else { out.as_mut_ptr() };
            crate::screens::civ_whole_ffi::ee_screens_cb_civilization_name(ptr, out.len())
        })
    }
    pub fn ee_screens_cb_last_file(out: &mut [u8]) -> usize {
        let _ = &out;
        fwd_unsafe!({
            let ptr = if out.is_empty() { std::ptr::null_mut() } else { out.as_mut_ptr() };
            crate::screens::civ_whole_ffi::ee_screens_cb_last_file(ptr, out.len())
        })
    }
    pub(crate) fn terrain_tab() -> Option<std::sync::Arc<crate::screens::editor_terrain::TerrainTab>> {
        fwd!(crate::screens::editor_terrain_ffi::active_tab())
    }
    pub(crate) fn pick_terrain(row: u32, colour: bool) {
        let _ = (row, colour);
        fwd!(crate::screens::editor_terrain_ffi::pick_terrain(row, colour))
    }
    pub(crate) fn terrain_mode(mode: crate::screens::editor_terrain::TerrainPaintMode) {
        let _ = mode;
        fwd!(crate::screens::editor_form_ffi::update_model(super::editor(), |m| m.terrain.mode = mode))
    }
    pub(crate) fn edit_map(id: u32, value: String) {
        let _ = &(id, &value);
        fwd!(crate::screens::editor_form_ffi::update_model(super::editor(), |m| m.map_mut().edit(id, value)))
    }
    pub(crate) fn pick_map(id: u32, row: usize) {
        let _ = (id, row);
        fwd!(crate::screens::editor_form_ffi::update_model(super::editor(), |m| m.map_mut().pick(id, row)))
    }
    pub(crate) fn select_map_mode(mode: crate::screens::editor_map::MapMode) {
        let _ = mode;
        fwd!(crate::screens::editor_form_ffi::select_map_mode(super::editor(), mode))
    }
    pub(crate) fn select_elevation_file(name: &str) -> bool {
        let _ = name;
        fwd!(crate::screens::editor_map_ffi::select_elevation_file(name))
    }
    pub(crate) fn create_map() {
        fwd!(crate::screens::editor_map_ffi::create_from_model())
    }
    pub(crate) fn select_elevation_tool(tool: crate::screens::editor_elevation::ElevationTool) {
        let _ = tool;
        fwd!(crate::screens::editor_form_ffi::update_model(super::editor(), |m| m.elevation.select(tool)))
    }
    pub(crate) fn set_elevation(tool: crate::screens::editor_elevation::ElevationTool, value: i32) {
        let _ = (tool, value);
        fwd!(crate::screens::editor_form_ffi::update_model(super::editor(), |m| m.elevation.set_position(tool, value)))
    }
    pub(crate) fn select_object_mode(mode: crate::screens::editor_object::ObjectMode) {
        let _ = mode;
        fwd!(crate::screens::scenario_editor_ffi::select_object_mode(super::editor(), mode))
    }
    pub(crate) fn select_tech_filter(filter: crate::screens::editor_players::TechFilter) {
        let _ = filter;
        fwd!(crate::screens::editor_form_ffi::select_tech_filter(super::editor(), filter))
    }
    pub(crate) fn copy_first_player_to_all() {
        fwd!(crate::screens::ui15a_direct::copy_first_player_to_all())
    }
    pub(crate) fn move_technology(arrow: crate::screens::editor_players::TechArrow) {
        let _ = arrow;
        fwd!(crate::screens::ui15a_direct::move_technology(super::editor(), arrow))
    }
    pub(crate) fn pick_civ(row: usize, index: u32) {
        let _ = (row, index);
        fwd!(crate::screens::editor_form_ffi::update_model(super::editor(), |m| m.player_civs[row].select(index)))
    }
    pub(crate) fn pick_engine(row: usize, index: u32) {
        let _ = (row, index);
        fwd!(crate::screens::editor_form_ffi::update_model(super::editor(), |m| m.player_engines[row].select(index)))
    }
    pub(crate) fn pick_epoch(field: crate::screens::editor_players::epochs::EpochField, index: u32) {
        let _ = (field, index);
        fwd!(crate::screens::editor_form_ffi::update_model(super::editor(), |m| field
            .select(&mut m.player_epochs, index)))
    }

    pub(crate) fn choose_player(line: usize) {
        let _ = line;
        fwd!(crate::screens::editor_form_ffi::choose_player(line))
    }

    pub(crate) fn toggle_diplomacy(control: u32) {
        let _ = control;
        fwd!(crate::screens::editor_form_ffi::toggle_diplomacy(super::editor(), control))
    }

    pub(crate) fn choose_player_count(line: usize) {
        let _ = line;
        fwd!(crate::screens::ui15a_direct::choose_player_count(line))
    }
    pub(crate) fn select_player_page(page: crate::screens::editor_players::PlayerPage) {
        let _ = page;
        fwd!(crate::screens::ui15a_direct::select_player_page(page))
    }
    pub(crate) fn select_unit_filter(filter: crate::screens::editor_unit::UnitFilter) {
        let _ = filter;
        fwd!(crate::screens::editor_form_ffi::select_unit_filter(super::editor(), filter))
    }
    // The script can check a palette radio and fire its refresh event in separate steps.
    pub(crate) fn check_palette(palette: crate::screens::editor_unit::UnitPalette) {
        let _ = palette;
        fwd!(crate::screens::editor_form_ffi::update_model(super::editor(), |m| m.unit_palette = palette))
    }
    pub(crate) fn fire_palette() {
        fwd!(crate::screens::editor_form_ffi::select_unit_palette(super::editor(), editor_snapshot().unit_palette))
    }

    pub(crate) fn select_brush(size: u32) {
        let _ = size;
        fwd!(crate::screens::editor_form_ffi::update_brush(|brush| brush.size = size))
    }
    pub(crate) fn brush_highlight(at: [f32; 2], centered: bool) {
        let _ = (at, centered);
        fwd!(crate::screens::editor_form_ffi::update_brush(|brush| brush.highlight(at[0], at[1], centered)))
    }
    pub(crate) fn editor_snapshot() -> crate::screens::editor_form::EditorModel {
        fwd!(crate::screens::editor_form_ffi::editor_snapshot())
    }

    pub fn tab_group(group: u32) -> usize {
        let _ = group;
        fwd!(crate::screens::editor_form_ffi::editor_handle(crate::screens::editor_form::EE_SCREENS_SEFM_GROUP + group))
    }

    pub fn view_rect() -> [f32; 4] {
        fwd!(super::rect(crate::screens::obj_direct::view_rect()))
    }

    pub fn selected_units() -> impl Iterator<Item = usize> {
        #[cfg(not(test))]
        {
            use crate::screens::ui15a_direct::{sh_editor_selected, sh_editor_selected_count};
            (0..sh_editor_selected_count()).map(sh_editor_selected)
        }
        #[cfg(test)]
        std::iter::empty()
    }

    pub fn scroll_edges() -> [f32; 4] {
        fwd!(crate::screens::ui15a_direct::editor_scroll_edges())
    }

    pub fn sync_load_thread() {
        fwd!(crate::screens::editor_selt_direct::drain_editor_queue())
    }

    pub fn form_call(what: u32, a: i32, p: usize, r: Option<&[f32; 4]>) -> i32 {
        let _ = (what, a, p, r);
        fwd!(crate::screens::editor_form_ffi::sefm_call(what, a, p, r))
    }
    pub fn ee_screens_wall_build(wall: usize) {
        let _ = wall;
        fwd_unsafe!(crate::screens::placement_ffi::ee_screens_wall_build(&Rec::new(wall as *mut _)))
    }
    pub fn ee_screens_wall_cancel(wall: usize) {
        let _ = wall;
        fwd_unsafe!(crate::screens::placement_ffi::ee_screens_wall_cancel(&Rec::new(wall as *mut _)))
    }
    pub fn ee_screens_gate_build(gate: usize, x: f32, y: f32, direction: i32) {
        let _ = (gate, x, y, direction);
        fwd_unsafe!(crate::screens::placement_ffi::ee_screens_gate_build(&Rec::new(gate as *mut _), x, y, direction))
    }
    pub fn ee_screens_gate_cancel(gate: usize) {
        let _ = gate;
        fwd_unsafe!(crate::screens::placement_ffi::ee_screens_gate_cancel(&Rec::new(gate as *mut _)))
    }
    pub fn ee_rts_world_flush_queued_placements(world: usize) {
        let _ = world;
        fwd!(crate::rts::world::ffi::ee_rts_world_flush_queued_placements(world as *mut c_void))
    }
}

fn c_text(text: &[u8]) -> CString {
    CString::new(text.iter().copied().filter(|&b| b != 0).collect::<Vec<u8>>()).expect("no NUL")
}

fn call(op: O, p: usize, a: &[i64], f: &[f32], s: Option<&[u8]>) -> i64 {
    let mut ai = [0i64; 6];
    ai[..a.len()].copy_from_slice(a);
    let mut fi = [0f32; 4];
    fi[..f.len()].copy_from_slice(f);
    if let Some(r) = direct(op, p, &ai, &fi, s) {
        return r;
    }
    let text = s.map(c_text);
    scenario(op, p, &ai, &fi, text.as_deref()).unwrap_or(0)
}

/// The operations whose C++ was a forwarder to Rust or a read of a member in a Rust record: answered here with the
/// same call the C++ made (`None`: the C++ host's, EETestFixture.cpp). The pattern of sim_ops.rs' `direct`.
fn direct(op: O, p: usize, a: &[i64; 6], f: &[f32; 4], s: Option<&[u8]>) -> Option<i64> {
    use ee_sim::scenario::entry as en;
    let _ = f;
    let cpp = p as *mut c_void;
    let null = std::ptr::null_mut::<c_void>();
    let r = match op {
        // the world, the ghosts, the brush (the Rust bodies the C++ forwarded to)
        O::WorldMap => gc::map::world_map() as i64,
        O::NodeUnitPlayer => gc::records::unit_player(p) as i64,
        O::GhostCount => ee_sim::app::ghosts::ee_app_ghost_count() as u32 as i64,
        // the ghost crosses the answer as its id (`to_raw`, 0 past the end)
        O::GhostAt => ee_sim::app::ghosts::at(a[0] as usize).map_or(0, |g| g.to_raw() as i64),
        O::GhostFillSquare => {
            sys::ee_units_ghost_body(GHOST_DO_FILL_SQUARE, (cpp as usize as u64, 0), None);
            0
        }
        // the scenario manager's lists and texts (ee_sim scenario entry.rs)
        O::SmObjectIndex => {
            let objects = ee_sim::scenario::lists::EE_SCENARIO_LIST_OBJECTS;
            en::ee_scenario_en_list(cpp, en::EE_SCENARIO_LS_INDEX_OF, objects, 0, 0, a[0] as *mut c_void) as i32 as i64
        }
        O::SmExportText => en::ee_scenario_en_text(cpp, a[0] as *mut c_void, true, 0, false) as i64,
        O::SmImportText => en::ee_scenario_en_text(cpp, a[0] as *mut c_void, false, a[1] as u32, a[2] != 0) as i64,
        O::SmAddPendingCopy => {
            en::ee_scenario_en_round(cpp, en::EE_SCENARIO_MN_ADD_PENDING, a[0] as *const c_void, 0, 0);
            0
        }
        O::SmSortList => {
            en::ee_scenario_en_list(cpp, en::EE_SCENARIO_LS_SORT, a[0] as u32, 0, 0, null);
            0
        }
        O::SmMoveEntry => {
            let (list, from, up) = (a[0] as u32, a[1] as u32 as i64, (a[2] != 0) as i64);
            en::ee_scenario_en_list(cpp, en::EE_SCENARIO_LS_MOVE, list, from, up, null);
            0
        }
        O::C12ActionNew => crate::won_glue::new_rust_simple_action(2, p) as i64,
        _ => return crate::test_fixture::sed_direct(op, p, a, f, s),
    };
    Some(r)
}

/// The scenario manager's and its elements' members (were EETestFixture.cpp cases; the manager's lists, data and
/// timed queue and the elements are Rust's): read and written on the records (`None`: not one of them).
fn scenario(op: O, p: usize, a: &[i64; 6], f: &[f32; 4], s: Option<&CStr>) -> Option<i64> {
    use ee_sim::ids::ScenarioElementId;
    use ee_sim::scenario::entry as en;
    use ee_sim::scenario::lists::*;
    use ee_sim::scenario::store;
    use ee_sim::wide_text::WideText;
    use ee_sim::world::unit_arrays::VecMember;
    let e = p as *mut c_void;
    let null = std::ptr::null_mut::<c_void>();
    let index = a[0] as usize;
    let elem_id = || ScenarioElementId::from_raw(p as u64).expect("live scenario element id");
    let bytes = || s.map_or(&[][..], CStr::to_bytes);
    // `*string = s` (`operator=(const char*)`)
    let set_text = |w: &mut WideText| w.assign_bytes(bytes());
    // `*string = UWideString(s)`
    let set_wide = |w: &mut WideText| w.assign_bytes(bytes());
    let mgr_id = || ee_sim::ids::ScenarioManagerId::from_raw(p as u64).expect("live manager id");
    let at = |list: u32| {
        store::with_manager(mgr_id(), |mgr| {
            mgr.lists.list(list).get(a[0] as u32 as usize).map_or(0, |id| id.to_raw() as i64)
        })
        .unwrap_or(0)
    };
    let find = |list: u32| en::ee_scenario_en_list(e, en::EE_SCENARIO_LS_FIND, list, a[0] as i32 as i64, 0, null);
    Some(match op {
        O::SmTimedCount => store::with_manager(mgr_id(), |mgr| mgr.timed.entries.len() as u32 as i64).unwrap_or(0),
        O::SmTimedEffect => {
            store::with_manager(mgr_id(), |mgr| mgr.timed.entries[a[0] as u32 as usize].mEffectIndex as i64)
                .unwrap_or(0)
        }
        O::SmTimedTime => {
            store::with_manager(mgr_id(), |mgr| mgr.timed.entries[a[0] as u32 as usize].mTime as i64).unwrap_or(0)
        }
        O::SmAddTimedEffect => {
            store::with_manager_mut(mgr_id(), |mgr| mgr.timed.add(a[0] as i32, a[1] as u32, false));
            0
        }
        O::SmFindCondition => find(EE_SCENARIO_LIST_CONDITIONS),
        O::SmFindEffect => find(EE_SCENARIO_LIST_EFFECTS),
        O::SmFindObject => find(EE_SCENARIO_LIST_OBJECTS),
        O::SmGetTrigger => at(EE_SCENARIO_LIST_TRIGGERS),
        O::SmGetObject => at(EE_SCENARIO_LIST_OBJECTS),
        O::SmGetArea => at(EE_SCENARIO_LIST_AREAS),
        O::SmClearImportErrors => {
            store::with_manager_mut(mgr_id(), |mgr| mgr.data.mImportErrors.clear());
            0
        }
        O::SmImportErrorCount => {
            store::with_manager(mgr_id(), |mgr| mgr.data.mImportErrors.items.len() as i64).unwrap_or(0)
        }
        O::SmNewEntry => {
            en::ee_scenario_en_list(e, en::EE_SCENARIO_LS_NEW, a[0] as u32, 0, 0, null);
            0
        }
        O::SmDeleteEntry => {
            let i = a[1] as u32 as i64;
            (en::ee_scenario_en_list(e, en::EE_SCENARIO_LS_DELETE, a[0] as u32, i, 0, null) != 0) as i64
        }
        O::SmDuplicateEntry => {
            let i = a[1] as u32 as i64;
            en::ee_scenario_en_list(e, en::EE_SCENARIO_LS_DUPLICATE, a[0] as u32, i, 0, null);
            0
        }
        O::TriggerConditionCount | O::TriggerGetConditionCount => {
            store::with_trigger(elem_id(), |tr| tr.mConditions.items.len() as i64).unwrap_or(0)
        }
        O::TriggerConditionAt | O::TriggerGetConditionAt => {
            store::with_trigger(elem_id(), |tr| tr.mConditions.items[index].to_raw() as i64).unwrap_or(0)
        }
        O::TriggerEffectCount | O::TriggerGetEffectCount => {
            store::with_trigger(elem_id(), |tr| tr.mEffects.items.len() as i64).unwrap_or(0)
        }
        O::TriggerEffectAt | O::TriggerGetEffectAt => {
            store::with_trigger(elem_id(), |tr| tr.mEffects.items[index].to_raw() as i64).unwrap_or(0)
        }
        O::TriggerSetIsOn => {
            store::with_trigger_mut(elem_id(), |tr| tr.mFields.mIsOn = a[0] != 0);
            0
        }
        O::TriggerSetIsLooping => {
            store::with_trigger_mut(elem_id(), |tr| tr.mFields.mIsLooping = a[0] != 0);
            0
        }
        O::TriggerSetConditionDuration => {
            store::with_trigger_mut(elem_id(), |tr| tr.mFields.mConditionDuration = a[0] as u32);
            0
        }
        O::TriggerSetName => {
            store::with_trigger_mut(elem_id(), |tr| set_wide(&mut tr.mName));
            0
        }
        O::TriggerSetText => {
            store::with_trigger_mut(elem_id(), |tr| set_wide(&mut tr.mText));
            0
        }
        O::ConditionSetChatText => {
            store::with_condition_mut(elem_id(), |c| set_text(&mut c.mChatText));
            0
        }
        O::EffectSetDescription => {
            store::with_effect_mut(elem_id(), |ef| set_text(&mut ef.mDescription));
            0
        }
        O::EffectSetMessage => {
            store::with_effect_mut(elem_id(), |ef| set_text(&mut ef.mMessage));
            0
        }
        O::EffectSetNewName => {
            store::with_effect_mut(elem_id(), |ef| set_text(&mut ef.mNewName));
            0
        }
        O::EffectObjectCount => store::with_effect(elem_id(), |ef| ef.mObjects.items.len() as i64).unwrap_or(0),
        O::EffectObjectAt => store::with_effect(elem_id(), |ef| ef.mObjects.items[index] as i64).unwrap_or(0),
        O::EffectClearObjects => {
            store::with_effect_mut(elem_id(), |ef| ef.mObjects.assign(&[]));
            0
        }
        O::EffectPushObject => {
            store::with_effect_mut(elem_id(), |ef| ef.mObjects.push(a[0] as u32));
            0
        }
        O::ObjectUnitCount => store::with_object(elem_id(), |ob| ob.mUnits.items.len() as i64).unwrap_or(0),
        O::ObjectUnitAt => store::with_object(elem_id(), |ob| ob.mUnits.items[index] as i64).unwrap_or(0),
        O::AreaSelectMode => store::with_area(elem_id(), |ar| ar.mFields.mSelectMode as i64).unwrap_or(0),
        O::AreaHasRectangle => store::with_area(elem_id(), |ar| ar.mFields.mHasRectangle as i64).unwrap_or(0),
        O::AreaHasAnchor => store::with_area(elem_id(), |ar| ar.mFields.mHasAnchor as i64).unwrap_or(0),
        O::AreaAnchorX => store::with_area(elem_id(), |ar| ar.mFields.mAnchor.mX as i64).unwrap_or(0),
        O::AreaAnchorY => store::with_area(elem_id(), |ar| ar.mFields.mAnchor.mY as i64).unwrap_or(0),
        O::AreaSetRectangle => {
            en::ee_scenario_en_area_set_rectangle(e, f[0], f[1], f[2], f[3]);
            0
        }
        O::AreaSetAnchor => {
            en::ee_scenario_en_area_set_anchor(e, a[0] as i32, a[1] as i32);
            0
        }
        _ => return None,
    })
}

/// The scenario manager's and its elements' texts (were EETestFixture.cpp text cases), read on the records.
fn scenario_text(op: O, p: usize, a: i64) -> Option<Vec<u8>> {
    use ee_sim::ids::{ScenarioElementId, ScenarioManagerId};
    use ee_sim::scenario::store;
    match op {
        O::SmImportError => {
            return ScenarioManagerId::from_raw(p as u64)
                .and_then(|mid| store::with_manager(mid, |mgr| mgr.data.mImportErrors.items[a as usize].bytes_vec()));
        }
        O::SmExportFileName => {
            return ScenarioManagerId::from_raw(p as u64)
                .and_then(|mid| store::with_manager(mid, |mgr| mgr.data.mExportFileName.bytes_vec()));
        }
        _ => {}
    }
    let id = ScenarioElementId::from_raw(p as u64)?;
    match op {
        O::TriggerName => store::with_trigger(id, |t| t.mName.bytes_vec()),
        O::TriggerText => store::with_trigger(id, |t| t.mText.bytes_vec()),
        O::ConditionName => store::with_condition(id, |c| c.mName.bytes_vec()),
        O::ConditionText => store::with_condition(id, |c| c.mText.bytes_vec()),
        O::ConditionChatText => store::with_condition(id, |c| c.mChatText.bytes_vec()),
        O::EffectName => store::with_effect(id, |ef| ef.mName.bytes_vec()),
        O::EffectText => store::with_effect(id, |ef| ef.mText.bytes_vec()),
        O::EffectMessage => store::with_effect(id, |ef| ef.mMessage.bytes_vec()),
        O::EffectNewName => store::with_effect(id, |ef| ef.mNewName.bytes_vec()),
        O::EffectFileName => store::with_effect(id, |ef| ef.mFileName.bytes_vec()),
        O::EffectDescription => store::with_effect(id, |ef| ef.mDescription.bytes_vec()),
        O::ObjectName => store::with_object(id, |o| o.mName.bytes_vec()),
        O::AreaName => store::with_area(id, |ar| ar.mName.bytes_vec()),
        O::AreaText => store::with_area(id, |ar| ar.mText.bytes_vec()),
        _ => None,
    }
}

/// ee_sim ghost_body.rs' `EE_UNITS_GHOST_DO_FILL_SQUARE`.
const GHOST_DO_FILL_SQUARE: i32 = 1;

/// An operation with integer arguments.
pub fn h(op: O, p: usize, a: &[i64]) -> i64 {
    call(op, p, a, &[], None)
}

/// An operation with integer and float arguments.
pub fn hf(op: O, p: usize, a: &[i64], f: &[f32]) -> i64 {
    call(op, p, a, f, None)
}

/// An operation with a text.
pub fn hs(op: O, p: usize, s: &str) -> i64 {
    call(op, p, &[], &[], Some(s.as_bytes()))
}

/// An operation with integer arguments and a text.
pub fn hsa(op: O, p: usize, a: &[i64], s: &str) -> i64 {
    call(op, p, a, &[], Some(s.as_bytes()))
}

/// An operation with a text of bytes.
pub fn hsb(op: O, p: usize, s: &[u8]) -> i64 {
    call(op, p, &[], &[], Some(s))
}

/// A text the object holds (its bytes).
pub fn htb_s(op: O, p: usize, a: i64, s: Option<&str>) -> Vec<u8> {
    scenario_text(op, p, a).or_else(|| crate::test_fixture::sed_direct_text(op, p, a, s)).unwrap_or_default()
}

/// A text the object holds (its bytes).
pub fn htb(op: O, p: usize, a: i64) -> Vec<u8> {
    htb_s(op, p, a, None)
}

/// A text the object holds.
pub fn ht(op: O, p: usize, a: i64) -> String {
    String::from_utf8_lossy(&htb(op, p, a)).into_owned()
}

/// A text the host makes of `s`.
pub fn hts(op: O, p: usize, a: i64, s: &str) -> String {
    String::from_utf8_lossy(&htb_s(op, p, a, Some(s))).into_owned()
}

/// The C++'s `Num`: an unsigned long printed as a long.
pub fn num(v: u32) -> String {
    (v as i32).to_string()
}

fn rect(r: ee_base::math::types::GeRectangle) -> [f32; 4] {
    [r.left, r.top, r.right, r.bottom]
}

// ------------------------------------------------------------------------------------------------ the editor

/// The editor form (`gUIManager->GetScenarioEditorForm()`).
pub fn editor() -> usize {
    gc::editor_form()
}

/// A tab's Rust object (`GetTab`).
pub fn tab(g: u32) -> usize {
    // SAFETY: the group's Rust object
    ee_screens_segr_tab(tab_group(g))
}

/// kEditorTabTriggers, kEditorTabUnits, kEditorTabPlayers.
pub fn trigger_tab() -> usize {
    tab(4)
}
pub fn unit_tab() -> usize {
    tab(3)
}
pub(crate) fn tech_filter(word: &str) -> Option<crate::screens::editor_players::TechFilter> {
    use crate::screens::editor_players::TechFilter;
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().player_headings.tech_filter_at(strtoul_0(n)),
        None => TechFilter::from_id(strtoul_0(word)),
    }
}

pub(crate) fn tech_side(word: &str) -> Option<crate::screens::editor_players::tech::Side> {
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().player_headings.tech_side_at(strtoul_0(n)),
        None => crate::screens::editor_players::tech::Side::from_id(strtoul_0(word)),
    }
}

pub(crate) fn game_option(word: &str) -> Option<u32> {
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().game_options.control_at(strtoul_0(n)),
        None => {
            let id = strtoul_0(word);
            (0x15f..=0x17c).contains(&id).then_some(id).filter(|&id| editor_snapshot().game_options.has_control(id))
        }
    }
}

pub(crate) fn diplomacy_control(word: &str) -> Option<u32> {
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().diplomacy.control_at(strtoul_0(n)),
        None => {
            let id = strtoul_0(word);
            crate::screens::editor_players::DiplomacyGrid::position(id).map(|_| id)
        }
    }
}

pub(crate) fn display_epochs(word: &str) -> bool {
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().player_headings.is_display_epochs(strtoul_0(n)),
        None => strtoul_0(word) == 0x15e,
    }
}

pub(crate) fn player_selector(word: &str) -> bool {
    use crate::screens::editor_form::{PLAYER_ID, PLAYER_INDEX};
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => strtoul_0(n) == PLAYER_INDEX,
        None => strtoul_0(word) == PLAYER_ID,
    }
}

pub(crate) fn player_row_id(word: &str) -> Option<u32> {
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().player_headings.player_row_id(strtoul_0(n)),
        None => Some(strtoul_0(word)),
    }
}

pub(crate) fn player_check(word: &str) -> Option<crate::screens::editor_players::PlayerCheck> {
    crate::screens::editor_players::PlayerCheck::by_id(player_row_id(word)?)
}

pub(crate) fn max_players(word: &str) -> bool {
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().player_headings.is_max_players(strtoul_0(n)),
        None => strtoul_0(word) == 0x15c,
    }
}

pub(crate) fn set_all_players(word: &str) -> bool {
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().player_headings.is_set_all(strtoul_0(n)),
        None => strtoul_0(word) == 0x144,
    }
}

pub(crate) fn tech_arrow(word: &str) -> Option<crate::screens::editor_players::TechArrow> {
    use crate::screens::editor_players::TechArrow;
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().player_headings.tech_arrow_at(strtoul_0(n)),
        None => TechArrow::from_id(strtoul_0(word)),
    }
}

pub(crate) fn player_page(word: &str) -> Option<crate::screens::editor_players::PlayerPage> {
    use crate::screens::editor_players::PlayerPage;
    use ee_render::gx::cformat::strtoul_0;
    match word.strip_prefix('%') {
        Some(n) => editor_snapshot().player_headings.tab_at(strtoul_0(n)),
        None => PlayerPage::from_id(strtoul_0(word)),
    }
}

pub(crate) fn toolbar_row(word: &str) -> Option<crate::screens::editor_form::ToolbarRow> {
    use crate::screens::editor_form::{ToolbarRow, TOOLBAR_ROWS};
    use ee_render::gx::cformat::strtoul_0;
    let first = editor_snapshot().toolbar_start?;
    match word.strip_prefix('%') {
        Some(n) => ToolbarRow::at(first, strtoul_0(n)),
        None => {
            let id = strtoul_0(word);
            (0..TOOLBAR_ROWS).filter_map(|i| ToolbarRow::at(0, i)).find(|row| row.id() == id)
        }
    }
}

pub(crate) fn unit_list_control(word: &str) -> Option<u32> {
    use ee_render::gx::cformat::strtoul_0;
    if let Some(slot) = word.strip_prefix('%') {
        let first = editor_snapshot().unit_start?;
        return match strtoul_0(slot).checked_sub(first)? {
            0 => Some(0x3f3),
            10 => Some(0x3f1),
            14 => Some(0x3f2),
            15 => Some(0x3f4),
            _ => None,
        };
    }
    let id = strtoul_0(word);
    (0x3f1..=0x3f4).contains(&id).then_some(id)
}

pub(crate) fn unit_filter(word: &str) -> Option<crate::screens::editor_unit::UnitFilter> {
    use crate::screens::editor_unit::UnitFilter;
    use ee_render::gx::cformat::strtoul_0;
    let first = editor_snapshot().unit_start?;
    match word.strip_prefix('%') {
        Some(n) => UnitFilter::at(first, strtoul_0(n)),
        None => UnitFilter::from_id(strtoul_0(word)),
    }
}

pub(crate) fn unit_palette(word: &str) -> Option<crate::screens::editor_unit::UnitPalette> {
    use crate::screens::editor_unit::UnitPalette;
    use ee_render::gx::cformat::strtoul_0;
    let first = editor_snapshot().unit_start?;
    match word.strip_prefix('%') {
        Some(n) => UnitPalette::at(first, strtoul_0(n)),
        None => UnitPalette::from_id(strtoul_0(word)),
    }
}

pub(crate) fn terrain_row(word: &str) -> Option<crate::screens::editor_terrain::TerrainRow> {
    use crate::screens::editor_terrain::TerrainRow;
    use ee_render::gx::cformat::strtoul_0;
    let first = editor_snapshot().terrain_start?;
    match word.strip_prefix('%') {
        Some(n) => TerrainRow::at(first, strtoul_0(n)),
        None => TerrainRow::from_id(strtoul_0(word)),
    }
}
pub(crate) fn map_row(word: &str) -> Option<crate::screens::editor_map::MapRow> {
    use crate::screens::editor_map::MapRow;
    use ee_render::gx::cformat::strtoul_0;
    let first = editor_snapshot().map_start?;
    match word.strip_prefix('%') {
        Some(n) => MapRow::at(first, strtoul_0(n)),
        None => MapRow::from_id(strtoul_0(word)),
    }
}

pub(crate) fn elevation_row(word: &str) -> Option<crate::screens::editor_elevation::ElevationRow> {
    use crate::screens::editor_elevation::ElevationRow;
    use ee_render::gx::cformat::strtoul_0;
    let first = editor_snapshot().elevation_start?;
    match word.strip_prefix('%') {
        Some(n) => ElevationRow::at(first, strtoul_0(n)),
        None => ElevationRow::from_id(strtoul_0(word)),
    }
}

/// Resolve script references to the logical brush rows without a toolkit handle.
pub(crate) fn brush_row(word: &str) -> Option<crate::screens::editor_brush::BrushRow> {
    use crate::screens::editor_brush::BrushRow;
    use ee_render::gx::cformat::strtoul_0;
    let first = editor_snapshot().brush_start?;
    match word.strip_prefix('%') {
        Some(n) => BrushRow::at(first, strtoul_0(n)),
        None => BrushRow::from_id(strtoul_0(word)),
    }
}

/// A trigger tab sub-screen's Rust object (`GetTriggerSub`).
pub fn trigger_sub(k: u32) -> usize {
    ee_screens_sets_sub(trigger_tab(), k, None, None)
}

/// `TriggerCall`.
pub fn trigger_call(what: u32, a: u32) {
    ee_screens_sets_call(trigger_tab(), what, a, 0.0, 0.0, 0)
}

/// `TriggerSubOp`.
pub fn trigger_sub_op(k: u32, what: u32) -> u32 {
    ee_screens_sets_sub_op(trigger_tab(), k, what, 0, 0)
}

/// `TriggerSubSlot`.
pub fn trigger_sub_slot(k: u32, slot: i32) {
    ee_screens_sets_sub_call(trigger_tab(), k, slot, 0.0, 0.0)
}

/// `UnitCall`.
pub fn unit_call(what: u32) {
    ee_screens_seun_call(unit_tab(), what, 0, 0.0, 0.0, 0)
}

// ------------------------------------------------------------------------------------------------ the actions

/// `new EESEARust(kind, object, a...)` (an EEAction*).
pub fn sea_new(kind: u32, object: usize, a: &[i32]) -> usize {
    let mut v = [kind as i64, 0, 0, 0, 0];
    for (k, x) in a.iter().enumerate() {
        v[k + 1] = *x as i64;
    }
    h(O::SeaNew, object, &v) as usize
}

/// An EESEARust action handle (passed to `ee_screens_sew_*` which reads its typed `mAction`).
pub fn sea_action(action: usize) -> usize {
    action
}

/// `gUserInterface->PostAction`.
pub fn post_action(action: usize) {
    h(O::PostAction, action, &[]);
}

/// An action's `Dereference`.
pub fn deref(action: usize) {
    gc::release_counted(action);
}

/// `new EEMRecord(kind, {id})` (or without a value).
#[allow(clippy::unnecessary_cast)] // (c_ulong is 64-bit on LP64)
pub fn record(kind: i64, id: Option<u32>) -> usize {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    match id {
        Some(id) => new_record(kind as u8, &[V::integer(id as u32 as i64)]),
        None => new_record(kind as u8, &[]),
    }
}

// ------------------------------------------------------------------------------------------------ the scenario

/// The scenario manager.
pub fn sm() -> usize {
    gc::records::g_fields().mScenarioManager as usize
}

/// The scenario manager's name list `which` (GetNames).
pub fn sm_names(which: i64) -> Vec<String> {
    #[cfg(test)]
    {
        let _ = which;
        Vec::new()
    }
    #[cfg(not(test))]
    {
        let mut names: ee_sim::scenario::entry::EeScenarioNames = Vec::new();
        ee_sim::scenario::entry::ee_scenario_en_list_names(sm() as *mut c_void, which as u32, &mut names);
        names.iter().map(|n| String::from_utf8_lossy(n).into_owned()).collect()
    }
}

// ------------------------------------------------------------------------------------------------ the files

/// A file spec in the startup directory's `dir` (its volume and directory set).
pub fn spec_in(dir: &str) -> usize {
    let spec = h(O::SpecNew, 0, &[]) as usize;
    gc::h(gc::O::FileSpecSetVolumeStartup, spec, &[]);
    hs(O::SpecSetDirectoryStartup, spec, dir);
    spec
}

/// data\Scenarios\`name`.
pub fn scenario_spec(name: &str) -> usize {
    let spec = spec_in("data\\Scenarios\\");
    hs(O::SpecSetFile, spec, name);
    spec
}

/// The trigger text file `index` (data\Scenarios\smtext<index>.lcl).
pub fn text_spec(index: i64) -> usize {
    scenario_spec(&format!("smtext{index}.lcl"))
}

/// `fgets` of an FOpen'ed spec (at most `size` - 1 bytes): the line, or None at the end.
pub fn spec_gets(spec: usize, size: usize) -> Option<Vec<u8>> {
    let mut buffer = vec![0u8; size];
    if h(O::SpecGets, spec, &[buffer.as_mut_ptr() as i64, size as i64]) == 0 {
        return None;
    }
    let n = buffer.iter().position(|&b| b == 0).unwrap_or(size);
    buffer.truncate(n);
    Some(buffer)
}

/// `fputs` to an FOpen'ed spec.
pub fn spec_puts(spec: usize, text: &[u8]) {
    hsb(O::SpecPuts, spec, text);
}

/// A memory file's written length.
pub fn mem_length(file: usize) -> u32 {
    let mut n: u32 = 0;
    h(O::MemLength, file, &[&mut n as *mut u32 as i64]);
    n
}

/// A memory file's position.
pub fn mem_position(file: usize) -> i32 {
    let mut n: i32 = 0;
    ee_base::fs::CppFile(file as *mut _).position(&mut n);
    n
}

/// `length` bytes of a memory file's data from `start`.
pub fn mem_bytes(file: usize, start: usize, length: u32) -> Vec<u8> {
    let data = gc::h(gc::O::FxMemoryData, file, &[]) as usize;
    if data == 0 || length == 0 {
        return Vec::new();
    }
    // SAFETY: the memory file's buffer holds the written bytes
    unsafe { std::slice::from_raw_parts((data + start) as *const u8, length as usize) }.to_vec()
}

// ------------------------------------------------------------------------------------------------ the step

/// A step's code: its output lines pushed.
pub type StepCode<'a> = Box<dyn FnMut(&mut Vec<String>) + 'a>;

struct StepContext<'a, 'b> {
    code: &'a mut (dyn FnMut(&mut Vec<String>) + 'b),
    out: &'a mut Vec<String>,
}

fn run_code(ctx: *mut c_void) {
    // SAFETY: the context run_step passed; the driver waits for the step
    let c = gc::records::at_head_mut::<StepContext>(ctx as usize, 0);
    (c.code)(c.out);
}

/// `code` run as a step on the UI thread (its output into `out`); false when it did not finish within a minute.
pub fn run_step(mut code: StepCode<'_>, out: &mut Vec<String>) -> bool {
    let mut ctx = StepContext { code: &mut *code, out };
    // SAFETY: the host runs `run_code` on the UI thread while this thread waits for it
    super::sed_run::run(run_code, core::ptr::from_mut(&mut ctx).cast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts() {
        let r = ee_base::math::types::GeRectangle { bottom: 4.0, left: 1.0, right: 3.0, top: 2.0 };
        assert_eq!(rect(r), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(num(u32::MAX), "-1");
        assert_eq!(c_text(b"a\0b").as_bytes(), b"ab");
    }
}
