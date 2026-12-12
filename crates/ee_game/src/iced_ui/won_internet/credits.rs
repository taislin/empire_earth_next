//! WON's ScrollingTextComponent in the Credits dialog. The resource lines retain their colors and empty rows.
use std::time::Duration;

use super::*;

const HEIGHT: i32 = 222;
const STEP_MS: u128 = 60;

/// The first row enters from below, then the roll restarts after its last row clears the top.
/// Derive position from elapsed time so that a slow frame cannot slow the roll.
fn first_top(elapsed: Duration, text_height: i32) -> i32 {
    let cycle = HEIGHT + text_height + 1;
    HEIGHT - (elapsed.as_millis() / STEP_MS % cycle as u128) as i32
}

/// ScrollingTextComponent::Paint fades each line toward white in the top and bottom thirds.
fn line_color(color: u32, top: i32, height: i32) -> Color {
    let [_, r, g, b] = color.to_be_bytes();
    let margin = top.min(HEIGHT - top - height);
    let percent = (margin * 100 / (HEIGHT / 3)).clamp(0, 100);
    let fade = |value: u8| (255 - (255 - i32::from(value)) * percent / 100) as u8;
    Color::from_rgb8(fade(r), fade(g), fade(b))
}

impl WonRootScreen {
    pub(super) fn credits_body<'a, R: UiRenderer + 'static>(
        &'a self,
        sx: f32,
        sy: f32,
        elapsed: Duration,
    ) -> Element<'a, Message, R> {
        let font = self.assets.fonts.get(LobbyFontId::Default);
        let line_height = self
            .fonts
            .get(super::super::toolkit_text::Face::Sans, font.px(1.), font.bold)
            .map_or(15, |f| f.line_height());
        let lines = &self.snapshot.credits;
        let text_height = lines.len() as i32 * line_height;

        // A short list fits on a single page. Keep it readable without waiting for it to roll in.
        if text_height <= HEIGHT - 16 {
            return container(
                scrollable(column(lines.iter().map(|line| {
                    let [_, r, g, b] = line.color.to_be_bytes();
                    self.paragraph(&line.text, LobbyFontId::Default, sy, Color::from_rgb8(r, g, b), 261. * sx, true)
                })))
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .padding([8. * sy, 10. * sx])
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        }

        let first = first_top(elapsed, text_height);
        let mut rows = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let top = first + index as i32 * line_height;
            if top >= HEIGHT - line_height - 2 {
                break;
            }
            if top <= 2 || line.text.is_empty() {
                continue;
            }
            let color = line_color(line.color, top, line_height);
            let label = self.label(&line.text, LobbyFontId::Default, sy, color);
            let row = container(label).center_x(Length::Fill).clip(true);
            rows.push(theme::place(
                row,
                2. * sx,
                top as f32 * sy,
                Length::Fixed(277. * sx),
                Length::Fixed(line_height as f32 * sy),
            ));
        }
        Stack::with_children(rows).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_won_lobby::lanview::CreditLine;
    use iced_core::{Settings, Theme};
    use iced_test::simulator::Simulator;

    #[test]
    fn roll_fades_at_both_edges_and_restarts_after_last_row() {
        let black = 0;
        assert_eq!(line_color(black, 0, 15), Color::WHITE);
        assert_eq!(line_color(black, 37, 15), Color::from_rgb8(128, 128, 128));
        assert_eq!(line_color(black, 100, 15), Color::BLACK);
        assert_eq!(line_color(black, HEIGHT - 37 - 15, 15), line_color(black, 37, 15));
        let at = |step: u64| first_top(Duration::from_millis(step * 60), 300);
        assert_eq!(at(0), HEIGHT);
        assert_eq!(at(1), HEIGHT - 1);
        assert_eq!(at(522), -300);
        assert_eq!(at(523), HEIGHT);
    }

    #[test]
    fn credits_enter_from_below_and_keep_rolling_across_live_refresh() {
        type Cpu = iced_tiny_skia::Renderer;
        theme::load_test_fonts();
        let mut snap = WonInternetSnapshot {
            credits: (0..30).map(|i| CreditLine { text: format!("Team {i}"), color: 0x80 }).collect(),
            ..Default::default()
        };
        snap.credits[1].text.clear();
        let mut screen = WonRootScreen::new(Assets::synthetic(), snap.clone());
        screen.update(Message::OpenCredits);
        let opened = screen.credits_started;
        screen.refresh_snapshot(snap);
        assert_eq!(screen.credits_started, opened);
        let frame = |ms| {
            Simulator::<_, Theme, Cpu>::with_size(
                Settings::default(),
                Size::new(281., HEIGHT as f32),
                screen.credits_body(1., 1., Duration::from_millis(ms)),
            )
        };
        assert!(frame(0).find("Team 0").is_err());
        let mut early = frame(6000);
        let first = early.find("Team 0").expect("first credit").bounds();
        let third = early.find("Team 2").expect("credit after empty line").bounds();
        assert!(third.y - first.y > first.height);
        assert!(early.find("Team 20").is_err());
        let mut late = frame(24000);
        assert!(late.find("Team 0").is_err());
        late.find("Team 20").expect("later credit");
    }
}
