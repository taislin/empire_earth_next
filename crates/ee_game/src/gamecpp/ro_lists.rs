//! The render lists in Rust: the texture maps and selections (game core lane, round 11; were EERenderLists' six
//! `std::multimap<GETexture*, ...>`, `mSelectedUnits`, `mSelectedObjects`, `mSelectedUnit`, `mSelectedObject`), the
//! pools (LLE/UI round 13; were ee/EERenderLists.h's `EERenderLists::sInstance` and EERenderObject.cpp's 3D lines
//! `gU529050`, labelled unit `gU529044`, its owner's name `gU529030` and picked ids `gU4E9230`) and the lists' view
//! ee_gfx reads (was EEROUnits.cpp's `EERenderListsView`): the fill (render_object.rs) files each render unit and
//! object here; the view hands the maps in the multimaps' order (by texture address, equal keys in insertion order)
//! with the pools, ghosts and lines. Only a game with a window fills and draws them (the tour; RFIL compares the
//! fills).

use std::ffi::{c_char, c_void};
use std::sync::{LazyLock, Mutex};

use ee_render::gfx::fill::EeGfxFillObject;
use ee_render::gfx::rfil::{
    EeGfxListGhost, EeGfxListLine, EeGfxListUnit, EeGfxRfilFrame, EeGfxRfilPair, EeGfxRfilPairs, EeGfxRfilSpan,
};

/// The maps (0..2 the units' `mUnits0..2`, 3..5 the objects' `mShadows0..2`), whether each is in its order, the
/// selections.
struct Lists {
    maps: [Vec<EeGfxRfilPair>; 6],
    sorted: [bool; 6],
    selected_units: Vec<usize>,
    selected_objects: Vec<usize>,
    selected_unit: usize,
    selected_object: usize,
}

static LISTS: Mutex<Lists> = Mutex::new(Lists {
    maps: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
    sorted: [true; 6],
    selected_units: Vec::new(),
    selected_objects: Vec::new(),
    selected_unit: 0,
    selected_object: 0,
});

fn lists() -> std::sync::MutexGuard<'static, Lists> {
    LISTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The map of the units' (`objects` false) or the objects' map `k` (0..2).
fn map_index(objects: bool, k: i64) -> usize {
    k as usize + if objects { 3 } else { 0 }
}

/// A multimap's order: by key, equal keys in insertion order (a stable sort).
fn order(map: &mut [EeGfxRfilPair]) {
    map.sort_by_key(|p| p.key);
}

/// The six maps and the two selected lists emptied (FillRenderLists' and EEReleaseScene's).
pub fn clear() {
    let mut l = lists();
    for m in l.maps.iter_mut() {
        m.clear();
    }
    l.sorted = [true; 6];
    l.selected_objects.clear();
    l.selected_units.clear();
}

/// A map's insert by texture.
pub fn insert(objects: bool, k: i64, texture: usize, item: usize) {
    let mut l = lists();
    let i = map_index(objects, k);
    l.maps[i].push(EeGfxRfilPair { key: texture, value: item });
    l.sorted[i] = false;
}

/// A render unit with a selection ring or bar.
pub fn select_unit(unit: usize) {
    lists().selected_units.push(unit);
}

/// A map object with a selection ring.
pub fn select_object(object: usize) {
    lists().selected_objects.push(object);
}

/// The render unit under the mouse (its bars are drawn outside the selections).
pub fn set_selected_unit(unit: usize) {
    lists().selected_unit = unit;
}

/// No unit or object under the mouse.
pub fn clear_selected() {
    let mut l = lists();
    l.selected_unit = 0;
    l.selected_object = 0;
}

fn span(data: usize, count: usize) -> EeGfxRfilSpan {
    EeGfxRfilSpan { data: data as *const c_void, count }
}

// ---- the pools

/// The render units' and objects' pool sizes.
const UNIT_POOL: usize = 0x200;
const OBJECT_POOL: usize = 0x600;

/// The frame's pools and lists: the render units and objects with their counts, the ghost records, the 3D lines,
/// the labelled unit and its owner's name (its bytes and a NUL), the rectangle's picked unit ids.
pub struct Pools {
    pub units: Vec<EeGfxListUnit>,
    pub objects: Vec<EeGfxFillObject>,
    pub unit_count: u32,
    pub object_count: u32,
    pub ghosts: Vec<EeGfxListGhost>,
    pub lines: Vec<EeGfxListLine>,
    pub label_unit: usize,
    pub label_name: Vec<u8>,
    pub picked: Vec<u32>,
}

static POOLS: LazyLock<Mutex<Pools>> = LazyLock::new(|| {
    Mutex::new(Pools {
        units: (0..UNIT_POOL).map(|_| EeGfxListUnit::default()).collect(),
        // SAFETY: an object is numbers and flags, all valid as zero (the C++ static's)
        objects: vec![unsafe { std::mem::zeroed::<EeGfxFillObject>() }; OBJECT_POOL],
        unit_count: 0,
        object_count: 0,
        ghosts: Vec::new(),
        lines: Vec::new(),
        label_unit: 0,
        label_name: vec![0],
        picked: Vec::new(),
    })
});

/// Scoped access to the render pools (made at first use; `units` and `objects` buffers never reallocate).
pub fn with_pools<R>(f: impl FnOnce(&mut Pools) -> R) -> R {
    f(&mut POOLS.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn unit_count() -> u32 {
    with_pools(|p| p.unit_count)
}

pub fn set_unit_count(n: u32) {
    with_pools(|p| p.unit_count = n);
}

pub fn object_count() -> u32 {
    with_pools(|p| p.object_count)
}

pub fn set_object_count(n: u32) {
    with_pools(|p| p.object_count = n);
}

/// The render unit `i` of the pool (its address, the fill's `out`). Its fields are in Rust's order, so the head
/// need not be first: callers take `&raw mut (*out).head`, and `render_object::list_unit` goes back from a head.
pub fn unit_at(i: usize) -> *mut EeGfxListUnit {
    with_pools(|p| &raw mut p.units[i])
}

/// The render object `i` of the pool.
pub fn object_at(i: usize) -> *mut EeGfxFillObject {
    with_pools(|p| &raw mut p.objects[i])
}

/// The labelled unit and its owner's name.
pub fn set_label(unit: usize, name: &[u8]) {
    with_pools(|p| {
        p.label_unit = unit;
        p.label_name.clear();
        p.label_name.extend_from_slice(name);
        p.label_name.push(0);
    });
}

/// EEROTerrain::RenderScene's lines: each as a textured polyline (`GERasterizer::Draw3DLine`, perspective).
#[cfg(test)]
pub fn draw_lines() {
    unreachable!("no rasterizer in the tests")
}

/// EEROTerrain::RenderScene's lines: each as a textured polyline (`GERasterizer::Draw3DLine`, perspective).
#[cfg(not(test))]
pub fn draw_lines() {
    use ee_render::dx7::draw_ffi::ee_dx7r_draw_3d_line;
    let rasterizer = super::globals::get!(gRasterizer) as usize;
    // SAFETY: gScreenIndex's constant address in the live preferences
    let screen = unsafe { *(super::global_objects::gScreenIndex.0 as *const u32) };
    with_pools(|p| {
        for line in &p.lines {
            // SAFETY: the live rasterizer, the line's points
            unsafe {
                ee_dx7r_draw_3d_line(
                    crate::rts::ge_direct::dx7r(rasterizer),
                    screen,
                    line.points.as_ptr(),
                    line.points.len(),
                    line.texture as *mut c_void,
                    line.width,
                    false,
                )
            };
        }
    });
}

/// The render lists as ee_gfx reads them in place (rfil.rs, units_lists.rs): the pools and vectors, the maps in
/// their order (valid until the next fill).
pub fn view(f: &mut EeGfxRfilFrame) {
    with_pools(|p| {
        f.units = p.units.as_ptr();
        f.units_used = p.unit_count as usize;
        f.shadows = p.objects.as_ptr();
        f.shadows_used = p.object_count as usize;
        f.label_unit = p.label_unit as *const c_void;
        f.label_name = p.label_name.as_ptr().cast::<c_char>();
        f.picked_ids = span(p.picked.as_ptr() as usize, p.picked.len());
        f.ghosts = span(p.ghosts.as_ptr() as usize, p.ghosts.len());
        f.lines = span(p.lines.as_ptr() as usize, p.lines.len());
    });
    {
        let mut l = lists();
        let l = &mut *l;
        for (i, m) in l.maps.iter_mut().enumerate() {
            if !l.sorted[i] {
                order(m);
                l.sorted[i] = true;
            }
            f.maps[i] = EeGfxRfilPairs { data: m.as_ptr(), count: m.len() };
        }
        f.selected_units = span(l.selected_units.as_ptr() as usize, l.selected_units.len());
        f.selected_objects = span(l.selected_objects.as_ptr() as usize, l.selected_objects.len());
        f.selected_unit = l.selected_unit as *const c_void;
        f.selected_object = l.selected_object as *const c_void;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_is_in_key_order_with_equal_keys_in_insertion_order() {
        let mut m = vec![
            EeGfxRfilPair { key: 30, value: 1 },
            EeGfxRfilPair { key: 10, value: 2 },
            EeGfxRfilPair { key: 30, value: 3 },
            EeGfxRfilPair { key: 10, value: 4 },
            EeGfxRfilPair { key: 20, value: 5 },
        ];
        order(&mut m);
        let values: Vec<usize> = m.iter().map(|p| p.value).collect();
        assert_eq!(values, vec![2, 4, 5, 1, 3]);
    }

    #[test]
    fn the_objects_maps_follow_the_units() {
        assert_eq!(map_index(false, 0), 0);
        assert_eq!(map_index(false, 2), 2);
        assert_eq!(map_index(true, 0), 3);
        assert_eq!(map_index(true, 2), 5);
    }
}
