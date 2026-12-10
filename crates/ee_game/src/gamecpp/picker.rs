//! The unit picker's bodies (was EEUnitPicker.cpp; game core lane round 9): its walks' host (ee_gfx pick_walk.rs's
//! questions of the units, the classes and the picker), Contains, the two pickers' lock and reference, AddUnit's entry,
//! Clear, Reset and the fog factor. Each C++ call or member is a case of EEUnitPicker.cpp's `EEPickerOp` (chained
//! from EERenderObject.cpp's `EECore9OpA`); the methods forward here. Only a game with a window runs these.

use std::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DPlane, Ge3DPoint, GeRectangle, GeTransformation};
use ee_base::ts::{ee_ts_section_new, EeTsSection};
use ee_render::ge::modobj::{ee_ge_pm_set_model, PlacedModel};
use ee_render::ge::rastobj::ee_ge_rast_placed_pixel_size;
#[cfg(test)]
use ee_render::ge::rastobj::{EeGeRastColor, EeGeRastFog};
use ee_render::ge::viewport::GeViewport;
use ee_render::geval::viewport_ffi::{ee_ge_viewport_default, ee_ge_viewport_frustum_planes};
use ee_render::gfx::pick::{admits, EeGfxPickAdd, EeGfxPickUnit};
use ee_render::gfx::pick_walk::{
    ee_gfx_pick_box, ee_gfx_pick_find_unit, EeGfxPickBoxUnit, EeGfxPickEntry, EeGfxPickFindUnit, EeGfxPickHost,
    EeGfxPickView,
};
use ee_sim::geom::collision::CollisionModelId;

use super::rast::rast;
use super::P;

/// `EEUnitPicker`'s storage.
#[repr(C)]
struct PickerFields {
    viewport: GeViewport,
    lock: *const EeTsSection,
    entries: *mut EeGfxPickEntry,
    capacity: u32,
    count: u32,
    show_hidden: i32,
    orthographic: bool,
}

fn picker_mut<'a>(p: P) -> &'a mut PickerFields {
    super::records::at_head_mut(p, 0)
}

fn picker_lock(p: P, enter: bool) {
    let s = super::ts_section(picker_mut(p).lock as P);
    if enter {
        s.enter(&ee_base::ts::PlatHost);
    } else {
        s.leave(&ee_base::ts::PlatHost);
    }
}

/// Locks or unlocks the global unit picker (`gUnitPicker`).
pub(crate) fn lock_default(enter: bool) {
    picker_lock(unit_picker(), enter);
}

fn entry_at<'a>(p: P, index: usize) -> &'a mut EeGfxPickEntry {
    super::records::at_head_mut(picker_mut(p).entries as P, index * core::mem::size_of::<EeGfxPickEntry>())
}

/// A unit's members the walks read, from its records (units round 16: were EEUnitPicker.cpp's field cases); each
/// keeps the C++ `return`'s conversion. A handle is a live `EEUnit*` (with a class; with stats for the scale).
mod rec {
    use super::P;
    use crate::gamecpp::records;

    pub(super) fn unit_type(u: P) -> u32 {
        records::uc(records::unit_class(u)).mUnitType as u32
    }
    pub(super) fn category(u: P) -> u32 {
        records::uc(records::unit_class(u)).mCategory as u32
    }
    pub(super) fn family(u: P) -> u32 {
        records::uc(records::unit_class(u)).mFamily as u32
    }
    pub(super) fn wall(u: P) -> bool {
        records::uc(records::unit_class(u)).mIsWall
    }
    pub(super) fn projectile(u: P) -> bool {
        records::uc(records::unit_class(u)).mIsProjectile
    }
    pub(super) fn resource_type(u: P) -> u32 {
        records::with_unit(u, |unit| unit.unit.mResourceType as u32)
    }
    pub(super) fn scale(u: P) -> f32 {
        records::ref_of(ee_sim::units::rec::stats(u as u64)).mScale
    }
}

/// The picker's entry count (`mCount`).
fn count<'a>(picker: P) -> &'a mut u32 {
    &mut picker_mut(picker).count
}

/// EEUnitPicker::Contains: whether the picker holds a unit (by id, from the last entry).
pub fn ee_gamecpp_picker_contains(picker: *mut c_void, unit: *mut c_void) -> bool {
    let (picker, unit) = (picker as P, unit as P);
    let mut found = false;
    let n = *count(picker) as i32;
    if n > 0 {
        let mut i = n - 1;
        while i >= 0 && !found {
            found = entry_at(picker, i as usize).unit_id as i64 == super::unit_id(unit);
            i -= 1;
        }
    }
    found
}

/// EEUnitPicker::PickUnit (`reference`: the unit referenced) and PickUnitUnreferenced: the unit under a screen point,
/// searched under the picker's lock.
///
/// # Safety
/// `point` is a readable screen point (two floats).
pub unsafe fn ee_gamecpp_picker_pick(
    picker: *mut c_void,
    point: *const f32,
    prefer_resources: i32,
    reference: bool,
) -> *mut c_void {
    let picker = picker as P;
    picker_lock(picker, true);
    let unit = find_unit(picker, point as *const Ge2DPoint, prefer_resources);
    if reference && unit != 0 {
        super::unit_reference(unit);
    }
    picker_lock(picker, false);
    unit as *mut c_void
}

/// Picks a unit from `gUnitPicker` at screen point `at`.
#[cfg(not(test))]
pub(crate) fn pick_default_at(at: [f32; 2], prefer_resources: i32, reference: bool) -> P {
    let picker = unit_picker();
    picker_lock(picker, true);
    let unit = find_unit(picker, at.as_ptr() as *const Ge2DPoint, prefer_resources);
    if reference && unit != 0 {
        super::unit_reference(unit);
    }
    picker_lock(picker, false);
    unit
}

enum PickCmd<'a> {
    PmSetModel(*mut *mut c_void, *mut c_void, &'a mut CollisionModelId),
    PlacedPixelSize(usize, *const c_void, &'a GeViewport, bool, &'a mut f32),
    FindUnit(&'a EeGfxPickHost, *mut EeGfxPickEntry, u32, &'a EeGfxPickView, *const Ge2DPoint, bool),
}

fn exec_pick(cmd: PickCmd<'_>) -> P {
    // SAFETY: live picker, placed-model, viewport, and rasterizer handles
    unsafe {
        match cmd {
            PickCmd::PmSetModel(slot, model, out_id) => {
                *out_id = ee_ge_pm_set_model(slot, model);
                0
            }
            PickCmd::PlacedPixelSize(rast_p, entry, vp, ortho, out) => {
                *out = ee_ge_rast_placed_pixel_size(ee_render::ge::cppobj::plain(rast_p), entry, vp, ortho);
                0
            }
            PickCmd::FindUnit(host, e, n, view, point, prefer) => {
                ee_gfx_pick_find_unit(host, e, n, view, point, prefer) as P
            }
        }
    }
}

fn set_entry_model(slot: &mut *const c_void, model: *mut c_void) -> CollisionModelId {
    let mut id = CollisionModelId::NULL;
    exec_pick(PickCmd::PmSetModel(core::ptr::from_mut(slot).cast(), model, &mut id));
    id
}

/// EEUnitPicker::Clear: the entries' models released, the picker emptied.
pub fn ee_gamecpp_picker_clear(picker: *mut c_void) {
    let picker = picker as P;
    let n = *count(picker);
    for i in 0..n {
        let e = entry_at(picker, i as usize);
        e.collision_model = set_entry_model(&mut e.model, std::ptr::null_mut());
    }
    *count(picker) = 0;
}

/// EEUnitPicker::Reset: emptied, then the frame's viewport, projection and see-through mode taken.
pub fn ee_gamecpp_picker_reset(picker: *mut c_void) {
    let picker_p = picker as P;
    ee_gamecpp_picker_clear(picker);
    let k = picker_mut(picker_p);
    k.viewport = *super::records::at_head_mut::<GeViewport>(super::rast::frame_viewport() as P, 0);
    k.orthographic = super::orthographic();
    k.show_hidden = *super::records::at_head_mut::<i32>(super::global_objects::gHiddenUnitsMode.0 as P, 0);
}

/// EEUnitPicker::AddUnit: a unit at a transformation when there is room and it is big enough on screen (ee_gfx
/// pick.rs admits): its id, and its complex unit's physical model at the transformation, or its graphic's first model
/// at its stats' scale.
///
/// # Safety
/// `transformation` is a readable transformation (sixteen floats).
pub fn ee_gamecpp_picker_add_unit(picker: *mut c_void, unit: *mut c_void, loc: &GeTransformation, pixel_size: f32) {
    let (picker, unit) = (picker as P, unit as P);
    let complex = crate::gamecpp::gameops_direct::un_get_complex(unit, &[], &[]) as usize;
    let index = *count(picker);
    let add = EeGfxPickAdd {
        count: index as u32,
        capacity: picker_mut(picker).capacity,
        pixel_size,
        unit_type: rec::unit_type(unit),
        category: rec::category(unit),
        projectile: rec::projectile(unit),
        free_camera: crate::gamecpp::globals::get!(gFreeCamera),
    };
    if !admits(&add) {
        return;
    }
    let entry = entry_at(picker, index as usize);
    entry.unit_id = super::unit_id(unit) as u32;
    if complex != 0 {
        let pm = &super::records::at_head_mut::<ee_sim::world::unit::Unit>(complex, 0).physical_model;
        let _ = set_entry_model(&mut entry.model, pm.model as *mut _);
        entry.volumes = pm.built_volumes;
        entry.collision_model = pm.collision_model;
        entry.scale = pm.scale;
        entry.frame = pm.frame;
        entry.location = *loc;
    } else {
        entry.frame = 0;
        let model =
            ee_render::gfx::effect_reads::Gobj(crate::gamecpp::gameops_direct::un_get_model(unit, &[], &[]) as usize)
                .model(0);
        entry.collision_model = set_entry_model(&mut entry.model, core::ptr::with_exposed_provenance_mut(model));
        entry.volumes = None;
        let scale = rec::scale(unit);
        entry.location = *loc;
        entry.scale = scale;
    }
    *count(picker) += 1;
}

/// GetFogFactor: a point's fog visibility (linear fog only, which it also turns off; else 1).
pub fn fog_factor(location: Ge3DPoint, fog: u32) -> f32 {
    if fog != 1 {
        return 1.0;
    }
    #[cfg(not(test))]
    let attributes = {
        let rast_p = super::globals::get!(gRasterizer) as usize;
        let screen_idx = *super::records::at_head_mut::<u32>(super::global_objects::gScreenIndex.0 as P, 0);
        crate::rts::ge_direct::rs(rast_p, screen_idx).fog
    };
    #[cfg(test)]
    let attributes = EeGeRastFog {
        color: EeGeRastColor { red: 0.0, green: 0.0, blue: 0.0 },
        kind: 0,
        density: 0.0,
        start: 0.0,
        end: 0.0,
        scale: 0.0,
    };
    rast().set_fog(0);
    let ci = super::records::at_head_mut::<GeViewport>(super::rast::frame_viewport() as P, 0).camera_inverse;
    let distance = location.y * ci.m[1][1] + location.z * ci.m[1][2] + location.x * ci.m[1][0] + ci.m[1][3];
    if distance <= attributes.start {
        1.0
    } else if distance <= attributes.end {
        1.0 - (distance - attributes.start) * attributes.scale
    } else {
        0.0
    }
}

// ---- the walks' host (ee_gfx pick_walk.rs EeGfxPickHost; the context: the picker)

fn pick_unit(picker: *mut c_void, index: u32) -> *mut c_void {
    super::map::world_unit(entry_at(picker as P, index as usize).unit_id as i64) as *mut c_void
}

/// the facts GetUnitPickPriority reads
fn facts(unit: P) -> EeGfxPickUnit {
    let (hit_points, resource_amount) =
        crate::gamecpp::records::with_unit(unit, |u| (u.unit.mHitPoints as i32, u.unit.mResourceAmount as i32));
    EeGfxPickUnit {
        complex: crate::gamecpp::gameops_direct::un_get_complex(unit, &[], &[]) as usize != 0,
        gaia: crate::gamecpp::gameops_direct::un_player(unit, &[], &[]) as usize
            == crate::gamecpp::records::g_player(0),
        wall: rec::wall(unit),
        hit_points,
        family: rec::family(unit),
        category: rec::category(unit),
        resource_type: rec::resource_type(unit),
        resource_amount,
    }
}

fn pick_find_unit(_: *mut c_void, unit: *mut c_void) -> EeGfxPickFindUnit {
    let unit = unit as P;
    let tile_x = crate::gamecpp::records::with_unit(unit, |u| u.rts.mTileX as i32);
    EeGfxPickFindUnit { facts: facts(unit), tile_x }
}

fn pick_ask(_: *mut c_void, unit: *mut c_void, question: u32) -> bool {
    let unit = unit as P;
    if question == 0 {
        let cls = crate::gamecpp::records::unit_class(unit);
        return crate::gamecpp::gameops_direct::uc_is_land_building(cls, &[], &[]) != 0;
    }
    let current = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as P;
    super::map::player_is_ally(current, crate::gamecpp::gameops_direct::un_player(unit, &[], &[]) as P)
}

fn pick_group_nonempty(_: *mut c_void) -> bool {
    let player = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
    // SAFETY: the current player's objects
    let group = super::pobj(player).mSelectedGroup;
    crate::gamecpp::sim_calls::group_len(group.raw()) != 0
}

fn pick_pixel_size(picker: *mut c_void, index: u32) -> f32 {
    let k = picker_mut(picker as P);
    let rast_p = super::globals::get!(gRasterizer) as usize;
    let entry = entry_at(k as *const _ as P, index as usize);
    if let Some(volumes) = &entry.volumes {
        return ee_render::ge::rastobj::volumes_pixel_size(
            &entry.location,
            entry.scale,
            volumes,
            &k.viewport,
            k.orthographic,
        );
    }
    let placed = PlacedModel {
        location: entry.location,
        model: entry.model as *mut c_void,
        scale: entry.scale,
        frame: entry.frame,
    };
    // SAFETY: live rasterizer and placed model
    let mut out = 0.0;
    exec_pick(PickCmd::PlacedPixelSize(
        rast_p,
        core::ptr::from_ref(&placed).cast(),
        &k.viewport,
        k.orthographic,
        &mut out,
    ));
    out
}

fn pick_carrier(_: *mut c_void, unit: *mut c_void) -> *mut c_void {
    crate::gamecpp::records::with_units(|units| crate::gamecpp::records::outer_part_in(units, unit as P)) as *mut c_void
}

fn pick_box_unit(_: *mut c_void, unit: *mut c_void) -> EeGfxPickBoxUnit {
    let unit = unit as P;
    let (complex, cls, alive, player, outer_id, outer_cls) = crate::sim_world::with_world(|w| {
        let units = w.units();
        let uid = crate::gamecpp::records::unit_id_in(units, unit as u64).expect("live picked unit");
        let u = units.get(uid).expect("live picked unit");
        let (_, oid) = crate::gamecpp::records::outer_part_with_id_in(units, uid, unit);
        let ou = units.get(oid).expect("live outer unit");
        let player_ptr = u
            .rts
            .mPlayer
            .and_then(|pid| w.player(pid))
            .map_or(std::ptr::null(), |p| std::ptr::with_exposed_provenance::<c_void>(p.as_handle() as usize));
        (
            u.unit.mComplexUnit.is_some(),
            u.unit.mUnitClass.and_then(|c| w.class(c)).map_or(0, |c| c.as_handle() as P),
            u.unit.mHitPoints > 0,
            player_ptr,
            ou.rts.mUnitID,
            ou.unit.mUnitClass.and_then(|c| w.class(c)).map_or(0, |c| c.as_handle() as P),
        )
    });
    EeGfxPickBoxUnit {
        complex,
        pickable: crate::gamecpp::sim_calls::class_ask(ee_sim::units::cls_dispatch::EE_UNITS_BODY_IS_PICKABLE, cls)
            != 0,
        alive,
        category: rec::category(unit),
        unit_type: rec::unit_type(unit),
        player,
        outer_id,
        outer_land_building: crate::gamecpp::gameops_direct::uc_is_land_building(outer_cls, &[], &[]) != 0,
    }
}

/// The walks' host for a picker.
fn host(picker: P) -> EeGfxPickHost {
    EeGfxPickHost {
        context: picker as *mut c_void,
        unit: pick_unit,
        find_unit: pick_find_unit,
        ask: pick_ask,
        group_nonempty: pick_group_nonempty,
        pixel_size: pick_pixel_size,
        carrier: pick_carrier,
        box_unit: pick_box_unit,
        push: pick_push_vec,
    }
}

/// The picker's entries in place (as ee_gfx's records) and their count.
fn entries(picker: P) -> (*mut EeGfxPickEntry, u32) {
    let k = picker_mut(picker);
    (k.entries, k.count)
}

/// EEUnitPicker::FindUnit: PickUnit's search (the picker's lock held), over the frame's view (ee_gfx pick_walk.rs).
fn find_unit(picker: P, point: *const Ge2DPoint, prefer_resources: i32) -> P {
    let host = host(picker);
    let k = picker_mut(picker);
    let view = EeGfxPickView {
        viewport: k.viewport,
        orthographic: k.orthographic,
        show_hidden: k.show_hidden != 0,
        free_camera: super::globals::get!(gFreeCamera),
        window_width: *super::records::at_head_mut::<u32>(super::global_objects::gGameWindowWidth.0 as P, 0),
    };
    let (e, n) = entries(picker);
    // SAFETY: the picker's entries under its lock, the caller's point
    exec_pick(PickCmd::FindUnit(&host, e, n, &view, point, prefer_resources != 0))
}

fn pick_push_vec(_: *mut c_void, out: *mut c_void, id: u32) {
    super::records::at_head_mut::<Vec<u32>>(out as P, 0).push(id);
}

/// The game's unit picker (was EEGraphics.cpp's `EEUnitPicker gUnitPicker(0x600)`).
pub fn unit_picker() -> P {
    static PICKER: std::sync::OnceLock<P> = std::sync::OnceLock::new();
    *PICKER.get_or_init(|| {
        let mut vp = GeViewport::default();
        ee_ge_viewport_default(&mut vp);
        let empty = EeGfxPickEntry {
            location: GeTransformation::IDENTITY,
            model: std::ptr::null(),
            volumes: None,
            collision_model: CollisionModelId::NULL,
            scale: 1.0,
            frame: 0,
            unit_id: 0,
        };
        let entries = vec![empty; 0x600].into_boxed_slice();
        let boxed = Box::new(PickerFields {
            viewport: vp,
            lock: ee_ts_section_new(),
            entries: Box::into_raw(entries) as *mut EeGfxPickEntry,
            capacity: 0x600,
            count: 0,
            show_hidden: 0,
            orthographic: false,
        });
        Box::into_raw(boxed) as P
    })
}

/// EEUnitPicker::PickBox (PickUnits and PickUnitsInRectangle): under the lock, the ids of the units inside a screen
/// rectangle's frustum (`all`: every pickable unit, else `player`'s of a type).
///
/// # Safety
/// `rectangle` is a readable `GERectangle`, `player` a live player or null.
pub unsafe fn pick_ids(picker: P, rectangle: *const c_void, all: bool, player: *mut c_void, kind: i32) -> Vec<u32> {
    let mut ids: Vec<u32> = Vec::new();
    let mut planes = [Ge3DPlane::default(); 6];
    let host = host(picker);
    picker_lock(picker, true);
    let (e, n) = entries(picker);
    if n > 0 {
        ee_ge_viewport_frustum_planes(
            &picker_mut(picker).viewport,
            &*(rectangle as *const GeRectangle),
            super::orthographic(),
            &mut planes,
        );
    }
    let p = if n > 0 { planes.as_ptr() } else { std::ptr::null() };
    let out = std::ptr::addr_of_mut!(ids) as *mut c_void;
    ee_gfx_pick_box(&host, e, n, p, all, player, kind as u32, out);
    picker_lock(picker, false);
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_fog_is_full_visibility() {
        assert_eq!(fog_factor(Ge3DPoint::new(1.0, 2.0, 3.0), 0), 1.0);
        assert_eq!(fog_factor(Ge3DPoint::new(1.0, 2.0, 3.0), 2), 1.0);
    }
}
