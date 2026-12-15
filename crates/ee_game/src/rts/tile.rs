//! `RTSTile`'s bodies (LLE round 8, from `src/RTS Engine/Map/RTSTile.cpp`; Phase 3 WP-C: backed by
//! `ee_sim::world::Tile`): a tile's checksum, its saved height and visibility words, its dump, and
//! its unit list operations. Simulation code (the oracle and the saves).

/// Tile operations for [`checksum`], [`load`], [`save`], and [`dump`].
pub trait TileCpp {
    fn terrain_type(&mut self, tile: usize) -> i32;
    fn visibility_word(&mut self, tile: usize, index: usize) -> u32;
    fn height(&mut self, tile: usize) -> f32;
    fn set_height(&mut self, tile: usize, value: f32);
    fn read_float(&mut self, file: usize, out: &mut f32) -> i32;
    fn write_float(&mut self, file: usize, value: f32) -> i32;
    fn read_visibility(&mut self, tile: usize, file: usize, bytes: &u32) -> i32;
    fn write_visibility(&mut self, tile: usize, file: usize, bytes: &u32) -> i32;
    fn write_line(&mut self, file: usize, line: &str);
}

#[cfg(not(test))]
fn tile_mut<'a>(tile: usize) -> &'a mut ee_sim::world::Tile {
    crate::gamecpp::records::at_head_mut(tile, 0)
}

/// The calls [`TileCpp`] answers in Rust over [`ee_sim::world::Tile`], the C++ file through
/// [`CppFile`], and the dump's lines through the game's shared file writer.
#[cfg(not(test))]
impl TileCpp for ee_base::shim::ShimFfi {
    fn terrain_type(&mut self, tile: usize) -> i32 {
        tile_mut(tile).terrain_type() as i32
    }
    fn visibility_word(&mut self, tile: usize, index: usize) -> u32 {
        tile_mut(tile).visibility_words()[index]
    }
    fn height(&mut self, tile: usize) -> f32 {
        tile_mut(tile).height
    }
    fn set_height(&mut self, tile: usize, value: f32) {
        tile_mut(tile).height = value;
    }
    fn read_float(&mut self, file: usize, out: &mut f32) -> i32 {
        ee_base::fs::cppfile::CppFile(file as *mut core::ffi::c_void).read_f32(out) as i32
    }
    fn write_float(&mut self, file: usize, value: f32) -> i32 {
        ee_base::fs::cppfile::CppFile(file as *mut core::ffi::c_void).write_f32(value) as i32
    }
    fn read_visibility(&mut self, tile: usize, file: usize, bytes: &u32) -> i32 {
        let mut buf = vec![0u8; *bytes as usize];
        let (status, _) = ee_base::fs::cppfile::CppFile(file as *mut core::ffi::c_void).read_text(&mut buf);
        let words = tile_mut(tile).visibility_words_mut();
        let (chunks, _) = buf.as_chunks::<4>();
        for (dst, chunk) in words.iter_mut().zip(chunks) {
            *dst = u32::from_le_bytes(*chunk);
        }
        status as i32
    }
    fn write_visibility(&mut self, tile: usize, file: usize, bytes: &u32) -> i32 {
        let words = tile_mut(tile).visibility_words();
        let mut buf = Vec::with_capacity(*bytes as usize);
        for &w in words {
            buf.extend_from_slice(&w.to_le_bytes());
        }
        buf.truncate(*bytes as usize);
        let (status, _) = ee_base::fs::cppfile::CppFile(file as *mut core::ffi::c_void).write_text(&buf);
        status as i32
    }
    fn write_line(&mut self, file: usize, line: &str) {
        crate::gamecpp::fwrite_bytes(file, line.as_bytes());
    }
}

#[cfg(test)]
impl TileCpp for ee_base::shim::ShimFake {
    fn terrain_type(&mut self, _: usize) -> i32 {
        self.next("terrain_type") as i32
    }
    fn visibility_word(&mut self, _: usize, _: usize) -> u32 {
        self.next("visibility_word") as u32
    }
    fn height(&mut self, _: usize) -> f32 {
        f32::from_bits(self.next("height") as u32)
    }
    fn set_height(&mut self, _: usize, _: f32) {}
    fn read_float(&mut self, _: usize, _: &mut f32) -> i32 {
        self.next("read_float") as i32
    }
    fn write_float(&mut self, _: usize, _: f32) -> i32 {
        self.next("write_float") as i32
    }
    fn read_visibility(&mut self, _: usize, _: usize, _: &u32) -> i32 {
        self.next("read_visibility") as i32
    }
    fn write_visibility(&mut self, _: usize, _: usize, _: &u32) -> i32 {
        self.next("write_visibility") as i32
    }
    fn write_line(&mut self, _: usize, line: &str) {
        self.log.push(line.to_owned());
    }
}

const OK: i32 = 0;

/// `GetVisibility`: player `id`'s count, two 16-bit entries a word, its low byte.
fn visibility_of<C: TileCpp>(c: &mut C, tile: usize, id: u32) -> u32 {
    let w = c.visibility_word(tile, (id >> 1) as usize);
    (w >> ((id & 1) << 4)) & 0xff
}

/// The visibility words' bytes for `players` (two players a word).
fn visibility_bytes(players: u32) -> u32 {
    ((players >> 1) + (players & 1)) * 4
}

/// `RTSTile::GetChecksum`: the terrain type plus every player's visibility count.
pub fn checksum<C: TileCpp>(c: &mut C, tile: usize, players: u32) -> i32 {
    let mut count: i32 = 0;
    for i in 0..players {
        count = count.wrapping_add(visibility_of(c, tile, i) as i32);
    }
    c.terrain_type(tile).wrapping_add(count)
}

/// `RTSTile::Load`: the height, then the visibility words.
pub fn load<C: TileCpp>(c: &mut C, tile: usize, file: usize, players: u32) -> i32 {
    let mut height = 0.0f32;
    let r = c.read_float(file, &mut height);
    if r != OK {
        return r;
    }
    c.set_height(tile, height);
    let bytes = visibility_bytes(players);
    c.read_visibility(tile, file, &bytes)
}

/// `RTSTile::Save`: the height, then the visibility words.
pub fn save<C: TileCpp>(c: &mut C, tile: usize, file: usize, players: u32) -> i32 {
    let height = c.height(tile);
    let r = c.write_float(file, height);
    if r != OK {
        return r;
    }
    let bytes = visibility_bytes(players);
    c.write_visibility(tile, file, &bytes)
}

/// `RTSTile::Dump`: every player's visibility count, then the terrain type.
pub fn dump<C: TileCpp>(c: &mut C, tile: usize, file: usize, players: u32) {
    for i in 0..players {
        let count = visibility_of(c, tile, i);
        c.write_line(file, &format!("Tile Vis Count For Player {i} has a value of {count}\n"));
    }
    let terrain = c.terrain_type(tile);
    c.write_line(file, &format!("Tile Terrain Type has value {terrain}\n"));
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

    #[test]
    fn dump_preserves_visibility_order_and_terrain_line() {
        let mut c = ee_base::shim::ShimFake::default();
        c.answer("visibility_word", &[0x0203_0105, 0x0203_0105]);
        c.answer("terrain_type", &[-1]);
        dump(&mut c, 1, 2, 2);
        assert_eq!(
            c.log.concat(),
            "Tile Vis Count For Player 0 has a value of 5\nTile Vis Count For Player 1 has a value of 3\nTile Terrain Type has value -1\n"
        );
    }

    #[test]
    fn the_checksum_adds_each_players_low_byte() {
        let mut c = ee_base::shim::ShimFake::default();
        c.answer("visibility_word", &[0x0203_0105, 0x0203_0105, 0x0000_0007]);
        c.answer("terrain_type", &[10]);
        // players 0..3: 5, 3, 7
        assert_eq!(checksum(&mut c, 1, 3), 10 + 5 + 3 + 7);
        assert_eq!(visibility_bytes(3), 8);
        assert_eq!(visibility_bytes(4), 8);
        assert_eq!(visibility_bytes(1), 4);
    }
}
