//! The unit tab's and the trigger tab's object screen's statements answered in Rust (scenario/RTS round 6; were
//! `ee_screenscpp_seunx` and `ee_screenscpp_seobx` cases): the makers (the bitmaps, the actions), the textures, the
//! ghosts and the placements' players, the keys, the picker, the selection controls' start. Each answer issues the
//! call the C++ statement made, on the Rust object it forwarded to.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use ee_render::ge::texobj::EeGeTextureDescription;
use ee_ui::direct::{self, Cpp};

use crate::gamecpp::globals::get;
use crate::gamecpp::records::{cx, g_player, g_world, settings, uc_fields, world_current_player};
use crate::gamecpp::{h, O};
use crate::screens::game_cpp::{Cpp as _, Ffi};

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
    let editor = crate::screens::editor_form_ffi::editor_rust() as usize;
    let id = crate::screens::editor_calls::sefm_selected(editor, index as u32 as isize);
    crate::rts::units::ee_rts_unit_resolve(id) as usize
}

/// `control->StartSelection(point)` (an `EEUICSelectUnits`) / `StartCommand(point)` (an `EEUICCommandUnits`).
fn start(control: usize, command: bool, x: f32, y: f32) {
    let record = direct::with_fields(control as Cpp, |r| r.mKindRecord).unwrap_or(core::ptr::null_mut());
    let ctl = control as *mut c_void;
    // SAFETY: the live control, its kind record and the control (its host)
    unsafe {
        if command {
            let which = crate::screens::command_units::EE_SCREENS_CU_DO_START;
            crate::screens::hud_ctl_ffi::ee_screens_command_units(record.cast(), ctl, which, x, y);
        } else {
            let which = crate::screens::select_units::EE_SCREENS_SU_DO_START;
            crate::screens::hud_ctl_ffi::ee_screens_select_units(record.cast(), ctl, which, x, y);
        }
    }
}

thread_local! {
    /// The statements' kept text (`sSeunxText`).
    static TEXT: core::cell::RefCell<Vec<u8>> = const { core::cell::RefCell::new(Vec::new()) };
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
    let screen_font = || get!(gSeplScreenFont) as isize;
    // SAFETY: (every arm) the statement's live objects, as the C++ statement used them
    unsafe {
        match op {
            EE_SCREENS_SEUNX_COMMAND_UNITS => {
                slot(crate::screens::ui_make::make_command_units(p[1], 0x3f7, i[0] as u32, p[2], true));
            }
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
            EE_SCREENS_SEUN_OP_CARGO_ADD => {
                let complex = crate::gamecpp::records::complex_of(selected_unit(i[0]) as usize);
                let unit = crate::gamecpp::records::unit_handle_opt(cx(complex as _).mCargo[i[1] as u32 as usize]);
                crate::screens::shells_ffi::ee_screens_shell_op_at(
                    p[0] as *const c_void,
                    crate::screens::shells_unit::EE_SCREENS_SKOP_CARGO_ADD,
                    unit as i64,
                    0,
                    core::ptr::null_mut(),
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
                let node = get(player_tree(p[1] as _), w.technology as i32);
                let data = (*ee_sim::tech::tree_objects::node(node as usize)).mData
                    as *const ee_sim::tech::nodes::EeTechNodeDataFields;
                h(O::PlUnloadClassMedia, p[1] as _, &[(*data).mUnitClass as i32 as i64]);
            }
            EE_SCREENS_SEUN_OP_START_SELECTION => start(p[0], false, f[0], f[1]),
            EE_SCREENS_SEUN_OP_START_COMMAND => start(p[0], true, f[0], f[1]),
            EE_SCREENS_SEUN_OP_ROTATION_KEYS => {
                let slot = ee_ui::controlobj::EeUiControlSlot::UpdateKeyboard;
                ee_ui::ctlslots::ee_ui_control_slot(direct::fields(p[0] as Cpp), slot, 0, 0, core::ptr::null());
            }
            // ---- the statements
            EE_SCREENS_SEUNX_NEW_BITMAP => slot(Ffi.bitmap_new()),
            EE_SCREENS_SEUNX_TEXTURE_WIDTH => return Some(Ffi.mm_texture_width(p[1]) as i32),
            EE_SCREENS_SEUNX_BITMAP_TEXTURE_FORM => Ffi.bitmap_set_texture(p[0], p[1], Ffi.form_screen(p[2])),
            EE_SCREENS_SEUNX_STRING_REMOVE => {
                if let Some(s) = crate::screens::hud_direct::resource_string(ee_base::string_ids::IDS_SE_REMOVE as i64)
                {
                    TEXT.with(|t| *t.borrow_mut() = s.to_vec());
                }
            }
            EE_SCREENS_SEUNX_BUTTON_SET_TEXT => {
                let mut s = TEXT.with(|t| ee_base::ustring::EeUWideStringObj::from_bytes(&t.borrow()));
                let font = screen_font();
                let set_text = ee_ui::buttonobj::EeUiButtonCall::SetText;
                direct::button_call(p[1] as Cpp, set_text, &s as *const _ as isize, font);
                // SAFETY: the temporary, freed once (the button copied it)
                s.free();
            }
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
            EE_SCREENS_SEUNX_ACTION_MOVE_UNIT => slot(sea_new(EE_SCREENS_SEW_MOVE_UNIT, [0; 4])),
            // i: the shift flag, the player
            EE_SCREENS_SEUNX_DELETE_ACTION => {
                slot(sea_new(EE_SCREENS_SEW_DELETE_UNIT, [-1, i[1], (i[0] != 0) as i32, 0]));
            }
            EE_SCREENS_SEUNX_LOAD_SCENUNIT => {
                let description = EeGeTextureDescription {
                    surface_volatility: 1,
                    frame_format: 0,
                    pixel_depth: settings().mTextureBitDepth as u32,
                    num_mip_levels_to_drop: 0,
                    is_3d_renderable: false,
                    is_transparency_enabled: false,
                    has_alpha: true,
                    create_mipmaps: false,
                    use_texture_pack: true,
                };
                let name = crate::screens::game_cpp::EeScreensShimText::of(b"textures\\scenunit");
                slot(Ffi.texture_load(name, &description as *const _ as usize));
            }
            EE_SCREENS_SEUNX_BITMAP_TEXTURE_SCREEN => {
                Ffi.bitmap_set_texture(p[1], p[2], settings().mScreenID as u32 as u32);
            }
            EE_SCREENS_SEUNX_RELEASE_BITMAP => Ffi.bitmap_dereference(p[1]),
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
            EE_SCREENS_SEUNX_KEY_DELETE => slot(crate::screens::input_direct::key(0xd3) as usize),
            EE_SCREENS_SEUNX_KEY_SHIFT => slot(crate::screens::input_direct::key(0xe1) as usize),
            EE_SCREENS_SEUNX_KEY_PRESSED => {
                return Some(ee_base::input::ffi::ee_input_entity_just_pressed(p[1] as *const _) as i32);
            }
            EE_SCREENS_SEUNX_KEY_DOWN => {
                return Some((ee_base::input::ffi::ee_input_entity_value(p[1] as *const _) != 0) as i32)
            }
            EE_SCREENS_SEUNX_CURRENT_PLAYER => {
                let player = world_current_player(g_world());
                return Some((*crate::gamecpp::records::pl_rts(player as usize)).mPlayerID as u32 as i32);
            }
            EE_SCREENS_SEUNX_SELECT_UNITS => {
                let pair = *(p[2] as *const [usize; 2]);
                slot(crate::screens::ui_make::make_select_units(p[1], 0x3f6, i[0] as u32, pair[0], pair[1], false));
            }
            _ => return crate::screens::editor_more_direct::seunx(op, p, i, f),
        }
    }
    Some(0)
}

/// The trigger tab's object screen's statements answered here (were `ee_screenscpp_seobx` cases: p0 the control or
/// the form, p1 the click, p2 the out slot); None for the C++ host's.
pub(crate) fn seobx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_object::*;
    use crate::screens::editor_trigx::*;
    use crate::screens::game_actions::{EE_SCREENS_GA_TRIGGER_CLICK, EE_SCREENS_GA_TRIGGER_LASSO};
    // SAFETY: p2 the statement's out slot where named
    let out = |v: usize| unsafe { *(p[2] as *mut usize) = v };
    match op {
        EE_SCREENS_SEOB_OP_START_SELECTION => start(p[0], false, f[0], f[1]),
        EE_SCREENS_SEOBX_NEW_CLICK => out(ga_new(EE_SCREENS_GA_TRIGGER_CLICK)),
        EE_SCREENS_SEOBX_NEW_LASSO => out(ga_new(EE_SCREENS_GA_TRIGGER_LASSO)),
        EE_SCREENS_SEOBX_NEW_SELECT => {
            // SAFETY: p[2] holds the lasso handle and receives the new select control
            let lasso = unsafe { *(p[2] as *const usize) };
            out(crate::screens::ui_make::make_select_units(
                p[0],
                crate::screens::editor_ids::EE_SCREENS_SE_TS_OBJECT_SELECT_UNITS as u32,
                i[0] as u32,
                p[1],
                lasso,
                true,
            ));
        }
        EE_SCREENS_SEOBX_CLICK_RELEASE => Ffi.action_dereference(p[0]),
        EE_SCREENS_SEOBX_SELECTED_NAME_ID => {
            let unit = selected_unit(i[0]);
            // SAFETY: the selected unit and its class are live
            return Some(unsafe { (*uc_fields(crate::gamecpp::records::unit_class(unit as _))).mNameStringID } as i32);
        }
        _ => return crate::screens::editor_sorted::seobx(op, i),
    }
    Some(0)
}

// ---- the player tab's shared maker (were `ee_screenscpp_sepx` cases)

thread_local! {
    /// The diplomacy buttons' shared bitmaps (`sSeplDiplomacy`, once EESEUIBDiplomacy's statics): normal, focused,
    /// pressed, each for allies (0) and enemies (1).
    static DIPLOMACY: core::cell::Cell<[[usize; 2]; 3]> = const { core::cell::Cell::new([[0; 2]; 3]) };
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
pub(crate) fn sepx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_players::*;
    use crate::screens::editor_sepl::*;
    use crate::screens::editor_seplx::*;
    use ee_ui::buttonobj::EeUiButtonCall as B;
    let player = || g_player(i[0] as usize);
    let civ_path = || get!(gCivilizationDataPath) as *const c_void;
    let bitmap = || DIPLOMACY.with(|d| d.get()[i[0] as usize][i[1] as usize]);
    let ge_bitmap = |b: usize| {
        // SAFETY: a live GEBitmap (its Rust bitmap)
        unsafe { ee_render::ge::cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>(b) }
    };
    let texture = || {
        let editor = crate::screens::editor_form_ffi::editor_rust() as usize;
        crate::screens::editor_calls::sefm_get(editor, crate::screens::editor_form::EE_SCREENS_SEFM_BUTTON_TEXTURE)
    };
    let shown = |which: B| {
        let b = DIPLOMACY.with(|d| {
            d.get()[if which == B::SetNormalBitmap {
                0
            } else if which == B::SetFocusedBitmap {
                1
            } else {
                2
            }][i[0] as usize]
        });
        direct::button_call(p[0] as Cpp, which, b as isize, 0);
    };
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
            // the diplomacy bitmaps
            EE_SCREENS_SEPX_DIPLO_WIDTH => return Some(Ffi.mm_texture_width(texture()) as i32),
            EE_SCREENS_SEPX_DIPLO_NEW => {
                let b = Ffi.bitmap_new();
                DIPLOMACY.with(|d| {
                    let mut v = d.get();
                    v[i[0] as usize][i[1] as usize] = b;
                    d.set(v);
                });
            }
            EE_SCREENS_SEPX_DIPLO_TEXTURE => Ffi.bitmap_set_texture(bitmap(), texture(), Ffi.form_screen(p[0])),
            EE_SCREENS_SEPX_DIPLO_COORDS => {
                crate::screens::editor_seunx::ee_screens_bitmap_uvs(ge_bitmap(bitmap()), f[0], f[2], f[1], f[3]);
            }
            EE_SCREENS_SEPX_DIPLO_SCALE => {
                ee_render::ge::bmpobj::ee_ge_bmp_set_xy_scale(ge_bitmap(bitmap()), f[0], f[0])
            }
            EE_SCREENS_SEPX_DIPLO_RELEASE => Ffi.bitmap_dereference(bitmap()),
            EE_SCREENS_SEPX_DIPLO_PRESSED => shown(B::SetPressedBitmap),
            EE_SCREENS_SEPX_DIPLO_FOCUSED => shown(B::SetFocusedBitmap),
            EE_SCREENS_SEPX_DIPLO_NORMAL => shown(B::SetNormalBitmap),
            EE_SCREENS_SEPX_DIPLO_UPDATE_HELP => {
                let form = direct::with_fields(p[0] as Cpp, |r| r.mForm as usize).unwrap_or(0);
                direct::form_call(form as Cpp, ee_ui::formobj::EeUiFormCall::UpdateHelpString, 0, 0);
            }
            EE_SCREENS_SEPX_MAKE_DIPLOMACY => {
                use crate::screens::editor_shells::{args, shell, BUTTON};
                let c = *(p[0] as *const EeScreensSeplCtl);
                let d = DIPLOMACY.with(|d| d.get());
                let mut m = args(c.id, p[1], c.index, 0, *f);
                (m.normal, m.focused, m.pressed) = (d[0][1] as isize, d[1][1] as isize, d[2][1] as isize);
                let k = crate::screens::shells_seditor::EE_SCREENS_SK_DIPLOMACY;
                return Some(out(i, shell(BUTTON, k, &[], &m, b"", &[])));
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
                let text = direct::c_text(bytes);
                ee_base::ustring::ee_ustring_assign_text((*names).mCivilizationFile.as_ptr(), text.as_ptr().cast());
            }
            _ => return None,
        }
    }
    Some(0)
}
