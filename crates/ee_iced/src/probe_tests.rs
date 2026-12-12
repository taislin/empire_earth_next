use super::*;
use iced_core::widget::operation::scrollable::{scroll_to, AbsoluteOffset};
use iced_core::widget::Id;
use iced_widget::{column, scrollable, Space};

#[test]
fn list_probes_follow_scroll_and_clip_without_moving_the_next_widget() {
    type Cpu = iced_tiny_skia::Renderer;
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let item = |key| ProbeWrap::<(), Cpu>::new(key, key, Space::new().width(80).height(20));
    let list = scrollable(column![item("first"), item("second"), item("third")]).height(30).id("list");
    let view = column![list, item("outside")];
    let mut ui = iced_runtime::UserInterface::build(view, Size::new(120., 80.), Default::default(), &mut renderer);
    let positions = |ui: &mut iced_runtime::UserInterface<'_, (), Theme, Cpu>| {
        let mut probe = Probe::default();
        ui.operate(&renderer, &mut probe);
        probe.found.into_iter().map(|p| (p.key, p.bounds.y, p.bounds.height)).collect::<Vec<_>>()
    };
    assert_eq!(positions(&mut ui), [("first", 0., 20.), ("second", 20., 10.), ("outside", 30., 20.)]);
    ui.operate(&renderer, &mut scroll_to(Id::new("list"), AbsoluteOffset { x: None, y: Some(25.) }));
    assert_eq!(positions(&mut ui), [("second", 0., 15.), ("third", 15., 15.), ("outside", 30., 20.)]);
}
