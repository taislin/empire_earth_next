//! The area effects' objects and containers owned by Rust, and the world calls EEAEManager.cpp's shims made
//! (player/tech round 8; the unit is gone). An effect (`EEAreaEffect`) and a template (`EEAreaEffectTemplate`) are
//! Rust-made objects (ee_sim world heads.rs `AreaEffectHead`, `AreaEffectTemplateHead`: their reference count, then
//! their records; no vtable), freed by their last dereference; the lists (a unit's own and affecting effects, the
//! manager's active list) and the manager's templates are `Vec` parts in their records (`EeAreaEffectList`,
//! `EeAreaEffectTemplateList`). Each function below answers one call of `game_cpp.rs`'s shim list (`= ae_direct::x`)
//! as its C++ shim did: the containers and records directly, the other C++ objects through the game host's
//! operations (`gamecpp::h`), the units through ee_sim's views.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;
use std::sync::Mutex;

use ee_sim::tech::area_effect::{
    EeAreaEffectCount, EeAreaEffectData, EeAreaEffectFields, EeAreaEffectList, EeAreaEffectManagerFields,
    EeAreaEffectTemplateFields, EeAreaEffectTemplateLinks, EeCxxAreaEffect, EeCxxAreaEffectTemplate, EeCxxMedia,
};
use ee_sim::world::heads::{AreaEffectHead, AreaEffectTemplateHead};
use ee_sim::world::unit_class_fields::EeCxxGraphicEffect;
use ee_sim::world::{UnitView, WorldRead, WorldView};

use crate::gamecpp::{h, O};
use crate::screens::area_effect_obj;
use crate::screens::game_cpp::{EeScreensShimLongOut, EeScreensShimOut, EeScreensShimULongOut, Ffi};

// ---- the objects

/// The reference count of an effect or a template (both heads start with it).
fn count<'a>(object: usize) -> &'a mut u32 {
    // SAFETY: a live Rust-made effect or template (its head's first record)
    unsafe { &mut (*(object as *mut EeAreaEffectCount)).mReferenceCount }
}

/// `Reference()` of an effect or a template.
pub(crate) fn reference(object: usize) {
    let c = count(object);
    *c = c.wrapping_add(1);
}

/// `new EEAreaEffect(template)`: the object (one reference), then its constructor's body.
pub(crate) fn aem_effect_new(t: usize) -> usize {
    let head = Box::new(AreaEffectHead {
        count: EeAreaEffectCount { mReferenceCount: 1 },
        fields: EeAreaEffectFields::default(),
    });
    let effect = Box::into_raw(head) as usize;
    area_effect_obj::construct(&mut Ffi, effect, t);
    effect
}

/// An effect's `Dereference()`: at the last one, its destructor's body, then the object freed.
pub(crate) fn effect_dereference(effect: usize) {
    let c = count(effect);
    *c = c.wrapping_sub(1);
    if *c == 0 {
        area_effect_obj::destroy(&mut Ffi, effect);
        // SAFETY: made by `aem_effect_new`; the last reference is gone
        drop(unsafe { Box::from_raw(effect as *mut AreaEffectHead) });
    }
}

/// `new EEAreaEffectTemplate`: the object (one reference), then its constructor's body.
pub(crate) fn aes_template_new() -> usize {
    let head = Box::new(AreaEffectTemplateHead {
        count: EeAreaEffectCount { mReferenceCount: 1 },
        fields: EeAreaEffectTemplateFields::default(),
        links: EeAreaEffectTemplateLinks::default(),
    });
    let t = Box::into_raw(head) as usize;
    area_effect_obj::template_construct(&mut Ffi, t);
    t
}

/// `t->Reference()`.
pub(crate) fn ae_template_reference(t: usize) {
    reference(t);
}

/// `t->Dereference()`: at the last one, its destructor's body, then the object freed.
pub(crate) fn ae_template_dereference(t: usize) {
    let c = count(t);
    *c = c.wrapping_sub(1);
    if *c == 0 {
        area_effect_obj::template_destroy(&mut Ffi, t);
        // SAFETY: made by `aes_template_new`; the last reference is gone
        drop(unsafe { Box::from_raw(t as *mut AreaEffectTemplateHead) });
    }
}

/// A template's links (graphic effects, media).
fn links<'a>(t: usize) -> &'a mut EeAreaEffectTemplateLinks {
    // SAFETY: a live template
    unsafe { &mut (*(t as *mut AreaEffectTemplateHead)).links }
}

pub(crate) fn aet_set_effect(t: usize, effect: usize) {
    links(t).mGraphicEffect = effect as *mut EeCxxGraphicEffect;
}

pub(crate) fn aet_set_effect18(t: usize, effect: usize) {
    links(t).mGraphicEffect18 = effect as *mut EeCxxGraphicEffect;
}

pub(crate) fn aet_set_media(t: usize, media: usize) {
    links(t).mMedia = media as *mut EeCxxMedia;
}

pub(crate) fn ael_t_effect(t: usize) -> usize {
    links(t).mGraphicEffect as usize
}

pub(crate) fn ael_t_effect18(t: usize) -> usize {
    links(t).mGraphicEffect18 as usize
}

pub(crate) fn ael_t_media(t: usize) -> usize {
    links(t).mMedia as usize
}

// ---- the lists (`UReferenceContainer<EEAreaEffect*>`'s members)

fn list<'a>(l: usize) -> &'a mut EeAreaEffectList {
    // SAFETY: a live list record (a unit's, the manager's, or one `ael_list_new` made)
    unsafe { &mut *(l as *mut EeAreaEffectList) }
}

pub(crate) fn ael_count(l: usize) -> usize {
    list(l).mCount
}

pub(crate) fn ael_at(l: usize, index: usize) -> usize {
    list(l).items()[index] as usize
}

/// `Add(effect)`: referenced, then appended.
pub(crate) fn ael_add(l: usize, effect: usize) {
    reference(effect);
    list(l).with_vec(|v| v.push(effect as *mut EeCxxAreaEffect));
}

/// `Remove(effect)`: the first slot holding it dereferenced, then erased.
pub(crate) fn ael_remove(l: usize, effect: usize) {
    let Some(at) = list(l).items().iter().position(|&e| e as usize == effect) else { return };
    effect_dereference(effect);
    list(l).with_vec(|v| {
        v.remove(at);
    });
}

/// `Clear()`: every effect dereferenced, then the list emptied (its array freed).
pub(crate) fn clear(l: usize) {
    let items: Vec<usize> = list(l).items().iter().map(|&e| e as usize).collect();
    for e in items {
        effect_dereference(e);
    }
    list(l).free();
}

/// `operator=(other)`: cleared, then a referenced copy of each of `other`'s effects (read after the clear: a list
/// assigned to itself ends empty, as the original's did).
pub(crate) fn ael_list_assign(l: usize, other: usize) {
    clear(l);
    let items: Vec<usize> = list(other).items().iter().map(|&e| e as usize).collect();
    for e in items {
        ael_add(l, e);
    }
}

/// `new EEUnitAreaEffectList`.
pub(crate) fn ael_list_new() -> usize {
    Box::into_raw(Box::new(EeAreaEffectList::default())) as usize
}

/// `delete list`: cleared, then freed.
pub(crate) fn ael_list_free(l: usize) {
    clear(l);
    // SAFETY: made by `ael_list_new`
    drop(unsafe { Box::from_raw(l as *mut EeAreaEffectList) });
}

// ---- the units' lists and the manager

fn own(unit: usize) -> usize {
    crate::gamecpp::records::with_unit_mut(unit, |u| core::ptr::addr_of_mut!(u.complex.mAreaEffects) as usize)
}

fn affecting(unit: usize) -> usize {
    crate::gamecpp::records::with_unit_mut(unit, |u| core::ptr::addr_of_mut!(u.complex.mAffectingAreaEffects) as usize)
}

pub(crate) fn aes_own_count(unit: usize) -> usize {
    ael_count(own(unit))
}

pub(crate) fn aes_own_at(unit: usize, index: usize) -> usize {
    ael_at(own(unit), index)
}

pub(crate) fn aes_affecting_count(unit: usize) -> usize {
    ael_count(affecting(unit))
}

pub(crate) fn aes_affecting_at(unit: usize, index: usize) -> usize {
    ael_at(affecting(unit), index)
}

pub(crate) fn aes_affecting_clear(unit: usize) {
    clear(affecting(unit));
}

pub(crate) fn aem_affecting_add(unit: usize, effect: usize) {
    ael_add(affecting(unit), effect);
}

pub(crate) fn aem_affecting_list(unit: usize) -> usize {
    affecting(unit)
}

pub(crate) fn aem_list_count(l: usize) -> usize {
    ael_count(l)
}

pub(crate) fn aem_list_at(l: usize, index: usize) -> usize {
    ael_at(l, index)
}

/// `&gAEManager` (its storage is Rust's: gamecpp global_objects.rs).
pub(crate) fn aem_manager() -> usize {
    crate::gamecpp::global_objects::gAEManager.as_mut_ptr() as usize
}

fn manager<'a>(m: usize) -> &'a mut EeAreaEffectManagerFields {
    // SAFETY: the live manager (`EEAEManager : EeAreaEffectManagerFields`, its only base)
    unsafe { &mut *(m as *mut EeAreaEffectManagerFields) }
}

fn effects(m: usize) -> usize {
    core::ptr::addr_of_mut!(manager(m).mEffects) as usize
}

pub(crate) fn aem_effects_count(m: usize) -> usize {
    ael_count(effects(m))
}

pub(crate) fn aem_effects_at(m: usize, index: usize) -> usize {
    ael_at(effects(m), index)
}

pub(crate) fn aem_effects_release(m: usize) {
    clear(effects(m));
}

/// `mEffects.mItems.clear()` (after the release: already empty).
pub(crate) fn aem_effects_erase(m: usize) {
    list(effects(m)).free();
}

pub(crate) fn aem_effects_add(m: usize, effect: usize) {
    ael_add(effects(m), effect);
}

pub(crate) fn aem_templates_count(m: usize) -> usize {
    manager(m).mTemplates.mCount
}

pub(crate) fn aem_template_at(m: usize, index: usize) -> usize {
    manager(m).mTemplates.items()[index] as usize
}

/// `mTemplates.clear()` (each was dereferenced first).
pub(crate) fn aem_templates_clear(m: usize) {
    manager(m).mTemplates.free();
}

pub(crate) fn aes_templates_push(m: usize, t: usize) {
    manager(m).mTemplates.with_vec(|v| v.push(t as *mut EeCxxAreaEffectTemplate));
}

// ---- the units through ee_sim's views

fn token() -> WorldRead {
    // SAFETY: these calls come from the area effects' passes and hosts, on the thread that holds the world
    crate::gamecpp::records::world_read()
}

fn with_unit<R>(handle: usize, default: R, f: impl FnOnce(&UnitView<'_>) -> R) -> R {
    let t = token();
    match crate::gamecpp::records::arena_unit_view(&t, handle as u64) {
        Some(u) => f(&u),
        None => default,
    }
}

/// `t->IsRepairable()`: alive, below its maximum hit points, built.
pub(crate) fn aeh_repairable(t: usize) -> bool {
    with_unit(t, false, |u| {
        let hp = u.hit_points() as i32;
        let max = u.stats().map_or(0, |s| s.max_hit_points() as i32);
        hp > 0 && hp < max && u.is_built()
    })
}

/// `t->GetCommandType() == kActionIdle`.
pub(crate) fn aeh_idle(t: usize) -> bool {
    const ACTION_IDLE: u32 = 5000;
    with_unit(t, false, |u| u.command_type() == ACTION_IDLE)
}

/// `t->SetCloakableChain(true)`.
pub(crate) fn aeh_cloak(t: usize) {
    ee_sim::units::player_rest::game::ee_units_cloak_chain(t as u64, 0, true);
}

/// `t->SetCloakableChain(t->mUnitClass->mIsCloakable)`.
pub(crate) fn aeh_set_cloakable_own(t: usize) {
    let cloakable = with_unit(t, false, |u| u.class().is_some_and(|c| c.unit_class().fields.mIsCloakable));
    ee_sim::units::player_rest::game::ee_units_cloak_chain(t as u64, 0, cloakable);
}

/// The minimap's dot of `t` off the map (`MoveUnit(t, -10000, -10000, its tile)`).
pub(crate) fn aeh_minimap_hide(t: usize) {
    let (x, y) = with_unit(t, (0, 0), |u| u.tile_xy());
    let mm = crate::gamecpp::globals::get!(gMiniMap);
    crate::gamecpp::minimap::ee_gamecpp_minimap_move_unit(mm, t as *mut c_void, -10000, -10000, x as i32, y as i32);
}

pub(crate) fn aeh_allied(player: usize, other: usize) -> bool {
    ee_sim::world::player_fields::allied_with(player as u64, other as u64)
}

pub(crate) fn aeh_set_hit_points(t: usize, v: i32) {
    crate::gamecpp::gameops_direct::cx_set_hit_points(t, &[v as i64], &[]);
}

pub(crate) fn aem_unit_protected(unit: usize) -> bool {
    crate::gamecpp::gameops_direct::cx_is_protected(unit, &[], &[]) != 0
}

pub(crate) fn ae_unit_reference(unit: usize) {
    crate::gamecpp::unit_reference(unit);
}

pub(crate) fn ae_unit_dereference(unit: usize) {
    crate::gamecpp::unit_dereference(unit);
}

/// `gWorld.GetGameVariant()->mMoraleBonus`.
pub(crate) fn ae_morale_bonus() -> i64 {
    // SAFETY: the world's game variant record (the tech host's)
    unsafe { (*crate::tech_tree::host::world_variant()).mMoraleBonus as i64 }
}

/// `gWorld.mEffectManager->CreateUnitEffect(unit, effect, NULL, false, 0, 0)`.
pub(crate) fn ae_create_unit_effect(unit: usize, effect: usize) {
    crate::gamecpp::gameops_direct::eff_unit(unit, &[effect as i64, 0, 0, 0, 0], &[]);
}

pub(crate) fn aes_world_unit(id: u64) -> usize {
    crate::gamecpp::gameops_direct::world_unit(0, &[id as u32 as i64], &[]) as usize
}

/// The pass's units (`EEForEachPlayersUnit` with the pass's functor): each player's units in order, each one's
/// complex unit.
pub(crate) fn aem_for_each(pass: u32, arg: usize, player: u64, elapsed: f32, x: f32, y: f32) {
    let players = {
        let t = token();
        WorldView::global(&t).map_or(0, |w| w.num_players() as usize)
    };
    let mut i = 1;
    while i < players {
        let p = {
            let t = token();
            WorldView::global(&t).and_then(|w| w.player(i)).map_or(0, |p| p.handle() as usize)
        };
        if p != 0 {
            let mut unit = {
                let t = token();
                // SAFETY: a live player
                unsafe { ee_sim::world::PlayerView::of(&t, p as u64) }
                    .and_then(|p| p.first_unit())
                    .map_or(0, |u| u.handle() as usize)
            };
            while unit != 0 {
                let complex = with_unit(unit, 0, |u| u.complex_unit_handle() as usize);
                if complex != 0 {
                    area_effect_obj::pass(&mut Ffi, pass, arg, player, elapsed, x, y, complex);
                }
                unit = with_unit(unit, 0, |u| u.next().map_or(0, |n| n.handle() as usize));
            }
        }
        i += 1;
    }
}

pub(crate) fn aem_apply_area_effects(unit: usize) {
    use ee_sim::units::cu_world::EE_UNITS_CU_DO_APPLY_AREA_EFFECTS;
    // SAFETY: a live complex unit, on the simulation thread
    ee_sim::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_APPLY_AREA_EFFECTS, unit as *mut c_void, 0, 0, 0);
}

pub(crate) fn aem_remove_affecting(unit: usize) {
    use ee_sim::units::cu_world::EE_UNITS_CU_DO_REMOVE_AFFECTING;
    // SAFETY: as above
    ee_sim::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_REMOVE_AFFECTING, unit as *mut c_void, 0, 0, 0);
}

/// `unit->UpdateAreaEffects((unsigned long)elapsed)`: its own effects moved to its 2D location and recounted.
pub(crate) fn aem_update_area_effects(unit: usize, elapsed: f32) {
    let at = with_unit(unit, [0.0f32; 3], |u| u.location());
    let value = (elapsed as u32) as f32;
    crate::screens::area_effect_lists::move_and_update(&mut Ffi, own(unit), at[0], at[1], value);
}

// ---- the collector's scratch (the manager's living units, the morale buildings around an effect)

struct Scratch {
    /// the manager's rectangle (left, top, right, bottom) and units
    aem: [i32; 4],
    aem_units: Vec<u64>,
    /// the host's rectangle, units and tile
    aeh: [i32; 4],
    aeh_units: Vec<u64>,
    tile: [i32; 2],
}

static SCRATCH: Mutex<Scratch> =
    Mutex::new(Scratch { aem: [0; 4], aem_units: Vec::new(), aeh: [0; 4], aeh_units: Vec::new(), tile: [0; 2] });

fn scratch<R>(f: impl FnOnce(&mut Scratch) -> R) -> R {
    f(&mut SCRATCH.lock().unwrap_or_else(|e| e.into_inner()))
}

pub(crate) fn aem_units_clear() {
    scratch(|s| s.aem_units.clear());
}

pub(crate) fn aem_rect_left(v: i32) {
    scratch(|s| s.aem[0] = v);
}

pub(crate) fn aem_rect_top(v: i32) {
    scratch(|s| s.aem[1] = v);
}

pub(crate) fn aem_rect_right(v: i32) {
    scratch(|s| s.aem[2] = v);
}

pub(crate) fn aem_rect_bottom(v: i32) {
    scratch(|s| s.aem[3] = v);
}

/// The collector's living units under the manager's rectangle (`EEAEAliveUnit`), unique.
pub(crate) fn aem_collect_alive() {
    let (rect, mut units) = scratch(|s| (s.aem, core::mem::take(&mut s.aem_units)));
    ee_sim::units::uu_ffi::collect_units(
        (rect[0], rect[1], rect[2], rect[3]),
        |u| with_unit(u as usize, false, |v| v.hit_points() as i32 > 0),
        &mut units,
    );
    scratch(|s| s.aem_units = units);
}

pub(crate) fn aem_units_count() -> usize {
    scratch(|s| s.aem_units.len())
}

/// The collected unit's `mComplexUnit`.
pub(crate) fn aem_unit_complex(index: usize) -> usize {
    let u = scratch(|s| s.aem_units[index]);
    with_unit(u as usize, 0, |v| v.complex_unit_handle() as usize)
}

pub(crate) fn aeh_rect_left(v: i32) {
    scratch(|s| s.aeh[0] = v);
}

pub(crate) fn aeh_rect_top(v: i32) {
    scratch(|s| s.aeh[1] = v);
}

pub(crate) fn aeh_rect_right(v: i32) {
    scratch(|s| s.aeh[2] = v);
}

pub(crate) fn aeh_rect_bottom(v: i32) {
    scratch(|s| s.aeh[3] = v);
}

pub(crate) fn aeh_units_clear() {
    scratch(|s| s.aeh_units.clear());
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

/// The effect's owner's player (`gWorld.mPlayers[effect->mPlayer]`).
fn effect_player(effect: usize) -> u64 {
    // SAFETY: a live effect
    let id = unsafe { (*(effect as *const AreaEffectHead)).fields.mPlayer };
    let t = token();
    usize::try_from(id).ok().and_then(|i| WorldView::global(&t).and_then(|w| w.player(i))).map_or(0, |p| p.handle())
}

/// The owner's living, built morale building (combat.yaml's morale buildings) for which `place` holds (its tile and
/// class tile size).
fn morale_building(unit: u64, player: u64, place: impl FnOnce(i64, i64, i64) -> bool) -> bool {
    with_unit(unit as usize, false, |u| {
        let Some(class) = u.class() else { return false };
        let mine = u.player().map_or(0, |p| p.handle()) == player;
        let kind = class.unit_type() as u32 as i32;
        let morale = ee_sim::tech::civ::rules().combat.morale_buildings.iter().any(|&b| b as i32 == kind);
        let (x, y) = u.tile_xy();
        mine && morale && u.hit_points() as i32 > 0 && u.is_built() && place(x, y, class.tile_size())
    })
}

/// The morale buildings whose footprint meets the host's rectangle (`EEAEMFBBuildingInRectangle`); their number.
pub(crate) fn aeh_count_in_rect(effect: usize) -> i32 {
    let player = effect_player(effect);
    let (rect, mut units) = scratch(|s| (s.aeh, core::mem::take(&mut s.aeh_units)));
    let [l, t, r, b] = rect.map(i64::from);
    let n = ee_sim::units::uu_ffi::collect_units(
        (rect[0], rect[1], rect[2], rect[3]),
        |u| morale_building(u, player, |x, y, size| l < x + size && r >= x && t < y + size && b >= y),
        &mut units,
    );
    scratch(|s| s.aeh_units = units);
    n
}

/// The morale buildings within `range` (squared) of `(x, y)` under the host's rectangle (`EEAEMFBBuildingInRange`).
pub(crate) fn aeh_count_in_range(effect: usize, x: i32, y: i32, range: f32) -> i32 {
    let player = effect_player(effect);
    let (rect, mut units) = scratch(|s| (s.aeh, core::mem::take(&mut s.aeh_units)));
    let n = ee_sim::units::uu_ffi::collect_units(
        (rect[0], rect[1], rect[2], rect[3]),
        |u| {
            morale_building(u, player, |ux, uy, _| {
                let dx = (x as i32).wrapping_sub(ux as i32);
                let dy = (y as i32).wrapping_sub(uy as i32);
                (dx.wrapping_mul(dx) as f32) + (dy.wrapping_mul(dy) as f32) <= range
            })
        },
        &mut units,
    );
    scratch(|s| s.aeh_units = units);
    n
}

// ---- the graphic effects and media

pub(crate) fn ae_graphic_effect_get(id: i32) -> usize {
    crate::gamecpp::gameops_direct::gfx_effect_get(0, &[id as i64], &[]) as usize
}

pub(crate) fn ae_graphic_effect_reference(effect: usize) {
    h(O::FwGeffRef, effect, &[]);
}

pub(crate) fn ae_graphic_effect_dereference(effect: usize) {
    h(O::FwGeffDeref, effect, &[]);
}

pub(crate) fn ael_effect_load(effect: usize, on_demand: bool) {
    h(O::FwGeffLoad, effect, &[on_demand as i64]);
}

pub(crate) fn ael_effect_unload(effect: usize) {
    h(O::FwGeffUnload, effect, &[]);
}

/// `EEMedia::Get(id)` (NULL past the table).
pub(crate) fn ae_media_get(id: i32) -> usize {
    crate::preload_media::media_get(id as u32 as u64)
}

pub(crate) fn ael_media_load(media: usize) {
    crate::preload_media::media_load(media, true);
}

pub(crate) fn ael_media_unload(media: usize) {
    crate::preload_media::media_load(media, false);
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
    crate::gamecpp::persistent::Pf(file).read_ulong(count.0) as i32
}

/// The record zeroed.
pub(crate) fn aes_data_clear() {
    // SAFETY: the record is plain bytes (all zero is valid)
    data(|d| *d = unsafe { core::mem::zeroed() });
}

/// The next record's bytes from the file -> the read's result.
pub(crate) fn aes_data_read(file: usize) -> i32 {
    data(|d| {
        let size = core::mem::size_of::<EeAreaEffectData>() as u32;
        crate::gamecpp::persistent::Pf(file).read_chars(d as *mut EeAreaEffectData as *mut u8, size).0 as i32
    })
}

pub(crate) fn aes_data_id() -> i64 {
    data(|d| d.mID as i64)
}

/// `Init(record)` of the template.
pub(crate) fn aes_template_init(t: usize) -> bool {
    let d = data(|d| *d);
    area_effect_obj::template_init(&mut Ffi, t, &d)
}

fn debug_out(text: &str) {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    h(O::DuDebugOut, 0, &[bytes.as_ptr() as usize as i64]);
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

/// The loaded game's fix-up at its first tick (`EEAfterLoad`): the state put back, then freed.
pub(crate) fn aes_after_load(state: usize) {
    extern "C" fn run(state: usize) {
        // SAFETY: the record `ee_screens_aes_load` read and boxed, owned by this call (put back, then freed)
        let state = unsafe { Box::from_raw(state as *mut ee_sim::tech::area_effect_save::EeAreaEffectRunning) };
        crate::screens::area_effect_running::restore(&mut crate::screens::game_cpp::Ffi, &state);
    }
    crate::gamecpp::persistent::after_load(run, state);
}

// ---- the capture's (TEST ONLY)

pub(crate) fn aec_effect_index(effect: usize) -> i32 {
    ee_render::gfx::geffect_table::ee_gfx_geffect_index_of(effect as *const c_void) as i32
}

pub(crate) fn aec_media_count() -> u64 {
    crate::preload_media::media_count()
}

pub(crate) fn aec_media_at(index: u64) -> usize {
    crate::preload_media::media_get(index as u32 as u64)
}

/// `EEMedia::Get(index)` for the scenario events' media effect (ee_sim scenario event_native.rs: was EEAEManager.cpp's
/// shim)
#[cfg(not(test))]
pub fn ee_screenscpp_aec_media_at(index: u64) -> usize {
    aec_media_at(index)
}

pub(crate) fn aec_mem_new() -> usize {
    h(O::MemFileNew, 0, &[1000, 1, 1]) as usize
}

pub(crate) fn aec_mem_save(file: usize) {
    crate::screens::civ_whole_ffi::ee_screens_aes_save(file as *mut c_void);
}

pub(crate) fn aec_mem_position(file: usize, out: EeScreensShimLongOut) {
    // SAFETY: the live memory file (an FSFile) and the shim's out long
    unsafe {
        ee_base::fs::cppfile::ee_fs_file_get_position(file as *const ee_base::fs::spec::EeFsSpec, out.0 as *mut _)
    };
}

pub(crate) fn aec_mem_bytes(file: usize, out: EeScreensShimOut, length: usize) {
    let data = h(O::FxMemoryData, file, &[]) as usize as *const u8;
    // SAFETY: the memory file's bytes (at least `length`) and the shim's out text
    unsafe { crate::screens::game_cpp::ee_screens_shim_out(out.0, data, length) };
}

pub(crate) fn aec_mem_free(file: usize) {
    h(O::MemFileDelete, file, &[]);
}
