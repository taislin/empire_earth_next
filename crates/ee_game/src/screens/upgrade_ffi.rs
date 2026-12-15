//! The HUD improvement host reads the live selection and owns its tooltip and refusal text.

use crate::iced_ui::hud_model::Improvement;
use crate::screens::upgrade::{self, UpgradeHost};
use ee_base::ustring::{EeUWideString, EeUWideStringObj};

struct Call<'a> {
    improvement: &'a mut Improvement,
    reason: EeUWideString,
    text: String,
    help: String,
}

impl Drop for Call<'_> {
    fn drop(&mut self) {
        self.reason.free_buffer();
    }
}

impl UpgradeHost for Call<'_> {
    fn append_help(&mut self, text: &str) {
        self.help.push_str(text);
    }

    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        use super::upgrade::*;
        if let Some(r) = super::hud_views::upgrade(op) {
            return r;
        }
        let Self { improvement, reason, text, help } = self;
        let attribute = i64::from(improvement.attribute);
        match op {
            EE_SCREENS_UP_OP_FIELD if a == EE_SCREENS_UP_FIELD_EDITOR => 0,
            EE_SCREENS_UP_OP_FIELD if a == EE_SCREENS_UP_FIELD_ATTRIBUTE => attribute,
            EE_SCREENS_UP_OP_FIELD if a == EE_SCREENS_UP_FIELD_LAST_MESSAGE => i64::from(improvement.last_message),
            EE_SCREENS_UP_OP_SET_FIELD if a == EE_SCREENS_UP_FIELD_LAST_MESSAGE => {
                improvement.last_message = b as u32;
                0
            }
            EE_SCREENS_UP_OP_ALLOWED => super::uit_world::upx_allowed(0, 0, 0),
            EE_SCREENS_UP_OP_CAN_BUY => {
                // The economy call borrows a UWideString for the refusal reason.
                let mut out = EeUWideStringObj { rec: reason };
                super::ui14a_direct::can_buy_improvement(a, attribute, &mut out)
            }
            EE_SCREENS_UP_OP_MAXED => super::ui14a_direct::improvement_maxed(a, attribute),
            EE_SCREENS_UP_OP_STEP => super::uit_direct::improvement_step(a as usize, attribute).to_bits() as i64,
            EE_SCREENS_UP_OP_SOUND => {
                super::uit_sound::up_sound((a == 1) as u32);
                0
            }
            EE_SCREENS_UP_OP_UPGRADE => {
                super::ui15a_direct::begin_improvement(a, improvement.attribute, b != 0, true);
                0
            }
            EE_SCREENS_UP_OP_OUT_LENGTH => i64::from(reason.length),
            EE_SCREENS_UP_OP_REFUSAL_INTERVAL => super::uit_lobby::upx_refusal_interval(0, 0, 0),
            EE_SCREENS_UP_OP_TIME => ee_base::time::ee_time_get() as i64,
            EE_SCREENS_UP_OP_CHAT => {
                super::tk_direct::chat_line(reason.as_bytes());
                0
            }
            // Hover help is refreshed from the active selection at snapshot time.
            EE_SCREENS_UP_OP_UPDATE_HELP | EE_SCREENS_UP_OP_BASE_HELP => 0,
            EE_SCREENS_UP_OP_LEVEL => super::ui14a_direct::improvement_level(a, attribute),
            EE_SCREENS_UP_OP_NODE => super::upgrade_calls::node(&mut super::game_cpp::Ffi, a as usize),
            EE_SCREENS_UP_OP_COST_FACTOR => {
                super::uit_direct::improvement_cost_factor(a as usize, attribute).to_bits() as i64
            }
            EE_SCREENS_UP_OP_TEXT_COST => {
                let mut out = EeUWideStringObj { rec: reason };
                super::ui14a_direct::improvement_cost(a as usize, b as usize, f32::from_bits(c as u32), &mut out);
                *text = String::from_utf8_lossy(reason.as_bytes()).into_owned();
                0
            }
            EE_SCREENS_UP_OP_TEXT_NAME => {
                let name = super::ui15a_direct::improvement_name(a, improvement.attribute).unwrap_or_default();
                *text = String::from_utf8_lossy(&name).trim_end_matches('\0').into();
                0
            }
            EE_SCREENS_UP_OP_TEXT_GAIN => {
                *text = super::ui15a_direct::improvement_gain(
                    crate::gamecpp::records::UnitKey::Handle(a as usize),
                    b as i32,
                    improvement.attribute,
                );
                0
            }
            EE_SCREENS_UP_OP_TEXT_STRING => {
                *text = String::from_utf8_lossy(super::hud_direct::resource_string(a).unwrap_or_default()).into_owned();
                0
            }
            EE_SCREENS_UP_OP_OUT_APPEND => {
                help.push_str(text);
                0
            }
            EE_SCREENS_UP_OP_OUT_SET => {
                help.clone_from(text);
                0
            }
            _ => unreachable!("unexpected improvement input op {op}"),
        }
    }
}

/// HUD clicks use the bound improvement and the live selection without a toolkit button.
pub(crate) fn dispatch_hud(improvement: &mut Improvement, right_button: bool) {
    upgrade::hud_click(
        &mut Call { improvement, reason: EeUWideString::new(), text: String::new(), help: String::new() },
        right_button,
    );
}

/// Empty help falls back to the database string on a help-only control.
pub(crate) fn hud_help(mut improvement: Improvement) -> Option<String> {
    let mut host =
        Call { improvement: &mut improvement, reason: EeUWideString::new(), text: String::new(), help: String::new() };
    if !upgrade::help(&mut host) {
        return None;
    }
    (!host.help.is_empty()).then(|| core::mem::take(&mut host.help))
}
