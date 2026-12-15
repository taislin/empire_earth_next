//! Timed scenario messages. Advance on the UI pump so a covered HUD need not draw to finish a message.
//! As in ScrollTextFor, a fitting message waits for its sound and end delay. Longer messages begin
//! scrolling after half a page's share of the sound, at half a line per second.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub lines: std::sync::Arc<[String]>,
    pub line_height: u32,
    pub offset: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Dialog {
    pub(crate) frame: Frame,
    timer: Option<Timer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Timer {
    started: u64,
    paused: Option<u64>,
    delay: u64,
    pixel_ms: u64,
    travel: u32,
    end: u64,
}

#[derive(Clone, Copy)]
struct Layout {
    height: f32,
    border: f32,
    line_height: u32,
}

impl Dialog {
    fn begin(&mut self, now: u64, lines: Vec<String>, layout: Layout, delays: (u32, u32)) {
        let (duration, end_delay) = delays;
        let Layout { height, border, line_height } = layout;
        let count = lines.len().max(1) as u32;
        let line_height = line_height.max(1);
        let displayed = (((height - 2.0 * border) / line_height as f32).floor() as u32).max(1);
        let pixel_ms = (2000 / line_height).max(1) as u64;
        let (delay, travel, hold) = if count > displayed {
            let delay = ((duration / count) as f32 * (displayed as f32 * 0.5)).round_ties_even() as u32;
            let inner = (height - 2.0 * (border + 1.0)).max(1.0);
            let pixels = (count as f32 * line_height as f32 - inner).max(0.0);
            let scrolling = (pixels / line_height as f32 * 2000.0).round_ties_even() as u32;
            // A short recording must not wrap the residual delay into a multi-week wait.
            (delay, pixels.floor() as u32 + 1, duration.saturating_sub(delay).saturating_sub(scrolling))
        } else {
            (duration, 0, end_delay)
        };
        // TMPoll rounds zero delays up to one millisecond.
        let delay = delay.max(1) as u64;
        let end = delay + u64::from(travel) * pixel_ms + u64::from(hold.max(1));
        self.frame = Frame { lines: lines.into(), line_height, offset: 0 };
        self.timer = Some(Timer { started: now, paused: None, delay, pixel_ms, travel, end });
    }

    fn pause(&mut self, now: u64, pause: bool) {
        let Some(t) = &mut self.timer else { return };
        if pause {
            t.paused.get_or_insert(now);
        } else if let Some(since) = t.paused.take() {
            t.started += now.saturating_sub(since);
        }
    }

    fn advance(&mut self, now: u64) -> bool {
        let Some(t) = &self.timer else { return false };
        let elapsed = t.paused.unwrap_or(now).saturating_sub(t.started);
        self.frame.offset = (elapsed.saturating_sub(t.delay) / t.pixel_ms).min(u64::from(t.travel)) as u32;
        t.paused.is_none() && elapsed >= t.end && self.stop()
    }

    fn stop(&mut self) -> bool {
        self.timer.take().is_some()
    }
}

use crate::iced_ui::{
    hud::CTL_DIALOG_MESSAGE,
    mailbox::mailbox,
    toolkit_text::{ControlFont, FontCache, FontScale},
};
use ee_base::plat_core::time::PlatTimeMilliseconds64 as now_ms;

fn control() -> Option<(crate::iced_ui::hud::ControlDef, [f32; 4])> {
    // The main form checks presence first, loading the same layout used by iced.
    let def = mailbox(|m| m.hud_db.as_ref()?.controls.iter().find(|c| c.index == CTL_DIALOG_MESSAGE).cloned())?;
    let size = super::form_size();
    let rect = def.layout_pixels(size);
    Some((def, rect))
}

pub(crate) fn rect() -> [f32; 4] {
    control().map(|(_, r)| r).unwrap_or_default()
}

pub(crate) fn shown() -> bool {
    mailbox(|m| m.hud.shown.get(&CTL_DIALOG_MESSAGE).copied().unwrap_or(false))
}

pub(crate) fn start(duration: u32, end_delay: u32) {
    let Some((def, [left, top, right, bottom])) = control() else { return };
    let text = mailbox(|m| m.hud.label(CTL_DIALOG_MESSAGE).unwrap_or_default().to_owned());
    let border = def.border_width;
    let height = bottom - top;
    let width = right - left;
    let spec = def.font.unwrap_or(ControlFont::tahoma(14, false, FontScale::Table));
    let bounds = iced_core::Rectangle { x: left, y: top, width: width + 2.0, height: height + 2.0 };
    let window_height = super::form_size().1 + 1.0;
    let font = FontCache::default().control(spec, bounds, border, window_height, 1200.0);
    let (lines, line_height) = match font {
        Some(f) => (f.wrap(&text, (width - 2.0 * (border + 1.0)).max(1.0)), f.line_height().max(1) as u32),
        None => (text.lines().map(str::to_owned).collect(), spec.px),
    };
    let layout = Layout { height, border, line_height };
    mailbox(|m| m.hud.dialog.begin(now_ms(), lines, layout, (duration, end_delay)));
}

pub(crate) fn set_paused(pause: bool) {
    mailbox(|m| m.hud.dialog.pause(now_ms(), pause));
}

pub(crate) fn stop() {
    if mailbox(|m| m.hud.dialog.stop()) {
        finish();
    }
}

#[cfg(not(test))]
pub(crate) fn pump() {
    if mailbox(|m| m.hud.dialog.advance(now_ms())) {
        finish();
    }
}

/// Retail trigger 1012 (event 143) posts the next message to physics. Release the mailbox first.
fn finish() {
    #[cfg(not(test))]
    crate::screens::cpp_direct::sc_mg_show_dialog();
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Layout = Layout { height: 48.0, border: 3.0, line_height: 10 };

    #[test]
    fn a_covered_message_waits_for_voice_and_end_delay_once_without_drawing() {
        let mut d = Dialog::default();
        d.begin(100, vec!["voice".into()], PAGE, (1200, 400));
        assert!(!d.advance(1699));
        assert!(d.advance(1700));
        assert!(!d.advance(4000));
        assert!(!d.stop());
        assert_eq!(d.frame.offset, 0);
    }

    #[test]
    fn long_messages_scroll_at_half_a_line_per_second_and_pause_without_restarting() {
        let mut d = Dialog::default();
        d.begin(0, vec!["line".into(); 6], PAGE, (12000, 999));
        assert!(!d.advance(4000));
        assert_eq!(d.frame.offset, 0);
        assert!(!d.advance(6000));
        assert_eq!(d.frame.offset, 10);
        d.pause(6000, true);
        d.pause(8000, true);
        assert!(!d.advance(20000));
        assert_eq!(d.frame.offset, 10);
        d.pause(20000, false);
        assert!(!d.advance(26199));
        assert_eq!(d.frame.offset, 21);
        assert!(d.advance(26200));
    }

    #[test]
    fn explicit_stop_and_replacement_do_not_post_twice_or_leave_an_old_timer() {
        let mut d = Dialog::default();
        d.begin(0, vec![], PAGE, (0, 0));
        assert!(d.stop());
        assert!(!d.advance(5));
        d.begin(10, vec![], PAGE, (100, 0));
        d.begin(20, vec!["line".into(); 6], PAGE, (1, 0));
        assert!(!d.advance(111));
        assert!(d.advance(4222));
        assert!(!d.advance(8000));
    }
}
