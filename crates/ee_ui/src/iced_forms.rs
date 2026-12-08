//! The forms iced draws in the toolkit's place (docs/progress/iced-migration-plan.md: `ee_game::iced_ui` turns them
//! on from `config.yaml`'s `ui_iced:` block). The toolkit keeps such a form (its events, its controls for the test
//! fixture) but draws nothing of it. Goes with the toolkit.
//!
//! A global because the toolkit's forms read it while they draw and `ee_game`'s UI thread writes it, and the toolkit
//! cannot see the game's iced runtime: it is the toolkit's one question to iced. The set holds toolkit form ids as
//! the forms have them, any `u32` (the scenario editor's form is `u32::MAX`); the iced screens that are not a toolkit
//! form of their own (the editor's sub-dialogs, the lobbies' dialogs) are never in it.

use std::collections::BTreeSet;
use std::sync::RwLock;

static FORMS: RwLock<BTreeSet<u32>> = RwLock::new(BTreeSet::new());

/// The toolkit forms iced draws from now on, all at once (the others the toolkit draws again).
pub fn replace(forms: BTreeSet<u32>) {
    let mut set = FORMS.write().unwrap_or_else(|e| e.into_inner());
    if *set != forms {
        *set = forms;
    }
}

/// Whether iced draws form `id`.
pub fn drawn_by_iced(id: u32) -> bool {
    FORMS.read().unwrap_or_else(|e| e.into_inner()).contains(&id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_turn_on_and_off_with_any_id() {
        assert!(!drawn_by_iced(12));
        replace(BTreeSet::from([12, 70, u32::MAX]));
        assert!(drawn_by_iced(12) && !drawn_by_iced(13));
        // ids past 63 (the old mask's end) and the scenario editor's u32::MAX
        assert!(drawn_by_iced(70) && drawn_by_iced(u32::MAX));
        replace(BTreeSet::new());
        assert!(!drawn_by_iced(12) && !drawn_by_iced(u32::MAX));
    }
}
