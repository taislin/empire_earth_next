//! The Scenario Intro / Briefing / Objectives / Hints dialog (form 19, `scenario_intro_screen_briefing_screen`) in
//! iced: the cyber-ninja background, upper and lower ornate silver panels (`EEGenericBack`), page title, scrollable
//! briefing/hints/history text, hover help banner, and up to seven action buttons (Map, Briefing, History, Hints,
//! Movie/Audio, Start Game, Back). All button presses dispatch through `screens::scenario_screens`.

use ee_iced::{Element, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::layout::{self, Layout};
use iced_core::widget::{tree, Tree};
use iced_core::{
    image as core_image, mouse, renderer, Background, Color, ContentFit, Event, Length, Rectangle, Shell, Size, Widget,
};
use iced_widget::{container, image, mouse_area, text, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text;
use super::ui_db::{ScreenFonts, UiDb};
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

/// The page's title (`si_title`) and body (`si_text_label`): their fonts are their `dbuicontrols` records'.
const CTL_BODY: u32 = 7;
const CTL_TITLE: u32 = 8;

/// The fonts of the title and the body, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    db.screen_fonts(&[(FORM_SCENARIO_INTRO, &[CTL_BODY, CTL_TITLE])])
}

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

/// The screen event of form 19's control `control` (its buttons, controls 0..=6 in [`BUTTONS`]' order: the fixture's
/// `click 19 n`, EE-SIM's), if it has one.
pub(crate) fn control_event(control: u32) -> Option<u32> {
    BUTTONS.get(control as usize).map(|b| b.event)
}

/// Messages produced by the Scenario Intro dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Bottom bar button index (0..7) pressed.
    Press(usize),
    /// Pointer hovered (`true`) or left (`false`) button index (0..7).
    Hover(usize, bool),
    /// Scroll offset (top visible line index) changed for the body text.
    ScrollSet(usize),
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

/// Graphics assets (`bkg_cyber_ninja` 4 x 3 tiles, `EEGenericBack` panel skin, 7 icon sprites, and scrollbar sprites).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
    button_icons: [iced_core::image::Handle; 7],
    scroll_up: iced_core::image::Handle,
    scroll_down: iced_core::image::Handle,
    scroll_thumb: iced_core::image::Handle,
    /// The controls' fonts (their `dbuicontrols` records).
    fonts: ScreenFonts,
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
            scroll_up: icon(150),
            scroll_down: icon(140),
            scroll_thumb: icon(180),
            fonts: fonts(&UiDb::repo()).expect("form 19's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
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
        let controls = theme::texture(&theme::active_theme().ui_controls_texture)?;
        let cs = if controls.width >= 128 && controls.width.is_multiple_of(128) { controls.width / 128 } else { 1 };
        let cell = |x0: u32, x1: u32, y0: u32, y1: u32| controls.cut(x0 * cs..x1 * cs, y0 * cs..y1 * cs).handle();
        Ok(Assets {
            background,
            panel,
            button_icons,
            // Atlas cells for SbUpNormal, SbDownNormal and DragBar.
            scroll_up: cell(40, 60, 20, 40),
            scroll_down: cell(100, 120, 20, 40),
            scroll_thumb: cell(80, 100, 40, 60),
            fonts: fonts(db)?,
        })
    }
}

/// Scenario Intro / Briefing dialog state on the graphics thread.
pub struct ScenarioIntroDialog {
    assets: Assets,
    snapshot: Snapshot,
    page: Page,
    hovered: Option<usize>,
    scroll_offset: usize,
    fonts: toolkit_text::FontCache,
}

#[cfg(test)]
pub(crate) fn button_rect(index: usize, size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(BUTTONS[index].rect, size)
}

impl ScenarioIntroDialog {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`] plus any dynamic backdrop).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        let mut images = self.assets.preload_images();
        if let Some(bg) = &self.snapshot.backdrop {
            images.push(bg.handle.clone());
        }
        images
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        ScenarioIntroDialog {
            assets,
            snapshot,
            page: Page::Briefing,
            hovered: None,
            scroll_offset: 0,
            fonts: Default::default(),
        }
    }

    /// Replaces the snapshot when form 19 (re)opens.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.page = Page::Briefing;
        self.hovered = None;
        self.scroll_offset = 0;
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
                    if self.page != p {
                        self.scroll_offset = 0;
                    }
                    self.page = p;
                } else if index == 4 {
                    // Movie / briefing audio returns to briefing page after triggering.
                    if self.page != Page::Briefing {
                        self.scroll_offset = 0;
                    }
                    self.page = Page::Briefing;
                }
                self.hovered = None;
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
            Message::ScrollSet(offset) => {
                self.scroll_offset = offset;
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
        let fonts = &self.assets.fonts;
        let designed_height = fonts.designed_height(FORM_SCENARIO_INTRO);
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let title_font =
            self.fonts.control(fonts.of(FORM_SCENARIO_INTRO, CTL_TITLE), tr, 0.0, size.height, designed_height);
        if let (false, Some(font)) = (title_str.is_empty(), title_font) {
            let title = font.text(toolkit_text::centered_label(&font, title_str, tr), Color::WHITE);
            layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));
        }

        // Scrollable briefing / history / hints body (`si_text_label`, control 7: `tahoma_16_bold` scaled to the
        // window as a multi-line label, white, transparent).
        // The original label reserves a scrollbar strip using inclusive bounds.
        // - `s.left = r.right - 20 + 1` (`s.width() = 19`), `t.left = r.left + 1`, `t.right = (r.right - 1) - 19 - 1`,
        //   so `wrap_w = (br.width - 1.0) - 22.0` (scrollbar strip reserved even when lines fit).
        // - `visible_lines = floor((br.height - 1.0) / line_height).max(1)` (toolkit never draws partial bottom lines).
        // - When `lines.len() > visible_lines`, a toolkit `UIScrollBar` is rendered on the right strip.
        let body_str = self.active_body();
        let br = theme::scale_frac_rect(RECT_TEXT, size);
        let body_font =
            self.fonts.control(fonts.of(FORM_SCENARIO_INTRO, CTL_BODY), br, 0.0, size.height, designed_height);
        if let (false, Some(font)) = (body_str.is_empty(), body_font) {
            let line_h = font.line_height().max(1) as f32;
            let wrap_w = (br.width - 1.0 - 22.0).max(1.0);
            let lines = font.wrap(body_str, wrap_w);
            let visible_lines = ((br.height - 1.0) / line_h).floor().max(1.0) as usize;
            let max_scroll = lines.len().saturating_sub(visible_lines);
            let start = self.scroll_offset.min(max_scroll);
            let end = (start + visible_lines).min(lines.len());
            let mut glyphs = Vec::new();
            for (i, line) in lines[start..end].iter().enumerate() {
                let baseline = 1.0 + i as f32 * line_h + font.ascent() as f32;
                font.place(line, 1.0, baseline, &mut glyphs);
            }
            let text_w = if max_scroll > 0 { (br.width - SCROLL_BAR_WIDTH).max(1.0) } else { br.width };
            let body_text = font.text(glyphs, Color::WHITE).width(Length::Fill).height(Length::Fill);
            layers.push(theme::place(body_text, br.x, br.y, Length::Fixed(text_w), Length::Fixed(br.height)));

            if max_scroll > 0 {
                // Wheel capture across the whole text area + toolkit UIScrollBar on the right strip.
                layers.push(theme::place(
                    Element::new(TextWheelArea { scroll_offset: start, max_scroll, line_height: line_h }),
                    br.x,
                    br.y,
                    Length::Fixed(text_w),
                    Length::Fixed(br.height),
                ));
                let sb_x = br.x + br.width - SCROLL_BAR_WIDTH;
                layers.push(theme::place(
                    Element::new(ToolkitScrollbar {
                        up_icon: self.assets.scroll_up.clone(),
                        down_icon: self.assets.scroll_down.clone(),
                        thumb_icon: self.assets.scroll_thumb.clone(),
                        total_rows: lines.len(),
                        visible_rows: visible_lines,
                        scroll_offset: start,
                        row_height: line_h,
                    }),
                    sb_x,
                    br.y,
                    Length::Fixed(SCROLL_BAR_TRACK_WIDTH),
                    Length::Fixed(br.height),
                ));
            }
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

        // Keep the button slots stable as the page and help panel change their layer counts.
        // Otherwise a hover can move a mouse area to another cache slot and lose its exit.
        let content = Stack::with_children(layers).width(Length::Fill).height(Length::Fill);
        let mut layers: Vec<Element<'_, Message, R>> = vec![content.into()];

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

/// Width reserved for the scrollbar in the original label layout.
const SCROLL_BAR_WIDTH: f32 = 20.0;
/// Toolkit `UIScrollBar` inclusive track fill width (`left..=right` -> 21 px for a 20 px control).
const SCROLL_BAR_TRACK_WIDTH: f32 = 21.0;
const SCROLL_BUTTON_SIZE: f32 = 20.0;
const SCROLL_TRACK_BG: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.5);

fn wheel_delta_rows(delta: mouse::ScrollDelta, row_height: f32) -> isize {
    match delta {
        mouse::ScrollDelta::Lines { y, .. } => {
            if y > 0.0 {
                -(y.ceil() as isize).max(1)
            } else if y < 0.0 {
                ((-y).ceil() as isize).max(1)
            } else {
                0
            }
        }
        mouse::ScrollDelta::Pixels { y, .. } => {
            let rows = (-y / row_height.max(1.0)).round() as isize;
            if rows == 0 && y.abs() > 0.0 {
                if y > 0.0 {
                    -1
                } else {
                    1
                }
            } else {
                rows
            }
        }
    }
}

/// Transparent mouse-wheel capture overlay over the multi-line text body.
struct TextWheelArea {
    scroll_offset: usize,
    max_scroll: usize,
    line_height: f32,
}

impl<R: UiRenderer> Widget<Message, iced_core::Theme, R> for TextWheelArea {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Mouse(mouse::Event::WheelScrolled { delta }) = event {
            if cursor.is_over(layout.bounds()) {
                let d = wheel_delta_rows(*delta, self.line_height);
                if d != 0 {
                    let next = (self.scroll_offset as isize + d).clamp(0, self.max_scroll as isize) as usize;
                    if next != self.scroll_offset {
                        shell.publish(Message::ScrollSet(next));
                    }
                    shell.capture_event();
                }
            }
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

#[derive(Default)]
struct ScrollbarState {
    dragging: bool,
    drag_offset: f32,
}

/// Interactive vertical toolkit `UIScrollBar` for overflowing multi-line briefing/history/hints text.
struct ToolkitScrollbar {
    up_icon: core_image::Handle,
    down_icon: core_image::Handle,
    thumb_icon: core_image::Handle,
    total_rows: usize,
    visible_rows: usize,
    scroll_offset: usize,
    row_height: f32,
}

impl ToolkitScrollbar {
    fn max_scroll(&self) -> usize {
        self.total_rows.saturating_sub(self.visible_rows)
    }

    fn page_step(&self) -> usize {
        self.visible_rows.saturating_sub(1).max(1)
    }

    fn thumb_metrics(&self, bounds_h: f32) -> (f32, f32, f32, f32) {
        let btn_h = SCROLL_BUTTON_SIZE.min(bounds_h * 0.5);
        let track_h = (bounds_h - 2.0 * btn_h).max(0.0);
        let thumb_h = SCROLL_BUTTON_SIZE.min(track_h);
        let travel = (track_h - thumb_h).max(0.0);
        let max_s = self.max_scroll();
        let thumb_y = if max_s == 0 || travel <= 0.0 {
            0.0
        } else {
            (self.scroll_offset.min(max_s) as f32 / max_s as f32) * travel
        };
        (btn_h, track_h, thumb_h, thumb_y)
    }
}

impl<R: UiRenderer> Widget<Message, iced_core::Theme, R> for ToolkitScrollbar {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<ScrollbarState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ScrollbarState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SCROLL_BAR_TRACK_WIDTH), Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fixed(SCROLL_BAR_TRACK_WIDTH), Length::Fill, Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<ScrollbarState>();
        let bounds = layout.bounds();
        let (btn_h, track_h, thumb_h, thumb_y) = self.thumb_metrics(bounds.height);
        let max_s = self.max_scroll();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    if pos.y < btn_h {
                        let next = self.scroll_offset.saturating_sub(1);
                        if next != self.scroll_offset {
                            shell.publish(Message::ScrollSet(next));
                        }
                    } else if pos.y >= bounds.height - btn_h {
                        let next = (self.scroll_offset + 1).min(max_s);
                        if next != self.scroll_offset {
                            shell.publish(Message::ScrollSet(next));
                        }
                    } else {
                        let rel_y = pos.y - btn_h;
                        if rel_y >= thumb_y && rel_y < thumb_y + thumb_h {
                            state.dragging = true;
                            state.drag_offset = rel_y - thumb_y;
                        } else {
                            let step = self.page_step();
                            let next = if rel_y < thumb_y {
                                self.scroll_offset.saturating_sub(step)
                            } else {
                                (self.scroll_offset + step).min(max_s)
                            };
                            if next != self.scroll_offset {
                                shell.publish(Message::ScrollSet(next));
                            }
                        }
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging => {
                if let Some(pos) = cursor.position() {
                    let travel = (track_h - thumb_h).max(0.0);
                    let next = if travel <= 0.0 || max_s == 0 {
                        0
                    } else {
                        let rel = ((pos.y - bounds.y) - btn_h - state.drag_offset).clamp(0.0, travel);
                        ((rel / travel) * max_s as f32).round() as usize
                    };
                    if next != self.scroll_offset {
                        shell.publish(Message::ScrollSet(next));
                    }
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let d = wheel_delta_rows(*delta, self.row_height);
                if d != 0 {
                    let next = (self.scroll_offset as isize + d).clamp(0, max_s as isize) as usize;
                    if next != self.scroll_offset {
                        shell.publish(Message::ScrollSet(next));
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &R,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<ScrollbarState>();
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let (btn_h, track_h, thumb_h, thumb_y) = self.thumb_metrics(bounds.height);
        let icon_w = SCROLL_BAR_WIDTH.min(bounds.width);

        if track_h > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle { x: bounds.x, y: bounds.y + btn_h, width: bounds.width, height: track_h },
                    ..renderer::Quad::default()
                },
                Background::Color(SCROLL_TRACK_BG),
            );
        }

        let up_rect = Rectangle { x: bounds.x, y: bounds.y, width: icon_w, height: btn_h };
        renderer.draw_image(core_image::Image::new(self.up_icon.clone()), up_rect, clip);

        let down_rect = Rectangle { x: bounds.x, y: bounds.y + bounds.height - btn_h, width: icon_w, height: btn_h };
        renderer.draw_image(core_image::Image::new(self.down_icon.clone()), down_rect, clip);

        if thumb_h > 0.0 {
            let thumb_rect =
                Rectangle { x: bounds.x, y: bounds.y + btn_h + thumb_y.round(), width: icon_w, height: thumb_h };
            renderer.draw_image(core_image::Image::new(self.thumb_icon.clone()), thumb_rect, clip);
        }
    }
}

#[cfg(test)]
#[path = "scenario_intro_tests.rs"]
mod tests;
