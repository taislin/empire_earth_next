//! The game's answers to the config hosts' one-statement cases (R6 WON GUI round 48: WONCompCfg.inl's CcHost and
//! CcPart, WONCfgTable.inl's setters): each the original statement on the game's live objects, through their Rust
//! objects (registry.rs), Component's call (compobj.rs) and the members Rust lays out (compmem.rs, records.rs). The
//! drivers' worlds keep those cases (tests/won/drv/won_drv_CompCfg_Game.inl, won_drv_CfgTab_Game.inl): everything
//! here answers only in the game itself (`is_real_game`).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use crate::cfgkind::EeWonCfgPart as P;
use crate::cfgset::EeWonCfgArg as A;
use crate::cfgtab::*;
use crate::compcfg::EeWonCcOp as O;
use crate::compobj::EeWonCompCall as K;
use crate::records::{EE_WON_BROWSER_VIEW_AT, EE_WON_COMPONENT_SIZE};
use crate::registry::EeWonGuiKind as G;

const PTR: usize = std::mem::size_of::<usize>();

/// The original's `gShowParseTime` (SHOWPARSETIME sets it during a parse) and `gLinesParsed` (the table reader
/// counts the lines; the parse-time report reads it), the game's (WindowManager.cpp's until R6 WON round 52).
static SHOW_PARSE_TIME: AtomicBool = AtomicBool::new(false);
static LINES_PARSED: AtomicI32 = AtomicI32::new(0);
/// `ComponentConfig::mResourceConfigTable`, the table a parse reads (held; WindowManager.cpp's static SmartPtr until
/// R6 WON round 53).
static TABLE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// The table a parse reads (`ComponentConfig::mResourceConfigTable.get()`, borrowed), 0 for none.
pub(crate) fn table() -> isize {
    TABLE.load(Ordering::Acquire)
}
/// `mResourceConfigTable = v` (held, the old one given back).
fn set_table(v: isize) {
    crate::cfgtabgame::hold(v);
    crate::cfgtabgame::release(TABLE.swap(v, Ordering::AcqRel));
}

/// `c->mConfigError = GUIString(text)` on the game's config `c` (the load's abort reason or caught exception).
pub(crate) fn set_config_error(c: *mut c_void, text: &[u8]) {
    let Some(at) = at() else { return };
    let text = crate::cfgtabgame::narrow_text(text);
    let at = (c as usize + at.config_error) as *mut *mut crate::guistrobj::EeWonGstr;
    // SAFETY: the config's GUIString (one counted text) takes the new text's reference
    unsafe { crate::guistrobj::gstr_release(at.replace(text)) };
}

/// The config load's ops on the game's statics and the parse timer (WONCfgLoad.inl's CfgLoadHost; R6 WON round 52):
/// `a` the op's argument (a `double*` for the times); None for the C++ host's.
pub(crate) fn load_op(
    op: crate::cfgload::EeWonCfgLoadOp,
    c: *mut c_void,
    a: isize,
    b: isize,
    d: isize,
) -> Option<isize> {
    use crate::cfgload::EeWonCfgLoadOp as L;
    if !crate::compobj::is_real_game() {
        return None;
    }
    let time = |v: f64| {
        // SAFETY: the reader's double (cfgload.rs Host::time)
        unsafe { *(a as *mut f64) = v };
        0
    };
    Some(match op {
        L::ShowParseTime => isize::from(SHOW_PARSE_TIME.load(Ordering::Relaxed)),
        L::SetShowParseTime => {
            SHOW_PARSE_TIME.store(a != 0, Ordering::Relaxed);
            0
        }
        L::LinesParsed => LINES_PARSED.load(Ordering::Relaxed) as isize,
        // `new ResourceConfigTable` (Rust-made: R6 WON round 55)
        L::TableNew => crate::compcfg::ee_won_cc_table_made() as isize,
        // `c->ParseTopLevel(*(ConfigParser*)a, the path b, d bytes)`, `mResourceConfigTable->SafeGlueResources()` and
        // `c->InitComponents()` on the Rust objects (R6 WON round 54; an exception is the channel's)
        L::ParseTopLevel => {
            let o = crate::compcfg::group_of(c)?;
            // SAFETY: the game's live group and parser; the path's `d` bytes
            match unsafe {
                ee_won_net::cfgobject::ee_won_cfgo_parse_top_level(
                    o,
                    a as *mut c_void,
                    b as *const u8,
                    d as usize,
                    std::ptr::null_mut(),
                )
            } {
                r if r < 0 => ee_won_net::exc::EE_WON_THROWN,
                r => r as isize,
            }
        }
        L::Glue => {
            let t = table();
            if t == 0 {
                return None;
            }
            // SAFETY: the live table's Rust object (at `table_rust`)
            let rust = unsafe { *((t as usize + at()?.table_rust) as *const *mut c_void) };
            // SAFETY: a table call on it
            unsafe { crate::compcfg::game_call(rust, crate::compcfg::EeWonCcCall::TableGlue, 0, 0, 0, 0) }?
        }
        L::InitComponents => {
            let o = crate::compcfg::obj_of(c as isize);
            if o.is_null() {
                return None;
            }
            // SAFETY: a config call on the config's live Rust object
            unsafe { crate::compcfg::game_call(o.cast(), crate::compcfg::EeWonCcCall::InitComponents, 0, 0, 0, 0) }?
        }
        // `WindowManager::GetDefaultWindowManager()->SetCacheImages(a != 0)` (R6 WON round 52)
        L::SetCacheImages => {
            crate::gamewin::wm(crate::wmobj::EeWonWmCall::SetCacheImages, a, 0)?;
            0
        }
        L::ElapsedTime => time(ee_won_net::perftimer::ee_won_perf_elapsed_time()),
        L::CountedTime => time(ee_won_net::perftimer::ee_won_perf_counted_time()),
        L::PercentTime => time(ee_won_net::perftimer::ee_won_perf_percent_time()),
        // `c->SetComponent((Component*)a)`; the parse's table (`mResourceConfigTable`: the old one's SmartPtr held in
        // a box, set, restored from the box, the box freed); the local parser's `new`, `delete`,
        // `SetWarningsAsErrors(true)` and `CloseFile()`; `c->mConfigError = parser->GetAbortReason()` (R6 WON round 53)
        L::SetComponent => {
            // SAFETY: the game's config, a live component or NULL
            unsafe { crate::compcfg::ee_won_cfg_set_component(c, a as *mut c_void) };
            0
        }
        L::TableHold => crate::cfgtabgame::boxed(TABLE.load(Ordering::Acquire)),
        L::TableSet => {
            set_table(a);
            0
        }
        L::TableRestore => {
            set_table(crate::cfgtabgame::held(c as isize));
            0
        }
        L::TableDrop => {
            crate::cfgtabgame::unbox(c as isize);
            0
        }
        L::ParserNew => ee_won_net::cfgparser::ee_won_cfgp_new() as isize,
        L::ParserFree => {
            // SAFETY: the load's live parser
            unsafe { ee_won_net::cfgparser::ee_won_cfgp_free(c.cast()) };
            0
        }
        L::WarningsAsErrors => {
            use ee_won_net::cfgparser::EeWonCfgpField as F;
            // SAFETY: as above
            unsafe { ee_won_net::cfgparser::ee_won_cfgp_set_field(c.cast(), F::WarningsAsErrors, 1) };
            0
        }
        L::CloseFile => {
            // SAFETY: as above
            unsafe { ee_won_net::cfgparser::ee_won_cfgp_close_file(c.cast()) };
            0
        }
        L::AbortReason => {
            let mut reason: Vec<u8> = Vec::new();
            // SAFETY: the parser `a`; the sink appends to the Vec
            unsafe {
                ee_won_net::cfgparser::ee_won_cfgp_abort_reason(
                    a as *mut _,
                    crate::compcfg::ee_won_cc_append,
                    &mut reason as *mut Vec<u8> as *mut c_void,
                )
            };
            set_config_error(c, &reason);
            0
        }
        // `MSMessageBoxMsg(Window::GetDefaultWindow(), "Config Parse Time", the text, "", "", "")` (R6 WON round 53;
        // WindowManager.cpp's MSMessageBoxMsg until then): the shell's box run modally
        L::ParseTimeBox => {
            use crate::cfgtabgame::narrow_text;
            // SAFETY: the reader's `b` bytes at `a`
            let text = unsafe { std::slice::from_raw_parts(a as *const u8, b.max(0) as usize) };
            let t = [narrow_text(b"Config Parse Time"), narrow_text(text), narrow_text(b""), narrow_text(b"Ok")];
            let at = |i: usize| std::ptr::addr_of!(t[i]) as isize;
            let texts =
                crate::shell_msgbox::EeWonMsgBoxTexts { title: at(0), message: at(1), buttons: [at(2); 3], ok: at(3) };
            let parent = crate::gamewin::wm_field(crate::wmobj::EeWonWmField::DefaultWindow).unwrap_or(0);
            // SAFETY: the game's shell host; the texts live through the run
            unsafe {
                crate::shell_msgbox::ee_won_msgbox_run(Some(crate::shell::ee_won_shell_game_host), parent, &texts)
            };
            for g in t {
                // SAFETY: each text's reference
                unsafe { crate::guistrobj::gstr_release(g) };
            }
            0
        }
        _ => return None,
    })
}

/// The call `k` on the game's component `c` (its dispatch).
fn kc(c: isize, k: K, a: isize, b: isize, cc: isize) -> isize {
    // SAFETY: the game's live component (the ops' contracts); the call re-enters through Component's entry
    unsafe { crate::compobj::ee_won_comp_call(c as *mut c_void, crate::compobj::host(), k, a, b, cc) }
}

/// `c`'s Rust object of `kind` as its type (handle-table backed, safe).
fn hobj<T: ee_won_core::handles::Handled + crate::registry::Registered>(c: isize) -> Option<std::sync::Arc<T>> {
    crate::registry::lookup::<T>(c)
}

/// A pointer member of the game's object `c` at `at`.
fn member(c: isize, at: usize) -> isize {
    // SAFETY: a live object with a pointer member there (the callers')
    unsafe { *((c as usize + at) as *const isize) }
}

/// `WONShell::Op(c, op, a)`: 0 for a widget that is not a shell.
fn shell_op(c: isize, op: crate::shell::EeWonShellOp, a: isize) -> isize {
    let s = crate::registry::handle_of::<crate::shell::EeWonShell>(c);
    crate::shell::ee_won_shell_op(ee_won_core::handles::Handle::from_raw(s), op, a, 0)
}

/// The part `p` of the game's component `c` (CcPart): a combo box's list and edit, a scrollbar's pieces, a tab
/// control's page layout, a page view's text, a scroller's bars and area, a shell kind's header or label.
fn part(c: isize, p: P) -> isize {
    use crate::barobj::{EeWonBarCall as B, EeWonScrollbar};
    use crate::scrollerobj::{EeWonScroller, EeWonScrollerCall as S};
    let bar = |i: isize| crate::registry::lookup_arc::<EeWonScrollbar>(c).map_or(0, |b| b.call(B::GetPart, i, 0, 0));
    let scroller = |s: S, a: isize| crate::registry::lookup_arc::<EeWonScroller>(c).map_or(0, |x| x.call(s, a, 0, 0));
    match p {
        P::ComboList => crate::comboobj::game_part(c, crate::comboobj::PART_LIST_AREA).unwrap_or(0),
        P::ComboEdit => crate::comboobj::game_part(c, 0).unwrap_or(0),
        P::UpArrow => bar(0),
        P::DownArrow => bar(1),
        P::ScrollRect => bar(2),
        P::Thumb => bar(3),
        P::TabLayout => crate::gamefwd::member(c, |at| at.tab_container_layout).map_or(0, |m| member(m as isize, 0)),
        P::HtmlView => member(c, EE_WON_BROWSER_VIEW_AT),
        P::HorzBar => scroller(S::GetScrollbar, 0),
        P::VertBar => scroller(S::GetScrollbar, 1),
        P::ScrollAreaOf => scroller(S::GetScrollArea, 0),
        P::Header => shell_op(c, crate::shell::EeWonShellOp::GetHeader, 0),
        P::EtchedLabel => shell_op(c, crate::shell::EeWonShellOp::GetLabel, 0),
    }
}

/// CcHost's op `op` in the game (`c` its object, `a`, `b` its arguments; `comp_of` the config's `mComponent`),
/// None for an op the C++ host answers.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cc_op(
    op: O,
    c: *mut c_void,
    a: isize,
    b: isize,
    d: isize,
    e: isize,
    comp_of: impl Fn() -> isize,
) -> Option<isize> {
    if !crate::compobj::is_real_game() {
        return None;
    }
    let rf = |hold: bool| crate::gamewin::rf(c as isize, hold);
    let z = |_: isize| 0;
    Some(match op {
        // the references (a config, an image, a font, a sound and a component are each a RefCount)
        O::CfgAddRef | O::ImageAddRef | O::FontAddRef | O::SoundAddRef | O::CompAddRef => rf(true)?,
        O::CfgRelease | O::ImageRelease | O::FontRelease | O::SoundRelease | O::CompRelease => rf(false)?,
        // `CcGive(SmartPtr<Image>(GetRawImage()))` of an image config: an image filter's raw image held, else none;
        // a Background's `mImage = (Image*)a` (R6 WON round 52)
        O::RawImageOf => {
            let at = at()?;
            let filter = i32_at(c as isize, at.kind) == crate::cfgkind::EeWonCfgKind::ImageFilter as i32;
            let r = if filter { member(c as isize, at.raw_image) } else { 0 };
            if r != 0 {
                crate::gamewin::rf(r, true)?;
            }
            r
        }
        // `mResourceConfigTable`'s Rust table; whether `c` is a font or image config (`dynamic_cast` and the kind: a
        // config with a Rust config object is a ComponentConfig); `*(Background*)c = Background()`; the parser `c`'s
        // `AddWarning(a, b bytes)` (R6 WON round 53)
        O::CurTable => {
            let t = TABLE.load(Ordering::Acquire);
            if t == 0 {
                0
            } else {
                member(t, at()?.table_rust)
            }
        }
        O::IsFontCfg | O::IsImageCfg => {
            let kind = if op == O::IsFontCfg {
                crate::cfgkind::EeWonCfgKind::Font
            } else {
                crate::cfgkind::EeWonCfgKind::Image
            };
            let ours = !crate::compcfg::obj_of(c as isize).is_null();
            // SAFETY: a game config's kind (its registered member)
            isize::from(
                ours && crate::cfgkind::ee_won_cfg_kind_is(
                    unsafe { std::mem::transmute::<i32, crate::cfgkind::EeWonCfgKind>(i32_at(c as isize, at()?.kind)) },
                    kind,
                ),
            )
        }
        O::BgReset => {
            let bg = c as isize;
            // SAFETY: a live Background: its record, then its two SmartPtrs
            unsafe {
                *crate::records::background(bg) = crate::records::EeWonBackgroundRec {
                    mColor: 0x8000_000d_u32 as i32,
                    mBorderColor: -1,
                    mUseOffsets: true,
                    mStretchImage: false,
                    mWantGrabBG: false,
                };
            }
            assign_ptr(bg, crate::records::EE_WON_BACKGROUND_IMAGE_AT, 0);
            assign_ptr(bg, crate::records::EE_WON_BACKGROUND_IMAGE_AT + PTR, 0);
            0
        }
        O::AddWarning => {
            // SAFETY: the live parser `c`, the warning's `b` bytes at `a`
            unsafe { ee_won_net::cfgparser::ee_won_cfgp_add_warning(c.cast(), a as *const u8, b as usize) };
            0
        }
        O::BgImage => {
            assign_ptr(c as isize, crate::records::EE_WON_BACKGROUND_IMAGE_AT, a);
            0
        }
        // `c->mComponent->Left()` .. `Height()`: its bounds
        O::CompLeft => crate::compmem::left(comp_of()) as isize,
        O::CompRight => crate::compmem::right(comp_of()) as isize,
        O::CompTop => crate::compmem::top(comp_of()) as isize,
        O::CompBottom => crate::compmem::bottom(comp_of()) as isize,
        O::CompWidth => crate::compmem::width(comp_of()) as isize,
        O::CompHeight => crate::compmem::height(comp_of()) as isize,
        // `GetDesiredSize(w, h)` into the ints at `a`, `SetSize(a, b)`, `SetWantGrabBG(true)`
        O::CompDesired => z(kc(comp_of(), K::DesiredSize, a, a + 4, 0)),
        O::CompSetSize => z(kc(comp_of(), K::SetSize, a, b, 0)),
        O::CompWantGrab => z(kc(comp_of(), K::SetFlags, 0x100, 1, 0)),
        O::CompPart => {
            // SAFETY: an `EeWonCfgPart` the reader passed
            part(c as isize, unsafe { std::mem::transmute::<i32, P>(a as i32) })
        }
        O::CompFrameBorder => shell_op(c as isize, crate::shell::EeWonShellOp::GetFrameBorder, a),
        // the config's own members (`mParent`, `mKind`, the three flags, `mComponent`)
        O::Parent => member(c as isize, at()?.parent),
        O::SetParent => z(put(c as isize, at()?.parent, a)),
        O::Kind => i32_at(c as isize, at()?.kind) as isize,
        O::Flag => isize::from(flag(c as isize, a)?),
        O::SetFlag => z(set_flag(c as isize, a, b != 0)?),
        O::CompOf => member(c as isize, at()?.component),
        // `static_cast<ConfigObject*>((ComponentConfig*)c)`: single inheritance
        O::AsObject => c as isize,
        // `*(SelectionColor*)c = SelectionColor(a, b)`, `SelectionColor(a, Invert)`, `SelectionColor(a, Original)`
        // (R6 WON round 52; guidraw.rs's record, ForegroundSelectionMode's numbers)
        O::SelFore | O::SelInvert | O::SelOriginal => {
            let (foreground, mode) = match op {
                O::SelFore => (b as u32, 2),
                O::SelInvert => (0xffffff, 1),
                _ => (0xffffff, 0),
            };
            let sel = crate::guidraw::EeWonSelColor { background: a as u32, foreground, mode };
            // SAFETY: the reader's SelectionColor (an EeWonSelColor)
            unsafe { (c as *mut crate::guidraw::EeWonSelColor).write(sel) };
            0
        }
        // `*(GUIString*)c = GUIString(std::wstring((const wchar_t*)a, b))`: a new text of the units held in the
        // string's one pointer (a SmartPtr), the old one released
        O::SetText => {
            let units: Vec<u32> = if b > 0 {
                // SAFETY: the reader's `b` wchar_t units at `a` (compcfg.rs set_text)
                unsafe { std::slice::from_raw_parts(a as *const crate::compcfg::WChar, b as usize) }
                    .iter()
                    .map(|&u| u as u32)
                    .collect()
            } else {
                Vec::new()
            };
            let text = crate::guistrobj::gstr_from_units(&units);
            // SAFETY: the new text; the reader's GUIString (its data pointer, holding one reference)
            unsafe {
                crate::guistrobj::gstr_ref(text);
                let old = (c as *mut *mut crate::guistrobj::EeWonGstr).replace(text);
                if !old.is_null() {
                    crate::guistrobj::gstr_release(old);
                }
            }
            0
        }
        // `CcGive(Window::GetDefaultWindow()->GetFont(FontDescriptor(face a of b bytes, d, e)))`: a reference for
        // the caller (R6 WON round 52)
        O::FontGet => {
            let w = crate::gamewin::wm_field(crate::wmobj::EeWonWmField::DefaultWindow)?;
            // SAFETY: the reader's `b` bytes at `a`
            let face = if b > 0 { unsafe { std::slice::from_raw_parts(a as *const u8, b as usize) } } else { &[][..] };
            let f = crate::gamewin::window_font(w, face, d as i32, e as i32)?;
            if f != 0 {
                crate::gamewin::rf(f, true);
            }
            f
        }
        // `CcGive(WindowManager::GetDefaultWindowManager()->DecodeDelayImage(path a of b bytes))`: the manager's
        // answer carries the caller's reference (R6 WON round 52)
        O::DecodeDelay => crate::gamewin::wm(crate::wmobj::EeWonWmCall::DecodeDelayImage, a, b)?,
        // `new ComponentConfig((EeWonCfgKind)a)` (no reference), `CcGive(SmartPtr<ConfigObject>(new ResourceConfig))`
        // (Rust-made: R6 WON round 55)
        O::NewOfKind => {
            // SAFETY: a kind the reader names (`EeWonCfgKind`, repr(i32))
            let k = unsafe { std::mem::transmute::<i32, crate::cfgkind::EeWonCfgKind>(a as i32) };
            crate::compcfg::ee_won_cfg_made_new(k) as isize
        }
        O::NewRes => {
            let g = crate::compcfg::ee_won_cc_res_made();
            // SAFETY: the new group, the caller's reference
            unsafe { ee_won_net::rc::add(g) };
            g as isize
        }
        // a config's `mName` and `mBaseName` appended to the bytes at `a`, `mName` set to the `b` bytes at `a`
        // (cfgobject.rs's since R6 WON round 55)
        O::Name | O::BaseName => {
            // SAFETY: a live game config; the reader's Vec
            unsafe { (*(a as *mut Vec<u8>)).extend_from_slice(ee_won_net::cfgobject::game_name(c, op == O::BaseName)) };
            0
        }
        O::SetName => {
            // SAFETY: a live game config; the reader's `b` bytes at `a`
            let name = if b > 0 { unsafe { std::slice::from_raw_parts(a as *const u8, b as usize) } } else { &[][..] };
            // SAFETY: as above
            unsafe { ee_won_net::cfgobject::set_game_name(c, name) };
            0
        }
        // `static_cast<FontConfig*>(c)->GetFont()` (borrowed); `CcGive(SmartPtr<Image>(GetImage()))` of an image
        // config (the filter's builds its native image); a kind's body `a` of (b, d, e) (their bodies cfgbody.rs's:
        // R6 WON round 55)
        O::FontOf => crate::cfgbody::game(c, crate::cfgbody::EeWonCfgBody::FontGet, 0, 0, 0)
            .unwrap_or(ee_won_net::exc::EE_WON_THROWN),
        O::ImageOf => {
            let at = at()?;
            let i = if i32_at(c as isize, at.kind) == crate::cfgkind::EeWonCfgKind::ImageFilter as i32 {
                match crate::cfgbody::game(c, crate::cfgbody::EeWonCfgBody::FilterImage, 0, 0, 0) {
                    Some(i) => i,
                    None => return Some(ee_won_net::exc::EE_WON_THROWN),
                }
            } else {
                member(c as isize, at.image)
            };
            if i != 0 {
                crate::gamewin::rf(i, true)?;
            }
            i
        }
        O::Body => {
            let which = crate::cfgbody::EeWonCfgBody::from_i32(a as i32)?;
            crate::cfgbody::game(c, which, b, d, e).unwrap_or(ee_won_net::exc::EE_WON_THROWN)
        }
        // `ee_won_skin_ensure(ee_won_guicpp_shell_call)`: the game's skin made when there is none
        O::SkinEnsure => z(crate::skinobj::ensure(crate::shell::game_host()).id() as isize),
        // `WONShellNew((EeWonShellKind)a, b, d, e)`
        O::NewShell => {
            let k = crate::shell::EeWonShellKind::from_u32(a as u32)?;
            crate::shell::game_new(k, b, d, e)?
        }
        _ => return None,
    })
}

/// A SmartPtr member of the game's object `k` at `at` = `v` (the new one held, the old one given back).
fn assign_ptr(k: isize, at: usize, v: isize) {
    if v != 0 {
        crate::gamewin::rf(v, true);
    }
    // SAFETY: the live object's SmartPtr member (one pointer)
    let old = unsafe { ((k as usize + at) as *mut isize).replace(v) };
    if old != 0 {
        crate::gamewin::rf(old, false);
    }
}

/// `image_call` with two arguments.
fn cfg_image_call(h: isize, call: crate::imgobj::EeWonImageCall, a: isize, b: isize) -> isize {
    image_call(h, call, a, b, 0, 0)
}

/// The call `call` on the game's image handle `h` (`Image::Call`); 0 without one.
fn image_call(h: isize, call: crate::imgobj::EeWonImageCall, a: isize, b: isize, c: isize, d: isize) -> isize {
    if h == 0 {
        return 0;
    }
    // SAFETY: the live handle's Rust image (its `mRust`)
    unsafe {
        let o = *((h as usize + crate::imgobj::EE_WON_IMAGE_RUST_AT) as *const *const crate::imgobj::EeWonImage);
        crate::imgobj::ee_won_image_call(o, call, a, b, c, d)
    }
}

/// The setters of the config kinds whose members are the config's own (the colour scheme, the font, the image,
/// the stretch and stretch-centre images, the percent layout, the container's layout id: WindowManager.cpp's
/// CfgTabSet cases until R6 WON round 52); false for another setter.
fn config_set(host: &EeWonCfgTabHost, s: i32, i: &dyn Fn(i32) -> i32, arg: &dyn Fn(A, i32) -> isize) -> bool {
    use crate::imgobj::EeWonImageCall as IC;
    let key = |t: i32, n: i32| t << 8 | n;
    let k = crate::compcfg::this_of(host.cc as *const crate::compcfg::EeWonCompCfg);
    let Some(at) = at().filter(|_| k != 0) else { return false };
    let ni = arg(A::IntCount, 0) as i32;
    let put_bool = |o: usize, v: bool| {
        // SAFETY: the live config's bool member at its registered offset
        unsafe { *((k as usize + o) as *mut bool) = v };
    };
    match s {
        // `mColorScheme->SetStandardColor(i[0], i[1])` (ColorScheme's `mColors`)
        _ if s == key(EE_WON_CFG_T_SCHEME, 0) => {
            let scheme = member(k, at.scheme);
            put_i32_at(scheme, crate::records::EE_WON_SCHEME_COLORS_AT + 4 * i(0) as usize, i(1));
        }
        _ if s == key(EE_WON_CFG_T_STRETCHCENTER, 0) => {
            image_call(member(k, at.stretch_center), IC::SetStretchImage, arg(A::Image, 0), 0, 0, 0);
        }
        _ if s == key(EE_WON_CFG_T_STRETCHCENTER, 1) => {
            image_call(member(k, at.stretch_center), IC::SetCenterImage, arg(A::Image, 0), 0, 0, 0);
        }
        _ if s == key(EE_WON_CFG_T_FONT, 1) => {
            put_i32_at(k, at.desc_size, i(0));
        }
        _ if s == key(EE_WON_CFG_T_FONT, 5) => put_bool(at.need_recalc, true),
        _ if s == key(EE_WON_CFG_T_IMAGE, 0) => assign_ptr(k, at.image, arg(A::Image, 0)),
        _ if s == key(EE_WON_CFG_T_IMAGE, 1) => {
            image_call(member(k, at.image), IC::SetSize, i(0) as isize, i(1) as isize, 0, 0);
        }
        // `refs[i[0]] = c[0]`, `params[i[0]] = i[1]` (the percent layout's)
        _ if s == key(EE_WON_CFG_T_PERCENT, 0) => {
            // SAFETY: the live config's pointer array (four)
            unsafe { *((k as usize + at.refs + 8 * i(0) as usize) as *mut isize) = arg(A::Comp, 0) };
        }
        _ if s == key(EE_WON_CFG_T_PERCENT, 1) => {
            put_i32_at(k, at.params + 4 * i(0) as usize, i(1));
        }
        _ if s == key(EE_WON_CFG_T_CONTAINER, 4) => {
            put_i32_at(k, at.cur_layout_id, i(0));
        }
        // the stretch image's tiling (the last two ints), borders and skip-centre
        _ if s == key(EE_WON_CFG_T_STRETCHIMAGE, 1) => {
            let (h, v) = (i(ni - 2) != 0, i(ni - 1) != 0);
            image_call(member(k, at.stretch), IC::StretchSetTile, h as isize, v as isize, 0, 0);
        }
        _ if s == key(EE_WON_CFG_T_STRETCHIMAGE, 2) => {
            let b = [i(0), i(1), i(2), i(3)].map(|x| x as isize);
            image_call(member(k, at.stretch), IC::StretchSetBorders, b[0], b[1], b[2], b[3]);
        }
        _ if s == key(EE_WON_CFG_T_STRETCHIMAGE, 3) => {
            image_call(member(k, at.stretch), IC::StretchSetSkip, (i(0) != 0) as isize, 0, 0, 0);
        }
        _ => return false,
    }
    true
}

/// The setters over the frame's slots on the config's container, stretch image and image filter (WindowManager.cpp's
/// CfgTabSet cases until R6 WON round 52); false for another setter.
fn frame_set(host: &EeWonCfgTabHost, s: i32, arg: &dyn Fn(A, i32) -> isize) -> bool {
    use crate::ctobj::{ct_call, ct_layout_call, EeWonCtCall as Ct};
    use crate::imgobj::EeWonImageCall as IC;
    use crate::layoutobj::{EeWonLayoutKind as L, EeWonLayoutMgrCall as M};
    let key = |t: i32, n: i32| t << 8 | n;
    let Some(at) = at() else { return false };
    let fr = Fr(arg);
    let k = member(host.ctx as isize, 0);
    if k == 0 {
        return false;
    }
    let (t, n) = (s >> 8, s & 0xff);
    if t == EE_WON_CFG_T_CONTAINER && matches!(n, 0 | 1 | 9..=14 | 20..=22) {
        let ct = crate::compmem::get(member(k, at.container)).ct;
        let laid = || fr.get(A::LayAt);
        // SAFETY: the frame's live layout and components
        unsafe {
            match n {
                0 => unit(ct_call(ct, Ct::AddChild, fr.pop_comp(), 0, 0)),
                1 => unit(ct_layout_call(ct, M::AddLayoutPoint, fr.pop_comp(), 0, 0)),
                9..=11 => fr.hold(A::LayAt, new_layout(L::SameSize, 0, 0, [0; 3], n != 11, n != 10)),
                12..=14 => fr.hold(A::LayAt, new_layout(L::Center, fr.pop_comp(), 0, [0; 3], n != 14, n != 13)),
                20 => unit(
                    crate::layoutobj::rc_lay(laid())
                        .map_or(0, |l| l.call(crate::layoutobj::EeWonLayoutCall::Add, fr.pop_comp(), 0)),
                ),
                _ => {
                    let id = if n == 21 { i32_at(k, at.cur_layout_id) as isize } else { 0 };
                    let l = laid();
                    unit(ct_layout_call(ct, M::AddChildLayout, l, crate::layoutobj::rc_lay_id(l), id))
                }
            }
        }
        return true;
    }
    // the screen container's `AddScreen(c[0])`: hidden, laid out to the container's size, added
    if s == key(EE_WON_CFG_T_SCREEN, 0) {
        let (sc, c0) = (member(k, at.component), fr.comp(0));
        kc(c0, K::SetVisible, 0, 0, 0);
        add_rule(sc, c0, 3, sc, [0; 4], 0);
        let ct = crate::compmem::get(sc).ct;
        unit(ct_call(ct, Ct::AddChild, c0, 0, 0));
        return true;
    }
    let set_raw = |r: isize| filter_set_raw(k, &at, r);
    let filtered = || member(k, at.raw_image);
    let ni = fr.ni();
    let last = |back: i32| fr.int(ni - back) as isize;
    match s {
        _ if s == key(EE_WON_CFG_T_STRETCHIMAGE, 0) => {
            cfg_image_call(member(k, at.stretch), IC::StretchSetImage, fr.get(A::RawAt), 0);
        }
        _ if s == key(EE_WON_CFG_T_STRETCHIMAGE, 5) => {
            fr.push_int(image_width(fr.get(A::RawAt)).checked_div(fr.int(0)).unwrap_or(0));
        }
        _ if s == key(EE_WON_CFG_T_IMAGEFILTER, 0) => set_raw(fr.get(A::RawAt)),
        // `SetRawImage(mRawImage->Duplicate())`
        _ if s == key(EE_WON_CFG_T_IMAGEFILTER, 2) => {
            let d = image_call(filtered(), IC::Duplicate, 0, 0, 0, 0);
            set_raw(d);
            if d != 0 {
                crate::gamewin::rf(d, false);
            }
        }
        _ if s == key(EE_WON_CFG_T_IMAGEFILTER, 3) => {
            fr.push_int(image_width(filtered()).checked_div(fr.int(0)).unwrap_or(0));
        }
        // the filters over the raw image: the frame's raw image = the new one (NULL without a raw image)
        _ if s == key(EE_WON_CFG_T_IMAGEFILTER, 10) => {
            fr.adopt(A::RawAt, image_call(filtered(), IC::ScalePercent, last(2), last(1), 0, 0));
        }
        _ if s == key(EE_WON_CFG_T_IMAGEFILTER, 11) => {
            fr.adopt(A::RawAt, image_call(filtered(), IC::ScaleTo, last(2), last(1), 0, 0));
        }
        _ if s == key(EE_WON_CFG_T_IMAGEFILTER, 12) => {
            fr.adopt(A::RawAt, image_call(filtered(), IC::Tint, last(3), last(2), last(1), 0));
        }
        _ if s == key(EE_WON_CFG_T_IMAGEFILTER, 13) => {
            fr.adopt(A::RawAt, image_call(filtered(), IC::Crop, last(4), last(3), last(2), last(1)));
        }
        _ if s == key(EE_WON_CFG_T_IMAGEFILTER, 14) => {
            fr.adopt(A::RawAt, image_call(filtered(), IC::Transparent, last(1) as u32 as isize, 0, 0, 0));
        }
        _ if s == key(EE_WON_CFG_T_IMAGEFILTER, 15) => fr.adopt(A::RawAt, 0),
        _ => return false,
    }
    true
}

/// The image filter config `k`'s `SetRawImage(r)`: its raw image and image = r, marked raw.
fn filter_set_raw(k: isize, at: &crate::compcfg::EeWonCfgAt, r: isize) {
    assign_ptr(k, at.raw_image, r);
    assign_ptr(k, at.image, r);
    // SAFETY: the live config's bool member
    unsafe { *((k as usize + at.raw_is) as *mut bool) = true };
}

/// A statement's value dropped (a `match` arm of unit type).
fn unit(_: isize) {}

/// The game's config member offsets.
fn at() -> Option<crate::compcfg::EeWonCfgAt> {
    crate::compcfg::cfg_at()
}
/// `*(c + at) = v` (a pointer member).
fn put(c: isize, at: usize, v: isize) -> isize {
    // SAFETY: a live config's pointer member at its registered offset
    unsafe { *((c as usize + at) as *mut isize) = v };
    0
}
fn i32_at(c: isize, at: usize) -> i32 {
    // SAFETY: a live config's int member at its registered offset
    unsafe { *((c as usize + at) as *const i32) }
}
fn put_i32_at(c: isize, at: usize, v: i32) -> isize {
    // SAFETY: as `i32_at`
    unsafe { *((c as usize + at) as *mut i32) = v };
    0
}
/// Config `c`'s flag `i` (0 `mHasSetWidth`, 1 `mHasSetHeight`, else `mHaveInitedComponents`).
fn flag(c: isize, i: isize) -> Option<bool> {
    let at = at()?.flags + if i == 0 || i == 1 { i as usize } else { 2 };
    // SAFETY: a live config's bool member
    Some(unsafe { *((c as usize + at) as *const bool) })
}
fn set_flag(c: isize, i: isize, v: bool) -> Option<isize> {
    let at = at()?.flags + if i == 0 || i == 1 { i as usize } else { 2 };
    // SAFETY: as `flag`
    unsafe { *((c as usize + at) as *mut bool) = v };
    Some(0)
}

/// The table setter `setter` (`table << 8 | n`) in the game over the host's frame: true when it is one of these and
/// ran (the rest are the C++ host's apply).
pub(crate) fn set(host: &EeWonCfgTabHost, setter: i32) -> bool {
    if !crate::compobj::is_real_game() {
        return false;
    }
    let arg = |w: A, s: i32| (host.arg)(host.ctx, w, s);
    let i = |s: i32| arg(A::Int, s) as i32;
    let comp = || arg(A::Component, 0);
    let key = |t: i32, n: i32| t << 8 | n;
    let s = setter;
    // `WindowManager::GetDefaultWindowManager()->SetDefaultFont(f[0])` (R6 WON round 52)
    if s == key(EE_WON_CFG_T_FONT, 3) {
        crate::gamewin::wm(crate::wmobj::EeWonWmCall::SetDefaultFont, arg(A::Font, 0), 0);
        return true;
    }
    // the media and container kinds' setters on the config's own members (R6 WON round 52)
    if config_set(host, s, &|n| i(n), &arg) || frame_set(host, s, &arg) {
        return true;
    }
    let c = comp();
    if c == 0 {
        return false;
    }
    let on = |n: i32| isize::from(i(n) != 0);
    let put_i32 = |at: usize, v: i32| {
        // SAFETY: the configured component's own int member at `at` (its kind's class)
        unsafe { *((c as usize + at) as *mut i32) = v };
    };
    let put_bool = |at: usize, v: bool| {
        // SAFETY: as above, a bool
        unsafe { *((c as usize + at) as *mut bool) = v };
    };
    let t = EE_WON_CFG_T_COMPONENT;
    match s {
        _ if s == key(t, 2) => crate::compmem::set_control_id(c, i(0)),
        // `Window::SetSkipDecodeImages(!(i[0] != 0))` (R6 WON round 52)
        _ if s == key(t, 20) => crate::gamewin::ee_won_win_set_skip_decode(i(0) == 0),
        // `gShowParseTime = i[0] != 0` (R6 WON round 52)
        _ if s == key(t, 21) => SHOW_PARSE_TIME.store(i(0) != 0, Ordering::Relaxed),
        // `WONLabelSetBackground(c, bg)`: the label's background (after its wrapped text) = the frame's (R6 WON round 52)
        _ if s == key(EE_WON_CFG_T_LABEL, 3) => {
            let dst = (c as usize + crate::records::EE_WON_LABEL_TEXT_AT + PTR) as *mut isize;
            // SAFETY: the Rust-made label's background; the frame's Background
            unsafe { crate::compmade::set_background(dst, arg(A::Background, 0)) };
        }
        // `WONShellFrameOp(c, SetFrame, fr)` of the WON combo box, tab control and scroll container (R6 WON round 52)
        _ if s == key(EE_WON_CFG_T_WCOMBO, 2)
            || s == key(EE_WON_CFG_T_WTABCTRL, 2)
            || s == key(EE_WON_CFG_T_WSCROLLCONT, 2) =>
        {
            shell_op(c, crate::shell::EeWonShellOp::SetFrame, arg(A::Frame, 0));
        }
        // `static_cast<Button*>(c)->SetClickSound(snd.get())` (R6 WON round 52)
        _ if s == key(EE_WON_CFG_T_BUTTON, 3) => {
            let Some(b) = hobj::<crate::btnobj::EeWonButton>(c) else { return false };
            b.call(crate::btnobj::EeWonBtnCall::SetClickSound, arg(A::Sound, 0), 0, 0);
        }
        // `mComponent->SetDefaultCursor(cur)` (R6 WON round 52)
        _ if s == key(t, 18) => {
            kc(c, K::SetDefaultCursor, arg(A::Cursor, 0), 0, 0);
        }
        // `static_cast<Button*>(c)->SetText(s[0], true)` (R6 WON round 52)
        _ if s == key(EE_WON_CFG_T_BUTTON, 1) => {
            let Some(b) = hobj::<crate::btnobj::EeWonButton>(c) else { return false };
            b.call(crate::btnobj::EeWonBtnCall::SetText, arg(A::StrPtr, 0), 1, 0);
        }
        // the container config's `mContainer->Relayout()`, `SetIsolateTabFocus(i[0] != 0)`,
        // `SetOnlyChildInput(i[0] != 0)` (R6 WON round 52)
        _ if s == key(EE_WON_CFG_T_CONTAINER, 6)
            || s == key(EE_WON_CFG_T_CONTAINER, 23)
            || s == key(EE_WON_CFG_T_CONTAINER, 24) =>
        {
            use crate::ctobj::{EeWonCtCall as Ct, EeWonCtField as F};
            let Some(at) = at() else { return false };
            let ct = crate::compmem::get(member(member((host.ctx) as isize, 0), at.container)).ct;
            if ct == 0 {
                return false;
            }
            match s & 0xff {
                6 => crate::ctobj::ct_relayout(ct),
                n => {
                    let f = if n == 23 { F::IsolateTabFocus } else { F::OnlyChildInput };
                    crate::ctobj::ct_call(ct, Ct::SetField, f as isize, on(0), 0);
                }
            }
        }
        // `static_cast<ImageButton*>(c)->SetImage((ImageButtonType)i[0], m[0])`: the image held in its slot
        // (`mImages[i[0]] = m[0]`, a SmartPtr; R6 WON round 52)
        _ if s == key(EE_WON_CFG_T_IMAGEBUTTON, 0) => {
            let Ok(n) = usize::try_from(i(0)) else { return false };
            if n >= 5 {
                return false;
            }
            let slot = (c as usize + crate::records::EE_WON_IMAGE_BUTTON_IMAGES_AT + n * PTR) as *mut isize;
            let image = arg(A::Image, 0);
            if image != 0 {
                crate::gamewin::rf(image, true);
            }
            // SAFETY: the image button's live image slot (a SmartPtr<Image>: one pointer)
            let old = unsafe { slot.replace(image) };
            if old != 0 {
                crate::gamewin::rf(old, false);
            }
        }
        _ if s == key(t, 9) => {
            let level = if arg(A::IntCount, 0) > 1 { i(1) } else { 4 };
            kc(c, K::SetTranslucentColor, i(0) as isize, level as isize, 0);
        }
        _ if s == key(t, 11) => {
            kc(c, K::SetDesiredSize, i(0) as isize, i(1) as isize, 0);
        }
        _ if s == key(t, 12) => {
            kc(c, K::SetDesiredWidth, i(0) as isize, 0, 0);
        }
        _ if s == key(t, 13) => {
            kc(c, K::SetDesiredHeight, i(0) as isize, 0, 0);
        }
        _ if s == key(t, 14) => {
            let wh = [i(2), i(3)];
            kc(c, K::SetPosSize, i(0) as isize, i(1) as isize, wh.as_ptr() as isize);
        }
        _ if s == key(t, 15) => {
            kc(c, K::SetEnabled, on(0), 0, 0);
        }
        _ if s == key(t, 16) => {
            kc(c, K::SetVisible, on(0), 0, 0);
        }
        _ if s == key(t, 19) => {
            kc(c, K::SetFlags, i(1) as isize, on(0), 0);
        }
        // RectangleComponent's colours, ImageComponent's tile and stretch flags (their members after Component's)
        _ if s == key(EE_WON_CFG_T_RECT, 0) => put_i32(EE_WON_COMPONENT_SIZE, i(0)),
        _ if s == key(EE_WON_CFG_T_RECT, 1) => put_i32(EE_WON_COMPONENT_SIZE + 4, i(0)),
        _ if s == key(EE_WON_CFG_T_IMAGECOMP, 1) => put_bool(EE_WON_COMPONENT_SIZE + PTR, i(0) != 0),
        _ if s == key(EE_WON_CFG_T_IMAGECOMP, 2) => put_bool(EE_WON_COMPONENT_SIZE + PTR + 1, i(0) != 0),
        // RectangleComponent3D's colours, flag and thickness (compmade.rs Rect3D), ImageComponent's `SetImage`, Label's
        // `SetText(s[0], true)` and its wrapped text's `SetFont(f[0])` (R6 WON GUI round 50: their views went)
        _ if s >> 8 == EE_WON_CFG_T_RECT3D && (0..5).contains(&(s & 0xff)) => {
            if crate::compmade::ee_won_comp_made_is(c as *const c_void, crate::compmade::EeWonMadeClass::Rectangle3D) {
                // SAFETY: a live Rust-made 3D frame's members after Component's
                let r = unsafe { &mut *((c as usize + EE_WON_COMPONENT_SIZE) as *mut crate::compmade::Rect3D) };
                match s & 0xff {
                    0 => r.solid = i(0),
                    1 => r.light = i(0),
                    2 => r.dark = i(0),
                    3 => r.up = i(0) != 0,
                    _ => r.thickness = i(0),
                }
            }
        }
        _ if s == key(EE_WON_CFG_T_IMAGECOMP, 0) => {
            crate::compmade::ee_won_image_comp_set(c as *mut c_void, arg(A::Image, 0) as *mut c_void)
        }
        // SAFETY (both): the configured label and the frame's string
        _ if s == key(EE_WON_CFG_T_LABEL, 0) => unsafe {
            crate::compmade::ee_won_label_made_set_text(c as *mut c_void, arg(A::StrPtr, 0) as *const c_void, true)
        },
        _ if s == key(EE_WON_CFG_T_LABEL, 1) => {
            let w = crate::compmade::ee_won_label_made_text(c as *mut c_void);
            if !w.is_null() {
                // SAFETY: the label's live wrapped text
                unsafe { crate::wrapobj::ee_won_wrapt_call(w, crate::guihost::EeWonWbText::SetFont, arg(A::Font, 0)) };
            }
        }
        // TextArea's AddSegment, AddFormatedText, SetFont, mSelColor and SetLinkFont (round 50: its view went)
        _ if s >> 8 == EE_WON_CFG_T_TEXTAREA && matches!(s & 0xff, 1 | 2 | 3 | 5 | 6) => {
            let sel = if s & 0xff == 5 { host.put.map_or(0, |p| p(host.ctx, EeWonCfgRead::SelColor, 0)) } else { 0 };
            let str_at = arg(A::StrPtr, 0);
            let (units, len) = if s & 0xff == 2 { (arg(A::StrUnits, 0), arg(A::StrLen, 0)) } else { (0, 0) };
            let font = if matches!(s & 0xff, 3 | 6) { arg(A::Font, 0) } else { 0 };
            return crate::compmade::text_area_set(c, s & 0xff, str_at, units, len, font, sel);
        }
        // ListArea's InsertString, SetFont and mSelColor, MultiListArea's number sort and ScrollArea's SetBackground (R6
        // WON GUI round 51: their views went)
        _ if [key(EE_WON_CFG_T_LISTAREA, 1), key(EE_WON_CFG_T_LISTAREA, 2), key(EE_WON_CFG_T_LISTAREA, 4)]
            .contains(&s)
            || s == key(EE_WON_CFG_T_MULTILIST, 4)
            || s == key(EE_WON_CFG_T_SCROLLAREA, 0) =>
        {
            use crate::compmade::EeWonListSet as L;
            let (what, v) = match (s >> 8, s & 0xff) {
                (EE_WON_CFG_T_LISTAREA, 1) => (L::InsertString, arg(A::StrPtr, 0)),
                (EE_WON_CFG_T_LISTAREA, 2) => (L::Font, arg(A::Font, 0)),
                (EE_WON_CFG_T_LISTAREA, _) => {
                    (L::SelColor, host.put.map_or(0, |p| p(host.ctx, EeWonCfgRead::SelColor, 0)))
                }
                (EE_WON_CFG_T_MULTILIST, _) => (L::NumberSort, i(0) as isize),
                _ => (L::Background, arg(A::Background, 0)),
            };
            // SAFETY: the configured component; the frame's value the set takes
            unsafe { crate::compmade::ee_won_list_made_set(c as *mut c_void, what, v) };
        }
        // InputBox's SetBackground, SetDisabledBackground, SetIcon and mSelColor, and the combo box's edit's
        // SetMaxChars (round 51: the input box's view went)
        _ if [5, 6, 7, 10].iter().any(|&n| s == key(EE_WON_CFG_T_INPUT, n)) => {
            use crate::compmade::EeWonInputSet as I;
            let (what, v) = match s & 0xff {
                5 => (I::Background, arg(A::Background, 0)),
                6 => (I::DisabledBackground, arg(A::Background, 0)),
                7 => (I::Icon, arg(A::Image, 0)),
                _ => (I::SelColor, host.put.map_or(0, |p| p(host.ctx, EeWonCfgRead::SelColor, 0))),
            };
            // SAFETY: the configured component; the frame's value the set takes
            unsafe { crate::compmade::ee_won_input_made_set(c as *mut c_void, what, v) };
        }
        _ if s == key(EE_WON_CFG_T_COMBO, 7) => {
            let edit = member(c, crate::records::EE_WON_COMBO_PARTS_AT);
            let Some(e) = crate::registry::lookup_arc::<crate::inputobj::EeWonInput>(edit) else { return false };
            e.call(crate::inputobj::EeWonInputCall::SetMaxChars, i(0) as isize, 0, 0);
        }
        // the text colours and the disabled-colour flag of the list, input box and text area records
        // SAFETY (the three blocks): the configured widget of the kind's class
        _ if s == key(EE_WON_CFG_T_LISTAREA, 3) => unsafe { (*crate::records::list_area(c)).mTextColor = i(0) },
        _ if s == key(EE_WON_CFG_T_INPUT, 8) => unsafe { (*crate::records::input_box(c)).mTextColor = i(0) as u32 },
        _ if s == key(EE_WON_CFG_T_INPUT, 9) => unsafe { (*crate::records::input_box(c)).mDisabledTextColor = i(0) },
        _ if s == key(EE_WON_CFG_T_INPUT, 13) => unsafe {
            (*crate::records::input_box(c)).mUseDisabledColors = i(0) != 0
        },
        _ if s == key(EE_WON_CFG_T_TEXTAREA, 4) => unsafe { (*crate::records::text_area(c)).mTextColor = i(0) },
        // the page view's record (its `mRust`, after the view)
        _ if s == key(EE_WON_CFG_T_BROWSER, 0)
            || s == key(EE_WON_CFG_T_BROWSER, 1)
            || s == key(EE_WON_CFG_T_BROWSER, 2) =>
        {
            use crate::browserobj::EeWonBrowserCall as Bc;
            let (call, a) = match s & 0xff {
                0 => (Bc::SetTransparent, 1),
                1 => (Bc::SetScroller, arg(A::Comp, 0)),
                _ => (Bc::SetFontSize, i(0) as isize),
            };
            if let Some(b) = crate::browserobj::lookup(c) {
                b.call(call, a, 0, 0, 0, 0);
            }
        }
        // MSButtonBase's `SetFont(f[0])` and `SetWrap(i[0] != 0)` on its wrapped text (R6 WON round 52: its view went)
        _ if s == key(EE_WON_CFG_T_MSBUTTON, 0) || s == key(EE_WON_CFG_T_MSBUTTON, 6) => {
            let Some(w) = crate::wrapobj::msbtn_text(c).filter(|w| *w != 0) else { return false };
            let (which, v) = if s & 0xff == 0 {
                (crate::guihost::EeWonWbText::SetFont, arg(A::Font, 0))
            } else {
                (crate::guihost::EeWonWbText::SetWrap, on(0))
            };
            // SAFETY: the button's live wrapped text
            unsafe { crate::wrapobj::ee_won_wrapt_call(w as *mut c_void, which, v) };
        }
        // `SetDefaultButton(static_cast<Button*>(c[0]))`
        _ if s == key(EE_WON_CFG_T_DIALOG, 4) => {
            let Some(d) = crate::registry::lookup_arc::<crate::dialogobj::EeWonDialog>(c) else { return false };
            d.call(crate::dialogobj::EeWonDlgCall::SetDefaultButton, arg(A::Comp, 0), 0, 0);
        }
        // the WON list control's list (its scroll area, a MultiListArea)
        _ if s == key(EE_WON_CFG_T_WLISTCTRL, 1)
            || s == key(EE_WON_CFG_T_WLISTCTRL, 2)
            || s == key(EE_WON_CFG_T_WLISTCTRL, 3) =>
        {
            use crate::scrollerobj::{EeWonScroller, EeWonScrollerCall as Sc};
            let Some(sc) = crate::registry::lookup_arc::<EeWonScroller>(c) else { return false };
            let area = sc.call(Sc::GetScrollArea, 0, 0, 0);
            if s & 0xff == 3 {
                let Some(l) = crate::registry::lookup_arc::<crate::listobj::EeWonList>(area) else { return false };
                l.call(crate::listobj::EeWonListCall::SetListFlags, i(1) as isize, on(0), 0);
            } else {
                use crate::multiobj::EeWonMultiCall as M;
                let Some(m) = crate::registry::lookup_arc::<crate::multiobj::EeWonMulti>(area) else { return false };
                m.call(if s & 0xff == 1 { M::SetNumColumns } else { M::SetDynamicSizeColumn }, i(0) as isize, 0, 0);
            }
        }
        _ => return false,
    }
    true
}

/// The host's op function (cfgcomp.rs `EeWonCfgTabOpFn`'s).
pub(crate) type TabOpFn = fn(*mut c_void, crate::cfgcomp::EeWonCfgTabOp, isize, isize, isize, &mut bool) -> isize;

/// The table reader's C++ frame (CfgTabFrame) through its host's `arg`: its values and the addresses of its slots
/// (R6 WON round 52).
struct Fr<'a>(&'a dyn Fn(A, i32) -> isize);
impl Fr<'_> {
    fn slot<T>(&self, w: A) -> *mut T {
        (self.0)(w, 0) as *mut T
    }
    fn int(&self, s: i32) -> i32 {
        (self.0)(A::Int, s) as i32
    }
    fn comp(&self, s: i32) -> isize {
        (self.0)(A::Comp, s)
    }
    fn ni(&self) -> i32 {
        (self.0)(A::IntCount, 0) as i32
    }
    /// A count (`ni`, `nc`) = `v`.
    fn set(&self, w: A, v: i32) {
        // SAFETY: the frame's count
        unsafe { *self.slot::<i32>(w) = v };
    }
    fn push_int(&self, v: i32) {
        let n = self.ni();
        // SAFETY: the frame's twelve ints (a table never pushes more)
        unsafe { *self.slot::<i32>(A::IntsAt).add(n as usize) = v };
        self.set(A::IntCountAt, n + 1);
    }
    fn pop_int(&self) -> i32 {
        let n = self.ni() - 1;
        self.set(A::IntCountAt, n);
        self.int(n)
    }
    fn push_comp(&self, c: isize) {
        let n = (self.0)(A::CompCount, 0) as i32;
        // SAFETY: the frame's two components
        unsafe { *self.slot::<isize>(A::CompsAt).add(n as usize) = c };
        self.set(A::CompCountAt, n + 1);
    }
    /// `c[--nc]`.
    fn pop_comp(&self) -> isize {
        let n = (self.0)(A::CompCount, 0) as i32 - 1;
        self.set(A::CompCountAt, n);
        self.comp(n)
    }
    /// A SmartPtr slot's pointer.
    fn get(&self, w: A) -> isize {
        member(self.slot::<isize>(w) as isize, 0)
    }
    /// A SmartPtr slot = `v` (held).
    fn hold(&self, w: A, v: isize) {
        assign_ptr(self.slot::<isize>(w) as isize, 0, v);
    }
    /// A SmartPtr slot = `v`, its reference adopted (a new image's).
    fn adopt(&self, w: A, v: isize) {
        // SAFETY: the frame's SmartPtr
        let old = unsafe { self.slot::<isize>(w).replace(v) };
        if old != 0 {
            crate::gamewin::rf(old, false);
        }
    }
}

/// `WONNewLayout(k, r0, r1, i0, i1, i2, h, v)` (no reference yet).
fn new_layout(k: crate::layoutobj::EeWonLayoutKind, r0: isize, r1: isize, i: [i32; 3], h: bool, v: bool) -> isize {
    crate::layoutobj::ee_won_layout_rc_basic(k, r0 as *mut c_void, r1 as *mut c_void, i[0], i[1], i[2], h, v) as isize
}

/// `Container::Fn2F6140(child, flags, reference, x, y, width, height, id)` on the container component `ct_comp`: a
/// child layout of the child against the reference, held by the container in group `id`.
fn add_rule(ct_comp: isize, child: isize, flags: i32, reference: isize, r: [i32; 4], id: i32) {
    let ct = crate::compmem::get(ct_comp).ct;
    let init = crate::layoutobj::ee_won_layout_init_child(
        flags,
        child as *mut c_void,
        reference as *mut c_void,
        r[0],
        r[1],
        r[2],
        r[3],
    );
    // SAFETY: a new instruction (no reference yet) the live container holds
    let (l, lay) = unsafe {
        let l = crate::layoutobj::ee_won_layout_rc(&init) as isize;
        (l, crate::layoutobj::rc_lay_id(l))
    };
    crate::ctobj::ct_layout_call(ct, crate::layoutobj::EeWonLayoutMgrCall::AddChildLayout, l, lay, id as isize);
}

/// A live image handle's width (`GetWidth()`, an unsigned short), 0 without one.
fn image_width(h: isize) -> i32 {
    if h == 0 {
        return 0;
    }
    // SAFETY: the live handle's Rust image (its `mRust`)
    unsafe {
        let o = *((h as usize + crate::imgobj::EE_WON_IMAGE_RUST_AT) as *const *const crate::imgobj::EeWonImage);
        crate::imgobj::ee_won_image_get(o, crate::imgobj::EeWonImageField::Width) as u16 as i32
    }
}

/// The table reader's frame-free ops (WONCfgTable.inl's CfgTabOp) in the game, None for the C++ host's.
pub(crate) fn tab_op(
    f: TabOpFn,
    frame: *mut c_void,
    op: crate::cfgcomp::EeWonCfgTabOp,
    x: isize,
    y: isize,
    z: isize,
) -> Option<isize> {
    use crate::cfgcomp::EeWonCfgTabOp as T;
    use crate::layoutobj::EeWonLayoutKind as L;
    if !crate::compobj::is_real_game() || op == T::Arg {
        return None;
    }
    // the frame's values and slots (the host's `Arg` op: CfgTabArg)
    let fa = |w: A, slot: i32| {
        let mut ok = true;
        f(frame, T::Arg, w as isize, slot as isize, 0, &mut ok)
    };
    let fr = Fr(&fa);
    let lay = |k: L, r0: isize, r1: isize, i: [i32; 3], h: bool| {
        fr.hold(A::LayAt, new_layout(k, r0, r1, i, h, false));
        0
    };
    // the frame's config (`CfgTabFrame::mConfig`, its first member), its component and (a container kind's) layout
    // state
    let cfg = || member(frame as isize, 0);
    let comp = || Some(member(cfg(), at()?.component));
    let zz = |_: isize| 0;
    Some(match op {
        // the frame's ints and components (R6 WON round 52: CfgTabOp's cases)
        T::Int => fr.int(x as i32) as isize,
        T::IntCount => fr.ni() as isize,
        T::PopInt => fr.pop_int() as isize,
        T::PushInt => {
            fr.push_int(x as i32);
            0
        }
        T::PushComp => {
            fr.push_comp(x);
            0
        }
        T::SetIntCount => {
            fr.set(A::IntCountAt, x as i32);
            0
        }
        T::SetCompCount => {
            fr.set(A::CompCountAt, x as i32);
            0
        }
        // the container config's `mLayoutRef = c[x]`
        T::SetLayoutRef => put(cfg(), at()?.layout_ref, fr.comp(x as i32)),
        T::FrameChild => fr.get(A::ChildAt),
        T::FrameRaw => fr.get(A::RawAt),
        T::SetFrameChild => {
            fr.hold(A::ChildAt, x);
            0
        }
        // the container config's `mContainer->AddLayoutPoint(x->get())` and
        // `mContainer->Fn2F6140(c[0], x[0], c[1], x[1], x[2], x[3], x[4], mCurLayoutId)`
        T::PointAdd => {
            let ct = crate::compmem::get(member(cfg(), at()?.container)).ct;
            crate::ctobj::ct_layout_call(ct, crate::layoutobj::EeWonLayoutMgrCall::AddLayoutPoint, member(x, 0), 0, 0);
            0
        }
        T::AddLayoutRule => {
            // SAFETY: the composition's five ints
            let r = unsafe { std::slice::from_raw_parts(x as *const i32, 5) };
            let id = i32_at(cfg(), at()?.cur_layout_id);
            add_rule(member(cfg(), at()?.container), fr.comp(0), r[0], fr.comp(1), [r[1], r[2], r[3], r[4]], id);
            0
        }
        // `(*(SmartPtr<ImageFilterConfig>*)x)->SetRawImage((RawImage*)y)`
        T::FilterSetRaw => {
            filter_set_raw(member(x, 0), &at()?, y);
            0
        }
        // `c[nc++] = WONMadeCast(x, ScrollArea)`
        T::PushScrollArea => {
            let made =
                crate::compmade::ee_won_comp_made_is(x as *const c_void, crate::compmade::EeWonMadeClass::ScrollArea);
            fr.push_comp(if made { x } else { 0 });
            0
        }
        // the frame's border `fr = WONFrame(x->get(), y)` / `WONFrame(x->get(), y[0], y[1], y[2], y[3])`
        T::FrameOne | T::FrameFour => {
            let f = fa(A::Frame, 0) as *mut crate::shell_won::EeWonFrameIn;
            let b = if op == T::FrameOne {
                [y as i32; 4]
            } else {
                // SAFETY: the composition's four ints
                let v = unsafe { std::slice::from_raw_parts(y as *const i32, 4) };
                [v[0], v[1], v[2], v[3]]
            };
            // the assignment's Copy: a private duplicate of the image (none without one), then the borders
            let dup = image_call(member(x, 0), crate::imgobj::EeWonImageCall::Duplicate, 0, 0, 0, 0);
            // SAFETY: the frame's WONFrame (EeWonFrameIn's layout, its image a SmartPtr adopting the duplicate)
            let old = unsafe {
                ((*f).left, (*f).top, (*f).right, (*f).bottom) = (b[0], b[1], b[2], b[3]);
                std::ptr::addr_of_mut!((*f).image).replace(dup)
            };
            if old != 0 {
                crate::gamewin::rf(old, false);
            }
            0
        }
        // a held new component cursor drawing the image read (`new SmartPtr<Cursor>(WONNewComponentCursor(
        // WONNewImageComponent(m[0])))`), and its box freed
        T::CursorNew => {
            let image = fa(A::Image, 0);
            let comp = crate::compmade::ee_won_image_comp_new(image as *mut c_void, false) as isize;
            let host = Some(crate::cursorobj::ee_won_cursor_game_host as fn(_, _, _, _) -> _);
            let cur = crate::cursorobj::wrap_made(crate::cursorobj::new_component(host, comp, 0, 0));
            if cur != 0 {
                crate::gamewin::rf(cur, true);
            }
            Box::into_raw(Box::new(cur)) as isize
        }
        T::CursorFree => {
            // SAFETY: a box CursorNew made
            let cur = *unsafe { Box::from_raw(x as *mut isize) };
            if cur != 0 {
                crate::gamewin::rf(cur, false);
            }
            0
        }
        // the frame's layout = a new layout of its class over the components and ints read
        T::LaySpaceEvenly => lay(L::SpaceEvenly, fr.pop_comp(), 0, [fr.int(0), fr.int(1), 0], x != 0),
        T::LayClearRight => lay(L::ClearRight, fr.pop_comp(), 0, [fr.int(0), 0, 0], false),
        T::LaySizeAtLeast => lay(L::SizeAtLeast, fr.pop_comp(), 0, [fr.int(0), fr.int(1), 0], false),
        T::LayNoOverlap => lay(L::NoOverlap, fr.comp(1), fr.comp(0), [fr.int(2), fr.int(0), fr.int(1)], false),
        // `WONSetStandardCursor((StandardCursor)i[0], ((SmartPtr<Cursor>*)x)->get())`
        T::SetStdCursor => {
            let cur = member(x, 0);
            crate::cursorobj::ee_won_cursor_set_standard(
                Some(crate::cursorobj::ee_won_cursor_game_host),
                fr.int(0),
                cur,
            );
            0
        }
        // the skin's `CopySimpleButtonType` / `CopyButtonType(s[0], comp)` and `SetButtonType(x, s[0], y)`
        T::SkinCopySimple | T::SkinCopyButton => {
            let Some(sk) = crate::skinobj::global() else { return Some(0) };
            // SAFETY: the frame's GUIString, the configured component
            isize::from(unsafe {
                sk.copy_gui_type(op == T::SkinCopySimple, fa(A::StrPtr, 0) as *const c_void, comp()? as *mut c_void)
            })
        }
        T::SkinSetType => {
            if let Some(sk) = crate::skinobj::global() {
                // SAFETY: as above, the component `y`
                unsafe { sk.set_gui_type(x != 0, fa(A::StrPtr, 0) as *const c_void, y as *mut c_void) };
            }
            0
        }
        // a new layout point config's parent = this config; a held raw image's pointer; a stretch image config's
        // (`x`) attributes copied from this one's and its image set; whether a held image is a stretch image (R6 WON
        // round 52)
        T::PointParent => put(member(x, 0), at()?.parent, cfg()),
        T::HeldRaw => member(x, 0),
        T::StretchCopy => {
            let from = member(cfg(), at()?.stretch);
            cfg_image_call(member(x, at()?.stretch), crate::imgobj::EeWonImageCall::StretchCopy, from, 0)
        }
        T::StretchSetImage => {
            cfg_image_call(member(x, at()?.stretch), crate::imgobj::EeWonImageCall::StretchSetImage, y, 0)
        }
        T::IsStretch => {
            let h = member(x, 0);
            // SAFETY: a live handle's Rust image (or none)
            isize::from(
                h != 0
                    && unsafe {
                        crate::imgobj::ee_won_image_kind(
                            *((h as usize + crate::imgobj::EE_WON_IMAGE_RUST_AT)
                                as *const *const crate::imgobj::EeWonImage),
                        )
                    } == crate::imgobj::EeWonImageKind::Stretch,
            )
        }
        // the font config's `mDescriptor.mStyle`, read and set (R6 WON round 52)
        T::FontStyleOf => i32_at(cfg(), at()?.desc_style) as isize,
        T::SetFontStyle => put_i32_at(cfg(), at()?.desc_style, x as i32),
        T::CompLeft => crate::compmem::left(comp()?) as isize,
        T::CompTop => crate::compmem::top(comp()?) as isize,
        T::CompWidth => crate::compmem::width(comp()?) as isize,
        T::CompHeight => crate::compmem::height(comp()?) as isize,
        T::CompSetPos => zz(kc(comp()?, K::SetPos, x, y, 0)),
        T::CompSetSize => zz(kc(comp()?, K::SetSize, x, y, 0)),
        T::CompSizeAtLeast => zz(kc(comp()?, K::SetSizeAtLeast, x, y, 0)),
        T::RequestFocus => zz(kc(comp()?, K::RequestFocus, 0, 0, 0)),
        T::SetHasWidth => set_flag(cfg(), 0, x != 0)?,
        T::SetHasHeight => set_flag(cfg(), 1, x != 0)?,
        T::LayoutInstruction => i32_at(cfg(), at()?.layout_instruction) as isize,
        T::SetLayoutInstruction => put_i32_at(cfg(), at()?.layout_instruction, x as i32),
        T::LayoutParam => i32_at(cfg(), at()?.layout_params + 4 * x.clamp(0, 3) as usize) as isize,
        T::SetLayoutParam => put_i32_at(cfg(), at()?.layout_params + 4 * x.clamp(0, 3) as usize, y as i32),
        T::LayoutRef => member(cfg(), at()?.layout_ref),
        // `mContainer->EnableLayoutInstructions(x, y != 0)`
        T::EnableLayout => {
            let ct = crate::compmem::get(member(cfg(), at()?.container)).ct;
            zz(crate::ctobj::ct_layout_call(
                ct,
                crate::layoutobj::EeWonLayoutMgrCall::EnableInstructions,
                x,
                isize::from(y != 0),
                0,
            ))
        }
        // `WONSkinSet((EeWonSkinSlot)x, (int)y, (Component*)z)`
        T::SkinSet => {
            let slot = crate::skinobj::EeWonSkinSlot::from_u32(u32::try_from(x).ok()?)?;
            if let Some(sk) = crate::skinobj::global() {
                sk.set_slot(slot, y as i32, z as *mut c_void);
            }
            0
        }
        // `((WONButton*)x)->SetButtonFlags(8, true)`
        T::RadioFlag => {
            hobj::<crate::btnobj::EeWonButton>(x)?.call(crate::btnobj::EeWonBtnCall::SetButtonFlags, 8, 1, 0);
            0
        }
        // the WON button's `GetRightTextPad()` and `SetHorzTextPad(x, y)` (R6 WON round 52: WONButton has no view)
        T::RightTextPad | T::SetHorzTextPad => {
            use crate::wonbtnobj::{EeWonWbCall as Wb, EeWonWbField as F};
            let wb = crate::registry::lookup_arc::<crate::wonbtnobj::EeWonWonButton>(comp()?)?;
            if op == T::RightTextPad {
                wb.call(Wb::Get, F::RightTextPad as isize, 0, 0, 0)
            } else {
                wb.call(Wb::Set, F::LeftTextPad as isize, x, 0, 0);
                wb.call(Wb::Set, F::RightTextPad as isize, y, 0, 0);
                0
            }
        }
        // `WONShell::Op((Component*)x, SetSkin, 0)`
        T::ShellSetSkin => {
            shell_op(x, crate::shell::EeWonShellOp::SetSkin, 0);
            0
        }
        // `WONShellFrameOp(comp, SetFrame, WONFrame())`: the scroll container's frame none (R6 WON round 52)
        T::ClearScrollFrame => {
            let none = crate::shell_won::EeWonFrameIn { left: 0, top: 0, right: 0, bottom: 0, image: 0 };
            shell_op(comp()?, crate::shell::EeWonShellOp::SetFrame, &none as *const _ as isize);
            0
        }
        // the parse's line count and timer (`ConfigParser::ResetLineCount()`, `PerfTimer::GlobalStart/Stop()`,
        // `gLinesParsed = ConfigParser::GetLineCount()`: ee_won_net config.rs, perftimer.rs; R6 WON round 52)
        T::ResetLineCount => {
            ee_won_net::config::ee_won_config_reset_line_count();
            0
        }
        T::TimerStart => {
            ee_won_net::perftimer::ee_won_perf_global_start();
            0
        }
        T::TimerStop => {
            ee_won_net::perftimer::ee_won_perf_global_stop();
            0
        }
        T::KeepLinesParsed => {
            LINES_PARSED.store(ee_won_net::config::ee_won_config_line_count(), Ordering::Relaxed);
            0
        }
        // `WONCompCast<ScrollArea>((Component*)x) != NULL`: every scroll area has its pane
        T::IsScrollArea => isize::from(crate::registry::has_kind(x, G::Pane)),
        // `((Scrollbar*)comp)->SetScrollRect(new Button)` (R6 WON GUI round 51: Scrollbar has no view)
        T::NewScrollRect => {
            let bar = crate::registry::lookup_arc::<crate::barobj::EeWonScrollbar>(comp()?)?;
            bar.call(crate::barobj::EeWonBarCall::SetPart, 2, crate::compmade::new_button(), 0);
            0
        }
        _ => return None,
    })
}

/// The config bodies' one-statement ops (WONCfgBody.inl's CfgBodyHost) in the game: `k` the config, `member` the
/// host's member reads (its component, font and image); None for the C++ host's.
pub(crate) fn body_op(op: crate::cfgbody::EeWonCfgBodyOp, k: isize, x: isize, y: isize, z: isize) -> Option<isize> {
    use crate::cfgbody::EeWonCfgBodyOp as B;
    if !crate::compobj::is_real_game() {
        return None;
    }
    // `k->EnsureComma()`, `k->ParseChild(*(ConfigParser*)y, the boxed config x, false, true)` (the percent layout's
    // and the scheme's) and the base `HandleInstruction(parser x, the text y, z bytes)` on the Rust objects (R6 WON
    // round 54; an exception is the channel's)
    let cfg = || crate::compcfg::obj_of(k).cast::<c_void>();
    // a held text in a box (the original's `new GUIString(...)`, its one pointer), freed by TextFree: the button's
    // text and `k->ReadString(false)` (R6 WON round 54: their C++ cases went)
    let boxed = |data: isize| Box::into_raw(Box::new(data)) as isize;
    match op {
        B::BtnTextHold => {
            let comp = crate::compcfg::game_component(k);
            // SAFETY: the config's live button; its text (a `const GUIString*`, NULL for none)
            let s = unsafe {
                crate::compobj::ee_won_comp_call(
                    comp as *mut c_void,
                    Some(crate::compobj::ee_won_comp_game_host),
                    crate::compobj::EeWonCompCall::ButtonText,
                    0,
                    0,
                    0,
                )
            };
            let data = if s == 0 {
                crate::guistrobj::gstr_from_units(&[]) as isize
            } else {
                // SAFETY: a live GUIString: its data pointer
                unsafe { *(s as *const isize) }
            };
            // SAFETY: a live text
            unsafe { crate::guistrobj::gstr_ref(data as *const crate::guistrobj::EeWonGstr) };
            return Some(boxed(data));
        }
        B::ReadTextHold => {
            let mut out: isize = 0;
            if !cfg().is_null() {
                // SAFETY: a config call on the config's live Rust object; the held text at `out`
                let r = unsafe {
                    crate::compcfg::game_call(
                        cfg(),
                        crate::compcfg::EeWonCcCall::ReadString,
                        &mut out as *mut isize as isize,
                        0,
                        0,
                        0,
                    )
                }?;
                if r == ee_won_net::exc::EE_WON_THROWN {
                    return Some(r);
                }
            }
            if out == 0 {
                out = crate::guistrobj::gstr_from_units(&[]) as isize;
                // SAFETY: the new text
                unsafe { crate::guistrobj::gstr_ref(out as *const crate::guistrobj::EeWonGstr) };
            }
            return Some(boxed(out));
        }
        B::TextFree => {
            // SAFETY: a box BtnTextHold or ReadTextHold made; its held text
            let data = *unsafe { Box::from_raw(x as *mut isize) };
            if data != 0 {
                unsafe { crate::guistrobj::gstr_release(data as *const crate::guistrobj::EeWonGstr) };
            }
            return Some(0);
        }
        B::EnsureComma | B::BaseInstruction if cfg().is_null() => return None,
        // SAFETY: a config call on the config's live Rust object
        B::EnsureComma => {
            return unsafe { crate::compcfg::game_call(cfg(), crate::compcfg::EeWonCcCall::EnsureComma, 0, 0, 0, 0) }
        }
        B::BaseInstruction => {
            let mut out = false;
            let at = &mut out as *mut bool as isize;
            // SAFETY: as above; the text's `z` bytes
            let r = unsafe {
                crate::compcfg::game_call(cfg(), crate::compcfg::EeWonCcCall::HandleInstructionBase, at, x, y, z)
            }?;
            return Some(if r == ee_won_net::exc::EE_WON_THROWN { r } else { isize::from(out) });
        }
        B::PercentParse | B::SchemeParse => {
            let o = crate::compcfg::group_of(k as *mut c_void)?;
            // SAFETY: the box's held config (a SmartPtr: one pointer); the game's live group and parser
            let r = unsafe {
                ee_won_net::cfgobject::ee_won_cfgo_parse_child(
                    o,
                    y as *mut c_void,
                    *(x as *const *mut c_void),
                    false,
                    true,
                    std::ptr::null_mut(),
                )
            };
            return Some(if r < 0 { ee_won_net::exc::EE_WON_THROWN } else { r as isize });
        }
        _ => {}
    }
    // `((ComponentConfig*)x)->mParent` (single inheritance), `->mComponent.get()`
    if op == B::CfgParent {
        return Some(member(x, at()?.parent));
    }
    if op == B::CfgComponent {
        return Some(member(x, at()?.component));
    }
    // the button kind's component (`k->mComponent.get()`)
    let comp_at = at()?.component;
    let btn = || member(k, comp_at);
    let image = || {
        // SAFETY: the image config's live image handle (or none)
        unsafe { crate::imgobj::image_of(member(k, at().map_or(0, |a| a.image))) }
    };
    // a held new config of a kind in a box (`new SmartPtr<T>(new T(kind))`)
    let new_boxed = |kind: crate::cfgkind::EeWonCfgKind| {
        let cx = crate::compcfg::game_cx(k)?;
        Some(crate::cfgtabgame::boxed(cx.call(O::NewOfKind, std::ptr::null_mut(), kind as isize, 0, 0, 0)))
    };
    Some(match op {
        // `k->EndOfString()`; the percent layout's and the scheme's boxed configs, made and freed; the font config's
        // `mFont.get()`, the image config's `mImage.get()`; the parser `x`'s `SetError("Component not found: " +
        // k->mName, false)` (R6 WON round 53)
        B::EndOfString => isize::from(crate::compcfg::tab_end(crate::compcfg::obj_of(k).cast())),
        B::PercentNew => new_boxed(crate::cfgkind::EeWonCfgKind::PercentLayout)?,
        B::SchemeNew => new_boxed(crate::cfgkind::EeWonCfgKind::ColorScheme)?,
        B::PercentFree | B::SchemeFree => {
            crate::cfgtabgame::unbox(x);
            0
        }
        B::FontPtr => member(k, at()?.font),
        B::ImagePtr => member(k, at()?.image),
        B::PercentNotFound => {
            let mut name: Vec<u8> = b"Component not found: ".to_vec();
            // SAFETY: the live game config
            name.extend_from_slice(unsafe { ee_won_net::cfgobject::game_name(k as *mut c_void, false) });
            // SAFETY: the live parser `x`
            unsafe { ee_won_net::cfgparser::ee_won_cfgp_set_error(x as *mut _, name.as_ptr(), name.len(), false) };
            0
        }
        B::BtnWidth => crate::compmem::width(btn()) as isize,
        B::BtnHeight => crate::compmem::height(btn()) as isize,
        B::BtnDesired => {
            kc(btn(), K::DesiredSize, x, x + 4, 0);
            0
        }
        B::BtnSetSize => {
            kc(btn(), K::SetSize, x, y, 0);
            0
        }
        // `CFG_BTN->SetText(*(GUIString*)x, true)` (R6 WON round 52)
        B::BtnSetText => {
            hobj::<crate::btnobj::EeWonButton>(btn())?.call(crate::btnobj::EeWonBtnCall::SetText, x, 1, 0);
            0
        }
        // `((Component*)x)->GetOwnColorScheme()`
        B::OwnScheme => kc(x, K::OwnColorScheme, 0, 0, 0),
        // the font config's recalculation flag, its font (set: held), its descriptor's size; the filter's raw flag;
        // the percent layout `x`'s (a `SmartPtr<PercentLayoutConfig>*`) reference `y`, and its first reference =
        // this config's component (WindowManager.cpp's CfgBodyHost until R6 WON round 52)
        B::NeedRecalc => {
            // SAFETY: the live config's bool member
            isize::from(unsafe { *((k as usize + at()?.need_recalc) as *const bool) })
        }
        B::ClearRecalc => {
            // SAFETY: as above
            unsafe { *((k as usize + at()?.need_recalc) as *mut bool) = false };
            0
        }
        B::SetFontPtr => {
            assign_ptr(k, at()?.font, x);
            0
        }
        B::DescSize => i32_at(k, at()?.desc_size) as isize,
        B::FilterIsRaw => {
            // SAFETY: the live config's bool member
            isize::from(unsafe { *((k as usize + at()?.raw_is) as *const bool) })
        }
        B::FilterRawDone => {
            // SAFETY: as above
            unsafe { *((k as usize + at()?.raw_is) as *mut bool) = false };
            0
        }
        B::PercentRef => member(member(x, 0), at()?.refs + 8 * y as usize),
        // the scheme config's colours copied from scheme `x`; the container's scheme = the scheme config `x`'s (a
        // `SmartPtr<ColorSchemeConfig>*`)
        B::CopyScheme => {
            let to = member(k, at()?.scheme) as usize + crate::records::EE_WON_SCHEME_COLORS_AT;
            let from = x as usize + crate::records::EE_WON_SCHEME_COLORS_AT;
            // SAFETY: two live schemes' 17 colours
            unsafe { std::ptr::copy(from as *const u32, to as *mut u32, 17) };
            0
        }
        B::SchemeSet => {
            let scheme = member(member(x, 0), at()?.scheme);
            kc(member(k, at()?.container), K::SetColorScheme, scheme, 0, 0);
            0
        }
        B::PercentRefSelf => {
            let comp = member(k, comp_at);
            // SAFETY: the percent layout config's pointer array
            unsafe { *((member(x, 0) as usize + at()?.refs) as *mut isize) = comp };
            0
        }
        // `WindowManager::GetDefaultWindowManager()->mColorScheme.get()` (R6 WON round 52)
        B::DefaultScheme => crate::gamewin::default_scheme()?,
        // the font config's font's height (its platform font, `Font::mRust`)
        B::FontHeight => {
            let f = member(k, at()?.font);
            crate::platfont::made_plat_font(f).map_or(0, |r| r.metric(0) as isize)
        }
        // the font config's font's descriptor against its own (the face without case), its font fetched from the
        // default window by its descriptor, its descriptor taken from font `x`; the filter's image = its raw
        // image's native image on the default window; the percent layout made of holder `x`'s config and added to
        // the container under the layout id; the percent config's target looked up by its name in its parent
        // (WindowManager.cpp's CfgBodyHost until R6 WON round 55)
        B::FontStale | B::FontFetch | B::TakeDescriptor => {
            let a = at()?;
            let c = crate::compcfg::obj_of(k);
            if c.is_null() {
                return Some(0);
            }
            // SAFETY: the config's live Rust object
            let mut face = unsafe { (*c).face.borrow_mut() };
            let (style, size) = (i32_at(k, a.desc_style), i32_at(k, a.desc_size));
            let font = if op == B::TakeDescriptor { x } else { member(k, a.font) };
            // SAFETY: a live game font (Rust-made: platfont.rs), or none
            let font = unsafe { (font as *const crate::platfont::EeWonMadeFont).as_ref() };
            match (op, font) {
                (B::FontStale, Some(f)) => isize::from(
                    f.size != size || f.style != style || ee_won_net::strcase::compare_no_case(f.face(), &face) != 0,
                ),
                (B::TakeDescriptor, Some(f)) => {
                    *face = f.face().to_vec();
                    put_i32_at(k, a.desc_style, f.style);
                    put_i32_at(k, a.desc_size, f.size);
                    0
                }
                (B::FontFetch, _) => {
                    let w = crate::gamewin::wm_field(crate::wmobj::EeWonWmField::DefaultWindow)?;
                    let f = crate::gamewin::window_font(w, &face, style, size)?;
                    drop(face);
                    assign_ptr(k, a.font, f);
                    0
                }
                _ => 0,
            }
        }
        B::FilterNative => {
            let a = at()?;
            let w = crate::gamewin::wm_field(crate::wmobj::EeWonWmField::DefaultWindow)?;
            let ctx = member_at(w, crate::records::EE_WON_WINDOW_CONTEXT_AT);
            // a new handle with one reference, held by the config's image member
            let n = image_call(member(k, a.raw_image), crate::imgobj::EeWonImageCall::Native, ctx, 0, 0, 0);
            assign_ptr(k, a.image, n);
            if n != 0 {
                crate::gamewin::rf(n, false);
            }
            0
        }
        B::PercentAdd => {
            let a = at()?;
            let pct = member(x, 0) as usize;
            let ct = crate::compmem::get(member(k, a.container)).ct;
            // SAFETY: the percent config's target (before its four references), references and eight parameters;
            // a new instruction (no reference yet) the live container holds
            let (l, lay) = unsafe {
                let init = crate::layoutobj::ee_won_layout_init_percent(
                    *((pct + a.refs - PTR) as *const *mut c_void),
                    (pct + a.refs) as *const *mut c_void,
                    (pct + a.params) as *const i32,
                );
                let l = crate::layoutobj::ee_won_layout_rc(&init) as isize;
                (l, crate::layoutobj::rc_lay_id(l))
            };
            crate::ctobj::ct_layout_call(
                ct,
                crate::layoutobj::EeWonLayoutMgrCall::AddChildLayout,
                l,
                lay,
                i32_at(k, a.cur_layout_id) as isize,
            );
            0
        }
        B::PercentFind => {
            let a = at()?;
            // SAFETY: the live game config
            let name = unsafe { ee_won_net::cfgobject::game_name(k as *mut c_void, false) };
            let target = crate::compcfg::game_child_component(member(k, a.parent), name) as isize;
            put(k, a.refs - PTR, target);
            target
        }
        // the image config's image's size (`unsigned short`)
        B::ImgWidth => image()?.width() as u16 as isize,
        B::ImgHeight => image()?.height() as u16 as isize,
        _ => return None,
    })
}

/// A pointer member of the object `c` at `at` (0 for no object).
fn member_at(c: isize, at: usize) -> isize {
    if c == 0 {
        return 0;
    }
    member(c, at)
}
