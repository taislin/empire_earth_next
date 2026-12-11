//! The modal dialog's (`EEUIFError`, form `u32::MAX - 1`) live reader (lane P3-1; its actions run in `menus.rs`).

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};

#[cfg(not(test))]
use super::super::modal_dialog;

/// Safe read-only adapter over a live `EEUIFError` shell form (`FORM_MODAL_DIALOG`).
#[cfg(not(test))]
struct LiveModalDialogHost(Cpp);

#[cfg(not(test))]
impl modal_dialog::ModalDialogHost for LiveModalDialogHost {
    fn label_text(&mut self) -> String {
        let ctl = direct::control(self.0, modal_dialog::CTL_LABEL);
        if ctl.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(&crate::screens::hud_direct::label_all_lines(ctl)).into_owned()
    }

    fn label_alignment(&mut self) -> u32 {
        let ctl = direct::control(self.0, modal_dialog::CTL_LABEL);
        if ctl.is_null() {
            return 1;
        }
        direct::label_call(ctl, ee_ui::labelobj::EeUiLabelCall::Alignment, 0, 0).unwrap_or(1) as u32
    }

    fn button_state(&mut self, control: u32) -> (bool, String) {
        use crate::screens::menus::MenuHost;
        // Exact string IDs set by `screens/dialog.rs::show` (`IDS_LOBBY_OK`, `IDS_LOBBY_CANCEL`, `IDS_YES`, `IDS_NO`).
        const IDS_LOBBY_CANCEL: u32 = 30225;
        const IDS_LOBBY_OK: u32 = 30228;
        const IDS_YES: u32 = 30288;
        const IDS_NO: u32 = 30289;

        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return (false, String::new());
        }
        let visible = direct::with_fields(ctl, |f| f.mDisplayMode == 1).unwrap_or(false);
        let lbl = direct::button_text_label(ctl);
        let mut caption = if lbl.is_null() {
            String::new()
        } else {
            String::from_utf8_lossy(&crate::screens::hud_direct::label_text(lbl)).into_owned()
        };
        if visible && caption.is_empty() {
            let no_ctl = direct::control(self.0, modal_dialog::CTL_NO);
            let no_visible = !no_ctl.is_null() && direct::with_fields(no_ctl, |f| f.mDisplayMode == 1).unwrap_or(false);
            let str_id = match control {
                modal_dialog::CTL_OK => {
                    if no_visible {
                        IDS_YES
                    } else {
                        IDS_LOBBY_OK
                    }
                }
                modal_dialog::CTL_NO => IDS_NO,
                modal_dialog::CTL_CANCEL => IDS_LOBBY_CANCEL,
                _ => 0,
            };
            if str_id != 0 {
                let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
                caption = String::from_utf8_lossy(&host.string(str_id)).into_owned();
            }
        }
        (visible, caption)
    }

    fn edit_state(&mut self) -> (bool, String, bool) {
        let ctl = direct::control(self.0, modal_dialog::CTL_EDIT);
        if ctl.is_null() {
            return (false, String::new(), false);
        }
        let visible = direct::with_fields(ctl, |f| f.mDisplayMode == 1).unwrap_or(false);
        let is_password = direct::edit_call(ctl, ee_ui::editobj::EeUiEditCall::IsPasswordBox, 0, 0).unwrap_or(0) != 0;
        let text = if visible {
            use crate::screens::menus::MenuHost;
            let mut host = crate::screens::menus_ffi::Form(self.0, std::ptr::null_mut());
            String::from_utf8_lossy(&host.edit_text(modal_dialog::CTL_EDIT)).into_owned()
        } else {
            String::new()
        };
        (visible, text, is_password)
    }
}

/// Reads the live `EEUIFError` modal dialog snapshot from toolkit form `form`.
#[cfg(not(test))]
pub(crate) fn read_modal_dialog_snapshot(form: Cpp) -> modal_dialog::Snapshot {
    modal_dialog::Snapshot::read(&mut LiveModalDialogHost(form))
}
