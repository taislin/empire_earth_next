//! Expanded game rows and the game options menu shared by all browser lists.
use super::skin::{WonButton, WonSkinAssets};
use ee_iced::{Element, ProbeWrap, UiRenderer};
pub use ee_won_lobby::lanview::server::{Details, Request, Server};
use ee_won_lobby::lanview::GameOption::{self, *};
use iced_core::{Color, Length};
use iced_widget::{column, container, mouse_area, row, text};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub server: Server,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Menu,
    Close,
    Join,
    Activate,
    Remove,
    Request(Request),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event(pub Target, pub Choice);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    buttons: [String; 7],
    querying: String,
    failed: String,
    pub pinging: String,
    players: String,
    labels: [String; 15],
    choices: [Vec<String>; 15],
}

impl Labels {
    pub fn read(get: impl Fn(&str, &str) -> String) -> Self {
        let opt = |n: &str| get("GameOptionsCtrl", n);
        let numbered = |prefix, count| (1..=count).map(|i| opt(&format!("{prefix}{i}"))).collect();
        let flags = || vec![opt("OptionOff"), opt("OptionOn")];
        let menu = |name| get("GameOptionsPopup", name);
        Self {
            buttons: [
                menu("Join"),
                menu("Ping"),
                menu("QueryDetails"),
                menu("ShowDetails"),
                menu("HideDetails"),
                menu("Remove"),
                get("LobbyGlobal", "Cancel"),
            ],
            querying: get("ServerListCtrl", "Querying"),
            failed: get("ServerListCtrl", "QueryFailed"),
            pinging: get("ServerListCtrl", "Pinging"),
            players: get("EELobbyInterface", "Players"),
            labels: [
                "GameType",
                "MapSize",
                "MapType",
                "Resources",
                "StartingEpoch",
                "EndingEpoch",
                "GameVariant",
                "DifficultyLevel",
                "GameSpeed",
                "GameUnitLimit",
                "NumberOfWonders",
                "RevealMap",
                "UseCustomCivs",
                "LockTeams",
                "LockSpeed",
            ]
            .map(opt),
            choices: [
                numbered("GameType", 3),
                numbered("MapSize", 6),
                vec![],
                numbered("Resources", 5),
                numbered("Epoch", 16),
                numbered("Epoch", 16),
                numbered("GameVariant", 2),
                numbered("Difficulty", 3),
                numbered("GameSpeed", 4),
                vec![],
                vec![opt("WondersOff")],
                flags(),
                flags(),
                flags(),
                flags(),
            ],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu(Option<Target>);
impl Menu {
    pub fn close(&mut self) {
        self.0 = None;
    }
    pub fn retain(&mut self, valid: impl Fn(&Target) -> bool) {
        if self.0.as_ref().is_some_and(|t| !valid(t)) {
            self.close()
        }
    }

    pub fn accept(&mut self, event: &Event, details: &Details, joinable: bool) -> bool {
        let Event(target, choice) = event;
        let open = self.0.take().as_ref() == Some(target);
        match choice {
            Choice::Menu => {
                self.0 = Some(target.clone());
                false
            }
            Choice::Close => false,
            Choice::Join => open && joinable,
            Choice::Activate => joinable,
            Choice::Remove => open && matches!(target.server, Server::Direct(_)),
            Choice::Request(Request::Ping) => open && !matches!(target.server, Server::Lan(_)) && details.can_query,
            Choice::Request(Request::Query) => open && details.can_query,
            Choice::Request(Request::Show) => !details.show,
            Choice::Request(Request::Hide) => details.show,
        }
    }
}

pub struct Row<'a, M> {
    pub target: Target,
    pub joinable: bool,
    pub details: &'a Details,
    pub map: &'a str,
    pub labels: &'a Labels,
    pub menu: &'a Menu,
    pub skin: &'a WonSkinAssets,
    pub scale: [f32; 2],
    pub message: fn(Event) -> M,
}

impl<M: Clone + 'static> Row<'_, M> {
    fn action(&self, choice: Choice) -> M {
        (self.message)(Event(self.target.clone(), choice))
    }

    pub fn toggle<'a, R: UiRenderer + 'static>(&self, icon: Element<'a, M, R>, first: bool) -> Element<'a, M, R> {
        let action = if self.details.show { Request::Hide } else { Request::Show };
        let button = mouse_area(icon).on_press(self.action(Choice::Request(action)));
        if first {
            ProbeWrap::new("won_game_info", self.target.name.clone(), button).into()
        } else {
            button.into()
        }
    }

    /// The icon consumes its own presses before they reach this area. The click
    /// counter follows a visual row, so only activate if the first click selected
    /// this game and a refresh hasn't moved a different game into its place.
    pub fn button<'a, R: UiRenderer + 'static>(
        &self,
        cells: impl Into<Element<'a, M, R>>,
        select: M,
        selected: bool,
    ) -> iced_widget::Button<'a, M, iced_core::Theme, R> {
        let activate = if selected && self.joinable { self.action(Choice::Activate) } else { select.clone() };
        let area = mouse_area(cells).on_press(select.clone()).on_double_click(activate);
        iced_widget::button(area).on_press(select).width(Length::Fill).padding(0)
    }

    pub fn wrap<'a, R: UiRenderer + 'static>(&self, first: bool, button: Element<'a, M, R>) -> Element<'a, M, R> {
        let row = mouse_area(button).on_right_press(self.action(Choice::Menu));
        let menu = self.menu.0.as_ref() == Some(&self.target);
        if !menu && !self.details.show {
            return row.into();
        }
        let mut rows = column![row].width(Length::Fill);
        if menu {
            rows = rows.push(self.menu_bar());
        }
        if self.details.show {
            let sheet = self.sheet();
            if first && self.details.options.is_some() {
                rows = rows.push(ProbeWrap::new("won_game_details", self.target.name.clone(), sheet));
            } else {
                rows = rows.push(sheet);
            }
        }
        rows.into()
    }

    fn menu_bar<'a, R: UiRenderer + 'static>(&self) -> Element<'a, M, R> {
        let [sx, sy] = self.scale;
        let mut buttons = row![].spacing(3. * sx).width(Length::Fill);
        let add = |key, index: usize, action| {
            let label = self.labels.buttons[index].clone();
            let button = WonButton::new(self.skin.option_button.clone(), label.clone(), (11. * sy).max(8.), sx, sy)
                .translucent(true)
                .on_press(self.action(action));
            // One row at most can own the menu, keeping the probe keys unique.
            (key, label, button)
        };
        let mut items = vec![];
        if self.joinable {
            items.push(add("won_game_menu_join", 0, Choice::Join));
        }
        if self.details.can_query {
            if !matches!(self.target.server, Server::Lan(_)) {
                items.push(add("won_game_menu_ping", 1, Choice::Request(Request::Ping)));
            }
            items.push(add("won_game_menu_query", 2, Choice::Request(Request::Query)));
        }
        if self.details.show {
            items.push(add("won_game_menu_hide", 4, Choice::Request(Request::Hide)));
        } else {
            items.push(add("won_game_menu_show", 3, Choice::Request(Request::Show)));
        }
        if matches!(self.target.server, Server::Direct(_)) {
            items.push(add("won_game_menu_remove", 5, Choice::Remove));
        }
        items.push(add("won_game_menu_cancel", 6, Choice::Close));
        for (key, label, button) in items {
            buttons = buttons.push(container(ProbeWrap::new(key, label, button)).width(Length::Fill).height(24. * sy));
        }
        buttons.into()
    }

    fn sheet<'a, R: UiRenderer + 'static>(&self) -> Element<'a, M, R> {
        let [sx, sy] = self.scale;
        let cell = |label: String, color| -> Element<'a, M, R> {
            container(text(label).size((12. * sy).max(8.)).color(color).wrapping(iced_core::text::Wrapping::None))
                .width(Length::Fill)
                .height((16. * sy).max(11.))
                .clip(true)
                .into()
        };
        let Some(options) = self.details.options else {
            let status = if self.details.querying { &self.labels.querying } else { &self.labels.failed };
            return container(cell(status.clone(), Color::WHITE)).padding([4. * sy, 40. * sx]).into();
        };
        let value = |key: GameOption| {
            let v = options.get(key);
            match key {
                MapType => self.map.to_owned(),
                UnitLimit => v.to_string(),
                Wonders if v != 0 => v.to_string(),
                _ => self.labels.choices[key as usize].get(v as usize).cloned().unwrap_or_default(),
            }
        };
        let pair = |keys: &[GameOption]| -> Element<'a, M, R> {
            let mut words = column![].width(Length::Fill);
            let mut values = column![].width(Length::Fill);
            for &key in keys {
                words = words.push(cell(self.labels.labels[key as usize].clone(), super::skin::TEXT_ACTIVE));
                values = values.push(cell(value(key), Color::WHITE));
            }
            row![words, values].spacing(4. * sx).width(Length::FillPortion(2)).into()
        };
        let mut players = column![cell(self.labels.players.clone(), super::skin::TEXT_ACTIVE)].width(Length::Fill);
        for player in &self.details.players {
            players = players.push(cell(player.clone(), Color::WHITE));
        }
        container(
            row![
                pair(&[GameType, MapSize, MapType, Resources, StartEpoch, EndEpoch, UnitLimit, Variant]),
                pair(&[Difficulty, Speed, RevealMap, CustomCivs, LockTeams, LockSpeed, Wonders]),
                players,
            ]
            .spacing(6. * sx)
            .width(Length::Fill),
        )
        .padding([4. * sy, 12. * sx])
        .width(Length::Fill)
        .into()
    }
}
