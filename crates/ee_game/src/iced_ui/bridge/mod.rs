//! Live toolkit bridge adapters split by domain (`menus`, `hud`, `editor`, `setup`, `dialogs`).

pub(super) mod dialogs;
pub(super) mod editor;
pub(super) mod hud;
pub(super) mod menus;
pub(super) mod setup;

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};
#[cfg(not(test))]
use ee_ui::managerobj::EeUiManagerCall;

#[cfg(not(test))]
use super::mailbox::{mailbox, ScreenAction};
#[cfg(not(test))]
use super::{debug_out, iced_stack, ui_manager, won, ScreenId};

/// The top screen's actions (`sender`: the screen and its form as the pump found them), each run as the toolkit runs
/// its own events: under the UI's lock, on the sender's form. An action that changes the top screen (it closed the
/// form, opened another) ends the batch: the actions after it were meant for a form that may be gone.
#[cfg(not(test))]
pub(super) fn dispatch_actions(sender: (ScreenId, Cpp)) {
    let (actions, civ_scrolls) = mailbox(|m| (std::mem::take(&mut m.outbox), std::mem::take(&mut m.civ_scroll_outbox)));
    let manager = ui_manager();
    if !civ_scrolls.is_empty() && !manager.is_null() {
        let _lock = UiLock::take(manager);
        for sync in civ_scrolls {
            let target_form = direct::form_by_id(manager, sync.form);
            if !target_form.is_null() {
                let ctl = direct::form_control_by_id(target_form, sync.control);
                if !ctl.is_null() {
                    direct::list_call(ctl, ee_ui::listobj::EeUiListCall::SetScrollValue, sync.offset as isize, 0);
                }
            }
        }
    }
    let (_, form) = sender;
    let dropped = run_batch(
        actions,
        sender,
        || iced_stack().0.last().copied(),
        |action| {
            if let ScreenAction::PlaySound(path) = action {
                mailbox(|m| {
                    m.sound_cache.play_ui_sound(path);
                });
                return;
            }
            if action.plays_click_sound() {
                mailbox(|m| {
                    m.sound_cache.play_button_click_sound();
                });
            }
            // the lobby's actions may run its modal loops (a confirmation, the join's wait): not under the UI's lock
            let action = match action {
                ScreenAction::LanLobby(act) => return won::dispatch_lan_lobby_action(act),
                ScreenAction::WonInternet(act) => return won::dispatch_won_internet_action(act),
                ScreenAction::WonDialogs(act) => return won::dispatch_won_dialogs_action(act),
                ScreenAction::WonStaging(act) => return won::dispatch_won_staging_action(act),
                other => other,
            };
            let _lock = UiLock::take(manager);
            dialogs::run_action(form, action);
        },
    );
    if dropped > 0 {
        debug_out(&format!(
            "iced: {dropped} action(s) of the {} dropped: an action before them changed the screen\n",
            sender.0.name()
        ));
    }
}

/// Runs `actions` in order while the top screen is still `sender` (`top`: the top screen now, read again before every
/// action but the first); returns how many were dropped when one changed it.
pub(super) fn run_batch<A, K: PartialEq>(
    actions: Vec<A>,
    sender: K,
    mut top: impl FnMut() -> Option<K>,
    mut run: impl FnMut(A),
) -> usize {
    let total = actions.len();
    for (done, action) in actions.into_iter().enumerate() {
        if done > 0 && top().as_ref() != Some(&sender) {
            return total - done;
        }
        run(action);
    }
    0
}

/// The UI's lock (the manager's `LockForCopy`), held while a screen action runs as the toolkit holds it around its
/// own events (`UpdateUI`); released when dropped, also when the action unwinds.
#[cfg(not(test))]
struct UiLock(Cpp);

#[cfg(not(test))]
impl UiLock {
    fn take(manager: Cpp) -> Self {
        direct::manager_call(manager, EeUiManagerCall::LockForCopy, 0, 0, 0);
        UiLock(manager)
    }
}

#[cfg(not(test))]
impl Drop for UiLock {
    fn drop(&mut self) {
        direct::manager_call(self.0, EeUiManagerCall::LockForCopy, 1, 0, 0);
    }
}
