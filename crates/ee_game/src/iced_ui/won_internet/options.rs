//! InternetOptions.cfg shares the lobby preferences with LAN. Account edits
//! stay on this screen and leave it only when Query or Update is pressed.
use super::*;
use ee_won_lobby::lanview::{self, InternetOptionFlag as Internet, LobbyOptionFlag as Common};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    common: [String; 7],
    internet: [String; 4],
    fields: [String; 4],
    errors: [String; 4],
    speeds: [String; 6],
    speed: String,
    default_tab: String,
    reset: String,
    restore: String,
    adapter: String,
    public: String,
    local: String,
    account: String,
    newsletter: String,
    query: String,
    update: String,
}

impl Labels {
    pub(super) fn read(get: impl Fn(&str, &str) -> String) -> Self {
        let option = |name: &str| get("LobbyOptions", name);
        let account = |name: &str| get("UpdateAccountCtrl", name);
        Self {
            common: [
                "ShowBanners",
                "LobbySoundEffects",
                "ChatSoundEffects",
                "StagingSoundEffects",
                "LobbyMusic",
                "ShowGamesInProgress",
                "ShowConfirmations",
            ]
            .map(option),
            internet: ["AutoAFK", "AutoPingGames", "FilterDirtyWords", "AnonymousToFriends"].map(option),
            fields: ["OldPassword", "NewPassword", "ConfirmPassword", "NewEmail"].map(account),
            errors: ["OldPasswordDesc", "NewPasswordDesc", "ConfirmPasswordDesc", "EmailDesc"].map(account),
            speeds: std::array::from_fn(|i| option(&format!("Speed{}", i + 1))),
            speed: option("ConnectionSpeed"),
            default_tab: option("DefaultTab"),
            reset: option("ResetFilters"),
            restore: option("RestoreDefaults"),
            adapter: option("ChooseNetworkAdapter"),
            public: option("PublicAddress"),
            local: option("LocalAddress"),
            account: option("Account"),
            newsletter: account("NewsletterText"),
            query: account("QueryAccount"),
            update: account("UpdateAccount"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub common: lanview::LobbyOptionsState,
    pub internet: [bool; 4],
    pub account: lanview::AccountProfile,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            common: lanview::LobbyOptionsState { show_games_in_progress: true, ..Default::default() },
            internet: [false; 4],
            account: Default::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Shared(Common, bool),
    Internet(Internet, bool),
    Speed(usize),
    Tab(String),
    ResetFilters,
    Restore,
    Adapter,
    Profile(CurrentPassword, Option<lanview::ProfileUpdate>),
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct CurrentPassword(String);
impl std::fmt::Debug for CurrentPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<masked>")
    }
}

#[cfg(not(test))]
impl Change {
    pub(crate) fn apply(self) {
        if !lanview::on_internet_screen() {
            return;
        }
        match self {
            Self::Shared(flag, v) => lanview::set_lobby_option_flag(flag, v),
            Self::Internet(flag, v) => lanview::set_internet_option_flag(flag, v),
            Self::Speed(i) => lanview::set_connection_speed_index(i),
            Self::Tab(t) => lanview::set_default_tab(&t),
            Self::ResetFilters => lanview::reset_filters(),
            Self::Restore => lanview::restore_defaults(),
            Self::Adapter => lanview::choose_network_adapter_dialog(),
            Self::Profile(current, edit) => lanview::request_profile(&current.0, edit.as_ref()),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Edit {
    Change(Change),
    Field(usize, String),
    Newsletter,
    Query,
    Update,
}

impl std::fmt::Debug for Edit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Field(i, _) => write!(f, "Field({i}, <masked>)"),
            Self::Change(change) => change.fmt(f),
            Self::Newsletter => f.write_str("Newsletter"),
            Self::Query => f.write_str("Query"),
            Self::Update => f.write_str("Update"),
        }
    }
}

#[derive(Default)]
pub(super) struct Form {
    pub(super) open: bool,
    current: CurrentPassword,
    update: lanview::ProfileUpdate,
    confirmation: String,
}

impl Form {
    pub(super) fn for_session(s: &WonInternetSnapshot) -> Self {
        let mut form = Self::default();
        if s.is_logged_in && !s.texts.options.is_empty() && s.settings.common.default_tab == s.texts.options {
            form.open = true;
            form.receive(&s.settings.account);
        }
        form
    }

    pub(super) fn receive(&mut self, profile: &lanview::AccountProfile) {
        self.update.email.clone_from(&profile.email);
        self.update.newsletter = profile.newsletter;
    }

    fn valid(&self) -> bool {
        !self.current.0.is_empty()
            && self.update.password == self.confirmation
            && self.update.valid_password()
            && self.update.valid_email()
    }
}

impl WonRootScreen {
    pub(super) fn options_active(&self) -> bool {
        self.options.open
            && self.snapshot.is_logged_in
            && self.snapshot.sub_view == WonSubView::InternetLobby
            && self.lobby_modal == LobbyModal::None
    }

    pub(super) fn edit_options(&mut self, edit: Edit) -> Vec<WonInternetAction> {
        if !self.options_active() {
            return vec![];
        }
        let form = &mut self.options;
        let change = match edit {
            Edit::Change(c) => {
                if matches!(c, Change::ResetFilters | Change::Restore) {
                    self.snapshot.game_filter = GameFilter::All;
                    self.snapshot.server_list = Default::default();
                }
                c
            }
            Edit::Field(i, v) => {
                let field = match i {
                    0 => &mut form.current.0,
                    1 => &mut form.update.password,
                    2 => &mut form.confirmation,
                    3 => &mut form.update.email,
                    _ => return vec![],
                };
                *field = v.chars().take(if i == 3 { 256 } else { 65 }).collect();
                return vec![];
            }
            Edit::Newsletter => {
                form.update.newsletter = !form.update.newsletter;
                return vec![];
            }
            Edit::Query if !form.current.0.is_empty() => Change::Profile(form.current.clone(), None),
            Edit::Update if form.valid() => Change::Profile(form.current.clone(), Some(form.update.clone())),
            _ => return vec![],
        };
        vec![WonInternetAction::Settings(change)]
    }

    pub(super) fn push_options<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let won = &self.assets.won;
        let t = &self.snapshot.texts;
        let labels = &t.settings;
        let settings = &self.snapshot.settings;
        let shared = &settings.common;
        let form = &self.options;
        let body = self.assets.fonts.get(LobbyFontId::Default);
        let px = body.px(sy) as f32;
        let mut place = |rect, element: Element<'a, Message, R>| {
            layers.push(place_in_tab_bg(rect, won.layout.root.tab_bg, size, element))
        };
        for rect in [[38., 125., 574., 495.], [38., 506., 574., 656.], [590., 125., 986., 656.]] {
            place(rect, skin::EtchedFrame3D { fill: Some(skin::TRANSLUCENT_BG) }.into());
        }
        let label = |s: &str| self.label(s, LobbyFontId::Default, sy, skin::TEXT_NORMAL);
        let check = |key, label: &str, checked, edit| {
            let widget = WonCheck::new(won.checkbox.clone(), checked, label.to_owned(), px, sx, sy)
                .lobby_font(&self.fonts, body, sy)
                .on_press_maybe(Some(Message::Settings(edit)));
            ProbeWrap::new(key, label.to_owned(), widget).into()
        };
        place([55., 140., 538., 170.], self.label(&t.options, LobbyFontId::Title, sy, skin::TEXT_ACTIVE));
        for (i, (key, flag, value)) in [
            ("won_opt_banners", Common::ShowBanners, shared.show_banners),
            ("won_opt_lobby_sound", Common::LobbySoundEffects, shared.lobby_sound_effects),
            ("won_opt_chat_sound", Common::ChatSoundEffects, shared.chat_sound_effects),
            ("won_opt_stage_sound", Common::StagingSoundEffects, shared.staging_sound_effects),
            ("won_opt_music", Common::LobbyMusic, shared.lobby_music),
            ("won_opt_progress", Common::ShowGamesInProgress, shared.show_games_in_progress),
            ("won_opt_confirm", Common::ShowConfirmations, shared.show_confirmations),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 178. + i as f32 * 35.;
            place(
                [55., y, 326., y + 29.],
                check(key, &labels.common[i], value, Edit::Change(Change::Shared(flag, !value))),
            );
        }
        for (i, (key, flag)) in [
            ("won_opt_afk", Internet::AutoAfk),
            ("won_opt_ping", Internet::AutoPingGames),
            ("won_opt_language", Internet::FilterDirtyWords),
            ("won_opt_anonymous", Internet::AnonymousToFriends),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 302. + i as f32 * 33.;
            let value = settings.internet[i];
            place(
                [339., y, 561., y + 28.],
                check(key, &labels.internet[i], value, Edit::Change(Change::Internet(flag, !value))),
            );
        }
        let tabs = [&t.quick_play, &t.lobby, &t.news, &t.options, &t.help];
        let n = tabs.iter().position(|v| **v == shared.default_tab).unwrap_or(0);
        let speed = shared.connection_speed_index.min(5);
        for (y, key, title, value, change) in [
            (174., "won_opt_tab", &labels.default_tab, tabs[n], Change::Tab(tabs[(n + 1) % tabs.len()].clone())),
            (234., "won_opt_speed", &labels.speed, &labels.speeds[speed], Change::Speed((speed + 1) % 6)),
        ] {
            place([339., y, 561., y + 23.], label(title));
            let combo = skin::WonCombo::new(won.combo_button.clone(), value.clone(), px, sx, sy, true)
                .lobby_font(&self.fonts, body, sy)
                .on_press_maybe(Some(Message::Settings(Edit::Change(change))));
            place([339., y + 23., 552., y + 52.], ProbeWrap::new(key, value.clone(), combo).into());
        }
        place([56., 522., 556., 551.], label(&format!("{} {}", labels.public, shared.public_address)));
        place([56., 555., 556., 584.], label(&format!("{} {}", labels.local, shared.local_address)));
        place(
            [608., 140., 972., 171.],
            self.label(
                &format!("{}  {}", labels.account, self.snapshot.username),
                LobbyFontId::Title,
                sy,
                skin::TEXT_ACTIVE,
            ),
        );
        let errors = [
            settings.account.password_error,
            !form.update.valid_password(),
            form.update.password != form.confirmation,
            !form.update.valid_email(),
        ];
        for (i, (key, value)) in [
            ("won_profile_old", &form.current.0),
            ("won_profile_new", &form.update.password),
            ("won_profile_confirm", &form.confirmation),
            ("won_profile_email", &form.update.email),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 181. + i as f32 * 81.;
            place([608., y, 971., y + 21.], label(&labels.fields[i]));
            let input = text_input("", value)
                .on_input(move |s| Message::Settings(Edit::Field(i, s)))
                .secure(i != 3)
                .size(px)
                .font(theme::sans(iced_core::font::Weight::Normal))
                .padding([2. * sy, 5. * sx])
                .style(transparent_input_style);
            let shown = if i == 3 { value.clone() } else { "*".repeat(value.chars().count()) };
            let input = Stack::with_children(vec![
                Element::from(SunkenFrame3D { thickness: 2., fill: Some(Color::BLACK) }),
                container(ProbeWrap::new(key, shown, input))
                    .padding([2. * sy, 2. * sx])
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into(),
            ]);
            place([608., y + 22., 968., y + 51.], input.into());
            if errors[i] {
                place(
                    [608., y + 53., 971., y + 78.],
                    self.label(&labels.errors[i], LobbyFontId::Default, sy, Color::from_rgb8(255, 155, 125)),
                );
            }
        }
        let newsletter =
            self.paragraph(&labels.newsletter, LobbyFontId::Default, sy, skin::TEXT_NORMAL, 326. * sx, false);
        place([640., 510., 968., 592.], newsletter);
        place([608., 510., 968., 573.], check("won_profile_newsletter", "", form.update.newsletter, Edit::Newsletter));
        for (rect, key, text, edit, enabled) in [
            ([56., 444., 285., 480.], "won_opt_reset", &labels.reset, Edit::Change(Change::ResetFilters), true),
            ([310., 444., 553., 480.], "won_opt_restore", &labels.restore, Edit::Change(Change::Restore), true),
            ([122., 599., 488., 637.], "won_opt_adapter", &labels.adapter, Edit::Change(Change::Adapter), true),
            ([608., 599., 777., 637.], "won_profile_query", &labels.query, Edit::Query, !form.current.0.is_empty()),
            ([790., 599., 968., 637.], "won_profile_update", &labels.update, Edit::Update, form.valid()),
        ] {
            let button =
                self.option_button(text.clone(), sx, sy).on_press_maybe(enabled.then_some(Message::Settings(edit)));
            place(rect, ProbeWrap::new(key, text.clone(), button).into());
        }
    }
}
