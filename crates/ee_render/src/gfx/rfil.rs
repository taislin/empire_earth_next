//! TEST ONLY: RFIL, the render fill's capture (tools/rfil.py; was EERenderCapture.cpp, the graphics + LLE cluster's
//! third round). A game run with `EE_RENDER_CAPTURE=<absolute file>` writes one record per filled frame: the frame's
//! keys, every render unit's and object's digest, the six texture maps, the selected and picked lists, the ghost
//! records and the ground circles, byte for byte as the C++ wrote them.
//!
//! The fill (gamecpp render_object.rs, under the world's read lock) hands the lists as [`EeGfxRfilFrame`]: the
//! Rust-owned pools ([`EeGfxListUnit`], [`EeGfxListGhost`], [`EeGfxListLine`]), the multimaps flattened in their
//! order, and the world's key (its digest of the visible tiles' units). A pointer is named in a record by its order of first use
//! there and its content's name (a graphic object's file, a model's name, a class's type).

#![allow(clippy::unnecessary_cast)] // c_ulong and c_long are u64 and i64 on LP64

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CStr};
use std::io::Write;
use std::sync::{Mutex, OnceLock};

use ee_base::math::types::GeTransformation;
use ee_sim::world::ClassView;

use crate::gfx::effect_reads::layout;
use crate::gfx::fill::{EeGfxFillObject, EeGfxFillUnit};
use ee_sim::geom::model_handle::ModelHandle;

/// The record's tag ('RFIL').
pub const EE_GFX_RFIL_TAG: u32 = 0x4c49_4652;
const FNV_BASIS: u64 = 14_695_981_039_346_656_037;
const FNV_PRIME: u64 = 1_099_511_628_211;

/// A C++ array (a vector's elements or a flattened map): `count` entries from `data`.
#[derive(Clone, Copy, Default)]
pub struct EeGfxRfilSpan {
    pub data: *const c_void,
    pub count: usize,
}

/// One entry of a texture map (`std::multimap<GETexture*, entry*>`), in the map's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EeGfxRfilPair {
    pub key: usize,
    pub value: usize,
}

/// Keep the ordered entries alive while a reader has the frame.
pub type EeGfxRfilPairs = std::sync::Arc<Vec<EeGfxRfilPair>>;

/// One render unit (`EERenderUnit`, Rust-owned since LLE/UI round 13: gamecpp ro_lists.rs holds the pool): the
/// fill's head, the extra bars' fractions, the turning parts (yaw angles for the turrets' models, roll for the
/// orbitals', pitch for the wheels') and the name (its bytes, then a NUL).
/// cbindgen:ignore
#[derive(Clone, Debug)]
pub struct EeGfxListUnit {
    pub head: EeGfxFillUnit,
    pub inner_collision_sphere: f32,
    pub class_scale: f32,
    pub air: bool,
    pub health_bars: Vec<f32>,
    pub turret_angles: Vec<f32>,
    pub turret_models: Vec<Option<ModelHandle>>,
    pub orbital_angles: Vec<f32>,
    pub orbital_models: Vec<Option<ModelHandle>>,
    pub wheel_angles: Vec<f32>,
    pub wheel_models: Vec<Option<ModelHandle>>,
    pub name: Vec<u8>,
}

impl Default for EeGfxListUnit {
    /// The C++ constructor's: the identity transformation, white player and tint colours, no name.
    fn default() -> Self {
        let head = EeGfxFillUnit {
            transformation: GeTransformation::IDENTITY,
            player_color: [1.0; 3],
            tint_color: [1.0; 3],
            ..EeGfxFillUnit::default()
        };
        EeGfxListUnit {
            head,
            inner_collision_sphere: 0.0,
            class_scale: 0.0,
            air: false,
            health_bars: Vec::new(),
            turret_angles: Vec::new(),
            turret_models: Vec::new(),
            orbital_angles: Vec::new(),
            orbital_models: Vec::new(),
            wheel_angles: Vec::new(),
            wheel_models: Vec::new(),
            name: vec![0],
        }
    }
}

impl EeGfxListUnit {
    /// The name's bytes (no NUL).
    pub fn name_bytes(&self) -> &[u8] {
        &self.name[..self.name.len().saturating_sub(1)]
    }
    /// The name set to `bytes` (a NUL added).
    pub fn set_name(&mut self, bytes: &[u8]) {
        self.name.clear();
        self.name.extend_from_slice(bytes);
        self.name.push(0);
    }
}

/// A building being placed (`EERenderUnitRecord`): its render unit, the footprint grid's corner heights and cells (0:
/// the cell's edges are drawn) and its tile.
/// cbindgen:ignore
#[derive(Clone, Debug)]
pub struct EeGfxListGhost {
    pub unit: EeGfxListUnit,
    pub heights: [[f32; 12]; 12],
    pub cells: [[u8; 12]; 12],
    pub tile_x: i32,
    pub tile_y: i32,
    pub land_building: bool,
}

impl Default for EeGfxListGhost {
    fn default() -> Self {
        EeGfxListGhost {
            unit: EeGfxListUnit::default(),
            heights: [[0.0; 12]; 12],
            cells: [[0; 12]; 12],
            tile_x: 0,
            tile_y: 0,
            land_building: false,
        }
    }
}

/// A textured 3D line (`EERenderLine`): its points (x, y, z, advance), texture and width.
/// cbindgen:ignore
#[derive(Clone, Debug, Default)]
pub struct EeGfxListLine {
    pub points: Vec<[f32; 4]>,
    pub texture: crate::gfx::raster::EeGfxTexture,
    pub width: f32,
}

/// One filled frame.
/// cbindgen:ignore
#[derive(Clone, Default)]
pub struct EeGfxRfilFrame {
    /// the keys: the frame counter, the physics' ticks, the sway clock, the yaw, the world's transformation, the
    /// flags (free camera 1, orthographic 2, ambient 4), the pointed-at unit's id (-1: none), the world's key, the
    /// fighting sum and the unit count
    pub frame: u32,
    pub ticks: u32,
    pub sway: u32,
    pub yaw: f32,
    pub world_transformation: GeTransformation,
    pub flags: u32,
    pub picked: i32,
    pub world_key: u64,
    pub fighting: f32,
    pub unit_count: f32,
    /// the pools (`mRenderUnits` / `mRenderShadows` and their counts)
    pub units: *const EeGfxListUnit,
    pub units_used: usize,
    pub shadows: *const EeGfxFillObject,
    pub shadows_used: usize,
    /// `mUnits0..2`, `mShadows0..2` (of [`EeGfxRfilPair`])
    pub maps: [EeGfxRfilPairs; 6],
    /// `mSelectedUnits`, `mSelectedObjects` (of pointers)
    pub selected_units: EeGfxRfilSpan,
    pub selected_objects: EeGfxRfilSpan,
    pub selected_unit: *const c_void,
    pub selected_object: *const c_void,
    /// the labelled unit (`gU529044`) and its owner's name (`gU529030`'s text)
    pub label_unit: *const c_void,
    pub label_name: *const c_char,
    /// the rectangle's picked ids (`gU4E9230`, of `unsigned long`)
    pub picked_ids: EeGfxRfilSpan,
    /// `mGhostRecords` (of [`EeGfxListGhost`]), `gU529050` (of [`EeGfxListLine`])
    pub ghosts: EeGfxRfilSpan,
    pub lines: EeGfxRfilSpan,
}

// ---- the record (no C++ object)

/// FNV-1a over `data` from `hash`.
pub fn fnv(data: &[u8], mut hash: u64) -> u64 {
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// A text's 32-bit name (0 for none).
pub fn text32(text: Option<&[u8]>) -> u32 {
    text.map_or(0, |t| fnv(t, FNV_BASIS) as u32)
}

/// The record being written and its pointers' order of first use.
#[derive(Default)]
pub struct Writer {
    pub data: Vec<u8>,
    order: BTreeMap<usize, u32>,
}

impl Writer {
    pub fn bytes(&mut self, b: &[u8]) {
        self.data.extend_from_slice(b);
    }
    pub fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    /// The pointer's order of first use in this record (0: NULL).
    pub fn order(&mut self, p: usize) -> u32 {
        if p == 0 {
            return 0;
        }
        let next = self.order.len() as u32 + 1;
        *self.order.entry(p).or_insert(next)
    }
}

/// A digest of fields in their order.
pub struct Digest<'a> {
    pub hash: u64,
    writer: &'a mut Writer,
}

impl<'a> Digest<'a> {
    pub fn new(writer: &'a mut Writer) -> Self {
        Digest { hash: FNV_BASIS, writer }
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.hash = fnv(b, self.hash);
    }
    pub fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn floats(&mut self, v: &[f32]) {
        for f in v {
            self.f32(*f);
        }
    }
    /// A pointer: its order, then its name (0 for NULL).
    pub fn pointer(&mut self, p: usize, name: u32) {
        let order = self.writer.order(p);
        self.u32(order);
        self.u32(if p != 0 { name } else { 0 });
    }
    /// A text: its byte count, then its bytes.
    pub fn text(&mut self, text: Option<&[u8]>) {
        self.u32(text.map_or(0, |t| t.len() as u32));
        if let Some(t) = text {
            self.bytes(t);
        }
    }
}

/// An entry's pool index: -1 for NULL, -2 outside the pool.
pub fn pool_index(entry: usize, pool: usize, stride: usize, count: usize) -> i32 {
    if entry == 0 {
        return -1;
    }
    if entry < pool || entry >= pool + stride * count {
        return -2;
    }
    ((entry - pool) / stride) as i32
}

/// A texture map: its size, then (the key's name, the entry's pool index) by key. The map orders its keys by address,
/// which differs between runs: a key is named by its lowest pool index among its entries, and the keys are written
/// in that order (a stable sort: each key's entries keep the map's order).
pub fn texture_map(w: &mut Writer, entries: &[(usize, usize)], pool: usize, stride: usize, count: usize) {
    let mut names: BTreeMap<usize, i32> = BTreeMap::new();
    let indices: Vec<i32> = entries.iter().map(|&(_, v)| pool_index(v, pool, stride, count)).collect();
    for (&(key, _), &index) in entries.iter().zip(&indices) {
        names.entry(key).and_modify(|n| *n = (*n).min(index)).or_insert(index);
    }
    let mut out: Vec<(i32, i32)> =
        entries.iter().zip(&indices).map(|(&(key, _), &index)| (names[&key], index)).collect();
    out.sort_by_key(|e| e.0);
    w.u32(out.len() as u32);
    for (name, index) in out {
        w.i32(name);
        w.i32(index);
    }
}

// ---- the C++ objects

fn rd<T: Copy>(base: usize, off: u64) -> T {
    // SAFETY: a live object's member (the frame's contract)
    unsafe { std::ptr::read_unaligned((base + off as usize) as *const T) }
}

fn span<T: Copy>(s: EeGfxRfilSpan) -> Vec<T> {
    if s.data.is_null() || s.count == 0 {
        return Vec::new();
    }
    // SAFETY: the frame's spans
    unsafe { std::slice::from_raw_parts(s.data as *const T, s.count) }.to_vec()
}

/// `count` items from `data` (none for NULL).
///
/// # Safety
/// `data` holds `count` live items for `'a`.
pub unsafe fn slice<'a, T>(data: *const T, count: usize) -> &'a [T] {
    if data.is_null() || count == 0 {
        &[]
    } else {
        // SAFETY: the caller's contract
        unsafe { std::slice::from_raw_parts(data, count) }
    }
}

fn c_text<'a>(p: *const c_char) -> Option<&'a [u8]> {
    // SAFETY: a NUL-terminated text or NULL
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_bytes())
}

/// A graphic object's name: its file's (0 without one).
fn object_name(object: usize) -> u32 {
    if object == 0 {
        return 0;
    }
    rd(object, layout().gobj_file_name_hash)
}

fn model_name(model: Option<ModelHandle>) -> u32 {
    let Some(model) = model else { return 0 };
    text32(Some(&crate::gfx::effect_reads::model_info(Some(model)).name))
}

/// Class type names from the same arena that supplied this frame's world
/// key. Missing or retired handles keep their pointer order but have name zero.
#[derive(Default)]
pub struct ClassNames(BTreeMap<u64, u32>);

impl ClassNames {
    pub fn capture(world: &ee_sim::World, handles: impl IntoIterator<Item = u64>) -> Self {
        let mut names = Self::default();
        for handle in handles {
            names
                .0
                .entry(handle)
                .or_insert_with(|| ClassView::from_world_handle(world, handle).map_or(0, |c| c.unit_type() as u32));
        }
        names
    }

    fn name(&self, handle: u64) -> u32 {
        self.0.get(&handle).copied().unwrap_or_default()
    }
}

fn floats_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

fn transformation_bytes(t: &GeTransformation) -> Vec<u8> {
    floats_bytes(&t.m.concat())
}

struct Ctx<'a> {
    classes: &'a ClassNames,
}

impl Ctx<'_> {
    fn float_vector(&self, d: &mut Digest<'_>, v: &[f32]) {
        d.u32(v.len() as u32);
        d.floats(v);
    }
    fn model_vector(&self, d: &mut Digest<'_>, v: &[Option<ModelHandle>]) {
        d.u32(v.len() as u32);
        for &m in v {
            // (a model's identity: its handle, as the original's address)
            d.pointer(ModelHandle::raw_of(m) as usize, model_name(m));
        }
    }
    fn unit_digest(&self, w: &mut Writer, unit: &EeGfxListUnit) -> u64 {
        let u = unit.head;
        let mut d = Digest::new(w);
        d.bytes(&transformation_bytes(&u.transformation));
        d.floats(&u.player_color);
        d.floats(&u.tint_color);
        self.float_vector(&mut d, &unit.health_bars);
        self.float_vector(&mut d, &unit.turret_angles);
        self.model_vector(&mut d, &unit.turret_models);
        self.float_vector(&mut d, &unit.orbital_angles);
        self.model_vector(&mut d, &unit.orbital_models);
        self.float_vector(&mut d, &unit.wheel_angles);
        self.model_vector(&mut d, &unit.wheel_models);
        let name = unit.name_bytes();
        d.u32(name.len() as u32);
        d.bytes(name);
        d.pointer(u.info as usize, self.classes.name(u.info));
        d.pointer(u.source as usize, object_name(u.source as usize));
        d.pointer(u.source2 as usize, object_name(u.source2 as usize));
        for f in [
            u.scale,
            u.selection_size,
            u.shadow_scale,
            u.ff4,
            u.ground_z,
            u.opacity,
            u.health,
            u.fraction,
            u.sub_model_offset_scale,
            u.fog_scale,
        ] {
            d.f32(f);
        }
        for v in [
            u.category as u32,
            u.unit_class_index as u32,
            u.l118 as u32,
            u.command_type as u32,
            u.current_research as u32,
            u.animation as u32,
            u.grid_size as u32,
            u.current_frame as u32,
            u.next_frame as u32,
            u.l134 as u32,
            u.unit_id as u32,
            u.player_id as u32,
            u.area_effect_strength as u32,
        ] {
            d.u32(v);
        }
        d.u32(
            u.can_place as u32
                | (u.is_fogged as u32) << 1
                | (u.is_tinted as u32) << 2
                | (u.has_sub_model_offset as u32) << 3
                | (u.second_full_opacity as u32) << 4,
        );
        d.hash
    }
    /// The ghost record's fields FillGhostRecords sets (the record is a local: its other scalars are indeterminate),
    /// the grids and the tile.
    fn ghost_digest(&self, w: &mut Writer, record: &EeGfxListGhost) -> u64 {
        let u = record.unit.head;
        let mut d = Digest::new(w);
        d.bytes(&transformation_bytes(&u.transformation));
        d.floats(&u.player_color);
        d.pointer(u.info as usize, self.classes.name(u.info));
        d.pointer(u.source as usize, object_name(u.source as usize));
        d.pointer(u.source2 as usize, object_name(u.source2 as usize));
        d.f32(u.scale);
        d.f32(u.fraction);
        for v in
            [u.category as u32, u.animation as u32, u.grid_size as u32, u.current_frame as u32, u.next_frame as u32]
        {
            d.u32(v);
        }
        d.u32(
            u.can_place as u32
                | (u.is_fogged as u32) << 1
                | (u.is_tinted as u32) << 2
                | (u.has_sub_model_offset as u32) << 3,
        );
        d.floats(record.heights.as_flattened());
        d.bytes(record.cells.as_flattened());
        d.u32(record.tile_x as u32);
        d.u32(record.tile_y as u32);
        d.hash
    }
    fn line_digest(&self, w: &mut Writer, line: &EeGfxListLine) -> u64 {
        let mut d = Digest::new(w);
        d.u32(line.points.len() as u32);
        for p in &line.points {
            d.floats(p);
        }
        // (the texture's place among the frame's textures, as its pointer's was)
        d.pointer(line.texture.material().map_or(0, |m| m.texture.to_raw() as usize), 0);
        d.f32(line.width);
        d.hash
    }
}

fn shadow_digest(w: &mut Writer, s: &EeGfxFillObject) -> u64 {
    let mut d = Digest::new(w);
    d.floats(&s.location);
    d.pointer(s.object as usize, object_name(s.object as usize));
    for f in [s.model_scale, s.selection_size, s.scale, s.f1c, s.health, s.opacity] {
        d.f32(f);
    }
    d.u32(s.model_index as u32);
    d.u32(s.current_frame as u32);
    d.u32(s.next_frame as u32);
    d.u32(s.is_fogged as u32);
    d.hash
}

/// The frame's record (its bytes after the tag and length).
///
/// # Safety
/// The frame's pointers are live (the fill's lists, under the world's read lock).
pub unsafe fn record(classes: &ClassNames, f: &EeGfxRfilFrame) -> Vec<u8> {
    // SAFETY: the caller's contract (the pools and lists live for the call)
    let (unit_list, ghosts, lines) = unsafe {
        (
            slice(f.units, f.units_used),
            slice(f.ghosts.data as *const EeGfxListGhost, f.ghosts.count),
            slice(f.lines.data as *const EeGfxListLine, f.lines.count),
        )
    };
    let c = Ctx { classes };
    let unit_stride = std::mem::size_of::<EeGfxListUnit>();
    let shadow_stride = std::mem::size_of::<EeGfxFillObject>();
    let (units, shadows) = (f.units as usize, f.shadows as usize);
    let mut w = Writer::default();
    w.u32(f.frame);
    w.u32(f.ticks);
    w.u32(f.sway);
    w.f32(f.yaw);
    w.u64(fnv(&transformation_bytes(&f.world_transformation), FNV_BASIS));
    w.u32(f.flags);
    w.i32(f.picked);
    w.u64(f.world_key);
    w.f32(f.fighting);
    w.f32(f.unit_count);
    w.u32(f.units_used as u32);
    for u in unit_list {
        w.u32(u.head.unit_id as u32);
        w.f32(u.head.opacity);
        let digest = c.unit_digest(&mut w, u);
        w.u64(digest);
    }
    w.u32(f.shadows_used as u32);
    for i in 0..f.shadows_used {
        let s: EeGfxFillObject = rd(shadows, (i * shadow_stride) as u64);
        w.f32(s.opacity);
        w.f32(s.fraction);
        let digest = shadow_digest(&mut w, &s);
        w.u64(digest);
    }
    for (k, map) in f.maps.iter().enumerate() {
        let entries: Vec<(usize, usize)> = map.iter().map(|p| (p.key, p.value)).collect();
        if k < 3 {
            texture_map(&mut w, &entries, units, unit_stride, f.units_used);
        } else {
            texture_map(&mut w, &entries, shadows, shadow_stride, f.shadows_used);
        }
    }
    let selected: Vec<usize> = span(f.selected_units);
    w.u32(selected.len() as u32);
    for u in selected {
        w.i32(pool_index(u, units, unit_stride, f.units_used));
    }
    let selected: Vec<usize> = span(f.selected_objects);
    w.u32(selected.len() as u32);
    for s in selected {
        w.i32(pool_index(s, shadows, shadow_stride, f.shadows_used));
    }
    w.i32(pool_index(f.selected_unit as usize, units, unit_stride, f.units_used));
    w.i32(pool_index(f.selected_object as usize, shadows, shadow_stride, f.shadows_used));
    w.i32(pool_index(f.label_unit as usize, units, unit_stride, f.units_used));
    w.u32(if f.label_unit.is_null() { 0 } else { text32(c_text(f.label_name)) });
    let ids: Vec<u32> = span(f.picked_ids);
    w.u32(ids.len() as u32);
    for id in ids {
        w.u32(id as u32);
    }
    w.u32(ghosts.len() as u32);
    for g in ghosts {
        let digest = c.ghost_digest(&mut w, g);
        w.u64(digest);
    }
    w.u32(lines.len() as u32);
    for line in lines {
        let digest = c.line_digest(&mut w, line);
        w.u64(digest);
    }
    w.data
}

/// The capture file, opened at the first fill (`EE_RENDER_CAPTURE`, absolute: the game changes into its data root
/// first); None without it.
fn file() -> &'static Mutex<Option<std::fs::File>> {
    static FILE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    FILE.get_or_init(|| {
        let path = std::env::var_os("EE_RENDER_CAPTURE").filter(|p| !p.is_empty());
        Mutex::new(path.and_then(|p| std::fs::File::create(p).ok()))
    })
}

/// Whether the capture is on (no frame is built otherwise).
pub fn active() -> bool {
    file().lock().unwrap().is_some()
}

/// Writes the frame's record (tag, length, bytes) and flushes it.
///
/// # Safety
/// As [`record`].
pub unsafe fn write(classes: &ClassNames, frame: &EeGfxRfilFrame) {
    let mut file = file().lock().unwrap();
    let Some(out) = file.as_mut() else { return };
    // SAFETY: the caller's contract
    let data = unsafe { record(classes, frame) };
    let mut bytes = Vec::with_capacity(data.len() + 8);
    bytes.extend_from_slice(&EE_GFX_RFIL_TAG.to_le_bytes());
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&data);
    let _ = out.write_all(&bytes);
    let _ = out.flush();
}

#[cfg(test)]
#[path = "rfil_tests.rs"]
mod tests;
