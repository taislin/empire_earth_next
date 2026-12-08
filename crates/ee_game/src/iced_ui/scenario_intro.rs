//! The Scenario Intro / Briefing / Objectives / Hints dialog (form 19, `scenario_intro_screen_briefing_screen`) in
//! iced: the cyber-ninja background, upper and lower ornate silver panels (`EEGenericBack`), page title, scrollable
//! briefing/hints/history text, hover help banner, and up to seven action buttons (Map, Briefing, History, Hints,
//! Movie/Audio, Start Game, Back). All button presses dispatch through `screens::scenario_screens`.

use ee_iced::{Element, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{Color, ContentFit, Length, Size};
use iced_widget::{container, image, mouse_area, scrollable, text, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{self, Face};
use crate::screens::scenario_screens::{
    ScenarioHost, EE_SCREENS_GAME_SI_FLAGS, EE_SCREENS_GAME_SI_OPEN_MAP, EE_SCREENS_GAME_SI_OPEN_SOUND,
    EE_SCREENS_SI_BACK, EE_SCREENS_SI_BRIEFING, EE_SCREENS_SI_FLAG_IN_GAME, EE_SCREENS_SI_HINTS, EE_SCREENS_SI_HISTORY,
    EE_SCREENS_SI_MAP, EE_SCREENS_SI_MOVIE, EE_SCREENS_SI_START, EE_SCREENS_TEXT_SI_BRIEFING, EE_SCREENS_TEXT_SI_HINTS,
    EE_SCREENS_TEXT_SI_HISTORY, SC_FORM_INTRO,
};

/// Form ID (`dbuiforms.csv`).
pub const FORM_SCENARIO_INTRO: u32 = SC_FORM_INTRO;

/// Active text/map page on form 19.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Briefing,
    History,
    Hints,
    Map,
}

/// String IDs (`dbuicontrols.csv` & `screens::scenario_screens`).
const IDS_MAP: u32 = 7074;
const IDS_BRIEFING: u32 = 7075;
const IDS_HISTORY: u32 = 7076;
const IDS_HINTS: u32 = 7077;
const IDS_MOVIE: u32 = 7078;
const IDS_START: u32 = 7079;
const IDS_BACK: u32 = 7063;
const IDS_NO_DESCRIPTION: u32 = 7124;

/// Panel rectangles (`dbuiback.csv`).
const RECT_UPPER_PANEL: [f32; 4] = [0.0, 0.0, 1.0, 0.79632723];
const RECT_LOWER_PANEL: [f32; 4] = [0.0, 0.79799664, 1.0, 1.0];
const RECT_HELP_PANEL: [f32; 4] = [0.37421778, 0.7462437, 0.62578225, 0.79632723];

/// The title's and the body's fonts (`dbuifonts.csv` `tahoma_24`, `tahoma_16_bold`) and the form's designed height
/// (`dbuiforms.csv`: 800 x 600), which the body's font scales by.
const TITLE_PX: u32 = 24;
const BODY_TABLE_PX: u32 = 16;
const FORM_DESIGNED_HEIGHT: f32 = 600.0;

/// Content rectangles (`dbuicontrols.csv`).
const RECT_TITLE: [f32; 4] = [0.018773466, 0.011686143, 0.94242805, 0.061769616];
const RECT_TEXT: [f32; 4] = [0.03128911, 0.06677797, 0.9687109, 0.7295492];

/// Button metadata in toolkit control order (controls 0..=6).
struct ButtonDef {
    key: &'static str,
    string_id: u32,
    event: u32,
    rect: [f32; 4],
    page: Option<Page>,
}

const BUTTONS: [ButtonDef; 7] = [
    ButtonDef {
        key: "map",
        string_id: IDS_MAP,
        event: EE_SCREENS_SI_MAP,
        rect: [0.02503129, 0.8297162, 0.12891114, 0.9682805],
        page: Some(Page::Map),
    },
    ButtonDef {
        key: "briefing",
        string_id: IDS_BRIEFING,
        event: EE_SCREENS_SI_BRIEFING,
        rect: [0.15394242, 0.8297162, 0.25782228, 0.9682805],
        page: Some(Page::Briefing),
    },
    ButtonDef {
        key: "history",
        string_id: IDS_HISTORY,
        event: EE_SCREENS_SI_HISTORY,
        rect: [0.28285357, 0.8297162, 0.3867334, 0.9682805],
        page: Some(Page::History),
    },
    ButtonDef {
        key: "hints",
        string_id: IDS_HINTS,
        event: EE_SCREENS_SI_HINTS,
        rect: [0.4117647, 0.8297162, 0.51564455, 0.9682805],
        page: Some(Page::Hints),
    },
    ButtonDef {
        key: "movie",
        string_id: IDS_MOVIE,
        event: EE_SCREENS_SI_MOVIE,
        rect: [0.5406758, 0.8297162, 0.6445557, 0.9682805],
        page: None,
    },
    ButtonDef {
        key: "start",
        string_id: IDS_START,
        event: EE_SCREENS_SI_START,
        rect: [0.7434293, 0.8297162, 0.8473091, 0.9682805],
        page: None,
    },
    ButtonDef {
        key: "back",
        string_id: IDS_BACK,
        event: EE_SCREENS_SI_BACK,
        rect: [0.87234044, 0.8297162, 0.97622025, 0.9682805],
        page: None,
    },
];

/// Messages produced by the Scenario Intro dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Bottom bar button index (0..7) pressed.
    Press(usize),
    /// Pointer hovered (`true`) or left (`false`) button index (0..7).
    Hover(usize, bool),
}

/// Snapshot of localized labels, scenario texts, and button visibility (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub button_labels: Vec<String>,
    pub no_description: String,
    pub briefing: String,
    pub history: String,
    pub hints: String,
    pub has_map: bool,
    pub has_sound: bool,
    pub in_game: bool,
    /// Dynamic scenario briefing map backdrop loaded from the form's `-2` (`EEUIBMapBackground`), if present.
    pub backdrop: Option<theme::MapBackdrop>,
}

impl Snapshot {
    pub fn read(host: &mut impl ScenarioHost) -> Snapshot {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let button_labels = BUTTONS.iter().map(|b| string(b.string_id)).collect();
        let no_description = string(IDS_NO_DESCRIPTION);

        let briefing =
            String::from_utf8_lossy(&host.text(FORM_SCENARIO_INTRO, EE_SCREENS_TEXT_SI_BRIEFING, 0)).into_owned();
        let history =
            String::from_utf8_lossy(&host.text(FORM_SCENARIO_INTRO, EE_SCREENS_TEXT_SI_HISTORY, 0)).into_owned();
        let hints = String::from_utf8_lossy(&host.text(FORM_SCENARIO_INTRO, EE_SCREENS_TEXT_SI_HINTS, 0)).into_owned();

        let has_map = host.call(FORM_SCENARIO_INTRO, EE_SCREENS_GAME_SI_OPEN_MAP, 0, 0, 0, 0) != 0;
        let has_sound = host.call(FORM_SCENARIO_INTRO, EE_SCREENS_GAME_SI_OPEN_SOUND, 0, 0, 0, 0) != 0;
        let flags = host.call(FORM_SCENARIO_INTRO, EE_SCREENS_GAME_SI_FLAGS, 0, 0, 0, 0);
        let in_game = (flags & EE_SCREENS_SI_FLAG_IN_GAME) != 0;

        Snapshot {
            button_labels,
            no_description,
            briefing,
            history,
            hints,
            has_map,
            has_sound,
            in_game,
            backdrop: None,
        }
    }
}

/// Graphics assets (`bkg_cyber_ninja` 4 x 3 tiles, `EEGenericBack` panel skin, and 7 icon sprites).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
    button_icons: [iced_core::image::Handle; 7],
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        let icon = |v| theme::synthetic_background(v);
        Assets {
            background: theme::synthetic_background(80),
            panel: theme::synthetic_panel_skin(),
            button_icons: [icon(40), icon(60), icon(80), icon(100), icon(120), icon(140), icon(160)],
        }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_cyber_ninja", 4, 3)?;
        let panel = theme::load_panel_skin()?;
        let cut = |tex: &ee_iced::Rgba, top_half: bool| {
            let s = (tex.width / 256).max(1);
            let y0 = if top_half { 0 } else { 128 * s };
            let y1 = if top_half { 128 * s } else { 256 * s };
            tex.cut(0..(128 * s).min(tex.width), y0..y1.min(tex.height)).handle()
        };
        let map_tex = theme::texture("scenario_map")?;
        let hist_tex = theme::texture("scenario_history")?;
        let mov_tex = theme::texture("scenario_movie")?;
        let cancel_tex = theme::texture("scenario_cancel")?;
        let button_icons = [
            cut(&map_tex, true),    // 0: map
            cut(&map_tex, false),   // 1: briefing
            cut(&hist_tex, true),   // 2: history
            cut(&hist_tex, false),  // 3: hints
            cut(&mov_tex, true),    // 4: movie
            cut(&mov_tex, false),   // 5: start
            cut(&cancel_tex, true), // 6: back
        ];
        Ok(Assets { background, panel, button_icons })
    }
}

/// Scenario Intro / Briefing dialog state on the graphics thread.
pub struct ScenarioIntroDialog {
    assets: Assets,
    snapshot: Snapshot,
    page: Page,
    hovered: Option<usize>,
    fonts: toolkit_text::FontCache,
}

#[cfg(test)]
pub(crate) fn button_rect(index: usize, size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(BUTTONS[index].rect, size)
}

impl ScenarioIntroDialog {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`] plus any dynamic backdrop).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        let mut images = self.assets.preload_images();
        if let Some(bg) = &self.snapshot.backdrop {
            images.push(bg.handle.clone());
        }
        images
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        ScenarioIntroDialog { assets, snapshot, page: Page::Briefing, hovered: None, fonts: Default::default() }
    }

    /// Replaces the snapshot when form 19 (re)opens.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.page = Page::Briefing;
        self.hovered = None;
    }

    pub fn page(&self) -> Page {
        self.page
    }

    fn is_button_visible(&self, index: usize) -> bool {
        match index {
            0 => self.snapshot.has_map,
            4 => self.snapshot.has_sound,
            5 => !self.snapshot.in_game,
            _ => true,
        }
    }

    /// Active page title (or empty on Map view, matching `screens::scenario_screens::dispatch`).
    pub fn active_title(&self) -> &str {
        match self.page {
            Page::Briefing => self.snapshot.button_labels.get(1).map_or("", String::as_str),
            Page::History => self.snapshot.button_labels.get(2).map_or("", String::as_str),
            Page::Hints => self.snapshot.button_labels.get(3).map_or("", String::as_str),
            Page::Map => "",
        }
    }

    /// Active page body text (falls back to `no_description` when a text page is empty).
    pub fn active_body(&self) -> &str {
        let raw = match self.page {
            Page::Briefing => self.snapshot.briefing.as_str(),
            Page::History => self.snapshot.history.as_str(),
            Page::Hints => self.snapshot.hints.as_str(),
            Page::Map => return "",
        };
        if raw.is_empty() {
            self.snapshot.no_description.as_str()
        } else {
            raw
        }
    }

    /// Processes a widget message; returns `Some(event)` when a button is pressed.
    pub fn update(&mut self, message: Message) -> Option<u32> {
        match message {
            Message::Press(index) => {
                let def = BUTTONS.get(index)?;
                if !self.is_button_visible(index) {
                    return None;
                }
                if let Some(p) = def.page {
                    self.page = p;
                } else if index == 4 {
                    // Movie / briefing audio returns to briefing page after triggering.
                    self.page = Page::Briefing;
                }
                Some(def.event)
            }
            Message::Hover(index, true) => {
                self.hovered = Some(index);
                None
            }
            Message::Hover(index, false) => {
                if self.hovered == Some(index) {
                    self.hovered = None;
                }
                None
            }
        }
    }

    /// Lays out form 19 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        // The briefing's map (`-2`, drawn as `UIBFull` draws it) when loaded, else the default background
        let mut layers: Vec<Element<'_, Message, R>> = vec![match &self.snapshot.backdrop {
            Some(backdrop) => theme::map_backdrop(backdrop, size),
            None => iced_widget::image(self.assets.background.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(iced_core::ContentFit::Fill)
                .into(),
        }];

        // Upper backdrop tint (`si_screen_upper_background`, opacity 0.5, borderless) — shown on text pages
        if self.page != Page::Map {
            let ur = theme::scale_frac_rect(RECT_UPPER_PANEL, size);
            let tint = container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
                background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.5).into()),
                ..Default::default()
            });
            layers.push(theme::place(tint, ur.x, ur.y, Length::Fixed(ur.width), Length::Fixed(ur.height)));
        }

        // Full-screen outer border (`si_screen_borders`, opacity 0.0, corners true, 800x600 design scale)
        let (panel_sx, panel_sy) = (size.width / 800.0, size.height / 600.0);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 0.0, true, panel_sx, panel_sy),
            0.0,
            0.0,
            Length::Fixed(size.width),
            Length::Fixed(size.height),
        ));

        // Lower button bar panel (`si_screen_lower_background`, opacity 0.6, 800x600 design scale)
        let lr = theme::scale_frac_rect(RECT_LOWER_PANEL, size);
        layers.push(theme::place(
            SkinnedPanel::new(self.assets.panel.clone(), 0.6, true, panel_sx, panel_sy),
            lr.x,
            lr.y,
            Length::Fixed(lr.width),
            Length::Fixed(lr.height),
        ));

        // Active page title (`si_title`, control 8: `tahoma_24`, the table's size, centred, white)
        let title_str = self.active_title();
        if let (false, Some(font)) = (title_str.is_empty(), self.fonts.get(Face::Sans, TITLE_PX, false)) {
            let tr = theme::scale_frac_rect(RECT_TITLE, size);
            let title = font.text(toolkit_text::centered_label(&font, title_str, tr), Color::WHITE);
            layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));
        }

        // Scrollable briefing / history / hints body (`si_text_label`, control 7: `tahoma_16_bold` scaled to the
        // window as a multi-line label, white, transparent): the toolkit's lines and glyph positions. Its lines are
        // split narrower by the scroll bar's strip even when they fit (measured at 1024 x 768: no line passes x 969)
        let body_str = self.active_body();
        let body_font = self.fonts.get(Face::Sans, BODY_TABLE_PX, true).and_then(|table| {
            let px = toolkit_text::window_scaled_px(&table, size.height, FORM_DESIGNED_HEIGHT);
            self.fonts.get(Face::Sans, px, true)
        });
        if let (false, Some(font)) = (body_str.is_empty(), body_font) {
            let br = theme::scale_frac_rect(RECT_TEXT, size);
            let (glyphs, height) = toolkit_text::multi_line_label(&font, body_str, br, 0.0, true);
            let body = scrollable(font.text(glyphs, Color::WHITE).width(Length::Fill).height(Length::Fixed(height)))
                .width(Length::Fill)
                .height(Length::Fill);
            layers.push(theme::place(body, br.x, br.y, Length::Fixed(br.width), Length::Fixed(br.height)));
        }

        // Hover help box (`si_screen_help_text_border` + `si_help_text`, control 9)
        if let Some(label) = self.hovered.and_then(|i| self.snapshot.button_labels.get(i)).filter(|s| !s.is_empty()) {
            let hr = theme::scale_frac_rect(RECT_HELP_PANEL, size);
            layers.push(theme::place(
                SkinnedPanel::new(self.assets.panel.clone(), 0.6, true, sx, sy),
                hr.x,
                hr.y,
                Length::Fixed(hr.width),
                Length::Fixed(hr.height),
            ));
            let help = container(
                text(label.clone())
                    .size(14.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Bold))
                    .color(theme::BUTTON_FOCUS_COLOR),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill);
            layers.push(theme::place(help, hr.x, hr.y, Length::Fixed(hr.width), Length::Fixed(hr.height)));
        }

        // Bottom bar icon buttons in toolkit control order (controls 0..=6)
        for (idx, def) in BUTTONS.iter().enumerate() {
            if !self.is_button_visible(idx) {
                continue;
            }
            let label = self.snapshot.button_labels.get(idx).cloned().unwrap_or_default();
            // the picture covers one pixel more right and down than the control (the toolkit's bitmap span)
            let pic = theme::bitmap_frac_rect(def.rect, size);
            let icon = image(self.assets.button_icons[idx].clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill);
            layers.push(theme::place(icon, pic.x, pic.y, Length::Fixed(pic.width), Length::Fixed(pic.height)));
            let r = theme::scale_frac_rect(def.rect, size);
            let interactive = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                .on_press(Message::Press(idx))
                .on_enter(Message::Hover(idx, true))
                .on_exit(Message::Hover(idx, false));
            layers.push(theme::place(
                ProbeWrap::new(def.key, label, interactive),
                r.x,
                r.y,
                Length::Fixed(r.width),
                Length::Fixed(r.height),
            ));
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

/// Decodes PNG or JPEG backdrop bytes into an iced image handle.
pub(crate) fn decode_backdrop_bytes(bytes: &[u8]) -> Option<theme::MapBackdrop> {
    if bytes.starts_with(b"\x89PNG") {
        let png = ee_base::png::png_to_texture(&[bytes]).ok()?;
        let frame = png.frames.first()?;
        let rgba = match frame.channels {
            4 => ee_iced::Rgba { width: frame.width, height: frame.height, pixels: frame.pixels.clone() },
            _ => ee_iced::Rgba::from_rgb(frame.width, frame.height, &frame.pixels),
        };
        return Some(theme::MapBackdrop { width: rgba.width, height: rgba.height, handle: rgba.handle() });
    }
    let mut input = ee_base::jpeg::SliceInput { data: bytes, pos: 0 };
    let (w, h, px) = ee_base::jpeg::decode_argb(&mut input).ok()?;
    let mut pixels = Vec::with_capacity(px.len() * 4);
    for argb in px {
        let r = ((argb >> 16) & 0xFF) as u8;
        let g = ((argb >> 8) & 0xFF) as u8;
        let b = (argb & 0xFF) as u8;
        pixels.extend_from_slice(&[r, g, b, 255]);
    }
    Some(theme::MapBackdrop { handle: ee_iced::Rgba { width: w, height: h, pixels }.handle(), width: w, height: h })
}

#[cfg(test)]
#[path = "scenario_intro_tests.rs"]
mod tests;
