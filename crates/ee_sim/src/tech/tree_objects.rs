//! The tech tree's objects (player/tech lane, round 3; sim-records lane): the nodes and epochs, their data and an
//! epoch's lists are owned by the world's tech store (store.rs) and named by [`TechNodeId`]; a tree's epoch list
//! (`mEpochs`, was a C++ vector of owners) holds the epochs' ids. The store resolves a node's epoch from the id tables
//! (tech_ids.rs), then the epoch itself or one of its nodes.
//!
//! Player-tree construction, copying and destruction live in tree_lifecycle.rs.
#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::ids::{TechNodeId, TechTreeId};
use crate::tech::nodes::EeTechTreeFields;
use crate::tech::store::{self, TechNodeData};
use crate::units::{player::PlayerQuery, player_units::Roster};

/// The handle of a node passed through an integer host argument ([`TechNodeId::to_raw`]; 0 for none).
pub fn handle(n: Option<TechNodeId>) -> i64 {
    n.map_or(0, |n| n.to_raw() as i64)
}

/// The node an integer host argument names ([`handle`]; None for 0).
pub fn from_handle(h: i64) -> Option<TechNodeId> {
    TechNodeId::from_raw(h as u64)
}

/// Reads fields of a live tech tree handle ([`TechTreeId::to_raw`]).
pub fn with_tree<R>(t: usize, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
    let id = TechTreeId::from_raw(t as u64).expect("live tech tree");
    store::with(|s, _| f(s.tree_fields(id)))
}

/// Reads a node's data, if it has some.
pub fn with_node_data<R>(n: TechNodeId, f: impl FnOnce(&TechNodeData) -> R) -> Option<R> {
    store::with(|s, _| s.node_data(n).map(f))
}

impl store::TechStore {
    pub fn delete_data(&mut self, node: TechNodeId) {
        if let Some(data) = self.fields_mut(node).mData.take() {
            self.remove_data(data);
        }
    }
}

impl EeTechTreeFields {
    /// `mEpochs`: the epochs, in order.
    pub fn epochs(&self) -> &[TechNodeId] {
        self.mEpochs.as_deref().map_or(&[], |v| v.as_slice())
    }
    /// The epoch list to change (made on first use).
    pub fn epochs_mut(&mut self) -> &mut Vec<TechNodeId> {
        self.mEpochs.get_or_insert_with(Box::default)
    }
    /// `&mEpochs[i]` (None past the list).
    pub fn epoch(&self, i: i64) -> Option<TechNodeId> {
        usize::try_from(i).ok().and_then(|i| self.epochs().get(i).copied())
    }
    /// The epoch list taken out of the tree (its destructor frees the epochs, in order).
    pub fn take_epochs(&mut self) -> Vec<TechNodeId> {
        self.mEpochs.take().map_or_else(Vec::new, |v| *v)
    }
}

/// A tree's integer handle (the tree bodies' and the walks' argument: its id's `to_raw`; 0 for none).
pub fn tree_raw(tree: Option<TechTreeId>) -> usize {
    tree.map_or(0, |t| t.to_raw() as usize)
}

/// [`store::TechStore::tree_get`] of a tree by its handle ([`TechTreeId::to_raw`]; None for 0).
pub fn tree_get(t: usize, id: i32) -> Option<TechNodeId> {
    let tid = TechTreeId::from_raw(t as u64)?;
    store::tree_get(tid, id)
}

/// The player's tree (`mTechnologies`; 0 for no player or no tree).
pub fn player_tree(player: usize) -> usize {
    if player == 0 {
        return 0;
    }
    crate::units::player::with_player(crate::units::player::PlayerLookup::SlotOf(player as u64), |p| {
        tree_raw(p.objects.mTechnologies)
    })
    .unwrap_or(0)
}

/// An explicitly assigned player can be staged outside the installed roster.
pub fn tree_owner_in(world: &crate::World, id: TechTreeId) -> u64 {
    let tree = world.tech().tree_fields(id);
    let handle = tree.mPlayer.raw() as u64;
    if handle != 0 {
        handle
    } else {
        Roster::Slot(tree.mPlayerIndex as usize).resolve(world)
    }
}

pub(crate) struct TreeOwner(pub(crate) TechTreeId);

impl PlayerQuery for TreeOwner {
    type Output = u64;
    fn read(self, world: &crate::World, _: u64) -> u64 {
        tree_owner_in(world, self.0)
    }
}

/// Epochs use the owner's research speed. Ordinary nodes use their recorded time.
pub fn build_time(world: &crate::World, node: TechNodeId) -> i32 {
    let s = world.tech();
    let time = s.node_data(node).expect("a loaded tech node's data").fields.mBuildTime;
    let n = s.node(node).expect("a live tech node");
    if !n.is_epoch() {
        return time;
    }
    let owner = TreeOwner(n.fields.mTree.expect("live tech tree")).read(world, 0);
    let human = i32::from(
        world
            .player_by_handle(owner)
            .is_some_and(|p| p.kind.mKind == crate::units::player_kind::EeUnitsPlayerKindTag::Human),
    );
    let result = crate::tech::tree::epoch_build_time(human, time);
    crate::tech::nodes_capture::node_walk(world, 6, None, human, time, result);
    result
}

/// Resolve the requested class and emit the media decision from one snapshot.
/// Slot zero and out-of-range indices do not name a class.
pub fn needed_unit_media(world: &crate::World, node: TechNodeId) -> Option<i32> {
    let s = world.tech();
    let n = s.fields(node);
    let unit_class = s.node_data(node).expect("loaded technology").fields.mUnitClass;
    let tree = s.tree_fields(n.mTree.expect("live tech tree"));
    let family = u16::try_from(unit_class)
        .ok()
        .filter(|&id| id != 0)
        .and_then(|id| world.class(crate::ids::ClassId::new(id)))
        .map(|c| c.fields.mFamily as i32);
    let needed = crate::tech::tree::needs_unit_media(
        family.is_some(),
        family.unwrap_or(-1),
        n.mScenEditorObsoleted,
        n.mObsoleteEpoch,
        tree.mStartEpoch,
    );
    crate::tech::nodes_capture::node_walk(world, 10, Some(node), unit_class, family.unwrap_or(-1), i32::from(needed));
    needed.then_some(unit_class)
}

/// Swap each affected unit class before replacing the node's own button.
/// A player operation may re-enter the store, so retain only the class list.
#[cfg(not(test))]
pub(crate) fn set_button(owner: &dyn crate::world::game_hooks::GameWorld, node: TechNodeId, button: u32) {
    let classes = owner.inspect(|w| w.tech().node_data(node).map(|d| d.unit_classes().to_vec())).unwrap_or_default();
    for class in classes {
        let (player, old) = owner.inspect(|world| {
            let f = world.tech().fields(node);
            let player = f.mTree.map_or(0, |t| tree_owner_in(world, t));
            (player, f.mButton.raw())
        });
        let new = ee_data::db_tables::buttons().at(button as usize);
        crate::units::player_body::swap_class_button_media(
            &mut crate::units::group_host::GameGroups::for_owner(owner),
            player,
            i64::from(class),
            old as u64,
            new as u64,
        );
    }
    let new = ee_data::db_tables::buttons().at(button as usize);
    owner.update(|w| {
        w.tech_mut().fields_mut(node).mButton = crate::world::unit_class_fields::ButtonHandle::from_raw(new);
    });
}

#[cfg(not(test))]
fn unload_media_with(owner: Option<&dyn crate::world::game_hooks::GameWorld>, node: TechNodeId, player: usize) {
    let loaded = match owner {
        Some(owner) => owner.inspect(|w| w.tech().lists(node).map(|l| l.loaded.clone())),
        None => store::with(|s, _| s.lists(node).map(|l| l.loaded.clone())),
    };
    if let Some(classes) = loaded {
        for class in classes {
            crate::units::host_fwd::player_class_media(
                player as u64,
                class,
                crate::units::upgrade_media::Request::Unload,
            );
        }
        match owner {
            Some(owner) => owner.update(|w| w.tech_mut().lists_mut(node).expect("an epoch's lists").loaded.clear()),
            None => store::with_mut(|s| s.lists_mut(node).expect("an epoch's lists").loaded.clear()),
        }
    }
    let tree = match owner {
        Some(owner) => owner.inspect(|world| crate::tech::nodes::BoundTree::of_node(world, node)),
        None => store::with(|_, world| crate::tech::nodes::BoundTree::of_node(world, node)),
    };
    if let Some(tree) = tree {
        match owner {
            Some(owner) => tree.walk_in(owner).node_media(node, player, false),
            None => tree.walk().node_media(node, player, false),
        }
    }
}

/// Release the epoch's recorded classes before the node's own media. Keep the
/// list populated until callbacks have finished, as in the original epoch walk.
#[cfg(not(test))]
pub fn unload_media_in(owner: &dyn crate::world::game_hooks::GameWorld, node: TechNodeId, player: usize) {
    unload_media_with(Some(owner), node, player);
}

#[cfg(not(test))]
pub fn unload_media(node: TechNodeId, player: usize) {
    unload_media_with(None, node, player);
}

/// Tree predicates use only the selected records, including in headless worlds.
impl store::TechStore {
    pub fn is_available(&self, n: TechNodeId) -> bool {
        let Some(t) = self.fields(n).mTree else { return false };
        crate::tech::nodes::available_in(self, crate::tech::nodes::Tree(t), n, self.epochs.count)
    }

    pub fn is_obsolete(&self, n: TechNodeId) -> bool {
        let node = self.node(n).expect("a live technology");
        if node.is_epoch() {
            return node.fields.mIsObsolete;
        }
        let Some(t) = node.fields.mTree else { return false };
        crate::tech::nodes::obsolete_in(self, crate::tech::nodes::Tree(t), n, self.epochs.count)
    }
}

#[path = "tree_lifecycle.rs"]
mod lifecycle;
pub use lifecycle::PREHISTORIC_AGE;
#[cfg(not(test))]
pub(crate) use lifecycle::{copy_database_in, delete_tree_in};

#[cfg(test)]
mod tests {
    use super::*;

    use crate::tech::nodes::{BoundTree, TechGame};
    use crate::world::game_hooks::{GameWorld, WorldAccess};
    use std::panic::Location;
    use std::sync::{Arc, Mutex};

    struct TestOwner(Mutex<WorldAccess>);

    impl TestOwner {
        fn new() -> Self {
            Self(Mutex::new(WorldAccess::new(crate::World::new())))
        }
    }

    impl GameWorld for TestOwner {
        fn read(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            self.0.lock().unwrap().read(caller, f);
        }
        fn write(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            self.0.lock().unwrap().write(caller, f);
        }
    }

    struct Probe {
        tree: TechTreeId,
        owner: Option<Arc<TestOwner>>,
    }

    impl std::fmt::Debug for Probe {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_tuple("Probe").field(&self.tree).finish()
        }
    }

    impl TechGame for Probe {
        fn update_interface(&self, tree: TechTreeId, changed: bool) {
            assert_eq!(tree, self.tree);
            assert!(!changed);
            // Re-enter the store, retiring this owner while its walk is still in flight.
            let owner: &dyn GameWorld = self.owner.as_deref().expect("walk owner");
            owner.update(|w| w.tech_mut().remove_tree(tree).unwrap());
        }
        fn trigger(&self, _: TechTreeId, _: i32, _: i32, _: Option<crate::ids::UnitId>) {
            unreachable!()
        }
        fn on_researched(&self, _: TechTreeId, _: i32) {
            unreachable!()
        }
        fn count_research(&self, _: TechTreeId) {
            unreachable!()
        }
        fn count_epoch(&self, _: TechTreeId) {
            unreachable!()
        }
        fn set_epoch_stat(&self, _: TechTreeId, _: i32) {
            unreachable!()
        }
        fn unload_unit_media(&self, _: TechTreeId, _: i32) {
            unreachable!()
        }
        fn is_local(&self, _: TechTreeId) -> bool {
            unreachable!()
        }
        fn show_epoch_name(&self, _: TechTreeId, _: i32) {
            unreachable!()
        }
        fn verify_failed(&self, _: i32) {
            unreachable!()
        }
        fn media(
            &self,
            _: &crate::tech::area_records::AreaRecords,
            _: usize,
            _: crate::tech::node_media::Media,
            _: i32,
            _: bool,
        ) {
            unreachable!()
        }
    }

    #[test]
    fn a_bound_tree_retains_only_its_world_recording() {
        let mut world = crate::World::new();
        let other = crate::World::new();
        let first = Arc::downgrade(&world.shared.recording);
        let second = Arc::downgrade(&other.shared.recording);
        let id = world.tech_mut().new_tree();
        world.tech_mut().tree_fields_mut(id).game = Some(Arc::new(Probe { tree: id, owner: None }));
        let tree = BoundTree::resolve(&world, id).unwrap();
        drop((world, other));
        assert!(first.upgrade().is_some());
        assert!(second.upgrade().is_none());
        drop(tree);
        assert!(first.upgrade().is_none());
    }

    #[test]
    fn a_walk_keeps_only_its_own_tree_adapter_alive_across_reentry() {
        let cell = Arc::new(TestOwner::new());
        let owner: &dyn GameWorld = cell.as_ref();
        let (first, second) = owner.update(|w| (w.tech_mut().new_tree(), w.tech_mut().new_tree()));
        let a = Arc::new(Probe { tree: first, owner: Some(cell.clone()) });
        let b = Arc::new(Probe { tree: second, owner: Some(cell.clone()) });
        let (weak_a, weak_b) = (Arc::downgrade(&a), Arc::downgrade(&b));
        let node = owner.update(|w| {
            let s = w.tech_mut();
            s.tree_fields_mut(first).game = Some(a);
            s.tree_fields_mut(second).game = Some(b);
            let node = s.new_node(false);
            s.fields_mut(node).mTree = Some(second);
            node
        });
        if let Some(tree) = owner.inspect(|world| BoundTree::of_node(world, node)) {
            tree.walk_in(owner).make_available(node);
        }
        assert!(owner.inspect(|w| w.tech().fields(node).mIsAvailable));
        assert!(weak_b.upgrade().is_none());
        assert!(weak_a.upgrade().is_some());
        // A stale tree id cannot select another adapter.
        owner.update(|w| w.tech_mut().fields_mut(node).mIsAvailable = false);
        if let Some(tree) = owner.inspect(|world| BoundTree::of_node(world, node)) {
            tree.walk_in(owner).make_available(node);
        }
        assert!(!owner.inspect(|w| w.tech().fields(node).mIsAvailable));
        owner.update(|w| w.tech_mut().fields_mut(node).mTree = Some(first));
        if let Some(tree) = owner.inspect(|world| BoundTree::of_node(world, node)) {
            tree.walk_in(owner).make_available(node);
        }
        assert!(weak_a.upgrade().is_none());
        owner.update(|w| w.tech_mut().remove_node(node));
    }

    #[test]
    fn headless_epoch_checks_need_no_game_adapter() {
        let mut s = store::TechStore::default();
        s.epochs.count = 1;
        let tree = s.new_tree();
        let epoch = s.prepare_epoch(tree, 0);
        s.node_data_mut(epoch).unwrap().fields.mID = 0;
        let f = s.fields_mut(epoch);
        f.mIsAvailable = true;
        f.mIsObsolete = false;
        f.mIsResearched = false;
        assert!(s.is_available(epoch));
        assert!(!s.is_obsolete(epoch));
        s.fields_mut(epoch).mIsObsolete = true;
        assert!(!s.is_available(epoch));
        assert!(s.is_obsolete(epoch));
        s.delete_data(epoch);
        assert!(s.fields(epoch).mData.is_none());
    }
    #[test]
    fn an_epoch_reads_its_explicit_owner_before_the_roster_is_installed() {
        use crate::units::player_kind::EeUnitsPlayerKindTag;
        use crate::units::player_objects::HumanPlayerHandle;
        let mut w = crate::World::new();
        let mut human = Box::new(crate::world::Player::new());
        human.kind.mKind = EeUnitsPlayerKindTag::Human;
        let h = w.register_unplaced_player(human);
        let t = w.tech_mut().new_tree();
        let tree = w.tech_mut().tree_mut(t).unwrap();
        tree.mPlayer = HumanPlayerHandle::from_raw(h as usize);
        tree.mPlayerIndex = -1;
        let epoch = w.tech_mut().new_node(true);
        let data = w.tech_mut().new_data();
        w.tech_mut().data_mut(data).unwrap().fields.mBuildTime = 321;
        let fields = w.tech_mut().fields_mut(epoch);
        fields.mTree = Some(t);
        fields.mData = Some(data);
        assert_eq!(TreeOwner(t).read(&w, 0), h);
        assert_eq!(build_time(&w, epoch), 321);
        w.tech_mut().tree_mut(t).unwrap().mPlayer = HumanPlayerHandle::NONE;
        assert_eq!(TreeOwner(t).read(&w, 0), 0);
        assert_eq!(build_time(&w, epoch), 160);
    }

    #[test]
    fn media_follows_the_owning_world_and_rejects_invalid_class_indices() {
        let mut w = crate::World::new();
        let t = w.tech_mut().new_tree();
        w.tech_mut().tree_fields_mut(t).mStartEpoch = 4;
        let epoch = w.tech_mut().prepare_epoch(t, 0);
        let node = w.tech_mut().prepare_node(epoch);
        w.tech_mut().fields_mut(node).mObsoleteEpoch = 4;
        w.tech_mut().fields_mut(node).mScenEditorObsoleted = false;
        let mut building = crate::world::UnitClass::new();
        building.fields.mFamily = 3;
        w.unit_classes_mut().insert(crate::ids::ClassId::new(1), building);
        for index in [-1, 0, 2, 65537, 1] {
            w.tech_mut().node_data_mut(node).unwrap().fields.mUnitClass = index;
            assert_eq!(needed_unit_media(&w, node), (index == 1).then_some(1));
        }
        w.tech_mut().tree_fields_mut(t).mStartEpoch = 5;
        assert_eq!(needed_unit_media(&w, node), None);
    }

    #[test]
    fn a_tree_finds_its_epochs_and_nodes() {
        let mut s = store::TechStore::default();
        let tree = s.new_tree();
        let e = s.prepare_epoch(tree, 0);
        let n = s.prepare_node(e);
        assert!(!s.node(n).unwrap().is_epoch() && s.node(e).unwrap().is_epoch());
        s.node_data_mut(e).unwrap().fields.mID = 3;
        s.lists_mut(e).unwrap().nodes.insert(2, n);
        s.tree_fields_mut(tree).epochs_mut().extend([e, e, e]);
        assert_eq!(s.tree_get(tree, 3), Some(e));
        assert_eq!(s.tree_get(tree, 2), Some(n));
        assert_eq!(s.tree_get(tree, 1), None);
    }

    #[test]
    fn a_tree_s_epochs() {
        let e = store::TechStore::default().new_node(true);
        let mut t = EeTechTreeFields::default();
        assert_eq!(t.epochs().len(), 0);
        assert_eq!(t.epoch(0), None);
        t.epochs_mut().push(e);
        assert_eq!((t.epochs().len(), t.epoch(0), t.epoch(1), t.epoch(-1)), (1, Some(e), None, None));
        assert_eq!(t.take_epochs(), vec![e]);
        assert!(t.mEpochs.is_none());
    }
}
