//! Player trees own epoch and node records, but share class data and buttons
//! with the database. Never hold the tech store over a media callback.
use super::*;
use crate::tech::store::TechStore;

pub const PREHISTORIC_AGE: i32 = 30145;

impl TechStore {
    /// Database and player trees start with the current catalog's epoch count.
    pub fn initialize_tree(
        &mut self,
        tree: TechTreeId,
        game: Option<std::sync::Arc<dyn crate::tech::nodes::TechGame>>,
    ) {
        let count = self.epochs.count;
        *self.tree_fields_mut(tree) = EeTechTreeFields {
            game,
            mEndEpoch: count - 1,
            mEpochNameID: PREHISTORIC_AGE,
            mEpochsBeforeWonders: 1,
            ..Default::default()
        };
        self.grow_epochs(tree, count.max(0) as usize);
    }

    pub fn grow_epochs(&mut self, tree: TechTreeId, count: usize) {
        while self.tree_fields(tree).epochs().len() < count {
            let e = self.new_node(true);
            self.tree_fields_mut(tree).epochs_mut().push(e);
        }
    }

    pub(crate) fn create_player_tree(
        &mut self,
        game: Option<std::sync::Arc<dyn crate::tech::nodes::TechGame>>,
    ) -> TechTreeId {
        let id = self.new_tree();
        self.initialize_tree(id, game);
        id
    }

    pub(crate) fn begin_copy(&mut self, tree: TechTreeId) -> Option<ReplaceEpoch> {
        let source = self.global_tree();
        assert_ne!(tree, source);
        let src = self.tree_fields(source);
        let (cur, start, end, idx, player, n) =
            (src.mCurrentEpoch, src.mStartEpoch, src.mEndEpoch, src.mPlayerIndex, src.mPlayer, src.epochs().len());
        let dst = self.tree_fields_mut(tree);
        dst.mCurrentEpoch = cur;
        dst.mStartEpoch = start;
        dst.mEndEpoch = end;
        dst.mPlayerIndex = idx;
        dst.mPlayer = player;
        self.grow_epochs(tree, n);
        self.copy_epochs(tree, source, 0..n)
    }

    /// A fresh tree has no children to destroy, so the whole copy stays
    /// under one borrow. A reset pauses at each populated epoch, after
    /// assigning its fields but before replacing the old node list.
    fn copy_epochs(
        &mut self,
        tree: TechTreeId,
        source: TechTreeId,
        mut remaining: std::ops::Range<usize>,
    ) -> Option<ReplaceEpoch> {
        while let Some(index) = remaining.next() {
            let dst = self.tree_fields(tree).epochs()[index];
            let src = self.tree_fields(source).epochs()[index];
            self.copy_fields(tree, dst, src, true);
            let nodes = &self.lists(dst).expect("epoch").nodes;
            if !nodes.is_empty() {
                return Some(ReplaceEpoch { source, remaining, dst, src, old: nodes.values().copied().collect() });
            }
            self.copy_children(tree, dst, src);
        }
        self.tree_fields_mut(tree).mIsLoaded = false;
        None
    }

    fn copy_fields(&mut self, tree: TechTreeId, dst: TechNodeId, source: TechNodeId, epoch: bool) {
        let fields = *self.fields(source);
        let target = self.fields_mut(dst);
        target.mTree = Some(tree);
        target.mData = fields.mData;
        target.mButton = fields.mButton;
        crate::tech::nodes::assign(target, &fields, epoch);
    }

    fn copy_children(&mut self, tree: TechTreeId, epoch: TechNodeId, source: TechNodeId) {
        self.lists_mut(epoch).expect("epoch").nodes.clear();
        let nodes: Vec<_> = self.lists(source).expect("source epoch").nodes.values().copied().collect();
        for node in nodes {
            let copy = self.new_node(false);
            self.copy_fields(tree, copy, node, false);
            let id = self.node_data(copy).expect("source technology").fields.mID;
            self.lists_mut(epoch).expect("epoch").nodes.entry(id).or_insert(copy);
        }
    }

    fn retire_node(&mut self, id: TechNodeId) {
        // ClearClassCosts also clears the table shared with the master tree.
        if let Some(data) = self.node_data_mut(id) {
            data.classes.costs.clear();
        }
        self.remove_node(id);
    }
}

impl crate::World {
    /// Database entries own their data. Unlike player copies, the class list
    /// is gone before destruction, so there are no button or media calls.
    pub fn discard_database_node(&mut self, node: TechNodeId) {
        self.tech_mut().delete_data(node);
        let fields = self.tech().fields(node);
        if fields.mIsUnitMediaLoaded {
            assert_eq!(TreeOwner(fields.mTree.expect("player tree")).read(self, 0), 0, "loaded unit technology");
        }
        self.tech_mut().remove_node(node);
    }

    pub fn unload_technology_database(&mut self) {
        let tree = self.tech_mut().global_tree();
        let count = self.tech().tree_fields(tree).epochs().len();
        for index in 0..count {
            let epoch = self.tech().tree_fields(tree).epochs()[index];
            let nodes = std::mem::take(&mut self.tech_mut().lists_mut(epoch).expect("epoch").nodes);
            for node in nodes.into_values() {
                self.discard_database_node(node);
            }
            self.tech_mut().delete_data(epoch);
        }
    }
}

pub(crate) struct ReplaceEpoch {
    source: TechTreeId,
    remaining: std::ops::Range<usize>,
    dst: TechNodeId,
    src: TechNodeId,
    old: Vec<TechNodeId>,
}

impl ReplaceEpoch {
    fn resume(self, s: &mut TechStore, tree: TechTreeId) -> Option<Self> {
        s.copy_children(tree, self.dst, self.src);
        s.copy_epochs(tree, self.source, self.remaining)
    }
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
struct LifecycleAccess<'a>(&'a dyn crate::world::game_hooks::GameWorld);

#[cfg(not(test))]
impl LifecycleAccess<'_> {
    fn read<R>(self, f: impl FnOnce(&TechStore, &crate::World) -> R) -> R {
        self.0.inspect(|w| f(w.tech(), w))
    }

    fn write<R>(self, f: impl FnOnce(&mut TechStore) -> R) -> R {
        self.0.update(|w| f(w.tech_mut()))
    }
}

#[cfg(not(test))]
fn copy_database_with(access: LifecycleAccess<'_>, tree: TechTreeId) {
    let mut pending = access.write(|s| s.begin_copy(tree));
    while let Some(epoch) = pending {
        for &node in &epoch.old {
            delete_node(access, node);
        }
        pending = access.write(|s| epoch.resume(s, tree));
    }
}

#[cfg(not(test))]
pub(crate) fn copy_database_in(owner: &dyn crate::world::game_hooks::GameWorld, tree: TechTreeId) {
    copy_database_with(LifecycleAccess(owner), tree);
}

/// Release the children first, then unload this record's media and restore
/// its class buttons. Re-resolve the player after each external operation.
#[cfg(not(test))]
fn delete_node(access: LifecycleAccess<'_>, id: TechNodeId) {
    let children = access.read(|s, _| s.node(id).is_some_and(store::TechNode::is_epoch).then(|| s.epoch_nodes(id)));
    if let Some(children) = children {
        for child in children {
            delete_node(access, child);
        }
        access.write(|s| s.lists_mut(id).expect("epoch").nodes.clear());
    }
    let loaded_media = access.read(|s, world| {
        let node = s.fields(id);
        if !node.mIsUnitMediaLoaded {
            return None;
        }
        let player = tree_owner_in(world, node.mTree.expect("player tree"));
        (player != 0).then(|| (player, s.node_data(id).expect("loaded unit technology").fields.mUnitClass))
    });
    if let Some((player, class)) = loaded_media {
        crate::units::host_fwd::player_class_media(
            player,
            class as i32,
            crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
        );
    }
    let classes = access.read(|s, _| s.node_data(id).map(|d| d.unit_classes().to_vec())).unwrap_or_default();
    for class in classes {
        let button_swap = access.read(|s, world| {
            let node = s.fields(id);
            let player = tree_owner_in(world, node.mTree.expect("player tree"));
            (player != 0).then_some((player, node.mButton.raw()))
        });
        if let Some((player, button)) = button_swap {
            crate::units::player_body::swap_class_button_media(
                &mut crate::units::group_host::GameGroups::for_owner(access.0),
                player,
                i64::from(class),
                button as u64,
                0,
            );
        }
    }
    access.write(|s| s.retire_node(id));
}

#[cfg(not(test))]
fn delete_tree_with(access: LifecycleAccess<'_>, id: TechTreeId) {
    let epochs = access.write(|s| {
        let tree = s.tree_fields_mut(id);
        tree.mSaved = None;
        tree.take_epochs()
    });
    for epoch in epochs {
        delete_node(access, epoch);
    }
    access.write(|s| s.remove_tree(id));
}

#[cfg(not(test))]
pub(crate) fn delete_tree_in(owner: &dyn crate::world::game_hooks::GameWorld, id: TechTreeId) {
    delete_tree_with(LifecycleAccess(owner), id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unloading_removes_database_records_but_preserves_the_epoch_slots() {
        let mut world = crate::World::new();
        let store = world.tech_mut();
        let tree = store.global_tree();
        let epoch = store.prepare_epoch(tree, 0);
        let indexed = store.prepare_node(epoch);
        store.lists_mut(epoch).unwrap().nodes.insert(1000, indexed);
        let rejected = store.prepare_node(epoch);
        assert_eq!(store.data_count(), 3);
        world.discard_database_node(rejected);
        assert_eq!(world.tech().data_count(), 2);
        assert!(world.tech().node(rejected).is_none());
        assert!(world.tech().node(indexed).is_some());

        world.unload_technology_database();
        world.unload_technology_database();
        let store = world.tech_mut();
        assert_eq!(store.tree_fields(tree).epochs(), &[epoch]);
        assert!(store.lists(epoch).unwrap().nodes.is_empty());
        assert!(store.node(indexed).is_none());
        assert_eq!(store.node_count(), 1);
        assert_eq!(store.data_count(), 0);
        assert_eq!(store.prepare_epoch(tree, 0), epoch);
        assert_eq!(store.data_count(), 1);
    }

    #[test]
    fn player_epochs_own_copies_but_share_data_and_class_costs() {
        let mut s = TechStore::default();
        s.epochs.count = 2;
        let source = s.global_tree();
        s.initialize_tree(source, None);
        let original = s.tree_fields(source).epochs()[0];
        s.tree_fields_mut(source).mCurrentEpoch = 1;
        s.tree_fields_mut(source).mPlayerIndex = 5;
        s.fields_mut(original).mCurrentSOL = 9;
        let id = s.new_node(false);
        let data = s.new_data();
        s.data_mut(data).unwrap().fields.mID = 1000;
        s.data_mut(data).unwrap().classes.costs.push((17, [3; 7]));
        s.fields_mut(id).mData = Some(data);
        s.fields_mut(id).mIsResearched = true;
        s.lists_mut(original).unwrap().nodes.insert(1000, id);

        let player = s.create_player_tree(None);
        assert_eq!(s.tree_fields(player).mEpochNameID, PREHISTORIC_AGE);
        assert_eq!(s.tree_fields(player).mEndEpoch, 1);
        assert!(s.begin_copy(player).is_none());
        let dst = s.tree_fields(player).epochs()[0];
        assert_ne!(original, dst);
        assert_eq!(s.fields(dst).mCurrentSOL, 9);
        assert_eq!(s.tree_fields(player).mCurrentEpoch, 1);
        assert_eq!(s.tree_fields(player).mPlayerIndex, 5);
        let copy = s.lists(dst).unwrap().nodes[&1000];
        assert_ne!(copy, id);
        assert_eq!(s.fields(copy).mTree, Some(player));
        assert_eq!(s.fields(copy).mData, Some(data));
        assert!(s.fields(copy).mIsResearched);
        s.fields_mut(copy).mIsResearched = false;
        assert!(s.fields(id).mIsResearched);
        s.tree_fields_mut(player).mIsLoaded = true;
        let pending = s.begin_copy(player).unwrap();
        assert_eq!(pending.old, [copy]);
        assert!(s.tree_fields(player).mIsLoaded);
        assert_eq!(s.lists(dst).unwrap().nodes[&1000], copy);
        s.retire_node(copy);
        assert!(pending.resume(&mut s, player).is_none());
        assert!(!s.tree_fields(player).mIsLoaded);
        let replacement = s.lists(dst).unwrap().nodes[&1000];
        assert_ne!(replacement, copy);
        assert!(s.fields(replacement).mIsResearched);
        assert!(s.node(copy).is_none());
        assert!(s.node_data(id).unwrap().classes.costs.is_empty());
        assert_eq!(s.data_count(), 1);
    }
}
