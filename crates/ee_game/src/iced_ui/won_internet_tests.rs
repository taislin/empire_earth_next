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
    credits_text: String,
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
        texts: english(),
        active_tab: RootTab::Internet,
        sub_view: WonSubView::Login,
        host_sub_view: None,
        connection_status: ConnectionStatus::Connected,
        motd: "Welcome to Empire Earth Online (WON.net)!".into(),
        server_news: "Season 4 Ladder is live. Report bugs on the community tracker.".into(),
        username: "Caesar".into(),
        is_logged_in: false,
        is_moderator: false,
        tou_text: "1. Respect all players.".into(),
        credits_text: "Stainless Steel Studios".into(),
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
    assert_eq!(snap.texts, english());
    // what the lobby has not: nothing invented in its place
    assert!(snap.tou_text.is_empty());
    assert!(snap.credits_text.is_empty());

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
    assert_eq!(s.sub_view(), WonSubView::InternetLobby);
    assert!(s.snapshot().is_logged_in);

    // Logout returns to Login
    assert_eq!(s.update(Message::Logout), vec![WonInternetAction::Logout]);
    assert_eq!(s.sub_view(), WonSubView::Login);

    // Create Account validation + birthdate + newsletter + TOU gating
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

    // Fix password mismatch, but TOU is still not accepted
    s.update(Message::CreateConfirmPasswordChanged("pass1234".into()));
    assert!(s.update(Message::SubmitCreateAccount).is_empty());
    assert_eq!(s.create_account_form().error, Some(FormError::TermsNotAccepted));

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
    assert_eq!(check_name_and_password("   ", false, ""), Err(FormError::NameRequired));
    assert_eq!(check_name_and_password("Private", true, ""), Err(FormError::PasswordRequired));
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
    assert_eq!(t.error(FormError::TermsNotAccepted), t.tou_agree);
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
            Message::OpenTou,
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
        "won_login_tou",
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
        credits_text: String::new(),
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
    s.update(Message::ToggleTouAgreeCheck);
    assert_eq!(click_key(&s, SIZE_1024, "won_create_submit"), vec![Message::SubmitCreateAccount]);

    // a form error shows in the lobby's words
    s.update(Message::CreateUsernameChanged(String::new()));
    s.update(Message::SubmitCreateAccount);
    simulator_at(&s, SIZE_1024).find(t.username_desc.as_str()).expect("the user name's rule as the error");

    // Terms of Use dialog: GenericDialog (`Dialog2.png`) with AgreeCheck, Accept, Reject, Close
    s.update(Message::OpenTou);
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
    bare.update(Message::OpenTou);
    let mut ui = simulator_at(&bare, SIZE_1024);
    ui.find(t.tou_agree.as_str()).expect("the request to agree");

    // Credits dialog: GenericDialog (`Dialog2.png`) with Close button and close X
    s.update(Message::DeclineTou);
    s.update(Message::OpenCredits);
    let mut ui = simulator_at(&s, SIZE_1024);
    ui.find(t.credits_title.as_str()).expect("Credits title");
    ui.find("Stainless Steel Studios").expect("Credits body");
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
