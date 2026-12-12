//! Saved control groups in the in-game HUD. The simulation and hotkeys publish the first unit's
//! database icon; iced sends the group number and click modifiers without a toolkit button.

use crate::iced_ui::hud::{CTL_CONTROL_GROUP_COUNT, CTL_CONTROL_GROUP_FIRST};
use crate::screens::game_cpp::Cpp;

/// Occupancy is independent of the first unit having a portrait.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SavedGroup {
    pub(crate) occupied: bool,
    pub(crate) icon_id: Option<i32>,
}

fn face(c: &mut (impl Cpp + ?Sized), unit: usize) -> SavedGroup {
    if unit == 0 {
        return SavedGroup::default();
    }
    let button = c.unit_stats_button(unit);
    SavedGroup { occupied: true, icon_id: (button != 0).then(|| c.mg_object_id(button) as i32) }
}

/// Hotkeys use the current selection before the simulation has processed a newly saved group.
pub(crate) fn refresh(
    c: &mut (impl Cpp + ?Sized),
    control: u32,
    from_selection: bool,
    record: impl FnOnce(u32, SavedGroup),
) -> bool {
    let Some(group) = control.checked_sub(CTL_CONTROL_GROUP_FIRST) else { return false };
    if group >= CTL_CONTROL_GROUP_COUNT as u32 || c.current_player() == 0 {
        return false;
    }
    let unit = if from_selection {
        c.selected_first_unit()
    } else {
        let saved = c.player_group(group);
        if saved != 0 && c.group_count(saved) > 0 {
            c.group_first_unit(saved)
        } else {
            0
        }
    };
    record(group, face(c, unit));
    true
}

/// Form 11 receives the slot and modifiers from iced. Record the new occupancy before sending the
/// message so another click sees it immediately and a subsequent simulation refresh wins.
pub(crate) fn hud_saved_group_click(
    c: &mut impl crate::screens::game_cpp::Cpp,
    group: u32,
    click: ee_iced::ButtonClick,
    occupied: bool,
    record: impl FnOnce(u32, SavedGroup),
) {
    use super::main_form::{EE_SCREENS_MF_SOUND_BUTTON1, EE_SCREENS_MF_SOUND_BUTTON2};
    if click.right_button {
        if occupied {
            record(group, SavedGroup::default());
            c.send_saved_group_clear(group);
        }
        c.mf_play_sound(EE_SCREENS_MF_SOUND_BUTTON2);
    } else if c.current_player() != 0 {
        if click.double {
            if occupied {
                c.send_saved_group_select(group, true);
            }
            c.mf_play_sound(EE_SCREENS_MF_SOUND_BUTTON1);
            return;
        }
        if !occupied {
            let unit = c.selected_first_unit();
            record(group, face(c, unit));
        }
        c.mf_play_sound(EE_SCREENS_MF_SOUND_BUTTON1);
        if click.shift {
            c.send_saved_group_add_selection(group);
        } else if occupied {
            c.send_saved_group_select(group, false);
        } else {
            c.send_saved_group_create(group);
        }
    }
}

#[cfg(test)]
mod tests;
