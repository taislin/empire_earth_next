//! More of `EEScreens.cpp`'s C++ in Rust over one-statement shims (UI lane round 10): the aircraft hot keys'
//! target (the render viewport's centre on the map, else its tile's centre) and the hot keys' kept units.

use crate::screens::game_cpp::{Cpp, EeScreensShimLongOut as LongOut};

/// The aircraft hot keys' target: the point under the render viewport's centre, else its tile's centre.
pub(crate) fn hot_key_target<C: Cpp + ?Sized>(c: &mut C) -> [f32; 2] {
    c.hk_target_reset();
    if !c.hk_location_at() {
        let (mut x, mut y): (i32, i32) = (0, 0);
        c.hk_tile_at(LongOut::of(&mut x), LongOut::of(&mut y));
        return [x as f32 + 0.5, y as f32 + 0.5];
    }
    [c.hk_target_x(), c.hk_target_y()]
}

/// The snapshot's complex units kept for `HK_CENTER`.
pub(crate) fn hot_key_keep<C: Cpp + ?Sized>(c: &mut C, units: &[u64]) {
    c.hk_units_clear();
    for &unit in units {
        c.hk_units_push(unit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn target_on_the_map_or_its_tile() {
        let mut fake = Fake::default();
        fake.out("hk_tile_at", 3).out("hk_tile_at", 4);
        assert_eq!(hot_key_target(&mut fake), [3.5, 4.5]);
        let mut fake = Fake::default();
        fake.answer("hk_location_at", &[1]).answer("hk_target_x", &[7]).answer("hk_target_y", &[8]);
        assert_eq!(hot_key_target(&mut fake), [7.0, 8.0]);
        assert_eq!(fake.calls(), "hk_target_reset()\nhk_location_at()\nhk_target_x()\nhk_target_y()");
        let mut fake = Fake::default();
        hot_key_keep(&mut fake, &[5, 6]);
        assert_eq!(fake.calls(), "hk_units_clear()\nhk_units_push(5)\nhk_units_push(6)");
    }
}
