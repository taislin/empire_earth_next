//! Unit utility record queries, edits and typed world operations.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64
#![cfg_attr(test, allow(dead_code))] // the hooks are the game hosts' (not(test))
// an arm's constant that is not in scope would bind everything: refuse it
#![deny(non_snake_case, unreachable_patterns)]

use crate::units::rec::{player_handle_in, unit_in};
use crate::units::step::UnitStep;
use crate::world::WorldView;
use crate::World;

use super::uu_world_ops::Records;

pub(super) struct View<'w>(pub(super) &'w World);
pub(super) fn read_records_in<R>(
    owner: &dyn crate::world::game_hooks::GameWorld,
    read: impl FnOnce(&mut View<'_>) -> R,
) -> R {
    owner.inspect(|w| read(&mut View(w)))
}
pub(super) fn read_records<R>(read: impl FnOnce(&mut View<'_>) -> R) -> R {
    read_records_in(&crate::astar::world_view::RegisteredWorld, read)
}
pub(super) fn read_records_for<R>(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    read: impl FnOnce(&mut View<'_>) -> R,
) -> R {
    read_records_in(owner.unwrap_or(&crate::astar::world_view::RegisteredWorld), read)
}

/// Whether visibility updates are permitted during the current phase.
pub fn sight_updates_enabled_in(owner: &dyn crate::world::game_hooks::GameWorld) -> bool {
    read_records_in(owner, |v| v.0.sight_updates_enabled)
}

/// Whether visibility updates are permitted during the current phase.
pub fn sight_updates_enabled_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>) -> bool {
    read_records_for(owner, |v| v.0.sight_updates_enabled)
}

/// Whether visibility updates are permitted during the current phase.
pub fn sight_updates_enabled() -> bool {
    sight_updates_enabled_in(&crate::astar::world_view::RegisteredWorld)
}

/// Suspend updates during load or editing without changing player visibility.
pub fn set_sight_updates_in(owner: &dyn crate::world::game_hooks::GameWorld, enabled: bool) {
    owner.update(|w| w.enable_sight(enabled));
}

/// Suspend updates during load or editing without changing player visibility.
pub fn set_sight_updates(enabled: bool) {
    set_sight_updates_in(&crate::astar::world_view::RegisteredWorld, enabled);
}

/// Restoring a save writes the same records as normal play. Only the
/// resulting gameplay work (rescaling units or searching a region) differs.
/// Test the published world after the edit, before releasing the borrow.
fn playing(published: Option<WorldView<'_>>) -> bool {
    !published.is_some_and(|view| view.loading_saved_game())
}

pub(super) trait Updates: super::eu_more::UnitRecords {
    fn enable_sight(&mut self, enabled: bool) {
        self.records(|world| world.sight_updates_enabled = enabled);
    }

    fn change_footprint(&mut self, [x, y]: [i32; 2], size: i32, complex: u64, add: bool) -> bool {
        self.records(|world| {
            if let Some(regions) = world.map_mut().and_then(|map| map.unit_regions_mut()) {
                regions.footprint(x, y, size, complex, add);
            }
            add && playing(WorldView::from_world(world))
        })
    }

    fn upgrade_max_hp(&mut self, upgrade: u64, factor: f32) -> Option<f32> {
        if upgrade == 0 {
            return None;
        }
        self.records(|world| {
            let (up, classes) = world.upgrade_and_class_table_mut(upgrade)?;
            let base = classes.get(up.class_id()?)?.fields.mHitPoints;
            let ratio = super::uu_body::raise_max_hp(base, &mut up.fields.mMaxHitPoints, factor)?;
            playing(WorldView::from_world(world)).then_some(ratio)
        })
    }
}

impl<T: super::eu_more::UnitRecords> Updates for T {}

/// Resolve the unit, owner, sight radius and switch in a single world read.
pub(super) fn sight_ready_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) -> i64 {
    read_records_in(owner, |v| i64::from(v.sight_ready(unit)))
}

/// Resolve the unit, owner, sight radius and switch in a single world read.
pub(super) fn sight_ready(unit: u64) -> i64 {
    sight_ready_in(&crate::astar::world_view::RegisteredWorld, unit)
}

/// Resolve the civilization power and its linked unit set before releasing the world.
pub(super) fn power_set_in(owner: &dyn crate::world::game_hooks::GameWorld, power: i32, missing: usize) -> u64 {
    read_records_in(owner, |v| {
        let index = v.0.tech().civ.power(power).map_or(missing, |r| r.mUnitSet as u32 as usize);
        crate::app::unit_sets::set_handle_in(v.0, index)
    })
}

/// Resolve the civilization power and its linked unit set before releasing the world.
pub(super) fn power_set(power: i32, missing: usize) -> u64 {
    power_set_in(&crate::astar::world_view::RegisteredWorld, power, missing)
}

/// Resolve the RTS id via its owning player's hash bucket. During reload the
/// header may point at a staged player, so use the actual slot in mPlayers.
pub(crate) fn world_unit_in(w: &World, id: u32) -> u64 {
    let Some(view) = crate::world::WorldView::from_world(w) else { return 0 };
    world_unit_in_view(w, view, id)
}

pub(crate) fn world_unit_in_view(w: &World, view: crate::world::WorldView<'_>, id: u32) -> u64 {
    let index = (id >> 24) as usize;
    if index as u64 >= view.num_players() {
        return 0;
    }
    let Some(player) = view.player(index) else { return 0 };
    let bucket = player.player().buckets[id as usize & 0x7f];
    crate::units::player_units::find_bucket_unit(w.units(), bucket, id) as u64
}

impl View<'_> {
    fn sight_ready(&self, a: u64) -> bool {
        self.0.sight_updates_enabled
            && crate::world::UnitView::from_world_handle(self.0, a).is_some_and(|u| {
                u.player_in(self.0).is_some_and(|p| p.save_vis_map()) && crate::units::unit_geom::line_of_sight(&u) > 0.
            })
    }
    pub(super) fn gate_side_part(&self, a: u64) -> bool {
        unit_in(self.0, a).is_some_and(|u| {
            u.complex.mPreviousPart.is_some()
                && u.complex
                    .mNextPart
                    .is_none_or(|id| self.0.units().get(id).is_some_and(|next| next.complex.mNextPart.is_none()))
        })
    }
    fn class(&self, unit: u64) -> Option<&crate::world::unit_class::UnitClass> {
        self.0.class(unit_in(self.0, unit)?.unit.mUnitClass?)
    }
    fn stats(&self, unit: u64) -> Option<&crate::world::unit_class_upgrade::UnitClassUpgrade> {
        self.0.upgrade(crate::ids::StatsHandle::opt_u64(unit_in(self.0, unit)?.unit.mStats))
    }
    fn complex_record(&self, unit: u64) -> Option<&crate::world::Unit> {
        self.0.units().get(unit_in(self.0, unit)?.unit.mComplexUnit?)
    }
}
pub(super) fn unit_position_in(w: &crate::World, u: &crate::world::Unit) -> [f32; 3] {
    if let Some(cid) = u.unit.mComplexUnit {
        w.units().get(cid).map_or([0.0; 3], |cu| {
            let m = &cu.physical_model.location.m;
            [m[0][3], m[1][3], m[2][3]]
        })
    } else {
        let h = u.rts.mTile.and_then(|pos| w.map()?.tile_at_pos(pos)).map_or(0.0, |tile| tile.height());
        [u.rts.mTileX as f32 + 0.5, u.rts.mTileY as f32 + 0.5, h]
    }
}

/// `uc_rest::last_linked` only follows next-part links. A stale id resolves
/// to a null handle and ends the walk just like a missing link.
pub(super) fn linked_tail_in<'a>(world: &'a crate::World, mut part: &'a crate::world::Unit) -> &'a crate::world::Unit {
    while let Some(next) = part.complex.mNextPart.and_then(|id| world.units().get(id)) {
        part = next;
    }
    part
}

fn gate_tail<'a>(world: &'a World, unit: &'a crate::world::Unit) -> &'a crate::world::Unit {
    let head = crate::units::cu_inline::outermost_carrier(world.units(), unit);
    linked_tail_in(world, head)
}

/// The second endpoint starts a fresh traversal from the first. A detached
/// carrier need not lead to the original tail during a gate replacement.
pub(super) fn gate_candidates(world: &World, link: &crate::world::Unit, attacker: u64) -> [(u64, f32); 2] {
    let first = gate_tail(world, link).complex.mPreviousPart.and_then(|id| world.units().get(id));
    let second = first.map(|part| gate_tail(world, part));
    let point = |u: &crate::world::Unit| {
        let m = &u.physical_model.location.m;
        [m[0][3], m[1][3]]
    };
    let origin = world.units().get_by_handle(attacker).map(point).unwrap_or_default();
    [first, second].map(|part| {
        let to = part.map(point).unwrap_or_default();
        (part.map_or(0, crate::world::Unit::as_handle), super::u12a_small::distance_squared(origin, to))
    })
}

impl Records for View<'_> {
    fn utility_stream(&self) -> Option<super::notes::NoteStream<128>> {
        self.0.shared.recording.utilities.existing()
    }
    fn gate_positions(&mut self, gate: u64) -> [[f32; 3]; 2] {
        let Some(unit) = self.0.units().get_by_handle(gate) else { return [[0.; 3]; 2] };
        let tail = gate_tail(self.0, unit);
        let carrier = tail.complex.mPreviousPart.and_then(|id| self.0.units().get(id));
        [carrier.map_or([0.; 3], |u| unit_position_in(self.0, u)), unit_position_in(self.0, tail)]
    }
    fn unit_id(&mut self, unit: u64) -> i32 {
        if unit == 0 {
            return -2;
        }
        unit_in(self.0, unit).map_or(0, |u| u.rts.mUnitID as i32)
    }
    fn class_type(&mut self, unit: u64) -> i32 {
        self.class(unit).map_or(0, |c| c.fields.mUnitType as i32)
    }
    fn deletable(&mut self, unit: u64) -> bool {
        self.class(unit).is_some_and(|c| c.fields.mIsDeletable)
    }
    fn resource_amount(&mut self, unit: u64) -> i32 {
        unit_in(self.0, unit).map_or(0, |u| u.unit.mResourceAmount as i32)
    }
    fn complex(&mut self, unit: u64) -> u64 {
        unit_in(self.0, unit).map_or(0, |u| self.0.units().handle_of_opt(u.unit.mComplexUnit))
    }
    fn player(&mut self, unit: u64) -> u64 {
        player_handle_in(self.0, unit_in(self.0, unit).and_then(|u| u.rts.mPlayer)) as u64
    }
    fn transport_capacity(&mut self, unit: u64) -> i32 {
        self.class(unit).map_or(0, |c| c.fields.mTransportCapacity as i32)
    }
    fn cargo_room(&mut self, unit: u64) -> i32 {
        unit_in(self.0, unit).map_or(0, |u| u.complex.mCargoRoom as i32)
    }
    fn is_wall_not_tower(&mut self, unit: u64) -> bool {
        self.class(unit).is_some_and(|c| c.fields.mIsWall && !c.fields.mIsTower)
    }
    fn max_hit_points(&mut self, unit: u64) -> i32 {
        self.stats(unit).map_or(0, |s| s.fields.mMaxHitPoints as i32)
    }
    fn paid(&mut self, unit: u64) -> bool {
        unit_in(self.0, unit).is_some_and(|u| u.complex.mIsPaidFor)
    }
    fn category(&mut self, unit: u64) -> i32 {
        self.class(unit).map_or(0, |c| c.fields.mCategory as i32)
    }
    fn complex_built(&mut self, unit: u64) -> bool {
        self.complex_record(unit).is_some_and(|u| u.complex.mIsBuilt)
    }
    fn unit_under_mouse(&mut self) -> i32 {
        self.0.shared.editor.unit_under_mouse() as i32
    }
    fn world_unit(&mut self, id: i32) -> u64 {
        world_unit_in(self.0, id as u32)
    }
    fn type_weight(&mut self, kind: i32) -> i32 {
        let classes = self.0.unit_classes();
        usize::try_from(kind)
            .ok()
            .and_then(|i| classes.handle_at(i))
            .and_then(|h| classes.by_handle(h))
            .map_or(0, |c| c.fields.mWeight as i32)
    }
    fn type_can_enter(&mut self, unit: u64, kind: i32) -> bool {
        let first = u16::try_from(kind).ok().and_then(|i| self.0.class(crate::ids::ClassId::new(i)));
        match (first, self.class(unit)) {
            (Some(first), Some(second)) => crate::units::cls_answers::can_enter(&first.fields, &second.fields),
            _ => false,
        }
    }
    fn stats_scale(&mut self, unit: u64) -> f32 {
        self.stats(unit).map_or(0., |s| s.fields.mScale)
    }
    fn complex_hp(&mut self, unit: u64) -> f32 {
        self.complex_record(unit).map_or(0., |u| u.unit.mHitPoints as f32)
    }
    fn complex_max_hp(&mut self, unit: u64) -> f32 {
        let complex = self.complex(unit);
        self.stats(complex).map_or(0., |s| s.fields.mMaxHitPoints as f32)
    }
    fn position(&mut self, unit: u64) -> [f32; 3] {
        unit_in(self.0, unit).map(|u| unit_position_in(self.0, u)).unwrap_or_default()
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        unit_in(self.0, unit).map_or(0, |u| u.unit.mHitPoints as i32)
    }
    fn has_complex(&mut self, unit: u64) -> bool {
        unit_in(self.0, unit).is_some_and(|u| u.unit.mComplexUnit.is_some())
    }
    fn is_ambient(&mut self, unit: u64) -> bool {
        use crate::units::kinds::{EE_CLASS_KIND_AMBIENT, EE_UNIT_CLASS_KINDS};
        self.class(unit)
            .and_then(|c| EE_UNIT_CLASS_KINDS.get(c.fields.mCategory as usize))
            .is_some_and(|k| k & EE_CLASS_KIND_AMBIENT != 0)
    }
    fn scale(&mut self, unit: u64) -> f32 {
        self.complex_record(unit).map_or(1., |u| u.physical_model.scale)
    }
    fn apply(&mut self, unit: u64, point: [f32; 3]) -> [f32; 3] {
        use ee_base::math::types::{Ge3DPoint, GeTransformation};
        let m = self.complex_record(unit).map(|u| u.physical_model.location.m).unwrap_or_default();
        let p = GeTransformation { m }.apply_point(Ge3DPoint::new(point[0], point[1], point[2]));
        [p.x, p.y, p.z]
    }
}

#[cfg(not(test))]
pub(super) fn clear_garrison_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) {
    use crate::units::cu_records::{Change, Field};
    owner.update(|w| crate::units::step::UnitStep::for_tick(w, unit).change(Change::Field(Field::ClearGarrison)));
}

#[cfg(not(test))]
pub(super) fn clear_garrison(unit: u64) {
    clear_garrison_in(&crate::astar::world_view::RegisteredWorld, unit);
}

impl UnitStep<'_> {
    /// Only placed sites are paid. Resolve the complex unit after payment
    /// callbacks, using its generation even if the source is a simple part.
    pub(super) fn pay_placed_site(self) {
        let Some(source) = self.key.and_then(|id| self.world.units().get(id)) else { return };
        if source.rts.mTileNode.is_none() {
            return;
        }
        let complex = source.unit.mComplexUnit;
        if let Some(site) = complex.and_then(|id| self.world.units_mut().get_mut(id)) {
            site.complex.mIsPaidFor = true;
        }
    }

    fn ensure_paid(self) {
        if !View(self.world).paid(self.handle) {
            if let Some(unit) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) {
                unit.complex.mIsPaidFor = true;
            }
        }
    }

    /// The checks and the resource write have no intervening game calls.
    /// Both kill callbacks run after releasing this borrow.
    fn prepare_ambient_removal(self) -> bool {
        let Some(has_resource) = super::uu_world_ops::ambient_resource(&mut View(self.world), self.handle) else {
            return false;
        };
        if has_resource {
            let Some(unit) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) else { return false };
            unit.unit.mResourceAmount = 0;
        }
        true
    }
}

/// Resolve the generation and its graphic library together. An effect
/// callback may retire a unit and reuse its address before returning.
pub struct Attachment {
    unit: u64,
    generation: Option<crate::ids::UnitId>,
    provider: crate::world::effects::Provider,
    effects: std::sync::Arc<crate::world::graphic_effects::GraphicEffects>,
}

impl Attachment {
    pub(super) fn capture(world: &World, unit: u64) -> Self {
        Self {
            unit,
            generation: world.units().id_of_handle(unit),
            provider: world.shared.effects,
            effects: world.shared.graphic_effects.clone(),
        }
    }
    #[cfg(not(test))]
    pub(super) fn create(
        &self,
        id: crate::game_ids::EEGraphicEffectID,
        keep: bool,
    ) -> crate::world::effects::EffectCreated {
        super::host_fwd::create_unit_effect(self.provider, self.unit, self.effects.get(id as u32) as u64, keep)
    }

    pub(super) fn destroy(&self, handle: u32) {
        self.provider.destroy(crate::world::effects::EffectHandle(handle));
    }

    pub(super) fn commit(self, records: &mut impl super::eu_more::UnitRecords, change: super::uc_body::UnitEdit) {
        records.records(|world| {
            if let Some(unit) = self.generation.and_then(|id| world.units().handle_of(id)) {
                change.apply_in(world, unit);
            }
        });
    }
}

pub(super) fn last_resource_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) -> (u64, Attachment) {
    read_records_in(owner, |v| {
        let resource = unit_in(v.0, unit).map_or(0, |u| v.0.units().handle_of_opt(u.complex.mLastResource));
        (resource, Attachment::capture(v.0, unit))
    })
}

pub(super) fn last_resource(unit: u64) -> (u64, Attachment) {
    last_resource_in(&crate::astar::world_view::RegisteredWorld, unit)
}

#[cfg(not(test))]
#[allow(dead_code)]
pub(crate) struct OwnedOps<'a>(pub &'a dyn crate::world::game_hooks::GameWorld);

#[cfg(not(test))]
mod game {
    use super::*;
    use crate::units::{host_fwd, rec};
    use crate::world::game_hooks::GameWorld;

    pub(crate) trait OpsOwner {
        fn world_owner(&self) -> &dyn GameWorld;
    }

    impl OpsOwner for OwnedOps<'_> {
        fn world_owner(&self) -> &dyn GameWorld {
            self.0
        }
    }

    impl OpsOwner for crate::units::uu_host::Ops {
        fn world_owner(&self) -> &dyn GameWorld {
            &crate::astar::world_view::RegisteredWorld
        }
    }

    impl<T: OpsOwner> crate::units::uu_world_ops::UuOps for T {
        fn read<R>(&mut self, f: impl FnOnce(&mut dyn Records) -> R) -> R {
            read_records_in(self.world_owner(), |view| f(view))
        }
        fn add_build_target(&mut self, unit: u64, piece: u64) {
            crate::units::cu_cargo::add_build_target(&mut crate::units::cu_body::game::Game::default(), unit, piece);
        }
        fn clear_goals(&mut self, unit: u64) {
            crate::units::cu_life::clear_goals(&mut crate::units::cu_body::game::Game::default(), unit, 0);
        }
        fn start_idle(&mut self, unit: u64) {
            crate::units::cu_body::start_action(
                &mut crate::units::cu_body::game::Game::default(),
                unit,
                crate::unit_ids::EEUnitActionID::kActionIdle as i64,
            );
        }
        fn action_changed(&mut self, unit: u64) {
            let class = self.world_owner().inspect(|w| {
                rec::unit_in(w, unit)
                    .and_then(|u| u.unit.mUnitClass)
                    .and_then(|id| w.class(id))
                    .map_or(0, crate::world::UnitClass::as_handle)
            });
            crate::units::uck_kinds::game::action_for_owner(self.world_owner(), class, unit);
        }
        fn tile_add(&mut self, tile: u64, unit: u64) {
            // Retain outside the map borrow. Reference accounting needs the World.
            if tile != 0 {
                if unit != 0 {
                    crate::units::cu_fwd_view::add_unit_ref_in(self.world_owner(), unit);
                }
                let added = self.world_owner().update(|w| {
                    let m = w.map_mut()?;
                    let idx = m.array_index_of_handle(tile)?;
                    let t = m.tile_by_array_index_mut(idx as usize)?;
                    t.add_unit_raw(unit);
                    Some(())
                });
                if added.is_none() && unit != 0 {
                    crate::units::cu_fwd_view::release_unit_ref_in(self.world_owner(), unit);
                }
            }
        }
        fn tile_remove(&mut self, tile: u64, unit: u64) {
            let removed = if tile == 0 {
                false
            } else {
                self.world_owner()
                    .update(|w| {
                        let m = w.map_mut()?;
                        let idx = m.array_index_of_handle(tile)?;
                        m.tile_by_array_index_mut(idx as usize).map(|t| t.remove_unit_raw(unit))
                    })
                    .unwrap_or(false)
            };
            if removed && unit != 0 {
                crate::units::cu_fwd_view::release_unit_ref_in(self.world_owner(), unit);
            }
        }
        fn prepare_ambient_removal(&mut self, unit: u64) -> bool {
            self.world_owner().update(|w| UnitStep::for_tick(w, unit).prepare_ambient_removal())
        }
        fn kill(&mut self, unit: u64) {
            crate::units::unit_calls::game::kill(unit, false, false, false);
        }
        fn player_kill(&mut self, unit: u64) {
            crate::units::player_units::kill_unit(crate::units::player_units::Roster::OwnerOf(unit), unit, false);
        }
        fn step_aside(&mut self, unit: u64, player: u64, class: u64, x: i32, y: i32, force: bool) {
            crate::units::cu_life::game::ee_units_cu_step_aside(
                unit,
                (player, class),
                (i64::from(x), i64::from(y)),
                force,
            );
        }
        fn create_unit(&mut self, class: u64, player: u64, x: i32, y: i32, foundation: bool) -> u64 {
            crate::units::uck_dispatch::game::create_unit(
                class,
                0,
                [x, y],
                host_fwd::player_id_of(player) as i32,
                foundation,
            ) as u64
        }
        fn raised_corners(&mut self, x: i32, y: i32) -> i32 {
            self.world_owner()
                .inspect(|w| rec::MapSource::Active(0).select(w).map(|m| m.raised_corners(x as u32, y as u32)))
                .unwrap_or(0) as i32
        }
        fn set_hit_points(&mut self, unit: u64, amount: i32) {
            crate::units::eu_body::game::set_hit_points(unit, i64::from(amount));
        }
        fn tile_visibility(&mut self, unit: u64, player: u64) -> u32 {
            use crate::units::player::PlayerQuery;
            self.world_owner().inspect(|w| host_fwd::Visibility(unit).read(w, player)) as u32
        }
        fn add_unseen(&mut self, unit: u64) {
            crate::units::dm_body::add_for_unseen_unit(
                &mut crate::units::dm_body::game::Game::for_owner(self.world_owner()),
                unit,
            );
        }
        fn pay(&mut self, class: u64, player: u64) {
            host_fwd::pay_class(player, class);
        }
        fn add_construction_site(&mut self, unit: u64) {
            crate::units::player_lists::register_site(unit);
        }
        fn space_wall_available(&mut self, player: u64) -> bool {
            crate::units::tech_cases::space_wall_available(player)
        }
        fn space_energy_wall(&mut self, unit: u64) {
            crate::units::uu_body::space_energy_wall(
                &mut crate::units::uu_body::game::Game::for_owner(self.world_owner(), ()),
                unit,
                false,
            );
        }
        fn ensure_paid(&mut self, unit: u64) {
            self.world_owner().update(|w| UnitStep::for_tick(w, unit).ensure_paid());
        }
        fn path_area(&mut self, x: i32, y: i32) -> u64 {
            self.world_owner().inspect(|w| {
                crate::astar::world_view::RegisteredManager::in_world(w).record().map_or(0, |r| {
                    r.area_at_in(
                        w,
                        crate::astar::cm_queries::CmArea::PathArea,
                        crate::astar::continent_grid::EePoint { x, y },
                    )
                })
            })
        }
        fn path_area_id(&mut self, area: u64) -> u16 {
            self.world_owner().inspect(|w| w.areas().path_area(area).map_or(0, |pa| pa.rec.id))
        }
        fn top_point(&mut self, unit: u64) -> Option<[f32; 3]> {
            let model = host_fwd::unit_model_state(unit);
            let part = model.assets.graphics.part(model.handle, 0, crate::geom::graphic::Tags::Count);
            part.main.is_some().then_some(part.top)
        }
        fn box_top(&mut self, unit: u64) -> [f32; 3] {
            let (cxu, anim) = self.world_owner().inspect(|w| {
                let cxu = rec::unit_in(w, unit).map_or(0, |u| w.units().handle_of_opt(u.unit.mComplexUnit));
                let anim = rec::unit_in(w, cxu).map_or(0, |u| u.complex.mAnimation as usize);
                (cxu, anim)
            });
            let model = host_fwd::unit_model_state(unit);
            let assets = &model.assets;
            let source = assets.graphics.model(model.handle, anim);
            let pt = assets.models.frame(source, host_fwd::unit_frame(cxu)).bounds.top_right_back;
            [pt.x, pt.y, pt.z]
        }
        fn shape_wall(&mut self, complex: u64, corner: i32, raised: i32) {
            crate::units::uu_ffi::shape_wall_in(self.world_owner(), complex, (corner, raised));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ClassId, PlayerId, StatsHandle};
    use crate::world::{player::Player, unit::Unit, unit_class::UnitClass, unit_class_upgrade::UnitClassUpgrade};

    #[test]
    fn only_saved_game_restoration_suppresses_followup_work() {
        let mut published = crate::world::view_tests::FakeWorld::default();
        assert!(playing(None));
        assert!(playing(Some(WorldView::fixture(&published))));
        published.fields.mLoadingSavedGame = true;
        assert!(!playing(Some(WorldView::fixture(&published))));
    }

    #[test]
    fn sight_requires_the_owner_radius_and_this_world_enabled() {
        let mut w = World::new();
        let id = PlayerId::new(1).unwrap();
        let mut player = Box::new(Player::new());
        player.rts.mSaveVisMap = true;
        w.set_player(id, player);
        let mut unit = Box::new(Unit::new(true));
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        unit.rts.mPlayer = Some(id);
        unit.complex.mSight = 3.0;
        let (uid, handle) = w.units_mut().insert(unit, true);
        assert!(View(&w).sight_ready(handle));
        w.enable_sight(false);
        assert!(!View(&w).sight_ready(handle));
        assert!(World::new().sight_updates_enabled);
        w.enable_sight(true);
        w.player_mut(id).unwrap().rts.mSaveVisMap = false;
        assert!(!View(&w).sight_ready(handle));
        w.player_mut(id).unwrap().rts.mSaveVisMap = true;
        w.units_mut().get_mut(uid).unwrap().complex.mSight = 0.0;
        assert!(!View(&w).sight_ready(handle));
    }

    #[test]
    fn only_live_placed_sites_and_deletable_ambient_objects_are_changed() {
        use crate::units::kinds::{EE_CLASS_KIND_AMBIENT, EE_UNIT_CLASS_KINDS};
        let mut w = World::new();
        let class = ClassId::new(4);
        let mut c = UnitClass::new();
        c.fields.mCategory = EE_UNIT_CLASS_KINDS.iter().position(|k| k & EE_CLASS_KIND_AMBIENT != 0).unwrap() as u32;
        c.fields.mIsDeletable = false;
        c.fields.mUnitType = 0;
        w.unit_classes_mut().insert(class, c);
        let (source, a) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let (site, b) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let u = w.units_mut().get_mut(source).unwrap();
        u.unit.mUnitClass = Some(class);
        u.unit.mComplexUnit = Some(site);
        u.unit.mResourceAmount = 27;
        UnitStep::new(&mut w, a, false).pay_placed_site();
        assert!(!View(&w).paid(b));
        w.units_mut().get_mut(source).unwrap().rts.mTileNode = crate::ids::TileNodeHandle::from_u64(source.to_raw());
        UnitStep::new(&mut w, a, false).pay_placed_site();
        assert!(View(&w).paid(b));
        w.units_mut().remove(site);
        let (_, replacement) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        UnitStep::new(&mut w, a, false).pay_placed_site();
        assert!(!View(&w).paid(replacement));
        assert!(!UnitStep::new(&mut w, a, false).prepare_ambient_removal());
        assert_eq!(View(&w).resource_amount(a), 27);
        w.class_mut(class).unwrap().fields.mIsDeletable = true;
        assert!(UnitStep::new(&mut w, a, false).prepare_ambient_removal());
        assert_eq!(View(&w).resource_amount(a), 0);
    }

    #[test]
    fn gate_spots_and_attack_distances_resolve_the_same_live_parts() {
        let mut w = World::new();
        let (a, carrier) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let (b, tail) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let u = w.units_mut().get_mut(a).unwrap();
        u.complex.mNextPart = Some(b);
        u.unit.mComplexUnit = Some(a);
        u.physical_model.location.m[0][3] = 5.;
        let v = w.units_mut().get_mut(b).unwrap();
        v.complex.mPreviousPart = Some(a);
        v.unit.mComplexUnit = Some(b);
        v.physical_model.location.m[0][3] = 8.;
        v.physical_model.location.m[1][3] = 4.;
        assert_eq!(View(&w).gate_positions(tail), [[5., 0., 0.], [8., 4., 0.]]);
        assert_eq!(gate_candidates(&w, w.units().get(b).unwrap(), carrier), [(carrier, 0.), (tail, 25.)]);
        w.units_mut().remove(a);
        w.units_mut().insert(Box::new(Unit::new(true)), true);
        assert_eq!(View(&w).gate_positions(tail), [[0.; 3], [8., 4., 0.]]);
        assert_eq!(gate_candidates(&w, w.units().get(b).unwrap(), tail), [(0, 80.), (0, 80.)]);
    }

    #[test]
    fn attachment_callback_cannot_write_into_a_reused_unit_address() {
        use crate::units::uc_body::UnitEdit;
        let mut world = World::new();
        let (first, unit) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        Attachment::capture(&world, unit).commit(&mut world, UnitEdit::Cloaked(14));
        let target = Attachment::capture(&world, unit);
        let retired = world.units_mut().remove(first).unwrap();
        let (second, address) = world.units_mut().insert(retired.unit, true);
        assert_eq!(address, unit);
        assert_ne!(first, second);
        target.commit(&mut world, UnitEdit::Cloaked(31));
        assert_eq!(world.units().get(second).unwrap().complex.mCloaked, 14);
    }

    #[test]
    fn linked_records_and_edits_stay_in_the_supplied_world() {
        use crate::units::uu_body::Placement;
        let mut w = World::new();
        let class = ClassId::new(4);
        let mut c = UnitClass::new();
        c.fields.mMinRange = 12.5;
        c.fields.mHitPoints = 20;
        c.fields.mIsWall = true;
        c.fields.mIsTower = false;
        w.unit_classes_mut().insert(class, c);
        let stats = w.register_upgrade(UnitClassUpgrade::new(Some(class)));
        let (first, a) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let (second, b) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        let u = w.units_mut().get_mut(first).unwrap();
        u.unit.mUnitClass = Some(class);
        u.unit.mComplexUnit = Some(second);
        u.complex.mNextPart = Some(second);
        u.rts.mUnitID = u32::MAX;
        let v = w.units_mut().get_mut(second).unwrap();
        v.unit.mHitPoints = 15;
        v.unit.mStats = StatsHandle::from_u64(stats);
        v.complex.mPreviousPart = Some(first);
        v.complex.mIsBuilt = true;
        v.complex.mAnimation = 7;
        v.complex.mGarrisonCount = 2;
        v.complex.mGarrisonPopulation = 5;
        let hp = &mut w.upgrade_mut(stats).unwrap().fields.mMaxHitPoints;
        *hp = 50;
        assert_eq!(w.upgrade_max_hp(0, 0.5), None);
        assert_eq!(w.upgrade_max_hp(stats, 0.5), Some(1.2));
        assert_eq!(w.upgrade(stats).unwrap().fields.mMaxHitPoints, 60);
        assert!(!w.change_footprint([2, 3], 1, b, false));
        assert!(w.change_footprint([2, 3], 1, b, true));
        UnitStep::new(&mut w, b, false).ensure_paid();
        use crate::units::cu_records::{Change, Field as UnitField};
        Change::Field(UnitField::ClearGarrison).apply(&mut w, b);
        let garrison = &w.units().get(second).unwrap().complex;
        assert_eq!((garrison.mGarrisonCount, garrison.mGarrisonPopulation), (0, 0));
        assert!(View(&w).paid(b));
        use super::super::uu_body::ClassSummary;
        let profile = ClassSummary::read(ClassSummary::slot(4).unwrap().resolve(&w).unwrap());
        assert_eq!(profile.handle, w.class(unit_in(&w, a).unwrap().unit.mUnitClass.unwrap()).unwrap().as_handle());
        assert!(profile.wall);
        let searcher = unit_in(&w, a).unwrap();
        assert_eq!(
            super::super::uu_search::search_stats(&w, searcher, w.class(searcher.unit.mUnitClass.unwrap())).min_range,
            12.5
        );
        assert!(View(&w).is_wall_not_tower(a));
        assert_eq!(unit_in(&w, a).unwrap().rts.mUnitID, u32::MAX);
        assert_eq!(View(&w).unit_id(a), -1);
        assert_eq!(View(&w).unit_id(0), -2);
        assert!(!View(&w).gate_side_part(a));
        assert!(View(&w).gate_side_part(b));
        assert_eq!(Placement::read(&w, a).next, b);
        assert_eq!(Placement::read(&w, b).previous, a);
        assert!(View(&w).complex_built(a));
        assert_eq!(View(&w).complex_hp(a), 15.);
        use super::super::uu_body::{wall_state, WallState};
        let mut gate = UnitClass::new();
        gate.fields.mCategory = crate::unit_ids::EEUnitCategory::kUnitCategoryGate as u32;
        assert_eq!(wall_state(&w, searcher, w.class(class).unwrap()), Some(WallState::Animation(7)));
        assert_eq!(wall_state(&w, searcher, &gate), Some(WallState::GateCommand(0)));
        assert_eq!(View(&w).complex_max_hp(a), 60.);
        assert_eq!(crate::units::uu_body::Health::read(&w, b).fraction(), 0.25);
        w.units_mut().remove(second);
        UnitStep::new(&mut w, b, false).ensure_paid();
        assert!(View(&w).has_complex(a));
        assert_eq!(View(&w).complex(a), 0);
        assert_eq!(View(&w).complex_max_hp(a), 0.);
        assert_eq!(wall_state(&w, unit_in(&w, a).unwrap(), w.class(class).unwrap()), Some(WallState::Animation(0)));
        assert!(!View(&w).paid(b));
        assert!(super::super::uu_body::ClassSummary::slot(-1).is_none());
    }

    #[test]
    fn search_follows_tile_node_links_in_both_directions() {
        let mut w = World::new();
        let (id, unit) = w.units_mut().insert(Box::new(Unit::new(true)), true);
        assert_eq!(super::super::uu_search::neighbors(w.units(), unit), [0, 0]);
        let u = w.units_mut().get_mut(id).unwrap();
        u.rts.mTileNode = crate::ids::TileNodeHandle::from_u64(id.to_raw());
        u.tile_node = Some(crate::world::unit::RtsUnitLink { next: 0x100, prev: 0x200 });
        assert_eq!(super::super::uu_search::neighbors(w.units(), unit), [0x200, 0x100]);
        w.units_mut().remove(id);
        assert_eq!(super::super::uu_search::neighbors(w.units(), unit), [0, 0]);
    }

    #[test]
    fn enemy_uses_the_observers_flags_and_the_others_player_id() {
        let mut w = World::new();
        let mut make = |id: u8| {
            let pid = PlayerId::new(id).unwrap();
            let mut p = Box::new(Player::new());
            p.rts.mPlayerID = u32::from(id);
            p.saved.mEnemies[2] = 1;
            p.saved.mEnemies[0] = 1;
            w.set_player(pid, p);
            let mut u = Box::new(Unit::new(true));
            u.rts.mPlayer = Some(pid);
            w.units_mut().insert(u, true).1
        };
        let a = make(1);
        let b = make(2);
        let n = make(0);
        use super::super::uu_search::candidate;
        let nature = candidate(&w, unit_in(&w, a).unwrap(), unit_in(&w, n));
        assert!(nature.enemy && nature.nature);
        assert!(candidate(&w, unit_in(&w, a).unwrap(), unit_in(&w, b)).enemy);
        assert!(!candidate(&w, unit_in(&w, b).unwrap(), unit_in(&w, a)).enemy);
        assert!(!candidate(&w, unit_in(&w, a).unwrap(), unit_in(&w, 0)).enemy);
        assert!(!candidate(&w, unit_in(&w, b).unwrap(), unit_in(&w, b)).enemy);
    }

    #[test]
    fn read_records_in_and_sight_switches_isolate_two_independent_worlds() {
        use crate::world::game_hooks::{GameWorld, WorldAccess};
        use std::panic::Location;
        use std::sync::Mutex;

        struct LocalOwner(Mutex<WorldAccess>);
        impl GameWorld for LocalOwner {
            fn read(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                self.0.try_lock().expect("non-reentrant read").read(caller, f);
            }
            fn write(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                self.0.try_lock().expect("non-reentrant write").write(caller, f);
            }
        }

        let make_owner = |sight: f32, resource_amount: i32| {
            let mut w = World::new();
            let pid = PlayerId::new(1).unwrap();
            let mut player = Box::new(Player::new());
            player.rts.mPlayerID = 1;
            player.rts.mSaveVisMap = true;
            w.set_player(pid, player);

            let mut res = Box::new(Unit::new(true));
            res.unit.mResourceAmount = resource_amount;
            let (res_id, res_handle) = w.units_mut().insert(res, true);

            let mut u = Box::new(Unit::new(true));
            u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            u.rts.mPlayer = Some(pid);
            u.rts.mUnitID = 0x0100_0007;
            u.complex.mSight = sight;
            u.complex.mLastResource = Some(res_id);
            let (uid, uhandle) = w.units_mut().insert(u, true);
            w.units_mut().get_mut(uid).unwrap().unit.mComplexUnit = Some(uid);

            (LocalOwner(Mutex::new(WorldAccess::new(w))), uid, uhandle, res_id, res_handle)
        };

        let (owner_a, uid_a, u_a, res_id_a, res_a) = make_owner(5.0, 111);
        let (owner_b, uid_b, u_b, res_id_b, res_b) = make_owner(0.0, 222);
        assert_eq!(uid_a, uid_b);
        assert_eq!(res_id_a, res_id_b);

        assert!(sight_updates_enabled_in(&owner_a));
        assert!(sight_updates_enabled_in(&owner_b));
        assert_eq!(sight_ready_in(&owner_a, u_a), 1);
        assert_eq!(sight_ready_in(&owner_b, u_b), 0);

        // Disabling sight updates in world A leaves world B enabled.
        set_sight_updates_in(&owner_a, false);
        assert!(!sight_updates_enabled_in(&owner_a));
        assert!(sight_updates_enabled_in(&owner_b));
        assert_eq!(sight_ready_in(&owner_a, u_a), 0);

        let (last_a, _) = last_resource_in(&owner_a, u_a);
        let (last_b, _) = last_resource_in(&owner_b, u_b);
        assert_eq!(last_a, res_a);
        assert_eq!(last_b, res_b);
        assert_eq!(read_records_in(&owner_a, |v| v.resource_amount(last_a)), 111);
        assert_eq!(read_records_in(&owner_b, |v| v.resource_amount(last_b)), 222);
    }
}
