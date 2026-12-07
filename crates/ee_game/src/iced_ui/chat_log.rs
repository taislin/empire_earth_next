//! The in-game chat log / previous messages dialog (form 29, `chat_log_form`) in iced: the ornate silver panel
//! (`EEGenericBack`), title label, scrollable message log (formatted identically to `screens::chat::open_log`, or a
//! centered empty-state message), and Close button (`EE_SCREENS_CL_CLOSE`).

use ee_iced::{Element, FlatButton, PanelSkin, SkinnedPanel, UiRenderer};
use iced_core::{Border, Color, Length, Rectangle, Size};
use iced_widget::{column, container, scrollable, text, Stack};

use super::theme::{self, DESIGN};
use crate::screens::chat::{
    ChatHost, EE_SCREENS_CL_CLOSE, EE_SCREENS_GAME_CL_COUNT, EE_SCREENS_TEXT_CL_NAME, EE_SCREENS_TEXT_CL_PLAYER,
    EE_SCREENS_TEXT_CL_TEXT,
};

/// Panel rectangle (`dbuiback.csv` `chat_log_bg`: fractional `[left, top, right, bottom]`).
const PANEL_RECT: [f32; 4] = [0.10012516, 0.08347245, 0.9011264, 0.6761269];
/// Title label rectangle (`dbuicontrols.csv` control 0 `chat_log_text_label`).
const TITLE_RECT: [f32; 4] = [0.1001, 0.0918, 0.9011, 0.1252];
/// Message box rectangle (`dbuicontrols.csv` control 1 `chat_log_text_box`).
const LOG_BOX_RECT: [f32; 4] = [0.1377, 0.1369, 0.8636, 0.6010];
/// Close button rectangle (`dbuicontrols.csv` control 2 `chat_log_close_button`).
pub(crate) const CLOSE_BUTTON_RECT: [f32; 4] = [0.3442, 0.6177, 0.6571, 0.6511];

/// String IDs (`dbuicontrols.csv` & `screens::chat`).
const IDS_TITLE: u32 = 7133;
const IDS_CLOSE: u32 = 31706;
const IDS_NO_CHAT_MESSAGES: u32 = 31707;

/// Messages produced by the chat log dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Close button pressed (dispatches `EE_SCREENS_CL_CLOSE`).
    Close,
}

/// Snapshot of localized strings and formatted chat lines read when form 29 opens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    pub title: String,
    pub close_label: String,
    pub empty_message: String,
    pub lines: Vec<String>,
}

impl Texts {
    /// Reads localized strings and current chat log entries from `host` (`ChatHost`) on the UI thread.
    pub fn read(host: &mut impl ChatHost) -> Texts {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(IDS_TITLE);
        let close_label = string(IDS_CLOSE);
        let empty_message = string(IDS_NO_CHAT_MESSAGES);

        let count = host.call(EE_SCREENS_GAME_CL_COUNT, 0, 0, 0);
        let player = if count > 0 { host.text(EE_SCREENS_TEXT_CL_PLAYER, 0) } else { Vec::new() };
        let mut lines = Vec::with_capacity(count as usize);
        for i in 0..count {
            let name = host.text(EE_SCREENS_TEXT_CL_NAME, i);
            let body = host.text(EE_SCREENS_TEXT_CL_TEXT, i);
            let body_str = String::from_utf8_lossy(&body);
            let formatted = if name.is_empty() {
                format!("  - {body_str}")
            } else if name == player {
                format!("  <{}> {body_str}", String::from_utf8_lossy(&name))
            } else {
                format!("  [{}] {body_str}", String::from_utf8_lossy(&name))
            };
            lines.push(formatted);
        }

        Texts { title, close_label, empty_message, lines }
    }
}

/// Graphics assets for the chat log dialog (`EEGenericBack.png`).
#[derive(Clone)]
pub struct Assets {
    panel: PanelSkin,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { panel: theme::synthetic_panel_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let panel = theme::load_panel_skin()?;
        Ok(Assets { panel })
    }
}

/// Chat log dialog state on the graphics thread.
pub struct ChatLogDialog {
    assets: Assets,
    texts: Texts,
}

pub(crate) fn close_button_rect(size: Size) -> Rectangle {
    theme::scale_frac_rect(CLOSE_BUTTON_RECT, size)
}

impl ChatLogDialog {
    pub fn new(assets: Assets, texts: Texts) -> ChatLogDialog {
        ChatLogDialog { assets, texts }
    }

    /// Refreshes title, labels and log lines when form 29 (re)opens.
    pub fn set_texts(&mut self, texts: Texts) {
        self.texts = texts;
    }

    /// Processes a widget message; returns `Some(EE_SCREENS_CL_CLOSE)` when Close is clicked.
    pub fn update(&mut self, message: Message) -> Option<u32> {
        match message {
            Message::Close => Some(EE_SCREENS_CL_CLOSE),
        }
    }

    /// Lays out form 29 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Ornate silver panel (`chat_log_bg`, opacity 0.75)
        let pr = theme::scale_frac_rect(PANEL_RECT, size);
        let panel = SkinnedPanel::new(self.assets.panel.clone(), 0.75, true, sx, sy);
        layers.push(theme::place(panel, pr.x, pr.y, Length::Fixed(pr.width), Length::Fixed(pr.height)));

        // Title label (`chat_log_text_label`, control 0)
        let tr = theme::scale_frac_rect(TITLE_RECT, size);
        let title = container(
            text(self.texts.title.clone())
                .size(18.0 * sy)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(Color::WHITE),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill);
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Scrollable message box (`chat_log_text_box`, control 1)
        let lr = theme::scale_frac_rect(LOG_BOX_RECT, size);
        let log_content: Element<'_, Message, R> = if self.texts.lines.is_empty() {
            container(
                text(self.texts.empty_message.clone())
                    .size(14.0 * sy)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::WHITE),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            let rows: Vec<Element<'_, Message, R>> = self
                .texts
                .lines
                .iter()
                .map(|line| {
                    text(line.clone())
                        .size(13.0 * sy)
                        .font(theme::sans(iced_core::font::Weight::Normal))
                        .color(Color::WHITE)
                        .into()
                })
                .collect();
            scrollable(column(rows).spacing(3.0 * sy).padding([6.0 * sy, 8.0 * sx]))
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };
        let log_box = container(log_content).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
            background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.4).into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });
        layers.push(theme::place(log_box, lr.x, lr.y, Length::Fixed(lr.width), Length::Fixed(lr.height)));

        // Close button (`chat_log_close_button`, control 2)
        let cr = close_button_rect(size);
        let mut close_skin = theme::flat_button_skin(0.5, 14.0 * sy);
        close_skin.font = theme::sans(iced_core::font::Weight::Bold);
        let close_btn = FlatButton::new(close_skin, "close", self.texts.close_label.clone()).on_press(Message::Close);
        layers.push(theme::place(close_btn, cr.x, cr.y, Length::Fixed(cr.width), Length::Fixed(cr.height)));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "chat_log_tests.rs"]
mod tests;
