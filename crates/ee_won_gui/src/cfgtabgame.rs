//! The game's table-reader frame (R6 WON round 53): `ComponentConfig::RunTable`'s `CfgTabFrame` and its host
//! (WindowManager.cpp's CfgTabRead, CfgTabPut, CfgTabText, CfgTabPush, CfgTabPeek, CfgTabArg, CfgTabApply,
//! CfgTabSet, CfgTabFail, CfgTabClear and CfgTabOp until that round) as a Rust frame.
//!
//! The frame keeps the original's slots: the ints, the strings (GUIStrings: one counted text each), the font, the
//! image, the components, the layout, the sound, the background, the selection colour, the frame value, the cursor,
//! the raw image, the raw strings and the child config. A read the original made through a C++ forward is made here
//! on the config's own Rust object (compcfg.rs); a failure the original threw as a `ConfigObjectException` is kept as
//! its message, and a host op that threw leaves its exception in the C++ call's frame (`CcErr::Host`). The interpreter
//! (cfgtab.rs `run`), the setters made in Rust (cfgset.rs, cfggame.rs) and the compositions (cfgcomp.rs) run over
//! this frame through the same `EeWonCfgTabHost` the drivers' worlds hand them.

use std::ffi::c_void;

use crate::cfgcomp::EeWonCfgTabOp as T;
use crate::cfgset::EeWonCfgArg as A;
use crate::cfgtab::{EeWonCfgRead as Rd, EeWonCfgTabHost};
use crate::compcfg::{CcErr, Cx, EeWonCcOp, EeWonCompCfg};
use crate::guistrobj::{gstr_ref, gstr_release, EeWonGstr};
use crate::records::EeWonBackgroundRec;

type R<T> = Result<T, CcErr>;

/// A `Background` (its record, then its two SmartPtrs).
#[repr(C)]
struct Bg {
    rec: EeWonBackgroundRec,
    image: isize,
    comp: isize,
}
const _: () = assert!(std::mem::offset_of!(Bg, image) == crate::records::EE_WON_BACKGROUND_IMAGE_AT);

/// The frame (`CfgTabFrame`); the config first (cfggame.rs `tab_op` reads it there).
#[repr(C)]
struct Frame {
    config: isize,
    i: [i32; 12],
    ni: i32,
    s: [*mut EeWonGstr; 2],
    ns: i32,
    f: [isize; 1],
    nf: i32,
    m: [isize; 1],
    nm: i32,
    c: [isize; 2],
    nc: i32,
    lay: isize,
    snd: isize,
    bg: Bg,
    sel: crate::guidraw::EeWonSelColor,
    fr: crate::shell_won::EeWonFrameIn,
    cur: isize,
    raw: isize,
    rs: [Vec<u8>; 2],
    nrs: i32,
    child: isize,
    /// The config's Rust object and the C++ call's host and frame.
    cc: *mut EeWonCompCfg,
    cx: Cx,
    /// The run's failure (a message, or a host op's exception in the C++ frame).
    err: Option<CcErr>,
}

/// Holds `p` (a RefCount object; none for 0).
pub(crate) fn hold(p: isize) {
    if p != 0 {
        crate::gamewin::rf(p, true);
    }
}
pub(crate) fn release(p: isize) {
    if p != 0 {
        crate::gamewin::rf(p, false);
    }
}
/// A SmartPtr slot = `v` (held), the old one given back.
pub(crate) fn assign(slot: &mut isize, v: isize) {
    hold(v);
    release(std::mem::replace(slot, v));
}
/// A SmartPtr slot = `v`, its reference adopted.
fn adopt(slot: &mut isize, v: isize) {
    release(std::mem::replace(slot, v));
}

/// A held `SmartPtr<T>` box (the compositions read its first word): `v` held.
pub(crate) fn boxed(v: isize) -> isize {
    hold(v);
    boxed_adopt(v)
}
/// A box adopting `v`'s reference.
fn boxed_adopt(v: isize) -> isize {
    Box::into_raw(Box::new(v)) as isize
}
/// A box freed, its object given back.
pub(crate) fn unbox(b: isize) {
    if b != 0 {
        // SAFETY: a box `boxed` made
        release(*unsafe { Box::from_raw(b as *mut isize) });
    }
}
/// A box's object.
pub(crate) fn held(b: isize) -> isize {
    // SAFETY: a box `boxed` made
    unsafe { *(b as *const isize) }
}

/// A text's units.
fn units(t: *const EeWonGstr) -> Vec<u32> {
    // SAFETY: a live text
    unsafe { crate::guistrobj::data_units(t.cast()) }
}
/// `(std::string)text`.
fn narrow(t: *const EeWonGstr) -> Vec<u8> {
    ee_won_core::guistring::narrow(&units(t), crate::guistrobj::EE_WON_GSTR_WCHAR as u32)
}
/// `GUIString(std::string(bytes))`'s text, held (given back with `gstr_release`).
pub(crate) fn narrow_text(bytes: &[u8]) -> *mut EeWonGstr {
    // SAFETY: a new text of the bytes
    unsafe {
        let g = crate::guistrobj::ee_won_gstr_new(
            crate::guistrobj::EeWonGstrOp::AssignNarrow,
            bytes.as_ptr().cast(),
            bytes.len() as i32,
            0,
        );
        gstr_ref(g);
        g
    }
}
/// The units of `GUIString(std::string(bytes))`.
fn widen(bytes: &[u8]) -> Vec<u32> {
    let g = narrow_text(bytes);
    let u = units(g);
    // SAFETY: the reference narrow_text gave
    unsafe { gstr_release(g) };
    u
}

/// The frame at `p`.
/// Accesses the live [`Frame`] at `p` without keeping the borrow across host re-entry.
fn with_frame<R>(p: *mut c_void, f: impl FnOnce(&mut Frame) -> R) -> R {
    // SAFETY: `p` is a live frame of `run`; the borrow ends before `f` returns
    f(unsafe { &mut *(p as *mut Frame) })
}

impl Frame {
    /// The configured component (`mComponent.get()`).
    fn component(&self) -> isize {
        crate::compcfg::cfg_at().map_or(0, |at| member(self.config, at.component))
    }
    /// A failure kept: false.
    fn fail(&mut self, e: CcErr) -> bool {
        self.err = Some(e);
        false
    }
}

fn member(c: isize, at: usize) -> isize {
    // SAFETY: a live object's pointer member at its registered offset
    unsafe { *((c as usize + at) as *const isize) }
}

/// `SafeConfigGetComponent<T*>`'s check of a component of the Rust-made class `k` (a C++ component of a class
/// derived from it when `ct` asks for a container: only a Container makes a Rust container).
fn is_class(c: isize, k: crate::compmade::EeWonMadeClass, ct: bool) -> bool {
    if c == 0 {
        return false;
    }
    // SAFETY: a live component: its first word its vtable
    if unsafe { *(c as *const usize) } != 0 {
        return ct && crate::compmem::get(c).ct != 0;
    }
    crate::compmade::ee_won_comp_made_is(c as *const c_void, k)
}
/// `c` checked as `name`: "Invalid <name>" thrown otherwise.
fn checked(c: isize, ok: bool, name: &[u8]) -> R<isize> {
    if ok {
        Ok(c)
    } else {
        Err(CcErr::Msg([b"Invalid ".as_slice(), name].concat()))
    }
}

/// A read into the frame (`CfgTabRead`: the reads not made by compcfg.rs `tab_read`).
fn read(p: *mut c_void, kind: Rd) -> bool {
    use crate::compmade::EeWonMadeClass as M;
    let (cx, cc) = with_frame(p, |a| (a.cx, a.cc));
    // SAFETY: the config's live Rust object
    let cfg = unsafe { &*cc };
    let comp = |k: M, ct: bool, name: &[u8]| {
        cfg.read_component(&cx).and_then(|c| checked(c as isize, is_class(c as isize, k, ct), name))
    };
    let r: R<()> = match kind {
        Rd::Font => cfg.read_font(&cx).map(|v| {
            with_frame(p, |a| {
                adopt(&mut a.f[a.nf as usize], v as isize);
                a.nf += 1;
            })
        }),
        Rd::Image => cfg.read_image(&cx, false).map(|v| {
            with_frame(p, |a| {
                adopt(&mut a.m[a.nm as usize], v as isize);
                a.nm += 1;
            })
        }),
        Rd::Sound => cfg.read_sound(&cx).map(|v| with_frame(p, |a| adopt(&mut a.snd, v as isize))),
        Rd::Background => cfg.read_background(&cx).map(|b| {
            with_frame(p, |a| {
                let bg = &mut a.bg;
                bg.rec = EeWonBackgroundRec {
                    mColor: b.color,
                    mBorderColor: b.border_color,
                    mUseOffsets: b.use_offsets,
                    mStretchImage: b.stretch_image,
                    mWantGrabBG: b.want_grab_bg,
                };
                adopt(&mut bg.image, b.image as isize);
                adopt(&mut bg.comp, 0);
            })
        }),
        Rd::Comp => cfg.read_component(&cx).map(|c| with_frame(p, |a| push_comp(a, c as isize))),
        Rd::Container => comp(M::Container, true, b"Container").map(|c| with_frame(p, |a| push_comp(a, c))),
        Rd::Button => comp(M::Button, false, b"Button").map(|c| with_frame(p, |a| push_comp(a, c))),
        Rd::Scroller => comp(M::Scroller, false, b"Scroller").map(|c| with_frame(p, |a| push_comp(a, c))),
        Rd::MultiListArea => {
            comp(M::MultiListArea, false, b"MultiListArea").map(|c| with_frame(p, |a| push_comp(a, c)))
        }
        Rd::LayoutPoint => comp(M::LayoutPoint, false, b"LayoutPoint").map(|c| with_frame(p, |a| push_comp(a, c))),
        Rd::ScrollArea | Rd::Frame => {
            let w = if kind == Rd::ScrollArea {
                crate::cfgcomp::EeWonCfgComp::ReadScrollArea
            } else {
                crate::cfgcomp::EeWonCfgComp::ReadFrame
            };
            return crate::cfgcomp::ee_won_cfg_comp(Some(op), p, w);
        }
        Rd::RawStr => {
            // `rs[nrs++] = ReadRawString(false)`: the GUIString's units as wchar_t, narrowed
            let u: Vec<u32> = cfg.read_raw_string(false).iter().map(|&u| u as crate::compcfg::WChar as u32).collect();
            let n = ee_won_core::guistring::narrow(&u, crate::guistrobj::EE_WON_GSTR_WCHAR as u32);
            with_frame(p, |a| {
                a.rs[a.nrs as usize] = n;
                a.nrs += 1;
            });
            Ok(())
        }
        _ => Ok(()),
    };
    match r {
        Ok(()) => true,
        Err(e) => with_frame(p, |a| a.fail(e)),
    }
}

fn push_comp(a: &mut Frame, c: isize) {
    a.c[a.nc as usize] = c;
    a.nc += 1;
}

/// Where a read made in compcfg.rs goes (`CfgTabPut`).
fn put(p: *mut c_void, kind: Rd, v: isize) -> isize {
    with_frame(p, |a| match kind {
        Rd::Word => {
            a.ns = 1;
            std::ptr::addr_of_mut!(a.s[0]) as isize
        }
        Rd::SelColor => std::ptr::addr_of_mut!(a.sel) as isize,
        Rd::RawImage => {
            adopt(&mut a.raw, v);
            0
        }
        Rd::Cursor => {
            let c = crate::cursorobj::ee_won_cursor_standard(v as i32);
            assign(&mut a.cur, c);
            0
        }
        _ => {
            let at = std::ptr::addr_of_mut!(a.s[a.ns as usize]) as isize;
            a.ns += 1;
            at
        }
    })
}

fn text(p: *mut c_void, slot: i32, len: *mut u16, unit: *mut u32) -> *const c_void {
    let t = with_frame(p, |a| a.s[slot as usize]);
    // SAFETY: the text slot holds a live text and out pointers are writable
    unsafe {
        *len = (*t).buf.length;
        *unit = crate::guistrobj::EE_WON_GSTR_WCHAR as u32;
        (*t).buf.text
    }
}
fn push(p: *mut c_void, v: i32) {
    with_frame(p, |a| {
        a.i[a.ni as usize] = v;
        a.ni += 1;
    });
}
fn peek(p: *mut c_void, slot: i32) -> i32 {
    with_frame(p, |a| a.i[slot as usize])
}
/// `ConfigObjectException(msg + (std::string)s[slot])` kept.
fn fail(p: *mut c_void, msg: *const u8, len: usize, slot: i32) {
    let mut m = if len == 0 {
        Vec::new()
    } else {
        // SAFETY: the message's `len` bytes
        unsafe { std::slice::from_raw_parts(msg, len) }.to_vec()
    };
    with_frame(p, |a| {
        if slot >= 0 {
            m.extend(narrow(a.s[slot as usize]));
        }
        a.err = Some(CcErr::Msg(m));
    });
}
fn clear(p: *mut c_void) {
    with_frame(p, |a| {
        (a.ni, a.ns, a.nf, a.nm, a.nc, a.nrs) = (0, 0, 0, 0, 0, 0);
        adopt(&mut a.f[0], 0);
        adopt(&mut a.m[0], 0);
        adopt(&mut a.lay, 0);
        adopt(&mut a.raw, 0);
    });
}

/// The frame's values for the setters made in Rust (`CfgTabArg`).
fn arg(p: *mut c_void, w: A, slot: i32) -> isize {
    let s = slot.max(0) as usize;
    with_frame(p, |a| match w {
        A::Int => a.i[s] as isize,
        A::IntCount => a.ni as isize,
        A::StrPtr => std::ptr::addr_of_mut!(a.s[s]) as isize,
        A::Font => a.f[s],
        A::FontCount => a.nf as isize,
        A::Image => a.m[s],
        A::Comp => a.c[s],
        A::Component => a.component(),
        // SAFETY: a live text in the slot
        A::StrUnits => unsafe { (*a.s[s]).buf.text as isize },
        // SAFETY: as above
        A::StrLen => unsafe { (*a.s[s]).buf.length as isize },
        A::CompCount => a.nc as isize,
        A::Background => std::ptr::addr_of_mut!(a.bg) as isize,
        A::Frame => std::ptr::addr_of_mut!(a.fr) as isize,
        A::Sound => a.snd,
        A::Cursor => a.cur,
        A::IntsAt => a.i.as_mut_ptr() as isize,
        A::IntCountAt => std::ptr::addr_of_mut!(a.ni) as isize,
        A::CompsAt => a.c.as_mut_ptr() as isize,
        A::CompCountAt => std::ptr::addr_of_mut!(a.nc) as isize,
        A::LayAt => std::ptr::addr_of_mut!(a.lay) as isize,
        A::RawAt => std::ptr::addr_of_mut!(a.raw) as isize,
        A::ChildAt => std::ptr::addr_of_mut!(a.child) as isize,
    })
}

/// A setter: a composition of cfgcomp.rs, else one of the few left to the frame (`CfgTabApply`, `CfgTabSet`).
fn apply(p: *mut c_void, setter: i32) -> bool {
    use crate::cfgbody::EeWonCfgBody as B;
    use crate::cfgtab::*;
    let r = crate::cfgcomp::ee_won_cfg_comp_setter(Some(op), p, setter);
    if r >= 0 {
        return r != 0;
    }
    let (cx, config, cc) = with_frame(p, |a| (a.cx, a.config, a.cc));
    let key = |t: i32, n: i32| t << 8 | n;
    let body = |b: B, x: isize| cx.op(EeWonCcOp::Body, config as *mut c_void, b as isize, x, 0, 0).map(|_| ());
    let r: R<()> = match setter {
        // `HandleFitText()`
        s if s == key(EE_WON_CFG_T_BUTTON, 4) => body(B::FitText, 0),
        // the screen container's `ShowScreen(c[0], true)`
        s if s == key(EE_WON_CFG_T_SCREEN, 1) => {
            let (comp, c0) = with_frame(p, |a| (a.component(), a.c[0]));
            if let Some(at) = crate::compcfg::cfg_at() {
                // SAFETY: the configured screen container and its current-screen member
                unsafe {
                    crate::ctobj::ee_won_ct_show_screen(
                        comp as *mut c_void,
                        (comp as usize + at.cur_screen) as *mut *mut c_void,
                        c0 as *mut c_void,
                        true,
                    )
                };
            }
            Ok(())
        }
        // `SetDesiredSizeIfNecessary()`
        s if s == key(EE_WON_CFG_T_COMPONENT, 33) => {
            // SAFETY: the config's live Rust object
            unsafe { &*cc }.set_desired_size(&cx);
            Ok(())
        }
        // the WON skin's BUTTONCLICKSOUND: a sound read, the skin's click sound
        s if s == key(EE_WON_CFG_T_SKIN, 20) => {
            // SAFETY: the config's live Rust object
            unsafe { &*cc }.read_sound(&cx).map(|snd| {
                if let Some(sk) = crate::skinobj::global() {
                    sk.set_click_sound(snd);
                }
                release(snd as isize);
            })
        }
        // the font config's `SetFont(f[0])`
        s if s == key(EE_WON_CFG_T_FONT, 0) => {
            let f = with_frame(p, |a| a.f[0]);
            body(B::FontSet, f)
        }
        // the manager's `SetNamedFont(s[0], f[0])`
        s if s == key(EE_WON_CFG_T_FONT, 4) => {
            let (n, f) = with_frame(p, |a| (narrow(a.s[0]), a.f[0]));
            crate::gamewin::wm3(crate::wmobj::EeWonWmCall::SetNamedFont, n.as_ptr() as isize, n.len() as isize, f);
            Ok(())
        }
        _ => Ok(()),
    };
    match r {
        Ok(()) => true,
        Err(e) => with_frame(p, |a| a.fail(e)),
    }
}

/// The compositions' one-statement ops (`CfgTabOp`'s cases; the rest are cfggame.rs `tab_op`'s).
fn op(p: *mut c_void, o: T, x: isize, y: isize, z: isize, ok: &mut bool) -> isize {
    use crate::cfgkind::EeWonCfgKind as K;
    let (cx, config, cc) = with_frame(p, |a| (a.cx, a.config, a.cc));
    // SAFETY: the config's live Rust object
    let cfg = unsafe { &*cc };
    // SAFETY: the frame, after a call out
    let a = || unsafe { &mut *(p as *mut Frame) };
    let new_of = |k: K| cx.call(EeWonCcOp::NewOfKind, std::ptr::null_mut(), k as isize, 0, 0, 0);
    let bytes = |x: isize, y: isize| -> Vec<u8> {
        if y <= 0 {
            Vec::new()
        } else {
            // SAFETY: the composition's `y` bytes at `x`
            unsafe { std::slice::from_raw_parts(x as *const u8, y as usize) }.to_vec()
        }
    };
    // the frame config's parent's `AddChildToConfigMap(name, config)`
    let to_parent = |name: &[u32], child: isize| {
        let Some(at) = crate::compcfg::cfg_at() else { return };
        let parent = crate::compcfg::obj_of(member(config, at.parent));
        if !parent.is_null() {
            // SAFETY: the parent config's live Rust object
            unsafe { &*parent }.add_child(&cx, name, child as *mut c_void, false);
        }
    };
    let image_rust = |h: isize| member(h, crate::imgobj::EE_WON_IMAGE_RUST_AT) as *const crate::imgobj::EeWonImage;
    // `ImageCrop(i, x, 0, y, i->GetHeight())` in a box
    let crop = |i: isize| {
        if i == 0 {
            return boxed_adopt(0);
        }
        // SAFETY: the live raw image's Rust image
        let c = unsafe {
            let o = image_rust(i);
            let h = crate::imgobj::ee_won_image_get(o, crate::imgobj::EeWonImageField::Height) as u16 as isize;
            crate::imgobj::ee_won_image_call(o, crate::imgobj::EeWonImageCall::Crop, x, 0, y, h)
        };
        boxed_adopt(c)
    };
    let r: R<isize> = match o {
        // SAFETY: an `EeWonCfgArg` the composition passed
        T::Arg => Ok(arg(p, unsafe { std::mem::transmute::<i32, A>(x as i32) }, y as i32)),
        // kept; the composition stops itself
        T::Fail => {
            fail(p, x as *const u8, y as usize, z as i32);
            Ok(0)
        }
        T::SafeWonButton => {
            let c = a().c[0];
            let ok =
                crate::compmade::ee_won_comp_made_is(c as *const c_void, crate::compmade::EeWonMadeClass::WonButton);
            checked(c, ok, b"WONButton")
        }
        T::SafePart => {
            let c = a().c[0];
            let s = if c == 0 { 0 } else { crate::registry::handle_of::<crate::shell::EeWonShell>(c) };
            // SAFETY: the NUL-terminated name
            let name = unsafe { std::ffi::CStr::from_ptr(x as *const std::ffi::c_char) };
            let ok = crate::shell::ee_won_shell_skin_part(ee_won_core::handles::Handle::from_raw(s), name);
            checked(c, ok, name.to_bytes())
        }
        T::PointConfigNew => Ok(boxed(new_of(K::Component))),
        T::PointNew => Ok(boxed(crate::compmade::new_layout_point())),
        T::PointBind => {
            // SAFETY: the new config, its new point
            unsafe { crate::compcfg::ee_won_cfg_set_component(held(x) as *mut c_void, held(y) as *mut c_void) };
            Ok(0)
        }
        T::PointAddConfig => {
            let a = a();
            a.ns -= 1;
            let name = units(a.s[a.ns as usize]);
            cfg.add_child(&cx, &name, held(x) as *mut c_void, true);
            Ok(0)
        }
        T::PointFree | T::PointConfigFree | T::RawFree | T::StretchFree | T::FilterFree | T::ImageFree => {
            unbox(x);
            Ok(0)
        }
        T::RawStr => {
            // SAFETY: the composition's Vec<u8>
            unsafe { (*(y as *mut Vec<u8>)).extend_from_slice(&a().rs[x as usize]) };
            Ok(0)
        }
        T::StrNarrow => {
            let n = narrow(a().s[x as usize]);
            // SAFETY: as RawStr
            unsafe { (*(y as *mut Vec<u8>)).extend_from_slice(&n) };
            Ok(0)
        }
        T::RawFromStr => cfg.image_from_str(&cx, &bytes(x, y), true).map(|v| boxed_adopt(v as isize)),
        T::CropRaw => Ok(crop(a().raw)),
        T::CropFilter => Ok(crate::compcfg::cfg_at().map_or(0, |at| crop(member(config, at.raw_image)))),
        T::StretchNew => Ok(new_of(K::StretchImage)),
        T::StretchHold => Ok(boxed(x)),
        T::StretchToParent => {
            to_parent(&widen(&bytes(x, y)), z);
            Ok(0)
        }
        T::StretchToParentS0 => {
            to_parent(&units(a().s[0]), z);
            Ok(0)
        }
        T::FilterNew => Ok(boxed(new_of(K::ImageFilter))),
        T::FilterToParent => {
            to_parent(&widen(&bytes(x, y)), held(z));
            Ok(0)
        }
        T::FilterToParentS0 => {
            to_parent(&units(a().s[0]), held(z));
            Ok(0)
        }
        T::ReadComp => cfg.read_component(&cx).map(|c| c as isize),
        T::ReadImageHold => cfg.read_image(&cx, false).map(|v| boxed_adopt(v as isize)),
        // `fr = WONFrame(WONStretchOf(image))`: the stretch image's borders, a private duplicate of it
        T::FrameOfStretch => {
            let i = held(x);
            let o = image_rust(i);
            // SAFETY: the live stretch image's Rust image
            let (b, dup) = unsafe {
                use crate::imgobj::EeWonImageField as F;
                let g = |f: F| crate::imgobj::ee_won_image_get(o, f) as i32;
                (
                    [g(F::Left), g(F::Top), g(F::Right), g(F::Bottom)],
                    crate::imgobj::ee_won_image_call(o, crate::imgobj::EeWonImageCall::Duplicate, 0, 0, 0, 0),
                )
            };
            let f = &mut a().fr;
            (f.left, f.top, f.right, f.bottom) = (b[0], b[1], b[2], b[3]);
            adopt(&mut f.image, dup);
            Ok(0)
        }
        T::Comma => crate::compcfg::tab_comma(cc as *mut c_void).map(|()| 0),
        T::ReadInt => cfg.read_int(&cx).map(|v| v as isize),
        T::EndOfString => Ok(isize::from(crate::compcfg::tab_end(cc as *mut c_void))),
        _ => Ok(0),
    };
    match r {
        Ok(v) => v,
        Err(e) => {
            a().err = Some(e);
            *ok = false;
            0
        }
    }
}

/// `CfgKindV24(config, kind, key)` of the config whose Rust object is `o`: its kind's tables and its bases' walked
/// (cfgcomp.rs), MODIFY and MAPCOMPONENT through their handlers; 1 when a step held the key, 0 when none did, 3 for a
/// lobby control's kind (the lobby's reader).
pub(crate) fn v24(cx: &Cx, o: *mut c_void, kind: i32, key: &[u8]) -> R<i32> {
    use crate::cfgcomp::EeWonCfgKeyOp as Op;
    // SAFETY: a config kind the C++ passed
    let kind = unsafe { std::mem::transmute::<i32, crate::cfgkind::EeWonCfgKind>(kind) };
    if crate::cfgkind::class(kind).order == crate::cfgkind::Order::Lobby {
        return Ok(3);
    }
    // SAFETY: the config's live Rust object
    let cfg = unsafe { &*(o as *const EeWonCompCfg) };
    let held = crate::cfgcomp::v24_walk(kind, key, |op, table| match op {
        Op::RunTable => run(cx, o, table, key),
        Op::HandleModify => cfg.handle_modify(cx),
        Op::HandleMapComponent => cfg.handle_map_component(cx),
    })?;
    Ok(i32::from(held))
}

/// `ComponentConfig::RunTable(table, key)` of the config whose Rust object is `o`: true when the table holds the key
/// and it was handled, false for a key it does not hold; a read's, a setter's or a composition's failure.
fn run(cx: &Cx, o: *mut c_void, table: i32, key: &[u8]) -> R<bool> {
    let Some(prog) = crate::cfgtab::program(table, key) else { return Ok(false) };
    let cc = o as *mut EeWonCompCfg;
    // SAFETY: the shared empty text (each slot holds one reference)
    let empty = || unsafe {
        let e = crate::guistrobj::ee_won_gstr_empty();
        gstr_ref(e);
        e
    };
    let mut frame = Box::new(Frame {
        config: crate::compcfg::this_of(cc),
        i: [0; 12],
        ni: 0,
        s: [empty(), empty()],
        ns: 0,
        f: [0],
        nf: 0,
        m: [0],
        nm: 0,
        c: [0; 2],
        nc: 0,
        lay: 0,
        snd: 0,
        // `Background()`
        bg: Bg {
            rec: EeWonBackgroundRec {
                mColor: 0x8000_000d_u32 as i32,
                mBorderColor: -1,
                mUseOffsets: true,
                mStretchImage: false,
                mWantGrabBG: false,
            },
            image: 0,
            comp: 0,
        },
        // `SelectionColor()`
        sel: crate::guidraw::EeWonSelColor { background: 0x8000_0007, foreground: 0x8000_0008, mode: 2 },
        fr: crate::shell_won::EeWonFrameIn { left: 0, top: 0, right: 0, bottom: 0, image: 0 },
        cur: 0,
        raw: 0,
        rs: [Vec::new(), Vec::new()],
        nrs: 0,
        child: 0,
        cc,
        cx: *cx,
        err: None,
    });
    let p = &mut *frame as *mut Frame as *mut c_void;
    let host = EeWonCfgTabHost {
        ctx: p,
        read,
        comma: None,
        end: None,
        text,
        push,
        apply,
        fail,
        clear,
        peek,
        arg,
        cc: o,
        cc_frame: cx.frame(),
        put: Some(put),
    };
    let done = crate::cfgtab::run_host(table, prog, &host);
    let err = frame.err.take();
    drop(frame);
    if done {
        Ok(true)
    } else {
        Err(err.unwrap_or(CcErr::Host))
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        for t in self.s {
            // SAFETY: each slot's reference
            unsafe { gstr_release(t) };
        }
        for v in [
            self.f[0],
            self.m[0],
            self.lay,
            self.snd,
            self.bg.image,
            self.bg.comp,
            self.fr.image,
            self.cur,
            self.raw,
            self.child,
        ] {
            release(v);
        }
    }
}
