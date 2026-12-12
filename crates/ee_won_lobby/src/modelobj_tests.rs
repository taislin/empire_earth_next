use super::*;
use std::cell::RefCell as TestCell;

/// A stand-in C++ shell: the vtable slot, the count, the model at `SHELL_MODEL`.
struct Shell {
    vt: usize,
    rc: i32,
    model: Option<ModelRef>,
}

thread_local! {
    static LOG: TestCell<Vec<String>> = const { TestCell::new(Vec::new()) };
}

fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}

fn shell(kind: Option<EeWonModelKind>) -> isize {
    let s = Box::into_raw(Box::new(Shell { vt: 0, rc: 0, model: None }));
    if let Some(k) = kind {
        // SAFETY: a new shell
        unsafe { (*s).model = Some(ModelRef::new(s as *mut c_void, k, host)) };
    }
    s as isize
}

fn rc(p: isize) -> i32 {
    // SAFETY: a live shell
    unsafe { (*(p as *mut Shell)).rc }
}

fn host(op: EeWonModelOp, a: isize, b: isize, _c: isize) -> isize {
    use EeWonModelOp as O;
    let held = |k| {
        let s = shell(Some(k));
        // SAFETY: a live shell
        unsafe { (*(s as *mut Shell)).rc = 1 };
        s
    };
    match op {
        // SAFETY: live shells (the model's contract)
        O::AddRef => unsafe { (*(a as *mut Shell)).rc += 1 },
        O::Release => {
            // SAFETY: as AddRef; a shell at 0 is deleted as the C++'s Release deletes
            unsafe {
                let s = a as *mut Shell;
                (*s).rc -= 1;
                if (*s).rc <= 0 {
                    log(format!("delete {}", (*s).vt));
                    if let Some(m) = (*s).model.take() {
                        m.free();
                    }
                    drop(Box::from_raw(s));
                }
            }
        }
        O::NewClient => return held(EeWonModelKind::Client),
        O::NewClientList => return held(EeWonModelKind::ClientList),
        O::NewGroup => return held(EeWonModelKind::Group),
        O::NewServer => return held(EeWonModelKind::Server),
        O::NewGame => {
            let g = held(EeWonModelKind::Game);
            // SAFETY: a live model
            unsafe { model(g).set(EeWonModelField::GameType, a) };
            return g;
        }
        O::NewPlayer => return held(EeWonModelKind::Player),
        O::ClientReadRouting => {
            // the stand-in record is the id
            model(a).client_set_routing(WonText::empty(), [0isize, b, b * 10, b * 100]);
        }
        O::PlayerIsTeammate => return 1,
        O::GameJoinStatusHook => return 9,
        O::GameCanStartHook => return 1,
        _ => log(format!("op {op:?} {a} {b}")),
    }
    0
}

fn model(s: isize) -> ModelRef {
    // SAFETY: a live shell
    unsafe { (*(s as *mut Shell)).model.clone().unwrap() }
}
fn call(s: isize, c: EeWonModelCall, a: isize, b: isize, cc: isize) -> isize {
    // SAFETY: a live model, the call's arguments
    unsafe { model(s).call(c, a, b, cc) }
}
fn get(s: isize, f: EeWonModelField) -> isize {
    model(s).get(f)
}
fn set(s: isize, f: EeWonModelField, v: isize) {
    // SAFETY: a live model
    unsafe { model(s).set(f, v) }
}
fn held(kind: EeWonModelKind) -> isize {
    let s = shell(Some(kind));
    // SAFETY: a live shell
    unsafe { (*(s as *mut Shell)).rc = 1 };
    s
}

#[test]
fn a_new_client_is_in_no_room() {
    let c = held(EeWonModelKind::Client);
    assert_eq!(get(c, EeWonModelField::ClientId), 0xffff);
    assert_eq!(call(c, EeWonModelCall::ClientInChat, 0, 0, 0), 0);
    assert_eq!(call(c, EeWonModelCall::ClientPing, 0, 0, 0), 0xfffe);
    call(c, EeWonModelCall::ClientSetGroupId, 7, 1, 0);
    call(c, EeWonModelCall::ClientSetCaptain, 1, 1, 0);
    assert_eq!(call(c, EeWonModelCall::ClientInGame, 0, 0, 0), 1);
    call(c, EeWonModelCall::ClientClearGroup, 7, 1, 0);
    assert_eq!(call(c, EeWonModelCall::ClientIsCaptain, 1, 0, 0), 0);
    assert_eq!(get(c, EeWonModelField::ClientGameGroupId), 0xffff);
}

#[test]
fn the_lists_hold_one_reference_each() {
    let l = held(EeWonModelKind::ClientList);
    let c = held(EeWonModelKind::Client);
    set(c, EeWonModelField::ClientId, 5);
    call(l, EeWonModelCall::ListAdd, c, 0, 0);
    assert_eq!(rc(c), 2);
    assert_eq!(call(l, EeWonModelCall::ListFind, 5, 0, 0), c);
    let r = call(l, EeWonModelCall::ListRemove, 5, 0, 0);
    assert_eq!(r, c);
    assert_eq!(rc(c), 2, "the removed client is held for the caller");
    assert_eq!(call(l, EeWonModelCall::ListCount, 0, 0, 0), 0);
}

#[test]
fn sync_creates_refreshes_and_drops() {
    let l = held(EeWonModelKind::ClientList);
    call(l, EeWonModelCall::ListSync, [1u16, 3, 5].as_ptr() as isize, [1isize, 3, 5].as_ptr() as isize, 3);
    assert_eq!(call(l, EeWonModelCall::ListCount, 0, 0, 0), 3);
    call(l, EeWonModelCall::ListSync, [2u16, 3].as_ptr() as isize, [2isize, 3].as_ptr() as isize, 2);
    assert_eq!(call(l, EeWonModelCall::ListCount, 0, 0, 0), 2);
    let first = call(l, EeWonModelCall::ListAt, 0, 0, 0);
    assert_eq!(get(first, EeWonModelField::ClientId), 2);
    assert_eq!(get(first, EeWonModelField::ClientWonUserId), 20);
    assert_eq!(rc(first), 1);
}

#[test]
fn the_cursor_walks_past_the_last_client_returned() {
    let l = held(EeWonModelKind::ClientList);
    call(l, EeWonModelCall::ListSync, [1u16, 4].as_ptr() as isize, [1isize, 4].as_ptr() as isize, 2);
    let mut cur = EeWonModelCursor::default();
    let p = &mut cur as *mut EeWonModelCursor as isize;
    let a = call(l, EeWonModelCall::ListIterNext, p, 0, 0);
    assert_eq!(get(a, EeWonModelField::ClientId), 1);
    // a client inserted before the cursor's place is not visited
    call(l, EeWonModelCall::ListSync, [0u16, 1, 4].as_ptr() as isize, [0isize, 1, 4].as_ptr() as isize, 3);
    let b = call(l, EeWonModelCall::ListIterNext, p, 0, 0);
    assert_eq!(get(b, EeWonModelField::ClientId), 4);
    assert_eq!(call(l, EeWonModelCall::ListIterHasMore, p, 0, 0), 0);
}

#[test]
fn a_group_moves_its_captaincy() {
    let g = held(EeWonModelKind::Group);
    let a = held(EeWonModelKind::Client);
    let b = held(EeWonModelKind::Client);
    set(a, EeWonModelField::ClientId, 1);
    set(b, EeWonModelField::ClientId, 2);
    set(g, EeWonModelField::GroupCaptainId, 1);
    call(g, EeWonModelCall::GroupAdd, a, 0, 0);
    call(g, EeWonModelCall::GroupAdd, b, 0, 0);
    assert_eq!(call(a, EeWonModelCall::ClientIsCaptain, 1, 0, 0), 1, "flags 0: a game room");
    let mut old = 0isize;
    let new = call(g, EeWonModelCall::GroupSetCaptain, 2, &mut old as *mut isize as isize, 0);
    assert_eq!((new, old), (b, a));
    assert_eq!(call(a, EeWonModelCall::ClientIsCaptain, 1, 0, 0), 0);
    assert_eq!(get(g, EeWonModelField::GroupNumClients), 2);
    let r = call(g, EeWonModelCall::GroupRemove, 1, 0, 0);
    assert_eq!(r, a);
    assert_eq!(get(a, EeWonModelField::ClientGameGroupId), 0xffff);
}

#[test]
fn a_game_list_by_address_drops_stale_games() {
    let l = held(EeWonModelKind::GameList);
    set(l, EeWonModelField::GameListType, 1);
    let mut addr = EeWonIpAddr::default();
    addr.set_host_order(0x0a000001, 80);
    let mut existed = true;
    let g = call(
        l,
        EeWonModelCall::GameListGetOrCreateAddr,
        &addr as *const _ as isize,
        &mut existed as *mut bool as isize,
        0,
    );
    assert!(!existed);
    assert_eq!(rc(g), 1);
    assert_eq!(get(g, EeWonModelField::GameType), 1);
    set(g, EeWonModelField::GameLastSeen, 100);
    set(g, EeWonModelField::GamePing, 5);
    assert_eq!(call(l, EeWonModelCall::GameListRemoveStale, 30, 120, 0), 0);
    assert_eq!(call(l, EeWonModelCall::GameListHasMore, 0, 0, 0), 1);
    assert_eq!(call(l, EeWonModelCall::GameListNext, 0, 0, 0), g);
    assert_eq!(call(l, EeWonModelCall::GameListHasMore, 0, 0, 0), 0);
    assert_eq!(call(l, EeWonModelCall::GameListRemoveStale, 30, 131, 0), 1);
}

#[test]
fn a_game_asks_its_hook_last() {
    let g = held(EeWonModelKind::Game);
    assert_eq!(call(g, EeWonModelCall::GameJoinStatus, 0, 0, 0), 9);
    set(g, EeWonModelField::GameNumPlayers, 2);
    set(g, EeWonModelField::GameOpenSlots, 2);
    assert_eq!(call(g, EeWonModelCall::GameJoinStatus, 0, 0, 0), 2, "full");
}

#[test]
fn freeing_gives_the_references_back() {
    let g = held(EeWonModelKind::Group);
    let list = get(g, EeWonModelField::GroupClients);
    let c = held(EeWonModelKind::Client);
    call(g, EeWonModelCall::GroupAdd, c, 0, 0);
    assert_eq!(rc(c), 2);
    // SAFETY: the group's last reference
    host(EeWonModelOp::Release, g, 0, 0);
    let _ = list;
    assert_eq!(rc(c), 1, "the group's list, freed with it, released the client");
}

#[test]
fn the_golden_replays() {
    super::golden::replay();
}

#[test]
fn the_game_player_keeps_its_slot_and_has_no_teammate_without_a_slot_game() {
    // EELobbyPlayer folded into LobbyPlayer (R6 WON lobby and network round 38): the EePlayer kind
    let (a, b, plain) = (
        shell(Some(EeWonModelKind::EePlayer)),
        shell(Some(EeWonModelKind::EePlayer)),
        shell(Some(EeWonModelKind::Player)),
    );
    assert_eq!(get(a, EeWonModelField::PlayerSlot), 0);
    assert_eq!(get(a, EeWonModelField::PlayerSlotGame), 0);
    set(a, EeWonModelField::PlayerSlot, 0x1_05);
    set(a, EeWonModelField::PlayerSlotIndex, 3);
    assert_eq!((get(a, EeWonModelField::PlayerSlot), get(a, EeWonModelField::PlayerSlotIndex)), (5, 3));
    // no slot game: team 0, which has no teammates; the player itself is always on its team
    assert_eq!(call(a, EeWonModelCall::PlayerTeam, 0, 0, 0), 0);
    assert_eq!(call(a, EeWonModelCall::PlayerIsSameTeam, b, 0, 0), 0);
    assert_eq!(call(a, EeWonModelCall::PlayerIsSameTeam, a, 0, 0), 1);
    // a plain player still asks its virtual (the host answers 1)
    assert_eq!(call(plain, EeWonModelCall::PlayerIsSameTeam, b, 0, 0), 1);
    // the buffers' slot: only a game player's
    let m = |s: isize| shell_model(s);
    assert_eq!(get_ee_player_slot(m(a)), Some(5));
    assert!(get_ee_player_slot(m(plain)).is_none());
    assert!(get_ee_player_slot(0).is_none());
}

#[test]
fn internet_rows_read_routing_flags_and_exclude_game_groups() {
    use crate::{lanview, model};
    use EeWonModelField as Field;
    let group = held(EeWonModelKind::Group);
    set(group, Field::GroupId, 73);
    set(group, Field::GroupNumClients, 2);
    set(group, Field::GroupMaxClients, 8);
    model(group).set_text(ModelText::GroupName, WonText::from("Lobby"));
    assert_eq!(lanview::chat_room(Default::default(), group), None);
    set(group, Field::GroupFlags, (model::GROUP_CHAT | model::GROUP_PASSWORD) as isize);
    assert_eq!(
        lanview::chat_room(Default::default(), group),
        Some(lanview::InternetRoom {
            id: lanview::RoomId { group: Some(73), ..Default::default() },
            name: "Lobby".into(),
            users: 2,
            capacity: 8,
            password: true
        })
    );
    let client = held(EeWonModelKind::Client);
    set(client, Field::ClientId, 6);
    model(client).set_text(ModelText::ClientName, WonText::from("Alice"));
    set(client, Field::ClientFlags, model::CLIENT_MODERATOR as isize);
    set(client, Field::ClientIsFriend, 1);
    set(client, Field::ClientIgnored, 1);
    set(client, Field::ClientGameMemberFlags, model::MEMBER_MUTED.into());
    assert_eq!(
        lanview::internet_player(client, 0),
        lanview::InternetPlayer {
            id: lanview::ClientId(6),
            name: "Alice".into(),
            options: lanview::PlayerOptions::default(),
            is_me: false,
            friend: true,
            moderator: true,
            ignored: true,
            muted: false
        }
    );
    set(client, Field::ClientChatMemberFlags, model::MEMBER_MUTED.into());
    let row = lanview::internet_player(client, client);
    assert!(row.is_me && row.muted);
    host(EeWonModelOp::Release, group, 0, 0);
    host(EeWonModelOp::Release, client, 0, 0);
}

#[test]
fn typed_chat_command_holds_only_an_authorized_target_for_one_dispatch() {
    use crate::{
        chatobj::{EeWonChatParser, EeWonChatParserNumber as N, EeWonChatParserText as T},
        lanview::ChatField,
    };
    use ee_won_net::chat;
    let list = held(EeWonModelKind::ClientList);
    let me = held(EeWonModelKind::Client);
    let peer = held(EeWonModelKind::Client);
    for (client, id, name) in [(me, 7, "Alice"), (peer, 8, "Bob")] {
        set(client, EeWonModelField::ClientId, id);
        model(client).set_text(ModelText::ClientName, WonText::from(name));
        call(list, EeWonModelCall::ListAdd, client, 0, 0);
    }
    let wide = |s: &str| s.chars().map(u32::from).collect::<Vec<_>>();
    let mut p = EeWonChatParser::new();
    for (cmd, names) in [
        (chat::HELP, "?, h, help"),
        (chat::SHOW_TEAM, "team"),
        (chat::IGNORE, "i, ignore"),
        (chat::EMOTE, "me, em"),
        (chat::INVITE, "invite"),
        (chat::MUTE, "mute"),
        (chat::SERVER_BAN, "sban"),
        (chat::AWAY, "afk"),
        (chat::ALERT, "alert"),
        (chat::WHISPER, "w"),
    ] {
        p.add_commands(&wide(names), cmd);
    }
    for line in [
        "/ignore",
        "/i Alice",
        "/ignore Nobody",
        "/invite Bob",
        "/mute Bob 2h",
        "/alert hi",
        "/sban Bob 1d",
        "/w Bob hi",
        "/bogus",
        "/team",
        "not a command",
        "/me",
    ] {
        assert!(p.prepare_command(line, ChatField::Room, list, me).is_some(), "{line}");
        p.finish_command();
        assert_eq!(rc(list), 1);
        assert_eq!(rc(peer), 2);
    }
    assert!(p.prepare_command("/ignore Bob", ChatField::Room, list, me).is_none());
    assert_eq!(p.object(1), peer);
    assert_eq!(rc(peer), 3);
    p.finish_command();
    assert_eq!(rc(peer), 2);
    assert!(p.prepare_command("/afk", ChatField::Room, list, me).is_none());
    p.finish_command();
    assert!(p.prepare_command("/me waves 🌍", ChatField::Team, list, me).is_none());
    assert_eq!(p.number(N::RoomFlags), 0x1a);
    assert_eq!(p.text(T::Text), wide("waves 🌍"));
    p.finish_command();
    call(me, EeWonModelCall::ClientSetCaptain, 1, 0, 0);
    for (line, duration) in [("/mute Bob 2h", 7200), ("/mute Bob infinite", 0)] {
        assert!(p.prepare_command(line, ChatField::Room, list, me).is_none());
        assert_eq!(p.object(1), peer);
        assert_eq!(p.number(N::Duration), duration);
        p.finish_command();
    }
    release(list);
    release(peer);
    release(me);
}
