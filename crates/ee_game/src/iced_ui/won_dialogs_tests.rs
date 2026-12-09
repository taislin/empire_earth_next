//! Comprehensive Level 1–3 unit tests for the iced WON Dialogs suite (`won_dialogs.rs`): their texts from the
//! lobby's English resource files, their logic, the widgets and their probe keys, the pixels.

use super::*;
use ee_won_lobby::lobbystrings::LobbyStrings;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE_800X600: Size = Size::new(800.0, 600.0);

const EN_LOBBY: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_LobbyResource.cfg");
const EN_GAME: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_GameResource.cfg");
const EN_STATUS: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_WONStatus.cfg");

/// The English texts, from the committed resource files (the ids the old GUI uses).
fn english() -> Texts {
    let mut s = LobbyStrings::default();
    s.parse(EN_LOBBY);
    s.parse(EN_GAME);
    s.parse(EN_STATUS);
    Texts::read(|r, n| s.get(r, n).map(str::to_owned))
}

/// The dialog's screen with the English texts and synthetic assets.
fn screen(dialog: WonDialog) -> WonDialogsScreen {
    WonDialogsScreen::new(Assets::synthetic(), english(), dialog)
}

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

    // Screen update enforces validation
    let mut s = screen(WonDialog::LanPort(LanPortDialog::new(8585, 33334)));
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
    let mut lan = screen(WonDialog::LanName(LanNameDialog::new("   ")));
    assert!(lan.update(Message::LanNameOk).is_empty());
    lan.update(Message::LanNameChanged("Scipio".into()));
    assert_eq!(lan.update(Message::LanNameOk), vec![Action::SetLanName("Scipio".into())]);
    assert_eq!(lan.update(Message::LanNameCancel), vec![Action::DismissDialog]);

    // Password (empty blocked; whitespace password allowed if non-empty, matching WON PasswordDialog::CheckInput)
    let mut pw = screen(WonDialog::Password(PasswordDialog::new("Enter room password")));
    assert!(pw.update(Message::PasswordOk).is_empty());
    pw.update(Message::PasswordChanged("s3cr3t".into()));
    assert_eq!(pw.update(Message::PasswordOk), vec![Action::SubmitPassword("s3cr3t".into())]);
    assert_eq!(pw.update(Message::PasswordCancel), vec![Action::DismissDialog]);

    // Add Friend
    let mut af = screen(WonDialog::AddFriend(AddFriendDialog::new()));
    assert!(af.update(Message::AddFriendOk).is_empty());
    af.update(Message::AddFriendChanged("   ".into()));
    assert!(af.update(Message::AddFriendOk).is_empty());
    af.update(Message::AddFriendChanged("  Augustus  ".into()));
    assert_eq!(af.update(Message::AddFriendOk), vec![Action::AddFriend("Augustus".into())]);
    assert_eq!(af.update(Message::AddFriendCancel), vec![Action::DismissDialog]);

    // Direct Connect empty host & invalid port guards
    let mut dc = screen(WonDialog::DirectConnect(DirectConnectDialog::default()));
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
    let mut s = screen(WonDialog::DirectConnect(sample_direct_connect()));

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
    let t = english();
    assert_eq!(dlg.adapters[0].display_name(&t), "<Default>");
    // Empty name falls back to the lobby's unknown adapter text
    let unknown = dlg.adapters.iter().find(|a| a.host == 0x0A00_0002).unwrap();
    assert_eq!(unknown.display_name(&t), "<Unknown>");
    assert_eq!(dlg.adapters[1].display_name(&t), "eth0");
    // Initial selection matches local_host
    assert_eq!(dlg.selected_address(), 0xC0A8_0105);

    let mut s = screen(WonDialog::ChooseNetworkAdapter(dlg));
    s.update(Message::AdapterSelect(0));
    assert_eq!(s.update(Message::AdapterConfirm), vec![Action::SelectNetworkAdapter(0)]);
    assert_eq!(s.update(Message::AdapterCancel), vec![Action::DismissDialog]);
}

#[test]
fn lobby_options_toggles_social_lists_and_defaults() {
    let mut s = screen(WonDialog::LobbyOptions(sample_lobby_options()));

    s.update(Message::OptionsToggleShowInProgress);
    s.update(Message::OptionsToggleAutoPing);
    s.update(Message::OptionsToggleProfanityFilter);
    s.update(Message::OptionsToggleAnonymous);

    if let WonDialog::LobbyOptions(d) = s.dialog() {
        assert!(!d.prefs.show_games_in_progress);
        assert!(!d.prefs.auto_ping_games);
        assert!(!d.prefs.filter_dirty_words);
        assert!(d.prefs.anonymous_to_friends);
    } else {
        panic!("expected LobbyOptions");
    }

    // Friends & Ignore management
    s.update(Message::OptionsSelectTab(OptionsTab::Friends));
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

    // Restore Defaults resets the flags but preserves friends & ignored lists
    s.update(Message::OptionsRestoreDefaults);
    if let WonDialog::LobbyOptions(d) = s.dialog() {
        assert!(d.prefs.show_games_in_progress);
        assert!(d.prefs.auto_ping_games);
        assert!(!d.prefs.anonymous_to_friends);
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
    let mut host_screen = screen(WonDialog::ConnectWait(dlg.clone()));
    assert_eq!(host_screen.update(Message::ConnectAbortLaunch), vec![Action::AbortLaunch]);
    assert_eq!(host_screen.update(Message::ConnectLeaveGame), vec![Action::LeaveGame]);

    // Client cannot Abort Launch, can Leave Game
    dlg.is_host = false;
    let mut client_screen = screen(WonDialog::ConnectWait(dlg));
    assert!(client_screen.update(Message::ConnectAbortLaunch).is_empty());
    assert_eq!(client_screen.update(Message::ConnectLeaveGame), vec![Action::LeaveGame]);
}

#[test]
fn lobby_file_dialog_load_and_nested_delete_confirmation_flow() {
    let mut s = screen(WonDialog::LobbyFile(sample_lobby_file()));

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
    let mut st_block = screen(WonDialog::Status(StatusDialog::new("Please Wait", "Loading...", false)));
    assert!(st_block.update(Message::StatusCancel).is_empty());

    // Cancellable status emits CancelStatus
    let mut st_cancel = screen(WonDialog::Status(StatusDialog::new("Searching", "Finding games...", true)));
    assert_eq!(st_cancel.update(Message::StatusCancel), vec![Action::CancelStatus]);

    // Confirm OK/Cancel & Yes/No
    let mut c = screen(WonDialog::Confirm(ConfirmDialog::yes_no("Kick Player", "Kick Hannibal from the game?")));
    assert_eq!(c.update(Message::ConfirmAccept), vec![Action::ConfirmAccepted]);
    assert_eq!(c.update(Message::ConfirmCancel), vec![Action::DismissDialog]);

    // ErrorScreen retryable vs non-retryable
    let mut err = screen(WonDialog::Error(ErrorScreen::default()));
    assert_eq!(err.update(Message::ErrorRetry), vec![Action::RetryLobby]);
    assert_eq!(err.update(Message::ErrorBack), vec![Action::DismissDialog]);

    let mut err_no_retry = screen(WonDialog::Error(ErrorScreen::new("Lobby Error", "Fatal socket failure.", false)));
    assert!(err_no_retry.update(Message::ErrorRetry).is_empty());
    assert_eq!(err_no_retry.update(Message::ErrorBack), vec![Action::DismissDialog]);
}

#[test]
fn snapshot_read_from_host_trait_and_click_sound_classification() {
    struct FakeHost(Option<WonDialog>);
    impl WonDialogsHost for FakeHost {
        fn texts(&mut self) -> Texts {
            english()
        }

        fn active_dialog(&mut self) -> Option<WonDialog> {
            self.0.clone()
        }
    }

    let mut empty = FakeHost(None);
    assert!(Snapshot::read(&mut empty).is_none());

    let mut active = FakeHost(Some(WonDialog::LanPort(LanPortDialog::default())));
    let snap = Snapshot::read(&mut active).expect("snapshot");
    assert!(matches!(snap.dialog, WonDialog::LanPort(_)));
    assert_eq!(snap.texts, english());

    assert!(Action::SetLanPort(8585).plays_click_sound());
    assert!(Action::DismissDialog.plays_click_sound());
    assert!(!Action::DirectConnectSaveHistory(Vec::new()).plays_click_sound());
}

#[test]
fn texts_read_every_id_the_old_gui_uses() {
    let t = english();
    assert_eq!(t.ok, "OK");
    assert_eq!(t.direct_connect_title, "Direct Connection Data...");
    assert_eq!(t.adapter_default, "<Default>");
    assert_eq!(t.state_timed_out, "The operation timed out.");
    for text in t.all() {
        assert!(!text.is_empty() && !text.contains("Ctrl.") && !text.contains("Dialog."), "missing: {text}");
    }
    // a missing text shows its id
    let none = Texts::read(|_, _| None);
    assert_eq!(none.ok, "LobbyGlobal.OK");
    assert_eq!(none.state_timed_out, "WONStatus.TimedOut");
}

#[test]
fn the_screen_source_has_no_literal_user_facing_text() {
    // every string literal outside the tests is a probe key, a mark without words, a format of values, or a text's
    // id in a lookup
    let source = include_str!("won_dialogs.rs");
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

// =====================================================================================================================
// Level 2: iced_test::Simulator Interaction & Probe Tests (Every Dialog Variant)
// =====================================================================================================================

#[test]
fn simulator_direct_connect_and_probes() {
    theme::load_test_fonts();
    let s = screen(WonDialog::DirectConnect(sample_direct_connect()));
    let mut ui = sim(&s);
    ui.find("Direct Connection Data...").expect("title");
    ui.find("Direct Connect").expect("the saved hosts' heading");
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
    let lan_name = screen(WonDialog::LanName(LanNameDialog::new("Caesar")));
    let mut ui = sim(&lan_name);
    ui.find("Enter Name...").expect("title");
    ui.click("OK").expect("OK button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::LanNameOk, Message::LanNameCancel]);
    assert!(probe_keys(&lan_name).contains(&"won_lan_name_input"));

    // LAN Port (valid)
    let lan_port = screen(WonDialog::LanPort(LanPortDialog::new(8585, 33334)));
    let mut ui = sim(&lan_port);
    ui.find("Specify Port...").expect("title");
    ui.find("Broadcast Port: ").expect("the port's label");
    ui.find("Port must be in the range of 5000-65535,").expect("the rule");
    ui.find("and must differ from game port: 33334").expect("the game port");
    ui.click("OK").expect("OK button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::LanPortOk, Message::LanPortCancel]);

    // LAN Port (a clash keeps OK disabled; the rule stays shown)
    let lan_clash = screen(WonDialog::LanPort(LanPortDialog::new(33334, 33334)));
    let mut ui = sim(&lan_clash);
    ui.find("and must differ from game port: 33334").expect("the rule");
    ui.click("OK").expect("OK button");
    assert!(ui.into_messages().next().is_none(), "OK is disabled on a clash");
}

#[test]
fn simulator_password_and_add_friend_and_probes() {
    theme::load_test_fonts();

    let mut pw_dlg = PasswordDialog::new("Enter password for Roman Conquest");
    pw_dlg.password_input = "secret".into();
    let pw = screen(WonDialog::Password(pw_dlg));
    let mut ui = sim(&pw);
    ui.find("Enter Password...").expect("title");
    ui.find("Enter password for Roman Conquest").expect("the lobby's prompt");
    ui.find("Password:").expect("the label");
    ui.click("OK").expect("OK button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::PasswordOk, Message::PasswordCancel]);
    assert!(probe_keys(&pw).contains(&"won_password_input"));

    let mut af_dlg = AddFriendDialog::new();
    af_dlg.username_input = "Augustus".into();
    let af = screen(WonDialog::AddFriend(af_dlg));
    let mut ui = sim(&af);
    ui.find("Enter username...").expect("title");
    ui.click("OK").expect("OK button");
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
    let s = screen(WonDialog::ChooseNetworkAdapter(dlg));
    let mut ui = sim(&s);
    ui.find("Choose Network Adapter...").expect("title");
    ui.find("<Default>").expect("Default adapter");
    ui.find("<Unknown>").expect("Unknown fallback");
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
    let mut s = screen(WonDialog::LobbyOptions(sample_lobby_options()));

    // General tab
    let mut ui = sim(&s);
    ui.find("Options").expect("title");
    ui.click("Show Games in Progress").expect("games in progress");
    ui.click("Auto Ping Games").expect("auto ping");
    ui.click("Sound: Lobby Effects").expect("lobby effects");
    ui.click("Sound: Lobby Music").expect("lobby music");
    ui.click("Sound: Staging Effects").expect("staging effects");
    ui.click("Show Warnings and Confirmations").expect("confirmations");
    ui.click("Advanced").expect("the chat tab");
    ui.click("Restore Defaults").expect("Restore Defaults");
    ui.click("OK").expect("Save button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![
            Message::OptionsToggleShowInProgress,
            Message::OptionsToggleAutoPing,
            Message::OptionsToggleLobbySfx,
            Message::OptionsToggleLobbyMusic,
            Message::OptionsToggleStagingSfx,
            Message::OptionsToggleConfirmations,
            Message::OptionsSelectTab(OptionsTab::Chat),
            Message::OptionsRestoreDefaults,
            Message::OptionsSave,
            Message::OptionsCancel,
        ]
    );
    assert_eq!(
        probe_keys(&s)[..3],
        ["won_opts_tab_general", "won_opts_tab_chat", "won_opts_tab_social"],
        "the tabs first"
    );

    // Chat tab
    s.update(Message::OptionsSelectTab(OptionsTab::Chat));
    let mut ui = sim(&s);
    ui.click("Sound: Chat Effects").expect("chat effects");
    ui.click("Filter Dirty Words").expect("dirty words filter");
    ui.click("Anonymous to Friends").expect("anonymity");
    ui.click("Common Options").expect("the general tab");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![
            Message::OptionsToggleChatSfx,
            Message::OptionsToggleProfanityFilter,
            Message::OptionsToggleAnonymous,
            Message::OptionsSelectTab(OptionsTab::General),
        ]
    );

    // Friends tab: the friends' list comes first, its Add and Remove the first of their names
    s.update(Message::OptionsSelectTab(OptionsTab::Friends));
    s.update(Message::OptionsFriendInputChanged("Scipio".into()));
    let mut ui = sim(&s);
    ui.find("Ignore").expect("the ignore list's heading");
    ui.click("Add").expect("Add Friend button");
    ui.click("Remove").expect("Remove Friend button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::OptionsAddFriend, Message::OptionsRemoveFriend]);
    let keys = probe_keys(&s);
    for expected in ["won_opts_friend_add", "won_opts_friend_remove", "won_opts_ignore_add", "won_opts_ignore_remove"] {
        assert!(keys.contains(&expected), "missing {expected} in {keys:?}");
    }
}

#[test]
fn simulator_connect_wait_host_and_client_and_probes() {
    theme::load_test_fonts();

    let host = screen(WonDialog::ConnectWait(sample_connect_wait(true)));
    let mut ui = sim(&host);
    ui.find("Connecting to Game...").expect("title");
    ui.find("2 / 4 (50%)").expect("progress summary");
    for heading in ["Players", "Ping", "Status"] {
        ui.find(heading).expect("a heading");
    }
    for state in ["Ready", "Please Wait...", "The operation timed out."] {
        ui.find(state).expect("a player's state");
    }
    ui.click("Abort Launch").expect("Abort Launch button");
    ui.click("Leave Game").expect("Leave Game button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ConnectAbortLaunch, Message::ConnectLeaveGame]);
    let host_keys = probe_keys(&host);
    assert!(host_keys.contains(&"won_connect_abort"));
    assert!(host_keys.contains(&"won_connect_leave"));
    assert!(host_keys.contains(&"won_connect_row_0"));

    let client = screen(WonDialog::ConnectWait(sample_connect_wait(false)));
    let mut ui = sim(&client);
    ui.click("Leave Game").expect("Leave Game button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ConnectLeaveGame]);
    assert!(!probe_keys(&client).contains(&"won_connect_abort"));
}

#[test]
fn simulator_lobby_file_and_nested_delete_confirm_and_probes() {
    theme::load_test_fonts();
    let mut s = screen(WonDialog::LobbyFile(sample_lobby_file()));
    let mut ui = sim(&s);
    ui.find("Load Saved Game...").expect("title");
    for heading in ["Name", "Map Type", "Players"] {
        ui.find(heading).expect("a heading");
    }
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
    ui.find("Delete File?").expect("nested confirm title");
    ui.find("Are you sure that you want to delete the selected file?").expect("the question");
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
    let st = screen(WonDialog::Status(StatusDialog::new("Connecting", "Contacting WON master server...", true)));
    let mut ui = sim(&st);
    ui.find("Contacting WON master server...").expect("status body");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::StatusCancel]);

    // Confirm (OK/Cancel)
    let okc = screen(WonDialog::Confirm(ConfirmDialog::ok_cancel("Leave Lobby", "Return to the main menu?")));
    let mut ui = sim(&okc);
    ui.click("OK").expect("OK button");
    ui.click("Cancel").expect("Cancel button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ConfirmAccept, Message::ConfirmCancel]);

    // Confirm (Yes/No)
    let yn = screen(WonDialog::Confirm(ConfirmDialog::yes_no("Overwrite Save", "Replace existing saved game?")));
    let mut ui = sim(&yn);
    ui.click("Yes").expect("Yes button");
    ui.click("No").expect("No button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::ConfirmAccept, Message::ConfirmCancel]);

    // Error Screen
    let err = screen(WonDialog::Error(ErrorScreen::default()));
    let mut ui = sim(&err);
    ui.find("Init Failed").expect("error title");
    ui.find("Failed to initialize online system.").expect("error details");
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
        let s = screen(WonDialog::DirectConnect(sample_direct_connect()));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_direct_connect")
    };
    let connect_wait = {
        let s = screen(WonDialog::ConnectWait(sample_connect_wait(true)));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_connect_wait")
    };
    let lobby_options = {
        let s = screen(WonDialog::LobbyOptions(sample_lobby_options()));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_lobby_options")
    };
    let lobby_options_chat = {
        let mut s = screen(WonDialog::LobbyOptions(sample_lobby_options()));
        s.update(Message::OptionsSelectTab(OptionsTab::Chat));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_lobby_options_chat")
    };
    let lobby_options_friends = {
        let mut s = screen(WonDialog::LobbyOptions(sample_lobby_options()));
        s.update(Message::OptionsSelectTab(OptionsTab::Friends));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_lobby_options_friends")
    };
    let lobby_file = {
        let s = screen(WonDialog::LobbyFile(sample_lobby_file()));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_lobby_file")
    };
    let add_friend = {
        let mut dlg = AddFriendDialog::new();
        dlg.username_input = "Augustus".into();
        let s = screen(WonDialog::AddFriend(dlg));
        let mut ui = sim(&s);
        check_golden(&mut ui, "won_dialog_add_friend")
    };

    assert_ne!(direct_connect, connect_wait);
    assert_ne!(direct_connect, lobby_options);
    assert_ne!(direct_connect, lobby_file);
    assert_ne!(connect_wait, lobby_options);
    assert_ne!(connect_wait, lobby_file);
    assert_ne!(lobby_options, lobby_file);
    assert_ne!(lobby_options, lobby_options_chat);
    assert_ne!(lobby_options, lobby_options_friends);
    assert_ne!(lobby_options_chat, lobby_options_friends);
    assert_ne!(add_friend, direct_connect);
    assert_ne!(add_friend, lobby_file);
}

/// The lobby's message boxes and prompts the live LAN gate shows (the wrong password's message, the dissolve
/// question) and their siblings: each its own golden, each unlike the others.
#[test]
fn pixels_message_boxes_and_prompts_golden_hashes() {
    theme::load_test_fonts();
    let shots = [
        (
            "won_dialog_error",
            WonDialog::Error(ErrorScreen::new("Join Game Error", "The password you entered is not correct.", false)),
        ),
        (
            "won_dialog_confirm",
            WonDialog::Confirm(ConfirmDialog::yes_no("Leave Game", "Do you want to dissolve this game?")),
        ),
        ("won_dialog_status", WonDialog::Status(StatusDialog::new("Joining Game", "Connecting to the game...", true))),
        ("won_dialog_password", WonDialog::Password(PasswordDialog::new("This game requires a password."))),
        ("won_dialog_lan_name", WonDialog::LanName(LanNameDialog::new("lanhost"))),
        ("won_dialog_lan_port", WonDialog::LanPort(LanPortDialog::new(8585, 33334))),
    ];
    let hashes: Vec<String> = shots
        .into_iter()
        .map(|(name, dialog)| {
            let s = screen(dialog);
            let mut ui = sim(&s);
            check_golden(&mut ui, name)
        })
        .collect();
    for (i, a) in hashes.iter().enumerate() {
        for b in &hashes[i + 1..] {
            assert_ne!(a, b, "two dialogs drew the same pixels");
        }
    }
}

#[test]
fn dialog_controls_dispatch_expected_actions() {
    let mut s = screen(WonDialog::DirectConnect(sample_direct_connect()));
    assert!(!s.update(Message::DirectConnectCancel).is_empty());
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = screen(WonDialog::LanPort(LanPortDialog::new(8585, 33334)));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("won_dialogs", |size| s.view::<Cpu>(size));
}
