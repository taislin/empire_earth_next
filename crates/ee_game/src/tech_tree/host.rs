//! The tech tree's C++ bodies (was EETechTree.cpp's EETechHost and EETechMedia, the tree's file load, its
//! interface refresh; EETechTreeEpoch.cpp's node list walks and media; EETechTreeNode.cpp's
//! cost): the walks themselves are ee_sim tech's (nodes.rs); this is the host they call, now Rust over one-statement
//! cases of EETechTree.cpp's `EECore9OpD6` and EETechTreeNode.cpp's `EECore9OpD7` ([`crate::gamecpp::EeGameCpp`]'s `Tk` ops).
//! The trees', epochs', nodes' and node data's plain members are read in place through their Rust records.
//!
//! Simulation code (RUST_PLAN 2.1): the cost's inputs are the C++'s values; the formula is ee_sim's `ee_tech_node_cost`.

use std::ffi::c_void;

use ee_sim::ids::TechNodeId;
use ee_sim::ids::TechTreeId;
use ee_sim::tech::node_media::Media;
use ee_sim::tech::nodes::TechGame;
use ee_sim::tech::pricing::PreparedCost;

use super::load;
use super::objects as ob;
use crate::gamecpp::{h, O, P};
use ee_sim::tech::node_media::cost_string;
use ee_sim::tech::store;

/// `kErrorOK`.
const TK_OK: i64 = 0;
/// The statistics series OnResearched resets (EEPlayer::mSavedGroups' 0x13).
const TK_STAT_EPOCHS: i32 = 0x13;

fn media(areas: &ee_sim::tech::area_records::AreaRecords, player: P, what: Media, id: i32, load: bool) {
    let id = id as i64;
    let op = match what {
        Media::Button => {
            ee_sim::world::unit_class_fields::ButtonHandle::from_index(id as i32).load_media(load);
            return;
        }
        Media::AreaEffect => {
            // gAEManager's template media (the original's unload called LoadTemplateMedia again)
            #[cfg(not(test))]
            areas.template_media(id as u32, load);
            #[cfg(test)]
            let _ = areas;
            return;
        }
        Media::Item => {
            // EEMedia::Get(id)->LoadMedia() / UnloadMedia()
            let item = crate::preload_media::media_get(id as u32 as u64);
            crate::preload_media::media_load(item, load);
            return;
        }
        Media::Sound => {
            crate::gamecpp::sound_object_load(id as i32, load);
            return;
        }
        Media::Class => {
            if load {
                crate::preload::set_unit_class_media(player, id);
                return;
            }
            O::PlUnloadClassMedia
        }
        Media::ClassButtons => {
            if load {
                O::PlLoadButtons
            } else {
                O::PlUnloadClassButtons
            }
        }
        Media::Epoch => {
            // the player's EpochMediaLoaded / EpochMediaUnloaded (a computer player's only)
            // SAFETY: a live player
            ee_sim::units::player_kind::ee_units_player_epoch_media(player as *mut c_void, id as i32, load);
            return;
        }
        Media::Sleep => {
            ee_base::plat_core::time::PlatSleep(1);
            return;
        }
    };
    h(op, player, &[id]);
}

/// EETechTree::UpdateInterface: for the local player's tree, the new epoch's name shown and the main game form's
/// group panel refreshed.
pub fn ee_gamecpp_tech_update_interface(tree: *mut c_void, epoch_changed: bool) {
    let tree = tree as P;
    let current = crate::gamecpp::records::PublishedWorld::capture().current();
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
    let id = ob::live_tree(tree);
    ob::write_tech(|w| {
        let s = w.tech_mut();
        let epoch = epoch.unwrap_or_else(|| s.tree_fields(id).mCurrentEpoch as i64);
        let title = s.epoch_title_id(epoch as i32);
        s.tree_fields_mut(id).mEpochNameID = title;
    });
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

#[derive(Debug)]
pub struct Game;
impl Game {
    pub(crate) fn tree(&self, tree: P) -> ee_sim::tech::nodes::TreeWalk<'_> {
        ee_sim::tech::nodes::TreeWalk::in_owner(self, ob::owner_cell(), ob::live_tree(tree))
    }
}

impl TechGame for Game {
    #[cfg(test)]
    fn trigger(&self, _: TechTreeId, _: i32, _: i32, _: Option<ee_sim::ids::UnitId>) {
        panic!("live scenario services are unavailable in game unit tests")
    }
    #[cfg(not(test))]
    fn trigger(&self, tree: TechTreeId, event: i32, id: i32, unit: Option<ee_sim::ids::UnitId>) {
        crate::sim_world::WorldScope::with_current(|scope| {
            ee_sim::scenario::event::ee_scenario_ev_trigger::<crate::gamecpp::scenario_host::Game>(
                scope.owner.expect("live event world"),
                scope.view(),
                tree,
                event,
                id,
                unit,
            );
        });
    }
    fn update_interface(&self, tree: TechTreeId, changed: bool) {
        ee_gamecpp_tech_update_interface(tree.to_raw() as *mut c_void, changed)
    }
    fn on_researched(&self, tree: TechTreeId, id: i32) {
        let player = tree_player(tree.to_raw() as P);
        if player != 0 {
            ee_sim::units::player_kind::ee_units_player_epoch_reached(player as *mut c_void, id);
            ee_sim::units::player_stats::series(player as u64, TK_STAT_EPOCHS).raise(1);
        }
    }
    fn count_research(&self, tree: TechTreeId) {
        let player = tree_player(tree.to_raw() as P);
        ee_sim::units::player_stats::series(player as u64, 0x16).raise(1);
    }
    fn count_epoch(&self, tree: TechTreeId) {
        let player = load::player_pointer(tree.to_raw() as P);
        ee_sim::units::player_stats::series(player as u64, 0xc).raise(1);
    }
    fn set_epoch_stat(&self, tree: TechTreeId, epoch: i32) {
        let player = load::player_pointer(tree.to_raw() as P);
        ee_sim::units::player_stats::series(player as u64, 0xc).set(epoch);
    }
    fn unload_unit_media(&self, tree: TechTreeId, class: i32) {
        h(O::PlUnloadClassMedia, tree_player(tree.to_raw() as P), &[class.into()]);
    }
    fn is_local(&self, tree: TechTreeId) -> bool {
        let roster = crate::gamecpp::records::PublishedWorld::capture();
        roster.at(load::player_index(tree.to_raw() as P) as i64) == roster.current()
    }
    fn show_epoch_name(&self, tree: TechTreeId, id: i32) {
        show_epoch_name(tree.to_raw() as P, Some(id.into()));
    }
    fn verify_failed(&self, line: i32) {
        verify_failed(line.into());
    }
    fn media(&self, areas: &ee_sim::tech::area_records::AreaRecords, player: P, kind: Media, id: i32, load: bool) {
        media(areas, player, kind, id, load)
    }
}

/// EETechTree::Load (the tech tree file): every epoch block (the original: exactly 15), the epoch count, and the
/// epoch range reset to all epochs.
pub(crate) fn load_database(cell: &crate::sim_world::WorldCell, file: P) -> i32 {
    let tree = cell.update(std::panic::Location::caller(), |w| w.tech_mut().global_tree());
    let mut result = TK_OK;
    crate::gamecpp::gameops_direct::file_open_read(file, &[], &[]);
    let mut length: u32 = 0;
    crate::gamecpp::db_text::file_length(file, &mut length);
    let mut position: i32 = 0;
    let mut count = 0;
    cell.update(std::panic::Location::caller(), |w| w.tech_mut().begin_database());
    while result == TK_OK
        && ee_base::fs::CppFile(file as *mut _).position(&mut position) as i64 == TK_OK
        && (position as u32) < length
    {
        result = load::load_epoch(cell, tree, count, crate::gamecpp::persistent::Pf(file));
        count += 1;
    }
    cell.update(std::panic::Location::caller(), |w| w.tech_mut().finish_database(tree, count as i32));
    crate::gamecpp::gameops_direct::file_close(file, &[], &[]);
    result as i32
}

/// EETechTree::GetNodeIDs (`all`) and GetEpochNodeIDs: the node ids of every epoch, or of one (out of range: none).
pub fn ee_gamecpp_tech_node_ids(tree: P, all: bool, epoch: i32) -> Vec<i32> {
    let tree = ob::live_tree(tree);
    ob::read_tech(|w| w.tech().node_keys(tree, (!all).then_some(epoch)).collect())
}

/// EETechTreeNode::GetCostString: the "Food: n Gold: n ..." text of the node's (virtual) GetCost for a unit class
/// into `out` (a UWideString; wood shown as carbon on the carbon maps; ee_sim tech node_media.rs; 511 bytes at most).
pub fn ee_gamecpp_tech_cost_string(node: TechNodeId, unit_class: i32, scale: f32, out: *mut c_void) {
    let (carbon, price) = ob::read_tech(|world| {
        let carbon = ee_sim::world::WorldView::from_world(world).is_some_and(|v| v.using_carbon());
        (carbon, PreparedCost::in_world(world, node, unit_class))
    });
    let mut cost = |r: i32, s: f32| price.resource(r, s);
    let mut text = cost_string(&mut cost, scale, carbon).into_bytes();
    text.truncate(511);
    text.push(0);
    crate::gamecpp::wstr::assign(out as P, &text);
}

pub(crate) fn tree_player(tree: P) -> P {
    ob::read_tech(|w| ee_sim::tech::tree_objects::tree_owner_in(w, ob::live_tree(tree)) as P)
}

/// Changes the epoch's lists (no host call inside `f`).
fn with_lists<R>(epoch: TechNodeId, f: impl FnOnce(&mut store::EpochLists) -> R) -> R {
    ob::write_tech(|w| f(w.tech_mut().lists_mut(epoch).expect("an epoch's lists")))
}

/// The epoch's nodes, in their map's order.
pub(crate) fn epoch_nodes(epoch: TechNodeId) -> Vec<TechNodeId> {
    ob::read_tech(|w| w.tech().epoch_nodes(epoch))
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
        if let Some(unit_class) = ob::read_tech(|world| ee_sim::tech::tree_objects::needed_unit_media(world, node)) {
            crate::preload::set_unit_class_media(player, unit_class as i64);
            with_lists(epoch, |l| l.loaded.push(unit_class));
        }
    }
    Game.tree(ob::tree_of(epoch)).node_media(epoch, player, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statistic_series_is_the_epochs() {
        assert_eq!(TK_STAT_EPOCHS, 0x13);
    }
}
