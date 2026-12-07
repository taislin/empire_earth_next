//! The game's world under the contagion manager and its helpers (contagion_store.rs): the host's
//! `ee_contagion_world` (`EEContagionManager.cpp`'s) and the world views. The game holds its manager and calls its
//! methods with [`CppWorld`].
#![cfg(not(test))]
#![allow(clippy::unnecessary_cast)]

use crate::tech::contagion_save::ContagionNumber;
use crate::tech::contagion_store::*;

/// The game's world: the C++'s `ee_contagion_world`, the world views.
pub struct CppWorld;

fn call(op: u32, a: u64, b: u64, c: u64, x: f32, io: EeContagionWorldIo<'_>) -> i64 {
    (crate::host::game().ee_contagion_world)(op, a, b, c, x, io)
}

/// Reads [`ContagionUnit`] fields for typed [`crate::ids::UnitId`] from `world`'s `Units` arena.
pub fn unit_id_in(world: &crate::World, id: crate::ids::UnitId) -> ContagionUnit {
    match world.units().get(id) {
        Some(u) => ContagionUnit {
            alive: u.unit.mHitPoints > 0,
            complex: world.units().handle_of_opt(u.unit.mComplexUnit),
            id: u.rts.mUnitID,
            player: crate::units::rec::player_handle_in(world, u.rts.mPlayer),
        },
        None => ContagionUnit::default(),
    }
}

/// Reads [`ContagionUnit`] fields for `unit` from `world`'s `Units` arena.
pub fn unit_in(world: &crate::World, unit: u64) -> ContagionUnit {
    match crate::scenario::world_views::unit_id_in(world, unit) {
        Some(id) => unit_id_in(world, id),
        None => ContagionUnit::default(),
    }
}

impl ContagionWorld for CppWorld {
    fn unit(&mut self, unit: u64) -> ContagionUnit {
        if unit == 0 {
            return ContagionUnit::default();
        }
        crate::scenario::world_views::read_world(|w| unit_in(w, unit))
    }
    fn enemies(&mut self, player: u64, other_player: u64) -> bool {
        if player == 0 || other_player == 0 {
            return false;
        }
        crate::scenario::world_views::read_world(|w| {
            let (Some(pid), Some(oid)) =
                (w.player_id_of_addr(player as usize), w.player_id_of_addr(other_player as usize))
            else {
                return false;
            };
            let (Some(p), Some(o)) = (w.player(pid), w.player(oid)) else {
                return false;
            };
            p.saved.mEnemies.get(o.rts.mPlayerID as usize).copied().unwrap_or(0) != 0
        })
    }
    fn reference(&mut self, unit: u64, on: bool) {
        call(EE_CONTAGION_WORLD_REFERENCE, unit, on as u64, 0, 0.0, EeContagionWorldIo::None);
    }
    fn mark(&mut self, unit: u64, calamity: u64, on: bool) {
        call(EE_CONTAGION_WORLD_MARK, unit, calamity, on as u64, 0.0, EeContagionWorldIo::None);
    }
    fn infect(&mut self, functor: u64, unit: u64, calamity: u64) {
        call(EE_CONTAGION_WORLD_INFECT, functor, unit, calamity, 0.0, EeContagionWorldIo::None);
    }
    fn cure(&mut self, functor: u64, unit: u64, calamity: u64) {
        call(EE_CONTAGION_WORLD_CURE, functor, unit, calamity, 0.0, EeContagionWorldIo::None);
    }
    fn apply(&mut self, functor: u64, unit: u64, calamity: u64, elapsed: f32) {
        call(EE_CONTAGION_WORLD_APPLY, functor, unit, calamity, elapsed, EeContagionWorldIo::None);
    }
    fn functor_update(&mut self, functor: u64, calamity: u64, elapsed: f32) {
        call(EE_CONTAGION_WORLD_FUNCTOR_UPDATE, functor, 0, calamity, elapsed, EeContagionWorldIo::None);
    }
    fn near(&mut self, unit: u64, radius: f32, out: &mut Vec<u64>) {
        call(EE_CONTAGION_WORLD_NEAR, unit, 0, 0, radius, EeContagionWorldIo::Near(out));
    }
    fn can_infect(&mut self, functor: u64, unit: u64) -> bool {
        call(EE_CONTAGION_WORLD_CAN_INFECT, functor, unit, 0, 0.0, EeContagionWorldIo::None) != 0
    }
    fn immune(&mut self, unit: u64) -> bool {
        call(EE_CONTAGION_WORLD_IMMUNE, unit, 0, 0, 0.0, EeContagionWorldIo::None) != 0
    }
    fn random(&mut self) -> f32 {
        f32::from_bits(call(EE_CONTAGION_WORLD_RANDOM, 0, 0, 0, 0.0, EeContagionWorldIo::None) as u32)
    }
    fn distance_squared(&mut self, unit: u64, other: u64) -> f32 {
        f32::from_bits(call(EE_CONTAGION_WORLD_DISTANCE, unit, other, 0, 0.0, EeContagionWorldIo::None) as u32)
    }
    fn unit_by_id(&mut self, id: u32) -> u64 {
        call(EE_CONTAGION_WORLD_UNIT, id as u64, 0, 0, 0.0, EeContagionWorldIo::None) as u64
    }
    fn calamity_checksum(&mut self, calamity: u64) -> i32 {
        call(EE_CONTAGION_WORLD_CALAMITY_CHECKSUM, calamity, 0, 0, 0.0, EeContagionWorldIo::None) as i32
    }
    fn calamity_index(&mut self, calamity: u64) -> Option<u32> {
        let index = call(EE_CONTAGION_WORLD_CALAMITY_INDEX, calamity, 0, 0, 0.0, EeContagionWorldIo::None);
        (index >= 0).then_some(index as u32)
    }
    fn calamity_functor(&mut self, calamity: u64) -> u64 {
        call(EE_CONTAGION_WORLD_CALAMITY_FUNCTOR, calamity, 0, 0, 0.0, EeContagionWorldIo::None) as u64
    }
    fn calamity_dump(&mut self, calamity: u64, file: u64) {
        call(EE_CONTAGION_WORLD_CALAMITY_DUMP, calamity, file, 0, 0.0, EeContagionWorldIo::None);
    }
    fn text(&mut self, file: u64, text: &str) {
        call(EE_CONTAGION_WORLD_TEXT, 0, file, 0, 0.0, EeContagionWorldIo::Text(text));
    }
    fn number(&mut self, file: u64, number: ContagionNumber<'_>) -> i32 {
        call(EE_CONTAGION_WORLD_FILE, 0, file, 0, 0.0, EeContagionWorldIo::Number(number)) as i32
    }
    fn capture(&mut self, kind: i32, a: i32, b: i32, x: f32, y: f32) {
        call(
            EE_CONTAGION_WORLD_CAPTURE,
            kind as u32 as u64,
            a as u32 as u64,
            b as u32 as u64,
            x,
            EeContagionWorldIo::Capture(y),
        );
    }
}
