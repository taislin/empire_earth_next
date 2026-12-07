//! Comprehensive Level 1–3 unit tests for the iced WON Dialogs suite (`won_dialogs.rs`).

use super::*;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE_800X600: Size = Size::new(800.0, 600.0);

fn sim(s: &WonDialogsScreen) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE_800X600, s.view::<Cpu>(SIZE_800X600))
}

fn probe_keys(s: &WonDialogsScreen) -> Vec<&'static str> {
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    ee_iced::probe::probe(s.view::<Cpu>(SIZE_800X600), SIZE_800X600, &mut renderer).into_iter().map(|p| p.key).collect()
}

fn sample_direct_connect() -> DirectConnectDialog {
    DirectConnectDialog::new(
        DEFAULT_GAME_PORT,
        vec![
            DirectConnectEntry { name: "Home LAN Server".into(), address: "192.168.1.42".into(), port: 33334 },
            DirectConnectEntry { name: "Clan Match Host".into(), address: "play.empire.example".into(), port: 33340 },
        ],
    )
}

fn sample_connect_wait(is_host: bool) -> ConnectWaitDialog {
    ConnectWaitDialog::new(
        "Mediterranean 2v2",
        is_host,
        vec![
            ConnectPlayerRow { slot: 0, name: "Caesar".into(), ping_ms: Some(0), state: ConnectPlayerState::Connected },
            ConnectPlayerRow {
                slot: 1,
                name: "Hannibal".into(),
                ping_ms: Some(24),
                state: ConnectPlayerState::Connected,
            },
            ConnectPlayerRow {
                slot: 2,
                name: "Scipio".into(),
                ping_ms: Some(68),
                state: ConnectPlayerState::Connecting,
            },
            ConnectPlayerRow { slot: 3, name: "Alexander".into(), ping_ms: None, state: ConnectPlayerState::TimedOut },
        ],
    )
}

fn sample_lobby_options() -> LobbyOptionsDialog {
    LobbyOptionsDialog::new(LobbyPreferences {
        friends: vec!["Caesar".into(), "Augustus".into()],
        ignored: vec!["Spammer99".into()],
        ..LobbyPreferences::default()
    })
}

fn sample_lobby_file() -> LobbyFileDialog {
    LobbyFileDialog::new(vec![
        SavedGameEntry {
            name: "Roman_Conquest_Turn42".into(),
            map: "Mediterranean".into(),
            date: "2026-11-15 21:30".into(),
            players: "4 Players".into(),
            path: "Users/default/Saved Games/Multi/Roman_Conquest_Turn42.ees".into(),
        },
        SavedGameEntry {
            name: "Epoch_Rush_Final".into(),
            map: "Continental".into(),
            date: "2026-11-18 19:05".into(),
            players: "6 Players".into(),
            path: "Users/default/Saved Games/Multi/Epoch_Rush_Final.ees".into(),
        },
    ])
}

// =====================================================================================================================
// Level 1: Pure Logic & Validation
// =====================================================================================================================

#[test]
fn lan_port_validation_range_and_game_port_clash() {
    assert_eq!(validate_lan_port("", 33334), Err(LanPortError::Empty));
    assert_eq!(validate_lan_port("abc", 33334), Err(LanPortError::NotANumber));
    assert_eq!(validate_lan_port("4999", 33334), Err(LanPortError::OutOfRange));
    assert_eq!(validate_lan_port("65536", 33334), Err(LanPortError::OutOfRange));
    assert_eq!(validate_lan_port("33334", 33334), Err(LanPortError::ClashesWithGamePort(33334)));
    assert_eq!(validate_lan_port("5000", 33334), Ok(5000));
    assert_eq!(validate_lan_port("65535", 33334), Ok(65535));
    assert_eq!(validate_lan_port("8585", 33334), Ok(8585));

    // Inline error messages are informative
    assert!(LanPortError::ClashesWithGamePort(33334).message().contains("33334"));
    assert!(LanPortError::OutOfRange.message().contains("5000"));

    // Screen update enforces validation
    let mut s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LanPort(LanPortDialog::new(8585, 33334)));
    s.update(Message::LanPortChanged("4999".into()));
    assert!(s.update(Message::LanPortOk).is_empty());

    s.update(Message::LanPortChanged("33334".into()));
    assert!(s.update(Message::LanPortOk).is_empty());

    s.update(Message::LanPortChanged("65536".into()));
    assert!(s.update(Message::LanPortOk).is_empty());

    s.update(Message::LanPortChanged("9001".into()));
    assert_eq!(s.update(Message::LanPortOk), vec![Action::SetLanPort(9001)]);
    assert_eq!(s.update(Message::LanPortCancel), vec![Action::DismissDialog]);
}

#[test]
fn empty_input_guards_for_lan_name_password_add_friend_and_direct_connect() {
    // LAN Name
    let mut lan = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LanName(LanNameDialog::new("   ")));
    assert!(lan.update(Message::LanNameOk).is_empty());
    lan.update(Message::LanNameChanged("Scipio".into()));
    assert_eq!(lan.update(Message::LanNameOk), vec![Action::SetLanName("Scipio".into())]);
    assert_eq!(lan.update(Message::LanNameCancel), vec![Action::DismissDialog]);

    // Password (empty blocked; whitespace password allowed if non-empty, matching WON PasswordDialog::CheckInput)
    let mut pw =
        WonDialogsScreen::new(Assets::synthetic(), WonDialog::Password(PasswordDialog::new("Enter room password")));
    assert!(pw.update(Message::PasswordOk).is_empty());
    pw.update(Message::PasswordChanged("s3cr3t".into()));
    assert_eq!(pw.update(Message::PasswordOk), vec![Action::SubmitPassword("s3cr3t".into())]);
    assert_eq!(pw.update(Message::PasswordCancel), vec![Action::DismissDialog]);

    // Add Friend
    let mut af = WonDialogsScreen::new(Assets::synthetic(), WonDialog::AddFriend(AddFriendDialog::new()));
    assert!(af.update(Message::AddFriendOk).is_empty());
    af.update(Message::AddFriendChanged("   ".into()));
    assert!(af.update(Message::AddFriendOk).is_empty());
    af.update(Message::AddFriendChanged("  Augustus  ".into()));
    assert_eq!(af.update(Message::AddFriendOk), vec![Action::AddFriend("Augustus".into())]);
    assert_eq!(af.update(Message::AddFriendCancel), vec![Action::DismissDialog]);

    // Direct Connect empty host & invalid port guards
    let mut dc = WonDialogsScreen::new(Assets::synthetic(), WonDialog::DirectConnect(DirectConnectDialog::default()));
    assert!(dc.update(Message::DirectConnectSubmit).is_empty());
    assert!(dc.update(Message::DirectConnectAddHistory).is_empty());
    dc.update(Message::DirectConnectHostChanged("10.0.0.5".into()));
    dc.update(Message::DirectConnectPortChanged("0".into()));
    assert!(dc.update(Message::DirectConnectSubmit).is_empty());
    dc.update(Message::DirectConnectPortChanged("70000".into()));
    assert!(dc.update(Message::DirectConnectSubmit).is_empty());
    // Empty port falls back to default game port
    dc.update(Message::DirectConnectPortChanged(String::new()));
    assert_eq!(
        dc.update(Message::DirectConnectSubmit),
        vec![Action::DirectConnect { host: "10.0.0.5".into(), port: DEFAULT_GAME_PORT }]
    );
}

#[test]
fn direct_connect_history_add_select_remove_and_connect() {
    let mut s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::DirectConnect(sample_direct_connect()));

    // Select second entry populates fields
    assert!(s.update(Message::DirectConnectSelectHistory(1)).is_empty());
    assert_eq!(
        s.update(Message::DirectConnectSubmit),
        vec![Action::DirectConnect { host: "play.empire.example".into(), port: 33340 }]
    );

    // Add new entry
    s.update(Message::DirectConnectNameChanged("Office".into()));
    s.update(Message::DirectConnectHostChanged("10.20.30.40".into()));
    s.update(Message::DirectConnectPortChanged("33350".into()));
    let add_acts = s.update(Message::DirectConnectAddHistory);
    assert_eq!(add_acts.len(), 1);
    if let WonDialog::DirectConnect(d) = s.dialog() {
        assert_eq!(d.history.len(), 3);
        assert_eq!(d.selected_history, Some(2));
        assert_eq!(d.history[2].name, "Office");
    } else {
        panic!("expected DirectConnect");
    }

    // Remove selected entry
    let rem_acts = s.update(Message::DirectConnectRemoveHistory);
    assert_eq!(rem_acts.len(), 1);
    if let WonDialog::DirectConnect(d) = s.dialog() {
        assert_eq!(d.history.len(), 2);
        assert_eq!(d.selected_history, Some(1));
    } else {
        panic!("expected DirectConnect");
    }

    assert_eq!(s.update(Message::DirectConnectCancel), vec![Action::DismissDialog]);
}

#[test]
fn choose_network_adapter_ordering_unknown_fallback_and_selection() {
    let dlg = ChooseNetworkAdapterDialog::new(
        vec![
            NetworkAdapterEntry { host: 0xC0A8_0105, name: "eth0".into(), ip_text: "192.168.1.5".into() },
            NetworkAdapterEntry { host: 0x0A00_0002, name: String::new(), ip_text: "10.0.0.2".into() },
        ],
        0xC0A8_0105,
    );
    // Default (0) is inserted and sorted first
    assert_eq!(dlg.adapters.len(), 3);
    assert_eq!(dlg.adapters[0].host, 0);
    assert_eq!(dlg.adapters[0].display_name(), "Default");
    // Empty name falls back to "Unknown"
    let unknown = dlg.adapters.iter().find(|a| a.host == 0x0A00_0002).unwrap();
    assert_eq!(unknown.display_name(), "Unknown");
    // Initial selection matches local_host
    assert_eq!(dlg.selected_address(), 0xC0A8_0105);

    let mut s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::ChooseNetworkAdapter(dlg));
    s.update(Message::AdapterSelect(0));
    assert_eq!(s.update(Message::AdapterConfirm), vec![Action::SelectNetworkAdapter(0)]);
    assert_eq!(s.update(Message::AdapterCancel), vec![Action::DismissDialog]);
}

#[test]
fn lobby_options_toggles_interval_social_lists_and_defaults() {
    let mut s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LobbyOptions(sample_lobby_options()));

    s.update(Message::OptionsToggleFilterFull);
    s.update(Message::OptionsToggleShowInProgress);
    s.update(Message::OptionsToggleFilterPassworded);
    s.update(Message::OptionsToggleChatTimestamps);
    s.update(Message::OptionsToggleProfanityFilter);
    s.update(Message::OptionsToggleAllowWhispers);
    s.update(Message::OptionsToggleAnonymous);
    s.update(Message::OptionsSelectPingInterval(4)); // 60s

    if let WonDialog::LobbyOptions(d) = s.dialog() {
        assert!(d.prefs.filter_full_games);
        assert!(!d.prefs.show_games_in_progress);
        assert!(d.prefs.filter_passworded_games);
        assert!(!d.prefs.show_chat_timestamps);
        assert!(!d.prefs.filter_dirty_words);
        assert!(!d.prefs.allow_whispers);
        assert!(d.prefs.anonymous_to_friends);
        assert_eq!(d.prefs.auto_ping_interval_secs(), 60);
    } else {
        panic!("expected LobbyOptions");
    }

    // Friends & Ignore management
    s.update(Message::OptionsSelectTab(OptionsTab::FriendsAndIgnore));
    s.update(Message::OptionsFriendInputChanged("caesar".into())); // duplicate (case-insensitive)
    s.update(Message::OptionsAddFriend);
    s.update(Message::OptionsFriendInputChanged("Napoleon".into()));
    s.update(Message::OptionsAddFriend);
    s.update(Message::OptionsIgnoreInputChanged("Troll42".into()));
    s.update(Message::OptionsAddIgnore);
    s.update(Message::OptionsSelectIgnore(0));
    s.update(Message::OptionsRemoveIgnore);

    if let WonDialog::LobbyOptions(d) = s.dialog() {
        assert_eq!(d.prefs.friends, vec!["Caesar", "Augustus", "Napoleon"]);
        assert_eq!(d.prefs.ignored, vec!["Troll42"]);
    }

    // Restore Defaults resets scalar flags/interval but preserves friends & ignored lists
    s.update(Message::OptionsRestoreDefaults);
    if let WonDialog::LobbyOptions(d) = s.dialog() {
        assert!(!d.prefs.filter_full_games);
        assert!(d.prefs.show_games_in_progress);
        assert_eq!(d.prefs.auto_ping_interval_secs(), 15);
        assert_eq!(d.prefs.friends.len(), 3);
        assert_eq!(d.prefs.ignored.len(), 1);
    }

    let saved = s.update(Message::OptionsSave);
    assert!(matches!(saved.as_slice(), [Action::SaveLobbyOptions(_)]));
    assert_eq!(s.update(Message::OptionsCancel), vec![Action::DismissDialog]);
}

#[test]
fn connect_wait_state_transitions_progress_and_host_vs_client_actions() {
    let mut dlg = sample_connect_wait(true);
    assert_eq!(dlg.connected_counts(), (2, 4));
    assert!(!dlg.all_connected());
    assert!(dlg.has_failure());
    assert!((dlg.progress_fraction() - 0.5).abs() < 0.001);

    // Transition remaining players to Connected
    assert!(dlg.set_player_state(2, ConnectPlayerState::Connected, Some(45)));
    assert!(dlg.set_player_state(3, ConnectPlayerState::Connected, Some(92)));
    assert!(!dlg.set_player_state(99, ConnectPlayerState::Failed, None));
    assert!(dlg.all_connected());
    assert!(!dlg.has_failure());
    assert!((dlg.progress_fraction() - 1.0).abs() < 0.001);

    // Host can Abort Launch and Leave Game
    let mut host_screen = WonDialogsScreen::new(Assets::synthetic(), WonDialog::ConnectWait(dlg.clone()));
    assert_eq!(host_screen.update(Message::ConnectAbortLaunch), vec![Action::AbortLaunch]);
    assert_eq!(host_screen.update(Message::ConnectLeaveGame), vec![Action::LeaveGame]);

    // Client cannot Abort Launch, can Leave Game
    dlg.is_host = false;
    let mut client_screen = WonDialogsScreen::new(Assets::synthetic(), WonDialog::ConnectWait(dlg));
    assert!(client_screen.update(Message::ConnectAbortLaunch).is_empty());
    assert_eq!(client_screen.update(Message::ConnectLeaveGame), vec![Action::LeaveGame]);
}

#[test]
fn lobby_file_dialog_load_and_nested_delete_confirmation_flow() {
    let mut s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LobbyFile(sample_lobby_file()));

    // Select second file and Load
    s.update(Message::FileSelect(1));
    assert_eq!(
        s.update(Message::FileLoad),
        vec![Action::LoadSavedGame {
            name: "Epoch_Rush_Final".into(),
            path: "Users/default/Saved Games/Multi/Epoch_Rush_Final.ees".into(),
        }]
    );

    // Request Delete opens nested confirmation modal; Load is blocked while confirming
    assert!(s.update(Message::FileRequestDelete).is_empty());
    assert!(s.update(Message::FileLoad).is_empty());
    if let WonDialog::LobbyFile(d) = s.dialog() {
        assert_eq!(d.confirm_delete, Some(1));
    }

    // No cancels nested modal without deleting
    assert!(s.update(Message::FileConfirmDeleteNo).is_empty());
    if let WonDialog::LobbyFile(d) = s.dialog() {
        assert_eq!(d.confirm_delete, None);
        assert_eq!(d.files.len(), 2);
    }

    // Request Delete -> Yes deletes file and emits DeleteSavedGame
    s.update(Message::FileRequestDelete);
    assert_eq!(
        s.update(Message::FileConfirmDeleteYes),
        vec![Action::DeleteSavedGame {
            name: "Epoch_Rush_Final".into(),
            path: "Users/default/Saved Games/Multi/Epoch_Rush_Final.ees".into(),
        }]
    );
    if let WonDialog::LobbyFile(d) = s.dialog() {
        assert_eq!(d.files.len(), 1);
        assert_eq!(d.selected, Some(0));
    }

    // Cancel dismisses dialog
    assert_eq!(s.update(Message::FileCancel), vec![Action::DismissDialog]);
}

#[test]
fn status_confirm_and_error_modals_logic() {
    // Non-cancellable status ignores cancel
    let mut st_block = WonDialogsScreen::new(
        Assets::synthetic(),
        WonDialog::Status(StatusDialog::new("Please Wait", "Loading...", false)),
    );
    assert!(st_block.update(Message::StatusCancel).is_empty());

    // Cancellable status emits CancelStatus
    let mut st_cancel = WonDialogsScreen::new(
        Assets::synthetic(),
        WonDialog::Status(StatusDialog::new("Searching", "Finding games...", true)),
    );
    assert_eq!(st_cancel.update(Message::StatusCancel), vec![Action::CancelStatus]);

    // Confirm OK/Cancel & Yes/No
    let mut c = WonDialogsScreen::new(
        Assets::synthetic(),
        WonDialog::Confirm(ConfirmDialog::yes_no("Kick Player", "Kick Hannibal from the game?")),
    );
    assert_eq!(c.update(Message::ConfirmAccept), vec![Action::ConfirmAccepted]);
    assert_eq!(c.update(Message::ConfirmCancel), vec![Action::DismissDialog]);

    // ErrorScreen retryable vs non-retryable
    let mut err = WonDialogsScreen::new(Assets::synthetic(), WonDialog::Error(ErrorScreen::default()));
    assert_eq!(err.update(Message::ErrorRetry), vec![Action::RetryLobby]);
    assert_eq!(err.update(Message::ErrorBack), vec![Action::DismissDialog]);

    let mut err_no_retry = WonDialogsScreen::new(
        Assets::synthetic(),
        WonDialog::Error(ErrorScreen::new("Lobby Error", "Fatal socket failure.", false)),
    );
    assert!(err_no_retry.update(Message::ErrorRetry).is_empty());
    assert_eq!(err_no_retry.update(Message::ErrorBack), vec![Action::DismissDialog]);
}

#[test]
fn snapshot_read_from_host_trait_and_click_sound_classification() {
    struct FakeHost(Option<WonDialog>);
    impl WonDialogsHost for FakeHost {
        fn active_dialog(&mut self) -> Option<WonDialog> {
            self.0.clone()
        }
    }

    let mut empty = FakeHost(None);
    assert!(Snapshot::read(&mut empty).is_none());

    let mut active = FakeHost(Some(WonDialog::LanPort(LanPortDialog::default())));
    let snap = Snapshot::read(&mut active).expect("snapshot");
    assert!(matches!(snap.dialog, WonDialog::LanPort(_)));

    assert!(Action::SetLanPort(8585).plays_click_sound());
    assert!(Action::DismissDialog.plays_click_sound());
    assert!(!Action::DirectConnectSaveHistory(Vec::new()).plays_click_sound());
}

// =====================================================================================================================
// Level 2: iced_test::Simulator Interaction & Probe Tests (Every Dialog Variant)
// =====================================================================================================================

#[test]
fn simulator_direct_connect_and_probes() {
    theme::load_test_fonts();
    let s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::DirectConnect(sample_direct_connect()));
    let mut ui = sim(&s);
    ui.find("DIRECT CONNECT").expect("title");
    ui.click("Clan Match Host").expect("select history row");
    ui.click("Add").expect("Add button");
    ui.click("Remove").expect("Remove button");
    ui.click("Connect").expect("Connect button");
    ui.click("Cancel").expect("Cancel button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            Message::DirectConnectSelectHistory(1),
            Message::DirectConnectAddHistory,
            Message::DirectConnectRemoveHistory,
            Message::DirectConnectSubmit,
            Message::DirectConnectCancel,
        ]
    );
    let keys = probe_keys(&s);
    for expected in ["won_dc_name", "won_dc_host", "won_dc_port", "won_dc_history_0", "won_dc_connect", "won_dc_cancel"]
    {
        assert!(keys.contains(&expected), "missing {expected} in {keys:?}");
    }
}

#[test]
fn simulator_lan_name_and_lan_port_and_probes() {
    theme::load_test_fonts();

    // LAN Name
    let lan_name = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LanName(LanNameDialog::new("Caesar")));
    let mut ui = sim(&lan_name);
    ui.find("LAN PLAYER NAME").expect("title");
    ui.click("OK").expect("OK button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::LanNameOk, Message::LanNameCancel]);
    assert!(probe_keys(&lan_name).contains(&"won_lan_name_input"));

    // LAN Port (valid)
    let lan_port = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LanPort(LanPortDialog::new(8585, 33334)));
    let mut ui = sim(&lan_port);
    ui.find("LAN BROADCAST PORT").expect("title");
    ui.find("Active Game Port: 33334").expect("game port label");
    ui.click("OK").expect("OK button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::LanPortOk, Message::LanPortCancel]);

    // LAN Port (clash displays inline error)
    let lan_clash = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LanPort(LanPortDialog::new(33334, 33334)));
    let mut ui = sim(&lan_clash);
    ui.find("LAN port cannot match the active game port (33334).").expect("clash error text");
}

#[test]
fn simulator_password_and_add_friend_and_probes() {
    theme::load_test_fonts();

    let mut pw_dlg = PasswordDialog::new("Enter password for Roman Conquest");
    pw_dlg.password_input = "secret".into();
    let pw = WonDialogsScreen::new(Assets::synthetic(), WonDialog::Password(pw_dlg));
    let mut ui = sim(&pw);
    ui.find("PASSWORD REQUIRED").expect("title");
    ui.click("OK").expect("OK button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::PasswordOk, Message::PasswordCancel]);
    assert!(probe_keys(&pw).contains(&"won_password_input"));

    let mut af_dlg = AddFriendDialog::new();
    af_dlg.username_input = "Augustus".into();
    let af = WonDialogsScreen::new(Assets::synthetic(), WonDialog::AddFriend(af_dlg));
    let mut ui = sim(&af);
    ui.find("ADD FRIEND").expect("title");
    ui.click("Add").expect("Add button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::AddFriendOk, Message::AddFriendCancel]);
    assert!(probe_keys(&af).contains(&"won_add_friend_input"));
}

#[test]
fn simulator_choose_network_adapter_and_probes() {
    theme::load_test_fonts();
    let dlg = ChooseNetworkAdapterDialog::new(
        vec![
            NetworkAdapterEntry { host: 0xC0A8_0105, name: "Ethernet 1".into(), ip_text: "192.168.1.5".into() },
            NetworkAdapterEntry { host: 0x0A00_0002, name: String::new(), ip_text: "10.0.0.2".into() },
        ],
        0,
    );
    let s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::ChooseNetworkAdapter(dlg));
    let mut ui = sim(&s);
    ui.find("CHOOSE NETWORK ADAPTER").expect("title");
    ui.find("Default").expect("Default adapter");
    ui.find("Unknown").expect("Unknown fallback");
    ui.click("Ethernet 1").expect("select adapter");
    ui.click("Activate").expect("Activate button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::AdapterSelect(1), Message::AdapterConfirm, Message::AdapterCancel]
    );
    let keys = probe_keys(&s);
    assert!(keys.contains(&"won_adapter_row_0"));
    assert!(keys.contains(&"won_adapter_ok"));
}

#[test]
fn simulator_lobby_options_all_tabs_and_probes() {
    theme::load_test_fonts();
    let mut s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LobbyOptions(sample_lobby_options()));

    // General tab
    let mut ui = sim(&s);
    ui.find("LOBBY OPTIONS").expect("title");
    ui.click("Hide full games").expect("toggle filter full");
    ui.click("Restore Defaults").expect("Restore Defaults");
    ui.click("Save").expect("Save button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![
            Message::OptionsToggleFilterFull,
            Message::OptionsRestoreDefaults,
            Message::OptionsSave,
            Message::OptionsCancel,
        ]
    );

    // Filters & Chat tab
    s.update(Message::OptionsSelectTab(OptionsTab::FiltersAndChat));
    let mut ui = sim(&s);
    ui.click("Show chat timestamps").expect("chat timestamps toggle");
    ui.click("Enable profanity filter").expect("profanity filter toggle");
    ui.click("Allow private whispers").expect("whispers toggle");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![
            Message::OptionsToggleChatTimestamps,
            Message::OptionsToggleProfanityFilter,
            Message::OptionsToggleAllowWhispers,
        ]
    );

    // Friends & Ignore tab
    s.update(Message::OptionsSelectTab(OptionsTab::FriendsAndIgnore));
    s.update(Message::OptionsFriendInputChanged("Scipio".into()));
    let mut ui = sim(&s);
    ui.click("Add Friend").expect("Add Friend button");
    ui.click("Remove Friend").expect("Remove Friend button");
    ui.click("Remove Ignore").expect("Remove Ignore button");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::OptionsAddFriend, Message::OptionsRemoveFriend, Message::OptionsRemoveIgnore]
    );
}

#[test]
fn simulator_connect_wait_host_and_client_and_probes() {
    theme::load_test_fonts();

    let host = WonDialogsScreen::new(Assets::synthetic(), WonDialog::ConnectWait(sample_connect_wait(true)));
    let mut ui = sim(&host);
    ui.find("LAUNCHING GAME - CONNECTING").expect("title");
    ui.find("2 / 4 Connected (50%)").expect("progress summary");
    ui.click("Abort Launch").expect("Abort Launch button");
    ui.click("Leave Game").expect("Leave Game button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ConnectAbortLaunch, Message::ConnectLeaveGame]);
    let host_keys = probe_keys(&host);
    assert!(host_keys.contains(&"won_connect_abort"));
    assert!(host_keys.contains(&"won_connect_leave"));
    assert!(host_keys.contains(&"won_connect_row_0"));

    let client = WonDialogsScreen::new(Assets::synthetic(), WonDialog::ConnectWait(sample_connect_wait(false)));
    let mut ui = sim(&client);
    ui.click("Leave Game").expect("Leave Game button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ConnectLeaveGame]);
    assert!(!probe_keys(&client).contains(&"won_connect_abort"));
}

#[test]
fn simulator_lobby_file_and_nested_delete_confirm_and_probes() {
    theme::load_test_fonts();
    let mut s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LobbyFile(sample_lobby_file()));
    let mut ui = sim(&s);
    ui.find("MULTIPLAYER SAVED GAMES").expect("title");
    ui.click("Epoch_Rush_Final").expect("select second save");
    ui.click("Load").expect("Load button");
    ui.click("Delete").expect("Delete button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::FileSelect(1), Message::FileLoad, Message::FileRequestDelete, Message::FileCancel]
    );

    // Open nested delete confirmation modal and click Yes/No
    s.update(Message::FileRequestDelete);
    let mut ui = sim(&s);
    ui.find("DELETE SAVED GAME").expect("nested confirm title");
    ui.click("Yes").expect("Yes button");
    ui.click("No").expect("No button");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::FileConfirmDeleteYes, Message::FileConfirmDeleteNo]
    );
    let keys = probe_keys(&s);
    assert!(keys.contains(&"won_file_confirm_yes"));
    assert!(keys.contains(&"won_file_confirm_no"));
}

#[test]
fn simulator_status_confirm_and_error_and_probes() {
    theme::load_test_fonts();

    // Status
    let st = WonDialogsScreen::new(
        Assets::synthetic(),
        WonDialog::Status(StatusDialog::new("Connecting", "Contacting WON master server...", true)),
    );
    let mut ui = sim(&st);
    ui.find("Contacting WON master server...").expect("status body");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::StatusCancel]);

    // Confirm (OK/Cancel)
    let okc = WonDialogsScreen::new(
        Assets::synthetic(),
        WonDialog::Confirm(ConfirmDialog::ok_cancel("Leave Lobby", "Return to the main menu?")),
    );
    let mut ui = sim(&okc);
    ui.click("OK").expect("OK button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ConfirmAccept, Message::ConfirmCancel]);

    // Confirm (Yes/No)
    let yn = WonDialogsScreen::new(
        Assets::synthetic(),
        WonDialog::Confirm(ConfirmDialog::yes_no("Overwrite Save", "Replace existing saved game?")),
    );
    let mut ui = sim(&yn);
    ui.click("Yes").expect("Yes button");
    ui.click("No").expect("No button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ConfirmAccept, Message::ConfirmCancel]);

    // Error Screen
    let err = WonDialogsScreen::new(Assets::synthetic(), WonDialog::Error(ErrorScreen::default()));
    let mut ui = sim(&err);
    ui.find("Lobby Error").expect("error title");
    ui.click("Retry").expect("Retry button");
    ui.click("Back").expect("Back button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ErrorRetry, Message::ErrorBack]);
}

// =====================================================================================================================
// Level 3: Deterministic tiny-skia CPU Render Golden Hashes (800x600)
// =====================================================================================================================

fn check_golden(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
}

#[test]
fn pixels_800x600_golden_hashes() {
    theme::load_test_fonts();

    let direct_connect = {
        let s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::DirectConnect(sample_direct_connect()));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_direct_connect")
    };
    let connect_wait = {
        let s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::ConnectWait(sample_connect_wait(true)));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_connect_wait")
    };
    let lobby_options = {
        let s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LobbyOptions(sample_lobby_options()));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_lobby_options")
    };
    let lobby_file = {
        let s = WonDialogsScreen::new(Assets::synthetic(), WonDialog::LobbyFile(sample_lobby_file()));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_lobby_file")
    };

    assert_ne!(direct_connect, connect_wait);
    assert_ne!(direct_connect, lobby_options);
    assert_ne!(direct_connect, lobby_file);
    assert_ne!(connect_wait, lobby_options);
    assert_ne!(connect_wait, lobby_file);
    assert_ne!(lobby_options, lobby_file);
}
