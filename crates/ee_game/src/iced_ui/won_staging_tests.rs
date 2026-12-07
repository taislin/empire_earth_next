//! Unit tests (Levels 1–3) for the iced EE Multiplayer Staging Room & Scenario Transfer screen (`won_staging.rs`).

use super::*;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE_1024: Size = Size::new(1024.0, 768.0);
const SIZE_800: Size = Size::new(800.0, 600.0);

struct FakeWonStagingHost {
    local_player_id: u16,
    local_player_name: String,
    is_host: bool,
    slots: Vec<PlayerSlot>,
    observers: Vec<ObserverSlot>,
    settings: GameSettings,
    file_transfer: Option<FileTransferState>,
    chat: Vec<ChatEntry>,
    status_banner: String,
}

impl WonStagingHost for FakeWonStagingHost {
    fn local_player_id(&mut self) -> u16 {
        self.local_player_id
    }
    fn local_player_name(&mut self) -> String {
        self.local_player_name.clone()
    }
    fn is_host(&mut self) -> bool {
        self.is_host
    }
    fn slots(&mut self) -> Vec<PlayerSlot> {
        self.slots.clone()
    }
    fn observers(&mut self) -> Vec<ObserverSlot> {
        self.observers.clone()
    }
    fn settings(&mut self) -> GameSettings {
        self.settings.clone()
    }
    fn file_transfer(&mut self) -> Option<FileTransferState> {
        self.file_transfer.clone()
    }
    fn chat_log(&mut self) -> Vec<ChatEntry> {
        self.chat.clone()
    }
    fn status_banner(&mut self) -> String {
        self.status_banner.clone()
    }
}

fn sample_slots(local_is_host: bool, client_ready: bool) -> Vec<PlayerSlot> {
    let mut slots: Vec<PlayerSlot> = (0..MAX_PLAYER_SLOTS as u8).map(PlayerSlot::open).collect();
    slots[0] = PlayerSlot {
        slot_index: 0,
        kind: SlotKind::Human {
            player_id: 1,
            name: "Caesar".into(),
            ping_ms: 0,
            is_host: true,
            is_local: local_is_host,
        },
        civ: "Ancient Greece".into(),
        team: TeamChoice::Numbered(1),
        color_idx: 0, // Blue
        ready: true,
    };
    slots[1] = PlayerSlot {
        slot_index: 1,
        kind: SlotKind::Human {
            player_id: 2,
            name: "Hannibal".into(),
            ping_ms: 42,
            is_host: false,
            is_local: !local_is_host,
        },
        civ: "Babylon".into(),
        team: TeamChoice::Numbered(2),
        color_idx: 1, // Red
        ready: client_ready,
    };
    slots[2] = PlayerSlot {
        slot_index: 2,
        kind: SlotKind::Computer(AiDifficulty::Hard),
        civ: "Germany".into(),
        team: TeamChoice::Numbered(2),
        color_idx: 2, // Yellow
        ready: false,
    };
    slots[3].kind = SlotKind::Open;
    slots[4].kind = SlotKind::Closed;
    slots
}

fn sample_observers() -> Vec<ObserverSlot> {
    vec![
        ObserverSlot {
            slot_index: 0,
            kind: ObserverKind::Human {
                player_id: 9,
                name: "Herodotus".into(),
                ping_ms: 65,
                is_local: false,
                ready: true,
            },
        },
        ObserverSlot::open(1),
    ]
}

fn sample_transfer(hannibal_pct: u8, hannibal_status: TransferStatus) -> FileTransferState {
    FileTransferState {
        file_name: "Battle_of_Zama.scn".into(),
        file_size_bytes: 254_976,
        checksum: 0xDEAD_BEEF,
        players: vec![
            PlayerTransfer {
                player_id: 2,
                player_name: "Hannibal".into(),
                percent: hannibal_pct,
                status: hannibal_status,
            },
            PlayerTransfer {
                player_id: 9,
                player_name: "Herodotus".into(),
                percent: 100,
                status: TransferStatus::Complete,
            },
        ],
    }
}

fn sample_host_snapshot(with_transfer: bool, client_ready: bool) -> Snapshot {
    let mut settings = GameSettings {
        game_name: "Mediterranean Conquest 2v2".into(),
        game_mode: if with_transfer { GameMode::Scenario } else { GameMode::RandomMap },
        selected_file: with_transfer.then(|| "Battle_of_Zama.scn".into()),
        map_type_idx: 3,       // Mediterranean
        map_size_idx: 3,       // Large
        starting_epoch_idx: 2, // Copper Age
        ending_epoch_idx: 7,   // Imperial Age
        resources_idx: 1,      // Standard
        pop_limit_idx: 3,      // 800
        game_speed_idx: 2,     // Normal
        victory_idx: 1,        // Conquest
        difficulty_idx: 2,     // Hard
        reveal_map: false,
        lock_teams: false,
        lock_speed: true,
        allow_cheats: false,
        record_game: true,
        custom_civs_allowed: true,
    };
    if !with_transfer {
        settings.selected_file = None;
    }
    Snapshot {
        local_player_id: 1,
        local_player_name: "Caesar".into(),
        is_host: true,
        slots: sample_slots(true, client_ready),
        observers: sample_observers(),
        settings,
        file_transfer: with_transfer.then(|| sample_transfer(64, TransferStatus::Transferring)),
        chat: vec![
            ChatEntry { sender: String::new(), text: "Hannibal joined the game.".into(), is_system: true },
            ChatEntry { sender: "Caesar".into(), text: "Pick your civs and ready up!".into(), is_system: false },
            ChatEntry { sender: "Hannibal".into(), text: "Downloading scenario now.".into(), is_system: false },
        ],
        status_banner: "Hosting Game (3/8)".into(),
        countdown_secs: None,
    }
}

fn sample_client_snapshot(client_ready: bool, transfer: Option<FileTransferState>) -> Snapshot {
    Snapshot {
        local_player_id: 2,
        local_player_name: "Hannibal".into(),
        is_host: false,
        slots: sample_slots(false, client_ready),
        observers: sample_observers(),
        settings: GameSettings {
            game_name: "Mediterranean Conquest 2v2".into(),
            game_mode: GameMode::RandomMap,
            map_type_idx: 3,
            map_size_idx: 3,
            starting_epoch_idx: 2,
            ending_epoch_idx: 7,
            ..GameSettings::default()
        },
        file_transfer: transfer,
        chat: vec![
            ChatEntry { sender: String::new(), text: "Connected to Caesar's game.".into(), is_system: true },
            ChatEntry { sender: "Caesar".into(), text: "Ready when you are!".into(), is_system: false },
        ],
        status_banner: "Connected to Host".into(),
        countdown_secs: None,
    }
}

fn simulator(s: &WonStagingScreen, size: Size) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), size, s.view::<Cpu>(size))
}

// ---- Level 1: Pure Logic

#[test]
fn snapshot_read_pads_slots_and_observers_from_host() {
    let mut host = FakeWonStagingHost {
        local_player_id: 1,
        local_player_name: "Scipio".into(),
        is_host: true,
        slots: vec![sample_slots(true, true)[0].clone()],
        observers: Vec::new(),
        settings: GameSettings::default(),
        file_transfer: None,
        chat: vec![ChatEntry { sender: String::new(), text: "Room created.".into(), is_system: true }],
        status_banner: "Hosting".into(),
    };

    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.slots.len(), MAX_PLAYER_SLOTS);
    assert_eq!(snap.observers.len(), MAX_OBSERVER_SLOTS);
    assert_eq!(snap.local_player_name, "Scipio");
    assert!(snap.is_host);
    assert_eq!(snap.active_player_count(), 1);
    assert_eq!(snap.launch_readiness(), Err(LaunchBlockReason::NotEnoughPlayers));
}

#[test]
fn host_vs_client_permissions_for_slots_and_settings() {
    // Host can cycle empty/AI slots, observers, and change all game settings
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));
    assert_eq!(
        host.update(Message::CycleSlotKind(3)),
        vec![Action::SetSlotKind { slot: 3, kind: SlotKind::Computer(AiDifficulty::Easy) }]
    );
    assert_eq!(
        host.update(Message::CycleSlotKind(3)),
        vec![Action::SetSlotKind { slot: 3, kind: SlotKind::Computer(AiDifficulty::Standard) }]
    );
    assert_eq!(
        host.update(Message::CycleSlotKind(3)),
        vec![Action::SetSlotKind { slot: 3, kind: SlotKind::Computer(AiDifficulty::Hard) }]
    );
    assert_eq!(host.update(Message::CycleSlotKind(3)), vec![Action::SetSlotKind { slot: 3, kind: SlotKind::Closed }]);
    assert_eq!(host.update(Message::CycleSlotKind(3)), vec![Action::SetSlotKind { slot: 3, kind: SlotKind::Open }]);

    // Host cycles observer slot 1 (Open -> Closed -> Open)
    assert_eq!(
        host.update(Message::CycleObserverKind(1)),
        vec![Action::SetObserverKind { slot: 1, kind: ObserverKind::Closed }]
    );

    // Host edits settings & flags
    assert_eq!(host.update(Message::MapSizeSelected(5)), vec![Action::SetMapSize(5)]);
    assert_eq!(host.snapshot().settings.map_size_label(), "Gigantic");
    assert_eq!(host.update(Message::ResourcesSelected(3)), vec![Action::SetResources(3)]);
    assert_eq!(host.update(Message::PopLimitSelected(5)), vec![Action::SetPopLimit(1200)]);
    assert_eq!(host.update(Message::GameSpeedSelected(4)), vec![Action::SetGameSpeed(4)]);
    assert_eq!(host.update(Message::VictorySelected(2)), vec![Action::SetVictory(2)]);
    assert_eq!(host.update(Message::DifficultySelected(0)), vec![Action::SetDifficulty(0)]);
    assert_eq!(host.update(Message::ToggleRevealMap), vec![Action::SetFlag { name: "reveal_map", value: true }]);
    assert_eq!(host.update(Message::ToggleLockTeams), vec![Action::SetFlag { name: "lock_teams", value: true }]);
    assert_eq!(host.update(Message::ToggleAllowCheats), vec![Action::SetFlag { name: "allow_cheats", value: true }]);

    // Host switches to Scenario mode and requests file browse
    assert_eq!(host.update(Message::GameModeSelected(1)), vec![Action::SetGameMode(GameMode::Scenario)]);
    assert_eq!(host.update(Message::RequestLoadFile), vec![Action::BrowseGameFile(GameMode::Scenario)]);

    // Client cannot edit any game setting, slot kind, other player's slot, kick, ban, or launch
    let mut client = WonStagingScreen::new(Assets::synthetic(), sample_client_snapshot(false, None));
    assert!(client.update(Message::MapSizeSelected(0)).is_empty());
    assert!(client.update(Message::MapTypeSelected(0)).is_empty());
    assert!(client.update(Message::StartEpochSelected(5)).is_empty());
    assert!(client.update(Message::ToggleRevealMap).is_empty());
    assert!(client.update(Message::CycleSlotKind(3)).is_empty());
    assert!(client.update(Message::CycleObserverKind(1)).is_empty());
    assert!(client.update(Message::CycleSlotCiv(0)).is_empty(), "client cannot edit host slot");
    assert!(client.update(Message::KickPlayer(1)).is_empty());
    assert!(client.update(Message::BanPlayer(1)).is_empty());
    assert!(client.update(Message::LaunchGame).is_empty());

    // Client CAN edit own slot (slot 1) and toggle Ready
    assert_eq!(client.update(Message::CycleSlotCiv(1)), vec![Action::SetSlotCiv { slot: 1, civ: "Byzantine".into() }]);
    assert_eq!(
        client.update(Message::CycleSlotTeam(1)),
        vec![Action::SetSlotTeam { slot: 1, team: TeamChoice::Numbered(3) }]
    );
    assert_eq!(client.update(Message::ToggleReady), vec![Action::SetReady(true)]);
    assert!(client.snapshot().local_is_ready());

    // When lock_teams is enabled, client cannot change own team
    let mut locked_snap = sample_client_snapshot(false, None);
    locked_snap.settings.lock_teams = true;
    let mut locked_client = WonStagingScreen::new(Assets::synthetic(), locked_snap);
    assert!(locked_client.update(Message::CycleSlotTeam(1)).is_empty());
}

#[test]
fn color_conflict_handling_swaps_and_skips_taken() {
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));
    // Slot 0 = Blue (0), Slot 1 = Red (1), Slot 2 = Yellow (2)
    // Setting Slot 0 directly to Red (1) swaps Slot 0 <-> Slot 1
    let actions = host.update(Message::SetSlotColor(0, 1));
    assert_eq!(
        actions,
        vec![Action::SetSlotColor { slot: 0, color_idx: 1 }, Action::SetSlotColor { slot: 1, color_idx: 0 }]
    );
    assert_eq!(host.snapshot().slots[0].color_idx, 1);
    assert_eq!(host.snapshot().slots[1].color_idx, 0);

    // Cycling Slot 1 (currently 0) skips taken colors 1 (Slot 0) and 2 (Slot 2) -> lands on 3 (Green)
    let cycle_actions = host.update(Message::CycleSlotColor(1));
    assert_eq!(cycle_actions, vec![Action::SetSlotColor { slot: 1, color_idx: 3 }]);
    assert_eq!(host.snapshot().slots[1].color_idx, 3);
}

#[test]
fn epoch_range_clamping_and_custom_civs_toggle() {
    let mut snap = sample_host_snapshot(false, true);
    snap.slots[1].civ = CUSTOM_CIV_OPTIONS[0].into();
    let mut host = WonStagingScreen::new(Assets::synthetic(), snap);

    // Start epoch > end epoch clamps end epoch upward
    assert_eq!(host.update(Message::StartEpochSelected(12)), vec![Action::SetEpochRange { start: 12, end: 12 }]);
    assert_eq!(host.snapshot().settings.ending_epoch_idx, 12);

    // End epoch < start epoch clamps start epoch downward
    assert_eq!(host.update(Message::EndEpochSelected(4)), vec![Action::SetEpochRange { start: 4, end: 4 }]);
    assert_eq!(host.snapshot().settings.starting_epoch_idx, 4);

    // Disabling custom_civs_allowed resets custom civ slot back to Random
    assert_eq!(
        host.update(Message::ToggleCustomCivs),
        vec![Action::SetFlag { name: "custom_civs_allowed", value: false }]
    );
    assert_eq!(host.snapshot().slots[1].civ, "Random");
}

#[test]
fn launch_readiness_gating_ready_transfers_players_and_teams() {
    // 1. Transfer incomplete blocks launch even when client is ready
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(true, true));
    assert_eq!(host.snapshot().launch_readiness(), Err(LaunchBlockReason::TransfersIncomplete));
    assert!(host.update(Message::LaunchGame).is_empty());

    // 2. Completing transfer unblocks launch
    host.update(Message::UpdateTransferProgress { player_id: 2, percent: 100, status: TransferStatus::Complete });
    assert!(host.snapshot().all_transfers_complete());
    assert_eq!(host.snapshot().launch_readiness(), Ok(()));

    // 3. Putting all active players on the same numbered team blocks launch
    host.update(Message::SetSlotTeam(1, TeamChoice::Numbered(1)));
    host.update(Message::SetSlotTeam(2, TeamChoice::Numbered(1)));
    assert_eq!(host.snapshot().launch_readiness(), Err(LaunchBlockReason::AllSameTeam));
    assert!(host.update(Message::LaunchGame).is_empty());

    // 4. Putting player 2 back on team 2 unblocks launch
    host.update(Message::SetSlotTeam(1, TeamChoice::Numbered(2)));
    assert_eq!(host.snapshot().launch_readiness(), Ok(()));

    // 5. Client with incomplete transfer cannot toggle Ready (`CanReadyHook` parity)
    let mut client = WonStagingScreen::new(
        Assets::synthetic(),
        sample_client_snapshot(false, Some(sample_transfer(45, TransferStatus::Transferring))),
    );
    assert!(!client.snapshot().local_can_ready());
    assert!(client.update(Message::ToggleReady).is_empty());

    // Once client transfer reaches 100% Complete, Ready is enabled
    client.update(Message::UpdateTransferProgress { player_id: 2, percent: 100, status: TransferStatus::Complete });
    assert!(client.snapshot().local_can_ready());
    assert_eq!(client.update(Message::ToggleReady), vec![Action::SetReady(true)]);
}

#[test]
fn countdown_ticking_and_cancellation() {
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));
    assert_eq!(host.update(Message::LaunchGame), vec![Action::StartCountdown(5)]);
    assert_eq!(host.snapshot().countdown_secs, Some(5));

    // Ticking 5 -> 4 -> 3 -> 2 -> 1
    for expected in [4u8, 3, 2, 1] {
        assert!(host.update(Message::TickCountdown).is_empty());
        assert_eq!(host.snapshot().countdown_secs, Some(expected));
    }
    // Final tick 1 -> 0 emits LaunchGame
    assert_eq!(host.update(Message::TickCountdown), vec![Action::LaunchGame]);
    assert_eq!(host.snapshot().countdown_secs, None);

    // Changing a setting mid-countdown cancels it
    assert_eq!(host.update(Message::LaunchGame), vec![Action::StartCountdown(5)]);
    let actions = host.update(Message::MapTypeSelected(1));
    assert_eq!(actions, vec![Action::CancelCountdown, Action::SetMapType(1)]);
    assert_eq!(host.snapshot().countdown_secs, None);

    // Explicit cancel button cancels countdown
    assert_eq!(host.update(Message::LaunchGame), vec![Action::StartCountdown(5)]);
    assert_eq!(host.update(Message::CancelCountdown), vec![Action::CancelCountdown]);
    assert_eq!(host.snapshot().countdown_secs, None);
}

#[test]
fn chat_kick_ban_and_system_messages() {
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(true, true));
    let initial_chat = host.snapshot().chat.len();

    // Blank chat ignored
    host.update(Message::ChatInputChanged("   ".into()));
    assert!(host.update(Message::SendChat).is_empty());
    assert_eq!(host.snapshot().chat.len(), initial_chat);

    // Valid chat appended
    host.update(Message::ChatInputChanged("gl hf everyone".into()));
    assert_eq!(host.update(Message::SendChat), vec![Action::SendChat("gl hf everyone".into())]);
    assert_eq!(host.chat_input(), "");
    assert_eq!(host.snapshot().chat.last().unwrap().sender, "Caesar");
    assert_eq!(host.snapshot().chat.last().unwrap().text, "gl hf everyone");

    // Host cannot kick/ban self
    assert!(host.update(Message::KickPlayer(1)).is_empty());
    assert!(host.update(Message::BanPlayer(1)).is_empty());

    // Host bans Hannibal (id 2): removes from slot & transfer list, posts system chat
    assert_eq!(host.update(Message::BanPlayer(2)), vec![Action::KickPlayer { player_id: 2, ban: true }]);
    assert_eq!(host.snapshot().slots[1].kind, SlotKind::Open);
    assert!(host.snapshot().chat.last().unwrap().is_system);
    assert!(host.snapshot().chat.last().unwrap().text.contains("banned"));

    // Host kicks Observer Herodotus (id 9)
    assert_eq!(host.update(Message::KickPlayer(9)), vec![Action::KickPlayer { player_id: 9, ban: false }]);
    assert_eq!(host.snapshot().observers[0].kind, ObserverKind::Open);

    // Leave game emits Action::LeaveGame
    assert_eq!(host.update(Message::LeaveGame), vec![Action::LeaveGame]);
}

// ---- Level 2: Interaction & Probes

#[test]
fn host_view_interaction_and_probes() {
    theme::load_test_fonts();
    let host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(true, true));
    let mut ui = simulator(&host, SIZE_1024);

    ui.find("STAGING ROOM - Mediterranean Conquest 2v2").expect("staging header");
    ui.find("Scenario Transfer: Battle_of_Zama.scn (249 KB)").expect("transfer banner");
    ui.click("Load Scenario").expect("Load Scenario button");
    ui.click("Reveal Map").expect("Reveal Map checkbox");
    ui.click("Lock Teams").expect("Lock Teams checkbox");
    ui.click("Send").expect("Send chat button");
    ui.click("Leave Game").expect("Leave Game button");

    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            Message::RequestLoadFile,
            Message::ToggleRevealMap,
            Message::ToggleLockTeams,
            Message::SendChat,
            Message::LeaveGame,
        ]
    );

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let keys: Vec<&str> = ee_iced::probe::probe(host.view::<Cpu>(SIZE_1024), SIZE_1024, &mut renderer)
        .into_iter()
        .map(|p| p.key)
        .collect();
    for expected in [
        "ws_slot_civ_0",
        "ws_slot_team_0",
        "ws_slot_color_0",
        "ws_slot_kick_1",
        "ws_slot_ban_1",
        "ws_slot_kind_3",
        "ws_game_mode",
        "ws_load_file",
        "ws_map_type",
        "ws_map_size",
        "ws_epoch_start",
        "ws_epoch_end",
        "ws_resources",
        "ws_pop_limit",
        "ws_game_speed",
        "ws_victory",
        "ws_difficulty",
        "ws_reveal_map",
        "ws_lock_teams",
        "ws_lock_speed",
        "ws_allow_cheats",
        "ws_record_game",
        "ws_custom_civs",
        "ws_chat_input",
        "ws_chat_send",
        "ws_launch",
        "ws_leave",
    ] {
        assert!(keys.contains(&expected), "missing host probe key {expected} in {keys:?}");
    }
}

#[test]
fn host_launch_and_kick_interactive_simulator() {
    theme::load_test_fonts();
    let host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));
    let mut ui = simulator(&host, SIZE_1024);

    ui.click("Kick").expect("Kick button on slot 1");
    ui.click("Launch Game").expect("Launch Game button");

    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::KickPlayer(2), Message::LaunchGame]);
}

#[test]
fn client_view_interaction_and_probes() {
    theme::load_test_fonts();
    let client = WonStagingScreen::new(Assets::synthetic(), sample_client_snapshot(false, None));
    let mut ui = simulator(&client, SIZE_1024);

    ui.find("GAME SETTINGS (Read-Only)").expect("read-only settings header");
    ui.click("Ready").expect("Ready button");
    ui.click("Send").expect("Send chat button");
    ui.click("Leave Game").expect("Leave Game button");

    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::ToggleReady, Message::SendChat, Message::LeaveGame]);

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let keys: Vec<&str> = ee_iced::probe::probe(client.view::<Cpu>(SIZE_1024), SIZE_1024, &mut renderer)
        .into_iter()
        .map(|p| p.key)
        .collect();
    assert!(keys.contains(&"ws_ready"));
    assert!(keys.contains(&"ws_leave"));
    assert!(keys.contains(&"ws_chat_input"));
    assert!(!keys.contains(&"ws_launch"));
    assert!(!keys.contains(&"ws_slot_kick_1"));
    assert!(!keys.contains(&"ws_slot_ban_1"));
    assert!(!keys.contains(&"ws_map_size"));
}

// ---- Level 3: Pixels (CPU tiny-skia golden hashes at 800x600 & 1024x768)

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
fn pixels_host_and_client_at_800x600_and_1024x768() {
    theme::load_test_fonts();

    let host_1024 = {
        let s = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(true, true));
        let mut ui = simulator(&s, SIZE_1024);
        check(&mut ui, "won_staging_host_1024x768")
    };
    let host_800 = {
        let s = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(true, true));
        let mut ui = simulator(&s, SIZE_800);
        check(&mut ui, "won_staging_host_800x600")
    };
    let client_1024 = {
        let s = WonStagingScreen::new(Assets::synthetic(), sample_client_snapshot(false, None));
        let mut ui = simulator(&s, SIZE_1024);
        check(&mut ui, "won_staging_client_1024x768")
    };
    let client_800 = {
        let s = WonStagingScreen::new(Assets::synthetic(), sample_client_snapshot(false, None));
        let mut ui = simulator(&s, SIZE_800);
        check(&mut ui, "won_staging_client_800x600")
    };

    assert_ne!(host_1024, host_800);
    assert_ne!(host_1024, client_1024);
    assert_ne!(client_1024, client_800);
    assert_ne!(host_800, client_800);
}
