//! Placement footprints and cursor previews. Ghosts are checked simulation handles.
//! Editor simulation fills the same squares without querying a viewport.
use super::obj_fields::{GhostEdit, GhostObj};

/// Class data copied before running media or placement operations.
#[derive(Default, Clone, Copy, Debug)]
pub struct Class {
    pub handle: u64,
    pub kind: i64,
    pub category: i64,
    pub size: i64,
    pub fixed: bool,
    pub complex: bool,
    pub overlap: i32,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Placement {
    pub class: Class,
    pub tile: [i32; 2],
    pub transformation: ee_base::math::types::GeTransformation,
    pub player: u64,
    pub player_id: Option<u32>,
    pub free_camera: bool,
    pub placeable: bool,
    pub no_media: bool,
    pub upgrade: Option<u64>,
    pub model: Option<u64>,
}

impl Placement {
    pub(super) fn position(&self) -> [f32; 3] {
        std::array::from_fn(|i| self.transformation.m[i][3])
    }
}

#[derive(Default, Clone, Copy)]
pub struct Wall {
    pub tile: [i32; 2],
    pub marked_direction: Option<i64>,
}

/// Operations that can reenter gameplay take copied values. Ghost edits
/// operate only on the checked record and must not reenter the simulation.
pub trait GhostHost {
    type Guard;
    fn lock(&self) -> Self::Guard;
    fn changed(&mut self, on: bool);
    /// Total length and the next N handles from the same list observation.
    fn parts<const N: usize>(&self, i: usize) -> (usize, [u64; N]);
    fn count(&self) -> usize {
        self.parts::<0>(0).0
    }
    fn at(&self, i: usize) -> u64 {
        self.parts::<1>(i).1[0]
    }
    fn clear(&mut self);
    fn create(&mut self, class: Class, player: u64, no_media: bool) -> u64;
    fn add(&mut self, g: u64) {
        self.edit(GhostEdit::Publish(g), |_| ());
    }
    fn classes<const N: usize>(&self, indices: [i64; N]) -> [Class; N];
    fn class(&self, index: i64) -> Class {
        self.classes([index])[0]
    }
    fn gate_class(&self, handle: u64) -> Class;
    fn wall_class(&self, player: u64, tech: i64) -> Class;
    fn farm_type(&self, player: u64) -> i64;
    fn wall_piece(&mut self, index: i32) -> (usize, bool);
    fn orient_wall(&mut self, g: u64, corner: i32);
    fn animate(&mut self, g: u64, index: i32);
    fn placement(&self, g: u64) -> Placement;
    fn placeable_at(&self, index: usize) -> bool {
        self.placement(self.at(index)).placeable
    }
    fn edit(&mut self, g: impl Into<GhostEdit>, edit: impl FnOnce(&mut GhostObj));
    fn terrain(&self, x: i64, y: i64) -> Option<i32>;
    fn terrain_height(&self, x: i32, y: i32) -> f32;
    fn mesh_height(&self, x: f32, y: f32) -> f32;
    fn can_place(&mut self, g: u64, at: [f32; 3], x: i32, y: i32) -> bool;
    fn unblocked(&mut self, g: u64, x: i32, y: i32) -> bool;
    fn edge(&self, x: i32, y: i32) -> bool;
    fn volcano_blocked(&self, g: u64, tile: [i32; 2]) -> bool;
    fn space_site_open(&self, g: u64) -> bool;
    fn space_yaw(&self, g: u64) -> f32;
    fn facing(&self, tile: [i32; 2], airport: bool) -> usize;
    fn overlaps(&mut self, g: u64, unit: u64) -> bool;
    fn units(&self, x: i32, y: i32) -> Vec<u64>;
    fn in_view(&self) -> bool;
    fn ground(&mut self) -> (bool, [f32; 3]);
    fn land_building(&self, class: Class) -> bool;
    fn farm_slot(&mut self, tile: [i32; 2], direction: i32) -> [i32; 2];
    fn locate(&mut self, g: u64, position: [f32; 3]);
    fn pick(&self) -> u64;
    fn wall(&self, unit: u64) -> Option<Wall>;
    fn release(&mut self, unit: u64);
    fn cursor_tile(&self) -> [i32; 2];
    fn gate_tiles(&self, tile: [i32; 2], direction: i32) -> Vec<[i32; 2]>;
    fn turn_gate(&mut self, g: u64, direction: i32, part: i32);
}

impl GhostObj {
    pub(crate) fn tile(&mut self, x: i32, y: i32) {
        self.fields.mTileX = x;
        self.fields.mTileY = y;
    }
    pub(crate) fn position(&mut self, at: [f32; 3]) {
        for (row, v) in self.transformation.m.iter_mut().zip(at) {
            row[3] = v;
        }
    }
    pub(crate) fn yaw(&mut self, yaw: f32) {
        self.transformation.set_orientation(ee_base::math::transform::RotationOrder::Ypr, yaw, 0., 0.);
    }
    fn height(&mut self, index: i64, z: f32) {
        if let Some(h) = self.fields.mHeights.get_mut(index as usize) {
            *h = z;
        }
    }
    fn footprint(&mut self, x: i64, y: i64, on: bool) {
        if let Some(cell) = self.fields.mFootprint.get_mut(x as usize).and_then(|r| r.get_mut(y as usize)) {
            *cell = on;
        }
    }
}
/// `kUnitCategoryMiningBuilding`
const CATEGORY_MINING_BUILDING: i64 = 0x18;
/// the unit types with their own fills and previews
const UNIT_TYPE_DOCK: i64 = 0x24;
const UNIT_TYPE_FARM: i64 = 0x2a;
const UNIT_TYPE_NAVY_YARD: i64 = 0x41;
const UNIT_TYPE_AIRPORT: i64 = 0x42;
const UNIT_TYPE_PATH_POINT: i64 = 0xdf;
const UNIT_TYPE_AIRPORT_RUNWAY: i64 = 0xf0;
const UNIT_TYPE_VOLCANO: i64 = 0x16e;
const UNIT_TYPE_SPACE_DOCK: i64 = 0x2d8;
const UNIT_TYPE_SPACE_TURRET: i64 = 0x302;
const UNIT_TYPE_ORBITAL_SPACE_STATION: i64 = 0x31f;
const UNIT_TYPE_ROBOTIC_FARM: i64 = 0x33a;
/// `kTerrainDeepWater`, `kTerrainShallowWater`, `kTerrainSpace`
const TERRAIN_DEEP_WATER: i32 = 1;
const TERRAIN_SHALLOW_WATER: i32 = 10;
const TERRAIN_SPACE: i32 = 12;
/// .rdata 0x446dc0: the four facing yaws (docks, robotic farm pieces)
const WALL_ROTATIONS: [f32; 4] = [0.0, std::f32::consts::PI, -std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2];
/// the footprint's row length (`mHeights` is 12 x 12)
const ROW: i64 = 12;

/// One sample of the terrain. Missing tiles and water are at sea level.
fn sample<H: GhostHost + ?Sized>(h: &mut H, g: u64, index: i64, x: i64, y: i64, space: bool) -> Option<i32> {
    let terrain = h.terrain(x, y);
    let z = match terrain {
        None | Some(TERRAIN_DEEP_WATER | TERRAIN_SHALLOW_WATER) => 0.,
        Some(TERRAIN_SPACE) if space => 0.,
        _ => h.terrain_height(x as i32, y as i32),
    };
    h.edit(g, |o| o.height(index, z));
    terrain
}

fn offset(size: i64) -> f32 {
    if size <= 1 {
        1.
    } else if size & 1 != 0 {
        (size as f32 * 0.5).ceil()
    } else {
        size as f32 * 0.5 + 0.5
    }
}

pub fn footprint_offset<H: GhostHost + ?Sized>(h: &mut H, g: u64) -> f32 {
    offset(h.placement(g).class.size)
}

fn square(p: Placement) -> [i64; 4] {
    let [x, y] = p.tile.map(|v| v as f32);
    let d = offset(p.class.size);
    [x - d, y - d, x + d, y + d].map(|v| i64::from(v as i32))
}

fn fill_inner<H: GhostHost + ?Sized>(h: &mut H, g: u64, [left, bottom, right, top]: [i64; 4], value: bool) {
    h.edit(g, |o| {
        for i in left + 1..right {
            for j in bottom + 1..top {
                o.footprint(i - left - 1, j - bottom - 1, value);
            }
        }
    });
}

pub fn fill_dock_square<H: GhostHost + ?Sized>(h: &mut H, g: u64) {
    rim(h, g, true);
}
pub fn fill_rim_square<H: GhostHost + ?Sized>(h: &mut H, g: u64) {
    rim(h, g, false);
}

/// A dock needs three land tiles on its rim. Space structures need two,
/// except for an open space dock site which qualifies immediately.
fn rim<H: GhostHost + ?Sized>(h: &mut H, g: u64, space: bool) {
    let p = h.placement(g);
    let sq = square(p);
    let [left, bottom, right, top] = sq;
    let mut border = 0;
    let mut valid = true;
    if space && p.class.kind == UNIT_TYPE_SPACE_DOCK {
        valid = h.space_site_open(g);
        if valid {
            border = 2;
            fill_inner(h, g, sq, true);
        }
    } else {
        for x in left..=right {
            for y in bottom..=top {
                let t = sample(h, g, (x - left) * ROW + y - bottom, x, y, space);
                if x == left || y == bottom || x == right || y == top {
                    if t.is_some_and(|v| !matches!(v, TERRAIN_DEEP_WATER | TERRAIN_SHALLOW_WATER | 9 | TERRAIN_SPACE)) {
                        border += 1;
                    }
                } else {
                    let cell = t.is_some() && h.can_place(g, p.position(), x as i32, y as i32);
                    h.edit(g, |o| o.footprint(x - left - 1, y - bottom - 1, cell));
                    valid &= cell;
                }
            }
        }
    }
    // Facing is a noted query, even when the rim later disqualifies this site.
    let yaw = if valid && space {
        let now = h.placement(g);
        if now.class.kind == UNIT_TYPE_SPACE_DOCK {
            h.space_yaw(g)
        } else {
            WALL_ROTATIONS[h.facing(now.tile, false)]
        }
    } else {
        0.
    };
    if border < if space { 2 } else { 3 } {
        fill_inner(h, g, sq, false);
        valid = false;
    }
    h.edit(g, |o| {
        o.fields.mCanPlace = valid;
        if space && valid {
            o.yaw(yaw);
        }
    });
}

pub fn update_footprint<H: GhostHost + ?Sized>(h: &mut H, g: u64) {
    let p = h.placement(g);
    let [x, y] = p.tile;
    h.edit(g, |o| o.fields.mCanPlace = false);
    let can = h.units(x.wrapping_sub(1), y.wrapping_sub(1)).into_iter().any(|unit| h.overlaps(g, unit));
    h.edit(g, |o| o.fields.mCanPlace = can);
    fill_inner(h, g, square(p), can);
}

pub fn fill_volcano_square<H: GhostHost + ?Sized>(h: &mut H, g: u64) {
    let p = h.placement(g);
    plain(h, g, p, true);
}

/// The extra row and column contribute heights and footprint flags, but
/// never veto placement. Volcanoes additionally check edge tiles and immunity.
fn plain<H: GhostHost + ?Sized>(h: &mut H, g: u64, p: Placement, volcano: bool) {
    let size = p.class.size.max(1);
    let half = i64::from((size as f32 * 0.5) as i32);
    let [left, bottom] = p.tile.map(|v| i64::from(v) - half);
    let mut valid = true;
    for i in 0..=size {
        for j in 0..=size {
            let (x, y) = (left + i, bottom + j);
            let index = i * ROW + j;
            let cell = if h.terrain(x, y).is_some() {
                let (tx, ty) = (x as i32, y as i32);
                let allowed = if volcano { h.unblocked(g, tx, ty) } else { h.can_place(g, p.position(), tx, ty) };
                sample(h, g, index, x, y, false);
                allowed && (!volcano || (!h.edge(tx, ty) && !h.volcano_blocked(g, [tx, ty])))
            } else {
                h.edit(g, |o| o.height(index, 0.));
                false
            };
            h.edit(g, |o| o.footprint(i, j, cell));
            if i < size && j < size {
                valid &= cell;
            }
        }
    }
    h.edit(g, |o| o.fields.mCanPlace = valid);
}

pub fn fill_square<H: GhostHost + ?Sized>(h: &mut H, g: u64) {
    let p = h.placement(g);
    match p.class.kind {
        _ if p.class.category == CATEGORY_MINING_BUILDING => update_footprint(h, g),
        UNIT_TYPE_DOCK | UNIT_TYPE_NAVY_YARD => fill_rim_square(h, g),
        UNIT_TYPE_SPACE_DOCK | UNIT_TYPE_SPACE_TURRET | UNIT_TYPE_ORBITAL_SPACE_STATION => fill_dock_square(h, g),
        UNIT_TYPE_VOLCANO => plain(h, g, p, true),
        _ => plain(h, g, p, false),
    }
}

/// The cursor position is shared by successive parts, including the last
/// height when a snapped part falls outside the map.
pub fn preview_placement<H: GhostHost + ?Sized>(h: &mut H) {
    let _lock = h.lock();
    if !h.in_view() || h.count() == 0 {
        h.changed(false);
        return;
    }
    h.changed(true);
    let (on_map, mut position) = h.ground();
    let [x, y, _] = position.map(|v| v as i32);
    let mut direction = 0;
    let mut i = 0;
    loop {
        // The previous part may have invoked a placement callback.
        let (count, [g]) = h.parts(i);
        if i >= count {
            break;
        }
        h.edit(g, |o| o.tile(x, y));
        let initial = h.placement(g);
        let class = initial.class;
        match class.kind {
            UNIT_TYPE_AIRPORT => {
                let half = (h.class(UNIT_TYPE_AIRPORT).size / 2) as i32;
                direction = h.facing([x.wrapping_sub(half), y.wrapping_sub(half)], true);
                if let Some(&angle) = WALL_ROTATIONS.get(direction) {
                    h.edit(g, |o| o.yaw(angle));
                }
            }
            UNIT_TYPE_AIRPORT_RUNWAY => {
                let d = ((class.size as u32).wrapping_mul(i as u32) as f32) as i32;
                h.edit(g, |o| match direction {
                    0 => o.fields.mTileY = y.wrapping_add(d),
                    1 => o.fields.mTileY = y.wrapping_sub(d),
                    2 => o.fields.mTileX = x.wrapping_add(d),
                    3 => o.fields.mTileX = x.wrapping_sub(d),
                    _ => {}
                });
            }
            UNIT_TYPE_FARM | UNIT_TYPE_ROBOTIC_FARM if count != 1 => {
                let [tx, ty] = h.farm_slot(initial.tile, i as i32);
                h.edit(g, |o| o.tile(tx, ty));
            }
            _ => {}
        }
        let p = h.placement(g);
        let c = p.class;
        if (c.size > 1 || h.land_building(c) || (c.kind != UNIT_TYPE_PATH_POINT && !c.complex)) && on_map {
            let [tx, ty] = p.tile;
            let d = if c.size & 1 == 0 { 0. } else { 0.5 };
            position[0] = tx as f32 + d;
            position[1] = ty as f32 + d;
            if h.terrain(tx.into(), ty.into()).is_some() {
                position[2] = h.mesh_height(position[0], position[1]);
                if position[2] < 0. {
                    position[2] = 0.;
                }
            }
        }
        h.edit(g, |o| o.position(position));
        if !on_map {
            h.edit(g, |o| o.fields.mCanPlace = false);
        } else if c.kind == UNIT_TYPE_AIRPORT_RUNWAY {
            // Each prior part triggers its own placement test in order.
            for j in 0..i {
                h.edit(g, |o| o.fields.mCanPlace = true);
                if !h.placeable_at(j) {
                    h.edit(g, |o| o.fields.mCanPlace = false);
                }
                if h.placement(g).placeable {
                    fill_square(h, g);
                }
            }
            if !h.placement(g).placeable {
                for k in 0..i {
                    let other = h.at(k);
                    h.edit(other, |o| o.fields.mCanPlace = false);
                }
            }
        } else {
            fill_square(h, g);
        }
        h.locate(g, position);
        let [gx, gy] = h.placement(g).tile;
        if h.terrain(gx.into(), gy.into()).is_none() {
            h.edit(g, |o| o.fields.mCanPlace = false);
        }
        i += 1;
    }
}

/// Turn and place the three pieces in centre, left, right order. The centre
/// tests the cursor's tile for water, the others test their own tiles.
pub fn preview_gate<H: GhostHost + ?Sized>(h: &mut H, direction: &mut i64) {
    let _lock = h.lock();
    if !h.in_view() {
        h.changed(false);
        return;
    }
    h.changed(true);
    let unit = h.pick();
    let tile = if unit != 0 { h.wall(unit) } else { None }.map_or_else(|| h.cursor_tile(), |w| w.tile);
    if unit != 0 {
        h.release(unit);
    }
    let (_, [left, middle, right]) = h.parts(0);
    let [x, y] = tile;
    if h.terrain(x.into(), y.into()).is_none() {
        return;
    }
    let marked =
        h.units(x, y).into_iter().take_while(|&u| u != 0).find_map(|u| h.wall(u)).and_then(|w| w.marked_direction);
    if let Some(d) = marked {
        *direction = d;
    }
    let points = h.gate_tiles(tile, *direction as i32);
    for (g, part) in [(middle, 2), (left, 0), (right, 4)] {
        h.turn_gate(g, *direction as i32, part as i32);
        let [tx, ty] = points[part];
        h.edit(g, |o| o.tile(tx, ty));
        let at = h.placement(g).tile;
        let [fx, fy] = at.map(|v| v as f32 + 0.5);
        let [wx, wy] = if part == 2 { tile } else { at };
        let z = match h.terrain(wx.into(), wy.into()) {
            None | Some(TERRAIN_DEEP_WATER | TERRAIN_SHALLOW_WATER) => 0.,
            _ => h.mesh_height(fx, fy),
        };
        h.edit(g, |o| o.position([fx, fy, z]));
        let [sx, sy] = at.map(i64::from);
        for i in 0..2 {
            for j in 0..2 {
                if h.terrain(sx + i, sy + j).is_some() {
                    sample(h, g, i * ROW + j, sx + i, sy + j, false);
                }
            }
        }
        h.edit(g, |o| {
            o.fields.mCanPlace = marked.is_some();
            o.footprint(0, 0, marked.is_some());
        });
    }
}
#[cfg(not(test))]
pub mod game {

    /// Screen picks run lazily, in placement order. An off-map pick still
    /// supplies the fallback ground position used by the ghost transform.
    pub trait PlacementQueries {
        fn in_view(&self) -> bool;
        fn ground(&self) -> (bool, [f32; 3]);
        fn pick_unit(&self) -> u64;
        fn tile(&self, out: &mut [i32; 2]);
    }

    pub struct Preview<'a, C> {
        pub(crate) preview: &'a crate::app::ghosts::GhostPreview,
        pub(crate) queries: C,
        pub(crate) owner: &'a dyn crate::world::game_hooks::GameWorld,
    }
    impl<'a, C> Preview<'a, C> {
        pub fn new(
            queries: C,
            owner: &'a dyn crate::world::game_hooks::GameWorld,
            preview: &'a crate::app::ghosts::GhostPreview,
        ) -> Self {
            Self { queries, preview, owner }
        }
    }
}

#[cfg(test)]
#[path = "ghost_body_tests.rs"]
pub(crate) mod tests;
