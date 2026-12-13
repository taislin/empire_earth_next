//! Live unit-list traversal for the computer player.
use crate::world::UnitView;

/// Advance like `PlayerView::units`: read the successor before processing
/// the current unit. Skip nonmatches under the same borrow and release
/// the World before the caller can invoke a host callback.
pub(super) fn next_matching<'t, R>(
    cursor: &mut Option<UnitView<'t>>,
    mut select: impl FnMut(&crate::World, UnitView<'t>) -> Option<R>,
) -> Option<R> {
    cursor.as_ref()?;
    crate::ai::ai_world(|world| {
        while let Some(unit) = cursor.take() {
            *cursor = unit.next_in(world);
            if let Some(found) = select(world, unit) {
                return Some(found);
            }
        }
        None
    })
}

#[test]
fn scan_prefetches_one_successor_and_reads_later_links_after_the_host() {
    let f = crate::world::view_tests::fixture();
    crate::ai::ai_world_read(|token| {
        let mut cursor = UnitView::of_id(token, f.tree_id);
        assert_eq!(next_matching(&mut cursor, |_, u| Some(u.handle())), Some(f.tree_addr as u64));
        crate::ai::ai_world_mut(|world| {
            let units = world.units_mut();
            units.get_mut(f.tree_id).unwrap().rts.mNext = None;
            units.get_mut(f.soldier_id).unwrap().rts.mNext = Some(f.cargo_id);
        });
        let cargo = UnitView::of_id(token, f.cargo_id).unwrap().handle();
        let mut visited = Vec::new();
        let found = next_matching(&mut cursor, |_, u| {
            visited.push(u.handle());
            (u.handle() == cargo).then_some(u.handle())
        });
        assert_eq!(found, Some(cargo));
        assert_eq!(visited, [f.soldier_addr as u64, cargo]);
        assert!(cursor.is_none());
    });
}
