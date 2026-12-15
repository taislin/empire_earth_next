//! Live unit-list traversal for the computer player.
use crate::cp::Selection;
use crate::world::{PlayerView, RecordRead, UnitView};

/// Resolve the head together with the first scan. Once a callback can run,
/// resume with the prefetched successor, never from a re-read list head.
pub(super) enum Scan<'t> {
    Head(&'t RecordRead, u64),
    Next(Option<UnitView<'t>>),
    Tile(&'t RecordRead, &'t [u64]),
}

/// A borrowed walk can be paired with a second list for an uninterrupted
/// comparison. Only the cursor survives between callbacks.
pub(super) struct Walk<'w, 's, 't> {
    world: &'w crate::World,
    cursor: &'s mut Scan<'t>,
}

impl<'s, 't> Selection for &'s mut Scan<'t> {
    type Matched<'w> = Walk<'w, 's, 't>;

    fn select_in(self, world: &crate::World) -> Option<Self::Matched<'_>> {
        Some(Walk { world, cursor: self })
    }
}

impl<'t> Iterator for Walk<'_, '_, 't> {
    type Item = UnitView<'t>;

    fn next(&mut self) -> Option<Self::Item> {
        let unit = match *self.cursor {
            Scan::Head(token, handle) => UnitView::of_handle_in(token, self.world, handle),
            Scan::Next(next) => next,
            Scan::Tile(token, ref mut handles) => {
                while let Some((&handle, rest)) = handles.split_first() {
                    *handles = rest;
                    if let Some(unit) = UnitView::of_handle_in(token, self.world, handle) {
                        return Some(unit);
                    }
                }
                return None;
            }
        };
        *self.cursor = Scan::Next(unit.and_then(|unit| unit.next_in(self.world)));
        unit
    }
}

impl<'t> Scan<'t> {
    pub(super) fn new(token: &'t RecordRead, player: &PlayerView<'_>) -> Self {
        Self::Head(token, player.player().objects.mFirstUnit.raw() as u64)
    }

    /// Visit tile occupants in prepend order, skipping missing handles.
    pub(super) fn on_tile(token: &'t RecordRead, tile: crate::world::TileView<'t>) -> Self {
        Self::Tile(token, tile.as_tile().units())
    }

    /// Advance along player links: read the successor before processing
    /// the current unit. Skip nonmatches under the same borrow and release
    /// the World before the caller can invoke a host callback.
    pub(super) fn next_matching<R>(
        &mut self,
        mut select: impl FnMut(&crate::World, UnitView<'t>) -> Option<R>,
    ) -> Option<R> {
        if matches!(self, Self::Head(_, 0) | Self::Next(None)) {
            return None;
        }
        self.read(|world, mut units| units.find_map(|unit| select(world, unit))).flatten()
    }
}

#[test]
fn scan_prefetches_one_successor_and_reads_later_links_after_the_host() {
    // Exercise a private arena: this must follow links in the borrowed
    // World even if a different game is installed on the thread.
    let mut world = crate::World::new();
    let units = world.units_mut();
    let (tree, start) = units.insert(Box::new(crate::world::Unit::new(false)), false);
    let (soldier, second) = units.insert(Box::new(crate::world::Unit::new(true)), false);
    let (cargo, last) = units.insert(Box::new(crate::world::Unit::new(true)), false);
    units.get_mut(tree).unwrap().rts.mNext = Some(soldier);
    RecordRead::scope(|token| {
        let mut cursor = Scan::Head(token, start);
        assert_eq!((&mut cursor).select_in(&world).unwrap().next().unwrap().handle(), start);
        let units = world.units_mut();
        units.get_mut(tree).unwrap().rts.mNext = None;
        units.get_mut(soldier).unwrap().rts.mNext = Some(cargo);
        let visited: Vec<_> = (&mut cursor).select_in(&world).unwrap().map(|u| u.handle()).collect();
        assert_eq!(visited, [second, last]);
        assert!(matches!(cursor, Scan::Next(None)));
    });
}

#[test]
fn tile_scan_skips_stale_entries_without_entering_the_player_chain() {
    let f = crate::world::view_tests::fixture();
    let mut tile = crate::world::map::Tile::default();
    tile.add_unit_raw(f.tree_addr as u64);
    tile.add_unit_raw(0);
    tile.add_unit_raw(f.soldier_addr as u64);
    RecordRead::scope(|token| {
        let mut scan = Scan::on_tile(token, crate::world::TileView::from_tile(&tile));
        assert_eq!(scan.next_matching(|_, u| Some(u.handle())), Some(f.soldier_addr as u64));
        assert_eq!(scan.next_matching(|_, u| Some(u.handle())), Some(f.tree_addr as u64));
        assert!(scan.next_matching(|_, u| Some(u.handle())).is_none());
    });
}

#[test]
fn paired_scans_keep_separate_heads_and_stop_after_the_last_consumed_link() {
    let f = crate::world::view_tests::fixture();
    RecordRead::scope(|token| {
        let player = PlayerView::of(token, f.player_addr as u64).unwrap();
        let mut first = Scan::new(token, &player);
        let mut second = Scan::new(token, &player);
        let pair = (&mut first, &mut second).read(|_, (mut a, mut b)| {
            let _ = a.next();
            (a.next().map(|u| u.handle()), b.next().map(|u| u.handle()))
        });
        assert_eq!(pair, Some((Some(f.soldier_addr as u64), Some(f.tree_addr as u64))));
        assert_eq!(second.next_matching(|_, u| Some(u.handle())), Some(f.soldier_addr as u64));
    });
}
