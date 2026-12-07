//! The random map's host (sim round 1 + round 2; was `Random Map/EERandomMap.cpp`, now deleted): ee_sim's
//! `rmap/object.rs` asks [`answer`] for every [`EeRmapCpp`] operation. Each answer is the C++ statement's, with its
//! conversions (a float as its bits).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::{c_char, c_void};

use ee_base::fs::spec::{EeFsString, TempSpec};
use ee_base::ustring::{ee_ustring_startup_path, EeUStringObj};
use ee_sim::rmap::object::EeRmapCpp as O;
use ee_sim::rmap::rmv::EeRmapScriptBytes;
use ee_sim::units::cu_body::EE_UNITS_CU_DO_SET_BUILT;

use super::db_media::{self, EeGameCliff, EeGameTerrain};
use super::map_more as mx;
use super::records as rec;

/// `ee_sim`'s exports that are absent from its test build
/// cbindgen:ignore
#[cfg(not(test))]
mod sys {

    pub(crate) use ee_sim::units::cu_body::game::ee_units_cu_body;
    pub(crate) use ee_sim::units::uc_create::game::ee_units_uc_create_at;
}
#[cfg(not(test))]
use sys::{ee_units_cu_body, ee_units_uc_create_at};
#[cfg(test)]
fn ee_units_uc_create_at(
    _: *mut c_void,
    _: *mut c_void,
    _: f32,
    _: f32,
    _: u32,
    _: u32,
    _: *mut c_void,
    _: f32,
) -> *mut c_void {
    unreachable!("ee_units_uc_create_at: no game in the tests")
}
#[cfg(test)]
fn ee_units_cu_body(_: i32, _: *mut c_void, _: i64, _: i64, _: i64) -> i64 {
    unreachable!("ee_units_cu_body: no game in the tests")
}

/// The world a random map is made in (`EERMWorld`, `rmap_host`'s `p`): `map` is first.
#[repr(C)]
struct RmapWorld {
    map: usize,
    players_ptr: *const usize,
    players_len: usize,
}

/// `EERMFind`: the generator list's script search (`Data\Random Map Scripts\*.rmv`).
struct RmapFind {
    directory: TempSpec,
    file: TempSpec,
}

fn startup(directory: bool) -> *const EeFsString {
    ee_ustring_startup_path(directory) as *const EeFsString
}

fn push_bytes(sink: i64, bytes: &[u8]) {
    // SAFETY: `sink` is the live `EeRmapScriptBytes` of `object.rs::text`
    unsafe { (*(sink as *mut EeRmapScriptBytes)).push(bytes) };
}

fn push_ustring_obj(sink: i64, s: &EeUStringObj) {
    if let Some(r) = s.as_record() {
        if !r.string.is_null() {
            push_bytes(sink, r.text_bytes());
        }
    }
}

/// `UMFloorUnsigned(v)`: floor under round-to-nearest (`floorf` for non-negative values).
fn floor_unsigned(v: f32) -> u32 {
    let mut r = v.round_ties_even() as u32;
    if (r as f32) > v {
        r = r.wrapping_sub(1);
    }
    r
}

/// `EERandomMap::CreateRandomMap` for `options`, `players`, `local_index`, `generator`, `seed`, `map`.
pub(crate) fn create_random_map(
    options: usize,
    players: &[usize],
    local_index: u32,
    generator: *const c_char,
    seed: u32,
    map: usize,
    out_location: &mut [f32; 3],
) -> i32 {
    let mut world = RmapWorld { map, players_ptr: players.as_ptr(), players_len: players.len() };
    // SAFETY: live generator C string
    let generator_bytes = unsafe { std::ffi::CStr::from_ptr(generator) }.to_bytes();
    let world_arg = ee_sim::rmap::object::World { context: core::ptr::from_mut(&mut world) as usize, map, options };
    ee_sim::rmap::object::create_random_map_by_name(world_arg, local_index, generator_bytes, seed, out_location)
}

/// The answer to the random map's operation `op` (`p` the world it makes the map in, an `RmapWorld*`, or the object
/// named; `a` the integers, `f` the floats).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn answer(op: O, p: usize, a: &[i64; 6], f: &[f32; 4]) -> Option<i64> {
    // SAFETY (the three): the live world of the try (`W->mMap`), the map's record and its mesh's Rust object
    let world = || unsafe { &*(p as *const RmapWorld) };
    let map = || world().map;
    let rts = || &*super::map::rts(map());
    let terrain = || super::rast::terrain_of_mut(map());
    let (x, y) = (a[0] as u32, a[1] as u32);
    // SAFETY: each arm is the C++ statement's call on the live object
    unsafe {
        Some(match op {
            O::PlayerCount => world().players_len as i64,
            O::Player => *world().players_ptr.add(a[0] as usize) as i64,
            O::PlayerId => {
                if p == 0 {
                    0
                } else {
                    super::message::prts(p).mPlayerID as i64
                }
            }
            O::PlayerEnemy => {
                if p == 0 {
                    0
                } else {
                    super::message::psaved(p).mEnemies.get(a[0] as usize).copied().unwrap_or(0) as i64
                }
            }
            O::PlayerMaxStartingCitizens => {
                if p == 0 {
                    0
                } else {
                    super::message::pfields(p).mMaxStartingCitizens as i64
                }
            }
            O::RuleMapSizeCount => ee_data::ffi::game_rules().game_options.map_sizes.len() as i64,
            O::RuleMapSizeTiles => ee_data::ffi::game_rules().game_options.map_sizes[a[0] as usize].tiles as i32 as i64,
            O::RuleMapSizeScript => {
                ee_data::ffi::game_rules().game_options.map_sizes[a[0] as usize].script_size as i32 as i64
            }
            O::MapTileCount => super::map::map_tile_count(map()) as i64,
            // `EEMap::IsEdgeTile((long)a0, (long)a1)`
            O::MapIsEdgeTile => {
                let (x, y, r) = (a[0] as i32, a[1] as i32, rts());
                let sum = x.wrapping_add(y);
                (sum == r.mL195608
                    || y.wrapping_sub(x) == r.mL195610
                    || sum == r.mL19560C
                    || x.wrapping_sub(y) == r.mL195610) as i64
            }
            O::MapPaintTerrain => {
                mx::ee_gamecpp_mx_paint(map() as *mut c_void, a[0] as i32, a[1] as i32, a[2] as i32);
                0
            }
            O::MapSetCliffTexture => {
                mx::ee_gamecpp_mx_set_cliff_texture(map() as *mut c_void, a[0] as i32);
                0
            }
            O::MapUpdateCliffs => {
                let size = rts().mSize;
                mx::ee_gamecpp_mx_update_cliffs(map() as *mut c_void, 0, size, 0, size);
                0
            }
            O::MapRaisedCorners => mx::ee_gamecpp_map_raised_corners(map() as *mut c_void, x, y) as i64,
            O::MeshSetZ => {
                terrain().set_z(x, y, f[0]);
                0
            }
            O::MeshValidPoint => terrain().is_valid_point(x, y) as i64,
            O::MeshValidTile => terrain().is_valid_tile(x, y) as i64,
            O::MeshWaterColorSet => {
                terrain().set_water_color_set(x, y);
                0
            }
            O::MeshVertexNormal => {
                terrain().compute_vertex_normal(x, y);
                0
            }
            O::MeshSetIsWater => {
                terrain().set_is_water(x, y, a[2] != 0);
                0
            }
            O::MeshShorelines => {
                terrain().compute_shorelines(x, y);
                0
            }
            // the float answers (`ee_rmap_cpp_f`'s), as their bits
            O::MapTileUnit => rts().mF1955F4.to_bits() as i64,
            O::MeshZ => terrain().z(x, y).to_bits() as i64,
            O::ClassName => {
                // SAFETY: live `UnitClass` whose `name_rec_addr` holds an `EeUStringObj`
                let name_obj = &*((*(p as *const ee_sim::world::UnitClass)).name_rec_addr() as *const EeUStringObj);
                push_ustring_obj(a[0], name_obj);
                0
            }
            O::ClassIsLandCitizen => {
                let kinds = ee_sim::units::kinds::class_kinds_of(rec::uc(p).mCategory as u32);
                ((kinds & ee_sim::records::EE_CLASS_KIND_LAND_CITIZEN) != 0) as i64
            }
            O::ClassCreateAtPoint => ee_units_uc_create_at(
                p as *mut c_void,
                a[0] as *mut c_void,
                f[0],
                f[1],
                floor_unsigned(f[0]),
                floor_unsigned(f[1]),
                a[1] as *mut c_void,
                f[2],
            ) as i64,
            O::ClassCreateAtTile => {
                let (tx, ty) = (a[1] as i32 as u32, a[2] as i32 as u32);
                ee_units_uc_create_at(
                    p as *mut c_void,
                    a[0] as *mut c_void,
                    (tx as f32) + 0.5,
                    (ty as f32) + 0.5,
                    tx as u32,
                    ty as u32,
                    a[3] as *mut c_void,
                    f[0],
                ) as i64
            }
            O::TerrainCount => db_media::terrains_len() as i64,
            O::Terrain => db_media::terrain_get(a[0] as u32 as i32) as i64,
            O::TerrainName => {
                push_ustring_obj(a[0], &(*(p as *const EeGameTerrain)).members.mName);
                0
            }
            O::TerrainUnitCount => (*(p as *const EeGameTerrain)).members.mUnitClassCount as i64,
            O::TerrainUnitClass => {
                *(*(p as *const EeGameTerrain)).members.mUnitClasses.add(a[0] as u32 as usize) as i64
            }
            O::CliffCount => db_media::cliff_count() as i64,
            O::Cliff => db_media::cliff_get(a[0] as u32) as i64,
            O::CliffName => {
                push_ustring_obj(a[0], &(*(p as *const EeGameCliff)).members.mName);
                0
            }
            O::CxSetBuilt => {
                ee_units_cu_body(
                    EE_UNITS_CU_DO_SET_BUILT,
                    p as *mut c_void,
                    a[0] as i32 as i64,
                    a[1] as i32 as i64,
                    a[2] as i32 as i64,
                );
                0
            }
            O::CxAnimation => rec::cx(p).mAnimation as u32 as i64,
            O::ScriptDirectory => {
                let mut path = (*startup(false)).bytes().to_vec();
                path.extend_from_slice((*startup(true)).bytes());
                path.extend_from_slice(b"Data\\Random Map Scripts\\");
                push_bytes(a[0], &path);
                0
            }
            O::DebugOut => {
                let bytes = core::ffi::CStr::from_ptr(a[0] as *const c_char).to_bytes();
                ee_base::error::debug_out(bytes);
                0
            }
            O::FindNew => {
                let mut directory = TempSpec::startup();
                let file = TempSpec::startup();
                let (vol, dir) = (&*startup(false), &*startup(true));
                directory.0.volume.assign(vol);
                let mut d = dir.bytes().to_vec();
                d.extend_from_slice(b"Data\\Random Map Scripts\\");
                directory.0.directory.assign_bytes(&d);
                Box::into_raw(Box::new(RmapFind { directory, file })) as i64
            }
            O::FindDelete => {
                drop(Box::from_raw(p as *mut RmapFind));
                0
            }
            O::FindFirst => {
                let (find, vol, dir) = (&mut *(p as *mut RmapFind), &*startup(false), &*startup(true));
                find.directory.0.first_file(c"*.rmv", &mut find.file.0, vol, dir) as i64
            }
            O::FindNext => {
                let find = &mut *(p as *mut RmapFind);
                find.directory.0.next_file(&mut find.file.0) as i64
            }
            O::FindName => {
                let find = &*(p as *const RmapFind);
                push_bytes(a[0], find.file.0.file.bytes());
                0
            }
            O::FindPath => {
                let find = &*(p as *const RmapFind);
                let mut path = find.file.0.volume.bytes().to_vec();
                path.extend_from_slice(find.file.0.directory.bytes());
                path.extend_from_slice(find.file.0.file.bytes());
                push_bytes(a[0], &path);
                0
            }
            O::ResourceString => {
                let w = super::wstr::WStr::new();
                let res = super::wstr::resource(w.0, a[1] as u32 as i64);
                let bytes = super::wstr::bytes(w.0);
                push_bytes(a[0], &bytes);
                res
            }
            O::Verify => {
                if a[0] == 0 {
                    ee_base::error::verify("EERandomMap.cpp", a[1] as i32 as u32, "a[0] != 0");
                }
                0
            }
        })
    }
}
