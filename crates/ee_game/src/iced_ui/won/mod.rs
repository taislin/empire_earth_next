//! The WON lobby's iced screens (`lan_lobby`, `won_internet`, `won_dialogs`, `won_staging`) in the game: which
//! one stands in for the lobby's windows, the lobby bridge (the lobby's message loops pump the screens), and the
//! live hosts over `ee_won_lobby` (`live.rs`).

use super::ScreenId;

pub(crate) mod fonts;
pub(super) mod layout;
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
pub use live::{drive_lobby, install_lobby_filter};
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
    /// a modal dialog of the lobby's own is up
    pub modal: bool,
    /// an active `lobbyops.rs` / `logicshell.rs` modal dialog (`MessageBox`, `YesNo`, `RunOpWithStatus*`,
    /// `AddFriend`, `Password`) is up for `WonDialogs`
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

/// The iced screen stack while the lobby is shown: `None` when the lobby is not shown (`state` None: the toolkit's
/// forms are chosen as usual); `Some(vec![])` when the lobby's own windows show (no iced screen is enabled for what
/// it shows, or an unhandled modal dialog of its own is up); else `[base?, WonDialogs?]` bottom first.
pub(super) fn choose_stack(state: Option<LobbyState>, enabled: impl Fn(ScreenId) -> bool) -> Option<Vec<ScreenId>> {
    let state = state?;
    let base = if state.in_game && enabled(ScreenId::WonStaging) {
        Some(ScreenId::WonStaging)
    } else if state.internet && enabled(ScreenId::WonInternet) {
        Some(ScreenId::WonInternet)
    } else if state.lan && enabled(ScreenId::LanLobby) {
        Some(ScreenId::LanLobby)
    } else {
        None
    };
    if state.internet_dialog && enabled(ScreenId::WonInternet) {
        return Some(vec![ScreenId::WonInternet]);
    }
    if state.iced_dialog && enabled(ScreenId::WonDialogs) {
        let mut stack: Vec<ScreenId> = base.into_iter().collect();
        stack.push(ScreenId::WonDialogs);
        return Some(stack);
    }
    if state.modal {
        return Some(Vec::new());
    }
    Some(base.into_iter().collect())
}

/// Tracks the active pump nesting level on the UI thread so nested `WonDialogs` modal loops can each pump
/// without allowing same-level re-entrancy.
///
/// `active_depth` is `None` when no pump is running, `Some(0)` during the outer lobby pump, and `Some(d)`
/// while pumping a `WonDialogs` modal dialog at stack depth `d >= 1`.
#[derive(Default)]
pub(super) struct ModalPumpState {
    active_depth: std::cell::Cell<Option<usize>>,
}

impl ModalPumpState {
    pub(super) const fn new() -> Self {
        ModalPumpState { active_depth: std::cell::Cell::new(None) }
    }

    /// Runs `pass` as the pump at `dialog_depth` (the lobby driver's pass from the game's pump: the iced screens
    /// pumped there, then the lobby's events): the platform waits inside it see a pump at that depth running, so
    /// only a deeper `WonDialogs` dialog's nested loop pumps again.
    pub(super) fn drive(&self, dialog_depth: usize, pass: impl FnOnce()) {
        struct Restore<'a>(&'a std::cell::Cell<Option<usize>>, Option<usize>);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
            }
        }
        let prev = self.active_depth.replace(Some(dialog_depth));
        let _guard = Restore(&self.active_depth, prev);
        pass();
    }

    /// Runs one wait-filter tick (`event == None`).
    ///
    /// - When idle (`active_depth == None`): pumps at depth `0`.
    /// - When pumping at depth `cur` and an iced modal dialog is active at `dialog_depth > cur` (with
    ///   `won_dialogs_enabled`): pumps at depth `dialog_depth` so arbitrarily nested `WonDialogs` never freeze.
    /// - When pumping at depth `cur` and an unhandled lobby modal dialog is open (`dialog_depth == 0` or
    ///   `!won_dialogs_enabled`, while `lobby_covered && lobby_modal_open`): clears the screen stack to uncover it.
    /// - Same-level re-entrancy (`dialog_depth <= cur`) is ignored.
    pub(super) fn on_wait(
        &self,
        dialog_depth: usize,
        won_dialogs_enabled: bool,
        lobby_covered: bool,
        lobby_modal_open: bool,
        pump: impl FnOnce(),
        clear_stack: impl FnOnce(),
    ) {
        let prev = self.active_depth.get();
        let next_depth = match prev {
            None => Some(0),
            Some(cur) if won_dialogs_enabled && dialog_depth > cur => Some(dialog_depth),
            Some(_) => None,
        };
        if let Some(depth) = next_depth {
            struct Restore<'a>(&'a std::cell::Cell<Option<usize>>, Option<usize>);
            impl Drop for Restore<'_> {
                fn drop(&mut self) {
                    self.0.set(self.1);
                }
            }
            self.active_depth.set(Some(depth));
            let _guard = Restore(&self.active_depth, prev);
            pump();
        } else if prev.is_some() && !(won_dialogs_enabled && dialog_depth > 0) && lobby_covered && lobby_modal_open {
            clear_stack();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: ScreenId) -> bool {
        true
    }

    fn only(on: ScreenId) -> impl Fn(ScreenId) -> bool {
        move |s| s == on
    }

    #[test]
    fn the_lobby_not_shown_leaves_the_choice_to_the_toolkit_forms() {
        assert_eq!(choose_stack(None, all), None);
    }

    #[test]
    fn a_modal_dialog_of_the_lobby_uncovers_it() {
        let s = LobbyState { modal: true, lan: true, ..Default::default() };
        assert_eq!(choose_stack(Some(s), all), Some(Vec::new()));
    }

    #[test]
    fn an_iced_dialog_stacks_over_the_base_lobby_screen() {
        let s = LobbyState { modal: true, iced_dialog: true, lan: true, ..Default::default() };
        assert_eq!(choose_stack(Some(s), all), Some(vec![ScreenId::LanLobby, ScreenId::WonDialogs]));
        // When WonDialogs is disabled, falls back to uncovering the lobby's own dialog
        assert_eq!(choose_stack(Some(s), only(ScreenId::LanLobby)), Some(Vec::new()));
        // Works over WonStaging too
        let staging = LobbyState { modal: true, iced_dialog: true, lan: true, in_game: true, ..Default::default() };
        assert_eq!(choose_stack(Some(staging), all), Some(vec![ScreenId::WonStaging, ScreenId::WonDialogs]));
        // TOU / Credits dialogs stay covered by WonInternet directly
        let internet_dlg = LobbyState { modal: true, internet_dialog: true, internet: true, ..Default::default() };
        assert_eq!(choose_stack(Some(internet_dlg), all), Some(vec![ScreenId::WonInternet]));
        assert_eq!(choose_stack(Some(internet_dlg), only(ScreenId::LanLobby)), Some(Vec::new()));
    }

    #[test]
    fn each_lobby_state_has_its_screen() {
        let lan = LobbyState { lan: true, ..Default::default() };
        assert_eq!(choose_stack(Some(lan), all), Some(vec![ScreenId::LanLobby]));
        let internet = LobbyState { internet: true, ..Default::default() };
        assert_eq!(choose_stack(Some(internet), all), Some(vec![ScreenId::WonInternet]));
        let staging = LobbyState { lan: true, in_game: true, ..Default::default() };
        assert_eq!(choose_stack(Some(staging), all), Some(vec![ScreenId::WonStaging]));
        assert_eq!(choose_stack(Some(LobbyState::default()), all), Some(Vec::new()));
    }

    #[test]
    fn a_disabled_screen_leaves_the_lobby_its_windows() {
        let lan = LobbyState { lan: true, ..Default::default() };
        assert_eq!(choose_stack(Some(lan), only(ScreenId::WonStaging)), Some(Vec::new()));
        // in a game without the staging screen: the LAN screen keeps its own staging view
        let staging = LobbyState { lan: true, in_game: true, ..Default::default() };
        assert_eq!(choose_stack(Some(staging), only(ScreenId::LanLobby)), Some(vec![ScreenId::LanLobby]));
        assert_eq!(choose_stack(Some(staging), only(ScreenId::WonInternet)), Some(Vec::new()));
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
    fn the_driven_pass_is_the_pump_at_its_dialog_depth() {
        // the lobby driver's pass at dialog depth 1 (a WonDialogs dialog up): the waits inside it pump only a deeper
        // dialog's nested loop, and the state is back to idle after it
        let state = ModalPumpState::new();
        let pumped = std::cell::RefCell::new(Vec::new());
        state.drive(1, || {
            state.on_wait(1, true, true, false, || pumped.borrow_mut().push(1), || {});
            state.on_wait(2, true, true, false, || pumped.borrow_mut().push(2), || {});
        });
        assert_eq!(*pumped.borrow(), [2]);
        state.on_wait(0, true, false, false, || pumped.borrow_mut().push(0), || {});
        assert_eq!(*pumped.borrow(), [2, 0], "idle again after the pass: a wait pumps at depth 0");
    }

    #[test]
    fn nested_modal_dialogs_pump_at_each_stack_depth_without_reentering_same_depth() {
        let state = ModalPumpState::new();
        let events: std::cell::RefCell<Vec<&'static str>> = std::cell::RefCell::new(Vec::new());
        let cleared = std::cell::Cell::new(0usize);
        let inc_clear = || cleared.set(cleared.get() + 1);

        // Outer pump (depth 0)
        state.on_wait(
            0,
            true,
            true,
            false,
            || {
                events.borrow_mut().push("outer_enter");
                // Same-level re-entrancy at depth 0 is ignored
                state.on_wait(0, true, true, false, || events.borrow_mut().push("bad_outer_reenter"), inc_clear);
                // First modal dialog (depth 1) pumps cleanly
                state.on_wait(
                    1,
                    true,
                    true,
                    true,
                    || {
                        events.borrow_mut().push("dlg1_enter");
                        // Same-level re-entrancy at depth 1 is ignored and does NOT clear stack
                        state.on_wait(1, true, true, true, || events.borrow_mut().push("bad_dlg1_reenter"), inc_clear);
                        // Second nested modal dialog (depth 2) pumps cleanly instead of freezing
                        state.on_wait(
                            2,
                            true,
                            true,
                            true,
                            || {
                                events.borrow_mut().push("dlg2_enter");
                                // Third nested modal dialog (depth 3) also pumps cleanly
                                state.on_wait(
                                    3,
                                    true,
                                    true,
                                    true,
                                    || events.borrow_mut().push("dlg3_enter"),
                                    inc_clear,
                                );
                            },
                            inc_clear,
                        );
                        // Next wait tick of dialog 2 pumps again after previous tick returned
                        state.on_wait(2, true, true, true, || events.borrow_mut().push("dlg2_tick2"), inc_clear);
                    },
                    inc_clear,
                );
                // Unhandled non-iced modal dialog uncovers the lobby
                state.on_wait(0, true, true, true, || events.borrow_mut().push("bad_unhandled"), inc_clear);
            },
            inc_clear,
        );

        assert_eq!(*events.borrow(), vec!["outer_enter", "dlg1_enter", "dlg2_enter", "dlg3_enter", "dlg2_tick2"]);
        assert_eq!(cleared.get(), 1);
        assert_eq!(state.active_depth.get(), None);
    }

    #[test]
    fn modal_pump_restores_depth_on_panic() {
        let state = ModalPumpState::new();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            state.on_wait(0, true, true, false, || panic!("simulated pump panic"), || {});
        }));
        assert!(res.is_err());
        assert_eq!(state.active_depth.get(), None);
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

        assert_eq!(screen.update(won_internet::Message::OpenTou), vec![won_internet::Action::OpenTou]);
        screen.refresh_snapshot(snap(won_internet::WonSubView::TermsOfUse));
        assert_eq!(screen.snapshot().sub_view, won_internet::WonSubView::TermsOfUse);

        assert_eq!(screen.update(won_internet::Message::OpenCredits), vec![won_internet::Action::OpenCredits]);
        screen.refresh_snapshot(snap(won_internet::WonSubView::Credits));
        assert_eq!(screen.snapshot().sub_view, won_internet::WonSubView::Credits);
    }
}
