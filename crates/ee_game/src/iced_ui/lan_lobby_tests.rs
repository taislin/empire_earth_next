//! Unit tests (Levels 1–3) for the iced LAN Lobby screens (`lan_lobby.rs`).

use super::*;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

struct FakeLanLobbyHost {
    player_name: String,
    games: Vec<LanGameRow>,
    chat: Vec<ChatEntry>,
    in_staging: bool,
    is_host: bool,
    is_ready: bool,
    staging_players: Vec<StagingPlayer>,
    game_settings: GameSettingsSummary,
    status_banner: String,
}

impl LanLobbyHost for FakeLanLobbyHost {
    fn player_name(&mut self) -> String {
        self.player_name.clone()
    }
    fn games(&mut self) -> Vec<LanGameRow> {
        self.games.clone()
    }
    fn chat_log(&mut self) -> Vec<ChatEntry> {
        self.chat.clone()
    }
    fn in_staging(&mut self) -> bool {
        self.in_staging
    }
    fn is_host(&mut self) -> bool {
        self.is_host
    }
    fn is_ready(&mut self) -> bool {
        self.is_ready
    }
    fn staging_players(&mut self) -> Vec<StagingPlayer> {
        self.staging_players.clone()
    }
    fn game_settings(&mut self) -> GameSettingsSummary {
        self.game_settings.clone()
    }
    fn status_banner(&mut self) -> String {
        self.status_banner.clone()
    }
}

fn sample_games() -> Vec<LanGameRow> {
    vec![
        LanGameRow {
            id: 101,
            name: "Roman Conquest 2v2".into(),
            host: "Caesar".into(),
            players: 2,
            max_players: 4,
            ping_ms: 8,
            has_password: false,
            map_type: "Mediterranean".into(),
            status: GameStatus::Open,
        },
        LanGameRow {
            id: 102,
            name: "Private Tournament".into(),
            host: "Alexander".into(),
            players: 4,
            max_players: 4,
            ping_ms: 14,
            has_password: true,
            map_type: "Continental".into(),
            status: GameStatus::Full,
        },
        LanGameRow {
            id: 103,
            name: "Epoch Rush".into(),
            host: "Napoleon".into(),
            players: 3,
            max_players: 6,
            ping_ms: 21,
            has_password: false,
            map_type: "Plains".into(),
            status: GameStatus::InProgress,
        },
    ]
}

fn sample_chat() -> Vec<ChatEntry> {
    vec![
        ChatEntry { sender: String::new(), text: "Connected to LAN discovery on port 33336.".into(), is_system: true },
        ChatEntry { sender: "Caesar".into(), text: "Anyone up for a 2v2 on Mediterranean?".into(), is_system: false },
        ChatEntry { sender: "Alexander".into(), text: "Joining in a second!".into(), is_system: false },
    ]
}

fn sample_staging_players(local_is_host: bool, client_ready: bool) -> Vec<StagingPlayer> {
    vec![
        StagingPlayer {
            id: 1,
            slot: 0,
            name: "Caesar".into(),
            team: 1,
            civ: "Ancient Greece".into(),
            color_idx: 0,
            ready: true,
            is_host: true,
            is_local: local_is_host,
            ping_ms: 0,
        },
        StagingPlayer {
            id: 2,
            slot: 1,
            name: "Hannibal".into(),
            team: 2,
            civ: "Babylon".into(),
            color_idx: 1,
            ready: client_ready,
            is_host: false,
            is_local: !local_is_host,
            ping_ms: 9,
        },
    ]
}

fn sample_browser_snapshot() -> Snapshot {
    Snapshot {
        mode: ViewMode::Browser,
        player_name: "Commander".into(),
        games: sample_games(),
        selected_game: Some(0),
        chat: sample_chat(),
        staging_players: Vec::new(),
        game_settings: GameSettingsSummary::default(),
        is_host: false,
        is_ready: false,
        status_banner: "LAN Discovery Active".into(),
    }
}

fn sample_staging_snapshot(is_host: bool, client_ready: bool) -> Snapshot {
    Snapshot {
        mode: ViewMode::Staging,
        player_name: if is_host { "Caesar".into() } else { "Hannibal".into() },
        games: Vec::new(),
        selected_game: None,
        chat: vec![
            ChatEntry { sender: String::new(), text: "Entered staging room.".into(), is_system: true },
            ChatEntry { sender: "Caesar".into(), text: "Pick your civs and click Ready.".into(), is_system: false },
        ],
        staging_players: sample_staging_players(is_host, client_ready),
        game_settings: GameSettingsSummary {
            game_name: "Roman Conquest 2v2".into(),
            map_type: "Mediterranean".into(),
            map_size: "Large".into(),
            starting_epoch: "Copper Age".into(),
            ending_epoch: "Imperial Age".into(),
            resources: "Standard".into(),
            max_players: 4,
        },
        is_host,
        is_ready: is_host || client_ready,
        status_banner: "In Staging Room".into(),
    }
}

fn simulator(s: &LanLobbyScreen) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Pure Logic

#[test]
fn snapshot_read_builds_browser_and_staging_from_host() {
    let mut host = FakeLanLobbyHost {
        player_name: "Scipio".into(),
        games: sample_games(),
        chat: sample_chat(),
        in_staging: false,
        is_host: false,
        is_ready: false,
        staging_players: Vec::new(),
        game_settings: GameSettingsSummary::default(),
        status_banner: "LAN Discovery Active".into(),
    };
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.mode, ViewMode::Browser);
    assert_eq!(snap.player_name, "Scipio");
    assert_eq!(snap.games.len(), 3);
    assert_eq!(snap.selected_game, Some(0));
    assert_eq!(snap.chat.len(), 3);

    host.in_staging = true;
    host.is_host = true;
    host.is_ready = true;
    host.staging_players = sample_staging_players(true, true);
    let staging = Snapshot::read(&mut host);
    assert_eq!(staging.mode, ViewMode::Staging);
    assert!(staging.is_host);
    assert!(staging.all_players_ready());
    assert_eq!(staging.ready_counts(), (2, 2));
}

#[test]
fn browser_messages_update_state_and_emit_actions() {
    let mut s = LanLobbyScreen::new(Assets::synthetic(), sample_browser_snapshot());
    assert_eq!(s.mode(), ViewMode::Browser);

    assert_eq!(s.update(Message::PlayerNameChanged("Augustus".into())), vec![Action::SetPlayerName("Augustus".into())]);
    assert_eq!(s.snapshot().player_name, "Augustus");

    assert_eq!(s.update(Message::RefreshGames), vec![Action::RefreshGames]);

    // Joinable game (index 0) emits JoinGame
    assert_eq!(
        s.update(Message::JoinSelectedGame),
        vec![Action::JoinGame { game_id: 101, game_name: "Roman Conquest 2v2".into() }]
    );

    // Selecting Full game (index 1) blocks JoinSelectedGame
    assert!(s.update(Message::SelectGame(1)).is_empty());
    assert_eq!(s.snapshot().selected_game, Some(1));
    assert!(s.update(Message::JoinSelectedGame).is_empty());

    // Selecting InProgress game (index 2) also blocks JoinSelectedGame
    assert!(s.update(Message::SelectGame(2)).is_empty());
    assert!(s.update(Message::JoinSelectedGame).is_empty());

    // Chat input + send
    assert!(s.update(Message::ChatInputChanged("   ".into())).is_empty());
    assert!(s.update(Message::SendChat).is_empty());
    assert!(s.update(Message::ChatInputChanged("gl hf!".into())).is_empty());
    assert_eq!(s.chat_input(), "gl hf!");
    assert_eq!(s.update(Message::SendChat), vec![Action::SendChat("gl hf!".into())]);
    assert_eq!(s.chat_input(), "");
    assert_eq!(s.snapshot().chat.last().unwrap().text, "gl hf!");
    assert_eq!(s.snapshot().chat.last().unwrap().sender, "Augustus");

    // Back exits lobby
    assert_eq!(s.update(Message::Back), vec![Action::ExitLobby]);
}

#[test]
fn create_modal_flow_and_transitions() {
    let mut s = LanLobbyScreen::new(Assets::synthetic(), sample_browser_snapshot());

    // Open modal
    assert!(s.update(Message::OpenCreateModal).is_empty());
    assert_eq!(s.mode(), ViewMode::CreateModal);

    // Live refresh while modal is open preserves CreateModal
    s.refresh_snapshot(sample_browser_snapshot());
    assert_eq!(s.mode(), ViewMode::CreateModal);

    // Cancel returns to Browser
    assert!(s.update(Message::CancelCreateGame).is_empty());
    assert_eq!(s.mode(), ViewMode::Browser);

    // Re-open, edit fields, confirm
    s.update(Message::OpenCreateModal);
    s.update(Message::CreateGameNameChanged("   ".into()));
    assert!(s.update(Message::ConfirmCreateGame).is_empty(), "blank game name must not confirm");
    assert_eq!(s.mode(), ViewMode::CreateModal);

    s.update(Message::CreateGameNameChanged("Battle of Zama".into()));
    s.update(Message::CreatePasswordChanged("secret".into()));
    s.update(Message::CreateMaxPlayersSelected(3)); // "6"
    s.update(Message::CreateMapTypeSelected(3)); // "Mediterranean"
    assert_eq!(s.create_form().max_players(), 6);
    assert_eq!(s.create_form().map_type(), "Mediterranean");

    let actions = s.update(Message::ConfirmCreateGame);
    assert_eq!(
        actions,
        vec![Action::HostGame {
            game_name: "Battle of Zama".into(),
            password: "secret".into(),
            max_players: 6,
            map_type: "Mediterranean".into(),
        }]
    );
    assert_eq!(s.mode(), ViewMode::Staging);
    assert!(s.snapshot().is_host);
    assert_eq!(s.snapshot().game_settings.game_name, "Battle of Zama");
    assert_eq!(s.snapshot().game_settings.max_players, 6);
}

#[test]
fn staging_room_host_and_client_actions() {
    // Host with unready client: cannot launch until ready
    let mut host_screen = LanLobbyScreen::new(Assets::synthetic(), sample_staging_snapshot(true, false));
    assert!(!host_screen.snapshot().all_players_ready());
    assert!(host_screen.update(Message::LaunchGame).is_empty());

    // Host cycles team, civ, color on client slot (id = 2)
    assert_eq!(host_screen.update(Message::CyclePlayerTeam(2)), vec![Action::SetPlayerTeam { player_id: 2, team: 3 }]);
    assert_eq!(
        host_screen.update(Message::CyclePlayerCiv(2)),
        vec![Action::SetPlayerCiv { player_id: 2, civ: "England".into() }]
    );
    assert_eq!(
        host_screen.update(Message::CyclePlayerColor(2)),
        vec![Action::SetPlayerColor { player_id: 2, color_idx: 2 }]
    );

    // Host cannot kick self, can kick client
    assert!(host_screen.update(Message::KickPlayer(1)).is_empty());
    assert_eq!(host_screen.update(Message::KickPlayer(2)), vec![Action::KickPlayer(2)]);
    assert_eq!(host_screen.snapshot().staging_players.len(), 1);
    assert!(host_screen.snapshot().all_players_ready());
    assert_eq!(host_screen.update(Message::LaunchGame), vec![Action::LaunchGame]);

    // Client toggles ready, cannot edit host, cannot kick or launch, can leave
    let mut client_screen = LanLobbyScreen::new(Assets::synthetic(), sample_staging_snapshot(false, false));
    assert!(client_screen.update(Message::LaunchGame).is_empty());
    assert!(client_screen.update(Message::KickPlayer(1)).is_empty());
    assert!(client_screen.update(Message::CyclePlayerTeam(1)).is_empty());
    assert_eq!(client_screen.update(Message::ToggleReady), vec![Action::SetReady(true)]);
    assert!(client_screen.snapshot().is_ready);
    assert_eq!(client_screen.update(Message::ToggleReady), vec![Action::SetReady(false)]);
    assert!(!client_screen.snapshot().is_ready);

    assert_eq!(client_screen.update(Message::LeaveGame), vec![Action::LeaveGame]);
    assert_eq!(client_screen.mode(), ViewMode::Browser);
}

// ---- Level 2: Interaction & Probes

#[test]
fn browser_interaction_and_probe_keys() {
    theme::load_test_fonts();
    let s = LanLobbyScreen::new(Assets::synthetic(), sample_browser_snapshot());
    let mut ui = simulator(&s);
    ui.find("LAN MULTIPLAYER LOBBY").expect("header title");
    ui.find("Roman Conquest 2v2").expect("first game row");
    ui.click("[Lock] Private Tournament").expect("select second game row");
    ui.click("Refresh").expect("Refresh button");
    ui.click("Join Game").expect("Join Game button");
    ui.click("Host Game").expect("Host Game button");
    ui.click("Back").expect("Back button");
    ui.click("Send").expect("Send button");

    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            Message::SelectGame(1),
            Message::RefreshGames,
            Message::JoinSelectedGame,
            Message::OpenCreateModal,
            Message::Back,
            Message::SendChat,
        ]
    );

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(
        keys,
        vec![
            "lan_player_name",
            "lan_game_row_0",
            "lan_game_row_1",
            "lan_game_row_2",
            "lan_chat_input",
            "lan_chat_send",
            "lan_refresh",
            "lan_join",
            "lan_host",
            "lan_back",
        ]
    );
}

#[test]
fn create_modal_interaction_and_probe_keys() {
    theme::load_test_fonts();
    let mut s = LanLobbyScreen::new(Assets::synthetic(), sample_browser_snapshot());
    s.update(Message::OpenCreateModal);

    let mut ui = simulator(&s);
    ui.find("HOST LAN GAME").expect("modal title");
    ui.click("Create").expect("Create button");
    ui.click("Cancel").expect("Cancel button");

    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::ConfirmCreateGame, Message::CancelCreateGame]);

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    for expected in [
        "lan_create_name",
        "lan_create_password",
        "lan_create_max_players",
        "lan_create_map_type",
        "lan_create_confirm",
        "lan_create_cancel",
    ] {
        assert!(keys.contains(&expected), "missing probe key {expected} in {keys:?}");
    }
}

#[test]
fn staging_host_and_client_interaction_and_probes() {
    theme::load_test_fonts();

    // Host view
    let host_screen = LanLobbyScreen::new(Assets::synthetic(), sample_staging_snapshot(true, true));
    let mut ui = simulator(&host_screen);
    ui.find("STAGING ROOM - Roman Conquest 2v2").expect("staging header");
    ui.click("Kick").expect("Kick button");
    ui.click("Launch Game").expect("Launch Game button");
    ui.click("Leave").expect("Leave button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::KickPlayer(2), Message::LaunchGame, Message::LeaveGame]);

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let host_keys: Vec<&str> =
        ee_iced::probe::probe(host_screen.view::<Cpu>(SIZE), SIZE, &mut renderer).into_iter().map(|p| p.key).collect();
    for expected in
        ["lan_slot_team_0", "lan_slot_civ_0", "lan_slot_color_0", "lan_slot_kick_1", "lan_launch", "lan_leave"]
    {
        assert!(host_keys.contains(&expected), "missing host probe key {expected} in {host_keys:?}");
    }

    // Client view
    let client_screen = LanLobbyScreen::new(Assets::synthetic(), sample_staging_snapshot(false, false));
    let mut ui = simulator(&client_screen);
    ui.click("Ready").expect("Ready button");
    ui.click("Leave").expect("Leave button");
    let client_msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(client_msgs, vec![Message::ToggleReady, Message::LeaveGame]);

    let client_keys: Vec<&str> = ee_iced::probe::probe(client_screen.view::<Cpu>(SIZE), SIZE, &mut renderer)
        .into_iter()
        .map(|p| p.key)
        .collect();
    assert!(client_keys.contains(&"lan_ready"));
    assert!(client_keys.contains(&"lan_leave"));
    assert!(!client_keys.contains(&"lan_launch"));
    assert!(!client_keys.contains(&"lan_slot_kick_1"));
}

// ---- Level 3: Pixels (CPU tiny-skia golden hashes)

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
fn pixels_browser_modal_and_staging_views() {
    theme::load_test_fonts();

    let browser = {
        let s = LanLobbyScreen::new(Assets::synthetic(), sample_browser_snapshot());
        let mut ui = simulator(&s);
        check(&mut ui, "lan_lobby_browser")
    };
    let create_modal = {
        let mut s = LanLobbyScreen::new(Assets::synthetic(), sample_browser_snapshot());
        s.update(Message::OpenCreateModal);
        let mut ui = simulator(&s);
        check(&mut ui, "lan_lobby_create_modal")
    };
    let staging_host = {
        let s = LanLobbyScreen::new(Assets::synthetic(), sample_staging_snapshot(true, true));
        let mut ui = simulator(&s);
        check(&mut ui, "lan_lobby_staging_host")
    };
    let staging_client = {
        let s = LanLobbyScreen::new(Assets::synthetic(), sample_staging_snapshot(false, false));
        let mut ui = simulator(&s);
        check(&mut ui, "lan_lobby_staging_client")
    };

    assert_ne!(browser, create_modal);
    assert_ne!(browser, staging_host);
    assert_ne!(staging_host, staging_client);
}
