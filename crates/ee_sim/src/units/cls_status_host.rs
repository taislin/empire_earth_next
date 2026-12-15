//! Status effects and camouflage for live units.

#![cfg(not(test))]

use crate::units::cls_host::ClsGame;
use crate::units::cls_status::{self as st, Clock, StatusHost};
use crate::units::step::{self, UnitStep};
use crate::units::uu::UuHost;
use crate::units::uu_host::Game;
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;

impl crate::units::cu_records::RecordQuery for crate::tech::area_records::ModifierPass {
    type Value = Option<(Self, Option<crate::tech::area_records::ModifierGraphic>)>;
    fn resolve(mut self, world: &crate::World, unit: u64) -> Self::Value {
        let unit = crate::units::rec::unit_in(world, unit)?;
        if !self.has_cloak(world, unit) {
            return None;
        }
        let graphic = self.advance(world, unit);
        Some((self, graphic))
    }
}

impl StatusHost for ClsGame {
    fn status(&mut self, obj: u64) -> st::StatusFields {
        crate::units::rec::with_unit(obj, |u| st::StatusFields::from(&u.complex)).unwrap_or_default()
    }
    fn edit_cx(&mut self, obj: u64, f: &mut dyn FnMut(&mut crate::world::unit_fields::EeUnitsComplexUnitFields)) {
        if obj == 0 {
            return;
        }
        crate::units::step::UnitStep::live(obj, |step| {
            if let Some(unit) = step.key.and_then(|id| step.world.units_mut().get_mut(id)) {
                f(&mut unit.complex);
            }
        });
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
    fn class_fields(&mut self, class: u64) -> crate::units::unit_class_fields::EeUnitsUnitClassFields {
        crate::units::host_fwd::class_fields_opt(class).unwrap_or_default()
    }
    fn area_cloak_radius(&mut self, unit: u64) -> Option<i64> {
        use crate::units::cu_records::RecordQuery;
        let mut pass = crate::tech::area_records::ModifierPass::cloak();
        loop {
            let (progress, graphic) = pass.live(unit)?;
            let Some(graphic) = graphic else { return Some(progress.value.into()) };
            graphic.show();
            pass = progress;
        }
    }
    fn camouflage_timing(&mut self) -> f32 {
        crate::units::host_fwd::world_float(ee_data::world_constants::EEWorldConstant::kWorldCamouflageTiming as u32)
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
    fn camouflage_start(&mut self, unit: u64) -> st::CamouflageStart {
        UnitStep::live(unit, |frame| {
            let UnitStep { world, handle, key, id, capture } = frame;
            let unit = key.and_then(|k| world.units().get(k)).expect("a live unit");
            // A player can be staged during load. Resolve through the staged handle.
            let owner = world.player_handle(unit.rts.mPlayer.expect("a unit's player"));
            let no_vital = crate::world::RecordRead::scope(|t| {
                crate::world::view::PlayerView::of(t, owner).expect("a unit's player").player().saved.mNumVitalBuildings
                    < 1
            });
            let unit_type =
                unit.unit.mUnitClass.and_then(|id| world.class(id)).map_or(0, |c| u64::from(c.fields.mUnitType));
            let timer = unit.complex.mCamouflageTimer;
            let second = unit.complex.mU32C;
            let tick_ms = clock_in(crate::world::WorldView::from_world(world).expect("the world")).tick_ms;
            let events = world.with_unit_store_ctx(|s, d| {
                step::step_camouflage(s, &mut d.unit_notes().reads, id, handle, timer, second, no_vital, tick_ms)
            });
            st::CamouflageStart {
                capture: capture.then(|| world.shared.recording.clone()),
                id,
                unit_type,
                timer,
                second,
                no_vital,
                tick_ms,
                events,
            }
        })
    }
    fn fade_state(&mut self, unit: u64, capitol: bool) -> (st::StatusFields, bool, Clock) {
        crate::units::player_units::UnitQuery::Unit(unit)
            .read(|world, handle| {
                let unit = world.units().get_by_handle(handle)?;
                let status = st::StatusFields::from(&unit.complex);
                let power =
                    world.upgrade(crate::ids::StatsHandle::opt_u64(unit.unit.mStats)).map_or(0, |s| s.fields.mPower);
                let clock = clock_in(crate::world::WorldView::from_world(world).expect("the world"));
                let visible = capitol && power > 0 && !crate::units::uu_reads::cloaked_from_viewer(world, unit);
                Some((status, visible, clock))
            })
            .flatten()
            .unwrap_or_default()
    }
    fn cloaked_enemy(&mut self, unit: u64) -> bool {
        crate::units::uu_reads::cloaked_enemy(unit)
    }
    fn mini_map_move(&mut self, unit: u64, show: bool) {
        use crate::app::minimap::live::{move_unit, Movement};
        move_unit(unit, if show { Movement::Show } else { Movement::Hide });
    }
    fn set_cloakable_chain(&mut self, unit: u64, on: bool) {
        crate::units::player_rest::game::CloakChange::Cloakable(on).apply(unit);
    }
    fn set_cloaked_chain(&mut self, unit: u64, on: bool) {
        crate::units::player_rest::game::CloakChange::Cloaked(on).apply(unit);
    }
    fn set_opacity_chain(&mut self, unit: u64, opacity: f32) {
        crate::units::player_rest::game::CloakChange::Opacity(opacity).apply(unit);
    }
    fn cloak_detection(&mut self, class: u64, unit: u64) {
        ee_units_st_cloak_detection(class, unit);
    }
}

fn clock_in(world: crate::world::WorldView<'_>) -> Clock {
    let Some(p) = world.physics() else {
        return Clock { cinematic: world.in_cinematic(), ..Default::default() };
    };
    Clock {
        tick_ms: i64::from(p.mTickTimeMs),
        tick_time: p.mTickTime,
        game_time: i64::from(p.mGameTime),
        cinematic: world.in_cinematic(),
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
    let interval = i64::from(crate::tech::civ::rules().combat.power_regeneration_interval);
    UnitStep::live(unit, |frame| {
        let clock = clock_in(crate::world::WorldView::from_world(frame.world).expect("the world"));
        frame.power(class, clock, interval);
    });
}

/// `EEUnitClass::UpdateCloakDetection(unit)`.
pub fn ee_units_st_cloak_detection(class: u64, unit: u64) {
    st::update_cloak_detection(&mut game(), class, unit);
}

/// `EEUnitClass::UnitDamaged(unit, attacker, damage)`.
impl st::DamageRoll {
    pub fn apply(self) {
        self.apply_to(&mut game());
    }
}
