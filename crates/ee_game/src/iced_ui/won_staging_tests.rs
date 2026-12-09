//! Unit tests (Levels 1–3) for the iced EE Multiplayer Staging Room & Scenario Transfer screen (`won_staging.rs`):
//! its texts from the lobby's English resource files, its messages and actions, the widgets and their probe keys,
//! the pixels.

use super::*;
use ee_won_lobby::lobbystrings::LobbyStrings;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE_1024: Size = Size::new(1024.0, 768.0);
const SIZE_800: Size = Size::new(800.0, 600.0);

const EN_LOBBY: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_LobbyResource.cfg");
const EN_GAME: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_GameResource.cfg");

/// The English texts, from the committed resource files (the ids the old GUI uses).
fn english() -> Texts {
    let mut s = LobbyStrings::default();
    s.parse(EN_LOBBY);
    s.parse(EN_GAME);
    Texts::read(|r, n| s.get(r, n).map(str::to_owned))
}

/// The game's map types as a test stands them in (the real ones are the game's random map generators).
fn map_types() -> Vec<String> {
    ["Continental", "Plains", "Islands", "Mediterranean", "Highlands"].map(String::from).to_vec()
}

/// A stand-in for the lobby's palette: sixteen distinct colours.
fn colors() -> Vec<[u8; 3]> {
    let base = [[40, 90, 230], [220, 40, 40], [235, 205, 40], [50, 185, 70], [235, 130, 30], [45, 200, 215]];
    (0..16usize).map(|i| base[i % base.len()].map(|c: u8| c.saturating_sub((i / base.len()) as u8 * 60))).collect()
}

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
    fn texts(&mut self) -> Texts {
        english()
    }
    fn map_types(&mut self) -> Vec<String> {
        map_types()
    }
    fn colors(&mut self) -> Vec<[u8; 3]> {
        colors()
    }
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
        team: TeamChoice::Numbered(1),
        color_idx: 0,
        citizens: 5,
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
        team: TeamChoice::Numbered(2),
        color_idx: 1,
        citizens: 5,
        ready: client_ready,
    };
    slots[2] = PlayerSlot {
        slot_index: 2,
        kind: SlotKind::Computer,
        team: TeamChoice::Numbered(2),
        color_idx: 2,
        citizens: 5,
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
        map_type_idx: 3,
        map_size_idx: 3,
        starting_epoch_idx: 2,
        ending_epoch_idx: 7,
        resources_idx: 1,
        variant_idx: 1,
        difficulty_idx: 2,
        game_speed_idx: 2,
        unit_limit: 800,
        wonders_idx: 0,
        reveal_map: false,
        lock_teams: false,
        lock_speed: true,
        custom_civs_allowed: true,
        victory_allowed: false,
    };
    if !with_transfer {
        settings.selected_file = None;
    }
    Snapshot {
        texts: english(),
        map_types: map_types(),
        colors: colors(),
        local_player_id: 1,
        local_player_name: "Caesar".into(),
        is_host: true,
        slots: sample_slots(true, client_ready),
        observers: sample_observers(),
        settings,
        file_transfer: with_transfer.then(|| sample_transfer(64, TransferStatus::Transferring)),
        chat: vec![
            ChatEntry {
                sender: "Caesar".into(),
                text: "Pick your teams and ready up!".into(),
                is_system: false,
                is_team: false,
            },
            ChatEntry {
                sender: "Hannibal".into(),
                text: "Downloading scenario now.".into(),
                is_system: false,
                is_team: false,
            },
        ],
        status_banner: String::new(),
        active_tab: StagingTab::GameOptions,
    }
}

fn sample_client_snapshot(client_ready: bool, transfer: Option<FileTransferState>) -> Snapshot {
    Snapshot {
        texts: english(),
        map_types: map_types(),
        colors: colors(),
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
        chat: vec![ChatEntry {
            sender: "Caesar".into(),
            text: "Ready when you are!".into(),
            is_system: false,
            is_team: false,
        }],
        status_banner: String::new(),
        active_tab: StagingTab::GameOptions,
    }
}

fn simulator(s: &WonStagingScreen, size: Size) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), size, s.view::<Cpu>(size))
}

// ---- Level 1: Pure Logic

#[test]
fn snapshot_read_pads_slots_and_keeps_the_hosts_observers() {
    let mut host = FakeWonStagingHost {
        local_player_id: 1,
        local_player_name: "Scipio".into(),
        is_host: true,
        slots: vec![sample_slots(true, true)[0].clone()],
        observers: Vec::new(),
        settings: GameSettings::default(),
        file_transfer: None,
        chat: Vec::new(),
        status_banner: String::new(),
    };

    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.slots.len(), MAX_PLAYER_SLOTS);
    // no observers from the lobby: none shown (none invented)
    assert!(snap.observers.is_empty());
    assert_eq!(snap.texts, english());
    assert_eq!(snap.map_types, map_types());
    assert_eq!(snap.color_count(), 16);
    assert_eq!(snap.local_player_name, "Scipio");
    assert!(snap.is_host);
    assert_eq!(snap.active_player_count(), 1);
    assert_eq!(snap.launch_readiness(), Err(LaunchBlockReason::NotEnoughPlayers));
}

#[test]
fn host_vs_client_permissions_for_slots_and_settings() {
    // Host can cycle empty/AI slots, observers, and change all game settings
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));
    // the lobby's order (`PlayerOptionsCtrl.UserNameCombo1..3`): open, computer, closed
    assert_eq!(host.update(Message::CycleSlotKind(3)), vec![Action::SetSlotKind { slot: 3, kind: SlotKind::Computer }]);
    assert_eq!(host.update(Message::CycleSlotKind(3)), vec![Action::SetSlotKind { slot: 3, kind: SlotKind::Closed }]);
    assert_eq!(host.update(Message::CycleSlotKind(3)), vec![Action::SetSlotKind { slot: 3, kind: SlotKind::Open }]);

    // Host cycles observer slot 1 (Open -> Closed -> Open)
    assert_eq!(
        host.update(Message::CycleObserverKind(1)),
        vec![Action::SetObserverKind { slot: 1, kind: ObserverKind::Closed }]
    );

    // Host edits settings & flags
    assert_eq!(host.update(Message::MapSizeSelected(5)), vec![Action::SetMapSize(5)]);
    assert_eq!(host.snapshot().map_size_label(), "Gigantic");
    assert!(host.update(Message::MapSizeSelected(6)).is_empty(), "past the lobby's six sizes");
    assert_eq!(host.update(Message::ResourcesSelected(4)), vec![Action::SetResources(4)]);
    assert!(host.update(Message::ResourcesSelected(5)).is_empty(), "past the lobby's five resource levels");
    assert_eq!(host.update(Message::GameSpeedSelected(3)), vec![Action::SetGameSpeed(3)]);
    assert!(host.update(Message::GameSpeedSelected(4)).is_empty(), "past the lobby's four speeds");
    assert_eq!(host.update(Message::VariantSelected(0)), vec![Action::SetVariant(0)]);
    assert_eq!(host.update(Message::DifficultySelected(0)), vec![Action::SetDifficulty(0)]);
    assert_eq!(host.update(Message::MapTypeSelected(4)), vec![Action::SetMapType(4)]);
    assert_eq!(host.snapshot().map_type_label(), "Highlands");
    assert!(host.update(Message::MapTypeSelected(5)).is_empty(), "past the game's map types");
    assert_eq!(host.update(Message::ToggleRevealMap), vec![Action::SetFlag { name: "reveal_map", value: true }]);
    assert_eq!(host.update(Message::ToggleLockTeams), vec![Action::SetFlag { name: "lock_teams", value: true }]);
    assert_eq!(
        host.update(Message::ToggleCustomCivs),
        vec![Action::SetFlag { name: "custom_civs_allowed", value: false }]
    );

    // Host switches to Scenario mode (the lobby's third game type) and requests file browse
    assert_eq!(host.update(Message::GameModeSelected(2)), vec![Action::SetGameMode(GameMode::Scenario)]);
    assert_eq!(host.snapshot().game_type_label(), "Scenario");
    assert_eq!(host.update(Message::RequestLoadFile), vec![Action::BrowseGameFile(GameMode::Scenario)]);

    // Client cannot edit any game setting, slot kind, other player's slot, kick, ban, or launch
    let mut client = WonStagingScreen::new(Assets::synthetic(), sample_client_snapshot(false, None));
    assert!(client.update(Message::MapSizeSelected(0)).is_empty());
    assert!(client.update(Message::MapTypeSelected(0)).is_empty());
    assert!(client.update(Message::StartEpochSelected(5)).is_empty());
    assert!(client.update(Message::ToggleRevealMap).is_empty());
    assert!(client.update(Message::CycleSlotKind(3)).is_empty());
    assert!(client.update(Message::CycleObserverKind(1)).is_empty());
    assert!(client.update(Message::CycleSlotTeam(0)).is_empty(), "client cannot edit host slot");
    assert!(client.update(Message::KickPlayer(1)).is_empty());
    assert!(client.update(Message::BanPlayer(1)).is_empty());
    assert!(client.update(Message::LaunchGame).is_empty());

    // Client CAN edit own slot (slot 1) and toggle Ready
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
fn epoch_range_clamping() {
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));

    // Start epoch > end epoch clamps end epoch upward
    assert_eq!(host.update(Message::StartEpochSelected(12)), vec![Action::SetEpochRange { start: 12, end: 12 }]);
    assert_eq!(host.snapshot().settings.ending_epoch_idx, 12);

    // End epoch < start epoch clamps start epoch downward
    assert_eq!(host.update(Message::EndEpochSelected(4)), vec![Action::SetEpochRange { start: 4, end: 4 }]);
    assert_eq!(host.snapshot().settings.starting_epoch_idx, 4);

    // the lobby's sixteen epochs (Epoch16 is the random one); none past them
    assert_eq!(host.snapshot().texts.epochs.len(), 16);
    assert!(host.update(Message::StartEpochSelected(16)).is_empty());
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
fn launch_starts_directly_and_unit_limit_and_wonders_update() {
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));
    assert_eq!(host.update(Message::LaunchGame), vec![Action::LaunchGame]);

    // Unit limit picker: 50..=1200 in steps of 50 (`EELobbyGameOptionsCtrl` option 9)
    assert_eq!(unit_limit_options().len(), UNIT_LIMIT_COUNT);
    assert_eq!(unit_limit_options().first().map(String::as_str), Some("50"));
    assert_eq!(unit_limit_options().last().map(String::as_str), Some("1200"));
    assert_eq!(host.update(Message::UnitLimitSelected(15)), vec![Action::SetUnitLimit(800)]);
    assert_eq!(host.snapshot().settings.unit_limit, 800);
    assert_eq!(unit_limit_index(800), 15);

    // Wonders picker: Off, 1..=6 (`EELobbyGameOptionsCtrl` option 10)
    assert_eq!(host.update(Message::WondersSelected(3)), vec![Action::SetWonders(3)]);
    assert_eq!(host.snapshot().settings.wonders_idx, 3);
    assert!(host.update(Message::WondersSelected(WONDERS_COUNT)).is_empty());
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
    let line = host.snapshot().chat.last().unwrap();
    assert!(line.is_system);
    // the lobby's words, its markup gone (`ChatCtrl.PlayerBanned`)
    assert_eq!(line.text, "Hannibal was banned from the game.");

    // Host kicks Observer Herodotus (id 9)
    assert_eq!(host.update(Message::KickPlayer(9)), vec![Action::KickPlayer { player_id: 9, ban: false }]);
    assert_eq!(host.snapshot().observers[0].kind, ObserverKind::Open);
    assert_eq!(host.snapshot().chat.last().unwrap().text, "Herodotus was kicked from the game.");

    // Leave game emits Action::LeaveGame
    assert_eq!(host.update(Message::LeaveGame), vec![Action::LeaveGame]);
}

#[test]
fn texts_are_the_lobbys_by_the_old_guis_ids() {
    let t = english();
    assert_eq!(t.game_types, ["Random Map", "Saved Game", "Scenario"]);
    assert_eq!(t.map_sizes, ["Tiny", "Small", "Medium", "Large", "Huge", "Gigantic"]);
    assert_eq!((t.epochs.first().map(String::as_str), t.epochs.len()), (Some("Prehistoric Age"), 16));
    assert_eq!(t.resources.len(), 5);
    assert_eq!(t.variants, ["Tournament", "Standard"]);
    assert_eq!(t.difficulties, ["Easy", "Medium", "Hard"]);
    assert_eq!(t.speeds, ["Slow", "Standard", "Fast", "Very Fast"]);
    assert_eq!(t.start_game, "Start Game");
    assert_eq!(t.dissolve_game, "Dissolve Game");
    assert_eq!(t.slot_computer, "Computer");
    assert_eq!(t.percent(42), "42%");
    let all = [
        &t.game_type,
        &t.map_type,
        &t.map_size,
        &t.starting_epoch,
        &t.ending_epoch,
        &t.resources_label,
        &t.game_variant,
        &t.difficulty,
        &t.game_speed,
        &t.unit_limit,
        &t.reveal_map,
        &t.lock_teams,
        &t.lock_speed,
        &t.custom_civs,
        &t.game_options,
        &t.lobby_chat,
        &t.ready,
        &t.not_ready,
        &t.start_game,
        &t.leave_game,
        &t.dissolve_game,
        &t.players_heading,
        &t.team_heading,
        &t.slot_open,
        &t.slot_computer,
        &t.slot_closed,
        &t.observe,
        &t.transfer_percent,
        &t.kick,
        &t.ban,
        &t.player_kicked,
        &t.player_banned,
        &t.send,
        &t.load,
        &t.everyone_on_same_team,
        &t.cancel,
    ];
    for text in all {
        assert!(!text.is_empty() && !text.contains("Ctrl.") && !text.contains("Global."), "missing: {text}");
    }
    for list in [&t.game_types, &t.map_sizes, &t.epochs, &t.resources, &t.variants, &t.difficulties, &t.speeds] {
        assert!(!list.is_empty());
    }
}

#[test]
fn a_missing_text_shows_its_id_and_a_missing_list_is_empty() {
    let t = Texts::read(|_, _| None);
    assert_eq!(t.start_game, "GameStagingCtrl.StartGame");
    assert_eq!(t.everyone_on_same_team, "EELobbyGame.EveryoneOnSameTeam");
    assert!(t.epochs.is_empty() && t.map_sizes.is_empty());
}

#[test]
fn chat_markup_becomes_plain_text() {
    assert_eq!(chat_text("<l1> <c5>was kicked from the game.", "Hannibal"), "Hannibal was kicked from the game.");
    assert_eq!(chat_text("<c5><f3>A <f1>b", "x"), "A b");
    // other marks and a lone bracket stay
    assert_eq!(chat_text("a <l2> b < c", "x"), "a <l2> b < c");
    assert_eq!(chat_text("<c", "x"), "<c");
}

#[test]
fn the_screen_source_has_no_literal_user_facing_text() {
    // every string literal outside the tests is a probe key, a mark without words, a format of values, or a text's
    // id in a lookup
    let source = include_str!("won_staging.rs");
    let code = &source[..source
        .find(
            "#[cfg(test)]
#[path",
        )
        .expect("the tests' module")];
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
fn the_launch_summary_says_why_in_the_lobbys_words() {
    let mut snap = sample_host_snapshot(false, true);
    for slot in snap.slots.iter_mut().take(3) {
        slot.team = TeamChoice::Numbered(1);
    }
    assert_eq!(snap.launch_readiness(), Err(LaunchBlockReason::AllSameTeam));
    theme::load_test_fonts();
    let s = WonStagingScreen::new(Assets::synthetic(), snap);
    let mut ui = simulator(&s, SIZE_1024);
    ui.find("All players can't be on the same team.").expect("EELobbyGame.EveryoneOnSameTeam");
}

// ---- Level 2: Interaction & Probes

#[test]
fn host_view_interaction_and_probes() {
    theme::load_test_fonts();
    let host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(true, true));
    let mut ui = simulator(&host, SIZE_1024);

    ui.find("Game: Mediterranean Conquest 2v2").expect("the game's name");
    ui.find("Battle_of_Zama.scn").expect("the transfer's file");
    ui.find("Game Options").expect("the options' title");
    ui.click("Load").expect("Load button");
    ui.click("Reveal Map").expect("Reveal Map checkbox");
    ui.click("Lock Teams").expect("Lock Teams checkbox");
    ui.click("Send").expect("Send chat button");
    ui.click("Dissolve Game").expect("the host's Dissolve Game button");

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
        "ws_slot_team_0",
        "ws_slot_color_0",
        "ws_slot_citizens_0",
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
        "ws_variant",
        "ws_difficulty",
        "ws_game_speed",
        "ws_reveal_map",
        "ws_lock_teams",
        "ws_lock_speed",
        "ws_custom_civs",
        "ws_victory",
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
    ui.click("Start Game").expect("Start Game button");

    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::KickPlayer(2), Message::LaunchGame]);
}

#[test]
fn client_view_interaction_and_probes() {
    theme::load_test_fonts();
    let client = WonStagingScreen::new(Assets::synthetic(), sample_client_snapshot(false, None));
    let mut ui = simulator(&client, SIZE_1024);

    ui.find("Game Options").expect("the options' title");
    assert!(ui.find("Gigantic").is_err(), "a client sees the chosen size only");
    ui.find("Large").expect("the chosen map size, read only");
    ui.find("Mediterranean").expect("the chosen map type, read only");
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

#[test]
fn victory_check_toggles_option_15_for_host_only() {
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));
    assert!(!host.snapshot().settings.victory_allowed);
    let actions = host.update(Message::ToggleVictory);
    assert!(host.snapshot().settings.victory_allowed);
    assert_eq!(actions, vec![Action::SetFlag { name: "victory_allowed", value: true }]);

    let actions = host.update(Message::ToggleVictory);
    assert!(!host.snapshot().settings.victory_allowed);
    assert_eq!(actions, vec![Action::SetFlag { name: "victory_allowed", value: false }]);

    let mut client = WonStagingScreen::new(Assets::synthetic(), sample_client_snapshot(false, None));
    assert!(client.update(Message::ToggleVictory).is_empty());
    assert!(!client.snapshot().settings.victory_allowed);
}

#[test]
fn citizen_combo_displays_live_count_and_updates_host_in_random_map() {
    let mut snap = sample_host_snapshot(false, true);
    snap.slots[0].citizens = 12;
    snap.slots[2].citizens = 20;
    let mut host = WonStagingScreen::new(Assets::synthetic(), snap);

    // Displays live citizen count instead of hardcoded "5"
    theme::load_test_fonts();
    {
        let mut ui = simulator(&host, SIZE_1024);
        ui.find("12").expect("live citizen count 12 on slot 0");
        ui.find("20").expect("live citizen count 20 on slot 2");
    }

    // Host cycles slot 0 from 12 -> 13 and slot 2 wraps 20 -> 1
    assert_eq!(host.update(Message::CycleSlotCitizens(0)), vec![Action::SetSlotCitizens { slot: 0, citizens: 13 }]);
    assert_eq!(host.snapshot().slots[0].citizens, 13);
    assert_eq!(host.update(Message::CycleSlotCitizens(2)), vec![Action::SetSlotCitizens { slot: 2, citizens: 1 }]);
    assert_eq!(host.snapshot().slots[2].citizens, 1);

    // Out-of-range values clamp to 1..=20; inactive slots ignored
    assert_eq!(host.update(Message::SetSlotCitizens(0, 99)), vec![Action::SetSlotCitizens { slot: 0, citizens: 20 }]);
    assert_eq!(host.snapshot().slots[0].citizens, 20);
    assert!(host.update(Message::CycleSlotCitizens(3)).is_empty(), "open slot has no citizens combo");

    // Non-RandomMap mode disables citizen changes (matching lobbyctl.rs:2924)
    let mut scen = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(true, true));
    assert!(scen.update(Message::CycleSlotCitizens(0)).is_empty());

    // Non-host client cannot change citizens
    let mut client = WonStagingScreen::new(Assets::synthetic(), sample_client_snapshot(false, None));
    assert!(client.update(Message::CycleSlotCitizens(0)).is_empty());
    assert!(client.update(Message::SetSlotCitizens(1, 8)).is_empty());
}

#[test]
fn staging_controls_dispatch_expected_actions() {
    let mut host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));
    assert!(host.update(Message::CycleSlotColor(0)).iter().any(|a| matches!(a, Action::SetSlotColor { .. })));
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let host = WonStagingScreen::new(Assets::synthetic(), sample_host_snapshot(false, true));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("won_staging", |size| host.view::<Cpu>(size));
}

#[test]
fn team_chat_simulator_and_golden() {
    theme::load_test_fonts();
    let mut snap = sample_host_snapshot(false, true);
    snap.slots[0].team = TeamChoice::Numbered(1);
    snap.slots[1].team = TeamChoice::Numbered(1);
    snap.slots[2].team = TeamChoice::Numbered(2);
    snap.chat = vec![
        ChatEntry {
            sender: "Caesar".into(),
            text: "Flank from the east at 3:00.".into(),
            is_system: false,
            is_team: true,
        },
        ChatEntry { sender: "Scipio".into(), text: "Copy, bringing cavalry.".into(), is_system: false, is_team: true },
    ];
    let mut s = WonStagingScreen::new(Assets::synthetic(), snap);
    assert_eq!(s.snapshot().active_tab, StagingTab::GameOptions);

    // Switching to Team Chat dispatches Action::SelectTab(TeamChat) and updates active_tab.
    assert_eq!(s.update(Message::SelectTab(StagingTab::TeamChat)), vec![Action::SelectTab(StagingTab::TeamChat)]);
    assert_eq!(s.snapshot().active_tab, StagingTab::TeamChat);

    // Sending a message from Team Chat dispatches Action::SendTeamChat (team = true).
    assert!(s.update(Message::TeamChatInputChanged("Attack at dawn".into())).is_empty());
    assert_eq!(s.team_chat_input(), "Attack at dawn");
    assert_eq!(s.update(Message::SendTeamChat), vec![Action::SendTeamChat("Attack at dawn".into())]);
    assert!(s.team_chat_input().is_empty());
    assert!(s.snapshot().chat.last().is_some_and(|e| e.is_team && e.text == "Attack at dawn"));

    let mut ui = simulator(&s, SIZE_1024);

    ui.find("Team Chat").expect("Team Chat tab button");
    ui.find("Game Options").expect("Game Options tab button");
    // the team room's lines through the lobby's ChatCtrl.NormalChat template (no "[Team]" in the data: a team
    // line's mark is the room it is in; ChatCtrl.TeamChat's "(Team)" is for a team line shown in another room)
    assert_eq!(s.snapshot().texts.normal_chat_line, "<l1>: <c1><s1>");
    ui.find("Caesar: Flank from the east at 3:00.").expect("host team chat line");
    ui.find("Scipio: Copy, bringing cavalry.").expect("teammate reply line");
    ui.find("Caesar: Attack at dawn").expect("sent team chat line");

    let team_chat_hash = crate::iced_ui::golden::check(&mut ui, "won_staging_team_chat");
    let host_default_hash = std::fs::read_to_string(format!(
        "{}/snapshots/won_staging_host_1024x768-tiny-skia.sha256",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("host default golden");
    assert_ne!(team_chat_hash, host_default_hash, "team chat snapshot must differ from default host snapshot");
}
