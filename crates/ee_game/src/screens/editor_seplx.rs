//! Scenario editor world operations and shared control helpers.

// (the casts of the C `unsigned long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

use crate::screens::editor_players::civs::Catalog;
use crate::screens::editor_players::*;
use crate::screens::hud_direct::resource_string;

/// The custom civilization files (`gCivilizationDataPath->ListFiles("*" + gSECivilizationExtension)` into the host's
/// set): cleared, listed, counted, file i0's name without its extension (`GetIndexedSubstring(0, length - 5)`, out).
pub const EE_SCREENS_SEPX_FILES_CLEAR: u32 = 203;
pub const EE_SCREENS_SEPX_FILES_LIST: u32 = 204;
pub const EE_SCREENS_SEPX_FILES_COUNT: u32 = 205;
/// Apply the player's saved civilization file to their technology tree.
pub const EE_SCREENS_SEPX_PLAYER_APPLY_CIV: u32 = 211;
/// The strings (ee/EEStringIDs.h; EESERBUnitTypes.cpp asserts them).
pub const EE_SCREENS_SEPX_IDS_NONE: i64 = 13001;
pub const EE_SCREENS_SEPX_IDS_UNKNOWN_CIVILIZATION: i64 = 30464;
pub const EE_SCREENS_SEPX_IDS_PLAYERS_CURRENTLY_ALLIES: i32 = 8600;
pub const EE_SCREENS_SEPX_IDS_PLAYERS_CURRENTLY_ENEMIES: i32 = 8601;
pub const EE_SCREENS_SEPX_IDS_SET: i64 = 30481;
pub const EE_SCREENS_SEPX_IDS_UNIT_FAMILY_FIRST: i64 = 31951;

/// Filename bytes can be non-UTF-8. Keep them separate from the localized display names.
pub(crate) trait CivHost {
    fn step(&mut self, op: u32, player: i32) -> i32;
    fn stem(&self, index: usize) -> Vec<u8>;
    fn file(&self, player: i32) -> Vec<u8>;
    fn set_file(&mut self, player: i32, file: &[u8]);
}

/// `gResource->GetString(id, out)`: the string, or `out` left as it was when there is none.
fn get_string(id: i64, out: &mut Vec<u8>) {
    if let Some(s) = resource_string(id) {
        *out = s.to_vec();
    }
}

/// Resolve each civilization's label and stable file name once per tab load.
pub(crate) fn civ_catalog(x: &mut impl CivHost, premade: &[ee_sim::tech::civ::EeTechCivEntry]) -> Catalog {
    let mut text = Vec::new();
    get_string(EE_SCREENS_SEPX_IDS_NONE, &mut text);
    let mut entries = vec![(String::from_utf8_lossy(&text).into_owned(), Vec::new())];
    for civ in premade {
        get_string(i64::from(civ.mNameID), &mut text);
        let file = civ.mFileName.into_iter().take_while(|&c| c != 0).map(|c| c as u8).collect();
        entries.push((String::from_utf8_lossy(&text).into_owned(), file));
    }
    x.step(EE_SCREENS_SEPX_FILES_CLEAR, 0);
    x.step(EE_SCREENS_SEPX_FILES_LIST, 0);
    for k in 0..x.step(EE_SCREENS_SEPX_FILES_COUNT, 0) {
        let name = x.stem(k as usize);
        entries.push((String::from_utf8_lossy(&name).into_owned(), name));
    }
    text.clear();
    get_string(EE_SCREENS_SEPX_IDS_UNKNOWN_CIVILIZATION, &mut text);
    Catalog { entries: entries.into(), unknown: String::from_utf8_lossy(&text).as_ref().into() }
}

/// Apply only explicit changes. An unresolved scenario file has no replacement.
pub(crate) fn civ_apply(x: &mut impl CivHost, player: i32, selected: Option<&[u8]>) -> bool {
    let Some(file) = selected else {
        return false;
    };
    if file == x.file(player) {
        return false;
    }
    x.set_file(player, file);
    if !file.is_empty() {
        x.step(EE_SCREENS_SEPX_PLAYER_APPLY_CIV, player);
    }
    true
}

/// A statement that only reads or stores a member of a Rust record (were `ee_screenscpp_sepx` cases): the world's
/// game options, player i0's shared line of sight, its computer player's flags (set to i3 != 0, `SetActive` aside)
/// and citizen percentage (f0); None for the C++'s.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn record(op: u32, i: &[i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::gamecpp::{global_objects::with_world_options, records};
    use crate::screens::editor_players::*;
    use crate::screens::editor_sepl::*;
    use ee_sim::world::player_fields::{with_computer_fields_mut, with_player_fields, with_player_fields_mut};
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
    let player = || records::g_rts().mPlayers.get(i[0] as usize).map_or(0, |&p| p as u64);
    Some(match op {
        WORLD_FIRST..=WORLD_LAST => world_value((op - EE_SCREENS_SEPX_WORLD_GET) as i32, None),
        WORLD_SET_FIRST..=WORLD_SET_LAST => world_value((op - EE_SCREENS_SEPX_WORLD_SET) as i32, Some(i[0])),
        OPT_LIMIT..=OPT_CHEATS | SET_LIMIT..=SET_CHEATS => with_world_options(|options| {
            let o = options.fields_mut();
            match op {
                SET_LIMIT => o.mUnitLimit = i[0] as u32,
                SET_WONDERS => o.mWondersForVictory = i[0] as u32,
                SET_VICTORY => o.mVictory = i[0] != 0,
                SET_TEAMS => o.mLockTeams = i[0] != 0,
                SET_CHEATS => o.mCheatCodes = i[0] != 0,
                _ => {}
            }
            match op {
                OPT_LIMIT | SET_LIMIT => o.mUnitLimit as i32,
                OPT_WONDERS | SET_WONDERS => o.mWondersForVictory as i32,
                OPT_VICTORY | SET_VICTORY => o.mVictory as i32,
                OPT_TEAMS | SET_TEAMS => o.mLockTeams as i32,
                _ => o.mCheatCodes as i32,
            }
        }),
        EE_SCREENS_SEPX_TT_CLASS_EXISTS => {
            #[cfg(not(test))]
            let c = match super::editor_form_ffi::editor_owner(0) {
                Some(owner) => records::uc_at_in(owner, i[0] as usize),
                None => records::uc_at(i[0] as usize),
            };
            #[cfg(test)]
            let c = records::uc_at(i[0] as usize);
            (c != 0) as i32
        }
        EE_SCREENS_SEPX_TT_AI_KIND => {
            let read = |c: ee_sim::world::view::ClassView<'_>| c.unit_class().fields.mAIKind as i32;
            #[cfg(not(test))]
            let kind = match super::editor_form_ffi::editor_owner(0) {
                Some(owner) => records::with_class_at_in(owner, i[0] as usize, read),
                None => records::with_class_at(i[0] as usize, read),
            };
            #[cfg(test)]
            let kind = records::with_class_at(i[0] as usize, read);
            kind.unwrap_or(0)
        }
        EE_SCREENS_SEPX_CAP => {
            with_player_fields(player(), |_, saved| saved.mResourceCaps.get(i[2] as usize).copied().unwrap_or(0))
                .unwrap_or(0)
        }
        EE_SCREENS_SEPX_SET_CAP => with_player_fields_mut(player(), |saved, _| {
            let Some(cap) = saved.mResourceCaps.get_mut(i[2] as usize) else { return 0 };
            *cap = i[3];
            *cap
        })
        .unwrap_or(0),
        EE_SCREENS_SEPX_LOS => with_player_fields(player(), |_, saved| saved.mSharedLOS as i32).unwrap_or(0),
        EE_SCREENS_SEPX_CITIZENS => {
            f[0] = with_computer_fields_mut(player(), |c| c.mCitizenPercentage).unwrap_or_default();
            0
        }
        EE_SCREENS_SEPX_AI_GET..=AI_GET_LAST | AI_SET_FIRST..=AI_SET_LAST => {
            let write = op >= AI_SET_FIRST;
            let k = op - if write { EE_SCREENS_SEPX_AI_SET } else { EE_SCREENS_SEPX_AI_GET };
            with_computer_fields_mut(player(), |c| {
                let flag = match k {
                    0 => &mut c.mActive,
                    1 => &mut c.mIsCheating,
                    2 => &mut c.mCanAttack,
                    3 => &mut c.mCanDefend,
                    4 => &mut c.mCanBuild,
                    5 => &mut c.mCanExplore,
                    6 => &mut c.mIgnoreOthers,
                    _ => &mut c.mCanGather,
                };
                if write {
                    *flag = i[3] != 0;
                }
                *flag as i32
            })
            .unwrap_or(0)
        }
        _ => return None,
    })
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
    crate::gamecpp::game_actions_cpp_host::release(object);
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
    match op {
        EE_SCREENS_SEPX_OPTIONS_COLOR
        | EE_SCREENS_SEPX_SET_OPTIONS_COLOR
        | EE_SCREENS_SEPX_OPTIONS_CPU
        | EE_SCREENS_SEPX_SET_OPTIONS_CPU => {
            return Some(crate::gamecpp::global_objects::with_world_options(|options| {
                let Some(s) = options.player_mut(i[0]) else { return 0 };
                if op == EE_SCREENS_SEPX_SET_OPTIONS_COLOR {
                    s.mColor = i[3] as u32;
                }
                if op == EE_SCREENS_SEPX_SET_OPTIONS_CPU {
                    s.mB36 = i[3] != 0;
                }
                match op {
                    EE_SCREENS_SEPX_OPTIONS_COLOR | EE_SCREENS_SEPX_SET_OPTIONS_COLOR => s.mColor as i32,
                    _ => s.mB36 as i32,
                }
            }));
        }
        EE_SCREENS_SEPX_SET_LOS => {
            let player = crate::gamecpp::records::g_player(i[0] as usize) as u64;
            if let Some(refs) = ee_sim::units::player::refs_of(player) {
                ee_sim::units::player_diplomacy::set_shared_los(&refs, i[3] != 0);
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
