//! The physics models' host calls ee_sim cannot answer itself (ee_sim units pm_host.rs declares them): the collision
//! period and flags, the map's edge tiles, ground point and tilt, the terrain mesh's planes, validity and height, the
//! effects and the carrier's tag points. Game core round 27: they were EEPhysics.cpp's C++ (its EEPhysicsModel.cpp
//! section), each the original statement over the world's objects; here each is that statement over the Rust parts
//! (the map's record and mesh, the effect manager, the tag lists).

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::math::types::{Ge3DPoint, GeTransformation};
use ee_render::gfx::ffi_manager::EeGfxEffectManager;
use ee_render::gfx::geffect_table::ee_gfx_geffect_get;
use ee_render::gfx::tags;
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
    match UnitView::of(&t, obj) {
        Some(u) => f(&u),
        None => R::default(),
    }
}

/// `gWorld.mEffectManager->mRust`.
fn effects() -> *mut EeGfxEffectManager {
    // SAFETY: the world's live effect manager (`EEEffectManager`'s only member, `mRust`)
    *rec::at_head_mut::<*mut EeGfxEffectManager>(rec::g_fields().mEffectManager as usize, 0)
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
    u8::from(map::is_edge_tile(&rec::world_map_rts(), x, y))
}

/// `gWorld.mMap->GetGroundPoint(GE3DPoint(x, y, z), out)`.
pub fn ee_units_pm_host_ground_point(x: f32, y: f32, z: f32) -> [f32; 3] {
    let p = map::world_ground_point(&Ge3DPoint { x, y, z });
    [p.x, p.y, p.z]
}

/// `gWorld.mMap->GetTerrainRoll(m)` (roll) or `GetTerrainPitch(m)`.
pub fn ee_units_pm_host_terrain_tilt(m: &[f32; 16], roll: u8) -> f32 {
    let t = &transform(m);
    let world_map = map::world_map() as *mut c_void;
    if roll != 0 {
        map::ee_gamecpp_map_terrain_roll(world_map, t)
    } else {
        map::ee_gamecpp_map_terrain_pitch(world_map, t)
    }
}

/// The terrain mesh's left, right, front and back planes (`which` 0..3).
pub fn ee_units_pm_host_edge_plane(which: i32) -> ee_base::math::types::Ge3DPlane {
    // GetLeftPlane, GetRightPlane, GetFrontPlane, GetBackPlane: the mesh's planes 2, 3, 0, 1
    let plane = match which {
        0 => 2,
        1 => 3,
        2 => 0,
        _ => 1,
    };
    rast::world_terrain().planes()[plane]
}

/// The terrain mesh: its tile at the point's floors is valid (`which` 0: 1.0 or 0.0), its height at the point.
pub fn ee_units_pm_host_mesh(which: i32, x: f32, y: f32) -> f32 {
    let terrain = rast::world_terrain();
    if which == 0 {
        let (tx, ty) = (ee_base::math::um::floor_unsigned(x), ee_base::math::um::floor_unsigned(y));
        if terrain.is_valid_tile(tx as u32, ty as u32) {
            1.0
        } else {
            0.0
        }
    } else {
        terrain.mesh_z(x, y)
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
fn carrier_tags(unit: u64) -> u64 {
    let model = super::gameops_direct::un_get_model(unit as P, &[], &[]) as u64;
    let animation = rec::cx(unit as P).mAnimation as usize;
    super::unit_gfx::ee_units_gobj_tag_points(model, animation)
}

fn transform(values: &[f32; 16]) -> GeTransformation {
    GeTransformation { m: std::array::from_fn(|row| std::array::from_fn(|col| values[4 * row + col])) }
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
        0 => carrier_tags(of),
        1 => super::unit_gfx::ee_units_tag_op(0, of, 0).1 as u64,
        2 => {
            let scale = with_unit(of, |u| u.stats().map_or(0.0, |s| s.scale()));
            if let Some(m) = m {
                let mut t = transform(m);
                tags::scale(&mut t, scale);
                m.copy_from_slice(t.m.as_flattened());
            }
            0
        }
        _ => {
            let (Some(m), Some(out)) = (m, out) else { return 0 };
            let Some(tag) = super::unit_gfx::tag_at(carrier_tags(of), index as usize) else { return 0 };
            let Some(frame) = rec::try_with_unit(of as P, |u| u.physical_model.frame) else { return 0 };
            let point = transform(m).apply_point(tags::cached_offset(tag, frame));
            *out = [point.x, point.y, point.z];
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carrier_transform_preserves_row_major_translation_and_scale() {
        let mut t = transform(&[1., 0., 0., 7., 0., 1., 0., 8., 0., 0., 1., 9., 0., 0., 0., 1.]);
        tags::scale(&mut t, 2.0);
        let p = t.apply_point(Ge3DPoint { x: 1., y: 2., z: 3. });
        assert_eq!([p.x, p.y, p.z], [9., 12., 15.]);
    }
}
