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
            address: "192.168.0.10".into(),
            players: 2,
            max_players: 4,
            ping: Some(12),
            has_password: false,
            in_progress: false,
            joinable: true,
            skill: 0,
            details: info::Details { can_query: true, ..Default::default() },
            starting_epoch: "Prehistoric Age".into(),
            map_type: "Continental".into(),
        },
        LanGameRow {
            key: key(11),
            name: "Private Tournament".into(),
            address: "192.168.0.11".into(),
            players: 1,
            max_players: 8,
            ping: Some(25),
            has_password: true,
            in_progress: false,
            joinable: true,
            skill: 2,
            details: info::Details { can_query: true, ..Default::default() },
            starting_epoch: "Stone Age".into(),
            map_type: "Highlands".into(),
        },
        LanGameRow {
            key: key(12),
            name: "Late Game".into(),
            address: "192.168.0.12".into(),
            players: 4,
            max_players: 4,
            ping: Some(40),
            has_password: false,
            in_progress: true,
            joinable: false,
            skill: 0,
            details: info::Details { can_query: true, ..Default::default() },
            starting_epoch: "Imperial Age".into(),
            map_type: "Scenario".into(),
        },
    ]
}

struct FakeHost;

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
}

#[test]
fn the_browser_cannot_enter_the_game_tab() {
    let mut screen = LanLobbyScreen::new(Assets::synthetic(), browser());
    assert!(screen.update(Message::SelectTab(LanTab::Game)).is_empty());
    assert_eq!(screen.snapshot().active_tab, LanTab::Lan);
}

fn browser() -> Snapshot {
    Snapshot::read(&mut FakeHost)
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
    // no text is missing (a missing one shows its id, "Resource.Name")
    let all = [
        &t.title,
        &t.name,
        &t.list_summary,
        &t.game_name,
        &t.game_address,
        &t.players,
        &t.ping,
        &t.add,
        &t.remove,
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
fn snapshots_read_the_browser() {
    let b = browser();
    assert_eq!(b.mode, ViewMode::Browser);
    assert_eq!(b.games.len(), 3);
    // no game selected until one is clicked (the lobby's list shows none)
    assert_eq!(b.selected_game, None);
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
    // nothing selected: Join does nothing; an open game joins at once
    assert!(s.update(Message::JoinSelectedGame).is_empty());
    s.update(Message::SelectGame(key(10)));
    assert_eq!(
        s.update(Message::JoinSelectedGame),
        vec![Action::JoinGame {
            target: info::Target { server: Server::Lan(key(10)), name: "Roman Conquest".into() },
            password: String::new()
        }]
    );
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
    assert_eq!(
        s.update(Message::ConfirmJoin),
        vec![Action::JoinGame {
            target: info::Target { server: Server::Lan(key(11)), name: "Private Tournament".into() },
            password: "caesar".into()
        }]
    );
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
}

// ---- level 2: interaction (headless, the CPU renderer)

#[test]
fn the_browser_widgets_send_their_messages() {
    theme::load_test_fonts();
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    s.update(Message::SelectGame(key(10)));
    let mut ui = simulator(&s);
    ui.find("Games: 3 (3)").expect("the list summary");
    // the rows' columns are the lobby's: starting epoch and map type, not a status
    ui.find("Prehistoric Age").expect("a starting epoch");
    ui.find("Highlands").expect("a map type");
    ui.find("4/4").expect("a game's players");
    assert!(ui.find("The game is already in progress.").is_err(), "the list shows no status column");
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
            "lan_tab_direct",
            "lan_tab_game",
            "lan_tab_help",
            "lan_tab_lan",
            "lan_tab_options",
            "won_filter_epoch",
            "won_filter_map",
            "won_filter_name",
            "won_filter_players",
            "won_filter_skill",
            "won_game_info",
            "won_sort_epoch",
            "won_sort_icon",
            "won_sort_map",
            "won_sort_name",
            "won_sort_players",
            "won_sort_skill",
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
fn pixels_of_the_browser_and_forms() {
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
    assert_ne!(b, c);
    assert_ne!(c, p);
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
    let direct = LanLobbyScreen::new(Assets::synthetic(), direct_connect());
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("direct_connect", |size| direct.view::<Cpu>(size));
}

fn direct_connect() -> Snapshot {
    let mut snap = browser();
    snap.active_tab = LanTab::DirectConnect;
    snap.direct_games = vec![LanGameRow {
        key: key(20),
        name: "Direct Match".into(),
        address: "10.0.0.20".into(),
        players: 1,
        max_players: 4,
        ping: Some(8),
        has_password: false,
        in_progress: false,
        joinable: true,
        skill: 1,
        details: info::Details {
            show: true,
            can_query: true,
            options: Some(ee_won_lobby::lanview::GameOptions([0, 2, 0, 2, 2, 8, 1, 1, 1, 500, 0, 1, 0, 1, 0, 0])),
            players: vec!["Augustus".into()],
            ..Default::default()
        },
        starting_epoch: "Copper Age".into(),
        map_type: "Mediterranean".into(),
    }];
    snap.selected_game = Some(key(20));
    snap
}

#[test]
fn direct_connect_tab_switches_and_dispatches_actions() {
    theme::load_test_fonts();
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    // Clicking Direct Connect tab switches tab and asks the lobby to switch tabs.
    {
        let mut ui = simulator(&s);
        ui.click("Direct Connect").expect("Direct Connect tab");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert_eq!(msgs, vec![Message::SelectTab(LanTab::DirectConnect)]);
    }
    assert_eq!(s.update(Message::SelectTab(LanTab::DirectConnect)), vec![Action::SelectTab(LanTab::DirectConnect)]);
    assert_eq!(s.snapshot().active_tab, LanTab::DirectConnect);

    // Direct Connect view shows Game Address & Ping headers and Add / Remove / Join / Host / Refresh buttons.
    let dc = LanLobbyScreen::new(Assets::synthetic(), direct_connect());
    {
        let mut ui = simulator(&dc);
        ui.find("Game Address").expect("Game Address header");
        ui.find("Ping").expect("Ping header");
        ui.find("10.0.0.20").expect("direct game address");
        ui.click("Add").expect("Add button");
        ui.click("Remove").expect("Remove button");
        ui.click("Join Game").expect("Join Game button");
        ui.click("Host Game").expect("Host Game button");
        ui.click("Refresh List").expect("Refresh List button");
        ui.click("LAN").expect("LAN tab");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert_eq!(
            msgs,
            vec![
                Message::AddDirectConnect,
                Message::RemoveDirectConnect,
                Message::JoinSelectedGame,
                Message::OpenCreateModal,
                Message::RefreshGames,
                Message::SelectTab(LanTab::Lan),
            ]
        );
    }
    let mut dc_mut = LanLobbyScreen::new(Assets::synthetic(), direct_connect());
    assert_eq!(dc_mut.update(Message::AddDirectConnect), vec![Action::AddDirectConnect]);
    assert_eq!(dc_mut.update(Message::RemoveDirectConnect), vec![Action::RemoveDirectConnect(key(20))]);
    assert_eq!(dc_mut.update(Message::SelectTab(LanTab::Lan)), vec![Action::SelectTab(LanTab::Lan)]);

    let keys = probe_keys(&dc);
    assert!(keys.contains(&"lan_dc_add") && keys.contains(&"lan_dc_remove"));
    assert!(!keys.contains(&"lan_player_name"), "inline name input must not overlap Direct Connect Add button");
}

#[test]
fn pixels_of_direct_connect_tab() {
    theme::load_test_fonts();
    let dc = LanLobbyScreen::new(Assets::synthetic(), direct_connect());
    let b = check(&mut simulator(&LanLobbyScreen::new(Assets::synthetic(), browser())), "lan_lobby_browser");
    let d = check(&mut simulator(&dc), "lan_lobby_direct_connect");
    assert_ne!(b, d);
}

fn options_snapshot() -> Snapshot {
    let mut snap = browser();
    snap.active_tab = LanTab::Options;
    snap.options = LobbyOptionsState {
        show_banners: true,
        lobby_sound_effects: true,
        chat_sound_effects: true,
        staging_sound_effects: true,
        lobby_music: true,
        show_games_in_progress: true,
        show_confirmations: true,
        default_tab: "LAN".into(),
        connection_speed_index: 2,
        usernames: vec!["Augustus".into(), "Octavian".into()],
        selected_username: "Augustus".into(),
        public_address: "255.255.255.255".into(),
        local_address: "10.0.0.1".into(),
        lan_broadcast_port: 8601,
    };
    snap
}

#[test]
fn options_tab_renders_and_dispatches_actions() {
    theme::load_test_fonts();
    let mut s = LanLobbyScreen::new(Assets::synthetic(), options_snapshot());
    {
        let mut ui = simulator(&s);
        ui.find("Common Options").expect("Common Options title");
        ui.find("Advanced Network Options").expect("Network Options title");
        ui.find("Public Address: 255.255.255.255").expect("Public Address");
        ui.find("Local Address: 10.0.0.1").expect("Local Address");
        ui.find("LAN Broadcast Port: 8601").expect("LAN Broadcast Port");
        ui.click("Show Banners").expect("Show Banners check");
        ui.click("Sound: Lobby Music").expect("Lobby Music check");
        ui.click("Add").expect("Add username");
        ui.click("Remove").expect("Remove username");
        ui.click("Change").expect("Change port");
        ui.click("Choose Network Adapter...").expect("Choose Network Adapter");
        ui.click("Reset Filters").expect("Reset Filters");
        ui.click("Restore Defaults").expect("Restore Defaults");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert_eq!(
            msgs,
            vec![
                Message::ToggleOptionFlag(LobbyOptionFlag::ShowBanners),
                Message::ToggleOptionFlag(LobbyOptionFlag::LobbyMusic),
                Message::AddLanUsername,
                Message::RemoveLanUsername,
                Message::ChangeLanBroadcastPort,
                Message::ChooseNetworkAdapter,
                Message::ResetFilters,
                Message::RestoreDefaults,
            ]
        );
    }
    assert_eq!(
        s.update(Message::ToggleOptionFlag(LobbyOptionFlag::ShowBanners)),
        vec![Action::SetOptionFlag { flag: LobbyOptionFlag::ShowBanners, value: false }]
    );
    assert_eq!(s.update(Message::CycleDefaultTab), vec![Action::SetDefaultTab("Direct Connect".into())]);
    assert_eq!(s.update(Message::CycleConnectionSpeed), vec![Action::SetConnectionSpeed(3)]);
    assert_eq!(s.update(Message::CycleLanUsername), vec![Action::SetPlayerName("Octavian".into())]);
    assert_eq!(s.update(Message::ChangeLanBroadcastPort), vec![Action::ChangeLanBroadcastPort]);
    assert_eq!(s.update(Message::ChooseNetworkAdapter), vec![Action::ChooseNetworkAdapter]);
    assert_eq!(s.update(Message::ResetFilters), vec![Action::ResetFilters]);
    assert_eq!(s.update(Message::RestoreDefaults), vec![Action::RestoreDefaults]);

    let keys = probe_keys(&s);
    for k in [
        "lan_opt_banners",
        "lan_opt_lobby_sfx",
        "lan_opt_chat_sfx",
        "lan_opt_staging_sfx",
        "lan_opt_music",
        "lan_opt_in_progress",
        "lan_opt_confirm",
        "lan_opt_default_tab",
        "lan_opt_speed",
        "lan_opt_username",
        "lan_opt_user_add",
        "lan_opt_user_remove",
        "lan_opt_change_port",
        "lan_opt_adapter",
        "lan_opt_reset_filters",
        "lan_opt_restore_defaults",
    ] {
        assert!(keys.contains(&k), "missing probe key {k}");
    }
}

#[test]
fn pixels_of_options_tab() {
    theme::load_test_fonts();
    let opt = LanLobbyScreen::new(Assets::synthetic(), options_snapshot());
    let b = check(&mut simulator(&LanLobbyScreen::new(Assets::synthetic(), browser())), "lan_lobby_browser");
    let o = check(&mut simulator(&opt), "lan_lobby_options");
    assert_ne!(b, o);
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("lan_lobby_options", |size| opt.view::<Cpu>(size));
}

fn help_snapshot() -> Snapshot {
    let mut snap = browser();
    snap.active_tab = LanTab::Help;
    snap.help = HelpBrowserState {
        text: "Online Play Help\n\nWelcome to the Online Multiplayer system.".into(),
        status: String::new(),
        can_back: false,
        can_forward: false,
        can_stop: false,
    };
    snap
}

#[test]
fn help_tab_renders_and_dispatches_navigation_actions() {
    theme::load_test_fonts();
    let mut s = LanLobbyScreen::new(Assets::synthetic(), help_snapshot());
    {
        let mut ui = simulator(&s);
        // the page a line at a time, as the lobby's browser lays it out (paragraphs, an empty line between)
        ui.find("Online Play Help").expect("help viewer title line");
        ui.find("Welcome to the Online Multiplayer system.").expect("help viewer text line");
        ui.find("Status").expect("Status label");
        ui.find("Find").expect("Find group label");
        ui.click("Refresh").expect("Refresh button");
        ui.click("Home").expect("Home button");
        ui.click("Case Sensitive").expect("Case Sensitive checkbox");
        ui.click("Find Next").expect("Find Next button");
        ui.click("Find Prev").expect("Find Prev button");
        let msgs: Vec<Message> = ui.into_messages().collect();
        assert_eq!(
            msgs,
            vec![
                Message::HelpRefresh,
                Message::HelpHome,
                Message::HelpToggleCaseSensitive,
                Message::HelpFindNext,
                Message::HelpFindPrev,
            ]
        );
    }
    assert_eq!(s.update(Message::HelpRefresh), vec![Action::HelpAction(HelpAction::Refresh)]);
    assert_eq!(s.update(Message::HelpHome), vec![Action::HelpAction(HelpAction::Home)]);
    assert!(s.update(Message::HelpFindChanged("LAN".into())).is_empty());
    assert!(s.update(Message::HelpToggleCaseSensitive).is_empty());
    assert_eq!(
        s.update(Message::HelpFindNext),
        vec![Action::HelpAction(HelpAction::FindNext { query: "LAN".into(), case_sensitive: true })]
    );
    assert_eq!(
        s.update(Message::HelpFindPrev),
        vec![Action::HelpAction(HelpAction::FindPrev { query: "LAN".into(), case_sensitive: true })]
    );

    let keys = probe_keys(&s);
    for k in [
        "lan_help_back",
        "lan_help_forward",
        "lan_help_stop",
        "lan_help_refresh",
        "lan_help_home",
        "lan_help_find_input",
        "lan_help_case",
        "lan_help_find_next",
        "lan_help_find_prev",
    ] {
        assert!(keys.contains(&k), "missing probe key {k}");
    }
}

#[test]
fn pixels_of_help_tab() {
    theme::load_test_fonts();
    let hlp = LanLobbyScreen::new(Assets::synthetic(), help_snapshot());
    let b = check(&mut simulator(&LanLobbyScreen::new(Assets::synthetic(), browser())), "lan_lobby_browser");
    let h = check(&mut simulator(&hlp), "lan_lobby_help");
    assert_ne!(b, h);
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("lan_lobby_help", |size| hlp.view::<Cpu>(size));
}

#[test]
fn the_list_rows_stand_where_the_lobby_paints_them() {
    theme::load_test_fonts();
    let s = LanLobbyScreen::new(Assets::synthetic(), browser());
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let probed = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let row = |i: usize| probed.iter().find(|p| p.key == GAME_ROW_KEYS[i]).expect("a row").bounds;
    // the list area's top-left 2 pixels in, rows the list font's line (or the details arrow's 16) plus 2 tall, from
    // the list's left to its right less the header's end
    let lan = &WonSkinAssets::synthetic().layout.lan;
    let (r0, r1) = (row(0), row(1));
    assert_eq!((r0.x, r0.y), (lan.list_body[0] + 2.0, lan.list_body[1] + 2.0));
    assert_eq!(r1.y, r0.y + r0.height);
    assert!(r0.height >= 18.0);
    assert_eq!(r0.x + r0.width, lan.list_body[2]);
}

#[test]
fn server_columns_sort_and_filter_without_moving_selection_or_leaking_between_tabs() {
    use server_list::Edit::{Filter, Sort};
    use Column::*;
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    let keys =
        |s: &LanLobbyScreen| s.snapshot().visible_games().into_iter().map(|(_, game)| game.key).collect::<Vec<_>>();
    s.update(Message::SelectGame(key(10)));
    s.update(Message::ServerList(Sort(Name)));
    assert_eq!(keys(&s), [key(12), key(11), key(10)]);
    assert_eq!(s.snapshot().selected().unwrap().key, key(10));
    s.update(Message::ServerList(Sort(Name)));
    assert_eq!(keys(&s), [key(10), key(11), key(12)]);
    s.update(Message::ServerList(Sort(Epoch)));
    assert_eq!(keys(&s), [key(10), key(11), key(12)]);
    s.update(Message::ServerList(Filter(Players, ">0 NotFull".into())));
    s.update(Message::ServerList(Filter(Skill, ">1 <=3".into())));
    assert_eq!(keys(&s), [key(11)]);
    assert!(s.snapshot().selected().is_none());
    s.update(Message::SelectGame(key(10)));
    assert!(s.update(Message::JoinSelectedGame).is_empty());
    s.refresh_snapshot(direct_connect());
    assert_eq!(keys(&s), [key(20)]);
    s.update(Message::ServerList(Filter(Address, "10.0.1".into())));
    assert!(keys(&s).is_empty());
    assert!(s.update(Message::RemoveDirectConnect).is_empty());
    s.refresh_snapshot(browser());
    assert_eq!(keys(&s), [key(11)]);
    s.update(Message::ResetFilters);
    assert_eq!(keys(&s), [key(10), key(11), key(12)]);
    s.refresh_snapshot(direct_connect());
    assert_eq!(keys(&s), [key(20)]);
}

#[test]
fn column_headers_accept_clicks_and_filter_edits_at_both_sizes() {
    use server_list::Edit::{Filter, Sort};
    theme::load_test_fonts();
    let s = LanLobbyScreen::new(Assets::synthetic(), browser());
    for size in [SIZE, Size::new(800., 600.)] {
        let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.));
        let probes = ee_iced::probe::probe(s.view::<Cpu>(size), size, &mut renderer);
        let mut ui = Simulator::with_size(Settings::default(), size, s.view::<Cpu>(size));
        for key in ["won_sort_name", "won_filter_name"] {
            let point = probes.iter().find(|p| p.key == key).unwrap().bounds.center();
            ui.point_at(point);
            ui.simulate(ee_iced::events::click_at(point));
        }
        ui.typewrite("R");
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [Message::ServerList(Sort(Column::Name)), Message::ServerList(Filter(Column::Name, "R".into())),]
        );
    }
}

#[test]
fn the_column_arrow_opens_a_menu_of_localized_presets() {
    theme::load_test_fonts();
    let s = LanLobbyScreen::new(Assets::synthetic(), browser());
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.));
    let probes = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let input = probes.iter().find(|p| p.key == "won_filter_players").unwrap().bounds;
    let mut ui = simulator(&s);
    // The localized Open preset follows No Filter and Add/Remove.
    let arrow = iced_core::Point::new(input.x + input.width + 9., input.center_y());
    let open = iced_core::Point::new(input.center_x(), input.y + 77.);
    for point in [arrow, open] {
        ui.point_at(point);
        ui.simulate(ee_iced::events::click_at(point));
    }
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        [Message::ServerList(server_list::Edit::Filter(Column::Players, "Open".into()))]
    );
}

#[test]
fn game_info_toggles_details_and_context_actions_validate_the_live_target() {
    use iced_core::{mouse, Event as Input};
    use info::{Event, Request, Target};
    theme::load_test_fonts();
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    let target = Target { server: Server::Lan(key(10)), name: "Roman Conquest".into() };
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.));
    let probes = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let point = probes.iter().find(|p| p.key == "won_game_info").unwrap().bounds.center();
    let mut ui = simulator(&s);
    ui.point_at(point);
    ui.simulate(ee_iced::events::click_at(point));
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert_eq!(messages, [Message::GameInfo(Event(target.clone(), Choice::Request(Request::Show)))]);
    assert_eq!(s.update(messages[0].clone()), [Action::Inspect(target.clone(), Request::Show)]);
    let mut ui = simulator(&s);
    ui.click("Roman Conquest").unwrap();
    ui.simulate([Input::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))]);
    let menu = ui.into_messages().last().unwrap();
    assert_eq!(menu, Message::GameInfo(Event(target.clone(), Choice::Menu)));
    s.update(menu);
    let keys = probe_keys(&s);
    assert!(keys.contains(&"won_game_menu_query") && keys.contains(&"won_game_menu_show"));
    assert!(!keys.contains(&"won_game_menu_ping") && !keys.contains(&"won_game_menu_remove"));
    let mut replacement = browser();
    replacement.games[0].name = "New game".into();
    s.refresh_snapshot(replacement);
    assert!(!probe_keys(&s).contains(&"won_game_menu_join"));
    assert!(s.update(Message::GameInfo(Event(target, Choice::Join))).is_empty());

    s.refresh_snapshot(direct_connect());
    let direct = Target { server: Server::Direct(key(20)), name: "Direct Match".into() };
    s.update(Message::GameInfo(Event(direct.clone(), Choice::Menu)));
    let mut ui = simulator(&s);
    for label in ["Copper Age", "Augustus", "Hide Details", "Remove Game", "Ping Game", "Query Details"] {
        ui.find(label).unwrap();
    }
    drop(ui);
    assert_eq!(s.update(Message::GameInfo(Event(direct, Choice::Remove))), [Action::RemoveDirectConnect(key(20))]);
}

#[test]
fn lan_filter_menu_saves_and_removes_the_typed_value() {
    use ee_won_lobby::server_filter::{Field, PresetChange, Presets};
    use server_list::Edit;
    theme::load_test_fonts();
    let mut s = LanLobbyScreen::new(Assets::synthetic(), browser());
    let click_second = |s: &LanLobbyScreen| {
        let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.));
        let probes = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
        let input = probes.iter().find(|p| p.key == "won_filter_name").unwrap().bounds;
        let mut ui = simulator(s);
        for point in [
            iced_core::Point::new(input.x + input.width + 9., input.center_y()),
            iced_core::Point::new(input.center_x(), input.y + 55.),
        ] {
            ui.point_at(point);
            ui.simulate(ee_iced::events::click_at(point));
        }
        ui.into_messages().collect::<Vec<_>>()
    };
    s.update(Message::ServerList(Edit::Filter(Column::Name, "Roman".into())));
    for remove in [false, true] {
        let messages = click_second(&s);
        assert_eq!(messages, [Message::ServerList(Edit::Preset(Column::Name, "Roman".into(), remove))]);
        assert_eq!(
            s.update(messages[0].clone()),
            [Action::Preset(PresetChange { field: Field::Name, value: "Roman".into(), remove })]
        );
        if !remove {
            let mut updated = browser();
            updated.texts.server_labels.restore_presets(Presets::from([(Field::Name, vec!["Roman".into()])]));
            s.refresh_snapshot(updated);
            assert_eq!(s.snapshot.visible_games().len(), 1);
        }
    }
    assert_eq!(s.snapshot.visible_games().len(), 3);
}

#[test]
fn stopping_refresh_preserves_the_lan_and_direct_lists() {
    theme::load_test_fonts();
    for mut data in [browser(), direct_connect()] {
        data.pending_pings = 7;
        let mut screen = LanLobbyScreen::new(Assets::synthetic(), data.clone());
        let mut ui = simulator(&screen);
        ui.find("Pinging: 7 left").expect("all outstanding requests, including hidden games");
        ui.click("Stop Refresh").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::StopRefresh]);
        data.pending_pings = 0;
        screen.refresh_snapshot(data);
        assert_eq!(screen.update(Message::StopRefresh), [Action::StopRefresh]);
        let mut ui = simulator(&screen);
        ui.click("Refresh List").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::RefreshGames]);
    }
}

#[test]
fn double_clicking_a_game_respects_password_and_progress() {
    theme::load_test_fonts();
    for (id, name) in [(10, "Roman Conquest"), (11, "Private Tournament"), (12, "Late Game")] {
        let mut screen = LanLobbyScreen::new(Assets::synthetic(), browser());
        screen.update(Message::SelectGame(key(id)));
        let mut ui = simulator(&screen);
        ui.click(name).unwrap();
        ui.click(name).unwrap();
        let actions: Vec<_> =
            ui.into_messages().collect::<Vec<_>>().into_iter().flat_map(|m| screen.update(m)).collect();
        if id == 10 {
            assert_eq!(
                actions,
                [Action::JoinGame {
                    target: info::Target { server: Server::Lan(key(10)), name: "Roman Conquest".into() },
                    password: String::new()
                }]
            );
        } else {
            assert!(actions.is_empty());
        }
        assert_eq!(screen.mode(), if id == 11 { ViewMode::PasswordPrompt } else { ViewMode::Browser });
    }
}

#[test]
fn a_reused_address_or_unavailable_game_cancels_the_password_prompt() {
    for changed in [0, 1, 2, 3] {
        let mut screen = LanLobbyScreen::new(Assets::synthetic(), browser());
        screen.update(Message::SelectGame(key(11)));
        screen.update(Message::JoinSelectedGame);
        screen.update(Message::JoinPasswordChanged("draft".into()));
        let mut next = browser();
        match changed {
            0 => next.games[1].name = "Replacement".into(),
            1 => next.games[1].joinable = false,
            2 => next.games[1].has_password = false,
            _ => next.games.clear(),
        }
        screen.refresh_snapshot(next);
        assert_eq!(screen.mode(), ViewMode::Browser);
        assert_eq!(screen.join_password(), "");
        assert!(screen.update(Message::ConfirmJoin).is_empty());
    }
}

#[test]
fn joining_a_saved_address_uses_the_selected_direct_connect_row() {
    let mut data = direct_connect();
    data.direct_games[0].key = key(10);
    data.selected_game = Some(key(10));
    let mut screen = LanLobbyScreen::new(Assets::synthetic(), data);
    let target = info::Target { server: Server::Direct(key(10)), name: "Direct Match".into() };
    assert_eq!(screen.update(Message::JoinSelectedGame), [Action::JoinGame { target, password: String::new() }]);
    screen.update(Message::SelectTab(LanTab::Lan));
    assert!(screen.snapshot().selected().is_none());
    assert!(screen.update(Message::JoinSelectedGame).is_empty());
}

#[test]
fn browsing_a_joined_lan_game_enables_return_and_blocks_replacement() {
    theme::load_test_fonts();
    let mut snapshot = browser();
    snapshot.in_staging = true;
    snapshot.selected_game = Some(snapshot.games[0].key);
    let mut s = LanLobbyScreen::new(Assets::synthetic(), snapshot);
    let mut ui = simulator(&s);
    ui.click("Game").unwrap();
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::SelectTab(LanTab::Game)]);
    for msg in [
        Message::JoinSelectedGame,
        Message::OpenCreateModal,
        Message::ConfirmCreateGame,
        Message::PlayerNameChanged("Other".into()),
    ] {
        assert!(s.update(msg).is_empty());
    }
    assert_eq!(s.snapshot().mode, ViewMode::Browser);
    assert_eq!(s.update(Message::SelectTab(LanTab::Game)), [Action::SelectTab(LanTab::Game)]);
    s.refresh_snapshot(browser());
    assert!(s.update(Message::SelectTab(LanTab::Game)).is_empty());
}
