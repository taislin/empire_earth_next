//! The C ABI of the Input System (`include/lle/ISKeyboard.h`, `ISMouse.h`, `ISEntity.h`; the device buffers): the two
//! system devices, the window thread's events, and the system keyboard and mouse with their entities, which the
//! game threads read. Every pointer may be NULL: a NULL keyboard, mouse or entity reads as nothing held.
//!
//! Locks: a keyboard or mouse call holds that object's lock and, inside it, its device's slot (shared) and the
//! device's own; the window thread's events take the two slots (shared) and a device's lock. `ee_input_system_init`
//! and `ee_input_system_shutdown` take one slot at a time, exclusively, and nothing else: a shutdown waits for the
//! calls that are using a device instead of freeing it under them. No call goes out to C++.

use super::devices::{modifier_state, Keyboard, Mouse, ERROR_BEYOND_END, MOUSE_ENTITY_COUNT};
use super::{handle_event, Device};
use std::ffi::CString;
use std::os::raw::c_char;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard};

/// A system device's slot: empty before `ee_input_system_init` and after `ee_input_system_shutdown`.
type Slot = RwLock<Option<Device>>;

static KEYBOARD_DEVICE: Slot = RwLock::new(None);
static MOUSE_DEVICE: Slot = RwLock::new(None);

/// The double-press delay in ms (`gDoublePressTimeDelta`, 250 by default; the keys add 200).
static DOUBLE_PRESS_DELAY: AtomicU64 = AtomicU64::new(250);

fn delay() -> u32 {
    DOUBLE_PRESS_DELAY.load(Ordering::Relaxed) as u32
}

/// The system device of a slot (`.as_ref()`: None without one), kept alive while the guard is held. The slots were
/// raw pointers once, and a shutdown on one thread freed the device a call on another thread was writing to: the
/// test binary's heap corruption (PORT_LEARNINGS "The ee_base heap corruption").
fn device(slot: &'static Slot) -> RwLockReadGuard<'static, Option<Device>> {
    slot.read().unwrap_or_else(|e| e.into_inner())
}

/// The system keyboard (`ISKeyboard`; C++ holds a pointer to this static as `gISKeyboard`).
pub struct EeInputKeyboard {
    state: Mutex<Option<Keyboard>>,
}

/// The system mouse (`ISMouse`, `gISMouse`).
pub struct EeInputMouse {
    state: Mutex<Option<Mouse>>,
}

/// An input entity (`ISEntity`): a keyboard index (a key by `DIK_*` scan code, 0xe0..0xe2 the either-side keys) or a
/// mouse index (0..2 the axes, 3..6 the buttons). The records never change; the state is the device's.
pub struct EeInputEntity {
    mouse: bool,
    index: u16,
}

static SYSTEM_KEYBOARD: EeInputKeyboard = EeInputKeyboard { state: Mutex::new(None) };
static SYSTEM_MOUSE: EeInputMouse = EeInputMouse { state: Mutex::new(None) };

const fn key_entities() -> [EeInputEntity; 256] {
    let mut out = [const { EeInputEntity { mouse: false, index: 0 } }; 256];
    let mut i = 0;
    while i < 256 {
        out[i].index = i as u16;
        i += 1;
    }
    out
}
static KEY_ENTITIES: [EeInputEntity; 256] = key_entities();
static MOUSE_ENTITIES: [EeInputEntity; MOUSE_ENTITY_COUNT] = [
    EeInputEntity { mouse: true, index: 0 },
    EeInputEntity { mouse: true, index: 1 },
    EeInputEntity { mouse: true, index: 2 },
    EeInputEntity { mouse: true, index: 3 },
    EeInputEntity { mouse: true, index: 4 },
    EeInputEntity { mouse: true, index: 5 },
    EeInputEntity { mouse: true, index: 6 },
];

/// Serialises the tests that use the system devices, keyboard and mouse (one set a process, as in the game): this
/// file's and system.rs's. Without it each created, replaced and shut down what the other was reading.
#[cfg(test)]
pub(crate) fn test_system() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn keyboard_lock() -> MutexGuard<'static, Option<Keyboard>> {
    SYSTEM_KEYBOARD.state.lock().unwrap_or_else(|e| e.into_inner())
}

fn mouse_lock() -> MutexGuard<'static, Option<Mouse>> {
    SYSTEM_MOUSE.state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Creates the system keyboard's and mouse's devices (`ISInitialize`); a second call keeps the first ones.
pub fn ee_input_system_init() {
    for slot in [&KEYBOARD_DEVICE, &MOUSE_DEVICE] {
        slot.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Device::new);
    }
}

/// Destroys both system devices (`ISShutdown`, after the keyboard and the mouse that read them). A call that is
/// using a device on another thread (the window thread inside `ee_input_handle_event`) finishes first.
pub fn ee_input_system_shutdown() {
    for slot in [&KEYBOARD_DEVICE, &MOUSE_DEVICE] {
        let old = slot.write().unwrap_or_else(|e| e.into_inner()).take();
        drop(old); // outside the slot's lock
    }
}

/// `ISHandleEvent`: a window event's type and the fields the Input System reads (the key's scan code, the mouse's
/// motion, button and wheel; only those of the event's type are used).
pub fn ee_input_handle_event(kind: u32, scan_code: u32, dx: i32, dy: i32, button: u32, wheel: f32) {
    let (keyboard, mouse) = (device(&KEYBOARD_DEVICE), device(&MOUSE_DEVICE));
    handle_event(keyboard.as_ref(), mouse.as_ref(), kind, scan_code, dx, dy, button, wheel);
}

/// `ISSetDoublePressTimeDelta` (and `ISInitialize`'s delay): the longest time between two presses of a double press.
pub fn ee_input_set_double_press_delay(delay_ms: u32) {
    DOUBLE_PRESS_DELAY.store(delay_ms as u64, Ordering::Relaxed);
}

/// `ISKeyboard::ComputeModifierState`: a scan code's modifier bit (1 Shift, 2 Control, 4 Alt).
pub fn ee_input_modifier_state(key: u32) -> u32 {
    modifier_state(key)
}

// ---- the keyboard

/// Creates the system keyboard on the system device (`ISKeyboard`'s constructor; `time` is `TMGetTime`): `names`
/// holds one UTF-8 name per key code, or `None` for the English table. A second call replaces it.
pub(crate) fn keyboard_create(names: Option<&[CString]>, time: u32) -> *const EeInputKeyboard {
    let k = Keyboard::new(names, device(&KEYBOARD_DEVICE).as_ref(), time, delay());
    *keyboard_lock() = Some(k);
    &SYSTEM_KEYBOARD
}

/// Destroys the system keyboard (its entities read as released from now on).
pub fn ee_input_keyboard_destroy(_k: *const EeInputKeyboard) {
    *keyboard_lock() = None;
}

/// `GetEntity`: the entity at a scan code into `*out` (NULL for a code without a key) -> 0, or 0xa past 255.
///
/// # Safety
/// `out` is valid.
pub unsafe fn ee_input_keyboard_entity(k: *const EeInputKeyboard, index: u32, out: *mut *const EeInputEntity) -> i32 {
    let g = keyboard_lock();
    let (result, present) = match (k.is_null(), g.as_ref()) {
        (false, Some(kb)) => kb.entity(index),
        _ => (ERROR_BEYOND_END, false),
    };
    *out = if present { &KEY_ENTITIES[index as usize] } else { ptr::null() };
    result
}

/// The system keyboard's modifier state (`gISKeyboard->GetModifierState()`, for the game's Rust callers): 0
/// without a keyboard.
pub fn keyboard_modifiers() -> u32 {
    keyboard_lock().as_ref().map_or(0, |kb| kb.modifiers())
}

/// `GetModifierState`: the modifiers held (1 Shift, 2 Control, 4 Alt).
pub fn ee_input_keyboard_modifiers(k: *const EeInputKeyboard) -> u32 {
    if k.is_null() {
        return 0;
    }
    keyboard_lock().as_ref().map_or(0, |kb| kb.modifiers())
}

/// `GetShouldUpdate`: events were read, or a key is or was held.
pub fn ee_input_keyboard_should_update(k: *const EeInputKeyboard) -> bool {
    !k.is_null() && keyboard_lock().as_ref().is_some_and(|kb| kb.should_update())
}

/// `Refresh` (`time` is `TMGetTime`).
pub fn ee_input_keyboard_refresh(k: *const EeInputKeyboard, time: u32) {
    if let (false, Some(kb)) = (k.is_null(), keyboard_lock().as_mut()) {
        kb.refresh(device(&KEYBOARD_DEVICE).as_ref(), time, delay());
    }
}

/// `Resume`: the device acquired and the whole state read again.
pub fn ee_input_keyboard_resume(k: *const EeInputKeyboard, time: u32) {
    if let (false, Some(kb)) = (k.is_null(), keyboard_lock().as_mut()) {
        kb.resume(device(&KEYBOARD_DEVICE).as_ref(), time, delay());
    }
}

/// `Suspend`: the device's events no longer buffered.
pub fn ee_input_keyboard_suspend(k: *const EeInputKeyboard) {
    if let (false, Some(kb)) = (k.is_null(), keyboard_lock().as_mut()) {
        kb.suspend(device(&KEYBOARD_DEVICE).as_ref());
    }
}

// ---- the mouse

/// Creates the system mouse on the system device (`ISMouse`'s constructor, without the window's relative mode, which
/// C++ sets). A second call replaces it.
pub fn ee_input_mouse_create() -> *const EeInputMouse {
    let m = Mouse::new(device(&MOUSE_DEVICE).as_ref());
    *mouse_lock() = Some(m);
    &SYSTEM_MOUSE
}

/// Destroys the system mouse.
pub fn ee_input_mouse_destroy(_m: *const EeInputMouse) {
    *mouse_lock() = None;
}

/// `GetEntity`: the axis or button at an index into `*out` -> 0, or 0xa (and NULL) past 6.
///
/// # Safety
/// `out` is valid.
pub unsafe fn ee_input_mouse_entity(m: *const EeInputMouse, index: u32, out: *mut *const EeInputEntity) -> i32 {
    let live = !m.is_null() && mouse_lock().is_some();
    let (result, present) = if live { Mouse::entity(index) } else { (ERROR_BEYOND_END, false) };
    *out = if present { &MOUSE_ENTITIES[index as usize] } else { ptr::null() };
    result
}

/// `GetShouldUpdate`: events were read, a button changed or the mouse moved.
pub fn ee_input_mouse_should_update(m: *const EeInputMouse) -> bool {
    !m.is_null() && mouse_lock().as_ref().is_some_and(|ms| ms.should_update())
}

/// `Refresh` (`time` is `TMGetTime`).
pub fn ee_input_mouse_refresh(m: *const EeInputMouse, time: u32) {
    if let (false, Some(ms)) = (m.is_null(), mouse_lock().as_mut()) {
        ms.refresh(device(&MOUSE_DEVICE).as_ref(), time, delay());
    }
}

/// `RefreshXY`: the motion since the last read.
pub fn ee_input_mouse_refresh_xy(m: *const EeInputMouse) {
    if let (false, Some(ms)) = (m.is_null(), mouse_lock().as_mut()) {
        ms.refresh_xy(device(&MOUSE_DEVICE).as_ref());
    }
}

/// `Resume`: the device acquired and the state read again (C++ puts the window's pointer in relative mode first).
pub fn ee_input_mouse_resume(m: *const EeInputMouse) {
    if let (false, Some(ms)) = (m.is_null(), mouse_lock().as_mut()) {
        ms.resume(device(&MOUSE_DEVICE).as_ref());
    }
}

/// `Suspend` (C++ takes the window's pointer out of relative mode after it).
pub fn ee_input_mouse_suspend(m: *const EeInputMouse) {
    if let (false, Some(ms)) = (m.is_null(), mouse_lock().as_mut()) {
        ms.suspend(device(&MOUSE_DEVICE).as_ref());
    }
}

/// `SetUseBufferedMovement`: false keeps the motion at zero.
pub fn ee_input_mouse_set_use_buffered_movement(m: *const EeInputMouse, used: bool) {
    if let (false, Some(ms)) = (m.is_null(), mouse_lock().as_mut()) {
        ms.set_use_buffered_movement(used);
    }
}

// ---- the entities

/// An entity's reading on the live keyboard or mouse (the default for NULL or a destroyed device).
fn read<T: Default>(
    e: *const EeInputEntity,
    key: impl Fn(&Keyboard, usize) -> T,
    button: impl Fn(&Mouse, usize) -> T,
) -> T {
    // SAFETY: entity pointers come from KEY_ENTITIES / MOUSE_ENTITIES (statics) or are NULL.
    let Some(e) = (unsafe { e.as_ref() }) else { return T::default() };
    let i = e.index as usize;
    if e.mouse {
        mouse_lock().as_ref().map(|m| button(m, i)).unwrap_or_default()
    } else {
        keyboard_lock().as_ref().map(|k| key(k, i)).unwrap_or_default()
    }
}

/// `GetValue`: a key or button 1 held, 0 not; an axis its motion since the last refresh.
pub fn ee_input_entity_value(e: *const EeInputEntity) -> i32 {
    read(e, |k, i| k.value(i), |m, i| m.value(i))
}

/// `GetNormalizedValue`: a key or button 0x7fff held; an axis its motion over its granularity (the wheel in notches).
pub fn ee_input_entity_normalized_value(e: *const EeInputEntity) -> i32 {
    read(e, |k, i| k.normalized_value(i), |m, i| m.normalized_value(i))
}

/// `JustPressed`: pressed since the last refresh.
pub fn ee_input_entity_just_pressed(e: *const EeInputEntity) -> bool {
    read(e, |k, i| k.just_pressed(i), |m, i| m.pressed_amount(i) > 0)
}

/// `JustUnpressed`: released since the last refresh.
pub fn ee_input_entity_just_unpressed(e: *const EeInputEntity) -> bool {
    read(e, |k, i| k.just_unpressed(i), |m, i| m.unpressed_amount(i) > 0)
}

/// `JustDoublePressed`: the press of the last refresh was a double press.
pub fn ee_input_entity_just_double_pressed(e: *const EeInputEntity) -> bool {
    read(e, |k, i| k.just_double_pressed(i), |m, i| m.just_double_pressed(i))
}

/// `GetIndex`: a key's scan code (a mouse entity's index).
///
/// # Safety
/// `e` is NULL or an entity from `ee_input_keyboard_entity` / `ee_input_mouse_entity`.
pub unsafe fn ee_input_entity_index(e: *const EeInputEntity) -> u32 {
    e.as_ref().map_or(0, |e| e.index as u32)
}

/// `GetName`: the entity's UTF-8 name ("A key", "SHIFT key (left) and SHIFT key (right)", "Left button"), valid while
/// its keyboard lives; "" for NULL.
///
/// # Safety
/// As `ee_input_entity_index`.
pub unsafe fn ee_input_entity_name(e: *const EeInputEntity) -> *const c_char {
    let Some(e) = e.as_ref() else { return c"".as_ptr() };
    if e.mouse {
        return Mouse::name(e.index as usize).unwrap_or(c"").as_ptr();
    }
    // the name's bytes live in the keyboard's heap, not in the guard: valid until the keyboard is destroyed
    keyboard_lock().as_ref().and_then(|k| k.name(e.index as usize)).map_or(c"".as_ptr(), |n| n.as_ptr())
}

#[cfg(test)]
mod tests {
    use super::super::devices::{KeyKind, ERROR_OK};
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn system_keyboard_and_mouse_through_the_c_abi() {
        let _guard = test_system();
        ee_input_system_init();
        let k = keyboard_create(None, 0);
        let m = ee_input_mouse_create();
        assert_eq!(keyboard_lock().as_ref().map(|kb| kb.kind(0xe1)), Some(KeyKind::Extended(0x2a, 0x36)));
        let mut shift: *const EeInputEntity = ptr::null();
        let mut none: *const EeInputEntity = &KEY_ENTITIES[0];
        unsafe {
            assert_eq!(ee_input_keyboard_entity(k, 0xe1, &mut shift), ERROR_OK);
            assert_eq!(ee_input_keyboard_entity(k, 0, &mut none), ERROR_OK);
            assert!(none.is_null());
            assert_eq!(ee_input_keyboard_entity(k, 300, &mut none), ERROR_BEYOND_END);
            let name = CStr::from_ptr(ee_input_entity_name(shift));
            assert_eq!(name.to_str().unwrap(), "SHIFT key (left) and SHIFT key (right)");
            ee_input_keyboard_resume(k, 0);
            ee_input_handle_event(super::super::event::KEY_DOWN, 0x36, 0, 0, 0, 0.0);
            ee_input_keyboard_refresh(k, 10);
            assert!(ee_input_entity_just_pressed(shift) && ee_input_entity_value(shift) == 1);
            assert_eq!(ee_input_keyboard_modifiers(k), 1);
            assert!(ee_input_keyboard_should_update(k));
            // a NULL entity reads as released
            assert!(!ee_input_entity_just_pressed(ptr::null()) && ee_input_entity_value(ptr::null()) == 0);

            let mut left: *const EeInputEntity = ptr::null();
            assert_eq!(ee_input_mouse_entity(m, 3, &mut left), ERROR_OK);
            ee_input_mouse_resume(m);
            ee_input_handle_event(super::super::event::MOUSE_DOWN, 0, 0, 0, 1, 0.0);
            ee_input_mouse_refresh(m, 10);
            assert!(ee_input_entity_just_pressed(left) && ee_input_entity_index(left) == 3);
            let name = CStr::from_ptr(ee_input_entity_name(left));
            assert_eq!(name.to_str().unwrap(), "Left button");
        }

        ee_input_mouse_suspend(m);
        ee_input_mouse_destroy(m);
        ee_input_keyboard_suspend(k);
        ee_input_keyboard_destroy(k);
        ee_input_system_shutdown();
        assert_eq!(ee_input_entity_value(shift), 0);
    }
}
