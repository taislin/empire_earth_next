//! The C ABI of the scenario manager's timed-effects queue (`ee_scenario_timed_*`), called by `ee_game`.

use crate::scenario::manager::EeScenarioTimedQueue;

/// The most players a choice can list (`EEScenarioManager::ChoosePlayer`'s out buffer; the world has at most 17).
pub const EE_SCENARIO_MAX_PLAYERS: usize = 64;

/// A new, empty timed effects' queue.
pub fn ee_scenario_timed_new() -> *mut EeScenarioTimedQueue {
    Box::into_raw(Box::default())
}

/// Frees a queue of `ee_scenario_timed_new` (null: nothing).
///
/// # Safety
/// `queue` must be null or a queue of `ee_scenario_timed_new` not freed before.
pub unsafe fn ee_scenario_timed_free(queue: *mut EeScenarioTimedQueue) {
    if !queue.is_null() {
        // SAFETY: the caller's contract
        drop(unsafe { Box::from_raw(queue) });
    }
}
