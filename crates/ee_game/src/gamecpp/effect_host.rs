//! The effects' world host's C++ answers in Rust (game core lane, round 9; was EEEffectHost.cpp's `Ask`,
//! `EEGoalOps`, `EEStormHostOps`, `EEDamagedTick`, the world tables' multi-statement entries, the capture's records,
//! the volcano's build, the quad batches' arrays and the battlefield decals' entry points). Each C++ call or member is
//! a case of EEEffectHost.cpp's `EECore9OpB` ([`super::EeGameCpp`]'s lane B section); the C++ tables name these
//! functions (`ee_gamecpp_fx_*`).
//!
//! The effects run in EE-SIM (the oracle, the `effects` and `calamity` captures); the volcano's image and model, the
//! quad batches and the goal markers' drawing only in a game with a window.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use crate::gamecpp::pobj;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use ee_audio::sound::managerobj::ee_sound_manager_node_set_parameters;
use ee_base::math::types::{Ge3DPoint, GeTransformation, GeVector};
use ee_base::math::um;
use ee_render::dx7::api::SurfaceDescription;
use ee_render::geval::vertarr::{
    ee_ge_pa_destroy, ee_ge_pa_indices, ee_ge_pa_new, ee_ge_pa_set_indices, ee_ge_va_destroy, ee_ge_va_new,
    ee_ge_va_set_vertex, ee_ge_va_type, ee_ge_va_vertices, EeGePolygonArray, EeGeVertexArray,
};
use ee_render::gfx::effect_confirm::EeGfxConfirmGoal;
use ee_render::gfx::effect_glow::EeGfxGlowArea;
use ee_render::gfx::effect_obj::{
    ee_gfx_effect_part_object, ee_gfx_effect_set_transformation, ee_gfx_effects_decal_impact,
    ee_gfx_effects_decal_track, EeGfxEffectAsk, EeGfxEffectHead, EffectPtr,
};
use ee_render::gfx::effect_placement::{EE_GFX_TRACK_GIRAFFE, EE_GFX_TRACK_HORSE};
use ee_render::gfx::effect_sprite::EeGfx2DPoint;
use ee_render::gfx::effect_state::EeGfxDamagedTick;
use ee_render::gfx::effect_weather::{EE_GFX_RAIN_FADE_SHARE, EE_GFX_RAIN_FADE_TIME};
use ee_render::gfx::effects::{EeGfxColor, EeGfxEffectQuad};
use ee_render::gfx::ffi_manager::EeGfxCaptureOp;
use ee_render::gfx::ffi_mesh::{ee_gfx_volcano_build, ee_gfx_volcano_image, EeGfxFarmTerrain, EeGfxVolcanoTerrain};
use ee_render::gfx::goal_markers::{EeGfxGoalPlayer, EeGfxGoalStep, EeGfxGoalUnit};
use ee_render::gfx::mesh::{EeGfxMeshTriangle, EeGfxMeshVertex};
use ee_sim::app::capture::{
    commit as ee_app_capture_commit, ee_app_capture_active, ee_app_capture_exclusive, ee_app_capture_keeps,
    ee_app_capture_only,
};
use ee_sim::units::uu_adapt::ee_units_uu_next_tile;
use ee_sim::units::uu_ffi::{ee_units_uu_can_stand_on, ee_units_uu_tile_direction};
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;

use super::{cptr, h, hd, hf, hp, pa, position, ptr, set_position, O, P};

// ---- the constants the C++ cases name (static_assert'd in EEEffectHost.cpp)

/// `kTerrainDeepWater`, `kTerrainShallowWater`.
const FX_TERRAIN_DEEP_WATER: i64 = 1;
const FX_TERRAIN_SHALLOW_WATER: i64 = 10;
/// `kUnitCategoryGate`.
const FX_CATEGORY_GATE: u32 = 0x19;
/// `kUnitTypeWallSpace`, `kUnitTypeGateSpace`, `kUnitTypeTownCenter`, `kUnitTypeCapitol`, `kUnitTypeResGiraffe`,
/// `kUnitTypeResHorse`.
const FX_TYPE_WALL_SPACE: u32 = 0x2fe;
const FX_TYPE_GATE_SPACE: u32 = 0x2ff;
const FX_TYPE_TOWN_CENTER: u32 = 0x23;
const FX_TYPE_CAPITOL: u32 = 0x29;
const FX_TYPE_GIRAFFE: u32 = 0x124;
const FX_TYPE_HORSE: u32 = 0x175;
/// `kGoalLocation`, `kGoalAttackUnit`, `kGoalUnloadTransport`, `kGoalLoadGarrison`.
const FX_GOAL_LOCATION: i64 = 1;
const FX_GOAL_ATTACK_UNIT: i64 = 2;
const FX_GOAL_UNLOAD_TRANSPORT: i64 = 8;
const FX_GOAL_LOAD_GARRISON: i64 = 12;
/// `kTechEpochAtomicWW2`.
const FX_EPOCH_ATOMIC_WW2: i64 = 10;
/// `kPixelFormatA8R8G8B8`, `kSurfaceSystemMemory`.
const FX_PIXEL_FORMAT_A8R8G8B8: u32 = 0;
const FX_SURFACE_SYSTEM_MEMORY: u32 = 4;

// ---- reads

/// The effect of an answer's context (the call's `EeGfxEffectAsk`).
fn eff(ask: *mut c_void) -> EffectPtr {
    super::records::at_head_mut::<EeGfxEffectAsk>(ask as P, 0).effect
}

/// The effect's head, read or written in place (no C++ call while it is held).
fn head<'a>(e: EffectPtr) -> &'a mut EeGfxEffectHead {
    super::records::at_head_mut(e as P, 0)
}

/// The effect's record (`(*head(e).record)`).
fn rec<'a>(e: EffectPtr) -> &'a mut ee_render::gfx::effect_state::EeGfxEffectRecord {
    super::records::at_head_mut(head(e).record as P, 0)
}

use crate::gamecpp::records::{outer_part_with_id_in, unit_id_in, with_unit, with_unit_mut, with_units};

fn unit_complex(u: P) -> P {
    crate::gamecpp::records::complex_of(u)
}

fn unit_class(u: P) -> P {
    crate::gamecpp::records::unit_class(u)
}

fn class_fields<'a>(uc: P) -> &'a EeUnitsUnitClassFields {
    crate::gamecpp::records::uc(uc)
}

fn player_id(pl: P) -> u32 {
    // SAFETY: a live player's record
    crate::gamecpp::records::pl_rts_mut(pl).mPlayerID
}

/// `GetPosition` of a unit.
fn unit_position(u: P) -> Ge3DPoint {
    let mut at = Ge3DPoint::default();
    crate::gamecpp::gameops_direct::un_position(u, &[ptr(&mut at)], &[]);
    at
}

/// A complex unit's physical model's location.
fn cx_location(cx: P) -> GeTransformation {
    let mut t = GeTransformation::IDENTITY;
    crate::gamecpp::gameops_direct::cx_location(cx, &[ptr(&mut t)], &[]);
    t
}

/// `gWorld.mMap->GetTile(UMFloor(x), UMFloor(y))`.
fn tile_under(x: f32, y: f32) -> P {
    crate::gamecpp::gameops_direct::map_tile(0, &[um::floor(x) as i64, um::floor(y) as i64], &[]) as usize
}

/// `gWorld.mMap->GetGroundPoint(at, out)`.
fn ground_point(at: &Ge3DPoint) -> Ge3DPoint {
    super::map::world_ground_point(at)
}

/// `PlayAnimationSound(at, object, 0, sound, frame, start)`: a referenced node.
fn play_animation_sound(at: &Ge3DPoint, object: P, sound: u64, frame: u32, start: bool) -> u64 {
    h(O::FxPlayAnimationSound, 0, &[cptr(at), pa(object), sound as i64, frame as i64, start as i64]) as u64
}

/// The effect's sound slot replaced by a node (referenced), then the slot's reference dropped (`EESetEffectSound`,
/// `Ask::KeepSound`: the original's order).
fn set_sound(slot: &mut u64, sound: u64) {
    if sound != *slot {
        if *slot != 0 {
            crate::gamecpp::gameops_direct::node_dereference(*slot as P, &[], &[]);
        }
        *slot = sound;
        if sound != 0 {
            crate::gamecpp::gameops_direct::node_reference(sound as P, &[], &[]);
        }
    }
    if *slot != 0 {
        crate::gamecpp::gameops_direct::node_dereference(*slot as P, &[], &[]);
    }
}

/// The effect's own sound slot (`mSound`) replaced.
fn keep_sound(e: EffectPtr, sound: u64) {
    let mut slot = head(e).sound;
    set_sound(&mut slot, sound);
    head(e).sound = slot;
}

/// A rain sound's volume, pan and pitch from the camera's distance to the storm (range 5 times its radius), scaled by
/// `volume` and by 0.4 in the first 6.5 s (`EESetRainSoundLevel`, EEE3DRain::SetSoundLevel 0xf80e8).
fn rain_sound_level(e: EffectPtr, sound: u64, volume: f32) {
    if sound == 0 {
        return;
    }
    let r = rec(e);
    let (at, radius) = (position(&r.transformation), r.bounding_radius);
    let mut out = [0f32; 3];
    let [o0, o1, o2] = &mut out;
    hf(O::FxComputeSound, 0, &[cptr(&at), ptr(o0), ptr(o1), ptr(o2)], &[1.0, radius * 5.0]);
    let (mut v, pan, pitch) = (out[0], out[1], out[2]);
    v *= volume;
    if rec(e).storm.elapsed < EE_GFX_RAIN_FADE_TIME {
        v = EE_GFX_RAIN_FADE_SHARE * v;
    }
    let sm = super::globals::get!(gSoundManager) as usize;
    ee_sound_manager_node_set_parameters(sm, sound as usize, v, pan, pitch);
}

// ---- the weather storms' map (EeGfxStormHost)

/// The tile is deep or shallow water (false off the map).
pub fn ee_gamecpp_fx_storm_is_water(_: *mut c_void, x: i32, y: i32) -> bool {
    let t = crate::gamecpp::gameops_direct::map_tile(0, &[x as i64, y as i64], &[]) as usize;
    if t == 0 {
        return false;
    }
    let kind = h(O::FxTileTerrainType, t, &[]);
    kind == FX_TERRAIN_DEEP_WATER || kind == FX_TERRAIN_SHALLOW_WATER
}

/// `EEGetNextTile(from, EEGetTileDirection(from, to), 1)` into `out`.
pub fn ee_gamecpp_fx_storm_step_toward(_: *mut c_void, fx: i32, fy: i32, tx: i32, ty: i32, out: *mut i32) {
    let direction = ee_units_uu_tile_direction(fx, fy, tx, ty);
    let tile = ee_units_uu_next_tile(fx, fy, direction, 1);
    // SAFETY: out holds two int32_t
    unsafe {
        *out = tile[0];
        *out.add(1) = tile[1];
    }
}

/// The land ripple where a drop hit the water.
pub fn ee_gamecpp_fx_storm_ripple(_: *mut c_void, x: f32, y: f32) {
    let splash = Ge3DPoint::new(x, y, 0.0);
    let ripple = hp(O::FxLandRipple, 0, &[]);
    h(O::FxWorldPlacedEffect, 0, &[cptr(&splash), pa(ripple)]);
}

// ---- the terrain under a volcano and a farm field (their contexts: the world's map and its mesh)

fn volcano_z(_: *mut c_void, x: u32, y: u32) -> f32 {
    crate::gamecpp::gameops_direct::mesh_get_z_f(0, &[x as i64, y as i64], &[]) as f32
}

fn volcano_color(_: *mut c_void, x: u32, y: u32) -> EeGfxColor {
    let mut c = EeGfxColor::default();
    h(O::FxTerrainColor, 0, &[x as i64, y as i64, ptr(&mut c)]);
    c
}

fn volcano_valid_tile(_: *mut c_void, x: u32, y: u32) -> bool {
    crate::gamecpp::gameops_direct::mesh_valid_tile(0, &[x as i64, y as i64], &[]) != 0
}

/// `gWorld.mMap->GetVertexColor(x, y, corner)`: the mesh's colour at the tile's corner (0 bottom-left, 1
/// bottom-right, 2 top-left, 3 top-right: its vertex one step right for 1 and 3, one step down for 0 and 1).
fn volcano_light(_: *mut c_void, x: i32, y: i32, corner: i32) -> EeGfxColor {
    let vx = (x as i32 + i32::from(corner == 1 || corner == 3)) as u32;
    let vy = (y as i32 + i32::from(corner == 0 || corner == 1)) as u32;
    // SAFETY: the world's map's mesh
    let [red, green, blue] = unsafe { (*super::rast::world_mesh()).vertex_color(super::rast::world_terrain(), vx, vy) };
    EeGfxColor { red, green, blue }
}

fn farm_z(_: *mut c_void, x: u32, y: u32) -> f32 {
    crate::gamecpp::gameops_direct::mesh_get_z_f(0, &[x as i64, y as i64], &[]) as f32
}

fn farm_normal(_: *mut c_void, x: u32, y: u32) -> GeVector {
    let mut n = GeVector::default();
    h(O::FxVertexNormal, 0, &[x as i64, y as i64, ptr(&mut n)]);
    n
}

fn farm_mesh_z(_: *mut c_void, x: f32, y: f32) -> f32 {
    crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[x, y]) as f32
}

// ---- the 3D kinds' answers (EeGfxEffectAnswers3D)

/// The frame's sound at the unit, kept as the effect's (EEE3DDisease::Step and SetSound, 0xec6bd).
pub fn ee_gamecpp_fx_animation_sound(ask: *mut c_void, frame: u32, changed: bool) {
    let e = eff(ask);
    let cx = unit_complex(head(e).unit as P);
    let at = position(&cx_location(cx));
    let (object, sound) = (head(e).graphic_object as P, head(e).sound);
    let node = play_animation_sound(&at, object, sound, frame, changed);
    keep_sound(e, node);
}

/// The energy wall's posts on a gate: its two end parts (EEE3DEnergyWall::Place, 0xed784).
pub fn ee_gamecpp_fx_wall_gate_posts(ask: *mut c_void, first: *mut Ge3DPoint, second: *mut Ge3DPoint) -> bool {
    let cx = unit_complex(head(eff(ask)).unit as P);
    let class = hp(O::FxCxGetClass, cx, &[]);
    if class_fields(class).mCategory != FX_CATEGORY_GATE {
        return false;
    }
    let a = hp(O::FxGatePart, class, &[pa(cx), 0]);
    let b = hp(O::FxGatePart, class, &[pa(cx), 4]);
    let from = unit_position(a);
    let to = unit_position(b);
    // SAFETY: the outputs are the caller's points
    unsafe {
        *first = from;
        *second = to;
    }
    true
}

/// The height of the last living, finished wall piece or gate side part of the wall's owner on a tile (0xee00c).
pub fn ee_gamecpp_fx_wall_piece(ask: *mut c_void, x: i32, y: i32, z: *mut f32) -> bool {
    let cx = unit_complex(head(eff(ask)).unit as P);
    let owner = player_id(crate::gamecpp::gameops_direct::un_player(cx, &[], &[]) as usize);
    let mut found = false;
    let (_, units) = ee_sim::units::uu_ffi::units_on_tile(x, y);
    for &u in &units {
        let other = hp(O::FxDynComplex, u as P, &[]);
        if other == 0
            || player_id(crate::gamecpp::gameops_direct::un_player(other, &[], &[]) as usize) != owner
            || with_unit(other, |unit| unit.unit.mHitPoints) <= 0
            || h(O::FxIsFoundation, other, &[]) != 0
        {
            continue;
        }
        let kind = class_fields(hp(O::FxCxGetClass, other, &[])).mUnitType;
        if kind == FX_TYPE_WALL_SPACE || (kind == FX_TYPE_GATE_SPACE && super::records::gate_is_side_part(other)) {
            let at = unit_position(other);
            // SAFETY: the caller's float
            unsafe { *z = at.z };
            found = true;
        }
    }
    found
}

/// The volcano's model over the record's mesh lists (EEE3DVolcano::BuildModel, 0xfe79d): each tile of its area split
/// 3x3, following the terrain, coloured by terrain and lighting and blended into textures\Volcano.png near the centre,
/// and the cone heights from the image's alpha (ee_gfx volcano.rs); the model made and referenced, placed at its
/// centre, the bounding radius to the cone's top, the texture.
pub fn ee_gamecpp_fx_volcano_build(ask: *mut c_void, points: *mut Ge3DPoint, heights: *mut f32, count: u32) -> i32 {
    let e = eff(ask);
    let record = head(e).record;
    let height_scale = ee_render::gfx::effect_reads::GraphicEffect(head(e).graphic_effect as P).fields().mSize;
    // SAFETY: the effect's record
    let area =
        super::records::at_head_mut::<ee_render::gfx::effect_state::EeGfxEffectRecord>(record as P, 0).volcano.area;
    let sizes = ee_render::gfx::volcano::sizes(area.right - area.left);
    let mut colors = vec![EeGfxColor::default(); sizes.vertices as usize];
    let description = SurfaceDescription {
        mWidth: 19,
        mHeight: 19,
        mIs3DRenderable: false,
        mIsTransparencyEnabled: false,
        mPixelFormat: FX_PIXEL_FORMAT_A8R8G8B8,
        mSurfaceVolatility: 0,
        m14: 0,
        mMipLevelCount: 0,
        mType: FX_SURFACE_SYSTEM_MEMORY,
        mPixelDepth: 32,
        mNoAlpha: false,
    };
    let mut surface: P = 0;
    let mut result = h(O::FxCreateSurface, 0, &[cptr(&description), ptr(&mut surface)]);
    crate::gamecpp::gameops_direct::verify(0, &[(result == 0) as i64, 233], &[]);
    let mut file: P = 0;
    result = h(O::FxFindTexture, 0, &[c"textures\\Volcano.png".as_ptr() as i64, ptr(&mut file)]);
    crate::gamecpp::gameops_direct::verify(0, &[(result == 0) as i64, 238], &[]);
    crate::gamecpp::gameops_direct::verify(0, &[(file != 0) as i64, 239], &[]);
    h(O::FxSurfaceLoadPng, surface, &[pa(file)]);
    crate::gamecpp::gameops_direct::verify(0, &[(result == 0) as i64, 241], &[]);
    if file != 0 {
        h(O::FxFileSpecDelete, file, &[]);
    }
    h(O::FxSurfaceLock, surface, &[]);
    let pixels = hp(O::FxSurfaceMemory, surface, &[]) as *const u32;
    let row = (h(O::FxSurfaceBytesPerRow, surface, &[]) as i32 / 4) as usize;
    let img_side = ee_render::gfx::volcano::EE_GFX_VOLCANO_IMAGE_SIDE;
    // SAFETY: the locked image (19 rows) and the arrays of their counts
    let (image_slice, heights_slice, points_slice) = unsafe {
        let image = if pixels.is_null() || row < img_side {
            &[][..]
        } else {
            std::slice::from_raw_parts(pixels, row * (img_side - 1) + img_side)
        };
        let hs = if count == 0 || heights.is_null() {
            &mut [][..]
        } else {
            std::slice::from_raw_parts_mut(heights, count as usize)
        };
        let ps = if count == 0 || points.is_null() {
            &mut [][..]
        } else {
            std::slice::from_raw_parts_mut(points, count as usize)
        };
        (image, hs, ps)
    };
    ee_gfx_volcano_image(height_scale, sizes.side, image_slice, row, &mut colors, heights_slice);
    h(O::FxSurfaceUnlock, surface, &[]);
    h(O::FxSurfaceDereference, surface, &[]);
    let model = hp(O::FxCreateVolcanoModel, 0, &[sizes.polygons as i64, sizes.vertices as i64]);
    head(e).volcano_model = model as u64;
    h(O::FxModelReference, model, &[]);
    h(O::FxMaterialPolygonStart, model, &[]);
    h(O::FxMaterialPolygonLength, model, &[sizes.polygons as i64]);
    h(O::FxMaterialVertexStart, model, &[]);
    h(O::FxMaterialVertexLength, model, &[sizes.vertices as i64]);
    let terrain = EeGfxVolcanoTerrain {
        context: std::ptr::null_mut(),
        z: volcano_z,
        color: volcano_color,
        valid_tile: volcano_valid_tile,
        light: volcano_light,
    };
    let mut vertices = vec![EeGfxMeshVertex::default(); sizes.vertices as u32 as usize];
    let mut triangles = vec![EeGfxMeshTriangle::default(); sizes.polygons as u32 as usize];
    let built =
        ee_gfx_volcano_build(&area, &colors, terrain, points_slice, heights_slice, &mut vertices, &mut triangles);
    let vp = if vertices.is_empty() { std::ptr::null_mut() } else { vertices.as_mut_ptr() };
    let tp = if triangles.is_empty() { std::ptr::null_mut() } else { triangles.as_mut_ptr() };
    h(O::FxStoreMesh, model, &[vp as i64, vertices.len() as i64, tp as i64, triangles.len() as i64]);
    // SAFETY: the effect's record (no C++ call between)
    super::records::at_head_mut::<ee_render::gfx::effect_state::EeGfxEffectRecord>(record as P, 0)
        .volcano
        .area
        .center
        .z = built.center_z;
    let maximum = built.maximum;
    h(O::FxModelComputeNormals, model, &[]);
    h(O::FxModelComputeBounds, model, &[]);
    let mut transformation = GeTransformation::IDENTITY;
    h(O::FxModelSetPostTransform, model, &[cptr(&transformation)]);
    h(O::FxModelPrepare, model, &[]);
    let mut center = Ge3DPoint::default();
    h(O::FxModelCenter, model, &[ptr(&mut center)]);
    set_position(&mut transformation, center.x, center.y, center.z);
    ee_gfx_effect_set_transformation(e, transformation);
    let top = Ge3DPoint::new(center.x, center.y, height_scale + maximum);
    let mut radius = center.distance_to(top);
    let bound = crate::gamecpp::gameops_direct::ge_model_radius_f(model, &[0], &[]) as f32;
    if radius <= bound {
        radius = bound;
    }
    // SAFETY: the effect's record
    super::records::at_head_mut::<ee_render::gfx::effect_state::EeGfxEffectRecord>(record as P, 0).bounding_radius =
        radius;
    if result == 0 {
        h(O::FxModelSetTexture, model, &[head(e).graphic_object as i64]);
    }
    result as i32
}

/// The terrain under a farm field (the world's mesh).
pub fn ee_gamecpp_fx_farm_terrain(_: *mut c_void) -> EeGfxFarmTerrain {
    EeGfxFarmTerrain { context: std::ptr::null_mut(), z: farm_z, normal: farm_normal, mesh_z: farm_mesh_z }
}

/// The farm's drop site: the first drop site's tile.
pub fn ee_gamecpp_fx_farm_drop_site(ask: *mut c_void, x: *mut i32, y: *mut i32) -> bool {
    let cx = unit_complex(head(eff(ask)).unit as P);
    let (found, units) = ee_sim::units::uu_ffi::farm_drop_sites(cx as u64);
    if !found {
        return false;
    }
    let first = unit_complex(units[0] as P);
    let (tx, ty) = (h(O::FxCxTileX, first, &[]), h(O::FxCxTileY, first, &[]));
    // SAFETY: the caller's ints
    unsafe {
        *x = tx as i32;
        *y = ty as i32;
    }
    true
}

/// The current player's doppelganger of the farm: 1 built, 0 not, -1 none (or the free camera, or a player who sees
/// everything).
pub fn ee_gamecpp_fx_farm_doppelganger(ask: *mut c_void) -> i32 {
    let unit = head(eff(ask)).unit as P;
    let current = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    let mut d: P = 0;
    let tile = hp(O::FxUnitTile, unit, &[]);
    if tile != 0 {
        d = hp(O::FxDoppelgangerGet, tile, &[pa(unit), player_id(current) as i64]);
    }
    // SAFETY: the current player's record
    let sees_all = crate::gamecpp::records::pl_rts_mut(current).mSeesAll;
    if d != 0 && !super::globals::get!(gFreeCamera) && !sees_all {
        return if crate::gamecpp::records::dop::is_built(d as P) { 1 } else { 0 };
    }
    -1
}

/// The farm's draw opacity (Fn23CEE2).
pub fn ee_gamecpp_fx_farm_opacity(ask: *mut c_void, opacity: f32) -> f32 {
    let mut o = opacity;
    let cx = unit_complex(head(eff(ask)).unit as P);
    crate::gamecpp::sim_calls::ck_translucent(cx, ptr(&mut o) as u64, false);
    o
}

/// The earthquake's ground under a point (EEE3DEarthquake, 0xec6e4..0xed606).
pub fn ee_gamecpp_fx_ground_point(_: *mut c_void, point: *const Ge3DPoint) -> Ge3DPoint {
    // SAFETY: the caller's point
    let g = unsafe { *point };
    super::map::world_ground_point(&g)
}

/// The rain's sounds (EEE3DRain::StartSounds, 0xf8195): the loop at the start or after a load, the thunder `rumble`
/// (1 or 2), both levels.
pub fn ee_gamecpp_fx_rain_sounds(ask: *mut c_void, start: bool, rumble: i32) {
    let e = eff(ask);
    // SAFETY: the effect's record
    let ids = rec(e).storm.sounds;
    if start {
        let sound = crate::gamecpp::gameops_direct::sound_object_get(0, &[ids[0] as i64], &[]) as usize;
        if sound != 0 {
            let node = h(O::FxPlayNodeNamed, sound, &[c"3DRain".as_ptr() as i64]) as u64;
            let mut slot = head(e).sound;
            set_sound(&mut slot, node);
            head(e).sound = slot;
        }
    }
    if rumble != 0 {
        let sound = crate::gamecpp::gameops_direct::sound_object_get(0, &[ids[rumble as usize] as i64], &[]) as usize;
        if sound != 0 {
            let node = h(O::FxPlayNodeNamed, sound, &[c"3D Rain Rumble".as_ptr() as i64]) as u64;
            let mut slot = head(e).rumble;
            set_sound(&mut slot, node);
            head(e).rumble = slot;
        }
    }
    rain_sound_level(e, head(e).sound, 0.5);
    rain_sound_level(e, head(e).rumble, 1.0);
}

/// The emitter's animation sound at its place (its graphic effect's object, if any).
pub fn ee_gamecpp_fx_emitter_sound(ask: *mut c_void, location: *const Ge3DPoint, first: bool) {
    let e = eff(ask);
    let object = hp(O::FxGeffObject, head(e).graphic_effect as P, &[]);
    if object != 0 {
        // SAFETY: the caller's point
        let at = unsafe { *location };
        let node = play_animation_sound(&at, object, head(e).sound, 0, first);
        keep_sound(e, node);
    }
}

// ---- the 2D kinds' answers (EeGfxEffectAnswers2D)

/// The goal a state-0 confirmation shows: the last goal of the unit's goal queue as a location goal (on the tile at
/// the effect: blocked when the unit cannot stand there and its player sees it; forced; a move), else whether its
/// active goal unloads a transport (EEE3DCommandConfirmation::SetUp).
pub fn ee_gamecpp_fx_confirm_goal(ask: *mut c_void, queue: u32, tx: i32, ty: i32) -> EeGfxConfirmGoal {
    let unit = head(eff(ask)).unit as P;
    if unit == 0 {
        return EeGfxConfirmGoal::NoUnit;
    }
    let cx = unit_complex(unit);
    if cx == 0 {
        return EeGfxConfirmGoal::NoUnit;
    }
    let goals = h(O::FxQueueGoalCount, cx, &[queue as i64]);
    let goal = if goals == 0 {
        0
    } else {
        hp(O::FxLocationGoalCast, hp(O::FxQueueGoalAt, cx, &[queue as i64, goals - 1]), &[])
    };
    if goal != 0 {
        let tile = crate::gamecpp::gameops_direct::map_tile(0, &[tx as i64, ty as i64], &[]) as usize;
        if ee_units_uu_can_stand_on(tx, ty, cx as u64) == 0
            && tile != 0
            && h(O::FxTileVisibleTo, tile, &[pa(crate::gamecpp::gameops_direct::un_player(unit, &[], &[]) as usize)])
                != 0
        {
            return EeGfxConfirmGoal::Blocked;
        }
        return if h(O::FxGoalForcedMove, goal, &[]) != 0 { EeGfxConfirmGoal::Forced } else { EeGfxConfirmGoal::Move };
    }
    let active = with_unit(cx, |unit| unit.complex.mActiveGoal.map_or(0, ee_sim::ids::GoalId::to_raw) as usize);
    if active != 0 && (ee_sim::units::goal_obj::goal_kind_at(active) as i64) == FX_GOAL_UNLOAD_TRANSPORT {
        EeGfxConfirmGoal::Unloading
    } else {
        EeGfxConfirmGoal::Other
    }
}

/// The kept object's (`part0`: the first part's) animation sound for the frame at the location, kept as the effect's
/// (EEE2DImpact::Step and SetSound, 0xe166b / 0xe17ed).
pub fn ee_gamecpp_fx_part_sound(ask: *mut c_void, at: Ge3DPoint, frame: u32, changed: bool, part0: bool) {
    let e = eff(ask);
    let object = if part0 { ee_gfx_effect_part_object(e, 0) as P } else { head(e).graphic_object as P };
    let node = play_animation_sound(&at, object, head(e).sound, frame, changed);
    keep_sound(e, node);
}

/// The unit's area effects count set (`FnE123D` at 0).
pub fn ee_gamecpp_fx_set_area_effects(ask: *mut c_void, count: i32) {
    let cx = unit_complex(head(eff(ask)).unit as P);
    with_unit_mut(cx, |unit| unit.complex.mNumAreaEffects = count as u32);
}

/// The unit's type is in its player's active group; a town centre or capitol also with 0x23 or 0x29 there.
pub fn ee_gamecpp_fx_icons_selected(ask: *mut c_void) -> bool {
    let cx = unit_complex(head(eff(ask)).unit as P);
    let kind = class_fields(unit_class(cx)).mUnitType;
    let group = pobj(crate::gamecpp::gameops_direct::un_player(cx, &[], &[]) as usize).mActiveGroup.raw();
    let has = |kind: i64| {
        // SAFETY: a live group
        ee_sim::units::group_host::ee_units_group_get(group as *mut _, 1, kind) != 0
    };
    let mut selected = if group != 0 { has(kind as i64) } else { false };
    if group != 0 && (kind == FX_TYPE_TOWN_CENTER || kind == FX_TYPE_CAPITOL) && (has(0x23) || has(0x29)) {
        selected = true;
    }
    selected
}

/// The ground point under `at` when its tile is on the map.
pub fn ee_gamecpp_fx_ground_at(_: *mut c_void, at: Ge3DPoint) -> EeGfx2DPoint {
    let mut p = EeGfx2DPoint::default();
    if tile_under(at.x, at.y) == 0 {
        return p;
    }
    p.point = ground_point(&at);
    p.has = true;
    p
}

/// The glow's area: the visible terrain's bottom left and size, the unit's tile.
pub fn ee_gamecpp_fx_glow_area(ask: *mut c_void) -> EeGfxGlowArea {
    let (mut x, mut y, mut w, mut ht): (u32, u32, u32, u32) = (0, 0, 0, 0);
    h(O::FxVisibleBottomLeft, 0, &[ptr(&mut x), ptr(&mut y)]);
    h(O::FxVisibleDimensions, 0, &[ptr(&mut w), ptr(&mut ht)]);
    let unit = head(eff(ask)).unit as P;
    let (tile_x, tile_y) = with_unit(unit, |u| (u.rts.mTileX as i32, u.rts.mTileY as i32));
    EeGfxGlowArea { x: x as u32, y: y as u32, width: w as u32, height: ht as u32, tile_x, tile_y }
}

// ---- the damage controller's tick facts (EeGfxManagerWorld::damaged_tick)

/// EEEDamagedEffect::Step's facts (0x10225c): its graphic effect's, then its unit's (the outer part on the map), the
/// damage tag points of linked effect 1's kind, its health, hidden when cloaked to the current player's enemy.
pub fn ee_gamecpp_fx_damaged_tick(e: EffectPtr) -> EeGfxDamagedTick {
    let mut tick = EeGfxDamagedTick::default();
    let geff = head(e).graphic_effect as P;
    tick.has_linked2 = hp(O::FxGeffLinked2, geff, &[]) != 0;
    tick.param2 = hd(O::FxGeffParam2, geff, &[], &[]);
    let mut unit = head(e).unit as P;
    // SAFETY: the effect's record
    if unit != 0 && !rec(e).damaged.finished {
        tick.has_unit = true;
        unit = with_units(|units| {
            let uid = unit_id_in(units, unit as u64).expect("live damaged unit");
            let u = units.get(uid).expect("live damaged unit");
            if u.rts.mTileNode.is_some() {
                outer_part_with_id_in(units, uid, unit).0
            } else {
                unit
            }
        });
        let model = crate::gamecpp::gameops_direct::un_get_model(unit, &[], &[]) as usize;
        let kind = h(O::FxGeffLinked1TagKind, geff, &[]);
        let list = if crate::gamecpp::gameops_direct::un_tile_node(unit, &[], &[]) as usize != 0 {
            let animation = h(O::FxCxGetAnimation, unit_complex(unit), &[]);
            hp(O::FxTagPoints, model, &[animation, kind])
        } else {
            hp(O::FxTagPoints, model, &[0, kind])
        };
        tick.tag_count = if list != 0 { h(O::FxTagCount, list, &[]) as u32 } else { 1 };
        tick.hit_points = h(O::FxUnGetHitPoints, unit, &[]) as i32;
        tick.max_hit_points = h(O::FxUnMaxHitPoints, unit, &[]) as i32;
        if crate::gamecpp::gameops_direct::un_tile_node(unit, &[], &[]) as usize != 0 {
            let cx = crate::gamecpp::gameops_direct::un_get_complex(unit, &[], &[]) as usize;
            if h(O::FxCxIsCloaked, cx, &[]) != 0
                && h(
                    O::FxPlIsAlly,
                    crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize,
                    &[pa(hp(O::FxCxGetPlayer, cx, &[]))],
                ) == 0
            {
                tick.hidden = true;
            }
        }
    }
    tick
}

// ---- the goal markers' questions (EeGfxGoalHost; the selection is the last player asked)

/// `EEGoalOps::sGroup`: the selected group of the last player asked.
static GOAL_GROUP: AtomicUsize = AtomicUsize::new(0);

fn goal_unit(unit: u32) -> P {
    hp(O::FxGroupUnit, GOAL_GROUP.load(Ordering::Relaxed), &[unit as i64])
}

pub fn ee_gamecpp_fx_goal_player(_: *mut c_void, player: u32) -> EeGfxGoalPlayer {
    let pl = crate::gamecpp::records::g_player(player as usize);
    let group = pobj(pl).mSelectedGroup.raw();
    GOAL_GROUP.store(group, Ordering::Relaxed);
    // SAFETY: the player's record
    let shift_mode = crate::gamecpp::records::pl_fields_mut(pl).mShiftMode;
    EeGfxGoalPlayer {
        late_epoch: crate::tech_tree::objects::current_epoch(crate::tech_tree::objects::player_tree(pl))
            >= FX_EPOCH_ATOMIC_WW2,
        shift_mode,
        unit_count: crate::gamecpp::sim_calls::group_len(group) as u32,
    }
}

pub fn ee_gamecpp_fx_goal_facts(_: *mut c_void, unit: u32) -> EeGfxGoalUnit {
    let cx = goal_unit(unit);
    let (cls, held) =
        with_unit(cx, |u| (crate::gamecpp::records::class_handle(u.unit.mUnitClass), u.complex.mContainer.is_some()));
    let class = class_fields(cls);
    EeGfxGoalUnit {
        category: class.mCategory as u32,
        unit_type: class.mUnitType as u32,
        air_traffic_type: class.mAirTrafficType as i32,
        on_tile: hp(O::FxUnitTile, cx, &[]) != 0,
        held,
        queue_count: crate::gamecpp::gameops_direct::cx_num_goal_queues(cx, &[], &[]) as u32,
    }
}

pub fn ee_gamecpp_fx_goal_count(_: *mut c_void, unit: u32, queue: u32) -> u32 {
    h(O::FxQueueGoalCount, goal_unit(unit), &[queue as i64]) as u32
}

/// A goal's kind, automatic waypoint, garrison container or attack target, and location.
pub fn ee_gamecpp_fx_goal_step(_: *mut c_void, unit: u32, queue: u32, goal: u32) -> EeGfxGoalStep {
    let g = hp(O::FxQueueGoalAt, goal_unit(unit), &[queue as i64, goal as i64]);
    let mut step = EeGfxGoalStep::default();
    let kind = ee_sim::units::goal_obj::goal_kind_at(g) as i64;
    step.kind = kind as u32;
    if kind == FX_GOAL_LOCATION {
        step.auto_waypoint = h(O::FxGoalAutoWaypoint, g, &[]) != 0;
        if step.auto_waypoint {
            return step;
        }
    }
    let mut to = Ge3DPoint::default();
    h(O::FxGoalLocation, g, &[ptr(&mut to)]);
    step.to = to;
    let cast = if kind == FX_GOAL_LOAD_GARRISON {
        hp(O::FxLoadGarrisonCast, g, &[])
    } else if kind == FX_GOAL_ATTACK_UNIT {
        hp(O::FxAttackUnitCast, g, &[])
    } else {
        0
    };
    if cast != 0 {
        step.has_target = true;
        step.target = if kind == FX_GOAL_LOAD_GARRISON {
            hp(O::FxGoalLoadContainer, cast, &[])
        } else {
            hp(O::FxGoalAttackTarget, cast, &[])
        } as *mut c_void;
    }
    step
}

pub fn ee_gamecpp_fx_goal_location(_: *mut c_void, unit: u32, queue: u32, goal: u32, out: *mut Ge3DPoint) -> bool {
    let previous = hp(O::FxQueueGoalGetAt, goal_unit(unit), &[queue as i64, goal as i64]);
    if previous == 0 {
        return false;
    }
    let mut from = Ge3DPoint::default();
    h(O::FxGoalLocation, previous, &[ptr(&mut from)]);
    // SAFETY: the caller's point
    unsafe { *out = from };
    true
}

pub fn ee_gamecpp_fx_goal_unit_location(_: *mut c_void, unit: u32, on_tile: bool) -> Ge3DPoint {
    let cx = goal_unit(unit);
    let at = if on_tile {
        cx
    } else {
        with_units(|units| {
            units.get_by_handle(cx as u64).map_or(0, |u| units.handle_of_opt(u.complex.mContainer) as usize)
        })
    };
    position(&cx_location(at))
}

/// A placed target's outer part; a land building's: the goal's point on its centre's tile corner.
pub fn ee_gamecpp_fx_goal_target(_: *mut c_void, target: *mut c_void, to: *mut Ge3DPoint) -> *mut c_void {
    let (t, class) = with_units(|units| {
        let mut cur = target as P;
        let uid = unit_id_in(units, cur as u64).expect("live target");
        let u = units.get(uid).expect("live target");
        let out_id = if u.rts.mTileNode.is_some() {
            let (outer, oid) = outer_part_with_id_in(units, uid, cur);
            cur = outer;
            oid
        } else {
            uid
        };
        let cls = crate::gamecpp::records::class_handle(units.get(out_id).expect("live target").unit.mUnitClass);
        (cur, cls)
    });
    if crate::gamecpp::gameops_direct::uc_is_land_building(class, &[], &[]) != 0 {
        if crate::gamecpp::gameops_direct::un_tile_node(t, &[], &[]) as usize != 0 {
            let at = cx_location(unit_complex(t));
            // SAFETY: the caller's point
            unsafe {
                (*to).x = at.x();
                (*to).y = at.y();
            }
        }
        let size = class_fields(class).mTileSize as f32;
        // SAFETY: the caller's point
        unsafe {
            (*to).x = (*to).x + size * 0.5 - 0.25;
            (*to).y = (*to).y - size * 0.5 + 0.25;
        }
    }
    t as *mut c_void
}

pub fn ee_gamecpp_fx_goal_ground(_: *mut c_void, point: *const Ge3DPoint, out: *mut Ge3DPoint) -> bool {
    // SAFETY: the caller's points
    let at = unsafe { *point };
    if tile_under(at.x, at.y) == 0 {
        return false;
    }
    let g = ground_point(&at);
    // SAFETY: as above
    unsafe { *out = g };
    true
}

// ---- the world tables' other entries

/// The capture's records (EESimCaptureRecord) as the manager's captures write them.
pub fn ee_gamecpp_fx_capture(op: EeGfxCaptureOp, tag: u32, data: *const u8, len: u32) -> u32 {
    match op {
        EeGfxCaptureOp::Active => ee_app_capture_active() as u32,
        EeGfxCaptureOp::Keeps => ee_app_capture_keeps(tag) as u32,
        EeGfxCaptureOp::Commit => {
            let payload = if len == 0 || data.is_null() {
                &[]
            } else {
                // SAFETY: the caller's bytes
                unsafe { std::slice::from_raw_parts(data, len as usize) }
            };
            ee_app_capture_commit(tag, payload);
            0
        }
        EeGfxCaptureOp::Only => {
            if !data.is_null() {
                // SAFETY: the caller's tags
                let tags = unsafe { core::slice::from_raw_parts(data as *const u32, len as usize) };
                ee_app_capture_only(tags);
            } else {
                ee_app_capture_only(&[]);
            }
            0
        }
        EeGfxCaptureOp::Exclusive => {
            ee_app_capture_exclusive(tag != 0);
            0
        }
    }
}

/// A sound node stopped and dereferenced.
pub fn ee_gamecpp_fx_sound_release(node: u64) {
    h(O::FxSoundStop, node as P, &[]);
    crate::gamecpp::gameops_direct::node_dereference(node as P, &[], &[]);
}

pub fn ee_gamecpp_fx_sound_object_unload(id: u32) {
    let sound = crate::gamecpp::gameops_direct::sound_object_get(0, &[id as i64], &[]) as usize;
    if sound != 0 {
        h(O::FxSoundObjectUnload, sound, &[]);
    }
}

pub fn ee_gamecpp_fx_sound_object_load(id: u32) {
    let sound = crate::gamecpp::gameops_direct::sound_object_get(0, &[id as i64], &[]) as usize;
    if sound != 0 {
        h(O::FxSoundObjectLoad, sound, &[]);
    }
}

/// The map tile at (x, y): -1 none, else whether the current player sees it.
pub fn ee_gamecpp_fx_tile_seen(x: i64, y: i64) -> i32 {
    let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i32 as i64, y as i32 as i64], &[]) as usize;
    if tile == 0 {
        return -1;
    }
    (h(O::FxTileSeenBy, tile, &[pa(crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize)]) != 0)
        as i32
}

/// The current player's doppelganger of the unit (or its complex unit) on the tile at (x, y).
pub fn ee_gamecpp_fx_doppelganger(x: i64, y: i64, unit: u64, complex: bool) -> bool {
    let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i32 as i64, y as i32 as i64], &[]) as usize;
    let u = if complex { unit_complex(unit as P) } else { unit as P };
    h(O::FxHasDoppelganger, tile, &[pa(u)]) != 0
}

/// A shooter's weapon point (ee_combat's weapon_point with its CBEW capture): with the tag points at its animation
/// when `test_list` finds them, else assumed.
pub fn ee_gamecpp_fx_weapon_point(unit: u64, site: i32, test_list: bool, tagged: *mut bool) -> Ge3DPoint {
    let u = unit as P;
    let model = crate::gamecpp::gameops_direct::un_get_model(u, &[], &[]) as usize;
    let cx = unit_complex(u);
    let anim = with_unit(cx, |unit| unit.complex.mAnimation as i64);
    let list = hp(O::FxModelTagList, crate::gamecpp::gameops_direct::un_get_model(u, &[], &[]) as usize, &[anim]);
    let has = list != 0 && h(O::FxTagCount, list, &[]) != 0;
    // SAFETY: the caller's flag
    unsafe { *tagged = has };
    let mut start = Ge3DPoint::default();
    h(
        O::FxWeaponPoint,
        cx,
        &[site as i64, pa(model), pa(list), (if test_list { has } else { true }) as i64, ptr(&mut start)],
    );
    start
}

/// `gEffectDetail` (`set` >= 0: set it first).
pub fn ee_gamecpp_fx_effect_detail(set: i64) -> u32 {
    if set >= 0 {
        super::global_objects::with_pref(|p| p.mEffectDetail = set as u32 as i32);
    }
    super::global_objects::with_pref(|p| p.mEffectDetail as u32)
}

/// An `FSMemoryFile`'s bytes and length.
pub fn ee_gamecpp_fx_memory_file_data(file: *mut c_void, len: *mut u32) -> *const u8 {
    let mut length: u32 = 0;
    h(O::FxMemoryLength, file as P, &[ptr(&mut length)]);
    // SAFETY: the caller's length
    unsafe { *len = length as u32 };
    hp(O::FxMemoryData, file as P, &[]) as *const u8
}

// ---- the quad batches' arrays (EEEffect.cpp's 0x4e8db8, 0x4e8da8, 0x4e8df0; were EEGraphics.cpp's sEffectVertices,
// sEffectPolygons): their Rust arrays (ee_render geval vertarr.rs)

/// The camera batch's and the ground batch's coloured vertex arrays and their shared polygon array.
static BATCH_VERTICES: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
static BATCH_POLYGONS: AtomicUsize = AtomicUsize::new(0);

fn batch_vertices(which: u32) -> *mut EeGeVertexArray {
    BATCH_VERTICES[which as usize].load(Ordering::Relaxed) as *mut EeGeVertexArray
}

/// A batch's quad: its four vertices from `index` on (the raster table's batch_quad; AddEffectQuad).
pub fn ee_gamecpp_fx_batch_quad(which: u32, quad: *const EeGfxEffectQuad, index: u32) {
    // SAFETY: the caller's quad; the batch's live array
    let (q, va) = unsafe { (&*quad, &mut *batch_vertices(which)) };
    let color = [q.color.red, q.color.green, q.color.blue];
    let normal = [q.normal.x, q.normal.y, q.normal.z];
    for i in 0..4usize {
        let point = [q.points[i].x, q.points[i].y, q.points[i].z];
        let coord = [q.coords[i].u, q.coords[i].v];
        ee_ge_va_set_vertex(va, color, point, normal, coord, q.opacities[i], index + i as u32);
    }
}

/// The quad batches' shared polygon array (two triangles per quad, 0x200 quads) and both vertex arrays (coloured).
pub fn ee_gamecpp_fx_batch_create() {
    let polygons = ee_ge_pa_new(0x400);
    BATCH_POLYGONS.store(polygons as usize, Ordering::Relaxed);
    // SAFETY: the array just made
    let pa = unsafe { &mut *polygons };
    let mut j: u32 = 0;
    for i in 0..0x200u32 {
        ee_ge_pa_set_indices(pa, j, i * 4, i * 4 + 1, i * 4 + 2);
        ee_ge_pa_set_indices(pa, j + 1, i * 4, i * 4 + 2, i * 4 + 3);
        j += 2;
    }
    for v in &BATCH_VERTICES {
        v.store(ee_ge_va_new(1, 0x800) as usize, Ordering::Relaxed);
    }
}

/// The quad batches' arrays deleted.
pub fn ee_gamecpp_fx_batch_delete() {
    let polygons = BATCH_POLYGONS.swap(0, Ordering::Relaxed) as *mut EeGePolygonArray;
    // SAFETY: the arrays the create made (each deleted once)
    unsafe {
        if !polygons.is_null() {
            ee_ge_pa_destroy(polygons);
        }
        for v in &BATCH_VERTICES {
            let v = v.swap(0, Ordering::Relaxed) as *mut EeGeVertexArray;
            if !v.is_null() {
                ee_ge_va_destroy(v);
            }
        }
    }
}

/// `gRasterizer->Draw(*polygons, count / 2, *vertices[which], count, texture, gScreenIndex, gOrthographicView)`: the
/// batch's quads drawn (the raster table's batch_draw).
pub(crate) fn batch_draw(which: u32, count: u32, texture: *mut c_void) -> i32 {
    let polygons = BATCH_POLYGONS.load(Ordering::Relaxed) as *mut EeGePolygonArray;
    let vertices = batch_vertices(which);
    // SAFETY: the live arrays and rasterizer, on the graphics thread
    unsafe {
        let (pa, va) = (&mut *polygons, &mut *vertices);
        ee_render::dx7::draw_ffi::ee_dx7r_draw_polygon_array(
            super::rast::rasterizer_objects().1,
            super::rast::screen_index(),
            ee_ge_pa_indices(pa),
            count / 2,
            ee_ge_va_type(va),
            ee_ge_va_vertices(va),
            count,
            texture,
        ) as i32
    }
}

// ---- the battlefield decals' entry points

/// Up to N shell-hole decals of the unit's class around a point (ambient effects on; ee_gfx effect_placement.rs).
pub fn ee_gamecpp_fx_place_impact_decal(cx: *mut c_void, at: *const Ge3DPoint) {
    if !super::global_objects::with_pref(|p| p.mDisplayBattlefieldAmbients) {
        return;
    }
    let geff = crate::gamecpp::records::uc_links(unit_class(cx as P)).mShellHoleEffect.raw();
    if geff != 0 {
        // SAFETY: the caller's point
        unsafe { ee_gfx_effects_decal_impact(geff as u64, *at) };
    }
}

/// The unit class's blood-stain decal under the unit if ambient effects and blood are on (moved forward along the
/// heading for giraffes and horses).
pub fn ee_gamecpp_fx_place_track_decal(cx: *mut c_void) {
    let cx = cx as P;
    if !super::global_objects::with_pref(|p| p.mDisplayBattlefieldAmbients && p.mShowBlood) {
        return;
    }
    let cls = unit_class(cx);
    let geff = crate::gamecpp::records::uc_links(cls).mBloodStainEffect.raw();
    if geff == 0 {
        return;
    }
    let at = unit_position(cx);
    let kind = class_fields(cls).mUnitType;
    let t = cx_location(cx);
    let track = track_kind(kind);
    // SAFETY: the graphic effect is live
    unsafe { ee_gfx_effects_decal_track(geff as u64, at, track, t.m[0][0], t.m[1][0]) };
}

/// The track decal's offset kind of a unit type.
fn track_kind(kind: u32) -> u32 {
    if kind == FX_TYPE_GIRAFFE {
        EE_GFX_TRACK_GIRAFFE
    } else if kind == FX_TYPE_HORSE {
        EE_GFX_TRACK_HORSE
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_track_kinds_are_the_giraffes_and_the_horses() {
        assert_eq!(track_kind(0x124), EE_GFX_TRACK_GIRAFFE);
        assert_eq!(track_kind(0x175), EE_GFX_TRACK_HORSE);
        assert_eq!(track_kind(0x23), 0);
    }

    #[test]
    fn the_capture_answers_without_a_stream() {
        assert_eq!(ee_gamecpp_fx_capture(EeGfxCaptureOp::Exclusive, 0, std::ptr::null(), 0), 0);
        assert_eq!(
            ee_gamecpp_fx_capture(EeGfxCaptureOp::Active, 0, std::ptr::null(), 0),
            ee_app_capture_active() as u32
        );
    }

    #[test]
    fn the_surface_description_is_the_cpp_one() {
        let words = 8 * std::mem::size_of::<u32>();
        assert_eq!(std::mem::size_of::<SurfaceDescription>(), words + std::mem::size_of::<u32>());
    }
}
