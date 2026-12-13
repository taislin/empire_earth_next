//! The tech tree's C++ bodies (was EETechTree.cpp's EETechHost and EETechMedia, the tree's file load, its
//! interface refresh and the cost sum's callbacks; EETechTreeEpoch.cpp's node list walks and media; EETechTreeNode.cpp's
//! cost): the walks themselves are ee_sim tech's (nodes.rs); this is the host they call, now Rust over one-statement
//! cases of EETechTree.cpp's `EECore9OpD6` and EETechTreeNode.cpp's `EECore9OpD7` ([`crate::gamecpp::EeGameCpp`]'s `Tk` ops).
//! The trees', epochs', nodes' and node data's plain members are read in place through their Rust records.
//!
//! Simulation code (RUST_PLAN 2.1): the cost's inputs are the C++'s values; the formula is ee_sim's `ee_tech_node_cost`.

use std::ffi::c_void;

use ee_sim::ids::TechNodeId;
use ee_sim::tech::ffi::ee_tech_sum_costs;
use ee_sim::tech::node_media::{EE_TECH_HOST_MEDIA, EE_TECH_HOST_MEDIA_EFFECT};
use ee_sim::tech::nodes::{
    EeTechHostIo, EeTechNodeDataFields, EE_TECH_HOST_ASSERT, EE_TECH_HOST_CLASS_TYPE, EE_TECH_HOST_EFFECT,
    EE_TECH_HOST_EFFECT_COUNT, EE_TECH_HOST_EPOCH, EE_TECH_HOST_EPOCHS, EE_TECH_HOST_EVENTS_ENABLED,
    EE_TECH_HOST_IS_LOCAL, EE_TECH_HOST_NEEDS_UNIT_MEDIA, EE_TECH_HOST_NODE, EE_TECH_HOST_ON_RESEARCHED,
    EE_TECH_HOST_SHOW_EPOCH_NAME, EE_TECH_HOST_STATISTIC, EE_TECH_HOST_TRIGGER, EE_TECH_HOST_UNLOAD_UNIT_MEDIA,
    EE_TECH_HOST_UPDATE_INTERFACE,
};
use ee_sim::tech::nodes_capture::{EE_TECH_HOST_PLAYER_INDEX, EE_TECH_HOST_UNIT_ID};
use ee_sim::tech::tech_ids::{ee_tech_clear_node_epochs, ee_tech_set_epoch_count};
use ee_sim::tech::tree::{node_cost, EeTechCostInput};
use ee_sim::tech::tree::{SumCostsNode, SumCostsView};

use super::load;
use super::objects as ob;
use crate::gamecpp::{h, O, P};
use ee_data::world_constants::EEWorldConstant as W;

/// `gWorldTable.GetFloatValue(row)`.
fn world_float(row: W) -> f32 {
    ee_data::tables::ee_data_world_entry(row as u32).mFloatValue
}
use ee_data::tables::EeDataGameVariantFields;
use ee_sim::tech::capture_rec::ee_tech_capture_cost;
use ee_sim::tech::ffi::ee_tech_epoch_cost_scale;
use ee_sim::tech::node_media::cost_string;
use ee_sim::tech::nodes::EeTechNodeOp;
use ee_sim::tech::store;

/// `kErrorOK`.
const TK_OK: i64 = 0;
/// The statistics series OnResearched resets (EEPlayer::mSavedGroups' 0x13).
const TK_STAT_EPOCHS: i64 = 0x13;

fn node_data(node: TechNodeId) -> EeTechNodeDataFields {
    ob::nd(node)
}

/// The media mask's media kinds (ee_sim tech node_media.rs EE_TECH_MEDIA_*): one media call on the player's behalf.
fn media(player: P, what: i32, id: i32, load: bool) {
    use ee_sim::tech::node_media::{
        EE_TECH_MEDIA_AREA_EFFECT, EE_TECH_MEDIA_BUTTON, EE_TECH_MEDIA_CLASS, EE_TECH_MEDIA_CLASS_BUTTONS,
        EE_TECH_MEDIA_EPOCH, EE_TECH_MEDIA_ITEM, EE_TECH_MEDIA_SLEEP, EE_TECH_MEDIA_SOUND,
    };
    let id = id as i64;
    let op = match what {
        EE_TECH_MEDIA_BUTTON => {
            // EEButtonObject::Get(id)->Acquire() / Release() (ee_game's bodies)
            let button = ob::button_get(id) as *mut c_void;
            if load {
                crate::gamecpp::db_media::ee_gamecpp_db_button_acquire(button);
            } else {
                crate::gamecpp::db_media::ee_gamecpp_db_button_release(button);
            }
            return;
        }
        EE_TECH_MEDIA_AREA_EFFECT => {
            // gAEManager's template media (the original's unload called LoadTemplateMedia again)
            #[cfg(not(test))]
            crate::screens::area_effect_ffi::ee_screens_aem_template_media(
                crate::screens::ae_direct::aem_manager(),
                id as u64,
                load,
            );
            return;
        }
        EE_TECH_MEDIA_ITEM => {
            // EEMedia::Get(id)->LoadMedia() / UnloadMedia()
            let item = crate::preload_media::media_get(id as u32 as u64);
            crate::preload_media::media_load(item, load);
            return;
        }
        EE_TECH_MEDIA_SOUND => {
            crate::gamecpp::sound_object_load(id as i32, load);
            return;
        }
        EE_TECH_MEDIA_CLASS => {
            if load {
                crate::preload::set_unit_class_media(player, id);
                return;
            }
            O::PlUnloadClassMedia
        }
        EE_TECH_MEDIA_CLASS_BUTTONS => {
            if load {
                O::PlLoadButtons
            } else {
                O::PlUnloadClassButtons
            }
        }
        EE_TECH_MEDIA_EPOCH => {
            // the player's EpochMediaLoaded / EpochMediaUnloaded (a computer player's only)
            // SAFETY: a live player
            ee_sim::units::player_kind::ee_units_player_epoch_media(player as *mut c_void, id as i32, load);
            return;
        }
        EE_TECH_MEDIA_SLEEP => {
            ee_base::plat_core::time::PlatSleep(1);
            return;
        }
        _ => return,
    };
    h(op, player, &[id]);
}

/// EETechTree::UpdateInterface: for the local player's tree, the new epoch's name shown and the main game form's
/// group panel refreshed.
pub fn ee_gamecpp_tech_update_interface(tree: *mut c_void, epoch_changed: bool) {
    let tree = tree as P;
    let current = crate::gamecpp::records::PlayerRoster::capture().current();
    if current == 0 || load::player_index(tree) as i64 != ob::player_id(current) {
        return;
    }
    if epoch_changed {
        show_epoch_name(tree, None);
    } else {
        refresh_group();
    }
}

/// The epoch's name (the current epoch's, or `epoch`'s) posted, then the group panel refreshed.
fn show_epoch_name(tree: P, epoch: Option<i64>) {
    let epoch = epoch.unwrap_or_else(|| ob::with_tree(tree, |t| t.mCurrentEpoch as i64));
    let title = ee_sim::tech::tech_ids::ee_tech_epoch_title_id(epoch as i32) as i32;
    ob::with_tree_mut(tree, |t| t.mEpochNameID = title);
    // gUserInterface->PostShowEpochName()
    crate::screens::ui_objects::ui_post(0x404, std::ptr::null_mut(), std::ptr::null_mut());
    refresh_group();
}

/// `if (gUIManager->GetMainGameForm()) ...->mRefreshGroup = true`.
fn refresh_group() {
    crate::gamecpp::records::with_main_form(|m| {
        m.mRefreshGroup = true;
    });
}

/// `ESVERIFY_AT(false, line)` (EEPlayer.cpp's TkAssert).
fn verify_failed(line: i64) {
    ee_base::error::verify("C:\\EEX\\Empire Earth\\Player\\EEPlayer.cpp", line as u32, "false");
}

fn world_options_ref() -> &'static ee_sim::app::options_fields::EeAppOptionsFields {
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    // SAFETY: the world's live game options record
    crate::gamecpp::records::world_options_mut(world)
}

/// `EEGameVariant::GetGameVariant(gWorld.mGameOptions.mVariant)`'s record.
pub(crate) fn world_variant() -> EeDataGameVariantFields {
    let variant = world_options_ref().mVariant;
    ee_data::tables::game_variant(variant as usize).expect("active world game variant")
}

/// `gUnitClassTable[class]->HasRallyPoint()` (false without the class).
fn class_has_rally_point(class: i64) -> bool {
    use ee_sim::unit_ids::{EEUnitCategory, EEUnitTypeID};
    let Ok(idx) = usize::try_from(class) else { return false };
    let Some((c, can_set, category, air, unit_type)) = crate::gamecpp::records::with_class_at(idx, |view| {
        let f = &view.unit_class().fields;
        (view.handle() as P, f.mCanSetRallyPoint, f.mCategory, f.mAirTrafficType, f.mUnitType)
    }) else {
        return false;
    };
    let land = crate::gamecpp::gameops_direct::uc_is_land_building(c, &[], &[]) != 0;
    (land && can_set)
        || ((category == EEUnitCategory::kUnitCategoryNavalBuilding as u32
            || category == EEUnitCategory::kUnitCategorySpaceBuilding as u32)
            && air != 0)
        || unit_type as i32 == EEUnitTypeID::kUnitTypeCpMissileBase as i32
}

/// The walks' host (ee_sim tech nodes.rs EE_TECH_HOST_*; was EETechTree.cpp's EETechHost): the tree's containers, the
/// entry points the simulation capture wraps, the world, the events, the interface and the media.
pub fn ee_gamecpp_tech_host(tree: ee_sim::tech::nodes::TechCtx, op: i32, io: &mut EeTechHostIo) -> i32 {
    let tree = tree.0;
    // the call's node (the ops that read it are passed one)
    let node = io.node;
    let node = || node.expect("the call's tech node");
    let unit = io.unit as P;
    let v = &mut io.v;
    match op {
        EE_TECH_HOST_EPOCHS => v[0] = ob::epoch_count(tree) as i32,
        EE_TECH_HOST_EPOCH => io.node = Some(ob::epoch_at(tree, v[0] as i64)),
        EE_TECH_HOST_PLAYER_INDEX => v[0] = load::player_index(tree) as i64 as i32,
        EE_TECH_HOST_UNIT_ID => {
            // the complex unit's mUnitID
            let id = ee_sim::units::unit_geom::with_unit(unit as u64, |u| u.id());
            v[0] = if unit != 0 { id.unwrap_or(0) as i32 } else { -1 };
        }
        EE_TECH_HOST_NODE => {
            let Some(found) = ob::get(tree, v[0] as i32) else {
                return 0;
            };
            io.node = Some(found);
            return 1;
        }
        EE_TECH_HOST_NEEDS_UNIT_MEDIA => return load::ee_gamecpp_tech_needs_unit_media(node(), true) as i32,
        EE_TECH_HOST_TRIGGER => {
            let (index, player) = (load::player_index(tree), load::player_pointer(tree));
            ee_sim::scenario::event::ee_scenario_ev_trigger(
                v[0] as i32,
                index,
                v[1] as i32,
                player as *mut c_void,
                unit as *mut c_void,
            );
        }
        EE_TECH_HOST_UPDATE_INTERFACE => ee_gamecpp_tech_update_interface(tree as *mut c_void, v[0] != 0),
        EE_TECH_HOST_ON_RESEARCHED => {
            // OnResearched 0x1ccdac: the player's epoch hook and statistics series 0x13 (its unit: always NULL)
            let player = tree_player(tree);
            if player != 0 {
                // SAFETY: a live player
                ee_sim::units::player_kind::ee_units_player_epoch_reached(player as *mut c_void, v[0] as i32);
                // SAFETY: as above (`mSavedGroups.Reset(0x13, 1)`)
                ee_sim::units::player_stats::player_record(player as u64, 1, TK_STAT_EPOCHS, 1);
            }
        }
        EE_TECH_HOST_STATISTIC => {
            // `mSavedGroups.Set(series, value)` (v[0] 2) or `Reset(series, 1)` of the tree's player
            let player = if v[0] == 1 { tree_player(tree) } else { load::player_pointer(tree) };
            let (what, value) = if v[0] == 2 { (0, v[2] as i64) } else { (1, 1) };
            // SAFETY: the tree's live player
            ee_sim::units::player_stats::player_record(player as u64, what, v[1] as i64, value);
        }
        EE_TECH_HOST_UNLOAD_UNIT_MEDIA => {
            let player = tree_player(tree);
            h(O::PlUnloadClassMedia, player, &[v[0] as i64]);
        }
        EE_TECH_HOST_EVENTS_ENABLED => {
            ee_sim::scenario::event_native::set_events_enabled(v[0] != 0);
        }
        EE_TECH_HOST_IS_LOCAL => {
            let roster = crate::gamecpp::records::PlayerRoster::capture();
            return (roster.at(load::player_index(tree) as i64) == roster.current()) as i32;
        }
        EE_TECH_HOST_SHOW_EPOCH_NAME => show_epoch_name(tree, Some(v[0] as i64)),
        EE_TECH_HOST_ASSERT => {
            verify_failed(v[0] as i64);
        }
        EE_TECH_HOST_EFFECT_COUNT => {
            return ee_sim::scenario::event::event_effect_count(node_data(node()).mResearchedEvent)
                .map_or(0, |n| n as i32);
        }
        EE_TECH_HOST_EFFECT => {
            let e = effect(node(), v[0]);
            (v[0], v[1], v[2]) = (e.mKind, e.mUnitClass, e.mTechnology);
        }
        EE_TECH_HOST_MEDIA_EFFECT => {
            let e = effect(node(), v[0]);
            v[0] = e.mKind;
            v[1] = match e.mKind {
                1 => e.mButton,
                2 => e.mAreaEffect,
                6 => e.mMediaIndex,
                0x13 => e.mNewUnitClass,
                _ => e.mSoundID,
            };
            v[2] = (e.mAttribute == 0x28) as i32;
        }
        EE_TECH_HOST_MEDIA => media(unit, v[0], v[1], v[2] != 0),
        EE_TECH_HOST_CLASS_TYPE => {
            let Some(kind) = crate::gamecpp::records::with_class_at(v[0] as usize, |class| class.unit_type()) else {
                return 0;
            };
            v[0] = kind as i32;
            return 1;
        }
        _ => {}
    }
    0
}

/// Effect `i` of the node's researched event (a record of gEventEffects, copied out).
fn effect(node: TechNodeId, i: i32) -> ee_sim::scenario::event::EeScenarioEvEffect {
    let ev_id = node_data(node).mResearchedEvent;
    let id = ee_sim::scenario::event::event_effect_index(ev_id, i as u32 as usize).unwrap_or(100000);
    ee_sim::scenario::event::effect_by_index(id as u32).unwrap_or_default()
}

/// EETechTree::Load (the tech tree file): every epoch block (the original: exactly 15), the epoch count, and the
/// epoch range reset to all epochs.
pub fn ee_gamecpp_tech_load_file(tree: *mut c_void, file: *mut c_void) -> i32 {
    let (tree, file) = (tree as P, file as P);
    let mut result = TK_OK;
    crate::gamecpp::gameops_direct::file_open_read(file, &[], &[]);
    let mut length: u32 = 0;
    crate::gamecpp::db_text::file_length(file, &mut length);
    let mut position: i32 = 0;
    let mut count: i64 = 0;
    ee_tech_clear_node_epochs();
    while result == TK_OK
        && ee_base::fs::CppFile(file as *mut _).position(&mut position) as i64 == TK_OK
        && (position as u32) < length
    {
        ob::epochs_resize(tree, count + 1);
        result = load::ee_gamecpp_tech_epoch_load(ob::epoch_at(tree, count), file as *mut c_void, tree as *mut c_void)
            as i64;
        count += 1;
    }
    ee_tech_set_epoch_count(count as i32);
    ob::with_tree_mut(tree, |t| {
        t.mStartEpoch = 0;
        t.mIsLoaded = false;
        t.mEndEpoch = (count - 1) as i32;
    });
    crate::gamecpp::gameops_direct::file_close(file, &[], &[]);
    result as i32
}

/// EETechTree::UnloadAll: every epoch unloaded.
pub fn ee_gamecpp_tech_unload_all(tree: *mut c_void) {
    let tree = tree as P;
    for i in 0..ob::epoch_count(tree) {
        ee_gamecpp_tech_epoch_delete_nodes(ob::epoch_at(tree, i), true);
    }
}

/// EETechTree::GetNodeIDs (`all`) and GetEpochNodeIDs: the node ids of every epoch, or of one (out of range: none).
pub fn ee_gamecpp_tech_node_ids(tree: P, all: bool, epoch: i32) -> Vec<i32> {
    let tree = ob::live_tree(tree);
    store::with(|s| {
        let mut ids = Vec::new();
        for (i, &node) in s.tree_fields(tree).epochs().iter().enumerate() {
            if all || i as i64 == epoch as i64 {
                if let Some(lists) = s.lists(node) {
                    ids.extend(lists.nodes.keys().copied());
                }
            }
        }
        ids
    })
}

/// SumCosts visits a node, then asks for each of its five resource costs.
/// Only retain owned pricing data for that run of requests, never a store
/// borrow over availability checks or a recursive visit.
struct TreeSumView {
    tree: ee_sim::ids::TechTreeId,
    current: Option<PreparedCost>,
}

impl SumCostsView for TreeSumView {
    fn node(&mut self, id: i32) -> Option<SumCostsNode> {
        self.current = None;
        let (node, d, researched, unit_class) = store::with(|s| {
            let node = s.tree_get(self.tree, id)?;
            let d = s.node_data(node).expect("a loaded tech node's data");
            Some((node, d.fields, s.fields(node).mIsResearched, d.unit_class(0)))
        })?;
        let available = ob::is_available(node);
        Some(SumCostsNode {
            id: d.mID,
            unit_class,
            prerequisites: [d.mPrerequisite1, d.mPrerequisite2, d.mPrerequisite3, d.mPrerequisite4],
            available,
            researched,
        })
    }
    fn cost(&mut self, id: i32, resource: i32, unit_class: i32) -> i32 {
        let tree = self.tree;
        let price = self.current.get_or_insert_with(|| {
            let source = store::with(|s| {
                let node = s.tree_get(tree, id).expect("the tree's tech node");
                CostSource::read(s, node, unit_class)
            });
            source.prepare()
        });
        debug_assert_eq!((price.technology, price.unit_class), (id, unit_class));
        price.resource(resource, 1.0)
    }
    fn class_technology(&mut self, unit_class: i32) -> i32 {
        ob::class_technology(unit_class as i64) as i32
    }
}

/// EETechTree::SumCostsUncaptured: the resource costs of a tech and every unresearched prerequisite and upgrade path
/// to it (ee_sim's sum over the tree's nodes).
pub fn ee_gamecpp_tech_sum_costs(tree: *mut c_void, id: i32, unit_class: i32, costs: &mut [i32; 7]) {
    let Some(tree) = ob::tree_id(tree as P) else {
        return;
    };
    ee_tech_sum_costs(&mut TreeSumView { tree, current: None }, id, unit_class, costs);
}

/// Fields needed to price one technology for a given producing class.
/// A class-specific cost table replaces all seven default entries.
struct CostSource {
    costs: [i32; 7],
    technology: i32,
    unit_class: i32,
    product: Option<i32>,
    wonder_epoch: Option<i32>,
    owner: P,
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
            owner: tree.mPlayer.raw() as P,
            player_index: tree.mPlayerIndex,
            current_epoch: tree.mCurrentEpoch,
            epochs_advanced: n.is_epoch().then(|| tree.mCurrentEpoch.wrapping_sub(tree.mStartEpoch) as u32),
        }
    }

    /// Upgrade and variant reads can re-enter the simulation. Resolve them
    /// only after the technology store borrow has ended.
    fn prepare(self) -> PreparedCost {
        let mut input = EeTechCostInput::default();
        let epoch = self.epochs_advanced.map(|advanced| {
            let variant = world_variant();
            EpochFactors {
                advanced,
                later: variant.mEpochCostFactor,
                second: variant.mSecondEpochCostFactor,
                first: variant.mFirstEpochCostFactor,
            }
        });
        if let Some(product) = self.product {
            input.makes_unit = true;
            let player = if self.owner == 0 { ob::world_player(i64::from(self.player_index)) } else { self.owner };
            let stats = ee_sim::units::player_upgrades::upgrade(player as u64, product as i64) as P;
            if let Some(epoch) = self.wonder_epoch {
                input.wonder_epoch_scaled = true;
                input.epochs_since = self.current_epoch - epoch;
                // gWorldTable.GetFloatValue(kWorldUnitEpochCostFactor)
                input.epoch_cost_factor = world_float(W::kWorldUnitEpochCostFactor);
            }
            let variant = world_variant();
            // gUnitSetManager.GetSet(cost set) != NULL && ...->Contains(class)
            input.in_cost_set =
                ee_sim::app::unit_sets::ee_unit_sets_contains(variant.mCostSet as usize, product as u32);
            if input.in_cost_set {
                input.cost_set_factor = variant.mCostSetFactor;
            }
            input.has_upgrade = stats != 0;
            if stats != 0 {
                // SAFETY: a read of the player's upgrades
                let t = crate::gamecpp::records::world_read();
                // SAFETY: a live upgrade
                input.cost_scale = { ee_sim::world::StatsView::of(&t, stats as u64) }
                    .map_or(0.0, |s| s.upgrade().fields.mCostScale) as _;
            }
            input.jit = player_jit(player) && class_has_rally_point(self.unit_class as i64);
            if input.jit {
                // a deathmatch's (resources 4) or the other games' factor
                let deathmatch = world_options_ref().mResources == 4;
                input.jit_factor = world_float(if deathmatch {
                    W::kWorldJitManufacturingCostFactorDeathmatch
                } else {
                    W::kWorldJitManufacturingCostFactor
                });
            }
        }
        PreparedCost {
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

struct EpochFactors {
    advanced: u32,
    later: f32,
    second: f32,
    first: f32,
}

struct PreparedCost {
    input: EeTechCostInput,
    epoch: Option<EpochFactors>,
    costs: [i32; 7],
    technology: i32,
    player_index: i32,
    current_epoch: i32,
    unit_class: i32,
}

impl PreparedCost {
    fn for_node(node: TechNodeId, unit_class: i32) -> Self {
        store::with(|s| CostSource::read(s, node, unit_class)).prepare()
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

    fn resource(&self, resource: i32, scale: f32) -> i32 {
        self.calculate(resource, scale, |kind, scale, cost| {
            if ee_sim::app::capture::ee_app_capture_active() {
                ee_tech_capture_cost(
                    kind,
                    self.player_index,
                    self.technology,
                    self.current_epoch,
                    resource,
                    self.unit_class,
                    scale,
                    cost,
                );
            }
        })
    }
}

/// The virtual GetCost for a single resource.
pub(super) fn object_cost(node: TechNodeId, resource: i32, unit_class: i32, scale: f32) -> i32 {
    PreparedCost::for_node(node, unit_class).resource(resource, scale)
}

/// The AI always requests food through iron in order. Apply its player's
/// difficulty modifier at the caller, after these base costs.
#[cfg(not(test))]
pub(crate) fn resource_costs(node: TechNodeId, unit_class: i32) -> [i32; 5] {
    let price = PreparedCost::for_node(node, unit_class);
    std::array::from_fn(|i| price.resource(i as i32 + 2, 1.0))
}

/// The player's `mJITManufacturing`.
fn player_jit(player: P) -> bool {
    let roster = crate::gamecpp::records::PlayerRoster::capture();
    if player == 0 || !(0..roster.count).any(|i| roster.at(i64::from(i)) == player) {
        return false;
    }
    let token = crate::gamecpp::records::world_read();
    ee_sim::world::PlayerView::of(&token, player as u64).is_some_and(|p| p.player().fields.mJITManufacturing)
}

/// EETechTreeNode::GetCostString: the "Food: n Gold: n ..." text of the node's (virtual) GetCost for a unit class
/// into `out` (a UWideString; wood shown as carbon on the carbon maps; ee_sim tech node_media.rs; 511 bytes at most).
pub fn ee_gamecpp_tech_cost_string(node: TechNodeId, unit_class: i32, scale: f32, out: *mut c_void) {
    // SAFETY: the world's bool member
    let carbon =
        crate::gamecpp::records::world(crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize).mUsingCarbon;
    let price = PreparedCost::for_node(node, unit_class);
    let mut cost = |r: i32, s: f32| price.resource(r, s);
    let mut text = cost_string(&mut cost, scale, carbon).into_bytes();
    text.truncate(511);
    text.push(0);
    crate::gamecpp::wstr::assign(out as P, &text);
}

/// EETechTree::GetPlayer: the tree's player, by its index when no player pointer is set.
pub fn ee_gamecpp_tech_tree_player(tree: usize) -> *mut c_void {
    tree_player(tree) as *mut c_void
}

/// [`ee_gamecpp_tech_tree_player`].
pub(crate) fn tree_player(tree: P) -> P {
    let (player, index) = ob::with_tree(tree, |tree| (tree.mPlayer.raw() as P, tree.mPlayerIndex));
    if player != 0 {
        player
    } else {
        ob::world_player(i64::from(index))
    }
}

/// Changes the epoch's lists (no host call inside `f`).
fn with_lists<R>(epoch: TechNodeId, f: impl FnOnce(&mut store::EpochLists) -> R) -> R {
    store::with_mut(|s| f(s.lists_mut(epoch).expect("an epoch's lists")))
}

/// A node into its epoch by its id (a node already there under the id is kept: std::map::insert).
pub(crate) fn epoch_insert(epoch: TechNodeId, node: TechNodeId) {
    let id = node_data(node).mID;
    with_lists(epoch, |l| {
        l.nodes.entry(id).or_insert(node);
    });
}

/// The epoch's nodes, in their map's order.
pub(crate) fn epoch_nodes(epoch: TechNodeId) -> Vec<TechNodeId> {
    store::epoch_nodes(epoch)
}

/// EETechTreeEpoch's destructor's body: its nodes deleted (its lists go with the epoch: objects.rs node_delete).
pub(crate) fn ee_gamecpp_tech_epoch_free(epoch: TechNodeId) {
    ee_gamecpp_tech_epoch_delete_nodes(epoch, false);
}

/// EETechTreeEpoch::DeleteNodes (`unload`: Unload, each node unloaded first, then the epoch's data deleted; 0).
pub fn ee_gamecpp_tech_epoch_delete_nodes(epoch: TechNodeId, unload: bool) -> i32 {
    for node in epoch_nodes(epoch) {
        if unload {
            load::ee_gamecpp_tech_node_unload(node);
        }
        ob::node_delete(node);
    }
    with_lists(epoch, |l| l.nodes.clear());
    if unload {
        ob::data_delete(epoch);
    }
    0
}

/// [`ee_gamecpp_tech_node_ids`] of every epoch.
pub fn node_ids(tree: P) -> Vec<i32> {
    ee_gamecpp_tech_node_ids(tree, true, 0)
}

/// EETechTreeEpoch::LoadMedia: the media of every unit class the epoch's buildings make (kept in its loaded list),
/// then the epoch's own.
pub fn ee_gamecpp_tech_epoch_load_media(epoch: TechNodeId, player: *mut c_void) {
    let player = player as P;
    for node in epoch_nodes(epoch) {
        if load::ee_gamecpp_tech_needs_unit_media(node, true) {
            let unit_class = node_data(node).mUnitClass;
            crate::preload::set_unit_class_media(player, unit_class as i64);
            with_lists(epoch, |l| l.loaded.push(unit_class));
        }
    }
    ob::walk(epoch, EeTechNodeOp::Media, 1, false, player);
}

/// EETechTreeEpoch::UnloadMedia: the unit class media it loaded, then its own.
pub fn ee_gamecpp_tech_epoch_unload_media(epoch: TechNodeId, player: *mut c_void) {
    let player = player as P;
    let loaded = with_lists(epoch, |l| l.loaded.clone());
    for unit_class in loaded {
        h(O::PlUnloadClassMedia, player, &[unit_class as i64]);
    }
    with_lists(epoch, |l| l.loaded.clear());
    ob::walk(epoch, EeTechNodeOp::Media, 0, false, player);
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
        let special = special.prepare();
        let default = default.prepare();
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

    #[test]
    fn the_statistic_series_is_the_epochs() {
        assert_eq!(TK_STAT_EPOCHS, 0x13);
    }
}
