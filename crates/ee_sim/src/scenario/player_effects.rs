//! Player and environment changes executed by scenario effects.
use super::effect_types::TriggerChange;
use super::fields::EeScenarioTriggerFields;
use crate::world::WorldView;

pub trait PlayerEffects {
    fn current_player(&mut self) -> i32;
    fn player_observer(&mut self, player: i32) -> bool;
    fn player_result(&mut self, player: i32, won: bool);
    fn set_computer_active(&mut self, player: i32, active: bool);
    fn set_stance(&mut self, players: [i32; 2], stance: u32);
    // EEPlayer::NoticeTargetPlayer is empty and never overridden.
    fn notice_target(&mut self, _player: i32, _other: i32) {}
    fn fade_screen(&mut self, visible: bool);
    fn set_sees_all(&mut self, player: i32, enabled: bool);
    fn award_civ_points(&mut self, player: i32, points: u32);
    fn change_trigger(&mut self, trigger: u32, change: TriggerChange);
    fn set_time_of_day(&mut self, hour: f32);
    fn set_time_of_day_running(&mut self, enabled: bool);
    fn set_game_speed(&mut self, speed: f32);
    fn set_ambient_weather(&mut self, enabled: bool);
}

fn apply_trigger(fields: &mut EeScenarioTriggerFields, change: TriggerChange) {
    match change {
        TriggerChange::ResetTimer => fields.mConditionStartTime = 0,
        TriggerChange::SetOn(on) => fields.mIsOn = on,
        TriggerChange::SetFired(fired) => fields.mHasFired = fired,
    }
}

fn finish_player(player: i32, won: bool, set_result: impl FnOnce(i32), remove: impl FnOnce(bool, u32)) {
    set_result(if won { 1 } else { 2 });
    remove(won, player as u32);
}

fn award_points(
    player: i32,
    points: u32,
    add: impl FnOnce(u32, i32),
    blink: impl FnOnce(),
    sound: impl Fn(u32) -> usize,
    play: impl FnOnce(usize),
) {
    add(player as u32, points as i32);
    blink();
    // The original checks for the sound first, then resolves it again for playback.
    let trumpets = crate::game_ids::EESoundID::kSoundTrumpets as u32;
    if sound(trumpets) != 0 {
        play(sound(trumpets));
    }
}

fn is_current(view: WorldView<'_>, player: i32) -> bool {
    // The old comparison is by identity, including when both slots are empty.
    view.player(player as u32 as usize).map(|p| p.handle()) == view.current_player().map(|p| p.handle())
}

fn ambient_weather(has_environment: bool, enabled: bool, apply: impl FnOnce(bool)) {
    if has_environment {
        apply(enabled);
    }
}

#[cfg(not(test))]
impl<G: super::entry::ScenarioGame> PlayerEffects for super::host::EeScenarioHost<'_, G> {
    fn current_player(&mut self) -> i32 {
        self.scene.view.map_or(0, |view| view.fields().get().mCurrentPlayer)
    }

    fn player_observer(&mut self, player: i32) -> bool {
        self.scene
            .view
            .and_then(|view| view.player(player as u32 as usize))
            .is_some_and(|p| p.rts().get().mObserverMode)
    }

    fn player_result(&mut self, player: i32, won: bool) {
        use crate::units::player_rest;
        let handle = self.scene.player(player as usize).unwrap_or(0);
        finish_player(
            player,
            won,
            |result| player_rest::set_game_result(&mut player_rest::game::Game, handle, result),
            G::remove_player,
        );
    }

    fn set_computer_active(&mut self, player: i32, active: bool) {
        let computer = self
            .scene
            .view
            .and_then(|view| view.player(player as u32 as usize))
            .map_or(0, |p| p.computer_player_handle());
        crate::cp::player_game::ee_cp_pl_set_active(computer, active);
    }

    fn set_stance(&mut self, [player, other]: [i32; 2], stance: u32) {
        let ids = [player as u32, other as u32];
        let (players, map) = self
            .scene
            .view
            .map(|view| (ids.map(|id| view.player(id as usize).map_or(0, |p| p.handle())), view.map().is_some()))
            .unwrap_or_default();
        crate::units::player_diplomacy::WorldStance { ids, players, stance, map }.apply(G::redraw_minimap);
    }

    fn fade_screen(&mut self, visible: bool) {
        G::fade_screen(visible);
    }

    fn set_sees_all(&mut self, player: i32, enabled: bool) {
        self.scene.update_player(player.into(), |p| p.rts.mSeesAll = enabled);
        if self.scene.view.is_some_and(|view| is_current(view, player)) {
            G::redraw_minimap();
        }
    }

    fn award_civ_points(&mut self, player: i32, points: u32) {
        award_points(
            player,
            points,
            G::add_civilization_points,
            G::blink_civilization,
            G::scenario_sound,
            G::play_scenario_sound,
        );
    }

    fn change_trigger(&mut self, trigger: u32, change: TriggerChange) {
        use super::lists::ScenarioElementKind;
        if let Some(id) = super::entry::current_element(self.scene, ScenarioElementKind::Triggers, trigger as usize) {
            self.scene.owner().update(|w| {
                if let Some(t) = w.scenario_mut().element_mut(id).and_then(|e| e.as_trigger_mut()) {
                    apply_trigger(&mut t.mFields, change);
                }
            });
        }
    }

    fn set_time_of_day(&mut self, hour: f32) {
        G::set_time_of_day(hour);
    }

    fn set_time_of_day_running(&mut self, enabled: bool) {
        if let Some(view) = self.scene.view {
            view.set_time_of_day_running(enabled);
        }
    }

    fn set_game_speed(&mut self, speed: f32) {
        G::set_game_speed(speed);
    }

    fn set_ambient_weather(&mut self, enabled: bool) {
        let has_environment = self.scene.view.is_some_and(|view| !view.fields().get().mEnvironmentManager.is_null());
        ambient_weather(has_environment, enabled, G::enable_environment);
    }
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: super::host::Host> PlayerEffects for T {
    fn current_player(&mut self) -> i32 {
        self.record(Trace::CurrentPlayer, &[]) as i32
    }
    fn player_observer(&mut self, player: i32) -> bool {
        self.record(Trace::PlayerObserver, &[i64::from(player)]) != 0
    }
    fn player_result(&mut self, player: i32, won: bool) {
        self.record(Trace::PlayerResult, &[i64::from(player), i64::from(won)]);
    }
    fn set_computer_active(&mut self, player: i32, active: bool) {
        self.record(Trace::ComputerSetActive, &[i64::from(player), i64::from(active)]);
    }
    fn set_stance(&mut self, [player, other]: [i32; 2], stance: u32) {
        self.record(Trace::SetStance, &[i64::from(player), i64::from(other), i64::from(stance)]);
    }
    fn notice_target(&mut self, player: i32, other: i32) {
        self.record(Trace::NoticeTarget, &[i64::from(player), i64::from(other)]);
    }
    fn fade_screen(&mut self, visible: bool) {
        self.record(if visible { Trace::FadeIn } else { Trace::FadeOut }, &[]);
    }
    fn set_sees_all(&mut self, player: i32, enabled: bool) {
        self.record(Trace::SeesAll, &[i64::from(player), i64::from(enabled)]);
    }
    fn award_civ_points(&mut self, player: i32, points: u32) {
        self.record(Trace::CivPoints, &[i64::from(player), i64::from(points)]);
    }
    fn change_trigger(&mut self, trigger: u32, change: TriggerChange) {
        let (field, value) = match change {
            TriggerChange::ResetTimer => (0, 0),
            TriggerChange::SetOn(v) => (1, i64::from(v)),
            TriggerChange::SetFired(v) => (2, i64::from(v)),
        };
        self.record(Trace::TriggerSet, &[i64::from(trigger), field, value]);
    }
    fn set_time_of_day(&mut self, hour: f32) {
        self.record(Trace::SetTimeOfDay, &[i64::from(hour.to_bits())]);
    }
    fn set_time_of_day_running(&mut self, enabled: bool) {
        self.record(Trace::TimeOfDayRuns, &[i64::from(enabled)]);
    }
    fn set_game_speed(&mut self, speed: f32) {
        self.record(Trace::SetGameSpeed, &[i64::from(speed.to_bits())]);
    }
    fn set_ambient_weather(&mut self, enabled: bool) {
        self.record(Trace::Weather, &[i64::from(enabled)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn result_is_announced_before_removal() {
        for (won, expected) in [(true, 1), (false, 2)] {
            let result = Cell::new(None);
            let removed = Cell::new(false);
            finish_player(
                7,
                won,
                |value| result.set(Some(value)),
                |victory, player| {
                    assert_eq!(result.get(), Some(expected));
                    assert_eq!((victory, player), (won, 7));
                    removed.set(true);
                },
            );
            assert!(removed.get());
        }
    }

    #[test]
    fn sees_all_redraw_compares_player_identity() {
        let mut f = crate::world::view_tests::fixture();
        let view = WorldView::fixture(&f.world);
        assert!(is_current(view, 1));
        assert!(!is_current(view, 2));
        f.world.rts.mPlayers[2] = f.world.rts.mPlayers[1];
        assert!(is_current(WorldView::fixture(&f.world), 2));
    }

    #[test]
    fn civilization_points_blink_then_play_only_available_trumpets() {
        for available in [true, false] {
            let calls = RefCell::new(Vec::new());
            award_points(
                7,
                u32::MAX,
                |player, points| {
                    assert_eq!((player, points), (7, -1));
                    calls.borrow_mut().push("add");
                },
                || calls.borrow_mut().push("blink"),
                |sound| {
                    assert_eq!(sound, crate::game_ids::EESoundID::kSoundTrumpets as u32);
                    let mut log = calls.borrow_mut();
                    log.push("lookup");
                    if available {
                        log.len()
                    } else {
                        0
                    }
                },
                |handle| {
                    assert_eq!(handle, 4);
                    calls.borrow_mut().push("play");
                },
            );
            let mut expected = vec!["add", "blink", "lookup"];
            if available {
                expected.extend(["lookup", "play"]);
            }
            assert_eq!(calls.into_inner(), expected);
        }
    }

    #[test]
    fn trigger_edits_preserve_unrelated_fields() {
        let mut fields = EeScenarioTriggerFields {
            mConditionStartTime: 31,
            mConditionDuration: 12,
            mHasFired: true,
            ..Default::default()
        };
        let mut expected = fields;
        apply_trigger(&mut fields, TriggerChange::ResetTimer);
        expected.mConditionStartTime = 0;
        assert_eq!(fields, expected);
        apply_trigger(&mut fields, TriggerChange::SetOn(true));
        expected.mIsOn = true;
        assert_eq!(fields, expected);
        apply_trigger(&mut fields, TriggerChange::SetFired(false));
        expected.mHasFired = false;
        assert_eq!(fields, expected);
    }

    #[test]
    fn weather_needs_an_environment_manager() {
        for enabled in [true, false] {
            let mut setting = None;
            ambient_weather(false, enabled, |v| setting = Some(v));
            assert_eq!(setting, None);
            ambient_weather(true, enabled, |v| setting = Some(v));
            assert_eq!(setting, Some(enabled));
        }
    }
}
