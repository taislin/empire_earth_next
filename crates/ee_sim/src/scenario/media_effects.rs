//! Presentation effects execute synchronously against the active scenario run.

pub trait MediaEffects {
    fn flare(&mut self, player: i32, tile: (i32, i32));
    fn play_sound(&mut self);
    fn change_text(&mut self, section: u32, clear: bool);
    fn expand_message(&mut self);
    fn dialogue(&mut self, cinematic: bool);
    fn display_empty(&mut self);
    fn chat_log(&mut self);
    fn chat_box(&mut self);
    fn in_cinematic(&mut self) -> bool;
    fn dialog_idle(&mut self) -> bool;
    fn start_cinematic(&mut self);
    fn end_cinematic(&mut self);
    fn timed_not_run(&mut self);
    fn camera_reset(&mut self);
    fn camera_turn_reset(&mut self);
    fn camera_zoom(&mut self, level: f32);
    fn camera_key(&mut self, id: u32, duration: i32);
    fn camera_start(&mut self);
    fn camera_mode(&mut self);
    fn camera_move(&mut self, end: Option<u32>, start: Option<u32>, tracking: [bool; 2], duration: i32, level: f32);
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: super::host::Host> MediaEffects for T {
    fn flare(&mut self, player: i32, tile: (i32, i32)) {
        self.record(Trace::Flare, &[i64::from(player), i64::from(tile.0), i64::from(tile.1)]);
    }
    fn play_sound(&mut self) {
        self.record(Trace::PlaySound, &[]);
    }
    fn change_text(&mut self, section: u32, clear: bool) {
        self.record(Trace::ChangeText, &[i64::from(section), i64::from(clear)]);
    }
    fn expand_message(&mut self) {
        self.record(Trace::ExpandMessage, &[]);
    }
    fn dialogue(&mut self, cinematic: bool) {
        self.record(Trace::Dialogue, &[i64::from(cinematic)]);
    }
    fn display_empty(&mut self) {
        self.record(Trace::DisplayEmpty, &[]);
    }
    fn chat_log(&mut self) {
        self.record(Trace::ChatLog, &[]);
    }
    fn chat_box(&mut self) {
        self.record(Trace::ChatBox, &[]);
    }
    fn in_cinematic(&mut self) -> bool {
        self.record(Trace::InCinematic, &[]) != 0
    }
    fn dialog_idle(&mut self) -> bool {
        self.record(Trace::DialogIdle, &[]) != 0
    }
    fn start_cinematic(&mut self) {
        self.record(Trace::StartCinematic, &[]);
    }
    fn end_cinematic(&mut self) {
        self.record(Trace::EndCinematic, &[]);
    }
    fn timed_not_run(&mut self) {
        self.record(Trace::TimedNotRun, &[]);
    }
    fn camera_reset(&mut self) {
        self.record(Trace::CameraReset, &[]);
    }
    fn camera_turn_reset(&mut self) {
        self.record(Trace::CameraTurnReset, &[]);
    }
    fn camera_zoom(&mut self, level: f32) {
        self.record(Trace::CameraZoom, &[i64::from(level.to_bits())]);
    }
    fn camera_key(&mut self, id: u32, duration: i32) {
        self.record(Trace::CameraKey, &[i64::from(id), i64::from(duration)]);
    }
    fn camera_start(&mut self) {
        self.record(Trace::CameraStart, &[]);
    }
    fn camera_mode(&mut self) {
        self.record(Trace::CameraMode, &[]);
    }
    fn camera_move(&mut self, end: Option<u32>, start: Option<u32>, tracking: [bool; 2], duration: i32, level: f32) {
        self.record(
            Trace::CameraMove,
            &[
                end.map_or(-1, i64::from),
                start.map_or(-1, i64::from),
                i64::from(tracking[0]) | (i64::from(tracking[1]) << 1),
                i64::from(duration),
                i64::from(level.to_bits()),
            ],
        );
    }
}

use super::{elements::EESMMediaStrings, fields::EeScenarioEffectFields, store::ScenarioCameraKey};
use ee_base::math::types::{Ge3DPoint, GeTransformation};

fn edit_section(strings: &mut EESMMediaStrings, section: u32, description: Option<&[u8]>) {
    let target = match section {
        0 => &mut strings.mHints,
        1 => &mut strings.mInstructions,
        2 => &mut strings.mHistory,
        _ => return,
    };
    if let Some(description) = description {
        let mut text = target.bytes_vec();
        text.push(b'\n');
        text.extend_from_slice(description);
        target.assign_bytes(&text);
    } else {
        target.assign_str("");
    }
}

fn camera_key(offset: Ge3DPoint, focus: Ge3DPoint, offset_turn: GeTransformation, duration: i32) -> ScenarioCameraKey {
    ScenarioCameraKey {
        offset,
        focus,
        offset_turn,
        changed: duration == 0,
        rate: if duration == 0 { 0.0 } else { 1.0 / duration as f32 },
        ..Default::default()
    }
}

/// Keep the message alive while evaluating the speaker. Evaluation can run other
/// scenario code, so borrow neither the message nor its manager across that call.
fn queue_dialogue(
    owner: &dyn crate::world::game_hooks::GameWorld,
    effect: &EeScenarioEffectFields,
    text: &[u8],
    cinematic: bool,
    speaker: impl FnOnce(u32) -> Option<(u32, u32)>,
    sound: impl FnOnce() -> Vec<u8>,
    manager: impl FnOnce() -> Option<crate::ids::ScenarioManagerId>,
) {
    let id = owner.update(|world| {
        let store = world.scenario_mut();
        let id = store.new_message();
        let msg = store.message_mut(id).expect("new dialog message");
        msg.mText.assign_bytes(text);
        msg.mFields.mDuration = effect.mDuration.wrapping_mul(1000);
        msg.mFields.mIsCinematic = cinematic;
        id
    });
    if let Some((unit_type, unit_id)) = speaker(effect.mObject) {
        owner.update(|world| {
            let Some(msg) = world.scenario_mut().message_mut(id) else { return };
            msg.mFields.mUnitType = unit_type;
            msg.mFields.mScrollSpeed = effect.mIntValue1;
            msg.mFields.mUnitID = unit_id;
        });
    }
    let path = sound();
    owner.update(|world| {
        if let Some(msg) = world.scenario_mut().message_mut(id) {
            msg.mSound.assign_bytes(&path);
        }
    });
    let manager = manager();
    owner.update(|world| {
        let store = world.scenario_mut();
        if let Some(manager) = manager {
            store.queue_message(manager, id);
        }
        store.remove_message(id);
    });
}

#[cfg(not(test))]
mod live {
    use super::*;
    use crate::ids::ScenarioElementId;
    use crate::scenario::{
        cinematic,
        entry::{self, ScenarioGame},
        host::EeScenarioHost,
        lists::ScenarioElementKind,
        manager_compose,
        world_views::{self, ScenarioCameraCommand as Camera},
    };
    use crate::world::unit_arrays::VecMember;

    fn speaker<G: ScenarioGame>(scene: world_views::ScenarioContext<'_>, index: u32) -> Option<(u32, u32)> {
        let object = entry::current_element(scene, ScenarioElementKind::Objects, index as usize).expect("live object");
        entry::ee_scenario_en_object_evaluate::<G>(scene, entry::elem_ptr(object), false);
        scene.owner().inspect(|world| {
            let o = world.scenario().element(object).and_then(|o| o.as_object()).expect("live object");
            let id = *o.mUnits.as_slice().first()?;
            let unit = crate::units::uu_cases::world_unit_in(world, id);
            if unit == 0 {
                return None;
            }
            Some(
                crate::world::UnitView::from_world_handle(world, unit)
                    .map_or((0, 0), |u| (u.class_in(world).map_or(0, |k| k.unit_type() as u32), u.id())),
            )
        })
    }

    fn file_name(scene: world_views::ScenarioContext<'_>, effect: Option<ScenarioElementId>) -> Vec<u8> {
        effect
            .and_then(|id| {
                scene.owner().inspect(|w| w.scenario().element(id)?.as_effect().map(|e| e.mFileName.bytes_vec()))
            })
            .unwrap_or_default()
    }

    impl<G: ScenarioGame> MediaEffects for EeScenarioHost<'_, G> {
        fn flare(&mut self, player: i32, tile: (i32, i32)) {
            let handle = self.scene.player(player as usize).unwrap_or(0);
            crate::units::player_events::player_add(handle, tile, 3, handle, -1, true);
        }

        fn play_sound(&mut self) {
            let Some(run) = self.ctx.run_mut() else { return };
            let file = file_name(self.scene, entry::opt_elem_id(run.ctx.effect));
            let mut path = b"Sounds\\".to_vec();
            path.extend_from_slice(&G::sound_path());
            path.extend_from_slice(&file);
            crate::scenario::effect_bindings::register_loaded_sound(G::load_sound(&path), G::register_sound);
        }

        fn change_text(&mut self, section: u32, clear: bool) {
            G::scenario_form();
            if section <= 2 && (clear || self.ctx.run_mut().is_some()) {
                let desc = (!clear).then(|| {
                    entry::opt_elem_id(self.ctx.host().effect)
                        .and_then(|id| {
                            self.scene
                                .owner()
                                .inspect(|w| w.scenario().element(id)?.as_effect().map(|e| e.mDescription.bytes_vec()))
                        })
                        .unwrap_or_default()
                });
                entry::edit_current_scenario(self.scene, |s, id| {
                    if let Some(m) = s.manager_mut(id) {
                        edit_section(&mut m.media_strings, section, desc.as_deref());
                    }
                });
            }
            let sound = G::scenario_sound(crate::game_ids::EESoundID::kSoundTrumpets as u32);
            if sound != 0 {
                G::play_scenario_sound(sound);
            }
            G::blink_scenario();
        }

        fn expand_message(&mut self) {
            entry::expand_message::<G>(self.scene, self.ctx.run_mut().expect("effect run"));
        }

        fn dialogue(&mut self, cinematic: bool) {
            let scene = self.scene;
            let run = self.ctx.run_mut().expect("effect run");
            let effect = entry::opt_elem_id(run.ctx.effect).expect("live effect id");
            let fields = scene
                .owner()
                .inspect(|w| w.scenario().element(effect)?.as_effect().map(|e| e.mFields))
                .expect("live effect");
            queue_dialogue(
                scene.owner(),
                &fields,
                &run.text.bytes_vec(),
                cinematic,
                |id| speaker::<G>(scene, id),
                || {
                    let file = file_name(scene, Some(effect));
                    let mut path = G::sound_path();
                    path.extend_from_slice(&file);
                    path
                },
                || scene.manager(),
            );
        }

        fn display_empty(&mut self) {
            if self.ctx.run_mut().is_some() {
                G::display(&[]);
            }
        }

        fn chat_log(&mut self) {
            let run = self.ctx.run_mut().expect("effect run");
            let effect = entry::opt_elem_id(run.ctx.effect).expect("live effect id");
            let duration = self
                .scene
                .owner()
                .inspect(|w| w.scenario().element(effect)?.as_effect().map(|e| e.mFields.mDuration))
                .expect("live effect");
            G::chat_log(&run.text.bytes_vec(), duration.wrapping_mul(1000));
        }

        fn chat_box(&mut self) {
            if let Some(run) = self.ctx.run_mut() {
                G::display(&run.text.bytes_vec());
            }
        }

        fn in_cinematic(&mut self) -> bool {
            self.scene.cinematic()
        }

        fn dialog_idle(&mut self) -> bool {
            self.scene.owner().inspect(|w| {
                entry::current_manager_in(w)
                    .and_then(|id| w.scenario().manager(id))
                    .is_some_and(|m| !m.fields.mIsShowingDialog && m.messages.items.is_empty())
            })
        }

        fn start_cinematic(&mut self) {
            cinematic::start_cinematic(&mut self.scene.round::<G>());
        }

        fn end_cinematic(&mut self) {
            cinematic::end_cinematic(&mut self.scene.round::<G>());
        }

        fn timed_not_run(&mut self) {
            manager_compose::set_timed_has_run(
                &mut self.scene.round::<G>(),
                entry::opt_elem_id(self.ctx.host().effect),
                false,
            )
        }

        fn camera_reset(&mut self) {
            if let Some(camera) = G::camera() {
                camera.apply(Camera::ResetPath);
            }
        }

        fn camera_turn_reset(&mut self) {
            if let Some(camera) = G::camera() {
                camera.apply(Camera::TurnReset);
            }
        }

        fn camera_zoom(&mut self, level: f32) {
            if let Some(camera) = G::camera() {
                camera.apply(Camera::SetMode(3));
                camera.apply(Camera::SetZoom(level));
            }
        }

        fn camera_key(&mut self, id: u32, duration: i32) {
            let unit = self.scene.saved_unit(id as i32, |_, unit| unit as usize);
            if self.ctx.run_mut().is_some() {
                let key = camera_key(G::camera_offset(), G::unit_focus(unit), G::unit_turn(unit), duration);
                G::append_camera_key(key);
            }
        }

        fn camera_start(&mut self) {
            G::start_camera_path();
        }

        fn camera_mode(&mut self) {
            if let Some(camera) = G::camera() {
                camera.apply(Camera::SetMode(3));
            }
        }

        fn camera_move(
            &mut self,
            end: Option<u32>,
            start: Option<u32>,
            tracking: [bool; 2],
            duration: i32,
            level: f32,
        ) {
            let Some(state) = self.ctx.run_state_mut() else { return };
            let units = self.scene.owner().inspect(|world| {
                [end, start].map(|id| id.map_or(0, |id| crate::units::uu_cases::world_unit_in(world, id) as usize))
            });
            G::move_camera(units, [state.mEnd, state.mStart], tracking, duration as f32, level);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::store;

    #[test]
    fn change_text_selects_sections_and_preserves_the_leading_newline() {
        let mut strings = EESMMediaStrings::new();
        strings.mHints.assign_bytes(b"old");
        edit_section(&mut strings, 0, Some(b"hint"));
        edit_section(&mut strings, 1, Some(b"order"));
        edit_section(&mut strings, 2, Some(b"history"));
        edit_section(&mut strings, 3, Some(b"ignored"));
        assert_eq!(strings.mHints.bytes_vec(), b"old\nhint");
        assert_eq!(strings.mInstructions.bytes_vec(), b"\norder");
        assert_eq!(strings.mHistory.bytes_vec(), b"\nhistory");
        assert!(strings.mAftermath.bytes_vec().is_empty());
        edit_section(&mut strings, 2, None);
        assert!(strings.mHistory.bytes_vec().is_empty());
        strings.destroy();
    }

    #[test]
    fn camera_keys_preserve_transform_and_reciprocal_duration() {
        let mut turn = GeTransformation::IDENTITY;
        turn.set_orientation(ee_base::math::transform::RotationOrder::Ypr, 0.5, 0., 0.);
        let offset = Ge3DPoint { x: 1., y: 2., z: 3. };
        let focus = Ge3DPoint { x: 4., y: 5., z: 6. };
        let outer = camera_key(offset, focus, turn, 4);
        let inner = camera_key(focus, offset, GeTransformation::IDENTITY, 0);
        assert_eq!((inner.changed, inner.rate.to_bits()), (true, 0));
        assert_eq!((outer.changed, outer.rate), (false, 0.25));
        assert_eq!((outer.offset, outer.focus), (offset, focus));
        assert_eq!(outer.offset_turn, turn);
        assert_eq!(outer.view_turn, GeTransformation::IDENTITY);
        assert_eq!(camera_key(offset, focus, turn, -2).rate, -0.5);
    }

    #[test]
    fn nested_dialogue_queues_before_its_caller_and_preserves_speaker_defaults() {
        let manager = store::new_manager();
        let fields = EeScenarioEffectFields { mObject: 6, mDuration: 4, mIntValue1: -2, ..Default::default() };
        let owner = crate::scenario::world_views::fixture_scene(None).owner();
        queue_dialogue(
            owner,
            &fields,
            b"outer",
            true,
            |object| {
                assert_eq!(object, 6);
                let inner = EeScenarioEffectFields { mDuration: u32::MAX, ..fields };
                queue_dialogue(owner, &inner, b"inner", false, |_| None, Vec::new, || Some(manager));
                Some((17, 123))
            },
            || b"talk.wav".to_vec(),
            || Some(manager),
        );
        store::with_manager(manager, |m| {
            let [first, second] = &m.messages.items[..] else { panic!("two queued messages") };
            assert_eq!(first.mText.bytes_vec(), b"inner");
            assert_eq!(first.mFields.mDuration, u32::MAX.wrapping_mul(1000));
            assert!(!first.mFields.mIsCinematic);
            assert_eq!((first.mFields.mUnitType, first.mFields.mScrollSpeed), (0, -1));
            assert_eq!(second.mText.bytes_vec(), b"outer");
            assert_eq!(second.mSound.bytes_vec(), b"talk.wav");
            assert_eq!(second.mFields.mDuration, 4000);
            assert!(second.mFields.mIsCinematic);
            assert_eq!((second.mFields.mUnitType, second.mFields.mUnitID, second.mFields.mScrollSpeed), (17, 123, -2));
        })
        .expect("live manager");
        store::remove_manager(manager);
    }
}
