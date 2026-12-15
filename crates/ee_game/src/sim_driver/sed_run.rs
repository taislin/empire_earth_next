//! Run scripted editor actions and completion events on the UI thread.
//!
//! A step: an action in the UI thread's action queue (under the UI copy lock and the world's write lock, as every
//! editor action runs), the clock pinned, the step's code, then the marker. The marker posts itself again three
//! times (an action run by a step's action, e.g. the blank map's terrain paint, is queued after it), then posts the
//! step's end to the UI thread's message queue (the events a step posted there, e.g. the hide-UI box's viewport
//! change, are processed first: one queue, in order). The end makes its rounds more trips through the action queue
//! first (a step makes one), then lets the clock run and wakes the driver. The round: a control's trigger event (a
//! list's selection, a question's Yes, a check box's change) is processed by a UI update, and what it posts reached
//! the queue after the first end, so the next step read the state before or after them depending on when the update
//! came (the gates' flakes under load). After the round every such event is processed before the end.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{mpsc, Arc, Mutex, Weak};
use std::time::Duration;

use super::editor::Step;

/// The driver owns the receiver and a cancellation token. UI work never borrows
/// the driver's stack. A late completion can answer only its own request.
pub(crate) enum Act {
    Step { words: Vec<String>, reply: mpsc::Sender<Step>, waiting: Weak<()> },
    Marker { left: i64, rounds: i64, reply: mpsc::Sender<Step>, result: Step },
    Call { code: fn(usize), arg: usize },
}

/// The time TMGetTime answers on the UI thread for the next step.
static CLOCK: AtomicI64 = AtomicI64::new(1000);

fn post(act: Act) {
    #[cfg(not(test))]
    crate::screens::actions_ffi::post_sim(act);
    #[cfg(test)]
    drop(act);
}

/// The marker's run: one fewer left and true to repost it, else the end's rounds.
pub fn marker_step(left: &mut i64) -> bool {
    let repost = *left > 0;
    *left -= 1;
    repost
}

/// The end's run: true when the step is over (no round left), else the next marker's rounds.
pub fn done_step(rounds: i64) -> Option<i64> {
    if rounds > 0 {
        Some(rounds - 1)
    } else {
        None
    }
}

#[cfg(not(test))]
fn pin(time: i64) {
    ee_base::time::ee_time_pin(time);
}
#[cfg(test)]
fn pin(_: i64) {}

impl Act {
    pub(crate) fn run(
        self,
        owner: &'static crate::sim_world::WorldCell,
        session: &ee_sim::world::game_hooks::SharedWorld,
    ) {
        match self {
            Self::Step { words, reply, waiting } => {
                if waiting.upgrade().is_none() {
                    return;
                }
                pin(CLOCK.load(Ordering::SeqCst));
                let result = super::sed_steps::execute(&words, owner, session);
                post(Self::Marker { left: 3, rounds: 1, reply, result });
            }
            Self::Marker { mut left, rounds, reply, result } => {
                if marker_step(&mut left) {
                    post(Self::Marker { left, rounds, reply, result });
                    return;
                }
                let done = StepDone { rounds, outcome: Mutex::new(Some((reply, result))) };
                let event = crate::screens::game_event::event_new(7, 0, done);
                crate::gamecpp::msg_direct::ui_post_event(event);
                crate::screens::game_event::release(event);
            }
            Self::Call { code, arg } => code(arg),
        }
    }
}

/// `code(arg)` run by the UI thread as an action of its own (the UI fixture's: was EETestFixture.cpp's FixtureAction).
pub fn post_call(code: fn(usize), arg: usize) {
    post(Act::Call { code, arg });
}

/// Take the result once, releasing the mutex before posting another marker.
#[derive(Debug)]
struct StepDone {
    rounds: i64,
    outcome: Mutex<Option<(mpsc::Sender<Step>, Step)>>,
}

impl crate::screens::game_event::Event for StepDone {
    fn process(&self, _: usize, _: usize) -> i32 {
        let outcome = self.outcome.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some((reply, result)) = outcome else { return 0 };
        match done_step(self.rounds) {
            Some(rounds) => post(Act::Marker { left: 3, rounds, reply, result }),
            None => {
                pin(-1);
                let _ = reply.send(result);
            }
        }
        0
    }
}

fn run_with(words: &[String], timeout: Duration, submit: impl FnOnce(Act)) -> Step {
    let waiting = Arc::new(());
    let (reply, result) = mpsc::channel();
    submit(Act::Step { words: words.to_vec(), reply, waiting: Arc::downgrade(&waiting) });
    result.recv_timeout(timeout).unwrap_or(Step::Unfinished)
}

pub(super) fn run(words: &[String]) -> Step {
    CLOCK.fetch_add(1000, Ordering::SeqCst);
    run_with(words, Duration::from_secs(60), post)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timed_out_step_is_skipped_if_the_ui_has_not_started_it() {
        let mut pending = None;
        assert_eq!(run_with(&[], Duration::ZERO, |a| pending = Some(a)), Step::Unfinished);
        // Executing the empty command would index a missing first word.
        pending.unwrap().run(crate::sim_world::cell(), &Default::default());
    }

    #[test]
    fn a_late_completion_cannot_finish_the_next_request() {
        use crate::screens::game_event::Event;
        let mut old = None;
        assert_eq!(run_with(&["first".into()], Duration::ZERO, |a| old = Some(a)), Step::Unfinished);
        let Act::Step { reply: late, .. } = old.unwrap() else { unreachable!() };
        let result = run_with(&["second".into()], Duration::ZERO, |action| {
            assert!(late.send(Step::Unknown).is_err());
            let Act::Step { reply, words, .. } = action else { unreachable!() };
            let done = StepDone { rounds: 0, outcome: Mutex::new(Some((reply, Step::Done(words)))) };
            done.process(0, 0);
            done.process(0, 0);
        });
        assert_eq!(result, Step::Done(vec!["second".into()]));
    }

    #[test]
    fn the_marker_reposts_three_times() {
        let mut left = 3;
        let runs: Vec<bool> = (0..4).map(|_| marker_step(&mut left)).collect();
        assert_eq!(runs, [true, true, true, false]);
    }

    #[test]
    fn the_end_makes_its_rounds() {
        assert_eq!(done_step(1), Some(0));
        assert_eq!(done_step(0), None);
    }
}
