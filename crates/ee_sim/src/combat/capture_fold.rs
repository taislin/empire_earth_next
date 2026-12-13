//! TEST ONLY: the combat records folded in batches (CBTC, CBQR, CBSO, CBXR, CBXA, CBGO; was C++, EECombatGoals.cpp's
//! `EECombatFolder` and the condition record's fold; the units' behaviour lane, round 2). Each call's bytes go into
//! an FNV-1a 64; every 4096 calls (and at [`ee_combat_capture_fold_flush`]) one record holds the count and the
//! digest's two halves. With the folder's `EE_SIM_CAPTURE_*_FULL` set, each call is a record of its own bytes.
//! Nothing is folded while no capture runs or while the capture's filters drop the tag.

use std::io::Write;

/// The six capture streams, in flush order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Batch {
    Condition,
    HostReads,
    Shots,
    ExtraReads,
    ExtraActions,
    GoalObjects,
}

pub const EE_COMBAT_FOLD_CONDITION: Batch = Batch::Condition;
pub const EE_COMBAT_FOLD_HOST_READS: Batch = Batch::HostReads;
pub const EE_COMBAT_FOLD_SHOTS: Batch = Batch::Shots;
pub const EE_COMBAT_FOLD_X_READS: Batch = Batch::ExtraReads;
pub const EE_COMBAT_FOLD_X_ACTIONS: Batch = Batch::ExtraActions;
pub const EE_COMBAT_FOLD_GOAL_OBJECTS: Batch = Batch::GoalObjects;

const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
const BATCH: u32 = 4096;

const fn tag(t: &[u8; 4]) -> u32 {
    t[0] as u32 | (t[1] as u32) << 8 | (t[2] as u32) << 16 | (t[3] as u32) << 24
}

/// One folder's running fold.
#[derive(Debug)]
pub struct Fold {
    pub count: u32,
    pub hash: u64,
}

impl Fold {
    pub const fn new() -> Self {
        Fold { count: 0, hash: FNV_START }
    }
    /// One call's bytes; the batch's record payload when it fills.
    pub fn add(&mut self, data: &[u8]) -> Option<[u8; 12]> {
        for &b in data {
            self.hash = (self.hash ^ u64::from(b)).wrapping_mul(FNV_PRIME);
        }
        self.count += 1;
        (self.count == BATCH).then(|| self.take())
    }
    /// The record payload (the count, the digest's low and high words); the fold restarts.
    pub fn take(&mut self) -> [u8; 12] {
        let mut r = [0u8; 12];
        r[0..4].copy_from_slice(&self.count.to_le_bytes());
        r[4..8].copy_from_slice(&(self.hash as u32).to_le_bytes());
        r[8..12].copy_from_slice(&((self.hash >> 32) as u32).to_le_bytes());
        *self = Fold::new();
        r
    }
}

impl Default for Fold {
    fn default() -> Self {
        Fold::new()
    }
}

/// A recording owns these accumulators. Its stream lock covers the filter,
/// the fold and any resulting write, so a batch cannot migrate across worlds.
pub(crate) struct Folder {
    pub(crate) tag: u32,
    full_name: &'static str,
    full: Option<bool>,
    batch: Fold,
}

impl Folder {
    fn new(tag: u32, full_name: &'static str) -> Self {
        Self { tag, full_name, full: None, batch: Fold::new() }
    }

    pub(crate) fn add(&mut self, data: &[u8], kept: bool, writer: &mut impl Write) {
        let full = *self.full.get_or_insert_with(|| std::env::var_os(self.full_name).is_some());
        if !kept {
            return;
        }
        if full {
            self.write(writer, data);
        } else if let Some(record) = self.batch.add(data) {
            self.write(writer, &record);
        }
    }

    pub(crate) fn flush(&mut self, kept: bool, writer: &mut impl Write) {
        if self.batch.count != 0 {
            let partial = self.batch.take();
            if kept {
                self.write(writer, &partial);
            }
        }
    }

    fn write(&self, writer: &mut impl Write, data: &[u8]) {
        let _ = writer.write_all(&crate::app::capture::record_bytes(self.tag, data));
    }
}

pub(crate) fn folders() -> [Folder; 6] {
    [
        Folder::new(tag(b"CBTC"), "EE_SIM_CAPTURE_CBTC_FULL"),
        Folder::new(tag(b"CBQR"), "EE_SIM_CAPTURE_CBQR_FULL"),
        Folder::new(tag(b"CBSO"), "EE_SIM_CAPTURE_CBSO_FULL"),
        Folder::new(tag(b"CBXR"), "EE_SIM_CAPTURE_CBXR_FULL"),
        Folder::new(tag(b"CBXA"), "EE_SIM_CAPTURE_CBXA_FULL"),
        Folder::new(tag(b"CBGO"), "EE_SIM_CAPTURE_CBGO_FULL"),
    ]
}

#[cfg(not(test))]
pub use game::{ee_combat_capture_condition, fold};

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::app::capture::active_recording;

    /// One call of the folder `which` (its record's bytes).
    pub fn fold(which: Batch, data: &[u8]) {
        if let Some(owner) = active_recording() {
            owner.fold_combat(which, data);
        }
    }

    /// TEST ONLY: the condition record's call (`EECombatCaptureCondition`: the record's inputs, then its outputs).
    pub fn ee_combat_capture_condition(
        input: &crate::combat::goals::EeCombatConditionIn,
        output: &crate::combat::goals::EeCombatConditionOut,
    ) {
        let mut data = Vec::with_capacity(std::mem::size_of_val(input) + std::mem::size_of_val(output));
        data.extend_from_slice(&crate::combat::captured::bytes_of(input));
        data.extend_from_slice(&crate::combat::captured::bytes_of(output));
        fold(EE_COMBAT_FOLD_CONDITION, &data);
    }

    /// TEST ONLY: every folder's partial batch as a record (`EECombatCaptureFlush`), in the folders' order.
    pub fn ee_combat_capture_fold_flush() {
        if let Some(owner) = active_recording() {
            owner.flush_combat();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_folds_its_calls_bytes() {
        let mut f = Fold::new();
        assert!(f.add(&[1, 2, 3]).is_none());
        let mut h = FNV_START;
        for b in [1u8, 2, 3] {
            h = (h ^ u64::from(b)).wrapping_mul(FNV_PRIME);
        }
        let r = f.take();
        assert_eq!(&r[0..4], &1u32.to_le_bytes());
        assert_eq!(&r[4..8], &(h as u32).to_le_bytes());
        assert_eq!(&r[8..12], &((h >> 32) as u32).to_le_bytes());
        assert_eq!((f.count, f.hash), (0, FNV_START));
    }

    #[test]
    fn the_4096th_call_writes_the_batch() {
        let mut f = Fold::new();
        for _ in 0..BATCH - 1 {
            assert!(f.add(&[0]).is_none());
        }
        let r = f.add(&[0]).unwrap();
        assert_eq!(&r[0..4], &BATCH.to_le_bytes());
        assert_eq!(f.count, 0);
    }

    #[test]
    fn separate_recordings_keep_independent_batches_and_full_mode() {
        let mut a = folders();
        let mut b = folders();
        a[0].full = Some(false);
        b[0].full = Some(true);
        let mut bytes = Vec::new();
        a[0].add(b"part", true, &mut bytes);
        a[0].add(b"ignored", false, &mut bytes);
        b[0].add(b"full", true, &mut bytes);
        assert_eq!(bytes, crate::app::capture::record_bytes(tag(b"CBTC"), b"full"));
        bytes.clear();
        b[0].flush(true, &mut bytes);
        assert!(bytes.is_empty());
        a[0].flush(true, &mut bytes);
        let mut expected = Fold::new();
        expected.add(b"part");
        assert_eq!(bytes, crate::app::capture::record_bytes(tag(b"CBTC"), &expected.take()));
        a[0].add(b"discard", true, &mut bytes);
        a[0].flush(false, &mut bytes);
        assert_eq!(a[0].batch.count, 0);
    }

    #[test]
    fn the_tags() {
        assert_eq!(folders()[0].tag, u32::from_le_bytes(*b"CBTC"));
        assert_eq!(folders()[EE_COMBAT_FOLD_X_ACTIONS as usize].tag, u32::from_le_bytes(*b"CBXA"));
    }
}
