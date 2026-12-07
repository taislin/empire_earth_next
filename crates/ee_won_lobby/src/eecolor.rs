//! The game room's colour button and its colour chooser popup as Rust objects (R6 WONLobby round 6; the original
//! EELobbyColorButton.cpp): EELobbyColorButton (a `Button` showing one of the sixteen player colours; a click opens
//! the chooser below it, or closes it) and EELobbyColorChooser (a `Component`: the 4 x 4 swatches of the colours no
//! other player uses, the one under the mouse framed, a click choosing it). The sixteen colours (the original's
//! `gEELobbyColors`, filled from the game's player colours by the lobby's set-up) are this module's palette.
//!
//! The C++ keeps both classes (their virtuals forward here: the resource factory, the player rows' look-ups and the
//! popup machinery did not change). Every call on a component, a graphics context, the root window or the lobby is
//! one op of the host given to `ee_won_eecolor_new` (`WONLobby/EELobbyGlueHost.cpp`), the original's statements with
//! no decision between them. The chooser's taken colours come from the game's Rust object directly. The state is in
//! `Cell`s behind a shared reference: closing a popup and the button's event come back into these objects.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ops::Deref;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};

use ee_won_gui::handles::SyncCell;

use crate::eegame::{game_call, EeWonEeGameCall as GC};

/// The two objects.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeColorKind {
    Button = 0,
    Chooser = 1,
}

/// The host's ops (`a`..`f` as documented; `self` the C++ object the Rust object belongs to).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeColorOp {
    /// `((Component*)a)->Invalidate()`.
    Invalidate = 1,
    /// `((Component*)a)->Width()`.
    Width,
    /// `((Component*)a)->Height()`.
    Height,
    /// `((Button*)a)->IsDisabled()` (0 or 1).
    IsDisabled,
    /// `((Button*)a)->IsPressed()` (0 or 1).
    IsPressed,
    /// `((Component*)a)->Component::Paint(*(Graphics*)b)`.
    BasePaint,
    /// `((Graphics*)a)->SetColor(b)` (0x00rrggbb).
    SetColor,
    /// `((Graphics*)a)->SetSysColor(StandardColor_MenuBack)`.
    SetMenuBackColor,
    /// `((Graphics*)a)->FillRect(b, c, d, e)`.
    FillRect,
    /// `((Graphics*)a)->DrawRect(b, c, d, e)`.
    DrawRect,
    /// `LobbyDraw3DFrame(*(Graphics*)a, b, c, d, e, f != 0)`.
    Draw3DFrame,
    /// `LobbyDrawFrame(*(Graphics*)a, b, c, d, e, f != 0)`.
    DrawFrame,
    /// `new EELobbyColorChooser` with a reference added (the button's `SmartPtr`).
    ChooserNew,
    /// `((EELobbyColorChooser*)a)->mRust`: the chooser's Rust object.
    ChooserRust,
    /// `((Component*)a)->SetDesiredSize(b, c)`.
    SetDesiredSize,
    /// `((Component*)a)->AddListener(new ComponentListenerComp((Component*)b))`.
    AddListener,
    /// `((Component*)a)->mParent`.
    Parent,
    /// `((Component*)a)->GetRoot()->ClosePopup((Component*)b)`.
    ClosePopup,
    /// `((Component*)a)->LocalToRoot(*(int*)b, *(int*)c)`.
    LocalToRoot,
    /// `PopupParams p((Component*)b, 0x23e7, (Component*)a, c, d); p.mAvoidRect.height = a->Height();
    /// p.mAvoidRect.y = d - a->Height(); p.mInputComponent = a; a->GetRoot()->OpenPopup(p)`.
    OpenPopup,
    /// `((Component*)a)->FireEvent(100064, false)` (the player rows' colour change).
    FireColorChanged,
    /// `((Button*)a)->Button::HandleComponentEvent((ComponentEvent*)b)`.
    BaseEvent,
    /// `((Component*)a)->Component::AddedToParent()`.
    BaseAddedToParent,
    /// `((Component*)a)->Component::MouseExit()`.
    BaseMouseExit,
    /// `GetMyLobbyGame()`.
    MyGame,
    /// `((EELobbyGame*)a)->mRust`: the game's Rust object.
    GameRust,
    /// `((RefCount*)a)->Release()`.
    Release,
    // ---- R6 WON round 35: ChooserNew's and OpenPopup's statements (composed while the network core is bound)
    /// `new EELobbyColorChooser` (no reference).
    ChooserAlloc = 100,
    /// `((EELobbyColorChooser*)a)->AddRef()`.
    ChooserAddRef,
    /// `new PopupParams((Component*)b, 0x23e7, (Component*)a, c, d)` (OpenPopup's local).
    PopupNew,
    /// `((PopupParams*)b)->mAvoidRect.height = c`.
    PopupAvoidHeight,
    /// `((PopupParams*)b)->mAvoidRect.y = c`.
    PopupAvoidY,
    /// `((PopupParams*)b)->mInputComponent = (Component*)a`.
    PopupInput,
    /// `((Component*)a)->GetRoot()->OpenPopup(*(PopupParams*)b)`.
    PopupOpen,
    /// `delete (PopupParams*)b`.
    PopupFree,
}

/// The inward calls (the classes' methods and virtuals).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonEeColorCall {
    /// Button: `SetColor(a)` (0 or 1: whether it changed).
    SetColor = 1,
    /// Button: `mColor`.
    GetColor,
    /// Both: `Paint(*(Graphics*)a)`.
    Paint,
    /// Button: `HandleActivate()` (0).
    Activate,
    /// Button: `HandleComponentEvent(a)`, `b` 1 for an end of popup.
    Event,
    /// Chooser: `AddedToParent()`.
    AddedToParent,
    /// Chooser: `MouseMove(a, b)`.
    MouseMove,
    /// Chooser: `MouseDown(a, b, c)`.
    MouseDown,
    /// Chooser: `MouseExit()`.
    MouseExit,
    /// Chooser: a member: 0 `mHover`, 1 `mSelected`, 2..17 `mTaken[a - 2]`; Button: 0 `mChooser`.
    Field,
    /// Chooser: `mSelected = a`.
    SetSelected,
}

/// The host: `(object, op, a, b, c, d, e, f) -> result`.
pub type EeWonEeColorHostFn = Option<
    fn(obj: *mut c_void, op: EeWonEeColorOp, a: isize, b: isize, c: isize, d: isize, e: isize, f: isize) -> isize,
>;

/// The chooser's swatches: 4 x 4 of 20 pixels, 28 apart, 8 from the edge; its size.
const SWATCH: i32 = 20;
const PITCH: i32 = 28;
const MARGIN: i32 = 8;

/// The original `gEELobbyColors` (0x00rrggbb), replaced by the game's player colours at the lobby's set-up.
static PALETTE: [AtomicU32; 16] = {
    const fn c(v: u32) -> AtomicU32 {
        AtomicU32::new(v)
    }
    [
        c(0x0000ff),
        c(0xff0000),
        c(0xffff00),
        c(0xff00ff),
        c(0xff8800),
        c(0x008800),
        c(0x00ffff),
        c(0x880000),
        c(0x888888),
        c(0x000088),
        c(0xbbbbbb),
        c(0xdddddd),
        c(0xffff88),
        c(0x88ff88),
        c(0x8800ff),
        c(0xff8888),
    ]
};

/// Colour `i` of the palette (0..15).
pub fn palette(i: usize) -> u32 {
    PALETTE[i & 15].load(Ordering::Relaxed)
}

/// Sets the palette's first `n` colours (the lobby's set-up, `EELobbyGetPlayerColors(gEELobbyColors, 16)`).
pub(crate) fn set_palette(colors: &[u32]) {
    for (slot, &c) in PALETTE.iter().zip(colors) {
        slot.store(c, Ordering::Relaxed);
    }
}

/// The swatch under a point of the chooser, -1 in the gaps or outside (MouseMove's rule).
pub(crate) fn swatch_at(x: i32, y: i32) -> i32 {
    let mut outside = false;
    let mut x = x.wrapping_sub(MARGIN);
    if x < 0 || x % PITCH >= SWATCH {
        outside = true;
    } else {
        x /= PITCH;
    }
    let mut y = y.wrapping_sub(MARGIN);
    if y < 0 || y % PITCH >= SWATCH {
        outside = true;
    } else {
        y /= PITCH;
    }
    if outside {
        -1
    } else {
        x.wrapping_add(y.wrapping_mul(4))
    }
}

/// A colour button or a colour chooser.
pub struct EeWonEeColor {
    obj: usize,
    host: EeWonEeColorHostFn,
    kind: EeWonEeColorKind,
    /// the button's `mColor` (0..15)
    color: SyncCell<i32>,
    /// the button's `mChooser` (a held `SmartPtr`)
    chooser: SyncCell<isize>,
    /// the chooser's `mHover` and `mSelected` (-1 none)
    hover: SyncCell<i32>,
    selected: SyncCell<i32>,
    /// the chooser's `mTaken` (another player's colours)
    taken: [SyncCell<bool>; 16],
}

/// Typed shared reference to a colour button or chooser object.
#[derive(Clone)]
pub struct EeColorRef(Arc<EeWonEeColor>);

impl Deref for EeColorRef {
    type Target = EeWonEeColor;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Weak back-references to live colour objects by their component address (for `Op::ChooserRust` in tests).
static BY_COMP: Mutex<BTreeMap<usize, Weak<EeWonEeColor>>> = Mutex::new(BTreeMap::new());

impl EeColorRef {
    /// Creates a new colour button or chooser for `obj` and records a weak back-reference.
    pub fn new(obj: *mut c_void, kind: EeWonEeColorKind, host: EeWonEeColorHostFn) -> Self {
        let arc = Arc::new(EeWonEeColor::new(obj, kind, host));
        if !obj.is_null() {
            BY_COMP.lock().unwrap_or_else(|e| e.into_inner()).insert(obj as usize, Arc::downgrade(&arc));
        }
        Self(arc)
    }

    /// Releases the button's chooser and removes the component back-reference.
    pub fn free(&self) {
        let target = Arc::downgrade(&self.0);
        BY_COMP
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, w| !Weak::ptr_eq(w, &target) && w.strong_count() > 0);
        self.0.release_all();
    }
}

use EeWonEeColorOp as Op;

impl EeWonEeColor {
    pub fn new(obj: *mut c_void, kind: EeWonEeColorKind, host: EeWonEeColorHostFn) -> Self {
        Self {
            obj: obj as usize,
            host,
            kind,
            color: SyncCell::new(0),
            chooser: SyncCell::new(0),
            hover: SyncCell::new(-1),
            selected: SyncCell::new(-1),
            taken: Default::default(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn op(&self, op: Op, a: isize, b: isize, c: isize, d: isize, e: isize, f: isize) -> isize {
        if ee_won_gui::compobj::is_game() {
            if let Some(r) = game_op(op, a, b, [c, d, e, f]) {
                return r;
            }
        }
        match self.host {
            Some(h) => h(self.obj as *mut c_void, op, a, b, c, d, e, f),
            None => 0,
        }
    }

    fn op1(&self, op: Op, a: isize) -> isize {
        self.op(op, a, 0, 0, 0, 0, 0)
    }

    fn me(&self) -> isize {
        self.obj as isize
    }

    /// The chooser's Rust object (`mChooser`'s), for its selection.
    fn chooser_rust(&self) -> Option<EeColorRef> {
        let c = self.chooser.get();
        if c == 0 {
            return None;
        }
        if ee_won_gui::compobj::is_game() {
            return ee_won_eecolor_of(c as *const c_void, EeWonEeColorKind::Chooser);
        }
        let id = self.op1(Op::ChooserRust, c) as usize;
        let weak = BY_COMP.lock().unwrap_or_else(|e| e.into_inner()).get(&id)?.clone();
        weak.upgrade().map(EeColorRef)
    }

    // ---- EELobbyColorButton

    fn set_color(&self, color: i32) -> bool {
        if self.color.get() != color && (0..16).contains(&color) {
            self.color.set(color);
            self.op1(Op::Invalidate, self.me());
            return true;
        }
        false
    }

    fn button_paint(&self, g: isize) {
        self.op(Op::BasePaint, self.me(), g, 0, 0, 0, 0);
        self.op(Op::SetColor, g, palette(self.color.get() as usize) as isize, 0, 0, 0, 0);
        let w = self.op1(Op::Width, self.me());
        let h = self.op1(Op::Height, self.me());
        self.op(Op::FillRect, g, 0, 0, w, h, 0);
        if self.op1(Op::IsDisabled, self.me()) == 0 {
            let w = self.op1(Op::Width, self.me());
            let h = self.op1(Op::Height, self.me());
            let pressed = self.op1(Op::IsPressed, self.me());
            self.op(Op::Draw3DFrame, g, 0, 0, w, h, pressed);
        }
    }

    /// HandleActivate: the chooser made once; open, it closes; else it opens centred below the button.
    fn activate(&self) {
        if self.chooser.get() == 0 {
            let c = if ee_won_net::cppnet::bound() {
                chooser_new(&|op, a, b, c, d| self.op(op, a, b, c, d, 0, 0))
            } else {
                self.op1(Op::ChooserNew, 0)
            };
            let old = self.chooser.replace(c);
            if old != 0 {
                self.op1(Op::Release, old);
            }
            self.op(Op::SetDesiredSize, c, 0, 0, 0, 0, 0);
            self.op(Op::AddListener, c, self.me(), 0, 0, 0, 0);
        } else if self.op1(Op::Parent, self.chooser.get()) != 0 {
            self.op(Op::ClosePopup, self.me(), self.chooser.get(), 0, 0, 0, 0);
            return;
        }
        if let Some(rust) = self.chooser_rust() {
            rust.selected.set(-1);
        }
        let w = self.op1(Op::Width, self.me());
        let cw = self.op1(Op::Width, self.chooser.get());
        let mut x = ((w as i32).wrapping_sub(cw as i32)) / 2;
        let mut y = self.op1(Op::Height, self.me()) as i32;
        self.op(Op::LocalToRoot, self.me(), &mut x as *mut i32 as isize, &mut y as *mut i32 as isize, 0, 0, 0);
        if ee_won_net::cppnet::bound() {
            open_popup(&|op, a, b, c, d| self.op(op, a, b, c, d, 0, 0), self.me(), self.chooser.get(), x, y);
        } else {
            self.op(Op::OpenPopup, self.me(), self.chooser.get(), x as isize, y as isize, 0, 0);
        }
    }

    fn button_event(&self, event: isize, end_popup: bool) {
        if end_popup {
            let selected = self.chooser_rust().map_or(-1, |c| c.selected.get());
            if self.set_color(selected) {
                self.op1(Op::FireColorChanged, self.me());
            }
        } else {
            self.op(Op::BaseEvent, self.me(), event, 0, 0, 0, 0);
        }
    }

    // ---- EELobbyColorChooser

    fn added_to_parent(&self) {
        self.op1(Op::BaseAddedToParent, self.me());
        self.hover.set(-1);
        let game = self.op1(Op::MyGame, 0);
        if game != 0 {
            let mut taken = [false; 16];
            let handle = self.op1(Op::GameRust, game);
            game_call(handle, GC::GetTakenColors, taken.as_mut_ptr() as isize, -1, 0);
            for (t, v) in self.taken.iter().zip(taken) {
                t.set(v);
            }
        }
    }

    fn mouse_move(&self, x: i32, y: i32) {
        let hover = swatch_at(x, y);
        if hover != self.hover.get() {
            self.hover.set(hover);
            self.op1(Op::Invalidate, self.me());
        }
    }

    fn mouse_down(&self) {
        let h = self.hover.get();
        if (0..16).contains(&h) && !self.taken[h as usize].get() {
            self.selected.set(h);
            self.op(Op::ClosePopup, self.me(), self.me(), 0, 0, 0, 0);
        }
    }

    fn mouse_exit(&self) {
        self.op1(Op::BaseMouseExit, self.me());
        if self.hover.get() != -1 {
            self.hover.set(-1);
            self.op1(Op::Invalidate, self.me());
        }
    }

    fn chooser_paint(&self, g: isize) {
        self.op(Op::BasePaint, self.me(), g, 0, 0, 0, 0);
        self.op1(Op::SetMenuBackColor, g);
        let w = self.op1(Op::Width, self.me());
        let h = self.op1(Op::Height, self.me());
        self.op(Op::FillRect, g, 0, 0, w, h, 0);
        let w = self.op1(Op::Width, self.me());
        let h = self.op1(Op::Height, self.me());
        self.op(Op::DrawFrame, g, 0, 0, w, h, 0);
        let s = SWATCH as isize;
        for i in 0..16 {
            if self.taken[i].get() {
                continue;
            }
            let x = (MARGIN + PITCH * (i as i32 % 4)) as isize;
            let y = (MARGIN + PITCH * (i as i32 / 4)) as isize;
            self.op(Op::SetColor, g, palette(i) as isize, 0, 0, 0, 0);
            self.op(Op::FillRect, g, x, y, s, s, 0);
            self.op(Op::SetColor, g, 0x888888, 0, 0, 0, 0);
            self.op(Op::DrawRect, g, x, y, s, s, 0);
            if i as i32 == self.hover.get() {
                self.op(Op::Draw3DFrame, g, x, y, s, s, 0);
            }
        }
    }

    /// One inward call.
    pub fn call(&self, call: EeWonEeColorCall, a: isize, b: isize, _c: isize) -> isize {
        use EeWonEeColorCall as C;
        use EeWonEeColorKind as K;
        match (self.kind, call) {
            (K::Button, C::SetColor) => return self.set_color(a as i32) as isize,
            (K::Button, C::GetColor) => return self.color.get() as isize,
            (K::Button, C::Paint) => self.button_paint(a),
            (K::Button, C::Activate) => self.activate(),
            (K::Button, C::Event) => self.button_event(a, b != 0),
            (K::Button, C::Field) => return if a == 0 { self.chooser.get() } else { 0 },
            (K::Chooser, C::Paint) => self.chooser_paint(a),
            (K::Chooser, C::AddedToParent) => self.added_to_parent(),
            (K::Chooser, C::MouseMove) => self.mouse_move(a as i32, b as i32),
            (K::Chooser, C::MouseDown) => self.mouse_down(),
            (K::Chooser, C::MouseExit) => self.mouse_exit(),
            (K::Chooser, C::SetSelected) => self.selected.set(a as i32),
            (K::Chooser, C::Field) => {
                return match a {
                    0 => self.hover.get() as isize,
                    1 => self.selected.get() as isize,
                    2..=17 => self.taken[a as usize - 2].get() as isize,
                    _ => 0,
                }
            }
            _ => {}
        }
        0
    }

    /// The destructor: the button's chooser released (its `SmartPtr`).
    fn release_all(&self) {
        let c = self.chooser.replace(0);
        if c != 0 {
            self.op1(Op::Release, c);
        }
    }
}

/// The colour button's and chooser's layer on their Rust-made Button and Component.
fn color_layer(
    _me: isize,
    col: &EeWonEeColor,
    k: ee_won_gui::compobj::EeWonCompCall,
    [a, b, c]: [isize; 3],
    done: &mut bool,
) -> isize {
    use ee_won_gui::compobj::EeWonCompCall as K;
    use EeWonEeColorCall as C;
    let button = col.kind == EeWonEeColorKind::Button;
    match (button, k) {
        (_, K::Paint) => col.call(C::Paint, a, 0, 0),
        (true, K::HandleActivate) => isize::from(col.call(C::Activate, 0, 0, 0) != 0),
        (true, K::HandleEvent) => {
            // SAFETY: a live ComponentEvent: its record at `mEv`
            let r = unsafe {
                *((a as usize + ee_won_gui::compobj::EE_WON_COMP_EVENT_AT)
                    as *const ee_won_gui::compobj::EeWonCompEventRec)
            };
            // (`ComponentEvent_EndPopup`)
            col.call(C::Event, a, isize::from(r.kind == 30), 0)
        }
        (false, K::DesiredSize) => {
            // SAFETY: the call's two `int&`
            unsafe {
                *(a as *mut i32) = 120;
                *(b as *mut i32) = 120;
            }
            0
        }
        (false, K::MouseExit) => col.call(C::MouseExit, 0, 0, 0),
        (false, K::MouseDown) => col.call(C::MouseDown, a, b, c),
        (false, K::MouseMove) => col.call(C::MouseMove, a, b, 0),
        (false, K::AddedToParent) => col.call(C::AddedToParent, 0, 0, 0),
        _ => {
            *done = false;
            0
        }
    }
}

/// The colour object's free at its component's end: its layer popped, then the object (the chooser given back).
fn color_sub_free(c: isize, col: Arc<EeWonEeColor>) {
    ee_won_gui::compkind::pop_arc::<EeWonEeColor>(c);
    EeColorRef(col).free();
}

/// `new EELobbyColorButton` or `new EELobbyColorChooser` with its Rust object over `host` and its layer.
pub(crate) fn ee_won_eecolor_make(kind: EeWonEeColorKind, host: EeWonEeColorHostFn) -> *mut c_void {
    use ee_won_gui::compmade::{ee_won_comp_made_new, EeWonMadeClass as M};
    let c = ee_won_comp_made_new(if kind == EeWonEeColorKind::Button { M::Button } else { M::Component }, 0);
    if kind == EeWonEeColorKind::Button {
        let b = ee_won_gui::compmade::ee_won_btn_made(c);
        ee_won_gui::btnobj::ee_won_btn_call(b, ee_won_gui::btnobj::EeWonBtnCall::SetButtonFlags, 0x40, 1, 0);
    }
    let p = EeColorRef::new(c, kind, host);
    ee_won_gui::compmade::set_sub_arc(c as isize, Arc::clone(&p.0), color_sub_free);
    ee_won_gui::compkind::push_arc(c as isize, &p.0, color_layer);
    c
}

/// `new EELobbyColorButton` for the resource table's allocator.
pub(crate) fn ee_won_eecolor_new_button() -> *mut c_void {
    ee_won_eecolor_make(EeWonEeColorKind::Button, None)
}

/// The colour button's or chooser's Rust object of the component `c` when it is one of `kind`, `None` otherwise.
pub(crate) fn ee_won_eecolor_of(c: *const c_void, kind: EeWonEeColorKind) -> Option<EeColorRef> {
    let col = ee_won_gui::compmade::sub_of_arc::<EeWonEeColor>(c as isize)?;
    (col.kind == kind).then_some(EeColorRef(col))
}

/// The calls out of the compositions below: the host's op with `a`..`d`.
type Out<'a> = &'a dyn Fn(Op, isize, isize, isize, isize) -> isize;

/// ChooserNew's statements (R6 WON round 35): the chooser made, then the button's reference on it.
fn chooser_new(out: Out) -> isize {
    let c = out(Op::ChooserAlloc, 0, 0, 0, 0);
    out(Op::ChooserAddRef, c, 0, 0, 0);
    c
}

/// OpenPopup's statements: the params for the chooser at (x, y) owned by the button `me`, avoiding the button's
/// height above y, the button the input component; opened, then the local gone.
fn open_popup(out: Out, me: isize, chooser: isize, x: i32, y: i32) {
    let p = out(Op::PopupNew, me, chooser, x as isize, y as isize);
    let h = out(Op::Height, me, 0, 0, 0);
    out(Op::PopupAvoidHeight, me, p, h, 0);
    let h = out(Op::Height, me, 0, 0, 0) as i32;
    out(Op::PopupAvoidY, me, p, y.wrapping_sub(h) as isize, 0);
    out(Op::PopupInput, me, p, 0, 0);
    out(Op::PopupOpen, me, p, 0, 0);
    out(Op::PopupFree, me, p, 0, 0);
}

#[cfg(test)]
#[path = "eecolor_tests.rs"]
mod tests;

/// The ops answered in the game (R6 WON lobby/net round 44; EELobbyGlueHost.cpp's ColorHost cases): the component's
/// members and calls, the paint's Graphics calls and the game's Rust object, as the C++ host made them.
fn game_op(op: Op, a: isize, b: isize, r: [isize; 4]) -> Option<isize> {
    use crate::widgets::{gcall, kcall};
    use ee_won_gui::compmem as m;
    use ee_won_gui::compobj::EeWonCompCall as K;
    use ee_won_gui::gfxobj::EeWonGfxCall as G;
    /// `StandardColor_MenuBack`
    const MENU_BACK: i32 = 11;
    let base = |k: K, x: isize| {
        ee_won_gui::compobj::ee_won_comp_base(a as *mut c_void, k, x, 0, 0);
        0
    };
    let [c, d, e, f] = r;
    // `LobbyDraw3DFrame` / `LobbyDrawFrame(*(Graphics*)a, b, c, d, e, f != 0)`: the Windows skin's paint (mspaint.rs)
    // on the game's Graphics (its record first; EELobbyGlueHost.cpp's cases until R6 WON lobby and network round 45)
    let frame = |kind: ee_won_gui::mspaint::EeWonMsPaintKind| {
        let flags = if f != 0 { ee_won_gui::mspaint::EE_WON_MSPAINT_PRESSED } else { 0 };
        let p = ee_won_gui::mspaint::EeWonMsPaint {
            kind,
            flags,
            width: d as i32,
            height: e as i32,
            a: b as i32,
            b: c as i32,
            c: 0,
            d: 0,
            e: 0,
        };
        // SAFETY: the live Graphics (the op's) and the paint
        unsafe { ee_won_gui::gfxrun::ee_won_graphics_paint(a as *mut ee_won_gui::gfxrun::EeWonGraphics, &p) };
        0
    };
    let rect = |call: G| {
        gcall(a, call, b as i32, c as i32, d as i32, e as i32, 0);
        0
    };
    Some(match op {
        // the references (ee_won_net rc.rs, R6 WON lobby and network round 44)
        Op::Release | Op::ChooserAddRef => return crate::hostops::rc(op == Op::ChooserAddRef, a),
        Op::Invalidate => {
            kcall(a, K::Invalidate, 0, 0);
            0
        }
        // the chooser's popup params (`PopupParams`, the window manager's record: EELobbyGlueHost.cpp's cases until
        // R6 WON round 53): `new PopupParams(b, 0x23e7, a, c, d)`, its avoid rectangle's height and y, its input
        // component, `delete`
        Op::PopupNew => {
            let p = ee_won_gui::wmobj::EeWonWmPopup {
                popup: b,
                owner: a,
                flags: 0x23e7,
                x: c as i32,
                y: d as i32,
                ..Default::default()
            };
            Box::into_raw(Box::new(p)) as isize
        }
        Op::PopupAvoidHeight | Op::PopupAvoidY | Op::PopupInput | Op::PopupFree => {
            let p = b as *mut ee_won_gui::wmobj::EeWonWmPopup;
            // SAFETY: params PopupNew made (freed once, by PopupFree)
            unsafe {
                match op {
                    Op::PopupAvoidHeight => (*p).avoid.h = c as i32,
                    Op::PopupAvoidY => (*p).avoid.y = c as i32,
                    Op::PopupInput => (*p).input = a,
                    _ => drop(Box::from_raw(p)),
                }
            }
            0
        }
        Op::Draw3DFrame => frame(ee_won_gui::mspaint::EeWonMsPaintKind::Frame3D),
        Op::DrawFrame => frame(ee_won_gui::mspaint::EeWonMsPaintKind::Frame),
        // `((Component*)a)->AddListener(new ComponentListenerComp((Component*)b))` (listenobj.rs's listener)
        Op::AddListener => {
            kcall(a, K::AddListener, ee_won_gui::listenobj::ee_won_listener_comp(b as *mut c_void) as isize, 0);
            0
        }
        Op::Width => m::width(a) as isize,
        Op::Height => m::height(a) as isize,
        Op::IsDisabled => m::is_disabled(a) as isize,
        // `((Button*)a)->IsPressed()`: the Rust button's flag 0x20
        Op::IsPressed => {
            use ee_won_gui::btnobj::{EeWonBtnCall, EeWonBtnField, EeWonButton};
            use ee_won_gui::registry::lookup;
            let btn = lookup::<EeWonButton>(a)?;
            ((btn.call(EeWonBtnCall::GetField, EeWonBtnField::Flags as isize, 0, 0) & 0x20) != 0) as isize
        }
        Op::BasePaint => base(K::Paint, b),
        Op::BaseEvent => base(K::HandleEvent, b),
        Op::BaseAddedToParent => base(K::AddedToParent, 0),
        Op::BaseMouseExit => base(K::MouseExit, 0),
        Op::SetColor => {
            gcall(a, G::SetColor, b as i32, 0, 0, 0, 0);
            0
        }
        Op::SetMenuBackColor => {
            gcall(a, G::SetSysColor, MENU_BACK, 0, 0, 0, 0);
            0
        }
        Op::FillRect => rect(G::FillRect),
        Op::DrawRect => rect(G::DrawRect),
        Op::SetDesiredSize => {
            kcall(a, K::SetDesiredSize, b as i32 as isize, c as i32 as isize);
            0
        }
        Op::Parent => m::parent(a),
        Op::LocalToRoot => {
            kcall(a, K::LocalToRoot, b, c);
            0
        }
        // `Fn2F5380(100064, 0)`: `FireEvent(100064, false)`
        Op::FireColorChanged => {
            kcall(a, K::FireEvent, 100064, 0);
            0
        }
        // the chooser's Rust object, its making and the popup's open and close (EELobbyGlueHost.cpp's ColorHost
        // until R6 WON round 54): `ee_won_eecolor_of(a, Chooser)`, `new EELobbyColorChooser`,
        // `a->GetRoot()->OpenPopup(*(PopupParams*)b)` and `a->GetRoot()->ClosePopup(b)`
        Op::ChooserRust => {
            if ee_won_eecolor_of(a as *const c_void, EeWonEeColorKind::Chooser).is_some() {
                a
            } else {
                0
            }
        }
        Op::ChooserAlloc => ee_won_eecolor_make(EeWonEeColorKind::Chooser, None) as isize,
        // SAFETY: the op's live params (OpenPopup's)
        Op::PopupOpen => {
            return ee_won_gui::gamewin::open_popup(a, unsafe { *(b as *const ee_won_gui::wmobj::EeWonWmPopup) })
        }
        Op::ClosePopup => return ee_won_gui::gamewin::end_popup(b),
        Op::GameRust => crate::modelobj::shell_ee(a),
        // `GetMyLobbyGame()`
        Op::MyGame => crate::lobbyprv::ee_won_lobbyprv_staging_slot(0) as isize,
        _ => return None,
    })
}
