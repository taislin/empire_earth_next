//! Status panel shared by the editor renderer and the script adapter. The editor shows
//! the first two bars of the game status box and has no civilization line.
use crate::iced_ui::hud::{self, PortraitFace, StatusBarDetail};
use crate::iced_ui::hud_model::HudModel;

pub const SLOTS: u32 = 23;
pub const ARMOR: u32 = 30423;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnitStatus {
    pub shown: bool,
    pub name: String,
    pub portrait: PortraitFace,
    pub bars: [Option<StatusBarDetail>; 2],
    pub rows: [Option<Stat>; 9],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stat {
    pub icon: Option<usize>,
    pub value: String,
}

impl UnitStatus {
    pub(crate) fn read(model: &HudModel) -> Self {
        Self {
            shown: model.box_shown(hud::CTL_PORTRAIT),
            name: model.label(hud::CTL_UNIT_NAME).unwrap_or_default().into(),
            portrait: model.portrait.face,
            bars: [hud::CTL_HP_BAR, hud::CTL_MIDDLE_STATUS]
                .map(|slot| model.box_shown(slot).then(|| model.bar(slot)).flatten()),
            rows: std::array::from_fn(|i| {
                let icon = hud::CTL_UPGRADE_FIRST + i as u32;
                model.box_shown(icon).then(|| Stat {
                    icon: model.attr_icons(icon).0,
                    value: model.label(hud::CTL_STAT_FIRST + i as u32).unwrap_or_default().into(),
                })
            }),
        }
    }

    /// Left and top of a stat row plus its label width. The armor caption heads the second column.
    pub fn row_rect(row: usize) -> [usize; 3] {
        if row < 5 {
            [62, 634 + row * 20, 57]
        } else {
            [156, 654 + (row - 5) * 20, 48]
        }
    }
}

#[test]
fn the_editor_status_panel_keeps_the_two_bars_and_the_fixed_order_of_rows() {
    use crate::iced_ui::hud_model::{BarWrite, BoxWrite};
    use crate::screens::status_box::*;
    let mut model = HudModel::default();
    let mut write = |slot, op| model.write_box(hud::FORM_MAIN_GAME, slot, op);
    write(EE_SCREENS_BOX_CTL_PORTRAIT, BoxWrite::Visible(true));
    write(EE_SCREENS_BOX_CTL_LEFT_BAR, BoxWrite::Visible(true));
    write(EE_SCREENS_BOX_CTL_LEFT_BAR, BoxWrite::Bar(BarWrite::Range(100)));
    write(EE_SCREENS_BOX_CTL_LEFT_BAR, BoxWrite::Bar(BarWrite::Value(37)));
    write(EE_SCREENS_BOX_CTL_MIDDLE_BAR, BoxWrite::Bar(BarWrite::Value(13)));
    write(EE_SCREENS_BOX_CTL_THIRD_BAR, BoxWrite::Visible(true));
    write(5, BoxWrite::Visible(true));
    write(5, BoxWrite::Icon { pressed: false, cell: 42 });
    write(5, BoxWrite::CostLabel(EE_SCREENS_BOX_CTL_LABEL + 5));
    write(5, BoxWrite::Cost("10+2".into()));
    model.set_label(hud::CTL_UNIT_NAME, "Citizen".into());
    let status = UnitStatus::read(&model);
    assert!(status.shown);
    assert_eq!(status.name, "Citizen");
    assert_eq!(status.bars[0].as_ref().unwrap().cur, 37);
    assert!(status.bars[1].is_none());
    assert_eq!(status.rows[5], Some(Stat { icon: Some(42), value: "10+2".into() }));
    assert_eq!(UnitStatus::row_rect(5), [156, 654, 48]);
    assert_eq!(UnitStatus::row_rect(8), [156, 714, 48]);
}
