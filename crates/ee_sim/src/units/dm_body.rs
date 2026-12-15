//! `EEDoppelgangerManager`'s bodies (the units' lane, round 7; were EEDoppelgangerManager.cpp): the saved record's
//! `Load`, `Free`, the doppelganger finds, `AddToTiles` / `RemoveFromTiles`, `TileHidden`, `IsOutOfSight`,
//! `AddForUnseenUnit`, `TileShown`, `UnregisterPlayer`.
//! The manager preserves traversal order as tiles gain or lose images.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

/// `kUnitTypePathPoint`, `kUnitTypeWaypoint`, `kUnitTypeAirport`
const UNIT_TYPE_PATH_POINT: i64 = 0xdf;
const UNIT_TYPE_WAYPOINT: i64 = 0x104;
const UNIT_TYPE_AIRPORT: i64 = 0x42;
/// `kUnitCategoryResource`, `kUnitCategoryAmbient`
const CATEGORY_RESOURCE: i64 = 1;
const CATEGORY_AMBIENT: i64 = 0;
/// `kUnitFamilyFish`
const FAMILY_FISH: i64 = 0x12;
/// a tile out of a player's sight (`GetVisibility` at most this)
const OUT_OF_SIGHT: i64 = 1;

#[derive(Default, Clone, Copy)]
pub struct Image {
    pub unit: u64,
    pub player: u64,
    pub tile: u64,
    pub complex: bool,
    pub at: (i64, i64),
    pub size: i64,
    pub kind: i64,
    pub facing: i64,
    pub owner: u64,
}
#[derive(Default, Clone, Copy)]
pub struct Source {
    pub tile: u64,
    pub player: u64,
    pub complex: u64,
    pub previous: u64,
    pub next: u64,
    pub at: (i64, i64),
    pub size: i64,
    pub kind: i64,
    pub category: i64,
    pub family: i64,
    pub transient: bool,
    pub scaled: bool,
    pub alive: bool,
    pub cloaked: bool,
    pub cloakable: bool,
}
#[derive(Default, Clone, Copy)]
pub struct Viewer {
    pub id: i64,
    pub current: bool,
    pub saves: bool,
}

/// Immutable views are scoped to one query. In particular, drop the read
/// guard before updating the minimap, referencing a unit or loading media.
pub trait Records {
    fn image(&self, image: u64) -> Image;
    fn source(&self, unit: u64) -> Source;
    fn viewer(&self, player: u64) -> Viewer;
    fn player_at(&self, index: i64) -> u64;
    fn slot(&self, tile: u64, index: usize) -> Option<u64>;
    fn visibility(&self, tile: u64, player: i64) -> i64;
    fn map_size(&self) -> i64;
    fn snapshot_units(&self, tile: u64) -> Vec<u64>;
    fn tile_at(&self, x: i32, y: i32) -> u64;
}

pub trait DmHost {
    type View: Records;
    fn read<R>(&self, f: impl FnOnce(&Self::View) -> R) -> R;
    fn set_file(&mut self, file: u64) -> i64;
    fn read_value(&mut self) -> u32;
    fn read_coordinate(&mut self) -> (i64, i32);
    fn link(&mut self, tile: u64, image: u64, add: bool);
    fn dispose(&mut self, image: u64);
}

pub trait ImageManager: DmHost {
    fn read_flag(&mut self) -> (i64, bool);
    fn allocate(&mut self, complex: bool) -> u64;
    fn queue_repair(&mut self, image: u64, tile: u64);
    fn map_tile(&mut self, x: i32, y: i32) -> u64;
    fn create_image(&mut self, source: ImageSource) -> u64;
    fn load_image(&mut self, image: u64, version: (i64, i64));
    fn add_marker(&mut self, image: u64, unit: u64, wall: bool);
    fn remove_marker(&mut self, image: u64, at: [i32; 2], wall: bool);
    fn land_building(&self, unit: u64) -> bool;
    fn foundation(&self, complex: u64) -> bool;
    fn wonder(&self, unit: u64) -> bool;
    fn seen_by(&self, unit: u64, player: u64) -> bool;
}
pub struct ImageSource {
    pub unit: u64,
    pub player: u64,
}

/// Legacy records are skipped. Modern ones are registered for repair even
/// when the nested image load itself could not finish.
pub fn load<H: ImageManager + ?Sized>(h: &mut H, file: u64, major: i64, minor: i64, tile: u64) -> u64 {
    if h.set_file(file) != 0 {
        return 0;
    }
    if major == 0 && minor < 0xbd {
        h.read_value();
        for _ in 0..3 {
            h.read_coordinate();
        }
        h.read_value();
        if minor <= 0x64 {
            h.read_flag();
        }
        if minor >= 0x27 {
            h.read_value();
            h.read_value();
        }
        return 0;
    }
    let (status, complex) = h.read_flag();
    if status != 0 {
        return 0;
    }
    let d = h.allocate(complex);
    h.load_image(d, (major, minor));
    h.queue_repair(d, tile);
    d
}

/// `Free(doppelganger)`: cleared and returned to its pool.
pub fn free<H: DmHost + ?Sized>(h: &mut H, d: u64) {
    h.dispose(d);
}

fn lookup(view: &impl Records, tile: u64, unit: u64, player: Option<i64>) -> Option<u64> {
    let viewer = player.map(|p| view.player_at(p));
    let mut index = 0;
    while let Some(d) = view.slot(tile, index) {
        let image = view.image(d);
        if image.unit == unit && viewer.is_none_or(|v| v == image.player) {
            return Some(d);
        }
        index += 1;
    }
    None
}

pub fn has_doppelganger_of<H: DmHost + ?Sized>(h: &mut H, tile: u64, unit: u64, player: i64) -> bool {
    tile != 0 && h.read(|v| get_doppelganger(v, tile, unit, player).is_some())
}

pub fn has_doppelganger(view: &impl Records, tile: u64, unit: u64) -> bool {
    lookup(view, tile, unit, None).is_some()
}

/// Match the recorded viewer through the published player slot. A saved
/// player ID need not equal the position of its owner in a staged roster.
pub(super) fn get_doppelganger(view: &impl Records, tile: u64, unit: u64, player: i64) -> Option<u64> {
    lookup(view, tile, unit, Some(player))
}

/// Farm effects use the local player's remembered built state, except
/// while the camera or player can see everything.
pub fn remembered_built(world: &crate::World, unit: &crate::world::Unit) -> Option<bool> {
    let viewer = crate::world::WorldView::from_world(world)?.current_player()?;
    if viewer.sees_all() || world.shared.camera.free() {
        return None;
    }
    let tile = world.map()?.tile_at_pos(unit.rts.mTile?)?;
    let handle = get_doppelganger(world, tile.as_handle(), unit.as_handle(), viewer.id().into())?;
    Some(world.doppelganger(crate::ids::DoppelgangerId::from_raw(handle)?)?.is_built())
}

/// `AddToTiles` (`add`) / `RemoveFromTiles`: a doppelganger on (off) every tile of its unit's square, for an
/// airport also the 3 runway squares ahead.
pub fn tiles<H: ImageManager + ?Sized>(h: &mut H, d: u64, x: i64, y: i64, runways: bool, add: bool) {
    let image = h.read(|v| v.image(d));
    let size = image.size as u32 as i64;
    for i in 0..size {
        for j in 0..size {
            let tile = h.map_tile((x + j) as i32, (y + i) as i32);
            if tile != 0 {
                h.link(tile, d, add);
            }
        }
    }
    if !runways {
        return;
    }
    let facing = image.facing;
    for k in 1..=3 {
        let (dx, dy) = match facing {
            0 => (0, k * size),
            1 => (0, -k * size),
            2 => (k * size, 0),
            _ => (-k * size, 0),
        };
        tiles(h, d, (x + dx) as i32 as i64, (y + dy) as i32 as i64, false, add);
    }
}

/// `TileHidden(tile, player)`: as a tile drops out of a player's sight, he is left doppelgangers of the resources,
/// ambients, fish and built land buildings there (foundations only his own) wholly out of sight; all parts of a
/// complex one.
pub fn tile_hidden<H: ImageManager + ?Sized>(h: &mut H, tile: u64, player: u64) {
    if tile == 0 {
        return;
    }
    let Some((viewer, units)) = h.read(|v| {
        let viewer = v.viewer(player);
        let units = v.snapshot_units(tile);
        (!units.is_empty() && v.visibility(tile, viewer.id) <= OUT_OF_SIGHT).then_some((viewer, units))
    }) else {
        return;
    };
    for unit in units.into_iter().filter(|u| *u != 0) {
        let source = h.read(|v| v.source(unit));
        if source.transient || matches!(source.kind, UNIT_TYPE_PATH_POINT | UNIT_TYPE_WAYPOINT) {
            continue;
        }
        if !(source.natural()
            || h.land_building(unit) && source.alive && (!h.foundation(source.complex) || source.player == player))
        {
            continue;
        }
        if has_doppelganger_of(h, source.tile, unit, viewer.id) || !is_out_of_sight(h, unit, player) {
            continue;
        }
        let (mut part, airport) = h.read(|v| {
            let part = carrier(v, unit);
            (part, v.source(part).kind == UNIT_TYPE_AIRPORT)
        });
        while part != 0 {
            let info = h.read(|v| v.source(part));
            if info.tile != 0 && info.scaled {
                add_doppelganger(h, part, player, viewer.current, airport);
            }
            part = if airport { 0 } else { h.read(|v| next(v, part)) };
        }
    }
}

impl Source {
    fn natural(&self) -> bool {
        matches!(self.category, CATEGORY_RESOURCE | CATEGORY_AMBIENT) || self.family == FAMILY_FISH
    }
}

fn carrier(v: &impl Records, unit: u64) -> u64 {
    let mut part = v.source(unit).complex;
    if part == 0 {
        return unit;
    }
    loop {
        let previous = v.source(part).previous;
        if previous == 0 {
            return part;
        }
        part = previous;
    }
}

fn next(v: &impl Records, unit: u64) -> u64 {
    let part = v.source(unit).complex;
    if part == 0 {
        0
    } else {
        v.source(part).next
    }
}

fn add_doppelganger<H: ImageManager + ?Sized>(h: &mut H, unit: u64, player: u64, current: bool, wall: bool) {
    let d = h.create_image(ImageSource { unit, player });
    if current {
        h.add_marker(d, unit, wall);
    }
    let (x, y) = h.read(|v| v.source(unit).at);
    tiles(h, d, x, y, wall, true);
}

pub fn is_out_of_sight<H: ImageManager + ?Sized>(h: &mut H, unit: u64, player: u64) -> bool {
    let (mut part, complex, id) = h.read(|v| (carrier(v, unit), v.source(unit).complex != 0, v.viewer(player).id));
    if complex && h.wonder(part) {
        return false;
    }
    // No mutations or host callbacks during the footprint scan. Resolve all
    // part links, coordinates and visibility from the same active map.
    h.read(|v| {
        if complex && v.source(part).cloaked {
            return false;
        }
        while part != 0 {
            let info = v.source(part);
            let size = (info.size as i32).max(1) as u32;
            let (x, y) = (info.at.0 as u32, info.at.1 as u32);
            for i in x..x.wrapping_add(size) {
                for j in y..y.wrapping_add(size) {
                    let tile = v.tile_at(i as i32, j as i32);
                    if tile == 0 || v.visibility(tile, id) > OUT_OF_SIGHT {
                        return false;
                    }
                }
            }
            part = next(v, part);
        }
        true
    })
}

pub fn add_for_unseen_unit<H: ImageManager + ?Sized>(h: &mut H, unit: u64) {
    let Some(source) = h.read(|v| {
        let source = v.source(unit);
        (source.tile != 0 && v.viewer(source.player).saves).then_some(source)
    }) else {
        return;
    };
    let player = source.player;
    if h.seen_by(unit, player) {
        return;
    }
    let info = h.read(|v| v.source(unit));
    if !(info.natural()
        || h.land_building(unit)
            && info.alive
            && !info.cloakable
            && (!h.foundation(info.complex) || info.player == player))
        || !info.scaled
    {
        return;
    }
    tile_shown(h, source.tile, info.at.0, info.at.1, info.player);
    let (airport, current) = h.read(|v| (v.source(unit).kind == UNIT_TYPE_AIRPORT, v.viewer(player).current));
    add_doppelganger(h, unit, player, current, airport);
}

/// The minimap removal of a doppelganger at (x, y).
fn minimap_remove<H: ImageManager + ?Sized>(h: &mut H, d: u64, x: i64, y: i64, wall: bool) {
    h.remove_marker(d, [x as i32, y as i32], wall);
}

/// `TileShown(tile, x, y, player)`: as a tile comes into a player's sight, his doppelgangers on it are taken off the
/// map and the minimap and freed.
pub fn tile_shown<H: ImageManager + ?Sized>(h: &mut H, tile: u64, x: i64, y: i64, player: u64) {
    let current = h.read(|v| v.viewer(player).current);
    let mut index = 0;
    while let Some((d, image)) = h.read(|v| v.slot(tile, index).map(|d| (d, v.image(d)))) {
        if image.player != player {
            index += 1;
            continue;
        }
        let wall = image.kind == UNIT_TYPE_AIRPORT;
        let (tx, ty) = if image.complex { image.at } else { (x, y) };
        if current {
            minimap_remove(h, d, tx, ty, wall);
        }
        tiles(h, d, tx, ty, wall, false);
        free(h, d);
        // The next entry slid into this slot. Read it after the callbacks.
    }
}

pub fn unregister_player<H: ImageManager + ?Sized>(h: &mut H, player: u64) {
    let (current, size) = h.read(|v| (v.viewer(player).current, v.map_size()));
    for x in 0..size {
        for y in 0..size {
            let tile = h.map_tile(x as i32, y as i32);
            if tile == 0 {
                continue;
            }
            let mut index = 0;
            while let Some((d, image)) = h.read(|v| v.slot(tile, index).map(|d| (d, v.image(d)))) {
                if (image.tile == 0 || image.tile == tile) && (image.player == player || image.owner == player) {
                    let wall = image.kind == UNIT_TYPE_AIRPORT;
                    if current && image.player == player {
                        minimap_remove(h, d, x, y, wall);
                    }
                    tiles(h, d, x, y, wall, false);
                    free(h, d);
                } else {
                    index += 1;
                }
            }
        }
    }
}

/// The file and the last values read by one manager or doppelganger call.
/// A nested load advances the same file but has its own result fields.
struct DmFile<F> {
    file: F,
    value: u32,
    coordinate: i32,
    flag: u8,
}

impl<F: ee_base::fs::field_io::FieldIo> DmFile<F> {
    fn new(file: F) -> Self {
        Self { file, value: 0, coordinate: 0, flag: 0 }
    }

    fn read_value(&mut self) -> i32 {
        self.file.read_u32(&mut self.value)
    }

    fn read_coordinate(&mut self) -> i32 {
        self.file.read_i32(&mut self.coordinate)
    }

    fn read_flag(&mut self) -> i32 {
        self.file.read_u8(&mut self.flag)
    }

    fn write_flag(&mut self, flag: bool) -> i32 {
        self.file.write_u8(u8::from(flag))
    }

    fn write_id(&mut self, id: u32) -> i32 {
        self.file.write_u32(id)
    }
}

pub mod game {
    use super::*;
    use crate::world::game_hooks::GameWorld;
    use ee_base::fs::{field_io::CppFileIo, status, CppFile};
    use std::os::raw::c_void;

    pub struct Game<'a> {
        owner: &'a dyn GameWorld,
        saved: Option<DmFile<CppFileIo>>,
    }

    impl<'a> Game<'a> {
        pub fn for_owner(owner: &'a dyn GameWorld) -> Self {
            Self { owner, saved: None }
        }

        pub fn for_optional_owner(owner: Option<&'a dyn GameWorld>) -> Self {
            Self { owner: owner.unwrap_or(&crate::astar::world_view::RegisteredWorld), saved: None }
        }
    }

    impl ImageManager for Game<'_> {
        fn map_tile(&mut self, x: i32, y: i32) -> u64 {
            self.read(|w| w.tile_at(x, y))
        }
        fn create_image(&mut self, ImageSource { unit, player }: ImageSource) -> u64 {
            let created = NewImage::Live.commit_in(self.owner, unit);
            crate::units::dop_file::game::initialize_in(
                self.owner,
                created.id,
                ImageSource { unit, player },
                (created.tile, created.complex),
            );
            created.id
        }
        fn load_image(&mut self, image: u64, (major, minor): (i64, i64)) {
            // A nested load advances the same file but has separate scratch values.
            if let Some(saved) = &self.saved {
                let CppFileIo(file) = &saved.file;
                crate::units::dop_file::game::load_in(self.owner, image, *file, (major, minor));
            }
        }
        fn add_marker(&mut self, image: u64, unit: u64, wall: bool) {
            #[cfg(not(test))]
            {
                use crate::app::minimap::live::{building, Building};
                building(image, Building::AddAt(unit), wall);
            }
            #[cfg(test)]
            let _ = (image, unit, wall);
        }
        fn remove_marker(&mut self, image: u64, at: [i32; 2], wall: bool) {
            #[cfg(not(test))]
            {
                use crate::app::minimap::live::{building, Building};
                building(image, Building::RemoveAt(at), wall);
            }
            #[cfg(test)]
            let _ = (image, at, wall);
        }

        fn read_flag(&mut self) -> (i64, bool) {
            let s = self.saved.as_mut().unwrap();
            (i64::from(s.read_flag()), s.flag != 0)
        }
        fn allocate(&mut self, complex: bool) -> u64 {
            NewImage::Saved(complex).commit_in(self.owner, 0).id
        }
        fn queue_repair(&mut self, image: u64, tile: u64) {
            QueueImage { tile }.commit_in(self.owner, image);
        }
        fn land_building(&self, unit: u64) -> bool {
            self.read(|w| {
                crate::units::rec::unit_in(w, unit)
                    .and_then(|u| w.class(u.unit.mUnitClass?))
                    .is_some_and(|c| crate::units::cls_dispatch::is_land_building(c.fields.mCategory as usize))
            })
        }
        fn foundation(&self, complex: u64) -> bool {
            self.read(|w| {
                crate::units::rec::unit_in(w, complex).is_some_and(|u| {
                    u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT && u.complex.mIsFoundation
                })
            })
        }
        fn wonder(&self, unit: u64) -> bool {
            self.read(|w| {
                let u = crate::world::UnitView::from_world_handle(w, unit)?;
                let technology = i64::from(u.class_in(w)?.technology());
                let node = u.player_in(w)?.tech_tree_in(w)?.node(technology)?;
                Some(node.data()?.mKind == 4)
            })
            .unwrap_or(false)
        }
        fn seen_by(&self, unit: u64, player: u64) -> bool {
            #[cfg(not(test))]
            {
                crate::combat::cg_query::is_seen_by_for(Some(self.owner), unit, player, true)
            }
            #[cfg(test)]
            {
                self.read(|w| {
                    let source = w.source(unit);
                    let viewer = w.viewer(player);
                    source.tile != 0 && w.visibility(source.tile, viewer.id) > OUT_OF_SIGHT
                })
            }
        }
    }

    impl DmHost for Game<'_> {
        type View = crate::World;
        fn read<R>(&self, f: impl FnOnce(&Self::View) -> R) -> R {
            self.owner.inspect(f)
        }
        fn set_file(&mut self, file: u64) -> i64 {
            if file == 0 {
                self.saved = None;
                return i64::from(status::FAILED);
            }
            self.saved = Some(DmFile::new(CppFileIo(CppFile(file as *mut c_void))));
            0
        }
        fn read_value(&mut self) -> u32 {
            let s = self.saved.as_mut().unwrap();
            s.read_value();
            s.value
        }
        fn read_coordinate(&mut self) -> (i64, i32) {
            let s = self.saved.as_mut().unwrap();
            (i64::from(s.read_coordinate()), s.coordinate)
        }
        fn link(&mut self, tile: u64, image: u64, add: bool) {
            if tile == 0 {
                return;
            }
            if let Some(d) = crate::units::obj_fields::doppelganger_id(image) {
                self.owner.update(|w| {
                    if let Some(m) = w.map_mut() {
                        if let Some(idx) = m.array_index_of_handle(tile) {
                            if let Some(t) = m.tile_by_array_index_mut(idx as usize) {
                                if add {
                                    t.add_doppelganger(d);
                                } else {
                                    t.remove_doppelganger(d);
                                }
                            }
                        }
                    }
                });
            }
        }
        fn dispose(&mut self, image: u64) {
            let (assets, model) = crate::units::dm_dop::clear(self, image, |w| w.shared.clone());
            if let Some(model) = model {
                crate::units::dop_more::release_model_in(self.owner, image, model, |model| {
                    #[cfg(not(test))]
                    assets.object_media(model.raw(), false);
                    #[cfg(test)]
                    let _ = (&assets, model);
                });
            }
            if image != 0 {
                // The original manager cleared before returning the image to its pool,
                // whose destructor cleared again before releasing the slot.
                crate::units::dm_dop::release_references(self, image, |_| ());
                if let Some(model) = RetireImage::Unlink.commit_in(self.owner, image) {
                    #[cfg(not(test))]
                    assets.object_media(model.raw(), false);
                    #[cfg(test)]
                    let _ = (&assets, model);
                    RetireImage::AfterUnload.commit_in(self.owner, image);
                }
            }
        }
    }
    use crate::units::{
        dm_dop::{ImageRecord, LinkedImage, Links},
        dop_records::{NewImage, QueueImage, RecordUpdate, RetireImage},
    };
    impl ImageRecord for Game<'_> {
        fn write_flag(&mut self, flag: bool) -> i64 {
            i64::from(self.saved.as_mut().unwrap().write_flag(flag))
        }
        fn write_id(&mut self, id: u32) -> i64 {
            i64::from(self.saved.as_mut().unwrap().write_id(id))
        }
        fn resolve_unit(&self, id: u32) -> u64 {
            self.owner
                .inspect(|w| crate::units::player_units::UnitQuery::WorldId(id).read_in(w, |_, h| h))
                .unwrap_or_default()
        }
        fn reference(&mut self, unit: u64) {
            #[cfg(not(test))]
            crate::units::cu_fwd_view::add_unit_ref_in(self.owner, unit);
            #[cfg(test)]
            self.owner.update(|world| {
                let _ = crate::units::step::UnitStep::for_tick(world, unit).retain();
            });
        }
        fn release(&mut self, unit: u64) {
            #[cfg(not(test))]
            crate::units::cu_fwd_view::release_unit_ref_in(self.owner, unit);
            #[cfg(test)]
            self.owner.update(|world| {
                let _ = crate::units::step::UnitStep::for_tick(world, unit).release(|_, _| ());
            });
        }
        fn media(&mut self, unit: u64, load: bool) {
            let media = self.read(|w| {
                let u = crate::units::rec::unit_in(w, unit)?;
                let stats = w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats))?;
                Some((w.shared.clone(), stats.model_handle()))
            });
            if let Some((assets, model)) = media {
                #[cfg(not(test))]
                assets.object_media(model as usize, load);
                #[cfg(test)]
                let _ = (assets, model, load);
            }
        }
        fn update(&mut self, image: u64, links: Links) -> LinkedImage {
            links.commit_in(self.owner, image)
        }
    }
}

#[cfg(test)]
#[path = "dm_body_tests.rs"]
mod tests;

#[cfg(test)]
mod multi_world_tests {
    use super::*;
    use crate::ids::{ClassId, DoppelgangerId, PlayerId, TilePos, UnitId};
    use crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    use crate::world::game_hooks::{GameWorld, WorldAccess};
    use crate::world::{Map, Player, Unit, UnitClass};
    use std::panic::Location;
    use std::sync::Mutex;

    struct TestOwner(Mutex<WorldAccess>);

    impl GameWorld for TestOwner {
        fn read(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            self.0.try_lock().expect("non-reentrant World read").read(caller, f);
        }
        fn write(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            self.0.try_lock().expect("non-reentrant World write").write(caller, edit_fn(f));
        }
    }

    fn edit_fn(f: &mut dyn FnMut(&mut crate::World)) -> &mut dyn FnMut(&mut crate::World) {
        f
    }

    struct Handles {
        unit_id: UnitId,
        unit: u64,
        tile: u64,
        player: u64,
    }

    fn build_session(hit_points: i32) -> (TestOwner, Handles) {
        let mut world = crate::World::new();

        let class_id = ClassId::new(1);
        let mut cls = UnitClass::new();
        // Category 2 is a land building with 1x1 footprint and non-zero scale.
        cls.fields.mCategory = 2;
        cls.fields.mUnitType = 43;
        cls.fields.mTileSize = 1;
        cls.fields.mScale = 1.0;
        world.unit_classes_mut().insert(class_id, cls);

        let mut map = Box::new(Map::new(1.0));
        map.rts.mSize = 2;
        map.set_player_count(2);
        map.reserve_tiles(1);
        map.reset_grid(4);
        let (idx, tile) = map.take_next_tile(0.0).unwrap();
        map.set_grid_slot(0, 0, Some(idx));
        // Player 1 visibility = 1 (explored, out of sight).
        map.tile_by_array_index_mut(idx as usize).unwrap().set_visibility_word(0, 0x0001_0000);

        let mut sim_player = Box::new(Player::new());
        sim_player.rts.mPlayerID = 1;
        sim_player.rts.mSaveVisMap = true;
        let player = sim_player.as_handle();
        let player_id = PlayerId::new(1).unwrap();
        world.set_player(player_id, sim_player);

        let mut u = Box::new(Unit::new(true));
        u.rts.mObjectKind.mValue = EE_OBJECT_COMPLEX_UNIT;
        u.rts.mUnitID = 0x0100_0001;
        u.rts.mIsValid = true;
        u.rts.mPlayer = Some(player_id);
        u.rts.mTile = Some(TilePos::new(0, 0));
        u.rts.mTileX = 0;
        u.rts.mTileY = 0;
        u.unit.mHitPoints = hit_points;
        u.unit.mUnitClass = Some(class_id);
        u.complex.mIsBuilt = true;
        u.physical_model.scale = 1.0;
        let (unit_id, unit) = world.units_mut().insert(u, true);
        world.units_mut().get_mut(unit_id).unwrap().unit.mComplexUnit = Some(unit_id);
        map.tile_by_array_index_mut(idx as usize).unwrap().add_unit_raw(unit);
        world.install_map(map);

        (TestOwner(Mutex::new(WorldAccess::new(world))), Handles { unit_id, unit, tile, player })
    }

    #[test]
    fn game_for_owner_isolates_doppelgangers_across_two_independent_worlds() {
        let (owner_a, a) = build_session(120);
        let (owner_b, b) = build_session(340);
        assert_eq!(a.unit_id, b.unit_id);

        // Hiding tile (0, 0) in world A creates a doppelganger only in world A.
        tile_hidden(&mut game::Game::for_owner(&owner_a), a.tile, a.player);
        assert!(game::Game::for_owner(&owner_a).read(|w| has_doppelganger(w, a.tile, a.unit)));
        assert!(!game::Game::for_owner(&owner_b).read(|w| has_doppelganger(w, b.tile, b.unit)));
        assert!(!game::Game::for_owner(&owner_b).read(|w| has_doppelganger(w, a.tile, a.unit)));

        // Adding an unseen unit in world B allocates the exact same raw DoppelgangerId handle (1)
        // in world B without colliding with world A's live doppelganger.
        add_for_unseen_unit(&mut game::Game::for_owner(&owner_b), b.unit);
        let dop_a = game::Game::for_owner(&owner_a).read(|w| w.slot(a.tile, 0).unwrap());
        let dop_b = game::Game::for_owner(&owner_b).read(|w| w.slot(b.tile, 0).unwrap());
        assert_eq!(dop_a, dop_b);
        let dop_id = DoppelgangerId::from_raw(dop_a).unwrap();

        let packed_a =
            game::Game::for_owner(&owner_a).read(|w| w.doppelganger(dop_id).unwrap().complex.mPackedHitPoints);
        let packed_b =
            game::Game::for_owner(&owner_b).read(|w| w.doppelganger(dop_id).unwrap().complex.mPackedHitPoints);
        assert_eq!(packed_a & i32::MAX, 120);
        assert_eq!(packed_b & i32::MAX, 340);

        // Showing tile (0, 0) in world A frees world A's doppelganger while leaving world B's intact.
        tile_shown(&mut game::Game::for_owner(&owner_a), a.tile, 0, 0, a.player);
        assert!(!game::Game::for_owner(&owner_a).read(|w| has_doppelganger(w, a.tile, a.unit)));
        assert!(game::Game::for_owner(&owner_a).read(|w| w.doppelganger(dop_id).is_none()));
        assert!(game::Game::for_owner(&owner_b).read(|w| has_doppelganger(w, b.tile, b.unit)));
        assert_eq!(
            game::Game::for_owner(&owner_b).read(|w| w.doppelganger(dop_id).unwrap().complex.mPackedHitPoints)
                & i32::MAX,
            340
        );

        // Showing tile (0, 0) in world B frees world B's doppelganger cleanly.
        tile_shown(&mut game::Game::for_owner(&owner_b), b.tile, 0, 0, b.player);
        assert!(!game::Game::for_owner(&owner_b).read(|w| has_doppelganger(w, b.tile, b.unit)));
        assert!(game::Game::for_owner(&owner_b).read(|w| w.doppelganger(dop_id).is_none()));

        // The implicit fallback test world was never touched.
        assert!(crate::world::game_hooks::with_world(|w| w.doppelganger(dop_id).is_none()));
    }
}
