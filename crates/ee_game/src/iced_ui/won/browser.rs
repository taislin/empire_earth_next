//! Shared GameBrowserCtrl for LAN Help and Internet News and Help.
use super::super::theme;
use super::super::toolkit_text::{Face, FontCache};
use super::fonts::{self as won_fonts, LobbyFontId, LobbyFonts};
use super::skin::{self, EtchedFrame3D, SunkenFrame3D, WonButton, WonCheck, WonSkinAssets};
use ee_iced::{Element, ProbeWrap, UiRenderer};
use ee_won_lobby::lanview::HelpBrowserState;
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{column, container, scrollable, text, text_input, Space};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    back: String,
    refresh: String,
    status: String,
    forward: String,
    stop: String,
    home: String,
    find: String,
    find_next: String,
    find_prev: String,
    case_sensitive: String,
}

impl Labels {
    pub(crate) fn read(get: impl Fn(&str, &str) -> String) -> Self {
        Self {
            back: get("LobbyGlobal", "Back"),
            refresh: get("LobbyGlobal", "Refresh"),
            status: get("GameBrowserCtrl", "StatusTitle"),
            forward: get("GameBrowserCtrl", "Forward"),
            stop: get("GameBrowserCtrl", "Stop"),
            home: get("GameBrowserCtrl", "Home"),
            find: get("GameBrowserCtrl", "Find"),
            find_next: get("GameBrowserCtrl", "FindNext"),
            find_prev: get("GameBrowserCtrl", "FindPrev"),
            case_sensitive: get("GameBrowserCtrl", "CaseSensitive"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Back,
    Forward,
    Stop,
    Refresh,
    Home,
    FindChanged(String),
    FindNext,
    FindPrev,
    ToggleCaseSensitive,
}

fn normal() -> Font {
    theme::sans(iced_core::font::Weight::Normal)
}

pub(crate) fn black_input_style(_theme: &iced_core::Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        icon: Color::WHITE,
        placeholder: skin::TEXT_DISABLED,
        value: Color::WHITE,
        selection: Color::BLACK,
    }
}

pub(crate) struct View<'a> {
    pub labels: &'a Labels,
    pub state: &'a HelpBrowserState,
    pub won: &'a WonSkinAssets,
    pub lobby_fonts: &'a LobbyFonts,
    pub fonts: &'a FontCache,
    pub query: &'a str,
    pub case_sensitive: bool,
    pub internet: bool,
    pub selected: Option<usize>,
    pub status: &'a str,
}

impl<'a> View<'a> {
    fn place<R: UiRenderer + 'static>(
        &self,
        rect: [f32; 4],
        size: Size,
        content: impl Into<Element<'a, Event, R>>,
    ) -> Element<'a, Event, R> {
        if self.internet {
            skin::place_in_tab_bg(rect, self.won.layout.root.tab_bg, size, content)
        } else {
            skin::place_design(rect, size, content)
        }
    }
    pub fn layers<R: UiRenderer + 'static>(self, size: Size, sx: f32, sy: f32) -> Vec<Element<'a, Event, R>> {
        let mut layers = Vec::new();
        let won = self.won;
        let t = self.labels;
        let h = self.state;
        let medium = self.lobby_fonts.get(LobbyFontId::Medium);
        let option_button = |label: String| {
            WonButton::new(won.option_button.clone(), label, medium.px(sy) as f32, sx, sy).lobby_font(
                self.fonts,
                medium,
                sy,
                f32::INFINITY,
            )
        };
        let hl = &won.layout.help;
        let lbl_px = (12.0 * sy).max(9.0);

        // Solid `BORDER_FACE` backdrop covering `bkg_fleet.jpg` (`GameBrowserCtrl.cfg`)
        layers.push(
            self.place(
                hl.backdrop,
                size,
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(|_| container::Style { background: Some(skin::BORDER_FACE.into()), ..Default::default() }),
            ),
        );

        // Black help viewer panel with 2px sunken 3D frame displaying the live text from `BrowserComponent`
        layers.push(self.place(hl.browser, size, SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) }));
        // the page's text as the lobby's browser lays it out (measured at 1024 x 768): DefaultFont, each paragraph
        // broken at the browser's width, a line every 15 pixels from 5 in and 7 down
        let default = self.lobby_fonts.get(LobbyFontId::Default);
        let wrap_width = (hl.browser[2] - hl.browser[0] - 2.0 * 2.0 - 2.0 * 5.0 - 4.0) * sx;
        let font = self.fonts.get(Face::Sans, default.px(sy), false);
        let pitch = (15.0 * sy).round();
        let mut page = column![].width(Length::Fill);
        for (index, paragraph) in h.text.split('\n').enumerate() {
            let lines = match &font {
                Some(font) if !paragraph.trim().is_empty() => font.wrap(paragraph, wrap_width),
                _ => vec![paragraph.to_owned()],
            };
            for line in lines {
                let color = if self.selected == Some(index) { skin::TEXT_ACTIVE } else { Color::WHITE };
                let label: Element<'a, Event, R> = match won_fonts::lobby_text(self.fonts, default, sy, &line, color) {
                    Some(t) => t.into(),
                    None => text(line)
                        .size(default.px(sy) as f32)
                        .font(if default.bold { theme::sans(iced_core::font::Weight::Bold) } else { normal() })
                        .color(color)
                        .into(),
                };
                page = page.push(
                    container(container(label).padding(iced_core::Padding::ZERO))
                        .width(Length::Fill)
                        .height(Length::Fixed(pitch)),
                );
            }
        }
        let body = scrollable(
            container(page)
                .padding(iced_core::Padding {
                    left: (5.0 * sx).round(),
                    top: (7.0 * sy).round(),
                    ..iced_core::Padding::ZERO
                })
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(self.place(
            [hl.browser[0] + 2.0, hl.browser[1] + 2.0, hl.browser[2] - 2.0, hl.browser[3] - 2.0],
            size,
            body,
        ));

        // Bottom navigation toolbar: Back, Forward, Stop, Refresh, Home
        let nav_buttons: [(&'static str, [f32; 4], &str, bool, Event); 5] = [
            (
                if self.internet { "won_browser_back" } else { "lan_help_back" },
                hl.btn_back,
                &t.back,
                h.can_back,
                Event::Back,
            ),
            (
                if self.internet { "won_browser_forward" } else { "lan_help_forward" },
                hl.btn_forward,
                &t.forward,
                h.can_forward,
                Event::Forward,
            ),
            (
                if self.internet { "won_browser_stop" } else { "lan_help_stop" },
                hl.btn_stop,
                &t.stop,
                h.can_stop,
                Event::Stop,
            ),
            (
                if self.internet { "won_browser_refresh" } else { "lan_help_refresh" },
                hl.btn_refresh,
                &t.refresh,
                true,
                Event::Refresh,
            ),
            (if self.internet { "won_browser_home" } else { "lan_help_home" }, hl.btn_home, &t.home, true, Event::Home),
        ];
        for (key, rect, label, enabled, msg) in nav_buttons {
            let btn: Element<'_, Event, R> = option_button(label.to_owned())
                .translucent(true)
                .disabled(!enabled)
                .on_press_maybe(enabled.then_some(msg))
                .into();
            layers.push(self.place(rect, size, ProbeWrap::new(key, label.to_owned(), btn)));
        }

        // Status label and sunken status bar
        layers.push(self.place(
            hl.status_label,
            size,
            text(t.status.clone()).size(lbl_px).font(normal()).color(Color::WHITE),
        ));
        layers.push(self.place(hl.status_box, size, SunkenFrame3D { thickness: 1.0, fill: Some(skin::BORDER_FACE) }));
        if !self.status.is_empty() {
            layers.push(
                self.place(
                    hl.status_box,
                    size,
                    container(text(self.status.to_owned()).size(lbl_px).font(normal()).color(Color::WHITE))
                        .padding([0.0, 4.0 * sx])
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_y(alignment::Vertical::Center),
                ),
            );
        }

        // Find framed group (`FindFrame` `MSEtchedFrameGroup`)
        layers.push(self.place(hl.find_frame, size, EtchedFrame3D { fill: Some(skin::BORDER_FACE) }));
        layers.push(
            self.place(
                hl.find_title,
                size,
                container(text(t.find.clone()).size(lbl_px).font(normal()).color(Color::WHITE))
                    .padding([0.0, 3.0 * sx])
                    .style(|_| container::Style { background: Some(skin::BORDER_FACE.into()), ..Default::default() }),
            ),
        );

        layers.push(self.place(hl.find_input, size, SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) }));
        let find_input = text_input("", self.query)
            .on_input(Event::FindChanged)
            .on_submit(Event::FindNext)
            .size(lbl_px)
            .font(normal())
            .padding([1.0 * sy, 4.0 * sx])
            .style(black_input_style);
        layers.push(self.place(
            [hl.find_input[0] + 2.0, hl.find_input[1] + 2.0, hl.find_input[2] - 2.0, hl.find_input[3] - 2.0],
            size,
            ProbeWrap::new(
                if self.internet { "won_browser_find_input" } else { "lan_help_find_input" },
                self.query.to_owned(),
                find_input,
            ),
        ));

        let case_chk: Element<'_, Event, R> = WonCheck::new(
            won.checkbox.clone(),
            self.case_sensitive,
            t.case_sensitive.clone(),
            (11.0 * sy).max(8.0),
            sx,
            sy,
        )
        .on_press_maybe(Some(Event::ToggleCaseSensitive))
        .into();
        layers.push(self.place(
            hl.find_case,
            size,
            ProbeWrap::new(
                if self.internet { "won_browser_case" } else { "lan_help_case" },
                t.case_sensitive.clone(),
                case_chk,
            ),
        ));

        let next_btn: Element<'_, Event, R> =
            option_button(t.find_next.clone()).translucent(true).on_press(Event::FindNext).into();
        layers.push(self.place(
            hl.btn_find_next,
            size,
            ProbeWrap::new(
                if self.internet { "won_browser_find_next" } else { "lan_help_find_next" },
                t.find_next.clone(),
                next_btn,
            ),
        ));

        let prev_btn: Element<'_, Event, R> =
            option_button(t.find_prev.clone()).translucent(true).on_press(Event::FindPrev).into();
        layers.push(self.place(
            hl.btn_find_prev,
            size,
            ProbeWrap::new(
                if self.internet { "won_browser_find_prev" } else { "lan_help_find_prev" },
                t.find_prev.clone(),
                prev_btn,
            ),
        ));
        layers
    }
}
