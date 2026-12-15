//! The C ABI of the Input System (`include/lle/ISKeyboard.h`, `ISMouse.h`, `ISEntity.h`; the device buffers): the two
//! system devices, the window thread's events, and the system keyboard and mouse with their entities, which the
//! game threads read. Every pointer may be NULL: a NULL keyboard, mouse or entity reads as nothing held.
//!
//! Locks: a keyboard or mouse call holds that object's lock and, inside it, its device's slot (shared) and the
//! device's own; the window thread's events take the two slots (shared) and a device's lock. `ee_input_system_init`
//! and `ee_input_system_shutdown` take one slot at a time, exclusively, and nothing else: a shutdown waits for the
//! calls that are using a device instead of freeing it under them. No call goes out to C++.

use super::devices::{Keyboard, Mouse, ERROR_BEYOND_END, MOUSE_ENTITY_COUNT};
use super::{handle_event, Device};
use std::ffi::CString;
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
struct DeviceEntry {
    mouse: bool,
    index: u16,
}

static SYSTEM_KEYBOARD: EeInputKeyboard = EeInputKeyboard { state: Mutex::new(None) };
static SYSTEM_MOUSE: EeInputMouse = EeInputMouse { state: Mutex::new(None) };

const fn entries<const N: usize>(mouse: bool) -> [DeviceEntry; N] {
    let mut out = [const { DeviceEntry { mouse: false, index: 0 } }; N];
    let mut i = 0;
    while i < N {
        out[i] = DeviceEntry { mouse, index: i as u16 };
        i += 1;
    }
    out
}
static KEY_ENTITIES: [DeviceEntry; 256] = entries(false);
static MOUSE_ENTITIES: [DeviceEntry; MOUSE_ENTITY_COUNT] = entries(true);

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

fn keyboard_entity(active: bool, index: u32) -> (Option<&'static DeviceEntry>, i32) {
    let g = keyboard_lock();
    let (result, present) = match (active, g.as_ref()) {
        (true, Some(kb)) => kb.entity(index),
        _ => (ERROR_BEYOND_END, false),
    };
    (present.then(|| &KEY_ENTITIES[index as usize]), result)
}

/// Resolve a shortcut scan code and preserve the device lookup status for database loading.
pub fn binding(scan: super::hotkey::ScanCode) -> (usize, i32) {
    let (entity, result) = keyboard_entity(!super::system::system_keyboard().is_null(), scan.0);
    (entity.map_or(0, |e| ptr::from_ref(e).addr()), result)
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

fn mouse_entity(active: bool, index: u32) -> (Option<&'static DeviceEntry>, i32) {
    let live = active && mouse_lock().is_some();
    let (result, present) = if live { Mouse::entity(index) } else { (ERROR_BEYOND_END, false) };
    (present.then(|| &MOUSE_ENTITIES[index as usize]), result)
}

/// The live mouse's logical entity handle, or zero if the button is unavailable.
pub(super) fn mouse_binding(index: u32) -> usize {
    mouse_entity(!super::system::system_mouse().is_null(), index).0.map_or(0, |e| ptr::from_ref(e).addr())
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

/// Only the two static device arrays issue entity handles. Resolve the handle to a borrowed
/// record without following the caller's address, including for an absent or unaligned handle.
fn entity(handle: usize) -> Option<&'static DeviceEntry> {
    fn find(entries: &'static [DeviceEntry], handle: usize) -> Option<&'static DeviceEntry> {
        let offset = handle.checked_sub(entries.as_ptr().addr())?;
        let entry = entries.get(offset / size_of::<DeviceEntry>())?;
        (ptr::from_ref(entry).addr() == handle).then_some(entry)
    }
    find(&KEY_ENTITIES, handle).or_else(|| find(&MOUSE_ENTITIES, handle))
}

fn entity_name(keyboard: Option<&Keyboard>, handle: usize) -> Option<&[u8]> {
    let e = entity(handle)?;
    let index = usize::from(e.index);
    let name = if e.mouse { Mouse::name(index) } else { keyboard?.name(index) }?;
    Some(name.to_bytes())
}

/// Copy the complete label under one keyboard lock. Keyboard replacement cannot invalidate a name mid-copy.
pub fn shortcut_name(modifiers: [usize; 3], key: usize) -> Vec<u8> {
    let keyboard = keyboard_lock();
    let name = |handle| entity_name(keyboard.as_ref(), handle);
    super::hotkey::hot_key_name(modifiers.map(name), name(key).unwrap_or_default())
}

/// An entity's reading on the live keyboard or mouse (the default for NULL or a destroyed device).
fn read<T: Default>(handle: usize, key: impl Fn(&Keyboard, usize) -> T, button: impl Fn(&Mouse, usize) -> T) -> T {
    let Some(e) = entity(handle) else { return T::default() };
    let i = e.index as usize;
    if e.mouse {
        mouse_lock().as_ref().map(|m| button(m, i)).unwrap_or_default()
    } else {
        keyboard_lock().as_ref().map(|k| key(k, i)).unwrap_or_default()
    }
}

/// `GetValue`: a key or button 1 held, 0 not; an axis its motion since the last refresh.
pub(super) fn key_value(handle: usize) -> i32 {
    read(handle, |k, i| k.value(i), |m, i| m.value(i))
}

/// `GetNormalizedValue`: a key or button 0x7fff held; an axis its motion over its granularity (the wheel in notches).
pub(super) fn normalized_value(handle: usize) -> i32 {
    read(handle, |k, i| k.normalized_value(i), |m, i| m.normalized_value(i))
}

pub(super) fn key_test(handle: usize, event: super::hotkey::HotKeyEvent) -> bool {
    use super::hotkey::HotKeyEvent::*;
    match event {
        Pressed => key_value(handle) > 0,
        JustPressed => read(handle, |k, i| k.just_pressed(i), |m, i| m.pressed_amount(i) > 0),
        JustUnpressed => read(handle, |k, i| k.just_unpressed(i), |m, i| m.unpressed_amount(i) > 0),
        DoublePressed => read(handle, |k, i| k.just_double_pressed(i), |m, i| m.just_double_pressed(i)),
    }
}

/// A key's scan code or a mouse entity's index. Absent entities have index zero.
pub fn key_index(handle: usize) -> super::hotkey::ScanCode {
    super::hotkey::ScanCode(entity(handle).map_or(0, |e| u32::from(e.index)))
}

#[cfg(test)]
#[path = "ffi_tests.rs"]
mod tests;
