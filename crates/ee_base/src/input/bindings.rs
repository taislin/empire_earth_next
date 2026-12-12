//! Shared UI input bindings. The first control, form and manager bind their keys to the system
//! devices. A left-handed mouse swaps the two logical button bindings together.

use super::ffi;
use super::hotkey::{HotKeyEvent, ScanCode};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::RwLock;

/// The shared UI keys (`UIControl`'s statics in the constructor's order: Space, Enter, Control, Alt, End, Home, the
/// arrows, Delete, Backspace, the keypad's End, Home, arrows, Del and Enter, X, C, V, Insert) by their key codes.
const CONTROL_KEYS: [u32; UiKey::Tab as usize] = [
    0x39, 0x1c, 0xe0, 0xe2, 0xcf, 0xc7, 0xcb, 0xcd, 0xc8, 0xd0, 0xd3, 0x0e, 0x4f, 0x47, 0x4b, 0x4d, 0x48, 0x50, 0x53,
    0x9c, 0x2d, 0x2e, 0x2f, 0xd2,
];

/// The first slots follow CONTROL_KEYS, followed by the form keys and the mouse bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiKey {
    Space = 0,
    Enter,
    Control,
    Alt,
    End,
    Home,
    Left,
    Right,
    Up,
    Down,
    Delete,
    BackSpace,
    NumEnd,
    NumHome,
    NumLeft,
    NumRight,
    NumUp,
    NumDown,
    NumDelete,
    NumEnter,
    Cut,
    Copy,
    Paste,
    Insert,
    Tab,
    Shift,
    LeftMouse,
    RightMouse,
    MouseWheel,
}

const COUNT: usize = UiKey::MouseWheel as usize + 1;
struct Bindings {
    slots: [usize; COUNT],
    left_handed: bool,
}

impl Bindings {
    const fn empty() -> Self {
        Self { slots: [0; COUNT], left_handed: false }
    }

    fn fetch_controls(&mut self, mut lookup: impl FnMut(ScanCode) -> usize) {
        if self.slots[UiKey::Space as usize] != 0 {
            return;
        }
        for (slot, scan) in self.slots.iter_mut().zip(CONTROL_KEYS) {
            *slot = lookup(ScanCode(scan));
        }
    }

    fn fetch_mouse(&mut self, mut lookup: impl FnMut(u32) -> usize) {
        use crate::lle_enums::ISMouseEntity as M;
        if self.slots[UiKey::LeftMouse as usize] != 0 {
            return;
        }
        for (slot, entity) in [
            (UiKey::LeftMouse, M::kMouseLeftButton),
            (UiKey::RightMouse, M::kMouseRightButton),
            (UiKey::MouseWheel, M::kMouseZAxis),
        ] {
            self.slots[slot as usize] = lookup(entity as u32);
        }
    }

    fn set_left_handed(&mut self, left: bool) {
        if self.left_handed != left {
            self.slots.swap(UiKey::LeftMouse as usize, UiKey::RightMouse as usize);
            self.left_handed = left;
        }
    }
}

static KEYS: RwLock<Bindings> = RwLock::new(Bindings::empty());

fn write() -> std::sync::RwLockWriteGuard<'static, Bindings> {
    KEYS.write().unwrap_or_else(|e| e.into_inner())
}

/// The first control looks up all shared keys in constructor order.
pub fn fetch_control_keys() {
    write().fetch_controls(|scan| ffi::binding(scan).0);
}

pub fn fetch_tab_key() {
    write().slots[UiKey::Tab as usize] = ffi::binding(ScanCode(0x0f)).0;
}

const SHIFT: ScanCode = ScanCode(crate::lle_enums::ISKeyCode::kKeyShift as u32);

pub fn fetch_shift_key() {
    write().slots[UiKey::Shift as usize] = ffi::binding(SHIFT).0;
}

/// Physics queries the live keyboard independently of any form bindings.
/// A missing keyboard or failed lookup must not end the player's Shift mode.
pub fn shift_key_up() -> bool {
    let (handle, result) = ffi::binding(SHIFT);
    result == super::devices::ERROR_OK && EntityHandle(handle).value() == 0
}

/// Look up the buttons and wheel during game startup. As in the original input
/// setup, record the saved orientation without swapping newly bound buttons.
/// Settings changes subsequently swap the logical buttons under this same lock.
pub fn initialize_mouse_buttons(left: bool) {
    let mut bindings = write();
    bindings.fetch_mouse(ffi::mouse_binding);
    bindings.left_handed = left;
}

/// A runtime change swaps the logical buttons and records the orientation under the same lock.
pub fn set_mouse_left_handed(left: bool) {
    write().set_left_handed(left);
}

pub fn key(slot: UiKey) -> usize {
    KEYS.read().unwrap_or_else(|e| e.into_inner()).slots[slot as usize]
}

/// Device table entry shared with legacy callers. Invalid or unbound handles read as released.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct EntityHandle(pub usize);

impl EntityHandle {
    pub fn keyboard(scan: ScanCode) -> Self {
        Self(ffi::binding(scan).0)
    }

    pub fn mouse(index: u32) -> Self {
        Self(ffi::mouse_binding(index))
    }

    pub fn value(self) -> i32 {
        ffi::key_value(self.0)
    }

    pub fn normalized_value(self) -> i32 {
        ffi::normalized_value(self.0)
    }

    pub fn test(self, event: HotKeyEvent) -> bool {
        ffi::key_test(self.0, event)
    }
}

impl UiKey {
    pub fn value(self) -> i32 {
        EntityHandle(key(self)).value()
    }

    pub fn normalized_value(self) -> i32 {
        EntityHandle(key(self)).normalized_value()
    }

    pub fn test(self, event: HotKeyEvent) -> bool {
        EntityHandle(key(self)).test(event)
    }
}

/// A screen may select a key or mouse axis in one call and query it in later calls.
/// Only the descriptor is cached. Values and edge transitions always read the current device.
#[derive(Default)]
pub struct CachedBinding(AtomicUsize);

impl CachedBinding {
    pub const fn empty() -> Self {
        Self(AtomicUsize::new(0))
    }

    pub fn bind_key(&self, scan: ScanCode) -> i32 {
        let (handle, result) = ffi::binding(scan);
        self.0.store(handle, Ordering::Relaxed);
        result
    }

    pub fn bind_mouse(&self, button: u32) {
        self.0.store(ffi::mouse_binding(button), Ordering::Relaxed);
    }

    pub fn clear(&self) {
        self.0.store(0, Ordering::Relaxed);
    }

    pub fn is_bound(&self) -> bool {
        self.0.load(Ordering::Relaxed) != 0
    }

    pub fn value(&self) -> i32 {
        EntityHandle(self.0.load(Ordering::Relaxed)).value()
    }

    pub fn normalized_value(&self) -> i32 {
        EntityHandle(self.0.load(Ordering::Relaxed)).normalized_value()
    }

    pub fn test(&self, event: HotKeyEvent) -> bool {
        EntityHandle(self.0.load(Ordering::Relaxed)).test(event)
    }
}

/// Keyboard actions used by the controls, including keypad alternatives and editing chords.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiKeyPress {
    Control = 0,
    Copy,
    Cut,
    Delete,
    Down,
    End,
    Enter,
    Home,
    Left,
    Paste,
    Right,
    Shift,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Query {
    Value(UiKey),
    Pressed(UiKey),
    Released(UiKey),
    NumLockOff,
}

#[cfg(not(test))]
pub fn pressed(which: UiKeyPress) -> bool {
    const VK_NUMLOCK: u32 = 0x90;
    pressed_with(which, &mut |q| match q {
        Query::Value(k) => k.value(),
        Query::Pressed(k) => i32::from(k.test(HotKeyEvent::JustPressed)),
        Query::Released(k) => i32::from(k.test(HotKeyEvent::JustUnpressed)),
        Query::NumLockOff => i32::from(crate::plat_winit::exports::PlatKeyIsToggled(VK_NUMLOCK) == 0),
    })
}

fn pressed_with(which: UiKeyPress, read: &mut impl FnMut(Query) -> i32) -> bool {
    use Query::*;
    use UiKey as K;
    use UiKeyPress as P;
    fn held(read: &mut impl FnMut(Query) -> i32, k: UiKey) -> bool {
        read(Value(k)) != 0
    }
    fn shift(read: &mut impl FnMut(Query) -> i32) -> bool {
        read(Pressed(K::Shift)) != 0 || held(read, K::Shift)
    }
    fn keypad(read: &mut impl FnMut(Query) -> i32, main: UiKey, num: UiKey) -> bool {
        held(read, main) || read(NumLockOff) != 0 && held(read, num)
    }
    match which {
        P::Control => read(Value(K::Control)) > 0,
        P::Copy => held(read, K::Control) && held(read, K::Copy),
        P::Cut => held(read, K::Control) && held(read, K::Cut) || shift(read) && held(read, K::Delete),
        P::Paste => held(read, K::Control) && held(read, K::Paste) || shift(read) && held(read, K::Insert),
        P::Delete => keypad(read, K::Delete, K::NumDelete),
        P::Down => keypad(read, K::Down, K::NumDown),
        P::End => keypad(read, K::End, K::NumEnd),
        P::Home => keypad(read, K::Home, K::NumHome),
        P::Left => keypad(read, K::Left, K::NumLeft),
        P::Right => keypad(read, K::Right, K::NumRight),
        P::Up => keypad(read, K::Up, K::NumUp),
        P::Enter => read(Released(K::Enter)) != 0 || read(Released(K::NumEnter)) != 0,
        P::Shift => shift(read),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Query::*;
    use UiKey::*;

    #[test]
    fn keys_are_fetched_once_in_the_constructors_order() {
        let mut bindings = Bindings::empty();
        let mut scans = Vec::new();
        bindings.fetch_controls(|scan| {
            scans.push(scan.0);
            scan.0 as usize
        });
        assert_eq!(
            scans,
            [57, 28, 224, 226, 207, 199, 203, 205, 200, 208, 211, 14, 79, 71, 75, 77, 72, 80, 83, 156, 45, 46, 47, 210]
        );
        assert_eq!(bindings.slots[Space as usize], 57);
        assert_eq!(bindings.slots[NumEnter as usize], 156);
        assert_eq!(bindings.slots[Insert as usize], 210);
        assert_eq!(bindings.slots[Tab as usize], 0);
        bindings.fetch_controls(|_| panic!("already bound"));
    }

    #[test]
    fn mouse_buttons_are_fetched_once_and_swapped_on_a_change() {
        let mut bindings = Bindings::empty();
        let mut lookups = Vec::new();
        bindings.fetch_mouse(|i| {
            lookups.push(i);
            100 + i as usize
        });
        assert_eq!(lookups, [3, 4, 2]);
        bindings.fetch_mouse(|_| panic!("already bound"));
        let buttons = |b: &Bindings| [LeftMouse, RightMouse, MouseWheel].map(|k| b.slots[k as usize]);
        bindings.set_left_handed(false);
        assert_eq!(buttons(&bindings), [103, 104, 102]);
        bindings.set_left_handed(true);
        assert_eq!(buttons(&bindings), [104, 103, 102]);
        bindings.set_left_handed(true);
        assert_eq!(buttons(&bindings), [104, 103, 102]);
        bindings.set_left_handed(false);
        assert_eq!(buttons(&bindings), [103, 104, 102]);
    }

    /// Each query checks the same short-circuit order as the original form calls.
    #[test]
    fn key_predicates_read_the_slots_in_the_originals_order() {
        fn check(action: UiKeyPress, replies: &[(Query, i32)], expected: bool) {
            let mut replies = replies.iter();
            let answer = pressed_with(action, &mut |q| {
                let &(want, value) = replies.next().expect("unexpected extra query");
                assert_eq!(q, want);
                value
            });
            assert_eq!(answer, expected);
            assert_eq!(replies.next(), None);
        }
        check(
            UiKeyPress::Cut,
            &[(Value(Control), 1), (Value(Cut), 0), (Pressed(Shift), 0), (Value(Shift), 1), (Value(Delete), 1)],
            true,
        );
        check(UiKeyPress::Delete, &[(Value(Delete), 0), (NumLockOff, 1), (Value(NumDelete), 1)], true);
        check(UiKeyPress::Delete, &[(Value(Delete), 0), (NumLockOff, 0)], false);
        check(UiKeyPress::Control, &[(Value(Control), -1)], false);
        check(UiKeyPress::Enter, &[(Released(Enter), 0), (Released(NumEnter), 1)], true);
        check(UiKeyPress::Shift, &[(Pressed(Shift), 1)], true);
    }
}
