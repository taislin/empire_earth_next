//! Player-owned upgrades and class queries. The world owns the backing
//! classes and upgrades, including staged players during a reload.

use crate::units::player::EeUnitsPlayerIo;
use crate::units::player_save::EeUnitsPlayerSaveIo;

/// The number of slots (the vector's `size()`).
pub fn slots(player: u64) -> usize {
    crate::units::player::with_player(player, |p| p.objects.upgrades.len()).unwrap_or(0)
}

/// `mUnitClassUpgrades[i]`, or zero for a missing slot.
pub fn at(player: u64, i: usize) -> u64 {
    crate::units::player::with_player(player, |p| p.objects.upgrades.get(i).copied().unwrap_or(0)).unwrap_or(0)
}

/// `mUnitClassUpgrades.resize(n)`: the first entries kept, the new ones null (`Reset`).
pub fn resize(player: u64, n: usize) {
    crate::units::player::with_player_mut(player, |p| p.objects.upgrades.resize(n, 0));
}

/// `mUnitClassUpgrades.clear()` (the upgrades themselves deleted before).
pub fn clear(player: u64) {
    crate::units::player::with_player_mut(player, |p| p.objects.upgrades.clear());
}

/// The player's upgrade of unit class `class` (`GetUpgrade`; 0 past the vector or for none): EETechTree.cpp's
/// `TkUpgrade`.
pub fn upgrade(player: u64, class: i64) -> u64 {
    usize::try_from(class).map_or(0, |c| at(player, c))
}

/// `EEUnitClassCount()`: number of slots in `World`'s unit-class table.
fn class_count() -> usize {
    crate::world::unit_class::class_table_len()
}

/// The body host's statement `op` of player `p` (EEPlayer.cpp `ee_units_player_body_host`).
pub fn body(op: i32, p: u64, b: i64) -> Option<i64> {
    if !crate::world::game_hooks::is_installed() {
        return None;
    }
    use crate::units::player_body::{
        EE_UNITS_PLAYER_BODY_CLASS_STATS, EE_UNITS_PLAYER_BODY_UPGRADES_CLEAR, EE_UNITS_PLAYER_BODY_UPGRADES_RESIZE,
    };
    use crate::units::player_rest::{EE_UNITS_PLAYER_BODY_UPGRADE_AT, EE_UNITS_PLAYER_BODY_UPGRADE_SLOTS};
    Some(match op {
        EE_UNITS_PLAYER_BODY_UPGRADE_SLOTS => slots(p) as i64,
        EE_UNITS_PLAYER_BODY_UPGRADE_AT => at(p, b as usize) as i64,
        EE_UNITS_PLAYER_BODY_UPGRADES_RESIZE => {
            resize(p, b as usize);
            0
        }
        EE_UNITS_PLAYER_BODY_UPGRADES_CLEAR => {
            clear(p);
            0
        }
        // the class's upgrade, none past the classes (EEPlayer.cpp's EEPlayerClassStats)
        EE_UNITS_PLAYER_BODY_CLASS_STATS => {
            let class = b as u32 as usize;
            if class < class_count() {
                at(p, class) as i64
            } else {
                0
            }
        }
        _ => return None,
    })
}

/// One class or upgrade read. The class slot and an upgrade's linked class may
/// differ during reload, so each query follows the same link as its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Query {
    Class,
    Level,
    Improvement,
    Cost,
    Values,
    UpgradeType,
    Pay,
    Produce,
    UnitNode,
}

/// Only copied values leave the world. Payment, production and table reads can
/// then run without lending a player or unit to external code.
#[derive(Debug, PartialEq)]
pub(crate) enum Reply {
    Answer(i64),
    Node { tree: Option<crate::ids::TechTreeId>, technology: i32 },
    Factors { table: usize, index: usize, found: bool },
    Payment { class: u64, improvement: i32 },
    Production { class: u64, complex: u64, made: u64 },
}

impl Query {
    pub(crate) fn decode(code: i32) -> Option<Self> {
        use crate::units::player::*;
        use crate::units::player_units::{
            EE_UNITS_PLAYER_PRODUCE, EE_UNITS_PLAYER_UNIT_NODE, EE_UNITS_PLAYER_UPGRADE_TYPE,
            EE_UNITS_PLAYER_UPGRADE_VALUES,
        };
        Some(match code {
            EE_UNITS_PLAYER_CLASS => Self::Class,
            EE_UNITS_PLAYER_LEVEL => Self::Level,
            EE_UNITS_PLAYER_IMPROVEMENT => Self::Improvement,
            EE_UNITS_PLAYER_IMPROVEMENT_COST => Self::Cost,
            EE_UNITS_PLAYER_UPGRADE_VALUES => Self::Values,
            EE_UNITS_PLAYER_UPGRADE_TYPE => Self::UpgradeType,
            EE_UNITS_PLAYER_PAY_IMPROVEMENT => Self::Pay,
            EE_UNITS_PLAYER_PRODUCE => Self::Produce,
            EE_UNITS_PLAYER_UNIT_NODE => Self::UnitNode,
            _ => return None,
        })
    }

    pub(crate) fn read(self, world: &crate::World, player: u64, io: &mut EeUnitsPlayerIo) -> Option<Reply> {
        use Reply::Answer;
        let slot = io.i[0] as usize;
        let index = io.i[1] as usize;
        if self == Self::UnitNode {
            let unit = crate::units::rec::unit_in(world, io.i[0] as u64)?;
            let owner = world.player_handle(unit.rts.mPlayer?);
            return Some(Reply::Node {
                tree: world.player_by_handle(owner)?.objects.mTechnologies,
                technology: world.class(unit.unit.mUnitClass?)?.fields.mTechnology,
            });
        }
        if self == Self::Produce {
            let unit = crate::units::rec::unit_in(world, io.i[0] as u64)?;
            return Some(Reply::Production {
                class: world.class(unit.unit.mUnitClass?)?.as_handle(),
                complex: world.units().handle_of_opt(unit.unit.mComplexUnit),
                made: world.unit_classes().handle_at(index).unwrap_or(0),
            });
        }
        let upgrades = || world.player_by_handle(player)?.objects.upgrades.get(slot).copied();
        if self == Self::UpgradeType {
            let Some(handle) = upgrades() else { return Some(Answer(-2)) };
            let class = world.upgrade(handle).and_then(|up| up.class_id()).and_then(|id| world.class(id));
            return Some(Answer(class.map_or(-1, |c| c.fields.mUnitType as i64)));
        }
        let class = u16::try_from(slot).ok().and_then(|id| world.class(crate::ids::ClassId::new(id)));
        if self == Self::Pay {
            return Some(Reply::Payment { class: class.map_or(0, |c| c.as_handle()), improvement: index as i32 });
        }
        let Some(class) = class else {
            if self == Self::Improvement {
                io.f = [0.0; 2];
            }
            return Some(Answer(0));
        };
        let table = class.links.mImprovements.raw();
        if self == Self::Class {
            const TYPE_TELEPORTER: u32 = 0x313;
            const AI_KIND_HERO: u32 = 0x1b;
            let f = &class.fields;
            io.i = [
                f.mTechnology as i64,
                f.mWeight as i64,
                f.mWeight as i64,
                i64::from(f.mUnitType == TYPE_TELEPORTER),
                i64::from(f.mAIKind == AI_KIND_HERO),
                i64::from(table != 0),
                0,
                0,
            ];
            return Some(Answer(1));
        }
        let upgrade = upgrades().and_then(|h| world.upgrade(h));
        let Some(up) = upgrade else {
            return Some(if self == Self::Improvement {
                Reply::Factors { table, index, found: false }
            } else {
                Answer(0)
            });
        };
        let level = up.levels.get(index).copied().unwrap_or(0) as i64;
        let cost = || crate::units::improve::cost(index as i32) as i64;
        Some(match self {
            Self::Values => {
                io.i[..4].copy_from_slice(&[
                    class.fields.mFlightTime as i64,
                    up.fields.mFlightTime as i64,
                    up.fields.mPower as i64,
                    up.fields.mMaxHitPoints as i64,
                ]);
                Answer(1)
            }
            Self::Level => {
                io.i[0] = level;
                Answer(1)
            }
            Self::Cost => Answer(cost()),
            Self::Improvement => {
                let can = up.class_id().and_then(|id| world.class(id)).is_some_and(|linked| {
                    crate::units::improve::ee_units_improve_can_upgrade_class(&linked.fields, index as i32)
                });
                io.i[..4].copy_from_slice(&[i64::from(can), cost(), up.total_cost as i64, level]);
                Reply::Factors { table, index, found: true }
            }
            _ => unreachable!(),
        })
    }
}

/// Repair (12) has no step. A class without a player upgrade still supplies
/// its table factors but does not return a level or point limit.
pub(crate) fn factors(
    io: &mut EeUnitsPlayerIo,
    index: usize,
    table: Option<&ee_data::tables::EeDataUpgradeFields>,
    points: Option<i64>,
) -> i64 {
    io.f = table
        .and_then(|t| t.mFactors.get(index))
        .map_or([0.0; 2], |f| [if index == 12 { 0.0 } else { f.mOffset }, f.mScale]);
    if let Some(limit) = points {
        io.i[4] = table.map_or(0, |t| t.mMaxLevel as i64);
        io.i[5] = limit;
        1
    } else {
        0
    }
}

/// The save host's statement `op` (EEPlayer.cpp `EEPlayerSaveOperation`; `index` its index).
pub fn save(op: i32, p: u64, index: u32, io: &mut EeUnitsPlayerSaveIo) -> Option<i32> {
    if !crate::world::game_hooks::is_installed() {
        return None;
    }
    use crate::units::player_save::{EE_UNITS_PLAYER_SAVE_UPGRADE_PRESENT, EE_UNITS_PLAYER_SAVE_UPGRADE_SLOTS};
    use crate::units::player_save_split::EE_UNITS_PLAYER_SAVE_X_UPGRADE_PRESENT;
    if p == 0 {
        return None;
    }
    Some(match op {
        EE_UNITS_PLAYER_SAVE_UPGRADE_SLOTS => {
            io.i = slots(p) as i64;
            0
        }
        EE_UNITS_PLAYER_SAVE_UPGRADE_PRESENT => i32::from(at(p, index as usize) != 0),
        EE_UNITS_PLAYER_SAVE_X_UPGRADE_PRESENT => {
            let i = io.i as u32 as usize;
            i32::from(i < class_count() && at(p, i) != 0)
        }
        _ => return None,
    })
}

/// Resolve a unit, class and player together. The reload's explicit player
/// can be staged alongside a different player occupying its numbered slot.
fn class_upgrade_in(world: &crate::World, unit: u64, player: u64, launcher: bool) -> Option<u64> {
    let u = crate::units::rec::unit_in(world, unit)?;
    let class = if launcher { u.complex.mLauncherClass } else { u.unit.mUnitClass }?;
    let ty = world.class(class)?.fields.mUnitType as usize;
    let owner = if player == 0 { crate::units::rec::player_handle_in(world, u.rts.mPlayer) } else { player };
    Some(world.player_by_handle(owner).and_then(|p| p.objects.upgrades.get(ty)).copied().unwrap_or(0))
}

fn unit_upgrade(unit: u64, launcher: bool) -> Option<u64> {
    crate::world::game_hooks::with_world(|world| class_upgrade_in(world, unit, 0, launcher))
}

/// The unit host's statement `op` on unit `unit` (EEUnit.cpp `ee_units_eum_host`): the upgrade's maximum hit points
/// (`a` the other unit), the unit's stats set to its player's upgrade (`a` the player `Init` just gave it).
pub fn eum(op: i32, unit: u64, a: u64) -> Option<i64> {
    use crate::units::eu_more::{EE_UNITS_EUM_SET_STATS, EE_UNITS_EUM_UPGRADE_MAX_HIT_POINTS};
    match op {
        EE_UNITS_EUM_UPGRADE_MAX_HIT_POINTS => {
            let upgrade = unit_upgrade(a, false)?;
            crate::units::rec::with_stats(upgrade, |s| s.upgrade().fields.mMaxHitPoints as i64)
        }
        EE_UNITS_EUM_SET_STATS => {
            // the upgrade of the player object `Init` was given (the original's `mPlayer`, a pointer), not of the
            // unit's player id: while a reload loads its game state (`ReloadSavedGame`: the save loaded, then the
            // old world cleared), the id's world slot still holds the old world's player, whose upgrades the clear
            // frees (the scenario editor's Return to Editor read a freed upgrade's model)
            crate::world::game_hooks::with_world_mut(|world| {
                let upgrade = class_upgrade_in(world, unit, a, false)?;
                crate::units::rec::unit_mut_in(world, unit)?.unit.mStats = crate::ids::StatsHandle::from_u64(upgrade);
                Some(0)
            })
        }
        _ => None,
    }
}

/// The shots' host statement `op` on complex unit `unit` (EEUnitClassShots.cpp `ee_units_ucs_host`): f0 = its
/// player's upgrade of its launcher class's `mLaunchSpeed`.
pub fn ucs(op: i32, unit: u64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::ucs_shots::{EE_UNITS_UCS_LAUNCH_SPEED, EE_UNITS_UCS_UPGRADE_LAUNCH_SPEED};
    if op != EE_UNITS_UCS_LAUNCH_SPEED && op != EE_UNITS_UCS_UPGRADE_LAUNCH_SPEED {
        return None;
    }
    let upgrade = unit_upgrade(unit, true)?;
    f[0] = crate::units::rec::with_stats(upgrade, |s| s.upgrade().fields.mLaunchSpeed)?;
    Some(0)
}

#[cfg(test)]
#[path = "player_upgrades_tests.rs"]
mod tests;
