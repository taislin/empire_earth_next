//! Short-lived record borrows for combat, with owned effect requests sent after reads finish.
#[cfg(not(test))]
use crate::world::effects::{EffectPlace, EffectRequest};
use crate::world::game_hooks::GameWorld;
use crate::world::view::UnitView;
#[cfg(not(test))]
use ee_base::math::types::Ge3DPoint;

/// Shared read access to the simulation [`crate::World`] at a `combat` boundary.
pub(crate) fn read_world<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    crate::scenario::world_views::read_world(f)
}

/// Exclusive write access to the simulation [`crate::World`] at a `combat` boundary.
pub(crate) fn write_world<R>(f: impl FnOnce(&mut crate::World) -> R) -> R {
    crate::scenario::world_views::write_world(f)
}

pub(crate) fn inspect_or_global<R>(owner: Option<&dyn GameWorld>, f: impl FnOnce(&crate::World) -> R) -> R {
    match owner {
        Some(owner) => owner.inspect(f),
        None => read_world(f),
    }
}

pub(crate) fn update_or_global<R>(owner: Option<&dyn GameWorld>, f: impl FnOnce(&mut crate::World) -> R) -> R {
    match owner {
        Some(owner) => owner.update(f),
        None => write_world(f),
    }
}

/// Resolves a unit handle to its typed [`crate::ids::UnitId`] against `w`.
pub(crate) fn unit_id_in(w: &crate::World, handle: u64) -> Option<crate::ids::UnitId> {
    crate::scenario::world_views::unit_id_in(w, handle)
}

/// Resolve a unit's current upgrade in the same world, including after a class change.
pub(crate) fn stats_in<'w>(w: &'w crate::World, u: &UnitView<'_>) -> Option<crate::world::view::StatsView<'w>> {
    let h = crate::ids::StatsHandle::opt_u64(u.unit_fields().mStats);
    crate::world::view::StatsView::from_world_handle(w, h)
}

pub(crate) fn read_unit_for<R>(
    owner: Option<&dyn GameWorld>,
    handle: u64,
    f: impl FnOnce(&crate::world::Unit) -> R,
) -> Option<R> {
    inspect_or_global(owner, |w| unit_id_in(w, handle).and_then(|id| w.units().get(id)).map(f))
}

pub(crate) fn write_unit_for<R>(
    owner: Option<&dyn GameWorld>,
    handle: u64,
    f: impl FnOnce(&mut crate::world::Unit) -> R,
) -> Option<R> {
    update_or_global(owner, |w| unit_id_in(w, handle).and_then(|id| w.units_mut().get_mut(id)).map(f))
}

#[cfg(not(test))]
pub(crate) fn read_class_for<R>(
    owner: Option<&dyn GameWorld>,
    handle: u64,
    f: impl FnOnce(&crate::world::UnitClass) -> R,
) -> Option<R> {
    inspect_or_global(owner, |w| w.unit_classes().by_handle(handle).map(f))
}

pub(crate) fn read_player_for<R>(
    owner: Option<&dyn GameWorld>,
    handle: u64,
    f: impl FnOnce(&crate::world::Player) -> R,
) -> Option<R> {
    if handle == 0 {
        return None;
    }
    inspect_or_global(owner, |w| w.player_id_of_addr(handle as usize).and_then(|id| w.player(id)).map(f))
}

/// `EE_COMBAT_XA_APPLY_HIT`, `EE_COMBAT_XA_AREA_DAMAGE` (ee/EECombatGoals.h)
#[cfg(not(test))]
const XA_APPLY_HIT: u32 = 3;
#[cfg(not(test))]
pub(super) fn last_attacker(owner: Option<&dyn GameWorld>, unit: u64) -> u64 {
    inspect_or_global(owner, |w| {
        UnitView::from_world_handle(w, unit)
            .and_then(|u| u.last_attacker_id())
            .and_then(|id| w.units().handle_of(id))
            .unwrap_or(0)
    })
}
#[cfg(not(test))]
pub(super) fn release_attacker(owner: Option<&dyn GameWorld>, unit: u64) {
    let previous = inspect_or_global(owner, |w| {
        w.units().get_by_handle(unit)?.complex.mLastAttacker.map(|id| w.units().handle_of(id).unwrap_or(0))
    });
    if let Some(previous) = previous {
        crate::units::cu_fwd_view::unit_dereference(previous);
    }
    write_unit_for(owner, unit, |u| u.complex.mLastAttacker = None);
}
#[cfg(not(test))]
pub(super) fn capture_hit(owner: Option<&dyn GameWorld>, unit: u64, target: u64) {
    x_action(owner, XA_APPLY_HIT, (unit, target), 0);
}
const XA_AREA_DAMAGE: u32 = 4;

/// TEST ONLY: the area damage's records: CBAD (the attacker, the centre, the radius, the victims) and CBXA (the
/// victims' FNV-1a 32 of id, hit points and resource amount after the hits).
pub(super) struct AreaSnapshot {
    victims: Vec<[u32; 3]>,
    attacker_id: u32,
    target_id: i32,
}

impl AreaSnapshot {
    pub(super) fn read(w: &crate::World, object: u64, other: u64, victim_handles: &[u64]) -> Self {
        let victims: Vec<_> = victim_handles
            .iter()
            .map(|&h| {
                let v = UnitView::from_world_handle(w, h).expect("a live victim");
                [v.id(), v.hit_points() as u32, v.resource_amount() as u32]
            })
            .collect();
        let attacker = UnitView::from_world_handle(w, object).expect("a live attacker");
        let target = UnitView::from_world_handle(w, other).filter(|u| u.complex_unit_handle_in(w) != 0);
        Self { victims, attacker_id: attacker.id(), target_id: target.map_or(-1, |u| u.id() as i32) }
    }

    pub(super) fn commit(
        self,
        world_owner: Option<&dyn GameWorld>,
        owner: std::sync::Arc<crate::app::capture::Recording>,
        units: [u64; 2],
        tile: [i32; 2],
        radius: f32,
        friendly: bool,
    ) {
        let Self { victims, attacker_id, target_id } = self;
        let mut r = crate::app::capture_record::Record::for_recording(u32::from_le_bytes(*b"CBAD"), owner);
        r.i32(attacker_id as i32);
        r.i32(tile[0]);
        r.i32(tile[1]);
        r.f32(radius);
        r.i32(i32::from(friendly));
        r.i32(target_id);
        r.i32(victims.len() as i32);
        for v in &victims {
            r.i32(v[0] as i32);
        }
        r.commit();
        let mut hash: u32 = 0x811c_9dc5;
        for v in &victims {
            for w in v {
                for b in w.to_le_bytes() {
                    hash = (hash ^ u32::from(b)).wrapping_mul(0x0100_0193);
                }
            }
        }
        x_action(world_owner, XA_AREA_DAMAGE, (units[0], units[1]), hash);
    }
}

/// `EECombatCaptureXAction` (capture_units.rs; the game's only).
fn x_action(world_owner: Option<&dyn GameWorld>, func: u32, (unit, target): (u64, u64), before: u32) {
    #[cfg(not(test))]
    {
        use crate::combat::capture_units::game::{capture_x_action_for, XActionCapture};
        capture_x_action_for(world_owner, XActionCapture { func, unit, target, before });
    }
    #[cfg(test)]
    let _ = (world_owner, func, unit, target, before);
}

#[cfg(not(test))]
pub(super) fn unit_sparks(owner: Option<&dyn GameWorld>, unit: u64) {
    const CLASS_EFFECT_IMPACT_SPARKS: usize = 9;
    let Some((effects, graphic_effect)) = inspect_or_global(owner, |w| {
        Some((
            w.shared.effects,
            UnitView::from_world_handle(w, unit)?.class_in(w)?.effect_handle(CLASS_EFFECT_IMPACT_SPARKS),
        ))
    }) else {
        return;
    };
    effects.create(&EffectRequest {
        graphic_effect,
        place: EffectPlace::Unit { unit, keeps_unit: false, tag_point: 0, goal_index: 0 },
    });
}

#[cfg(not(test))]
pub(super) fn terrain_sparks(owner: Option<&dyn GameWorld>, [x, y]: [i32; 2]) {
    const GRAPHIC_EFFECT_IMPACT_SPARKS: u32 = 0xf;
    let Some((effects, height, graphic_effect)) = inspect_or_global(owner, |w| {
        let height = w.map()?.tile(i64::from(x), i64::from(y))?.height();
        Some((w.shared.effects, height, w.shared.graphic_effects.get(GRAPHIC_EFFECT_IMPACT_SPARKS) as u64))
    }) else {
        return;
    };
    let at = Ge3DPoint { x: x as f32 + 0.5, y: y as f32 + 0.5, z: height };
    effects.create(&EffectRequest { graphic_effect, place: EffectPlace::Placed { at } });
}

#[cfg(not(test))]
pub(super) fn special_effect(owner: Option<&dyn GameWorld>, class: u64, from: u64, to: u64) {
    const CLASS_EFFECT_SPECIAL_ATTACK: usize = 18;
    let Some((effects, graphic_effect)) = inspect_or_global(owner, |w| {
        Some((w.shared.effects, w.unit_classes().by_handle(class)?.effect_handle(CLASS_EFFECT_SPECIAL_ATTACK)))
    }) else {
        return;
    };
    effects.create(&EffectRequest { graphic_effect, place: EffectPlace::BetweenUnits { from, to } });
}

#[cfg(not(test))]
pub(super) fn flash(owner: Option<&dyn GameWorld>, class: u64, unit: u64) {
    const CLASS_EFFECT_MUZZLE_FLASH: usize = 6;
    let Some((effects, graphic_effect)) = inspect_or_global(owner, |w| {
        Some((w.shared.effects, w.unit_classes().by_handle(class)?.effect_handle(CLASS_EFFECT_MUZZLE_FLASH)))
    }) else {
        return;
    };
    effects.create(&EffectRequest {
        graphic_effect,
        place: EffectPlace::Unit { unit, keeps_unit: false, tag_point: 0, goal_index: 0 },
    });
}

#[cfg(not(test))]
pub(super) fn shot_effect(owner: Option<&dyn GameWorld>, class: u64, unit: u64, target: u64, [x, y, z]: [f32; 3]) {
    const CLASS_EFFECT_SHOT: usize = 20;
    let Some((effects, graphic_effect, place)) = inspect_or_global(owner, |world| {
        let class = world.unit_classes().by_handle(class);
        let (graphic, place) = if target == 0 {
            let effect = class.map_or(0, |c| c.links.mShotEffect.raw() as u64);
            (effect, EffectPlace::UnitToPoint { unit, at: Ge3DPoint { x, y, z }, goal_index: 0 })
        } else {
            (class?.effect_handle(CLASS_EFFECT_SHOT), EffectPlace::BetweenUnits { from: unit, to: target })
        };
        Some((world.shared.effects, graphic, place))
    }) else {
        return;
    };
    effects.create(&EffectRequest { graphic_effect, place });
}
