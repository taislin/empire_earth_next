//! Wall checks use the RTS map only after publication. Collect the full
//! EEGetUnitsOn(Tile) ids for capture even after finding a match.

use crate::world::{ClassView, MapView, UnitView};

pub(super) fn scan<'w, R>(
    world: &'w crate::World,
    published: u64,
    tiles: &[[i32; 2]],
    mut choose: impl FnMut(UnitView<'w>, ClassView<'w>) -> Option<R>,
) -> (Vec<u32>, Option<R>) {
    let mut units = Vec::new();
    let mut found = None;
    if let Some(map) = MapView::from_world_handle(world, published) {
        for &[x, y] in tiles {
            let Some(tile) = map.tile(x.into(), y.into()) else { continue };
            for u in tile.units_in(world).flatten() {
                units.push(u.id());
                if found.is_none() {
                    if let Some(class) = u.class_in(world) {
                        found = choose(u, class);
                    }
                }
            }
        }
    }
    (units, found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_published_grid_contributes_and_capture_keeps_all_entries_in_order() {
        let f = crate::world::view_tests::fixture();
        crate::world::game_hooks::with_world_mut(|world| {
            let tile = world.map_mut().unwrap().tile_mut(0, 0).unwrap();
            tile.add_unit_raw(f.soldier_addr as u64);
            let tiles = [[-1, 0], [0, 0], [1, 0], [0, 0]];
            for unavailable in [0, 1] {
                let (units, found) = scan(world, unavailable, &tiles, |u, _| Some(u.id()));
                assert!(units.is_empty() && found.is_none());
            }
            let mut visits = 0;
            let (units, found) = scan(world, f.map_addr as u64, &tiles, |u, _| {
                visits += 1;
                Some(u.id())
            });
            assert_eq!(found, Some(0x0100_0002));
            assert_eq!(visits, 1);
            assert_eq!(units, [0x0100_0002, 0x0100_0001].repeat(2));
        });
    }
}
