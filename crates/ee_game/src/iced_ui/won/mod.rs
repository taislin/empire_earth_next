//! The WON lobby's iced screens (`lan_lobby`, `won_internet`, `won_dialogs`, `won_staging`) in the game: which
//! one stands in for the lobby's windows, the game pump, and the
//! live hosts over `ee_won_lobby` (`live.rs`).

use super::ScreenId;

mod banner;
pub(crate) mod browser;
pub(super) mod chat;
pub(crate) mod fonts;
pub(super) mod layout;
pub(super) mod server_details;
pub(super) mod server_list;
pub(super) mod skin;

#[cfg(not(test))]
mod lan;
#[cfg(not(test))]
mod live;
#[cfg(not(test))]
mod staging;
#[cfg(not(test))]
pub(super) use lan::{dispatch_lan_lobby_action, read_lan_lobby_snapshot};
#[cfg(not(test))]
pub(super) use live::*;
#[cfg(not(test))]
pub use live::{drive_lobby, PumpedEvent};
#[cfg(not(test))]
pub(super) use staging::{dispatch_won_staging_action, read_won_staging_snapshot};

/// The iced screens that stand in for the lobby's windows (the dialogs and staging are no toolkit form).
pub(super) fn is_lobby_screen(screen: ScreenId) -> bool {
    matches!(screen, ScreenId::LanLobby | ScreenId::WonInternet | ScreenId::WonDialogs | ScreenId::WonStaging)
}

/// An iced screen covers the WON lobby (the top of the screen stack is one of its screens): the graphics thread
/// draws it in place of the lobby's frame (any thread).
pub fn lobby_covered() -> bool {
    super::mailbox(|m| m.stack.last().is_some_and(|&s| is_lobby_screen(s)))
}

/// What the lobby shows (read on the UI thread).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct LobbyState {
    /// The top prompt belongs to the dedicated dialog screen.
    pub iced_dialog: bool,
    /// an active `AccountLogic` modal dialog (`TOUDialog`, `CreditsDialog`) rendered inside `WonInternet`
    pub internet_dialog: bool,
    /// this player is in a game (hosting or joined): the staging room
    pub in_game: bool,
    /// the Internet screens (the login or the rooms)
    pub internet: bool,
    /// the LAN screen
    pub lan: bool,
}

/// The lobby owns the stack while open. A prompt can appear before a base screen is ready.
pub(super) fn choose_stack(state: Option<LobbyState>) -> Option<Vec<ScreenId>> {
    let state = state?;
    let base = if state.in_game {
        Some(ScreenId::WonStaging)
    } else if state.internet {
        Some(ScreenId::WonInternet)
    } else if state.lan {
        Some(ScreenId::LanLobby)
    } else {
        None
    };
    if state.internet_dialog {
        return Some(vec![ScreenId::WonInternet]);
    }
    if state.iced_dialog {
        let mut stack: Vec<ScreenId> = base.into_iter().collect();
        stack.push(ScreenId::WonDialogs);
        return Some(stack);
    }
    Some(base.into_iter().collect())
}

/// While a model prompt opens, its stack entry may still be pending until the next pump.
/// Shield the old surface from input, including keys that iced does not map. Window events
/// and pointer movement still reach the platform manager.
fn dialog_input(kind: u32) -> bool {
    use ee_iced::events::*;
    matches!(
        kind,
        PLAT_EVENT_MOUSE_DOWN
            | PLAT_EVENT_MOUSE_UP
            | PLAT_EVENT_MOUSE_WHEEL
            | PLAT_EVENT_KEY_DOWN
            | PLAT_EVENT_KEY_UP
            | PLAT_EVENT_TEXT
            | PLAT_EVENT_TEXT_EDITING
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lobby_not_shown_leaves_the_choice_to_the_toolkit_forms() {
        assert_eq!(choose_stack(None), None);
    }

    #[test]
    fn an_iced_dialog_stacks_over_the_base_lobby_screen() {
        let s = LobbyState { iced_dialog: true, lan: true, ..Default::default() };
        assert_eq!(choose_stack(Some(s)), Some(vec![ScreenId::LanLobby, ScreenId::WonDialogs]));
        // Works over WonStaging too
        let staging = LobbyState { iced_dialog: true, lan: true, in_game: true, ..Default::default() };
        assert_eq!(choose_stack(Some(staging)), Some(vec![ScreenId::WonStaging, ScreenId::WonDialogs]));
        // TOU / Credits dialogs stay covered by WonInternet directly
        let internet_dlg = LobbyState { internet_dialog: true, internet: true, ..Default::default() };
        assert_eq!(choose_stack(Some(internet_dlg)), Some(vec![ScreenId::WonInternet]));
    }

    #[test]
    fn a_model_prompt_always_covers_the_lobby_and_owns_input() {
        use ee_iced::events::*;
        let s = LobbyState { iced_dialog: true, ..Default::default() };
        assert_eq!(choose_stack(Some(s)), Some(vec![ScreenId::WonDialogs]));
        let terms = LobbyState { iced_dialog: true, internet_dialog: true, ..Default::default() };
        assert_eq!(choose_stack(Some(terms)), Some(vec![ScreenId::WonInternet]));
        let covered = LobbyState { lan: true, ..s };
        assert_eq!(choose_stack(Some(covered)), Some(vec![ScreenId::LanLobby, ScreenId::WonDialogs]));
        for input in [
            PLAT_EVENT_MOUSE_DOWN,
            PLAT_EVENT_MOUSE_UP,
            PLAT_EVENT_MOUSE_WHEEL,
            PLAT_EVENT_KEY_DOWN,
            PLAT_EVENT_KEY_UP,
            PLAT_EVENT_TEXT,
            PLAT_EVENT_TEXT_EDITING,
        ] {
            assert!(dialog_input(input));
        }
        assert!(!dialog_input(PLAT_EVENT_FOCUS_LOST));
    }

    #[test]
    fn each_lobby_state_has_its_screen() {
        let lan = LobbyState { lan: true, ..Default::default() };
        assert_eq!(choose_stack(Some(lan)), Some(vec![ScreenId::LanLobby]));
        let internet = LobbyState { internet: true, ..Default::default() };
        assert_eq!(choose_stack(Some(internet)), Some(vec![ScreenId::WonInternet]));
        let staging = LobbyState { lan: true, in_game: true, ..Default::default() };
        assert_eq!(choose_stack(Some(staging)), Some(vec![ScreenId::WonStaging]));
        assert_eq!(choose_stack(Some(LobbyState::default())), Some(Vec::new()));
    }

    #[test]
    fn the_lobby_screens_are_the_four_won_screens() {
        for screen in [ScreenId::LanLobby, ScreenId::WonDialogs, ScreenId::WonInternet, ScreenId::WonStaging] {
            assert!(is_lobby_screen(screen));
        }
        assert!(!is_lobby_screen(ScreenId::MainMenu));
        assert!(!is_lobby_screen(ScreenId::Hud));
    }

    #[test]
    fn open_create_account_tou_credits_emit_live_actions_and_survive_refresh() {
        use super::super::won_internet;

        let snap = |sv| won_internet::WonInternetSnapshot {
            sub_view: sv,
            host_sub_view: Some(sv),
            ..won_internet::WonInternetSnapshot::default()
        };

        let mut screen =
            won_internet::WonRootScreen::new(won_internet::Assets::synthetic(), snap(won_internet::WonSubView::Login));

        assert_eq!(
            screen.update(won_internet::Message::OpenCreateAccount),
            vec![won_internet::Action::OpenCreateAccount]
        );
        screen.refresh_snapshot(snap(won_internet::WonSubView::CreateAccount));
        assert_eq!(screen.snapshot().sub_view, won_internet::WonSubView::CreateAccount);

        // AccountLogic opens the terms dialog after a valid form is submitted.
        screen.refresh_snapshot(snap(won_internet::WonSubView::TermsOfUse));
        assert_eq!(screen.snapshot().sub_view, won_internet::WonSubView::TermsOfUse);

        assert_eq!(screen.update(won_internet::Message::OpenCredits), vec![won_internet::Action::OpenCredits]);
        screen.refresh_snapshot(snap(won_internet::WonSubView::Credits));
        assert_eq!(screen.snapshot().sub_view, won_internet::WonSubView::Credits);
    }
}
