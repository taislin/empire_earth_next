//! The physics models' host calls ee_sim cannot answer itself (ee_sim units pm_host.rs declares them): the collision
//! period and flags, the map's edge tiles, ground point and tilt, the terrain mesh's planes, validity and height, the
//! effects and the carrier's tag points. Game core round 27: they were EEPhysics.cpp's C++ (its EEPhysicsModel.cpp
//! section), each the original statement over the world's objects; here each is that statement over the Rust parts
//! (the map's record and mesh, the effect manager, the tag lists).

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::math::types::{Ge3DPoint, GeTransformation};
use ee_render::ge::tmobj::{ee_ge_tm_is_valid, ee_ge_tm_mesh_z, ee_ge_tm_plane};
use ee_render::gfx::ffi_manager::EeGfxEffectManager;
use ee_render::gfx::geffect_table::ee_gfx_geffect_get;
use ee_render::gfx::tags::{ee_gfx_tag_point, ee_gfx_tags_scale, EeGfxTagList, EeGfxTagPoint};
use ee_sim::world::view::UnitView;

use super::{map, rast, records as rec, P};

/// `EEUnitClass::GetEffects()` indexes: the death and splash effects (ee_sim pm_host.rs' too)
const CLASS_EFFECT_DEATH: usize = 1;
const CLASS_EFFECT_SPLASH: usize = 8;
/// `kGraphicEffectLandRipple`
const GRAPHIC_EFFECT_LAND_RIPPLE: u32 = 13;

/// `f` over the view of the live unit `obj` (the physics model's caller holds the world).
fn with_unit<R: Default>(obj: u64, f: impl FnOnce(&UnitView<'_>) -> R) -> R {
    // SAFETY: the physics' call runs on the simulation thread inside the C++ caller's hold of the world
    let t = crate::gamecpp::records::world_read();
    match unsafe { UnitView::of(&t, obj) } {
        Some(u) => f(&u),
        None => R::default(),
    }
}

/// `gWorld.mEffectManager->mRust`.
fn effects() -> *mut EeGfxEffectManager {
    // SAFETY: the world's live effect manager (`EEEffectManager`'s only member, `mRust`)
    unsafe { *(rec::g_fields().mEffectManager as *const *mut EeGfxEffectManager) }
}

/// The collision period (`gCollisionPeriod`, flags 0) or the world's collision detection flags (the tick's).
pub fn ee_units_pm_host_collision(flags: u8) -> u32 {
    if flags != 0 {
        rec::g_fields().mCollisionDetectionFlags as u32
    } else {
        super::globals::get!(gCollisionPeriod) as u32
    }
}

/// `gWorld.mMap->IsEdgeTile(x, y)`.
pub fn ee_units_pm_host_is_edge_tile(x: i32, y: i32) -> u8 {
    let m = rec::world_map_rts();
    let (x, y) = (x as i32, y as i32);
    u8::from(x + y == m.mL195608 || y - x == m.mL195610 || x + y == m.mL19560C || x - y == m.mL195610)
}

/// `gWorld.mMap->GetGroundPoint(GE3DPoint(x, y, z), out)`.
pub fn ee_units_pm_host_ground_point(x: f32, y: f32, z: f32) -> [f32; 3] {
    let p = map::world_ground_point(&Ge3DPoint { x, y, z });
    [p.x, p.y, p.z]
}

/// `gWorld.mMap->GetTerrainRoll(m)` (roll) or `GetTerrainPitch(m)`.
pub fn ee_units_pm_host_terrain_tilt(m: &[f32; 16], roll: u8) -> f32 {
    let t = m.as_ptr() as *const GeTransformation;
    let world_map = map::world_map() as *mut c_void;
    if roll != 0 {
        map::ee_gamecpp_map_terrain_roll(world_map, t)
    } else {
        map::ee_gamecpp_map_terrain_pitch(world_map, t)
    }
}

/// The terrain mesh's left, right, front and back planes (`which` 0..3; each its point and normal: six floats).
pub fn ee_units_pm_host_edge_plane(which: i32) -> *const f32 {
    // GetLeftPlane, GetRightPlane, GetFrontPlane, GetBackPlane: the mesh's planes 2, 3, 0, 1
    let plane = match which {
        0 => 2,
        1 => 3,
        2 => 0,
        _ => 1,
    };
    // SAFETY: the world's live mesh
    unsafe { ee_ge_tm_plane(rast::world_mesh(), plane) as *const f32 }
}

/// The terrain mesh: its tile at the point's floors is valid (`which` 0: 1.0 or 0.0), its height at the point.
pub fn ee_units_pm_host_mesh(which: i32, x: f32, y: f32) -> f32 {
    let mesh = rast::world_mesh();
    // SAFETY: the world's live mesh
    unsafe {
        if which == 0 {
            let (tx, ty) = (ee_base::math::um::floor_unsigned(x), ee_base::math::um::floor_unsigned(y));
            if ee_ge_tm_is_valid(mesh, tx as u32, ty as u32, true) {
                1.0
            } else {
                0.0
            }
        } else {
            ee_ge_tm_mesh_z(mesh, x, y)
        }
    }
}

/// The effects (`which`): 0 the class's splash placed at the point, 1 its death effect on the unit, 2 the impact
/// decal, 3 the land ripple at the point.
pub fn ee_units_pm_host_effect(which: i32, obj: u64, point: &[f32; 3]) {
    let at = point.as_ptr() as *const Ge3DPoint;
    let class_effect =
        |i: usize| with_unit(obj, |u| u.class().map_or(0, |c| c.effect_handle(i))) as usize as *mut c_void;
    match which {
        0 => {
            super::fx_world::ee_gamecpp_fw_placed(
                effects(),
                at,
                class_effect(CLASS_EFFECT_SPLASH),
                std::ptr::null_mut(),
            );
        }
        1 => {
            let effect = class_effect(CLASS_EFFECT_DEATH);
            let unit = core::ptr::with_exposed_provenance_mut::<c_void>(obj as usize);
            super::fx_world::ee_gamecpp_fw_unit_effect(effects(), unit, effect, std::ptr::null_mut(), false, 0, 0);
        }
        2 => super::effect_host::ee_gamecpp_fx_place_impact_decal(
            core::ptr::with_exposed_provenance_mut::<c_void>(obj as usize),
            at,
        ),
        _ => {
            let effect = ee_gfx_geffect_get(GRAPHIC_EFFECT_LAND_RIPPLE);
            super::fx_world::ee_gamecpp_fw_placed(effects(), at, effect, std::ptr::null_mut());
        }
    }
}

/// The unit's `GetModel()->mTagPoints[mAnimation]` (an `EETagPointList*`, a Rust tag list; 0: none).
fn carrier_tags(unit: u64) -> *const EeGfxTagList {
    let model = super::gameops_direct::un_get_model(unit as P, &[], &[]) as usize;
    let animation = rec::cx(unit as P).mAnimation as usize;
    // SAFETY: the live model's tag list pointer for the animation (as the C++ subscript)
    unsafe {
        (*(model as *const crate::preload_media::EeGameGraphicObject)).mTagPoints[animation] as *const EeGfxTagList
    }
}

/// The carrier's tag points (`which`): 0 the unit's tag point list (`of` the unit), 1 the list's count (`of` the
/// list), 2 `EETagPointList::Scale(m, unit->mStats->GetScale())`, 3 the unit's tag point `index` at its frame through
/// `m` into `out`.
pub fn ee_units_pm_host_carrier(
    which: i32,
    of: u64,
    index: i32,
    m: Option<&mut [f32; 16]>,
    out: Option<&mut [f32; 3]>,
) -> u64 {
    match which {
        0 => carrier_tags(of) as u64,
        // SAFETY: a live tag list
        1 => unsafe { (*(core::ptr::with_exposed_provenance::<EeGfxTagList>(of as usize))).len() as u64 },
        2 => {
            let scale = with_unit(of, |u| u.stats().map_or(0.0, |s| s.scale()));
            if let Some(m) = m {
                // SAFETY: `[f32; 16]` has the exact same layout as `GeTransformation`
                let t = unsafe { &mut *(m.as_mut_ptr() as *mut GeTransformation) };
                ee_gfx_tags_scale(t, scale);
            }
            0
        }
        _ => {
            let tags = carrier_tags(of);
            let m_ptr = m.map_or(std::ptr::null(), |m| m.as_ptr() as *const GeTransformation);
            let out_ptr = out.map_or(std::ptr::null_mut(), |o| o.as_mut_ptr() as *mut Ge3DPoint);
            // SAFETY: the live unit's frame, its model's live tag list and point (the index is in range, as the C++
            // subscript), the caller's transformation and point
            unsafe {
                let frame = (*(of as *const ee_sim::world::unit::Unit)).physical_model.frame;
                let point: *const EeGfxTagPoint = (*tags).point(index as usize);
                ee_gfx_tag_point(point, frame, m_ptr, std::ptr::null(), out_ptr);
            }
            0
        }
    }
}
