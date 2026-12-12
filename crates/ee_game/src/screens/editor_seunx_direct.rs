//! The unit tab's and the trigger tab's object screen's statements answered in Rust (scenario/RTS round 6; were
//! `ee_screenscpp_seunx` and `ee_screenscpp_seobx` cases): the action makers, the
//! ghosts and the placements' players, the keys and the picker. Each answer issues the
//! call the C++ statement made, on the Rust object it forwarded to.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use ee_base::input::{bindings::EntityHandle, hotkey::HotKeyEvent};

use crate::gamecpp::globals::get;
use crate::gamecpp::records::{cx, g_player, g_world, uc_fields, world_current_player};
use crate::gamecpp::{h, O};

/// cbindgen:ignore
mod sys {

    pub(crate) use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
    pub(crate) use ee_sim::units::ghost_body::game::ee_units_ghost_body;
    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_create_gate;
    pub(crate) use ee_sim::units::unit_calls::game::ee_units_unit_call;
}

static SEUNX_TILES: std::sync::Mutex<Vec<[i32; 2]>> = std::sync::Mutex::new(Vec::new());

/// `static_cast<EEAction*>(new EESEARust(kind, NULL, a...))`.
fn sea_new(kind: u32, a: [i32; 4]) -> usize {
    // SAFETY: a new action; the arguments live for the call
    unsafe { sys::ee_screenscpp_sea_new(kind, core::ptr::null_mut(), a.as_ptr()) as usize }
}

/// `static_cast<EEAction*>(new EEARust(kind))` (the editor's click and lasso classes are its constructors).
pub(crate) fn ga_new(kind: u32) -> usize {
    crate::gamecpp::game_actions_cpp_host::ga_new(kind) as usize
}

/// `gUnitPicker.PickUnit(point, 0)` (referenced).
fn pick_unit(x: f32, y: f32) -> usize {
    let point = [x, y];
    // SAFETY: the live picker, a readable point
    unsafe {
        crate::gamecpp::picker::ee_gamecpp_picker_pick(
            crate::gamecpp::picker::unit_picker() as *mut c_void,
            point.as_ptr(),
            0,
            true,
        ) as usize
    }
}

/// `editor->GetSelectedUnit(index)` (the registry's unit of the selection's id).
fn selected_unit(index: i32) -> usize {
    let id = super::editor_form_ffi::selected_unit_id(index as u32);
    crate::rts::units::ee_rts_unit_resolve(id) as usize
}

/// Copy the cargo's identity and display name while the host holds the world.
pub(crate) fn cargo_row(carrier: i32, index: i32) -> Option<(u32, Vec<u8>)> {
    let selected = selected_unit(carrier);
    if selected == 0 {
        return None;
    }
    let unit = {
        let complex = crate::gamecpp::records::complex_of(selected);
        if complex == 0 {
            return None;
        }
        let handle = *cx(complex).mCargo.get(index as usize)?;
        crate::gamecpp::records::unit_handle_opt(handle)
    };
    if unit == 0 {
        return None;
    }
    let name = crate::screens::uit_direct::sh_unit_name_id(unit);
    Some((
        crate::screens::ui14a_direct::sh_unit_id(unit),
        crate::screens::hud_direct::resource_string(name).unwrap_or_default().to_vec(),
    ))
}

/// The unit tab's statements answered here (p0 the made object's out slot, p1 the object, p2 a second one); None for
/// the C++ host's.
pub(crate) fn seunx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_seunx::*;
    use crate::screens::editor_unit::*;
    use crate::screens::editor_whole::*;
    use crate::screens::game_actions::{EE_SCREENS_GA_EDITOR_CLICK, EE_SCREENS_GA_EDITOR_LASSO};
    use crate::screens::mouse_modes::{EeScreensBuildGateFields, EeScreensBuildWallFields};
    use ee_sim::units::ghost_body::{EE_UNITS_GHOST_DO_PREVIEW_GATE, EE_UNITS_GHOST_DO_PREVIEW_PLACEMENT};
    use ee_sim::units::ucb_gate::{EE_UNITS_UCB_DO_CLEAR_GATE_HIGHLIGHTS, EE_UNITS_UCB_DO_FIND_GATE_WALL};
    // SAFETY: p0 the statement's out slot where named
    let slot = |v: usize| unsafe { *(p[0] as *mut usize) = v };
    let mouse = || crate::gamecpp::msg_direct::mouse_position();
    // SAFETY: (every arm) the statement's live objects, as the C++ statement used them
    unsafe {
        match op {
            // ---- the host ops (p0 the tab or the control)
            EE_SCREENS_SEUN_OP_GATE_HIGHLIGHTS => {
                let g = crate::screens::editor_more_direct::unit_gate(p[0]);
                let player = g_player(g.player as u32 as usize) as u64;
                let what = EE_UNITS_UCB_DO_CLEAR_GATE_HIGHLIGHTS;
                ee_sim::units::ucb_gate::game::ee_units_ucb_gate(
                    what,
                    (0, 0),
                    (player, g.wall_type as i32 as i64, 0),
                    0.0,
                    None,
                );
            }
            EE_SCREENS_SEUN_OP_GATE_PLAYER => {
                let g = &*(p[1] as *const EeScreensBuildGateFields);
                slot(g_player(g.player as u32 as usize) as usize);
            }
            EE_SCREENS_SEUN_OP_WALL_PLAYER => {
                let w = &*(p[1] as *const EeScreensBuildWallFields);
                slot(g_player(w.player as u32 as usize) as usize);
            }
            EE_SCREENS_SEUN_OP_UNLOAD_GATE => {
                let g = &*(p[2] as *const EeScreensBuildGateFields);
                let unit_type = (*uc_fields(g.unit_class as usize as _)).mUnitType;
                h(O::PlUnloadClassMedia, p[1] as _, &[unit_type as i32 as i64]);
            }
            EE_SCREENS_SEUN_OP_UNLOAD_WALL => {
                use crate::tech_tree::objects::{get, player_tree};
                let w = &*(p[2] as *const EeScreensBuildWallFields);
                let node = get(player_tree(p[1] as _), w.technology as i32).expect("the tree's tech node");
                let class = crate::tech_tree::objects::nd(node).mUnitClass;
                h(O::PlUnloadClassMedia, p[1] as _, &[class as i64]);
            }
            // ---- the statements
            EE_SCREENS_SEUNX_ACTION_CLICK => slot(ga_new(EE_SCREENS_GA_EDITOR_CLICK)),
            EE_SCREENS_SEUNX_TILES_CLEAR => {
                SEUNX_TILES.lock().unwrap_or_else(|e| e.into_inner()).clear();
            }
            EE_SCREENS_SEUNX_TILES_PUSH => {
                SEUNX_TILES.lock().unwrap_or_else(|e| e.into_inner()).push([i[0] as i32, i[1] as i32]);
            }
            EE_SCREENS_SEUNX_PREVIEW_WALL => {
                let wall = crate::screens::editor_more_direct::unit_wall(p[1]);
                let tiles = SEUNX_TILES.lock().unwrap_or_else(|e| e.into_inner());
                crate::screens::ui15a_direct::preview_wall_rust(&tiles, wall.technology as i32, wall.player as i32);
            }
            EE_SCREENS_SEUNX_ACTION_LASSO => slot(ga_new(EE_SCREENS_GA_EDITOR_LASSO)),
            EE_SCREENS_SEUNX_ACTION_PLACE_UNIT => slot(sea_new(EE_SCREENS_SEW_PLACE_UNIT, [0; 4])),
            EE_SCREENS_SEUNX_ACTION_PLACE_GATE => slot(sea_new(EE_SCREENS_SEW_PLACE_GATE, [0; 4])),
            EE_SCREENS_SEUNX_ACTION_PLACE_WALL => slot(sea_new(EE_SCREENS_SEW_PLACE_WALL, [0; 4])),
            EE_SCREENS_SEUNX_ACTION_ROTATE => slot(sea_new(EE_SCREENS_SEW_ROTATE, [0; 4])),
            EE_SCREENS_SEUNX_ACTION_MOVE_UNIT => slot(sea_new(EE_SCREENS_SEW_MOVE_UNIT, [0; 4])),
            // i: the shift flag, the player
            EE_SCREENS_SEUNX_DELETE_ACTION => {
                slot(sea_new(EE_SCREENS_SEW_DELETE_UNIT, [-1, i[1], (i[0] != 0) as i32, 0]));
            }
            EE_SCREENS_SEUNX_LOCK_ENTER => {
                crate::gamecpp::app_direct::ghost_lock(g_world(), true);
            }
            EE_SCREENS_SEUNX_LOCK_LEAVE => {
                crate::gamecpp::app_direct::ghost_lock(g_world(), false);
            }
            EE_SCREENS_SEUNX_PREVIEW_PLACEMENT => {
                let m = mouse();
                let what = EE_UNITS_GHOST_DO_PREVIEW_PLACEMENT;
                sys::ee_units_ghost_body(what, (0, core::ptr::from_ref(&m) as usize as u64), None);
            }
            EE_SCREENS_SEUNX_PREVIEW_GATE => {
                let m = mouse();
                let what = EE_UNITS_GHOST_DO_PREVIEW_GATE;
                sys::ee_units_ghost_body(
                    what,
                    (0, core::ptr::from_ref(&m) as usize as u64),
                    Some(&mut *(p[2] as *mut i32)),
                );
            }
            EE_SCREENS_SEUNX_FIND_GATE_WALL => {
                let tile = (i[0] as i32 as u32 as i64) | ((i[1] as i32 as u32 as i64) << 32);
                let what = EE_UNITS_UCB_DO_FIND_GATE_WALL;
                let r = ee_sim::units::ucb_gate::game::ee_units_ucb_gate(
                    what,
                    (0, 0),
                    (0, tile, 0),
                    0.0,
                    Some(&mut *(p[2] as *mut i32)),
                );
                return Some((r != 0) as i32);
            }
            EE_SCREENS_SEUNX_CREATE_GATE => {
                let g = crate::screens::editor_more_direct::unit_gate(p[1]);
                let player = g_player(g.player as u32 as usize) as *mut c_void;
                sys::ee_units_ghost_create_gate(0.0, g.unit_class, player);
            }
            EE_SCREENS_SEUNX_SELECTED_COMPLEX => {
                slot(crate::gamecpp::records::complex_of(selected_unit(i[0]) as usize))
            }
            EE_SCREENS_SEUNX_CARGO_UNITS => return Some(cx(p[1] as _).mCargo.len() as u32 as i32),
            EE_SCREENS_SEUNX_PICK_UNIT => slot(pick_unit(f[0], f[1])),
            EE_SCREENS_SEUNX_UNIT_DEREFERENCE => crate::gamecpp::unit_dereference(p[1] as _),
            EE_SCREENS_SEUNX_UNIT_KILL => {
                sys::ee_units_unit_call(ee_sim::units::unit_calls::EE_UNITS_VC_KILL, p[1] as *mut c_void, 0, 0, 0, 0);
            }
            EE_SCREENS_SEUNX_L_DOUBLE => {
                return Some(crate::screens::input_direct::mouse_left_just_double_pressed() as i32)
            }
            EE_SCREENS_SEUNX_KEY_DELETE => slot(crate::screens::input_direct::key(0xd3).0),
            EE_SCREENS_SEUNX_KEY_SHIFT => slot(crate::screens::input_direct::key(0xe1).0),
            EE_SCREENS_SEUNX_KEY_PRESSED => {
                return Some(EntityHandle(p[1]).test(HotKeyEvent::JustPressed) as i32);
            }
            EE_SCREENS_SEUNX_KEY_DOWN => return Some((EntityHandle(p[1]).value() != 0) as i32),
            EE_SCREENS_SEUNX_CURRENT_PLAYER => {
                let player = world_current_player(g_world());
                return Some((*crate::gamecpp::records::pl_rts(player as usize)).mPlayerID as u32 as i32);
            }
            _ => return crate::screens::editor_more_direct::seunx(op, p, i, f),
        }
    }
    Some(0)
}

/// Name of a selected unit or an entry in the sorted object list.
pub(crate) fn seobx(op: u32, _p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_trigx::*;
    match op {
        EE_SCREENS_SEOBX_SELECTED_NAME_ID => {
            let unit = selected_unit(i[0]);
            // SAFETY: the selected unit and its class are live
            Some(unsafe { (*uc_fields(crate::gamecpp::records::unit_class(unit as _))).mNameStringID } as i32)
        }
        _ => crate::screens::editor_sorted::seobx(op, i),
    }
}

// ---- the player tab's shared maker (were `ee_screenscpp_sepx` cases)

thread_local! {
    /// The custom civilization files (`sSepxFiles`: `gCivilizationDataPath->ListFiles("*.civ")`'s, in order).
    static FILES: core::cell::RefCell<ee_base::fs::path_obj::EeFsNameList> =
        const { core::cell::RefCell::new(ee_base::fs::path_obj::EeFsNameList { names: core::ptr::null_mut() }) };
}

/// `EESEOut`: the made object into i0 (low 32 bits) and i1 (high).
fn out(i: &mut [i32; 4], v: usize) -> i32 {
    i[0] = v as u64 as u32 as i32;
    i[1] = (v as u64 >> 32) as u32 as i32;
    0
}

/// `EESEWrite(p1, i3, text)`: the text into the caller's buffer of i3 bytes; its whole length.
fn write(p: [usize; 3], i: &[i32; 4], text: &[u8]) -> i32 {
    let n = text.len().min(i[3].max(0) as usize);
    // SAFETY: p1 holds i3 bytes (the statement's contract)
    unsafe { core::ptr::copy_nonoverlapping(text.as_ptr(), p[1] as *mut u8, n) };
    text.len() as i32
}

/// The shared maker's statements answered here (p0 the control, the editor or the record, p1 a buffer or the form,
/// i0 the player or the bitmap's row); None for the C++ host's.
pub(crate) fn sepx(op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_players::*;
    use crate::screens::editor_sepl::*;
    use crate::screens::editor_seplx::*;
    let player = || g_player(i[0] as usize);
    let civ_path = || get!(gCivilizationDataPath) as *const c_void;
    // SAFETY: (every arm) the statement's live objects, as the C++ statement used them
    unsafe {
        match op {
            x if x == EE_SCREENS_SEPX_WORLD_SET + EE_SCREENS_SEPL_WORLD_POPULATION as u32 => {
                crate::gamecpp::world::ee_gamecpp_world_set_count(g_world() as *mut c_void, true, i[0] as u32);
            }
            EE_SCREENS_SEPX_SET_CITIZENS => {
                let ai = crate::gamecpp::pobj(player()).mComputerPlayer.raw() as u64;
                ee_sim::cp::player_game::ee_cp_pl_set_citizen_percentage(ai, i[3] as f32 * 0.01f32);
            }
            EE_SCREENS_SEPX_AI_SET => {
                let ai = crate::gamecpp::pobj(player()).mComputerPlayer.raw() as u64;
                ee_sim::cp::player_game::ee_cp_pl_set_active(ai, i[3] != 0);
            }
            // the branch's AI choice (the player tab's engine box): the options slot is the id less one
            EE_SCREENS_SEPX_OPTIONS_ENGINE | EE_SCREENS_SEPX_SET_OPTIONS_ENGINE => {
                let id = i[0].clamp(1, 16);
                let slot = crate::gamecpp::hp(
                    O::OptPlayer,
                    crate::gamecpp::records::world_options_ptr(g_world()),
                    &[(id - 1) as i64],
                );
                let fields = crate::gamecpp::records::opt_player_fields(slot);
                if op == EE_SCREENS_SEPX_SET_OPTIONS_ENGINE {
                    (*fields).mEngine = i[3] as u32;
                    return Some(i[3]);
                }
                return Some((*fields).mEngine as i32);
            }
            EE_SCREENS_SEPX_APPLY_ENGINE => {
                if (1..=16).contains(&i[0]) {
                    let pl = crate::gamecpp::records::world_player(g_world(), i[0] as usize);
                    if pl != 0 {
                        let cp = crate::gamecpp::pobj(pl).mComputerPlayer;
                        if !cp.is_null() {
                            crate::ai_host::engine_set(cp.cast::<c_void>(), i[3] as u64);
                        }
                    }
                }
            }
            EE_SCREENS_SEPX_UNIT_LIMIT_MIN | EE_SCREENS_SEPX_UNIT_LIMIT_MAX | EE_SCREENS_SEPX_UNIT_LIMIT_DEFAULT => {
                use crate::gamecpp::options::{option_rules, rule_long};
                let r = option_rules();
                let n = match op {
                    EE_SCREENS_SEPX_UNIT_LIMIT_MIN => &r.unit_limit_minimum,
                    EE_SCREENS_SEPX_UNIT_LIMIT_MAX => &r.unit_limit_maximum,
                    _ => &r.unit_limit_default,
                };
                return Some(rule_long(n) as i32);
            }
            EE_SCREENS_SEPX_COUNT_ACTION => {
                return Some(out(
                    i,
                    sea_new(crate::screens::editor_whole::EE_SCREENS_SEW_PLAYER_COUNT, [i[0], 0, 0, 0]),
                ))
            }
            // the civilization files
            EE_SCREENS_SEPX_FILES_CLEAR => FILES.with(|l| l.borrow_mut().clear()),
            EE_SCREENS_SEPX_FILES_LIST => {
                let path = civ_path();
                FILES.with(|l| ee_base::fs::path_obj::list_names_of(path, c"*.civ".as_ptr(), &mut l.borrow_mut()));
            }
            EE_SCREENS_SEPX_FILES_COUNT => return Some(FILES.with(|l| l.borrow().names().len()) as i32),
            EE_SCREENS_SEPX_FILE_STEM => {
                let name = FILES.with(|l| l.borrow().names()[i[0] as usize].as_bytes().to_vec());
                return Some(write(p, i, &name[..name.len().saturating_sub(4)]));
            }
            // player i0's civilization
            EE_SCREENS_SEPX_PLAYER_CIV => {
                let names = ee_sim::units::player_objects::names_of(player() as u64);
                return Some(write(p, i, &(*names).mCivilizationFile.bytes_vec()));
            }
            EE_SCREENS_SEPX_PLAYER_CIV_CLEAR => {
                let civ = ee_sim::units::player_objects::civilization_of(player() as u64);
                ee_sim::units::player_civ::ee_civ_upgrades_clear(&mut (*civ).mPurchasedUpgrades);
            }
            EE_SCREENS_SEPX_PLAYER_CIV_POINTS => {
                let civ = ee_sim::units::player_objects::civilization_of(player() as u64);
                (*civ).mAvailablePoints = (*civ).mMaxPoints;
            }
            EE_SCREENS_SEPX_PLAYER_SET_CIV => {
                let names = ee_sim::units::player_objects::names_of(player() as u64);
                let bytes = core::slice::from_raw_parts(p[1] as *const u8, i[2].max(0) as usize);
                let text = ee_base::plat_ui::font::c_terminated(bytes);
                ee_base::ustring::ee_ustring_assign_text((*names).mCivilizationFile.as_ptr(), text.as_ptr().cast());
            }
            _ => return None,
        }
    }
    Some(0)
}
