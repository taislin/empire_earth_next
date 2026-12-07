//! The game's WON front-end screens host (R6 WON round 58; was `include/ee/EEWonFrontHost.inl`):
//! answers every `EeWonFrontOp` directly in Rust on `ee_ui`, `ee_render`, `ee_base`, `ee_won_lobby`,
//! and `ee_won_net`. Registered by `ee_app_won_glue_init` (and forwarded to by the tiny
//! `EEWonFrontHost.inl` shim so `EEGraphics.cpp` compiles unchanged).

#![allow(clippy::unnecessary_cast)]

#[cfg(not(test))]
mod imp {
    use core::ffi::{c_char, c_void};
    use core::ptr::{null, null_mut};
    use std::collections::BTreeMap;
    use std::sync::{Mutex, OnceLock};

    use ee_base::math::types::{Ge2DPoint, GeRectangle};
    use ee_base::time::{
        ee_time_get, ee_time_poll_init, ee_time_poll_is_running, ee_time_poll_poll, ee_time_poll_start,
        ee_time_poll_stop, EeTimePoll,
    };
    use ee_base::ustring::{EeUWideString, EeUWideStringObj};
    use ee_render::ge::cppobj;
    use ee_render::ge::smallobj::{
        ee_ge_font_name, ee_ge_font_value, ee_ge_text_assign, ee_ge_text_color, ee_ge_text_extent_of, ee_ge_text_font,
        ee_ge_text_location, ee_ge_text_set_alignment, ee_ge_text_set_font, ee_ge_text_set_text,
        ee_ge_text_set_transparent, text_set_c_string, EeGeFont, EeGeFontValue, EeGeText,
    };
    use ee_ui::buttonobj::EeUiButtonCall as B;
    use ee_ui::controlobj::{EeUiControlCall as C, EeUiControlFields, EeUiControlKind, EeUiControlSlot};
    use ee_ui::ctlslots::ee_ui_control_base_slot;
    use ee_ui::direct::{self, Cpp};
    use ee_ui::editobj::EeUiEditCall as E;
    use ee_ui::eventobj::{event_new, EeUiEventKind};
    use ee_ui::formobj::EeUiFormCall as F;
    use ee_ui::groupobj::EeUiEntityGroupCall as G;
    use ee_ui::labelobj::EeUiLabelCall as L;
    use ee_ui::listobj::{
        ee_ui_list_append, ee_ui_list_call, ee_ui_list_current_selection, ee_ui_list_delete_all, ee_ui_list_line,
        ee_ui_list_lines, ee_ui_list_virtual, EeUiListCall as Ls, EeUiListSlot, ListRef,
    };
    use ee_ui::managerobj::EeUiManagerCall as M;
    use ee_ui::obj::EeUiOp;
    use ee_won_lobby::records::{EeWonFrontGamesFields, EeWonFrontRoomsFields, EeWonFrontStatFields};
    use ee_won_lobby::wonfront::{
        ee_won_front_call, ee_won_front_sink, EeWonFrontCall, EeWonFrontOp as Op, EeWonFrontRect,
    };
    use ee_won_lobby::wonnet::{ee_won_wonnet_call, ee_won_wonnet_objects, EeWonNet, EeWonNetCall as Wc};
    use ee_won_net::authlogin::ee_won_auth_login_text;
    use ee_won_net::authobj::{ee_won_authctx_login, EeWonAuthCtx};
    use ee_won_net::dirlist::{
        ee_won_dirlist_addr, ee_won_dirlist_len, ee_won_dirlist_text, EeWonDirList, EeWonDirText,
    };
    use ee_won_net::ipobj::ee_won_ipaddr_free;

    use crate::screens::dialog::{EE_SCREENS_DIALOG_MESSAGE, EE_SCREENS_DIALOG_PASSWORD};
    use crate::screens::dialog_inputs_ffi::ee_screens_dialog_show;
    use crate::screens::hud_direct;
    use crate::screens::single_player_ffi::ee_screens_valid_name;

    const _: () = assert!(core::mem::size_of::<EeWonFrontRect>() == core::mem::size_of::<GeRectangle>());

    // Form event slot indices matching `ee_ui::formobj::EV_*`.
    const EV_OPEN: isize = 0;
    const EV_CLOSE: isize = 1;
    const EV_UPDATE: isize = 13;
    const EV_ACTIVATE: isize = 14;
    const EV_DEACTIVATE: isize = 15;

    /// `EEUICWNGBLine`: `EeWonFrontGamesFields` followed by `UWideString mName`.
    #[repr(C)]
    struct GamesLine {
        fields: EeWonFrontGamesFields,
        name: EeUWideStringObj,
    }

    /// `EEUICWNRBLine`: `EeWonFrontRoomsFields` followed by `UWideString mName, mDescription`.
    #[repr(C)]
    struct RoomsLine {
        fields: EeWonFrontRoomsFields,
        name: EeUWideStringObj,
        description: EeUWideStringObj,
    }

    /// `EEUICWNSBStat`: `EeWonFrontStatFields` followed by `UWideString mText`.
    #[repr(C)]
    struct StatLine {
        fields: EeWonFrontStatFields,
        text: EeUWideStringObj,
    }

    /// Per-box state for `EEUICWonNetGamesBox`, `EEUICWonNetRoomsBox`, and `EEUICWonNetStatBox`.
    #[derive(Default)]
    struct BoxState {
        text: usize,
        copied_text: usize,
        labels: [Vec<u8>; 3],
        widths: [f32; 3],
        row_height: u32,
    }

    static BOXES: Mutex<BTreeMap<usize, BoxState>> = Mutex::new(BTreeMap::new());

    fn with_box<R>(box_ptr: isize, f: impl FnOnce(&mut BoxState) -> R) -> R {
        let mut map = BOXES.lock().unwrap_or_else(|e| e.into_inner());
        f(map.entry(box_ptr as usize).or_default())
    }

    /// `sFrontStat`: the stat box's refresh line.
    fn front_stat() -> *mut StatLine {
        static STAT: OnceLock<usize> = OnceLock::new();
        *STAT.get_or_init(|| {
            Box::into_raw(Box::new(StatLine { fields: EeWonFrontStatFields::default(), text: EeUWideStringObj::new() }))
                as usize
        }) as *mut StatLine
    }

    fn manager() -> Cpp {
        direct::manager_of(null_mut())
    }

    fn won_net() -> *const EeWonNet {
        crate::gamecpp::globals::get!(gWonNet) as *const EeWonNet
    }

    fn list_of(a: isize) -> Option<ListRef> {
        direct::list(a as Cpp)
    }

    fn ge_text(a: isize) -> *mut EeGeText {
        // SAFETY: live `GEText*` or NULL
        unsafe { cppobj::plain::<EeGeText>(a as usize) }
    }

    fn c_bytes(p: isize) -> Vec<u8> {
        if p == 0 {
            return Vec::new();
        }
        // SAFETY: NUL-terminated C string from host caller
        unsafe { direct::c_bytes(p as *const c_void) }
    }

    fn sink_bytes(bytes: &[u8], sink: isize) -> isize {
        // SAFETY: valid sink pointer from `wonfront.rs`
        unsafe { ee_won_front_sink(sink as *mut c_void, bytes.as_ptr(), bytes.len()) };
        0
    }

    unsafe extern "C" fn on_game_password(password: *const c_char) {
        ee_won_front_call(EeWonFrontCall::AgOnGamePassword, null_mut(), password as isize);
    }

    /// cbindgen:ignore
    mod font_sys {

        pub(crate) use ee_ui::lle_hosts::ee_ui_font_table_host;
    }

    fn set_text_font_bold(text_cpp: usize, bold: bool) {
        let t = ge_text(text_cpp as isize);
        if t.is_null() {
            return;
        }
        // SAFETY: live `GEText` and its `GEFont`
        unsafe {
            let font_cpp = ee_ge_text_font(t) as usize;
            if font_cpp == 0 {
                return;
            }
            let f = cppobj::counted::<EeGeFont>(font_cpp);
            let name = ee_ge_font_name(f);
            let bit = ee_render::gestate::GEFontStyle::kFontStyleBold as u32;
            let cur = ee_ge_font_value(f, EeGeFontValue::Style) as u32;
            let style = if bold { cur | bit } else { cur & !bit };
            let quality = ee_ge_font_value(f, EeGeFontValue::Quality) as u32;
            let size = ee_ge_font_value(f, EeGeFontValue::Size) as u32;
            let next = ee_ui::fonttableobj::ee_ui_font_tables(
                ee_ui::fonttableobj::EeUiFontsCall::FindOrCreateFont,
                name as isize,
                style as isize,
                quality as isize,
                size as isize,
                Some(font_sys::ee_ui_font_table_host),
            ) as *mut c_void;
            ee_ge_text_set_font(t, next);
        }
    }

    fn list_selected_black(control: isize) {
        let r = direct::list_call(control as Cpp, Ls::SelectedBackground, 0, 0).unwrap_or(0) as usize;
        if r != 0 {
            let black = [0.0f32; 3];
            let c = &black as *const [f32; 3] as *const c_void;
            // SAFETY: live rhombus primitive
            unsafe {
                ee_render::ge::prim::ee_ge_prim_vertices4(
                    *(r as *const *mut ee_render::ge::prim::EeGePrim),
                    ee_render::ge::bmpobj::EeGeBmpOp::VertexSetColor,
                    c,
                    c,
                    c,
                    c,
                );
            }
        }
    }

    fn list_focus_black(control: isize) {
        if let Some(l) = list_of(control) {
            let mut black = [0.0f32; 4];
            // SAFETY: live list
            unsafe { ee_ui_list_call(&l, Ls::SetFocusedRectColor, 0, 0, black.as_mut_ptr()) };
        }
    }

    fn list_copy_rect(control: isize, out: isize) -> isize {
        let r = direct::list_call(control as Cpp, Ls::CopyTextRectangle, 0, 0).unwrap_or(0) as *const EeWonFrontRect;
        if !r.is_null() && out != 0 {
            // SAFETY: live rectangle and caller's output
            unsafe { *(out as *mut EeWonFrontRect) = *r };
        }
        0
    }

    fn draw_clipped(control: isize, rect_ptr: isize, text_cpp: usize) -> isize {
        let form = direct::with_fields(control as Cpp, |r| r.mForm).unwrap_or(null_mut());
        if form.is_null() || rect_ptr == 0 {
            return 0;
        }
        // SAFETY: `EeWonFrontRect` has layout `[bottom, left, right, top]`
        let r = unsafe { *(rect_ptr as *const EeWonFrontRect) };
        let mut f = [r.bottom, r.left, r.right, r.top];
        direct::form_call_f(form, F::DrawClippedText, text_cpp as isize, control, &mut f) as i32 as isize
    }

    fn servers_list() -> *const EeWonDirList {
        let w = won_net();
        if w.is_null() {
            return null();
        }
        // SAFETY: `objects.servers` is a `WONAPI::DirList*` whose sole member is `*mut EeWonDirList`
        unsafe {
            let s = (*ee_won_wonnet_objects(w)).servers as *const *const EeWonDirList;
            if s.is_null() {
                null()
            } else {
                *s
            }
        }
    }

    fn dirlist_utf16(list: *const EeWonDirList, idx: usize, which: EeWonDirText) -> Vec<u16> {
        if list.is_null() {
            return Vec::new();
        }
        unsafe extern "C" fn collect(ctx: *mut c_void, units: *const u16, count: usize) {
            let out = unsafe { &mut *(ctx as *mut Vec<u16>) };
            if !units.is_null() && count > 0 {
                out.extend_from_slice(unsafe { core::slice::from_raw_parts(units, count) });
            }
        }
        let mut out = Vec::new();
        // SAFETY: live dirlist and Vec<u16> context
        unsafe { ee_won_dirlist_text(list, idx, which, collect, core::ptr::from_mut(&mut out).cast()) };
        out
    }

    fn utf16_to_utf8(units: &[u16]) -> Vec<u8> {
        String::from_utf16_lossy(units).into_bytes()
    }

    fn user_name_utf8() -> Vec<u8> {
        let w = won_net();
        if w.is_null() {
            return Vec::new();
        }
        // `AuthContext` has `RefCount` (2 pointers) followed by `const EeWonAuthCtx* mCore`.
        #[repr(C)]
        struct AuthCtxLayout {
            _vtable: *const c_void,
            _refs_and_kind: usize,
            core: *const EeWonAuthCtx,
        }
        unsafe extern "C" fn collect(ctx: *mut c_void, bytes: *const u8, len: usize) {
            let out = unsafe { &mut *(ctx as *mut Vec<u8>) };
            if !bytes.is_null() && len > 0 {
                out.extend_from_slice(unsafe { core::slice::from_raw_parts(bytes, len) });
            }
        }
        let mut out = Vec::new();
        // SAFETY: live `gWonNet` and `AuthContext`
        unsafe {
            let user = (*ee_won_wonnet_objects(w)).user as *const AuthCtxLayout;
            if !user.is_null() && !(*user).core.is_null() {
                let login = ee_won_authctx_login((*user).core);
                ee_won_auth_login_text(login, 1, collect, core::ptr::from_mut(&mut out).cast());
            }
        }
        out
    }

    /// The WON front-end screens host: answers every `EeWonFrontOp` directly in Rust.
    pub(crate) unsafe extern "C" fn front_host(op: Op, a: isize, b: isize, c: isize) -> isize {
        match op {
            // forms and the UI manager
            Op::FormControl => direct::control(a as Cpp, b as u32) as isize,
            Op::FormById => direct::form_by_id(manager(), a as u32) as isize,
            Op::FormGroupEnable => {
                let g = direct::form_call(a as Cpp, F::EntityGroup, b as u32 as isize, 0) as Cpp;
                direct::group_call(g, G::Enable, 0);
                0
            }
            Op::FormGroupDisable => {
                let g = direct::form_call(a as Cpp, F::EntityGroup, b as u32 as isize, 0) as Cpp;
                direct::group_call(g, G::Disable, 0);
                0
            }
            Op::FormGroupIsEnabled => {
                let g = direct::form_call(a as Cpp, F::EntityGroup, b as u32 as isize, 0) as Cpp;
                direct::group_call(g, G::IsEnabled, 0)
            }
            Op::FormSetTabbing => {
                direct::form_call(a as Cpp, F::SetTabbing, (b != 0) as isize, 0);
                0
            }
            Op::FormSetTabStop => {
                direct::form_call(a as Cpp, F::SetTabStop, b as u32 as isize, 0);
                0
            }
            Op::FormUpdateEvent => direct::form_call(a as Cpp, F::Event, EV_UPDATE, 0),
            Op::FormSetUpdateEvent => {
                direct::form_call(a as Cpp, F::SetEvent, EV_UPDATE, b);
                0
            }
            Op::FormSetActivateEvent => {
                direct::form_call(a as Cpp, F::SetEvent, EV_ACTIVATE, b);
                0
            }
            Op::FormSetDeactivateEvent => {
                direct::form_call(a as Cpp, F::SetEvent, EV_DEACTIVATE, b);
                0
            }
            Op::FormSetCloseEvent => {
                direct::form_call(a as Cpp, F::SetEvent, EV_CLOSE, b);
                0
            }
            Op::FormSetOpenEvent => {
                direct::form_call(a as Cpp, F::SetEvent, EV_OPEN, b);
                0
            }
            Op::FormPop => {
                let m = direct::form_call(a as Cpp, F::Manager, 0, 0) as Cpp;
                direct::manager_call(m, M::Pop, 0, 0, 0) as i32 as isize
            }
            Op::FormManager => direct::form_call(a as Cpp, F::FormManager, 0, 0),
            Op::FormSetManager => {
                direct::form_call(a as Cpp, F::SetFormManager, b, 0);
                0
            }
            Op::PollNew => {
                let poll = Box::into_raw(Box::new(EeTimePoll::default()));
                // SAFETY: freshly allocated poll
                unsafe { ee_time_poll_init(poll, 3000, 0, false) };
                poll as isize
            }
            Op::PollDelete => {
                if a != 0 {
                    // SAFETY: allocated by `Op::PollNew`
                    drop(unsafe { Box::from_raw(a as *mut EeTimePoll) });
                }
                0
            }
            Op::CurrentFormClearUpdateEvent => {
                let cur = direct::manager_call(manager(), M::CurrentForm, 0, 0, 0) as Cpp;
                direct::form_call(cur, F::SetEvent, EV_UPDATE, 0);
                0
            }
            Op::UiLock => {
                direct::manager_call(manager(), M::LockForCopy, 0, 0, 0);
                0
            }
            Op::UiUnlock => {
                direct::manager_call(manager(), M::LockForCopy, 1, 0, 0);
                0
            }
            Op::UiPush => {
                direct::manager_call(manager(), M::Push, a, 0, 0);
                0
            }
            Op::UiPop => {
                direct::manager_call(manager(), M::Pop, 0, 0, 0);
                0
            }
            Op::DisplayMessage => {
                let mut w = EeUWideStringObj::from_bytes(&c_bytes(a));
                // SAFETY: live manager and temporary string
                unsafe {
                    ee_screens_dialog_show(
                        manager(),
                        EE_SCREENS_DIALOG_MESSAGE,
                        core::ptr::from_ref(&w).cast::<c_void>(),
                        1,
                        null_mut(),
                        null(),
                        null(),
                        null_mut(),
                        true,
                    );
                    w.free();
                }
                0
            }
            Op::DisplayPasswordPrompt => {
                let mut w = EeUWideStringObj::from_bytes(&c_bytes(a));
                // SAFETY: live manager and temporary string
                unsafe {
                    ee_screens_dialog_show(
                        manager(),
                        EE_SCREENS_DIALOG_PASSWORD,
                        core::ptr::from_ref(&w).cast::<c_void>(),
                        1,
                        null_mut(),
                        on_game_password as *const c_void,
                        null(),
                        null_mut(),
                        true,
                    );
                    w.free();
                }
                0
            }
            Op::ResString => sink_bytes(hud_direct::resource_string(a as i32 as i64).unwrap_or(b""), c),
            Op::Time => ee_time_get() as isize,
            Op::TextLength => {
                let mut w = EeUWideString::from_bytes(&c_bytes(a));
                let n = w.length as isize;
                w.free_buffer();
                n
            }
            Op::IsValidName => {
                let mut w = EeUWideString::from_bytes(&c_bytes(a));
                // SAFETY: temporary string
                let ok = unsafe { ee_screens_valid_name(w.as_cstr().as_ptr(), w.length) };
                w.free_buffer();
                ok as isize
            }
            // events
            Op::EventNew => event_new(EeUiEventKind::WonFront, a as usize, 0, 0) as isize,
            Op::EventDeref => {
                crate::screens::obj_direct::ref_release(a as usize);
                0
            }
            Op::ControlSetTriggerEvent => {
                direct::control_call(a as Cpp, C::SetTrigger, b as u32 as isize, c);
                0
            }
            // controls
            Op::ControlSetDisplayMode => {
                let mut f = [0.0f32; 4];
                direct::control_virtual(a as Cpp, EeUiOp::SetDisplayMode, isize::from(b != 0), 0, &mut f);
                0
            }
            Op::EditDeleteText => {
                direct::edit_call(a as Cpp, E::Clear, 0, 0);
                0
            }
            Op::EditText => {
                let p = direct::edit_call(a as Cpp, E::Line, 0, 0).unwrap_or(0);
                sink_bytes(&c_bytes(p), c)
            }
            Op::EditSetText => {
                direct::edit_call(a as Cpp, E::SetText, b, 0);
                0
            }
            Op::EditSetCaret => {
                direct::edit_call(a as Cpp, E::SetCaretLocation, b as u32 as isize, 0);
                0
            }
            Op::EditSetHostedName => {
                let bytes = crate::gamecpp::wstr::bytes(crate::gamecpp::global_objects::gHostedGameName.0 as usize);
                let text = direct::c_text(&bytes);
                direct::edit_call(a as Cpp, E::SetText, text.as_ptr() as isize, 0);
                0
            }
            Op::CheckIsChecked => direct::button_call(a as Cpp, B::CheckIsChecked, 0, 0).unwrap_or(0),
            Op::CheckSetChecked => {
                direct::button_call(a as Cpp, B::CheckSetChecked, (b != 0) as isize, 0);
                0
            }
            Op::RadioCheck => {
                direct::button_call(a as Cpp, B::RadioCheck, 0, 0);
                0
            }
            Op::ButtonSetText => {
                let text_cpp = direct::button_call(a as Cpp, B::Text, 0, 0).unwrap_or(0) as usize;
                let font = if text_cpp != 0 {
                    // SAFETY: live button's GEText
                    unsafe { ee_ge_text_font(ge_text(text_cpp as isize)) }
                } else {
                    null_mut()
                };
                let mut w = EeUWideStringObj::from_bytes(&c_bytes(b));
                direct::button_call(a as Cpp, B::SetText, &w as *const _ as isize, font as isize);
                // SAFETY: temporary string
                unsafe { w.free() };
                0
            }
            Op::LabelSetText => {
                direct::label_call(a as Cpp, L::SetText, b, 1);
                0
            }
            Op::ListSelection | Op::GamesSelection | Op::RoomsSelection => {
                if let Some(l) = list_of(a) {
                    // SAFETY: live list and caller's out pointer
                    unsafe { ee_ui_list_current_selection(&l, b as *mut u32) as isize }
                } else {
                    0
                }
            }
            Op::ListData => {
                let line = if let Some(l) = list_of(a) {
                    ee_ui_list_line(&l, 0, b as u32 as usize) as *const EeUWideStringObj
                } else {
                    null()
                };
                // SAFETY: live UWideString or NULL
                sink_bytes(unsafe { &hud_direct::wide_bytes(line) }, c)
            }
            Op::ListHasSelection => direct::list_call(a as Cpp, Ls::HasSelection, 0, 0).unwrap_or(0),
            Op::ListClear | Op::StatClear => {
                if let Some(l) = list_of(a) {
                    ee_ui_list_delete_all(&l);
                }
                0
            }
            Op::ListAppend => {
                if let Some(l) = list_of(a) {
                    let mut w = EeUWideStringObj::from_bytes(&c_bytes(b));
                    // SAFETY: live list and temporary string
                    unsafe {
                        ee_ui_list_append(&l, core::ptr::from_ref(&w).cast::<c_void>());
                        w.free();
                    }
                }
                0
            }
            Op::ListSelectIndex => {
                if let Some(l) = list_of(a) {
                    // SAFETY: live list; flags = 1 (force = true, silent = false)
                    unsafe {
                        ee_ui_list_virtual(&l, EeUiListSlot::ChangeSelectionIndex, b as u32 as isize, 1, 0, null_mut());
                    }
                }
                0
            }
            Op::GamesInProgress => {
                let idx = b as u32 as usize;
                // SAFETY: live list
                unsafe {
                    if let Some(l) = list_of(a) {
                        if idx < ee_ui_list_lines(&l, 0) {
                            (*(ee_ui_list_line(&l, 0, idx) as *const GamesLine)).fields.mIsInProgress as isize
                        } else {
                            0
                        }
                    } else {
                        0
                    }
                }
            }
            Op::GamesHasPassword => {
                let idx = b as u32 as usize;
                // SAFETY: live list
                unsafe {
                    if let Some(l) = list_of(a) {
                        if idx < ee_ui_list_lines(&l, 0) {
                            (*(ee_ui_list_line(&l, 0, idx) as *const GamesLine)).fields.mHasPassword as isize
                        } else {
                            0
                        }
                    } else {
                        0
                    }
                }
            }
            Op::GamesName => {
                let idx = b as u32 as usize;
                // SAFETY: live list
                let bytes = unsafe {
                    if let Some(l) = list_of(a) {
                        if idx < ee_ui_list_lines(&l, 0) {
                            hud_direct::wide_bytes(&(*(ee_ui_list_line(&l, 0, idx) as *const GamesLine)).name)
                        } else {
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    }
                };
                sink_bytes(&bytes, c)
            }
            Op::RoomsName => {
                let idx = b as u32 as usize;
                // SAFETY: live list
                let bytes = unsafe {
                    if let Some(l) = list_of(a) {
                        if idx < ee_ui_list_lines(&l, 0) {
                            hud_direct::wide_bytes(&(*(ee_ui_list_line(&l, 0, idx) as *const RoomsLine)).name)
                        } else {
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    }
                };
                sink_bytes(&bytes, c)
            }
            Op::StatBoxRefresh => {
                ee_won_front_call(EeWonFrontCall::StatRefresh, a as *mut c_void, 0);
                0
            }
            // the poll
            Op::PollPoll => {
                // SAFETY: live poll
                unsafe { ee_time_poll_poll(a as *mut EeTimePoll) as isize }
            }
            Op::PollIsRunning => {
                // SAFETY: live poll
                unsafe { ee_time_poll_is_running(a as *const EeTimePoll) as isize }
            }
            Op::PollStart => {
                // SAFETY: live poll
                unsafe { ee_time_poll_start(a as *mut EeTimePoll) };
                0
            }
            Op::PollStop => {
                // SAFETY: live poll
                unsafe { ee_time_poll_stop(a as *mut EeTimePoll) };
                0
            }
            // gWonNet
            Op::WonNetExists => (!won_net().is_null()) as isize,
            Op::GameListPort => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::GameListPort, 0, 0, 0) as u16 as isize }
            }
            Op::RefreshGameList => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::RefreshGameList, a, 0, 0) };
                0
            }
            Op::UpdateGameList => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::UpdateGameList, 0, 0, 0) };
                0
            }
            Op::LeaveRoom => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::LeaveRoom, 0, 0, 0) };
                0
            }
            Op::HostGame => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::HostGame, a, b, 0) };
                0
            }
            Op::JoinGame => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::JoinGame, a, b, 0) };
                0
            }
            Op::SendChat => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::SendChat, a, 0, 0) };
                0
            }
            Op::UserName => sink_bytes(&user_name_utf8(), c),
            Op::RoomName => {
                let w = won_net();
                let bytes = if w.is_null() {
                    Vec::new()
                } else {
                    // SAFETY: live `gWonNet`
                    unsafe { (*w).room_name_utf8() }
                };
                sink_bytes(&bytes, c)
            }
            Op::RoomListChanged => {
                // SAFETY: live `gWonNet`
                (unsafe { ee_won_wonnet_call(won_net(), Wc::RoomListChanged, 0, 0, 0) } != 0) as isize
            }
            Op::UpdateRoomList => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::UpdateRoomList, a, b, c) };
                0
            }
            Op::JoinRoom => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::JoinRoom, a, 0, 0) };
                0
            }
            Op::OpenUpdateAccount => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::OpenUpdateAccount, 0, 0, 0) };
                0
            }
            Op::ConnectToLobby => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::ConnectToLobby, 0, 0, 0) };
                0
            }
            Op::UpdateAccount => {
                // SAFETY: live `gWonNet`
                unsafe { ee_won_wonnet_call(won_net(), Wc::UpdateAccount, a, b, (c != 0) as isize) };
                0
            }
            Op::ServerCount => {
                let list = servers_list();
                if list.is_null() {
                    0
                } else {
                    // SAFETY: live dirlist
                    unsafe { ee_won_dirlist_len(list) as isize }
                }
            }
            Op::ServerDisplayNameSize => {
                dirlist_utf16(servers_list(), a as usize, EeWonDirText::DisplayName).len() as isize
            }
            Op::ServerDisplayName => {
                let bytes = utf16_to_utf8(&dirlist_utf16(servers_list(), a as usize, EeWonDirText::DisplayName));
                sink_bytes(&bytes, c)
            }
            Op::ServerName => {
                let bytes = utf16_to_utf8(&dirlist_utf16(servers_list(), a as usize, EeWonDirText::Name));
                sink_bytes(&bytes, c)
            }
            Op::SelectServer => {
                let list = servers_list();
                if !list.is_null() {
                    let units = dirlist_utf16(list, a as usize, EeWonDirText::DisplayName);
                    #[cfg(windows)]
                    let wide: &[u16] = &units;
                    #[cfg(not(windows))]
                    let wide_buf: Vec<u32> = units.iter().map(|&u| u as u32).collect();
                    #[cfg(not(windows))]
                    let wide: &[u32] = &wide_buf;
                    // SAFETY: live dirlist and `gWonNet`
                    unsafe {
                        let addr = ee_won_dirlist_addr(list, a as usize);
                        ee_won_wonnet_call(
                            won_net(),
                            Wc::SelectServer,
                            wide.as_ptr() as isize,
                            wide.len() as isize,
                            (core::ptr::from_ref(&addr)) as isize,
                        );
                        ee_won_ipaddr_free(addr);
                    }
                }
                0
            }
            // texts
            Op::TextSetText => {
                let t = ge_text(a);
                if !t.is_null() {
                    // SAFETY: live GEText and C string
                    unsafe { text_set_c_string(t, b as *const c_char) };
                }
                0
            }
            Op::TextSetFgDefault => {
                let t = ge_text(a);
                if !t.is_null() {
                    // SAFETY: live GEText (`GEColor()` is white `[1.0, 1.0, 1.0]`)
                    unsafe { *(ee_ge_text_color(t, true) as *mut [f32; 3]) = [1.0, 1.0, 1.0] };
                }
                0
            }
            Op::TextSetFg => {
                let t = ge_text(a);
                if !t.is_null() && b != 0 {
                    // SAFETY: live GEText and 3 floats
                    unsafe { *(ee_ge_text_color(t, true) as *mut [f32; 3]) = *(b as *const [f32; 3]) };
                }
                0
            }
            Op::TextSetBg => {
                let t = ge_text(a);
                if !t.is_null() && b != 0 {
                    // SAFETY: live GEText and 3 floats
                    unsafe { *(ee_ge_text_color(t, false) as *mut [f32; 3]) = *(b as *const [f32; 3]) };
                }
                0
            }
            Op::TextSetLocation => {
                let t = ge_text(a);
                if !t.is_null() && b != 0 {
                    // SAFETY: live GEText and 2 floats
                    unsafe {
                        let xy = *(b as *const [f32; 2]);
                        *ee_ge_text_location(t) = Ge2DPoint { x: xy[0], y: xy[1] };
                    }
                }
                0
            }
            Op::TextSetTransparent => {
                let t = ge_text(a);
                if !t.is_null() {
                    // SAFETY: live GEText
                    unsafe { ee_ge_text_set_transparent(t, b != 0) };
                }
                0
            }
            Op::TextSetAlignLeft => {
                let t = ge_text(a);
                if !t.is_null() {
                    // SAFETY: live GEText (`kTextAlignLeft == 0`)
                    unsafe { ee_ge_text_set_alignment(t, 0) };
                }
                0
            }
            Op::TextFontBold => {
                set_text_font_bold(a as usize, true);
                0
            }
            Op::TextFontPlain => {
                set_text_font_bold(a as usize, false);
                0
            }
            Op::TextExtentWidth => {
                let t = ge_text(a);
                if !t.is_null() && b != 0 {
                    // SAFETY: live GEText and caller's float
                    unsafe {
                        let e = *ee_ge_text_extent_of(t);
                        *(b as *mut f32) = e.right - e.left;
                    }
                }
                0
            }
            Op::TextDelete => {
                if a != 0 {
                    // SAFETY: live GEText made by `ee_ge_text_make`
                    unsafe { cppobj::made::ee_ge_text_free(a as *mut c_void) };
                }
                0
            }
            // the games box
            Op::GamesCopiedOf | Op::RoomsCopiedOf => with_box(a, |s| s.copied_text as isize),
            Op::GamesTextOf | Op::RoomsTextOf | Op::StatTextOf => with_box(a, |s| s.text as isize),
            Op::GamesSetCopied | Op::RoomsSetCopied => {
                // SAFETY: live font
                let t = unsafe { cppobj::made::ee_ge_text_make(b as *mut c_void) } as usize;
                with_box(a, |s| s.copied_text = t);
                0
            }
            Op::GamesSetText | Op::RoomsSetText | Op::StatSetText => {
                // SAFETY: live font
                let t = unsafe { cppobj::made::ee_ge_text_make(b as *mut c_void) } as usize;
                with_box(a, |s| s.text = t);
                0
            }
            Op::GamesSelectedBlack | Op::RoomsSelectedBlack => {
                list_selected_black(a);
                0
            }
            Op::GamesFocusBlack | Op::RoomsFocusBlack => {
                list_focus_black(a);
                0
            }
            Op::GamesLabelSet => {
                let idx = (b as usize).min(2);
                let bytes = c_bytes(c);
                with_box(a, |s| s.labels[idx] = bytes);
                0
            }
            Op::GamesLabelsFree => {
                BOXES.lock().unwrap_or_else(|e| e.into_inner()).remove(&(a as usize));
                0
            }
            Op::GamesTextSetLabel => {
                let idx = (b as usize).min(2);
                let (copied, bytes) = with_box(a, |s| (s.copied_text, s.labels[idx].clone()));
                let t = ge_text(copied as isize);
                if !t.is_null() {
                    let cs = direct::c_text(&bytes);
                    // SAFETY: live GEText and NUL-terminated string
                    unsafe { text_set_c_string(t, cs.as_ptr().cast::<c_char>()) };
                }
                0
            }
            Op::GamesWidthGet => {
                let idx = (b as usize).min(2);
                let w = with_box(a, |s| s.widths[idx]);
                if c != 0 {
                    // SAFETY: caller's float
                    unsafe { *(c as *mut f32) = w };
                }
                0
            }
            Op::GamesWidthSet => {
                let idx = (b as usize).min(2);
                if c != 0 {
                    // SAFETY: caller's float
                    let w = unsafe { *(c as *const f32) };
                    with_box(a, |s| s.widths[idx] = w);
                }
                0
            }
            Op::GamesBaseCopyData | Op::RoomsBaseCopyData | Op::StatBaseCopyData => {
                direct::list_call(a as Cpp, Ls::CopyData, 0, 0).unwrap_or(0) as i32 as isize
            }
            Op::GamesCopyText | Op::RoomsCopyText => {
                let (dst, src) = with_box(a, |s| (s.copied_text, s.text));
                let (d, s) = (ge_text(dst as isize), ge_text(src as isize));
                if !d.is_null() && !s.is_null() {
                    // SAFETY: two live GETexts
                    unsafe { ee_ge_text_assign(d, s) };
                }
                0
            }
            Op::GamesDrawScrollBar | Op::RoomsDrawScrollBar | Op::StatDrawScrollBar => {
                direct::list_call(a as Cpp, Ls::DrawScrollBarText, 0, 0).unwrap_or(0) as i32 as isize
            }
            Op::GamesBaseDrawText | Op::RoomsBaseDrawText | Op::StatBaseDrawText => {
                // SAFETY: live control
                unsafe {
                    ee_ui_control_base_slot(
                        a as *mut EeUiControlFields,
                        EeUiControlKind::Plain,
                        EeUiControlSlot::DrawText,
                        0,
                        0,
                        null_mut(),
                    );
                }
                0
            }
            Op::GamesDrawCount | Op::RoomsDrawCount => {
                direct::list_call(a as Cpp, Ls::DrawCount, 0, 0).unwrap_or(0) as u32 as isize
            }
            Op::GamesLineHeight | Op::RoomsLineHeight => {
                direct::list_call(a as Cpp, Ls::LineHeight, 0, 0).unwrap_or(0) as u32 as isize
            }
            Op::GamesCopyRect | Op::RoomsCopyRect | Op::StatCopyRect => list_copy_rect(a, b),
            Op::GamesLineGet | Op::RoomsLineGet | Op::StatLineGet => {
                if let Some(l) = list_of(a) {
                    // `EeWonFront*Fields` is at offset 0 of each line struct
                    ee_ui_list_line(&l, 1, b as u32 as usize) as isize
                } else {
                    0
                }
            }
            Op::GamesTextSetLineName => {
                let copied = with_box(a, |s| s.copied_text);
                let t = ge_text(copied as isize);
                if !t.is_null() {
                    if let Some(l) = list_of(a) {
                        // SAFETY: live list and GEText
                        unsafe {
                            let line = ee_ui_list_line(&l, 1, b as u32 as usize) as *const GamesLine;
                            if !line.is_null() {
                                ee_ge_text_set_text(t, &(*line).name as *const _ as *const c_void);
                            }
                        }
                    }
                }
                0
            }
            Op::GamesDrawClipped | Op::RoomsDrawClipped => {
                let copied = with_box(a, |s| s.copied_text);
                draw_clipped(a, b, copied)
            }
            Op::RoomsTextSetLine => {
                let copied = with_box(a, |s| s.copied_text);
                let t = ge_text(copied as isize);
                if !t.is_null() {
                    if let Some(l) = list_of(a) {
                        // SAFETY: live list and GEText
                        unsafe {
                            let line = ee_ui_list_line(&l, 1, b as u32 as usize) as *const RoomsLine;
                            if !line.is_null() {
                                let s = if c == 0 { &(*line).name } else { &(*line).description };
                                ee_ge_text_set_text(t, s as *const _ as *const c_void);
                            }
                        }
                    }
                }
                0
            }
            // the stat box
            Op::StatSetRowHeight => {
                let h = if b != 0 {
                    // SAFETY: live GEFont
                    unsafe { ee_ge_font_value(cppobj::counted::<EeGeFont>(b as usize), EeGeFontValue::Height) as u32 }
                } else {
                    0
                };
                with_box(a, |s| s.row_height = h);
                0
            }
            Op::StatRowHeight => with_box(a, |s| s.row_height as isize),
            Op::StatLinesDisplayed => {
                direct::list_call(a as Cpp, Ls::NumberLinesDisplayed, 0, 0).unwrap_or(0) as u32 as isize
            }
            Op::StatClearCopiedSelection => {
                direct::list_call(a as Cpp, Ls::SetCopiedHasSelection, 0, 0);
                0
            }
            Op::StatCopyCount => {
                if let Some(l) = list_of(a) {
                    ee_ui_list_lines(&l, 1) as u32 as isize
                } else {
                    0
                }
            }
            Op::StatTextSetLineText => {
                let text_cpp = with_box(a, |s| s.text);
                let t = ge_text(text_cpp as isize);
                if !t.is_null() {
                    if let Some(l) = list_of(a) {
                        // SAFETY: live list and GEText
                        unsafe {
                            let line = ee_ui_list_line(&l, 1, b as u32 as usize) as *const StatLine;
                            if !line.is_null() {
                                ee_ge_text_set_text(t, &(*line).text as *const _ as *const c_void);
                            }
                        }
                    }
                }
                0
            }
            Op::StatDrawClipped => {
                let text_cpp = with_box(a, |s| s.text);
                draw_clipped(a, b, text_cpp)
            }
            Op::StatLineSet => front_stat() as isize,
            Op::StatLineSetText => {
                let bytes = c_bytes(a);
                // SAFETY: static `StatLine`
                unsafe { (*front_stat()).text.assign_bytes(&bytes) };
                0
            }
            Op::StatAppendLine => {
                if let Some(l) = list_of(a) {
                    // SAFETY: live list and static `StatLine`
                    unsafe { ee_ui_list_append(&l, front_stat().cast()) };
                }
                0
            }
        }
    }
}

/// The game's WON front-end screens host function (`EeWonFrontHostFn`).
#[cfg(not(test))]
pub(crate) use imp::front_host;
