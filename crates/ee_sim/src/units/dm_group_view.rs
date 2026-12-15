//! Visibility and image snapshots from a single borrowed world.
use super::{
    dm_body::{Image, Records, Source, Viewer},
    dm_dop::{SaveRecord, SaveView},
    obj_fields::doppelganger_id,
    rec,
};
use crate::world::{view::WorldView, UnitView};

fn tile(w: &crate::World, handle: u64) -> Option<&crate::world::Tile> {
    let map = w.map()?;
    map.tile_by_array_index(map.array_index_of_handle(handle)? as usize)
}

impl SaveView for crate::World {
    type Tail =
        (super::obj_fields::EeUnitsComplexDopFields, std::sync::Arc<crate::geom::graphic_store::GraphicLibrary>);
    fn save_record(&self, handle: u64) -> SaveRecord<Self::Tail> {
        let Some(image) = doppelganger_id(handle).and_then(|id| self.doppelganger(id)) else {
            return SaveRecord::default();
        };
        let ids = rec::unit_in(self, image.base.mUnit.raw() as u64)
            .filter(|unit| unit.rts.mIsValid)
            .map(|unit| (unit.rts.mUnitID, self.viewer(image.base.mPlayer.raw() as u64).id as u32));
        SaveRecord { ids, tail: image.base.mIsComplex.then(|| (image.complex, self.shared.graphics.clone())) }
    }
}

impl Records for crate::World {
    fn tile_at(&self, x: i32, y: i32) -> u64 {
        self.map().and_then(|map| map.tile(i64::from(x as u32), i64::from(y as u32))).map_or(0, |t| t.as_handle())
    }
    fn snapshot_units(&self, t: u64) -> Vec<u64> {
        tile(self, t).map(crate::world::Tile::unit_snapshot).unwrap_or_default()
    }
    fn image(&self, handle: u64) -> Image {
        let Some(d) = doppelganger_id(handle).and_then(|id| self.doppelganger(id)) else { return Image::default() };
        // An image can outlive the unit. Keep its own fields when the unit or class is gone.
        let unit = d.base.mUnit.raw() as u64;
        let u = rec::unit_in(self, unit);
        let class = u.and_then(|u| self.class(u.unit.mUnitClass?));
        Image {
            unit,
            player: d.base.mPlayer.raw() as u64,
            complex: d.base.mIsComplex,
            tile: d.base.mTile.and_then(|i| self.map()?.tile_by_array_index(i as usize)).map_or(0, |t| t.as_handle()),
            at: (d.complex.mTileX as i64, d.complex.mTileY as i64),
            size: class.map_or(0, |c| c.fields.mTileSize as i64),
            kind: class.map_or(0, |c| c.fields.mUnitType as i64),
            owner: u.and_then(|u| u.rts.mPlayer).map_or(0, |p| self.player_handle(p)),
            facing: u.and_then(|u| self.units().get(u.unit.mComplexUnit?)).map_or(0, |c| c.complex.mFacing as i64),
        }
    }
    fn source(&self, handle: u64) -> Source {
        let Some(u) = UnitView::from_world_handle(self, handle) else { return Source::default() };
        if !u.is_unit() {
            return Source::default();
        }
        let mut info = Source {
            tile: u.tile_in(self).map_or(0, |t| t.handle()),
            player: u.player_in(self).map_or(0, |p| p.handle()),
            complex: u.complex_unit_handle_in(self),
            at: u.tile_xy(),
            alive: u.hit_points() > 0,
            cloakable: u.complex_unit_in(self).is_some_and(|c| c.is_complex() && c.cloakable()),
            ..Source::default()
        };
        // Ordinary units have no part chain or cloak state of their own.
        if u.is_complex() {
            info.previous = self.units().handle_of_opt(u.previous_part_id());
            info.next = self.units().handle_of_opt(u.next_part_id());
            info.cloaked = u.cloakable() && u.cloaked();
        }
        if let Some(c) = u.class_in(self) {
            let k = &c.unit_class().fields;
            info.size = c.tile_size();
            info.kind = c.unit_type() as i64;
            info.category = c.category() as i64;
            info.family = c.family() as i64;
            info.transient = k.mIsFlare || k.mIsBoobyTrap;
            info.scaled = k.mScale != 0.;
        }
        info
    }
    fn viewer(&self, player: u64) -> Viewer {
        let p = self.player_id_of_addr(player as usize).and_then(|id| self.player(id));
        Viewer {
            id: p.map_or(0, |p| i64::from(p.raw_id())),
            saves: p.is_some_and(|p| p.rts.mSaveVisMap),
            current: WorldView::from_world(self)
                .is_some_and(|w| w.player(w.current_player_index() as usize).map_or(0, |p| p.handle()) == player),
        }
    }
    fn player_at(&self, index: i64) -> u64 {
        WorldView::from_world(self).and_then(|w| w.player(index as usize)).map_or(0, |p| p.handle())
    }
    fn map_size(&self) -> i64 {
        WorldView::from_world(self).and_then(|w| w.map()).map_or(0, |m| m.size())
    }
    fn slot(&self, t: u64, index: usize) -> Option<u64> {
        Some(tile(self, t)?.doppelgangers().get(index)?.to_raw())
    }
    fn visibility(&self, t: u64, player: i64) -> i64 {
        tile(self, t).map_or(0, |t| i64::from(t.visibility(player as u32 as usize)))
    }
}

#[test]
fn ordinary_source_and_orphaned_image_use_only_their_own_records() {
    use crate::units::{kinds::EE_OBJECT_UNIT, obj_fields::DoppelgangerObj, player_objects::UnitPtrHandle};
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::unit::Unit::new(false));
    unit.rts.mObjectKind.mValue = EE_OBJECT_UNIT;
    unit.rts.mUnitID = 47;
    unit.rts.mIsValid = true;
    unit.rts.mTileX = 3;
    let (id, handle) = world.units_mut().insert(unit, false);
    let info = world.source(handle);
    assert_eq!((info.at.0, info.complex, info.previous, info.next), (3, 0, 0, 0));
    assert!(!info.cloaked);
    let mut image = DoppelgangerObj::default();
    image.base.mUnit = UnitPtrHandle::from_raw(handle as usize);
    image.base.mIsComplex = true;
    image.complex.mFrame = 73;
    let key = world.register_doppelganger(image);
    let live = world.save_record(key.to_raw());
    assert_eq!(live.ids, Some((47, 0)));
    let (tail, graphics) = live.tail.unwrap();
    assert_eq!(tail.mFrame, 73);
    assert!(std::sync::Arc::ptr_eq(&graphics, &world.shared.graphics));
    world.units_mut().remove(id);
    let orphan = world.image(key.to_raw());
    let record = world.save_record(key.to_raw());
    assert_eq!(record.ids, None);
    let (tail, saved_graphics) = record.tail.unwrap();
    assert_eq!(tail.mFrame, 73);
    assert!(std::sync::Arc::ptr_eq(&graphics, &saved_graphics));
    assert_eq!(orphan.unit, handle);
    world.remove_doppelganger(key);
    assert_eq!(world.image(key.to_raw()).unit, 0);
    assert!(world.save_record(key.to_raw()).tail.is_none());
}
