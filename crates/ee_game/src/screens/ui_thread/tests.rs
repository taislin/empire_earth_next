use super::*;

/// The host's recorded ops of one golden line: each `(op, a, b, c)` must come in order, answered with its result.
struct Replay {
    ops: Vec<[i64; 5]>,
    at: usize,
    line: usize,
    chat_key: Option<i64>,
}

impl UiHost for Replay {
    fn take_chat(&mut self, key: usize) -> Option<ChatLogEntry> {
        // Delivery now owns one line. Recover its type (49) and verify the
        // matching delete (51). Keep lock, display, unlock and log in order.
        let key = key as i64;
        assert!(self.chat_key.replace(key).is_none());
        if self.at == self.ops.len() {
            return None;
        }
        let [op, entry, b, c, kind] = self.ops.remove(self.at + 3);
        assert_eq!([op, entry, b, c], [49, key, 0, 0], "line {}", self.line);
        assert_eq!(self.ops.pop(), Some([51, key, 0, 0, 0]), "line {}", self.line);
        Some(ChatLogEntry { kind: kind.try_into().unwrap(), ..Default::default() })
    }

    fn show_chat(&mut self, _: &ChatLogEntry) {
        self.op(48, self.chat_key.unwrap(), 0, 0);
    }

    fn log_chat(&mut self, _: ChatLogEntry) {
        self.op(50, self.chat_key.unwrap(), 0, 0);
    }

    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        let want = self.ops.get(self.at).copied().unwrap_or_else(|| panic!("line {}: extra op {op}", self.line));
        assert_eq!([op as i64, a, b, c], want[..4], "line {}: op {}", self.line, self.at);
        self.at += 1;
        want[4]
    }
}

fn ops(fields: &[&str]) -> Vec<[i64; 5]> {
    fields
        .iter()
        .map(|f| {
            let v: Vec<i64> = f.split(' ').map(|x| x.parse().unwrap()).collect();
            [v[0], v[1], v[2], v[3], v[4]]
        })
        .collect()
}

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

const GOLDEN: &str = include_str!("../golden_ui_thread.txt");

/// 0x407's recorded compares of the current form with the lobby's, the single player load screen's and the scenario
/// intro's forms (`CURRENT_FORM`, then `FORM_BY_ID` of each until one matched) as the switch asks them now: each form
/// by its id (`CURRENT_FORM_IS`, answered with the recorded comparison), the scenario intro being a screen of the
/// screen stack, no form.
fn current_form_compares(recorded: Vec<[i64; 5]>) -> Vec<[i64; 5]> {
    let mut current = None;
    recorded
        .into_iter()
        .filter_map(|o| match o {
            [op, ..] if op == EE_SCREENS_UI_OP_CURRENT_FORM as i64 && current.is_none() => {
                current = Some(o[4]);
                None
            }
            [op, id, _, _, form] if op == EE_SCREENS_UI_OP_FORM_BY_ID as i64 && matches!(id, 26 | 13 | 19) => {
                Some([EE_SCREENS_UI_OP_CURRENT_FORM_IS as i64, id, 0, 0, (current == Some(form)) as i64])
            }
            o => Some(o),
        })
        .collect()
}

/// The recorded ops on the loading screen's form (`FORM_BY_ID 23`, then the op on the form it answered: 0x407's swap or
/// push, 0x443's visible test and bar value, 0x40a's compare with the current form and bar value) as the switch asks
/// them now: by the form's id (`SWAP_ID`, `PUSH_ID`, `VISIBLE_ID`, `STATUS_VALUE_ID`, `CURRENT_FORM_IS`), answered as
/// recorded; the loading screen is a screen of the screen stack, no form.
fn splash_by_id(recorded: Vec<[i64; 5]>) -> Vec<[i64; 5]> {
    const SPLASH: i64 = 23;
    let by_id = |op: i64| match op as u32 {
        EE_SCREENS_UI_OP_SWAP => Some(EE_SCREENS_UI_OP_SWAP_ID),
        EE_SCREENS_UI_OP_PUSH => Some(EE_SCREENS_UI_OP_PUSH_ID),
        EE_SCREENS_UI_OP_VISIBLE => Some(EE_SCREENS_UI_OP_VISIBLE_ID),
        EE_SCREENS_UI_OP_STATUS_VALUE => Some(EE_SCREENS_UI_OP_STATUS_VALUE_ID),
        _ => None,
    };
    let is_splash = |o: &[i64; 5]| o[0] == EE_SCREENS_UI_OP_FORM_BY_ID as i64 && o[1] == SPLASH;
    let mut out: Vec<[i64; 5]> = Vec::new();
    let mut splash = None;
    for o in recorded {
        if is_splash(&o) {
            // 0x40a: the current form compared with the loading screen's
            if let Some(&[op, .., current]) = out.last() {
                if op == EE_SCREENS_UI_OP_CURRENT_FORM as i64 {
                    out.pop();
                    out.push([EE_SCREENS_UI_OP_CURRENT_FORM_IS as i64, SPLASH, 0, 0, (current == o[4]) as i64]);
                    continue;
                }
            }
            splash = Some(o[4]);
            continue;
        }
        match (splash.take(), by_id(o[0])) {
            (Some(form), Some(op)) if o[1] == form => out.push([op as i64, SPLASH, o[2], o[3], o[4]]),
            (Some(form), _) => panic!("the loading screen's form {form} not used by {o:?}"),
            (None, _) => out.push(o),
        }
    }
    out
}

/// `build/sc22/ui/driver.cpp 1 3000 golden`: per message and per window event (one sequence: the statics carry
/// over), the new host's ops and answers; the driver checked them against the original's calls. The play-movie
/// (0x41c) and movie-done (0x41d) messages' ops were taken out when movies left the game (2026-11-17): nothing
/// posts them, and the thread ignores them.
#[test]
fn golden_ui_thread() {
    let st = EventState::new();
    let (mut messages, mut events) = (0, 0);
    for (k, line) in GOLDEN.lines().enumerate() {
        let mut parts = line.split('|');
        let head: Vec<&str> = parts.next().unwrap().split(' ').collect();
        let rest: Vec<&str> = parts.collect();
        let event = head[0] == "E";
        let mut recorded = ops(&rest);
        if event {
            // IME display and commit now go directly to iced. Keep replaying the shortcut decisions.
            recorded.retain(|op| !(21..=24).contains(&op[0]));
        }
        if !event && head[1] == "1031" {
            recorded = current_form_compares(recorded);
        }
        if !event && matches!(head[1], "1031" | "1034" | "1090" | "1091") {
            recorded = splash_by_id(recorded);
        }
        let mut h = Replay { ops: recorded, at: 0, line: k + 1, chat_key: None };
        if !event {
            handle_message(&mut h, head[1].parse().unwrap(), head[2].parse().unwrap(), head[3].parse().unwrap());
            if head[1] == "1048" {
                assert_eq!(h.chat_key, Some(head[2].parse().unwrap()));
            }
            messages += 1;
        } else {
            let mut text = unhex(head[5]);
            let n = text.len();
            text.push(0);
            let ev =
                WindowEvent { kind: head[1].parse().unwrap(), virtual_key: head[2].parse().unwrap(), text: &text[..n] };
            handle_event(&mut h, &st, &ev, plat_utf8_length);
            events += 1;
        }
        assert_eq!(h.at, h.ops.len(), "line {}: ops missing", k + 1);
    }
    assert!(messages >= 2000 && events >= 2000);
}

/// Every message the switch handles is in the golden with at least one op.
#[test]
fn golden_reaches_every_message() {
    let mut seen = std::collections::BTreeSet::new();
    for line in GOLDEN.lines().filter(|l| l.starts_with("M ") && l.contains('|')) {
        seen.insert(line.split(' ').nth(1).unwrap().parse::<u32>().unwrap());
    }
    for m in [
        0x12, 0x401, 0x402, 0x403, 0x404, 0x407, 0x408, 0x40a, 0x40b, 0x40c, 0x40d, 0x40e, 0x40f, 0x410, 0x411, 0x412,
        0x413, 0x414, 0x415, 0x416, 0x417, 0x418, 0x419, 0x41b, 0x41e, 0x41f, 0x420, 0x421, 0x422, 0x424, 0x426, 0x427,
        0x428, 0x429, 0x430, 0x431, 0x432, 0x435, 0x436, 0x437, 0x438, 0x439, 0x440, 0x441, 0x442, 0x443,
    ] {
        assert!(seen.contains(&m), "message {m:#x} never in the golden");
    }
}

/// Every op and answer in order; answers from the queue, then 0.
#[derive(Default)]
struct Log(Vec<(u32, i64, i64, i64)>, Vec<i64>);

impl UiHost for Log {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        self.0.push((op, a, b, c));
        if self.1.is_empty() {
            0
        } else {
            self.1.remove(0)
        }
    }
}

#[test]
fn lag_status_falls_through_to_the_splash_bar_and_the_queue() {
    // LAG, LOCK, VISIBLE_ID (1), STATUS_VALUE_ID, UNLOCK, QUEUE_DONE (the loading screen by its id)
    let mut h = Log(Vec::new(), vec![0, 0, 1]);
    handle_message(&mut h, 0x442, 0x1_0003, 0x1_0000_0000);
    // (unsigned short) player, (unsigned long) lagging > 0: the high bits are dropped
    assert_eq!(h.0[0], (EE_SCREENS_UI_OP_LAG, 3, 0, 0));
    assert_eq!(h.0[2], (EE_SCREENS_UI_OP_VISIBLE_ID, 23, 0, 0));
    assert_eq!(h.0[3], (EE_SCREENS_UI_OP_STATUS_VALUE_ID, 23, 0x1_0017, 0x1_0000_0000));
    assert_eq!(h.0.last().unwrap().0, EE_SCREENS_UI_OP_QUEUE_DONE);
}

#[test]
fn a_model_backed_screens_request_runs_as_the_form_messages_did() {
    // as 0x414 and 0x40d: paused and under the UI's and the read locks; the message carries nothing (the request waits
    // on the screen stack's queue)
    let mut h = Log::default();
    handle_message(&mut h, EE_SCREENS_UI_MSG_SCREEN_REQUEST, 0, 0);
    let ops: Vec<(u32, i64)> = h.0.iter().map(|&(op, a, _, _)| (op, a)).collect();
    assert_eq!(
        ops,
        [
            (EE_SCREENS_UI_OP_PAUSE, 0),
            (EE_SCREENS_UI_OP_LOCK, 0),
            (EE_SCREENS_UI_OP_LOCK, 1),
            (EE_SCREENS_UI_OP_SCREEN_REQUEST, 0),
            (EE_SCREENS_UI_OP_UNLOCK, 1),
            (EE_SCREENS_UI_OP_UNLOCK, 0),
            (EE_SCREENS_UI_OP_RESUME, 0),
        ]
    );
}

#[test]
fn unknown_messages_do_nothing() {
    for m in [0, 0x400, 0x405, 0x423, 0x444] {
        let mut h = Log::default();
        handle_message(&mut h, m, 1, 2);
        assert!(h.0.is_empty(), "{m:#x}");
    }
}

#[test]
fn control_without_alt_swallows_typed_text() {
    let st = EventState::new();
    let text = b"ab\0";
    let ev = |kind, vk| WindowEvent { kind, virtual_key: vk, text: &text[..2] };
    let keys = |h: &Log| h.0.iter().filter(|o| o.0 == EE_SCREENS_UI_EV_TRANSLATED_KEY).count();
    handle_event(&mut Log::default(), &st, &ev(SCREENS_UI_EVENT_KEY_DOWN, 0xa2), plat_utf8_length);
    let mut h = Log::default();
    handle_event(&mut h, &st, &ev(SCREENS_UI_EVENT_TEXT, 0), plat_utf8_length);
    assert_eq!(keys(&h), 0);
    // AltGr (Control + right Alt) types
    handle_event(&mut Log::default(), &st, &ev(SCREENS_UI_EVENT_KEY_DOWN, 0xa5), plat_utf8_length);
    let mut h = Log::default();
    handle_event(&mut h, &st, &ev(SCREENS_UI_EVENT_TEXT, 0), plat_utf8_length);
    assert_eq!(keys(&h), 2);
    // the volumes are read once, at the first event
    let mut h = Log::default();
    handle_event(&mut h, &st, &ev(SCREENS_UI_EVENT_KEY_UP, 0x11), plat_utf8_length);
    assert!(!h.0.iter().any(|o| o.0 == EE_SCREENS_UI_EV_MASTER_VOLUME));
}

#[test]
fn ime_commit_is_not_replayed_as_shortcuts_and_following_typing_still_works() {
    let state = EventState::new();
    state.started.store(true, Relaxed);
    // Each event sees a hidden lobby. Preedit and commit also see a live UI and manager.
    let mut log = Log(Vec::new(), vec![0, 1, 1, 0, 1, 1, 0]);
    let event = |kind, text| WindowEvent { kind, virtual_key: 0, text };
    handle_event(&mut log, &state, &event(SCREENS_UI_EVENT_TEXT_EDITING, b"a"), plat_utf8_length);
    assert!(state.composing.load(Relaxed));
    handle_event(&mut log, &state, &event(SCREENS_UI_EVENT_TEXT, "あ".as_bytes()), plat_utf8_length);
    assert!(!state.composing.load(Relaxed));
    assert!(!log.0.iter().any(|op| op.0 == EE_SCREENS_UI_EV_TRANSLATED_KEY));
    handle_event(&mut log, &state, &event(SCREENS_UI_EVENT_TEXT, "é".as_bytes()), plat_utf8_length);
    assert_eq!(log.0.iter().filter(|op| op.0 == EE_SCREENS_UI_EV_TRANSLATED_KEY).count(), 1);
    assert_eq!(plat_utf8_length(&[0xe2, 0x82]), 1);
    assert_eq!(plat_utf8_length(&[]), 0);
}
