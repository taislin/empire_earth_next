//! TEST ONLY: the capture's map, mini map and cheat list records whose data the C++ hands over whole (were
//! EEAppCaptureWorld.cpp's `EEAppCaptureChecksumImpl`, `EEAppCaptureSlopeImpl`, `EEAppCaptureMiniMapPixelsImpl`,
//! `EEAppCaptureMiniMapSnapshotImpl` and `EEAppCaptureCheatListImpl`; tools/sim_capture.py app profile). The game's
//! units call these directly: they are no C++ unit, so the TEST ONLY code adds no edge to the C++ graph.
//!
//! - MAPK: the map checksum's cursor before, its result, the cursor after.
//! - MAPP: a slope's kind (0 pitch, 1 roll), the location's transformation, the result.
//! - MMPX: a redrawn rectangle of the mini map's pixels, row by row.
//! - MMSN: every mini map cell's count and pixel, and the dots of a cell that has any.
//! - CHLS: a cheat line's bytes.
#![allow(clippy::unnecessary_cast)] // c_long is 32 bits on Windows, 64 on LP64

use ee_base::math::types::GeTransformation;
use ee_sim::app::capture;

use crate::app::map_capture::{tag, Payload};
use crate::app::minimap::{EeAppMiniMap, EeAppMiniMapDot, EeAppMiniMapUnitDot};

/// MAPK: `EEMap::GetChecksum`'s cursor before, its result and the cursor after.
pub fn ee_app_capture_map_checksum(before: u32, result: i32, after: u32) {
    if !capture::ee_app_capture_active() {
        return;
    }
    let mut r = Payload::default();
    r.u32(before as u32).i32(result as i32).u32(after as u32);
    capture::commit(tag(b"MAPK"), &r.0);
}

/// The MAPP stream stores pitch as 0 and roll as 1.
#[derive(Clone, Copy)]
pub enum SlopeAxis {
    Pitch = 0,
    Roll = 1,
}

fn slope_record(axis: SlopeAxis, location: &GeTransformation, result: f32) -> Payload {
    let mut r = Payload::default();
    r.u32(axis as u32);
    for row in &location.m {
        for &value in row {
            r.f32(value);
        }
    }
    r.f32(result);
    r
}

/// MAPP: transformation in row order with the exact bits of all 16 floats.
pub fn ee_app_capture_slope(axis: SlopeAxis, location: &GeTransformation, result: f32) {
    if capture::ee_app_capture_active() {
        capture::commit(tag(b"MAPP"), &slope_record(axis, location, result).0);
    }
}

fn pixel_record(left: i32, right: i32, bottom: i32, top: i32, bits: &[u16], pitch: usize) -> Payload {
    let mut r = Payload::default();
    r.i32(left).i32(right).i32(bottom).i32(top);
    if right > left {
        for y in bottom..top {
            let row = pitch * y as usize;
            for pixel in &bits[row + left as usize..row + right as usize] {
                r.0.extend_from_slice(&pixel.to_le_bytes());
            }
        }
    }
    r
}

/// MMPX: the rectangle and its pixels, rows bottom to top, excluding padding.
pub fn ee_app_capture_minimap_pixels(left: i32, right: i32, bottom: i32, top: i32, bits: &[u16], pitch: usize) {
    if capture::ee_app_capture_active() {
        capture::commit(tag(b"MMPX"), &pixel_record(left, right, bottom, top, bits, pitch).0);
    }
}

/// One cell of the snapshot: its count with its pixel, then (when it has dots) its index's marker and the dots.
fn snapshot_cell(
    r: &mut Payload,
    i: u32,
    count: u16,
    pixel: u16,
    dots: &[EeAppMiniMapDot],
    units: &[EeAppMiniMapUnitDot],
) {
    r.u32(count as u32 | (pixel as u32) << 16);
    if dots.is_empty() && units.is_empty() {
        return;
    }
    r.u32(0x8000_0000 | i).u32(dots.len() as u32);
    for d in dots {
        r.u32(d.player as u32 | (d.color as u32) << 16).i32(d.flag as i32);
    }
    r.u32(units.len() as u32);
    for d in units {
        r.u32(d.player as u32 | (d.color as u32) << 16).i32(d.flag as i32).i32(d.x as i32).i32(d.y as i32);
    }
}

fn snapshot_record(map: &EeAppMiniMap) -> Payload {
    let mut r = Payload::default();
    for idx in 0..0x1000 {
        let pixel = map.cell_pixels[idx];
        snapshot_cell(&mut r, idx as u32, map.counts[idx], pixel, &map.dots[idx], &map.units[idx]);
    }
    r
}

/// MMSN: the 4096 cells in the same column order as the minimap cells.
pub fn ee_app_capture_minimap_snapshot(map: &EeAppMiniMap) {
    if capture::ee_app_capture_active() {
        capture::commit(tag(b"MMSN"), &snapshot_record(map).0);
    }
}

/// CHLS: one cheat list line, without its terminator.
pub fn ee_app_capture_cheat_list(line: &std::ffi::CStr) {
    if capture::ee_app_capture_active() {
        capture::commit(tag(b"CHLS"), line.to_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_with_and_without_dots() {
        let mut r = Payload::default();
        snapshot_cell(&mut r, 3, 2, 0x1234, &[], &[]);
        assert_eq!(r.0, (2u32 | 0x1234 << 16).to_le_bytes());
        let mut r = Payload::default();
        let dot = EeAppMiniMapDot { player: 1, color: 7, flag: 1 };
        let unit = EeAppMiniMapUnitDot { player: 2, color: 9, flag: 0, x: 4, y: 5 };
        snapshot_cell(&mut r, 0x41, 1, 0, &[dot], &[unit]);
        let words: Vec<u32> = r.0.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(words, vec![1, 0x8000_0041, 1, 1 | 7 << 16, 1, 1, 2 | 9 << 16, 0, 4, 5]);
    }

    #[test]
    fn slope_keeps_row_order_and_float_bits() {
        let mut location = GeTransformation::default();
        location.m[1][3] = -0.0;
        location.m[3][1] = f32::from_bits(0x7fc01234);
        let r = slope_record(SlopeAxis::Roll, &location, 0.5);
        let words: Vec<u32> = r.0.as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes).collect();
        assert_eq!(words.len(), 18);
        assert_eq!((words[0], words[8], words[14], words[17]), (1, 0x80000000, 0x7fc01234, 0.5f32.to_bits()));
    }

    #[test]
    fn terrain_pixels_skip_padding_and_keep_empty_rectangles() {
        let bits = [9, 9, 9, 9, 0, 0x1234, 0x5678, 0, 0, 0x9abc, 0xdef0, 0];
        let r = pixel_record(1, 3, 1, 3, &bits, 4);
        assert_eq!(&r.0[16..], &[0x34, 0x12, 0x78, 0x56, 0xbc, 0x9a, 0xf0, 0xde]);
        assert_eq!(pixel_record(4, 4, 0, 3, &[], 4).0.len(), 16);
    }

    #[test]
    fn snapshot_cells_follow_column_order_and_preserve_unexplored_fog() {
        let mut map = EeAppMiniMap::default();
        map.counts[1] = 3;
        map.cell_pixels[1] = 0x1234;
        map.cell_pixels[64] = 0x5678;
        let r = snapshot_record(&map);
        assert_eq!(r.0.len(), 4096 * 4);
        assert_eq!(&r.0[4..8], &[3, 0, 0x34, 0x12]);
        assert_eq!(&r.0[256..260], &[0, 0, 0x78, 0x56]);
        assert_eq!(&r.0[0..4], &[0, 0, 0, 0xf0]);
    }

    #[test]
    fn nothing_without_a_capture() {
        ee_app_capture_map_checksum(1, 2, 3);
        ee_app_capture_slope(SlopeAxis::Pitch, &GeTransformation::default(), 0.0);
        ee_app_capture_minimap_pixels(0, 4, 0, 4, &[], 4);
        ee_app_capture_cheat_list(c"");
    }
}
