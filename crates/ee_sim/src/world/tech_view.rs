//! Store-backed views of a player’s tech tree, epochs, nodes and computer-player fields.
#![allow(clippy::unnecessary_cast)]

use std::marker::PhantomData;

use crate::cp::fields::EeCpFields;
use crate::ids::{TechNodeId, TechTreeId};
use crate::tech::nodes::{EeTechNodeDataFields, EeTechNodeFields, EeTechTreeFields};
use crate::tech::store;
use crate::world::view::{PlayerView, Record, RecordRead};

/// A player's tech tree: its id in the world's tech store.
#[derive(Clone, Copy)]
pub struct TechTreeView<'t> {
    id: TechTreeId,
    store: Option<&'t store::TechStore>,
    _t: PhantomData<&'t RecordRead>,
}

/// A node of a tech tree (an `EETechTreeNode*`; an epoch is one too): its id in the world's tech store, read
/// there on each call (copies: no borrow of the store lives).
#[derive(Clone, Copy)]
pub struct NodeView<'t> {
    id: TechNodeId,
    store: Option<&'t store::TechStore>,
    _t: PhantomData<&'t RecordRead>,
}

impl<'t> PlayerView<'t> {
    /// `mTechnologies` bound to `world`'s technology store.
    pub fn tech_tree_in(&self, world: &'t crate::World) -> Option<TechTreeView<'t>> {
        let id = self.player().objects.mTechnologies?;
        Some(TechTreeView::from_world(world, id))
    }
    /// `mTechnologies` (None: the player has no tree yet)
    pub fn tech_tree(&self) -> Option<TechTreeView<'t>> {
        let id = self.player().objects.mTechnologies?;
        Some(TechTreeView { id, store: self.store, _t: PhantomData })
    }
    /// The computer player's record (`EeCpFields`), when this player object is a computer player.
    pub fn computer_fields(&self) -> Record<'t, EeCpFields> {
        let cp = self.player().computer.as_ref().expect("ee_sim::world: player is not a computer player");
        Record::from_ref(&cp.fields)
    }
}

impl<'t> TechTreeView<'t> {
    /// The view of the tree `id` in `store`.
    pub fn from_store(store: &'t store::TechStore, id: TechTreeId) -> Self {
        TechTreeView { id, store: Some(store), _t: PhantomData }
    }
    /// The view of the tree `id` in `world`.
    pub fn from_world(world: &'t crate::World, id: TechTreeId) -> Self {
        Self::from_store(world.tech(), id)
    }
    /// The view of the tree `id`.
    pub fn of_id(token: &'t RecordRead, id: TechTreeId) -> Self {
        let _ = token;
        TechTreeView { id, store: None, _t: PhantomData }
    }
    /// The view of the tree `handle` ([`TechTreeId::to_raw`]; None for 0).
    pub fn of(token: &'t RecordRead, handle: u64) -> Option<Self> {
        TechTreeId::from_raw(handle).map(|id| Self::of_id(token, id))
    }
    /// The tree's id in the world's tech store.
    pub fn tree_id(&self) -> TechTreeId {
        self.id
    }
    pub fn handle(&self) -> u64 {
        self.id.to_raw()
    }
    /// Reads the tree's record (`EeTechTreeFields`) from `world`.
    pub fn with_fields_in<R>(&self, world: &crate::World, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
        f(world.tech().tree_fields(self.id))
    }
    /// Reads the tree's record (`EeTechTreeFields`) in a short window.
    pub fn with_fields<R>(&self, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
        match self.store {
            Some(s) => f(s.tree_fields(self.id)),
            None => store::with(|s, _| f(s.tree_fields(self.id))),
        }
    }
    /// `mCurrentEpoch` in `world`.
    pub fn current_epoch_in(&self, world: &crate::World) -> i64 {
        world.tech().tree_fields(self.id).mCurrentEpoch as i64
    }
    /// `mCurrentEpoch`
    pub fn current_epoch(&self) -> i64 {
        self.with_fields(|t| t.mCurrentEpoch as i64)
    }

    pub fn node_in(&self, world: &'t crate::World, id: i64) -> Option<NodeView<'t>> {
        world.tech().tree_get(self.id, id as i32).map(|id| NodeView::from_world(world, id))
    }

    pub fn node(&self, id: i64) -> Option<NodeView<'t>> {
        let found = match self.store {
            Some(s) => s.tree_get(self.id, id as i32),
            None => store::tree_get(self.id, id as i32),
        };
        found.map(|id| NodeView { id, store: self.store, _t: PhantomData })
    }
}

impl<'t> NodeView<'t> {
    /// The view of the node `id` in `store`.
    pub fn from_store(store: &'t store::TechStore, id: TechNodeId) -> Self {
        NodeView { id, store: Some(store), _t: PhantomData }
    }
    /// The view of the node `id` in `world`.
    pub fn from_world(world: &'t crate::World, id: TechNodeId) -> Self {
        Self::from_store(world.tech(), id)
    }
    /// The view of the node `id`.
    pub fn of_id(token: &'t RecordRead, id: TechNodeId) -> Self {
        let _ = token;
        NodeView { id, store: None, _t: PhantomData }
    }
    /// The view of the node a host call names by its handle ([`TechNodeId::to_raw`]; None for 0).
    pub fn of(token: &'t RecordRead, handle: u64) -> Option<Self> {
        TechNodeId::from_raw(handle).map(|id| Self::of_id(token, id))
    }
    /// The node's id in the world's tech store.
    pub fn node_id(&self) -> TechNodeId {
        self.id
    }
    /// The node's handle for a host call ([`TechNodeId::to_raw`]).
    pub fn handle(&self) -> u64 {
        self.id.to_raw()
    }
    /// The node's record (`EeTechNodeFields`, a copy) in `world`.
    pub fn fields_in(&self, world: &crate::World) -> EeTechNodeFields {
        *world.tech().fields(self.id)
    }
    /// The node's record (`EeTechNodeFields`, a copy)
    pub fn fields(&self) -> EeTechNodeFields {
        match self.store {
            Some(s) => *s.fields(self.id),
            None => store::fields(self.id),
        }
    }
    /// `mData`'s record (`EeTechNodeDataFields`, a copy) in `world`.
    pub fn data_in(&self, world: &crate::World) -> Option<EeTechNodeDataFields> {
        world.tech().node_data(self.id).map(|d| d.fields)
    }
    /// `mData`'s record (`EeTechNodeDataFields`, a copy; None while the node has no data)
    pub fn data(&self) -> Option<EeTechNodeDataFields> {
        match self.store {
            Some(s) => s.node_data(self.id).map(|d| d.fields),
            None => store::data_fields(self.id),
        }
    }
    /// `mData->mID` (-1 without data)
    pub fn id(&self) -> i64 {
        self.data().map_or(-1, |d| d.mID as i64)
    }
    /// `mIsResearched`
    pub fn researched(&self) -> bool {
        self.fields().mIsResearched
    }
}

#[cfg(test)]
#[path = "tech_view_tests.rs"]
mod tests;
