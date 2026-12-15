//! The units hosts' tech tree statements answered in Rust (player/tech lane, round 4): the trees and nodes are Rust
//! records (ee_sim tech tree_objects.rs), so the lookups, reads, availability walks and research the class, complex
//! unit, people, building, air, doppelganger, ghost, unit and goal hosts made in C++ (EEUnitClass.cpp,
//! EEComplexUnit.cpp, EEUnitClassPeople.cpp, EEUnitClassBuildings.cpp, EEUnitClassAir.cpp, EEComplexDoppelganger.cpp,
//! EEGhostUnit.cpp, EEUnitHost.cpp, EEUGRust.cpp) are made here before the C++ is asked. None: the C++ answers.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64
#![cfg_attr(test, allow(dead_code))] // the hooks are the game hosts' (not(test))

use crate::ids::{TechNodeId, TechTreeId, UnitId};
use crate::tech::nodes::{ActiveTree, BoundTree, EeTechNodeDataFields, EeTechNodeFields};
use crate::tech::tree_objects as to;
use crate::tech_tree_ids::EETechTreeTechID as T;
use crate::units::player::{PlayerMutation, PlayerQuery};
use crate::units::player_units::{Roster, UnitQuery};
use crate::units::rec;
use crate::units::rust_goal::GoalOp;

/// The node a host statement names by its handle (None for 0).
fn nd(handle: u64) -> Option<TechNodeId> {
    to::from_handle(handle as i64)
}

/// A node's handle for the statement's answer (0: none).
fn h(n: Option<TechNodeId>) -> i64 {
    to::handle(n)
}

enum NodeRead {
    BuildTime(TechNodeId),
    Fields(TechNodeId),
    Data(TechNodeId),
    Available(TechNodeId),
    NewClass(TechNodeId),
}

struct NodeAnswer {
    number: i64,
    flag: bool,
    fields: Option<EeTechNodeFields>,
    data: EeTechNodeDataFields,
}

impl PlayerQuery for NodeRead {
    type Output = NodeAnswer;
    fn read(self, world: &crate::World, _: u64) -> NodeAnswer {
        let mut out = NodeAnswer { number: 0, flag: false, fields: None, data: EeTechNodeDataFields::default() };
        match self {
            Self::BuildTime(node) => out.number = i64::from(to::build_time(world, node)),
            Self::Fields(node) => out.fields = Some(*world.tech().fields(node)),
            Self::Data(node) => {
                if let Some(d) = world.tech().node_data(node) {
                    out.data = d.fields;
                }
            }
            Self::Available(node) => out.flag = world.tech().is_available(node),
            Self::NewClass(node) => {
                let effect = world
                    .tech()
                    .research_step(node, Some(0), None)
                    .1
                    .and_then(|step| step.effect)
                    .expect("researched event effect");
                out.number = i64::from(effect.mNewUnitClass);
            }
        }
        out
    }
}

struct SetNodeAllowed {
    node: TechNodeId,
    allowed: bool,
}

impl PlayerMutation for SetNodeAllowed {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        world.tech_mut().fields_mut(self.node).mIsAllowed = self.allowed;
    }
}

/// `node->GetBuildTime()`.
fn build_time(n: Option<TechNodeId>) -> i64 {
    #[cfg(not(test))]
    return NodeRead::BuildTime(n.expect("a live tech node")).query(0).number;
    #[cfg(test)]
    {
        let _ = n;
        0
    }
}

/// Changes a node's record (the statements pass a live node).
fn set_allowed(n: Option<TechNodeId>, allowed: bool) {
    SetNodeAllowed { node: n.expect("a live tech node"), allowed }.apply();
}

/// A node's record (a copy; the statements pass a live node).
fn fields(n: Option<TechNodeId>) -> EeTechNodeFields {
    NodeRead::Fields(n.expect("a live tech node")).query(0).fields.expect("live tech node fields")
}

/// `node->mData` (zeroed without node or data).
fn data(n: Option<TechNodeId>) -> EeTechNodeDataFields {
    n.map_or_else(EeTechNodeDataFields::default, |id| NodeRead::Data(id).query(0).data)
}

struct PlayerTechAvailable(i32);

impl PlayerQuery for PlayerTechAvailable {
    type Output = bool;
    fn read(self, world: &crate::World, player: u64) -> bool {
        crate::tech::nodes::PlayerTechnology(self.0).read(world, player).is_some_and(|n| world.tech().is_available(n))
    }
}

struct PlayerHasTree;

impl PlayerQuery for PlayerHasTree {
    type Output = bool;
    fn read(self, world: &crate::World, player: u64) -> bool {
        crate::tech::nodes::active_tree(world, player).is_some()
    }
}

struct ResearchOwner {
    unit: UnitId,
    player: u64,
    tree: Option<TechTreeId>,
}

impl ResearchOwner {
    fn read(world: &crate::World, handle: u64) -> Option<Self> {
        let unit = rec::unit_id_in(world, handle)?;
        let player = rec::player_handle_in(world, world.units().get(unit)?.rts.mPlayer);
        if player == 0 {
            return None;
        }
        let tree = crate::tech::nodes::active_tree(world, player);
        Some(Self { unit, player, tree })
    }

    fn technology(&self, world: &crate::World, technology: i32) -> Option<TechNodeId> {
        world.tech().tree_get(self.tree?, technology)
    }

    fn current(&self, world: &crate::World) -> Option<(i32, Option<TechNodeId>)> {
        let technology = world.units().get(self.unit)?.complex.mCurrentResearch;
        Some((technology, self.technology(world, technology)))
    }

    fn bind(&self, world: &crate::World) -> Option<BoundTree> {
        BoundTree::resolve(world, self.tree?)
    }
}

/// Read the queued task, including its output slot and any civilization
/// prerequisite, before research completion may mutate the tree.
struct Research {
    owner: ResearchOwner,
    technology: i32,
    node: Option<TechNodeId>,
    product: Option<u64>,
    bundeswehr: bool,
}

impl Research {
    fn read(world: &crate::World, handle: u64) -> Option<Self> {
        let owner = ResearchOwner::read(world, handle)?;
        let (technology, node) = owner.current(world)?;
        let fields = node.and_then(|n| world.tech().node_data(n)).map(|d| &d.fields);
        let product = fields.filter(|f| f.mMakesUnit).map(|f| class_slot(world, f.mUnitClass).unwrap_or(0));
        let id = crate::tech_consts::EECivPowerID::kCivPowerBundeswehr as i32;
        let bundeswehr = fields.is_some_and(|f| {
            !f.mMakesUnit
                && f.mKind == 3
                && world.tech().civ.power(id).is_some_and(|p| p.mTechnology as i32 == f.mPrerequisite1)
        });
        Some(Self { owner, technology, node, product, bundeswehr })
    }
}

pub(crate) fn due_research(unit: u64) -> Option<(i64, bool)> {
    let r = UnitQuery::Unit(unit).read(Research::read)??;
    r.node?;
    r.product.is_none().then_some((i64::from(r.technology), r.bundeswehr))
}

#[allow(dead_code)]
pub(crate) fn research_unit_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, tech: i64) {
    let pending = owner.inspect(|world| {
        let handle = UnitQuery::Unit(unit).resolve(world)?;
        let researcher = ResearchOwner::read(world, handle)?;
        Some((researcher.bind(world)?, researcher.unit))
    });
    if let Some((tree, researcher)) = pending {
        tree.walk_in(owner).research(tech as i32, Some(researcher));
    }
}

pub(crate) fn research_unit(unit: u64, tech: i64) {
    let pending = UnitQuery::Unit(unit).read(|world, handle| {
        let owner = ResearchOwner::read(world, handle)?;
        Some((owner.bind(world)?, owner.unit))
    });
    if let Some((tree, researcher)) = pending.flatten() {
        tree.walk().research(tech as i32, Some(researcher));
    }
}

/// `node->GetIsAvailable()` (the statements pass a live node).
fn available(n: Option<TechNodeId>) -> bool {
    NodeRead::Available(n.expect("a live tech node")).query(0).flag
}

/// `node->mData->mUnitClass`.
fn node_class(n: Option<TechNodeId>) -> i64 {
    data(n).mUnitClass as i64
}

/// Negative indices request the gate fallback. An empty or out-of-range
/// positive slot is instead a successful lookup of a null class.
fn class_slot(world: &crate::World, index: i32) -> Option<u64> {
    Some(world.unit_classes().handle_at(usize::try_from(index).ok()?).unwrap_or(0))
}

struct TechnologyClass(i32);

struct Product {
    #[cfg(not(test))]
    player: u64,
    node: Option<TechNodeId>,
    class: Option<u64>,
}

impl PlayerQuery for TechnologyClass {
    type Output = Product;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let node = crate::tech::nodes::PlayerTechnology(self.0).read(world, player);
        let index = node.and_then(|n| world.tech().node_data(n)).map_or(0, |d| d.fields.mUnitClass);
        Product {
            #[cfg(not(test))]
            player,
            node,
            class: class_slot(world, index),
        }
    }
}

pub trait ResearchHost {
    fn research_node(&mut self, unit: u64, technology: i64) -> u64;
    fn class_tech_node(&mut self, unit: u64, player: u64) -> u64;
    fn current_node(&mut self, unit: u64) -> u64;
    fn unload_research_media(&mut self, unit: u64);
    fn citizen_tech_has_type(&mut self, unit: u64) -> bool;
    fn node_available(&mut self, unit: u64, node: u64) -> bool;
    fn node_makes_unit(&mut self, unit: u64, node: u64) -> bool;
    fn node_unit_class(&mut self, unit: u64, node: u64) -> i64;
    fn node_build_time(&mut self, unit: u64, node: u64) -> i32;
    fn set_node_allowed(&mut self, unit: u64, node: u64, allowed: bool);
    fn node_allowed(&mut self, unit: u64, node: u64) -> bool;
    fn node_kind(&mut self, unit: u64, node: u64) -> i64;
    #[cfg(test)]
    fn unit_upgrade(&mut self, unit: u64, target: u64) -> u64;
    fn build_time_scale(&mut self, unit: u64, kind: i64) -> f32;
    fn upgrade_area_template(&mut self, unit: u64, player: u64, index: usize) -> Option<super::cu_body::AreaTemplate>;
}

#[cfg(not(test))]
#[allow(dead_code)]
pub(crate) fn unload_research_media_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) {
    let Some((player, node)) = owner.inspect(|world| {
        let handle = UnitQuery::Unit(unit).resolve(world)?;
        let research_owner = ResearchOwner::read(world, handle)?;
        Some((research_owner.player, research_owner.current(world)?.1))
    }) else {
        return;
    };
    to::unload_media_in(owner, node.expect("a live tech node"), player as usize);
}

#[cfg(not(test))]
impl ResearchHost for crate::units::cu_body::game::Game {
    fn research_node(&mut self, unit: u64, technology: i64) -> u64 {
        crate::tech::nodes::PlayerTechnology(technology as i32)
            .query(Roster::OwnerOf(unit))
            .map_or(0, TechNodeId::to_raw)
    }
    fn class_tech_node(&mut self, unit: u64, player: u64) -> u64 {
        UnitQuery::Unit(unit)
            .read(|world, handle| {
                let class = world.class(rec::unit_in(world, handle)?.unit.mUnitClass?)?;
                crate::tech::nodes::PlayerTechnology(class.fields.mTechnology as i32).read(world, player)
            })
            .flatten()
            .map_or(0, TechNodeId::to_raw)
    }
    fn current_node(&mut self, unit: u64) -> u64 {
        UnitQuery::Unit(unit)
            .read(|world, handle| ResearchOwner::read(world, handle)?.current(world)?.1)
            .flatten()
            .map_or(0, TechNodeId::to_raw)
    }
    fn unload_research_media(&mut self, unit: u64) {
        let Some((player, node)) = UnitQuery::Unit(unit)
            .read(|world, handle| {
                let owner = ResearchOwner::read(world, handle)?;
                Some((owner.player, owner.current(world)?.1))
            })
            .flatten()
        else {
            return;
        };
        to::unload_media(node.expect("a live tech node"), player as usize);
    }
    fn citizen_tech_has_type(&mut self, unit: u64) -> bool {
        UnitQuery::Unit(unit)
            .read(|world, handle| {
                let owner = ResearchOwner::read(world, handle)?;
                let node = owner.technology(world, T::kTechCitizen as i32)?;
                let class = world.class(world.units().get(owner.unit)?.unit.mUnitClass?)?;
                Some(world.tech().node_data(node)?.contains_class(class.fields.mUnitType as i32))
            })
            .flatten()
            .unwrap_or(false)
    }
    fn node_available(&mut self, _unit: u64, node: u64) -> bool {
        available(nd(node))
    }
    fn node_makes_unit(&mut self, _unit: u64, node: u64) -> bool {
        data(nd(node)).mMakesUnit
    }
    fn node_unit_class(&mut self, _unit: u64, node: u64) -> i64 {
        node_class(nd(node))
    }
    fn node_build_time(&mut self, _unit: u64, node: u64) -> i32 {
        build_time(nd(node)) as i32
    }
    fn set_node_allowed(&mut self, _unit: u64, node: u64, allowed: bool) {
        set_allowed(nd(node), allowed);
    }
    fn node_allowed(&mut self, _unit: u64, node: u64) -> bool {
        fields(nd(node)).mIsAllowed
    }
    fn node_kind(&mut self, _unit: u64, node: u64) -> i64 {
        data(nd(node)).mKind as i64
    }
    fn build_time_scale(&mut self, unit: u64, kind: i64) -> f32 {
        super::unit_queries::UnitQueries { unit, class: 0 }
            .inspect_target(|target| {
                let owner = target.owner()?;
                let upgrade = *owner.objects.upgrades.get(kind as i32 as usize)?;
                Some(target.world.upgrade(upgrade)?.fields.mBuildTimeScale)
            })
            .unwrap_or(0.0)
    }
    fn upgrade_area_template(&mut self, unit: u64, player: u64, index: usize) -> Option<super::cu_body::AreaTemplate> {
        crate::units::rec::with_unit_and_class(unit, |world, _, class| {
            let ty = class?.fields.mUnitType as i32 as usize;
            let upgrade = *world.player_by_handle(player)?.objects.upgrades.get(ty)?;
            super::cu_body::AreaTemplate::read(world, upgrade, index)
        })?
    }
}

#[cfg(test)]
use crate::units::cu_records::Trace;
#[cfg(test)]
impl<H: crate::units::cu_body::CuHost + ?Sized> ResearchHost for H {
    fn research_node(&mut self, unit: u64, technology: i64) -> u64 {
        self.record(Trace::ResearchNode, unit, 0, technology, 0, &mut [0.0; 4]) as u64
    }
    fn class_tech_node(&mut self, unit: u64, player: u64) -> u64 {
        self.record(Trace::ClassTechNode, unit, player, 0, 0, &mut [0.0; 4]) as u64
    }
    fn current_node(&mut self, unit: u64) -> u64 {
        self.record(Trace::CurrentNode, unit, 0, 0, 0, &mut [0.0; 4]) as u64
    }
    fn unload_research_media(&mut self, unit: u64) {
        self.record(Trace::UnloadResearchMedia, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn citizen_tech_has_type(&mut self, unit: u64) -> bool {
        self.record(Trace::CitizenTechHasType, unit, 0, 0, 0, &mut [0.0; 4]) != 0
    }
    fn node_available(&mut self, unit: u64, node: u64) -> bool {
        self.record(Trace::NodeAvailable, unit, node, 0, 0, &mut [0.0; 4]) != 0
    }
    fn node_makes_unit(&mut self, unit: u64, node: u64) -> bool {
        self.record(Trace::NodeMakesUnit, unit, node, 0, 0, &mut [0.0; 4]) != 0
    }
    fn node_unit_class(&mut self, unit: u64, node: u64) -> i64 {
        self.record(Trace::NodeUnitClass, unit, node, 0, 0, &mut [0.0; 4])
    }
    fn node_build_time(&mut self, unit: u64, node: u64) -> i32 {
        self.record(Trace::NodeBuildTime, unit, node, 0, 0, &mut [0.0; 4]) as i32
    }
    fn set_node_allowed(&mut self, unit: u64, node: u64, allowed: bool) {
        self.record(Trace::SetNodeAllowed, unit, node, i64::from(allowed), 0, &mut [0.0; 4]);
    }
    fn node_allowed(&mut self, unit: u64, node: u64) -> bool {
        self.record(Trace::NodeAllowed, unit, node, 0, 0, &mut [0.0; 4]) != 0
    }
    fn node_kind(&mut self, unit: u64, node: u64) -> i64 {
        self.record(Trace::NodeKind, unit, node, 0, 0, &mut [0.0; 4])
    }
    fn unit_upgrade(&mut self, unit: u64, target: u64) -> u64 {
        self.record(Trace::UnitUpgrade, unit, target, 0, 0, &mut [0.0; 4]) as u64
    }
    fn build_time_scale(&mut self, unit: u64, kind: i64) -> f32 {
        f32::from_bits(self.record(Trace::BuildTimeScale, unit, 0, kind, 0, &mut [0.0; 4]) as u32)
    }
    fn upgrade_area_template(&mut self, unit: u64, player: u64, index: usize) -> Option<super::cu_body::AreaTemplate> {
        super::cu_body::AreaTemplate::recorded(self.record(
            Trace::UpgradeAreaTemplate,
            unit,
            player,
            index as i64,
            0,
            &mut [0.0; 4],
        ))
    }
}

/// Resolve one completed queue entry. A unit-producing node returns its
/// class, including zero if the table slot is missing. All other nodes
/// complete their research immediately, before the building stops its effect.
#[allow(dead_code)]
pub(super) fn complete_research_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) -> Option<u64> {
    let (task, tree) = owner.inspect(|world| {
        let handle = UnitQuery::Unit(unit).resolve(world)?;
        let task = Research::read(world, handle)?;
        let tree = if task.product.is_none() { task.owner.bind(world) } else { None };
        Some((task, tree))
    })?;
    if let Some(tree) = tree {
        tree.walk_in(owner).research(task.technology, Some(task.owner.unit));
    }
    task.product
}

pub(super) fn complete_research(unit: u64) -> Option<u64> {
    let (task, tree) = UnitQuery::Unit(unit).read(|world, handle| {
        let task = Research::read(world, handle)?;
        let tree = if task.product.is_none() { task.owner.bind(world) } else { None };
        Some((task, tree))
    })??;
    if let Some(tree) = tree {
        tree.walk().research(task.technology, Some(task.owner.unit));
    }
    task.product
}

#[cfg(not(test))]
pub(crate) fn gate_plan(index: i32, technology: i32) -> super::ucb_gate::GatePlan {
    let Product { player, class, .. } = TechnologyClass(technology).query(Roster::Slot(index as usize));
    let class = class.unwrap_or_else(|| crate::units::uc_host_fwd::technology_class(player, technology));
    super::ucb_gate::GatePlan { player, class }
}
#[cfg(not(test))]
pub(super) enum GateResearch {
    BeforePlacement,
    AfterPlacement,
}

#[cfg(not(test))]
impl super::player::PlayerQuery for GateResearch {
    // No node is returned if placement must run first. It may update the tree.
    type Output = Option<TechNodeId>;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        if matches!(self, Self::BeforePlacement)
            && world.shared.editor.in_editor()
            && !crate::world::WorldView::from_world(world).is_some_and(|w| w.game_screen_active())
        {
            return None;
        }
        let owner = world.player_id_of_addr(player as usize).and_then(|id| world.player(id));
        let tree = owner.and_then(|pl| pl.objects.mTechnologies);
        let node = tree.and_then(|t| world.tech().tree_get(t, T::kTechGateSpace as i32));
        Some(node.expect("a live tech node"))
    }
}

#[cfg(not(test))]
pub(crate) fn space_gates(world: &crate::World, node: TechNodeId, class: u64) -> bool {
    world.tech().is_available(node)
        && world
            .unit_classes()
            .by_handle(class)
            .is_some_and(|c| c.fields.mUnitType != crate::unit_ids::EEUnitTypeID::kUnitTypeGatePalisades as u32)
}

/// The fighters of the air host (EEUnitClassAir.cpp `kUcaFighters`).
const UCA_FIGHTERS: [i32; 3] =
    [T::kTechInf15Watchman as i32, T::kTechInf14Guardian as i32, T::kTechInf13Sentinel as i32];

/// Select a carrier fighter only if the player's technology is both available and allowed.
pub(crate) fn carrier_fighter(player: i32, priority: usize) -> Option<usize> {
    struct CarrierFighter(i32);
    impl PlayerQuery for CarrierFighter {
        type Output = Option<usize>;
        fn read(self, world: &crate::World, player: u64) -> Option<usize> {
            let node = crate::tech::nodes::PlayerTechnology(self.0).read(world, player)?;
            let tech = world.tech();
            (tech.is_available(node) && tech.fields(node).mIsAllowed)
                .then(|| tech.node_data(node).map_or(0, |d| d.fields.mUnitClass as usize))
        }
    }
    CarrierFighter(*UCA_FIGHTERS.get(priority)?).query(Roster::Slot(player as usize))
}

/// A missing technology drops the order. A missing class only disallows the node.
pub(crate) fn repair_technology(unit: u64, tech: i32, check_class: bool) -> bool {
    struct RepairTechnology {
        unit: u64,
        tech: i32,
        check_class: bool,
    }
    impl PlayerMutation for RepairTechnology {
        type Output = bool;
        fn apply_in(self, world: &mut crate::World) -> bool {
            let player = Roster::OwnerOf(self.unit).resolve(world);
            let Product { node: Some(node), class, .. } = TechnologyClass(self.tech).read(world, player) else {
                return false;
            };
            if self.check_class && class.unwrap_or(0) == 0 {
                world.tech_mut().fields_mut(node).mIsAllowed = false;
            }
            true
        }
    }
    RepairTechnology { unit, tech, check_class }.apply()
}

/// Keep the index when the technology exists but its calamity slot is empty.
/// A missing node leaves the caller's output untouched.
pub(super) struct TechnologyCalamity(pub i32);

impl PlayerQuery for TechnologyCalamity {
    type Output = Option<(u32, Option<crate::tech::calamity_class::ClassSnapshot>)>;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let node = crate::tech::nodes::PlayerTechnology(self.0).read(world, player)?;
        let index = world.tech().node_data(node).map_or(0, |data| data.fields.mCalamity);
        let class = world.shared.environment.calamities.class(crate::tech::calamity_class::ClassKey::Index(index));
        Some((index, class))
    }
}

pub(crate) fn wall_class(player: u64, tech: i64) -> u64 {
    TechnologyClass(tech as i32).query(player).class.unwrap_or(0)
}

#[cfg(not(test))]
impl crate::units::uh_body::ResearchQueries for crate::units::uh_body::game::UhGame<'_> {
    fn tech_class(&mut self, player: u64, technology: i64) -> u64 {
        self.0.inspect(|w| TechnologyClass(technology as i32).read(w, player).class.unwrap_or(0))
    }
    fn tech_node(&mut self, player: u64, technology: i64) -> u64 {
        self.0.inspect(|w| h(crate::tech::nodes::PlayerTechnology(technology as i32).read(w, player)) as u64)
    }
    fn research_properties(
        &mut self,
        player: u64,
        technology: i32,
    ) -> Option<crate::units::uh_body::ResearchProperties> {
        self.0.inspect(|w| super::uh_body::ResearchOptions(technology).read(w, player))
    }
}

pub(crate) struct GoalCall {
    pub op: GoalOp,
    pub a: u64,
    pub b: u64,
    pub arg: i64,
}

pub(crate) fn goal_in(owner: Option<&dyn crate::world::game_hooks::GameWorld>, req: GoalCall) -> Option<i64> {
    let Some(owner) = owner else {
        return goal(req.op, req.a, req.b, req.arg);
    };
    let read_node = |read: NodeRead| owner.inspect(|w| read.read(w, 0));
    Some(match req.op {
        GoalOp::TechTreeGet => owner.inspect(|world| {
            let handle = UnitQuery::Unit(req.a).resolve(world)?;
            Some(h(ResearchOwner::read(world, handle)?.technology(world, req.arg as i32)))
        })?,
        GoalOp::PlayerHasTech => i64::from(owner.inspect(|w| PlayerHasTree.query_in(w, req.a))),
        GoalOp::ResearchClass => {
            let (tree, tech) = owner.inspect(|world| {
                let handle = UnitQuery::Unit(req.b).resolve(world)?;
                let tree = ActiveTree.query_in(world, req.a);
                let class = world.class(rec::unit_in(world, handle)?.unit.mUnitClass?)?;
                Some((tree, class.fields.mTechnology))
            })?;
            if let Some(tree) = tree {
                tree.walk_in(owner).research(tech as i32, None);
            }
            0
        }
        GoalOp::PlayerTechAvailable => {
            i64::from(owner.inspect(|w| PlayerTechAvailable(req.arg as i32).query_in(w, req.a)))
        }
        GoalOp::NodeNewClass => read_node(NodeRead::NewClass(nd(req.a).expect("a live tech node"))).number,
        GoalOp::NodeAvailable => i64::from(read_node(NodeRead::Available(nd(req.a).expect("a live tech node"))).flag),
        GoalOp::NodeId => nd(req.a).map_or(0, |id| i64::from(read_node(NodeRead::Data(id)).data.mID)),
        GoalOp::NodeKind => nd(req.a).map_or(0, |id| i64::from(read_node(NodeRead::Data(id)).data.mKind)),
        GoalOp::NodeBuildTime => {
            #[cfg(not(test))]
            {
                read_node(NodeRead::BuildTime(nd(req.a).expect("a live tech node"))).number
            }
            #[cfg(test)]
            {
                0
            }
        }
        _ => return None,
    })
}

/// The goal host's statement `op` (EEUGRust.cpp `GoalOp`; `i0` its first integer).
fn goal(op: GoalOp, a: u64, b: u64, i0: i64) -> Option<i64> {
    Some(match op {
        GoalOp::TechTreeGet => UnitQuery::Unit(a)
            .read(|world, handle| Some(h(ResearchOwner::read(world, handle)?.technology(world, i0 as i32))))??,
        GoalOp::PlayerHasTech => i64::from(PlayerHasTree.query(a)),
        GoalOp::ResearchClass => {
            let (tree, tech) = UnitQuery::Unit(b).read(|world, handle| {
                let tree = ActiveTree.read(world, a);
                let class = world.class(rec::unit_in(world, handle)?.unit.mUnitClass?)?;
                Some((tree, class.fields.mTechnology))
            })??;
            if let Some(tree) = tree {
                tree.walk().research(tech as i32, None);
            }
            0
        }
        GoalOp::PlayerTechAvailable => i64::from(PlayerTechAvailable(i0 as i32).query(a)),
        GoalOp::NodeNewClass => NodeRead::NewClass(nd(a).expect("a live tech node")).query(0).number,
        GoalOp::NodeAvailable => i64::from(available(nd(a))),
        GoalOp::NodeId => data(nd(a)).mID as i64,
        GoalOp::NodeKind => data(nd(a)).mKind as i64,
        GoalOp::NodeBuildTime => build_time(nd(a)),
        _ => return None,
    })
}

#[cfg(not(test))]
pub(super) fn tech_available(player: u64, technology: i64) -> bool {
    PlayerTechAvailable(technology as i32).query(player)
}

/// Both the command's range and the goal's class come from the caster's
/// current player. A missing technology has no snapshot. A missing slot
/// leaves the technology's index intact but requires reaching the target.
#[cfg(not(test))]
pub(super) struct Caster {
    pub origin: [f32; 3],
    pub index: u32,
    pub class: Option<crate::tech::calamity_class::ClassSnapshot>,
}

#[cfg(not(test))]
impl Caster {
    pub fn read(unit: u64, technology: i32) -> Option<Self> {
        crate::units::player_units::UnitQuery::Unit(unit).read(|world, handle| {
            let source = rec::unit_in(world, handle)?;
            let owner = world.player_handle(source.rts.mPlayer?);
            if owner == 0 {
                return None;
            }
            let (index, class) = TechnologyCalamity(technology).read(world, owner)?;
            Some(Self { origin: super::uu_cases::unit_position_in(world, source), index, class })
        })?
    }
}

pub(super) fn space_wall_available(player: u64) -> bool {
    PlayerTechAvailable(T::kTechWallSpace as i32).query(player)
}

#[cfg(test)]
mod slot_tests {
    use super::*;
    #[test]
    fn queued_research_keeps_the_original_unit_generation() {
        let mut world = crate::World::new();
        let player = crate::ids::PlayerId::new(1).unwrap();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mPlayer = Some(player);
        unit.complex.mCurrentResearch = 42;
        let (id, handle) = world.units_mut().insert(unit, true);
        assert!(Research::read(&world, handle).is_none());
        world.set_player(player, Box::new(crate::world::Player::new()));
        let task = Research::read(&world, handle).unwrap();
        assert_eq!(task.technology, 42);
        assert_eq!(task.owner.unit, id);
        let old = world.units_mut().remove(id).unwrap();
        let (replacement, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        assert_ne!(replacement, task.owner.unit);
        assert!(world.units().get(task.owner.unit).is_none());
        assert!(ResearchOwner::read(&world, handle).is_none());
        drop(old);
    }

    #[test]
    fn queued_technology_follows_the_installed_tree_not_just_the_player_handle() {
        let mut world = crate::World::new();
        let slot = crate::ids::PlayerId::new(1).unwrap();
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mPlayer = Some(slot);
        unit.complex.mCurrentResearch = 0;
        let (_, handle) = world.units_mut().insert(unit, true);
        let store = world.tech_mut();
        let tree = store.new_tree();
        let epoch = store.new_node(true);
        let data = store.new_data();
        store.data_mut(data).unwrap().fields.mID = 0;
        store.fields_mut(epoch).mData = Some(data);
        store.tree_fields_mut(tree).epochs_mut().push(epoch);
        let mut owner = Box::new(crate::world::Player::new());
        owner.objects.mTechnologies = Some(tree);
        let player = world.register_unplaced_player(owner);
        world.stage_player(slot, player as usize);
        let staged = ResearchOwner::read(&world, handle).unwrap();
        assert_eq!(staged.player, player);
        assert_eq!(staged.current(&world), Some((0, None)));
        world.install_player_from_handle(slot, player);
        let installed = ResearchOwner::read(&world, handle).unwrap();
        assert_eq!(installed.current(&world), Some((0, Some(epoch))));
        world.player_mut(slot).unwrap().objects.mTechnologies = None;
        assert_eq!(ResearchOwner::read(&world, handle).unwrap().current(&world), Some((0, None)));
    }

    #[test]
    fn missing_slots_do_not_trigger_the_negative_gate_fallback() {
        let mut w = crate::World::new();
        let class = w.unit_classes_mut().insert(crate::ids::ClassId::new(2), crate::world::UnitClass::new());
        assert_eq!(class_slot(&w, -1), None);
        assert_eq!(class_slot(&w, 1), Some(0));
        assert_eq!(class_slot(&w, i32::MAX), Some(0));
        assert_eq!(class_slot(&w, 2), Some(class));
    }
}
