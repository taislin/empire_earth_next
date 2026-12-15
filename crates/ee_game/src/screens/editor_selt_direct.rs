//! Start and address the scenario editor load worker. The scheduler owns the
//! native thread, the worker owns its inbox, and the UI holds only a queue id.

use super::editor_selt::queue::{self, Command, Inbox};
use ee_base::ts::safe;

struct Worker(usize);

impl Drop for Worker {
    fn drop(&mut self) {
        safe::thread_free(self.0);
    }
}

/// Publish the scheduler handle to the worker only after the creator has
/// configured it. The rendezvous also confirms the worker has started.
pub(crate) fn new(
    owner: &'static crate::sim_world::WorldCell,
    session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
) -> usize {
    let inbox = Inbox::new();
    let id = inbox.id();
    let (start, ready) = std::sync::mpsc::sync_channel::<Worker>(0);
    let run = move || {
        let Ok(worker) = ready.recv() else { return };
        safe::thread_set_priority(worker.0, ee_base::plat_sys::constants::PLAT_PRIORITY_ABOVE_NORMAL);
        super::editor_selt_ffi::run_worker(inbox, owner, &session);
    };
    let thread = safe::thread_spawn(Box::new(run), 0, false);
    const SOURCE: &[u8] = br"C:\EEX\Empire Earth\Scenario Editor\EEUIFScenarioEditor.cpp";
    if thread == 0 {
        ee_base::error::verify_bytes(SOURCE, 85, b"CreateThread(EESELoadThread::Main) == keseOK");
        return 0;
    }
    if safe::thread_set_priority(thread, 0) != 0 {
        ee_base::error::verify_bytes(SOURCE, 86, b"SetPriority(0) == keseOK");
    }
    safe::thread_set_name(thread, "ScenEdit");
    if start.send(Worker(thread)).is_err() {
        return 0;
    }
    id
}

pub(crate) fn post_editor(message: u32, p1: usize, p2: usize) {
    use super::editor_form::EE_SCREENS_SEFM_LOAD_THREAD;
    post(super::editor_form_ffi::active_handle(EE_SCREENS_SEFM_LOAD_THREAD), message, p1, p2);
}

/// Flush pending work before the scripted editor reads loaded names and tech trees.
pub(crate) fn drain_editor_queue() {
    use super::editor_form::EE_SCREENS_SEFM_LOAD_THREAD;
    queue::drain(super::editor_form_ffi::editor_handle(EE_SCREENS_SEFM_LOAD_THREAD));
}

pub(crate) fn post(thread: usize, message: u32, p1: usize, p2: usize) {
    let post = Command::Post { id: message, first: p1, second: p2 };
    if let Err(item) = queue::send(thread, post) {
        super::editor_selt_ffi::discard_post(thread, item);
    }
}
