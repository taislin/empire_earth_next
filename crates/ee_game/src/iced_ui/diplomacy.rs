//! The in-game Diplomacy & Tribute dialog (form 27, `diplomacy_screen`) in iced: ornate silver panel
//! (`EEGenericBack`, opacity 0.5), column headers, local player row with live resource counts, up to 15 opponent rows
//! (custom chat toggle, player/civilization labels, their stance toward us, Ally toggle, and five resource tribute
//! buttons), and OK / Clear Tributes / Cancel buttons. All state changes and commands dispatch through
//! `screens::diplomacy`.

use ee_iced::{Element, FlatButton, PanelSkin, SkinnedPanel, SkinnedToggle, ToggleSkin, UiRenderer};
use iced_core::{alignment, Border, Color, Length, Rectangle, Size};
use iced_widget::{container, text, Stack};

use super::theme::{self, DESIGN};
use crate::screens::diplomacy::{
    DiplomacyHost, EE_SCREENS_DS_ALLIED, EE_SCREENS_DS_CANCEL, EE_SCREENS_DS_CLEAR, EE_SCREENS_DS_CUSTOM_CHAT,
    EE_SCREENS_DS_OK, EE_SCREENS_DS_TRIBUTE_LOWER, EE_SCREENS_DS_TRIBUTE_RAISE, EE_SCREENS_GAME_DS_CURRENT,
    EE_SCREENS_GAME_DS_PLAYERS, EE_SCREENS_GAME_DS_TEAMS_LOCKED, EE_SCREENS_OP_DS_BUTTON_NUMBER,
    EE_SCREENS_OP_DS_LABEL_NUMBER, EE_SCREENS_TEXT_DS_CIVILIZATION, EE_SCREENS_TEXT_DS_NAME,
};
use crate::screens::settings_form::EE_SCREENS_OP_CHECKBOX;

/// Form ID (`dbuiforms.csv`).
pub const FORM_DIPLOMACY: u32 = 27;

/// Control layout constants (`screens::diplomacy` & `dbuicontrols.csv`).
const DS_FIRST_ROW: u32 = 19;
const DS_MAX_ROWS: usize = 15;
const SLOT_NONE: u8 = 0xff;

/// Static probe keys for up to 15 opponent rows (custom chat, ally, and 5 tribute buttons).
const CHAT_KEYS: [&str; DS_MAX_ROWS] = [
    "chat_0", "chat_1", "chat_2", "chat_3", "chat_4", "chat_5", "chat_6", "chat_7", "chat_8", "chat_9", "chat_10",
    "chat_11", "chat_12", "chat_13", "chat_14",
];
const ALLY_KEYS: [&str; DS_MAX_ROWS] = [
    "ally_0", "ally_1", "ally_2", "ally_3", "ally_4", "ally_5", "ally_6", "ally_7", "ally_8", "ally_9", "ally_10",
    "ally_11", "ally_12", "ally_13", "ally_14",
];
const TRIBUTE_KEYS: [[&str; 5]; DS_MAX_ROWS] = [
    ["tribute_0_0", "tribute_0_1", "tribute_0_2", "tribute_0_3", "tribute_0_4"],
    ["tribute_1_0", "tribute_1_1", "tribute_1_2", "tribute_1_3", "tribute_1_4"],
    ["tribute_2_0", "tribute_2_1", "tribute_2_2", "tribute_2_3", "tribute_2_4"],
    ["tribute_3_0", "tribute_3_1", "tribute_3_2", "tribute_3_3", "tribute_3_4"],
    ["tribute_4_0", "tribute_4_1", "tribute_4_2", "tribute_4_3", "tribute_4_4"],
    ["tribute_5_0", "tribute_5_1", "tribute_5_2", "tribute_5_3", "tribute_5_4"],
    ["tribute_6_0", "tribute_6_1", "tribute_6_2", "tribute_6_3", "tribute_6_4"],
    ["tribute_7_0", "tribute_7_1", "tribute_7_2", "tribute_7_3", "tribute_7_4"],
    ["tribute_8_0", "tribute_8_1", "tribute_8_2", "tribute_8_3", "tribute_8_4"],
    ["tribute_9_0", "tribute_9_1", "tribute_9_2", "tribute_9_3", "tribute_9_4"],
    ["tribute_10_0", "tribute_10_1", "tribute_10_2", "tribute_10_3", "tribute_10_4"],
    ["tribute_11_0", "tribute_11_1", "tribute_11_2", "tribute_11_3", "tribute_11_4"],
    ["tribute_12_0", "tribute_12_1", "tribute_12_2", "tribute_12_3", "tribute_12_4"],
    ["tribute_13_0", "tribute_13_1", "tribute_13_2", "tribute_13_3", "tribute_13_4"],
    ["tribute_14_0", "tribute_14_1", "tribute_14_2", "tribute_14_3", "tribute_14_4"],
];

/// Localized string IDs (`dbuicontrols.csv` & `screens::diplomacy`).
const IDS_TITLE: u32 = 11003;
const IDS_CHAT: u32 = 7066;
const IDS_PLAYER_NAME: u32 = 30468;
const IDS_CIV_NAME: u32 = 7064;
const IDS_RELATIONSHIP: u32 = 7105;
const IDS_ALLY: u32 = 7106;
const IDS_OK: u32 = 7021;
const IDS_CLEAR_TRIBUTES: u32 = 7107;
const IDS_CANCEL: u32 = 7004;
const IDS_FRIENDLY: u32 = 29513;
const IDS_HOSTILE: u32 = 29514;

/// Short resource column headers & colours (Food, Wood, Stone, Gold, Iron).
const RESOURCE_HEADERS: [&str; 5] = ["Food", "Wood", "Stone", "Gold", "Iron"];
const RESOURCE_COLORS: [Color; 5] = [
    Color::from_rgb8(230, 140, 120),
    Color::from_rgb8(170, 210, 130),
    Color::from_rgb8(200, 200, 210),
    Color::from_rgb8(245, 215, 75),
    Color::from_rgb8(165, 195, 225),
];

/// Fractional rectangles from `dbuiback.csv` and `dbuicontrols.csv` (form 27).
const RECT_PANEL: [f32; 4] = [0.042033236, 0.06258149, 0.9599218, 0.84745765];
const RECT_TITLE: [f32; 4] = [0.05376344, 0.06518905, 0.9481916, 0.11734029];

const HDR_Y0: f32 = 0.11734029;
const HDR_Y1: f32 = 0.14863104;
const LOCAL_Y0: f32 = 0.15384616;
const LOCAL_Y1: f32 = 0.1851369;
const FIRST_ROW_Y0: f32 = 0.19295958;
const ROW_STEP_Y: f32 = 0.03911343;
const ROW_HEIGHT: f32 = 0.03129075;

const COL_STATUS: [f32; 2] = [0.05083089, 0.074291304];
const COL_CHAT: [f32; 2] = [0.08211144, 0.10068426];
const COL_NAME: [f32; 2] = [0.10752688, 0.30596286];
const COL_CIV: [f32; 2] = [0.3088954, 0.50635386];
const COL_STANCE: [f32; 2] = [0.5092864, 0.62463343];
const COL_ALLY: [f32; 2] = [0.65493643, 0.6735093];
const COL_RESOURCES: [[f32; 2]; 5] = [
    [0.7038123, 0.75171065],
    [0.75268817, 0.8005865],
    [0.80156404, 0.8494624],
    [0.8504399, 0.8983382],
    [0.8993157, 0.94721407],
];

const RECT_OK: [f32; 4] = [0.058651026, 0.7887875, 0.25317693, 0.82659715];
const RECT_CLEAR: [f32; 4] = [0.40273705, 0.7887875, 0.597263, 0.82659715];
const RECT_CANCEL: [f32; 4] = [0.7478006, 0.7887875, 0.9423265, 0.82659715];

/// One visible opponent row in the diplomacy table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpponentRow {
    /// Toolkit row index (0..15) used for layout & probe keys.
    pub row_index: usize,
    /// First toolkit control ID of this row (`DS_FIRST_ROW + row_index * 11`).
    pub row_control: u32,
    pub player_id: u32,
    pub name: String,
    pub civilization: String,
    pub human: bool,
    /// Whether the opponent currently treats the local player as friendly.
    pub their_stance_friendly: bool,
    /// Whether the local player's Ally checkbox is checked for this opponent.
    pub allied: bool,
    /// Whether the local player's Custom Chat checkbox is checked for this opponent.
    pub custom_chat: bool,
    /// Pending tribute amounts `[Food, Wood, Stone, Gold, Iron]`.
    pub tributes: [u32; 5],
}

/// Snapshot of the diplomacy dialog's labels, local player info, and opponent rows (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub title: String,
    pub chat_header: String,
    pub player_header: String,
    pub civ_header: String,
    pub stance_header: String,
    pub ally_header: String,
    pub ok_label: String,
    pub clear_label: String,
    pub cancel_label: String,
    pub friendly_label: String,
    pub hostile_label: String,
    pub local_name: String,
    pub local_civ: String,
    pub local_resources: [i32; 5],
    pub teams_locked: bool,
    pub rows: Vec<OpponentRow>,
}

impl Snapshot {
    pub fn read(host: &mut impl DiplomacyHost) -> Snapshot {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(IDS_TITLE);
        let chat_header = string(IDS_CHAT);
        let player_header = string(IDS_PLAYER_NAME);
        let civ_header = string(IDS_CIV_NAME);
        let stance_header = string(IDS_RELATIONSHIP);
        let ally_header = string(IDS_ALLY);
        let ok_label = string(IDS_OK);
        let clear_label = string(IDS_CLEAR_TRIBUTES);
        let cancel_label = string(IDS_CANCEL);
        let friendly_label = string(IDS_FRIENDLY);
        let hostile_label = string(IDS_HOSTILE);

        let current_index = host.call(EE_SCREENS_GAME_DS_CURRENT, 0, 0, 0, 0);
        let teams_locked = host.call(EE_SCREENS_GAME_DS_TEAMS_LOCKED, 0, 0, 0, 0) != 0;
        let num_players = host.call(EE_SCREENS_GAME_DS_PLAYERS, 0, 0, 0, 0);

        let Some(local) = host.player(current_index) else {
            return Snapshot {
                title,
                chat_header,
                player_header,
                civ_header,
                stance_header,
                ally_header,
                ok_label,
                clear_label,
                cancel_label,
                friendly_label,
                hostile_label,
                teams_locked,
                ..Default::default()
            };
        };

        let local_name = String::from_utf8_lossy(&host.text(EE_SCREENS_TEXT_DS_NAME, current_index)).into_owned();
        let local_civ =
            String::from_utf8_lossy(&host.text(EE_SCREENS_TEXT_DS_CIVILIZATION, current_index)).into_owned();
        let mut local_resources = local.resources;
        for (k, slot) in local_resources.iter_mut().enumerate() {
            let live = host.call(EE_SCREENS_OP_DS_LABEL_NUMBER, 14 + k as u32, 0, 0, 0) as i32;
            if live != 0 || local.resources[k] == 0 {
                *slot = live;
            }
        }

        let mut rows = Vec::new();
        let mut opponent = 1u32;
        if opponent == local.player_id {
            opponent += 1;
        }
        for row_index in 0..DS_MAX_ROWS {
            let row_control = DS_FIRST_ROW + (row_index as u32) * 11;
            if opponent < num_players {
                if let Some(p) = host.player(opponent) {
                    let hidden = p.observer || (p.human && p.slot == SLOT_NONE) || p.game_result == 2;
                    if !hidden {
                        let name = String::from_utf8_lossy(&host.text(EE_SCREENS_TEXT_DS_NAME, opponent)).into_owned();
                        let civilization =
                            String::from_utf8_lossy(&host.text(EE_SCREENS_TEXT_DS_CIVILIZATION, opponent)).into_owned();
                        let their_stance_friendly = p.enemies.get(local.player_id as usize).copied().unwrap_or(1) == 0;
                        let custom_chat = host.call(EE_SCREENS_OP_CHECKBOX, row_control + 1, 0, 0, 0) != 0;
                        let allied = host.call(EE_SCREENS_OP_CHECKBOX, row_control + 5, 0, 0, 0) != 0;
                        let mut tributes = [0u32; 5];
                        for (k, amount) in tributes.iter_mut().enumerate() {
                            *amount = host.call(EE_SCREENS_OP_DS_BUTTON_NUMBER, row_control + 6 + k as u32, 0, 0, 0);
                        }
                        rows.push(OpponentRow {
                            row_index,
                            row_control,
                            player_id: opponent,
                            name,
                            civilization,
                            human: p.human,
                            their_stance_friendly,
                            allied,
                            custom_chat,
                            tributes,
                        });
                    }
                }
            }
            opponent += 1;
            if opponent == local.player_id {
                opponent += 1;
            }
        }

        Snapshot {
            title,
            chat_header,
            player_header,
            civ_header,
            stance_header,
            ally_header,
            ok_label,
            clear_label,
            cancel_label,
            friendly_label,
            hostile_label,
            local_name,
            local_civ,
            local_resources,
            teams_locked,
            rows,
        }
    }
}

/// Messages produced by the Diplomacy dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    ToggleChat(usize, bool),
    ToggleAlly(usize, bool),
    RaiseTribute { row: usize, resource: usize },
    LowerTribute { row: usize, resource: usize },
    Ok,
    ClearTributes,
    Cancel,
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Set a toolkit checkbox (`row_control + 1` or `row_control + 5`) and dispatch its diplomacy event.
    ToggleCheckbox { control: u32, checked: bool, event: u32 },
    /// Dispatch a tribute raise/lower event with the target button control as the event entity.
    TributeClick { control: u32, event: u32 },
    /// Dispatch a form-level diplomacy event (`EE_SCREENS_DS_OK`, `CLEAR`, `CANCEL`).
    Event(u32),
}

/// Graphics assets (`EEGenericBack` panel skin and `uicontrols` checkbox skin).
#[derive(Clone)]
pub struct Assets {
    panel: PanelSkin,
    checkbox: ToggleSkin,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { panel: theme::synthetic_panel_skin(), checkbox: theme::synthetic_control_skins().checkbox }
    }

    pub fn load() -> Result<Assets, String> {
        let panel = theme::load_panel_skin()?;
        let checkbox = theme::load_control_skins()?.checkbox;
        Ok(Assets { panel, checkbox })
    }
}

/// Diplomacy & Tribute dialog state on the graphics thread.
pub struct DiplomacyDialog {
    assets: Assets,
    snapshot: Snapshot,
}

pub(crate) fn ok_button_rect(size: Size) -> Rectangle {
    theme::scale_frac_rect(RECT_OK, size)
}

pub(crate) fn clear_button_rect(size: Size) -> Rectangle {
    theme::scale_frac_rect(RECT_CLEAR, size)
}

pub(crate) fn cancel_button_rect(size: Size) -> Rectangle {
    theme::scale_frac_rect(RECT_CANCEL, size)
}

impl DiplomacyDialog {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        DiplomacyDialog { assets, snapshot }
    }

    /// Replaces the snapshot when form 27 opens or refreshes after a tribute/clear action.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Processes a widget message; returns an [`Action`] for the UI thread.
    pub fn update(&mut self, message: Message) -> Option<Action> {
        match message {
            Message::ToggleChat(idx, checked) => {
                let row = self.snapshot.rows.get_mut(idx)?;
                row.custom_chat = checked;
                Some(Action::ToggleCheckbox { control: row.row_control + 1, checked, event: EE_SCREENS_DS_CUSTOM_CHAT })
            }
            Message::ToggleAlly(idx, checked) => {
                if self.snapshot.teams_locked {
                    return None;
                }
                let row = self.snapshot.rows.get_mut(idx)?;
                row.allied = checked;
                Some(Action::ToggleCheckbox { control: row.row_control + 5, checked, event: EE_SCREENS_DS_ALLIED })
            }
            Message::RaiseTribute { row, resource } => {
                if resource >= 5 {
                    return None;
                }
                let r = self.snapshot.rows.get(row)?;
                Some(Action::TributeClick {
                    control: r.row_control + 6 + resource as u32,
                    event: EE_SCREENS_DS_TRIBUTE_RAISE,
                })
            }
            Message::LowerTribute { row, resource } => {
                if resource >= 5 {
                    return None;
                }
                let r = self.snapshot.rows.get(row)?;
                Some(Action::TributeClick {
                    control: r.row_control + 6 + resource as u32,
                    event: EE_SCREENS_DS_TRIBUTE_LOWER,
                })
            }
            Message::Ok => Some(Action::Event(EE_SCREENS_DS_OK)),
            Message::ClearTributes => {
                for row in &mut self.snapshot.rows {
                    row.tributes = [0; 5];
                }
                Some(Action::Event(EE_SCREENS_DS_CLEAR))
            }
            Message::Cancel => Some(Action::Event(EE_SCREENS_DS_CANCEL)),
        }
    }

    /// Lays out form 27 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Ornate silver panel (`diplomacy_background`, opacity 0.5)
        let pr = theme::scale_frac_rect(RECT_PANEL, size);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 0.5, true, sx, sy),
            pr.x,
            pr.y,
            Length::Fixed(pr.width),
            Length::Fixed(pr.height),
        ));

        // Title (`d_diplomacy_title_label`, control 0)
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let title = container(
            text(self.snapshot.title.clone())
                .size(22.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(theme::BUTTON_FOCUS_COLOR),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Column headers (controls 1..=10)
        let hdr_font = theme::sans(iced_core::font::Weight::Bold);
        let hdr_size = 13.0 * sy;
        let place_hdr = |label: String, cols: [f32; 2], color: Color| -> Element<'_, Message, R> {
            let r = theme::scale_frac_rect([cols[0], HDR_Y0, cols[1], HDR_Y1], size);
            let w = container(text(label).size(hdr_size).font(hdr_font).color(color))
                .center_x(Length::Fill)
                .center_y(Length::Fill);
            theme::place(w, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
        };
        layers.push(place_hdr(self.snapshot.chat_header.clone(), [0.058651026, 0.10654937], Color::WHITE));
        layers.push(place_hdr(self.snapshot.player_header.clone(), COL_NAME, Color::WHITE));
        layers.push(place_hdr(self.snapshot.civ_header.clone(), COL_CIV, Color::WHITE));
        layers.push(place_hdr(self.snapshot.stance_header.clone(), COL_STANCE, Color::WHITE));
        layers.push(place_hdr(self.snapshot.ally_header.clone(), [0.62561095, 0.70185727], Color::WHITE));
        for (k, (name, color)) in RESOURCE_HEADERS.iter().zip(RESOURCE_COLORS).enumerate() {
            layers.push(place_hdr((*name).to_owned(), COL_RESOURCES[k], color));
        }

        // Local player row (controls 11..=18)
        let row_font = theme::sans(iced_core::font::Weight::Normal);
        let row_bold = theme::sans(iced_core::font::Weight::Bold);
        let row_size = 13.0 * sy;
        let local_color = Color::from_rgb8(245, 225, 110);
        let place_cell = |label: String,
                          cols: [f32; 2],
                          y0: f32,
                          y1: f32,
                          color: Color,
                          font: iced_core::Font,
                          center: bool|
         -> Element<'_, Message, R> {
            let r = theme::scale_frac_rect([cols[0], y0, cols[1], y1], size);
            let c = container(text(label).size(row_size).font(font).color(color)).center_y(Length::Fill);
            let c = if center { c.center_x(Length::Fill) } else { c.align_x(alignment::Horizontal::Left) };
            theme::place(c, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
        };

        // Local status indicator
        let lsr = theme::scale_frac_rect([COL_STATUS[0], LOCAL_Y0, COL_STATUS[1], LOCAL_Y1], size);
        let local_badge = container(text("H").size(11.0 * sy).font(row_bold).color(Color::BLACK))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_| container::Style {
                background: Some(Color::from_rgb8(170, 157, 0).into()),
                border: Border { color: Color::WHITE, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            });
        layers.push(theme::place(local_badge, lsr.x, lsr.y, Length::Fixed(lsr.width), Length::Fixed(lsr.height)));

        layers.push(place_cell(
            self.snapshot.local_name.clone(),
            COL_NAME,
            LOCAL_Y0,
            LOCAL_Y1,
            local_color,
            row_bold,
            false,
        ));
        layers.push(place_cell(
            self.snapshot.local_civ.clone(),
            COL_CIV,
            LOCAL_Y0,
            LOCAL_Y1,
            local_color,
            row_font,
            false,
        ));
        for (k, amount) in self.snapshot.local_resources.iter().enumerate() {
            layers.push(place_cell(
                amount.to_string(),
                COL_RESOURCES[k],
                LOCAL_Y0,
                LOCAL_Y1,
                RESOURCE_COLORS[k],
                row_bold,
                true,
            ));
        }

        // Opponent rows (controls 19..=183)
        let mut cb_skin = self.assets.checkbox.clone();
        cb_skin.icon_size = (18.0 * sy).max(12.0);
        let mut tribute_skin = theme::flat_button_skin(0.6, 12.0 * sy);
        tribute_skin.font = row_bold;

        for (idx, row) in self.snapshot.rows.iter().enumerate() {
            let y0 = FIRST_ROW_Y0 + (row.row_index as f32) * ROW_STEP_Y;
            let y1 = y0 + ROW_HEIGHT;

            // Status indicator (Human gold / AI silver)
            let sr = theme::scale_frac_rect([COL_STATUS[0], y0, COL_STATUS[1], y1], size);
            let badge_bg = if row.human { Color::from_rgb8(170, 157, 0) } else { Color::from_rgb8(195, 195, 195) };
            let badge =
                container(text(if row.human { "H" } else { "AI" }).size(10.0 * sy).font(row_bold).color(Color::BLACK))
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(badge_bg.into()),
                        border: Border { color: Color::from_rgb8(90, 90, 90), width: 1.0, radius: 0.0.into() },
                        ..Default::default()
                    });
            layers.push(theme::place(badge, sr.x, sr.y, Length::Fixed(sr.width), Length::Fixed(sr.height)));

            // Custom chat checkbox (`row_control + 1`)
            let cr = theme::scale_frac_rect([COL_CHAT[0], y0, COL_CHAT[1], y1], size);
            let chat_key = CHAT_KEYS.get(row.row_index).copied().unwrap_or("chat");
            let chat_cb = SkinnedToggle::new(cb_skin.clone(), chat_key, String::new(), row.custom_chat)
                .on_press(Message::ToggleChat(idx, !row.custom_chat));
            layers.push(theme::place(chat_cb, cr.x, cr.y, Length::Fixed(cr.width), Length::Fixed(cr.height)));

            // Name & Civilization
            layers.push(place_cell(row.name.clone(), COL_NAME, y0, y1, Color::WHITE, row_font, false));
            layers.push(place_cell(row.civilization.clone(), COL_CIV, y0, y1, Color::WHITE, row_font, false));

            // Stance toward us
            let (stance_text, stance_color) = if row.their_stance_friendly {
                (self.snapshot.friendly_label.clone(), Color::from_rgb8(120, 235, 120))
            } else {
                (self.snapshot.hostile_label.clone(), Color::from_rgb8(245, 115, 115))
            };
            layers.push(place_cell(stance_text, COL_STANCE, y0, y1, stance_color, row_bold, true));

            // Ally checkbox (`row_control + 5`, disabled when teams are locked)
            let ar = theme::scale_frac_rect([COL_ALLY[0], y0, COL_ALLY[1], y1], size);
            let ally_key = ALLY_KEYS.get(row.row_index).copied().unwrap_or("ally");
            let mut ally_cb = SkinnedToggle::new(cb_skin.clone(), ally_key, String::new(), row.allied);
            if !self.snapshot.teams_locked {
                ally_cb = ally_cb.on_press(Message::ToggleAlly(idx, !row.allied));
            }
            layers.push(theme::place(ally_cb, ar.x, ar.y, Length::Fixed(ar.width), Length::Fixed(ar.height)));

            // Five tribute buttons (`row_control + 6..=10`)
            for (res, &amount) in row.tributes.iter().enumerate() {
                let tr = theme::scale_frac_rect([COL_RESOURCES[res][0], y0, COL_RESOURCES[res][1], y1], size);
                let mut skin = tribute_skin.clone();
                if amount > 0 {
                    skin.text_color = theme::BUTTON_FOCUS_COLOR;
                    skin.border_color = theme::BUTTON_FOCUS_COLOR;
                }
                let tkey = TRIBUTE_KEYS.get(row.row_index).and_then(|r| r.get(res)).copied().unwrap_or("tribute");
                let btn = FlatButton::new(skin, tkey, amount.to_string())
                    .on_press(Message::RaiseTribute { row: idx, resource: res });
                layers.push(theme::place(btn, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));
            }
        }

        // Bottom buttons (controls 184, 185, 186): OK, Clear Tributes, Cancel
        let mut btn_skin = theme::flat_button_skin(0.6, 15.0 * sy);
        btn_skin.font = row_bold;

        let okr = ok_button_rect(size);
        layers.push(theme::place(
            FlatButton::new(btn_skin.clone(), "ok", self.snapshot.ok_label.clone()).on_press(Message::Ok),
            okr.x,
            okr.y,
            Length::Fixed(okr.width),
            Length::Fixed(okr.height),
        ));

        let clr = clear_button_rect(size);
        layers.push(theme::place(
            FlatButton::new(btn_skin.clone(), "clear_tributes", self.snapshot.clear_label.clone())
                .on_press(Message::ClearTributes),
            clr.x,
            clr.y,
            Length::Fixed(clr.width),
            Length::Fixed(clr.height),
        ));

        let canr = cancel_button_rect(size);
        layers.push(theme::place(
            FlatButton::new(btn_skin, "cancel", self.snapshot.cancel_label.clone()).on_press(Message::Cancel),
            canr.x,
            canr.y,
            Length::Fixed(canr.width),
            Length::Fixed(canr.height),
        ));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "diplomacy_tests.rs"]
mod tests;
