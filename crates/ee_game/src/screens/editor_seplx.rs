//! Scenario editor world operations and shared control helpers.

// (the casts of the C `unsigned long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

use crate::screens::editor_players::civs::Catalog;
use crate::screens::editor_players::*;
use crate::screens::editor_sepl::Sepx;
use crate::screens::hud_direct::resource_string;

// ---- the statements (p0 the op's control; a text in: p1 its bytes, i2 their count; a text out: p1 a buffer of i3
// bytes, the answer its whole length)
/// `gCivilizationManager.GetNumCivilizations()`, civilization i0's `mNameID`, its `mFileName` (out).
pub const EE_SCREENS_SEPX_CIV_COUNT: u32 = 200;
pub const EE_SCREENS_SEPX_CIV_NAME_ID: u32 = 201;
pub const EE_SCREENS_SEPX_CIV_FILE: u32 = 202;
/// The custom civilization files (`gCivilizationDataPath->ListFiles("*" + gSECivilizationExtension)` into the host's
/// set): cleared, listed, counted, file i0's name without its extension (`GetIndexedSubstring(0, length - 5)`, out).
pub const EE_SCREENS_SEPX_FILES_CLEAR: u32 = 203;
pub const EE_SCREENS_SEPX_FILES_LIST: u32 = 204;
pub const EE_SCREENS_SEPX_FILES_COUNT: u32 = 205;
pub const EE_SCREENS_SEPX_FILE_STEM: u32 = 206;
/// Player i0's `mCivilizationFile` (out); its `mCivilization.mPurchasedUpgrades.clear()`, `mAvailablePoints =
/// mMaxPoints`; `mCivilizationFile = the text`; `EEApplyCivilizationFile(mCivilizationFile, it)`.
pub const EE_SCREENS_SEPX_PLAYER_CIV: u32 = 207;
pub const EE_SCREENS_SEPX_PLAYER_CIV_CLEAR: u32 = 208;
pub const EE_SCREENS_SEPX_PLAYER_CIV_POINTS: u32 = 209;
pub const EE_SCREENS_SEPX_PLAYER_SET_CIV: u32 = 210;
pub const EE_SCREENS_SEPX_PLAYER_APPLY_CIV: u32 = 211;
/// The strings (ee/EEStringIDs.h; EESERBUnitTypes.cpp asserts them).
pub const EE_SCREENS_SEPX_IDS_NONE: i64 = 13001;
pub const EE_SCREENS_SEPX_IDS_UNKNOWN_CIVILIZATION: i64 = 30464;
pub const EE_SCREENS_SEPX_IDS_PLAYERS_CURRENTLY_ALLIES: i32 = 8600;
pub const EE_SCREENS_SEPX_IDS_PLAYERS_CURRENTLY_ENEMIES: i32 = 8601;
pub const EE_SCREENS_SEPX_IDS_SET: i64 = 30481;
pub const EE_SCREENS_SEPX_IDS_UNIT_FAMILY_FIRST: i64 = 31951;

fn st(x: &mut Sepx, op: u32, p0: usize, a: [i32; 4]) -> i32 {
    let mut a = a;
    x(op, [p0, 0, 0], &mut a, &mut [0.0; 4])
}

/// A statement taking a text (p1 its bytes, i2 their count).
fn st_text(x: &mut Sepx, op: u32, p0: usize, a0: i32, text: &[u8]) -> i32 {
    x(op, [p0, text.as_ptr() as usize, 0], &mut [a0, 0, text.len() as i32, 0], &mut [0.0; 4])
}

/// A statement answering a text into a buffer (p1, i3 its size; the answer the whole length).
fn read_text(x: &mut Sepx, op: u32, p0: usize, a0: i32) -> Vec<u8> {
    let mut buffer = vec![0u8; 256];
    loop {
        let n = x(op, [p0, buffer.as_mut_ptr() as usize, 0], &mut [a0, 0, 0, buffer.len() as i32], &mut [0.0; 4]).max(0)
            as usize;
        if n <= buffer.len() {
            buffer.truncate(n);
            return buffer;
        }
        buffer = vec![0u8; n];
    }
}

/// `gResource->GetString(id, out)`: the string, or `out` left as it was when there is none.
fn get_string(id: i64, out: &mut Vec<u8>) {
    if let Some(s) = resource_string(id) {
        *out = s.to_vec();
    }
}

/// Resolve each civilization's label and stable file name once per tab load.
pub(crate) fn civ_catalog(x: &mut Sepx) -> Catalog {
    let mut text = Vec::new();
    get_string(EE_SCREENS_SEPX_IDS_NONE, &mut text);
    let mut entries = vec![(String::from_utf8_lossy(&text).into_owned(), Vec::new())];
    for i in 0..st(x, EE_SCREENS_SEPX_CIV_COUNT, 0, [0; 4]) {
        get_string(st(x, EE_SCREENS_SEPX_CIV_NAME_ID, 0, [i, 0, 0, 0]) as i64, &mut text);
        let file = read_text(x, EE_SCREENS_SEPX_CIV_FILE, 0, i);
        entries.push((String::from_utf8_lossy(&text).into_owned(), file));
    }
    st(x, EE_SCREENS_SEPX_FILES_CLEAR, 0, [0; 4]);
    st(x, EE_SCREENS_SEPX_FILES_LIST, 0, [0; 4]);
    for k in 0..st(x, EE_SCREENS_SEPX_FILES_COUNT, 0, [0; 4]) {
        let name = read_text(x, EE_SCREENS_SEPX_FILE_STEM, 0, k);
        entries.push((String::from_utf8_lossy(&name).into_owned(), name));
    }
    text.clear();
    get_string(EE_SCREENS_SEPX_IDS_UNKNOWN_CIVILIZATION, &mut text);
    Catalog { entries: entries.into(), unknown: String::from_utf8_lossy(&text).as_ref().into() }
}

pub(crate) fn civ_file(x: &mut Sepx, player: i32) -> Vec<u8> {
    read_text(x, EE_SCREENS_SEPX_PLAYER_CIV, 0, player)
}

/// Apply only explicit changes. An unresolved scenario file has no replacement.
pub(crate) fn civ_apply(x: &mut Sepx, player: i32, selected: Option<&[u8]>) -> bool {
    let Some(file) = selected else {
        return false;
    };
    if file == civ_file(x, player) {
        return false;
    }
    if file.is_empty() {
        st(x, EE_SCREENS_SEPX_PLAYER_CIV_CLEAR, 0, [player, 0, 0, 0]);
        st(x, EE_SCREENS_SEPX_PLAYER_CIV_POINTS, 0, [player, 0, 0, 0]);
    }
    st_text(x, EE_SCREENS_SEPX_PLAYER_SET_CIV, 0, player, file);
    if !file.is_empty() {
        st(x, EE_SCREENS_SEPX_PLAYER_APPLY_CIV, 0, [player, 0, 0, 0]);
    }
    true
}

/// A statement that only reads or stores a member of a Rust record (were `ee_screenscpp_sepx` cases): the world's
/// game options, player i0's shared line of sight, its computer player's flags (set to i3 != 0, `SetActive` aside)
/// and citizen percentage (f0); None for the C++'s.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn record(op: u32, i: &[i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::gamecpp::records::{cp_fields, pl_saved, world_computer, world_options};
    use crate::screens::editor_players::*;
    use crate::screens::editor_sepl::*;
    const OPT_LIMIT: u32 = EE_SCREENS_SEPX_WORLD_GET + EE_SCREENS_SEPL_WORLD_OPT_UNIT_LIMIT as u32;
    const OPT_WONDERS: u32 = EE_SCREENS_SEPX_WORLD_GET + EE_SCREENS_SEPL_WORLD_OPT_WONDERS as u32;
    const OPT_VICTORY: u32 = EE_SCREENS_SEPX_WORLD_GET + EE_SCREENS_SEPL_WORLD_OPT_VICTORY as u32;
    const OPT_TEAMS: u32 = EE_SCREENS_SEPX_WORLD_GET + EE_SCREENS_SEPL_WORLD_OPT_TEAMS as u32;
    const OPT_CHEATS: u32 = EE_SCREENS_SEPX_WORLD_GET + EE_SCREENS_SEPL_WORLD_OPT_CHEATS as u32;
    const SET_LIMIT: u32 = EE_SCREENS_SEPX_WORLD_SET + EE_SCREENS_SEPL_WORLD_OPT_UNIT_LIMIT as u32;
    const SET_WONDERS: u32 = EE_SCREENS_SEPX_WORLD_SET + EE_SCREENS_SEPL_WORLD_OPT_WONDERS as u32;
    const SET_VICTORY: u32 = EE_SCREENS_SEPX_WORLD_SET + EE_SCREENS_SEPL_WORLD_OPT_VICTORY as u32;
    const SET_TEAMS: u32 = EE_SCREENS_SEPX_WORLD_SET + EE_SCREENS_SEPL_WORLD_OPT_TEAMS as u32;
    const SET_CHEATS: u32 = EE_SCREENS_SEPX_WORLD_SET + EE_SCREENS_SEPL_WORLD_OPT_CHEATS as u32;
    const WORLD_FIRST: u32 = EE_SCREENS_SEPX_WORLD_GET + EE_SCREENS_SEPL_WORLD_POPULATION as u32;
    const WORLD_LAST: u32 = EE_SCREENS_SEPX_WORLD_GET + EE_SCREENS_SEPL_WORLD_CARBON as u32;
    const WORLD_SET_FIRST: u32 = EE_SCREENS_SEPX_WORLD_SET + EE_SCREENS_SEPL_WORLD_WONDERS as u32;
    const WORLD_SET_LAST: u32 = EE_SCREENS_SEPX_WORLD_SET + EE_SCREENS_SEPL_WORLD_CARBON as u32;
    const AI_GET_LAST: u32 = EE_SCREENS_SEPX_AI_GET + 7;
    const AI_SET_FIRST: u32 = EE_SCREENS_SEPX_AI_SET + 1;
    const AI_SET_LAST: u32 = EE_SCREENS_SEPX_AI_SET + 7;
    // SAFETY: (every read and store) the world's live options, player i0 and its computer player, as the C++
    // statements read them
    unsafe {
        let o = || &mut *world_options();
        // player i0's resource caps (its saved record)
        let caps = || &mut (*pl_saved(crate::gamecpp::records::g_player(i[0] as usize))).mResourceCaps;
        let flag = |k: u32| -> &mut bool {
            let c = &mut *cp_fields(world_computer(i[0] as usize));
            match k {
                0 => &mut c.mActive,
                1 => &mut c.mIsCheating,
                2 => &mut c.mCanAttack,
                3 => &mut c.mCanDefend,
                4 => &mut c.mCanBuild,
                5 => &mut c.mCanExplore,
                6 => &mut c.mIgnoreOthers,
                _ => &mut c.mCanGather,
            }
        };
        Some(match op {
            WORLD_FIRST..=WORLD_LAST => world_value((op - EE_SCREENS_SEPX_WORLD_GET) as i32, None),
            WORLD_SET_FIRST..=WORLD_SET_LAST => world_value((op - EE_SCREENS_SEPX_WORLD_SET) as i32, Some(i[0])),
            OPT_LIMIT => o().mUnitLimit as i32,
            OPT_WONDERS => o().mWondersForVictory as i32,
            OPT_VICTORY => o().mVictory as i32,
            OPT_TEAMS => o().mLockTeams as i32,
            OPT_CHEATS => o().mCheatCodes as i32,
            // the options set (the C++'s assignments' values)
            SET_LIMIT => {
                o().mUnitLimit = i[0] as u32;
                o().mUnitLimit as i32
            }
            SET_WONDERS => {
                o().mWondersForVictory = i[0] as u32;
                o().mWondersForVictory as i32
            }
            SET_VICTORY => {
                o().mVictory = i[0] != 0;
                o().mVictory as i32
            }
            SET_TEAMS => {
                o().mLockTeams = i[0] != 0;
                o().mLockTeams as i32
            }
            SET_CHEATS => {
                o().mCheatCodes = i[0] != 0;
                o().mCheatCodes as i32
            }
            EE_SCREENS_SEPX_CAP => caps()[i[2] as usize] as i32,
            // the unit class table: class i0's presence and AI kind
            EE_SCREENS_SEPX_TT_CLASS_EXISTS => (crate::gamecpp::records::uc_at(i[0] as usize) != 0) as i32,
            EE_SCREENS_SEPX_TT_AI_KIND => {
                (*crate::gamecpp::records::uc_fields(crate::gamecpp::records::uc_at(i[0] as usize))).mAIKind as i32
            }
            EE_SCREENS_SEPX_SET_CAP => {
                caps()[i[2] as usize] = i[3] as i32;
                caps()[i[2] as usize] as i32
            }
            EE_SCREENS_SEPX_LOS => {
                let t = ee_sim::world::view::WorldRead::begin();
                let pl = ee_sim::world::view::WorldView::global(&t).and_then(|w| w.player(i[0] as usize));
                (*pl_saved(pl.map_or(0, |pl| pl.handle() as usize))).mSharedLOS as i32
            }
            EE_SCREENS_SEPX_CITIZENS => {
                f[0] = (*cp_fields(world_computer(i[0] as usize))).mCitizenPercentage;
                0
            }
            EE_SCREENS_SEPX_AI_GET..=AI_GET_LAST => *flag(op - EE_SCREENS_SEPX_AI_GET) as i32,
            AI_SET_FIRST..=AI_SET_LAST => {
                let v = flag(op - EE_SCREENS_SEPX_AI_SET);
                *v = i[3] != 0;
                *v as i32
            }
            _ => return None,
        })
    }
}

/// The world's value `w` (`EE_SCREENS_SEPL_WORLD_POPULATION` ..= `_CARBON`), first set to `v` if given (not the
/// population: `SetPopulationLimit` stays the C++'s): the C++'s int32_t casts and `!= 0`.
#[cfg_attr(test, allow(dead_code))]
fn world_value(w: i32, v: Option<i32>) -> i32 {
    use crate::gamecpp::records::{g_fields, g_rts};
    let f = g_fields();
    let flag = match w {
        EE_SCREENS_SEPL_WORLD_POPULATION => return g_rts().mPopulationLimit as i32,
        EE_SCREENS_SEPL_WORLD_WONDERS => {
            if let Some(v) = v {
                f.mNumberOfWondersToWin = v as u32;
            }
            return f.mNumberOfWondersToWin as i32;
        }
        EE_SCREENS_SEPL_WORLD_VICTORY => &mut f.mVictoryEnabled,
        EE_SCREENS_SEPL_WORLD_TEAMS => &mut f.mTeamsLocked,
        EE_SCREENS_SEPL_WORLD_CHEATS => &mut f.mCheatsEnabled,
        EE_SCREENS_SEPL_WORLD_IMPROVEMENTS => &mut f.mUnitImprovementsAllowed,
        _ => &mut f.mUsingCarbon,
    };
    if let Some(v) = v {
        *flag = v != 0;
    }
    *flag as i32
}

/// The statements that release a counted object (an action: UReferenceCounter's, Rust's); None for the
/// others.
#[cfg(not(test))]
pub(crate) fn counted(op: u32, p: [usize; 3]) -> Option<i32> {
    let object = match op {
        crate::screens::editor_sepl::EE_SCREENS_SEPX_ACTION_RELEASE => p[0],
        _ => return None,
    };
    crate::screens::obj_direct::ref_release(object);
    Some(0)
}

#[cfg(test)]
#[path = "editor_seplx_tests.rs"]
mod tests;

#[cfg(not(test))]
thread_local! {
    /// The player tab's techs by kind (once EESEPSSetPlayers' four class statics `sSeplV531FB0`,
    /// `sSeplBuildingTechs`, `sSeplV531F88`, `sSeplTechnologyTechs`: units, buildings, heroes, technologies) and
    /// `sSepxIDs`, the database tree's node ids they are sorted from.
    static SEPX_TECHS: core::cell::RefCell<([Vec<i32>; 4], Vec<i32>)> =
        const { core::cell::RefCell::new(([Vec::new(), Vec::new(), Vec::new(), Vec::new()], Vec::new())) };
}

#[cfg(not(test))]
pub(crate) fn visible_techs(filter: TechFilter, player: u32) -> [Vec<i32>; 2] {
    use crate::tech_tree::objects::{get, nd, nf, player_tree};
    let tree = player_tree(crate::gamecpp::records::g_player(player as usize));
    SEPX_TECHS.with(|t| {
        let mut lists = [Vec::new(), Vec::new()];
        for &id in &t.borrow().0[filter as usize] {
            if let Some(node) = get(tree, id) {
                if nd(node).mShowInEditor {
                    lists[usize::from(nf(node).mScenEditorObsoleted)].push(id);
                }
            }
        }
        lists
    })
}

/// The player tab's statements on its tech lists, player i0's game options slot
/// and shared line of sight (were `ee_screenscpp_sepx` cases); None for the C++'s.
#[cfg(not(test))]
pub(crate) fn lists(op: u32, _p: [usize; 3], i: &[i32; 4]) -> Option<i32> {
    use crate::screens::editor_sepl::*;
    use crate::tech_tree::objects::{get, global_tree, nd};
    // player i0's game options slot (`gWorld.mGameOptions.mPlayers[i0 - 1]`)
    let slot = || {
        // SAFETY: a read of the world's member address (the world lives while it is registered)
        let t = crate::gamecpp::records::world_read();
        let options = ee_sim::world::view::WorldView::global(&t).map_or(0, |w| w.game_options_handle()) as usize;
        let slot = crate::gamecpp::hp(crate::gamecpp::O::OptPlayer, options, &[i[0] as i64 - 1]);
        // SAFETY: the world's live slot
        unsafe { &mut *crate::gamecpp::records::opt_player_fields(slot) }
    };
    match op {
        EE_SCREENS_SEPX_OPTIONS_COLOR => return Some(slot().mColor as i32),
        EE_SCREENS_SEPX_SET_OPTIONS_COLOR => {
            let s = slot();
            s.mColor = i[3] as u32;
            return Some(s.mColor as i32);
        }
        EE_SCREENS_SEPX_OPTIONS_CPU => return Some(slot().mB36 as i32),
        EE_SCREENS_SEPX_SET_OPTIONS_CPU => {
            let s = slot();
            s.mB36 = i[3] != 0;
            return Some(s.mB36 as i32);
        }
        EE_SCREENS_SEPX_SET_LOS => {
            let player = crate::gamecpp::records::g_player(i[0] as usize) as u64;
            if let Some(refs) = ee_sim::units::player::refs_of(player) {
                ee_sim::units::player_diplomacy::ee_units_player_diplomacy(
                    &refs,
                    3,
                    core::ptr::null_mut(),
                    0,
                    i[3] != 0,
                );
            }
            return Some(0);
        }
        _ => {}
    }
    SEPX_TECHS.with(|t| {
        let (techs, ids) = &mut *t.borrow_mut();
        let list = |k: i32| k as usize;
        Some(match op {
            EE_SCREENS_SEPX_TT_IDS_CLEAR => {
                ids.clear();
                0
            }
            EE_SCREENS_SEPX_TT_IDS => {
                ids.extend(crate::tech_tree::host::node_ids(global_tree()));
                0
            }
            EE_SCREENS_SEPX_TT_COUNT => ids.len() as i32,
            EE_SCREENS_SEPX_TT_CLEAR => {
                techs[list(i[0])].clear();
                0
            }
            EE_SCREENS_SEPX_TT_CLASS => {
                nd(get(global_tree(), ids[i[0] as usize]).expect("the database tree's node")).mUnitClass
            }
            EE_SCREENS_SEPX_TT_PUSH => {
                let id = ids[i[0] as usize];
                techs[list(i[1])].push(id);
                0
            }
            _ => return None,
        })
    })
}
