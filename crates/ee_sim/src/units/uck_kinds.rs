//! Choose the most specific unit class behavior before invoking any simulation callbacks.
use crate::units::{actions::ActionSequence, kinds::*, update::UpdateSequence};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Action {
    Sequence(ActionSequence),
    Missile,
    Projectile,
}
fn action_for(k: u64) -> Action {
    if k & EE_CLASS_KIND_AIR_ANIMAL != 0 {
        Action::Sequence(ActionSequence::AirAnimal)
    } else if k & EE_CLASS_KIND_AIRPLANE != 0 {
        Action::Sequence(ActionSequence::Airplane)
    } else if k & EE_CLASS_KIND_BUILDING_PRIEST != 0 {
        Action::Sequence(ActionSequence::BuildingPriest)
    } else if k & EE_CLASS_KIND_GATE != 0 {
        Action::Sequence(ActionSequence::Gate)
    } else if k & EE_CLASS_KIND_HELICOPTER_PRIEST != 0 {
        Action::Sequence(ActionSequence::HelicopterPriest)
    } else if k & EE_CLASS_KIND_HELICOPTER_TRANSPORT != 0 {
        Action::Sequence(ActionSequence::HelicopterTransport)
    } else if k & EE_CLASS_KIND_MINING_BUILDING != 0 {
        Action::Sequence(ActionSequence::MiningBuilding)
    } else if k & EE_CLASS_KIND_PLANET_SPACESHIP != 0 {
        Action::Sequence(ActionSequence::PlanetSpaceship)
    } else if k & EE_CLASS_KIND_BASIC_CITIZEN != 0 {
        Action::Sequence(ActionSequence::Citizen)
    } else if k & EE_CLASS_KIND_BASIC_PRIEST != 0 {
        Action::Sequence(ActionSequence::BasicPriest)
    } else if k & EE_CLASS_KIND_BUILDING != 0 {
        Action::Sequence(ActionSequence::Building)
    } else if k & EE_CLASS_KIND_HELICOPTER != 0 {
        Action::Sequence(ActionSequence::Helicopter)
    } else if k & EE_CLASS_KIND_LAND != 0 {
        Action::Sequence(ActionSequence::Land)
    } else if k & EE_CLASS_KIND_LANDABLE != 0 {
        Action::Sequence(ActionSequence::Landable)
    } else if k & EE_CLASS_KIND_MISSILE != 0 {
        Action::Missile
    } else if k & EE_CLASS_KIND_NAVAL != 0 {
        Action::Sequence(ActionSequence::Naval)
    } else if k & EE_CLASS_KIND_PROJECTILE != 0 {
        Action::Projectile
    } else if k & EE_CLASS_KIND_SPACESHIP != 0 {
        Action::Sequence(ActionSequence::Spaceship)
    } else if k & EE_CLASS_KIND_SUBMERGED_NAVAL != 0 {
        Action::Sequence(ActionSequence::SubmergedNaval)
    } else {
        Action::Sequence(ActionSequence::Base)
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Update {
    Sequence(UpdateSequence),
    Bomb,
    Priest,
    Torpedo,
    Citizen,
    Missile,
    Projectile,
    None,
}
fn update_for(k: u64) -> Update {
    if k & EE_CLASS_KIND_AIR_ANIMAL != 0 {
        Update::Sequence(UpdateSequence::AirAnimal)
    } else if k & EE_CLASS_KIND_FORTRESS != 0 {
        Update::Sequence(UpdateSequence::Fortress)
    } else if k & EE_CLASS_KIND_BOMB != 0 {
        Update::Bomb
    } else if k & EE_CLASS_KIND_BUILDING_PRIEST != 0 {
        Update::Priest
    } else if k & EE_CLASS_KIND_GATE != 0 {
        Update::Sequence(UpdateSequence::Gate)
    } else if k & EE_CLASS_KIND_HELICOPTER_TRANSPORT != 0 {
        Update::Sequence(UpdateSequence::HelicopterTransport)
    } else if k & EE_CLASS_KIND_LAND_CITIZEN != 0 {
        Update::Sequence(UpdateSequence::LandCitizen)
    } else if k & EE_CLASS_KIND_LAND_TRANSPORT != 0 {
        Update::Sequence(UpdateSequence::LandTransport)
    } else if k & EE_CLASS_KIND_MINING_BUILDING != 0 {
        Update::Sequence(UpdateSequence::MiningBuilding)
    } else if k & EE_CLASS_KIND_NAVAL_BUILDING != 0 {
        Update::Sequence(UpdateSequence::NavalBuilding)
    } else if k & EE_CLASS_KIND_NAVAL_CITIZEN != 0 {
        Update::Sequence(UpdateSequence::NavalCitizen)
    } else if k & EE_CLASS_KIND_SPACE_BUILDING != 0 {
        Update::Sequence(UpdateSequence::SpaceBuilding)
    } else if k & EE_CLASS_KIND_TORPEDO != 0 {
        Update::Torpedo
    } else if k & EE_CLASS_KIND_AMBIENT != 0 {
        Update::Sequence(UpdateSequence::Ambient)
    } else if k & EE_CLASS_KIND_BASIC_CITIZEN != 0 {
        Update::Citizen
    } else if k & EE_CLASS_KIND_BASIC_PRIEST != 0 {
        Update::Sequence(UpdateSequence::BasicPriest)
    } else if k & EE_CLASS_KIND_BUILDING != 0 {
        Update::Sequence(UpdateSequence::Building)
    } else if k & EE_CLASS_KIND_HELICOPTER != 0 {
        Update::Sequence(UpdateSequence::Helicopter)
    } else if k & EE_CLASS_KIND_LAND != 0 {
        Update::Sequence(UpdateSequence::Land)
    } else if k & EE_CLASS_KIND_LANDABLE != 0 {
        Update::Sequence(UpdateSequence::Landable)
    } else if k & EE_CLASS_KIND_MISSILE != 0 {
        Update::Missile
    } else if k & EE_CLASS_KIND_NAVAL != 0 {
        Update::Sequence(UpdateSequence::Naval)
    } else if k & EE_CLASS_KIND_PROJECTILE != 0 {
        Update::Projectile
    } else if k & EE_CLASS_KIND_SPACESHIP != 0 {
        Update::Sequence(UpdateSequence::Spaceship)
    } else if k & EE_CLASS_KIND_SUBMERGED_NAVAL != 0 {
        Update::Sequence(UpdateSequence::SubmergedNaval)
    } else if k & EE_CLASS_KIND_TRANSPORT != 0 {
        Update::Sequence(UpdateSequence::Transport)
    } else {
        Update::None
    }
}

/// The AI can change the class and animation. Capture the live unit's
/// identity, initial frame and update body together after the AI returns.
struct ClassUpdate {
    #[cfg(not(test))]
    capture: Option<std::sync::Arc<crate::app::capture::Recording>>,
    // Keep the correct registry across host callbacks. The active flag
    // itself is sampled later at the building's camouflage step.
    calamities: std::sync::Arc<crate::tech::calamity_record::Calamities>,
    target: crate::units::upd_entry::UpdateTarget,
    class: u64,
    update: Update,
}

impl ClassUpdate {
    fn read(world: &crate::World, unit: &crate::world::Unit, class: &crate::world::UnitClass) -> Self {
        Self {
            #[cfg(not(test))]
            capture: world.shared.recording.active().then(|| world.shared.recording.clone()),
            calamities: world.shared.environment.calamities.clone(),
            target: crate::units::upd_entry::UpdateTarget::from_unit(unit),
            class: class.as_handle(),
            update: match update_for(class_kinds_of(class.fields.mCategory)) {
                Update::Priest
                    if unit.complex.mIsFoundation
                        && unit.unit.mHitPoints > 0
                        && unit.complex.mCurrentPhysicsAction != 2 =>
                {
                    Update::None
                }
                update => update,
            },
        }
    }
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Effect {
    None,
    Catalina,
    Naval,
    Dock,
    Land,
    Trail,
    Projectile,
}
fn effect_for(k: u64) -> Effect {
    if k & (EE_CLASS_KIND_AIR_ANIMAL
        | EE_CLASS_KIND_FORTRESS
        | EE_CLASS_KIND_HELICOPTER_PRIEST
        | EE_CLASS_KIND_HELICOPTER_TRANSPORT
        | EE_CLASS_KIND_SPACE_BUILDING)
        != 0
    {
        return Effect::None;
    }
    if k & EE_CLASS_KIND_AIRPLANE != 0 {
        Effect::Catalina
    } else if k
        & (EE_CLASS_KIND_NAVAL_BUILDING
            | EE_CLASS_KIND_SEA_ANIMAL
            | EE_CLASS_KIND_TORPEDO
            | EE_CLASS_KIND_BASIC_CITIZEN
            | EE_CLASS_KIND_BASIC_PRIEST
            | EE_CLASS_KIND_NAVAL
            | EE_CLASS_KIND_TRANSPORT)
        != 0
    {
        Effect::Naval
    } else if k & EE_CLASS_KIND_BUILDING != 0 {
        Effect::Dock
    } else if k & EE_CLASS_KIND_LAND != 0 {
        Effect::Land
    } else if k & EE_CLASS_KIND_MISSILE != 0 {
        Effect::Trail
    } else if k & EE_CLASS_KIND_PROJECTILE != 0 {
        Effect::Projectile
    } else {
        Effect::None
    }
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Arrival {
    Decided(bool),
    OffshoreBuilding,
    Transport,
    Naval,
    Submerged,
}
fn arrival_for(k: u64, landing: impl FnOnce(bool) -> bool, base: impl FnOnce() -> bool) -> Arrival {
    if k & EE_CLASS_KIND_AIR_ANIMAL != 0 {
        Arrival::Decided(landing(true))
    } else if k & (EE_CLASS_KIND_NAVAL_BUILDING | EE_CLASS_KIND_SPACE_BUILDING) != 0 {
        Arrival::OffshoreBuilding
    } else if k & EE_CLASS_KIND_NAVAL_TRANSPORT != 0 {
        Arrival::Transport
    } else if k & EE_CLASS_KIND_LANDABLE != 0 {
        Arrival::Decided(landing(false))
    } else if k & EE_CLASS_KIND_NAVAL != 0 {
        Arrival::Naval
    } else if k & EE_CLASS_KIND_SUBMERGED_NAVAL != 0 {
        Arrival::Submerged
    } else {
        Arrival::Decided(base())
    }
}

fn room_for(k: u64, fortress: impl FnOnce() -> bool) -> bool {
    if k & EE_CLASS_KIND_FORTRESS != 0 {
        return fortress();
    }
    k & (EE_CLASS_KIND_HELICOPTER_TRANSPORT
        | EE_CLASS_KIND_LAND_TRANSPORT
        | EE_CLASS_KIND_NAVAL_TRANSPORT
        | EE_CLASS_KIND_SPACE_TRANSPORT)
        != 0
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::combat::{cg_query::*, shots::game as shots};
    use crate::units::{
        cls_host, uc_body::game::Game, ucb_release, uck_dispatch::game::kinds, ucs_shots, ucx_transports, upd_entry,
    };

    pub(crate) fn collect_surrounding(objects: (u64, u64), corners: i64, append: bool, tiles: &mut Vec<[i32; 2]>) {
        let k = kinds(objects.0);
        let collect = if k & EE_CLASS_KIND_GATE != 0 {
            crate::units::ucb_gate::game::collect_surrounding
        } else if k & EE_CLASS_KIND_BUILDING != 0 {
            ucb_release::game::collect_surrounding
        } else {
            crate::units::uc_rest::game::collect_surrounding
        };
        collect(objects, corners as i32 as i64, append, tiles)
    }
    pub fn action_changed(class: u64, unit: u64) {
        action_in_scope(CaptureScope::default(), class, unit);
    }
    pub fn action_changed_in(owner: &dyn crate::world::game_hooks::GameWorld, class: u64, unit: u64) {
        action_in_scope_in(owner, CaptureScope::default(), class, unit);
    }
    pub(crate) fn action_in_scope(scope: CaptureScope, class: u64, unit: u64) {
        action_in_scope_in(&crate::astar::world_view::RegisteredWorld, scope, class, unit);
    }

    pub(crate) fn action_in_scope_in(
        owner: &dyn crate::world::game_hooks::GameWorld,
        scope: CaptureScope,
        class: u64,
        unit: u64,
    ) {
        let flags = owner.inspect(|world| {
            crate::world::ClassView::from_world_handle(world, class).map_or(0, |c| class_kinds_of(c.category() as u32))
        });
        dispatch_action(scope, owner, class, unit, action_for(flags));
    }

    pub(crate) fn action_for_owner(owner: &dyn crate::world::game_hooks::GameWorld, class: u64, unit: u64) {
        action_changed_in(owner, class, unit);
    }

    fn dispatch_action(
        scope: CaptureScope,
        owner: &dyn crate::world::game_hooks::GameWorld,
        class: u64,
        unit: u64,
        action: Action,
    ) {
        match action {
            Action::Missile => shots::missile_action_for_owner(Some(owner), scope, class, unit),
            Action::Projectile => shots::projectile_action_for_owner(Some(owner), scope, class, unit),
            Action::Sequence(sequence) => upd_entry::UpdateTarget::action_changed(owner, unit, class, sequence),
        }
    }

    /// Snapshot after AI, then drop the world borrow before running class logic.
    pub fn update_after_ai(
        owner: &dyn crate::world::game_hooks::GameWorld,
        unit: u64,
        commands: impl FnMut(crate::units::uu_body::UnitAction),
    ) {
        let Some(update) = owner.inspect(|world| {
            let u = crate::units::rec::unit_in(world, unit)?;
            let class = world.class(u.unit.mUnitClass?)?;
            Some(ClassUpdate::read(world, u, class))
        }) else {
            return;
        };
        let class = update.class;
        let convert = match update.update {
            Update::Sequence(kind) => {
                update.target.update(owner, class, kind, &update.calamities, update.capture.as_deref())
            }
            Update::Priest => ucb_release::priest_update(&mut Game::default(), class, unit),
            Update::Bomb => return ucs_shots::bomb_update(&mut Game::default(), class, unit),
            Update::Torpedo => {
                return shots::torpedo_update_for_owner(Some(owner), CaptureScope::default(), class, unit)
            }
            Update::Missile => {
                return shots::missile_update_for_owner(Some(owner), CaptureScope::default(), class, unit)
            }
            Update::Projectile => {
                return shots::projectile_update_for_owner(Some(owner), CaptureScope::default(), class, unit)
            }
            Update::Citizen => return crate::units::ucp_people::game::citizen(class, unit),
            Update::None => return,
        };
        if convert {
            crate::units::ucp_people::game::convert_due(class, unit, commands);
        }
    }

    pub(crate) fn update_effects(class: u64, unit: u64) {
        use crate::units::uc_view::ClassEffect;
        // Release the arena before consulting detail settings or emitting anything.
        let effect = (crate::units::unit_queries::UnitQueries { class, unit })
            .inspect_target(|target| {
                let ctx = target.dispatch()?;
                let cls = &ctx.class.fields;
                let effect = effect_for(class_kinds_of(cls.mCategory));
                let links = &ctx.class.links;
                match effect {
                    Effect::None => return None,
                    Effect::Projectile => return Some((effect, None)),
                    Effect::Trail => {
                        let trail = links.mTrailEffect;
                        if trail.is_null() {
                            return None;
                        }
                        let u = ctx.unit?;
                        return (u.unit.mHitPoints > 0 && u.complex.mVelocity != 0.0)
                            .then(|| (effect, Some(ClassEffect::new(ctx.world, trail.raw() as u64))));
                    }
                    Effect::Dock if !matches!(cls.mUnitType, 36 | 65) => return None,
                    _ => {}
                }
                let ripple = links.mRippleEffect;
                if ripple.is_null() {
                    return None;
                }
                let u = ctx.unit?;
                let hp = u.unit.mHitPoints;
                let due = match effect {
                    Effect::Catalina => ctx.world.class(u.unit.mUnitClass?)?.fields.mUnitType == 731 && hp != 0,
                    Effect::Land => hp > 0,
                    _ => hp != 0,
                };
                due.then(|| (effect, Some(ClassEffect::new(ctx.world, ripple.raw() as u64))))
            })
            .and_then(|(kind, link)| link.is_none_or(|fx| fx.detailed()).then_some(kind));
        match effect {
            Some(Effect::Projectile) => ucs_shots::projectile_effects(&mut Game::default(), class, unit),
            Some(Effect::Trail) => crate::units::uc_anim::update_trail(&mut Game::default(), class, unit),
            Some(_) => crate::units::uc_anim::update_ripples(&mut Game::default(), class, unit),
            None => {}
        }
    }

    /// Read the class, path and goal together. Naval variants can invoke other
    /// host operations and run only after releasing the unit and class borrow.
    pub(crate) fn has_arrived(unit: u64, value: f32, note: &mut crate::units::ucbd_note::Note) -> bool {
        let (class, arrival) = crate::units::rec::with_unit_and_class(unit, |world, u, c| {
            let class = c.map_or(0, |c| c.as_handle());
            let kinds = c.map_or(0, |c| class_kinds_of(c.fields.mCategory));
            note.i(c.map_or(-2, |c| i64::from(c.fields.mUnitType))).i(i64::from(u.rts.mUnitID)).f(value);
            let check = arrival_for(
                kinds,
                |animal| crate::units::cls_air::Approach::read(world, class, u).arrived(value, animal),
                || {
                    crate::units::cls_move::base_has_arrived(
                        world,
                        u,
                        c.map_or(0.0, |c| c.fields.mInnerCollisionSphere),
                        value,
                    )
                },
            );
            (class, check)
        })
        .unwrap_or_else(|| {
            note.i(-2).i(if unit == 0 { -2 } else { 0 }).f(value);
            (0, Arrival::Decided(false))
        });
        match arrival {
            Arrival::Decided(result) => result,
            Arrival::OffshoreBuilding => {
                crate::units::ucb_gate::space_arrived(&mut crate::units::ucb_gate::game::GameG, class, unit, value)
            }
            Arrival::Transport => cls_host::ee_units_tr_naval_has_arrived(unit, value),
            Arrival::Naval => crate::units::ucg_ground::naval_arrived(&mut Game::default(), class, unit, value),
            Arrival::Submerged => {
                crate::units::ucg_sea::submerged_has_arrived(&mut Game::default(), class, unit, value)
            }
        }
    }
    pub(crate) fn has_room(class: u64, unit: u64, cargo: u64) -> bool {
        room_for(kinds(class), || ucx_transports::fortress_has_room(&mut Game::default(), class, unit, cargo))
    }
    pub(crate) fn select_to_release(class: u64, unit: u64) -> bool {
        let k = kinds(class);
        if k & (EE_CLASS_KIND_NAVAL_BUILDING | EE_CLASS_KIND_SPACE_BUILDING) != 0 {
            ucb_release::naval_select_to_release(&mut Game::default(), class, unit)
        } else {
            k & EE_CLASS_KIND_BUILDING != 0 && ucb_release::select_to_release(&mut Game::default(), class, unit)
        }
    }
    /// `FindBoardingLocation` with typed `at` and `out` points (`objs = [class, unit, transport]`).
    pub(crate) fn boarding_location_at(objs: [u64; 3], at: [f32; 3], out: &mut [f32; 3]) -> bool {
        let [class, unit, transport] = objs;
        if kinds(class) & EE_CLASS_KIND_TRANSPORT != 0 {
            return crate::units::ucx_transports::boarding_location(
                &mut crate::units::uc_body::game::Game::default(),
                class,
                unit,
                transport,
                at,
                out,
            );
        }
        false
    }
}
#[cfg(test)]
#[path = "uck_kinds_tests.rs"]
mod tests;
