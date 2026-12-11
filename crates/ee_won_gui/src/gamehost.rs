//! The game's answers to what the WONGUI C++ hosts answered (R6 WON GUI round 46: Button.cpp and WindowManager.cpp's
//! host cases): each a run of the original's statements on the game's live objects, through their Rust objects
//! (registry.rs) and the members Rust lays out (compmem.rs, records.rs). The drivers' worlds keep their own hosts:
//! everything here answers only in the game itself (`is_real_game`).
//!
//! The kind tests that replaced the C++ `dynamic_cast`s on components are here too: a widget's classes are its Rust
//! objects (a scroller's `EeWonScroller`, a shell's `EeWonShell`), a root container is the container its Rust root
//! links.

use crate::compmem::{EeWonCompMembers, EE_WON_COMP_MEMBERS_AT};
use std::ffi::c_void;

use crate::compobj::EeWonComp as K;
use crate::compobj::EeWonCompCall as KC;
use crate::guihost::EeWonGuiOp as Op;
use crate::records::{EE_WON_COMPONENT_SIZE, EE_WON_ROOT_WINDOW_AT};
use crate::registry::EeWonGuiKind as G;

const _: () = assert!(EE_WON_COMP_MEMBERS_AT + std::mem::size_of::<EeWonCompMembers>() == EE_WON_COMPONENT_SIZE);

/// The Rust root of the game's component `c` when it is a root container (its container links it from the root's
/// making to its destruction, the life of a `RootContainer` vtable), else NULL.
pub(crate) fn root_obj(c: isize) -> Option<std::sync::Arc<crate::rootobj::EeWonRoot>> {
    if c == 0 {
        return None;
    }
    let ct = crate::compmem::get(c).ct;
    crate::ctobj::ct_root(ct)
}

/// A member of the C++ object `c` at `at` (a pointer-sized one).
///
/// # Safety
/// `c` is a live object with such a member there.
unsafe fn member(c: isize, at: usize) -> isize {
    // SAFETY: the contract
    unsafe { *((c as usize + at) as *const isize) }
}

/// The component host's ops in the game (compobj.rs `EeWonComp`, `b` the receiver).
pub(crate) fn comp_op(k: K, b: isize, c: isize, d: isize) -> Option<isize> {
    if !crate::compobj::is_real_game() {
        return None;
    }
    Some(match k {
        // `dynamic_cast<RootContainer*>(b)`
        K::AsRoot => {
            if root_obj(b).is_none() {
                0
            } else {
                b
            }
        }
        // `((RootContainer*)b)->mWindow`
        // SAFETY: `b` a live root container (the op's contract)
        K::RootWin => unsafe { member(b, EE_WON_ROOT_WINDOW_AT) },
        // `((RootContainer*)b)->AddBG((BackgroundGrabber*)c)`
        K::RootAddBG => {
            if let Some(r) = root_obj(b) {
                r.call(crate::rootobj::EeWonRootCall::AddBG, c, 0, 0);
            }
            0
        }
        // a background grabber `b`'s methods: its Rust grabber's (`BackgroundGrabber::mRust`, after its image and
        // debug window)
        K::GSizeChanged | K::GPrePaint | K::GPaint | K::GClear | K::GInvalidate | K::GNeedDrawBG | K::GTranslucent => {
            use crate::grabobj::{game_grab_call, EeWonGrabCall as Gc};
            let (call, x, y) = match k {
                K::GSizeChanged => (Gc::SizeChanged, c, 0),
                K::GPrePaint => (Gc::PrePaint, c, d),
                K::GPaint => (Gc::Paint, c, d),
                K::GClear => (Gc::Clear, 0, 0),
                K::GInvalidate => (Gc::Invalidate, c, 0),
                K::GNeedDrawBG => (Gc::NeedDrawBG, 0, 0),
                _ => (Gc::SetTranslucentColor, c, d),
            };
            let r = game_grab_call(b, call, x, y);
            if k == K::GNeedDrawBG {
                isize::from(r != 0)
            } else {
                0
            }
        }
        _ => return None,
    })
}

/// The platform calls the game's hosts make (ee_base's window layer and threads), and the C runtime's `free` for
/// the clipboard's text.
pub(crate) mod plat {
    pub use ee_base::plat_sdl::exports::{
        PlatClipboardGetText, PlatClipboardSetText, PlatCursorCreate, PlatCursorDestroy, PlatCursorSet,
        PlatCursorSetSystem, PlatCursorShow, PlatModifiers, PlatWindowGetClientSize, PlatWindowMinimize,
        PlatWindowWaitEvent, PlatWindowWake,
    };
    pub use ee_base::plat_sys::thread::imp::current_thread_id;
    extern "C" {
        pub fn free(p: *mut std::ffi::c_void);
    }
}

/// The platform's clipboard calls (PlatWindow.h; WindowManager.cpp's kClipFns until R6 WON GUI round 47).
fn clip_fns() -> crate::clipobj::EeWonClipFns {
    crate::clipobj::EeWonClipFns { get: plat::PlatClipboardGetText, set: plat::PlatClipboardSetText, free: plat::free }
}

/// `c`'s Rust object of `kind` as its type (handle-table backed, safe).
fn hobj<T: ee_won_core::handles::Handled + crate::registry::Registered>(c: isize) -> Option<std::sync::Arc<T>> {
    crate::registry::lookup::<T>(c)
}

/// The call `k` on the game's component `c` (its dispatch).
fn kc(c: isize, k: KC, a: isize, b: isize, cc: isize) -> isize {
    // SAFETY: the game's live component (the ops' contracts); the call re-enters through Component's entry
    unsafe { crate::compobj::ee_won_comp_call(c as *mut c_void, crate::compobj::host(), k, a, b, cc) }
}

/// A GUIString's text (`s` a `const GUIString*`, NULL for the empty text).
fn text(s: isize) -> Vec<u32> {
    if s == 0 {
        return Vec::new();
    }
    // SAFETY: a live GUIString: its one member, the text's data
    unsafe { crate::guistrobj::data_units(*(s as *const *const c_void)) }
}

/// The GUI hosts' ops in the game (`comp` the asking object's component).
pub(crate) fn gui_op(comp: isize, op: Op, a: isize, b: isize, _c: isize, _d: isize) -> Option<isize> {
    use crate::btnobj::{EeWonBtnCall as B, EeWonButton};
    if !crate::compobj::is_real_game() {
        return None;
    }
    let z = |_: isize| 0;
    Some(match op {
        // ---- the children's calls the controls make (Button.cpp's CtlOp)
        // `a->SetEnabled(b != 0)`
        Op::ChildSetEnabled => z(kc(a, KC::SetEnabled, isize::from(b != 0), 0, 0)),
        // `static_cast<Button*>(a)->Fn2F3440()`: the click
        Op::DlgClick => z(hobj::<EeWonButton>(a)?.call(B::Click, 0, 0, 0)),
        // `t->Component::HandleComponentEvent(a)` from the control's override: below it
        // SAFETY: the game's live component
        Op::ComponentHandleEvent => z(crate::compobj::ee_won_comp_base(comp as *mut c_void, KC::HandleEvent, a, 0, 0)),
        // `((ScrollArea*)a)->IsRectVisible(*b)` (a viewport whose area was never set: none, not visible)
        Op::VpAreaRectVisible => match crate::registry::lookup_arc::<crate::paneobj::EeWonScrollPane>(a) {
            Some(p) => isize::from(p.call(crate::paneobj::EeWonPaneCall::IsRectVisible, b, 0, 0) != 0),
            None => 0,
        },
        // ---- the dialog's (DialogBehavior.cpp's host)
        // `Button::SetDialogDefaultButton(b)` / `UnSetDialogDefaultButton(b)` (the Rust button's statics)
        Op::DlgDefaultButton => {
            use crate::btnobj::EeWonBtnStatic as S;
            z(crate::btnobj::static_call(None, if a != 0 { S::SetDialogDefault } else { S::UnSetDialogDefault }, b))
        }
        // `if (mParent) mParent->BringToTop(this)`
        Op::DlgBringToTop => {
            let p = crate::compmem::get(comp).parent;
            let ct = if p == 0 { 0 } else { crate::compmem::get(p).ct };
            if ct != 0 {
                crate::ctobj::ct_call(ct, crate::ctobj::EeWonCtCall::BringToTop, comp, 0, 0);
            }
            0
        }
        Op::DlgInvalidateRect => z(kc(comp, KC::InvalidateRect, a, 0, 0)),
        // `GetRoot()->EndDialog(a, b)`: the manager's, with the window
        Op::DlgEndDialog => {
            let w = kc(comp, KC::Root, 0, 0, 0);
            z(crate::gamewin::wm3(crate::wmobj::EeWonWmCall::EndDialog, a, w, b)?)
        }
        Op::DlgIsModal => isize::from(crate::gamewin::wm_field(crate::wmobj::EeWonWmField::ModalComponent)? == comp),
        Op::DlgIsDefault => hobj::<EeWonButton>(a)?.call(B::IsDefaultButton, 0, 0, 0),
        // ---- the WON button's base (`Button::CopyAttributes((Button*)a)`)
        Op::WbBaseCopy => {
            let from = crate::registry::find(a, G::Button) as isize;
            z(hobj::<EeWonButton>(comp)?.call(B::CopyAttributes, from, 0, 0))
        }
        // ---- the scroll family's parts, Rust-made (R6 WON GUI round 49: the scroll area's and list's hosts' cases)
        Op::NewScrollbarScroller => crate::compmade::new_scrollbar_scroller(),
        // `mViewport = new ScrollAreaViewport(this)` (held by the member); a column's viewport (unheld)
        Op::CtorViewportNew => {
            let slot = (comp as usize + crate::records::EE_WON_SCROLL_AREA_VIEWPORT_AT) as *mut isize;
            // SAFETY: the game's live scroll area's SmartPtr member
            unsafe { crate::gamefwd::set_font(slot, crate::compmade::new_viewport(comp)) };
            0
        }
        Op::NewViewport => crate::compmade::new_viewport(comp),
        Op::NewTreeItemRaw => crate::compmade::new_tree_item(),
        // the list's item tip: `mItemToolTip = new ListAreaToolTip(this)` (held), whether there is one, its DoTip and
        // EndTip (tipobj.rs's)
        Op::TipNew | Op::TipExists | Op::TipDo | Op::TipEndCall => {
            let slot = (comp as usize + crate::records::EE_WON_LIST_AREA_TIP_AT) as *mut isize;
            // SAFETY: the game's live list's SmartPtr member
            let tip = unsafe { *slot };
            use crate::tipobj::{ee_won_tip_call, EeWonTipCall as T};
            match op {
                Op::TipNew => {
                    // SAFETY: as above
                    unsafe { crate::gamefwd::set_font(slot, crate::compmade::new_tip(comp)) };
                    0
                }
                Op::TipExists => isize::from(tip != 0),
                Op::TipDo => {
                    ee_won_tip_call(tip as *mut c_void, None, T::DoTip, a);
                    0
                }
                _ => {
                    ee_won_tip_call(tip as *mut c_void, None, T::EndTip, 0);
                    0
                }
            }
        }
        // ---- the tab control's parts (TabCtrl.cpp's host)
        Op::TabNewContainer => crate::compmade::new_container(),
        Op::TabNewBar => crate::compmade::new_tab_bar(a),
        Op::TabBarOf => crate::compmade::tab_bar_of(a),
        // `mContainerLayout = new LayoutPoint` (held by the member), the point
        Op::TabNewPoint => {
            let p = crate::compmade::new_layout_point();
            let slot = crate::gamefwd::member(comp, |at| at.tab_container_layout)? as *mut isize;
            // SAFETY: the live control's SmartPtr member
            unsafe { crate::gamefwd::set_font(slot, p) };
            p
        }
        // `AddLayoutPoint((LayoutPoint*)a)`
        Op::TabAddLayoutPoint => {
            let ct = crate::compmem::get(comp).ct;
            z(crate::ctobj::ct_layout_call(ct, crate::layoutobj::EeWonLayoutMgrCall::AddLayoutPoint, a, 0, 0))
        }
        // `static_cast<Button*>(a)->GetText() == *(const GUIString*)b`
        Op::TabTextIs => {
            isize::from(ee_won_core::guistring::compare(&text(kc(a, KC::ButtonText, 0, 0, 0)), &text(b)) == 0)
        }
        // ---- the combo box's (ComboBox.cpp's host)
        // `mListArea->InsertString(*(const GUIString*)a, b)`: `InsertItem(new TextListItem(text), b)`
        Op::ComboInsertString => {
            let area = crate::comboobj::game_part(comp, crate::comboobj::PART_LIST_AREA)?;
            let Some(list) = crate::registry::lookup_arc::<crate::listobj::EeWonList>(area) else {
                return Some(0);
            };
            let item = crate::compmade::new_text_item(a);
            list.call(crate::listobj::EeWonListCall::InsertItem, item, b, 0)
        }
        // ---- the component services every widget's host gave (GuiHost.cpp's ComponentOp)
        // `mParent->SetCursor(CursorOf(a))`
        Op::SetParentCursor => {
            let p = crate::compmem::get(comp).parent;
            z(kc(p, KC::SetCursor, crate::guihost::ee_won_gui_cursor(a), 0, 0))
        }
        // `NewGUIStringData(Clipboard::Get())`: the clipboard's text (no reference)
        Op::ClipboardText => {
            let w = crate::clipobj::get(&clip_fns());
            let units: Vec<u32> = w.iter().map(|&c| c as u32).collect();
            crate::guistrobj::gstr_from_units(&units) as isize
        }
        // `Clipboard::Set(*(const GUIString*)a)`
        Op::ClipboardSetText => {
            let w: Vec<ee_base::plat_core::string::WChar> = text(a).iter().map(|&c| c as _).collect();
            crate::clipobj::set(&clip_fns(), &w);
            0
        }
        // ---- the parts the widgets make (GuiHost.cpp's)
        Op::NewComponent => crate::compmade::new_component(),
        Op::NewButton => crate::compmade::new_button(),
        // `dynamic_cast<ScrollbarScroller*>((Scroller*)a)`: every scroller is one (no class derives from Scroller
        // but ScrollbarScroller)
        Op::ScrollerAsBars => {
            if crate::registry::has_kind(a, G::Scroller) {
                a
            } else {
                0
            }
        }
        // ---- the scroll family's virtuals (R6 WON GUI round 48: ScrollArea's, ListArea's and Scroller's, by the
        // widget's most derived class, its Rust objects)
        Op::VirtAdjustPosition => z(scroll_virt(comp, ScrollVirt::AdjustPosition, isize::from(a != 0))),
        Op::AreaAdjustPosition => z(scroll_virt(a, ScrollVirt::AdjustPosition, isize::from(b != 0))),
        Op::VirtScrollPaint => z(scroll_virt(comp, ScrollVirt::ScrollPaint, a)),
        Op::VirtNotifyMouseItemGone => z(scroll_virt(comp, ScrollVirt::NotifyMouseItemGone, 0)),
        Op::VirtListSelChangedHook => z(scroll_virt(comp, ScrollVirt::ListSelChangedHook, 0)),
        Op::VirtSort => isize::from(scroll_virt(comp, ScrollVirt::Sort, 0) != 0),
        Op::VirtNotifyScrollChange => z(scroll_virt(comp, ScrollVirt::NotifyScrollChange, isize::from(a != 0))),
        Op::ScrollerNotify => z(scroll_virt(a, ScrollVirt::NotifyScrollChange, isize::from(b != 0))),
        // `ScrollSizeChanged()`: empty in ScrollArea, overridden by none
        Op::VirtScrollSizeChanged => 0,
        // `Virtual08()`, `a->MouseWheel(b)`, `Container::Paint(*a)` (the scroll area's base)
        Op::VirtSizeChanged => z(kc(comp, KC::SizeChanged, 0, 0, 0)),
        Op::AreaMouseWheel => isize::from(kc(a, KC::MouseWheel, b, 0, 0) != 0),
        Op::ContainerPaint => z(crate::compobj::ee_won_comp_base(comp as *mut c_void, KC::Paint, a, 0, 0)),
        // `SetCursor(CursorOf(a))`, `SetCursor(GetDefaultCursor())`, `RemoveChild(a)` (the lists' and the header's)
        Op::SetCursor => z(kc(comp, KC::SetCursor, crate::guihost::ee_won_gui_cursor(a), 0, 0)),
        Op::SetCursorDefault => z(kc(comp, KC::SetCursor, kc(comp, KC::DefaultCursor, 0, 0, 0), 0, 0)),
        Op::RemoveChild => z(kc(comp, KC::RemoveChild, a, 0, 0)),
        // `((Container*)a)->Fn2F6140(b, 3, a, 0, 0, 0, 0, 0)`: the splitter's drag handle laid over its container (a
        // Rust-made instruction the container keeps, group 0)
        Op::ChildLayoutDrag => {
            let init = crate::layoutobj::ee_won_layout_init_child(3, b as _, a as _, 0, 0, 0, 0);
            // SAFETY: a live record; the new instruction's own
            let (l, lay) = unsafe {
                let l = crate::layoutobj::ee_won_layout_rc(&init) as isize;
                (l, crate::layoutobj::rc_lay_id(l))
            };
            let ct = crate::compmem::get(a).ct;
            let call = crate::layoutobj::EeWonLayoutMgrCall::AddChildLayout;
            crate::ctobj::ct_layout_call(ct, call, l, lay, 0);
            0
        }
        _ => return None,
    })
}

/// The scroll family's virtuals (the C++ ScrollArea's, ListArea's and Scroller's until R6 WON GUI round 48).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrollVirt {
    AdjustPosition,
    ScrollPaint,
    NotifyMouseItemGone,
    ListSelChangedHook,
    Sort,
    NotifyScrollChange,
}

/// The virtual `v` on the game's widget `c` (`a` its one argument): the override of its most derived class, the
/// classes being its Rust objects. ScrollArea: AdjustPosition (its pane's); ListArea (TreeArea, PopupMenu): every
/// one but NotifyScrollChange; MultiListArea: AdjustPosition, ScrollPaint, NotifyMouseItemGone; TextArea:
/// AdjustPosition, ScrollPaint; TreeArea: NotifyMouseItemGone, Sort (false); PopupMenu: ListSelChangedHook;
/// ScrollbarScroller (every scroller): NotifyScrollChange. The others are the bases' empty bodies.
fn scroll_virt(c: isize, v: ScrollVirt, a: isize) -> isize {
    use crate::listobj::{EeWonList, EeWonListCall as L};
    use crate::multiobj::{EeWonMulti, EeWonMultiCall as M};
    use ScrollVirt as V;
    if c == 0 {
        return 0;
    }
    let multi = crate::registry::lookup_arc::<EeWonMulti>(c);
    let list = crate::registry::lookup_arc::<EeWonList>(c);
    match v {
        V::AdjustPosition | V::ScrollPaint => {
            let adjust = v == V::AdjustPosition;
            if let Some(m) = multi {
                return m.call(if adjust { M::AdjustPosition } else { M::ScrollPaint }, a, 0, 0);
            }
            if let Some(t) = hobj::<crate::textobj::EeWonText>(c) {
                use crate::textobj::EeWonTextCall as T;
                return t.call(if adjust { T::AdjustPosition } else { T::ScrollPaint }, a, 0, 0);
            }
            if let Some(l) = list {
                return l.call(if adjust { L::AdjustPosition } else { L::ScrollPaint }, a, 0, 0);
            }
            match crate::registry::lookup_arc::<crate::paneobj::EeWonScrollPane>(c) {
                Some(p) if adjust => p.call(crate::paneobj::EeWonPaneCall::AdjustPosition, a, 0, 0),
                _ => 0,
            }
        }
        V::NotifyMouseItemGone => {
            if let Some(m) = multi {
                return m.call(M::NotifyMouseItemGone, 0, 0, 0);
            }
            if let Some(t) = crate::registry::lookup_arc::<crate::treeobj::EeWonTree>(c) {
                return t.call(crate::treeobj::EeWonTreeCall::NotifyMouseItemGone, 0, 0, 0);
            }
            list.map_or(0, |l| l.call(L::NotifyMouseItemGone, 0, 0, 0))
        }
        V::ListSelChangedHook => crate::registry::lookup_arc::<crate::menuobj::EeWonMenu>(c)
            .map_or(0, |m| m.call(crate::menuobj::EeWonMenuCall::ListSelChangedHook, 0, 0, 0)),
        V::Sort => {
            if crate::registry::has_kind(c, G::Tree) {
                return 0;
            }
            list.map_or(0, |l| l.call(L::Sort, 0, 0, 0))
        }
        V::NotifyScrollChange => crate::registry::lookup_arc::<crate::scrollerobj::EeWonScroller>(c)
            .map_or(0, |s| s.call(crate::scrollerobj::EeWonScrollerCall::NotifyScrollChange, a, 0, 0)),
    }
}

/// The game's member offsets handed to the objects that read the C++ members in place (R6 WON GUI round 46: what
/// Button.cpp and WindowManager.cpp registered at static initialisation; the class headers assert each offset).
/// Called when the game registers its component host (only the game does).
pub(crate) fn register_game_layouts() {
    use crate::records::*;
    const P: usize = std::mem::size_of::<usize>();
    crate::leafpaint::ee_won_leaf_imgbtn_register(EE_WON_IMAGE_BUTTON_IMAGES_AT);
    let c = EE_WON_COMBO_PARTS_AT;
    crate::comboobj::ee_won_combo_parts_register(c, c + P, c + 2 * P, c + 3 * P);
    crate::tipobj::ee_won_tip_register(EE_WON_TIP_LIST_AREA_AT);
    crate::browserobj::ee_won_browser_view_register(EE_WON_BROWSER_VIEW_AT);
    let leaf = crate::leafpaint::EeWonLeafAt {
        text: EE_WON_TEXT_ITEM_TEXT_AT,
        font: EE_WON_TEXT_ITEM_TEXT_AT + P,
        image: EE_WON_TEXT_ITEM_TEXT_AT + 2 * P,
        sub_menu: EE_WON_MENU_ITEM_SUB_MENU_AT,
        list_font: EE_WON_LIST_AREA_FONT_AT,
        list_sel: EE_WON_LIST_AREA_FONT_AT + P,
        list_pane: EE_WON_SCROLL_AREA_PANE_AT,
        font_rust: EE_WON_FONT_RUST_AT,
        comp_item_component: EE_WON_COMP_ITEM_COMPONENT_AT,
        bg_image: EE_WON_BACKGROUND_IMAGE_AT,
        bg_component: EE_WON_BACKGROUND_IMAGE_AT + P,
    };
    let i = EE_WON_INPUT_TEXT_AT;
    let input = crate::inputobj::EeWonInputAt {
        text: i,
        icon: i + P,
        font: i + 2 * P,
        sel_color: i + 3 * P,
        font_rust: EE_WON_FONT_RUST_AT,
        background: i + 5 * P,
        disabled_background: i + 9 * P,
    };
    let wrap = crate::wrapobj::EeWonWrapAt {
        label_text: EE_WON_LABEL_TEXT_AT,
        msbtn_text: EE_WON_MS_BUTTON_TEXT_AT,
        font_rust: EE_WON_FONT_RUST_AT,
    };
    let g = EE_WON_SEGMENT_TEXT_AT;
    let seg = crate::gamewin::EeWonSegAt {
        text: g,
        color: g + P,
        font: g + 2 * P,
        line_break: g + 3 * P,
        pressed: g + 4 * P,
        down_color: g + 4 * P + 4,
        normal_color: g + 5 * P,
        font_rust: EE_WON_FONT_RUST_AT,
    };
    let area = crate::gamefwd::EeWonAreaAt {
        list_sort_func: EE_WON_LIST_AREA_SORT_FUNC_AT,
        text_font: EE_WON_TEXT_AREA_FONT_AT,
        text_link_font: EE_WON_TEXT_AREA_FONT_AT + P,
        text_sel: EE_WON_TEXT_AREA_FONT_AT + 2 * P,
        pane_viewport: EE_WON_SCROLL_AREA_VIEWPORT_AT,
        label_background: EE_WON_LABEL_TEXT_AT + P,
        input_disabled_background: i + 9 * P,
        tab_container_layout: EE_WON_TAB_CONTAINER_LAYOUT_AT,
        pane_background: EE_WON_SCROLL_AREA_VIEWPORT_AT + P,
    };
    // SAFETY: each a live record of offsets (copied)
    unsafe {
        crate::leafpaint::ee_won_leaf_members_register(&leaf);
        crate::inputobj::ee_won_input_members_register(&input);
        crate::wrapobj::ee_won_wrap_register(&wrap);
        crate::gamewin::ee_won_text_seg_register(&seg);
        crate::gamefwd::ee_won_area_members_register(&area);
    }
}

/// The skins' layouts' calls in the game (skinlay.rs `EeWonSkinLay` `w` on the receiver `me`; SkinnedContainers.cpp's
/// host until R6 WON GUI round 46): a scroll container's parts, the moves and sizes of the parts, an input box's pad,
/// a list's count and width, a multi-column list's column width. The calls the kinds answer themselves (fields,
/// headers, images) are 0, as the C++ host's were.
pub(crate) fn skin_op(me: isize, w: isize, b: isize, c: isize, _d: isize) -> Option<isize> {
    use crate::skinlay::{EeWonSkinLay as L, EeWonSkinLayKind as SK, EeWonSkinPart as SP};
    if !crate::compobj::is_real_game() {
        return None;
    }
    let area_of = |s: isize| {
        crate::registry::lookup_arc::<crate::scrollerobj::EeWonScroller>(s)
            .map_or(0, |o| o.call(crate::scrollerobj::EeWonScrollerCall::GetScrollArea, 0, 0, 0))
    };
    let bar_of = |s: isize, v: bool| {
        crate::registry::lookup_arc::<crate::scrollerobj::EeWonScroller>(s)
            .map_or(0, |o| o.call(crate::scrollerobj::EeWonScrollerCall::GetScrollbar, isize::from(v), 0, 0))
    };
    Some(match w {
        x if x == L::Part as isize => {
            let scroll =
                [SK::MsScroll, SK::MsList, SK::WonScroll, SK::WonList, SK::WonListTextHeader, SK::WonListHeader];
            if !scroll.iter().any(|k| *k as isize == b) {
                return Some(0);
            }
            match c {
                p if p == SP::ScrollArea as isize => area_of(me),
                p if p == SP::VertBar as isize => bar_of(me, true),
                p if p == SP::HorzBar as isize => bar_of(me, false),
                _ => 0,
            }
        }
        x if x == L::SetPosSize as isize => {
            // SAFETY: `c` is four ints (the op's contract)
            let r = unsafe { *(c as *const [i32; 4]) };
            let s = [r[2], r[3]];
            kc(b, KC::SetPosSize, r[0] as isize, r[1] as isize, s.as_ptr() as isize);
            0
        }
        x if x == L::DesiredSize as isize => {
            let wh = c as *mut i32;
            // SAFETY: `c` is two ints (the op's contract)
            kc(b, KC::DesiredSize, wh as isize, unsafe { wh.add(1) } as isize, 0);
            0
        }
        x if x == L::SetLeftPad as isize => {
            if let Some(o) = crate::registry::lookup_arc::<crate::inputobj::EeWonInput>(b) {
                o.call(crate::inputobj::EeWonInputCall::SetLeftPad, c, 0, 0);
            }
            0
        }
        x if x == L::ListCount as isize => crate::registry::lookup_arc::<crate::listobj::EeWonList>(b)
            .map_or(0, |o| o.call(crate::listobj::EeWonListCall::NumItems, 0, 0, 0)),
        x if x == L::ListTotalWidth as isize => crate::registry::lookup_arc::<crate::paneobj::EeWonScrollPane>(b)
            .map_or(0, |o| {
                o.call(
                    crate::paneobj::EeWonPaneCall::GetField,
                    crate::guihost::EeWonGuiField::TotalWidth as isize,
                    0,
                    0,
                )
            }) as i32 as isize,
        x if x == L::SetColumnWidth as isize => {
            let area = area_of(me);
            if let Some(o) = crate::registry::lookup_arc::<crate::multiobj::EeWonMulti>(area) {
                o.call(crate::multiobj::EeWonMultiCall::SetColumnWidth, b, c, 0);
            }
            0
        }
        _ => 0,
    })
}

/// An image's width and height (`Image::GetWidth()`, `GetHeight()`: the Rust image's, as unsigned shorts).
pub(crate) fn image_size(image: isize) -> (i32, i32) {
    // SAFETY: a live image handle: its Rust image at its offset
    let r =
        unsafe { *((image as usize + crate::imgobj::EE_WON_IMAGE_RUST_AT) as *const *const crate::imgobj::EeWonImage) };
    // SAFETY: the handle's live Rust image
    match unsafe { r.as_ref() } {
        Some(i) => (i.width() as u16 as i32, i.height() as u16 as i32),
        None => (0, 0),
    }
}

/// Runs a draw plan on the Graphics `g` with `slots`.
fn draw(g: isize, ops: &[crate::guidraw::EeWonDrawOp], slots: &crate::gfxrun::EeWonDrawSlots) {
    // SAFETY: the paint's live Graphics (a Graphics is gfxrun.rs's record), the plan and its slots
    unsafe {
        crate::gfxrun::ee_won_graphics_draw(g as *mut crate::gfxrun::EeWonGraphics, ops.as_ptr(), ops.len(), slots)
    };
}

/// ImageComponent's GetDesiredSize (the image's size, 10 x 10 without one) and Paint (the base's, then the image
/// stretched, once or tiled: guidraw.rs image_component_paint).
pub(crate) fn image_layer(
    me: *mut c_void,
    _obj: *mut c_void,
    k: KC,
    a: isize,
    b: isize,
    _c: isize,
    done: &mut bool,
) -> isize {
    let c = me as isize;
    let at = crate::records::EE_WON_COMPONENT_SIZE;
    // SAFETY: the layer's live image component: its members after Component's
    let (image, tile, stretch) =
        unsafe { (member(c, at), *((c as usize + at + 8) as *const bool), *((c as usize + at + 9) as *const bool)) };
    match k {
        KC::DesiredSize => {
            let (w, h) = if image != 0 { image_size(image) } else { (10, 10) };
            // SAFETY: the call's two ints
            unsafe { (*(a as *mut i32), *(b as *mut i32)) = (w, h) };
        }
        KC::Paint => {
            crate::compobj::ee_won_comp_base(me, KC::Paint, a, 0, 0);
            let (iw, ih) = if image != 0 { image_size(image) } else { (0, 0) };
            let r = crate::compmem::get(c).bounds;
            let ops = crate::guidraw::image_component_paint(image != 0, stretch, tile, iw, ih, r.width, r.height);
            let mut slots = crate::gfxrun::EeWonDrawSlots::default();
            slots.images[0] = image as *mut c_void;
            draw(a, &ops, &slots);
        }
        // SAFETY: the dispatch's flag
        _ => *done = false,
    }
    0
}

/// RectangleComponent's Paint: the base's, then the fill and the outline, each when set (guidraw.rs
/// rectangle_paint).
pub(crate) fn rect_layer(
    me: *mut c_void,
    _obj: *mut c_void,
    k: KC,
    a: isize,
    _b: isize,
    _c: isize,
    done: &mut bool,
) -> isize {
    if k != KC::Paint {
        *done = false;
        return 0;
    }
    let c = me as isize;
    let at = crate::records::EE_WON_COMPONENT_SIZE;
    crate::compobj::ee_won_comp_base(me, KC::Paint, a, 0, 0);
    // SAFETY: the layer's live rectangle component: its two ints after Component's
    let (solid, outline) = unsafe { (*((c as usize + at) as *const i32), *((c as usize + at + 4) as *const i32)) };
    let r = crate::compmem::get(c).bounds;
    draw(
        a,
        &crate::guidraw::rectangle_paint(solid, outline, r.width, r.height),
        &crate::gfxrun::EeWonDrawSlots::default(),
    );
    0
}

/// RectangleComponent3D's Paint (its override called no base): the fill when set, then the frames (guidraw.rs
/// rectangle_3d_paint; R6 WON GUI round 49: WindowManager.cpp's).
pub(crate) fn rect3d_layer(
    me: *mut c_void,
    _obj: *mut c_void,
    k: KC,
    a: isize,
    _b: isize,
    _c: isize,
    done: &mut bool,
) -> isize {
    if k != KC::Paint {
        *done = false;
        return 0;
    }
    let c = me as isize;
    // SAFETY: the layer's live 3D rectangle: its members after Component's
    let r = unsafe { &*((c as usize + crate::records::EE_WON_COMPONENT_SIZE) as *const crate::compmade::Rect3D) };
    let b = crate::compmem::get(c).bounds;
    let ops = crate::guidraw::rectangle_3d_paint(r.up, r.thickness, r.solid, r.light, r.dark, b.width, b.height);
    draw(a, &ops, &crate::gfxrun::EeWonDrawSlots::default());
    0
}

/// A layer function's signature, for the plain classes' small layers below.
macro_rules! small_layer {
    ($name:ident, |$me:ident, $k:ident, $a:ident| $body:block) => {
        pub(crate) fn $name(
            $me: *mut c_void,
            _obj: *mut c_void,
            $k: KC,
            $a: isize,
            _b: isize,
            _c: isize,
            done: &mut bool,
        ) -> isize {
            #[allow(clippy::redundant_closure_call)]
            let r: Option<isize> = (|| $body)();
            match r {
                Some(r) => r,
                None => {
                    *done = false;
                    0
                }
            }
        }
    };
}

// ListAreaToolTip's Paint: the Rust tip's (tipobj.rs)
small_layer!(tip_layer, |me, k, a| {
    (k == KC::Paint).then(|| {
        // SAFETY: the layer's live tip and its paint's Graphics
        crate::tipobj::ee_won_tip_call(me, None, crate::tipobj::EeWonTipCall::Paint, a);
        0
    })
});

// ScrollAreaViewport's SetCursor (its scroll area's), ChildStateChanged (ignored) and ChildInvalidated (the repaint
// through the nested views: its Rust container's viewport part)
small_layer!(viewport_layer, |me, k, a| {
    let ct = crate::compmem::get(me as isize).ct;
    let call = |c: crate::ctobj::EeWonCtCall, x: isize, y: isize| crate::ctobj::ct_call(ct, c, x, y, 0);
    match k {
        KC::SetCursor => {
            let area = call(crate::ctobj::EeWonCtCall::GetField, crate::ctobj::EeWonCtField::ViewportArea as isize, 0);
            Some(z0(kc(area, KC::SetCursor, a, 0, 0)))
        }
        KC::ChildStateChanged => Some(0),
        KC::ChildInvalidated => Some(isize::from(call(crate::ctobj::EeWonCtCall::VpChildInvalidated, a, 0) != 0)),
        _ => None,
    }
});

// BrowserComponent's AddedToParent: its Rust record's
small_layer!(browser_layer, |me, k, _a| {
    (k == KC::AddedToParent).then(|| {
        if let Some(b) = crate::browserobj::lookup(me as isize) {
            b.call(crate::browserobj::EeWonBrowserCall::AddedToParent, 0, 0, 0, 0, 0);
        }
        0
    })
});

// MSButtonBase's SetTextHook (`mText->SetText(t)`, then the Rust button's TextSet) and GetText (`mText->GetText()`)
small_layer!(ms_text_layer, |me, k, a| {
    let w = crate::wrapobj::msbtn_text(me as isize)?;
    match k {
        KC::SetTextHook => {
            crate::wrapobj::game_wrap_op(w, crate::guihost::EeWonWbText::SetText, a)?;
            if let Some(o) = crate::registry::lookup_arc::<crate::msbtnobj::EeWonMsButton>(me as isize) {
                o.call(crate::msbtnobj::EeWonMsBtnCall::TextSet, 0, 0, 0);
            }
            Some(0)
        }
        KC::ButtonText => crate::wrapobj::game_wrap_op(w, crate::guihost::EeWonWbText::Text, 0),
        _ => None,
    }
});

fn z0(_: isize) -> isize {
    0
}
