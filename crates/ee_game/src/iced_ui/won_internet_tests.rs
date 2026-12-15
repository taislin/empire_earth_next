//! Unit tests (Levels 1–3) for the iced WON Internet Lobby & Account screens (`won_internet.rs`): its texts from
//! the lobby's English resource files, its messages and actions, the widgets and their probe keys, the pixels.

use super::*;
use ee_won_lobby::lobbystrings::LobbyStrings;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE_1024: Size = Size::new(1024.0, 768.0);
const SIZE_800: Size = Size::new(800.0, 600.0);

const EN_LOBBY: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_LobbyResource.cfg");
const EN_GAME: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_GameResource.cfg");
const EN_STATUS: &str = include_str!("../../../../src/Empire Earth/Language/WONLobby/en/_WONStatus.cfg");

/// The English texts, from the committed resource files (the ids the old GUI uses).
fn english() -> Texts {
    let mut s = LobbyStrings::default();
    for file in [EN_LOBBY, EN_GAME, EN_STATUS] {
        s.parse(file);
    }
    Texts::read(|r, n| s.get(r, n).map(str::to_owned))
}

/// Clicks the widget probed as `key` (the screen's labels repeat: "Back", "Options"); the messages it sends.
fn click_key(s: &WonRootScreen, size: Size, key: &str) -> Vec<Message> {
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let probed = ee_iced::probe::probe(s.view::<Cpu>(size), size, &mut renderer);
    let centre = probed.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("no widget {key}")).bounds.center();
    let mut ui = simulator_at(s, size);
    ui.point_at(centre);
    ui.simulate(ee_iced::events::click_at(centre));
    ui.into_messages().collect()
}

struct FakeWonInternetHost {
    connection_status: ConnectionStatus,
    motd: String,
    server_news: String,
    username: String,
    is_logged_in: bool,
    is_moderator: bool,
    tou_text: String,
    credits: Vec<ee_won_lobby::lanview::CreditLine>,
    rooms: Vec<WonRoomRow>,
    games: Vec<WonGameRow>,
    players: Vec<WonPlayerRow>,
    bad_users: Vec<BadUserEntry>,
    chat: Vec<WonChatEntry>,
}

impl WonInternetHost for FakeWonInternetHost {
    fn texts(&mut self) -> Texts {
        english()
    }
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
    fn credits(&mut self) -> Vec<ee_won_lobby::lanview::CreditLine> {
        self.credits.clone()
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
        WonRoomRow {
            id: ee_won_lobby::lanview::RoomId { group: Some(1), ..Default::default() },
            name: "Main Lobby".into(),
            user_count: 42,
            max_users: 100,
            has_password: false,
        },
        WonRoomRow {
            id: ee_won_lobby::lanview::RoomId { group: Some(2), ..Default::default() },
            name: "Clan Wars".into(),
            user_count: 14,
            max_users: 64,
            has_password: true,
        },
        WonRoomRow {
            id: ee_won_lobby::lanview::RoomId { group: Some(3), ..Default::default() },
            name: "Beginners".into(),
            user_count: 9,
            max_users: 64,
            has_password: false,
        },
    ]
}

fn sample_games() -> Vec<WonGameRow> {
    vec![
        WonGameRow {
            details: info::Details { can_query: true, ..Default::default() },
            starting_epoch: "Stone Age".into(),
            map_type: "Highlands".into(),
            id: 201,
            name: "Prehistoric 2v2".into(),
            host: "Caesar".into(),
            players: 2,
            max_players: 4,
            skill_level: 2,
            status: GameStatus::Open,
            ping_ms: Some(34),
            join_allowed: true,
            has_password: false,
        },
        WonGameRow {
            details: info::Details { can_query: true, ..Default::default() },
            starting_epoch: "Stone Age".into(),
            map_type: "Highlands".into(),
            id: 202,
            name: "Clan Cup Finals".into(),
            host: "Alexander".into(),
            players: 4,
            max_players: 4,
            skill_level: 4,
            status: GameStatus::Full,
            ping_ms: Some(48),
            join_allowed: true,
            has_password: true,
        },
        WonGameRow {
            details: info::Details { can_query: true, ..Default::default() },
            starting_epoch: "Stone Age".into(),
            map_type: "Highlands".into(),
            id: 203,
            name: "Nano Age FFA".into(),
            host: "Napoleon".into(),
            players: 3,
            max_players: 6,
            skill_level: 3,
            status: GameStatus::InProgress,
            ping_ms: Some(62),
            join_allowed: true,
            has_password: false,
        },
    ]
}

fn sample_players() -> Vec<WonPlayerRow> {
    vec![
        WonPlayerRow {
            options: Default::default(),
            id: 1,
            name: "Caesar".into(),
            is_friend: false,
            is_muted: false,
            is_ignored: false,
            is_moderator: true,
            is_local: true,
        },
        WonPlayerRow {
            options: Default::default(),
            id: 2,
            name: "Hannibal".into(),
            is_friend: true,
            is_muted: false,
            is_ignored: false,
            is_moderator: false,
            is_local: false,
        },
        WonPlayerRow {
            options: Default::default(),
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
        key: RestrictionKey { revision: 7, user_id: 842, muted: true, server_wide: false },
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
        staging_tab: None,
        texts: english(),
        login_names: Default::default(),
        login_help: "Login screen help\n\nChoose an online play mode.".into(),
        documents: Default::default(),
        quick_play_selected: false,
        settings: Default::default(),
        active_tab: RootTab::Internet,
        sub_view: WonSubView::Login,
        host_sub_view: None,
        routing_prompt: None,
        init_warning: None,
        connection_status: ConnectionStatus::Connected,
        motd: "Welcome to Empire Earth Online (WON.net)!".into(),
        server_news: "Season 4 Ladder is live. Report bugs on the community tracker.".into(),
        username: "Caesar".into(),
        is_logged_in: false,
        is_moderator: false,
        tou_text: "1. Respect all players.".into(),
        credits: vec![ee_won_lobby::lanview::CreditLine { text: "Stainless Steel Studios".into(), color: 0 }],
        rooms: sample_rooms(),
        current_room: Some(sample_rooms()[0].id),
        selected_room: Some(0),
        games: sample_games(),
        pending_pings: 0,
        selected_game: Some(0),
        game_filter: GameFilter::All,
        server_list: Default::default(),
        players: sample_players(),
        selected_player: Some(1),
        friends: Vec::new(),
        bad_users: sample_bad_users(),
        chat: sample_chat(),
        reply_target: None,
        chat_filter: None,
    }
}

fn receive_terms(s: &mut WonRootScreen) {
    let mut snapshot = s.snapshot.clone();
    snapshot.host_sub_view = Some(WonSubView::TermsOfUse);
    s.refresh_snapshot(snapshot);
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
        credits: Vec::new(),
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
    assert_eq!(snap.texts, english());
    // what the lobby has not: nothing invented in its place
    assert!(snap.tou_text.is_empty());
    assert!(snap.credits.is_empty());

    host.is_logged_in = true;
    host.is_moderator = true;
    host.connection_status = ConnectionStatus::Authenticated;
    let logged_in = WonInternetSnapshot::read(&mut host);
    assert_eq!(logged_in.sub_view, WonSubView::InternetLobby);
    assert!(logged_in.is_moderator);
}

#[test]
fn saved_names_select_without_submitting_and_outside_click_only_dismisses() {
    let mut snapshot = sample_login_snapshot();
    snapshot.login_names = LoginNames { names: vec!["Anna".into(), "Bob".into(), "Charlie".into()], selected: Some(1) };
    let mut s = WonRootScreen::new(Assets::synthetic(), snapshot.clone());
    assert_eq!(s.login_form().username, "Bob");
    s.update(Message::LoginPasswordChanged("draft".into()));
    s.update(Message::ToggleRememberPassword);
    assert_eq!(click_key(&s, SIZE_1024, "won_login_names"), [Message::OpenLoginNames(NameField::Login)]);
    s.update(Message::OpenLoginNames(NameField::Login));
    assert_eq!(click_key(&s, SIZE_1024, "won_bottom_back"), [Message::DismissLoginNames]);
    s.update(Message::DismissLoginNames);
    assert_eq!(s.login_form().password, "draft");
    assert!(s.login_form().remember_password);

    s.update(Message::OpenLoginNames(NameField::Login));
    s.refresh_snapshot(snapshot.clone());
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("Login names", |size| s.view(size));
    let choose = Message::ChooseLoginName(NameField::Login, "Anna".into());
    assert_eq!(click_key(&s, SIZE_800, "won_login_name_0"), std::slice::from_ref(&choose));
    assert!(s.update(choose).is_empty());
    assert!(s.login_names_open.is_none());
    s.refresh_snapshot(snapshot.clone());
    assert_eq!(s.login_form(), &LoginForm { username: "Anna".into(), ..Default::default() });

    s.update(Message::OpenLoginNames(NameField::Login));
    snapshot.login_names.names.pop();
    s.refresh_snapshot(snapshot);
    s.update(Message::ChooseLoginName(NameField::Login, "Charlie".into()));
    assert_eq!(s.login_form().username, "Anna");
    s.update(Message::OpenLoginNames(NameField::Login));
    receive_terms(&mut s);
    s.update(Message::ChooseLoginName(NameField::Login, "Bob".into()));
    assert!(s.login_names_open.is_none());
    assert_eq!(s.login_form().username, "Anna");

    s.set_snapshot(sample_login_snapshot());
    s.update(Message::OpenLoginNames(NameField::Login));
    assert!(s.login_names_open.is_none());
}

#[test]
fn password_help_name_picker_keeps_the_login_draft_and_never_submits() {
    let mut snapshot = sample_login_snapshot();
    snapshot.login_names.names = vec!["Anna".into(), "Bob".into()];
    let mut s = WonRootScreen::new(Assets::synthetic(), snapshot);
    let draft = s.login_form().clone();
    s.update(Message::OpenAccountHelp(AccountHelp::Password));
    let open = Message::OpenLoginNames(NameField::Recovery);
    assert_eq!(click_key(&s, SIZE_1024, "won_recovery_names"), std::slice::from_ref(&open));
    assert!(s.update(open.clone()).is_empty());
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("Recovery names", |size| s.view(size));
    let choose = Message::ChooseLoginName(NameField::Recovery, "Bob".into());
    assert_eq!(click_key(&s, SIZE_1024, "won_login_name_1"), std::slice::from_ref(&choose));
    assert!(s.update(choose.clone()).is_empty());
    assert_eq!(s.help_input, "Bob");
    assert_eq!(s.login_form(), &draft);
    s.update(Message::OpenAccountHelp(AccountHelp::Username));
    s.update(open);
    assert!(s.login_names_open.is_none());
    s.update(choose);
    assert!(s.help_input.is_empty());
}

#[test]
fn create_account_hints_and_submit_agree_on_partial_input() {
    let mut form = CreateAccountForm {
        username: "A B".into(),
        password: "éé".into(),
        confirm_password: "éé".into(),
        email: "user.example@host".into(),
        ..Default::default()
    };
    assert_eq!(form.username_error(), Some(FormError::UsernameCharacters));
    assert_eq!(validate_create_account(&form), Err(FormError::UsernameCharacters));
    form.username = "Anna".into();
    assert!(!form.valid_password_length());
    assert_eq!(validate_create_account(&form), Err(FormError::PasswordLength));
    form.password = "draft".into();
    form.confirm_password = form.password.clone();
    assert!(!form.valid_email());
    assert_eq!(validate_create_account(&form), Err(FormError::Email));
    assert_eq!(form.displayed_error(), None);
}

#[test]
fn login_and_create_account_validation_and_tou_gating() {
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());

    // Invalid login: short username / short password
    s.update(Message::LoginUsernameChanged("a".into()));
    s.update(Message::LoginPasswordChanged("123".into()));
    assert!(s.update(Message::SubmitLogin).is_empty());
    assert_eq!(s.login_form().error, Some(FormError::UsernameLength));
    s.update(Message::LoginUsernameChanged("ab".into()));
    assert!(s.update(Message::SubmitLogin).is_empty());
    assert_eq!(s.login_form().error, Some(FormError::PasswordLength));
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
    assert_eq!(s.sub_view(), WonSubView::Login);
    assert!(!s.snapshot().is_logged_in);
    s.set_snapshot(sample_lobby_snapshot(false));
    assert!(s.snapshot().is_logged_in);

    // Logout returns to Login
    assert_eq!(s.update(Message::Logout), vec![WonInternetAction::Logout]);
    assert_eq!(s.sub_view(), WonSubView::Login);

    // Create Account validation + birthdate + newsletter + TOU gating
    let login_before_creation = s.login_form().clone();
    s.update(Message::OpenCreateAccount);
    assert_eq!(s.sub_view(), WonSubView::CreateAccount);
    s.update(Message::CreateUsernameChanged("Augustus".into()));
    s.update(Message::CreatePasswordChanged("pass1234".into()));
    s.update(Message::CreateConfirmPasswordChanged("mismatch".into()));
    s.update(Message::CreateEmailChanged("augustus@rome.example".into()));
    s.update(Message::CreateBirthMonthChanged("09".into()));
    s.update(Message::CreateBirthDayChanged("23".into()));
    s.update(Message::CreateBirthYearChanged("1985".into()));
    s.update(Message::ToggleNewsletter);
    assert_eq!(s.create_account_form().birth_month, "09");
    assert_eq!(s.create_account_form().birth_day, "23");
    assert_eq!(s.create_account_form().birth_year, "1985");
    assert!(s.create_account_form().newsletter);
    assert!(s.update(Message::SubmitCreateAccount).is_empty());
    assert_eq!(s.create_account_form().error, Some(FormError::PasswordMismatch));

    s.update(Message::CreateConfirmPasswordChanged("pass1234".into()));
    s.update(Message::CreateBirthDayChanged("32".into()));
    assert_eq!(s.create_account_form().displayed_error(), Some(FormError::Birthdate));
    assert!(s.update(Message::SubmitCreateAccount).is_empty());
    assert_eq!(s.create_account_form().error, Some(FormError::Birthdate));
    s.update(Message::CreateBirthDayChanged("23".into()));
    assert_eq!(s.create_account_form().displayed_error(), None);
    // AccountLogic handles the submitted draft, asking for terms before continuing.
    assert_eq!(
        s.update(Message::SubmitCreateAccount),
        vec![WonInternetAction::CreateAccount {
            username: "Augustus".into(),
            password: "pass1234".into(),
            email: "augustus@rome.example".into(),
            month: 9,
            day: 23,
            year: 1985,
            newsletter: true,
        }]
    );
    assert_eq!(s.login_form(), &login_before_creation);
    receive_terms(&mut s);
    assert_eq!(s.sub_view(), WonSubView::TermsOfUse);
    assert!(s.update(Message::AcceptTou).is_empty());
    assert_eq!(s.update(Message::DeclineTou), vec![WonInternetAction::DeclineTou]);
    assert_eq!(s.sub_view(), WonSubView::CreateAccount);
    assert!(!s.create_account_form().tou_accepted);
    assert!(matches!(s.update(Message::SubmitCreateAccount).as_slice(), [Action::CreateAccount { .. }]));
    receive_terms(&mut s);
    s.update(Message::ToggleTouAgreeCheck);
    assert_eq!(s.update(Message::AcceptTou), vec![WonInternetAction::AcceptTou]);
    assert!(s.create_account_form().tou_accepted);
    assert!(s.update(Message::AcceptTou).is_empty());
    assert_eq!(s.sub_view(), WonSubView::CreateAccount);
    assert!(!s.snapshot().is_logged_in);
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
    assert_eq!(check_name_and_password("   ", false, ""), Err(FormError::NameRequired));
    assert_eq!(check_name_and_password("Private", true, ""), Err(FormError::PasswordRequired));
    assert!(check_name_and_password("Private", true, "pw").is_ok());

    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
    assert_eq!(
        s.update(Message::SelectRoom(s.snapshot.rooms[1].id, s.snapshot.rooms[1].name.clone())),
        vec![WonInternetAction::JoinRoom {
            room_id: ee_won_lobby::lanview::RoomId { group: Some(2), ..Default::default() },
            room_name: "Clan Wars".into()
        }]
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
    assert_eq!(s.snapshot().rooms.len(), 3);
    assert_eq!(s.snapshot().selected_room, Some(1));
}

#[test]
fn game_menu_requests_details_for_the_same_room_after_sorting() {
    use info::{Event, Request, Target};
    let target = Target { server: Server::Internet(201), name: "Prehistoric 2v2".into() };
    for size in [SIZE_1024, SIZE_800] {
        let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
        s.update(Message::ServerList(server_list::Edit::Sort(Column::Name)));
        s.update(Message::GameInfo(Event(target.clone(), Choice::Menu)));
        let messages = click_key(&s, size, "won_game_menu_query");
        assert_eq!(messages, [Message::GameInfo(Event(target.clone(), Choice::Request(Request::Query)))]);
        assert_eq!(s.update(messages[0].clone()), [Action::Inspect(target.clone(), Request::Query)]);
        assert!(s.update(messages[0].clone()).is_empty());
        let mut next = sample_lobby_snapshot(false);
        next.rooms.clear();
        next.games[0].details.show = true;
        next.games[0].details.querying = true;
        s.set_snapshot(next);
        let mut ui = simulator_at(&s, size);
        ui.find("Querying").expect("outstanding details request");
        drop(ui);
        assert_eq!(
            click_key(&s, size, "won_game_info"),
            [Message::GameInfo(Event(target.clone(), Choice::Request(Request::Hide)))]
        );
    }
}

#[test]
fn browser_preset_actions_target_the_current_filter_after_refresh() {
    use ee_won_lobby::server_filter::{Field, PresetChange};
    use server_list::Edit::{Filter, Preset};
    let mut data = sample_lobby_snapshot(false);
    data.rooms.clear();
    let mut screen = WonRootScreen::new(Assets::synthetic(), data.clone());
    let value = "island".to_string();
    screen.update(Message::ServerList(Filter(Column::MapType, value.clone())));
    screen.refresh_snapshot(data);
    let old = Message::ServerList(Preset(Column::MapType, "forest".into(), true));
    assert!(screen.update(old).is_empty());
    for remove in [false, true] {
        let save = Message::ServerList(Preset(Column::MapType, value.clone(), remove));
        assert_eq!(
            screen.update(save),
            [WonInternetAction::Preset(PresetChange { field: Field::MapType, value: value.clone(), remove })]
        );
    }
}

#[test]
fn server_columns_keep_network_ids_and_use_ping_quality_and_localized_filters() {
    use server_list::Edit::{Filter, Sort};
    use Column::*;
    let mut data = sample_lobby_snapshot(false);
    data.rooms.clear();
    data.games[1].ping_ms = Some(211);
    data.games[2].ping_ms = None;
    data.games[0].max_players = 0;
    data.games[0].map_type = "Islands".into();
    let mut s = WonRootScreen::new(Assets::synthetic(), data.clone());
    let ids =
        |s: &WonRootScreen| s.snapshot().filtered_games().into_iter().map(|(i, game)| (i, game.id)).collect::<Vec<_>>();
    for size in [SIZE_1024, SIZE_800] {
        assert_eq!(click_key(&s, size, "won_sort_ping"), [Message::ServerList(Sort(Ping))]);
    }
    s.update(Message::ServerList(Sort(Ping)));
    assert_eq!(ids(&s), [(0, 201), (1, 202), (2, 203)]);
    s.update(Message::ServerList(Sort(Name)));
    assert_eq!(ids(&s), [(1, 202), (2, 203), (0, 201)]);
    s.update(Message::ServerList(Filter(Ping, ">=7 <10".into())));
    assert_eq!(ids(&s), [(1, 202)]);
    assert!(s.snapshot.selected_game.is_none());
    s.update(Message::ServerList(Filter(Ping, String::new())));
    s.update(Message::ServerList(Filter(Players, "Full".into())));
    assert_eq!(ids(&s), [(1, 202)]);
    s.update(Message::ServerList(Filter(Players, "NotFull Full".into())));
    assert!(ids(&s).is_empty());
    s.update(Message::ServerList(Filter(Players, "Open".into())));
    s.update(Message::ServerList(Filter(MapType, "island".into())));
    s.update(Message::ServerList(Filter(Epoch, "stone".into())));
    assert_eq!(ids(&s), [(0, 201)]);
    s.update(Message::SelectGame(0));
    data.games.reverse();
    s.refresh_snapshot(data);
    assert_eq!(ids(&s), [(2, 201)]);
    assert_eq!(
        s.update(Message::JoinSelectedGame),
        [WonInternetAction::JoinGame { game_id: 201, game_name: "Prehistoric 2v2".into() }]
    );
}

#[test]
fn game_list_filtering_and_join_gating() {
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
    assert_eq!(s.snapshot().filtered_games().len(), 3);
    let mut refreshed = s.snapshot().clone();
    s.snapshot.selected_game = refreshed.games.iter().position(|g| g.status == GameStatus::InProgress);
    assert!(s.snapshot.selected_game.is_some());
    refreshed.settings.common.show_games_in_progress = false;
    s.refresh_snapshot(refreshed.clone());
    assert_eq!(s.snapshot().filtered_games().len(), 2);
    assert_eq!(s.snapshot.selected_game, None);
    refreshed.settings.common.show_games_in_progress = true;
    s.refresh_snapshot(refreshed);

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
fn whisper_preserves_the_full_selected_name_and_rejects_incomplete_commands() {
    let mut snapshot = sample_lobby_snapshot(false);
    snapshot.players[1].name = r#"Jules "Le Grand""#.into();
    snapshot.texts.whisper_commands = "dire, d".into();
    let mut s = WonRootScreen::new(Assets::synthetic(), snapshot);
    s.update(Message::SelectPlayer((&s.snapshot.players[1]).into()));
    s.update(Message::PrepareWhisperSelected);
    assert_eq!(s.chat_input(), r#"/dire "Jules ""Le Grand""" "#);
    s.update(Message::ChatInputChanged(format!("{}hello", s.chat_input())));
    assert_eq!(
        s.update(Message::SendChat),
        [WonInternetAction::SendWhisper { target: s.snapshot.players[1].whisper_target(), text: "hello".into() }]
    );
    for line in ["/d", "/dire name", r#"/D "Jules César"hi"#, r#"/d "Jules César hi"#, r#"/d "" hi"#] {
        s.update(Message::ChatInputChanged(line.into()));
        assert!(s.update(Message::SendChat).is_empty());
        assert_eq!(s.chat_input(), line);
    }
    assert_eq!(
        parse_chat_input(r#"/W "Jules César"   salut"#, ""),
        Some(ParsedChat::Whisper { target: "Jules César".into(), text: "salut".into() })
    );
}

#[test]
fn selected_and_recalled_whispers_never_follow_a_reused_player_name() {
    let mut snapshot = sample_lobby_snapshot(false);
    let mut screen = WonRootScreen::new(Assets::synthetic(), snapshot.clone());
    screen.update(Message::SelectPlayer((&snapshot.players[1]).into()));
    screen.update(Message::PrepareWhisperSelected);
    let line = "/w Hannibal hello";
    screen.update(Message::ChatInputChanged(line.into()));
    snapshot.players[1].options.user_id += 1;
    screen.refresh_snapshot(snapshot.clone());
    let count = screen.snapshot.chat.len();
    assert!(screen.update(Message::SendChat).is_empty());
    assert_eq!(screen.chat_input(), line);
    assert_eq!(screen.snapshot.chat.len(), count);
    snapshot.players[1].options.user_id -= 1;
    screen.refresh_snapshot(snapshot.clone());
    assert!(matches!(screen.update(Message::SendChat).as_slice(), [Action::SendWhisper { .. }]));
    screen.update(Message::RecallChat(Recall::Older));
    snapshot.players[1].id += 10;
    screen.refresh_snapshot(snapshot.clone());
    assert!(screen.update(Message::SendChat).is_empty());
    snapshot.players.remove(1);
    screen.refresh_snapshot(snapshot);
    assert!(screen.update(Message::SendChat).is_empty());
    assert_eq!(screen.chat_input(), line);
}

#[test]
fn multi_channel_chat_and_whisper_routing() {
    let whisper = english().whisper_commands;
    assert_eq!(whisper_commands(&whisper).collect::<Vec<_>>(), ["w", "whisper", "t", "tell"]);
    assert_eq!(parse_chat_input("   ", &whisper), None);
    assert_eq!(parse_chat_input("hello all", &whisper), Some(ParsedChat::Room("hello all".into())));
    assert_eq!(parse_chat_input("/x Hannibal hi", &whisper), Some(ParsedChat::Room("/x Hannibal hi".into())));
    assert_eq!(
        parse_chat_input("/tell Hannibal hi", &whisper),
        Some(ParsedChat::Whisper { target: "Hannibal".into(), text: "hi".into() })
    );
    assert_eq!(
        parse_chat_input("/w Hannibal gl hf!", &whisper),
        Some(ParsedChat::Whisper { target: "Hannibal".into(), text: "gl hf!".into() })
    );
    assert_eq!(
        parse_chat_input("/whisper Scipio ready?", &whisper),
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
    s.update(Message::SelectPlayer((&s.snapshot.players[1]).into()));
    s.update(Message::PrepareWhisperSelected);
    assert_eq!(s.chat_input(), "/w Hannibal ");
    s.update(Message::ChatInputChanged("/w Hannibal see you in room 2".into()));
    assert_eq!(
        s.update(Message::SendChat),
        vec![WonInternetAction::SendWhisper {
            target: s.snapshot.players[1].whisper_target(),
            text: "see you in room 2".into()
        }]
    );
    assert_eq!(s.snapshot().chat.last().unwrap().channel, ChatChannel::Whisper);
}

#[test]
fn player_actions_admin_moderation_and_bad_user_list() {
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(true));

    let target = users::Target::from(&s.snapshot.players[2]);
    // Select Troublemaker (idx 2)
    s.update(Message::SelectPlayer((&s.snapshot.players[2]).into()));
    assert_eq!(s.update(Message::AddSelectedFriend), vec![WonInternetAction::AddFriend(target.clone())]);
    assert!(s.snapshot().players[2].is_friend);

    assert_eq!(
        s.update(Message::ToggleIgnoreSelected),
        vec![WonInternetAction::ToggleIgnore { target: target.clone(), ignored: true }]
    );
    assert!(s.snapshot().players[2].is_ignored);

    // Moderator opens Admin Action modal and bans Troublemaker
    s.update(Message::OpenAdminActionModal);
    assert!(matches!(s.lobby_modal(), LobbyModal::AdminAction { target: users::Target { id: 3, .. } }));
    s.update(Message::SelectAdminActionKind(AdminActionKind::Ban));
    s.update(Message::AdminDurationChanged("60".into()));
    s.update(Message::AdminCommentChanged("Repeated flooding".into()));
    assert_eq!(
        s.update(Message::ConfirmAdminAction),
        vec![WonInternetAction::AdminAction {
            kind: AdminActionKind::Ban,
            target,
            duration_mins: 60,
            comment: "Repeated flooding".into(),
        }]
    );
    assert_eq!(s.snapshot().players.len(), 3);
    assert_eq!(s.snapshot().bad_users, sample_bad_users());
    let key = s.snapshot().bad_users[0].key;
    assert!(s.update(Message::RemoveBadUser(key)).is_empty());
    assert_eq!(s.update(Message::OpenBadUserList), vec![WonInternetAction::RefreshBadUsers]);
    assert_eq!(*s.lobby_modal(), LobbyModal::BadUserList);
    for stale in [
        RestrictionKey { server_wide: true, ..key },
        RestrictionKey { muted: false, ..key },
        RestrictionKey { revision: 6, ..key },
    ] {
        assert!(s.update(Message::RemoveBadUser(stale)).is_empty());
    }
    assert_eq!(s.update(Message::RemoveBadUser(key)), vec![WonInternetAction::RemoveBadUser(key)]);
    s.refresh_snapshot(sample_lobby_snapshot(false));
    assert!(s.update(Message::RemoveBadUser(key)).is_empty());
    assert!(s.update(Message::OpenBadUserList).is_empty());
}

#[test]
fn the_english_texts_all_resolve() {
    let t = english();
    let mut all = vec![
        &t.lobby,
        &t.lan,
        &t.direct_connect,
        &t.options,
        &t.credits,
        &t.back,
        &t.status,
        &t.disconnected,
        &t.connecting,
        &t.connected,
        &t.login,
        &t.username,
        &t.password,
        &t.remember_password,
        &t.create_new_user,
        &t.other_multiplayer,
        &t.announcements,
        &t.news,
        &t.create_title,
        &t.reenter_password,
        &t.email,
        &t.birthdate,
        &t.birth_month,
        &t.birth_day,
        &t.birth_year,
        &t.newsletter,
        &t.create,
        &t.username_desc,
        &t.password_desc,
        &t.confirm_password_desc,
        &t.email_desc,
        &t.tou_title,
        &t.tou_agree,
        &t.tou_check,
        &t.accept,
        &t.reject,
        &t.credits_title,
        &t.close,
        &t.logout,
        &t.default_name,
        &t.rooms_title,
        &t.change_room,
        &t.create_room,
        &t.create_room_title,
        &t.room_name,
        &t.password_protect,
        &t.list_summary,
        &t.no_filter,
        &t.open_filter,
        &t.game_name,
        &t.players,
        &t.skill,
        &t.status_title,
        &t.ping,
        &t.status_open,
        &t.status_in_progress,
        &t.status_full,
        &t.join_game,
        &t.host_game,
        &t.refresh,
        &t.users,
        &t.friends,
        &t.whisper,
        &t.ignore,
        &t.unignore,
        &t.add_friend,
        &t.moderator,
        &t.whisper_commands,
        &t.lobby_chat,
        &t.send,
        &t.normal_chat,
        &t.you_whisper,
        &t.whispers_to_you,
        &t.warn,
        &t.mute,
        &t.unmute,
        &t.kick,
        &t.ban,
        &t.duration,
        &t.minutes,
        &t.explanation,
        &t.ok,
        &t.cancel,
        &t.remove,
        &t.bad_users_title,
        &t.x_minutes,
        &t.require_name,
        &t.invalid_password,
        &t.invalid_user_name,
    ];
    all.extend(t.skill_levels.iter());
    for text in all {
        assert!(!text.is_empty() && !text.contains("Ctrl.") && !text.contains("Global."), "missing: {text}");
    }
    // a text the lobby has not shows its id
    let none = Texts::read(|_, _| None);
    assert_eq!(none.login, "LobbyGlobal.Login");
    assert_eq!(none.tab(RootTab::Lan), "LobbyGlobal.Lan");
}

#[test]
fn the_texts_name_states_levels_and_errors() {
    let t = english();
    assert_eq!(t.tab(RootTab::Internet), "Lobby");
    assert_eq!(t.tab(RootTab::DirectConnect), "Direct Connect");
    assert_eq!(t.connection(ConnectionStatus::Disconnected, ""), "-Disconnected-");
    assert_eq!(t.connection(ConnectionStatus::Authenticated, "Caesar"), "Username: Caesar");
    assert_eq!(t.connection(ConnectionStatus::Authenticated, ""), format!("Username: {}", t.default_name));
    assert_eq!(t.game_status(GameStatus::Full), "The game is full.");
    assert_eq!(t.skill_level(0), "");
    assert_eq!(t.skill_level(1), "Novice");
    assert_eq!(t.skill_level(4), "Expert");
    assert_eq!(t.skill_level(9), "");
    assert_eq!(t.admin_kind(AdminActionKind::Unmute), "UnMute");
    assert_eq!(t.channel(None), "Lobby Chat");
    assert_eq!(t.error(FormError::PasswordMismatch), "(Must match password)");
    assert_eq!(t.error(FormError::Birthdate), t.birthdate_desc);
    assert_eq!(t.error(FormError::NameRequired), "Require Name.");
}

#[test]
fn chat_lines_fill_the_lobby_templates() {
    let t = english();
    let line = |channel, recipient: Option<&str>| {
        t.chat_line(&WonChatEntry {
            timestamp: String::new(),
            sender: "Hannibal".into(),
            recipient: recipient.map(Into::into),
            text: "gl hf".into(),
            channel,
        })
    };
    assert_eq!(line(ChatChannel::Room, None), "Hannibal: gl hf");
    assert_eq!(line(ChatChannel::Emote, None), "Hannibal gl hf");
    assert_eq!(line(ChatChannel::Whisper, Some("Caesar")), "You whisper to Caesar: gl hf");
    assert_eq!(line(ChatChannel::Whisper, None), "Hannibal whispers to you: gl hf");
    assert_eq!(line(ChatChannel::System, None), "gl hf");
    // the `<<` escape is a `<`
    assert_eq!(fill_marks("<c5>/r [<<msg>]: <s1>", "a", "b", "x"), "/r [<msg>]: x");
}

#[test]
fn badges_are_the_lobby_words_in_brackets() {
    let t = english();
    let p = &sample_players()[2];
    assert_eq!(p.badges(&t), format!("[{}]", t.mute));
    let all = WonPlayerRow { is_moderator: true, is_friend: true, is_ignored: true, ..p.clone() };
    assert_eq!(all.badges(&t), format!("[{}] [{}] [{}] [{}]", t.moderator, t.friends, t.mute, t.ignore));
    assert_eq!(sample_players()[1].badges(&t), "[Friends]");
}

#[test]
fn the_screen_source_has_no_literal_user_facing_text() {
    // every string literal outside the tests is a probe key, a mark without words, a format of values, or a text's
    // id in a lookup
    let source = include_str!("won_internet.rs");
    let code = &source[..source.find("#[cfg(test)]\n#[path").expect("the tests' module")];
    for (n, line) in code
        .lines()
        .chain(include_str!("won_internet/quick_play.rs").lines())
        .chain(include_str!("won_internet/usernames.rs").lines())
        .chain(include_str!("won_internet/documents.rs").lines())
        .chain(include_str!("won/browser.rs").lines())
        .enumerate()
    {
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

// ---- Level 2: Interaction & Probes

#[test]
fn root_and_login_interaction_and_probes() {
    theme::load_test_fonts();
    let t = english();
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(t.announcements.as_str()).expect("announcements header");
    ui.find(t.username.as_str()).expect("username label");
    ui.find(t.connected.as_str()).expect("connection state");
    ui.click(t.other_multiplayer.as_str()).expect("Other Multiplayer button");
    ui.click(t.remember_password.as_str()).expect("Remember toggle");
    ui.click(t.create_new_user.as_str()).expect("Create New User button");
    ui.click(t.help.as_str()).expect("Help button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            Message::SelectRootTab(RootTab::Lan),
            Message::ToggleRememberPassword,
            Message::OpenCreateAccount,
            Message::OpenLoginHelp,
        ]
    );
    // "Login" (the panel's title and its button) and "Announcements" repeat: by probe key
    // Login button is disabled until both username and password are entered (matching LoginCtrl.cfg)
    assert_eq!(click_key(&s, SIZE_1024, "won_login_submit"), vec![]);
    s.update(Message::LoginPasswordChanged("secret".into()));
    assert_eq!(click_key(&s, SIZE_1024, "won_login_submit"), vec![Message::SubmitLogin]);
    assert_eq!(click_key(&s, SIZE_1024, "won_login_overview"), vec![Message::OpenRootOverview]);
    assert_eq!(click_key(&s, SIZE_1024, "won_bottom_back"), vec![Message::BackToMainMenu]);

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let keys: Vec<&str> =
        ee_iced::probe::probe(s.view::<Cpu>(SIZE_1024), SIZE_1024, &mut renderer).into_iter().map(|p| p.key).collect();
    for expected in [
        "won_login_username",
        "won_login_password",
        "won_login_remember",
        "won_login_submit",
        "won_login_create",
        "won_login_lost_password",
        "won_login_help",
        "won_login_lost_username",
        "won_login_overview",
        "won_tab_lan",
        "won_bottom_back",
    ] {
        assert!(keys.contains(&expected), "missing probe key {expected} in {keys:?}");
    }

    // Disconnected login screen renders the classic InitFailedCtrl panel + Retry button.
    let mut init_failed_snap = sample_login_snapshot();
    init_failed_snap.connection_status = ConnectionStatus::Disconnected;
    let init_failed = WonRootScreen::new(Assets::synthetic(), init_failed_snap);
    let mut ui = simulator_at(&init_failed, SIZE_1024);
    ui.find(t.init_failed_title.as_str()).expect("Init Failed title");
    ui.find(t.init_failed_status.as_str()).expect("Init Failed status");
    assert_eq!(click_key(&init_failed, SIZE_1024, "won_login_retry"), vec![Message::RetryInit]);
}

#[test]
fn init_failed_state_and_retry_init_dispatch() {
    theme::load_test_fonts();
    let t = english();
    let mut host = FakeWonInternetHost {
        connection_status: ConnectionStatus::Disconnected,
        motd: String::new(),
        server_news: String::new(),
        username: "Caesar".into(),
        is_logged_in: false,
        is_moderator: false,
        tou_text: String::new(),
        credits: Vec::new(),
        rooms: Vec::new(),
        games: Vec::new(),
        players: Vec::new(),
        bad_users: Vec::new(),
        chat: Vec::new(),
    };
    let snap = WonInternetSnapshot::read(&mut host);
    assert_eq!(snap.sub_view, WonSubView::Login);
    assert_eq!(snap.connection_status, ConnectionStatus::Disconnected);

    let mut s = WonRootScreen::new(Assets::synthetic(), snap);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(t.init_failed_title.as_str()).expect("Init Failed title");
    // InitFailedCtrl's DescLabel wraps (its lines centred, 30 narrower than the panel): each line a text
    let default = LobbyFonts::for_language("en").get(LobbyFontId::Default);
    let desc = crate::iced_ui::won::fonts::lobby_paragraph(
        &FontCache::default(),
        default,
        1.0,
        &t.init_failed_desc,
        Color::WHITE,
        345.0 - 30.0,
        true,
    )
    .expect("the faces");
    assert!(desc.lines().len() > 1, "the description wraps: {:?}", desc.lines());
    for line in desc.lines() {
        ui.find(line.as_str()).expect("an Init Failed description line");
    }
    ui.find(t.init_failed_status.as_str()).expect("Init Failed status");
    drop(ui);
    assert_eq!(click_key(&s, SIZE_1024, "won_login_retry"), vec![Message::RetryInit]);

    // Clicking Retry transitions to Connecting and dispatches RetryInit to re-init the lobby.
    assert_eq!(s.update(Message::RetryInit), vec![WonInternetAction::RetryInit]);
    assert_eq!(s.snapshot().connection_status, ConnectionStatus::Connecting);

    // Live refresh from lobby logic reflects recovery to Connected (LoginCtrl visible).
    host.connection_status = ConnectionStatus::Connected;
    s.refresh_snapshot(WonInternetSnapshot::read(&mut host));
    assert_eq!(s.snapshot().connection_status, ConnectionStatus::Connected);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(t.username.as_str()).expect("Login form visible after recovery");
}

#[test]
fn create_account_tou_and_credits_interaction() {
    theme::load_test_fonts();
    let t = english();
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());

    // Create Account view: authentic LoginScreen right panel (`CreateAccountCtrl.cfg`) with birthdate & newsletter
    s.update(Message::OpenCreateAccount);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(t.create_title.as_str()).expect("create account title");
    ui.find(t.reenter_password.as_str()).expect("re-enter label");
    ui.find(t.birthdate.as_str()).expect("birthdate label");
    ui.find(t.username_desc.as_str()).expect("username rule below label");
    // Create button is disabled while form fields are empty/invalid (matching CreateAccountCtrl::UpdateCreateButton)
    ui.click(t.create.as_str()).expect("Create button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![]);
    assert_eq!(click_key(&s, SIZE_1024, "won_create_newsletter"), vec![Message::ToggleNewsletter]);
    // Fill valid fields and verify Create button becomes clickable
    s.update(Message::CreateUsernameChanged("Augustus".into()));
    s.update(Message::CreatePasswordChanged("pass1234".into()));
    s.update(Message::CreateConfirmPasswordChanged("pass1234".into()));
    s.update(Message::CreateEmailChanged("augustus@rome.example".into()));
    s.update(Message::CreateBirthMonthChanged("09".into()));
    s.update(Message::CreateBirthDayChanged("23".into()));
    s.update(Message::CreateBirthYearChanged("1980".into()));
    assert_eq!(click_key(&s, SIZE_1024, "won_create_submit"), vec![Message::SubmitCreateAccount]);

    // a form error shows in the lobby's words
    s.update(Message::CreateUsernameChanged(String::new()));
    s.update(Message::SubmitCreateAccount);
    simulator_at(&s, SIZE_1024).find(t.username_desc.as_str()).expect("the user name's rule as the error");

    // Terms of Use dialog: GenericDialog (`Dialog2.png`) with AgreeCheck, Accept, Reject, Close
    receive_terms(&mut s);
    s.update(Message::ToggleTouAgreeCheck);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find("1. Respect all players.").expect("the lobby's terms");
    ui.click(t.tou_check.as_str()).expect("Agree checkbox");
    ui.click(t.accept.as_str()).expect("Accept button");
    ui.click(t.reject.as_str()).expect("Reject button");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::ToggleTouAgreeCheck, Message::AcceptTou, Message::DeclineTou]
    );
    assert_eq!(click_key(&s, SIZE_1024, "won_tou_close"), vec![Message::DeclineTou]);

    // without terms from the lobby: its request to agree to them
    let mut bare = WonRootScreen::new(
        Assets::synthetic(),
        WonInternetSnapshot { tou_text: String::new(), ..sample_login_snapshot() },
    );
    receive_terms(&mut bare);
    let mut ui = simulator_at(&bare, SIZE_1024);
    ui.find(t.tou_agree.as_str()).expect("the request to agree");

    // Credits dialog: GenericDialog (`Dialog2.png`) with Close button and close X
    s.update(Message::DeclineTou);
    s.snapshot.credits.extend([
        ee_won_lobby::lanview::CreditLine { text: String::new(), color: 0x80 },
        ee_won_lobby::lanview::CreditLine { text: "Sierra Management".into(), color: 0x80 },
        ee_won_lobby::lanview::CreditLine { text: "Rich Robinson".into(), color: 0x800000 },
    ]);
    s.update(Message::OpenCredits);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(t.credits_title.as_str()).expect("Credits title");
    ui.find("Stainless Steel Studios").expect("Credits body");
    ui.find("Sierra Management").expect("Credits heading after blank row");
    ui.find("Rich Robinson").expect("Credits name");
    ui.click(t.close.as_str()).expect("Close button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::CloseCredits]);
    assert_eq!(click_key(&s, SIZE_1024, "won_credits_close_x"), vec![Message::CloseCredits]);

    // Root overview (`won_root_chrome_tabs`): top tabs, status line, Login & Back buttons
    s.update(Message::CloseCredits);
    s.update(Message::SelectRootTab(RootTab::Lan));
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(format!("{}: {}", t.status, t.connected).as_str()).expect("the connection line");
    ui.click(t.login.as_str()).expect("Login button");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::EnterInternetMode]);
    assert_eq!(click_key(&s, SIZE_1024, "won_tab_direct"), vec![Message::SelectRootTab(RootTab::DirectConnect)]);
    assert_eq!(click_key(&s, SIZE_1024, "won_nav_options"), vec![Message::OpenOptions]);
    assert_eq!(click_key(&s, SIZE_1024, "won_nav_credits"), vec![Message::OpenCredits]);
    assert_eq!(click_key(&s, SIZE_1024, "won_bottom_back"), vec![Message::BackToMainMenu]);
}

#[test]
fn internet_lobby_and_modals_interaction_and_probes() {
    theme::load_test_fonts();
    let t = english();
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(true));

    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(t.rooms_title.as_str()).expect("rooms header");
    let expected_header = ee_won_lobby::lobbystrings::fill(
        &t.list_summary,
        &["3", t.no_filter.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(&t.no_filter)],
    );
    assert_eq!(expected_header, "Games: 3 (No Filter)");
    ui.find(expected_header.as_str()).expect("games header");
    ui.find("Prehistoric 2v2").expect("first game");
    ui.find("Hannibal: Hosting Prehistoric 2v2, join up!").expect("a room line");
    ui.find("You whisper to Caesar: Ready for our match?").expect("a whisper line");
    ui.find("Hannibal [Friends]").expect("a friend's mark");
    ui.click(t.create_room.as_str()).expect("Create Room button");
    ui.click(t.join_game.as_str()).expect("Join button");
    ui.click(t.host_game.as_str()).expect("Host Game button");
    ui.click(t.refresh.as_str()).expect("Refresh button");
    ui.click(t.add_friend.as_str()).expect("Add Friend button");
    ui.click(t.ignore.as_str()).expect("Ignore button");
    ui.click(t.bad_users_title.as_str()).expect("Bad Users button");
    ui.click(t.send.as_str()).expect("Send chat button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            Message::OpenCreateRoomModal,
            Message::JoinSelectedGame,
            Message::HostGame,
            Message::RefreshGames,
            Message::AddSelectedFriend,
            Message::ToggleIgnoreSelected,
            Message::OpenBadUserList,
            Message::SendChat,
        ]
    );
    // labels that repeat (the status "Open" and its filter, "Whisper" and its chat filter, "Options"): by key
    for (key, message) in [
        ("won_filter_open", Message::SetGameFilter(GameFilter::OpenOnly)),
        ("won_player_whisper", Message::PrepareWhisperSelected),
        ("won_player_admin", Message::OpenAdminActionModal),
        ("won_chat_whisper", Message::SetChatFilter(Some(ChatChannel::Whisper))),
        ("won_lobby_logout", Message::Logout),
    ] {
        assert_eq!(click_key(&s, SIZE_1024, key), vec![message], "{key}");
    }

    // Create Room modal interaction
    s.update(Message::OpenCreateRoomModal);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(t.create_room_title.as_str()).expect("create room modal");
    ui.click(t.password_protect.as_str()).expect("password toggle");
    ui.click(t.cancel.as_str()).expect("cancel create room");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::ToggleCreateRoomPassword, Message::CancelLobbyModal]
    );
    s.update(Message::ConfirmCreateRoom);
    simulator_at(&s, SIZE_1024).find(t.require_name.as_str()).expect("the name's error");

    // Admin Action modal interaction
    s.update(Message::CancelLobbyModal);
    s.update(Message::OpenAdminActionModal);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(format!("{}: Hannibal", t.warn).as_str()).expect("admin action modal");
    ui.find(format!("{} ({})", t.duration, t.minutes).as_str()).expect("duration label");
    ui.click(t.mute.as_str()).expect("Mute kind");
    ui.click(t.ok.as_str()).expect("OK admin action");
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::SelectAdminActionKind(AdminActionKind::Mute), Message::ConfirmAdminAction]
    );

    // Bad users: the kind and the time in the lobby's words
    s.update(Message::CancelLobbyModal);
    s.update(Message::OpenBadUserList);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(format!("Troublemaker ({}, 15 minutes) - Chat spam", t.mute).as_str()).expect("a bad user");
    ui.click(t.remove.as_str()).expect("remove restriction");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::RemoveBadUser(sample_bad_users()[0].key)]);
}

// ---- Level 3: Pixels (Deterministic CPU tiny-skia golden hashes at 800x600 & 1024x768)

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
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
    // The server list without a rooms sidebar uses the narrow skill icon column.
    // Keep a populated sample with real epoch and map labels and an active sort.
    let mut servers = sample_lobby_snapshot(true);
    servers.rooms.clear();
    servers.games[0].starting_epoch = "Prehistoric Age".into();
    servers.games[0].map_type = "Continental".into();
    servers.games[2].starting_epoch = "Nano Age".into();
    servers.games[2].map_type = "Mediterranean".into();
    let mut s = WonRootScreen::new(Assets::synthetic(), servers);
    s.update(Message::ServerList(server_list::Edit::Sort(Column::Name)));
    check(&mut simulator_at(&s, SIZE_800), "won_internet_servers_800x600");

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
    let root_1024 = {
        let mut snap = sample_login_snapshot();
        snap.sub_view = WonSubView::Root;
        let s = WonRootScreen::new(Assets::synthetic(), snap);
        let mut ui = simulator_at(&s, SIZE_1024);
        check(&mut ui, "won_internet_root_1024x768")
    };
    let create_1024 = {
        let mut snap = sample_login_snapshot();
        snap.sub_view = WonSubView::CreateAccount;
        let s = WonRootScreen::new(Assets::synthetic(), snap);
        let mut ui = simulator_at(&s, SIZE_1024);
        check(&mut ui, "won_internet_create_account_1024x768")
    };
    let tou_1024 = {
        let mut snap = sample_login_snapshot();
        snap.sub_view = WonSubView::TermsOfUse;
        let s = WonRootScreen::new(Assets::synthetic(), snap);
        let mut ui = simulator_at(&s, SIZE_1024);
        check(&mut ui, "won_internet_tou_1024x768")
    };
    let init_failed_1024 = {
        let mut snap = sample_login_snapshot();
        snap.connection_status = ConnectionStatus::Disconnected;
        let s = WonRootScreen::new(Assets::synthetic(), snap);
        let mut ui = simulator_at(&s, SIZE_1024);
        check(&mut ui, "won_internet_init_failed_1024x768")
    };
    let credits_1024 = {
        let mut snap = sample_login_snapshot();
        snap.sub_view = WonSubView::Credits;
        let s = WonRootScreen::new(Assets::synthetic(), snap);
        let mut ui = simulator_at(&s, SIZE_1024);
        check(&mut ui, "won_internet_credits_1024x768")
    };

    assert_ne!(login_800, login_1024);
    assert_ne!(lobby_800, lobby_1024);
    assert_ne!(login_1024, lobby_1024);
    assert_ne!(init_failed_1024, login_1024);
    assert_ne!(root_1024, lobby_1024);
    assert_ne!(create_1024, login_1024);
    assert_ne!(tou_1024, credits_1024);
}

#[test]
fn won_server_select_open_event_matches_toolkit_form_event_factory() {
    use crate::screens::factories::{control_event_for, form_event_for, EE_SCREENS_CPP_WNS_OPEN};
    use crate::screens::menus::{event_for_control, EE_SCREENS_MAIN_MULTI_PLAYER};
    assert_eq!(form_event_for(8), EE_SCREENS_CPP_WNS_OPEN);
    assert_eq!(event_for_control(30), EE_SCREENS_MAIN_MULTI_PLAYER);
    assert_eq!(control_event_for(30, false, false), EE_SCREENS_MAIN_MULTI_PLAYER);

    let mut s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());
    assert_eq!(s.update(Message::SelectRootTab(RootTab::Lan)), vec![WonInternetAction::SelectRootTab(RootTab::Lan)]);
    assert_eq!(s.update(Message::RefreshGames), vec![WonInternetAction::RefreshGames]);
    assert_eq!(s.update(Message::HostGame), vec![WonInternetAction::HostGame]);
    assert_eq!(s.update(Message::BackToMainMenu), vec![WonInternetAction::BackToMainMenu]);
    assert_eq!(s.update(Message::Logout), vec![WonInternetAction::Logout]);
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("won_internet_login", |size| s.view::<Cpu>(size));
    let root = WonRootScreen::new(
        Assets::synthetic(),
        WonInternetSnapshot { sub_view: WonSubView::Root, ..sample_login_snapshot() },
    );
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("won_internet_root", |size| root.view::<Cpu>(size));
    let create = WonRootScreen::new(
        Assets::synthetic(),
        WonInternetSnapshot { sub_view: WonSubView::CreateAccount, ..sample_login_snapshot() },
    );
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("won_internet_create_account", |size| {
        create.view::<Cpu>(size)
    });
    let tou = WonRootScreen::new(
        Assets::synthetic(),
        WonInternetSnapshot { sub_view: WonSubView::TermsOfUse, ..sample_login_snapshot() },
    );
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("won_internet_tou", |size| tou.view::<Cpu>(size));
    let credits = WonRootScreen::new(
        Assets::synthetic(),
        WonInternetSnapshot { sub_view: WonSubView::Credits, ..sample_login_snapshot() },
    );
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("won_internet_credits", |size| {
        credits.view::<Cpu>(size)
    });
    let lobby = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(true));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("won_internet_lobby", |size| {
        lobby.view::<Cpu>(size)
    });
}

#[test]
fn lobby_refresh_tracks_identities_and_drops_reused_ids() {
    let mut lobby = sample_lobby_snapshot(true);
    lobby.selected_player = Some(2);
    lobby.selected_room = Some(0);
    lobby.selected_game = Some(0);
    let mut screen = WonRootScreen::new(Assets::synthetic(), lobby.clone());
    lobby.players.swap(0, 2);
    lobby.rooms.swap(0, 1);
    lobby.games.swap(0, 1);
    screen.refresh_snapshot(lobby.clone());
    assert_eq!(screen.snapshot().selected_player, Some(0));
    assert_eq!(screen.snapshot().selected_room, Some(1));
    assert_eq!(screen.snapshot().selected_game, Some(1));
    lobby.players[0].name = "Other".into();
    lobby.rooms.remove(1);
    lobby.games[1].id = u32::MAX;
    screen.refresh_snapshot(lobby);
    assert_eq!(screen.snapshot().selected_player, None);
    assert_eq!(screen.snapshot().selected_room, None);
    assert_eq!(screen.snapshot().selected_game, None);
    assert!(screen.update(Message::ToggleIgnoreSelected).is_empty());
    assert!(screen.update(Message::AddSelectedFriend).is_empty());
}

#[test]
fn internet_rows_handle_unreported_capacity_and_pending_ping() {
    let mut game = sample_games().remove(0);
    game.ping_ms = None;
    game.max_players = 0;
    assert_eq!(game.ping_label(&english().game_info), "");
    game.details.pinging = true;
    assert_eq!(game.ping_label(&english().game_info), "Pinging");
    assert_eq!(game.players_label(), "2");
    assert!(game.is_joinable());
    game.join_allowed = false;
    assert!(!game.is_joinable());
}

#[test]
fn room_selection_does_not_follow_a_group_to_another_server() {
    let mut lobby = sample_lobby_snapshot(true);
    lobby.selected_room = Some(0);
    let mut screen = WonRootScreen::new(Assets::synthetic(), lobby.clone());
    lobby.rooms[0].id.port = 4321;
    screen.refresh_snapshot(lobby.clone());
    assert_eq!(screen.snapshot().selected_room, None);
    lobby.rooms[0].id.group = None;
    screen.refresh_snapshot(lobby.clone());
    assert_eq!(
        screen.update(Message::SelectRoom(lobby.rooms[0].id, lobby.rooms[0].name.clone())),
        vec![WonInternetAction::JoinRoom { room_id: lobby.rooms[0].id, room_name: lobby.rooms[0].name.clone() }]
    );
}

#[test]
fn routing_prompts_survive_delayed_snapshots_without_reopening_after_cancel() {
    use ee_won_lobby::lanview::{ClientId, InternetPrompt, ModerationKind};
    let mut lobby = sample_lobby_snapshot(true);
    lobby.routing_prompt = Some((1, InternetPrompt::CreateRoom));
    let mut screen = WonRootScreen::new(Assets::synthetic(), lobby.clone());
    assert_eq!(screen.lobby_modal(), &LobbyModal::CreateRoom);
    screen.update(Message::CancelLobbyModal);
    screen.refresh_snapshot(lobby.clone());
    assert_eq!(screen.lobby_modal(), &LobbyModal::None);
    lobby.routing_prompt = Some((
        2,
        InternetPrompt::Moderate { id: ClientId(3), name: "Troublemaker".into(), kind: ModerationKind::Kick },
    ));
    screen.refresh_snapshot(lobby.clone());
    assert!(matches!(screen.lobby_modal(), LobbyModal::AdminAction { target: users::Target { id: 3, .. } }));
    assert_eq!(screen.admin_form.kind, AdminActionKind::Kick);
    lobby.routing_prompt = Some((3, InternetPrompt::Restrictions));
    screen.refresh_snapshot(lobby.clone());
    assert_eq!(screen.lobby_modal(), &LobbyModal::BadUserList);
    lobby.is_moderator = false;
    screen.refresh_snapshot(lobby);
    assert_eq!(screen.lobby_modal(), &LobbyModal::None);
}

#[test]
fn login_help_opens_the_local_page_without_requesting_terms() {
    theme::load_test_fonts();
    for state in [ConnectionStatus::Connected, ConnectionStatus::Disconnected, ConnectionStatus::Connecting] {
        let mut snap = sample_login_snapshot();
        snap.connection_status = state;
        let mut s = WonRootScreen::new(Assets::synthetic(), snap.clone());
        assert_eq!(click_key(&s, SIZE_1024, "won_login_help"), [Message::OpenLoginHelp]);
        assert_eq!(s.update(Message::OpenLoginHelp), [Action::OpenLoginHelp]);
        snap.host_sub_view = Some(WonSubView::LoginHelp);
        s.refresh_snapshot(snap.clone());
        assert_eq!(s.sub_view(), WonSubView::LoginHelp);
        simulator_at(&s, SIZE_1024).find(snap.texts.login_help_title.as_str()).expect("local help title");
        assert!(!s.create_account_form().tou_accepted);
        if state == ConnectionStatus::Connected {
            check(&mut simulator_at(&s, SIZE_1024), "won_login_help_1024x768");
            crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("Login help", |size| s.view(size));
        }
        assert_eq!(click_key(&s, SIZE_1024, "won_login_overview"), [Message::OpenRootOverview]);
        assert_eq!(s.update(Message::OpenRootOverview), [Action::SelectRootTab(RootTab::Internet)]);
        assert_eq!(s.sub_view(), WonSubView::Login);
        if state == ConnectionStatus::Connecting {
            s.update(Message::LoginPasswordChanged("example".into()));
            assert!(click_key(&s, SIZE_1024, "won_login_submit").is_empty());
            assert!(s.update(Message::SubmitLogin).is_empty());
        }
    }
}

#[test]
fn login_help_forms_route_only_valid_input_for_the_visible_panel() {
    theme::load_test_fonts();
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_login_snapshot());
    for (key, kind, value) in [
        ("won_login_lost_username", AccountHelp::Username, "a@example.org"),
        ("won_login_lost_password", AccountHelp::Password, "Example"),
    ] {
        let open = Message::OpenAccountHelp(kind);
        assert_eq!(click_key(&s, SIZE_1024, key), std::slice::from_ref(&open));
        assert_eq!(s.update(open), [WonInternetAction::OpenAccountHelp(kind)]);
        check(&mut simulator_at(&s, SIZE_1024), &format!("{key}_1024x768"));
        assert!(click_key(&s, SIZE_1024, "won_account_help_submit").is_empty());
        s.update(Message::HelpInputChanged(kind, "a".into()));
        assert!(s.update(Message::SubmitHelp(kind)).is_empty());
        s.update(Message::HelpInputChanged(kind, value.into()));
        assert_eq!(click_key(&s, SIZE_1024, "won_account_help_submit"), [Message::SubmitHelp(kind)]);
        assert_eq!(s.update(Message::SubmitHelp(kind)), [WonInternetAction::RequestHelp(kind, value.into())]);
        assert!(s.update(Message::SubmitHelp(kind)).is_empty());
        assert_eq!(s.update(Message::OpenRootOverview), [WonInternetAction::SelectRootTab(RootTab::Internet)]);
        assert_eq!(s.sub_view(), WonSubView::Login);
        s.update(Message::HelpInputChanged(kind, value.into()));
        assert!(s.update(Message::SubmitHelp(kind)).is_empty());
    }
}

#[test]
fn quick_play_tab_keeps_the_selected_skill_through_live_refresh() {
    theme::load_test_fonts();
    for size in [SIZE_800, SIZE_1024] {
        let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
        let click = |s: &mut WonRootScreen, key: &str| {
            let messages = click_key(s, size, key);
            assert_eq!(messages.len(), 1, "{key}");
            s.update(messages.into_iter().next().unwrap())
        };
        assert!(s.update(Message::PlayNow).is_empty());
        assert!(click(&mut s, "won_tab_quick_play").is_empty());
        assert_eq!(click(&mut s, "won_quick_play_now"), vec![Action::QuickPlay(QuickPlaySkill::Novice)]);
        for (key, skill) in [
            ("won_quick_advanced", QuickPlaySkill::Advanced),
            ("won_quick_expert", QuickPlaySkill::Expert),
            ("won_quick_novice", QuickPlaySkill::Novice),
            ("won_quick_intermediate", QuickPlaySkill::Intermediate),
        ] {
            assert!(click(&mut s, key).is_empty());
            s.refresh_snapshot(sample_lobby_snapshot(false));
            assert_eq!(click(&mut s, "won_quick_play_now"), vec![Action::QuickPlay(skill)]);
        }
        assert_eq!(click(&mut s, "won_tab_internet"), vec![Action::SelectRootTab(RootTab::Internet)]);
        assert!(s.update(Message::PlayNow).is_empty());
        s.update(Message::Logout);
        s.update(Message::OpenQuickPlay);
        assert!(s.update(Message::PlayNow).is_empty());
    }
}

#[test]
fn quick_play_preference_keyboard_and_pixels() {
    theme::load_test_fonts();
    let mut snapshot = sample_lobby_snapshot(false);
    snapshot.quick_play_selected = true;
    let mut s = WonRootScreen::new(Assets::synthetic(), snapshot.clone());
    assert!(s.quick_play_active());
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("Quick Play", |size| s.view(size));
    let mut ui = simulator_at(&s, SIZE_800);
    ui.tap_key(iced_core::keyboard::key::Named::Enter);
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::PlayNow]);
    check(&mut simulator_at(&s, SIZE_800), "won_internet_quick_play_800x600");
    s.update(Message::SelectSkill(QuickPlaySkill::Expert));
    check(&mut simulator_at(&s, SIZE_1024), "won_internet_quick_play_expert_1024x768");
    s.update(Message::SelectRootTab(RootTab::Internet));
    s.refresh_snapshot(snapshot);
    assert!(!s.quick_play_active());
    s.update(Message::OpenCreateRoomModal);
    s.update(Message::OpenQuickPlay);
    assert!(s.update(Message::PlayNow).is_empty());
}

#[test]
fn internet_settings_keep_the_active_session_and_reset_filters() {
    use ee_won_lobby::lanview::InternetOptionFlag;
    use options::{Change, Edit};
    for size in [SIZE_1024, SIZE_800] {
        let mut screen = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
        screen.update(Message::SetGameFilter(GameFilter::OpenOnly));
        screen.update(Message::ServerList(server_list::Edit::Filter(Column::Name, "No match".into())));
        assert!(screen.snapshot.filtered_games().is_empty());
        assert!(screen.update(Message::OpenOptions).is_empty());
        assert!(screen.options_active());
        let toggle = Edit::Change(Change::Internet(InternetOptionFlag::AutoAfk, true));
        assert_eq!(click_key(&screen, size, "won_opt_afk"), [Message::Settings(toggle.clone())]);
        assert_eq!(
            screen.update(Message::Settings(toggle)),
            [WonInternetAction::Settings(Change::Internet(InternetOptionFlag::AutoAfk, true))]
        );
        let reset = Edit::Change(Change::ResetFilters);
        assert_eq!(click_key(&screen, size, "won_opt_reset"), [Message::Settings(reset.clone())]);
        assert_eq!(screen.update(Message::Settings(reset)), [WonInternetAction::Settings(Change::ResetFilters)]);
        assert_eq!(screen.snapshot.game_filter, GameFilter::All);
        assert_eq!(screen.snapshot.filtered_games().len(), 3);
        screen.update(Message::OpenQuickPlay);
        assert!(!screen.options_active());
        assert!(screen.update(Message::Settings(Edit::Query)).is_empty());
    }
}

#[test]
fn profile_form_preserves_edits_and_only_applies_fresh_replies() {
    use options::{Change, Edit};
    let mut screen = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
    screen.update(Message::OpenOptions);
    assert!(screen.update(Message::Settings(Edit::Query)).is_empty());
    screen.update(Message::Settings(Edit::Field(0, "sample".into())));
    screen.update(Message::Settings(Edit::Field(1, "abcd".into())));
    assert!(screen.update(Message::Settings(Edit::Update)).is_empty());
    assert!(matches!(
        screen.update(Message::Settings(Edit::Query)).as_slice(),
        [WonInternetAction::Settings(Change::Profile(_, None))]
    ));
    let mut snap = sample_lobby_snapshot(false);
    snap.settings.account.revision = 1;
    snap.settings.account.email = "a@b.c".into();
    screen.refresh_snapshot(snap.clone());
    screen.update(Message::Settings(Edit::Field(2, "abcd".into())));
    screen.update(Message::Settings(Edit::Field(3, "bad".into())));
    screen.refresh_snapshot(snap.clone());
    assert!(screen.update(Message::Settings(Edit::Update)).is_empty());
    snap.settings.account.revision = 2;
    screen.refresh_snapshot(snap);
    assert_eq!(click_key(&screen, SIZE_1024, "won_profile_update"), [Message::Settings(Edit::Update)]);
    let actions = screen.update(Message::Settings(Edit::Update));
    assert!(
        matches!(actions.as_slice(),[WonInternetAction::Settings(Change::Profile(_,Some(update)))] if update.email=="a@b.c")
    );
    assert!(!format!("{actions:?}").contains("sample"));
    screen.refresh_snapshot(sample_login_snapshot());
    assert!(!screen.options_active());
}

#[test]
fn default_options_tab_is_applied_once_per_session() {
    let mut lobby = sample_lobby_snapshot(false);
    lobby.settings.common.default_tab = lobby.texts.options.clone();
    let mut screen = WonRootScreen::new(Assets::synthetic(), lobby.clone());
    assert!(screen.options_active());
    screen.update(Message::SelectRootTab(RootTab::Internet));
    screen.refresh_snapshot(lobby.clone());
    assert!(!screen.options_active());
    screen.refresh_snapshot(sample_login_snapshot());
    screen.refresh_snapshot(lobby);
    assert!(screen.options_active());
}

#[test]
fn news_and_help_route_and_search_independently() {
    theme::load_test_fonts();
    let mut snap = sample_lobby_snapshot(false);
    let docs = Arc::make_mut(&mut snap.documents);
    docs.news.text = "Community news\n\nNew maps\nClassic Maps".into();
    docs.help.text = "Help\n\nWelcome to the multiplayer lobby.".into();
    let mut s = WonRootScreen::new(Assets::synthetic(), snap.clone());
    let click = |s: &mut WonRootScreen, key: &str| {
        let messages = click_key(s, SIZE_1024, key);
        assert_eq!(messages.len(), 1, "{key}");
        s.update(messages.into_iter().next().unwrap())
    };
    click(&mut s, "won_tab_quick_play");
    click(&mut s, "won_tab_news");
    assert_eq!(s.active_page(), Some(Page::News));
    assert!(!s.quick_play_active());
    check(&mut simulator_at(&s, SIZE_1024), "won_internet_news_1024x768");
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("News", |size| s.view(size));
    s.update(Message::Browse(browser::Event::FindChanged("maps".into())));
    click(&mut s, "won_browser_find_next");
    s.refresh_snapshot(snap.clone());
    simulator_at(&s, SIZE_1024).find("1 / 2  New maps").unwrap();
    click(&mut s, "won_browser_find_prev");
    simulator_at(&s, SIZE_1024).find("2 / 2  Classic Maps").unwrap();
    click(&mut s, "won_browser_case");
    click(&mut s, "won_browser_find_next");
    simulator_at(&s, SIZE_1024).find("1 / 1  New maps").unwrap();
    assert_eq!(click(&mut s, "won_browser_refresh"), vec![Action::ReloadDocuments]);
    click(&mut s, "won_nav_options");
    assert!(s.options_active());
    click(&mut s, "won_tab_help");
    assert!(!s.options_active());
    assert_eq!(s.active_page(), Some(Page::Help));
    check(&mut simulator_at(&s, SIZE_1024), "won_internet_help_1024x768");
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("Help", |size| s.view(size));
    assert_eq!(click(&mut s, "won_browser_home"), vec![Action::ReloadDocuments]);
    assert_eq!(click(&mut s, "won_tab_internet"), vec![Action::SelectRootTab(RootTab::Internet)]);
    assert_eq!(s.active_page(), None);
}

#[test]
fn browser_preference_is_applied_once_per_authenticated_session() {
    let mut snap = sample_lobby_snapshot(false);
    snap.settings.common.default_tab = snap.texts.news.clone();
    let mut s = WonRootScreen::new(Assets::synthetic(), snap.clone());
    assert_eq!(s.active_page(), Some(Page::News));
    s.update(Message::OpenQuickPlay);
    s.refresh_snapshot(snap.clone());
    assert_eq!(s.active_page(), None);
    assert!(s.quick_play_active());
    snap.settings.common.default_tab = snap.texts.help.clone();
    snap.username = "New player".into();
    s.refresh_snapshot(snap.clone());
    assert_eq!(s.active_page(), Some(Page::Help));
    assert!(!s.quick_play_active());
    s.update(Message::SelectRootTab(RootTab::Internet));
    s.update(Message::OpenCreateRoomModal);
    s.update(Message::OpenBrowser(Page::Help));
    assert!(s.update(Message::Browse(browser::Event::Home)).is_empty());
    s.set_snapshot(sample_login_snapshot());
    s.update(Message::OpenBrowser(Page::News));
    assert_eq!(s.active_page(), None);
    assert!(s.update(Message::Browse(browser::Event::Refresh)).is_empty());
}

fn friends_screen(main_tab: bool) -> WonRootScreen {
    use ee_won_lobby::lanview::FriendStatus;
    let mut snapshot = sample_lobby_snapshot(true);
    if main_tab {
        snapshot.rooms.clear();
        snapshot.selected_room = None;
    }
    snapshot.friends = vec![
        InternetFriend { user_id: 70_001, name: "Dido".into(), status: FriendStatus::InChat, location: "Rome".into() },
        InternetFriend {
            user_id: 70_002,
            name: "Augustus".into(),
            status: FriendStatus::Offline,
            location: String::new(),
        },
    ];
    WonRootScreen::new(Assets::synthetic(), snapshot)
}

#[test]
fn friends_menu_tracks_account_across_refresh_and_rejects_stale_actions() {
    use friends::Edit::*;
    use InternetFriendAction as Act;
    let mut screen = friends_screen(false);
    let run = |cmd| Message::Friends(Run(cmd));
    assert!(screen.update(run(Act::Add)).is_empty());
    screen.update(Message::Friends(Show(true)));
    screen.update(Message::Friends(Menu(70_001)));
    let mut next = screen.snapshot().clone();
    next.friends.reverse();
    screen.refresh_snapshot(next.clone());
    assert_eq!(screen.update(run(Act::JoinRoom(70_001))), vec![Action::Friend(Act::JoinRoom(70_001))]);
    screen.update(Message::Friends(Select(70_002)));
    assert!(screen.update(run(Act::Remove(70_001))).is_empty());
    assert!(screen.update(run(Act::JoinRoom(70_002))).is_empty());
    next.friends.clear();
    screen.refresh_snapshot(next);
    assert!(screen.update(run(Act::Remove(70_002))).is_empty());
    assert_eq!(screen.update(run(Act::Add)), vec![Action::Friend(Act::Add)]);
    screen.update(Message::Logout);
    assert!(screen.update(run(Act::Refresh)).is_empty());
}

#[test]
fn friends_controls_and_context_menu_in_both_lobby_layouts() {
    use friends::Edit::*;
    use iced_core::{mouse, Event};
    use InternetFriendAction as Act;
    theme::load_test_fonts();
    for (main, size) in [(false, SIZE_1024), (true, SIZE_800)] {
        let mut s = friends_screen(main);
        let click = |s: &mut WonRootScreen, key, edit| {
            let messages = click_key(s, size, key);
            assert_eq!(messages, [Message::Friends(edit)], "{main} {key}");
            s.update(messages[0].clone())
        };
        click(&mut s, "won_friends_tab", Show(true));
        assert!(click_key(&s, size, "won_friend_remove").is_empty());
        assert_eq!(click(&mut s, "won_friend_add", Run(Act::Add)), [Action::Friend(Act::Add)]);
        let mut ui = simulator_at(&s, size);
        ui.click("Dido").unwrap();
        let msg: Vec<_> = ui.into_messages().collect();
        assert_eq!(msg, [Message::Friends(Select(70_001))]);
        s.update(msg[0].clone());
        assert_eq!(click(&mut s, "won_friend_locate", Run(Act::Locate(70_001))), [Action::Friend(Act::Locate(70_001))]);
        let mut ui = simulator_at(&s, size);
        ui.click("Dido").unwrap();
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))]);
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages.last(), Some(&Message::Friends(Menu(70_001))));
        s.update(messages.last().unwrap().clone());
        let mut ui = simulator_at(&s, size);
        ui.find("Dido is chatting on Rome.").expect("location");
        ui.find("Remove From Friends").expect("localized menu");
        ui.find("Refresh List").expect("localized menu");
        drop(ui);
        assert_eq!(
            click(&mut s, "won_friend_join", Run(Act::JoinRoom(70_001))),
            [Action::Friend(Act::JoinRoom(70_001))]
        );
        click(&mut s, "won_users_tab", Show(false));
        assert_eq!(click_key(&s, size, "won_player_whisper"), [Message::PrepareWhisperSelected]);
    }
}

#[test]
fn friends_menu_layout_and_long_location_fit_sidebar() {
    theme::load_test_fonts();
    let mut s = friends_screen(false);
    s.snapshot.friends[0].location = "A remote lobby server with a long name".repeat(4);
    s.update(Message::Friends(friends::Edit::Show(true)));
    s.update(Message::Friends(friends::Edit::Select(70_001)));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("Friends", |size| s.view(size));
    s.update(Message::Friends(friends::Edit::Menu(70_001)));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("Friend options", |size| s.view(size));
}

#[test]
fn pixels_friends_selection_and_options() {
    theme::load_test_fonts();
    for (main, size, edit, name) in [
        (true, SIZE_800, friends::Edit::Select(70_001), "won_internet_friends_800x600"),
        (false, SIZE_1024, friends::Edit::Menu(70_001), "won_internet_friend_options_1024x768"),
    ] {
        let mut s = friends_screen(main);
        s.update(Message::Friends(friends::Edit::Show(true)));
        s.update(Message::Friends(edit));
        let sx = size.width / DESIGN.width;
        let sy = size.height / DESIGN.height;
        let panel = if main { Size::new(236.0 * sx, 238.0 * sy) } else { Size::new(262.0 * sx, 216.0 * sy) };
        let mut ui = Simulator::with_size(Settings::default(), panel, s.lobby_view().friend_panel::<Cpu>(sx, sy));
        check(&mut ui, name);
    }
}

fn user_menu_screen(main: bool) -> WonRootScreen {
    let mut s = friends_screen(main);
    for player in &mut s.snapshot.players {
        player.options = ee_won_lobby::lanview::PlayerOptions {
            user_id: u32::from(player.id) + 70_000,
            blocked: (!player.is_local).then_some(false),
            chat: "Main Lobby".into(),
            ..Default::default()
        };
    }
    s
}

#[test]
fn user_menu_rejects_reused_ids_and_stale_capabilities() {
    use ee_won_lobby::lanview::PlayerCommand as Cmd;
    use users::Edit::*;
    let mut s = user_menu_screen(false);
    let open = |id, user_id, name: &str| Message::Users(Open(users::Target { id, user_id, name: name.to_owned() }));
    let command = |cmd| Message::Users(Run(cmd));
    s.update(open(2, 70002, "Hannibal"));
    let mut snapshot = s.snapshot().clone();
    snapshot.players[1].options.user_id = 77;
    s.refresh_snapshot(snapshot);
    assert!(s.user_menu.is_none());
    s.update(open(2, 70002, "Hannibal"));
    assert!(s.update(command(Cmd::Block(true))).is_empty());
    s.update(open(1, 70001, "Caesar"));
    assert!(s.update(command(Cmd::Ignore(true))).is_empty());
    s.update(open(1, 70001, "Caesar"));
    assert!(matches!(
        s.update(command(Cmd::Away(true))).as_slice(),
        [Action::PlayerMenu { command: Cmd::Away(true), .. }]
    ));
    s.update(open(2, 77, "Hannibal"));
    assert!(s.update(command(Cmd::Invite(true))).is_empty());
    s.update(open(2, 77, "Hannibal"));
    s.snapshot.is_moderator = false;
    s.update(Message::Users(Moderate(AdminActionKind::Ban)));
    assert_eq!(s.lobby_modal(), &LobbyModal::None);
}

#[test]
fn user_context_menu_clicks_route_to_the_right_account_in_both_layouts() {
    use ee_won_lobby::lanview::PlayerCommand as Cmd;
    use iced_core::{mouse, Event};
    use users::Edit::*;
    theme::load_test_fonts();
    for (main, size) in [(false, SIZE_1024), (true, SIZE_800)] {
        let mut s = user_menu_screen(main);
        let mut ui = simulator_at(&s, size);
        ui.click(if main { "Hannibal" } else { "Hannibal [Friends]" }).unwrap();
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))]);
        let messages: Vec<_> = ui.into_messages().collect();
        let target = users::Target { id: 2, user_id: 70002, name: "Hannibal".into() };
        let open = Message::Users(Open(target.clone()));
        assert_eq!(messages.last(), Some(&open));
        s.update(open.clone());
        let mut ui = simulator_at(&s, size);
        ui.find("Hannibal is chatting in Main Lobby.").expect("current room");
        ui.find("Remove from Friends").expect("localized client label");
        ui.find("Block").expect("blocking available");
        drop(ui);
        let click = |s: &mut WonRootScreen, key, edit| {
            let messages = click_key(s, size, key);
            assert_eq!(messages, [Message::Users(edit)], "{main} {key}");
            s.update(messages[0].clone())
        };
        assert_eq!(
            click(&mut s, "won_user_friend", Run(Cmd::Friend(false))),
            [Action::PlayerMenu { target: target.clone(), command: Cmd::Friend(false) }]
        );
        s.update(open.clone());
        click(&mut s, "won_user_whisper", Whisper);
        assert!(s.chat_input().ends_with("Hannibal "));
        s.update(open);
        click(&mut s, "won_user_kick", Moderate(AdminActionKind::Kick));
        assert_eq!(
            s.lobby_modal(),
            &LobbyModal::AdminAction { target: users::Target { id: 2, user_id: 70002, name: "Hannibal".into() } }
        );
        assert_eq!(s.admin_form.kind, AdminActionKind::Kick);
    }
}

#[test]
fn optional_init_warning_offers_ignore_and_rejects_stale_clicks() {
    use ee_won_lobby::lanview::InitWarning;
    theme::load_test_fonts();
    let warning = InitWarning::MissingAccountServer;
    for size in [SIZE_800, SIZE_1024] {
        let mut login = sample_login_snapshot();
        login.connection_status = ConnectionStatus::Disconnected;
        let mut screen = WonRootScreen::new(Assets::synthetic(), login.clone());
        assert!(screen.update(Message::IgnoreInit(warning)).is_empty());
        login.init_warning = Some(warning);
        screen.refresh_snapshot(login);
        assert_eq!(screen.snapshot.texts.ignore_warning, "Ignore");
        assert_eq!(click_key(&screen, size, "won_login_retry"), [Message::RetryInit]);
        assert_eq!(click_key(&screen, size, "won_login_ignore"), [Message::IgnoreInit(warning)]);
        assert!(screen.update(Message::IgnoreInit(InitWarning::NoConnection)).is_empty());
        assert_eq!(screen.update(Message::IgnoreInit(warning)), [Action::IgnoreInit(warning)]);
        assert_eq!(screen.snapshot.connection_status, ConnectionStatus::Connecting);
        assert!(screen.update(Message::IgnoreInit(warning)).is_empty());
    }
}

#[test]
fn room_picker_waits_for_confirmed_membership_and_rechecks_reordered_rows() {
    theme::load_test_fonts();
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
    assert_eq!(s.current_room_label(), "Main Lobby");
    assert_eq!(click_key(&s, SIZE_1024, "won_change_room"), [Message::ChangeRoom]);
    assert_eq!(s.update(Message::ChangeRoom), [Action::RefreshRooms]);
    assert!(click_key(&s, SIZE_1024, "won_picker_join").is_empty());
    let room = s.snapshot.rooms[1].clone();
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.click("14/64").unwrap();
    let picked = ui.into_messages().collect::<Vec<_>>();
    assert_eq!(picked, [Message::PickRoom(room.id, room.name.clone())]);
    s.update(picked[0].clone());
    let mut next = s.snapshot.clone();
    next.rooms.swap(0, 1);
    s.refresh_snapshot(next.clone());
    assert_eq!(s.current_room_label(), "Main Lobby");
    assert_eq!(click_key(&s, SIZE_1024, "won_picker_join"), [Message::JoinPickedRoom]);
    assert_eq!(s.update(Message::JoinPickedRoom), [Action::JoinRoom { room_id: room.id, room_name: room.name }]);
    assert_eq!(s.lobby_modal(), &LobbyModal::None);
    assert_eq!(s.current_room_label(), "Main Lobby");
    next.current_room = Some(room.id);
    s.refresh_snapshot(next);
    assert_eq!(s.current_room_label(), "Clan Wars");
    assert_eq!(s.snapshot.selected_room, Some(0));
}

#[test]
fn room_picker_requests_groups_only_for_a_valid_server_and_preserves_membership() {
    let mut snapshot = sample_lobby_snapshot(false);
    let current = snapshot.current_room;
    let id = ee_won_lobby::lanview::RoomId { address: 42, port: 10, group: None };
    let name = String::from("Remote");
    snapshot.rooms.push(WonRoomRow { id, name: name.clone(), ..Default::default() });
    let mut screen = WonRootScreen::new(Assets::synthetic(), snapshot);
    let pick = Message::PickRoom(id, name.clone());
    assert!(screen.update(pick.clone()).is_empty());
    screen.update(Message::ChangeRoom);
    assert!(screen.update(Message::PickRoom(id, "Stale".into())).is_empty());
    assert_eq!(screen.update(pick), [Action::PreviewServer { id, name }]);
    let mut updated = screen.snapshot.clone();
    let room_id = ee_won_lobby::lanview::RoomId { group: Some(1), ..id };
    let room_name = String::from("Remote chat");
    updated.rooms.push(WonRoomRow { id: room_id, name: room_name.clone(), ..Default::default() });
    screen.refresh_snapshot(updated);
    assert_eq!(screen.snapshot.current_room, current);
    assert!(screen.update(Message::PickRoom(room_id, room_name.clone())).is_empty());
    assert_eq!(screen.update(Message::JoinPickedRoom), [Action::JoinRoom { room_id, room_name }]);
    assert_eq!(screen.snapshot.current_room, current);
}

#[test]
fn compact_change_room_opens_the_picker_and_dismisses_without_reopening() {
    theme::load_test_fonts();
    let mut empty = sample_lobby_snapshot(false);
    empty.rooms.clear();
    empty.current_room = None;
    empty.selected_room = None;
    let mut s = WonRootScreen::new(Assets::synthetic(), empty.clone());
    assert_eq!(click_key(&s, SIZE_800, "won_change_room"), [Message::ChangeRoom]);
    assert_eq!(s.update(Message::ChangeRoom), [Action::RefreshRooms]);
    assert_eq!(s.lobby_modal(), &LobbyModal::ChooseRoom);
    assert_eq!(click_key(&s, SIZE_800, "won_picker_refresh"), [Message::RefreshRooms]);
    assert!(click_key(&s, SIZE_800, "won_picker_join").is_empty());
    assert_eq!(click_key(&s, SIZE_800, "won_picker_create"), [Message::OpenCreateRoomModal]);
    assert_eq!(click_key(&s, SIZE_800, "won_picker_cancel"), [Message::CancelLobbyModal]);
    s.update(Message::CancelLobbyModal);
    empty.routing_prompt = Some((4, ee_won_lobby::lanview::InternetPrompt::ChooseRoom));
    s.refresh_snapshot(empty.clone());
    assert_eq!(s.lobby_modal(), &LobbyModal::ChooseRoom);
    s.update(Message::CancelLobbyModal);
    s.refresh_snapshot(empty);
    assert_eq!(s.lobby_modal(), &LobbyModal::None);
}

#[test]
fn room_picker_will_not_join_full_or_replaced_groups() {
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
    s.update(Message::ChangeRoom);
    let room = s.snapshot.rooms[1].clone();
    s.update(Message::PickRoom(room.id, room.name.clone()));
    let mut snapshot = s.snapshot.clone();
    snapshot.rooms[1].user_count = room.max_users;
    s.refresh_snapshot(snapshot.clone());
    assert!(s.update(Message::JoinPickedRoom).is_empty());
    snapshot.rooms[1].user_count = 1;
    snapshot.rooms[1].name = "Replacement".into();
    s.refresh_snapshot(snapshot);
    assert!(s.update(Message::JoinPickedRoom).is_empty());
    s.update(Message::PickRoom(room.id, room.name));
    assert!(s.update(Message::JoinPickedRoom).is_empty());
    s.update(Message::CancelLobbyModal);
    assert_eq!(s.snapshot.selected_room, Some(0));
}

#[test]
fn splitter_buttons_expand_and_restore_the_active_browser_panes() {
    theme::load_test_fonts();
    for size in [SIZE_800, SIZE_1024] {
        let mut snapshot = sample_lobby_snapshot(false);
        snapshot.rooms.clear();
        snapshot.current_room = None;
        snapshot.selected_room = None;
        let mut s = WonRootScreen::new(Assets::synthetic(), snapshot);
        s.update(Message::ChatInputChanged("unfinished".into()));
        let check = |s: &WonRootScreen, chat: bool, games: bool| {
            let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
            let widgets = ee_iced::probe::probe(s.view::<Cpu>(size), size, &mut renderer);
            assert_eq!(widgets.iter().any(|p| p.key == "won_chat_input"), chat);
            assert_eq!(widgets.iter().any(|p| p.key == "won_game_host"), games);
            assert_eq!(click_key(s, size, "won_change_room"), [Message::ChangeRoom]);
            widgets.iter().find(|p| p.key == "won_split_up").unwrap().bounds.y
        };
        let press = |s: &mut WonRootScreen, key: &str, pane| {
            assert_eq!(click_key(s, size, key), [Message::TogglePane(pane)]);
            assert!(s.update(Message::TogglePane(pane)).is_empty());
        };
        let middle = check(&s, true, true);
        press(&mut s, "won_split_up", LobbyPane::Chat);
        assert!(check(&s, true, false) < middle);
        press(&mut s, "won_split_down", LobbyPane::Games);
        assert!(check(&s, false, true) > middle);
        assert_eq!(click_key(&s, size, "won_game_host"), [Message::HostGame]);
        press(&mut s, "won_split_down", LobbyPane::Games);
        assert_eq!(check(&s, true, true), middle);
        assert_eq!(s.chat_input(), "unfinished");
    }
}

#[test]
fn lobby_modals_capture_background_clicks_and_cancel_on_escape() {
    theme::load_test_fonts();
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(true));
    assert_eq!(click_key(&s, SIZE_800, "won_lobby_logout"), [Message::Logout]);
    s.update(Message::SelectPlayer((&s.snapshot.players[1]).into()));
    for open in
        [Message::ChangeRoom, Message::OpenCreateRoomModal, Message::OpenAdminActionModal, Message::OpenBadUserList]
    {
        s.update(open);
        assert_ne!(s.lobby_modal(), &LobbyModal::None);
        assert!(click_key(&s, SIZE_800, "won_lobby_logout").is_empty());
        assert!(click_key(&s, SIZE_800, "won_nav_options").is_empty());
        let mut ui = simulator_at(&s, SIZE_800);
        ui.tap_key(iced_core::keyboard::key::Named::Escape);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::CancelLobbyModal]);
        s.update(Message::CancelLobbyModal);
        assert_eq!(s.lobby_modal(), &LobbyModal::None);
    }
    assert_eq!(click_key(&s, SIZE_800, "won_nav_options"), [Message::OpenOptions]);
}

#[test]
fn create_room_drops_drafts_when_disabled_cancelled_or_signed_out() {
    let mut snapshot = sample_lobby_snapshot(false);
    let mut s = WonRootScreen::new(Assets::synthetic(), snapshot.clone());
    s.update(Message::OpenCreateRoomModal);
    s.update(Message::CreateRoomPasswordChanged("ignored".into()));
    assert!(s.create_room_form().password.is_empty());
    s.update(Message::CreateRoomNameChanged("draft".into()));
    s.update(Message::ToggleCreateRoomPassword);
    s.update(Message::CreateRoomPasswordChanged("temporary".into()));
    s.update(Message::CancelLobbyModal);
    assert!(s.create_room_form().password.is_empty());
    assert!(s.update(Message::ConfirmCreateRoom).is_empty());
    s.update(Message::OpenCreateRoomModal);
    s.update(Message::CreateRoomNameChanged("draft".into()));
    s.update(Message::TogglePane(LobbyPane::Chat));
    snapshot.is_logged_in = false;
    s.refresh_snapshot(snapshot);
    assert_eq!(s.split.maximized, None);
    assert_eq!(s.lobby_modal(), &LobbyModal::None);
    assert!(s.create_room_form().name.is_empty());
}

#[test]
fn splitter_drags_reflow_the_game_rows_chat_and_player_list_and_stop_on_release() {
    use iced_core::{mouse, Event, Point};
    theme::load_test_fonts();
    let mut snapshot = sample_lobby_snapshot(false);
    snapshot.rooms.clear();
    let mut s = WonRootScreen::new(Assets::synthetic(), snapshot);
    let drag = |s: &mut WonRootScreen, from: Point, to: Point| {
        let mut ui = simulator_at(s, SIZE_1024);
        ui.point_at(from);
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))]);
        ui.point_at(to);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: to }),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            Event::Mouse(mouse::Event::CursorMoved { position: from }),
        ]);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert_eq!(messages.len(), 1);
        assert!(s.update(messages.into_iter().next().unwrap()).is_empty());
    };
    drag(&mut s, Point::new(480.0, 395.0), Point::new(480.0, 345.0));
    assert_eq!(s.split.y, -50);
    drag(&mut s, Point::new(763.0, 500.0), Point::new(563.0, 500.0));
    assert_eq!(s.split.x, -200);
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let widgets = ee_iced::probe::probe(s.view::<Cpu>(SIZE_1024), SIZE_1024, &mut renderer);
    let bounds = |key: &str| widgets.iter().find(|p| p.key == key).unwrap().bounds;
    assert_eq!(bounds("won_users_tab").x, 568.0);
    assert_eq!(bounds("won_friends_tab").x, 648.0);
    assert_eq!(bounds("won_chat_send").x, 496.0);
    assert_eq!(bounds("won_split_up").y, 337.0);
    assert_eq!(click_key(&s, SIZE_1024, "won_game_host"), [Message::HostGame]);
    assert_eq!(click_key(&s, SIZE_1024, "won_player_whisper"), [Message::PrepareWhisperSelected]);
    s.update(Message::TogglePane(LobbyPane::Chat));
    s.update(Message::TogglePane(LobbyPane::Chat));
    assert_eq!((s.split.x, s.split.y), (-200, -50));
    drag(&mut s, Point::new(563.0, 500.0), Point::new(12.0, 500.0));
    assert_eq!(s.split.x, -549);
    drag(&mut s, Point::new(480.0, 345.0), Point::new(480.0, 730.0));
    assert_eq!(s.split.y, 177);
}

#[test]
fn delayed_room_and_player_clicks_recheck_names_accounts_and_capacity() {
    let mut s = user_menu_screen(false);
    let old = users::Target::from(&s.snapshot.players[1]);
    let select = Message::SelectPlayer(old.clone());
    let room = &s.snapshot.rooms[1];
    let join = Message::SelectRoom(room.id, room.name.clone());
    s.update(select.clone());
    s.update(Message::OpenAdminActionModal);
    let mut next = s.snapshot.clone();
    next.players.swap(0, 1);
    next.rooms.swap(0, 1);
    s.refresh_snapshot(next.clone());
    assert_eq!(s.snapshot.selected_player, Some(0));
    assert_eq!(s.lobby_modal(), &LobbyModal::AdminAction { target: old });
    next.players[0].options.user_id += 1;
    next.rooms[0].user_count = next.rooms[0].max_users;
    s.refresh_snapshot(next.clone());
    assert_eq!(s.snapshot.selected_player, None);
    assert_eq!(s.lobby_modal(), &LobbyModal::None);
    assert!(s.update(Message::ConfirmAdminAction).is_empty());
    s.update(select);
    assert!(s.update(Message::ToggleIgnoreSelected).is_empty());
    assert!(s.update(join.clone()).is_empty());
    next.rooms[0].user_count = 1;
    next.rooms[0].name = "replacement".into();
    s.refresh_snapshot(next);
    assert!(s.update(join).is_empty());
}

#[test]
fn account_changes_cannot_resume_a_previous_chat_draft_or_selected_player() {
    let mut s = user_menu_screen(false);
    s.update(Message::ChatInputChanged("private draft".into()));
    s.update(Message::SelectPlayer((&s.snapshot.players[2]).into()));
    let mut next = s.snapshot.clone();
    next.username = "different".into();
    next.selected_player = None;
    s.refresh_snapshot(next);
    assert!(s.chat_input().is_empty());
    assert_eq!(s.snapshot.selected_player, None);
}

#[test]
fn both_internet_layouts_stop_pending_pings_instead_of_restarting_refresh() {
    theme::load_test_fonts();
    for compact in [false, true] {
        let mut data = sample_lobby_snapshot(false);
        if compact {
            data.rooms.clear();
        }
        data.pending_pings = 5;
        let mut screen = WonRootScreen::new(Assets::synthetic(), data.clone());
        simulator_at(&screen, SIZE_1024).find("Pinging: 5 left").expect("pending ping count");
        assert_eq!(click_key(&screen, SIZE_1024, "won_game_refresh"), [Message::StopRefresh]);
        data.pending_pings = 0;
        screen.refresh_snapshot(data);
        assert_eq!(screen.update(Message::StopRefresh), [WonInternetAction::StopRefresh]);
        assert_eq!(click_key(&screen, SIZE_1024, "won_game_refresh"), [Message::RefreshGames]);
    }
}

#[test]
fn double_click_joins_only_the_same_visible_game_in_both_layouts() {
    theme::load_test_fonts();
    for compact in [false, true] {
        let mut data = sample_lobby_snapshot(false);
        if compact {
            data.rooms.clear();
        }
        let mut screen = WonRootScreen::new(Assets::synthetic(), data.clone());
        let mut ui = simulator_at(&screen, SIZE_1024);
        ui.click("Prehistoric 2v2").unwrap();
        ui.click("Prehistoric 2v2").unwrap();
        let activation = ui.into_messages().last().unwrap();
        assert_eq!(
            screen.update(activation.clone()),
            [WonInternetAction::JoinGame { game_id: 201, game_name: "Prehistoric 2v2".into() }]
        );
        data.games[0].name = "Reused".into();
        screen.refresh_snapshot(data);
        assert!(screen.update(activation).is_empty());
    }
}

#[test]
fn internet_staging_browser_opens_requested_page_and_returns_without_rejoining() {
    theme::load_test_fonts();
    for tab in [InternetTab::QuickPlay, InternetTab::Lobby, InternetTab::Options, InternetTab::Help, InternetTab::News]
    {
        let mut snap = sample_lobby_snapshot(false);
        snap.staging_tab = Some(tab);
        snap.settings.common.default_tab = snap.texts.options.clone();
        let mut s = WonRootScreen::new(Assets::synthetic(), snap.clone());
        assert_eq!(s.options_active(), tab == InternetTab::Options);
        assert_eq!(s.quick_play_active(), tab == InternetTab::QuickPlay);
        assert_eq!(
            s.active_page(),
            match tab {
                InternetTab::Help => Some(Page::Help),
                InternetTab::News => Some(Page::News),
                _ => None,
            }
        );
        assert!(s.update(Message::PlayNow).is_empty());
        s.update(Message::SelectRootTab(RootTab::Internet));
        s.refresh_snapshot(snap);
        assert!(!s.options_active() && !s.quick_play_active() && s.active_page().is_none());
        assert!(s.update(Message::JoinSelectedGame).is_empty());
        assert!(s.update(Message::HostGame).is_empty());
        for size in [SIZE_800, SIZE_1024] {
            assert_eq!(click_key(&s, size, "won_tab_game"), [Message::ReturnToGame]);
        }
        assert_eq!(s.update(Message::ReturnToGame), [Action::ReturnToGame]);
        s.refresh_snapshot(sample_lobby_snapshot(false));
        assert!(s.update(Message::ReturnToGame).is_empty());
        assert!(click_key(&s, SIZE_1024, "won_tab_game").is_empty());
    }
}

#[test]
fn chat_history_keeps_whisper_commands_intact_and_resets_between_rooms() {
    use iced_core::keyboard::key::Named;
    theme::load_test_fonts();
    for compact in [false, true] {
        let mut snap = sample_lobby_snapshot(false);
        if compact {
            snap.rooms.clear();
        }
        let mut s = WonRootScreen::new(Assets::synthetic(), snap.clone());
        let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
        let probes = ee_iced::probe::probe(s.view::<Cpu>(SIZE_1024), SIZE_1024, &mut renderer);
        let center = probes.iter().find(|p| p.key == "won_chat_input").unwrap().bounds.center();
        let mut ui = simulator_at(&s, SIZE_1024);
        ui.tap_key(Named::ArrowUp);
        ui.point_at(center);
        ui.simulate(ee_iced::events::click_at(center));
        ui.tap_key(Named::ArrowUp);
        ui.tap_key(Named::ArrowDown);
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [Message::RecallChat(Recall::Older), Message::RecallChat(Recall::Newer)]
        );
        let line = "/w Hannibal hello";
        s.update(Message::ChatInputChanged(line.into()));
        assert!(matches!(s.update(Message::SendChat).as_slice(), [Action::SendWhisper { .. }]));
        s.update(Message::ChatInputChanged("draft".into()));
        s.refresh_snapshot(snap.clone());
        s.update(Message::RecallChat(Recall::Older));
        assert_eq!(s.chat_input(), line);
        s.update(Message::RecallChat(Recall::Newer));
        assert_eq!(s.chat_input(), "draft");
        snap.current_room = None;
        s.refresh_snapshot(snap);
        s.update(Message::RecallChat(Recall::Older));
        assert!(s.chat_input().is_empty());
    }
}

#[test]
fn replies_never_become_public_or_follow_an_incoming_whisper_mid_draft() {
    let mut snap = sample_lobby_snapshot(false);
    snap.texts.reply_commands = "respond, answer".into();
    let mut s = WonRootScreen::new(Assets::synthetic(), snap.clone());
    s.update(Message::ChatInputChanged("/r secret".into()));
    assert!(s.update(Message::SendChat).is_empty());
    let first = WhisperTarget { id: ee_won_lobby::lanview::ClientId(0x4007), user_id: 37, name: "Jules César".into() };
    snap.reply_target = Some(first.clone());
    s.refresh_snapshot(snap.clone());
    assert!(s.update(Message::SendChat).is_empty());
    s.update(Message::ChatInputChanged(String::new()));
    for alias in ["r", "REPLY", "Respond", "answer"] {
        s.update(Message::ChatInputChanged(format!("/{alias}  secret")));
        assert_eq!(s.update(Message::SendChat), [Action::Reply { target: first.clone(), text: "secret".into() }]);
        s.update(Message::RecallChat(Recall::Older));
        assert_eq!(s.chat_input(), "/w \"Jules César\" secret");
    }
    s.update(Message::ChatInputChanged("/reply".into()));
    assert!(s.update(Message::SendChat).is_empty());
    assert_eq!(s.chat_input(), "/w \"Jules César\" ");
    s.update(Message::ChatInputChanged("/r hello".into()));
    snap.reply_target = Some(WhisperTarget { user_id: 38, ..first });
    s.refresh_snapshot(snap);
    s.update(Message::ChatInputChanged("/r hello there".into()));
    assert!(s.update(Message::SendChat).is_empty());
    assert_eq!(s.chat_input(), "/r hello there");
}

#[test]
fn clear_room_chat_is_local_and_never_broadcasts() {
    for cmd in ["/clr", "/cls", "/CLEAR", "/effacer"] {
        let mut snap = sample_lobby_snapshot(false);
        snap.texts.clear_commands = "effacer".into();
        let mut s = WonRootScreen::new(Assets::synthetic(), snap);
        assert!(!s.snapshot.chat.is_empty());
        s.update(Message::ChatInputChanged(cmd.into()));
        assert_eq!(s.update(Message::SendChat), [WonInternetAction::ClearChat]);
        assert!(s.snapshot.chat.is_empty());
        assert_eq!(s.chat_input(), "");
    }
}

#[test]
fn room_commands_do_not_echo_even_when_unknown() {
    let mut s = WonRootScreen::new(Assets::synthetic(), sample_lobby_snapshot(false));
    let before = s.snapshot.chat.clone();
    for line in ["/h", "/team", "/me waves", "/i Caesar", "/away", "/invite Caesar", "/bogus"] {
        s.update(Message::ChatInputChanged(line.into()));
        assert_eq!(s.update(Message::SendChat), [Action::ChatCommand(line.into())]);
        assert_eq!(s.snapshot.chat, before);
    }
}

#[test]
fn room_chat_keeps_the_latest_line_in_both_browser_layouts() {
    theme::load_test_fonts();
    for (size, split) in [(SIZE_800, false), (SIZE_1024, true)] {
        let mut snap = sample_lobby_snapshot(false);
        if split {
            snap.rooms.clear();
            snap.selected_room = None;
            snap.current_room = None;
        }
        snap.chat = (0..80)
            .map(|n| WonChatEntry {
                sender: "Ada".into(),
                timestamp: "11:45".into(),
                recipient: None,
                channel: ChatChannel::Room,
                text: format!("message {n}"),
            })
            .collect();
        let long = "a long message ".repeat(14);
        snap.chat.last_mut().unwrap().text = format!("{long}first");
        let path = std::env::temp_dir().join(format!("ee-room-overflow-{}", std::process::id()));
        let file = path.with_file_name(format!("ee-room-overflow-{}-tiny-skia.sha256", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let matches = |snap: &WonInternetSnapshot| {
            let mut screen = WonRootScreen::new(Assets::synthetic(), snap.clone());
            if split {
                screen.split.x = -400;
            }
            let mut ui = simulator_at(&screen, size);
            ui.snapshot(&Theme::Dark).unwrap().matches_hash(&path).unwrap()
        };
        assert!(matches(&snap));
        snap.chat[0].text = "oldest".into();
        assert!(matches(&snap), "old lines are off screen at {size:?}");
        snap.chat.last_mut().unwrap().text = format!("{long}last");
        assert!(!matches(&snap), "the latest room message must be visible at {size:?}");
        std::fs::remove_file(file).unwrap();
    }
}
