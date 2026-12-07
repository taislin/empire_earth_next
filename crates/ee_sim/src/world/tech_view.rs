//! Read-only views of a player's tech tree (`EETechTree`) and its nodes (`EETechTreeNode`, an epoch's
//! `EETechTreeEpoch` too) and of a computer player's record (`EeCpFields`) (lane A, round 2: the Lua AI's ai.techs,
//! ai.epoch, ai.class, ai.wonders and ai.tuning). A tree's and a node's record are at their heads' offsets (world
//! heads.rs: both at 0); the computer player's record through the registered layout.
//!
//! The plain members are the tech tree's Rust records (ee_sim::tech::nodes: `EeTechTreeFields`,
//! `EeTechNodeFields`, `EeTechNodeDataFields`), read in place. The tree's containers (the epochs' list, each epoch's
//! `std::map` of nodes) are the C++'s: a lookup goes through the tree's own host (`EETechHost`, the walks' host;
//! its address is in the layout), the same lookups the walks make. Node methods with a body of their own
//! (`GetIsAvailable`, `GetIsObsolete`, `GetCost`: the walks and the capture's records) are not here: a caller asks
//! the C++ for them.
#![allow(clippy::unnecessary_cast)]

use std::marker::PhantomData;
use std::os::raw::c_void;

use crate::cp::fields::EeCpFields;
use crate::tech::nodes::{
    EeTechHostFn, EeTechHostIo, EeTechNodeDataFields, EeTechNodeFields, EeTechNodeRef, EeTechTreeFields,
    EE_TECH_HOST_EPOCH, EE_TECH_HOST_EPOCHS, EE_TECH_HOST_EPOCH_NODES, EE_TECH_HOST_NODE,
};
use crate::world::heads::{TechNodeHead, TechTreeHead};
use crate::world::view::{PlayerView, Record, WorldRead};

/// A player's tech tree (an `EETechTree*`).
#[derive(Clone, Copy)]
pub struct TechTreeView<'t> {
    object: usize,
    _t: PhantomData<&'t WorldRead>,
}

/// A node of a tech tree (an `EETechTreeNode*`; an epoch is one too).
#[derive(Clone, Copy)]
pub struct NodeView<'t> {
    object: usize,
    _t: PhantomData<&'t WorldRead>,
}

impl<'t> PlayerView<'t> {
    /// `mTechnologies` (None: the player has no tree yet)
    pub fn tech_tree(&self) -> Option<TechTreeView<'t>> {
        let tree = self.player().objects.mTechnologies.raw();
        (tree != 0).then_some(TechTreeView { object: tree, _t: PhantomData })
    }
    /// The computer player's record (`EeCpFields`), when this player object is a computer player.
    pub fn computer_fields(&self) -> Record<'t, EeCpFields> {
        let cp = self.player().computer.as_ref().expect("ee_sim::world: player is not a computer player");
        Record::from_ref(&cp.fields)
    }
}

impl<'t> TechTreeView<'t> {
    /// The view of the tree `handle` (None for 0).
    ///
    /// # Safety
    /// `handle` is 0 or a live `EETechTree` while `token` lives.
    pub unsafe fn of(token: &'t WorldRead, handle: u64) -> Option<Self> {
        let _ = token;
        (handle != 0).then_some(TechTreeView { object: handle as usize, _t: PhantomData })
    }
    pub fn handle(&self) -> u64 {
        self.object as u64
    }
    /// The tree's record (`EeTechTreeFields`)
    pub fn fields(&self) -> Record<'t, EeTechTreeFields> {
        Record::at_offset(self.object, std::mem::offset_of!(TechTreeHead, fields) as u64)
    }
    /// `mCurrentEpoch`
    pub fn current_epoch(&self) -> i64 {
        self.fields().get().mCurrentEpoch as i64
    }

    fn host(&self, op: i32, io: &mut EeTechHostIo) -> i32 {
        #[cfg(test)]
        let test_host = TEST_TECH_HOST.with(|c| c.get());
        #[cfg(not(test))]
        let test_host: Option<Option<EeTechHostFn>> = None;
        // SAFETY: either a test host fn or the registered `EETechHost` fn over the live tree
        unsafe {
            let f: EeTechHostFn = match test_host {
                Some(Some(f)) => f,
                Some(None) => return 0,
                None => {
                    let Some(f) = crate::world::game_hooks::tech_host() else {
                        return 0;
                    };
                    f
                }
            };
            f(std::ptr::with_exposed_provenance_mut::<c_void>(self.object), op, io)
        }
    }

    fn node_of(r: EeTechNodeRef) -> Option<NodeView<'t>> {
        (!r.obj.is_null()).then_some(NodeView { object: r.obj as usize, _t: PhantomData })
    }

    /// `mEpochs.size()`
    pub fn epochs(&self) -> i64 {
        let mut io = EeTechHostIo::default();
        self.host(EE_TECH_HOST_EPOCHS, &mut io);
        io.v[0] as i64
    }
    /// `&mEpochs[index]` (None past the list)
    pub fn epoch(&self, index: i64) -> Option<NodeView<'t>> {
        if index < 0 || index >= self.epochs() {
            return None;
        }
        let mut io = EeTechHostIo::default();
        io.v[0] = index as i32;
        self.host(EE_TECH_HOST_EPOCH, &mut io);
        Self::node_of(io.node)
    }
    /// `Get(id)` (None: no such node)
    pub fn node(&self, id: i64) -> Option<NodeView<'t>> {
        let mut io = EeTechHostIo::default();
        io.v[0] = id as i32;
        if self.host(EE_TECH_HOST_NODE, &mut io) == 0 {
            return None;
        }
        Self::node_of(io.node)
    }
    /// `GetEpochNodeIDs(epoch, out)`: the epoch's node ids (its map's keys, in order) appended to `out`; nothing for
    /// an epoch off the list (`kTechEpochPrehistoric` is 0)
    pub fn epoch_node_ids(&self, epoch: i64, out: &mut Vec<i32>) {
        let Some(e) = self.epoch(epoch) else { return };
        let mut io = EeTechHostIo { node: e.reference(), ..Default::default() };
        let n = self.host(EE_TECH_HOST_EPOCH_NODES, &mut io).max(0) as usize;
        let mut refs = vec![EeTechNodeRef::default(); n];
        let mut io =
            EeTechHostIo { node: e.reference(), nodes: refs.as_mut_ptr(), count: n as u32, ..Default::default() };
        let filled = (self.host(EE_TECH_HOST_EPOCH_NODES, &mut io).max(0) as usize).min(n);
        // a node's key is its data's id (EETechTreeEpoch::Load inserts it so)
        out.extend(refs[..filled].iter().filter_map(|r| Self::node_of(*r)).map(|v| v.id() as i32));
    }
}

impl<'t> NodeView<'t> {
    /// The view of the node `handle` (an `EETechTreeNode*`, None for 0).
    ///
    /// # Safety
    /// `handle` is 0 or a live node while `token` lives.
    pub unsafe fn of(token: &'t WorldRead, handle: u64) -> Option<Self> {
        let _ = token;
        (handle != 0).then_some(NodeView { object: handle as usize, _t: PhantomData })
    }
    pub fn handle(&self) -> u64 {
        self.object as u64
    }
    /// The node as the tree's host takes it
    fn reference(&self) -> EeTechNodeRef {
        EeTechNodeRef {
            obj: std::ptr::with_exposed_provenance_mut(self.object),
            node: self.fields().ptr().cast_mut(),
            data: std::ptr::with_exposed_provenance_mut(self.data_address()),
        }
    }
    /// `mData` (an `RTSTechTreeNodeData*`: the record itself)
    fn data_address(&self) -> usize {
        self.fields().get().mData as usize
    }
    /// The node's record (`EeTechNodeFields`)
    pub fn fields(&self) -> Record<'t, EeTechNodeFields> {
        Record::at_offset(self.object, std::mem::offset_of!(TechNodeHead, fields) as u64)
    }
    /// `mData`'s record (`EeTechNodeDataFields`; None while the node has no data)
    pub fn data(&self) -> Option<Record<'t, EeTechNodeDataFields>> {
        let at = self.data_address();
        (at != 0).then(|| Record::at_offset(at, 0))
    }
    /// `mData->mID` (-1 without data)
    pub fn id(&self) -> i64 {
        self.data().map_or(-1, |d| d.get().mID as i64)
    }
    /// `mIsResearched`
    pub fn researched(&self) -> bool {
        self.fields().get().mIsResearched
    }
    /// `mEpoch`, `mObsoleteEpoch`
    pub fn epoch(&self) -> i64 {
        self.fields().get().mEpoch as i64
    }
    pub fn obsolete_epoch(&self) -> i64 {
        self.fields().get().mObsoleteEpoch as i64
    }
    /// an epoch's `GetRequiredSOL()`, `GetCurrentSOL()` (plain members)
    pub fn required_sol(&self) -> i64 {
        self.fields().get().mRequiredSOL as i64
    }
    pub fn current_sol(&self) -> i64 {
        self.fields().get().mCurrentSOL as i64
    }
    /// `GetNumUnitClasses()`: `mData->mUnitClasses.size()` (0 without data)
    pub fn unit_classes_len(&self) -> usize {
        self.unit_classes().len()
    }
    /// `mData`'s unit classes (its Rust class table's)
    fn unit_classes(&self) -> &'t [u32] {
        let Some(d) = self.data() else { return &[] };
        let table = d.get().mClassTable;
        if table == 0 {
            return &[];
        }
        &Record::<'t, crate::tech::nodes::EeTechClassTable>::at_offset(table, 0).get().classes
    }
    /// `GetUnitClass(i)`: `mData->mUnitClasses[i]`, `mData->mDefaultUnitClass` past the end
    pub fn unit_class(&self, i: usize) -> i64 {
        if let Some(&v) = self.unit_classes().get(i) {
            return v as i32 as i64;
        }
        self.data().map_or(0, |d| d.get().mDefaultUnitClass as i64)
    }
}

#[cfg(test)]
thread_local! {
    static TEST_TECH_HOST: std::cell::Cell<Option<Option<EeTechHostFn>>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
struct TestTechHostGuard(Option<Option<EeTechHostFn>>);

#[cfg(test)]
impl Drop for TestTechHostGuard {
    fn drop(&mut self) {
        TEST_TECH_HOST.with(|c| c.set(self.0));
    }
}

#[cfg(test)]
fn with_test_tech_host(host: Option<EeTechHostFn>) -> TestTechHostGuard {
    let prev = TEST_TECH_HOST.with(|c| c.replace(Some(host)));
    TestTechHostGuard(prev)
}

#[cfg(test)]
#[path = "tech_view_tests.rs"]
mod tests;
