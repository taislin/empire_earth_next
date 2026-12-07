//! `extern "C"` for the HUD controls on their records (`hud_ctl.rs`): each C++ member forwards here with its record
//! (the class's protected base) and the control (the host's object, `ee_screenscpp_hud_ctl`).
#![allow(clippy::missing_safety_doc)]

use core::ffi::c_void;

use crate::screens::chat_line::{self, EeScreensChatLineFields};
use crate::screens::command_units::{self, EeScreensCommandUnitsFields, *};
use crate::screens::hud_ctl::{Cpp, Rec};
use crate::screens::ping::{self, EeScreensPingFields};
use crate::screens::select_units::{self, EeScreensSelectUnitsFields, *};

/// `EEUICPing`'s constructor part: the bars placed from the location (x, y).
pub unsafe fn ee_screens_ping_init(rec: &mut EeScreensPingFields, ctl: *mut c_void, x: f32, y: f32) {
    if ee_render::ge::list2d::ready() {
        crate::screens::hud_draw::ping_init(ctl);
    }
    ping::init(&Rec::new(rec), &mut PingCpp(ctl), x, y)
}

/// The ping meter's host: its bars on the draw list (`hud_draw.rs`), the rest the C++'s.
struct PingCpp(*mut c_void);

impl crate::screens::hud_ctl::HudHost for PingCpp {
    fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
        if let Some(r) = crate::screens::hud_draw::ping(self.0, op, a, f) {
            return r;
        }
        crate::screens::hud_ctl::HudHost::op(&mut Cpp(self.0), op, a, b, f)
    }
}

/// `EEUICPing::DrawPolygons`.
pub unsafe fn ee_screens_ping_draw(rec: *mut EeScreensPingFields, ctl: *mut c_void) -> i64 {
    ping::draw(&Rec::new(rec), &mut PingCpp(ctl))
}

/// `EEUICPing::SetPing`.
pub unsafe fn ee_screens_ping_set(rec: *mut EeScreensPingFields, ctl: *mut c_void, value: f32) {
    ping::set_ping(&Rec::new(rec), &mut PingCpp(ctl), value)
}

/// The record of the chat line `ctl` (its shell's kind's, `shells_chat.rs`); None for NULL or another control.
pub(crate) fn chat_record(ctl: *mut c_void) -> Option<*mut EeScreensChatLineFields> {
    use crate::screens::shells_chat::EE_SCREENS_SKOP_CHAT_RECORD;
    let r = crate::screens::shells_ffi::op_of(ctl, EE_SCREENS_SKOP_CHAT_RECORD, 0, 0)?;
    (r != 0).then_some(r as *mut EeScreensChatLineFields)
}

/// A chat line's timer (a `TMPoll` is its `EeTimePoll` record) and its texts' Rust objects (a `GEText`'s only
/// member), in `EE_SCREENS_CHL_NAME`.. order; and the texts' C++ shells.
struct ChatParts {
    timer: *mut ee_base::time::EeTimePoll,
    texts: [*mut ee_render::ge::smallobj::EeGeText; 4],
    shells: [*mut c_void; 4],
}

fn chat_parts(ctl: *mut c_void) -> Option<ChatParts> {
    let r = chat_record(ctl)?;
    // SAFETY: the live line's record; its texts are live GETexts (one pointer: their Rust object)
    unsafe {
        let shells = [(*r).mName, (*r).mMessage, (*r).mDrawnName, (*r).mDrawnMessage];
        if shells.iter().any(|p| p.is_null()) || (*r).mTimer.is_null() {
            return None;
        }
        let texts = shells.map(|p| *(p as *const *mut ee_render::ge::smallobj::EeGeText));
        Some(ChatParts { timer: (*r).mTimer.cast(), texts, shells })
    }
}

/// The chat line's host: its timer's and texts' ops on their Rust objects, the form's clipped draw on the form's;
/// the message's cut (ee_ui cutoff.rs) over the message text's font; any control's ops go on to [`Cpp`].
pub(crate) struct ChatCpp(pub(crate) *mut c_void);

impl crate::screens::hud_ctl::HudHost for ChatCpp {
    fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
        use crate::screens::chat_line::*;
        use crate::screens::hud_direct::CppWide;
        use ee_base::time::*;
        use ee_render::ge::smallobj::*;
        let ours = (EE_SCREENS_CHL_POLL..=EE_SCREENS_CHL_DRAW).contains(&op);
        let Some(p) = chat_parts(self.0).filter(|_| ours) else {
            return crate::screens::hud_ctl::HudHost::op(&mut Cpp(self.0), op, a, b, f);
        };
        let which = a.clamp(0, 3) as usize;
        // SAFETY: the line's live timer and texts; a and b name the caller's live strings and colour
        unsafe {
            match op {
                EE_SCREENS_CHL_POLL => return ee_time_poll_poll(p.timer) as i64,
                EE_SCREENS_CHL_TIME_LEFT => return ee_time_poll_time_left(p.timer) as i64,
                EE_SCREENS_CHL_STOP => ee_time_poll_stop(p.timer),
                EE_SCREENS_CHL_START => {
                    ee_time_poll_set_time_delay(p.timer, a as u32);
                    ee_time_poll_start(p.timer);
                }
                EE_SCREENS_CHL_COPY_TEXTS => {
                    ee_ge_text_assign(p.texts[2], p.texts[0]);
                    ee_ge_text_assign(p.texts[3], p.texts[1]);
                }
                EE_SCREENS_CHL_TEXT => {
                    let t = p.texts[which];
                    let e = *ee_ge_text_extent_of(t);
                    let at = *ee_ge_text_location(t);
                    f[..6].copy_from_slice(&[e.left, e.top, e.right, e.bottom, at.x, at.y]);
                    return (*(*(ee_ge_text_string(t) as *const CppWide)).rec).length as i64;
                }
                EE_SCREENS_CHL_LOCATE => {
                    let at = ee_ge_text_location(p.texts[which]);
                    (*at).x = f[0];
                    (*at).y = f[1];
                }
                EE_SCREENS_CHL_SET_NAME => {
                    ee_ge_text_set_text(p.texts[0], b as *const c_void);
                    let rgb = core::slice::from_raw_parts(a as *const f32, 3);
                    core::slice::from_raw_parts_mut(ee_ge_text_color(p.texts[0], true), 3).copy_from_slice(rgb);
                }
                EE_SCREENS_CHL_SET_MESSAGE => {
                    if b >= 0 {
                        // the message's first b characters (UWideString::CopyString), set as the text
                        let mut cut = CppWide { rec: ee_base::ustring::ee_uwstring_new() };
                        let m = a as *const CppWide;
                        ee_base::ustring::ee_uwstring_copy_text(cut.rec, (*(*m).rec).string, b as u32);
                        ee_ge_text_set_text(p.texts[1], core::ptr::from_ref(&cut).cast());
                        cut.free();
                    } else {
                        ee_ge_text_set_text(p.texts[1], a as *const c_void);
                    }
                }
                EE_SCREENS_CHL_LENGTH => return (*(*(a as *const CppWide)).rec).length as i64,
                EE_SCREENS_CHL_CUT => {
                    // UIGetStringCutOffIndex(message, the message text's font, b, true, true): each character
                    // measured as a fresh GEText of that font would (ee_ui cutoff.rs)
                    let s = (*(*(a as *const CppWide)).rec).string;
                    let text = if s.is_null() { &[0u8][..] } else { core::ffi::CStr::from_ptr(s).to_bytes_with_nul() };
                    let t = p.texts[1];
                    let mut last = 0.0f32;
                    let mut measure = |ch: &[u8]| {
                        let mut z = ch.to_vec();
                        z.push(0);
                        if let Some(e) = text_measure(t, z.as_ptr().cast(), (!ch.is_empty()) as u32) {
                            last = e.right - e.left;
                        }
                        last
                    };
                    let m = &ee_ui::text::Platform;
                    return ee_ui::cutoff::cut_off_index(m, &mut measure, text, b as u32, true, true) as i64;
                }
                _ => {
                    // EE_SCREENS_CHL_DRAW: the form's clipped draw of the text in f's rectangle (a GERectangle's
                    // order for the form's call: bottom, left, right, top)
                    let form = ee_ui::direct::with_fields(self.0, |r| r.mForm).unwrap_or(core::ptr::null_mut());
                    let mut r = [f[3], f[0], f[2], f[1]];
                    return ee_ui::direct::form_call_f(
                        form,
                        ee_ui::formobj::EeUiFormCall::DrawClippedText,
                        p.shells[which] as isize,
                        self.0 as isize,
                        &mut r,
                    ) as i32 as i64;
                }
            }
        }
        0
    }
}

/// `EEUICChatLine::CopyData`.
pub(crate) unsafe fn ee_screens_chat_line_copy_data(rec: *mut EeScreensChatLineFields, ctl: *mut c_void) -> i64 {
    chat_line::copy_data(&Rec::new(rec), &mut ChatCpp(ctl))
}

/// `EEUICChatLine::Display(colour, name, message, time)` (the colour a `GEColor*`, the texts `UWideString*`s).
pub(crate) unsafe fn ee_screens_chat_line_display(
    ctl: *mut c_void,
    color: *const c_void,
    name: *const c_void,
    message: *const c_void,
    time: u32,
) -> u32 {
    chat_line::display(&mut ChatCpp(ctl), color, name, message, time)
}

/// The original's `EEUICChatLine::Copy(from)` on the line `ctl` (the main game form scrolls its lines up): the
/// other line's name, its colour, its message and its time left shown here; 0 for a missing line.
pub(crate) fn chat_line_copy(ctl: *mut c_void, from: *mut c_void) -> u32 {
    let (Some(_), Some(p)) = (chat_record(ctl), chat_parts(from)) else { return 0 };
    // SAFETY: the other line's live timer and texts
    unsafe {
        use ee_render::ge::smallobj::*;
        let time = ee_base::time::ee_time_poll_time_left(p.timer);
        let color = ee_ge_text_color(p.texts[0], true) as *const c_void;
        chat_line::display(&mut ChatCpp(ctl), color, ee_ge_text_string(p.texts[0]), ee_ge_text_string(p.texts[1]), time)
    }
}

/// `EEUICChatLine::DrawPolygons`.
pub(crate) unsafe fn ee_screens_chat_line_draw(rec: *mut EeScreensChatLineFields, ctl: *mut c_void) -> i64 {
    chat_line::draw(&Rec::new(rec), &mut ChatCpp(ctl))
}

/// `EEUICChatLine::DrawTextA`.
pub(crate) unsafe fn ee_screens_chat_line_draw_text(rec: *mut EeScreensChatLineFields, ctl: *mut c_void) -> i64 {
    chat_line::draw_text(&Rec::new(rec), &mut ChatCpp(ctl))
}

/// A HUD control's host whose class reads are the world views' (`hud_views.rs`) and whose box lines are drawn here
/// (`hud_draw.rs`); the rest go on to [`Cpp`].
struct Views(*mut c_void, fn(u32, i64) -> Option<i64>);

impl crate::screens::hud_ctl::HudHost for Views {
    fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
        if op == EE_SCREENS_SU_DRAW_LINES && f.len() >= 32 && ee_render::ge::list2d::ready() {
            return crate::screens::hud_draw::select_box(f);
        }
        if let Some(r) = (self.1)(op, a) {
            return r;
        }
        crate::screens::hud_ctl::HudHost::op(&mut Cpp(self.0), op, a, b, f)
    }
}

/// The command control's host: its own ops in Rust (`command_units_ops.rs`), then [`Views`]'.
struct CuViews(*mut c_void);

impl crate::screens::hud_ctl::HudHost for CuViews {
    fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
        let ffi = &mut crate::screens::game_cpp::Ffi;
        if let Some(r) = crate::screens::command_units_ops::op(ffi, self.0 as usize, op, a, b, f) {
            return r;
        }
        crate::screens::hud_ctl::HudHost::op(&mut Views(self.0, crate::screens::hud_views::command_units), op, a, b, f)
    }
}

/// The select control's host: its own ops in Rust (`select_units_ops.rs`), then [`Views`]'.
struct SuViews(*mut c_void);

impl crate::screens::hud_ctl::HudHost for SuViews {
    fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
        let ffi = &mut crate::screens::game_cpp::Ffi;
        if let Some(r) = crate::screens::select_units_ops::op(ffi, self.0 as usize, op, a, b, f) {
            return r;
        }
        crate::screens::hud_ctl::HudHost::op(&mut Views(self.0, crate::screens::hud_views::select_units), op, a, b, f)
    }
}

/// `EEUICSelectUnits`' members: `EE_SCREENS_SU_DO_*` with the mouse location (x, y) where one is taken.
pub unsafe fn ee_screens_select_units(
    rec: *mut EeScreensSelectUnitsFields,
    ctl: *mut c_void,
    which: u32,
    x: f32,
    y: f32,
) -> i64 {
    let (r, h) = (&Rec::new(rec), &mut SuViews(ctl));
    match which {
        EE_SCREENS_SU_DO_COPY_DATA => select_units::copy_data(r, h),
        EE_SCREENS_SU_DO_DRAW => select_units::draw(r, h),
        EE_SCREENS_SU_DO_DOUBLE_CLICK => select_units::double_click(r, h),
        EE_SCREENS_SU_DO_MOUSE_L_UP => select_units::mouse_l_up(r, h),
        EE_SCREENS_SU_DO_MOUSE_MOVE => select_units::mouse_move(r, h, x, y),
        EE_SCREENS_SU_DO_START => {
            select_units::start(r, h, x, y);
            0
        }
        EE_SCREENS_SU_DO_R_DOWN => select_units::r_down(r, h),
        EE_SCREENS_SU_DO_R_UP => select_units::r_up(r, h),
        _ => 0,
    }
}

/// `EEUICCommandUnits`' members: `EE_SCREENS_CU_DO_*` with the mouse location (x, y) where one is taken.
pub unsafe fn ee_screens_command_units(
    rec: *mut EeScreensCommandUnitsFields,
    ctl: *mut c_void,
    which: u32,
    x: f32,
    y: f32,
) -> i64 {
    let (r, h) = (&Rec::new(rec), &mut CuViews(ctl));
    match which {
        EE_SCREENS_CU_DO_INIT => {
            command_units::init(r);
            0
        }
        EE_SCREENS_CU_DO_COPY_DATA => command_units::copy_data(r, h),
        EE_SCREENS_CU_DO_DRAW => command_units::draw(r, h),
        EE_SCREENS_CU_DO_MOUSE_MOVE => command_units::mouse_move(r, h, x, y),
        EE_SCREENS_CU_DO_MOUSE_R_UP => command_units::mouse_r_up(r, h),
        EE_SCREENS_CU_DO_START => {
            command_units::start(r, h, x, y);
            0
        }
        _ => 0,
    }
}

/// `EEUICSelectUnits`' constructor body (0x25958f): hidden, its click and lasso handlers referenced, always dirty.
///
/// # Safety
/// `box_` is the box being constructed (its handlers set).
pub unsafe fn ee_screens_su_construct(box_: *mut c_void) {
    ee_ui::direct::with_fields(box_, |r| r.mDisplayMode = 0);
    su_handlers(box_, crate::screens::obj_direct::ref_reference);
    crate::screens::uit_sound::su_always_dirty(box_ as usize);
}

/// `EEUICSelectUnits`' destructor body: its click and lasso handlers released.
///
/// # Safety
/// `box_` is the box being destroyed.
pub unsafe fn ee_screens_su_destroy(box_: *mut c_void) {
    su_handlers(box_, crate::screens::obj_direct::ref_release);
}

/// The box's click and lasso handlers (counted actions), each handed to `f`.
fn su_handlers(box_: *mut c_void, f: fn(usize)) {
    use crate::screens::hud_fields::EeScreensSelectUnitsObjects as SuO;
    let (click, lasso) =
        crate::screens::uit_direct::with_rec!(box_ as usize, SelectUnits, SuO, |r| (r.mClick, r.mLasso));
    f(click as usize);
    f(lasso as usize);
}

/// `EEUIRustControl`'s overrides (LLE/UI round 8: the subclasses' virtuals, by the control's kind): the toolkit
/// virtual `which` (`EE_SCREENS_RCV_*`, one the kind's mask has) on the control `ctl` with its record `rec` (the
/// kind's `EeScreens*Fields`), the help string `a` (a `UWideString*`) or the location (x, y) where one is taken; its
/// result.
///
/// # Safety
/// `ctl` is the live control of kind `kind`; `rec` its record.
pub(crate) unsafe fn ee_screens_rc_virtual(
    ctl: *mut c_void,
    rec: *mut c_void,
    kind: u32,
    which: u32,
    a: *mut c_void,
    x: f32,
    y: f32,
) -> i64 {
    use crate::screens::hud_ctl::*;
    use crate::screens::mini_map_calls::ffi as mm;
    use crate::screens::mini_map_ffi as mmf;
    use crate::screens::portrait_ffi as pt;
    // SAFETY: the contract (each arm the kind's member on its record and control)
    unsafe {
        match (kind, which) {
            (EE_SCREENS_RC_PING, EE_SCREENS_RCV_DRAW_POLYGONS) => ee_screens_ping_draw(rec.cast(), ctl),
            (EE_SCREENS_RC_PORTRAIT, EE_SCREENS_RCV_DRAW_POLYGONS) => pt::ee_screens_portrait_draw(ctl),
            (EE_SCREENS_RC_PORTRAIT, EE_SCREENS_RCV_DRAW_TEXT) => pt::ee_screens_portrait_draw_text(ctl),
            (EE_SCREENS_RC_PORTRAIT, EE_SCREENS_RCV_HELP_STRING) => pt::ee_screens_portrait_help(ctl, a) as i64,
            (EE_SCREENS_RC_PORTRAIT, EE_SCREENS_RCV_MOUSE_L_DOWN | EE_SCREENS_RCV_MOUSE_R_DOWN) => {
                pt::ee_screens_portrait_mouse_down(ctl)
            }
            (EE_SCREENS_RC_PORTRAIT, EE_SCREENS_RCV_MOUSE_MOVE) => pt::ee_screens_portrait_mouse_move(ctl),
            (EE_SCREENS_RC_SELECT_UNITS | EE_SCREENS_RC_TRIGGER_SELECT_UNITS, _) => {
                let member = match which {
                    EE_SCREENS_RCV_COPY_DATA => EE_SCREENS_SU_DO_COPY_DATA,
                    EE_SCREENS_RCV_DRAW_POLYGONS => EE_SCREENS_SU_DO_DRAW,
                    EE_SCREENS_RCV_MOUSE_L_UP => EE_SCREENS_SU_DO_MOUSE_L_UP,
                    EE_SCREENS_RCV_MOUSE_L_DOUBLE => EE_SCREENS_SU_DO_DOUBLE_CLICK,
                    EE_SCREENS_RCV_MOUSE_MOVE => EE_SCREENS_SU_DO_MOUSE_MOVE,
                    EE_SCREENS_RCV_MOUSE_R_DOWN => EE_SCREENS_SU_DO_R_DOWN,
                    EE_SCREENS_RCV_MOUSE_R_UP => EE_SCREENS_SU_DO_R_UP,
                    _ => return 0,
                };
                ee_screens_select_units(rec.cast(), ctl, member, x, y)
            }
            (EE_SCREENS_RC_COMMAND_UNITS, _) => {
                let member = match which {
                    EE_SCREENS_RCV_COPY_DATA => EE_SCREENS_CU_DO_COPY_DATA,
                    EE_SCREENS_RCV_DRAW_POLYGONS => EE_SCREENS_CU_DO_DRAW,
                    EE_SCREENS_RCV_MOUSE_MOVE => EE_SCREENS_CU_DO_MOUSE_MOVE,
                    EE_SCREENS_RCV_MOUSE_R_UP => EE_SCREENS_CU_DO_MOUSE_R_UP,
                    _ => return 0,
                };
                ee_screens_command_units(rec.cast(), ctl, member, x, y)
            }
            (EE_SCREENS_RC_MINI_MAP, EE_SCREENS_RCV_COPY_DATA) => mm::ee_screens_mm_copy_data(ctl as usize),
            (EE_SCREENS_RC_MINI_MAP, EE_SCREENS_RCV_DRAW_POLYGONS) => mm::ee_screens_mm_draw_polygons(ctl as usize),
            (EE_SCREENS_RC_MINI_MAP, EE_SCREENS_RCV_SET_LOCATION) => {
                mm::ee_screens_mm_set_location(ctl as usize, x, y);
                0
            }
            (EE_SCREENS_RC_MINI_MAP, EE_SCREENS_RCV_MOUSE_L_DOWN) => mmf::ee_screens_mini_map_left_down(ctl) as i64,
            (EE_SCREENS_RC_MINI_MAP, EE_SCREENS_RCV_MOUSE_L_UP) => mmf::ee_screens_mini_map_mouse_l_up(ctl),
            (EE_SCREENS_RC_MINI_MAP, EE_SCREENS_RCV_MOUSE_MOVE) => mmf::ee_screens_mini_map_mouse_move(ctl),
            (EE_SCREENS_RC_MINI_MAP, EE_SCREENS_RCV_MOUSE_R_DOWN) => mm::ee_screens_mm_mouse_r_down(ctl as usize),
            (EE_SCREENS_RC_MINI_MAP, EE_SCREENS_RCV_MOUSE_R_UP) => mmf::ee_screens_mini_map_right_up(ctl) as i64,
            // GetTabable (false), the command control's double click and anything else: 0
            _ => 0,
        }
    }
}
