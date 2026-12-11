//! Live toolkit bridge adapters split by domain, each with its domain's executor (`actions/` holds the actions):
//! `menus` and `dialogs` (the front end, P3-1), `setup` (P3-2), `hud` (in game, P3-3), `post_game` (P3-4),
//! `editor` and `campaign_editor` (P3-5); the lobby's run in `won` (P3-6). [`run_action`] hands each action to its
//! domain.

pub(super) mod campaign_editor;
pub(super) mod dialogs;
pub(super) mod editor;
pub(super) mod hud;
pub(super) mod menus;
pub(super) mod post_game;
pub(super) mod setup;

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};
#[cfg(not(test))]
use ee_ui::managerobj::EeUiManagerCall;

#[cfg(not(test))]
use super::actions::{EditorAction, LobbyAction};
#[cfg(not(test))]
use super::mailbox::{mailbox, ScreenAction};
#[cfg(not(test))]
use super::{debug_out, iced_stack, ui_manager, won, ScreenId};

/// The top screen's actions (`sender`: the screen and its form as the pump found them), each run as the toolkit runs
/// its own events: under the UI's lock, on the sender's form. An action that changes the top screen (it closed the
/// form, opened another) ends the batch: the actions after it were meant for a form that may be gone.
#[cfg(not(test))]
pub(super) fn dispatch_actions(sender: (ScreenId, Cpp)) {
    let actions = mailbox(|m| std::mem::take(&mut m.outbox));
    let manager = ui_manager();
    let (_, form) = sender;
    let dropped = run_batch(
        actions,
        sender,
        || crate::gamecpp::with_world_read_lock(iced_stack).0.last().copied(),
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
                ScreenAction::Lobby(act) => return run_lobby_action(act),
                other => other,
            };
            let _lock = UiLock::take(manager);
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            run_action(form, action);
        },
    );
    if dropped > 0 {
        debug_out(&format!(
            "iced: {dropped} action(s) of the {} dropped: an action before them changed the screen\n",
            sender.0.name()
        ));
    }
}

/// One screen action on `form` (the UI's lock held), by its domain's executor. `form` is the sender's: null for a
/// model-backed screen (no toolkit form), whose hosts reach the manager without one.
#[cfg(not(test))]
fn run_action(form: Cpp, action: ScreenAction) {
    match action {
        ScreenAction::Menu(act) => menus::run_menu_action(form, act),
        ScreenAction::Setup(act) => setup::run_setup_action(form, act),
        ScreenAction::InGame(act) => hud::run_in_game_action(form, act),
        ScreenAction::PostGame(act) => post_game::run_post_game_action(form, act),
        ScreenAction::Editor(EditorAction::ScenarioEditor(act)) => editor::dispatch_scenario_editor_action(form, act),
        ScreenAction::Editor(EditorAction::EditorSubscreens(act)) => {
            editor::dispatch_editor_subscreens_action(form, act)
        }
        ScreenAction::Editor(EditorAction::EditorTriggers(act)) => editor::dispatch_editor_triggers_action(form, act),
        ScreenAction::Editor(EditorAction::CampaignEditor(act)) => {
            campaign_editor::dispatch_campaign_editor_action(form, act)
        }
        ScreenAction::PlaySound(path) => mailbox(|m| {
            m.sound_cache.play_ui_sound(path);
        }),
        // dispatched before the UI's lock (dispatch_actions): the lobby's actions may run its modal loops
        ScreenAction::Lobby(_) => unreachable!("the lobby's actions are dispatched outside the UI lock"),
    }
}

/// A lobby action, outside the UI's lock (it may run the lobby's modal loops: a confirmation, the join's wait).
#[cfg(not(test))]
fn run_lobby_action(action: LobbyAction) {
    match action {
        LobbyAction::LanLobby(act) => won::dispatch_lan_lobby_action(act),
        LobbyAction::WonInternet(act) => won::dispatch_won_internet_action(act),
        LobbyAction::WonDialogs(act) => won::dispatch_won_dialogs_action(act),
        LobbyAction::WonStaging(act) => won::dispatch_won_staging_action(act),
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
