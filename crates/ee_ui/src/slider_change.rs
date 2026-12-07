//! `UIESliderChange` whole in Rust: the slider's range event that writes the slider's value,
//! scaled by the modifier and plus the offset, into a text label, or the text added for that value.

use core::ffi::c_void;
use std::sync::{Arc, Mutex};

use crate::direct::{self, Cpp};
use crate::eventobj::{event_new_payload, fields_of, EeUiEventKind};
use crate::labelobj::EeUiLabelCall;
use crate::sliderobj::EeUiSliderCall;

struct SliderChangeState {
    modifier: f32,
    offset: i32,
    /// `std::map<float, UWideString>`: a value's text (the first added for a value stays).
    strings: Vec<(f32, Vec<u8>)>,
}

/// The event's state (`mStrings`, `mLabel`, `mOffset`, `mModifier`).
pub struct EeUiSliderChange {
    /// The C++ `UITextLabel` written to.
    label: usize,
    state: Mutex<SliderChangeState>,
}

/// Typed shared reference to a [`EeUiSliderChange`], owned by `EeUiEventFields::payload`.
pub type SliderChangeRef = Arc<EeUiSliderChange>;

impl EeUiSliderChange {
    /// Creates a new slider-change event payload.
    pub fn new(label: *mut c_void, modifier: f32, offset: i32) -> SliderChangeRef {
        Arc::new(EeUiSliderChange {
            label: label as usize,
            state: Mutex::new(SliderChangeState { modifier, offset, strings: Vec::new() }),
        })
    }

    /// The label's text for the slider value `value`: the text added for the scaled value, else the value "%g".
    pub fn text(&self, value: i32) -> Vec<u8> {
        let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let v = value as f32 * s.modifier + s.offset as f32;
        match s.strings.iter().find(|(k, _)| *k == v) {
            Some((_, t)) => t.clone(),
            None => ee_render::gx::cformat::format_g(v as f64).into_bytes(),
        }
    }

    /// `AddString(value, text)`: the map's insert (an existing value keeps its text).
    pub fn add(&self, value: f32, text: &[u8]) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !s.strings.iter().any(|(k, _)| *k == value) {
            s.strings.push((value, text.to_vec()));
        }
    }

    /// `SetModifier(value)`.
    pub fn set_modifier(&self, value: f32) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).modifier = value;
    }

    /// `SetOffset(offset)`.
    pub fn set_offset(&self, offset: i32) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).offset = offset;
    }

    /// `ProcessEvent(form, slider)`: the label's text set from the slider's value; OK.
    pub fn process(&self, slider: *mut c_void) -> i32 {
        let value = direct::slider_call(slider, EeUiSliderCall::CurrentRangeValue, 0, 0).unwrap_or(0) as i32;
        let mut text = self.text(value);
        text.push(0);
        direct::label_call(self.label as Cpp, EeUiLabelCall::SetText, text.as_ptr() as isize, 1);
        0
    }
}

/// Allocates a `UIEvent` (`EeUiEventKind::SliderChange`) owning a new [`EeUiSliderChange`].
pub fn slider_change_event_new(label: *mut c_void, modifier: f32, offset: i32) -> *mut c_void {
    let sc = EeUiSliderChange::new(label, modifier, offset);
    event_new_payload(EeUiEventKind::SliderChange, 0, 0, 0, Some(sc))
}

/// Extracts the [`SliderChangeRef`] from a live `UIEvent*` (NULL-safe).
///
/// # Safety
/// `event` is NULL or a live `UIEvent*` allocated by [`event_new_payload`].
pub unsafe fn from_ui_event(event: *mut c_void) -> Option<SliderChangeRef> {
    if event.is_null() {
        return None;
    }
    // SAFETY: the contract
    unsafe { (*fields_of(event)).payload::<EeUiSliderChange>() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_is_scaled_and_printed_g_unless_a_text_was_added() {
        let r = EeUiSliderChange::new(core::ptr::null_mut(), -4.0, 0x28);
        assert_eq!(r.text(3), b"28");
        r.add(28.0, b"twenty-eight");
        r.add(28.0, b"kept the first");
        assert_eq!(r.text(3), b"twenty-eight");
        r.set_modifier(0.5);
        assert_eq!(r.text(3), b"41.5");
        r.set_offset(0);
        assert_eq!(r.text(1), b"0.5");
    }
}
