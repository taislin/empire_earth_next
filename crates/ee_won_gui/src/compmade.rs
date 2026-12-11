//! Components Rust makes (R6 WON GUI round 46: the C++ hosts' `new Component`, `new LayoutPoint`, `new Container`,
//! `new Button` and `new TabBar`): a C++ RefCount without a vtable laid out as the class (compmem.rs's block after
//! RefCount's head, then the class's members), its class the kind in RefCount's padding, as round 44's events. C++
//! reads and calls it as the class (none of them has a virtual but the destructor, round 45's component handle);
//! `RefCount::Release` gives its last reference to `ee_won_gstr_free`, which frees it here by its kind (the class's
//! destructors' statements, most derived first). A C++ `dynamic_cast` of a component that may be one of these is
//! `WONCompCast` (WONLobbyGUI.h), which asks `ee_won_comp_made_is`.

use std::any::Any;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

use ee_won_core::handles::Handle;

use crate::compmem::EeWonCompMembers;
use crate::compobj::{ee_won_comp_extra_free, EeWonCompCall as K, EeWonCompExtraData};

/// The class of a Rust-made component (its kind as a Rust RefCount: guistrobj.rs's texts are 0, ..., compobj.rs's
/// component events 5).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonMadeClass {
    /// not a Rust-made component's class (a C++ class's `WONCompCast` asks with it: never one)
    None = 0,
    Component = 6,
    LayoutPoint = 7,
    Container = 8,
    Button = 9,
    TabBar = 10,
    /// `ScrollAreaViewport` (R6 WON GUI round 49): a container, its scroll area in its Rust container
    Viewport = 14,
    /// `ScrollbarScroller` (round 49): a container, its Rust scroller in `mRust` (the tail's first word)
    Scroller = 15,
    /// `ListAreaToolTip` (round 49): `mListArea` and `mItem` (held) in the tail
    Tip = 16,
    /// `RectangleComponent` (round 49): `mSolidColor`, `mOutlineColor` in the tail, its paint layer
    Rectangle = 20,
    /// `RectangleComponent3D` (round 49): the solid, light and dark colours, `mThickness` and `mUp` in the tail, its
    /// paint layer
    Rectangle3D = 21,
    /// `ImageComponent` (round 49): `mImage` (held), `mTile`, `mStretch` in the tail, its paint layer
    Image = 22,
    /// `Label` (round 49): `mWrappedText` (held), `mBackground` (its record, image and component held) and `mRust`
    /// in the tail
    Label = 23,
    /// `Splitter` (round 49): a container, its Rust splitter in `mRust` (the tail's first word)
    Splitter = 24,
    /// `MultiListHeader` (round 49): a container, its Rust header in `mHead` (the tail's first word)
    MultiListHeader = 25,
    /// `TextArea` (R6 WON GUI round 50): ScrollArea's and TextArea's members in the tail (`text_at`)
    TextArea = 26,
    /// (a query only, `WONMadeCast(c, ScrollArea)`: a Rust-made class derived from ScrollArea)
    ScrollArea = 27,
    /// `ListArea` (R6 WON GUI round 51): ScrollArea's and ListArea's members in the tail (`list_at`)
    ListArea = 28,
    /// `MultiListArea` (round 51): a list, its Rust multi-column list in the tail's `SUB`
    MultiListArea = 29,
    /// `TreeArea` (round 51): a list, its Rust tree in the tail's `SUB`
    TreeArea = 30,
    /// `PopupMenu` (round 51): a list, its Rust menu in the tail's `SUB`
    PopupMenu = 31,
    /// `InputBox` (round 51): its members in the tail (`input_at`), a shell kind's Rust shell after them
    InputBox = 48,
    /// `Scrollbar` (round 51): a container, its Rust bar in the tail's first word (a shell kind's Rust shell after it)
    Scrollbar = 49,
    /// `ComboBox` (round 51): a container, its parts (`mEdit`, `mButton`, `mListBox`, `mListArea`, held) and its Rust
    /// combo box in the tail (a shell kind's Rust shell after them)
    ComboBox = 50,
    /// `TabCtrl` (round 51): a container, `mContainerLayout` (held) and its Rust control in the tail (a shell kind's
    /// Rust shell after them)
    TabCtrl = 51,
    /// `MSButtonBase` (R6 WON round 52): a button, `mText` (the wrapped text, held) and its Rust MS button in the
    /// tail after `mBtn` (`ms_at`), a shell kind's Rust shell after them
    MsButton = 52,
    /// `WONButton` (round 52): a button, its Rust WONButton after `mBtn`, the kind's Rust shell after it
    WonButton = 53,
    /// `Dialog` (round 52): a container, its Rust dialog in the tail's first word (a shell kind's Rust shell after it)
    Dialog = 54,
    /// `ImageButton` (R6 WON round 52): a button, its five images (held) and the stretch flag after `mBtn` as the
    /// class laid them out (`EE_WON_IMAGE_BUTTON_IMAGES_AT`), its layer; the lobby's caption and cross-promotion
    /// buttons are its subclass object (`sub_at`)
    ImageButton = 55,
    /// `RootContainer` (R6 WON round 52): a container, `mWindow` and its Rust root (`mRootObj`) in the tail
    Root = 63,
    /// `BrowserComponent` (R6 WON round 52): a container, `mHTMLView` (held) and its Rust record (`mRust`) in the
    /// tail, its layer
    Browser = 73,
    /// `ScreenContainer` (R6 WON round 56): a container with `mCurScreen` (borrowed, at `tail[0]`)
    ScreenContainer = 75,
}

/// The words of a Rust-made component after Component's: its class's members (an input box's sixteen and its
/// shell the most).
const TAIL: usize = 17;

// the classes are their RefCount kinds (ee_won_net rckind.rs numbers every Rust-made RefCount)
const _: () = {
    use ee_won_net::rckind::EeWonRcKind as K;
    assert!(EeWonMadeClass::Component as u32 == K::Component.raw());
    assert!(EeWonMadeClass::LayoutPoint as u32 == K::LayoutPoint.raw());
    assert!(EeWonMadeClass::Container as u32 == K::Container.raw());
    assert!(EeWonMadeClass::Button as u32 == K::Button.raw());
    assert!(EeWonMadeClass::TabBar as u32 == K::TabBar.raw());
    assert!(EeWonMadeClass::Viewport as u32 == K::Viewport.raw());
    assert!(EeWonMadeClass::Scroller as u32 == K::Scroller.raw());
    assert!(EeWonMadeClass::Tip as u32 == K::Tip.raw());
    assert!(EeWonMadeClass::Rectangle as u32 == K::Rectangle.raw());
    assert!(EeWonMadeClass::Rectangle3D as u32 == K::Rectangle3D.raw());
    assert!(EeWonMadeClass::Image as u32 == K::Image.raw());
    assert!(EeWonMadeClass::Label as u32 == K::Label.raw());
    assert!(EeWonMadeClass::Splitter as u32 == K::Splitter.raw());
    assert!(EeWonMadeClass::MultiListHeader as u32 == K::MultiListHeader.raw());
    assert!(EeWonMadeClass::TextArea as u32 == K::TextArea.raw());
    assert!(EeWonMadeClass::ScrollArea as u32 == K::ScrollArea.raw());
    assert!(EeWonMadeClass::ListArea as u32 == K::ListArea.raw());
    assert!(EeWonMadeClass::MultiListArea as u32 == K::MultiListArea.raw());
    assert!(EeWonMadeClass::TreeArea as u32 == K::TreeArea.raw());
    assert!(EeWonMadeClass::PopupMenu as u32 == K::PopupMenu.raw());
    assert!(EeWonMadeClass::InputBox as u32 == K::InputBox.raw());
    assert!(EeWonMadeClass::Scrollbar as u32 == K::Scrollbar.raw());
    assert!(EeWonMadeClass::ComboBox as u32 == K::ComboBox.raw());
    assert!(EeWonMadeClass::TabCtrl as u32 == K::TabCtrl.raw());
    assert!(EeWonMadeClass::MsButton as u32 == K::MsButton.raw());
    assert!(EeWonMadeClass::WonButton as u32 == K::WonButton.raw());
    assert!(EeWonMadeClass::Dialog as u32 == K::Dialog.raw());
    assert!(EeWonMadeClass::ImageButton as u32 == K::ImageButton.raw());
    assert!(EeWonMadeClass::Root as u32 == K::Root.raw());
    assert!(EeWonMadeClass::Browser as u32 == K::Browser.raw());
    assert!(EeWonMadeClass::ScreenContainer as u32 == K::ScreenContainer.raw());
};

/// A Rust-made component: the vtable pointer (NULL), the count, the class, Component's members, and its class's
/// members (Button's `mBtn`, TabBar's `mBar`, ...; unused for the others).
#[repr(C)]
struct Made {
    vtable: *const c_void,
    refs: i32,
    class: u32,
    m: EeWonCompMembers,
    tail: [isize; TAIL],
}
const _: () = assert!(std::mem::offset_of!(Made, m) == crate::compmem::EE_WON_COMP_MEMBERS_AT);
const _: () = assert!(std::mem::offset_of!(Made, tail) == crate::records::EE_WON_COMPONENT_SIZE);

fn class_of(c: isize) -> EeWonMadeClass {
    if c == 0 {
        return EeWonMadeClass::None;
    }
    // SAFETY: a live component (the callers' contract): its first word is its vtable pointer
    if unsafe { *(c as *const usize) } != 0 {
        return EeWonMadeClass::None;
    }
    // SAFETY: a Rust RefCount: the kind after the count
    let k = unsafe { (*(c as *const Made)).class };
    use EeWonMadeClass as M;
    [
        M::Component,
        M::LayoutPoint,
        M::Container,
        M::Button,
        M::TabBar,
        M::Viewport,
        M::Scroller,
        M::Tip,
        M::Rectangle,
        M::Rectangle3D,
        M::Image,
        M::Label,
        M::Splitter,
        M::MultiListHeader,
        M::TextArea,
        M::ListArea,
        M::MultiListArea,
        M::TreeArea,
        M::PopupMenu,
        M::InputBox,
        M::Scrollbar,
        M::ComboBox,
        M::TabCtrl,
        M::MsButton,
        M::WonButton,
        M::Dialog,
        M::ImageButton,
        M::Root,
        M::Browser,
        M::ScreenContainer,
    ]
    .into_iter()
    .find(|m| *m as u32 == k)
    .unwrap_or(M::None)
}

/// Whether the Rust RefCount `p` (one with no vtable) is a Rust-made component (guistrobj.rs's free asks).
pub(crate) fn is_made(kind: u32) -> bool {
    (EeWonMadeClass::Component as u32..=EeWonMadeClass::TabBar as u32).contains(&kind)
        || (EeWonMadeClass::Viewport as u32..=EeWonMadeClass::Tip as u32).contains(&kind)
        || (EeWonMadeClass::Rectangle as u32..=EeWonMadeClass::TextArea as u32).contains(&kind)
        || (EeWonMadeClass::ListArea as u32..=EeWonMadeClass::PopupMenu as u32).contains(&kind)
        || kind == EeWonMadeClass::InputBox as u32
        || (EeWonMadeClass::Scrollbar as u32..=EeWonMadeClass::ImageButton as u32).contains(&kind)
        || kind == EeWonMadeClass::Root as u32
        || kind == EeWonMadeClass::Browser as u32
        || kind == EeWonMadeClass::ScreenContainer as u32
}

/// Whether `k` is a Rust-made button (Button or a class derived from it).
fn is_button(k: EeWonMadeClass) -> bool {
    matches!(
        k,
        EeWonMadeClass::Button | EeWonMadeClass::MsButton | EeWonMadeClass::WonButton | EeWonMadeClass::ImageButton
    )
}

/// Whether `k` is a Rust-made list (ListArea or a class derived from it).
fn is_list(k: EeWonMadeClass) -> bool {
    use EeWonMadeClass as M;
    matches!(k, M::ListArea | M::MultiListArea | M::TreeArea | M::PopupMenu)
}

/// Whether `k` is a Rust-made class with a Rust container (Container or a class derived from it).
fn is_container(k: EeWonMadeClass) -> bool {
    use EeWonMadeClass as M;
    is_list(k)
        || matches!(
            k,
            M::Container
                | M::TabBar
                | M::Viewport
                | M::Scroller
                | M::Scrollbar
                | M::ComboBox
                | M::TabCtrl
                | M::Splitter
                | M::MultiListHeader
                | M::TextArea
                | M::Dialog
                | M::Root
                | M::Browser
                | M::ScreenContainer
        )
}

/// Whether the component `c` is a Rust-made one of class `class` or of a class derived from it (`dynamic_cast` on
/// it: a Button and a TabBar are Components, a TabBar a Container, a LayoutPoint a Component).
pub fn ee_won_comp_made_is(c: *const c_void, class: EeWonMadeClass) -> bool {
    use EeWonMadeClass as M;
    let k = class_of(c as isize);
    match class {
        M::None => false,
        M::Component => k != M::None,
        M::Container => is_container(k),
        M::ScrollArea => k == M::TextArea || is_list(k),
        M::ListArea => is_list(k),
        M::Button => is_button(k),
        _ => k == class,
    }
}

fn tail_get(c: isize, i: usize) -> isize {
    // SAFETY: `c` is a live `Made` component and `i < TAIL`
    unsafe { (*(c as *const Made)).tail[i] }
}

fn tail_set(c: isize, slot: (usize, isize)) {
    // SAFETY: `c` is a live `Made` component and `slot.0 < TAIL`
    unsafe { (*(c as *mut Made)).tail[slot.0] = slot.1 };
}

fn tail_write<T>(c: isize, i: usize, v: T) {
    // SAFETY: `c` is a live `Made` component and `tail[i..]` fits `T`
    unsafe { std::ptr::write(tail_at(c, i) as *mut T, v) };
}

fn set_ct(c: isize, id: isize) {
    // SAFETY: `c` is a live `Made` component
    unsafe { (*(c as *mut Made)).m.ct = id };
}

fn comp_call(c: isize, k: K, args: [isize; 3]) -> isize {
    // SAFETY: `c` is a live `Made` component
    unsafe { crate::compobj::ee_won_comp_call(c as *mut c_void, crate::compobj::host(), k, args[0], args[1], args[2]) }
}

fn wrapt_call(w: isize, op: crate::guihost::EeWonWbText, arg: isize) -> isize {
    // SAFETY: `w` is a live wrapped text created by `ee_won_wrapt_new`
    unsafe { crate::wrapobj::ee_won_wrapt_call(w as *mut c_void, op, arg) }
}

/// A new component of `class` (no reference yet), Component's constructor's statements, then its class's.
fn make(class: EeWonMadeClass) -> isize {
    let m = Box::into_raw(Box::new(Made {
        vtable: std::ptr::null(),
        refs: 0,
        class: class as u32,
        m: EeWonCompMembers::default(),
        tail: [0; TAIL],
    }));
    m as isize
}

/// A new component of the plain class `k` (a config's allocator; no reference yet): a Component for any other.
pub(crate) fn new_of(k: EeWonMadeClass) -> isize {
    match k {
        EeWonMadeClass::LayoutPoint => new_layout_point(),
        EeWonMadeClass::Container => new_container(),
        EeWonMadeClass::Rectangle => new_rectangle(),
        EeWonMadeClass::Rectangle3D => new_rectangle_3d(true, 2),
        EeWonMadeClass::Image => new_image_component(0, false),
        EeWonMadeClass::Label => new_label(),
        EeWonMadeClass::Splitter => new_splitter(),
        EeWonMadeClass::MultiListHeader => new_multi_header(),
        EeWonMadeClass::TextArea => new_text_area(),
        EeWonMadeClass::ListArea | EeWonMadeClass::TreeArea => new_list_area(k, 0),
        EeWonMadeClass::MultiListArea => new_list_area(k, 1),
        EeWonMadeClass::InputBox => new_input_box(),
        EeWonMadeClass::ComboBox => new_combo_box(),
        EeWonMadeClass::TabCtrl => new_tab_ctrl(),
        EeWonMadeClass::Button => new_button(),
        EeWonMadeClass::MsButton => new_ms_button(),
        EeWonMadeClass::Dialog => new_dialog(),
        EeWonMadeClass::ImageButton => new_image_button(),
        EeWonMadeClass::Browser => new_browser(),
        EeWonMadeClass::ScreenContainer => new_screen_container(),
        _ => new_component(),
    }
}

/// `new Component`.
pub(crate) fn new_component() -> isize {
    make(EeWonMadeClass::Component)
}

/// `new LayoutPoint` (left, top, width and height 0: `SetPosSize(0, 0, 0, 0)`).
pub(crate) fn new_layout_point() -> isize {
    let c = make(EeWonMadeClass::LayoutPoint);
    let s = [0i32, 0];
    comp_call(c, K::SetPosSize, [0, 0, s.as_ptr() as isize]);
    c
}

/// Container's constructor on the new component `c` (the Rust container: no host in the game, every op its own).
fn container(c: isize) {
    let ct = crate::ctobj::ContainerRef::make(c as *mut c_void, None, None, false);
    let id = ct.id();
    attach_widget(c, ct.into_arc());
    set_ct(c, id);
}

/// `new Container`.
pub(crate) fn new_container() -> isize {
    let c = make(EeWonMadeClass::Container);
    container(c);
    c
}

/// `new Button` (the Rust button: its click sound its own, no host in the game).
pub(crate) fn new_button() -> isize {
    let c = make(EeWonMadeClass::Button);
    let b = crate::btnobj::ee_won_btn_make(c as *mut c_void, None);
    tail_set(c, (0, b.raw() as isize));
    c
}

/// The words of a Rust-made `MSButtonBase` after Component's (records.rs's offsets, asserted below).
mod ms_at {
    /// `Button::mBtn`
    pub const BTN: usize = 0;
    /// `mText` (held)
    pub const TEXT: usize = 1;
    /// the shell kind's Rust shell
    pub const SHELL: usize = 3;
}
const _: () = assert!(
    crate::records::EE_WON_COMPONENT_SIZE + 8 * ms_at::TEXT == crate::records::EE_WON_MS_BUTTON_TEXT_AT
        && ms_at::SHELL < TAIL
);
/// A Rust-made WONButton's kind's Rust shell (after `mBtn`); a Rust-made Dialog's shell (after its Rust dialog).
const WON_BUTTON_SHELL: usize = 2;
const DIALOG_SHELL: usize = 1;

/// `new MSButtonBase` (0x2fe6e0): a button, then `mText = new WrappedText` and its Rust MS button; the text unwrapped
/// in the MSButton font, its paint layer. No reference to it yet.
pub(crate) fn new_ms_button() -> isize {
    let c = make(EeWonMadeClass::MsButton);
    let comp = c as *mut c_void;
    let b = crate::btnobj::ee_won_btn_make(comp, None);
    let w = crate::wrapobj::ee_won_wrapt_new() as isize;
    crate::gamewin::rf(w, true);
    let msb = crate::msbtnobj::MsBtnRef::new(comp, None);
    attach_widget(c, msb.into_arc());
    tail_set(c, (ms_at::BTN, b.raw() as isize));
    tail_set(c, (ms_at::TEXT, w));
    use crate::guihost::EeWonWbText as T;
    wrapt_call(w, T::SetWrap, 0);
    if let Some(f) = crate::gamefwd::named_font("MSButton") {
        wrapt_call(w, T::SetFont, f);
    }
    crate::compkind::ee_won_paint_layer_push(comp, crate::compkind::EeWonPaintLayer::MsText);
    c
}

/// `new WONButton(kind)`: a button, its Rust WONButton (8/4 text pads, centred text, ...), the button flag 1 and focus
/// wanted; the kind's Rust shell over `host` follows (`set_shell`). No reference to it yet.
fn new_won_button() -> isize {
    let c = make(EeWonMadeClass::WonButton);
    let comp = c as *mut c_void;
    let b = crate::btnobj::ee_won_btn_make(comp, None);
    let wb = crate::wonbtnobj::WonBtnRef::new(comp, None);
    attach_widget(c, wb.into_arc());
    tail_set(c, (0, b.raw() as isize));
    crate::btnobj::ee_won_btn_call(b, crate::btnobj::EeWonBtnCall::SetButtonFlags, 1, 1, 0);
    crate::compobj::comp().set_flags(c, crate::compobj::EE_WON_COMP_FLAG_WANT_FOCUS, true);
    c
}

/// `new Dialog` (0x2f7910): a container, its Rust dialog (focusable, grabbing its background). No reference yet.
pub(crate) fn new_dialog() -> isize {
    let c = make(EeWonMadeClass::Dialog);
    container(c);
    let ct = crate::compmem::get(c).ct;
    let d = crate::dialogobj::DlgRef::make(c as *mut c_void, None, ct);
    attach_widget(c, d.into_arc());
    c
}

/// `new ScreenContainer`: a container with `mCurScreen` (borrowed, `tail[0]`) cleared. No reference yet.
pub(crate) fn new_screen_container() -> isize {
    let c = make(EeWonMadeClass::ScreenContainer);
    container(c);
    c
}

/// `new BrowserComponent`: a container, its Rust record (it makes the view: an empty, word-wrapped, read-only text
/// area) and its layer. No reference yet.
pub(crate) fn new_browser() -> isize {
    let c = make(EeWonMadeClass::Browser);
    container(c);
    let wchar = if cfg!(windows) { 2 } else { 4 };
    let b = crate::browserobj::BrowserRef::new(c as *mut c_void, None, wchar);
    attach_widget(c, b.into_arc());
    crate::compkind::ee_won_paint_layer_push(c as *mut c_void, crate::compkind::EeWonPaintLayer::Browser);
    c
}

/// A Rust-made browser's view (`mHTMLView`, a Rust-made text area; NULL for any other component).
pub fn ee_won_browser_made_view(c: *const c_void) -> *mut c_void {
    if class_of(c as isize) != EeWonMadeClass::Browser {
        return std::ptr::null_mut();
    }
    tail_get(c as isize, 0) as *mut c_void
}

/// `new ImageButton` (0x2f7d70): a button with no images, stretching off, its flags (button flag 1, focus, no tab
/// focus) and its layer (its size and paint, btnobj.rs imgbtn_layer). No reference yet.
pub(crate) fn new_image_button() -> isize {
    let c = make(EeWonMadeClass::ImageButton);
    let b = crate::btnobj::ee_won_btn_make(c as *mut c_void, None);
    tail_set(c, (0, b.raw() as isize));
    crate::btnobj::btn_image_init(b, c as *mut c_void);
    c
}
/// The first of a Rust-made image button's images (`mImages`, five held words) and its stretch flag in its tail.
const IMAGE_BUTTON_IMAGES: usize = 1;
const IMAGE_BUTTON_SUB: usize = IMAGE_BUTTON_IMAGES + 6;
const _: () = assert!(
    crate::records::EE_WON_COMPONENT_SIZE + 8 * IMAGE_BUTTON_IMAGES == crate::records::EE_WON_IMAGE_BUTTON_IMAGES_AT
        && IMAGE_BUTTON_SUB + 1 < TAIL
);

/// `new RootContainer(window)`: a container with `mWindow` and its Rust root, the arrow cursor, flags 0x8 and
/// 0x40000 (window dragging) and tab focus kept inside. No reference yet.
pub(crate) fn new_root(window: isize) -> isize {
    let c = make(EeWonMadeClass::Root);
    container(c);
    let ct = crate::compmem::get(c).ct;
    let r = crate::rootobj::RootRef::new(c as *mut c_void, None, ct);
    attach_widget(c, r.into_arc());
    tail_set(c, (0, window));
    let k = crate::compobj::comp();
    k.call(c, crate::compobj::EeWonCompCall::SetDefaultCursor, crate::cursorobj::ee_won_cursor_standard(0), 0, 0);
    k.set_flags(c, 0x8 | 0x40000, true);
    use crate::ctobj::{ct_call, EeWonCtCall, EeWonCtField};
    ct_call(ct, EeWonCtCall::SetField, EeWonCtField::IsolateTabFocus as isize, 1, 0);
    c
}

/// `new TabBar(ctrl)`.
pub(crate) fn new_tab_bar(ctrl: isize) -> isize {
    let c = make(EeWonMadeClass::TabBar);
    container(c);
    let ct = crate::compmem::get(c).ct;
    let bar = crate::tabobj::TabBarRef::new(c as *mut c_void, None, ct, ctrl);
    attach_widget(c, bar.into_arc());
    c
}

/// `new ScrollAreaViewport(area)`: a container whose scroll area is `area`, with its paint layer (gamehost.rs
/// viewport_layer).
pub(crate) fn new_viewport(area: isize) -> isize {
    let c = make(EeWonMadeClass::Viewport);
    container(c);
    let ct = crate::compmem::get(c).ct;
    crate::ctobj::ct_call(ct, crate::ctobj::EeWonCtCall::SetViewportArea, area, 0, 0);
    crate::compkind::ee_won_paint_layer_push(c as *mut c_void, crate::compkind::EeWonPaintLayer::Viewport);
    c
}

/// `new ScrollbarScroller`: a container with its Rust scroller (no scroll area, both conditions Enable; no host).
pub(crate) fn new_scrollbar_scroller() -> isize {
    let c = make(EeWonMadeClass::Scroller);
    container(c);
    let s = crate::scrollerobj::ScrollerRef::new(c as *mut c_void, None);
    attach_widget(c, s.into_arc());
    c
}

/// `new Scrollbar(vertical)` (0x305e10): a container with its Rust bar (the line steps 10, the page step 50, a
/// resizing thumb of at least 10; no host).
fn new_scrollbar(vertical: bool) -> isize {
    let c = make(EeWonMadeClass::Scrollbar);
    container(c);
    let b = crate::barobj::BarRef::new(c as *mut c_void, None, vertical);
    attach_widget(c, b.into_arc());
    c
}

/// `new ComboBox` (the Rust combo box: focus wanted, input to its children, the list hidden, a 200 x 150 list box;
/// its parts read in place and made by its host's cases, gamehost.rs).
fn new_combo_box() -> isize {
    let c = make(EeWonMadeClass::ComboBox);
    container(c);
    let ct = crate::compmem::get(c).ct;
    let b = crate::comboobj::ComboRef::make(c as *mut c_void, None, ct);
    attach_widget(c, b.into_arc());
    c
}
/// A made ComboBox's four parts precede this index; TabCtrl's shell follows its layout slot.
const COMBO_RUST: usize = 4;
const TAB_RUST: usize = 1;

/// `new TabCtrl` (5-pixel padding, no tabs: the Rust control makes its tab bars and their containers).
fn new_tab_ctrl() -> isize {
    let c = make(EeWonMadeClass::TabCtrl);
    container(c);
    let ct = crate::compmem::get(c).ct;
    let tab = crate::tabobj::TabCtrlRef::new(c as *mut c_void, None, ct);
    let arc = tab.into_arc();
    attach_widget(c, arc.clone());
    arc.make_parts();
    c
}

/// `new ListAreaToolTip(area)`: the list area (borrowed), no item, its paint layer (gamehost.rs tip_layer).
pub(crate) fn new_tip(area: isize) -> isize {
    let c = make(EeWonMadeClass::Tip);
    tail_set(c, (0, area));
    crate::compkind::ee_won_paint_layer_push(c as *mut c_void, crate::compkind::EeWonPaintLayer::Tip);
    c
}

/// `new RectangleComponent`: no fill, no outline (-1 both), its paint layer (gamehost.rs rect_layer).
pub(crate) fn new_rectangle() -> isize {
    let c = make(EeWonMadeClass::Rectangle);
    tail_write(c, 0, [-1i32, -1]);
    crate::compkind::ee_won_paint_layer_push(c as *mut c_void, crate::compkind::EeWonPaintLayer::Rectangle);
    c
}

/// The members of a `RectangleComponent3D` after Component's (WONLobbyRoomServer.h).
#[repr(C)]
pub(crate) struct Rect3D {
    pub solid: i32,
    pub light: i32,
    pub dark: i32,
    pub thickness: i32,
    pub up: bool,
}
const _: () = assert!(std::mem::size_of::<Rect3D>() <= 3 * std::mem::size_of::<isize>());

/// `new RectangleComponent3D(up, thickness)`: unfilled, the scheme's highlight and shadow (`GetColorRef` of
/// StandardColor_3DHilight and _3DShadow), its paint layer (gamehost.rs rect3d_layer).
pub(crate) fn new_rectangle_3d(up: bool, thickness: i32) -> isize {
    let c = make(EeWonMadeClass::Rectangle3D);
    let r = Rect3D { solid: -1, light: 0x80000002u32 as i32, dark: 0x80000003u32 as i32, thickness, up };
    tail_write(c, 0, r);
    crate::compkind::ee_won_paint_layer_push(c as *mut c_void, crate::compkind::EeWonPaintLayer::Rectangle3D);
    c
}

/// `new ImageComponent(image, tile)`: the image held, the tile flag, not stretched, sized to a non-null image; its
/// paint layer (gamehost.rs image_layer). No reference to it yet.
pub(crate) fn new_image_component(image: isize, tile: bool) -> isize {
    let c = make(EeWonMadeClass::Image);
    crate::compkind::ee_won_paint_layer_push(c as *mut c_void, crate::compkind::EeWonPaintLayer::Image);
    image_set(c, image, Some(tile));
    c
}

/// ImageComponent's `SetImage(image)` and, with `tile`, `SetImageAndTile(image, tile)`: the image held, the
/// component sized to it when it is not NULL.
pub(crate) fn image_set(c: isize, image: isize, tile: Option<bool>) {
    let at = c as usize + crate::records::EE_WON_COMPONENT_SIZE;
    // SAFETY: a live image component's SmartPtr member
    unsafe { crate::gamefwd::set_font(at as *mut isize, image) };
    if let Some(t) = tile {
        // SAFETY: its tile flag
        unsafe { *((at + 8) as *mut bool) = t };
    }
    if image != 0 {
        let (w, h) = crate::gamehost::image_size(image);
        comp_call(c, K::SetSize, [w as isize, h as isize, 0]);
    }
}

/// `new ImageComponent(image)` for the C++ (the grabber's debug window, a config's cursor): no reference yet.
pub(crate) fn ee_won_image_comp_new(image: *mut c_void, tile: bool) -> *mut c_void {
    new_image_component(image as isize, tile) as *mut c_void
}

/// `new Label`: Background's defaults (the standard colour 13, no border, tiled), the Rust label made into `mRust`,
/// then the constructor's statements through the label's game host (guictor.rs: the wrapped text, the Label font, no
/// wrapping, clipped, no background colour). No reference to it yet.
pub(crate) fn new_label() -> isize {
    let c = make(EeWonMadeClass::Label);
    let at = c as usize + crate::records::EE_WON_LABEL_TEXT_AT;
    let bg = crate::records::EeWonBackgroundRec {
        mColor: 0x8000000du32 as i32,
        mBorderColor: -1,
        mUseOffsets: true,
        ..Default::default()
    };
    // SAFETY: the new component's tail: the background's record after the wrapped text
    unsafe { *((at + 8) as *mut crate::records::EeWonBackgroundRec) = bg };
    let host: crate::guihost::EeWonGuiHostFn = Some(crate::guisplit::ee_won_gui_label_game);
    let l = crate::labelobj::LabelRef::new(c as *mut c_void, host);
    attach_widget(c, l.into_arc());
    let mut slot = std::ptr::null_mut();
    // SAFETY: dummy slot and live component
    unsafe {
        crate::guictor::ee_won_gui_construct(
            &mut slot,
            std::ptr::null_mut(),
            c as *mut c_void,
            host,
            crate::guictor::EeWonGuiCtor::Label,
            0,
        )
    };
    c
}

/// `new Splitter`: a container with its Rust splitter, then its constructor's statement through its game host
/// (clipped).
pub(crate) fn new_splitter() -> isize {
    let c = make(EeWonMadeClass::Splitter);
    container(c);
    let host: crate::guihost::EeWonGuiHostFn = Some(crate::guisplit::ee_won_gui_split_game);
    let s = crate::splitobj::SplitRef::new(c as *mut c_void, host);
    attach_widget(c, s.into_arc());
    let mut slot = std::ptr::null_mut();
    // SAFETY: dummy slot and live component
    unsafe {
        crate::guictor::ee_won_gui_construct(
            &mut slot,
            std::ptr::null_mut(),
            c as *mut c_void,
            host,
            crate::guictor::EeWonGuiCtor::Splitter,
            0,
        );
    }
    c
}

/// `new MultiListHeader(NULL)`: a container with its Rust header (no host), clipped, with sort arrows, no list area.
pub(crate) fn new_multi_header() -> isize {
    new_multi_header_over(0)
}

/// `new MultiListHeader(area)` (`area` a list or NULL).
fn new_multi_header_over(area: isize) -> isize {
    let c = make(EeWonMadeClass::MultiListHeader);
    container(c);
    let h = crate::multiobj::MHeadRef::new(c as *mut c_void, None);
    attach_widget(c, h.into_arc());
    let mut dummy = std::ptr::null_mut();
    // SAFETY: dummy is a writable local slot; the header's constructor ops run on `c`
    unsafe {
        crate::guictor::ee_won_gui_construct(
            &mut dummy,
            std::ptr::null_mut(),
            c as *mut c_void,
            None,
            crate::guictor::EeWonGuiCtor::MultiListHeader,
            area,
        )
    };
    c
}

/// Runs the class constructor statements for `c`, storing `made` into `m.tail[at]`.
///
/// Attaches an `Arc`-backed widget object to `c` and runs its constructor ops.
fn made_construct_arc<T: Send + Sync + crate::registry::Registered>(
    c: isize,
    obj: Arc<T>,
    host: crate::guihost::EeWonGuiHostFn,
    kind: crate::guictor::EeWonGuiCtor,
) {
    attach_widget(c, obj);
    let mut dummy = std::ptr::null_mut();
    // SAFETY: dummy is a writable local slot; kind's constructor ops run on live component `c`
    unsafe { crate::guictor::ee_won_gui_construct(&mut dummy, std::ptr::null_mut(), c as *mut c_void, host, kind, 0) };
}

/// # Safety
/// As `made_construct`; `at` the class's member for its Rust object.
unsafe fn made_construct_at(
    c: isize,
    at: usize,
    made: *mut c_void,
    host: crate::guihost::EeWonGuiHostFn,
    kind: crate::guictor::EeWonGuiCtor,
) {
    // SAFETY: the contract: the tail's word `at` is the class's Rust object
    unsafe {
        let slot = std::ptr::addr_of_mut!((*(c as *mut Made)).tail[at]) as *mut *mut c_void;
        crate::guictor::ee_won_gui_construct(slot, made, c as *mut c_void, host, kind, 0)
    };
}

/// The words of a Rust-made `TextArea` after Component's: ScrollArea's members, then TextArea's, as the classes laid
/// them out (records.rs's offsets, asserted below).
mod text_at {
    /// `ScrollArea::mViewport` (held)
    pub const VIEWPORT: usize = 0;
    /// `ScrollArea::mBackground`: its record (two words), then `mImage` and `mComponent` (held)
    pub const BACKGROUND: usize = 1;
    pub const BACKGROUND_IMAGE: usize = 3;
    pub const BACKGROUND_COMPONENT: usize = 4;
    /// `ScrollArea::mPane` (the Rust scroll area)
    pub const PANE: usize = 5;
    /// TextArea's record (`mTextColor`, `mLinkColor`)
    pub const REC: usize = 6;
    /// `mFont`, `mLinkFont` (held)
    pub const FONT: usize = 7;
    pub const LINK_FONT: usize = 8;
    /// `mSelColor` (three ints)
    pub const SEL_COLOR: usize = 9;
    /// `mRust` (the Rust text area)
    pub const RUST: usize = 11;
}
const _: () = {
    use crate::records::*;
    const fn w(i: usize) -> usize {
        EE_WON_COMPONENT_SIZE + 8 * i
    }
    assert!(w(text_at::VIEWPORT) == EE_WON_SCROLL_AREA_VIEWPORT_AT && w(text_at::PANE) == EE_WON_SCROLL_AREA_PANE_AT);
    assert!(w(text_at::BACKGROUND_IMAGE) == EE_WON_SCROLL_AREA_VIEWPORT_AT + 8 + EE_WON_BACKGROUND_IMAGE_AT);
    assert!(w(text_at::REC) == EE_WON_TEXT_AREA_AT && w(text_at::FONT) == EE_WON_TEXT_AREA_FONT_AT);
    assert!(w(text_at::SEL_COLOR) == EE_WON_TEXT_AREA_FONT_AT + 16 && text_at::RUST < TAIL);
};

/// The address of the made component `c`'s tail word `i`.
fn tail_at(c: isize, i: usize) -> usize {
    c as usize + crate::records::EE_WON_COMPONENT_SIZE + 8 * i
}

/// ScrollArea's constructor on the new component `c` after Container's: Background's defaults (the standard colour
/// 13, no border, tiled), then its Rust scroll area (no host: the viewport made and added through the game's ops).
fn scroll_area(c: isize) {
    container(c);
    let bg = crate::records::EeWonBackgroundRec {
        mColor: 0x8000000du32 as i32,
        mBorderColor: -1,
        mUseOffsets: true,
        ..Default::default()
    };
    tail_write(c, text_at::BACKGROUND, bg);
    let p = crate::paneobj::PaneRef::new(c as *mut c_void, None);
    made_construct_arc(c, p.into_arc(), None, crate::guictor::EeWonGuiCtor::ScrollArea);
}

/// `new TextArea` (0x007117c0): a scroll area, SelectionColor's defaults, then its Rust text area and the
/// constructor's statements through its game host (guictor.rs: empty, word wrap and selection on, the TextArea and
/// TextAreaLink fonts). No reference to it yet.
pub(crate) fn new_text_area() -> isize {
    let c = make(EeWonMadeClass::TextArea);
    scroll_area(c);
    let sel = crate::guidraw::EeWonSelColor { background: 0x80000007, foreground: 0x80000008, mode: 2 };
    tail_write(c, text_at::SEL_COLOR, sel);
    let host: crate::guihost::EeWonGuiHostFn = Some(crate::guisplit::ee_won_gui_text_game);
    let t = crate::textobj::ee_won_text_new(c as *mut c_void, host);
    // SAFETY: the new component's `mRust` and its Rust text area
    unsafe {
        made_construct_at(c, text_at::RUST, t.raw() as *mut c_void, host, crate::guictor::EeWonGuiCtor::TextArea)
    };
    c
}

/// `new TextArea` for the C++ (the page view's): no reference yet.
pub(crate) fn ee_won_text_area_new() -> *mut c_void {
    new_text_area() as *mut c_void
}

/// What the C++ asks of a Rust-made text area (R6 WON GUI round 50: TextArea has no view).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonTextAreaOp {
    /// `mFont` (borrowed)
    Font,
    /// `mLinkFont` (borrowed)
    LinkFont,
    /// `mTextColor`
    TextColor,
    /// `AddSegment(*(GUIString*)a, b, cc != 0)`: a segment in colour `b` and the area's font
    AddSegment,
    /// `LineBreak(a)`
    LineBreak,
    /// `Reset(a != 0)`
    Reset,
    /// `SetOffsets(a, b)` (horizontal, vertical: its scroll area's)
    SetOffsets,
}

/// The op `op` on the component `c`: 0 for a component that is not a Rust-made text area.
///
/// # Safety
/// `c` is NULL or a live component; `a` a live `GUIString` for `AddSegment`.
pub unsafe fn ee_won_text_area_op(c: *mut c_void, op: EeWonTextAreaOp, a: isize, b: isize, cc: isize) -> isize {
    use EeWonTextAreaOp as O;
    let c = c as isize;
    if class_of(c) != EeWonMadeClass::TextArea {
        return 0;
    }
    // SAFETY: a live Rust-made text area's tail words
    let word = |i: usize| unsafe { *(tail_at(c, i) as *const isize) };
    let text = Handle::<crate::textobj::EeWonText>::from_raw(word(text_at::RUST) as usize);
    match op {
        O::Font => word(text_at::FONT),
        O::LinkFont => word(text_at::LINK_FONT),
        // SAFETY: its record's first int
        O::TextColor => unsafe { *(tail_at(c, text_at::REC) as *const i32) as isize },
        O::AddSegment => {
            crate::guictor::ee_won_gui_add_segment(
                c as *mut c_void,
                Some(crate::guisplit::ee_won_gui_text_game),
                a as *const c_void,
                b,
                word(text_at::FONT) as *mut c_void,
                cc != 0,
            );
            0
        }
        O::LineBreak => crate::textobj::ee_won_text_call(text, crate::textobj::EeWonTextCall::LineBreak, a, 0, 0),
        O::Reset => crate::textobj::ee_won_text_call(text, crate::textobj::EeWonTextCall::Reset, a, 0, 0),
        O::SetOffsets => crate::registry::lookup_arc::<crate::paneobj::EeWonScrollPane>(c)
            .map_or(0, |p| p.call(crate::paneobj::EeWonPaneCall::SetOffsets, a, b, 0)),
    }
}

/// A Rust-made text area's config setters (cfggame.rs): `AddSegment(s, false)` in its colour and font (1),
/// `AddFormatedText(s, false)` (2), `SetFont` (3), `mSelColor = *sel` (5) and `SetLinkFont` (6); false for any other
/// component or setter.
pub(crate) fn text_area_set(c: isize, n: i32, s: isize, units: isize, len: isize, font: isize, sel: isize) -> bool {
    if class_of(c) != EeWonMadeClass::TextArea {
        return false;
    }
    let host: crate::guihost::EeWonGuiHostFn = Some(crate::guisplit::ee_won_gui_text_game);
    // SAFETY: a live Rust-made text area's tail words; the frame's values (the setter's contract)
    unsafe {
        match n {
            1 => {
                let color = *(tail_at(c, text_at::REC) as *const i32) as isize;
                let f = *(tail_at(c, text_at::FONT) as *const isize);
                crate::guictor::ee_won_gui_add_segment(
                    c as *mut c_void,
                    host,
                    s as *const c_void,
                    color,
                    f as *mut c_void,
                    false,
                )
            }
            2 => crate::guitext::ee_won_gui_add_formatted(
                c as *mut c_void,
                host,
                s as *const c_void,
                units as *const c_void,
                len as u16,
                crate::compcfg::WCHAR_SIZE,
                false,
            ),
            3 => crate::gamefwd::set_font(tail_at(c, text_at::FONT) as *mut isize, font),
            6 => crate::gamefwd::set_font(tail_at(c, text_at::LINK_FONT) as *mut isize, font),
            5 if sel != 0 => {
                *(tail_at(c, text_at::SEL_COLOR) as *mut crate::guidraw::EeWonSelColor) =
                    std::ptr::read(sel as *const crate::guidraw::EeWonSelColor)
            }
            _ => return false,
        }
    }
    true
}

/// `new Label` for the C++ (a shell's base label, the lobby's error label): no reference yet.
pub fn ee_won_label_made_new() -> *mut c_void {
    new_label() as *mut c_void
}

/// A Rust-made label's wrapped text (`mWrappedText`, the tail's first word) and Rust label.
fn label_parts(c: isize) -> Option<(isize, Arc<crate::labelobj::EeWonLabel>)> {
    if class_of(c) != EeWonMadeClass::Label {
        return None;
    }
    // SAFETY: a live Rust-made label
    let m = unsafe { &*(c as *const Made) };
    Some((m.tail[0], crate::registry::lookup_arc::<crate::labelobj::EeWonLabel>(c)?))
}

/// `Label::SetText(*text, invalidate)` for the C++ (R6 WON GUI round 50: Label has no view): the wrapped text set,
/// then the Rust label refits (and repaints with `invalidate`). Nothing for a component that is not a label.
///
/// # Safety
/// `c` is NULL or a live component; `text` a live `GUIString`.
pub unsafe fn ee_won_label_made_set_text(c: *mut c_void, text: *const c_void, invalidate: bool) {
    let Some((wrap, label)) = label_parts(c as isize) else { return };
    // SAFETY: the label's own wrapped text (the contract)
    unsafe {
        crate::wrapobj::ee_won_wrapt_call(wrap as *mut c_void, crate::guihost::EeWonWbText::SetText, text as isize);
    }
    label.call(crate::labelobj::EeWonLabelCall::TextSet, isize::from(invalidate), 0, 0);
}

/// A Rust-made label's call `call` (its Rust label's), 0 for a component that is not a label.
pub fn ee_won_label_made_call(c: *mut c_void, call: crate::labelobj::EeWonLabelCall, a: isize, b: isize) -> isize {
    let Some((_, label)) = label_parts(c as isize) else { return 0 };
    label.call(call, a, b, 0)
}

/// A Rust-made label's wrapped text (`mWrappedText`: borrowed), NULL for a component that is not a label.
pub fn ee_won_label_made_text(c: *mut c_void) -> *mut c_void {
    label_parts(c as isize).map_or(std::ptr::null_mut(), |(w, _)| w as *mut c_void)
}

/// `ImageComponent::SetImage(image)` for the C++ (R6 WON GUI round 50: no view): nothing for a component that is not
/// a Rust-made image component.
pub fn ee_won_image_comp_set(c: *mut c_void, image: *mut c_void) {
    if class_of(c as isize) == EeWonMadeClass::Image {
        image_set(c as isize, image as isize, None);
    }
}

/// The words of a Rust-made `ListArea` (and of the classes derived from it) after Component's: ScrollArea's members
/// (as `text_at`'s), then ListArea's, then the subclass's Rust object, as the classes laid them out (records.rs's
/// offsets, asserted below).
mod list_at {
    /// ListArea's record (`mTextColor`)
    pub const REC: usize = 6;
    /// `mItemToolTip` (held; a Rust-made tip, made on the first item tip)
    pub const TIP: usize = 8;
    /// `mFont` (held)
    pub const FONT: usize = 9;
    /// `mSelColor` (three ints)
    pub const SEL_COLOR: usize = 10;
    /// `mSortFunc`
    pub const SORT: usize = 12;
    /// the subclass's Rust object (`MultiListArea::mMulti`, `TreeArea::mTree`, `PopupMenu::mMenu`)
    pub const SUB: usize = 13;
}
const _: () = {
    use crate::records::*;
    const fn w(i: usize) -> usize {
        EE_WON_COMPONENT_SIZE + 8 * i
    }
    assert!(w(list_at::REC) == EE_WON_LIST_AREA_AT && w(list_at::TIP) == EE_WON_LIST_AREA_TIP_AT);
    assert!(w(list_at::FONT) == EE_WON_LIST_AREA_FONT_AT && w(list_at::SEL_COLOR) == EE_WON_LIST_AREA_FONT_AT + 8);
    assert!(w(list_at::SORT) == EE_WON_LIST_AREA_SORT_FUNC_AT && list_at::SUB < TAIL);
    assert!(std::mem::offset_of!(crate::records::EeWonListAreaRec, mRust) == 8);
};

/// `new ListArea` (0x006fa570), `new MultiListArea(columns)`, `new TreeArea` (0x314ea0) or `new PopupMenu` (0x2fd150)
/// by `class`: a scroll area, then ListArea's constructor (its Rust list and the statements of guictor.rs: the
/// ListArea font, 2-pixel padding, focus), then the subclass's (its Rust object; the columns `arg`; a popup menu's
/// background the component `arg`, after its statements). No reference to it yet.
pub(crate) fn new_list_area(class: EeWonMadeClass, arg: isize) -> isize {
    use crate::guictor::EeWonGuiCtor as Ctor;
    let c = make(class);
    scroll_area(c);
    let host: crate::guihost::EeWonGuiHostFn = Some(crate::guisplit::ee_won_gui_list_game);
    let comp = c as *mut c_void;
    let list = crate::listobj::ListRef::new(comp, host);
    made_construct_arc(c, list.clone().into_arc(), host, Ctor::ListArea);
    let (sub, ctor): (*mut c_void, Ctor) = match class {
        EeWonMadeClass::MultiListArea => {
            let m = crate::multiobj::MultiRef::new(comp, host, list);
            attach_widget(c, m.into_arc());
            (std::ptr::null_mut(), Ctor::MultiListArea)
        }
        EeWonMadeClass::TreeArea => {
            let t = crate::treeobj::TreeRef::new(comp, host, list);
            attach_widget(c, t.into_arc());
            (std::ptr::null_mut(), Ctor::TreeArea)
        }
        EeWonMadeClass::PopupMenu => {
            let m = crate::menuobj::MenuRef::new(comp, host, list);
            attach_widget(c, m.into_arc());
            (std::ptr::null_mut(), Ctor::PopupMenu)
        }
        _ => return c,
    };
    // SAFETY: the new component's subclass slot and its Rust object; the columns where the constructor takes them
    unsafe {
        let slot = tail_at(c, list_at::SUB) as *mut *mut c_void;
        crate::guictor::ee_won_gui_construct(slot, sub, comp, host, ctor, arg)
    };
    if class == EeWonMadeClass::PopupMenu && arg != 0 {
        // `SetBackground(Background(arg))`: no colour, no border, the component painted
        let bg = crate::records::EeWonBackgroundRec {
            mColor: -1,
            mBorderColor: -1,
            mUseOffsets: true,
            ..Default::default()
        };
        crate::gamewin::rf(arg, true);
        // SAFETY: the new component's tail: its background's record and component (none yet)
        unsafe {
            *(tail_at(c, text_at::BACKGROUND) as *mut crate::records::EeWonBackgroundRec) = bg;
            *(tail_at(c, text_at::BACKGROUND_COMPONENT) as *mut isize) = arg;
        }
    }
    c
}

/// ~TreeArea, ~MultiListArea or ~PopupMenu (the subclass's Rust object), ~ListArea (an open item tip closed, the
/// Rust list giving its items back, then the font and the tip), then ~ScrollArea (as the text area's).
fn free_list(c: isize, class: EeWonMadeClass, m: &mut Made) {
    match class {
        EeWonMadeClass::MultiListArea => {
            if let Some(multi) = detach_widget::<crate::multiobj::EeWonMulti>(c) {
                crate::registry::unregister_widget(c as usize, &multi);
                multi.destroy();
            }
        }
        EeWonMadeClass::TreeArea => {
            if let Some(tree) = detach_widget::<crate::treeobj::EeWonTree>(c) {
                crate::registry::unregister_widget(c as usize, &tree);
            }
        }
        EeWonMadeClass::PopupMenu => {
            if let Some(menu) = detach_widget::<crate::menuobj::EeWonMenu>(c) {
                crate::registry::unregister_widget(c as usize, &menu);
            }
        }
        _ => {}
    }
    crate::guisplit::ee_won_gui_list_game(c as *mut c_void, crate::guihost::EeWonGuiOp::TipEnd, 0, 0, 0, 0);

    if let Some(l) = detach_widget::<crate::listobj::EeWonList>(c) {
        crate::registry::unregister_widget(c as usize, &l);
        l.release_all();
    }
    for i in [list_at::FONT, list_at::TIP] {
        if m.tail[i] != 0 {
            crate::gamewin::rf(std::mem::take(&mut m.tail[i]), false);
        }
    }
    free_scroll_area(m);
}

/// ~ScrollArea's statements on a made component: its Rust scroll area, then the background's component and image and
/// the viewport given back.
fn free_scroll_area(m: &mut Made) {
    let p = m as *mut Made as usize;
    if let Some(o) = detach_widget::<crate::paneobj::EeWonScrollPane>(p as isize) {
        crate::registry::unregister_widget(p, &o);
    }
    for i in [text_at::BACKGROUND_COMPONENT, text_at::BACKGROUND_IMAGE, text_at::VIEWPORT] {
        if m.tail[i] != 0 {
            crate::gamewin::rf(std::mem::take(&mut m.tail[i]), false);
        }
    }
}

/// `new ListArea`, `new MultiListArea(arg)` (1 column for 0), `new TreeArea`, `new PopupMenu` with the background
/// component `arg` (NULL: none), `new InputBox`, `new ComboBox` or `new TabCtrl` for the C++: no reference yet; NULL for another class.
pub fn ee_won_comp_made_new(class: EeWonMadeClass, arg: isize) -> *mut c_void {
    use EeWonMadeClass as M;
    if matches!(
        class,
        M::InputBox
            | M::ComboBox
            | M::TabCtrl
            | M::Button
            | M::MsButton
            | M::Dialog
            | M::Container
            | M::Component
            | M::ImageButton
            | M::Browser
            | M::ScreenContainer
    ) {
        return new_of(class) as *mut c_void;
    }
    if !is_list(class) {
        return std::ptr::null_mut();
    }
    let arg = if class == EeWonMadeClass::MultiListArea && arg == 0 { 1 } else { arg };
    new_list_area(class, arg) as *mut c_void
}

/// What the C++ and the configs set on a Rust-made list or scroll area.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonListSet {
    /// `SetFont((Font*)v)` (held)
    Font,
    /// `mSelColor = *(const SelectionColor*)v`
    SelColor,
    /// `SetBackground(*(const Background*)v)` (a scroll area's: its record, image and component)
    Background,
    /// `InsertString(*(const GUIString*)v, -1)`: a new text item
    InsertString,
    /// `SetSortColumnFunc(v, NumberSortFunc)` (a multi-column list's)
    NumberSort,
}

/// The set `what` on the Rust-made list or scroll area `c` (nothing for another component).
///
/// # Safety
/// `c` NULL or a live component; `v` as `what` says.
pub unsafe fn ee_won_list_made_set(c: *mut c_void, what: EeWonListSet, v: isize) {
    use EeWonListSet as S;
    let c = c as isize;
    let k = class_of(c);
    let scroll = k == EeWonMadeClass::TextArea || is_list(k);
    if !(is_list(k) || (scroll && what == S::Background)) {
        return;
    }
    let word = |i: usize| tail_at(c, i) as *mut isize;
    match what {
        // SAFETY: a live made list's held font
        S::Font => unsafe { swap_held(word(list_at::FONT), v) },
        // SAFETY: the caller's colours (three ints)
        S::SelColor => unsafe {
            *(word(list_at::SEL_COLOR) as *mut crate::guidraw::EeWonSelColor) =
                *(v as *const crate::guidraw::EeWonSelColor)
        },
        // SAFETY: the caller's background (its record, then its image and component); the area's held members
        S::Background => unsafe { set_background(word(text_at::BACKGROUND), v) },
        S::InsertString => {
            let item = new_text_item(v);
            if let Some(l) = crate::registry::lookup_arc::<crate::listobj::EeWonList>(c) {
                l.call(crate::listobj::EeWonListCall::InsertItem, item, -1, 0);
            }
        }
        S::NumberSort if k == EeWonMadeClass::MultiListArea => {
            if let Some(m) = crate::registry::lookup_arc::<crate::multiobj::EeWonMulti>(c) {
                m.call(
                    crate::multiobj::EeWonMultiCall::SetSortColumnFunc,
                    v,
                    number_sort as extern "C" fn(*mut c_void, *const c_void, *const c_void) -> i32 as usize as isize,
                    0,
                );
            }
        }
        S::NumberSort => {}
    }
}

/// `*slot = p` for a held member: `p` held, the old one given back.
///
/// # Safety
/// `slot` a live held member.
unsafe fn swap_held(slot: *mut isize, p: isize) {
    if p != 0 {
        crate::gamewin::rf(p, true);
    }
    // SAFETY: the contract
    let old = unsafe { std::mem::replace(&mut *slot, p) };
    if old != 0 {
        crate::gamewin::rf(old, false);
    }
}

/// `ListArea::NumberSortFunc`: two text items compared by the numbers their texts start with.
extern "C" fn number_sort(_list: *mut c_void, l: *const c_void, r: *const c_void) -> i32 {
    let n = |i: *const c_void| {
        // SAFETY: a live text item: its text (one GUIString) in place
        let t = unsafe { *((i as usize + crate::records::EE_WON_TEXT_ITEM_TEXT_AT) as *const *const c_void) };
        // SAFETY: the item's live text
        unsafe {
            crate::guistrobj::ee_won_gstr_read(crate::guistrobj::EeWonGstrRead::ToInt, t.cast(), std::ptr::null(), 0, 0)
        }
    };
    n(l).wrapping_sub(n(r))
}

/// `MultiListArea::SetString(row, column, *text, image)`: a text cell in the list's colour and font, the image
/// (or none), put into the row's column; the row.
///
/// # Safety
/// `c` a live made multi-column list; `text` a live `GUIString*`; `image` NULL or a live image.
pub unsafe fn ee_won_multi_made_set_string(
    c: *mut c_void,
    row: i32,
    column: i32,
    text: *const c_void,
    image: *mut c_void,
) -> *mut c_void {
    let c = c as isize;
    if class_of(c) != EeWonMadeClass::MultiListArea {
        return std::ptr::null_mut();
    }
    let item = new_text_item(text as isize);
    // SAFETY: the new text item, its colour, font and image in place; the list's members
    unsafe {
        let t = &mut *(item as *mut MadeTextItem);
        t.text_rec.mColor = *(tail_at(c, list_at::REC) as *const i32);
        t.font = *(tail_at(c, list_at::FONT) as *const isize);
        t.image = image as isize;
        for o in [t.font, t.image] {
            if o != 0 {
                crate::gamewin::rf(o, true);
            }
        }
    }
    crate::gamewin::rf(item, true);
    let r = crate::registry::lookup_arc::<crate::multiobj::EeWonMulti>(c)
        .map_or(0, |m| m.call(crate::multiobj::EeWonMultiCall::SetCell, row as isize, column as isize, item));
    crate::gamewin::rf(item, false);
    r as *mut c_void
}

/// The words of a Rust-made `InputBox` after Component's, as the class laid them out (records.rs's offsets, asserted
/// below), then a shell kind's Rust shell (the shells over InputBox: `WONShellInput` until R6 WON GUI round 51).
mod input_at {
    /// the record (`mUseDisabledColors`, `mTextColor`, `mDisabledTextColor`)
    pub const REC: usize = 0;
    /// `mText` (held), `mIcon` (held), `mFont` (held)
    pub const TEXT: usize = 2;
    pub const ICON: usize = 3;
    pub const FONT: usize = 4;
    /// `mSelColor` (three ints)
    pub const SEL_COLOR: usize = 5;
    /// `mBackground` and `mDisabledBackground` (each its record, two words, then its image and component, held)
    pub const BACKGROUND: usize = 7;
    pub const DISABLED_BACKGROUND: usize = 11;
    /// the shell kind's Rust shell (NULL for a plain input box)
    pub const SHELL: usize = 16;
}
const _: () = {
    use crate::records::*;
    const fn w(i: usize) -> usize {
        EE_WON_COMPONENT_SIZE + 8 * i
    }
    assert!(w(0) == EE_WON_COMBO_PARTS_AT && w(0) == EE_WON_TAB_CONTAINER_LAYOUT_AT);
    assert!(w(input_at::REC) == EE_WON_INPUT_BOX_AT && w(input_at::TEXT) == EE_WON_INPUT_TEXT_AT);
    assert!(
        w(input_at::SEL_COLOR) == EE_WON_INPUT_TEXT_AT + 24 && w(input_at::BACKGROUND) == EE_WON_INPUT_TEXT_AT + 40
    );
    assert!(w(input_at::DISABLED_BACKGROUND) == EE_WON_INPUT_TEXT_AT + 72 && input_at::SHELL < TAIL);
};
/// A Rust-made MultiListHeader's, Scroller's or Scrollbar's shell kind's Rust shell (after its Rust object).
const HEADER_SHELL: usize = 1;

/// Background's default record (the standard colour 13, no border, tiled).
fn default_background() -> crate::records::EeWonBackgroundRec {
    crate::records::EeWonBackgroundRec {
        mColor: 0x8000000du32 as i32,
        mBorderColor: -1,
        mUseOffsets: true,
        ..Default::default()
    }
}

/// `new InputBox` (0x006f7fd0): an empty text, SelectionColor's and Background's defaults, then its Rust input box
/// and the constructor's statements through its game host (guictor.rs: the InputBox font, system colours, the
/// I-beam cursor). No reference to it yet.
pub(crate) fn new_input_box() -> isize {
    let c = make(EeWonMadeClass::InputBox);
    let empty = crate::guistrobj::ee_won_gstr_empty() as isize;
    crate::gamewin::rf(empty, true);
    let sel = crate::guidraw::EeWonSelColor { background: 0x80000007, foreground: 0x80000008, mode: 2 };
    // SAFETY: the new component's tail: its text, selection colours and backgrounds' records
    unsafe {
        *(tail_at(c, input_at::TEXT) as *mut isize) = empty;
        *(tail_at(c, input_at::SEL_COLOR) as *mut crate::guidraw::EeWonSelColor) = sel;
        for at in [input_at::BACKGROUND, input_at::DISABLED_BACKGROUND] {
            *(tail_at(c, at) as *mut crate::records::EeWonBackgroundRec) = default_background();
        }
    }
    let host: crate::guihost::EeWonGuiHostFn = Some(crate::guisplit::ee_won_gui_input_game);
    let i = crate::inputobj::InputRef::new(c as *mut c_void, host);
    made_construct_arc(c, i.into_arc(), host, crate::guictor::EeWonGuiCtor::InputBox);
    c
}

/// ~InputBox: its Rust input box, then the backgrounds' components and images, the font, the icon and the text.
fn free_input_box(m: &mut Made) {
    let p = m as *mut Made as usize;
    if let Some(o) = detach_widget::<crate::inputobj::EeWonInput>(p as isize) {
        crate::registry::unregister_widget(p, &o);
    }
    let d = input_at::DISABLED_BACKGROUND;
    let b = input_at::BACKGROUND;
    for i in [d + 3, d + 2, b + 3, b + 2, input_at::FONT, input_at::ICON, input_at::TEXT] {
        if m.tail[i] != 0 {
            crate::gamewin::rf(std::mem::take(&mut m.tail[i]), false);
        }
    }
}

/// The word of a made component's class that holds a shell kind's Rust shell (None: a class with no shell).
fn shell_at(k: EeWonMadeClass) -> Option<usize> {
    match k {
        EeWonMadeClass::InputBox => Some(input_at::SHELL),
        EeWonMadeClass::MultiListHeader | EeWonMadeClass::Scroller | EeWonMadeClass::Scrollbar => Some(HEADER_SHELL),
        EeWonMadeClass::ComboBox => Some(COMBO_RUST + 1),
        EeWonMadeClass::Component | EeWonMadeClass::Container => Some(0),
        EeWonMadeClass::Button => Some(1),
        EeWonMadeClass::TabCtrl => Some(TAB_RUST + 1),
        EeWonMadeClass::MsButton => Some(ms_at::SHELL),
        EeWonMadeClass::WonButton => Some(WON_BUTTON_SHELL),
        EeWonMadeClass::Dialog => Some(DIALOG_SHELL),
        _ => None,
    }
}

/// The words of a Rust-made component's, container's, button's or dialog's subclass object and its free (the lobby's
/// dialogs, controls, popups and colour button and chooser, R6 WON round 52: a C++ subclass of one Rust object made in
/// Rust), None for a class without them.
fn sub_at(k: EeWonMadeClass) -> Option<usize> {
    match k {
        EeWonMadeClass::Component | EeWonMadeClass::Container => Some(1),
        EeWonMadeClass::Button => Some(2),
        EeWonMadeClass::Dialog => Some(DIALOG_SHELL + 1),
        EeWonMadeClass::ImageButton => Some(IMAGE_BUTTON_SUB),
        _ => None,
    }
}

/// A Rust-made button's Rust button (`Button::mBtn`, the tail's first word of every made button class), 0 for any
/// other component.
pub(crate) fn button_rust(c: isize) -> isize {
    if !is_button(class_of(c)) {
        return 0;
    }
    // SAFETY: a live Rust-made button: its Rust button in the tail's first word
    unsafe { (*(c as *const Made)).tail[0] }
}

/// A Rust-made button's Rust button by the component (`Button::mBtn`; R6 WON round 52: Button has no view, every
/// button is Rust-made), NULL for any other component.
pub fn ee_won_btn_made(c: *const c_void) -> Handle<crate::btnobj::EeWonButton> {
    button_of(c as isize)
}

/// The made component `comp`'s button object.
pub fn button_of(comp: isize) -> Handle<crate::btnobj::EeWonButton> {
    Handle::from_raw(button_rust(comp) as usize)
}

/// The slot of a Rust-made image button's image `n` (`mImages[n]`, a held `SmartPtr<Image>`), None for any other
/// component or index.
pub fn image_button_slot(c: isize, n: usize) -> Option<*mut isize> {
    if class_of(c) != EeWonMadeClass::ImageButton || n >= 5 {
        return None;
    }
    // SAFETY: a live Rust-made image button: its images in the tail
    Some(unsafe { &mut (*(c as *mut Made)).tail[IMAGE_BUTTON_IMAGES + n] as *mut isize })
}

/// What frees a Rust-made component's subclass object (its family's free: the object, then its layer popped).
pub type EeWonSubFree = unsafe fn(c: isize, obj: isize);

struct ArcSub {
    obj: Arc<dyn Any + Send + Sync>,
    free: Box<dyn FnOnce(isize) + Send>,
}

static ARC_SUBS: Mutex<Option<HashMap<usize, ArcSub>>> = Mutex::new(None);

/// Attaches a typed `Arc`-backed subclass object to the Rust-made component `c`, freed by `free` when `c` goes
/// (before the component's own class destructors).
pub fn set_sub_arc<T: Send + Sync + 'static>(c: isize, obj: Arc<T>, free: fn(isize, Arc<T>)) -> bool {
    if c == 0 {
        return false;
    }
    let cloned = Arc::clone(&obj);
    let any_obj: Arc<dyn Any + Send + Sync> = cloned;
    let mut g = ARC_SUBS.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashMap::new)
        .insert(c as usize, ArcSub { obj: any_obj, free: Box::new(move |comp| free(comp, obj)) });
    true
}

/// Returns the typed `Arc` subclass object attached to component `c` via [`set_sub_arc`], if it has type `T`.
pub fn sub_of_arc<T: Send + Sync + 'static>(c: isize) -> Option<Arc<T>> {
    if c == 0 {
        return None;
    }
    let g = ARC_SUBS.lock().unwrap_or_else(|e| e.into_inner());
    let entry = g.as_ref()?.get(&(c as usize))?;
    Arc::clone(&entry.obj).downcast::<T>().ok()
}

type WidgetArcMap = HashMap<(usize, crate::registry::EeWonGuiKind), Arc<dyn Any + Send + Sync>>;

static WIDGET_ARCS: Mutex<Option<WidgetArcMap>> = Mutex::new(None);

/// Attaches a typed `Arc`-backed widget object to component `c` (owned until [`detach_widget`]).
pub(crate) fn attach_widget<T: Send + Sync + crate::registry::Registered>(c: isize, obj: Arc<T>) {
    if c == 0 {
        return;
    }
    let any_obj: Arc<dyn Any + Send + Sync> = obj;
    let mut g = WIDGET_ARCS.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashMap::new).insert((c as usize, T::KIND), any_obj);
}

/// Detaches and returns the typed `Arc`-backed widget object of kind `T` from component `c`.
pub(crate) fn detach_widget<T: Send + Sync + crate::registry::Registered>(c: isize) -> Option<Arc<T>> {
    if c == 0 {
        return None;
    }
    let mut g = WIDGET_ARCS.lock().unwrap_or_else(|e| e.into_inner());
    let obj = g.as_mut()?.remove(&(c as usize, T::KIND))?;
    obj.downcast::<T>().ok()
}

/// Gives the Rust-made container or dialog `c` its subclass object `obj`, which `free` frees when the component goes
/// (before the component's own class: the C++ subclass's destructor ran before its base's). False for another
/// component.
pub fn set_sub(c: isize, obj: isize, free: EeWonSubFree) -> bool {
    let Some(at) = sub_at(class_of(c)) else { return false };
    // SAFETY: a live Rust-made component of a class with the two words
    unsafe {
        let m = &mut *(c as *mut Made);
        m.tail[at] = obj;
        m.tail[at + 1] = free as usize as isize;
    }
    true
}

/// The subclass object of the Rust-made container or dialog `c` if `free` frees it (its family's test), else 0.
pub fn sub_of(c: isize, free: EeWonSubFree) -> isize {
    let Some(at) = sub_at(class_of(c)) else { return 0 };
    // SAFETY: a live Rust-made component of a class with the two words
    let m = unsafe { &*(c as *const Made) };
    if m.tail[at + 1] == free as usize as isize {
        m.tail[at]
    } else {
        0
    }
}

/// A shell kind's widget over a Rust-made base (`WONShellNew` of a kind whose base is not MSButtonBase, Dialog or
/// WONButton; the C++ `WONShellComp`, `WONShellButton`, `WONShellInput`, `WONShellContainer`, `WONShellCombo`,
/// `WONShellBar`, `WONShellScroller`, `WONShellHeader` and `WONShellTab` until R6 WON GUI round 51): the base made
/// (a scroll bar vertical for `a` != 0, a header over the list `a`), then the kind's Rust shell over the C++ `host`
/// (no C++ shell object) with its constructor's arguments, in the base's shell word. No reference to it yet.
///
/// # Safety
/// `host` answers the shells' host ops with no shell object.
pub(crate) unsafe fn ee_won_shell_made_new(
    kind: crate::shell::EeWonShellKind,
    host: crate::shell::EeWonShellHostFn,
    a: isize,
    b: isize,
    cc: isize,
) -> *mut c_void {
    use crate::shell::EeWonShellBase as B;
    let c = match crate::shell::ee_won_shell_base(kind) {
        B::Input => new_input_box(),
        B::Header => new_multi_header_over(a),
        B::Scroller => new_scrollbar_scroller(),
        B::Scrollbar => new_scrollbar(a != 0),
        B::Combo => new_combo_box(),
        B::Container => new_container(),
        B::Button => new_button(),
        B::Tab => new_tab_ctrl(),
        B::MsButton => new_ms_button(),
        B::Dialog => new_dialog(),
        // (`new WONButton(k)`: the kind's own constructor arguments unused)
        B::WonButton => {
            let c = new_won_button();
            let s = crate::shell::ee_won_shell_new(kind, c as *mut c_void, std::ptr::null_mut(), host);
            tail_set(c, (WON_BUTTON_SHELL, s.raw() as isize));
            crate::shell::ee_won_shell_init(s, 0, 0, 0);
            return c as *mut c_void;
        }
        _ => new_component(),
    };
    let s = crate::shell::ee_won_shell_new(kind, c as *mut c_void, std::ptr::null_mut(), host);
    tail_set(c, (shell_at(class_of(c)).unwrap_or(0), s.raw() as isize));
    crate::shell::ee_won_shell_init(s, a, b, cc);
    c as *mut c_void
}

/// What the C++ asks of or sets on a Rust-made input box (R6 WON GUI round 51: InputBox has no view).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonInputSet {
    /// the Rust input box (`mRust`)
    Rust,
    /// `SetBackground(*(const Background*)v)`
    Background,
    /// `SetDisabledBackground(*(const Background*)v)`
    DisabledBackground,
    /// `SetIcon((Image*)v)` (held; the Rust box told)
    Icon,
    /// `mSelColor = *(const SelectionColor*)v`
    SelColor,
}

/// The set `what` on the Rust-made input box `c` (`Rust`: its Rust input box); 0 for another component.
///
/// # Safety
/// `c` NULL or a live component; `v` as `what` says.
pub(crate) unsafe fn ee_won_input_made_set(c: *mut c_void, what: EeWonInputSet, v: isize) -> isize {
    use EeWonInputSet as S;
    let c = c as isize;
    if class_of(c) != EeWonMadeClass::InputBox {
        return 0;
    }
    let word = |i: usize| tail_at(c, i) as *mut isize;
    match what {
        S::Rust => return 0,
        // SAFETY (both): the caller's background; the box's own
        S::Background => unsafe { set_background(word(input_at::BACKGROUND), v) },
        S::DisabledBackground => unsafe { set_background(word(input_at::DISABLED_BACKGROUND), v) },
        S::Icon => {
            // SAFETY: the box's held icon, then its own Rust input box
            unsafe { swap_held(word(input_at::ICON), v) };
            if let Some(inp) = crate::registry::lookup_arc::<crate::inputobj::EeWonInput>(c) {
                inp.call(crate::inputobj::EeWonInputCall::IconChanged, 0, 0, 0);
            }
        }
        // SAFETY: the caller's colours (three ints)
        S::SelColor => unsafe {
            *(word(input_at::SEL_COLOR) as *mut crate::guidraw::EeWonSelColor) =
                *(v as *const crate::guidraw::EeWonSelColor)
        },
    }
    0
}

/// `*dst = *(const Background*)src` for a made component's background at `dst` (its record, then its held image and
/// component).
///
/// # Safety
/// `dst` a live background's first word; `src` a live `Background*`.
pub(crate) unsafe fn set_background(dst: *mut isize, src: isize) {
    // SAFETY: the contract
    unsafe {
        *(dst as *mut crate::records::EeWonBackgroundRec) = *(src as *const crate::records::EeWonBackgroundRec);
        let from = src as usize + crate::records::EE_WON_BACKGROUND_IMAGE_AT;
        swap_held(dst.add(2), *(from as *const isize));
        swap_held(dst.add(3), *((from + 8) as *const isize));
    }
}

/// A Rust-made tab bar's Rust bar id, 0 for any other component.
pub(crate) fn tab_bar_of(c: isize) -> isize {
    if class_of(c) != EeWonMadeClass::TabBar {
        return 0;
    }
    crate::registry::lookup_arc::<crate::tabobj::EeWonTabBar>(c).map_or(0, |b| b.id())
}

/// A Rust-made component freed at its last reference: its class's destructors, most derived first (the Rust
/// button, the Rust bar, the Rust container), then Component's (the extra data, the layers left).
///
/// # Safety
/// `p` was made here and is not used again.
pub(crate) unsafe fn free(p: *mut c_void) {
    use EeWonMadeClass as M;
    let class = class_of(p as isize);
    // SAFETY: the contract: made by Box
    let m = unsafe { &mut *(p as *mut Made) };
    // a typed Arc subclass object first (the lobby's kinds: their destructors run before their bases')
    let arc_sub = {
        let mut g = ARC_SUBS.lock().unwrap_or_else(|e| e.into_inner());
        g.as_mut().and_then(|m| m.remove(&(p as usize)))
    };
    if let Some(sub) = arc_sub {
        (sub.free)(p as isize);
    }
    // a subclass object first (the lobby's kinds: their C++ destructors ran before their bases')
    if let Some(at) = sub_at(class) {
        let f = std::mem::take(&mut m.tail[at + 1]);
        if f != 0 {
            // SAFETY: the word holds an `EeWonSubFree` (set_sub)
            let f: EeWonSubFree = unsafe { std::mem::transmute::<usize, EeWonSubFree>(f as usize) };
            // SAFETY: set_sub's contract: `f` frees the object once
            unsafe { f(p as isize, std::mem::take(&mut m.tail[at])) };
        }
    }
    // a shell kind's Rust shell first (the C++ ~WONShell ran before its base's destructor)
    if let Some(at) = shell_at(class) {
        crate::shell::ee_won_shell_free(Handle::from_raw(std::mem::take(&mut m.tail[at]) as usize));
    }
    match class {
        M::Button => crate::btnobj::ee_won_btn_free(Handle::from_raw(m.tail[0] as usize)),
        // ~MSButtonBase: its Rust MS button, the wrapped text given back; ~Button
        M::MsButton => {
            if let Some(o) = detach_widget::<crate::msbtnobj::EeWonMsButton>(p as isize) {
                crate::registry::unregister_widget(p as usize, &o);
            }
            if m.tail[ms_at::TEXT] != 0 {
                crate::gamewin::rf(std::mem::take(&mut m.tail[ms_at::TEXT]), false);
            }
            crate::btnobj::ee_won_btn_free(Handle::from_raw(std::mem::take(&mut m.tail[ms_at::BTN]) as usize));
        }
        // ~WONButton: its Rust WONButton; ~Button
        M::WonButton => {
            if let Some(o) = detach_widget::<crate::wonbtnobj::EeWonWonButton>(p as isize) {
                crate::registry::unregister_widget(p as usize, &o);
            }
            crate::btnobj::ee_won_btn_free(Handle::from_raw(std::mem::take(&mut m.tail[0]) as usize));
        }
        // ~ImageButton: its layer popped, its images given back (the last first); ~Button
        M::ImageButton => {
            crate::btnobj::btn_image_free(p);
            for i in (IMAGE_BUTTON_IMAGES..IMAGE_BUTTON_IMAGES + 5).rev() {
                if m.tail[i] != 0 {
                    crate::gamewin::rf(std::mem::take(&mut m.tail[i]), false);
                }
            }
            crate::btnobj::ee_won_btn_free(Handle::from_raw(std::mem::take(&mut m.tail[0]) as usize));
        }
        // ~Dialog: its Rust dialog (the default button given back); ~Container below
        M::Dialog => {
            if let Some(o) = detach_widget::<crate::dialogobj::EeWonDialog>(p as isize) {
                crate::registry::unregister_widget(p as usize, &o);
                o.destroy();
            }
        }
        // ~BrowserComponent: its Rust record, then the view given back; ~Container below
        M::Browser => {
            detach_widget::<crate::browserobj::EeWonBrowser>(p as isize);
            if m.tail[0] != 0 {
                crate::gamewin::rf(std::mem::take(&mut m.tail[0]), false);
            }
        }
        // ~RootContainer: its Rust root (the queued backgrounds' images given back); ~Container below
        M::Root => {
            if let Some(o) = detach_widget::<crate::rootobj::EeWonRoot>(p as isize) {
                o.unlink_and_destroy();
            }
        }
        M::TabBar => {
            if let Some(o) = detach_widget::<crate::tabobj::EeWonTabBar>(p as isize) {
                crate::registry::unregister_widget(p as usize, &o);
                o.destroy();
            }
        }
        // ~ComboBox: its Rust combo box, then its parts given back
        M::ComboBox => {
            if let Some(o) = detach_widget::<crate::comboobj::EeWonComboBox>(p as isize) {
                crate::registry::unregister_widget(p as usize, &o);
                o.destroy();
            }
            for i in (0..COMBO_RUST).rev() {
                if m.tail[i] != 0 {
                    crate::gamewin::rf(std::mem::take(&mut m.tail[i]), false);
                }
            }
        }
        // ~TabCtrl: its Rust control (the arrows given back), then its layout point
        M::TabCtrl => {
            if let Some(o) = detach_widget::<crate::tabobj::EeWonTabCtrl>(p as isize) {
                crate::registry::unregister_widget(p as usize, &o);
                o.destroy();
            }
            if m.tail[0] != 0 {
                crate::gamewin::rf(std::mem::take(&mut m.tail[0]), false);
            }
        }
        M::Scrollbar => {
            if let Some(b) = detach_widget::<crate::barobj::EeWonScrollbar>(p as isize) {
                crate::registry::unregister_widget(p as usize, &b);
            }
        }
        M::Scroller => {
            if let Some(s) = detach_widget::<crate::scrollerobj::EeWonScroller>(p as isize) {
                crate::registry::unregister_widget(p as usize, &s);
            }
        }
        // its item given back
        M::Tip if m.tail[1] != 0 => {
            crate::gamewin::rf(std::mem::take(&mut m.tail[1]), false);
        }
        // its image given back
        M::Image if m.tail[0] != 0 => {
            crate::gamewin::rf(std::mem::take(&mut m.tail[0]), false);
        }
        // ~Label: its Rust label, then the background's component and image, then the wrapped text
        M::Splitter => {
            if let Some(s) = detach_widget::<crate::splitobj::EeWonSplitter>(p as isize) {
                crate::registry::unregister_widget(p as usize, &s);
            }
        }
        M::MultiListHeader => {
            if let Some(h) = detach_widget::<crate::multiobj::EeWonMHead>(p as isize) {
                crate::registry::unregister_widget(p as usize, &h);
            }
        }
        // ~TextArea: its Rust text area, then the fonts; ~ScrollArea: its Rust scroll area, then the background's
        // component and image and the viewport
        M::TextArea => {
            // SAFETY: its own Rust text area and Rust scroll area, freed once
            crate::textobj::ee_won_text_free(Handle::from_raw(std::mem::take(&mut m.tail[text_at::RUST]) as usize));
            for i in [text_at::LINK_FONT, text_at::FONT] {
                if m.tail[i] != 0 {
                    crate::gamewin::rf(std::mem::take(&mut m.tail[i]), false);
                }
            }
            free_scroll_area(m);
        }
        _ if is_list(class) => free_list(p as isize, class, m),
        M::InputBox => free_input_box(m),
        M::Label => {
            if let Some(l) = detach_widget::<crate::labelobj::EeWonLabel>(p as isize) {
                crate::registry::unregister_widget(p as usize, &l);
            }
            for i in [4, 3, 0] {
                if m.tail[i] != 0 {
                    crate::gamewin::rf(std::mem::take(&mut m.tail[i]), false);
                }
            }
        }
        _ => {}
    }
    if is_container(class) {
        if let Some(ct) = detach_widget::<crate::ctobj::EeWonContainer>(p as isize) {
            ct.destroy();
        }
        m.m.ct = 0;
    }
    // SAFETY: its extra data (made on demand, owned)
    unsafe { ee_won_comp_extra_free(m.m.extra as *mut EeWonCompExtraData) };
    crate::compkind::ee_won_comp_layers_drop(p);
    // SAFETY: the contract
    drop(unsafe { Box::from_raw(p as *mut Made) });
}

/// The kind of a Rust-made text list item (`new TextListItem(text)`; after the component classes).
pub const EE_WON_RC_TEXT_ITEM: u32 = ee_won_net::rckind::EeWonRcKind::TextItem.raw();

/// A Rust-made `TextListItem` (R6 WON GUI round 46: the combo box's `InsertString`): RefCount's head, ListItem's and
/// TextListItem's records, then `mText`, `mFont` and `mImage` (one held pointer each), as the C++ class lays them out
/// (records.rs's offsets, asserted by WONLobbyGUI.h). An item's virtuals are its kind's (itemobj.rs), so C++ and Rust
/// read it as the class; a `dynamic_cast` of a list item is its kind's test.
#[repr(C)]
struct MadeTextItem {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    item: crate::records::EeWonListItemRec,
    text_rec: crate::records::EeWonTextListItemRec,
    text: isize,
    font: isize,
    image: isize,
}
const _: () = assert!(std::mem::offset_of!(MadeTextItem, item) == crate::records::EE_WON_LIST_ITEM_AT);
const _: () = assert!(std::mem::offset_of!(MadeTextItem, text_rec) == crate::records::EE_WON_TEXT_LIST_ITEM_AT);
const _: () = assert!(std::mem::offset_of!(MadeTextItem, text) == crate::records::EE_WON_TEXT_ITEM_TEXT_AT);

/// `new TextListItem(*text)` (`text` a `const GUIString*`): unselected, selectable, the list's colour (-1), the
/// text's data held, no font, no image; no reference to the item yet.
pub fn new_text_item(text: isize) -> isize {
    let t = text_item_of(text, crate::records::EeWonListItemKind::Text, EE_WON_RC_TEXT_ITEM);
    Box::into_raw(Box::new(t)) as isize
}

/// TextListItem's members for `new X(text)` of a text item class (`text` a `const GUIString*`, or 0 for `GUIString()`,
/// the shared empty text): unselected, selectable, the list's colour (-1), the text's data held, no font, no image.
fn text_item_of(text: isize, list_kind: crate::records::EeWonListItemKind, rc_kind: u32) -> MadeTextItem {
    let data = if text == 0 {
        crate::guistrobj::ee_won_gstr_empty() as isize
    } else {
        // SAFETY: a live GUIString: its one member, the held data
        unsafe { *(text as *const isize) }
    };
    if data != 0 {
        crate::gamewin::rf(data, true);
    }
    let item = crate::records::EeWonListItemRec { mSelectable: true, mKind: list_kind, ..Default::default() };
    MadeTextItem {
        vtable: std::ptr::null(),
        refs: 0,
        kind: rc_kind,
        item,
        text_rec: crate::records::EeWonTextListItemRec { mColor: -1 },
        text: data,
        font: 0,
        image: 0,
    }
}

/// A text item's held members given back (TextListItem's destructor).
fn drop_text_item(t: &MadeTextItem) {
    for o in [t.text, t.font, t.image] {
        if o != 0 {
            crate::gamewin::rf(o, false);
        }
    }
}

/// A Rust-made text item freed at its last reference: its text, font and image given back.
///
/// # Safety
/// `p` came from `new_text_item` and is not used again.
pub(crate) unsafe fn free_text_item(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let t = unsafe { Box::from_raw(p as *mut MadeTextItem) };
    drop_text_item(&t);
}

/// The kind of a Rust-made `NetworkAdapterListItem` (the lobby's adapter row, R6 WON round 52).
pub const EE_WON_RC_ADAPTER_ROW: u32 = ee_won_net::rckind::EeWonRcKind::AdapterRow.raw();

/// A Rust-made `NetworkAdapterListItem` (the choose-adapter dialog's rows; R6 WON round 52: the C++ class and its
/// base MultiListItem went): RefCount's head, ListItem's record, MultiListItem's Rust row (`mRow`) and the adapter's
/// host (`EeWonAdapterItemRec`) as the classes laid them out. Its virtuals are its kind's (itemobj.rs `NetAdapter`).
#[repr(C)]
struct MadeAdapterRow {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    item: crate::records::EeWonListItemRec,
    row: Option<crate::multiobj::MRowRef>,
    host: crate::records::EeWonAdapterItemRec,
}
const _: () = assert!(std::mem::offset_of!(MadeAdapterRow, item) == crate::records::EE_WON_LIST_ITEM_AT);
const _: () = assert!(std::mem::offset_of!(MadeAdapterRow, host) == crate::records::EE_WON_ADAPTER_ITEM_AT);

/// `new NetworkAdapterListItem(host)`: a selectable multi-column row (its Rust row, no cells) holding the adapter's
/// host address; no reference to it yet.
pub fn ee_won_adapter_row_new(host: i32) -> *mut c_void {
    let item = crate::records::EeWonListItemRec {
        mSelectable: true,
        mKind: crate::records::EeWonListItemKind::NetAdapter,
        ..Default::default()
    };
    let p = Box::into_raw(Box::new(MadeAdapterRow {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EE_WON_RC_ADAPTER_ROW,
        item,
        row: None,
        host: crate::records::EeWonAdapterItemRec { mHost: host },
    }));
    // SAFETY: the new row: its Rust row registered by its address, as the C++ constructor did
    unsafe { (*p).row = Some(crate::multiobj::MRowRef::new(p as *mut c_void, None)) };
    p as *mut c_void
}

/// A Rust-made adapter row freed at its last reference: its Rust row (its cells given back).
///
/// # Safety
/// `p` came from `ee_won_adapter_row_new` and is not used again.
pub(crate) unsafe fn free_adapter_row(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let r = unsafe { Box::from_raw(p as *mut MadeAdapterRow) };
    if let Some(row) = r.row {
        row.destroy();
    }
}

/// The kinds of the Rust-made `MenuItem`, `ComponentListItem`, `RustRow` and `RustTextRow` (R6 WON round 52: the C++
/// classes went; their virtuals were itemobj.rs's by the item's kind already).
pub const EE_WON_RC_MENU_ITEM: u32 = ee_won_net::rckind::EeWonRcKind::MenuItem.raw();
pub const EE_WON_RC_COMP_ITEM: u32 = ee_won_net::rckind::EeWonRcKind::CompItem.raw();
pub const EE_WON_RC_RUST_ROW: u32 = ee_won_net::rckind::EeWonRcKind::RustRow.raw();
pub const EE_WON_RC_RUST_TEXT_ROW: u32 = ee_won_net::rckind::EeWonRcKind::RustTextRow.raw();

/// A Rust-made `MenuItem` (0x38 bytes in the original): TextListItem's members, MenuItem's record and `mSubMenu` (a
/// held Rust-made popup menu, never set by the game) as the class laid them out.
#[repr(C)]
struct MadeMenuItem {
    text: MadeTextItem,
    menu: crate::records::EeWonMenuItemRec,
    sub_menu: isize,
}
const _: () = assert!(std::mem::offset_of!(MadeMenuItem, menu) == crate::records::EE_WON_MENU_ITEM_AT);
const _: () = assert!(std::mem::offset_of!(MadeMenuItem, sub_menu) == crate::records::EE_WON_MENU_ITEM_SUB_MENU_AT);

/// A Rust-made `ComponentListItem`: ListItem's record, its record (the sizable flag) and the held component.
#[repr(C)]
struct MadeCompItem {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    item: crate::records::EeWonListItemRec,
    comp: crate::records::EeWonCompListItemRec,
    component: isize,
}
const _: () = assert!(std::mem::offset_of!(MadeCompItem, item) == crate::records::EE_WON_LIST_ITEM_AT);
const _: () = assert!(std::mem::offset_of!(MadeCompItem, comp) == crate::records::EE_WON_COMP_LIST_ITEM_AT);
const _: () = assert!(std::mem::offset_of!(MadeCompItem, component) == crate::records::EE_WON_COMP_ITEM_COMPONENT_AT);

/// A Rust-made `RustRow`: ListItem's record and its Rust row (rowobj.rs; found by the item's address).
#[repr(C)]
struct MadeRustRow {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    item: crate::records::EeWonListItemRec,
}
const _: () = assert!(std::mem::offset_of!(MadeRustRow, item) == crate::records::EE_WON_LIST_ITEM_AT);

/// A Rust-made `RustTextRow`: TextListItem's members.
#[repr(C)]
struct MadeRustTextRow {
    text: MadeTextItem,
}

/// `new MenuItem(*text)`: an enabled text item with menu id 0 and no sub-menu; no reference to it yet.
fn new_menu_item(text: isize) -> *mut MadeMenuItem {
    let m = MadeMenuItem {
        text: text_item_of(text, crate::records::EeWonListItemKind::Menu, EE_WON_RC_MENU_ITEM),
        menu: crate::records::EeWonMenuItemRec { mMenuId: 0, mDisabled: false },
        sub_menu: 0,
    };
    Box::into_raw(Box::new(m))
}

/// `new ComponentListItem(component, sizable, selectable)`: the component held; no reference to the item yet.
fn new_comp_item(component: isize, sizable: bool, selectable: bool) -> *mut c_void {
    if component != 0 {
        crate::gamewin::rf(component, true);
    }
    let item = crate::records::EeWonListItemRec {
        mSelectable: selectable,
        mKind: crate::records::EeWonListItemKind::Component,
        ..Default::default()
    };
    let c = MadeCompItem {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EE_WON_RC_COMP_ITEM,
        item,
        comp: crate::records::EeWonCompListItemRec { mIsSizable: sizable },
        component,
    };
    Box::into_raw(Box::new(c)) as *mut c_void
}

/// `new RustTextRow` when `text`, else `new RustRow` (the lobby's rows, rows.rs): no reference yet.
pub fn new_row_item(text: bool) -> isize {
    if text {
        let t = MadeRustTextRow {
            text: text_item_of(0, crate::records::EeWonListItemKind::RustTextRow, EE_WON_RC_RUST_TEXT_ROW),
        };
        Box::into_raw(Box::new(t)) as isize
    } else {
        let item = crate::records::EeWonListItemRec {
            mSelectable: true,
            mKind: crate::records::EeWonListItemKind::RustRow,
            ..Default::default()
        };
        let r = MadeRustRow { vtable: std::ptr::null(), refs: 0, kind: EE_WON_RC_RUST_ROW, item };
        Box::into_raw(Box::new(r)) as isize
    }
}

/// Whether `kind` is one of [`free_list_item`]'s.
pub(crate) fn is_list_item_kind(kind: u32) -> bool {
    kind == EE_WON_RC_MENU_ITEM
        || kind == EE_WON_RC_COMP_ITEM
        || kind == EE_WON_RC_RUST_ROW
        || kind == EE_WON_RC_RUST_TEXT_ROW
}

/// Frees a Rust-made menu item, component item or row of kind `kind` at its last reference (the C++ destructors'
/// order: the row first, then the members).
///
/// # Safety
/// `p` was made here with that kind and is not used again.
pub(crate) unsafe fn free_list_item(p: *mut c_void, kind: u32) {
    if kind == EE_WON_RC_MENU_ITEM {
        // SAFETY: the contract
        let m = unsafe { Box::from_raw(p as *mut MadeMenuItem) };
        if m.sub_menu != 0 {
            crate::gamewin::rf(m.sub_menu, false);
        }
        drop_text_item(&m.text);
    } else if kind == EE_WON_RC_COMP_ITEM {
        // SAFETY: the contract
        let c = unsafe { Box::from_raw(p as *mut MadeCompItem) };
        if c.component != 0 {
            crate::gamewin::rf(c.component, false);
        }
    } else if kind == EE_WON_RC_RUST_ROW {
        // SAFETY: the contract
        let _r = unsafe { Box::from_raw(p as *mut MadeRustRow) };
        crate::rowobj::free_item(p);
    } else {
        // SAFETY: the contract
        let t = unsafe { Box::from_raw(p as *mut MadeRustTextRow) };
        crate::rowobj::free_item(p);
        drop_text_item(&t.text);
    }
}

/// The menu fitted to its items (`SetSizeEqualToTotal(w, -1)` on its scroll pane).
fn menu_fit(menu: *const c_void, w: isize) {
    if let Some(pane) = crate::registry::lookup_arc::<crate::paneobj::EeWonScrollPane>(menu as isize) {
        pane.call(crate::paneobj::EeWonPaneCall::SetSizeEqualToTotal, w, -1, 0);
    }
}

/// The menu's list's `InsertItem(item)`.
fn menu_insert(menu: *const c_void, item: *mut c_void) {
    if let Some(l) = crate::registry::lookup_arc::<crate::listobj::EeWonList>(menu as isize) {
        l.call(crate::listobj::EeWonListCall::InsertItem, item as isize, 0, 0);
    }
}

/// `WONNewPopupMenu` (0x2fd150): the Rust-made menu over its popup background (the MS popup shell).
pub fn ee_won_popup_menu_new() -> *mut c_void {
    let bg = crate::shell::ee_won_shell_new_game(crate::shell::EeWonShellKind::MsPopup, 0, 0, 0);
    ee_won_comp_made_new(EeWonMadeClass::PopupMenu, bg as isize)
}

/// `WONMenuAddItem` (0x2fd480): a menu item with the text (`const GUIString*`), icon and menu id, the menu fitted to
/// its items; then `mSelectable = selectable` (the lobby's title rows are not). The menu holds the item.
pub fn ee_won_popup_menu_add_item(menu: *const c_void, text: *const c_void, icon: isize, id: i32, selectable: bool) {
    let item = new_menu_item(text as isize);
    crate::gamewin::rf(item as isize, true);
    if icon != 0 {
        crate::gamewin::rf(icon, true);
    }
    // SAFETY: the new item's own members (`mMenuId = id`, `mImage = icon` held)
    unsafe {
        (*item).menu.mMenuId = id;
        (*item).text.image = icon;
    }
    menu_insert(menu, item as *mut c_void);
    menu_fit(menu, -1);
    // SAFETY: as above (the menu's list holds it)
    unsafe { (*item).text.item.mSelectable = selectable };
    crate::gamewin::rf(item as isize, false);
}

/// `WONMenuAddSeparator` (0x2fd8b0): a separator line as a sizable, unselectable component item, the menu fitted to
/// its items (at least 100 pixels wide).
pub fn ee_won_popup_menu_add_separator(menu: *const c_void) {
    let line = crate::shell::ee_won_shell_new_game(crate::shell::EeWonShellKind::MsSeperator, 6, 0, 0);
    menu_insert(menu, new_comp_item(line as isize, true, false));
    menu_fit(menu, 100);
}

/// The kind of a Rust-made `TextSegment` (R6 WON GUI round 49: a text area's `new TextSegment`).
pub const EE_WON_RC_SEGMENT: u32 = ee_won_net::rckind::EeWonRcKind::Segment.raw();

/// A Rust-made `TextSegment`: RefCount's head, then `mText` (the held text), `mColor`, `mFont` (held) and
/// `mLineBreak` at the offsets the text area reads (gamewin.rs `EeWonSegAt`). With no vtable it is no link: the only
/// C++-made segments are the chat's links (gamewin.rs `SegIsLink`).
#[repr(C)]
struct MadeSegment {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    text: isize,
    color: i32,
    font: isize,
    line_break: bool,
}
const _: () = assert!(std::mem::offset_of!(MadeSegment, text) == crate::records::EE_WON_SEGMENT_TEXT_AT);
const _: () = assert!(std::mem::offset_of!(MadeSegment, color) == crate::records::EE_WON_SEGMENT_TEXT_AT + 8);
const _: () = assert!(std::mem::offset_of!(MadeSegment, font) == crate::records::EE_WON_SEGMENT_TEXT_AT + 16);
const _: () = assert!(std::mem::offset_of!(MadeSegment, line_break) == crate::records::EE_WON_SEGMENT_TEXT_AT + 24);

/// The kind of the chat's link (R6 WON round 55: `ChatLink`, the one `TextLink`, Rust-made).
pub const EE_WON_RC_CHAT_LINK: u32 = ee_won_net::rckind::EeWonRcKind::ChatLink.raw();

/// The chat's link, as the C++ `ChatLink` laid it out (the text area reads the segment's and the link's members in
/// place): the segment, TextLink's press state and colours, then the link's kind (0 room, 1 accept, 2 reject, 3
/// client, 4 friend, 5 friend's location), address (owned), room id, client and friend (held), whether it is still
/// clickable, the next link of its chain (held) and the previous one (borrowed).
#[repr(C)]
pub struct EeWonMadeLink {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    pub text: isize,
    pub color: i32,
    pub font: isize,
    pub line_break: bool,
    _pad0: [u8; 7],
    pub pressed: bool,
    pub down_color: i32,
    pub normal_color: i32,
    _pad1: u32,
    pub link_kind: i32,
    pub address: *mut ee_won_net::ipobj::EeWonIpAddr,
    pub group_id: u16,
    pub client: isize,
    pub friend: isize,
    pub enabled: bool,
    pub next: isize,
    pub previous: isize,
}
const _: () = assert!(std::mem::offset_of!(EeWonMadeLink, text) == crate::records::EE_WON_SEGMENT_TEXT_AT);
const _: () = assert!(std::mem::offset_of!(EeWonMadeLink, pressed) == crate::records::EE_WON_SEGMENT_TEXT_AT + 32);
const _: () = assert!(std::mem::offset_of!(EeWonMadeLink, normal_color) == crate::records::EE_WON_SEGMENT_TEXT_AT + 40);
const _: () = assert!(std::mem::offset_of!(EeWonMadeLink, enabled) == crate::records::EE_WON_CHAT_LINK_ENABLED_AT);

/// `new ChatLink` before its constructor's body: the empty text (held), red while pressed, a default address, no
/// reference to it yet.
pub fn new_link(link_kind: i32) -> *mut EeWonMadeLink {
    let text = crate::guistrobj::ee_won_gstr_empty() as isize;
    // SAFETY: the shared empty text
    unsafe { ee_won_net::rc::add(text as *mut c_void) };
    Box::into_raw(Box::new(EeWonMadeLink {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EE_WON_RC_CHAT_LINK,
        text,
        color: 0,
        font: 0,
        line_break: false,
        _pad0: [0; 7],
        pressed: false,
        down_color: 0xff0000,
        normal_color: 0,
        _pad1: 0,
        link_kind,
        address: ee_won_net::ipobj::ee_won_ipaddr_new(),
        group_id: 0,
        client: 0,
        friend: 0,
        enabled: false,
        next: 0,
        previous: 0,
    }))
}

/// The chat link at `p` (`dynamic_cast<ChatLink*>` of a RefCount), NULL for any other object.
pub fn link_of(p: isize) -> *mut EeWonMadeLink {
    let l = p as *mut EeWonMadeLink;
    // SAFETY: a live RefCount (the callers'): its vtable word and kind
    if p != 0 && unsafe { (*l).vtable.is_null() && (*l).kind == EE_WON_RC_CHAT_LINK } {
        l
    } else {
        std::ptr::null_mut()
    }
}

/// A chat link freed at its last reference (~ChatLink): the next link, the friend, the client, the address, the
/// font and the text given back.
///
/// # Safety
/// `p` came from `new_link` and is not used again.
pub(crate) unsafe fn free_link(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let l = unsafe { Box::from_raw(p as *mut EeWonMadeLink) };
    for o in [l.next, l.friend, l.client] {
        // SAFETY: a held object (or NULL)
        unsafe { ee_won_net::rc::release(o as *mut c_void) };
    }
    // SAFETY: the link's own address
    unsafe { ee_won_net::ipobj::ee_won_ipaddr_free(l.address) };
    for o in [l.font, l.text] {
        // SAFETY: a held object (or NULL)
        unsafe { ee_won_net::rc::release(o as *mut c_void) };
    }
}

/// `new TextSegment`: the empty text (held), colour 0, no font, no line break; no reference to it yet.
pub(crate) fn new_segment() -> isize {
    let text = crate::guistrobj::ee_won_gstr_empty() as isize;
    if text != 0 {
        crate::gamewin::rf(text, true);
    }
    let s = MadeSegment {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EE_WON_RC_SEGMENT,
        text,
        color: 0,
        font: 0,
        line_break: false,
    };
    Box::into_raw(Box::new(s)) as isize
}

/// A Rust-made segment freed at its last reference: its text and font given back.
///
/// # Safety
/// `p` came from `new_segment` and is not used again.
pub(crate) unsafe fn free_segment(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let s = unsafe { Box::from_raw(p as *mut MadeSegment) };
    for o in [s.text, s.font] {
        if o != 0 {
            crate::gamewin::rf(o, false);
        }
    }
}

/// The kind of a Rust-made `TreeItem` (R6 WON GUI round 49: a tree's `new TreeItem`).
pub const EE_WON_RC_TREE_ITEM: u32 = ee_won_net::rckind::EeWonRcKind::TreeItem.raw();

/// A Rust-made `TreeItem`: RefCount's head, ListItem's record, then `mNode` (its Rust row), as the class.
#[repr(C)]
struct MadeTreeItem {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    item: crate::records::EeWonListItemRec,
    node: Option<crate::treeobj::TNodeRef>,
}
const _: () = assert!(std::mem::offset_of!(MadeTreeItem, item) == crate::records::EE_WON_LIST_ITEM_AT);
const _: () = assert!(std::mem::offset_of!(MadeTreeItem, node) == crate::records::EE_WON_LIST_ITEM_SIZE);

/// `new TreeItem`: a closed row at indent 0 (its Rust row; unselected, selectable); no reference to it yet.
pub(crate) fn new_tree_item() -> isize {
    let item = crate::records::EeWonListItemRec {
        mSelectable: true,
        mKind: crate::records::EeWonListItemKind::Tree,
        ..Default::default()
    };
    let t = Box::into_raw(Box::new(MadeTreeItem {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EE_WON_RC_TREE_ITEM,
        item,
        node: None,
    }));
    // SAFETY: the new item
    unsafe { (*t).node = Some(crate::treeobj::TNodeRef::new(t as *mut c_void, None)) };
    t as isize
}

/// A Rust-made tree row freed at its last reference: its Rust row gives its children and wrapped item back.
///
/// # Safety
/// `p` came from `new_tree_item` and is not used again.
pub(crate) unsafe fn free_tree_item(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let t = unsafe { Box::from_raw(p as *mut MadeTreeItem) };
    if let Some(n) = t.node {
        n.destroy();
    }
}
