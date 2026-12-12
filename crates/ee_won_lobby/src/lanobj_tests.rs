use super::*;
use std::cell::RefCell;
use std::collections::VecDeque;

// the golden: won_lanobj_test's traces of the original LanLogic.cpp over its scripted host
const GOLDEN: &str = include_str!("golden_lanobj.txt");

thread_local! {
    static EXPECT: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
    static MISMATCH: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn hex(data: *const u8, length: usize) -> String {
    if data.is_null() {
        return "-".into();
    }
    // SAFETY: the bytes the object passed
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn is_take(op: Op) -> bool {
    matches!(
        op,
        Op::LanRecvMsgTake
            | Op::LanDiscoveryTake
            | Op::LanRecvReplyTake
            | Op::ClientNameTake
            | Op::ParserTextTake
            | Op::LanNameTake
            | Op::LanJoinPasswordTake
    )
}

fn is_message(op: Op) -> bool {
    matches!(
        op,
        Op::LanSocketSend
            | Op::LanClientSocketSend
            | Op::LanServerSend
            | Op::LanStagingRead
            | Op::LanDiscoverySend
            | Op::LanSendSummary
    )
}

fn is_text(op: Op) -> bool {
    matches!(op, Op::LanNewClient | Op::LanGamePasswordIs | Op::LanRecvChat)
}

fn replay(_logic: *mut c_void, op: Op, a: *mut c_void, b: *mut c_void, c: isize, d: isize) -> isize {
    let want = EXPECT.with(|e| e.borrow_mut().pop_front()).unwrap_or_default();
    let (head, tail) = want.split_once(" -> ").unwrap_or((&want, "0"));
    let (result, taken) = tail.split_once(" t:").unwrap_or((tail, ""));
    let got = if is_take(op) {
        let bytes = unhex(taken);
        // SAFETY: a take op's sink
        unsafe { crate::lobbyhost::ee_won_lobby_sink(b, bytes.as_ptr(), bytes.len()) };
        format!("{} {:x} s {} {}", op as u32, a as usize, c, d)
    } else if is_message(op) {
        format!("{} {:x} {:x} m:{}", op as u32, a as usize, b as usize, hex(c as *const u8, d as usize))
    } else if is_text(op) {
        let count = (d & 0xffff_ffff) as usize;
        format!("{} {:x} {:x} u:{} {}", op as u32, a as usize, b as usize, hex(c as *const u8, count * 2), d >> 32)
    } else {
        format!("{} {:x} {:x} {} {}", op as u32, a as usize, b as usize, c, d)
    };
    // a text op with no units prints its pointer's bytes as none: compare the rest
    let same = head == got || (is_text(op) && head.replace("u:-", "u:") == got.replace("u:-", "u:"));
    if !same {
        MISMATCH.with(|m| {
            m.borrow_mut().get_or_insert_with(|| format!("want {want} got {got}"));
        });
    }
    result.parse().unwrap_or(0)
}

// Decode the archived room input here. Live actions no longer carry widget pointers.
fn replay_room_action(lan: &EeWonLan, kind: isize, event: *mut c_void) {
    match kind {
        100001 => {}
        100008 => {
            if lan.on_bool(Op::EventDirectIsDelete, event) {
                lan.remove_direct_connect(lan.on_ptr(Op::EventDirectGame, event) as isize);
            } else if lan.on_bool(Op::EventDirectIsAdd, event) {
                lan.add_direct_connect();
            }
        }
        100012 => lan.handle_chat_command(lan.on_ptr(Op::EventComponent, event)),
        100005 => {
            let client = lan.on_ptr(Op::EventClientActionClient, event);
            let connected = lan.is_connected();
            let room_spec = lan.on(Op::EventClientActionRoomSpec, event) as i32;
            let action = lan.on(Op::EventClientActionAction, event) as i32;
            match lanlogic::client_action(connected, room_spec, !client.is_null(), action) {
                18 => {
                    let room_spec = lan.on(Op::EventClientActionRoomSpec, event);
                    if !lan.my_client().is_null() && !client.is_null() {
                        lan.op(Op::LanShowClientOptions, client, null_mut(), room_spec, 0);
                    }
                }
                5 => {
                    lan.op(Op::SetClientIgnored, client, null_mut(), 1, 8);
                }
                12 => {
                    lan.op(Op::SetClientIgnored, client, null_mut(), 0, 8);
                }
                16 => {
                    let room_spec = lan.on(Op::EventClientActionRoomSpec, event);
                    lan.op(Op::LanSetChatInput, client, null_mut(), room_spec, 0);
                }
                7 => {
                    lan.on(Op::KickClientFromLobby, client);
                }
                _ => {}
            }
        }
        _ => panic!("unknown archived room action {kind}"),
    }
}

fn call_of(n: u32) -> EeWonLanCall {
    use EeWonLanCall::*;
    match n {
        1 => Control,
        3 => HostGame,
        4 => JoinGame,
        5 => SendToCaptain,
        6 => BroadcastToGame,
        7 => SendToClient,
        8 => AdvertiseGame,
        9 => RemoveGameAdvertisement,
        10 => KickClient,
        11 => LeaveGame,
        12 => Logout,
        13 => SocketClosed,
        14 => NetworkTimer,
        15 => RecvMsg,
        16 => DiscoveryTimer,
        17 => DiscoveryRecv,
        18 => Accept,
        _ => panic!("unknown recorded call {n}"),
    }
}

#[test]
fn the_object_makes_the_original_calls_in_order() {
    let (mut sequences, mut calls, mut ops) = (0, 0, 0);
    for block in GOLDEN.split("## ").filter(|b| !b.is_empty()) {
        let mut lines = block.lines();
        let name = lines.next().unwrap();
        let lan = EeWonLan::new(0x52 as *mut c_void, Some(replay));
        while let Some(line) = lines.next() {
            let rest = line.strip_prefix("== ").expect("a call line");
            let (head, message) = rest.split_once(" m:").unwrap();
            let f: Vec<&str> = head.split(' ').collect();
            let code: u32 = f[0].parse().unwrap();
            let a = usize::from_str_radix(f[1], 16).unwrap() as *mut c_void;
            let b = usize::from_str_radix(f[2], 16).unwrap() as *mut c_void;
            let mut c: isize = f[3].parse().unwrap();
            let bytes = if message == "-" { None } else { Some(unhex(message)) };
            let mut d = 0;
            let empty = [0u8; 1];
            if let Some(v) = &bytes {
                c = if v.is_empty() { empty.as_ptr() as isize } else { v.as_ptr() as isize };
                d = v.len() as isize;
            }
            let mut expect = VecDeque::new();
            let mut result = 0;
            for l in lines.by_ref() {
                if let Some(r) = l.strip_prefix("=> ") {
                    result = r.parse().unwrap();
                    break;
                }
                expect.push_back(l.to_string());
            }
            ops += expect.len();
            EXPECT.with(|e| *e.borrow_mut() = expect);
            let got = if code == 2 {
                replay_room_action(&lan, c, a);
                0
            } else {
                lan.call(call_of(code), a, b, c, d)
            };
            let left = EXPECT.with(|e| e.borrow().len());
            let mismatch = MISMATCH.with(|m| m.borrow_mut().take());
            assert_eq!(mismatch, None, "sequence {name}: {line}");
            assert_eq!(left, 0, "sequence {name}: {line}: {left} ops not made");
            assert_eq!(got, result, "sequence {name}: {line}");
            calls += 1;
        }
        sequences += 1;
    }
    assert_eq!((sequences, calls, ops), (111, 888, 3786));
}

#[test]
fn units_are_utf16_le() {
    assert_eq!(units(&[0x61, 0, 0x3a, 0x26, 7]), vec![0x61, 0x263a]);
    let p = LanRef::new(null_mut(), None);
    assert_eq!(p.call(EeWonLanCall::HostGame, null_mut(), null_mut(), 0, 0), 0);
    drop(p);
}

#[test]
fn team_chat_delivers_to_teammates_only_not_opponents() {
    // 4 clients: 0x101 (host, team 1), 0x102 (teammate, team 1), 0x103 (opponent, team 2), 0x104 (no team, team 0).
    thread_local! {
        static DELIVERED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    }
    const CLIENTS: [(usize, u8); 4] = [(0x101, 1), (0x102, 1), (0x103, 2), (0x104, 0)];

    fn team_of(ptr: *mut c_void) -> u8 {
        let p = ptr as usize;
        CLIENTS.iter().find(|&&(c, _)| c == p).map_or(0, |&(_, t)| t)
    }

    fn route_cb(_logic: *mut c_void, op: Op, a: *mut c_void, b: *mut c_void, c: isize, _d: isize) -> isize {
        match op {
            Op::ClientId => a as isize,
            Op::LanListenSocket => 1,
            Op::LanClientSocket => a as isize,
            Op::LanClientCount => CLIENTS.len() as isize,
            Op::LanClientAt => CLIENTS[c as usize].0 as isize,
            Op::ClientIsTeammate => isize::from(crate::eegame::is_teammate(team_of(a), team_of(b))),
            Op::LanMyClient => 0x101,
            Op::LanFindClient => c,
            Op::ClientIsIgnored => 0,
            Op::LanClientSocketSend | Op::LanRecvChat => {
                let target = if op == Op::LanClientSocketSend { b as usize } else { 0x101 };
                DELIVERED.with(|v| v.borrow_mut().push(target));
                1
            }
            _ => 0,
        }
    }

    let lan = EeWonLan::new(0x52 as *mut c_void, Some(route_cb));
    lan.is_captain.set(true);
    let text: Vec<u16> = "flank east".encode_utf16().collect();

    // Team chat from client 0x101 (team 1): must reach 0x101 and 0x102 (team 1), NOT 0x103 (team 2) or 0x104 (team 0).
    DELIVERED.with(|v| v.borrow_mut().clear());
    lan.handle_chat_request(lan::CHAT_TEAM, &text, 0, 0x101 as *mut c_void);
    let team_targets = DELIVERED.with(|v| v.borrow().clone());
    assert_eq!(team_targets, vec![0x101, 0x102], "team chat must reach teammates only");
    assert!(!team_targets.contains(&0x103), "opponent on team 2 must not receive team chat");
    assert!(!team_targets.contains(&0x104), "unassigned player on team 0 must not receive team chat");

    // Team chat from client 0x104 (team 0 / unassigned): reaches nobody (team 0 has no teammates).
    DELIVERED.with(|v| v.borrow_mut().clear());
    lan.handle_chat_request(lan::CHAT_TEAM, &text, 0, 0x104 as *mut c_void);
    assert!(DELIVERED.with(|v| v.borrow().is_empty()), "team 0 has no teammates");

    // Normal (non-team) chat from client 0x101 broadcasts: shown by the host itself (no pending sockets here; the
    // sockets' side is `team_chat_crosses_the_wire_from_the_sender_to_its_teammates_only`'s)
    DELIVERED.with(|v| v.borrow_mut().clear());
    lan.handle_chat_request(0, &text, 0, 0x101 as *mut c_void);
    assert_eq!(DELIVERED.with(|v| v.borrow().clone()), vec![0x101], "non-team chat is broadcast (shown locally)");
}

#[test]
fn team_chat_crosses_the_wire_from_the_sender_to_its_teammates_only() {
    // Three players' LAN objects, each with its own scripted host (the logic pointer tells them apart): the host
    // 0x101 (team 1), the joiner 0x102 (team 1, the sender) and an opponent 0x103 (team 2). The joiner's
    // `send_chat_line(team: true)` (what `lanview::send_chat` calls for the iced staging room's Team Chat) goes to
    // the host as bytes; the host reads them as the joiner's and routes the line; each line it sends is read by the
    // receiving player's object, which shows it (LanRecvChat) with its flags.
    const HOST: usize = 0x61;
    const JOINER: usize = 0x62;
    const OPPONENT: usize = 0x63;
    const CLIENTS: [(usize, u8); 3] = [(0x101, 1), (0x102, 1), (0x103, 2)];
    const SOCKET: usize = 0x1000; // a player's socket: its client + SOCKET

    #[derive(Default)]
    struct Wire {
        /// (sending object, socket or client it went to, the message's bytes)
        sent: Vec<(usize, usize, Vec<u8>)>,
        /// (showing object, the line's flags, its text)
        shown: Vec<(usize, u16, String)>,
    }
    thread_local! {
        static WIRE: RefCell<Wire> = RefCell::new(Wire::default());
    }
    fn team_of(ptr: *mut c_void) -> u8 {
        CLIENTS.iter().find(|&&(c, _)| c == ptr as usize).map_or(0, |&(_, t)| t)
    }
    fn bytes(c: isize, d: isize) -> Vec<u8> {
        // SAFETY: the message's bytes the object passed (c its data, d its length)
        unsafe { std::slice::from_raw_parts(c as *const u8, d as usize) }.to_vec()
    }
    fn me(logic: usize) -> isize {
        match logic {
            HOST => 0x101,
            JOINER => 0x102,
            _ => 0x103,
        }
    }
    fn host_cb(logic: *mut c_void, op: Op, a: *mut c_void, b: *mut c_void, c: isize, d: isize) -> isize {
        let logic = logic as usize;
        match op {
            Op::ClientId => a as isize,
            Op::LanMyClient => me(logic),
            Op::LanFindClient => c,
            Op::ClientIsIgnored => 0,
            // the host listens; the others have the host's socket
            Op::LanListenSocket => isize::from(logic == HOST),
            Op::LanServerSocket => isize::from(logic != HOST),
            Op::LanClientCount => CLIENTS.len() as isize,
            Op::LanClientAt => CLIENTS[c as usize].0 as isize,
            Op::LanClientSocket => a as isize + SOCKET as isize,
            Op::ClientIsTeammate => isize::from(crate::eegame::is_teammate(team_of(a), team_of(b))),
            Op::LanPendingCount => CLIENTS.len() as isize - 1,
            Op::LanPendingAt => (CLIENTS[c as usize + 1].0 + SOCKET) as isize,
            Op::LanSocketClient => a as isize - SOCKET as isize,
            Op::LanServerSend | Op::LanClientSocketSend | Op::LanSocketSend => {
                let to = if op == Op::LanServerSend { 0x101 } else { b as usize };
                WIRE.with(|w| w.borrow_mut().sent.push((logic, to, bytes(c, d))));
                1
            }
            Op::LanRecvChat => {
                let text = String::from_utf16_lossy(&units(&bytes(c, (d & 0xffff_ffff) * 2)));
                let flags = (d >> 32) as u16;
                WIRE.with(|w| w.borrow_mut().shown.push((logic, flags, text)));
                1
            }
            _ => 0,
        }
    }
    fn take_sent() -> Vec<(usize, usize, Vec<u8>)> {
        WIRE.with(|w| std::mem::take(&mut w.borrow_mut().sent))
    }
    fn take_shown() -> Vec<(usize, u16, String)> {
        WIRE.with(|w| std::mem::take(&mut w.borrow_mut().shown))
    }

    let host = EeWonLan::new(HOST as *mut c_void, Some(host_cb));
    host.is_captain.set(true);
    let joiner = EeWonLan::new(JOINER as *mut c_void, Some(host_cb));
    let opponent = EeWonLan::new(OPPONENT as *mut c_void, Some(host_cb));
    let player_of = |client: usize| match client {
        0x102 => &joiner,
        _ => &opponent,
    };
    // delivers the host's socket sends to their players' objects; the socket carries a message without its 2-byte
    // length (the stream's framing), as the receiving end's LanRecvMsgTake hands it over
    let deliver = |sent: Vec<(usize, usize, Vec<u8>)>| {
        let mut to = Vec::new();
        for (from, socket, msg) in sent {
            assert_eq!(from, HOST, "only the host sends lines");
            let client = if socket > SOCKET { socket - SOCKET } else { socket };
            to.push(client);
            player_of(client).handle_message(Msg::built(&msg[2..]), 0x101 as *mut c_void);
        }
        to
    };

    // 1. team chat from the joiner: one request on the wire to the host, flagged CHAT_TEAM
    let line: Vec<u16> = "flank east".encode_utf16().collect();
    assert!(joiner.send_chat_line(&line, true));
    let request = take_sent();
    assert_eq!(request.len(), 1);
    let (from, to, wire) = &request[0];
    assert_eq!((*from, *to), (JOINER, 0x101), "the request goes to the host");
    match lan::read_game(wire, 2) {
        Ok(GameMsg::ChatRequest { flags, text, target }) => {
            assert_eq!(flags & lan::CHAT_TEAM, lan::CHAT_TEAM, "the request carries CHAT_TEAM");
            assert_eq!((text, target), (line.clone(), 0));
        }
        other => panic!("not a chat request: {other:?}"),
    }
    // the host reads it as the joiner's and sends the line to the joiner's team only: itself (shown locally) and
    // the joiner (its socket); never the opponent
    let sender = 0x102 as *mut c_void;
    host.handle_message(Msg::built(&wire[2..]), sender);
    let reached = deliver(take_sent());
    assert_eq!(reached, vec![0x102], "the line goes out to the teammate's socket only");
    let shown = take_shown();
    assert_eq!(
        shown,
        vec![(HOST, lan::CHAT_TEAM, "flank east".to_owned()), (JOINER, lan::CHAT_TEAM, "flank east".to_owned()),],
        "shown by the sender's team (the host and the joiner), as a team line; the opponent shows nothing"
    );

    // 2. the same line to everyone: every other player's socket, and the host itself, each shows it untagged
    assert!(joiner.send_chat_line(&line, false));
    let request = take_sent();
    assert_eq!(request.len(), 1);
    host.handle_message(Msg::built(&request[0].2[2..]), sender);
    let mut reached = deliver(take_sent());
    reached.sort_unstable();
    assert_eq!(reached, vec![0x102, 0x103], "a line to everyone reaches every other player's socket");
    let mut shown = take_shown();
    shown.sort_unstable();
    assert_eq!(
        shown,
        vec![
            (HOST, 0, "flank east".to_owned()),
            (JOINER, 0, "flank east".to_owned()),
            (OPPONENT, 0, "flank east".to_owned()),
        ],
        "every player shows it, none as a team line"
    );

    // 3. The host relays an opponent whisper without displaying it to the host's team.
    joiner.send_whisper(&line, crate::lanview::ClientId(0x103));
    let requests = take_sent();
    assert_eq!(requests.len(), 1);
    let wire = &requests[0].2;
    assert!(
        matches!(lan::read_game(wire, 2), Ok(GameMsg::ChatRequest {flags:lan::CHAT_WHISPER, target:0x103, text}) if text == line)
    );
    host.handle_message(Msg::built(&wire[2..]), sender);
    assert_eq!(deliver(take_sent()), [0x103, 0x102]);
    assert_eq!(
        take_shown(),
        [(OPPONENT, lan::CHAT_WHISPER, "flank east".to_owned()), (JOINER, lan::CHAT_WHISPER, "flank east".to_owned()),]
    );
}

/// The answers to the LAN name and port dialogs (P3-6 step 2: the dialogs are asked; what the original did after
/// its run is the answer's continuation): `ops` the scripted host's lines (as the golden's), the answer applied.
fn answered(ops: &[&str], apply: impl FnOnce(&EeWonLan)) {
    let lan = EeWonLan::new(0x52 as *mut c_void, Some(replay));
    EXPECT.with(|e| *e.borrow_mut() = ops.iter().map(|s| s.to_string()).collect());
    apply(&lan);
    let left = EXPECT.with(|e| e.borrow().len());
    let mismatch = MISMATCH.with(|m| m.borrow_mut().take());
    assert_eq!((mismatch, left), (None, 0));
}

#[test]
fn the_lan_name_answer_saves_a_confirmed_name() {
    use crate::lanview::DialogAnswer;
    // OK with a name: saved (the lobby's object; none in a driver's world) and the lobby event 0x186d2
    answered(&["140 0 0 100050 0 -> 0"], |l| l.lan_name_answered(&DialogAnswer::ok(vec!["Bo".into()])));
    // OK with no name, or a cancel: nothing
    answered(&[], |l| l.lan_name_answered(&DialogAnswer::ok(vec![String::new()])));
    answered(&[], |l| l.lan_name_answered(&DialogAnswer::cancel()));
}

#[test]
fn the_lan_port_answer_restarts_discovery_on_a_change() {
    use crate::lanview::DialogAnswer;
    // the golden's change from 2301 to 2302: the port saved, discovery restarted (the golden's ops after the run)
    answered(
        &[
            "254 0 0 2302 0 -> 0",
            "296 0 0 0 0 -> 0",
            "294 0 0 0 0 -> 0",
            "295 0 0 0 0 -> 0",
            "287 0 0 0 0 -> 0",
            "207 0 0 0 0 -> 32769",
            "285 0 8001 m:04 -> 0",
        ],
        |l| l.lan_port_answered(2301, &DialogAnswer::ok(vec!["2302".into()])),
    );
    // the same port, or a cancel: nothing
    answered(&[], |l| l.lan_port_answered(2301, &DialogAnswer::ok(vec!["2301".into()])));
    answered(&[], |l| l.lan_port_answered(2301, &DialogAnswer::cancel()));
}
