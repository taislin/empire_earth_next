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
use ee_render::geval::vertarr::{ee_ge_va_destroy, ee_ge_va_new, ee_ge_va_set_vertex, EeGeVertexArray};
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

use super::{pa, position, ptr, set_position, P};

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
    super::utilities::ee_gamecpp_play_animation_sound(
        (at as *const Ge3DPoint).cast(),
        core::ptr::with_exposed_provenance_mut(object),
        0,
        core::ptr::with_exposed_provenance_mut(sound as usize),
        frame as u32,
        start,
    ) as u64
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
    let at = position(&r.transformation);
    let out = super::compute_sound(1.0, [at.x, at.y, at.z]);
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
    let kind = super::map::tile_terrain_type(t) as i64;
    kind == FX_TERRAIN_DEEP_WATER || kind == FX_TERRAIN_SHALLOW_WATER
}

/// `EEGetNextTile(from, EEGetTileDirection(from, to), 1)` into `out`.
pub fn ee_gamecpp_fx_storm_step_toward(_: *mut c_void, fx: i32, fy: i32, tx: i32, ty: i32, out: *mut i32) {
    let direction = ee_units_uu_tile_direction(fx, fy, tx, ty);
    let tile = ee_units_uu_next_tile(fx, fy, direction, 1);
    *super::records::at_head_mut::<[i32; 2]>(out as P, 0) = [tile[0], tile[1]];
}

/// The land ripple where a drop hit the water.
pub fn ee_gamecpp_fx_storm_ripple(_: *mut c_void, x: f32, y: f32) {
    let splash = Ge3DPoint::new(x, y, 0.0);
    let ripple = ee_render::gfx::geffect_table::ee_gfx_geffect_get(13) as P;
    super::gfxops_direct::world_placed_effect(&splash, ripple);
}

// ---- the terrain under a volcano and a farm field (their contexts: the world's map and its mesh)

fn volcano_z(_: *mut c_void, x: u32, y: u32) -> f32 {
    crate::gamecpp::gameops_direct::mesh_get_z_f(0, &[x as i64, y as i64], &[]) as f32
}

fn volcano_color(_: *mut c_void, x: u32, y: u32) -> EeGfxColor {
    let tc =
        super::db_media::terrain_color(super::rast::world_terrain().tile(x as u32, y as u32).texture_set_id as i32);
    EeGfxColor { red: tc.red, green: tc.green, blue: tc.blue }
}

fn volcano_valid_tile(_: *mut c_void, x: u32, y: u32) -> bool {
    crate::gamecpp::gameops_direct::mesh_valid_tile(0, &[x as i64, y as i64], &[]) != 0
}

/// `gWorld.mMap->GetVertexColor(x, y, corner)`: the terrain palette colour at the tile's corner (0 bottom-left, 1
/// bottom-right, 2 top-left, 3 top-right: its vertex one step right for 1 and 3, one step down for 0 and 1).
fn volcano_light(_: *mut c_void, x: i32, y: i32, corner: i32) -> EeGfxColor {
    let vx = (x + i32::from(corner == 1 || corner == 3)) as u32;
    let vy = (y + i32::from(corner == 0 || corner == 1)) as u32;
    let idx = u32::from(super::rast::world_terrain().point(vx, vy).color_table_index);
    let [red, green, blue] =
        if super::db_media::terrain_color_exists(idx) { super::db_media::terrain_color_at(idx) } else { [1.0; 3] };
    EeGfxColor { red, green, blue }
}

fn farm_z(_: *mut c_void, x: u32, y: u32) -> f32 {
    crate::gamecpp::gameops_direct::mesh_get_z_f(0, &[x as i64, y as i64], &[]) as f32
}

fn farm_normal(_: *mut c_void, x: u32, y: u32) -> GeVector {
    let n = *super::rast::world_terrain().point(x as u32, y as u32).normal.expect("a quantized normal");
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
    let class = super::records::unit_class(cx);
    if class_fields(class).mCategory != FX_CATEGORY_GATE {
        return false;
    }
    let a = ee_sim::units::ucn_noted::ee_units_ucn_gate_part(class as u64, cx as u64, 0) as P;
    let b = ee_sim::units::ucn_noted::ee_units_ucn_gate_part(class as u64, cx as u64, 4) as P;
    let from = unit_position(a);
    let to = unit_position(b);
    *super::records::at_head_mut(first as P, 0) = from;
    *super::records::at_head_mut(second as P, 0) = to;
    true
}

/// The height of the last living, finished wall piece or gate side part of the wall's owner on a tile (0xee00c).
pub fn ee_gamecpp_fx_wall_piece(ask: *mut c_void, x: i32, y: i32, z: *mut f32) -> bool {
    let cx = unit_complex(head(eff(ask)).unit as P);
    let owner = player_id(crate::gamecpp::gameops_direct::un_player(cx, &[], &[]) as usize);
    let mut found = false;
    let (_, units) = ee_sim::units::uu_ffi::units_on_tile(x, y);
    for &u in &units {
        let other = super::complex_cast(u as P);
        if other == 0
            || player_id(crate::gamecpp::gameops_direct::un_player(other, &[], &[]) as usize) != owner
            || with_unit(other, |unit| unit.unit.mHitPoints) <= 0
            || super::records::with_unit(other, |u| u.complex.mIsFoundation)
        {
            continue;
        }
        let kind = class_fields(super::records::unit_class(other)).mUnitType;
        if kind == FX_TYPE_WALL_SPACE || (kind == FX_TYPE_GATE_SPACE && super::records::gate_is_side_part(other)) {
            let at = unit_position(other);
            *super::records::at_head_mut(z as P, 0) = at.z;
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
    let mut surface_ptr: *mut c_void = std::ptr::null_mut();
    let mut result =
        super::gfxops_direct::create_surface(None, core::ptr::from_ref(&description).cast(), &mut surface_ptr) as i64;
    let surface = surface_ptr as P;
    crate::gamecpp::gameops_direct::verify(0, &[(result == 0) as i64, 233], &[]);
    let mut file: P = 0;
    result = super::gfxops_direct::find_texture(c"textures\\Volcano.png".as_ptr(), &mut file) as i64;
    crate::gamecpp::gameops_direct::verify(0, &[(result == 0) as i64, 238], &[]);
    crate::gamecpp::gameops_direct::verify(0, &[(file != 0) as i64, 239], &[]);
    super::gfxops_direct::surface_load_png(surface, file);
    crate::gamecpp::gameops_direct::verify(0, &[(result == 0) as i64, 241], &[]);
    if file != 0 {
        super::file_spec_delete(file);
    }
    super::gfxops_direct::surface_lock(surface, true);
    let pixels = super::surface_memory(surface) as *const u32;
    let row = (super::surface_bytes_per_row(surface) as i32 / 4) as usize;
    let img_side = ee_render::gfx::volcano::EE_GFX_VOLCANO_IMAGE_SIDE;
    let image_slice =
        if row < img_side { &[][..] } else { super::slice_from_raw(pixels, row * (img_side - 1) + img_side) };
    let heights_slice = super::slice_from_raw_mut(heights, count as usize);
    let points_slice = super::slice_from_raw_mut(points, count as usize);
    ee_gfx_volcano_image(height_scale, sizes.side, image_slice, row, &mut colors, heights_slice);
    super::gfxops_direct::surface_lock(surface, false);
    super::release_counted(surface);
    let model = super::gfxops_direct::create_model(
        sizes.polygons as u32,
        sizes.vertices as u32,
        0,
        c"volcano model".as_ptr(),
        1,
        None,
    );
    head(e).volcano_model = model as u64;
    super::reference_counted(model);
    super::gfxops_direct::mat_set(model, ee_render::ge::smallobj::EeGeMatField::PolygonStart, 0);
    super::gfxops_direct::mat_set(model, ee_render::ge::smallobj::EeGeMatField::PolygonLength, sizes.polygons as u32);
    super::gfxops_direct::mat_set(model, ee_render::ge::smallobj::EeGeMatField::VertexStart, 0);
    super::gfxops_direct::mat_set(model, ee_render::ge::smallobj::EeGeMatField::VertexLength, sizes.vertices as u32);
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
    super::gfxops_direct::store_mesh(model, &vertices, &triangles);
    // SAFETY: the effect's record (no C++ call between)
    super::records::at_head_mut::<ee_render::gfx::effect_state::EeGfxEffectRecord>(record as P, 0)
        .volcano
        .area
        .center
        .z = built.center_z;
    let maximum = built.maximum;
    let mut transformation = GeTransformation::IDENTITY;
    let center = super::gfxops_direct::volcano_model_prepare(model, &transformation);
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
        super::gfxops_direct::model_set_texture(model, head(e).graphic_object as P);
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
    let (tx, ty) = with_unit(first, |u| (u.rts.mTileX as i64, u.rts.mTileY as i64));
    *super::records::at_head_mut::<i32>(x as P, 0) = tx as i32;
    *super::records::at_head_mut::<i32>(y as P, 0) = ty as i32;
    true
}

/// The current player's doppelganger of the farm: 1 built, 0 not, -1 none (or the free camera, or a player who sees
/// everything).
pub fn ee_gamecpp_fx_farm_doppelganger(ask: *mut c_void) -> i32 {
    let unit = head(eff(ask)).unit as P;
    let current = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    let mut d: P = 0;
    let tile = super::records::unit_tile(unit);
    if tile != 0 {
        d = ee_sim::units::dm_body::game::ee_units_dm_body(
            5,
            core::ptr::with_exposed_provenance_mut(super::records::unit_tile(unit)),
            unit as i64,
            player_id(current) as i64,
            0,
        ) as P;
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
    let g = *super::records::at_head_mut::<Ge3DPoint>(point as P, 0);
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
            let node = {
                let sample = crate::preload_media::sound_sample_id(sound);
                let s = &crate::preload_media::sound_obj(sound).fields;
                ee_audio::sound::managerobj::ee_sound_manager_play_node(
                    super::globals::get!(gSoundManager) as usize,
                    sample,
                    s.mVolume,
                    0.0,
                    1.0,
                    s.mLooping,
                ) as u64
            };
            let mut slot = head(e).sound;
            set_sound(&mut slot, node);
            head(e).sound = slot;
        }
    }
    if rumble != 0 {
        let sound = crate::gamecpp::gameops_direct::sound_object_get(0, &[ids[rumble as usize] as i64], &[]) as usize;
        if sound != 0 {
            let node = {
                let sample = crate::preload_media::sound_sample_id(sound);
                let s = &crate::preload_media::sound_obj(sound).fields;
                ee_audio::sound::managerobj::ee_sound_manager_play_node(
                    super::globals::get!(gSoundManager) as usize,
                    sample,
                    s.mVolume,
                    0.0,
                    1.0,
                    s.mLooping,
                ) as u64
            };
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
    let object = ee_render::gfx::effect_reads::GraphicEffect(head(e).graphic_effect as P).object().map_or(0, |g| g.0);
    if object != 0 {
        let at = *super::records::at_head_mut::<Ge3DPoint>(location as P, 0);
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
    let goals = super::goal_queue(cx, queue as usize).len() as i64;
    let goal = if goals == 0 {
        0
    } else {
        super::goal_cast(super::goal_queue(cx, queue as usize).goal((goals - 1) as usize).unwrap_or(0) as P, 1)
    };
    if goal != 0 {
        let tile = crate::gamecpp::gameops_direct::map_tile(0, &[tx as i64, ty as i64], &[]) as usize;
        if ee_units_uu_can_stand_on(tx, ty, cx as u64) == 0
            && tile != 0
            && super::map::tile_visible_to(tile, crate::gamecpp::gameops_direct::un_player(unit, &[], &[]) as usize)
        {
            return EeGfxConfirmGoal::Blocked;
        }
        return if ee_sim::units::goal_calls::ee_units_location_goal_of(goal as u64).forced_move {
            EeGfxConfirmGoal::Forced
        } else {
            EeGfxConfirmGoal::Move
        };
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
    let (x, y) = super::gfxops_direct::visible_rect(false);
    let (w, ht) = super::gfxops_direct::visible_rect(true);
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
    tick.has_linked2 = ee_render::gfx::effect_reads::GraphicEffect(geff).linked(1) != 0;
    tick.param2 = ee_render::gfx::effect_reads::GraphicEffect(geff).fields().mParam2;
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
        let kind = ee_render::gfx::effect_reads::GraphicEffect(
            ee_render::gfx::effect_reads::GraphicEffect(geff).linked(0) as usize,
        )
        .fields()
        .mTagPointKind as i64;
        let list = if crate::gamecpp::gameops_direct::un_tile_node(unit, &[], &[]) as usize != 0 {
            let animation = super::records::cx(unit_complex(unit)).mAnimation as u32 as i64;
            ee_render::gfx::effect_reads::Gobj(model)
                .tag_points(animation as usize, kind as i32)
                .map_or(0, |t| t as *const ee_render::gfx::tags::EeGfxTagList as P)
        } else {
            ee_render::gfx::effect_reads::Gobj(model)
                .tag_points(0, kind as i32)
                .map_or(0, |t| t as *const ee_render::gfx::tags::EeGfxTagList as P)
        };
        tick.tag_count = if list != 0 {
            super::records::at_head_mut::<ee_render::gfx::tags::EeGfxTagList>(list, 0).len() as u32
        } else {
            1
        };
        tick.hit_points = with_unit(unit, |u| u.unit.mHitPoints);
        tick.max_hit_points =
            super::records::stats(ee_sim::ids::StatsHandle::opt_raw(super::records::un(unit).mStats)).mMaxHitPoints;
        if crate::gamecpp::gameops_direct::un_tile_node(unit, &[], &[]) as usize != 0 {
            let cx = crate::gamecpp::gameops_direct::un_get_complex(unit, &[], &[]) as usize;
            if {
                let c = super::records::cx(cx);
                c.mIsCloakable && c.mIsCloaked
            } && !super::map::player_is_ally(
                crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize,
                super::records::unit_player(cx),
            ) {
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
    super::group_unit(GOAL_GROUP.load(Ordering::Relaxed), unit as i32)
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
        on_tile: super::records::unit_tile(cx) != 0,
        held,
        queue_count: crate::gamecpp::gameops_direct::cx_num_goal_queues(cx, &[], &[]) as u32,
    }
}

pub fn ee_gamecpp_fx_goal_count(_: *mut c_void, unit: u32, queue: u32) -> u32 {
    super::goal_queue(goal_unit(unit), queue as usize).len() as u32
}

/// A goal's kind, automatic waypoint, garrison container or attack target, and location.
pub fn ee_gamecpp_fx_goal_step(_: *mut c_void, unit: u32, queue: u32, goal: u32) -> EeGfxGoalStep {
    let g = super::goal_queue(goal_unit(unit), queue as usize).goal(goal as usize).unwrap_or(0) as P;
    let mut step = EeGfxGoalStep::default();
    let kind = ee_sim::units::goal_obj::goal_kind_at(g) as i64;
    step.kind = kind as u32;
    if kind == FX_GOAL_LOCATION {
        step.auto_waypoint =
            ee_sim::units::goal_calls::ee_units_location_goal_of(super::goal_cast(g, 1) as u64).auto_waypoint;
        if step.auto_waypoint {
            return step;
        }
    }
    let to = super::goal_location(g);
    step.to = to;
    let cast = if kind == FX_GOAL_LOAD_GARRISON {
        super::goal_cast(g, 12)
    } else if kind == FX_GOAL_ATTACK_UNIT {
        super::goal_cast(g, 2)
    } else {
        0
    };
    if cast != 0 {
        step.has_target = true;
        step.target = if kind == FX_GOAL_LOAD_GARRISON {
            ee_sim::units::goal_obj::ee_units_goal_call(
                ee_sim::units::rust_goal::EE_UNITS_GOAL_LOAD_FIELDS,
                cast as *const _,
                0,
                0,
                core::ptr::null_mut(),
            ) as P
        } else {
            ee_sim::combat::goal_attack::ee_combat_attack_of(cast as u64).target as P
        } as *mut c_void;
    }
    step
}

pub fn ee_gamecpp_fx_goal_location(_: *mut c_void, unit: u32, queue: u32, goal: u32, out: *mut Ge3DPoint) -> bool {
    let previous = super::goal_queue(goal_unit(unit), queue as usize).goal(goal as usize).unwrap_or(0) as P;
    if previous == 0 {
        return false;
    }
    let from = super::goal_location(previous);
    // SAFETY: the caller's point
    *super::records::at_head_mut(out as usize, 0) = from;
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
        let on_tile = crate::gamecpp::gameops_direct::un_tile_node(t, &[], &[]) as usize != 0;
        let at = on_tile.then(|| cx_location(unit_complex(t)));
        let size = class_fields(class).mTileSize as f32;
        let to = super::records::at_head_mut::<Ge3DPoint>(to as P, 0);
        if let Some(at) = at {
            to.x = at.x();
            to.y = at.y();
        }
        to.x = to.x + size * 0.5 - 0.25;
        to.y = to.y - size * 0.5 + 0.25;
    }
    t as *mut c_void
}

pub fn ee_gamecpp_fx_goal_ground(_: *mut c_void, point: *const Ge3DPoint, out: *mut Ge3DPoint) -> bool {
    let at = *super::records::at_head_mut::<Ge3DPoint>(point as P, 0);
    if tile_under(at.x, at.y) == 0 {
        return false;
    }
    *super::records::at_head_mut::<Ge3DPoint>(out as P, 0) = ground_point(&at);
    true
}

// ---- the world tables' other entries

/// The capture's records (EESimCaptureRecord) as the manager's captures write them.
pub fn ee_gamecpp_fx_capture(op: EeGfxCaptureOp, tag: u32, data: *const u8, len: u32) -> u32 {
    match op {
        EeGfxCaptureOp::Active => ee_app_capture_active() as u32,
        EeGfxCaptureOp::Keeps => ee_app_capture_keeps(tag) as u32,
        EeGfxCaptureOp::Commit => {
            ee_app_capture_commit(tag, super::slice_from_raw(data, len as usize));
            0
        }
        EeGfxCaptureOp::Only => {
            ee_app_capture_only(super::slice_from_raw(data as *const u32, len as usize));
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
    ee_audio::sound::managerobj::ee_sound_manager_stop_node(
        super::globals::get!(gSoundManager) as usize,
        node as P,
        false,
    );
    crate::gamecpp::gameops_direct::node_dereference(node as P, &[], &[]);
}

pub fn ee_gamecpp_fx_sound_object_unload(id: u32) {
    let sound = crate::gamecpp::gameops_direct::sound_object_get(0, &[id as i64], &[]) as usize;
    if sound != 0 {
        super::media_load(sound, false);
    }
}

pub fn ee_gamecpp_fx_sound_object_load(id: u32) {
    let sound = crate::gamecpp::gameops_direct::sound_object_get(0, &[id as i64], &[]) as usize;
    if sound != 0 {
        super::media_load(sound, true);
    }
}

/// The map tile at (x, y): -1 none, else whether the current player sees it.
pub fn ee_gamecpp_fx_tile_seen(x: i64, y: i64) -> i32 {
    let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i32 as i64, y as i32 as i64], &[]) as usize;
    if tile == 0 {
        return -1;
    }
    super::map::tile_seen_by(tile, crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize) as i32
}

/// The current player's doppelganger of the unit (or its complex unit) on the tile at (x, y).
pub fn ee_gamecpp_fx_doppelganger(x: i64, y: i64, unit: u64, complex: bool) -> bool {
    let tile = crate::gamecpp::gameops_direct::map_tile(0, &[x as i32 as i64, y as i32 as i64], &[]) as usize;
    let u = if complex { unit_complex(unit as P) } else { unit as P };
    ee_sim::units::dm_body::game::ee_units_dm_body(
        3,
        core::ptr::with_exposed_provenance_mut(tile),
        pa(u),
        super::records::g_fields().mCurrentPlayer as i64,
        0,
    ) != 0
}

/// A shooter's weapon point (ee_combat's weapon_point with its CBEW capture): with the tag points at its animation
/// when `test_list` finds them, else assumed.
pub fn ee_gamecpp_fx_weapon_point(unit: u64, site: i32, test_list: bool, tagged: *mut bool) -> Ge3DPoint {
    let u = unit as P;
    let model = crate::gamecpp::gameops_direct::un_get_model(u, &[], &[]) as usize;
    let cx = unit_complex(u);
    let anim = with_unit(cx, |unit| unit.complex.mAnimation as i64);
    let list = ee_render::gfx::effect_reads::Gobj(crate::gamecpp::gameops_direct::un_get_model(u, &[], &[]) as usize)
        .weapon_tags(anim as usize)
        .map_or(0, |t| t as *const ee_render::gfx::tags::EeGfxTagList as P);
    let has = list != 0 && !super::records::at_head_mut::<ee_render::gfx::tags::EeGfxTagList>(list, 0).is_empty();
    *super::records::at_head_mut(tagged as P, 0) = has;
    super::gfxops_direct::weapon_point(cx, site, model, list, if test_list { has } else { true })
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
    let length = super::mem_file_length(file as P);
    *super::records::at_head_mut(len as P, 0) = length;
    super::mem_file_data(file as P)
}

// ---- the quad batches' arrays (EEEffect.cpp's 0x4e8db8, 0x4e8da8, 0x4e8df0; were EEGraphics.cpp's sEffectVertices,
// sEffectPolygons): their Rust arrays (ee_render geval vertarr.rs)

/// The camera batch's and the ground batch's coloured vertex arrays.
static BATCH_VERTICES: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

fn batch_vertices(which: u32) -> *mut EeGeVertexArray {
    BATCH_VERTICES[which as usize].load(Ordering::Relaxed) as *mut EeGeVertexArray
}

/// A batch's quad: its four vertices from `index` on (the raster table's batch_quad; AddEffectQuad).
pub fn ee_gamecpp_fx_batch_quad(which: u32, quad: *const EeGfxEffectQuad, index: u32) {
    let q = super::records::at_head_mut::<EeGfxEffectQuad>(quad as P, 0);
    let va = super::records::at_head_mut::<EeGeVertexArray>(batch_vertices(which) as P, 0);
    let color = [q.color.red, q.color.green, q.color.blue];
    let normal = [q.normal.x, q.normal.y, q.normal.z];
    for i in 0..4usize {
        let point = [q.points[i].x, q.points[i].y, q.points[i].z];
        let coord = [q.coords[i].u, q.coords[i].v];
        ee_ge_va_set_vertex(va, color, point, normal, coord, q.opacities[i], index + i as u32);
    }
}

/// Allocates both quad-batch coloured vertex arrays (camera and ground batches).
pub fn ee_gamecpp_fx_batch_create() {
    for v in &BATCH_VERTICES {
        v.store(ee_ge_va_new(1, 0x800) as usize, Ordering::Relaxed);
    }
}

enum FxCmd {
    BatchDelete,
    BatchDraw(u32, u32, *mut c_void),
    DecalImpact(u64, Ge3DPoint),
    DecalTrack(u64, Ge3DPoint, u32, f32, f32),
}

fn exec_fx(cmd: FxCmd) -> i32 {
    // SAFETY: live GE batch arrays, rasterizer, and graphic effect handles
    unsafe {
        match cmd {
            FxCmd::BatchDelete => {
                for v in &BATCH_VERTICES {
                    let v = v.swap(0, Ordering::Relaxed) as *mut EeGeVertexArray;
                    if !v.is_null() {
                        ee_ge_va_destroy(v);
                    }
                }
                0
            }
            FxCmd::BatchDraw(which, count, texture) => {
                let vertices = batch_vertices(which);
                let va = &*vertices;
                if let EeGeVertexArray::Color(a) = va {
                    let n = (count as usize).min(a.vertices().len());
                    let batch = ee_render::renderer::effects::EffectBatchKind::from_batch(which == 0);
                    super::ro_models::record_batch(batch, &a.vertices()[..n], texture as usize);
                }
                0
            }
            FxCmd::DecalImpact(geff, pt) => {
                ee_gfx_effects_decal_impact(geff, pt);
                0
            }
            FxCmd::DecalTrack(geff, at, track, dx, dy) => {
                ee_gfx_effects_decal_track(geff, at, track, dx, dy);
                0
            }
        }
    }
}

/// The quad batches' arrays deleted.
pub fn ee_gamecpp_fx_batch_delete() {
    exec_fx(FxCmd::BatchDelete);
}

/// `gRasterizer->Draw(*polygons, count / 2, *vertices[which], count, texture, gScreenIndex, gOrthographicView)`: the
/// batch's quads drawn (the raster table's batch_draw).
pub(crate) fn batch_draw(which: u32, count: u32, texture: *mut c_void) -> i32 {
    exec_fx(FxCmd::BatchDraw(which, count, texture))
}

// ---- the battlefield decals' entry points

/// Up to N shell-hole decals of the unit's class around a point (ambient effects on; ee_gfx effect_placement.rs).
pub fn ee_gamecpp_fx_place_impact_decal(cx: *mut c_void, at: *const Ge3DPoint) {
    if !super::global_objects::with_pref(|p| p.mDisplayBattlefieldAmbients) {
        return;
    }
    let geff = crate::gamecpp::records::uc_links(unit_class(cx as P)).mShellHoleEffect.raw();
    if geff != 0 {
        exec_fx(FxCmd::DecalImpact(geff as u64, *super::records::ref_of(at)));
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
    exec_fx(FxCmd::DecalTrack(geff as u64, at, track, t.m[0][0], t.m[1][0]));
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
