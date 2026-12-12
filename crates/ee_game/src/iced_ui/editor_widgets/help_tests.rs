//! The editor's help label: shown only with a text and a rectangle; drawn at the toolkit's rectangle with its shadow.

use super::*;
use iced_core::{Settings, Size, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

#[test]
fn a_help_label_needs_a_text_and_a_rectangle() {
    assert!(HelpPopup::new([310, 168, 560, 183], "").is_none());
    assert!(HelpPopup::new([310, 168, 310, 183], "x").is_none());
    let h = HelpPopup::new([310, 168, 560, 183], "Players currently Allies.").unwrap();
    assert_eq!(h.text, "Players currently Allies.");
}

#[test]
fn golden_snapshot_of_the_help_label() {
    theme::load_test_fonts();
    let help = HelpPopup::new([310, 168, 559, 183], "Players currently Allies.  Click to make them Enemies.").unwrap();
    let fonts = FontCache::default();
    let size = Size::new(1024.0, 768.0);
    let view: Element<'_, (), Cpu> = container(help.view::<(), Cpu>(&fonts, (1.0, 1.0)))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgb8(90, 140, 60))),
            ..Default::default()
        })
        .into();
    let mut ui: Simulator<'_, (), Theme, Cpu> = Simulator::with_size(Settings::default(), size, view);
    crate::iced_ui::golden::check(&mut ui, "editor_widgets_help_label");
}
