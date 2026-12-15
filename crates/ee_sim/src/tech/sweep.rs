//! TSWP and TSUM. Take one player header before checksum verification and
//! use a fresh read for each node. Nothing here calls a gameplay callback.
use super::capture_rec::{node_bytes, tag, tree_bytes, Bytes};
use super::nodes::TreeChecksum;
use super::pricing::PreparedCost;
use super::store::{TechNodeData, TechStore};
use super::tree::{sum_costs, SumCostsNode, SumCostsView, TECH_NONE};
use crate::ids::TechTreeId;
use crate::World;
use std::collections::BTreeSet;

fn indexes_safe(data: &TechNodeData, count: usize) -> bool {
    let count = count as u32;
    (data.unit_class(0) as u32) < count && (!data.fields.mMakesUnit || (data.fields.mUnitClass as u32) < count)
}

/// SumCosts dereferences each id inside the technology range. A missing
/// node or an out-of-range upgrade must skip this part of the sweep.
fn sum_safe(
    store: &TechStore,
    tree: TechTreeId,
    id: i32,
    visiting: &mut BTreeSet<i32>,
    classes: &[Option<i32>],
) -> bool {
    if !(0..TECH_NONE).contains(&id) {
        return true;
    }
    let Some(node) = store.tree_get(tree, id) else { return false };
    if visiting.contains(&id) {
        return true;
    }
    let Some(data) = store.node_data(node) else { return false };
    if !indexes_safe(data, classes.len()) {
        return false;
    }
    visiting.insert(id);
    let d = &data.fields;
    let safe = [d.mPrerequisite1, d.mPrerequisite2, d.mPrerequisite3, d.mPrerequisite4]
        .into_iter()
        .chain(classes.get(data.unit_class(0) as usize).copied().flatten())
        .all(|next| sum_safe(store, tree, next, visiting, classes));
    visiting.remove(&id);
    safe
}

struct Prices<'a> {
    world: &'a World,
    tree: TechTreeId,
    current: Option<PreparedCost>,
}

impl SumCostsView for Prices<'_> {
    fn node(&mut self, id: i32) -> Option<SumCostsNode> {
        self.current = None;
        let s = self.world.tech();
        let node = s.tree_get(self.tree, id)?;
        let data = s.node_data(node).expect("loaded technology");
        let d = &data.fields;
        Some(SumCostsNode {
            id: d.mID,
            unit_class: data.unit_class(0),
            prerequisites: [d.mPrerequisite1, d.mPrerequisite2, d.mPrerequisite3, d.mPrerequisite4],
            available: s.is_available(node),
            researched: s.fields(node).mIsResearched,
        })
    }

    fn cost(&mut self, id: i32, resource: i32, unit_class: i32) -> i32 {
        let price = self.current.get_or_insert_with(|| {
            let node = self.world.tech().tree_get(self.tree, id).expect("live technology");
            PreparedCost::in_world(self.world, node, unit_class)
        });
        price.resource(resource, 1.0)
    }

    fn class_technology(&mut self, class: i32) -> i32 {
        u16::try_from(class)
            .ok()
            .and_then(|index| self.world.class(crate::ids::ClassId::new(index)))
            .map_or(TECH_NONE, |class| class.fields.mTechnology)
    }
}

/// The recursive visits all stay inside sum_costs. Only its outer call
/// emits TSUM, after the individual prices have emitted their TCST rows.
fn sum_record(world: &World, tree: TechTreeId, id: i32, class: i32) -> [i32; 7] {
    let mut costs = [0; 7];
    let mut r = Bytes::default();
    r.i32(world.tech().tree_fields(tree).mPlayerIndex.into()).i32(id.into()).i32(class.into());
    for c in costs {
        r.i32(c.into());
    }
    sum_costs(&mut Prices { world, tree, current: None }, id, class, &mut costs);
    for c in costs {
        r.i32(c.into());
    }
    world.shared.recording.commit(tag(b"TSUM"), &r.0);
    costs
}

/// A player's file order and header remain stable across verification.
/// No world reference survives the error reporting callback.
pub struct Sweep {
    tree: TechTreeId,
    slot: i32,
    ids: Vec<i32>,
    head: Bytes,
    recording: std::sync::Arc<crate::app::capture::Recording>,
}

impl Sweep {
    pub fn prepare(world: &World, player: usize, slot: i32) -> Option<(Self, TreeChecksum)> {
        let tree = world.player(world.player_id_of_addr(player)?)?.objects.mTechnologies?;
        let s = world.tech();
        let fields = s.tree_fields(tree);
        let mut ids: Vec<_> = s.node_keys(tree, None).collect();
        for &epoch in fields.epochs() {
            ids.push(s.node_data(epoch).expect("loaded epoch").fields.mID);
        }
        let mut head = Bytes::default();
        head.u32(0);
        head.0.extend(tree_bytes(fields, fields.mPlayerIndex).0);
        head.u32(ids.len() as u32);
        Some((Self { tree, slot, ids, head, recording: world.shared.recording.clone() }, s.tree_checksum(tree)))
    }

    pub fn write_header(&mut self, checksum: u32) {
        self.head.u32(checksum);
        self.recording.commit(tag(b"TSWP"), &self.head.0);
    }

    pub fn ids(&self) -> &[i32] {
        &self.ids
    }

    pub fn write_node(&self, world: &World, id: i32, classes: &[Option<i32>]) {
        let store = world.tech();
        let Some(node) = store.tree_get(self.tree, id) else { return };
        let data = store.node_data(node).expect("loaded node");
        let f = store.fields(node);
        let mut r = Bytes::default();
        r.u32(1).i32(self.slot.into());
        r.0.extend(node_bytes(f, Some(&data.fields), f.mTree.map(|t| store.tree_fields(t)), store.epochs.count).0);
        r.u32(store.is_available(node) as u32).u32(store.is_obsolete(node) as u32);
        let class = data.unit_class(0);
        r.i32(class.into());
        let safe = indexes_safe(data, classes.len());
        r.u32(safe as u32);
        if safe {
            let price = PreparedCost::in_world(world, node, class);
            for resource in 0..7 {
                for scale in [1.0, 0.75, 1.5] {
                    r.i32(price.resource(resource, scale).into());
                }
            }
        }
        if sum_safe(store, self.tree, id, &mut BTreeSet::new(), classes) {
            let costs = sum_record(world, self.tree, id, class);
            r.u32(1);
            for c in costs {
                r.i32(c.into());
            }
        } else {
            r.u32(0);
        }
        for chunk in self.ids.chunks(32) {
            let mut bits = 0;
            for (j, &other) in chunk.iter().enumerate() {
                if store.node_depends_on(self.tree, node, other) {
                    bits |= 1u32 << j;
                }
            }
            r.u32(bits);
        }
        self.recording.commit(tag(b"TSWP"), &r.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sum_uses_only_the_selected_tree_and_its_unresearched_prerequisites() {
        let mut world = World::new();
        let s = world.tech_mut();
        let tree = s.new_tree();
        let epoch = s.prepare_epoch(tree, 0);
        for (id, cost, prerequisite) in [(1000, 15, 1001), (1001, 23, TECH_NONE)] {
            let n = s.prepare_node(epoch);
            let d = &mut s.node_data_mut(n).unwrap().fields;
            d.mID = id;
            d.mCosts[2] = cost;
            d.mPrerequisite1 = prerequisite;
            d.mPrerequisite2 = TECH_NONE;
            d.mPrerequisite3 = TECH_NONE;
            d.mPrerequisite4 = TECH_NONE;
            let fields = s.fields_mut(n);
            fields.mIsAvailable = true;
            fields.mIsResearched = false;
            fields.mIsObsolete = false;
            fields.mScenEditorObsoleted = false;
            fields.mObsoleteEpoch = 10;
            s.index_database_node(epoch, 0, n);
        }
        assert!(sum_safe(s, tree, 1000, &mut BTreeSet::new(), &[None]));
        let prereq = s.tree_get(tree, 1001).unwrap();
        assert_eq!(sum_record(&world, tree, 1000, 0), [0, 0, 38, 0, 0, 0, 0]);
        world.tech_mut().fields_mut(prereq).mIsResearched = true;
        assert_eq!(sum_record(&world, tree, 1000, 0), [0, 0, 15, 0, 0, 0, 0]);
    }

    #[test]
    fn only_ids_inside_the_tech_range_require_matching_nodes() {
        let mut store = TechStore::default();
        let tree = store.new_tree();
        let mut visiting = BTreeSet::new();
        assert!(sum_safe(&store, tree, -1, &mut visiting, &[]));
        assert!(sum_safe(&store, tree, TECH_NONE, &mut visiting, &[]));
        assert!(!sum_safe(&store, tree, 1001, &mut visiting, &[]));
    }
}
