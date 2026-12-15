//! `EEUnitClassImprovement`'s bodies and `EEUnitClassUpgrade`'s saved-game members (the groups lane, round 2; were
//! EEUnitClassImprovement.cpp and EEUnitClassUpgrade.cpp): the constructor's levels, `CopyLevelsTo`, `Reapply`,
//! `Load` and `Save` over the record's levels (`mLevels`, 16 4-byte words, saved as 0x40 raw bytes) and points
//! spent (`mTotalCost`), and the upgrade's `Load` and `Save` (its name, then the levels).

use crate::world::{UnitClass, UnitClassUpgrade};

/// A live improvement record. Only records carrying a save stream can perform I/O.
pub struct Record<'a, File> {
    pub upgrade: &'a mut UnitClassUpgrade,
    pub file: File,
    /// Both classes share the upgrade's world borrow. Level changes must not
    /// re-enter the world when resolving a projectile class.
    pub classes: (Option<&'a UnitClass>, Option<&'a UnitClass>),
}

impl<File> LevelHost for Record<'_, File> {
    fn levels(&self) -> &[i32; LEVELS] {
        &self.upgrade.levels
    }
    fn levels_mut(&mut self) -> &mut [i32; LEVELS] {
        &mut self.upgrade.levels
    }
    fn total(&self) -> i32 {
        self.upgrade.total_cost
    }
    fn set_total(&mut self, v: i32) {
        self.upgrade.total_cost = v;
    }
    fn change_level(&mut self, index: u32, delta: i64) {
        let (cls, proj) = self.classes;
        change_level_with_classes(self.upgrade, cls, proj, index as i32, delta as i32);
    }
}
#[cfg(not(test))]
impl ImprovementHost for Record<'_, crate::units::player_save::SaveCtx> {
    fn read_levels(&mut self, out: &mut [i32; LEVELS]) -> i32 {
        crate::units::save_prim::read_levels(&mut self.file, out)
    }
    fn write_levels(&mut self, levels: &[i32; LEVELS]) -> i32 {
        crate::units::save_prim::write_levels(&mut self.file, levels)
    }
    fn read_long(&mut self, value: &mut i32) -> i32 {
        crate::units::save_prim::SaveIo::read_long(&mut self.file, value)
    }
    fn write_long(&mut self, value: i32) -> i32 {
        crate::units::save_prim::SaveIo::write_long(&mut self.file, value)
    }
    fn name_load(&mut self) -> i32 {
        self.upgrade.name_mut().load(&mut ee_base::fs::CppFile(self.file.as_ptr()))
    }
    fn name_save(&mut self) -> i32 {
        self.upgrade.name().save(&mut ee_base::fs::CppFile(self.file.as_ptr()))
    }
}

pub fn change_level_with_classes(
    upg: &mut UnitClassUpgrade,
    cls: Option<&UnitClass>,
    proj: Option<&UnitClass>,
    imp: i32,
    delta: i32,
) {
    let Some(cls) = cls else { return };
    let imps = ee_data::tables::upgrade_by_addr(cls.links.mImprovements.raw());
    crate::units::improve::ee_units_improve_change_level_records(
        &cls.fields,
        imps.as_ref(),
        &mut upg.fields,
        &cls.fields,
        proj.map(|p| &p.fields),
        &mut upg.levels,
        &mut upg.total_cost,
        imp,
        delta,
    );
}

/// `kImprovementLeadership` (old saves drop it back to level 1)
const LEADERSHIP: usize = 10;
pub const LEVELS: usize = 16;

/// Typed host for `EEUnitClassImprovement` / `EEUnitClassUpgrade` operations.
pub trait LevelHost {
    fn levels(&self) -> &[i32; LEVELS];
    fn levels_mut(&mut self) -> &mut [i32; LEVELS];
    fn total(&self) -> i32;
    fn set_total(&mut self, v: i32);
    fn change_level(&mut self, index: u32, delta: i64);
}

pub trait ImprovementHost: LevelHost {
    fn read_levels(&mut self, out: &mut [i32; LEVELS]) -> i32;
    fn write_levels(&mut self, levels: &[i32; LEVELS]) -> i32;
    fn read_long(&mut self, value: &mut i32) -> i32;
    fn write_long(&mut self, value: i32) -> i32;
    fn name_load(&mut self) -> i32;
    fn name_save(&mut self) -> i32;
}

/// The constructor's: every level 1, no points spent.
pub fn reset(levels: &mut [i32; LEVELS], total: &mut i32) {
    *levels = [1; LEVELS];
    *total = 0;
}

/// `CopyLevelsTo(upgrade, target)`: the host's record (the target) raised one level at a time by each of
/// `source_levels` above 1.
pub fn copy_levels_to<H: LevelHost>(h: &mut H, source_levels: &[i32; LEVELS]) {
    for (i, &lvl) in source_levels.iter().enumerate() {
        let mut j: i32 = 0;
        while j < lvl - 1 {
            h.change_level(i as u32, 1);
            j += 1;
        }
    }
}

/// `Reapply(class, upgrade)`: the points recounted from 0, each raised level back to 1 and raised again at once.
pub fn reapply<H: LevelHost>(h: &mut H) {
    h.set_total(0);
    for i in 0..LEVELS {
        let lvl = h.levels()[i];
        if lvl <= 1 {
            continue;
        }
        let delta = lvl - 1;
        h.levels_mut()[i] = 1;
        h.change_level(i as u32, delta.into());
    }
}

/// `Load(class, upgrade, major, minor, file)`: the levels (an old save's 16 old words after them, its points
/// otherwise, read and cleared), applied to the upgrade's stats; saves up to minor 0xd8 drop leadership to 1. The
/// last read's status.
pub fn load<H: ImprovementHost>(h: &mut H, major: u32, minor: u32) -> i32 {
    let mut old = [0i32; LEVELS];
    let old_save = major == 0 && minor <= 0xd8;
    let result = if old_save && minor > 0x17 && minor <= 0x6a {
        let mut buf = *h.levels();
        h.read_levels(&mut buf);
        *h.levels_mut() = buf;
        h.read_levels(&mut old)
    } else {
        let mut buf = *h.levels();
        let mut first = h.read_levels(&mut buf);
        *h.levels_mut() = buf;
        if !(old_save && minor <= 0xa0) && first == 0 {
            let mut total = h.total();
            first = h.read_long(&mut total);
            h.set_total(total);
            h.set_total(0);
        }
        first
    };
    for i in 0..LEVELS {
        if old_save && i == LEADERSHIP {
            h.levels_mut()[i] = 1;
            continue;
        }
        let level = h.levels()[i];
        if level > 1 {
            h.levels_mut()[i] = 1;
            h.change_level(i as u32, (level - 1).into());
        }
    }
    result
}

/// `Save(major, minor, file)`: the levels, then (written) the points; the first failed write's status.
pub fn save<H: ImprovementHost>(h: &mut H) -> i32 {
    let buf = *h.levels();
    let mut result = h.write_levels(&buf);
    if result == 0 {
        let total = h.total();
        result = h.write_long(total);
    }
    result
}

/// `EEUnitClassUpgrade::Load(major, minor, file)`: the name, then (read) the levels.
pub fn upgrade_load<H: ImprovementHost>(h: &mut H, major: u32, minor: u32) -> i32 {
    let mut result = h.name_load();
    if result == 0 {
        result = load(h, major, minor);
    }
    result
}

/// `EEUnitClassUpgrade::Save(major, minor, file)`: the name, then (written) the levels.
pub fn upgrade_save<H: ImprovementHost>(h: &mut H) -> i32 {
    let mut result = h.name_save();
    if result == 0 {
        result = save(h);
    }
    result
}

#[cfg(test)]
#[path = "improvement_tests.rs"]
mod tests;
