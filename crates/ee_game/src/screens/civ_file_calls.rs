//! `EECBCivilizationFiles.cpp`'s host whole in Rust over one-statement shims (UI lane round 11): the old
//! `EECivFileCall`, the C++ side of a civilization file's application to a player and of the server's grant of an
//! upgrade request (`ee_sim::tech::civ_file`): the file's load, the name and upgrades read, the player's
//! civilization reset and free buys. `ctx` is the [`CivFileContext`] (the file, the player, the name, the
//! upgrades; was the C++ `EECivFileContext` until player/tech round 13). The request's ops (the checks, the grant's
//! message, the refusal's chat lines) are gamecpp message.rs' own host's since game core round 26.

use crate::gamecpp::wstr::WStr;
use ee_sim::tech::civ_file::*;

use crate::screens::game_cpp::Cpp;

/// One application of a civilization file. The load owns the name and upgrades,
/// and lends them to each synchronous host call.
pub(crate) struct CivFileContext {
    pub player: usize,
    pub name: WStr,
    pub upgrades: Vec<u32>,
    pub file: Vec<u8>,
}

impl CivFileContext {
    pub(crate) fn new(player: usize, file: &[u8]) -> Self {
        Self { player, name: WStr::new(), upgrades: Vec::new(), file: file.to_vec() }
    }
}

impl core::fmt::Debug for CivFileContext {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "CivFile(player={})", self.player)
    }
}

impl crate::screens::game_cpp::ShimArg for &mut CivFileContext {}

/// One call of the civilization file host on the context `ctx`: its reply in `r`.
pub(crate) fn host<C: Cpp + ?Sized>(
    c: &mut C,
    ctx: &mut CivFileContext,
    call: &EeTechCivFileCall,
    r: &mut EeTechCivFileReply,
) {
    match call.op {
        EE_TECH_CIVF_OP_STATE => {
            r.text = crate::gamecpp::wstr::bytes(ctx.name.0);
            r.characters = crate::gamecpp::wstr::len(ctx.name.0) as u32;
            r.upgrades.clone_from(&ctx.upgrades);
        }
        EE_TECH_CIVF_OP_LOAD => r.value = c.civf_load(ctx, call.a != 0),
        EE_TECH_CIVF_OP_NAME_STRING => c.civf_name_string(ctx, call.a),
        EE_TECH_CIVF_OP_CIV_RESET => {
            c.civf_civ_clear(ctx);
            c.civf_civ_points_to_max(ctx);
            c.civf_civ_set_points_and_max(ctx, 0);
            c.civf_civ_set_name(ctx);
        }
        EE_TECH_CIVF_OP_CIV_BUY_FREE => {
            let cost = c.civf_civ_cost(ctx, call.a as u32);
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
    fn state_owns_the_loaded_name_and_upgrades_after_the_context_drops() {
        let mut ctx = CivFileContext::new(7, b"Rome.civ");
        assert_eq!(ctx.file, b"Rome.civ");
        crate::gamecpp::wstr::assign(ctx.name.0, b"Rome");
        ctx.upgrades = vec![0x20003, 0x30001];
        let mut reply = EeTechCivFileReply::default();
        host(&mut Fake::default(), &mut ctx, &call(EE_TECH_CIVF_OP_STATE, 0), &mut reply);
        drop(ctx);
        assert_eq!((reply.text.as_slice(), reply.characters), (&b"Rome"[..], 4));
        assert_eq!(reply.upgrades, [0x20003, 0x30001]);
    }

    #[test]
    fn a_free_buy_raises_the_maximum_by_the_cost() {
        let mut fake = Fake::default();
        let mut ctx = CivFileContext::new(7, b"Rome.civ");
        fake.answer("civf_civ_cost", &[30]).answer("civf_civ_max_points", &[100]);
        host(&mut fake, &mut ctx, &call(EE_TECH_CIVF_OP_CIV_BUY_FREE, 0x20003), &mut EeTechCivFileReply::default());
        assert_eq!(
            fake.calls(),
            "civf_civ_cost(CivFile(player=7), 131075)\ncivf_civ_max_points(CivFile(player=7))\ncivf_civ_set_points_and_max(CivFile(player=7), 130)\n\
             civf_civ_buy(CivFile(player=7), 131075)"
        );
    }

    #[test]
    fn the_load_and_the_reset_are_the_contexts() {
        let mut fake = Fake::default();
        let mut ctx = CivFileContext::new(7, b"Rome.civ");
        fake.answer("civf_load", &[3]);
        let mut r = EeTechCivFileReply::default();
        host(&mut fake, &mut ctx, &call(EE_TECH_CIVF_OP_LOAD, 1), &mut r);
        assert_eq!(r.value, 3);
        host(&mut fake, &mut ctx, &call(EE_TECH_CIVF_OP_CIV_RESET, 0), &mut r);
        host(&mut fake, &mut ctx, &call(EE_TECH_CIVF_OP_GRANT, 9), &mut r);
        assert_eq!(
            fake.calls(),
            "civf_load(CivFile(player=7), true)\ncivf_civ_clear(CivFile(player=7))\ncivf_civ_points_to_max(CivFile(player=7))\ncivf_civ_set_points_and_max(CivFile(player=7), 0)\n\
             civf_civ_set_name(CivFile(player=7))"
        );
    }
}
