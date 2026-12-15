//! TEST ONLY: the scenario manager's capture records (ee/EEScenarioCapture.h; tools/sim_capture.py --profile
//! scenario), built from typed snapshots and the manager's scenario store. The record order and widths
//! follow EEScenarioCapture.cpp (golden_cpp_scenario.txt).
//!
//! The records: SMCE (a condition's Evaluate), SMTE (a trigger's), SMOB (an object's), SMCP (a player choice), SMAR
//! (an area query), SMEX and SMEW (an effect's run and its world after), SMSV (the manager's saved bytes), SMUP (a
//! trigger round), SMPA (Set Player Attribute), SMTK (a message's tokens), SMFP (a placement), SMCU (a unit's or a
//! class's change). Reads only: nothing here changes the game (the out-of-synch sum's last value is restored as the
//! C++ did).

// the records keep the C++ member names; c_long/c_ulong are 32 bits on Windows
#![allow(non_snake_case, clippy::unnecessary_cast)]

use crate::app::capture_record::{fnv, Record, FNV_BASIS};
use crate::scenario::fields::{
    EeScenarioConditionFields, EeScenarioEffectFields, EeScenarioObjectFields, EeScenarioTriggerFields,
};
use crate::scenario::manager::EeScenarioManagerFields;
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;
use ee_base::fs::{spec::EeFsMemFileObj, EeFsMemFile};

use super::world_views::{capture_player, capture_unit};

use super::lists::ScenarioElementKind;

#[derive(Clone, Copy, Default)]
pub struct CaptureClock {
    pub time: f32,
    pub speed: f32,
    pub running: bool,
    pub cinematic: bool,
    pub weather: bool,
    pub keys: u32,
    pub path: u32,
}

pub(super) fn capture_area(
    owner: &dyn crate::world::game_hooks::GameWorld,
    area: u64,
) -> Option<super::area_fields::EeScenarioAreaFields> {
    let id = crate::ids::ScenarioElementId::from_raw(area)?;
    owner.inspect(|w| w.scenario().element(id)?.as_area().map(|a| a.mFields))
}

fn message_count(owner: &dyn crate::world::game_hooks::GameWorld, manager: u64) -> usize {
    crate::ids::ScenarioManagerId::from_raw(manager)
        .and_then(|id| owner.inspect(|w| w.scenario().manager(id).map(|m| m.messages.items.len())))
        .unwrap_or(0)
}

/// The save version the records' Saves use (`kSaveGameMajorVersion`, `kSaveGameMinorVersion`), packed as the
/// `_SAVE_*` reads take it: the C++ forwards pass it in.
pub type EeScenarioCapVersion = i64;

/// Typed text query for [`CaptureWorld::text_bytes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CaptureText {
    ConditionChat(u64),
    LastChat(u64),
    MediaSection(u64, i64),
}

/// File serializers accepted by the scenario capture host.
#[repr(u32)]
#[derive(Clone, Copy)]
pub enum CaptureSave {
    Trigger = 30,
    Condition = 31,
    Effect = 32,
    Object = 33,
    Area = 34,
    Manager = 35,
    Groups = 36,
}

/// One detached sample of scene fields used together by capture records.
pub struct CaptureScene {
    pub manager: u64,
    pub cinematic: bool,
    pub players: usize,
}

/// The world as the records read it.
pub trait CaptureWorld {
    /// Unit and player snapshots must belong to the world being recorded.
    fn owner(&self) -> &dyn crate::world::game_hooks::GameWorld;
    /// The default capture file starts with one 1000-byte block and doubles.
    fn new_file(&mut self) -> EeFsMemFileObj {
        EeFsMemFileObj::new(EeFsMemFile::new(1000, true, 1))
    }

    fn save_file(
        &mut self,
        kind: CaptureSave,
        object: u64,
        file: &mut EeFsMemFileObj,
        version: EeScenarioCapVersion,
    ) -> i64;

    fn finish_file(&mut self, file: EeFsMemFileObj) {
        drop(file);
    }

    /// Deliver the complete record to this world's capture stream.
    fn commit(&mut self, record: Record);

    /// The capture counters are borrowed only while adjusting them. The
    /// actual reads and saves can call back into the simulation.
    fn session<R>(&mut self, f: impl FnOnce(&mut CaptureSession) -> R) -> R;

    fn seed(&mut self) -> u32;
    fn scene(&mut self) -> CaptureScene;
    fn player(&mut self, index: usize) -> u64;
    fn group_counts(&mut self, player: u64) -> [u32; 2];
    fn list_len(&mut self, m: u64, list: ScenarioElementKind) -> usize;
    fn element(&mut self, m: u64, list: ScenarioElementKind, index: usize) -> u64;
    fn object_units(&mut self, object: u64) -> Vec<u32>;
    fn last_checksum(&mut self) -> u32;
    fn checksum(&mut self, flags: u32) -> u32;
    fn restore_checksum(&mut self, sum: u32);
    /// Read the head or resume after each unit callback. At the end sample
    /// the computer player checksum from the arena containing the last link.
    fn placed_after(&mut self, previous: Option<u64>) -> std::ops::ControlFlow<u32, u64>;
    fn unit_checksum(&mut self, unit: u64) -> u32;
    fn find_unit(&mut self, id: u32) -> u64;
    fn behavior_index(&mut self, behavior: u64) -> i32;
    fn clock(&mut self) -> CaptureClock;
    /// A UTF-8 / ANSI text read.
    fn text_bytes(&mut self, query: CaptureText) -> Option<Vec<u8>>;
    /// A unit class upgrade's plain fields.
    fn upgrade_fields(&mut self, upgrade: crate::ids::StatsHandle) -> EeUnitsUnitClassUpgradeFields;
}

/// SMOB's units before (`EESMCaptureObjectState`): their count and FNV-1a, the seed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeScenarioCapObjectBefore {
    pub mCount: u32,
    pub mHash: u64,
    pub mSeed: u32,
}

/// SMTE's trigger state before (`EESMCaptureTriggerState`): on, fired, the condition start time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeScenarioCapTriggerBefore {
    pub mIsOn: bool,
    pub mHasFired: bool,
    pub mStart: u32,
}

/// Capture cadence belongs to the world. A nested object evaluation
/// suppresses player and area records only on the evaluating thread.
#[derive(Debug, Default)]
pub struct CaptureSession {
    rounds: u32,
    object_depth: std::collections::HashMap<std::thread::ThreadId, usize>,
}

impl CaptureSession {
    fn begin_object(&mut self) {
        *self.object_depth.entry(std::thread::current().id()).or_default() += 1;
    }

    fn end_object(&mut self) {
        let id = std::thread::current().id();
        let depth = self.object_depth.get_mut(&id).expect("paired scenario object capture");
        *depth -= 1;
        if *depth == 0 {
            self.object_depth.remove(&id);
        }
    }

    fn in_object(&mut self) -> bool {
        self.object_depth.contains_key(&std::thread::current().id())
    }

    fn next_round(&mut self) -> u32 {
        self.rounds = self.rounds.wrapping_add(1);
        self.rounds
    }
}

const fn tag(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

fn b(v: bool) -> u32 {
    v as u32
}

/// A record over a world: the reads' shorthands.
struct R<'w, W: CaptureWorld> {
    w: &'w mut W,
    r: Record,
}

impl<'w, W: CaptureWorld> R<'w, W> {
    fn new(w: &'w mut W, name: &[u8; 4]) -> Self {
        R { w, r: Record::payload(tag(name)) }
    }
    fn text(&mut self, query: CaptureText) -> u64 {
        match self.w.text_bytes(query) {
            Some(bytes) => fnv(FNV_BASIS, &bytes),
            None => fnv(FNV_BASIS, &[]),
        }
    }
    fn seed(&mut self) -> u32 {
        self.w.seed()
    }
    fn u32(&mut self, v: u32) {
        self.r.u32(v);
    }
    fn i32(&mut self, v: i32) {
        self.r.i32(v);
    }
    fn f32(&mut self, v: f32) {
        self.r.f32(v);
    }
    fn u64(&mut self, v: u64) {
        self.r.u64(v);
    }
    fn commit(self) {
        self.w.commit(self.r);
    }
    /// The manager (0: none).
    fn manager(&mut self) -> u64 {
        self.w.scene().manager
    }
    /// The manager `m`'s record (`m` its packed id), in the scenario store.
    fn manager_fields(&mut self, m: u64) -> EeScenarioManagerFields {
        crate::ids::ScenarioManagerId::from_raw(m)
            .and_then(|id| self.w.owner().inspect(|w| w.scenario().manager(id).map(|mgr| mgr.fields)))
            .unwrap_or_default()
    }
    /// `TimedEffects`: the count, then each entry's index, time and flags.
    fn timed(&mut self, m: u64) {
        let entries = crate::ids::ScenarioManagerId::from_raw(m)
            .and_then(|id| self.w.owner().inspect(|w| w.scenario().manager(id).map(|mgr| mgr.timed.entries.clone())))
            .unwrap_or_default();
        self.u32(entries.len() as u32);
        for e in entries {
            self.u32(e.mEffectIndex as u32);
            self.u32(e.mTime as u32);
            self.u32(b(e.mIsInCinematic) | (b(e.mHasRun) << 1));
        }
    }
    /// The index of `element` in the manager's list, -1 if none or no manager.
    fn index_of(&mut self, list: ScenarioElementKind, element: u64) -> i32 {
        let m = self.manager();
        if m == 0 {
            return -1;
        }
        let n = self.w.list_len(m, list);
        for i in 0..n {
            if self.w.element(m, list, i) == element {
                return i as i32;
            }
        }
        -1
    }
    /// The FNV-1a of a memory file's bytes after `save(file)` (its result returned too).
    fn saved(&mut self, save: impl FnOnce(&mut Self, &mut EeFsMemFileObj) -> i64) -> (i64, u64) {
        let mut file = self.w.new_file();
        let result = save(self, &mut file);
        let hash = fnv(FNV_BASIS, file.state().contents());
        self.w.finish_file(file);
        (result, hash)
    }
    /// `SavedList`: a list's count, the first error and the hash of its elements' Saves.
    fn saved_list(&mut self, m: u64, list: ScenarioElementKind, save_op: CaptureSave, version: EeScenarioCapVersion) {
        let n = self.w.list_len(m, list);
        let (result, hash) = self.saved(|s, file| {
            let mut result = 0i64;
            for i in 0..n {
                let e = s.w.element(m, list, i);
                if e != 0 && result == 0 {
                    result = s.w.save_file(save_op, e, file, version);
                }
            }
            result
        });
        self.u32(n as u32);
        self.i32(result as i32);
        self.u64(hash);
    }
    fn pending_list(&mut self, m: u64, version: EeScenarioCapVersion) {
        self.saved_list(m, ScenarioElementKind::Pending, CaptureSave::Effect, version);
    }
}

/// SMCE: a condition's Evaluate.
pub fn condition<W: CaptureWorld>(w: &mut W, condition: u64, result: bool, seed: u32) {
    let mut r = R::new(w, b"SMCE");
    let c: EeScenarioConditionFields = crate::ids::ScenarioElementId::from_raw(condition)
        .and_then(|id| r.w.owner().inspect(|w| w.scenario().element(id)?.as_condition().map(|c| c.mFields)))
        .unwrap_or_default();
    for v in [c.mID, c.mType, c.mOperator, c.mDifficulty, c.mDiplomacy, c.mAttribute, c.mOtherAttribute] {
        r.u32(v as u32);
    }
    r.i32(c.mTechnology as i32);
    for v in [c.mAmount, c.mObjectIndex, c.mPlayer, c.mOtherPlayer, c.mMinTime, c.mMaxTime, c.mHour, c.mTrigger] {
        r.u32(v as u32);
    }
    r.u32(
        b(c.mIsTriggerOn)
            | (b(c.mHasTriggerFired) << 1)
            | (b(c.mUsesDifficulty) << 2)
            | (b(c.mUsesElapsedTime) << 3)
            | (b(c.mUsesHour) << 4)
            | (b(c.mUsesPlayerAttribute) << 5),
    );
    let chat = r.text(CaptureText::ConditionChat(condition));
    r.u64(chat);
    let m = r.manager();
    let last = if m != 0 { r.text(CaptureText::LastChat(m)) } else { 0 };
    r.u64(last);
    let time = if m != 0 { r.manager_fields(m).mTime } else { 0.0 };
    r.f32(time);
    r.u32(seed);
    let now = r.seed();
    r.u32(now);
    r.u32(b(result));
    r.commit();
}

/// The trigger's state before its Evaluate.
pub fn trigger_before(trigger: u64) -> EeScenarioCapTriggerBefore {
    let t = crate::ids::ScenarioElementId::from_raw(trigger)
        .and_then(|id| crate::scenario::store::with_trigger(id, |t| t.mFields))
        .unwrap_or_default();
    EeScenarioCapTriggerBefore { mIsOn: t.mIsOn, mHasFired: t.mHasFired, mStart: t.mConditionStartTime }
}

#[cfg(not(test))]
pub(crate) fn trigger_before_in(
    owner: &dyn crate::world::game_hooks::GameWorld,
    trigger: u64,
) -> EeScenarioCapTriggerBefore {
    let t = trigger_fields(owner, trigger);
    EeScenarioCapTriggerBefore { mIsOn: t.mIsOn, mHasFired: t.mHasFired, mStart: t.mConditionStartTime }
}

/// The trigger `trigger`'s record (`trigger` its packed id), in the scenario store.
fn trigger_fields(owner: &dyn crate::world::game_hooks::GameWorld, trigger: u64) -> EeScenarioTriggerFields {
    crate::ids::ScenarioElementId::from_raw(trigger)
        .and_then(|id| owner.inspect(|w| w.scenario().element(id)?.as_trigger().map(|t| t.mFields)))
        .unwrap_or_default()
}

/// SMTE: a trigger's Evaluate.
pub fn trigger<W: CaptureWorld>(w: &mut W, trigger: u64, before: &EeScenarioCapTriggerBefore, time: f32, seed: u32) {
    let t = trigger_fields(w.owner(), trigger);
    let mut r = R::new(w, b"SMTE");
    r.u32(t.mID as u32);
    r.u32(b(before.mIsOn) | (b(before.mHasFired) << 1));
    r.u32(before.mStart as u32);
    r.f32(time);
    r.u32(t.mConditionDuration as u32);
    let cinematic = r.w.scene().cinematic;
    r.u32(b(t.mIsLooping) | (b(t.mIsInCinematic) << 1) | (b(cinematic) << 2));

    let (conditions, effects) = crate::ids::ScenarioElementId::from_raw(trigger)
        .and_then(|id| {
            r.w.owner().inspect(|w| {
                w.scenario().element(id)?.as_trigger().map(|t| (t.mConditions.items.len(), t.mEffects.items.len()))
            })
        })
        .unwrap_or_default();
    r.u32(conditions as u32);
    r.u32(effects as u32);
    r.u32(b(t.mIsOn) | (b(t.mHasFired) << 1));
    r.u32(t.mConditionStartTime as u32);
    r.u32(seed);
    let now = r.seed();
    r.u32(now);
    let m = r.manager();
    if m != 0 {
        r.timed(m);
    }
    r.commit();
}

/// An object's units: their count and FNV-1a.
fn object_units<W: CaptureWorld>(w: &mut W, object: u64) -> (u32, u64) {
    let ids = w.object_units(object);
    let n = ids.len();
    let mut hash = FNV_BASIS;
    for id in ids {
        hash = fnv(hash, &id.to_le_bytes());
    }
    (n as u32, hash)
}

/// SMOB's state before an object's Evaluate (and the depth that keeps SMCP and SMAR out).
pub fn object_begin<W: CaptureWorld>(w: &mut W, object: u64) -> EeScenarioCapObjectBefore {
    let (count, hash) = object_units(w, object);
    let seed = w.seed();
    w.session(CaptureSession::begin_object);
    EeScenarioCapObjectBefore { mCount: count, mHash: hash, mSeed: seed }
}

/// SMOB: an object's Evaluate.
pub fn object_end<W: CaptureWorld>(
    w: &mut W,
    object: u64,
    include_dead: bool,
    result: bool,
    before: &EeScenarioCapObjectBefore,
) {
    w.session(CaptureSession::end_object);
    let mut r = R::new(w, b"SMOB");
    let index = r.index_of(ScenarioElementKind::Objects, object);
    r.i32(index);
    let o: EeScenarioObjectFields = crate::ids::ScenarioElementId::from_raw(object)
        .and_then(|id| r.w.owner().inspect(|w| w.scenario().element(id)?.as_object().map(|o| o.mFields)))
        .unwrap_or_default();
    for v in [
        o.mL64,
        o.mOwner,
        o.mFamily,
        o.mClass,
        o.mMinCount,
        o.mMaxCount,
        o.mArea,
        o.mNearMode,
        o.mNearObject,
        o.mParent,
        o.mAttribute,
        o.mAttributeMin,
        o.mAttributeMax,
        o.mVisibleByPlayer,
        o.mState,
        o.mSelectedByPlayer,
        o.mInAreaCheck,
        o.mNearCheck,
        o.mHasAttributeCheck,
        o.mVisibleByCheck,
        o.mHasStateCheck,
        o.mSelectedByCheck,
    ] {
        r.u32(v as u32);
    }
    r.u32(b(o.mIsAttributePercent) | (b(include_dead) << 1));
    r.u32(before.mCount);
    r.u64(before.mHash);
    r.u32(before.mSeed);
    r.u32(b(result));
    let (count, hash) = object_units(r.w, object);
    r.u32(count);
    r.u64(hash);
    r.u32(b(o.mIsSelectOnMap) | (b(o.mIsDynamic) << 1));
    let now = r.seed();
    r.u32(now);
    r.commit();
}

/// SMCP distinguishes no player list from an explicitly empty list.
pub fn players<W: CaptureWorld>(w: &mut W, kind: i32, single: bool, result: i32, players: Option<&[i32]>, seed: u32) {
    if w.session(CaptureSession::in_object) {
        return;
    }
    let mut r = R::new(w, b"SMCP");
    r.i32(kind);
    r.u32(b(single));
    r.i32(result);
    if let Some(players) = players {
        r.u32(players.len() as u32);
        for &player in players {
            r.i32(player);
        }
    } else {
        r.u32(0xffff_ffff);
    }
    let n = r.w.scene().players;
    r.u32(n as u32);
    r.u32(seed);
    let now = r.seed();
    r.u32(now);
    r.commit();
}

/// SMAR: an area query outside an object's Evaluate.
#[allow(clippy::too_many_arguments)]
pub fn area<W: CaptureWorld>(w: &mut W, area: u64, kind: i32, a: i32, b_: i32, x: i32, y: i32, hash: u64) {
    if w.session(CaptureSession::in_object) {
        return;
    }
    let mut r = R::new(w, b"SMAR");
    r.i32(kind);
    let index = r.index_of(ScenarioElementKind::Areas, area);
    r.i32(index);

    let f = capture_area(r.w.owner(), area).unwrap_or_default();
    r.u32(f.mID as u32);
    r.u32(f.mSelectMode as u32);
    r.i32(f.mAnchor.mX as i32);
    r.i32(f.mAnchor.mY as i32);
    for v in [f.mRect.mLeft, f.mRect.mTop, f.mRect.mRight, f.mRect.mBottom] {
        r.f32(v);
    }
    for v in [a, b_, x, y] {
        r.i32(v);
    }
    r.u64(hash);
    r.commit();
}

/// The effect `effect`'s record (`effect` its packed id), in the scenario store.
fn effect_fields(owner: &dyn crate::world::game_hooks::GameWorld, effect: u64) -> EeScenarioEffectFields {
    crate::ids::ScenarioElementId::from_raw(effect)
        .and_then(|id| owner.inspect(|w| w.scenario().element(id)?.as_effect().map(|e| e.mFields)))
        .unwrap_or_default()
}

/// SMEX: an effect's run, then SMEW (its world after).
pub fn effect<W: CaptureWorld>(w: &mut W, effect: u64, cinematic: bool, seed: u32, version: EeScenarioCapVersion) {
    let e = effect_fields(w.owner(), effect);
    let mut r = R::new(w, b"SMEX");
    for v in [
        e.mID,
        e.mType,
        e.mAIAction,
        e.mMediaAction,
        e.mPlayerAction,
        e.mObjectAction,
        e.mGameAction,
        e.mObject,
        e.mPlayer,
    ] {
        r.u32(v as u32);
    }
    r.u32(b(cinematic));
    r.u32(seed);
    let now = r.seed();
    r.u32(now);
    let scene = r.w.scene();
    let m = scene.manager;
    let result = if m != 0 { r.manager_fields(m).mGameResult as i32 } else { 0 };
    r.i32(result);
    r.u32(b(scene.cinematic));
    if m != 0 {
        r.timed(m);
    }
    r.commit();
    effect_world(w, effect, version);
}

/// A unit of an effect's objects as SMEW reads it: its checksum and the state the effects write.
fn effect_unit<W: CaptureWorld>(r: &mut R<'_, W>, id: u32) {
    let u = r.w.find_unit(id);
    r.u32(id);
    r.u32((u != 0) as u32);
    if u == 0 {
        return;
    }
    let sum = r.w.unit_checksum(u);
    r.i32(sum as i32);

    let state = r.w.owner().inspect(|world| capture_unit(world, u));
    r.i32(state.player);
    r.i32(state.hp);
    r.i32(state.x);
    r.i32(state.y);
    r.u32(b(state.tile));
    r.u64(fnv(FNV_BASIS, &state.name));
    r.u32(b(state.complex.is_some()));
    let Some(c) = state.complex else { return };
    r.u32(c.command);
    r.i32(c.goal_kind);
    r.u32(c.queues.len() as u32);
    for q in c.queues {
        r.u32(q.len() as u32);
        for goal in q {
            r.i32(goal);
        }
    }
    r.u32(c.flags);
    let index = r.w.behavior_index(c.behavior);
    r.i32(index);
    r.i32(c.container);
    r.i32(c.flight as i32);
    r.i32(c.ammunition as i32);
    r.u32(c.cargo);
    for v in c.location.into_iter().flatten() {
        r.f32(v);
    }
}

fn effect_object<W: CaptureWorld>(r: &mut R<'_, W>, m: u64, index: u32) {
    let o = r.w.element(m, ScenarioElementKind::Objects, index as usize);
    if o == 0 {
        r.u32(0xffff_ffff);
        return;
    }

    let ids = r.w.object_units(o);
    r.u32(ids.len() as u32);
    for id in ids {
        effect_unit(r, id);
    }
}

/// SMEW: an effect's world after its run.
pub fn effect_world<W: CaptureWorld>(w: &mut W, effect: u64, version: EeScenarioCapVersion) {
    let m = w.scene().manager;
    if m == 0 {
        return;
    }
    let e = effect_fields(w.owner(), effect);
    let mut r = R::new(w, b"SMEW");
    r.u32(e.mID as u32);
    let (result, hash) = r.saved(|s, file| s.w.save_file(CaptureSave::Effect, effect, file, version));
    r.i32(result as i32);
    r.u64(hash);
    // the world's out-of-synch sums as EE-SIM's --checksum-trace reads them (reads only)
    let saved = r.w.last_checksum();
    let sum = r.w.checksum(0x1 | 0x2 | 0x10 | 0x40 | 0x100);
    r.u32(sum as u32);
    r.w.restore_checksum(saved);
    let (mut units, mut count) = (0u32, 0u32);
    let mut previous = None;
    let cp = loop {
        match r.w.placed_after(previous) {
            std::ops::ControlFlow::Continue(unit) => {
                units = units.wrapping_add(r.w.unit_checksum(unit) as u32);
                count = count.wrapping_add(1);
                previous = Some(unit);
            }
            std::ops::ControlFlow::Break(sum) => break sum,
        }
    };
    r.u32(count);
    r.u32(units);
    r.u32(cp);
    // the units of the objects an effect names
    for index in [e.mObject, e.mTaskObject, e.mPlaceObject, e.mTargetObject, e.mLocationObject] {
        effect_object(&mut r, m, index);
    }
    // the players
    let n = r.w.scene().players;
    r.u32(n as u32);
    for p in 0..n {
        let player = r.w.player(p);
        r.u32((player != 0) as u32);
        if player == 0 {
            continue;
        }

        let state = r.w.owner().inspect(|world| capture_player(world, player, n));
        r.u32(state.result);
        r.u32(b(state.sees_all) | (b(state.observer) << 1));
        for enemy in state.enemies {
            r.i32(enemy);
        }
        for count in r.w.group_counts(player) {
            r.u32(count);
        }
        r.u32(state.patrols);
        r.u32(state.available);
        r.u32(state.maximum);
        r.u32(b(state.favorites.is_some()));
        if let Some(types) = state.favorites {
            for value in types {
                r.u32(value);
            }
        }
    }
    // the manager, the world and the camera
    for slot in [0, 3, 2] {
        let h = r.text(CaptureText::MediaSection(m, slot));
        r.u64(h);
    }
    let messages = message_count(r.w.owner(), m);
    r.u32(messages as u32);
    let pending = r.w.list_len(m, ScenarioElementKind::Pending);
    r.u32(pending as u32);
    triggers_state(&mut r, m, true);

    let clock = r.w.clock();
    r.f32(clock.time);
    r.f32(clock.speed);
    r.u32(b(clock.running) | (b(clock.cinematic) << 1) | (b(clock.weather) << 2));
    r.u32(clock.keys);
    r.u32(clock.path);
    r.commit();
}

/// The triggers' count and each one's state (on, fired; with its start time shifted in when `start`), all ones for
/// a null trigger.
fn triggers_state<W: CaptureWorld>(r: &mut R<'_, W>, m: u64, start: bool) {
    let n = r.w.list_len(m, ScenarioElementKind::Triggers);
    r.u32(n as u32);
    for i in 0..n {
        let t = r.w.element(m, ScenarioElementKind::Triggers, i);
        if t == 0 {
            r.u32(0xffff_ffff);
            continue;
        }
        let f = trigger_fields(r.w.owner(), t);
        let mut v = b(f.mIsOn) | (b(f.mHasFired) << 1);
        if start {
            v |= (f.mConditionStartTime as u32) << 2;
        }
        r.u32(v);
    }
}

/// SMSV: the manager's saved bytes.
pub fn saved<W: CaptureWorld>(w: &mut W, m: u64, kind: i32, result: i32, version: EeScenarioCapVersion) {
    let mut r = R::new(w, b"SMSV");
    r.i32(kind);
    r.i32(result);
    r.saved_list(m, ScenarioElementKind::Triggers, CaptureSave::Trigger, version);
    r.saved_list(m, ScenarioElementKind::Conditions, CaptureSave::Condition, version);
    r.saved_list(m, ScenarioElementKind::Effects, CaptureSave::Effect, version);
    r.saved_list(m, ScenarioElementKind::Objects, CaptureSave::Object, version);
    r.saved_list(m, ScenarioElementKind::Areas, CaptureSave::Area, version);
    r.pending_list(m, version);
    let (result, hash) = r.saved(|s, file| s.w.save_file(CaptureSave::Manager, m, file, version));
    r.i32(result as i32);
    r.u64(hash);
    r.commit();
}

/// SMUP: a trigger round (every 120th also SMSV, kind 1).
pub fn update<W: CaptureWorld>(w: &mut W, m: u64, human: bool, version: EeScenarioCapVersion) {
    let rounds = w.session(CaptureSession::next_round);
    if rounds.is_multiple_of(120) {
        saved(w, m, 1, 0, version);
    }
    let mut r = R::new(w, b"SMUP");
    let f = r.manager_fields(m);
    r.f32(f.mTime);
    r.f32(f.mTriggerTimer);
    let cinematic = r.w.scene().cinematic;
    r.u32(
        b(human)
            | (b(cinematic) << 1)
            | (b(f.mIsMovingCamera) << 2)
            | (b(f.mIsShowingDialog) << 3)
            | (b(f.mIsEndingCinematic) << 4),
    );
    triggers_state(&mut r, m, false);
    r.timed(m);
    let messages = message_count(r.w.owner(), m);
    r.u32(messages as u32);
    let f = r.manager_fields(m);
    r.i32(f.mGameResult as i32);
    let now = r.seed();
    r.u32(now);
    r.commit();
}

/// SMPA: a Set Player Attribute (`player` an index into `mPlayers`).
pub fn player_attribute<W: CaptureWorld>(
    w: &mut W,
    player: i32,
    attribute: u32,
    mode: i32,
    amount: i32,
    seed: u32,
    version: EeScenarioCapVersion,
) {
    let mut r = R::new(w, b"SMPA");
    r.i32(player as i32);
    r.u32(attribute as u32);
    r.i32(mode as i32);
    r.i32(amount as i32);
    r.u32(seed);
    let now = r.seed();
    r.u32(now);
    let p = if (0..crate::world::view::EE_WORLD_PLAYER_SLOTS as i32).contains(&player) {
        r.w.player(player as usize)
    } else {
        0
    };
    r.u32((p != 0) as u32);
    if p != 0 {
        let state = r.w.owner().inspect(|world| capture_player(world, p, 0));
        for v in state.resources {
            r.i32(v);
        }
        r.i32(state.share);
        r.i32(state.difficulty);
        for v in state.variables.into_iter().chain(state.tributes) {
            r.u32(v);
        }
        r.i32(state.mining);
        let (result, hash) = r.saved(|s, file| s.w.save_file(CaptureSave::Groups, p, file, version));
        r.i32(result as i32);
        r.u64(hash);
    }
    let m = r.manager();
    if m != 0 {
        r.pending_list(m, version);
    }
    r.commit();
}

/// SMTK: a message's tokens expanded.
pub fn tokens<W: CaptureWorld>(w: &mut W, text: &[u8], result: &[u8], seed: u32) {
    let mut r = R::new(w, b"SMTK");
    r.u64(fnv(FNV_BASIS, text));
    r.u64(fnv(FNV_BASIS, result));
    r.u32(seed);
    let now = r.seed();
    r.u32(now);
    r.commit();
}

/// SMFP: a placement.
#[allow(clippy::too_many_arguments)]
pub fn placement<W: CaptureWorld>(
    w: &mut W,
    object: u64,
    unit_type: u32,
    random: bool,
    result: bool,
    x: f32,
    y: f32,
    seed: u32,
) {
    let mut r = R::new(w, b"SMFP");
    let index = r.index_of(ScenarioElementKind::Objects, object);
    r.i32(index);
    r.u32(unit_type as u32);
    r.u32(b(random) | (b(result) << 1));
    r.f32(x);
    r.f32(y);
    r.u32(seed);
    let now = r.seed();
    r.u32(now);
    r.commit();
}

/// SMCU stores either the surviving unit or the affected player's class.
/// The class record stores the already resolved player id, including -1 for none.
pub enum ChangeTarget {
    Unit(u64),
    Class { player_id: i32, upgrade: Option<crate::ids::StatsHandle> },
}
pub fn unit_change<W: CaptureWorld>(
    w: &mut W,
    target: ChangeTarget,
    args: &[i32; 7],
    seed: u32,
    version: EeScenarioCapVersion,
) {
    let mut r = R::new(w, b"SMCU");
    r.i32(match target {
        ChangeTarget::Unit(_) => 0,
        ChangeTarget::Class { .. } => 1,
    });
    for a in args {
        r.i32(*a as i32);
    }
    r.u32(seed);
    let now = r.seed();
    r.u32(now);
    match target {
        ChangeTarget::Unit(unit) => {
            r.u32((unit != 0) as u32);
            if unit != 0 {
                let id = r.w.owner().inspect(|world| world.units().get_by_handle(unit).map_or(0, |u| u.rts.mUnitID));
                r.u32(id);
                let sum = r.w.unit_checksum(unit);
                r.i32(sum as i32);
                let state = r.w.owner().inspect(|world| capture_unit(world, unit));
                r.i32(state.hp);
                r.i32(state.amount);
                r.i32(state.resource);
                r.u32(b(state.tile));
                r.u32(b(state.complex.is_some()));
                if let Some(c) = state.complex {
                    r.u32(c.flight);
                    r.u32(c.garrison);
                    r.u32(c.ammunition);
                    r.f32(c.scale);
                    r.i32(c.reload);
                    r.i32(c.power);
                    r.i32(c.rotting);
                    r.u32(b(c.built) | (b(c.paused) << 1));
                    for v in c.variables {
                        r.i32(v as i32);
                    }
                    r.u32(c.command);
                    r.u32(c.queues.len() as u32);
                    for queue in c.queues {
                        r.u32(queue.len() as u32);
                    }
                }
            }
        }
        ChangeTarget::Class { player_id, upgrade } => {
            r.i32(player_id);
            r.u32(u32::from(upgrade.is_some()));
            if let Some(upgrade) = upgrade {
                let u = r.w.upgrade_fields(upgrade);
                for a in u.mArmor {
                    r.f32(a);
                }
                r.i32(u.mReloadTime as i32);
                r.f32(u.mAttack);
                r.i32(u.mWorkRate as i32);
                r.i32(u.mFlightTime as i32);
                r.f32(u.mLeadership);
                r.i32(u.mMaxObjectCarry as i32);
                r.i32(u.mRepairRate as i32);
                r.i32(u.mMaxHitPoints as i32);
                r.i32(u.mCarryAmount as i32);
                r.i32(u.mHealingPoints as i32);
                r.f32(u.mRange);
                r.f32(u.mLineOfSight);
                r.f32(u.mMaxVelocity);
                r.i32(u.mPower as i32);
                r.u32(b(u.mIsInitialized));
                r.f32(u.mCameraFocus);
            }
        }
    }
    let m = r.manager();
    if m != 0 {
        r.pending_list(m, version);
    }
    r.commit();
}

#[cfg(test)]
#[path = "sm_capture_tests.rs"]
mod tests;
