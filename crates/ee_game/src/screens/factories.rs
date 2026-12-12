//! In-game file picker events and the original factory replay.
//! The original registration order is retained only for parity tests.

#[cfg(test)]
use crate::screens::hot_keys::IdleUnit;
#[cfg(test)]
use crate::screens::main_game::*;
#[cfg(test)]
use crate::screens::main_game_options::EE_SCREENS_GO_DISPLAY_INTRO;

/// The save and load forms' Cancel (`EEUIECancel`: opens the main game form, or the scenario editor's out of a game).
pub const EE_SCREENS_CPP_CANCEL_LOAD: u32 = 0x0001_0001;
/// The main game form's debug unit reload (`EEUIELoadUnit`).
#[cfg(test)]
pub const EE_SCREENS_CPP_LOAD_UNIT: u32 = 0x0001_0002;
/// Original WON statistics form event used by the factory replay.
#[cfg(test)]
pub(crate) const WON_STATS_OPEN: u32 = 8;

/// The main game form's (`EECreateMainGameEvent`).
#[cfg(test)]
fn main_game_event_for(id: u32) -> u32 {
    match id {
        22 => EE_SCREENS_MG_DISPLAY_STATISTICS,
        23 => EE_SCREENS_MG_DISPLAY_DIPLOMACY,
        25 => EE_SCREENS_MG_DISPLAY_CHAT,
        26 => EE_SCREENS_MG_DISPLAY_OPTIONS,
        211 | 24 => EE_SCREENS_MG_DISPLAY_CIV_BUILDER,
        212 | 122 => EE_SCREENS_GO_DISPLAY_INTRO,
        27 => EE_SCREENS_CPP_LOAD_UNIT,
        138 => IdleUnit::Citizen.event(),
        139 => IdleUnit::Military.event(),
        140 => EE_SCREENS_MG_RALLY_FIGHTER,
        141 => EE_SCREENS_MG_RALLY_BOMBER,
        142 => EE_SCREENS_MG_RALLY_ATOMIC,
        143 => EE_SCREENS_MG_END_SCENARIO_DIALOG,
        185 => EE_SCREENS_MG_TOGGLE_HIDDEN,
        204 => EE_SCREENS_MG_FLARE,
        205 => EE_SCREENS_MG_BEHAVIOR_SCOUT,
        206 => EE_SCREENS_MG_BEHAVIOR_STAND_GROUND,
        207 => EE_SCREENS_MG_BEHAVIOR_GUARD,
        209 => EE_SCREENS_MG_BEHAVIOR_AGGRESSIVE,
        241..=248 => EE_SCREENS_MG_FORMATION + (id - 241),
        249 => EE_SCREENS_MG_PREVIOUS_MESSAGES,
        _ => 0,
    }
}

/// The save and load forms' (`EECreateSaveLoadEvent`): their Cancel (`kControlEventCancelLoad`) returns to the previous form, the rest
/// as the screen and the editor decide (save_load.rs).
pub(crate) fn save_load_event_for(id: u32, screen_active: bool, in_editor: bool) -> u32 {
    if id == 15 {
        return EE_SCREENS_CPP_CANCEL_LOAD;
    }
    crate::screens::save_load::save_load_event_for(id, screen_active, in_editor)
}

#[cfg(test)]
mod reference;
#[cfg(test)]
pub(crate) use reference::{control_event_for, form_event_for, EE_SCREENS_CPP_WNS_OPEN};

#[cfg(test)]
mod golden;
