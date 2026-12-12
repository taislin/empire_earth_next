//! Game UI manager startup and scenario editor setup.
//! The settings and random map models own their extra controls and layout.

use crate::screens::ui_thread::UiHost;

// ---- the host's ops (EE_SCREENS_UM_OP_*)

/// `LoadDatabase(gDataPath, UString())`.
pub const EE_SCREENS_UM_OP_LOAD_DATABASE: u32 = 2;
/// `mMainGameForm = GetFormByID(kFormMainGame)`, `mInScenarioEditor = false`, `mScenarioEditorForm = NULL`,
/// `mB13D = false`.
pub const EE_SCREENS_UM_OP_FORMS: u32 = 6;
/// `SetMusicVolume(the music setting's volume, 0 when the music is off)`.
pub const EE_SCREENS_UM_OP_MUSIC: u32 = 7;
/// The lobby options' lock: a 1 `WriteLock()`, 0 `WriteUnlock()`.
pub const EE_SCREENS_UM_OP_LOBBY_LOCK: u32 = 10;
/// `mInScenarioEditor = true`, `gGameStateIsMultiplayer = false`.
pub const EE_SCREENS_UM_OP_EDITOR_ON: u32 = 11;
/// The old communications deleted; a local `EEServer` ("EEName", the network adapter) made, its threads started,
/// no load responses.
pub const EE_SCREENS_UM_OP_NEW_SERVER: u32 = 12;
/// The lobby options' map size 1, load type 3, the prehistoric epoch, variant 0.
pub const EE_SCREENS_UM_OP_LOBBY_DEFAULTS: u32 = 13;
/// `gResource->GetString(IDS_SE_HUMAN (a 0) or IDS_COMPUTER (a 1), the call's name a)`.
pub const EE_SCREENS_UM_OP_NAME: u32 = 14;
/// `gWorldTable.GetLongValue(kWorldStartingCitizensDefault)`.
pub const EE_SCREENS_UM_OP_CITIZENS: u32 = 15;
/// The lobby options' `mPlayers[slot] =` the [`EeScreensManagerPlayer`] at c.
pub const EE_SCREENS_UM_OP_SET_PLAYER: u32 = 16;
/// The server's `StopPing()`, `mLoadState = 1`, `ProcessLocalUserInput(new EEMStartLoading(1, TMGetTime()))`.
pub const EE_SCREENS_UM_OP_SERVER_LOAD: u32 = 17;
// ---- the ids the port's controls use (the host `static_assert`s them against the game's names)

/// `kTextureResolutionControlID`: the settings' added controls' first id.
#[cfg(test)]
pub const EE_SCREENS_UM_TEXTURE_RESOLUTION_ID: i32 = 90001;
/// `kGameSettingsTextureResolutionComboBox`: the settings' added controls' first form index.
pub const EE_SCREENS_UM_TEXTURE_RESOLUTION_INDEX: i32 = 111;
/// `kTextureResolutionOriginalString`, `kTextureResolutionHelpString`.
pub const EE_SCREENS_UM_TEXTURE_RESOLUTION_STRING: i32 = 33100;
#[cfg(test)]
pub const EE_SCREENS_UM_TEXTURE_RESOLUTION_HELP: i32 = 33104;
/// `kFormLobby`.
#[cfg(test)]
pub const EE_SCREENS_UM_FORM_LOBBY: i32 = 26;
/// `kLobbyEngineControlID`, `kLobbyEngineHeader`, `kLobbyEngineCombo`, `kLobbyEngineLabel`.
#[cfg(test)]
pub const EE_SCREENS_UM_ENGINE_ID: i32 = 90100;
#[cfg(test)]
pub const EE_SCREENS_UM_ENGINE_HEADER: i32 = 274;
#[cfg(test)]
pub const EE_SCREENS_UM_ENGINE_COMBO: i32 = 275;
#[cfg(test)]
pub const EE_SCREENS_UM_ENGINE_LABEL: i32 = 291;
/// `kLobbyEngineClassicString`, `kLobbyEngineRandomString`, `kLobbyEngineHeaderString`, `kLobbyEngineHelpString`.
#[cfg(test)]
pub const EE_SCREENS_UM_ENGINE_CLASSIC: i32 = 33170;
#[cfg(test)]
pub const EE_SCREENS_UM_ENGINE_RANDOM: i32 = 33171;
#[cfg(test)]
pub const EE_SCREENS_UM_ENGINE_HEADER_STRING: i32 = 33173;
#[cfg(test)]
pub const EE_SCREENS_UM_ENGINE_HELP: i32 = 33175;

/// One lobby slot `StartScenarioEditor` sets: the player's fields, its name the call's name `name` (0 the human's,
/// 1 the computer's).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScreensManagerPlayer {
    pub slot: u32,
    pub color: u32,
    pub kind: u32,
    pub starting_citizens: u32,
    pub is_local: u8,
    pub is_ready: u8,
    pub name: u8,
    /// 0 (the record's last byte, so that it has no padding)
    pub reserved: u8,
}

/// The port's settings controls after the texture resolution box: (template, form index, group, left, right, top,
/// lines (-1 for a one-line control), first string, last string, help string). Combo boxes are copies of the video
/// card's (151): their lines are their strings, the rectangles include the open list.
type PortControl = (i32, i32, u32, f32, f32, f32, f32, i32, i32, u32);
const PORT_CONTROLS: [PortControl; 12] = [
    (151, 112, 1, 0.2473, 0.4614, 0.160, 2.0, 33110, 33111, 33150),
    (151, 113, 1, 0.2473, 0.4614, 0.215, 8.0, 33112, 33119, 33151),
    (151, 114, 1, 0.2473, 0.4614, 0.270, 4.0, 33120, 33123, 33152),
    (151, 115, 1, 0.5400, 0.7540, 0.160, 4.0, 33124, 33127, 33153),
    (151, 116, 1, 0.5400, 0.7540, 0.215, 3.0, 33128, 33130, 33154),
    (151, 117, 1, 0.5400, 0.7540, 0.270, 7.0, 33131, 33137, 33155),
    (151, 118, 3, 0.2473, 0.4614, 0.340, 9.0, 33138, 33146, 33156),
    (182, 119, 2, 0.2473, 0.4614, 0.560, -1.0, 33147, 0, 33157),
    (183, 120, 2, 0.2473, 0.4614, 0.587, -1.0, 0, 0, 33157),
    (151, 121, 2, 0.5400, 0.7540, 0.587, 6.0, 33148, 33148, 33158),
    (804, 122, 2, 0.5400, 0.7540, 0.535, -1.0, 33149, 0, 33159),
    (151, 123, 1, 0.3130, 0.5270, 0.490, 6.0, 33160, 33165, 33166),
];

/// The template (its controls table row, `AddControlLike`'s first argument) of a settings control the port adds past
/// the database (`form_index` on the settings form): the texture resolution box and [`PORT_CONTROLS`]; `None` for
/// the database's own.
pub(crate) fn settings_control_template(form_index: u32) -> Option<u32> {
    if form_index as i32 == EE_SCREENS_UM_TEXTURE_RESOLUTION_INDEX {
        return Some(TEXTURE_RESOLUTION_TEMPLATE as u32);
    }
    PORT_CONTROLS.iter().find(|c| c.1 as u32 == form_index).map(|c| c.0 as u32)
}

/// The settings controls the port adds past the database: (form index, template row, first and last string), the
/// texture resolution box first, then [`PORT_CONTROLS`] (the settings form's model makes them as the toolkit did).
pub(crate) fn settings_port_controls() -> impl Iterator<Item = (u32, u32, [i32; 2])> {
    // the Goliath line (33103) is there only when one of its asset folders exists
    let texture_last = if crate::screens::settings::goliath_assets_present() { 3 } else { 2 };
    let texture = (
        EE_SCREENS_UM_TEXTURE_RESOLUTION_INDEX as u32,
        TEXTURE_RESOLUTION_TEMPLATE as u32,
        [EE_SCREENS_UM_TEXTURE_RESOLUTION_STRING, EE_SCREENS_UM_TEXTURE_RESOLUTION_STRING + texture_last],
    );
    core::iter::once(texture).chain(PORT_CONTROLS.iter().map(|c| (c.1 as u32, c.0 as u32, [c.7, c.8])))
}

/// The texture resolution box's template: the video card combo box.
const TEXTURE_RESOLUTION_TEMPLATE: i32 = 151;

/// `EEUIManager::EEUIManager` (0x671319) after its base loads the database, finds the main game form and sets music volume.
pub fn construct(h: &mut impl UiHost) {
    h.op(EE_SCREENS_UM_OP_LOAD_DATABASE, 0, 0, 0);
    h.op(EE_SCREENS_UM_OP_FORMS, 0, 0, 0);
    h.op(EE_SCREENS_UM_OP_MUSIC, 0, 0, 0);
}

fn set_player(h: &mut impl UiHost, p: EeScreensManagerPlayer) {
    h.op(EE_SCREENS_UM_OP_SET_PLAYER, 0, 0, &p as *const EeScreensManagerPlayer as i64);
}

/// `EEUIManager::StartScenarioEditor` (0x674e69): under the lobby options' lock, a local server, the options'
/// defaults, a ready local human in slot 0 (colour 0) and ready computers in slots 1..15 (colour = slot), each
/// with the default starting citizens; then the load.
pub fn start_scenario_editor(h: &mut impl UiHost) {
    crate::screens::game_calls::with_lobby_options(
        h,
        |h| {
            h.op(EE_SCREENS_UM_OP_LOBBY_LOCK, 1, 0, 0);
        },
        |h| {
            h.op(EE_SCREENS_UM_OP_LOBBY_LOCK, 0, 0, 0);
        },
        |h| {
            h.op(EE_SCREENS_UM_OP_EDITOR_ON, 0, 0, 0);
            h.op(EE_SCREENS_UM_OP_NEW_SERVER, 0, 0, 0);
            h.op(EE_SCREENS_UM_OP_LOBBY_DEFAULTS, 0, 0, 0);
            h.op(EE_SCREENS_UM_OP_NAME, 0, 0, 0);
            let citizens = h.op(EE_SCREENS_UM_OP_CITIZENS, 0, 0, 0) as u32;
            set_player(
                h,
                EeScreensManagerPlayer {
                    slot: 0,
                    color: 0,
                    kind: 1,
                    starting_citizens: citizens,
                    is_local: 1,
                    is_ready: 1,
                    name: 0,
                    reserved: 0,
                },
            );
            h.op(EE_SCREENS_UM_OP_NAME, 1, 0, 0);
            for slot in 1..16u32 {
                let citizens = h.op(EE_SCREENS_UM_OP_CITIZENS, 0, 0, 0) as u32;
                set_player(
                    h,
                    EeScreensManagerPlayer {
                        slot,
                        color: slot,
                        kind: 0,
                        starting_citizens: citizens,
                        is_local: 0,
                        is_ready: 1,
                        name: 1,
                        reserved: 0,
                    },
                );
            }
            h.op(EE_SCREENS_UM_OP_SERVER_LOAD, 0, 0, 0);
        },
    );
}

#[cfg(test)]
mod legacy;
#[cfg(test)]
mod tests;
