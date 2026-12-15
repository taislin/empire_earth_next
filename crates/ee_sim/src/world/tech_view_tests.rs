//! The tech tree's views over nodes in the world's tech store.

use super::*;
use crate::tech::nodes::{EeTechNodeDataFields, EeTechNodeFields};

/// A fake player whose `mTechnologies` is `tree` and whose computer-player fields are `cp`.
fn fake_player(tree: Option<TechTreeId>, cp: EeCpFields) -> Box<crate::world::player::Player> {
    let mut player = Box::new(crate::world::player::Player::new_computer());
    player.objects.mTechnologies = tree;
    player.computer_mut().unwrap().fields = cp;
    player
}

/// A node (or an epoch) in `s` with its data and unit classes.
fn node_in(s: &mut store::TechStore, id: i32, epoch: i32, classes: &[u32], is_epoch: bool) -> TechNodeId {
    let mut d = EeTechNodeDataFields { mID: id, mDefaultUnitClass: 0x20, mKind: 4, ..Default::default() };
    d.mCosts[2] = 150;
    let data = s.new_data();
    s.data_mut(data).unwrap().fields = d;
    let n = s.new_node(is_epoch);
    *s.fields_mut(n) = EeTechNodeFields {
        mData: Some(data),
        mEpoch: epoch,
        mObsoleteEpoch: 14,
        mIsResearched: id == 1001,
        mRequiredSOL: 7,
        mCurrentSOL: 3,
        ..Default::default()
    };
    s.node_data_mut(n).unwrap().classes.classes = classes.to_vec();
    n
}

#[test]
fn tree_and_nodes() {
    let mut world = crate::World::new();
    let (e0, e1, a, b, c, tree) = {
        let s = world.tech_mut();
        let e0 = node_in(s, 0, 0, &[], true);
        let e1 = node_in(s, 1, 1, &[], true);
        let a = node_in(s, 1000, 1, &[0x20, 0x41], false);
        let b = node_in(s, 1001, 1, &[], false);
        let c = node_in(s, 1002, 1, &[0x99], false);
        s.lists_mut(e1).unwrap().nodes.extend([(1000, a), (1001, b), (1002, c)]);
        let tree = s.new_tree();
        let tf = s.tree_fields_mut(tree);
        tf.mCurrentEpoch = 1;
        tf.epochs_mut().extend([e0, e1]);
        (e0, e1, a, b, c, tree)
    };
    let _ = (e0, e1, b, c);
    let slot = crate::ids::PlayerId::new(1).unwrap();
    let cp = EeCpFields { mDifficulty: 2, ..Default::default() };
    world.set_player(slot, fake_player(Some(tree), cp));
    {
        let p = PlayerView::from_world(&world, slot).unwrap();
        assert_eq!(p.computer_fields().get().mDifficulty, 2);
        let tv = p.tech_tree_in(&world).unwrap();
        assert!(tv.node(1000).is_none());
    }
    for id in 1000..=1002 {
        world.tech_mut().register_node_epoch(id, 1);
    }
    {
        let p = PlayerView::from_world(&world, slot).unwrap();
        let tv = p.tech_tree_in(&world).unwrap();
        assert_eq!(tv.current_epoch(), 1);
        let s = world.tech();
        let tree_fields = s.tree_fields(tv.tree_id());
        assert!(tree_fields.epoch(-1).is_none());
        assert_eq!(tree_fields.epochs().len(), 2);
        assert!(tree_fields.epoch(2).is_none());
        let e = tree_fields.epoch(1).unwrap();
        let data = s.node_data(e).unwrap();
        assert_eq!(data.fields.mID, 1);
        assert_eq!((s.fields(e).mRequiredSOL, s.fields(e).mCurrentSOL, data.unit_classes().len()), (7, 3, 0));
        assert!(s.node_keys(tv.tree_id(), Some(0)).next().is_none());
        assert_eq!(s.node_keys(tv.tree_id(), Some(1)).collect::<Vec<_>>(), [1000, 1001, 1002]);

        let n = tv.node(1000).unwrap();
        let fields = n.fields();
        assert_eq!((n.id(), fields.mEpoch, fields.mObsoleteEpoch, n.researched()), (1000, 1, 14, false));
        let d = s.node_data(n.node_id()).unwrap();
        assert_eq!((d.unit_classes().len(), d.unit_class(0), d.unit_class(1), d.unit_class(2)), (2, 0x20, 0x41, 0x20));
        assert!(d.contains_class(0x41) && !d.contains_class(0x99));
        assert_eq!(n.data().unwrap().mCosts[2], 150);
        RecordRead::scope(|t| {
            assert_eq!(NodeView::of(t, n.handle()).map(|v| v.node_id()), Some(a));
        });
        assert!(tv.node(1001).unwrap().researched());
        assert!(tv.node(5000).is_none());
    }
    world.tech_mut().fields_mut(a).mIsResearched = true;
    let tv = PlayerView::from_world(&world, slot).unwrap().tech_tree_in(&world).unwrap();
    assert!(tv.node(1000).unwrap().researched());
}

#[test]
fn no_tree_no_data() {
    let mut world = crate::World::new();
    let slot = crate::ids::PlayerId::new(1).unwrap();
    world.set_player(slot, fake_player(None, EeCpFields::default()));
    let bare = world.tech_mut().new_node(false);
    let p = PlayerView::from_world(&world, slot).unwrap();
    assert!(p.tech_tree_in(&world).is_none());
    assert!(p.tech_tree().is_none());
    let n = NodeView::from_world(&world, bare);
    assert!(n.data().is_none());
    assert_eq!(n.id(), -1);
    let d = world.tech().node_data(n.node_id());
    assert_eq!(d.map_or(0, |data| data.unit_classes().len()), 0);
    assert_eq!(d.map_or(0, |data| data.unit_class(0)), 0);
    RecordRead::scope(|t| {
        assert!(NodeView::of(t, 0).is_none());
    });
}

#[test]
fn bound_views_read_matching_ids_from_their_own_world() {
    let build = |epoch: i32, cost: i32| {
        let mut world = crate::World::new();
        let slot = crate::ids::PlayerId::new(1).unwrap();
        let s = world.tech_mut();
        let tree = s.new_tree();
        s.tree_fields_mut(tree).mCurrentEpoch = epoch;
        for idx in 0..=1 {
            let e = s.prepare_epoch(tree, idx);
            s.node_data_mut(e).unwrap().fields.mID = idx as i32;
        }
        let e1 = s.tree_fields(tree).epochs()[1];
        let n = s.prepare_node(e1);
        let d = &mut s.node_data_mut(n).unwrap().fields;
        d.mID = 1000;
        d.mCosts[2] = cost;
        s.fields_mut(n).mIsResearched = epoch > 1;
        s.index_database_node(e1, 1, n);
        world.set_player(slot, fake_player(Some(tree), EeCpFields::default()));
        (world, tree)
    };
    let (first, first_tree) = build(1, 125);
    let (second, second_tree) = build(3, 375);
    assert_eq!(first_tree, second_tree);
    let slot = crate::ids::PlayerId::new(1).unwrap();
    let first_view = PlayerView::from_world(&first, slot).unwrap().tech_tree_in(&first).unwrap();
    let second_view = PlayerView::from_world(&second, slot).unwrap().tech_tree_in(&second).unwrap();
    assert_eq!((first_view.current_epoch(), second_view.current_epoch()), (1, 3));
    let n1 = first_view.node(1000).unwrap();
    let n2 = second_view.node(1000).unwrap();
    assert_eq!(n1.node_id(), n2.node_id());
    assert_eq!((n1.data().unwrap().mCosts[2], n1.researched()), (125, false));
    assert_eq!((n2.data().unwrap().mCosts[2], n2.researched()), (375, true));
}
