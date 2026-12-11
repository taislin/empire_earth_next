//! What a screen's messages ask of the UI thread, by domain (docs/progress/iced-phase3-plan.md, "P3-0": the shared
//! files split by lane). Each domain's file holds its action enum, which of its actions click, and the glue from its
//! screens' `update` to the actions (the runtime calls it); the executors are the bridge's, one per domain
//! (`bridge::run_action`).
//!
//! | domain | file | its lane | its executor |
//! |---|---|---|---|
//! | the front-end menus and shells | `menus.rs` | P3-1 | `bridge/menus.rs` |
//! | game setup | `setup.rs` | P3-2 | `bridge/setup.rs` |
//! | in game: the HUD and its dialogs | `in_game.rs` | P3-3 | `bridge/hud.rs` |
//! | post-game | `post_game.rs` | P3-4 | `bridge/post_game.rs` |
//! | the scenario and campaign editors | `editor.rs` | P3-5 | `bridge/editor.rs`, `bridge/campaign_editor.rs` |
//! | the WON / LAN lobby | `lobby.rs` | P3-6 | `won::dispatch_*`, outside the UI's lock |

pub(super) mod editor;
pub(super) mod in_game;
pub(super) mod lobby;
pub(super) mod menus;
pub(super) mod post_game;
pub(super) mod setup;

pub(super) use editor::EditorAction;
pub(super) use in_game::InGameAction;
pub(super) use lobby::LobbyAction;
pub(super) use menus::MenuAction;
pub(super) use post_game::PostGameAction;
pub(super) use setup::SetupAction;

/// An action sent from the graphics thread back to the UI thread.
#[cfg_attr(test, allow(dead_code))]
#[derive(Debug, PartialEq)]
pub(super) enum ScreenAction {
    Menu(MenuAction),
    Setup(SetupAction),
    InGame(InGameAction),
    PostGame(PostGameAction),
    Editor(EditorAction),
    Lobby(LobbyAction),
    /// Plays an explicit UI sound effect on the UI thread (non-blocking for the graphics thread).
    #[allow(dead_code)]
    PlaySound(&'static str),
}

impl ScreenAction {
    /// Whether this dispatched action represents a UI button click that should play `mButtonDownSound`
    /// (`sounds\button3.wav`).
    pub(super) fn plays_click_sound(&self) -> bool {
        match self {
            ScreenAction::Menu(a) => a.plays_click_sound(),
            ScreenAction::Setup(a) => a.plays_click_sound(),
            ScreenAction::InGame(a) => a.plays_click_sound(),
            ScreenAction::PostGame(a) => a.plays_click_sound(),
            ScreenAction::Editor(a) => a.plays_click_sound(),
            ScreenAction::Lobby(a) => a.plays_click_sound(),
            ScreenAction::PlaySound(_) => false,
        }
    }
}

impl From<MenuAction> for ScreenAction {
    fn from(a: MenuAction) -> Self {
        ScreenAction::Menu(a)
    }
}

impl From<SetupAction> for ScreenAction {
    fn from(a: SetupAction) -> Self {
        ScreenAction::Setup(a)
    }
}

impl From<InGameAction> for ScreenAction {
    fn from(a: InGameAction) -> Self {
        ScreenAction::InGame(a)
    }
}

impl From<PostGameAction> for ScreenAction {
    fn from(a: PostGameAction) -> Self {
        ScreenAction::PostGame(a)
    }
}

impl From<EditorAction> for ScreenAction {
    fn from(a: EditorAction) -> Self {
        ScreenAction::Editor(a)
    }
}

impl From<LobbyAction> for ScreenAction {
    fn from(a: LobbyAction) -> Self {
        ScreenAction::Lobby(a)
    }
}

/// The actions of a screen's `update`: none, one or several, each into its domain's [`ScreenAction`].
pub(super) fn sent<A: Into<ScreenAction>>(actions: impl IntoIterator<Item = A>) -> Vec<ScreenAction> {
    actions.into_iter().map(Into::into).collect()
}
