//! Device polling and dispatch for the active world, under the game frame guard.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]

use ee_base::input::bindings::{EntityHandle, UiKey};
use ee_base::input::ffi::{ee_input_keyboard_modifiers, ee_input_keyboard_suspend};
use ee_base::input::hotkey::{HotKeyEvent, ScanCode};
use ee_base::input::system::{
    ee_input_keyboard_refresh_now, ee_input_keyboard_resume_now, ee_input_mouse_resume_window,
    ee_input_mouse_suspend_window, system_keyboard, system_mouse,
};

use crate::gamecpp::globals::{get, have};
use crate::gamecpp::msg_direct;

/// `kKeyControl`, `kKeyShift` (the either-side keys' scan codes).
const KEY_CONTROL: u32 = 0xe0;
const KEY_SHIFT: u32 = 0xe1;

/// The system keyboard entry, or an unbound handle before initialization.
pub(crate) fn key(code: u32) -> EntityHandle {
    EntityHandle::keyboard(ScanCode(code))
}

// ---- the mouse buttons and the keys

pub(crate) fn mouse_left_just_pressed() -> bool {
    UiKey::LeftMouse.test(HotKeyEvent::JustPressed)
}
pub(crate) fn mouse_left_down() -> bool {
    UiKey::LeftMouse.value() != 0
}
/// `UIManager::GetLMouseButton()->JustDoublePressed()`.
pub(crate) fn mouse_left_just_double_pressed() -> bool {
    UiKey::LeftMouse.test(HotKeyEvent::DoublePressed)
}
pub(crate) fn mouse_left_just_unpressed() -> bool {
    UiKey::LeftMouse.test(HotKeyEvent::JustUnpressed)
}
pub(crate) fn mouse_right_just_pressed() -> bool {
    UiKey::RightMouse.test(HotKeyEvent::JustPressed)
}
pub(crate) fn mouse_right_down() -> bool {
    UiKey::RightMouse.value() != 0
}
pub(crate) fn mouse_right_just_unpressed() -> bool {
    UiKey::RightMouse.test(HotKeyEvent::JustUnpressed)
}
pub(crate) fn key_shift_value() -> i32 {
    key(KEY_SHIFT).value()
}
pub(crate) fn uh_control_value() -> i32 {
    key(KEY_CONTROL).value()
}
pub(crate) fn key_exists(code: u32) -> bool {
    key(code).0 != 0
}
pub(crate) fn key_value(code: u32) -> bool {
    key(code).value() != 0
}
pub(crate) fn key_just_pressed(code: u32) -> bool {
    key(code).test(HotKeyEvent::JustPressed)
}
/// `gISKeyboard->GetModifierState()`.
pub(crate) fn mm_modifiers() -> u32 {
    ee_input_keyboard_modifiers(system_keyboard()) as u32
}

// ---- the devices

pub(crate) fn ui_has_keyboard() -> bool {
    !system_keyboard().is_null()
}
pub(crate) fn ui_has_mouse() -> bool {
    !system_mouse().is_null()
}
pub(crate) fn ui_has_window_and_mouse() -> bool {
    have!(gGameWindow) && have!(gMouse)
}
pub(crate) fn keyboard_refresh() {
    ee_input_keyboard_refresh_now(system_keyboard())
}
pub(crate) fn keyboard_resume() {
    ee_input_keyboard_resume_now(system_keyboard())
}
pub(crate) fn keyboard_suspend() {
    ee_input_keyboard_suspend(system_keyboard())
}
pub(crate) fn mouse_refresh() {
    msg_direct::system_mouse_refresh()
}
pub(crate) fn mouse_resume() {
    ee_input_mouse_resume_window(system_mouse())
}
pub(crate) fn mouse_suspend() {
    ee_input_mouse_suspend_window(system_mouse())
}

// ---- the game's mouse

pub(crate) fn mouse_x() -> f32 {
    msg_direct::mouse_position().x
}
pub(crate) fn mouse_y() -> f32 {
    msg_direct::mouse_position().y
}
pub(crate) fn mouse_update() {
    msg_direct::mouse_update()
}
pub(crate) fn mf_mouse_position(x: f32, y: f32) {
    msg_direct::mouse_set_position(ee_base::math::types::Ge2DPoint { x, y })
}

// ---- the UI manager, the world's lock, the rasterizer

pub(crate) fn manager_update_ui() {
    use super::ui_helpers::WorldInput::{Keyboard, Mouse};
    use super::world_stack;
    use crate::frame::FrameGuard;
    use ee_base::input::ffi::{ee_input_keyboard_should_update, ee_input_mouse_should_update};
    use ee_base::plat_ui::rect::UiPoint;

    if super::ui_objects::manager().is_some() {
        let p = msg_direct::mouse_position();
        // A model-owned drag has no captured toolkit control. Keep sampling it even on
        // frames without a device notification so movement and release are delivered.
        if crate::iced_ui::hud_model::world_capture() {
            world_stack::request_input_update();
        }
        // F9 may synchronously request a frame. Keep it outside the frame lock.
        let screenshot = !world_stack::current_form_ptr().is_null()
            && super::ui_helpers::screenshot_shortcut(&mut super::game_cpp::Ffi);
        // Keyboard callbacks can switch forms or open a dialog. Reacquire the frame
        // and read the active form again before offering the pointer.
        for pass in [Keyboard, Mouse] {
            if screenshot && pass == Keyboard {
                continue;
            }
            let _frame = FrameGuard::hold();
            let form = world_stack::current_form_ptr();
            let Some(world) = super::world_form::get(form) else { continue };
            let changed = match pass {
                Keyboard => ee_input_keyboard_should_update(system_keyboard()),
                Mouse => ee_input_mouse_should_update(system_mouse()),
            };
            if !pass.due(world_stack::top_covered(), world_stack::input_requested(), changed) {
                continue;
            }
            if pass == Mouse {
                world.update_mouse_location(UiPoint { x: p.x, y: p.y });
            }
            match world.id() {
                crate::iced_ui::FORM_MAIN_GAME => super::main_form_ffi::update_input(&world, pass),
                crate::iced_ui::FORM_SCENARIO_EDITOR => super::editor_form_ffi::update_input(&world, pass),
                _ => {}
            }
        }
        world_stack::finish_input();
        {
            let _frame = FrameGuard::hold();
            crate::iced_ui::dispatch_nav_events(super::cpp_events::dispatch_nav_event);
        }
        ee_audio::sound::menu_music::update(get!(gSoundManager) as usize);
    }
}
pub(crate) fn manager_relayout_all() {
    let (width, height) = super::world_form::window_size();
    // A covered form must also fit the window when it becomes visible again.
    for address in super::world_stack::stacked_forms() {
        if let Some(form) = super::world_form::get(core::ptr::with_exposed_provenance_mut(address)) {
            form.relayout_at(width, height);
        }
    }
}

pub(crate) fn world_write_lock() {
    crate::sim_driver::sim_host::world_lock(crate::sim_driver::host::EE_SIM_DRIVER_WRITE_LOCK)
}
pub(crate) fn world_write_unlock() {
    crate::sim_driver::sim_host::world_lock(crate::sim_driver::host::EE_SIM_DRIVER_WRITE_UNLOCK)
}
pub(crate) fn world_read_lock() {
    crate::sim_driver::sim_host::world_lock(crate::sim_driver::host::EE_SIM_DRIVER_READ_LOCK)
}
pub(crate) fn world_read_unlock() {
    crate::sim_driver::sim_host::world_lock(crate::sim_driver::host::EE_SIM_DRIVER_READ_UNLOCK)
}
pub(crate) fn rasterizer_screen_count() -> u32 {
    crate::gamecpp::rast::rast().screen_count() as u32
}
pub(crate) fn rasterizer_deactivate() -> i32 {
    crate::gamecpp::rast::rast().deactivate()
}
