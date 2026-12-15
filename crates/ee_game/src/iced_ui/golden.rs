//! The screens' pixel goldens (`ee_iced::golden`): a snapshot against its hash in `crates/ee_game/snapshots/`; a
//! missing golden fails unless `EE_ICED_NEW_GOLDENS=1` lets the run write it.

use std::path::Path;

use iced_core::{Font, Pixels, Size, Theme};
use iced_test::simulator::Simulator;

/// Standard layout-test viewports required across all 28 iced screen test suites.
pub(crate) const LAYOUT_VIEWPORTS: [Size; 2] = [Size::new(800.0, 600.0), Size::new(1920.0, 1080.0)];

/// The snapshot `name` of `ui` against its golden; returns the golden hash.
pub(crate) fn check<M>(ui: &mut Simulator<'_, M, Theme, iced_tiny_skia::Renderer>, name: &str) -> String {
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let golden = format!("{path}-tiny-skia.sha256");
    ee_iced::golden::require(Path::new(&golden)).unwrap_or_else(|problem| panic!("{name}: {problem}"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(snapshot.matches_hash(&path).expect("the golden"), "{name}: the pixels changed ({golden})");
    std::fs::read_to_string(golden).expect("the golden")
}

/// Probes `build_view(viewport)` at both `800x600` and `1920x1080`, asserting every probed control has
/// positive size, stays within viewport bounds, and does not overlap sibling controls.
pub(crate) fn assert_layout_at_800x600_and_1920x1080<'a, M: 'a>(
    screen_name: &str,
    build_view: impl Fn(Size) -> ee_iced::Element<'a, M, iced_tiny_skia::Renderer>,
) {
    for viewport in LAYOUT_VIEWPORTS {
        let mut renderer = iced_tiny_skia::Renderer::new(Font::DEFAULT, Pixels(16.0));
        let probed = ee_iced::probe::probe(build_view(viewport), viewport, &mut renderer);
        assert!(
            !probed.is_empty(),
            "{screen_name}: expected at least one probed widget at {}x{}",
            viewport.width,
            viewport.height
        );
        for p in &probed {
            let b = p.bounds;
            assert!(
                b.width > 0.0 && b.height > 0.0,
                "{screen_name}: widget `{}` has non-positive size {b:?} at {}x{}",
                p.key,
                viewport.width,
                viewport.height
            );
            assert!(
                b.x >= -1.0
                    && b.y >= -1.0
                    && b.x + b.width <= viewport.width + 1.0
                    && b.y + b.height <= viewport.height + 1.0,
                "{screen_name}: widget `{}` out of bounds {b:?} at {}x{}",
                p.key,
                viewport.width,
                viewport.height
            );
        }
        for i in 0..probed.len() {
            for j in (i + 1)..probed.len() {
                let a = probed[i].bounds;
                let b = probed[j].bounds;
                let a_contains_b = a.x <= b.x + 1.0
                    && a.y <= b.y + 1.0
                    && a.x + a.width >= b.x + b.width - 1.0
                    && a.y + a.height >= b.y + b.height - 1.0;
                let b_contains_a = b.x <= a.x + 1.0
                    && b.y <= a.y + 1.0
                    && b.x + b.width >= a.x + a.width - 1.0
                    && b.y + b.height >= a.y + a.height - 1.0;
                let a_scroll_parent = a.x <= b.x + 1.0
                    && a.x + a.width >= b.x + b.width - 1.0
                    && a.y <= b.y + 1.0
                    && a.width > b.width * 1.5;
                let b_scroll_parent = b.x <= a.x + 1.0
                    && b.x + b.width >= a.x + a.width - 1.0
                    && b.y <= a.y + 1.0
                    && b.width > a.width * 1.5;
                if a_contains_b || b_contains_a || a_scroll_parent || b_scroll_parent {
                    continue;
                }
                let overlaps = a.x < b.x + b.width - 1.5
                    && b.x < a.x + a.width - 1.5
                    && a.y < b.y + b.height - 1.5
                    && b.y < a.y + a.height - 1.5;
                assert!(
                    !overlaps,
                    "{screen_name}: widgets `{}` ({a:?}) and `{}` ({b:?}) overlap at {}x{}",
                    probed[i].key, probed[j].key, viewport.width, viewport.height
                );
            }
        }
    }
}
