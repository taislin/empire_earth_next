//! Technology and epoch costs. Snapshot the node, roster and producing class together
//! and release the World before recording prices or following prerequisites.
use crate::ids::TechNodeId;
use crate::tech::store;
use crate::tech::tree::{node_cost, EeTechCostInput};
use ee_data::world_constants::EEWorldConstant as W;

/// `gWorldTable.GetFloatValue(row)`.
fn world_float(row: W) -> f32 {
    ee_data::tables::ee_data_world_entry(row as u32).mFloatValue
}

use crate::tech::capture_rec::{tag, Bytes};
use crate::tech::ffi::ee_tech_epoch_cost_scale;

fn class_has_rally_point(world: &crate::World, index: i32) -> bool {
    use crate::unit_ids::{EEUnitCategory, EEUnitTypeID};
    let Ok(index) = u16::try_from(index) else { return false };
    let Some(view) = crate::world::ClassView::from_world(world, crate::ids::ClassId::new(index)) else { return false };
    let f = &view.unit_class().fields;
    (crate::units::player_views::land_building(&view) && f.mCanSetRallyPoint)
        || ((f.mCategory == EEUnitCategory::kUnitCategoryNavalBuilding as u32
            || f.mCategory == EEUnitCategory::kUnitCategorySpaceBuilding as u32)
            && f.mAirTrafficType != 0)
        || f.mUnitType as i32 == EEUnitTypeID::kUnitTypeCpMissileBase as i32
}

/// Fields needed to price one technology for a given producing class.
/// A class-specific cost table replaces all seven default entries.
struct CostSource {
    costs: [i32; 7],
    technology: i32,
    unit_class: i32,
    product: Option<i32>,
    wonder_epoch: Option<i32>,
    owner: u64,
    player_index: i32,
    current_epoch: i32,
    epochs_advanced: Option<u32>,
}

impl CostSource {
    fn read(store: &store::TechStore, node: TechNodeId, unit_class: i32) -> Self {
        let n = store.node(node).expect("a live tech node");
        let tree = store.tree_fields(n.fields.mTree.expect("a live tech tree"));
        let d = store.node_data(node).expect("a loaded tech node's data");
        Self {
            costs: *d.class_costs(unit_class).unwrap_or(&d.fields.mCosts),
            technology: d.fields.mID,
            unit_class,
            product: d.fields.mMakesUnit.then_some(d.fields.mUnitClass),
            wonder_epoch: (d.fields.mKind == 4 && n.fields.mEpoch != 0).then_some(n.fields.mEpoch),
            owner: tree.mPlayer.raw() as u64,
            player_index: tree.mPlayerIndex,
            current_epoch: tree.mCurrentEpoch,
            epochs_advanced: n.is_epoch().then(|| tree.mCurrentEpoch.wrapping_sub(tree.mStartEpoch) as u32),
        }
    }

    fn prepare(self, world: &crate::World) -> PreparedCost {
        let view = crate::world::WorldView::from_world(world);
        let variant_id = view.as_ref().map_or(0, |v| v.game_options().get().mVariant as usize);
        let variant = (self.product.is_some() || self.epochs_advanced.is_some()).then(|| match &view {
            Some(_) => ee_data::tables::game_variant(variant_id).expect("active world game variant"),
            None => ee_data::tables::game_variant(variant_id).unwrap_or(ee_data::tables::EeDataGameVariantFields {
                mEpochCostFactor: 1.0,
                mFirstEpochCostFactor: 1.0,
                mSecondEpochCostFactor: 1.0,
                mCostSetFactor: 1.0,
                mCostSet: -1,
                ..Default::default()
            }),
        });
        let mut input = EeTechCostInput::default();
        let epoch = self.epochs_advanced.map(|advanced| {
            let variant = variant.as_ref().expect("variant for product or epoch");
            EpochFactors {
                advanced,
                later: variant.mEpochCostFactor,
                second: variant.mSecondEpochCostFactor,
                first: variant.mFirstEpochCostFactor,
            }
        });
        if let Some(product) = self.product {
            input.makes_unit = true;
            let roster = view.as_ref().map(|v| *v.rts().get());
            let owner = if self.owner != 0 {
                self.owner
            } else if let Some(roster) = &roster {
                roster.mPlayers.get(self.player_index as usize).copied().unwrap_or_default() as u64
            } else {
                crate::ids::PlayerId::from_index(self.player_index as usize).map_or(0, |id| world.player_handle(id))
            };
            let player = world.player_by_handle(owner);
            let stats = player.and_then(|p| p.objects.upgrades.get(product as usize)).copied().unwrap_or(0);
            if let Some(epoch) = self.wonder_epoch {
                input.wonder_epoch_scaled = true;
                input.epochs_since = self.current_epoch - epoch;
                // gWorldTable.GetFloatValue(kWorldUnitEpochCostFactor)
                input.epoch_cost_factor = world_float(W::kWorldUnitEpochCostFactor);
            }
            let variant = variant.as_ref().expect("variant for product or epoch");
            // gUnitSetManager.GetSet(cost set) != NULL && ...->Contains(class)
            input.in_cost_set = usize::try_from(variant.mCostSet)
                .ok()
                .is_some_and(|set| crate::app::unit_sets::contains_in(world, set, product as u32));
            if input.in_cost_set {
                input.cost_set_factor = variant.mCostSetFactor;
            }
            input.has_upgrade = stats != 0;
            if stats != 0 {
                input.cost_scale = world.upgrade(stats).map_or(0.0, |s| s.fields.mCostScale);
            }
            let in_roster = match &roster {
                Some(roster) => {
                    roster.mPlayers.iter().take(roster.mNumPlayers as usize).any(|&slot| slot as u64 == owner)
                }
                None => owner != 0 && world.players().any(|(_, p)| p.as_handle() == owner),
            };
            input.jit = player.is_some_and(|p| p.fields.mJITManufacturing)
                && in_roster
                && class_has_rally_point(world, self.unit_class);
            if input.jit {
                // a deathmatch's (resources 4) or the other games' factor
                let deathmatch = view.as_ref().is_some_and(|v| v.game_options().get().mResources == 4);
                input.jit_factor = world_float(if deathmatch {
                    W::kWorldJitManufacturingCostFactorDeathmatch
                } else {
                    W::kWorldJitManufacturingCostFactor
                });
            }
        }
        PreparedCost {
            recording: world.shared.recording.active().then(|| world.shared.recording.clone()),
            input,
            epoch,
            costs: self.costs,
            technology: self.technology,
            player_index: self.player_index,
            current_epoch: self.current_epoch,
            unit_class: self.unit_class,
        }
    }
}

#[derive(Debug, PartialEq)]
struct EpochFactors {
    advanced: u32,
    later: f32,
    second: f32,
    first: f32,
}

#[derive(Debug)]
pub struct PreparedCost {
    recording: Option<std::sync::Arc<crate::app::capture::Recording>>,
    input: EeTechCostInput,
    epoch: Option<EpochFactors>,
    costs: [i32; 7],
    technology: i32,
    player_index: i32,
    current_epoch: i32,
    unit_class: i32,
}

impl PreparedCost {
    pub fn in_world(world: &crate::World, node: TechNodeId, unit_class: i32) -> Self {
        CostSource::read(world.tech(), node, unit_class).prepare(world)
    }

    /// Preserve GetCost's multiplication order and TCST's inner-node then
    /// outer-epoch records, including their distinct scales.
    fn calculate(&self, resource: i32, scale: f32, mut record: impl FnMut(i32, f32, i32)) -> i32 {
        let inner_scale = self
            .epoch
            .as_ref()
            .map_or(scale, |e| ee_tech_epoch_cost_scale(e.advanced, e.later, e.later, e.second, e.first, scale));
        let cost =
            node_cost(&EeTechCostInput { cost: self.costs[resource as usize], scale: inner_scale, ..self.input });
        record(0, inner_scale, cost);
        if self.epoch.is_some() {
            record(1, scale, cost);
        }
        cost
    }

    pub fn resource(&self, resource: i32, scale: f32) -> i32 {
        self.calculate(resource, scale, |kind, scale, cost| {
            if let Some(owner) = &self.recording {
                let mut r = Bytes::default();
                r.i32(kind.into())
                    .i32(self.player_index.into())
                    .i32(self.technology.into())
                    .i32(self.current_epoch.into());
                r.i32(resource.into()).i32(self.unit_class.into()).f32(scale).i32(cost.into());
                owner.commit(tag(b"TCST"), &r.0);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn class_costs_and_fallback_are_owned_before_pricing() {
        let mut store = store::TechStore::default();
        let tree = store.new_tree();
        let n = store.new_node(false);
        let d = store.new_data();
        store.fields_mut(n).mTree = Some(tree);
        store.fields_mut(n).mData = Some(d);
        let data = store.data_mut(d).unwrap();
        data.fields.mID = 1042;
        data.fields.mCosts = [0, 0, 10, 20, 30, 40, 50];
        data.classes.costs.push((7, [0, 0, 3, 4, 5, 6, 7]));
        let special = CostSource::read(&store, n, 7);
        let default = CostSource::read(&store, n, 8);
        drop(store);
        let world = crate::World::new();
        let special = special.prepare(&world);
        let default = default.prepare(&world);
        for resource in 2..7 {
            let mut observed = Vec::new();
            assert_eq!(special.calculate(resource, 1.0, |k, s, c| observed.push((k, s, c))), resource + 1);
            assert_eq!(observed, [(0, 1.0, resource + 1)]);
            assert_eq!(default.calculate(resource, 1.0, |_, _, _| {}), (resource - 1) * 10);
        }
    }

    #[test]
    fn epoch_capture_records_the_adjusted_node_before_the_epoch() {
        let cost = PreparedCost {
            recording: None,
            input: EeTechCostInput::default(),
            costs: [0, 0, 100, 0, 0, 0, 0],
            epoch: Some(EpochFactors { advanced: 1, later: 2.0, second: 0.75, first: 0.25 }),
            technology: 2,
            player_index: 1,
            current_epoch: 1,
            unit_class: 35,
        };
        let mut calls = Vec::new();
        assert_eq!(cost.calculate(2, 0.5, |k, s, c| calls.push((k, s, c))), 75);
        assert_eq!(calls, [(0, 0.75, 75), (1, 0.5, 75)]);
    }

    #[test]
    fn the_cost_input_defaults_to_no_unit_factors() {
        let input = EeTechCostInput { cost: 50, scale: 1.0, ..EeTechCostInput::default() };
        assert!(!input.makes_unit && !input.jit && !input.in_cost_set);
        assert_eq!(input.epochs_since, 0);
    }
}
