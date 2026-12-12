//! The CreateGameDialog.cfg fields and the staging request waiting for them.
use super::{DialogEntry, DialogOwner, LobbyDialog, LobbyDialogKind, DIALOG_STACK};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameAccess {
    #[default]
    Public,
    Password,
    InviteOnly,
    AskToJoin,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateGame {
    pub name: String,
    pub access: GameAccess,
    pub password: String,
    /// Open, Novice, Intermediate, Advanced, Expert.
    pub skill: u8,
}

impl CreateGame {
    pub const NAME_LIMIT: usize = 80;
    pub const PASSWORD_LIMIT: usize = 32;

    pub fn valid(&self, internet: bool) -> bool {
        let valid = |s: &str, max| !s.is_empty() && !s.contains('\0') && s.chars().count() <= max;
        self.skill < 5
            && valid(&self.name, Self::NAME_LIMIT)
            && match self.access {
                GameAccess::Public => true,
                GameAccess::Password => valid(&self.password, Self::PASSWORD_LIMIT),
                GameAccess::InviteOnly | GameAccess::AskToJoin => internet,
            }
    }
}

thread_local! {
    static LAST: std::cell::RefCell<CreateGame> = Default::default();
}

pub(crate) fn reset() {
    LAST.with(|last| last.replace(CreateGame::default()));
}

pub(crate) fn ask(internet: bool, then: impl FnOnce(CreateGame) + Send + 'static) {
    let dialog =
        LobbyDialog { kind: LobbyDialogKind::CreateGame { internet }, title: String::new(), details: String::new() };
    let entry = DialogEntry { dialog, owner: DialogOwner::CreateGame(Box::new(then)) };
    DIALOG_STACK.with(|s| s.borrow_mut().push(entry));
}

/// Restore the last accepted settings until logout. A password must be entered afresh.
pub fn create_game_defaults(internet: bool) -> CreateGame {
    let mut form = LAST.with(|last| last.borrow().clone());
    if !internet && matches!(form.access, GameAccess::InviteOnly | GameAccess::AskToJoin) {
        form.access = GameAccess::Public;
    }
    form
}

pub(super) fn cancel() -> bool {
    DIALOG_STACK.with(|s| {
        let mut stack = s.borrow_mut();
        if !matches!(stack.last().map(|entry| &entry.owner), Some(DialogOwner::CreateGame(_))) {
            return false;
        }
        stack.pop();
        true
    })
}

pub fn submit_create_game(mut form: CreateGame) -> bool {
    let then = DIALOG_STACK.with(|s| {
        let mut stack = s.borrow_mut();
        let LobbyDialogKind::CreateGame { internet } = stack.last()?.dialog.kind else { return None };
        if !form.valid(internet) {
            return None;
        }
        let DialogOwner::CreateGame(then) = stack.pop()?.owner else { unreachable!() };
        Some(then)
    });
    let Some(then) = then else { return false };
    if form.access != GameAccess::Password {
        form.password.clear();
    }
    LAST.with(|last| {
        last.replace(CreateGame {
            name: form.name.clone(),
            access: form.access,
            skill: form.skill,
            password: String::new(),
        })
    });
    then(form);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_requires_a_name_and_only_the_selected_access_mode_can_supply_a_password() {
        let (tx, rx) = std::sync::mpsc::channel();
        ask(true, move |form| {
            assert_eq!(super::super::active_dialog_kind(), None);
            tx.send(form).unwrap();
        });
        let mut form = CreateGame::default();
        assert!(!submit_create_game(form.clone()));
        form.name = "遊".repeat(80);
        form.access = GameAccess::Password;
        assert!(!submit_create_game(form.clone()));
        form.password = "a".repeat(33);
        assert!(!submit_create_game(form.clone()));
        form.access = GameAccess::InviteOnly;
        form.skill = 5;
        assert!(!submit_create_game(form.clone()));
        form.skill = 4;
        assert!(submit_create_game(form.clone()));
        assert!(!submit_create_game(form.clone()));
        form.password.clear();
        assert_eq!(rx.try_recv().unwrap(), form);
        assert_eq!(create_game_defaults(true), form);
        assert_eq!(create_game_defaults(false).access, GameAccess::Public);
        reset();
        assert_eq!(create_game_defaults(true), CreateGame::default());
    }

    #[test]
    fn game_access_is_limited_by_the_active_screen_and_cancel_never_hosts() {
        ask(false, |_| panic!("cancelled request hosted"));
        let mut form = CreateGame { name: "Game".into(), access: GameAccess::AskToJoin, ..Default::default() };
        assert!(!submit_create_game(form.clone()));
        form.access = GameAccess::InviteOnly;
        assert!(!submit_create_game(form.clone()));
        super::super::end_dialog(false);
        form.access = GameAccess::Public;
        assert!(!submit_create_game(form));
    }
}
