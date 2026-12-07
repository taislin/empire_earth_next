//! The Rust TabBar and TabCtrl: their defaults, fields and copied attributes over a counting host, and the replay of
//! the original's golden (`golden_tabobj.txt`, printed by `tests/won/won_tabobj_test.cpp --print` over the original
//! TabCtrl.cpp and the container goldens' world) through the container golden's replay.

use std::cell::RefCell;
use std::ffi::c_void;

use super::*;
use crate::ctobj::tests::{env_of, fail, next_line, replay_host, replay_with, sequences_of, world_of, Ext};
use crate::ctobj::EeWonCtCall;

const GOLDEN: &str = include_str!("golden_tabobj.txt");

thread_local! {
    static PARTS: RefCell<(Vec<String>, isize, isize)> = const { RefCell::new((Vec::new(), 0, 0)) };
}

/// a host that makes the constructor's parts: the containers are components 5, 6, 7 in the order asked, the bar 9,
/// the layout point 10; the bar's Rust object is the one the test made
fn parts_host(c: *mut c_void, op: Op, a: isize, b: isize, _cc: isize, _d: isize) -> isize {
    PARTS.with(|p| {
        let mut p = p.borrow_mut();
        let r = match op {
            Op::TabNewContainer => {
                p.1 += 1;
                4 + p.1
            }
            Op::TabNewBar => 9,
            Op::TabNewPoint => 10,
            Op::TabBarOf => p.2,
            _ => 0,
        };
        if c as isize == 2 {
            let a = if op == Op::TabNewBar { (a != 0) as isize } else { a };
            p.0.push(format!("{op:?} {a} {b}"));
        }
        r
    })
}

/// R6 WON GUI round 35: `TabCtrl::TabCtrl`'s members are made and held by the Rust control, in the constructor's
/// order, and released in the destructor in the members' reverse order.
#[test]
fn the_control_makes_and_holds_its_parts() {
    let _w = crate::compmem::zeroed_world(16);
    let bar = TabBarRef::new(dangling(), Some(parts_host), 0, 0);
    PARTS.with(|p| *p.borrow_mut() = (Vec::new(), 0, bar.id()));
    let ct = crate::ctobj::ContainerRef::new(3 as *mut c_void, Some(parts_host), false);
    let t = TabCtrlRef::new(2 as *mut c_void, Some(parts_host), ct.id());
    t.make_parts();
    let log = PARTS.with(|p| std::mem::take(&mut p.borrow_mut().0));
    // made and held: the bottom bar's container (5), the top bar's container (6), the bottom bar (9, given the
    // control), the top bar (7); the layout point (10, the C++ member's) not held; then the bar's object asked
    assert_eq!(
        &log[..9],
        [
            "TabNewContainer 0 0",
            "ChildHold 5 0",
            "TabNewContainer 0 0",
            "ChildHold 6 0",
            "TabNewBar 1 0",
            "ChildHold 9 0",
            "TabNewContainer 0 0",
            "ChildHold 7 0",
            "TabNewPoint 0 0",
        ]
    );
    assert_eq!(log[9], "TabBarOf 9 0");
    {
        let s = t.st.borrow();
        assert_eq!((s.bottom_ct, s.top_ct, s.bottom_bar, s.top_bar, s.layout), (5, 6, 9, 7, 10));
        assert!(s.bar.as_ref().and_then(|w| w.upgrade()).is_some_and(|b| b.id() == bar.id()) && s.owns_parts);
    }
    // the constructor's statements ran on them (`init`): the layout point added
    assert!(log.contains(&"TabAddLayoutPoint 10 0".to_string()));
    *bar.ctrl.borrow_mut() = Some(Arc::downgrade(&t.0));
    t.destroy();
    let log = PARTS.with(|p| std::mem::take(&mut p.borrow_mut().0));
    assert_eq!(log, ["ChildRelease 6 0", "ChildRelease 5 0", "ChildRelease 7 0", "ChildRelease 9 0"]);
    assert!(bar.ctrl.borrow().is_none());
    // a control given its parts (`init`: the drivers) releases none
    let u = EeWonTabCtrl::new(2 as *mut c_void, Some(parts_host), ct.id());
    u.destroy();
    assert!(PARTS.with(|p| p.borrow().0.is_empty()));
    drop(t);
    drop(bar);
    ct.destroy();
    drop(ct);
}

thread_local! {
    static HELD: RefCell<Vec<(u32, isize)>> = const { RefCell::new(Vec::new()) };
}

fn counting_host(c: *mut c_void, op: Op, a: isize, _b: isize, _cc: isize, _d: isize) -> isize {
    // the control's own calls (component 2), not its container's (component 3)
    if c as isize == 2 && (op == Op::ChildHold || op == Op::ChildRelease) {
        HELD.with(|h| h.borrow_mut().push((op as u32, a)));
    }
    0
}

fn dangling() -> *mut c_void {
    std::ptr::dangling_mut::<c_void>()
}

#[test]
fn the_constructor_state_the_fields_and_copied_attributes() {
    let _w = crate::compmem::zeroed_world(16);
    let bar = TabBarRef::new(dangling(), Some(counting_host), 0, 0);
    let other_bar = TabBarRef::new(dangling(), Some(counting_host), 0, 0);
    let ct = crate::ctobj::ContainerRef::new(3 as *mut c_void, Some(counting_host), false);
    let t = EeWonTabCtrl::new(2 as *mut c_void, Some(counting_host), ct.id());
    let u = TabCtrlRef::new(dangling(), Some(counting_host), 0);
    t.st.borrow_mut().bar = Some(Arc::downgrade(&bar.0));
    u.st.borrow_mut().bar = Some(Arc::downgrade(&other_bar.0));
    type F = EeWonTabField;
    let f = |c: &EeWonTabCtrl, k: F| c.field(k as i32);
    assert_eq!(f(&t, F::CurTabId), -1);
    assert_eq!(f(&t, F::TabBarHeight), 0);
    assert_eq!(f(&t, F::TabOverlap), 4);
    assert_eq!(f(&t, F::TabBarOverlap), 1);
    assert_eq!(f(&t, F::BottomTabTopOffset), 3);
    assert_eq!(f(&t, F::BottomTabLeftOffset), 2);
    assert_eq!(f(&t, F::UserHasInteracted), 0);
    assert_eq!(t.st.borrow().pads, [5; 4]);
    for (k, v) in [(F::TabBarHeight, 22), (F::TabOverlap, 6), (F::TabBarOverlap, 2), (F::BottomTabTopOffset, 7)] {
        u.set_field(k as i32, v);
    }
    u.set_field(F::BottomTabLeftOffset as i32, 9);
    u.call(EeWonTabCall::SetArrowsOnLeft, 1, 0);
    u.call(EeWonTabCall::SetTabBarOnRight, 1, 0);
    u.st.borrow_mut().on_bottom = true;
    u.st.borrow_mut().pads = [1, 2, 3, 4];
    t.call(EeWonTabCall::CopyAttributes, u.id(), 0);
    assert_eq!(
        [F::TabBarHeight, F::TabOverlap, F::TabBarOverlap, F::BottomTabTopOffset, F::BottomTabLeftOffset]
            .map(|k| f(&t, k)),
        [22, 6, 2, 7, 9]
    );
    {
        let s = t.st.borrow();
        assert!(s.arrows_on_left && s.on_right && s.on_bottom);
        // the padding and the selection are not copied
        assert_eq!(s.pads, [5; 4]);
    }
    // a control copying itself
    t.copy_attributes(&t);
    assert_eq!(f(&t, F::TabBarHeight), 22);
    assert_eq!(t.tab_id_for_container(5), -1);
    t.st.borrow_mut().pages = vec![5, 0, 6];
    assert_eq!((t.tab_id_for_container(6), t.tab_id_for_container(0)), (2, 1));
    // the arrows: the old one released before the new one is held, nothing for the same one, the right one first
    t.set_tab_arrows(7, 8);
    t.set_tab_arrows(7, 9);
    t.destroy();
    let (hold, release) = (Op::ChildHold as u32, Op::ChildRelease as u32);
    assert_eq!(
        HELD.with(|h| h.borrow().clone()),
        vec![(hold, 7), (hold, 8), (release, 8), (hold, 9), (release, 9), (release, 7)]
    );
    assert!(bar.ctrl.borrow().is_none());
    drop(u);
    drop(bar);
    drop(other_bar);
    ct.destroy();
    drop(ct);
}

// ---- the golden's replay: component 1 the control over container 1, 2 its bottom bar over container 2

thread_local! {
    static TAB: RefCell<Option<TabCtrlRef>> = const { RefCell::new(None) };
    static BAR: RefCell<Option<TabBarRef>> = const { RefCell::new(None) };
}

fn tab_of() -> Option<TabCtrlRef> {
    TAB.with(|t| t.borrow().clone())
}

fn bar_of() -> Option<TabBarRef> {
    BAR.with(|t| t.borrow().clone())
}

fn ct_of(id: usize) -> isize {
    crate::ctobj::tests::ct_ptr(id)
}

/// The control's overrides of the container's calls (the C++ test's `TabOverride`).
fn side(ct: isize, call: EeWonCtCall, a: isize, b: isize, _c: isize) -> Option<isize> {
    type C = EeWonCtCall;
    if ct != 1 {
        return None;
    }
    let t = tab_of()?;
    let tc = match call {
        C::SizeChanged => EeWonTabCall::SizeChanged,
        C::DesiredSize => EeWonTabCall::DesiredSize,
        C::KeyDown => EeWonTabCall::KeyDown,
        C::AddedToParent => EeWonTabCall::AddedToParent,
        C::TabFocus => EeWonTabCall::TabFocus,
        _ => return None,
    };
    Some(t.call(tc, a, b))
}

fn read(_me: isize, op: Op, a: isize, b: isize, _c: isize, _d: isize) -> Option<isize> {
    Some(match op {
        Op::ChildRight => {
            let w = world_of(a);
            w.x.wrapping_add(w.w) as isize
        }
        Op::EventType => env_of(10) as isize,
        Op::EventControlId => env_of(12) as isize,
        Op::EventComponent => env_of(13) as isize,
        Op::TabTextIs => (a % 3 == b) as isize,
        _ => return None,
    })
}

fn line(me: isize, op: Op, a: isize, b: isize, _c: isize, _d: isize) -> Option<String> {
    match op {
        Op::FireEvent => {
            // SAFETY: the Rust fires an event code of the enum
            let e = EeWonGuiEvent::from_u32(a as u32).unwrap();
            Some(format!("op {} fire {} {b} @{me}", op as u32, crate::guihost::ee_won_gui_event_type(e)))
        }
        Op::ChildSetPosSize => {
            // SAFETY: the Rust passes its rectangle
            let q = unsafe { &*(b as *const EeWonRect4) };
            Some(format!("op {} {a} posrect {} {} {} {} @{me}", op as u32, q.x, q.y, q.w, q.h))
        }
        _ => None,
    }
}

fn check_result(r1: isize) {
    let want = format!("-> {r1} 0");
    let got = next_line();
    if got != want {
        fail(format!("golden {got:?}, rust {want:?}"));
    }
}

fn tab_call_of(n: i64) -> EeWonTabCall {
    assert!((1..=EeWonTabCall::SetField as i64).contains(&n), "tab call {n}");
    // SAFETY: a value of the enum's range (repr(u32), consecutive from 1)
    unsafe { std::mem::transmute::<u32, EeWonTabCall>(n as u32) }
}

fn word(w: &str, n: &[i64]) -> bool {
    match w {
        "tabctrl" => {
            let t = TabCtrlRef::new(dangling(), Some(replay_host), ct_of(1));
            TAB.with(|c| *c.borrow_mut() = Some(t));
        }
        "tabbar" => {
            let ctrl_id = tab_of().map_or(0, |t| t.id());
            let b = TabBarRef::new(2 as *mut c_void, Some(replay_host), ct_of(2), ctrl_id);
            BAR.with(|c| *c.borrow_mut() = Some(b));
        }
        "tabinit" => {
            let parts = EeWonTabParts {
                bar: bar_of().map_or(0, |b| b.id()),
                bottom_bar: 2,
                top_bar: 3,
                bottom_bar_container: 4,
                top_bar_container: 5,
                layout: 7,
            };
            tab_of().expect("a control").init(&parts);
        }
        "tab" => {
            let t = tab_of().expect("a control");
            let call = tab_call_of(n[0]);
            let r1 = if call == EeWonTabCall::DesiredSize {
                let (mut w, mut h) = (-1i32, -1i32);
                t.call(call, &mut w as *mut i32 as isize, &mut h as *mut i32 as isize);
                let want = format!("-> {w} {h}");
                let got = next_line();
                if got != want {
                    fail(format!("golden {got:?}, rust {want:?}"));
                }
                return true;
            } else {
                t.call(call, n[1] as isize, n[2] as isize)
            };
            check_result(r1);
        }
        "bar" => {
            let b = bar_of().expect("a bar");
            check_result(b.call(EeWonTabBarCall::HandleComponentEvent, n[1] as isize));
        }
        "free-tab" => {
            if let Some(t) = TAB.with(|c| c.borrow_mut().take()) {
                t.destroy();
            }
        }
        "free-bar" => {
            if let Some(b) = BAR.with(|c| c.borrow_mut().take()) {
                b.destroy();
            }
        }
        _ => return false,
    }
    true
}

fn cleanup() {
    let _ = TAB.with(|c| c.borrow_mut().take());
    let _ = BAR.with(|c| c.borrow_mut().take());
}

const EXT: Ext = Ext { side, read, line, word, cleanup };

#[test]
fn golden_sequences_replay() {
    let seqs = sequences_of(GOLDEN);
    assert!(seqs.len() >= 40, "{} sequences", seqs.len());
    for (name, lines) in &seqs {
        if let Some(f) = replay_with(lines, Some(EXT)) {
            panic!("{name}: {f}");
        }
    }
}

#[test]
fn golden_replay_fails_on_a_changed_scroll() {
    // the first bar scroll's x moved by one
    let seqs = sequences_of(GOLDEN);
    let pat = format!("op {} 2 ", Op::ChildSetPos as u32);
    let (name, lines) = seqs.iter().find(|(_, l)| l.iter().any(|x| x.starts_with(&pat))).expect("a bar scroll");
    let k = lines.iter().position(|x| x.starts_with(&pat)).unwrap();
    let mut changed = lines.clone();
    let rest = &changed[k][pat.len()..];
    let (x, tail) = rest.split_once(' ').unwrap();
    let moved = format!("{pat}{} {tail}", x.parse::<i64>().unwrap() + 1);
    changed[k] = Box::leak(moved.into_boxed_str());
    assert!(replay_with(&changed, Some(EXT)).is_some(), "{name} replayed with a moved bar");
    assert!(replay_with(lines, Some(EXT)).is_none());
}
