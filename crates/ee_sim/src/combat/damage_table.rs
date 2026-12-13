//! The damage tables' storage (R5b.2, third round): `gDamageTable` and its two difficulty twins
//! (`EETerrainTypeTable::LoadDamageTables`), one row per unit family of `DAMAGE_COLUMNS` attack kinds.
//!
//! The rows are boxed and never move until the next load or clear, so the C++ can keep `gDamageTable` as an array of
//! row pointers into this storage (`ee_combat_damage_table_row`); `ee_combat_damage_factor` is the checked accessor.
//! The tables are written only while the database loads, before any reader runs.

use crate::combat::{damage_row, EeCombatDamageRowIn, DAMAGE_COLUMNS};

/// The base table (`gDamageTable`).
pub const EE_COMBAT_DAMAGE_BASE: u32 = 0;
/// The first difficulty twin (`gDamageTableScaled1`).
pub const EE_COMBAT_DAMAGE_SCALED1: u32 = 1;
/// The second difficulty twin (`gDamageTableScaled2`).
pub const EE_COMBAT_DAMAGE_SCALED2: u32 = 2;

type Row = Box<[f32; DAMAGE_COLUMNS]>;

/// The three tables, row by row.
#[derive(Debug, Default)]
pub struct DamageTables {
    tables: [Vec<Row>; 3],
}

impl DamageTables {
    /// The tables of `rows` percentage rows (each through `damage_row`).
    pub fn build(rows: &[[i32; DAMAGE_COLUMNS]], scale: f32, twin1: f32, twin2: f32) -> DamageTables {
        let mut out = DamageTables::default();
        for percent in rows {
            let row = damage_row(&EeCombatDamageRowIn { percent: *percent, scale, twin1, twin2 });
            out.tables[0].push(Box::new(row.base));
            out.tables[1].push(Box::new(row.scaled1));
            out.tables[2].push(Box::new(row.scaled2));
        }
        out
    }

    pub fn rows(&self) -> usize {
        self.tables[0].len()
    }

    /// The row of a table, `None` out of range.
    pub fn row(&self, table: u32, row: usize) -> Option<&[f32; DAMAGE_COLUMNS]> {
        self.tables.get(table as usize)?.get(row).map(|r| &**r)
    }

    /// `gDamageTable[row][column]`; 0 for an index out of the table (where the C++ read past its arrays).
    pub fn factor(&self, row: i32, column: i32) -> f32 {
        if row < 0 || column < 0 || column as usize >= DAMAGE_COLUMNS {
            return 0.0;
        }
        self.row(EE_COMBAT_DAMAGE_BASE, row as usize).map_or(0.0, |r| r[column as usize])
    }
}

fn with<T>(f: impl FnOnce(&DamageTables) -> T, none: T) -> T {
    crate::world::game_hooks::with_world(|w| match w.damage_tables.as_ref() {
        Some(t) => f(t),
        None => none,
    })
}

/// TEST ONLY: CBDT, a record per row (its input and its three rows; `EECombatCapture`'s bytes), while the capture is
/// on (was EETerrainTypeTable::LoadDamageTables', the game's leaves round 2).
fn capture(t: &DamageTables, rows: &[[i32; DAMAGE_COLUMNS]], scale: f32, twin1: f32, twin2: f32) {
    if !crate::app::capture_record::active() {
        return;
    }
    for (r, percent) in rows.iter().enumerate() {
        let mut rec = crate::app::capture_record::Record::new(u32::from_le_bytes(*b"CBDT"));
        for v in percent {
            rec.i32(*v);
        }
        for v in [scale, twin1, twin2] {
            rec.f32(v);
        }
        for table in [EE_COMBAT_DAMAGE_BASE, EE_COMBAT_DAMAGE_SCALED1, EE_COMBAT_DAMAGE_SCALED2] {
            for v in t.row(table, r).into_iter().flatten() {
                rec.f32(*v);
            }
        }
        rec.commit();
    }
}

/// [`load_damage_table`] operating directly on `w`.
pub fn load_damage_table_in(
    w: &mut crate::World,
    rows: &[[i32; DAMAGE_COLUMNS]],
    scale: f32,
    twin1: f32,
    twin2: f32,
) -> u32 {
    let tables = DamageTables::build(rows, scale, twin1, twin2);
    capture(&tables, rows, scale, twin1, twin2);
    let n = tables.rows() as u32;
    w.damage_tables = Some(tables);
    n
}

/// Loads the tables from `rows` of percentages (replacing any loaded ones); returns the row count.
pub fn load_damage_table(rows: &[[i32; DAMAGE_COLUMNS]], scale: f32, twin1: f32, twin2: f32) -> u32 {
    let tables = DamageTables::build(rows, scale, twin1, twin2);
    capture(&tables, rows, scale, twin1, twin2);
    let n = tables.rows() as u32;
    crate::world::game_hooks::with_world_mut(|w| {
        w.damage_tables = Some(tables);
    });
    n
}

/// [`ee_combat_damage_table_clear`] operating directly on `w`.
pub fn clear_in(w: &mut crate::World) {
    w.damage_tables = None;
}

/// Frees the tables (`ClearDamageTables`). Every row pointer handed out before is invalid afterwards.
pub fn ee_combat_damage_table_clear() {
    crate::world::game_hooks::with_world_mut(clear_in);
}

/// [`ee_combat_damage_table_rows`] operating directly on `w`.
pub fn rows_in(w: &crate::World) -> u32 {
    w.damage_tables.as_ref().map_or(0, |t| t.rows() as u32)
}

/// The loaded row count (0 when none).
pub fn ee_combat_damage_table_rows() -> u32 {
    with(|t| t.rows() as u32, 0)
}

/// [`damage_table_row`] operating directly on `w`.
pub fn damage_table_row_in(w: &crate::World, table: u32, row: u32) -> Option<[f32; DAMAGE_COLUMNS]> {
    w.damage_tables.as_ref()?.row(table, row as usize).copied()
}

/// Row `row` of table `table` (`EE_COMBAT_DAMAGE_*`): `DAMAGE_COLUMNS` floats, `None` out of range.
pub fn damage_table_row(table: u32, row: u32) -> Option<[f32; DAMAGE_COLUMNS]> {
    with(|t| t.row(table, row as usize).copied(), None)
}

/// [`ee_combat_damage_factor`] operating directly on `w`.
pub fn damage_factor_in(w: &crate::World, row: i32, column: i32) -> f32 {
    w.damage_tables.as_ref().map_or(0.0, |t| t.factor(row, column))
}

/// `gDamageTable[row][column]` (the base table): 0 out of range or before a load.
pub fn ee_combat_damage_factor(row: i32, column: i32) -> f32 {
    with(|t| t.factor(row, column), 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<[i32; DAMAGE_COLUMNS]> {
        (0..3).map(|r| std::array::from_fn(|c| (r * 100 + c as i32) % 250)).collect()
    }

    #[test]
    fn build_matches_damage_row() {
        let t = DamageTables::build(&rows(), 0.01, 0.75, 1.25);
        assert_eq!(t.rows(), 3);
        for (r, percent) in rows().iter().enumerate() {
            let want = damage_row(&EeCombatDamageRowIn { percent: *percent, scale: 0.01, twin1: 0.75, twin2: 1.25 });
            assert_eq!(t.row(EE_COMBAT_DAMAGE_BASE, r).unwrap(), &want.base);
            assert_eq!(t.row(EE_COMBAT_DAMAGE_SCALED1, r).unwrap(), &want.scaled1);
            assert_eq!(t.row(EE_COMBAT_DAMAGE_SCALED2, r).unwrap(), &want.scaled2);
            for c in 0..DAMAGE_COLUMNS {
                assert_eq!(t.factor(r as i32, c as i32).to_bits(), want.base[c].to_bits());
            }
        }
    }

    #[test]
    fn factor_out_of_range_is_zero() {
        let t = DamageTables::build(&rows(), 0.01, 1.0, 1.0);
        assert_eq!(t.factor(-1, 0), 0.0);
        assert_eq!(t.factor(0, -1), 0.0);
        assert_eq!(t.factor(3, 0), 0.0);
        assert_eq!(t.factor(0, DAMAGE_COLUMNS as i32), 0.0);
        assert!(t.row(3, 0).is_none());
    }

    #[test]
    fn the_c_tables_load_hand_out_stable_rows_and_clear() {
        let rows = rows();
        let n = load_damage_table(&rows, 0.01, 0.5, 2.0);
        assert_eq!(n, 3);
        assert_eq!(ee_combat_damage_table_rows(), 3);
        let row = damage_table_row(EE_COMBAT_DAMAGE_SCALED2, 1).expect("row in range");
        assert_eq!(row[5], 2.0 * (rows[1][5] as f32 * 0.01));
        assert_eq!(ee_combat_damage_factor(2, 7), rows[2][7] as f32 * 0.01);
        assert!(damage_table_row(0, 3).is_none());
        ee_combat_damage_table_clear();
        assert_eq!(ee_combat_damage_table_rows(), 0);
        assert_eq!(ee_combat_damage_factor(2, 7), 0.0);
    }
}
