//! `RTSTile`'s bodies (LLE round 8, from `src/RTS Engine/Map/RTSTile.cpp`; Phase 3 WP-C: backed by
//! `ee_sim::world::Tile`): a tile's checksum, its saved height and visibility words, its dump, and
//! its unit list operations. Simulation code (the oracle and the saves).

use core::ffi::c_char;

ee_base::cpp_shims! {
    trait TileCpp;
    fn terrain_type(tile: usize) -> i32 = rust::terrain_type;
    fn visibility(tile: usize) -> *const u32 = rust::visibility;
    fn height_slot(tile: usize) -> *mut f32 = rust::height_slot;
    fn read_float(file: usize, out: ee_base::shim::ShimOut<f32>) -> i32 = rust::read_float;
    fn write_float(file: usize, value: f32) -> i32 = rust::write_float;
    fn read_bytes(file: usize, data: *mut u8, length: u32, done: *mut u32) -> i32 = rust::read_bytes;
    fn write_bytes(file: usize, data: *const u8, length: u32, done: *mut u32) -> i32 = rust::write_bytes;
    fn puts(file: usize, text: *const c_char) = rust::puts;
}

/// The calls [`TileCpp`] answers in Rust over [`ee_sim::world::Tile`], the C++ file through
/// [`CppFile`], and the dump's lines through `fputs`.
#[cfg(not(test))]
mod rust {
    use core::ffi::{c_char, c_int, c_void};
    use ee_base::fs::cppfile::CppFile;
    use ee_base::shim::ShimOut;
    use ee_sim::world::Tile;

    pub fn terrain_type(tile: usize) -> i32 {
        // SAFETY: a live `Tile`
        unsafe { (*(tile as *const Tile)).terrain_type() as i32 }
    }
    pub fn visibility(tile: usize) -> *const u32 {
        // SAFETY: a live `Tile`
        let words = unsafe { (*(tile as *const Tile)).visibility_words() };
        if words.is_empty() {
            core::ptr::null()
        } else {
            words.as_ptr()
        }
    }
    pub fn height_slot(tile: usize) -> *mut f32 {
        // SAFETY: a live `Tile`
        unsafe { &mut (*(tile as *mut Tile)).height }
    }
    pub fn read_float(file: usize, out: ShimOut<f32>) -> i32 {
        // SAFETY: the tile's height slot
        CppFile(file as *mut c_void).read_f32(unsafe { &mut *out.0 }) as i32
    }
    pub fn write_float(file: usize, value: f32) -> i32 {
        CppFile(file as *mut c_void).write_f32(value) as i32
    }
    pub fn read_bytes(file: usize, data: *mut u8, length: u32, done: *mut u32) -> i32 {
        // SAFETY: the tile's visibility words cover `length` bytes
        let out = unsafe { core::slice::from_raw_parts_mut(data, length as usize) };
        let (status, read) = CppFile(file as *mut c_void).read_text(out);
        // SAFETY: the caller's count
        unsafe { *done = read };
        status as i32
    }
    pub fn write_bytes(file: usize, data: *const u8, length: u32, done: *mut u32) -> i32 {
        // SAFETY: as `read_bytes`
        let bytes = unsafe { core::slice::from_raw_parts(data, length as usize) };
        let (status, written) = CppFile(file as *mut c_void).write_text(bytes);
        // SAFETY: the caller's count
        unsafe { *done = written };
        status as i32
    }
    extern "C" {
        fn fputs(text: *const c_char, file: *mut c_void) -> c_int;
    }
    pub fn puts(file: usize, text: *const c_char) {
        // SAFETY: the dump's C stream and a NUL-terminated line
        unsafe { fputs(text, file as *mut c_void) };
    }
}

const OK: i32 = 0;

/// `GetVisibility`: player `id`'s count, two 16-bit entries a word, its low byte.
fn visibility_of(words: *const u32, id: u32) -> u32 {
    // SAFETY: the tile's words cover every player
    let w = unsafe { *words.add((id >> 1) as usize) };
    ((w >> ((id & 1) << 4)) & 0xff) as u32
}

/// The visibility words' bytes for `players` (two players a word).
fn visibility_bytes(players: u32) -> u32 {
    ((players >> 1) + (players & 1)) * 4
}

/// `RTSTile::GetChecksum`: the terrain type plus every player's visibility count.
pub fn checksum<C: TileCpp>(c: &mut C, tile: usize, players: u32) -> i32 {
    let words = c.visibility(tile);
    let mut count: i32 = 0;
    for i in 0..players {
        count = count.wrapping_add(visibility_of(words, i) as i32);
    }
    c.terrain_type(tile).wrapping_add(count)
}

/// `RTSTile::Load`: the height, then the visibility words.
pub fn load<C: TileCpp>(c: &mut C, tile: usize, file: usize, players: u32) -> i32 {
    let height = c.height_slot(tile);
    let r = c.read_float(file, ee_base::shim::ShimOut(height));
    if r != OK {
        return r;
    }
    let words = c.visibility(tile) as *mut u8;
    let mut done: u32 = 0;
    c.read_bytes(file, words, visibility_bytes(players), &mut done)
}

/// `RTSTile::Save`: the height, then the visibility words.
pub fn save<C: TileCpp>(c: &mut C, tile: usize, file: usize, players: u32) -> i32 {
    // SAFETY: the tile's member
    let height = unsafe { *c.height_slot(tile) };
    let r = c.write_float(file, height);
    if r != OK {
        return r;
    }
    let words = c.visibility(tile) as *const u8;
    let mut done: u32 = 0;
    c.write_bytes(file, words, visibility_bytes(players), &mut done)
}

/// `RTSTile::Dump`: every player's visibility count, then the terrain type.
pub fn dump<C: TileCpp>(c: &mut C, tile: usize, file: usize, players: u32) {
    let words = c.visibility(tile);
    for i in 0..players {
        let line = format!("Tile Vis Count For Player {} has a value of {}\n\0", i, visibility_of(words, i) as i32);
        c.puts(file, line.as_ptr().cast());
    }
    let line = format!("Tile Terrain Type has value {}\n\0", c.terrain_type(tile));
    c.puts(file, line.as_ptr().cast());
}

/// No-op: `Tile::units` is a `Vec<u64>` directly on each tile (retired `NODE_POOL`).
#[allow(dead_code)]
pub(crate) fn release_unit_list_pool() {}

/// No-op: `Tile::units` is a `Vec<u64>` directly on each tile (retired `NODE_POOL`).
#[allow(dead_code)]
pub(crate) fn set_unit_list_pool_size(_chunk_size: u32, _max_chunks: u32) {}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::shim::ShimFake;

    #[test]
    fn the_checksum_adds_each_players_low_byte() {
        let words = [0x0203_0105u32, 0x0000_0007];
        let mut c = ShimFake::default();
        c.answer("visibility", &[words.as_ptr() as i64]);
        c.answer("terrain_type", &[10]);
        // players 0..3: 5, 3, 7
        assert_eq!(checksum(&mut c, 1, 3), 10 + 5 + 3 + 7);
        assert_eq!(visibility_bytes(3), 8);
        assert_eq!(visibility_bytes(4), 8);
        assert_eq!(visibility_bytes(1), 4);
    }
}
