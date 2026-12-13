//! The status ticks' host in the game ([`StatusHost`] over the unit utilities' reads, the class bodies' C++ switch
//! `EEUnitClassMoveOp` and step.rs' decisions) and the entry points the `EEUnitClass` members call (cls_status.rs).
//! Absent from a test binary.

#![cfg(not(test))]

use crate::units::cls_host::{ClsGame, EeUnitsClsIo};
use crate::units::cls_status::{self as st, Clock, StatusHost};
use crate::units::step::{store_step_camouflage, store_step_power, EeUnitsCamoEvent, EeUnitsPowerIn, EeUnitsPowerOut};
use crate::units::uu::UuHost;
use crate::units::uu_host::Game;
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;

/// `gWorld.mInCinematic`
pub const EE_UNITS_CLS_ST_CINEMATIC_INTERVAL: i32 = 95;
/// `EEIsCloakedEnemyOf(unit a, the current player)`
pub const EE_UNITS_CLS_ST_CLOAKED_ENEMY: i32 = 96;
/// `gMiniMap->MoveUnit(a, its tile, -10000, -10000)` (off it)
pub const EE_UNITS_CLS_ST_MINI_MAP: i32 = 97;
/// unit `a`'s `SetCloakableChain(d != 0)`
pub const EE_UNITS_CLS_ST_CHAIN: i32 = 98;
/// class `b`'s `UpdateCloakDetection(unit a)`
pub const EE_UNITS_CLS_ST_CLOAK_DETECTION: i32 = 99;

/// Return unit `a`'s cloaking radius after applying modifier 3 to zero.
pub const EE_UNITS_CLS_ST_AREA_CLOAK: i32 = 102;
/// `gWorldTable.GetFloatValue(kWorldCamouflageTiming)` into `io.f`
pub const EE_UNITS_CLS_ST_CAMOUFLAGE_TIMING: i32 = 103;
/// `gMiniMap->MoveUnit(a, -10000, -10000, its tile)`
pub const EE_UNITS_CLS_ST_MINI_MAP_SHOW: i32 = 228;
/// unit `a`'s `SetCloakedChain(d != 0)`
pub const EE_UNITS_CLS_ST_CLOAKED_CHAIN: i32 = 229;
/// unit `a`'s `SetOpacityChain(io.f)`
pub const EE_UNITS_CLS_ST_OPACITY_CHAIN: i32 = 230;
/// unit `a`'s `HasEffect(8)`
pub const EE_UNITS_CLS_ST_HAS_AREA_CLOAK: i32 = 231;

impl ClsGame {
    fn st(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64, f: f32) -> (i64, EeUnitsClsIo) {
        let mut io = EeUnitsClsIo { f, ..Default::default() };
        let r = self.call(op, a, b, c, d, &mut io);
        (r, io)
    }
}

impl StatusHost for ClsGame {
    fn status(&mut self, obj: u64) -> st::StatusFields {
        crate::units::rec::with_unit(obj, |u| st::StatusFields::from(&u.complex)).unwrap_or_default()
    }
    fn edit_cx(&mut self, obj: u64, f: &mut dyn FnMut(&mut crate::world::unit_fields::EeUnitsComplexUnitFields)) {
        crate::units::rec::with_unit_mut(obj, |u| f(&mut u.complex));
    }
    fn unit_meta(&mut self, obj: u64) -> st::UnitMeta {
        crate::units::host_fwd::with_unit_and_class(obj, |w, u, cls| {
            let pl = u.rts.mPlayer.and_then(|id| w.player(id));
            let player = pl.map_or(0, crate::world::Player::as_handle);
            let player_id = pl.map_or(0, |p| p.raw_id() as i32);
            st::UnitMeta {
                id: u.rts.mUnitID,
                hit_points: u.unit.mHitPoints,
                unit_type: cls.map_or(0, |c| c.fields.mUnitType as u64),
                is_projectile: cls.is_some_and(|c| c.fields.mIsProjectile),
                player,
                player_id,
                concealed: u.complex.mIsCloakable && u.complex.mIsCloaked,
            }
        })
        .unwrap_or_default()
    }
    fn stats(&mut self, unit: u64) -> EeUnitsUnitClassUpgradeFields {
        crate::units::host_fwd::unit_stats_fields(unit)
    }
    fn land_building(&mut self, class: u64) -> bool {
        self.0.class(class).land_building != 0
    }
    fn class_fields(&mut self, class: u64) -> crate::units::unit_class_fields::EeUnitsUnitClassFields {
        crate::units::host_fwd::class_fields_opt(class).unwrap_or_default()
    }
    fn area_cloak_radius(&mut self, unit: u64) -> Option<i64> {
        // the area effects' cloaking radius (modifier 3) when one covers the unit
        if self.st(EE_UNITS_CLS_ST_HAS_AREA_CLOAK, unit, 0, 0, 0, 0.0).0 == 0 {
            return None;
        }
        Some(self.st(EE_UNITS_CLS_ST_AREA_CLOAK, unit, 0, 0, 0, 0.0).0)
    }
    fn camouflage_timing(&mut self) -> f32 {
        self.st(EE_UNITS_CLS_ST_CAMOUFLAGE_TIMING, 0, 0, 0, 0, 0.0).1.f
    }
    fn position(&mut self, obj: u64) -> [f32; 3] {
        self.0.position(obj)
    }
    fn units_near(&mut self, point: [f32; 3], radius: f32) -> Vec<u64> {
        crate::units::cls_building::BuildingHost::units_near(self, point, radius)
    }
    fn enemy(&mut self, player: u64, id: i32) -> bool {
        self.0.enemy(player, id)
    }
    fn max_velocity(&mut self, unit: u64) -> f32 {
        self.st(crate::units::cls_move_host::EE_UNITS_CLS_MV_MAX_VELOCITY, unit, 0, 0, 0, 0.0).1.p[0]
    }
    fn random(&mut self) -> f32 {
        crate::units::uc_view::physics_generate()
    }
    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        crate::units::uu_direct::with_game(|g| g.random_float(min, max))
    }
    fn camouflage_start(&mut self, unit: u64) -> st::CamouflageStart {
        crate::units::goal_obj::with_world_read(|t| {
            crate::units::host_fwd::with_unit_and_class(unit, |w, u, cls| {
                // The player can be staged during load. Preserve player_handle's fallback.
                let handle = w.player_handle(u.rts.mPlayer.expect("a unit's player"));
                let owner = crate::world::view::PlayerView::of(t, handle).expect("a unit's player");
                st::CamouflageStart {
                    id: u.rts.mUnitID,
                    unit_type: cls.map_or(0, |c| c.fields.mUnitType as u64),
                    timer: u.complex.mCamouflageTimer,
                    second: u.complex.mU32C,
                    no_vital: owner.player().saved.mNumVitalBuildings < 1,
                }
            })
            .expect("a live unit")
        })
    }
    fn clock(&mut self) -> Clock {
        // gPhysics' mTickTimeMs, GetTickTime(), mGameTime
        crate::units::goal_obj::with_world_read(|t| {
            let w = crate::world::WorldView::global(t).expect("the world");
            let tick_time: f32 = w.physics().map_or(0.0, |p| p.get().mTickTime);
            Clock { tick_ms: w.tick_ms(), tick_time, game_time: w.game_time() }
        })
    }
    fn in_cinematic(&mut self) -> bool {
        self.st(EE_UNITS_CLS_ST_CINEMATIC_INTERVAL, 0, 0, 0, 0, 0.0).0 != 0
    }
    fn power_interval(&mut self) -> i64 {
        // `EEGetRules().mCombat.mPowerRegenerationInterval` (the C++ rules mirror these)
        i64::from(crate::tech::civ::rules().combat.power_regeneration_interval)
    }
    fn cloaked_enemy(&mut self, unit: u64) -> bool {
        self.st(EE_UNITS_CLS_ST_CLOAKED_ENEMY, unit, 0, 0, 0, 0.0).0 != 0
    }
    fn mini_map_move(&mut self, unit: u64, show: bool) {
        self.st(if show { EE_UNITS_CLS_ST_MINI_MAP_SHOW } else { EE_UNITS_CLS_ST_MINI_MAP }, unit, 0, 0, 0, 0.0);
    }
    fn set_cloakable_chain(&mut self, unit: u64, on: bool) {
        self.st(EE_UNITS_CLS_ST_CHAIN, unit, 0, 0, i64::from(on), 0.0);
    }
    fn set_cloaked_chain(&mut self, unit: u64, on: bool) {
        self.st(EE_UNITS_CLS_ST_CLOAKED_CHAIN, unit, 0, 0, i64::from(on), 0.0);
    }
    fn set_opacity_chain(&mut self, unit: u64, opacity: f32) {
        self.st(EE_UNITS_CLS_ST_OPACITY_CHAIN, unit, 0, 0, 0, opacity);
    }
    fn cloak_detection(&mut self, class: u64, unit: u64) {
        self.st(EE_UNITS_CLS_ST_CLOAK_DETECTION, unit, class, 0, 0, 0.0);
    }
    fn noting(&mut self) -> bool {
        crate::units::notes::noting()
    }
    fn note(&mut self, kind: u32, id: u32, words: &[u32]) {
        crate::units::notes::step(kind, id, words);
    }
    fn step_camouflage(
        &mut self,
        id: u32,
        unit: u64,
        timer: u32,
        second: u32,
        no_vital: bool,
        tick_ms: i64,
    ) -> Vec<EeUnitsCamoEvent> {
        store_step_camouflage(id, unit, timer, second, no_vital, tick_ms)
    }
    fn step_power(
        &mut self,
        id: u32,
        unit: u64,
        power: i64,
        timer: i64,
        built: bool,
        land: bool,
        inp: &EeUnitsPowerIn,
    ) -> EeUnitsPowerOut {
        store_step_power(id, unit, power, timer, built, land, inp)
    }
}

fn game() -> ClsGame {
    ClsGame(Game)
}

/// `EEUnitClass::UpdateCamouflageTimer(unit)`.
pub fn ee_units_st_camouflage(class: u64, unit: u64) {
    st::update_camouflage_timer(&mut game(), class, unit);
}

/// `EEUnitClass::RegeneratePower(unit)`.
pub fn ee_units_st_power(class: u64, unit: u64) {
    st::regenerate_power(&mut game(), class, unit);
}

/// `EEUnitClass::UpdateCloakDetection(unit)`.
pub fn ee_units_st_cloak_detection(class: u64, unit: u64) {
    st::update_cloak_detection(&mut game(), class, unit);
}

/// `EEUnitClass::UnitDamaged(unit, attacker, damage)`.
pub fn ee_units_st_unit_damaged(class: u64, unit: u64) {
    st::unit_damaged(&mut game(), class, unit);
}
