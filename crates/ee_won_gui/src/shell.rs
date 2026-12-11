//! The generic widget shells (R6 WONLobby round 20): one C++ shell class per WONGUI base (`WONShellComp :
//! Component`, `WONShellButton : Button`, `WONShellMsButton : MSButtonBase`, `WONShellInput : InputBox`, ...;
//! include/ee/wonapi/WONGUIShell.h), one Rust kind per deleted concrete widget class (MSButton, MSCheckbox,
//! MSArrowButton, MS3DFrame, ...: shell_ms.rs).
//!
//! The shell's virtuals ask the kind when its mask says the kind overrides them ([`ShellKind::overrides`], a bit per
//! [`EeWonShellVirt`]), else run the base class's; the kind calls the base's back through the host's `Base` op (the
//! shell's `BaseCall`: `Base::Paint(g)`). The kind's own state is Rust (`Cell`s: a base call re-enters), its own
//! methods the shell's ops ([`EeWonShellOp`]: `WONShell::Op(control, op, ...)` for the callers of a deleted class's
//! methods). The constructor's body is the kind's `init`, run after the mask is known, so a virtual the body calls
//! reaches the kind as the derived class's own would have; the destructor's body is `free`.
//!
//! The kind's calls out go through [`Sh`]: in the game the base classes' Rust objects answer the component's,
//! button's and MS button's calls (compobj.rs, the registry), as the C++ inline forwards did; the C++ host answers
//! the rest (the base call, a draw, the wrapped text). Without the game (the drivers) every call is a host op, so a
//! driver's scripted host traces them all.

use std::ffi::{c_void, CStr};

use crate::btnobj::{EeWonBtnCall, EeWonBtnField, EeWonButton};
use crate::compobj::EeWonCompCall;
use crate::guidraw::{EeWonDrawOp, EE_WON_DRAW_CALL};
use crate::msbtnobj::{EeWonMsBtnCall, EeWonMsBtnField, EeWonMsButton};
use crate::mspaint::{EeWonMsPaint, EeWonMsPaintKind, Plan, EE_WON_MSPAINT_CALL_TEXT};
use crate::registry::{self, EeWonGuiKind};
use ee_won_core::handles::{Handle, HandleTable, Handled};

/// A deleted widget class: the kind a shell runs.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonShellKind {
    /// `MSButton` (`a` the text, a `GUIString*`, or 0 for the default constructor).
    MsButton = 1,
    /// `MSHeaderButton` (`a` the text).
    MsHeaderButton,
    /// `MSCheckbox`.
    MsCheckbox,
    /// `MSRadioButton`.
    MsRadioButton,
    /// `MSLabel` (`a` the text, or 0 for the default constructor).
    MsLabel,
    /// `MSTabButton` (`a` the text or 0 for "", `b` fill the whole tab, `c` the lower amount).
    MsTabButton,
    /// `MSArrowButton` (`a` the direction).
    MsArrowButton,
    /// `MaxSplitterButton` (`a` the direction).
    MaxSplitterButton,
    /// `MSCloseButton`.
    MsCloseButton,
    /// `MS3DFrame` (`a` the type, `b` raised).
    Ms3DFrame,
    /// `MSSeperator` (`a` the height).
    MsSeperator,
    /// `MSEtchedFrame`.
    MsEtchedFrame,
    /// `MSScrollThumb`.
    MsScrollThumb,
    /// `MSPopup`.
    MsPopup,
    /// `MSDlgBack`.
    MsDlgBack,
    /// `MSInputBox`.
    MsInputBox,
    /// `MSComboBox`.
    MsComboBox,
    /// `MSScrollbar` (`a` vertical).
    MsScrollbar,
    /// `MSScrollContainer` (`a` the scroll area, a `ScrollArea*`, or 0).
    MsScrollContainer,
    /// `MSListCtrl` (`a` the list, a `MultiListArea*`, or 0 for a new one).
    MsListCtrl,
    /// `MSHeaderControl` (`a` the list, a `MultiListArea*`, or 0).
    MsHeaderControl,
    /// `MSTabCtrl`.
    MsTabCtrl,
    /// `MSEtchedFrameGroup`.
    MsEtchedFrameGroup,
    /// `MSMessageBox` over `MSDialog` (`a` its texts, an `EeWonMsgBoxTexts*`, or 0 for the dialog alone).
    MsMessageBox,
    /// `WONSimpleButton` (the WON skin's kinds: shell_won.rs).
    WonSimpleButton,
    /// `WONScrollThumb`.
    WonScrollThumb,
    /// `WONHeaderButton` (over `WONButton`).
    WonHeaderButton,
    /// `WONInputBox`.
    WonInputBox,
    /// `WONScrollbar` (`a` vertical).
    WonScrollbar,
    /// `WONComboBox`.
    WonComboBox,
    /// `WONScrollContainer`.
    WonScrollContainer,
    /// `WONListCtrl`.
    WonListCtrl,
    /// `WONHeaderControl` (`a` 0, `b` the skin, an `EeWonSkin*`).
    WonHeaderControl,
    /// `WONTabCtrl` (`a` the skin, an `EeWonSkin*`, or 0).
    WonTabCtrl,
    /// `WONFrameComponent` (`a` the frame to copy, an `EeWonFrameIn*`, or 0 for none).
    WonFrameComponent,
    /// `WONButton` (R6 WONLobby round 24): the C++ shell `WONButton` itself, its own state the Rust WONButton
    /// (wonbtnobj.rs) the shell runs; the kind overrides nothing.
    WonButton,
}

impl EeWonShellKind {
    pub(crate) fn from_u32(v: u32) -> Option<Self> {
        use EeWonShellKind as K;
        const ALL: [K; 36] = [
            K::MsButton,
            K::MsHeaderButton,
            K::MsCheckbox,
            K::MsRadioButton,
            K::MsLabel,
            K::MsTabButton,
            K::MsArrowButton,
            K::MaxSplitterButton,
            K::MsCloseButton,
            K::Ms3DFrame,
            K::MsSeperator,
            K::MsEtchedFrame,
            K::MsScrollThumb,
            K::MsPopup,
            K::MsDlgBack,
            K::MsInputBox,
            K::MsComboBox,
            K::MsScrollbar,
            K::MsScrollContainer,
            K::MsListCtrl,
            K::MsHeaderControl,
            K::MsTabCtrl,
            K::MsEtchedFrameGroup,
            K::MsMessageBox,
            K::WonSimpleButton,
            K::WonScrollThumb,
            K::WonHeaderButton,
            K::WonInputBox,
            K::WonScrollbar,
            K::WonComboBox,
            K::WonScrollContainer,
            K::WonListCtrl,
            K::WonHeaderControl,
            K::WonTabCtrl,
            K::WonFrameComponent,
            K::WonButton,
        ];
        ALL.get(v.checked_sub(1)? as usize).copied()
    }
}

/// The C++ shell class a kind's widget is (its base class).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonShellBase {
    /// `WONShellComp : Component`.
    Component = 1,
    /// `WONShellButton : Button`.
    Button,
    /// `WONShellMsButton : MSButtonBase`.
    MsButton,
    /// `WONShellInput : InputBox`.
    Input,
    /// `WONShellContainer : Container`.
    Container,
    /// `WONShellCombo : ComboBox`.
    Combo,
    /// `WONShellBar : Scrollbar` (made `Scrollbar(a != 0)`).
    Scrollbar,
    /// `WONShellScroller : ScrollbarScroller`.
    Scroller,
    /// `WONShellHeader : MultiListHeader` (made `MultiListHeader((MultiListArea*)a)`).
    Header,
    /// `WONShellTab : TabCtrl`.
    Tab,
    /// `WONShellDialog : Dialog`.
    Dialog,
    /// `WONButton : Button` (the WonButton and WonHeaderButton kinds' shell; its base virtuals the Rust WONButton's).
    WonButton,
}

/// A base class's widget a kind makes (the host's `NewBase`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonShellBaseNew {
    InputBox = 1,
    ListArea,
    MultiListArea,
    Button,
    Label,
    /// `new WONButton`.
    WonButton,
}

/// A combo box's part member (the host's `ComboPart`: `mButton`, `mEdit`, `mListArea`, `mListBox`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonShellComboPart {
    Button = 1,
    Edit,
    ListArea,
    ListBox,
}

/// A virtual a shell overrides (its bit in the kind's mask). The arguments are the C++ ones as `isize` (a pointer
/// for a reference).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonShellVirt {
    /// `Virtual08()` (the size changed).
    SizeChanged = 0,
    /// `GetDesiredSize(*(int*)a, *(int*)b)`.
    DesiredSize,
    /// `Paint(*(Graphics*)a)`.
    Paint,
    /// `MouseDown(a, b, c)`.
    MouseDown,
    /// `MouseUp(a, b, c)`.
    MouseUp,
    /// `MouseMove(a, b)`.
    MouseMove,
    /// `MouseDrag(a, b)`.
    MouseDrag,
    /// `MouseEnter(a, b)`.
    MouseEnter,
    /// `MouseExit()`.
    MouseExit,
    /// `MouseWheel(a)` (0 or 1).
    MouseWheel,
    /// `KeyDown(a)` (0 or 1).
    KeyDown,
    /// `KeyChar(a)` (0 or 1).
    KeyChar,
    /// `KeyUp(a)` (0 or 1).
    KeyUp,
    /// `TimerEvent(a)` (0 or 1).
    TimerEvent,
    /// `GotFocus()`.
    GotFocus,
    /// `LostFocus()`.
    LostFocus,
    /// `AddedToParent()`.
    AddedToParent,
    /// `HandleComponentEvent((ComponentEvent*)a)`.
    HandleEvent,
    /// `SetEnabled(a != 0)`.
    SetEnabled,
    /// `SetVisible(a != 0)`.
    SetVisible,
}

/// The mask bit of `v`.
pub const fn bit(v: EeWonShellVirt) -> u64 {
    1u64 << (v as u32)
}

/// A deleted class's own method (`WONShell::Op(control, op, a, b)`): 0 for a control of another kind.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonShellOp {
    /// `MSButton::SetUseFrame2(a != 0)`.
    SetUseFrame2 = 1,
    /// `MSArrowButton::SetDirection(a)`.
    SetDirection,
    /// `MSTabButton::SetLowerAmount(a)`.
    SetLowerAmount,
    /// `MS3DFrame::SetFrameType(a)`.
    SetFrameType,
    /// `MS3DFrame::SetIsUp(a != 0)`.
    SetIsUp,
    /// `MSComboBox::SetDrawFrame`, `MSScrollContainer::SetDrawFrame(a != 0)`.
    SetDrawFrame,
    /// `MSScrollContainer::SetDraw3DFrame(a != 0)`.
    SetDraw3DFrame,
    /// `MSScrollbar`'s, `MSScrollContainer`'s, `MSTabCtrl`'s `SetTransparent(a != 0)`.
    SetTransparent,
    /// `MSListCtrl::SetHeaderHeight(a)`.
    SetHeaderHeight,
    /// `MSListCtrl::GetHeader()` (a `Component*`).
    GetHeader,
    /// `MSHeaderControl::SetColumn(a, *(const GUIString*)b)`.
    SetColumn,
    /// `MSTabCtrl::AddStandardTab(*(const GUIString*)a, (Container*)b)`.
    AddStandardTab,
    /// `MSEtchedFrameGroup::SetLabelText(*(const GUIString*)a)`.
    SetLabelText,
    /// `MSEtchedFrameGroup::AddContainedComponent((Component*)a)`.
    AddContainedComponent,
    /// `MSEtchedFrameGroup::GetLabel()` (a `Component*`).
    GetLabel,
    /// `MSMessageBox`'s `mButton1` (a `Component*`).
    GetButton1,
    /// the WON kinds' `Duplicate()`: a new widget (a `Component*`, not held).
    Duplicate,
    /// `WONScrollContainer::Duplicate()` on a scroll container or a list control.
    DuplicateScroll,
    /// `WONSimpleButton::SetImage(a, (Image*)b)`.
    SetImage,
    /// `WONSimpleButton::SetScaleImage(a != 0)`.
    SetScaleImage,
    /// `WONSimpleButton::SetCheckMouseButtonDown(a != 0)`.
    SetCheckMouseButtonDown,
    /// `SetFrame(*(const EeWonFrameIn*)a)` (a deep copy: the image duplicated).
    SetFrame,
    /// the kind's frame into `*(EeWonFrameIn*)a` (the image borrowed).
    GetFrame,
    /// `WONComboBox::mDrawFrame = a != 0`.
    SetDrawFrameField,
    /// `WONComboBox::mButtonInFrame = a != 0`.
    SetButtonInFrame,
    /// `WONScrollContainer::mTransparent = a != 0`.
    SetTransparentField,
    /// `WONScrollContainer::mHeaderHeight = a`.
    SetHeaderHeightField,
    /// `WONScrollContainer::SetCorner((Image*)a)`.
    SetCorner,
    /// `WONScrollContainer::mCorner` (borrowed).
    GetCorner,
    /// `WONScrollContainer::CopyAttributes((WONScrollContainer*)a)`.
    CopyScrollAttributes,
    /// `WONListCtrl::SetHeader((WONHeaderControl*)a)`.
    SetHeader,
    /// `WONListCtrl::SetStandarColumnHeader(a, *(const GUIString*)b[0], b[1])` (`b` two `intptr_t`s).
    SetStandardColumnHeader,
    /// `WONListCtrl::SetColumnHeader(a, (Component*)b[0], b[1])`.
    SetColumnHeader,
    /// `WONHeaderControl::SetColumn(a, *(const GUIString*)b[0], (int*)b[1])`.
    WonSetColumn,
    /// the skin (`WONTabCtrl::mSkin`, `WONHeaderControl::mSkin`) = `(EeWonSkin*)a`.
    SetSkin,
    /// `WONFrameComponent::SetFrameImage((Image*)a)` (shared).
    SetFrameImage,
    /// `WONFrameComponent::SetFrameLeft(b)` .. `SetFrameBottom(b)` (`a` 0..3).
    SetFrameBorder,
    /// `WONFrameComponent::GetFrameLeft()` .. `GetFrameBottom()` (`a` 0..3).
    GetFrameBorder,
}

impl EeWonShellOp {
    pub(crate) fn from_u32(v: u32) -> Option<Self> {
        use EeWonShellOp as O;
        const ALL: [O; 38] = [
            O::SetUseFrame2,
            O::SetDirection,
            O::SetLowerAmount,
            O::SetFrameType,
            O::SetIsUp,
            O::SetDrawFrame,
            O::SetDraw3DFrame,
            O::SetTransparent,
            O::SetHeaderHeight,
            O::GetHeader,
            O::SetColumn,
            O::AddStandardTab,
            O::SetLabelText,
            O::AddContainedComponent,
            O::GetLabel,
            O::GetButton1,
            O::Duplicate,
            O::DuplicateScroll,
            O::SetImage,
            O::SetScaleImage,
            O::SetCheckMouseButtonDown,
            O::SetFrame,
            O::GetFrame,
            O::SetDrawFrameField,
            O::SetButtonInFrame,
            O::SetTransparentField,
            O::SetHeaderHeightField,
            O::SetCorner,
            O::GetCorner,
            O::CopyScrollAttributes,
            O::SetHeader,
            O::SetStandardColumnHeader,
            O::SetColumnHeader,
            O::WonSetColumn,
            O::SetSkin,
            O::SetFrameImage,
            O::SetFrameBorder,
            O::GetFrameBorder,
        ];
        ALL.get(v.checked_sub(1)? as usize).copied()
    }
}

/// A call out of a kind (the C++ host's op).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonShellHostOp {
    /// the base class's virtual `a` (`EeWonShellVirt`) with `b`, `c`, `d` (the shell's `BaseCall`).
    Base = 1,
    /// `WONDrawPlain(*(Graphics*)a, *(const EeWonDrawOp*)b)`.
    Draw,
    /// Component's call `a` (`EeWonCompCall`) with `b`, `c`, `d` (the game: compobj.rs).
    Comp,
    /// Button's call `a` (`EeWonBtnCall`) with `b`, `c`, `d` (the game: the registered btnobj.rs object).
    Btn,
    /// MSButtonBase's call `a` (`EeWonMsBtnCall`) with `b`, `c`, `d` (the game: the registered msbtnobj.rs object).
    MsBtn,
    /// MSButtonBase's `mText->SetText(*(const GUIString*)a)`.
    WrapSetText,
    /// MSButtonBase's `mText->GetWidth()`.
    WrapWidth,
    /// `MultiListHeader::GetSortTypeForButton(this)`.
    SortType,
    /// a Rust widget object's call on another component (`a` it; `b` the object's kind << 16 | the call; `c`, `d`)
    /// (the game: the registered object).
    Call,
    /// `WONShellNew(a, b, c, d)`: a new widget of the kind `a` (a `Component*`, not yet held).
    New,
    /// a new widget of the base class `a` (`EeWonShellBaseNew`).
    NewBase,
    /// `((Component*)a)->AddRef()` when `b` > 0, else its `Release()`.
    Ref,
    /// the shell's own `Virtual08()` (through its vtable).
    SelfVirt,
    /// the skin layout host's op `a` with `b`, `c`, `d` (`ee_won_guicpp_skin_call`).
    SkinCall,
    /// `Fn2F6140((Component*)a, b, (Component*)c, d[0..5])`: the child's layout against a reference.
    Layout,
    /// a tab control's `mContainerLayout`.
    TabLayoutPoint,
    /// `((Label*)a)->SetText(*(const GUIString*)b)`.
    LabelSetText,
    /// `a`'s `SetFont(GetNamedFont("MSButton"))`, `b` its class (`EeWonShellBaseNew`: an input box or a list).
    NamedFont,
    /// a combo box's part `a` (`EeWonShellComboPart`) = `(Component*)b`.
    ComboPart,
    /// `((MSButtonBase*)a)->mText->GetWidth()`.
    WrapWidthOf,
    /// `((MSButtonBase*)a)->SetWrap(b != 0)`.
    SetWrap,
    /// `(new SameSizeLayout(a, true, true))->Add(b)->Add(c)`, executed on the shell's container.
    SameSize,
    /// `CenterLayout(this, a, true, false)` with `b` and `c` (when not 0) added, added to the shell's child layouts.
    CenterLayout,
    /// an image's method `a` (`EeWonWbImage`) on `(Image*)b` (a duplicate comes back held).
    Img,
    /// `WONDrawOne(*(Graphics*)a, *(const EeWonDrawOp*)b)` with the four images at `c` as the slots.
    DrawImages,
    /// WONButton's call: `ee_won_wonbtn_call(((WONButton*)a)->mWb, b, c[0..4])`.
    WonBtn,
    /// `((WONButton*)a)->SetButtonState(c[0], (Image*)c[1], c[2], (Font*)c[3], c[4] != 0)`.
    WonBtnState,
    /// `((WONButton*)a)->CopyAttributes((WONButton*)b)`.
    WonBtnCopy,
    /// `((Button*)a)->CopyAttributes((Button*)b)`.
    BtnCopy,
    /// `((Button*)a)->SetClickSound((Sound*)b)`.
    ClickSound,
    /// `((WrappedText*)a)->GetWidth()`.
    TextWidth,
    /// the shell's combo box part `a` (`EeWonShellComboPart`).
    ComboGet,
    /// the combo box `a`'s part `b` = `(Component*)c`.
    ComboPartOn,
    /// `((Component*)a)->GetDesiredSize(w, h)` (virtual) into the two ints at `b`.
    VDesiredSize,
    /// a new `ImageComponent` stretching `(Image*)a` (not held).
    NewStretchImage,
    /// `new WONMSSkin::MSImage(a, b, c, d)` (not held).
    NewMsImage,
    /// `GetNamedFont(a)` (a NUL-terminated name), held.
    GetNamedFont,
    /// `((RefCount*)a)->AddRef()` when `b` > 0, else its `Release()` (an image or a font).
    RefObj,
    // ---- MSMessageBox::Msg's statements (GuiShell.cpp's MSMessageBoxMsg until R6 WON GUI round 36: shell_msgbox.rs)
    /// `WONShellNew(EeWonShellKind::MsMessageBox, a)` (not held).
    MsgBoxNew,
    /// `CreateNativeWindow()` (not held).
    MsgWinNew,
    /// `((Window*)a)->SetParent((Window*)b)`.
    MsgWinParent,
    /// `((Window*)a)->SetTitle(*(const GUIString*)b)`.
    MsgWinTitle,
    /// `((Window*)a)->SetStyle(b)`.
    MsgWinStyle,
    /// `((Window*)a)->Create(WONRectangle(0, 0, b, c))`.
    MsgWinCreate,
    /// `((Window*)a)->AddComponent((Component*)b)`.
    MsgWinAdd,
    /// `WONShell::Op((Component*)a, (EeWonShellOp)b)`.
    MsgShellOp,
    /// `((Component*)a)->RequestFocus()`.
    MsgFocus,
    /// `((Window*)a)->RunDialog((Component*)b)`.
    MsgRunDialog,
    /// `((Window*)a)->Close()`.
    MsgWinClose,
}

/// The C++ host: `(shell, op, a, b, c, d) -> result`, `shell` the C++ `WONShell*` the kind belongs to.
pub type EeWonShellHostFn =
    Option<fn(shell: *mut c_void, op: EeWonShellHostOp, a: isize, b: isize, c: isize, d: isize) -> isize>;

/// The game's shell host (WindowManager.cpp's `ee_won_guicpp_shell_call` until R6 WON round 52): the makings the
/// kinds' Rust objects ask for that no Rust object of theirs answers. Every other op answers 0, as the C++ host's
/// default did (the component's, button's and other widgets' calls are their Rust objects', `Sh::call`).
///
/// # Safety
/// The ops' contracts: `a` a live component for `MsgShellOp`; a kind's or op's own number.
pub(crate) fn ee_won_shell_game_host(
    _shell: *mut c_void,
    op: EeWonShellHostOp,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
) -> isize {
    use crate::compmade::EeWonMadeClass as M;
    use EeWonShellHostOp as H;
    let made = |m: M| crate::compmade::ee_won_comp_made_new(m, 0) as isize;
    match op {
        // `WONShellNew(a, b, c, d)` (a Rust-made base and its kind's shell: R6 WON GUI round 51)
        H::New => EeWonShellKind::from_u32(a as u32).map_or(0, |k| shell_new_game(k, b, c, d)),
        // the base classes' `new`: Rust-made (compmade.rs; WindowManager.cpp's NewBase until R6 WON round 52)
        H::NewBase => match a {
            x if x == EeWonShellBaseNew::InputBox as isize => made(M::InputBox),
            x if x == EeWonShellBaseNew::ListArea as isize => made(M::ListArea),
            x if x == EeWonShellBaseNew::MultiListArea as isize => made(M::MultiListArea),
            x if x == EeWonShellBaseNew::Button as isize => made(M::Button),
            x if x == EeWonShellBaseNew::WonButton as isize => shell_new_game(EeWonShellKind::WonButton, 0, 0, 0),
            _ => crate::compmade::ee_won_label_made_new() as isize,
        },
        // `WONNewMsImage(a, b, c, d)`: an MS skin image's handle (no reference)
        H::NewMsImage => crate::gamewin::image_host().map_or(0, |h| {
            let i = crate::imgobj::ee_won_image_new_ms(h, a as u8, b as u8, c as i32, d as i32);
            crate::imgobj::ee_won_image_handle(i) as isize
        }),
        // MSMessageBox::Msg's box (the kind over its buttons' count), its window (`CreateNativeWindow`) and its
        // kind's op (`WONShell::Op(a, b)`)
        H::MsgBoxNew => shell_new_game(EeWonShellKind::MsMessageBox, a, 0, 0),
        H::MsgWinNew => crate::gamewin::new_window(),
        H::MsgShellOp => {
            let s = Handle::<EeWonShell>::from_raw(registry::handle_of::<EeWonShell>(a));
            EeWonShellOp::from_u32(b as u32).map_or(0, |op| ee_won_shell_op(s, op, 0, 0))
        }
        _ => 0,
    }
}

/// `WONShellNew(k, a, b, c)` in the game: a new widget of the kind (no reference yet), over the game's host.
fn shell_new_game(k: EeWonShellKind, a: isize, b: isize, c: isize) -> isize {
    // SAFETY: the game's host; the kind's own arguments
    unsafe { crate::compmade::ee_won_shell_made_new(k, Some(ee_won_shell_game_host), a, b, c) as isize }
}

/// `WONShellNew(k, a, b, c)` for the game's C++ callers (WONGUIShell.h).
pub fn ee_won_shell_new_game(k: EeWonShellKind, a: isize, b: isize, c: isize) -> *mut c_void {
    shell_new_game(k, a, b, c) as *mut c_void
}

/// The game's shell host (None in a driver's world).
pub(crate) fn game_host() -> EeWonShellHostFn {
    crate::compobj::is_real_game().then_some(ee_won_shell_game_host as _)
}

/// `WONShellNew(k, a, b, c)` in the game: a new widget of the kind (no reference yet); None in a driver's world.
pub(crate) fn game_new(k: EeWonShellKind, a: isize, b: isize, c: isize) -> Option<isize> {
    crate::compobj::is_real_game().then(|| shell_new_game(k, a, b, c))
}

/// A kind's view of its shell: the widget (`Component*`), the C++ shell and its host.
pub struct Sh {
    comp: isize,
    me: usize,
    host: EeWonShellHostFn,
}

impl Sh {
    /// A view over no widget (the skin's: skinobj.rs), its calls the host's with no shell.
    pub(crate) fn detached(host: EeWonShellHostFn) -> Sh {
        Sh { comp: 0, me: 0, host }
    }
    /// The widget, a `Component*`.
    pub fn comp(&self) -> isize {
        self.comp
    }
    /// One host op.
    pub fn host(&self, op: EeWonShellHostOp, a: isize, b: isize, c: isize, d: isize) -> isize {
        use crate::guihost::EeWonWbImage as I;
        use crate::guihost::EeWonWbText as T;
        let wrap = |w: Option<isize>, which: T, c: isize| crate::wrapobj::game_wrap_op(w?, which, c);
        let r = match op {
            EeWonShellHostOp::Ref | EeWonShellHostOp::RefObj => crate::gamewin::rf(a, b > 0),
            EeWonShellHostOp::Img if a == I::Hold as isize || a == I::Release as isize => {
                crate::gamewin::rf(b, a == I::Hold as isize)
            }
            // the Graphics' own in the game (gfxrun.rs: GuiShell.cpp's case went, R6 WON GUI round 38)
            EeWonShellHostOp::Draw if crate::compobj::is_game() => {
                crate::gfxrun::game_op(crate::guihost::EeWonGuiOp::Draw, a, b)
            }
            // one operation with the four images `c` as its slots (R6 WON GUI round 44: GuiShell.cpp's case went)
            EeWonShellHostOp::DrawImages if crate::compobj::is_real_game() => {
                // SAFETY: `c` points at four image pointers (draw_images' contract)
                let images = unsafe { *(c as *const [*mut c_void; 4]) };
                let slots = crate::gfxrun::EeWonDrawSlots { images, ..Default::default() };
                // SAFETY: the live Graphics `a` and operation `b` (the op's contract); the images live
                unsafe { crate::leafpaint::draw_one(a, b, &slots) };
                Some(0)
            }
            // the MS buttons' and the skins' wrapped texts (wrapobj.rs, R6 WON GUI round 40)
            EeWonShellHostOp::WrapSetText => wrap(crate::wrapobj::msbtn_text(self.comp), T::SetText, a),
            EeWonShellHostOp::WrapWidth => wrap(crate::wrapobj::msbtn_text(self.comp), T::Width, 0),
            EeWonShellHostOp::WrapWidthOf => wrap(crate::wrapobj::msbtn_text(a), T::Width, 0),
            EeWonShellHostOp::SetWrap => wrap(crate::wrapobj::msbtn_text(a), T::SetWrap, b),
            EeWonShellHostOp::TextWidth => crate::wrapobj::game_wrap_op(a, T::Width, 0),
            // a combo box's parts in place (R6 WON GUI round 41)
            EeWonShellHostOp::ComboPart => crate::comboobj::game_set_part(self.comp, crate::comboobj::shell_part(a), b),
            EeWonShellHostOp::ComboPartOn => crate::comboobj::game_set_part(a, crate::comboobj::shell_part(b), c),
            EeWonShellHostOp::ComboGet => crate::comboobj::game_part(self.comp, crate::comboobj::shell_part(a)),
            // an image's size and duplicate (R6 WON GUI round 41: GuiHost.cpp's ImageOp went)
            EeWonShellHostOp::Img if crate::compobj::is_game() => {
                crate::gamewin::wonbtn_op(crate::guihost::EeWonGuiOp::WbImage, a, b, 0)
            }
            // a WONButton's calls on its Rust button (`wb`, `wb_state` and `wb_copy` make them directly when the
            // registry has it; GuiHost.cpp's cases went, R6 WON GUI round 41)
            EeWonShellHostOp::WonBtn | EeWonShellHostOp::WonBtnState | EeWonShellHostOp::WonBtnCopy
                if crate::compobj::is_game() =>
            {
                game_wonbtn(op, a, b, c)
            }
            // `((Label*)a)->SetText(*(const GUIString*)b)`: its wrapped text's, then the label's own
            EeWonShellHostOp::LabelSetText if crate::compobj::is_game() => {
                let w = crate::wrapobj::label_text(a);
                let l = registry::lookup_arc::<crate::labelobj::EeWonLabel>(a);
                match (w, l) {
                    (Some(w), Some(l)) => {
                        crate::wrapobj::game_wrap_op(w, T::SetText, b);
                        l.call(crate::labelobj::EeWonLabelCall::TextSet, 1, 0, 0);
                        Some(0)
                    }
                    _ => None,
                }
            }
            // `MultiListHeader::GetSortTypeForButton(comp)` over the game's answers (gamewin.rs common_op)
            EeWonShellHostOp::SortType if crate::compobj::is_game() => {
                let out = |op: crate::guihost::EeWonGuiOp, a: isize, b: isize, c: isize, _: isize| {
                    crate::gamewin::common_op(0, op, a, b, c).unwrap_or(0)
                };
                Some(crate::guisplit::sort_type_for_button(self.comp, &out) as isize)
            }
            // a tab control's container layout point (`mContainerLayout`, read in place)
            EeWonShellHostOp::TabLayoutPoint if crate::compobj::is_game() => {
                // SAFETY: the game's live tab control, its SmartPtr member at the registered offset
                crate::gamefwd::member(self.comp, |at| at.tab_container_layout).map(|p| unsafe { *(p as *const isize) })
            }
            // a named font, held (`a` the NUL-terminated name)
            EeWonShellHostOp::GetNamedFont if crate::compobj::is_game() && a != 0 => {
                // SAFETY: the op's contract: a NUL-terminated name
                let name = unsafe { std::ffi::CStr::from_ptr(a as *const std::ffi::c_char) };
                let n = name.to_bytes();
                let f =
                    crate::gamewin::wm(crate::wmobj::EeWonWmCall::GetNamedFont, n.as_ptr() as isize, n.len() as isize);
                if let Some(f) = f.filter(|&f| f != 0) {
                    crate::gamewin::rf(f, true);
                }
                f
            }
            // the MSButton font on an input box or a list (`b` its class)
            EeWonShellHostOp::NamedFont if crate::compobj::is_game() => {
                if b == crate::shell::EeWonShellBaseNew::InputBox as isize {
                    crate::gamewin::wm(crate::wmobj::EeWonWmCall::GetNamedFont, b"MSButton".as_ptr() as isize, 8)
                        .and_then(|f| crate::inputobj::game_set_font(a, f))
                } else {
                    crate::gamefwd::list_set_named_font(a, "MSButton")
                }
            }
            _ if crate::compobj::is_real_game() => game_host_op(self.comp, op, a, b, c, d),
            _ => crate::gamewin::msgbox_op(op, a, b, c),
        };
        if let Some(r) = r {
            return r;
        }
        match self.host {
            Some(h) => h(self.me as *mut c_void, op, a, b, c, d),
            None => 0,
        }
    }
}

/// A WONButton's call (`b` the call, `c` its four arguments), state (`b` its five) or copy (from `b`) on the game's
/// button `a`'s Rust button. None without one.
fn game_wonbtn(op: EeWonShellHostOp, a: isize, b: isize, c: isize) -> Option<isize> {
    use crate::wonbtnobj::{EeWonWbCall, EeWonWonButton};
    let w = registry::lookup_arc::<EeWonWonButton>(a)?;
    Some(match op {
        EeWonShellHostOp::WonBtn => {
            // SAFETY: `b` an EeWonWbCall, `c` four words (the op's contract)
            let (k, x) = unsafe { (std::mem::transmute::<u32, EeWonWbCall>(b as u32), *(c as *const [isize; 4])) };
            w.call(k, x[0], x[1], x[2], x[3])
        }
        EeWonShellHostOp::WonBtnState => {
            // SAFETY: `b` five words (the op's contract)
            let x = unsafe { *(b as *const [isize; 5]) };
            w.set_button_state(x[0] as i32, x[1], x[2] as i32, x[3], x[4] != 0);
            0
        }
        _ => {
            let f = registry::lookup_arc::<EeWonWonButton>(b)?;
            w.copy_attributes(&f, b);
            0
        }
    })
}

impl Sh {
    /// The base class's virtual `v`.
    pub fn base(&self, v: EeWonShellVirt, a: isize, b: isize, c: isize) -> isize {
        if crate::compobj::is_real_game() {
            // the layers below the shell's (R6 WON GUI round 45: the shell's C++ BaseCall went)
            return crate::compobj::ee_won_comp_base(self.comp as *mut c_void, call_of(v), a, b, c);
        }
        self.host(EeWonShellHostOp::Base, v as isize, a, b, c)
    }
    /// Component's call `k` (the C++ `KCall`).
    pub fn comp_call(&self, k: EeWonCompCall, a: isize, b: isize, c: isize) -> isize {
        if crate::compobj::is_game() {
            return crate::compobj::Comp::new(crate::compobj::host()).call(self.comp, k, a, b, c);
        }
        self.host(EeWonShellHostOp::Comp, k as isize, a, b, c)
    }
    /// Button's call `k` (the C++ `BCall`).
    pub fn btn(&self, k: EeWonBtnCall, a: isize, b: isize, c: isize) -> isize {
        // SAFETY: the kind's type; the widget is live for its own call
        match registry::lookup::<EeWonButton>(self.comp) {
            Some(o) => o.call(k, a, b, c),
            None => self.host(EeWonShellHostOp::Btn, k as isize, a, b, c),
        }
    }
    /// MSButtonBase's call `k` (the C++ `MCall`).
    pub fn msb(&self, k: EeWonMsBtnCall, a: isize, b: isize, c: isize) -> isize {
        match registry::lookup_arc::<EeWonMsButton>(self.comp) {
            Some(o) => o.call(k, a, b, c),
            None => self.host(EeWonShellHostOp::MsBtn, k as isize, a, b, c),
        }
    }
    /// An `Arc`-registered Rust widget object's call on another component `p` (the registry's `kind`).
    fn call_on_arc<T: CallObject + registry::Registered + Send + Sync>(
        &self,
        p: isize,
        k: T::Call,
        a: isize,
        b: isize,
    ) -> isize {
        match registry::lookup_arc::<T>(p) {
            Some(o) => o.call_obj(k, a, b),
            None => self.host(EeWonShellHostOp::Call, p, ((T::KIND as isize) << 16) | T::code(k), a, b),
        }
    }
    /// A handle-table Rust widget object's call on another component `p` (the registry's `kind`).
    fn call_on_h<T: CallObject + ee_won_core::handles::Handled + registry::Registered>(
        &self,
        p: isize,
        k: T::Call,
        a: isize,
        b: isize,
    ) -> isize {
        match registry::lookup::<T>(p) {
            Some(o) => o.call_obj(k, a, b),
            None => self.host(EeWonShellHostOp::Call, p, ((T::KIND as isize) << 16) | T::code(k), a, b),
        }
    }
    /// Component's call on `p` (`p->SetSize(..)`, ...).
    pub fn comp_on(&self, p: isize, k: EeWonCompCall, a: isize, b: isize) -> isize {
        if crate::compobj::is_game() {
            return crate::compobj::Comp::new(crate::compobj::host()).call(p, k, a, b, 0);
        }
        self.host(EeWonShellHostOp::Call, p, k as isize, a, b)
    }
    pub fn btn_on(&self, p: isize, k: EeWonBtnCall, a: isize, b: isize) -> isize {
        self.call_on_h::<EeWonButton>(p, k, a, b)
    }
    pub fn list_on(&self, p: isize, k: crate::listobj::EeWonListCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<crate::listobj::EeWonList>(p, k, a, b)
    }
    pub fn ct_on(&self, p: isize, k: crate::ctobj::EeWonCtCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<crate::ctobj::EeWonContainer>(p, k, a, b)
    }
    pub fn label_on(&self, p: isize, k: crate::labelobj::EeWonLabelCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<crate::labelobj::EeWonLabel>(p, k, a, b)
    }
    pub fn scroller_on(&self, p: isize, k: crate::scrollerobj::EeWonScrollerCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<crate::scrollerobj::EeWonScroller>(p, k, a, b)
    }
    pub fn bar_on(&self, p: isize, k: crate::barobj::EeWonBarCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<crate::barobj::EeWonScrollbar>(p, k, a, b)
    }
    pub fn mhead_on(&self, p: isize, k: crate::multiobj::EeWonMHeadCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<crate::multiobj::EeWonMHead>(p, k, a, b)
    }
    pub fn msb_on(&self, p: isize, k: EeWonMsBtnCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<EeWonMsButton>(p, k, a, b)
    }
    pub fn dlg_on(&self, p: isize, k: crate::dialogobj::EeWonDlgCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<crate::dialogobj::EeWonDialog>(p, k, a, b)
    }
    pub fn tab_on(&self, p: isize, k: crate::tabobj::EeWonTabCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<crate::tabobj::EeWonTabCtrl>(p, k, a, b)
    }
    /// Another shell's own method (`WONShell::Op(p, op, a, b)`).
    pub fn shell_on(&self, p: isize, op: EeWonShellOp, a: isize, b: isize) -> isize {
        self.call_on_h::<EeWonShell>(p, op, a, b)
    }
    /// The shell's own container's `Fn2F6140(child, flags, reference, r[0..5])`.
    pub fn layout(&self, child: isize, flags: i32, reference: isize, r: [i32; 5]) {
        self.host(EeWonShellHostOp::Layout, child, flags as isize, reference, r.as_ptr() as isize);
    }
    /// The skins' layout `kind` of the widget (`WONSkinLayout(this, kind, a, b, c, w, h)`): the kind answers its own
    /// fields and parts, the C++ skin host the rest.
    pub fn skin_layout(
        &self,
        kind: crate::skinlay::EeWonSkinLayKind,
        a: i32,
        b: isize,
        c: i32,
        wh: Option<(isize, isize)>,
    ) {
        let (mut w, mut h) = (0i32, 0i32);
        if let Some((pw, ph)) = wh {
            // SAFETY: the C++ passes two live ints
            unsafe {
                w = *(pw as *const i32);
                h = *(ph as *const i32);
            }
        }
        crate::skinlay::layout(kind, self.comp as *mut c_void, Some(shell_skin_host), a, b, c, &mut w, &mut h);
        if let Some((pw, ph)) = wh {
            // SAFETY: as above
            unsafe {
                *(pw as *mut i32) = w;
                *(ph as *mut i32) = h;
            }
        }
    }
    /// MSButtonBase's `MSet(f, v)`.
    pub fn msb_set(&self, f: EeWonMsBtnField, v: i32) {
        self.msb(EeWonMsBtnCall::Set, f as isize, v as isize, 0);
    }
    /// Component's `SetComponentFlags(f, on)`.
    pub fn set_flags(&self, f: i32, on: bool) {
        self.comp_call(EeWonCompCall::SetFlags, f as isize, on as isize, 0);
    }
    /// Component's `SetDesiredSize(w, h)`.
    pub fn set_desired_size(&self, w: i32, h: i32) {
        self.comp_call(EeWonCompCall::SetDesiredSize, w as isize, h as isize, 0);
    }
    /// Component's `SetSize(w, h)`.
    pub fn set_size(&self, w: i32, h: i32) {
        self.comp_call(EeWonCompCall::SetSize, w as isize, h as isize, 0);
    }
    /// Button's `SetButtonFlags(f, on)`.
    pub fn set_button_flags(&self, f: u32, on: bool) {
        self.btn(EeWonBtnCall::SetButtonFlags, f as isize, on as isize, 0);
    }
    /// Button's flags (`GetButtonFlags()`).
    pub fn button_flags(&self) -> u32 {
        self.btn(EeWonBtnCall::GetField, EeWonBtnField::Flags as isize, 0, 0) as u32
    }
    /// `IsPressed()`.
    pub fn is_pressed(&self) -> bool {
        self.button_flags() & 0x20 != 0
    }
    /// `IsChecked()`.
    pub fn is_checked(&self) -> bool {
        self.button_flags() & 0x04 != 0
    }
    /// The widget's width, height and disabled bit (compmem.rs's block).
    pub fn width(&self) -> i32 {
        crate::compmem::width(self.comp)
    }
    pub fn height(&self) -> i32 {
        crate::compmem::height(self.comp)
    }
    pub fn is_disabled(&self) -> bool {
        crate::compmem::is_disabled(self.comp)
    }
    /// One draw operation on the Graphics `g`.
    pub fn draw(&self, g: isize, o: &EeWonDrawOp) {
        self.host(EeWonShellHostOp::Draw, g, o as *const EeWonDrawOp as isize, 0, 0);
    }
    /// One draw operation on the Graphics `g` with the four images as its slots.
    pub fn draw_images(&self, g: isize, o: &EeWonDrawOp, images: &[isize; 4]) {
        self.host(EeWonShellHostOp::DrawImages, g, o as *const EeWonDrawOp as isize, images.as_ptr() as isize, 0);
    }
    /// An image's method (`Hold`, `Release`, `Width`, `Height`, `Duplicate`).
    pub fn img(&self, which: crate::guihost::EeWonWbImage, img: isize) -> isize {
        self.host(EeWonShellHostOp::Img, which as isize, img, 0, 0)
    }
    /// A component's `AddRef` (`n` > 0) or `Release`.
    pub fn comp_ref(&self, p: isize, n: isize) {
        self.host(EeWonShellHostOp::Ref, p, n, 0, 0);
    }
    /// The object a C++ forwarder passes for `p` (its Rust object, in the game; `p` itself in a driver).
    pub fn obj_of<T>(&self, p: isize, kind: EeWonGuiKind) -> isize {
        let o = registry::find(p, kind) as isize;
        if o != 0 {
            o
        } else {
            p
        }
    }
    /// WONButton's call `k` on `p` (its Rust object in the game, else the host's `WonBtn` op).
    pub fn wb(&self, p: isize, k: crate::wonbtnobj::EeWonWbCall, a: [isize; 4]) -> isize {
        use crate::wonbtnobj::EeWonWonButton;
        match registry::lookup_arc::<EeWonWonButton>(p) {
            Some(o) => o.call(k, a[0], a[1], a[2], a[3]),
            None => self.host(EeWonShellHostOp::WonBtn, p, k as isize, a.as_ptr() as isize, 0),
        }
    }
    /// WONButton's field `f` = `v` on `p`.
    pub fn wb_set(&self, p: isize, f: crate::wonbtnobj::EeWonWbField, v: i32) {
        self.wb(p, crate::wonbtnobj::EeWonWbCall::Set, [f as isize, v as isize, 0, 0]);
    }
    /// `((WONButton*)p)->SetButtonState(s, image, color, font, checked)`.
    pub fn wb_state(&self, p: isize, s: i32, image: isize, color: i32, font: isize, checked: bool) {
        use crate::wonbtnobj::EeWonWonButton;
        match registry::lookup_arc::<EeWonWonButton>(p) {
            Some(o) => o.set_button_state(s, image, color, font, checked),
            None => {
                let a = [s as isize, image, color as isize, font, checked as isize];
                self.host(EeWonShellHostOp::WonBtnState, p, a.as_ptr() as isize, 0, 0);
            }
        }
    }
    /// `((WONButton*)to)->CopyAttributes((WONButton*)from)`.
    pub fn wb_copy(&self, to: isize, from: isize) {
        use crate::wonbtnobj::EeWonWonButton;
        let t = registry::lookup_arc::<EeWonWonButton>(to);
        let f = registry::lookup_arc::<EeWonWonButton>(from);
        match (t, f) {
            (Some(t), Some(f)) => t.copy_attributes(&f, from),
            _ => {
                self.host(EeWonShellHostOp::WonBtnCopy, to, from, 0, 0);
            }
        }
    }
    /// `WONButton::Duplicate()` of `p`: a new WONButton with `p`'s attributes (not held).
    pub fn wb_duplicate(&self, p: isize) -> isize {
        let n = self.host(EeWonShellHostOp::NewBase, EeWonShellBaseNew::WonButton as isize, 0, 0, 0);
        self.wb_copy(n, p);
        n
    }
    /// ComboBox's call `k` on `p`.
    pub fn combo_on(&self, p: isize, k: crate::comboobj::EeWonComboCall, a: isize, b: isize) -> isize {
        self.call_on_arc::<crate::comboobj::EeWonComboBox>(p, k, a, b)
    }
    /// The Windows skin's paint `p` (`WONMsPaint(g, p, text)`): its plan's operations, the text call the MS button
    /// base's `DrawButtonText` when `text`.
    pub fn ms_paint(&self, g: isize, p: &EeWonMsPaint, text: bool) {
        let mut plan = Plan::default();
        plan.paint(p);
        for o in &plan.ops {
            if o.kind == EE_WON_DRAW_CALL {
                if text && o.a == EE_WON_MSPAINT_CALL_TEXT {
                    self.msb(EeWonMsBtnCall::DrawButtonText, g, o.b as isize, o.c as isize);
                }
            } else {
                self.draw(g, o);
            }
        }
    }
}

/// `WONMsPaintOf(kind, width, height, flags, a, b, c)`.
pub(crate) fn ms_paint_of(kind: EeWonMsPaintKind, w: i32, h: i32, flags: u32, a: i32, b: i32, c: i32) -> EeWonMsPaint {
    EeWonMsPaint { kind, flags, width: w, height: h, a, b, c, d: 0, e: 0 }
}

/// The length of a C++ `GUIString` at `p` (its data pointer first), read in place.
///
/// # Safety
/// `p` is a live `GUIString` (or NULL: 0).
pub(crate) unsafe fn gui_string_len(p: isize) -> usize {
    if p == 0 {
        return 0;
    }
    // SAFETY: a GUIString is its `GUIStringData*` (the contract)
    let data = unsafe { *(p as *const *const c_void) };
    // SAFETY: the data is a live GUIStringData or NULL
    unsafe { crate::guistrobj::data_units(data) }.len()
}

/// A deleted class as a Rust kind.
pub trait ShellKind: Send + Sync {
    /// The class's name.
    fn name(&self) -> &'static CStr;
    /// The virtuals the class overrides (bits of [`EeWonShellVirt`]).
    fn overrides(&self) -> u64;
    /// The constructor's body (`args` the shell's constructor arguments).
    fn init(&self, _sh: &Sh, _args: [isize; 3]) {}
    /// An overridden virtual.
    fn virt(&self, sh: &Sh, v: EeWonShellVirt, a: isize, b: isize, c: isize) -> isize;
    /// One of the class's own methods.
    fn op(&self, _sh: &Sh, _op: EeWonShellOp, _a: isize, _b: isize) -> isize {
        0
    }
    /// The destructor's body.
    fn free(&self, _sh: &Sh) {}
    /// A skin layout's question `w` (a part or field `which` of the receiver) when the kind holds the answer.
    fn skin(&self, _sh: &Sh, _w: crate::skinlay::EeWonSkinLay, _which: isize) -> Option<isize> {
        None
    }
    /// Any skin layout host op `w` (`b`, `c`, `d` its arguments) when the kind answers it (asked before `skin`).
    fn skin_op(&self, _sh: &Sh, _w: isize, _b: isize, _c: isize, _d: isize) -> Option<isize> {
        None
    }
}

/// A Rust widget object a kind calls on another component (the registry's).
pub trait CallObject {
    type Call: Copy;
    fn call_obj(&self, k: Self::Call, a: isize, b: isize) -> isize;
    fn code(k: Self::Call) -> isize;
}
macro_rules! call_object {
    ($t:ty, $c:ty) => {
        impl CallObject for $t {
            type Call = $c;
            fn call_obj(&self, k: $c, a: isize, b: isize) -> isize {
                self.call(k, a, b, 0)
            }
            fn code(k: $c) -> isize {
                k as isize
            }
        }
    };
}
call_object!(EeWonButton, EeWonBtnCall);
call_object!(crate::listobj::EeWonList, crate::listobj::EeWonListCall);
call_object!(crate::ctobj::EeWonContainer, crate::ctobj::EeWonCtCall);
call_object!(crate::labelobj::EeWonLabel, crate::labelobj::EeWonLabelCall);
call_object!(crate::scrollerobj::EeWonScroller, crate::scrollerobj::EeWonScrollerCall);
call_object!(crate::barobj::EeWonScrollbar, crate::barobj::EeWonBarCall);
call_object!(crate::multiobj::EeWonMHead, crate::multiobj::EeWonMHeadCall);
call_object!(EeWonMsButton, EeWonMsBtnCall);
call_object!(crate::dialogobj::EeWonDialog, crate::dialogobj::EeWonDlgCall);
call_object!(crate::comboobj::EeWonComboBox, crate::comboobj::EeWonComboCall);
impl CallObject for crate::tabobj::EeWonTabCtrl {
    type Call = crate::tabobj::EeWonTabCall;
    fn call_obj(&self, k: crate::tabobj::EeWonTabCall, a: isize, b: isize) -> isize {
        self.call(k, a, b)
    }
    fn code(k: crate::tabobj::EeWonTabCall) -> isize {
        k as isize
    }
}
impl CallObject for EeWonShell {
    type Call = EeWonShellOp;
    fn call_obj(&self, k: EeWonShellOp, a: isize, b: isize) -> isize {
        self.op(k, a, b)
    }
    fn code(k: EeWonShellOp) -> isize {
        k as isize
    }
}

/// The skin layouts' host for a shell's widget: the kind's answers, else the C++ skin host (through the shell's).
fn shell_skin_host(me: *mut c_void, op: crate::guihost::EeWonGuiOp, a: isize, b: isize, c: isize, d: isize) -> isize {
    use crate::skinlay::EeWonSkinLay as L;
    let Some(s) = registry::lookup::<EeWonShell>(me as isize) else {
        return 0;
    };
    if op != crate::guihost::EeWonGuiOp::SkinLay {
        return 0;
    }
    if let Some(r) = s.imp.skin_op(&s.sh, a, b, c, d) {
        return r;
    }
    let w = match a {
        x if x == L::Part as isize => Some(L::Part),
        x if x == L::Field as isize => Some(L::Field),
        _ => None,
    };
    if let Some(w) = w {
        if let Some(r) = s.imp.skin(&s.sh, w, c) {
            return r;
        }
    }
    // the game's own (R6 WON GUI round 46: the skin layouts' host went)
    if let Some(r) = crate::gamehost::skin_op(me as isize, a, b, c, d) {
        return r;
    }
    s.sh.host(EeWonShellHostOp::SkinCall, a, b, c, d)
}

/// A shell's Rust state: its view and its kind.
pub struct EeWonShell {
    sh: Sh,
    kind: EeWonShellKind,
    imp: Box<dyn ShellKind>,
}

static SHELL_TABLE: HandleTable<EeWonShell> = HandleTable::new(41);

impl Handled for EeWonShell {
    fn handle_table() -> &'static HandleTable<Self> {
        &SHELL_TABLE
    }
}

impl EeWonShell {
    /// A shell over `imp` (another crate's kinds make theirs with this).
    pub fn new(
        kind: EeWonShellKind,
        imp: Box<dyn ShellKind>,
        comp: isize,
        me: *mut c_void,
        host: EeWonShellHostFn,
    ) -> Self {
        EeWonShell { sh: Sh { comp, me: me as usize, host }, kind, imp }
    }
    pub fn sh(&self) -> &Sh {
        &self.sh
    }
    pub fn kind(&self) -> EeWonShellKind {
        self.kind
    }
    pub fn overrides(&self) -> u64 {
        self.imp.overrides()
    }
    pub fn init(&self, args: [isize; 3]) {
        self.imp.init(&self.sh, args)
    }
    pub fn virt(&self, v: EeWonShellVirt, a: isize, b: isize, c: isize) -> isize {
        self.imp.virt(&self.sh, v, a, b, c)
    }
    pub fn op(&self, op: EeWonShellOp, a: isize, b: isize) -> isize {
        self.imp.op(&self.sh, op, a, b)
    }
    pub fn name(&self) -> &'static CStr {
        self.imp.name()
    }
    /// The kind's answer to a skin layout op (`ShellKind::skin_op`).
    pub fn imp_skin_op(&self, w: isize, b: isize, c: isize, d: isize) -> Option<isize> {
        self.imp.skin_op(&self.sh, w, b, c, d)
    }
}

/// The C++ shell class of `kind`'s widget.
pub(crate) fn ee_won_shell_base(kind: EeWonShellKind) -> EeWonShellBase {
    crate::shell_won::base(kind).unwrap_or_else(|| crate::shell_ms::base(kind))
}

/// A new shell of `kind` for the widget `comp` (a `Component*`), its C++ shell `me` and host.
pub(crate) fn ee_won_shell_new(
    kind: EeWonShellKind,
    comp: *mut c_void,
    me: *mut c_void,
    host: EeWonShellHostFn,
) -> Handle<EeWonShell> {
    let made = ee_won_core::handles::insert_handle(EeWonShell::new(
        kind,
        crate::shell_won::make(kind).unwrap_or_else(|| crate::shell_ms::make(kind)),
        comp as isize,
        me,
        host,
    ));
    registry::register(comp, EeWonGuiKind::Shell, made.raw() as *const c_void);
    // the kind's overrides: the widget's most derived layer (R6 WON GUI round 45: the shells' C++ virtuals went)
    if crate::compobj::is_real_game() {
        crate::compkind::push(comp as isize, Some(shell_layer), made.raw() as isize);
    }
    made
}

/// The shell virtual of a component call, None for a call no kind overrides.
fn virt_of(k: EeWonCompCall) -> Option<EeWonShellVirt> {
    use EeWonCompCall as C;
    use EeWonShellVirt as V;
    Some(match k {
        C::SizeChanged => V::SizeChanged,
        C::DesiredSize => V::DesiredSize,
        C::Paint => V::Paint,
        C::MouseDown => V::MouseDown,
        C::MouseUp => V::MouseUp,
        C::MouseMove => V::MouseMove,
        C::MouseDrag => V::MouseDrag,
        C::MouseEnter => V::MouseEnter,
        C::MouseExit => V::MouseExit,
        C::MouseWheel => V::MouseWheel,
        C::KeyDown => V::KeyDown,
        C::KeyChar => V::KeyChar,
        C::KeyUp => V::KeyUp,
        C::TimerEvent => V::TimerEvent,
        C::GotFocus => V::GotFocus,
        C::LostFocus => V::LostFocus,
        C::AddedToParent => V::AddedToParent,
        C::HandleEvent => V::HandleEvent,
        C::SetEnabled => V::SetEnabled,
        C::SetVisible => V::SetVisible,
        _ => return None,
    })
}

/// The component call of a shell virtual (a kind's base call).
fn call_of(v: EeWonShellVirt) -> EeWonCompCall {
    use EeWonCompCall as C;
    use EeWonShellVirt as V;
    match v {
        V::SizeChanged => C::SizeChanged,
        V::DesiredSize => C::DesiredSize,
        V::Paint => C::Paint,
        V::MouseDown => C::MouseDown,
        V::MouseUp => C::MouseUp,
        V::MouseMove => C::MouseMove,
        V::MouseDrag => C::MouseDrag,
        V::MouseEnter => C::MouseEnter,
        V::MouseExit => C::MouseExit,
        V::MouseWheel => C::MouseWheel,
        V::KeyDown => C::KeyDown,
        V::KeyChar => C::KeyChar,
        V::KeyUp => C::KeyUp,
        V::TimerEvent => C::TimerEvent,
        V::GotFocus => C::GotFocus,
        V::LostFocus => C::LostFocus,
        V::AddedToParent => C::AddedToParent,
        V::HandleEvent => C::HandleEvent,
        V::SetEnabled => C::SetEnabled,
        V::SetVisible => C::SetVisible,
    }
}

/// The shell's layer: the calls its kind overrides (its mask), the others the base classes' layers below.
fn shell_layer(
    _me: *mut c_void,
    obj: *mut c_void,
    k: EeWonCompCall,
    a: isize,
    b: isize,
    c: isize,
    done: &mut bool,
) -> isize {
    let Some(s) = Handle::<EeWonShell>::from_raw(obj as usize).get() else {
        *done = false;
        return 0;
    };
    match virt_of(k) {
        Some(v) if s.overrides() & bit(v) != 0 => s.virt(v, a, b, c),
        _ => {
            *done = false;
            0
        }
    }
}

/// The kind's override mask (0 for a shell that is gone).
#[cfg(test)]
pub(crate) fn ee_won_shell_overrides(s: Handle<EeWonShell>) -> u64 {
    s.get().map_or(0, |s| s.overrides())
}

/// The constructor's body (the arguments are what the kind's constructor takes).
pub(crate) fn ee_won_shell_init(s: Handle<EeWonShell>, a: isize, b: isize, c: isize) {
    if let Some(s) = s.get() {
        s.init([a, b, c]);
    }
}

/// An overridden virtual.
#[cfg(test)]
pub(crate) fn ee_won_shell_virtual(s: Handle<EeWonShell>, v: EeWonShellVirt, a: isize, b: isize, c: isize) -> isize {
    s.get().map_or(0, |s| s.virt(v, a, b, c))
}

/// One of the kind's own methods.
pub(crate) fn ee_won_shell_op(s: Handle<EeWonShell>, op: EeWonShellOp, a: isize, b: isize) -> isize {
    s.get().map_or(0, |s| s.op(op, a, b))
}

/// The shell's kind (None for a shell that is gone).
pub(crate) fn ee_won_shell_kind(s: Handle<EeWonShell>) -> Option<EeWonShellKind> {
    s.get().map(|s| s.kind())
}

/// `SafeConfigGetComponent` of a WON skin class by its name: whether a shell of `kind` (`None`: not a shell) is the
/// class `name` or one derived from it (a scroll thumb is a simple button, a list control a scroll container; the
/// popup and dialog backs are frame components). An unknown name fits nothing.
pub(crate) fn skin_part_fits(kind: Option<EeWonShellKind>, name: &[u8]) -> bool {
    use EeWonShellKind as K;
    let Some(kind) = kind else { return false };
    match name {
        b"WONSimpleButton" => matches!(kind, K::WonSimpleButton | K::WonScrollThumb),
        b"WONHeaderButton" => kind == K::WonHeaderButton,
        b"WONScrollbar" => kind == K::WonScrollbar,
        b"WONScrollContainer" => matches!(kind, K::WonScrollContainer | K::WonListCtrl),
        b"WONListCtrl" => kind == K::WonListCtrl,
        b"WONTabCtrl" => kind == K::WonTabCtrl,
        b"WONComboBox" => kind == K::WonComboBox,
        b"WONPopupBack" | b"WONDialogBack" => kind == K::WonFrameComponent,
        _ => false,
    }
}

/// [`skin_part_fits`] for the shell `s` (none: the component is not a shell) and the class `name`.
pub(crate) fn ee_won_shell_skin_part(s: Handle<EeWonShell>, name: &CStr) -> bool {
    skin_part_fits(ee_won_shell_kind(s), name.to_bytes())
}

/// The deleted class's name.
#[cfg(test)]
pub(crate) fn ee_won_shell_name(s: Handle<EeWonShell>) -> &'static CStr {
    s.get().map_or(c"", |s| s.name())
}

/// The destructor's body, then the shell goes (its handle is not used again).
pub(crate) fn ee_won_shell_free(s: Handle<EeWonShell>) {
    let Some(b) = s.get() else { return };
    b.imp.free(&b.sh);
    crate::compkind::pop_obj(b.sh.comp, s.raw() as isize);
    registry::unregister(s.raw() as *const c_void);
    drop(ee_won_core::handles::remove::<EeWonShell>(s.raw()));
}

#[cfg(test)]
#[path = "shell_tests.rs"]
pub(crate) mod tests;

/// The game's answers to GuiShell.cpp's one-statement cases (WindowManager.cpp until R6 WON GUI round 48): the
/// layouts a kind makes on its widget `t`, Component's calls, the button's copy and click sound, a kind's own method;
/// the rest is gamewin.rs msgbox_op's.
fn game_host_op(t: isize, op: EeWonShellHostOp, a: isize, b: isize, c: isize, d: isize) -> Option<isize> {
    use crate::compobj::EeWonCompCall as K;
    use crate::layoutobj::{EeWonLayoutCall as L, EeWonLayoutKind as LK};
    // SAFETY: the game's live components (the ops' contracts); the call re-enters through Component's entry
    let kc = |x: isize, k: K, p: isize, q: isize| unsafe {
        crate::compobj::ee_won_comp_call(x as *mut c_void, crate::compobj::host(), k, p, q, 0)
    };
    // `t->AddChildLayout(l, group)` (the container keeps the Rust-made instruction)
    let add_layout = |l: *mut c_void, group: isize| {
        let ct = crate::compmem::get(t).ct;
        let call = crate::layoutobj::EeWonLayoutMgrCall::AddChildLayout;
        // SAFETY: the new instruction's own
        let lay = unsafe { crate::layoutobj::rc_lay_id(l as isize) };
        crate::ctobj::ct_layout_call(ct, call, l as isize, lay, group);
    };
    Some(match op {
        // `ImageComponent* i = new ImageComponent; i->mStretch = true; i->SetImage((Image*)a)` (R6 WON GUI round 49:
        // Rust-made, compmade.rs)
        EeWonShellHostOp::NewStretchImage => {
            let i = crate::compmade::new_image_component(0, false);
            // SAFETY: the new image component's stretch flag
            unsafe { *((i as usize + crate::records::EE_WON_COMPONENT_SIZE + 9) as *mut bool) = true };
            crate::compmade::image_set(i, a, None);
            i
        }
        // a same-size layout over a, b and c run once on the widget
        EeWonShellHostOp::SameSize => {
            let init = crate::layoutobj::basic_init(LK::SameSize, 0, 0, 0, 0, 0, true, true);
            let lay = crate::layoutobj::EeWonLayout::new(std::ptr::null_mut(), None, &init);
            for x in [a, b, c] {
                lay.call(L::Add, x, 0);
            }
            lay.call(L::Execute, t, 0);
            0
        }
        // a centre layout of a (and b and c when given) horizontally in the widget, kept by it
        EeWonShellHostOp::CenterLayout => {
            let null = std::ptr::null_mut();
            let l = crate::layoutobj::ee_won_layout_rc_basic(LK::Center, t as _, null, 0, 0, 0, true, false);
            // SAFETY: the new instruction's own
            let Some(lay) = (unsafe { crate::layoutobj::rc_lay(l as isize) }) else {
                return Some(0);
            };
            lay.call(L::Add, a, 0);
            for x in [b, c].into_iter().filter(|&x| x != 0) {
                lay.call(L::Add, x, 0);
            }
            add_layout(l, 0);
            0
        }
        // `t->Fn2F6140(a, b, c, r[0], .., r[4])`: a child laid out against a reference
        EeWonShellHostOp::Layout => {
            // SAFETY: `d` five ints (the op's contract)
            let r = unsafe { *(d as *const [i32; 5]) };
            let init = crate::layoutobj::ee_won_layout_init_child(b as i32, a as _, c as _, r[0], r[1], r[2], r[3]);
            add_layout(crate::layoutobj::rc_layout(&init), r[4] as isize);
            0
        }
        // `t->Virtual08()`, `a->GetDesiredSize(wh[0], wh[1])`
        EeWonShellHostOp::SelfVirt => {
            kc(t, K::SizeChanged, 0, 0);
            0
        }
        EeWonShellHostOp::VDesiredSize => {
            kc(a, K::DesiredSize, b, b + 4);
            0
        }
        // `((Button*)a)->CopyAttributes((Button*)b)`, `((Button*)a)->SetClickSound((Sound*)b)`
        EeWonShellHostOp::BtnCopy | EeWonShellHostOp::ClickSound => {
            // SAFETY: the game's live button holds its Rust button
            let btn = registry::lookup::<EeWonButton>(a)?;
            if op == EeWonShellHostOp::BtnCopy {
                btn.call(EeWonBtnCall::CopyAttributes, registry::find(b, EeWonGuiKind::Button) as isize, 0, 0);
            } else {
                btn.call(EeWonBtnCall::SetClickSound, b, 0, 0);
            }
            0
        }
        _ => return crate::gamewin::msgbox_op(op, a, b, c),
    })
}
