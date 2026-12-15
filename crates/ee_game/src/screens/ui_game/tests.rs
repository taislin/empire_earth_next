use super::*;

// Operation 55 records elapsed seconds as the original float bits in UI replays.
const UPDATE_CAMERA: u32 = 55;

// Operation 37 is the original driver's PostLoadGame record.
impl GameLoader for Replay {
    fn post_load(&mut self, skip_media: bool, clear_world: bool) {
        self.op(37, i64::from(skip_media), i64::from(clear_world), 0);
    }
}

impl<F: FnMut(u32, i64, i64, i64) -> i64> GameLoader for Log<F> {
    fn post_load(&mut self, skip_media: bool, clear_world: bool) {
        self.op(37, i64::from(skip_media), i64::from(clear_world), 0);
    }
}

// Operations 89 and 90 are the original edit and create calls in the UI replay.
impl CivilizationBuilder for Replay {
    fn edit_civilization(&mut self) {
        self.op(89, 0, 0, 0);
    }
    fn create_civilization(&mut self, civ: usize, reload: bool) {
        self.op(90, civ as i64, i64::from(reload), 0);
    }
}

fn posted([message, first, second]: [i64; 3]) -> EeTsPosted {
    EeTsPosted { message: message as u32, parameter1: first as _, parameter2: second as _ }
}

/// Every op and an answer from a closure.
struct Log<F: FnMut(u32, i64, i64, i64) -> i64> {
    ops: Vec<(u32, i64, i64)>,
    queue: std::collections::VecDeque<[i64; 3]>,
    answer: F,
}

impl<F: FnMut(u32, i64, i64, i64) -> i64> UiHost for Log<F> {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        self.ops.push((op, a, b));
        (self.answer)(op, a, b, c)
    }
}

impl<F: FnMut(u32, i64, i64, i64) -> i64> UiQueue for Log<F> {
    fn update_camera(&mut self, seconds: f32) {
        self.op(UPDATE_CAMERA, i64::from(seconds.to_bits()), 0, 0);
    }
    fn free_camera(&mut self) -> bool {
        self.op(EE_SCREENS_UG_OP_FREE_CAMERA, 0, 0, 0) != 0
    }
    fn update_interface(&mut self) {
        self.op(EE_SCREENS_UG_OP_UPDATE_INTERFACE, 0, 0, 0);
    }
    fn dispatch(&mut self, m: EeTsPosted) {
        self.op(EE_SCREENS_UG_OP_HANDLE, i64::from(m.message), m.parameter1 as i64, m.parameter2 as i64);
    }
    fn receive(&mut self) -> Option<EeTsPosted> {
        self.ops.push((EE_SCREENS_UG_OP_RECEIVE, 0, 0));
        self.queue.pop_front().map(posted)
    }
}

/// Two queued messages handled in order after the queue's unlock; the free camera moved by the elapsed seconds.
#[test]
fn run_handles_the_queue_then_quits() {
    let mut quitting = 0;
    let mut time = 1000;
    let mut h = Log {
        ops: Vec::new(),
        queue: [[0x401, 7, 8], [0x402, 9, 10]].into(),
        answer: move |op, _a, _b, _c| match op {
            EE_SCREENS_UG_OP_QUITTING => {
                quitting += 1;
                (quitting > 2) as i64
            }
            EE_SCREENS_UG_OP_FREE_CAMERA => 1,
            EE_SCREENS_UG_OP_UPDATING => 1,
            EE_SCREENS_UG_OP_TIME => {
                time += 250;
                time
            }
            _ => 0,
        },
    };
    assert_eq!(run(&mut h), 0);
    let handled: Vec<_> = h.ops.iter().filter(|o| o.0 == EE_SCREENS_UG_OP_HANDLE).collect();
    assert_eq!(handled, [&(EE_SCREENS_UG_OP_HANDLE, 0x401, 7), &(EE_SCREENS_UG_OP_HANDLE, 0x402, 9)]);
    let camera = h.ops.iter().find(|o| o.0 == UPDATE_CAMERA).unwrap();
    assert_eq!(f32::from_bits(camera.1 as u32), 0.25);
}

/// An invalid header: only the message, then the file deleted.
#[test]
fn invalid_save_is_reported_and_deleted() {
    let mut h = Log { ops: Vec::new(), queue: Default::default(), answer: |_, _, _, _| 0 };
    load_saved_game(&mut h, 42);
    let ops: Vec<u32> = h.ops.iter().map(|o| o.0).collect();
    assert_eq!(ops, [EE_SCREENS_UG_OP_LOAD_HEADER, EE_SCREENS_UG_OP_INVALID_SAVE, EE_SCREENS_UG_OP_DELETE_FILE]);
}

const GOLDEN: &str = include_str!("../golden_ui_game.txt");

/// One golden call's recorded host ops: `(op, a, b, result, c or the received message)`.
struct Replay {
    ops: Vec<Vec<i64>>,
    at: usize,
    line: usize,
}

impl UiHost for Replay {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        let (line, at) = (self.line, self.at);
        let want = self.ops.get(at).unwrap_or_else(|| panic!("line {line}: extra op {op}"));
        assert_eq!([op as i64, a, b], want[..3], "line {line}: op {at}");
        assert_eq!(c, want[4], "line {line}: op {at}'s c");
        self.at += 1;
        want[3]
    }
}

impl UiQueue for Replay {
    fn update_camera(&mut self, seconds: f32) {
        self.op(UPDATE_CAMERA, i64::from(seconds.to_bits()), 0, 0);
    }
    fn free_camera(&mut self) -> bool {
        self.op(EE_SCREENS_UG_OP_FREE_CAMERA, 0, 0, 0) != 0
    }
    fn update_interface(&mut self) {
        self.op(EE_SCREENS_UG_OP_UPDATE_INTERFACE, 0, 0, 0);
    }
    fn dispatch(&mut self, m: EeTsPosted) {
        self.op(EE_SCREENS_UG_OP_HANDLE, i64::from(m.message), m.parameter1 as i64, m.parameter2 as i64);
    }
    fn receive(&mut self) -> Option<EeTsPosted> {
        let want = &self.ops[self.at];
        assert_eq!(want[..3], [i64::from(EE_SCREENS_UG_OP_RECEIVE), 0, 0], "line {}: op {}", self.line, self.at);
        self.at += 1;
        (want[3] == 0).then(|| posted([want[4], want[5], want[6]]))
    }
}

/// `build/sc25/ui/driver.cpp`: per call (T `TestScenario`, S `SaveAndTestScenario`, L `LoadSavedGame` of the recorded file,
/// R `Run`), the new host's ops and answers; the driver checked them against the original's calls (cut from 7f5a8b0a).
#[test]
fn golden_ui_game() {
    let mut kinds = std::collections::BTreeMap::new();
    for (k, line) in GOLDEN.lines().enumerate() {
        let (kind, rest) = line.split_at(1);
        let ops = rest.split('|').skip(1).map(|f| f.split(' ').map(|x| x.parse().unwrap()).collect()).collect();
        let mut h = Replay { ops, at: 0, line: k + 1 };
        match kind {
            "T" => test_scenario(&mut h),
            "S" => save_and_test_scenario(&mut h),
            "L" => {
                let file = h.ops[0][1];
                load_saved_game(&mut h, file)
            }
            _ => assert_eq!(run(&mut h), 0),
        }
        assert_eq!(h.at, h.ops.len(), "line {}: ops missing", k + 1);
        *kinds.entry(kind.to_string()).or_insert(0) += 1;
    }
    for kind in ["T", "S", "L", "R"] {
        assert!(kinds.get(kind).copied().unwrap_or(0) >= 30, "{kinds:?}");
    }
}

/// `StartLoadingFromEditor`'s and `RestartGame`'s recorded ops on the loading screen's form (`FORM 23`, then the push
/// or the swap of the form it answered, `RestartGame`'s `LeaveMap` comparing it with the post-game summary's form
/// first) as they ask now: the push or swap by the form's id (`PUSH_ID`, `SWAP_ID`), no compare (the loading screen
/// is a screen of the screen stack, no form, and never the summary).
fn splash_by_id(recorded: Vec<Vec<i64>>) -> Vec<Vec<i64>> {
    const SPLASH: i64 = EE_SCREENS_UG_FORM_SPLASH;
    let form = |o: &Vec<i64>, id: i64| o[0] == EE_SCREENS_UG_OP_FORM as i64 && o[1] == id;
    let splash = recorded.iter().find(|o| form(o, SPLASH)).map(|o| o[3]).expect("the loading screen's form");
    recorded
        .into_iter()
        .filter(|o| !form(o, SPLASH) && !form(o, EE_SCREENS_UG_FORM_POST_GAME_SUMMARY))
        .map(|o| match o[0] as u32 {
            EE_SCREENS_UG_OP_PUSH if o[1] == splash => vec![EE_SCREENS_UG_OP_PUSH_ID as i64, SPLASH, o[2], o[3], o[4]],
            EE_SCREENS_UG_OP_SWAP if o[1] == splash => vec![EE_SCREENS_UG_OP_SWAP_ID as i64, SPLASH, o[2], o[3], o[4]],
            _ => o,
        })
        .collect()
}

const GOLDEN_MEMBERS: &str = include_str!("../golden_ui_members.txt");

/// `build/sc28/ui/driver.cpp 1 700 golden`: per call (M `LeaveMap`, C `CancelGame`, X `CloseScenarioEditor`, E
/// `EnterScenarioEditor`, L `StartLoadingFromEditor`, B `ShowCivilizationBuilder`, R `RestartGame`) with its arguments,
/// the new host's ops and answers; the driver checked them against the original's calls (cut from 2cac466f).
#[test]
fn golden_ui_members() {
    let mut kinds = std::collections::BTreeMap::new();
    for (k, line) in GOLDEN_MEMBERS.lines().enumerate() {
        let mut fields = line.split('|');
        let head: Vec<&str> = fields.next().unwrap().split(' ').collect();
        let args: Vec<i64> = head[1..4].iter().map(|x| x.parse().unwrap()).collect();
        let mut ops: Vec<Vec<i64>> = fields.map(|f| f.split(' ').map(|x| x.parse().unwrap()).collect()).collect();
        if matches!(head[0], "L" | "R") {
            ops = splash_by_id(ops);
        }
        if head[0] == "C" {
            // The original CancelGame fetched form 25 and compared it with the same form before the
            // one-record test. The destination now travels by id, as the splash does.
            let lookup =
                |o: &Vec<i64>| o[0] == EE_SCREENS_UG_OP_FORM as i64 && o[1] == EE_SCREENS_UG_FORM_POST_GAME_SUMMARY;
            if let Some(summary) = ops.iter().find(|o| lookup(o)).map(|o| o[3]) {
                assert_eq!(ops.iter().filter(|o| lookup(o)).map(|o| o[3]).collect::<Vec<_>>(), [summary, summary]);
                ops.retain(|o| !lookup(o));
                for o in &mut ops {
                    if o[0] == EE_SCREENS_UG_OP_SWAP as i64 {
                        assert_eq!(o[1], summary);
                        o[0] = EE_SCREENS_UG_OP_SWAP_ID as i64;
                        o[1] = EE_SCREENS_UG_FORM_POST_GAME_SUMMARY;
                    }
                }
            }
        }
        let mut h = Replay { ops, at: 0, line: k + 1 };
        match head[0] {
            "M" => leave_map(&mut h, args[0], args[1] != 0),
            "C" => cancel_game(&mut h),
            "X" => close_scenario_editor(&mut h),
            "E" => enter_scenario_editor(&mut h, args[0] != 0),
            "L" => start_loading_from_editor(&mut h),
            "B" => show_civilization_builder(&mut h, args[0], args[1] != 0, args[2] != 0),
            "R" => restart_game(&mut h),
            kind => panic!("unknown UI replay member {kind}"),
        }
        assert_eq!(h.at, h.ops.len(), "line {}: ops missing", k + 1);
        *kinds.entry(head[0].to_string()).or_insert(0) += 1;
    }
    for kind in ["M", "C", "X", "E", "L", "B", "R"] {
        assert!(kinds.get(kind).copied().unwrap_or(0) >= 50, "{kinds:?}");
    }
}

#[test]
fn cancel_game_swaps_to_the_summary_by_id_unless_only_gaia_was_recorded() {
    for one in [false, true] {
        let mut h = Log {
            ops: Vec::new(),
            queue: Default::default(),
            answer: move |op, _, _, _| i64::from(op == EE_SCREENS_UG_OP_ONE_RECORD && one),
        };
        cancel_game(&mut h);
        assert!(!h.ops.iter().any(|o| o.0 == EE_SCREENS_UG_OP_FORM || o.0 == EE_SCREENS_UG_OP_SWAP));
        assert_eq!(h.ops.contains(&(EE_SCREENS_UG_OP_SWAP_ID, 25, 0)), !one);
        assert_eq!(h.ops.contains(&(EE_SCREENS_UG_OP_POP, 0, 0)), one);
    }
}

/// A lost server's client is booted with the host's message (none with a lobby open, which is quit).
#[test]
fn a_lost_server_boots_the_client() {
    for lobby in [0, 1] {
        let mut h = Log {
            ops: Vec::new(),
            queue: Default::default(),
            answer: move |op, _a, _b, _c| match op {
                EE_SCREENS_UG_OP_SERVER_LOST => 1,
                EE_SCREENS_UG_OP_LOBBY_OPEN => lobby,
                _ => 0,
            },
        };
        cancel_game(&mut h);
        let boot = h.ops.iter().find(|o| o.0 == EE_SCREENS_UG_OP_BOOT_CLIENT).unwrap();
        assert_eq!(boot.1, if lobby == 1 { 0 } else { EE_SCREENS_UG_IDS_HOST_GONE });
        assert_eq!(h.ops.iter().any(|o| o.0 == EE_SCREENS_UG_OP_QUIT_FLAG), lobby == 1);
    }
}

/// `ShowLagStatus`: the main game form's message only while lagging (the lobby's test comes second, as the C++'s
/// else-if); the lobby's button by the player; nothing on another form.
#[test]
fn lag_status_by_form() {
    use crate::screens::ui_game::{lag_status, LagStatus};
    assert_eq!(lag_status(true, false, 3, true), LagStatus::WaitingMessage);
    assert_eq!(lag_status(true, false, 3, false), LagStatus::Nothing);
    assert_eq!(lag_status(true, true, 0, false), LagStatus::Nothing);
    assert_eq!(lag_status(false, true, 0, true), LagStatus::HideButton);
    assert_eq!(lag_status(false, true, 2, false), LagStatus::BlinkButton);
    assert_eq!(lag_status(false, false, 2, true), LagStatus::Nothing);
}

#[test]
fn only_active_game_lag_posts_the_localized_waiting_message() {
    use crate::screens::main_game::{MainGameHost, EE_SCREENS_TEXT_MG_CHAT_LOG};
    use crate::screens::ui_game::{lag_status, publish_lag_status};

    #[derive(Default)]
    struct Chat(Vec<Vec<u8>>);
    impl MainGameHost for Chat {
        fn call(&mut self, op: u32, _: u32, _: u32) -> u32 {
            panic!("unexpected control operation {op:#x}")
        }
        fn string(&mut self, id: u32) -> Vec<u8> {
            assert_eq!(id, 30606);
            b"localized waiting text".to_vec()
        }
        fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) {
            assert_eq!((which, arg), (EE_SCREENS_TEXT_MG_CHAT_LOG, 0));
            self.0.push(text.to_vec());
        }
    }
    let mut chat = Chat::default();
    for (game, setup, player, lagging) in
        [(false, false, 2, true), (false, true, 0, true), (false, true, 2, true), (true, false, 2, false)]
    {
        publish_lag_status(&mut chat, lag_status(game, setup, player, lagging));
    }
    assert!(chat.0.is_empty());
    publish_lag_status(&mut chat, lag_status(true, false, 2, true));
    assert_eq!(chat.0, [b"localized waiting text".to_vec()]);
}

#[test]
fn returning_from_play_waits_for_the_outstanding_tick_before_locking_the_world() {
    let mut timer = [1, 1, 0].into_iter();
    let mut h = Log {
        ops: Vec::new(),
        queue: Default::default(),
        answer: |op, _, _, _| {
            if op == EE_SCREENS_UG_OP_TIMER_RUNNING {
                timer.next().unwrap()
            } else {
                0
            }
        },
    };
    enter_editor_request(&mut h, true);
    let events: Vec<_> = h
        .ops
        .iter()
        .filter_map(|&(op, a, _)| match op {
            EE_SCREENS_UG_OP_TIMER_RUNNING
            | EE_SCREENS_UG_OP_SLEEP
            | EE_SCREENS_UG_OP_PHYSICS_POST
            | EE_SCREENS_UG_OP_WORLD_LOCK
            | EE_SCREENS_UG_OP_LOAD_SCENDEFAULT => Some((op, a)),
            _ => None,
        })
        .collect();
    let poll = (EE_SCREENS_UG_OP_TIMER_RUNNING, 0);
    let wait = (EE_SCREENS_UG_OP_SLEEP, 1);
    assert_eq!(
        events,
        [
            poll,
            wait,
            poll,
            wait,
            poll,
            (EE_SCREENS_UG_OP_WORLD_LOCK, 1),
            (EE_SCREENS_UG_OP_LOAD_SCENDEFAULT, 0),
            (EE_SCREENS_UG_OP_WORLD_LOCK, 0)
        ]
    );
    h.ops.clear();
    enter_editor_request(&mut h, false);
    assert!(!h.ops.iter().any(|o| o.0 == EE_SCREENS_UG_OP_LOAD_SCENDEFAULT));
}
