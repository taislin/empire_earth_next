//! The editable name field stays in LoginCtrl. Its list may also be opened alongside
//! a help panel or the new-account form, never through Terms of Use or Credits.
use super::*;

/// Login and LostPasswordCtrl share a saved name list but keep separate drafts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameField {
    Login,
    Recovery,
}

impl LoginForm {
    pub(super) fn for_session(snapshot: &WonInternetSnapshot) -> Self {
        let names = &snapshot.login_names;
        let username = names.selected.and_then(|i| names.names.get(i)).unwrap_or(&snapshot.username);
        Self { username: username.clone(), ..Default::default() }
    }
}

impl WonRootScreen {
    pub(super) fn can_pick_login_name(&self, field: NameField) -> bool {
        if field == NameField::Recovery && self.snapshot.sub_view != WonSubView::AccountHelp(AccountHelp::Password) {
            return false;
        }
        !self.snapshot.is_logged_in
            && matches!(
                self.snapshot.sub_view,
                WonSubView::Login | WonSubView::LoginHelp | WonSubView::AccountHelp(_) | WonSubView::CreateAccount
            )
            && self.snapshot.connection_status != ConnectionStatus::Disconnected
            && !self.snapshot.login_names.names.is_empty()
    }

    pub(super) fn login_names_arrow<'a, R: UiRenderer + 'static>(&self, field: NameField) -> Element<'a, Message, R> {
        let arrow = image(self.assets.won.combo_button.baked_18x21[0].clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .filter_method(iced_core::image::FilterMethod::Nearest)
            .content_fit(iced_core::ContentFit::Fill);
        if !self.can_pick_login_name(field) {
            return arrow.into();
        }
        let key = match field {
            NameField::Login => "won_login_names",
            NameField::Recovery => "won_recovery_names",
        };
        let open =
            button(arrow).padding(0).style(|_, _| button::Style::default()).on_press(Message::OpenLoginNames(field));
        ProbeWrap::new(key, self.snapshot.texts.username.clone(), open).into()
    }

    pub(super) fn push_login_names<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
        field: NameField,
    ) {
        const KEYS: [&str; 6] = [
            "won_login_name_0",
            "won_login_name_1",
            "won_login_name_2",
            "won_login_name_3",
            "won_login_name_4",
            "won_login_name_5",
        ];
        let names = &self.snapshot.login_names.names;
        let (left, top, right, selected) = match field {
            NameField::Login => (250., 249., 481., &self.login_form.username),
            NameField::Recovery => (542., 419., 847., &self.help_input),
        };
        let bottom = top + 4.0 + names.len().min(KEYS.len()) as f32 * 23.0;
        let dismiss = button(Space::new().width(Length::Fill).height(Length::Fill))
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(Message::DismissLoginNames);
        layers.push(dismiss.into());
        layers.push(place_design(
            [left, top, right, bottom],
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) },
        ));
        let mut rows = iced_widget::column![].width(Length::Fill);
        for (idx, name) in names.iter().enumerate() {
            let label = self.label(name, LobbyFontId::Default, sy, Color::WHITE);
            let row = button(container(label).height(Length::Fill).align_y(alignment::Vertical::Center))
                .padding([0.0, 5.0 * sx])
                .width(Length::Fill)
                .height(23.0 * sy)
                .style(row_button_style(name == selected, idx % 2 != 0))
                .on_press(Message::ChooseLoginName(field, name.clone()));
            rows = if let Some(&key) = KEYS.get(idx) {
                rows.push(ProbeWrap::new(key, name.clone(), row))
            } else {
                rows.push(row)
            };
        }
        layers.push(place_design(
            [left + 2., top + 2., right - 2., bottom - 2.],
            size,
            scrollable(rows).width(Length::Fill).height(Length::Fill),
        ));
    }
}
