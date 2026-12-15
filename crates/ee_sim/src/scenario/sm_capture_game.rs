//! TEST ONLY: the scenario capture records' entry points (the hooks of ee/EEScenarioCapture.h forward here from
//! EEScenarioCapture.cpp) over the scenario records and game-specific capture queries. Absent from a
//! test binary (sm_capture.rs's tests use a table world).

#![cfg(not(test))]
// c_long is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;

use crate::scenario::sm_capture::{
    self, CaptureWorld, EeScenarioCapObjectBefore, EeScenarioCapTriggerBefore, EeScenarioCapVersion,
};

use super::lists::ScenarioElementKind;
use super::world_views::ScenarioContext;
use crate::scenario::entry::ScenarioGame;
use std::marker::PhantomData;

enum Physics {
    LastChecksum,
    Checksum(u32),
    RestoreChecksum(u32),
}
trait CaptureRead {
    fn camera_progress() -> (u32, u32);
    fn physics(query: Physics) -> i64;
}
struct Snapshot;
impl CaptureRead for Snapshot {
    fn camera_progress() -> (u32, u32) {
        (0, 0)
    }
    fn physics(_: Physics) -> i64 {
        unreachable!("serialized manager records do not sample live physics")
    }
}
struct Live<G>(PhantomData<G>);
impl<G: ScenarioGame> CaptureRead for Live<G> {
    fn camera_progress() -> (u32, u32) {
        G::camera().map_or((0, 0), |camera| (camera.path_progress)(&camera.session.camera))
    }
    fn physics(query: Physics) -> i64 {
        i64::from(match query {
            Physics::LastChecksum => G::last_checksum(),
            Physics::Checksum(flags) => G::checksum(flags),
            Physics::RestoreChecksum(saved) => G::restore_checksum(saved),
        })
    }
}
/// A record may sample the live world repeatedly, including after checksum
/// callbacks. Carry the view, never cached fields or a player reference.
struct Game<'w, T> {
    scene: ScenarioContext<'w>,
    source: PhantomData<T>,
}
impl<'w, T> Game<'w, T> {
    fn new(scene: ScenarioContext<'w>) -> Self {
        Self { scene, source: PhantomData }
    }
}
impl<T: CaptureRead> CaptureWorld for Game<'_, T> {
    fn owner(&self) -> &dyn crate::world::game_hooks::GameWorld {
        self.scene.owner()
    }
    fn commit(&mut self, record: crate::app::capture_record::Record) {
        if let Some(owner) = self.scene.recording {
            owner.commit(record.tag, &record.data);
        }
    }

    fn session<R>(&mut self, f: impl FnOnce(&mut sm_capture::CaptureSession) -> R) -> R {
        self.scene.owner().update(|world| f(world.scenario_mut().capture_mut()))
    }

    fn save_file(
        &mut self,
        kind: sm_capture::CaptureSave,
        object: u64,
        file: &mut ee_base::fs::spec::EeFsMemFileObj,
        version: EeScenarioCapVersion,
    ) -> i64 {
        use crate::scenario::entry::*;
        use sm_capture::CaptureSave;
        let file = core::ptr::from_mut(file).cast();
        let (major, minor) = ((version >> 32) as u32, version as u32);
        use super::stream::record_io_for;
        let owner = self.scene.owner;
        let save = |kind| {
            record_io_for(
                owner,
                kind,
                crate::ids::ScenarioElementId::from_raw(object).expect("live captured element"),
                ee_base::fs::CppFile(file),
                (major, minor),
                true,
            )
        };
        i64::from(match kind {
            CaptureSave::Trigger => save(ScenarioElementKind::Triggers),
            CaptureSave::Condition => save(ScenarioElementKind::Conditions),
            CaptureSave::Effect => save(ScenarioElementKind::Effects),
            CaptureSave::Object => save(ScenarioElementKind::Objects),
            CaptureSave::Area => save(ScenarioElementKind::Areas),
            CaptureSave::Manager => manager_save_for(
                owner,
                crate::ids::ScenarioManagerId::from_raw(object).expect("live captured manager"),
                ee_base::fs::CppFile(file),
                (major, minor),
            ),
            CaptureSave::Groups => self.scene.owner().update(|w| {
                w.player_by_handle_mut(object).map_or(0, |pl| {
                    crate::units::player_save_members::ee_units_statistics_file(
                        &mut pl.statistics,
                        &mut pl.stats_store,
                        crate::units::player_save::SaveCtx(file.expose_provenance()),
                        true,
                    )
                })
            }),
        })
    }

    fn seed(&mut self) -> u32 {
        self.scene.seed()
    }
    fn scene(&mut self) -> sm_capture::CaptureScene {
        sm_capture::CaptureScene {
            manager: self.scene.manager().map_or(0, |id| id.to_raw()),
            cinematic: self.scene.cinematic(),
            players: self.scene.players(),
        }
    }
    fn player(&mut self, index: usize) -> u64 {
        self.scene.player(index).unwrap_or(0)
    }
    fn group_counts(&mut self, player: u64) -> [u32; 2] {
        crate::units::group_host::with_lists(player, |gl| [gl.pending.len() as u32, gl.running.len() as u32])
    }
    fn list_len(&mut self, m: u64, list: ScenarioElementKind) -> usize {
        crate::ids::ScenarioManagerId::from_raw(m)
            .and_then(|id| {
                self.scene.inspect_or_global(|w| w.scenario().manager(id).map(|mgr| mgr.lists.list(list).len()))
            })
            .unwrap_or_default()
    }
    fn element(&mut self, m: u64, list: ScenarioElementKind, index: usize) -> u64 {
        crate::ids::ScenarioManagerId::from_raw(m)
            .and_then(|id| {
                self.scene.inspect_or_global(|w| {
                    w.scenario().manager(id).map(|mgr| mgr.lists.list(list).get(index).map_or(0, |e| e.to_raw()))
                })
            })
            .unwrap_or_default()
    }
    fn object_units(&mut self, object: u64) -> Vec<u32> {
        crate::ids::ScenarioElementId::from_raw(object)
            .and_then(|id| {
                self.scene.inspect_or_global(|w| w.scenario().element(id)?.as_object().map(|o| o.mUnits.items.clone()))
            })
            .unwrap_or_default()
    }
    fn last_checksum(&mut self) -> u32 {
        T::physics(Physics::LastChecksum) as u32
    }
    fn checksum(&mut self, flags: u32) -> u32 {
        T::physics(Physics::Checksum(flags)) as u32
    }
    fn restore_checksum(&mut self, sum: u32) {
        T::physics(Physics::RestoreChecksum(sum));
    }
    fn placed_after(&mut self, previous: Option<u64>) -> std::ops::ControlFlow<u32, u64> {
        // Only effect_world walks placements, after resolving the live manager.
        self.scene.owner().inspect(|world| super::world_views::capture_placed_after(world, previous))
    }
    fn unit_checksum(&mut self, unit: u64) -> u32 {
        crate::units::unit_calls::game::checksum(unit, 3) as u32
    }
    fn find_unit(&mut self, id: u32) -> u64 {
        self.scene.saved_unit(id as i32, |_, unit| unit)
    }
    fn behavior_index(&mut self, behavior: u64) -> i32 {
        use ee_data::tables::{ee_data_list_count, ee_data_list_get, EeDataList::UnitBehaviors};
        let mut index = -1;
        for i in 0..ee_data_list_count(UnitBehaviors) {
            if ee_data_list_get(UnitBehaviors, i as usize) as usize as u64 == behavior {
                index = i as i32;
            }
        }
        index
    }
    fn clock(&mut self) -> sm_capture::CaptureClock {
        super::world_views::capture_clock(self.scene.view, T::camera_progress)
    }
    fn text_bytes(&mut self, query: sm_capture::CaptureText) -> Option<Vec<u8>> {
        use crate::ids::{ScenarioElementId, ScenarioManagerId};
        use crate::scenario::sm_capture::CaptureText;
        match query {
            CaptureText::ConditionChat(p) => ScenarioElementId::from_raw(p).and_then(|id| {
                self.scene
                    .inspect_or_global(|w| w.scenario().element(id)?.as_condition().map(|c| c.mChatText.bytes_vec()))
            }),
            CaptureText::LastChat(p) => ScenarioManagerId::from_raw(p).and_then(|mid| {
                self.scene.inspect_or_global(|w| w.scenario().manager(mid).map(|m| m.data.mLastChatText.bytes_vec()))
            }),
            CaptureText::MediaSection(p, a) => ScenarioManagerId::from_raw(p).and_then(|mid| {
                self.scene.update_or_global(|w| {
                    w.scenario_mut().manager_mut(mid).map(|m| m.media_strings.section(a as usize).bytes_vec())
                })
            }),
        }
    }
    fn upgrade_fields(
        &mut self,
        upgrade: crate::ids::StatsHandle,
    ) -> crate::world::stats_fields::EeUnitsUnitClassUpgradeFields {
        self.scene.owner().inspect(|w| w.upgrade(upgrade.raw_u64()).map(|u| u.fields)).unwrap_or_default()
    }
}

fn h(p: *const c_void) -> u64 {
    p as usize as u64
}

// SAFETY (every function below): the C++ hooks pass live objects of the documented classes, on the simulation
// thread, while the capture records.

/// SMCE (`condition` an `EESMCondition*`).
pub(crate) fn ee_scenario_cap_condition<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    condition: *const c_void,
    result: bool,
    seed: u32,
) {
    sm_capture::condition(&mut Game::<Live<G>>::new(scene), h(condition), result, seed);
}

/// The trigger's state before its Evaluate (`trigger` an `EESMTrigger*`).
pub fn ee_scenario_cap_trigger_before(trigger: *const c_void) -> EeScenarioCapTriggerBefore {
    sm_capture::trigger_before(h(trigger))
}

pub(crate) fn trigger_before_in(
    scene: ScenarioContext<'_>,
    trigger: crate::ids::ScenarioElementId,
) -> EeScenarioCapTriggerBefore {
    sm_capture::trigger_before_in(scene.owner(), trigger.to_raw())
}

/// SMTE.
pub(crate) fn ee_scenario_cap_trigger<G: ScenarioGame>(
    trigger: *const c_void,
    before: &EeScenarioCapTriggerBefore,
    scene: ScenarioContext<'_>,
    time: f32,
    seed: u32,
) {
    sm_capture::trigger(&mut Game::<Live<G>>::new(scene), h(trigger), before, time, seed);
}

/// SMOB's state before (`object` an `EESMObject*`).
pub(crate) fn ee_scenario_cap_object_begin<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    object: *const c_void,
) -> EeScenarioCapObjectBefore {
    sm_capture::object_begin(&mut Game::<Live<G>>::new(scene), h(object))
}

/// SMOB.
pub(crate) fn ee_scenario_cap_object_end<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    object: *const c_void,
    include_dead: bool,
    result: bool,
    before: &EeScenarioCapObjectBefore,
) {
    sm_capture::object_end(&mut Game::<Live<G>>::new(scene), h(object), include_dead, result, before);
}

/// SMCP. The caller owns the optional list throughout capture.
pub(crate) fn ee_scenario_cap_players<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    kind: i32,
    single: bool,
    result: i32,
    players: Option<&[i32]>,
    seed: u32,
) {
    sm_capture::players(&mut Game::<Live<G>>::new(scene), kind, single, result, players, seed);
}

/// SMAR (`area` an `EESMArea*`).
pub(crate) fn ee_scenario_cap_area<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    area: *const c_void,
    kind: i32,
    a: i32,
    b: i32,
    [x, y]: [i32; 2],
    hash: u64,
) {
    sm_capture::area(
        &mut Game::<Live<G>>::new(scene),
        h(area),
        kind as i32,
        a as i32,
        b as i32,
        x as i32,
        y as i32,
        hash,
    );
}

/// SMEX and SMEW (`effect` an `EESMEffect*`; `version` the save version, major in the high 32 bits).
pub(crate) fn ee_scenario_cap_effect<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    effect: *const c_void,
    cinematic: bool,
    seed: u32,
    version: EeScenarioCapVersion,
) {
    sm_capture::effect(&mut Game::<Live<G>>::new(scene), h(effect), cinematic, seed, version);
}

/// SMSV (`manager` the `EEScenarioManager*`).
pub fn ee_scenario_cap_saved(
    recording: &crate::app::capture::Recording,
    manager: *const c_void,
    kind: i32,
    result: i32,
    version: EeScenarioCapVersion,
) {
    sm_capture::saved(
        &mut Game::<Snapshot>::new(ScenarioContext { recording: Some(recording), ..Default::default() }),
        h(manager),
        kind as i32,
        result as i32,
        version,
    );
}

/// SMUP (and every 120th round SMSV).
pub(crate) fn ee_scenario_cap_update<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    manager: *const c_void,
    human: bool,
    version: EeScenarioCapVersion,
) {
    sm_capture::update(&mut Game::<Live<G>>::new(scene), h(manager), human, version);
}

/// SMPA.
pub(crate) fn ee_scenario_cap_player_attribute<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    player: i32,
    attribute: u32,
    mode: i32,
    amount: i32,
    seed: u32,
    version: EeScenarioCapVersion,
) {
    sm_capture::player_attribute(&mut Game::<Live<G>>::new(scene), player, attribute, mode, amount, seed, version);
}

/// SMTK (the texts as byte slices).
pub(crate) fn ee_scenario_cap_tokens<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    text: &[u8],
    result: &[u8],
    seed: u32,
) {
    sm_capture::tokens(&mut Game::<Live<G>>::new(scene), text, result, seed);
}

/// SMFP (`object` an `EESMObject*`).
pub(crate) fn ee_scenario_cap_placement<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    object: *const c_void,
    unit_type: u32,
    random: bool,
    result: bool,
    [x, y]: [f32; 2],
    seed: u32,
) {
    sm_capture::placement(&mut Game::<Live<G>>::new(scene), h(object), unit_type, random, result, x, y, seed);
}

/// Capture against the same published scenario as the operation itself.
pub(crate) fn ee_scenario_cap_unit_change<G: ScenarioGame>(
    scene: ScenarioContext<'_>,
    target: sm_capture::ChangeTarget,
    args: &[i32; 7],
    seed: u32,
    version: EeScenarioCapVersion,
) {
    sm_capture::unit_change(&mut Game::<Live<G>>::new(scene), target, args, seed, version);
}
