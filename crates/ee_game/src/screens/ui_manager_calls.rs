//! Game manager host operations and the scenario editor lifecycle.

pub(crate) mod database;

use crate::screens::game_cpp::{Cpp, EeScreensShimOut, EeScreensShimText};
use crate::screens::ui_ids::EEFormID;
use crate::screens::ui_manager::*;

/// Only gameplay loads its world input layout from the forms file.
pub(crate) const EE_SCREENS_UMC_FORM_MAIN_GAME: u32 = EEFormID::kFormMainGame as u32;
/// The game's control types (`kDbControl*`, `CreateUserDefinedControl`'s cases).
#[cfg(test)]
pub const EE_SCREENS_UMC_STATUS_BUTTON: u32 = 0x3e8;
#[cfg(test)]
pub const EE_SCREENS_UMC_MINI_MAP: u32 = 0x3e9;
#[cfg(test)]
pub const EE_SCREENS_UMC_ERROR_LOG: u32 = 0x3eb;
#[cfg(test)]
pub const EE_SCREENS_UMC_ATTRIBUTE: u32 = 0x3ed;
#[cfg(test)]
pub const EE_SCREENS_UMC_MAIN_GAME_STATUS_BAR: u32 = 0x3ee;
#[cfg(test)]
pub const EE_SCREENS_UMC_SELECT_UNITS: u32 = 0x3ef;
#[cfg(test)]
pub const EE_SCREENS_UMC_COMMAND_UNITS: u32 = 0x3f0;
#[cfg(test)]
pub const EE_SCREENS_UMC_PORTRAIT: u32 = 0x3f1;
#[cfg(test)]
pub const EE_SCREENS_UMC_CHAT_LINE: u32 = 0x3f2;
#[cfg(test)]
pub const EE_SCREENS_UMC_WON_STAT_BOX: u32 = 0x3f5;
#[cfg(test)]
pub const EE_SCREENS_UMC_UNIT_ICON_BAR: u32 = 0x3f6;
#[cfg(test)]
pub const EE_SCREENS_UMC_SAVED_GROUP: u32 = 0x3f7;
#[cfg(test)]
pub const EE_SCREENS_UMC_PGS_LINE_GRAPH: u32 = 0x3f8;
#[cfg(test)]
pub const EE_SCREENS_UMC_PING: u32 = 0x3f9;
#[cfg(test)]
pub const EE_SCREENS_UMC_WON_ROOMS_BOX: u32 = 0x3fa;
#[cfg(test)]
pub const EE_SCREENS_UMC_WON_GAMES_BOX: u32 = 0x3fb;

/// One synchronous manager operation owns both localized editor player names.
pub(crate) struct ManagerCall {
    manager: usize,
    names: [Vec<u8>; 2],
}

impl ManagerCall {
    pub(crate) fn new(manager: usize) -> Self {
        Self { manager, names: Default::default() }
    }

    pub(crate) fn dispatch(&mut self, c: &mut impl Cpp, op: u32, a: i64) -> Option<i64> {
        match op {
            EE_SCREENS_UM_OP_LOAD_DATABASE => c.um_load_database(self.manager),
            EE_SCREENS_UM_OP_LOBBY_LOCK => {
                if a != 0 {
                    c.lobby_options_write_lock()
                } else {
                    c.lobby_options_write_unlock()
                }
            }
            EE_SCREENS_UM_OP_EDITOR_ON => {
                c.um_set_in_editor(self.manager);
                c.um_clear_multiplayer();
            }
            EE_SCREENS_UM_OP_NEW_SERVER => {
                if c.comms_present() {
                    c.comms_delete();
                }
                c.um_new_server();
                c.server_start_threads();
                c.server_clear_load_responses();
            }
            EE_SCREENS_UM_OP_LOBBY_DEFAULTS => {
                c.lobby_set_map_size(1);
                c.lobby_set_load_type(3);
                c.lobby_set_epoch_prehistoric();
                c.lobby_set_variant(0);
            }
            EE_SCREENS_UM_OP_NAME => {
                let index = usize::from(a != 0);
                let id = [20552, 30241][index];
                let name = &mut self.names[index];
                name.clear();
                c.um_player_name(id, EeScreensShimOut::of(name));
            }
            EE_SCREENS_UM_OP_SERVER_LOAD => {
                c.server_stop_ping();
                c.server_set_load_state(true);
                c.comms_start_loading();
            }
            _ => return None,
        }
        Some(0)
    }

    pub(crate) fn install_player(&self, c: &mut impl Cpp, p: EditorPlayer) {
        c.lobby_player_reset(p.slot);
        c.lobby_player_set_type(p.slot, p.kind);
        c.lobby_player_set_name(p.slot, EeScreensShimText::of(&self.names[p.name]));
        c.lobby_player_set_slot(p.slot, p.slot);
        c.lobby_player_set_color(p.slot, p.color);
        c.lobby_player_set_citizens(p.slot, p.starting_citizens);
        c.lobby_player_set_local(p.slot, p.is_local);
        c.lobby_player_set_ready(p.slot, p.is_ready);
    }
}

/// `EEUIManager::CreateScenarioEditor`: the editor form on first use.
pub(crate) fn create_editor(c: &mut impl Cpp, m: usize) {
    if c.um_editor_form(m) == 0 {
        c.um_new_editor(m);
    }
}

/// `EEUIManager::DeleteScenarioEditor`.
pub(crate) fn delete_editor(c: &mut impl Cpp, m: usize) {
    c.um_delete_editor(m);
    c.um_clear_editor(m);
}

#[cfg(not(test))]
pub(crate) mod ffi {
    use crate::screens::game_cpp::Ffi;

    /// `EEUIManager::CreateScenarioEditor` (`manager` the `EEUIManager*`).
    pub fn ee_screens_um_create_editor(manager: usize) {
        super::create_editor(&mut Ffi, manager)
    }
    /// `EEUIManager::DeleteScenarioEditor`.
    pub fn ee_screens_um_delete_editor(manager: usize) {
        super::delete_editor(&mut Ffi, manager)
    }
}

#[cfg(test)]
#[path = "ui_manager_calls_tests.rs"]
mod tests;
