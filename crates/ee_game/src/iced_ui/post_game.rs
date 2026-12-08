//! The post-game summary screen (form 25, `post_game_summary_screen`) in iced: the victory/defeat backdrop,
//! the seven tabs (Summary, Time Line, Military, Economy, Epoch, Society, Misc), the player roster with colour
//! badges and Time Line series checkboxes, proportional stat bars with gold-star leaders, Next Graph cycling,
//! and the Exit button (`EE_SCREENS_PGS_EXIT`).
//!
//! All tab switches, checkbox toggles, Next Graph presses, and Exit dispatch through `screens::post_game::dispatch`
//! over `PostGameHost`, keeping preferences (`mLastOpenPostGameStatsPage`), campaign progression, and stats reports
//! identical to the toolkit form.

use ee_iced::{Element, FlatButton, PanelSkin, SkinnedPanel, SkinnedToggle, UiRenderer};
use iced_core::{Border, Color, ContentFit, Length, Rectangle, Size};
use iced_widget::{container, image, text, Space, Stack};

use super::theme::{self, ControlSkins, DESIGN};
use super::toolkit_text::{Align, ControlFont, FontCache, FontScale, TextLayout};
use crate::screens::menus::EE_SCREENS_TEXT_STRING;
use crate::screens::post_game::{
    EeScreensPgsHistory, EeScreensPgsRecord, PostGameHost, EE_SCREENS_GAME_PGS_PAGE, EE_SCREENS_PGS_CHECKED,
    EE_SCREENS_PGS_EXIT, EE_SCREENS_PGS_NEXT_GRAPH, EE_SCREENS_PGS_TAB, EE_SCREENS_PGS_UNCHECKED,
    EE_SCREENS_TEXT_PGS_NAME,
};

/// Panel rectangles (`dbuiback.csv`: `post_game_summary_graph_bg`).
const MAIN_PANEL_RECT: [f32; 4] = [0.029325513, 0.08604954, 0.9814272, 0.9322034];
const TITLE_RECT: [f32; 4] = [0.0196, 0.0978, 0.9814, 0.1434];
const GRAPH_RECT: [f32; 4] = [0.2444, 0.1565, 0.9238, 0.8540];
pub(crate) const EXIT_RECT: [f32; 4] = [0.4027, 0.9387, 0.5982, 0.9713];
pub(crate) const NEXT_GRAPH_RECT: [f32; 4] = [0.5103, 0.8553, 0.6579, 0.8814];

/// Maximum players listed on the post-game summary (`dbuicontrols.csv` controls 1..=16).
pub const MAX_PLAYERS: usize = 16;

/// Player checkbox probe keys in toolkit control order (controls 17..=32).
const PLAYER_CHECKBOX_KEYS: [&str; MAX_PLAYERS] = [
    "player_1",
    "player_2",
    "player_3",
    "player_4",
    "player_5",
    "player_6",
    "player_7",
    "player_8",
    "player_9",
    "player_10",
    "player_11",
    "player_12",
    "player_13",
    "player_14",
    "player_15",
    "player_16",
];

/// String IDs (`dbuicontrols.csv` & `screens::post_game`).
const IDS_POST_GAME_STATISTICS: u32 = 31232;
const IDS_SPACED_DASH: u32 = 31282;
const IDS_EXIT: u32 = 31236;
const IDS_NEXT_GRAPH: u32 = 31276;
const IDS_CHECKBOX_HELP: u32 = 31246;
const IDS_OVER_TIME: u32 = 31233;
const IDS_NA: u32 = 31281;
const IDS_STAT_SERIES_FIRST: u32 = 31200;

/// Active post-game summary tab (1-based page indices 1..=7 match `screens::post_game`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Summary = 0,
    TimeLine = 1,
    Military = 2,
    Economy = 3,
    Epoch = 4,
    Society = 5,
    Misc = 6,
}

impl Tab {
    pub const ALL: [Tab; 7] =
        [Tab::Summary, Tab::TimeLine, Tab::Military, Tab::Economy, Tab::Epoch, Tab::Society, Tab::Misc];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_page(page: u32) -> Tab {
        match page {
            2 => Tab::TimeLine,
            3 => Tab::Military,
            4 => Tab::Economy,
            5 => Tab::Epoch,
            6 => Tab::Society,
            7 => Tab::Misc,
            _ => Tab::Summary,
        }
    }

    pub const fn event(self) -> u32 {
        EE_SCREENS_PGS_TAB + self as u32
    }
}

/// Tab metadata in exact toolkit control order (controls 34..=40).
pub struct TabDef {
    pub tab: Tab,
    pub key: &'static str,
    pub label_id: u32,
    pub help_id: u32,
    pub rect: [f32; 4],
}

pub const TABS: [TabDef; 7] = [
    TabDef {
        tab: Tab::Summary,
        key: "tab_summary",
        label_id: 31237,
        help_id: 31247,
        rect: [0.1095, 0.0130, 0.3040, 0.0443],
    },
    TabDef {
        tab: Tab::TimeLine,
        key: "tab_timeline",
        label_id: 31238,
        help_id: 31248,
        rect: [0.2072, 0.0456, 0.4018, 0.0769],
    },
    TabDef {
        tab: Tab::Military,
        key: "tab_military",
        label_id: 31239,
        help_id: 31249,
        rect: [0.3050, 0.0130, 0.4995, 0.0443],
    },
    TabDef {
        tab: Tab::Economy,
        key: "tab_economy",
        label_id: 31240,
        help_id: 31250,
        rect: [0.5005, 0.0130, 0.6950, 0.0443],
    },
    TabDef {
        tab: Tab::Epoch,
        key: "tab_epoch",
        label_id: 31241,
        help_id: 31251,
        rect: [0.4027, 0.0456, 0.5973, 0.0769],
    },
    TabDef {
        tab: Tab::Society,
        key: "tab_society",
        label_id: 31242,
        help_id: 31252,
        rect: [0.6960, 0.0130, 0.8905, 0.0443],
    },
    TabDef { tab: Tab::Misc, key: "tab_misc", label_id: 31244, help_id: 31253, rect: [0.5982, 0.0456, 0.7928, 0.0769] },
];

/// Column header string IDs for each stat tab (`dbuicontrols.csv`).
const SUMMARY_COL_IDS: [u32; 4] = [31239, 31240, 31241, 31242];
const MILITARY_COL_IDS: [u32; 6] = [31203, 31204, 31202, 31201, 31205, 31213];
const ECONOMY_COL_IDS: [u32; 7] = [31207, 31208, 31209, 31210, 31211, 31277, 31278];
const SOCIETY_COL_IDS: [u32; 6] = [31216, 31215, 31214, 31217, 31218, 31219];
const MISC_COL_IDS: [u32; 4] = [31279, 31220, 31221, 31280];

/// Number of Time Line graph series cycled by Next Graph (matching `screens::post_game`: 1..=30).
const TIMELINE_SERIES_COUNT: usize = 30;

/// Messages produced by the post-game summary widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    SelectTab(Tab),
    TogglePlayer(usize),
    NextGraph,
    Exit,
    Hover(Option<String>),
}

/// One player's computed statistics row read from `PostGameHost`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerStats {
    pub name: String,
    pub colour: [f32; 3],
    pub team: u32,
    pub result: i32,
    /// Summary scores: `[military, economy, epoch, society]`.
    pub summary: [u32; 4],
    /// Military: `[units_killed, units_lost, buildings_razed, buildings_lost, conversions, largest_army]`.
    pub military: [u32; 6],
    /// Economy: `[food, wood, gold, stone, iron, total_collected, total_spent]`.
    pub economy: [u32; 7],
    /// Highest epoch reached (`values[12]`).
    pub epoch_reached: u32,
    /// Society: `[wonders, heroes, villager_high, tribute_sent, tribute_received, research_count]`.
    pub society: [u32; 6],
    /// Misc: `[map_explored_pct, hot_keys, mouse_clicks, speed_rating]`.
    pub misc: [u32; 4],
    /// Raw series values `values[0..31]` for Time Line graph display.
    pub series_values: [u32; 31],
}

impl PlayerStats {
    /// Computes all tab statistics from a raw `EeScreensPgsRecord` and `EeScreensPgsHistory`, matching
    /// `screens::post_game::build_graphs` and `open`.
    pub fn from_record(name: String, rec: &EeScreensPgsRecord, history: &EeScreensPgsHistory) -> Self {
        let v = rec.values;
        let seconds = (rec.end_time as f32 * 0.001).max(0.001);
        let resource_map: [(usize, usize, usize); 5] = [(7, 2, 0), (8, 3, 1), (9, 5, 3), (10, 4, 2), (11, 6, 4)];
        let mut gathered: u32 = 0;
        let mut spent: u32 = 0;
        let mut produced: u32 = 0;
        for &(series, kind, level) in &resource_map {
            gathered = gathered.wrapping_add(v[series]);
            spent = spent.wrapping_add(rec.resources[kind]);
            produced = produced.wrapping_add(history.levels[level]);
        }
        gathered = gathered.wrapping_add(v[18]);
        let net_spent = (produced.wrapping_sub(spent).wrapping_add(gathered) as i32).max(0) as u32;
        let speed = ((v[20] as f32 * 3.0 + v[21] as f32) * 1000.0 / seconds + 0.5).max(0.0) as u32;
        let map_pct = if history.tile_count > 0 {
            ((rec.territory as f32 / history.tile_count as f32) * 100.0 + 0.5).clamp(0.0, 100.0) as u32
        } else {
            0
        };

        PlayerStats {
            name,
            colour: rec.colour,
            team: rec.team,
            result: rec.result,
            summary: [rec.military_score, rec.economy_score, rec.epoch_score, rec.tech_score],
            military: [v[3], v[4], v[2], v[1], v[5], v[13]],
            economy: [v[7], v[8], v[9], v[10], v[11], gathered, net_spent],
            epoch_reached: v[12],
            society: [v[16], rec.increases, v[14], v[17], v[18], v[19]],
            misc: [map_pct, v[20], v[21], speed],
            series_values: v,
        }
    }
}

/// Snapshot of localized strings, victory/defeat state, initial tab, and player statistics read when form 25 opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Texts {
    pub victory: bool,
    pub initial_tab: Tab,
    pub main_title_prefix: String,
    pub spaced_dash: String,
    pub exit_label: String,
    pub next_graph_label: String,
    pub checkbox_help: String,
    pub over_time: String,
    pub na_label: String,
    pub tab_labels: [String; 7],
    pub tab_helps: [String; 7],
    pub summary_cols: [String; 4],
    pub military_cols: [String; 6],
    pub economy_cols: [String; 7],
    pub society_cols: [String; 6],
    pub misc_cols: [String; 4],
    pub series_names: Vec<String>,
    pub players: Vec<PlayerStats>,
}

fn read_str(host: &mut impl PostGameHost, id: u32) -> String {
    host.text(EE_SCREENS_TEXT_STRING, id).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

impl Texts {
    /// Reads all localized strings, victory/defeat result, initial tab, and player records from `host`.
    pub fn read(host: &mut impl PostGameHost) -> Texts {
        let history = host.history();
        let current_result =
            if history.current_record >= 0 { host.record(history.current_record as u32).result } else { 0 };
        let victory = current_result == 1;
        let page = host.call(EE_SCREENS_GAME_PGS_PAGE, 0, 0, 0, 0);
        let mut initial_tab = Tab::from_page(page);
        if initial_tab == Tab::Economy && history.is_scenario {
            initial_tab = Tab::Summary;
        }

        let main_title_prefix = read_str(host, IDS_POST_GAME_STATISTICS);
        let spaced_dash = read_str(host, IDS_SPACED_DASH);
        let exit_label = read_str(host, IDS_EXIT);
        let next_graph_label = read_str(host, IDS_NEXT_GRAPH);
        let checkbox_help = read_str(host, IDS_CHECKBOX_HELP);
        let over_time = read_str(host, IDS_OVER_TIME);
        let na_label = read_str(host, IDS_NA);

        let tab_labels = std::array::from_fn(|i| read_str(host, TABS[i].label_id));
        let tab_helps = std::array::from_fn(|i| read_str(host, TABS[i].help_id));
        let summary_cols = std::array::from_fn(|i| read_str(host, SUMMARY_COL_IDS[i]));
        let military_cols = std::array::from_fn(|i| read_str(host, MILITARY_COL_IDS[i]));
        let economy_cols = std::array::from_fn(|i| read_str(host, ECONOMY_COL_IDS[i]));
        let society_cols = std::array::from_fn(|i| read_str(host, SOCIETY_COL_IDS[i]));
        let misc_cols = std::array::from_fn(|i| read_str(host, MISC_COL_IDS[i]));
        let series_names: Vec<String> =
            (1..=TIMELINE_SERIES_COUNT as u32).map(|j| read_str(host, IDS_STAT_SERIES_FIRST + j)).collect();

        let count = history.records.saturating_sub(1).min(MAX_PLAYERS as u32);
        let mut players = Vec::with_capacity(count as usize);
        for i in 1..=count {
            let rec = host.record(i);
            let name = host
                .text(EE_SCREENS_TEXT_PGS_NAME, i)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            players.push(PlayerStats::from_record(name, &rec, &history));
        }

        Texts {
            victory,
            initial_tab,
            main_title_prefix,
            spaced_dash,
            exit_label,
            next_graph_label,
            checkbox_help,
            over_time,
            na_label,
            tab_labels,
            tab_helps,
            summary_cols,
            military_cols,
            economy_cols,
            society_cols,
            misc_cols,
            series_names,
            players,
        }
    }
}

/// Graphics assets for the post-game summary (`post game victory`/`post game defeat`, `EEGenericBack`, `uicontrols`, `gold star`).
#[derive(Clone)]
pub struct Assets {
    victory_bg: iced_core::image::Handle,
    defeat_bg: iced_core::image::Handle,
    gold_star: iced_core::image::Handle,
    panel: PanelSkin,
    controls: ControlSkins,
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.victory_bg.clone(), self.defeat_bg.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets {
            victory_bg: theme::synthetic_background(90),
            defeat_bg: theme::synthetic_background(35),
            gold_star: theme::synthetic_background(220),
            panel: theme::synthetic_panel_skin(),
            controls: theme::synthetic_control_skins(),
        }
    }

    pub fn load() -> Result<Assets, String> {
        let victory_bg = theme::tiled_background("post game victory", 4, 3)?;
        let defeat_bg = theme::tiled_background("post game defeat", 4, 3)?;
        let gold_star = theme::texture("gold star")?.handle();
        let panel = theme::load_panel_skin()?;
        let controls = theme::load_control_skins()?;
        Ok(Assets { victory_bg, defeat_bg, gold_star, panel, controls })
    }
}

/// Post-game summary screen state on the graphics thread.
pub struct PostGameScreen {
    assets: Assets,
    texts: Texts,
    active_tab: Tab,
    player_enabled: [bool; MAX_PLAYERS],
    graph_index: usize,
    help: Option<String>,
    /// The toolkit's fonts for the labels (`toolkit_text`).
    fonts: FontCache,
}

/// The screen's fonts (`dbuicontrols.csv` form 25): the title `tahoma_20_bold`, the player names `tahoma_14` and the
/// column headers `tahoma_12` at the table's size; the exit button and the tabs `tahoma_14` scaled to the control.
const TITLE_FONT: ControlFont = ControlFont::tahoma(20, true, FontScale::Table);
const NAME_FONT: ControlFont = ControlFont::tahoma(14, false, FontScale::Table);
const HEADER_FONT: ControlFont = ControlFont::tahoma(12, false, FontScale::Table);
const CONTROL_FONT: ControlFont = ControlFont::tahoma(14, false, FontScale::Control);

/// A placed text as an element (nothing when there is no text).
fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
    }
}

/// Player row `i` (0..16) fractional `[top, bottom]`.
fn player_row_y(i: usize) -> (f32, f32) {
    let top = 0.1864 + i as f32 * 0.0391;
    (top, top + 0.0261)
}

pub(crate) fn tab_rect(def: &TabDef, size: Size) -> Rectangle {
    theme::scale_frac_rect(def.rect, size)
}

pub(crate) fn player_checkbox_rect(i: usize, size: Size) -> Rectangle {
    let (top, bottom) = player_row_y(i);
    theme::scale_frac_rect([0.0440, top, 0.0626, bottom], size)
}

impl PostGameScreen {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(assets: Assets, texts: Texts) -> PostGameScreen {
        let active_tab = texts.initial_tab;
        PostGameScreen {
            assets,
            texts,
            active_tab,
            player_enabled: [true; MAX_PLAYERS],
            graph_index: 0,
            help: None,
            fonts: FontCache::default(),
        }
    }

    /// Refreshes texts and resets transient state when form 25 (re)opens.
    pub fn set_texts(&mut self, texts: Texts) {
        self.active_tab = texts.initial_tab;
        self.texts = texts;
        self.player_enabled = [true; MAX_PLAYERS];
        self.graph_index = 0;
        self.help = None;
    }

    /// Currently active tab.
    pub fn active_tab(&self) -> Tab {
        self.active_tab
    }

    /// Currently shown Time Line graph index (0..30).
    pub fn graph_index(&self) -> usize {
        self.graph_index
    }

    /// Processes a widget message; returns the `screens::post_game` event code to dispatch on the UI thread.
    pub fn update(&mut self, message: Message) -> Option<u32> {
        match message {
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                Some(tab.event())
            }
            Message::TogglePlayer(i) => {
                if i < MAX_PLAYERS {
                    self.player_enabled[i] = !self.player_enabled[i];
                    let ev = if self.player_enabled[i] {
                        EE_SCREENS_PGS_CHECKED + i as u32
                    } else {
                        EE_SCREENS_PGS_UNCHECKED + i as u32
                    };
                    Some(ev)
                } else {
                    None
                }
            }
            Message::NextGraph => {
                self.graph_index = (self.graph_index + 1) % TIMELINE_SERIES_COUNT;
                Some(EE_SCREENS_PGS_NEXT_GRAPH)
            }
            Message::Exit => Some(EE_SCREENS_PGS_EXIT),
            Message::Hover(text) => {
                self.help = text;
                None
            }
        }
    }

    /// Draws a table of proportional stat bars with column headers and gold-star leaders.
    #[allow(clippy::too_many_arguments)]
    fn push_stat_columns<'a, R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
        headers: &[String],
        col_bounds: &[(f32, f32)],
        values: &[Vec<u32>],
        low_is_best: &[bool],
        suffix: &[&str],
    ) {
        let player_count = self.texts.players.len().min(MAX_PLAYERS);
        for (c, (&(x0, x1), header)) in col_bounds.iter().zip(headers).enumerate() {
            // Column header (`tahoma_12`)
            let hr = theme::scale_frac_rect([x0, 0.1473, x1, 0.1734], size);
            let hdr =
                placed(self.text_layout(size).label(header, hr, HEADER_FONT, 0.0, Align::Center, false, Color::WHITE));
            layers.push(theme::place(hdr, hr.x, hr.y, Length::Fixed(hr.width), Length::Fixed(hr.height)));

            if player_count == 0 {
                continue;
            }
            let max_val = (0..player_count).map(|p| values[p][c]).max().unwrap_or(0);
            let min_val = (0..player_count).map(|p| values[p][c]).min().unwrap_or(0);
            let prefer_low = low_is_best.get(c).copied().unwrap_or(false);
            let unit = suffix.get(c).copied().unwrap_or("");

            for (p, player) in self.texts.players.iter().take(player_count).enumerate() {
                let val = values[p][c];
                let (top, bottom) = player_row_y(p);
                let br = theme::scale_frac_rect([x0 + 0.0078, top, x1 - 0.0078, bottom], size);
                let frac = if max_val > 0 { (val as f32 / max_val as f32).clamp(0.0, 1.0) } else { 0.0 };
                let fill_w = (br.width * frac).max(0.0);
                let bar_color = Color::from_rgba(player.colour[0], player.colour[1], player.colour[2], 0.39);
                let is_best = if prefer_low { val == min_val } else { val == max_val && val > 0 };

                // Bar background
                let bg = container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.38).into()),
                    border: Border { color: Color::from_rgb8(89, 101, 100), width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                });
                layers.push(theme::place(bg, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));

                // Filled bar proportion
                if fill_w >= 1.0 {
                    let fill = container(Space::new())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |_| container::Style { background: Some(bar_color.into()), ..Default::default() });
                    layers.push(theme::place(fill, br.x, br.y, Length::Fixed(fill_w), Length::Fixed(br.height)));
                }

                // Gold star icon on the left of winning bars (`gold star.png`)
                if is_best {
                    let star_size = (br.height - 2.0 * sy).max(10.0 * sy).min(18.0 * sy);
                    let star = image(self.assets.gold_star.clone())
                        .width(Length::Fixed(star_size))
                        .height(Length::Fixed(star_size))
                        .content_fit(ContentFit::Contain);
                    layers.push(theme::place(
                        star,
                        br.x + 2.0 * sx,
                        br.y + (br.height - star_size) * 0.5,
                        Length::Fixed(star_size),
                        Length::Fixed(star_size),
                    ));
                }

                // Value label centered inside bar
                let val_str = format!("{val}{unit}");
                let lbl = container(
                    text(val_str).size(11.0 * sy).font(theme::sans(iced_core::font::Weight::Bold)).color(Color::WHITE),
                )
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .padding([0.0, 2.0 * sx]);
                layers.push(theme::place(lbl, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));
            }
        }
    }

    /// The screen's text laid out the toolkit's way at the window's `size` (the form is designed 1024 x 768).
    fn text_layout(&self, size: Size) -> TextLayout<'_> {
        TextLayout { fonts: &self.fonts, window_height: size.height, designed_height: DESIGN.height }
    }

    /// Lays out form 25 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let bg_handle = if self.texts.victory { self.assets.victory_bg.clone() } else { self.assets.defeat_bg.clone() };
        let mut layers: Vec<Element<'_, Message, R>> = vec![iced_widget::image(bg_handle)
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into()];

        // Main content panel (`post_game_summary_graph_bg`; `post_game_summary_tab_bg` has `mVisible = 0`)
        let mpr = theme::scale_frac_rect(MAIN_PANEL_RECT, size);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 0.6, true, sx, sy),
            mpr.x,
            mpr.y,
            Length::Fixed(mpr.width),
            Length::Fixed(mpr.height),
        ));

        // Main title (`pgs_main_title`, control 43): "<Post Game Statistics> - <Tab>"
        let tab_label = &self.texts.tab_labels[self.active_tab.index()];
        let full_title = format!("{}{}{}", self.texts.main_title_prefix, self.texts.spaced_dash, tab_label);
        let title_r = theme::scale_frac_rect(TITLE_RECT, size);
        let tk = self.text_layout(size);
        let title_el = placed(tk.label(&full_title, title_r, TITLE_FONT, 0.0, Align::Center, false, Color::WHITE));
        layers.push(theme::place(
            title_el,
            title_r.x,
            title_r.y,
            Length::Fixed(title_r.width),
            Length::Fixed(title_r.height),
        ));

        // Player checkboxes (Time Line tab only, controls 17..=32 in toolkit order)
        let player_count = self.texts.players.len().min(MAX_PLAYERS);
        if self.active_tab == Tab::TimeLine {
            let mut cb_skin = self.assets.controls.checkbox.clone();
            cb_skin.icon_size = 16.0 * sy;
            let cb_help = self.texts.checkbox_help.clone();
            for (i, &key) in PLAYER_CHECKBOX_KEYS.iter().enumerate().take(player_count) {
                let r = player_checkbox_rect(i, size);
                let h = cb_help.clone();
                let cb = SkinnedToggle::new(cb_skin.clone(), key, "", self.player_enabled[i])
                    .on_press(Message::TogglePlayer(i))
                    .on_hover(move |over| Message::Hover(if over { Some(h.clone()) } else { None }));
                layers.push(theme::place(cb, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
            }
        }

        // Player name rows (controls 1..=16: `mBackgroundOpacity: 0.0`, `tahoma_14` normal white)
        for (i, player) in self.texts.players.iter().take(player_count).enumerate() {
            let (top, bottom) = player_row_y(i);
            let nr = theme::scale_frac_rect([0.0929, top, 0.2385, bottom], size);
            let display_name =
                if player.team > 0 { format!("{} (T{})", player.name, player.team) } else { player.name.clone() };
            let name_el = placed(tk.label(&display_name, nr, NAME_FONT, 0.0, Align::Left, false, Color::WHITE));
            layers.push(theme::place(name_el, nr.x, nr.y, Length::Fixed(nr.width), Length::Fixed(nr.height)));
        }

        // Exit button (`pgs_exit_button`, control 33: `mBackgroundOpacity: 1.0`, `tahoma_14`)
        let er = theme::scale_frac_rect(EXIT_RECT, size);
        let mut btn_skin = theme::flat_button_skin(1.0, 13.0 * sy);
        btn_skin.font = theme::sans(iced_core::font::Weight::Normal);
        let exit_btn = FlatButton::new(btn_skin.clone(), "exit", self.texts.exit_label.clone())
            .placed_label(tk.button(&self.texts.exit_label, er, CONTROL_FONT, 2.0, Color::WHITE))
            .on_press(Message::Exit);
        layers.push(theme::place(exit_btn, er.x, er.y, Length::Fixed(er.width), Length::Fixed(er.height)));

        // Seven tab radio buttons (`pgs_tab_*`, controls 34..=40 in exact toolkit control order)
        let mut tab_skin = self.assets.controls.radio.clone();
        tab_skin.text_size = 15.0 * sy;
        tab_skin.icon_size = 20.0 * sy;
        tab_skin.gap = 6.0 * sx;
        for (idx, def) in TABS.iter().enumerate() {
            let r = tab_rect(def, size);
            let tab_bg = container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
                background: Some(Color::from_rgba(0.0, 0.0, 20.0 / 255.0, 0.6).into()),
                border: Border { color: Color::from_rgb8(89, 101, 100), width: 1.0, radius: 0.0.into() },
                ..Default::default()
            });
            layers.push(theme::place(tab_bg, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
            let label = self.texts.tab_labels[idx].clone();
            let help = self.texts.tab_helps[idx].clone();
            let placed_tab = tk.toggle(&label, r, CONTROL_FONT, 1.0, false, Color::WHITE);
            let toggle = SkinnedToggle::new(tab_skin.clone(), def.key, label, self.active_tab == def.tab)
                .placed_label(placed_tab)
                .on_press(Message::SelectTab(def.tab))
                .on_hover(move |over| Message::Hover(if over { Some(help.clone()) } else { None }));
            layers.push(theme::place(toggle, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Tab-specific content
        match self.active_tab {
            Tab::Summary => {
                let cols = [(0.2444, 0.4135), (0.4135, 0.5826), (0.5826, 0.7517), (0.7517, 0.9208)];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.summary.to_vec()).collect();
                self.push_stat_columns(&mut layers, size, sx, sy, &self.texts.summary_cols, &cols, &vals, &[], &[]);
            }
            Tab::TimeLine => {
                // Graph box (`pgs_line_graph`, control 0)
                let gr = theme::scale_frac_rect(GRAPH_RECT, size);
                let graph_bg =
                    container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
                        background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.55).into()),
                        border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                        ..Default::default()
                    });
                layers.push(theme::place(graph_bg, gr.x, gr.y, Length::Fixed(gr.width), Length::Fixed(gr.height)));

                // Series title inside graph box
                let series_name = self.texts.series_names.get(self.graph_index).cloned().unwrap_or_default();
                let graph_title = if self.texts.over_time.is_empty() {
                    series_name
                } else {
                    format!("{series_name} {}", self.texts.over_time)
                };
                let gtitle = container(
                    text(graph_title)
                        .size(14.0 * sy)
                        .font(theme::sans(iced_core::font::Weight::Bold))
                        .color(Color::WHITE),
                )
                .center_x(Length::Fill);
                layers.push(theme::place(
                    gtitle,
                    gr.x,
                    gr.y + 6.0 * sy,
                    Length::Fixed(gr.width),
                    Length::Fixed(22.0 * sy),
                ));

                // Horizontal comparison bars for enabled players on the active series (1-based index `graph_index + 1`)
                let series_slot = (self.graph_index + 1).min(30);
                let max_v = self
                    .texts
                    .players
                    .iter()
                    .take(player_count)
                    .enumerate()
                    .filter(|(i, _)| self.player_enabled[*i])
                    .map(|(_, p)| p.series_values[series_slot])
                    .max()
                    .unwrap_or(0);
                for (i, player) in self.texts.players.iter().take(player_count).enumerate() {
                    if !self.player_enabled[i] {
                        continue;
                    }
                    let (top, bottom) = player_row_y(i);
                    let r = theme::scale_frac_rect([0.256, top, 0.912, bottom], size);
                    let val = player.series_values[series_slot];
                    let frac = if max_v > 0 { (val as f32 / max_v as f32).clamp(0.0, 1.0) } else { 0.0 };
                    let w = (r.width * frac).max(2.0);
                    let c = Color::from_rgba(player.colour[0], player.colour[1], player.colour[2], 0.72);
                    let bar = container(Space::new())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |_| container::Style { background: Some(c.into()), ..Default::default() });
                    layers.push(theme::place(bar, r.x, r.y, Length::Fixed(w), Length::Fixed(r.height)));
                    let lbl = container(
                        text(val.to_string())
                            .size(11.0 * sy)
                            .font(theme::sans(iced_core::font::Weight::Bold))
                            .color(Color::WHITE),
                    )
                    .center_y(Length::Fill)
                    .padding([0.0, 6.0 * sx]);
                    layers.push(theme::place(lbl, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
                }

                // Next Graph button (`pgs_next_graph`, control 42)
                let ngr = theme::scale_frac_rect(NEXT_GRAPH_RECT, size);
                let ng_btn = FlatButton::new(btn_skin, "next_graph", self.texts.next_graph_label.clone())
                    .on_press(Message::NextGraph);
                layers.push(theme::place(ng_btn, ngr.x, ngr.y, Length::Fixed(ngr.width), Length::Fixed(ngr.height)));
            }
            Tab::Military => {
                let cols = [
                    (0.2444, 0.3568),
                    (0.3568, 0.4692),
                    (0.4692, 0.5816),
                    (0.5816, 0.6940),
                    (0.6940, 0.8065),
                    (0.8065, 0.9189),
                ];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.military.to_vec()).collect();
                let low_best = [false, true, false, true, false, false];
                self.push_stat_columns(
                    &mut layers,
                    size,
                    sx,
                    sy,
                    &self.texts.military_cols,
                    &cols,
                    &vals,
                    &low_best,
                    &[],
                );
            }
            Tab::Economy => {
                let cols = [
                    (0.2395, 0.3441),
                    (0.3441, 0.4487),
                    (0.4487, 0.5533),
                    (0.5533, 0.6579),
                    (0.6579, 0.7625),
                    (0.7625, 0.8671),
                    (0.8671, 0.9717),
                ];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.economy.to_vec()).collect();
                self.push_stat_columns(&mut layers, size, sx, sy, &self.texts.economy_cols, &cols, &vals, &[], &[]);
            }
            Tab::Epoch => {
                let cols = [(0.2444, 0.9208)];
                let headers = [self.texts.tab_labels[Tab::Epoch.index()].clone()];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| vec![p.epoch_reached]).collect();
                self.push_stat_columns(&mut layers, size, sx, sy, &headers, &cols, &vals, &[], &[]);
            }
            Tab::Society => {
                let cols = [
                    (0.2444, 0.3568),
                    (0.3568, 0.4692),
                    (0.4692, 0.5816),
                    (0.5816, 0.6940),
                    (0.6940, 0.8065),
                    (0.8065, 0.9189),
                ];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.society.to_vec()).collect();
                self.push_stat_columns(&mut layers, size, sx, sy, &self.texts.society_cols, &cols, &vals, &[], &[]);
            }
            Tab::Misc => {
                let cols = [(0.2444, 0.4135), (0.4135, 0.5826), (0.5826, 0.7517), (0.7517, 0.9208)];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.misc.to_vec()).collect();
                self.push_stat_columns(
                    &mut layers,
                    size,
                    sx,
                    sy,
                    &self.texts.misc_cols,
                    &cols,
                    &vals,
                    &[],
                    &["%", "", "", ""],
                );
            }
        }

        // Hover tooltip banner
        if let Some(help) = self.help.as_deref().filter(|h| !h.is_empty()) {
            layers.push(theme::place(
                theme::help_banner(help, sx, sy),
                0.0,
                750.0 * sy,
                Length::Shrink,
                Length::Shrink,
            ));
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "post_game_tests.rs"]
mod tests;
