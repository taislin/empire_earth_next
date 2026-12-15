//! Apply a civilization file and its free upgrades to the selected player.
//! Network purchase requests are handled separately in gamecpp/message.rs.

use crate::gamecpp::wstr::WStr;
use ee_sim::tech::civ_file::*;

use crate::screens::game_cpp::Cpp;

/// One application of a civilization file. The load owns the name and upgrades,
/// and lends them to each synchronous host call.
pub(crate) struct CivFileContext {
    pub files: ee_sim::tech::capture_rec::CivilizationFiles,
    pub player: usize,
    pub name: WStr,
    pub upgrades: Vec<u32>,
    pub file: Vec<u8>,
}

impl CivFileContext {
    pub(crate) fn new(player: usize, file: &[u8], files: ee_sim::tech::capture_rec::CivilizationFiles) -> Self {
        Self { files, player, name: WStr::new(), upgrades: Vec::new(), file: file.to_vec() }
    }
}

impl core::fmt::Debug for CivFileContext {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "CivFile(player={})", self.player)
    }
}

impl crate::screens::game_cpp::ShimArg for &mut CivFileContext {}

pub(crate) struct Application<'a, C: Cpp + ?Sized> {
    pub c: &'a mut C,
    pub ctx: &'a mut CivFileContext,
}

impl<C: Cpp + ?Sized> CivFileHost for Application<'_, C> {
    fn load(&mut self, user: bool) -> i32 {
        self.c.civf_load(self.ctx, user) as i32
    }
    fn state(&mut self) -> CivFileState {
        CivFileState {
            text: crate::gamecpp::wstr::bytes(self.ctx.name.0),
            characters: crate::gamecpp::wstr::len(self.ctx.name.0) as u32,
            upgrades: self.ctx.upgrades.clone(),
        }
    }
    fn localize_name(&mut self, id: i32) {
        self.c.civf_name_string(self.ctx, i64::from(id));
    }
    fn reset(&mut self) {
        self.c.civf_civ_clear(self.ctx);
        self.c.civf_civ_points_to_max(self.ctx);
        self.c.civf_civ_set_points_and_max(self.ctx, 0);
        self.c.civf_civ_set_name(self.ctx);
    }
    fn buy_free(&mut self, upgrade: u32) {
        let cost = self.c.civf_civ_cost(self.ctx, upgrade);
        let max = self.c.civf_civ_max_points(self.ctx) as u32;
        self.c.civf_civ_set_points_and_max(self.ctx, u64::from(max.wrapping_add(cost)));
        self.c.civf_civ_buy(self.ctx, upgrade);
    }
    fn finish(&mut self) {
        self.c.civf_civ_set_points(self.ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn state_owns_the_loaded_name_and_upgrades_after_the_context_drops() {
        let mut ctx = CivFileContext::new(
            7,
            b"Rome.civ",
            ee_sim::tech::capture_rec::CivilizationFiles::from_world(&ee_sim::World::new()),
        );
        assert_eq!(ctx.file, b"Rome.civ");
        crate::gamecpp::wstr::assign(ctx.name.0, b"Rome");
        ctx.upgrades = vec![0x20003, 0x30001];
        let reply = Application { c: &mut Fake::default(), ctx: &mut ctx }.state();
        drop(ctx);
        assert_eq!((reply.text.as_slice(), reply.characters), (&b"Rome"[..], 4));
        assert_eq!(reply.upgrades, [0x20003, 0x30001]);
    }

    #[test]
    fn a_free_buy_raises_the_maximum_by_the_cost() {
        let mut fake = Fake::default();
        let mut ctx = CivFileContext::new(
            7,
            b"Rome.civ",
            ee_sim::tech::capture_rec::CivilizationFiles::from_world(&ee_sim::World::new()),
        );
        fake.answer("civf_civ_cost", &[30]).answer("civf_civ_max_points", &[100]);
        Application { c: &mut fake, ctx: &mut ctx }.buy_free(0x20003);
        assert_eq!(
            fake.calls(),
            "civf_civ_cost(CivFile(player=7), 131075)\ncivf_civ_max_points(CivFile(player=7))\ncivf_civ_set_points_and_max(CivFile(player=7), 130)\n\
             civf_civ_buy(CivFile(player=7), 131075)"
        );
    }

    #[test]
    fn the_load_and_the_reset_are_the_contexts() {
        let mut fake = Fake::default();
        let world = ee_sim::World::new();
        let mut ctx =
            CivFileContext::new(7, b"Rome.civ", ee_sim::tech::capture_rec::CivilizationFiles::from_world(&world));
        fake.answer("civf_load", &[3]);
        let mut app = Application { c: &mut fake, ctx: &mut ctx };
        assert_eq!(app.load(true), 3);
        app.reset();
        assert!(std::ptr::eq(ctx.files.recording(), world.shared.recording.as_ref()));
        assert_eq!(
            fake.calls(),
            "civf_load(CivFile(player=7), true)\ncivf_civ_clear(CivFile(player=7))\ncivf_civ_points_to_max(CivFile(player=7))\ncivf_civ_set_points_and_max(CivFile(player=7), 0)\n\
             civf_civ_set_name(CivFile(player=7))"
        );
    }
}
