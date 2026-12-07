//! Safe Rust entry points for the tech tree, `EEEvent`, and the calamity classes.

use crate::tech::calamity_cast::{self, EeCalamityCast};
use crate::tech::calamity_start;
use crate::tech::calamity_update::{
    self, CalamityHost, EeCalamityCall, EeCalamityParams, EeCalamityReply, EeCalamityState,
};
use crate::tech::contagion::{self, EeCalamityDiscrete};
use crate::tech::tree::{self, EeTechCostInput, SumCostsView};

/// `EETechTreeNode::GetCost`.
pub fn ee_tech_node_cost(input: &EeTechCostInput) -> i32 {
    tree::node_cost(input)
}

/// `EETechTreeEpoch::GetCost`'s scale.
pub fn ee_tech_epoch_cost_scale(
    epochs_advanced: u32,
    later_factor: f32,
    epoch_factor: f32,
    second_factor: f32,
    first_factor: f32,
    scale: f32,
) -> f32 {
    tree::epoch_cost_scale(epochs_advanced, later_factor, epoch_factor, second_factor, first_factor, scale)
}

/// `EETechTreeNode::Load`: the `k`th unit class's cost table (seven costs).
pub fn ee_tech_class_costs(costs: &[i32; 7], k: u32, factors: &[f32; 4]) -> [i32; 7] {
    let factor = tree::class_cost_factor(k, factors);
    tree::class_costs(costs, factor)
}

/// `EETechTree::SumCosts`: adds to the seven `costs`.
pub fn ee_tech_sum_costs(view: &mut impl SumCostsView, id: i32, unit_class: i32, costs: &mut [i32; 7]) {
    tree::sum_costs(view, id, unit_class, costs);
}

struct FnCalamityHost<F>(F);

impl<F: FnMut(&mut EeCalamityState, &EeCalamityCall) -> EeCalamityReply> CalamityHost for FnCalamityHost<F> {
    fn call(&mut self, state: &mut EeCalamityState, call: &EeCalamityCall) -> EeCalamityReply {
        // the target's, the caster's and the map's plain members are the world views' (calamity_views.rs)
        #[cfg(not(test))]
        {
            let mut handle = |op| (self.0)(state, &EeCalamityCall::new(op)).key;
            if let Some(reply) = crate::tech::calamity_views::answer(&mut handle, call) {
                return reply;
            }
        }
        (self.0)(state, call)
    }
}

/// A calamity class's `Update(calamity, elapsed)` (`calamity_update::update`); `state` in and out.
pub fn ee_calamity_update(
    params: &EeCalamityParams,
    state: &mut EeCalamityState,
    elapsed: f32,
    host: impl FnMut(&mut EeCalamityState, &EeCalamityCall) -> EeCalamityReply,
) -> i32 {
    calamity_update::update(&mut FnCalamityHost(host), state, params, elapsed)
}

/// A calamity class's `Start(calamity)` (`calamity_start::start`); `state` in and out; whether it started.
pub fn ee_calamity_start(
    params: &EeCalamityParams,
    state: &mut EeCalamityState,
    host: impl FnMut(&mut EeCalamityState, &EeCalamityCall) -> EeCalamityReply,
) -> bool {
    calamity_start::start(&mut FnCalamityHost(host), state, params)
}

/// A calamity class's `Stop(calamity)` (`calamity_start::stop`); `state` in and out.
pub fn ee_calamity_stop(
    params: &EeCalamityParams,
    state: &mut EeCalamityState,
    host: impl FnMut(&mut EeCalamityState, &EeCalamityCall) -> EeCalamityReply,
) {
    calamity_start::stop(&mut FnCalamityHost(host), state, params)
}

/// `CanCastAt` (`calamity_cast::can_cast_at`) over the cast host.
pub fn ee_calamity_can_cast_at(
    cast: &EeCalamityCast,
    host: impl FnMut(&mut EeCalamityState, &EeCalamityCall) -> EeCalamityReply,
) -> i32 {
    calamity_cast::can_cast_at(&mut FnCalamityHost(host), cast)
}

/// A unit class's `IsValidTarget` (`calamity_cast::valid_target`).
pub fn ee_calamity_valid_target(
    cast: &EeCalamityCast,
    host: impl FnMut(&mut EeCalamityState, &EeCalamityCall) -> EeCalamityReply,
) -> bool {
    calamity_cast::valid_target(&mut FnCalamityHost(host), cast)
}

/// A location class's `IsValidLocation` (`calamity_cast::valid_location`).
pub fn ee_calamity_valid_location(
    cast: &EeCalamityCast,
    host: impl FnMut(&mut EeCalamityState, &EeCalamityCall) -> EeCalamityReply,
) -> bool {
    calamity_cast::valid_location(&mut FnCalamityHost(host), cast)
}

/// `EECalamity::GetDiscreteUpdates` (`contagion::discrete_updates`).
pub fn ee_calamity_discrete_updates(elapsed: f32, discrete: f32) -> EeCalamityDiscrete {
    contagion::discrete_updates(elapsed, discrete)
}

/// The fire's burn on infection (`contagion::fire_burn`).
pub fn ee_contagion_fire_burn(burn: i32, max_hit_points: i32) -> i32 {
    contagion::fire_burn(burn, max_hit_points)
}

/// `EETechTreeNode::NeedsUnitMedia` (`tree::needs_unit_media`).
pub fn ee_tech_needs_unit_media(
    has_class: bool,
    family: i32,
    editor_obsoleted: bool,
    obsolete_epoch: i32,
    start_epoch: i32,
) -> bool {
    tree::needs_unit_media(has_class, family, editor_obsoleted, obsolete_epoch, start_epoch)
}

/// `EETechTreeEpoch::GetBuildTime` (`tree::epoch_build_time`).
pub fn ee_tech_epoch_build_time(is_human: i32, build_time: i32) -> i32 {
    tree::epoch_build_time(is_human, build_time)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::tree::SumCostsNode;

    struct TestView {
        calls: i32,
    }

    impl SumCostsView for TestView {
        fn node(&mut self, id: i32) -> Option<SumCostsNode> {
            (id == 1000).then_some(SumCostsNode {
                id,
                available: true,
                researched: false,
                unit_class: 0,
                prerequisites: [0; 4],
            })
        }
        fn cost(&mut self, _id: i32, resource: i32, _unit_class: i32) -> i32 {
            self.calls += 1;
            resource * 10
        }
        fn class_technology(&mut self, _unit_class: i32) -> i32 {
            tree::TECH_NONE
        }
    }

    #[test]
    fn sum_and_class_costs_through_the_abi() {
        let mut view = TestView { calls: 0 };
        let mut costs = [1i32; 7];
        ee_tech_sum_costs(&mut view, 1000, 5, &mut costs);
        let out = ee_tech_class_costs(&[10, 20, 30, 40, 50, 60, 70], 2, &[2.0, 0.5, 3.0, 4.0]);
        assert_eq!(costs, [1, 1, 21, 31, 41, 51, 61]);
        assert_eq!(view.calls, 5);
        assert_eq!(out, [5, 10, 15, 20, 25, 30, 35]);
    }
}
