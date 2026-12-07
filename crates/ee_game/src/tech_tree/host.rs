//! The tech tree's C++ bodies (was EETechTree.cpp's EETechHost and EETechMedia, the tree's file load, its
//! interface refresh and the cost sum's callbacks; EETechTreeEpoch.cpp's node list walks and media; EETechTreeNode.cpp's
//! cost): the walks themselves are ee_sim tech's (nodes.rs); this is the host they call, now Rust over one-statement
//! cases of EETechTree.cpp's `EECore9OpD6` and EETechTreeNode.cpp's `EECore9OpD7` ([`crate::gamecpp::EeGameCpp`]'s `Tk` ops).
//! The trees', epochs', nodes' and node data's plain members are read in place through their Rust records.
//!
//! Simulation code (RUST_PLAN 2.1): the cost's inputs are the C++'s values; the formula is ee_sim's `ee_tech_node_cost`.

use std::ffi::c_void;

use ee_sim::tech::ffi::ee_tech_sum_costs;
use ee_sim::tech::node_media::{EE_TECH_HOST_MEDIA, EE_TECH_HOST_MEDIA_EFFECT};
use ee_sim::tech::nodes::{
    EeTechHostIo, EeTechNodeDataFields, EeTechNodeFields, EE_TECH_HOST_ASSERT, EE_TECH_HOST_CLASS_TYPE,
    EE_TECH_HOST_EFFECT, EE_TECH_HOST_EFFECT_COUNT, EE_TECH_HOST_EPOCH, EE_TECH_HOST_EPOCHS, EE_TECH_HOST_EPOCH_NODES,
    EE_TECH_HOST_EVENTS_ENABLED, EE_TECH_HOST_IS_LOCAL, EE_TECH_HOST_NEEDS_UNIT_MEDIA, EE_TECH_HOST_NODE,
    EE_TECH_HOST_ON_RESEARCHED, EE_TECH_HOST_SHOW_EPOCH_NAME, EE_TECH_HOST_STATISTIC, EE_TECH_HOST_TRIGGER,
    EE_TECH_HOST_UNLOAD_UNIT_MEDIA, EE_TECH_HOST_UPDATE_INTERFACE,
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
use ee_sim::tech::tree_objects::EeTechEpochLists;

/// `kErrorOK`.
const TK_OK: i64 = 0;
/// The statistics series OnResearched resets (EEPlayer::mSavedGroups' 0x13).
const TK_STAT_EPOCHS: i64 = 0x13;

fn node_fields(node: P) -> EeTechNodeFields {
    *ob::nf(node)
}

fn node_data(node: P) -> EeTechNodeDataFields {
    *ob::nd(node)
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
            if load {
                O::SoundObjectLoad
            } else {
                O::SoundObjectUnload
            }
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
    let current = ob::current_player();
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
    let epoch = epoch.unwrap_or_else(|| ob::tf(tree).mCurrentEpoch as i64);
    let title = ee_sim::tech::tech_ids::ee_tech_epoch_title_id(epoch as i32) as i32;
    ob::tf(tree).mEpochNameID = title;
    // gUserInterface->PostShowEpochName()
    crate::screens::ui_objects::ui_post(0x404, std::ptr::null_mut(), std::ptr::null_mut());
    refresh_group();
}

/// `if (gUIManager->GetMainGameForm()) ...->mRefreshGroup = true`.
fn refresh_group() {
    if let Some(r) = crate::screens::main_form_fields::record(crate::screens::ui_objects::main_game_form()) {
        // SAFETY: the main game form's live record
        unsafe { (*r).mRefreshGroup = true };
    }
}

/// `EEEvent::Get(id)` (NULL: none).
fn event(id: i32) -> *const ee_sim::scenario::event::EeScenarioEvent {
    ee_sim::scenario::event::ee_scenario_ev_event(id) as *const ee_sim::scenario::event::EeScenarioEvent
}

/// `ESVERIFY_AT(false, line)` (EEPlayer.cpp's TkAssert).
fn verify_failed(line: i64) {
    ee_base::error::verify("C:\\EEX\\Empire Earth\\Player\\EEPlayer.cpp", line as u32, "false");
}

/// `EEGameVariant::GetGameVariant(gWorld.mGameOptions.mVariant)`'s record.
pub(crate) fn world_variant() -> *const EeDataGameVariantFields {
    let world = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    // SAFETY: the world's options record
    let variant = unsafe { (*crate::gamecpp::records::world_options_at(world)).mVariant };
    ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::GameVariants, variant as usize)
        as *const EeDataGameVariantFields
}

/// `gUnitClassTable[class]->HasRallyPoint()` (false without the class).
fn class_has_rally_point(class: i64) -> bool {
    use ee_sim::unit_ids::{EEUnitCategory, EEUnitTypeID};
    let c = ob::class_at(class);
    if c == 0 {
        return false;
    }
    // SAFETY: a read of the class table
    let t = crate::gamecpp::records::world_read();
    // SAFETY: a live class
    let Some(v) = (unsafe { ee_sim::world::ClassView::of(&t, c as u64) }) else { return false };
    let f = &v.unit_class().fields;
    let land = crate::gamecpp::gameops_direct::uc_is_land_building(c, &[], &[]) != 0;
    let can_set: bool = f.mCanSetRallyPoint;
    let category: u32 = f.mCategory;
    let air: i32 = f.mAirTrafficType;
    (land && can_set)
        || ((category == EEUnitCategory::kUnitCategoryNavalBuilding as u32
            || category == EEUnitCategory::kUnitCategorySpaceBuilding as u32)
            && air != 0)
        || v.unit_type() as i32 == EEUnitTypeID::kUnitTypeCpMissileBase as i32
}

/// The walks' host (ee_sim tech nodes.rs EE_TECH_HOST_*; was EETechTree.cpp's EETechHost): the tree's containers, the
/// entry points the simulation capture wraps, the world, the events, the interface and the media.
///
/// # Safety
/// `io` is the walk's live record; `tree` an EETechTree.
pub unsafe extern "C" fn ee_gamecpp_tech_host(tree: *mut c_void, op: i32, io: *mut EeTechHostIo) -> i32 {
    let tree = tree as P;
    // SAFETY: the caller's record
    let io = unsafe { &mut *io };
    let node = io.node.obj as P;
    let unit = io.unit as P;
    let (nodes, count) = (io.nodes, io.count);
    let v = &mut io.v;
    match op {
        EE_TECH_HOST_EPOCHS => v[0] = ob::epoch_count(tree) as i32,
        EE_TECH_HOST_EPOCH => io.node = ob::node_ref(ob::epoch_at(tree, v[0] as i64)),
        EE_TECH_HOST_EPOCH_NODES => {
            // the epoch's nodes in its map's order into the walk's buffer (at most its count); their count
            let all = epoch_nodes(node);
            for (k, &at) in all.iter().take(count as usize).enumerate() {
                // SAFETY: the walk's buffer of `count` refs
                unsafe { *nodes.add(k) = ob::node_ref(at) };
            }
            return all.len() as i32;
        }
        EE_TECH_HOST_PLAYER_INDEX => v[0] = load::player_index(tree) as i64 as i32,
        EE_TECH_HOST_UNIT_ID => {
            // the complex unit's mUnitID
            let t = crate::gamecpp::records::world_read();
            // SAFETY: the host's live unit
            let id = unsafe { ee_sim::world::UnitView::of(&t, unit as u64) }.map(|u| u.id());
            v[0] = if unit != 0 { id.unwrap_or(0) as i32 } else { -1 };
        }
        EE_TECH_HOST_NODE => {
            let found = ob::get(tree, v[0] as i32);
            if found == 0 {
                return 0;
            }
            io.node = ob::node_ref(found);
            return 1;
        }
        EE_TECH_HOST_NEEDS_UNIT_MEDIA => {
            return load::ee_gamecpp_tech_needs_unit_media(node as *mut c_void, true) as i32
        }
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
            return (ob::world_player(load::player_index(tree) as i64) == ob::current_player()) as i32
        }
        EE_TECH_HOST_SHOW_EPOCH_NAME => show_epoch_name(tree, Some(v[0] as i64)),
        EE_TECH_HOST_ASSERT => {
            verify_failed(v[0] as i64);
        }
        EE_TECH_HOST_EFFECT_COUNT => {
            let event = event(node_data(node).mResearchedEvent);
            // SAFETY: the event's live record
            return if !event.is_null() { (unsafe { (*event).mNumEffects }) as i32 } else { 0 };
        }
        EE_TECH_HOST_EFFECT => {
            let e = effect(node, v[0]);
            (v[0], v[1], v[2]) = (e.mKind, e.mUnitClass, e.mTechnology);
        }
        EE_TECH_HOST_MEDIA_EFFECT => {
            let e = effect(node, v[0]);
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
            let class = if v[0] >= 0 && (v[0] as i64) < ob::class_count() { ob::class_at(v[0] as i64) } else { 0 };
            if class == 0 {
                return 0;
            }
            v[0] = ob::class_type(class) as i32;
            return 1;
        }
        _ => {}
    }
    0
}

/// Effect `i` of the node's researched event (a record of gEventEffects, copied out).
fn effect(node: P, i: i32) -> ee_sim::scenario::event::EeScenarioEvEffect {
    let event = event(node_data(node).mResearchedEvent);
    // SAFETY: the event's live record (`GetEffect(i)`: 100000 past its effects)
    let id = unsafe {
        if (i as u32) < (*event).mNumEffects {
            *(*event).mEffects.add(i as usize)
        } else {
            100000
        }
    };
    let at = ee_sim::scenario::event::ee_scenario_ev_effect_at(id as u32) as usize;
    // SAFETY: the event's effect record (gEventEffects' element)
    unsafe { *(at as *const ee_sim::scenario::event::EeScenarioEvEffect) }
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
        result = load::ee_gamecpp_tech_epoch_load(
            ob::epoch_at(tree, count) as *mut c_void,
            file as *mut c_void,
            tree as *mut c_void,
        ) as i64;
        count += 1;
    }
    ee_tech_set_epoch_count(count as i32);
    {
        let t = ob::tf(tree);
        t.mStartEpoch = 0;
        t.mIsLoaded = false;
        t.mEndEpoch = (count - 1) as i32;
    }
    crate::gamecpp::gameops_direct::file_close(file, &[], &[]);
    result as i32
}

/// EETechTree::UnloadAll: every epoch unloaded.
pub fn ee_gamecpp_tech_unload_all(tree: *mut c_void) {
    let tree = tree as P;
    for i in 0..ob::epoch_count(tree) {
        ee_gamecpp_tech_epoch_delete_nodes(ob::epoch_at(tree, i) as *mut c_void, true);
    }
}

/// EETechTree::GetNodeIDs (`all`) and GetEpochNodeIDs: the node ids of every epoch, or of one (out of range: none),
/// the first `capacity` of them written to `out` (NULL with 0: only counted); returns their count.
///
/// # Safety
/// `out` holds `capacity` ids (or is NULL with 0).
pub unsafe fn ee_gamecpp_tech_node_ids(
    tree: *mut c_void,
    all: bool,
    epoch: i32,
    out: *mut i32,
    capacity: usize,
) -> usize {
    let tree = tree as P;
    let mut ids = Vec::new();
    for i in 0..ob::epoch_count(tree) {
        if all || i == epoch as i64 {
            ids.extend(lists(ob::epoch_at(tree, i)).nodes.keys().copied());
        }
    }
    for (k, id) in ids.iter().take(capacity).enumerate() {
        // SAFETY: the caller's room for `capacity` ids
        unsafe { *out.add(k) = *id };
    }
    ids.len()
}

struct TreeSumView(P);

impl SumCostsView for TreeSumView {
    fn node(&mut self, id: i32) -> Option<SumCostsNode> {
        let node = ob::get(self.0, id);
        if node == 0 {
            return None;
        }
        let d = node_data(node);
        let n = node_fields(node);
        let unit_class = ob::unit_class(node, 0);
        let available = ob::is_available(node);
        Some(SumCostsNode {
            id: d.mID,
            unit_class,
            prerequisites: [d.mPrerequisite1, d.mPrerequisite2, d.mPrerequisite3, d.mPrerequisite4],
            available,
            researched: n.mIsResearched,
        })
    }
    fn cost(&mut self, id: i32, resource: i32, unit_class: i32) -> i32 {
        let node = ob::get(self.0, id);
        ob::ee_gamecpp_tech_obj_cost(node as *mut c_void, resource, unit_class, 1.0)
    }
    fn class_technology(&mut self, unit_class: i32) -> i32 {
        ob::class_technology(unit_class as i64) as i32
    }
}

/// EETechTree::SumCostsUncaptured: the resource costs of a tech and every unresearched prerequisite and upgrade path
/// to it (ee_sim's sum over the tree's nodes).
pub fn ee_gamecpp_tech_sum_costs(tree: *mut c_void, id: i32, unit_class: i32, costs: &mut [i32; 7]) {
    ee_tech_sum_costs(&mut TreeSumView(tree as P), id, unit_class, costs);
}

/// EETechTreeNode::GetCostUncaptured: the node's cost in a resource for a unit class (the class's own costs when it
/// has some), scaled; a unit's by the wonder's epochs, the variant's cost set, the player's upgrade and the
/// just-in-time manufacturing (ee_sim's `ee_tech_node_cost`).
pub fn ee_gamecpp_tech_node_cost(node: *mut c_void, resource: i32, unit_class: i32, scale: f32) -> i32 {
    let node = node as P;
    let tree = ob::tree_of(node);
    let player = tree_player(tree);
    let d = node_data(node);
    let mut input = EeTechCostInput {
        // the class's own costs (Load made them) when it has some
        cost: d.class_costs(unit_class as i32).map_or(d.mCosts[resource as usize], |c| c[resource as usize]) as i32,
        scale,
        makes_unit: d.mMakesUnit,
        ..EeTechCostInput::default()
    };
    if d.mMakesUnit {
        let stats = ee_sim::units::player_upgrades::upgrade(player as u64, d.mUnitClass as i64) as P;
        let epoch = node_fields(node).mEpoch;
        input.wonder_epoch_scaled = d.mKind == 4 && epoch != 0;
        if input.wonder_epoch_scaled {
            input.epochs_since = ob::tf(tree).mCurrentEpoch - epoch;
            // gWorldTable.GetFloatValue(kWorldUnitEpochCostFactor)
            input.epoch_cost_factor = world_float(W::kWorldUnitEpochCostFactor);
        }
        // SAFETY: the game variant's record (EEGameVariant's base)
        let variant = unsafe { &*world_variant() };
        // gUnitSetManager.GetSet(cost set) != NULL && ...->Contains(class)
        let set = ee_sim::app::unit_sets::ee_unit_sets_get(variant.mCostSet as usize);
        // SAFETY: a live set
        input.in_cost_set =
            !set.is_null() && ee_sim::app::unit_sets::ee_unit_set_contains(unsafe { &*set }, d.mUnitClass as u32);
        if input.in_cost_set {
            input.cost_set_factor = variant.mCostSetFactor;
        }
        input.has_upgrade = stats != 0;
        if stats != 0 {
            // SAFETY: a read of the player's upgrades
            let t = crate::gamecpp::records::world_read();
            // SAFETY: a live upgrade
            input.cost_scale = unsafe { ee_sim::world::StatsView::of(&t, stats as u64) }
                .map_or(0.0, |s| s.upgrade().fields.mCostScale) as _;
        }
        input.jit = player_jit(player) && class_has_rally_point(unit_class as i64);
        if input.jit {
            // a deathmatch's (resources 4) or the other games' factor
            // SAFETY: the world's game options record
            let deathmatch = unsafe { (*crate::gamecpp::records::world_options()).mResources } == 4;
            input.jit_factor = world_float(if deathmatch {
                W::kWorldJitManufacturingCostFactorDeathmatch
            } else {
                W::kWorldJitManufacturingCostFactor
            });
        }
    }
    node_cost(&input)
}

/// The player's `mJITManufacturing`.
fn player_jit(player: P) -> bool {
    // SAFETY: a live player's record
    unsafe { (*crate::gamecpp::records::pl_fields(player)).mJITManufacturing }
}

/// TCST (TEST ONLY: ee_sim tech capture_rec.rs): a node's (`kind` 0) or an epoch's (1) GetCost, recorded while the
/// capture is active (was EETechCapture.cpp's EETechCaptureCost hook).
fn capture_cost(node: P, kind: i32, resource: i32, unit_class: i32, scale: f32, cost: i32) {
    if !ee_sim::app::capture::ee_app_capture_active() {
        return;
    }
    let tree = ob::tree_of(node);
    let (player, epoch) = if tree != 0 { (load::player_index(tree), ob::tf(tree).mCurrentEpoch) } else { (-1, -1) };
    ee_tech_capture_cost(kind, player, node_data(node).mID, epoch, resource, unit_class, scale, cost);
}

/// EETechTreeNode::GetCost: [`ee_gamecpp_tech_node_cost`], recorded (TCST kind 0).
pub fn ee_gamecpp_tech_node_get_cost(node: *mut c_void, resource: i32, unit_class: i32, scale: f32) -> i32 {
    let cost = ee_gamecpp_tech_node_cost(node, resource, unit_class, scale);
    capture_cost(node as P, 0, resource, unit_class, scale, cost);
    cost
}

/// EETechTreeEpoch::GetCost: the node's cost (recorded) at the scale of the epochs advanced in this game (the game
/// variant's first, second or later epoch cost factor: ee_sim's `ee_tech_epoch_cost_scale`), recorded (TCST kind 1).
pub fn ee_gamecpp_tech_epoch_get_cost(epoch: *mut c_void, resource: i32, unit_class: i32, scale: f32) -> i32 {
    // SAFETY: the game variant's record (EEGameVariant's base), copied out
    let v = unsafe { *world_variant() };
    let t = ob::tf(ob::tree_of(epoch as P));
    let epochs = t.mCurrentEpoch.wrapping_sub(t.mStartEpoch) as u32;
    let s = ee_tech_epoch_cost_scale(
        epochs,
        v.mEpochCostFactor,
        v.mEpochCostFactor,
        v.mSecondEpochCostFactor,
        v.mFirstEpochCostFactor,
        scale,
    );
    let cost = ee_gamecpp_tech_node_get_cost(epoch, resource, unit_class, s);
    capture_cost(epoch as P, 1, resource, unit_class, scale, cost);
    cost
}

/// EETechTreeNode::GetCostString: the "Food: n Gold: n ..." text of the node's (virtual) GetCost for a unit class
/// into `out` (a UWideString; wood shown as carbon on the carbon maps; ee_sim tech node_media.rs; 511 bytes at most).
pub fn ee_gamecpp_tech_cost_string(node: *mut c_void, unit_class: i32, scale: f32, out: *mut c_void) {
    let node = node as P;
    // SAFETY: the world's bool member
    let carbon =
        crate::gamecpp::records::world(crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize).mUsingCarbon;
    let mut cost = |r: i32, s: f32| ob::ee_gamecpp_tech_obj_cost(node as *mut c_void, r as i32, unit_class, s) as i32;
    let mut text = cost_string(&mut cost, scale, carbon).into_bytes();
    text.truncate(511);
    text.push(0);
    crate::gamecpp::wstr::assign(out as P, &text);
}

/// EETechTree::GetPlayer: the tree's player, by its index when no player pointer is set.
pub fn ee_gamecpp_tech_tree_player(tree: *mut c_void) -> *mut c_void {
    tree_player(tree as P) as *mut c_void
}

/// [`ee_gamecpp_tech_tree_player`].
pub(crate) fn tree_player(tree: P) -> P {
    let player = load::player_pointer(tree);
    if player != 0 {
        player
    } else {
        ob::world_player(load::player_index(tree) as i64)
    }
}

/// EETechTreeNode::GetHotKey: the node's hot key (its data's mHotKey), or NULL.
pub fn ee_gamecpp_tech_node_hot_key(node: *mut c_void) -> *mut c_void {
    crate::gamecpp::db_media::ee_gamecpp_db_hot_key(node_data(node as P).mHotKey)
}

/// The epoch's lists (no C++ call is made while a borrow of them lives).
fn lists<'a>(epoch: P) -> &'a mut EeTechEpochLists {
    // SAFETY: a live epoch's lists (ee_sim tech tree_objects.rs made them)
    unsafe { ee_sim::tech::tree_objects::lists(epoch) }
}

/// A node into its epoch by its id (a node already there under the id is kept: std::map::insert).
pub(crate) fn epoch_insert(epoch: P, node: P) {
    let id = node_data(node).mID;
    lists(epoch).nodes.entry(id).or_insert(node);
}

/// The epoch's nodes, in their map's order.
pub(crate) fn epoch_nodes(epoch: P) -> Vec<P> {
    lists(epoch).nodes.values().copied().collect()
}

/// EETechTreeEpoch's destructor's body: its nodes deleted (its lists go with the epoch: objects.rs node_delete).
pub(crate) fn ee_gamecpp_tech_epoch_free(epoch: *mut c_void) {
    ee_gamecpp_tech_epoch_delete_nodes(epoch, false);
}

/// EETechTreeEpoch::DeleteNodes (`unload`: Unload, each node unloaded first, then the epoch's data deleted; 0).
pub fn ee_gamecpp_tech_epoch_delete_nodes(epoch: *mut c_void, unload: bool) -> i32 {
    let epoch = epoch as P;
    for node in epoch_nodes(epoch) {
        if unload {
            load::ee_gamecpp_tech_node_unload(node as *mut c_void);
        }
        ob::node_delete(node);
    }
    lists(epoch).nodes.clear();
    if unload {
        ob::data_delete(epoch);
    }
    0
}

/// [`ee_gamecpp_tech_node_ids`] of every epoch, into a Rust vector.
pub fn node_ids(tree: P) -> Vec<i32> {
    let mut ids = Vec::new();
    for i in 0..ob::epoch_count(tree) {
        ids.extend(lists(ob::epoch_at(tree, i)).nodes.keys().copied());
    }
    ids
}

/// EETechTreeEpoch::LoadMedia: the media of every unit class the epoch's buildings make (kept in its loaded list),
/// then the epoch's own.
pub fn ee_gamecpp_tech_epoch_load_media(epoch: *mut c_void, player: *mut c_void) {
    let (epoch, player) = (epoch as P, player as P);
    for node in epoch_nodes(epoch) {
        if load::ee_gamecpp_tech_needs_unit_media(node as *mut c_void, true) {
            let unit_class = node_data(node).mUnitClass;
            crate::preload::set_unit_class_media(player, unit_class as i64);
            lists(epoch).loaded.push(unit_class);
        }
    }
    ob::walk(epoch, EeTechNodeOp::Media, 1, false, player);
}

/// EETechTreeEpoch::UnloadMedia: the unit class media it loaded, then its own.
pub fn ee_gamecpp_tech_epoch_unload_media(epoch: *mut c_void, player: *mut c_void) {
    let (epoch, player) = (epoch as P, player as P);
    let loaded = lists(epoch).loaded.clone();
    for unit_class in loaded {
        h(O::PlUnloadClassMedia, player, &[unit_class as i64]);
    }
    lists(epoch).loaded.clear();
    ob::walk(epoch, EeTechNodeOp::Media, 0, false, player);
}

#[cfg(test)]
mod tests {
    use super::*;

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
