use super::*;
use crate::eegame::{testgame, EeGameRef, EeWonEeGameOp};
use std::cell::RefCell;

// ---- the golden replay: golden_eeglue.txt, recorded by tests/won/won_eeglue_test.cpp over the original statements.
// Every op the Rust makes must be the next "op" (the game's "gop", the connect dialog's "dop") line, answered by its
// "=" value; the struct reads the recording did not trace are answered from its "options" lines; a "reenter" line
// re-enters the glue (up to its "back" line); every call's result must be its "ret" line.

const GOLDEN: &str = include_str!("golden_eeglue.txt");

struct Player {
    ty: isize,
    color: isize,
    team: isize,
    citizens: isize,
    _name: isize,
    name_empty: isize,
}

struct Options {
    fields: Vec<isize>,
    players: Vec<Player>,
}

struct Replay {
    lines: Vec<&'static str>,
    at: usize,
    failed: Option<String>,
    game: EeGameRef,
    dialogs: [isize; 2],
    running: bool,
    ended: bool,
    options: Vec<Options>,
    player_type: isize,
}

thread_local! {
    static REPLAY: RefCell<Option<Replay>> = const { RefCell::new(None) };
}

fn with<T>(f: impl FnOnce(&mut Replay) -> T) -> T {
    REPLAY.with(|r| f(r.borrow_mut().as_mut().unwrap()))
}

fn fail(msg: String) {
    with(|r| {
        if r.failed.is_none() {
            r.failed = Some(msg);
        }
    });
}

fn next_line() -> Option<&'static str> {
    with(|r| {
        let l = r.lines.get(r.at).copied();
        r.at += 1;
        l
    })
}

fn peek_line() -> Option<&'static str> {
    with(|r| r.lines.get(r.at).copied())
}

fn call_of(n: isize) -> EeWonEeGlueCall {
    use EeWonEeGlueCall::*;
    [
        Init,
        Shutdown,
        FileTransferPort,
        SendConnectStatus,
        LoadSavedGame,
        SetDefaultGameOptions,
        FillGameOptions,
        SyncNetworkAdapter,
        RunLoop,
        ReturnFromGame,
        SetQuitFlag,
        Field,
        Reset,
    ]
    .into_iter()
    .find(|call| *call as isize == n)
    .unwrap_or_else(|| panic!("unknown recorded glue call {n}"))
}

/// The historical recording also contains standalone server-list painting,
/// combo population and the retired multiplayer form's open callback. None
/// changes lobby state. Reject any backend operation inside those blocks.
fn backend_records(golden: &str) -> Result<Vec<&str>, String> {
    let mut lines = golden.lines().filter(|l| !l.is_empty());
    let mut records = Vec::new();
    let mut calls = 0;
    while let Some(line) = lines.next() {
        let Some(call) = line.strip_prefix("call ") else {
            records.push(line);
            continue;
        };
        let n: isize = call.split_whitespace().next().unwrap().parse().unwrap();
        if matches!(n, 2..=9 | 23 | 27) {
            loop {
                let row = lines.next().ok_or("unterminated GUI call")?;
                if row.starts_with("ret ") {
                    break;
                }
                if n == 27 && row.starts_with("out ") {
                    continue;
                }
                let op = row
                    .strip_prefix("op ")
                    .and_then(|t| t.split_whitespace().next())
                    .and_then(|s| s.parse::<isize>().ok());
                if !matches!((n, op), (2..=9, Some(8..=14 | 20)) | (23, Some(20 | 23 | 24)) | (27, Some(69 | 70 | 72)))
                {
                    return Err(format!("unexpected record in GUI call {n}: {row}"));
                }
            }
            continue;
        }
        if n == EeWonEeGlueCall::Init as isize {
            // Column callbacks and factories preceded real resource setup.
            for registration in ["op 16 0 0 0 0 0 0 = 0", "op 16 1 0 0 0 0 0 = 0", "op 17 0 0 0 0 0 0 = 0"] {
                if lines.next() != Some(registration) {
                    return Err("unexpected initialization record".into());
                }
            }
        }
        calls += 1;
        records.push(line);
    }
    if calls != 288 {
        return Err(format!("expected 288 backend calls, got {calls}"));
    }
    Ok(records)
}

const NAME: isize = 0x9000;
const DEFAULT_OPTIONS: isize = 0x8200;
const CONNECT_DIALOG: isize = 0xC0DE;

/// The recording's names: a pointer's letter.
fn name_units(p: isize) -> Vec<u32> {
    if p == 0 {
        Vec::new()
    } else {
        vec![b'A' as u32 + ((p - NAME) / 16) as u32]
    }
}

/// The next recorded op must be `made`: its answer, after the re-entry recorded behind it.
fn expect(made: String) -> isize {
    let Some(line) = next_line() else {
        fail(format!("op past the end: {made}"));
        return 0;
    };
    let (head, answer) = line.split_once(" = ").unwrap_or((line, "0"));
    if head != made {
        fail(format!("expected '{line}', the Rust made '{made}'"));
        return 0;
    }
    let answer = answer.parse().unwrap();
    if let Some(next) = peek_line() {
        if let Some(rest) = next.strip_prefix("reenter ") {
            next_line();
            let n: Vec<isize> = rest.split(' ').map(|x| x.parse().unwrap()).collect();
            let got = recorded_call(n[0], n[1], n[2], 0);
            let back = next_line().unwrap_or("-");
            if back != format!("back {got}") {
                fail(format!("{next}: expected '{back}', the re-entry returned {got}"));
            }
        }
    }
    answer
}

fn player_color(index: usize) -> [f32; 3] {
    let line = next_line().unwrap_or("-");
    let prefix = format!("op 21 {index} rgb ");
    let Some(rest) = line.strip_prefix(&prefix) else {
        fail(format!("expected '{line}', the Rust made '{prefix}'"));
        return [0.; 3];
    };
    let mut rgb = [0.; 3];
    for (channel, bits) in rgb.iter_mut().zip(rest.split_whitespace()) {
        *channel = f32::from_bits(bits.parse().unwrap());
    }
    rgb
}

fn replay_host(op: EeWonEeGlueOp, a: isize, b: isize, c: isize, d: isize, e: isize, f: isize) -> isize {
    use EeWonEeGlueOp as O;
    match op {
        O::GameRust => return with(|r| r.game.id()),
        O::SaveChecksum => return 0x1234,
        O::PlayerType => return with(|r| r.player_type),
        O::OptionsField => {
            let k = (a == DEFAULT_OPTIONS) as usize;
            return with(|r| {
                let o = &r.options[k];
                if b == EeWonEeGlueField::MapTypeIndex as isize {
                    o.fields[15]
                } else {
                    o.fields[(b - EeWonEeGlueField::MapSize as isize) as usize]
                }
            });
        }
        O::OptionsPlayer => {
            let k = (a == DEFAULT_OPTIONS) as usize;
            return with(|r| {
                let p = &r.options[k].players[b as usize];
                match c {
                    x if x == EeWonEeGlueField::Type as isize => p.ty,
                    x if x == EeWonEeGlueField::Color as isize => p.color,
                    x if x == EeWonEeGlueField::Team as isize => p.team,
                    x if x == EeWonEeGlueField::StartingCitizens as isize => p.citizens,
                    x if x == EeWonEeGlueField::NameEmpty as isize => p.name_empty,
                    _ => 0,
                }
            });
        }
        O::PlayerNew => with(|r| r.player_type = 3),
        O::PlayerSet if a == EeWonEeGlueField::Type as isize => with(|r| r.player_type = b),
        _ => {}
    }
    // The old UI showed the game before suspension and popped form 30 on
    // return. Verify the archived order without adding form operations to glue.
    if op == O::LobbySuspend {
        expect("op 77 0 0 0 0 0 0".into());
    }
    let result = expect(format!("op {} {a} {b} {c} {d} {e} {f}", op as u32));
    if op == O::Show {
        let form = expect("op 84 0 0 0 0 0 0".into());
        if expect("op 85 0 0 0 0 0 0".into()) == form {
            expect("op 86 0 0 0 0 0 0".into());
        }
    } else if op == O::ResourceDestroy {
        record_dialogs(None);
    }
    result
}

fn replay_game_ops(op: EeWonEeGameOp, a: isize, b: isize, c: isize, d: isize) -> isize {
    expect(format!("gop {} {a} {b} {c} {d}", op as u32))
}

// golden_eeglue.txt also records the old toolkit's connect calls. Keep their
// wire numbers local to this fixture, without allocating a GUI dialog or
// reintroducing a second registry of dialogs alongside the game model.
fn record_dialogs(config: Option<isize>) {
    for i in 0..2 {
        let new = config.map_or(0, |cfg| expect(format!("op 25 {cfg} {i} 0 0 0 0")));
        let old = with(|r| std::mem::replace(&mut r.dialogs[i], new));
        if old != 0 {
            GLUE.op1(Op::Release, old);
        }
    }
}

fn recorded_call(code: isize, a: isize, b: isize, c: isize) -> isize {
    match code {
        10 => record_dialogs(Some(a)),
        15 => return recorded_connection() as isize,
        16 => {
            if with(|r| r.running) {
                // All recorded asynchronous completions have an empty widget list.
                if expect("dop 75 0 0 0".into()) != 0 {
                    fail("unexpected recorded connect items".into());
                }
                recorded_end(true);
            }
        }
        17 => {
            if with(|r| r.dialogs[1] != 0) && GLUE.op1(Op::IAmCaptain, 0) == 0 {
                recorded_end(false);
            }
        }
        18 => {
            let window = expect("op 33 0 0 0 0 0 0".into());
            if window != 0 {
                expect(format!("op 34 {window} {} 0 0 0 0", isize::from(a != 0)));
            }
        }
        20 => return with(|r| isize::from(r.running)),
        31 if matches!(a, 0 | 1) => return with(|r| r.dialogs[a as usize]),
        _ => return GLUE.call(call_of(code), a, b, c),
    }
    0
}

fn recorded_end(accepted: bool) {
    let root = expect(format!("dop 99 {CONNECT_DIALOG} 0 0"));
    if root != 0 {
        with(|r| r.ended = true);
        expect(format!("dop 100 {root} {} 0", if accepted { 100001 } else { 100002 }));
    }
}

pub(super) fn recorded_connection() -> bool {
    let dialog = with(|r| r.dialogs[1]);
    if dialog == 0 {
        return false;
    }
    if dialog != CONNECT_DIALOG {
        fail(format!("unexpected recorded dialog {dialog}"));
        return false;
    }
    GLUE.op1(Op::AddRef, dialog);
    let game = GLUE.op1(Op::MyGame, 0);
    let accepted = if game == 0 {
        false
    } else {
        let host = GLUE.op1(Op::GameIsHost, game) != 0;
        GLUE.connect_ended(host, recorded_ready(game), || with(|r| r.ended))
    };
    GLUE.op1(Op::Release, dialog);
    accepted
}

fn recorded_ready(a: isize) -> bool {
    enum Recorded {
        Focus = 5,
        Button = 19,
        Begin = 62,
        Finish = 63,
        Clear = 64,
        Host = 95,
        Insert = 97,
        Run = 98,
    }
    use Recorded::*;
    let dop = |op: Recorded, a: isize, b: isize, c: isize| expect(format!("dop {} {a} {b} {c}", op as u32));
    if with(|r| r.running) {
        return false;
    }
    let game = with(|r| r.game.clone());
    let host = dop(Host, a, 0, 0) != 0;
    dop(Button, 0, if host { 10 } else { 11 }, 0);
    dop(Begin, 0, 0, 0);
    dop(Clear, 0, 1, 0);
    let mut ready = true;
    for slot in 0..8 {
        if game.call(GC::SlotRawOption, slot, 0, 0, 0) == 3 {
            let name = game.call(GC::SlotGetName, slot, 0, 0, 0);
            let searching = isize::from(slot != 0);
            ready &= dop(Insert, 0, name, slot | (searching << 8)) == 0;
        }
    }
    dop(Finish, 0, 0, 0);
    if ready {
        return true;
    }
    dop(Focus, 0, 0, 0);
    with(|r| {
        r.ended = false;
        r.running = true;
    });
    let result = dop(Run, CONNECT_DIALOG, 0, 0);
    with(|r| r.running = false);
    result == 100001
}

fn options_of(line: &str) -> Options {
    let v: Vec<isize> = line.split(' ').skip(2).map(|x| x.parse().unwrap()).collect();
    let players = v[16..]
        .chunks(6)
        .map(|p| Player { ty: p[0], color: p[1], team: p[2], citizens: p[3], _name: p[4], name_empty: p[5] })
        .collect();
    Options { fields: v[..16].to_vec(), players }
}

/// Restore the shared game palette even after a failed replay.
struct RestorePalette;
impl Drop for RestorePalette {
    fn drop(&mut self) {
        crate::player_colors::set_palette(&ORIGINAL_PALETTE);
    }
}

fn replay(lines: &[&'static str]) -> Result<usize, String> {
    let _l = testgame::lock();
    let _palette = RestorePalette;
    let mut starts: Vec<usize> =
        lines.iter().enumerate().filter(|(_, l)| l.starts_with("seq ")).map(|(i, _)| i).collect();
    starts.push(lines.len());
    for w in starts.windows(2) {
        let game = testgame::new(replay_game_ops);
        REPLAY.with(|r| {
            *r.borrow_mut() = Some(Replay {
                lines: lines[w[0] + 1..w[1]].to_vec(),
                at: 0,
                failed: None,
                game: game.clone(),
                dialogs: [0; 2],
                running: false,
                ended: false,
                options: Vec::new(),
                player_type: 3,
            })
        });
        GLUE.install_host(GlueHost { save: None, op: Some(replay_host), window: None, player_color, name_units });
        GLUE.game.store(false, Ordering::Relaxed);
        while let Some(line) = next_line() {
            let t: Vec<&str> = line.split(' ').collect();
            let n = |i: usize| -> isize { t[i].parse().unwrap() };
            match t[0] {
                "options" => {
                    let o = options_of(line);
                    with(|r| r.options.push(o));
                }
                "gset" => testgame::setup(&game, &[(n(1), n(2))], &[]),
                "gslot" => testgame::setup(&game, &[], &[(n(1), n(2), n(3))]),
                "gplayer" => {
                    game.call(crate::eegame::EeWonEeGameCall::SlotSetPlayer, n(1), n(2), n(3), 0);
                }
                "call" => {
                    let r = match n(1) {
                        21 => {
                            let (mut length, mut checksum) = (7u32, 9u32);
                            let r = GLUE.read_save_header(&mut ReplaySave::new(&GLUE, n(2)), &mut length, &mut checksum)
                                as isize;
                            let out = next_line().unwrap_or("-");
                            if out != format!("out {length} {checksum}") {
                                fail(format!("{line}: expected '{out}', the Rust wrote {length} {checksum}"));
                            }
                            r
                        }
                        _ => recorded_call(n(1), n(2), n(3), n(4)),
                    };
                    let ret = next_line().unwrap_or("-");
                    if ret != format!("ret {r}") {
                        fail(format!("{line}: expected '{ret}', the Rust returned {r}"));
                    }
                }
                "palette" => {
                    if crate::player_colors::palette(n(1) as usize) as isize != n(2) {
                        fail(format!("{line}: the palette holds {:#x}", crate::player_colors::palette(n(1) as usize)));
                    }
                }
                "free" => {}
                "field" => {
                    let v = recorded_call(31, n(1), 0, 0);
                    if v != n(2) {
                        fail(format!("{line}: the Rust's is {v}"));
                    }
                }
                "gfree" => {
                    GLUE.call(EeWonEeGlueCall::Reset, 0, 0, 0);
                    game.free();
                }
                _ => fail(format!("unexpected line '{line}'")),
            }
            if let Some(f) = with(|r| r.failed.clone()) {
                ee_won_eeglue_set_host(None);
                return Err(format!("{}: {f}", lines[w[0]]));
            }
        }
    }
    ee_won_eeglue_set_host(None);
    Ok(starts.len() - 1)
}

const ORIGINAL_PALETTE: [u32; 16] = [
    0x0000ff, 0xff0000, 0xffff00, 0xff00ff, 0xff8800, 0x008800, 0x00ffff, 0x880000, 0x888888, 0x000088, 0xbbbbbb,
    0xdddddd, 0xffff88, 0x88ff88, 0x8800ff, 0xff8888,
];

#[test]
fn golden_replay() {
    let n = replay(&backend_records(GOLDEN).unwrap()).unwrap();
    assert_eq!(n, 85);
}

#[test]
fn retired_draw_calls_cannot_hide_game_operations() {
    let changed = GOLDEN.replacen("op 9 ", "op 35 ", 1);
    assert_ne!(changed, GOLDEN);
    assert!(backend_records(&changed).is_err());
}

#[test]
fn golden_replay_fails_on_a_changed_op() {
    // A saved game must still open its header, and the successful hosted launch
    // must request the start before suspension, even with the old form gone.
    for op in [EeWonEeGlueOp::SaveOpen, EeWonEeGlueOp::PostStartHostedGame] {
        let mut records = backend_records(GOLDEN).unwrap();
        let prefix = format!("op {} ", op as u32);
        let record = records.iter_mut().find(|row| row.starts_with(&prefix)).unwrap();
        *record = "op 0 0 0 0 0 0 0 = 0";
        let err = replay(&records).unwrap_err();
        assert!(err.contains(&format!("Rust made '{prefix}")), "{err}");
    }
}

// ---- unit tests

#[test]
fn the_resource_rows_the_glue_names() {
    assert_eq!(res("gEELobbyGameOptionsCtrl_Epoch16"), 15);
    assert_eq!(res("gEELobbyGameOptionsCtrl_GameType1"), 0x10);
    assert_eq!(res("gEELobbyGameOptionsCtrl_MapSize1"), 0x13);
    assert_eq!(res("gEELobbyGameOptionsCtrl_Resources1"), 0x19);
    assert_eq!(res("gEELobbyGameOptionsCtrl_GameVariant1"), 0x1e);
    assert_eq!(res("gEELobbyGameOptionsCtrl_Difficulty1"), 0x20);
    assert_eq!(res("gEELobbyGameOptionsCtrl_GameSpeed1"), 0x23);
    assert_eq!(res("gEELobbyGameOptionsCtrl_GameType2"), 17);
    assert_eq!(res("gEELobbyGameOptionsCtrl_OptionOn"), 39);
    assert_eq!(res("gEELobbyGameOptionsCtrl_WondersOff"), 41);
    assert_eq!(res("gEELobbyInterface_Players"), 70);
}

#[test]
fn player_colours_are_clamped_bytes() {
    assert_eq!(pack_color([1.0, 0.0, 0.5]), 0xff007f);
    assert_eq!(pack_color([1.5, -0.5, 0.999]), 0xff00fe);
    assert_eq!(pack_color([f32::NAN, 2e10, 0.0039]), 0x000000, "out of range: cvttss2si's INT_MIN, clamped to 0");
}

thread_local! {
    static LOG: RefCell<Vec<(EeWonEeGlueOp, isize, isize)>> = const { RefCell::new(Vec::new()) };
}

fn log_host(op: EeWonEeGlueOp, a: isize, b: isize, _c: isize, _d: isize, _e: isize, _f: isize) -> isize {
    LOG.with(|l| l.borrow_mut().push((op, a, b)));
    match op {
        EeWonEeGlueOp::LobbyRun => 0,
        EeWonEeGlueOp::IsLobbyOpen => 1,
        _ => 0,
    }
}

#[test]
fn leaving_the_lobby_shuts_it_down_and_the_loop_runs_once() {
    let _l = testgame::lock();
    LOG.with(|l| l.borrow_mut().clear());
    ee_won_eeglue_set_host(Some(log_host));
    GLUE.call(EeWonEeGlueCall::RunLoop, 0, 0, 0);
    let ops: Vec<EeWonEeGlueOp> = LOG.with(|l| l.borrow().iter().map(|x| x.0).collect());
    use EeWonEeGlueOp as O;
    assert_eq!(ops, [O::LocksRelease, O::LobbyRun, O::LobbyClose, O::ResourceDestroy, O::LocksRetake]);
    assert_eq!(GLUE.call(EeWonEeGlueCall::Field, 2, 0, 0), 0, "not closing any more");
    // a game done while the lobby is hidden is reported on the return
    LOG.with(|l| l.borrow_mut().clear());
    GLUE.call(EeWonEeGlueCall::SetQuitFlag, 0, 0, 0);
    assert_eq!(GLUE.call(EeWonEeGlueCall::Field, 3, 0, 0), 1);
    GLUE.call(EeWonEeGlueCall::ReturnFromGame, 0, 0, 0);
    assert!(LOG.with(|l| l.borrow().iter().any(|x| x.0 == O::BoxDissolved)));
    assert_eq!(GLUE.call(EeWonEeGlueCall::Field, 3, 0, 0), 0, "the run loop clears it");
    GLUE.call(EeWonEeGlueCall::Reset, 0, 0, 0);
    ee_won_eeglue_set_host(None);
}

#[test]
fn the_timeouts_are_the_originals_defaults() {
    assert_eq!((TIMEOUTS.l00, TIMEOUTS.l04, TIMEOUTS.l08, TIMEOUTS.s1c), (3, 2000, 45000, 1));
    assert_eq!((TIMEOUTS.l30, TIMEOUTS.b44, TIMEOUTS.l58), (0, false, 0));
}

#[test]
fn a_bad_header_preserves_the_file_length_and_releases_the_save() {
    fn host(op: Op, a: isize, _: isize, _: isize, _: isize, _: isize, _: isize) -> isize {
        LOG.with_borrow_mut(|log| log.push((op, a, 0)));
        match op {
            Op::SaveNew => 9,
            Op::SaveOpen => 1,
            Op::SaveLength => 4096,
            _ => 0,
        }
    }

    let glue = EeWonEeGlue::new();
    glue.set_host(Some(host), None);
    LOG.with_borrow_mut(Vec::clear);
    let (mut length, mut checksum) = (3, 5);
    assert!(!glue.read_save_header(&mut ReplaySave::new(&glue, 77), &mut length, &mut checksum));
    assert_eq!((length, checksum), (4096, 5));
    assert_eq!(
        LOG.take(),
        [
            (Op::SaveNew, 77, 0),
            (Op::SaveOpen, 9, 0),
            (Op::SaveLength, 9, 0),
            (Op::SaveClose, 9, 0),
            (Op::SaveLoadHeader, 9, 0),
            (Op::SaveFree, 9, 0),
        ]
    );
}

/// Replay the historical file operations without turning fixture ids into pointers.
pub(super) struct ReplaySave<'a> {
    glue: &'a EeWonEeGlue,
    file: isize,
    id: isize,
}

impl<'a> ReplaySave<'a> {
    pub(super) fn new(glue: &'a EeWonEeGlue, file: isize) -> Self {
        Self { glue, file, id: glue.op1(Op::SaveNew, file) }
    }
}

impl LobbySave for ReplaySave<'_> {
    fn open(&mut self) -> bool {
        self.glue.op1(Op::SaveOpen, self.id) != 0
    }
    fn close(&mut self) {
        self.glue.op1(Op::SaveClose, self.id);
    }
    fn length(&mut self) -> u32 {
        self.glue.op1(Op::SaveLength, self.id) as u32
    }
    fn load_header(&mut self) -> bool {
        self.glue.op1(Op::SaveLoadHeader, self.id) != 0
    }
    fn checksum(&self) -> u32 {
        self.glue.op1(Op::SaveChecksum, self.id) as u32
    }
    fn options(&self) -> isize {
        self.glue.op1(Op::SaveOptions, self.id)
    }
    fn file_info(&mut self) -> (isize, isize) {
        (self.glue.op1(Op::FileName, self.file), self.glue.op1(Op::FileSize, self.file))
    }
}
impl Drop for ReplaySave<'_> {
    fn drop(&mut self) {
        self.glue.op1(Op::SaveFree, self.id);
    }
}

#[test]
fn saved_game_metadata_keeps_length_and_checksum_local_to_each_read() {
    struct Save {
        size: Option<u32>,
        sum: Option<u32>,
        open: bool,
    }
    impl LobbySave for Save {
        fn open(&mut self) -> bool {
            self.open = self.size.is_some();
            self.open
        }
        fn close(&mut self) {
            assert!(self.open);
            self.open = false;
        }
        fn length(&mut self) -> u32 {
            assert!(self.open);
            self.size.unwrap()
        }
        fn load_header(&mut self) -> bool {
            assert!(!self.open);
            self.sum.is_some()
        }
        fn checksum(&self) -> u32 {
            self.sum.unwrap()
        }
        fn options(&self) -> isize {
            unreachable!()
        }
        fn file_info(&mut self) -> (isize, isize) {
            unreachable!()
        }
    }
    let glue = EeWonEeGlue::new();
    for (size, sum, want) in [
        (Some(640), Some(0xff00_0011), (true, 640, 0xff00_0011)),
        (Some(88), None, (false, 88, 0)),
        (None, None, (false, 0, 0)),
    ] {
        let mut save = Save { size, sum, open: false };
        let (mut len, mut checksum) = (0, 0);
        let ok = glue.read_save_header(&mut save, &mut len, &mut checksum);
        assert_eq!((ok, len, checksum), want);
        assert!(!save.open);
    }
}
