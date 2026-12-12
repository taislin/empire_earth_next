//! The units' render object's frame (EEROUnits.cpp's `UnitsFrame`: the graphics + LLE cluster's third round): the
//! fill's render lists read in place (the view rfil.rs reads, `EeGfxRfilFrame`) as the records and indices
//! ro_units.rs draws: each render unit with its graphic objects' models, textures and flags and its class's, each
//! placed map object, the lists by pool index, the ghost records.

#![allow(clippy::unnecessary_cast)] // c_ulong and c_long are u64 and i64 on LP64

use std::ffi::c_void;

use ee_base::math::types::Ge3DPoint;
use ee_data::tables::EeDataGraphicObjectFields;

use crate::gfx::effect_reads::{layout, Gobj};
use crate::gfx::effects::EeGfxColor;
use crate::gfx::fill::EeGfxFillObject;
use crate::gfx::raster::{EeGfxModel, EeGfxObject, EeGfxRaster, EeGfxTexture};
use crate::gfx::rfil::{slice, EeGfxListGhost, EeGfxListUnit, EeGfxRfilFrame, EeGfxRfilPair, EeGfxRfilPairs};
use crate::gfx::ro_units::{
    draw_labels, render_scene, EeGfxGhostRecord, EeGfxRenderObject, EeGfxRenderUnit, EeGfxUnitsScene,
};
use ee_sim::geom::model_handle::ModelHandle;

/// `kUnitTypeWaypoint`.
const UNIT_TYPE_WAYPOINT: u64 = 0x104;

fn rd<T: Copy>(base: usize, off: usize) -> T {
    // SAFETY: a live object's member (the frame's contract)
    unsafe { std::ptr::read_unaligned((base + off) as *const T) }
}

fn object_fields(object: usize) -> EeDataGraphicObjectFields {
    rd(object, layout().gobj_fields as usize)
}

/// A graphic object's model member's element `i` (`mModels[i]`, `mModel`).
fn object_model(object: usize, off: u64, i: usize) -> Option<ModelHandle> {
    rd(object, off as usize + i * std::mem::size_of::<Option<ModelHandle>>())
}

fn color(c: [f32; 3]) -> EeGfxColor {
    EeGfxColor { red: c[0], green: c[1], blue: c[2] }
}

/// One render unit as its passes read it (`UnitRecord`), strictly from the Pass 0 frame copy without touching `World`.
fn unit_record(unit: &EeGfxListUnit) -> EeGfxRenderUnit<'_> {
    let u = unit.head;
    let g = layout();
    let object = u.source as usize;
    let animation = u.animation as usize;
    let model = object_model(object, g.gobj_models, animation);
    let fields = object_fields(object);
    let center = if model.is_some() { crate::gfx::effect_reads::model_center(model) } else { Ge3DPoint::default() };
    let mut r = EeGfxRenderUnit {
        transformation: u.transformation,
        player_color: color(u.player_color),
        tint_color: color(u.tint_color),
        object: object as EeGfxObject,
        model: EeGfxModel::loaded(model),
        texture: EeGfxTexture::loaded(Gobj(object).texture(animation)),
        center,
        bar: rd(object, g.gobj_bar as usize),
        drawn: fields.mIsDrawn,
        alpha_ref: fields.mAlphaReference,
        object_opacity: fields.mOpacity,
        object2: std::ptr::null_mut(),
        model2: EeGfxModel::NULL,
        texture2: EeGfxTexture::NONE,
        drawn2: false,
        health_bars: &unit.health_bars,
        turret_angles: &unit.turret_angles,
        turret_models: &unit.turret_models,
        orbital_angles: &unit.orbital_angles,
        orbital_models: &unit.orbital_models,
        wheel_angles: &unit.wheel_angles,
        wheel_models: &unit.wheel_models,
        name: unit.name_bytes(),
        scale: u.scale,
        selection_size: u.selection_size,
        opacity: u.opacity,
        health: u.health,
        fraction: u.fraction,
        sub_model_offset_scale: u.sub_model_offset_scale,
        fog_scale: u.fog_scale,
        inner_collision_sphere: unit.inner_collision_sphere,
        category: u.category as i32,
        command_type: u.command_type as i32,
        animation: u.animation as i32,
        current_frame: u.current_frame as u32,
        next_frame: u.next_frame as u32,
        area_effect_strength: u.area_effect_strength as u32,
        air: unit.air,
        waypoint: u.unit_class_index as u64 == UNIT_TYPE_WAYPOINT,
        fogged: u.is_fogged,
        tinted: u.is_tinted,
        has_sub_model_offset: u.has_sub_model_offset,
        second_full_opacity: u.second_full_opacity,
    };
    let object2 = u.source2 as usize;
    if object2 != 0 {
        r.object2 = object2 as EeGfxObject;
        r.model2 = EeGfxModel::loaded(object_model(object2, g.gobj_model, 0));
        r.texture2 = EeGfxTexture::loaded(Gobj(object2).shared_texture());
        r.drawn2 = object_fields(object2).mIsDrawn;
    }
    r
}

/// One placed map object as its passes read it (`ObjectRecord`).
fn object_record(s: &EeGfxFillObject) -> EeGfxRenderObject {
    let g = layout();
    let object = s.object as usize;
    let index = s.model_index as usize;
    let fields = object_fields(object);
    EeGfxRenderObject {
        location: Ge3DPoint { x: s.location[0], y: s.location[1], z: s.location[2] },
        model: EeGfxModel::loaded(object_model(object, g.gobj_models, index)),
        texture: EeGfxTexture::loaded(Gobj(object).texture(index)),
        bar: rd(object, g.gobj_bar as usize),
        alpha_ref: fields.mAlphaReference,
        object_opacity: fields.mOpacity,
        model_scale: s.model_scale,
        selection_size: s.selection_size,
        health: s.health,
        opacity: s.opacity,
        fraction: s.fraction,
        current_frame: s.current_frame as u32,
        next_frame: s.next_frame as u32,
        fogged: s.is_fogged,
    }
}

fn index(entry: usize, pool: usize, stride: usize) -> u32 {
    (entry.wrapping_sub(pool) / stride) as u32
}

fn map_indices(map: EeGfxRfilPairs, pool: usize, stride: usize) -> Vec<u32> {
    if map.data.is_null() {
        return Vec::new();
    }
    // SAFETY: the frame's flattened map
    unsafe { std::slice::from_raw_parts(map.data, map.count) }
        .iter()
        .map(|p: &EeGfxRfilPair| index(p.value as usize, pool, stride))
        .collect()
}

fn pointer_indices(span: crate::gfx::rfil::EeGfxRfilSpan, pool: usize, stride: usize) -> Vec<u32> {
    if span.data.is_null() {
        return Vec::new();
    }
    // SAFETY: the frame's vector of pointers
    unsafe { std::slice::from_raw_parts(span.data as *const usize, span.count) }
        .iter()
        .map(|&p| index(p, pool, stride))
        .collect()
}

fn pool_or_none(entry: *const c_void, pool: usize, stride: usize) -> i32 {
    if entry.is_null() {
        -1
    } else {
        index(entry as usize, pool, stride) as i32
    }
}

/// The frame's records and lists, then `scene` (its settings: the viewport, flags, window) with them, drawn
/// (`labels`: the labels' pass, else the scene's).
///
/// # Safety
/// The frame's pointers are live (the fill's lists, under the world's read lock); `scene`'s viewport valid.
pub unsafe fn draw_lists(raster: &EeGfxRaster, f: &EeGfxRfilFrame, s: EeGfxUnitsScene<'_>, labels: bool) {
    let (units_pool, unit_stride) = (f.units as usize, std::mem::size_of::<EeGfxListUnit>());
    let (shadows_pool, shadow_stride) = (f.shadows as usize, std::mem::size_of::<EeGfxFillObject>());
    // SAFETY: the caller's contract
    let units_src = unsafe { slice(f.units, f.units_used) };
    // SAFETY: the caller's contract
    let ghosts_src = unsafe { slice(f.ghosts.data as *const EeGfxListGhost, f.ghosts.count) };
    let units: Vec<EeGfxRenderUnit<'_>> = units_src.iter().map(unit_record).collect();
    let ghosts: Vec<EeGfxGhostRecord<'_>> = ghosts_src
        .iter()
        .map(|record| {
            let u = record.unit.head;
            EeGfxGhostRecord {
                unit: unit_record(&record.unit),
                heights: record.heights,
                cells: record.cells,
                tile_x: record.tile_x as i32,
                tile_y: record.tile_y as i32,
                grid_size: u.grid_size as i32,
                can_place: u.can_place,
                land_building: record.land_building,
            }
        })
        .collect();
    let objects: Vec<EeGfxRenderObject> =
        (0..f.shadows_used).map(|i| object_record(&rd::<EeGfxFillObject>(shadows_pool, i * shadow_stride))).collect();
    let lists = [
        map_indices(f.maps[0], units_pool, unit_stride),
        map_indices(f.maps[1], units_pool, unit_stride),
        pointer_indices(f.selected_units, units_pool, unit_stride),
        map_indices(f.maps[3], shadows_pool, shadow_stride),
        map_indices(f.maps[4], shadows_pool, shadow_stride),
        pointer_indices(f.selected_objects, shadows_pool, shadow_stride),
    ];
    let debug_text: &[u8] = if f.label_name.is_null() {
        &[]
    } else {
        // SAFETY: `f.label_name` is a NUL-terminated string for the frame
        unsafe { std::ffi::CStr::from_ptr(f.label_name).to_bytes() }
    };
    let s = EeGfxUnitsScene {
        units: &units,
        objects: &objects,
        units0: &lists[0],
        units1: &lists[1],
        selected_units: &lists[2],
        objects0: &lists[3],
        objects1: &lists[4],
        selected_objects: &lists[5],
        selected_unit: pool_or_none(f.selected_unit, units_pool, unit_stride),
        selected_object: pool_or_none(f.selected_object, shadows_pool, shadow_stride),
        ghosts: &ghosts,
        debug_unit: pool_or_none(f.label_unit, units_pool, unit_stride),
        debug_text,
        ..s
    };
    if labels {
        raster.drawn(false, |l| draw_labels(l, &s));
    } else {
        render_scene(&s, |draws, f| raster.drawn(draws, f));
    }
}
