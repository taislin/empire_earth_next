//! The manager's cinematics and dialog round trips (the scenario editor lane's round 3, from EEScenarioManager.cpp):
//! `EndCinematic`, `StartCinematic`, `ExitCinematic`, the round's shown message, hidden messages and human test, the
//! dropped messages, `ApplyPendingEffects`, `Prepare`'s and the destructor's media unload, `ReplaceUnit`; over the
//! game calls run in the original order, outside manager borrows.
use crate::scenario::ftol;
use crate::scenario::round::{ManagerState, TRIGGER_INTERVAL};
pub trait Cinematic: ManagerState {
    fn in_cinematic(&mut self) -> bool;
    fn set_in_cinematic(&mut self, enabled: bool);
    fn latency(&mut self, ms: u32);
    fn trigger_count(&mut self) -> usize;
    fn trigger(&mut self, index: usize) -> Option<crate::ids::ScenarioElementId>;
    fn edit_trigger(
        &mut self,
        id: crate::ids::ScenarioElementId,
        edit: impl FnOnce(&mut crate::scenario::fields::EeScenarioTriggerFields),
    );
    fn post_hide(&mut self);
    fn message_count(&mut self) -> usize;
    fn message_cinematic(&mut self, index: usize) -> bool;
    fn message_erase(&mut self, index: usize);
    fn num_players(&mut self) -> u32;
    fn delay_wonders(&mut self, index: u32, elapsed: i32);
    fn letterbox_out(&mut self);
    fn restore_camera(&mut self);
    fn restore_game_speed(&mut self);
    fn form_ui_state(&mut self, state: u32);
    fn form_cursor_lock(&mut self, lock: bool);
    fn mouse_pointer(&mut self, cursor: i32);
    fn mouse_center(&mut self);
    fn fade_in(&mut self);
    fn stop_sounds(&mut self);
    fn save_game_speed(&mut self);
    fn close_main_form(&mut self);
    fn save_camera(&mut self);
    fn unselect(&mut self, index: u32);
    fn copy_selection(&mut self, index: u32);
    fn letterbox_in(&mut self);
    fn pending_count(&mut self) -> usize;
    fn execute_pending(&mut self, index: usize);
    fn object_count(&mut self) -> usize;
    fn replace_object_unit(&mut self, index: usize, old: i32, new: i32);
    fn message_voiced(&mut self, index: usize) -> bool;
    fn post_dialog(&mut self, index: usize);
    fn message_scroll(&mut self, index: usize) -> Option<i32>;
    fn move_dialog(&mut self, index: usize, facing: bool);
}
pub trait Media: ManagerState {
    fn media_count(&mut self) -> usize;
    fn media_unload(&mut self, index: usize);
    fn media_clear(&mut self);
}
const CINEMATIC_DELAY: i32 = 3000;

/// `EESMDropMessages`: the dialog messages of a cinematic (`cinematic`) or the others dropped, the last first.
fn drop_messages<H: Cinematic>(h: &mut H, cinematic: bool) {
    for j in (0..h.message_count()).rev() {
        if h.message_cinematic(j) == cinematic {
            h.message_erase(j);
        }
    }
}
/// `EEScenarioManager::EndCinematic`: the other timed effects and trigger timers delayed by the cinematic's length
/// and 3 s, its unrun effects and dialog messages dropped, the wonder timers delayed and the camera StartCinematic
/// saved restored.
pub fn end_cinematic<H: Cinematic>(h: &mut H) {
    let elapsed = h.fields(|f| f.mTime - f.mCinematicStartTime);
    if !h.in_cinematic() || h.fields(|f| f.mIsEndingCinematic) {
        return;
    }
    h.latency(100);
    let shift = ftol(elapsed).wrapping_add(CINEMATIC_DELAY);
    h.queue(|q| q.end_cinematic(shift));
    let triggers = h.trigger_count();
    for t in 0..triggers {
        if let Some(tid) = h.trigger(t) {
            h.edit_trigger(tid, |f| {
                if !f.mIsInCinematic && f.mConditionDuration > 0 {
                    f.mConditionStartTime =
                        f.mConditionStartTime.wrapping_add(ftol(elapsed) as u32).wrapping_add(CINEMATIC_DELAY as u32);
                }
            });
        }
    }
    h.post_hide();
    drop_messages(h, true);
    let players = h.num_players();
    for i in 0..players {
        h.delay_wonders(i, ftol(elapsed));
    }
    h.fields(|f| f.mCinematicStartTime = 0.0);
    h.letterbox_out();
    h.fields(|f| f.mIsEndingCinematic = true);
    h.restore_camera();
}
/// `EEScenarioManager::ExitCinematic`: once the end's letterbox is gone, the game speed, the main game form and the
/// mouse back, faded in, the one-shot sounds stopped.
pub fn exit_cinematic<H: Cinematic>(h: &mut H) {
    h.set_in_cinematic(false);
    h.restore_game_speed();
    h.form_ui_state(0);
    h.form_cursor_lock(false);
    h.mouse_pointer(0);
    h.mouse_center();
    h.fade_in();
    h.stop_sounds();
}

/// `EEScenarioManager::StartCinematic`: the game speed and camera saved, the main game form closed, the cursor
/// locked, every player's units unselected, the non-cinematic dialog messages dropped, the screen letterboxed.
pub fn start_cinematic<H: Cinematic>(h: &mut H) {
    if h.in_cinematic() {
        return;
    }
    h.latency(300);
    h.fields(|f| f.mCinematicStartTime = f.mTime);
    h.set_in_cinematic(true);
    h.save_game_speed();
    h.close_main_form();
    h.stop_sounds();
    h.save_camera();
    h.form_ui_state(0x11);
    h.form_cursor_lock(true);
    h.mouse_pointer(6);
    let players = h.num_players();
    for i in 1..players {
        h.unselect(i);
        h.copy_selection(i);
    }
    h.post_hide();
    drop_messages(h, false);
    h.letterbox_in();
}

/// `EEScenarioManager::ApplyPendingEffects`: every pending effect of a loaded game run again, the triggers evaluated
/// on the next tick, new pending effects recorded from now on.
pub fn apply_pending<H: Cinematic>(h: &mut H) {
    h.fields(|f| f.mTriggerTimer = TRIGGER_INTERVAL);
    let count = h.pending_count();
    for i in 0..count {
        h.execute_pending(i);
    }
    h.fields(|f| f.mB234 = false);
}

/// Prepare also clears the list. Destruction only unloads its resources.
pub fn unload_media<H: Media>(h: &mut H, prepare: bool) {
    let count = h.media_count();
    for i in 0..count {
        h.media_unload(i);
    }
    if prepare {
        h.media_clear();
    }
}

/// `EEScenarioManager::ReplaceUnit`: a unit id replaced in every object.
pub fn replace_unit<H: Cinematic>(h: &mut H, old: i32, new: i32) {
    let count = h.object_count();
    for i in 0..count {
        h.replace_object_unit(i, old, new);
    }
}

pub fn show_message<H: Cinematic>(h: &mut H, index: usize) {
    if h.message_voiced(index) {
        h.stop_sounds()
    }
    h.post_dialog(index);
    if let Some(speed) = h.message_scroll(index).filter(|s| *s >= 0) {
        h.move_dialog(index, speed == 0)
    }
    h.message_erase(index);
}
pub fn hide_messages<H: Cinematic>(h: &mut H) {
    h.post_hide();
    h.stop_sounds();
}
/// Resolve only published slots, validating handles in the same player arena throughout the scan.
pub(super) fn human_playing(world: &crate::World, view: crate::world::WorldView<'_>) -> bool {
    (0..view.num_players() as u32).any(|index| {
        view.player(index as usize)
            .and_then(|slot| world.player_by_handle(slot.handle()))
            .is_some_and(|player| player.is_human() && !player.rts.mObserverMode)
    })
}
#[cfg(test)]
#[path = "cinematic_tests.rs"]
mod tests;
