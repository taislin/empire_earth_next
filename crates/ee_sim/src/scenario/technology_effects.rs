//! Scenario changes to a player's technology tree and computer-player behavior.

use super::aivar::{EeScenarioAiWrite, EE_SCENARIO_AI_CALL_NEXT_ATTACK_TIME_NOW, EE_SCENARIO_AI_KIND_CALL};
use super::effect_types::{AiToggle, Favorite};
use crate::cp::fields::EeCpFields;
use crate::ids::{ScenarioElementId, ScenarioManagerId};

pub trait TechnologyEffects {
    fn add_technology(&mut self, player: i32);
    fn remove_technology(&mut self, player: i32);
    fn queue_technology_effect(&mut self);
    fn player_is_human(&mut self, player: i32) -> bool;
    fn set_ai_toggle(&mut self, player: i32, toggle: AiToggle, on: bool);
    fn set_ai_favorite(&mut self, player: i32, slot: Favorite, class: u32);
    fn store_ai_variable(&mut self, player: i32, write: EeScenarioAiWrite);
    fn queue_ai_effect(&mut self, player_choice: u32);
}

// The production world route had no EpochCount handler and returned zero.
// Keep that comparison separate from the real obsolete epoch stored on a node.
const ADD_EPOCH_BOUND: i32 = 0;

#[derive(Debug, PartialEq)]
enum Epoch<T> {
    Research,
    Available,
    Extend(T, i32, i32),
}

fn unlock_epoch<T>(tech: i32, epoch_bound: i32, range: impl FnOnce() -> (T, i32, i32)) -> Epoch<T> {
    if tech >= epoch_bound {
        return Epoch::Research;
    }
    let (tree, start, end) = range();
    if end < tech {
        Epoch::Extend(tree, start, tech)
    } else {
        Epoch::Available
    }
}

fn allow_wonders(tree: &mut crate::tech::nodes::EeTechTreeFields, kind: i32) {
    const NODE_WONDER: i32 = 4;
    if kind == NODE_WONDER {
        tree.mEpochsBeforeWonders = 0;
    }
}

fn update_toggle(fields: &mut EeCpFields, toggle: AiToggle, on: bool) {
    match toggle {
        AiToggle::Active => unreachable!("activation runs the computer player's setter"),
        AiToggle::Cheating => fields.mIsCheating = on,
        AiToggle::Attack => fields.mCanAttack = on,
        AiToggle::Defense => fields.mCanDefend = on,
        AiToggle::Building => fields.mCanBuild = on,
        AiToggle::Exploration => fields.mCanExplore = on,
        AiToggle::IgnoreOthers => fields.mIgnoreOthers = on,
        AiToggle::Gathering => fields.mCanGather = on,
    }
}

fn update_favorite(fields: &mut EeCpFields, slot: Favorite, class: u32) {
    match slot {
        Favorite::Air => fields.mFavoriteAirType = class,
        Favorite::Land => fields.mFavoriteLandType = class,
        Favorite::Sea => fields.mFavoriteSeaType = class,
    }
}

/// The clock setter can re-enter the world. Never acquire a fields borrow for it.
fn apply_ai_write(
    write: EeScenarioAiWrite,
    next_attack_now: impl FnOnce(),
    update: impl FnOnce(&mut dyn FnMut(&mut EeCpFields)),
) {
    if write.kind == EE_SCENARIO_AI_KIND_CALL && write.field == EE_SCENARIO_AI_CALL_NEXT_ATTACK_TIME_NOW {
        next_attack_now();
    } else {
        update(&mut |fields| super::ai_store::store(fields, &write, &mut || {}));
    }
}

/// Preserve the temporary effect's allocation and lifetime. The pending list
/// takes a second, independent copy and may decline it while the manager is busy.
fn queue_for_player(
    s: &mut super::store::ScenarioStore,
    manager: ScenarioManagerId,
    source: Option<ScenarioElementId>,
    player_choice: u32,
) {
    use super::lists::ScenarioElementKind;
    let copy = s.new_element(ScenarioElementKind::Effects);
    if let Some((dst, src)) = source.filter(|&id| id != copy).and_then(|id| s.get2_mut(copy, id)) {
        dst.as_effect_mut().unwrap().copy_from(src.as_effect().unwrap());
    }
    s.element_mut(copy).unwrap().as_effect_mut().unwrap().mFields.mPlayer = player_choice;
    s.add_pending_copy(manager, Some(copy));
    s.remove_element(copy);
}

#[cfg(not(test))]
mod live {
    use super::*;
    use crate::cp::player_game::{ee_cp_pl_set_active, ee_cp_pl_set_next_attack_time};
    use crate::ids::TechNodeId;
    use crate::scenario::{effect_bindings, entry, host::EeScenarioHost, world_views};
    use crate::tech::{
        nodes::{active_tree, ActiveTree, BoundTree, PlayerTechnology},
        tree_objects as trees,
    };
    use crate::units::player::PlayerQuery;
    use crate::units::player_kind::{kind_of, EeUnitsPlayerKindTag};

    // A tree walk or media load can call into the game. Resolve the current
    // player tree and generation-checked node again after each such call.
    struct Technology<'a> {
        scene: world_views::ScenarioContext<'a>,
        player: i32,
        source: Option<ScenarioElementId>,
    }

    impl Technology<'_> {
        fn technology(&self, world: &crate::World) -> i32 {
            effect_bindings::effect_technology(world.scenario(), self.source).unwrap_or_default()
        }

        fn player_handle(&self) -> u64 {
            self.scene.player(self.player as usize).unwrap_or_default()
        }

        fn node(&self, world: &crate::World) -> TechNodeId {
            PlayerTechnology(self.technology(world)).read(world, self.player_handle()).expect("the tree's tech node")
        }

        fn pending_media(&self) -> Option<i32> {
            let player = self.player_handle();
            self.scene.owner().inspect(|world| {
                let tech =
                    effect_bindings::effect_technology(world.scenario(), self.source).expect("the running effect");
                let node = PlayerTechnology(tech).read(world, player).expect("the tree's tech node");
                trees::needed_unit_media(world, node).filter(|_| !world.tech().fields(node).mIsUnitMediaLoaded)
            })
        }

        fn action_node(&self, world: &crate::World) -> Option<(BoundTree, TechNodeId)> {
            let node = self.node(world);
            Some((BoundTree::of_node(world, node)?, node))
        }

        fn add(&self) {
            let owner = self.scene.owner();
            let epoch = owner.inspect(|world| {
                unlock_epoch(self.technology(world), ADD_EPOCH_BOUND, || {
                    let id = active_tree(world, self.player_handle()).expect("the player's technology tree");
                    let tree = world.tech().tree_fields(id);
                    (BoundTree::resolve(world, id), tree.mStartEpoch, tree.mEndEpoch)
                })
            });
            if let Epoch::Extend(Some(tree), start, tech) = &epoch {
                tree.walk_in(owner).reset_epoch_range(*start, *tech);
            }
            if let Some((tree, node)) = owner.inspect(|world| self.action_node(world)) {
                tree.walk_in(owner).make_available(node);
            }
            if !matches!(epoch, Epoch::Research) {
                return;
            }
            let action = owner.update(|world| {
                let count = world.tech().epoch_count();
                let node = self.node(world);
                let fields = world.tech_mut().fields_mut(node);
                fields.mEpoch = 0;
                fields.mObsoleteEpoch = count;
                Some((BoundTree::of_node(world, node)?, node))
            });
            if let Some((tree, node)) = action {
                tree.walk_in(owner).set_editor_obsoleted(node, false, false);
            }
            if let Some((tree, node)) = owner.inspect(|world| self.action_node(world)) {
                tree.walk_in(owner).set_obsolete(node, false);
            }
            let media = self.pending_media();
            if let Some(class) = media {
                crate::units::host_fwd::player_class_media(
                    self.scene.player(self.player as usize).unwrap_or_default(),
                    class,
                    crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
                );
            }
            let player = self.player_handle();
            let (tree, technology) = owner.update(|world| {
                let technology = self.technology(world);
                let id = active_tree(world, player).expect("the player's technology tree");
                let store = world.tech_mut();
                let node = store.tree_get(id, technology).expect("the tree's tech node");
                if media.is_some() {
                    store.fields_mut(node).mIsUnitMediaLoaded = true;
                }
                let kind = store.node_data(node).expect("live node data").fields.mKind;
                allow_wonders(store.tree_fields_mut(id), kind);
                (BoundTree::resolve(world, id), technology)
            });
            if let Some(tree) = tree {
                tree.walk_in(owner).research(technology, None);
            }
        }

        fn remove(&self) {
            let owner = self.scene.owner();
            let player = self.scene.player(self.player as usize).unwrap_or_default();
            let class = owner.inspect(|world| {
                let technology = self.technology(world);
                let owner = crate::world::PlayerView::from_world_handle(world, player).expect("a scenario player");
                let tree = owner.player().objects.mTechnologies.expect("the player's technology tree");
                let node = world.tech().tree_get(tree, technology).expect("the tree's tech node");
                let data = &world.tech().node_data(node).expect("live node data").fields;
                if !data.mMakesUnit {
                    return None;
                }
                world.unit_classes().handle_at(usize::try_from(data.mUnitClass).ok()?)
            });
            if let Some(class) = class {
                crate::units::uu_body::replace_queued_technology(
                    &mut crate::units::uu_body::game::host(),
                    player,
                    class,
                    100000,
                );
            }
            let action =
                owner.inspect(|world| Some((ActiveTree.read(world, self.player_handle())?, self.technology(world))));
            if let Some((tree, technology)) = action {
                tree.walk_in(owner).make_obsolete(technology);
            }
        }
    }

    impl<G: entry::ScenarioGame> TechnologyEffects for EeScenarioHost<'_, G> {
        fn add_technology(&mut self, player: i32) {
            Technology {
                scene: self.scene,
                player,
                source: ScenarioElementId::from_raw(self.ctx.host().effect as usize as u64),
            }
            .add();
        }
        fn remove_technology(&mut self, player: i32) {
            Technology {
                scene: self.scene,
                player,
                source: ScenarioElementId::from_raw(self.ctx.host().effect as usize as u64),
            }
            .remove();
        }
        fn queue_technology_effect(&mut self) {
            let source = entry::opt_elem_id(self.ctx.host().effect);
            entry::edit_current_scenario(self.scene, |s, manager| s.add_pending_copy(manager, source));
        }
        fn player_is_human(&mut self, player: i32) -> bool {
            kind_of(self.scene.player(player as usize).unwrap_or_default()) == EeUnitsPlayerKindTag::Human
        }
        fn set_ai_toggle(&mut self, player: i32, toggle: AiToggle, on: bool) {
            if toggle == AiToggle::Active {
                ee_cp_pl_set_active(self.scene.player(player as usize).unwrap_or_default(), on);
            } else {
                self.scene.edit_computer(player.into(), &mut |fields| update_toggle(fields, toggle, on));
            }
        }
        fn set_ai_favorite(&mut self, player: i32, slot: Favorite, class: u32) {
            self.scene.edit_computer(player.into(), &mut |fields| update_favorite(fields, slot, class));
        }
        fn store_ai_variable(&mut self, player: i32, write: EeScenarioAiWrite) {
            apply_ai_write(
                write,
                || {
                    let time = self.scene.view.map_or(0, |view| view.game_time() as u32);
                    ee_cp_pl_set_next_attack_time(self.scene.player(player as usize).unwrap_or_default(), time);
                },
                |edit| self.scene.edit_computer(player.into(), edit),
            );
        }
        fn queue_ai_effect(&mut self, player_choice: u32) {
            let source = entry::opt_elem_id(self.ctx.host().effect);
            entry::edit_current_scenario(self.scene, |s, manager| queue_for_player(s, manager, source, player_choice));
        }
    }
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: super::host::Host> TechnologyEffects for T {
    fn add_technology(&mut self, player: i32) {
        self.record(Trace::TechAdd, &[i64::from(player)]);
    }
    fn remove_technology(&mut self, player: i32) {
        self.record(Trace::TechRemove, &[i64::from(player)]);
    }
    fn queue_technology_effect(&mut self) {
        self.record(Trace::AddPending, &[]);
    }
    fn player_is_human(&mut self, player: i32) -> bool {
        self.record(Trace::PlayerIsHuman, &[i64::from(player)]) != 0
    }
    fn set_ai_toggle(&mut self, player: i32, toggle: AiToggle, on: bool) {
        self.record(Trace::AiToggle, &[i64::from(player), toggle as i64, i64::from(on)]);
    }
    fn set_ai_favorite(&mut self, player: i32, slot: Favorite, class: u32) {
        self.record(Trace::AiFavorite, &[i64::from(player), slot as i64, i64::from(class)]);
    }
    fn store_ai_variable(&mut self, player: i32, write: EeScenarioAiWrite) {
        self.record(
            Trace::AiStore,
            &[
                i64::from(player),
                i64::from(write.kind),
                i64::from(write.field),
                i64::from(write.long_value),
                i64::from(write.float_value.to_bits()),
            ],
        );
    }
    fn queue_ai_effect(&mut self, player_choice: u32) {
        self.record(Trace::AddPendingPlayer, &[i64::from(player_choice)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::{aivar, lists::ScenarioElementKind, store};

    #[test]
    fn epochs_and_wonders_use_separate_unlock_rules() {
        let mut tree =
            crate::tech::nodes::EeTechTreeFields { mEndEpoch: 1, mEpochsBeforeWonders: 4, ..Default::default() };
        let range = || (42, tree.mStartEpoch, tree.mEndEpoch);
        let no_read = || -> (i32, i32, i32) { panic!("non-epoch read") };
        assert_eq!(unlock_epoch(3, ADD_EPOCH_BOUND, no_read), Epoch::Research);
        assert_eq!(unlock_epoch(3, 15, range), Epoch::Extend(42, 0, 3));
        assert_eq!(unlock_epoch(1, 15, range), Epoch::Available);
        assert_eq!(unlock_epoch(300, 15, no_read), Epoch::Research);
        allow_wonders(&mut tree, 0);
        assert_eq!(tree.mEpochsBeforeWonders, 4);
        allow_wonders(&mut tree, 4);
        assert_eq!(tree.mEpochsBeforeWonders, 0);
    }

    #[test]
    fn attack_time_uses_the_clock_without_borrowing_fields() {
        let mut fields = EeCpFields::default();
        let value = EeScenarioAiWrite {
            kind: aivar::EE_SCENARIO_AI_KIND_LONG,
            field: aivar::long::MAX_FLAME_THROWERS,
            long_value: 12,
            ..Default::default()
        };
        apply_ai_write(value, || panic!("unexpected clock"), |edit| edit(&mut fields));
        assert_eq!(fields.mMaxFlameThrowers, 12);
        let now = EeScenarioAiWrite {
            kind: EE_SCENARIO_AI_KIND_CALL,
            field: EE_SCENARIO_AI_CALL_NEXT_ATTACK_TIME_NOW,
            ..Default::default()
        };
        let mut called = false;
        apply_ai_write(now, || called = true, |_| panic!("unexpected fields borrow"));
        assert!(called);
    }

    #[test]
    fn toggles_and_favorites_update_only_the_chosen_setting() {
        let mut f = EeCpFields::default();
        let settings = [
            AiToggle::Cheating,
            AiToggle::Attack,
            AiToggle::Defense,
            AiToggle::Building,
            AiToggle::Exploration,
            AiToggle::IgnoreOthers,
            AiToggle::Gathering,
        ];
        for toggle in settings {
            update_toggle(&mut f, toggle, false);
        }
        for (i, toggle) in settings.into_iter().enumerate() {
            update_toggle(&mut f, toggle, true);
            let actual =
                [f.mIsCheating, f.mCanAttack, f.mCanDefend, f.mCanBuild, f.mCanExplore, f.mIgnoreOthers, f.mCanGather];
            assert_eq!(actual, std::array::from_fn(|j| i == j));
            update_toggle(&mut f, toggle, false);
        }
        for (slot, class) in [(Favorite::Air, 8), (Favorite::Land, 12), (Favorite::Sea, 24)] {
            update_favorite(&mut f, slot, class);
        }
        assert_eq!((f.mFavoriteAirType, f.mFavoriteLandType, f.mFavoriteSeaType), (8, 12, 24));
    }

    #[test]
    fn deferred_ai_effect_overrides_only_its_own_player_choice() {
        let manager = store::new_manager();
        let source = store::new_element(ScenarioElementKind::Effects);
        store::with_effect_mut(source, |e| {
            e.mFields.mPlayer = 4;
            e.mFields.mIntValue1 = 39;
        });
        crate::scenario::world_views::write_world(|world| {
            queue_for_player(world.scenario_mut(), manager, Some(source), 7)
        });
        crate::scenario::world_views::write_world(|world| {
            queue_for_player(world.scenario_mut(), manager, Some(source), 9)
        });
        store::with_manager_mut(manager, |m| m.fields.mB234 = true);
        crate::scenario::world_views::write_world(|world| {
            queue_for_player(world.scenario_mut(), manager, Some(source), 10)
        });
        assert_eq!(store::with_effect(source, |e| e.mFields.mPlayer), Some(4));
        store::remove_element(source);
        let pending = store::with_manager(manager, |m| m.lists.list(ScenarioElementKind::Pending).to_vec()).unwrap();
        assert_eq!(pending.len(), 2);
        for (id, choice) in pending.into_iter().zip([7, 9]) {
            assert_eq!(store::with_effect(id, |e| (e.mFields.mPlayer, e.mFields.mIntValue1)), Some((choice, 39)));
        }
        store::remove_manager(manager);
    }
}
