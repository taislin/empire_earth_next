//! What EE-SIM's driver asks of the game (TEST ONLY): the trait the driver calls, so the driver's logic runs over a
//! fake game in the unit tests, and the game's own answers ([`CppGame`]: sim_host.rs and the other modules; the C++
//! table EESim.cpp filled, its world lock, after-load dump, extensions, cancel and wonder count, is Rust's).

/// The physics' clock and state (`gPhysics`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeSimDriverPhysics {
    /// `gPhysics != NULL`
    pub present: bool,
    pub timer_running: bool,
    pub game_over: bool,
    pub game_ms: i32,
    pub pt: u32,
}

/// A flare's or a volcano's target: the player's first living building and what was done there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeSimDriverSpot {
    pub found: bool,
    pub x: i32,
    pub y: i32,
    /// the flare's allies told; the volcano's cast (1 or 0)
    pub count: u32,
}

/// The platform switches EE-SIM sets (platform/PlatSim.h).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeSimDriverSwitches {
    pub seed_set: i32,
    pub seed: u32,
    pub no_human_defeat: i32,
    /// -1: any free port (kPlatSimAnyPort)
    pub port_offset: i32,
    pub scenario_dialogs: bool,
    /// `--map-start` (the "Age of AI" start kind; -1 none)
    pub map_start: i32,
}

/// The lists a load or scenario screen shows (`which`).
pub const EE_SIM_DRIVER_LIST_LOAD: i32 = 0;
pub const EE_SIM_DRIVER_LIST_SCENARIO: i32 = 1;
pub const EE_SIM_DRIVER_LIST_CAMPAIGN: i32 = 2;

/// The game as the driver sees it.
pub trait Game: Send + Sync {
    fn top_form(&self) -> u32;
    fn top_form_class(&self) -> String;
    fn click(&self, form: u32, control: u32) -> i32;
    fn combo_lines(&self, control: i32) -> Option<(Vec<String>, i32)>;
    fn combo_select(&self, control: i32, index: u32) -> bool;
    fn list_lines(&self, which: i32) -> Option<(Vec<String>, u32)>;
    fn list_select(&self, which: i32, index: u32) -> bool;
    fn control_with_event(&self, form: u32, code: u32) -> i32;
    fn physics(&self) -> EeSimDriverPhysics;
    fn editor_up(&self) -> bool;
    fn prepare_human(&self, human_out: bool);
    fn loaded_physics(&self) -> (EeSimDriverPhysics, Option<std::sync::Arc<ee_sim::world::game_hooks::LoadQueue>>);
    fn checksum_fields(&self) -> String;
    /// --assert-finite (G3): the first non-finite float of the sim state, named; None when all are finite
    fn first_non_finite(&self) -> Option<String> {
        None
    }
    fn dump_state(&self, path: &str);
    fn request_save(&self, name: &str);
    fn extension(&self, which: i32) -> String;
    fn set_run(&self, run: bool);
    fn set_switches(&self, s: &EeSimDriverSwitches);
    fn no_human_defeat_hits(&self, op: i32) -> i32;
    /// a unit of `unit_type` (a data name) for `player` at the tile, before the AI's first step (0: not made)
    fn spawn_unit(&self, _player: u32, _unit_type: &str, _x: i32, _y: i32) -> u32 {
        0
    }
    /// --contact: the nearest pair of the computer players' soldiers ordered to their middle (the units moved)
    fn contact(&self) -> u32 {
        0
    }
    /// --map-start: per player, the transports, the citizens and how many are aboard (a landfall start's ships)
    fn landfall_report(&self) -> Vec<(u32, u32, u32, u32)> {
        Vec::new()
    }
    /// --map-start 1: per player, the first town's buildings standing
    fn town_report(&self) -> Vec<(u32, Vec<(String, u32)>)> {
        Vec::new()
    }
    fn cancel_game(&self);
    fn editor_step(&self, words: &[String]) -> super::editor::Step;
    fn flare(&self, player: u32) -> EeSimDriverSpot;
    fn volcano(&self, player: u32) -> EeSimDriverSpot;
    fn volcano_boulders(&self) -> Vec<u32>;
    fn capture_five_minutes(
        &self,
        owner: &dyn ee_sim::world::game_hooks::GameWorld,
        token: &ee_sim::world::WorldRead,
        shared: &ee_sim::world::game_hooks::SharedWorld,
    );
    fn capture_messages(&self, recording: &ee_sim::app::capture::Recording);
    fn cast_calamities(&self, world: Option<ee_sim::world::WorldView<'_>>, n: i32);
    fn capture_minute(&self, token: &ee_sim::world::WorldRead, shared: &ee_sim::world::game_hooks::SharedWorld);
    fn capture_storms(
        &self,
        owner: &dyn ee_sim::world::game_hooks::GameWorld,
        recording: &ee_sim::app::capture::Recording,
    );
    fn capture_cheats(&self, world: Option<ee_sim::world::WorldView<'_>>, recording: &ee_sim::app::capture::Recording);
    fn end_sweep(
        &self,
        arena: &dyn ee_sim::world::game_hooks::GameWorld,
        arg: i32,
        token: &ee_sim::world::WorldRead,
        shared: &ee_sim::world::game_hooks::SharedWorld,
    );
    fn close_scenario_dialog(&self);
    fn unit_sweep(
        &self,
        sweep: &mut ee_sim::units::unit_sweep::UnitSweep,
        owner: &dyn ee_sim::world::game_hooks::GameWorld,
        world: Option<ee_sim::world::WorldView<'_>>,
    );
    fn rules_add(&self, text: &str) -> Result<(), String>;
    fn rules_problems(&self) -> Vec<String>;
    fn engine_choice(&self, name: &str) -> i32;
    fn engine_ids(&self) -> Vec<String>;
    fn set_env(&self, name: &str, value: &str);
    fn dup_stderr(&self) -> Option<super::stdio::SavedStderr>;
    fn write(&self, stream: i32, bytes: &[u8], flush: bool);
    fn tick_hook(&self);
    fn quit(&self, code: i32) -> !;
    fn wonders(&self, player: u64) -> i32;
    fn unit_value(&self, player: u64, technology: i32, unit_type: u32) -> i32;
}

/// The game as a [`Game`] (each call takes the locks it needs).
pub struct CppGame;

impl Game for CppGame {
    fn top_form(&self) -> u32 {
        super::sim_host::top_form()
    }
    fn top_form_class(&self) -> String {
        super::sim_host::top_form_class()
    }
    fn click(&self, form: u32, control: u32) -> i32 {
        super::sim_host::click(form, control)
    }
    fn combo_lines(&self, control: i32) -> Option<(Vec<String>, i32)> {
        super::sim_host::combo_lines(control)
    }
    fn combo_select(&self, control: i32, index: u32) -> bool {
        super::sim_host::combo_select(control, index)
    }
    fn list_lines(&self, which: i32) -> Option<(Vec<String>, u32)> {
        super::sim_host::list_lines(which)
    }
    fn list_select(&self, which: i32, index: u32) -> bool {
        super::sim_host::list_select(which, index)
    }
    fn control_with_event(&self, form: u32, code: u32) -> i32 {
        super::sim_host::control_with_event(form, code)
    }
    fn physics(&self) -> EeSimDriverPhysics {
        super::sim_host::physics()
    }
    fn editor_up(&self) -> bool {
        super::sim_host::editor_up()
    }
    fn prepare_human(&self, human_out: bool) {
        super::sim_host::prepare_human(human_out)
    }
    fn loaded_physics(&self) -> (EeSimDriverPhysics, Option<std::sync::Arc<ee_sim::world::game_hooks::LoadQueue>>) {
        super::sim_host::loaded_physics()
    }
    fn checksum_fields(&self) -> String {
        super::dump::checksum().map(|c| c.text).unwrap_or_default()
    }
    fn first_non_finite(&self) -> Option<String> {
        super::finite::first_non_finite()
    }
    fn dump_state(&self, path: &str) {
        super::dump::dump_state(path)
    }
    fn request_save(&self, name: &str) {
        super::sim_host::request_save(name)
    }
    fn extension(&self, which: i32) -> String {
        super::sim_host::extension(which).to_string()
    }
    fn set_run(&self, run: bool) {
        #[cfg(not(test))]
        ee_base::plat_core::sim::gPlatSimRun.set(i32::from(run));
        #[cfg(test)]
        let _ = run;
    }
    fn set_switches(&self, s: &EeSimDriverSwitches) {
        super::sim_host::set_switches(s)
    }
    fn no_human_defeat_hits(&self, op: i32) -> i32 {
        super::sim_host::no_human_defeat_hits(op)
    }
    fn spawn_unit(&self, player: u32, unit_type: &str, x: i32, y: i32) -> u32 {
        super::sim_host::spawn_unit(player, unit_type, x, y)
    }
    fn contact(&self) -> u32 {
        super::sim_host::contact()
    }
    fn landfall_report(&self) -> Vec<(u32, u32, u32, u32)> {
        super::sim_host::landfall_report()
    }
    fn town_report(&self) -> Vec<(u32, Vec<(String, u32)>)> {
        super::sim_host::town_report()
    }
    fn cancel_game(&self) {
        super::sim_host::cancel_game()
    }
    fn editor_step(&self, words: &[String]) -> super::editor::Step {
        super::sed_steps::step(words)
    }
    fn flare(&self, player: u32) -> EeSimDriverSpot {
        super::sim_host::flare(player)
    }
    fn volcano(&self, player: u32) -> EeSimDriverSpot {
        super::sim_host::volcano(player)
    }
    fn volcano_boulders(&self) -> Vec<u32> {
        super::sim_host::volcano_boulders()
    }
    fn unit_sweep(
        &self,
        sweep: &mut ee_sim::units::unit_sweep::UnitSweep,
        owner: &dyn ee_sim::world::game_hooks::GameWorld,
        world: Option<ee_sim::world::WorldView<'_>>,
    ) {
        sweep.run(owner, world, |unit| {
            ee_sim::units::cu_body::game::set_built_with_input(
                unit,
                true,
                false,
                true,
                crate::gamecpp::unit_ai_host::replant,
            );
        });
    }
    fn capture_five_minutes(
        &self,
        owner: &dyn ee_sim::world::game_hooks::GameWorld,
        token: &ee_sim::world::WorldRead,
        shared: &ee_sim::world::game_hooks::SharedWorld,
    ) {
        super::sim_host::capture_five_minutes(owner, token, shared)
    }
    fn capture_messages(&self, recording: &ee_sim::app::capture::Recording) {
        crate::gamecpp::msg_capture::ee_gamecpp_msgcap_sweep(recording)
    }
    fn cast_calamities(&self, world: Option<ee_sim::world::WorldView<'_>>, n: i32) {
        if let Some(env) =
            world.and_then(|w| crate::gamecpp::persist_parts::calamity_owner(w.fields().get().mCalamityHelper as usize))
        {
            crate::gamecpp::calamity_capture::ee_gamecpp_capture_cast_calamities(&env, n);
        }
    }
    fn capture_minute(&self, token: &ee_sim::world::WorldRead, shared: &ee_sim::world::game_hooks::SharedWorld) {
        super::sim_host::capture_minute(token, shared)
    }
    fn capture_cheats(&self, world: Option<ee_sim::world::WorldView<'_>>, recording: &ee_sim::app::capture::Recording) {
        crate::gamecpp::cheats::ee_gamecpp_capture_cheat_sweep(world, recording)
    }
    fn capture_storms(
        &self,
        owner: &dyn ee_sim::world::game_hooks::GameWorld,
        recording: &ee_sim::app::capture::Recording,
    ) {
        crate::gamecpp::weather::ee_gamecpp_capture_storm_sweep(owner, recording)
    }
    fn end_sweep(
        &self,
        arena: &dyn ee_sim::world::game_hooks::GameWorld,
        arg: i32,
        token: &ee_sim::world::WorldRead,
        shared: &ee_sim::world::game_hooks::SharedWorld,
    ) {
        super::sim_host::end_sweep(arena, arg, token, shared)
    }
    fn close_scenario_dialog(&self) {
        super::sim_host::close_scenario_dialog()
    }
    fn rules_add(&self, text: &str) -> Result<(), String> {
        super::sim_host::rules_add(text)
    }
    fn rules_problems(&self) -> Vec<String> {
        super::sim_host::rules_problems()
    }
    fn engine_choice(&self, name: &str) -> i32 {
        crate::cp_engine::choice_by_name(name.as_bytes()) as i32
    }
    fn engine_ids(&self) -> Vec<String> {
        super::sim_host::engine_ids()
    }
    fn set_env(&self, name: &str, value: &str) {
        super::stdio::set_env(name, value)
    }
    fn dup_stderr(&self) -> Option<super::stdio::SavedStderr> {
        #[cfg(not(test))]
        {
            super::stdio::SavedStderr::capture()
        }
        #[cfg(test)]
        {
            None
        }
    }
    fn write(&self, stream: i32, bytes: &[u8], flush: bool) {
        super::stdio::write(stream, bytes, flush)
    }
    fn tick_hook(&self) {
        #[cfg(not(test))]
        let _ = crate::rts::physics::rust::AFTER_TICK.set(super::ffi::ee_sim_driver_tick_dump);
    }
    fn quit(&self, code: i32) -> ! {
        super::stdio::quit(code)
    }
    fn wonders(&self, player: u64) -> i32 {
        super::sim_host::wonders(player)
    }
    fn unit_value(&self, player: u64, technology: i32, unit_type: u32) -> i32 {
        super::sim_host::unit_value(player, technology, unit_type)
    }
}
