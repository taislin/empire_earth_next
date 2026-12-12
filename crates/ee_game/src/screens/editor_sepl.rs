//! The shared maker's host ops that were C++ statement sequences (`ee_screenscpp_sepl`, Scenario Editor/
//! EESERBUnitTypes.cpp; the scenario editor lane's round 3): the world's and a player's values read and set, the
//! controls' events, the player count's action, the tech type lists and their fill, the player colour, the load
//! thread's posts, the mini map's redraw; composed here of single C++ statements (`EE_SCREENS_SEPX_*`,
//! `ee_screenscpp_sepx`) in the C++'s order. [`compose`] answers an `EE_SCREENS_SEPL_OP_*` op or `None` for the
//! C++'s.

use crate::screens::editor_players::*;

// ---- the statements (p0 the op's control, i and f as the op's)
/// The world's value `w` (`EE_SCREENS_SEPL_WORLD_*`): `EE_SCREENS_SEPX_WORLD_GET + w` reads it, `_WORLD_SET + w`
/// sets it to i0 (`SetPopulationLimit`, `mNumberOfWondersToWin`, the flags, the game options').
pub const EE_SCREENS_SEPX_WORLD_GET: u32 = 0;
pub const EE_SCREENS_SEPX_WORLD_SET: u32 = 20;
/// Player i0's values: resource cap i2 (read, set to i3), the current, end and start epochs, the shared line of
/// sight (read, `SetSharedLOS(i3 != 0, map)`), the game options' colour and CPU flag (of `mPlayers[i0 - 1]`), the
/// computer player's flag k (`EE_SCREENS_SEPX_AI_GET + k`, `_AI_SET + k` to i3 != 0; `SetActive` for k 0), the
/// citizen percentage (f0; `SetCitizenPercentage((float)i3 * kHeightEpsilon)`).
pub const EE_SCREENS_SEPX_CAP: u32 = 40;
pub const EE_SCREENS_SEPX_SET_CAP: u32 = 41;
pub const EE_SCREENS_SEPX_CURRENT_EPOCH: u32 = 42;
pub const EE_SCREENS_SEPX_END_EPOCH: u32 = 43;
pub const EE_SCREENS_SEPX_START_EPOCH: u32 = 44;
pub const EE_SCREENS_SEPX_LOS: u32 = 45;
pub const EE_SCREENS_SEPX_SET_LOS: u32 = 46;
pub const EE_SCREENS_SEPX_OPTIONS_COLOR: u32 = 47;
pub const EE_SCREENS_SEPX_SET_OPTIONS_COLOR: u32 = 48;
pub const EE_SCREENS_SEPX_OPTIONS_CPU: u32 = 49;
pub const EE_SCREENS_SEPX_SET_OPTIONS_CPU: u32 = 50;
pub const EE_SCREENS_SEPX_CITIZENS: u32 = 51;
pub const EE_SCREENS_SEPX_SET_CITIZENS: u32 = 52;
/// The game options' engine choice (read, set to i3), and player i0's engine choice i3 applied to its computer
/// player (random resolved from the seed and the slot; the old state dropped when the AI changes).
pub const EE_SCREENS_SEPX_OPTIONS_ENGINE: u32 = 53;
pub const EE_SCREENS_SEPX_SET_OPTIONS_ENGINE: u32 = 54;
pub const EE_SCREENS_SEPX_APPLY_ENGINE: u32 = 55;
pub const EE_SCREENS_SEPX_AI_GET: u32 = 60;
pub const EE_SCREENS_SEPX_AI_SET: u32 = 70;
/// `new EESEAChangeWorldPlayerCount(i0)`, `gUserInterface->PostAction(p0)`, its `Dereference()`.
pub const EE_SCREENS_SEPX_COUNT_ACTION: u32 = 87;
pub const EE_SCREENS_SEPX_POST_ACTION: u32 = 88;
pub const EE_SCREENS_SEPX_ACTION_RELEASE: u32 = 89;
/// The rules' unit limit minimum, maximum, default.
pub const EE_SCREENS_SEPX_UNIT_LIMIT_MIN: u32 = 93;
pub const EE_SCREENS_SEPX_UNIT_LIMIT_MAX: u32 = 94;
pub const EE_SCREENS_SEPX_UNIT_LIMIT_DEFAULT: u32 = 95;
/// Set player i0's colour to palette index i1, returning whether it changed.
pub const EE_SCREENS_SEPX_SET_PLAYER_COLOR: u32 = 97;
/// `gMiniMap != NULL`, `gMiniMap->Redraw()`.
pub const EE_SCREENS_SEPX_MINIMAP: u32 = 98;
pub const EE_SCREENS_SEPX_MINIMAP_REDRAW: u32 = 99;
/// The editor's load thread's `Post406(player i0, its start epoch)`, `Post403(i0, i1 != 0)`, `Post407(i0, its start
/// epoch)`.
pub const EE_SCREENS_SEPX_POST_406: u32 = 100;
pub const EE_SCREENS_SEPX_POST_403: u32 = 101;
pub const EE_SCREENS_SEPX_POST_407: u32 = 102;
/// The tech type lists: `gTechTree.GetNodeIDs` into the host's ids, their count, the four lists cleared (units,
/// buildings, heroes, technologies), node id i0's unit class index, `gUnitClassTable[i0] != NULL`, its
/// `IsLandBuilding()`, its `mAIKind`, id i0 pushed on list i1.
pub const EE_SCREENS_SEPX_TT_IDS: u32 = 103;
pub const EE_SCREENS_SEPX_TT_COUNT: u32 = 104;
pub const EE_SCREENS_SEPX_TT_CLEAR: u32 = 105;
/// The host's ids emptied (a fresh list each time, as the C++'s local).
pub const EE_SCREENS_SEPX_TT_IDS_CLEAR: u32 = 106;
pub const EE_SCREENS_SEPX_TT_CLASS: u32 = 109;
pub const EE_SCREENS_SEPX_TT_CLASS_EXISTS: u32 = 110;
pub const EE_SCREENS_SEPX_TT_LAND_BUILDING: u32 = 111;
pub const EE_SCREENS_SEPX_TT_AI_KIND: u32 = 112;
pub const EE_SCREENS_SEPX_TT_PUSH: u32 = 113;
/// The tech type lists (`sSeplV531FB0`, `sSeplBuildingTechs`, `sSeplV531F88`, `sSeplTechnologyTechs`).
const TT_UNITS: i32 = 0;
const TT_BUILDINGS: i32 = 1;
const TT_HEROES: i32 = 2;
const TT_TECHNOLOGIES: i32 = 3;
/// `kAIKindHero`
const AI_KIND_HERO: i32 = 0x1b;

/// One statement: `x(op, p, i, f)` with p the three handles; the answer, i and f as the C++ leaves them.
pub type Sepx<'a> = dyn FnMut(u32, [usize; 3], &mut [i32; 4], &mut [f32; 4]) -> i32 + 'a;

/// A statement over a copy of its integers.
fn st(x: &mut Sepx, op: u32, p: [usize; 3], a: [i32; 4]) -> i32 {
    let mut a = a;
    x(op, p, &mut a, &mut [0.0; 4])
}

/// A making statement: the object's handle, which the C++ answers in i0 (low 32 bits) and i1 (high).
fn mk(x: &mut Sepx, op: u32, p: [usize; 3], a: [i32; 4]) -> usize {
    let mut a = a;
    x(op, p, &mut a, &mut [0.0; 4]);
    (a[0] as u32 as usize) | ((a[1] as u32 as usize) << 32)
}

/// The op composed, or `None` for the C++ host's.
pub fn compose(x: &mut Sepx, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    let ii = *i;
    Some(match op {
        EE_SCREENS_SEPL_OP_WORLD_GET => st(x, EE_SCREENS_SEPX_WORLD_GET + i[0] as u32, p, ii),
        EE_SCREENS_SEPL_OP_WORLD_SET => {
            st(x, EE_SCREENS_SEPX_WORLD_SET + i[0] as u32, p, [i[1], 0, 0, 0]);
            0
        }
        EE_SCREENS_SEPL_OP_PLAYER_GET | EE_SCREENS_SEPL_OP_PLAYER_SET => {
            let set = op == EE_SCREENS_SEPL_OP_PLAYER_SET;
            let pair = |x: &mut Sepx, get: u32, put: u32| {
                if set {
                    st(x, put, p, ii);
                }
                st(x, get, p, ii)
            };
            match i[1] {
                EE_SCREENS_SEPL_PV_CAP => pair(x, EE_SCREENS_SEPX_CAP, EE_SCREENS_SEPX_SET_CAP),
                EE_SCREENS_SEPL_PV_CURRENT_EPOCH => st(x, EE_SCREENS_SEPX_CURRENT_EPOCH, p, ii),
                EE_SCREENS_SEPL_PV_END_EPOCH => st(x, EE_SCREENS_SEPX_END_EPOCH, p, ii),
                EE_SCREENS_SEPL_PV_START_EPOCH => st(x, EE_SCREENS_SEPX_START_EPOCH, p, ii),
                EE_SCREENS_SEPL_PV_SHARED_LOS => pair(x, EE_SCREENS_SEPX_LOS, EE_SCREENS_SEPX_SET_LOS),
                EE_SCREENS_SEPL_PV_OPTIONS_COLOR => {
                    pair(x, EE_SCREENS_SEPX_OPTIONS_COLOR, EE_SCREENS_SEPX_SET_OPTIONS_COLOR)
                }
                EE_SCREENS_SEPL_PV_OPTIONS_CPU => pair(x, EE_SCREENS_SEPX_OPTIONS_CPU, EE_SCREENS_SEPX_SET_OPTIONS_CPU),
                EE_SCREENS_SEPL_PV_OPTIONS_ENGINE => {
                    pair(x, EE_SCREENS_SEPX_OPTIONS_ENGINE, EE_SCREENS_SEPX_SET_OPTIONS_ENGINE)
                }
                EE_SCREENS_SEPL_PV_AI => {
                    let k = i[2] as u32;
                    pair(x, EE_SCREENS_SEPX_AI_GET + k, EE_SCREENS_SEPX_AI_SET + k)
                }
                EE_SCREENS_SEPL_PV_CITIZENS => {
                    if set {
                        st(x, EE_SCREENS_SEPX_SET_CITIZENS, p, ii);
                    }
                    x(EE_SCREENS_SEPX_CITIZENS, p, i, f);
                    0
                }
                _ => 0,
            }
        }
        EE_SCREENS_SEPL_OP_POST_PLAYER_COUNT => {
            let action = mk(x, EE_SCREENS_SEPX_COUNT_ACTION, p, ii);
            st(x, EE_SCREENS_SEPX_POST_ACTION, [action, 0, 0], [0; 4]);
            st(x, EE_SCREENS_SEPX_ACTION_RELEASE, [action, 0, 0], [0; 4]);
            0
        }
        EE_SCREENS_SEPL_OP_UNIT_LIMIT_RULES => {
            i[0] = st(x, EE_SCREENS_SEPX_UNIT_LIMIT_MIN, p, [0; 4]);
            i[1] = st(x, EE_SCREENS_SEPX_UNIT_LIMIT_MAX, p, [0; 4]);
            i[2] = st(x, EE_SCREENS_SEPX_UNIT_LIMIT_DEFAULT, p, [0; 4]);
            0
        }
        EE_SCREENS_SEPL_OP_APPLY_COLOR => st(x, EE_SCREENS_SEPX_SET_PLAYER_COLOR, p, ii),
        EE_SCREENS_SEPL_OP_APPLY_ENGINE => {
            st(x, EE_SCREENS_SEPX_APPLY_ENGINE, p, [ii[0], 0, 0, ii[1]]);
            0
        }
        EE_SCREENS_SEPL_OP_MINIMAP_REDRAW => {
            if st(x, EE_SCREENS_SEPX_MINIMAP, p, [0; 4]) != 0 {
                st(x, EE_SCREENS_SEPX_MINIMAP_REDRAW, p, [0; 4]);
            }
            0
        }
        EE_SCREENS_SEPL_OP_LOAD_THREAD => {
            let post = match i[0] {
                406 => EE_SCREENS_SEPX_POST_406,
                403 => EE_SCREENS_SEPX_POST_403,
                _ => EE_SCREENS_SEPX_POST_407,
            };
            st(x, post, p, [i[1], i[2], 0, 0]);
            0
        }
        EE_SCREENS_SEPL_OP_TECH_TYPES => {
            st(x, EE_SCREENS_SEPX_TT_IDS_CLEAR, p, [0; 4]);
            st(x, EE_SCREENS_SEPX_TT_IDS, p, [0; 4]);
            let count = st(x, EE_SCREENS_SEPX_TT_COUNT, p, [0; 4]) as u32;
            for list in [TT_UNITS, TT_BUILDINGS, TT_TECHNOLOGIES, TT_HEROES] {
                st(x, EE_SCREENS_SEPX_TT_CLEAR, p, [list, 0, 0, 0]);
            }
            for n in 0..count as i32 {
                let class = st(x, EE_SCREENS_SEPX_TT_CLASS, p, [n, 0, 0, 0]);
                let exists = class >= 0 && st(x, EE_SCREENS_SEPX_TT_CLASS_EXISTS, p, [class, 0, 0, 0]) != 0;
                let list = if !exists {
                    TT_TECHNOLOGIES
                } else if st(x, EE_SCREENS_SEPX_TT_LAND_BUILDING, p, [class, 0, 0, 0]) != 0 {
                    TT_BUILDINGS
                } else if st(x, EE_SCREENS_SEPX_TT_AI_KIND, p, [class, 0, 0, 0]) == AI_KIND_HERO {
                    TT_HEROES
                } else {
                    TT_UNITS
                };
                st(x, EE_SCREENS_SEPX_TT_PUSH, p, [n, list, 0, 0]);
            }
            0
        }
        _ => return None,
    })
}

// ---- the shared maker's control (`SeplMake`): its statements on the record p0, the form p1 and the made control p2
// (`ee_screenscpp_sepx`); the rectangle in f (left, top, right, bottom)
#[cfg(test)]
#[path = "editor_sepl_tests.rs"]
mod tests;
