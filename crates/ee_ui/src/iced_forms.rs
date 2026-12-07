//! The forms iced draws in the toolkit's place (docs/progress/iced-migration-plan.md: `ee_game::iced_ui` turns them
//! on from `config.yaml`'s `ui_iced:` block). The toolkit keeps such a form (its events, its controls for the test
//! fixture) but draws nothing of it. Goes with the toolkit.

use std::sync::atomic::{AtomicU64, Ordering};

/// One bit a form id (ids below 64; the db's forms are numbered from 1).
static FORMS: AtomicU64 = AtomicU64::new(0);

/// Form `id` drawn by iced (`on`) or by the toolkit.
pub fn set(id: u32, on: bool) {
    if id >= 64 {
        return;
    }
    if on {
        FORMS.fetch_or(1 << id, Ordering::SeqCst);
    } else {
        FORMS.fetch_and(!(1 << id), Ordering::SeqCst);
    }
}

/// Whether iced draws form `id`.
pub fn drawn_by_iced(id: u32) -> bool {
    id < 64 && FORMS.load(Ordering::SeqCst) & (1 << id) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_turn_on_and_off() {
        assert!(!drawn_by_iced(12));
        set(12, true);
        assert!(drawn_by_iced(12) && !drawn_by_iced(13));
        set(12, false);
        assert!(!drawn_by_iced(12));
        set(70, true);
        assert!(!drawn_by_iced(70));
    }
}
