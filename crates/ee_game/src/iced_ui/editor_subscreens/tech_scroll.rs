//! The two technology lists share a 443-pixel scroll bar and a 20-pixel thumb.
use super::scroll::{ListScroll, ListScrollCall, ListTrack};
use crate::screens::editor_players::tech::{Lists, Side, TechList};

fn track(side: Side) -> ListTrack {
    ListTrack { x: if side == Side::Enabled { 474 } else { 774 }, y: 77, height: 443, shown: TechList::SHOWN }
}

pub(crate) fn window(list: &TechList, side: Side) -> ListScroll {
    track(side).window(list.top, list.ids.len())
}

pub(crate) fn scroll(lists: &mut Lists, call: ListScrollCall) {
    let Some(side) = Side::from_id(call.control()) else { return };
    let list = &mut lists[side as usize];
    list.top = track(side).scroll(list.top, list.ids.len(), &call);
}

#[test]
fn both_lists_scroll_independently_and_preserve_selection() {
    use ListScrollCall::*;
    let mut lists = Lists::default();
    lists[0].ids = (0..60).collect();
    lists[0].select(0);
    let control = Side::Enabled.id();
    scroll(&mut lists, Wheel { control, by: 1 });
    assert_eq!(lists[0].top, 1);
    scroll(&mut lists, Release { control, x: 480, y: 425 });
    assert_eq!(lists[0].top, 26);
    scroll(&mut lists, Drag { control, x: 480, y: 540 });
    assert_eq!(lists[0].top, 34);
    assert_eq!(lists[0].selected, Some(0));
    assert_eq!(lists[1].top, 0);
    assert!(window(&lists[1], Side::Disabled).thumb.is_none());
}
