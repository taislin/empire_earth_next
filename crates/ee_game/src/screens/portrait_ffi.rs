//! The iced HUD borrows a unit for one portrait refresh or input event.
use crate::screens::portrait::{self, PortraitHost};

#[derive(Default)]
struct HudPortrait {
    unit: usize,
    state: i64,
    top: bool,
    widths: [f32; 2],
    help: String,
}

impl PortraitHost for HudPortrait {
    fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
        use crate::screens::{
            hud_sends, hud_views, portrait::*, str_direct, tech_direct, ui14a_direct, ui15a_direct, uit_direct,
            uit_globals, uit_lobby, uit_sound,
        };
        if let Some(value) = hud_views::portrait(op, a) {
            return value;
        }
        if let Some(message) = hud_sends::portrait(op, || hud_views::unit_id(a), b) {
            hud_sends::send(&message);
            return 0;
        }
        match op {
            EE_SCREENS_PT_OP_STATE => return self.state,
            EE_SCREENS_PT_OP_SET_STATE => self.state = a,
            EE_SCREENS_PT_OP_COMPLEX | EE_SCREENS_PT_OP_COMPLEX_FIELD => {
                return uit_direct::mg_unit_complex(self.unit) as i64
            }
            EE_SCREENS_PT_OP_RECT => f.copy_from_slice(&[0.0, 0.0, 1.0, 1.0]),
            EE_SCREENS_PT_OP_SET_BAR => {
                // The original improvement bar includes one extra pixel. Restore it at layout time.
                self.widths[a as usize] = f[2] - f[0] - if a == 1 { 1.0 } else { 0.0 };
            }
            EE_SCREENS_PT_OP_CONTAINS => return self.top as i64,
            EE_SCREENS_PT_OP_BUILDING => return ui15a_direct::portrait_unit_building(self.unit) as i64,
            EE_SCREENS_PT_OP_ALIVE => {
                return (uit_direct::portrait_unit_alive(self.unit) && uit_direct::mg_unit_complex(self.unit) != 0)
                    as i64
            }
            EE_SCREENS_PT_OP_SCALE => {
                if !uit_direct::pt_node_makes_unit(a as usize) {
                    return -1;
                }
                let upgrade = ui14a_direct::portrait_upgrade(self.unit, a as usize);
                return if upgrade == 0 { -1 } else { uit_direct::pt_upgrade_build_scale(upgrade).to_bits() as i64 };
            }
            EE_SCREENS_PT_OP_HELP_RESEARCH | EE_SCREENS_PT_OP_HELP_IMPROVEMENT => {
                str_direct::pt_strings_clear();
                str_direct::pt_name_clear();
                if op == EE_SCREENS_PT_OP_HELP_RESEARCH {
                    str_direct::pt_format_research();
                    if uit_direct::pt_node_makes_unit(a as usize) {
                        ui14a_direct::pt_name_unit_class(a as usize);
                    } else {
                        ui14a_direct::pt_name_node(a as usize);
                    }
                } else {
                    str_direct::pt_format_improvement();
                    ui15a_direct::portrait_improvement_name(self.unit);
                }
                self.help = str_direct::portrait_help();
            }
            EE_SCREENS_PT_OP_NODE => return tech_direct::pt_node(a) as i64,
            EE_SCREENS_PT_OP_RESEARCHED => return ui14a_direct::pt_researched(a as usize),
            EE_SCREENS_PT_OP_BUILD_TIME => return uit_globals::pt_node_build_time(a as usize),
            EE_SCREENS_PT_OP_IMPROVEMENT_LEVEL => return ui15a_direct::pt_improvement_level(a as usize, b),
            EE_SCREENS_PT_OP_IMPROVEMENT_TIME => {
                return if a == 1 {
                    ui15a_direct::pt_improvement_time(b)
                } else {
                    ui15a_direct::pt_improvement_time2(b)
                }
            }
            EE_SCREENS_PT_OP_PROGRESS => return ui14a_direct::pt_progress(a as usize).to_bits() as i64,
            EE_SCREENS_PT_OP_TOTAL_COST => return ui15a_direct::pt_total_cost(a as usize),
            EE_SCREENS_PT_OP_POINTS_MAX => return uit_lobby::pt_points_max(),
            EE_SCREENS_PT_OP_SOUND => uit_sound::pt_sound(),
            _ => {}
        }
        0
    }
}

pub(crate) fn hud_portrait(unit: usize) -> crate::iced_ui::hud_model::SelectedPortrait {
    use crate::iced_ui::hud::{PortraitFace, PortraitProgress};
    use crate::screens::{hud_views, uit_direct};
    if unit == 0 {
        return Default::default();
    }
    let button = uit_direct::unit_stats_button(unit);
    let icon_id = (button != 0).then(|| uit_direct::mg_object_id(button) as i32);
    let mut host = HudPortrait { unit, ..Default::default() };
    portrait::update(&mut host);
    let progress = PortraitProgress {
        training: (host.state & (1 << 32) != 0).then_some(host.widths[0].clamp(0.0, 1.0)),
        improvement: (host.state & (1 << 33) != 0).then_some(host.widths[1]),
    };
    let mut help = [String::new(), String::new()];
    if progress.training.is_some() || progress.improvement.is_some() {
        for (slot, top) in help.iter_mut().zip([true, false]) {
            host.top = top;
            portrait::help(&mut host);
            *slot = core::mem::take(&mut host.help);
        }
    }
    crate::iced_ui::hud_model::SelectedPortrait {
        unit_id: Some(hud_views::unit_id(unit as i64) as u32),
        face: PortraitFace { icon_id, progress },
        help,
    }
}

pub(crate) fn cancel_hud(id: u32, top: bool) {
    let unit = crate::rts::units::ee_rts_unit_resolve(id) as usize;
    if unit == 0 {
        return;
    }
    let mut host = HudPortrait { unit, top, ..Default::default() };
    portrait::update(&mut host);
    portrait::mouse_down(&mut host);
}
