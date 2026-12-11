//! The TOWN start's buildings, made at the game's safe point (upstream `mg_start_town`'s buildings are made with the
//! map; a granary made through `CreateUnitAtPoint` while the map is made sends a network message before the players
//! exist and crashes the session, so they are listed as the map is laid and made on the first ticks, as a scenario's
//! create would be). The Capitol and the citizens are made with the map (they work there).

use std::sync::Mutex;

/// A listed building: the player, its class (the class table's index) and the middle of its footprint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Building {
    pub player: u32,
    pub class: u32,
    pub x: f32,
    pub y: f32,
}

static PENDING: Mutex<Vec<Building>> = Mutex::new(Vec::new());

/// Lists a town building for the safe point.
pub fn enqueue(player: u32, class: u32, x: f32, y: f32) {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(Building { player, class, x, y });
}

/// The buildings still to make (a test reads it).
pub fn pending() -> usize {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).len()
}

/// Takes the listed buildings (the map's, once).
pub fn take() -> Vec<Building> {
    std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Makes every listed town building, built and paid for, at its footprint's middle. Returns how many were made.
#[cfg(not(test))]
pub fn place_pending() -> usize {
    use crate::units::cu_body::game::ee_units_cu_body;
    use crate::units::cu_body::EE_UNITS_CU_DO_SET_BUILT;

    // the first ticks run before the class table is installed (`body_of` read a null class and crashed): wait for
    // the game's clock
    let ready =
        crate::world::game_hooks::with_world(|w| w.map().is_some()) && crate::units::goal_obj::game_time() >= 2000;
    if !ready {
        return 0;
    }
    let pending = take();
    let mut made = 0;
    for b in pending {
        // the class by its table index to the class object's handle (`create_unit_at` takes the handle)
        let class = crate::units::goal_obj::with_world_read(|t| {
            crate::world::view::ClassView::by_index(t, b.class as usize).map(|c| c.handle())
        });
        let Some(class) = class else { continue };
        let mut m = ee_base::math::types::GeTransformation::IDENTITY.m;
        m[0][3] = b.x;
        m[1][3] = b.y;
        let unit = crate::units::uck_dispatch::game::create_unit_at(class, 0, Some(m), i64::from(b.player), 0) as u64;
        if unit == 0 {
            continue;
        }
        // (a building made this way is unbuilt: the editor's Create sets it built and paid, as the mapgen did)
        ee_units_cu_body(EE_UNITS_CU_DO_SET_BUILT, unit as usize as *mut core::ffi::c_void, 1, 1, 1);
        crate::units::rec::with_unit_mut(unit, |u| u.complex.mIsPaidFor = true);
        made += 1;
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_building_is_listed_once() {
        enqueue(2, 52, 10.5, 20.5);
        assert!(pending() > 0);
        let listed = take();
        assert!(listed.contains(&Building { player: 2, class: 52, x: 10.5, y: 20.5 }));
        assert_eq!(pending(), 0);
    }
}
