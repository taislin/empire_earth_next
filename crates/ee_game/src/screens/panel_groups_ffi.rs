//! Publish the selected panel's group labels to the main game HUD.

use crate::screens::game_calls::string;
use crate::screens::panel_groups::*;

struct Host;

impl GroupHost for Host {
    fn value(&mut self, which: u32) -> i32 {
        match which {
            EE_SCREENS_GROUP_VALUE_CONVERSIONS => crate::screens::ui15a_direct::group_conversions(),
            EE_SCREENS_GROUP_VALUE_CONVERSIONS_MAX => crate::screens::uit_lobby::group_conversions_max(),
            EE_SCREENS_GROUP_VALUE_WONDERS_TO_WIN => crate::screens::uit_direct::group_wonders_to_win(),
            EE_SCREENS_GROUP_VALUE_EPOCH_TITLE => ee_sim::tech::tech_ids::ee_tech_epoch_title_id(shown_epoch(
                crate::screens::tech_direct::group_start_epoch(),
                crate::screens::tech_direct::group_end_epoch(),
            )),
            EE_SCREENS_GROUP_VALUE_HAS_PLAYER => (crate::screens::es_direct::current_player() != 0) as i32,
            _ => 0,
        }
    }
    fn print(&mut self, t: &GroupText) {
        let first = string(t.strings[0] as u32);
        let second = if t.strings[1] != -1 { string(t.strings[1] as u32) } else { Vec::new() };
        let text = group_line(t, &first, &second);
        if !t.if_changed || crate::iced_ui::hud_model::label_changed(t.control, &text) {
            crate::iced_ui::hud_model::record_label(t.control, &text);
        }
    }
}

/// Refresh the selected group in the main game HUD.
pub fn ee_screens_group_call(_rec: &crate::screens::hud_direct::FormCallHead, kind: u32, call: u32) {
    group_call(kind, call, &mut Host);
}
