//! GETerrainMesh's golden replayed (`golden_gtm.txt`): the scratch driver of PORT_LEARNINGS "R4.3, eleventh part"
//! (`build/ge11/golden/driver_gtm.cpp`) ran random sequences of every public member over the original unit (the
//! census commit 030d814a) and traced fakes, and printed one FNV-1a digest of each sequence's trace lines. This is
//! the driver ported line for line onto the Rust object's C ABI (the calls the C++ forwarders make), with a mock host
//! that is the driver's fakes (the clock, the fractal's hash values, the 48 textures and their reference counts, the
//! texture sets, the quantized normals, the memory file): it draws the same stream, makes the same calls, writes the
//! same lines and must print the same digests.

#![allow(clippy::unnecessary_cast)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::fmt::Write as _;

use super::*;
use ee_base::fs::field_io::FieldIo;
use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DLine, GeRectangle, GeTransformation, GeVector};
use ee_sim::terrain::{ColourFractal, GeTmPoint, GeTmTile, MapEdge, TerrainField};

const GOLDEN: &str = include_str!("golden_gtm.txt");
/// The sequences replayed (the driver's first ones, in order: they share the clock, the counters and the textures'
/// reference counts).
const SEQUENCES: usize = 12;
const FNV: u64 = 0xcbf2_9ce4_8422_2325;

struct Set {
    id: i32,
    width: u32,
    height: u32,
    coverage: u32,
    textures: Vec<usize>,
}

/// The driver's globals and fakes.
struct World {
    hash: u64,
    time: u32,
    fractals: i32,
    set_ids: i32,
    refs: [i32; 48],
    sets: Vec<Set>,
    fractal_seeds: Vec<u32>,
    rng: u32,
}

thread_local! {
    static W: RefCell<World> = const { RefCell::new(World {
        hash: FNV,
        time: 0,
        fractals: 0,
        set_ids: 0,
        refs: [0; 48],
        sets: Vec::new(),
        fractal_seeds: Vec::new(),
        rng: 0,
    }) };
}

fn fnv(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

fn trace(line: String) {
    W.with(|w| {
        let mut w = w.borrow_mut();
        fnv(&mut w.hash, line.as_bytes());
        fnv(&mut w.hash, b"\n");
    });
}

/// A texture's handle: the pool's addresses increase with the index, as the driver's `gPool`.
fn tex_handle(i: usize) -> usize {
    (i + 1) * 16
}
fn tex_id(h: usize) -> i32 {
    if h == 0 {
        -1
    } else {
        (h / 16) as i32
    }
}
fn set_handle(k: usize) -> usize {
    0x10_0000 + k * 16
}
fn set_index(h: usize) -> usize {
    (h - 0x10_0000) / 16
}

unsafe fn host(_owner: *mut c_void, op: EeGeTmOp, obj: *mut c_void, a: isize, b: isize) -> isize {
    let o = obj as usize;
    match op {
        EeGeTmOp::Time => {
            let t = W.with(|w| w.borrow().time);
            trace(format!("time {t}"));
            t as isize
        }
        EeGeTmOp::SetDelete => {
            if o != 0 {
                let id = W.with(|w| w.borrow().sets[set_index(o)].id);
                trace(format!("set {id} delete"));
            }
            0
        }
        EeGeTmOp::SetWidth => W.with(|w| w.borrow().sets[set_index(o)].width as isize),
        EeGeTmOp::SetHeight => W.with(|w| w.borrow().sets[set_index(o)].height as isize),
        EeGeTmOp::SetCoverage => W.with(|w| w.borrow().sets[set_index(o)].coverage as isize),
        EeGeTmOp::SetTexture | EeGeTmOp::SetTextureAt => W.with(|w| {
            let w = w.borrow();
            let s = &w.sets[set_index(o)];
            let extra = if op == EeGeTmOp::SetTextureAt { 1 } else { 0 };
            let k = ((a as u32).wrapping_mul(s.height).wrapping_add(b as u32).wrapping_add(extra)) as usize;
            s.textures[k % s.textures.len()] as isize
        }),
        EeGeTmOp::TexReference | EeGeTmOp::TexDereference => {
            let i = o / 16 - 1;
            let n = W.with(|w| {
                let mut w = w.borrow_mut();
                w.refs[i] += if op == EeGeTmOp::TexReference { 1 } else { -1 };
                w.refs[i]
            });
            let what = if op == EeGeTmOp::TexReference { "ref" } else { "deref" };
            trace(format!("tex {} {what} {n}", i + 1));
            0
        }
    }
}

/// The driver's fractal: a hash of its seed (the driver replaced `U2DFractal` alike), its calls traced.
struct Fractal(usize);

impl Fractal {
    /// `new U2DFractal(64, 0.0f, 10.5f, seed)`.
    fn new(seed: u32) -> Self {
        let id = W.with(|w| {
            let mut w = w.borrow_mut();
            w.fractals += 1;
            w.fractal_seeds.push(seed);
            w.fractals
        });
        trace(format!("fractal new {id} seed {seed}"));
        Fractal(id as usize)
    }
}

impl ColourFractal for Fractal {
    fn value(&self, x: u32, y: u32) -> f32 {
        let seed = W.with(|w| w.borrow().fractal_seeds[self.0 - 1]);
        let mut h = seed.wrapping_mul(2654435761) ^ x.wrapping_mul(40503).wrapping_add(y.wrapping_mul(9973));
        h ^= h >> 13;
        h = h.wrapping_mul(0x5bd1e995);
        h ^= h >> 15;
        (h >> 8) as f32 * (1.0 / 16777216.0)
    }
    fn compute(&mut self, seed: u32) {
        W.with(|w| w.borrow_mut().fractal_seeds[self.0 - 1] = seed);
        trace(format!("fractal compute {} seed {seed}", self.0));
    }
}

impl Drop for Fractal {
    fn drop(&mut self) {
        trace(format!("fractal delete {}", self.0));
    }
}

fn rnd() -> u32 {
    W.with(|w| {
        let mut w = w.borrow_mut();
        w.rng = w.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        w.rng >> 8
    })
}
fn r(n: u32) -> u32 {
    if n == 0 {
        0
    } else {
        rnd() % n
    }
}
fn f(lo: f32, hi: f32) -> f32 {
    lo + (rnd() & 0xffff) as f32 / 65536.0 * (hi - lo)
}
fn bits(v: f32) -> u32 {
    v.to_bits()
}

// ---- the memory file (the driver's FSFile) ----

struct MemFile {
    data: Vec<u8>,
    pos: usize,
    limit: usize,
}

impl MemFile {
    fn get(&mut self, out: &mut [u8]) -> i32 {
        if self.pos + out.len() > self.data.len() {
            return 0x12;
        }
        out.copy_from_slice(&self.data[self.pos..self.pos + out.len()]);
        self.pos += out.len();
        0
    }
    fn put(&mut self, data: &[u8]) -> i32 {
        if self.data.len() + data.len() > self.limit {
            return 9;
        }
        self.data.extend_from_slice(data);
        0
    }
}

impl FieldIo for MemFile {
    fn read_u8(&mut self, o: &mut u8) -> i32 {
        let mut b = [0u8; 1];
        let r = self.get(&mut b);
        if r == 0 {
            *o = b[0];
        }
        r
    }
    fn read_u16(&mut self, o: &mut u16) -> i32 {
        let mut b = [0u8; 2];
        let r = self.get(&mut b);
        if r == 0 {
            *o = u16::from_le_bytes(b);
        }
        r
    }
    fn read_u32(&mut self, o: &mut u32) -> i32 {
        let mut b = [0u8; 4];
        let r = self.get(&mut b);
        if r == 0 {
            *o = u32::from_le_bytes(b);
        }
        r
    }
    fn read_f32(&mut self, o: &mut f32) -> i32 {
        let mut b = [0u8; 4];
        let r = self.get(&mut b);
        if r == 0 {
            *o = f32::from_le_bytes(b);
        }
        r
    }
    fn write_u8(&mut self, v: u8) -> i32 {
        self.put(&[v])
    }
    fn write_u16(&mut self, v: u16) -> i32 {
        self.put(&v.to_le_bytes())
    }
    fn write_u32(&mut self, v: u32) -> i32 {
        self.put(&v.to_le_bytes())
    }
    fn write_f32(&mut self, v: f32) -> i32 {
        self.put(&v.to_le_bytes())
    }
    fn read_bytes(&mut self, o: &mut [u8], read: &mut u32) -> i32 {
        let r = self.get(o);
        *read = if r == 0 { o.len() as u32 } else { 0 };
        r
    }
    fn write_bytes(&mut self, d: &[u8], written: &mut u32) -> i32 {
        let r = self.put(d);
        *written = if r == 0 { d.len() as u32 } else { 0 };
        r
    }
    fn get_position(&mut self, _: &mut i32) -> i32 {
        9
    }
    fn set_position(&mut self, _: i32) -> i32 {
        9
    }
}

// ---- the driver ----

struct Seq {
    m: *mut EeGeTerrainMesh,
    t: TerrainField,
    w: i32,
    h: i32,
    sets: Vec<u32>,
    color_sets: u32,
    frames: u32,
}

// the mesh's values, as the C++ class read them
fn get(m: *mut EeGeTerrainMesh, v: EeGeTmVal) -> u32 {
    // SAFETY: the mesh is live
    unsafe { ee_ge_tm_get(m, v) }
}
fn get_f(m: *mut EeGeTerrainMesh, v: EeGeTmVal) -> f32 {
    // SAFETY: the mesh is live
    unsafe { ee_ge_tm_get_f(m, v) }
}
fn material(m: *mut EeGeTerrainMesh, water: bool, k: u32) -> EeGeTmMaterialView {
    let mut v = EeGeTmMaterialView {
        texture: std::ptr::null_mut(),
        polygons: std::ptr::null_mut(),
        polygon_count: 0,
        indices: std::ptr::null_mut(),
        indices_length: 0,
        strips: std::ptr::null_mut(),
        strips_length: 0,
    };
    // SAFETY: the material exists
    unsafe { ee_ge_tm_material(m, water, k, &mut v) };
    v
}

fn random_tile(s: &Seq) -> (u32, u32) {
    loop {
        let x = r((s.w + s.h + 1) as u32) as u32;
        let y = r((s.w + s.h + 1) as u32) as u32;
        if s.t.is_valid_tile(x, y) {
            return (x, y);
        }
    }
}
fn random_point(s: &Seq) -> (u32, u32) {
    loop {
        let x = r((s.w + s.h + 2) as u32) as u32;
        let y = r((s.w + s.h + 2) as u32) as u32;
        if s.t.is_valid_point(x, y) {
            return (x, y);
        }
    }
}

const RV: usize = std::mem::size_of::<EeGeTmRenderVertex>();
const SPAN: usize = RV * SIDE * SIDE;

fn vertex_code(m: *mut EeGeTerrainMesh, p: *const EeGeTmRenderVertex) -> u32 {
    if p.is_null() {
        return 0;
    }
    // SAFETY: the mesh is live; the arrays are its
    unsafe {
        let tb = ee_ge_tm_render_vertices(m, false) as usize;
        let wb = ee_ge_tm_render_vertices(m, true) as usize;
        let c = p as usize;
        if c >= tb && c < tb + SPAN {
            return 0x100_0000 | ((c - tb) / RV) as u32;
        }
        if c >= wb && c < wb + SPAN {
            return 0x200_0000 | ((c - wb) / RV) as u32;
        }
        for i in 0..get(m, EeGeTmVal::EdgeVertexCount) as usize {
            if std::ptr::eq(*ee_ge_tm_edge_vertices(m, false).add(i), p) {
                return 0x300_0000 | i as u32;
            }
        }
        for i in 0..get(m, EeGeTmVal::CliffVertexCount) as usize {
            if std::ptr::eq(*ee_ge_tm_edge_vertices(m, true).add(i), p) {
                return 0x400_0000 | i as u32;
            }
        }
    }
    0xdead
}

fn link_code(m: *mut EeGeTerrainMesh, p: *const f32) -> u32 {
    if p.is_null() {
        return 0;
    }
    // SAFETY: the mesh is live
    let tb = unsafe { std::ptr::addr_of!((*ee_ge_tm_render_vertices(m, false)).visibility) } as usize;
    0x500_0000 | ((p as usize).wrapping_sub(tb) / RV) as u32
}

fn dump_vertex(m: *mut EeGeTerrainMesh, v: &EeGeTmRenderVertex, what: &str, i: usize) {
    trace(format!(
        "{what} {i} p {:08x} {:08x} {:08x} c {:08x} {:08x} {:08x} vis {:08x} fog {:08x} clip {:x} link {:x}",
        bits(v.point.x),
        bits(v.point.y),
        bits(v.point.z),
        bits(v.color[0]),
        bits(v.color[1]),
        bits(v.color[2]),
        bits(v.visibility),
        bits(v.fog),
        v.clip_flags,
        link_code(m, v.linked_visibility)
    ));
}

fn dump_frame(s: &Seq) {
    let m = s.m;
    let n_terrain = get(m, EeGeTmVal::TerrainMaterialCount);
    let n_water = get(m, EeGeTmVal::WaterMaterialCount);
    trace(format!(
        "frame tiles {} {} rows {} polys {} bl {} {} dim {} {} mats {} {}",
        get(m, EeGeTmVal::NumVisibleTiles),
        get(m, EeGeTmVal::NumVisibleTiles),
        get(m, EeGeTmVal::VisibleTileRows),
        get(m, EeGeTmVal::VisiblePolyCount),
        get(m, EeGeTmVal::BottomLeftX),
        get(m, EeGeTmVal::BottomLeftY),
        get(m, EeGeTmVal::VisibleTileWidth),
        get(m, EeGeTmVal::VisibleTileHeight),
        n_terrain,
        n_water
    ));
    for i in 0..get(m, EeGeTmVal::VisibleTileRows) {
        // SAFETY: the row exists
        let row = unsafe { ee_ge_tm_visible_row(&*m, i) };
        trace(format!("row {} {} {}", row[0], row[1], row[2]));
    }
    for water in 0..2 {
        let n = if water == 1 { n_water } else { n_terrain };
        for k in 0..n {
            let v = material(m, water == 1, k);
            let mut h = FNV;
            // SAFETY: the lists are the material's
            unsafe {
                for p in 0..v.polygon_count {
                    let q = &**v.polygons.add(p);
                    for c in 0..3 {
                        let w = [vertex_code(m, q.vertices[c]), bits(q.alpha[c]), bits(q.uv[c][0]), bits(q.uv[c][1])];
                        for x in w {
                            fnv(&mut h, &x.to_le_bytes());
                        }
                    }
                }
            }
            let mut nulls = 0;
            // SAFETY: as above
            unsafe {
                for p in 0..v.indices_length {
                    nulls += i32::from((*v.indices.add(p)).is_null());
                }
                for p in 0..v.strips_length {
                    nulls += i32::from((*v.strips.add(p)).is_null());
                }
            }
            trace(format!(
                "mat {water} {k} tex {} polys {} idx {} strips {} nulls {nulls} hash {h:016x}",
                tex_id(v.texture as usize),
                v.polygon_count,
                v.indices_length,
                v.strips_length
            ));
        }
    }
    let mut textures = vec![std::ptr::null_mut(); n_terrain as usize];
    let mut indices = vec![0; n_terrain as usize];
    // SAFETY: the arrays hold the material count
    let n = unsafe { ee_ge_tm_material_map(m, textures.as_mut_ptr(), indices.as_mut_ptr(), n_terrain as usize) };
    for i in 0..n {
        trace(format!("map {} {}", tex_id(textures[i] as usize), indices[i]));
    }
    for (cliff, name, vname) in [(false, "edge", "ev"), (true, "cliff", "cv")] {
        let count = get(m, if cliff { EeGeTmVal::CliffVertexCount } else { EeGeTmVal::EdgeVertexCount }) as usize;
        for i in 0..count {
            // SAFETY: i is below the count
            let (p, v) =
                unsafe { (*ee_ge_tm_edge_points(m, cliff).add(i), &**ee_ge_tm_edge_vertices(m, cliff).add(i)) };
            trace(format!("{name} {i} {:08x} {:08x} {:08x}", bits(p.x), bits(p.y), bits(p.z)));
            dump_vertex(m, v, vname, i);
        }
    }
}

fn dump_arrays(s: &Seq) {
    let m = s.m;
    let mut h = FNV;
    // SAFETY: the arrays are the mesh's
    unsafe {
        for water in [false, true] {
            fnv(&mut h, std::slice::from_raw_parts(ee_ge_tm_point_visibility(m, water), SIDE * SIDE));
        }
        for water in [false, true] {
            let a = std::slice::from_raw_parts(ee_ge_tm_render_vertices(m, water), SIDE * SIDE);
            for v in a {
                let w = [
                    bits(v.visibility),
                    bits(v.color[0]),
                    bits(v.point.x),
                    v.clip_flags as u32,
                    link_code(m, v.linked_visibility),
                ];
                for x in w {
                    fnv(&mut h, &x.to_le_bytes());
                }
            }
        }
    }
    trace(format!(
        "arrays {h:016x} water {:08x} space {:08x}",
        bits(get_f(m, EeGeTmVal::VisibleWaterPercentage)),
        bits(get_f(m, EeGeTmVal::VisibleSpacePercentage))
    ));
}

fn dump_state(s: &Seq) {
    let (m, t) = (s.m, &s.t);
    let mut h = FNV;
    let n = (s.w + s.h + 3) as u32;
    let edge = |x: i32, y: i32, e: MapEdge| u32::from(t.is_edge_tile(x, y, e));
    for y in 0..n {
        for x in 0..n {
            let mut w = [0u32; 8];
            w[0] = u32::from(t.is_valid_point(x, y));
            if w[0] != 0 {
                let pt: GeTmPoint = *t.point(x, y);
                w[1] = bits(pt.z);
                w[2] = pt.color_table_index as u32;
                w[3] = match pt.normal {
                    None => 0xffff_fffe,
                    Some(n) => match ee_base::math::ffi::quantized_table_index(n) {
                        Some(i) => i as u32,
                        None => 0xffff_ffff,
                    },
                };
                // SAFETY: the mesh is live
                let c = unsafe { (*m).vertex_color(t, x, y) };
                w[4] = bits(c[0]) ^ bits(c[1]).wrapping_mul(3) ^ bits(c[2]).wrapping_mul(7);
            }
            w[5] = u32::from(t.is_valid_tile(x, y));
            if w[5] != 0 {
                let tile: GeTmTile = *t.tile(x, y);
                w[6] = tile.texture_set_id as u32
                    | (tile.water_info as u32) << 8
                    | u32::from(tile.water_info & 0x7f != 0) << 16;
            }
            let space = u32::from(t.is_space_tile(x, y));
            let (lx, ly) = (x as i32, y as i32);
            w[7] = space
                | edge(lx, ly, MapEdge::Any) << 1
                | edge(lx, ly, MapEdge::Left) << 2
                | edge(lx, ly, MapEdge::Top) << 3
                | edge(lx, ly, MapEdge::Right) << 4
                | edge(lx, ly, MapEdge::Bottom) << 5;
            for v in w {
                fnv(&mut h, &v.to_le_bytes());
            }
        }
    }
    for i in 0..4 {
        let p = t.planes()[i];
        for v in [p.point.x, p.point.y, p.point.z, p.normal.x, p.normal.y, p.normal.z] {
            fnv(&mut h, &v.to_le_bytes());
        }
    }
    // SAFETY: the mesh is live
    let wc = unsafe { (*m).water_color() };
    trace(format!(
        "state {h:016x} z {:08x} {:08x} space {} gw {} cliffs {} water {:08x} {:08x} {:08x}",
        bits(t.minimum_z()),
        bits(t.maximum_z()),
        u32::from(t.is_space_map()),
        get(m, EeGeTmVal::GlobalWaterSetId),
        get(m, EeGeTmVal::SpaceCliffTextureCount),
        bits(wc[0]),
        bits(wc[1]),
        bits(wc[2])
    ));
}

fn make_viewport(s: &Seq) -> (GeViewport, bool) {
    let (tx, ty) = random_tile(s);
    let tz = f(-2.0, 12.0);
    let yaw = f(0.0, 6.2831853);
    let pitch = -f(0.06, 1.5);
    let far = r(7) == 0;
    let distance = if far { f(60.0, 260.0) } else { f(4.0, 90.0) };
    let ortho = r(5) == 0;
    let mut t = GeTransformation::IDENTITY;
    t.set_orientation(RotationOrder::Ypr, yaw, pitch, 0.0);
    let (dx, dy, dz) = (t.m[0][1], t.m[1][1], t.m[2][1]);
    t.m[0][3] = tx as f32 - dx * distance;
    t.m[1][3] = ty as f32 - dy * distance;
    t.m[2][3] = tz - dz * distance;
    let front = f(0.1, 3.0);
    let rear = if ortho {
        85.0
    } else if far {
        f(100.0, 300.0)
    } else {
        f(15.0, 120.0)
    };
    let fov = f(0.35, 1.3);
    let view = match r(3) {
        0 => GeRectangle { bottom: 768.0, left: 0.0, right: 1024.0, top: 0.0 },
        1 => GeRectangle { bottom: 480.0, left: 0.0, right: 640.0, top: 0.0 },
        _ => GeRectangle { bottom: 704.0, left: 128.0, right: 896.0, top: 64.0 },
    };
    let ow = (50 + r(850)) as i32;
    let oh = (50 + r(850)) as i32;
    let orect =
        GeRectangle { bottom: (oh / 2) as f32, left: (-ow / 2) as f32, right: (ow / 2) as f32, top: (-oh / 2) as f32 };
    (GeViewport::new(view, orect, t, front, rear, fov), ortho)
}

fn run_sequence(seq: i32) {
    W.with(|w| {
        let mut w = w.borrow_mut();
        w.rng = 0x9e37_79b9 ^ (seq as u32).wrapping_mul(7919);
    });
    let dt = 1000 + r(5000) as u32;
    W.with(|w| w.borrow_mut().time += dt);
    // SAFETY: the mock serves every operation
    let m = unsafe { ee_ge_tm_new(host, std::ptr::null_mut()) };
    // the terrain's fractal, seeded from the clock (`TMGetTime()`, traced as the driver's)
    let seed = W.with(|w| w.borrow().time);
    trace(format!("time {seed}"));
    let t = TerrainField::with_fractal(seed, Box::new(Fractal::new(seed)));
    let mut s = Seq { m, t, w: 0, h: 0, sets: Vec::new(), color_sets: 0, frames: 0 };
    trace(format!("seq {seq}"));
    let nsets = 1 + r(4) as i32;
    for i in 0..nsets {
        let mut handle = 0usize;
        let mut sid = 0;
        if !(i > 0 && r(10) == 0) {
            let width = 1 + r(3) as u32;
            let height = 1 + r(3) as u32;
            let coverage = 1 + r(4) as u32;
            let textures = (0..width * height).map(|_| tex_handle(r(48) as usize)).collect();
            W.with(|w| {
                let mut w = w.borrow_mut();
                w.set_ids += 1;
                sid = w.set_ids;
                w.sets.push(Set { id: sid, width, height, coverage, textures });
                handle = set_handle(w.sets.len() - 1);
            });
        }
        // SAFETY: the mesh is live
        let id = unsafe { ee_ge_tm_register_texture_set(&mut *m, handle as *mut c_void) };
        trace(format!("regset {sid} -> {id} 0"));
        if handle != 0 {
            s.sets.push(id);
        }
    }
    s.color_sets = 1 + r(3) as u32;
    for _ in 0..s.color_sets {
        let n = 1 + r(6);
        let c: Vec<u32> = (0..n).map(|_| r(256) as u32).collect();
        let id = s.t.register_color_set(&c);
        trace(format!("regcolors {id} 0"));
    }
    let n = r(300);
    let table: Vec<[f32; 3]> = (0..n).map(|_| [f(0.0, 1.0), f(0.0, 1.0), f(0.0, 1.0)]).collect();
    // SAFETY: the mesh is live
    unsafe { (*m).set_color_table(&table) };
    let cliffs: Vec<*mut c_void> = (0..13).map(|_| tex_handle(r(48) as usize) as *mut c_void).collect();
    // SAFETY: the mesh is live
    unsafe { ee_ge_tm_set_space_cliff_textures(m, cliffs.as_ptr(), cliffs.len()) };
    s.w = 1 + r(20) as i32;
    s.h = 1 + r(20) as i32;
    s.t.create_flat_mesh(s.w, s.h);
    trace(format!("flat {} {}", s.w, s.h));
    dump_state(&s);
    let space_map = r(4) == 0;
    let nops = 30 + r(90);
    for _ in 0..nops {
        let kind = r(24);
        match kind {
            0 | 1 => {
                let (x, y) = random_point(&s);
                let z = f(-3.0, 8.0);
                s.t.set_z(x, y, z);
                trace(format!("setz {x} {y} {:08x}", bits(z)));
            }
            2 => {
                let (x, y) = random_tile(&s);
                let id = s.sets[r(s.sets.len() as u32) as usize];
                s.t.set_texture_set(x, y, id as u8);
                trace(format!("settex {x} {y} {id}"));
            }
            3 => {
                let (x, y) = random_tile(&s);
                let w = r(2) != 0;
                s.t.set_is_water(x, y, w);
                trace(format!("setwater {x} {y} {}", w as i32));
            }
            4 => {
                if !space_map && r(3) != 0 {
                } else {
                    let (x, y) = random_tile(&s);
                    let sp = r(3) != 0;
                    s.t.set_is_space(x, y, sp);
                    trace(format!("setspace {x} {y} {}", sp as i32));
                }
            }
            5 => {
                let (x, y) = random_tile(&s);
                let v = r(0x80) as u8;
                s.t.set_water_info(x, y, v);
                trace(format!("setinfo {x} {y} {v}"));
            }
            6 => {
                let (x, y) = random_tile(&s);
                match r(3) {
                    0 => {
                        s.t.reference_tile(x, y);
                        trace(format!("reftile {x} {y}"));
                    }
                    1 => {
                        s.t.dereference_tile(x, y);
                        trace(format!("dereftile {x} {y}"));
                    }
                    _ => {
                        let c = r(4) as u32;
                        s.t.set_tile_reference_count(x, y, c as u16);
                        trace(format!("refcount {x} {y} {c}"));
                    }
                }
            }
            7 => {
                let (x, y) = random_tile(&s);
                s.t.compute_shorelines(x, y);
                trace(format!("shore {x} {y} info {}", s.t.tile(x, y).water_info));
            }
            8 => {
                let (x, y) = random_point(&s);
                s.t.compute_vertex_normal(x, y);
                trace(format!("normal {x} {y}"));
            }
            9 => {
                let (x, y) = random_point(&s);
                let c = r(256) as u8;
                s.t.set_color_index(x, y, c);
                trace(format!("colidx {x} {y} {c}"));
            }
            10 => {
                let (x, y) = random_point(&s);
                let c = r(s.color_sets as u32) as u32;
                s.t.set_color_set(x, y, c);
                trace(format!("colset {x} {y} {c} -> {}", s.t.point(x, y).color_table_index));
            }
            11 => {
                let (x, y) = random_point(&s);
                s.t.set_water_color_set(x, y);
                trace(format!("watercol {x} {y} -> {}", s.t.point(x, y).color_table_index));
            }
            12 => {
                let set = s.sets[r(s.sets.len() as u32) as usize];
                let col = r(s.color_sets as u32) as u32;
                let period = 1 + r(100) as u32;
                let scale = f(0.5, 4.0);
                // SAFETY: the set and the colours exist
                unsafe {
                    crate::ge::tmobj::EeGeTerrainMesh::set_global_water_state(m, &mut s.t, set, col, period, scale)
                };
                // SAFETY: the mesh is live
                let handle = unsafe { ee_ge_tm_texture_set(m, set) } as usize;
                s.frames = W.with(|w| {
                    let w = w.borrow();
                    let st = &w.sets[set_index(handle)];
                    st.width * st.height
                });
                trace(format!("waterstate {set} {col} {period} {:08x}", bits(scale)));
            }
            13 | 14 => {
                let px = f(0.0, (s.w + s.h) as f32);
                let py = f(0.0, (s.w + s.h) as f32);
                let pz = f(-2.0, 5.0);
                let (mut tx, mut ty) = s.t.closest_tile_to_point(Ge3DPoint { x: px, y: py, z: pz });
                trace(format!("closest point {tx} {ty}"));
                let ok = |x: i32, y: i32| s.t.is_valid_tile(x as u32, y as u32);
                if ok(tx, ty) && ok(tx + 1, ty) && ok(tx, ty + 1) {
                    let fx = tx as f32 + f(0.0, 0.99);
                    let fy = ty as f32 + f(0.0, 0.99);
                    let z = s.t.mesh_z(fx, fy);
                    let n = s.t.mesh_normal(fx, fy);
                    trace(format!("meshz {:08x} n {:08x} {:08x} {:08x}", bits(z), bits(n.x), bits(n.y), bits(n.z)));
                }
                let l0 = px + f(-5.0, 5.0);
                let l1 = py + f(-5.0, 5.0);
                let l2 = f(5.0, 30.0);
                let d0 = f(-10.0, 10.0);
                let d1 = f(-10.0, 10.0);
                let d2 = -f(5.0, 40.0);
                let line =
                    Ge3DLine { start: Ge3DPoint { x: l0, y: l1, z: l2 }, direction: GeVector { x: d0, y: d1, z: d2 } };
                (tx, ty) = s.t.closest_tile_to_line(&line);
                let (hit, d) = s.t.intersects(&line);
                let d = d.unwrap_or(-7.0f32);
                trace(format!("line {tx} {ty} hit {} {:08x}", hit as i32, bits(d)));
                let nv = 3 + r(6);
                let mut vol = Vec::new();
                for _ in 0..nv {
                    let v0 = f(-3.0, (s.w + s.h + 3) as f32);
                    let v1 = f(-3.0, (s.w + s.h + 3) as f32);
                    vol.push(Ge3DPoint { x: v0, y: v1, z: 0.0 });
                }
                let mut rows = vec![0 as i32; 3 * s.t.tile_row_count()];
                let mut b = [0 as i32; 4];
                let n = ee_ge_tm_rows_in_volume(&s.t, &vol, &mut rows, &mut b);
                trace(format!("volume {n} bounds {} {} {} {}", b[0], b[1], b[2], b[3]));
                for k in 0..n {
                    trace(format!("vrow {} {} {}", rows[3 * k], rows[3 * k + 1], rows[3 * k + 2]));
                }
            }
            15 | 16 => {
                let (v, ortho) = make_viewport(&s);
                // SAFETY: the mesh has rows
                unsafe { crate::ge::tmobj::EeGeTerrainMesh::update_visible_terrain(m, &s.t, &v, ortho) };
                trace(format!("visible {}", ortho as i32));
                dump_frame(&s);
                dump_arrays(&s);
            }
            17 => {
                let all = r(3) == 0;
                // SAFETY: the mesh is live
                unsafe { (*m).update_fog_of_war(&s.t, all) };
                trace("fog".to_string());
                dump_arrays(&s);
            }
            18 => {
                let dt = r(300) as u32;
                W.with(|w| w.borrow_mut().time += dt);
            }
            19 => {
                let mut file = MemFile { data: Vec::new(), pos: 0, limit: usize::MAX };
                if r(4) == 0 {
                    file.limit = r(200) as usize;
                }
                let result = s.t.save(&mut file);
                trace(format!("save {result} size {}", file.data.len()));
                let mut h = FNV;
                fnv(&mut h, &file.data);
                trace(format!("file {h:016x}"));
                if result == 0 {
                    if r(3) == 0 {
                        let keep = r(file.data.len() as u32) as usize;
                        file.data.truncate(keep);
                    }
                    file.pos = 0;
                    // SAFETY: the mesh is live
                    let valid = unsafe { (*m).valid_texture_sets() };
                    let lr = s.t.load(&mut file, &valid);
                    trace(format!("load {lr} at {}", file.pos));
                    dump_state(&s);
                }
            }
            20 => {
                let p = f(0.0, 1.0);
                // SAFETY: the mesh is live
                unsafe { ee_ge_tm_set_water_percentage(&mut *m, p) };
                trace(format!("waterpct {:08x}", bits(p)));
            }
            21 => {
                for _ in 0..6 {
                    let id = r(6) as u32;
                    let set = if id < nsets as u32 {
                        // SAFETY: the mesh is live
                        unsafe { ee_ge_tm_texture_set(m, id) as usize }
                    } else {
                        0
                    };
                    let sid = if set == 0 { 0 } else { W.with(|w| w.borrow().sets[set_index(set)].id) };
                    trace(format!("getset {id} {sid}"));
                }
            }
            _ => dump_state(&s),
        }
        if (kind == 12 || kind == 18) && s.frames > 0 && get(m, EeGeTmVal::WaterMaterialCount) >= s.frames {
            let dt = r(400) as u32;
            W.with(|w| w.borrow_mut().time += dt);
            // SAFETY: the mesh is live
            unsafe { crate::ge::tmobj::EeGeTerrainMesh::update_water_animation(m) };
            trace("wateranim".to_string());
            for k in 0..get(m, EeGeTmVal::WaterMaterialCount) {
                trace(format!("watermat {k} {}", tex_id(material(m, true, k).texture as usize)));
            }
        }
    }
    dump_state(&s);
    // the original's destructor: the texture sets deleted, the fractal freed, the textures released
    // SAFETY: the mesh is live, then freed once
    unsafe { crate::ge::tmobj::EeGeTerrainMesh::delete_texture_sets(m) };
    drop(s.t);
    // SAFETY: as above
    unsafe { crate::ge::tmobj::EeGeTerrainMesh::destroy(m) };
    trace("end".to_string());
}

#[test]
fn the_golden_sequences_replay_with_the_same_digests() {
    let _lock = super::tests::WATER_CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    WATER_LAST_TIME.store(0, Ordering::Relaxed);
    let mut out = String::new();
    let mut mismatches = Vec::new();
    for (seq, line) in GOLDEN.lines().take(SEQUENCES).enumerate() {
        W.with(|w| w.borrow_mut().hash = FNV);
        run_sequence(seq as i32);
        let h = W.with(|w| w.borrow().hash);
        let got = format!("{seq} {h:016x}");
        writeln!(out, "{got}").unwrap();
        if got != line.trim() {
            mismatches.push(format!("{got} (golden {line})"));
        }
    }
    assert!(mismatches.is_empty(), "{} of {SEQUENCES} differ: {mismatches:?}", mismatches.len());
}
