//! The selected-units bar reads the live selection on the UI thread. Only atlas
//! indices and health values cross to the HUD, never unit or button handles.

use super::icon_bar::*;

pub(crate) enum Bar {
    Refresh(f32),
    HudInput,
}

impl IconBarHost for Bar {
    fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64 {
        if let Self::Refresh(width) = self {
            if op == EE_SCREENS_IB_OP_RECT {
                f[2] = *width;
                return 0;
            }
        }
        if op == EE_SCREENS_IB_OP_DIRTY {
            return 0;
        }
        if let Some(r) = super::hud_views::icon_bar(op, a, b) {
            return r;
        }
        if let Some(m) = super::hud_sends::icon_bar(op, a, b) {
            super::hud_sends::send(&m);
            return 0;
        }
        super::icon_bar_ops::op(&mut super::game_cpp::Ffi, op, a, b).expect("unknown icon bar operation")
    }
}
