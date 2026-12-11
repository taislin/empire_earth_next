//! A component's kind as Rust (R6 WON GUI round 45, the component handle): the C++ `Component` and `Container` have
//! no GUI virtuals; each former virtual is a forward into `compobj::ee_won_comp_call`, which dispatches here first.
//!
//! An object's kind is its **layers**, a short list per component, most derived last: each a function that answers
//! the calls its class overrides (and says "not mine" for the rest) and the class's Rust object. A Rust widget's
//! maker pushes its layer and its free pops it, so a call made while the object is being destroyed reaches the
//! base's, as the vtable did; a C++ class that still overrides (the lobby's subclasses until they are Rust kinds)
//! pushes a hook layer from a member (`EE_WON_COMP_HOOKS`, WONLobbyGUI.h). `~Component` drops what is left. Below
//! every layer run the root, container and component levels (compobj.rs).
//!
//! A layer's base is the layers below it: the dispatch keeps a per-thread stack of the layers running, and
//! `ee_won_comp_base` (C++ `Component::BaseCall`, the qualified `Component::X()` calls of the overrides) resumes
//! below the innermost one running on that object.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, Weak};

use crate::compobj::EeWonCompCall;

/// A layer's function: the call `k` on the component `me` whose layer holds `obj`; it sets `*done = false` for a
/// call its class does not override (the dispatch then asks the layer below).
pub type EeWonLayerFn = Option<
    fn(me: *mut c_void, obj: *mut c_void, k: EeWonCompCall, a: isize, b: isize, c: isize, done: &mut bool) -> isize,
>;

type ArcLayerRun = dyn Fn(isize, EeWonCompCall, [isize; 3], &mut bool) -> isize + Send + Sync;

#[derive(Clone)]
enum Layer {
    Raw { f: fn(*mut c_void, *mut c_void, EeWonCompCall, isize, isize, isize, &mut bool) -> isize, obj: usize },
    Arc { tag: TypeId, obj: Weak<dyn Any + Send + Sync>, run: Arc<ArcLayerRun> },
}

/// The layers by component (most derived last); a component without layers has no entry.
static LAYERS: Mutex<Option<HashMap<usize, Vec<Layer>>>> = Mutex::new(None);

thread_local! {
    /// The layers running: (component, index of its layer), innermost last.
    static FRAMES: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
}

fn with_map<R>(f: impl FnOnce(&mut HashMap<usize, Vec<Layer>>) -> R) -> R {
    let mut g = LAYERS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn layers_of(me: usize) -> Vec<Layer> {
    with_map(|m| m.get(&me).cloned().unwrap_or_default())
}

/// Pushes a layer on the component `me` (its class's constructor, after its bases').
pub fn push(me: isize, f: EeWonLayerFn, obj: isize) {
    let Some(f) = f else { return };
    with_map(|m| m.entry(me as usize).or_default().push(Layer::Raw { f, obj: obj as usize }));
}

/// Pushes a typed `Arc`-backed layer on component `me` (holds a `Weak` back-reference so the layer never keeps
/// `obj` alive on its own).
pub fn push_arc<T: Send + Sync + 'static>(
    me: isize,
    obj: &Arc<T>,
    f: fn(isize, &T, EeWonCompCall, [isize; 3], &mut bool) -> isize,
) {
    let weak = Arc::downgrade(obj);
    let any_weak: Weak<dyn Any + Send + Sync> = weak.clone();
    let run: Arc<ArcLayerRun> = Arc::new(move |comp, k, args, done| {
        let Some(o) = weak.upgrade() else {
            *done = false;
            return 0;
        };
        f(comp, &o, k, args, done)
    });
    with_map(|m| {
        m.entry(me as usize).or_default().push(Layer::Arc { tag: TypeId::of::<T>(), obj: any_weak, run });
    });
}

/// Pushes a typed `Arc`-backed layer on component `me` only in the real game.
pub(crate) fn push_arc_game<T: Send + Sync + 'static>(
    me: isize,
    obj: &Arc<T>,
    f: fn(isize, &T, EeWonCompCall, [isize; 3], &mut bool) -> isize,
) {
    if crate::compobj::is_real_game() {
        push_arc(me, obj, f);
    }
}

/// Pops the most derived layer of `me` that has the function `f` (its class's destructor, before its bases').
pub fn pop(me: isize, f: EeWonLayerFn) {
    let Some(f) = f else { return };
    with_map(|m| {
        if let Some(v) = m.get_mut(&(me as usize)) {
            if let Some(i) = v.iter().rposition(|l| matches!(l, Layer::Raw { f: lf, .. } if *lf as usize == f as usize))
            {
                v.remove(i);
            }
            if v.is_empty() {
                m.remove(&(me as usize));
            }
        }
    });
}

/// Pops the most derived typed layer of type `T` on component `me`.
pub fn pop_arc<T: 'static>(me: isize) {
    let tag = TypeId::of::<T>();
    with_map(|m| {
        if let Some(v) = m.get_mut(&(me as usize)) {
            if let Some(i) = v.iter().rposition(|l| matches!(l, Layer::Arc { tag: t, .. } if *t == tag)) {
                v.remove(i);
            }
            if v.is_empty() {
                m.remove(&(me as usize));
            }
        }
    });
}

/// Pops the most derived typed layer holding `obj` on component `me`.
pub(crate) fn pop_arc_obj<T: Send + Sync + 'static>(me: isize, obj: &Arc<T>) {
    let w = Arc::downgrade(obj);
    let target: Weak<dyn Any + Send + Sync> = w;
    with_map(|m| {
        if let Some(v) = m.get_mut(&(me as usize)) {
            if let Some(i) = v.iter().rposition(|l| matches!(l, Layer::Arc { obj: w, .. } if Weak::ptr_eq(w, &target)))
            {
                v.remove(i);
            }
            if v.is_empty() {
                m.remove(&(me as usize));
            }
        }
    });
}

/// Pops the most derived layer of `me` that holds the object `obj`.
pub(crate) fn pop_obj(me: isize, obj: isize) {
    with_map(|m| {
        if let Some(v) = m.get_mut(&(me as usize)) {
            if let Some(i) = v.iter().rposition(|l| matches!(l, Layer::Raw { obj: o, .. } if *o == obj as usize)) {
                v.remove(i);
            }
            if v.is_empty() {
                m.remove(&(me as usize));
            }
        }
    });
}

/// Pushes the layer of a Rust widget object in the game (its maker; the drivers' worlds dispatch in C++).
pub(crate) fn push_game(me: *mut c_void, f: EeWonLayerFn, obj: *const c_void) {
    if crate::compobj::is_real_game() {
        push(me as isize, f, obj as isize);
    }
}

/// A Rust widget family's layer function `$name` over its object type (a handle): the component calls its class
/// overrides, each mapped to the family's call (`$v`) and run by `$body` with the same arguments.
macro_rules! comp_layer_safe {
    ($name:ident, $obj:ty, |$o:ident, $v:ident, $a:ident, $b:ident, $c:ident| $body:expr, { $($call:ident => $var:expr),+ $(,)? }) => {
        pub(crate) fn $name(
            _me: *mut c_void,
            obj: *mut c_void,
            call: EeWonCompCall,
            $a: isize,
            $b: isize,
            $c: isize,
            done: &mut bool,
        ) -> isize {
            let $v = match call {
                $(EeWonCompCall::$call => $var,)+
                _ => {
                    *done = false;
                    return 0;
                }
            };
            let $o = obj as *const $obj;
            let _ = ($a, $b, $c);
            $body
        }
    };
}

// ---- the widget families' layers (R6 WON GUI round 45: their C++ forwards of Component's and Container's calls
// went); each is pushed when the family's object registers (registry.rs) and popped when it unregisters
use crate::barobj::{EeWonBarCall as Bar, EeWonScrollbar};
use crate::btnobj::{ee_won_btn_call, EeWonBtnCall as Btn, EeWonButton};
use crate::comboobj::{EeWonComboBox, EeWonComboCall as Combo};
use crate::dialogobj::{EeWonDialog, EeWonDlgCall as Dlg};
use crate::inputobj::{EeWonInput, EeWonInputCall as In};
use crate::labelobj::{EeWonLabel, EeWonLabelCall as Lab};
use crate::listobj::{EeWonList, EeWonListCall as List};
use crate::menuobj::{EeWonMenu, EeWonMenuCall as Menu};
use crate::msbtnobj::{EeWonMsBtnCall as Msb, EeWonMsButton};
use crate::multiobj::{EeWonMHead, EeWonMHeadCall as Head, EeWonMulti, EeWonMultiCall as Multi};
use crate::paneobj::{EeWonPaneCall as Pane, EeWonScrollPane};
use crate::scrollerobj::{EeWonScroller, EeWonScrollerCall as Scr};
use crate::splitobj::{EeWonSplitCall as Split, EeWonSplitter};
use crate::tabobj::{EeWonTabBar, EeWonTabBarCall as TabBar, EeWonTabCall as Tab, EeWonTabCtrl};
use crate::textobj::{ee_won_text_call, EeWonText, EeWonTextCall as Text};
use crate::treeobj::{EeWonTree, EeWonTreeCall as Tree};
use crate::wonbtnobj::{EeWonWbCall as Wb, EeWonWonButton};

macro_rules! comp_layer_arc {
    ($name:ident, $ty:ty, $call:expr, { $($k:ident => $v:expr),* $(,)? }) => {
        pub(crate) fn $name(_me: isize, o: &$ty, k: EeWonCompCall, args: [isize; 3], done: &mut bool) -> isize {
            match k {
                $(EeWonCompCall::$k => ($call)(o, $v, args[0], args[1], args[2]),)*
                _ => {
                    *done = false;
                    0
                }
            }
        }
    };
}

comp_layer_arc!(pane_layer, EeWonScrollPane, |o: &EeWonScrollPane, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => Pane::SizeChanged, DesiredSize => Pane::DesiredSize, MouseWheel => Pane::MouseWheel,
    Paint => Pane::Paint,
});
comp_layer_arc!(input_layer, EeWonInput, |o: &EeWonInput, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => In::SizeChanged, DesiredSize => In::DesiredSize, GotFocus => In::GotFocus, LostFocus => In::LostFocus,
    MouseDown => In::MouseDown, MouseUp => In::MouseUp, MouseExit => In::MouseExit, MouseDrag => In::MouseDrag,
    TimerEvent => In::TimerEvent, KeyChar => In::KeyChar, KeyDown => In::KeyDown, Paint => In::Paint,
});
comp_layer_arc!(label_layer, EeWonLabel, |o: &EeWonLabel, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => Lab::SizeChanged, DesiredSize => Lab::DesiredSize, Paint => Lab::Paint,
});
comp_layer_safe!(btn_layer, EeWonButton, |o, v, a, b, c| ee_won_btn_call(ee_won_core::handles::Handle::from_raw(o as usize), v, a, b, c), {
    AddedToParent => Btn::AddedToParent, MouseEnter => Btn::MouseEnter, MouseExit => Btn::MouseExit,
    MouseDown => Btn::MouseDown, MouseUp => Btn::MouseUp, MouseDrag => Btn::MouseDrag, GotFocus => Btn::GotFocus,
    LostFocus => Btn::LostFocus, KeyUp => Btn::KeyUp, KeyDown => Btn::KeyDown, TimerEvent => Btn::TimerEvent,
    MouseHover => Btn::MouseHover,
});
comp_layer_arc!(msbtn_layer, EeWonMsButton, |o: &EeWonMsButton, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => Msb::SizeChanged, DesiredSize => Msb::DesiredSize,
});
comp_layer_arc!(wonbtn_layer, EeWonWonButton, |o: &EeWonWonButton, v, a, b, c| o.call(v, a, b, c, 0), {
    SizeChanged => Wb::SizeChanged, DesiredSize => Wb::DesiredSize, Paint => Wb::Paint, SetTextHook => Wb::SetTextHook,
    ButtonText => Wb::GetText,
});
comp_layer_arc!(combo_layer, EeWonComboBox, |o: &EeWonComboBox, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => Combo::SizeChanged, MouseDown => Combo::MouseDown, MouseWheel => Combo::MouseWheel,
    GotFocus => Combo::GotFocus, LostFocus => Combo::LostFocus, KeyDown => Combo::KeyDown,
    AddedToParent => Combo::AddedToParent, HandleEvent => Combo::HandleComponentEvent, SetEnabled => Combo::SetEnabled,
});
comp_layer_arc!(list_layer, EeWonList, |o: &EeWonList, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => List::SizeChanged, MouseEnter => List::MouseEnter, MouseExit => List::MouseExit,
    MouseDown => List::MouseDown, MouseUp => List::MouseUp, MouseMove => List::MouseMove, MouseDrag => List::MouseDrag,
    KeyDown => List::KeyDown,
});
comp_layer_arc!(multi_layer, EeWonMulti, |o: &EeWonMulti, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => Multi::SizeChanged,
});
comp_layer_arc!(tree_layer, EeWonTree, |o: &EeWonTree, v, a, b, c| o.call(v, a, b, c), {
    HandleEvent => Tree::HandleEvent,
});
comp_layer_arc!(menu_layer, EeWonMenu, |o: &EeWonMenu, v, a, b, c| o.call(v, a, b, c), {
    MouseDown => Menu::MouseDown, MouseUp => Menu::MouseUp, MouseMove => Menu::MouseMove,
    TimerEvent => Menu::TimerEvent, HandleEvent => Menu::HandleEvent,
});
comp_layer_arc!(dlg_layer, EeWonDialog, |o: &EeWonDialog, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => Dlg::SizeChanged, MouseExit => Dlg::MouseExit, MouseDown => Dlg::MouseDown, MouseUp => Dlg::MouseUp,
    MouseDrag => Dlg::MouseDrag, GotFocus => Dlg::GotFocus, LostFocus => Dlg::LostFocus, KeyDown => Dlg::KeyDown,
    CanClose => Dlg::CanClose, HandleEvent => Dlg::HandleComponentEvent,
});
comp_layer_safe!(text_layer, EeWonText, |o, v, a, b, c| ee_won_text_call(ee_won_core::handles::Handle::from_raw(o as usize), v, a, b, c), {
    SizeChanged => Text::SizeChanged, MouseEnter => Text::MouseEnter, MouseExit => Text::MouseExit,
    MouseDown => Text::MouseDown, MouseUp => Text::MouseUp, MouseMove => Text::MouseMove, MouseDrag => Text::MouseDrag,
    TimerEvent => Text::TimerEvent, KeyChar => Text::KeyChar, KeyDown => Text::KeyDown,
    NotifyRootVisibility => Text::NotifyRootVisibility,
});
comp_layer_arc!(bar_layer, EeWonScrollbar, |o: &EeWonScrollbar, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => Bar::SizeChanged, MouseDown => Bar::MouseDown, MouseDrag => Bar::MouseDrag,
    AddedToParent => Bar::AddedToParent, HandleEvent => Bar::HandleEvent, SetEnabled => Bar::SetEnabled,
});
// (every scroller is a ScrollbarScroller: its AddedToParent and HandleComponentEvent with Scroller's two)
comp_layer_arc!(scroller_layer, EeWonScroller, |o: &EeWonScroller, v, a, b, c| o.call(v, a, b, c), {
    MouseDown => Scr::MouseDown, MouseWheel => Scr::MouseWheel, AddedToParent => Scr::AddedToParent,
    HandleEvent => Scr::HandleEvent,
});
comp_layer_arc!(split_layer, EeWonSplitter, |o: &EeWonSplitter, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => Split::SizeChanged, MouseDown => Split::MouseDown, MouseUp => Split::MouseUp,
    MouseDrag => Split::MouseDrag, HandleEvent => Split::HandleEvent,
});
comp_layer_arc!(mhead_layer, EeWonMHead, |o: &EeWonMHead, v, a, b, c| o.call(v, a, b, c), {
    SizeChanged => Head::SizeChanged, MouseExit => Head::MouseExit, MouseDown => Head::MouseDown,
    MouseUp => Head::MouseUp, MouseMove => Head::MouseMove, MouseDrag => Head::MouseDrag,
    HandleEvent => Head::HandleEvent,
});
comp_layer_arc!(tab_layer, EeWonTabCtrl, |o: &EeWonTabCtrl, v, a, b, _c| o.call(v, a, b), {
    SizeChanged => Tab::SizeChanged, DesiredSize => Tab::DesiredSize, KeyDown => Tab::KeyDown,
    AddedToParent => Tab::AddedToParent, HandleEvent => Tab::HandleComponentEvent, TabFocus => Tab::TabFocus,
});
comp_layer_arc!(tabbar_layer, EeWonTabBar, |o: &EeWonTabBar, v, a, _b, _c| o.call(v, a), {
    HandleEvent => TabBar::HandleComponentEvent,
});

/// The layer of a registered family object's kind, None for a kind that is no widget class's override set.
pub(crate) fn layer_of(kind: crate::registry::EeWonGuiKind) -> EeWonLayerFn {
    use crate::registry::EeWonGuiKind as G;
    Some(match kind {
        G::Button => btn_layer,
        G::Text => text_layer,
        _ => return None,
    })
}

/// The plain components whose overrides are Rust layers (R6 WON GUI round 47: their C++ hook layers went).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonPaintLayer {
    /// ImageComponent: `mImage` at the component's end, then `mTile` and `mStretch`
    Image = 1,
    /// RectangleComponent: `mSolidColor`, `mOutlineColor` at the component's end
    Rectangle,
    /// ListAreaToolTip: its paint (tipobj.rs)
    Tip,
    /// ScrollAreaViewport: the cursor its area's, the child's state ignored, the child's repaint through the views
    Viewport,
    /// BrowserComponent: AddedToParent its Rust record's (`mRust` after `mHTMLView`)
    Browser,
    /// MSButtonBase: the text's hook and the text, its wrapped text's (`mText`)
    MsText,
    /// RectangleComponent3D: its paint (no base), the members compmade.rs `Rect3D` at the component's end
    Rectangle3D,
}

/// Pushes the layer of the plain component `comp` (its class's constructor; `~Component` drops it).
pub(crate) fn ee_won_paint_layer_push(comp: *mut c_void, kind: EeWonPaintLayer) {
    let f: EeWonLayerFn = Some(match kind {
        EeWonPaintLayer::Image => crate::gamehost::image_layer,
        EeWonPaintLayer::Rectangle => crate::gamehost::rect_layer,
        EeWonPaintLayer::Tip => crate::gamehost::tip_layer,
        EeWonPaintLayer::Viewport => crate::gamehost::viewport_layer,
        EeWonPaintLayer::Browser => crate::gamehost::browser_layer,
        EeWonPaintLayer::MsText => crate::gamehost::ms_text_layer,
        EeWonPaintLayer::Rectangle3D => crate::gamehost::rect3d_layer,
    });
    push_game(comp, f, std::ptr::null());
}

/// Drops every layer left on a component (`~Component`).
pub(crate) fn ee_won_comp_layers_drop(me: *mut c_void) {
    with_map(|m| m.remove(&(me as usize)));
}

/// Runs the call on the layers of `me` from index `top` down (exclusive of `top` itself when `skip`): the answer of
/// the first that overrides it, None when none does.
fn run_from(me: isize, layers: &[Layer], top: usize, k: EeWonCompCall, a: isize, b: isize, c: isize) -> Option<isize> {
    for i in (0..top).rev() {
        let l = &layers[i];
        let mut done = true;
        FRAMES.with(|s| s.borrow_mut().push((me as usize, i)));
        let r = match l {
            Layer::Raw { f, obj } => f(me as *mut c_void, *obj as *mut c_void, k, a, b, c, &mut done),
            Layer::Arc { run, .. } => run(me, k, [a, b, c], &mut done),
        };
        FRAMES.with(|s| s.borrow_mut().pop());
        if done {
            return Some(r);
        }
    }
    None
}

/// The call on the layers of `me` (the dispatch's first step): the most derived layer's answer, None when no layer
/// overrides it.
pub fn dispatch(me: isize, k: EeWonCompCall, a: isize, b: isize, c: isize) -> Option<isize> {
    let layers = layers_of(me as usize);
    if layers.is_empty() {
        return None;
    }
    run_from(me, &layers, layers.len(), k, a, b, c)
}

/// The call on the layers of `me` below the innermost layer running on it (none when none is running): a base
/// call. None when no layer below overrides it.
pub fn below(me: isize, k: EeWonCompCall, a: isize, b: isize, c: isize) -> Option<isize> {
    let layers = layers_of(me as usize);
    let top = FRAMES.with(|s| s.borrow().iter().rev().find(|f| f.0 == me as usize).map(|f| f.1));
    // (a call with no layer of `me` running, an override called by its C++ type, resumes under every layer)
    let top = top.unwrap_or(0).min(layers.len());
    run_from(me, &layers, top, k, a, b, c)
}

/// Whether `me` has a layer.
#[cfg(test)]
pub(crate) fn has_layers(me: isize) -> bool {
    with_map(|m| m.contains_key(&(me as usize)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paints(
        _me: *mut c_void,
        obj: *mut c_void,
        k: EeWonCompCall,
        a: isize,
        _b: isize,
        _c: isize,
        done: &mut bool,
    ) -> isize {
        if k != EeWonCompCall::Paint {
            *done = false;
            return 0;
        }
        obj as isize * 10 + a
    }
    fn base_paints(
        me: *mut c_void,
        _obj: *mut c_void,
        k: EeWonCompCall,
        a: isize,
        _b: isize,
        _c: isize,
        done: &mut bool,
    ) -> isize {
        if k != EeWonCompCall::Paint {
            *done = false;
            return 0;
        }
        1000 + below(me as isize, k, a, 0, 0).unwrap_or(-1)
    }

    #[test]
    fn the_most_derived_layer_answers_and_calls_its_base() {
        let me = 0x5a5a0;
        push(me, Some(paints), 3);
        assert_eq!(dispatch(me, EeWonCompCall::Paint, 4, 0, 0), Some(34));
        assert_eq!(dispatch(me, EeWonCompCall::MouseExit, 0, 0, 0), None);
        push(me, Some(base_paints), 0);
        assert_eq!(dispatch(me, EeWonCompCall::Paint, 4, 0, 0), Some(1034));
        pop(me, Some(base_paints));
        assert_eq!(dispatch(me, EeWonCompCall::Paint, 1, 0, 0), Some(31));
        pop_obj(me, 3);
        assert!(!has_layers(me));
        assert_eq!(dispatch(me, EeWonCompCall::Paint, 1, 0, 0), None);
    }
}
