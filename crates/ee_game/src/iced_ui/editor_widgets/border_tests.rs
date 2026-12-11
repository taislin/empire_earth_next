//! The toolkit border's lines against the measured closed combo box (the Human row's End Epoch text box, x 620 to
//! 774 and y 130 to 148 at 1024 x 768: a 155 x 19 sunken box with a 2-pixel border).

use super::*;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;
use iced_widget::container;

type Cpu = iced_tiny_skia::Renderer;

/// Each pixel's last colour: `Some(true)` light, `Some(false)` dark, `None` the inside.
fn painted(w: i32, h: i32, thickness: i32, sunken: bool) -> Vec<Vec<Option<bool>>> {
    let mut px = vec![vec![None; w as usize]; h as usize];
    for l in border_lines((w, h), thickness, sunken) {
        for y in l.rect[1]..l.rect[3] {
            for x in l.rect[0]..l.rect[2] {
                px[y as usize][x as usize] = Some(l.light);
            }
        }
    }
    px
}

#[test]
fn a_sunken_box_cuts_its_corners_as_the_toolkit_draws_them() {
    let px = painted(155, 19, 2, true);
    let row = |y: usize, xs: std::ops::Range<usize>| xs.map(|x| px[y][x]).collect::<Vec<_>>();
    // the top-right corner (x 152..154 of the box): row 0 dark, dark, light; row 1 dark, light, light
    assert_eq!(row(0, 152..155), [Some(false), Some(false), Some(true)]);
    assert_eq!(row(1, 152..155), [Some(false), Some(true), Some(true)]);
    // the bottom-left corner: row 18 dark then light; row 17 dark, dark, then light
    assert_eq!(row(18, 0..3), [Some(false), Some(true), Some(true)]);
    assert_eq!(row(17, 0..3), [Some(false), Some(false), Some(true)]);
    // the inside is the box's
    assert_eq!(px[2][2], None);
    assert_eq!(px[16][152], None);
    // a raised box swaps the colours
    let raised = painted(10, 10, 1, false);
    assert_eq!(
        (raised[0][0], raised[9][9], raised[0][9], raised[9][0]),
        (Some(true), Some(false), Some(false), Some(true))
    );
}

#[test]
fn the_lines_follow_the_toolkits_order() {
    let lines = border_lines((4, 3), 1, true);
    assert_eq!(
        lines,
        vec![
            BorderLine { rect: [0, 0, 4, 1], light: false },
            BorderLine { rect: [0, 2, 4, 3], light: true },
            BorderLine { rect: [0, 0, 1, 3], light: false },
            BorderLine { rect: [3, 0, 4, 3], light: true },
        ]
    );
    assert!(border_lines((1, 1), 3, true).iter().all(|l| l.rect[2] > l.rect[0] && l.rect[3] > l.rect[1]));
}

#[test]
fn golden_snapshot_of_a_toolkit_border() {
    let border = ToolkitBorder::new(Color::from_rgba(0.0, 0.0, 0.0, 0.4), 2, true, (1.0, 1.0));
    let boxed: Element<'_, (), Theme, Cpu> =
        container(Element::from(border)).width(Length::Fixed(155.0)).height(Length::Fixed(19.0)).into();
    let view: Element<'_, (), Theme, Cpu> = container(boxed)
        .padding(4)
        .style(|_| container::Style { background: Some(Color::WHITE.into()), ..Default::default() })
        .into();
    let mut ui: Simulator<'_, (), Theme, Cpu> = Simulator::with_size(Settings::default(), Size::new(163.0, 27.0), view);
    crate::iced_ui::golden::check(&mut ui, "editor_widgets_toolkit_border");
}
