//! Each navigation entry owns a box's controls and request. The iced view supplies its layout.

use crate::iced_ui::modal_dialog::{Action, DialogMode, ModalDialogHost, Snapshot, CTL_EDIT};
use crate::screens::dialog::{
    self,
    request::{Answer, Request},
    *,
};

/// Interpret the same Display plan as the toolkit. A button's packed text and callback must
/// be decoded together so a translated caption cannot change which answer the button sends.
struct Plan<'a, F> {
    request: &'a mut Request,
    string: F,
    buttons: [(bool, String); 3],
    edit: bool,
    masked: bool,
    alignment: u32,
}

impl<F: Fn(u32) -> String> DialogHost for Plan<'_, F> {
    fn call(&mut self, op: u32, a: u32, b: u32) -> u32 {
        match op {
            EE_SCREENS_DLG_BUTTON => {
                self.request.button(a, b);
                self.buttons[a as usize - 1] = (true, (self.string)(b >> 2));
            }
            EE_SCREENS_DLG_SHOW if a == CTL_EDIT => self.edit = b != 0,
            EE_SCREENS_DLG_SHOW => self.buttons[a as usize - 1].0 = b != 0,
            EE_SCREENS_DLG_MESSAGE => self.alignment = a,
            EE_SCREENS_DLG_PASSWORD => self.masked = a != 0,
            _ => {}
        }
        0
    }
}

impl<F> ModalDialogHost for Plan<'_, F> {
    fn label_text(&mut self) -> String {
        String::from_utf8_lossy(&self.request.message).into_owned()
    }

    fn label_alignment(&mut self) -> u32 {
        self.alignment
    }

    fn button_state(&mut self, control: u32) -> (bool, String) {
        self.buttons[control as usize - 1].clone()
    }

    fn edit_state(&mut self) -> (bool, String, bool) {
        (self.edit, String::new(), self.masked)
    }
}

pub(crate) struct Model {
    request: Request,
    pub(crate) snapshot: Snapshot,
    visible: [bool; 3],
    pressed: Option<usize>,
}

impl Model {
    pub(crate) fn new(mut request: Request, display: Display, string: impl Fn(u32) -> String) -> Self {
        let mut plan = Plan {
            request: &mut request,
            string,
            buttons: Default::default(),
            edit: false,
            masked: false,
            alignment: 1,
        };
        dialog::show(&mut plan, display.mode, 1, display.flag);
        let snapshot = Snapshot::read(&mut plan);
        let visible = plan.buttons.map(|(visible, _)| visible);
        Self { request, snapshot, visible, pressed: None }
    }

    /// Display wrapped the message before Open resized the initial 280px label. Its
    /// inclusive right edge, insets and 20px scrollbar left a 257px text rectangle.
    #[cfg(not(test))]
    pub(crate) fn wrap_message(&mut self) {
        use crate::iced_ui::toolkit_text::{closest_px, Face, ToolkitFont};
        let height = crate::screens::tk_direct::dlg_font16_height()
            * (1.0 / 768.0)
            * crate::screens::obj_direct::dlg_window_height();
        if let Some(font) =
            ToolkitFont::new(Face::Sans, closest_px(ee_base::plat_ui::rect::float_to_long(height) as i64), false)
        {
            self.snapshot.message = font.wrap(&self.snapshot.message, 280.0 - 1.0 - 2.0 - 20.0).join("\n");
        }
    }

    /// Only one press can enqueue a close. Ignore input while that close is pending.
    pub(crate) fn apply(&mut self, action: Action) -> bool {
        if self.pressed.is_some() {
            return false;
        }
        match action {
            Action::SetEditText(text) if self.snapshot.mode == DialogMode::Password => {
                self.snapshot.edit_text = text.chars().take_while(|&c| c != '\0').take(0x32).collect();
                false
            }
            Action::TriggerButton(control @ 1..=3) if self.visible[control as usize - 1] => {
                self.pressed = Some(control as usize);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn finish(self) -> Option<Answer> {
        self.request.finish(self.pressed, || self.snapshot.edit_text.into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iced_ui::modal_dialog::{TextAlign, CTL_CANCEL, CTL_NO, CTL_OK};

    fn model(mode: u32, flag: bool) -> Model {
        Model::new(Request::new(b"one\ntwo".to_vec(), [None, None]), Display { mode, flag }, |id| id.to_string())
    }

    #[test]
    fn dialog_model_uses_display_captions_and_only_accepts_visible_buttons_once() {
        for (kind, flag, mode, visible) in [
            (EE_SCREENS_DIALOG_MESSAGE, false, DialogMode::Message { show_ok: false }, [false; 3]),
            (EE_SCREENS_DIALOG_MESSAGE, true, DialogMode::Message { show_ok: true }, [true, false, false]),
            (EE_SCREENS_DIALOG_QUESTION, false, DialogMode::Question, [true, true, false]),
            (EE_SCREENS_DIALOG_YES_NO_CANCEL, false, DialogMode::YesNoCancel, [true; 3]),
            (EE_SCREENS_DIALOG_PASSWORD, true, DialogMode::Password, [true, false, false]),
            (EE_SCREENS_DIALOG_CANCEL, false, DialogMode::Cancel, [false, false, true]),
        ] {
            for button in [CTL_OK, CTL_NO, CTL_CANCEL] {
                let mut m = model(kind, flag);
                let s = &m.snapshot;
                assert_eq!(s.mode, mode);
                assert_eq!(s.align, TextAlign::Center);
                assert_eq!(s.message, "one\ntwo");
                if visible[0] {
                    assert_eq!(s.ok_label, if visible[1] { "30288" } else { "30228" });
                }
                if visible[1] {
                    assert_eq!(s.no_label, "30289");
                }
                if visible[2] {
                    assert_eq!(s.cancel_label, "30225");
                }
                assert_eq!(m.apply(Action::TriggerButton(button)), visible[button as usize - 1]);
                assert!(!m.apply(Action::TriggerButton(button)));
                assert!(m.finish().is_none());
            }
        }
    }

    #[test]
    fn dialog_model_preserves_text_while_covered_and_freezes_on_submit() {
        let mut prompt = model(EE_SCREENS_DIALOG_PASSWORD, true);
        assert!(prompt.snapshot.is_password);
        assert!(!prompt.apply(Action::SetEditText("é".repeat(51))));
        let mut top = model(EE_SCREENS_DIALOG_CANCEL, false);
        assert!(top.apply(Action::TriggerButton(CTL_CANCEL)));
        assert!(top.finish().is_none());
        assert!(prompt.apply(Action::TriggerButton(CTL_OK)));
        assert!(!prompt.apply(Action::SetEditText("late".into())));
        assert_eq!(prompt.snapshot.edit_text, "é".repeat(50));
        let mut plain = model(EE_SCREENS_DIALOG_PASSWORD, false);
        assert!(!plain.snapshot.is_password);
        assert!(!plain.apply(Action::SetEditText("typed\0tail".into())));
        assert_eq!(plain.snapshot.edit_text, "typed");
    }
}
