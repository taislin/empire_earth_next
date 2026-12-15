//! The debug sound panel (form 22) whole: the original `EEDSUIEvents.cpp` (its ten volume sliders' events, each
//! setting one sound of the first selected unit from its slider and showing the value, and the panel's close button)
//! over a host ([`DebugSoundHost`]) whose calls are each one game or toolkit call (`UI Events/EEScreens.cpp`).

// ---- the events (EEScreenEvent::mEvent)

/// A slider's event: the first selected unit's sound of kind `event - EE_SCREENS_DSU_ADJUST + 1` (1, 2 its class's
/// acknowledge sounds, 3 creation, 4 death, 5, 6 selection; 7..10 its model's first and last sounds of its two arrays).
pub const EE_SCREENS_DSU_ADJUST: u32 = 0x1601;
/// The last kind's event (`EE_SCREENS_DSU_ADJUST + 9`).
pub const EE_SCREENS_DSU_ADJUST_LAST: u32 = 0x160a;
/// The close button (`EEDSUIHideDebugSoundPanel`): the top form popped.
pub const EE_SCREENS_DSU_HIDE: u32 = 0x160b;

// ---- the host's ops (ee_screenscpp_call)

/// (kind) -> 0 without a first selected unit or its complex unit, 1 when it has no sound of the kind, 2 when it has
/// one (kept for `EE_SCREENS_GAME_DSU_VOLUME`).
pub const EE_SCREENS_GAME_DSU_SOUND: u32 = 0x2ba;
/// (volume bits) the kept sound's `SetVolume`.
pub const EE_SCREENS_GAME_DSU_VOLUME: u32 = 0x2bc;
/// The panel's value labels by sound kind (the original's `.rdata` table; kinds 1..10 read entries 1..10).
const DSU_VALUE_LABELS: [u32; 11] = [0x25c, 0x25e, 0x245, 0x248, 0x24b, 0x24e, 0x251, 0x254, 0x257, 0x25a, 0x25d];
/// `ProcessEvent`'s failure result.
const DSU_FAILED: i32 = 3;

/// The numeric text labels of form 22, in slider order. Until a sound has been
/// adjusted its value label displays the same localized string as the name.
#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub struct Values(pub [Option<u8>; 10]);

impl Values {
    pub fn set(&mut self, id: u32, value: i32) {
        if let Some(slot) = DSU_VALUE_LABELS[1..].iter().position(|&label| label == id) {
            self.0[slot] = u8::try_from(value).ok();
        }
    }
}

/// The calls of the debug sound panel.
pub trait DebugSoundHost {
    /// Keep the first selected unit's matching sound, if available.
    fn select_sound(&mut self, kind: u32) -> bool;
    /// The event's range value, absent when the source is not a slider.
    fn slider_value(&mut self) -> Option<i32>;
    fn set_volume(&mut self, volume: f32);
    fn show_value(&mut self, id: u32, value: i32);
    fn close(&mut self);
}

/// The debug sound panel's event code for a control event id (107..116 the sliders, 117 the close button), 0 for
/// another form's.
pub fn event_for_control(id: u32) -> u32 {
    const SLIDERS: [u32; 10] = [107, 108, 109, 110, 111, 112, 113, 114, 115, 116];
    match SLIDERS.iter().position(|&slider| slider == id) {
        Some(k) => EE_SCREENS_DSU_ADJUST + k as u32,
        None if id == 117 => EE_SCREENS_DSU_HIDE,
        None => 0,
    }
}

/// `EEDSUIAdjustSound`: the first selected unit's sound of `kind` at the slider's volume (the slider runs from loud,
/// 0, to quiet, 100), the value shown in the kind's label; false when there is no unit, no slider or no sound.
fn adjust<H: DebugSoundHost + ?Sized>(h: &mut H, kind: u32) -> bool {
    if !h.select_sound(kind) {
        return false;
    }
    let Some(range) = h.slider_value() else {
        return false;
    };
    let value = 100i32.wrapping_sub(range);
    h.set_volume(value as f32 * 0.01f32);
    h.show_value(DSU_VALUE_LABELS[kind as usize], value);
    true
}

/// One of the debug sound panel's events; `None` for another form's, else its `ProcessEvent` result (0, or 3 when a
/// slider's event changed nothing).
pub fn dispatch<H: DebugSoundHost + ?Sized>(h: &mut H, event: u32) -> Option<i32> {
    match event {
        EE_SCREENS_DSU_ADJUST..=EE_SCREENS_DSU_ADJUST_LAST => {
            Some(if adjust(h, event - EE_SCREENS_DSU_ADJUST + 1) { 0 } else { DSU_FAILED })
        }
        EE_SCREENS_DSU_HIDE => {
            h.close();
            Some(0)
        }
        _ => None,
    }
}

#[cfg(test)]
mod golden;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events() {
        assert_eq!(event_for_control(107), EE_SCREENS_DSU_ADJUST);
        assert_eq!(event_for_control(116), EE_SCREENS_DSU_ADJUST_LAST);
        assert_eq!(event_for_control(117), EE_SCREENS_DSU_HIDE);
        assert_eq!(event_for_control(106), 0);
        assert_eq!(event_for_control(118), 0);
    }
}
