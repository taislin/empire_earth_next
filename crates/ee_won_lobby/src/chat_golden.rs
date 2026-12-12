//! `golden_chat.txt`: the C++ ChatCommandParser over `tests/won/won_chat_test.cpp`'s inputs and settings, recorded
//! before the port. This replays every line through `chat` with the C++ glue modelled: the command tables (each
//! resource name list split at its commas, the first name the display string, a name looked up ignoring case), the
//! members a parse leaves alone (the driver resets the text to "~" and the invitation before each case; the
//! duration carries over), the help text built from `help_commands`.

use ee_won_net::chat::*;

const GOLDEN: &str = include_str!("golden_chat.txt");

// (id, the resource's names) in InitCommands' order
const COMMANDS: &[(i32, &str)] = &[
    (WHISPER, "w, whisper, t, tell"),
    (BLOCK, "block"),
    (EMOTE, "e, em, me, emote"),
    (IGNORE, "i, ignore"),
    (AWAY, "away, afk"),
    (INVITE, "invite"),
    (UNINVITE, "uninvite"),
    (REPLY, "r, reply"),
    (CLEAR, "clr, cls, clear"),
    (HELP, "?, h, help"),
    (SHOW_TEAM, "team"),
    (MODERATOR, "mod"),
    (SERVER_MUTE, "smute"),
    (SERVER_BAN, "sban"),
    (MUTE, "mute"),
    (BAN, "ban"),
    (UNMUTE, "unmute"),
    (SERVER_UNMUTE, "sunmute"),
    (UNBAN, "unban"),
    (SERVER_UNBAN, "sunban"),
    (ALERT, ""),
    (START_SHUTDOWN, ""),
    (ABORT_SHUTDOWN, ""),
    (WARN, "warn"),
];

fn help_string(id: i32) -> &'static str {
    match id {
        HELP => "HelpHelp",
        SHOW_TEAM => "ShowTeamHelp",
        WHISPER => "WhisperHelp",
        BLOCK => "BlockHelp",
        IGNORE => "IgnoreHelp",
        REPLY => "ReplyHelp",
        EMOTE => "EmoteHelp",
        AWAY => "AwayHelp",
        CLEAR => "ClearHelp",
        INVITE => "InviteHelp",
        UNINVITE => "UninviteHelp",
        MUTE => "MuteHelp",
        UNMUTE => "UnmuteHelp",
        BAN => "BanHelp",
        UNBAN => "UnbanHelp",
        MODERATOR => "ModeratorHelp",
        SERVER_MUTE => "ServerMuteHelp",
        SERVER_UNMUTE => "ServerUnmuteHelp",
        SERVER_BAN => "ServerBanHelp",
        SERVER_UNBAN => "ServerUnbanHelp",
        ALERT => "AlertHelp",
        WARN => "WarnHelp",
        _ => panic!("no help for {id}"),
    }
}

// (id, name, flags, game captain, chat captain), in id order (the client map's)
const CLIENTS: &[(u16, &str, u32, bool, bool)] = &[
    (1, "Alice", 0, false, false),
    (2, "alice2", 0, false, false),
    (3, "Bob", 1, true, false),
    (4, "Bobby", 0x20, false, true),
    (5, "Carl Jr", 0, false, false),
    (6, "\u{e9}mile", 0x21, true, true),
    (7, "\u{263a}", 0, false, false),
    (8, "Dave", 0, false, false),
    (9, "dave", 0, false, false),
];

const INPUTS: &[&str] = &[
    "",
    "hello",
    "   ",
    " x",
    "/",
    "/ ",
    "/nosuch",
    "/W Alice hi there",
    "/w alice",
    "/w alice ",
    "/w al hi",
    "/w ali hi",
    "/w Bob hi",
    "/w bo hi",
    "/w \"Carl Jr\" yo",
    "/w \"Carl Jr yo",
    "/w Carl",
    "/tell \u{e9}mile salut",
    "/w \u{c9}MILE x",
    "/w \u{263a} ok",
    "/w dave x",
    "/w DAVE x",
    "/w Dav x",
    "/whisper",
    "/e waves",
    "/me",
    "/em  ",
    "/r",
    "/r hey you",
    "/reply   ",
    "/i",
    "/i Bob",
    "/i \"Bob\"",
    "/ignore Bo",
    "/i B",
    "/block Bobby",
    "/block",
    "/block x",
    "/away",
    "/afk now",
    "/invite Bob",
    "/invite Bob come",
    "/uninvite Bob",
    "/cls",
    "/?",
    "/h extra",
    "/team",
    "/mod",
    "/smute Bob",
    "/smute Bob 10",
    "/smute Bob 10m",
    "/smute Bob 2h being rude",
    "/sban Bob 1d",
    "/sban Bob 3s",
    "/sban Bob x",
    "/sban Bob 0s",
    "/sban Bob INFINITE reason",
    "/sban Bob infinite",
    "/mute Bob 5M",
    "/ban Bob -1h",
    "/ban Bob 99999999d",
    "/ban Bob 10\u{e9}",
    "/unmute",
    "/unmute Bob",
    "/unmute Bob  later  ",
    "/sunmute Bob",
    "/unban Bob",
    "/sunban Bob",
    "/alert everyone",
    "/warn",
    "/warn Bob",
    "/warn Bob stop",
    "/startshutdown 5m",
    "/abortshutdown",
    ":smile",
    ": ",
    ":",
    "/W  \"Alice\"   two  spaces  ",
    "/w \"\" x",
    "/w \"Alice\"x",
    "\t/w Alice x",
    "/\tw Alice x",
    "/w\tAlice x",
    "/i \"x",
    "/i ab",
    "/i a ",
    "/r \"quoted\"",
    "/unmute \"Bob\" \"q\"",
    "/unmute B",
];

fn w(s: &str) -> Vec<u32> {
    s.chars().map(u32::from).collect()
}

fn units(t: &[u32]) -> String {
    if t.is_empty() {
        return "-".into();
    }
    t.iter()
        .map(|&c| {
            if c > 0x20 && c < 0x7f && c != u32::from(b'%') && c != u32::from(b'|') {
                char::from_u32(c).unwrap().to_string()
            } else {
                format!("%{c:x};")
            }
        })
        .collect()
}

/// Every (name, id) in registration order.
type Names = Vec<(Vec<u32>, i32)>;
/// Each id's display string.
type Display = Vec<(i32, Vec<u32>)>;

/// The command tables: every (name, id) in registration order, and each id's display string.
fn tables() -> (Names, Display) {
    let mut names = Vec::new();
    let mut display: Display = Vec::new();
    for &(id, list) in COMMANDS {
        let parts: Vec<String> = list.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
        let parts = if parts.is_empty() { vec![command_name(id).to_str().unwrap().to_string()] } else { parts };
        for p in parts {
            let p = w(&p);
            if !names.iter().any(|(n, _): &(Vec<u32>, i32)| *n == p) {
                names.push((p.clone(), id));
            }
            if !display.iter().any(|(i, _)| *i == id) {
                display.push((id, p));
            }
        }
    }
    (names, display)
}

fn lookup(names: &[(Vec<u32>, i32)], word: &[u32]) -> Option<i32> {
    let up = |t: &[u32]| t.iter().map(|&c| CChat.towupper(c)).collect::<Vec<_>>();
    names.iter().find(|(n, _)| up(n) == up(word)).map(|&(_, id)| id)
}

fn run(pass: &str, threshold: i32, colon: bool, prefix: char, with_clients: bool, out: &mut Vec<String>) {
    let (names, _) = tables();
    let clients: Vec<Vec<u32>> = CLIENTS.iter().map(|c| w(c.1)).collect();
    let reply = w("Bob");
    let mut command = -1; // the driver's start (the constructor leaves it unset)
    let mut duration = 0u32;
    for (i, input) in INPUTS.iter().enumerate() {
        let text = w(input);
        let mut error = 0;
        let mut target: Option<usize> = None;
        let mut target_name: Vec<u32> = Vec::new();
        let mut out_text = w("~");
        let mut invitation = false;
        let ok;
        match handle_input(&text, prefix as i32, colon, with_clients, &CChat) {
            Input::NoClients => {
                error = 6;
                ok = false;
            }
            Input::Emote { text: t, ok: o } => {
                command = EMOTE;
                out_text = t;
                if !o {
                    error = 5;
                }
                ok = o;
            }
            Input::Broadcast { ok: o } => {
                command = BROADCAST;
                if o {
                    out_text = text.clone();
                } else {
                    error = 5;
                }
                ok = o;
            }
            Input::Command => {
                let mut pos = 1;
                let word = get_token(&text, &mut pos, true, false, &CChat);
                let o = parse_command(&text, pos, lookup(&names, &word), &reply, &clients, threshold, &CChat);
                ok = o.ok;
                error = o.error;
                command = o.command;
                if let Some(n) = o.target_name {
                    target_name = n;
                }
                if let Some(t) = o.target {
                    target = t;
                }
                if let Some(t) = o.text {
                    out_text = t;
                }
                if let Some(d) = o.duration {
                    duration = d;
                }
                if let Some(v) = o.invitation {
                    invitation = v;
                }
            }
        }
        let target = target.map_or(-1, |t| i32::from(CLIENTS[t].0));
        out.push(format!(
            "{pass} i{i:02} r={} err={error} cmd={command} name={} target={target} text={} dur={duration} inv={}",
            u8::from(ok),
            units(&target_name),
            units(&out_text),
            u8::from(invitation)
        ));
    }
}

fn run_tables(out: &mut Vec<String>) {
    let (_, display) = tables();
    for id in 0..=26 {
        let s = display.iter().find(|(i, _)| *i == id).map(|(_, s)| s.clone()).unwrap_or_default();
        out.push(format!("command {id} name={} string={}", command_name(id).to_str().unwrap(), units(&s)));
    }
    let help = |flags: u32, client: Option<&(u16, &str, u32, bool, bool)>| {
        let (moderator, room_captain, game_captain, admin) = match client {
            Some(&(_, _, f, game, chat)) => {
                (f & 1 != 0, if (flags >> 1) & 1 != 0 { game } else { chat }, game, f & 0x20 != 0)
            }
            None => (false, false, false, false),
        };
        let mut s = String::from("Header<n>");
        for id in help_commands(flags, moderator, room_captain, game_captain, admin) {
            s += help_string(id);
            s += "<n>";
        }
        s
    };
    for flags in [0u32, 2, 8, 10, 0x0f] {
        for id in 0..=10u16 {
            let client = CLIENTS.iter().find(|c| c.0 == id);
            out.push(format!("help flags={flags} client={id} {}", help(flags, client)));
        }
    }
    out.push(format!("help nolist {}", help(0, None)));
}

#[test]
fn every_input_and_table_matches_the_cpp() {
    let mut got = Vec::new();
    run("t2", 2, false, '/', true, &mut got);
    run("t3", 3, true, '/', true, &mut got);
    run("t1", 1, false, '!', true, &mut got);
    run("none", 2, false, '/', false, &mut got);
    run_tables(&mut got);
    let want: Vec<&str> = GOLDEN.lines().filter(|l| !l.starts_with("state ")).collect();
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(&want) {
        assert_eq!(g, w);
    }
}

#[test]
fn durations_and_matches() {
    let c = CChat;
    let names = vec![w("Ann"), w("Anna"), w("bob")];
    assert_eq!(find_client(&w("ann"), &names, &c), (3, Some(0)));
    assert_eq!(find_client(&w("an"), &names, &c), (1, None));
    assert_eq!(find_client(&w("BO"), &names, &c), (2, Some(2)));
    assert_eq!(find_client(&w("x"), &names, &c), (0, None));
    assert_eq!(rest_of_line(&w("  a"), 0, &c), Vec::<u32>::new());
    assert_eq!(rest_of_line(&w("  ab  "), 0, &c), w("ab"));
    assert_eq!(rest_of_line(&w(" \"q r\" s"), 0, &c), w("q r"));
    let o = parse_command(&w("/smute bob 2h x"), 6, Some(SERVER_MUTE), &[], &names, 2, &c);
    // a rest of one character reads as empty (the original's)
    assert_eq!((o.ok, o.duration, o.text), (true, Some(7200), Some(Vec::new())));
    assert_eq!(c.atoi(b" -12x"), -12);
    assert_eq!(c.atoi(b"99999999999"), i32::MAX);
}

/// The `state` lines (round 17): the parser's object (chatobj.rs) over the driver's sequences, with no reset between
/// inputs, as the C++ class gave them before its move.
#[test]
fn the_parser_object_matches_the_cpp_class() {
    use crate::chatobj::{EeWonChatParser, EeWonChatParserNumber as N, EeWonChatParserText as T};
    let mut p = EeWonChatParser::new();
    for &(id, list) in COMMANDS {
        let parts: Vec<String> = list.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
        let parts = if parts.is_empty() { vec![command_name(id).to_str().unwrap().to_string()] } else { parts };
        for name in parts {
            p.add_command(&w(&name), id);
        }
    }
    p.add_command(&w("W"), 99);
    p.add_command(&w(""), 5);
    p.add_command(&w("zap"), 2);
    p.add_command(&w("Foo"), 40);
    p.add_command(&w("BAR"), 40);
    p.add_command(&w(command_name(3).to_str().unwrap()), 3);
    let mut got = Vec::new();
    for id in (0..=41).chain([99]) {
        got.push(format!("state command {id} string={}", units(p.command_string(id))));
    }
    p.set_number(N::Command, -1);
    p.set_number(N::Invitation, 0);
    let clients: Vec<Vec<u32>> = CLIENTS.iter().map(|c| w(c.1)).collect();
    let seq = [
        "/W Bob hi",
        "/w Bob hi",
        "/zap Bob",
        "/foo",
        "/bar x",
        "hello",
        "/r again",
        "/i",
        "/smute Bob 5m",
        "/smute Bob",
        "/invite Bob",
        "/nosuch",
        ":wave",
        "/e",
        "/w nobody x",
        "/w al x",
        "/block Bobby",
    ];
    let mut has_list = false;
    for pass in 0..4 {
        if pass == 1 {
            has_list = true;
            p.set_number(N::RoomFlags, 2);
        }
        if pass == 2 {
            p.set_number(N::AllowColonEmote, 1);
            p.set_number(N::MatchThreshold, 3);
            p.set_text(T::Input, w("Alice"));
        }
        if pass == 3 {
            has_list = false;
            p.set_number(N::RoomFlags, 8);
            p.set_number(N::Prefix, i64::from(b'!'));
        }
        let names: &[Vec<u32>] = if has_list { &clients } else { &[] };
        for (i, input) in seq.iter().enumerate() {
            let (ok, target) = p.handle_input(&w(input), names, has_list);
            let target = target.map_or(-1, |t| i32::from(CLIENTS[t].0));
            got.push(format!(
                "state p{pass} s{i:02} r={} err={} cmd={} name={} target={target} text={} dur={} inv={}",
                u8::from(ok),
                p.number(N::Error),
                p.number(N::Command),
                units(p.text(T::TargetName)),
                units(p.text(T::Text)),
                p.number(N::Duration),
                p.number(N::Invitation)
            ));
        }
        got.push(format!(
            "state p{pass} flags={} prefix={} clients={}",
            p.number(N::RoomFlags),
            p.number(N::Prefix),
            if has_list { CLIENTS.len() as i32 } else { -1 }
        ));
    }
    for (i, name) in ["Alice", "alice", "al", "Ali", "bob", "Bo", "x", "", "Dave", "dav"].iter().enumerate() {
        let (m, found) = find_client(&w(name), &clients, &CChat);
        let id = found.map_or(-1, |t| i32::from(CLIENTS[t].0));
        got.push(format!("state find {i} match={m} id={id}"));
    }
    let want: Vec<&str> = GOLDEN.lines().filter(|l| l.starts_with("state ")).collect();
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(&want) {
        assert_eq!(g, w);
    }
}

/// `LobbySplitDuration`: seconds as a count and a unit (0/1 minute(s), 2/3 hour(s), 4/5 day(s), 6 none), rounded up
/// or down.
fn split_duration(seconds: u32, round_up: bool) -> (u8, u32) {
    if seconds == 0 {
        return (6, 0);
    }
    if round_up {
        if seconds <= 60 {
            return (0, 1);
        }
        if seconds <= 3540 {
            return (1, seconds / 60 + !seconds.is_multiple_of(60) as u32);
        }
        if seconds <= 3600 {
            return (2, 1);
        }
        if seconds <= 82800 {
            return (3, seconds / 3600 + !seconds.is_multiple_of(3600) as u32);
        }
        if seconds <= 86400 {
            return (4, 1);
        }
        return (5, seconds / 86400 + !seconds.is_multiple_of(86400) as u32);
    }
    if seconds < 120 {
        return (0, 1);
    }
    if seconds < 3600 {
        return (1, seconds / 60);
    }
    if seconds < 7200 {
        return (2, 1);
    }
    if seconds < 86400 {
        return (3, seconds / 3600);
    }
    if seconds < 172800 {
        return (4, 1);
    }
    (5, seconds / 86400)
}

#[test]
fn a_duration_splits_into_its_unit_rounded_up_or_down() {
    assert_eq!(split_duration(0, true), (6, 0));
    assert_eq!(split_duration(60, true), (0, 1));
    assert_eq!(split_duration(61, true), (1, 2));
    assert_eq!(split_duration(3540, true), (1, 59));
    assert_eq!(split_duration(3541, true), (2, 1));
    assert_eq!(split_duration(3601, true), (3, 2));
    assert_eq!(split_duration(86401, true), (5, 2));
    assert_eq!(split_duration(119, false), (0, 1));
    assert_eq!(split_duration(3599, false), (1, 59));
    assert_eq!(split_duration(7199, false), (2, 1));
    assert_eq!(split_duration(86399, false), (3, 23));
    assert_eq!(split_duration(172799, false), (4, 1));
    assert_eq!(split_duration(172800, false), (5, 2));
}
