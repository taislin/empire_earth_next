//! Unit tests (Levels 1–3) for the iced WON Internet Lobby & Account screens (`won_internet.rs`).

use super::*;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE_1024: Size = Size::new(1024.0, 768.0);
const SIZE_800: Size = Size::new(800.0, 600.0);

struct FakeWonInternetHost {
    connection_status: ConnectionStatus,
    motd: String,
    server_news: String,
    username: String,
    is_logged_in: bool,
    is_moderator: bool,
    tou_text: String,
    credits_text: String,
    rooms: Vec<WonRoomRow>,
    games: Vec<WonGameRow>,
    players: Vec<WonPlayerRow>,
    bad_users: Vec<BadUserEntry>,
    chat: Vec<WonChatEntry>,
}

impl WonInternetHost for FakeWonInternetHost {
    fn connection_status(&mut self) -> ConnectionStatus {
        self.connection_status
    }
    fn motd(&mut self) -> String {
        self.motd.clone()
    }
    fn server_news(&mut self) -> String {
        self.server_news.clone()
    }
    fn username(&mut self) -> String {
        self.username.clone()
    }
    fn is_logged_in(&mut self) -> bool {
        self.is_logged_in
    }
    fn is_moderator(&mut self) -> bool {
        self.is_moderator
    }
    fn tou_text(&mut self) -> String {
        self.tou_text.clone()
    }
    fn credits_text(&mut self) -> String {
        self.credits_text.clone()
    }
    fn rooms(&mut self) -> Vec<WonRoomRow> {
        self.rooms.clone()
    }
    fn games(&mut self) -> Vec<WonGameRow> {
        self.games.clone()
    }
    fn players(&mut self) -> Vec<WonPlayerRow> {
        self.players.clone()
    }
    fn bad_users(&mut self) -> Vec<BadUserEntry> {
        self.bad_users.clone()
    }
    fn chat_log(&mut self) -> Vec<WonChatEntry> {
        self.chat.clone()
    }
}

fn sample_rooms() -> Vec<WonRoomRow> {
    vec![
        WonRoomRow { id: 1, name: "Main Lobby".into(), user_count: 42, max_users: 100, has_password: false },
        WonRoomRow { id: 2, name: "Clan Wars".into(), user_count: 14, max_users: 64, has_password: true },
        WonRoomRow { id: 3, name: "Beginners".into(), user_count: 9, max_users: 64, has_password: false },
    ]
}

fn sample_games() -> Vec<WonGameRow> {
    vec![
        WonGameRow {
            id: 201,
            name: "Prehistoric 2v2".into(),
            host: "Caesar".into(),
            players: 2,
            max_players: 4,
            skill_level: 2,
            status: GameStatus::Open,
            ping_ms: 34,
            has_password: false,
        },
        WonGameRow {
            id: 202,
            name: "Clan Cup Finals".into(),
            host: "Alexander".into(),
            players: 4,
            max_players: 4,
            skill_level: 4,
            status: GameStatus::Full,
            ping_ms: 48,
            has_password: true,
        },
        WonGameRow {
            id: 203,
            name: "Nano Age FFA".into(),
            host: "Napoleon".into(),
            players: 3,
            max_players: 6,
            skill_level: 3,
            status: GameStatus::InProgress,
            ping_ms: 62,
            has_password: false,
        },
    ]
}

fn sample_players() -> Vec<WonPlayerRow> {
    vec![
        WonPlayerRow {
            id: 1,
            name: "Caesar".into(),
            is_friend: false,
            is_muted: false,
            is_ignored: false,
            is_moderator: true,
            is_local: true,
        },
        WonPlayerRow {
            id: 2,
            name: "Hannibal".into(),
            is_friend: true,
            is_muted: false,
            is_ignored: false,
            is_moderator: false,
            is_local: false,
        },
        WonPlayerRow {
            id: 3,
            name: "Troublemaker".into(),
            is_friend: false,
            is_muted: true,
            is_ignored: false,
            is_moderator: false,
            is_local: false,
        },
    ]
}

fn sample_bad_users() -> Vec<BadUserEntry> {
    vec![BadUserEntry {
        name: "Troublemaker".into(),
        is_banned: false,
        is_muted: true,
        reason: "Chat spam".into(),
        remaining_mins: 15,
    }]
}

fn sample_chat() -> Vec<WonChatEntry> {
    vec![
        WonChatEntry {
            timestamp: "12:00".into(),
            sender: "WON".into(),
            recipient: None,
            text: "Welcome to Empire Earth Internet Lobby!".into(),
            channel: ChatChannel::Motd,
        },
        WonChatEntry {
            timestamp: "12:01".into(),
            sender: "System".into(),
            recipient: None,
            text: "Joined Main Lobby.".into(),
            channel: ChatChannel::System,
        },
        WonChatEntry {
            timestamp: "12:02".into(),
            sender: "Hannibal".into(),
            recipient: None,
            text: "Hosting Prehistoric 2v2, join up!".into(),
            channel: ChatChannel::Room,
        },
        WonChatEntry {
            timestamp: "12:03".into(),
            sender: "Hannibal".into(),
            recipient: Some("Caesar".into()),
            text: "Ready for our match?".into(),
            channel: ChatChannel::Whisper,
        },
    ]
}

fn sample_login_snapshot() -> WonInternetSnapshot {
    WonInternetSnapshot {
        active_tab: RootTab::Internet,
        sub_view: WonSubView::Login,
        connection_status: ConnectionStatus::Connected,
        motd: "Welcome to Empire Earth Online (WON.net)!".into(),
        server_news: "Season 4 Ladder is live. Report bugs on the community tracker.".into(),
        username: "Caesar".into(),
        is_logged_in: false,
        is_moderator: false,
        tou_text: DEFAULT_TOU_TEXT.to_owned(),
        credits_text: DEFAULT_CREDITS_TEXT.to_owned(),
        rooms: sample_rooms(),
        selected_room: Some(0),
        games: sample_games(),
        selected_game: Some(0),
        game_filter: GameFilter::All,
        players: sample_players(),
        selected_player: Some(1),
        bad_users: sample_bad_users(),
        chat: sample_chat(),
        chat_filter: None,
    }
}

fn sample_lobby_snapshot(is_moderator: bool) -> WonInternetSnapshot {
    WonInternetSnapshot {
        sub_view: WonSubView::InternetLobby,
        connection_status: ConnectionStatus::Authenticated,
        is_logged_in: true,
        is_moderator,
        ..sample_login_snapshot()
    }
}

fn simulator_at(s: &WonRootScreen, size: Size) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), size, s.view::<Cpu>(size))
}

// ---- Level 1: Pure Logic & Validation

#[test]
fn snapshot_read_builds_login_and_lobby_from_host() {
    let mut host = FakeWonInternetHost {
        connection_status: ConnectionStatus::Connected,
        motd: "Server MOTD".into(),
        server_news: "Patch notes".into(),
        username: "Scipio".into(),
        is_logged_in: false,
        is_moderator: false,
        tou_text: String::new(),
        credits_text: String::new(),
        rooms: sample_rooms(),
        games: sample_games(),
        players: sample_players(),
        bad_users: sample_bad_users(),
        chat: sample_chat(),
    };
    let snap = WonInternetSnapshot::read(&mut host);
    assert_eq!(snap.sub_view, WonSubView::Login);
    assert_eq!(snap.username, "Scipio");
    assert_eq!(snap.rooms.len(), 3);
    assert_eq!(snap.games.len(), 3);
    assert_eq!(snap.players.len(), 3);
    assert!(!snap.tou_text.is_empty());
    assert!(!snap.credits_text.is_empty());

    host.is_logged_in = true;
    host.is_moderator = true;
    host.connection_status = ConnectionStatus::Authenticated;
    let logged_in = WonInternetSnapshot::read(&mut host);
    assert_eq!(logged_in.sub_view, WonSubView::InternetLobby);
    assert!(logged_in.is_moderator);
}

#[test]
fn login_and_create_account_validation_and_tou_gating() {
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());

    // Invalid login: short username / short password
    s.update(Message::LoginUsernameChanged("ab".into()));
    s.update(Message::LoginPasswordChanged("123".into()));
    assert!(s.update(Message::SubmitLogin).is_empty());
    assert!(s.login_form().error.is_some());
    assert_eq!(s.sub_view(), WonSubView::Login);

    // Valid login transitions to InternetLobby
    s.update(Message::LoginUsernameChanged("Caesar".into()));
    s.update(Message::LoginPasswordChanged("secret123".into()));
    s.update(Message::ToggleRememberPassword);
    assert!(s.login_form().remember_password);
    assert_eq!(
        s.update(Message::SubmitLogin),
        vec![WonInternetAction::Login {
            username: "Caesar".into(),
            password: "secret123".into(),
            remember_password: true,
        }]
    );
    assert_eq!(s.sub_view(), WonSubView::InternetLobby);
    assert!(s.snapshot().is_logged_in);

    // Logout returns to Login
    assert_eq!(s.update(Message::Logout), vec![WonInternetAction::Logout]);
    assert_eq!(s.sub_view(), WonSubView::Login);

    // Create Account validation + TOU gating
    s.update(Message::OpenCreateAccount);
    assert_eq!(s.sub_view(), WonSubView::CreateAccount);
    s.update(Message::CreateUsernameChanged("Augustus".into()));
    s.update(Message::CreatePasswordChanged("pass1234".into()));
    s.update(Message::CreateConfirmPasswordChanged("mismatch".into()));
    s.update(Message::CreateEmailChanged("augustus@rome.example".into()));
    assert!(s.update(Message::SubmitCreateAccount).is_empty());
    assert_eq!(s.create_account_form().error.as_deref(), Some("Passwords do not match."));

    // Fix password mismatch, but TOU is still not accepted
    s.update(Message::CreateConfirmPasswordChanged("pass1234".into()));
    assert!(s.update(Message::SubmitCreateAccount).is_empty());
    assert!(s.create_account_form().error.as_deref().unwrap().contains("Terms of Use"));

    // Open TOU, Decline keeps it unaccepted
    s.update(Message::OpenTou);
    assert_eq!(s.sub_view(), WonSubView::TermsOfUse);
    assert_eq!(s.update(Message::DeclineTou), vec![WonInternetAction::DeclineTou]);
    assert_eq!(s.sub_view(), WonSubView::CreateAccount);
    assert!(!s.create_account_form().tou_accepted);

    // Open TOU, Accept unlocks account creation
    s.update(Message::OpenTou);
    assert_eq!(s.update(Message::AcceptTou), vec![WonInternetAction::AcceptTou]);
    assert_eq!(s.sub_view(), WonSubView::CreateAccount);
    assert!(s.create_account_form().tou_accepted);

    assert_eq!(
        s.update(Message::SubmitCreateAccount),
        vec![WonInternetAction::CreateAccount {
            username: "Augustus".into(),
            password: "pass1234".into(),
            email: "augustus@rome.example".into(),
        }]
    );
    assert_eq!(s.sub_view(), WonSubView::InternetLobby);
}

#[test]
fn root_tabs_motd_and_credits_navigation() {
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());

    assert_eq!(s.update(Message::SelectRootTab(RootTab::Lan)), vec![WonInternetAction::SelectRootTab(RootTab::Lan)]);
    assert_eq!(s.active_tab(), RootTab::Lan);
    assert_eq!(s.sub_view(), WonSubView::Root);

    assert_eq!(
        s.update(Message::SelectRootTab(RootTab::DirectConnect)),
        vec![WonInternetAction::SelectRootTab(RootTab::DirectConnect)]
    );
    assert_eq!(s.active_tab(), RootTab::DirectConnect);

    // Credits opens and closes back to previous view
    s.update(Message::OpenCredits);
    assert_eq!(s.sub_view(), WonSubView::Credits);
    s.update(Message::CloseCredits);
    assert_eq!(s.sub_view(), WonSubView::Root);

    assert_eq!(s.update(Message::OpenOptions), vec![WonInternetAction::OpenOptions]);
    assert_eq!(s.update(Message::BackToMainMenu), vec![WonInternetAction::BackToMainMenu]);
}

#[test]
fn room_creation_validation_and_selection() {
    assert!(check_name_and_password("General", false, "").is_ok());
    assert!(check_name_and_password("   ", false, "").is_err());
    assert!(check_name_and_password("Private", true, "").is_err());
    assert!(check_name_and_password("Private", true, "pw").is_ok());

    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
    assert_eq!(
        s.update(Message::SelectRoom(1)),
        vec![WonInternetAction::JoinRoom { room_id: 2, room_name: "Clan Wars".into() }]
    );

    s.update(Message::OpenCreateRoomModal);
    assert_eq!(*s.lobby_modal(), LobbyModal::CreateRoom);
    // Blank name rejected
    assert!(s.update(Message::ConfirmCreateRoom).is_empty());
    assert!(s.create_room_form().error.is_some());

    // Password required when toggled
    s.update(Message::CreateRoomNameChanged("Pro Players".into()));
    s.update(Message::ToggleCreateRoomPassword);
    assert!(s.update(Message::ConfirmCreateRoom).is_empty());
    assert!(s.create_room_form().error.is_some());

    s.update(Message::CreateRoomPasswordChanged("vip42".into()));
    assert_eq!(
        s.update(Message::ConfirmCreateRoom),
        vec![WonInternetAction::CreateRoom { name: "Pro Players".into(), password: Some("vip42".into()) }]
    );
    assert_eq!(*s.lobby_modal(), LobbyModal::None);
    assert_eq!(s.snapshot().rooms.len(), 4);
    assert!(s.snapshot().rooms.last().unwrap().has_password);
}

#[test]
fn game_list_filtering_and_join_gating() {
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
    assert_eq!(s.snapshot().filtered_games().len(), 3);

    // Filter Open only -> only game 201 remains
    s.update(Message::SetGameFilter(GameFilter::OpenOnly));
    let open = s.snapshot().filtered_games();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].1.id, 201);
    assert_eq!(
        s.update(Message::JoinSelectedGame),
        vec![WonInternetAction::JoinGame { game_id: 201, game_name: "Prehistoric 2v2".into() }]
    );

    // Switch back to All, select Full game (index 1) -> Join blocked
    s.update(Message::SetGameFilter(GameFilter::All));
    s.update(Message::SelectGame(1));
    assert!(s.update(Message::JoinSelectedGame).is_empty());

    assert_eq!(s.update(Message::HostGame), vec![WonInternetAction::HostGame]);
    assert_eq!(s.update(Message::RefreshGames), vec![WonInternetAction::RefreshGames]);
}

#[test]
fn multi_channel_chat_and_whisper_routing() {
    assert_eq!(parse_chat_input("   "), None);
    assert_eq!(parse_chat_input("hello all"), Some(ParsedChat::Room("hello all".into())));
    assert_eq!(
        parse_chat_input("/w Hannibal gl hf!"),
        Some(ParsedChat::Whisper { target: "Hannibal".into(), text: "gl hf!".into() })
    );
    assert_eq!(
        parse_chat_input("/whisper Scipio ready?"),
        Some(ParsedChat::Whisper { target: "Scipio".into(), text: "ready?".into() })
    );

    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
    assert_eq!(s.snapshot().filtered_chat().len(), 4);

    s.update(Message::SetChatFilter(Some(ChatChannel::Whisper)));
    assert_eq!(s.snapshot().filtered_chat().len(), 1);
    s.update(Message::SetChatFilter(None));

    // Room chat
    s.update(Message::ChatInputChanged("Anyone for 2v2?".into()));
    assert_eq!(s.update(Message::SendChat), vec![WonInternetAction::SendRoomChat("Anyone for 2v2?".into())]);
    assert_eq!(s.chat_input(), "");

    // Prepare whisper to selected player (Hannibal, idx 1) and send
    s.update(Message::SelectPlayer(1));
    s.update(Message::PrepareWhisperSelected);
    assert_eq!(s.chat_input(), "/w Hannibal ");
    s.update(Message::ChatInputChanged("/w Hannibal see you in room 2".into()));
    assert_eq!(
        s.update(Message::SendChat),
        vec![WonInternetAction::SendWhisper { target: "Hannibal".into(), text: "see you in room 2".into() }]
    );
    assert_eq!(s.snapshot().chat.last().unwrap().channel, ChatChannel::Whisper);
}

#[test]
fn player_actions_admin_moderation_and_bad_user_list() {
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(true));

    // Select Troublemaker (idx 2)
    s.update(Message::SelectPlayer(2));
    assert_eq!(s.update(Message::AddSelectedFriend), vec![WonInternetAction::AddFriend("Troublemaker".into())]);
    assert!(s.snapshot().players[2].is_friend);

    assert_eq!(
        s.update(Message::ToggleIgnoreSelected),
        vec![WonInternetAction::ToggleIgnore { player_id: 3, player_name: "Troublemaker".into(), ignored: true }]
    );
    assert!(s.snapshot().players[2].is_ignored);

    // Moderator opens Admin Action modal and bans Troublemaker
    s.update(Message::OpenAdminActionModal);
    assert!(matches!(s.lobby_modal(), LobbyModal::AdminAction { target_id: 3, .. }));
    s.update(Message::SelectAdminActionKind(AdminActionKind::Ban));
    s.update(Message::AdminDurationChanged("60".into()));
    s.update(Message::AdminCommentChanged("Repeated flooding".into()));
    assert_eq!(
        s.update(Message::ConfirmAdminAction),
        vec![WonInternetAction::AdminAction {
            kind: AdminActionKind::Ban,
            target_id: 3,
            target_name: "Troublemaker".into(),
            duration_mins: 60,
            comment: "Repeated flooding".into(),
        }]
    );
    assert_eq!(s.snapshot().players.len(), 2);
    assert!(s.snapshot().bad_users.iter().any(|b| b.name == "Troublemaker" && b.is_banned));

    // Bad User list viewer + Remove
    s.update(Message::OpenBadUserList);
    assert_eq!(*s.lobby_modal(), LobbyModal::BadUserList);
    assert_eq!(
        s.update(Message::RemoveBadUser("Troublemaker".into())),
        vec![WonInternetAction::RemoveBadUser("Troublemaker".into())]
    );
    assert!(s.snapshot().bad_users.is_empty());
}

// ---- Level 2: Interaction & Probes

#[test]
fn root_and_login_interaction_and_probes() {
    theme::load_test_fonts();
    let s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find("WON ACCOUNT LOGIN").expect("login header");
    ui.find("SERVER MOTD & NEWS").expect("motd header");
    ui.click("LAN").expect("LAN tab");
    ui.click("Direct Connect").expect("Direct Connect tab");
    ui.click("Options").expect("Options button");
    ui.click("Credits").expect("Credits button");
    ui.click("Remember Password").expect("Remember toggle");
    ui.click("Login").expect("Login button");
    ui.click("Create Account").expect("Create Account button");
    ui.click("Terms of Use").expect("TOU button");

    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            Message::SelectRootTab(RootTab::Lan),
            Message::SelectRootTab(RootTab::DirectConnect),
            Message::OpenOptions,
            Message::OpenCredits,
            Message::ToggleRememberPassword,
            Message::SubmitLogin,
            Message::OpenCreateAccount,
            Message::OpenTou,
        ]
    );

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let keys: Vec<&str> =
        ee_iced::probe::probe(s.view::<Cpu>(SIZE_1024), SIZE_1024, &mut renderer).into_iter().map(|p| p.key).collect();
    for expected in [
        "won_tab_internet",
        "won_tab_lan",
        "won_tab_direct",
        "won_nav_options",
        "won_nav_credits",
        "won_login_username",
        "won_login_password",
        "won_login_remember",
        "won_login_submit",
        "won_login_create",
        "won_login_tou",
    ] {
        assert!(keys.contains(&expected), "missing probe key {expected} in {keys:?}");
    }
}

#[test]
fn create_account_tou_and_credits_interaction() {
    theme::load_test_fonts();
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());

    // Create Account view
    s.update(Message::OpenCreateAccount);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find("CREATE WON ACCOUNT").expect("create account title");
    ui.click("View Terms of Use").expect("View TOU button");
    ui.click("Back to Login").expect("Back to Login button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::OpenTou, Message::CancelCreateAccount]);

    // Terms of Use dialog
    s.update(Message::OpenTou);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find("TERMS OF USE").expect("TOU title");
    ui.click("Accept").expect("Accept button");
    ui.click("Decline").expect("Decline button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::AcceptTou, Message::DeclineTou]);

    // Credits dialog
    s.update(Message::OpenCredits);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find("MULTIPLAYER CREDITS").expect("Credits title");
    ui.click("Close").expect("Close button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::CloseCredits]);

    // Root overview
    s.update(Message::SelectRootTab(RootTab::Lan));
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find("LAN MODE").expect("Root LAN mode title");
    ui.click("Enter Internet Lobby").expect("Enter Internet Lobby button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::EnterInternetMode]);
}

#[test]
fn internet_lobby_and_modals_interaction_and_probes() {
    theme::load_test_fonts();
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(true));

    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find("CHAT ROOMS").expect("rooms header");
    ui.find("INTERNET GAMES").expect("games header");
    ui.find("Prehistoric 2v2").expect("first game");
    ui.click("Create Room").expect("Create Room button");
    ui.click("Open").expect("Open filter");
    ui.click("Join").expect("Join button");
    ui.click("Host Game").expect("Host Game button");
    ui.click("Refresh").expect("Refresh button");
    ui.click("Whisper").expect("Whisper button");
    ui.click("Add Friend").expect("Add Friend button");
    ui.click("Ignore").expect("Ignore button");
    ui.click("Admin Action").expect("Admin Action button");
    ui.click("Bad Users").expect("Bad Users button");
    ui.click("Send").expect("Send chat button");

    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            Message::OpenCreateRoomModal,
            Message::SetGameFilter(GameFilter::OpenOnly),
            Message::JoinSelectedGame,
            Message::HostGame,
            Message::RefreshGames,
            Message::PrepareWhisperSelected,
            Message::AddSelectedFriend,
            Message::ToggleIgnoreSelected,
            Message::OpenAdminActionModal,
            Message::OpenBadUserList,
            Message::SendChat,
        ]
    );

    // Create Room modal interaction
    s.update(Message::OpenCreateRoomModal);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find("CREATE CHAT ROOM").expect("create room modal");
    ui.click("Password Protected").expect("password toggle");
    ui.click("Cancel").expect("cancel create room");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::ToggleCreateRoomPassword, Message::CancelLobbyModal]
    );

    // Admin Action modal interaction
    s.update(Message::CancelLobbyModal);
    s.update(Message::OpenAdminActionModal);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find("ADMIN ACTION: Hannibal").expect("admin action modal");
    ui.click("Mute").expect("Mute kind");
    ui.click("Apply").expect("Apply admin action");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::SelectAdminActionKind(AdminActionKind::Mute), Message::ConfirmAdminAction]
    );
}

// ---- Level 3: Pixels (Deterministic CPU tiny-skia golden hashes at 800x600 & 1024x768)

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
fn pixels_login_and_internet_lobby_800x600_and_1024x768() {
    theme::load_test_fonts();

    let login_800 = {
        let s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());
        let mut ui = simulator_at(&s, SIZE_800);
        check(&mut ui, "won_internet_login_800x600")
    };
    let login_1024 = {
        let s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());
        let mut ui = simulator_at(&s, SIZE_1024);
        check(&mut ui, "won_internet_login_1024x768")
    };
    let lobby_800 = {
        let s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(true));
        let mut ui = simulator_at(&s, SIZE_800);
        check(&mut ui, "won_internet_lobby_800x600")
    };
    let lobby_1024 = {
        let s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(true));
        let mut ui = simulator_at(&s, SIZE_1024);
        check(&mut ui, "won_internet_lobby_1024x768")
    };

    assert_ne!(login_800, login_1024);
    assert_ne!(lobby_800, lobby_1024);
    assert_ne!(login_1024, lobby_1024);
}
