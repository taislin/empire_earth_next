//! PlatGUIWindow (WONLobbyPlatform.h) as a whole Rust object (R6 WON round 41): the WONAPI window on the lobby
//! surface. Its rectangle (frame included) and flags, its client rectangle (platwm.rs `client_rect`), and its
//! methods: Create (the rectangle in the surface, the root at its client size, the centring and the first show the
//! style asks for), following the surface's size, moves and resizes with their size events, show and hide with
//! the focus they move, minimize, top-most, close, focus, capture, the cursor while the pointer is inside, the
//! mouse-exit check of the timer, the repaint's dirty mark and the mouse events in client coordinates.
//!
//! The style keeps MSWindow::Create's bits: 0x01 centre, 0x02 start hidden, 0x20 no frame, 0x40 the rectangle is
//! the client area, 0x80 default position. A window without a parent fills the surface.
//!
//! The C++ class keeps the type (a Window: the WONAPI code and the manager hold it) and a host of 26 ops
//! (`EeWonPlatWinOp`: the Window base's calls, its root and events, the manager's calls, the cursor's dynamic type,
//! the platform's pointer and minimize).
//! The manager is called through the host (its C++ shell's `Call`), so no Rust reference to this window lives
//! across a call that can come back to it: each method reads and writes the fields through the raw pointer.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use crate::platwm::{EeWonPlatWinInfo, EeWonPlatWmCall};
use ee_base::plat_core::string::WChar;
use ee_won_core::handles::StateCell;

/// What the window asks of its C++ shell (`me`).
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EeWonPlatWinOp {
    /// The window has a PlatWindowManager (`GetPlatManager() != NULL`).
    HasWm = 0,
    /// The manager's `Call(a, b, c)`.
    Wm = 1,
    /// `GetMousePosition(x, y)` into `a` (two ints) -> whether the pointer is over the surface.
    Mouse = 2,
    /// `FillsSurface()`.
    Fills = 3,
    /// `HasFrame()`.
    Frame = 4,
    /// `IsPopup()`.
    Popup = 5,
    /// `GetWindowState() == WindowState_Open`.
    Open = 6,
    /// `GetStyle()`.
    Style = 7,
    /// `BaseCreate(c, d)`: Window::Create's statements on the client rectangle `a..d` (the size `c, d`).
    WindowCreate = 8,
    /// `Center(a)`.
    Center = 9,
    /// `SetIsShowing(a)`.
    Showing = 10,
    /// `PlatformShow(a)` (the virtual call).
    Show = 11,
    /// `QueueEvent(new SizeEvent(a, b, c, d))`.
    QueueSize = 12,
    /// `QueueEvent(new InputEvent(InputEvent_MouseExit))`.
    QueueExit = 13,
    /// `QueueEvent(new MouseEvent(p[0] .. p[4]))`, `a` five ints.
    QueueMouse = 14,
    /// `InvalidateRoot()`.
    InvalidateRoot = 15,
    /// `IsMouseInClientArea()`.
    MouseIn = 16,
    /// `mRoot->Contains(a, b)`.
    RootContains = 17,
    /// `mRoot->PrePaint(mOffscreenImage->GetGraphics())`.
    Paint = 18,
    /// The parent's platform window (`GetParent()->mRust`), 0 without a parent.
    ParentPlat = 19,
    /// `Window::PlatformClose()`.
    WindowClose = 20,
    /// `Window::TimerEvent(a)`.
    WindowTimer = 21,
    /// The cursor `a` when it is a PlatCursor: the system pointer shown and the cursor applied.
    ApplyCursor = 22,
    /// The manager's `GetPopupWindow()`.
    PopupWindow = 23,
    /// `PlatCursorShow(a)`.
    CursorShow = 24,
    /// `PlatWindowMinimize((PlatWindow*)a)`.
    PlatMinimize = 25,
    // ---- R6 WON GUI round 36: Window::Create's, OnPaint's and FollowPixelScale's statements
    /// `mDisplayContext = new DisplayContext(NULL)`.
    NewContext = 26,
    /// `mOffscreenImage = CreateImage(mRoot->Width(), mRoot->Height())`.
    OffscreenOfRoot = 27,
    /// The offscreen image's Rust image (`mOffscreenImage->mRust`), 0 for none.
    Offscreen = 28,
    /// `mRoot->mInvalidState != 0`.
    RootInvalid = 29,
    /// `mRoot->Paint(mOffscreenImage->GetGraphics())`.
    RootPaint = 30,
    /// A new offscreen image of `a` x `b` with the old one drawn into it at 0, 0 (the window's WinNewOffscreen).
    CopyOffscreen = 31,
    /// `mRoot->Invalidate()`.
    RootInvalidate = 32,
    /// The manager's `GetPopupFlags()`.
    PopupFlags = 33,
}

pub type EeWonPlatWinHost = fn(me: *mut c_void, op: EeWonPlatWinOp, a: isize, b: isize, c: isize, d: isize) -> isize;

/// The window's calls (`ee_won_plat_win`).
#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EeWonPlatWinCall {
    /// The destructor's: off the manager when registered.
    Destroy = 0,
    /// `Create(rect a)` (four ints).
    Create = 1,
    FollowSurface = 2,
    /// `SetPosSize(a, b, c, d)`.
    SetPosSize = 3,
    /// `GetRect(out a, b)` (four ints; b: the client area).
    GetRect = 4,
    SetTitle = 5,
    /// `PlatformSetCursor(a)`.
    SetCursor = 6,
    /// `PlatformShowNativeCursor(a)`.
    ShowNativeCursor = 7,
    /// `PlatformShow(a)`.
    Show = 8,
    /// `PlatformMinimize(a)`.
    Minimize = 9,
    /// `PlatformSetTopMost(a)`.
    SetTopMost = 10,
    Close = 11,
    SetFocus = 12,
    /// `PlatformSetMouseCapture(a)`.
    SetCapture = 13,
    IsVisible = 14,
    /// `TimerEvent(a)`.
    Timer = 15,
    /// `OnPaint()`.
    Paint = 16,
    /// `QueueMouse(a: five ints)`.
    QueueMouse = 17,
    /// The fields the manager reads into `a` (EeWonPlatWinInfo).
    Info = 18,
    /// `mRegistered = a`.
    SetRegistered = 19,
    /// `SetMinimizeOnAltTab(a)`.
    SetMinimizeOnAltTab = 20,
    /// `SetForwardKeyMsgToParent(a)`.
    SetForwardKeys = 21,
    /// `QueueMouse(a, b[0], b[1], b[2], b[3])`: the event type `a` and the four ints at `b` (the surface's x and y,
    /// the modifiers, the button or amount), as the manager hands them.
    QueueMouseAt = 22,
    /// FollowPixelScale: `a` the manager's new pixel scale's bits.
    FollowPixelScale = 23,
}

struct State {
    /// Window::mTitle (the C++ member until R6 WON GUI round 36): "Sierra App" from the constructor.
    title: Vec<WChar>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    visible: bool,
    top_most: bool,
    registered: bool,
    minimize_on_alt_tab: bool,
    forward_keys: bool,
}

/// The window's own state.
pub struct EeWonPlatWin {
    id: usize,
    me: usize,
    host: EeWonPlatWinHost,
    st: StateCell<State>,
}

impl Drop for EeWonPlatWin {
    fn drop(&mut self) {
        if let Ok(mut g) = by_id().lock() {
            g.remove(&self.id);
        }
    }
}

static NEXT_ID: AtomicUsize = AtomicUsize::new(1);

fn by_id() -> &'static Mutex<BTreeMap<usize, Weak<EeWonPlatWin>>> {
    static MAP: OnceLock<Mutex<BTreeMap<usize, Weak<EeWonPlatWin>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn from_id(id: usize) -> Option<PlatWinRef> {
    by_id().lock().ok()?.get(&id)?.upgrade().map(PlatWinRef)
}

/// Shared reference to a platform window (`Arc<EeWonPlatWin>`).
#[derive(Clone)]
pub struct PlatWinRef(Arc<EeWonPlatWin>);

impl PlatWinRef {
    /// Stable non-zero identifier for this platform window.
    pub fn id(&self) -> usize {
        self.0.id
    }

    /// A new window for the shell `me` and its host.
    pub fn new(me: *mut c_void, host: EeWonPlatWinHost) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let arc = Arc::new(EeWonPlatWin {
            id,
            me: me as usize,
            host,
            st: StateCell::new(State {
                title: "Sierra App".encode_utf16().map(|c| c as WChar).collect(),
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                visible: false,
                top_most: false,
                registered: false,
                minimize_on_alt_tab: false,
                forward_keys: false,
            }),
        });
        if let Ok(mut g) = by_id().lock() {
            g.insert(id, Arc::downgrade(&arc));
        }
        Self(arc)
    }

    /// One of the window's calls (`EeWonPlatWinCall`, its arguments as each says).
    pub fn call(&self, c: EeWonPlatWinCall, a: isize, b: isize, cc: isize, d: isize) -> isize {
        call(&self.0, c, a, b, cc, d)
    }

    /// Window::SetTitle's member assignment: the `n` units (`wchar_t`) at `units`.
    ///
    /// # Safety
    /// `units` holds `n` units (or `n` is 0).
    pub unsafe fn set_title_raw(&self, units: *const c_void, n: usize) {
        // SAFETY: the contract
        let t = if n == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(units as *const WChar, n) } };
        self.0.st.borrow_mut().title = t.to_vec();
    }

    /// The title's units (`n` gets their count); valid until the next SetTitle.
    ///
    /// # Safety
    /// `n` is writable.
    pub unsafe fn title_raw(&self, n: *mut i32) -> *const c_void {
        let s = self.0.st.borrow();
        // SAFETY: the contract
        unsafe { *n = s.title.len() as i32 };
        s.title.as_ptr() as *const c_void
    }
}

/// the classic dialog frame: a 3-pixel border and an 18-pixel caption
const FRAME_BORDER: i32 = 3;
const FRAME_CAPTION: i32 = 18;

type W<'a> = &'a EeWonPlatWin;
type Op = EeWonPlatWinOp;

fn host(w: W, op: Op, a: isize, b: isize, c: isize, d: isize) -> isize {
    // a game window's own Rust parts (R6 WON GUI round 37)
    if let Some(r) = crate::gamewin::plat_win_op(w.me as isize, op, a, b, c, d) {
        return r;
    }
    (w.host)(w.me as *mut c_void, op, a, b, c, d)
}
fn ask(w: W, op: Op) -> bool {
    host(w, op, 0, 0, 0, 0) != 0
}
fn wm(w: W, call: EeWonPlatWmCall, a: isize, b: isize) -> isize {
    // a game window's manager is called directly (R6 WON GUI round 37)
    if let Some(m) = crate::gamewin::plat_manager_of(w.me as isize) {
        return m.map_or(0, |m| m.call(call, a, b));
    }
    host(w, Op::Wm, call as isize, a, b, 0)
}
fn dirty(w: W) {
    if ask(w, Op::HasWm) {
        wm(w, EeWonPlatWmCall::SetDirty, 0, 0);
    }
}

/// `GetInfo`: the fields the manager reads.
fn info(w: W) -> EeWonPlatWinInfo {
    let (x, y, width, height, visible, top_most, registered, minimize_on_alt_tab, forward_keys) = {
        let s = w.st.borrow();
        (s.x, s.y, s.width, s.height, s.visible, s.top_most, s.registered, s.minimize_on_alt_tab, s.forward_keys)
    };
    EeWonPlatWinInfo {
        x,
        y,
        width,
        height,
        visible,
        top_most,
        registered,
        popup: ask(w, Op::Popup),
        fills: ask(w, Op::Fills),
        frame: ask(w, Op::Frame),
        open: ask(w, Op::Open),
        minimize_on_alt_tab,
        forward_keys,
    }
}

/// `GetClientRect`.
fn client(w: W) -> [i32; 4] {
    crate::platwm::client_rect(&info(w))
}

fn create(w: W, r: [i32; 4]) {
    let mgr = ask(w, Op::HasWm);
    if ask(w, Op::Fills) && mgr {
        let (sw, sh) = (wm(w, EeWonPlatWmCall::SurfaceWidth, 0, 0), wm(w, EeWonPlatWmCall::SurfaceHeight, 0, 0));
        let mut s = w.st.borrow_mut();
        (s.x, s.y, s.width, s.height) = (0, 0, sw as i32, sh as i32);
    } else {
        {
            let mut s = w.st.borrow_mut();
            (s.x, s.y, s.width, s.height) = (r[0], r[1], r[2], r[3]);
        }
        if ask(w, Op::Frame) && host(w, Op::Style, 0, 0, 0, 0) & 0x40 != 0 {
            let mut s = w.st.borrow_mut();
            s.width += 2 * FRAME_BORDER;
            s.height += 2 * FRAME_BORDER + FRAME_CAPTION;
        }
    }
    let c = client(w);
    host(w, Op::WindowCreate, c[0] as isize, c[1] as isize, c[2] as isize, c[3] as isize);
    host(w, Op::NewContext, 0, 0, 0, 0);
    host(w, Op::OffscreenOfRoot, 0, 0, 0, 0);
    if mgr {
        wm(w, EeWonPlatWmCall::Add, w.me as isize, 0);
    }
    if !ask(w, Op::Fills) {
        let style = host(w, Op::Style, 0, 0, 0, 0);
        if style & 0x01 != 0 {
            host(w, Op::Center, 1, 0, 0, 0);
        } else if style & 0x80 != 0 {
            host(w, Op::Center, 0, 0, 0, 0);
        }
    }
    if host(w, Op::Style, 0, 0, 0, 0) & 0x02 == 0 {
        host(w, Op::Showing, 1, 0, 0, 0);
        host(w, Op::Show, 1, 0, 0, 0);
    } else {
        host(w, Op::Showing, 0, 0, 0, 0);
    }
}

fn follow_surface(w: W) {
    if !ask(w, Op::Fills) || !ask(w, Op::HasWm) || !ask(w, Op::Open) {
        return;
    }
    let (sw, sh) =
        (wm(w, EeWonPlatWmCall::SurfaceWidth, 0, 0) as i32, wm(w, EeWonPlatWmCall::SurfaceHeight, 0, 0) as i32);
    {
        let mut s = w.st.borrow_mut();
        if sw == s.width && sh == s.height {
            return;
        }
        (s.x, s.y, s.width, s.height) = (0, 0, sw, sh);
    }
    host(w, Op::QueueSize, -1, -1, sw as isize, sh as isize);
    wm(w, EeWonPlatWmCall::SetDirty, 0, 0);
}

fn set_pos_size(w: W, x: i32, y: i32, mut width: i32, mut height: i32) {
    if !ask(w, Op::Open) || ask(w, Op::Fills) {
        return;
    }
    if width == -1 {
        width = w.st.borrow().width;
    }
    if height == -1 {
        height = w.st.borrow().height;
    }
    let old = client(w);
    {
        let mut s = w.st.borrow_mut();
        (s.x, s.y, s.width, s.height) = (x, y, width, height);
    }
    let new = client(w);
    if new[2] != old[2] || new[3] != old[3] {
        host(w, Op::QueueSize, -1, -1, new[2] as isize, new[3] as isize);
    }
    if new[0] != old[0] || new[1] != old[1] {
        host(w, Op::QueueSize, new[0] as isize, new[1] as isize, -1, -1);
    }
    dirty(w);
}

fn set_cursor(w: W, cursor: isize) {
    let mgr = ask(w, Op::HasWm);
    if !ask(w, Op::MouseIn) && (!mgr || wm(w, EeWonPlatWmCall::Capture, 0, 0) != w.me as isize) {
        return;
    }
    host(w, Op::ApplyCursor, cursor, 0, 0, 0);
}

fn show(w: W, on: bool) {
    let mgr = ask(w, Op::HasWm);
    {
        let mut s = w.st.borrow_mut();
        if s.visible == on {
            return;
        }
        s.visible = on;
    }
    if !mgr {
        return;
    }
    wm(w, EeWonPlatWmCall::SetDirty, 0, 0);
    let me = w.me as isize;
    if on {
        host(w, Op::InvalidateRoot, 0, 0, 0, 0);
        if !ask(w, Op::Popup) {
            wm(w, EeWonPlatWmCall::BringToFront, me, 0);
            wm(w, EeWonPlatWmCall::SetFocus, me, 0);
        }
    } else if wm(w, EeWonPlatWmCall::Focus, 0, 0) == me {
        // the parent when it is visible (R6 WON GUI round 36: the parent's own platform window read here)
        let p = host(w, Op::ParentPlat, 0, 0, 0, 0) as usize;
        let next = from_id(p).filter(|pw| pw.0.st.borrow().visible).map_or(0, |pw| pw.0.me as isize);
        wm(w, EeWonPlatWmCall::SetFocus, next, 0);
    }
}

fn timer(w: W, elapsed: isize) {
    host(w, Op::WindowTimer, elapsed, 0, 0, 0);
    if !ask(w, Op::MouseIn) || !ask(w, Op::HasWm) {
        return;
    }
    let mut p = [-100000i32, -100000];
    let mut hit = 0;
    if host(w, Op::Mouse, p.as_mut_ptr() as isize, 0, 0, 0) != 0 {
        hit = wm(w, EeWonPlatWmCall::WindowFromPoint, p[0] as isize, p[1] as isize);
    }
    let c = client(w);
    let me = w.me as isize;
    if hit == me && host(w, Op::RootContains, (p[0] - c[0]) as isize, (p[1] - c[1]) as isize, 0, 0) != 0 {
        return;
    }
    // the manager's popup window that does not want the mouse
    if hit != me {
        let popup = host(w, Op::PopupWindow, 0, 0, 0, 0);
        if popup != 0 && host(w, Op::PopupFlags, 0, 0, 0, 0) & POPUP_DONT_WANT_MOUSE != 0 && popup == hit {
            return;
        }
    }
    host(w, Op::QueueExit, 0, 0, 0, 0);
}

/// `PopupFlag_DontWantMouse`.
const POPUP_DONT_WANT_MOUSE: isize = crate::guienum::EeWonGuiPopupFlags::PopupFlag_DontWantMouse as isize;

/// FollowPixelScale (Window.cpp until R6 WON GUI round 36): an open window's offscreen image made again at the
/// manager's new pixel scale `k` with the old one drawn into it, the root invalidated and the manager dirty.
fn follow_pixel_scale(w: W, k: f32) {
    let img = host(w, Op::Offscreen, 0, 0, 0, 0) as *const crate::imgobj::EeWonImage;
    if !ask(w, Op::HasWm) || img.is_null() || !ask(w, Op::Open) {
        return;
    }
    use crate::imgobj::{ee_won_image_get, EeWonImageField as F};
    // SAFETY: the window's live offscreen image (no call out between)
    let (scale, width, height) =
        unsafe { (ee_won_image_get(img, F::Scale), ee_won_image_get(img, F::Width), ee_won_image_get(img, F::Height)) };
    if f32::from_bits(scale as u32) == k {
        return;
    }
    host(w, Op::CopyOffscreen, width as u16 as isize, height as u16 as isize, 0, 0);
    host(w, Op::RootInvalidate, 0, 0, 0, 0);
    wm(w, EeWonPlatWmCall::SetDirty, 0, 0);
}

/// One call.
fn call(w: W, c: EeWonPlatWinCall, a: isize, b: isize, cc: isize, d: isize) -> isize {
    type C = EeWonPlatWinCall;
    let read_ints = |p: isize, n: usize| -> Vec<i32> {
        // SAFETY: the caller's n ints (the call's contract)
        unsafe { std::slice::from_raw_parts(p as *const i32, n) }.to_vec()
    };
    match c {
        C::Destroy => {
            if w.st.borrow().registered && ask(w, Op::HasWm) {
                wm(w, EeWonPlatWmCall::Remove, w.me as isize, 0);
            }
        }
        C::Create => {
            let r = read_ints(a, 4);
            create(w, [r[0], r[1], r[2], r[3]]);
        }
        C::FollowSurface => follow_surface(w),
        C::SetPosSize => set_pos_size(w, a as i32, b as i32, cc as i32, d as i32),
        C::GetRect => {
            let r = if b != 0 {
                client(w)
            } else {
                let s = w.st.borrow();
                [s.x, s.y, s.width, s.height]
            };
            // SAFETY: the caller's 4 ints
            unsafe { std::slice::from_raw_parts_mut(a as *mut i32, 4) }.copy_from_slice(&r);
        }
        C::SetTitle => dirty(w),
        C::SetCursor => set_cursor(w, a),
        C::ShowNativeCursor => {
            if a != 0 {
                host(w, Op::CursorShow, 1, 0, 0, 0);
            } else if ask(w, Op::MouseIn) {
                host(w, Op::CursorShow, 0, 0, 0, 0);
            }
        }
        C::Show => show(w, a != 0),
        C::Minimize => {
            if a != 0 && ask(w, Op::Fills) && ask(w, Op::HasWm) && wm(w, EeWonPlatWmCall::PlatWindow, 0, 0) != 0 {
                let p = wm(w, EeWonPlatWmCall::PlatWindow, 0, 0);
                host(w, Op::PlatMinimize, p, 0, 0, 0);
            }
        }
        C::SetTopMost => {
            w.st.borrow_mut().top_most = a != 0;
            dirty(w);
        }
        C::Close => {
            host(w, Op::WindowClose, 0, 0, 0, 0);
            let reg = {
                let mut s = w.st.borrow_mut();
                s.visible = false;
                s.registered
            };
            if reg && ask(w, Op::HasWm) {
                wm(w, EeWonPlatWmCall::Remove, w.me as isize, 0);
            }
        }
        C::SetFocus => {
            if !ask(w, Op::HasWm) || !ask(w, Op::Open) {
                return 0;
            }
            let me = w.me as isize;
            if !ask(w, Op::Popup) {
                wm(w, EeWonPlatWmCall::BringToFront, me, 0);
            }
            wm(w, EeWonPlatWmCall::SetFocus, me, 0);
        }
        C::SetCapture => {
            if ask(w, Op::HasWm) {
                let me = w.me as isize;
                wm(w, EeWonPlatWmCall::SetCapture, if a != 0 { me } else { 0 }, 0);
            }
        }
        C::IsVisible => return isize::from(w.st.borrow().visible),
        C::Timer => timer(w, a),
        C::Paint => {
            // OnPaint: the root repainted into the offscreen image when it is invalid and there is one
            if ask(w, Op::RootInvalid) && ask(w, Op::Offscreen) {
                host(w, Op::Paint, 0, 0, 0, 0);
                host(w, Op::RootPaint, 0, 0, 0, 0);
                dirty(w);
            }
        }
        C::FollowPixelScale => follow_pixel_scale(w, f32::from_bits(a as u32)),
        C::QueueMouse => {
            let p = read_ints(a, 5);
            let (t, sx, sy, m, n) = (p[0], p[1], p[2], p[3], p[4]);
            let c = client(w);
            let q = [t, sx - c[0], sy - c[1], m, n];
            host(w, Op::QueueMouse, q.as_ptr() as isize, 0, 0, 0);
        }
        C::QueueMouseAt => {
            let p = read_ints(b, 4);
            let q = [a as i32, p[0], p[1], p[2], p[3]];
            return call(w, C::QueueMouse, q.as_ptr() as isize, 0, 0, 0);
        }
        C::Info => {
            let i = info(w);
            // SAFETY: the caller's EeWonPlatWinInfo
            unsafe { *(a as *mut EeWonPlatWinInfo) = i };
        }
        C::SetRegistered => w.st.borrow_mut().registered = a != 0,
        C::SetMinimizeOnAltTab => w.st.borrow_mut().minimize_on_alt_tab = a != 0,
        C::SetForwardKeys => w.st.borrow_mut().forward_keys = a != 0,
    }
    0
}

/// The game's window host (WindowManager.cpp's PlatWinHost until R6 WON GUI round 49): every call is the window's
/// own Rust parts' (gamewin.rs plat_win_op), so nothing is left to answer.
pub(crate) fn ee_won_plat_win_game_host(
    _: *mut c_void,
    _: EeWonPlatWinOp,
    _: isize,
    _: isize,
    _: isize,
    _: isize,
) -> isize {
    0
}

#[cfg(test)]
#[path = "platwin_tests.rs"]
mod tests;
