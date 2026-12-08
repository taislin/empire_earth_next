//! Differential collision test: replays the original C++ `GEPhysicalModel` walk golden suite
//! (`golden_physical_walk.txt`, 4 worlds x 12 top models x 3,000 cases = 12,000 `line_walk` +
//! 12,000 `scaled_walk` cases from LCG seed 31) directly through [`CollisionStore`] and
//! [`CollisionModelId`], proving bit-for-bit parity between the old C++ `GEModel` walks and the
//! sim-owned `CollisionStore`.

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeBoundingBox, GeTransformation, GeVector};

use crate::geom::collision::{CollisionFrame, CollisionMaterial, CollisionModel, CollisionModelId, CollisionStore};
use crate::geom::physical_walk::{line_walk, scaled_walk, Placed};

const GOLDEN: &str = include_str!("golden_physical_walk.txt");
const WORLDS: u32 = 4;
const TOPS: u32 = 12;
const CASES: u32 = 3000;

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0
    }

    fn r(&mut self, lo: f32, hi: f32) -> f32 {
        let u = (self.next() >> 8) as f32 * (1.0 / 16777216.0);
        lo + u * (hi - lo)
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

    fn fold(h: &mut u64, v: u32) {
        for k in 0..4 {
            *h ^= u64::from((v >> (8 * k)) & 0xff);
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn end(&mut self) {
        for &v in &self.outputs {
            Self::fold(&mut self.hash, v);
        }
        if self.count < 4 {
            self.lines.push_str(self.name);
            for v in &self.inputs {
                self.lines.push_str(&format!(" {v:08x}"));
            }
            self.lines.push_str(" ->");
            for v in &self.outputs {
                self.lines.push_str(&format!(" {v:08x}"));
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

fn ypr(yaw: f32, pitch: f32, roll: f32) -> GeTransformation {
    let mut t = GeTransformation::IDENTITY;
    t.set_orientation(RotationOrder::Ypr, yaw, pitch, roll);
    t
}

fn set_position(t: &mut GeTransformation, x: f32, y: f32, z: f32) {
    t.m[0][3] = x;
    t.m[1][3] = y;
    t.m[2][3] = z;
}

/// Generates one procedural model hierarchy using the exact LCG draw order of the original C++
/// `GEPhysicalModel` golden driver and inserts every node into `store`.
fn generate_into_store(
    r: &mut Rng,
    store: &mut CollisionStore,
    depth: u32,
    frame_count: u32,
    has_parent: bool,
) -> CollisionModelId {
    let lod_count = 1 + r.next() % 4;
    let mats = 1 + r.next() % 3;
    let mut vertex_counts = Vec::with_capacity(mats as usize);
    let mut materials = Vec::with_capacity(mats as usize);
    let mut total = 0u32;
    for _ in 0..mats {
        let count = 3 + r.next() % 10;
        vertex_counts.push(count);
        materials.push(CollisionMaterial { vertex_start: total, lod_ranges: Vec::with_capacity(lod_count as usize) });
        total += count;
    }

    let mut lod_indices = vec![Vec::<u16>::new(); lod_count as usize];
    for indices in &mut lod_indices {
        for (k, mat) in materials.iter_mut().enumerate() {
            let mut count = if r.next() & 1 != 0 { 1 + r.next() % 8 } else { 30 + r.next() % 40 };
            if r.next().is_multiple_of(8) {
                count = 0;
            }
            let start = (indices.len() / 3) as u32;
            mat.lod_ranges.push((start, count));
            let vc = vertex_counts[k];
            for _ in 0..count {
                let a = (r.next() % vc) as u16;
                let b = (r.next() % vc) as u16;
                let c = (r.next() % vc) as u16;
                indices.extend_from_slice(&[a, b, c]);
            }
        }
    }

    let mut vertex_arrays = Vec::with_capacity(frame_count as usize);
    let mut frames = Vec::with_capacity(frame_count as usize);
    for frame_idx in 0..frame_count as usize {
        let mut points = Vec::with_capacity(total as usize);
        for _ in 0..total {
            let x = r.r(-3.0, 3.0);
            let y = r.r(-3.0, 3.0);
            let z = r.r(-3.0, 3.0);
            points.push(Ge3DPoint::new(x, y, z));
        }
        vertex_arrays.push(points);
        let mut t = GeTransformation::IDENTITY;
        if r.next() & 1 != 0 {
            let yaw = r.r(0.0, 6.3);
            let pitch = r.r(-1.0, 1.0);
            let roll = r.r(-1.0, 1.0);
            t = ypr(yaw, pitch, roll);
            let x = r.r(-2.0, 2.0);
            let y = r.r(-2.0, 2.0);
            let z = r.r(-2.0, 2.0);
            set_position(&mut t, x, y, z);
        }
        let radius = r.r(0.5, 7.0);
        let bx = r.r(-4.0, 0.0);
        let by = r.r(-4.0, 0.0);
        let bz = r.r(-4.0, 0.0);
        let tx = r.r(0.0, 4.0);
        let ty = r.r(0.0, 4.0);
        let tz = r.r(0.0, 4.0);
        let bbox = GeBoundingBox::new(Ge3DPoint::new(bx, by, bz), Ge3DPoint::new(tx, ty, tz));
        frames.push(CollisionFrame { internal_transform: t, radius, bbox, vertex_slot: Some(frame_idx) });
    }

    let cx = r.r(-1.0, 1.0);
    let cy = r.r(-1.0, 1.0);
    let cz = r.r(-1.0, 1.0);
    let center = Ge3DPoint::new(cx, cy, cz);

    let mut sub_models = Vec::new();
    if depth < 2 {
        let n = r.next() % 3;
        for _ in 0..n {
            sub_models.push(generate_into_store(r, store, depth + 1, frame_count, true));
        }
    }

    store.insert(CollisionModel {
        has_parent,
        center,
        lod_count,
        materials,
        lod_indices,
        vertex_arrays,
        frames,
        sub_models,
    })
}

fn placement(r: &mut Rng, near: Option<Ge3DPoint>) -> GeTransformation {
    let yaw = r.r(0.0, 6.3);
    let pitch = r.r(-0.5, 0.5);
    let roll = r.r(-0.5, 0.5);
    let mut t = ypr(yaw, pitch, roll);
    let (bx, by, bz) = near.map_or((0.0, 0.0, 1.5), |p| (p.x, p.y, p.z));
    let x = bx + r.r(-6.0, 6.0);
    let y = by + r.r(-6.0, 6.0);
    let z = bz + r.r(-1.5, 1.5);
    set_position(&mut t, x, y, z);
    t
}

fn run_collision_store() -> String {
    let mut r = Rng(31);
    let mut line_section = Section::new("pw_line");
    let mut scaled_section = Section::new("pw_scaled");
    let mut counts = Section::new("pw_counts");
    let mut tally = [0u32; 6];
    let mut store = CollisionStore::new();
    for world in 0..WORLDS {
        store.clear();
        let mut tops = Vec::new();
        let mut frames = Vec::new();
        for _ in 0..TOPS {
            let f = 1 + r.next() % 3;
            tops.push(generate_into_store(&mut r, &mut store, 0, f, false));
            frames.push(f);
        }
        for k in 0..CASES {
            let ia = (r.next() % TOPS) as usize;
            let ib = (r.next() % TOPS) as usize;
            let location = placement(&mut r, None);
            let mode = r.next() % 6;
            let scale = match mode {
                0 => 1.0,
                1 => 0.0,
                2 => 0.00005,
                _ => r.r(0.3, 3.0),
            };
            let frame = r.next() % frames[ia];
            let at = Ge3DPoint::new(location.m[0][3], location.m[1][3], location.m[2][3]);
            let sx = r.r(-15.0, 15.0);
            let sy = r.r(-15.0, 15.0);
            let sz = r.r(-2.0, 8.0);
            let ax = at.x + r.r(-4.0, 4.0);
            let ay = at.y + r.r(-4.0, 4.0);
            let az = at.z + r.r(-2.0, 2.0);
            let length = r.r(0.3, 2.0);
            let line = Ge3DLine {
                start: Ge3DPoint::new(sx, sy, sz),
                direction: GeVector::new((ax - sx) * length, (ay - sy) * length, (az - sz) * length),
            };
            let lod = r.next() % 3;
            let exact = r.next() & 1 != 0;
            let mut distance = -12345.0f32;
            let hit = line_walk(&store, scale, &location, tops[ia], frame, &line, lod, &mut distance, exact);
            line_section.inputs.extend([world, k, ia as u32, frame, lod, u32::from(exact), scale.to_bits()]);
            line_section.outputs.extend([u32::from(hit), distance.to_bits()]);
            tally[if hit { lod as usize } else { 3 }] += 1;
            line_section.end();

            let other_location = placement(&mut r, Some(at));
            let (x, y, z) = match r.next() % 4 {
                0 => (1.0, 1.0, 1.0),
                1 => {
                    let u = r.r(0.3, 3.0);
                    (u, u, u)
                }
                2 => {
                    let x = r.r(0.3, 3.0);
                    let y = r.r(0.3, 3.0);
                    let z = r.r(0.3, 3.0);
                    (x, y, z)
                }
                _ => {
                    let x = r.r(0.3, 3.0);
                    let z = r.r(0.3, 3.0);
                    (x, 0.0, z)
                }
            };
            let other_frame = r.next() % frames[ib];
            let lod2 = r.next() % 3;
            let exact2 = r.next() & 1 != 0;
            let this = Placed { location, model: tops[ia], scale, frame };
            let hit2 = scaled_walk(&store, &this, &other_location, tops[ib], other_frame, &line, exact2, lod2, x, y, z);
            scaled_section.inputs.extend([world, k, ia as u32, ib as u32, other_frame, lod2, u32::from(exact2)]);
            scaled_section.outputs.push(u32::from(hit2));
            tally[if hit2 { 4 } else { 5 }] += 1;
            scaled_section.end();
        }
    }
    counts.outputs.extend(tally);
    counts.end();
    line_section.text() + &scaled_section.text() + &counts.text()
}

/// The hits per section (line hits at LOD 0, 1, 2, line misses, scaled hits, scaled misses), from the golden.
fn golden_counts() -> Vec<u32> {
    let line = GOLDEN.lines().find(|l| l.starts_with("pw_counts")).expect("the counts line");
    line.split("->").nth(1).unwrap().split_whitespace().map(|v| u32::from_str_radix(v, 16).unwrap()).collect()
}

#[test]
fn collision_store_walks_match_original_cpp_ge_goldens_bit_for_bit() {
    let ours = run_collision_store();
    let golden: String = GOLDEN.replace("\r\n", "\n");
    for (a, b) in ours.lines().zip(golden.lines()) {
        assert_eq!(a, b);
    }
    assert_eq!(ours.lines().count(), golden.lines().count());
}

#[test]
fn golden_walk_cases_reach_every_branch() {
    let c = golden_counts();
    assert_eq!(c.len(), 6);
    for (k, &n) in c.iter().enumerate() {
        assert!(n > 100, "count {k} is {n}");
    }
}
