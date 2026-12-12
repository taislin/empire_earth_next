//! The in-game Diplomacy & Tribute dialog (form 27, `diplomacy_screen`) in iced: ornate silver panel
//! (`EEGenericBack`, opacity 0.5), column headers, local player row with live resource counts, up to 15 opponent rows
//! (custom chat toggle, player/civilization labels, their stance toward us, Ally toggle, and five resource tribute
//! buttons), and OK / Clear Tributes / Cancel buttons. All state changes and commands dispatch through
//! `screens::diplomacy`.

use ee_iced::{Element, FlatButton, PanelSkin, SkinnedPanel, SkinnedToggle, ToggleSkin, UiRenderer};
use iced_core::{Color, ContentFit, Length, Rectangle, Size};
use iced_widget::{image, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{Align, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::diplomacy::{
    DiplomacyHost, EE_SCREENS_DS_CANCEL, EE_SCREENS_DS_CLEAR, EE_SCREENS_DS_OK, EE_SCREENS_DS_TRIBUTE_LOWER,
    EE_SCREENS_DS_TRIBUTE_RAISE, EE_SCREENS_GAME_DS_CURRENT, EE_SCREENS_GAME_DS_PLAYERS,
    EE_SCREENS_GAME_DS_TEAMS_LOCKED, EE_SCREENS_TEXT_DS_CIVILIZATION, EE_SCREENS_TEXT_DS_NAME,
};
use crate::screens::settings_form::EE_SCREENS_OP_CHECKBOX;

/// Form ID (`dbuiforms.csv`).
pub const FORM_DIPLOMACY: u32 = 27;

/// Snapshot reads can run while another dialog covers diplomacy.
fn model(nav: &mut super::nav::Nav) -> Option<&mut super::nav::Model> {
    nav.model_of(FORM_DIPLOMACY)
}

#[cfg(not(test))]
pub(crate) fn with_model<R>(f: impl FnOnce(&mut super::nav::Model) -> R) -> Option<R> {
    super::mailbox(|m| model(&mut m.nav).map(f))
}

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

/// Resource icon header vertical span (`dbuicontrols.csv` controls 6..=10).
const RES_ICON_Y0: f32 = 0.10430248;
const RES_ICON_Y1: f32 = 0.14863104;
/// Resource icon horizontal spans (`dbuicontrols.csv` controls 6..=10: food, wood, stone, gold, iron).
const RES_ICON_COLS: [[f32; 2]; 5] = [
    [0.7028348, 0.75268817],
    [0.75171065, 0.80156404],
    [0.8005865, 0.8504399],
    [0.8494624, 0.8993157],
    [0.8983382, 0.9481916],
];
/// Resource icon UV cuts in `ingamebackground_01a.png` (256 x 256): `[left, top, right, bottom]`.
const RES_ICON_UVS: [[u32; 4]; 5] = [
    [95, 35, 147, 70],  // food
    [199, 0, 251, 34],  // wood
    [95, 0, 147, 34],   // stone
    [147, 0, 199, 35],  // gold
    [147, 35, 199, 70], // iron
];

/// Fractional rectangles from `dbuiforms.csv`, `dbuiback.csv`, and `dbuicontrols.csv` (form 27).
const RECT_FORM: [f32; 4] = [0.04398827, 0.06518905, 0.95796674, 0.84745765];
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
            let live = host.label_number(14 + k as u32);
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
                            *amount = host.tribute(row_control + 6 + k as u32) as u32;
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
    /// A check box (`row_control + 1` or `row_control + 5`) set on the screen's model (its check fires the diplomacy
    /// event the open hung on it).
    ToggleCheckbox { control: u32, checked: bool },
    /// Dispatch a tribute raise/lower event with the target button control as the event entity.
    TributeClick { control: u32, event: u32 },
    /// Dispatch a form-level diplomacy event (`EE_SCREENS_DS_OK`, `CLEAR`, `CANCEL`).
    Event(u32),
}

/// Graphics assets (`EEGenericBack` panel skin, `uicontrols` checkbox skin, resource icons, and network status icon).
#[derive(Clone)]
pub struct Assets {
    panel: PanelSkin,
    checkbox: ToggleSkin,
    resource_icons: [iced_core::image::Handle; 5],
    status_icon: iced_core::image::Handle,
    /// The controls' fonts (their `dbuicontrols` records).
    fonts: ScreenFonts,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        let swatch = |r: u8, g: u8, b: u8| -> iced_core::image::Handle {
            let mut pixels = Vec::with_capacity(16 * 16 * 4);
            for _ in 0..(16 * 16) {
                pixels.extend_from_slice(&[r, g, b, 255]);
            }
            ee_iced::Rgba { width: 16, height: 16, pixels }.handle()
        };
        Assets {
            panel: theme::synthetic_panel_skin(),
            checkbox: theme::synthetic_control_skins().checkbox,
            resource_icons: [
                swatch(200, 60, 40),
                swatch(140, 95, 50),
                swatch(150, 150, 160),
                swatch(220, 185, 45),
                swatch(120, 135, 155),
            ],
            status_icon: swatch(180, 180, 180),
            fonts: fonts(&UiDb::repo()).expect("form 27's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        let panel = theme::load_panel_skin()?;
        let checkbox = theme::load_control_skins()?.checkbox;
        let hud_sheet = theme::texture("ingamebackground_01a")?;
        let hs = (hud_sheet.width / 256).max(1);
        let resource_icons = std::array::from_fn(|k| {
            let [l, t, r, b] = RES_ICON_UVS[k];
            hud_sheet.cut(l * hs..r * hs, t * hs..b * hs).handle()
        });
        let net_sheet = theme::texture("network")?;
        let ns = (net_sheet.width / 128).max(1);
        let status_icon = net_sheet.cut(0..24 * ns, 0..24 * ns).handle();
        Ok(Assets { panel, checkbox, resource_icons, status_icon, fonts: fonts(db)? })
    }
}

/// Diplomacy & Tribute dialog state on the graphics thread.
pub struct DiplomacyDialog {
    assets: Assets,
    snapshot: Snapshot,
    /// The toolkit's fonts for the labels (`toolkit_text`).
    fonts: FontCache,
}

/// The dialog's text controls (`dbuicontrols` form 27): the title, the column headings (1..=5), the local player's
/// row (12, 13, its resources 14..=18), an opponent row's name, civilization and stance (`row_control + 2..=4`) and
/// tributes (`row_control + 6..=10`), the bottom buttons.
const CTL_TITLE: u32 = 0;
const CTL_HEADINGS: [u32; 5] = [1, 2, 3, 4, 5];
const CTL_LOCAL_NAME: u32 = 12;
const CTL_LOCAL_CIV: u32 = 13;
const CTL_LOCAL_RESOURCES: u32 = 14;
const CTL_OK: u32 = 184;
const CTL_CLEAR: u32 = 185;
const CTL_CANCEL: u32 = 186;

/// The fonts of the dialog's text controls, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    let mut controls = vec![CTL_TITLE, CTL_LOCAL_NAME, CTL_LOCAL_CIV, CTL_OK, CTL_CLEAR, CTL_CANCEL];
    controls.extend(CTL_HEADINGS);
    controls.extend((0..5).map(|k| CTL_LOCAL_RESOURCES + k));
    for row in 0..DS_MAX_ROWS as u32 {
        let first = DS_FIRST_ROW + row * 11;
        controls.extend([first + 2, first + 3, first + 4]);
        controls.extend((6..=10).map(|k| first + k));
    }
    db.screen_fonts(&[(FORM_DIPLOMACY, &controls)])
}
/// The local player's resource amounts (`d_players_*_label`, number labels): rows 120 to 139, under the icons.
const LOCAL_RES_Y0: f32 = 0.15645372;
const LOCAL_RES_Y1: f32 = 0.18122555;

/// A placed text as an element (nothing when there is no text).
fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => iced_widget::Space::new().into(),
    }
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
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        DiplomacyDialog { assets, snapshot, fonts: FontCache::default() }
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
                Some(Action::ToggleCheckbox { control: row.row_control + 1, checked })
            }
            Message::ToggleAlly(idx, checked) => {
                if self.snapshot.teams_locked {
                    return None;
                }
                let row = self.snapshot.rows.get_mut(idx)?;
                row.allied = checked;
                Some(Action::ToggleCheckbox { control: row.row_control + 5, checked })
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

        // Silver-framed panel (`diplomacy_background`, row 18: `attr=(1,0,0)` small corners, opacity 0.5),
        // clipped to form 27's `dbuiforms.csv` bounds (`RECT_FORM`) so its 2px overhang matches the toolkit.
        let pr = theme::scale_frac_rect(RECT_PANEL, size);
        let fr = theme::scale_frac_rect(RECT_FORM, size);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 0.5, false, sx, sy).clip_to(fr),
            pr.x,
            pr.y,
            Length::Fixed(pr.width),
            Length::Fixed(pr.height),
        ));

        // Title (`d_diplomacy_title_label`, control 0: `times_new_roman24_bold`, white)
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let fonts = &self.assets.fonts;
        let font = |control: u32| fonts.of(FORM_DIPLOMACY, control);
        let designed_height = fonts.designed_height(FORM_DIPLOMACY);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height };
        let title =
            placed(tk.label(&self.snapshot.title, tr, font(CTL_TITLE), 0.0, Align::Center, false, Color::WHITE));
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Column headers (controls 1..=10)
        let place_hdr = |label: &str, control: u32, cols: [f32; 2], align: Align| -> Element<'_, Message, R> {
            let r = theme::scale_frac_rect([cols[0], HDR_Y0, cols[1], HDR_Y1], size);
            let w = placed(tk.label(label, r, font(control), 0.0, align, false, Color::WHITE));
            theme::place(w, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
        };
        // the Chat heading is right-aligned (`d_chat_label`), the others centred
        layers.push(place_hdr(&self.snapshot.chat_header, CTL_HEADINGS[0], [0.058651026, 0.10654937], Align::Right));
        layers.push(place_hdr(&self.snapshot.player_header, CTL_HEADINGS[1], COL_NAME, Align::Center));
        layers.push(place_hdr(&self.snapshot.civ_header, CTL_HEADINGS[2], COL_CIV, Align::Center));
        layers.push(place_hdr(&self.snapshot.stance_header, CTL_HEADINGS[3], COL_STANCE, Align::Center));
        layers.push(place_hdr(&self.snapshot.ally_header, CTL_HEADINGS[4], [0.62561095, 0.70185727], Align::Center));
        for (k, cols) in RES_ICON_COLS.iter().enumerate() {
            let r = theme::scale_frac_rect([cols[0], RES_ICON_Y0, cols[1], RES_ICON_Y1], size);
            let icon = image(self.assets.resource_icons[k].clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill);
            layers.push(theme::place(icon, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }

        // Local player row (controls 11..=18: `tahoma_14`, white, centered, `mBackgroundOpacity = 0.3`)
        let row_font = theme::sans(iced_core::font::Weight::Normal);
        let cell_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.3);
        let place_cell = |label: String, control: u32, cols: [f32; 2], y0: f32, y1: f32| -> Element<'_, Message, R> {
            let r = theme::scale_frac_rect([cols[0], y0, cols[1], y1], size);
            let c = iced_widget::container(placed(tk.label(
                &label,
                r,
                font(control),
                0.0,
                Align::Center,
                false,
                Color::WHITE,
            )))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| iced_widget::container::Style { background: Some(cell_bg.into()), ..Default::default() });
            theme::place(c, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
        };

        // Status icon helper (`screens::diplomacy`: `HUMAN_COLOUR` / `COMPUTER_COLOUR` behind `network.sst`)
        let human_bg = Color::from_rgb(0.667, 0.616, 0.0);
        let computer_bg = Color::from_rgb(0.85, 0.85, 0.85);
        let place_status = |y0: f32, y1: f32, bg_color: Color| -> Element<'_, Message, R> {
            let sr = theme::scale_frac_rect([COL_STATUS[0], y0, COL_STATUS[1], y1], size);
            let icon = iced_widget::container(
                image(self.assets.status_icon.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| iced_widget::container::Style { background: Some(bg_color.into()), ..Default::default() });
            theme::place(icon, sr.x, sr.y, Length::Fixed(sr.width), Length::Fixed(sr.height))
        };

        // Local status indicator (`textures\Network.sst`, control 11)
        layers.push(place_status(LOCAL_Y0, LOCAL_Y1, human_bg));

        layers.push(place_cell(self.snapshot.local_name.clone(), CTL_LOCAL_NAME, COL_NAME, LOCAL_Y0, LOCAL_Y1));
        layers.push(place_cell(self.snapshot.local_civ.clone(), CTL_LOCAL_CIV, COL_CIV, LOCAL_Y0, LOCAL_Y1));
        for (k, amount) in self.snapshot.local_resources.iter().enumerate() {
            layers.push(place_cell(
                amount.to_string(),
                CTL_LOCAL_RESOURCES + k as u32,
                COL_RESOURCES[k],
                LOCAL_RES_Y0,
                LOCAL_RES_Y1,
            ));
        }

        // Opponent rows (controls 19..=183)
        let mut cb_skin = self.assets.checkbox.clone();
        cb_skin.icon_size = 19.0;
        let mut tribute_skin = theme::flat_button_skin(0.0, 15.0 * sy);
        tribute_skin.font = row_font;

        for (idx, row) in self.snapshot.rows.iter().enumerate() {
            let y0 = FIRST_ROW_Y0 + (row.row_index as f32) * ROW_STEP_Y;
            let y1 = y0 + ROW_HEIGHT;

            // Status indicator (`textures\Network.sst`)
            layers.push(place_status(y0, y1, if row.human { human_bg } else { computer_bg }));

            // Custom chat checkbox (`row_control + 1`)
            let cr = theme::scale_frac_rect([COL_CHAT[0], y0, COL_CHAT[1], y1], size);
            let chat_key = CHAT_KEYS.get(row.row_index).copied().unwrap_or("chat");
            let chat_cb = SkinnedToggle::new(cb_skin.clone(), chat_key, String::new(), row.custom_chat)
                .on_press(Message::ToggleChat(idx, !row.custom_chat));
            layers.push(theme::place(chat_cb, cr.x, cr.y, Length::Fixed(cr.width), Length::Fixed(cr.height)));

            // Name, Civilization, and Stance (`tahoma_14`, white, centered)
            layers.push(place_cell(row.name.clone(), row.row_control + 2, COL_NAME, y0, y1));
            layers.push(place_cell(row.civilization.clone(), row.row_control + 3, COL_CIV, y0, y1));
            let stance_text = if row.their_stance_friendly {
                self.snapshot.friendly_label.clone()
            } else {
                self.snapshot.hostile_label.clone()
            };
            layers.push(place_cell(stance_text, row.row_control + 4, COL_STANCE, y0, y1));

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
                let placed_amount =
                    tk.button(&amount.to_string(), tr, font(row.row_control + 6 + res as u32), 2.0, skin.text_color);
                let btn = FlatButton::new(skin, tkey, amount.to_string())
                    .placed_label(placed_amount)
                    .on_press(Message::RaiseTribute { row: idx, resource: res });
                layers.push(theme::place(btn, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));
            }
        }

        // Bottom buttons (controls 184, 185, 186: `bgOp=0.5`, `tahoma_14`): OK, Clear Tributes, Cancel
        let mut btn_skin = theme::flat_button_skin(0.5, 15.0 * sy);
        btn_skin.font = row_font;

        let okr = ok_button_rect(size);
        layers.push(theme::place(
            FlatButton::new(btn_skin.clone(), "ok", self.snapshot.ok_label.clone())
                .placed_label(tk.button(&self.snapshot.ok_label, okr, font(CTL_OK), 2.0, Color::WHITE))
                .on_press(Message::Ok),
            okr.x,
            okr.y,
            Length::Fixed(okr.width),
            Length::Fixed(okr.height),
        ));

        let clr = clear_button_rect(size);
        layers.push(theme::place(
            FlatButton::new(btn_skin.clone(), "clear_tributes", self.snapshot.clear_label.clone())
                .placed_label(tk.button(&self.snapshot.clear_label, clr, font(CTL_CLEAR), 2.0, Color::WHITE))
                .on_press(Message::ClearTributes),
            clr.x,
            clr.y,
            Length::Fixed(clr.width),
            Length::Fixed(clr.height),
        ));

        let canr = cancel_button_rect(size);
        layers.push(theme::place(
            FlatButton::new(btn_skin, "cancel", self.snapshot.cancel_label.clone())
                .placed_label(tk.button(&self.snapshot.cancel_label, canr, font(CTL_CANCEL), 2.0, Color::WHITE))
                .on_press(Message::Cancel),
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
