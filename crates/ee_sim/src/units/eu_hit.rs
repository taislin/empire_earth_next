//! EEUnit::TakeHit. Record borrows end before actions, AI notifications or
//! effects can re-enter combat. Each hit owns its captured formula result.

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Hit {
    attacker: u64,
    damage: i32,
    player: u32,
    mode: i64,
}

#[derive(Default, Clone, Copy)]
struct Defense {
    complex: bool,
    previous: u64,
    visual_only: bool,
    points: i32,
}

#[derive(Default, Clone, Copy)]
struct Loss {
    category: u32,
    complex_category: u32,
    owner: u32,
    first: u32,
    credited_player: u64,
}

const RESOURCE: u32 = 1;
const GATE: u32 = 0x19;
const CP_ICBM: u32 = 0x2ee;

pub(super) fn event_origin(here: (i32, i32), source: Option<(i32, i32)>) -> (i32, i32) {
    source.filter(|&(x, y)| x >= 0 && y >= 0).unwrap_or(here)
}

impl Defense {
    fn uses_modifiers(&self, hit: Hit) -> bool {
        self.complex && self.previous == 0 && self.points > 0 && !self.visual_only && hit.mode != 2
    }
}

trait Combatant {
    type Panel;
    fn defense(&mut self, hit: Hit) -> (Defense, i32);
    fn forward(&mut self, previous: u64, hit: Hit);
    fn enemy_target(&self, attacker: u64) -> Option<u64>;
    fn remember_attacker(&mut self, target: u64) -> bool;
    fn calculate(&mut self, points: i32, damage: i32) -> crate::combat::EeCombatHitPointsOut;
    fn badly_hurt(&mut self);
    fn damage_taken(&mut self, player: u32, damage: i32);
    fn dealt(&mut self, player: u32, damage: i32);
    fn attack_event(&mut self, attacker: u64);
    fn damage_effect(&mut self, points: i32);
    fn impact(&mut self, sparks: bool);
    fn store_points(&mut self, points: i32, reset_timers: bool);
    fn loss(&self, attacker: u32) -> Loss;
    fn record_loss(&mut self, handle: u64, series: i32);
    fn kill(&mut self);
    type Explosion;
    fn kind(&self) -> (u32, Self::Explosion);
    fn explode(&mut self, target: Self::Explosion);
    fn current(&self) -> bool;
    fn resource(&self) -> bool;
    fn selected_panel(&self) -> Option<Self::Panel>;
    fn ping(&mut self);
    fn refresh_selection(&mut self, panel: Self::Panel);
}

fn take_hit(h: &mut impl Combatant, hit: Hit) {
    let (Defense { complex, previous, visual_only, points }, damage) = h.defense(hit);
    if previous != 0 {
        h.forward(previous, hit);
        return;
    }
    if points <= 0 {
        return;
    }
    if visual_only {
        h.impact(true);
        return;
    }
    let tracers =
        complex && hit.attacker != 0 && h.enemy_target(hit.attacker).is_some_and(|target| h.remember_attacker(target));
    let result = h.calculate(points, damage);
    if result.badly_hurt != 0 {
        h.badly_hurt()
    }
    let points = result.hit_points;
    h.damage_taken(hit.player, damage);
    if hit.player > 0 {
        h.dealt(hit.player, damage)
    }
    h.attack_event(hit.attacker);
    if points > 0 {
        h.damage_effect(points);
        h.impact(!tracers);
        h.store_points(points, complex);
    } else {
        let loss = h.loss(hit.player);
        if matches!(loss.category, 0 | RESOURCE) {
            h.store_points(0, false)
        } else {
            if complex && loss.owner != loss.first && loss.owner != hit.player {
                let buildings = matches!(loss.complex_category, 2 | 0x13 | GATE | 0x18);
                h.record_loss(loss.credited_player, if buildings { 2 } else { 3 });
            }
            h.kill();
            h.store_points(points, false);
            let (kind, target) = h.kind();
            if kind == CP_ICBM && points == 0 {
                h.explode(target)
            }
        }
    }
    if h.current() && !h.resource() {
        h.ping()
    }
    if complex {
        if let Some(panel) = h.selected_panel() {
            h.refresh_selection(panel)
        }
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::{
        cu_fwd_view::{self as fwd, LiveUnit},
        cu_view::UnitEdit,
        eu_more, host_fwd, rec,
    };
    use std::ffi::c_void;

    fn gate_effect(provider: crate::world::effects::Provider, unit: u64, carrier: bool) {
        let (target, fx) = rec::with_unit_and_class(unit, |w, u, cls| {
            let fx = cls.map_or(0, |c| c.links.mDamageEffect.raw() as u64);
            let target = u.unit.mComplexUnit.and_then(|id| w.units().get(id)).map_or(0, |head| {
                let tail = host_fwd::linked_tail_in(w, head);
                if carrier {
                    w.units().handle_of_opt(tail.complex.mPreviousPart)
                } else {
                    tail.as_handle()
                }
            });
            (target, fx)
        })
        .unwrap_or_default();
        host_fwd::create_unit_effect(provider, target, fx, false);
    }

    fn react_if_idle(unit: u64) {
        const IDLE: u32 = 5000;
        const UNDER_ATTACK: i32 = 2018;
        let reaction = rec::with_unit_and_class(unit, |w, u, _| {
            let cx = w.units().get(u.unit.mComplexUnit?)?;
            let action = crate::ids::ActionHandle::opt_u64(cx.complex.mCommand);
            if crate::units::script::action_kind_in(&w.scripts, action) != Some(IDLE) {
                return None;
            }
            Some(crate::units::script::class_action(w, w.class(cx.unit.mUnitClass?)?, UNDER_ATTACK))
        })
        .flatten();
        if reaction.unwrap_or(0) == 0 {
            return;
        }
        crate::units::cu_body::start_action(
            &mut crate::units::cu_body::game::Game::default(),
            rec::complex_handle(unit),
            i64::from(UNDER_ATTACK),
        );
        let complex = rec::complex_handle(unit);
        crate::units::uck_kinds::game::action_changed(rec::unit_class_handle(complex), complex);
    }

    impl Combatant for LiveUnit {
        type Panel = std::sync::Arc<crate::world::game_hooks::SharedWorld>;
        fn defense(&mut self, hit: Hit) -> (Defense, i32) {
            use std::ops::ControlFlow::{Break, Continue};
            let mut pass = crate::tech::area_records::ModifierPass::damage(hit.damage);
            let mut target = self.0;
            let mut defense = Defense::default();
            let mut trace = None;
            let (positive, negative) = loop {
                // Only the first read follows the hit part to its complex unit.
                // A graphic can change the list, so resume on the original
                // complex unit while keeping the hit's initial defenses.
                let step = rec::with_unit_and_class(target, |world, u, _| {
                    let unit = if trace.is_none() {
                        let cx = u.unit.mComplexUnit.and_then(|id| world.units().get(id));
                        let cinematic =
                            crate::world::WorldView::from_world(world).is_some_and(|v| v.fields().get().mInCinematic);
                        let disabled = cx.is_some_and(|x| {
                            x.complex.mIsDisabled && !matches!(x.complex.mDisabledReason, 0x1a | 0x1c)
                        });
                        defense = Defense {
                            complex: cx.is_some(),
                            previous: world.units().handle_of_opt(cx.and_then(|x| x.complex.mPreviousPart)),
                            visual_only: cinematic || disabled,
                            points: u.unit.mHitPoints,
                        };
                        if !defense.uses_modifiers(hit) {
                            return None;
                        }
                        let unit = cx?;
                        target = unit.as_handle();
                        trace = Some(crate::combat::captured::FormulaTrace::for_session(&world.shared));
                        unit
                    } else {
                        u
                    };
                    if let Some(graphic) = pass.advance(world, unit) {
                        return Some(Continue(graphic));
                    }
                    // A graphic may have replaced the original target's complex link.
                    Some(Break(
                        rec::UnitKey::ComplexOf(self.0)
                            .resolve(world)
                            .map(|(_, current)| (current.complex.mPositiveMorale, current.complex.mNegativeMorale))
                            .unwrap_or_default(),
                    ))
                })
                .flatten();
                match step {
                    None => return (defense, hit.damage),
                    Some(Continue(graphic)) => graphic.show(),
                    Some(Break(morale)) => break morale,
                }
            };
            let rules = &crate::tech::civ::rules().combat;
            let damage = trace.expect("damage pass visited its target").morale(&crate::combat::EeCombatMoraleIn {
                value: pass.value,
                positive,
                negative,
                positive_share: rules.positive_morale,
                negative_share: rules.negative_morale,
            });
            (defense, damage)
        }
        fn forward(&mut self, previous: u64, hit: Hit) {
            take_hit(&mut LiveUnit(previous), hit)
        }
        fn enemy_target(&self, attacker: u64) -> Option<u64> {
            let owner = rec::with_unit_and_class(self.0, |w, u, _| {
                let other = rec::unit_in(w, attacker)?;
                other.rts.mTileNode?;
                let mine = w.player(u.rts.mPlayer?)?;
                let theirs = w.player(other.rts.mPlayer?)?;
                if std::ptr::eq(mine, theirs) || mine.saved.mEnemies[theirs.raw_id() as usize] == 0 {
                    return None;
                }
                Some(w.units().handle_of_opt(
                    other.unit.mComplexUnit.and_then(|id| w.units().get(id)).and_then(|cx| cx.complex.mOwner),
                ))
            })??;
            let candidate = if owner == 0 { attacker } else { owner };
            if crate::units::uu_ffi::ee_units_uu_targetable(self.0, rec::unit_class_handle(candidate), 0) == 0 {
                return None;
            }
            let target = if owner == 0 { rec::complex_handle(attacker) } else { owner };
            (target != 0).then_some(target)
        }
        fn remember_attacker(&mut self, target: u64) -> bool {
            eu_more::set_last_attacker(&mut eu_more::game::Game, rec::complex_handle(self.0), target);
            react_if_idle(self.0);
            rec::with_unit_and_class(target, |w, _, cls| {
                cls.and_then(|c| w.shared.graphic_effects.active_fields(c.links.mShotEffect.raw() as u64))
                    .is_some_and(|f| f.mKind as i64 == crate::game_ids::EEEffectKind::kEffect3DTracers as i64)
            })
            .unwrap_or(false)
        }
        fn calculate(&mut self, hit_points: i32, damage: i32) -> crate::combat::EeCombatHitPointsOut {
            use crate::units::cu_records::{Query, RecordQuery};
            let (max_hit_points, trace) = (crate::units::unit_queries::UnitQueries { unit: self.0, class: 0 })
                .inspect_target(|t| {
                    (
                        Query::MaxHitPoints.resolve(t.world, self.0) as i32,
                        crate::combat::captured::FormulaTrace::for_session(&t.world.shared),
                    )
                });
            trace.hit_points(&crate::combat::EeCombatHitPointsIn { hit_points, damage, max_hit_points })
        }
        fn badly_hurt(&mut self) {
            use crate::units::ucx_transports::UnloadPassengers;
            if let Some(unload) = rec::with_unit_and_class(self.0, UnloadPassengers::read).flatten() {
                unload.run(&mut crate::units::uc_body::game::Game::default());
            }
        }
        fn damage_taken(&mut self, player: u32, damage: i32) {
            crate::units::player_kind::damage_taken(fwd::owner(self.0), player as i32, damage, self.0);
        }
        fn dealt(&mut self, player: u32, damage: i32) {
            let Some(pid) = u8::try_from(player).ok().and_then(crate::ids::PlayerId::new) else { return };
            crate::ai::units_bind::on_dealt(pid, damage, self.0);
        }
        fn attack_event(&mut self, attacker: u64) {
            crate::units::player_events::UnitAlert::Attack(attacker).post(self.0);
        }
        fn damage_effect(&mut self, points: i32) {
            let Some((provider, effect, gate, input, trace)) = rec::with_unit_and_class(self.0, |w, u, c| {
                let class = c?;
                let effect = class.links.mDamageEffect.raw() as u64;
                if effect == 0
                    || u.rts.mTileNode.is_some()
                        && !u.unit.mComplexUnit.and_then(|id| w.units().get(id)).is_some_and(|cx| cx.complex.mIsBuilt)
                {
                    return None;
                }
                let stats = crate::ids::StatsHandle::opt_u64(u.unit.mStats);
                let input = crate::combat::EeCombatDamageEffectIn {
                    old_hit_points: u.unit.mHitPoints,
                    hit_points: points,
                    max_hit_points: w.upgrade(stats).map_or(0, |s| s.fields.mMaxHitPoints),
                    threshold: w.shared.graphic_effects.active_fields(effect).unwrap_or_default().mParam2,
                };
                Some((
                    w.shared.effects,
                    effect,
                    class.fields.mCategory == GATE,
                    input,
                    crate::combat::captured::FormulaTrace::for_session(&w.shared),
                ))
            })
            .flatten() else {
                return;
            };
            if trace.damage_effect(&input) == 0 {
                return;
            }
            if gate {
                gate_effect(provider, self.0, false);
                gate_effect(provider, self.0, true)
            } else {
                host_fwd::create_unit_effect(provider, self.0, effect, false);
            }
        }
        fn impact(&mut self, sparks: bool) {
            if let Some((provider, effect)) = rec::with_unit_and_class(self.0, |w, _, c| {
                let c = c?;
                let effect = if sparks && !c.links.mImpactSparksEffect.is_null() {
                    c.links.mImpactSparksEffect
                } else {
                    c.links.mImpactBloodEffect
                };
                (!effect.is_null()).then_some((w.shared.effects, effect))
            })
            .flatten()
            {
                host_fwd::create_unit_effect(provider, self.0, effect.raw() as u64, false);
            }
        }
        fn store_points(&mut self, points: i32, reset_timers: bool) {
            use crate::units::eu_more::{Game, UnitRecords};
            let edit = if reset_timers { UnitEdit::SurvivedHit(points) } else { UnitEdit::HitPoints(points) };
            Game.records(|w| edit.apply_in(w, self.0));
        }
        fn loss(&self, attacker: u32) -> Loss {
            rec::with_unit_and_class(self.0, |w, u, c| {
                let cx = u.unit.mComplexUnit.and_then(|id| w.units().get(id));
                let credited_player = u8::try_from(attacker).ok().and_then(crate::ids::PlayerId::new);
                Loss {
                    credited_player: rec::player_handle_in(w, credited_player),
                    category: c.map_or(0, |c| c.fields.mCategory),
                    complex_category: cx.and_then(|cx| w.class(cx.unit.mUnitClass?)).map_or(0, |c| c.fields.mCategory),
                    owner: u.rts.mPlayer.and_then(|id| w.player(id)).map_or(0, |p| p.rts.mPlayerID),
                    first: crate::ids::PlayerId::new(0).and_then(|id| w.player(id)).map_or(0, |p| p.rts.mPlayerID),
                }
            })
            .unwrap_or_default()
        }
        fn record_loss(&mut self, handle: u64, series: i32) {
            if handle != 0 {
                crate::units::player_stats::series(handle, series).raise(1);
            }
        }
        fn kill(&mut self) {
            if fwd::mark_dying_is_complex(self.0) {
                crate::units::cu_body::kill(
                    &mut crate::units::cu_body::game::Game::default(),
                    self.0,
                    true,
                    false,
                    false,
                );
            } else {
                crate::units::eu_body::game::kill(self.0, true, false, false)
            }
        }
        type Explosion = crate::units::uu_cases::Attachment;
        fn kind(&self) -> (u32, Self::Explosion) {
            crate::units::player_units::UnitQuery::Unit(self.0)
                .read(|world, unit| {
                    let kind = world
                        .units()
                        .get_by_handle(unit)
                        .and_then(|u| u.unit.mUnitClass)
                        .and_then(|id| world.class(id))
                        .map_or(0, |c| c.fields.mUnitType);
                    (kind, Self::Explosion::capture(world, unit))
                })
                .expect("damage requires an installed simulation")
        }
        fn explode(&mut self, target: Self::Explosion) {
            target.create(crate::game_ids::EEGraphicEffectID::kGraphicEffectAircraftExplosion, false);
        }
        fn current(&self) -> bool {
            LiveUnit::current(self)
        }
        fn selected_panel(&self) -> Option<Self::Panel> {
            self.selected_owner(false)
        }
        fn resource(&self) -> bool {
            rec::with_unit_class(self.0, |_, c| c.fields.mCategory == RESOURCE).unwrap_or(false)
        }
        fn ping(&mut self) {
            let (pt, owner) = crate::units::player_units::UnitQuery::Unit(self.0)
                .read(|world, unit| {
                    let pt = world
                        .units()
                        .get_by_handle(unit)
                        .map(|u| [u.rts.mTileX as f32, u.rts.mTileY as f32])
                        .unwrap_or_default();
                    (pt, world.shared.clone())
                })
                .expect("unit damage requires an installed simulation");
            owner.minimap.ping(pt);
        }
        fn refresh_selection(&mut self, panel: Self::Panel) {
            host_fwd::post_424(&panel);
        }
    }
    pub(crate) fn run_take_hit((unit, attacker): (u64, u64), damage: i64, player: u32, mode: i64) {
        take_hit(&mut LiveUnit(unit), Hit { attacker, damage: damage as i32, player, mode });
    }
    pub fn ee_units_eu_take_hit(unit: *mut c_void, attacker: *mut c_void, damage: i64, player: u32, mode: i64) {
        run_take_hit((unit as usize as u64, attacker as usize as u64), damage, player, mode);
    }
}

#[cfg(test)]
#[path = "eu_hit_tests.rs"]
mod tests;
