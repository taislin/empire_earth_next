//! Combat snapshots read directly from the borrowed simulation world. The unit arena
//! also holds units outside player lists, including casualties still named by goals.
//! Resolve stats when queried because upgrades modify their values in place.
//! Float fields retain their exact bit patterns.

use crate::combat::goals::{EeCombatConditionIn, EeCombatStepIn};
use crate::combat::shots::EeCombatHealWorkIn;
use crate::combat::walks::EeCombatHandle;

/// Keep related record lookups on one world borrow. Host tests can provide their own
/// isolated world without installing a simulation or changing another test's reads.
pub(super) fn read_records<R>(#[cfg(test)] fixture: Option<&crate::World>, read: impl FnOnce(&crate::World) -> R) -> R {
    #[cfg(test)]
    if let Some(world) = fixture {
        return read(world);
    }
    crate::combat::world_views::read_world(read)
}

/// Fields used by combat queries and goal evaluation.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCombatStoredUnit {
    /// the `RTSUnit*` the record is of (the `EEUnit*`'s address)
    pub object: u64,
    /// `mPlayer` (the player object of the list that holds the unit: `RTSPlayer::InsertUnit` sets both)
    pub player: u64,
    /// `RTSUnit::mUnitID`
    pub id: u32,
    /// ee_units' `EE_OBJECT_*` (`EE_COMBAT_STORED_COMPLEX_UNIT`: an `EEComplexUnit`)
    pub object_kind: u8,
    /// `mComplexUnit`: `EE_COMBAT_STORED_COMPLEX_*`
    pub complex: u8,
    pub built: u8,
    /// `mIsCloakable`, `mIsCloaked`, `mHerd != NULL`, `mContainer != NULL`
    pub cloakable: u8,
    pub cloaked: u8,
    pub herd: u8,
    pub container: u8,
    /// the class's `IsCrusader()`, `mIsParatrooperBomber`, `EE_COMBAT_CLASS_*` flags, `mDomains`, `IsLandBuilding()`
    /// (0: no class)
    pub crusader: u8,
    pub paratrooper_bomber: u8,
    pub class_flags: u8,
    pub domains: u8,
    pub land_building: u8,
    /// `mGoalState->mKind`, -1 for none
    pub goal_kind: i32,
    pub tile_x: i64,
    pub tile_y: i64,
    pub hit_points: i64,
    /// -1: no class
    pub unit_type: i64,
    pub category: i64,
    /// `mCommand ? mCommand->mType : 0`
    pub command: i64,
    /// the location's x, y, z as float bits
    pub location: [u32; 3],
    /// `mVelocity`, the class's `GetHealThreshold()` (0: no class) as float bits
    pub velocity: u32,
    pub heal_threshold: u32,
    pub target_search_timer: i64,
    pub reload_timer: i64,
    pub rotting_away_time: i64,
    pub flight_time: i64,
    /// `mCloaked` (the cloak's timer, an `unsigned long`)
    pub cloak_timer: i64,
    /// the class's `mFamily`, `mCloakRadius` (0: no class)
    pub family: i64,
    pub cloak_radius: i64,
    /// `EEUnit::mResourceAmount`
    pub resource_amount: i64,
    /// `mStats` (the `EEUnitClassUpgrade*`'s address, 0: none): the stats table's key ([`stats_of_in`])
    pub stats: u64,
}

/// Stats used by combat, with floats represented by their bits.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCombatStoredStats {
    /// `mScale`, `mRange`, `mMaxVelocity`, `mAttack`
    pub scale: u32,
    pub range: u32,
    pub max_velocity: u32,
    pub attack: u32,
    /// `mFlightTime`, `mReloadTime`, `mMaxHitPoints`, `mHealingPoints`
    pub flight_time: i64,
    pub reload_time: i64,
    pub max_hit_points: i64,
    pub healing_points: i64,
    /// `mArmor[6]` (float bits)
    pub armor: [u32; 6],
    /// `mCanFireOverWalls`
    pub can_fire_over_walls: u8,
}

/// ee_units' `EE_OBJECT_COMPLEX_UNIT`.
pub const EE_COMBAT_STORED_COMPLEX_UNIT: u8 = 2;
/// ee_units' `EE_UNIT_COMPLEX_*`: no complex unit, the unit itself, another object.
pub const EE_COMBAT_STORED_COMPLEX_NONE: u8 = 0;
pub const EE_COMBAT_STORED_COMPLEX_SELF: u8 = 1;
pub const EE_COMBAT_STORED_COMPLEX_OTHER: u8 = 2;

/// A player object's diplomacy table: `mPlayerID` and `mEnemies` (the 17 ids).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCombatStoredPlayer {
    pub id: u32,
    pub enemies: [u32; 17],
}

/// `EEUnitClass::IsCrusader()`'s unit types (`kUnitTypeInf04ShortSwordCrusader` .. `kUnitTypeCav06KnightCrusader`).
const CRUSADER_FIRST: u64 = 0x2e6;
const CRUSADER_LAST: u64 = 0x2e9;

/// The record of a unit object in `w` (`None` for 0 or unknown; in unit tests checks the fixture's overrides first).
pub fn unit_of_in(w: &crate::World, object: EeCombatHandle) -> Option<EeCombatStoredUnit> {
    if object == 0 {
        return None;
    }
    #[cfg(test)]
    if let Some(u) = w.combat_records.units.get(&object).copied() {
        return Some(u);
    }
    let u = w.units().get_by_handle(object)?;
    let object_kind = u.rts.mObjectKind.mValue;
    let mut out = EeCombatStoredUnit {
        object,
        player: u.rts.mPlayer.map_or(0, |pid| w.player_handle(pid)),
        id: u.rts.mUnitID,
        object_kind,
        goal_kind: -1,
        unit_type: -1,
        category: -1,
        tile_x: i64::from(u.rts.mTileX),
        tile_y: i64::from(u.rts.mTileY),
        ..Default::default()
    };
    if object_kind >= crate::units::kinds::EE_OBJECT_UNIT {
        out.complex =
            if u.unit.mComplexUnit.is_some() { EE_COMBAT_STORED_COMPLEX_SELF } else { EE_COMBAT_STORED_COMPLEX_NONE };
        out.hit_points = i64::from(u.unit.mHitPoints);
        out.resource_amount = i64::from(u.unit.mResourceAmount);
        out.stats = crate::ids::StatsHandle::opt_u64(u.unit.mStats);
        if let Some(cls) = u.unit.mUnitClass.and_then(|cid| w.class(cid)) {
            let cf = &cls.fields;
            out.category = i64::from(cf.mCategory);
            out.unit_type = i64::from(cf.mUnitType);
            out.domains = cf.mDomains;
            out.land_building = u8::from(cf.mIsLandBuildingClass);
            out.family = i64::from(cf.mFamily);
            out.cloak_radius = i64::from(cf.mCloakRadius);
            out.crusader = u8::from((CRUSADER_FIRST..=CRUSADER_LAST).contains(&(cf.mUnitType as u64)));
            out.paratrooper_bomber = u8::from(cf.mIsParatrooperBomber);
            out.heal_threshold = cf.mHealThreshold.to_bits();
            out.class_flags = (if cf.mIsWall { crate::units::store::EE_UNIT_CLASS_WALL } else { 0 })
                | (if cf.mIsProjectile { crate::units::store::EE_UNIT_CLASS_PROJECTILE } else { 0 })
                | (if cf.mIsParatrooperBomber { crate::units::store::EE_UNIT_CLASS_PARATROOPER_BOMBER } else { 0 })
                | (if cf.mIsMelee { crate::units::store::EE_UNIT_CLASS_MELEE } else { 0 });
        }
    }
    if object_kind == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
        out.built = u8::from(u.complex.mIsBuilt);
        out.cloakable = u8::from(u.complex.mIsCloakable);
        out.cloaked = u8::from(u.complex.mIsCloaked);
        out.herd = u8::from(u.complex.mHerd.is_some());
        out.container = u8::from(u.complex.mContainer.is_some());
        out.goal_kind = match u.complex.mGoalState {
            None => -1,
            Some(gid) => i32::from(w.goals().get(gid).map_or(0, |g| g.kind)),
        };
        let cmd = crate::ids::ActionHandle::opt_raw(u.complex.mCommand) as u64;
        out.command =
            if cmd == 0 { 0 } else { i64::from(crate::units::script::action_kind_in(&w.scripts, cmd).unwrap_or(0)) };
        let m = u.physical_model.location.m;
        out.location = [m[0][3].to_bits(), m[1][3].to_bits(), m[2][3].to_bits()];
        out.velocity = u.complex.mVelocity.to_bits();
        out.target_search_timer = i64::from(u.complex.mTargetSearchTimer);
        out.reload_timer = i64::from(u.complex.mReloadTimer);
        out.rotting_away_time = i64::from(u.complex.mRottingAwayTime);
        out.flight_time = i64::from(u.complex.mFlightTime);
        out.cloak_timer = i64::from(u.complex.mCloaked);
    }
    Some(out)
}

/// The diplomacy table of a player object in `w` (`None` for 0 or unknown; in unit tests checks overrides first).
pub fn player_of_in(w: &crate::World, object: EeCombatHandle) -> Option<EeCombatStoredPlayer> {
    if object == 0 {
        return None;
    }
    #[cfg(test)]
    if let Some(p) = w.combat_records.players.get(&object).copied() {
        return Some(p);
    }
    if let Some(p) = w.unit_players.get(object) {
        return Some(EeCombatStoredPlayer { id: p.id, enemies: p.enemies });
    }
    let pl = w.player_by_handle(object)?;
    Some(EeCombatStoredPlayer { id: pl.rts.mPlayerID, enemies: pl.saved.mEnemies })
}

/// The stats record of a stats object (`EEUnitClassUpgrade*` handle) in `w` (`None` for 0 or unknown).
pub fn stats_of_in(w: &crate::World, object: u64) -> Option<EeCombatStoredStats> {
    if object == 0 {
        return None;
    }
    #[cfg(test)]
    if let Some(s) = w.combat_records.stats.get(&object).copied() {
        return Some(s);
    }
    let s = crate::units::stats::stats_from_fields(&w.upgrade(object)?.fields);
    Some(EeCombatStoredStats {
        scale: s.scale,
        range: s.range,
        max_velocity: s.max_velocity,
        attack: s.attack,
        flight_time: s.flight_time,
        reload_time: s.reload_time,
        max_hit_points: s.max_hit_points,
        healing_points: s.healing_points,
        armor: s.armor,
        can_fire_over_walls: s.can_fire_over_walls,
    })
}

/// The stats of a unit object (`GetStats()`) in `w`: its record's stats object's fields (`None` without either).
pub fn unit_stats_in(w: &crate::World, object: EeCombatHandle) -> Option<EeCombatStoredStats> {
    unit_of_in(w, object).and_then(|r| stats_of_in(w, r.stats))
}

/// `mEnemies[other] != 0` of the player object in `w` (false without its table).
fn at_war_in(w: &crate::World, player: EeCombatHandle, other: u32) -> bool {
    player_of_in(w, player).and_then(|p| p.enemies.get(other as usize).copied()).is_some_and(|e| e != 0)
}

/// `EECombatFillCondition`'s store part: the record zeroed, then the unit's and the target's (`target`; its complex
/// unit `complex`, 0 for none) fields in the original's order, the unit's and the target's stats from `w`
/// (0 without a stats object). The caller adds `human`.
pub fn fill_condition(
    w: &crate::World,
    i: &mut EeCombatConditionIn,
    kind: i32,
    unit: EeCombatHandle,
    event: u32,
    target: EeCombatHandle,
    complex: EeCombatHandle,
) {
    *i = EeCombatConditionIn { kind, event, ..Default::default() };
    let u = unit_of_in(w, unit).unwrap_or_default();
    i.unit_id = u.id;
    i.goal_kind = u.goal_kind;
    i.reload_timer = u.reload_timer as i32;
    i.herd = i32::from(u.herd);
    i.crusader = i32::from(u.crusader);
    i.paratrooper_bomber = i32::from(u.paratrooper_bomber);
    i.heal_threshold = f32::from_bits(u.heal_threshold);
    i.cloaked = u.cloak_timer as u32;
    i.flight_time = u.flight_time as i32;
    if let Some(s) = stats_of_in(w, u.stats) {
        i.range = f32::from_bits(s.range);
        i.reload_time = s.reload_time as i32;
        i.fire_over_walls = i32::from(s.can_fire_over_walls);
        i.flight_time_max = s.flight_time as i32;
    }
    let Some(t) = unit_of_in(w, target) else { return };
    i.has_target = 1;
    if let Some(s) = stats_of_in(w, t.stats) {
        i.target_attack = f32::from_bits(s.attack);
        i.target_max_hp = s.max_hit_points as i32;
    }
    i.target_id = t.id;
    i.target_hp = t.hit_points as i32;
    i.target_tile = [t.tile_x as i32, t.tile_y as i32];
    if let Some(c) = unit_of_in(w, complex) {
        i.target_complex = 1;
        i.target_velocity = f32::from_bits(c.velocity);
        i.target_cloakable = i32::from(c.cloakable);
        // `GetIsCloaked()`: `mIsCloakable ? mIsCloaked : false`
        i.target_cloaked = i32::from(c.cloakable != 0 && c.cloaked != 0);
        i.target_container = i32::from(c.container);
    }
    i.target_same_player = i32::from(t.player == u.player);
    if t.player != 0 && u.player != 0 {
        let (own, other) =
            (player_of_in(w, u.player).unwrap_or_default(), player_of_in(w, t.player).unwrap_or_default());
        i.target_enemy = i32::from(at_war_in(w, u.player, other.id));
        i.target_enemy_of = i32::from(at_war_in(w, t.player, own.id));
    }
    if t.unit_type != -1 {
        i.target_cloak_radius = t.cloak_radius as i32;
        i.target_family = t.family as u32;
        i.target_category = t.category as u32;
        i.target_land_building = i32::from(t.land_building);
    }
}

/// `EECombatFillStep`: the record zeroed, the unit's command and id, the target's id (0 without one), the unit's
/// reload time and fire over walls (its stats).
pub fn fill_step(w: &crate::World, i: &mut EeCombatStepIn, kind: i32, unit: EeCombatHandle, target: EeCombatHandle) {
    *i = EeCombatStepIn { kind, ..Default::default() };
    let u = unit_of_in(w, unit).unwrap_or_default();
    i.command = u.command as u32;
    i.unit_id = u.id;
    i.target_id = unit_of_in(w, target).map_or(0, |t| t.id);
    if let Some(s) = stats_of_in(w, u.stats) {
        i.reload_time = s.reload_time as i32;
        i.fire_over_walls = i32::from(s.can_fire_over_walls);
    }
}

/// `EEUGHealUnit::Work`'s record, its store part: zeroed, the healer's command, the target's hit points and players
/// (the enemy table only for another player's target, both players there), the healer's healing points and the
/// target's max hit points (their stats). The caller adds the cinematic flag, the goal's elapsed time and the tick.
pub fn fill_heal_work(w: &crate::World, i: &mut EeCombatHealWorkIn, unit: EeCombatHandle, target: EeCombatHandle) {
    *i = EeCombatHealWorkIn::default();
    let u = unit_of_in(w, unit).unwrap_or_default();
    i.command = u.command as u32;
    i.healing = stats_of_in(w, u.stats).map_or(0, |s| s.healing_points as i32);
    let Some(t) = unit_of_in(w, target) else { return };
    i.has_target = 1;
    i.target_hp = t.hit_points as i32;
    i.max_hp = stats_of_in(w, t.stats).map_or(0, |s| s.max_hit_points as i32);
    i.same_player = i32::from(u.player == t.player);
    if i.same_player == 0 && t.player != 0 && u.player != 0 {
        let own = player_of_in(w, u.player).unwrap_or_default();
        i.target_enemy_of = i32::from(at_war_in(w, t.player, own.id));
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
pub(crate) mod tests;
