//! A player's civilization's purchases (`EECivilization`, `Empire Earth/EECivilization.cpp`): the costs, whether a
//! list of upgrades is affordable, and the order a loaded civilization's upgrades are applied in. The C++ class keeps
//! its members (the purchased and deferred upgrade vectors, the points, the name) and its save format; the upgrades
//! apply through `EECivilizationManager::ApplyUpgrade` (the callback), which is Rust's `civ_apply` behind the C++'s
//! capture hooks.
use super::civ::{CivTables, EeTechCivLevel, EeTechCivUpgrade, UpgradeInfo, LEVEL_BITS, LEVEL_MASK};

/// The attribute index of the upgrades a loaded civilization applies last (`ApplyDeferred`) and the world takes from
/// player 0 (`ApplyLevel21ToWorld`): the population limit's.
pub const EE_TECH_CIV_DEFERRED_INDEX: u32 = 0x15;

/// `GetBaseCost`: the level's bonus (`LookupLevel`'s second output, as the original passed it) times 100, rounded as
/// `UMFloatToLong`; 0 for an unknown category.
pub fn base_cost(level: Option<EeTechCivLevel>) -> i32 {
    level.map_or(0, |l| ee_base::math::um::lrintf(l.mBonus * 100.0) as i32)
}

/// `CanAfford`'s cost: the base plus the category's step for each upgrade of its category in `list`.
pub fn upgrade_cost(base: i32, step: i32, list: &[EeTechCivUpgrade], upgrade: EeTechCivUpgrade) -> u32 {
    let count = list.iter().filter(|&&u| u >> LEVEL_BITS == upgrade >> LEVEL_BITS).count() as i32;
    base.wrapping_add(step.wrapping_mul(count)) as u32
}

fn cost_now(info: Option<UpgradeInfo>, list: &[EeTechCivUpgrade], upgrade: EeTechCivUpgrade) -> u32 {
    let Some(info) = info else { return 0 };
    upgrade_cost(base_cost(Some(info.level)), info.step, list, upgrade)
}

/// `CanAffordAll`: each of `upgrades` affordable in turn (each one bought adds to the list the next is counted
/// against); always with custom civilizations off. `cost` answers an upgrade's cost against a list.
pub fn can_afford_all(
    purchased: &[EeTechCivUpgrade],
    upgrades: &[EeTechCivUpgrade],
    available: u32,
    allow_custom: bool,
    cost: impl Fn(&[EeTechCivUpgrade], EeTechCivUpgrade) -> u32,
) -> bool {
    let mut list = purchased.to_vec();
    for &u in upgrades {
        if !(cost(&list, u) <= available || !allow_custom) {
            return false;
        }
        list.push(u);
    }
    true
}

/// `Reapply`: applies the purchased upgrades in order until one fails, deferring those of the deferred index;
/// returns whether every applied one succeeded and the deferred ones.
pub fn reapply(purchased: &[EeTechCivUpgrade], mut apply: impl FnMut(EeTechCivUpgrade) -> bool) -> (bool, Vec<u32>) {
    let mut deferred = Vec::new();
    let mut applied = true;
    for &u in purchased {
        if !applied {
            break;
        }
        if u & LEVEL_MASK == EE_TECH_CIV_DEFERRED_INDEX {
            deferred.push(u);
        } else {
            applied = apply(u);
        }
    }
    (applied, deferred)
}

/// `ApplyDeferred`: applies the upgrades in order until one fails; whether all did.
pub fn apply_all(upgrades: &[EeTechCivUpgrade], mut apply: impl FnMut(EeTechCivUpgrade) -> bool) -> bool {
    upgrades.iter().all(|&u| apply(u))
}

/// Pricing and purchases belong to the same World, including staged players.
/// Release the read guard before querying lobby options or applying effects.
pub struct UpgradeBudget {
    tables: std::sync::Arc<CivTables>,
    available: u32,
    purchased: Vec<u32>,
}

struct BudgetQuery;

impl crate::units::player::PlayerQuery for BudgetQuery {
    type Output = Option<UpgradeBudget>;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        UpgradeBudget::snapshot_in(world, player)
    }
}

impl UpgradeBudget {
    pub fn snapshot_in(world: &crate::World, player: u64) -> Option<Self> {
        if player == 0 {
            return None;
        }
        let civ = &world.player_by_handle(player)?.civilization;
        Some(UpgradeBudget {
            tables: world.tech().civ.clone(),
            available: civ.mAvailablePoints,
            purchased: civ.mPurchasedUpgrades.as_slice().to_vec(),
        })
    }

    pub fn snapshot(player: u64) -> Option<Self> {
        use crate::units::player::PlayerQuery;
        if player == 0 {
            return None;
        }
        BudgetQuery.query(player)
    }

    pub fn affords_all(&self, upgrades: &[EeTechCivUpgrade], allow_custom: bool) -> bool {
        ee_tech_civ_can_afford_all(&self.tables, &self.purchased, upgrades, self.available, allow_custom)
    }

    pub fn quote(&self, upgrade: u32, allow: bool) -> (bool, u32) {
        let mut cost = 0;
        let affordable =
            ee_tech_civ_can_afford(&self.tables, upgrade, &self.purchased, self.available, allow, Some(&mut cost));
        (affordable, cost)
    }

    pub fn commit(&self, civ: &mut crate::units::player_civ::EeGameCivFields, upgrade: u32, cost: u32) -> bool {
        if civ.mAvailablePoints != self.available || civ.mPurchasedUpgrades.as_slice() != self.purchased {
            return false;
        }
        civ.mAvailablePoints = self.available.wrapping_sub(cost);
        civ.mPurchasedUpgrades.push(upgrade);
        true
    }
}

/// `CanAfford`: `upgrade`'s cost against `list` into `out_cost` (when `Some`); whether it is affordable (always with
/// custom civilizations off).
pub(super) fn ee_tech_civ_can_afford(
    tables: &CivTables,
    upgrade: EeTechCivUpgrade,
    list: &[EeTechCivUpgrade],
    available: u32,
    allow_custom: bool,
    out_cost: Option<&mut u32>,
) -> bool {
    let cost = cost_now(tables.upgrade_info(upgrade >> LEVEL_BITS, upgrade & LEVEL_MASK), list, upgrade);
    if let Some(out) = out_cost {
        *out = cost;
    }
    cost <= available || !allow_custom
}

/// `GetBaseCost`.
pub fn ee_tech_civ_base_cost(tables: &CivTables, upgrade: EeTechCivUpgrade) -> i32 {
    base_cost(tables.upgrade_info(upgrade >> LEVEL_BITS, upgrade & LEVEL_MASK).map(|u| u.level))
}

/// [`can_afford_all`] with the loaded tables.
pub(super) fn ee_tech_civ_can_afford_all(
    tables: &CivTables,
    purchased: &[EeTechCivUpgrade],
    upgrades: &[EeTechCivUpgrade],
    available: u32,
    allow_custom: bool,
) -> bool {
    if upgrades.is_empty() {
        return true;
    }
    can_afford_all(purchased, upgrades, available, allow_custom, |list, u| {
        cost_now(tables.upgrade_info(u >> LEVEL_BITS, u & LEVEL_MASK), list, u)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn up(category: u32, index: u32) -> u32 {
        category << LEVEL_BITS | index
    }

    #[test]
    fn costs_round_the_bonus_and_count_the_category() {
        assert_eq!(base_cost(None), 0);
        assert_eq!(base_cost(Some(EeTechCivLevel { mValue: 9.0, mBonus: 0.125 })), 12); // 12.5 to even
        assert_eq!(base_cost(Some(EeTechCivLevel { mValue: 0.0, mBonus: 0.25 })), 25);
        let list = [up(2, 1), up(3, 4), up(2, 7)];
        assert_eq!(upgrade_cost(10, 5, &list, up(2, 9)), 20);
        assert_eq!(upgrade_cost(10, 5, &list, up(4, 1)), 10);
        assert_eq!(upgrade_cost(-30, 5, &[], up(4, 1)), -30_i32 as u32);
    }

    #[test]
    fn a_list_is_affordable_in_turn() {
        let cost = |l: &[u32], u: u32| upgrade_cost(10, 10, l, u);
        // 10, then 20 in the same category: 30 in all
        assert!(can_afford_all(&[], &[up(1, 1), up(1, 2)], 20, true, cost));
        assert!(!can_afford_all(&[], &[up(1, 1), up(1, 2)], 19, true, cost));
        assert!(!can_afford_all(&[up(1, 5)], &[up(1, 1)], 19, true, cost));
        assert!(can_afford_all(&[up(1, 5)], &[up(1, 1)], 0, false, cost));
        assert!(can_afford_all(&[], &[], 0, true, cost));
    }

    #[test]
    fn reapply_defers_the_population_limit_and_stops_at_a_failure() {
        let list = [up(1, 1), up(2, 0x15), up(3, 2), up(4, 0x15), up(5, 3)];
        let mut seen = Vec::new();
        let (ok, deferred) = reapply(&list, |u| {
            seen.push(u);
            u != up(3, 2)
        });
        assert!(!ok);
        assert_eq!(seen, vec![up(1, 1), up(3, 2)]);
        assert_eq!(deferred, vec![up(2, 0x15)]);
        let (ok, deferred) = reapply(&list, |_| true);
        assert!(ok && deferred == vec![up(2, 0x15), up(4, 0x15)]);
        let mut n = 0;
        assert!(!apply_all(&[1, 2, 3], |u| {
            n += 1;
            u != 2
        }));
        assert_eq!(n, 2);
    }
}
