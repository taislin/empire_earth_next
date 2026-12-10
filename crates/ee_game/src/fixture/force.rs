//! Forced views (TEST ONLY; the fixture's commands, on only with EE_TEST_UI): states the toolkit-vs-iced comparison
//! (tools/iced_compare.py) needs and the harness cannot reach in a short scripted run, put up through the game's own
//! calls so the toolkit (run A) and iced (run B) are given the same state.
//!
//! - `dialog <form> <kind>`: the game's message box (`EEUIFError`, `gUIManager->Display*`) of kind `kind`
//!   (`EE_SCREENS_DIALOG_*`: 0 message with OK, 1 Yes/No, 2 Yes/No/Cancel, 3 the password prompt, 4 Cancel only)
//!   over the top form, with [`DIALOG_TEXT`] and no callback: each of its buttons only closes it. The game shows each
//!   kind itself (a save over a file, the editor's unsaved changes, a protected saved game's password, a network
//!   wait); the command only opens them without their causes.
//!
//! - `chatobserver <form> 0 <on>`: the chat's observer question (`EE_SCREENS_GAME_CH_OBSERVER`) answered yes (`on`
//!   1) or as the game answers it (0), so the in-game chat input opens as an observer's (its recipients hidden, the
//!   toolkit's own `EEUIECEOpenChat` path); a LAN game seats no observer.
//!
//! The verdicts are `dialog-shown` and `chat-observer` (poll.rs).

use std::sync::atomic::{AtomicBool, Ordering};

/// `chatobserver`: the chat input opens as an observer's.
static CHAT_OBSERVER: AtomicBool = AtomicBool::new(false);

/// `chatobserver`: the chat's observer question answered yes (`true`) or as the game answers it.
pub fn force_chat_observer(on: bool) {
    CHAT_OBSERVER.store(on, Ordering::SeqCst);
}

/// Whether the chat's observer question is forced to yes (always `false` outside the test profile).
pub fn chat_observer_forced() -> bool {
    cfg!(feature = "test_profile") && CHAT_OBSERVER.load(Ordering::SeqCst)
}

/// The forced box's message (the same in both runs).
pub const DIALOG_TEXT: &[u8] = b"Fixture dialog: the same message in both runs.";

/// The message box kinds the command forces (`EE_SCREENS_DIALOG_*`, the command's number).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForcedDialog {
    Message,
    Question,
    YesNoCancel,
    Password,
    Cancel,
}

impl TryFrom<u64> for ForcedDialog {
    type Error = ();

    fn try_from(number: u64) -> Result<Self, ()> {
        use crate::screens::dialog as d;
        Ok(match u32::try_from(number).map_err(|_| ())? {
            d::EE_SCREENS_DIALOG_MESSAGE => ForcedDialog::Message,
            d::EE_SCREENS_DIALOG_QUESTION => ForcedDialog::Question,
            d::EE_SCREENS_DIALOG_YES_NO_CANCEL => ForcedDialog::YesNoCancel,
            d::EE_SCREENS_DIALOG_PASSWORD => ForcedDialog::Password,
            d::EE_SCREENS_DIALOG_CANCEL => ForcedDialog::Cancel,
            _ => return Err(()),
        })
    }
}

impl ForcedDialog {
    /// The kind `gUIManager->Display*` takes.
    fn screens_kind(self) -> u32 {
        use crate::screens::dialog as d;
        match self {
            ForcedDialog::Message => d::EE_SCREENS_DIALOG_MESSAGE,
            ForcedDialog::Question => d::EE_SCREENS_DIALOG_QUESTION,
            ForcedDialog::YesNoCancel => d::EE_SCREENS_DIALOG_YES_NO_CANCEL,
            ForcedDialog::Password => d::EE_SCREENS_DIALOG_PASSWORD,
            ForcedDialog::Cancel => d::EE_SCREENS_DIALOG_CANCEL,
        }
    }
}

/// `dialog`: the message box `forced` over the top form.
pub fn dialog(forced: ForcedDialog) {
    #[cfg(not(test))]
    crate::gamecpp::server_direct::error_display(
        crate::gamecpp::globals::get!(gUIManager).cast(),
        forced.screens_kind(),
        DIALOG_TEXT,
        core::ptr::null_mut(),
        None,
        None,
        true,
    );
    #[cfg(test)]
    let _ = forced.screens_kind();
}

/// The message box's ui-state line, read from the toolkit's box (its controls' visibility, as the iced screen reads
/// it): `modal_dialog mode <message|question|yes_no_cancel|password|cancel>`.
pub fn modal_dialog_line(mode: crate::iced_ui::modal_dialog::DialogMode) -> String {
    use crate::iced_ui::modal_dialog::DialogMode;
    let name = match mode {
        DialogMode::Message { show_ok: true } => "message",
        DialogMode::Message { show_ok: false } => "message_no_ok",
        DialogMode::Question => "question",
        DialogMode::YesNoCancel => "yes_no_cancel",
        DialogMode::Password => "password",
        DialogMode::Cancel => "cancel",
    };
    format!("modal_dialog mode {name}\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iced_ui::modal_dialog::DialogMode;

    #[test]
    fn only_the_five_kinds_are_forced() {
        for number in 0..=4u64 {
            let forced = ForcedDialog::try_from(number).expect("a kind");
            assert_eq!(u64::from(forced.screens_kind()), number);
            dialog(forced);
        }
        assert!(ForcedDialog::try_from(5).is_err());
    }

    #[test]
    fn the_chat_observer_is_forced_only_in_the_test_profile() {
        force_chat_observer(true);
        assert_eq!(chat_observer_forced(), cfg!(feature = "test_profile"));
        force_chat_observer(false);
        assert!(!chat_observer_forced());
    }

    #[test]
    fn each_mode_has_its_line() {
        assert_eq!(modal_dialog_line(DialogMode::YesNoCancel), "modal_dialog mode yes_no_cancel\n");
        assert_eq!(modal_dialog_line(DialogMode::Message { show_ok: true }), "modal_dialog mode message\n");
        assert_eq!(modal_dialog_line(DialogMode::Cancel), "modal_dialog mode cancel\n");
    }
}
