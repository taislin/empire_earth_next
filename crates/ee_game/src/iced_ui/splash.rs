//! The Splash / Loading Screen (form 23, `splash_screen`) in iced: the tiled `bkg_splash` background, optional
//! registered-to and copyright lines, main loading progress bar (`ss_load_status`) and status label
//! (`ss_load_label`), and optional multiplayer player loading panel (up to 16 player names and progress bars).

use ee_iced::{Element, ProbeWrap, UiRenderer};
use iced_core::layout::{self, Layout};
use iced_core::renderer as core_renderer;
use iced_core::widget::{Tree, Widget};
use iced_core::{mouse, Background, Border, Color, Length, Rectangle, Size};
use iced_widget::{container, image, text, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{Align, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};

/// Form ID (`dbuiforms.csv`, `splash_screen`).
pub const FORM_SPLASH: u32 = 23;
/// Toolkit control IDs (`dbuicontrols.csv`).
pub const CTL_REGISTERED_TO: u32 = 0;
pub const CTL_COPYRIGHT: u32 = 1;
pub const CTL_LOAD_STATUS: u32 = 2;
pub const CTL_LOAD_LABEL: u32 = 3;
pub const CTL_PLAYER_NAME_BASE: u32 = 4;
pub const CTL_PLAYER_BAR_BASE: u32 = 20;
pub const MAX_PLAYERS: usize = 16;
/// The status bars' range (`dbuicontrols` `mEndRange`: 0..100 for the load bar and every player's).
pub const BAR_RANGE: i32 = 100;

/// Whether control `control` is shown before its open shows it (`dbuicontrols` `mIsVisible`: the load bar and its
/// label; the registration lines, the names, the players' bars and the boot buttons hidden).
pub fn shown_by_default(control: u32) -> bool {
    matches!(control, CTL_LOAD_STATUS | CTL_LOAD_LABEL)
}

/// Fractional rectangles from `dbuiback.csv` and `dbuicontrols.csv`.
const RECT_REGISTERED_TO: [f32; 4] = [0.01953125, 0.026041666, 0.65, 0.065104164];
const RECT_COPYRIGHT: [f32; 4] = [0.01953125, 0.06640625, 0.65, 0.106770836];
pub(crate) const RECT_LOAD_STATUS: [f32; 4] = [0.20117188, 0.91796875, 0.7890625, 0.94401044];
pub(crate) const RECT_LOAD_LABEL: [f32; 4] = [0.39453125, 0.9427083, 0.58984375, 0.9791667];
const MP_PANEL_LEFT: f32 = 0.7285156;
const MP_PANEL_RIGHT: f32 = 0.99902344;
const MP_NAME_LEFT: f32 = 0.7324219;
const MP_NAME_RIGHT: f32 = 0.87890625;
const MP_BAR_LEFT: f32 = 0.88378906;
const MP_BAR_RIGHT: f32 = 0.99609375;
const MP_ROW_TOP_0: f32 = 0.0026041667;
const MP_ROW_STEP: f32 = 0.026041666;
const MP_BAR_TOP_OFFSET: f32 = 0.00390625;
const MP_BAR_HEIGHT: f32 = 0.01953125;
/// `EEUIESSEOpen`: the rows' backdrop (`ss_multiplayer_connections`, dbuiback 132: opacity 0.5) ends 3 pixels under
/// the last row's name label.
const MP_PANEL_BELOW_LAST: f32 = 3.0;
const MP_PANEL_COLOR: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.5);

/// Colours (`dbuicontrols.csv`).
const LOAD_BAR_COLOR: Color = Color::from_rgb8(150, 0, 0);
const LOAD_LABEL_COLOR: Color = Color::from_rgb8(130, 20, 0);
const NAME_COLOR: Color = Color::WHITE;
/// The status bars' 3D borders (measured from the toolkit's frame at 1024 x 768): the load bar's 3 pixels, the
/// players' 1.
const LOAD_BAR_BORDER: f32 = 3.0;
const PLAYER_BAR_BORDER: f32 = 1.0;
/// The load bar's empty part.
const LOAD_BAR_EMPTY: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.6);

/// Read-only host surface for building a [`Snapshot`] of form 23 on the UI thread (testable with a mock host).
pub trait SplashUiHost {
    fn label_text(&mut self, control: u32) -> String;
    fn is_visible(&mut self, control: u32) -> bool;
    fn status_bar(&mut self, control: u32) -> (i32, i32);
    /// A status bar's colour (`SetStatusBarColor`: the player's colour, white for an observer).
    fn bar_color(&mut self, control: u32) -> [u8; 3];
}

/// All the visible rows and the load bar come from the same screen model under one mailbox lock.
impl SplashUiHost for super::nav::Model {
    fn label_text(&mut self, control: u32) -> String {
        String::from_utf8_lossy(&self.label(control)).into_owned()
    }

    fn is_visible(&mut self, control: u32) -> bool {
        self.shown(control).unwrap_or_else(|| shown_by_default(control))
    }

    fn status_bar(&mut self, control: u32) -> (i32, i32) {
        // UIStatusBar::SetCurrentRangeValue clamps the reported value as well as the fill.
        (self.bar(control).value.clamp(0, BAR_RANGE), BAR_RANGE)
    }

    fn bar_color(&mut self, control: u32) -> [u8; 3] {
        self.bar(control).colour.unwrap_or_default()
    }
}

/// One multiplayer loading row (player name, the bar's colour and loading progress).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerProgress {
    pub name: String,
    pub color: [u8; 3],
    pub current: i32,
    pub max: i32,
}

impl PlayerProgress {
    /// Clamped progress ratio in `0.0..=1.0`.
    pub fn fraction(&self) -> f32 {
        progress_fraction(self.current, self.max)
    }
}

/// Clamped progress ratio in `0.0..=1.0`.
pub fn progress_fraction(current: i32, max: i32) -> f32 {
    if max <= 0 {
        0.0
    } else {
        (current as f32 / max as f32).clamp(0.0, 1.0)
    }
}

/// Messages produced by the Splash screen (display-only; no interactive controls).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {}

/// Snapshot of form 23's loading progress, status label, and multiplayer rows (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub registered_to: String,
    pub copyright: String,
    pub load_current: i32,
    pub load_max: i32,
    pub load_label: String,
    pub players: Vec<PlayerProgress>,
}

impl Snapshot {
    /// Reads loading bar, status label, registration lines, and visible multiplayer rows from `host`.
    pub fn read(host: &mut impl SplashUiHost) -> Snapshot {
        let registered_to =
            if host.is_visible(CTL_REGISTERED_TO) { host.label_text(CTL_REGISTERED_TO) } else { String::new() };
        let copyright = if host.is_visible(CTL_COPYRIGHT) { host.label_text(CTL_COPYRIGHT) } else { String::new() };
        let (load_current, load_max) = host.status_bar(CTL_LOAD_STATUS);
        let load_label = host.label_text(CTL_LOAD_LABEL);

        let mut players = Vec::new();
        for i in 0..MAX_PLAYERS {
            let name_ctl = CTL_PLAYER_NAME_BASE + i as u32;
            let bar_ctl = CTL_PLAYER_BAR_BASE + i as u32;
            if host.is_visible(name_ctl) {
                let name = host.label_text(name_ctl);
                let (current, max) = host.status_bar(bar_ctl);
                let color = host.bar_color(bar_ctl);
                players.push(PlayerProgress { name, color, current, max });
            }
        }

        Snapshot { registered_to, copyright, load_current, load_max, load_label, players }
    }

    /// Main loading bar fraction in `0.0..=1.0`.
    pub fn load_fraction(&self) -> f32 {
        progress_fraction(self.load_current, self.load_max)
    }
}

/// The fixture's line for a loading screen's state (TEST ONLY: its identity in the parity gate): `splash load
/// <current>/<max> players <n> rows <name>:<current>/<max>,...` (a name's spaces as `_`; rows `-` when none).
pub fn fixture_line(s: &Snapshot) -> String {
    let rows: Vec<String> = s
        .players
        .iter()
        .map(|p| format!("{}:{}/{}", p.name.trim().replace(char::is_whitespace, "_"), p.current, p.max))
        .collect();
    format!(
        "splash load {}/{} players {} rows {}
",
        s.load_current,
        s.load_max,
        s.players.len(),
        if rows.is_empty() { "-".to_owned() } else { rows.join(",") }
    )
}

/// Graphics assets for the Splash screen (`bkg_splash` 4 x 3 tiles) and its text controls' fonts.
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    /// The labels' fonts (their `dbuicontrols` records).
    fonts: ScreenFonts,
}

/// The fonts of the load label and the players' names, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    let labels: Vec<u32> =
        std::iter::once(CTL_LOAD_LABEL).chain((0..MAX_PLAYERS as u32).map(|i| CTL_PLAYER_NAME_BASE + i)).collect();
    db.screen_fonts(&[(FORM_SPLASH, &labels)])
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { background: theme::synthetic_background(40), fonts: fonts(&UiDb::repo()).expect("form 23's fonts") }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_splash", 4, 3)?;
        Ok(Assets { background, fonts: fonts(db)? })
    }
}

/// Splash / Loading screen state on the graphics thread.
pub struct SplashScreen {
    assets: Assets,
    snapshot: Snapshot,
    /// The toolkit's fonts for the labels (`toolkit_text`).
    fonts: FontCache,
}

#[cfg(test)]
pub(crate) fn load_status_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_LOAD_STATUS, size)
}

#[cfg(test)]
pub(crate) fn load_label_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_LOAD_LABEL, size)
}

impl SplashScreen {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        SplashScreen { assets, snapshot, fonts: FontCache::default() }
    }

    /// The scale the screen is drawn at (the frame's physical pixels per logical one).
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    /// Updates loading progress and status text on each refresh.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Display-only screen; no messages are produced.
    pub fn update(&mut self, message: Message) {
        match message {}
    }

    /// Lays out form 23 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    /// Probed widgets in toolkit control order: load_progress (2), load_label (3).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sy = size.height / DESIGN.height;
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Tiled full-screen splash background (`bkg_splash`)
        layers.push(
            image(self.assets.background.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(iced_core::ContentFit::Fill)
                .into(),
        );

        // Optional registered-to / copyright lines (controls 0 & 1)
        if !self.snapshot.registered_to.is_empty() {
            let rr = theme::scale_frac_rect(RECT_REGISTERED_TO, size);
            let reg = text(self.snapshot.registered_to.clone())
                .size(16.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(Color::BLACK);
            layers.push(theme::place(reg, rr.x, rr.y, Length::Fixed(rr.width), Length::Fixed(rr.height)));
        }
        if !self.snapshot.copyright.is_empty() {
            let cr = theme::scale_frac_rect(RECT_COPYRIGHT, size);
            let copy = text(self.snapshot.copyright.clone())
                .size(16.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(Color::BLACK);
            layers.push(theme::place(copy, cr.x, cr.y, Length::Fixed(cr.width), Length::Fixed(cr.height)));
        }

        let fonts = &self.assets.fonts;
        let tk = TextLayout {
            fonts: &self.fonts,
            window_height: size.height,
            designed_height: fonts.designed_height(FORM_SPLASH),
        };

        // Main loading progress bar (`ss_load_status`, control 2)
        let br = theme::scale_frac_rect(RECT_LOAD_STATUS, size);
        let bar = StatusBar {
            border: LOAD_BAR_BORDER,
            color: LOAD_BAR_COLOR,
            empty: Some(LOAD_BAR_EMPTY),
            fraction: self.snapshot.load_fraction(),
        };
        layers.push(theme::place(
            ProbeWrap::new("load_progress", "", Element::<'_, Message, R>::new(bar)),
            br.x,
            br.y,
            Length::Fixed(br.width),
            Length::Fixed(br.height),
        ));

        // Main loading status label (`ss_load_label`, control 3: centred)
        let lr = theme::scale_frac_rect(RECT_LOAD_LABEL, size);
        let label = tk.label(
            &self.snapshot.load_label,
            lr,
            fonts.of(FORM_SPLASH, CTL_LOAD_LABEL),
            0.0,
            Align::Center,
            false,
            LOAD_LABEL_COLOR,
        );
        layers.push(theme::place(
            ProbeWrap::new("load_label", self.snapshot.load_label.clone(), placed::<R>(label)),
            lr.x,
            lr.y,
            Length::Fixed(lr.width),
            Length::Fixed(lr.height),
        ));

        // Optional multiplayer player loading panel (`ss_multiplayer_connections`): a backdrop from the top of the
        // screen to 3 pixels under the last row's name, a name and a bar in the player's colour per row
        if !self.snapshot.players.is_empty() {
            let count = self.snapshot.players.len().min(MAX_PLAYERS);
            let last_name_bottom = ((MP_ROW_TOP_0 + count as f32 * MP_ROW_STEP) * size.height).round();
            let pr = theme::scale_frac_rect([MP_PANEL_LEFT, 0.0, MP_PANEL_RIGHT, 0.0], size);
            let backdrop = container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style { background: Some(MP_PANEL_COLOR.into()), ..Default::default() });
            layers.push(theme::place(
                backdrop,
                pr.x,
                0.0,
                Length::Fixed(pr.width),
                Length::Fixed(last_name_bottom + MP_PANEL_BELOW_LAST),
            ));

            for (i, player) in self.snapshot.players.iter().take(MAX_PLAYERS).enumerate() {
                let row_top = MP_ROW_TOP_0 + i as f32 * MP_ROW_STEP;
                let nr = theme::scale_frac_rect([MP_NAME_LEFT, row_top, MP_NAME_RIGHT, row_top + MP_ROW_STEP], size);
                let name = tk.label(
                    &player.name,
                    nr,
                    fonts.of(FORM_SPLASH, CTL_PLAYER_NAME_BASE + i as u32),
                    0.0,
                    Align::Left,
                    false,
                    NAME_COLOR,
                );
                layers.push(theme::place(
                    placed::<R>(name),
                    nr.x,
                    nr.y,
                    Length::Fixed(nr.width),
                    Length::Fixed(nr.height),
                ));

                let bar_top = row_top + MP_BAR_TOP_OFFSET;
                let pbr = theme::scale_frac_rect([MP_BAR_LEFT, bar_top, MP_BAR_RIGHT, bar_top + MP_BAR_HEIGHT], size);
                let [r, g, b] = player.color;
                let pbar = StatusBar {
                    border: PLAYER_BAR_BORDER,
                    color: Color::from_rgb8(r, g, b),
                    empty: None,
                    fraction: player.fraction(),
                };
                layers.push(theme::place(
                    Element::<'_, Message, R>::new(pbar),
                    pbr.x,
                    pbr.y,
                    Length::Fixed(pbr.width),
                    Length::Fixed(pbr.height),
                ));
            }
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

/// A placed toolkit text, or nothing (an empty text).
fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
    }
}

/// The toolkit's `UIStatusBar`: its control's sunken 3D border, `border` pixels wide with mitred corners (the top
/// and left rows dark, the bottom and right light; the bottom-left corner's diagonal dark, the top-right's light),
/// and the bar filled from the left inside it (`empty` under the rest, when given).
struct StatusBar {
    border: f32,
    color: Color,
    empty: Option<Color>,
    fraction: f32,
}

impl<M, R: UiRenderer> Widget<M, iced_core::Theme, R> for StatusBar {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &core_renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        let (x0, y0, w, h) = (b.x.round(), b.y.round(), b.width.round(), b.height.round());
        let t = self.border.round().max(1.0);
        if w <= 2.0 * t || h <= 2.0 * t {
            return;
        }
        let mut quad = |x: f32, y: f32, qw: f32, qh: f32, color: Color| {
            if qw > 0.0 && qh > 0.0 {
                renderer.fill_quad(
                    core_renderer::Quad {
                        bounds: Rectangle { x: x0 + x, y: y0 + y, width: qw, height: qh },
                        border: Border::default(),
                        ..core_renderer::Quad::default()
                    },
                    Background::Color(color),
                );
            }
        };
        let inner = (w - 2.0 * t, h - 2.0 * t);
        if let Some(empty) = self.empty {
            quad(t, t, inner.0, inner.1, empty);
        }
        quad(t, t, (inner.0 * self.fraction.clamp(0.0, 1.0)).round(), inner.1, self.color);
        let (dark, light) = (theme::BEVEL_DARK, theme::BEVEL_LIGHT);
        let mut k = 0.0;
        while k < t {
            // the top row k: dark to the top-right diagonal; the bottom row k: dark to the bottom-left one
            quad(0.0, k, w - 1.0 - k, 1.0, dark);
            quad(w - 1.0 - k, k, 1.0 + k, 1.0, light);
            quad(0.0, h - 1.0 - k, k + 1.0, 1.0, dark);
            quad(k + 1.0, h - 1.0 - k, w - k - 1.0, 1.0, light);
            // the side columns between the top and bottom rows
            quad(k, t, 1.0, h - 2.0 * t, dark);
            quad(w - 1.0 - k, t, 1.0, h - 2.0 * t, light);
            k += 1.0;
        }
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<StatusBar> for Element<'a, M, R> {
    fn from(bar: StatusBar) -> Self {
        Element::new(bar)
    }
}

#[cfg(test)]
#[path = "splash_tests.rs"]
mod tests;
