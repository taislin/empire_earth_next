//! Thin wrapper for `within_range` (`EEUGHealUnit::IsInRange`).

use crate::combat::within_range;

/// `EEUGHealUnit::IsInRange`.
pub fn ee_combat_within_range(distance_squared: f32, range: f32) -> i32 {
    within_range(distance_squared, range)
}
