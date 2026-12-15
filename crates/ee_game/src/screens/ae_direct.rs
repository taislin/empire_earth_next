//! The area effects' objects and containers owned by Rust, and the world calls EEAEManager.cpp's shims made
//! (player/tech round 8; the unit is gone). An effect (`EEAreaEffect`) and a template (`EEAreaEffectTemplate`) are
//! Rust-made objects (ee_sim world heads.rs `AreaEffectHead`, `AreaEffectTemplateHead`: their reference count, then
//! their records; no vtable), freed by their last dereference; the lists (a unit's own and affecting effects, the
//! manager's active list) and the manager's templates are `Vec` parts in their records (`EeAreaEffectList`,
//! `EeAreaEffectTemplateList`). Each function below answers one call of `game_cpp.rs`'s shim list (`= ae_direct::x`)
//! as its C++ shim did: the containers and records directly, the other C++ objects through the game host's
//! operations (`gamecpp::h`), the units through ee_sim's views.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use std::sync::Mutex;

use super::area_effect_lists::EffectList;
use crate::gamecpp::records::{read_unit_in, UnitKey};
use crate::sim_world::WorldCell;
use ee_sim::ids::{AreaEffectHandle, AreaGraphicHandle, AreaMediaHandle, AreaTemplateHandle};
use ee_sim::tech::area_effect::{
    EeAreaEffectCount, EeAreaEffectData, EeAreaEffectList, EeAreaEffectManagerFields, EeAreaEffectTemplateFields,
    EeAreaEffectTemplateLinks, UnitEffectList,
};
use ee_sim::world::heads::AreaEffectTemplateHead;

use crate::screens::area_effect_obj;
use crate::screens::game_cpp::{AreaFfi, EeScreensShimULongOut};
use ee_sim::tech::area_records::AreaRecords;

// ---- the objects

/// An effect's `Dereference()`: at the last one, its destructor's body, then the object freed.
pub(crate) fn effect_dereference(records: &AreaRecords, effect: usize) {
    records.release(AreaEffectHandle::from_raw(effect).expect("live effect"));
}

/// `new EEAreaEffectTemplate`: the object (one reference), then its constructor's body.
pub(crate) fn aes_template_new(records: &AreaRecords) -> usize {
    let t = records.templates.insert(AreaEffectTemplateHead {
        count: EeAreaEffectCount { mReferenceCount: 1 },
        fields: EeAreaEffectTemplateFields::default(),
        links: EeAreaEffectTemplateLinks::default(),
    });
    area_effect_obj::template_construct(&mut AreaFfi { owner: None, records }, t);
    t
}

/// `t->Dereference()`: at the last one, its destructor's body, then the object freed.
pub(crate) fn ae_template_dereference(records: &AreaRecords, t: usize) {
    records.release_template(AreaTemplateHandle::from_raw(t).expect("live template"));
}

pub(crate) fn aet_set_effect(records: &AreaRecords, t: usize, effect: usize) {
    records.templates.update(t, |template| template.links.mGraphicEffect = AreaGraphicHandle::from_raw(effect));
}

pub(crate) fn aet_set_effect18(records: &AreaRecords, t: usize, effect: usize) {
    records.templates.update(t, |template| template.links.mGraphicEffect18 = AreaGraphicHandle::from_raw(effect));
}

pub(crate) fn aet_set_media(records: &AreaRecords, t: usize, media: usize) {
    records.templates.update(t, |template| template.links.mMedia = AreaMediaHandle::from_raw(media));
}

// ---- the lists (`UReferenceContainer<EEAreaEffect*>`'s members)

/// No unit or scratch-list borrow crosses an effect callback.
fn read_list<R>(
    owner: Option<&WorldCell>,
    EffectList(unit, kind): EffectList,
    read: impl FnOnce(&EeAreaEffectList) -> R,
) -> R {
    let owner = owner.expect("area effect unit read requires world owner");
    crate::gamecpp::records::with_unit_in(owner, unit, |u| read(kind.get(&u.complex)))
}

fn edit_list<R>(
    owner: Option<&WorldCell>,
    EffectList(unit, kind): EffectList,
    edit: impl FnOnce(&mut EeAreaEffectList) -> R,
) -> R {
    let owner = owner.expect("area effect unit edit requires world owner");
    crate::gamecpp::records::with_unit_mut_in(owner, unit, |u| edit(kind.get_mut(&mut u.complex)))
}

pub(crate) fn ael_count(owner: Option<&WorldCell>, list: EffectList) -> usize {
    read_list(owner, list, EeAreaEffectList::len)
}

pub(crate) fn ael_at(owner: Option<&WorldCell>, list: EffectList, index: usize) -> usize {
    read_list(owner, list, |list| list.items[index].raw())
}

pub(crate) fn ael_add(owner: Option<&WorldCell>, records: &AreaRecords, list: EffectList, effect: AreaEffectHandle) {
    records.effects.retain(effect.raw());
    edit_list(owner, list, |list| list.items.push(effect));
}

pub(crate) fn ael_remove(owner: Option<&WorldCell>, records: &AreaRecords, list: EffectList, effect: usize) {
    let Some(at) = read_list(owner, list, |list| list.items.iter().position(|e| e.raw() == effect)) else { return };
    effect_dereference(records, effect);
    edit_list(owner, list, |list| list.items.remove(at));
}

pub(crate) fn clear(owner: Option<&WorldCell>, records: &AreaRecords, list: EffectList) {
    let items = read_list(owner, list, |list| list.items.clone());
    for e in items {
        effect_dereference(records, e.raw());
    }
    edit_list(owner, list, EeAreaEffectList::clear);
}

pub(crate) fn ael_replace(owner: Option<&WorldCell>, records: &AreaRecords, list: EffectList, kept: EeAreaEffectList) {
    for effect in &kept.items {
        records.effects.retain(effect.raw());
    }
    clear(owner, records, list);
    edit_list(owner, list, |list| *list = kept);
}

pub(crate) fn aes_own_count(owner: Option<&WorldCell>, unit: usize) -> usize {
    ael_count(owner, EffectList(unit, UnitEffectList::Generated))
}

pub(crate) fn aes_own_at(owner: Option<&WorldCell>, unit: usize, index: usize) -> usize {
    ael_at(owner, EffectList(unit, UnitEffectList::Generated), index)
}

pub(crate) fn aes_affecting_count(owner: Option<&WorldCell>, unit: usize) -> usize {
    ael_count(owner, EffectList(unit, UnitEffectList::Affecting))
}

pub(crate) fn aes_affecting_at(owner: Option<&WorldCell>, unit: usize, index: usize) -> usize {
    ael_at(owner, EffectList(unit, UnitEffectList::Affecting), index)
}

pub(crate) fn aes_affecting_clear(owner: Option<&WorldCell>, records: &AreaRecords, unit: usize) {
    clear(owner, records, EffectList(unit, UnitEffectList::Affecting));
}

pub(crate) fn aem_affecting_add(owner: Option<&WorldCell>, records: &AreaRecords, unit: usize, effect: usize) {
    let effect = AreaEffectHandle::from_raw(effect).expect("live area effect");
    ael_add(owner, records, EffectList(unit, UnitEffectList::Affecting), effect);
}

/// Stable identity used by the remaining template and media passes.
pub(crate) fn aem_manager(records: &AreaRecords) -> usize {
    std::ptr::from_ref(records) as usize
}

fn with_manager<R>(records: &AreaRecords, m: usize, f: impl FnOnce(&mut EeAreaEffectManagerFields) -> R) -> R {
    assert_eq!(m, std::ptr::from_ref(records) as usize);
    let mut manager = records.manager.lock().unwrap();
    f(&mut manager)
}

pub(crate) fn aem_effects_count(records: &AreaRecords, m: usize) -> usize {
    with_manager(records, m, |manager| manager.mEffects.len())
}

pub(crate) fn aem_effects_at(records: &AreaRecords, m: usize, index: usize) -> usize {
    with_manager(records, m, |manager| manager.mEffects.items[index].raw())
}

pub(crate) fn aem_effects_release(records: &AreaRecords, m: usize) {
    for effect in with_manager(records, m, |manager| manager.mEffects.items.clone()) {
        effect_dereference(records, effect.raw());
    }
    aem_effects_erase(records, m);
}

/// `mEffects.mItems.clear()` (after the release: already empty).
pub(crate) fn aem_effects_erase(records: &AreaRecords, m: usize) {
    with_manager(records, m, |manager| manager.mEffects.clear());
}

pub(crate) fn aem_effects_add(records: &AreaRecords, m: usize, effect: usize) {
    records.effects.retain(effect);
    with_manager(records, m, |manager| {
        manager.mEffects.items.push(AreaEffectHandle::from_raw(effect).expect("live area effect"))
    });
}

pub(crate) fn aem_templates_count(records: &AreaRecords, m: usize) -> usize {
    with_manager(records, m, |manager| manager.mTemplates.len())
}

pub(crate) fn aem_template_at(records: &AreaRecords, m: usize, index: usize) -> usize {
    with_manager(records, m, |manager| AreaTemplateHandle::opt_raw(manager.mTemplates[index]))
}

/// `mTemplates.clear()` (each was dereferenced first).
pub(crate) fn aem_templates_clear(records: &AreaRecords, m: usize) {
    with_manager(records, m, |manager| manager.mTemplates.clear());
}

pub(crate) fn aes_templates_push(records: &AreaRecords, m: usize, t: usize) {
    with_manager(records, m, |manager| manager.mTemplates.push(AreaTemplateHandle::from_raw(t)));
}

// ---- the units through ee_sim's views

/// `t->IsRepairable()`: alive, below its maximum hit points, built.
pub(crate) fn aeh_repairable(owner: Option<&WorldCell>, t: usize) -> bool {
    let owner = owner.expect("area effect repair check requires world owner");
    read_unit_in(owner, UnitKey::Handle(t), |world, unit| {
        let hp = unit.unit.mHitPoints as i32;
        let stats = world.upgrade(unit.unit.mStats?.raw_u64())?;
        Some(hp > 0 && hp < stats.fields.mMaxHitPoints as i32 && unit.complex.mIsBuilt)
    })
    .unwrap_or(false)
}

pub(crate) fn aeh_set_hit_points(t: usize, v: i32) {
    crate::gamecpp::gameops_direct::cx_set_hit_points(t, &[v as i64], &[]);
}

pub(crate) fn aes_world_unit(id: u64) -> usize {
    crate::gamecpp::gameops_direct::world_unit(0, &[id as u32 as i64], &[]) as usize
}

/// The pass may unlink a unit or recycle its slot. Remember its generation
/// and only read the next link once the callback has finished.
fn pass_step(
    world: &ee_sim::World,
    id: ee_sim::ids::UnitId,
    unit: &ee_sim::world::unit::Unit,
) -> (ee_sim::ids::UnitId, usize) {
    let complex = unit.unit.mComplexUnit.and_then(|part| world.units().handle_of(part)).unwrap_or(0);
    (id, complex as usize)
}

pub(crate) fn aem_for_each(owner: Option<&WorldCell>, records: &AreaRecords, pass: u32, arg: usize, elapsed: f32) {
    let world_owner = owner.expect("area effect pass requires world owner");
    let players = super::civ_direct::aec_num_players();
    for i in 1..players {
        let player = super::civ_direct::aec_player(i);
        let Some(first) = ee_sim::units::player::with_player(player as u64, |p| p.objects.mFirstUnit.raw()) else {
            continue;
        };
        let mut step = read_unit_in(world_owner, UnitKey::Handle(first), |world, unit| {
            Some(pass_step(world, world.units().id_of_handle(unit.as_handle())?, unit))
        });
        while let Some((id, complex)) = step {
            if complex != 0 {
                area_effect_obj::pass(&mut AreaFfi { owner, records }, pass, arg, elapsed, complex);
            }
            step = read_unit_in(world_owner, UnitKey::Id(id), |world, unit| {
                let next = unit.rts.mNext?;
                Some(pass_step(world, next, world.units().get(next)?))
            });
        }
    }
}

pub(crate) fn aem_apply_area_effects(unit: usize) {
    // SAFETY: a live complex unit, on the simulation thread
    ee_sim::units::cu_world::apply_area_effects(&mut ee_sim::units::cu_body::game::Game::default(), unit as u64);
}

pub(crate) fn aem_remove_affecting(unit: usize) {
    // SAFETY: as above
    ee_sim::units::cu_world::remove_affecting_area_effects(
        &mut ee_sim::units::cu_body::game::Game::default(),
        unit as u64,
    );
}

/// `unit->UpdateAreaEffects((unsigned long)elapsed)`: its own effects moved to its 2D location and recounted.
pub(crate) fn aem_update_area_effects(owner: Option<&WorldCell>, records: &AreaRecords, unit: usize, elapsed: f32) {
    let world_owner = owner.expect("area effect update requires world owner");
    let at = read_unit_in(world_owner, UnitKey::Handle(unit), |_, u| {
        let m = u.physical_model.location.m;
        Some([m[0][3], m[1][3]])
    })
    .unwrap_or_default();
    let value = (elapsed as u32) as f32;
    crate::screens::area_effect_lists::move_and_update(
        &mut AreaFfi { owner, records },
        EffectList(unit, UnitEffectList::Generated),
        at[0],
        at[1],
        value,
    );
}

// ---- the continent query tile

struct Scratch {
    tile: [i32; 2],
}

static SCRATCH: Mutex<Scratch> = Mutex::new(Scratch { tile: [0; 2] });

fn scratch<R>(f: impl FnOnce(&mut Scratch) -> R) -> R {
    f(&mut SCRATCH.lock().unwrap_or_else(|e| e.into_inner()))
}

pub(crate) fn aeh_tile_x(v: i32) {
    scratch(|s| s.tile[0] = v);
}

pub(crate) fn aeh_tile_y(v: i32) {
    scratch(|s| s.tile[1] = v);
}

/// `gContinentManager.GetContinent(tile, kAIPathNonSpace)` of the host's tile.
pub(crate) fn aeh_continent() -> i32 {
    let tile = scratch(|s| s.tile);
    crate::gamecpp::gameops_direct::continent_of_tile(0, &[tile[0] as i64, tile[1] as i64], &[]) as i32
}

// ---- the graphic effects and media

/// `EEMedia::Get(id)` (NULL past the table).
pub(crate) fn ae_media_get(id: i32) -> usize {
    crate::preload_media::media_get(id as u32 as u64)
}

// ---- the template file (`EEAEManager::Load`) and the running state

static DATA: Mutex<Option<EeAreaEffectData>> = Mutex::new(None);

fn data<R>(f: impl FnOnce(&mut EeAreaEffectData) -> R) -> R {
    let mut d = DATA.lock().unwrap_or_else(|e| e.into_inner());
    f(d.get_or_insert_with(EeAreaEffectData::default))
}

pub(crate) fn aes_file_open(file: usize) {
    crate::gamecpp::gameops_direct::file_open_read(file, &[], &[]);
}

pub(crate) fn aes_file_close(file: usize) {
    crate::gamecpp::gameops_direct::file_close(file, &[], &[]);
}

pub(crate) fn aes_file_read_count(file: usize, count: EeScreensShimULongOut) -> i32 {
    use ee_base::fs::FsFile;
    ee_base::fs::cppfile::CppFile(file as *mut _).read_u32(count.0)
}

/// The record zeroed.
pub(crate) fn aes_data_clear() {
    data(|d| *d = EeAreaEffectData::default());
}

/// The next record's bytes from the file -> the read's result.
pub(crate) fn aes_data_read(file: usize) -> i32 {
    let mut bytes = [0; core::mem::size_of::<EeAreaEffectData>()];
    let (result, _) = crate::gamecpp::persistent::Pf(file).read_chars(&mut bytes);
    data(|d| *d = EeAreaEffectData::from_db_bytes(&bytes));
    result as i32
}

pub(crate) fn aes_data_id() -> i64 {
    data(|d| d.mID as i64)
}

/// `Init(record)` of the template.
pub(crate) fn aes_template_init(records: &AreaRecords, t: usize) -> bool {
    let d = data(|d| *d);
    area_effect_obj::template_init(&mut AreaFfi { owner: None, records }, t, &d)
}

fn debug_out(text: &str) {
    ee_base::error::debug_out_str(text);
}

pub(crate) fn aes_template_error() {
    let name = data(|d| {
        let n = d.mName.iter().position(|&c| c == 0).unwrap_or(d.mName.len());
        d.mName[..n].iter().map(|&c| c as u8).collect::<Vec<u8>>()
    });
    debug_out(&format!(
        "Error reading area effect template {}...fix me in EEAEManager.cpp!\n",
        String::from_utf8_lossy(&name)
    ));
}

pub(crate) fn aes_debug_lost(count: u64) {
    debug_out(&format!("EEAEManager: {} saved area effects are not the loaded ones\n", count as u32));
}

// ---- the capture's (TEST ONLY)

pub(crate) fn aec_media_count() -> u64 {
    crate::preload_media::media_count()
}

pub(crate) fn aec_media_at(index: u64) -> usize {
    crate::preload_media::media_get(index as u32 as u64)
}
