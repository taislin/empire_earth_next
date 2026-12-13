//! More of the scenario editor's single statements answered in Rust (UI round 14; were cases of
//! `ee_screenscpp_seet`/`_sect`, `_sepl`, `_sepx`, `_sefmx`, `_seltx` and `_seunx` in Scenario
//! Editor/EEUIFScenarioEditor.cpp): the toolkit's calls on its Rust objects, the tables' reads, the file specs.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use ee_base::math::types::GeRectangle;

use crate::screens::mouse_modes::{
    EeScreensBuildGateFields, EeScreensBuildWallFields, EeScreensSeUnitParts, Placement,
};

/// cbindgen:ignore
mod sys {

    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_create;
}

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

/// Resource counts and sorted technology IDs shared by condition and effect screens.
pub(crate) fn seet(op: u32, i: &[i32; 4]) -> Option<i32> {
    use crate::screens::editor_effects::*;
    Some(match op {
        EE_SCREENS_SEET_OP_GRAPHIC_COUNT => ee_render::gfx::geffect_table::ee_gfx_geffect_count() as i32,
        EE_SCREENS_SEET_OP_BEHAVIOR_COUNT => 129,
        EE_SCREENS_SEET_OP_UNIT_TYPE_COUNT => ee_sim::units::uc_rest::ee_units_unit_type_count() as i32,
        EE_SCREENS_SEET_OP_TECH => crate::screens::editor_sorted::tech_at(i[2]),
        _ => return None,
    })
}

/// `EESEOut`: stores a handle in `i[0]` (low 32 bits) and `i[1]` (high 32 bits).
fn out_i(i: &mut [i32; 4], v: usize) -> i32 {
    let v = v as u64;
    i[0] = v as u32 as i32;
    i[1] = (v >> 32) as u32 as i32;
    0
}

pub(crate) fn unit_gate(tab: usize) -> Placement<EeScreensBuildGateFields> {
    EeScreensSeUnitParts::lookup(tab).expect("live unit tab").gate
}

pub(crate) fn unit_wall(tab: usize) -> Placement<EeScreensBuildWallFields> {
    EeScreensSeUnitParts::lookup(tab).expect("live unit tab").wall
}

/// Direct world updates from the Players page.
pub(crate) fn sepl(op: u32, i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_players::*;
    match op {
        EE_SCREENS_SEPL_OP_SET_STANCE => crate::gamecpp::world::ee_gamecpp_world_set_stance(
            crate::gamecpp::records::g_world() as *mut c_void,
            i[0] as u32,
            i[1] as i32,
            i[2] as i32,
        ),
        EE_SCREENS_SEPL_OP_MINIMAP_RECOLOR => crate::gamecpp::minimap::ee_gamecpp_minimap_recolor(),
        _ => return None,
    }
    Some(0)
}

/// Player color, civilization and technology updates.
pub(crate) fn sepx(op: u32, i: &[i32; 4]) -> Option<i32> {
    use crate::screens::editor_sepl::*;
    use crate::screens::editor_seplx::*;
    match op {
        EE_SCREENS_SEPX_SET_PLAYER_COLOR => {
            let mut rgb = [0.0; 3];
            ee_data::tables::ee_data_player_color(i[1] as usize, 0, &mut rgb);
            let player = crate::gamecpp::records::g_player(i[0] as usize);
            if player == 0 {
                return Some(0);
            }
            let pl = crate::gamecpp::pobj(player);
            let changed = [pl.mColor.red, pl.mColor.green, pl.mColor.blue] != rgb;
            ee_sim::units::player_rest::set_player_color(&mut pl.mColor, &mut pl.mShadeColor, rgb);
            return Some(i32::from(changed));
        }
        EE_SCREENS_SEPX_POST_406 | EE_SCREENS_SEPX_POST_407 => {
            let pl = crate::gamecpp::records::g_player(i[0] as usize);
            let epoch = crate::tech_tree::objects::with_tree(crate::tech_tree::objects::player_tree(pl), |t| {
                t.mStartEpoch as isize as usize
            });
            let msg = if op == EE_SCREENS_SEPX_POST_406 { 0x406 } else { 0x407 };
            crate::screens::editor_selt_direct::post_editor(msg, i[0] as isize as usize, epoch);
        }
        EE_SCREENS_SEPX_PLAYER_APPLY_CIV => {
            let pl = crate::gamecpp::records::g_player(i[0] as usize);
            crate::screens::civ_whole_ffi::apply_player_civilization(pl);
        }
        // `GetLoadThread()->Post403((void*)(uintptr_t)i0, i1 != 0)`: a player's tech tree to reload
        EE_SCREENS_SEPX_POST_403 => {
            crate::screens::editor_selt_direct::post_editor(0x403, i[0] as isize as usize, (i[1] != 0) as usize)
        }
        EE_SCREENS_SEPX_TT_LAND_BUILDING => {
            return Some(
                crate::gamecpp::records::with_class_at(i[0] as usize, |class| {
                    i32::from(super::editor_selt::is_land_building(class.category() as u32))
                })
                .unwrap_or(0),
            )
        }
        _ => return None,
    }
    Some(0)
}

/// Quick loads read the scenario from disk. Keep the save's in-memory file
/// and the load's mode independent even when both requests are queued.
fn editor_quick_action(load: bool) -> usize {
    let mut extension = Vec::new();
    super::str_direct::scenario_extension(super::game_cpp::EeScreensShimOut::of(&mut extension));
    named_editor_quick_action(load, &extension)
}

pub(crate) fn named_editor_quick_action(load: bool, name: &[u8]) -> usize {
    crate::gamecpp::game_actions_cpp_host::ga_new_with(super::game_actions::EE_SCREENS_GA_EDITOR_QUICK, |owner| {
        owner.data.name = name.to_vec();
        if load {
            owner.mIsLoad = true;
        } else {
            super::editor_seax::prepare_quick_save(owner);
        }
    })
}

pub(crate) fn new_editor_quick_load() -> usize {
    editor_quick_action(true)
}

/// The form's statements (were `ee_screenscpp_sefmx` cases: p0 the statement's object); None for the C++ host's.
pub(crate) fn sefmx(op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_sefmx::*;
    use crate::screens::editor_selt_direct::{new, post};
    use crate::screens::editor_tabsx::EE_SCREENS_SEX_ASK_EXIT;
    match op {
        EE_SCREENS_SEFMX_NEW_QUICK_ACTION => return Some(out_i(i, editor_quick_action(false))),
        EE_SCREENS_SEFMX_CIVILIZATION_POINTS => {
            let pts = crate::screens::es_direct::civ_builder_points() as u32;
            // construct_editor passes the newly allocated editor, before the manager registers it.
            let Some(owner) = super::world_form::editor_owner(p[1]) else { return Some(0) };
            let mut civ = owner.lock().unwrap();
            civ.mMaxPoints = pts;
            civ.mAvailablePoints = pts;
        }
        EE_SCREENS_SEFMX_NEW_UNIT_PARTS => return Some(out_i(i, EeScreensSeUnitParts::register())),
        EE_SCREENS_SEFMX_DELETE_TAB_GROUP => {
            crate::screens::editor_groups_ffi::remove(p[0] as usize);
        }
        EE_SCREENS_SEFMX_SCROLL_EDGES => {
            let w = crate::screens::obj_direct::gb_window_width();
            let h = crate::screens::obj_direct::gb_window_height();
            crate::gamecpp::game_actions_cpp_host::with_fields(p[0], |fields| {
                fields.data.edges = GeRectangle { bottom: h - 1.0, left: 0.0, right: w - 1.0, top: 0.0 };
            });
        }
        x if x == EE_SCREENS_SEFMX_SEX + EE_SCREENS_SEX_ASK_EXIT => {
            let text = crate::screens::editor_sefmx_direct::exit_question();
            use super::dialog::request::{Answer, Request};
            let choices = super::question_answers_ffi::scenario_exit().map(|q| q.map(Answer::Question));
            super::dialog_inputs_ffi::show(
                super::dialog::EE_SCREENS_DIALOG_YES_NO_CANCEL,
                Request::new(text, choices),
                false,
            );
        }
        EE_SCREENS_SEFMX_OPEN_CIV_BUILDER => {
            return Some(crate::screens::ui_objects_ffi::post_editor_civ_builder(p[1]));
        }
        EE_SCREENS_SEFMX_NEW_LOAD_THREAD => {
            // `Start the editor load worker`: the handle into i0 (low 32 bits) and i1 (high)
            return Some(out_i(i, new()));
        }
        // `Post401()` (leave the editor and quit), `Post404()`, `Post405()` (start the scenario test)
        EE_SCREENS_SEFMX_POST_401 => post(p[0], 0x401, 0, 0),
        EE_SCREENS_SEFMX_POST_404 => post(p[0], 0x404, 0, 0),
        EE_SCREENS_SEFMX_POST_405 => post(p[0], 0x405, 0, 0),
        EE_SCREENS_SEFMX_THREAD_POST => post(p[0], i[0] as u32 as u32, p[2], 0),
        _ => return None,
    }
    Some(0)
}

/// The load thread and localization file operations.
pub(crate) fn seltx(
    op: u32,
    p: [usize; 2],
    a: [i64; 2],
    transfer: crate::screens::editor_selt::Transfer<'_>,
) -> Option<i64> {
    use crate::screens::editor_selt::*;
    let mut file = ee_base::fs::CppFile(p[1] as *mut c_void);
    if op == EE_SCREENS_SELTX_POST_TEXT {
        let Transfer::Text(text) = transfer else { return None };
        // Each queued notification owns its text until the UI consumes it.
        let action =
            crate::gamecpp::game_actions_cpp_host::ga_new_with(super::game_actions::EE_SCREENS_GA_LOAD_TEXT, |owner| {
                owner.data.text = text.to_vec();
            });
        super::es_direct::post_action(action);
        crate::gamecpp::game_actions_cpp_host::release(action);
        return Some(0);
    }
    Some(match op {
        EE_SCREENS_SELTX_SET_CLASS_MEDIA => {
            let _world = crate::screens::editor_selt_ffi::WorldWriteIfUnlocked::acquire();
            crate::preload::set_unit_class_media(p[1], a[0]);
            0
        }
        EE_SCREENS_SELTX_GHOST => {
            let _world = crate::screens::editor_selt_ffi::WorldWriteIfUnlocked::acquire();
            let rot = if a[1] != 0 {
                let group = super::editor_form_ffi::active_handle(
                    crate::screens::editor_form::EE_SCREENS_SEFM_GROUP
                        + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS as u32,
                );
                crate::screens::editor_unit_ffi::ee_screens_seun_angle(group)
            } else {
                0.0
            };
            sys::ee_units_ghost_create(a[0], ptr::<c_void>(p[1] as usize), rot, 0);
            0
        }
        EE_SCREENS_SELTX_FGETS => {
            let Transfer::Line(line) = transfer else { return None };
            i64::from(file.as_file_mut().as_spec_mut().read_stream_line(line))
        }
        EE_SCREENS_SELTX_WRITE_HEADER => {
            let header = format!("{{Version_{}}}\n\n", a[0] as i32);
            let written = file.as_file_mut().as_spec_mut().write_stream(header.as_bytes());
            i64::from(written == header.len())
        }
        EE_SCREENS_SELTX_MESSAGE | EE_SCREENS_SELTX_FORM_MESSAGE => {
            let Transfer::Text(bytes) = transfer else { return None };
            crate::gamecpp::server_direct::error_display(bytes, None, true);
            0
        }
        EE_SCREENS_SELTX_FOPEN_W | EE_SCREENS_SELTX_FOPEN_R => {
            let mode = if op == EE_SCREENS_SELTX_FOPEN_W { c"w" } else { c"r" };
            file.as_file_mut().fopen(mode) as i64
        }
        EE_SCREENS_SELTX_CLOSE => {
            file.close();
            0
        }
        EE_SCREENS_SELTX_SPEC_FILE => {
            let Transfer::Text(bytes) = transfer else { return None };
            let t = crate::screens::game_cpp::EeScreensShimText::of(bytes);
            crate::screens::fs_direct::spec_set_file(p[1], t);
            0
        }
        EE_SCREENS_SELTX_SPEC_DELETE => {
            crate::screens::fs_direct::spec_delete(p[1]);
            0
        }
        _ => return None,
    })
}

/// The unit tab's statements answered in Rust (were `ee_screenscpp_seunx` cases).
pub(crate) fn seunx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_seunx::*;
    match op {
        EE_SCREENS_SEUNX_POST_402 => {
            crate::screens::editor_selt_direct::post_editor(0x402, i[0] as isize as usize, i[1] as isize as usize);
        }
        EE_SCREENS_SEUNX_MOUSE_TILE => {
            let pos = crate::gamecpp::msg_direct::mouse_position();
            let mut point = ee_base::math::types::Ge3DPoint::default();
            let mut tile = core::ptr::null_mut();
            crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
                core::ptr::from_ref(&pos).cast(),
                &mut tile,
                core::ptr::from_mut(&mut point).cast(),
                true,
            );
            *f = [point.x, point.y, point.z, 0.0];
        }
        EE_SCREENS_SEUNX_GATE_WALL_OF_UNIT => {
            let Some(tech) = crate::gamecpp::records::try_with_unit_class(p[2], |c| c.fields.mTechnology) else {
                return Some(0);
            };
            let pl = crate::gamecpp::records::unit_player(p[2]);
            if pl == 0 {
                return Some(0);
            }
            let node = crate::tech_tree::objects::get(crate::tech_tree::objects::player_tree(pl), tech);
            let wt = crate::tech_tree::objects::unit_class(node.expect("the tree's tech node"), 0);
            unit_gate(p[1]).set(|g| g.wall_type = wt as i32);
        }
        EE_SCREENS_SEUNX_GATE_UPDATE | EE_SCREENS_SEUNX_WALL_UPDATE => {
            let mut call = crate::screens::hud_direct::FormCallHead::default();
            call.o.mForm = super::ui_objects::main_game_form();
            if op == EE_SCREENS_SEUNX_GATE_UPDATE {
                call.o.mGate = Some(unit_gate(p[1]));
                crate::screens::main_form_ffi::ee_screens_gate_update(&mut call, f[0], f[1]);
            } else {
                call.o.mWall = Some(unit_wall(p[1]));
                crate::screens::main_form_ffi::ee_screens_wall_update(&mut call, f[0], f[1]);
            }
        }
        _ => return None,
    }
    Some(0)
}

/// Read one selection into a private status model. The call record lives only through Fill.
pub(crate) fn unit_status(unit: usize) -> crate::screens::editor_unit::status::UnitStatus {
    let mut model = crate::iced_ui::hud_model::HudModel::default();
    let mut call = crate::screens::hud_direct::BoxCallHead {
        o: crate::screens::hud_fields::EeScreensStatusBoxCallObjects {
            mBox: Default::default(),
            mUnit: crate::gamecpp::records::arena_unit_id(unit as u64),
            mComplex: None,
        },
        text: Default::default(),
    };
    crate::screens::status_box_ffi::fill_editor(&mut call, unit != 0, &mut model);
    crate::screens::editor_unit::status::UnitStatus::read(&model)
}
