//! `EECBCivilizationFiles.cpp`'s host whole in Rust over one-statement shims (UI lane round 11): the old
//! `EECivFileCall`, the C++ side of a civilization file's application to a player and of the server's grant of an
//! upgrade request (`ee_sim::tech::civ_file`): the file's load, the name and upgrades read, the player's
//! civilization reset and free buys. `ctx` is the [`CivFileContext`] (the file, the player, the name, the
//! upgrades; was the C++ `EECivFileContext` until player/tech round 13). The request's ops (the checks, the grant's
//! message, the refusal's chat lines) are gamecpp message.rs' own host's since game core round 26.

use core::ffi::c_char;

use ee_base::ustring::EeUWideStringObj;
use ee_sim::tech::civ_file::*;

use crate::screens::game_cpp::Cpp;

/// `EEApplyCivilizationFile`'s context (was the C++ `EECivFileContext`): the player the file is applied to (the
/// second word: player_direct.rs reads it), the name and the upgrades the load read, the file's name.
#[repr(C)]
pub(crate) struct CivFileContext {
    pub unused: usize,
    pub player: usize,
    pub name: EeUWideStringObj,
    pub upgrades: Vec<u32>,
    pub file: Vec<u8>,
}

/// The context at `ctx`.
///
/// # Safety
/// `ctx` is a live [`CivFileContext`], not otherwise borrowed.
#[allow(clippy::mut_from_ref)]
pub(crate) unsafe fn context<'a>(ctx: usize) -> &'a mut CivFileContext {
    // SAFETY: the caller's contract
    unsafe { &mut *(ctx as *mut CivFileContext) }
}

/// One call of the civilization file host on the context `ctx`: its reply in `r`.
pub(crate) fn host<C: Cpp + ?Sized>(c: &mut C, ctx: usize, call: &EeTechCivFileCall, r: &mut EeTechCivFileReply) {
    match call.op {
        EE_TECH_CIVF_OP_LOAD => r.value = c.civf_load(ctx, call.a != 0),
        EE_TECH_CIVF_OP_STATE => {
            r.text = c.civf_name(ctx) as *const c_char;
            r.characters = c.civf_name_characters(ctx);
            r.upgrades = c.civf_upgrades(ctx) as *const u32;
            r.count = c.civf_upgrade_count(ctx);
        }
        EE_TECH_CIVF_OP_NAME_STRING => c.civf_name_string(ctx, call.a),
        EE_TECH_CIVF_OP_CIV_RESET => {
            c.civf_civ_clear(ctx);
            c.civf_civ_points_to_max(ctx);
            c.civf_civ_set_points_and_max(ctx, 0);
            c.civf_civ_set_name(ctx);
        }
        EE_TECH_CIVF_OP_CIV_BUY_FREE => {
            c.civf_civ_can_afford(ctx, call.a as u32);
            let cost = c.civf_cost() as u32;
            let max = c.civf_civ_max_points(ctx) as u32;
            c.civf_civ_set_points_and_max(ctx, max.wrapping_add(cost) as u64);
            c.civf_civ_buy(ctx, call.a as u32);
        }
        EE_TECH_CIVF_OP_CIV_DONE => c.civf_civ_set_points(ctx),
        // (the request's ops: gamecpp message.rs CivRequest)
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    fn call(op: u32, a: i64) -> EeTechCivFileCall {
        EeTechCivFileCall { op, a }
    }

    #[test]
    fn a_free_buy_raises_the_maximum_by_the_cost() {
        let mut fake = Fake::default();
        fake.answer("civf_cost", &[30]).answer("civf_civ_max_points", &[100]);
        host(&mut fake, 7, &call(EE_TECH_CIVF_OP_CIV_BUY_FREE, 0x20003), &mut EeTechCivFileReply::default());
        assert_eq!(
            fake.calls(),
            "civf_civ_can_afford(7, 131075)\ncivf_cost()\ncivf_civ_max_points(7)\ncivf_civ_set_points_and_max(7, 130)\n\
             civf_civ_buy(7, 131075)"
        );
    }

    #[test]
    fn the_state_hands_the_contexts_name_and_upgrades() {
        let mut fake = Fake::default();
        fake.answer("civf_name", &[0x1000]).answer("civf_name_characters", &[4]).answer("civf_upgrade_count", &[2]);
        let mut r = EeTechCivFileReply::default();
        host(&mut fake, 7, &call(EE_TECH_CIVF_OP_STATE, 0), &mut r);
        assert_eq!((r.text as usize, r.characters, r.count), (0x1000, 4, 2));
    }

    #[test]
    fn the_load_and_the_reset_are_the_contexts() {
        let mut fake = Fake::default();
        fake.answer("civf_load", &[3]);
        let mut r = EeTechCivFileReply::default();
        host(&mut fake, 7, &call(EE_TECH_CIVF_OP_LOAD, 1), &mut r);
        assert_eq!(r.value, 3);
        host(&mut fake, 7, &call(EE_TECH_CIVF_OP_CIV_RESET, 0), &mut r);
        host(&mut fake, 7, &call(EE_TECH_CIVF_OP_GRANT, 9), &mut r);
        assert_eq!(
            fake.calls(),
            "civf_load(7, true)\ncivf_civ_clear(7)\ncivf_civ_points_to_max(7)\ncivf_civ_set_points_and_max(7, 0)\n\
             civf_civ_set_name(7)"
        );
    }
}
