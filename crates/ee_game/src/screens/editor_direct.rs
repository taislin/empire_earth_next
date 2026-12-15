//! Shared scenario data and localized text for the editor’s condition and effect pages.

// (the casts of the C `unsigned long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use super::editor_trigx::Statement;

use crate::screens::editor_effects::*;
use crate::screens::hud_direct::resource_string;

/// The language string `id` (`gResource->GetString` into an empty string: empty when there is none).
fn string(id: i32) -> Vec<u8> {
    resource_string(id as u32 as i64).unwrap_or_default().to_vec()
}

/// Read scenario data and localized strings shared by both trigger screens.
pub fn seet(condition: bool, op: u32, call: &mut Statement<'_>, i: &[i32; 4]) -> Option<i32> {
    let p = call.args;
    Some(match op {
        // class i2's name string (`gUnitClassTable[i2]`'s record)
        EE_SCREENS_SEET_OP_UNIT_NAME => {
            #[cfg(not(test))]
            let c = match super::editor_form_ffi::editor_owner(0) {
                Some(owner) => crate::gamecpp::records::uc_at_in(owner, i[2] as usize),
                None => crate::gamecpp::records::uc_at(i[2] as usize),
            };
            #[cfg(test)]
            let c = crate::gamecpp::records::uc_at(i[2] as usize);
            if c == 0 {
                return Some(0);
            }
            crate::gamecpp::records::uc(c).mNameStringID as i32
        }
        // the effect's objects (the effect screen's only: its record's list)
        EE_SCREENS_SEET_OP_OBJECT_COUNT if !condition => ee_sim::ids::ScenarioElementId::from_raw(p[1] as u64)
            .and_then(|id| ee_sim::scenario::store::with_effect(id, |e| e.mObjects.items.len() as i32))
            .unwrap_or(0),
        EE_SCREENS_SEET_OP_OBJECT if !condition => ee_sim::ids::ScenarioElementId::from_raw(p[1] as u64)
            .and_then(|id| ee_sim::scenario::store::with_effect(id, |e| e.mObjects.items[i[2] as usize] as i32))
            .unwrap_or(0),
        EE_SCREENS_SEET_OP_STRING => call.write(&string(i[2])),
        _ => return None,
    })
}

/// Shared world and player operations for the scenario editor.
#[cfg(not(test))]
pub(crate) fn sepl(op: u32, q: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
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
            .or_else(|| crate::screens::editor_seunx_direct::sepx(op, i))
        {
            return r;
        }
        if let Some(r) = crate::screens::editor_tech::sepx(op, i, f) {
            return r;
        }
        crate::screens::editor_more_direct::sepx(op, i).unwrap_or(0)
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
pub fn seob(op: u32, call: &mut Statement<'_>, i: &[i32; 4]) -> Option<i32> {
    use crate::screens::editor_object::*;
    Some(match op {
        EE_SCREENS_SEOB_OP_TEXT if i[0] == EE_SCREENS_SEOB_TEXT_STRING => {
            let text = string(i[1]);
            call.write(&text)
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "editor_direct_tests.rs"]
mod tests;
