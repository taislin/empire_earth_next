//! Shared scenario data and localized text for the editor’s condition and effect pages.

// (the casts of the C `unsigned long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

#[cfg(not(test))]
use core::ffi::c_void;

use crate::screens::editor_effects::*;
use crate::screens::hud_direct::resource_string;

/// `SeetWrite`: the text into the buffer `out` (capacity `cap`, not terminated) -> its whole length.
///
/// # Safety
/// `out` holds `cap` bytes (or `cap` is not positive).
unsafe fn write(out: usize, cap: i32, text: &[u8]) -> i32 {
    let n = text.len().min(cap.max(0) as usize);
    if n > 0 {
        // SAFETY: the contract
        unsafe { core::ptr::copy_nonoverlapping(text.as_ptr(), out as *mut u8, n) };
    }
    text.len() as i32
}

/// The language string `id` (`gResource->GetString` into an empty string: empty when there is none).
fn string(id: i32) -> Vec<u8> {
    resource_string(id as u32 as i64).unwrap_or_default().to_vec()
}

/// Read scenario data and localized strings shared by both trigger screens.
///
/// # Safety
/// For string requests p2 points to a writable buffer of the indicated length.
pub unsafe fn seet(condition: bool, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> Option<i32> {
    Some(match op {
        // class i2's name string (`gUnitClassTable[i2]`'s record)
        EE_SCREENS_SEET_OP_UNIT_NAME => {
            let c = crate::gamecpp::records::uc_at(i[2] as usize);
            // SAFETY: a listed class's record
            unsafe { (*crate::gamecpp::records::uc_fields(c)).mNameStringID as i32 }
        }
        // the effect's objects (the effect screen's only: its record's list)
        EE_SCREENS_SEET_OP_OBJECT_COUNT if !condition => ee_sim::ids::ScenarioElementId::from_raw(p[1] as u64)
            .and_then(|id| ee_sim::scenario::store::with_effect(id, |e| e.mObjects.items.len() as i32))
            .unwrap_or(0),
        EE_SCREENS_SEET_OP_OBJECT if !condition => ee_sim::ids::ScenarioElementId::from_raw(p[1] as u64)
            .and_then(|id| ee_sim::scenario::store::with_effect(id, |e| e.mObjects.items[i[2] as usize] as i32))
            .unwrap_or(0),
        EE_SCREENS_SEET_OP_STRING => {
            // SAFETY: p2 holds i1 bytes
            unsafe { write(p[2], i[1], &string(i[2])) }
        }
        _ => return None,
    })
}

/// Shared world and player operations for the scenario editor.
///
/// # Safety
/// As `ee_screenscpp_sepl`: `p` points at the three handles of the op.
#[cfg(not(test))]
pub(crate) unsafe fn sepl(op: u32, p: *const *mut c_void, i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    // SAFETY: the contract (three handles)
    let q = unsafe { [*p as usize, *p.add(1) as usize, *p.add(2) as usize] };
    if op == crate::screens::editor_players::EE_SCREENS_SEPL_OP_MAX_PLAYERS {
        return crate::gamecpp::records::g_fields().mMaxPlayers as i32;
    }
    // the statement sequences composed in Rust (editor_sepl.rs) over the C++'s single statements
    let mut x = |op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]| -> i32 {
        if let Some(r) =
            crate::screens::editor_seplx::record(op, i, f).or_else(|| crate::screens::editor_seplx::counted(op, p))
        {
            return r;
        }
        if let Some(r) = crate::screens::editor_seplx::lists(op, p, i) {
            return r;
        }
        if let Some(r) = crate::screens::editor_sefmx_direct::sepx(op, p)
            .or_else(|| crate::screens::editor_seunx_direct::sepx(op, p, i, f))
        {
            return r;
        }
        if let Some(r) = crate::screens::editor_tech::sepx(op, i, f) {
            return r;
        }
        crate::screens::editor_more_direct::sepx(op, p, i).unwrap_or(0)
    };
    if let Some(r) = crate::screens::editor_sepl::compose(&mut x, op, q, i, f) {
        return r;
    }
    if let Some(r) = crate::screens::editor_tech::sepl(op, i) {
        return r;
    }
    // (the C++ host, `ee_screenscpp_sepl`, is gone since UI round 14: an op nothing answers is 0, as its default was)
    crate::screens::editor_more_direct::sepl(op, i).unwrap_or(0)
}

// ---------------------------------------------------------------------------------------- the object screen's host

/// Read the object editor's localized strings.
///
/// # Safety
/// `p` are the host's arguments for `op` (live controls, the buffers the op names).
pub unsafe fn seob(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_object::*;
    Some(match op {
        EE_SCREENS_SEOB_OP_TEXT if i[0] == EE_SCREENS_SEOB_TEXT_STRING => {
            let text = string(i[1]);
            // SAFETY: p0 holds i2 bytes
            unsafe { write(p[0], i[2], &text) }
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "editor_direct_tests.rs"]
mod tests;
