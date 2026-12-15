//! `EEScenarioManager::Update`, each physics tick: the dialog queue, the clocks, and every 500 ms while a human
//! plays the trigger round (each trigger's `Evaluate`, the due timed effects run once each, the run ones erased,
//! the chat text cleared), then the end of a cinematic once its letterbox is gone. The manager state is read again after
//! every callback (an effect may start or end a cinematic, show a dialog, schedule or re-arm a timed effect).

#![allow(clippy::unnecessary_cast)]

use crate::scenario::manager::{EeScenarioManagerFields, EeScenarioTimedQueue};

pub const TRIGGER_INTERVAL: f32 = 500.0;

/// The manager and the world as the round sees them.
pub trait ManagerState {
    /// The manager's numbers, for one short look or change (no callback runs inside).
    fn fields<R>(&mut self, f: impl FnOnce(&mut EeScenarioManagerFields) -> R) -> R;
    /// The timed effects, for one short look or change.
    fn queue<R>(&mut self, f: impl FnOnce(&mut EeScenarioTimedQueue) -> R) -> R;
}

pub trait Round: ManagerState {
    fn game_speed(&mut self) -> f32;
    fn tick_seconds(&mut self) -> f32;
    fn message_count(&mut self) -> usize;
    fn dialog_paused(&mut self) -> bool;
    fn message_cinematic(&mut self, index: usize) -> bool;
    fn show_message(&mut self, index: usize);
    fn hide_messages(&mut self);
    fn human_playing(&mut self) -> bool;
    fn in_cinematic(&mut self) -> bool;
    fn move_camera(&mut self);
    fn trigger_count(&mut self) -> usize;
    fn evaluate_trigger(&mut self, index: usize);
    type Effect;
    fn next_due(&mut self, cursor: &mut i32) -> Option<(Self::Effect, bool)>;
    fn execute(&mut self, effect: Self::Effect, cinematic: bool);
    fn finish_round(&mut self);
    fn capture(&mut self, human: bool);
    fn letterbox(&mut self) -> f32;
    fn exit_cinematic(&mut self);
}

/// `EEScenarioManager::Update`.
pub fn update<H: Round>(h: &mut H) {
    let speed = h.game_speed();
    let mut tick = h.tick_seconds() * 1000.0;
    if h.message_count() > 0 && !h.fields(|f| f.mIsShowingDialog) {
        show_dialog(h);
    }
    let human = h.human_playing();
    if h.in_cinematic() {
        tick /= speed;
    }
    let (moving, mut timer) = h.fields(|f| {
        f.mTime += tick;
        f.mTriggerTimer += tick;
        (f.mIsMovingCamera, f.mTriggerTimer)
    });
    if human {
        if moving && timer >= 0.0 {
            h.move_camera();
            timer = h.fields(|f| f.mTriggerTimer);
        }
        if timer >= TRIGGER_INTERVAL {
            round(h, human);
        }
    }
    if h.fields(|f| f.mIsEndingCinematic) && h.letterbox() == 1.0 {
        h.fields(|f| f.mIsEndingCinematic = false);
        h.exit_cinematic();
    }
}

/// `EEScenarioManager::ShowDialogMessage`: nothing while the game waits; the next dialog message (in a cinematic the
/// first cinematic one) shown and `mIsShowingDialog` set, or, with none to show, the messages hidden.
pub fn show_dialog<H: Round>(h: &mut H) {
    h.fields(|f| f.mIsShowingDialog = false);
    if h.dialog_paused() {
        return;
    }
    let count = h.message_count();
    if count > 0 {
        let index = if h.in_cinematic() { (0..count).find(|&i| h.message_cinematic(i)) } else { Some(0) };
        if let Some(i) = index {
            h.show_message(i);
            h.fields(|f| f.mIsShowingDialog = true);
            return;
        }
    }
    h.hide_messages();
}

/// Scan until the next callback, releasing the queue before executing the effect.
/// A callback can reorder the queue, rearm an entry, change the clock or start a
/// cinematic. Resume at the next numeric index with fresh inputs each time.
pub(super) fn next_due<E>(
    queue: &mut EeScenarioTimedQueue,
    cursor: &mut i32,
    time: f32,
    cinematic: bool,
    resolve: impl Fn(u32) -> Option<E>,
) -> Option<(E, bool)> {
    while *cursor < queue.entries.len() as i32 {
        let entry = &mut queue.entries[*cursor as usize];
        *cursor += 1;
        // A NaN clock makes no entry due.
        if entry.mTime as f32 <= time && !entry.mHasRun && (!cinematic || entry.mIsInCinematic) {
            if let Some(effect) = resolve(entry.mEffectIndex) {
                entry.mHasRun = true;
                return Some((effect, entry.mIsInCinematic));
            }
        }
    }
    None
}

/// The trigger count is fixed for this round, but each trigger observes the current time.
fn round<H: Round>(h: &mut H, human: bool) {
    let count = h.trigger_count() as i32;
    for t in 0..count {
        h.evaluate_trigger(t as usize);
    }
    let mut cursor = 0;
    while let Some((effect, cinematic)) = h.next_due(&mut cursor) {
        h.execute(effect, cinematic);
    }
    h.finish_round();
    h.capture(human);
}

/// `EEScenarioManager::MoveCameraToStart`'s step: the camera's focus `at` moved by up to `step` (shared between x and
/// y by their distances, each step at most its distance) towards the scenario's start; at the start already,
/// `mIsMovingCamera` cleared and `false` (the focus unmoved).
pub fn camera_step(m: &mut EeScenarioManagerFields, at: &mut [f32; 2], step: f32) -> bool {
    if at[0] == m.mStartX && at[1] == m.mStartY {
        m.mIsMovingCamera = false;
        return false;
    }
    let dx = at[0] - m.mStartX;
    let abs_dx = dx.abs();
    let dy = at[1] - m.mStartY;
    let abs_dy = dy.abs();
    let total = abs_dy + abs_dx;
    let mut step_x = abs_dx * step / total;
    let mut step_y = abs_dy * step / total;
    if step_x > dx.abs() {
        step_x = dx.abs();
    }
    if at[0] > m.mStartX {
        step_x = -step_x;
    }
    if step_y > dy.abs() {
        step_y = dy.abs();
    }
    if at[1] > m.mStartY {
        step_y = -step_y;
    }
    at[0] += step_x;
    at[1] += step_y;
    true
}

/// Trigger updates carry the computer difficulty preference for the duration of the round.
pub struct EeScenarioRoundHost<'w, G> {
    /// The world address stays fixed while triggers run. Read fields afresh after callbacks.
    /// Preparing or destroying detached managers requires no world.
    pub(crate) scene: super::world_views::ScenarioContext<'w>,
    pub manager: crate::ids::ScenarioManagerId,
    difficulty: Option<i32>,
    game: std::marker::PhantomData<G>,
}
impl<'w, G> EeScenarioRoundHost<'w, G> {
    pub(crate) fn new(
        manager: crate::ids::ScenarioManagerId,
        difficulty: Option<i32>,
        scene: super::world_views::ScenarioContext<'w>,
    ) -> Self {
        Self { manager, difficulty, scene, game: std::marker::PhantomData }
    }
    pub(crate) fn world(&self) -> crate::world::WorldView<'w> {
        self.scene.view.expect("active scenario round")
    }
    pub(crate) fn difficulty(&self) -> i32 {
        self.difficulty.expect("trigger evaluation during update")
    }
}
impl<G> ManagerState for EeScenarioRoundHost<'_, G> {
    fn fields<R>(&mut self, f: impl FnOnce(&mut EeScenarioManagerFields) -> R) -> R {
        self.scene
            .update_or_global(|w| w.scenario_mut().manager_mut(self.manager).map(|m| f(&mut m.fields)))
            .expect("live scenario manager")
    }
    fn queue<R>(&mut self, f: impl FnOnce(&mut EeScenarioTimedQueue) -> R) -> R {
        self.scene
            .update_or_global(|w| w.scenario_mut().manager_mut(self.manager).map(|m| f(&mut m.timed)))
            .expect("live scenario manager")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_difficulty_belongs_to_the_update() {
        let mid = crate::ids::ScenarioManagerId::from_raw(1 << 32).unwrap();
        let first = EeScenarioRoundHost::<()>::new(mid, Some(2), Default::default());
        let second = EeScenarioRoundHost::<()>::new(mid, Some(1), Default::default());
        assert_eq!(first.difficulty(), 2);
        assert_eq!(second.difficulty(), 1);
        assert_eq!(first.difficulty(), 2);
    }
    #[test]
    fn the_camera_steps_towards_the_start() {
        let mut m =
            EeScenarioManagerFields { mStartX: 10.0, mStartY: 20.0, mIsMovingCamera: true, ..Default::default() };
        let mut at = [13.0f32, 24.0];
        assert!(camera_step(&mut m, &mut at, 5.0));
        // 3 + 4 = 7: x by 5 * 3 / 7, y by 5 * 4 / 7, both back towards the start
        assert_eq!(at, [13.0 - 3.0 * 5.0 / 7.0, 24.0 - 4.0 * 5.0 / 7.0]);
        let mut at = [11.0f32, 20.0];
        assert!(camera_step(&mut m, &mut at, 5.0));
        assert_eq!(at, [10.0, 20.0]);
        assert!(m.mIsMovingCamera);
        assert!(!camera_step(&mut m, &mut at, 5.0));
        assert!(!m.mIsMovingCamera);
    }
    use crate::scenario::manager::EeScenarioTimedEntry;

    /// A world of `triggers` triggers whose effects log their runs; `on_execute` runs inside an effect.
    struct Mock {
        f: EeScenarioManagerFields,
        q: EeScenarioTimedQueue,
        speed: f32,
        tick: f32,
        messages: i64,
        paused: bool,
        cinematic_messages: Vec<i64>,
        human: bool,
        cinematic: bool,
        triggers: i64,
        letterbox: f32,
        log: Vec<String>,
        on_execute: fn(&mut Mock, i64),
    }

    impl Mock {
        fn new() -> Self {
            Mock {
                f: EeScenarioManagerFields::default(),
                q: EeScenarioTimedQueue::default(),
                speed: 1.0,
                tick: 0.1,
                messages: 0,
                paused: false,
                cinematic_messages: Vec::new(),
                human: true,
                cinematic: false,
                triggers: 2,
                letterbox: 0.0,
                log: Vec::new(),
                on_execute: |_, _| {},
            }
        }
    }

    impl Round for Mock {
        fn game_speed(&mut self) -> f32 {
            self.speed
        }
        fn tick_seconds(&mut self) -> f32 {
            self.tick
        }
        fn message_count(&mut self) -> usize {
            self.messages as usize
        }
        fn dialog_paused(&mut self) -> bool {
            self.paused
        }
        fn message_cinematic(&mut self, index: usize) -> bool {
            self.cinematic_messages.contains(&(index as i64))
        }
        fn show_message(&mut self, index: usize) {
            self.log.push(format!("dialog {index}"))
        }
        fn hide_messages(&mut self) {
            self.log.push("hide".into())
        }
        fn human_playing(&mut self) -> bool {
            self.human
        }
        fn in_cinematic(&mut self) -> bool {
            self.cinematic
        }
        fn move_camera(&mut self) {
            self.log.push("camera".into())
        }
        fn trigger_count(&mut self) -> usize {
            self.triggers as usize
        }
        fn evaluate_trigger(&mut self, index: usize) {
            self.log.push(format!("trigger {index} {}", self.f.mTime))
        }
        type Effect = u32;
        fn next_due(&mut self, cursor: &mut i32) -> Option<(u32, bool)> {
            next_due(&mut self.q, cursor, self.f.mTime, self.cinematic, |index| (index != 9).then_some(index))
        }
        fn execute(&mut self, index: u32, cinematic: bool) {
            self.log.push(format!("execute {index} {}", cinematic as u8));
            (self.on_execute)(self, index as i64)
        }
        fn finish_round(&mut self) {
            self.q.erase_run();
            self.f.mTriggerTimer = 0.0;
            self.log.push("chat".into())
        }
        fn capture(&mut self, human: bool) {
            self.log.push(format!("capture {}", human as u8))
        }
        fn letterbox(&mut self) -> f32 {
            self.letterbox
        }
        fn exit_cinematic(&mut self) {
            self.log.push("exit".into())
        }
    }
    impl ManagerState for Mock {
        fn fields<R>(&mut self, f: impl FnOnce(&mut EeScenarioManagerFields) -> R) -> R {
            f(&mut self.f)
        }
        fn queue<R>(&mut self, f: impl FnOnce(&mut EeScenarioTimedQueue) -> R) -> R {
            f(&mut self.q)
        }
    }

    fn entry(effect: u32, time: u32, cinematic: bool) -> EeScenarioTimedEntry {
        EeScenarioTimedEntry { mEffectIndex: effect, mTime: time, mIsInCinematic: cinematic, mHasRun: false }
    }

    #[test]
    fn the_clocks_run_every_tick_and_the_round_every_500_ms() {
        let mut m = Mock::new();
        let tick = 0.1f32 * 1000.0;
        for _ in 0..4 {
            update(&mut m);
        }
        assert!(m.log.is_empty());
        assert_eq!(m.f.mTime, tick + tick + tick + tick);
        update(&mut m);
        let t = tick * 5.0;
        assert_eq!(m.log, [format!("trigger 0 {t}"), format!("trigger 1 {t}"), "chat".into(), "capture 1".into()]);
        assert_eq!(m.f.mTriggerTimer, 0.0);
        // in a cinematic the tick is divided by the speed
        let mut m = Mock::new();
        m.cinematic = true;
        m.speed = 0.25;
        update(&mut m);
        assert_eq!(m.f.mTime, tick / 0.25);
        // no human: the clocks only
        let mut m = Mock::new();
        m.human = false;
        m.f.mTriggerTimer = 900.0;
        m.f.mIsMovingCamera = true;
        update(&mut m);
        assert!(m.log.is_empty());
    }

    #[test]
    fn due_effects_run_once_in_order_and_the_run_ones_go() {
        let mut m = Mock::new();
        m.triggers = 0;
        m.f.mTriggerTimer = 450.0;
        m.f.mTime = 1900.0;
        m.q.entries = vec![entry(1, 1000, false), entry(9, 1500, false), entry(2, 2000, false), entry(3, 3000, true)];
        update(&mut m);
        assert_eq!(m.log, ["execute 1 0", "execute 2 0", "chat", "capture 1"]);
        assert_eq!(m.q.entries, vec![entry(9, 1500, false), entry(3, 3000, true)]);
        // in a cinematic only the cinematic's
        let mut m = Mock::new();
        m.triggers = 0;
        m.cinematic = true;
        m.f.mTriggerTimer = 500.0;
        m.f.mTime = 5000.0;
        m.q.entries = vec![entry(1, 1000, false), entry(3, 3000, true)];
        update(&mut m);
        assert_eq!(m.log, ["execute 3 1", "chat", "capture 1"]);
        assert_eq!(m.q.entries, vec![entry(1, 1000, false)]);
    }

    #[test]
    fn timed_effects_refresh_the_clock_and_cinematic_after_a_callback() {
        let mut m = Mock::new();
        m.triggers = 0;
        m.f.mTriggerTimer = 500.0;
        m.f.mTime = 500.0;
        m.q.entries = vec![entry(1, 100, false), entry(2, 200, false), entry(3, 1000, true)];
        m.on_execute = |m, index| {
            if index == 1 {
                assert!(m.q.entries[0].mHasRun);
                m.cinematic = true;
                m.f.mTime = 1000.0;
            }
        };
        update(&mut m);
        assert_eq!(m.log, ["execute 1 0", "execute 3 1", "chat", "capture 1"]);
        assert_eq!(m.q.entries, [entry(2, 200, false)]);
        m.f.mTime = f32::NAN;
        m.cinematic = false;
        assert!(m.next_due(&mut 0).is_none());
        assert!(!m.q.entries[0].mHasRun);
    }

    #[test]
    fn an_effect_may_add_or_rearm_timed_effects_inside_the_round() {
        let mut m = Mock::new();
        m.triggers = 0;
        m.f.mTriggerTimer = 500.0;
        m.f.mTime = 1000.0;
        m.q.entries = vec![entry(1, 100, false), entry(2, 200, false)];
        // effect 1's first run schedules effect 4 earlier than itself and re-arms itself (as End Cinematic waiting
        // for its dialogs does)
        m.on_execute = |m, a| {
            if a == 1 && !m.q.entries.iter().any(|e| e.mEffectIndex == 4) {
                m.q.add(4, 50, false);
                m.q.set_has_run(Some(1), false);
            }
        };
        update(&mut m);
        // the new entry sorts first and shifts the rest: entry 1 comes up again (re-armed, it runs again), then 2;
        // the new 4 was passed over and waits for the next round
        assert_eq!(m.log, ["execute 1 0", "execute 1 0", "execute 2 0", "chat", "capture 1"]);
        assert_eq!(m.q.entries, vec![entry(4, 50, false)]);
    }

    #[test]
    fn the_dialog_the_camera_and_the_end_of_a_cinematic() {
        let mut m = Mock::new();
        m.messages = 2;
        m.f.mIsMovingCamera = true;
        m.f.mIsEndingCinematic = true;
        m.letterbox = 0.5;
        update(&mut m);
        assert_eq!(m.log, ["dialog 0", "camera"]);
        assert!(m.f.mIsEndingCinematic);
        assert!(m.f.mIsShowingDialog);
        m.letterbox = 1.0;
        update(&mut m);
        assert_eq!(m.log, ["dialog 0", "camera", "camera", "exit"]);
        assert!(!m.f.mIsEndingCinematic);
    }

    #[test]
    fn a_cinematic_shows_only_its_own_messages() {
        let mut m = Mock::new();
        m.messages = 3;
        m.cinematic = true;
        m.cinematic_messages = vec![2];
        show_dialog(&mut m);
        assert_eq!(m.log, ["dialog 2"]);
        assert!(m.f.mIsShowingDialog);
        m.cinematic_messages.clear();
        show_dialog(&mut m);
        assert_eq!(m.log, ["dialog 2", "hide"]);
        assert!(!m.f.mIsShowingDialog);
        m.paused = true;
        m.f.mIsShowingDialog = true;
        show_dialog(&mut m);
        assert_eq!(m.log.len(), 2);
        assert!(!m.f.mIsShowingDialog);
    }
}
