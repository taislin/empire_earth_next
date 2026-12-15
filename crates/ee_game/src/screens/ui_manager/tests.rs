use super::legacy::*;
use super::*;

/// Every op with its arguments, recorded words and an answer from a closure.
struct Log<F: FnMut(u32, i64, i64) -> i64> {
    ops: Vec<(u32, i64, i64, Vec<u32>)>,
    answer: F,
}

impl<F: FnMut(u32, i64, i64) -> i64> UiHost for Log<F> {
    fn op(&mut self, op: u32, a: i64, b: i64, _c: i64) -> i64 {
        self.record(op, a, b, Vec::new())
    }
}

impl<F: FnMut(u32, i64, i64) -> i64> RecordHost for Log<F> {
    fn record(&mut self, op: u32, a: i64, b: i64, words: Vec<u32>) -> i64 {
        self.ops.push((op, a, b, words));
        (self.answer)(op, a, b)
    }
}

#[test]
fn startup_only_loads_database_forms_and_music() {
    let mut h = Log { ops: Vec::new(), answer: |_, _, _| 0 };
    construct(&mut h);
    let actual: Vec<_> = h.ops.iter().map(|op| op.0).collect();
    assert_eq!(actual, [EE_SCREENS_UM_OP_LOAD_DATABASE, EE_SCREENS_UM_OP_FORMS, EE_SCREENS_UM_OP_MUSIC]);
    assert!(!crate::iced_ui::creates_toolkit_form(EE_SCREENS_UM_FORM_LOBBY as u32));
    assert!(!crate::iced_ui::creates_toolkit_form(crate::iced_ui::FORM_SETTINGS));
}

/// The original constructor added 13 settings controls, moved three lobby ranges and added 33 engine controls; the engine
/// combo's open list is at most eight lines.
#[test]
fn historical_port_controls() {
    let mut h = Log { ops: Vec::new(), answer: |op, _, _| if op == EE_SCREENS_UM_OP_ENGINE_COUNT { 12 } else { 0 } };
    add_port_controls(&mut h);
    let adds: Vec<_> = h.ops.iter().filter(|o| o.0 == EE_SCREENS_UM_OP_ADD_LIKE).collect();
    assert_eq!(adds.len(), 13 + 33);
    assert_eq!(h.ops.iter().filter(|o| o.0 == EE_SCREENS_UM_OP_MOVE).count(), 3);
    let combo = &adds[14].3;
    let top = f32::from_bits(combo[6]);
    assert_eq!(f32::from_bits(combo[7]), top + 0.025 + 8.0 * 0.034);
}

/// F9 posts the screenshot and skips the base update.
#[test]
fn keyboard_f9_posts_the_screenshot() {
    let mut h = Log {
        ops: Vec::new(),
        answer: move |op, a, _| match op {
            EE_SCREENS_UM_OP_KEY_PRESSED => (a == EE_SCREENS_UM_KEY_F9) as i64,
            EE_SCREENS_UM_OP_KEYS_FREE => 1,
            _ => 7,
        },
    };
    assert_eq!(update_keyboard(&mut h), 0);
    let ops: Vec<u32> = h.ops.iter().map(|o| o.0).collect();
    assert_eq!(ops, [EE_SCREENS_UM_OP_KEYS_FREE, EE_SCREENS_UM_OP_KEY_PRESSED, EE_SCREENS_UM_OP_POST_F9]);
}

/// The mouse: the base update alone, its result.
#[test]
fn mouse_only_updates() {
    let mut h = Log { ops: Vec::new(), answer: |op, _, _| if op == EE_SCREENS_UM_OP_BASE_MOUSE { 5 } else { 0 } };
    assert_eq!(update_mouse(&mut h), 5);
    let ops: Vec<u32> = h.ops.iter().map(|o| o.0).collect();
    assert_eq!(ops, [EE_SCREENS_UM_OP_BASE_MOUSE]);
}

const GOLDEN: &str = include_str!("../golden_ui_manager.txt");

/// One golden call's recorded host ops: `(op, a, b, answer, the record's words)`.
struct Replay {
    ops: Vec<(u32, i64, i64, i64, Vec<u32>)>,
    at: usize,
    line: usize,
}

impl UiHost for Replay {
    fn op(&mut self, op: u32, a: i64, b: i64, _c: i64) -> i64 {
        self.record(op, a, b, Vec::new())
    }
}

impl EditorHost for Replay {
    fn set_player(&mut self, p: EditorPlayer) {
        let flags = u32::from_le_bytes([p.is_local as u8, p.is_ready as u8, p.name as u8, 0]);
        self.record(EE_SCREENS_UM_OP_SET_PLAYER, 0, 0, vec![p.slot, p.color, p.kind, p.starting_citizens, flags]);
    }
}

impl RecordHost for Replay {
    fn record(&mut self, op: u32, a: i64, b: i64, words: Vec<u32>) -> i64 {
        let (line, at) = (self.line, self.at);
        let want = self.ops.get(at).unwrap_or_else(|| panic!("line {line}: extra op {op}"));
        assert_eq!((op, a, b), (want.0, want.1, want.2), "line {line}: op {at}");
        assert_eq!(words, want.4, "line {line}: op {at}'s record");
        self.at += 1;
        let result = want.3;
        if op == EE_SCREENS_UM_OP_LOAD_DATABASE {
            // Retain coverage of the historical table edits without installing them at startup.
            add_port_controls(self);
        }
        result
    }
}

/// The original constructor, `StartScenarioEditor`, `UpdateKeyboard` and `UpdateMouse` over random fake worlds
/// (`build/sc26/um`, seed 1): the same ops with the same arguments and records, in order, and the same results. The
/// movie's ops were taken out of the recorded keyboard and mouse updates when movies left the game (2026-11-17: the
/// Escape, Return and Space tests and the playing movie's test, stop and wait; the mouse presses): what is left is
/// what the original does when no movie plays.
#[test]
fn golden_ui_manager() {
    let mut count = 0;
    for (n, line) in GOLDEN.lines().enumerate() {
        let (body, result) = line.rsplit_once('=').unwrap();
        let mut parts = body.split('|');
        let kind = parts.next().unwrap();
        if kind == "K" {
            // The original constructor registered event factories before loading the database
            // and attached the save activation event last. Both now live outside the constructor.
            assert_eq!(parts.next(), Some("1 0 0 0"));
            assert_eq!(parts.next_back(), Some("8 0 0 0"));
        }
        let ops = parts
            .map(|p| {
                let mut w = p.split(' ');
                let mut num = || w.next().unwrap().parse::<i64>().unwrap();
                let (op, a, b, r) = (num() as u32, num(), num(), num());
                let words = w.map(|x| u32::from_str_radix(x, 16).unwrap()).collect();
                (op, a, b, r, words)
            })
            .collect();
        let mut h = Replay { ops, at: 0, line: n + 1 };
        let r = match kind {
            "K" => {
                construct(&mut h);
                0
            }
            "S" => {
                start_scenario_editor(&mut h);
                0
            }
            "Y" => update_keyboard(&mut h),
            _ => update_mouse(&mut h),
        };
        assert_eq!(h.at, h.ops.len(), "line {}: ops left", n + 1);
        assert_eq!(r, result.parse::<i64>().unwrap(), "line {}: result", n + 1);
        count += 1;
    }
    assert_eq!(count, 600);
}
