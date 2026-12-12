//! The lobby owns one UI queue from open to close, across run, suspend and resume.
//! Register completions against that session so a late reply cannot reach a new lobby.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread::{self, ThreadId};

type Work = Box<dyn FnOnce() + Send>;

pub(crate) enum Interaction {
    Key(u32),
    PointerOrText,
    FocusLost,
}

struct Session {
    token: Arc<()>,
    owner: ThreadId,
    last_tick: u32,
    last_input: u32,
    modifiers: u32,
    pending: VecDeque<Work>,
}

struct Queue(Mutex<Option<Session>>);

impl Queue {
    fn lock(&self) -> MutexGuard<'_, Option<Session>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn open(&self, now: u32) {
        let old = self.lock().replace(Session {
            token: Arc::new(()),
            owner: thread::current().id(),
            last_tick: now,
            last_input: now,
            modifiers: 0,
            pending: VecDeque::new(),
        });
        // Releasing a held network operation can itself call back into the queue.
        drop(old);
    }

    fn close(&self) {
        let old = self.lock().take();
        drop(old);
    }

    fn token(&self) -> Weak<()> {
        self.lock().as_ref().map(|s| Arc::downgrade(&s.token)).unwrap_or_default()
    }

    fn complete(&self, token: &Weak<()>, call: Work) {
        let mut slot = self.lock();
        let Some(session) = slot.as_mut().filter(|s| Arc::as_ptr(&s.token) == token.as_ptr()) else { return };
        if session.owner == thread::current().id() {
            drop(slot);
            call();
        } else {
            session.pending.push_back(call);
        }
    }

    fn observe_input(&self, input: Interaction, now: u32) {
        let mut slot = self.lock();
        let Some(session) = slot.as_mut() else { return };
        match input {
            Interaction::Key(modifiers) => session.modifiers = modifiers,
            Interaction::FocusLost => {
                session.modifiers = 0;
                return;
            }
            Interaction::PointerOrText => {}
        }
        session.last_input = now;
    }

    fn post(&self, call: Work) {
        if let Some(session) = self.lock().as_mut() {
            session.pending.push_back(call);
        }
    }

    fn pump(&self, now: u32, timer: impl FnOnce(), running: impl Fn() -> bool) {
        let (token, due) = {
            let mut slot = self.lock();
            let Some(session) = slot.as_mut() else { return };
            assert_eq!(session.owner, thread::current().id());
            let due = now.wrapping_sub(session.last_tick) >= 50;
            if due {
                session.last_tick = now;
            }
            (Arc::downgrade(&session.token), due)
        };
        if due {
            timer();
        }
        // Leave the rest queued across a suspension, as the old event loop did.
        while running() {
            let call = {
                let mut slot = self.lock();
                let Some(session) = slot.as_mut().filter(|s| Arc::as_ptr(&s.token) == token.as_ptr()) else { break };
                let Some(call) = session.pending.pop_front() else { break };
                call
            };
            call();
        }
    }
}

static UI: Queue = Queue(Mutex::new(None));

fn tick() -> u32 {
    ee_base::plat_core::time::PlatTimeMilliseconds64() as u32
}

pub(crate) fn open() {
    UI.open(tick());
}

pub(crate) fn is_open() -> bool {
    UI.lock().is_some()
}

pub(crate) fn close() {
    UI.close();
}

/// A completion invoked by the UI itself runs immediately. Worker threads queue it.
pub(crate) fn completion_target() -> impl Fn(Work) + Send + Sync {
    let token = UI.token();
    move |call| UI.complete(&token, call)
}

/// Connect status always waits for a pump pass, even on the UI thread.
pub(crate) fn post(call: Work) {
    UI.post(call);
}

pub(crate) fn observe_input(input: Interaction) {
    UI.observe_input(input, tick());
}

pub(crate) fn last_input() -> u32 {
    UI.lock().as_ref().map_or(0, |s| s.last_input)
}

// AccountLogic expects the WON layout (shift, alt, control). The platform swaps the last two.
fn won_modifiers(modifiers: u32) -> i32 {
    use ee_base::plat_ui::keys::{PLAT_MOD_ALT, PLAT_MOD_CONTROL, PLAT_MOD_SHIFT};
    i32::from(modifiers & PLAT_MOD_SHIFT != 0)
        | (i32::from(modifiers & PLAT_MOD_ALT != 0) << 1)
        | (i32::from(modifiers & PLAT_MOD_CONTROL != 0) << 2)
}

pub(crate) fn key_mod() -> i32 {
    UI.lock().as_ref().map_or(0, |s| won_modifiers(s.modifiers))
}

pub(crate) fn pump() {
    UI.pump(tick(), crate::gameprv::dispatch_timer, crate::lobbyrun::running);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interaction_resets_idle_time_and_focus_loss_clears_held_modifiers() {
        let q = Queue(Mutex::new(None));
        q.open(1);
        assert_eq!(won_modifiers(ee_base::plat_ui::keys::PLAT_MOD_CONTROL), 4);
        q.observe_input(Interaction::Key(7), 10);
        q.observe_input(Interaction::PointerOrText, 20);
        assert_eq!(q.lock().as_ref().unwrap().modifiers, 7);
        q.observe_input(Interaction::FocusLost, 40);
        let slot = q.lock();
        let session = slot.as_ref().unwrap();
        assert_eq!(session.modifiers, 0);
        assert_eq!(session.last_input, 20);
    }

    #[test]
    fn immediate_on_ui_and_fifo_from_workers_with_deferred_status() {
        let q = Arc::new(Queue(Mutex::new(None)));
        q.open(500);
        let token = q.token();
        let (tx, rx) = std::sync::mpsc::channel();
        let owner = thread::current().id();
        thread::scope(|scope| {
            scope.spawn(|| {
                for n in 1..=3 {
                    let tx = tx.clone();
                    q.complete(
                        &token,
                        Box::new(move || {
                            assert_eq!(owner, thread::current().id());
                            tx.send(n).unwrap();
                        }),
                    );
                }
            });
        });
        let target = q.clone();
        q.complete(
            &token,
            Box::new(move || {
                tx.send(0).unwrap();
                target.post(Box::new(move || tx.send(4).unwrap()));
            }),
        );
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [0]);
        q.pump(501, || panic!(), || true);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [1, 2, 3, 4]);
    }

    #[test]
    fn a_run_can_stop_and_continue_draining_at_resume() {
        let q = Queue(Mutex::new(None));
        q.open(0);
        let (tx, rx) = std::sync::mpsc::channel();
        for n in [1, 2] {
            let tx = tx.clone();
            q.post(Box::new(move || tx.send(n).unwrap()));
        }
        let allowed = std::cell::Cell::new(true);
        q.pump(0, || panic!(), || allowed.replace(false));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [1]);
        q.pump(1, || panic!(), || true);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn closing_during_dispatch_discards_held_and_late_work_even_after_reopen() {
        let q = Arc::new(Queue(Mutex::new(None)));
        q.open(0);
        let token = q.token();
        let target = q.clone();
        q.post(Box::new(move || {
            target.close();
            target.open(5);
        }));
        let held = Arc::new(());
        let op = held.clone();
        q.post(Box::new(move || panic!("stale operation {op:?}")));
        q.pump(2, || panic!(), || true);
        assert_eq!(Arc::strong_count(&held), 1);
        q.complete(&token, Box::new(|| panic!("late completion")));
        q.pump(6, || panic!(), || true);
    }

    #[test]
    fn timer_wraps_and_sends_one_tick_before_queued_work_after_a_pause() {
        let q = Queue(Mutex::new(None));
        q.open(u32::MAX - 20);
        q.pump(28, || panic!(), || true);
        let (tx, rx) = std::sync::mpsc::channel();
        let post = tx.clone();
        q.post(Box::new(move || post.send(2).unwrap()));
        q.pump(29, || tx.send(1).unwrap(), || true);
        q.pump(4000, || tx.send(3).unwrap(), || true);
        q.pump(4049, || panic!(), || true);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [1, 2, 3]);
    }
}
