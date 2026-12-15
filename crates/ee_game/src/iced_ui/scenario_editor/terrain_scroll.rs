//! The terrain lists have five 16-pixel rows inside their 85-pixel frames.
//! Both use the same 20-pixel arrows, track and thumb at the 1024x768 design size.
use super::{ListScroll, ListScrollCall, CTL_TERRAIN_COLOR_LIST, CTL_TERRAIN_TYPE_LIST};
use crate::screens::editor_terrain::{TerrainSelection, PALETTE_ROWS};

const TRACK: i32 = 658;
const TRAVEL: i32 = 21;

pub(crate) fn window(selection: &TerrainSelection, control: u32, total: usize) -> ListScroll {
    let (top, x) =
        if control == CTL_TERRAIN_TYPE_LIST { (selection.kind_top, 429) } else { (selection.colour_top, 554) };
    let last = total.saturating_sub(PALETTE_ROWS);
    let top = top.min(last);
    let thumb = (last != 0).then(|| {
        let y = TRACK + (top * TRAVEL as usize / last) as i32;
        [x, y, x + 20, y + 20]
    });
    ListScroll { top, shown: PALETTE_ROWS, thumb, track_top: Some(TRACK) }
}

pub(crate) fn scroll(selection: &mut TerrainSelection, call: &ListScrollCall, counts: [usize; 2]) -> bool {
    use ListScrollCall::*;
    let control = match *call {
        Wheel { control, .. } | Step { control, .. } | Drag { control, .. } | Release { control, .. } => control,
    };
    let total = match control {
        CTL_TERRAIN_TYPE_LIST => counts[0],
        CTL_TERRAIN_COLOR_LIST => counts[1],
        _ => return false,
    };
    let list = window(selection, control, total);
    let Some([_, thumb, _, _]) = list.thumb else { return true };
    let last = total - list.shown;
    let next = match *call {
        Step { by, .. } | Wheel { by, .. } => list.top.saturating_add_signed(by as isize),
        Drag { y, .. } => (y.clamp(TRACK, TRACK + TRAVEL) - TRACK) as usize * last / TRAVEL as usize,
        Release { y, .. } if y < thumb => list.top.saturating_sub(list.shown - 1),
        Release { .. } => list.top + list.shown - 1,
    }
    .min(last);
    if control == CTL_TERRAIN_TYPE_LIST {
        selection.kind_top = next;
    } else {
        selection.colour_top = next;
    }
    true
}

#[test]
fn palettes_scroll_independently_with_clamped_arrows_wheel_page_and_drag() {
    use ListScrollCall::*;
    let mut selection = TerrainSelection::default();
    let control = CTL_TERRAIN_TYPE_LIST;
    let color = CTL_TERRAIN_COLOR_LIST;
    for (call, expected) in [
        (Wheel { control, by: -1 }, 0),
        (Step { control, by: 1 }, 1),
        (Release { control, x: 439, y: 697 }, 5),
        (Drag { control, x: 439, y: 700 }, 58),
        (Wheel { control, by: 1 }, 58),
    ] {
        assert!(scroll(&mut selection, &call, [63, 68]));
        assert_eq!(window(&selection, control, 63).top, expected);
    }
    assert_eq!(window(&selection, control, 63).thumb, Some([429, 679, 449, 699]));
    assert_eq!(window(&selection, color, 68).top, 0);
    assert_eq!(window(&selection, color, 4).thumb, None);
    assert!(scroll(&mut selection, &Wheel { control: color, by: 1 }, [63, 68]));
    assert_eq!(window(&selection, color, 68).window(68), 1..6);
    assert!(!scroll(&mut selection, &Step { control: super::CTL_UNIT_LIST, by: 1 }, [63, 68]));
}
