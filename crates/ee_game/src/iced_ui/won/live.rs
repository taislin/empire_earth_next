//! The LAN and WON lobby screens' live hosts: what the iced screens (`lan_lobby`, `won_internet`, `won_dialogs`,
//! `won_staging`) read from the lobby (`ee_won_lobby`) and the actions they send back to it.

use ee_base::plat_ui::event::{PlatInputEvent, PlatKeyData, PlatMouseData, PlatTextData};
use ee_iced::events::{self, KeyInput, TextInput};
use ee_won_lobby::lobbyrun;

use super::super::{won_dialogs, won_internet, ScreenId};
use super::{lobby_covered, LobbyState};

// The game pump offers platform events to the current screen. An open prompt
// shields the underlying screen until the graphics thread has installed its layer.

/// A platform event the game's pump read while the lobby is driven: its header and its union's members.
pub struct PumpedEvent<'a> {
    pub input: &'a PlatInputEvent,
    pub key: &'a PlatKeyData,
    pub mouse: &'a PlatMouseData,
    pub text: &'a PlatTextData,
}

/// Return true for a game-window event the main UI still needs to handle.
pub fn drive_lobby(event: Option<PumpedEvent<'_>>) -> bool {
    use ee_base::plat_ui::event::*;
    use ee_won_lobby::lanview::LobbyDialogKind;
    if let Some(e) = &event {
        lobbyrun::observe_input(e.input, e.key.modifiers);
    }
    super::super::pump_begin();
    let dialog = ee_won_lobby::lanview::active_dialog_kind();
    let owner = match dialog {
        Some(LobbyDialogKind::TermsOfUse | LobbyDialogKind::Credits) => ScreenId::WonInternet,
        _ => ScreenId::WonDialogs,
    };
    let forward = event
        .filter(|e| {
            if dialog.is_some() && super::dialog_input(e.input.event_type) {
                if super::super::mailbox(|m| m.stack.last() == Some(&owner)) {
                    offer_lobby(e);
                }
                return false;
            }
            !offer_lobby(e)
        })
        .is_some_and(|e| {
            matches!(
                e.input.event_type,
                PLAT_EVENT_FOCUS_GAINED
                    | PLAT_EVENT_FOCUS_LOST
                    | PLAT_EVENT_CLOSE
                    | PLAT_EVENT_QUIT
                    | PLAT_EVENT_EXPOSED
                    | PLAT_EVENT_RESIZED
                    | PLAT_EVENT_MINIMIZED
                    | PLAT_EVENT_RESTORED
                    | PLAT_EVENT_KEY_DOWN
                    | PLAT_EVENT_KEY_UP
            )
        });
    lobbyrun::dispatch();
    super::banner::update(ee_won_lobby::lanview::promotion());
    forward
}

/// The screens iced shows while the WON lobby is up (see [`super::choose_stack`]).
pub(in super::super) fn lobby_screens() -> Option<Vec<ScreenId>> {
    use ee_won_lobby::lanview::LobbyDialogKind;
    // A failed initialization has no lobby singleton or base screen.
    if ee_won_lobby::lanview::active_dialog_kind() == Some(LobbyDialogKind::StartupError) {
        return Some(vec![ScreenId::WonDialogs]);
    }
    let shown = crate::won_glue::ee_app_won_lobby_state(1) && ee_won_lobby::lanview::is_open();
    let state = shown.then(|| {
        let dlg = ee_won_lobby::lanview::active_dialog_kind();
        let internet_dialog = matches!(dlg, Some(LobbyDialogKind::TermsOfUse | LobbyDialogKind::Credits));
        LobbyState {
            iced_dialog: dlg.is_some() && !internet_dialog,
            internet_dialog,
            // the staging screen once the lobby shows its own (the game entered), not during a join's prompts
            in_game: ee_won_lobby::lanview::in_staging() && ee_won_lobby::lanview::staging_browser().is_none(),
            internet: ee_won_lobby::gameprv::ee_won_lobby_on_login_screen()
                || ee_won_lobby::lanview::on_internet_screen(),
            lan: ee_won_lobby::lanview::on_lan_screen(),
        }
    });
    super::choose_stack(state)
}

/// A pumped event offered to the iced screens over the lobby: true when one took it.
fn offer_lobby(e: &PumpedEvent<'_>) -> bool {
    if !lobby_covered() {
        return false;
    }
    let event_type = e.input.event_type;
    if let Some(event) = events::mouse_event(event_type, e.mouse.button, e.mouse.wheel) {
        return super::super::offer_mouse(event);
    }
    let key =
        KeyInput { event_type, virtual_key: e.key.virtual_key, modifiers: e.key.modifiers, repeat: e.key.repeat != 0 };
    let event = events::key_event(key).or_else(|| {
        events::text_event(TextInput { event_type, bytes: &e.text.text, cursor: e.text.cursor, length: e.text.length })
    });
    let Some(event) = event else {
        // the window's focus: the screen's too, and still the lobby's
        if let Some(event) = events::window_event(event_type) {
            super::super::deliver_key(event, false);
        }
        return false;
    };
    let focused = super::super::mailbox(|m| m.text_focused);
    super::super::deliver_key(event, focused);
    true
}

// ---- the screens' hosts

struct LiveWonInternetHost;

impl won_internet::WonInternetHost for LiveWonInternetHost {
    fn staging_tab(&mut self) -> Option<ee_won_lobby::lanview::InternetTab> {
        match ee_won_lobby::lanview::staging_browser() {
            Some(ee_won_lobby::lanview::StagingBrowser::Internet(tab)) => Some(tab),
            _ => None,
        }
    }

    fn texts(&mut self) -> won_internet::Texts {
        let mut texts =
            won_internet::Texts::read(|r, n| ee_won_lobby::lobbystrings::strings().get(r, n).map(str::to_owned));
        if ee_won_lobby::lanview::internet_init_failed() {
            let detail = ee_won_lobby::gameprv::init_detail();
            if !detail.is_empty() {
                texts.init_failed_desc = detail;
            }
        }
        texts.server_labels.restore_presets(ee_won_lobby::server_filter::presets());
        texts
    }

    fn init_warning(&mut self) -> Option<ee_won_lobby::lanview::InitWarning> {
        ee_won_lobby::lanview::internet_init_warning()
    }

    fn connection_status(&mut self) -> won_internet::ConnectionStatus {
        if ee_won_lobby::lanview::on_internet_screen() {
            won_internet::ConnectionStatus::Authenticated
        } else if ee_won_lobby::lanview::internet_init_failed() {
            won_internet::ConnectionStatus::Disconnected
        } else if ee_won_lobby::lanview::on_login_screen() {
            if ee_won_lobby::gameprv::login_enabled() {
                won_internet::ConnectionStatus::Connected
            } else {
                won_internet::ConnectionStatus::Connecting
            }
        } else {
            won_internet::ConnectionStatus::Disconnected
        }
    }

    fn motd(&mut self) -> String {
        ee_won_lobby::gameprv::message_of_the_day()
    }

    fn login_help(&mut self) -> std::sync::Arc<str> {
        ee_won_lobby::gameprv::login_help()
    }

    // Show initialization diagnostics until the session has a server feed.
    fn server_news(&mut self) -> String {
        ee_won_lobby::gameprv::init_detail()
    }

    fn login_names(&mut self) -> ee_won_lobby::lanview::LoginNames {
        ee_won_lobby::lanview::login_names()
    }

    fn username(&mut self) -> String {
        if ee_won_lobby::lanview::on_internet_screen() {
            ee_won_lobby::lanview::internet_user_name()
        } else {
            ee_won_lobby::gameprv::lan_player_name()
        }
    }

    fn documents(&mut self) -> std::sync::Arc<ee_won_lobby::lanview::InternetDocuments> {
        ee_won_lobby::lanview::internet_documents()
    }
    fn settings(&mut self) -> won_internet::options::Settings {
        use ee_won_lobby::lanview;
        won_internet::options::Settings {
            common: lanview::lobby_options(),
            internet: lanview::internet_option_flags().map(|(_, v)| v),
            account: lanview::account_profile(),
        }
    }

    fn prefers_quick_play(&mut self) -> bool {
        ee_won_lobby::lanview::internet_prefers_quick_play()
    }

    fn is_logged_in(&mut self) -> bool {
        ee_won_lobby::lanview::on_internet_screen()
    }

    fn is_moderator(&mut self) -> bool {
        ee_won_lobby::lanview::internet_is_moderator()
    }

    fn tou_text(&mut self) -> String {
        ee_won_lobby::lanview::active_dialog_details(ee_won_lobby::lanview::LobbyDialogKind::TermsOfUse)
    }

    fn credits(&mut self) -> Vec<ee_won_lobby::lanview::CreditLine> {
        ee_won_lobby::lanview::active_credits()
    }

    fn current_room(&mut self) -> Option<ee_won_lobby::lanview::RoomId> {
        ee_won_lobby::lanview::internet_current_room()
    }

    fn rooms(&mut self) -> Vec<won_internet::WonRoomRow> {
        ee_won_lobby::lanview::internet_rooms()
            .into_iter()
            .map(|room| won_internet::WonRoomRow {
                id: room.id,
                name: room.name,
                user_count: room.users,
                max_users: room.capacity,
                has_password: room.password,
            })
            .collect()
    }

    fn pending_pings(&mut self) -> usize {
        ee_won_lobby::lanview::server::pending_pings()
    }

    fn games(&mut self) -> Vec<won_internet::WonGameRow> {
        use won_internet::GameStatus;
        ee_won_lobby::lanview::internet_games()
            .into_iter()
            .map(|g| won_internet::WonGameRow {
                details: g.details,
                starting_epoch: g.options.map(|o| super::lan::starting_epoch_text(&o)).unwrap_or_default(),
                map_type: g.options.map(|o| super::lan::map_type_text(&o)).unwrap_or_default(),
                id: g.id.into(),
                name: g.name,
                host: g.host,
                players: g.players,
                max_players: g.capacity,
                skill_level: g.skill,
                status: if g.in_progress {
                    GameStatus::InProgress
                } else if g.capacity > 0 && g.players >= g.capacity {
                    GameStatus::Full
                } else {
                    GameStatus::Open
                },
                ping_ms: g.ping,
                join_allowed: g.join_allowed,
                has_password: g.password,
            })
            .collect()
    }

    fn friends(&mut self) -> Vec<ee_won_lobby::lanview::InternetFriend> {
        ee_won_lobby::lanview::internet_friends()
    }

    fn players(&mut self) -> Vec<won_internet::WonPlayerRow> {
        ee_won_lobby::lanview::internet_players()
            .into_iter()
            .map(|c| won_internet::WonPlayerRow {
                options: c.options,
                id: c.id.0,
                name: c.name,
                is_friend: c.friend,
                is_muted: c.muted,
                is_ignored: c.ignored,
                is_moderator: c.moderator,
                is_local: c.is_me,
            })
            .collect()
    }

    fn bad_users(&mut self) -> Vec<won_internet::BadUserEntry> {
        ee_won_lobby::lanview::internet_restrictions()
    }

    fn reply_target(&mut self) -> Option<ee_won_lobby::lanview::WhisperTarget> {
        ee_won_lobby::lanview::reply_target()
    }

    fn chat_log(&mut self) -> Vec<won_internet::WonChatEntry> {
        use ee_won_lobby::lanview::InternetChatChannel::*;
        use won_internet::ChatChannel;
        ee_won_lobby::lanview::internet_chat_lines()
            .into_iter()
            .map(|line| {
                let (channel, recipient) = match line.channel {
                    Room => (ChatChannel::Room, None),
                    Emote => (ChatChannel::Emote, None),
                    System => (ChatChannel::System, None),
                    IncomingWhisper => (ChatChannel::Whisper, None),
                    OutgoingWhisper(name) => (ChatChannel::Whisper, Some(name)),
                };
                won_internet::WonChatEntry {
                    channel,
                    recipient,
                    sender: line.sender,
                    text: line.text,
                    timestamp: String::new(),
                }
            })
            .collect()
    }

    fn routing_prompt(&mut self) -> Option<(u64, ee_won_lobby::lanview::InternetPrompt)> {
        ee_won_lobby::lanview::internet_prompt()
    }

    fn active_sub_view(&mut self) -> Option<won_internet::WonSubView> {
        use ee_won_lobby::lanview::LobbyDialogKind;
        if let Some(kind) = ee_won_lobby::lanview::active_dialog_kind() {
            match kind {
                LobbyDialogKind::TermsOfUse => return Some(won_internet::WonSubView::TermsOfUse),
                LobbyDialogKind::Credits => return Some(won_internet::WonSubView::Credits),
                _ => {}
            }
        }
        if ee_won_lobby::lanview::on_internet_screen() {
            Some(won_internet::WonSubView::InternetLobby)
        } else {
            use ee_won_lobby::{gameprv::LoginPage, lanview::AccountHelp};
            Some(match ee_won_lobby::gameprv::login_page() {
                LoginPage::Help => won_internet::WonSubView::LoginHelp,
                LoginPage::Announcements => won_internet::WonSubView::Login,
                LoginPage::CreateAccount => won_internet::WonSubView::CreateAccount,
                LoginPage::LostPassword => won_internet::WonSubView::AccountHelp(AccountHelp::Password),
                LoginPage::LostUsername => won_internet::WonSubView::AccountHelp(AccountHelp::Username),
            })
        }
    }
}

struct LiveWonDialogsHost;

impl won_dialogs::WonDialogsHost for LiveWonDialogsHost {
    fn texts(&mut self) -> won_dialogs::Texts {
        won_dialogs::Texts::read(|r, n| ee_won_lobby::lobbystrings::strings().get(r, n).map(str::to_owned))
    }

    fn active_dialog(&mut self) -> Option<won_dialogs::WonDialog> {
        let d = ee_won_lobby::lanview::active_dialog()?;
        Some(match d.kind {
            ee_won_lobby::lanview::LobbyDialogKind::StartupError => {
                let ok = ee_won_lobby::lobbystrings::strings()
                    .get("LobbyGlobal", "OK")
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Ok");
                won_dialogs::WonDialog::StartupError(won_dialogs::StartupError {
                    title: d.title,
                    details: d.details,
                    ok: ok.to_owned(),
                })
            }
            ee_won_lobby::lanview::LobbyDialogKind::MessageBox => {
                won_dialogs::WonDialog::Error(won_dialogs::ErrorScreen::new(d.title, d.details, false))
            }
            ee_won_lobby::lanview::LobbyDialogKind::YesNo => {
                // the lobby's question (lobbyops YesNo) is its OkCancelDialog: OK and Cancel
                won_dialogs::WonDialog::Confirm(won_dialogs::ConfirmDialog::ok_cancel(d.title, d.details))
            }
            ee_won_lobby::lanview::LobbyDialogKind::StatusWait { cancelable } => {
                won_dialogs::WonDialog::Status(won_dialogs::StatusDialog::new(d.title, d.details, cancelable))
            }
            ee_won_lobby::lanview::LobbyDialogKind::AddFriend => {
                won_dialogs::WonDialog::AddFriend(won_dialogs::AddFriendDialog::new())
            }
            ee_won_lobby::lanview::LobbyDialogKind::Password => {
                won_dialogs::WonDialog::Password(won_dialogs::PasswordDialog::new(d.details))
            }
            // the lobby's LAN name and port dialogs (Options -> Add, Change): the name starts empty, as the lobby's
            ee_won_lobby::lanview::LobbyDialogKind::LanName => {
                won_dialogs::WonDialog::LanName(won_dialogs::LanNameDialog::new(String::new()))
            }
            ee_won_lobby::lanview::LobbyDialogKind::LanPort => {
                let (lan, game) = ee_won_lobby::lanview::lan_port_dialog_ports();
                won_dialogs::WonDialog::LanPort(won_dialogs::LanPortDialog::new(lan, game))
            }
            // the lobby's adapter, connect and file dialogs: their rows read from the lobby's own lists
            ee_won_lobby::lanview::LobbyDialogKind::ChooseAdapter => {
                let (rows, selected) = ee_won_lobby::lanview::adapter_dialog()?;
                let adapters = rows
                    .into_iter()
                    .map(|r| won_dialogs::NetworkAdapterEntry { host: r.host, name: r.name, ip_text: r.address })
                    .collect();
                won_dialogs::WonDialog::ChooseNetworkAdapter(won_dialogs::ChooseNetworkAdapterDialog::from_lobby(
                    adapters, selected,
                ))
            }
            ee_won_lobby::lanview::LobbyDialogKind::ConnectWait => {
                use ee_won_lobby::lanview::ConnectLine;
                let (is_host, rows) = ee_won_lobby::lanview::connect_dialog()?;
                let players = rows
                    .into_iter()
                    .map(|r| won_dialogs::ConnectPlayerRow {
                        slot: r.slot,
                        name: r.name,
                        ping_ms: None,
                        state: match r.line {
                            ConnectLine::Ready => won_dialogs::ConnectPlayerState::Connected,
                            ConnectLine::Searching => won_dialogs::ConnectPlayerState::Connecting,
                            ConnectLine::Failed => won_dialogs::ConnectPlayerState::Failed,
                        },
                    })
                    .collect();
                won_dialogs::WonDialog::ConnectWait(won_dialogs::ConnectWaitDialog::new(
                    String::new(),
                    is_host,
                    players,
                ))
            }
            ee_won_lobby::lanview::LobbyDialogKind::LobbyFile => {
                let (names, selected) = ee_won_lobby::lanview::file_dialog()?;
                won_dialogs::WonDialog::LobbyFile(won_dialogs::LobbyFileDialog::from_lobby(names, selected))
            }
            ee_won_lobby::lanview::LobbyDialogKind::CreateGame { internet } => won_dialogs::WonDialog::CreateGame {
                internet,
                form: ee_won_lobby::lanview::create_game_defaults(internet),
            },
            // Direct Connect -> Add: both inputs start empty, as the dialog's Reset leaves them
            ee_won_lobby::lanview::LobbyDialogKind::DirectConnect => {
                won_dialogs::WonDialog::DirectConnect(won_dialogs::DirectConnectDialog::new())
            }
            ee_won_lobby::lanview::LobbyDialogKind::TermsOfUse | ee_won_lobby::lanview::LobbyDialogKind::Credits => {
                return None;
            }
        })
    }
}

pub(in super::super) fn read_won_internet_snapshot() -> won_internet::Snapshot {
    won_internet::Snapshot::read(&mut LiveWonInternetHost)
}

pub(in super::super) fn dispatch_won_internet_action(action: won_internet::Action) {
    match action {
        won_internet::Action::BackToMainMenu => ee_won_lobby::lanview::exit_lobby(),
        won_internet::Action::IgnoreInit(warning) => {
            ee_won_lobby::lanview::internet_ignore_warning(warning);
        }
        won_internet::Action::RetryInit => {
            ee_won_lobby::lanview::internet_retry_init();
        }
        won_internet::Action::PreviewServer { id, name } => ee_won_lobby::lanview::internet_preview_server(id, &name),
        won_internet::Action::RefreshRooms => ee_won_lobby::lanview::internet_refresh_rooms(),
        won_internet::Action::StopRefresh => ee_won_lobby::lanview::server::stop_refresh(),
        won_internet::Action::RefreshGames => ee_won_lobby::lanview::internet_refresh_games(),
        won_internet::Action::QuickPlay(skill) => ee_won_lobby::lanview::internet_quick_play(skill),
        won_internet::Action::ReturnToGame => ee_won_lobby::lanview::show_staging_browser(None),
        won_internet::Action::HostGame if ee_won_lobby::lanview::in_staging() => (),
        won_internet::Action::HostGame => ee_won_lobby::gameprv::lan_host_game(),
        won_internet::Action::Logout => ee_won_lobby::lanview::internet_logout(),
        won_internet::Action::SelectRootTab(tab) => {
            use ee_won_lobby::lanview::{self, LanTab};
            match tab {
                won_internet::RootTab::Internet => lanview::return_to_internet(),
                won_internet::RootTab::Lan => lanview::open_lan_tab(LanTab::Lan),
                won_internet::RootTab::DirectConnect => lanview::open_lan_tab(LanTab::DirectConnect),
            }
        }
        won_internet::Action::ReloadDocuments => ee_won_lobby::lanview::reload_internet_documents(),
        won_internet::Action::Settings(change) => change.apply(),
        won_internet::Action::OpenOptions => {
            ee_won_lobby::lanview::open_lan_tab(ee_won_lobby::lanview::LanTab::Options)
        }
        won_internet::Action::OpenAccountHelp(kind) => kind.open(),
        won_internet::Action::RequestHelp(kind, input) => {
            ee_won_lobby::lanview::submit_account(ee_won_lobby::lanview::AccountRequest::Help(kind, &input));
        }
        won_internet::Action::OpenCreateAccount => ee_won_lobby::lanview::open_create_account(),
        won_internet::Action::OpenLoginHelp => ee_won_lobby::lanview::open_login_help(),
        won_internet::Action::OpenCredits => ee_won_lobby::lanview::open_credits(),
        won_internet::Action::AcceptTou => ee_won_lobby::lanview::end_dialog(true),
        won_internet::Action::DeclineTou | won_internet::Action::CloseCredits => {
            ee_won_lobby::lanview::end_dialog(false);
        }
        won_internet::Action::Login { username, password, remember_password } => {
            ee_won_lobby::lanview::submit_account(ee_won_lobby::lanview::AccountRequest::Login {
                username: &username,
                password: &password,
                remember: remember_password,
            })
        }
        won_internet::Action::CreateAccount { username, password, email, month, day, year, newsletter } => {
            ee_won_lobby::lanview::submit_account(ee_won_lobby::lanview::AccountRequest::Create {
                username: &username,
                password: &password,
                email: &email,
                month,
                day,
                year,
                newsletter,
            })
        }
        won_internet::Action::Preset(change) => change.apply(),
        won_internet::Action::Inspect(target, request) => {
            ee_won_lobby::lanview::server::request(target.server, &target.name, request)
        }
        won_internet::Action::JoinGame { game_id, game_name } => {
            ee_won_lobby::lanview::internet_join_game(game_id, &game_name)
        }
        won_internet::Action::CreateRoom { name, password } => {
            ee_won_lobby::lanview::internet_create_room(&name, password.as_deref())
        }
        won_internet::Action::JoinRoom { room_id, room_name } => {
            ee_won_lobby::lanview::internet_join_room(room_id, &room_name)
        }
        won_internet::Action::PlayerMenu { target, command } => ee_won_lobby::lanview::internet_player_action(
            ee_won_lobby::lanview::ClientId(target.id),
            &target.name,
            target.user_id,
            ee_won_lobby::lanview::InternetPlayerAction::Menu { user_id: target.user_id, command },
        ),
        won_internet::Action::Friend(action) => ee_won_lobby::lanview::internet_friend_action(action),
        won_internet::Action::AddFriend(target) => ee_won_lobby::lanview::internet_player_action(
            ee_won_lobby::lanview::ClientId(target.id),
            &target.name,
            target.user_id,
            ee_won_lobby::lanview::InternetPlayerAction::AddFriend,
        ),
        won_internet::Action::ToggleIgnore { target, ignored } => ee_won_lobby::lanview::internet_player_action(
            ee_won_lobby::lanview::ClientId(target.id),
            &target.name,
            target.user_id,
            ee_won_lobby::lanview::InternetPlayerAction::Ignore(ignored),
        ),
        won_internet::Action::Reply { target, text } => ee_won_lobby::lanview::reply_to_whisper(&target, &text),
        won_internet::Action::ChatCommand(line) => {
            ee_won_lobby::lanview::chat_command(ee_won_lobby::lanview::ChatField::Room, &line)
        }
        won_internet::Action::ClearChat => ee_won_lobby::lanview::clear_room_chat(),
        won_internet::Action::SendRoomChat(text) => ee_won_lobby::lanview::internet_send_chat(&text, None),
        won_internet::Action::SendWhisper { target, text } => {
            ee_won_lobby::lanview::internet_send_chat(&text, Some(&target))
        }
        won_internet::Action::AdminAction { kind, target, duration_mins, comment } => {
            use ee_won_lobby::lanview::{self, Moderation, ModerationKind};
            use won_internet::AdminActionKind;
            let kind = match kind {
                AdminActionKind::Warn => ModerationKind::Warn,
                AdminActionKind::Kick => ModerationKind::Kick,
                AdminActionKind::Ban => ModerationKind::Ban,
                AdminActionKind::Mute => ModerationKind::Mute,
                AdminActionKind::Unmute => ModerationKind::Unmute,
            };
            lanview::internet_player_action(
                lanview::ClientId(target.id),
                &target.name,
                target.user_id,
                lanview::InternetPlayerAction::Moderate(Moderation { kind, duration_mins, comment }),
            );
        }
        won_internet::Action::RefreshBadUsers => ee_won_lobby::lanview::internet_refresh_restrictions(),
        won_internet::Action::RemoveBadUser(key) => ee_won_lobby::lanview::internet_remove_restriction(key),
    }
}

pub(in super::super) fn read_won_dialogs_snapshot() -> Option<won_dialogs::Snapshot> {
    won_dialogs::Snapshot::read(&mut LiveWonDialogsHost)
}

pub(in super::super) fn dispatch_won_dialogs_action(action: won_dialogs::Action) {
    match action {
        // the lobby's LAN name dialog takes it (its OK saves it); without one, the name is set directly
        won_dialogs::Action::SetLanName(name) => {
            if !ee_won_lobby::lanview::submit_lan_name(&name) {
                ee_won_lobby::gameprv::lan_set_player_name(&name);
            }
        }
        won_dialogs::Action::SetLanPort(port) => {
            ee_won_lobby::lanview::submit_lan_port(port);
        }
        won_dialogs::Action::LeaveGame => ee_won_lobby::gameprv::lan_leave_game(),
        won_dialogs::Action::ConfirmAccepted => ee_won_lobby::lanview::end_dialog(true),
        won_dialogs::Action::CancelStatus | won_dialogs::Action::DismissDialog => {
            ee_won_lobby::lanview::end_dialog(false);
        }
        won_dialogs::Action::AddFriend(name) => {
            ee_won_lobby::lanview::submit_add_friend(&name);
        }
        won_dialogs::Action::SubmitPassword(password) => {
            ee_won_lobby::lanview::submit_password(&password);
        }
        won_dialogs::Action::SelectNetworkAdapter(host) => {
            ee_won_lobby::lanview::activate_adapter(host);
        }
        // the connect dialog's one button (Abort Launch / Leave Game) ends it cancelled, as the lobby's does
        won_dialogs::Action::AbortLaunch => ee_won_lobby::lanview::end_dialog(false),
        won_dialogs::Action::LoadSavedGame { index } => {
            ee_won_lobby::lanview::load_saved_game(index);
        }
        won_dialogs::Action::DeleteSavedGame { index } => {
            ee_won_lobby::lanview::delete_saved_game(index);
        }
        won_dialogs::Action::CreateGame(form) => {
            ee_won_lobby::lanview::submit_create_game(form);
        }
        // the Direct Connect dialog's Add: its name and address into the lobby's dialog, which adds the game
        won_dialogs::Action::DirectConnect { name, address } => {
            ee_won_lobby::lanview::submit_direct_connect(&name, &address);
        }
        // the init failure's Retry: InitFailedCtrl's RetryButton (the WON start again)
        won_dialogs::Action::RetryLobby => {
            ee_won_lobby::lanview::internet_retry_init();
        }
    }
}
