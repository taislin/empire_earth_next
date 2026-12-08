//! The Splash / Loading Screen (form 23, `splash_screen`) in iced: the tiled `bkg_splash` background, optional
//! registered-to and copyright lines, main loading progress bar (`ss_load_status`) and status label
//! (`ss_load_label`), and optional multiplayer player loading panel (up to 16 player names and progress bars).

use ee_iced::{Element, PanelSkin, ProbeWrap, SkinnedPanel, UiRenderer};
use iced_core::{alignment, Border, Color, Length, Size};
use iced_widget::{container, image, text, Space, Stack};

use super::theme::{self, DESIGN};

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

/// Colours (`dbuicontrols.csv`).
const LOAD_BAR_COLOR: Color = Color::from_rgb8(150, 0, 0);
const LOAD_LABEL_COLOR: Color = Color::from_rgb8(130, 20, 0);

/// Read-only host surface for building a [`Snapshot`] of form 23 on the UI thread (testable with a mock host).
pub trait SplashUiHost {
    fn label_text(&mut self, control: u32) -> String;
    fn is_visible(&mut self, control: u32) -> bool;
    fn status_bar(&mut self, control: u32) -> (i32, i32);
}

/// One multiplayer loading row (player name and loading progress).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerProgress {
    pub name: String,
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
                players.push(PlayerProgress { name, current, max });
            }
        }

        Snapshot { registered_to, copyright, load_current, load_max, load_label, players }
    }

    /// Main loading bar fraction in `0.0..=1.0`.
    pub fn load_fraction(&self) -> f32 {
        progress_fraction(self.load_current, self.load_max)
    }
}

/// Graphics assets for the Splash screen (`bkg_splash` 4 x 3 tiles and `EEGenericBack` panel skin).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { background: theme::synthetic_background(40), panel: theme::synthetic_panel_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_splash", 4, 3)?;
        let panel = theme::load_panel_skin()?;
        Ok(Assets { background, panel })
    }
}

/// Splash / Loading screen state on the graphics thread.
pub struct SplashScreen {
    assets: Assets,
    snapshot: Snapshot,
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
        SplashScreen { assets, snapshot }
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
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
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

        // Main loading progress bar (`ss_load_status`, control 2)
        let br = theme::scale_frac_rect(RECT_LOAD_STATUS, size);
        let fill_w = (br.width * self.snapshot.load_fraction()).round();
        let bar_inner = container(
            container(Space::new().width(Length::Fixed(fill_w)).height(Length::Fill))
                .style(|_| container::Style { background: Some(LOAD_BAR_COLOR.into()), ..Default::default() }),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.6).into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(
            ProbeWrap::new("load_progress", "", bar_inner),
            br.x,
            br.y,
            Length::Fixed(br.width),
            Length::Fixed(br.height),
        ));

        // Main loading status label (`ss_load_label`, control 3)
        let lr = theme::scale_frac_rect(RECT_LOAD_LABEL, size);
        let load_lbl = container(
            text(self.snapshot.load_label.clone())
                .size(14.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(LOAD_LABEL_COLOR),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(
            ProbeWrap::new("load_label", self.snapshot.load_label.clone(), load_lbl),
            lr.x,
            lr.y,
            Length::Fixed(lr.width),
            Length::Fixed(lr.height),
        ));

        // Optional multiplayer player loading panel (`ss_multiplayer_connections`)
        if !self.snapshot.players.is_empty() {
            let count = self.snapshot.players.len().min(MAX_PLAYERS);
            let panel_bottom = MP_ROW_TOP_0 + count as f32 * MP_ROW_STEP + 0.01;
            let pr = theme::scale_frac_rect([MP_PANEL_LEFT, 0.0, MP_PANEL_RIGHT, panel_bottom], size);
            let panel = SkinnedPanel::new(self.assets.panel.clone(), 0.65, true, sx, sy);
            layers.push(theme::place(panel, pr.x, pr.y, Length::Fixed(pr.width), Length::Fixed(pr.height)));

            for (i, player) in self.snapshot.players.iter().take(MAX_PLAYERS).enumerate() {
                let row_top = MP_ROW_TOP_0 + i as f32 * MP_ROW_STEP;
                let nr = theme::scale_frac_rect([MP_NAME_LEFT, row_top, MP_NAME_RIGHT, row_top + MP_ROW_STEP], size);
                let name_lbl = container(
                    text(player.name.clone())
                        .size(12.0 * sy)
                        .font(theme::sans(iced_core::font::Weight::Normal))
                        .color(Color::WHITE)
                        .align_x(alignment::Horizontal::Left),
                )
                .center_y(Length::Fill);
                layers.push(theme::place(name_lbl, nr.x, nr.y, Length::Fixed(nr.width), Length::Fixed(nr.height)));

                let bar_top = row_top + MP_BAR_TOP_OFFSET;
                let pbr = theme::scale_frac_rect([MP_BAR_LEFT, bar_top, MP_BAR_RIGHT, bar_top + MP_BAR_HEIGHT], size);
                let pfill = (pbr.width * player.fraction()).round();
                let pbar = container(
                    container(Space::new().width(Length::Fixed(pfill)).height(Length::Fill))
                        .style(|_| container::Style { background: Some(LOAD_BAR_COLOR.into()), ..Default::default() }),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.5).into()),
                    border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                });
                layers.push(theme::place(pbar, pbr.x, pbr.y, Length::Fixed(pbr.width), Length::Fixed(pbr.height)));
            }
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "splash_tests.rs"]
mod tests;
