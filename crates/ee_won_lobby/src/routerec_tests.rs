//! The routing records read into the model ([`route_record_op`]): `golden_routerec.txt`, recorded by
//! `won_routemodel_test` over the original statements (RoutingOp.cpp's copies, RoutingLogic.cpp's cases and
//! LobbyModelHost.cpp's reads), replayed here on the Rust routing ops the recorded messages build. The world is the
//! driver's: stand-in shells numbered as made, texts by their UTF-16 units, the same host answers and lines.
//!
//! The texts (P3-6b): the model keeps [`WonText`] values, so it no longer asks the host for a text object. The
//! recording's text objects (`text hN units`, their deletions and counts, a text shown by its handle) are compared
//! as values ([`canonical`]): the text lines go, a text is its units, the empty text is `e` (the empty data and an
//! empty record's text alike), and the shells are numbered in the order they first appear (the recording's
//! numbers counted the texts too). Every shell's life, count and member is compared as recorded.

use super::*;
use ee_won_net::routeop::RouteOp;
use std::cell::RefCell as TestCell;
use std::collections::BTreeMap;

struct Shell {
    handle: usize,
    rc: i32,
    model: Option<ModelRef>,
}

#[derive(Default)]
struct World {
    next: usize,
    lines: Vec<String>,
    /// the live shells by handle
    live: BTreeMap<usize, isize>,
}

thread_local! {
    static W: TestCell<World> = TestCell::new(World::default());
}

fn line(s: String) {
    W.with(|w| w.borrow_mut().lines.push(s));
}
// SAFETY (the shell helpers): live shells of this world
fn sh(p: isize) -> &'static mut Shell {
    unsafe { &mut *(p as *mut Shell) }
}
fn new_shell(kind: EeWonModelKind) -> isize {
    let handle = W.with(|w| {
        let mut w = w.borrow_mut();
        let h = w.next;
        w.next += 1;
        h
    });
    let s = Box::into_raw(Box::new(Shell { handle, rc: 0, model: None })) as isize;
    W.with(|w| w.borrow_mut().live.insert(handle, s));
    sh(s).model = Some(ModelRef::new(s as *mut c_void, kind, host));
    s
}
fn held(kind: EeWonModelKind, name: &str) -> isize {
    let s = new_shell(kind);
    sh(s).rc += 1;
    line(format!("new {name} h{}", sh(s).handle));
    s
}
fn rel(p: isize) {
    if p == 0 {
        return;
    }
    let s = sh(p);
    s.rc -= 1;
    if s.rc > 0 {
        return;
    }
    line(format!("delete h{}", s.handle));
    let (handle, model) = (s.handle, s.model.take());
    W.with(|w| w.borrow_mut().live.remove(&handle));
    if let Some(model) = model {
        model.free();
    }
    // SAFETY: the shell's box
    drop(unsafe { Box::from_raw(p as *mut Shell) });
}
fn h(p: isize) -> String {
    if p == 0 {
        "0".into()
    } else {
        format!("h{}", sh(p).handle)
    }
}
/// A text as the recording printed it: its units, `e` when empty.
fn text_units(t: &[u32]) -> String {
    if t.is_empty() {
        return "e".into();
    }
    t.iter().map(|x| format!("{x:04x}")).collect()
}
fn text_of(s: isize, t: ModelText) -> String {
    text_units(sh(s).model.as_ref().unwrap().text(t).units())
}
fn units(u: &[u16]) -> String {
    if u.is_empty() {
        return "-".into();
    }
    u.iter().map(|x| format!("{x:04x}")).collect()
}
fn hex(b: &[u8]) -> String {
    if b.is_empty() {
        return "-".into();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn summary(game: isize, data: &[u8]) -> isize {
    let answer = (data.len() % 2) as isize;
    line(format!("summary {} {} -> {answer}", h(game), hex(data)));
    answer
}

fn host(op: EeWonModelOp, a: isize, b: isize, c: isize) -> isize {
    use EeWonModelOp as O;
    match op {
        O::AddRef => sh(a).rc += 1,
        O::Release => rel(a),
        O::NewClient => return held(EeWonModelKind::Client, "client"),
        O::NewClientList => return held(EeWonModelKind::ClientList, "list"),
        O::NewGroup => return held(EeWonModelKind::Group, "group"),
        O::NameIgnored => {
            // SAFETY: the op's units
            let u = unsafe { std::slice::from_raw_parts(a as *const u32, b as usize) };
            let answer = (u.len() % 2) as isize;
            line(format!("ignored? {} -> {answer}", text_units(u)));
            return answer;
        }
        O::CdKeyBlocked => {
            let k = a as u32;
            let answer = k.is_multiple_of(3) as isize;
            line(format!("blocked? {k} -> {answer}"));
            return answer;
        }
        O::GameReadSummaryBytes => {
            // SAFETY: the op's bytes
            let d = unsafe { std::slice::from_raw_parts(b as *const u8, c as usize) };
            return summary(a, d);
        }
        _ => line(format!("model op {}", op as u32)),
    }
    0
}

fn get(s: isize, f: EeWonModelField) -> isize {
    sh(s).model.as_ref().unwrap().get(f)
}
fn call(s: isize, k: EeWonModelCall, a: isize) -> isize {
    // SAFETY: a live model, the call's argument
    unsafe { sh(s).model.as_ref().unwrap().call(k, a, 0, 0) }
}

fn dump(server: isize) {
    use EeWonModelField as F;
    let clients = get(server, F::ServerClients);
    let n = call(clients, EeWonModelCall::ListCount, 0);
    line(format!("D clients {n}"));
    for i in 0..n {
        let c = call(clients, EeWonModelCall::ListAt, i);
        let u = |f| get(c, f) as u32;
        line(format!(
            "D c {} {} id={} name={} flags={} won={} cd={} ign={} blk={} chat={} game={} cm={} gm={} cc={} gc={}",
            get(c, F::ClientId),
            h(c),
            get(c, F::ClientId),
            text_of(c, ModelText::ClientName),
            u(F::ClientFlags),
            u(F::ClientWonUserId),
            u(F::ClientCdKeyId),
            get(c, F::ClientIgnored),
            get(c, F::ClientBlocked),
            get(c, F::ClientChatGroupId),
            get(c, F::ClientGameGroupId),
            get(c, F::ClientChatMemberFlags),
            get(c, F::ClientGameMemberFlags),
            get(c, F::ClientChatCaptain),
            get(c, F::ClientGameCaptain)
        ));
    }
    let g = call(server, EeWonModelCall::ServerGroupCount, 0);
    line(format!("D groups {g}"));
    for i in 0..g {
        let r = call(server, EeWonModelCall::ServerGroupAt, i);
        let m = get(r, F::GroupClients);
        let k = call(m, EeWonModelCall::ListCount, 0);
        let members: String = (0..k).map(|j| format!(" {}", h(call(m, EeWonModelCall::ListAt, j)))).collect();
        line(format!(
            "D g {} id={} name={} num={} flags={} cap={} max={} members{k}:{members}",
            h(r),
            get(r, F::GroupId),
            text_of(r, ModelText::GroupName),
            get(r, F::GroupNumClients) as u32,
            get(r, F::GroupFlags) as u32,
            get(r, F::GroupCaptainId),
            get(r, F::GroupMaxClients) as u32
        ));
    }
    line(format!("D pop chat={} total={}", get(server, F::ServerNumChat), get(server, F::ServerNumClients)));
    let counts: String =
        W.with(|w| w.borrow().live.iter().map(|(hd, s)| format!(" h{hd}={}", sh(*s).rc)).collect::<String>());
    line(format!("D rc{counts}"));
}

fn bytes_of(hexs: &str) -> Vec<u8> {
    if hexs == "-" {
        return Vec::new();
    }
    (0..hexs.len() / 2).map(|i| u8::from_str_radix(&hexs[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn step(server: isize, game: isize, kind: i32, op: &RouteOp, flag: isize) {
    use crate::routelogic::EeWonRouteLogicOp as O;
    const OP: isize = 0x0700;
    let ro = |p: isize| if p == OP { Some(op) } else { None };
    let no_list = |_: isize| None;
    let run = |o: O, a: isize, b: isize, c: isize| route_record_op_in(o, a, b, c, &ro, &no_list).expect("answered");
    match kind {
        0 => line(format!("=> {}", h(run(O::ServerAddGroup, server, OP, 0)))),
        1 => line(format!("=> {}", h(run(O::ServerAddClient, server, OP, 0)))),
        2 => {
            run(O::ServerSyncClients, server, OP, 0);
        }
        3 => {
            run(O::ServerSyncGroups, server, OP, flag);
        }
        4 => {
            let mut count: isize = 0;
            let list = run(O::RDataObjects, OP, &mut count as *mut isize as isize, 0);
            line(format!("objects {count}"));
            for i in 0..count {
                line(format!("link {}", run(O::DataObjectLink, list, i, 0)));
                line(format!("=> {}", run(O::GameReadDataObject, game, list, i)));
            }
            run(O::ListFree, list, 1, 0);
        }
        5 => line(format!("=> {}", run(O::GameReadSummary, game, OP, 0))),
        _ => {
            for b in &op.bad_users {
                line(format!(
                    "bad name={} id={} exp={} mod={} modname={} comment={}",
                    units(&b.name),
                    b.won_id,
                    b.expiration,
                    b.moderator_id,
                    units(&b.moderator_name),
                    units(&b.comment)
                ));
            }
        }
    }
    dump(server);
}

/// One recorded sequence replayed: its lines as this world makes them.
fn replay(golden: &[&str]) -> Vec<String> {
    W.with(|w| *w.borrow_mut() = World { next: 1, ..World::default() });
    line(golden[0].to_string());
    let server = held(EeWonModelKind::Server, "server");
    let game = held(EeWonModelKind::Game, "game");
    for l in golden.iter().filter(|l| l.starts_with("step ")) {
        line(l.to_string());
        let f: Vec<&str> = l.split(' ').collect();
        let (kind, ty, flag) = (f[1].parse().unwrap(), f[2].parse().unwrap(), f[3].parse().unwrap());
        let msg = bytes_of(f[4]);
        let mut op = RouteOp::new(ty);
        op.reply(msg[2], &msg, 3, true);
        step(server, game, kind, &op, flag);
    }
    rel(game);
    rel(server);
    let left = W.with(|w| w.borrow().live.len());
    line(format!("left {left}"));
    W.with(|w| std::mem::take(&mut w.borrow_mut().lines))
}

/// A sequence's lines with its texts as values and its shells numbered by first appearance (see the module).
fn canonical<S: AsRef<str>>(lines: &[S]) -> Vec<String> {
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    for l in lines {
        if let Some(rest) = l.as_ref().strip_prefix("text ") {
            let (handle, units) = rest.split_once(' ').unwrap();
            texts.insert(handle.to_string(), if units == "-" { "e".to_string() } else { units.to_string() });
        }
    }
    let mut numbers: BTreeMap<String, usize> = BTreeMap::new();
    let mut renumber = |word: &str| -> String {
        let digits = word.strip_prefix('h').filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
        match digits {
            Some(_) => {
                let next = numbers.len() + 1;
                format!("h{}", numbers.entry(word.to_string()).or_insert(next))
            }
            None => word.to_string(),
        }
    };
    let mut out = Vec::new();
    for l in lines {
        let l = l.as_ref();
        if l.starts_with("text ") {
            continue;
        }
        if let Some(handle) = l.strip_prefix("delete ") {
            if texts.contains_key(handle) {
                continue;
            }
        }
        let words: Vec<String> = l
            .split(' ')
            .filter_map(|w| {
                // a count entry (`hN=rc`) of a text goes; a text shown by its handle is its units
                let (word, rest) = w.split_once('=').map_or((w, None), |(a, b)| (a, Some(b)));
                if texts.contains_key(word) {
                    return rest.is_none().then(|| texts[word].clone());
                }
                let word = renumber(word);
                Some(match rest {
                    // a text's units: the empty record's text is the empty text
                    Some("-") => format!("{word}=e"),
                    Some(r) => format!("{word}={r}"),
                    None => word,
                })
            })
            .collect();
        out.push(words.join(" "));
    }
    out
}

#[test]
fn the_routing_records_read_as_the_original_read_them() {
    let golden = include_str!("golden_routerec.txt");
    let lines: Vec<&str> = golden.lines().collect();
    let mut starts: Vec<usize> =
        lines.iter().enumerate().filter(|(_, l)| l.starts_with("seq ")).map(|(i, _)| i).collect();
    assert!(starts.len() >= 40, "the golden's sequences");
    starts.push(lines.len());
    for w in starts.windows(2) {
        let want = &lines[w[0]..w[1]];
        let got = canonical(&replay(want));
        let want = canonical(want);
        for (i, (a, b)) in want.iter().zip(got.iter()).enumerate() {
            assert_eq!(a, b, "{} line {i}", want[0]);
        }
        assert_eq!(want.len(), got.len(), "{}", want[0]);
    }
}
