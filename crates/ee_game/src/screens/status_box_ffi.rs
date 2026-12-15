//! `extern "C"` for the status box (`status_box.rs`). The host's ops are Rust's over its
//! shims (`status_box_calls.rs`; `User Interface Thread/EEUIFMGStatusBox.cpp`): `call` is its record of one call (the box, the unit, the held
//! text).

use super::hud_direct::BoxCallHead;

use crate::screens::hud::EeScreensHudUnit;
use crate::screens::status_box::{self, BoxHost};

use crate::iced_ui::hud_model::{self as hud, BarWrite, BoxWrite, HudModel};

struct Host<'a> {
    call: &'a mut BoxCallHead,
    editor: Option<&'a mut HudModel>,
}

impl Host<'_> {
    fn model<R>(&mut self, f: impl FnOnce(&mut HudModel) -> R) -> R {
        hud::with_status_model(self.editor.as_deref_mut(), f)
    }

    fn write(&mut self, slot: i64, write: BoxWrite) {
        self.model(|model| model.write_box(crate::iced_ui::hud::FORM_MAIN_GAME, slot, write))
    }
}

impl BoxHost for Host<'_> {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        use status_box::*;
        let editor = self.editor.is_some();
        if op == EE_SCREENS_BOX_OP_BACKGROUND {
            if !editor {
                crate::iced_ui::hud_model::record_background(a as u32, b != 0);
            }
            return 0;
        }
        {
            match op {
                EE_SCREENS_BOX_OP_PORTRAIT | EE_SCREENS_BOX_OP_PORTRAIT_UPDATE => {
                    let clear = op == EE_SCREENS_BOX_OP_PORTRAIT && a == 0;
                    if clear {
                        self.write(a, BoxWrite::Reset);
                    }
                    let unit = if clear { 0 } else { crate::screens::uit_direct::status_box_unit(self.call) as usize };
                    let portrait = crate::screens::portrait_ffi::hud_portrait(unit);
                    self.model(|m| m.portrait = portrait);
                    return 0;
                }
                EE_SCREENS_BOX_OP_NAME if a == 0 => self.write(a, BoxWrite::Reset),
                // Sprite layout and invalidation are handled at snapshot time.
                EE_SCREENS_BOX_OP_STRETCH | EE_SCREENS_BOX_OP_DIRTY => return 0,
                _ => {}
            }
            // Slot numbers can also be data (e.g. a unit type) in unrelated operations.
            // Only handle control reads and writes here, leaving the shared unit reads below.
            if let Some(index) = hud::box_index(a) {
                let bytes = self.call.text.bytes();
                let text = || String::from_utf8_lossy(bytes).into_owned();
                let write = match op {
                    EE_SCREENS_BOX_OP_PRESENT => {
                        return i64::from(
                            !editor
                                || !matches!(
                                    a,
                                    EE_SCREENS_BOX_CTL_CIV
                                        | EE_SCREENS_BOX_CTL_THIRD_BAR
                                        | EE_SCREENS_BOX_CTL_FOURTH_BAR
                                ),
                        )
                    }
                    EE_SCREENS_BOX_OP_MODE => return self.model(|m| m.box_shown(index)) as i64,
                    EE_SCREENS_BOX_OP_SET_MODE => Some(BoxWrite::Visible(b == 1)),
                    EE_SCREENS_BOX_OP_TEXT_DIFFERS => {
                        return hud::with_status_model(self.editor.as_deref_mut(), |m| {
                            m.label(index).unwrap_or_default().as_bytes() != bytes
                        }) as i64
                    }
                    EE_SCREENS_BOX_OP_SET_TEXT => {
                        hud::with_status_model(self.editor.as_deref_mut(), |m| m.set_label(index, text()));
                        return 0;
                    }
                    EE_SCREENS_BOX_OP_COST_LABEL => Some(BoxWrite::CostLabel(b)),
                    EE_SCREENS_BOX_OP_UPDATE_COST => {
                        if a >= EE_SCREENS_BOX_CTL_LABEL {
                            return 0;
                        }
                        Some(BoxWrite::Cost(text()))
                    }
                    EE_SCREENS_BOX_OP_ATTRIBUTE => return self.model(|m| m.box_attribute(index)),
                    EE_SCREENS_BOX_OP_SET_ATTRIBUTE => Some(BoxWrite::Improvement(b as i32)),
                    EE_SCREENS_BOX_OP_BITMAP_IS => {
                        return self.model(|m| {
                            let (normal, down) = m.attr_icons(index);
                            (if b != 0 { down } else { normal }) == Some(c as usize)
                        }) as i64
                    }
                    EE_SCREENS_BOX_OP_SET_BITMAP => Some(BoxWrite::Icon { pressed: b != 0, cell: c as usize }),
                    EE_SCREENS_BOX_OP_QUEUED => return 0,
                    EE_SCREENS_BOX_OP_VALUE_DIFFERS => {
                        return hud::with_status_model(self.editor.as_deref_mut(), |m| {
                            m.bar_line_changed(index, b != 0, bytes)
                        }) as i64
                    }
                    EE_SCREENS_BOX_OP_BAR_ICON => Some(BoxWrite::BarIcon(b as usize)),
                    EE_SCREENS_BOX_OP_BAR_COLOR => {
                        Some(BoxWrite::BarColor(if matches!(b, 1 | 2) { b as u8 } else { 3 }))
                    }
                    EE_SCREENS_BOX_OP_STRING_ID => Some(BoxWrite::Help(b as u32)),
                    _ if crate::screens::status_box_calls::written_bar(op, a).is_some() => {
                        Some(BoxWrite::Bar(match op {
                            EE_SCREENS_BOX_OP_BAR_RANGE => BarWrite::Range(b as i32),
                            EE_SCREENS_BOX_OP_BAR_VALUE => BarWrite::Value(b as i32),
                            EE_SCREENS_BOX_OP_BAR_ENABLED => BarWrite::Enabled(b != 0),
                            EE_SCREENS_BOX_OP_SET_VALUE => BarWrite::Line { top: b != 0, text: text() },
                            _ => unreachable!(),
                        }))
                    }
                    _ => None,
                };
                if let Some(write) = write {
                    self.write(a, write);
                    return 0;
                }
            }
        }
        crate::screens::hud_direct::status_box(self.call, op, a, b, c).unwrap_or_else(|| {
            crate::screens::status_box_calls::call(&mut crate::screens::game_cpp::Ffi, self.call, op, a, b, c)
        })
    }
    fn view(&mut self, fill: bool) -> EeScreensHudUnit {
        let unit = crate::screens::uit_direct::status_box_unit(self.call);
        let two_bars = self.editor.is_none();
        crate::screens::hud_views::status_box_view(unit, two_bars, fill)
    }
}

/// `EEUIFMGStatusBox::Fill` (`unit`: the call's unit is set).
pub fn ee_screens_status_box_fill(call: &mut BoxCallHead, unit: bool) {
    status_box::fill(&mut Host { call, editor: None }, unit);
}

/// The editor uses the same status box plan with just the left and middle bars.
pub(crate) fn fill_editor(call: &mut BoxCallHead, unit: bool, model: &mut HudModel) {
    status_box::fill(&mut Host { call, editor: Some(model) }, unit);
}

/// `EEUIFMGStatusBox::Refresh`.
pub fn ee_screens_status_box_refresh(call: &mut BoxCallHead) {
    status_box::refresh(&mut Host { call, editor: None });
}

/// `EEUIFMGStatusBox::UpdateQueuedCounts`.
pub fn ee_screens_status_box_update_queued(call: &mut BoxCallHead) {
    status_box::update_queued_counts(&mut Host { call, editor: None });
}

/// `EEUIFMGStatusBox::HideBackgrounds`.
pub fn ee_screens_status_box_hide_backgrounds(call: &mut BoxCallHead) {
    status_box::hide_backgrounds(&mut Host { call, editor: None });
}
