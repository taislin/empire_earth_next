//! A map tile's game side in Rust (game core lane, round 9; was EETile.cpp): the building images' part of the
//! checksum, the load, the out-of-sync dump and the save, an image's removal, and the terrain type (deep and shallow
//! water from the tile's height and its corners). Each C++ call or member is a case of the lane B chain
//! (EEMiniMap.cpp's `EECore9OpB3`). The map's Rust calls these bodies directly (`ee_gamecpp_tile_*`; EETile's C++
//! forwards are gone since the scenario/RTS lane's round 4), and an image's removal from C++. The RTSTile part of the
//! checksum, load, dump and save is rts tile.rs', called directly.
//!
//! Simulation code (RUST_PLAN 2.1): the terrain type's comparisons are the C++'s.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_base::fs::{CppFile, FsFile};

use ee_sim::units::dop_calls::{ee_units_dop_call, EE_UNITS_DC_SAVE};

use super::{fwrite_bytes, P};
use crate::rts::tile as rts_tile;

/// The RTSTile base's bodies (rts tile.rs) over the FFI (a test build has no C++: its fake)
#[cfg(not(test))]
fn base<R>(f: impl FnOnce(&mut ee_base::shim::ShimFfi) -> R) -> R {
    f(&mut ee_base::shim::ShimFfi)
}
#[cfg(test)]
fn base<R>(f: impl FnOnce(&mut ee_base::shim::ShimFake) -> R) -> R {
    f(&mut ee_base::shim::ShimFake::default())
}

/// `kTerrainDeepWater`, `kTerrainShallowWater`, `kTerrainSpace` (static_assert'd in EEEffectHost.cpp and
/// EEMiniMap.cpp).
const TL_DEEP_WATER: i32 = 1;
const TL_SHALLOW_WATER: i32 = 10;
const TL_SPACE: i32 = 12;

/// The tile's building images.
fn images(tile: P) -> Vec<P> {
    super::map::tile_doppelgangers(tile).to_vec()
}

/// A building image's unit's id.
fn image_unit_id(d: P) -> u32 {
    // SAFETY: the unit's record
    crate::gamecpp::records::un_rts_mut(crate::gamecpp::records::dop::unit(d)).mUnitID
}

/// EETile::GetChecksum: the tile's base checksum plus the unit ids of its building images.
pub fn tile_checksum(t: P, players: u32) -> i32 {
    let mut sum: i32 = 0;
    for d in images(t) {
        sum = sum.wrapping_add(image_unit_id(d) as i32);
    }
    base(|c| rts_tile::checksum(c, t as usize, players)).wrapping_add(sum)
}

/// EETile::Load: the tile and its building images from the saved game; the image count's read result.
pub fn tile_load(t: P, major: u32, minor: u32, file: P, players: u32) -> i32 {
    base(|c| rts_tile::load(c, t as usize, file, players));
    let mut count: u32 = 0;
    let result = CppFile(file as *mut c_void).read_u32(&mut count) as i32;
    if result == 0 {
        for _ in 0..count {
            #[cfg(not(test))]
            let d = ee_sim::units::dm_body::game::ee_units_dm_body(
                ee_sim::units::dm_body::EE_UNITS_DM_DO_LOAD,
                file as *mut c_void,
                major as i64,
                minor as i64,
                0,
            ) as P;
            #[cfg(test)]
            let d: P = {
                let _ = (major, minor);
                0
            };
            if d != 0 {
                // SAFETY: live doppelganger and tile
                super::records::at_head_mut::<ee_sim::units::obj_fields::EeUnitsDopFields>(d, 0).mTile = t as *mut _;
            }
        }
    }
    result
}

/// EETile::Dump: the building images' unit ids, then the base state, to the out-of-sync dump.
pub fn tile_dump(t: P, file: P, players: u32) {
    for (i, d) in images(t).into_iter().enumerate() {
        let s = format!("Doppelganger {} has unit id of {}\n", i as u32, image_unit_id(d));
        fwrite_bytes(file, s.as_bytes());
    }
    base(|c| rts_tile::dump(c, t as usize, file, players));
}

/// EETile::RemoveDoppelganger: the image removed from the tile, if it is there.
pub fn ee_gamecpp_tile_remove_image(tile: *mut c_void, image: *mut c_void) {
    let t = tile as P;
    if let Some(i) = images(t).iter().position(|&d| d == image as P) {
        // SAFETY: live tile
        super::records::at_head_mut::<ee_sim::world::Tile>(t, 0).remove_doppelganger_at(i);
    }
}

/// EETile::Save: the tile and its valid building images that belong to it (or to none); the first error.
pub fn tile_save(t: P, file: P, players: u32) -> i32 {
    let mut result = base(|c| rts_tile::save(c, t as usize, file, players));
    if result == 0 {
        let kept: Vec<P> = images(t)
            .into_iter()
            .filter(|&d| {
                crate::gamecpp::records::dop::is_valid(d)
                    && (crate::gamecpp::records::dop::tile(d) == 0 || crate::gamecpp::records::dop::tile(d) == t as P)
            })
            .collect();
        result = CppFile(file as *mut c_void).write_i32(kept.len() as u32 as i32) as i32;
        if result == 0 {
            let mut j = 0;
            while j < kept.len() && result == 0 {
                // SAFETY: a live doppelganger and the open file
                let dop = kept[j] as *mut c_void;
                result = {
                    // SAFETY: the statement on the objects its body handed in (host contract, unverified: census-laundering.md)
                    unsafe {
                        ee_units_dop_call(
                            EE_UNITS_DC_SAVE,
                            dop,
                            core::ptr::with_exposed_provenance_mut::<c_void>(file),
                            0,
                            0,
                        )
                    }
                } as i32;
                j += 1;
            }
        }
    }
    result
}

/// EETile::SetTerrainType: the terrain type and the mesh's space flag; a tile below sea level becomes deep water when
/// deep, else shallow water unless three of its corners are dry.
pub fn tile_set_terrain_type(t: P, kind: i32, x: i32, y: i32, m: P) {
    let mut kind = kind;
    let terrain = super::rast::terrain_of_mut(m);
    terrain.set_is_space(x as u32, y as u32, kind == TL_SPACE);
    let height = super::map::tile_height(t) as f64;
    if height < 0.0 {
        if height < -(crate::rts::map::tile_size() as f64 * 0.75) {
            kind = TL_DEEP_WATER;
        } else {
            let mut count: i32 = 0;
            for (cx, cy) in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                if terrain.is_valid_point(cx as u32, cy as u32) && terrain.z(cx as u32, cy as u32) >= 0.0 {
                    count += 1;
                }
            }
            if count < 3 {
                kind = TL_SHALLOW_WATER;
            }
        }
    }
    super::map::tile_set_terrain_type(t, kind as i32);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terrain_kinds_are_the_tables() {
        assert_eq!((TL_DEEP_WATER, TL_SHALLOW_WATER, TL_SPACE), (1, 10, 12));
    }
}
