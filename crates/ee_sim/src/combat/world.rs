//! Reachability, retaliation and shot timing over typed combat queries and actions.
//! World borrows finish before callbacks that may change the current target or class.

use crate::astar::pm_entry::EePathWindow;
use crate::combat::ceil;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttackPath {
    pub from: (i32, i32),
    pub to: (i32, i32),
    pub window: EePathWindow,
    pub limit: i32,
}

use crate::combat::damage::{apply_hit, HitClass};
use crate::combat::reads::{EeCombatQueryHost, QueryHost, Stored, EE_COMBAT_CLASS_PROJECTILE};
use crate::combat::walks::EeCombatHandle;
use ee_base::math::types::Ge3DPoint;
use ee_base::math::um::lrintf;

/// Reload timings are sampled at the instant of each draw. A high shot uses
/// the timer just installed by an ordinary shot, including its random factor.
#[derive(Clone, Copy, Debug)]
pub enum ReloadSource {
    Expired,
    HighShot,
    Goal(i32),
}

impl ReloadSource {
    pub(crate) fn duration(self, timer: i32, base: impl FnOnce() -> i32) -> Option<i32> {
        match self {
            Self::Expired => (timer == 0).then(base),
            Self::HighShot => Some(lrintf(timer as f32 * 1.5)),
            Self::Goal(time) => Some(time),
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct ShotClass {
    pub projectile: bool,
    pub ammunition: bool,
    pub muzzle_flash: bool,
    pub shot_effect: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstruction {
    Unit(u64),
    Terrain([i32; 2]),
}

// the original's constants (ee/EEUnitClassIDs.h, ee/EEUnitAction.h, ee/EEUnitGoal.h)
const W_TYPE_ROMAN_LEGIONNAIRE: u32 = 0x2dc;
const W_TYPE_SP15_CAPITAL_SHIP: u32 = 0x2da;
const W_TYPE_CAPITAL_SHIP_YAMATO: u32 = 0x33c;
const W_TYPE_CP_MISSILE_BASE: u32 = 0x2ed;
const W_CATEGORY_LAND_CITIZEN: u32 = 6;
const W_CATEGORY_NAVAL_CITIZEN: u32 = 0x16;
const W_MOVEMENT_LAND_OR_SEA: u32 = 6;
const W_GOAL_ATTACK_UNIT: u32 = 2;

const W_OFF_MAP: i32 = -10000;
const W_IGNORE_TIME: u32 = 30000;
const W_PATH_LIMIT: i32 = 0x23;

/// The world of the bodies here: the reads plus the operations (`EeCombatWorldHost` over the C++, a mock in the tests).
pub trait WorldHost: QueryHost {
    fn shot_class(&mut self) -> ShotClass {
        #[cfg(not(test))]
        {
            crate::combat::cg_view::shot_class(self.world_owner(), self.combat_class())
        }
        #[cfg(test)]
        {
            panic!("unexpected shot_class")
        }
    }
    fn other_continent(&mut self, unit: u64, target: u64) -> bool {
        #[cfg(not(test))]
        {
            crate::units::cu_world::is_on_other_continent_than(
                &mut crate::units::cu_body::game::Game::default(),
                unit,
                target,
            )
        }
        #[cfg(test)]
        {
            let _ = (unit, target);
            false
        }
    }
    fn can_attack_class(&mut self, unit: u64, target: u64) -> bool {
        #[cfg(not(test))]
        {
            let class = crate::combat::world_views::inspect_or_global(self.world_owner(), |w| {
                crate::world::UnitView::from_world_handle(w, target)?.class_in(w).map(|c| c.handle())
            })
            .unwrap_or(0);
            crate::units::ag_host::can_attack_class(unit, class)
        }
        #[cfg(test)]
        {
            let _ = (unit, target);
            panic!("unexpected can_attack_class")
        }
    }
    fn launch_stored(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::units::ucs_shots::launch_stored(
                &mut crate::units::uc_body::game::Game::default(),
                self.combat_class(),
                unit,
            );
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected launch_stored")
        }
    }
    fn reload(&mut self, unit: u64, source: ReloadSource) {
        #[cfg(not(test))]
        crate::units::cu_world::refresh_reload_timer(unit, source);
        #[cfg(test)]
        panic!("unexpected reload of {unit} from {source:?}");
    }
    fn drop_location(&mut self, unit: u64) -> (u64, [f32; 3]) {
        #[cfg(not(test))]
        {
            let mut point = [0.; 3];
            let target = crate::combat::cg_query::find_drop_location_for(self.world_owner(), unit, 0, &mut point);
            (target, point)
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected drop_location")
        }
    }
    fn obstruction(&mut self, unit: u64, target: u64) -> Option<Obstruction> {
        #[cfg(not(test))]
        {
            crate::combat::cg_world::obstruction(self.world_owner(), unit, target)
        }
        #[cfg(test)]
        {
            let _ = (unit, target);
            panic!("unexpected obstruction")
        }
    }
    fn unit_sparks(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::unit_sparks(self.world_owner(), unit);
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected unit_sparks")
        }
    }
    fn terrain_sparks(&mut self, tile: [i32; 2]) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::terrain_sparks(self.world_owner(), tile);
        }
        #[cfg(test)]
        {
            let _ = (tile,);
            panic!("unexpected terrain_sparks")
        }
    }
    fn launch(&mut self, unit: u64, target: u64, point: [f32; 3], turret: bool) {
        #[cfg(not(test))]
        {
            let game = &mut crate::units::uc_body::game::Game::default();
            if turret {
                crate::units::uc_create::launch_from_turret(game, self.combat_class(), unit, target, point);
            } else {
                crate::units::uc_create::launch_shot(game, self.combat_class(), unit, target, point, 0);
            }
        }
        #[cfg(test)]
        {
            let _ = (unit, target, point, turret);
            panic!("unexpected launch")
        }
    }
    fn idle(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            const ACTION_IDLE: i64 = 5000;
            crate::units::cu_body::start_action(&mut crate::units::cu_body::game::Game::default(), unit, ACTION_IDLE);
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected idle")
        }
    }
    fn special_effect(&mut self, unit: u64, target: u64) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::special_effect(self.world_owner(), self.combat_class(), unit, target);
        }
        #[cfg(test)]
        {
            let _ = (unit, target);
            panic!("unexpected special_effect")
        }
    }
    fn flash(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::flash(self.world_owner(), self.combat_class(), unit);
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected flash")
        }
    }
    fn shot_effect(&mut self, unit: u64, target: u64, point: [f32; 3]) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::shot_effect(self.world_owner(), self.combat_class(), unit, target, point);
        }
        #[cfg(test)]
        {
            let _ = (unit, target, point);
            panic!("unexpected shot_effect")
        }
    }
    fn set_ammunition(&mut self, unit: u64, count: u32) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::write_unit_for(self.world_owner(), unit, |u| u.complex.mAmmunition = count);
        }
        #[cfg(test)]
        {
            let _ = (unit, count);
            panic!("unexpected set_ammunition")
        }
    }
    fn end_flight(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::write_unit_for(self.world_owner(), unit, |u| u.complex.mFlightTime = 0);
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected end_flight")
        }
    }
    fn end_special_attack(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::write_unit_for(self.world_owner(), unit, |u| {
                u.complex.mIsSpecialAttack = false
            });
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected end_special_attack")
        }
    }
    fn path_start(&mut self, unit: u64) -> Ge3DPoint {
        #[cfg(not(test))]
        {
            crate::combat::cg_world::path_start(self.world_owner(), unit)
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected path_start")
        }
    }
    fn has_tile(&mut self, at: [i32; 2]) -> bool {
        #[cfg(not(test))]
        {
            crate::combat::world_views::inspect_or_global(self.world_owner(), |w| {
                w.map().is_some_and(|map| map.tile(i64::from(at[0]), i64::from(at[1])).is_some())
            })
        }
        #[cfg(test)]
        {
            let _ = (at,);
            panic!("unexpected has_tile")
        }
    }
    fn wall_spot(&mut self, unit: u64, target: u64, point: &mut Ge3DPoint) -> bool {
        #[cfg(not(test))]
        {
            crate::combat::cg_world::wall_spot(self.world_owner(), unit, target, point)
        }
        #[cfg(test)]
        {
            let _ = (unit, target, point);
            panic!("unexpected wall_spot")
        }
    }
    fn retarget_nearby(&mut self, unit: u64, target: u64) {
        #[cfg(not(test))]
        {
            crate::units::uu_body::find_new_target_near_old(&mut crate::units::uu_body::game::host(), unit, target);
        }
        #[cfg(test)]
        {
            let _ = (unit, target);
            panic!("unexpected retarget_nearby")
        }
    }
    fn firing_ring(&mut self, unit: u64, target: u64, range: i32, point: &mut Ge3DPoint) -> bool {
        #[cfg(not(test))]
        {
            let origin = self.location(unit);
            crate::combat::cg_world::firing_ring(
                self.world_owner(),
                [origin.x(), origin.y(), origin.z()],
                unit,
                target,
                range,
                point,
            )
        }
        #[cfg(test)]
        {
            let _ = (unit, target, range, point);
            panic!("unexpected firing_ring")
        }
    }
    /// None selects the current published player, including staged slots.
    /// Visibility storage remains attached to installed players only.
    fn tracked_viewer(&mut self, requested: Option<u64>) -> Option<u64> {
        #[cfg(not(test))]
        {
            crate::combat::world_views::inspect_or_global(self.world_owner(), |w| {
                w.map()?;
                let viewer = match requested {
                    Some(player) => player,
                    None => crate::world::WorldView::from_world(w)?.current_player()?.handle(),
                };
                w.player(w.player_id_of_addr(viewer as usize)?)?.rts.mSaveVisMap.then_some(viewer)
            })
        }
        #[cfg(test)]
        panic!("unexpected viewer query {requested:?}")
    }
    fn footprint(&mut self, unit: u64) -> Vec<[i32; 2]> {
        #[cfg(not(test))]
        {
            let mut tiles = Vec::new();
            crate::units::uu_ffi::footprint_tiles(unit, &mut tiles);
            tiles
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected footprint")
        }
    }
    fn sees_tile(&mut self, player: u64, at: [i32; 2], explored: bool) -> bool {
        #[cfg(not(test))]
        {
            crate::combat::cg_world::sees_tile(self.world_owner(), player, at, explored)
        }
        #[cfg(test)]
        {
            let _ = (player, at, explored);
            panic!("unexpected sees_tile")
        }
    }
    fn goal_location(&mut self, unit: u64) -> Ge3DPoint {
        #[cfg(not(test))]
        {
            crate::combat::cg_context::goal_location(self.world_owner(), unit)
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected goal_location")
        }
    }
    fn model_offset(&mut self, target: u64) -> Option<[f32; 3]> {
        #[cfg(not(test))]
        {
            let model = crate::combat::world_views::inspect_or_global(self.world_owner(), |w| {
                crate::units::host_fwd::UnitModel::linked(w, w.units().get_by_handle(target))
            });
            let part = model.assets.graphics.part(model.handle, 0, crate::geom::graphic::Tags::Count);
            part.main.map(|_| part.default_point)
        }
        #[cfg(test)]
        {
            let _ = (target,);
            panic!("unexpected model_offset")
        }
    }
    fn tile_height(&mut self, unit: u64) -> Option<f32> {
        #[cfg(not(test))]
        {
            crate::combat::world_views::inspect_or_global(self.world_owner(), |w| {
                Some(crate::world::view::UnitView::from_world_handle(w, unit)?.tile_in(w)?.height())
            })
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected tile_height")
        }
    }
    fn hit_position(&mut self, unit: u64) -> Ge3DPoint {
        #[cfg(not(test))]
        {
            crate::combat::cg_world::hit_position(self.world_owner(), unit)
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected hit_position")
        }
    }

    fn last_attacker(&mut self, unit: u64) -> u64 {
        #[cfg(not(test))]
        {
            crate::combat::world_views::last_attacker(self.world_owner(), unit)
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected last_attacker")
        }
    }
    fn retaliate(&mut self, unit: u64, target: u64, location: bool) -> u64 {
        #[cfg(not(test))]
        {
            crate::combat::cg_context::retaliate(self.world_owner(), unit, target, location)
        }
        #[cfg(test)]
        {
            let _ = (unit, target, location);
            panic!("unexpected retaliate")
        }
    }
    fn nearby_allies(&mut self, unit: u64) -> Vec<u64> {
        #[cfg(not(test))]
        {
            let m = self.location(unit);
            crate::combat::cg_world::nearby_allies(self.world_owner(), [m.x(), m.y(), m.z()], 5.)
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected nearby_allies")
        }
    }
    fn helper_ignores(&mut self, unit: u64, target: u64) -> bool {
        #[cfg(not(test))]
        {
            crate::units::cu_small::is_target_ignored(
                &mut crate::units::cu_body::game::Game::default(),
                unit,
                target,
                true,
            )
        }
        #[cfg(test)]
        {
            let _ = (unit, target);
            panic!("unexpected helper_ignores")
        }
    }
    fn helper_can_reach(&mut self, unit: u64, target: u64, tile: &mut [i32; 2]) -> bool {
        #[cfg(not(test))]
        {
            let [x, y] = tile;
            crate::combat::cg_query::is_attack_reachable_for(self.world_owner(), unit, target, (x, y))
        }
        #[cfg(test)]
        {
            let _ = (unit, target, tile);
            panic!("unexpected helper_can_reach")
        }
    }
    fn assist(&mut self, helper: u64, goal: u64) {
        #[cfg(not(test))]
        {
            crate::combat::cg_context::assist(self.world_owner(), helper, goal)
        }
        #[cfg(test)]
        {
            let _ = (helper, goal);
            panic!("unexpected assist")
        }
    }
    fn ignore_attacker(&mut self, unit: u64, target: u64) {
        #[cfg(not(test))]
        {
            crate::units::cu_small::ignore_target(&mut crate::units::cu_body::game::Game::default(), unit, target);
        }
        #[cfg(test)]
        {
            let _ = (unit, target);
            panic!("unexpected ignore_attacker")
        }
    }
    fn release_attacker(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::release_attacker(self.world_owner(), unit)
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected release_attacker")
        }
    }

    fn damage_inputs(
        &mut self,
        unit: u64,
        target: u64,
        factors: Option<(i32, i32)>,
        i: &mut crate::combat::EeCombatDamageIn,
    ) {
        #[cfg(not(test))]
        {
            crate::combat::cg_context::damage_inputs(self.world_owner(), unit, target, factors, i)
        }
        #[cfg(test)]
        {
            let _ = (unit, target, factors, i);
            panic!("unexpected damage_inputs")
        }
    }
    fn elevation_factor(&mut self, unit: u64, target: u64) -> f32 {
        #[cfg(not(test))]
        {
            crate::units::uc_rest::elevation_factor(
                &mut crate::units::uc_body::game::Game::default(),
                self.combat_class(),
                unit,
                target,
            )
        }
        #[cfg(test)]
        {
            let _ = (unit, target);
            panic!("unexpected elevation_factor")
        }
    }
    fn hit_class(&mut self, unit: u64) -> HitClass {
        #[cfg(not(test))]
        {
            crate::combat::damage::hit_class(self.world_owner(), self.combat_class(), unit)
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected hit_class")
        }
    }
    fn volcano_effect(&mut self, victim: u64) -> bool {
        #[cfg(not(test))]
        {
            let Some((provider, effect)) = crate::units::cu_world::immunity_effect(victim) else { return false };
            if effect != 0 {
                crate::units::host_fwd::create_unit_effect(provider, victim, effect as u64, false);
            }
            true
        }
        #[cfg(test)]
        {
            let _ = (victim,);
            panic!("unexpected volcano_effect")
        }
    }
    fn take_hit(&mut self, victim: u64, source: u64, amount: i32) {
        #[cfg(not(test))]
        {
            crate::combat::cg_view::take_hit(self.world_owner(), victim, source, amount)
        }
        #[cfg(test)]
        {
            let _ = (victim, source, amount);
            panic!("unexpected take_hit")
        }
    }
    fn notify_damage(&mut self, victim: u64, source: u64, amount: i32) {
        #[cfg(not(test))]
        {
            let _ = (source, amount);
            crate::combat::cg_context::notify_damage(self.world_owner(), victim)
        }
        #[cfg(test)]
        {
            let _ = (victim, source, amount);
            panic!("unexpected notify_damage")
        }
    }
    fn set_food(&mut self, victim: u64, amount: i32) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::write_unit_for(self.world_owner(), victim, |u| u.unit.mResourceAmount = amount);
        }
        #[cfg(test)]
        {
            let _ = (victim, amount);
            panic!("unexpected set_food")
        }
    }
    fn gain_experience(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::write_unit_for(self.world_owner(), unit, |u| {
                u.complex.mExperience = u.complex.mExperience.wrapping_add(1)
            });
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected gain_experience")
        }
    }
    fn occupant_complex(&mut self, unit: u64) -> u64 {
        #[cfg(not(test))]
        {
            crate::combat::world_views::inspect_or_global(self.world_owner(), |w| {
                crate::world::view::UnitView::from_world_handle(w, unit).map_or(0, |u| u.complex_unit_handle_in(w))
            })
        }
        #[cfg(test)]
        {
            let _ = (unit,);
            panic!("unexpected occupant_complex")
        }
    }
    fn capture_hit(&mut self, unit: u64, target: u64) {
        #[cfg(not(test))]
        {
            crate::combat::world_views::capture_hit(self.world_owner(), unit, target)
        }
        #[cfg(test)]
        {
            let _ = (unit, target);
            panic!("unexpected capture_hit")
        }
    }

    fn combat_class(&self) -> u64 {
        0
    }

    #[cfg(not(test))]
    fn direct_reach(&mut self, unit: u64, target: u64) -> bool;
    #[cfg(test)]
    fn direct_reach(&mut self, _unit: u64, _target: u64) -> bool {
        panic!("unexpected direct_reach")
    }
    #[cfg(not(test))]
    fn continent(&mut self, unit: u64) -> u64;
    #[cfg(test)]
    fn continent(&mut self, _unit: u64) -> u64 {
        panic!("unexpected continent")
    }
    #[cfg(not(test))]
    fn adjacent_continents(&mut self, from: u64, to: u64) -> bool;
    #[cfg(test)]
    fn adjacent_continents(&mut self, _from: u64, _to: u64) -> bool {
        panic!("unexpected adjacent_continents")
    }
    #[cfg(not(test))]
    fn continents_connected(&mut self, target: u64, continents: (u64, u64)) -> bool;
    #[cfg(test)]
    fn continents_connected(&mut self, _target: u64, _continents: (u64, u64)) -> bool {
        panic!("unexpected continents_connected")
    }
    #[cfg(not(test))]
    fn corner_blocked(&mut self, edge: [i32; 4]) -> bool;
    #[cfg(test)]
    fn corner_blocked(&mut self, _edge: [i32; 4]) -> bool {
        panic!("unexpected corner_blocked")
    }
    #[cfg(not(test))]
    fn attack_path(&mut self, unit: u64, target: u64, path: AttackPath) -> Option<(i32, i32)>;
    #[cfg(test)]
    fn attack_path(&mut self, _unit: u64, _target: u64, _path: AttackPath) -> Option<(i32, i32)> {
        panic!("unexpected attack_path")
    }

    fn ignored_list<R>(&mut self, _unit: u64, _read: impl FnOnce(&[Ignored]) -> R) -> Option<R> {
        None
    }
    fn edit_ignored(&mut self, _unit: u64, _edit: impl FnOnce(&mut Vec<Ignored>)) {}

    /// Ordered snapshot for area damage. Hosts without a map have no occupants.
    fn tile_units(&mut self, _x: i32, _y: i32) -> Vec<EeCombatHandle> {
        Vec::new()
    }

    /// TEST ONLY: a formula's capture record (`tag`, input bytes, output bytes).
    fn capture_bytes(&mut self, _tag: u32, _first: &[u8], _second: &[u8]) {}
    /// TEST ONLY: a damage formula's capture record (`CBDM`).
    fn capture_damage(
        &mut self,
        _unit: EeCombatHandle,
        _target: EeCombatHandle,
        _input: &crate::combat::EeCombatDamageIn,
        _output: &crate::combat::EeCombatDamageOut,
    ) {
    }
    /// TEST ONLY: an area-damage capture record (`CBAD` + `CBXA`).
    fn capture_area(
        &mut self,
        _unit: EeCombatHandle,
        _target: EeCombatHandle,
        _victims: &[u64],
        _tile: [i32; 2],
        _radius: f32,
        _friendly: bool,
    ) {
    }
}

impl<H: WorldHost> WorldHost for Stored<'_, H> {
    fn combat_class(&self) -> u64 {
        self.host.combat_class()
    }

    fn direct_reach(&mut self, unit: u64, target: u64) -> bool {
        self.host.direct_reach(unit, target)
    }
    fn continent(&mut self, unit: u64) -> u64 {
        self.host.continent(unit)
    }
    fn adjacent_continents(&mut self, from: u64, to: u64) -> bool {
        self.host.adjacent_continents(from, to)
    }
    fn continents_connected(&mut self, target: u64, continents: (u64, u64)) -> bool {
        self.host.continents_connected(target, continents)
    }
    fn corner_blocked(&mut self, edge: [i32; 4]) -> bool {
        self.host.corner_blocked(edge)
    }
    fn attack_path(&mut self, unit: u64, target: u64, path: AttackPath) -> Option<(i32, i32)> {
        self.host.attack_path(unit, target, path)
    }

    fn ignored_list<R>(&mut self, unit: u64, read: impl FnOnce(&[Ignored]) -> R) -> Option<R> {
        self.host.ignored_list(unit, read)
    }
    fn edit_ignored(&mut self, unit: u64, edit: impl FnOnce(&mut Vec<Ignored>)) {
        self.host.edit_ignored(unit, edit)
    }

    fn tile_units(&mut self, x: i32, y: i32) -> Vec<EeCombatHandle> {
        // Snapshot only the current tile. A hit can change later tiles in the walk.
        self.read_records(|w| w.map()?.tile(i64::from(x), i64::from(y)).map(crate::world::Tile::unit_snapshot))
            .unwrap_or_else(|| self.host.tile_units(x, y))
    }

    fn capture_bytes(&mut self, tag: u32, first: &[u8], second: &[u8]) {
        if let Some(trace) = &self.trace {
            trace.record_bytes(tag, first, second);
        }
        self.host.capture_bytes(tag, first, second);
    }
    fn capture_damage(
        &mut self,
        unit: EeCombatHandle,
        target: EeCombatHandle,
        input: &crate::combat::EeCombatDamageIn,
        output: &crate::combat::EeCombatDamageOut,
    ) {
        if let Some(trace) = &self.trace {
            trace.record(b"CBDM", input, output);
        }
        self.host.capture_damage(unit, target, input, output);
    }
    fn capture_area(
        &mut self,
        unit: EeCombatHandle,
        target: EeCombatHandle,
        victims: &[u64],
        tile: [i32; 2],
        radius: f32,
        friendly: bool,
    ) {
        // The attack's first record read bound the trace to its session. Take the
        // post-hit snapshot only when recording, then release the world before CBXA.
        if let Some(owner) = self.trace.as_ref().and_then(|trace| trace.recording()) {
            let snapshot = self.read_records(|w| super::world_views::AreaSnapshot::read(w, unit, target, victims));
            snapshot.commit(self.world_owner(), owner, [unit, target], tile, radius, friendly);
        } else {
            self.host.capture_area(unit, target, victims, tile, radius, friendly);
        }
    }
}

/// An operation without arguments.
fn tile<H: WorldHost>(h: &mut H, object: EeCombatHandle) -> (i32, i32) {
    (h.tile_x(object), h.tile_y(object))
}

// ---- the ignored targets

pub use crate::world::unit_fields::EeUnitsIgnoredTarget as Ignored;

/// The first matching record wins, even if it has expired.
fn find_ignored<H: WorldHost>(h: &mut H, unit: EeCombatHandle, id: u32) -> Option<(usize, Ignored)> {
    h.ignored_list(unit, |entries| entries.iter().copied().enumerate().find(|(_, e)| e.mUnitID == id)).flatten()
}

/// `EEComplexUnit::IsTargetIgnored(target, check_location)`: whether the unit ignores the target (with
/// `check_location`, only from the tiles both stood on); an expired entry is dropped with every older one behind it,
/// one from other tiles alone.
pub fn is_target_ignored<H: WorldHost>(
    h: &mut H,
    unit: EeCombatHandle,
    target: EeCombatHandle,
    check_location: bool,
) -> bool {
    let id = h.unit_id(target);
    let Some((index, entry)) = find_ignored(h, unit, id) else {
        return false;
    };
    let here = tile(h, unit);
    let from = tile(h, target);
    let now = h.game_time();
    if entry.mTime <= now {
        h.edit_ignored(unit, |entries| entries.truncate(index));
        return false;
    }
    if !check_location {
        return true;
    }
    if (entry.mTileX, entry.mTileY) == here && (entry.mFromX, entry.mFromY) == from {
        return true;
    }
    h.edit_ignored(unit, |entries| {
        entries.remove(index);
    });
    false
}

/// `EEComplexUnit::IgnoreTarget(target)`: a new entry at the front (both units' tiles, 30 s from now), or the found
/// one's time renewed.
pub fn ignore_target<H: WorldHost>(h: &mut H, unit: EeCombatHandle, target: EeCombatHandle) {
    let id = h.unit_id(target);
    match find_ignored(h, unit, id) {
        None => {
            let (x, y) = tile(h, unit);
            let (fx, fy) = tile(h, target);
            let time = h.game_time().wrapping_add(W_IGNORE_TIME);
            let entry = Ignored { mTileX: x, mTileY: y, mFromX: fx, mFromY: fy, mUnitID: id, mTime: time };
            h.edit_ignored(unit, |entries| entries.insert(0, entry));
        }
        Some((index, _)) => {
            let time = h.game_time().wrapping_add(W_IGNORE_TIME);
            h.edit_ignored(unit, |entries| entries[index].mTime = time);
        }
    }
}

// ---- reach

/// `EEComplexUnit::CanReachUnit(target)`: the continent manager's direct test, else the two continents' link flag,
/// else their connection for the target's passable terrain.
pub fn can_reach_unit<H: WorldHost>(h: &mut H, unit: EeCombatHandle, target: EeCombatHandle) -> bool {
    if h.direct_reach(unit, target) {
        return true;
    }
    let from = h.continent(unit);
    let to = h.continent(target);
    from != 0 && to != 0 && (h.adjacent_continents(from, to) || h.continents_connected(target, (from, to)))
}

/// `EEComplexUnit::IsOnTileBorderingTarget(target)`: a unit of range 1 stands on the target's tile, on a tile along
/// its sides (`EEGetSideTiles`) or on a corner the walls leave open (`EEGetCornerTiles(0, ...)`).
pub fn on_tile_bordering<H: WorldHost>(h: &mut H, unit: EeCombatHandle, target: EeCombatHandle) -> bool {
    let (x, y) = tile(h, unit);
    let (tx, ty) = tile(h, target);
    let size = h.tile_size(target);
    if h.range(unit) != 1.0 {
        return false;
    }
    if x == tx && y == ty {
        return true;
    }
    // EEGetSquareRing(tx, ty, size, size): the left and right columns, then the top and bottom rows
    let bottom = size.wrapping_add(ty);
    let right = tx.wrapping_sub(1).wrapping_add(size);
    let on_side = (ty..bottom).any(|ry| (x == tx.wrapping_sub(1) || x == tx.wrapping_add(size)) && y == ry)
        || (tx..=right).any(|rx| x == rx && (y == ty.wrapping_sub(1) || y == bottom));
    if on_side {
        return true;
    }
    // EEGetRingCorners(0, ...): every corner tested in the original's order (its second test's `inHeight + 1` kept)
    let corner_right = tx.wrapping_add(size);
    let corners = [
        ((tx.wrapping_sub(1), ty, tx, ty.wrapping_sub(1)), (tx.wrapping_sub(1), ty.wrapping_sub(1))),
        ((tx.wrapping_sub(1), bottom.wrapping_sub(1), tx, size.wrapping_add(1)), (tx.wrapping_sub(1), bottom)),
        ((corner_right, ty, corner_right.wrapping_sub(1), ty.wrapping_sub(1)), (corner_right, ty.wrapping_sub(1))),
        ((corner_right.wrapping_sub(1), bottom, corner_right, bottom.wrapping_sub(1)), (corner_right, bottom)),
    ];
    let mut open = [false; 4];
    for (i, ((x1, y1, x2, y2), _)) in corners.iter().enumerate() {
        open[i] = !h.corner_blocked([*x1, *y1, *x2, *y2]);
    }
    corners.iter().zip(open).any(|((_, corner), open)| open && *corner == (x, y))
}

/// `EEIsAttackReachable(unit, target, &tile)`: the target is in reach from where the unit stands (a unit that does not
/// move on land or sea always), or a path's first tile (the search bounded by the two tiles grown by twice the
/// unit's sight or range, at most 35 steps) is. `None`: the tile left as it was (the target off the map or on
/// another continent); else the tile written (0, 0 without a search's tile).
pub fn attack_reachable<H: WorldHost>(
    h: &mut H,
    unit: EeCombatHandle,
    target: EeCombatHandle,
) -> (bool, Option<(i32, i32)>) {
    if h.tile_x(target) == W_OFF_MAP || h.other_continent(unit, target) {
        return (false, None);
    }
    let from = tile(h, unit);
    let mut to = tile(h, target);
    let range = h.range(unit);
    let mut range = range * range;
    if h.unit_type(unit) == W_TYPE_ROMAN_LEGIONNAIRE && h.special_attack(unit) {
        let heal = h.heal_range(unit);
        range = heal * heal;
    }
    if h.tile_size(target) > 1 {
        to = h.footprint_tile(target);
    }
    if range < 2.0 {
        range = 2.0;
    }
    let mut out = (0, 0);
    let mut result = false;
    if h.class_max_velocity(unit) == 0.0
        || h.domains(unit) & W_MOVEMENT_LAND_OR_SEA == 0
        || h.distance_squared(target) <= range
    {
        result = true;
    } else if !h.has_container(unit) && !h.has_container(target) {
        // the bounds: Set(from), Extend(to)
        let (mut left, mut right) = (from.0.min(to.0), from.0.max(to.0));
        let (mut top, mut bottom) = (from.1.min(to.1), from.1.max(to.1));
        let radius = if h.line_of_sight(unit) > range { ceil(h.line_of_sight(unit)) } else { ceil(range) };
        let margin = radius.wrapping_mul(2);
        top = top.wrapping_sub(margin);
        if top <= 0 {
            top = 0;
        }
        left = left.wrapping_sub(margin);
        if left <= 0 {
            left = 0;
        }
        let last = h.map_size().wrapping_sub(1);
        bottom = bottom.wrapping_add(margin).min(last);
        right = right.wrapping_add(margin).min(last);
        let mut limit = distance_squared(from, to);
        if margin > limit {
            limit = margin;
        }
        limit = limit.wrapping_mul(2);
        if limit > W_PATH_LIMIT {
            limit = W_PATH_LIMIT;
        }
        let window = EePathWindow { top, left, bottom, right };
        if let Some(first) = h.attack_path(unit, target, AttackPath { from, to, window, limit }) {
            out = first;
            result = distance_squared(out, to) as f32 <= range;
        }
    }
    (result, Some(out))
}

/// `U2DPoint<long>::DistanceToSquared`.
fn distance_squared(a: (i32, i32), b: (i32, i32)) -> i32 {
    let dx = a.0.wrapping_sub(b.0);
    let dy = a.1.wrapping_sub(b.1);
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

// ---- the attacked unit's reaction

/// `EEUnitClass::Attacked(unit)`: the unit turns on its last attacker (or goes to where it stands, when it is unseen
/// and the unit moves); a unit of a player other than nature's (player 0; a citizen only against another player's
/// attacker) calls the idle soldiers near it that may attack the attacker to the same goal, or makes them ignore it when they cannot
/// reach it. The last attacker is released.
pub fn attacked<H: WorldHost>(h: &mut H, unit: EeCombatHandle) {
    let target = h.last_attacker(unit);
    let location = !h.seen_by_attacker(target) && h.stats_max_velocity(unit) != 0.;
    let goal = h.retaliate(unit, target, location);
    let player = h.unit_player(unit);
    if h.player_id(player) != 0 && {
        let category = h.category(unit);
        (category != W_CATEGORY_LAND_CITIZEN && category != W_CATEGORY_NAVAL_CITIZEN) || {
            let other = h.unit_player(target);
            h.player_id(other) != 0
        }
    } {
        let mut tile = [0; 2];
        for near in h.nearby_allies(unit).into_iter().rev() {
            if !helps(h, near, player, target) {
                continue;
            }
            if h.helper_can_reach(near, target, &mut tile) {
                h.assist(near, goal);
            } else {
                h.ignore_attacker(near, target);
            }
        }
    }
    h.release_attacker(unit);
}

/// `Attacked`'s screen of a unit near: alive, the same player's, free to target enemies and move, no projectile or
/// land citizen, able to attack the attacker and not ignoring it, idle or attacking an unarmed land building.
fn helps<H: WorldHost>(h: &mut H, near: EeCombatHandle, player: EeCombatHandle, target: EeCombatHandle) -> bool {
    if h.hit_points(near) <= 0
        || h.unit_player(near) != player
        || !h.targets_enemies(near)
        || !h.moves_freely(near)
        || h.class_flags(near) & EE_COMBAT_CLASS_PROJECTILE != 0
        || h.category(near) == W_CATEGORY_LAND_CITIZEN
        || !h.can_attack_class(near, target)
        || h.helper_ignores(near, target)
    {
        return false;
    }
    let kind = h.goal_kind(near);
    if kind == u32::MAX {
        return true;
    }
    if h.goal_b1c(near) || kind != W_GOAL_ATTACK_UNIT {
        return false;
    }
    let goal_target = h.goal_target(near);
    if !h.land_building(goal_target) {
        return false;
    }
    let goal_target = h.goal_target(near);
    h.attack_strength(goal_target) == 0.0
}

// ---- the shot

fn capital(unit_type: u32) -> bool {
    unit_type == W_TYPE_SP15_CAPITAL_SHIP || unit_type == W_TYPE_CAPITAL_SHIP_YAMATO
}

/// `EEUnitClass::FireShot(unit)` (the class: the host's): one shot of the unit's attack: the reload timer drawn (half
/// again when firing high over walls), the target and drop point found; a direct shot hits the target or what blocks
/// the line to it (a friendly blocker only sparks, open ground sparks), a projectile is launched (from the turrets
/// when the model has them), a capital ship's special attack hits from its last tag point; then the muzzle flash and
/// shot effects, the ammunition and the next weapon tag point.
pub fn fire_shot<H: WorldHost>(h: &mut H, unit: EeCombatHandle) {
    let count = h.weapon_tag_count(unit);
    let mut done = false;
    if h.unit_type(unit) == W_TYPE_CP_MISSILE_BASE {
        h.launch_stored(unit);
        return;
    }
    h.reload(unit, ReloadSource::Expired);
    if h.fire_over_walls(unit) && h.firing_high(unit) {
        h.reload(unit, ReloadSource::HighShot);
    }
    let (mut target, point) = h.drop_location(unit);
    let class = h.shot_class();
    if !class.projectile {
        let obstacle = if h.range(unit) > 1. && target != 0 && !h.fire_over_walls(unit) {
            h.obstruction(unit, target)
        } else {
            None
        };
        match obstacle {
            Some(Obstruction::Unit(blocker)) => {
                target = blocker;
                let other = h.unit_player(blocker);
                let player = h.unit_player(unit);
                let friendly = other == player || {
                    let id = h.player_id(other);
                    !h.is_enemy(player, id)
                };
                if friendly {
                    if h.sparks_effect(blocker) {
                        h.unit_sparks(blocker);
                    }
                } else {
                    apply_hit(h, unit, target);
                }
            }
            Some(Obstruction::Terrain(tile)) => h.terrain_sparks(tile),
            None => apply_hit(h, unit, target),
        }
    } else {
        let unit_type = h.unit_type(unit);
        if unit_type != W_TYPE_ROMAN_LEGIONNAIRE && !capital(unit_type) {
            if h.turret_parts(unit) == 0 {
                h.launch(unit, target, point, false);
            } else {
                h.launch(unit, target, point, true);
            }
        } else if h.special_attack(unit) {
            if capital(unit_type) {
                // `mTagPoints[GetAnimation()]->mPoints.size() - 1`
                let last = h.weapon_tag_count(unit).wrapping_sub(1);
                if h.weapon_tag(unit) != last {
                    h.set_weapon_tag(unit, last);
                }
                h.special_effect(unit, target);
                apply_hit(h, unit, target);
                if !h.can_attack_class(unit, target) {
                    h.idle(unit);
                }
            } else {
                h.launch(unit, target, point, false);
            }
            done = true;
        } else {
            apply_hit(h, unit, target);
        }
    }
    if count != 0 {
        if class.muzzle_flash {
            h.flash(unit);
        }
        if h.category(unit) == W_CATEGORY_LAND_CITIZEN && !h.high_tech_tools(unit) {
            done = true;
        }
        if class.shot_effect && !done {
            h.shot_effect(unit, target, point);
        }
    }
    if class.ammunition {
        let ammunition = h.ammunition(unit);
        if ammunition > 1 {
            h.set_ammunition(unit, ammunition - 1);
        } else {
            h.set_ammunition(unit, 0);
            h.end_flight(unit);
        }
    }
    if h.special_attack(unit) && capital(h.unit_type(unit)) {
        h.end_special_attack(unit);
    }
    let mut next = 0;
    if count != 0 {
        next = h.weapon_tag(unit).wrapping_add(1) % count;
        if capital(h.unit_type(unit)) && next == count - 1 {
            next = 0;
        }
    }
    if h.weapon_tag(unit) != next {
        h.set_weapon_tag(unit, next);
    }
}

// ---- Query host

/// One query and the class supplying its attack and effect data.
#[derive(Clone, Copy)]
pub struct EeCombatWorldHost<'a> {
    pub query: EeCombatQueryHost<'a>,
    /// the call's class (`EEUnitClass*`: Attacked's or FireShot's, else the unit's)
    pub class: u64,
}

impl QueryHost for EeCombatWorldHost<'_> {
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        self.query.world_owner()
    }
    fn complex_unit(&mut self, object: u64) -> u64 {
        self.query.complex_unit(object)
    }
    fn previous_part(&mut self, object: u64) -> u64 {
        self.query.previous_part(object)
    }
    fn unit_owner(&mut self, object: u64) -> u64 {
        self.query.unit_owner(object)
    }
    fn goal_target(&mut self, object: u64) -> u64 {
        self.query.goal_target(object)
    }
    fn unit_player(&mut self, object: u64) -> u64 {
        self.query.unit_player(object)
    }
    fn previous_on_tile(&mut self, object: u64) -> u64 {
        self.query.previous_on_tile(object)
    }
    fn next_on_tile(&mut self, object: u64) -> u64 {
        self.query.next_on_tile(object)
    }
    fn attack_target(&mut self) -> u64 {
        self.query.attack_target()
    }
    fn active_goal_target(&mut self, object: u64) -> u64 {
        self.query.active_goal_target(object)
    }
    fn mark_firing_high(&mut self, object: u64) {
        self.query.mark_firing_high(object)
    }
    fn set_weapon_tag(&mut self, object: u64, tag: u32) {
        self.query.set_weapon_tag(object, tag)
    }
    fn ignore_target(&mut self, object: u64) {
        self.query.ignore_target(object)
    }
    fn location(&mut self, object: EeCombatHandle) -> ee_base::math::types::GeTransformation {
        self.query.location(object)
    }
    fn intersects(
        &mut self,
        candidate: EeCombatHandle,
        line: &ee_base::math::types::Ge3DLine,
        segment: bool,
        lod: u32,
        scale: f32,
    ) -> bool {
        self.query.intersects(candidate, line, segment, lod, scale)
    }
    fn footprint_tile(&mut self, object: EeCombatHandle) -> (i32, i32) {
        self.query.footprint_tile(object)
    }
    fn region_units(&mut self, unit: EeCombatHandle) -> Option<Vec<EeCombatHandle>> {
        self.query.region_units(unit)
    }
}

impl WorldHost for EeCombatWorldHost<'_> {
    fn combat_class(&self) -> u64 {
        self.class
    }

    #[cfg(not(test))]
    fn direct_reach(&mut self, unit: u64, target: u64) -> bool {
        use crate::astar::cm_unit::{can_get_to_unit_safe, Destination};
        can_get_to_unit_safe(unit, Destination::Unit(target))
    }
    #[cfg(not(test))]
    fn continent(&mut self, unit: u64) -> u64 {
        use crate::astar::{cm::EeAStarCmTable, continent_grid::EePoint, world_view::RegisteredManager};
        crate::combat::world_views::inspect_or_global(self.world_owner(), |world| {
            let r = RegisteredManager::in_world(world).record()?;
            let unit = world.units().get_by_handle(unit)?;
            let (x, y) = (unit.rts.mTileX, unit.rts.mTileY);
            if x as u32 >= r.width || y as u32 >= r.height {
                return None;
            }
            match r.continent_id_at_in(world, EePoint { x, y }) {
                0 => None,
                id => r.tables().tables[EeAStarCmTable::Continents as usize].get(id as usize).copied(),
            }
        })
        .unwrap_or(0)
    }
    #[cfg(not(test))]
    fn adjacent_continents(&mut self, from: u64, to: u64) -> bool {
        crate::combat::world_views::inspect_or_global(self.world_owner(), |world| {
            let r = crate::astar::world_view::RegisteredManager::in_world(world).record()?;
            let id = |handle| world.areas().continent(handle).map_or(0, |c| c.rec.id) as usize;
            Some(r.adjacent(id(from), id(to)))
        })
        .unwrap_or(false)
    }
    #[cfg(not(test))]
    fn continents_connected(&mut self, target: u64, continents: (u64, u64)) -> bool {
        crate::astar::cm_unit::connected_for_unit_safe(target, continents)
    }
    #[cfg(not(test))]
    fn corner_blocked(&mut self, edge: [i32; 4]) -> bool {
        let [x, y, x2, y2] = edge;
        crate::units::uu_ffi::ee_units_uu_is_corner_blocked(x, y, x2, y2) != 0
    }
    #[cfg(not(test))]
    fn attack_path(&mut self, unit: u64, target: u64, path: AttackPath) -> Option<(i32, i32)> {
        let map =
            crate::combat::world_views::inspect_or_global(self.world_owner(), |w| w.map().map_or(0, |m| m.as_handle()));
        let modifier = crate::astar::modifier_obj::new_attackable(unit, target);
        crate::astar::pm_entry::find_path_visited(
            unit,
            map,
            path.from,
            path.to,
            path.window,
            0xb,
            path.limit,
            crate::astar::modifier_obj::handle(&modifier),
            false,
        )
        .0
        .first()
        .map(|p| (p.x, p.y))
    }

    #[cfg(test)]
    fn attack_path(&mut self, unit: u64, target: u64, path: AttackPath) -> Option<(i32, i32)> {
        self.query.ctx?.borrow_mut().fixture.as_deref_mut()?.attack_path(unit, target, path)
    }
    fn ignored_list<R>(&mut self, unit: u64, read: impl FnOnce(&[Ignored]) -> R) -> Option<R> {
        #[cfg(test)]
        if let Some(ctx) = self.query.ctx {
            if let Some(fixture) = ctx.borrow_mut().fixture.as_deref_mut() {
                return fixture.ignored_list(unit, read);
            }
        }
        crate::combat::world_views::read_unit_for(self.world_owner(), unit, |u| read(&u.complex.mIgnoredTargets))
    }
    fn edit_ignored(&mut self, unit: u64, edit: impl FnOnce(&mut Vec<Ignored>)) {
        #[cfg(test)]
        if let Some(ctx) = self.query.ctx {
            if let Some(fixture) = ctx.borrow_mut().fixture.as_deref_mut() {
                return fixture.edit_ignored(unit, edit);
            }
        }
        crate::combat::world_views::write_unit_for(self.world_owner(), unit, |u| edit(&mut u.complex.mIgnoredTargets));
    }
}

#[cfg(test)]
#[path = "world_tests.rs"]
pub(crate) mod tests;
