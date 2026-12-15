//! The damage tables' storage (R5b.2, third round): `gDamageTable` and its two difficulty twins
//! (`EETerrainTypeTable::LoadDamageTables`), one row per unit family of `DAMAGE_COLUMNS` attack kinds.
//!
//! The family database and its difficulty variants live alongside the unit classes.
//! Readers borrow their class table or copy the row they need before the next database load.

use crate::combat::{damage_row, EeCombatDamageRowIn, DAMAGE_COLUMNS};

/// The base table (`gDamageTable`).
pub const EE_COMBAT_DAMAGE_BASE: u32 = 0;
/// The first difficulty twin (`gDamageTableScaled1`).
pub const EE_COMBAT_DAMAGE_SCALED1: u32 = 1;
/// The second difficulty twin (`gDamageTableScaled2`).
pub const EE_COMBAT_DAMAGE_SCALED2: u32 = 2;

type Row = [f32; DAMAGE_COLUMNS];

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
            out.tables[0].push(row.base);
            out.tables[1].push(row.scaled1);
            out.tables[2].push(row.scaled2);
        }
        out
    }

    pub fn rows(&self) -> usize {
        self.tables[0].len()
    }

    /// The row of a table, `None` out of range.
    pub fn row(&self, table: u32, row: usize) -> Option<&[f32; DAMAGE_COLUMNS]> {
        self.tables.get(table as usize)?.get(row)
    }

    /// `gDamageTable[row][column]`; 0 for an index out of the table (where the C++ read past its arrays).
    pub fn factor(&self, row: i32, column: i32) -> f32 {
        if row < 0 || column < 0 || column as usize >= DAMAGE_COLUMNS {
            return 0.0;
        }
        self.row(EE_COMBAT_DAMAGE_BASE, row as usize).map_or(0.0, |r| r[column as usize])
    }
}

/// TEST ONLY: CBDT, a record per row (its input and its three rows; `EECombatCapture`'s bytes), while the capture is
/// on (was EETerrainTypeTable::LoadDamageTables', the game's leaves round 2).
fn capture(
    owner: &crate::app::capture::Recording,
    t: &DamageTables,
    rows: &[[i32; DAMAGE_COLUMNS]],
    scale: f32,
    twin1: f32,
    twin2: f32,
) {
    if !owner.active() {
        return;
    }
    for (r, percent) in rows.iter().enumerate() {
        let mut rec = crate::app::capture_record::Payload::default();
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
        owner.commit(u32::from_le_bytes(*b"CBDT"), &rec.0);
    }
}

/// Build and capture before taking the world lock. Capture may call the game.
pub fn prepare_damage_tables(
    owner: &crate::app::capture::Recording,
    rows: &[[i32; DAMAGE_COLUMNS]],
    scale: f32,
    twin1: f32,
    twin2: f32,
) -> DamageTables {
    let tables = DamageTables::build(rows, scale, twin1, twin2);
    capture(owner, &tables, rows, scale, twin1, twin2);
    tables
}

impl DamageTables {
    pub fn apply_in(self, world: &mut crate::World) -> Self {
        std::mem::replace(&mut world.unit_classes_mut().damage, self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_data_survives_class_allocation_without_leaking_to_other_worlds() {
        let mut w = crate::World::new();
        let classes = w.unit_classes_mut();
        classes.damage = DamageTables::build(&rows(), 0.01, 0.5, 2.0);
        classes.assign_slots(12);
        assert_eq!(classes.damage_factor(1, 0), 1.);
        classes.clear();
        assert_eq!(classes.damage_factor(1, 0), 1.);
        assert_eq!(crate::World::new().unit_classes().damage_factor(1, 0), 0.);
    }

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
        let owner = crate::app::capture::Recording::default();
        let tables = prepare_damage_tables(&owner, &rows, 0.01, 0.5, 2.0);
        assert_eq!(tables.rows(), 3);
        let mut world = crate::World::new();
        tables.apply_in(&mut world);
        assert_eq!(world.unit_classes().damage.rows(), 3);
        let row = world.unit_classes().damage.row(EE_COMBAT_DAMAGE_SCALED2, 1).copied().expect("row in range");
        assert_eq!(row[5], 2.0 * (rows[1][5] as f32 * 0.01));
        assert_eq!(world.unit_classes().damage_factor(2, 7), rows[2][7] as f32 * 0.01);
        assert!(world.unit_classes().damage.row(0, 3).is_none());
        prepare_damage_tables(&owner, &rows[..1], 0.01, 0.5, 2.0).apply_in(&mut world);
        assert_eq!(world.unit_classes().damage.rows(), 1);
        assert_eq!(row[5], 2.0 * (rows[1][5] as f32 * 0.01));
        assert!(world.unit_classes().damage.row(EE_COMBAT_DAMAGE_SCALED2, 1).is_none());
        DamageTables::default().apply_in(&mut world);
        assert_eq!(world.unit_classes().damage.rows(), 0);
        assert_eq!(world.unit_classes().damage_factor(2, 7), 0.0);
    }
}
