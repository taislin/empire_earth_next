//! The WON / LAN lobby's actions (lane P3-6), run outside the UI's lock by `won::dispatch_*` (they may enter the
//! lobby's modal loops: a confirmation, the join's wait).

use super::ScreenAction;
use crate::iced_ui::{lan_lobby, won_dialogs, won_internet, won_staging};

/// A lobby screen's action.
#[derive(Debug, PartialEq)]
pub(crate) enum LobbyAction {
    LanLobby(lan_lobby::Action),
    WonInternet(won_internet::Action),
    WonDialogs(won_dialogs::Action),
    WonStaging(won_staging::Action),
}

impl LobbyAction {
    pub(super) fn plays_click_sound(&self) -> bool {
        matches!(
            self,
            LobbyAction::WonInternet(
                won_internet::Action::SelectRootTab(_)
                    | won_internet::Action::OpenOptions
                    | won_internet::Action::BackToMainMenu
                    | won_internet::Action::Login { .. }
                    | won_internet::Action::CreateAccount { .. }
                    | won_internet::Action::AcceptTou
                    | won_internet::Action::DeclineTou
                    | won_internet::Action::CreateRoom { .. }
                    | won_internet::Action::JoinGame { .. }
                    | won_internet::Action::QuickPlay(_)
                    | won_internet::Action::HostGame
                    | won_internet::Action::RefreshGames
                    | won_internet::Action::Logout
            ) | LobbyAction::WonDialogs(
                won_dialogs::Action::CreateGame(_)
                    | won_dialogs::Action::DirectConnect { .. }
                    | won_dialogs::Action::SetLanName(_)
                    | won_dialogs::Action::SetLanPort(_)
                    | won_dialogs::Action::SubmitPassword(_)
                    | won_dialogs::Action::AddFriend(_)
                    | won_dialogs::Action::SelectNetworkAdapter(_)
                    | won_dialogs::Action::AbortLaunch
                    | won_dialogs::Action::LeaveGame
                    | won_dialogs::Action::LoadSavedGame { .. }
                    | won_dialogs::Action::DeleteSavedGame { .. }
                    | won_dialogs::Action::CancelStatus
                    | won_dialogs::Action::ConfirmAccepted
                    | won_dialogs::Action::RetryLobby
                    | won_dialogs::Action::DismissDialog
            ) | LobbyAction::WonStaging(
                won_staging::Action::LaunchGame
                    | won_staging::Action::LeaveGame
                    | won_staging::Action::SetReady(_)
                    | won_staging::Action::KickPlayer { .. }
            )
        )
    }
}

pub(crate) fn lan_lobby(screen: &mut lan_lobby::LanLobbyScreen, message: lan_lobby::Message) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(LobbyAction::LanLobby))
}

pub(crate) fn won_internet(
    screen: &mut won_internet::WonRootScreen,
    message: won_internet::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(LobbyAction::WonInternet))
}

pub(crate) fn won_dialogs(
    screen: &mut won_dialogs::WonDialogsScreen,
    message: won_dialogs::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(LobbyAction::WonDialogs))
}

pub(crate) fn won_staging(
    screen: &mut won_staging::WonStagingScreen,
    message: won_staging::Message,
) -> Vec<ScreenAction> {
    super::sent(screen.update(message).into_iter().map(LobbyAction::WonStaging))
}
