use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

// ---- a scripted host for the unit tests: answers from a closure, every op recorded

type Answer = Box<dyn Fn(Op, [isize; 5]) -> isize>;

thread_local! {
    static SCRIPT: RefCell<Option<Answer>> = const { RefCell::new(None) };
    static MADE: RefCell<Vec<(Op, [isize; 5])>> = const { RefCell::new(Vec::new()) };
}

fn script_host(_obj: *mut c_void, op: Op, a: isize, b: isize, c: isize, d: isize, e: isize) -> isize {
    MADE.with(|m| m.borrow_mut().push((op, [a, b, c, d, e])));
    SCRIPT.with(|s| s.borrow().as_ref().map_or(0, |f| f(op, [a, b, c, d, e])))
}

fn with_script(f: Answer) -> RouteLogicRef {
    SCRIPT.with(|s| *s.borrow_mut() = Some(f));
    MADE.with(|m| m.borrow_mut().clear());
    RouteLogicRef::new(std::ptr::null_mut(), script_host)
}

fn made(op: Op) -> Vec<[isize; 5]> {
    MADE.with(|m| m.borrow().iter().filter(|(o, _)| *o == op).map(|(_, v)| *v).collect())
}

fn nexts() -> isize {
    MADE.with(|m| m.borrow().iter().filter(|(o, x)| *o == Op::GameList && x[0] == 4).count() as isize)
}

#[test]
fn a_new_logic_holds_nothing() {
    let lg = with_script(Box::new(|_, _| 0));
    for i in 0..10 {
        assert_eq!(lg.call(Call::Field, i, 0), 0, "field {i}");
    }
    lg.release_all();
    assert!(MADE.with(|m| m.borrow().is_empty()), "nothing held, nothing given back");
}

#[test]
fn quick_play_ranks_are_cut_to_16_bits() {
    // the original's multimap<unsigned short, LobbyGame*>: a rank of 30000 + a ping of 40000 wraps below a rank of
    // 20000, and the first of equal ranks wins
    let lg = with_script(Box::new(|op, v| match op {
        Op::ConfigPingCeiling => 0xf000,
        Op::GameList if v[0] == 3 => (nexts() < 3) as isize,
        Op::GameList if v[0] == 4 => 0x5000 + 0x10 * nexts(),
        Op::GameNum => match (v[0], v[1]) {
            (_, GM_CAN_JOIN) => 1,
            (0x5010, GM_PING) => 100,
            (0x5010, GM_SKILL) => 4, // one below the wanted 5: 20000 + 100
            (0x5020, GM_PING) => 40000,
            (0x5020, GM_SKILL) => 6, // one above: 30000 + 40000 = 70000, as 16 bits 4464
            (0x5030, GM_PING) => 40000,
            (0x5030, GM_SKILL) => 6, // the same rank again: the first stays
            _ => 0,
        },
        _ => 0,
    }));
    assert_eq!(lg.select_game(5, 0xffff), 0x5020);
    assert!(made(Op::PingGame).is_empty());
}

#[test]
fn a_moved_reference_is_released_before_the_new_one_is_taken() {
    let lg = with_script(Box::new(|_, _| 0));
    lg.assign(&lg.current, 0x1000);
    lg.assign(&lg.current, 0x1000);
    lg.assign(&lg.current, 0x1010);
    let ops: Vec<(Op, isize)> = MADE.with(|m| m.borrow().iter().map(|(o, v)| (*o, v[0])).collect());
    assert_eq!(ops, [(Op::AddRef, 0x1000), (Op::Release, 0x1000), (Op::AddRef, 0x1010)]);
    lg.release_all();
}

// ---- the replay of golden_routelogic.txt (won_routelogic_test --print): the calls run on the Rust object, every op
// it makes must be the recorded one, and its answer is the recorded one.

#[derive(Default)]
struct Replay {
    lines: Vec<String>,
    at: usize,
    refs: BTreeMap<isize, i32>,
    depth: i32,
    logic: Option<RouteLogicRef>,
}

thread_local! {
    static R: RefCell<Replay> = RefCell::new(Replay::default());
}

fn peek() -> String {
    R.with(|r| {
        let r = r.borrow();
        r.lines.get(r.at).cloned().unwrap_or_default()
    })
}

/// The next recorded line, which must start with `head`; the text after " = ".
fn expect(head: &str) -> String {
    R.with(|r| {
        let mut r = r.borrow_mut();
        let line = r.lines.get(r.at).cloned().unwrap_or_default();
        r.at += 1;
        assert!(line.starts_with(head), "line {}: expected '{line}', made '{head}'", r.at);
        line.split_once(" = ").map(|x| x.1.to_string()).unwrap_or_default()
    })
}

fn add_ref(h: isize, by: i32) {
    R.with(|r| *r.borrow_mut().refs.entry(h).or_default() += by);
}

fn numbers(s: &str) -> Vec<i64> {
    s.split(' ').filter(|t| !t.is_empty()).map(|t| t.parse().unwrap()).collect()
}

fn call_logic(c: u32, a: isize, b: isize) -> isize {
    let lg = R.with(|r| r.borrow().logic.clone().unwrap());
    // Only the frozen transcript encodes actions as a widget envelope.
    let call = match c {
        19 => {
            match b {
                100002 => lg.accept_client(a),
                100005 => lg.client_action(a),
                100011 => lg.create_room(a),
                100012 => lg.chat_input(lg.event_num(a, E_COMPONENT)),
                100015 => lg.friend_action(a),
                100028 => lg.join_room(a),
                100026 => lg.join_friends_room(a),
                100031 => lg.jump_to_room(a),
                100042 => lg.handle_query_server_groups(a),
                100043 => lg.quick_play(a),
                7 => {}
                _ => panic!("unknown archived routing event {b}"),
            }
            return 0;
        }
        1 => Call::HostGame,
        2 => Call::JoinGame,
        3 => Call::ClientList,
        4 => Call::MyClient,
        5 => Call::SendToCaptain,
        6 => Call::BroadcastToGame,
        7 => Call::SendToClient,
        8 => Call::Advertise,
        9 => Call::RemoveAdvertisement,
        10 => Call::KickClient,
        11 => Call::SetGameInProgress,
        12 => Call::Reset,
        13 => Call::LeaveGame,
        14 => Call::Suspend,
        15 => Call::Resume,
        16 => Call::Logout,
        17 => Call::EnterInternet,
        18 => Call::Control,
        20 => Call::Notify,
        21 => Call::UserStatusDone,
        22 => Call::GroupsDone,
        23 => Call::ConnectionClosed,
        24 => Call::Field,
        _ => panic!("unknown archived routing call {c}"),
    };
    lg.call(call, a, b)
}

/// One recorded "call" line made and its "ret" checked.
fn replay_call() {
    let line = peek();
    expect("call ");
    let v = numbers(&line[5..]);
    let r = call_logic(v[0] as u32, v[1] as isize, v[2] as isize);
    expect(&format!("ret {r}"));
}

fn ids<T: ToString + Copy>(p: isize, n: isize) -> String {
    if n == 0 {
        return String::new();
    }
    // SAFETY: the op's n values at p
    let v = unsafe { std::slice::from_raw_parts(p as *const T, n as usize) };
    v.iter().map(|x| format!(" {}", x.to_string())).collect()
}

fn host(_obj: *mut c_void, op: Op, a: isize, b: isize, c: isize, d: isize, e: isize) -> isize {
    let n = op as u32;
    let r = match op {
        Op::AddRef => {
            add_ref(a, 1);
            return 0;
        }
        Op::Release | Op::TextFree | Op::ListFree => {
            add_ref(a, -1);
            return 0;
        }
        Op::BadUserIds | Op::StatusOpMap => {
            let (sink, shown) = if op == Op::BadUserIds { (a, 0) } else { (b, a) };
            let ans = numbers(&expect(&format!("op {n} {shown} = ")));
            for v in &ans[1..] {
                // SAFETY: the op's sink
                unsafe { ee_won_routelogic_push(sink as *mut c_void, *v as u64) };
            }
            return 0;
        }
        Op::StatusOpSetMap => {
            expect(&format!("op {n} {a} 0 0 [{} ]", ids::<u32>(b, c)));
            return 0;
        }
        Op::ConnSendChatTo => {
            expect(&format!("op {n} {a} {b} {c} [{} ]", ids::<u16>(e, d)));
            return 0;
        }
        Op::GroupSetCaptain => {
            let v = numbers(&expect(&format!("op {n} {a} {b} = ")));
            // SAFETY: the op's out value
            unsafe { *(c as *mut isize) = v[1] as isize };
            return v[0] as isize;
        }
        Op::GameList if a == 8 => {
            let v = numbers(&expect(&format!("op {n} {a} {b} = ")));
            // SAFETY: the op's out value
            unsafe { *(c as *mut bool) = v[1] != 0 };
            return v[0] as isize;
        }
        Op::RDataObjects | Op::DirEntities => {
            let v = numbers(&expect(&format!("op {n} {a} = ")));
            // SAFETY: the op's out value
            unsafe { *(b as *mut isize) = v[1] as isize };
            add_ref(v[0] as isize, 1);
            return v[0] as isize;
        }
        Op::UserIdLookup => {
            let v = numbers(&expect(&format!("op {n} {a} {b} = ")));
            // SAFETY: the op's out value
            unsafe { *(c as *mut i32) = v[1] as i32 };
            return v[0] as isize;
        }
        _ => expect(&format!("op {n} {a} {b} {c} {d} {e} = ")).parse::<isize>().unwrap(),
    };
    let made = match op {
        Op::AsyncOpNew
        | Op::RNew
        | Op::ConnNew
        | Op::ConnectOpNew
        | Op::StatusOpNew
        | Op::GameCreate
        | Op::ServerRemoveGroup
        | Op::ServerRemoveClient
        | Op::ServerRemoveClientFromGroup
        | Op::RoomDirServers
        | Op::DirOpRun
        | Op::GameText
        | Op::DialogText
        | Op::ParserText
        | Op::IterNew => true,
        Op::GameList => a == 7,
        _ => false,
    };
    if made && r != 0 {
        add_ref(r, 1);
    }
    let modal = matches!(op, Op::DialogDo | Op::RunWithStatus | Op::YesNo | Op::MessageBox | Op::ErrorDialog);
    if modal && R.with(|x| x.borrow().depth) == 0 && peek() == "reenter" {
        expect("reenter");
        R.with(|x| x.borrow_mut().depth += 1);
        replay_call();
        R.with(|x| x.borrow_mut().depth -= 1);
    }
    r
}

fn replay(lines: &[String]) {
    R.with(|r| *r.borrow_mut() = Replay { lines: lines.to_vec(), ..Replay::default() });
    let lg = RouteLogicRef::new(0x7700 as *mut c_void, host);
    R.with(|r| r.borrow_mut().logic = Some(lg.clone()));
    while peek().starts_with("call ") {
        replay_call();
    }
    let mut fields = String::from("fields");
    for i in 0..10 {
        fields += &format!(" {}", call_logic(Call::Field as u32, i, 0));
    }
    expect(&fields);
    expect("free");
    lg.free();
    let refs = R.with(|r| r.borrow().refs.clone());
    for (h, n) in refs {
        if n != 0 {
            expect(&format!("refs {h} {n}"));
        }
    }
    let left = peek();
    assert!(left.is_empty(), "unreplayed: {left}");
}

#[test]
fn replays_the_golden() {
    let text = include_str!("golden_routelogic.txt");
    let mut seqs: Vec<Vec<String>> = Vec::new();
    let mut retired = [0; 2];
    for line in text.lines() {
        // The iced sidebar replaces RoomDialog. Keep every routing sequence, including
        // the exact connect, join and leave operations surrounding the two GUI calls.
        let gui = match line {
            "op 155 3 0 0 0 0 = 1" | "op 155 3 0 0 0 0 = 0" => Some(0),
            "op 156 0 0 0 0 0 = 0" => Some(1),
            _ => None,
        };
        if let Some(i) = gui {
            retired[i] += 1;
            continue;
        }
        if line.starts_with("seq ") {
            seqs.push(Vec::new());
        } else {
            seqs.last_mut().unwrap().push(line.to_string());
        }
    }
    assert_eq!(retired, [24, 17]);
    assert!(seqs.len() > 100, "{} sequences", seqs.len());
    for s in &seqs {
        replay(s);
    }
}

/// The original RoutingLogic.cpp cases' requests, recorded over the C++ helpers by won_routeconn_req_test (retired in
/// R6 WON lobby and network round 46: this replay is their check), replayed through `conn_request`: the same kind and values, or none for the host's ops.
#[test]
fn replays_the_connection_requests() {
    let text = include_str!("golden_routeconn.txt");
    let mut n = 0;
    for line in text.lines() {
        let field = |k: &str| -> &str {
            line.split(' ').find_map(|t| t.strip_prefix(k)).unwrap_or_else(|| panic!("{k} in {line}"))
        };
        let num = |k: &str| field(k).parse::<i64>().unwrap();
        let op_n = num("op=") as u32;
        // SAFETY: the driver prints ops of this enum
        let op: Op = unsafe { std::mem::transmute::<u32, Op>(op_n) };
        let texts: Vec<Vec<u32>> = field("texts=")
            .split(',')
            .map(|t| {
                t.as_bytes()
                    .chunks(4)
                    .map(|c| u32::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
                    .collect()
            })
            .collect();
        let ids: Vec<u16> = field("ids=").split(',').filter(|t| !t.is_empty()).map(|t| t.parse().unwrap()).collect();
        let mut g = [0x1000, num("b=") as isize, num("c=") as isize, num("d=") as isize, num("e=") as isize];
        if op == Op::ConnSendChatTo {
            g[3] = ids.len() as isize;
            g[4] = ids.as_ptr() as isize;
        }
        let read = |p: isize| utf16le(&texts[(p - 1) as usize]);
        let got = conn_request(op, g, &read);
        let made = num("made=") == 1;
        assert_eq!(got.is_some(), made, "{line}");
        let kind = num("kind=") as i32;
        let want: Vec<(i64, String)> = line
            .split(" kind=")
            .nth(1)
            .unwrap()
            .split(' ')
            .skip(1)
            .take_while(|t| !t.starts_with("made="))
            .map(|t| {
                let (a, b) = t.split_once(':').unwrap();
                (a.parse().unwrap(), b.to_string())
            })
            .collect();
        if let Some((k, values)) = got {
            assert_eq!(k, kind, "{line}");
            let have: Vec<(i64, String)> =
                values.iter().map(|v| (v.num, v.bytes.iter().map(|b| format!("{b:02x}")).collect())).collect();
            assert_eq!(have, want, "{line}");
        } else {
            assert_eq!(kind, -1, "{line}");
        }
        n += 1;
    }
    assert!(n > 60, "{n} lines");
}

#[test]
fn selected_player_actions_use_the_connected_server_and_skip_local_or_missing_clients() {
    use crate::lanview::InternetPlayerAction::{AddFriend, Ignore};
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::ServerNum if v[1] == S_MY_CLIENT => 7,
        Op::ClientNum if v[1] == C_WON_ID => 101,
        Op::ClientNum if v[1] == C_FRIEND => isize::from(v[0] == 9),
        _ => 0,
    }));
    lg.selected_player_action(8, Ignore(true));
    lg.current.set(1);
    for c in [0, 7] {
        lg.selected_player_action(c, Ignore(true));
        lg.selected_player_action(c, AddFriend);
    }
    lg.selected_player_action(9, AddFriend);
    assert!(made(Op::SetIgnored).is_empty());
    assert!(made(Op::AddFriendOfClient).is_empty());
    lg.selected_player_action(8, Ignore(true));
    lg.selected_player_action(8, Ignore(false));
    lg.selected_player_action(8, AddFriend);
    assert_eq!(made(Op::SetIgnored), [[8, 1, 0, 0, 0], [8, 0, 0, 0, 0]]);
    assert_eq!(made(Op::AddFriendOfClient), [[8, 0, 0, 0, 0]]);
    lg.current.set(0);
}

#[test]
fn server_preview_skips_connected_busy_and_recent_servers() {
    let lg = with_script(Box::new(|op, v| match op {
        Op::Now => 100,
        Op::ServerNum => match (v[0], v[1]) {
            (1, S_CONNECTED) | (2, S_QUERYING) => 1,
            (3, S_LAST_PING) => 71,
            (4, S_LAST_PING) => 70,
            _ => 0,
        },
        _ => 0,
    }));
    for server in 0..=4 {
        lg.query_server_groups(server);
    }
    assert_eq!(made(Op::GroupQueryRun), [[4, 0, 0, 0, 0]]);
    assert_eq!(made(Op::ServerDo), [[4, 4, 0, 0, 0], [4, 5, 1, 0, 0], [4, 6, 100, 0, 0]]);
}

#[test]
fn late_server_preview_cannot_replace_joined_or_joining_groups() {
    let lg = with_script(Box::new(|op, v| match op {
        Op::LobbyServerList => 1,
        Op::ServerListFind => v[1],
        _ => 0,
    }));
    lg.current.set(11);
    lg.pending.set(12);
    for op in 11..=13 {
        lg.query_server_groups_done(op, true);
    }
    assert_eq!(made(Op::SyncGroupsOfQuery), [[13, 13, 0, 0, 0]]);
    assert_eq!(made(Op::ServerDo), [[11, 5, 0, 0, 0], [12, 5, 0, 0, 0], [13, 5, 0, 0, 0]]);
    lg.current.set(0);
    lg.pending.set(0);
}

#[test]
fn pending_room_change_cannot_be_replaced_by_another_row_click() {
    let lg = with_script(Box::new(|_, _| panic!("second join reached the host")));
    lg.pending.set(8);
    lg.join_selected_room(8, 45);
    lg.join_server_room(12);
    lg.query_server_groups(12);
    lg.refresh_rooms();
    assert_eq!(lg.pending.get(), 8);
    lg.pending.set(0);
}

#[test]
fn internet_chat_sends_one_room_or_one_whisper_request_only_while_joined() {
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::GroupNum if v[1] == G_ID => 5,
        Op::ServerClient if v[1] == 0x4007 => 8,
        Op::ConnSendChat => {
            let units = crate::lobbytext::units(crate::lobbytext::of(v[1]));
            assert_eq!(
                utf16le(&units),
                ee_won_net::text::utf16_to_le_bytes(&"Hi 🌍".encode_utf16().collect::<Vec<_>>())
            );
            0
        }
        _ => 0,
    }));
    lg.send_chat_line("offline", None);
    lg.current.set(1);
    lg.send_chat_line("no room", None);
    lg.set_chat_room(2);
    lg.send_chat_line("   ", None);
    lg.send_chat_line("invalid whisper", Some(5));
    lg.send_chat_line("stale whisper", Some(0x4008));
    lg.pending.set(3);
    lg.send_chat_line("moving", None);
    lg.pending.set(0);
    lg.send_chat_line("Hi 🌍", None);
    lg.send_chat_line("Hi 🌍", Some(0x4007));
    let requests = made(Op::ConnSendChat).into_iter().map(|v| (v[0], v[2], v[3])).collect::<Vec<_>>();
    assert_eq!(requests, [(44, 0, 5), (44, 4, 0x4007)]);
    lg.release_all();
}

#[test]
fn internet_chat_keeps_only_lobby_lines_and_whispers_until_the_room_changes() {
    use crate::lanview::InternetChatChannel::*;
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_MY_CLIENT => 7,
        _ => 0,
    }));
    lg.current.set(9);
    let push = |spec, flags, sender, target, id: u16| {
        lg.record_chat(spec, flags, sender, (target != 0).then_some(target), id.to_string(), |c| c.to_string());
    };
    push(5, 0, 7, 0, 0);
    lg.set_chat_room(1);
    push(6, 0, 7, 0, 1);
    push(0x16, 0x100, 7, 0, 2);
    push(4, 4, 7, 0, 3);
    push(4, 4, 8, 9, 3);
    assert!(lg.chat_lines().is_empty());
    push(5, 0, 8, 0, 4);
    push(4, 4, 7, 8, 5);
    push(4, 4, 8, 7, 6);
    lg.set_chat_room(1);
    let lines = lg.chat_lines();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0].channel, Room);
    assert_eq!(lines[1].channel, OutgoingWhisper("8".into()));
    assert_eq!(lines[2].channel, IncomingWhisper);
    assert_eq!(lines[2].sender, "8");
    for i in 7..207 {
        push(5, 0, 8, 0, i);
    }
    assert_eq!(lg.chat_lines().len(), 200);
    assert_eq!(lg.chat_lines()[0].text, "7");
    lg.set_chat_room(2);
    assert!(lg.chat_lines().is_empty());
    push(5, 0, 8, 0, 0);
    lg.release_all();
    assert!(lg.chat_lines().is_empty());
}

#[test]
fn peer_chat_rejects_other_rooms_and_filtered_senders_before_the_ui_event() {
    let lg = with_script(Box::new(|op, v| match op {
        Op::RRecipient => match v[0] {
            1 => 6,
            2 => 0x4007,
            _ => 5,
        },
        Op::RNum if v[1] == EE_WON_RTF_CLIENT_ID as isize => 0x4010 + v[0],
        Op::RNum if v[1] == EE_WON_RTF_FLAGS16 as isize && v[0] == 2 => 4,
        Op::ServerClient => v[1],
        Op::ServerNum if v[1] == S_MY_CLIENT_ID => 0x4007,
        Op::ClientNum if v[1] == C_ID => v[0],
        Op::ClientNum if v[1] == C_IGNORED => isize::from(v[0] == 0x4013),
        Op::ClientNum if v[1] == C_BLOCKED => isize::from(v[0] == 0x4014),
        Op::GroupNum if v[1] == G_ID => 5,
        _ => 0,
    }));
    lg.current.set(9);
    lg.set_chat_room(1);
    lg.peer_chat(0, 8);
    for r in 0..5 {
        lg.peer_chat(r, 9);
    }
    assert_eq!(made(Op::EvRecvChat), [[5, 0, 0x4010, 0, 0], [4, 4, 0x4012, 2, 0x4007]]);
    lg.release_all();
}

#[test]
fn room_creation_needs_valid_fields_and_an_idle_server() {
    let lg = with_script(Box::new(|_, _| panic!("invalid room request reached routing")));
    lg.create_current_room("Offline", None);
    lg.current.set(8);
    lg.create_current_room(" ", None);
    lg.create_current_room("Room", Some(" "));
    lg.create_current_room("Room", Some(&"z".repeat(25)));
    lg.create_current_room(&"a".repeat(33), None);
    lg.pending.set(8);
    lg.create_current_room("Busy", None);
    lg.pending.set(0);
    lg.current.set(0);
}

#[test]
fn room_creation_uses_routing_without_requesting_a_second_dialog() {
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTED => 1,
        Op::ServerNum if v[1] == S_CONNECTION => 0,
        Op::TextFree => {
            crate::lobbytext::gstring_free(v[0]);
            0
        }
        Op::AddRef | Op::Release => 0,
        _ => panic!("unexpected {op:?}"),
    }));
    lg.current.set(8);
    lg.create_current_room("New Room", Some("test"));
    assert_eq!(made(Op::TextFree).len(), 2);
    assert_eq!(lg.pending.get(), 0);
    lg.release_all();
}

#[test]
fn moderator_input_requires_current_room_and_current_permissions() {
    use crate::lanview::{InternetPlayerAction, Moderation, ModerationKind};
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::ServerNum if v[1] == S_MY_CLIENT => 7,
        Op::ClientNum if v[1] == C_MODERATOR => 1,
        Op::ClientNum if v[1] == C_WON_ID => 101,
        Op::ClientNum if v[1] == C_ID => 0x4008,
        Op::ServerFindByWonId => 8,
        Op::GroupNum if v[1] == G_ID => 5,
        Op::TextFree => {
            crate::lobbytext::gstring_free(v[0]);
            0
        }
        _ => 0,
    }));
    let warn = InternetPlayerAction::Moderate(Moderation {
        kind: ModerationKind::Warn,
        duration_mins: 0,
        comment: "test".into(),
    });
    lg.current.set(1);
    lg.selected_player_action(8, warn.clone());
    lg.set_chat_room(2);
    lg.pending.set(3);
    lg.selected_player_action(8, warn.clone());
    lg.pending.set(0);
    for stale in [7, 9] {
        lg.selected_player_action(stale, warn.clone());
    }
    assert!(made(Op::ConnSendChat).is_empty());
    lg.selected_player_action(8, warn);
    let sent = made(Op::ConnSendChat);
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0][0], sent[0][2], sent[0][3]), (44, 0x10, 0x4008));
    assert!(made(Op::DialogReset).is_empty());
    lg.release_all();
}

#[test]
fn a_regular_room_member_cannot_submit_a_moderator_request() {
    use crate::lanview::{InternetPlayerAction, Moderation, ModerationKind};
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::ServerNum if v[1] == S_MY_CLIENT => 7,
        Op::RNew | Op::ConnSendChat | Op::KickClient => panic!("unauthorized moderator request"),
        _ => 0,
    }));
    lg.current.set(1);
    lg.set_chat_room(2);
    lg.selected_player_action(
        8,
        InternetPlayerAction::Moderate(Moderation {
            kind: ModerationKind::Ban,
            duration_mins: 60,
            comment: String::new(),
        }),
    );
    lg.release_all();
}

#[test]
fn restriction_rows_are_scoped_to_the_query_room_and_list_kind() {
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::ServerNum if v[1] == S_MY_CLIENT => 7,
        Op::ClientNum if v[1] == C_ADMIN => 1,
        Op::GroupNum if v[1] == G_ID => 5,
        _ => 0,
    }));
    lg.current.set(1);
    lg.set_chat_room(2);
    let revision = lg.room_restrictions().revision;
    let row = |user_id| crate::dlgsplit::BadUserRec {
        name: "Duplicate".encode_utf16().collect(),
        user_id,
        expiration: 61,
        comment: "test".encode_utf16().collect(),
    };
    assert!(lg.accept_restrictions(revision, false, vec![row(42), row(0)]));
    assert!(lg.accept_restrictions(revision, true, vec![row(42), row(73)]));
    let rows = lg.restrictions();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].remaining_mins, 2);
    assert_eq!(rows[0].reason, "test");
    lg.pending.set(3);
    lg.remove_restriction(rows[0].key);
    assert!(lg.restrictions().is_empty());
    assert!(made(Op::ConnBanByWonId).is_empty());
    lg.pending.set(0);
    lg.remove_restriction(rows[2].key);
    lg.remove_restriction(rows[2].key);
    assert_eq!(made(Op::ConnMuteByWonId), [[44, 5, 73, 0, 0]]);
    lg.remove_restriction(rows[0].key);
    assert_eq!(made(Op::ConnBanByWonId), [[44, 5, 42, 0, 0]]);
    assert_eq!(lg.restrictions(), rows[1..2]);
    lg.set_chat_room(4);
    assert!(!lg.accept_restrictions(revision, true, vec![row(42)]));
    assert!(lg.restrictions().is_empty());
    lg.remove_restriction(rows[1].key);
    assert_eq!(made(Op::ConnMuteByWonId).len(), 1);
    lg.room_restrictions().server_wide = true;
    let revision = lg.room_restrictions().revision;
    assert!(lg.accept_restrictions(revision, true, vec![row(73)]));
    let key = lg.restrictions()[0].key;
    assert!(key.server_wide);
    lg.remove_restriction(crate::lanview::RestrictionKey { server_wide: false, ..key });
    assert_eq!(lg.restrictions().len(), 1);
    lg.remove_restriction(key);
    assert_eq!(made(Op::ConnMuteByWonId)[1], [44, 65535, 73, 0, 0]);
    lg.release_all();
}

#[test]
fn server_picker_uses_current_directory_order_and_skips_missing_entries() {
    let lg = with_script(Box::new(|op, v| match op {
        Op::ListNum => 3,
        Op::ListAt => [9, 0, 4][v[0] as usize],
        _ => 0,
    }));
    assert_eq!(lg.available_servers().collect::<Vec<_>>(), [9, 4]);
    lg.current.set(9);
    lg.join_server_room(9);
    assert!(made(Op::RNew).is_empty());
    lg.current.set(0);
}

#[test]
fn quick_play_selected_skill_routes_without_a_control_event() {
    use crate::lanview::QuickPlaySkill::*;
    for (skill, wanted) in [(Novice, 1), (Intermediate, 2), (Advanced, 3), (Expert, 4)] {
        let lg = with_script(Box::new(|op, v| match op {
            Op::Lobby if v[0] == L_LEAVE_GAME => 1,
            Op::ConfigPingCeiling => 999,
            Op::GameList if v[0] == 3 => (nexts() < 4) as isize,
            Op::GameList if v[0] == 4 => 0x5000 + nexts(),
            Op::GameNum => match v[1] {
                GM_CAN_JOIN => 1,
                GM_PING => 50,
                GM_SKILL => v[0] - 0x5000,
                _ => 0,
            },
            _ => 0,
        }));
        lg.assign(&lg.current, 0x1000);
        lg.have_game_list.set(true);
        lg.play_skill(skill);
        assert!(made(Op::EventNum).is_empty());
        assert_eq!(made(Op::JoinGame), [[0x5000 + wanted, 0, 0, 0, 0]]);
        lg.release_all();
    }
}

#[test]
fn friends_snapshot_preserves_account_ids_and_hides_anonymous_locations() {
    use crate::lanview::FriendStatus;
    use crate::modelobj::{made_new_friend_held, release};
    let first = made_new_friend_held("Sam".into(), 70001);
    let second = made_new_friend_held("Sam".into(), 70002);
    for friend in [first, second] {
        crate::modelobj::set_text(friend, crate::modelobj::ModelText::FriendLocation, "Rome".into());
    }
    let lg = with_script(Box::new(move |op, v| match op {
        Op::FriendCount => 3,
        Op::FriendAt => [first, 0, second][v[0] as usize],
        Op::FriendNum if v[1] == F_USER_ID => {
            if v[0] == first {
                70001
            } else {
                70002
            }
        }
        Op::FriendNum if v[1] == F_FLAGS => 1,
        Op::FriendNum if v[1] == F_ANONYMOUS => isize::from(v[0] == second),
        Op::FriendAddressValid => 1,
        _ => 0,
    }));
    let rows = lg.friends();
    release(first);
    release(second);
    assert_eq!(rows[0].location, "Rome");
    assert!(rows[1].location.is_empty());
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].user_id, rows[0].name.as_str(), rows[0].status), (70001, "Sam", FriendStatus::InChat));
    assert_eq!((rows[1].user_id, rows[1].name.as_str(), rows[1].status), (70002, "Sam", FriendStatus::Offline));
}

#[test]
fn friend_menu_rechecks_membership_connection_and_location() {
    use crate::lanview::InternetFriendAction as Action;
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::FindFriend if v[0] == 70001 || v[0] == 70002 => 12,
        Op::FriendNum if v[1] == F_USER_ID => 70001,
        Op::FriendNum if v[1] == F_ANONYMOUS => 1,
        Op::FriendNum if v[1] == F_FLAGS => 1,
        Op::FriendAddressValid => 1,
        Op::ServerFindByWonId => 8,
        _ => 0,
    }));
    lg.selected_friend_action(Action::Remove(70001));
    lg.current.set(1);
    lg.pending.set(4);
    lg.selected_friend_action(Action::Remove(70001));
    lg.pending.set(0);
    for id in [0, 70002, 70003] {
        lg.selected_friend_action(Action::Remove(id));
    }
    lg.selected_friend_action(Action::JoinRoom(70001));
    assert!(made(Op::FriendServer).is_empty());
    assert!(made(Op::RemoveFriend).is_empty());
    lg.selected_friend_action(Action::Remove(70001));
    assert_eq!(made(Op::RemoveFriend), [[70001, 0, 0, 0, 0]]);
    assert_eq!(made(Op::ClientDo), [[8, 3, 0, 0, 0]]);
    lg.release_all();
}

#[test]
fn locate_friend_checks_only_other_servers() {
    use crate::lanview::InternetFriendAction as Action;
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::FindFriend if v[0] == 70001 => 12,
        Op::FriendNum if v[1] == F_USER_ID => 70001,
        Op::Now => 1234,
        Op::ListNum => 2,
        Op::ListAddressIs => isize::from(v[0] == 0),
        Op::UdpManager => 7,
        Op::StatusOpNew => 42,
        _ => 0,
    }));
    lg.current.set(1);
    lg.selected_friend_action(Action::Locate(70001));
    assert_eq!(made(Op::StatusOpNew), [[1, 7, 0, 0, 0]]);
    assert_eq!(made(Op::StatusOpAddId), [[42, 70001, 0, 0, 0]]);
    assert_eq!(made(Op::StatusOpRun).len(), 1);
    lg.release_all();
}

#[test]
fn player_menu_validates_account_and_separates_self_actions() {
    use crate::lanview::{InternetPlayerAction, PlayerCommand::*};
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::ServerNum if v[1] == S_MY_CLIENT => 7,
        Op::ClientNum if v[1] == C_WON_ID => v[0] + 70000,
        Op::ClientNum if v[1] == C_FRIEND => 1,
        Op::FindFriend => 14,
        Op::FriendNum if v[1] == F_USER_ID => 70008,
        Op::ServerFindByWonId => 8,
        _ => 0,
    }));
    let command =
        |client, user_id, command| lg.selected_player_action(client, InternetPlayerAction::Menu { user_id, command });
    lg.current.set(1);
    command(8, 70008, Away(true));
    command(7, 70007, Ignore(true));
    command(8, 70007, Block(true));
    lg.pending.set(2);
    command(8, 70008, Friend(false));
    lg.pending.set(0);
    for op in [Op::ConnSetClientFlags, Op::SetIgnored, Op::SetBlocked, Op::RemoveFriend] {
        assert!(made(op).is_empty());
    }
    command(7, 70007, Away(true));
    command(8, 70008, Ignore(true));
    command(8, 70008, Block(false));
    command(8, 70008, Friend(false));
    assert_eq!(made(Op::ConnSetClientFlags), [[44, AWAY, AWAY, 0, 0]]);
    assert_eq!(made(Op::SetIgnored), [[8, 1, 0, 0, 0]]);
    assert_eq!(made(Op::SetBlocked), [[8, 0, 0, 0, 0]]);
    assert_eq!(made(Op::RemoveFriend), [[70008, 0, 0, 0, 0]]);
    lg.release_all();
}

#[test]
fn staging_chat_addresses_game_or_teammates_without_falling_back_to_lobby() {
    use std::cell::Cell;
    let next = Cell::new(0);
    let lg = with_script(Box::new(move |op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::ServerNum if v[1] == S_MY_CLIENT => 7,
        Op::GroupNum if v[1] == G_ID => v[0],
        Op::GroupNum if v[1] == G_CLIENTS => 10,
        Op::IterNew => {
            assert_eq!(v[0], 10);
            33
        }
        Op::IterHasMore => isize::from(next.get() < 3),
        Op::IterNext => {
            next.set(next.get() + 1);
            6 + next.get()
        }
        Op::ClientIsTeammate => isize::from(v[0] == 7 && v[1] != 8),
        Op::ClientNum if v[1] == C_ID => 0x4000 + v[0],
        Op::ConnSendChatTo | Op::ConnSendChat => {
            let units = crate::lobbytext::units(crate::lobbytext::of(v[1]));
            assert_eq!(
                utf16le(&units),
                ee_won_net::text::utf16_to_le_bytes(&"Hi 🌍".encode_utf16().collect::<Vec<_>>())
            );
            if op == Op::ConnSendChatTo {
                assert_eq!(ids::<u16>(v[4], v[3]), " 16391 16393");
            }
            0
        }
        _ => 0,
    }));
    lg.current.set(1);
    lg.set_chat_room(2);
    assert!(!lg.send_game_line("no game", false));
    lg.set_game_room(6);
    assert!(!lg.send_game_line("   ", false));
    assert!(!lg.send_game_line(&"x".repeat(257), false));
    lg.pending.set(3);
    assert!(!lg.send_game_line("moving", true));
    lg.pending.set(0);
    assert!(lg.send_game_line("Hi 🌍", false));
    assert!(lg.send_game_line("Hi 🌍", true));
    assert!(!lg.send_game_line("empty team", true));
    let requests = |op| made(op).into_iter().map(|v| (v[0], v[2], v[3])).collect::<Vec<_>>();
    assert_eq!(requests(Op::ConnSendChat), [(44, 0, 6)]);
    assert_eq!(requests(Op::ConnSendChatTo), [(44, 0x100, 2)]);
    assert_eq!(made(Op::ListFree).len(), 2);
    lg.release_all();
}

#[test]
fn staging_transcript_follows_game_membership_independently_of_lobby_chat() {
    let lg = with_script(Box::new(|op, v| match op {
        Op::GroupNum if v[1] == G_ID => v[0],
        Op::ClientNum if v[1] == C_IN_GAME => 1,
        Op::ClientNum if v[1] == C_GAME_ID => {
            if v[0] == 7 {
                6
            } else {
                8
            }
        }
        _ => 0,
    }));
    let push =
        |spec, flags, sender, text: &str| lg.record_chat(spec, flags, sender, None, text.into(), |id| id.to_string());
    lg.set_game_room(6);
    push(6, 0, 7, "game");
    push(0x16, 0x100, 7, "team");
    push(0x16, 0x100, 8, "other game");
    push(6, 4, 7, "misdirected whisper");
    push(6, 0x100, 7, "bad flags");
    lg.set_chat_room(1);
    push(5, 0, 7, "lobby");
    let lines = lg.game_lines();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].text, "game");
    assert!(!lines[0].team);
    assert_eq!(lines[1].sender, "7");
    assert_eq!(lines[1].text, "team");
    assert!(lines[1].team);
    lg.set_chat_room(2);
    assert_eq!(lg.game_lines(), lines);
    assert!(lg.chat_lines().is_empty());
    push(5, 0, 7, "before clear");
    lg.clear_game_chat(true);
    assert_eq!(lg.game_lines(), lines[..1]);
    assert_eq!(lg.chat_lines().len(), 1);
    lg.clear_room_chat();
    assert!(lg.chat_lines().is_empty());
    assert_eq!(lg.game_lines(), lines[..1]);
    push(0x16, 0x100, 7, "remaining");
    lg.clear_game_chat(false);
    assert_eq!(lg.game_lines().len(), 1);
    assert_eq!(lg.game_lines()[0].text, "remaining");
    push(5, 0, 7, "new lobby");
    lg.set_game_room(9);
    assert!(lg.game_lines().is_empty());
    assert_eq!(lg.chat_lines().len(), 1);
    push(6, 0, 7, "next game");
    lg.release_all();
    assert!(lg.game_lines().is_empty());
}

#[test]
fn invitation_notices_follow_the_room_and_never_enter_the_game_transcript() {
    let lg = with_script(Box::new(|_, _| 0));
    lg.invitation_notice("offline".into());
    lg.set_chat_room(1);
    lg.set_game_room(2);
    lg.invitation_notice("invited".into());
    assert_eq!(
        lg.chat_lines(),
        [crate::lanview::InternetChatLine {
            sender: String::new(),
            text: "invited".into(),
            channel: crate::lanview::InternetChatChannel::System
        }]
    );
    assert!(lg.game_lines().is_empty());
    lg.set_chat_room(3);
    assert!(lg.chat_lines().is_empty());
    lg.release_all();
}

#[test]
fn only_the_current_host_can_answer_each_request_once_for_the_same_client() {
    use std::cell::Cell;
    use std::rc::Rc;
    let captain = Rc::new(Cell::new(0x4003));
    let client = Rc::new(Cell::new(7));
    let lg = with_script(Box::new({
        let captain = captain.clone();
        let client = client.clone();
        move |op, v| match op {
            Op::ServerNum if v[1] == S_CONNECTION => 44,
            Op::ServerNum if v[1] == S_MY_CLIENT_ID => 0x4003,
            Op::GroupNum if v[1] == G_CAPTAIN_ID => captain.get(),
            Op::GroupNum if v[1] == G_ID => v[0],
            Op::ClientNum if v[1] == C_ID => 0x4007,
            Op::ClientNum if v[1] == C_WON_ID => 700 + v[0],
            Op::ServerClient if v[1] == 0x4007 => client.get(),
            _ => 0,
        }
    }));
    lg.current.set(1);
    lg.set_game_room(6);
    let request = || {
        lg.request_join(7, "Ada".into(), "May I play?".into());
        let requests = lg.join_requests();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].player, "Ada");
        assert_eq!(requests[0].comment, "May I play?");
        requests[0].key
    };
    let old = request();
    let new = request();
    lg.answer_join_request(old, true);
    assert_eq!(lg.join_requests()[0].key, new);
    lg.answer_join_request(new, true);
    lg.answer_join_request(new, false);
    lg.answer_join_request(request(), false);
    let stale = request();
    client.set(8);
    lg.answer_join_request(stale, true);
    client.set(7);
    let lost_host = request();
    captain.set(0x4009);
    lg.answer_join_request(lost_host, true);
    captain.set(0x4003);
    let left = request();
    lg.forget_request(0x4007);
    lg.answer_join_request(left, true);
    let previous = request();
    lg.set_game_room(5);
    lg.answer_join_request(previous, true);
    assert!(lg.join_requests().is_empty());
    assert_eq!(made(Op::ConnAccept), [[44, 6, 0x4007, 1, 0], [44, 6, 0x4007, 0, 0]]);
    lg.release_all();
}

#[test]
fn replies_use_only_the_last_incoming_whisper_until_a_room_or_account_change() {
    use std::cell::Cell;
    use std::rc::Rc;
    let peer = Rc::new(Cell::new(8));
    let lg = with_script(Box::new({
        let peer = peer.clone();
        move |op, v| match op {
            Op::ServerNum if v[1] == S_CONNECTION => 44,
            Op::ServerNum if v[1] == S_MY_CLIENT => 7,
            Op::ClientNum if v[1] == C_ID => 0x4000 + v[0],
            Op::ClientNum if v[1] == C_WON_ID => 50 + v[0],
            Op::ServerClient if v[1] == 0x4008 => peer.get(),
            Op::ServerClient if v[1] == 0x4009 => 9,
            _ => 0,
        }
    }));
    lg.current.set(1);
    lg.set_chat_room(2);
    let incoming = |from| lg.record_chat(4, 4, from, Some(7), "Hi".into(), |c| c.to_string());
    incoming(8);
    let target = lg.reply_target().unwrap();
    assert_eq!(target.name, "8");
    assert_eq!(target.user_id, 58);
    lg.record_chat(4, 4, 7, Some(9), "elsewhere".into(), |c| c.to_string());
    lg.record_chat(5, 0, 9, None, "public".into(), |c| c.to_string());
    lg.reply_to_whisper(&target, "private");
    peer.set(10);
    lg.reply_to_whisper(&target, "client id reused");
    peer.set(8);
    incoming(9);
    lg.reply_to_whisper(&target, "target changed while queued");
    let last = lg.reply_target().unwrap();
    lg.set_chat_room(3);
    assert!(lg.reply_target().is_none());
    lg.reply_to_whisper(&last, "other room");
    let requests = made(Op::ConnSendChat).into_iter().map(|v| (v[0], v[2], v[3])).collect::<Vec<_>>();
    assert_eq!(requests, [(44, 4, 0x4008)]);
    lg.release_all();
}

#[test]
fn staging_whispers_reach_only_the_game_peer_without_a_lobby_room() {
    use crate::lanview::{ClientId, GameWhisper, WhisperTarget};
    let lg = with_script(Box::new(|op, v| match op {
        Op::ServerNum if v[1] == S_CONNECTION => 44,
        Op::ServerNum if v[1] == S_MY_CLIENT => 7,
        Op::ClientNum if v[1] == C_ID => 0x4000 + v[0],
        Op::ClientNum if v[1] == C_WON_ID => 50 + v[0],
        Op::ServerClient => v[1] - 0x4000,
        Op::GroupNum if v[1] == G_ID => v[0],
        Op::ClientNum if v[1] == C_IN_GAME => 1,
        Op::ClientNum if v[1] == C_GAME_ID && v[0] == 8 => 6,
        _ => 0,
    }));
    lg.current.set(1);
    lg.set_game_room(6);
    let peer = |p: u16| WhisperTarget { id: ClientId(0x4000 + p), user_id: 50 + p as u32, name: p.to_string() };
    let whisper = |sender, target| lg.record_chat(4, 4, sender, Some(target), "line".into(), |c| c.to_string());
    whisper(9, 7);
    whisper(8, 7);
    whisper(7, 8);
    assert!(lg.chat_lines().is_empty());
    assert!(lg.reply_target().is_none());
    let lines = lg.game_lines();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].whisper, Some(GameWhisper::Incoming(peer(8))));
    assert_eq!(lines[1].whisper, Some(GameWhisper::Outgoing("8".into())));
    lg.send_game_whisper(&peer(8), "reply");
    lg.send_game_whisper(&peer(9), "outside game");
    lg.send_game_whisper(&WhisperTarget { user_id: 99, ..peer(8) }, "reused id");
    lg.set_game_room(5);
    lg.send_game_whisper(&peer(8), "left");
    let sent = made(Op::ConnSendChat);
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0][0], sent[0][2], sent[0][3]), (44, 4, 0x4008));
    lg.release_all();
}
