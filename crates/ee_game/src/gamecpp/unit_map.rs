//! The units' questions of a map and its terrain mesh (sim round 1): the unit hosts' cases that read
//! `gWorld.mMap->mTerrainMesh` or called `EEMap`'s geometry (EEComplexUnit.cpp, EEUnitAI.cpp, EEUnitClass.cpp,
//! EEFOFindNewTargetNearOldTarget.cpp) are answered from ee_sim (units host_fwd.rs) through these exports. `map` is
//! an `EEMap*`; 0 names the world's (`gWorld.mMap`).

use std::ffi::c_void;

use super::P;

use ee_base::math::types::Ge3DPoint;
use ee_sim::terrain::TerrainField;

/// The map's terrain (`mTerrainMesh`'s height field); the world's map for 0.
fn terrain<'a>(map: u64) -> &'a mut TerrainField {
    let m = if map == 0 { super::map::world_map() } else { map as usize };
    super::rast::terrain_of_mut(m)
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
    let t = terrain(map);
    match what {
        EE_UNITS_MAP_Q_SPACE_MAP => i64::from(t.is_space_map()),
        EE_UNITS_MAP_Q_VALID_TILE => i64::from(t.is_valid_tile(x, y)),
        EE_UNITS_MAP_Q_SPACE_TILE => i64::from(t.is_space_tile(x, y)),
        EE_UNITS_MAP_Q_REFERENCE_TILE => {
            t.reference_tile(x, y);
            0
        }
        EE_UNITS_MAP_Q_DEREFERENCE_TILE => {
            t.dereference_tile(x, y);
            0
        }
        _ => i64::from(t.z(x, y).to_bits()),
    }
}

/// `mTerrainMesh->GetMeshZ(x, y)` (`EEMap::GetHeight` of the point).
pub fn ee_units_map_mesh_z(map: u64, x: f32, y: f32) -> f32 {
    terrain(map).mesh_z(x, y)
}

/// `EEMap::GetGroundPoint(point, out)`.
pub fn ee_units_map_ground_point(map: u64, point: [f32; 3]) -> [f32; 3] {
    let p = super::map::terrain_ground_point(terrain(map), &Ge3DPoint::new(point[0], point[1], point[2]));
    [p.x, p.y, p.z]
}

/// `EEMap::GetClosestTile(point, x, y)`: the terrain's closest tile into the coordinates, and the map's tile there
/// (0: none).
pub fn ee_units_map_closest_tile(map: u64, point: [f32; 3]) -> (u64, i32, i32) {
    let m = if map == 0 { super::map::world_map() } else { map as usize };
    let (x, y) = terrain(map).closest_tile_to_point(Ge3DPoint::new(point[0], point[1], point[2]));
    (super::map::map_tile(m, i64::from(x), i64::from(y)) as u64, x, y)
}

/// The levelling's terrain handle (the C++'s `GETerrainMesh*`): the map's own handle, whose terrain the levelling
/// edits.
pub fn ee_units_map_mesh_handle(map: u64) -> u64 {
    if map == 0 {
        super::map::world_map() as u64
    } else {
        map
    }
}

/// `GETerrainMesh::GetZ(x, y)` of the levelling's handle, or `SetZ(x, y, z)` (`set`; the answer is then `z`).
pub fn ee_units_mesh_handle_z(map: u64, x: u32, y: u32, set: bool, z: f32) -> f32 {
    let t = super::rast::terrain_of_mut(map as usize);
    if set {
        t.set_z(x, y, z);
        z
    } else {
        t.z(x, y)
    }
}

// ---- the world's managers the unit hosts asked (sim round 1): the calamity manager, the weather

/// `USingleton<EECalamityManager>::GetInstance()`'s `IsCalamityActive(class_enum)` (false before the manager exists:
/// a new manager has no calamity).
pub fn ee_units_g_calamity_active(class_enum: i32) -> bool {
    let m = super::calamity_objects::calamity_manager();
    m != 0 && super::calamity_objects::calamity_is_active(m, class_enum)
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
        super::calamity_objects::calamity_class_media(m, player as P, class_enum, load);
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
