//! The post-game summary screen (form 25, `post_game_summary_screen`) in iced: the victory/defeat backdrop,
//! the seven tabs (Summary, Time Line, Military, Economy, Epoch, Society, Misc), the player roster with colour
//! badges and Time Line series checkboxes, proportional stat bars with gold-star leaders, Next Graph cycling,
//! and the Exit button (`EE_SCREENS_PGS_EXIT`).
//!
//! All tab switches, checkbox toggles, Next Graph presses, and Exit dispatch through `screens::post_game::dispatch`
//! over `PostGameHost`, keeping preferences (`mLastOpenPostGameStatsPage`), campaign progression, and stats reports
//! identical to the toolkit form.

use ee_iced::{Element, FlatButton, PanelSkin, SkinnedPanel, SkinnedToggle, UiRenderer};
use iced_core::layout::{self, Layout};
use iced_core::widget::{tree, Widget};
use iced_core::{mouse, renderer, Background, Border, Color, ContentFit, Length, Rectangle, Size};
use iced_widget::{container, image, Space, Stack};

use super::theme::{self, ControlSkins, DESIGN};
use super::toolkit_text::{Align, ControlFont, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::menus::EE_SCREENS_TEXT_STRING;
use crate::screens::post_game::{
    EeScreensPgsHistory, EeScreensPgsRecord, PostGameHost, EE_SCREENS_GAME_PGS_PAGE, EE_SCREENS_OP_PGS_POINT,
    EE_SCREENS_OP_PGS_POINT_COUNT, EE_SCREENS_OP_PGS_SERIES_COUNT, EE_SCREENS_PGS_CHECKED, EE_SCREENS_PGS_EXIT,
    EE_SCREENS_PGS_NEXT_GRAPH, EE_SCREENS_PGS_TAB, EE_SCREENS_PGS_UNCHECKED, EE_SCREENS_TEXT_PGS_NAME,
};

/// The help banner's delay (`dbuiforms.csv` post_game_summary_screen: `mHelpTextTimeDelay` 800).
pub const HELP_DELAY: theme::HelpDelay = theme::HelpDelay::ms(800);

/// Panel rectangles (`dbuiback.csv`: `post_game_summary_graph_bg`) and control rectangles (`dbuicontrols.csv`).
const MAIN_PANEL_RECT: [f32; 4] = [0.029325513, 0.08604954, 0.9814272, 0.9322034];
const TITLE_RECT: [f32; 4] = [0.019550342, 0.09778357, 0.9814272, 0.14341591];
const GRAPH_RECT: [f32; 4] = [0.24437928, 0.15645371, 0.9237537, 0.85397655];
pub(crate) const EXIT_RECT: [f32; 4] = [0.40273705, 0.9387223, 0.5982405, 0.9713168];
pub(crate) const NEXT_GRAPH_RECT: [f32; 4] = [0.5102639, 0.85528034, 0.65786904, 0.88135594];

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
const IDS_GAME_TIME_AXIS: u32 = 31234;
const IDS_NA: u32 = 31281;
const IDS_EPOCH_FIRST: u32 = 31261;
const IDS_STAT_SERIES_FIRST: u32 = 31200;

/// The three Time Line graphs cycled by `Next Graph` in `screens::post_game` (`0x17` Total Population,
/// `0x0d` Military Units, `0x0e` Citizens).
const TIMELINE_GRAPH_IDS: [u32; 3] = [0x17, 0x0d, 0x0e];
const TIMELINE_GRAPH_COUNT: usize = TIMELINE_GRAPH_IDS.len();
const GRAPH_GRID_DIVISIONS: (u32, u32) = (15, 10);
const GRAPH_TEXT_SPACING: f32 = 5.0;
const GRAPH_BG_COLOR: Color = Color::from_rgba8(100, 100, 20, 0.5);
const GRAPH_GRID_COLOR: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.25);
const BAR_OPACITY: f32 = 0.38;
const EPOCH_BAR_OPACITY_ODD: f32 = 0.19;
/// Toolkit 1px sunken bevel border colours (`UIBar` / `UIRadioButton` with `border = 1`).
const BEVEL_DARK: Color = Color::from_rgb8(89, 101, 100);
const BEVEL_LIGHT: Color = Color::from_rgb8(176, 194, 193);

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
        rect: [0.109481916, 0.01303781, 0.30400783, 0.04432855],
    },
    TabDef {
        tab: Tab::TimeLine,
        key: "tab_timeline",
        label_id: 31238,
        help_id: 31248,
        rect: [0.20723362, 0.045632333, 0.40175954, 0.07692308],
    },
    TabDef {
        tab: Tab::Military,
        key: "tab_military",
        label_id: 31239,
        help_id: 31249,
        rect: [0.30498534, 0.01303781, 0.49951124, 0.04432855],
    },
    TabDef {
        tab: Tab::Economy,
        key: "tab_economy",
        label_id: 31240,
        help_id: 31250,
        rect: [0.50048876, 0.01303781, 0.69501466, 0.04432855],
    },
    TabDef {
        tab: Tab::Epoch,
        key: "tab_epoch",
        label_id: 31241,
        help_id: 31251,
        rect: [0.40273705, 0.045632333, 0.597263, 0.07692308],
    },
    TabDef {
        tab: Tab::Society,
        key: "tab_society",
        label_id: 31242,
        help_id: 31252,
        rect: [0.6959922, 0.01303781, 0.89051807, 0.04432855],
    },
    TabDef {
        tab: Tab::Misc,
        key: "tab_misc",
        label_id: 31244,
        help_id: 31253,
        rect: [0.5982405, 0.045632333, 0.7927664, 0.07692308],
    },
];

/// Column header string IDs for each stat tab (`dbuicontrols.csv`).
const SUMMARY_COL_IDS: [u32; 4] = [31239, 31240, 31241, 31242];
const MILITARY_COL_IDS: [u32; 6] = [31203, 31204, 31202, 31201, 31205, 31213];
const ECONOMY_COL_IDS: [u32; 7] = [31207, 31208, 31209, 31210, 31211, 31277, 31278];
const SOCIETY_COL_IDS: [u32; 6] = [31216, 31215, 31214, 31217, 31218, 31219];
const MISC_COL_IDS: [u32; 4] = [31279, 31220, 31221, 31280];

/// One Time Line graph's title and per-player `(time_ms, value)` point series.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimelineGraph {
    pub title: String,
    pub series: Vec<Vec<(i32, i32)>>,
}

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
    /// Milliseconds at which the player reached each displayed epoch (`epoch_first..=epoch_last`).
    pub epoch_times: Vec<Option<u32>>,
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
            epoch_times: Vec::new(),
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
    pub game_time_axis: String,
    pub na_label: String,
    pub tab_labels: [String; 7],
    pub tab_helps: [String; 7],
    pub summary_cols: [String; 4],
    pub military_cols: [String; 6],
    pub economy_cols: [String; 7],
    pub society_cols: [String; 6],
    pub misc_cols: [String; 4],
    pub epoch_labels: Vec<String>,
    pub timeline_graphs: Vec<TimelineGraph>,
    pub players: Vec<PlayerStats>,
}

fn read_str(host: &mut impl PostGameHost, id: u32) -> String {
    host.text(EE_SCREENS_TEXT_STRING, id).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn read_graph_series(host: &mut impl PostGameHost, graph_id: u32, player_count: u32) -> Vec<Vec<(i32, i32)>> {
    let series_count = host.call(EE_SCREENS_OP_PGS_SERIES_COUNT, graph_id, 0, 0, 0);
    (0..player_count)
        .map(|s| {
            if s >= series_count {
                return Vec::new();
            }
            let n = host.call(EE_SCREENS_OP_PGS_POINT_COUNT, graph_id, s, 0, 0);
            (0..n)
                .map(|j| {
                    let x = host.call(EE_SCREENS_OP_PGS_POINT, graph_id, s, j, 0) as i32;
                    let y = host.call(EE_SCREENS_OP_PGS_POINT, graph_id, s, j, 1) as i32;
                    (x, y)
                })
                .collect()
        })
        .collect()
}

fn format_epoch_time(ms: u32) -> String {
    let hours = ms / 3_600_000;
    let minutes = (ms % 3_600_000) / 60_000;
    let seconds = (ms % 60_000) / 1_000;
    format!("{hours}:{minutes:02}:{seconds:02}")
}

fn format_graph_time(ms: f32) -> String {
    let total_secs = (ms.max(0.0) / 1_000.0) as u32;
    let minutes = total_secs / 60;
    let seconds = total_secs % 60;
    format!("{minutes}:{seconds:02}")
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
        let game_time_axis = read_str(host, IDS_GAME_TIME_AXIS);
        let na_label = read_str(host, IDS_NA);

        let tab_labels = std::array::from_fn(|i| read_str(host, TABS[i].label_id));
        let tab_helps = std::array::from_fn(|i| read_str(host, TABS[i].help_id));
        let summary_cols = std::array::from_fn(|i| read_str(host, SUMMARY_COL_IDS[i]));
        let military_cols = std::array::from_fn(|i| read_str(host, MILITARY_COL_IDS[i]));
        let economy_cols = std::array::from_fn(|i| read_str(host, ECONOMY_COL_IDS[i]));
        let society_cols = std::array::from_fn(|i| read_str(host, SOCIETY_COL_IDS[i]));
        let misc_cols = std::array::from_fn(|i| read_str(host, MISC_COL_IDS[i]));

        let count = history.records.saturating_sub(1).min(MAX_PLAYERS as u32);
        let mut first_epoch = 15u32;
        let mut last_epoch = 0u32;
        let mut players = Vec::with_capacity(count as usize);
        for i in 1..=count {
            let rec = host.record(i);
            let max_ep = rec.values[12];
            if max_ep > last_epoch {
                last_epoch = max_ep;
            }
            let start_ep = if rec.epoch_points <= 1 { 0 } else { rec.epoch_second };
            if start_ep < first_epoch {
                first_epoch = start_ep;
            }
            let name = host
                .text(EE_SCREENS_TEXT_PGS_NAME, i)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_default();
            players.push(PlayerStats::from_record(name, &rec, &history));
        }
        if count == 0 || first_epoch > last_epoch {
            first_epoch = 0;
            last_epoch = 0;
        }
        let epoch_count = (last_epoch - first_epoch + 1).min(15);
        let epoch_labels: Vec<String> =
            (0..epoch_count).map(|i| read_str(host, IDS_EPOCH_FIRST + first_epoch + i)).collect();

        let epoch_series = read_graph_series(host, 0x0c, count);
        for (p_idx, player) in players.iter_mut().enumerate() {
            let pts = epoch_series.get(p_idx).map(Vec::as_slice).unwrap_or(&[]);
            player.epoch_times = (0..epoch_count)
                .map(|i| {
                    let target = (first_epoch + i) as i32;
                    pts.iter().rev().find(|&&(_, ep)| ep == target).map(|&(t, _)| t.max(0) as u32)
                })
                .collect();
        }

        let timeline_graphs: Vec<TimelineGraph> = TIMELINE_GRAPH_IDS
            .iter()
            .map(|&gid| {
                let name = read_str(host, IDS_STAT_SERIES_FIRST + gid);
                let title = if over_time.is_empty() { name } else { format!("{name} {over_time}") };
                let series = read_graph_series(host, gid, count);
                TimelineGraph { title, series }
            })
            .collect();

        Texts {
            victory,
            initial_tab,
            main_title_prefix,
            spaced_dash,
            exit_label,
            next_graph_label,
            checkbox_help,
            over_time,
            game_time_axis,
            na_label,
            tab_labels,
            tab_helps,
            summary_cols,
            military_cols,
            economy_cols,
            society_cols,
            misc_cols,
            epoch_labels,
            timeline_graphs,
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
    /// The controls' fonts (their `dbuicontrols` records).
    fonts: ScreenFonts,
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
            fonts: fonts(&UiDb::repo()).expect("form 25's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        let victory_bg = theme::tiled_background("post game victory", 4, 3)?;
        let defeat_bg = theme::tiled_background("post game defeat", 4, 3)?;
        let gold_star = theme::texture("gold star")?.handle();
        let panel = theme::load_panel_skin()?;
        let controls = theme::load_control_skins()?;
        Ok(Assets { victory_bg, defeat_bg, gold_star, panel, controls, fonts: fonts(db)? })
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
    /// the pointer's rest (the help banner's delay)
    pointer_rest: std::time::Duration,
    /// The toolkit's fonts for the labels (`toolkit_text`).
    fonts: FontCache,
}

/// The form (`dbuiforms`).
pub const FORM_POST_GAME: u32 = 25;

/// The form's text controls (`dbuicontrols` form 25): the line graph (its texts), the player names (1..=16), the
/// exit button, the tabs (34..=40), the next-graph button, the main title; each tab's column titles and the first
/// player's value bar of each column (the column's controls are 16 apart).
const CTL_GRAPH: u32 = 0;
const CTL_PLAYER_NAME_FIRST: u32 = 1;
const CTL_EXIT: u32 = 33;
const CTL_TAB_FIRST: u32 = 34;
const CTL_NEXT_GRAPH: u32 = 42;
const CTL_MAIN_TITLE: u32 = 43;
const SUMMARY_TITLES: [u32; 5] = [435, 436, 437, 438, 439];
const MILITARY_TITLES: [u32; 6] = [44, 45, 46, 47, 48, 49];
const ECONOMY_TITLES: [u32; 7] = [146, 147, 148, 149, 150, 151, 152];
const SOCIETY_TITLES: [u32; 6] = [265, 266, 267, 268, 269, 270];
const MISC_TITLES: [u32; 4] = [367, 368, 369, 370];
const SUMMARY_VALUES: u32 = 440;
const MILITARY_VALUES: u32 = 50;
const ECONOMY_VALUES: u32 = 153;
const SOCIETY_VALUES: u32 = 271;
const MISC_VALUES: u32 = 371;
const VALUE_COLUMN_STEP: u32 = 16;
/// The epoch tab's fifteen columns: their titles and the first player's time.
const EPOCH_TITLE_FIRST: u32 = 520;
const EPOCH_VALUE_FIRST: u32 = 550;
const EPOCH_COLUMNS: u32 = 15;

/// The fonts of the form's text controls, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    let mut controls = vec![CTL_GRAPH, CTL_EXIT, CTL_NEXT_GRAPH, CTL_MAIN_TITLE];
    controls.extend((0..MAX_PLAYERS as u32).map(|i| CTL_PLAYER_NAME_FIRST + i));
    controls.extend((0..TABS.len() as u32).map(|i| CTL_TAB_FIRST + i));
    for (titles, values) in [
        (&SUMMARY_TITLES[..], SUMMARY_VALUES),
        (&MILITARY_TITLES, MILITARY_VALUES),
        (&ECONOMY_TITLES, ECONOMY_VALUES),
        (&SOCIETY_TITLES, SOCIETY_VALUES),
        (&MISC_TITLES, MISC_VALUES),
    ] {
        controls.extend_from_slice(titles);
        controls.extend((0..titles.len() as u32).map(|c| values + c * VALUE_COLUMN_STEP));
    }
    for c in 0..EPOCH_COLUMNS {
        controls.extend([EPOCH_TITLE_FIRST + c, EPOCH_VALUE_FIRST + c * VALUE_COLUMN_STEP]);
    }
    db.screen_fonts(&[(FORM_POST_GAME, &controls)])
}

/// Lightweight widget drawing a toolkit 1px bevel box (sunken: dark top/left + light bottom/right;
/// raised: light top/left + dark bottom/right), with optional interior background fill and proportional bar fill.
struct BevelBox {
    background: Option<Color>,
    fill: Option<(Color, f32)>,
    sunken: bool,
}

impl<R: UiRenderer> Widget<Message, iced_core::Theme, R> for BevelBox {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut tree::Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &tree::Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        if b.width < 2.0 || b.height < 2.0 {
            return;
        }
        let inner = Rectangle {
            x: b.x + 1.0,
            y: b.y + 1.0,
            width: (b.width - 2.0).max(0.0),
            height: (b.height - 2.0).max(0.0),
        };
        if let Some(bg) = self.background {
            renderer.fill_quad(
                renderer::Quad { bounds: inner, border: Border::default(), ..Default::default() },
                Background::Color(bg),
            );
        }
        if let Some((color, frac)) = self.fill {
            let fill_w = (inner.width * frac.clamp(0.0, 1.0)).round();
            if fill_w >= 1.0 {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle { x: inner.x, y: inner.y, width: fill_w, height: inner.height },
                        border: Border::default(),
                        ..Default::default()
                    },
                    Background::Color(color),
                );
            }
        }
        let (tl, br) = if self.sunken { (BEVEL_DARK, BEVEL_LIGHT) } else { (BEVEL_LIGHT, BEVEL_DARK) };
        renderer.fill_quad(
            renderer::Quad { bounds: Rectangle { x: b.x, y: b.y, width: b.width, height: 1.0 }, ..Default::default() },
            Background::Color(tl),
        );
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle { x: b.x, y: b.y + 1.0, width: 1.0, height: b.height - 1.0 },
                ..Default::default()
            },
            Background::Color(tl),
        );
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle { x: b.x + 1.0, y: b.y + b.height - 1.0, width: b.width - 1.0, height: 1.0 },
                ..Default::default()
            },
            Background::Color(br),
        );
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: b.x + b.width - 1.0,
                    y: b.y + 1.0,
                    width: 1.0,
                    height: (b.height - 2.0).max(0.0),
                },
                ..Default::default()
            },
            Background::Color(br),
        );
    }
}

impl<'a, R: UiRenderer + 'static> From<BevelBox> for Element<'a, Message, R> {
    fn from(w: BevelBox) -> Self {
        Element::new(w)
    }
}

/// Lightweight custom widget that draws the toolkit `UILineGraph` plot background, 15x10 grid lines, and
/// coloured per-player polylines using `fill_quad` (works on both `iced_wgpu` and `iced_tiny_skia`).
struct LineGraphPlot {
    divisions: (u32, u32),
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    series: Vec<(Color, Vec<(i32, i32)>)>,
}

impl<R: UiRenderer> Widget<Message, iced_core::Theme, R> for LineGraphPlot {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut tree::Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &tree::Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width <= 1.0 || bounds.height <= 1.0 {
            return;
        }
        // Plot area background (`pgs_line_graph`: rgb(100, 100, 20), opacity 0.5)
        renderer.fill_quad(
            renderer::Quad { bounds, border: Border::default(), ..Default::default() },
            Background::Color(GRAPH_BG_COLOR),
        );

        // 15x10 grid lines (`ee_ui::graph::draw_grid`, white at opacity 0.25 over inclusive `UiRect`)
        let ui_w = (bounds.width - 1.0).max(1.0);
        let ui_h = (bounds.height - 1.0).max(1.0);
        let (cols, rows) = self.divisions;
        if cols > 0 {
            let step_x = ui_w / cols as f32;
            for c in 0..=cols {
                let x = (bounds.x + c as f32 * step_x).round();
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle { x, y: bounds.y, width: 1.0, height: bounds.height },
                        border: Border::default(),
                        ..Default::default()
                    },
                    Background::Color(GRAPH_GRID_COLOR),
                );
            }
        }
        if rows > 0 {
            let step_y = ui_h / rows as f32;
            for r in 0..=rows {
                let y = (bounds.y + r as f32 * step_y).round();
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle { x: bounds.x, y, width: bounds.width, height: 1.0 },
                        border: Border::default(),
                        ..Default::default()
                    },
                    Background::Color(GRAPH_GRID_COLOR),
                );
            }
        }

        // Coloured per-player polyline segments (`UILineGraph::DrawSeries`)
        let span_x = (self.max_x - self.min_x).max(1.0);
        let span_y = (self.max_y - self.min_y).max(1.0);
        let map_pt = |(px, py): (i32, i32)| -> (f32, f32) {
            let fx = ((px as f32 - self.min_x) / span_x).clamp(0.0, 1.0);
            let fy = ((py as f32 - self.min_y) / span_y).clamp(0.0, 1.0);
            (bounds.x + fx * ui_w, bounds.y + (1.0 - fy) * ui_h)
        };
        for (color, pts) in &self.series {
            for win in pts.windows(2) {
                let (x0, y0) = map_pt(win[0]);
                let (x1, y1) = map_pt(win[1]);
                let dx = x1 - x0;
                let dy = y1 - y0;
                let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
                let inv = 1.0 / steps as f32;
                for s in 0..=steps {
                    let t = s as f32 * inv;
                    let x = (x0 + dx * t).round();
                    let y = (y0 + dy * t).round();
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: Rectangle { x, y, width: 1.0, height: 1.0 },
                            border: Border::default(),
                            ..Default::default()
                        },
                        Background::Color(*color),
                    );
                }
            }
        }
    }
}

impl<'a, R: UiRenderer + 'static> From<LineGraphPlot> for Element<'a, Message, R> {
    fn from(w: LineGraphPlot) -> Self {
        Element::new(w)
    }
}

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
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    /// How long the game's pointer has rested (the runtime's, each frame): the help banner waits for
    /// [`HELP_DELAY`].
    pub fn set_pointer_rest(&mut self, rested: std::time::Duration) {
        self.pointer_rest = rested;
    }

    /// The hovered control whose help waits (the runtime's help delay): its help text names it.
    pub fn help_key(&self) -> Option<theme::HelpKey> {
        use std::hash::{Hash, Hasher};
        self.help.as_ref().map(|h| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            h.hash(&mut hasher);
            hasher.finish()
        })
    }

    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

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
            pointer_rest: std::time::Duration::ZERO,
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
                self.help = None;
                Some(tab.event())
            }
            Message::TogglePlayer(i) => {
                if i < MAX_PLAYERS {
                    self.player_enabled[i] = !self.player_enabled[i];
                    self.help = None;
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
                self.graph_index = (self.graph_index + 1) % TIMELINE_GRAPH_COUNT;
                self.help = None;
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
        headers: &[String],
        (header_controls, first_value): (&[u32], u32),
        col_bounds: &[(f32, f32)],
        bar_bounds: &[(f32, f32)],
        values: &[Vec<u32>],
        low_is_best: &[bool],
        suffix: &[&str],
    ) {
        let player_count = self.texts.players.len().min(MAX_PLAYERS);
        let tk = self.text_layout(size);
        for (c, (&(x0, x1), header)) in col_bounds.iter().zip(headers).enumerate() {
            // Column header (`tahoma_12`)
            let hr = theme::scale_frac_rect([x0, 0.1473, x1, 0.1734], size);
            let hdr =
                placed(tk.label(header, hr, self.font(header_controls[c]), 0.0, Align::Center, false, Color::WHITE));
            layers.push(theme::place(hdr, hr.x, hr.y, Length::Fixed(hr.width), Length::Fixed(hr.height)));
            let value_font = self.font(first_value + c as u32 * VALUE_COLUMN_STEP);

            if player_count == 0 {
                continue;
            }
            let max_val = (0..player_count).map(|p| values[p][c]).max().unwrap_or(0);
            let min_val = (0..player_count).map(|p| values[p][c]).min().unwrap_or(0);
            let prefer_low = low_is_best.get(c).copied().unwrap_or(false);
            let unit = suffix.get(c).copied().unwrap_or("");
            let (bx0, bx1) = bar_bounds.get(c).copied().unwrap_or((x0 + 0.0078, x1 - 0.0078));

            for (p, player) in self.texts.players.iter().take(player_count).enumerate() {
                let val = values[p][c];
                let (top, bottom) = player_row_y(p);
                let br = theme::scale_frac_rect([bx0, top, bx1, bottom], size);
                let frac = if max_val > 0 { (val as f32 / max_val as f32).clamp(0.0, 1.0) } else { 0.0 };
                let bar_color = Color::from_rgba(player.colour[0], player.colour[1], player.colour[2], BAR_OPACITY);
                let is_best = if prefer_low { val == min_val } else { val == max_val && val > 0 };

                // Bar background + proportional fill inside 1px sunken bevel (`UIBar`)
                let bar_box = BevelBox {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, BAR_OPACITY)),
                    fill: if frac > 0.0 { Some((bar_color, frac)) } else { None },
                    sunken: true,
                };
                layers.push(theme::place(bar_box, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));

                // Gold star icon on the left of winning bars (`screens::post_game`: square `br.height x br.height`)
                if is_best {
                    let star_size = br.height;
                    let star = image(self.assets.gold_star.clone())
                        .width(Length::Fixed(star_size))
                        .height(Length::Fixed(star_size))
                        .content_fit(ContentFit::Fill);
                    layers.push(theme::place(star, br.x, br.y, Length::Fixed(star_size), Length::Fixed(star_size)));
                }

                // Value label centered inside bar (`tahoma_12_bold`)
                let val_str = format!("{val}{unit}");
                let lbl = placed(tk.label(&val_str, br, value_font, 1.0, Align::Center, false, Color::WHITE));
                layers.push(theme::place(lbl, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));
            }
        }
    }

    /// Draws the Epoch tab's columns (`screens::post_game::show_epochs`): Roman numeral headers spread evenly across
    /// `250..945` (1024-design), full-width player-coloured bars, and `H:MM:SS` / `N/A` labels.
    fn push_epoch_columns<'a, R: UiRenderer + 'static>(&self, layers: &mut Vec<Element<'a, Message, R>>, size: Size) {
        let player_count = self.texts.players.len().min(MAX_PLAYERS);
        let tk = self.text_layout(size);
        let fallback = [self.texts.tab_labels[Tab::Epoch.index()].clone()];
        let headers: &[String] = if self.texts.epoch_labels.is_empty() { &fallback } else { &self.texts.epoch_labels };
        let count = headers.len().max(1);
        let left = 250.0 / DESIGN.width;
        let right = 945.0 / DESIGN.width;
        let step = (right - left) / count as f32;

        for (c, header) in headers.iter().enumerate() {
            let x0 = left + c as f32 * step;
            let x1 = left + (c + 1) as f32 * step;
            let hr = theme::scale_frac_rect([x0, 0.1473, x1, 0.1734], size);
            let column = (c as u32).min(EPOCH_COLUMNS - 1);
            let hdr = placed(tk.label(
                header,
                hr,
                self.font(EPOCH_TITLE_FIRST + column),
                0.0,
                Align::Center,
                false,
                Color::WHITE,
            ));
            layers.push(theme::place(hdr, hr.x, hr.y, Length::Fixed(hr.width), Length::Fixed(hr.height)));
            let value_font = self.font(EPOCH_VALUE_FIRST + column * VALUE_COLUMN_STEP);

            for (p, player) in self.texts.players.iter().take(player_count).enumerate() {
                let (top, bottom) = player_row_y(p);
                let br = theme::scale_frac_rect([x0, top, x1, bottom], size);
                let opacity = if c % 2 == 0 { EPOCH_BAR_OPACITY_ODD } else { BAR_OPACITY };
                // `UIBar` draws a dark background + full-width player-colour fill inside a 1px sunken bevel.
                let bar_color = Color::from_rgba(player.colour[0], player.colour[1], player.colour[2], opacity);
                let bar_box = BevelBox {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, opacity)),
                    fill: Some((bar_color, 1.0)),
                    sunken: true,
                };
                layers.push(theme::place(bar_box, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));

                let label = match player.epoch_times.get(c).copied().flatten() {
                    Some(ms) => format_epoch_time(ms),
                    None => self.texts.na_label.clone(),
                };
                let lbl = placed(tk.label(&label, br, value_font, 1.0, Align::Center, false, Color::WHITE));
                layers.push(theme::place(lbl, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));
            }
        }
    }

    /// Draws the Time Line tab's 2D line graph (`UILineGraph` / `ee_ui::graph`) and `Next Graph` button.
    fn push_timeline_graph<'a, R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sy: f32,
    ) {
        let tk = self.text_layout(size);
        let gr = theme::scale_frac_rect(GRAPH_RECT, size);
        let graph = self.texts.timeline_graphs.get(self.graph_index);
        let title_str = graph.map(|g| g.title.as_str()).unwrap_or("");
        let x_axis_str = self.texts.game_time_axis.as_str();

        let player_count = self.texts.players.len().min(MAX_PLAYERS);
        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        let mut active_series: Vec<(Color, Vec<(i32, i32)>)> = Vec::new();
        if let Some(g) = graph {
            for (i, player) in self.texts.players.iter().take(player_count).enumerate() {
                if !self.player_enabled[i] {
                    continue;
                }
                if let Some(pts) = g.series.get(i) {
                    for &(px, py) in pts {
                        min_x = min_x.min(px);
                        max_x = max_x.max(px);
                        min_y = min_y.min(py);
                        max_y = max_y.max(py);
                    }
                    let color = Color::from_rgb(player.colour[0], player.colour[1], player.colour[2]);
                    active_series.push((color, pts.clone()));
                }
            }
        }
        if min_x > max_x {
            min_x = 0;
            max_x = 10;
        }
        if min_y > max_y {
            min_y = 0;
            max_y = 10;
        }
        if max_x == min_x {
            max_x = min_x + 1;
        }
        if max_y == min_y {
            max_y = min_y + 1;
        }

        // Layout inside `GRAPH_RECT` matching `ee_ui::graph::copy_layout` (`TEXT_SPACING = 5.0`, `tahoma_10`).
        let graph_font = {
            let f = self.font(CTL_GRAPH);
            self.fonts.get(f.face, f.px, f.bold)
        };
        let font_h = graph_font.as_ref().map(|f| f.line_height() as f32).unwrap_or(11.0 * sy);
        let max_y_str = format!("{max_y}");
        let max_y_w = graph_font
            .as_ref()
            .map(|f| f.measure(&max_y_str) as f32)
            .unwrap_or_else(|| (max_y_str.len().max(1) as f32) * 6.0);
        let title_h = if title_str.is_empty() { 0.0 } else { font_h };
        let val_h = font_h;
        let x_lbl_h = if x_axis_str.is_empty() { 0.0 } else { font_h };
        let val_w = max_y_w + GRAPH_TEXT_SPACING * 2.0;

        // Inclusive `UiRect` of `GRAPH_RECT`: `right = gr.x + gr.width - 1.0`, `bottom = gr.y + gr.height - 1.0`.
        let ui_right = gr.x + gr.width - 1.0;
        let ui_bottom = gr.y + gr.height - 1.0;
        let plot_left = gr.x + GRAPH_TEXT_SPACING * 2.0 + val_w;
        let plot_top = gr.y + title_h + GRAPH_TEXT_SPACING * 2.0;
        let plot_right = ui_right - (GRAPH_TEXT_SPACING * 2.0 + val_w);
        let plot_bottom = ui_bottom - (x_lbl_h + GRAPH_TEXT_SPACING * 2.0 + val_h);
        let plot = Rectangle {
            x: plot_left,
            y: plot_top,
            width: (plot_right - plot_left + 1.0).max(1.0),
            height: (plot_bottom - plot_top + 1.0).max(1.0),
        };

        // Graph title centered at top of `GRAPH_RECT` (`title.top = rect.top + TEXT_SPACING`)
        if let Some(font) = graph_font.as_ref() {
            if !title_str.is_empty() {
                let tw = font.measure(title_str) as f32;
                let tx = (gr.x + (gr.width - 1.0) * 0.5 - tw * 0.5).floor();
                let ty = (gr.y + GRAPH_TEXT_SPACING).floor();
                let mut glyphs = Vec::new();
                font.place(title_str, 0.0, font.ascent() as f32, &mut glyphs);
                layers.push(theme::place(
                    font.text(glyphs, Color::WHITE),
                    tx,
                    ty,
                    Length::Fixed(tw.max(1.0)),
                    Length::Fixed(font_h),
                ));
            }
        }

        // Plot area background, 15x10 grid lines, and player polylines
        let plot_widget = LineGraphPlot {
            divisions: GRAPH_GRID_DIVISIONS,
            min_x: min_x as f32,
            max_x: max_x as f32,
            min_y: min_y as f32,
            max_y: max_y as f32,
            series: active_series,
        };
        layers.push(theme::place(plot_widget, plot.x, plot.y, Length::Fixed(plot.width), Length::Fixed(plot.height)));

        // X-axis and Y-axis grid values (`ee_ui::graph::draw_grid_text`)
        let (cols, rows) = GRAPH_GRID_DIVISIONS;
        let plot_ui_w = (plot.width - 1.0).max(1.0);
        let plot_ui_h = (plot.height - 1.0).max(1.0);
        if let Some(font) = graph_font.as_ref() {
            let step_x = plot_ui_w / cols as f32;
            let x_val_step = (max_x - min_x) as f32 / cols as f32;
            for c in 0..=cols {
                let x_val = (min_x as f32 + c as f32 * x_val_step).min(max_x as f32);
                let lbl = format_graph_time(x_val);
                let lw = font.measure(&lbl) as f32;
                let lx = (plot_left + c as f32 * step_x).floor();
                let ly = plot_bottom.floor();
                let mut glyphs = Vec::new();
                font.place(&lbl, 0.0, font.ascent() as f32, &mut glyphs);
                layers.push(theme::place(
                    font.text(glyphs, Color::WHITE),
                    lx,
                    ly,
                    Length::Fixed(lw.max(1.0)),
                    Length::Fixed(font_h),
                ));
            }

            let step_y = plot_ui_h / rows as f32;
            let y_val_step = (max_y - min_y) as f32 / rows as f32;
            for r_idx in 0..rows {
                let y_val = (max_y as f32 - r_idx as f32 * y_val_step).max(min_y as f32);
                let lbl = format!("{}", (y_val + 0.5) as i32);
                let lw = font.measure(&lbl) as f32;
                let lx = (plot_left - lw).floor();
                let ly = (plot_top + r_idx as f32 * step_y).floor();
                let mut glyphs = Vec::new();
                font.place(&lbl, 0.0, font.ascent() as f32, &mut glyphs);
                layers.push(theme::place(
                    font.text(glyphs, Color::WHITE),
                    lx,
                    ly,
                    Length::Fixed(lw.max(1.0)),
                    Length::Fixed(font_h),
                ));
            }

            // X-axis label ("Game Time (minutes:seconds)") centered at bottom (`bottom = rect.bottom - TEXT_SPACING`)
            if !x_axis_str.is_empty() {
                let xw = font.measure(x_axis_str) as f32;
                let xx = (gr.x + (gr.width - 1.0) * 0.5 - xw * 0.5).floor();
                let xy = (ui_bottom - GRAPH_TEXT_SPACING - font_h).floor();
                let mut glyphs = Vec::new();
                font.place(x_axis_str, 0.0, font.ascent() as f32, &mut glyphs);
                layers.push(theme::place(
                    font.text(glyphs, Color::WHITE),
                    xx,
                    xy,
                    Length::Fixed(xw.max(1.0)),
                    Length::Fixed(font_h),
                ));
            }
        }

        // Next Graph button (`pgs_next_graph`, control 42: rgb(100, 100, 20), opacity 0.5, border 1, `tahoma_10`)
        let ngr = theme::scale_frac_rect(NEXT_GRAPH_RECT, size);
        let mut ng_skin = theme::flat_button_skin(0.5, 11.0 * sy);
        ng_skin.background = GRAPH_BG_COLOR;
        ng_skin.font = theme::sans(iced_core::font::Weight::Normal);
        let ng_btn = FlatButton::new(ng_skin, "next_graph", self.texts.next_graph_label.clone())
            .placed_label(tk.button(&self.texts.next_graph_label, ngr, self.font(CTL_NEXT_GRAPH), 1.0, Color::WHITE))
            .on_press(Message::NextGraph);
        layers.push(theme::place(ng_btn, ngr.x, ngr.y, Length::Fixed(ngr.width), Length::Fixed(ngr.height)));
    }

    /// The screen's text laid out the toolkit's way at the window's `size` (the form is designed 1024 x 768).
    fn text_layout(&self, size: Size) -> TextLayout<'_> {
        let designed_height = self.assets.fonts.designed_height(FORM_POST_GAME);
        TextLayout { fonts: &self.fonts, window_height: size.height, designed_height }
    }

    /// The font of the form's control `control` (its `dbuicontrols` record).
    fn font(&self, control: u32) -> ControlFont {
        self.assets.fonts.of(FORM_POST_GAME, control)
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

        // Main title (`pgs_main_title`, control 43): "<Post Game Statistics> <spaced_dash> <Tab>"
        let tab_label = &self.texts.tab_labels[self.active_tab.index()];
        let full_title = format!("{} {} {}", self.texts.main_title_prefix, self.texts.spaced_dash, tab_label);
        let title_r = theme::scale_frac_rect(TITLE_RECT, size);
        let tk = self.text_layout(size);
        let title_el =
            placed(tk.label(&full_title, title_r, self.font(CTL_MAIN_TITLE), 0.0, Align::Center, false, Color::WHITE));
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
            cb_skin.icon_size = 20.0 * sy;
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

        // Player name rows (controls 1..=16: tinted by player colour on Time Line tab, transparent elsewhere)
        for (i, player) in self.texts.players.iter().take(player_count).enumerate() {
            let (top, bottom) = player_row_y(i);
            let nr = theme::scale_frac_rect([0.0929, top, 0.2385, bottom], size);
            if self.active_tab == Tab::TimeLine {
                let tint = Color::from_rgba(player.colour[0], player.colour[1], player.colour[2], BAR_OPACITY);
                let bg = container(Space::new())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style { background: Some(tint.into()), ..Default::default() });
                layers.push(theme::place(bg, nr.x, nr.y, Length::Fixed(nr.width), Length::Fixed(nr.height)));
            }
            let display_name =
                if player.team > 0 { format!("{} (T{})", player.name, player.team) } else { player.name.clone() };
            let name_el = placed(tk.label(
                &display_name,
                nr,
                self.font(CTL_PLAYER_NAME_FIRST + i as u32),
                0.0,
                Align::Left,
                false,
                Color::WHITE,
            ));
            layers.push(theme::place(name_el, nr.x, nr.y, Length::Fixed(nr.width), Length::Fixed(nr.height)));
        }

        // Exit button (`pgs_exit_button`, control 33: `mBackgroundOpacity: 1.0`, `tahoma_14`)
        let er = theme::scale_frac_rect(EXIT_RECT, size);
        let mut btn_skin = theme::flat_button_skin(1.0, 13.0 * sy);
        btn_skin.font = theme::sans(iced_core::font::Weight::Normal);
        let exit_btn = FlatButton::new(btn_skin.clone(), "exit", self.texts.exit_label.clone())
            .placed_label(tk.button(&self.texts.exit_label, er, self.font(CTL_EXIT), 2.0, Color::WHITE))
            .on_press(Message::Exit);
        layers.push(theme::place(exit_btn, er.x, er.y, Length::Fixed(er.width), Length::Fixed(er.height)));

        // Seven tab radio buttons (`pgs_tab_*`, controls 34..=40 in exact toolkit control order)
        let mut tab_skin = self.assets.controls.radio.clone();
        tab_skin.text_size = 15.0 * sy;
        tab_skin.icon_size = 23.0 * sy;
        tab_skin.gap = 6.0 * sx;
        for (idx, def) in TABS.iter().enumerate() {
            let r = tab_rect(def, size);
            let selected = self.active_tab == def.tab;
            let tab_fill =
                container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 20.0 / 255.0, 0.6).into()),
                    ..Default::default()
                });
            layers.push(theme::place(
                tab_fill,
                r.x + 1.0,
                r.y + 1.0,
                Length::Fixed((r.width - 2.0).max(0.0)),
                Length::Fixed((r.height - 2.0).max(0.0)),
            ));
            let label = self.texts.tab_labels[idx].clone();
            let help = self.texts.tab_helps[idx].clone();
            let placed_tab = tk.toggle(&label, r, self.font(CTL_TAB_FIRST + idx as u32), 1.0, true, Color::WHITE);
            let toggle = SkinnedToggle::new(tab_skin.clone(), def.key, label, selected)
                .placed_label(placed_tab)
                .on_press(Message::SelectTab(def.tab))
                .on_hover(move |over| Message::Hover(if over { Some(help.clone()) } else { None }));
            layers.push(theme::place(toggle, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
            // 1px bevel perimeter drawn cleanly on top (sunken for active tab, raised for inactive tabs).
            let tab_border = BevelBox { background: None, fill: None, sunken: selected };
            layers.push(theme::place(tab_border, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Tab-specific content (bar bounds exact from `dbuicontrols.csv`)
        match self.active_tab {
            Tab::Summary => {
                let cols = [(0.2444, 0.4135), (0.4135, 0.5826), (0.5826, 0.7517), (0.7517, 0.9208)];
                let bars =
                    [(0.2521994, 0.4056696), (0.42130986, 0.57478005), (0.5904203, 0.7438905), (0.7595308, 0.913001)];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.summary.to_vec()).collect();
                self.push_stat_columns(
                    &mut layers,
                    size,
                    &self.texts.summary_cols,
                    (&SUMMARY_TITLES, SUMMARY_VALUES),
                    &cols,
                    &bars,
                    &vals,
                    &[],
                    &[],
                );
            }
            Tab::TimeLine => {
                self.push_timeline_graph(&mut layers, size, sy);
            }
            Tab::Military => {
                let cols = [
                    (0.24437928, 0.35679373),
                    (0.35679373, 0.4692082),
                    (0.4692082, 0.58162266),
                    (0.58162266, 0.69403714),
                    (0.69403714, 0.8064516),
                    (0.8064516, 0.9188661),
                ];
                let bars = [
                    (0.2512219, 0.34995112),
                    (0.36363637, 0.4623656),
                    (0.47605082, 0.56891495),
                    (0.5884653, 0.6871945),
                    (0.70087975, 0.799609),
                    (0.81329423, 0.9120235),
                ];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.military.to_vec()).collect();
                let low_best = [false, true, false, true, false, false];
                self.push_stat_columns(
                    &mut layers,
                    size,
                    &self.texts.military_cols,
                    (&MILITARY_TITLES, MILITARY_VALUES),
                    &cols,
                    &bars,
                    &vals,
                    &low_best,
                    &[],
                );
            }
            Tab::Economy => {
                let cols = [
                    (0.23949169, 0.34408602),
                    (0.34408602, 0.44868034),
                    (0.44868034, 0.5532747),
                    (0.5532747, 0.65786904),
                    (0.65786904, 0.76246333),
                    (0.76246333, 0.8670577),
                    (0.8670577, 0.97165203),
                ];
                let bars = [
                    (0.24437928, 0.33919844),
                    (0.3489736, 0.44477028),
                    (0.45454547, 0.5483871),
                    (0.5581623, 0.6529814),
                    (0.6627566, 0.75757575),
                    (0.7673509, 0.8621701),
                    (0.87194526, 0.9667644),
                ];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.economy.to_vec()).collect();
                self.push_stat_columns(
                    &mut layers,
                    size,
                    &self.texts.economy_cols,
                    (&ECONOMY_TITLES, ECONOMY_VALUES),
                    &cols,
                    &bars,
                    &vals,
                    &[],
                    &[],
                );
            }
            Tab::Epoch => {
                self.push_epoch_columns(&mut layers, size);
            }
            Tab::Society => {
                let cols = [
                    (0.24437928, 0.35679373),
                    (0.35679373, 0.4692082),
                    (0.4692082, 0.58162266),
                    (0.58162266, 0.69403714),
                    (0.69403714, 0.8064516),
                    (0.8064516, 0.9188661),
                ];
                let bars = [
                    (0.2512219, 0.34995112),
                    (0.36363637, 0.4623656),
                    (0.47605082, 0.56891495),
                    (0.5884653, 0.6871945),
                    (0.70087975, 0.799609),
                    (0.81329423, 0.9120235),
                ];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.society.to_vec()).collect();
                self.push_stat_columns(
                    &mut layers,
                    size,
                    &self.texts.society_cols,
                    (&SOCIETY_TITLES, SOCIETY_VALUES),
                    &cols,
                    &bars,
                    &vals,
                    &[],
                    &[],
                );
            }
            Tab::Misc => {
                let cols = [(0.2444, 0.4135), (0.4135, 0.5826), (0.5826, 0.7517), (0.7517, 0.9208)];
                let bars =
                    [(0.2521994, 0.4056696), (0.42130986, 0.57478005), (0.5904203, 0.7438905), (0.7595308, 0.913001)];
                let vals: Vec<Vec<u32>> = self.texts.players.iter().map(|p| p.misc.to_vec()).collect();
                self.push_stat_columns(
                    &mut layers,
                    size,
                    &self.texts.misc_cols,
                    (&MISC_TITLES, MISC_VALUES),
                    &cols,
                    &bars,
                    &vals,
                    &[],
                    &["%", "", "", ""],
                );
            }
        }

        // Hover tooltip banner
        if let Some(help) = HELP_DELAY.shown(self.help.as_deref(), self.pointer_rest).filter(|h| !h.is_empty()) {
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
