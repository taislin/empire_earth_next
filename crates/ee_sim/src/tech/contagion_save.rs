//! The contagion helpers' and their manager's saved form and checksums (`src/Empire Earth/Calamities/
//! EEContagionHelper.cpp`, `EEContagionManager.cpp`).
//!
//! A helper's numbers are the record [`EeContagionHelperFields`] of the Rust helper (contagion_store.rs). `Load`/`Save`
//! of both classes run over the I/O traits [`HelperIo`] and [`ManagerIo`]: the numbers through the `FSFile` overload the
//! original called ([`ContagionNumber`]), the lists by part.

// the record keeps the C++ member names; c_long/c_ulong are 32 bits on Windows: the casts are needed elsewhere
#![allow(non_snake_case, clippy::unnecessary_cast)]

/// A contagion helper's numbers (`EEContagionHelper` derives from it).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeContagionHelperFields {
    pub mHelperID: i32,
    pub mTimeSinceLastSpread: f32,
    pub mTimeSinceLastUpdate: f32,
}

/// `FSFile::Read(unsigned long&)` into `*value` (a `c_ulong`; the old value in, the read value out): the game's file
/// op codes (`EE_CONTAGION_WORLD_FILE`).
pub const EE_CONTAGION_IO_READ_ULONG: u32 = 0;
/// `FSFile::Read(long&)` into `*value` (a `c_long`).
pub const EE_CONTAGION_IO_READ_LONG: u32 = 1;
/// `FSFile::Read(float&)` into `*value` (an `f32`).
pub const EE_CONTAGION_IO_READ_FLOAT: u32 = 2;
/// `FSFile::Write(const unsigned long&)` of `*value`.
pub const EE_CONTAGION_IO_WRITE_ULONG: u32 = 3;
/// `FSFile::Write(const long&)` of `*value`.
pub const EE_CONTAGION_IO_WRITE_LONG: u32 = 4;
/// `FSFile::Write(const float&)` of `*value`.
pub const EE_CONTAGION_IO_WRITE_FLOAT: u32 = 5;

/// One number read from or written to the saved game (the `FSFile` overload the original called). A read leaves its
/// target as it was when it fails.
#[derive(Debug, PartialEq)]
pub enum ContagionNumber<'a> {
    ReadUlong(&'a mut u32),
    ReadLong(&'a mut i32),
    ReadFloat(&'a mut f32),
    WriteUlong(u32),
    WriteLong(i32),
    WriteFloat(f32),
}

impl ContagionNumber<'_> {
    /// The game's file op code (`EE_CONTAGION_IO_*`).
    pub fn op(&self) -> u32 {
        match self {
            ContagionNumber::ReadUlong(_) => EE_CONTAGION_IO_READ_ULONG,
            ContagionNumber::ReadLong(_) => EE_CONTAGION_IO_READ_LONG,
            ContagionNumber::ReadFloat(_) => EE_CONTAGION_IO_READ_FLOAT,
            ContagionNumber::WriteUlong(_) => EE_CONTAGION_IO_WRITE_ULONG,
            ContagionNumber::WriteLong(_) => EE_CONTAGION_IO_WRITE_LONG,
            ContagionNumber::WriteFloat(_) => EE_CONTAGION_IO_WRITE_FLOAT,
        }
    }
}

/// The saved game's file: a number read or written, the `FSFile` result (0 is `kErrorOK`).
pub trait ContagionFile {
    fn number(&mut self, number: ContagionNumber<'_>) -> i32;
}

/// A helper's file and lists for [`helper_load`] and [`helper_save`].
pub trait HelperIo: ContagionFile {
    /// `mUnitIDs.push_back(id)`.
    fn push_unit_id(&mut self, id: u32);
    /// `mUnits.size()`.
    fn unit_count(&mut self) -> u32;
    /// Held unit `index`'s `mUnitID`.
    fn unit_id(&mut self, index: u32) -> u32;
}

/// The manager's file and lists for [`manager_load`] and [`manager_save`].
pub trait ManagerIo: ContagionFile {
    /// Every helper deleted and the calamity indexes cleared.
    fn clear(&mut self);
    /// A new helper loaded by its own `Load` (its result ignored) and kept with its calamity index.
    fn load_helper(&mut self, calamity_index: u32);
    /// `mHelpers.size()`.
    fn helper_count(&mut self) -> u32;
    /// Helper `index`'s calamity index among the active calamities (None when it has none).
    fn helper_calamity(&mut self, index: u32) -> Option<u32>;
    /// Helper `index`'s own `Save`; its result.
    fn save_helper(&mut self, index: u32) -> i32;
}

fn read_ulong<H: ContagionFile + ?Sized>(h: &mut H, value: &mut u32) -> i32 {
    h.number(ContagionNumber::ReadUlong(value))
}
fn write_ulong<H: ContagionFile + ?Sized>(h: &mut H, value: u32) -> i32 {
    h.number(ContagionNumber::WriteUlong(value))
}

/// Whether a save of this version has no update timer (major 0, minor below 0xe7 = 0.231).
pub fn without_update_timer(major: u32, minor: u32) -> bool {
    major == 0 && minor < 0xe7
}

/// `EEContagionHelper::Load`: the unit count and ids (each read pushed, the loop left at the first error), the
/// helper id, the spread timer and, from 0.231 on, the update timer; the first error.
pub fn helper_load<H: HelperIo>(h: &mut H, f: &mut EeContagionHelperFields, major: u32, minor: u32) -> i32 {
    let mut count: u32 = 0;
    let mut id: u32 = 0;
    let mut result = read_ulong(h, &mut count);
    if result != 0 {
        return result;
    }
    let mut i: u32 = 0;
    while i < count && result == 0 {
        result = read_ulong(h, &mut id);
        h.push_unit_id(id);
        i += 1;
    }
    if result != 0 {
        return result;
    }
    result = h.number(ContagionNumber::ReadLong(&mut f.mHelperID));
    if result != 0 {
        return result;
    }
    result = h.number(ContagionNumber::ReadFloat(&mut f.mTimeSinceLastSpread));
    if result == 0 && !without_update_timer(major, minor) {
        result = h.number(ContagionNumber::ReadFloat(&mut f.mTimeSinceLastUpdate));
    }
    result
}

/// `EEContagionHelper::Save`: the unit count and ids (stopping at the first error), the helper id, both timers.
pub fn helper_save<H: HelperIo>(h: &mut H, f: &EeContagionHelperFields) -> i32 {
    let count = h.unit_count();
    let mut result = write_ulong(h, count);
    if result != 0 {
        return result;
    }
    let mut i: u32 = 0;
    while i < count && result == 0 {
        let id = h.unit_id(i);
        result = write_ulong(h, id);
        i += 1;
    }
    if result != 0 {
        return result;
    }
    result = h.number(ContagionNumber::WriteLong(f.mHelperID));
    if result != 0 {
        return result;
    }
    result = h.number(ContagionNumber::WriteFloat(f.mTimeSinceLastSpread));
    if result == 0 {
        result = h.number(ContagionNumber::WriteFloat(f.mTimeSinceLastUpdate));
    }
    result
}

/// `EEContagionHelper::GetOutOfSynchChecksum`: its units' ids (`unit_ids`, their sum as the C++'s `long`), its
/// calamity's checksum, its id and its spread timer's bits.
pub fn helper_checksum(f: &EeContagionHelperFields, unit_ids: i32, calamity: i32) -> i32 {
    let theChecksum = unit_ids.wrapping_add(calamity);
    f.mHelperID.wrapping_add(f.mTimeSinceLastSpread.to_bits() as i32 as i32).wrapping_add(theChecksum)
}

/// `EEContagionManager::Load`: the helpers deleted, then each helper's calamity index and the helper (read while
/// every read succeeded), then the last helper id when `counter` (0.273 on; `next_id` 0 otherwise); the first error.
pub fn manager_load<H: ManagerIo>(h: &mut H, next_id: &mut i32, counter: bool) -> i32 {
    let mut count: u32 = 0;
    h.clear();
    let mut result = read_ulong(h, &mut count);
    if result == 0 {
        let mut i: u32 = 0;
        while i < count && result == 0 {
            let mut index: u32 = 0;
            result = read_ulong(h, &mut index);
            if result == 0 {
                h.load_helper(index);
            }
            i += 1;
        }
    }
    *next_id = 0;
    if result == 0 && counter {
        result = h.number(ContagionNumber::ReadLong(next_id));
    }
    result
}

/// `EEContagionManager::Save`: the helper count, each helper's calamity index and the helper (9 for a helper whose
/// calamity is not active; stopping at the first error), the last helper id when `counter`; the first error.
pub fn manager_save<H: ManagerIo>(h: &mut H, next_id: i32, counter: bool) -> i32 {
    let count = h.helper_count();
    let mut result = write_ulong(h, count);
    if result == 0 {
        let mut i: u32 = 0;
        while i < count && result == 0 {
            result = match h.helper_calamity(i) {
                Some(index) => match write_ulong(h, index) {
                    0 => h.save_helper(i),
                    error => error,
                },
                None => 9,
            };
            i += 1;
        }
    }
    if result == 0 && counter {
        result = h.number(ContagionNumber::WriteLong(next_id));
    }
    result
}

#[cfg(test)]
#[path = "contagion_save_tests.rs"]
mod tests;
