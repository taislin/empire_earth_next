//! Pure-Rust integration tests for `ee_won_lobby` status mapping and the dialog model.
#![forbid(unsafe_code)]

use ee_won_lobby::lanview::{self, DialogAnswer, LobbyDialogKind};
use ee_won_lobby::statusstr::status_text;

#[test]
fn status_text_maps_known_and_unknown_codes() {
    let mut specific = 0usize;
    let mut general = 0usize;
    for code in -20000..=2000 {
        let (_res, is_general) = status_text(code);
        if is_general {
            general += 1;
        } else {
            specific += 1;
        }
    }
    assert!(specific >= 18, "expected >=18 specific status codes, got {specific}");
    assert!(general > 20000, "expected >20000 general fallback codes, got {general}");
}

#[test]
fn stale_dialog_answers_do_not_open_or_advance_the_lobby() {
    assert_eq!(lanview::active_dialog(), None);
    for kind in [LobbyDialogKind::LanName, LobbyDialogKind::Password, LobbyDialogKind::DirectConnect] {
        assert!(!lanview::answer_dialog(kind, DialogAnswer::ok(vec!["test".into()])));
        assert!(!lanview::answer_dialog(kind, DialogAnswer::cancel()));
    }
    assert!(!lanview::model_dialog_active());
    assert_eq!(lanview::dialog_depth(), 0);
}
