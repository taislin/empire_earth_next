//! The cheat's new unit (RUST_PLAN R5b.4, the game messages lane, round 2): `EEMHackANewUnit::Execute`'s decision
//! over host reads and calls (`src/Empire Earth/Units/EEUnitHost.cpp`): which class (the sender's cheat class when
//! the message names none), which player (the world's for ambient and resource classes), and for a land building
//! whether its four corners are on the map. The creations (the unit at the ground point facing pi, its reload and
//! power; the building at its corner, built; the creation sounds) are host calls.

use crate::units::host::{ConstructionHost, HostRef};

/// `kNoUnitClass` as the message's `int32_t`
const NO_UNIT_CLASS: i32 = -1;
/// `kUnitCategoryAmbient`, `kUnitCategoryResource`
const CATEGORY_AMBIENT: u32 = 0;
const CATEGORY_RESOURCE: u32 = 1;

/// Validate every occupied corner against the same map, in engine order.
/// The class scale is truncated before division, including for odd sizes.
pub(super) fn building_origin(
    [x, y]: [f32; 2],
    scale: f32,
    mut has_tile: impl FnMut(i64, i64) -> bool,
) -> Option<[i64; 2]> {
    let half = (scale as i64 / 2) as f32;
    let (right, top) = (x + half, y + half);
    let (left, bottom) = (x - half, y - half);
    for (cx, cy) in [(right, top), (left, top), (right, bottom), (left, bottom)] {
        if !has_tile(cx as i64, cy as i64) {
            return None;
        }
    }
    Some([left as i64, bottom as i64])
}

/// `EEMHackANewUnit::Execute`: the class (`unit_type`, or the sender's cheat class for none; out of the table or
/// without a class: nothing) makes a unit for the player (`player_id`; player 0 for an ambient or resource class) at
/// the tile point (x, y): a land building with its footprint (the player's scale of the class over two, a whole
/// number) on the map at its lower left corner, any other unit at the point's ground. Returns the class the message
/// keeps (the sender's cheat class when it named none).
pub fn hack_new_unit(
    host: &mut impl ConstructionHost,
    sender: HostRef,
    unit_type: i32,
    x: f32,
    y: f32,
    player_id: i64,
) -> i32 {
    let unit_type = if unit_type == NO_UNIT_CLASS { host.player_hack_class(sender) } else { unit_type };
    let Some((category, land_building)) = host.unit_class_info(unit_type) else { return unit_type };
    let player_id = if category == CATEGORY_AMBIENT || category == CATEGORY_RESOURCE { 0 } else { player_id };
    if !land_building {
        host.hack_create_unit(unit_type, x, y, player_id);
        return unit_type;
    }
    if let Some([left, bottom]) = host.building_origin(player_id, unit_type, [x, y]) {
        host.hack_create_building(unit_type, left, bottom, player_id);
    }
    unit_type
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::host::tests::{Call, MockHost};
    use std::ffi::c_void;

    const P: HostRef = HostRef(0x500 as *mut c_void);

    fn host() -> MockHost {
        let mut h = MockHost { class_count: 100, hack_class: 6, scale: 3.0, map_size: 50, ..Default::default() };
        h.classes.insert(5, (4, false));
        h.classes.insert(6, (7, true));
        h.classes.insert(7, (CATEGORY_RESOURCE, false));
        h
    }

    #[test]
    fn a_unit_at_the_point_and_a_resource_for_the_world() {
        let mut h = host();
        assert_eq!(hack_new_unit(&mut h, P, 5, 10.5, 11.5, 2), 5);
        assert_eq!(h.calls, vec![Call::HackUnit(5, 10.5f32.to_bits(), 11.5f32.to_bits(), 2)]);
        h.calls.clear();
        hack_new_unit(&mut h, P, 7, 1.0, 1.0, 2);
        assert_eq!(h.calls, vec![Call::HackUnit(7, 1.0f32.to_bits(), 1.0f32.to_bits(), 0)]);
        // out of the table, no class: nothing
        h.calls.clear();
        assert_eq!(hack_new_unit(&mut h, P, 100, 1.0, 1.0, 2), 100);
        assert_eq!(hack_new_unit(&mut h, P, 8, 1.0, 1.0, 2), 8);
        assert!(h.calls.is_empty());
    }

    #[test]
    fn a_building_from_the_cheat_class_needs_its_corners_on_the_map() {
        let mut h = host();
        // the scale 3 gives a half of 1 (a whole number): the corners 9..11
        assert_eq!(hack_new_unit(&mut h, P, NO_UNIT_CLASS, 10.0, 10.0, 1), 6);
        assert_eq!(h.calls, vec![Call::HackBuilding(6, 9, 9, 1)]);
        h.calls.clear();
        hack_new_unit(&mut h, P, 6, 49.5, 10.0, 1);
        assert!(h.calls.is_empty());
    }
    #[test]
    fn footprint_probes_sparse_corners_in_order_and_stops_at_first_hole() {
        let mut seen = Vec::new();
        let origin = building_origin([4.2, 6.7], 5.9, |x, y| {
            seen.push([x, y]);
            (x, y) != (6, 4)
        });
        assert_eq!(origin, None);
        assert_eq!(seen, [[6, 8], [2, 8], [6, 4]]);
        assert_eq!(building_origin([4.2, 6.7], 5.9, |_, _| true), Some([2, 4]));
    }
}
