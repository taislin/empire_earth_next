//! `GETerrainMesh`'s vertex normals, shorelines, fog of war and file codec against golden values from the real C++
//! (`golden_terrain_mesh.txt`). A scratch driver compiled the original function text of `ComputeVertexNormal`,
//! `ComputeShorelines`, `UpdateFogOfWar`, `Save` and `Load` alone, over meshes built by `CreateFlatMesh` with heights,
//! colours, tiles and visibility drawn from an LCG seeded 11, and an `FSMemoryFile`-like file (a read with too few
//! bytes left reads nothing). `GEVector::GetQuantizedVersion` was replaced by a copy, so the normals are the
//! unquantized vectors. Each section prints its case count, an FNV-1a digest of the outputs and its first four cases
//! (more than 24 outputs print as their count). This test draws the same stream and calls the same Rust the
//! forwarders call; the driver relinked over the forwarders printed the same file.

// `c_ulong` is `u32` here but `u64` on LP64: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::ge::io::{BufferIo, FieldIo};
use crate::ge::terrain::{edge_planes, GeTerrainView, GeTmPoint, GeTmRow};
use crate::ge::terrain_mesh::{
    fog_of_war, load_body, load_size, save, vertex_normal, GeTerrainFog, GeTerrainLoad, GeTmTile,
};
use ee_base::math::types::{Ge3DPlane, GeVector};

const GOLDEN: &str = include_str!("golden_terrain_mesh.txt");
const SENTINEL: f32 = -12345.5;
const SIDE: usize = 257;

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0
    }

    fn r(&mut self, lo: f32, hi: f32) -> f32 {
        let unit = (self.next() >> 8) as f32 * (1.0 / 16777216.0);
        lo + unit * (hi - lo)
    }
}

struct Section {
    name: &'static str,
    count: usize,
    hash: u64,
    inputs: Vec<u32>,
    outputs: Vec<u32>,
    lines: String,
}

impl Section {
    fn new(name: &'static str) -> Self {
        Section { name, count: 0, hash: 0xcbf2_9ce4_8422_2325, inputs: vec![], outputs: vec![], lines: String::new() }
    }

    fn iu(&mut self, v: u32) {
        self.inputs.push(v);
    }

    fn o(&mut self, v: f32) {
        self.outputs.push(v.to_bits());
    }

    fn ou(&mut self, v: u32) {
        self.outputs.push(v);
    }

    fn end(&mut self) {
        for v in &self.outputs {
            for k in 0..4 {
                self.hash ^= u64::from((v >> (8 * k)) & 0xff);
                self.hash = self.hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        if self.count < 4 {
            self.lines.push_str(self.name);
            for v in &self.inputs {
                self.lines.push_str(&format!(" {v:08x}"));
            }
            self.lines.push_str(" ->");
            if self.outputs.len() <= 24 {
                for v in &self.outputs {
                    self.lines.push_str(&format!(" {v:08x}"));
                }
            } else {
                self.lines.push_str(&format!(" ({})", self.outputs.len()));
            }
            self.lines.push('\n');
        }
        self.count += 1;
        self.inputs.clear();
        self.outputs.clear();
    }

    fn text(&self) -> String {
        format!("# {} {} {:016x}\n{}", self.name, self.count, self.hash, self.lines)
    }
}

/// A mesh as `CreateFlatMesh` leaves it: the diamond's rows, every height 0, every tile empty; plus the members the
/// functions read and write.
struct Mesh {
    point_rows: Vec<GeTmRow<GeTmPoint>>,
    tile_rows: Vec<GeTmRow<GeTmTile>>,
    planes: [Ge3DPlane; 4],
    normals: Vec<Vec<GeVector>>,
    width: i32,
    height: i32,
    space_tile_count: u32,
    minimum_z: f32,
    maximum_z: f32,
    fractal_seed: u32,
}

/// `CreateFlatMesh`'s row spans: the start falls to 0 (held `hold` rows) then rises, the end rises to the last row
/// (held as long) then falls.
fn spans(count: u32, start: u32, end: u32, hold: u32) -> Vec<(u32, u32)> {
    let (mut start, mut end, mut falling, mut rising, mut bottom, mut top) = (start, end, true, true, 0, 0);
    let mut out = Vec::new();
    for _ in 0..count {
        out.push((start, end - start + 1));
        if falling {
            if start != 0 {
                start -= 1;
            } else {
                bottom += 1;
                falling = bottom != hold;
            }
        } else {
            start += 1;
        }
        if rising {
            if end != count - 1 {
                end += 1;
            } else {
                top += 1;
                rising = top != hold;
            }
        } else {
            end -= 1;
        }
    }
    out
}

impl Mesh {
    fn flat(width: i32, height: i32) -> Mesh {
        let (w, h) = (width as u32, height as u32);
        let tile_spans = spans(w + h, h - 1, h, 1);
        let point_spans = spans(w + h + 1, h - 1, h + 1, 2);
        let tile_rows: Vec<GeTmRow<GeTmTile>> =
            tile_spans.iter().map(|&(start, n)| GeTmRow::new(start, vec![GeTmTile::default(); n as usize])).collect();
        let point_rows: Vec<GeTmRow<GeTmPoint>> = point_spans
            .iter()
            .map(|&(start, n)| {
                GeTmRow::new(
                    start,
                    vec![GeTmPoint { z: 0.0, normal: std::ptr::null(), color_table_index: 0 }; n as usize],
                )
            })
            .collect();
        let planes = edge_planes(&tile_rows);
        let normals = point_spans.iter().map(|&(_, n)| vec![GeVector::new(0.0, 0.0, 1.0); n as usize]).collect();
        Mesh {
            point_rows,
            tile_rows,
            planes,
            normals,
            width,
            height,
            space_tile_count: 0,
            minimum_z: 0.0,
            maximum_z: 0.0,
            fractal_seed: 0x1234,
        }
    }

    fn view(&self) -> GeTerrainView<'_> {
        GeTerrainView { point_rows: &self.point_rows, tile_rows: &self.tile_rows, planes: &self.planes }
    }

    /// `ComputeVertexNormal` (the driver's copy in place of the quantization).
    fn compute_normal(&mut self, j: usize, i: usize) {
        let x = self.point_rows[j].start + i as u32;
        self.normals[j][i] = vertex_normal(&self.point_rows, x, j as u32);
    }

    /// A tile.
    fn tile(&mut self, j: usize, i: usize) -> &mut GeTmTile {
        &mut self.tile_rows[j].items[i]
    }

    fn out(&self, s: &mut Section) {
        s.ou(self.width as u32);
        s.ou(self.height as u32);
        s.ou(self.space_tile_count as u32);
        s.o(self.minimum_z);
        s.o(self.maximum_z);
        s.ou(self.fractal_seed as u32);
        for r in &self.tile_rows {
            for t in &r.items {
                s.ou(u32::from(t.texture_set_id) | u32::from(t.water_info) << 8);
            }
        }
        for (j, r) in self.point_rows.iter().enumerate() {
            for (i, p) in r.items.iter().enumerate() {
                s.o(p.z);
                s.ou(u32::from(p.color_table_index));
                let n = self.normals[j][i];
                s.o(n.x);
                s.o(n.y);
                s.o(n.z);
            }
        }
    }
}

/// The driver's `Fill`: heights and colours by point row, then the tiles.
fn fill(r: &mut Rng, width: i32, height: i32, space: bool) -> Mesh {
    let mut m = Mesh::flat(width, height);
    for row in &mut m.point_rows {
        for p in &mut row.items {
            let k = r.next();
            let z = if k & 3 == 0 { 0.0 } else { r.r(-5.0, 30.0) };
            let c = r.next() as u8;
            p.z = z;
            p.color_table_index = c;
        }
    }
    for j in 0..m.tile_rows.len() {
        for i in 0..m.tile_rows[j].items.len() {
            let k = r.next();
            let w = (k >> 9) & 7;
            let water = match w {
                0 if space => 0x80,
                1..=3 => 1,
                _ => 0,
            };
            let t = m.tile(j, i);
            t.reference_count = ((k >> 2) % 4) as u16;
            t.texture_set_id = ((k >> 5) % 7) as u8;
            t.water_info = water;
            if water & 0x80 != 0 {
                m.space_tile_count += 1;
            }
        }
    }
    m
}

/// `GETerrainMesh::Load` as the forwarder composes it, into a fresh mesh with texture sets 0..4 registered.
fn load(io: &mut BufferIo) -> (i32, Option<Mesh>, i32, i32) {
    let (mut width, mut height) = (77, 66);
    let result = load_size(io, &mut width, &mut height);
    if result != 0 {
        return (result, None, width, height);
    }
    let mut m = Mesh::flat(width, height);
    let mut valid = [0u8; 256];
    valid[..5].fill(1);
    let mut state = GeTerrainLoad {
        space_tile_count: 0,
        minimum_z: 0.0,
        maximum_z: 0.0,
        fractal_seed: m.fractal_seed,
        compute_fractal: false,
    };
    let result = load_body(io, &mut m.tile_rows, &mut m.point_rows, &valid, &mut state);
    m.space_tile_count = state.space_tile_count;
    m.minimum_z = state.minimum_z;
    m.maximum_z = state.maximum_z;
    m.fractal_seed = state.fractal_seed;
    for j in 0..m.point_rows.len() {
        for i in 0..m.point_rows[j].items.len() {
            m.compute_normal(j, i);
        }
    }
    (result, Some(m), width, height)
}

fn run_all() -> Vec<Section> {
    let mut r = Rng(11);
    let sizes: [(i32, i32); 6] = [(3, 2), (8, 5), (20, 20), (41, 13), (1, 1), (12, 30)];
    let mut normal = Section::new("tmm_normal");
    let mut shore = Section::new("tmm_shore");
    let mut fog = Section::new("tmm_fog");
    let mut saves = Section::new("tmm_save");
    let mut loads = Section::new("tmm_load");
    let mut terrain_visible = vec![0u8; SIDE * SIDE];
    let mut water_visible = vec![0u8; SIDE * SIDE];
    let mut terrain_vis = vec![0.0f32; SIDE * SIDE];
    let mut water_vis = vec![0.0f32; SIDE * SIDE];
    for (s, &(w, h)) in sizes.iter().enumerate() {
        let mut m = fill(&mut r, w, h, s & 1 == 0);
        for j in 0..m.point_rows.len() {
            for i in 0..m.point_rows[j].items.len() {
                normal.iu((m.point_rows[j].start + i as u32) as u32);
                normal.iu(j as u32);
                m.compute_normal(j, i);
                let n = m.normals[j][i];
                normal.o(n.x);
                normal.o(n.y);
                normal.o(n.z);
                normal.end();
            }
        }
        let space_map = m.space_tile_count > 0;
        for j in 0..m.tile_rows.len() {
            for i in 0..m.tile_rows[j].items.len() {
                let x = m.tile_rows[j].start + i as u32;
                shore.iu(x as u32);
                shore.iu(j as u32);
                let v = m.view().shoreline(space_map, x, j as u32);
                let t = m.tile(j, i);
                if let Some(v) = v {
                    t.water_info = (t.water_info & 0x80) | v; // SetWaterInfo
                }
                let info = t.water_info;
                shore.ou(u32::from(info));
                shore.end();
            }
        }
        for trial in 0..8 {
            let span = (w + h) as u32;
            let blx = r.next() % (span + 2);
            let bly = r.next() % (span + 2);
            let tw = r.next() % 40;
            let th = r.next() % 40;
            let tiles = if r.next() & 7 == 0 { 0 } else { r.next() % 300 };
            for i in 0..(tw + 2) as usize {
                for j in 0..(th + 2) as usize {
                    terrain_visible[i * SIDE + j] = u8::from(r.next() & 3 != 0);
                    water_visible[i * SIDE + j] = u8::from(r.next() & 1 != 0);
                    terrain_vis[i * SIDE + j] = SENTINEL;
                    water_vis[i * SIDE + j] = SENTINEL;
                }
            }
            for v in [blx, bly, tw, th, tiles] {
                fog.iu(v);
            }
            let f = GeTerrainFog {
                visible_row_count: usize::from(trial != 5),
                bottom_left_x: blx as u32,
                bottom_left_y: bly as u32,
                tile_width: tw as u32,
                tile_height: th as u32,
                num_visible_tiles: tiles as u32,
                all_visible: trial == 4,
            };
            let shares = fog_of_war(
                &m.view(),
                &f,
                |i, j| terrain_visible[i * SIDE + j] != 0,
                |i, j| water_visible[i * SIDE + j] != 0,
                |i, j, v| terrain_vis[i * SIDE + j] = v,
                |i, j, v| water_vis[i * SIDE + j] = v,
            )
            .unwrap_or((SENTINEL, SENTINEL));
            for i in 0..(tw + 2) as usize {
                for j in 0..(th + 2) as usize {
                    fog.o(terrain_vis[i * SIDE + j]);
                    fog.o(water_vis[i * SIDE + j]);
                }
            }
            fog.o(shares.0);
            fog.o(shares.1);
            fog.end();
        }
        m.fractal_seed = r.next() as u32;
        let mut whole = BufferIo::writer();
        saves.iu(0xffff_ffff);
        let result = save(&mut whole, &m.view(), w, h, m.fractal_seed);
        saves.ou(result as u32);
        saves.ou(whole.bytes.len() as u32);
        for &b in &whole.bytes {
            saves.ou(u32::from(b));
        }
        saves.end();
        let length = whole.bytes.len();
        for limit in [0, 3, 7, 9, length / 2, length - 5, length - 1] {
            let mut f = BufferIo { write_limit: limit, ..BufferIo::writer() };
            saves.iu(limit as u32);
            let result = save(&mut f, &m.view(), w, h, m.fractal_seed);
            saves.ou(result as u32);
            saves.ou(f.bytes.len() as u32);
            saves.end();
        }
        for cut in [0, 2, 6, 8, 9, 11, length / 2, length - 4, length - 2, length] {
            let mut f = BufferIo::reader(whole.bytes[..cut].to_vec());
            loads.iu(cut as u32);
            let (result, mesh, width, height) = load(&mut f);
            loads.ou(result as u32);
            loads.ou(f.position as u32);
            match mesh {
                Some(b) => b.out(&mut loads),
                None => {
                    loads.ou(width as u32);
                    loads.ou(height as u32);
                }
            }
            loads.end();
        }
    }
    vec![normal, shore, fog, saves, loads]
}

#[test]
fn every_section_matches_the_cpp() {
    let ours: String = run_all().iter().map(Section::text).collect();
    let theirs = GOLDEN.replace("\r\n", "\n");
    for (a, b) in ours.lines().zip(theirs.lines()) {
        assert_eq!(a, b);
    }
    assert_eq!(ours, theirs);
}

#[test]
fn the_io_trait_reads_what_it_wrote() {
    let mut io = BufferIo::writer();
    assert_eq!(io.write_i32(-2), 0);
    let mut back = BufferIo::reader(io.bytes);
    let mut v = 0;
    assert_eq!(back.read_i32(&mut v), 0);
    assert_eq!(v, -2);
}
