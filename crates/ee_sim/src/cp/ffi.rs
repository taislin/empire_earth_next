//! The C ABI of the computer player's Rust (`rust/sim/cp.h`).

// `c_ulong` is 32 bits on Windows and 64 elsewhere: the casts to the 32-bit words are needed there
#![allow(clippy::unnecessary_cast)]

use super::influence::{self, EeCpInfluence, EeCpRect};

/// The last save version whose computer players hold the deleted C++ managers' blocks in the original's layout.
pub const EE_CP_LEGACY_LAST_VERSION: u32 = 250;

// ---- the influence table (cp::influence; ee/EEInfluenceTable.h is its shim)

/// `GetEnemyValue` (`sum` false: region (r.left, r.top)) or `SumEnemyValue` (`sum`: the regions of `r`, the start
/// corner clipped at 0): the values of the players `player` is at war with in `world` (player 0 only if
/// `with_first`).
pub fn influence_enemies(
    t: &EeCpInfluence,
    world: &crate::world::WorldView<'_>,
    player: u32,
    r: EeCpRect,
    with_first: bool,
    sum: bool,
) -> i32 {
    let Some(enemies) = influence::world_enemies(world, player, t.players(), with_first) else {
        return 0;
    };
    (if sum { t.sum_enemy_value(&enemies, r) } else { t.enemy_value(&enemies, r.left, r.top) }) as i32
}
