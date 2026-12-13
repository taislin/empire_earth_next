//! The icon bar against the real C++: a scratch driver (`build/sc27/ib`) ran the unmodified `EEUICUnitIconBar.cpp`
//! (cut from e80deffc) and the new one (forwarders and host over this module) over one fake world per case (a
//! selection of 0-44 units, some with cargo, of every family, with queued goals, hit points out of range and maximums
//! of 0; bars 24 wide (no icon width) and narrower; the mouse on and past the edges; Ctrl and Shift), each case a
//! random sequence of `Update`, `CopyData`, `DrawPolygons`, the clicks and `MouseMove` ending in `CopyData`,
//! `DrawPolygons` and the destructor, comparing every effect (draws with their rectangles' bits, messages, sounds,
//! acquires and releases, the button reference counts). `golden_icon_bar.txt` is the new side's host log: per case
//! the bar's size, per call its host ops (`op a b answer|floats in|floats out|ids`, units and buttons as stable
//! handles) and its result.

use super::*;

const GOLDEN: &str = include_str!("../golden_icon_bar.txt");

#[derive(Default)]
struct Op {
    op: u32,
    a: i64,
    b: i64,
    ret: i64,
    before: Vec<u32>,
    after: Vec<u32>,
    list: Vec<i32>,
}

struct Replay<'a> {
    ops: std::slice::Iter<'a, Op>,
    case: String,
}

impl IconBarHost for Replay<'_> {
    fn select_these(&mut self, ids: &[i32]) {
        let want = self.ops.next().expect("unexpected unit selection");
        assert_eq!((want.op, want.a, want.b), (EE_SCREENS_IB_OP_SELECT_THESE, 0, ids.len() as i64), "{}", self.case);
        assert_eq!(ids, want.list.as_slice(), "{}: the ids", self.case);
        assert!(want.before.is_empty());
    }

    fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
        let want = self.ops.next().unwrap_or_else(|| panic!("{}: an extra op {op} {a} {b}", self.case));
        assert_eq!((op, a, b), (want.op, want.a, want.b), "{}", self.case);
        let bits: Vec<u32> = f.iter().map(|x| x.to_bits()).collect();
        assert_eq!(bits, want.before, "{}: op {op}'s floats", self.case);
        for (x, &w) in f.iter_mut().zip(&want.after) {
            *x = f32::from_bits(w);
        }
        want.ret
    }
}

fn hex_list(s: &str) -> Vec<u32> {
    s.split(' ').filter(|x| !x.is_empty()).map(|x| u32::from_str_radix(x, 16).unwrap()).collect()
}

fn parse_op(line: &str) -> Op {
    let parts: Vec<&str> = line.split('|').collect();
    let v: Vec<i64> = parts[0].split(' ').map(|x| x.parse().unwrap()).collect();
    Op {
        op: v[0] as u32,
        a: v[1],
        b: v[2],
        ret: v[3],
        before: hex_list(parts[1]),
        after: hex_list(parts[2]),
        list: parts[3].split(' ').filter(|x| !x.is_empty()).map(|x| x.parse().unwrap()).collect(),
    }
}

#[test]
fn replays_the_golden() {
    let mut bar: Option<IconBar> = None;
    let mut case = String::new();
    let mut kind = ' ';
    let mut ops: Vec<Op> = Vec::new();
    let (mut cases, mut calls) = (0, 0);
    let mut kinds = [0u32; 6];
    for line in GOLDEN.lines() {
        if let Some(rest) = line.strip_prefix("case ") {
            let v: Vec<&str> = rest.split(' ').collect();
            let (w, h) = (
                f32::from_bits(u32::from_str_radix(v[1], 16).unwrap()),
                f32::from_bits(u32::from_str_radix(v[2], 16).unwrap()),
            );
            bar = Some(IconBar::new(w, h));
            case = line.to_string();
            cases += 1;
        } else if let Some(k) = line.strip_prefix("> ") {
            kind = k.chars().next().unwrap();
            ops.clear();
        } else if let Some(r) = line.strip_prefix("= ") {
            let want: i64 = r.parse().unwrap();
            let b = bar.as_mut().unwrap();
            let mut h = Replay { ops: ops.iter(), case: format!("{case} {kind}") };
            let got = match kind {
                'U' => {
                    b.update(&mut h);
                    0
                }
                'C' => b.copy_data(&mut h),
                'D' => b.draw(&mut h),
                'L' => b.mouse_l_up(&mut h),
                'R' => b.mouse_r_up(&mut h),
                'M' => b.mouse_move(&mut h),
                'F' => {
                    b.release(&mut h);
                    0
                }
                _ => panic!("{kind}"),
            };
            assert!(h.ops.next().is_none(), "{case} {kind}: ops left");
            assert_eq!(got, want, "{case} {kind}");
            kinds["UCDLRM".find(kind).unwrap_or(5)] += 1;
            calls += 1;
        } else {
            ops.push(parse_op(line));
        }
    }
    assert!(cases >= 400, "{cases}");
    assert!(kinds.iter().all(|&k| k > 100), "{kinds:?}");
    assert!(calls > 3000, "{calls}");
}

#[test]
fn the_float_conversion_is_the_x86_one() {
    assert_eq!(cvtt(f32::NAN), i32::MIN);
    assert_eq!(cvtt(3.9), 3);
    assert_eq!(cvtt(-3.9), -3);
    assert_eq!(cvtt(3e9), i32::MIN);
}

#[test]
fn an_icon_is_a_twenty_fifth_of_the_bar_less_24() {
    let bar = IconBar::new(524.0, 40.0);
    assert_eq!(bar.icon, Rect { left: 0.0, top: 0.0, right: 500.0 * 0.04, bottom: 40.0 });
}

/// The air base's scramble asks each family's own queue (the golden reaches the atomic bomber's rarely).
#[test]
fn an_air_base_asks_the_family_s_queue() {
    struct Base(i64, Vec<(u32, i64, i64)>);
    impl IconBarHost for Base {
        fn select_these(&mut self, _ids: &[i32]) {
            panic!("unexpected unit selection");
        }
        fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
            self.1.push((op, a, b));
            match op {
                EE_SCREENS_IB_OP_CONTAINS | EE_SCREENS_IB_OP_GROUP_COUNT | EE_SCREENS_IB_OP_NO_GOALS => 1,
                EE_SCREENS_IB_OP_GROUP_UNIT => 10,
                EE_SCREENS_IB_OP_CARGO_COUNT => 3,
                EE_SCREENS_IB_OP_CARGO => 20,
                EE_SCREENS_IB_OP_CLASS if a == 10 => EE_SCREENS_IB_CLASS_AIR_BASE,
                EE_SCREENS_IB_OP_CLASS => self.0 << 8,
                EE_SCREENS_IB_OP_RECT => {
                    f.copy_from_slice(&[0.0, 0.0, 500.0, 40.0]);
                    0
                }
                _ => 0,
            }
        }
    }
    for (family, queue) in [(5, 1), (0x39, 1), (0x14, 2), (0x2a, 3)] {
        let mut bar = IconBar::new(500.0, 40.0);
        bar.buttons = vec![1, 2, 3];
        bar.selection.show_cargo = true;
        bar.spacing = 1.0;
        let mut h = Base(family, Vec::new());
        bar.mouse_l_up(&mut h);
        assert!(h.1.contains(&(EE_SCREENS_IB_OP_QUEUED_GOAL, 10, queue)), "{family}");
        assert!(h.1.iter().any(|o| o.0 == EE_SCREENS_IB_OP_SCRAMBLE), "{family}");
    }
}

#[test]
fn hud_click_uses_the_captured_slot_and_modifiers() {
    let mut bar = IconBar::new(500.0, 40.0);
    bar.buttons = vec![1, 2, 3];
    let click = UnitIconClick { slot: 1, ctrl: false, shift: false, right_button: false };
    let op = |op, a, b, ret| Op { op, a, b, ret, ..Op::default() };
    let run = |bar: &mut IconBar, click: UnitIconClick, expected: Vec<Op>| {
        let mut h = Replay { ops: expected.iter(), case: format!("{click:?}") };
        bar.selection.hud_click(&mut h, bar.buttons.len(), click);
        assert!(h.ops.next().is_none(), "missing op for {click:?}");
    };
    let count = || op(EE_SCREENS_IB_OP_GROUP_COUNT, 0, 0, 3);
    let unit = |i| op(EE_SCREENS_IB_OP_GROUP_UNIT, i, 0, 10 + i);
    let id = |u| op(EE_SCREENS_IB_OP_UNIT_ID, u, 0, 100 + u);
    let ty = |u| op(EE_SCREENS_IB_OP_UNIT_TYPE, u, 0, i64::from(u >= 11));
    let sound = |s| op(EE_SCREENS_IB_OP_SOUND, s, 0, 0);

    run(
        &mut bar,
        click,
        vec![count(), unit(0), unit(1), unit(0), id(11), sound(SOUND_DOWN), op(EE_SCREENS_IB_OP_SELECT, 111, 0, 0)],
    );
    run(
        &mut bar,
        UnitIconClick { right_button: true, ..click },
        vec![count(), unit(0), unit(1), id(11), op(EE_SCREENS_IB_OP_REMOVE, 111, 0, 0), sound(SOUND_DOWN)],
    );
    // Ctrl takes priority over Shift and selects the two units of the clicked type.
    run(
        &mut bar,
        UnitIconClick { ctrl: true, shift: true, ..click },
        vec![
            count(),
            unit(0),
            unit(1),
            unit(0),
            ty(11),
            count(),
            unit(0),
            unit(0),
            ty(10),
            count(),
            unit(0),
            unit(1),
            ty(11),
            id(11),
            count(),
            unit(0),
            unit(2),
            ty(12),
            id(12),
            sound(SOUND_DOWN),
            Op { list: vec![111, 112], ..op(EE_SCREENS_IB_OP_SELECT_THESE, 0, 2, 0) },
        ],
    );
    run(
        &mut bar,
        UnitIconClick { shift: true, ..click },
        vec![count(), unit(0), unit(1), unit(0), id(11), sound(SOUND_UP), op(EE_SCREENS_IB_OP_DIRTY, 0, 0, 0)],
    );
    assert_eq!(bar.selection.select_ids, [111]);
    assert_eq!(bar.selection.select_icons, [1]);

    let expected = [Op { op: EE_SCREENS_IB_OP_SELECT_THESE, b: 1, list: vec![111], ..Op::default() }];
    let mut h = Replay { ops: expected.iter(), case: "release Shift".to_owned() };
    bar.selection.finish(&mut h);
    bar.selection.finish(&mut h);
    assert!(h.ops.next().is_none());
    assert_eq!(bar.selection, IconSelection::default());

    bar.selection.show_cargo = true;
    run(
        &mut bar,
        UnitIconClick { right_button: true, ..click },
        vec![
            count(),
            unit(0),
            op(EE_SCREENS_IB_OP_CARGO_COUNT, 10, 0, 3),
            op(EE_SCREENS_IB_OP_CARGO, 10, 1, 21),
            unit(0),
            op(EE_SCREENS_IB_OP_CLASS, 10, 0, EE_SCREENS_IB_CLASS_TRANSPORT),
            id(10),
            id(21),
            op(EE_SCREENS_IB_OP_UNLOAD, 110, 121, 0),
            sound(SOUND_DOWN),
        ],
    );
    bar.buttons.truncate(1);
    run(&mut bar, click, vec![]);
    run(&mut bar, UnitIconClick { slot: usize::MAX, ..click }, vec![]);
}

#[test]
fn fresh_cargo_snapshot_resolves_only_the_visible_buttons() {
    struct Cargo(usize);
    impl IconBarHost for Cargo {
        fn select_these(&mut self, _ids: &[i32]) {
            panic!("unexpected unit selection");
        }
        fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
            match op {
                EE_SCREENS_IB_OP_GROUP_COUNT | EE_SCREENS_IB_OP_GROUP_UNIT => 1,
                EE_SCREENS_IB_OP_CARGO_COUNT => self.0 as i64,
                EE_SCREENS_IB_OP_CARGO => b + 10,
                EE_SCREENS_IB_OP_BUTTON => a + 100,
                EE_SCREENS_IB_OP_HIT_POINTS => 3,
                EE_SCREENS_IB_OP_MAX_HIT_POINTS => 4,
                EE_SCREENS_IB_OP_RECT => {
                    f[2] = 524.0;
                    0
                }
                EE_SCREENS_IB_OP_DIRTY => 0,
                _ => panic!("unexpected op {op}"),
            }
        }
    }
    let mut bar = IconBar::new(524.0, 40.0);
    bar.update(&mut Cargo(42));
    let first = bar.snapshot(|b| b as i32 - 100);
    assert_eq!(bar.buttons.len(), 42);
    assert!(bar.selection.show_cargo);
    assert_eq!(first.slots.len(), 35);
    assert_eq!((first.icon_w, first.icon_h), (20.0, 40.0));
    assert_eq!(first.slots[34].button_id, 44);
    assert_eq!(first.slots[0].health, 0.75);
    bar.update(&mut Cargo(0));
    let next = bar.snapshot(|b| b as i32 - 100);
    assert!(!bar.selection.show_cargo);
    assert_eq!(next.slots.len(), 1);
    assert_eq!(next.slots[0].button_id, 1);
}
