//! InternetQuickPlay.cfg inside the shared InternetScreen chrome.
use super::*;

impl WonRootScreen {
    pub(super) fn quick_play_active(&self) -> bool {
        self.snapshot.is_logged_in
            && self.snapshot.sub_view == WonSubView::InternetLobby
            && self.snapshot.quick_play_selected
            && self.lobby_modal == LobbyModal::None
    }

    pub(super) fn push_quick_play<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let won = &self.assets.won;
        let t = &self.snapshot.texts;
        let bg = won.layout.root.tab_bg;
        let mut place = |rect, element: Element<'a, Message, R>| {
            layers.push(place_in_tab_bg(rect, bg, size, element));
        };
        let welcome = if self.snapshot.username.is_empty() {
            t.welcome.clone()
        } else {
            ee_won_lobby::lobbystrings::fill(&t.user_welcome, &[&self.snapshot.username])
        };
        place(
            [40., 248., 984., 304.],
            container(self.label(&welcome, LobbyFontId::Huge, sy, skin::TEXT_NORMAL))
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into(),
        );
        place([306., 326., 718., 468.], skin::EtchedFrame3D { fill: Some(skin::TRANSLUCENT_BG) }.into());
        place(
            [314., 338., 710., 368.],
            container(self.label(&t.select_skill, LobbyFontId::Title, sy, skin::TEXT_NORMAL))
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into(),
        );
        let title = self.assets.fonts.get(LobbyFontId::Title);
        for (skill, key, x, y) in [
            (QuickPlaySkill::Novice, "won_quick_novice", 326., 380.),
            (QuickPlaySkill::Intermediate, "won_quick_intermediate", 326., 416.),
            (QuickPlaySkill::Advanced, "won_quick_advanced", 518., 380.),
            (QuickPlaySkill::Expert, "won_quick_expert", 518., 416.),
        ] {
            let label = t.skill_level(skill as u8);
            let radio =
                WonCheck::new(won.radio.clone(), self.quick_play_skill == skill, label, title.px(sy) as f32, sx, sy)
                    .lobby_font(&self.fonts, title, sy)
                    .on_press_maybe(Some(Message::SelectSkill(skill)));
            place([x, y, x + 180., y + 30.], ProbeWrap::new(key, label.to_owned(), radio).into());
        }
        let large = self.assets.fonts.get(LobbyFontId::Large);
        let play = WonButton::new(won.option_button.clone(), &t.play_now, large.px(sy) as f32, sx, sy)
            .lobby_font(&self.fonts, large, sy, 180. * sx)
            .default_button(true)
            .disabled(self.snapshot.staging_tab.is_some())
            .on_press_maybe(self.snapshot.staging_tab.is_none().then_some(Message::PlayNow));
        let play = ee_iced::KeyShortcuts::new(play).on_key(iced_core::keyboard::key::Named::Enter, Message::PlayNow);
        place([416., 494., 608., 544.], ProbeWrap::new("won_quick_play_now", t.play_now.clone(), play).into());
    }
}
