//! A scenario may cast a calamity immediately or order a group of units to cast it.
//! The latter needs an available technology for each caster's class.

use super::effect_types::TaskTarget;
use super::run_state::{EeScenarioRunLists, EeScenarioRunState};
use crate::tech::calamity_class::{target_kind, ClassSnapshot, EE_CALAMITY_TARGET_LOCATION, EE_CALAMITY_TARGET_UNIT};
use crate::tech::calamity_record::{CastOrder, CastTarget};

/// Index in the scenario calamity table, distinct from the class handle and target type.
#[derive(Clone, Copy)]
pub struct CalamityIndex(pub u32);

pub trait CalamityEffects {
    fn select_calamity(&mut self, kind: CalamityIndex) -> Option<u32>;
    fn can_cast_calamity(&mut self, tile: [i32; 2], target: Option<u32>) -> bool;
    fn cast_calamity(&mut self, kind: CalamityIndex, target: CastTarget);
    fn try_unit_calamity(&mut self, kind: CalamityIndex, handle: u64) -> bool;

    fn collect_calamity_nodes(&mut self, player: u32, kind: CalamityIndex);
    fn task_calamity_target(&mut self, kind: CalamityIndex) -> Option<u32>;
    fn valid_calamity_target(&mut self, caster: u32, target: TaskTarget) -> bool;
    fn order_calamity(&mut self, caster: u32, player: u32, target: TaskTarget);
}

fn select(state: &mut EeScenarioRunState, class: Option<ClassSnapshot>) -> Option<u32> {
    state.mCalamity = class.map_or(0, |c| c.handle);
    class.filter(|c| c.handle != 0).map(|c| target_kind(c.kind))
}

fn immediate_order(class: u32, target: CastTarget) -> CastOrder {
    let caster = if matches!(target, CastTarget::Global) { 0 } else { u32::MAX };
    CastOrder { class, caster, player: 0, target }
}

fn accepts(target_type: u32, target: TaskTarget) -> bool {
    matches!(
        (target_type, target),
        (EE_CALAMITY_TARGET_UNIT, TaskTarget::Unit(_)) | (EE_CALAMITY_TARGET_LOCATION, TaskTarget::Tile(..))
    )
}

fn collect_nodes(lists: &mut EeScenarioRunLists, ids: Vec<i32>, mut available: impl FnMut(i32) -> bool) {
    // Node IDs accumulate across player groups in one effect. Only the filtered
    // list is rebuilt for each group, retaining duplicates and encounter order.
    lists.calamities.clear();
    lists.node_ids.extend(ids);
    for &id in &lists.node_ids {
        if available(id) {
            lists.calamities.push(id);
        }
    }
}

fn cast_destination(target: TaskTarget, unit: impl FnOnce(u32) -> u64) -> (u64, [i32; 2]) {
    match target {
        TaskTarget::Unit(id) => (unit(id), [-10000, -10000]),
        TaskTarget::Tile(x, y) => (0, [x, y]),
    }
}

#[cfg(not(test))]
mod live {
    use super::*;
    use crate::ids::TechNodeId;

    use crate::scenario::{entry::ScenarioGame, host::EeScenarioHost, world_views::ScenarioUnit};
    use crate::tech::{calamity_cast_world, calamity_class::ClassKey};
    use crate::units::{goal_calls, rec};

    use crate::units::{player::PlayerQuery, player_units::Roster};

    fn player_handle(
        scene: crate::scenario::world_views::ScenarioContext<'_>,
        world: &crate::World,
        player: u32,
    ) -> u64 {
        scene.player(player as usize).unwrap_or_else(|| Roster::Slot(player as usize).resolve(world))
    }

    fn node_in(world: &crate::World, handle: u64, id: i32) -> TechNodeId {
        crate::tech::nodes::PlayerTechnology(id).read(world, handle).expect("the tree's tech node")
    }

    struct NodeIds;
    impl PlayerQuery for NodeIds {
        type Output = Vec<i32>;
        fn read(self, w: &crate::World, player: u64) -> Vec<i32> {
            let Some(tree) = crate::tech::nodes::active_tree(w, player) else { return Vec::new() };
            let s = w.tech();
            let mut ids = Vec::new();
            for &epoch in s.tree_fields(tree).epochs() {
                if let Some(lists) = s.lists(epoch) {
                    ids.extend(lists.nodes.keys().copied());
                }
            }
            ids
        }
    }

    impl<G: ScenarioGame> CalamityEffects for EeScenarioHost<'_, G> {
        fn select_calamity(&mut self, kind: CalamityIndex) -> Option<u32> {
            let state = self.ctx.run_state_mut()?;
            let snapshot =
                self.scene.owner().inspect(|world| world.shared.environment.calamities.class(ClassKey::Index(kind.0)));
            select(state, snapshot)
        }

        fn can_cast_calamity(&mut self, [x, y]: [i32; 2], target: Option<u32>) -> bool {
            let Some(state) = self.ctx.run_state_mut() else { return false };
            let p = state.mPoint;
            let cast = self.scene.owner().inspect(|world| {
                let target = target.map_or(0, |id| crate::units::uu_cases::world_unit_in(world, id));
                calamity_cast_world::Cast::prepare(world, [state.mCalamity, 0, target])
            });
            cast.is_some_and(|cast| cast.check(&[p.x, p.y, p.z], [x as u32, y as u32], true) == 0)
        }

        fn cast_calamity(&mut self, kind: CalamityIndex, target: CastTarget) {
            let order = immediate_order(kind.0, target);
            if let Some(pending) = self.scene.owner().inspect(|world| order.prepare(world)) {
                pending.execute();
            }
        }

        fn try_unit_calamity(&mut self, kind: CalamityIndex, handle: u64) -> bool {
            let Some(state) = self.ctx.run_state_mut() else { return false };
            let p = state.mPoint;
            let Some((cast, tile, id)) = self.scene.owner().inspect(|world| {
                let unit = rec::unit_in(world, handle)?;
                let tile = [unit.rts.mTileX as u32, unit.rts.mTileY as u32];
                let cast = calamity_cast_world::Cast::prepare(world, [state.mCalamity, 0, handle])?;
                Some((cast, tile, unit.rts.mUnitID))
            }) else {
                return false;
            };
            if cast.check(&[p.x, p.y, p.z], tile, true) != 0 {
                return false;
            }
            // A permitted attempt counts as seen even if execution fails.
            self.cast_calamity(kind, CastTarget::Unit(id));
            true
        }

        fn collect_calamity_nodes(&mut self, player: u32, kind: CalamityIndex) {
            let Some(state) = self.ctx.run_state_mut() else { return };
            let scene = self.scene;
            let ids = scene.owner().inspect(|w| NodeIds.read(w, player_handle(scene, w, player)));
            collect_nodes(state.lists(), ids, |id| {
                scene.owner().inspect(|w| {
                    let n = node_in(w, player_handle(scene, w, player), id);
                    w.tech().node_data(n).expect("a loaded tech node").fields.mCalamity == kind.0
                        && w.tech().fields(n).mIsAvailable
                })
            });
        }

        fn task_calamity_target(&mut self, kind: CalamityIndex) -> Option<u32> {
            self.select_calamity(kind)
        }

        fn valid_calamity_target(&mut self, caster: u32, target: TaskTarget) -> bool {
            let handle = self.ctx.run_state_mut().expect("effect run").mCalamity;
            if handle == 0 {
                return false;
            }
            let Some(mut cast) = self.scene.owner().inspect(|world| {
                let class = world.shared.environment.calamities.class(ClassKey::Handle(handle))?;
                if !accepts(target_kind(class.kind), target) {
                    return None;
                }
                let caster = ScenarioUnit::PlayerBucket(caster).complex_in(world).map_or(0, |(handle, _)| handle);
                let unit = match target {
                    TaskTarget::Unit(id) => crate::units::uu_cases::world_unit_in(world, id),
                    TaskTarget::Tile(..) => 0,
                };
                Some(calamity_cast_world::Cast::read(world, class, caster, unit, false))
            }) else {
                return false;
            };
            match target {
                TaskTarget::Unit(_) => cast.valid_target(),
                TaskTarget::Tile(x, y) => cast.location(x as u32, y as u32),
            }
        }

        fn order_calamity(&mut self, caster: u32, player: u32, target: TaskTarget) {
            let Some(state) = self.ctx.run_state_mut() else { return };
            let scene = self.scene;
            let Some(technology) = first_compatible(&state.lists().calamities, |id| {
                scene.owner().inspect(|w| {
                    let n = node_in(w, player_handle(scene, w, player), id);
                    let Some(ut) = ScenarioUnit::PlayerBucket(caster)
                        .complex_in(w)
                        .and_then(|(_, cid)| w.units().get(cid))
                        .and_then(|unit| unit.unit.mUnitClass)
                        .and_then(|cid| w.class(cid))
                        .map(|k| k.fields.mUnitType as i32)
                    else {
                        return false;
                    };
                    w.tech().node_data(n).expect("a loaded tech node's data").contains_class(ut)
                })
            }) else {
                return;
            };
            let unit = self.scene.complex_unit(caster);
            let (target, tile) = cast_destination(target, |id| self.scene.saved_unit(id as i32, |_, unit| unit));
            state.mUnitGoal = goal_calls::calamity(true, unit, target, tile, technology);
            activate_cast(self, caster);
        }
    }
}

fn activate_cast(host: &mut impl super::unit_effects::UnitEffects, caster: u32) {
    host.clear_goals(caster, 0);
    host.apply_unit_goal(caster);
    host.unit_action(caster, crate::units::cls_move::k::MV_ACTION_PREPARE_TO_MOVE);
}

fn first_compatible(nodes: &[i32], mut contains: impl FnMut(i32) -> bool) -> Option<i32> {
    nodes.iter().copied().find(|&id| contains(id))
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: super::host::Host> CalamityEffects for T {
    fn select_calamity(&mut self, kind: CalamityIndex) -> Option<u32> {
        if self.record(Trace::CalClass, &[i64::from(kind.0)]) == 0 {
            return None;
        }
        self.record(Trace::CalType, &[i64::from(kind.0)]).try_into().ok()
    }
    fn can_cast_calamity(&mut self, [x, y]: [i32; 2], target: Option<u32>) -> bool {
        self.record(Trace::CalCanCast, &[i64::from(x), i64::from(y), target.map_or(-1, i64::from)]) != 0
    }
    fn cast_calamity(&mut self, kind: CalamityIndex, target: CastTarget) {
        match target {
            CastTarget::Global => self.record(Trace::CalGlobal, &[i64::from(kind.0)]),
            CastTarget::Location(x, y) => {
                self.record(Trace::CalLocation, &[i64::from(kind.0), i64::from(x), i64::from(y)])
            }
            CastTarget::Unit(id) => self.record(Trace::CalUnit, &[i64::from(kind.0), i64::from(id)]),
        };
    }
    fn try_unit_calamity(&mut self, kind: CalamityIndex, handle: u64) -> bool {
        self.record(Trace::CalTryUnit, &[i64::from(kind.0), handle as i64]) != 0
    }
    fn collect_calamity_nodes(&mut self, player: u32, kind: CalamityIndex) {
        self.record(Trace::CalNodes, &[i64::from(player), i64::from(kind.0)]);
    }
    fn task_calamity_target(&mut self, kind: CalamityIndex) -> Option<u32> {
        self.record(Trace::CalTargetKind, &[i64::from(kind.0)]).try_into().ok()
    }
    fn valid_calamity_target(&mut self, caster: u32, target: TaskTarget) -> bool {
        (match target {
            TaskTarget::Unit(id) => self.record(Trace::CalValidTarget, &[i64::from(caster), i64::from(id)]),
            TaskTarget::Tile(x, y) => {
                self.record(Trace::CalValidLocation, &[i64::from(caster), i64::from(x), i64::from(y)])
            }
        }) != 0
    }
    fn order_calamity(&mut self, caster: u32, player: u32, target: TaskTarget) {
        let (id, x, y) = match target {
            TaskTarget::Unit(id) => (i64::from(id), -10000, -10000),
            TaskTarget::Tile(x, y) => (-1, i64::from(x), i64::from(y)),
        };
        self.record(Trace::Cast, &[i64::from(caster), id, x, i64::from(player), y]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::calamity_update::kind;

    #[test]
    fn selected_class_checks_target_shape_and_clears_a_stale_handle_on_a_miss() {
        let mut state = EeScenarioRunState::default();
        let tile = TaskTarget::Tile(-1, 5);
        let unit = TaskTarget::Unit(5);
        for (kind, expected, rejected) in [(kind::PLAGUE, unit, tile), (kind::EARTHQUAKE, tile, unit)] {
            let class = ClassSnapshot { handle: 31, kind, ..Default::default() };
            let target = select(&mut state, Some(class)).unwrap();
            assert_eq!(state.mCalamity, 31);
            assert!(accepts(target, expected));
            assert!(!accepts(target, rejected));
            assert_eq!(select(&mut state, None), None);
            assert_eq!(state.mCalamity, 0);
        }
        assert_eq!(select(&mut state, Some(ClassSnapshot::default())), None);
    }

    #[test]
    fn repeated_groups_refilter_all_ids_in_order_and_stop_on_first_compatible_node() {
        let mut lists = EeScenarioRunLists::default();
        collect_nodes(&mut lists, vec![5, 8], |id| id == 8);
        assert_eq!(lists.calamities, [8]);
        collect_nodes(&mut lists, vec![9, 5, 4], |id| id != 8);
        assert_eq!(lists.calamities, [5, 9, 5, 4]);
        let mut seen = Vec::new();
        let node = first_compatible(&lists.calamities, |id| {
            seen.push(id);
            id == 9 || id == 4
        });
        assert_eq!(node, Some(9));
        assert_eq!(seen, [5, 9]);
        assert_eq!(first_compatible(&lists.calamities, |_| false), None);
    }

    #[test]
    fn immediate_orders_keep_the_scenario_caster_and_player_sentinels() {
        for (target, caster) in
            [(CastTarget::Global, 0), (CastTarget::Unit(7), u32::MAX), (CastTarget::Location(-5, 7), u32::MAX)]
        {
            let order = immediate_order(12, target);
            assert_eq!((order.class, order.caster, order.player), (12, caster, 0));
        }
    }

    #[test]
    fn cast_installs_the_goal_before_starting_movement() {
        use crate::scenario::host::{Host, ScenarioRead};
        struct Recorder(Vec<(Trace, Vec<i64>)>);
        impl Host for Recorder {
            fn read(&mut self, _: ScenarioRead) -> i64 {
                unreachable!()
            }
            fn record(&mut self, op: Trace, args: &[i64]) -> i64 {
                self.0.push((op, args.to_vec()));
                0
            }
        }
        let mut host = Recorder(Vec::new());
        activate_cast(&mut host, 11);
        assert_eq!(
            host.0,
            [(Trace::ClearGoals, vec![11, 0]), (Trace::UnitSetGoal, vec![11]), (Trace::Action, vec![11, 8000])]
        );
    }

    #[test]
    fn cast_goal_preserves_unit_id_and_tile_coordinates() {
        let id = 0xffff_fffe;
        assert_eq!(cast_destination(TaskTarget::Unit(id), u64::from), (u64::from(id), [-10000, -10000]));
        assert_eq!(cast_destination(TaskTarget::Tile(-5, 7), |_| unreachable!()), (0, [-5, 7]));
    }
}
