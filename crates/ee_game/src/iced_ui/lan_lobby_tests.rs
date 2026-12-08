//! Unit tests (levels 1 to 3) for the iced LAN lobby (`lan_lobby.rs`): its texts from the lobby's English resource
//! files, its messages and the lobby actions they ask for, the widgets and their probe keys, the pixels.

use super::*;
use ee_won_lobby::lobbystrings::LobbyStrings;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

const EN_LOBBY: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_LobbyResource.cfg");
const EN_GAME: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_GameResource.cfg");

/// The English texts, from the committed resource files (the ids the old GUI uses).
fn english() -> Texts {
    let mut s = LobbyStrings::default();
    s.parse(EN_LOBBY);
    s.parse(EN_GAME);
    Texts::read(|r, n| s.get(r, n).map(str::to_owned))
}

fn key(n: u8) -> GameKey {
    GameKey([192, 168, 0, n, 0x82, 0x35])
}

fn sample_games() -> Vec<LanGameRow> {
    vec![
        LanGameRow {
            key: key(10),
            name: "Roman Conquest".into(),
            players: 2,
            max_players: 4,
            has_password: false,
            in_progress: false,
            joinable: true,
        },
        LanGameRow {
            key: key(11),
            name: "Private Tournament".into(),
            players: 1,
            max_players: 8,
            has_password: true,
            in_progress: false,
            joinable: true,
        },
        LanGameRow {
            key: key(12),
            name: "Late Game".into(),
            players: 4,
            max_players: 4,
            has_password: false,
            in_progress: true,
            joinable: false,
        },
    ]
}

fn sample_players(local_is_host: bool, client_ready: bool) -> Vec<StagingPlayer> {
    vec![
        StagingPlayer {
            id: ClientId(1),
            slot: Some(0),
            name: "Augustus".into(),
            team: 1,
            color: 0,
            color_rgb: [0, 0, 255],
            ready: true,
            is_host: true,
            is_local: local_is_host,
        },
        StagingPlayer {
            id: ClientId(2),
            slot: Some(1),
            name: "Brutus".into(),
            team: 2,
            color: 1,
            color_rgb: [255, 0, 0],
            ready: client_ready,
            is_host: false,
            is_local: !local_is_host,
        },
    ]
}

struct FakeHost {
    staging: bool,
    host: bool,
    ready: bool,
}

impl LanLobbyHost for FakeHost {
    fn texts(&mut self) -> Texts {
        english()
    }
    fn player_name(&mut self) -> String {
        "Augustus".into()
    }
    fn games(&mut self) -> Vec<LanGameRow> {
        sample_games()
    }
    fn in_staging(&mut self) -> bool {
        self.staging
    }
    fn is_host(&mut self) -> bool {
        self.host
    }
    fn is_ready(&mut self) -> bool {
        self.ready
    }
    fn staging_players(&mut self) -> Vec<StagingPlayer> {
        if self.staging {
            sample_players(self.host, self.ready)
        } else {
            Vec::new()
        }
    }
    fn chat_log(&mut self) -> Vec<ChatEntry> {
        vec![
            ChatEntry { sender: "Augustus".into(), text: "gl hf".into(), team: false, whisper: false },
            ChatEntry { sender: "Brutus".into(), text: "rush left".into(), team: true, whisper: false },
        ]
    }
    fn game_settings(&mut self) -> GameSettingsSummary {
        GameSettingsSummary {
            game_name: "Battle of Zama".into(),
            lines: vec![("Map Size".into(), "Medium".into()), ("Starting Epoch".into(), "Stone Age".into())],
        }
    }
}

fn browser() -> Snapshot {
    Snapshot::read(&mut FakeHost { staging: false, host: false, ready: false })
}

fn staging(host: bool, ready: bool) -> Snapshot {
    Snapshot::read(&mut FakeHost { staging: true, host, ready })
}

fn simulator(s: &LanLobbyScreen) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

fn probe_keys(s: &LanLobbyScreen) -> Vec<&'static str> {
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer).iter().map(|p| p.key).collect()
}

// ---- level 1: logic

#[test]
fn every_text_is_the_lobby_resource_files() {
    let t = english();
    assert_eq!(t.title, "LAN");
    assert_eq!(t.join_game, "Join Game");
    assert_eq!(t.host_game, "Host Game");
    assert_eq!(t.list_summary, "Games: <s1> (<s2>)");
    assert_eq!(t.password_title, "Enter Password...");
    assert_eq!(t.not_ready, "Not Ready");
    assert_eq!(t.teams, vec!["-", "1", "2", "3", "4"]);
    assert_eq!(t.team(0), "-");
    assert_eq!(t.team_count(), 5);
    // no text is missing (a missing one shows its id, "Resource.Name")
    let all = [
        &t.title,
        &t.name,
        &t.list_summary,
        &t.game_name,
        &t.players,
        &t.status,
        &t.status_open,
        &t.status_full,
        &t.status_in_progress,
        &t.password_protect,
        &t.refresh,
        &t.join_game,
        &t.host_game,
        &t.back,
        &t.create_title,
        &t.create_game_name,
        &t.create_game,
        &t.password,
        &t.ok,
        &t.cancel,
        &t.password_title,
        &t.player_options,
        &t.game_options,
        &t.lobby_chat,
        &t.team_chat,
        &t.players_heading,
        &t.team_heading,
        &t.ready,
        &t.not_ready,
        &t.start_game,
        &t.leave_game,
        &t.dissolve_game,
        &t.kick,
        &t.send,
    ];
    for text in all {
        assert!(!text.is_empty() && !text.contains("Ctrl.") && !text.contains("Global."), "missing: {text}");
    }
}

#[test]
fn the_screen_source_has_no_literal_user_facing_text() {
    // every string literal outside the tests is a probe key, a mark without words, a format of values, or a text's
    // id in a lookup
    let source = include_str!("lan_lobby.rs");
    let code = &source[..source.find("#[cfg(test)]\n#[path").expect("the tests' module")];
    for (n, line) in code.lines().enumerate() {
        let line = line.trim();
        if line.starts_with("//") {
            continue;
        }
        let mut rest = line;
        while let Some(start) = rest.find('"') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('"') else { break };
            let literal = &after[..end];
            rest = &after[end + 1..];
            let key_like = literal.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            // a format's placeholders ("{r}.{n}") are values, not words
            let mut bare = String::new();
            let mut depth = 0;
            for c in literal.chars() {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ if depth == 0 => bare.push(c),
                    _ => {}
                }
            }
            let no_words = !bare.chars().any(|c| c.is_alphabetic());
            let lookup_id = (line.contains("get(") || line.contains("lookup("))
                && literal.chars().all(|c| c.is_ascii_alphanumeric() || c == '{' || c == '}');
            assert!(key_like || no_words || lookup_id, "line {}: a literal text: {literal:?}", n + 1);
        }
    }
}

#[test]
fn snapshots_read_the_browser_and_the_game_room() {
    let b = browser();
    assert_eq!(b.mode, ViewMode::Browser);
    assert_eq!(b.games.len(), 3);
    assert_eq!(b.selected_game, Some(key(10)));
    let s = staging(true, false);
    assert_eq!(s.mode, ViewMode::Staging);
    assert!(s.is_host);
    assert_eq!(s.ready_counts(), (1, 2));
    assert!(!s.all_players_ready());
    assert!(staging(true, true).all_players_ready());
    assert_eq!(sample_games()[2].status(), GameStatus::InProgress);
    assert_eq!(sample_games()[0].status(), GameStatus::Open);
    let full = LanGameRow { joinable: false, ..sample_games()[0].clone() };
    assert_eq!(full.status(), GameStatus::Full);
    assert_eq!(GameStatus::Full.label(&english()), "The game is full.");
}

#[test]
fn the_browser_asks_the_lobby() {
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    assert_eq!(s.update(Message::PlayerNameChanged("Octavian".into())), vec![Action::SetPlayerName("Octavian".into())]);
    let long = "x".repeat(40);
    assert_eq!(s.update(Message::PlayerNameChanged(long)), vec![Action::SetPlayerName("x".repeat(MAX_NAME))]);
    // a cleared field stays cleared while the lobby keeps its last name
    s.update(Message::PlayerNameChanged(String::new()));
    s.refresh_snapshot(browser());
    assert_eq!(s.snapshot().player_name, "");
    assert_eq!(s.update(Message::RefreshGames), vec![Action::RefreshGames]);
    assert_eq!(s.update(Message::Back), vec![Action::ExitLobby]);
    // an open game joins at once
    assert_eq!(s.update(Message::JoinSelectedGame), vec![Action::JoinGame { key: key(10), password: String::new() }]);
    // a game in progress does not
    assert!(s.update(Message::SelectGame(key(12))).is_empty());
    assert!(s.update(Message::JoinSelectedGame).is_empty());
    // an unknown game is not selected
    assert!(s.update(Message::SelectGame(key(99))).is_empty());
    assert_eq!(s.snapshot().selected_game, Some(key(12)));
}

#[test]
fn a_password_game_asks_for_its_password() {
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    s.update(Message::SelectGame(key(11)));
    assert!(s.update(Message::JoinSelectedGame).is_empty());
    assert_eq!(s.mode(), ViewMode::PasswordPrompt);
    s.update(Message::JoinPasswordChanged("caesar".into()));
    assert_eq!(s.join_password(), "caesar");
    // a refresh keeps the prompt open while the lobby stays on its browser
    s.refresh_snapshot(browser());
    assert_eq!(s.mode(), ViewMode::PasswordPrompt);
    assert_eq!(s.snapshot().selected_game, Some(key(11)));
    assert_eq!(s.update(Message::ConfirmJoin), vec![Action::JoinGame { key: key(11), password: "caesar".into() }]);
    assert_eq!(s.mode(), ViewMode::Browser);
    assert_eq!(s.join_password(), "");
    s.update(Message::JoinSelectedGame);
    assert!(s.update(Message::CancelJoin).is_empty());
    assert_eq!(s.mode(), ViewMode::Browser);
}

#[test]
fn the_host_form_hosts_by_name_and_password() {
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    assert!(s.update(Message::OpenCreateModal).is_empty());
    assert_eq!(s.mode(), ViewMode::CreateModal);
    assert_eq!(s.create_form().game_name, "Augustus");
    s.update(Message::CreateGameNameChanged("   ".into()));
    assert!(s.update(Message::ConfirmCreateGame).is_empty());
    s.update(Message::CreateGameNameChanged("Battle of Zama".into()));
    s.update(Message::CreatePasswordChanged("p".repeat(40)));
    assert_eq!(s.create_form().password.len(), MAX_PASSWORD);
    assert_eq!(
        s.update(Message::ConfirmCreateGame),
        vec![Action::HostGame { name: "Battle of Zama".into(), password: "p".repeat(MAX_PASSWORD) }]
    );
    assert_eq!(s.mode(), ViewMode::Browser);
    s.update(Message::OpenCreateModal);
    assert!(s.update(Message::CancelCreateGame).is_empty());
    assert_eq!(s.mode(), ViewMode::Browser);
    // the lobby entering its game room takes over the open form
    s.update(Message::OpenCreateModal);
    s.refresh_snapshot(staging(true, true));
    assert_eq!(s.mode(), ViewMode::Staging);
}

#[test]
fn the_game_room_asks_the_lobby() {
    let mut host = LanLobbyScreen::new(Assets::synthetic(), staging(true, false));
    assert!(host.update(Message::LaunchGame).is_empty(), "not everyone is ready");
    assert!(host.update(Message::ToggleReady).is_empty(), "the host has no ready flag");
    assert_eq!(host.update(Message::KickPlayer(ClientId(2))), vec![Action::KickPlayer(ClientId(2))]);
    assert!(host.update(Message::KickPlayer(ClientId(1))).is_empty(), "not the host itself");
    assert_eq!(host.update(Message::CyclePlayerTeam(1)), vec![Action::SetSlotTeam { slot: 1, team: 3 }]);
    // the next colour no one else has: 1 is the other player's, so 0 -> 2
    assert_eq!(host.update(Message::CyclePlayerColor(0)), vec![Action::SetSlotColor { slot: 0, color: 2 }]);
    assert_eq!(host.update(Message::LeaveGame), vec![Action::LeaveGame]);
    let mut ready_host = LanLobbyScreen::new(Assets::synthetic(), staging(true, true));
    assert_eq!(ready_host.update(Message::LaunchGame), vec![Action::LaunchGame]);

    let mut client = LanLobbyScreen::new(Assets::synthetic(), staging(false, false));
    assert_eq!(client.update(Message::ToggleReady), vec![Action::ToggleReady]);
    assert!(client.update(Message::LaunchGame).is_empty());
    assert!(client.update(Message::KickPlayer(ClientId(1))).is_empty());
    assert!(client.update(Message::CyclePlayerTeam(0)).is_empty(), "not the client's slot");
    assert_eq!(client.update(Message::CyclePlayerTeam(1)), vec![Action::SetSlotTeam { slot: 1, team: 3 }]);
    // the team wraps to "none"
    let mut wrap = staging(false, false);
    wrap.staging_players[1].team = 4;
    let mut c = LanLobbyScreen::new(Assets::synthetic(), wrap);
    assert_eq!(c.update(Message::CyclePlayerTeam(1)), vec![Action::SetSlotTeam { slot: 1, team: 0 }]);
}

#[test]
fn the_room_chat_sends_lines_and_team_lines() {
    let mut s = LanLobbyScreen::new(Assets::synthetic(), staging(false, false));
    assert!(s.update(Message::SendChat).is_empty());
    s.update(Message::ChatInputChanged("  hello  ".into()));
    assert_eq!(s.update(Message::SendChat), vec![Action::SendChat { text: "hello".into(), team: false }]);
    assert_eq!(s.chat_input(), "");
    s.update(Message::ToggleTeamChat);
    assert!(s.team_chat());
    s.update(Message::ChatInputChanged("flank".into()));
    assert_eq!(s.update(Message::SendChat), vec![Action::SendChat { text: "flank".into(), team: true }]);
}

// ---- level 2: interaction (headless, the CPU renderer)

#[test]
fn the_browser_widgets_send_their_messages() {
    theme::load_test_fonts();
    let s = LanLobbyScreen::new(Assets::synthetic(), browser());
    let mut ui = simulator(&s);
    ui.find("Games: 3 (3)").expect("the list summary");
    ui.find("The game is already in progress.").expect("a status");
    ui.click("Private Tournament").expect("a game row");
    ui.click("Refresh List").expect("Refresh List");
    ui.click("Join Game").expect("Join Game");
    ui.click("Host Game").expect("Host Game");
    ui.click("Logout").expect("Logout");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            Message::SelectGame(key(11)),
            Message::RefreshGames,
            Message::JoinSelectedGame,
            Message::OpenCreateModal,
            Message::Back,
        ]
    );
    let mut keys = probe_keys(&s);
    keys.sort();
    assert_eq!(
        keys,
        vec![
            "lan_back",
            "lan_game_row_0",
            "lan_game_row_1",
            "lan_game_row_2",
            "lan_host",
            "lan_join",
            "lan_player_name",
            "lan_refresh",
        ]
    );
}

#[test]
fn the_forms_send_their_messages() {
    theme::load_test_fonts();
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    s.update(Message::OpenCreateModal);
    let mut ui = simulator(&s);
    ui.find("Host Game...").expect("the form's title");
    ui.click("Create Game").expect("Create Game");
    ui.click("Cancel").expect("Cancel");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::ConfirmCreateGame, Message::CancelCreateGame]);
    let keys = probe_keys(&s);
    assert!(keys.ends_with(&["lan_create_name", "lan_create_password", "lan_create_confirm", "lan_create_cancel"]));

    let mut p = LanLobbyScreen::new(Assets::synthetic(), browser());
    p.update(Message::SelectGame(key(11)));
    p.update(Message::JoinSelectedGame);
    let mut ui = simulator(&p);
    ui.find("Enter Password...").expect("the prompt's title");
    ui.click("OK").expect("OK");
    ui.click("Cancel").expect("Cancel");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::ConfirmJoin, Message::CancelJoin]);
    assert!(probe_keys(&p).ends_with(&["lan_join_password", "lan_join_confirm", "lan_join_cancel"]));
}

#[test]
fn the_game_room_widgets_send_their_messages() {
    theme::load_test_fonts();
    let s = LanLobbyScreen::new(Assets::synthetic(), staging(true, true));
    let mut ui = simulator(&s);
    ui.find("Battle of Zama").expect("the game's name");
    ui.find("Medium").expect("an option");
    ui.find("Brutus: rush left").expect("a team line");
    ui.click("Kick").expect("Kick");
    ui.click("Start Game").expect("Start Game");
    ui.click("Dissolve Game").expect("the host's leave");
    ui.click("Send").expect("Send");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![Message::KickPlayer(ClientId(2)), Message::LaunchGame, Message::LeaveGame, Message::SendChat]
    );
    let keys = probe_keys(&s);
    for k in ["lan_slot_team_0", "lan_slot_color_1", "lan_slot_kick_1", "lan_chat_input", "lan_launch", "lan_leave"] {
        assert!(keys.contains(&k), "{k}");
    }
    assert!(!keys.contains(&"lan_slot_kick_0"), "no kick for the host");

    let c = LanLobbyScreen::new(Assets::synthetic(), staging(false, false));
    let mut ui = simulator(&c);
    ui.click("Ready").expect("Ready");
    ui.click("Leave Game").expect("Leave Game");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::ToggleReady, Message::LeaveGame]);
    let keys = probe_keys(&c);
    assert!(keys.contains(&"lan_ready") && !keys.contains(&"lan_launch") && !keys.contains(&"lan_slot_kick_1"));
}

// ---- level 3: pixels (the CPU renderer's golden hashes)

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
}

#[test]
fn pixels_of_the_browser_the_forms_and_the_game_room() {
    theme::load_test_fonts();
    let shot = |s: &LanLobbyScreen, name: &str| check(&mut simulator(s), name);
    let b = shot(&LanLobbyScreen::new(Assets::synthetic(), browser()), "lan_lobby_browser");
    let mut create = LanLobbyScreen::new(Assets::synthetic(), browser());
    create.update(Message::OpenCreateModal);
    let c = shot(&create, "lan_lobby_create_modal");
    let mut prompt = LanLobbyScreen::new(Assets::synthetic(), browser());
    prompt.update(Message::SelectGame(key(11)));
    prompt.update(Message::JoinSelectedGame);
    let p = shot(&prompt, "lan_lobby_password");
    let h = shot(&LanLobbyScreen::new(Assets::synthetic(), staging(true, true)), "lan_lobby_staging_host");
    let j = shot(&LanLobbyScreen::new(Assets::synthetic(), staging(false, false)), "lan_lobby_staging_client");
    assert_ne!(b, c);
    assert_ne!(c, p);
    assert_ne!(b, h);
    assert_ne!(h, j);
}

#[test]
fn control_actions_dispatch_to_lan_lobby_variants() {
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    assert!(s.update(Message::RefreshGames).iter().any(|a| matches!(a, Action::RefreshGames)));
    assert!(!s.update(Message::Back).is_empty());
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = LanLobbyScreen::new(Assets::synthetic(), browser());
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("lan_lobby_browser", |size| s.view::<Cpu>(size));
    let st = LanLobbyScreen::new(Assets::synthetic(), staging(true, true));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("lan_lobby_staging", |size| st.view::<Cpu>(size));
}
