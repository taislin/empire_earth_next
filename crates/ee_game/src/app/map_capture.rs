//! TEST ONLY: the capture's map records (ee/EEAppCapture.h; tools/sim_capture.py app profile; was
//! EEAppCaptureWorld.cpp's `MapRectHash`, `EEAppMapScope` and `EEAppCaptureSight`), over the world views and the
//! map's terrain.
//!
//! - MAPC: one of EEMap's terrain edits entered from outside the map; when the outermost one returns, its kind and
//!   arguments and an FNV-1a of the map around its rectangle (the tiles' terrain types, the mesh's tiles, points and
//!   normals). Nested edits record nothing.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use std::cell::Cell;

use ee_sim::terrain::TerrainField;
use ee_sim::world::{Map, MapView};

#[cfg(test)]
use ee_sim::app::capture_record::FNV_BASIS;
pub use ee_sim::app::capture_record::{tag, Fnv, Payload};

/// The mesh's cell (the C++ passes a `long` where the mesh takes an `unsigned long`).
fn cell(v: i64) -> u32 {
    v as i32 as u32
}

/// `MapRectHash`: the map around the tile rectangle x in [left, right], y in [bottom, top] (one tile and point more
/// on each side); left > right: the whole map.
fn map_rect_hash(map: Option<MapView>, terrain: Option<&TerrainField>, rect: [i64; 4]) -> u64 {
    let mut h = Fnv::default();
    let (Some(map), Some(terrain)) = (map, terrain) else { return h.0 };
    let [mut left, mut right, mut bottom, mut top] = rect;
    if left > right {
        left = 0;
        right = map.size() - 1;
        bottom = 0;
        top = map.size() - 1;
    }
    for y in bottom - 1..=top + 1 {
        for x in left - 1..=right + 1 {
            h.i32(map.tile(x, y).map(|t| t.terrain_type() as i32).unwrap_or(-12345));
            if terrain.is_valid_tile(cell(x), cell(y)) {
                let t = terrain.tile(cell(x), cell(y));
                h.u8(t.texture_set_id);
                h.u8(t.water_info);
            } else {
                h.u32(0xffffffff);
            }
        }
    }
    for y in bottom - 1..=top + 2 {
        for x in left - 1..=right + 2 {
            if !terrain.is_valid_point(cell(x), cell(y)) {
                h.u32(0xffffffff);
                continue;
            }
            let p = terrain.point(cell(x), cell(y));
            h.f32(p.z);
            let n = p.normal.expect("a quantized normal");
            h.f32(n.x);
            h.f32(n.y);
            h.f32(n.z);
            h.u8(p.color_table_index);
        }
    }
    h.0
}

thread_local! {
    static DEPTH: Cell<i32> = const { Cell::new(0) };
}

/// `EEAppMapScope`'s constructor: true for the outermost edit of this thread.
pub fn ee_app_capture_map_enter() -> bool {
    DEPTH.with(|d| {
        let outer = d.get() == 0;
        d.set(d.get() + 1);
        outer
    })
}

/// MAPC records the outermost edit. The edited map need not be the world's active map.
pub(crate) fn capture_map_leave(outer: bool, map: Option<&Map>, kind: u32, args: [i32; 6], rect: [i32; 4]) {
    DEPTH.with(|d| d.set(d.get() - 1));
    let Some(recording) = map.and_then(Map::recording) else { return };
    if !outer || !recording.active() {
        return;
    }
    let view = map.map(MapView::from_map);
    let terrain = map.map(|m| &m.terrain);
    let mut r = Payload::default();
    r.u32(kind);
    for a in args {
        r.i32(a as i32);
    }
    r.hash64(map_rect_hash(view, terrain, rect.map(|v| v as i64)));
    recording.commit(tag(b"MAPC"), &r.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_payloads() {
        let mut h = Fnv::default();
        h.bytes(b"a");
        assert_eq!(h.0, 0xaf63dc4c8601ec8c);
        assert_eq!(map_rect_hash(None, None, [0, 0, 0, 0]), FNV_BASIS);
        let mut p = Payload::default();
        p.u32(1).i32(-1).hash64(0x1122334455667788);
        assert_eq!(p.0, [1, 0, 0, 0, 255, 255, 255, 255, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11]);
        assert_eq!(tag(b"MAPC"), u32::from_le_bytes(*b"MAPC"));
        assert!(ee_app_capture_map_enter());
        assert!(!ee_app_capture_map_enter());
        DEPTH.with(|d| d.set(0));
    }
}
