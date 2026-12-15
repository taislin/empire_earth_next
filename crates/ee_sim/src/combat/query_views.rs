//! Typed combat queries. Store-backed reads use the host only when the
//! source object is missing. A missing stats record still yields zero.

use super::reads::{EeCombatQueryHost, QueryHost, Stored};
use super::store;
use super::world::EeCombatWorldHost;

// Keep the store fallback, world-host forwarding and test recorder tied to
// the same method signatures. No operation tags are passed at runtime.
macro_rules! query_reads {
    (stored { $($key:ident $method:ident ($($arg:ident:$arg_ty:ident),*) -> $ret:ident |$world:ident| $select:expr;)* }
     direct { $($direct_key:ident $direct:ident ($($d:ident:$dt:ident),*) -> $out:ident;)* }) => {
        pub trait QueryReads {
            fn lead_speeds(&mut self, attacker: u64, target: u64) -> (f32, f32);
            $(fn $method(&mut self,$($arg:$arg_ty),*)->$ret;)*
            $(fn $direct(&mut self,$($d:$dt),*)->$out;)*
        }

        impl<H:QueryHost> QueryReads for Stored<'_,H> {
            fn lead_speeds(&mut self, attacker: u64, target: u64) -> (f32, f32) {
                self.host.lead_speeds(attacker, target)
            }
            $(fn $method(&mut self,$($arg:$arg_ty),*)->$ret {
                self.read_records(|$world| $select).unwrap_or_else(||self.host.$method($($arg),*))
            })*
            $(fn $direct(&mut self,$($d:$dt),*)->$out {
                self.host.$direct($($d),*)
            })*
        }

        impl QueryReads for EeCombatWorldHost<'_> {
            fn lead_speeds(&mut self, attacker: u64, target: u64) -> (f32, f32) {
                self.query.lead_speeds(attacker, target)
            }
            $(fn $method(&mut self,$($arg:$arg_ty),*)->$ret {
                self.query.$method($($arg),*)
            })*
            $(fn $direct(&mut self,$($d:$dt),*)->$out {
                self.query.$direct($($d),*)
            })*
        }

        #[cfg(not(test))]
        impl QueryReads for EeCombatQueryHost<'_> {
            fn lead_speeds(&mut self, attacker: u64, target: u64) -> (f32, f32) {
                live::lead_speeds(self, attacker, target)
            }
            // The live host has no record of its own for a missing store object.
            $(fn $method(&mut self,$($arg:$arg_ty),*)->$ret {
                let _=($($arg,)*);
                Default::default()
            })*
            $(fn $direct(&mut self,$($d:$dt),*)->$out { live::$direct(self,$($d),*) })*
        }

        #[cfg(test)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub(crate) enum Field { MaxVelocity, $($key,)* $($direct_key,)* }

        #[cfg(test)]
        impl<T:FixtureReads> QueryReads for T {
            fn lead_speeds(&mut self, attacker: u64, target: u64) -> (f32, f32) {
                (
                    f32::from_bits(self.sample(Field::MaxVelocity, attacker, 0)),
                    f32::from_bits(self.sample(Field::MaxVelocity, target, 0)),
                )
            }
            $(fn $method(&mut self,$($arg:$arg_ty),*)->$ret {
                fixture_value!($ret,self.sample(Field::$key, fixture_object!($($arg),*), fixture_arg!($($arg:$arg_ty),*)))
            })*
            $(fn $direct(&mut self,$($d:$dt),*)->$out {
                fixture_value!($out,self.sample(Field::$direct_key,fixture_object!($($d),*),fixture_arg!($($d:$dt),*)))
            })*
        }
    }
}

#[cfg(test)]
pub(crate) trait FixtureReads {
    fn sample(&mut self, field: Field, object: u64, arg: i32) -> u32;
}

#[cfg(test)]
impl FixtureReads for EeCombatQueryHost<'_> {
    fn sample(&mut self, field: Field, object: u64, arg: i32) -> u32 {
        self.ctx.unwrap().borrow_mut().fixture.as_deref_mut().unwrap().sample(field, object, arg)
    }
}

#[cfg(test)]
macro_rules! fixture_object {
    () => {
        0
    };
    ($unit:ident $(,$arg:ident)?) => {
        $unit
    };
}
#[cfg(test)]
macro_rules! fixture_arg {
    ($u:ident:u64,$x:ident:f32) => {
        $x.to_bits() as i32
    };
    ($u:ident:u64,$x:ident:$t:ident) => {
        $x as i32
    };
    ($($u:ident:u64)?) => {
        0
    };
}
#[cfg(test)]
macro_rules! fixture_value {
    (bool,$x:expr) => {
        $x != 0
    };
    (i32,$x:expr) => {
        $x as i32
    };
    (u32,$x:expr) => {
        $x
    };
    (f32,$x:expr) => {
        f32::from_bits($x)
    };
}

query_reads! {
    stored {
        GameTime game_time() -> u32 |w| game_time(w);
        MapSize map_size() -> i32 |w| w.map().map(|map|map.size() as i32);
        ActiveGoalKind active_goal_kind(object:u64) -> u32 |w| class_value(w, object, true, |u, _| u.active_goal_in(w).map_or(u32::MAX, |g| u32::from(g.0)));
        Id unit_id(object:u64) -> u32 |w| store::unit_of_in(w,object).map(|r|r.id);
        TileX tile_x(object:u64) -> i32 |w| store::unit_of_in(w,object).map(|r|r.tile_x);
        TileY tile_y(object:u64) -> i32 |w| store::unit_of_in(w,object).map(|r|r.tile_y);
        HitPoints hit_points(object:u64) -> i32 |w| store::unit_of_in(w,object).map(|r|r.hit_points);
        UnitType unit_type(object:u64) -> u32 |w| store::unit_of_in(w,object).map(|r|r.unit_type.unwrap_or(u32::MAX));
        Category category(object:u64) -> u32 |w| store::unit_of_in(w,object).map(|r|r.category);
        ClassFlags class_flags(object:u64) -> u32 |w| store::unit_of_in(w,object).map(|r|r.class_flags as u32);
        Built built(object:u64) -> bool |w| store::unit_of_in(w,object).map(|r|r.built!=0);
        Command command_type(object:u64) -> u32 |w| store::unit_of_in(w,object).map(|r|r.command);
        SearchTimer search_timer(object:u64) -> i32 |w| store::unit_of_in(w,object).map(|r|r.target_search_timer);
        Domains domains(object:u64) -> u32 |w| store::unit_of_in(w,object).map(|r|r.domains as u32);
        Container has_container(object:u64) -> bool |w| store::unit_of_in(w,object).map(|r|r.container!=0);
        GoalKind goal_kind(object:u64) -> u32 |w| store::unit_of_in(w,object).map(|r|r.goal_kind as u32);
        LandBuilding land_building(object:u64) -> bool |w| store::unit_of_in(w,object).map(|r|r.land_building!=0);
        ReloadTimer reload_timer(object:u64) -> i32 |w| store::unit_of_in(w,object).map(|r|r.reload_timer);
        ResourceAmount resource_amount(object:u64) -> i32 |w| store::unit_of_in(w,object).map(|r|r.resource_amount);
        Herd has_herd(object:u64) -> bool |w| store::unit_of_in(w,object).map(|r|r.herd!=0);
        CloakTimer cloak_timer(object:u64) -> u32 |w| store::unit_of_in(w,object).map(|r|r.cloak_timer);
        Crusader is_crusader(object:u64) -> bool |w| store::unit_of_in(w,object).map(|r|r.crusader!=0);
        Cloakable cloakable(object:u64) -> bool |w| store::unit_of_in(w,object).map(|r|r.cloakable!=0);
        Cloaked cloaked(object:u64) -> bool |w| store::unit_of_in(w,object).map(|r|r.cloaked!=0);
        MaxHitPoints max_hit_points(object:u64) -> i32 |w| Some(store::stats_of_in(w,store::unit_of_in(w,object)?.stats).map_or(0,|s|s.max_hit_points));
        StatsScale stats_scale(object:u64) -> f32 |w| Some(store::stats_of_in(w,store::unit_of_in(w,object)?.stats).map_or(0.0,|s|f32::from_bits(s.scale)));
        FireOverWalls fire_over_walls(object:u64) -> bool |w| Some(store::stats_of_in(w,store::unit_of_in(w,object)?.stats).is_some_and(|s|s.can_fire_over_walls!=0));
        Range range(object:u64) -> f32 |w| Some(store::stats_of_in(w,store::unit_of_in(w,object)?.stats).map_or(0.0,|s|f32::from_bits(s.range)));
        StatsMaxVelocity stats_max_velocity(object:u64) -> f32 |w| Some(store::stats_of_in(w,store::unit_of_in(w,object)?.stats).map_or(0.0,|s|f32::from_bits(s.max_velocity)));
        Attack attack_strength(object:u64) -> f32 |w| Some(store::stats_of_in(w,store::unit_of_in(w,object)?.stats).map_or(0.0,|s|f32::from_bits(s.attack)));
        ReloadTime reload_time(object:u64) -> i32 |w| Some(store::stats_of_in(w,store::unit_of_in(w,object)?.stats).map_or(0,|s|s.reload_time));
        Armor armor(object:u64, weapon:i32) -> f32 |w| Some(store::stats_of_in(w,store::unit_of_in(w,object)?.stats).map_or(0.0,|s|f32::from_bits(s.armor.get(weapon as usize).copied().unwrap_or(0))));
        PlayerId player_id(object:u64) -> u32 |w| store::player_of_in(w,object).map(|p|p.id);
        Enemy is_enemy(object:u64, player:u32) -> bool |w| store::player_of_in(w,object)?.enemies.get(player as usize).map(|&v|v!=0);
    }
    direct {
        Model has_model(object:u64) -> bool;
        Targetable class_targetable(object:u64, include_attacker:bool) -> bool;
        FiringHigh firing_high(object:u64) -> bool;
        Passable passable(object:u64) -> bool;
        UnitSet in_unit_set(object:u64, set:i32) -> bool;
        Scale model_scale(object:u64) -> f32;
        SidePart side_part(object:u64) -> bool;
        PathAttempts path_attempts(object:u64) -> u32;
        CanReachUnit can_reach_unit(object:u64) -> bool;
        AttackReachable attack_reachable(object:u64) -> bool;
        Ignored target_ignored(object:u64) -> bool;
        LineOfSight line_of_sight(object:u64) -> f32;
        Seen seen_by_attacker(object:u64) -> bool;
        DummyHead is_dummy_head(object:u64) -> bool;
        SpecialAttack special_attack(object:u64) -> bool;
        HealRange heal_range(object:u64) -> f32;
        ProjectileCategory projectile_category(object:u64) -> u32;
        CollisionRadius collision_radius(object:u64) -> f32;
        HitDistanceSquared hit_distance_squared(object:u64) -> f32;
        TagCount weapon_tag_count(object:u64) -> u32;
        WeaponTag weapon_tag(object:u64) -> u32;
        InRangeToHit in_range_to_hit(object:u64) -> bool;
        BallisticHit ballistic_hit(object:u64) -> bool;
        ContactRange in_contact_range(object:u64, distance_squared:f32) -> bool;
        AttackGoal has_attack_goal(object:u64) -> bool;
        ContactX contact_x(object:u64) -> f32;
        ContactY contact_y(object:u64) -> f32;
        ContactZ contact_z(object:u64) -> f32;
        TileSize tile_size(object:u64) -> i32;
        IgnoredCount ignored_count(object:u64) -> u32;
        ClassMaxVelocity class_max_velocity(object:u64) -> f32;
        DistanceSquared distance_squared(object:u64) -> f32;
        TargetsEnemies targets_enemies(object:u64) -> bool;
        MovesFreely moves_freely(object:u64) -> bool;
        GoalB1C goal_b1c(object:u64) -> bool;
        Ammunition ammunition(object:u64) -> u32;
        TurretParts turret_parts(object:u64) -> u32;
        HighTechTools high_tech_tools(object:u64) -> bool;
        SparksEffect sparks_effect(object:u64) -> bool;
        ResourceType resource_type(object:u64) -> u32;
        InnerSphere inner_sphere(object:u64) -> f32;
        ShootsHigh shoots_high(object:u64) -> bool;
        Tower is_tower(object:u64) -> bool;
        Waypoints waypoint_count(object:u64) -> u32;
    }
}

/// Unit-class fields are available only for a live EEUnit with a class.
/// Check the complex kind before reading a complex member.
fn class_value<T>(
    w: &crate::World,
    object: u64,
    complex: bool,
    f: impl FnOnce(crate::world::UnitView<'_>, crate::world::view::ClassView<'_>) -> T,
) -> Option<T> {
    let u = crate::world::UnitView::from_world_handle(w, object)?;
    if !u.is_unit() || (complex && !u.is_complex()) {
        return None;
    }
    let class = u.class_in(w)?;
    Some(f(u, class))
}

fn game_time(w: &crate::World) -> Option<u32> {
    Some(crate::world::WorldView::from_world(w)?.game_time() as u32)
}

#[cfg(test)]
mod tests {
    #[test]
    fn explicit_arena_supplies_class_without_registration() {
        let mut world = crate::World::new();
        let id = crate::ids::ClassId::new(1);
        let mut class = crate::world::UnitClass::new();
        class.fields.mMaxVelocity = 4.25;
        world.unit_classes_mut().insert(id, class);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.unit.mUnitClass = Some(id);
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        let (_, handle) = world.units_mut().insert(unit, false);
        assert_eq!(super::class_value(&world, handle, true, |_, c| c.unit_class().fields.mMaxVelocity), Some(4.25));
        assert!(super::class_value(&crate::World::new(), handle, true, |_, _| ()).is_none());
    }

    #[test]
    fn absent_world_has_no_class_or_clock() {
        let w = crate::World::new();
        assert_eq!(super::game_time(&w), None);
        assert_eq!(super::class_value(&w, 0x1000, true, |u, _| u.complex_fields().mIsFiringHigh), None);
    }
}

#[cfg(not(test))]
mod live {
    use super::EeCombatQueryHost;
    use crate::combat::cg_query::*;
    use crate::combat::world_views::{inspect_or_global, read_unit_for, stats_in};
    use crate::world::UnitView;
    type Host<'a> = EeCombatQueryHost<'a>;

    fn inspect<R>(h: &Host<'_>, f: impl FnOnce(&crate::World) -> R) -> R {
        inspect_or_global(h.owner, f)
    }

    // Copy the context handles before calling any nested query.
    fn source(h: &Host<'_>) -> Option<u64> {
        h.ctx.map(|ctx| ctx.borrow().unit)
    }
    pub(super) fn has_model(_: &Host<'_>, object: u64) -> bool {
        crate::units::host_fwd::unit_has_model(object)
    }

    pub(super) fn class_targetable(h: &Host<'_>, object: u64, include_attacker: bool) -> bool {
        let Some(unit) = source(h) else { return false };
        let class =
            inspect(h, |w| UnitView::from_world_handle(w, object)?.class_in(w).map(|c| c.handle())).unwrap_or(0);
        crate::units::uu_ffi::ee_units_uu_targetable(if include_attacker { unit } else { 0 }, class, 0) != 0
    }

    pub(super) fn firing_high(h: &Host<'_>, object: u64) -> bool {
        inspect(h, |w| super::class_value(w, object, true, |u, _| u.complex_fields().mIsFiringHigh)).unwrap_or_default()
    }

    pub(super) fn passable(h: &Host<'_>, object: u64) -> bool {
        source(h).is_some_and(|unit| crate::units::unit_calls::game::is_passable_by(object, unit))
    }

    pub(super) fn in_unit_set(h: &Host<'_>, object: u64, set: i32) -> bool {
        if h.ctx.is_none() {
            return false;
        }
        inspect(h, |w| {
            let cid = w.units().get_by_handle(object)?.unit.mUnitClass?;
            Some(crate::app::unit_sets::contains_in(w, set as u32 as usize, w.class(cid)?.fields.mUnitType))
        })
        .unwrap_or(false)
    }

    pub(super) fn model_scale(h: &Host<'_>, object: u64) -> f32 {
        inspect(h, |w| UnitView::from_world_handle(w, object).map_or(0., |u| u.model_scale_in(w)))
    }

    pub(super) fn side_part(h: &Host<'_>, object: u64) -> bool {
        crate::combat::cg_context::side_part_for(h.owner, object).unwrap_or(false)
    }

    pub(super) fn path_attempts(h: &Host<'_>, _object: u64) -> u32 {
        let Some(ctx) = h.ctx else { return 0 };
        let goal = ctx.borrow().goal;
        crate::units::goal_obj::goal_path_attempts(goal) as u32
    }

    pub(super) fn can_reach_unit(h: &Host<'_>, object: u64) -> bool {
        source(h).is_some_and(|unit| {
            crate::units::cu_small::reach(&mut crate::units::cu_body::game::Game::default(), unit, object, false)
        })
    }

    pub(super) fn attack_reachable(h: &Host<'_>, object: u64) -> bool {
        source(h).is_some_and(|unit| attack_reachable_from_zero_for(h.owner, unit, object))
    }

    pub(super) fn target_ignored(h: &Host<'_>, object: u64) -> bool {
        source(h).is_some_and(|unit| {
            crate::units::cu_small::is_target_ignored(
                &mut crate::units::cu_body::game::Game::default(),
                unit,
                object,
                true,
            )
        })
    }

    pub(super) fn line_of_sight(h: &Host<'_>, object: u64) -> f32 {
        inspect(h, |w| {
            let u = UnitView::from_world_handle(w, object)?;
            Some(stats_in(w, &u)?.upgrade().fields.mLineOfSight + u.sight())
        })
        .unwrap_or_default()
    }

    pub(super) fn seen_by_attacker(h: &Host<'_>, object: u64) -> bool {
        source(h).is_some_and(|unit| {
            let player =
                inspect(h, |w| UnitView::from_world_handle(w, unit)?.player_in(w).map(|p| p.handle())).unwrap_or(0);
            is_seen_by_for(h.owner, object, player, true)
        })
    }

    pub(super) fn is_dummy_head(_: &Host<'_>, object: u64) -> bool {
        object == 0 || crate::units::host_fwd::is_dummy_head(object)
    }

    pub(super) fn special_attack(h: &Host<'_>, object: u64) -> bool {
        inspect(h, |w| super::class_value(w, object, true, |u, _| u.complex_fields().mIsSpecialAttack))
            .unwrap_or_default()
    }

    pub(super) fn heal_range(h: &Host<'_>, object: u64) -> f32 {
        inspect(h, |w| super::class_value(w, object, false, |_, c| c.unit_class().fields.mHealRange))
            .unwrap_or_default()
    }

    pub(super) fn projectile_category(h: &Host<'_>, object: u64) -> u32 {
        inspect(h, |w| {
            let class = UnitView::from_world_handle(w, object)?.class_in(w)?;
            Some(class.links().mProjectileClass.and_then(|cid| w.class(cid)).map_or(u32::MAX, |k| k.fields.mCategory))
        })
        .unwrap_or(0)
    }

    pub(super) fn collision_radius(h: &Host<'_>, object: u64) -> f32 {
        inspect(h, |w| super::class_value(w, object, true, |u, _| u.complex_fields().mCollisionRadius))
            .unwrap_or_default()
    }

    pub(super) fn hit_distance_squared(h: &Host<'_>, object: u64) -> f32 {
        source(h).map_or(0., |unit| hit_distance_squared_for(h.owner, unit, object, (-10000., -10000.)))
    }

    pub(super) fn weapon_tag_count(_: &Host<'_>, object: u64) -> u32 {
        let model = crate::units::host_fwd::unit_model_state(object);
        let part = model.assets.graphics.part(model.handle, model.animation, crate::geom::graphic::Tags::Count);
        part.tag_count.unwrap_or(0) as u32
    }

    pub(super) fn weapon_tag(h: &Host<'_>, object: u64) -> u32 {
        inspect(h, |w| super::class_value(w, object, true, |u, _| u.complex_fields().mWeaponTagPoint))
            .unwrap_or_default()
    }

    pub(super) fn in_range_to_hit(h: &Host<'_>, object: u64) -> bool {
        source(h).is_some_and(|unit| {
            crate::combat::cg_context::with_stored_query_for(h.owner, unit, 0, |host| {
                crate::combat::leaves::in_range_to_hit(host, unit, object)
            })
        })
    }

    pub(super) fn ballistic_hit(h: &Host<'_>, object: u64) -> bool {
        source(h).is_some_and(|unit| crate::units::uu_body::game::can_ballistic_hit(unit, object))
    }

    pub(super) fn in_contact_range(h: &Host<'_>, object: u64, distance_squared: f32) -> bool {
        source(h).is_some_and(|unit| in_contact_range_for(h.owner, unit, object, distance_squared))
    }

    pub(super) fn has_attack_goal(h: &Host<'_>, object: u64) -> bool {
        inspect(h, |w| super::class_value(w, object, true, |u, _| u.goal_in(w).is_some_and(|g| g.0 == 2)))
            .unwrap_or_default()
    }

    pub(super) fn contact_x(h: &Host<'_>, object: u64) -> f32 {
        inspect(h, |w| UnitView::from_world_handle(w, object).map_or(0., |u| u.contact_location()[0]))
    }

    pub(super) fn contact_y(h: &Host<'_>, object: u64) -> f32 {
        inspect(h, |w| UnitView::from_world_handle(w, object).map_or(0., |u| u.contact_location()[1]))
    }

    pub(super) fn contact_z(h: &Host<'_>, object: u64) -> f32 {
        inspect(h, |w| UnitView::from_world_handle(w, object).map_or(0., |u| u.contact_location()[2]))
    }

    pub(super) fn tile_size(h: &Host<'_>, object: u64) -> i32 {
        inspect(h, |w| super::class_value(w, object, false, |_, c| c.tile_size() as i32)).unwrap_or_default()
    }

    pub(super) fn ignored_count(h: &Host<'_>, object: u64) -> u32 {
        read_unit_for(h.owner, object, |u| u.complex.mIgnoredTargets.len() as u32).unwrap_or(0)
    }

    pub(super) fn class_max_velocity(h: &Host<'_>, object: u64) -> f32 {
        inspect(h, |w| super::class_value(w, object, false, |_, c| c.unit_class().fields.mMaxVelocity))
            .unwrap_or_default()
    }

    pub(super) fn distance_squared(h: &Host<'_>, object: u64) -> f32 {
        let me = source(h).unwrap_or(0);
        let pair = inspect(h, |w| {
            let transform = |o| UnitView::from_world_handle(w, o).map(|u| u.transform_in(w));
            transform(me).zip(transform(object))
        });
        pair.map_or(0., |(a, b)| crate::units::u12a_small::game::cu_distance_squared(&a, &b))
    }

    pub(super) fn targets_enemies(h: &Host<'_>, object: u64) -> bool {
        read_unit_for(h.owner, object, |u| {
            crate::world::unit_fields::behavior_fields(u.complex.mBehavior).is_some_and(|b| b.mCanTargetEnemies)
        })
        .unwrap_or(false)
    }

    pub(super) fn moves_freely(h: &Host<'_>, object: u64) -> bool {
        crate::combat::cg_context::moves_freely_for(h.owner, object).unwrap_or(false)
    }

    pub(super) fn goal_b1c(h: &Host<'_>, object: u64) -> bool {
        inspect(h, |w| {
            UnitView::from_world_handle(w, object)
                .is_some_and(|u| crate::units::goal_obj::goal_b1c_in(w, u.goal_handle()))
        })
    }

    pub(super) fn ammunition(h: &Host<'_>, object: u64) -> u32 {
        inspect(h, |w| super::class_value(w, object, true, |u, _| u.complex_fields().mAmmunition)).unwrap_or_default()
    }

    pub(super) fn turret_parts(_: &Host<'_>, object: u64) -> u32 {
        let model = crate::units::host_fwd::unit_model_state(object);
        model.assets.graphics.turret_count(model.handle) as u32
    }

    pub(super) fn high_tech_tools(_: &Host<'_>, object: u64) -> bool {
        let epoch = crate::units::host_fwd::unit_epoch(object);
        crate::units::host_fwd::epoch_high_tech_tools(epoch)
    }

    pub(super) fn sparks_effect(h: &Host<'_>, object: u64) -> bool {
        inspect(h, |w| {
            UnitView::from_world_handle(w, object)
                .and_then(|u| u.class_in(w))
                .is_some_and(|k| !k.links().mImpactSparksEffect.is_null())
        })
    }

    pub(super) fn resource_type(h: &Host<'_>, object: u64) -> u32 {
        inspect(h, |w| super::class_value(w, object, false, |u, _| u.resource_type() as u32)).unwrap_or_default()
    }

    pub(super) fn inner_sphere(h: &Host<'_>, object: u64) -> f32 {
        inspect(h, |w| super::class_value(w, object, false, |_, c| c.unit_class().fields.mInnerCollisionSphere))
            .unwrap_or_default()
    }

    pub(super) fn shoots_high(h: &Host<'_>, object: u64) -> bool {
        inspect(h, |w| super::class_value(w, object, false, |_, c| c.unit_class().fields.mShootsHigh))
            .unwrap_or_default()
    }

    pub(super) fn is_tower(h: &Host<'_>, object: u64) -> bool {
        inspect(h, |w| super::class_value(w, object, false, |_, c| c.unit_class().fields.mIsTower)).unwrap_or_default()
    }

    pub(super) fn waypoint_count(h: &Host<'_>, object: u64) -> u32 {
        if h.ctx.is_none() {
            return 0;
        }
        read_unit_for(h.owner, object, |u| u.waypoints.as_deref().map_or(0, |w| w.len() as u32)).unwrap_or(0)
    }

    pub(super) fn lead_speeds(h: &Host<'_>, attacker: u64, target: u64) -> (f32, f32) {
        inspect(h, |world| {
            let speed = |handle| {
                world
                    .units()
                    .get_by_handle(handle)
                    .map_or(0., |unit| crate::units::pm_flight::rates_in(world, unit).linear.max)
            };
            (speed(attacker), speed(target))
        })
    }
}
