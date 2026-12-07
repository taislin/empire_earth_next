//! Golden values from the real C++ (`golden_math.txt`): a scratch program linked the unmodified GE math units and
//! `UMath.cpp` (the game build's objects, clang-cl -O1) and ran every function over inputs from a small LCG; for each
//! section it printed the case count, an FNV-1a digest of every output bit pattern, and the first six cases in full.
//! These tests draw the same inputs in the same order, call the C ABI the C++ forwarders call, and compare.
//!
//! Outputs the C++ leaves unwritten keep a sentinel (-12345.5), so "not written" is pinned too; the aliased calls
//! (an output that is also an input) are cases of their own.

use std::collections::HashMap;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::*;
use ee_base::math::um;
use ee_base::math::vector::{build_quantized_table, quantized_index, QUANT_COUNT};

const GOLDEN: &str = include_str!("golden_math.txt");
pub(crate) const SENTINEL: f32 = -12345.5;
const N: usize = 20000;
const SPECIALS: [f32; 18] = [
    0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 0.0001, -0.0001, 0.00001, 2.0, 3.1415927, -3.1415927, 1.5707964, 6.2831855, 100.0,
    0.9995, 0.99951, 1e-20,
];

/// The generator's LCG and draws, statement for statement.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 * (1.0 / 16777216.0)
    }

    fn v(&mut self, lo: f32, hi: f32) -> f32 {
        let draw = self.next();
        if draw & 15 == 0 {
            return SPECIALS[((draw >> 4) as usize) % SPECIALS.len()];
        }
        let unit = self.unit();
        lo + unit * (hi - lo)
    }

    fn point(&mut self, r: f32) -> Ge3DPoint {
        let x = self.v(-r, r);
        let y = self.v(-r, r);
        let z = self.v(-r, r);
        Ge3DPoint { x, y, z }
    }

    fn vector(&mut self, r: f32) -> GeVector {
        let x = self.v(-r, r);
        let y = self.v(-r, r);
        let z = self.v(-r, r);
        GeVector { x, y, z }
    }

    fn point2(&mut self, r: f32) -> Ge2DPoint {
        let x = self.v(-r, r);
        let y = self.v(-r, r);
        Ge2DPoint { x, y }
    }

    fn matrix(&mut self, r: f32) -> GeTransformation {
        let mut t = GeTransformation::default();
        for row in t.m.iter_mut() {
            for e in row.iter_mut() {
                *e = self.v(-r, r);
            }
        }
        t
    }

    fn rigid(&mut self) -> GeTransformation {
        let mut t = GeTransformation::IDENTITY;
        let y = self.v(-7.0, 7.0);
        let p = self.v(-7.0, 7.0);
        let r = self.v(-7.0, 7.0);
        t.set_orientation(RotationOrder::Ypr, y, p, r);
        t.m[0][3] = self.v(-500.0, 500.0);
        t.m[1][3] = self.v(-500.0, 500.0);
        t.m[2][3] = self.v(-50.0, 50.0);
        t
    }

    fn transformation(&mut self) -> GeTransformation {
        if self.next() & 1 != 0 {
            self.rigid()
        } else {
            self.matrix(2.0)
        }
    }
}

/// One section: the first cases as text (six here, four in the terrain file), an FNV-1a digest of all outputs.
pub(crate) struct Section {
    name: &'static str,
    count: usize,
    hash: u64,
    inputs: Vec<u32>,
    outputs: Vec<u32>,
    lines: String,
    shown: usize,
}

impl Section {
    pub(crate) fn new(name: &'static str) -> Self {
        Section {
            name,
            count: 0,
            hash: 0xcbf2_9ce4_8422_2325,
            inputs: Vec::new(),
            outputs: Vec::new(),
            lines: String::new(),
            shown: 6,
        }
    }

    pub(crate) fn showing(mut self, shown: usize) -> Self {
        self.shown = shown;
        self
    }

    pub(crate) fn i(&mut self, v: f32) {
        self.inputs.push(v.to_bits());
    }

    pub(crate) fn iu(&mut self, v: u32) {
        self.inputs.push(v);
    }

    pub(crate) fn o(&mut self, v: f32) {
        self.outputs.push(v.to_bits());
    }

    pub(crate) fn ou(&mut self, v: u32) {
        self.outputs.push(v);
    }

    pub(crate) fn ip(&mut self, p: Ge3DPoint) {
        self.i(p.x);
        self.i(p.y);
        self.i(p.z);
    }

    pub(crate) fn iv(&mut self, v: GeVector) {
        self.i(v.x);
        self.i(v.y);
        self.i(v.z);
    }

    pub(crate) fn op(&mut self, p: Ge3DPoint) {
        self.o(p.x);
        self.o(p.y);
        self.o(p.z);
    }

    pub(crate) fn ov(&mut self, v: GeVector) {
        self.o(v.x);
        self.o(v.y);
        self.o(v.z);
    }

    pub(crate) fn im(&mut self, t: &GeTransformation) {
        for row in t.m {
            for e in row {
                self.i(e);
            }
        }
    }

    pub(crate) fn om(&mut self, t: &GeTransformation) {
        for row in t.m {
            for e in row {
                self.o(e);
            }
        }
    }

    pub(crate) fn oq(&mut self, q: &GeQuaternion) {
        self.o(q.x);
        self.o(q.y);
        self.o(q.z);
        self.o(q.w);
    }

    pub(crate) fn end(&mut self) {
        for v in &self.outputs {
            for k in 0..4 {
                self.hash ^= u64::from((v >> (8 * k)) & 0xff);
                self.hash = self.hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        if self.count < self.shown {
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

    pub(crate) fn text(&self) -> String {
        format!("# {} {} {:016x}\n{}", self.name, self.count, self.hash, self.lines)
    }
}

/// The golden sections by name, as text.
fn golden_sections() -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    let mut current = None;
    for line in GOLDEN.lines() {
        if let Some(header) = line.strip_prefix("# ") {
            let name = header.split(' ').next().unwrap().to_string();
            out.insert(name.clone(), format!("{line}\n"));
            current = Some(name);
        } else if let Some(name) = &current {
            let text = out.get_mut(name).unwrap();
            text.push_str(line);
            text.push('\n');
        }
    }
    out
}

/// Runs the sections in the generator's order (they share one random stream) and returns their text.
fn run_all() -> Vec<Section> {
    let mut r = Rng(1);
    let mut all = Vec::new();

    let mut s = Section::new("umcos");
    for _ in 0..200_000 {
        let a = r.v(-20.0, 20.0);
        s.i(a);
        s.o(um::um_cos(a));
        s.o(um::um_sin(a));
        s.end();
    }
    all.push(s);

    let mut s = Section::new("umarccos");
    for _ in 0..200_000 {
        let a = r.v(-1.2, 1.2);
        s.i(a);
        s.o(um::um_arccos(a));
        s.end();
    }
    all.push(s);

    let mut s = Section::new("umarctan");
    for _ in 0..200_000 {
        let a = if r.next() & 1 != 0 { r.v(-3.0, 3.0) } else { r.v(-1e6, 1e6) };
        s.i(a);
        s.o(um::um_arctan(a));
        s.end();
    }
    all.push(s);

    let mut s = Section::new("umarctan2");
    for _ in 0..200_000 {
        let y = r.v(-100.0, 100.0);
        let x = r.v(-100.0, 100.0);
        s.i(y);
        s.i(x);
        s.o(um::um_arctan2(y, x));
        s.end();
    }
    all.push(s);

    let mut s = Section::new("umtan");
    for _ in 0..200_000 {
        let a = r.v(-10.0, 10.0);
        s.i(a);
        s.o(um::um_tan(a));
        s.end();
    }
    all.push(s);

    let mut s = Section::new("umquadratic");
    for _ in 0..N {
        let a = r.v(-10.0, 10.0);
        let b = r.v(-10.0, 10.0);
        let c = r.v(-10.0, 10.0);
        let (mut r1, mut r2) = (SENTINEL, SENTINEL);
        let ok = match um::um_quadratic(a, b, c) {
            Some((x1, x2)) => {
                r1 = x1;
                r2 = x2;
                true
            }
            None => false,
        };
        s.i(a);
        s.i(b);
        s.i(c);
        s.ou(ok as u32);
        s.o(r1);
        s.o(r2);
        s.end();
    }
    all.push(s);

    // ---- GE2DPoint
    let mut s = Section::new("2d_direction");
    for _ in 0..N {
        let p = r.point2(50.0);
        let a = r.point2(50.0);
        let b = r.point2(50.0);
        for v in [p.x, p.y, a.x, a.y, b.x, b.y] {
            s.i(v);
        }
        s.o(p.direction(a, b));
        s.end();
    }
    all.push(s);

    let mut s = Section::new("2d_distance");
    for _ in 0..N {
        let p = r.point2(500.0);
        let a = r.point2(500.0);
        for v in [p.x, p.y, a.x, a.y] {
            s.i(v);
        }
        s.o(p.distance_to(a));
        s.o(p.distance_to_squared(a));
        s.end();
    }
    all.push(s);

    let mut s = Section::new("2d_rotate");
    for _ in 0..N {
        let p = r.point2(50.0);
        let c = r.point2(50.0);
        let a = r.v(-7.0, 7.0);
        for v in [p.x, p.y, c.x, c.y, a] {
            s.i(v);
        }
        let o = p.rotated(a, c);
        s.o(o.x);
        s.o(o.y);
        let q = p.rotated(a, c);
        s.o(q.x);
        s.o(q.y);
        let rr = p.rotated(a, p);
        s.o(rr.x);
        s.o(rr.y);
        let w = p.rotated(a, p);
        s.o(w.x);
        s.o(w.y);
        s.end();
    }
    all.push(s);

    let mut s = Section::new("2d_interpolate");
    for _ in 0..5000 {
        let p = r.point2(20.0);
        let mut q = r.point2(20.0);
        // (a point within 0.0001 of p but not equal reads an uninitialized end in the C++: not drawn)
        if r.next() & 15 == 0 {
            q.x = p.x + 0.00005;
        }
        if r.next() & 7 == 0 {
            q.x = p.x;
        }
        if r.next() & 7 == 0 {
            q = p;
        }
        let step = 0.05 + r.unit() * 4.95; // no specials: a step of 0 or below never ends
        for v in [p.x, p.y, q.x, q.y, step] {
            s.i(v);
        }
        let mut out: Vec<Ge2DPoint> = Vec::new();
        p.interpolate_to(q, step, |pt| out.push(pt));
        s.ou(out.len() as u32);
        for e in out {
            s.o(e.x);
            s.o(e.y);
        }
        s.end();
    }
    all.push(s);

    // ---- GEVector
    let mut s = Section::new("vec_cross");
    for _ in 0..N {
        let a = r.vector(10.0);
        let b = r.vector(10.0);
        s.iv(a);
        s.iv(b);
        s.ov(a.cross(b));
        let mut a1 = a;
        a1.cross_aliased_left(b);
        s.ov(a1);
        let mut b1 = b;
        GeVector::cross_aliased_right(a, &mut b1);
        s.ov(b1);
        let mut a2 = a;
        a2.cross_aliased_both();
        s.ov(a2);
        s.o(a.magnitude());
        s.o(a.magnitude_squared());
        s.end();
    }
    all.push(s);

    let mut table = vec![GeVector::default(); QUANT_COUNT];
    build_quantized_table(&mut table);
    let mut s = Section::new("vec_quant_table");
    for (i, v) in table.iter().enumerate() {
        s.iu(i as u32);
        s.ov(*v);
        s.end();
    }
    all.push(s);

    let mut s = Section::new("vec_quant");
    for _ in 0..100_000 {
        let mut a = r.vector(5.0);
        if r.next() & 31 == 0 {
            a = GeVector::default();
        }
        if r.next() & 15 == 0 {
            a.z = 0.0;
        }
        if r.next() & 15 == 0 {
            a.x = 0.0;
        }
        s.iv(a);
        s.ou(quantized_index(a) as u32);
        s.end();
    }
    all.push(s);

    // ---- GE3DPoint
    let mut s = Section::new("3d_distance");
    for _ in 0..N {
        let a = r.point(500.0);
        let b = r.point(500.0);
        s.ip(a);
        s.ip(b);
        s.o(a.distance_to(b));
        s.o(a.distance_to_squared(b));
        s.end();
    }
    all.push(s);

    let mut s = Section::new("3d_interpolate");
    for _ in 0..5000 {
        let a = r.point(20.0);
        let mut b = r.point(20.0);
        if r.next() & 7 == 0 {
            b = a;
        }
        if r.next() & 7 == 0 {
            b.x = a.x;
        }
        if r.next() & 7 == 0 {
            b.y = a.y;
        }
        let step = 0.05 + r.unit() * 4.95; // no specials: a step of 0 or below never ends
        s.ip(a);
        s.ip(b);
        s.i(step);
        let mut out: Vec<Ge3DPoint> = Vec::new();
        a.interpolate_to(b, step, |pt| out.push(pt));
        s.ou(out.len() as u32);
        for e in out {
            s.op(e);
        }
        s.end();
    }
    all.push(s);

    // ---- GE3DLine
    let mut s = Section::new("line_point");
    for _ in 0..N {
        let start = r.point(20.0);
        let direction = r.vector(3.0);
        let l = Ge3DLine { start, direction };
        let p = r.point(20.0);
        let tol = r.v(0.0, 30.0);
        s.ip(start);
        s.iv(direction);
        s.ip(p);
        s.i(tol);
        let mut t = SENTINEL;
        let hit = match l.intersects_point(p, tol) {
            Some(v) => {
                t = v;
                true
            }
            None => false,
        };
        s.ou(hit as u32);
        s.o(t);
        s.end();
    }
    all.push(s);

    let mut s = Section::new("line_line");
    for _ in 0..N {
        let a_start = r.point(10.0);
        let mut a_dir = r.vector(3.0);
        let mut b_start = r.point(10.0);
        let mut b_dir = r.vector(3.0);
        if r.next() & 3 == 0 {
            a_dir.z = 0.0;
            b_dir.z = 0.0;
        }
        if r.next() & 7 == 0 {
            b_dir = a_dir;
        }
        if r.next() & 7 == 0 {
            b_start = a_start;
        }
        let a = Ge3DLine { start: a_start, direction: a_dir };
        let b = Ge3DLine { start: b_start, direction: b_dir };
        s.ip(a_start);
        s.iv(a_dir);
        s.ip(b_start);
        s.iv(b_dir);
        let (mut t, mut u) = (SENTINEL, SENTINEL);
        let hit = a.intersects_line(&b);
        if let Some((ta, tb)) = hit.params {
            t = ta;
            u = tb;
        }
        s.ou(hit.hit as u32);
        s.o(t);
        s.o(u);
        let (mut t, mut u) = (SENTINEL, SENTINEL);
        let hit2d = match a.intersects_in_2d(&b) {
            Some((ta, tb)) => {
                t = ta;
                u = tb;
                true
            }
            None => false,
        };
        s.ou(hit2d as u32);
        s.o(t);
        s.o(u);
        s.end();
    }
    all.push(s);

    let mut s = Section::new("line_plane");
    for _ in 0..N {
        let start = r.point(20.0);
        let mut direction = r.vector(3.0);
        let pp = r.point(20.0);
        let mut pn = r.vector(1.0);
        if r.next() & 7 == 0 {
            direction.z = 0.0;
            pn.z = 0.0;
        }
        let l = Ge3DLine { start, direction };
        let pl = Ge3DPlane { point: pp, normal: pn };
        s.ip(start);
        s.iv(direction);
        s.ip(pp);
        s.iv(pn);
        let mut t = SENTINEL;
        let hit = match l.intersects_plane(&pl) {
            Some(v) => {
                t = v;
                true
            }
            None => false,
        };
        s.ou(hit as u32);
        s.o(t);
        let x = r.v(-20.0, 20.0);
        s.i(x);
        let mut o = Ge3DPoint { x: SENTINEL, y: SENTINEL, z: SENTINEL };
        for axis in 0..3 {
            let mut t = SENTINEL;
            let solved = match axis {
                0 => l.solve_for_x(x),
                1 => l.solve_for_y(x),
                _ => l.solve_for_z(x),
            };
            let ok = match solved {
                Some(v) => {
                    t = v;
                    true
                }
                None => false,
            };
            s.ou(ok as u32);
            s.o(t);
            let mut t = SENTINEL;
            let solved_pt = match axis {
                0 => l.solve_for_x_point(x),
                1 => l.solve_for_y_point(x),
                _ => l.solve_for_z_point(x),
            };
            let ok = match solved_pt {
                Some((v, pt)) => {
                    t = v;
                    o = pt;
                    true
                }
                None => false,
            };
            s.ou(ok as u32);
            s.o(t);
            s.op(o);
        }
        s.end();
    }
    all.push(s);

    // ---- GE3DPlane
    let mut s = Section::new("plane");
    for _ in 0..N {
        let a = r.point(20.0);
        let b = r.point(20.0);
        let mut c = r.point(20.0);
        if r.next() & 15 == 0 {
            c = b;
        }
        s.ip(a);
        s.ip(b);
        s.ip(c);
        let p = Ge3DPlane::through(a, b, c);
        s.op(p.point);
        s.ov(p.normal);
        let qp = r.point(20.0);
        let mut qn = r.vector(1.0);
        if r.next() & 7 == 0 {
            qn = p.normal;
        }
        let q = Ge3DPlane { point: qp, normal: qn };
        s.ip(qp);
        s.iv(qn);
        let mut l = Ge3DLine {
            start: Ge3DPoint { x: SENTINEL, y: SENTINEL, z: SENTINEL },
            direction: GeVector { x: SENTINEL, y: SENTINEL, z: SENTINEL },
        };
        let hit = match p.intersects(&q) {
            Some(line) => {
                l = line;
                true
            }
            None => false,
        };
        s.ou(hit as u32);
        s.op(l.start);
        s.ov(l.direction);
        let mut x = r.point(20.0);
        if r.next() & 7 == 0 {
            x = a;
        }
        s.ip(x);
        s.ou(q.is_point_above(x) as u32);
        s.ou(q.is_point_below(x) as u32);
        s.ou(q.is_point_on_or_above(x) as u32);
        s.ou(q.is_point_on_or_below(x) as u32);
        s.ou(q.is_point_on(x) as u32);
        s.ou(p.is_point_on(x) as u32);
        s.end();
    }
    all.push(s);

    // ---- GETransformation
    let mut s = Section::new("t_apply");
    for _ in 0..N {
        let a = r.transformation();
        let b = r.transformation();
        s.im(&a);
        s.im(&b);
        let o = a.compose(&b);
        s.om(&o);
        let a1 = a.compose(&b);
        s.om(&a1);
        let b1 = a.compose(&b);
        s.om(&b1);
        let ls = r.point(20.0);
        let ld = r.vector(3.0);
        let l = Ge3DLine { start: ls, direction: ld };
        s.ip(ls);
        s.iv(ld);
        let lo = a.apply_line(&l);
        s.op(lo.start);
        s.ov(lo.direction);
        let pp = r.point(20.0);
        let pn = r.vector(1.0);
        let p = Ge3DPlane { point: pp, normal: pn };
        s.ip(pp);
        s.iv(pn);
        let po = a.apply_plane(&p);
        s.op(po.point);
        s.ov(po.normal);
        s.end();
    }
    all.push(s);

    let mut s = Section::new("t_angles");
    for _ in 0..N {
        let a = r.transformation();
        s.im(&a);
        let o = a.orientation();
        s.o(o.yaw);
        s.o(o.pitch);
        s.o(o.roll);
        s.o(a.yaw());
        s.o(a.pitch());
        s.o(a.roll());
        let p = r.point(500.0);
        let b = r.transformation();
        s.ip(p);
        s.im(&b);
        s.o(a.distance_to_point(p));
        s.o(a.distance_to(&b));
        s.o(a.distance_squared_to_point(p));
        s.o(a.distance_squared_to(&b));
        s.end();
    }
    all.push(s);

    let mut s = Section::new("t_inverse");
    for _ in 0..N {
        let a = r.transformation();
        s.im(&a);
        s.om(&a.inverse());
        let mut a1 = a;
        a1.make_inverse_aliased();
        s.om(&a1);
        let mut n = a;
        n.normalize();
        s.om(&n);
        s.end();
    }
    all.push(s);

    let mut s = Section::new("t_lookat");
    for _ in 0..N {
        let e = r.point(50.0);
        let mut t = r.point(50.0);
        let k = r.next() & 7;
        if k == 0 {
            t.x = e.x;
            t.y = e.y;
        }
        if k == 1 {
            t.x = e.x + 0.00001;
            t.y = e.y;
        }
        if k == 2 {
            t = e;
        }
        s.ip(e);
        s.ip(t);
        let mut m = r.matrix(1.0);
        s.im(&m);
        m.make_look_at(e, t);
        s.om(&m);
        s.end();
    }
    all.push(s);

    let mut s = Section::new("t_rotate");
    for _ in 0..N {
        let a = r.transformation();
        let y = r.v(-7.0, 7.0);
        let p = r.v(-7.0, 7.0);
        let rr = r.v(-7.0, 7.0);
        s.im(&a);
        s.i(y);
        s.i(p);
        s.i(rr);
        let mut b = a;
        b.revolve(y, p, rr);
        s.om(&b);
        b = a;
        b.rotate(y, p, rr);
        s.om(&b);
        b = a;
        b.scale(y, p, rr);
        s.om(&b);
        for order in [
            RotationOrder::Pry,
            RotationOrder::Pyr,
            RotationOrder::Rpy,
            RotationOrder::Ryp,
            RotationOrder::Ypr,
            RotationOrder::Yrp,
        ] {
            b = a;
            b.set_orientation(order, y, p, rr);
            s.om(&b);
        }
        s.end();
    }
    all.push(s);

    // ---- GEQuaternion, GEOrientation
    let mut s = Section::new("quat");
    for _ in 0..N {
        let a = r.transformation();
        s.im(&a);
        let q = GeQuaternion::from_transformation(&a);
        s.oq(&q);
        let b = r.matrix(3.0);
        s.im(&b);
        let b = q.to_transformation();
        s.om(&b);
        let x = r.v(-2.0, 2.0);
        let y = r.v(-2.0, 2.0);
        let z = r.v(-2.0, 2.0);
        let w = r.v(-2.0, 2.0);
        let mut rq = GeQuaternion { x, y, z, w };
        s.i(x);
        s.i(y);
        s.i(z);
        s.i(w);
        let mut n = rq;
        n.normalize();
        s.oq(&n);
        let t = r.v(-0.5, 1.5);
        s.i(t);
        if r.next() & 7 == 0 {
            rq = q;
        }
        let o = q.slerp(&n, t);
        s.oq(&o);
        let o = q.slerp(&rq, t);
        s.oq(&o);
        let q1 = q.slerp(&n, t);
        s.oq(&q1);
        let ey = r.v(-50.0, 50.0);
        let ep = r.v(-50.0, 50.0);
        let er = r.v(-50.0, 50.0);
        let mut e = GeOrientation { yaw: ey, pitch: ep, roll: er };
        s.i(ey);
        s.i(ep);
        s.i(er);
        e.normalize();
        s.o(e.yaw);
        s.o(e.pitch);
        s.o(e.roll);
        s.end();
    }
    all.push(s);

    // ---- GEBoundingBox
    let bbox = |a: Ge3DPoint, b: Ge3DPoint| {
        let mut x = GeBoundingBox { bottom_left_front: a, top_right_back: b, ..GeBoundingBox::default() };
        x.compute_dimensions();
        x
    };
    let mut s = Section::new("bbox");
    for _ in 0..N {
        let a = r.point(20.0);
        let b = r.point(20.0);
        s.ip(a);
        s.ip(b);
        let x = bbox(a, b);
        s.op(x.bottom_left_front);
        s.op(x.top_right_back);
        s.o(x.width);
        s.o(x.height);
        s.o(x.depth);
        let ya = r.point(20.0);
        let yb = r.point(20.0);
        let y = bbox(ya, yb);
        s.ip(ya);
        s.ip(yb);
        let mut p = r.point(22.0);
        if r.next() & 7 == 0 {
            p = x.top_right_back;
        }
        s.ip(p);
        s.ou(x.contains(p) as u32);
        s.ou(x.intersects(&y) as u32);
        let ls = r.point(30.0);
        let mut ld = r.vector(3.0);
        if r.next() & 3 == 0 {
            ld.y = 0.0;
        }
        let l = Ge3DLine { start: ls, direction: ld };
        s.ip(ls);
        s.iv(ld);
        let (hit, d) = x.intersects_line(&l);
        s.ou(hit as u32);
        s.o(d);
        let t = r.transformation();
        s.im(&t);
        let o = x.transform(&t);
        s.op(o.bottom_left_front);
        s.op(o.top_right_back);
        s.o(o.width);
        s.o(o.height);
        s.o(o.depth);
        s.end();
    }
    all.push(s);

    // ---- GERectangle
    let mut s = Section::new("rect");
    for _ in 0..N {
        let mut v = [0.0f32; 8];
        for e in v.iter_mut() {
            *e = r.v(-20.0, 20.0);
        }
        if r.next() & 3 == 0 {
            for k in [0, 4] {
                if v[k] > v[k + 2] {
                    v.swap(k, k + 2);
                }
                if v[k + 1] > v[k + 3] {
                    v.swap(k + 1, k + 3);
                }
            }
        }
        let a = GeRectangle::new(v[0], v[1], v[2], v[3]);
        let b = GeRectangle::new(v[4], v[5], v[6], v[7]);
        for e in v {
            s.i(e);
        }
        let out_rect = |s: &mut Section, r: &GeRectangle| {
            s.o(r.left);
            s.o(r.top);
            s.o(r.right);
            s.o(r.bottom);
        };
        let mut o = GeRectangle::new(SENTINEL, SENTINEL, SENTINEL, SENTINEL);
        let ok = match a.and(&b) {
            Some(rect) => {
                o = rect;
                true
            }
            None => false,
        };
        s.ou(ok as u32);
        out_rect(&mut s, &o);
        let mut c = a;
        s.ou(c.and_in_place(&b) as u32);
        out_rect(&mut s, &c);
        let existing = r.next() & 1;
        s.iu(existing);
        let mut pieces: Vec<GeRectangle> =
            vec![GeRectangle::new(SENTINEL, SENTINEL, SENTINEL, SENTINEL); existing as usize];
        let existing_len = pieces.len();
        a.remove_intersecting(&b, existing_len, |piece| pieces.push(piece));
        s.ou(pieces.len() as u32);
        for e in &pieces {
            out_rect(&mut s, e);
        }
        s.end();
    }
    all.push(s);

    all
}

#[test]
fn every_section_matches_the_cpp() {
    let golden = golden_sections();
    let sections = run_all();
    let mut failures = Vec::new();
    for s in &sections {
        let expected = golden.get(s.name).unwrap_or_else(|| panic!("no golden section {}", s.name));
        if &s.text() != expected {
            failures.push(format!("--- {}\nexpected:\n{}got:\n{}", s.name, expected, s.text()));
        }
    }
    assert_eq!(golden.len(), sections.len(), "the golden file has other sections");
    assert!(failures.is_empty(), "{} sections differ:\n{}", failures.len(), failures.join("\n"));
}
