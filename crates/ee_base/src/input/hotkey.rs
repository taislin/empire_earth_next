//! The hot keys (`User Interface/UIHotKey.cpp`: `CalculateKeyCount`, `GetHotKeyName`, `FireEvents`) and the form's
//! use of them (`UIForm.cpp`: the `UIHotKeySorter` order, `UpdateKeyboard`'s hot-key pass and Tab handling).
//!
//! The host supplies the input entities, event targets and per-form lists. Key names are UTF-8 bytes.

/// Opaque shortcut identifier. Zero denotes an unused database slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct HotKey(pub usize);

/// A keyboard scan code from the shortcut database or a form binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanCode(pub u32);

/// `CalculateKeyCount`: the key (when set) and each modifier that is set.
pub fn key_count(has_key: bool, modifiers: [bool; 3]) -> u32 {
    let mut n: u32 = has_key as u32;
    for m in modifiers {
        if m {
            n += 1;
        }
    }
    n
}

/// `UIHotKeySorter`: whether `left` goes before `right` (always-fire keys last, then fewer keys first).
pub fn before(left_always: bool, left_keys: u32, right_always: bool, right_keys: u32) -> bool {
    if left_always && !right_always {
        return false;
    }
    if right_always && !left_always {
        return true;
    }
    left_keys < right_keys
}

/// `UString::Find(" key", 0)` then `GetSubstring(0, ..)`: the name up to its first " key" (all of it without one).
pub(crate) fn without_key_suffix(name: &[u8]) -> &[u8] {
    const SUFFIX: &[u8] = b" key";
    match name.windows(SUFFIX.len()).position(|w| w == SUFFIX) {
        Some(at) => &name[..at],
        None => name,
    }
}

/// `GetHotKeyName`: "Ctrl + Shift + A" from the modifiers' and the key's names (each without " key").
/// Returns an empty name when the key itself has no name (avoids emitting a broken "D + " label).
pub fn hot_key_name(modifiers: [Option<&[u8]>; 3], key: &[u8]) -> Vec<u8> {
    let key = without_key_suffix(key);
    if key.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for name in modifiers.into_iter().flatten() {
        let part = without_key_suffix(name);
        if !part.is_empty() {
            out.extend_from_slice(part);
            out.extend_from_slice(b" + ");
        }
    }
    out.extend_from_slice(key);
    out
}

/// A hot key's four events, in the order `FireEvents` tries them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotKeyEvent {
    /// `mDoublePressedEvent` when the key `JustDoublePressed()`.
    DoublePressed = 0,
    /// `mJustPressedEvent` when the key `JustPressed()`.
    JustPressed = 1,
    /// `mPressedEvent` when the key's `GetValue() > 0`.
    Pressed = 2,
    /// `mJustUnpressedEvent` when the key `JustUnpressed()`.
    JustUnpressed = 3,
}

const EVENTS: [HotKeyEvent; 4] =
    [HotKeyEvent::DoublePressed, HotKeyEvent::JustPressed, HotKeyEvent::Pressed, HotKeyEvent::JustUnpressed];

/// One hot key as `FireEvents` asks about it.
pub trait FireHost {
    /// `mEnabled`.
    fn enabled(&self) -> bool;
    /// Modifier `i`'s `GetValue()`, `None` when the slot is empty.
    fn modifier_value(&mut self, i: usize) -> Option<i32>;
    /// `gISKeyboard->GetModifierState()`.
    fn keyboard_state(&mut self) -> u32;
    /// `mModifierState`.
    fn own_state(&self) -> u32;
    /// `ISKeyboard::ComputeModifierState(static_cast<ISKey*>(mKey)->GetIndex())`.
    fn key_state(&mut self) -> u32;
    /// Whether the event is set.
    fn has_event(&self, e: HotKeyEvent) -> bool;
    /// The key's test for the event (`JustDoublePressed`, `JustPressed`, `GetValue() > 0`, `JustUnpressed`).
    fn key_test(&mut self, e: HotKeyEvent) -> bool;
    /// The event's `ProcessEvent(mForm, this)`.
    fn process(&mut self, e: HotKeyEvent);
}

/// `FireEvents`: when enabled and every set modifier is down, and the keyboard's modifier state is the hot key's (or
/// the key's own, for a modifier used as the key), the first event whose test passes fires -> whether one did.
pub fn fire_events(h: &mut impl FireHost) -> bool {
    if !h.enabled() {
        return false;
    }
    for i in 0..3 {
        if let Some(v) = h.modifier_value(i) {
            if v == 0 {
                return false;
            }
        }
    }
    let state = h.keyboard_state();
    if !(state == h.own_state() || state == h.key_state()) {
        return false;
    }
    for e in EVENTS {
        if h.has_event(e) && h.key_test(e) {
            h.process(e);
            return true;
        }
    }
    false
}

/// Ordered shortcut groups shared by HUD commands and editor forms.
pub trait HotKeyGroups {
    /// `mHotKeys.size()`, `mHotKeys[g].size()`.
    fn groups(&self) -> usize;
    fn hot_keys(&self, g: usize) -> usize;
    /// `mHotKeys[g][j]`; the hot key's `GetAlwaysFire()`, its virtual `FireEvents()`.
    fn hot_key(&self, g: usize, j: usize) -> HotKey;
    fn always_fire(&self, k: HotKey) -> bool;
    fn fire(&mut self, k: HotKey) -> bool;
}

/// The form as `UpdateKeyboard` asks about it.
pub trait KeyboardHost: HotKeyGroups {
    /// `mKeyboardCaptured != NULL` and, when it is, its `GetIMEEnabled()`.
    fn captured(&self) -> bool;
    fn captured_ime_enabled(&mut self) -> bool;
    /// `mTabbingOn`.
    fn tabbing(&self) -> bool;
    /// `UIForm::sTabKey->JustPressed()`, `UIForm::sShiftKey->GetValue()`.
    fn tab_just_pressed(&mut self) -> bool;
    fn shift_value(&mut self) -> i32;
    /// `ShiftTab()`, `Tab()`.
    fn shift_tab(&mut self);
    fn tab(&mut self);
    /// `mKeyboardCaptured->UpdateKeyboard()`, `mControls[mTabStop]->UpdateKeyboard()`.
    fn captured_update(&mut self) -> i32;
    fn tab_stop_update(&mut self) -> i32;
}

/// Run the highest-priority enabled group that fires. An always-fire binding
/// can still run after a normal binding. Only a normal binding consumes the key.
pub fn fire_hot_keys(h: &mut impl HotKeyGroups) -> bool {
    let mut fired = false;
    let n = h.groups();
    let mut group_fired = vec![false; n];
    let mut skip = false;
    for i in (0..n).rev() {
        group_fired[i] = false;
        // the C++ compares with the list's size as it is now
        skip = i != h.groups().wrapping_sub(1) && (skip || group_fired.get(i + 1).copied().unwrap_or(false));
        let mut j = h.hot_keys(i);
        while j > 0 && !skip {
            j -= 1;
            let k = h.hot_key(i, j);
            if (fired && !h.always_fire(k)) || !h.fire(k) {
                continue;
            }
            group_fired[i] = true;
            if !h.always_fire(k) {
                fired = true;
            }
        }
    }

    fired
}

/// `UIForm::UpdateKeyboard`: unless an IME control holds the keyboard, the hot keys fire, the highest group first
/// (a group is skipped once a group above it fired; after one key that is not always-fire fires, only always-fire
/// keys are tried), then Tab and Shift+Tab move the tab stop; unhandled, the keyboard goes to the capturing control
/// or, with tabbing, to the tab stop -> its result.
pub fn update_keyboard(h: &mut impl KeyboardHost) -> i32 {
    let mut result = 0;
    let mut handled = false;
    if !h.captured() || !h.captured_ime_enabled() {
        if fire_hot_keys(h) {
            handled = true;
        } else if h.tabbing() {
            if h.tab_just_pressed() && h.shift_value() != 0 {
                h.shift_tab();
                handled = true;
            } else if h.tab_just_pressed() {
                h.tab();
                handled = true;
            }
        }
    }
    if !handled {
        if h.captured() {
            result = h.captured_update();
        } else if h.tabbing() {
            result = h.tab_stop_update();
        }
    }
    result
}

/// `kKeyNone`: a hot key record's empty modifier.
pub const KEY_NONE: u32 = 0x7fff;

#[cfg(test)]
mod tests;
