//! The LAN and WON lobby screens' live hosts: what the iced screens (`lan_lobby`, `won_internet`, `won_dialogs`,
//! `won_staging`) read from the lobby (`ee_won_lobby`) and the actions they send back to it.

use ee_base::plat_ui::event::PlatInput;
use ee_iced::events::{self, KeyInput, TextInput};

use super::super::{won_dialogs, won_internet, ScreenId};
use super::{lobby_covered, LobbyState, ModalPumpState};

// ---- the lobby bridge: the WON lobby owns the UI thread while it is open and runs its own message loops (the
// lobby's, each modal dialog's), which never reach the game's window pump. The platform's wait filter stands in
// for the pump there: each wait of those loops runs `pump_begin` (the screen stack chosen, here the lobby's one
// screen; its snapshot read, its actions run), and while an iced screen covers the lobby, the events go through the
// screen stack's own routing (`offer_mouse` for buttons and the wheel, `deliver_key` for keys, text, the IME and a
// paste into the focused input), with one difference from a game screen: every key and text event is the screen's,
// as the lobby's windows under it are not drawn (the pointer's moves still go to them). A modal dialog of the
// lobby's own uncovers it: the stack is emptied, the lobby's frame shown again with the dialog, which gets the input.
//
// Why a filter and not the game's pump: the lobby's loops wait in `ee_base` (`PlatWindowWaitEvent`), which cannot
// call up into `ee_game`; the filter is that one call up, a function pointer set once when the lobby first opens
// (`OnceLock`, never changed after: no mutable state). The state it acts on is the screen stack's mailbox.

thread_local! {
    /// Active pump depth on the UI thread (outer loop = depth 0; nested `WonDialogs` modal loops = depth 1, 2, ...).
    static MODAL_PUMP: ModalPumpState = const { ModalPumpState::new() };
}

/// The lobby driver's pass (P3-6 step 3), from the game's pump while the lobby's window manager is driven: the
/// iced screens pumped (the screen stack chosen, its actions run, its frame drawn by the normal frame), then the
/// lobby's window manager over the events waiting now (`gamewin::drive`), as the pump at the lobby's current dialog
/// depth (a nested loop's waits inside it pump only a deeper dialog).
pub fn drive_lobby() {
    let depth = ee_won_lobby::lanview::dialog_depth();
    MODAL_PUMP.with(|pump| {
        pump.drive(depth, || {
            super::super::pump_begin();
            ee_won_gui::gamewin::drive();
        })
    });
}

/// Installs the lobby's wait filter (once; the lobby's loops are the platform wait's only callers).
pub fn install_lobby_filter() {
    ee_base::plat_ui::window::set_wait_filter(lobby_wait_filter);
}

/// The lobby's window manager has a modal dialog up (UI thread).
fn lobby_modal_open() -> bool {
    ee_won_gui::gamewin::modal_open()
}

/// The screens iced shows while the WON lobby is up (see [`super::choose_stack`]).
pub(in super::super) fn lobby_screens() -> Option<Vec<ScreenId>> {
    use ee_won_lobby::lanview::LobbyDialogKind;
    let shown = crate::won_glue::ee_app_won_lobby_state(1) && ee_won_lobby::lanview::is_open();
    let state = shown.then(|| {
        let dlg = ee_won_lobby::lanview::active_dialog();
        let internet_dialog =
            matches!(dlg.as_ref().map(|d| d.kind), Some(LobbyDialogKind::TermsOfUse | LobbyDialogKind::Credits));
        LobbyState {
            modal: lobby_modal_open(),
            iced_dialog: dlg.is_some() && !internet_dialog,
            internet_dialog,
            // the staging screen once the lobby shows its own (the game entered), not during a join's prompts
            in_game: ee_won_lobby::lanview::in_staging(),
            internet: ee_won_lobby::gameprv::ee_won_lobby_on_login_screen()
                || ee_won_lobby::lanview::on_internet_screen(),
            lan: ee_won_lobby::lanview::on_lan_screen(),
        }
    });
    super::choose_stack(state, ScreenId::is_enabled)
}

/// The platform wait's filter (UI thread): `None` as a wait begins, then each event; true takes the event.
fn lobby_wait_filter(event: Option<&PlatInput<'_>>) -> bool {
    let Some(input) = event else {
        use ee_won_lobby::lanview::LobbyDialogKind;
        let depth = ee_won_lobby::lanview::dialog_depth();
        let dlg = ee_won_lobby::lanview::active_dialog();
        let internet_dialog =
            matches!(dlg.as_ref().map(|d| d.kind), Some(LobbyDialogKind::TermsOfUse | LobbyDialogKind::Credits));
        let won_dialogs_on =
            ScreenId::WonDialogs.is_enabled() || (internet_dialog && ScreenId::WonInternet.is_enabled());
        let covered = lobby_covered();
        let modal = lobby_modal_open();
        MODAL_PUMP.with(|pump| {
            pump.on_wait(depth, won_dialogs_on, covered, modal, super::super::pump_begin, || {
                super::super::mailbox(|m| m.stack.clear())
            });
        });
        return false;
    };
    if !lobby_covered() {
        return false;
    }
    // the screen stack's routing (`offer`'s): buttons and the wheel by the screen's hit test; keys and text to the
    // screen, with its focused input's paste. Unlike over a game screen, every key is the screen's: the lobby's own
    // windows under it are not shown, so none of their (invisible) inputs may take one.
    let event = match *input {
        PlatInput::Mouse { event_type, button, wheel } => {
            return events::mouse_event(event_type, button, wheel).is_some_and(super::super::offer_mouse);
        }
        PlatInput::Key { event_type, virtual_key, modifiers, repeat } => {
            events::key_event(KeyInput { event_type, virtual_key, modifiers, repeat })
        }
        PlatInput::Text { event_type, text, cursor, length } => {
            events::text_event(TextInput { event_type, bytes: text, cursor, length })
        }
        PlatInput::Other { event_type } => {
            // the window's focus: the screen's too, and still the lobby's
            if let Some(event) = events::window_event(event_type) {
                super::super::deliver_key(event, false);
            }
            return false;
        }
    };
    let Some(event) = event else { return false };
    let focused = super::super::mailbox(|m| m.text_focused);
    super::super::deliver_key(event, focused);
    true
}

// ---- the screens' hosts

struct LiveWonInternetHost;

impl won_internet::WonInternetHost for LiveWonInternetHost {
    fn texts(&mut self) -> won_internet::Texts {
        won_internet::Texts::read(|r, n| ee_won_lobby::lobbystrings::strings().get(r, n).map(str::to_owned))
    }

    fn connection_status(&mut self) -> won_internet::ConnectionStatus {
        if ee_won_lobby::lanview::on_internet_screen() {
            won_internet::ConnectionStatus::Authenticated
        } else if ee_won_lobby::lanview::internet_init_failed() {
            won_internet::ConnectionStatus::Disconnected
        } else if ee_won_lobby::lanview::on_login_screen() {
            won_internet::ConnectionStatus::Connected
        } else {
            won_internet::ConnectionStatus::Disconnected
        }
    }

    // the announcements and the community news come from the WON servers (not wired yet: none)
    fn motd(&mut self) -> String {
        String::new()
    }

    fn server_news(&mut self) -> String {
        String::new()
    }

    fn username(&mut self) -> String {
        ee_won_lobby::gameprv::lan_player_name()
    }

    fn is_logged_in(&mut self) -> bool {
        ee_won_lobby::lanview::on_internet_screen()
    }

    fn is_moderator(&mut self) -> bool {
        ee_won_lobby::lanview::internet_is_moderator()
    }

    // the terms of use and the credits are the servers' too (none yet: the screen shows the lobby's request to
    // agree to the terms)
    fn tou_text(&mut self) -> String {
        String::new()
    }

    fn credits_text(&mut self) -> String {
        String::new()
    }

    fn rooms(&mut self) -> Vec<won_internet::WonRoomRow> {
        Vec::new()
    }

    fn games(&mut self) -> Vec<won_internet::WonGameRow> {
        Vec::new()
    }

    fn players(&mut self) -> Vec<won_internet::WonPlayerRow> {
        ee_won_lobby::lanview::internet_players()
            .into_iter()
            .map(|c| won_internet::WonPlayerRow {
                id: c.id.0,
                name: c.name,
                is_friend: false,
                is_muted: false,
                is_ignored: false,
                is_moderator: false,
                is_local: c.is_me,
            })
            .collect()
    }

    fn bad_users(&mut self) -> Vec<won_internet::BadUserEntry> {
        Vec::new()
    }

    fn chat_log(&mut self) -> Vec<won_internet::WonChatEntry> {
        Vec::new()
    }

    fn active_sub_view(&mut self) -> Option<won_internet::WonSubView> {
        use ee_won_lobby::lanview::LobbyDialogKind;
        if let Some(d) = ee_won_lobby::lanview::active_dialog() {
            match d.kind {
                LobbyDialogKind::TermsOfUse => return Some(won_internet::WonSubView::TermsOfUse),
                LobbyDialogKind::Credits => return Some(won_internet::WonSubView::Credits),
                _ => {}
            }
        }
        if ee_won_lobby::lanview::on_internet_screen() {
            Some(won_internet::WonSubView::InternetLobby)
        } else if ee_won_lobby::lanview::internet_on_create_account() {
            Some(won_internet::WonSubView::CreateAccount)
        } else {
            Some(won_internet::WonSubView::Login)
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
        won_internet::Action::RetryInit => {
            ee_won_lobby::lanview::internet_retry_init();
        }
        won_internet::Action::RefreshGames => ee_won_lobby::lanview::internet_refresh_games(),
        won_internet::Action::HostGame => ee_won_lobby::gameprv::lan_host_game(),
        won_internet::Action::Logout => ee_won_lobby::lanview::internet_logout(),
        won_internet::Action::SelectRootTab(won_internet::RootTab::Lan) => ee_won_lobby::lanview::show_lan_screen(),
        won_internet::Action::OpenCreateAccount => ee_won_lobby::lanview::open_create_account(),
        won_internet::Action::OpenTou => ee_won_lobby::lanview::open_tou(),
        won_internet::Action::OpenCredits => ee_won_lobby::lanview::open_credits(),
        won_internet::Action::AcceptTou => ee_won_lobby::lanview::end_dialog(true),
        won_internet::Action::DeclineTou | won_internet::Action::CloseCredits => {
            ee_won_lobby::lanview::end_dialog(false);
        }
        won_internet::Action::SelectRootTab(_)
        | won_internet::Action::OpenOptions
        | won_internet::Action::Login { .. }
        | won_internet::Action::CreateAccount { .. }
        | won_internet::Action::JoinRoom { .. }
        | won_internet::Action::CreateRoom { .. }
        | won_internet::Action::JoinGame { .. }
        | won_internet::Action::SendRoomChat(_)
        | won_internet::Action::SendWhisper { .. }
        | won_internet::Action::AddFriend(_)
        | won_internet::Action::ToggleIgnore { .. }
        | won_internet::Action::AdminAction { .. }
        | won_internet::Action::RemoveBadUser(_) => {}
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
        // the adapter dialog's Activate: its row selected in the lobby's list, the dialog ended with OK (the lobby
        // then takes the selected adapter)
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
