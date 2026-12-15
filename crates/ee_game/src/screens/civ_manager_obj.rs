//! `EECivilizationManager`'s and `EECivPowersManager`'s remaining C++ bodies in Rust over one-statement shims (UI
//! lane round 12): the db files' bytes read whole (`EECivReadAll`: whole 0x1000-byte chunks, then single bytes) for
//! the three tables' loads, the premade civilizations' copies (all, or of an era), `ApplyUpgrade` (the capture's
//! halves around the simulation's apply, its world [`Host`] the civilization host `civ_manager_calls.rs`), the
//! powers' test of a player, and the out-parameter members (the premade match, a category's name id and record, the
//! legacy id, an upgrade's split). The C++ members are one forward each.
#![allow(clippy::unnecessary_cast)]
// c_long and c_ulong are 32 bits on Windows, 64 on LP64

// the forwards are the FFI module's (absent from a test binary)
#![cfg_attr(test, allow(dead_code))]

use super::civ_manager_calls::Host;
use crate::screens::game_cpp::{Cpp, EeScreensShimOut};

/// `EECivReadAll(file)`: the file's bytes (whole chunks of 0x1000 while a chunk reads, then byte by byte); None
/// when it does not open. The file is closed either way.
pub(crate) fn read_all<C: Cpp + ?Sized>(c: &mut C, file: usize) -> Option<Vec<u8>> {
    let result = c.civm_file_open(file);
    let mut bytes = Vec::new();
    while result == 0 && c.civm_read_chunk(file) == 0 {
        c.civm_chunk_bytes(EeScreensShimOut::of(&mut bytes));
    }
    while result == 0 && c.civm_read_byte(file) == 0 {
        bytes.push(c.civm_byte());
    }
    c.civm_file_close(file);
    (result == 0).then_some(bytes)
}

pub(crate) enum CivFile {
    Categories,
    Premade,
    Powers,
}

/// The file is closed and the builder cost resolved before startup takes the World write guard.
pub(crate) fn read_database<C: Cpp + ?Sized>(
    c: &mut C,
    file: usize,
    table: CivFile,
) -> Option<(ee_sim::tech::civ::CivDatabase, Vec<u8>)> {
    use ee_sim::tech::civ::CivDatabase;
    let bytes = read_all(c, file)?;
    let source = match table {
        CivFile::Categories => CivDatabase::categories(c.civm_powers_cost() as i32),
        CivFile::Premade => CivDatabase::Premade,
        CivFile::Powers => CivDatabase::Powers,
    };
    Some((source, bytes))
}

/// `ApplyUpgrade(upgrade, player)`: the capture's first half, the simulation's apply over [`Host`], the second.
pub(crate) fn apply_upgrade<C: Cpp + ?Sized>(c: &mut C, upgrade: u32, player: i32) -> bool {
    let plan = ee_sim::tech::civ::UpgradePlan::prepare(upgrade);
    let capture = super::civ_capture::apply_begin(c, upgrade, player, &plan);
    let result = plan.apply(&mut Host::new(c), player);
    if let (Some(a), Some(owner)) = (capture, &plan.capture) {
        owner.commit(b"CVAP", &super::civ_capture::apply_end(c, a, result));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn a_file_reads_in_chunks_then_bytes() {
        let mut fake = Fake::default();
        fake.answer("civm_read_chunk", &[0, 1]).text("civm_chunk_bytes", b"ab");
        fake.answer("civm_read_byte", &[0, 0, 1]).answer("civm_byte", &[7, 8]);
        assert_eq!(read_all(&mut fake, 3), Some(b"ab\x07\x08".to_vec()));
        assert!(fake.calls().ends_with("civm_read_byte(3)\ncivm_file_close(3)"));
        let mut fake = Fake::default();
        fake.answer("civm_file_open", &[2]);
        assert_eq!(read_all(&mut fake, 3), None);
        assert_eq!(fake.calls(), "civm_file_open(3)\ncivm_file_close(3)");
        let mut fake = Fake::default();
        fake.answer("civm_file_open", &[2]);
        assert!(read_database(&mut fake, 3, CivFile::Categories).is_none());
        assert_eq!(fake.calls(), "civm_file_open(3)\ncivm_file_close(3)");
    }
}
