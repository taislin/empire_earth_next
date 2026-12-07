//! The units' questions of a map and its terrain mesh (sim round 1): the unit hosts' cases that read
//! `gWorld.mMap->mTerrainMesh` or called `EEMap`'s geometry (EEComplexUnit.cpp, EEUnitAI.cpp, EEUnitClass.cpp,
//! EEFOFindNewTargetNearOldTarget.cpp) are answered from ee_sim (units host_fwd.rs) through these exports. `map` is
//! an `EEMap*`; 0 names the world's (`gWorld.mMap`).

use std::ffi::c_void;

use ee_base::math::types::Ge3DPoint;
use ee_render::ge::tmobj::{
    ee_ge_tm_closest_tile_point, ee_ge_tm_get, ee_ge_tm_is_space_tile, ee_ge_tm_is_valid, ee_ge_tm_mesh_z,
    ee_ge_tm_point, ee_ge_tm_point_edit, ee_ge_tm_tile_edit, EeGeTerrainMesh, EeGeTmVal,
};

/// The map's mesh (`mTerrainMesh`'s Rust object); the world's map for 0.
fn mesh(map: u64) -> *mut EeGeTerrainMesh {
    let m = if map == 0 { super::map::world_map() } else { map as usize };
    super::rast::mesh_of(m) as *mut EeGeTerrainMesh
}

/// `GetIsSpaceMap()`.
pub const EE_UNITS_MAP_Q_SPACE_MAP: u32 = 0;
/// `GetIsValidTile(x, y)`.
pub const EE_UNITS_MAP_Q_VALID_TILE: u32 = 1;
/// `GetIsSpaceTile(x, y)`.
pub const EE_UNITS_MAP_Q_SPACE_TILE: u32 = 2;
/// `ReferenceTile(x, y)`.
pub const EE_UNITS_MAP_Q_REFERENCE_TILE: u32 = 3;
/// `DereferenceTile(x, y)`.
pub const EE_UNITS_MAP_Q_DEREFERENCE_TILE: u32 = 4;
/// `GetZ(x, y)`, as float bits.
pub const EE_UNITS_MAP_Q_Z_BITS: u32 = 5;

/// One of the mesh's inline members (`EE_UNITS_MAP_Q_*`), as GETerrainMesh.h forwards it.
pub fn ee_units_map_mesh_q(map: u64, what: u32, x: u32, y: u32) -> i64 {
    let m = mesh(map);
    // SAFETY: a live map's mesh, the coordinates as the C++ statement passed them
    unsafe {
        match what {
            EE_UNITS_MAP_Q_SPACE_MAP => i64::from(ee_ge_tm_get(m, EeGeTmVal::SpaceTileCount) > 0),
            EE_UNITS_MAP_Q_VALID_TILE => i64::from(ee_ge_tm_is_valid(m, x, y, true)),
            EE_UNITS_MAP_Q_SPACE_TILE => i64::from(ee_ge_tm_is_space_tile(m, x, y)),
            EE_UNITS_MAP_Q_REFERENCE_TILE => {
                ee_ge_tm_tile_edit(m, x, y, 0, 0);
                0
            }
            EE_UNITS_MAP_Q_DEREFERENCE_TILE => {
                ee_ge_tm_tile_edit(m, x, y, 1, 0);
                0
            }
            _ => i64::from((*ee_ge_tm_point(m, x, y)).z.to_bits()),
        }
    }
}

/// `mTerrainMesh->GetMeshZ(x, y)` (`EEMap::GetHeight` of the point).
pub fn ee_units_map_mesh_z(map: u64, x: f32, y: f32) -> f32 {
    // SAFETY: a live map's mesh
    unsafe { ee_ge_tm_mesh_z(mesh(map), x, y) }
}

/// `EEMap::GetGroundPoint(point, out)`.
pub fn ee_units_map_ground_point(map: u64, point: [f32; 3]) -> [f32; 3] {
    let p = super::map::mesh_ground_point(mesh(map), &Ge3DPoint::new(point[0], point[1], point[2]));
    [p.x, p.y, p.z]
}

/// `EEMap::GetClosestTile(point, x, y)`: the mesh's closest tile into the coordinates, and the map's tile there (0:
/// none).
pub fn ee_units_map_closest_tile(map: u64, point: [f32; 3]) -> (u64, i32, i32) {
    let m = if map == 0 { super::map::world_map() } else { map as usize };
    let (mut x, mut y) = (0i32, 0i32);
    // SAFETY: the caller's point and coordinates
    let tile = unsafe {
        ee_ge_tm_closest_tile_point(mesh(map), point.as_ptr().cast::<Ge3DPoint>(), &mut x, &mut y);
        super::map::map_tile(m, i64::from(x), i64::from(y)) as u64
    };
    (tile, x, y)
}

/// The map's `mTerrainMesh` (its `GETerrainMesh*`: the levelling's mesh handle).
pub fn ee_units_map_mesh_handle(map: u64) -> u64 {
    let m = if map == 0 { super::map::world_map() } else { map as usize };
    // SAFETY: a live map's record
    unsafe { crate::rts::map::map_ref(m).terrain_mesh_handle() as u64 }
}

/// `GETerrainMesh::GetZ(x, y)` of the mesh handle, or `SetZ(x, y, z)` (`set`; the answer is then `z`).
pub fn ee_units_mesh_handle_z(mesh: u64, x: u32, y: u32, set: bool, z: f32) -> f32 {
    // SAFETY: a live GETerrainMesh (no vtable: its one member is the pointer to its Rust object); the point exists
    unsafe {
        let m = *(mesh as usize as *const *mut EeGeTerrainMesh);
        if set {
            ee_ge_tm_point_edit(m, x, y, 0, 0, z);
            z
        } else {
            (*ee_ge_tm_point(m, x, y)).z
        }
    }
}

// ---- the world's managers the unit hosts asked (sim round 1): the calamity manager, the weather

/// `USingleton<EECalamityManager>::GetInstance()`'s `IsCalamityActive(class_enum)` (false before the manager exists:
/// a new manager has no calamity).
pub fn ee_units_g_calamity_active(class_enum: i32) -> bool {
    let m = super::calamity_objects::calamity_manager();
    m != 0 && super::calamity_objects::ee_gamecpp_calamity_is_active(m as *mut c_void, class_enum)
}

/// The manager's class of the enum (`ee_gamecpp_calamity_class_of`; NULL before the manager exists: a new manager has
/// no class).
pub fn ee_units_g_calamity_class(class_enum: u32) -> *mut c_void {
    let m = super::calamity_objects::calamity_manager();
    if m == 0 {
        return std::ptr::null_mut();
    }
    super::calamity_objects::ee_gamecpp_calamity_class_of(m as *mut c_void, class_enum)
}

/// The manager's class's `LoadMedia` (`load`) or `UnloadMedia` for the player (`ee_gamecpp_calamity_class_media`).
pub fn ee_units_g_calamity_media(player: *mut c_void, class_enum: u32, load: bool) {
    let m = super::calamity_objects::calamity_manager();
    if m != 0 {
        super::calamity_objects::ee_gamecpp_calamity_class_media(m as *mut c_void, player, class_enum, load);
    }
}

/// `EECalamityManager::GetInstance()->CreateCalamity(...)`.
#[allow(clippy::too_many_arguments)]
pub fn ee_units_g_calamity_create(
    kind: i32,
    class_enum: u32,
    caster_id: u32,
    target_id: u32,
    x: i32,
    y: i32,
    player: u32,
) -> bool {
    let m = super::calamity_objects::calamity_manager();
    m != 0
        && super::calamity_objects::ee_gamecpp_calamity_create(
            m as *mut c_void,
            kind,
            class_enum,
            caster_id,
            target_id,
            x,
            y,
            player,
        )
}

/// `gWorld.mEnvironmentManager`'s `IsInStorm(tile (x, y), false, true)`.
pub fn ee_units_g_in_storm(x: i32, y: i32) -> bool {
    let tile: [i32; 2] = [x, y];
    super::weather::ee_gamecpp_env_is_in_storm(
        super::records::g_fields().mEnvironmentManager as *mut c_void,
        tile.as_ptr().cast(),
        false,
        true,
    )
}
