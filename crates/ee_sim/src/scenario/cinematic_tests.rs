//! The cinematics and the round's dialog statements as streams over a recording round.

use super::*;
use crate::scenario::fields::EeScenarioTriggerFields;
use crate::scenario::manager::{EeScenarioManagerFields, EeScenarioTimedQueue};

#[derive(Default)]
struct Log {
    f: EeScenarioManagerFields,
    q: EeScenarioTimedQueue,

    triggers: Vec<crate::ids::ScenarioElementId>,
    log: Vec<Action>,
    cinematic: bool,
    mode: i32,
    players: u32,
    messages: Vec<bool>,
    pending: Vec<bool>,
    media: usize,
    objects: usize,
    voiced: bool,
    scroll: Option<i32>,
}
#[derive(Debug, PartialEq)]
enum Action {
    Check,
    Latency(u32),
    Restore(i32, f32),
    Erase(usize),
    Unselect(u32),
    CopySelection(u32),
    Execute(usize),
    Replace(usize, i32, i32),
    Stop,
    Post(usize),
    Move(bool),
    Unload(usize),
    ClearMedia,
}
use Action::*;
impl Drop for Log {
    fn drop(&mut self) {
        for id in self.triggers.drain(..) {
            crate::scenario::store::remove_element(id);
        }
    }
}

impl Cinematic for Log {
    fn in_cinematic(&mut self) -> bool {
        self.log.push(Check);
        self.cinematic
    }
    fn set_in_cinematic(&mut self, enabled: bool) {
        self.cinematic = enabled
    }
    fn latency(&mut self, ms: u32) {
        self.log.push(Latency(ms))
    }
    fn trigger_count(&mut self) -> usize {
        self.triggers.len()
    }
    fn trigger(&mut self, index: usize) -> Option<crate::ids::ScenarioElementId> {
        self.triggers.get(index).copied()
    }
    fn edit_trigger(
        &mut self,
        id: crate::ids::ScenarioElementId,
        edit: impl FnOnce(&mut crate::scenario::fields::EeScenarioTriggerFields),
    ) {
        crate::scenario::store::with_trigger_mut(id, |tr| edit(&mut tr.mFields));
    }
    fn post_hide(&mut self) {}
    fn message_count(&mut self) -> usize {
        self.messages.len()
    }
    fn message_cinematic(&mut self, index: usize) -> bool {
        self.messages[index]
    }
    fn message_erase(&mut self, index: usize) {
        self.log.push(Erase(index))
    }
    fn num_players(&mut self) -> u32 {
        self.players
    }
    fn delay_wonders(&mut self, _index: u32, _elapsed: i32) {}
    fn letterbox_out(&mut self) {}
    fn restore_camera(&mut self) {
        self.log.push(Restore(self.f.mSavedCameraMode, self.f.mSavedZoom))
    }
    fn restore_game_speed(&mut self) {}
    fn form_ui_state(&mut self, _state: u32) {}
    fn form_cursor_lock(&mut self, _lock: bool) {}
    fn mouse_pointer(&mut self, _cursor: i32) {}
    fn mouse_center(&mut self) {}
    fn fade_in(&mut self) {}
    fn stop_sounds(&mut self) {
        self.log.push(Stop)
    }
    fn save_game_speed(&mut self) {}
    fn close_main_form(&mut self) {}
    fn save_camera(&mut self) {
        self.f.mSavedCameraMode = self.mode
    }
    fn unselect(&mut self, index: u32) {
        self.log.push(Unselect(index))
    }
    fn copy_selection(&mut self, index: u32) {
        self.log.push(CopySelection(index))
    }
    fn letterbox_in(&mut self) {}
    fn pending_count(&mut self) -> usize {
        self.pending.len()
    }
    fn execute_pending(&mut self, index: usize) {
        if self.pending[index] {
            self.log.push(Execute(index))
        }
    }
    fn object_count(&mut self) -> usize {
        self.objects
    }
    fn replace_object_unit(&mut self, index: usize, old: i32, new: i32) {
        self.log.push(Replace(index, old, new))
    }
    fn message_voiced(&mut self, _index: usize) -> bool {
        self.voiced
    }
    fn post_dialog(&mut self, index: usize) {
        self.log.push(Post(index))
    }
    fn message_scroll(&mut self, _index: usize) -> Option<i32> {
        self.scroll
    }
    fn move_dialog(&mut self, _index: usize, facing: bool) {
        self.log.push(Move(facing))
    }
}
impl Media for Log {
    fn media_count(&mut self) -> usize {
        self.media
    }
    fn media_unload(&mut self, index: usize) {
        self.log.push(Unload(index))
    }
    fn media_clear(&mut self) {
        self.log.push(ClearMedia)
    }
}
impl ManagerState for Log {
    fn fields<R>(&mut self, f: impl FnOnce(&mut EeScenarioManagerFields) -> R) -> R {
        f(&mut self.f)
    }
    fn queue<R>(&mut self, f: impl FnOnce(&mut EeScenarioTimedQueue) -> R) -> R {
        f(&mut self.q)
    }
}

#[test]
fn an_end_outside_a_cinematic_changes_nothing() {
    let mut l = Log::default();
    end_cinematic(&mut l);
    assert_eq!(l.log, vec![Check]);
}

#[test]
fn the_end_delays_the_other_triggers_and_restores_the_camera() {
    let mut l = Log::default();
    l.f.mTime = 10_500.0;
    l.f.mCinematicStartTime = 2_000.0;
    l.f.mSavedCameraMode = 2;
    l.f.mSavedZoom = 0.5;
    l.cinematic = true;
    let mk = |f: EeScenarioTriggerFields| {
        let id = crate::scenario::store::new_element(crate::scenario::lists::ScenarioElementKind::Triggers);
        crate::scenario::store::with_trigger_mut(id, |t| t.mFields = f);
        id
    };
    l.triggers = vec![
        mk(EeScenarioTriggerFields { mConditionDuration: 5, mConditionStartTime: 100, ..Default::default() }),
        mk(EeScenarioTriggerFields {
            mConditionDuration: 5,
            mConditionStartTime: 100,
            mIsInCinematic: true,
            ..Default::default()
        }),
        mk(EeScenarioTriggerFields { mConditionDuration: 0, mConditionStartTime: 100, ..Default::default() }),
    ];
    l.q.add(0, 9_000, false);
    l.q.add(1, 9_000, true);
    end_cinematic(&mut l);
    assert_eq!(
        l.triggers
            .iter()
            .map(|&id| crate::scenario::store::with_trigger(id, |t| t.mFields.mConditionStartTime).unwrap())
            .collect::<Vec<_>>(),
        vec![100 + 8_500 + 3_000, 100, 100]
    );
    assert!(l.f.mIsEndingCinematic);
    assert_eq!(l.f.mCinematicStartTime, 0.0);
    assert_eq!(l.log, [Check, Latency(100), Restore(2, 0.5)]);
}
#[test]
fn dropped_messages_go_from_the_last() {
    let mut l = Log::default();
    l.messages = vec![true, false, true, false];
    start_cinematic(&mut l);
    assert!(l.log.ends_with(&[Erase(3), Erase(1)]));
    assert_eq!(l.f.mCinematicStartTime, l.f.mTime);
}

#[test]
fn a_start_unselects_every_player_but_nature() {
    let mut l = Log::default();
    l.players = 3;
    l.mode = 4;
    start_cinematic(&mut l);
    assert!(l.log.ends_with(&[Unselect(1), CopySelection(1), Unselect(2), CopySelection(2)]));
    assert_eq!(l.f.mSavedCameraMode, 4);
}

#[test]
fn a_shown_message_moves_the_camera_only_with_a_unit_and_a_scroll_speed() {
    let mut l = Log::default();

    l.voiced = true;
    l.scroll = Some(0);
    show_message(&mut l, 1);
    assert_eq!(l.log, [Stop, Post(1), Move(true), Erase(1)]);
    for scroll in [None, Some(-1)] {
        l.log.clear();
        l.scroll = scroll;
        show_message(&mut l, 1);
        assert_eq!(l.log, [Stop, Post(1), Erase(1)]);
    }
}
#[test]
fn a_human_plays_unless_observing() {
    let mut world = crate::World::new();
    let mut scene = crate::world::view_tests::FakeWorld::default();
    let mut player = Box::new(crate::world::Player::new());
    player.kind.mKind = crate::units::player_kind::EeUnitsPlayerKindTag::Human;
    let id = crate::ids::PlayerId::new(1).unwrap();
    scene.rts.mPlayers[1] = player.as_handle() as *mut _;
    scene.rts.mNumPlayers = 2;
    let view = crate::world::WorldView::fixture(&scene);
    assert!(!human_playing(&world, view));
    world.set_player(id, player);
    assert!(human_playing(&world, view));
    world.player_mut(id).unwrap().rts.mObserverMode = true;
    assert!(!human_playing(&world, view));
    world.player_mut(id).unwrap().rts.mObserverMode = false;
    let _removed = world.take_player(id);
    assert!(!human_playing(&world, view));
}
#[test]
fn the_pending_effects_replay_and_the_media_and_units_walk() {
    let mut l = Log::default();
    l.f.mB234 = true;
    l.pending = vec![false, true];
    apply_pending(&mut l);
    assert_eq!(l.log, [Execute(1)]);
    assert_eq!((l.f.mTriggerTimer, l.f.mB234), (TRIGGER_INTERVAL, false));
    l.log.clear();
    l.media = 2;
    unload_media(&mut l, false);
    assert_eq!(l.log, [Unload(0), Unload(1)]);
    unload_media(&mut l, true);
    assert!(l.log.ends_with(&[Unload(0), Unload(1), ClearMedia]));
    l.objects = 1;
    replace_unit(&mut l, 7, -1);
    assert_eq!(l.log.last(), Some(&Replace(0, 7, -1)));
}
