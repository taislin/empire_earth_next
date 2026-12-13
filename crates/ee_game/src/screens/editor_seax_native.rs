//! The statements of `ee_screenscpp_seax` (`Scenario Editor Actions/EESEARust.cpp`) that only read a Rust record or
//! call a Rust export, answered here (scenario/RTS round 5, fork G; were the C++ host's cases): the map's paints and
//! cliffs, the mini map's redraws, the ghosts, the units', classes' and players' members and the units' calls.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use crate::gamecpp::records::{cx, g_player, g_rts, g_world, rts, stats, uc, uc_at, un, world_current_player};
use crate::screens::editor_actions as a;
use crate::screens::editor_place as pl;
use crate::screens::editor_seax::*;
use crate::screens::editor_whole as w;
use ee_base::math::types::GeTransformation;
use ee_sim::units::cls_dispatch::{
    EE_UNITS_BODY_CREATE_UNIT, EE_UNITS_BODY_FLIES_OVER, EE_UNITS_BODY_IS_LAND_BUILDING,
};
use ee_sim::units::cu_body::{EE_UNITS_CU_DO_SET_ANIMATION, EE_UNITS_CU_DO_SET_BUILT};
use ee_sim::units::cu_cargo::{EE_UNITS_CU_DO_KILL_CARGO, EE_UNITS_CU_DO_LOAD_CARGO};
use ee_sim::units::player_lists::EE_UNITS_LISTS_PENDING;
use ee_sim::units::unit_calls::{EE_UNITS_VC_KILL, EE_UNITS_VC_LOAD_MEDIA};

/// cbindgen:ignore
mod sys {

    pub(crate) use crate::gamecpp::camera_io::ee_screenscpp_camera_set_location;
    pub(crate) use ee_render::gfx::ffi_manager::ee_gfx_manager_elevation_changed;
    pub(crate) use ee_sim::app::ghosts::ee_app_ghost_count;
    pub(crate) use ee_sim::units::cls_level_host::ee_units_lv_level_ground;
    pub(crate) use ee_sim::units::cu_body::game::ee_units_cu_body;
    pub(crate) use ee_sim::units::player_rest::game::ee_units_cloak_chain;
    pub(crate) use ee_sim::units::ucb_gate::game::ee_units_ucb_gate;
    pub(crate) use ee_sim::units::uck_dispatch::game::call as class_call;
    pub(crate) use ee_sim::units::ucn_noted::ee_units_ucn_facing;
    pub(crate) use ee_sim::units::unit_calls::game::ee_units_unit_call;
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_can_place_unit_on_tile;
}

/// `kUnitTypePathPoint`, `kUnitCategoryResource` (rust/sim/unit_ids.h)
const PATH_POINT: u32 = 223;
const CATEGORY_RESOURCE: u32 = 1;

static SEAX_RMAP: std::sync::Mutex<(Vec<usize>, [f32; 3])> = std::sync::Mutex::new((Vec::new(), [0.0; 3]));

/// A statement answered here, None for the C++'s. `i` and `f` the statement's integers and floats, `p` and `q` its
/// objects.
pub(crate) fn native(
    op: u32,
    p: usize,
    q: usize,
    t: Option<&mut GeTransformation>,
    integers: &[i32],
    f: &mut [f32],
) -> Option<isize> {
    const SEA: u32 = EE_SCREENS_SEAX_SEA;
    const SEW: u32 = EE_SCREENS_SEAX_SEW;
    const SEP: u32 = EE_SCREENS_SEAX_SEP;
    const SEU: u32 = EE_SCREENS_SEAX_SEU;
    const PAINT_RECT: u32 = SEA + a::EE_SCREENS_SEA_PAINT_RECT;
    const SEA_CLIFFS: u32 = SEA + a::EE_SCREENS_SEA_UPDATE_CLIFFS;
    const SEA_MM_RECT: u32 = SEA + a::EE_SCREENS_SEA_MINIMAP_RECT;
    const SEA_MM_REFRESH: u32 = SEA + a::EE_SCREENS_SEA_MINIMAP_REFRESH;
    const FLAT_CLIFFS: u32 = SEA + a::EE_SCREENS_SEA_REMOVE_FLAT_CLIFFS;
    const ROTATE: u32 = SEW + w::EE_SCREENS_SEW_OP_ROTATE;
    const PLAYER_COUNT: u32 = SEW + w::EE_SCREENS_SEW_OP_PLAYER_COUNT;
    const PAINT_TERRAIN: u32 = SEW + w::EE_SCREENS_SEW_OP_PAINT_TERRAIN;
    const SEW_CLIFFS: u32 = SEW + w::EE_SCREENS_SEW_OP_UPDATE_CLIFFS;
    const LOCAL_PLAYER: u32 = SEW + w::EE_SCREENS_SEW_OP_LOCAL_PLAYER;
    const SEP_GHOSTS: u32 = SEP + pl::EE_SCREENS_SEP_GHOST_COUNT;
    const SEP_PITCHES: u32 = SEP + pl::EE_SCREENS_SEP_PITCHES;
    const CLEAR_GHOSTS: u32 = SEP + pl::EE_SCREENS_SEP_CLEAR_GHOSTS;
    const HAS_COMPLEX: u32 = SEU + a::EE_SCREENS_SEU_HAS_COMPLEX;
    const TURNS: u32 = SEU + a::EE_SCREENS_SEU_TURNS;
    const SEU_PATH_POINT: u32 = SEU + a::EE_SCREENS_SEU_PATH_POINT;
    const OFF_MAP: u32 = SEU + a::EE_SCREENS_SEU_OFF_MAP;
    const ON_TILE: u32 = SEU + a::EE_SCREENS_SEU_ON_TILE;
    const SEU_PLAYER: u32 = SEU + a::EE_SCREENS_SEU_PLAYER;
    const CARGO_COUNT: u32 = SEU + a::EE_SCREENS_SEU_CARGO_COUNT;
    const KILL_CARGO: u32 = SEU + a::EE_SCREENS_SEU_KILL_CARGO;
    const CARGO: u32 = SEU + a::EE_SCREENS_SEU_CARGO;
    const SEU_UNIT: u32 = SEU + a::EE_SCREENS_SEU_UNIT;
    const SEA_TIME: u32 = SEA + a::EE_SCREENS_SEA_TIME;
    const PREPARE_SAVE: u32 = SEW + w::EE_SCREENS_SEW_OP_PREPARE_SAVE;
    const DEFAULT_TERRAIN: u32 = SEW + w::EE_SCREENS_SEW_OP_DEFAULT_TERRAIN;
    const SEU_PLAYER_UNIT: u32 = SEU + a::EE_SCREENS_SEU_PLAYER_UNIT;
    const SEA_TILE: u32 = SEA + a::EE_SCREENS_SEA_TILE;
    const SEP_TERRAIN_PITCH: u32 = SEP + pl::EE_SCREENS_SEP_TERRAIN_PITCH;
    const POINT: u32 = SEW + w::EE_SCREENS_SEW_OP_POINT;
    const TILE: u32 = SEW + w::EE_SCREENS_SEW_OP_TILE;
    const GET_Z: u32 = SEW + w::EE_SCREENS_SEW_OP_GET_Z;
    const SET_Z: u32 = SEW + w::EE_SCREENS_SEW_OP_SET_Z;
    const NORMAL: u32 = SEW + w::EE_SCREENS_SEW_OP_NORMAL;
    const SHORELINES: u32 = SEW + w::EE_SCREENS_SEW_OP_SHORELINES;
    const WATER_COLOR: u32 = SEW + w::EE_SCREENS_SEW_OP_WATER_COLOR;
    const SEA_ELEV: u32 = SEA + a::EE_SCREENS_SEA_ELEVATION_CHANGED;
    const SEW_CAM: u32 = SEW + w::EE_SCREENS_SEW_OP_CAMERA;
    const SEP_LEVEL: u32 = SEP + pl::EE_SCREENS_SEP_LEVEL;
    let i = |k: usize| integers[k];
    // the C++'s (long)i[k] (and its conversion to unsigned long)
    let l = |k: usize| i(k) as i32;
    let u = |k: usize| i(k) as i32 as u32;
    let map = || g_rts().mMap as *mut c_void;
    let pv = p as *mut c_void;
    let n = core::ptr::null_mut();
    // `EEUnitClass::IsLandBuilding()` (its class body)
    let land = |class: usize| sys::class_call(EE_UNITS_BODY_IS_LAND_BUILDING, [class as u64, 0, 0], [0, 0], None) != 0;
    // `gWorld.mMap->mTerrainMesh`'s Rust object, `gWorld.mMap->GetTile(x, y)` (0 off the map)
    let terrain = || crate::gamecpp::rast::terrain_of_mut(crate::gamecpp::map::world_map());
    let tile = |x: i32, y: i32| crate::gamecpp::map::map_tile(map() as usize, x as i64, y as i64);
    let qv = q as *mut c_void;
    use crate::gamecpp::map::editor_tile_at;
    Some(match op {
        PAINT_RECT => {
            crate::gamecpp::map_more::ee_gamecpp_mx_paint_rect(map(), l(0), l(1), l(2), l(3), l(4), l(5));
            0
        }
        SEA_CLIFFS | SEW_CLIFFS => {
            crate::gamecpp::map_more::ee_gamecpp_mx_update_cliffs(map(), l(0), l(1), l(2), l(3));
            0
        }
        FLAT_CLIFFS => {
            crate::gamecpp::map_more::ee_gamecpp_mx_remove_flat_cliffs(map(), u(0), u(1), u(2), u(3));
            0
        }
        PAINT_TERRAIN => {
            crate::gamecpp::map_more::ee_gamecpp_mx_paint(map(), l(0), l(1), l(2));
            0
        }
        SEA_MM_RECT => {
            crate::gamecpp::minimap::ee_gamecpp_minimap_redraw_rect(l(0), l(1), l(2), l(3));
            0
        }
        SEA_MM_REFRESH | EE_SCREENS_SEAX_MINIMAP_REFRESH => {
            crate::gamecpp::minimap::ee_gamecpp_minimap_refresh();
            0
        }
        EE_SCREENS_SEAX_MINIMAP_SET_MAP => {
            crate::gamecpp::minimap::ee_gamecpp_minimap_set_map(map() as usize);
            0
        }
        EE_SCREENS_SEAX_MINIMAP_REDRAW_ALL => {
            crate::gamecpp::minimap::ee_gamecpp_minimap_redraw_all();
            0
        }
        EE_SCREENS_SEAX_MINIMAP_REDRAW => {
            crate::gamecpp::minimap::ee_gamecpp_minimap_redraw();
            0
        }
        ROTATE => {
            crate::screens::editor_actions_ffi::ee_screens_seu_rotate(f[0]);
            0
        }
        PLAYER_COUNT => g_rts().mNumPlayers as i32 as isize,
        LOCAL_PLAYER => crate::gamecpp::player_id(world_current_player(g_world())) as i32 as isize,
        SEP_GHOSTS | EE_SCREENS_SEAX_GHOST_COUNT => sys::ee_app_ghost_count() as u32 as isize,
        // the ghost crosses the answer as its id (`to_raw`, 0 past the end)
        EE_SCREENS_SEAX_GHOST => ee_sim::app::ghosts::at(i(0) as usize).map_or(0, |g| g.to_raw() as isize),
        CLEAR_GHOSTS => {
            crate::gamecpp::world::ee_gamecpp_world_clear_ghosts(g_world() as *mut c_void);
            0
        }
        SEP_PITCHES => uc(uc_at(i(0) as usize)).mPitchesWithTerrain as isize,
        HAS_COMPLEX => un(p).mComplexUnit.is_some() as isize,
        TURNS => (uc(crate::gamecpp::records::unit_class(p)).mAngularAcceleration > 0.0) as isize,
        SEU_PATH_POINT | EE_SCREENS_SEAX_UNIT_PATH_POINT => {
            (uc(crate::gamecpp::records::unit_class(p)).mUnitType == PATH_POINT) as isize
        }
        EE_SCREENS_SEAX_UNIT_RESOURCE => {
            (uc(crate::gamecpp::records::unit_class(p)).mCategory == CATEGORY_RESOURCE) as isize
        }
        OFF_MAP => (rts(p).mTileX == -10000 && rts(p).mTileY == -10000) as isize,
        ON_TILE | EE_SCREENS_SEAX_UNIT_ON_TILE => rts(p).mTileNode.is_some() as isize,
        SEU_PLAYER | EE_SCREENS_SEAX_UNIT_PLAYER => crate::gamecpp::records::unit_player(p) as isize,
        EE_SCREENS_SEAX_COMPLEX_PLAYER_IS => (crate::gamecpp::records::unit_player(p) == q) as isize,
        CARGO_COUNT => cx(p).mCargo.len() as u32 as isize,
        CARGO => crate::gamecpp::records::unit_handle_opt(cx(p).mCargo[q as u32 as usize]) as isize,
        KILL_CARGO => {
            sys::ee_units_cu_body(EE_UNITS_CU_DO_KILL_CARGO, pv, 0, 0, 0);
            0
        }
        EE_SCREENS_SEAX_UNIT_KILL | EE_SCREENS_SEAX_COMPLEX_KILL => {
            sys::ee_units_unit_call(EE_UNITS_VC_KILL, pv, 0, 0, 0, 0);
            0
        }
        EE_SCREENS_SEAX_UNIT_PLAYER_KILL => {
            crate::rts::units::ffi::ee_rts_player_kill_unit(
                std::ptr::with_exposed_provenance_mut(crate::gamecpp::records::unit_player(p)),
                pv,
                false,
            );
            0
        }
        EE_SCREENS_SEAX_PLAYER_KILL_COMPLEX => {
            crate::rts::units::ffi::ee_rts_player_kill_unit(pv, qv, false);
            0
        }
        EE_SCREENS_SEAX_PLANT_CAN_PLACE => {
            sys::ee_units_uu_can_place_unit_on_tile(g_player(0) as u64, 0, i(0), i(1), i(2), 0, 0, None) as isize
        }
        EE_SCREENS_SEAX_PLANT_CREATE => {
            let player = crate::gamecpp::player_id(g_player(0));
            let xy = i(1) as u32 as i64 | ((i(2) as u32 as u64) << 32) as i64;
            let class = uc_at(i(0) as usize) as u64;
            sys::class_call(EE_UNITS_BODY_CREATE_UNIT, [class, 0, 0], [xy, player * 2], None);
            0
        }
        EE_SCREENS_SEAX_PAUSE_POST => {
            crate::gamecpp::globals::graphics_post_pause();
            0
        }
        EE_SCREENS_SEAX_WORLD_RESET => {
            crate::gamecpp::world::ee_gamecpp_world_reset(g_world() as *mut c_void);
            0
        }
        EE_SCREENS_SEAX_PLAYER => g_player(i(0) as usize) as isize,
        EE_SCREENS_SEAX_PLAYER_HUMAN => {
            (ee_sim::units::player_kind::kind_of(p as u64) == ee_sim::units::player_kind::EeUnitsPlayerKindTag::Human)
                as isize
        }
        EE_SCREENS_SEAX_PLAYER_PENDING_COUNT => ee_sim::units::player_lists::with_player_lists(p as u64, |l| {
            ee_sim::units::player_lists::ee_units_lists_len(l, EE_UNITS_LISTS_PENDING)
        })
        .unwrap_or(0) as u32 as isize,
        EE_SCREENS_SEAX_PENDING => crate::rts::units::ffi::ee_rts_player_pending_unit(pv, i(0) as u32) as isize,
        EE_SCREENS_SEAX_ADD_UNIT_ENTRY => {
            let unit = crate::rts::units::ffi::ee_rts_player_pending_unit(pv, i(0) as u32);
            crate::rts::world::ffi::ee_rts_world_add_unit_entry(g_world() as *mut c_void, unit, core::ptr::null_mut());
            0
        }
        EE_SCREENS_SEAX_UNIT_LOAD_MEDIA => {
            let complex = rts(p).mObjectKind.mValue == ee_sim::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            let foundation = complex && cx(p).mIsFoundation;
            sys::ee_units_unit_call(EE_UNITS_VC_LOAD_MEDIA, pv, foundation as i64, 0, 0, 0);
            0
        }
        EE_SCREENS_SEAX_CLASS => uc_at(i(0) as usize) as isize,
        EE_SCREENS_SEAX_CLASS_FLIES => {
            (sys::class_call(EE_UNITS_BODY_FLIES_OVER, [p as u64, 0, 0], [0, 0], None) != 0) as isize
        }
        EE_SCREENS_SEAX_CLASS_CRUISE => {
            f[0] = uc(p).mCruiseAltitude;
            0
        }
        EE_SCREENS_SEAX_UNIT_TRANSPORTS => (uc(crate::gamecpp::records::unit_class(p)).mTransportCapacity > 0) as isize,
        EE_SCREENS_SEAX_COMPLEX_ROOM_FOR => (cx(p).mCargoRoom >= uc(q).mWeight) as isize,
        EE_SCREENS_SEAX_CLASS_CAN_ENTER => {
            let Some(other) = crate::gamecpp::records::try_with_unit_class(q, |class| class.fields) else {
                return Some(0);
            };
            crate::gamecpp::records::try_with_class(p, |class| {
                (ee_sim::units::cls_answers::ee_units_cls_can_enter(&class.fields, &other) != 0) as isize
            })
            .unwrap_or(0)
        }
        EE_SCREENS_SEAX_CREATE_AT_WORLD => {
            let mat = g_rts().mTransformation.m;
            ee_sim::units::uck_dispatch::game::create_unit_at(p as u64, 0, Some(mat), i(0) as i64, 0) as isize
        }
        EE_SCREENS_SEAX_UNIT_CLOAKABLE | EE_SCREENS_SEAX_UNIT_CLOAKED => {
            let which = (op == EE_SCREENS_SEAX_UNIT_CLOAKED) as u32;
            sys::ee_units_cloak_chain(crate::gamecpp::records::complex_of(p) as u64, which, true);
            0
        }
        EE_SCREENS_SEAX_UNIT_UPDATE_TILE => {
            crate::rts::units::ffi::ee_rts_unit_update_tile(pv, map());
            0
        }
        EE_SCREENS_SEAX_UNIT_SET_BUILT => {
            sys::ee_units_cu_body(EE_UNITS_CU_DO_SET_BUILT, crate::gamecpp::records::complex_ptr(p), 1, 0, 1);
            0
        }
        EE_SCREENS_SEAX_UNIT_SET_ANIMATION => {
            let animation = i(0) as i32 as i64;
            sys::ee_units_cu_body(
                EE_UNITS_CU_DO_SET_ANIMATION,
                crate::gamecpp::records::complex_ptr(p),
                animation,
                -1,
                0,
            );
            0
        }
        EE_SCREENS_SEAX_UNIT_POWERED => (stats(ee_sim::ids::StatsHandle::opt_raw(un(p).mStats)).mPower > 0) as isize,
        EE_SCREENS_SEAX_COMPLEX_LOAD_UNIT | EE_SCREENS_SEAX_COMPLEX_LOAD_COMPLEX => {
            sys::ee_units_cu_body(EE_UNITS_CU_DO_LOAD_CARGO, pv, crate::gamecpp::records::complex_of(q) as i64, 0, 0);
            0
        }
        EE_SCREENS_SEAX_UNIT_CLASS | EE_SCREENS_SEAX_COMPLEX_CLASS => crate::gamecpp::records::unit_class(p) as isize,
        EE_SCREENS_SEAX_LEVEL_GROUND => {
            // the levelling's terrain handle: the map's
            let mesh = map() as u64;
            let (x, y) = (rts(p).mTileX as i64 as u64, rts(p).mTileY as i64 as u64);
            sys::ee_units_lv_level_ground(crate::gamecpp::records::unit_class(p) as u64, mesh, x, y, &mut f[0]);
            0
        }
        // the terrain mesh's statements (GETerrainMesh's inline members over its Rust object)
        POINT | EE_SCREENS_SEAX_MESH_VALID_POINT => terrain().is_valid_point(u(0), u(1)) as isize,
        TILE => terrain().is_valid_tile(u(0), u(1)) as isize,
        GET_Z | EE_SCREENS_SEAX_MESH_Z => {
            f[0] = terrain().z(u(0), u(1));
            0
        }
        SET_Z => {
            terrain().set_z(u(0), u(1), f[0]);
            0
        }
        NORMAL => {
            terrain().compute_vertex_normal(u(0), u(1));
            0
        }
        SHORELINES => {
            terrain().compute_shorelines(u(0), u(1));
            0
        }
        WATER_COLOR => {
            terrain().set_water_color_set(u(0), u(1));
            0
        }
        EE_SCREENS_SEAX_MESH_SET_WATER => {
            terrain().set_is_water(u(0), u(1), i(2) != 0);
            0
        }
        // the map's tiles and their unit lists
        SEA_TILE => (tile(i(0), i(1)) != 0) as isize,
        EE_SCREENS_SEAX_TILE_HEIGHT => {
            let Some(z) = editor_tile_at(i(0), i(1), |tile| tile.height()) else { return Some(0) };
            f[0] = z;
            1
        }
        EE_SCREENS_SEAX_TILE_SET_HEIGHT => {
            editor_tile_at(i(0), i(1), |tile| tile.set_height(f[0]));
            0
        }
        SEP_TERRAIN_PITCH => {
            f[0] = crate::gamecpp::map::ee_gamecpp_map_terrain_pitch(map(), t.expect("terrain pitch transformation"));
            0
        }
        // `gWorld.GetUnit(id)`, `gWorld.GetPlayer(p)->GetUnit(id)`
        SEU_UNIT => crate::rts::world::g_world_unit(q as u32) as isize,
        EE_SCREENS_SEAX_UNIT_BY_ID => crate::rts::world::g_world_unit(i(0) as u32 as u32) as isize,
        SEU_PLAYER_UNIT => {
            let player = crate::gamecpp::records::g_player(p as i32 as u32 as usize);
            crate::rts::units::ffi::ee_rts_player_unit(player as *mut c_void, q as u32) as isize
        }
        // `gWorld.mMap->PrepareSave()`
        PREPARE_SAVE => {
            crate::gamecpp::map::ee_gamecpp_map_sight_pass(map(), 2, n);
            0
        }
        SEA_TIME => ee_base::time::ee_time_get() as i32 as isize,
        DEFAULT_TERRAIN => crate::gamecpp::globals::get!(gDefaultTerrain) as isize,
        EE_SCREENS_SEAX_FOLLOW_529066 => {
            crate::gamecpp::globals::set!(gB529066, false);
            0
        }
        EE_SCREENS_SEAX_CAMERA_FOLLOWING => {
            crate::gamecpp::globals::set!(gCameraFollowing, false);
            0
        }
        EE_SCREENS_SEAX_FOLLOW_529068 => {
            crate::gamecpp::globals::set!(gB529068, false);
            0
        }
        // `SetResourceAmount(0)` (it writes only a changed value: the same)
        EE_SCREENS_SEAX_UNIT_EMPTY => {
            un(p).mResourceAmount = 0;
            0
        }
        EE_SCREENS_SEAX_CLASS_SMALL => (uc(p).mTileSize <= 1 && !land(p)) as isize,
        EE_SCREENS_SEAX_CLASS_LAND_BUILDING => land(p) as isize,
        EE_SCREENS_SEAX_UNIT_BUILT_LAND_BUILDING => {
            (land(crate::gamecpp::records::unit_class(p)) && cx(crate::gamecpp::records::complex_of(p)).mIsBuilt)
                as isize
        }
        EE_SCREENS_SEAX_COMPLEX_ATC_AIRPORT => {
            let class = crate::gamecpp::records::unit_class(p);
            (land(class) && uc(class).mAirTrafficType != 0) as isize
        }
        EE_SCREENS_SEAX_CREATE_AT => {
            let mat = t.map(|transform| transform.m);
            ee_sim::units::uck_dispatch::game::create_unit_at(p as u64, 0, mat, i(0) as i64, 0) as isize
        }
        EE_SCREENS_SEAX_PLAYERS_CLEAR => {
            SEAX_RMAP.lock().unwrap().0.clear();
            0
        }
        EE_SCREENS_SEAX_PLAYERS_PUSH => {
            SEAX_RMAP.lock().unwrap().0.push(g_player(i(0) as usize));
            0
        }
        EE_SCREENS_SEAX_POINT_ZERO => {
            SEAX_RMAP.lock().unwrap().1 = [0.0; 3];
            0
        }
        EE_SCREENS_SEAX_RANDOM_MAP => {
            let players = SEAX_RMAP.lock().unwrap().0.clone();
            let seed = crate::gamecpp::records::user_interface().seed();
            let gen = crate::gamecpp::with_world_read_lock(|| {
                ee_sim::rmap::object::generator_catalog().text(i(1) as u32, false)
            });
            let mut point = SEAX_RMAP.lock().unwrap().1;
            crate::gamecpp::rmap_host::create_random_map(
                i(2),
                &players,
                i(0) as u32,
                gen.as_bytes(),
                seed,
                map() as usize,
                &mut point,
            );
            SEAX_RMAP.lock().unwrap().1 = point;
            0
        }
        EE_SCREENS_SEAX_POINT_X => {
            f[0] = SEAX_RMAP.lock().unwrap().1[0];
            0
        }
        EE_SCREENS_SEAX_POINT_Y => {
            f[0] = SEAX_RMAP.lock().unwrap().1[1];
            0
        }
        EE_SCREENS_SEAX_POINT_Z => {
            f[0] = SEAX_RMAP.lock().unwrap().1[2];
            0
        }
        SEA_ELEV => {
            let rust = crate::gamecpp::fx_world::current();
            sys::ee_gfx_manager_elevation_changed(rust, l(0).into(), l(1).into(), l(2).into(), l(3).into());
            0
        }
        SEW_CAM => {
            sys::ee_screenscpp_camera_set_location(f[0], f[1], f[2], true, true);
            0
        }
        SEP_LEVEL => {
            let u = crate::rts::units::ee_rts_unit_resolve(i(0) as u32) as usize;
            let cls = crate::gamecpp::records::unit_class(crate::gamecpp::records::complex_of(u)) as u64;
            // the levelling's terrain handle: the map's
            let m = map() as u64;
            sys::ee_units_lv_level_ground(cls, m, i(1) as u64, i(2) as u64, &mut f[0]);
            0
        }
        EE_SCREENS_SEAX_SLEEP => {
            ee_base::plat_core::time::PlatSleep(1);
            0
        }
        EE_SCREENS_SEAX_GRAPHICS_RELEASE_SCENE => {
            crate::gamecpp::scenario_host::graphics_post(0x504, 0);
            0
        }
        EE_SCREENS_SEAX_GRAPHICS_INITIALISE_SCENE => {
            crate::gamecpp::scenario_host::graphics_post(0x503, 0);
            0
        }
        EE_SCREENS_SEAX_GRAPHICS_RESUME => {
            crate::rts::graphics::request_pause(false);
            0
        }
        EE_SCREENS_SEAX_GHOST_ENTER => {
            crate::gamecpp::ghost_lock(true);
            0
        }
        EE_SCREENS_SEAX_GHOST_LEAVE => {
            crate::gamecpp::ghost_lock(false);
            0
        }
        EE_SCREENS_SEAX_BUILD_GATE => {
            let xy0 = ((i(0) as i32 as u32) as i64) | (((i(1) as i32 as u32) as u64 as i64) << 32);
            let xy1 = ((i(3) as i32 as u32) as i64) | (((i(4) as i32 as u32) as u64 as i64) << 32);
            sys::ee_units_ucb_gate(
                ee_sim::units::ucb_gate::EE_UNITS_UCB_DO_BUILD_GATE,
                (0, 0),
                (i(2) as i32 as u64, xy0, xy1),
                0.0,
                None,
            );
            0
        }
        EE_SCREENS_SEAX_SEP_UNIT | EE_SCREENS_SEAX_SEP_COMPLEX => {
            crate::rts::units::ee_rts_unit_resolve(i(0) as u32) as isize
        }
        EE_SCREENS_SEAX_FACING_QUARTER => {
            let r = rts(p);
            sys::ee_units_ucn_facing(2, r.mTileX as i32, r.mTileY as i32) as isize
        }
        EE_SCREENS_SEAX_EVENT_POST => {
            crate::screens::ui_objects::ui_post_event(p);
            0
        }
        EE_SCREENS_SEAX_MAP_VERIFY => {
            if p == 0 {
                ee_base::error::verify("EESEARust.cpp", 249, "static_cast<EEMap*>(p)");
            }
            0
        }
        _ => return crate::screens::editor_seax_more::more(op, p, q, integers),
    })
}
