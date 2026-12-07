//! The game's list items' virtuals by the item's kind (R6 WON GUI round 43).
//!
//! The game's ListItem hierarchy is closed (WONLobbyGUI.h: ListItem, TextListItem, RustRow, RustTextRow, MenuItem,
//! ComponentListItem, TreeItem, MultiListItem and the lobby's NetworkAdapterListItem); each constructor writes its
//! class into the item's record (`EeWonListItemRec::mKind`, records.rs). Every virtual of those classes was already a
//! Rust call (leafpaint.rs's text, menu and component items, rowobj.rs, treeobj.rs, multiobj.rs) or a default body,
//! reached back through the list hosts' item ops (`ItemPaint` .. `ItemMouseUp`, `ItemCompare`, the sort's
//! `SortItems` / `LowerBound` / `Less` / `CallSortFunc`, `MenuItemOf`). In the game those ops are answered here by
//! the kind, calling the Rust implementations directly; a driver's world keeps its own hosts (None here).
//!
//! The text items' draw (`ItemDraw`, the slots of WONDrawOne) and the component item's two component virtuals
//! (`CompItemAdded`, `CompItemPaint`) are leafpaint.rs game_paint_op's (R6 WON GUI round 44: the C++ leaf hosts
//! went); a component item's mouse forwards go to its component through the list's
//! container host (`CtChild`, `CtChildMouseDown` / `CtChildMouseUp`), as Container's own forwards do.

use std::ffi::c_void;

use crate::guihost::{EeWonCtVirt as V, EeWonGuiOp as Op};
use crate::leafpaint::EeWonLeaf;
use crate::records::{self, EeWonListItemKind as Kind};

fn text_leaf(item: isize) -> EeWonLeaf {
    EeWonLeaf::new(item as *mut c_void, None)
}

fn comp_leaf(item: isize) -> EeWonLeaf {
    EeWonLeaf::new(item as *mut c_void, None)
}

/// The item's class (its record's kind).
pub fn kind(item: isize) -> Kind {
    // SAFETY: the game's live list item (every caller's contract); its constructor wrote a valid kind
    unsafe { (*records::list_item(item)).mKind }
}

fn rec(item: isize) -> records::EeWonListItemRec {
    // SAFETY: as `kind`
    unsafe { *records::list_item(item) }
}

/// `NetworkAdapterListItem::Compare`'s first step: the default entry (host 0) first; `None` when the columns decide.
pub fn adapter_order(host: i32, other: i32) -> Option<i32> {
    if host == other {
        Some(0)
    } else if host == 0 {
        Some(-1)
    } else if other == 0 {
        Some(1)
    } else {
        None
    }
}

// ---- the rows' Rust objects

fn row_call(item: isize, call: crate::rowobj::EeWonRowCall, list: isize, a: isize, b: isize, c: isize) -> isize {
    let Some(row) = crate::rowobj::row_of(item as *mut c_void) else {
        return 0;
    };
    row.call(call, item, list, a, b, c)
}

fn node_call(item: isize, list: isize, call: crate::treeobj::EeWonTNodeCall, a: isize, b: isize, c: isize) -> isize {
    let Some(node) = crate::registry::lookup_arc::<crate::treeobj::EeWonTNode>(item) else {
        return 0;
    };
    let tree = if list != 0 { crate::registry::lookup_arc::<crate::treeobj::EeWonTree>(list) } else { None };
    node.call(tree.as_deref(), call, a, b, c)
}

fn mrow_call(item: isize, list: isize, call: crate::multiobj::EeWonMRowCall, a: isize, b: isize, c: isize) -> isize {
    let Some(row) = crate::registry::lookup_arc::<crate::multiobj::EeWonMRow>(item) else {
        return 0;
    };
    let multi = if list != 0 { crate::registry::lookup_arc::<crate::multiobj::EeWonMulti>(list) } else { None };
    row.call(multi.as_deref(), call, a, b, c)
}

/// A component item's component (`mComponent`, at the registered offset; 0 before the registration).
fn component(item: isize) -> isize {
    let Some(at) = crate::leafpaint::leaf_at() else { return 0 };
    // SAFETY: the game's live component item and its SmartPtr at the registered offset
    unsafe { *((item as usize + at.comp_item_component) as *const isize) }
}

/// A virtual of the component item's component, through the list's container host.
fn comp_virt(item: isize, list: isize, v: V, x: isize, y: isize) {
    let c = component(item);
    if let (true, Some(ct)) = (c != 0, crate::registry::lookup_arc::<crate::ctobj::EeWonContainer>(list)) {
        ct.child_virt(c, v, x, y);
    }
}

fn comp_button(item: isize, list: isize, down: bool, x: isize, y: isize, b: isize) {
    let c = component(item);
    if let (true, Some(ct)) = (c != 0, crate::registry::lookup_arc::<crate::ctobj::EeWonContainer>(list)) {
        ct.child_button(c, down, x, y, b);
    }
}

// ---- the virtuals

/// `item->Paint(*(Graphics*)g, list)`.
pub fn paint(item: isize, g: isize, list: isize) {
    use crate::multiobj::EeWonMRowCall as M;
    use crate::rowobj::EeWonRowCall as R;
    use crate::treeobj::EeWonTNodeCall as N;
    match kind(item) {
        Kind::Base => {}
        Kind::Text => text_leaf(item).text_item_paint(g, list),
        Kind::Menu => text_leaf(item).menu_item_paint(g, list),
        Kind::RustRow | Kind::RustTextRow => {
            row_call(item, R::Paint, list, g, 0, 0);
        }
        Kind::Component => comp_leaf(item).component_item_paint(g, list),
        Kind::Tree => {
            node_call(item, list, N::Paint, g, 0, 0);
        }
        Kind::MultiRow | Kind::NetAdapter => {
            mrow_call(item, list, M::Paint, g, 0, 0);
        }
    }
}

/// `item->CalcDimensions(list)`.
pub(crate) fn calc_dimensions(item: isize, list: isize) {
    use crate::multiobj::EeWonMRowCall as M;
    use crate::rowobj::EeWonRowCall as R;
    use crate::treeobj::EeWonTNodeCall as N;
    match kind(item) {
        Kind::Base => {}
        Kind::Text => text_leaf(item).text_item_measure(list),
        Kind::Menu => text_leaf(item).menu_item_measure(list),
        Kind::RustRow | Kind::RustTextRow => {
            row_call(item, R::CalcDimensions, list, 0, 0, 0);
        }
        Kind::Component => comp_leaf(item).component_item_measure(),
        Kind::Tree => {
            node_call(item, list, N::CalcDimensions, 0, 0, 0);
        }
        Kind::MultiRow | Kind::NetAdapter => {
            mrow_call(item, list, M::CalcDimensions, 0, 0, 0);
        }
    }
}

/// `item->SetViewport(list, (Container*)viewport)`.
pub fn set_viewport(item: isize, list: isize, viewport: isize) {
    match kind(item) {
        Kind::Component => comp_leaf(item).component_item_viewport(viewport),
        Kind::Tree => {
            node_call(item, list, crate::treeobj::EeWonTNodeCall::SetViewport, viewport, 0, 0);
        }
        Kind::MultiRow | Kind::NetAdapter => {
            mrow_call(item, list, crate::multiobj::EeWonMRowCall::SetViewport, viewport, 0, 0);
        }
        _ => {}
    }
}

/// `TextListItem::Paint(g, list)` (whatever the item's kind: the lobby's text rows call it as their base's).
pub fn text_paint(item: isize, g: isize, list: isize) {
    text_leaf(item).text_item_paint(g, list)
}

/// `TextListItem::CalcDimensions(list)` (as `text_paint`).
pub fn text_calc(item: isize, list: isize) {
    text_leaf(item).text_item_measure(list)
}

/// `TextListItem::Compare`: the two items' texts without case.
pub fn text_compare(item: isize, other: isize) -> i32 {
    let x = crate::leafpaint::item_text(item).unwrap_or_default();
    let y = crate::leafpaint::item_text(other).unwrap_or_default();
    crate::guistring::compare_no_case(&x, &y, &ee_won_net::chat::CrtChat)
}

/// `item->Compare(other, list)`.
pub fn compare(item: isize, other: isize, list: isize) -> i32 {
    use crate::multiobj::EeWonMRowCall as M;
    use crate::rowobj::EeWonRowCall as R;
    match kind(item) {
        // `this<other`
        Kind::Base | Kind::Component => i32::from(item < other),
        Kind::Text | Kind::Menu => text_compare(item, other),
        // the other item's row and, for the plain row, `this-other` in ListItems
        Kind::RustRow => {
            let o = crate::rowobj::row_of(other as *mut c_void).map_or(0, |r| r.id() as isize);
            let d = item.wrapping_sub(other) / records::EE_WON_LIST_ITEM_SIZE as isize;
            row_call(item, R::Compare, list, o, other, d) as i32
        }
        Kind::RustTextRow => {
            let o = crate::rowobj::row_of(other as *mut c_void).map_or(0, |r| r.id() as isize);
            row_call(item, R::Compare, list, o, other, 0) as i32
        }
        Kind::Tree => node_call(item, list, crate::treeobj::EeWonTNodeCall::Compare, other, 0, 0) as i32,
        Kind::MultiRow => mrow_call(item, list, M::Compare, other, 0, 0) as i32,
        Kind::NetAdapter => {
            // SAFETY: the game's live adapter rows (the original's static_cast of the other item)
            let (h, o) = unsafe { ((*records::adapter_item(item)).mHost, (*records::adapter_item(other)).mHost) };
            match adapter_order(h, o) {
                Some(r) => r,
                None => mrow_call(item, list, M::Compare, other, 0, 0) as i32,
            }
        }
    }
}

/// `item->CanSelect(list, x, y)`.
pub(crate) fn can_select(item: isize, list: isize, x: isize, y: isize) -> bool {
    match kind(item) {
        Kind::RustRow => row_call(item, crate::rowobj::EeWonRowCall::CanSelect, list, x, y, 0) != 0,
        Kind::Tree => node_call(item, list, crate::treeobj::EeWonTNodeCall::CanSelect, x, y, 0) != 0,
        Kind::MultiRow | Kind::NetAdapter => {
            mrow_call(item, list, crate::multiobj::EeWonMRowCall::CanSelect, x, y, 0) != 0
        }
        _ => rec(item).mSelectable,
    }
}

/// `item->SetPos(x, y)`.
pub(crate) fn set_pos(item: isize, x: isize, y: isize) {
    match kind(item) {
        Kind::Component => comp_leaf(item).component_item_set_pos(x, y),
        Kind::Tree => {
            node_call(item, 0, crate::treeobj::EeWonTNodeCall::SetPos, x, y, 0);
        }
        Kind::MultiRow | Kind::NetAdapter => {
            mrow_call(item, 0, crate::multiobj::EeWonMRowCall::SetPos, x, y, 0);
        }
        // SAFETY: as `kind`
        _ => unsafe { (*records::list_item(item)).mTop = y as i32 },
    }
}

/// `item->Contains(x, y)`.
pub fn contains(item: isize, x: isize, y: isize) -> bool {
    if kind(item) == Kind::Component {
        let c = component(item);
        // SAFETY: the game's live component (Component::Contains, not virtual)
        return c != 0
            && unsafe {
                crate::compobj::ee_won_comp_call(
                    c as *mut c_void,
                    crate::compobj::host(),
                    crate::compobj::EeWonCompCall::Contains,
                    x as i32 as isize,
                    y as i32 as isize,
                    0,
                )
            } != 0;
    }
    let r = rec(item);
    let y = y as i32;
    y >= r.mTop && y < r.mTop.wrapping_add(r.mHeight)
}

/// The mouse virtuals (`MouseEnter` .. `MouseUp`) by their item op: (x, y) and the button.
pub fn mouse(item: isize, list: isize, op: Op, x: isize, y: isize, b: isize) {
    use crate::multiobj::EeWonMRowCall as M;
    use crate::treeobj::EeWonTNodeCall as N;
    match kind(item) {
        Kind::Component => match op {
            Op::ItemMouseEnter => comp_virt(item, list, V::MouseEnter, x, y),
            Op::ItemMouseExit => comp_virt(item, list, V::MouseExit, 0, 0),
            Op::ItemMouseMove => comp_virt(item, list, V::MouseMove, x, y),
            Op::ItemMouseDrag => comp_virt(item, list, V::MouseDrag, x, y),
            Op::ItemMouseDown => comp_button(item, list, true, x, y, b),
            _ => comp_button(item, list, false, x, y, b),
        },
        Kind::RustRow if op == Op::ItemMouseDown => {
            row_call(item, crate::rowobj::EeWonRowCall::MouseDown, list, x, y, b);
        }
        Kind::Tree => {
            let n = match op {
                Op::ItemMouseEnter => N::MouseEnter,
                Op::ItemMouseExit => N::MouseExit,
                Op::ItemMouseMove => N::MouseMove,
                Op::ItemMouseDrag => N::MouseDrag,
                Op::ItemMouseDown => N::MouseDown,
                _ => N::MouseUp,
            };
            node_call(item, list, n, x, y, b);
        }
        Kind::MultiRow | Kind::NetAdapter => {
            let m = match op {
                Op::ItemMouseEnter => M::MouseEnter,
                Op::ItemMouseExit => M::MouseExit,
                Op::ItemMouseMove => M::MouseMove,
                Op::ItemMouseDrag => M::MouseDrag,
                Op::ItemMouseDown => M::MouseDown,
                _ => M::MouseUp,
            };
            mrow_call(item, list, m, x, y, b);
        }
        _ => {}
    }
}

// ---- the sort (ListArea::LineSortPred over the list's sort function, DefaultSortFunc the items' Compare)

type SortFn = unsafe extern "C" fn(isize, isize, isize) -> i32;

/// The list's own sort function (`mSortFunc`; 0 for none, DefaultSortFunc).
fn sort_func(list: isize) -> usize {
    match crate::gamefwd::member(list, |at| at.list_sort_func) {
        // SAFETY: the game's live list and its function pointer member
        Some(p) => unsafe { *(p as *const usize) },
        None => 0,
    }
}

/// `f(list, a, b)`: a list sort function (`ListArea::SortFunc`, a plain C function).
fn call_sort(f: usize, list: isize, a: isize, b: isize) -> i32 {
    // SAFETY: a `ListArea::SortFunc` the list was given (int (*)(ListArea*, const ListItem*, const ListItem*))
    unsafe { std::mem::transmute::<usize, SortFn>(f)(list, a, b) }
}

/// `GetSortFunc()(list, a, b)`.
fn sort_compare(f: usize, list: isize, a: isize, b: isize) -> i32 {
    if f == 0 {
        compare(a, b, list)
    } else {
        call_sort(f, list, a, b)
    }
}

/// `LineSortPred(list, GetSortFunc(), kind)(a, b)`: ascending (kind 0) a before b, else b before a.
fn less(f: usize, list: isize, a: isize, b: isize, ascending: bool) -> bool {
    let r = sort_compare(f, list, a, b);
    if ascending {
        r < 0
    } else {
        r > 0
    }
}

/// A stable merge sort by `less` (never panics on an inconsistent order, which a list's sort function may be).
fn merge_sort(v: &mut [isize], less: &dyn Fn(isize, isize) -> bool) {
    let n = v.len();
    if n < 2 {
        return;
    }
    let mut buf = v.to_vec();
    let mut width = 1;
    while width < n {
        let mut i = 0;
        while i < n {
            let mid = (i + width).min(n);
            let end = (i + 2 * width).min(n);
            let (mut l, mut r, mut k) = (i, mid, i);
            while l < mid && r < end {
                // the right one first only when strictly before the left one (stable)
                if less(v[r], v[l]) {
                    buf[k] = v[r];
                    r += 1;
                } else {
                    buf[k] = v[l];
                    l += 1;
                }
                k += 1;
            }
            buf[k..k + (mid - l)].copy_from_slice(&v[l..mid]);
            k += mid - l;
            buf[k..k + (end - r)].copy_from_slice(&v[r..end]);
            i = end;
        }
        v.copy_from_slice(&buf);
        width *= 2;
    }
}

/// `std::lower_bound(v, item, less)`: the first place whose item is not before `item`.
fn lower_bound(v: &[isize], item: isize, less: &dyn Fn(isize, isize) -> bool) -> usize {
    let (mut lo, mut hi) = (0, v.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if less(v[mid], item) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

/// # Safety
/// `p` holds `n` item pointers (NULL for none).
unsafe fn items<'a>(p: isize, n: isize) -> &'a mut [isize] {
    if p == 0 || n <= 0 {
        return &mut [];
    }
    // SAFETY: the contract
    unsafe { std::slice::from_raw_parts_mut(p as *mut isize, n as usize) }
}

// ---- the hosts' item ops

/// The list `list`'s item ops in the game (ListAreaHostCall's item cases, the rows' own hosts' SetPos and Contains);
/// None in a driver's world and for the other ops.
pub(crate) fn game_op(list: isize, op: Op, a: isize, b: isize, c: isize, d: isize) -> Option<isize> {
    if !matches!(
        op,
        Op::ItemSetPos
            | Op::ItemSetPosXY
            | Op::ItemContains
            | Op::ItemCanSelect
            | Op::ItemCalcDimensions
            | Op::ItemSetViewport
            | Op::ItemPaint
            | Op::ItemMouseEnter
            | Op::ItemMouseExit
            | Op::ItemMouseMove
            | Op::ItemMouseDrag
            | Op::ItemMouseDown
            | Op::ItemMouseUp
            | Op::ItemCompare
            | Op::CallSortFunc
            | Op::SortItems
            | Op::LowerBound
            | Op::Less
            | Op::MenuItemOf
    ) || !crate::compobj::is_game()
    {
        return None;
    }
    let (bi, ci, di) = (b as i32 as isize, c as i32 as isize, d as i32 as isize);
    Some(match op {
        Op::ItemSetPos => {
            set_pos(a, 0, bi);
            0
        }
        Op::ItemSetPosXY => {
            set_pos(a, bi, ci);
            0
        }
        Op::ItemContains => isize::from(contains(a, bi, ci)),
        Op::ItemCanSelect => isize::from(can_select(a, list, bi, ci)),
        Op::ItemCalcDimensions => {
            calc_dimensions(a, list);
            0
        }
        Op::ItemSetViewport => {
            set_viewport(a, list, b);
            0
        }
        Op::ItemPaint => {
            paint(a, b, list);
            0
        }
        Op::ItemMouseEnter | Op::ItemMouseExit | Op::ItemMouseMove | Op::ItemMouseDrag => {
            mouse(a, list, op, bi, ci, 0);
            0
        }
        Op::ItemMouseDown | Op::ItemMouseUp => {
            mouse(a, list, op, bi, ci, di);
            0
        }
        Op::ItemCompare => compare(a, b, list) as isize,
        Op::CallSortFunc => call_sort(a as usize, list, b, c) as isize,
        Op::SortItems => {
            let f = sort_func(list);
            // SAFETY: `b` items at `a` (the op's contract)
            merge_sort(unsafe { items(a, b) }, &|x, y| less(f, list, x, y, c == 0));
            0
        }
        Op::LowerBound => {
            let f = sort_func(list);
            // SAFETY: as above
            lower_bound(unsafe { items(a, b) }, c, &|x, y| less(f, list, x, y, d == 0)) as isize
        }
        Op::Less => isize::from(less(sort_func(list), list, a, b, c == 0)),
        // `dynamic_cast<MenuItem*>(item)`
        _ => {
            if a != 0 && kind(a) == Kind::Menu {
                a
            } else {
                0
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_merge_sort_is_stable_and_total() {
        let mut v = vec![5, 3, 15, 1, 13, 4, 11];
        // by the last digit only: 15 after 5, 13 after 3, 11 after 1
        merge_sort(&mut v, &|a, b| a % 10 < b % 10);
        assert_eq!(v, vec![1, 11, 3, 13, 4, 5, 15]);
        // an inconsistent order does not panic
        let mut w: Vec<isize> = (0..50).collect();
        merge_sort(&mut w, &|_, _| true);
        assert_eq!(w.len(), 50);
    }

    #[test]
    fn lower_bound_is_the_first_not_before() {
        let v = vec![1, 3, 3, 5];
        assert_eq!(lower_bound(&v, 3, &|a, b| a < b), 1);
        assert_eq!(lower_bound(&v, 4, &|a, b| a < b), 3);
        assert_eq!(lower_bound(&v, 9, &|a, b| a < b), 4);
        assert_eq!(lower_bound(&[], 9, &|a, b| a < b), 0);
    }

    #[test]
    fn the_adapter_order_puts_the_default_first() {
        assert_eq!(adapter_order(5, 5), Some(0));
        assert_eq!(adapter_order(0, 5), Some(-1));
        assert_eq!(adapter_order(5, 0), Some(1));
        assert_eq!(adapter_order(5, 6), None);
    }
}
