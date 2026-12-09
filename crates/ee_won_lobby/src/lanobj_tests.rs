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

fn call_of(n: u32) -> EeWonLanCall {
    use EeWonLanCall::*;
    const ALL: [EeWonLanCall; 18] = [
        Control,
        ComponentEvent,
        HostGame,
        JoinGame,
        SendToCaptain,
        BroadcastToGame,
        SendToClient,
        AdvertiseGame,
        RemoveGameAdvertisement,
        KickClient,
        LeaveGame,
        Logout,
        SocketClosed,
        NetworkTimer,
        RecvMsg,
        DiscoveryTimer,
        DiscoveryRecv,
        Accept,
    ];
    ALL[(n - 1) as usize]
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
            let call = call_of(f[0].parse().unwrap());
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
            let got = lan.call(call, a, b, c, d);
            let left = EXPECT.with(|e| e.borrow().len());
            let mismatch = MISMATCH.with(|m| m.borrow_mut().take());
            assert_eq!(mismatch, None, "sequence {name}: {line}");
            assert_eq!(left, 0, "sequence {name}: {line}: {left} ops not made");
            assert_eq!(got, result, "sequence {name}: {line}");
            calls += 1;
        }
        sequences += 1;
    }
    assert!(sequences >= 100 && calls >= 800 && ops >= 3000, "{sequences} {calls} {ops}");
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

    // Normal (non-team) chat from client 0x101 broadcasts to everyone.
    DELIVERED.with(|v| v.borrow_mut().clear());
    lan.handle_chat_request(0, &text, 0, 0x101 as *mut c_void);
    assert!(DELIVERED.with(|v| !v.borrow().is_empty()), "non-team chat should broadcast");
}
