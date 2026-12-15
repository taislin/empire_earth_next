//! A full tree sends the gatherer along a line from its last eligible nearby drop site (or itself)
//! to the target. The nearby units and each tile's contents are detached before callbacks.

const RESOURCE_WOOD: u32 = 3;

pub trait GtHost {
    fn load(&mut self, unit: u64) -> (i32, u32);
    fn resource_type(&mut self, unit: u64) -> u32;
    fn clear_load(&mut self, unit: u64);
    fn free_spot(&mut self, unit: u64, tree: u64) -> bool;
    fn animal(&mut self, resource: u64) -> bool;
    fn set_gathered(&mut self, unit: u64, resource: u64);
    fn tile(&mut self, unit: u64) -> [i32; 2];
    fn forest_id(&mut self, tile: [i32; 2]) -> u16;
    fn forest_size(&mut self, id: u16) -> u32;
    fn sight(&mut self, unit: u64) -> f32;
    fn units_in_radius(&mut self, center: [f32; 2], radius: f32) -> Vec<u64>;
    fn player(&mut self, unit: u64) -> u64;
    fn accepts_wood(&mut self, unit: u64) -> bool;
    fn snapshot_units(&mut self, tile: [i32; 2]) -> Vec<u64>;
    fn can_gather(&mut self, unit: u64, tree: u64, tile: [i32; 2]) -> bool;
    fn has_gather_point(&mut self, unit: u64, tree: u64) -> bool;
}

/// Return the first reachable alternative tree in the same forest, or zero.
pub fn gather_next_tree<H: GtHost + ?Sized>(h: &mut H, unit: u64, resource: u64) -> u64 {
    let (amount, carried) = h.load(unit);
    let kind = h.resource_type(resource);
    if amount > 0 && carried != kind {
        h.clear_load(unit);
    }
    if kind != RESOURCE_WOOD || h.free_spot(unit, resource) {
        if !h.animal(resource) {
            h.set_gathered(unit, resource);
        }
        return 0;
    }
    let tree_tile = h.tile(resource);
    let forest = h.forest_id(tree_tile);
    if h.forest_size(forest) <= 1 {
        return 0;
    }
    let radius = h.sight(unit);
    let nearby = h.units_in_radius(tree_tile.map(|n| n as f32), radius);
    let player = h.player(unit);
    let from = nearby
        .into_iter()
        .rev()
        .find(|&site| h.player(site) == player && h.accepts_wood(site))
        .filter(|&site| site != 0)
        .unwrap_or(unit);
    let start = h.tile(from);
    // Gathering and drop-site checks may reenter the simulation.
    let target = h.tile(resource);
    if start == target {
        return 0;
    }
    for tile in ee_base::math::u2d::line_tiles(start, target, 1.0) {
        for tree in h.snapshot_units(tile) {
            if tree != 0
                && h.resource_type(tree) == RESOURCE_WOOD
                && h.can_gather(unit, tree, tile)
                && h.has_gather_point(unit, tree)
                && h.forest_id(tile) == forest
            {
                return tree;
            }
        }
    }
    0
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;
    use crate::units::{rec, unit_geom};
    #[derive(Default)]
    struct Game {
        records: crate::units::eu_more::Game,
        history: Option<std::sync::Arc<std::sync::Mutex<[f32; 3]>>>,
    }

    impl GtHost for Game {
        fn load(&mut self, unit: u64) -> (i32, u32) {
            crate::units::unit_queries::UnitQueries { unit, class: 0 }.inspect_link(|world, u| {
                self.history = Some(world.unit_diagnostics.gather_spot.get_or_init(Default::default).clone());
                u.map(|u| (u.unit.mResourceAmount, u.unit.mResourceType)).unwrap_or_default()
            })
        }
        fn resource_type(&mut self, unit: u64) -> u32 {
            rec::with_unit(unit, |u| u.unit.mResourceType).unwrap_or_default()
        }
        fn clear_load(&mut self, unit: u64) {
            use crate::units::eu_more::UnitRecords;
            self.records.records(|w| crate::units::cu_view::UnitEdit::ResourceAmount(0).apply_in(w, unit));
        }
        fn free_spot(&mut self, unit: u64, tree: u64) -> bool {
            crate::units::uu_note::gather_spot(
                self.history.as_deref().expect("tree load precedes the search"),
                |spot| crate::units::uu_ffi::find_resource_spot(unit, tree, spot),
            )
        }
        fn animal(&mut self, resource: u64) -> bool {
            rec::with_unit_class(resource, |_, cls| cls.fields.mFamily == 0x11).unwrap_or(false)
        }
        fn set_gathered(&mut self, unit: u64, resource: u64) {
            crate::units::cu_misc::set_gathered_resource(
                &mut crate::units::cu_body::game::Game::default(),
                unit,
                resource,
            );
        }
        fn tile(&mut self, unit: u64) -> [i32; 2] {
            rec::with_unit(unit, |u| [u.rts.mTileX, u.rts.mTileY]).unwrap_or_default()
        }
        fn forest_id(&mut self, [x, y]: [i32; 2]) -> u16 {
            let Some(cm) = crate::astar::world_view::cm() else { return 0 };
            let forest = cm.area_at(crate::astar::cm_queries::CmArea::Forest, x, y);
            if forest == 0 {
                return 0;
            }
            crate::astar::objects::with_forest(forest, |f| f.id).unwrap_or(0)
        }
        fn forest_size(&mut self, id: u16) -> u32 {
            let Some(cm) = crate::astar::world_view::cm() else { return 0 };
            let forest = cm.tables().tables[crate::astar::cm::EeAStarCmTable::Forests as usize]
                .get(usize::from(id))
                .copied()
                .unwrap_or(0);
            if forest == 0 {
                0
            } else {
                crate::astar::cm_io::area_tile_count(forest) as u32
            }
        }
        fn sight(&mut self, unit: u64) -> f32 {
            unit_geom::with_unit(unit, |u| u.stats().map_or(0., |s| s.upgrade().fields.mLineOfSight + u.sight()))
                .unwrap_or_default()
        }
        fn units_in_radius(&mut self, center: [f32; 2], radius: f32) -> Vec<u64> {
            crate::units::uu_ffi::units_in_radius(center[0], center[1], radius)
        }
        fn player(&mut self, unit: u64) -> u64 {
            crate::units::unit_queries::UnitQueries { unit, class: 0 }
                .inspect_link(|world, u| rec::player_handle_in(world, u.and_then(|u| u.rts.mPlayer)))
        }
        fn accepts_wood(&mut self, unit: u64) -> bool {
            if !crate::units::uc_is::is_drop_site(rec::unit_class_handle(unit)) {
                return false;
            }
            let kind = self.resource_type(unit);
            kind == RESOURCE_WOOD || u64::from(kind) == crate::units::goal_view::RESOURCE_ANY
        }
        fn snapshot_units(&mut self, [x, y]: [i32; 2]) -> Vec<u64> {
            rec::MapSource::Active(0)
                .read(|_, map| map.tile(x.into(), y.into()).map(crate::world::Tile::unit_snapshot))
                .flatten()
                .unwrap_or_default()
        }
        fn can_gather(&mut self, unit: u64, tree: u64, [x, y]: [i32; 2]) -> bool {
            crate::units::eu_body::game::run_can_gather((unit, tree), (x.into(), y.into()), (false, false))
        }
        fn has_gather_point(&mut self, unit: u64, tree: u64) -> bool {
            crate::units::ucn_noted::ee_units_ucn_has_gather_point(rec::unit_class_handle(unit), unit, tree)
        }
    }
    pub fn ee_units_gather_next_tree(unit: u64, resource: u64) -> u64 {
        gather_next_tree(&mut Game::default(), unit, resource)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const UNIT: u64 = 1;
    const TREE: u64 = 2;
    #[derive(Default)]
    struct Mock {
        nearby: Vec<u64>,
        queries: Vec<([f32; 2], f32)>,
        load: (i32, u32),
        kind: u32,
        is_animal: bool,
        free: bool,
        gathered: Option<u64>,
        tiles: Vec<[i32; 2]>,
        forests: Vec<[i32; 2]>,
        tried: Vec<u64>,
        target: [i32; 2],
        tree_forest: u16,
        forest_size: u32,
    }
    impl GtHost for Mock {
        fn load(&mut self, _: u64) -> (i32, u32) {
            self.load
        }
        fn resource_type(&mut self, _: u64) -> u32 {
            self.kind
        }
        fn clear_load(&mut self, _: u64) {
            self.load.0 = 0
        }
        fn free_spot(&mut self, _: u64, _: u64) -> bool {
            self.free
        }
        fn animal(&mut self, _: u64) -> bool {
            self.is_animal
        }
        fn set_gathered(&mut self, _: u64, resource: u64) {
            self.gathered = Some(resource)
        }
        fn tile(&mut self, unit: u64) -> [i32; 2] {
            match unit {
                UNIT => [5, 5],
                TREE => self.target,
                _ => [unit as i32, 0],
            }
        }
        fn forest_id(&mut self, tile: [i32; 2]) -> u16 {
            self.forests.push(tile);
            if tile == self.target {
                4
            } else {
                self.tree_forest
            }
        }
        fn forest_size(&mut self, id: u16) -> u32 {
            assert_eq!(id, 4);
            self.forest_size
        }
        fn sight(&mut self, _: u64) -> f32 {
            7.5
        }
        fn units_in_radius(&mut self, center: [f32; 2], radius: f32) -> Vec<u64> {
            self.queries.push((center, radius));
            std::mem::take(&mut self.nearby)
        }
        fn player(&mut self, unit: u64) -> u64 {
            if unit == 6 {
                77
            } else {
                0
            }
        }
        fn accepts_wood(&mut self, unit: u64) -> bool {
            self.tried.push(unit);
            unit != 5
        }
        fn snapshot_units(&mut self, tile: [i32; 2]) -> Vec<u64> {
            self.tiles.push(tile);
            if tile == [7, 7] {
                vec![9]
            } else {
                vec![]
            }
        }
        fn can_gather(&mut self, unit: u64, tree: u64, tile: [i32; 2]) -> bool {
            (unit, tree, tile) == (UNIT, 9, [7, 7])
        }
        fn has_gather_point(&mut self, unit: u64, tree: u64) -> bool {
            (unit, tree) == (UNIT, 9)
        }
    }
    #[test]
    fn another_resource_but_an_animal_is_gathered_directly() {
        let mut h = Mock { kind: 1, load: (8, RESOURCE_WOOD), ..Default::default() };
        assert_eq!(gather_next_tree(&mut h, UNIT, TREE), 0);
        assert_eq!(h.load.0, 0);
        assert_eq!(h.gathered, Some(TREE));
        h.is_animal = true;
        h.gathered = None;
        gather_next_tree(&mut h, UNIT, TREE);
        assert_eq!(h.gathered, None);
    }
    #[test]
    fn a_tree_with_a_free_spot_is_kept() {
        let mut h = Mock { kind: RESOURCE_WOOD, free: true, load: (5, RESOURCE_WOOD), ..Default::default() };
        assert_eq!(gather_next_tree(&mut h, UNIT, TREE), 0);
        assert_eq!(h.load.0, 5);
        assert!(h.forests.is_empty());
        assert_eq!(h.gathered, Some(TREE));
    }
    #[test]
    fn a_full_tree_gives_way_to_one_on_the_line() {
        let mut h =
            Mock { kind: RESOURCE_WOOD, target: [10, 10], forest_size: 3, tree_forest: 4, ..Default::default() };
        assert_eq!(gather_next_tree(&mut h, UNIT, TREE), 9);
        assert_eq!(h.tiles, [[5, 5], [6, 6], [7, 7]]);
        h.tree_forest = 5;
        assert_eq!(gather_next_tree(&mut h, UNIT, TREE), 0);
    }
    #[test]
    fn the_last_friendly_drop_site_that_accepts_the_load_starts_the_line() {
        let mut h = Mock {
            kind: RESOURCE_WOOD,
            target: [8, 12],
            nearby: vec![3, 4, 5, 6],
            forest_size: 2,
            ..Default::default()
        };
        assert_eq!(gather_next_tree(&mut h, UNIT, TREE), 0);
        assert_eq!(h.queries, [([8., 12.], 7.5)]);
        assert_eq!(h.tried, [5, 4]);
        assert_eq!(h.tiles[0], [4, 0]);
    }
}
