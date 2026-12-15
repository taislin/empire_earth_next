//! The scenario manager's C++ methods whose bodies were glue around a Rust call, whole in Rust: the capture records'
//! wrappers (`Evaluate`, `Execute`, `SetPlayerAttribute`, `ExpandTokens`, `FindPlacement`, the area queries,
//! `EEChangeUnit`, the manager's `Load`), the host contexts and stream tables each built (`EESMHostContext`,
//! `EESMStream`, the list and round hosts), the elements' `Load`/`Save`, `Copy`, `ReplaceUnit`, `SetName`,
//! `SetParent`, the area's methods and the manager's list entries. Scenario records and capture streams use
//! the simulation's world and scenario store.
//!
//! Each composition keeps the C++'s order of calls (the capture's seed before the run, the record after it).

// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;

/// Records and preference inputs for one scenario operation.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeScenarioHostContext {
    pub condition: *mut c_void,
    pub unit: *mut c_void,
    pub effect: *mut c_void,
    pub object: *mut c_void,
    pub difficulty: i32,
}

impl Default for EeScenarioHostContext {
    fn default() -> Self {
        let n = std::ptr::null_mut();
        EeScenarioHostContext { condition: n, unit: n, effect: n, object: n, difficulty: 0 }
    }
}

/// `IDS_SE_MAP_NONE` ("<NONE>"): a media name meaning no file.
pub const EE_SCENARIO_IDS_SE_MAP_NONE: u16 = 20009;

/// A media kind's folder and its two extensions (`GetMediaFile`: 0 movie, 1 sound, 2 map picture).
pub fn media_folder(kind: usize) -> (&'static str, [&'static str; 2]) {
    [("Movies\\", [".bik", ".bik"]), ("Sounds\\", [".wav", ".mp3"]), ("Scenarios\\", [".jpg", ".jpg"])][kind]
}

/// `GetMediaFile`'s search: no file for a name of `none` or empty; else the first of the two names found in the
/// folder (`find(path)` true when found), as found or, with `prefix`, with the campaign's prefix before its name;
/// `Err(first name)` when neither is found.
pub fn media_file(
    name: &str,
    none: &str,
    kind: usize,
    prefix: Option<&str>,
    find: &mut dyn FnMut(&str) -> bool,
) -> Result<Option<String>, String> {
    if name == none || name.is_empty() {
        return Ok(None);
    }
    let (folder, extensions) = media_folder(kind);
    let files = [format!("{name}{}", extensions[0]), format!("{name}{}", extensions[1])];
    for f in &files {
        let path = format!("{folder}{f}");
        if find(&path) {
            return Ok(Some(match prefix {
                Some(p) => format!("{folder}{p}{f}"),
                None => path,
            }));
        }
    }
    Err(files[0].clone())
}

/// The capture's wrapper of a run (the C++'s `if (!Active()) return run(); seed; r = run(); record(r, seed)`).
pub fn captured<R: Copy>(
    active: bool,
    seed: &mut dyn FnMut() -> u32,
    run: &mut dyn FnMut() -> R,
    record: &mut dyn FnMut(R, u32),
) -> R {
    if !active {
        return run();
    }
    let s = seed();
    let r = run();
    record(r, s);
    r
}

/// Scenario object lists contain unsigned saved ids, including high player slots.
fn replace_ids(ids: &mut [u32], old: i32, new: i32) {
    for id in ids {
        if *id == old as u32 {
            *id = new as u32;
        }
    }
}

#[cfg(not(test))]
pub use game::*;

#[cfg(not(test))]
pub mod game {
    use crate::scenario::host::ScenarioRead;
    use std::ffi::c_void;

    use super::*;
    use crate::scenario::area;
    use crate::scenario::area_fields::{self, EeScenarioAreaRect};
    use crate::scenario::elements::{self, EESMArea};
    use crate::scenario::host::EeScenarioHost;
    use crate::scenario::lists::{self, LiveLists};
    use crate::scenario::round::EeScenarioRoundHost;
    use crate::scenario::sm_capture::EeScenarioCapVersion;
    use crate::scenario::sm_capture_game as cap;
    use crate::scenario::stream::EeScenarioStream;
    use crate::scenario::{cinematic, objeval, placement, text, trigger_members};
    use crate::world::unit_arrays::VecMember;

    /// Engine-owned state and presentation for one scenario execution.
    pub trait ScenarioGame:
        crate::scenario::effect_bindings::EffectBindings + crate::scenario::effect_bindings::ScenarioServices
    {
        const GROUP_MARKER: crate::units::ag::MarkerSender;
        fn last_checksum() -> u32;
        fn checksum(flags: u32) -> u32;
        fn restore_checksum(value: u32) -> u32;
        fn tick_seconds() -> f32;
        fn dialog_paused() -> bool;
        fn line_start() -> [f32; 2];
        fn side_scroll_speed() -> f32;
        fn camera() -> Option<crate::scenario::world_views::ScenarioCamera>;
        fn camera_set_start(x: f32, y: f32);
        fn letterbox() -> f32;
        fn latency(value: u32);
        fn hide_messages();
        fn stop_sounds();
        fn letterbox_out();
        fn letterbox_in();
        fn fade_in();
        fn save_game_speed() -> f32;
        fn restore_game_speed();
        fn close_main_form();
        fn ui_state(state: u32);
        fn cursor_lock(locked: bool);
        fn mouse_pointer(index: i32);
        fn center_mouse();
        fn post_dialog(msg: &elements::EESMDialogMessage);
        fn message_move(unit: u64, scroll_speed: i32, facing: bool);
        fn unload_media(player: u32, unit_class: i32);
    }

    impl<'w> v::ScenarioContext<'w> {
        pub(crate) fn round<G>(self) -> EeScenarioRoundHost<'w, G> {
            EeScenarioRoundHost::new(self.manager().expect("live manager"), None, self)
        }
    }
    /// Retain only the caller's published view over callbacks. Resolve the current
    /// manager anew even when a preceding operation used the same world.
    pub fn with_current_round<G: ScenarioGame>(
        owner: &dyn crate::world::game_hooks::GameWorld,
        view: crate::world::WorldView<'_>,
        operation: impl FnOnce(&mut EeScenarioRoundHost<'_, G>),
    ) {
        let scene = v::ScenarioContext { owner: Some(owner), ..v::ScenarioContext::from(view) };
        operation(&mut scene.round());
    }
    /// Read the manager alongside its store without re-entering global World access.
    pub(crate) fn current_manager_in(world: &crate::World) -> Option<crate::ids::ScenarioManagerId> {
        let view = crate::world::view::WorldView::from_world(world)?;
        crate::ids::ScenarioManagerId::from_raw(view.fields().get().mScenarioManager as usize as u64)
    }
    /// Resolve the active manager in the same borrow as its queued changes.
    /// Finish all game callbacks before entering this scope.
    pub(crate) fn edit_current_scenario(
        scene: v::ScenarioContext<'_>,
        edit: impl FnOnce(&mut store::ScenarioStore, crate::ids::ScenarioManagerId),
    ) {
        scene.owner().update(|world| {
            if let Some(manager) = current_manager_in(world) {
                edit(world.scenario_mut(), manager);
            }
        });
    }

    pub(crate) fn current_element(
        scene: v::ScenarioContext<'_>,
        kind: lists::ScenarioElementKind,
        index: usize,
    ) -> Option<crate::ids::ScenarioElementId> {
        scene.current_lists(|lists| lists.list(kind).get(index).copied())
    }
    fn unit_id(scene: v::ScenarioContext<'_>, unit: u64) -> i32 {
        if unit == 0 {
            return -1;
        }
        scene.owner().inspect(|world| world.units().get_by_handle(unit).map_or(0, |unit| unit.rts.mUnitID as i32))
    }
    fn elem_id(p: *mut c_void) -> crate::ids::ScenarioElementId {
        crate::ids::ScenarioElementId::from_raw(p as usize as u64).expect("live scenario element id")
    }
    pub(crate) fn opt_elem_id(p: *mut c_void) -> Option<crate::ids::ScenarioElementId> {
        crate::ids::ScenarioElementId::from_raw(p as usize as u64)
    }
    pub(crate) fn elem_ptr(id: crate::ids::ScenarioElementId) -> *mut c_void {
        core::ptr::with_exposed_provenance_mut(id.to_raw() as usize)
    }
    fn mgr_id(m: *mut c_void) -> crate::ids::ScenarioManagerId {
        crate::ids::ScenarioManagerId::from_raw(m as usize as u64).expect("live scenario manager id")
    }
    fn opt_mgr_id(m: *mut c_void) -> Option<crate::ids::ScenarioManagerId> {
        crate::ids::ScenarioManagerId::from_raw(m as usize as u64)
    }
    /// A copy of the manager `m`'s list `list` (`ScenarioElementKind`; a NULL manager's: empty).
    pub fn manager_list(m: *mut c_void, list: lists::ScenarioElementKind) -> Vec<crate::ids::ScenarioElementId> {
        let Some(mid) = opt_mgr_id(m) else {
            return Vec::new();
        };
        crate::scenario::store::with_manager(mid, |mgr| mgr.lists.list(list).clone()).unwrap_or_default()
    }
    fn save_version() -> EeScenarioCapVersion {
        let (major, minor) = crate::save_versions::CURRENT;
        version(major, minor)
    }
    fn version(major: u32, minor: u32) -> EeScenarioCapVersion {
        ((major as u64 as i64) << 32) | (minor as u32 as i64)
    }

    pub(crate) fn area_center<G: ScenarioGame>(scene: v::ScenarioContext<'_>, index: u32) -> (i32, i32) {
        area_center_tile::<G>(
            scene,
            current_element(scene, lists::ScenarioElementKind::Areas, index as usize).map_or_else(null, elem_ptr),
        )
    }

    pub(crate) fn area_state(scene: v::ScenarioContext<'_>, index: u32) -> Option<(bool, bool)> {
        scene.current_lists(|lists| {
            let area = &lists.area(index as usize)?.mFields;
            Some((area.is_unset(), area.is_off_map()))
        })
    }

    use crate::scenario::{
        cinematic::{Cinematic, Media},
        manager_compose::{self as mc, ManagerOps},
        round::Round,
        store, world_views as v,
    };
    impl<G> EeScenarioRoundHost<'_, G> {
        fn element(&self, kind: lists::ScenarioElementKind, index: usize) -> Option<crate::ids::ScenarioElementId> {
            self.scene
                .owner()
                .inspect(|world| world.scenario().manager(self.manager)?.lists.list(kind).get(index).copied())
        }
        fn len(&self, kind: lists::ScenarioElementKind) -> usize {
            self.scene
                .owner()
                .inspect(|world| world.scenario().manager(self.manager).map_or(0, |m| m.lists.list(kind).len()))
        }
        /// Resolve the current message and its target together. The camera
        /// can replace the queue, so the caller must ask again after clearing it.
        fn dialog_target(&self, index: usize) -> Option<(u64, i32)> {
            self.scene.owner().inspect(|world| {
                let fields = world.scenario().manager(self.manager)?.messages.items[index].mFields;
                let unit = crate::units::uu_cases::world_unit_in(world, fields.mUnitID as u32);
                Some((unit, fields.mScrollSpeed))
            })
        }
        /// Give the UI a detached copy. Dialog callbacks can replace the queue.
        fn with_message(&self, index: usize, post: impl FnOnce(&elements::EESMDialogMessage)) {
            let mut copy = self.scene.owner().inspect(|world| {
                world.scenario().manager(self.manager).expect("live manager").messages.items[index].clone_of()
            });
            post(&copy);
            copy.destroy();
        }
    }
    impl<G: ScenarioGame> Round for EeScenarioRoundHost<'_, G> {
        fn game_speed(&mut self) -> f32 {
            self.world().game_speed()
        }
        fn tick_seconds(&mut self) -> f32 {
            G::tick_seconds()
        }
        fn message_count(&mut self) -> usize {
            Cinematic::message_count(self)
        }
        fn dialog_paused(&mut self) -> bool {
            G::dialog_paused()
        }
        fn message_cinematic(&mut self, index: usize) -> bool {
            Cinematic::message_cinematic(self, index)
        }
        fn show_message(&mut self, index: usize) {
            cinematic::show_message(self, index)
        }
        fn hide_messages(&mut self) {
            cinematic::hide_messages(self)
        }
        fn human_playing(&mut self) -> bool {
            self.scene.owner().inspect(|world| cinematic::human_playing(world, self.world()))
        }
        fn in_cinematic(&mut self) -> bool {
            self.world().in_cinematic()
        }
        fn move_camera(&mut self) {
            mc::move_camera_to_start(self)
        }
        fn trigger_count(&mut self) -> usize {
            Cinematic::trigger_count(self)
        }
        fn evaluate_trigger(&mut self, index: usize) {
            let (trigger, time) = self.scene.owner().inspect(|world| {
                let m = world.scenario().manager(self.manager).expect("live manager");
                (m.lists.list(lists::ScenarioElementKind::Triggers)[index], m.fields.mTime)
            });
            ee_scenario_en_trigger_evaluate::<G>(elem_ptr(trigger), time, self.difficulty(), self.scene);
        }
        type Effect = crate::ids::ScenarioElementId;
        fn next_due(&mut self, cursor: &mut i32) -> Option<(Self::Effect, bool)> {
            let cinematic = self.world().in_cinematic();
            self.scene.owner().update(|world| {
                let manager = world.scenario_mut().manager_mut(self.manager).expect("live manager");
                let effects = manager.lists.list(lists::ScenarioElementKind::Effects);
                crate::scenario::round::next_due(&mut manager.timed, cursor, manager.fields.mTime, cinematic, |index| {
                    effects.get(index as usize).copied()
                })
            })
        }
        fn execute(&mut self, effect: Self::Effect, cinematic: bool) {
            ee_scenario_en_effect_execute::<G>(self.scene, elem_ptr(effect), cinematic);
        }
        fn finish_round(&mut self) {
            self.scene.owner().update(|world| {
                let mgr = world.scenario_mut().manager_mut(self.manager).expect("live manager");
                mgr.timed.erase_run();
                mgr.fields.mTriggerTimer = 0.0;
                elements::clear_wide(&mut mgr.data.mLastChatText);
            });
        }
        fn capture(&mut self, human: bool) {
            if self.scene.capturing() {
                cap::ee_scenario_cap_update::<G>(
                    self.scene,
                    core::ptr::without_provenance_mut(self.manager.to_raw() as usize),
                    human,
                    save_version(),
                );
            }
        }
        fn letterbox(&mut self) -> f32 {
            G::letterbox()
        }
        fn exit_cinematic(&mut self) {
            cinematic::exit_cinematic(self)
        }
    }
    impl<G: ScenarioGame> Cinematic for EeScenarioRoundHost<'_, G> {
        fn in_cinematic(&mut self) -> bool {
            self.world().in_cinematic()
        }
        fn set_in_cinematic(&mut self, enabled: bool) {
            v::set_in_cinematic(self.world(), enabled)
        }
        fn latency(&mut self, ms: u32) {
            G::latency(ms)
        }
        fn trigger_count(&mut self) -> usize {
            self.len(lists::ScenarioElementKind::Triggers)
        }
        fn trigger(&mut self, index: usize) -> Option<crate::ids::ScenarioElementId> {
            self.element(lists::ScenarioElementKind::Triggers, index)
        }
        fn edit_trigger(
            &mut self,
            id: crate::ids::ScenarioElementId,
            edit: impl FnOnce(&mut crate::scenario::fields::EeScenarioTriggerFields),
        ) {
            self.scene.owner().update(|world| {
                if let Some(tr) = world.scenario_mut().element_mut(id).and_then(|e| e.as_trigger_mut()) {
                    edit(&mut tr.mFields);
                }
            });
        }
        fn post_hide(&mut self) {
            G::hide_messages()
        }
        fn message_count(&mut self) -> usize {
            self.scene.owner().inspect(|world| world.scenario().manager(self.manager).map_or(0, |m| m.messages.len()))
        }
        fn message_cinematic(&mut self, index: usize) -> bool {
            self.scene.owner().inspect(|world| {
                world.scenario().manager(self.manager).expect("live manager").messages.items[index].mFields.mIsCinematic
            })
        }
        fn message_erase(&mut self, index: usize) {
            self.scene.owner().update(|world| {
                if let Some(m) = world.scenario_mut().manager_mut(self.manager) {
                    m.messages.erase(index);
                }
            });
        }
        fn num_players(&mut self) -> u32 {
            self.world().num_players() as u32
        }
        fn delay_wonders(&mut self, index: u32, elapsed: i32) {
            if let Some(player) = self.world().player(index as usize).map(|p| p.handle()) {
                crate::units::player_rest::delay_wonder_timers(
                    &mut crate::units::player_rest::game::Game,
                    player,
                    elapsed,
                )
            }
        }
        fn letterbox_out(&mut self) {
            G::letterbox_out()
        }
        fn restore_camera(&mut self) {
            if let Some(camera) = G::camera() {
                camera.restore_camera(self.scene.owner(), self.manager)
            }
        }
        fn restore_game_speed(&mut self) {
            G::restore_game_speed()
        }
        fn form_ui_state(&mut self, state: u32) {
            G::ui_state(state)
        }
        fn form_cursor_lock(&mut self, lock: bool) {
            G::cursor_lock(lock)
        }
        fn mouse_pointer(&mut self, cursor: i32) {
            G::mouse_pointer(cursor);
        }
        fn mouse_center(&mut self) {
            G::center_mouse()
        }
        fn fade_in(&mut self) {
            G::fade_in()
        }
        fn stop_sounds(&mut self) {
            G::stop_sounds()
        }
        fn save_game_speed(&mut self) {
            G::save_game_speed();
        }
        fn close_main_form(&mut self) {
            G::close_main_form()
        }
        fn save_camera(&mut self) {
            if let Some(camera) = G::camera() {
                camera.save_camera(self.scene.owner(), self.manager)
            }
        }
        fn unselect(&mut self, index: u32) {
            crate::units::player_body::unselect_all_units(
                &mut crate::units::group_host::GameGroups,
                self.world().player(index as usize).map(|p| p.handle()).unwrap_or(0),
            );
        }
        fn copy_selection(&mut self, index: u32) {
            v::copy_selection(self.scene, index)
        }
        fn letterbox_in(&mut self) {
            G::letterbox_in()
        }
        fn pending_count(&mut self) -> usize {
            self.len(lists::ScenarioElementKind::Pending)
        }
        fn execute_pending(&mut self, index: usize) {
            if let Some(id) = self.element(lists::ScenarioElementKind::Pending, index) {
                ee_scenario_en_effect_execute::<G>(self.scene, elem_ptr(id), false);
            }
        }
        fn object_count(&mut self) -> usize {
            self.len(lists::ScenarioElementKind::Objects)
        }
        fn replace_object_unit(&mut self, index: usize, old: i32, new: i32) {
            self.scene.owner().update(|world| {
                let store = world.scenario_mut();
                let id =
                    store.manager(self.manager).expect("live manager").lists.list(lists::ScenarioElementKind::Objects)
                        [index];
                let object = store.element_mut(id).and_then(|e| e.as_object_mut()).expect("live object");
                replace_ids(object.mUnits.as_mut_slice(), old, new);
            });
        }
        fn message_voiced(&mut self, index: usize) -> bool {
            self.scene.owner().update(|world| {
                world
                    .scenario_mut()
                    .manager_mut(self.manager)
                    .is_some_and(|m| !m.messages.as_mut_slice()[index].mSound.bytes_vec().is_empty())
            })
        }
        fn post_dialog(&mut self, index: usize) {
            self.with_message(index, G::post_dialog)
        }
        fn message_scroll(&mut self, index: usize) -> Option<i32> {
            let (unit, speed) = self.dialog_target(index)?;
            (unit != 0).then_some(speed)
        }
        fn move_dialog(&mut self, index: usize, facing: bool) {
            if let Some(camera) = G::camera() {
                camera.clear_dialog_camera();
            }
            let (unit, speed) = self.dialog_target(index).expect("live manager");
            G::message_move(unit, speed, facing)
        }
    }
    impl<G: ScenarioGame> Media for EeScenarioRoundHost<'_, G> {
        fn media_count(&mut self) -> usize {
            self.scene
                .inspect_or_global(|w| w.scenario().manager(self.manager).map_or(0, |m| m.data.mUnitClassMedia.len()))
        }
        fn media_unload(&mut self, index: usize) {
            let entry = self
                .scene
                .inspect_or_global(|w| {
                    w.scenario().manager(self.manager).map(|m| m.data.mUnitClassMedia.as_slice()[index])
                })
                .expect("live manager");
            G::unload_media(entry.mPlayer as u32, entry.mUnitClass as i32);
        }
        fn media_clear(&mut self) {
            let manager = self.manager;
            self.scene.update_or_global(|w| {
                if let Some(m) = w.scenario_mut().manager_mut(manager) {
                    m.data.mUnitClassMedia.clear();
                }
            });
        }
    }
    impl<G: ScenarioGame> ManagerOps for EeScenarioRoundHost<'_, G> {
        fn delete_list(&mut self, kind: lists::ScenarioElementKind) {
            let manager = self.manager;
            self.scene.update_or_global(|world| world.scenario_mut().delete_list(manager, kind));
        }
        fn effect_index(&mut self, effect: crate::ids::ScenarioElementId) -> Option<u32> {
            self.scene
                .inspect_or_global(|w| {
                    w.scenario()
                        .manager(self.manager)?
                        .lists
                        .list(lists::ScenarioElementKind::Effects)
                        .iter()
                        .position(|id| *id == effect)
                })
                .map(|i| i as u32)
        }
        fn line_start(&mut self) -> [f32; 2] {
            G::line_start()
        }
        fn camera_zoom(&mut self) -> f32 {
            G::camera().map_or(0., |camera| camera.session.camera.zoom())
        }
        fn side_scroll_speed(&mut self) -> f32 {
            G::side_scroll_speed()
        }
        fn camera_set_start(&mut self, at: [f32; 2]) {
            G::camera_set_start(at[0], at[1]);
        }
    }

    pub(crate) fn object_write<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        o: *mut c_void,
        edit: objeval::ObjectEdit,
    ) {
        use objeval::ObjectEdit;
        let id = elem_id(o);
        if let ObjectEdit::CopyParent(index) = edit {
            let parent =
                scene.current_lists(|lists| lists.object(index).map_or_else(Vec::new, |obj| obj.mUnits.items.clone()));
            scene.owner().update(|w| {
                let obj = w.scenario_mut().element_mut(id).and_then(|e| e.as_object_mut()).expect("live object");
                obj.mUnits.assign(&parent);
            });
            return;
        }
        if matches!(edit, ObjectEdit::Shuffle) {
            let mut items = scene.owner().inspect(|w| {
                w.scenario().element(id).and_then(|e| e.as_object()).expect("live object").mUnits.items.clone()
            });
            let mut empty = EeScenarioHostContext::default();
            let mut h = host::<G>(&mut empty, scene);
            crate::scenario::condition::shuffle(&mut h, &mut items);
            scene.owner().update(|w| {
                let obj = w.scenario_mut().element_mut(id).and_then(|e| e.as_object_mut()).expect("live object");
                obj.mUnits.assign(&items);
            });
            return;
        }
        scene.owner().update(|w| {
            let obj = w.scenario_mut().element_mut(id).and_then(|e| e.as_object_mut()).expect("live object");
            let units = &mut obj.mUnits;
            match edit {
                ObjectEdit::CopyParent(_) | ObjectEdit::Shuffle => unreachable!(),
                ObjectEdit::Clear => units.clear(),
                ObjectEdit::Erase(index) => units.remove(index),
                ObjectEdit::Truncate(len) => units.with(|v| v.truncate(len)),
            }
        });
    }

    /// The object reads of the record (objeval.rs, placement.rs): a unit count and id of the context's object or of
    /// the manager's object `a`; else None.
    fn object_read(
        scene: v::ScenarioContext<'_>,
        ctx: &crate::scenario::host::ScenarioHostTarget<'_>,
        op: ScenarioRead,
    ) -> Option<i64> {
        let (object, unit) = match op {
            ScenarioRead::ContextUnitCount => (None, None),
            ScenarioRead::ContextUnitAt(index) => (None, Some(index)),
            ScenarioRead::ObjectUnitCount(index) => (Some(index), None),
            ScenarioRead::ObjectUnitAt(index, unit) => (Some(index), Some(unit)),
            _ => return None,
        };
        Some(scene.current_lists(|lists| {
            let object = match object {
                Some(index) => lists.object(index as usize),
                None => lists.object_by_id(elem_id(ctx.host().object)),
            }
            .expect("live object");
            let units = object.mUnits.as_slice();
            unit.map_or(units.len() as i64, |index| i64::from(units[index as usize]))
        }))
    }

    /// Reads still needed after the world and player queries in `Host::read`.
    pub(crate) fn read<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        ctx: &mut crate::scenario::host::ScenarioHostTarget<'_>,
        op: ScenarioRead,
    ) -> i64 {
        if let Some(v) = object_read(scene, ctx, op) {
            return v;
        }
        if op == ScenarioRead::CaptureSeed {
            // the capture's seed (-1 outside a capture)
            return if scene.capturing() { scene.seed() as i64 } else { -1 };
        }
        let hctx = ctx.host_mut();
        crate::scenario::host_native::read::<G>(scene, hctx, op)
    }

    pub(crate) fn host_object(
        scene: v::ScenarioContext<'_>,
        index: i32,
    ) -> Option<crate::scenario::fields::EeScenarioObjectFields> {
        scene.current_lists(|lists| lists.object(index as u32 as usize).map(|o| o.mFields))
    }

    fn host<'a, G: ScenarioGame>(
        ctx: &'a mut EeScenarioHostContext,
        scene: v::ScenarioContext<'a>,
    ) -> EeScenarioHost<'a, G> {
        EeScenarioHost {
            ctx: crate::scenario::host::ScenarioHostTarget::Host(ctx),
            scene,
            game: std::marker::PhantomData,
        }
    }
    fn with_run<G: ScenarioGame>(
        e: *mut c_void,
        scene: v::ScenarioContext<'_>,
        f: impl FnOnce(&mut EeScenarioHost<'_, G>),
    ) {
        let mut run = crate::scenario::run_state::EeScenarioRun::new(e);
        let mut h = EeScenarioHost {
            ctx: crate::scenario::host::ScenarioHostTarget::Run(&mut run),
            scene,
            game: std::marker::PhantomData,
        };
        f(&mut h);
    }

    /// `to->Copy(*from)` of two elements of the Rust record kind `kind`.
    pub(crate) fn record_copy_for(
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        kind: lists::ScenarioElementKind,
        (to_id, from_id): (crate::ids::ScenarioElementId, crate::ids::ScenarioElementId),
    ) {
        let copy = |world: &mut crate::World| {
            let s = world.scenario_mut();
            if matches!(kind, lists::ScenarioElementKind::Triggers) {
                s.copy_trigger(to_id, from_id);
                return;
            }
            let Some((dst, src)) = s.get2_mut(to_id, from_id) else { return };
            match kind {
                lists::ScenarioElementKind::Areas => {
                    let (to, src) = (dst.as_area_mut().unwrap(), src.as_area().unwrap());
                    elements::assign_wide(&mut to.mName, &src.mName);
                    elements::assign_wide(&mut to.mText, &src.mText);
                    to.mFields.copy_from(&src.mFields);
                }
                lists::ScenarioElementKind::Objects => {
                    let (to, src) = (dst.as_object_mut().unwrap(), src.as_object().unwrap());
                    elements::assign_wide(&mut to.mName, &src.mName);
                    to.mFields = src.mFields;
                    if src.mFields.mIsSelectOnMap {
                        to.mUnits.assign(src.mUnits.as_slice());
                    }
                }
                lists::ScenarioElementKind::Effects | lists::ScenarioElementKind::Pending => {
                    dst.as_effect_mut().unwrap().copy_from(src.as_effect().unwrap());
                }
                _ => {
                    let (to, src) = (dst.as_condition_mut().unwrap(), src.as_condition().unwrap());
                    elements::assign_wide(&mut to.mName, &src.mName);
                    elements::assign_wide(&mut to.mText, &src.mText);
                    elements::assign_wide(&mut to.mChatText, &src.mChatText);
                    to.mFields = src.mFields;
                }
            }
        };
        match owner {
            Some(owner) => owner.update(copy),
            None => v::write_world(copy),
        }
    }

    pub fn destroy_manager_for<G: ScenarioGame>(
        owner: &dyn crate::world::game_hooks::GameWorld,
        manager: crate::ids::ScenarioManagerId,
    ) {
        let scene = v::ScenarioContext { owner: Some(owner), ..Default::default() };
        mc::destroy(&mut EeScenarioRoundHost::<G>::new(manager, None, scene));
        owner.update(|world| {
            world.scenario_mut().remove_manager(manager);
        });
    }

    pub fn destroy_manager<G: ScenarioGame>(manager: crate::ids::ScenarioManagerId) {
        mc::destroy(&mut EeScenarioRoundHost::<G>::new(manager, None, Default::default()));
        store::remove_manager(manager);
    }

    fn null() -> *mut c_void {
        std::ptr::null_mut()
    }

    // SAFETY (every entry below): the C++ member passes its live `this` and its arguments as its own declaration
    // names them, on the thread that owns the object; no Rust reference lives across a call back into the C++.

    // --------------------------------------------------------------------------------------- the condition
    /// `EESMCondition::Evaluate` (with the SMCE record).
    pub(crate) fn ee_scenario_en_condition_evaluate<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        c: *mut c_void,
        difficulty: i32,
    ) -> bool {
        let mut run = || {
            let mut ctx = EeScenarioHostContext { condition: c, difficulty, ..Default::default() };
            let mut h = host::<G>(&mut ctx, scene);
            let cond = scene
                .owner()
                .inspect(|w| {
                    w.scenario()
                        .element(elem_id(c))?
                        .as_condition()
                        .map(|cond| crate::scenario::condition::EeScenarioCondition::from(&cond.mFields))
                })
                .expect("live condition");
            crate::scenario::condition::evaluate(&mut h, &cond)
        };
        captured(scene.capturing(), &mut || scene.seed(), &mut run, &mut |r, s| {
            cap::ee_scenario_cap_condition::<G>(scene, c, r, s)
        })
    }

    /// `EESMCondition::Copy`: the name, text and chat text, then every number.
    pub fn ee_scenario_en_condition_copy(c: *mut c_void, from: *mut c_void) {
        crate::scenario::store::with_two_elements(elem_id(c), elem_id(from), |dst, src| {
            let (to, src) = (dst.as_condition_mut().unwrap(), src.as_condition().unwrap());
            elements::assign_wide(&mut to.mName, &src.mName);
            elements::assign_wide(&mut to.mText, &src.mText);
            elements::assign_wide(&mut to.mChatText, &src.mChatText);
            to.mFields = src.mFields;
        });
    }

    // ------------------------------------------------------------------------------------------ the object
    /// `EESMObject::Evaluate` (with the SMOB record).
    pub(crate) fn ee_scenario_en_object_evaluate<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        o: *mut c_void,
        include_dead: bool,
    ) -> bool {
        let run = || {
            let mut ctx = EeScenarioHostContext { object: o, ..Default::default() };

            let mut t = crate::scenario::objeval::ObjectTable {
                owner: scene.owner(),
                host: host::<G>(&mut ctx, scene),
                object: elem_id(o),
            };
            crate::scenario::objeval::evaluate(&mut t, include_dead)
        };
        if !scene.capturing() {
            return run();
        }
        let before = cap::ee_scenario_cap_object_begin::<G>(scene, o);
        let r = run();
        cap::ee_scenario_cap_object_end::<G>(scene, o, include_dead, r, &before);
        r
    }

    /// `EESMObject::PickUnitType`.
    pub(crate) fn ee_scenario_en_object_pick_unit_type<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        o: *mut c_void,
    ) -> i32 {
        let mut ctx = EeScenarioHostContext::default();

        let mut h = host::<G>(&mut ctx, scene);
        let filter = scene
            .owner()
            .inspect(|w| {
                w.scenario()
                    .element(elem_id(o))?
                    .as_object()
                    .map(|obj| crate::scenario::object::EeScenarioObjectFilter::from(&obj.mFields))
            })
            .expect("live object");
        crate::scenario::object::pick_unit_type(&mut h, &filter) as i32
    }

    /// `EESMObject::FindPlacement` (with the SMFP record; a retry is the whole call again without the random try).
    pub(crate) fn ee_scenario_en_find_placement<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        o: *mut c_void,
        unit_type: u32,
        x: &mut f32,
        y: &mut f32,
        try_random: bool,
    ) -> bool {
        let mut location = [*x, *y];
        let r = if !scene.capturing() {
            find_placement_uncaptured::<G>(scene, o, unit_type, &mut location, try_random)
        } else {
            let s = scene.seed();
            let r = find_placement_uncaptured::<G>(scene, o, unit_type, &mut location, try_random);
            let (px, py) = if r { (location[0], location[1]) } else { (0.0, 0.0) };
            cap::ee_scenario_cap_placement::<G>(scene, o, unit_type, try_random, r, [px, py], s);
            r
        };
        *x = location[0];
        *y = location[1];
        r
    }

    fn find_placement_uncaptured<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        o: *mut c_void,
        unit_type: u32,
        location: &mut [f32; 2],
        random: bool,
    ) -> bool {
        let (obj_fields, record) = scene.owner().inspect(|world| {
            let lists = store::ScenarioLists::new(world.scenario(), scene.manager());
            let fields = lists.object_by_id(elem_id(o)).expect("live object").mFields;
            let area = lists.area(fields.mArea as usize).map(|a| a.mFields.record());
            (fields, area)
        });
        let mut ctx = EeScenarioHostContext::default();

        let mut h = host::<G>(&mut ctx, scene);
        let result =
            placement::find_placement(&mut h, &obj_fields, record.as_ref(), unit_type as u32, random, location);
        if result == placement::EE_SCENARIO_PLACEMENT_RETRY {
            if !scene.capturing() {
                return find_placement_uncaptured::<G>(scene, o, unit_type, location, false);
            }
            let s = scene.seed();
            let r = find_placement_uncaptured::<G>(scene, o, unit_type, location, false);
            let (px, py) = if r { (location[0], location[1]) } else { (0.0, 0.0) };
            cap::ee_scenario_cap_placement::<G>(scene, o, unit_type, false, r, [px, py], s);
            return r;
        }
        result == placement::EE_SCENARIO_PLACEMENT_FOUND
    }

    /// `EESMObject::Copy`: the name, every number, the units when selected on the map.
    pub fn ee_scenario_en_object_copy(o: *mut c_void, from: *mut c_void) {
        crate::scenario::store::with_two_elements(elem_id(o), elem_id(from), |dst, src| {
            let (to, src) = (dst.as_object_mut().unwrap(), src.as_object().unwrap());
            elements::assign_wide(&mut to.mName, &src.mName);
            to.mFields = src.mFields;
            if src.mFields.mIsSelectOnMap {
                to.mUnits.assign(src.mUnits.as_slice());
            }
        });
    }

    pub(crate) fn object_set_name_for(
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        id: crate::ids::ScenarioElementId,
        name: &[u8],
    ) {
        let assign = |world: &mut crate::World| {
            let obj = world.scenario_mut().element_mut(id).and_then(|e| e.as_object_mut()).expect("live object");
            obj.mName.assign_bytes(name);
            current_manager_in(world)
        };
        let manager = match owner {
            Some(owner) => owner.update(assign),
            None => v::write_world(assign),
        };
        if let Some(manager) = manager {
            lists::rename_object_conditions(&mut LiveLists::for_owner(owner, manager), elem_ptr(id));
        }
    }

    /// `EESMObject::SetName` (the manager renames the conditions that use the object).
    pub fn ee_scenario_en_object_set_name(o: *mut c_void, name: &[u8]) {
        object_set_name_for(None, elem_id(o), name);
    }

    pub fn object_set_parent_for(
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        id: crate::ids::ScenarioElementId,
        parent: i32,
    ) {
        let set_field = |world: &mut crate::World| {
            let obj = world.scenario_mut().element_mut(id).and_then(|e| e.as_object_mut()).expect("live object");
            obj.mFields.mParent = parent as u32;
            current_manager_in(world)
        };
        let manager = match owner {
            Some(owner) => owner.update(set_field),
            None => v::write_world(set_field),
        };
        if let Some(manager) = manager {
            lists::set_parent(&mut LiveLists::for_owner(owner, manager), elem_ptr(id), parent);
        }
    }

    /// `EESMObject::SetParent` (the manager breaks a cycle).
    pub fn ee_scenario_en_object_set_parent(o: *mut c_void, parent: i32) {
        object_set_parent_for(None, elem_id(o), parent);
    }

    /// `EEChangeUnit` (with the SMCU record: the unit read again by id after, as a kill may free it).
    pub(crate) fn ee_scenario_en_change_unit<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        unit: u64,
        change: crate::scenario::effect_types::AttributeChange,
        maximum: u32,
        random: bool,
    ) {
        let crate::scenario::effect_types::AttributeChange { attribute, percent, amount: minimum, mode } = change;
        let s = if scene.capturing() { scene.seed() } else { 0 };
        let id = unit_id(scene, unit);
        {
            let mut h = crate::scenario::host_native::LiveChange::<G>::new(scene, unit);
            crate::scenario::unit_change::change_unit(&mut h, attribute, percent, minimum, maximum, random, mode);
        }
        if scene.capturing() {
            let args: [i32; 7] = [attribute as i32, percent as i32, id, minimum, maximum as i32, random as i32, mode];
            let after = if id >= 0 { scene.saved_unit(id, |_, unit| unit) } else { 0 };
            cap::ee_scenario_cap_unit_change::<G>(
                scene,
                crate::scenario::sm_capture::ChangeTarget::Unit(after),
                &args,
                s,
                save_version(),
            );
        }
    }

    // ----------------------------------------------------------------------------------------- the trigger
    /// `EESMTrigger::Evaluate` (with the SMTE record).
    fn ee_scenario_en_trigger_evaluate<G: ScenarioGame>(
        t: *mut c_void,
        time: f32,
        difficulty: i32,
        scene: v::ScenarioContext<'_>,
    ) {
        let run = || {
            let mut ctx = EeScenarioHostContext { difficulty, ..Default::default() };
            let mut h = host::<G>(&mut ctx, scene);
            trigger_members::evaluate_trigger(&mut h, elem_id(t), time, scene);
        };
        if !scene.capturing() {
            run();
            return;
        }
        let before = cap::trigger_before_in(scene, elem_id(t));
        let s = scene.seed();
        run();
        cap::ee_scenario_cap_trigger::<G>(t, &before, scene, time, s);
    }

    // ------------------------------------------------------------------------------------------ the effect
    /// `EESMEffect::SetPlayerAttribute` (with the SMPA record).
    pub(crate) fn ee_scenario_en_effect_set_player_attribute<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        e: *mut c_void,
        player: i32,
        attribute: u32,
        mode: i32,
        amount: i32,
    ) {
        let mut run = || {
            let mut ctx = EeScenarioHostContext { effect: e, ..Default::default() };
            let mut h = host::<G>(&mut ctx, scene);
            crate::scenario::player::set_player_attribute(&mut h, player, attribute, mode, amount);
        };
        captured(scene.capturing(), &mut || scene.seed(), &mut run, &mut |(), s| {
            cap::ee_scenario_cap_player_attribute::<G>(scene, player, attribute, mode, amount, s, save_version())
        });
    }

    /// `EESMEffect::Execute` (with the SMEX record; the run's context the C++'s EESMEffectRun).
    fn ee_scenario_en_effect_execute<G: ScenarioGame>(scene: v::ScenarioContext<'_>, e: *mut c_void, cinematic: bool) {
        let mut run = || {
            let fields = scene
                .owner()
                .inspect(|w| w.scenario().element(elem_id(e))?.as_effect().map(|ef| ef.mFields))
                .expect("live effect");
            with_run::<G>(e, scene, |h| crate::scenario::effect::execute(h, &fields, cinematic));
        };
        captured(scene.capturing(), &mut || scene.seed(), &mut run, &mut |(), s| {
            cap::ee_scenario_cap_effect::<G>(scene, e, cinematic, s, save_version())
        });
    }

    /// `EESMEffect::CreateUnits`: on its own effect run, the effect's object (none: nothing); create.rs's units, which
    /// become the object's units when it made any.
    pub(crate) fn ee_scenario_en_effect_create_units<G: ScenarioGame>(scene: v::ScenarioContext<'_>, e: *mut c_void) {
        with_run::<G>(e, scene, |h| {
            let index = scene
                .owner()
                .inspect(|w| w.scenario().element(elem_id(e))?.as_effect().map(|ef| ef.mFields.mObject))
                .expect("live effect");
            let Some(object) = current_element(scene, lists::ScenarioElementKind::Objects, index as usize) else {
                return;
            };
            h.ctx.host_mut().object = core::ptr::with_exposed_provenance_mut(object.to_raw() as usize);
            let fields = scene
                .owner()
                .inspect(|w| w.scenario().element(object)?.as_object().map(|o| o.mFields))
                .expect("live object");
            if crate::scenario::create::create_units(h, index as i32, &fields) {
                let created = &h.ctx.run_state_mut().expect("effect run").lists().created;
                if !created.is_empty() {
                    scene.owner().update(|w| {
                        if let Some(o) = w.scenario_mut().element_mut(object).and_then(|e| e.as_object_mut()) {
                            o.mUnits.assign(created);
                        }
                    });
                }
            }
        });
    }

    /// Snapshot the source before expanding tokens, since expansion can call back into the scenario store.
    pub(crate) fn expand_message<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        run: &mut crate::scenario::run_state::EeScenarioRun,
    ) {
        let effect = run.ctx.effect;
        let Some(kept) = opt_elem_id(effect).and_then(|id| {
            scene.owner().inspect(|w| w.scenario().element(id)?.as_effect().map(|e| e.mMessage.bytes_vec()))
        }) else {
            return;
        };
        let capture = scene.capturing();
        let s = if capture { scene.seed() } else { 0 };
        let mut ctx = EeScenarioHostContext { effect, ..Default::default() };
        let expanded = crate::scenario::tokens::expand_tokens(&mut host::<G>(&mut ctx, scene), &kept);
        let result = std::ffi::CString::new(expanded).unwrap_or_default();
        if capture {
            cap::ee_scenario_cap_tokens::<G>(scene, &kept, result.as_bytes(), s);
        }
        run.text.assign_bytes(result.as_bytes());
    }

    // ------------------------------------------------------------------------- the media strings, messages
    /// `EESMMediaStrings::Load` / `Save` (the seven strings).
    pub fn ee_scenario_en_media_io(
        m: &mut crate::scenario::elements::EESMMediaStrings,
        file: *mut c_void,
        save: bool,
    ) -> i32 {
        super::super::stream::media_io(m, ee_base::fs::CppFile(file), save)
    }

    // ----------------------------------------------------------------------------------------- the manager
    /// `EEScenarioManager::Load` (with the SMSV record): `Reset`, then the manager's save.
    pub fn ee_scenario_en_manager_load(m: *mut c_void, file: *mut c_void, major: u32, minor: u32) -> i32 {
        manager_load_for(None, mgr_id(m), ee_base::fs::CppFile(file), (major, minor))
    }

    pub fn manager_load_for(
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        mid: crate::ids::ScenarioManagerId,
        file: ee_base::fs::CppFile,
        (major, minor): (u32, u32),
    ) -> i32 {
        // `Reset()`
        let recording = reset_manager_for(owner, mid);
        let r = manager_io_for(owner, mid, file, (major, minor), false);
        if recording.active() {
            let ptr = core::ptr::with_exposed_provenance_mut(mid.to_raw() as usize);
            cap::ee_scenario_cap_saved(&recording, ptr, 0, r, version(major, minor));
        }
        r
    }

    /// `EEScenarioManager::Save`.
    pub fn ee_scenario_en_manager_save(m: *mut c_void, file: *mut c_void, major: u32, minor: u32) -> i32 {
        manager_io_for(None, mgr_id(m), ee_base::fs::CppFile(file), (major, minor), true) as i32
    }

    pub(crate) fn manager_save_for(
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        mid: crate::ids::ScenarioManagerId,
        file: ee_base::fs::CppFile,
        version: (u32, u32),
    ) -> i32 {
        manager_io_for(owner, mid, file, version, true)
    }

    fn manager_io_for(
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        mid: crate::ids::ScenarioManagerId,
        file: ee_base::fs::CppFile,
        (major, minor): (u32, u32),
        save: bool,
    ) -> i32 {
        let read_mgr = |w: &crate::World| {
            let mgr = w.scenario().manager(mid)?;
            Some((mgr.fields, if save { mgr.timed.entries.clone() } else { Vec::new() }))
        };
        let (mut f, entries) = match owner {
            Some(owner) => owner.inspect(read_mgr),
            None => v::read_world(read_mgr),
        }
        .expect("live manager");
        let mut stream = EeScenarioStream::for_manager_with_owner(owner, file, mid, (major, minor));
        let r = if save {
            crate::scenario::manager::save(&mut stream, &f, &entries, minor)
        } else {
            crate::scenario::manager::load(&mut stream, &mut f, minor, &mut |e| {
                let push = |w: &mut crate::World| {
                    if let Some(mgr) = w.scenario_mut().manager_mut(mid) {
                        mgr.timed.entries.push(e);
                    }
                };
                match owner {
                    Some(owner) => owner.update(push),
                    None => v::write_world(push),
                }
            })
        };
        if !save {
            let put = |w: &mut crate::World| {
                if let Some(mgr) = w.scenario_mut().manager_mut(mid) {
                    mgr.fields = f;
                }
            };
            match owner {
                Some(owner) => owner.update(put),
                None => v::write_world(put),
            }
        }
        r
    }

    pub(crate) fn capture_class_change<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        args: &[i32; 7],
        player_id: i32,
        upgrade: Option<crate::ids::StatsHandle>,
        seed: u32,
    ) {
        cap::ee_scenario_cap_unit_change::<G>(
            scene,
            crate::scenario::sm_capture::ChangeTarget::Class { player_id, upgrade },
            args,
            seed,
            save_version(),
        );
    }

    /// Run this tick with the same difficulty preference for every trigger.
    pub fn update_manager<G: ScenarioGame>(
        manager: crate::ids::ScenarioManagerId,
        difficulty: i32,
        view: crate::world::WorldView<'_>,
        owner: &dyn crate::world::game_hooks::GameWorld,
        shared: &crate::world::game_hooks::SharedWorld,
    ) {
        let scene = v::ScenarioContext::live(view, owner, shared);
        let mut host = EeScenarioRoundHost::<G>::new(manager, Some(difficulty), scene);
        crate::scenario::round::update(&mut host);
    }

    pub fn add_pending_copy_for(
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        mid: crate::ids::ScenarioManagerId,
        effect: Option<crate::ids::ScenarioElementId>,
    ) {
        let add = |world: &mut crate::World| world.scenario_mut().add_pending_copy(mid, effect);
        match owner {
            Some(owner) => owner.update(add),
            None => v::write_world(add),
        }
    }

    /// Queue a detached effect copy. Editor replay also uses this with no running game.
    pub fn add_pending_copy(mid: crate::ids::ScenarioManagerId, effect: Option<crate::ids::ScenarioElementId>) {
        add_pending_copy_for(None, mid, effect);
    }

    pub fn reset_manager_for(
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        mid: crate::ids::ScenarioManagerId,
    ) -> std::sync::Arc<crate::app::capture::Recording> {
        let reset_fields = |world: &mut crate::World| {
            if let Some(mgr) = world.scenario_mut().manager_mut(mid) {
                crate::scenario::manager::reset(&mut mgr.fields, &mut mgr.timed);
            }
        };
        match owner {
            Some(owner) => owner.update(reset_fields),
            None => v::write_world(reset_fields),
        }
        lists::reset(&mut LiveLists::for_owner(owner, mid));
        let finish = |world: &mut crate::World| {
            if let Some(mgr) = world.scenario_mut().manager_mut(mid) {
                mgr.lists.list_mut(lists::ScenarioElementKind::Pending).clear();
            }
            world.shared.recording.clone()
        };
        match owner {
            Some(owner) => owner.update(finish),
            None => v::write_world(finish),
        }
    }

    pub fn reset_manager(mid: crate::ids::ScenarioManagerId) -> std::sync::Arc<crate::app::capture::Recording> {
        reset_manager_for(None, mid)
    }

    pub fn prepare_and_apply_pending<G: ScenarioGame>(
        view: crate::world::WorldView<'_>,
        owner: &dyn crate::world::game_hooks::GameWorld,
        shared: &crate::world::game_hooks::SharedWorld,
        prepare: bool,
    ) {
        let scene = v::ScenarioContext::live(view, owner, shared);
        if prepare {
            prepare_manager::<G>(scene);
        }
        cinematic::apply_pending(&mut scene.round::<G>());
    }

    fn prepare_manager<G: ScenarioGame>(scene: v::ScenarioContext<'_>) {
        let manager = scene.manager().expect("live manager");
        let mut h = EeScenarioRoundHost::<G>::new(manager, None, scene);
        cinematic::unload_media(&mut h, true);
        let mut ctx = EeScenarioHostContext::default();
        let mut sh = host::<G>(&mut ctx, scene);
        lists::prepare_media(sh.scene, &mut LiveLists::for_owner(sh.scene.owner, manager), &mut sh);
    }
    /// `EEScenarioManager::ExportText` (`export`) or `ImportTriggerText` (`kind`, `validate`) of the open `file`.
    pub fn transfer_text<F: crate::scenario::text_file::FormatError>(
        view: Option<crate::world::WorldView<'_>>,
        manager: Option<crate::ids::ScenarioManagerId>,
        mut stream: ee_base::fs::CppFile,
        export: bool,
        kind: u32,
        validate: bool,
    ) -> i32 {
        let mut stream = stream.as_file_mut();
        let file = stream.as_spec_mut();
        let scene = v::ScenarioContext { view, ..Default::default() };
        let manager = manager.or_else(|| scene.manager()).expect("live text manager");
        let mut doc = crate::scenario::text_file::Document::<F> {
            scene,
            manager,
            file,
            eof: false,
            format: std::marker::PhantomData,
        };
        let mut lists = LiveLists::new(manager);
        if export {
            text::export(&mut lists, &mut doc)
        } else {
            text::import(&mut lists, &mut doc, kind, validate)
        }
    }

    // -------------------------------------------------------------------------------------------- the area
    /// Run `f` on the live area `a` in [`crate::scenario::store::ScenarioStore`].
    fn with_area<R>(a: *mut c_void, f: impl FnOnce(&mut EESMArea) -> R) -> R {
        crate::scenario::store::with_area_mut(elem_id(a), f).expect("live area")
    }

    /// `EESMArea::SetAnchor`.
    pub fn ee_scenario_en_area_set_anchor(a: *mut c_void, x: i32, y: i32) {
        with_area(a, |area| {
            area.mFields.set_anchor(x, y);
            area.mTiles.clear();
        });
    }

    /// `EESMArea::SetRectangle` (as `GERectangle(left, top, right, bottom)`).
    pub fn ee_scenario_en_area_set_rectangle(a: *mut c_void, left: f32, top: f32, right: f32, bottom: f32) {
        with_area(a, |area| {
            area.mFields.set_rectangle(EeScenarioAreaRect { mBottom: bottom, mLeft: left, mRight: right, mTop: top });
            area.mTiles.clear();
        });
    }

    /// `EESMArea::Copy`: the name, the text, the numbers but the tile cache.
    pub fn ee_scenario_en_area_copy(a: *mut c_void, from: *mut c_void) {
        crate::scenario::store::with_two_elements(elem_id(a), elem_id(from), |dst, src| {
            let (to, src) = (dst.as_area_mut().unwrap(), src.as_area().unwrap());
            elements::assign_wide(&mut to.mName, &src.mName);
            elements::assign_wide(&mut to.mText, &src.mText);
            to.mFields.copy_from(&src.mFields);
        });
    }

    /// `EESMArea::ContainsUnit` (with the SMAR record kind 0).
    pub(crate) fn ee_scenario_en_area_contains_unit<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        a: *mut c_void,
        unit: *mut c_void,
    ) -> bool {
        let result = !unit.is_null() && {
            let mut ctx = EeScenarioHostContext { unit, ..Default::default() };

            let mut h = host::<G>(&mut ctx, scene);
            let record = scene
                .owner()
                .inspect(|w| w.scenario().element(elem_id(a))?.as_area().map(|area| area.mFields.record()))
                .expect("live area");
            area::contains_unit(&mut h, &record)
        };
        if scene.capturing() {
            let id = unit_id(scene, unit as u64);
            cap::ee_scenario_cap_area::<G>(scene, a, 0, id, 0, [result as i32, 0], 0);
        }
        result
    }

    /// `EESMArea::ContainsTile` (with the SMAR record kind 1).
    pub(crate) fn ee_scenario_en_area_contains_tile<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        a: *mut c_void,
        x: i32,
        y: i32,
    ) -> bool {
        let result = {
            let mut ctx = EeScenarioHostContext::default();

            let mut h = host::<G>(&mut ctx, scene);
            let record = scene
                .owner()
                .inspect(|w| w.scenario().element(elem_id(a))?.as_area().map(|area| area.mFields.record()))
                .expect("live area");
            area::contains_tile(&mut h, &record, x as i32, y as i32)
        };
        if scene.capturing() {
            cap::ee_scenario_cap_area::<G>(scene, a, 1, x, y, [result as i32, 0], 0);
        }
        result
    }

    fn area_center_tile<G: ScenarioGame>(scene: v::ScenarioContext<'_>, a: *mut c_void) -> (i32, i32) {
        let id = elem_id(a);
        let (x, y) = {
            let mut ctx = EeScenarioHostContext::default();

            let mut h = host::<G>(&mut ctx, scene);
            let mut record = scene
                .owner()
                .inspect(|w| w.scenario().element(id)?.as_area().map(|area| area.mFields.record()))
                .expect("live area");
            let tile = area::center_tile(&mut h, &mut record);
            scene.owner().update(|w| {
                let area = w.scenario_mut().element_mut(id).and_then(|e| e.as_area_mut()).expect("live area");
                area.mFields.mCenterTile.mX = record.center_x as i32;
                area.mFields.mCenterTile.mY = record.center_y as i32;
            });
            (tile.0 as i32, tile.1 as i32)
        };
        if scene.capturing() {
            cap::ee_scenario_cap_area::<G>(scene, a, 2, 0, 0, [x, y], 0);
        }
        (x, y)
    }

    /// `EESMArea::GetTiles` (with the SMAR record kind 3): the cache rebuilt when empty or unread for 3000 ticks,
    /// every read restarting the timer and returning a snapshot.
    pub(crate) fn ee_scenario_en_area_tiles<G: ScenarioGame>(
        scene: v::ScenarioContext<'_>,
        a: *mut c_void,
    ) -> Vec<[i32; 2]> {
        use crate::scenario::area_fields::EeScenarioAreaPoint;
        let (tick, stale) = scene.owner().update(|world| {
            let tick = crate::world::view::WorldView::from_world(world)
                .and_then(|w| w.physics())
                .map_or(0, |p| p.mCurrentTick as u32);
            let area = world.scenario_mut().element_mut(elem_id(a)).and_then(|e| e.as_area_mut()).expect("live area");
            let count = area.mTiles.len();
            let stale = if area.mFields.tiles_stale(count, tick) {
                area.mTiles.clear();
                Some(area.mFields.record())
            } else {
                None
            };
            (tick, stale)
        });
        let rebuilt = stale.map(|record| {
            let mut ctx = EeScenarioHostContext::default();

            let mut h = host::<G>(&mut ctx, scene);
            area::tiles(&mut h, &record)
                .into_iter()
                .map(|(x, y)| EeScenarioAreaPoint { mX: x as i32, mY: y as i32 })
                .collect::<Vec<_>>()
        });
        let capturing = scene.capturing();
        let (tiles_xy, time, hash) = scene.owner().update(|world| {
            let area = world.scenario_mut().element_mut(elem_id(a)).and_then(|e| e.as_area_mut()).expect("live area");
            if let Some(tiles) = rebuilt {
                area.mTiles.with(|v| v.extend_from_slice(&tiles));
            }
            area.mFields.mTilesTime = tick;
            let tiles_xy: Vec<[i32; 2]> = area.mTiles.as_slice().iter().map(|p| [p.mX, p.mY]).collect();
            let hash = if capturing {
                crate::scenario::object_reads::tiles_hash(area.mTiles.as_slice().iter().map(|p| (p.mX, p.mY)))
            } else {
                0
            };
            (tiles_xy, area.mFields.mTilesTime as i32, hash)
        });
        if scene.capturing() {
            cap::ee_scenario_cap_area::<G>(scene, a, 3, time, 0, [tiles_xy.len() as i32, 0], hash);
        }
        tiles_xy
    }

    /// The scenario manager's areas as the continent manager's `BuildRegions` reads them (`EEAIContinentManager`:
    /// for each area, [`area_fields::region_input`]), with their ids; empty without a manager.
    pub fn region_inputs(world: &crate::World) -> (Vec<crate::astar::manager::EeScenarioArea>, Vec<i32>) {
        let store = world.scenario();
        let Some(manager) = current_manager_in(world).and_then(|id| store.manager(id)) else {
            return Default::default();
        };
        manager
            .lists
            .list(lists::ScenarioElementKind::Areas)
            .iter()
            .map(|&area| {
                let fields = store.element(area).and_then(|element| element.as_area()).map(|a| &a.mFields);
                area_fields::region_input(fields)
            })
            .unzip()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_runs_once_without_the_capture() {
        let log = std::cell::RefCell::new(Vec::new());
        let r = captured(
            false,
            &mut || {
                log.borrow_mut().push("seed");
                7
            },
            &mut || {
                log.borrow_mut().push("run");
                true
            },
            &mut |_, _| log.borrow_mut().push("record"),
        );
        assert!(r);
        assert_eq!(*log.borrow(), vec!["run"]);
    }

    #[test]
    fn captured_takes_the_seed_before_the_run() {
        let log = std::cell::RefCell::new(Vec::new());
        let mut got = None;
        let r = captured(
            true,
            &mut || {
                log.borrow_mut().push("seed");
                7
            },
            &mut || {
                log.borrow_mut().push("run");
                5
            },
            &mut |r, s| {
                log.borrow_mut().push("record");
                got = Some((r, s));
            },
        );
        assert_eq!(r, 5);
        assert_eq!(got, Some((5, 7)));
        assert_eq!(*log.borrow(), vec!["seed", "run", "record"]);
    }

    #[test]
    fn media_files_are_searched_in_order() {
        let mut asked = Vec::new();
        // the second extension found, with the campaign prefix
        let r = media_file("intro", "<NONE>", 1, Some("pre_"), &mut |p| {
            asked.push(p.to_string());
            p.ends_with(".mp3")
        });
        assert_eq!(r, Ok(Some("Sounds\\pre_intro.mp3".to_string())));
        assert_eq!(asked, vec!["Sounds\\intro.wav", "Sounds\\intro.mp3"]);
        assert_eq!(media_file("map", "<NONE>", 2, None, &mut |_| true), Ok(Some("Scenarios\\map.jpg".into())));
        assert_eq!(media_file("<NONE>", "<NONE>", 2, None, &mut |_| true), Ok(None));
        assert_eq!(media_file("", "<NONE>", 1, None, &mut |_| true), Ok(None));
        assert_eq!(media_file("x", "<NONE>", 1, None, &mut |_| false), Err("x.wav".to_string()));
    }

    /// The trigger end operator (once EESMObject.cpp's static_assert).
    #[test]
    fn trigger_numbers() {
        assert_eq!(crate::scenario::ids::EE_SCENARIO_SM_TRIGGER_OPERATOR_END, 0);
    }

    #[test]
    fn replace_ids_changes_every_match() {
        let mut v = [3, 5, 3, 7, 0xff000012u32];
        replace_ids(&mut v, 3, 9);
        assert_eq!(v, [9, 5, 9, 7, 0xff000012]);
        replace_ids(&mut v, 0xff000012u32 as i32, -1);
        assert_eq!(v, [9, 5, 9, 7, u32::MAX]);
    }

    #[test]
    fn context_record_sizes_and_defaults() {
        assert_eq!(std::mem::size_of::<EeScenarioHostContext>(), 5 * std::mem::size_of::<usize>());
        let context = EeScenarioHostContext::default();
        assert!(context.condition.is_null() && context.unit.is_null());
        assert!(context.effect.is_null() && context.object.is_null());
        assert_eq!(context.difficulty, 0);
    }
}
