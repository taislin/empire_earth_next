//! Shared LAN, Direct Connect and Internet game browser column controls.
//! Sorting always carries the original row index alongside the displayed row.
use super::super::{
    lan_lobby::LanGameRow,
    won_internet::{GameStatus, WonGameRow},
};
use super::skin::WonSkinAssets;
use ee_iced::{Element, ProbeWrap, UiRenderer};
pub use ee_won_lobby::server_filter::PresetChange;
use ee_won_lobby::server_filter::{Field, Presets};
use iced_core::{Color, Length};
use iced_widget::{column, container, image, mouse_area, pick_list, row, text_input, Space, Stack};
use std::cmp::{Ordering, Reverse};
use std::collections::BTreeMap;
use std::net::Ipv4Addr;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Column {
    Icon,
    Skill,
    Name,
    Address,
    Epoch,
    MapType,
    Players,
    Ping,
    Status,
}

use Column::*;
impl Column {
    fn field(self) -> Option<Field> {
        Some(match self {
            Skill => Field::Skill,
            Name => Field::Name,
            Address => Field::Address,
            Epoch => Field::Epoch,
            MapType => Field::MapType,
            Players => Field::Players,
            Ping => Field::Ping,
            Icon | Status => return None,
        })
    }

    fn keys(self) -> (&'static str, &'static str) {
        match self {
            Icon => ("won_sort_icon", ""),
            Skill => ("won_sort_skill", "won_filter_skill"),
            Name => ("won_sort_name", "won_filter_name"),
            Address => ("won_sort_address", "won_filter_address"),
            Epoch => ("won_sort_epoch", "won_filter_epoch"),
            MapType => ("won_sort_map", "won_filter_map"),
            Players => ("won_sort_players", "won_filter_players"),
            Ping => ("won_sort_ping", "won_filter_ping"),
            Status => ("won_sort_status", ""),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Labels {
    presets: Presets,
    clear: String,
    ping_summary: String,
    stop: String,
    add_remove: String,
    add: String,
    remove: String,
    open: String,
    full: String,
    not_full: String,
    epochs: Vec<String>,
}

impl Labels {
    pub fn status<'a>(
        &'a self,
        pending: usize,
        refresh: &'a str,
        summary: &str,
        shown: usize,
        total: &str,
    ) -> (&'a str, String) {
        use ee_won_lobby::lobbystrings::fill;
        if pending == 0 {
            (refresh, fill(summary, &[&shown.to_string(), total]))
        } else {
            (&self.stop, fill(&self.ping_summary, &[&pending.to_string()]))
        }
    }

    // An empty column is a saved choice. Only a missing column uses its defaults.
    pub fn restore_presets(&mut self, saved: Presets) {
        self.presets.extend(saved);
    }

    fn choices(&self, col: Column, value: &str) -> Vec<Pick> {
        let Some(field) = col.field() else { return vec![] };
        let saved = self.presets.get(&field).map_or(&[][..], Vec::as_slice);
        let remove = saved.iter().any(|v| v == value);
        let mut choices = vec![Pick { label: self.clear.clone(), edit: Edit::Filter(col, String::new()) }];
        let label = if value.is_empty() {
            self.add_remove.clone()
        } else {
            let prefix = if remove { &self.remove } else { &self.add };
            format!("{prefix}{value}\")")
        };
        choices.push(Pick { label, edit: Edit::Preset(col, value.to_owned(), remove) });
        choices.extend(saved.iter().map(|v| Pick { label: v.clone(), edit: Edit::Filter(col, v.clone()) }));
        choices
    }

    pub fn read(get: impl Fn(&str, &str) -> String) -> Self {
        let list = |values: String| values.split(',').map(|v| v.trim().to_owned()).collect();
        Self {
            presets: Presets::from([
                (Field::Skill, list(get("ServerListCtrl", "SkillCombo"))),
                (Field::Players, list(get("ServerListCtrl", "NumPlayersCombo"))),
                (Field::Ping, list(get("ServerListCtrl", "PingCombo"))),
            ]),
            ping_summary: get("ServerListCtrl", "ListPingSummary"),
            stop: get("ServerListCtrl", "StopRefresh"),
            clear: get("ServerListCtrl", "NoFilter"),
            add_remove: get("ServerListCtrl", "AddRemove"),
            add: get("ServerListCtrl", "Add"),
            remove: get("ServerListCtrl", "Remove"),
            open: get("ServerListCtrl", "OpenFilter"),
            full: get("ServerListCtrl", "FullFilter"),
            not_full: get("ServerListCtrl", "NotFullFilter"),
            epochs: (1..=16).map(|id| get("GameOptionsCtrl", &format!("Epoch{id}"))).collect(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Edit {
    Sort(Column),
    Filter(Column, String),
    Preset(Column, String, bool),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Pick {
    label: String,
    edit: Edit,
}

impl std::fmt::Display for Pick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Filters {
    order: Option<(Column, bool)>,
    values: BTreeMap<Column, String>,
}

pub struct Game<'a> {
    name: &'a str,
    address: &'a str,
    epoch: &'a str,
    map: &'a str,
    players: u16,
    capacity: u16,
    skill: u8,
    ping: Option<u16>,
    joinable: bool,
    running: bool,
    protected: bool,
}

pub trait GameRow {
    fn game(&self) -> Game<'_>;
}

impl GameRow for LanGameRow {
    fn game(&self) -> Game<'_> {
        Game {
            name: &self.name,
            address: &self.address,
            epoch: &self.starting_epoch,
            map: &self.map_type,
            players: self.players,
            capacity: self.max_players,
            skill: self.skill,
            ping: self.ping,
            joinable: self.joinable,
            running: self.in_progress,
            protected: self.has_password,
        }
    }
}

impl GameRow for WonGameRow {
    fn game(&self) -> Game<'_> {
        Game {
            name: &self.name,
            address: "",
            epoch: &self.starting_epoch,
            map: &self.map_type,
            players: self.players.into(),
            capacity: self.max_players.into(),
            skill: self.skill_level,
            ping: self.ping_ms,
            joinable: self.is_joinable(),
            running: self.status == GameStatus::InProgress,
            protected: self.has_password,
        }
    }
}

impl<'a> Game<'a> {
    fn text(&self, col: Column) -> &'a str {
        match col {
            Name => self.name,
            Address => self.address,
            Epoch => self.epoch,
            MapType => self.map,
            _ => "",
        }
    }

    fn compare(&self, b: &Self, col: Column, labels: &Labels) -> Ordering {
        let address = |s: &str| {
            let (ip, port) = s.split_once(':').unwrap_or((s, "0"));
            (ip.parse::<Ipv4Addr>().ok(), port.parse::<u16>().ok())
        };
        let epoch = |s: &str| labels.epochs.iter().position(|e| e == s);
        let text_order = || self.text(col).to_lowercase().cmp(&b.text(col).to_lowercase());
        match col {
            Icon => (self.running, self.protected).cmp(&(b.running, b.protected)),
            Status => (self.running, !self.joinable).cmp(&(b.running, !b.joinable)),
            Skill => self.skill.cmp(&b.skill),
            Name | MapType => text_order(),
            Address => address(self.address).cmp(&address(b.address)).then_with(text_order),
            Epoch => epoch(self.epoch).cmp(&epoch(b.epoch)).then_with(text_order),
            Players => (self.players, Reverse(self.capacity)).cmp(&(b.players, Reverse(b.capacity))),
            Ping => self.ping.unwrap_or(u16::MAX).cmp(&b.ping.unwrap_or(u16::MAX)),
        }
    }
}

impl Filters {
    pub fn edit(&mut self, edit: Edit) -> Option<PresetChange> {
        match edit {
            Edit::Preset(col, value, remove) => {
                let field = col.field()?;
                if value.is_empty() || self.values.get(&col) != Some(&value) {
                    return None;
                }
                if remove {
                    self.values.remove(&col);
                }
                return Some(PresetChange { field, value, remove });
            }
            Edit::Sort(col) => self.order = Some((col, self.order == Some((col, false)))),
            Edit::Filter(col, text) => {
                if text.is_empty() {
                    self.values.remove(&col);
                } else {
                    self.values.insert(col, text);
                }
            }
        }
        None
    }

    pub fn title(&self, col: Column, label: &str) -> String {
        match self.order {
            Some((key, reverse)) if key == col => format!("{} {label}", if reverse { ">" } else { "<" }),
            _ => label.to_owned(),
        }
    }

    pub fn matches(&self, item: &impl GameRow, labels: &Labels) -> bool {
        use ee_won_lobby::server_filter::numeric_matches;
        if self.values.is_empty() {
            return true;
        }
        let row = item.game();
        let value = |col: Column| self.values.get(&col).map(String::as_str).unwrap_or_default();
        let word = |s: &str| !s.is_empty() && value(Players).split(' ').any(|w| w.eq_ignore_ascii_case(s));
        let full = row.capacity > 0 && row.players >= row.capacity;
        (!word(&labels.open) || row.joinable)
            && (!word(&labels.full) || full)
            && (!word(&labels.not_full) || !full)
            && numeric_matches(value(Players), row.players.into())
            && numeric_matches(value(Skill), row.skill.into())
            // Ping presets refer to connection quality, while the sort uses milliseconds.
            && numeric_matches(value(Ping), 10 - i32::from(row.ping.unwrap_or(u16::MAX)) / 100)
            && [Name, Address, Epoch, MapType].into_iter().all(|col| {
                value(col).is_empty() || row.text(col).to_lowercase().contains(&value(col).to_lowercase())
            })
    }

    pub fn visible<'a, G: GameRow>(&self, games: &'a [G], labels: &Labels) -> Vec<(usize, &'a G)> {
        let mut rows: Vec<_> = games.iter().enumerate().filter(|(_, g)| self.matches(*g, labels)).collect();
        if let Some((col, reverse)) = self.order {
            rows.sort_by(|(_, a), (_, b)| {
                let order = a.game().compare(&b.game(), col, labels);
                if reverse {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        rows
    }
}

pub struct Header<'a, M> {
    pub filters: &'a Filters,
    pub labels: &'a Labels,
    pub skin: &'a WonSkinAssets,
    pub scale: [f32; 2],
    pub message: fn(Edit) -> M,
}

impl<M: Clone + 'static> Header<'_, M> {
    pub fn cell<'a, R: UiRenderer + 'static>(
        &self,
        col: Column,
        label: &str,
        width: Length,
        button: Element<'a, M, R>,
    ) -> Element<'a, M, R> {
        let [sx, sy] = self.scale;
        let message = self.message;
        let (sort_key, filter_key) = col.keys();
        let top = ProbeWrap::new(sort_key, label.to_owned(), mouse_area(button).on_press(message(Edit::Sort(col))));
        let height = Length::Fixed(22.0 * sy);
        let bottom: Element<'a, M, R> = if filter_key.is_empty() {
            Space::new().width(Length::Fill).height(height).into()
        } else {
            let value = self.filters.values.get(&col).cloned().unwrap_or_default();
            let input = text_input("", &value)
                .on_input(move |v| message(Edit::Filter(col, v)))
                .padding([2.0 * sy, 3.0 * sx])
                .size(13.0 * sy)
                .width(Length::Fill)
                .style(|_, status| text_input::Style {
                    background: if matches!(status, text_input::Status::Focused { .. }) {
                        Color::BLACK
                    } else {
                        Color::TRANSPARENT
                    }
                    .into(),
                    border: Default::default(),
                    icon: Color::WHITE,
                    value: Color::WHITE,
                    placeholder: Color::TRANSPARENT,
                    selection: Color::from_rgb(0.18, 0.3, 0.6),
                });
            let arrow = image(self.skin.combo_button.baked_18x21[0].clone())
                .width(Length::Fixed(18.0 * sx))
                .height(Length::Fixed(21.0 * sy))
                .filter_method(iced_core::image::FilterMethod::Nearest)
                .content_fit(iced_core::ContentFit::Fill);
            // The full-width menu sits behind the editable area. The exposed arrow opens it.
            let choices = self.labels.choices(col, &value);
            let selected = choices.iter().find(|p| matches!(&p.edit, Edit::Filter(_, v) if v == &value)).cloned();
            let menu = pick_list(choices, selected, move |pick: Pick| message(pick.edit))
                .width(Length::Fill)
                .padding([3.0 * sy, 2.0 * sx])
                .text_size(13.0 * sy)
                .handle(pick_list::Handle::None)
                .style(|_, _| pick_list::Style {
                    background: Color::TRANSPARENT.into(),
                    border: Default::default(),
                    text_color: Color::TRANSPARENT,
                    placeholder_color: Color::TRANSPARENT,
                    handle_color: Color::TRANSPARENT,
                });
            Stack::new()
                .width(Length::Fill)
                .height(height)
                .push(menu)
                .push(row![ProbeWrap::new(filter_key, value, input), arrow].width(Length::Fill).height(height))
                .into()
        };
        container(column![top, bottom].width(Length::Fill)).width(width).height(Length::Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_won_lobby::lobbystrings::LobbyStrings;

    fn labels() -> Labels {
        let mut en = LobbyStrings::default();
        en.parse(include_str!("../../../../../src/Empire Earth/Language/WONLobby/en/_LobbyResource.cfg"));
        Labels::read(|r, n| en.get(r, n).unwrap_or_default().to_owned())
    }

    #[test]
    fn the_preset_row_tracks_the_edit_and_removes_only_exact_matches() {
        let mut labels = labels();
        let mut filters = Filters::default();
        assert_eq!(labels.choices(Name, "")[0].label, "(No Filter)");
        assert_eq!(labels.choices(Name, "")[1].label, "(Add/Remove)");
        let text = "Équipe";
        let add = labels.choices(Name, text)[1].clone();
        assert_eq!(add.label, "(Add \"Équipe\")");
        assert!(filters.edit(add.edit.clone()).is_none());
        filters.edit(Edit::Filter(Name, text.into()));
        assert_eq!(
            filters.edit(add.edit),
            Some(PresetChange { field: Field::Name, value: text.into(), remove: false })
        );
        labels.restore_presets(Presets::from([(Field::Name, vec![text.into()]), (Field::Skill, vec![])]));
        assert_eq!(labels.choices(Name, "équipe")[1].label, "(Add \"équipe\")");
        let choices = labels.choices(Name, text);
        assert_eq!(choices[1].label, "(Remove \"Équipe\")");
        assert_eq!(choices[2].edit, Edit::Filter(Name, text.into()));
        assert_eq!(
            filters.edit(choices[1].edit.clone()),
            Some(PresetChange { field: Field::Name, value: text.into(), remove: true })
        );
        assert!(!filters.values.contains_key(&Name));
        assert_eq!(labels.choices(Skill, "").len(), 2);
    }
}
