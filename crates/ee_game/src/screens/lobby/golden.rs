//! The lobby's player rows against the real C++ (`golden_lobby.txt`): a scratch driver (`build/sc1/lobby_driver.cpp`)
//! ran the unmodified `EEUIELobbyEvents.cpp` (with the real `UWideString.cpp` and `UString.cpp`) over a lobby form
//! of fake controls. The recording retains row modes, values, labels and trigger changes,
//! omitting paint calls and ping meters. It covers 3,000 slot and lobby cases (host or client, single or
//! multiplayer, new game, scenario, saved game or a load type past them, the host ready or not, every slot type
//! and one past them), each `LobbyShowPlayer` with one of its flags, `LobbyFillPlayerTypes` with a menu 0..6, or
//! `PlayerTypeFromMenu` over every menu and line. The replay below rebuilds every line from the case's printed
//! inputs, preserving the call sequence of the recorded C++ forwarders.

use super::*;

const GOLDEN: &str = include_str!("../golden_lobby.txt");
const IDS_OPEN: u32 = 30240;
const IDS_COMPUTER: u32 = 30241;
const IDS_CLOSED: u32 = 30242;
const IDS_OBSERVE: u32 = 30250;
const ENGINE_STRINGS: u32 = 33170;
const SELECTION_CHANGED: u32 = 1003;
const ENGINE_COUNT: u32 = 4;

struct Row {
    s: u32,
    modes: Vec<(u32, u64)>,
    sel: Vec<(u32, i64)>,
    ready_checked: bool,
    menu: i32,
    prefix: String,
    event: bool,
    out: Vec<String>,
}

impl Row {
    fn parse(line: &str, s: u32, event: bool) -> Row {
        let mut r = Row {
            s,
            modes: vec![],
            sel: vec![],
            ready_checked: false,
            menu: 0,
            prefix: String::new(),
            event,
            out: vec![],
        };
        for kv in line.strip_prefix("  row ").unwrap().split(' ') {
            let (k, v) = kv.split_at(kv.find('=').unwrap());
            let v = &v[1..];
            match &k[..1] {
                "m" if k != "menu" => r.modes.push((k[1..].parse().unwrap(), v.parse().unwrap())),
                "s" => r.sel.push((k[1..].parse().unwrap(), v.parse().unwrap())),
                "c" => r.ready_checked = v == "1",
                "p" => r.prefix = v.to_string(),
                _ => r.menu = v.parse().unwrap(),
            }
        }
        r
    }
    fn line(&self) -> String {
        let mut l = String::from("  row");
        for (i, m) in &self.modes {
            l += &format!(" m{i}={m}");
        }
        for (i, v) in &self.sel {
            l += &format!(" s{i}={v}");
        }
        l += &format!(" c12={}", self.ready_checked as u8);
        l + &format!(" menu={} prefix={}", self.menu, self.prefix)
    }
    fn push(&mut self, s: String) {
        self.out.push(s);
    }
    fn mode(&mut self, base: u32, m: u32) {
        let i = base + self.s;
        for e in self.modes.iter_mut() {
            if e.0 == i {
                e.1 = m as u64;
            }
        }
        self.push(format!("  mode {i} {m}"));
    }
    fn selection(&self, base: u32) -> i64 {
        self.sel.iter().find(|e| e.0 == base + self.s).unwrap().1
    }
    fn select(&mut self, base: u32, v: i64) {
        let i = base + self.s;
        for e in self.sel.iter_mut() {
            if e.0 == i {
                e.1 = v;
            }
        }
        self.push(format!("  sel {i} {v}"));
    }
    fn text(&mut self, base: u32, t: &str) {
        self.push(format!("  text {} {t} 1", base + self.s));
    }
}

struct Case {
    ctx: EeScreensLobbyContext,
    p: EeScreensLobbySlot,
    team: u32,
    citizens: u32,
    engine: u32,
    name: String,
    teams: Vec<i64>,
}

fn fill(r: &mut Row, c: &Case, menu: i32) {
    r.push(format!("  clear {}", 30 + r.s));
    for &l in player_type_lines(menu) {
        let text = match l {
            EE_SCREENS_LOBBY_LINE_NAME => c.name.clone(),
            EE_SCREENS_LOBBY_LINE_OPEN => format!("S{IDS_OPEN}"),
            EE_SCREENS_LOBBY_LINE_COMPUTER => format!("S{IDS_COMPUTER}"),
            EE_SCREENS_LOBBY_LINE_CLOSED => format!("S{IDS_CLOSED}"),
            _ => format!("S{IDS_OBSERVE}"),
        };
        r.push(format!("  append {} {text}", 30 + r.s));
    }
    // LobbySelectPlayerType: the box's change event lifted around the selection
    if r.event {
        r.push(format!("  trigger {} {SELECTION_CHANGED} -", 30 + r.s));
    }
    if let Some(line) = player_type_line(menu, c.p.kind) {
        r.select(30, line as i64);
    }
    if r.event {
        r.push(format!("  trigger {} {SELECTION_CHANGED} class EEUIELEChangePlayerType", 30 + r.s));
    }
}

fn row_controls(r: &mut Row, controls: [u32; 4]) {
    let pairs = [(233, 12), (94, 62), (110, 78), (142, 126)];
    for (k, &(label, control)) in pairs.iter().enumerate() {
        let m = row_pair(controls[k]);
        r.mode(label, m[0]);
        r.mode(control, m[1]);
        if k == 1 {
            let kind = if controls[1] == 1 { "class EEUIELEChangeTeam" } else { "-" };
            r.push(format!("  trigger {} {SELECTION_CHANGED} {kind}", 62 + r.s));
        }
    }
}

fn show_player(r: &mut Row, c: &Case, flags: i32) {
    let (p, ctx) = (&c.p, &c.ctx);
    if p.is_local && ctx.multiplayer {
        r.prefix = c.name.clone();
    }
    let plan = player_plan(p, ctx);
    if flags == 0 || flags == 8 {
        let row = if ctx.server { host_row(p, ctx) } else { client_row(p, ctx) };
        if r.menu != row.menu {
            fill(r, c, row.menu);
            r.menu = row.menu;
        }
        let text = match row.text {
            EE_SCREENS_LOBBY_TEXT_COMPUTER => format!("S{IDS_COMPUTER}"),
            EE_SCREENS_LOBBY_TEXT_NAME => c.name.clone(),
            EE_SCREENS_LOBBY_TEXT_OPEN => format!("S{IDS_OPEN}"),
            _ => format!("S{IDS_CLOSED}"),
        };
        r.text(46, &text);
        row_controls(r, row.controls);
        let n = name_plan(p, ctx);
        r.mode(30, n.box_mode);
        r.mode(46, n.label_mode);
    }
    if flags == 5 || flags == 8 {
        r.mode(12, plan.ready[0]);
        r.mode(233, plan.ready[1]);
        r.ready_checked = p.is_ready;
        r.push(format!("  set {} {}", 12 + r.s, p.is_ready as u8));
    }
    if flags == 2 || flags == 8 {
        r.mode(78, plan.colour[0]);
        r.mode(110, plan.colour[1]);
    }
    if flags == 3 || flags == 8 {
        r.mode(62, plan.team[0]);
        r.mode(94, plan.team[1]);
        let text = if c.team == 0 { "-".to_string() } else { c.team.to_string() };
        let want = c.teams[r.s as usize];
        let have = r.selection(62);
        if have == -1 || have != want {
            r.select(62, want);
        }
        r.text(94, &text);
    }
    if flags == 4 || flags == 8 {
        r.mode(126, plan.citizens[0]);
        r.mode(142, plan.citizens[1]);
        r.select(126, c.citizens as i64 - 1);
        r.text(142, &c.citizens.to_string());
    }
    if flags == 0 || flags == 6 || flags == 8 {
        let engine = engine_choice(c.engine, ENGINE_COUNT);
        let name = |k: u32| format!("S{}", ENGINE_STRINGS + (k == 1) as u32);
        for k in 0..ENGINE_COUNT {
            r.push(format!("  append {} {}", 275 + r.s, name(k)));
        }
        r.mode(275, plan.engine[0]);
        r.mode(291, plan.engine[1]);
        let have = r.selection(275);
        if have == -1 || have != engine as i64 {
            r.select(275, engine as i64);
        }
        r.text(291, &name(engine));
    }
}

fn run_case(lines: &[&str]) -> Vec<String> {
    let h: Vec<&str> = lines[0].split(' ').collect();
    let n = |i: usize| h[i].parse::<i64>().unwrap();
    let op = n(3);
    let c = Case {
        ctx: EeScreensLobbyContext {
            server: n(5) != 0,
            multiplayer: n(7) != 0,
            load_type: n(9) as u32,
            host_ready: n(11) != 0,
        },
        p: EeScreensLobbySlot {
            kind: n(13) as u32,
            slot: n(15) as u32,
            is_local: n(17) != 0,
            is_ready: n(19) != 0,
            b36: n(21) != 0,
        },
        team: n(23) as u32,
        citizens: n(25) as u32,
        engine: n(27) as u32,
        name: h[29].to_string(),
        teams: lines[1].split(' ').skip(3).map(|s| s.parse().unwrap()).collect(),
    };
    let mut r = Row::parse(lines[2], c.p.slot, n(31) != 0);
    r.push(lines[0].to_string());
    r.push(lines[1].to_string());
    let before = r.line();
    r.push(before);
    if op < 6 {
        let flags: i32 = lines[3][6..].parse().unwrap();
        r.push(format!(" show {flags}"));
        show_player(&mut r, &c, flags);
    } else if op == 6 {
        let menu: i32 = lines[3][6..].parse().unwrap();
        r.push(format!(" fill {menu}"));
        fill(&mut r, &c, menu);
    } else {
        for m in 0..=6 {
            let types: Vec<String> = (0..=4).map(|k| player_type_from_menu(k, m).to_string()).collect();
            r.push(format!(" types {m} {}", types.join(" ")));
        }
    }
    let after = r.line();
    r.push(after);
    r.out
}

#[test]
fn replays_the_cpp_golden() {
    let lines: Vec<&str> = GOLDEN.lines().collect();
    let starts: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].starts_with("case ")).collect();
    assert_eq!(starts.len(), 3000);
    for (k, &a) in starts.iter().enumerate() {
        let b = starts.get(k + 1).copied().unwrap_or(lines.len());
        assert_eq!(run_case(&lines[a..b]), lines[a..b], "case {k}");
    }
}
