//! Live effects on units, player upgrades, technologies and media.
//! Unit and technology mutations may re-enter the event engine.

use crate::ids::{StatsHandle, TechNodeId};
use crate::scenario::event::*;
use crate::tech::{nodes::ActiveTree, tree_objects as to};
use crate::units::player::PlayerQuery;
use crate::units::upgrade_media::MediaSlot;
use std::num::NonZeroUsize;

impl<C: crate::scenario::effect_bindings::EffectBindings> EventEffects for EeScenarioEvGame<'_, C> {
    fn loading(&mut self) -> bool {
        self.scene.view.is_some_and(|w| w.loading_saved_game())
    }
    fn player(&mut self, index: i32) -> u64 {
        self.scene.player(index as usize).unwrap_or_default()
    }
    fn player_id(&mut self, player: u64) -> u32 {
        self.scene.owner().inspect(|w| w.player_by_handle(player).map_or(0, |p| p.raw_id()))
    }
    fn current_player(&mut self) -> u64 {
        self.scene.view.and_then(|v| v.current_player()).map_or(0, |p| p.handle())
    }
    fn class_info(&mut self, index: u32) -> Option<EventClass> {
        self.scene.owner().inspect(|w| w.unit_classes().at(index as usize).map(EventClass::from))
    }
    fn upgrade(&mut self, player: u64, index: usize) -> Option<StatsHandle> {
        self.scene.owner().inspect(|w| StatsHandle::from_u64(*w.player_by_handle(player)?.objects.upgrades.get(index)?))
    }
    fn unit_state(&mut self, unit: u64) -> EventUnit {
        self.scene.owner().inspect(|w| EventUnit::read(w, unit))
    }
    fn first_unit(&mut self, player: u64) -> u64 {
        self.scene.owner().inspect(|w| {
            w.player_by_handle(player)
                .and_then(|p| crate::world::PlayerView::from_player(p).first_unit_in(w))
                .map_or(0, |u| u.handle())
        })
    }
    fn unit_handles(&mut self, player: u64) -> Vec<u64> {
        self.scene.owner().inspect(|w| {
            let Some(p) = w.player_by_handle(player) else { return Vec::new() };
            crate::world::PlayerView::from_player(p).units_in(w).map(|u| u.handle()).collect()
        })
    }
    fn pending(&mut self, player: u64, index: usize) -> Option<u64> {
        self.scene.owner().inspect(|world| {
            let p = crate::world::PlayerView::from_player(world.player_by_handle(player)?);
            (index < p.pending_units_len()).then(|| p.pending_unit_handle(index))
        })
    }
    fn tree_node(&mut self, player: u64, technology: i32) -> Option<TechNodeId> {
        self.scene.owner().inspect(|w| crate::tech::nodes::PlayerTechnology(technology).read(w, player))
    }
    fn node_class(&mut self, node: TechNodeId) -> u32 {
        self.scene
            .owner()
            .inspect(|world| world.tech().node_data(node).expect("live node data").fields.mUnitClass as u32)
    }
    fn conversion_source(&mut self, player: u64, source: ConversionSource) -> Option<(u32, bool)> {
        self.scene.owner().inspect(|w| source.read(w, player))
    }
    fn research(&mut self, node: TechNodeId) -> i32 {
        let owner = self.scene.owner();
        let tree = owner.inspect(|world| crate::tech::nodes::BoundTree::of_node(world, node));
        tree.map_or(0, |t| t.walk_in(owner).research_node_now(node))
    }
    fn tree_media(&mut self, player: u64, media: i32) {
        self.scene.owner().update(|world| {
            let tree = world
                .player_id_of_addr(player as usize)
                .and_then(|slot| world.player(slot))
                .and_then(|p| p.objects.mTechnologies)
                .expect("live tech tree");
            world.tech_mut().tree_fields_mut(tree).mMediaID = media;
        });
    }
    fn media_target(&mut self, player: u64, effect: &EeScenarioEvEffect, id: i32) -> Option<(EventClass, StatsHandle)> {
        self.scene.owner().inspect(|w| MediaTarget { effect, id }.read(w, player))
    }
    fn make_area_effects(&mut self, complex: u64) {
        crate::units::cu_world::make_area_effects(&mut crate::units::cu_body::game::Game::default(), complex);
    }
    fn sight(&mut self, unit: u64, on: bool) {
        if on {
            crate::units::unit_calls::shims::sight_on_here(unit as usize)
        } else {
            crate::units::unit_calls::shims::sight_off_here(unit as usize)
        }
    }
    fn set_flight(&mut self, unit: u64, value: i32) {
        self.scene.edit_complex(unit, |u| {
            if u.complex.mFlightTime != value {
                u.complex.mFlightTime = value;
            }
        });
    }
    fn set_hit_points(&mut self, unit: u64, value: i32) {
        crate::units::eu_body::game::set_hit_points(unit, i64::from(value));
    }
    fn set_button(&mut self, node: TechNodeId, button: u32) {
        to::set_button(self.scene.owner(), node, button);
    }
    fn button(&mut self, index: u32) -> Option<NonZeroUsize> {
        NonZeroUsize::new(ee_data::db_tables::buttons().at(index as usize))
    }
    fn class_media(&mut self, target: ClassTarget, slot: MediaSlot, value: NonZeroUsize) {
        let active = self.scene.owner().inspect(|world| {
            let handle = target.upgrade_in(world)?;
            world.upgrade(handle.raw_u64()).map(|_| handle)
        });
        if let Some(handle) = active {
            crate::units::upgrade_media::game::set_slot(handle, slot, value.get() as u64);
        }
    }
    fn group_starts_with(&mut self, player: u64, index: usize, class: u64) -> bool {
        self.scene.owner().inspect(|w| {
            w.player_by_handle(player)
                .and_then(|player| player.objects.mGroups.get(index))
                .and_then(|handle| w.groups().get_raw(handle.raw() as u64))
                .and_then(|group| group.units.first())
                .is_some_and(|&first| {
                    first != 0
                        && crate::world::UnitView::from_world_handle(w, first)
                            .and_then(|unit| unit.class_in(w))
                            .is_some_and(|c| c.handle() == class)
                })
        })
    }
    fn refresh_group(&mut self, group: usize) {
        if let Some(ui) = self.owner.ui.current() {
            ui.saved_group(group as i64);
        }
    }
    fn background(&mut self) {
        if let Some(ui) = self.owner.ui.current() {
            ui.background_media();
        }
    }
    fn model(&mut self, index: u32) -> Option<NonZeroUsize> {
        NonZeroUsize::new(ee_data::db_tables::media().at(index as usize) as usize)
    }
    fn upgrade_model(&mut self, upgrade: StatsHandle) -> u64 {
        self.scene.owner().inspect(|world| world.upgrade(upgrade.raw_u64()).map_or(0, |upgrade| upgrade.model_handle()))
    }
    fn swap_graphic(&mut self, unit: u64, old: u64, model: NonZeroUsize) {
        crate::units::cu_life::swap_graphic(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            old,
            model.get() as u64,
        );
    }
    fn sound(&mut self, index: i32) -> Option<NonZeroUsize> {
        NonZeroUsize::new(C::scenario_sound(index as u32))
    }
    fn play(&mut self, sound: NonZeroUsize) {
        C::play_scenario_sound(sound.get());
    }
    fn obsolete(&mut self, player: u64, technology: i32) {
        let owner = self.scene.owner();
        if let Some(tree) = owner.inspect(|w| ActiveTree.read(w, player)) {
            tree.walk_in(owner).make_obsolete(technology);
        }
    }
    fn prerequisite(&mut self, player: u64, technology: i32, id: i32) {
        let owner = self.scene.owner();
        if let Some(tree) = owner.inspect(|w| ActiveTree.read(w, player)) {
            tree.walk_in(owner).require(technology, id);
        }
    }
    fn change_max_hp(
        &mut self,
        upgrade: Option<StatsHandle>,
        base: i32,
        values: &crate::tech::effects::EeTechEffectValues,
    ) -> (u32, i32) {
        let handle = StatsHandle::opt_u64(upgrade);
        self.scene.owner().update(|world| {
            let unit_type = world
                .upgrade(handle)
                .and_then(|u| u.class_id())
                .and_then(|id| world.class(id))
                .map_or(0, |c| c.fields.mUnitType);
            let factor = crate::units::player_civ::variant_factor(world, unit_type);
            change_max_hp(world.upgrade_mut(handle).map(|u| &mut u.fields), base, factor, values)
        })
    }
    fn replace_queued(&mut self, player: u64, class: u64, technology: i32) {
        crate::units::uu_body::replace_queued_technology(
            &mut crate::units::uu_body::game::host(),
            player,
            class,
            i64::from(technology),
        );
    }
    fn replace_unit(&mut self, request: crate::units::uu_body::Replacement) -> u64 {
        crate::units::uu_body::game::replace_for_player(request, &mut C::unit_action)
    }
}
