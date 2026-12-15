//! Simulation callbacks for area effects. Lists are selected by unit and kind.
//! Each entry is a retained handle into the effect store.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use super::area_effect_lists::EffectList;
use ee_sim::ids::AreaEffectHandle;
use ee_sim::tech::area_effect::UnitEffectList;

use crate::screens::ae_direct;
use crate::screens::area_effect_obj as obj;
use crate::screens::game_cpp::AreaFfi;
use ee_sim::tech::area_records::AreaRecords;

pub(crate) fn ee_screens_ael_add(
    owner: &crate::sim_world::WorldCell,
    records: &AreaRecords,
    unit: usize,
    effect: AreaEffectHandle,
) {
    ae_direct::ael_add(Some(owner), records, EffectList(unit, UnitEffectList::Generated), effect)
}

/// `GetStrength` (`ael_strength`).
pub fn ee_screens_ae_strength(records: &AreaRecords, effect: usize) -> i64 {
    obj::strength(&mut AreaFfi { owner: None, records }, effect) as i64
}

pub fn ee_screens_ae_radius(records: &AreaRecords, effect: usize) -> f32 {
    obj::radius(&mut AreaFfi { owner: None, records }, effect)
}

/// `Recount(arg)` (`ael_recount`; the argument unread).
pub fn ee_screens_ae_recount(records: &AreaRecords, effect: usize, _value: f32) {
    records.recount(AreaEffectHandle::from_raw(effect).expect("live effect"))
}

/// `Tick(unit, elapsed)` (`ael_tick`).
pub(crate) fn ee_screens_ae_tick(
    owner: Option<&crate::sim_world::WorldCell>,
    records: &AreaRecords,
    effect: usize,
    unit: usize,
    elapsed: f32,
) {
    obj::tick(&mut AreaFfi { owner, records }, effect, unit, elapsed)
}

pub(crate) fn ee_screens_aem_tick(
    world: &crate::sim_world::WorldCell,
    shared: &ee_sim::world::game_hooks::SharedWorld,
    elapsed: f32,
) {
    let mut host = AreaFfi { owner: Some(world), records: &shared.areas };
    obj::manager_tick(&mut host, ae_direct::aem_manager(&shared.areas), elapsed);
    let owner = &shared.recording;
    super::area_effect_capture::tick(world, &mut host, elapsed, owner.begin_area_tick(), &mut |tag, payload| {
        owner.commit(tag, payload)
    });
}

pub(crate) fn ee_screens_aem_clear(owner: &crate::sim_world::WorldCell, records: &AreaRecords, manager: usize) {
    obj::manager_clear(&mut AreaFfi { owner: Some(owner), records }, manager)
}

pub(crate) fn ee_screens_aem_clear_effects(owner: &crate::sim_world::WorldCell, records: &AreaRecords, manager: usize) {
    obj::clear_effects(&mut AreaFfi { owner: Some(owner), records }, manager)
}
