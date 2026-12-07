//! The C ABI of the computer player's Rust (`rust/sim/cp.h`).

// `c_ulong` is 32 bits on Windows and 64 elsewhere: the casts to the 32-bit words are needed there
#![allow(clippy::unnecessary_cast)]

use super::influence::{self, EeCpInfluence, EeCpRect};

/// The last save version whose computer players hold the deleted C++ managers' blocks in the original's layout.
pub const EE_CP_LEGACY_LAST_VERSION: u32 = 250;

// ---- the influence table (cp::influence; ee/EEInfluenceTable.h is its shim)

/// `EEInfluenceTable(map, players)`: the table over a map of `map_size` tiles a side in regions of `region_size`.
pub fn ee_cp_influence_new(map_size: u32, region_size: i32, players: u32) -> *mut EeCpInfluence {
    Box::into_raw(Box::new(EeCpInfluence::new(map_size, region_size, players)))
}

/// `~EEInfluenceTable`.
///
/// # Safety
/// `t` is null or a table of [`ee_cp_influence_new`], not used after.
pub unsafe fn ee_cp_influence_free(t: *mut EeCpInfluence) {
    if !t.is_null() {
        drop(Box::from_raw(t));
    }
}

/// `AddUnit` (`add`) or `RemoveUnit`: the unit's class influence for its owner at tile (x, y).
pub fn ee_cp_influence_unit(t: &mut EeCpInfluence, add: bool, unit: u64, x: i32, y: i32) {
    if let Some((player, value)) = influence::unit_influence(unit) {
        if add {
            t.add(player, value, x, y);
        } else {
            t.remove(player, value, x, y);
        }
    }
}

/// `GetEnemyValue` (`sum` false: region (r.left, r.top)) or `SumEnemyValue` (`sum`: the regions of `r`, the start
/// corner clipped at 0): the values of the players `player` is at war with in `world` (player 0 only if
/// `with_first`).
pub fn influence_enemies(t: &EeCpInfluence, world: u64, player: u32, r: EeCpRect, with_first: bool, sum: bool) -> i32 {
    let Some(enemies) = influence::world_enemies(world, player, t.players(), with_first) else {
        return 0;
    };
    (if sum { t.sum_enemy_value(&enemies, r) } else { t.enemy_value(&enemies, r.left, r.top) }) as i32
}
