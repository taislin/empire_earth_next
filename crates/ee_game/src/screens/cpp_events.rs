//! The game UI's last C++ event classes as screen-event codes (UI lane round 16): `EEUIELoadUnit`,
//! `EEUIEMGHotKeyStatusButton`, `EEUIEProcessTimerExpired` and `EEUIEndCinematicModeEvent` are `EEScreenEvent`s
//! carrying two arguments (ee/EEScreenEvent.h); their ProcessEvent bodies are here over one-statement shims.

use crate::screens::game_cpp::Cpp;
use crate::screens::main_group_calls;

/// `EEUIELoadUnit` (the main game form's debug unit reload): the unit hack of the form it runs on loads.
pub const EE_SCREENS_EV_LOAD_UNIT: u32 = 0x7e00_0002;
/// `EEUIEMGHotKeyStatusButton`: a the HUD command slot, b 1 pressed, 0 released.
pub const EE_SCREENS_EV_HOT_KEY: u32 = 0x7e00_0003;
/// `EEUIEProcessTimerExpired` (posted by `EEMCivTimerExpired::Execute`): `EEProcessTimerExpired`.
pub const EE_SCREENS_EV_TIMER_EXPIRED: u32 = 0x7e00_0004;
/// `EEUIEndCinematicModeEvent`: the cinematic ended at its saved end time.
pub const EE_SCREENS_EV_END_CINEMATIC: u32 = 0x7e00_0005;

/// The event `event` (its arguments a and b) on `form`: its result, `None` for a code that is not one of these.
pub(crate) fn event_args<C: Cpp>(c: &mut C, event: u32, a: usize, b: usize, form: usize) -> Option<i32> {
    Some(match event {
        EE_SCREENS_EV_LOAD_UNIT => {
            c.ev_load_unit(form);
            0
        }
        EE_SCREENS_EV_HOT_KEY => {
            main_group_calls::hot_key_event(c, a, b != 0);
            0
        }
        EE_SCREENS_EV_TIMER_EXPIRED => c.ev_timer_expired(),
        EE_SCREENS_EV_END_CINEMATIC => {
            c.ev_end_cinematic();
            0
        }
        _ => return None,
    })
}

use crate::screens::editor_events::SeeEventRef;
use crate::screens::game_event::{event_new, Event};
use core::ffi::c_void;

#[derive(Debug)]
struct ScreenEvent {
    code: u32,
    args: [usize; 2],
}

pub(crate) fn screen_event(code: u32, a: usize, b: usize) -> *mut c_void {
    if code == 0 {
        return core::ptr::null_mut();
    }
    event_new(3, code, ScreenEvent { code, args: [a, b] })
}

/// Dispatch a model-backed screen event without allocating a native event.
#[cfg(not(test))]
pub(crate) fn dispatch_nav_event(code: u32) {
    let event = ScreenEvent { code, args: [0; 2] };
    // SAFETY: model-backed screens handle events without a native form or control.
    unsafe { event.process(core::ptr::null_mut(), core::ptr::null_mut()) };
}

impl Event for ScreenEvent {
    unsafe fn process(&self, form: *mut c_void, entity: *mut c_void) -> i32 {
        #[cfg(not(test))]
        {
            let [a, b] = self.args;
            match event_args(&mut crate::screens::game_cpp::Ffi, self.code, a, b, form as usize) {
                Some(result) => result,
                // SAFETY: the host supplies the live form and entity.
                None => unsafe { crate::screens::menus_ffi::ee_screens_event(self.code, form, entity) },
            }
        }
        #[cfg(test)]
        {
            let _ = (self.code, self.args, form, entity);
            0
        }
    }
}

#[derive(Debug)]
pub(crate) struct ScenarioEvent(pub(crate) Option<SeeEventRef>);

impl Event for ScenarioEvent {
    unsafe fn process(&self, _: *mut c_void, entity: *mut c_void) -> i32 {
        #[cfg(not(test))]
        if let Some(event) = &self.0 {
            return crate::screens::editor_whole_ffi::ee_screens_see_process(event, entity);
        }
        #[cfg(test)]
        let _ = (&self.0, entity);
        0
    }
}

#[cfg(not(test))]
impl Drop for ScenarioEvent {
    fn drop(&mut self) {
        if let Some(event) = &self.0 {
            crate::screens::editor_whole_ffi::ee_screens_see_free(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn a_screen_event_owns_its_arguments_and_zero_has_no_event() {
        assert!(screen_event(0, 10, 1).is_null());
        let raw = screen_event(EE_SCREENS_EV_HOT_KEY, 10, 1);
        // SAFETY: the constructor gives us the only reference, released after the assertions.
        unsafe {
            // Read the two diagnostic words exactly as presentation_bridge.c does.
            assert_eq!(raw.cast::<u8>().add(0x14).cast::<u32>().read_unaligned(), 3);
            assert_eq!(raw.cast::<u8>().add(0x18).cast::<u32>().read_unaligned(), EE_SCREENS_EV_HOT_KEY);
            let fields = &*raw.cast::<crate::screens::game_event::Record>();
            let event = fields.handler::<ScreenEvent>().unwrap();
            assert_eq!(event.code, EE_SCREENS_EV_HOT_KEY);
            assert_eq!(event.args, [10, 1]);
            assert!(fields.handler::<ScenarioEvent>().is_none());
            ee_base::util::refcount::release(raw);
        }
    }

    #[test]
    fn the_events() {
        let mut f = Fake::default();
        f.answer("ev_timer_expired", &[3]);
        assert_eq!(event_args(&mut f, EE_SCREENS_EV_LOAD_UNIT, 0, 0, 9), Some(0));
        assert_eq!(event_args(&mut f, EE_SCREENS_EV_TIMER_EXPIRED, 0, 0, 9), Some(3));
        assert_eq!(event_args(&mut f, EE_SCREENS_EV_END_CINEMATIC, 0, 0, 9), Some(0));
        assert_eq!(event_args(&mut f, 0x1234, 0, 0, 9), None);
        assert_eq!(f.calls(), "ev_load_unit(9)\nev_timer_expired()\nev_end_cinematic()");
        // a hot key: pressed (the saved groups' state reset), released; no button: nothing
        let mut f = Fake::default();
        event_args(&mut f, EE_SCREENS_EV_HOT_KEY, 7, 1, 9);
        assert_eq!(f.calls(), "mg_saved_groups_reset()");
        let mut f = Fake::default();
        event_args(&mut f, EE_SCREENS_EV_HOT_KEY, 0, 1, 9);
        assert_eq!(f.calls(), "");
    }
}
