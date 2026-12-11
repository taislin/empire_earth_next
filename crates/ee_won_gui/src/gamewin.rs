//! The game's windows' Rust parts in one place (R6 WON GUI round 37).
//!
//! A C++ `Window` is three Rust objects: its window (winobj.rs), its platform window (platwin.rs) and its root
//! container's root (rootobj.rs, over the root's container and component). Each used to reach the others through the
//! C++ shell's host ops (the window's platform calls through `WinPlat`, the platform window's window state through
//! `Open`, `Style`, ..., the managers' through `WmWin` and `EeWonPlatWmOp`), which ran one forwarder each. The
//! game's `Window` constructor binds its parts here (`ee_won_win_bind`); the objects then call each other directly
//! and the C++ cases went. The drivers' worlds bind nothing: their windows still answer every op.
//!
//! The parts live as long as the C++ window: the destructor binds the window again without its platform window
//! when it frees that, and the entry goes with the Rust window (`ee_won_win_free`).

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CStr};
use std::sync::Mutex;

use crate::guihost::EeWonGuiOp as Op;
use crate::platwin::{EeWonPlatWinCall as P, EeWonPlatWinOp, PlatWinRef};
use crate::platwm::{EeWonPlatWmOp, PlatWmRef};
use crate::rootobj::RootRef;
use crate::winobj::{EeWonWinCall, EeWonWinCall as C, EeWonWinField as F, EeWonWinPlat, WinRef};
use crate::wmobj::{EeWonWmCall, EeWonWmField, EeWonWmWin, WmRef};

/// A game window's Rust parts.
#[derive(Clone)]
pub struct Parts {
    /// the Rust window
    pub win: WinRef,
    /// None once the destructor freed it
    pub plat: Option<PlatWinRef>,
    /// the root container (its `Component*`)
    pub root: isize,
    pub root_obj: RootRef,
}

#[derive(Clone)]
struct WinEntry {
    win: WinRef,
    plat: Option<PlatWinRef>,
    root: isize,
    root_obj: RootRef,
    offscreen: isize,
}

static WINDOWS: Mutex<BTreeMap<isize, WinEntry>> = Mutex::new(BTreeMap::new());

/// The parts of the game window `window` (a `Window*`), None for a driver's.
pub fn parts(window: isize) -> Option<Parts> {
    let w = WINDOWS.lock().ok()?.get(&window)?.clone();
    Some(Parts { win: w.win, plat: w.plat, root: w.root, root_obj: w.root_obj })
}

/// The game window `window`'s parts (`plat` None: freed).
pub(crate) fn ee_won_win_bind(
    window: *mut c_void,
    win: WinRef,
    plat: Option<PlatWinRef>,
    root: *mut c_void,
    root_obj: RootRef,
) {
    if let Ok(mut m) = WINDOWS.lock() {
        let offscreen = m.get(&(window as isize)).map_or(0, |w| w.offscreen);
        m.insert(window as isize, WinEntry { win, plat, root: root as isize, root_obj, offscreen });
    }
}

/// The game window `window`'s offscreen image (its handle, borrowed; 0 for none).
pub(crate) fn offscreen(window: isize) -> isize {
    WINDOWS.lock().ok().and_then(|m| m.get(&window).map(|w| w.offscreen)).unwrap_or(0)
}
/// The offscreen image replaced by `image` (its reference given to the window), the old one's given back.
fn set_offscreen(window: isize, image: isize) {
    let old =
        WINDOWS.lock().ok().and_then(|mut m| m.get_mut(&window).map(|w| std::mem::replace(&mut w.offscreen, image)));
    if let Some(o) = old.filter(|&o| o != 0) {
        rf(o, false);
    }
}
/// The image's Graphics (`GetGraphics()`; 0 without an image).
fn graphics_of(image: isize) -> isize {
    // SAFETY: a game image handle or 0
    unsafe { crate::imgobj::image_of(image) }.map_or(0, |i| i.graphics())
}
/// `CreateImage(w, h)`: a new offscreen image of that size (a handle with one reference; 0 without the image host).
pub(crate) fn new_image(w: isize, h: isize) -> isize {
    image_game_op(crate::imgobj::EeWonImageHost::CreateImage, 0, w, h).unwrap_or(0)
}

/// The game's image host's makings (WindowManager.cpp's `WONImageHost` cases until R6 WON round 52): a blank image
/// of `b` x `c` at the lobby surface's pixel scale (1 without a platform manager), and the default window's decode
/// of the file at `a` (none without a default window); each a handle with one reference. None in a driver's world.
pub(crate) fn image_game_op(op: crate::imgobj::EeWonImageHost, a: isize, b: isize, c: isize) -> Option<isize> {
    use crate::imgobj::EeWonImageHost as H;
    if !crate::compobj::is_real_game() {
        return None;
    }
    if op == H::Throw {
        let msg = ee_won_net::file::ee_won_file_status_text(a as i32);
        // SAFETY: static C string
        let bytes = unsafe { std::ffi::CStr::from_ptr(msg) }.to_bytes();
        ee_won_net::exc::raise_file(bytes);
        return Some(0);
    }
    if !matches!(op, H::CreateImage | H::Decode) {
        return None;
    }
    let host = IMAGE_HOST.read().ok().and_then(|g| *g)?;
    Some(match op {
        H::CreateImage => {
            let scale = manager().and_then(|m| m.1).map_or(1.0, |p| p.scale());
            let i = crate::imgobj::ee_won_image_new_native(host, b as i32, c as i32, scale);
            let h = crate::imgobj::ee_won_image_handle(i) as isize;
            rf(h, true);
            h
        }
        _ => {
            let window = wm_field(EeWonWmField::DefaultWindow).unwrap_or(0);
            if window == 0 {
                return Some(0);
            }
            // SAFETY: the live default window's display context member; `a` a NUL-terminated path
            let (ctx, len) = unsafe {
                (
                    *((window as usize + crate::records::EE_WON_WINDOW_CONTEXT_AT) as *const isize),
                    std::ffi::CStr::from_ptr(a as *const std::ffi::c_char).to_bytes().len(),
                )
            };
            wm3(EeWonWmCall::DecodeImage, ctx, a, len as isize)?
        }
    })
}

/// The test fixture's input event `ev` for the game window `window` and the handler (its `new MouseEvent` and
/// `new KeyEvent`); nothing for a window no game binds.
///
/// # Safety
/// `ev` points at a record.
pub unsafe fn ee_won_win_queue_input(
    window: *mut c_void,
    handler: EeWonWinCall,
    ev: *const crate::winobj::EeWonWinEvent,
) {
    if parts(window as isize).is_some() {
        // SAFETY: the contract
        queue_input(window as isize, handler, unsafe { *ev });
    }
}
/// `QueueEvent(new <input event>(..))` on the game window `window` (R6 WON GUI round 40: the event is Rust's,
/// wmobj.rs; Window::QueueEvent's window set, posted to the manager).
fn queue_input(window: isize, handler: C, ev: crate::winobj::EeWonWinEvent) -> Option<isize> {
    queue(window, crate::wmobj::new_input_event(window, handler, ev))
}
/// The Rust-made event `e` queued on the game window `window`.
fn queue(window: isize, e: isize) -> Option<isize> {
    // SAFETY: the new event (no one else holds it)
    unsafe { (*(e as *mut crate::wmobj::EeWonRustEvent)).rec.window = window };
    if wm(EeWonWmCall::PostEvent, e, 1).is_none() {
        // SAFETY: the event no one holds
        unsafe { crate::wmobj::free_rust_event(e as *mut c_void) };
        return None;
    }
    Some(0)
}
/// An input event's record: its type, place, modifiers, button, key and size (InputEvent's constructor).
#[allow(clippy::too_many_arguments)]
fn input(
    kind: i32,
    x: i32,
    y: i32,
    key_mod: i32,
    button: i32,
    key: i32,
    width: i32,
    height: i32,
) -> crate::winobj::EeWonWinEvent {
    crate::winobj::EeWonWinEvent { kind, x, y, key_mod, button, key, width, height }
}
/// DoPopupEvent's `Deliver`: `GetWindow()->OpenPopup(mParams)` (the parameters' parent the event's window, then the
/// manager's DoPopup).
pub(crate) fn deliver_popup(e: isize) -> Option<isize> {
    // SAFETY: a live Rust-made popup event (its handler's contract)
    let mut p = unsafe { (*(e as *const crate::wmobj::EeWonRustEvent)).popup };
    // SAFETY: as above
    p.parent = unsafe { (*(e as *const crate::wmobj::EeWonRustEvent)).rec.window };
    wm(EeWonWmCall::DoPopup, &p as *const crate::wmobj::EeWonWmPopup as isize, 0).map(z)
}
/// `c->GetRoot()->OpenPopup(p)` in the game (R6 WON GUI round 41): the parameters' parent the component's window,
/// then the manager's DoPopup.
pub fn open_popup(c: isize, mut p: crate::wmobj::EeWonWmPopup) -> Option<isize> {
    // SAFETY: the game's live component; the call re-enters through Component's entry
    p.parent = unsafe {
        crate::compobj::ee_won_comp_call(
            c as *mut c_void,
            crate::compobj::host(),
            crate::compobj::EeWonCompCall::Root,
            0,
            0,
            0,
        )
    };
    wm(EeWonWmCall::DoPopup, &p as *const crate::wmobj::EeWonWmPopup as isize, 0).map(z)
}
/// `GetRoot()->ClosePopup(c)` in the game: the manager's EndPopup (every window's manager is the default one).
pub fn end_popup(c: isize) -> Option<isize> {
    wm(EeWonWmCall::EndPopup, c, 0).map(z)
}
// QueueSubMenu's popup parameters (the list host's PopupParams local until R6 WON GUI round 40)
static SUBMENU: Mutex<crate::wmobj::EeWonWmPopup> = Mutex::new(crate::wmobj::EeWonWmPopup {
    parent: 0,
    popup: 0,
    input: 0,
    owner: 0,
    flags: 0,
    x: 0,
    y: 0,
    avoid: crate::guictl::EeWonRect4 { x: 0, y: 0, w: 0, h: 0 },
});

/// `InputEvent_SizeChange`, `InputEvent_MouseUp`, `InputEvent_MouseExit`, `InputEvent_WindowClose` (WONEventTypes.h).
const SIZE_CHANGE: i32 = 1;
const MOUSE_UP: i32 = 6;
const MOUSE_EXIT: i32 = 13;
const WINDOW_CLOSE: i32 = 14;

/// WinNewOffscreen: a new offscreen image of `w` x `h` with the old one drawn into it at 0, 0.
fn copy_offscreen(window: isize, w: isize, h: isize) -> isize {
    let image = new_image(w, h);
    let g = graphics_of(image) as *mut crate::gfxrun::EeWonGraphics;
    if !g.is_null() {
        let old = offscreen(window) as *const c_void;
        // SAFETY: the new image's live Graphics; the old image a live handle or NULL
        unsafe {
            crate::gfxrun::ee_won_graphics_call(g, crate::gfxobj::EeWonGfxCall::DrawImage, 0, 0, 0, 0, 0, 0, 0, old)
        };
    }
    set_offscreen(window, image);
    0
}

// the game's reference count calls (RefCount::AddRef / Release on any of its objects, ComponentLifetime.cpp)
static REF: std::sync::RwLock<Option<unsafe extern "C" fn(*mut c_void, i32)>> = std::sync::RwLock::new(None);

/// The game's reference function: `f(object, 1)` takes a reference to a `RefCount` object, `f(object, 0)` gives one
/// back (the object deleted with its last).
pub fn ee_won_gui_ref_register(f: Option<unsafe extern "C" fn(object: *mut c_void, hold: i32)>) {
    if let Ok(mut g) = REF.write() {
        *g = f;
    }
}

/// A reference taken (`hold`) or given back in the game (R6 WON GUI round 37: the hosts' Hold and Release cases,
/// one statement each, went); None in a driver's world, whose host answers.
pub(crate) fn rf(object: isize, hold: bool) -> Option<isize> {
    let f = REF.read().ok().and_then(|g| *g)?;
    // SAFETY: a live RefCount object (the op's contract)
    unsafe { f(object as *mut c_void, i32::from(hold)) };
    Some(0)
}

/// The window manager's host's reference ops (its own, its fonts', images' and events'), for guisplit.rs's game host.
pub(crate) fn wm_ref_op(manager: isize, op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    match op {
        Op::WmFontHold | Op::WmRawHold | Op::WmImageHold => rf(a, true),
        Op::WmFontRelease | Op::WmRawRelease | Op::WmImageRelease => rf(a, false),
        Op::WmSelfHold => rf(manager, true),
        Op::WmSelfRelease => rf(manager, false),
        Op::WmRef => rf(b, c != 0),
        Op::WmEvent if a == crate::wmobj::EeWonWmEvent::Hold as isize => rf(b, true),
        Op::WmEvent if a == crate::wmobj::EeWonWmEvent::Release as isize => rf(b, false),
        // GetNextEvent of a Rust-made manager (WindowManager.cpp's last host case until R6 WON round 54)
        Op::WmNextEvent if is_made_manager(manager) => {
            made::next_event(manager);
            Some(0)
        }
        _ if crate::compobj::is_real_game() => wm_game_op(manager, op, a, b, c),
        _ => None,
    }
}

/// The game manager's one-statement cases (WindowManager.cpp's host until R6 WON GUI round 48): the clock, the
/// platform manager's and the windows' calls.
fn wm_game_op(this: isize, op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    use crate::platwm::EeWonPlatWmCall as PM;
    let plat = || manager().and_then(|m| m.1);
    // the game window `a`'s Rust window (a handle-table object)
    let win = |c: C, x: isize, y: isize| Some(parts(a)?.win.call(c, x, y));
    let z = |_: isize| 0;
    Some(match op {
        // `WONTickCount()`
        Op::WmTick => ee_base::plat_core::time::PlatTimeMilliseconds64() as u32 as isize,
        // `&((WindowEventBase*)a)->mRec`
        Op::WmInputRec => a + crate::wmobj::EE_WON_WM_EVENT_REC_AT as isize,
        // SAFETY: the manager's live platform manager; `a` four ints
        Op::WmScreenRect => {
            unsafe { crate::platloop::ee_won_plat_wm_screen_rect(&plat()?, a as *mut i32) };
            0
        }
        Op::WmSignal => z(plat()?.call(PM::Signal, 0, 0)),
        // SAFETY: as above; `a`, `b` ints
        Op::WmScreenResGet => {
            unsafe { crate::platloop::ee_won_plat_wm_surface_size(&plat()?, a as *mut i32, b as *mut i32) };
            0
        }
        // (the display mode is the game's)
        Op::WmScreenResSet => 1,
        // `CreateNativeWindow()` (WindowManager.cpp until R6 WON round 52)
        Op::WmNativeWindowNew => new_window(),
        // `sHostFont = GetDefaultWindow()->GetFont(FontDescriptor("Tahoma", 0, 8))`, its read and its release
        // (WindowManager.cpp until R6 WON round 52)
        Op::WmFontKeep => {
            let w = wm_field(EeWonWmField::DefaultWindow)?;
            let f = window_font(w, b"Tahoma", 0, 8)?;
            if f != 0 {
                rf(f, true);
            }
            set_host_font(&WM_FONT, f);
            0
        }
        Op::WmHostFont => WM_FONT.with(|h| h.get()),
        Op::WmHostFontClear => set_host_font(&WM_FONT, 0),
        // the manager's decoder's picture of the file at `b` (`c` bytes) for context `a`, its raw picture of the
        // file at `a` (`b` bytes), each kept until read and cleared (WindowManager.cpp's `sHostImage` and
        // `sHostRaw` until R6 WON round 52); a decoder's FileReader status thrown by the image host
        Op::WmDecodeKeep => set_host_font(&WM_IMAGE, decode_run(this, DR::Decode, a, b, c, &mut [0; 2])?),
        Op::WmHostImage => WM_IMAGE.with(|h| h.get()),
        Op::WmHostImageClear => set_host_font(&WM_IMAGE, 0),
        Op::WmDecodeRawKeep => set_host_font(&WM_RAW, decode_run(this, DR::DecodeRaw, 0, a, b, &mut [0; 2])?),
        Op::WmHostRaw => WM_RAW.with(|h| h.get()),
        Op::WmHostRawClear => set_host_font(&WM_RAW, 0),
        // the picture's size kept (the original's `ImageAttributes` local), then a delay-load image of it
        Op::WmImageAttributes => {
            let mut wh = [0; 2];
            let r = decode_run(this, DR::Attributes, 0, a, b, &mut wh)?;
            WM_SIZE.with(|s| s.set(wh));
            r
        }
        Op::WmNewDelayImage => {
            let [w, h] = WM_SIZE.with(|s| s.get());
            // SAFETY: `a` holds `b` bytes (the op's contract); the new image, no handle yet
            unsafe {
                let i = crate::imgobj::ee_won_image_new_delay(image_host()?, a as *const u8, b as usize, w, h);
                crate::imgobj::ee_won_image_handle(i) as isize
            }
        }
        Op::WinSetOneComponent => z(win(C::SetField, F::OneComponent as isize, 1)?),
        Op::WinSetStyle => z(win(C::SetField, F::Style as isize, b)?),
        Op::WinSetParent => z(win(C::SetParent, b, 0)?),
        Op::WinCreate => {
            let p = parts(a)?.plat;
            z(p.map_or(0, |p| p.call(P::Create, b, 0, 0, 0)))
        }
        _ => return None,
    })
}

use crate::imgobj::EeWonImgDecoderRun as DR;
/// The game manager's decoder's run `r` (`MultiImageDecoder::Decode`, `DecodeRaw`, `GetImageAttributes`) over the
/// file at `p` (`n` bytes) for context `ctx`: its answer (a handle with one reference, or the attributes' found
/// flag with the size in `wh`); a FileReader status thrown by the image host, as the C++ decoder threw it.
fn decode_run(manager: isize, r: DR, ctx: isize, p: isize, n: isize, wh: &mut [i32; 2]) -> Option<isize> {
    // SAFETY: `p` holds `n` bytes (the ops' contract)
    let bytes = if p == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(p as *const u8, n as usize) } };
    let path = std::ffi::CString::new(bytes.split(|&b| b == 0).next().unwrap_or(&[])).ok()?;
    // SAFETY: the live manager's decoder member
    let d = &unsafe { &*(manager as *const MadeManager) }.decoder;
    let i = match d.run(r, ctx, &path, wh) {
        Ok(i) => i,
        Err(thrown) => {
            image_host()?(crate::imgobj::EeWonImageHost::Throw, thrown as isize, 0, 0, 0);
            0
        }
    };
    Some(i)
}

#[derive(Clone, Default)]
struct MgrEntry {
    me: isize,
    wm: Option<WmRef>,
    plat: Option<PlatWmRef>,
}

// the game's window manager (the default one): its C++ object, its Rust manager and its platform manager
static MANAGER: Mutex<MgrEntry> = Mutex::new(MgrEntry { me: 0, wm: None, plat: None });
// the game manager's GUI thread
static UI_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
thread_local! {
    // the window host's and the manager host's local font (a held `Font*`; their C++ SmartPtr statics until R6 WON
    // round 52)
    static WIN_FONT: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    static WM_FONT: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    // the manager host's decoded picture and raw picture (held) and the last attributes' size
    static WM_IMAGE: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    static WM_RAW: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    static WM_SIZE: std::cell::Cell<[i32; 2]> = const { std::cell::Cell::new([0; 2]) };
}
/// The local font replaced by `f` (already held), the old one given back.
fn set_host_font(cell: &'static std::thread::LocalKey<std::cell::Cell<isize>>, f: isize) -> isize {
    let old = cell.with(|h| h.replace(f));
    if old != 0 {
        rf(old, false);
    }
    0
}

/// The game window `window`'s `GetFont(FontDescriptor(face, style, size))` (unheld: its map holds it); None for a
/// driver's window.
pub(crate) fn window_font(window: isize, face: &[u8], style: i32, size: i32) -> Option<isize> {
    let p = parts(window)?;
    // SAFETY: the game's live window: its font map member
    let map = &unsafe { &*(window as *const MadeWindow) }.fonts;
    Some(p.win.get_font(map, 0, face, style, size))
}

/// `GetDefaultFontMod(style, size)` of the game's manager: the default window's font of the default font's face in
/// `style` and, when `size` is positive, `size` (else the default font's); 0 without a default window.
pub fn ee_won_wm_default_font_mod(style: i32, size: i32) -> *mut c_void {
    let font = wm(EeWonWmCall::GetDefaultFont, 0, 0).unwrap_or(0);
    let window = wm_field(EeWonWmField::DefaultWindow).unwrap_or(0);
    // SAFETY: the manager's live default font (a game font)
    let Some(f) = (unsafe { crate::platfont::made_font(font) }) else { return std::ptr::null_mut() };
    let size = if size > 0 { size } else { f.size };
    window_font(window, f.face(), style, size).unwrap_or(0) as *mut c_void
}

/// The kind of a Rust-made `Window` (R6 WON round 52: the game's `new Window`).
pub const EE_WON_RC_WINDOW: u32 = ee_won_net::rckind::EeWonRcKind::Window.raw();

/// A Rust-made `Window`: RefCount's head, then its members as the C++ view lays them out (`mRust`, `mWinObj`,
/// `mDisplayContext` held, `mManager`, `mRoot` held, `mFontMap`).
#[repr(C)]
struct MadeWindow {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    plat: Option<PlatWinRef>,
    win: Option<WinRef>,
    context: isize,
    manager: isize,
    root: isize,
    fonts: crate::fontmap::FontMapRef,
}
const _: () = assert!(
    std::mem::offset_of!(MadeWindow, context) == crate::records::EE_WON_WINDOW_CONTEXT_AT
        && std::mem::offset_of!(MadeWindow, manager) == crate::records::EE_WON_WINDOW_MANAGER_AT
);

/// `new Window` (`CreateNativeWindow`, 0x32a0e0): a closed window on the default manager with a new root container
/// and the title "Sierra App", its Rust parts bound. No reference yet.
pub(crate) fn new_window() -> isize {
    let w = Box::into_raw(Box::new(MadeWindow {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EE_WON_RC_WINDOW,
        plat: None,
        win: None,
        context: 0,
        manager: 0,
        root: 0,
        fonts: crate::fontmap::FontMapRef::new(),
    }));
    // SAFETY: the new window, owned here until its last reference
    let m = unsafe { &mut *w };
    let win = WinRef::new(w as *mut c_void, None);
    m.win = Some(win.clone());
    m.manager = MANAGER.lock().map_or(0, |g| g.me);
    m.root = crate::compmade::new_root(w as isize);
    rf(m.root, true);
    m.plat = Some(PlatWinRef::new(w as *mut c_void, crate::platwin::ee_won_plat_win_game_host));
    ee_won_win_bind(w as *mut c_void, win, m.plat.clone(), m.root as *mut c_void, root_obj_made(m.root));
    w as isize
}
/// A Rust-made root container's Rust root.
fn root_obj_made(root: isize) -> RootRef {
    RootRef::from_arc(crate::registry::lookup_arc::<crate::rootobj::EeWonRoot>(root).expect("live root"))
}

/// `CreateNativeWindow()` for the C++ (no reference yet).
pub fn ee_won_win_made_new() -> *mut c_void {
    new_window() as *mut c_void
}

/// `~Window` (0x32a020) at the last reference: the platform window destroyed and freed, the parts bound again
/// without it, then the members: the fonts given back, the root and the context released, the Rust window freed.
///
/// # Safety
/// `p` came from [`new_window`] and is not used again.
pub(crate) unsafe fn free_window(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let mut m = unsafe { Box::from_raw(p as *mut MadeWindow) };
    if let Some(plat) = m.plat.take() {
        plat.call(P::Destroy, 0, 0, 0, 0);
    }
    if let Some(win) = m.win.clone() {
        ee_won_win_bind(p, win, None, m.root as *mut c_void, root_obj_made(m.root));
    }
    m.fonts.release_all(None);
    for o in [m.root, m.context] {
        if o != 0 {
            rf(o, false);
        }
    }
    unbind(p as isize);
}

/// Whether `m` is a Rust-made manager (its RefCount's kind).
fn is_made_manager(m: isize) -> bool {
    // SAFETY: a live RefCount (the ops' contract): its kind word after the vtable and the count
    m != 0 && unsafe { *((m as usize + 12) as *const u32) } == EE_WON_RC_MANAGER
}

/// The kind of a Rust-made `WindowManager` (R6 WON round 54: the game's `new PlatWindowManager`).
pub const EE_WON_RC_MANAGER: u32 = ee_won_net::rckind::EeWonRcKind::WindowManager.raw();

/// A Rust-made `WindowManager`: RefCount's head, then its members as the C++ view lays them out (`mRust`,
/// `mEventForward`, `mWmObj`, `mColorScheme` held, `mImageDecoder`).
#[repr(C)]
struct MadeManager {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    plat: Option<PlatWmRef>,
    forward: crate::platloop::EeWonPlatForward,
    wm: Option<WmRef>,
    scheme: isize,
    decoder: crate::imgobj::ImgDecoderRef,
}
const _: () = assert!(std::mem::offset_of!(MadeManager, scheme) == crate::records::EE_WON_WM_SCHEME_AT);

// the game's image host (`WONImageHost`, registered by WindowManager.cpp) a new manager binds
static GAME_IMAGE_HOST: std::sync::RwLock<Option<crate::imgobj::EeWonImageHostFn>> = std::sync::RwLock::new(None);
// the default manager (`WindowManager::mDefaultWindowManager`, 0x566270: the last one made, never cleared)
static DEFAULT_MANAGER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// The game's image host, which a new manager binds (WindowManager.cpp registers it at start-up).
pub fn ee_won_wm_set_image_host(host: crate::imgobj::EeWonImageHostFn) {
    if let Ok(mut g) = GAME_IMAGE_HOST.write() {
        *g = Some(host);
    }
}

/// `WindowManager::GetDefaultWindowManager()`: the last manager made (NULL before one).
pub fn ee_won_wm_default() -> *mut c_void {
    DEFAULT_MANAGER.load(std::sync::atomic::Ordering::Acquire) as *mut c_void
}

pub(crate) fn game_image_host() -> crate::imgobj::EeWonImageHostFn {
    GAME_IMAGE_HOST.read().ok().and_then(|g| *g).expect("a window manager made before the game's image host")
}

// the platform's cursor calls (cursorobj.rs's platform cursors; WindowManager.cpp's kCursorFns until R6 WON round 54)
fn cursor_set_system(c: u32) {
    // SAFETY: a system cursor's index
    unsafe { crate::gamehost::plat::PlatCursorSetSystem(c) }
}
fn cursor_create(bgra: *const u32, w: i32, h: i32, x: i32, y: i32) -> *mut c_void {
    // SAFETY: the caller's pixels, w x h
    unsafe { crate::gamehost::plat::PlatCursorCreate(bgra, w, h, x, y) }
}
fn cursor_set(c: *mut c_void) {
    // SAFETY: a cursor PlatCursorCreate made (or NULL)
    unsafe { crate::gamehost::plat::PlatCursorSet(c) }
}
fn cursor_destroy(c: *mut c_void) {
    // SAFETY: as above
    unsafe { crate::gamehost::plat::PlatCursorDestroy(c) }
}
static CURSOR_FNS: crate::platcursor::EeWonPlatCursorFns = crate::platcursor::EeWonPlatCursorFns {
    set_system: cursor_set_system,
    create: cursor_create,
    set: cursor_set,
    destroy: cursor_destroy,
};

/// `new PlatWindowManager` (`WindowManager::WindowManager`, 0x32b660): the default manager, its tick, the standard
/// colours (InitColorScheme 0x32c230), the platform manager and the standard cursors (the WON hand from its bits, the
/// others the system's), an empty multi-decoder, no event forward. No reference yet. The original registered BMP and
/// WIM decoders here; the port reads PNG and JPEG pictures only (D9; the lobby's glue adds both).
pub fn new_manager() -> isize {
    let images = game_image_host();
    let m = Box::into_raw(Box::new(MadeManager {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EE_WON_RC_MANAGER,
        plat: None,
        forward: None,
        wm: None,
        scheme: 0,
        decoder: crate::imgobj::ImgDecoderRef::new(images),
    }));
    let me = m as *mut c_void;
    // SAFETY: the new manager, owned here until its last reference
    let s = unsafe { &mut *m };
    let wm = WmRef::new(me, Some(crate::guisplit::ee_won_gui_wm_game));
    s.wm = Some(wm.clone());
    DEFAULT_MANAGER.store(m as isize, std::sync::atomic::Ordering::Release);
    let tick = ee_base::plat_core::time::PlatTimeMilliseconds64() as u32 as isize;
    wm.call(EeWonWmCall::SetField, EeWonWmField::LastTimerTick as isize, tick, 0, 0);
    s.scheme = crate::gfxrun::ee_won_scheme_new() as isize;
    rf(s.scheme, true);
    // SAFETY: the new scheme's 17 colours (its record after RefCount's head)
    unsafe { crate::wmobj::ee_won_wm_standard_colors((s.scheme as usize + 16) as *mut u32) };
    s.plat = Some(PlatWmRef::new(me, None));
    // SAFETY: the new manager's own parts
    unsafe { ee_won_wm_bind(me, Some(wm), s.plat.clone(), images) };
    crate::cursorobj::ee_won_cursor_install_standard(Some(crate::cursorobj::ee_won_cursor_game_host), &CURSOR_FNS);
    m as isize
}

/// `~WindowManager` (0x32bff0) at the last reference: every window closed, the platform's windows unregistered, the
/// platform manager freed and the parts bound again without it, then the members in reverse order (the decoder, the
/// scheme, the Rust manager last).
///
/// # Safety
/// `p` came from [`new_manager`] and is not used again.
pub(crate) unsafe fn free_manager(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let mut m = unsafe { Box::from_raw(p as *mut MadeManager) };
    if let Some(wm) = &m.wm {
        wm.call(EeWonWmCall::CloseAllWindows, 0, 0, 0, 0);
    }
    if let Some(plat) = m.plat.take() {
        plat.call(crate::platwm::EeWonPlatWmCall::UnregisterAll, 0, 0);
    }
    // SAFETY: its own live parts
    unsafe {
        ee_won_wm_bind(p, m.wm.clone(), None, game_image_host());
    }
    if m.scheme != 0 {
        rf(m.scheme, false);
    }
    if let Some(wm) = m.wm.take() {
        wm.release_all();
    }
    unbind_manager(p as isize);
}

/// The manager's members the lobby's glue sets (its `RootNoPopupWindows`, `RootAddJpg`/`Png`,
/// `RootSetEventForward`, `RootCloseAll`: EELobbyGlueHost.cpp's until R6 WON round 54) and its event pass.
pub mod made {
    use super::*;
    fn of<'a>(m: isize) -> &'a mut MadeManager {
        // SAFETY: a live manager new_manager made (the callers' contract)
        unsafe { &mut *(m as *mut MadeManager) }
    }
    /// Its platform manager (`mRust`).
    pub fn plat(m: isize) -> Option<PlatWmRef> {
        of(m).plat.clone()
    }
    /// `SetPopupsInOwnWindow(own)`.
    pub fn set_popups_in_own_window(m: isize, own: bool) {
        if let Some(w) = of(m).wm.clone() {
            w.call(EeWonWmCall::SetField, EeWonWmField::OwnWindow as isize, own as isize, 0, 0);
        }
    }
    /// `JPGDecoder::Add(&mImageDecoder)` (its four extensions) or `PNGDecoder::Add(&mImageDecoder)`.
    pub fn add_decoder(m: isize, jpg: bool) {
        use crate::imgdec::EeWonImgKind as K;
        let d = &of(m).decoder;
        let exts: &[&[u8]] = if jpg { &[b"jpg", b"jpe", b"jpeg", b"pjpeg"] } else { &[b"png"] };
        for e in exts {
            d.add(if jpg { K::Jpg } else { K::Png }, e);
        }
    }
    /// `SetEventForward(f)`.
    pub fn set_event_forward(m: isize, f: crate::platloop::EeWonPlatForward) {
        of(m).forward = f;
    }
    /// The manager's [`WmRef`].
    pub fn wm_obj(m: isize) -> Option<WmRef> {
        if m == 0 {
            return None;
        }
        of(m).wm.clone()
    }
    /// One of the manager's methods (`EeWonWmCall`: `MessageLoop()`, `ExitMessageLoop()` ...).
    pub fn call(m: isize, c: EeWonWmCall, a: isize, b: isize) -> isize {
        wm_obj(m).map_or(0, |w| w.call(c, a, b, 0, 0))
    }
    /// `((Window*)w)->PlatformIsVisible()` of a game window (false without its platform window).
    pub fn window_visible(w: isize) -> bool {
        let Some(p) = parts(w).and_then(|p| p.plat) else { return false };
        p.call(P::IsVisible, 0, 0, 0, 0) != 0
    }
    /// `CloseAllWindows()`.
    pub fn close_all(m: isize) {
        if let Some(w) = wm_obj(m) {
            w.call(EeWonWmCall::CloseAllWindows, 0, 0, 0, 0);
        }
    }
    /// `GetNextEvent()`: one platform event, the queued events, the paint (platloop.rs), with the platform's wait,
    /// clock and sleep (`kLoopFns`, WindowManager.cpp's until R6 WON round 54).
    pub fn next_event(m: isize) {
        pass(m, u32::MAX);
    }

    /// One pass of the manager `m` over the events waiting now (no wait: the lobby driver's, from the game's pump):
    /// the events handled, the queued ones processed, the paint; then its ended dialogs and its driven loop's end.
    pub fn drive(m: isize) {
        pass(m, 0);
        if let Some(wm) = wm_obj(m) {
            wm.run_ended_dialogs();
            wm.run_ended_loop();
        }
    }

    fn pass(m: isize, max_wait: u32) {
        static LOOP_FNS: crate::platloop::EeWonPlatLoopFns = crate::platloop::EeWonPlatLoopFns {
            wait: crate::gamehost::plat::PlatWindowWaitEvent,
            now: ee_base::plat_core::time::PlatTimeMilliseconds64,
            sleep: ee_base::plat_core::time::PlatSleep,
        };
        let s = of(m);
        let (Some(plat), Some(wm)) = (s.plat.clone(), s.wm.clone()) else { return };
        // SAFETY: its live parts, the platform's calls
        unsafe { crate::platloop::ee_won_plat_wm_next_event(&plat, &LOOP_FNS, &wm, s.forward, max_wait) };
    }
}

// the game's image host (WONImageHost), which makes the windows' offscreen images
static IMAGE_HOST: std::sync::RwLock<Option<crate::imgobj::EeWonImageHostFn>> = std::sync::RwLock::new(None);

/// The game's window manager's Rust parts (`plat` NULL: freed, as the destructor does; `wm` NULL: gone) and the
/// game's image host.
///
/// # Safety
/// The parts are the manager's live objects until it binds them again.
pub(crate) unsafe fn ee_won_wm_bind(
    manager: *mut c_void,
    wm: Option<WmRef>,
    plat: Option<PlatWmRef>,
    images: crate::imgobj::EeWonImageHostFn,
) {
    let has_plat = plat.is_some();
    if let Ok(mut m) = MANAGER.lock() {
        *m = MgrEntry { me: manager as isize, wm, plat };
    }
    if has_plat {
        // the manager's thread (its constructor's: `WindowManager::mThreadId`)
        // SAFETY: no arguments
        UI_THREAD.store(crate::gamehost::plat::current_thread_id(), std::sync::atomic::Ordering::Relaxed);
    }
    if let Ok(mut g) = IMAGE_HOST.write() {
        *g = Some(images);
    }
}

// `Window::SetSkipDecodeImages` (the original's static byte) and the one blank picture a skipped decode shares
static SKIP_DECODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static BLANK_IMAGE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// `Window::SetSkipDecodeImages(skip)`: image decoding off or on for every window (WindowManager.cpp until R6 WON
/// round 52).
pub(crate) fn ee_won_win_set_skip_decode(skip: bool) {
    SKIP_DECODE.store(skip, std::sync::atomic::Ordering::Relaxed);
}

/// `Window::DecodeImage(path)` on the game window `window`: its manager's decode for its display context; while
/// decoding is off one shared blank 10 x 10 image (made black on first use). A handle with the caller's reference.
///
/// # Safety
/// `window` is the game's live window; `path` a C string.
pub unsafe fn ee_won_win_decode_image(window: *mut c_void, path: *const c_char) -> *mut c_void {
    use std::sync::atomic::Ordering::Relaxed;
    if SKIP_DECODE.load(Relaxed) {
        let mut i = BLANK_IMAGE.load(Relaxed);
        if i == 0 {
            i = new_image(10, 10);
            let g = graphics_of(i) as *mut crate::gfxrun::EeWonGraphics;
            if !g.is_null() {
                use crate::gfxobj::EeWonGfxCall as G;
                // SAFETY: the new image's own Graphics
                unsafe {
                    crate::gfxrun::ee_won_graphics_call(g, G::SetColor, 0, 0, 0, 0, 0, 0, 0, std::ptr::null());
                    crate::gfxrun::ee_won_graphics_call(g, G::FillRect, 0, 0, 20, 20, 0, 0, 0, std::ptr::null());
                }
            }
            BLANK_IMAGE.store(i, Relaxed);
        }
        if i != 0 {
            rf(i, true);
        }
        return i as *mut c_void;
    }
    // SAFETY: the contract: the live window's display context member and a C string
    let (ctx, n) = unsafe {
        (
            *((window as usize + crate::records::EE_WON_WINDOW_CONTEXT_AT) as *const isize),
            CStr::from_ptr(path).to_bytes().len(),
        )
    };
    wm3(EeWonWmCall::DecodeImage, ctx, path as isize, n as isize).unwrap_or(0) as *mut c_void
}

/// `Window::DecodeImageRaw(path)`: the manager's raw decode; while decoding is off a blank 10 x 10 raw image. A
/// handle with the caller's reference.
///
/// # Safety
/// `path` is a C string.
pub(crate) unsafe fn ee_won_win_decode_raw(path: *const c_char) -> *mut c_void {
    if SKIP_DECODE.load(std::sync::atomic::Ordering::Relaxed) {
        let Some(host) = image_host() else { return std::ptr::null_mut() };
        let h = crate::imgobj::ee_won_image_handle(crate::imgobj::ee_won_image_new_raw8(host, 10, 10));
        rf(h as isize, true);
        return h;
    }
    // SAFETY: a C string (the contract)
    let n = unsafe { CStr::from_ptr(path) }.to_bytes().len();
    wm(EeWonWmCall::DecodeImageRaw, path as isize, n as isize).unwrap_or(0) as *mut c_void
}

/// The default window manager's colour scheme (`mColorScheme.get()`), None before a manager bound itself.
pub(crate) fn default_scheme() -> Option<isize> {
    let m = MANAGER.lock().ok()?.me;
    // SAFETY: the bound manager's live member
    (m != 0).then(|| unsafe { *((m as usize + crate::records::EE_WON_WM_SCHEME_AT) as *const isize) })
}

/// The game's image host (`WONImageHost`), None before the manager bound it.
pub(crate) fn image_host() -> Option<crate::imgobj::EeWonImageHostFn> {
    IMAGE_HOST.read().ok().and_then(|g| *g)
}

/// The manager's entry gone (its Rust manager freed).
pub(crate) fn unbind_manager(me: isize) {
    if let Ok(mut m) = MANAGER.lock() {
        if m.me == me {
            *m = MgrEntry::default();
        }
    }
}
fn manager() -> Option<(WmRef, Option<PlatWmRef>)> {
    let m = MANAGER.lock().ok()?.clone();
    Some((m.wm?, m.plat))
}
/// The platform manager a bound window `window` calls (`GetPlatManager`; None once freed), None for a driver's window.
pub(crate) fn plat_manager_of(window: isize) -> Option<Option<PlatWmRef>> {
    parts(window)?;
    Some(manager().and_then(|m| m.1))
}
/// `LobbyCompletionBase::Complete` (WONLobbyPrv.cpp's until R6 WON round 52): `call` at once on the window thread
/// (the manager's), else posted there as a call event with the loop signalled; dropped without a manager.
pub fn run_on_window_thread(call: Box<dyn FnOnce() + Send>) {
    // SAFETY: no arguments
    let me = crate::gamehost::plat::current_thread_id();
    if me == UI_THREAD.load(std::sync::atomic::Ordering::Relaxed) {
        call();
        return;
    }
    if manager().is_some() {
        let e = crate::wmobj::new_call_event(call);
        wm(EeWonWmCall::PostEvent, e, 1);
    }
}
/// `manager->PostEvent(e, true)` on the game's one manager (dropped without one).
pub fn post_event(e: isize) {
    wm(EeWonWmCall::PostEvent, e, 1);
}
pub(crate) fn wm(c: EeWonWmCall, a: isize, b: isize) -> Option<isize> {
    let (w, _) = manager()?;
    Some(w.call(c, a, b, 0, 0))
}
/// The game's default font (`Component::GetDefaultFont()` under the game's one manager; no reference added), 0
/// without a manager.
pub fn default_font() -> isize {
    wm(EeWonWmCall::GetDefaultFont, 0, 0).unwrap_or(0)
}
/// The manager's call with three arguments.
pub(crate) fn wm3(c: EeWonWmCall, a: isize, b: isize, cc: isize) -> Option<isize> {
    let (w, _) = manager()?;
    Some(w.call(c, a, b, cc, 0))
}
pub(crate) fn wm_field(f: EeWonWmField) -> Option<isize> {
    wm(EeWonWmCall::GetField, f as isize, 0)
}

/// Whether the game's window manager has a modal dialog up (`GetField(ModalComponent)`); false without a manager.
pub fn modal_open() -> bool {
    wm_field(EeWonWmField::ModalComponent).is_some_and(|component| component != 0)
}

/// `DoDialog(window, component)` of the game's window manager without its message loop
/// ([`crate::wmobj::EeWonWm::begin_dialog`]): `on_end` runs with the result once the dialog has ended. Without a
/// manager nothing is shown and `on_end` comes back (`DoDialog` there was 0).
pub fn begin_dialog(
    window: isize,
    component: isize,
    on_end: crate::wmobj::DialogEnd,
) -> Result<(), crate::wmobj::DialogEnd> {
    match made::wm_obj(ee_won_wm_default() as isize) {
        Some(wm) => {
            wm.begin_dialog(window, component, on_end);
            Ok(())
        }
        None => Err(on_end),
    }
}

/// `MessageLoop()` of the game's window manager without its loop ([`crate::wmobj::EeWonWm::begin_loop`]): the
/// game's pump drives it ([`drive`]) and `on_end` runs with the result once it is exited. Without a manager or its
/// windows `on_end` comes back.
pub fn begin_loop(on_end: crate::wmobj::DialogEnd) -> Result<(), crate::wmobj::DialogEnd> {
    match made::wm_obj(ee_won_wm_default() as isize) {
        Some(wm) => wm.begin_loop(on_end),
        None => Err(on_end),
    }
}

/// `ExitMessageLoop()` of the game's window manager (its driven loop's end, at the next pass).
pub fn exit_loop() {
    if let Some(wm) = made::wm_obj(ee_won_wm_default() as isize) {
        wm.exit_message_loop();
    }
}

/// The game's window manager is driven from the game's pump (a loop begun and not yet over).
pub fn driving() -> bool {
    made::wm_obj(ee_won_wm_default() as isize).is_some_and(|wm| wm.driving())
}

/// One driven pass of the game's window manager ([`made::drive`]).
pub fn drive() {
    made::drive(ee_won_wm_default() as isize);
}

/// The game's window manager's ended dialogs run ([`crate::wmobj::EeWonWm::run_ended_dialogs`]).
pub fn run_ended_dialogs() {
    if let Some(wm) = made::wm_obj(ee_won_wm_default() as isize) {
        wm.run_ended_dialogs();
    }
}

/// The window's entry gone (its Rust window freed).
pub(crate) fn unbind(window: isize) {
    let old = WINDOWS.lock().ok().and_then(|mut m| m.remove(&window));
    if let Some(o) = old.map(|w| w.offscreen).filter(|&o| o != 0) {
        rf(o, false);
    }
}

fn plat(p: &Parts, c: P, a: isize, b: isize, cc: isize, d: isize) -> isize {
    p.plat.as_ref().map_or(0, |pw| pw.call(c, a, b, cc, d))
}
/// `((Window*)window)->GetRect(r, client)` of the game's window: its platform rectangle (zeros for no window).
pub fn window_rect(window: isize, client: bool) -> crate::guictl::EeWonRect4 {
    let mut r = crate::guictl::EeWonRect4::default();
    if let Some(me) = parts(window) {
        plat(&me, P::GetRect, &mut r as *mut crate::guictl::EeWonRect4 as isize, isize::from(client), 0, 0);
    }
    r
}

/// `((Window*)window)->SetPosSize(x, y, w, h)` of the game's window.
pub fn window_set_pos_size(window: isize, r: crate::guictl::EeWonRect4) {
    if let Some(me) = parts(window) {
        plat(&me, P::SetPosSize, r.x as isize, r.y as isize, r.w as isize, r.h as isize);
    }
}

fn win(p: &Parts, c: C, a: isize, b: isize) -> isize {
    // the window's Rust window is a handle-table object: looked up, never dereferenced
    p.win.call(c, a, b)
}
pub(crate) fn field(p: &Parts, f: F) -> isize {
    win(p, C::GetField, f as isize, 0)
}
/// a void call's answer (the C++ case's `return 0`)
fn z(_: isize) -> isize {
    0
}
fn on(x: isize) -> isize {
    isize::from(x != 0)
}
fn comp(p: &Parts, k: crate::compobj::EeWonCompCall, a: isize, b: isize) -> isize {
    // SAFETY: the window's live root container; the call re-enters through Component's entry
    unsafe { crate::compobj::ee_won_comp_call(p.root as *mut c_void, crate::compobj::host(), k, a, b, 0) }
}

/// The window `window`'s own op `op` (winobj.rs's calls out) when the game binds it: its platform window's, another
/// window's.
pub(crate) fn win_op(window: isize, op: Op, a: isize, b: isize, c: isize, d: isize) -> Option<isize> {
    match op {
        Op::WinAddToManager => return wm(EeWonWmCall::AddWindow, window, 0).map(z),
        Op::WinScreenRect => {
            let (_, p) = manager()?;
            let p = p?;
            // SAFETY: the manager's live platform manager; `a` the rectangle (the op's contract)
            unsafe { crate::platloop::ee_won_plat_wm_screen_rect(&p, a as *mut i32) };
            return Some(0);
        }
        // (no window has an icon, and the manager has no default one)
        Op::WinHasIcon | Op::WinIconDefault => return parts(window).map(|_| 0),
        Op::WinFontHold => return rf(a, true),
        // `sWinHostFont = PlatformGetFont(descriptor)` (WindowManager.cpp until R6 WON round 52): a Rust-made font of
        // the face `b` (`c` bytes) and the style and size packed in `d`, held as the host's local
        Op::WinPlatformFont => {
            parts(window)?;
            // SAFETY: the op's face
            let face = unsafe { std::slice::from_raw_parts(b as *const u8, c as usize) };
            let f = crate::platfont::new_font(face, d as i32, (d as i64 >> 32) as i32);
            rf(f, true);
            set_host_font(&WIN_FONT, f);
            return Some(0);
        }
        Op::WinHostFont => return parts(window).map(|_| WIN_FONT.with(|h| h.get())),
        Op::WinHostFontClear => {
            parts(window)?;
            set_host_font(&WIN_FONT, 0);
            return Some(0);
        }
        Op::WinChildSet => return parts(a).map(|p| z(win(&p, C::ChildSet, window, b))),
        Op::WinNewOffscreen => return parts(window).map(|_| copy_offscreen(window, a, b)),
        Op::WinQueueClose => {
            parts(window)?;
            return queue_input(window, C::HandleInputEvent, input(WINDOW_CLOSE, 0, 0, 0, 0, 0, 0, 0));
        }
        // WindowManager.cpp's window host until R6 WON GUI round 48: `WONTickCount()`, no allow-close function, the
        // standard arrow, a cursor's platform cursor
        Op::WinTick => {
            return parts(window).map(|_| ee_base::plat_core::time::PlatTimeMilliseconds64() as u32 as isize)
        }
        Op::WinAllowClose => return parts(window).map(|_| 1),
        Op::WinStdArrow => return parts(window).map(|_| crate::cursorobj::ee_won_cursor_standard(0)),
        Op::WinCursorNative => {
            parts(window)?;
            return Some(crate::cursorobj::handle_native(a));
        }
        _ => {}
    }
    if !matches!(op, Op::WinPlat | Op::WinSetPosSize | Op::WinGetRect | Op::WinIsVisible | Op::WinCanClose) {
        return None;
    }
    let me = parts(window)?;
    Some(match op {
        Op::WinPlat => {
            use EeWonWinPlat as W;
            let (call, arg) = match a {
                x if x == W::SetTitle as isize => (P::SetTitle, 0),
                x if x == W::SetCursor as isize => (P::SetCursor, b),
                x if x == W::ShowNativeCursor as isize => (P::ShowNativeCursor, on(b)),
                x if x == W::Show as isize => (P::Show, on(b)),
                x if x == W::Minimize as isize => (P::Minimize, on(b)),
                x if x == W::SetFocus as isize => (P::SetFocus, 0),
                _ => return Some(0), // SetIcon: window icons have no place on the lobby surface
            };
            z(plat(&me, call, arg, 0, 0, 0))
        }
        Op::WinSetPosSize => z(plat(&me, P::SetPosSize, a, b, c, d)),
        // another window's (`a`)
        Op::WinGetRect => z(plat(&parts(a)?, P::GetRect, b, on(c), 0, 0)),
        Op::WinIsVisible => on(plat(&parts(a)?, P::IsVisible, 0, 0, 0, 0)),
        _ => on(win(&parts(a)?, C::CanClose, 0, 0)),
    })
}

/// The platform window's op on its window `window` (platwin.rs's calls out) when the game binds it.
pub(crate) fn plat_win_op(window: isize, op: EeWonPlatWinOp, a: isize, b: isize, c: isize, d: isize) -> Option<isize> {
    use crate::compobj::EeWonCompCall as K;
    use EeWonPlatWinOp as O;
    if let Some(me) = parts(window) {
        // the window's manager (the default one, while its platform part lives: GetPlatManager)
        let plat_wm = manager().and_then(|m| m.1);
        use crate::gamehost::plat;
        match op {
            // WindowManager.cpp's PlatWinHost until R6 WON GUI round 48: the Rust window's creation (the root's
            // size `c`, `d`), a cursor's application, the platform's cursor and minimize
            O::WindowCreate => {
                me.win.create(c as i32, d as i32);
                return Some(0);
            }
            // `mDisplayContext = new DisplayContext(NULL)` (held by the member; R6 WON GUI round 49: Rust-made, the
            // C++ host gone)
            O::NewContext => {
                let slot = (window as usize + crate::records::EE_WON_WINDOW_CONTEXT_AT) as *mut isize;
                let c = crate::imgobj::new_context(std::ptr::null_mut(), 1.0, 0);
                // SAFETY: the game's live window's SmartPtr member
                unsafe { crate::gamefwd::set_font(slot, c) };
                return Some(0);
            }
            O::ApplyCursor => {
                crate::cursorobj::handle_apply(a, plat::PlatCursorShow);
                return Some(0);
            }
            // SAFETY: an int
            O::CursorShow => {
                unsafe { plat::PlatCursorShow(a as i32) };
                return Some(0);
            }
            // SAFETY: `a` the live platform window
            O::PlatMinimize => {
                unsafe { plat::PlatWindowMinimize(a as *mut _) };
                return Some(0);
            }
            O::HasWm => return Some(isize::from(plat_wm.is_some())),
            O::Mouse => {
                let (mx, my, have) = plat_wm.as_ref().map_or((0, 0, false), |m| m.mouse());
                // SAFETY: `a` holds the mouse's two ints (the op's contract)
                unsafe {
                    *(a as *mut i32) = mx;
                    *(a as *mut i32).add(1) = my;
                }
                return Some(isize::from(have));
            }
            O::PopupWindow => return wm(EeWonWmCall::PopupWindow, 0, 0),
            O::PopupFlags => return wm_field(EeWonWmField::PopupFlags),
            // the input events are Rust's (R6 WON GUI round 40)
            O::QueueSize => {
                let (x, y, w, h) = (a as i32, b as i32, c as i32, d as i32);
                return queue_input(window, C::HandleInputEvent, input(SIZE_CHANGE, x, y, 0, 0, 0, w, h));
            }
            O::QueueExit => return queue_input(window, C::HandleInputEvent, input(MOUSE_EXIT, 0, 0, 0, 0, 0, 0, 0)),
            O::QueueMouse => {
                // SAFETY: `a` the five ints (the op's contract)
                let p = unsafe { *(a as *const [i32; 5]) };
                return queue_input(window, C::HandleMouseEvent, input(p[0], p[1], p[2], p[3], p[4], 0, 0, 0));
            }
            // the offscreen image is Rust's (R6 WON GUI round 40)
            O::OffscreenOfRoot | O::Offscreen | O::CopyOffscreen | O::Paint | O::RootPaint => {
                let me = parts(window)?;
                let image = offscreen(window);
                return Some(match op {
                    O::OffscreenOfRoot => {
                        let r = crate::compmem::bounds(me.root);
                        set_offscreen(window, new_image(r.width as isize, r.height as isize));
                        0
                    }
                    // SAFETY: the window's live image handle or 0
                    O::Offscreen => unsafe { crate::imgobj::image_of(image) }.map_or(0, |i| i as *const _ as isize),
                    O::CopyOffscreen => copy_offscreen(window, a, b),
                    O::Paint => z(comp(&me, K::PrePaint, graphics_of(image), 0)),
                    _ => z(comp(&me, K::Paint, graphics_of(image), 0)),
                });
            }
            _ => {}
        }
    }
    if !matches!(
        op,
        O::Fills
            | O::Frame
            | O::Popup
            | O::Open
            | O::Style
            | O::Center
            | O::Showing
            | O::Show
            | O::InvalidateRoot
            | O::MouseIn
            | O::RootContains
            | O::ParentPlat
            | O::WindowClose
            | O::WindowTimer
            | O::RootInvalid
            | O::RootInvalidate
    ) {
        return None;
    }
    let me = parts(window)?;
    Some(match op {
        O::Fills => isize::from(field(&me, F::Parent) == 0),
        O::Frame => isize::from(field(&me, F::Parent) != 0 && field(&me, F::Style) & 0x20 == 0),
        O::Popup => on(field(&me, F::IsPopup)),
        O::Open => isize::from(field(&me, F::State) == crate::winobj::EE_WON_WIN_OPEN as isize),
        O::Style => field(&me, F::Style),
        O::Center => z(win(&me, C::Center, on(a), 0)),
        O::Showing => z(win(&me, C::SetField, F::IsShowing as isize, on(a))),
        O::Show => z(plat(&me, P::Show, on(a), 0, 0, 0)),
        O::InvalidateRoot => z(win(&me, C::InvalidateRoot, 0, 0)),
        O::MouseIn => on(field(&me, F::InClient)),
        O::RootContains => on(comp(&me, K::Contains, a, b)),
        O::ParentPlat => parts(field(&me, F::Parent)).and_then(|p| p.plat).map_or(0, |p| p.id() as isize),
        O::WindowClose => z(win(&me, C::PlatformClose, 0, 0)),
        O::WindowTimer => z(win(&me, C::TimerEvent, a as u32 as isize, 0)),
        O::RootInvalid => isize::from(crate::compmem::get(me.root).invalid != 0),
        _ => z(comp(&me, K::Invalidate, 0, 0)),
    })
}

/// The manager's call on the window `window` (wmobj.rs's `WmWin`) when the game binds it.
pub(crate) fn wm_win_op(call: EeWonWmWin, window: isize, c: isize, d: isize) -> Option<isize> {
    use crate::compobj::EeWonCompCall as K;
    use crate::ctobj::{ct_call, EeWonCtCall as T};
    use crate::rootobj::EeWonRootCall as R;
    use EeWonWmWin as W;
    match call {
        W::Hold => return rf(window, true),
        W::Release => return rf(window, false),
        W::HandleMouse | W::HandleKey | W::HandleInput | W::CloseEvent => return None,
        _ => {}
    }
    let me = parts(window)?;
    Some(match call {
        W::SetFocus => z(plat(&me, P::SetFocus, 0, 0, 0, 0)),
        W::SetCapture => z(plat(&me, P::SetCapture, on(c), 0, 0, 0)),
        W::GetRect => z(plat(&me, P::GetRect, c, on(d), 0, 0)),
        W::IsPopup => on(field(&me, F::IsPopup)),
        W::SetIsPopup => z(win(&me, C::SetField, F::IsPopup as isize, on(c))),
        W::Show => z(win(&me, C::Show, on(c), 0)),
        W::Close => z(win(&me, C::Close, 0, 0)),
        W::SetPosSize => {
            // SAFETY: `c` is the rectangle (the call's contract)
            let r = unsafe { *(c as *const crate::guictl::EeWonRect4) };
            z(plat(&me, P::SetPosSize, r.x as isize, r.y as isize, r.w as isize, r.h as isize))
        }
        W::Parent => field(&me, F::Parent),
        W::AddComponent => z(win(&me, C::AddComponent, c, 0)),
        W::SetModal => z(win(&me, C::SetModal, on(c), 0)),
        W::IsMouseDown => on(win(&me, C::IsMouseDown, c, 0)),
        W::MouseX => field(&me, F::MouseX),
        W::MouseY => field(&me, F::MouseY),
        W::Root => me.root,
        W::RootLostFocus => z(comp(&me, K::LostFocus, 0, 0)),
        W::RootGotFocus => z(comp(&me, K::GotFocus, 0, 0)),
        W::RootRemoveAll => z(ct_call(crate::compmem::get(me.root).ct, T::RemoveAllChildren, 0, 0, 0)),
        W::RootRemoveChild => z(me.root_obj.call(R::RemoveChild, c, 0, 0)),
        W::State => field(&me, F::State),
        W::IsVisible => on(plat(&me, P::IsVisible, 0, 0, 0, 0)),
        W::MinimizeOnRestore => on(field(&me, F::MinimizeOnRestore)),
        W::Minimize => z(win(&me, C::Minimize, on(c), 0)),
        W::InClient => on(field(&me, F::InClient)),
        W::PlatformClose => z(plat(&me, P::Close, 0, 0, 0, 0)),
        W::TimerEvent => z(plat(&me, P::Timer, c as u32 as isize, 0, 0, 0)),
        W::IdleUpdate => z(win(&me, C::IdleUpdate, 0, 0)),
        _ => return None,
    })
}

/// A game grabber's debug window and root rectangle (BackgroundGrabber.cpp's host until R6 WON round 52): `image`
/// the grabber's background image, `slot` its debug window member, `comp` the component.
///
/// # Safety
/// `slot` is a live game grabber's debug window member.
pub(crate) unsafe fn grab_debug_op(
    w: crate::grabobj::EeWonGrab,
    image: isize,
    slot: *mut isize,
    comp_: isize,
    c: isize,
    d: isize,
) -> Option<isize> {
    use crate::compobj::EeWonCompCall as K;
    use crate::ctobj::{ct_call, EeWonCtCall as T};
    use crate::grabobj::EeWonGrab as G;
    // `comp->GetRoot()`: its window
    let root = || {
        // SAFETY: the game's live component; the call re-enters through Component's entry
        unsafe { crate::compobj::ee_won_comp_call(comp_ as *mut c_void, crate::compobj::host(), K::Root, 0, 0, 0) }
    };
    // SAFETY: the contract
    let dw = unsafe { *slot };
    Some(match w {
        G::DebugExists => on(dw),
        // `mDebugWindow = CreateNativeWindow()`
        G::DebugNew => {
            let n = crate::guisplit::new_native_window();
            if n != 0 {
                rf(n, true);
            }
            // SAFETY: the contract
            let old = unsafe { std::mem::replace(&mut *slot, n) };
            if old != 0 {
                rf(old, false);
            }
            0
        }
        G::DebugParent => z(win(&parts(dw)?, C::SetParent, root(), 0)),
        G::DebugStyle => z(win(&parts(dw)?, C::SetField, F::Style as isize, 0x40)),
        G::DebugCreateAt => {
            let r = [0i32, 0, c as i32, d as i32];
            z(plat(&parts(dw)?, P::Create, r.as_ptr() as isize, 0, 0, 0))
        }
        G::DebugRemoveAll => {
            let me = parts(dw)?;
            // SAFETY: the root's live container
            z(ct_call(crate::compmem::get(me.root).ct, T::RemoveAllChildren, 0, 0, 0))
        }
        // `mDebugWindow->AddComponent(new ImageComponent(mBGImage))`
        G::DebugAddImage => {
            let i = crate::compmade::ee_won_image_comp_new(image as *mut c_void, false) as isize;
            z(win(&parts(dw)?, C::AddComponent, i, 0))
        }
        G::ScreenRect => z(plat(&parts(root())?, P::GetRect, c, 0, 0, 0)),
        G::DebugPos => z(plat(&parts(dw)?, P::SetPosSize, c, d, -1, -1)),
        G::DebugInvalidate => z(comp(&parts(dw)?, K::Invalidate, 0, 0)),
        _ => return None,
    })
}

/// The platform manager's op on the window `window` (platwm.rs's calls out) when the game binds it.
pub(crate) fn plat_wm_op(op: EeWonPlatWmOp, window: isize, b: isize, c: isize, d: isize) -> Option<isize> {
    use crate::gamehost::plat;
    use EeWonPlatWmOp as O;
    match op {
        O::NotModal => return parts(window).and_then(|_| wm(EeWonWmCall::NotModalWindow, window, 0)),
        // WindowManager.cpp's PlatWmHost until R6 WON GUI round 48 (the manager's thread, `w->ClosePopup(NULL)`, the
        // platform's calls)
        O::IsUiThread if manager().is_some() => {
            // SAFETY: no arguments
            let me = plat::current_thread_id();
            return Some(isize::from(me == UI_THREAD.load(std::sync::atomic::Ordering::Relaxed)));
        }
        O::ClosePopup => return parts(window).and_then(|_| wm(EeWonWmCall::EndPopup, 0, 0)).map(z),
        O::Modifiers if manager().is_some() => return Some(plat::PlatModifiers() as isize),
        // SAFETY: `window` the live platform window, `b` two ints (the op's contract)
        O::ClientSize if manager().is_some() => {
            unsafe { plat::PlatWindowGetClientSize(window as *mut _, b as *mut i32, (b as *mut i32).add(1)) };
            return Some(0);
        }
        // SAFETY: as above
        O::Minimize if manager().is_some() => {
            unsafe { plat::PlatWindowMinimize(window as *mut _) };
            return Some(0);
        }
        // SAFETY: no arguments
        O::Wake if manager().is_some() => {
            unsafe { plat::PlatWindowWake() };
            return Some(0);
        }
        O::Hold => return rf(window, true),
        O::Release => return rf(window, false),
        // the input and key events (R6 WON GUI round 40: Rust's)
        O::QueueInput | O::QueueKey => {
            parts(window)?;
            let (t, k, m) = (b as i32, c as i32, d as i32);
            return if op == O::QueueKey {
                queue_input(window, C::HandleKeyEvent, input(t, 0, 0, m, 0, k, 0, 0))
            } else {
                queue_input(window, C::HandleInputEvent, input(t, 0, 0, 0, 0, 0, 0, 0))
            };
        }
        O::Offscreen => {
            // SAFETY: the window's live image handle or 0
            return parts(window).map(|_| unsafe { crate::imgobj::image_of(offscreen(window)) }.map_or(0, surface_of));
        }
        _ => {}
    }
    if !matches!(
        op,
        O::Info
            | O::SetRegistered
            | O::FollowSurface
            | O::FollowPixelScale
            | O::QueueMouse
            | O::Parent
            | O::Close
            | O::SetFocus
            | O::SetPosSize
            | O::Paint
            | O::Title
    ) {
        return None;
    }
    let me = parts(window)?;
    Some(match op {
        O::Info => z(plat(&me, P::Info, b, 0, 0, 0)),
        O::SetRegistered => z(plat(&me, P::SetRegistered, on(b), 0, 0, 0)),
        O::FollowSurface => z(plat(&me, P::FollowSurface, 0, 0, 0, 0)),
        O::FollowPixelScale => z(plat(&me, P::FollowPixelScale, b, 0, 0, 0)),
        O::QueueMouse => z(plat(&me, P::QueueMouseAt, b, c, 0, 0)),
        O::Parent => field(&me, F::Parent),
        O::Close => z(win(&me, C::Close, 0, 0)),
        O::SetFocus => z(plat(&me, P::SetFocus, 0, 0, 0, 0)),
        O::SetPosSize => z(plat(&me, P::SetPosSize, b, c, -1, -1)),
        O::Paint => z(plat(&me, P::Paint, 0, 0, 0, 0)),
        // SAFETY: the window's live platform window; `b` the count's int (the op's contract)
        _ => match &me.plat {
            Some(pw) => unsafe { pw.title_raw(b as *mut i32) as isize },
            None => {
                // SAFETY: `b` is writable
                unsafe { *(b as *mut i32) = 0 };
                0
            }
        },
    })
}

/// Component's calls out (compobj.rs `EeWonComp`) the game answers from its Rust parts: the parent container's
/// non-virtual calls, the window's state and the manager's; None for the others (the C++ host's).
/// The component call of a `Comp` host op that called a virtual of `b`, with its arguments from `c`.
fn comp_virt(k: crate::compobj::EeWonComp, b: isize, c: isize) -> Option<isize> {
    use crate::compobj::{EeWonComp as K, EeWonCompCall as C};
    let (call, x, y) = match k {
        K::VPositionChanged => (C::PositionChanged, 0, 0),
        K::VSizeChanged => (C::SizeChanged, 0, 0),
        K::VDesiredSize => (C::DesiredSize, c, c + 4),
        K::VHandleEvent => (C::HandleEvent, c, 0),
        K::VHandleBroadcast => (C::HandleBroadcast, c, 0),
        K::VInvalidateRect => (C::InvalidateRect, c, 0),
        K::VInvalidate => (C::Invalidate, 0, 0),
        K::VMarkInvalid => (C::MarkInvalid, 0, 0),
        K::VGotFocus => (C::GotFocus, 0, 0),
        K::VLostFocus => (C::LostFocus, 0, 0),
        K::VNotifyRootVisibility => (C::NotifyRootVisibility, c, 0),
        K::VSetEnabled => (C::SetEnabled, c, 0),
        K::VEnabledChanged => (C::EnabledChanged, c, 0),
        K::VSetCursor => (C::SetCursor, c, 0),
        K::VSetVisible => (C::SetVisible, c, 0),
        K::VMouseChild => (C::MouseChild, 0, 0),
        K::VMouseWheel => (C::MouseWheel, c, 0),
        K::VPaint => (C::Paint, c, 0),
        K::VAddedToParent => (C::AddedToParent, 0, 0),
        K::PSetFocusChild => (C::SetFocusChild, c, 0),
        K::PAddTimerChild => (C::AddTimerChild, c, 0),
        K::PChildStateChanged => (C::ChildStateChanged, c, 0),
        K::PChildInvalidated => (C::ChildInvalidated, c, 0),
        _ => return None,
    };
    // SAFETY: the game's live component (the op's receiver); the call re-enters through Component's entry
    Some(unsafe { crate::compobj::ee_won_comp_call(b as *mut c_void, crate::compobj::host(), call, x, y, 0) })
}

/// The component call of a container's virtual (`EeWonCtVirt`), None for the ones that are not.
pub(crate) fn ct_virt_call(v: isize) -> Option<crate::compobj::EeWonCompCall> {
    use crate::compobj::EeWonCompCall as C;
    use crate::guihost::EeWonCtVirt as V;
    const MAP: [(V, C); 34] = [
        (V::NeedsPaint, C::NeedsPaint),
        (V::PrePaint, C::PrePaint),
        (V::Paint, C::Paint),
        (V::EnableControlsById, C::EnableControlsById),
        (V::NotifyRootVisibility, C::NotifyRootVisibility),
        (V::HitTest, C::HitTest),
        (V::MouseEnter, C::MouseEnter),
        (V::MouseExit, C::MouseExit),
        (V::MouseMove, C::MouseMove),
        (V::MouseDrag, C::MouseDrag),
        (V::MouseWheel, C::MouseWheel),
        (V::MouseHover, C::MouseHover),
        (V::HandleBroadcastEvent, C::HandleBroadcast),
        (V::AddedToParent, C::AddedToParent),
        (V::Invalidate, C::Invalidate),
        (V::MarkInvalid, C::MarkInvalid),
        (V::ClearGrabBG, C::ClearGrabBG),
        (V::TabFocus, C::TabFocus),
        (V::KeyDown, C::KeyDown),
        (V::KeyChar, C::KeyChar),
        (V::KeyUp, C::KeyUp),
        (V::CanClose, C::CanClose),
        (V::GotFocus, C::GotFocus),
        (V::LostFocus, C::LostFocus),
        (V::TimerEvent, C::TimerEvent),
        (V::RequestTimer, C::RequestTimer),
        (V::RequestFocus, C::RequestFocus),
        (V::SizeChanged, C::SizeChanged),
        (V::SetFocusChild, C::SetFocusChild),
        (V::AddTimerChild, C::AddTimerChild),
        (V::ChildInvalidated, C::ChildInvalidated),
        (V::SetCursor, C::SetCursor),
        (V::FindChildAt, C::FindChildAt),
        (V::RemoveChild, C::RemoveChild),
    ];
    MAP.iter().find(|m| m.0 as isize == v).map(|m| m.1)
}

pub(crate) fn comp_op(k: crate::compobj::EeWonComp, b: isize, c: isize, d: isize) -> Option<isize> {
    use crate::compobj::EeWonComp as K;
    use crate::ctobj::{ct_call, EeWonCtCall as T, EeWonCtField};
    // a component's virtual: its dispatch (R6 WON GUI round 45, the component handle)
    if crate::compobj::is_real_game() {
        if let Some(r) = comp_virt(k, b, c) {
            return Some(r);
        }
    }
    // the component host's former C++ cases (R6 WON GUI round 46)
    if let Some(r) = crate::gamehost::comp_op(k, b, c, d) {
        return Some(r);
    }
    match k {
        // the ids at `b` (zero-ended in the game: R6 WON round 52) hold `c`
        K::IdIn if crate::compobj::is_real_game() => {
            let p = b as *const i32;
            // SAFETY: the caller's live zero-ended ids
            let found = (0..).map(|i| unsafe { *p.add(i) }).take_while(|&id| id != 0).any(|id| id as isize == c);
            Some(isize::from(found))
        }
        K::RefHold | K::EvHold => rf(b, true),
        K::RefDrop | K::EvRelease => rf(b, false),
        // `new ComponentEvent(t, c)`: a Rust event (R6 WON GUI round 44)
        K::EvNew if crate::compobj::is_real_game() => Some(crate::compobj::new_comp_event(b, c as i32, 0)),
        // an event's members: its record in place (R6 WON GUI round 39)
        K::EvBroadcast | K::EvSetBroadcast | K::EvComp | K::EvSetComp => {
            let r = crate::compobj::event_rec(b)?;
            // SAFETY: the game's live event's record (the ops' contract); no reference outlives the statement
            unsafe {
                Some(match k {
                    K::EvBroadcast => isize::from((*r).broadcast != 0),
                    K::EvSetBroadcast => {
                        (*r).broadcast = u8::from(c != 0);
                        0
                    }
                    K::EvComp => (*r).comp,
                    _ => {
                        crate::compobj::event_set_comp(r, c);
                        0
                    }
                })
            }
        }
        K::PNextChild | K::PIsModal | K::PEnsureOnTopOf => {
            if !crate::compobj::is_game() {
                return None;
            }
            let ct = crate::compmem::get(b).ct;
            if ct == 0 {
                return None;
            }
            let call = |t: T, x: isize, y: isize, w: isize| ct_call(ct, t, x, y, w);
            Some(match k {
                K::PNextChild => call(T::NextChild, c, d & 1, (d >> 1) & 1),
                K::PIsModal => isize::from(call(T::GetField, EeWonCtField::ModalCount as isize, 0, 0) > 0),
                _ => z(call(T::EnsureOnTopOf, c, d, 0)),
            })
        }
        // the window `b`'s manager's colour scheme and its `GetFont` of the font `c` in the style and size (when not
        // 0) at `d` (WindowManager.cpp's component host until R6 WON round 52)
        K::WScheme if crate::compobj::is_real_game() => {
            parts(b)?;
            // SAFETY: the game's live window and its live manager: their members
            Some(unsafe {
                let m = *((b as usize + crate::records::EE_WON_WINDOW_MANAGER_AT) as *const usize);
                *((m + crate::records::EE_WON_WM_SCHEME_AT) as *const isize)
            })
        }
        K::WFontMod if crate::compobj::is_real_game() => {
            // SAFETY: a game font (Rust-made) and two ints at `d` (the op's contract)
            let (f, p) = unsafe { (crate::platfont::made_font(c)?, *(d as *const [i32; 2])) };
            window_font(b, f.face(), p[0], if p[1] != 0 { p[1] } else { f.size })
        }
        K::DefaultWindow => wm_field(EeWonWmField::DefaultWindow),
        // `w->QueueEvent(e)`: the event's window set in its record, posted (R6 WON GUI round 40)
        K::WQueue => {
            parts(b)?;
            // SAFETY: the game's live event `c`: its record at WindowEventBase's offset
            unsafe {
                (*((c as usize + crate::wmobj::EE_WON_WM_EVENT_REC_AT) as *mut crate::wmobj::EeWonWmEventRec)).window =
                    b
            };
            wm(EeWonWmCall::PostEvent, c, 1).map(z)
        }
        // `w->mManager->BroadcastEvent(e)`: the one manager's
        K::WBroadcast => {
            parts(b)?;
            wm(EeWonWmCall::BroadcastEvent, c, 0).map(z)
        }
        K::WSubscribe => {
            parts(b)?;
            wm(EeWonWmCall::SubscribeToBroadcast, c, on(d)).map(z)
        }
        // a background grabber made and deleted (the C++ BackgroundGrabber until R6 WON round 52: grabobj.rs's record)
        K::GNew if crate::compobj::is_real_game() => Some(crate::grabobj::game_new()),
        K::GDelete if crate::compobj::is_real_game() => {
            // SAFETY: a grabber game_new made (the op's contract)
            unsafe { crate::grabobj::game_free(b) };
            Some(0)
        }
        // `w->OpenPopup(PopupParams(p[0], PopupFlag_StandardTip, p[1], p[2], p[3]))` with `p` the four words at `c`
        K::WOpenTip => {
            parts(b)?;
            // SAFETY: `c` is four words (the op's contract)
            let a = unsafe { *(c as *const [isize; 4]) };
            let p = crate::wmobj::EeWonWmPopup {
                parent: b,
                popup: a[0],
                input: 0,
                owner: a[1],
                flags: crate::guienum::EeWonGuiPopupFlags::PopupFlag_StandardTip as i32,
                x: a[2] as i32,
                y: a[3] as i32,
                avoid: crate::guictl::EeWonRect4 { x: 0, y: 0, w: 0, h: 0 },
            };
            wm(EeWonWmCall::DoPopup, &p as *const crate::wmobj::EeWonWmPopup as isize, 0).map(z)
        }
        // `w->ClosePopup(c)`: the manager's EndPopup
        K::WClosePopup => {
            parts(b)?;
            end_popup(c)
        }
        K::WState | K::WParent | K::WRoot | K::WMouse | K::WKeyMod | K::WDoubleClick => {
            let me = parts(b)?;
            Some(match k {
                K::WState => field(&me, F::State),
                K::WParent => field(&me, F::Parent),
                K::WRoot => me.root,
                K::WMouse => {
                    let (x, y) = (field(&me, F::MouseX) as i32, field(&me, F::MouseY) as i32);
                    // SAFETY: `c` is two ints (the op's contract)
                    unsafe { *(c as *mut [i32; 2]) = [x, y] };
                    0
                }
                K::WKeyMod => field(&me, F::KeyMod),
                _ => on(win(&me, C::CheckDoubleClick, c, 0)),
            })
        }
        _ => None,
    }
}

/// `DeliverEvent(new X(this, a, ..), false)` for the widgets' own events in the game: a list's click (`b` its
/// EeWonItemClick; the double click its `CheckDoubleClick(button)`), a combo box's selection (`b` the active flag), a
/// tree row's opening, a text area's link.
fn deliver_made_event(comp: isize, op: Op, a: isize, b: isize) -> isize {
    use crate::compobj::EeWonCompCall as K;
    // the WindowEventType ids (ee/wonapi/WONEventTypes.h)
    const TEXT_LINK_ACTIVATED: i32 = 17;
    const LIST_ITEM_CLICKED: i32 = 23;
    const LIST_ITEM_UP_CLICKED: i32 = 24;
    const TREE_ITEM_OPENED: i32 = 26;
    const COMBO_SEL_CHANGED: i32 = 27;
    let call = |k: K, x: isize, y: isize| {
        // SAFETY: the game's live component (the op's contract); the call re-enters through Component's entry
        unsafe { crate::compobj::ee_won_comp_call(comp as *mut c_void, crate::compobj::host(), k, x, y, 0) }
    };
    let ev = match op {
        Op::DeliverItemClicked => {
            // SAFETY: `b` is the click (the op's contract)
            let k = unsafe { *(b as *const crate::listobj::EeWonItemClick) };
            let dbl = call(K::DoubleClick, k.button as isize, 0) != 0;
            let ev =
                crate::compobj::new_comp_event(comp, if k.up { LIST_ITEM_UP_CLICKED } else { LIST_ITEM_CLICKED }, a);
            // SAFETY: the new event's record
            unsafe {
                let r = &mut (*(ev as *mut crate::compobj::EeWonCompEvent)).ev;
                (r.button, r.flag, r.x, r.y) = (k.button, u8::from(dbl), k.x, k.y);
            }
            ev
        }
        Op::ComboDeliverSel => {
            let ev = crate::compobj::new_comp_event(comp, COMBO_SEL_CHANGED, a);
            // SAFETY: the new event's record
            unsafe { (*(ev as *mut crate::compobj::EeWonCompEvent)).ev.flag = u8::from(b != 0) };
            ev
        }
        Op::DeliverTreeOpened => crate::compobj::new_comp_event(comp, TREE_ITEM_OPENED, a),
        _ => crate::compobj::new_comp_event(comp, TEXT_LINK_ACTIVATED, a),
    };
    call(K::Deliver, ev, 0);
    0
}

/// The component services every GUI object asks its host for (`ComponentOp`'s and Container's host's), answered
/// in the game by Component's and the container's own calls (R6 WON GUI round 37); `comp` is the asking object's
/// component; the Graphics' plain draws and scheme are gfxrun.rs's (round 38). None in a driver's world and for the
/// others (virtuals, references).
/// `common_op` with the ops' fourth argument: the virtuals a container calls on a child, itself, its parent (R6 WON
/// GUI round 45: the component's dispatch, no C++ host case) before the others.
pub(crate) fn common_op4(comp: isize, op: Op, a: isize, b: isize, c: isize, d: isize) -> Option<isize> {
    use crate::compobj::EeWonCompCall as K;
    use crate::guihost::EeWonCtVirt as V;
    if crate::compobj::is_real_game() {
        // SAFETY: the game's live components (the ops' contracts); each call re-enters through Component's entry
        let kc = |x: isize, k: K, p: isize, q: isize, r: isize| unsafe {
            crate::compobj::ee_won_comp_call(x as *mut c_void, crate::compobj::host(), k, p, q, r)
        };
        match op {
            // (RequestTimer's flag a bool)
            Op::CtChild if b == V::RequestTimer as isize => return Some(z(kc(a, K::RequestTimer, on(c), 0, 0))),
            Op::CtChild => return Some(kc(a, ct_virt_call(b)?, c, d, 0)),
            Op::CtChildMouseDown => return Some(z(kc(a, K::MouseDown, b, c, d))),
            Op::CtChildMouseUp => return Some(z(kc(a, K::MouseUp, b, c, d))),
            Op::CtVirt => return Some(kc(comp, ct_virt_call(a)?, b, c, 0)),
            Op::CtParentCall => {
                let p = crate::compmem::get(comp).parent;
                if a == V::SetCursor as isize {
                    return Some(z(kc(p, K::SetCursor, b, 0, 0)));
                }
                return Some(kc(p, ct_virt_call(a)?, comp, 0, 0));
            }
            Op::CtDetach => return Some(z(kc(crate::compmem::get(a).parent, K::RemoveChild, a, 0, 0))),
            // Button's own virtuals on the button
            Op::BtnHandleActivate => return Some(kc(comp, K::HandleActivate, 0, 0, 0)),
            Op::BtnSetTextHook => return Some(z(kc(comp, K::SetTextHook, a, 0, 0))),
            _ => {}
        }
    }
    // the GUI hosts' former C++ cases (R6 WON GUI round 46)
    if let Some(r) = crate::gamehost::gui_op(comp, op, a, b, c, d) {
        return Some(r);
    }
    common_op(comp, op, a, b, c)
}

pub(crate) fn common_op(comp: isize, op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    use crate::compobj::EeWonCompCall as K;
    use crate::guihost::EeWonCtVirt as V;
    use crate::guihost::EeWonGuiField as Fd;
    if let Some(r) = crate::gamehost::gui_op(comp, op, a, b, c, 0) {
        return Some(r);
    }
    match op {
        Op::Draw | Op::CtScheme | Op::CtSetScheme => {
            return crate::compobj::is_game().then(|| crate::gfxrun::game_op(op, a, b)).flatten()
        }
        Op::ChildHold | Op::CtCursorHold | Op::RootImageHold => return rf(a, true),
        Op::ChildRelease | Op::CtCursorRelease | Op::RootImageRelease => return rf(a, false),
        Op::ItemHold | Op::LayHold => return rf(a, true),
        // the rows' own hosts' item calls (a multi row's cells' SetPos, a tree row's item's SetPos and Contains) and
        // the lists' (R6 WON GUI round 43: by the item's kind, itemobj.rs)
        Op::ItemSetPos | Op::ItemSetPosXY | Op::ItemContains => return crate::itemobj::game_op(comp, op, a, b, c, 0),
        Op::ItemRelease | Op::LayRelease => return rf(a, false),
        // `a->AddListener(new ComponentListenerComp(this))` (a combo box's list box, a scroller's bar or area): a Rust
        // listener (listenobj.rs, R6 WON GUI round 43)
        Op::ListenTo if comp != 0 && crate::compobj::is_game() => {
            let l = crate::listenobj::ee_won_listener_comp(comp as *mut c_void) as isize;
            // SAFETY: the game's live component `a` (the op's contract)
            unsafe {
                crate::compobj::ee_won_comp_call(a as *mut c_void, crate::compobj::host(), K::AddListener, l, 0, 0)
            };
            return Some(0);
        }
        // the events the GUI's widgets make and deliver (ListItemClickedEvent, ComboSelChangedEvent,
        // TreeItemOpenedEvent, TextLinkActivatedEvent): Rust events (R6 WON GUI round 44)
        Op::DeliverItemClicked | Op::ComboDeliverSel | Op::DeliverTreeOpened | Op::TextDeliverLinkEvent
            if comp != 0 && crate::compobj::is_real_game() =>
        {
            return Some(deliver_made_event(comp, op, a, b))
        }
        Op::EventType
        | Op::EventComponent
        | Op::EventControlId
        | Op::EventCompControlId
        | Op::EventComponentTop
        | Op::EventIsButtonPress
        | Op::EventButton
        | Op::EventChildUnder
        | Op::ComboEventButton
        | Op::DlgEventButtonFlags => return event_op(comp, op, a),
        // `FireEvent(type, b != 0)` on the asking component, the type Rust's map (R6 WON GUI round 39: the hosts'
        // cases went)
        Op::FireEvent if comp != 0 && crate::compobj::is_game() => {
            use crate::guihost::EeWonGuiEvent as E;
            let e = [
                E::InputReturn,
                E::InputTextChanged,
                E::ListSelChanged,
                E::Scroll,
                E::TabCtrlTabSelected,
                E::ButtonPressed,
            ]
            .into_iter()
            .find(|e| *e as isize == a)?;
            let kind = crate::guihost::ee_won_gui_event_type(e) as isize;
            // SAFETY: the game's live component (the op's contract); the call re-enters through Component's entry
            unsafe {
                crate::compobj::ee_won_comp_call(
                    comp as *mut c_void,
                    crate::compobj::host(),
                    crate::compobj::EeWonCompCall::FireEvent,
                    kind,
                    on(b),
                    0,
                )
            };
            return Some(0);
        }
        _ => {}
    }
    // the hosts' one-statement forwards to the widgets' Rust objects (R6 WON GUI round 41)
    if let Some(r) = crate::gamefwd::fwd_op(comp, op, a, b, c) {
        return Some(r);
    }
    if !matches!(
        op,
        Op::Get
            | Op::RequestTimer
            | Op::RequestFocus
            | Op::GetMousePos
            | Op::KeyMod
            | Op::SetSize
            | Op::SetDefaultCursor
            | Op::CtorSetFlags
            | Op::ChildSetFlags
            | Op::CtGrabBG
            | Op::CtOwnScheme
            | Op::CtRoot
            | Op::CtRootFocused
            | Op::CtMouseInClient
            | Op::CtDefaultCursor
            | Op::CtWantFocus
            | Op::CtNextSibling
            | Op::CtContainerOf
            | Op::CtAddBG
            | Op::Invalidate
            | Op::ChildInvalidate
            | Op::CtChild
            | Op::CtBase
            | Op::BtnOf
            | Op::SkinBtn
            | Op::ItemTop
            | Op::ItemSetTop
            | Op::ItemHeight
            | Op::ItemSetHeight
            | Op::ItemWidth
            | Op::ItemSetWidth
            | Op::ItemSelected
            | Op::ItemSetSelected
            | Op::ItemSelectable
            | Op::ItemSetSelectable
            | Op::ChildRight
            | Op::ChildSetPos
            | Op::ChildSetSize
            | Op::ChildSetPosSize
            | Op::ChildSetVisible
            | Op::ChildSetControlId
            | Op::ParentOf
            | Op::LaySetSizeAtLeast
    ) || !crate::compobj::is_game()
    {
        return None;
    }
    // SAFETY: the game's live components (the ops' contracts); each call re-enters through Component's entry
    let kc = |x: isize, k: K, p: isize, q: isize| unsafe {
        crate::compobj::ee_won_comp_call(x as *mut c_void, crate::compobj::host(), k, p, q, 0)
    };
    if let Some(r) = item_op(op, a, b) {
        return Some(r);
    }
    if let Some(r) = child_op(op, a, b, c) {
        return Some(r);
    }
    Some(match op {
        Op::Get if a == Fd::Width as isize => crate::compmem::get(comp).bounds.width as isize,
        Op::Get if a == Fd::Height as isize => crate::compmem::get(comp).bounds.height as isize,
        Op::Get => return None,
        Op::CtBase => crate::compobj::base_call(comp, a, b, c),
        // (no class overrides Invalidate: Component's own)
        Op::Invalidate => z(kc(comp, K::Invalidate, 0, 0)),
        Op::ChildInvalidate => z(kc(a, K::Invalidate, 0, 0)),
        // a child's Invalidate, RequestTimer and RequestFocus (Component's own); its other virtuals are the host's
        Op::CtChild if b == V::Invalidate as isize => z(kc(a, K::Invalidate, 0, 0)),
        Op::CtChild if b == V::RequestTimer as isize => z(kc(a, K::RequestTimer, on(c), 0)),
        Op::CtChild if b == V::RequestFocus as isize => z(kc(a, K::RequestFocus, 0, 0)),
        Op::CtChild => return None,
        Op::RequestTimer => z(kc(comp, K::RequestTimer, on(a), 0)),
        Op::RequestFocus => z(kc(comp, K::RequestFocus, 0, 0)),
        Op::GetMousePos => z(kc(comp, K::MousePos, a, b)),
        Op::KeyMod => kc(comp, K::KeyMod, 0, 0),
        Op::SetSize => z(kc(comp, K::SetSize, a, b)),
        Op::SetDefaultCursor => z(kc(comp, K::SetDefaultCursor, crate::guihost::ee_won_gui_cursor(a), 0)),
        Op::CtorSetFlags => z(kc(comp, K::SetFlags, a, 1)),
        Op::ChildSetFlags => z(kc(a, K::SetFlags, b, on(c))),
        Op::CtGrabBG => kc(a, K::GrabBG, 0, 0),
        Op::CtOwnScheme => kc(a, K::OwnColorScheme, 0, 0),
        Op::CtRoot => kc(comp, K::RootContainer, 0, 0),
        Op::CtRootFocused => {
            let w = kc(comp, K::Root, 0, 0);
            isize::from(wm_field(EeWonWmField::FocusWindow)? == w)
        }
        Op::CtMouseInClient => on(field(&parts(kc(comp, K::Root, 0, 0))?, F::InClient)),
        Op::CtDefaultCursor => kc(comp, K::DefaultCursor, 0, 0),
        Op::CtWantFocus => on(kc(comp, K::WantFocus, 0, 0)),
        Op::CtNextSibling => kc(a, K::NextSibling, on(b), on(c)),
        Op::CtContainerOf => {
            if a == 0 {
                0
            } else {
                crate::compmem::get(a).ct
            }
        }
        // `dynamic_cast<Button*>(a)`'s Rust button: every game button registers its own (btnobj.rs)
        Op::BtnOf => crate::registry::find(a, crate::registry::EeWonGuiKind::Button) as isize,
        Op::SkinBtn => skin_btn(comp, a, b, c, &kc),
        _ => {
            // CtAddBG: the background queued on the root container (none for a container not yet under a root)
            let r = kc(comp, K::RootContainer, 0, 0);
            if r != 0 {
                let obj = root_obj_of(r)?;
                obj.call(crate::rootobj::EeWonRootCall::AddBG, a, 0, 0);
            }
            0
        }
    })
}

/// `ComponentEvent::Deliver` (R6 WON GUI round 39): a broadcast through the manager, else bubbled up from the
/// component. None outside the game.
pub(crate) fn deliver_component_event(e: isize) -> Option<isize> {
    let r = crate::compobj::event_rec(e)?;
    // SAFETY: the game's live event's record, copied
    let rec = unsafe { *r };
    if rec.broadcast != 0 {
        wm(EeWonWmCall::BroadcastEvent, e, 0)?;
    } else {
        crate::compobj::comp().bubble(rec.comp, e);
    }
    Some(0)
}

/// An event's members (`a` a game `ComponentEvent*`) read in place (compobj.rs's record; R6 WON GUI round 39):
/// its type and component, the component's control id and top, a button press, `dynamic_cast<Button*>` of the
/// component (every game button registers its Rust button) and its button flags, the child of the asking container
/// `comp` the component is under, a click's mouse button. None in a driver's world.
fn event_op(comp: isize, op: Op, a: isize) -> Option<isize> {
    let r = crate::compobj::event_rec(a)?;
    // SAFETY: the game's live event's record (the ops' contract), copied
    let e = unsafe { *r };
    let c = e.comp;
    Some(match op {
        Op::EventType => e.kind as isize,
        Op::EventComponent => c,
        Op::EventControlId | Op::EventCompControlId => crate::compmem::get(c).control_id as isize,
        Op::EventComponentTop => crate::compmem::bounds(c).y as isize,
        Op::EventIsButtonPress => {
            isize::from(e.kind == crate::guihost::ee_won_gui_event_type(crate::guihost::EeWonGuiEvent::ButtonPressed))
        }
        Op::EventButton => {
            if crate::registry::find(c, crate::registry::EeWonGuiKind::Button).is_null() {
                0
            } else {
                c
            }
        }
        Op::EventChildUnder => {
            let (mut child, mut parent) = (c, crate::compmem::parent(c));
            while parent != comp && parent != 0 {
                child = parent;
                parent = crate::compmem::parent(child);
            }
            if parent == 0 {
                0
            } else {
                child
            }
        }
        Op::DlgEventButtonFlags => {
            // SAFETY: a game button's Rust object lives as long as its C++ object, the event's component
            let b = crate::registry::lookup::<crate::btnobj::EeWonButton>(c)?;
            b.call(crate::btnobj::EeWonBtnCall::GetField, crate::btnobj::EeWonBtnField::Flags as isize, 0, 0) as u32
                as isize
        }
        _ => e.button as isize,
    })
}

/// The list area's and text area's hosts' statements that are ScrollArea's and Component's non-virtual methods
/// (guisplit.rs's game hosts for the lists, menus, multi-column lists, trees and text areas; R6 WON GUI round 38):
/// the scroll area's Rust pane and Component's calls, directly, and the references. None for the others.
pub(crate) fn list_host_op(list: isize, op: Op, a: isize, b: isize, c: isize, d: isize) -> Option<isize> {
    if !crate::compobj::is_game() {
        return None;
    }
    use crate::compobj::EeWonCompCall as K;
    use crate::guihost::EeWonGuiField as Fd;
    use crate::paneobj::{EeWonPaneCall as P, EeWonScrollPane};
    // SAFETY: the game's live components (the ops' contracts); each call re-enters through Component's entry
    let kc = |x: isize, k: K, p: isize, q: isize| unsafe {
        crate::compobj::ee_won_comp_call(x as *mut c_void, crate::compobj::host(), k, p, q, 0)
    };
    let pane = |call: P, x: isize, y: isize| {
        // SAFETY: the list's Rust pane lives as long as the list
        let p = crate::registry::lookup_arc::<EeWonScrollPane>(list)?;
        Some(p.call(call, x, y, 0))
    };
    let at = |p: isize| p.wrapping_add(4);
    match op {
        // (list_op's own calls out: a new column viewport's and tree row's references; the text area's segments')
        Op::ChildHold | Op::ItemHold | Op::SegHold => rf(a, true),
        Op::ChildRelease | Op::ItemRelease | Op::SegRelease => rf(a, false),
        Op::Get if a != Fd::Width as isize && a != Fd::Height as isize => {
            pane(P::GetField, a, 0).map(|r| r as i32 as isize)
        }
        Op::Set => pane(P::SetField, a, b as i32 as isize).map(z),
        Op::ScrollTranslate => pane(P::ScrollTranslate, a, b).map(z),
        Op::ScrollUntranslate => pane(P::ScrollUntranslate, a, b).map(z),
        Op::SetVertOffset => pane(P::SetVertOffset, a as i32 as isize, 0).map(z),
        Op::OnBottom => pane(P::OnBottom, 0, 0).map(on),
        Op::ListRoot => Some(kc(list, K::Root, 0, 0)),
        Op::ListParent => Some(crate::compmem::parent(list)),
        Op::ParentRootToChild => Some(z(kc(a, K::RootToChild, b, at(b)))),
        Op::ListContains => Some(on(kc(list, K::Contains, a, b))),
        Op::ListLocalToRoot => Some(z(kc(list, K::LocalToRoot, a, at(a)))),
        Op::LocalToRoot => Some(z(kc(list, K::LocalToRoot, a, b))),
        // a submenu's popup: its parameters (the menu `a`, the flags `b`, this list the owner, at (c, d)), the rectangle
        // it avoids (at `a`), and its event queued on the list's window (R6 WON GUI round 40: Rust's)
        Op::ParamsMake => {
            let (popup, flags, x, y) = (a, b as i32, c as i32, d as i32);
            let avoid = crate::guictl::EeWonRect4::default();
            *SUBMENU.lock().ok()? =
                crate::wmobj::EeWonWmPopup { popup, owner: list, flags, x, y, avoid, ..Default::default() };
            Some(0)
        }
        Op::ParamsAvoid => {
            // SAFETY: `a` the rectangle (the op's contract)
            SUBMENU.lock().ok()?.avoid = unsafe { *(a as *const crate::guictl::EeWonRect4) };
            Some(0)
        }
        Op::QueueDoPopup => {
            let w = kc(list, K::Root, 0, 0);
            parts(w)?;
            queue(w, crate::wmobj::new_popup_event(*SUBMENU.lock().ok()?))
        }
        // a mouse up of the button `d` at (b, c) on the window `a` with its modifiers (R6 WON GUI round 40: Rust's)
        Op::WinQueueMouseUp => {
            let m = field(&parts(a)?, F::KeyMod) as i32;
            queue_input(a, C::HandleMouseEvent, input(MOUSE_UP, b as i32, c as i32, m, d as i32, 0, 0, 0))
        }
        _ => None,
    }
}

/// A WONButton's references and images' reads (`WbText`, `WbImage`, `WbFont`; wonbtnobj.rs) in the game (R6 WON GUI
/// round 38): the game's reference function, the image handles' Rust images, the manager's default font. None in a
/// driver's world and for the others.
pub(crate) fn wonbtn_op(op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    use crate::guihost::{EeWonWbFont as Wf, EeWonWbImage as Wi, EeWonWbText as Wt};
    if !crate::compobj::is_game() {
        return None;
    }
    match op {
        Op::WbText if a == Wt::Hold as isize => rf(b, true),
        Op::WbText if a == Wt::Release as isize => rf(b, false),
        // the wrapped text's methods (wrapobj.rs, R6 WON GUI round 40)
        Op::WbText => {
            let which = Wt::from_u32(a as u32)?;
            crate::wrapobj::game_wrap_op(b, which, c)
        }
        Op::WbFont if a == Wf::Hold as isize => rf(b, true),
        Op::WbFont if a == Wf::Release as isize => rf(b, false),
        Op::WbFont if a == Wf::Default as isize => wm(EeWonWmCall::GetDefaultFont, 0, 0),
        Op::WbImage if a == Wi::Hold as isize => rf(b, true),
        Op::WbImage if a == Wi::Release as isize => rf(b, false),
        Op::WbImage => {
            // SAFETY: the button's live image handle (the op's contract)
            let i = unsafe { crate::imgobj::image_of(b) }?;
            match a {
                x if x == Wi::Width as isize => Some(i.width() as u16 as isize),
                x if x == Wi::Height as isize => Some(i.height() as u16 as isize),
                // a duplicate's handle with its one reference (the C++ case's SmartPtr kept one for the Rust)
                x if x == Wi::Duplicate as isize => {
                    Some(crate::imgobj::ee_won_image_call(i, crate::imgobj::EeWonImageCall::Duplicate, 0, 0, 0, 0))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// A container's or layout's statements on a child component `a` (R6 WON GUI round 38): its members in place and
/// Component's non-virtual calls (no class overrides SetVisible).
fn child_op(op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    use crate::compobj::EeWonCompCall as K;
    // SAFETY: the game's live child (the ops' contracts); the call re-enters through Component's entry
    let kc = |k: K, p: isize, q: isize, r: isize| unsafe {
        crate::compobj::ee_won_comp_call(a as *mut c_void, crate::compobj::host(), k, p, q, r)
    };
    Some(match op {
        Op::ChildRight => {
            let r = crate::compmem::bounds(a);
            r.x.wrapping_add(r.width) as isize
        }
        Op::ChildSetPos => z(kc(K::SetPos, b as i32 as isize, c as i32 as isize, 0)),
        Op::ChildSetSize => z(kc(K::SetSize, b as i32 as isize, c as i32 as isize, 0)),
        Op::ChildSetPosSize => {
            // SAFETY: `b` is the EeWonRect4 (the op's contract)
            let r = unsafe { *(b as *const crate::guictl::EeWonRect4) };
            let wh = [r.w, r.h];
            z(kc(K::SetPosSize, r.x as isize, r.y as isize, wh.as_ptr() as isize))
        }
        Op::ChildSetVisible => z(kc(K::SetVisible, on(b), 0, 0)),
        Op::ChildSetControlId => {
            crate::compmem::edit(a, |m| m.control_id = b as i32);
            0
        }
        Op::ParentOf => crate::compmem::parent(a),
        Op::LaySetSizeAtLeast => z(kc(K::SetSizeAtLeast, b as i32 as isize, c as i32 as isize, 0)),
        _ => return None,
    })
}

/// A list item's members (`a` a `ListItem*`) read and set in place (leafpaint.rs's record; R6 WON GUI round 38).
fn item_op(op: Op, a: isize, b: isize) -> Option<isize> {
    let i = crate::records::list_item(a);
    // SAFETY: the game's live list item (the ops' contract); no reference outlives the statement
    unsafe {
        Some(match op {
            Op::ItemTop => (*i).mTop as isize,
            Op::ItemSetTop => {
                (*i).mTop = b as i32;
                0
            }
            Op::ItemHeight => (*i).mHeight as isize,
            Op::ItemSetHeight => {
                (*i).mHeight = b as i32;
                0
            }
            Op::ItemWidth => (*i).mWidth as isize,
            Op::ItemSetWidth => {
                (*i).mWidth = b as i32;
                0
            }
            Op::ItemSelected => isize::from((*i).mSelected),
            Op::ItemSetSelected => {
                (*i).mSelected = b != 0;
                0
            }
            Op::ItemSelectable => isize::from((*i).mSelectable),
            Op::ItemSetSelectable => {
                (*i).mSelectable = b != 0;
                0
            }
            _ => return None,
        })
    }
}

/// A skinned button's own state and its component's (`EeWonSkinBtn`, msbtnobj.rs's and wonbtnobj.rs's `SkinBtn`;
/// R6 WON GUI round 38): Component's members in place, the button's Rust object, Component's calls.
fn skin_btn(
    comp: isize,
    which: isize,
    b: isize,
    c: isize,
    kc: &dyn Fn(isize, crate::compobj::EeWonCompCall, isize, isize) -> isize,
) -> isize {
    use crate::btnobj::{EeWonBtnCall as B, EeWonBtnField};
    use crate::compobj::{EeWonCompCall as K, EE_WON_COMP_FLAG_GRAB_BG, EE_WON_COMP_FLAG_WANT_FOCUS};
    use crate::guihost::EeWonSkinBtn as Sb;
    let bits = |x: isize| crate::compmem::get(x).bits;
    // SAFETY: a game button's Rust object lives as long as its C++ object, the asking one
    let btn = |call: B, x: isize, y: isize| match crate::registry::lookup::<crate::btnobj::EeWonButton>(comp) {
        Some(o) => o.call(call, x, y, 0),
        None => 0,
    };
    let flags = || btn(B::GetField, EeWonBtnField::Flags as isize, 0) as u32;
    match which {
        x if x == Sb::IsDisabled as isize => on((bits(comp) & crate::compobj::EE_WON_COMP_FLAG_DISABLED) as isize),
        x if x == Sb::HasFocus as isize => on((bits(comp) & crate::compobj::EE_WON_COMP_FLAG_HAS_FOCUS) as isize),
        x if x == Sb::Parent as isize => crate::compmem::parent(comp),
        x if x == Sb::UsedDialogKeys as isize => {
            let ct = crate::compmem::get(b).ct;
            on(crate::ctobj::ct_call(
                ct,
                crate::ctobj::EeWonCtCall::GetField,
                crate::ctobj::EeWonCtField::HasUsedDialogKeys as isize,
                0,
                0,
            ))
        }
        x if x == Sb::IsPressed as isize => on((flags() & 0x20) as isize),
        x if x == Sb::IsChecked as isize => on((flags() & 0x04) as isize),
        x if x == Sb::ButtonFlags as isize => flags() as isize,
        x if x == Sb::IsDefaultButton as isize => on(btn(B::IsDefaultButton, 0, 0)),
        x if x == Sb::FlagSet as isize => on((bits(b) & c as i32) as isize),
        x if x == Sb::SetFlag as isize => z(kc(comp, K::SetFlags, b, 1)),
        x if x == Sb::SetGrabBG as isize => z(kc(comp, K::SetFlags, EE_WON_COMP_FLAG_GRAB_BG as isize, 1)),
        x if x == Sb::SetWantFocus as isize => z(kc(comp, K::SetFlags, EE_WON_COMP_FLAG_WANT_FOCUS as isize, on(b))),
        x if x == Sb::SetButtonFlags as isize => z(btn(B::SetButtonFlags, b, on(c))),
        _ => 0,
    }
}

/// The parts of the game window whose root container is `root`.
fn window_of_root(root: isize) -> Option<Parts> {
    let w = WINDOWS.lock().ok()?.values().find(|w| w.root == root)?.clone();
    Some(Parts { win: w.win, plat: w.plat, root: w.root, root_obj: w.root_obj })
}

/// The game's root container `root`'s own op `op` (rootobj.rs's calls out; R6 WON GUI round 38): its window's
/// state, rectangle and place (nothing while no window binds it), Component's calls on a child. None in a driver's
/// world and for the others (the cursor's component, the grabbers, the images).
pub(crate) fn root_op(root: isize, op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    use crate::compobj::EeWonCompCall as K;
    if !matches!(
        op,
        Op::RootOneComponentWindow
            | Op::RootWindowMouse
            | Op::RootWindowRect
            | Op::RootWindowSetPos
            | Op::RootMouseChildOf
            | Op::RootScheme
            | Op::RootEnsureOnTop
            | Op::ChildSetPos
            | Op::ChildSetVisible
            | Op::RootDrawImage
            | Op::RootGrabberRead
            | Op::RootGrabberClear
            | Op::RootGrabberDrop
            | Op::RootImageSize
            | Op::RootCursorComponent
    ) || !crate::compobj::is_game()
    {
        return None;
    }
    // SAFETY: the game's live components (the ops' contracts); each call re-enters through Component's entry
    let kc = |x: isize, k: K, p: isize, q: isize| unsafe {
        crate::compobj::ee_won_comp_call(x as *mut c_void, crate::compobj::host(), k, p, q, 0)
    };
    match op {
        // (no class but Container overrides GetMouseChild)
        Op::RootMouseChildOf => return Some(kc(a, K::MouseChild, 0, 0)),
        Op::RootScheme => return Some(kc(root, K::ColorScheme, 0, 0)),
        Op::RootEnsureOnTop => return Some(z(kc(a, K::EnsureOnTopOf, b, 0))),
        Op::ChildSetPos => return Some(z(kc(a, K::SetPos, b, c))),
        // (no class overrides SetVisible)
        Op::ChildSetVisible => return Some(z(kc(a, K::SetVisible, on(b), 0))),
        Op::RootDrawImage => return Some(crate::gfxrun::draw_image_part(a, b, c)),
        // a queued grabber's state, clear and drop, a background image's size (R6 WON GUI round 39)
        Op::RootGrabberRead | Op::RootGrabberClear | Op::RootGrabberDrop => {
            return Some(crate::grabobj::root_grabber_op(op, a, b))
        }
        // the cursor's component and hot spot (R6 WON GUI round 40); no cursor: no component (the original's
        // MouseMove read through a NULL current cursor)
        Op::RootCursorComponent => {
            // SAFETY: `a` 0 or the game's live cursor handle; `b`, `c` writable ints
            unsafe {
                if a == 0 {
                    (*(b as *mut i32), *(c as *mut i32)) = (0, 0);
                    return Some(0);
                }
                return Some(crate::cursorobj::handle_component(a, b as *mut i32, c as *mut i32));
            }
        }
        Op::RootImageSize => {
            // SAFETY: the game's live image handle; `b` and `c` the two ints (the op's contract)
            unsafe {
                let i = crate::imgobj::image_of(a)?;
                *(b as *mut i32) = i.width() as u16 as i32;
                *(c as *mut i32) = i.height() as u16 as i32;
            }
            return Some(0);
        }
        _ => {}
    }
    let Some(me) = window_of_root(root) else {
        return Some(0);
    };
    Some(match op {
        Op::RootOneComponentWindow => on(field(&me, F::OneComponent)),
        Op::RootWindowMouse => {
            // SAFETY: `a` and `b` are the two ints (the op's contract)
            unsafe {
                *(a as *mut i32) = field(&me, F::MouseX) as i32;
                *(b as *mut i32) = field(&me, F::MouseY) as i32;
            }
            0
        }
        Op::RootWindowRect => z(plat(&me, P::GetRect, a, 0, 0, 0)),
        _ => z(plat(&me, P::SetPosSize, a, b, -1, -1)),
    })
}

/// The Rust root of the game's root container `root`.
fn root_obj_of(root: isize) -> Option<RootRef> {
    let m = WINDOWS.lock().ok()?;
    m.values().find(|w| w.root == root).map(|w| w.root_obj.clone())
}

/// MSMessageBox::Msg's statements on the game's window `window` (shell_msgbox.rs's host ops; R6 WON GUI round 38:
/// GuiShell.cpp's cases went): its parent, title, style, creation, component, modal run and close, and the focus on
/// the component `window`. None for a window no game binds (the drivers'), and for the box's making and kind op.
/// (`MSMessageBoxMsg` is reached only by a config's SHOWPARSETIME: WONCfgLoad.inl's ParseTimeBox.)
pub(crate) fn msgbox_op(op: crate::shell::EeWonShellHostOp, window: isize, b: isize, c: isize) -> Option<isize> {
    use crate::shell::EeWonShellHostOp as H;
    if op == H::MsgFocus {
        if !crate::compobj::is_game() {
            return None;
        }
        // SAFETY: the game's live component
        let k = crate::compobj::EeWonCompCall::RequestFocus;
        return Some(z(unsafe {
            crate::compobj::ee_won_comp_call(window as *mut c_void, crate::compobj::host(), k, 0, 0, 0)
        }));
    }
    if !matches!(
        op,
        H::MsgWinParent
            | H::MsgWinTitle
            | H::MsgWinStyle
            | H::MsgWinCreate
            | H::MsgWinAdd
            | H::MsgRunDialog
            | H::MsgWinClose
    ) {
        return None;
    }
    let me = parts(window)?;
    Some(match op {
        H::MsgWinParent => z(win_call(&me, C::SetParent, b)),
        H::MsgWinTitle => {
            if let Some(pw) = &me.plat {
                // SAFETY: `b` a live GUIString (its data's block, guistrobj.rs)
                unsafe {
                    let data = *(b as *const *const u8);
                    let buf =
                        &*(data.add(crate::guistrobj::EE_WON_GSTR_DATA_AT) as *const crate::guistrobj::EeWonGuiStrBuf);
                    pw.set_title_raw(buf.text, buf.length as usize);
                }
            }
            z(win_call(&me, C::TitleChanged, 0))
        }
        H::MsgWinStyle => z(win(&me, C::SetField, F::Style as isize, b)),
        H::MsgWinCreate => {
            let r = [0i32, 0, b as i32, c as i32];
            z(plat(&me, P::Create, r.as_ptr() as isize, 0, 0, 0))
        }
        H::MsgWinAdd => z(win_call(&me, C::AddComponent, b)),
        H::MsgRunDialog => wm(EeWonWmCall::DoDialog, window, b)? as i32 as isize,
        _ => z(win_call(&me, C::Close, 0)),
    })
}
fn surface_of(i: &crate::imgobj::EeWonImage) -> isize {
    // SAFETY: a live image
    unsafe { crate::imgobj::ee_won_image_get(i, crate::imgobj::EeWonImageField::Surface) }
}
fn win_call(p: &Parts, c: C, a: isize) -> isize {
    win(p, c, a, 0)
}

/// Where the game's text segments keep their members (offsets in a `TextSegment`, a `TextLink`'s past it, and a
/// `Font`'s platform font; WONLobbyTextAreaConfig.h, registered by GuiHost.cpp at static initialisation).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeWonSegAt {
    pub text: usize,
    pub color: usize,
    pub font: usize,
    pub line_break: usize,
    pub pressed: usize,
    pub down_color: usize,
    pub normal_color: usize,
    pub font_rust: usize,
}
static SEG_AT: Mutex<Option<EeWonSegAt>> = Mutex::new(None);
/// The text a copy gathers (the C++ `TextArea::mSelText` until R6 WON GUI round 40): a copy runs to its end in one
/// call (`CopySelection`), so one buffer serves every area.
static SEL_TEXT: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Registers the text segments' member offsets (GuiHost.cpp).
///
/// # Safety
/// `at` points at the offsets.
pub(crate) unsafe fn ee_won_text_seg_register(at: *const EeWonSegAt) {
    if let Ok(mut s) = SEG_AT.lock() {
        // SAFETY: the contract
        *s = Some(unsafe { *at });
    }
}

/// A game segment's members at their registered offsets.
#[derive(Clone, Copy)]
struct Seg {
    p: usize,
    at: EeWonSegAt,
}

impl Seg {
    fn m(&self, off: usize) -> *mut u8 {
        (self.p + off) as *mut u8
    }
    fn int(&self, off: usize) -> i32 {
        // SAFETY: an int member of the live segment (`Seg`'s contract)
        unsafe { *(self.m(off) as *const i32) }
    }
    fn set_int(&self, off: usize, v: i32) {
        // SAFETY: as `int`
        unsafe { *(self.m(off) as *mut i32) = v };
    }
    fn flag(&self, off: usize) -> bool {
        // SAFETY: a bool member of the live segment
        unsafe { *self.m(off) != 0 }
    }
    fn set_flag(&self, off: usize, v: bool) {
        // SAFETY: as `flag`
        unsafe { *self.m(off) = u8::from(v) };
    }
    /// The text slot (a `GUIString`: one pointer to its text).
    fn text_slot(&self) -> *mut *const crate::guistrobj::EeWonGstr {
        self.m(self.at.text).cast()
    }
    /// The text's block (None for no text).
    fn buf(&self) -> Option<&crate::guistrobj::EeWonGuiStrBuf> {
        // SAFETY: the segment's text slot
        let t = unsafe { *self.text_slot() } as *const u8;
        // SAFETY: a live text's block at its offset (guistrobj.rs)
        (!t.is_null()).then(|| unsafe {
            &*(t.add(crate::guistrobj::EE_WON_GSTR_DATA_AT) as *const crate::guistrobj::EeWonGuiStrBuf)
        })
    }
    fn len(&self) -> usize {
        self.buf().map_or(0, |b| usize::from(b.length))
    }
    fn unit(&self, i: usize) -> u32 {
        self.buf().map_or(0, |b| b.unit(i, crate::guistrobj::EE_WON_GSTR_WCHAR))
    }
    /// The held font's platform font.
    fn font(&self) -> Option<crate::platfont::PlatFontRef> {
        // SAFETY: the segment's font slot holds a live Font
        let f = unsafe { *(self.m(self.at.font) as *const isize) };
        crate::platfont::made_plat_font(f)
    }
    /// `mFont->GetHeight()` (0) or `GetAscent()` (1).
    fn metric(&self, which: i32) -> isize {
        self.font().map_or(0, |f| f.metric(which) as isize)
    }
    /// `mFont->GetCharacterWidth(ch)`.
    fn char_width(&self, ch: i32) -> isize {
        self.font().map_or(0, |f| f.char_width(ch) as isize)
    }
    /// `mFont->GetStringWidth(mText, from, n)`.
    fn width(&self, from: usize, n: usize) -> isize {
        if n == 0 {
            return 0;
        }
        let Some(f) = self.font() else { return 0 };
        let t = self.buf().map_or(std::ptr::null_mut(), |b| b.text) as *const u8;
        let ws = crate::guistrobj::EE_WON_GSTR_WCHAR;
        // SAFETY: the segment's font and its text from `from` (the original's `mText + offset`, `n` units)
        unsafe { f.width_raw(t.wrapping_add(from * ws).cast(), n as u16) as isize }
    }
}

/// The text area's host's statements on its segments, its link and its copy in the game (R6 WON GUI round 40): a
/// segment's text, colour, font and line break and a link's pressed state read and set in place, the font's
/// measures its platform font's, the copy's text Rust's; the area's link parameter (never read, and no link sets
/// one) is gone. `out` is the area's other calls. None in a driver's world and for the others.
pub(crate) fn text_host_op(op: Op, a: isize, b: isize, c: isize, out: &dyn Fn(Op, isize) -> isize) -> Option<isize> {
    if !crate::compobj::is_game() {
        return None;
    }
    let at = (*SEG_AT.lock().ok()?)?;
    // `WONDrawOne(g, op, WONDrawSlots(seg->mFont, &seg->mText))`: the segment `c`'s draw on the Graphics `a` (R6 WON
    // GUI round 44: GuiHost.cpp's case went)
    if op == Op::TextDrawSeg && crate::compobj::is_real_game() {
        let seg = c as usize;
        let slots = crate::gfxrun::EeWonDrawSlots {
            // SAFETY: the live segment's font SmartPtr at its registered offset
            font: unsafe { *((seg + at.font) as *const *mut c_void) },
            string: (seg + at.text) as *const c_void,
            ..Default::default()
        };
        // SAFETY: the live Graphics `a` and operation `b` (the op's contract); the segment's live members
        unsafe { crate::leafpaint::draw_one(a, b, &slots) };
        return Some(0);
    }
    // (the op's contract: `a` a live TextSegment, a TextLink for the link's statements)
    let s = Seg { p: a as usize, at };
    Some(match op {
        Op::TextSetLinkParam => 0,
        // `a->IsLink()`: a plain segment is none; the chat's link (compmade.rs, by its kind) is one while it is
        // enabled (ChatLink's override: R6 WON GUI round 49, the virtual gone)
        Op::SegIsLink if crate::compobj::is_real_game() => {
            let l = crate::compmade::link_of(a);
            // SAFETY: the live link
            isize::from(!l.is_null() && unsafe { (*l).enabled })
        }
        Op::SegNew if crate::compobj::is_real_game() => crate::compmade::new_segment(),
        Op::SegLineBreak => isize::from(s.flag(at.line_break)),
        Op::SegSetLineBreak => {
            s.set_flag(at.line_break, b != 0);
            0
        }
        Op::SegLength => s.len() as isize,
        Op::SegColor => s.int(at.color) as isize,
        Op::SegSetColor => {
            s.set_int(at.color, b as i32);
            0
        }
        Op::SegTextTake => {
            let v: Vec<u32> = (0..s.len()).map(|i| s.unit(i)).collect();
            if b != 0 && !v.is_empty() {
                // SAFETY: a take sink (the op's contract)
                unsafe { (*(b as *mut Vec<u32>)).extend(v) };
            }
            0
        }
        Op::SegSetText => {
            // SAFETY: `b` a live GUIString; the slot holds its text's reference (SmartPtr's assignment)
            unsafe {
                let new = *(b as *const *const crate::guistrobj::EeWonGstr);
                if !new.is_null() {
                    crate::guistrobj::gstr_ref(new);
                }
                let old = std::mem::replace(&mut *s.text_slot(), new);
                if !old.is_null() {
                    crate::guistrobj::gstr_release(old);
                }
            }
            0
        }
        Op::SegSetFont => {
            if b != 0 {
                rf(b, true)?;
            }
            // SAFETY: the segment's font slot (a SmartPtr: one pointer)
            let old = unsafe { std::mem::replace(&mut *(s.m(at.font) as *mut isize), b) };
            if old != 0 {
                rf(old, false)?;
            }
            0
        }
        Op::SegFontStringWidth => s.width(0, s.len()),
        Op::SegStringWidth => s.width(b as u16 as usize, c as u16 as usize),
        Op::SegFontHeight => s.metric(0),
        Op::SegFontAscent => s.metric(1),
        Op::SegCharWidth => s.char_width(s.unit(b as usize) as i32),
        // a link's Pressed and Released (TextLink's statements; only a link is the area's current link)
        Op::SegPressed => {
            s.set_flag(at.pressed, true);
            s.set_int(at.normal_color, s.int(at.color));
            s.set_int(at.color, s.int(at.down_color));
            0
        }
        Op::SegReleased => {
            if !s.flag(at.pressed) {
                return Some(0);
            }
            s.set_int(at.color, s.int(at.normal_color));
            s.set_flag(at.pressed, false);
            1
        }
        // the copy's text: a segment's part, a line break; then the clipboard's, and emptied
        Op::SelTextAppend => {
            let from = b as u16 as usize;
            let part: Vec<u32> = (from..from + c as u16 as usize).map(|i| s.unit(i)).collect();
            SEL_TEXT.lock().ok()?.extend(part);
            0
        }
        Op::SelTextBreak => {
            SEL_TEXT.lock().ok()?.extend([13, 10]);
            0
        }
        Op::SelTextCopy => {
            let units = std::mem::take(&mut *SEL_TEXT.lock().ok()?);
            let mut t = crate::guistrobj::GText::new(&units);
            out(Op::ClipboardSetText, t.arg());
            0
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "gamewin_tests.rs"]
mod tests;
