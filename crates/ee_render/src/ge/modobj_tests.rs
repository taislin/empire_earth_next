//! `modobj.rs`'s tests: the golden replay (`golden_gmod.txt`: the first sequences of the scratch driver over the
//! original GEModel.cpp and 'GEModel Load.cpp' with traced fakes) and a few direct checks of the object.
//!
//! The replay keeps a world of the driver's objects by construction serial (models, materials, textures, vertex and
//! polygon arrays as the fakes keep them; since R4.3 part 17 the reference-counted ones are C++-layout objects whose
//! counts and Rust objects the model reads in place, the materials are `smallobj.rs` objects and the `UString`s
//! C++-layout records: `cppobj::testing`), makes each "do" line's call on the Rust objects, writes every line the
//! fakes and the driver would write (the driver no longer traces what is done in place: references, the materials'
//! setters), and compares the whole sequence with the golden's. A "step" line is followed by each live model's digest, computed as the driver computes it through the
//! accessors. The decoded models come from the driver's generator (`modobj_cemgen.rs`).

use super::*;
use crate::ge::cppobj::{testing, CppCounted};
use crate::ge::model_store::{CemFrame, CemMaterial, CemPolygons, Counts};
use crate::ge::smallobj::{ee_ge_mat_destroy, ee_ge_mat_new, ee_ge_mat_texture, EeGeObjOp};
use std::cell::RefCell;
use std::collections::BTreeMap;

include!("modobj_cemgen.rs");

const GOLDEN: &str = include_str!("golden_gmod.txt");
const RASTERIZER: usize = 0x5000;
const TEXTURE_MANAGER: usize = 0x6000;
const MODEL_MANAGER: usize = 0x7000;

enum Kind {
    Model(*mut EeGeModel),
    Material(*mut EeGeMat),
    Texture,
    Vertices(Vec<Ge3DPoint>, Vec<GeVector>),
    Polygons(Vec<u32>),
}

struct Obj {
    serial: i32,
    kind: Kind,
    alive: bool,
}

#[derive(Default)]
struct World {
    /// By handle (a C++-layout object's address).
    objects: BTreeMap<usize, Obj>,
    serial: i32,
    screen_id: u32,
    caches: [BTreeMap<Vec<u8>, usize>; 2],
    /// Handles by serial.
    serials: BTreeMap<i32, usize>,
    out: Vec<String>,
}

thread_local! {
    static WORLD: RefCell<World> = RefCell::new(World::default());
}

fn with<R>(f: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with(|w| f(&mut w.borrow_mut()))
}

fn emit(line: String) {
    with(|w| w.out.push(line));
}

fn bits(f: f32) -> String {
    format!("{:08x}", f.to_bits())
}

fn name(o: usize) -> String {
    if o == 0 {
        return "0".into();
    }
    with(|w| match w.objects.get(&o) {
        None => "?".into(),
        Some(x) => {
            let c = match x.kind {
                Kind::Vertices(..) => 'V',
                Kind::Polygons(_) => 'P',
                _ => 'R',
            };
            format!("{c}{}{}", x.serial, if x.alive { "" } else { "+" })
        }
    })
}

/// A new object: a C++-layout reference-counted one (count 1) for a model, material or texture, a unique address
/// for an array. Its memory lives as long as the test (a dangling pointer still names its object, as the driver's).
fn new_object(kind: Kind) -> usize {
    let h = match kind {
        // (the size of a C++ array, cppobj::CppArray, whose Rust array is NULL: the model asks the host)
        Kind::Vertices(..) | Kind::Polygons(_) => Box::into_raw(Box::new([0u64; 4])) as usize,
        _ => testing::new_counted(std::ptr::null_mut()),
    };
    with(|w| {
        w.serial += 1;
        w.objects.insert(h, Obj { serial: w.serial, kind, alive: true });
        w.serials.insert(w.serial, h);
        h
    })
}

/// Stores a model's or material's Rust object in its C++-layout object (`mRust`).
fn set_rust(h: usize, rust: *mut c_void) {
    // SAFETY: a counted object of `new_object`
    unsafe { (*(h as *mut CppCounted)).rust = rust };
}

/// The object's reference count (`mReferenceCount`).
fn refs(h: usize) -> u32 {
    // SAFETY: a counted object of `new_object`
    unsafe { (*(h as *const CppCounted)).count }
}

fn set_refs(h: usize, n: u32) {
    // SAFETY: a counted object of `new_object`
    unsafe { (*(h as *mut CppCounted)).count = n };
}

/// A model object around its Rust object.
fn new_model(p: *mut EeGeModel, h: usize) {
    with(|w| w.objects.get_mut(&h).unwrap().kind = Kind::Model(p));
    set_rust(h, p as *mut c_void);
}

fn rust_of(h: usize) -> *mut EeGeModel {
    with(|w| match w.objects.get(&h).map(|o| &o.kind) {
        Some(Kind::Model(p)) => *p,
        _ => panic!("not a model: {h:#x}"),
    })
}

fn serial_addr(serial: &str) -> usize {
    let s = serial.trim_start_matches(['R', 'V', 'P']).parse::<i32>().unwrap();
    with(|w| w.serials[&s])
}

/// `UReferenceCounter::Dereference` (the fake's): the line, then the delete at 0.
fn deref(h: usize) {
    let left = refs(h) - 1;
    set_refs(h, left);
    emit(format!("deref {} {left}", name(h)));
    if left == 0 {
        let kind = with(|w| match w.objects[&h].kind {
            Kind::Model(p) => (p, std::ptr::null_mut()),
            Kind::Material(m) => (std::ptr::null_mut(), m),
            _ => (std::ptr::null_mut(), std::ptr::null_mut()),
        });
        // SAFETY: a live model's or material's object
        unsafe {
            if !kind.0.is_null() {
                EeGeModel::destroy(kind.0);
            }
            if !kind.1.is_null() {
                ee_ge_mat_destroy(kind.1);
            }
        }
        emit(format!("del {}", name(h)));
        with(|w| w.objects.get_mut(&h).unwrap().alive = false);
    }
}

fn string(p: usize) -> Vec<u8> {
    // SAFETY: a C++-layout `UString`
    unsafe { testing::text(p) }.into_bytes()
}

/// The materials' host (GEObjectHost's share): their names and their textures' releases.
unsafe fn object_host(_owner: *mut c_void, op: EeGeObjOp, obj: *mut c_void, _a: isize, _b: isize) -> isize {
    match op {
        EeGeObjOp::StrNew => testing::new_ustring_default() as isize,
        EeGeObjOp::StrDelete => {
            // SAFETY: a material's name
            unsafe { testing::delete_ustring(obj as usize) };
            0
        }
        EeGeObjOp::TexDereference => {
            deref(obj as usize);
            0
        }
        other => panic!("unexpected object op {other:?}"),
    }
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// The fakes and the C++'s other objects.
unsafe fn host(_owner: *mut c_void, op: EeGeModOp, obj: *mut c_void, a: isize, b: isize, c: isize) -> isize {
    let o = obj as usize;
    match op {
        EeGeModOp::RasterActive => RASTERIZER as isize,
        EeGeModOp::RasterVertexArray => {
            let n = b as u32;
            let h = new_object(Kind::Vertices(
                vec![Ge3DPoint::default(); n as usize],
                vec![GeVector::default(); n as usize],
            ));
            emit(format!("{} new f{} n{n}", name(h), a as u32));
            h as isize
        }
        EeGeModOp::RasterPolygonArray => {
            let n = a as u32;
            let h = new_object(Kind::Polygons(vec![0; n as usize * 3]));
            emit(format!("{} new n{n}", name(h)));
            h as isize
        }
        EeGeModOp::RasterScreenId => with(|w| w.screen_id) as isize,
        EeGeModOp::RasterTextureManager => (TEXTURE_MANAGER + a as usize) as isize,
        EeGeModOp::VertexDelete | EeGeModOp::PolygonDelete => {
            emit(format!("del {}", name(o)));
            with(|w| w.objects.get_mut(&o).unwrap().alive = false);
            0
        }
        EeGeModOp::VertexGather => {
            for i in 0..a as usize {
                let p = with(|w| match &w.objects[&o].kind {
                    Kind::Vertices(p, _) => p.get(i).copied().unwrap_or_default(),
                    _ => unreachable!(),
                });
                // SAFETY: the out array holds `a`
                unsafe { *(b as *mut Ge3DPoint).add(i) = p };
            }
            0
        }
        EeGeModOp::VertexGetPoint => {
            let p = with(|w| match &w.objects[&o].kind {
                Kind::Vertices(p, _) => p.get(a as usize).copied().unwrap_or_default(),
                _ => unreachable!(),
            });
            // SAFETY: an out point
            unsafe { *(b as *mut Ge3DPoint) = p };
            0
        }
        EeGeModOp::VertexGetNormal => {
            let n = with(|w| match &w.objects[&o].kind {
                Kind::Vertices(_, n) => n.get(a as usize).copied().unwrap_or_default(),
                _ => unreachable!(),
            });
            // SAFETY: an out vector
            unsafe { *(b as *mut GeVector) = n };
            0
        }
        EeGeModOp::VertexSetPoint => {
            // SAFETY: an in point
            let p = unsafe { *(b as *const Ge3DPoint) };
            emit(format!("{} pt {} {} {} {}", name(o), a as u32, bits(p.x), bits(p.y), bits(p.z)));
            with(|w| {
                if let Kind::Vertices(v, _) = &mut w.objects.get_mut(&o).unwrap().kind {
                    if let Some(s) = v.get_mut(a as usize) {
                        *s = p;
                    }
                }
            });
            0
        }
        EeGeModOp::VertexSetNormal => {
            // SAFETY: an in vector
            let n = unsafe { *(b as *const GeVector) };
            emit(format!("{} nm {} {} {} {}", name(o), a as u32, bits(n.x), bits(n.y), bits(n.z)));
            with(|w| {
                if let Kind::Vertices(_, v) = &mut w.objects.get_mut(&o).unwrap().kind {
                    if let Some(s) = v.get_mut(a as usize) {
                        *s = n;
                    }
                }
            });
            0
        }
        EeGeModOp::VertexSetUv => {
            // SAFETY: two floats
            let (u, v) = unsafe { (*(b as *const f32), *(b as *const f32).add(1)) };
            emit(format!("{} uv {} {} {}", name(o), a as u32, bits(u), bits(v)));
            0
        }
        EeGeModOp::VertexSize => with(|w| match &w.objects[&o].kind {
            Kind::Vertices(p, _) => p.len() as isize,
            _ => unreachable!(),
        }),
        EeGeModOp::VertexSizeOf => with(|w| match &w.objects[&o].kind {
            Kind::Vertices(p, _) => (0x20 + p.len() as u32 * 36) as isize,
            _ => unreachable!(),
        }),
        EeGeModOp::PolygonGather => {
            let v = with(|w| match &w.objects[&o].kind {
                Kind::Polygons(v) => v.clone(),
                _ => unreachable!(),
            });
            for k in 0..a as usize * 3 {
                // SAFETY: the out array holds `3 a`
                unsafe { *(b as *mut u32).add(k) = v.get(k).copied().unwrap_or(0) };
            }
            0
        }
        EeGeModOp::PolygonSetIndex => {
            emit(format!("{} i{c} {} {}", name(o), a as u32, b as u32));
            with(|w| {
                if let Kind::Polygons(v) = &mut w.objects.get_mut(&o).unwrap().kind {
                    if (a as usize) < v.len() / 3 {
                        v[a as usize * 3 + c as usize - 1] = b as u32;
                    }
                }
            });
            0
        }
        EeGeModOp::PolygonSizeOf => with(|w| match &w.objects[&o].kind {
            Kind::Polygons(v) => (0x10 + (v.len() / 3) as u32 * 12) as isize,
            _ => unreachable!(),
        }),
        EeGeModOp::MaterialNew => {
            let (screens, lods) = (a as u32, b as u32);
            let h = new_object(Kind::Material(std::ptr::null_mut()));
            // SAFETY: the materials' host serves the handle
            let m = unsafe { ee_ge_mat_new(object_host, h as *mut c_void, screens, lods) };
            with(|w| w.objects.get_mut(&h).unwrap().kind = Kind::Material(m));
            set_rust(h, m as *mut c_void);
            emit(format!("{} material s{screens} l{lods}", name(h)));
            h as isize
        }
        EeGeModOp::MaterialDereference | EeGeModOp::ModelBaseDereference => {
            deref(o);
            0
        }
        EeGeModOp::MaterialSizeOf => {
            let m: *mut EeGeMat = cppobj::counted(o);
            // SAFETY: a live material
            let (lods, screens) = unsafe {
                (ee_ge_mat_get(m, EeGeMatField::LodCount, 0), ee_ge_mat_get(m, EeGeMatField::ScreenCount, 0))
            };
            (0x48 + lods * 8 + screens * 4) as isize
        }
        EeGeModOp::ModelNew => {
            let h = new_object(Kind::Model(std::ptr::null_mut()));
            // SAFETY: the mock host serves the handle
            let p = unsafe { EeGeModel::create(host, h, o) };
            new_model(p, h);
            h as isize
        }
        EeGeModOp::ManagerRemove => {
            emit(format!("G{} remove {}", o - MODEL_MANAGER, name(a as usize)));
            deref(a as usize);
            0
        }
        EeGeModOp::StrNew => testing::new_ustring_default() as isize,
        EeGeModOp::StrDelete => {
            // SAFETY: from StrNew
            unsafe { testing::delete_ustring(o) };
            0
        }
        EeGeModOp::StrArrayNew => testing::new_ustring_array(a as usize) as isize,
        EeGeModOp::StrArrayDelete => {
            // SAFETY: from StrArrayNew
            unsafe { testing::delete_ustring_array(o) };
            0
        }
        EeGeModOp::TexLoad => {
            let k = o - TEXTURE_MANAGER;
            let n = string(a as usize);
            // SAFETY: the driver's description (its id)
            let d = unsafe { *(b as *const i32) };
            let t = if n.first() == Some(&b'x') {
                0
            } else if let Some(t) = with(|w| w.caches[k].get(&n).copied()) {
                t
            } else {
                let t = new_object(Kind::Texture);
                with(|w| w.caches[k].insert(n.clone(), t));
                t
            };
            emit(format!("TM{} load '{}' d{d} = {}", k + 1, text(&n), name(t)));
            t as isize
        }
        EeGeModOp::TexMinFilter | EeGeModOp::TexMagFilter | EeGeModOp::TexMipFilter => {
            let what = match op {
                EeGeModOp::TexMinFilter => "min",
                EeGeModOp::TexMagFilter => "mag",
                _ => "mip",
            };
            emit(format!("{} {what} {} {:x}", name(o), a as u32, b as u32));
            0
        }
    }
}

/// FNV-1a 64 as the driver's (values as eight bytes, floats by their bits, strings with their length).
struct Fnv(u64);

impl Fnv {
    fn u(&mut self, v: u64) {
        for i in 0..8 {
            self.0 ^= (v >> (i * 8)) & 0xff;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
    fn f(&mut self, f: f32) {
        self.u(f.to_bits() as u64);
    }
    fn s(&mut self, b: &[u8]) {
        self.u(b.len() as u64);
        for &c in b {
            self.0 ^= c as u64;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
    fn p(&mut self, p: Ge3DPoint) {
        self.f(p.x);
        self.f(p.y);
        self.f(p.z);
    }
    fn t(&mut self, t: &GeTransformation) {
        for r in 0..4 {
            for c in 0..4 {
                self.f(t.m[r][c]);
            }
        }
    }
}

fn serial_of(h: usize) -> i64 {
    if h == 0 {
        return 0;
    }
    with(|w| match w.objects.get(&h) {
        Some(o) if o.alive => o.serial as i64,
        _ => -1,
    })
}

fn first_of<T: PartialEq>(v: &[T], i: usize) -> usize {
    (0..i).find(|&k| v[k] == v[i]).unwrap_or(i)
}

/// The driver's digest of a model, through the object's accessors.
unsafe fn digest(h: usize) -> u64 {
    let p = rust_of(h);
    let mut f = Fnv(0xcbf29ce484222325);
    // SAFETY: a live model
    unsafe {
        let get = |v| ee_ge_mod_get(p, v) as usize;
        let ptr = |v| ee_ge_mod_ptr(p, v);
        f.u(refs(h) as u64);
        f.u(serial_of(get(EeGeModVal::Parent)) as u64);
        f.s(&string(ptr(EeGeModPtr::Name) as usize));
        let (frames, tags, mats) =
            (get(EeGeModVal::FrameCount), get(EeGeModVal::TagPointCount), get(EeGeModVal::MaterialCount));
        let (lods, subs) = (get(EeGeModVal::LodCount), get(EeGeModVal::SubModelCount));
        for v in [subs, frames, mats, get(EeGeModVal::PolygonCount), get(EeGeModVal::VertexCount), tags, lods] {
            f.u(v as u64);
        }
        f.u(get(EeGeModVal::CurrentFrame) as u64);
        f.u(get(EeGeModVal::NextFrame) as u64);
        f.f(ee_ge_mod_getf(p, EeGeModFloat::GraphicsScale));
        f.f(ee_ge_mod_getf(p, EeGeModFloat::Opacity));
        f.f(ee_ge_mod_getf(p, EeGeModFloat::FractionalFramePosition));
        for i in 0..6 {
            f.u(ee_ge_mod_clip(&*p, i) as u64);
        }
        for x in [EeGeModPtr::PreTransform, EeGeModPtr::PostTransform, EeGeModPtr::GraphicsTransform] {
            f.t(&*(ptr(x) as *const GeTransformation));
        }
        f.p(*(ptr(EeGeModPtr::Center) as *const Ge3DPoint));
        let shared = get(EeGeModVal::SharedFrameCount);
        f.u(shared as u64);
        for i in 0..shared {
            let (fr, off) = ee_ge_mod_shared_frame(&*p, i as u32);
            f.u(fr as u64);
            f.u(off as i64 as u64);
        }
        let it = ptr(EeGeModPtr::InternalTransforms) as *const GeTransformation;
        f.u(!it.is_null() as u64);
        for k in 0..if it.is_null() { 0 } else { frames } {
            f.t(&*it.add(k));
        }
        let b = ptr(EeGeModPtr::BoundingBoxes) as *const GeBoundingBox;
        f.u(!b.is_null() as u64);
        for k in 0..if b.is_null() { 0 } else { frames } {
            let x = *b.add(k);
            f.p(x.bottom_left_front);
            f.p(x.top_right_back);
            f.f(x.width);
            f.f(x.height);
            f.f(x.depth);
        }
        let g = ptr(EeGeModPtr::GraphicsBoundingBox) as usize;
        f.u(if g == 0 { 0xffff_ffff } else { (g.wrapping_sub(b as usize) as isize / 36) as i64 as u64 });
        let r = ptr(EeGeModPtr::BoundingRadii) as *const f32;
        f.u(!r.is_null() as u64);
        for k in 0..if r.is_null() { 0 } else { frames } {
            f.f(*r.add(k));
        }
        let ft = ptr(EeGeModPtr::FrameTagPoints) as *const *mut Ge3DPoint;
        let cur = ptr(EeGeModPtr::TagPoints) as *mut Ge3DPoint;
        let fts: Vec<*mut Ge3DPoint> =
            if ft.is_null() { Vec::new() } else { (0..frames).map(|k| *ft.add(k)).collect() };
        let which = fts.iter().position(|x| *x == cur).unwrap_or(0xffff);
        f.u(if cur.is_null() { 0xfffe } else { which as u64 });
        f.u(!ft.is_null() as u64);
        for k in 0..fts.len() {
            let first = first_of(&fts, k);
            f.u(first as u64);
            f.u(!fts[k].is_null() as u64);
            if first == k && !fts[k].is_null() {
                for i in 0..tags {
                    f.p(*fts[k].add(i));
                }
            }
        }
        let tn = ptr(EeGeModPtr::TagPointNames) as usize;
        f.u((tn != 0) as u64);
        for i in 0..if tn == 0 { 0 } else { tags } {
            f.s(&string(cppobj::str_at(tn, i)));
        }
        let ms = ptr(EeGeModPtr::Materials) as *const usize;
        let fnames = ptr(EeGeModPtr::TextureFilenames) as usize;
        f.u(!ms.is_null() as u64);
        f.u((fnames != 0) as u64);
        for i in 0..if ms.is_null() { 0 } else { mats } {
            let m = *ms.add(i);
            f.u(serial_of(m) as u64);
            let r: *mut EeGeMat = cppobj::counted(m);
            f.s(&string(ee_ge_mat_name(&*r) as usize));
            let screens = ee_ge_mat_get(r, EeGeMatField::ScreenCount, 0);
            f.u(screens as u64);
            for k in 0..screens {
                let x = ee_ge_mat_texture(r, k) as usize;
                f.u(serial_of(x) as u64);
                f.u(if x == 0 { 0 } else { refs(x) as u64 });
            }
            let lods = ee_ge_mat_get(r, EeGeMatField::LodCount, 0);
            f.u(lods as u64);
            for k in 0..lods {
                f.u(ee_ge_mat_get(r, EeGeMatField::PolygonStart, k) as u64);
                f.u(ee_ge_mat_get(r, EeGeMatField::PolygonLength, k) as u64);
            }
            for v in [EeGeMatField::VertexStart, EeGeMatField::VertexLength, EeGeMatField::TextureIndex] {
                f.u(ee_ge_mat_get(r, v, 0) as u64);
            }
            f.u(refs(m) as u64);
            if fnames != 0 {
                f.s(&string(cppobj::str_at(fnames, i)));
            }
        }
        let serial = |x: usize| with(|w| w.objects.get(&x).map_or(0, |o| o.serial as u64));
        let pa = ptr(EeGeModPtr::PolygonArrays) as *const usize;
        f.u(!pa.is_null() as u64);
        for l in 0..if pa.is_null() { 0 } else { lods } {
            f.u(serial(*pa.add(l)));
        }
        let va = ptr(EeGeModPtr::VertexArrays) as *const usize;
        f.u(!va.is_null() as u64);
        let vas: Vec<usize> = if va.is_null() { Vec::new() } else { (0..frames).map(|k| *va.add(k)).collect() };
        for k in 0..vas.len() {
            f.u(first_of(&vas, k) as u64);
            f.u(serial(vas[k]));
        }
        let sm = ptr(EeGeModPtr::SubModels) as *const usize;
        f.u(!sm.is_null() as u64);
        for i in 0..if sm.is_null() { 0 } else { subs } {
            f.u(serial_of(*sm.add(i)) as u64);
        }
        if frames != 0 {
            f.u((*p).size_of() as u64);
            for l in 0..lods {
                f.u((*p).polygon_count_at(l as u32) as u64);
            }
            f.u((*p).polygon_count_of_hierarchy(0) as u64);
        }
    }
    f.0
}

fn hex_float(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

fn quoted(line: &str) -> Vec<u8> {
    let a = line.find('\'').unwrap();
    let b = line.rfind('\'').unwrap();
    line.as_bytes()[a + 1..b].to_vec()
}

/// A "do" line's call.
unsafe fn run(line: &str) {
    emit(line.to_string());
    let w: Vec<&str> = line.split(' ').collect();
    let model = |i: usize| rust_of(serial_addr(w[i]));
    let num = |i: usize| w[i].parse::<u32>().unwrap();
    // SAFETY: live models named by the golden
    unsafe {
        match w[1] {
            "Begin" => with(|x| x.screen_id = num(2)),
            "Load" => {
                let manager = MODEL_MANAGER + w[2][1..].parse::<usize>().unwrap();
                let shared: Vec<(u32, i32)> = w[4..]
                    .iter()
                    .map(|e| {
                        let (a, b) = e.split_once(':').unwrap();
                        (a.parse().unwrap(), b.parse().unwrap())
                    })
                    .collect();
                let h = new_object(Kind::Model(std::ptr::null_mut()));
                let p = EeGeModel::create(host, h, manager);
                new_model(p, h);
                let cem = cem_random(w[3].parse().unwrap());
                let r = (*p).store_loaded(&cem, &shared);
                emit(format!("= {} {r}", name(h)));
            }
            "NewCounts" => {
                let counts = [num(2), num(3), num(4), num(5), num(6), num(7)];
                let at = line.rfind('\'').unwrap();
                let rest: Vec<&str> = line[at + 2..].split(' ').collect();
                let flags = rest[0][1..].parse::<u32>().unwrap();
                let manager = MODEL_MANAGER + rest[1][1..].parse::<usize>().unwrap();
                let n = testing::new_ustring(&text(&quoted(line)));
                let h = new_object(Kind::Model(std::ptr::null_mut()));
                let p = EeGeModel::create_with_counts(host, h, counts, n, flags, manager);
                testing::delete_ustring(n);
                new_model(p, h);
                emit(format!("= {}", name(h)));
            }
            "SetSub" => (*model(2)).set_sub_model(serial_addr(w[4]), num(3)),
            "Deref" => deref(serial_addr(w[2])),
            "Reference" => {
                let h = serial_addr(w[2]);
                set_refs(h, refs(h) + 1);
            }
            "Dereference" => EeGeModel::dereference(model(2)),
            "ComputeBoundingVolumes" => (*model(2)).compute_bounding_volumes(),
            "ComputeModelNormals" => EeGeModel::compute_normals(model(2)),
            "PrepareTransforms" => (*model(2)).prepare_transforms(),
            "RemoveScale" => (*model(2)).remove_scale(),
            "SortTagPoints" => (*model(2)).sort_tag_points(),
            "Verify" => emit(format!("= {}", (*model(2)).verify() as i32)),
            "PolygonCount" => {
                let (a, b) = ((*model(2)).polygon_count_at(num(3)), (*model(2)).polygon_count_of_hierarchy(num(3)));
                emit(format!("= {a} {b}"));
            }
            "SetFractional" => (*model(2)).set_fractional(hex_float(w[3])),
            "SetCurrentFrame" => (*model(2)).set_current_frame(num(3)),
            "SetNextFrame" => (*model(2)).set_next_frame(num(3)),
            "SetTexture" => {
                let t = if w[3] == "0" { 0 } else { serial_addr(w[3]) };
                (*model(2)).set_texture(t, num(4));
            }
            "LoadTextures" => {
                let d: i32 = w[3][1..].parse().unwrap();
                let r = (*model(2)).load_textures(&d as *const i32 as usize, num(4));
                emit(format!("= {r}"));
            }
            "SetOpacity" => (*model(2)).set_opacity(hex_float(w[3])),
            "SetClip" => ee_ge_mod_set_clip(&mut *model(2), num(3), w[4] == "1"),
            "SetScale" => ee_ge_mod_set_graphics_scale(model(2), hex_float(w[3])),
            "SetTransform" => {
                let mut t = GeTransformation::default();
                for k in 0..16 {
                    t.m[k / 4][k % 4] = hex_float(w[5 + k]);
                }
                let which = match w[3] {
                    "1" => EeGeModXf::Pre,
                    "2" => EeGeModXf::Post,
                    _ => EeGeModXf::Internal,
                };
                ee_ge_mod_set_transform(model(2), which, num(4), &t);
            }
            "SetTagPoint" => {
                let frame: i32 = w[3].parse().unwrap();
                let pt = Ge3DPoint::new(hex_float(w[5]), hex_float(w[6]), hex_float(w[7]));
                ee_ge_mod_set_tag_point(model(2), frame, num(4), &pt);
            }
            "SetTagPointName" | "SetTextureFilename" => {
                let which =
                    if w[1] == "SetTagPointName" { EeGeModPtr::TagPointNames } else { EeGeModPtr::TextureFilenames };
                let array = ee_ge_mod_ptr(model(2), which) as usize;
                cppobj::str_set_bytes(cppobj::str_at(array, num(3) as usize), &quoted(line));
            }
            "SizeOf" => emit(format!("= {}", (*model(2)).size_of())),
            other => panic!("unknown op {other}"),
        }
    }
}

fn step() {
    emit("step".into());
    // by serial, as the driver's live objects
    let models: Vec<usize> = with(|w| {
        w.serials
            .values()
            .filter(|h| w.objects[*h].alive && matches!(w.objects[*h].kind, Kind::Model(_)))
            .copied()
            .collect()
    });
    for h in models {
        // SAFETY: a live model
        let d = unsafe { digest(h) };
        emit(format!("M {} {d:016x}", name(h)));
    }
}

/// Replays sequence lines; returns the first difference.
fn replay(lines: &[&str]) -> Option<String> {
    with(|w| *w = World::default());
    for l in lines {
        if l.starts_with("do ") {
            // SAFETY: the golden names live models
            unsafe { run(l) };
        } else if *l == "step" {
            step();
        } else if *l == "end" {
            emit("end".into());
        } else if l.starts_with("left ") {
            let n = with(|w| {
                w.objects
                    .values()
                    .filter(|o| o.alive && !matches!(o.kind, Kind::Texture | Kind::Vertices(..) | Kind::Polygons(_)))
                    .count()
            });
            emit(format!("left {n}"));
        }
    }
    let out = with(|w| std::mem::take(&mut w.out));
    for (i, l) in lines.iter().enumerate() {
        let got = out.get(i).map(String::as_str).unwrap_or("<none>");
        if got != *l {
            return Some(format!("line {i}: want [{l}] got [{got}]"));
        }
    }
    if out.len() != lines.len() {
        return Some(format!("{} lines, the golden has {}", out.len(), lines.len()));
    }
    None
}

#[test]
fn the_golden_replays() {
    let mut sequences: BTreeMap<u32, Vec<&str>> = BTreeMap::new();
    for line in GOLDEN.lines() {
        let (s, l) = line.split_once("| ").unwrap();
        sequences.entry(s.parse().unwrap()).or_default().push(l);
    }
    assert!(sequences.len() >= 20);
    for (s, lines) in &sequences {
        if let Some(e) = replay(lines) {
            panic!("sequence {s}: {e}");
        }
    }
}

/// A model built from counts: the arrays, the unit boxes, identity transforms, the materials on one screen more
/// than the rasterizer's id.
#[test]
fn a_counts_model_allocates_its_arrays() {
    with(|w| *w = World::default());
    let h = new_object(Kind::Model(std::ptr::null_mut()));
    let n = testing::new_ustring("m");
    // SAFETY: the mock host
    unsafe {
        let p = EeGeModel::create_with_counts(host, h, [2, 3, 1, 2, 2, 0], n, 1, MODEL_MANAGER + 1);
        new_model(p, h);
        assert_eq!(ee_ge_mod_get(p, EeGeModVal::FrameCount), 2);
        let b = &*(ee_ge_mod_ptr(p, EeGeModPtr::BoundingBoxes) as *const GeBoundingBox);
        assert_eq!((b.width, b.height, b.depth), (1.0, 1.0, 1.0));
        assert_eq!(
            *(ee_ge_mod_ptr(p, EeGeModPtr::InternalTransforms) as *const GeTransformation),
            GeTransformation::IDENTITY
        );
        assert_eq!(ee_ge_mod_ptr(p, EeGeModPtr::GraphicsBoundingBox), ee_ge_mod_ptr(p, EeGeModPtr::BoundingBoxes));
        assert_eq!(
            ee_ge_mod_ptr(p, EeGeModPtr::TagPoints),
            *(ee_ge_mod_ptr(p, EeGeModPtr::FrameTagPoints) as *const *mut c_void)
        );
        assert_eq!(string(ee_ge_mod_ptr(p, EeGeModPtr::Name) as usize), b"m");
        deref(h);
        testing::delete_ustring(n);
    }
    let out = with(|w| std::mem::take(&mut w.out));
    assert_eq!(out[0], "V2 new f1 n3");
    assert_eq!(out[3], "R5 material s1 l1");
    assert!(out.iter().any(|l| l == "deref R5 0"));
    assert_eq!(out.last().unwrap(), "del R1");
}

/// Dereference: above two references one is dropped; at two or one the model asks its manager to remove it.
#[test]
fn dereference_asks_the_manager_at_the_last_outside_reference() {
    with(|w| *w = World::default());
    let h = new_object(Kind::Model(std::ptr::null_mut()));
    // SAFETY: the mock host
    unsafe {
        let p = EeGeModel::create(host, h, MODEL_MANAGER + 2);
        new_model(p, h);
        set_refs(h, 3);
        EeGeModel::dereference(p);
        assert_eq!(with(|w| std::mem::take(&mut w.out)), vec!["deref R1 2"]);
        EeGeModel::dereference(p);
        assert_eq!(with(|w| std::mem::take(&mut w.out)), vec!["deref R1 1", "G2 remove R1", "deref R1 0", "del R1"]);
    }
}

/// SizeOf's pointer terms are the build's pointer size; an empty model's polygon count is 0.
#[test]
fn size_of_counts_pointers_at_the_builds_size() {
    with(|w| *w = World::default());
    let h = new_object(Kind::Model(std::ptr::null_mut()));
    let n = testing::new_ustring("");
    // SAFETY: the mock host
    unsafe {
        let p = EeGeModel::create_with_counts(host, h, [1, 0, 0, 0, 1, 0], n, 0, MODEL_MANAGER + 1);
        new_model(p, h);
        let size = (*p).size_of();
        let name = cppobj::str_size_of(ee_ge_mod_ptr(p, EeGeModPtr::Name) as usize);
        // 0xd8 + the name + transforms 0x40 + LOD pointer + 4 + polygons 0x1c + 8 + vertices 0x20 + box and radius
        // 0x28 + 0x14 + 4 + frame pointer + 0x60
        let expect = 0xd8 + name + 0x40 + POINTER + 4 + 0x1c + 8 + 0x20 + 0x28 + 0x14 + 4 + POINTER + 0x60;
        assert_eq!(size, expect);
        assert_eq!((*p).polygon_count_at(0), 0);
        EeGeModel::destroy(p);
        testing::delete_ustring(n);
    }
}

/// SetSubModel: the old sub-model's parent is cleared and its reference dropped; the new one is referenced and
/// parented.
#[test]
fn set_sub_model_moves_the_parent() {
    with(|w| *w = World::default());
    let n = testing::new_ustring("");
    // SAFETY: the mock host
    unsafe {
        let mut made = Vec::new();
        for counts in [[1, 1, 0, 0, 1, 1], [1, 1, 0, 0, 1, 0], [1, 1, 0, 0, 1, 0]] {
            let h = new_object(Kind::Model(std::ptr::null_mut()));
            let p = EeGeModel::create_with_counts(host, h, counts, n, 0, MODEL_MANAGER + 1);
            new_model(p, h);
            made.push((h, p));
        }
        let [(parent, pp), (first, fp), (second, sp)] = [made[0], made[1], made[2]];
        (*pp).set_sub_model(first, 0);
        assert_eq!(ee_ge_mod_get(fp, EeGeModVal::Parent) as usize, parent);
        (*pp).set_sub_model(second, 0);
        assert_eq!(ee_ge_mod_get(fp, EeGeModVal::Parent), 0);
        assert_eq!(ee_ge_mod_get(sp, EeGeModVal::Parent) as usize, parent);
        assert_eq!(refs(first), 1);
        assert_eq!(refs(second), 2);
        testing::delete_ustring(n);
    }
}

/// R4.5b step 1: a setter on a sub-model writes its root's draw state at the sub-model's path (the index in each
/// parent's sub-model array), and the model's own transforms stay as loaded.
#[test]
fn with_root_draw_finds_the_root_and_the_sub_model_path() {
    with(|w| *w = World::default());
    let n = testing::new_ustring("");
    // SAFETY: the mock host
    unsafe {
        let mut made = Vec::new();
        for counts in [[1, 1, 0, 0, 1, 2], [1, 1, 0, 0, 1, 1], [1, 1, 0, 0, 1, 0]] {
            let h = new_object(Kind::Model(std::ptr::null_mut()));
            let p = EeGeModel::create_with_counts(host, h, counts, n, 0, MODEL_MANAGER + 1);
            new_model(p, h);
            made.push((h, p));
        }
        let [(_, root), (child, cp), (grandchild, gp)] = [made[0], made[1], made[2]];
        (*root).set_sub_model(child, 1);
        (*cp).set_sub_model(grandchild, 0);
        assert_eq!(EeGeModel::with_root_draw(gp, |_, path| path.to_vec()), [1, 0]);
        assert_eq!(EeGeModel::with_root_draw(cp, |_, path| path.to_vec()), [1]);
        assert!(EeGeModel::with_root_draw(root, |_, path| path.is_empty()));
        let mut turned = GeTransformation::IDENTITY;
        turned.m[0][3] = 4.0;
        EeGeModel::with_root_draw(gp, |d, path| d.set_pre(path, turned.m));
        EeGeModel::with_root_draw(root, |d, path| d.set_opacity(path, 0.5));
        let d = (*root).draw_state();
        assert_eq!(d.node(&[1, 0]).and_then(|o| o.pre_transform), Some(turned.m));
        assert_eq!(d.opacity, 0.5);
        assert_eq!(
            *(ee_ge_mod_ptr(gp, EeGeModPtr::PreTransform) as *const GeTransformation),
            GeTransformation::IDENTITY
        );
        assert_eq!((*gp).draw_state(), &crate::renderer::model_store::ModelDrawState::default());
        testing::delete_ustring(n);
    }
}

/// PrepareTransforms scales the 3x3 of internal x pre by the graphics scale, the sub-models' too.
#[test]
fn prepare_transforms_applies_the_graphics_scale() {
    with(|w| *w = World::default());
    let n = testing::new_ustring("");
    let h = new_object(Kind::Model(std::ptr::null_mut()));
    // SAFETY: the mock host
    unsafe {
        let p = EeGeModel::create_with_counts(host, h, [1, 1, 0, 0, 1, 0], n, 0, MODEL_MANAGER + 1);
        new_model(p, h);
        ee_ge_mod_set_graphics_scale(p, 2.0);
        (*p).prepare_transforms();
        let t = *(ee_ge_mod_ptr(p, EeGeModPtr::GraphicsTransform) as *const GeTransformation);
        assert_eq!((t.m[0][0], t.m[1][1], t.m[2][2], t.m[3][3]), (2.0, 2.0, 2.0, 1.0));
        EeGeModel::destroy(p);
        testing::delete_ustring(n);
    }
}

#[test]
fn the_arrays_calls_go_to_their_rust_arrays() {
    use crate::ge::vertarr::{ee_ge_pa_destroy, ee_ge_va_destroy};
    use crate::ge::vertarr::{ee_ge_pa_index, ee_ge_pa_indices, ee_ge_pa_new, ee_ge_va_new, ee_ge_va_vertices};
    // SAFETY: the arrays live until the end; the C++ objects are their layout (data, Rust array)
    unsafe {
        let v = ee_ge_va_new(0, 3);
        let va = cppobj::CppArray { data: ee_ge_va_vertices(&mut *v), rust: v as *mut c_void };
        let obj = &va as *const cppobj::CppArray as usize;
        let point = Ge3DPoint::new(1.0, 2.0, 3.0);
        assert_eq!(
            EeGeModel::array_op(EeGeModOp::VertexSetPoint, obj, 2, &point as *const Ge3DPoint as isize, 0),
            Some(0)
        );
        let mut points = [Ge3DPoint::default(); 3];
        EeGeModel::array_op(EeGeModOp::VertexGather, obj, 3, points.as_mut_ptr() as isize, 0);
        assert_eq!(points[2], point);
        assert_eq!(EeGeModel::array_op(EeGeModOp::VertexSize, obj, 0, 0, 0), Some(3));
        assert_eq!(EeGeModel::array_op(EeGeModOp::VertexSizeOf, obj, 0, 0, 0), Some(3 * 0x20 + 8));
        assert_eq!(EeGeModel::array_op(EeGeModOp::MaterialNew, obj, 0, 0, 0), None);
        let p = ee_ge_pa_new(2);
        let pa = cppobj::CppArray { data: ee_ge_pa_indices(&mut *p) as *mut c_void, rust: p as *mut c_void };
        let obj = &pa as *const cppobj::CppArray as usize;
        EeGeModel::array_op(EeGeModOp::PolygonSetIndex, obj, 1, 7, 2);
        assert_eq!(ee_ge_pa_index(&*p, 1, 1), 7);
        let mut indices = [0u32; 6];
        EeGeModel::array_op(EeGeModOp::PolygonGather, obj, 2, indices.as_mut_ptr() as isize, 0);
        assert_eq!(indices, [0, 0, 0, 0, 7, 0]);
        assert_eq!(EeGeModel::array_op(EeGeModOp::PolygonSizeOf, obj, 0, 0, 0), Some(2 * 3 * 2 + 12));
        let none = cppobj::CppArray { data: ptr::null_mut(), rust: ptr::null_mut() };
        assert_eq!(
            EeGeModel::array_op(EeGeModOp::VertexSize, &none as *const cppobj::CppArray as usize, 0, 0, 0),
            None
        );
        ee_ge_va_destroy(v);
        ee_ge_pa_destroy(p);
    }
}

#[test]
fn store_loaded_marks_root_static_loaded_for_lazy_registration() {
    with(|w| *w = World::default());
    let n = testing::new_ustring("");
    let h = new_object(Kind::Model(std::ptr::null_mut()));
    // SAFETY: the mock host
    unsafe {
        let p = EeGeModel::create(host, h, MODEL_MANAGER + 1);
        new_model(p, h);
        assert!(!(*p).is_static_loaded(), "fresh procedural model is not static_loaded");
        let cem = CemModel {
            result: 0,
            counts: Some(Counts { polygon: 1, vertex: 3, tag_point: 0, material: 1, frame: 1, sub_model: 0, lod: 1 }),
            name: b"early_preload".to_vec(),
            center: vec![0.0, 0.0, 0.0],
            lods: vec![CemPolygons { created: None, indices: vec![0, 1, 2] }],
            materials: vec![CemMaterial {
                name: b"mat0".to_vec(),
                values: vec![0, 0, 1, 0, 3],
                texture_filename: Vec::new(),
            }],
            tag_point_names: Vec::new(),
            frames: vec![CemFrame {
                radius: Some(1.0),
                target: 0,
                points: vec![
                    Ge3DPoint::new(0.0, 0.0, 0.0),
                    Ge3DPoint::new(1.0, 0.0, 0.0),
                    Ge3DPoint::new(0.0, 1.0, 0.0),
                ],
                normals: vec![GeVector::new(0.0, 0.0, 1.0); 3],
                uvs: vec![[0.0, 0.0]; 3],
                tag_points: Vec::new(),
                transform: vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                bbox: vec![0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
            }],
            sub_models: Vec::new(),
        };
        assert_eq!((*p).store_loaded(&cem, &[]), 0);
        assert!((*p).is_static_loaded(), "root model populated by store_loaded is marked static_loaded");
        EeGeModel::destroy(p);
        testing::delete_ustring(n);
    }
}

/// A self-contained test host for `EeGeModel::store_loaded` backed by real `CppArray`s (`EeGeVertexArray`,
/// `EeGePolygonArray`), real `EeGeMat`s, and real child `EeGeModel`s so tests can exercise `EeGeModel::mesh_key`,
/// `EeGeModel::mesh_data`, and `EeGeModel::destroy` on actual GE arrays.
unsafe fn real_array_host(
    _owner: *mut c_void,
    op: EeGeModOp,
    obj: *mut c_void,
    a: isize,
    b: isize,
    _c: isize,
) -> isize {
    use crate::ge::vertarr::{
        ee_ge_pa_destroy, ee_ge_pa_indices, ee_ge_pa_new, ee_ge_va_destroy, ee_ge_va_new, ee_ge_va_vertices,
    };
    let o = obj as usize;
    match op {
        EeGeModOp::RasterActive => RASTERIZER as isize,
        EeGeModOp::RasterScreenId => 0,
        EeGeModOp::RasterVertexArray => {
            let v = ee_ge_va_new(a as u32, b as u32);
            let boxed = Box::new(cppobj::CppArray { data: ee_ge_va_vertices(&mut *v), rust: v as *mut c_void });
            Box::into_raw(boxed) as isize
        }
        EeGeModOp::RasterPolygonArray => {
            let p = ee_ge_pa_new(a as u32);
            let boxed =
                Box::new(cppobj::CppArray { data: ee_ge_pa_indices(&mut *p) as *mut c_void, rust: p as *mut c_void });
            Box::into_raw(boxed) as isize
        }
        EeGeModOp::VertexDelete => {
            let arr = Box::from_raw(o as *mut cppobj::CppArray);
            if !arr.rust.is_null() {
                ee_ge_va_destroy(arr.rust.cast());
            }
            0
        }
        EeGeModOp::PolygonDelete => {
            let arr = Box::from_raw(o as *mut cppobj::CppArray);
            if !arr.rust.is_null() {
                ee_ge_pa_destroy(arr.rust.cast());
            }
            0
        }
        EeGeModOp::MaterialNew => {
            let (screens, lods) = (a as u32, b as u32);
            let h = testing::new_counted(std::ptr::null_mut());
            let m = ee_ge_mat_new(object_host, h as *mut c_void, screens, lods);
            (*(h as *mut CppCounted)).rust = m as *mut c_void;
            h as isize
        }
        EeGeModOp::MaterialDereference => {
            let c = &mut *(o as *mut CppCounted);
            c.count = c.count.saturating_sub(1);
            if c.count == 0 && !c.rust.is_null() {
                let m = c.rust.cast::<EeGeMat>();
                c.rust = std::ptr::null_mut();
                ee_ge_mat_destroy(m);
            }
            0
        }
        EeGeModOp::ModelBaseDereference => {
            let c = &mut *(o as *mut CppCounted);
            c.count = c.count.saturating_sub(1);
            if c.count == 0 && !c.rust.is_null() {
                let m = c.rust.cast::<EeGeModel>();
                c.rust = std::ptr::null_mut();
                EeGeModel::destroy(m);
            }
            0
        }
        EeGeModOp::ModelNew => {
            let h = testing::new_counted(std::ptr::null_mut());
            let p = EeGeModel::create(real_array_host, h, o);
            (*(h as *mut CppCounted)).rust = p as *mut c_void;
            h as isize
        }
        EeGeModOp::ManagerRemove => {
            let c = &mut *(a as usize as *mut CppCounted);
            c.count = c.count.saturating_sub(1);
            if c.count == 0 && !c.rust.is_null() {
                let m = c.rust.cast::<EeGeModel>();
                c.rust = std::ptr::null_mut();
                EeGeModel::destroy(m);
            }
            0
        }
        EeGeModOp::StrNew => testing::new_ustring_default() as isize,
        EeGeModOp::StrDelete => {
            testing::delete_ustring(o);
            0
        }
        EeGeModOp::StrArrayNew => testing::new_ustring_array(a as usize) as isize,
        EeGeModOp::StrArrayDelete => {
            testing::delete_ustring_array(o);
            0
        }
        other => panic!("unexpected op in real_array_host: {other:?}"),
    }
}

/// Allocates a root `EeGeModel` backed by real GE vertex/polygon arrays and populates it via `store_loaded`.
pub(crate) unsafe fn load_real_ge_model(cem: &CemModel, shared: &[(u32, i32)]) -> (usize, *mut EeGeModel) {
    let h = testing::new_counted(std::ptr::null_mut());
    let p = EeGeModel::create(real_array_host, h, MODEL_MANAGER + 1);
    (*(h as *mut CppCounted)).rust = p as *mut c_void;
    assert_eq!((*p).store_loaded(cem, shared), 0);
    (h, p)
}

#[test]
fn lazy_static_from_ge_model_matches_eager_register_cem_model() {
    use crate::renderer::gltf_mesh::{LoadedModel, LoadedNode};
    use crate::renderer::Renderer;

    let child_cem = CemModel {
        result: 0,
        counts: Some(Counts { polygon: 1, vertex: 3, tag_point: 0, material: 1, frame: 2, sub_model: 0, lod: 1 }),
        name: b"turret_sub".to_vec(),
        center: vec![0.5, 0.25, 1.0],
        lods: vec![CemPolygons { created: None, indices: vec![0, 1, 2] }],
        materials: vec![CemMaterial {
            name: b"sub_mat".to_vec(),
            values: vec![0, 0, 1, 0, 3],
            texture_filename: Vec::new(),
        }],
        tag_point_names: Vec::new(),
        frames: vec![
            CemFrame {
                radius: Some(1.5),
                target: 0,
                points: vec![
                    Ge3DPoint::new(0.0, 0.0, 0.0),
                    Ge3DPoint::new(1.0, 0.0, 0.0),
                    Ge3DPoint::new(0.0, 1.0, 0.5),
                ],
                normals: vec![GeVector::new(0.0, 0.0, 1.0); 3],
                uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
                tag_points: Vec::new(),
                transform: vec![1.0, 0.0, 0.0, 2.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                bbox: vec![0.0, 0.0, 0.0, 1.0, 1.0, 0.5],
            },
            CemFrame {
                radius: Some(2.0),
                target: 1,
                points: vec![
                    Ge3DPoint::new(0.0, 0.0, 0.25),
                    Ge3DPoint::new(1.5, 0.0, 0.25),
                    Ge3DPoint::new(0.0, 1.5, 0.75),
                ],
                normals: vec![GeVector::new(0.0, 1.0, 0.0); 3],
                uvs: vec![[0.1, 0.1], [0.9, 0.1], [0.1, 0.9]],
                tag_points: Vec::new(),
                transform: vec![1.0, 0.0, 0.0, 4.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                bbox: vec![0.0, 0.0, 0.25, 1.5, 1.5, 0.75],
            },
        ],
        sub_models: Vec::new(),
    };

    let root_cem = CemModel {
        result: 0,
        counts: Some(Counts { polygon: 2, vertex: 4, tag_point: 0, material: 2, frame: 2, sub_model: 1, lod: 2 }),
        name: b"tank_root".to_vec(),
        center: vec![0.1, 0.2, 0.3],
        lods: vec![
            CemPolygons { created: None, indices: vec![0, 1, 2, 0, 2, 3] },
            CemPolygons { created: Some(1), indices: vec![0, 1, 3] },
        ],
        materials: vec![
            CemMaterial { name: b"hull_mat".to_vec(), values: vec![0, 0, 1, 0, 1, 0, 3], texture_filename: Vec::new() },
            CemMaterial { name: b"trim_mat".to_vec(), values: vec![0, 1, 1, 0, 0, 1, 3], texture_filename: Vec::new() },
        ],
        tag_point_names: Vec::new(),
        frames: vec![
            CemFrame {
                radius: Some(3.0),
                target: 0,
                points: vec![
                    Ge3DPoint::new(-1.0, -1.0, 0.0),
                    Ge3DPoint::new(1.0, -1.0, 0.0),
                    Ge3DPoint::new(1.0, 1.0, 0.0),
                    Ge3DPoint::new(-1.0, 1.0, 0.0),
                ],
                normals: vec![GeVector::new(0.0, 0.0, 1.0); 4],
                uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                tag_points: Vec::new(),
                transform: vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                bbox: vec![-1.0, -1.0, 0.0, 1.0, 1.0, 0.0],
            },
            CemFrame {
                radius: Some(3.5),
                target: 1,
                points: vec![
                    Ge3DPoint::new(-1.2, -1.2, 0.5),
                    Ge3DPoint::new(1.2, -1.2, 0.5),
                    Ge3DPoint::new(1.2, 1.2, 0.5),
                    Ge3DPoint::new(-1.2, 1.2, 0.5),
                ],
                normals: vec![GeVector::new(0.0, 0.0, 1.0); 4],
                uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                tag_points: Vec::new(),
                transform: vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                bbox: vec![-1.2, -1.2, 0.5, 1.2, 1.2, 0.5],
            },
        ],
        sub_models: vec![child_cem],
    };

    // 1. Eager registration directly from CemModel.
    let mut eager_ren = Renderer::new();
    let eager_id = eager_ren.register_cem_model(&root_cem, &[]).expect("eager register_cem_model");

    // 2. Lazy static registration built from `EeGeModel::mesh_key` / `build_loaded_node` (as in ro_models.rs).
    let mut lazy_ren = Renderer::new();
    // SAFETY: real_array_host backs all GE arrays and materials for the duration of this test.
    unsafe {
        let (root_handle, root_ptr) = load_real_ge_model(&root_cem, &[]);
        assert!((*root_ptr).is_static_loaded());

        // BFS matching ro_models.rs's lazy static hierarchy builder.
        let mut proc_nodes: Vec<(*mut c_void, Option<usize>)> = vec![(root_handle as *mut c_void, None)];
        let mut proc_keys = vec![(*root_ptr).mesh_key(&[])];
        let mut queue: Vec<(*mut c_void, usize, Vec<u32>)> = Vec::new();
        for (sub_i, sub_ptr) in (*root_ptr).sub_model_ptrs() {
            queue.push((sub_ptr, 0, vec![sub_i as u32]));
        }
        let mut qi = 0;
        while qi < queue.len() {
            let (sub_ptr, parent_idx, path) = (queue[qi].0, queue[qi].1, queue[qi].2.clone());
            let idx = proc_nodes.len();
            let m = &mut *cppobj::counted::<EeGeModel>(sub_ptr.addr());
            proc_keys.push(m.mesh_key(&path));
            proc_nodes.push((sub_ptr, Some(parent_idx)));
            for (sub_i, child_ptr) in m.sub_model_ptrs() {
                let mut sub_path = path.clone();
                sub_path.push(sub_i as u32);
                queue.push((child_ptr, idx, sub_path));
            }
            qi += 1;
        }

        let lazy_id = lazy_ren
            .register_static_loaded(|meshes| {
                let mut built: Vec<Option<LoadedNode>> = proc_nodes
                    .iter()
                    .zip(proc_keys.iter())
                    .map(|(&(raw_handle, _), key)| {
                        let m = &*cppobj::counted::<EeGeModel>(raw_handle.addr());
                        Some(m.build_loaded_node(key, meshes))
                    })
                    .collect();
                for idx in (1..built.len()).rev() {
                    if let Some(mut child) = built[idx].take() {
                        child.sub_models.reverse();
                        if let Some(p) = proc_nodes[idx].1 {
                            if let Some(parent_node) = built[p].as_mut() {
                                parent_node.sub_models.push(child);
                            }
                        }
                    }
                }
                let mut root = built.first_mut()?.take()?;
                root.sub_models.reverse();
                Some(LoadedModel { root })
            })
            .expect("lazy register_static_loaded");

        assert!(eager_ren.model_store().is_static(eager_id));
        assert!(lazy_ren.model_store().is_static(lazy_id));

        fn assert_nodes_match(
            eager: &LoadedNode,
            lazy: &LoadedNode,
            eager_meshes: &mut crate::renderer::models::MeshTable,
            lazy_meshes: &mut crate::renderer::models::MeshTable,
        ) {
            assert_eq!(lazy.name, eager.name, "node name");
            assert_eq!(lazy.key, eager.key, "MeshKey (including content_hash)");
            assert_eq!(lazy.center, eager.center, "center");
            assert_eq!(lazy.frame_radii, eager.frame_radii, "frame_radii");
            assert_eq!(lazy.frame_boxes, eager.frame_boxes, "frame_boxes");
            assert_eq!(lazy.internal_transforms, eager.internal_transforms, "internal_transforms");
            assert_eq!(lazy.lods, eager.lods, "lods");
            assert_eq!(lazy.frame_count, eager.frame_count, "frame_count");
            assert_eq!(lazy.vertex_count, eager.vertex_count, "vertex_count");
            assert_eq!(lazy.materials.len(), eager.materials.len(), "material count");
            for (lm, em) in lazy.materials.iter().zip(eager.materials.iter()) {
                assert_eq!(lm.name, em.name, "material name");
                assert_eq!(lm.texture_filename, em.texture_filename, "material texture_filename");
                assert_eq!(lm.texture_index, em.texture_index, "material texture_index");
                assert_eq!(lm.diffuse, em.diffuse, "material diffuse");
                assert_eq!(lm.opacity, em.opacity, "material opacity");
                assert_eq!(lm.lod_ranges, em.lod_ranges, "material lod_ranges");
                assert_eq!(lm.vertex_start, em.vertex_start, "material vertex_start");
                assert_eq!(lm.vertex_count, em.vertex_count, "material vertex_count");
            }
            let edata = eager_meshes.take_data(eager.mesh).expect("eager mesh data");
            let ldata = lazy_meshes.take_data(lazy.mesh).expect("lazy mesh data");
            assert_eq!(ldata, edata, "MeshData (vertices, indices, lods)");
            assert_eq!(lazy.sub_models.len(), eager.sub_models.len(), "sub_model count");
            for (ls, es) in lazy.sub_models.iter().zip(eager.sub_models.iter()) {
                assert_nodes_match(es, ls, eager_meshes, lazy_meshes);
            }
        }

        let eager_loaded = eager_ren.model_store().get(eager_id).unwrap().clone();
        let lazy_loaded = lazy_ren.model_store().get(lazy_id).unwrap().clone();
        assert_nodes_match(
            &eager_loaded.root,
            &lazy_loaded.root,
            eager_ren.models_parts().0,
            lazy_ren.models_parts().0,
        );

        EeGeModel::destroy(root_ptr);
    }
}

thread_local! {
    static TEST_RENDERER: RefCell<Option<(crate::renderer::Renderer, bool)>> = const { RefCell::new(None) };
}

pub(super) fn with_initialized_test_renderer<R>(f: impl FnOnce(&mut crate::renderer::Renderer) -> R) -> Option<R> {
    TEST_RENDERER.with(|cell| cell.borrow_mut().as_mut().map(|(r, _)| f(r)))
}

pub(super) fn with_active_test_renderer<R>(f: impl FnOnce(&mut crate::renderer::Renderer) -> R) -> Option<R> {
    TEST_RENDERER.with(|cell| cell.borrow_mut().as_mut().filter(|(_, active)| *active).map(|(r, _)| f(r)))
}

#[test]
fn store_loaded_and_destroy_unregister_static_and_dynamic_models() {
    use crate::renderer::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use crate::renderer::models::MeshKey;
    use crate::renderer::shadows::static_shadow_mesh;
    use crate::renderer::Renderer;

    struct ResetTestRenderer;
    impl Drop for ResetTestRenderer {
        fn drop(&mut self) {
            TEST_RENDERER.with(|cell| *cell.borrow_mut() = None);
        }
    }
    let _reset = ResetTestRenderer;
    TEST_RENDERER.with(|cell| *cell.borrow_mut() = Some((Renderer::new(), true)));

    let with_test_ren = |f: &dyn Fn(&mut Renderer)| {
        TEST_RENDERER.with(|cell| f(&mut cell.borrow_mut().as_mut().unwrap().0));
    };

    let cem = CemModel {
        result: 0,
        counts: Some(Counts { polygon: 1, vertex: 3, tag_point: 0, material: 1, frame: 1, sub_model: 0, lod: 1 }),
        name: b"teardown_test".to_vec(),
        center: vec![0.0, 0.0, 0.0],
        lods: vec![CemPolygons { created: None, indices: vec![0, 1, 2] }],
        materials: vec![CemMaterial {
            name: b"mat0".to_vec(),
            values: vec![0, 0, 1, 0, 3],
            texture_filename: Vec::new(),
        }],
        tag_point_names: Vec::new(),
        frames: vec![CemFrame {
            radius: Some(1.0),
            target: 0,
            points: vec![Ge3DPoint::new(0.0, 0.0, 0.0), Ge3DPoint::new(1.0, 0.0, 0.0), Ge3DPoint::new(0.0, 1.0, 0.0)],
            normals: vec![GeVector::new(0.0, 0.0, 1.0); 3],
            uvs: vec![[0.0, 0.0]; 3],
            tag_points: Vec::new(),
            transform: vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            bbox: vec![0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        }],
        sub_models: Vec::new(),
    };

    let make_dyn_id = |tag: u64| {
        let key = MeshKey {
            name: b"teardown_dyn".to_vec(),
            vertices: 4,
            frames: 1,
            polygons: 2,
            content_hash: tag,
            ..MeshKey::default()
        };
        TEST_RENDERER.with(|cell| {
            let mut slot = cell.borrow_mut();
            let (r, _) = slot.as_mut().unwrap();
            r.sync_dynamic_model(None, std::slice::from_ref(&key), |meshes| {
                let mesh = meshes.id(key.clone(), static_shadow_mesh);
                let lods = meshes.get(mesh).unwrap().lods.clone();
                Some(LoadedModel {
                    root: LoadedNode {
                        mesh,
                        key: key.clone(),
                        name: b"teardown_dyn".to_vec(),
                        center: [0.0; 3],
                        frame_radii: vec![1.0],
                        frame_boxes: vec![ModelBounds::UNIT],
                        internal_transforms: vec![crate::renderer::gltf_mesh::IDENTITY_TRANSFORM],
                        lods,
                        materials: vec![LoadedMaterial { lod_ranges: vec![(0, 2)], ..Default::default() }],
                        frame_count: 1,
                        vertex_count: 4,
                        sub_models: vec![],
                    },
                })
            })
            .expect("dynamic model registered")
        })
    };

    // SAFETY: real_array_host backs all GE arrays and materials for the duration of this test.
    unsafe {
        // 1. Initial `store_loaded` with active renderer registers a static ModelId immediately.
        let (_h, p) = load_real_ge_model(&cem, &[]);
        let initial_static = (*p).render_model_id().expect("store_loaded registers static ModelId when active");
        let old_dyn = make_dyn_id(0x1111);
        (*p).set_dynamic_render_model_id(Some(old_dyn));
        with_test_ren(&|r| {
            assert!(r.model_store().is_static(initial_static));
            assert!(r.model_store().is_dynamic(old_dyn));
        });

        // 2. Reloading via `store_loaded` unregisters BOTH the old static slot and the stale dynamic slot,
        //    clears `dynamic_render_model_id`, and registers a fresh static slot.
        assert_eq!((*p).store_loaded(&cem, &[]), 0);
        let reloaded_static = (*p).render_model_id().expect("reloaded static ModelId");
        assert_ne!(reloaded_static, initial_static);
        assert_eq!((*p).dynamic_render_model_id(), None, "store_loaded clears stale dynamic handle");
        with_test_ren(&|r| {
            assert!(r.model_store().get(initial_static).is_none(), "store_loaded unregistered old static slot");
            assert!(r.model_store().get(old_dyn).is_none(), "store_loaded unregistered stale dynamic slot");
            assert!(r.model_store().is_static(reloaded_static), "new static slot is registered");
        });

        // 3. Simulate DirectDraw teardown (initialized renderer, active = false): `EeGeModel::destroy` must still
        //    unregister both its static and dynamic ModelIds via `with_initialized_renderer`.
        let destroy_dyn = make_dyn_id(0x2222);
        (*p).set_dynamic_render_model_id(Some(destroy_dyn));
        TEST_RENDERER.with(|cell| cell.borrow_mut().as_mut().unwrap().1 = false);

        EeGeModel::destroy(p);
        with_test_ren(&|r| {
            assert!(r.model_store().get(reloaded_static).is_none(), "destroy unregistered static slot");
            assert!(r.model_store().get(destroy_dyn).is_none(), "destroy unregistered dynamic slot");
        });
    }
}

#[test]
fn mesh_key_caches_steady_calls_and_invalidates_on_vertex_uv_and_index_writes() {
    use crate::ge::model_store::{CemFrame, CemMaterial, CemModel, CemPolygons, Counts};
    use crate::geval::vertarr::{ee_ge_pa_set_index, ee_ge_va_set, EeGePolygonArray, EeGeVaField, EeGeVertexArray};

    let cem = CemModel {
        result: 0,
        counts: Some(Counts { polygon: 1, vertex: 3, tag_point: 0, material: 1, frame: 1, sub_model: 0, lod: 1 }),
        name: b"cached_mesh".to_vec(),
        center: vec![0.0, 0.0, 0.0],
        lods: vec![CemPolygons { created: None, indices: vec![0, 1, 2] }],
        materials: vec![CemMaterial {
            name: b"m0".to_vec(),
            values: vec![0, 0, 1, 0, 3],
            texture_filename: Vec::new(),
        }],
        tag_point_names: Vec::new(),
        frames: vec![CemFrame {
            radius: Some(1.0),
            target: 0,
            points: vec![Ge3DPoint::new(0.0, 0.0, 0.0), Ge3DPoint::new(1.0, 0.0, 0.0), Ge3DPoint::new(0.0, 1.0, 0.0)],
            normals: vec![GeVector::new(0.0, 0.0, 1.0); 3],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            tag_points: Vec::new(),
            transform: vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            bbox: vec![0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        }],
        sub_models: Vec::new(),
    };

    // SAFETY: real_array_host backs all GE arrays and materials for the duration of this test.
    unsafe {
        let (_h, p) = load_real_ge_model(&cem, &[]);
        let m = &mut *p;
        assert_eq!(m.mesh_key_computes(), 0);

        // First call hashes; subsequent steady calls reuse the cached MeshKey without re-hashing.
        let key0 = m.mesh_key(&[]);
        assert_eq!(m.mesh_key_computes(), 1);
        for _ in 0..10 {
            assert_eq!(m.mesh_key(&[]), key0);
        }
        assert_eq!(m.mesh_key_computes(), 1, "steady frames must reuse cached MeshKey");

        // Mutating a vertex position bumps va0 revision and recomputes a distinct MeshKey.
        let va0_handle = m.vertex_array_handle(0);
        let va0 =
            &mut *(*core::ptr::with_exposed_provenance::<cppobj::CppArray>(va0_handle)).rust.cast::<EeGeVertexArray>();
        ee_ge_va_set(va0, EeGeVaField::Point, 1, &[2.5, 0.0, 0.0]);
        let key_pos = m.mesh_key(&[]);
        assert_eq!(m.mesh_key_computes(), 2);
        assert_ne!(key_pos, key0, "vertex position mutation must change MeshKey");
        assert_eq!(m.mesh_key(&[]), key_pos);
        assert_eq!(m.mesh_key_computes(), 2);

        // Mutating a UV coordinate (e.g. volcano crater UV scroll) invalidates and recomputes.
        ee_ge_va_set(va0, EeGeVaField::Uv, 2, &[0.25, 0.75]);
        let key_uv = m.mesh_key(&[]);
        assert_eq!(m.mesh_key_computes(), 3);
        assert_ne!(key_uv, key_pos, "UV mutation must change MeshKey");

        // Mutating a polygon index invalidates and recomputes.
        let pa0_handle = m.polygon_array_handle(0);
        let pa0 =
            &mut *(*core::ptr::with_exposed_provenance::<cppobj::CppArray>(pa0_handle)).rust.cast::<EeGePolygonArray>();
        ee_ge_pa_set_index(pa0, 0, 2, 1);
        let key_idx = m.mesh_key(&[]);
        assert_eq!(m.mesh_key_computes(), 4);
        assert_ne!(key_idx, key_uv, "polygon index mutation must change MeshKey");

        // Explicit invalidation forces recomputation on the next call.
        m.invalidate_mesh_key();
        assert_eq!(m.mesh_key(&[]), key_idx);
        assert_eq!(m.mesh_key_computes(), 5);

        EeGeModel::destroy(p);
    }
}

/// A procedural model built in Rust (`renderer::built_models`) is drawn as the GE model the same calls made: the same
/// mesh (vertices with and without colours, triangles, LOD), the same material ranges and colours, the same bounding
/// volumes to the bit (R4.5b step 3: the arrow, the rings, the shadow quad, the farm's copies...).
#[test]
fn a_built_model_draws_as_the_ge_model_the_same_calls_made() {
    use crate::ge::smallobj::{ee_ge_mat_set, EeGeMatField};
    use crate::geval::vertarr::{ee_ge_pa_set_index, ee_ge_va_set, EeGePolygonArray, EeGeVaField, EeGeVertexArray};
    use crate::gfx::effects::{EeGfxColor, EeGfxTexCoord};
    use crate::gfx::mesh::{
        EeGfxMeshTriangle, EeGfxMeshVertex, EE_GFX_MESH_COLOR, EE_GFX_MESH_COORD, EE_GFX_MESH_NORMAL,
        EE_GFX_MESH_OPACITY, EE_GFX_MESH_POINT,
    };
    use crate::renderer::built_models::{BuiltModels, ModelCounts};
    use crate::renderer::models::MeshTable;

    let all = EE_GFX_MESH_POINT | EE_GFX_MESH_NORMAL | EE_GFX_MESH_COORD | EE_GFX_MESH_COLOR | EE_GFX_MESH_OPACITY;
    let vertices: Vec<EeGfxMeshVertex> = (0..5)
        .map(|i| {
            let f = i as f32;
            EeGfxMeshVertex {
                // the third vertex keeps its colour and opacity unset (a colour array's 0 there)
                set: if i == 2 { EE_GFX_MESH_POINT | EE_GFX_MESH_COORD } else { all },
                point: Ge3DPoint::new(f * 0.75 - 1.0, f * f * 0.125, 0.3 * f),
                normal: GeVector::new(0.0, 0.0, 1.0),
                coord: EeGfxTexCoord { u: f * 0.25, v: 1.0 - f * 0.25 },
                color: EeGfxColor { red: 0.1 * f, green: 0.5, blue: 1.0 - 0.2 * f },
                opacity: 0.2 * f,
            }
        })
        .collect();
    let triangles = [
        EeGfxMeshTriangle { set: 1, v: [0, 1, 2] },
        EeGfxMeshTriangle { set: 1, v: [0, 2, 3] },
        EeGfxMeshTriangle { set: 1, v: [1, 4, 2] },
    ];
    for flags in [1, 0] {
        let mut meshes = MeshTable::default();
        let n = testing::new_ustring("procedural");
        // SAFETY: real_array_host backs the model's arrays and material for the test
        let ge = unsafe {
            let h = testing::new_counted(std::ptr::null_mut());
            let p = EeGeModel::create_with_counts(real_array_host, h, [3, 5, 1, 0, 1, 0], n, flags, MODEL_MANAGER + 1);
            (*(h as *mut CppCounted)).rust = p as *mut c_void;
            // `gfxops_direct::store_mesh`, `raster_direct::material_ranges`, `model_normals`, `model_bounds`
            let va = (*(*ee_ge_mod_ptr(p, EeGeModPtr::VertexArrays).cast::<*const cppobj::CppArray>()))
                .rust
                .cast::<EeGeVertexArray>();
            let pa = (*(*ee_ge_mod_ptr(p, EeGeModPtr::PolygonArrays).cast::<*const cppobj::CppArray>()))
                .rust
                .cast::<EeGePolygonArray>();
            for (i, v) in vertices.iter().enumerate() {
                let i = i as u32;
                if v.set & EE_GFX_MESH_POINT != 0 {
                    ee_ge_va_set(&mut *va, EeGeVaField::Point, i, &[v.point.x, v.point.y, v.point.z]);
                }
                if v.set & EE_GFX_MESH_NORMAL != 0 {
                    ee_ge_va_set(&mut *va, EeGeVaField::Normal, i, &[v.normal.x, v.normal.y, v.normal.z]);
                }
                if v.set & EE_GFX_MESH_COORD != 0 {
                    ee_ge_va_set(&mut *va, EeGeVaField::Uv, i, &[v.coord.u, v.coord.v]);
                }
                if v.set & EE_GFX_MESH_COLOR != 0 {
                    ee_ge_va_set(&mut *va, EeGeVaField::Color, i, &[v.color.red, v.color.green, v.color.blue]);
                }
                if v.set & EE_GFX_MESH_OPACITY != 0 {
                    ee_ge_va_set(&mut *va, EeGeVaField::Opacity, i, &[v.opacity]);
                }
            }
            for (i, t) in triangles.iter().enumerate() {
                for (corner, &index) in t.v.iter().enumerate() {
                    ee_ge_pa_set_index(&mut *pa, i as u32, corner as u32, index);
                }
            }
            let mat = cppobj::counted::<EeGeMat>(*ee_ge_mod_ptr(p, EeGeModPtr::Materials).cast::<usize>());
            ee_ge_mat_set(mat, EeGeMatField::PolygonStart, 0, 0);
            ee_ge_mat_set(mat, EeGeMatField::PolygonLength, 0, 2);
            ee_ge_mat_set(mat, EeGeMatField::VertexStart, 0, 0);
            ee_ge_mat_set(mat, EeGeMatField::VertexLength, 0, 5);
            EeGeModel::compute_normals(p);
            (*p).compute_bounding_volumes();
            let key = (*p).mesh_key(&[]);
            let node = (*p).build_loaded_node(&key, &mut meshes);
            let data = meshes.get(node.mesh).and_then(|e| e.data.clone()).unwrap();
            testing::delete_ustring(n);
            (node, data)
        };
        let mut b = BuiltModels::default();
        let id = b.create(ModelCounts { polygons: 3, vertices: 5, sub_models: 0 }, "procedural", flags == 1);
        b.store_mesh(id, &vertices, &triangles);
        b.material_ranges(id, 2, 5);
        b.compute_normals(id);
        b.compute_bounds(id);
        let built = b.loaded(id, &mut meshes).unwrap().root;
        let built_data = meshes.get(built.mesh).and_then(|e| e.data.clone()).unwrap();
        let (ge, ge_data) = ge;
        assert_eq!(built_data.vertices, ge_data.vertices, "flags {flags}");
        assert_eq!((built_data.indices, built_data.lods), (ge_data.indices, ge_data.lods));
        assert_eq!(built.lods, ge.lods);
        let bits = |v: &[f32]| v.iter().map(|f| f.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&built.center), bits(&ge.center));
        assert_eq!(bits(&built.frame_radii), bits(&ge.frame_radii));
        assert_eq!(built.frame_boxes, ge.frame_boxes);
        assert_eq!(built.internal_transforms, ge.internal_transforms);
        assert_eq!((built.frame_count, built.vertex_count), (ge.frame_count, ge.vertex_count));
        let (m, g) = (&built.materials[0], &ge.materials[0]);
        assert_eq!((&m.lod_ranges, m.vertex_start, m.vertex_count), (&g.lod_ranges, g.vertex_start, g.vertex_count));
        assert_eq!((m.texture, m.diffuse, m.opacity, m.specular), (g.texture, g.diffuse, g.opacity, g.specular));
        assert_eq!(built.materials.len(), ge.materials.len());
    }
}
