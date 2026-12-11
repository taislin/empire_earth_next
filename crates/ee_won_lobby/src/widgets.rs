//! The lobby hosts' widget ops answered in Rust (R6 WONLobby round 19).
//!
//! A dialog's or a control's host op on one of its WONGUI controls was a one-line call of the C++ widget's method
//! (`anInput->Clear(b != 0)`), and that method a one-line forward to the widget's Rust object
//! (`ee_won_input_call(this->mRust, ...)`). With the widget registry (ee_won_gui registry.rs) a game object makes the
//! forward itself: the same Rust call with the same arguments, by construction. Only non-virtual methods are
//! answered here: a virtual call (SetEnabled, SetVisible, Invalidate, ...) still goes through the C++ vtable, since a
//! subclass may override it. Reads of the component's own members are the members' block (compmem.rs), and
//! Component's non-virtual calls go through the registered component host (compobj.rs `host()`).
//!
//! An answer needs the control's object in the registry; without one (never in the game: every control the lobby
//! holds was made by its C++ constructor, which registered it) the op goes to the C++ host as before.

use ee_won_gui::btnobj::{EeWonBtnCall, EeWonBtnField, EeWonButton};
use ee_won_gui::comboobj::{EeWonComboBox, EeWonComboCall};
use ee_won_gui::compmem as m;
use ee_won_gui::compobj::{host, Comp, EeWonCompCall as K};
use ee_won_gui::ctobj::{EeWonContainer, EeWonCtCall};
use ee_won_gui::dialogobj::{EeWonDialog, EeWonDlgCall, EeWonDlgField};
use ee_won_gui::guihost::EeWonGuiField;
use ee_won_gui::inputobj::EeWonInput;
use ee_won_gui::listobj::{EeWonList, EeWonListCall as L};
use ee_won_gui::multiobj::{EeWonMulti, EeWonMultiCall};
use ee_won_gui::paneobj::{EeWonPaneCall, EeWonScrollPane};
use ee_won_gui::registry::lookup;
use ee_won_gui::treeobj::{EeWonTNode, EeWonTNodeCall, EeWonTree, EeWonTreeCall};

use crate::lobbyctl::EeWonLobbyCtlOp as COp;
use crate::lobbydlg::EeWonLobbyDlgOp as DOp;
use crate::lobbypopup::EeWonLobbyPopupOp as POp;
use crate::scrolltext::EeWonScrollTextCall as ST;

pub(crate) fn input(a: isize) -> Option<std::sync::Arc<EeWonInput>> {
    ee_won_gui::registry::lookup_arc(a)
}
pub(crate) fn button(a: isize) -> Option<std::sync::Arc<EeWonButton>> {
    lookup(a)
}
pub(crate) fn combo(a: isize) -> Option<std::sync::Arc<EeWonComboBox>> {
    ee_won_gui::registry::lookup_arc(a)
}
/// `((ComboBox*)combo)->InsertItem(item, pos)` on the combo box's Rust object (None for another component).
pub(crate) fn combo_insert(combo_box: isize, item: isize, pos: isize) -> Option<()> {
    combo(combo_box)?.call(EeWonComboCall::InsertItem, item, pos, 0);
    Some(())
}
pub(crate) fn list(a: isize) -> Option<std::sync::Arc<EeWonList>> {
    ee_won_gui::registry::lookup_arc(a)
}
pub(crate) fn multi(a: isize) -> Option<std::sync::Arc<EeWonMulti>> {
    ee_won_gui::registry::lookup_arc(a)
}
fn pane(a: isize) -> Option<std::sync::Arc<EeWonScrollPane>> {
    ee_won_gui::registry::lookup_arc(a)
}
fn tree(a: isize) -> Option<std::sync::Arc<EeWonTree>> {
    ee_won_gui::registry::lookup_arc(a)
}
fn node(a: isize) -> Option<std::sync::Arc<EeWonTNode>> {
    ee_won_gui::registry::lookup_arc(a)
}
pub(crate) fn dialog_obj(a: isize) -> Option<std::sync::Arc<EeWonDialog>> {
    ee_won_gui::registry::lookup_arc(a)
}
pub(crate) fn container(a: isize) -> Option<std::sync::Arc<EeWonContainer>> {
    ee_won_gui::registry::lookup_arc(a)
}

/// `((Container*)c)->Relayout()` on the container's Rust object (`None` for another component).
pub(crate) fn relayout(c: isize) -> Option<isize> {
    container(c)?.relayout();
    Some(0)
}

/// A void call's answer (the call made, 0).
pub(crate) fn zero(_: isize) -> isize {
    0
}

/// Component's non-virtual call `k` on `c` (the C++ inline `KCall`).
pub(crate) fn comp(c: isize, k: K, x: isize, y: isize) -> isize {
    Comp::new(host()).call(c, k, x, y, 0)
}

/// Component's former virtual `k` on `c` (R6 WON GUI round 45: the C++ inline `KCall` into `ee_won_comp_call`,
/// which runs the object's layers).
pub(crate) fn kcall(c: isize, k: K, x: isize, y: isize) -> isize {
    kcall3(c, k, x, y, 0)
}
pub(crate) fn kcall3(c: isize, k: K, x: isize, y: isize, z: isize) -> isize {
    // SAFETY: the caller holds the live component; the game's component host answers its calls out
    unsafe { ee_won_gui::compobj::ee_won_comp_call(c as *mut std::ffi::c_void, host(), k, x, y, z) }
}

/// Where a C++ `Image` keeps its Rust image (`mRust`, after RefCount's 16 bytes; LobbyNetCtrlHost.cpp asserts it).
const IMAGE_RUST_AT: usize = 16;

/// `((Image*)image)->Get(f)` (its Rust image's value).
fn image_get(image: isize, f: ee_won_gui::imgobj::EeWonImageField) -> isize {
    // SAFETY: a live C++ Image (the op's); its Rust image at IMAGE_RUST_AT
    unsafe {
        let o = *((image as usize + IMAGE_RUST_AT) as *const *const ee_won_gui::imgobj::EeWonImage);
        ee_won_gui::imgobj::ee_won_image_get(o, f)
    }
}

/// Where a C++ `Label` keeps its wrapped text (`mWrappedText`; LobbyNetCtrlHost.cpp asserts it).
const LABEL_WRAP_AT: usize = 72;

/// `((Label*)label)->SetText(GUIString(data), invalidate)`: the wrapped text set, then the Rust label's steps.
/// `data` a live text (NULL: a new empty one).
pub(crate) fn label_set(label: isize, data: isize, invalidate: bool) -> Option<isize> {
    let l = labelobj(label)?;
    let held = if data == 0 { crate::lobbytext::held_units(&[]) } else { 0 };
    let text = if data == 0 { held } else { data };
    // SAFETY: a live C++ Label (the op's): its wrapped text at LABEL_WRAP_AT; the text a GUIString (one pointer)
    unsafe {
        let wrap = *((label as usize + LABEL_WRAP_AT) as *const *mut std::ffi::c_void);
        ee_won_gui::wrapobj::ee_won_wrapt_call(
            wrap,
            ee_won_gui::guihost::EeWonWbText::SetText,
            &text as *const isize as isize,
        );
    }
    crate::lobbytext::release(held);
    l.call(ee_won_gui::labelobj::EeWonLabelCall::TextSet, invalidate as isize, 0, 0);
    Some(0)
}

/// Where a C++ `ListArea` keeps its font (`mFont`, a `SmartPtr<Font>`) and its selection colour (`mSelColor`, an
/// `EeWonSelColor`); a MultiListArea's are the same (LobbyNetCtrlHost.cpp asserts them).
pub(crate) const LIST_FONT_AT: usize = 144;
const LIST_SEL_AT: usize = 152;
/// Where a C++ `TextListItem` keeps its font and its image (`mFont`, `mImage`; LobbyNetCtrlHost.cpp asserts them).
pub(crate) const ITEM_FONT_AT: usize = 48;
pub(crate) const ITEM_IMAGE_AT: usize = 56;
/// Where a C++ `ComboBox` keeps its list (`mListArea`; LobbyNetCtrlHost.cpp asserts it).
pub(crate) const COMBO_LIST_AT: usize = 96;

/// The pointer member at `at` bytes into the live C++ object `obj` (a `SmartPtr`'s `get()`).
pub(crate) fn member(obj: isize, at: usize) -> isize {
    // SAFETY: the caller's live object, a pointer-sized member at `at`
    unsafe { *((obj as usize + at) as *const isize) }
}

/// `((Font*)font)->GetHeight()` (its platform font's height).
fn font_height(font: isize) -> isize {
    ee_won_gui::platfont::made_plat_font(font).map_or(0, |f| f.metric(0) as isize)
}

/// `((ListArea*)list)->mFont->GetHeight()` (the glue's details height; the list's font set).
pub(crate) fn list_font_height(list: isize) -> isize {
    font_height(member(list, LIST_FONT_AT))
}

/// `((ListArea*)list)->GetSelColor()`.
fn list_sel(list: isize) -> ee_won_gui::guidraw::EeWonSelColor {
    // SAFETY: a live C++ ListArea: its selection colour at LIST_SEL_AT
    unsafe { *((list as usize + LIST_SEL_AT) as *const ee_won_gui::guidraw::EeWonSelColor) }
}

/// `Txt(data)`'s text: `data`, or the empty text for 0.
pub(crate) fn text_or_empty(data: isize) -> isize {
    if data != 0 {
        data
    } else {
        ee_won_gui::guistrobj::ee_won_gstr_empty() as isize
    }
}

/// `g->DrawString(GUIString(data), x, y)` on the game's Graphics `g` (`data` a live text, or 0: the empty text).
pub(crate) fn gfx_draw_text(g: isize, data: isize, xy: isize) -> isize {
    let data = text_or_empty(data);
    let n = crate::lobbytext::len(data) as i32;
    zero(gcall(g, ee_won_gui::gfxobj::EeWonGfxCall::DrawString, lo(xy), hi(xy), n, 0, &data as *const isize as isize))
}

/// `g->GetFont()->GetStringWidth(GUIString(data))` on the game's Graphics (`data` a live text, or 0).
fn gfx_text_width(g: isize, data: isize) -> isize {
    if data == 0 {
        return 0;
    }
    graphics_string_width(g, &data as *const isize as isize)
}

/// `g->GetFont()->GetStringWidth(*(const GUIString*)s)` on the game's Graphics.
pub(crate) fn graphics_string_width(g: isize, s: isize) -> isize {
    // SAFETY: the game's Graphics (its record first) and its live font (the original dereferenced it too)
    let font = unsafe { (*(g as *const ee_won_gui::gfxrun::EeWonGraphics)).font };
    font_string_width(ee_won_gui::platfont::made_plat_font(font).as_ref(), s)
}

/// `((Label*)label)->mWrappedText` and its call `which` (`c` its argument).
fn label_wrap(label: isize, which: ee_won_gui::guihost::EeWonWbText, c: isize) -> isize {
    // SAFETY: a live C++ Label (the op's): its wrapped text at LABEL_WRAP_AT
    unsafe {
        let wrap = *((label as usize + LABEL_WRAP_AT) as *const *mut std::ffi::c_void);
        ee_won_gui::wrapobj::ee_won_wrapt_call(wrap, which, c)
    }
}

/// The label's wrapped text's font's platform font (`aLabel->mWrappedText->GetFont()->mRust`).
fn label_font(label: isize) -> Option<ee_won_gui::platfont::PlatFontRef> {
    let font = label_wrap(label, ee_won_gui::guihost::EeWonWbText::GetFont, 0);
    ee_won_gui::platfont::made_plat_font(font)
}

/// `font->GetStringWidth(*(const GUIString*)s)` (`s` a GUIString, one text pointer).
pub(crate) fn font_string_width(font: Option<&ee_won_gui::platfont::PlatFontRef>, s: isize) -> isize {
    let Some(font) = font else { return 0 };
    let data = crate::lobbytext::of(s);
    let n = crate::lobbytext::len(data) as u16;
    if n == 0 {
        return 0;
    }
    // SAFETY: a live font; the text's `n` units
    (unsafe {
        let text = (*(data as *const ee_won_gui::guistrobj::EeWonGstr)).buf.text;
        font.width_raw(text, n)
    }) as isize
}

/// `((Graphics*)g)->GetFont()->GetHeight()` on the game's Graphics (its record's font).
pub(crate) fn graphics_font_height(g: isize) -> isize {
    // SAFETY: the game's Graphics (its record first) and its live font (the original dereferenced it too)
    let font = unsafe { (*(g as *const ee_won_gui::gfxrun::EeWonGraphics)).font };
    ee_won_gui::platfont::made_plat_font(font).map_or(0, |f| f.metric(0) as isize)
}

/// `((ComboBox*)combo)->Clear(true)` on the combo box's Rust object (None for another component).
pub(crate) fn combo_clear(combo_box: isize) -> Option<isize> {
    Some(zero(combo(combo_box)?.call(EeWonComboCall::Clear, 1, 0, 0)))
}

/// `((Button*)button)->SetText(GUIString(data), true)` (`data` a live text).
pub(crate) fn button_set(button_: isize, data: isize) -> Option<isize> {
    Some(zero(button(button_)?.call(EeWonBtnCall::SetText, &data as *const isize as isize, 1, 0)))
}

pub(crate) fn labelobj(a: isize) -> Option<std::sync::Arc<ee_won_gui::labelobj::EeWonLabel>> {
    ee_won_gui::registry::lookup_arc(a)
}

/// A Graphics call on the game's Graphics `g` (its record first), as the C++ inline `GCall` made it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gcall(
    g: isize,
    call: ee_won_gui::gfxobj::EeWonGfxCall,
    a: i32,
    b: i32,
    c: i32,
    d: i32,
    p: isize,
) -> isize {
    // SAFETY: a live game Graphics; `p` the call's object (an image) or NULL
    (unsafe {
        ee_won_gui::gfxrun::ee_won_graphics_call(
            g as *mut ee_won_gui::gfxrun::EeWonGraphics,
            call,
            a,
            b,
            c,
            d,
            0,
            0,
            0,
            p as *const std::ffi::c_void,
        )
    }) as isize
}

/// The low and high 32 bits of a packed pair (the C++ host's `Lo`, `Hi`).
pub(crate) fn lo(v: isize) -> i32 {
    v as i32
}
pub(crate) fn hi(v: isize) -> i32 {
    (v >> 32) as i32
}

/// `sprintf(aBuf, "%d", n)` as a text's units.
fn number_units(n: i32) -> Vec<u32> {
    n.to_string().bytes().map(u32::from).collect()
}

/// A C++ `GUIStringData`'s units (the hosts' `Txt(b)`), read in place.
pub(crate) fn text_units(data: isize) -> Vec<u32> {
    // SAFETY: the op's text is a live GUIStringData (or NULL)
    unsafe { ee_won_gui::guistrobj::data_units(data as *const std::ffi::c_void) }
}

/// `ListArea`'s non-virtual forwards, shared by the dialog and control hosts: the list call and its arguments.
pub(crate) fn list_call(a: isize, call: L, x: isize, y: isize) -> Option<isize> {
    Some(list(a)?.call(call, x, y, 0))
}

/// The dialog host's widget ops (lobbydlg.rs's game mode); `None`: not one, or no object.
pub(crate) fn dlg_op(dialog: isize, op: DOp, a: isize, b: isize, c: isize) -> Option<isize> {
    let bi = b as i32 as isize;
    match op {
        // the dialog itself: `aDialog->Dialog::HandleComponentEvent(e)`, `AddChild(c)`, the drag flag, its roots
        DOp::BaseEvent => Some(zero(dialog_obj(dialog)?.call(EeWonDlgCall::HandleComponentEvent, a, 0, 0))),
        DOp::AddChild => Some(zero(container(dialog)?.call(EeWonCtCall::AddChild, a, 0, 0))),
        DOp::IsDragging => Some(
            (dialog_obj(dialog)?.call(EeWonDlgCall::GetField, EeWonDlgField::Dragging as isize, 0, 0) != 0) as isize,
        ),
        DOp::SetDragging => Some(zero(dialog_obj(dialog)?.call(
            EeWonDlgCall::SetField,
            EeWonDlgField::Dragging as isize,
            (b != 0) as isize,
            0,
        ))),
        // R6 WON lobby/net round 44: the former virtuals on a control or the dialog (single inheritance: its
        // `Component*` is the same address), `Relayout` on the dialog's container, the clock, an adapter row's host
        DOp::SetEnabled => Some(zero(kcall(a, K::SetEnabled, (b != 0) as isize, 0))),
        DOp::SetVisible => Some(zero(kcall(a, K::SetVisible, (b != 0) as isize, 0))),
        DOp::Invalidate => Some(zero(kcall(a, K::Invalidate, 0, 0))),
        DOp::Relayout => {
            container(dialog)?.relayout();
            Some(0)
        }
        DOp::TickCount => Some(ee_won_net::ops::tick() as isize),
        // SAFETY: the op's row is a NetworkAdapterListItem (its record at EE_WON_ADAPTER_ITEM_AT)
        DOp::AdapterHost => Some(unsafe { (*ee_won_gui::records::adapter_item(a)).mHost } as isize),
        // the credits' scrolling text (`((ScrollingTextComponent*)a)->Start()` ..: its Rust object)
        DOp::ScrollStart => Some(zero(crate::scrolltext::of_comp(a)?.call(ST::Start, 0, 0))),
        DOp::ScrollStop => Some(zero(crate::scrolltext::of_comp(a)?.call(ST::Stop, 0, 0))),
        DOp::ScrollReset => Some(zero(crate::scrolltext::of_comp(a)?.call(ST::Reset, 0, 0))),
        DOp::ScrollAddLine => Some(zero(crate::scrolltext::of_comp(a)?.call(ST::AddLine, b, c as u32 as isize))),
        // `aGame->SetName(((InputBox*)b)->GetText())`, `SetPassword(..)`: the box's real text set on the game
        DOp::GameSetName | DOp::GameSetPassword => {
            let field = if op == DOp::GameSetName {
                crate::modelobj::ModelText::GameName
            } else {
                crate::modelobj::ModelText::GamePassword
            };
            let text = crate::lobbytext::won_text(crate::lobbytext::of(input(b)?.real_text_ptr() as isize));
            crate::modelobj::set_text(a, field, text);
            Some(0)
        }
        // the labels' and buttons' texts: a number, a resource string, a text (NULL: the empty one); the label's
        // vertical pad
        DOp::LabelSetNumber => {
            let t = crate::lobbytext::held_units(&number_units(b as i32));
            let r = label_set(a, t, true);
            crate::lobbytext::release(t);
            r
        }
        DOp::LabelSetRes => label_set(a, crate::lobbytext::res(b), true),
        DOp::ButtonSetRes => button_set(a, crate::lobbytext::res(b)),
        DOp::LabelSetText => label_set(a, crate::lobbytext::of(b), true),
        DOp::ButtonSetText => button_set(a, crate::lobbytext::of(b)),
        // the label's wrapped text's font and text
        DOp::FontStringWidth | DOp::FontStringWidthRange => Some(font_string_width(label_font(a).as_ref(), b)),
        DOp::FontCharWidth => Some(label_font(a).map_or(0, |f| f.char_width(b as i32) as isize)),
        DOp::FontHeight => Some(label_font(a).map_or(0, |f| f.metric(0) as isize)),
        DOp::TitleText => Some(label_wrap(a, ee_won_gui::guihost::EeWonWbText::Text, 0)),
        DOp::SetVertPad => Some(zero(labelobj(a)?.call(
            ee_won_gui::labelobj::EeWonLabelCall::SetVertPad,
            b as i32 as isize,
            c as i32 as isize,
            0,
        ))),
        // `WONShell::Op(a, GetFrameBorder, 0 or 2)`: the frame's shell kind (0 for a widget that is not a shell)
        DOp::FrameLeft | DOp::FrameRight => {
            let side = if op == DOp::FrameLeft { 0 } else { 2 };
            let shell = lookup::<ee_won_gui::shell::EeWonShell>(a);
            Some(shell.map_or(0, |s| s.op(ee_won_gui::shell::EeWonShellOp::GetFrameBorder, side, 0)))
        }
        DOp::Root => Some(comp(dialog, K::Root, 0, 0)),
        DOp::RootWindow => Some(comp(dialog, K::RootWindow, 0, 0)),
        // InputBox
        DOp::InputClear | DOp::InputSetEmpty => {
            input(a)?.set_text(&[], b != 0);
            Some(0)
        }
        DOp::InputTextLength => Some(input(a)?.real_text().len() as isize),
        DOp::InputShownLength => Some(input(a)?.shown_len() as isize),
        DOp::InputToInt => {
            Some(ee_won_core::guistring::to_int(&input(a)?.real_text(), 0, &ee_won_net::chat::CrtChat) as isize)
        }
        DOp::InputSetNumber => {
            input(a)?.set_text(&number_units(b as i32), c != 0);
            Some(0)
        }
        DOp::InputSelectRange => {
            input(a)?.select_range(b as i32, c as i32);
            Some(0)
        }
        // Button and the component members
        DOp::ButtonIsDisabled => Some(m::is_disabled(a) as isize),
        DOp::ButtonIsChecked => {
            Some(((button(a)?.call(EeWonBtnCall::GetField, EeWonBtnField::Flags as isize, 0, 0) & 4) != 0) as isize)
        }
        DOp::ButtonSetCheck => {
            Some(zero(button(a)?.call(EeWonBtnCall::SetCheck, (b != 0) as isize, (c != 0) as isize, 0)))
        }
        DOp::ButtonSetControlId => {
            m::set_control_id(a, b as i32);
            Some(0)
        }
        // ComboBox
        DOp::ComboGetSel => Some(combo(a)?.call(EeWonComboCall::GetSelItem, 0, 0, 0) as i32 as isize),
        DOp::ComboSetSel => Some(zero(combo(a)?.call(EeWonComboCall::SetSelItem, bi, (c != 0) as isize, 0))),
        // ListArea
        DOp::ListBeginUpdate => list_call(a, L::BeginUpdate, 0, 0).map(|_| 0),
        DOp::ListEndUpdate => list_call(a, L::EndUpdate, 0, 0).map(|_| 0),
        DOp::ListClear => list_call(a, L::Clear, (b != 0) as isize, 0).map(|_| 0),
        DOp::ListRewind => list_call(a, L::RewindSelections, 0, 0).map(|_| 0),
        DOp::ListHasMore => list_call(a, L::HasMoreSelections, 0, 0).map(|r| (r != 0) as isize),
        DOp::ListNextSel => list_call(a, L::GetNextSelection, 0, 0),
        DOp::ListSetSel => list_call(a, L::SetSelItemAt, bi, (c != 0) as isize).map(|_| 0),
        DOp::ListNumItems => list_call(a, L::NumItems, 0, 0).map(|r| r as i32 as isize),
        DOp::ListGetSel => list_call(a, L::SelItem, 0, 0),
        DOp::ListGetItem => list_call(a, L::GetItem, bi, 0),
        DOp::ListRefresh => list_call(a, L::RefreshItem, b, 0).map(|_| 0),
        DOp::ListRemove => list_call(a, L::RemoveItem, b, 0).map(|_| 0),
        _ => None,
    }
}

/// The control hosts' widget ops (lobbyctl.rs's game mode; `ctl` the C++ control the op is for); `None`: not one,
/// or no object.
pub(crate) fn ctl_op(ctl: isize, op: COp, a: isize, b: isize, c: isize) -> Option<isize> {
    let bi = b as i32 as isize;
    let on_ctl = matches!(
        op,
        COp::IsRootVisible
            | COp::SubscribeBroadcast
            | COp::RequestTimer
            | COp::FireEvent
            | COp::ClearTimerFlag
            | COp::BaseTimer
            | COp::BaseEvent
            | COp::BasePaint
            | COp::DialogBaseEvent
    );
    if on_ctl && ctl == 0 {
        return None; // a row's op has no control
    }
    use ee_won_gui::gfxobj::EeWonGfxCall as G;
    match op {
        // R6 WON lobby/net round 44: the former virtuals, a container's layout, the game Graphics' calls
        COp::SetEnabled => Some(zero(kcall(a, K::SetEnabled, (b != 0) as isize, 0))),
        COp::SetVisible => Some(zero(kcall(a, K::SetVisible, (b != 0) as isize, 0))),
        COp::Invalidate => Some(zero(kcall(a, K::Invalidate, 0, 0))),
        COp::Relayout => {
            container(a)?.relayout();
            Some(0)
        }
        COp::EnableLayout => Some(zero(container(a)?.layout_call(
            ee_won_gui::layoutobj::EeWonLayoutMgrCall::EnableInstructions,
            b as i32 as isize,
            (c != 0) as isize,
            0,
        ))),
        COp::GfxStandardColor => Some(gcall(a, G::StandardColor, b as i32, 0, 0, 0, 0) as u32 as isize),
        COp::GfxSetColor => Some(zero(gcall(a, G::SetColor, b as i32, 0, 0, 0, 0))),
        COp::GfxSetSysColor => Some(zero(gcall(a, G::SetSysColor, b as i32, 0, 0, 0, 0))),
        COp::GfxFillRect => Some(zero(gcall(a, G::FillRect, lo(b), hi(b), lo(c), hi(c), 0))),
        COp::GfxTranslate => Some(zero(gcall(a, G::Translate, b as i32, c as i32, 0, 0, 0))),
        COp::GfxDrawLine => Some(zero(gcall(a, G::DrawLine, lo(b), hi(b), lo(c), hi(c), 0))),
        COp::GfxDrawImage => Some(zero(gcall(a, G::DrawImage, lo(c), hi(c), 0, 0, b))),
        COp::GfxSetFont => {
            ee_won_gui::gfxrun::ee_won_graphics_set_font(
                a as *mut ee_won_gui::gfxrun::EeWonGraphics,
                b as *mut std::ffi::c_void,
            );
            Some(0)
        }
        // the text rows' font and image, the resources' images, a font's and a list's members (R6 WON lobby/net 44)
        COp::ItemImage => Some(member(a, ITEM_IMAGE_AT)),
        COp::ItemFont => Some(member(a, ITEM_FONT_AT)),
        COp::ResImage => Some(crate::resource::image(a as usize)),
        COp::ResImageHeight => {
            Some(image_get(crate::resource::image(a as usize), ee_won_gui::imgobj::EeWonImageField::Height) as u16
                as isize)
        }
        COp::FontHeight => Some(font_height(a) as i32 as isize),
        COp::ListFont => Some(member(a, LIST_FONT_AT)),
        // `((ListArea*)b)->GetSelColor().GetForegroundColor(*g, c)`, `GetBackgroundColor(*g)`
        COp::GfxSelFore => Some(ee_won_gui::guidraw::sel_foreground(&list_sel(b), c as u32) as isize),
        COp::GfxSelBack => Some(list_sel(b).background as isize),
        COp::GfxDrawResImage => {
            Some(zero(gcall(a, G::DrawImage, lo(c), hi(c), 0, 0, crate::resource::image(b as usize))))
        }
        COp::GfxDrawText => Some(gfx_draw_text(a, b, c)),
        COp::GfxDrawResText => Some(gfx_draw_text(a, crate::lobbytext::res(b), c)),
        COp::GfxTextWidth => Some(gfx_text_width(a, b) as i32 as isize),
        // `anEvent->GetItem<ListItem>() == ((ListArea*)anEvent->GetComponent())->GetSelItem()`
        COp::EventIsSelectedItem => {
            // SAFETY: the op's live event
            let e = unsafe { *ee_won_gui::compobj::event_rec(a)? };
            Some((e.item == list_call(e.comp, L::SelItem, 0, 0)?) as isize)
        }
        // a combo box's list's items, its items and text, its input box's selection
        COp::ComboItem => list_call(member(a, COMBO_LIST_AT), L::GetItem, bi, 0),
        COp::ComboCount => list_call(member(a, COMBO_LIST_AT), L::NumItems, 0, 0).map(|r| r as i32 as isize),
        COp::ComboItemPos => list_call(member(a, COMBO_LIST_AT), L::GetItemPos, b, 0).map(|r| r as i32 as isize),
        COp::ComboUpdateItem => Some(zero(combo(a)?.call(EeWonComboCall::UpdateItem, b, 0, 0))),
        COp::ComboSetText | COp::ComboSetTextFlag => {
            let text = text_or_empty(b);
            let notify = op == COp::ComboSetText || c != 0;
            Some(zero(combo(a)?.call(EeWonComboCall::SetText, &text as *const isize as isize, notify as isize, 0)))
        }
        COp::ComboAddString => {
            let text = text_or_empty(b);
            Some(combo(a)?.call(EeWonComboCall::AddString, &text as *const isize as isize, -1, 0))
        }
        COp::ComboSelectEnd => {
            input(crate::lobbytext::combo_edit(a))?.select_range(-1, 0);
            Some(0)
        }
        // `aLabel->SetText(Txt(b), true)`, the resource strings' label and button texts
        COp::LabelSetData => label_set(a, b, true),
        COp::LabelSetRes => label_set(a, crate::lobbytext::res(b), true),
        COp::ButtonSetRes => button_set(a, crate::lobbytext::res(b)),
        // `aComp->GetFontMod((Font*)b, (int)c, 0)`
        COp::FontMod => Some(kcall3(a, K::FontMod, b, c as i32 as isize, 0)),
        // `dynamic_cast<Button*>(aComp)`, `dynamic_cast<ComboBox*>(aComp) != NULL`: the widget's Rust object
        COp::ButtonOf => Some(if button(a).is_some() { a } else { 0 }),
        COp::IsButton => Some(button(a).is_some() as isize),
        COp::IsCombo => Some(combo(a).is_some() as isize),
        // `((Image*)a)->GetWidth()`, `GetHeight()` (unsigned short)
        COp::ImageWidth => Some(image_get(a, ee_won_gui::imgobj::EeWonImageField::Width) as u16 as isize),
        COp::ImageHeight => Some(image_get(a, ee_won_gui::imgobj::EeWonImageField::Height) as u16 as isize),
        // the component members and Component's non-virtual calls
        COp::SetControlId => {
            m::set_control_id(a, b as i32);
            Some(0)
        }
        COp::ControlId => Some(m::control_id(a) as isize),
        COp::IsDisabled => Some(m::is_disabled(a) as isize),
        COp::RequestFocus => Some(zero(comp(a, K::RequestFocus, 0, 0))),
        COp::IsRootVisible => Some((comp(ctl, K::IsRootVisible, 0, 0) != 0) as isize),
        COp::SubscribeBroadcast => Some(zero(comp(ctl, K::Subscribe, (a != 0) as isize, 0))),
        COp::RequestTimer => Some(zero(comp(ctl, K::RequestTimer, (a != 0) as isize, 0))),
        COp::FireEvent => Some(zero(comp(ctl, K::FireEvent, a as i32 as isize, (b as i32 != 0) as isize))),
        COp::ClearTimerFlag => {
            m::set_timer(ctl, m::timer(ctl) & !2);
            Some(0)
        }
        COp::BaseEvent => Some(zero(comp(ctl, K::HandleEvent, a, 0))),
        COp::BasePaint => Some(zero(container(ctl)?.call(EeWonCtCall::Paint, a, 0, 0))),
        COp::DialogBaseEvent => Some(zero(dialog_obj(ctl)?.call(EeWonDlgCall::HandleComponentEvent, a, 0, 0))),
        COp::BaseTimer => Some((container(ctl)?.call(EeWonCtCall::TimerEvent, a as i32 as isize, 0, 0) != 0) as isize),
        // Button
        COp::ButtonIsChecked => {
            Some(((button(a)?.call(EeWonBtnCall::GetField, EeWonBtnField::Flags as isize, 0, 0) & 4) != 0) as isize)
        }
        COp::ButtonSetCheck => {
            Some(zero(button(a)?.call(EeWonBtnCall::SetCheck, (b != 0) as isize, (c != 0) as isize, 0)))
        }
        // InputBox
        COp::InputClear => {
            input(a)?.set_text(&[], b != 0);
            Some(0)
        }
        COp::InputSetText => {
            input(a)?.set_text(&text_units(b), c != 0);
            Some(0)
        }
        COp::InputAddHistory => {
            input(a)?.add_input_history(&text_units(b), true);
            Some(0)
        }
        COp::InputSelectRange => {
            input(a)?.select_range(b as i32, c as i32);
            Some(0)
        }
        // ComboBox
        COp::ComboGetSel => Some(combo(a)?.call(EeWonComboCall::GetSelItem, 0, 0, 0) as i32 as isize),
        COp::ComboSetSel => Some(zero(combo(a)?.call(EeWonComboCall::SetSelItem, bi, (c != 0) as isize, 0))),
        COp::ComboClear => Some(zero(combo(a)?.call(EeWonComboCall::Clear, (b != 0) as isize, 0, 0))),
        COp::ComboDeleteItem => Some(zero(combo(a)?.call(EeWonComboCall::DeleteItem, bi, 0, 0))),
        // ListArea
        COp::ListGetSel => list_call(a, L::SelItem, 0, 0),
        COp::ListNumItems => list_call(a, L::NumItems, 0, 0).map(|r| r as i32 as isize),
        COp::ListItem => list_call(a, L::GetItem, bi, 0),
        COp::ListRefresh => list_call(a, L::RefreshItem, b, 0).map(|_| 0),
        COp::ListInsert | COp::ListInsert2 => list_call(a, L::InsertItem, b, -1).map(|_| 0),
        COp::ListRemove => list_call(a, L::RemoveItem, b, 0).map(|_| 0),
        COp::ListClear => list_call(a, L::Clear, (b != 0) as isize, 0).map(|_| 0),
        COp::ListBeginUpdate => list_call(a, L::BeginUpdate, 0, 0).map(|_| 0),
        COp::ListEndUpdate => list_call(a, L::EndUpdate, 0, 0).map(|_| 0),
        COp::ListEnsureVisible => list_call(a, L::EnsureVisible, b, 0).map(|_| 0),
        COp::ListItemPos => list_call(a, L::GetItemPos, b, 0).map(|r| r as i32 as isize),
        COp::ListSetSel => list_call(a, L::SetSelItemAt, bi, (c != 0) as isize).map(|_| 0),
        COp::ListItemAtY => list_call(a, L::GetItemPosAtYPos, bi, 0).map(|r| r as i32 as isize),
        COp::ListPaintWidth => list_call(a, L::PaintWidth, 0, 0).map(|r| r as i32 as isize),
        COp::ListFlagSet => list_call(a, L::ListFlags, 0, 0).map(|r| ((r & bi) != 0) as isize),
        // ScrollArea
        COp::ListVertOffset => {
            Some(pane(a)?.call(EeWonPaneCall::GetField, EeWonGuiField::VertOffset as isize, 0, 0) as i32 as isize)
        }
        COp::ListSetVertOffset => Some(zero(pane(a)?.call(EeWonPaneCall::SetVertOffset, bi, 0, 0))),
        COp::ListViewHeight => {
            Some(pane(a)?.call(EeWonPaneCall::GetField, EeWonGuiField::ScrollHeight as isize, 0, 0) as i32 as isize)
        }
        COp::ListTotalWidth => {
            Some(pane(a)?.call(EeWonPaneCall::GetField, EeWonGuiField::TotalWidth as isize, 0, 0) as i32 as isize)
        }
        // MultiListArea
        COp::ColumnWidth => Some(multi(a)?.call(EeWonMultiCall::ColumnWidth, bi, 0, 0) as i32 as isize),
        COp::ListPaintColumn => Some(multi(a)?.call(EeWonMultiCall::PaintContext, 0, 0, 0) as i32 as isize),
        COp::ListSortColumn => Some(multi(a)?.call(EeWonMultiCall::SortColumn, 0, 0, 0) as i32 as isize),
        COp::ListSortColumnPrev => Some(multi(a)?.call(EeWonMultiCall::SortColumnPrev, 0, 0, 0) as i32 as isize),
        // TreeArea and its rows
        COp::TreeInsertChild => Some(tree(a)?.call(EeWonTreeCall::InsertTreeItem, b, c, -1)),
        COp::TreeInsertServer => Some(tree(a)?.call(EeWonTreeCall::InsertTreeItem, 0, b, c as i32 as isize)),
        COp::TreeInsertLoading => Some(tree(a)?.call(EeWonTreeCall::InsertTreeItem, b, c, 0)),
        COp::TreeOpen => Some(zero(tree(a)?.call(EeWonTreeCall::OpenItem, b, (c != 0) as isize, 0))),
        COp::TreeRemoveAll => Some(zero(tree(a)?.call(EeWonTreeCall::RemoveAllItems, b, 0, 0))),
        COp::TreeRemove => Some(zero(tree(a)?.call(EeWonTreeCall::RemoveTreeItem, b, 0, 0))),
        COp::TreeClear => Some(zero(tree(a)?.call(EeWonTreeCall::RemoveAllItems, 0, 0, 0))),
        COp::TreeWrapped => Some(node(a)?.call(None, EeWonTNodeCall::Item, 0, 0, 0)),
        COp::TreeChildCount => Some(node(a)?.call(None, EeWonTNodeCall::NumChildren, 0, 0, 0) as i32 as isize),
        COp::TreeChild => Some(node(a)?.call(None, EeWonTNodeCall::GetChild, bi, 0, 0)),
        COp::TreeParent => Some(node(a)?.call(None, EeWonTNodeCall::Parent, 0, 0, 0)),
        COp::TreeIndex => Some(node(a)?.call(None, EeWonTNodeCall::Index, 0, 0, 0) as i32 as isize),
        COp::TreeIsOpen => Some((node(a)?.call(None, EeWonTNodeCall::IsOpen, 0, 0, 0) != 0) as isize),
        COp::TreeContainsPoint => Some(
            (node(a)?.call(None, EeWonTNodeCall::ContainsPoint, b as i32 as isize, (b >> 32) as i32 as isize, 0) != 0)
                as isize,
        ),
        _ => None,
    }
}

/// The dialog logic's component ops in the game (R6 WON lobby/net round 44; LobbyLogicHost.cpp's DialogLogicHost
/// cases): the members, the container's children, the root window. `None`: not one, or not the game.
pub(crate) fn dlglogic_op(op: crate::dlglogic::EeWonDlgLogicOp, a: isize, b: isize) -> Option<isize> {
    use crate::dlglogic::EeWonDlgLogicOp as O;
    if !ee_won_core::game::is_game() {
        return None;
    }
    Some(match op {
        // the references (ee_won_net rc.rs, R6 WON lobby and network round 44)
        O::AddRefComponent | O::AddRefWindow => return crate::hostops::rc(true, a),
        O::ReleaseComponent | O::ReleaseWindow => return crate::hostops::rc(false, a),
        O::Parent => m::parent(a),
        O::Width | O::BoundsWidth => m::width(a) as isize,
        O::Height | O::BoundsHeight => m::height(a) as isize,
        O::BoundsX => m::left(a) as isize,
        O::BoundsY => m::top(a) as isize,
        // `((Container*)a)->AddChild(b)`, `RemoveChild(b)`
        O::AddChild => zero(container(a)?.call(EeWonCtCall::AddChild, b, 0, 0)),
        O::RemoveChild => zero(kcall(a, K::RemoveChild, b, 0)),
        O::RootWindowOf => kcall(a, K::RootWindow, 0, 0),
        O::LobbySuspended => {
            (crate::lobbyprv::ee_won_lobbyprv_get(crate::lobbyprv::EeWonLobbyPrvField::Suspended) != 0) as isize
        }
        _ => return None,
    })
}

/// The options popups' widget ops (lobbypopup.rs's game mode; `popup` the C++ popup); `None`: not one, or no object.
pub(crate) fn popup_op(popup: isize, op: POp, a: isize, b: isize) -> Option<isize> {
    match op {
        // `aPopup->AddChild(a)`, `aPopup->Container::HandleComponentEvent(e)` (Component's), `aPopup->SetSize(a, b)`
        POp::AddChild => Some(zero(container(popup)?.call(EeWonCtCall::AddChild, a, 0, 0))),
        POp::BaseEvent => Some(zero(comp(popup, K::HandleEvent, a, 0))),
        POp::SetSize => Some(zero(comp(popup, K::SetSize, a as i32 as isize, b as i32 as isize))),
        POp::Width => Some(m::width(a) as isize),
        POp::Height => Some(m::height(a) as isize),
        // `aMenu->Clear(false)`: ListArea's
        POp::MenuClear => list_call(a, L::Clear, 0, 0).map(|_| 0),
        _ => None,
    }
}

#[cfg(test)]
#[path = "widgets_tests.rs"]
mod tests;
