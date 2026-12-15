//! The game's Rust static library. `include/rust/ee_rust.h` is generated from the `extern "C"` items here
//! (`cargo run -p xtask -- cbindgen`).

// `c_long`/`c_ulong` are `i32`/`u32` on Windows and `i64`/`u64` on Linux and macOS: a cast or `from` that one data
// model needs is to the same type on the other. The Windows gate keeps both lints; off Windows they would flag
// only those.
#![cfg_attr(not(windows), allow(clippy::unnecessary_cast, clippy::useless_conversion))]

// the RTS Engine's bodies over one-statement C++ shims (LLE round 8: src/RTS Engine)
/// The records C++ classes derive from or embed (include/rust/game/records.h, declaring no function).
pub mod records;
pub mod rts;
// the Low-Level Engine's bodies over one-statement C++ shims (LLE round 8)
pub mod lle;

use ee_base as _;
use ee_base as _;
// the Input System's devices (ee_input/src/ffi.rs), called by ISKeyboard and ISMouse and the start-up; its entry
// points import the window layer's PlatMouseSetRelative (absent from a test binary)
#[cfg(not(test))]
use ee_base as _;
// the Error System (ee_error): Filter.txt, ESVerify, the native error, the checksum sets
use ee_base as _;
// the Time Manager (ee_time): TMPoll, TMTimer, the clocks
use ee_base as _;
// the Thread System (ee_ts): the locks, the events, the threads and their registry
use ee_base as _;
// the Utilities (ee_util): UGraph, U2DFractal, the shutdown list
use ee_base as _;
// the string classes' searches and tokenizers (ee_ustring)
use ee_base as _;
// the Graphics Engine's math and the table trigonometry (ee_ge/src/ffi.rs), called by the C++ GE classes and UMath.cpp
use ee_render as _;
// the Graphics Thread's and the camera's math (ee_gfx/src/ffi.rs), called by EECameraControl.cpp
use ee_render as _;
// the DX7 renderer plug-in behind the C++ trampolines (ee_dx7/src/ffi.rs); it imports them, absent from a test binary
#[cfg(not(test))] // its FFI imports the C++ shim
use ee_audio as _;
#[cfg(not(test))] // its FFI imports the platform layer, absent from a test binary
use ee_net_tcp as _;
#[cfg(not(test))]
use ee_render as _;
#[cfg(not(test))] // its FFI imports the platform layer's window functions (absent from a test binary)
use ee_render as _;
// the Network Engine's whole classes (ee_net/src/ffi.rs), called by NESynchronousServer.cpp
#[cfg(not(test))]
// the sound manager behind SESoundManager.cpp: its FFI imports the C++ trampolines (ee_soundcpp_*)
use ee_audio as _;
use ee_base as _;
#[cfg(not(test))] // its protocol imports the TCP plug-in's C ABI (ee_net_tcp, absent from a test binary)
use ee_net as _;
// the random map generator's `extern "C"` API (ee_rmap/src/ffi.rs) reaches the staticlib through this dependency
use ee_sim as _;
// formations (ee_formations/src/ffi.rs): the geometry the formation classes call
use ee_sim as _;
// the tile A* searches' storage and machine (ee_astar/src/ffi.rs), called by the C++ EEAIAStar* classes
use ee_sim as _;
// the combat and unit formulas (ee_combat/src/ffi.rs) the C++ unit methods call (ee/EECombatFormulas.h)
use ee_sim as _;
// the tech tree's research and prerequisites, the event effects' arithmetic, the calamities' timing (ee_tech/src/ffi.rs),
// called by the C++ tech tree, EEEvent.cpp and the calamity classes
use ee_sim as _;
// the scenario manager's conditions, player choices and triggers (ee_scenario/src/ffi.rs), called by the C++
// EESMCondition, EESMTrigger and EEScenarioManager over their host (Scenario Manager/EEScenarioHost.cpp)
use ee_sim as _;
// the app and world lane's classes (ee_app): the game options, settings, camera and ambient sounds behind their C++ classes
// the data layer's `extern "C"` API (ee_data/src/ffi.rs) reaches the staticlib through this dependency
use ee_data as _;

// glTF -> .cem and PNG -> .sst (ee_openformats/src/ffi.rs): the open-format readers GEOpenFormatsFile.cpp calls
use ee_render as _;

// The platform layer (PlatFile, PlatThread, PlatSocket, PlatWindow on winit, PlatFont).
use ee_base as _;

// the WON library's leaves (ee_won/src/ffi.rs): the buffers' and text helpers, CRC-16, MD5, Blowfish, ElGamal, the auth
// blocks and the CD keys behind the C++ forwarders of src/Empire Earth/WONAPI
use ee_won_lobby as _;
use ee_won_net as _;

// the unit registry behind EEUnitHandle<T> and the unit store (ee_units/src/ffi.rs), called by RTSUnit.cpp and
// EEComplexUnit.cpp (EEUnitStoreMoved); its host imports the C++ world calls (EEUnitHost.cpp), absent from a test binary
#[cfg(not(test))]
use ee_sim as _;

// the game messages' wire codec (ee_netmsg/src/ffi.rs), called by EEMessage.cpp's ExportMessage/ImportMessage
use ee_sim as _;
// the game screens' decisions (ee_screens: the settings form's presets and value tables) behind the C++ event classes
// (the menus' FFI imports the C++ host's calls, absent from a test binary)
// the computer player's leaves (ee_ai/src/ffi.rs): the next engine's save blocks, the AI manifest and the seat choice,
// the name tables, called by EECPNextLua.cpp, EECPNextUnits.cpp, EECPEngine.cpp and EECPNext.cpp (the Lua runtime
// imports the vendored Lua the C++ build compiles, absent from a test binary)
#[cfg(not(test))]
use ee_sim as _;

/// Version of the Rust library's C interface; bumped when a seam changes incompatibly.
pub const EE_RUST_ABI_VERSION: u32 = 1;

/// Returns `EE_RUST_ABI_VERSION`.
pub fn ee_rust_abi_version() -> u32 {
    EE_RUST_ABI_VERSION
}

/// Installs the panic hook: a Rust panic gives `log` one line, then the process aborts. Call once at startup.
pub fn ee_rust_init(log: impl Fn(&str) + Send + Sync + 'static) -> ee_sim::world::game_hooks::GameSession {
    let session = init_game(log).1;
    session.ai.configure_modules(cp_engine::lua_modules());
    session
}

/// The game entry keeps the same owner for its startup and shutdown work.
fn init_game(
    log: impl Fn(&str) + Send + Sync + 'static,
) -> (&'static sim_world::WorldCell, ee_sim::world::game_hooks::GameSession) {
    ee_base::panic::install(log);
    // the world's units by id for ee_sim's bodies (ee_sim world game_hooks.rs)
    let owner = sim_world::cell();
    #[cfg(not(test))]
    let session =
        ee_sim::world::game_hooks::register(ee_sim::world::game_hooks::GameHooks { world: owner }, owner.publication());
    #[cfg(not(test))]
    session.ai.configure(ai_host::inputs());
    #[cfg(not(test))]
    if let Some(driver) = sim_driver::driver::driver() {
        session.shared.log.attach_diagnostics(game_log::SimulatorDiagnostics(std::io::stderr()));
        driver.prepare_recording(&session.shared);
    }
    // Rust-owned global objects (was Empire Earth.cpp's EE_CONSTRUCT_GLOBAL; constructed in original link order)
    #[cfg(not(test))]
    // SAFETY: called once at startup before any game thread reads global objects
    unsafe {
        gamecpp::global_objects::init_globals(owner, &session.shared.camera);
    }
    // The database tree belongs to the active world's technology store.
    owner.update(std::panic::Location::caller(), |world| {
        let store = world.tech_mut();
        let tree = store.global_tree();
        store.initialize_tree(tree, Some(std::sync::Arc::new(tech_tree::host::Game)));
    });
    // the AI language model HTTP/HTTPS transport on ee_net's Tokio runtime (docs/progress/c2-tokio-plan.md C2.6)
    #[cfg(not(test))]
    ee_sim::ai::llm::register_transport(&session.ai, std::sync::Arc::new(dispatch_llm_request));
    #[cfg(test)]
    let session = Default::default();
    (owner, session)
}

/// Bridges `ee_sim::ai::llm` requests onto `ee_net::llm` (`reqwest` + `rustls`/`ring` on the `ee_net` Tokio runtime).
#[cfg(not(test))]
fn dispatch_llm_request(req: ee_sim::ai::llm::LlmRequest, on_complete: ee_sim::ai::llm::CompleteFn) -> bool {
    let player = req.player;
    let seq = req.seq;
    let post = ee_net::llm::LlmPostRequest {
        url: req.url,
        api_key: req.api_key,
        body: req.body,
        timeout: std::time::Duration::from_secs(req.timeout_s),
    };
    ee_net::llm::dispatch_on_active_runtime(post, move |answer| {
        on_complete(ee_sim::ai::llm::LlmResponse { player, seq, answer: answer.into_bytes() });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_is_exported_unchanged() {
        assert_eq!(ee_rust_abi_version(), EE_RUST_ABI_VERSION);
    }
}

/// The crate ee_app before the restructure.
pub mod app;
mod frame;
mod native_runtime;
/// The crate ee_screens before the restructure.
pub mod screens;
// EE-SIM's driver (TEST ONLY): the headless simulation's options, menus, run, samples and report
pub mod sim_driver;
// the in-process UI fixture (TEST ONLY, EE_TEST_UI): the fixture driver's ui-state file and commands
pub mod fixture;
// the game log (ee/EEGameLog.h): Logs/game-<time>.log's lines
pub mod game_log;
pub mod iced_ui;
// the computer player's engine per seat and the AI manifest (ee/EECPEngine.h)
pub mod cp_engine;
// the game's own bodies over one-statement C++ cases (EEGameOps.cpp): the calamity classes' world steps, ...
pub mod gamecpp;
// the tech tree classes' bodies (EEPlayer.h's EETechTree, EETechTreeEpoch and EETechTreeNode call them inline:
// rust/game/tech_tree.h; were gamecpp tech.rs and tech_load.rs)
pub mod tech_tree;

// a player's civilization (EECivilization's bodies) and the wonder victory's countdown (game core round 10, lane D;
// out of gamecpp since the player/tech lane round 1)
pub mod civilization;

// the physics thread's bodies (EEPhysics.cpp's methods; world lane round 1)
pub mod physics;

// the data pre-loading thread's bodies (EEDataPreLoading.cpp; world lane round 1)
pub mod preload;

// the pre-loading thread's media objects' bodies (EEGraphicObject, EEGraphicEffect, EESoundObject, EEMusicObject;
// world lane round 2)
pub mod preload_media;

// a player's campaign progress (EECampaignProgress whole; world lane round 1)
pub mod campaign;
#[cfg(not(test))]
pub(crate) mod campaign_host;
// the path manager's host (was EEPathManager.cpp; player/tech round 8)
pub mod path_host;
// game-side ownership of the simulation World (Phase 3 WP0)
pub mod sim_world;
// the next engine's host and the seats' engine (was EECPNext.cpp; player/tech round 8)
pub mod ai_host;
// the EE lobby glue's field ops on the game options' records (R6 WON lobby and network round 41)
pub mod won_glue;
// direct Rust host ops for the UI test fixture and EE-SIM drivers (TEST ONLY)
pub mod test_fixture;

/// Run `ee-aoc` with process arguments (`argv`, including `argv[0]`).
pub fn run_aoc(args: &[String]) -> i32 {
    #[cfg(unix)]
    if gamecpp::posix_main::sim_skip(&args.iter().map(String::as_bytes).collect::<Vec<_>>()) >= 0 {
        return gamecpp::posix_main::run(args);
    }
    let args = args.to_owned();
    ee_base::plat_winit::run(move || run_windowed(&args), rts::graphics::redraw_requested)
}

fn run_windowed(args: &[String]) -> i32 {
    #[cfg(windows)]
    {
        let cmd = if args.len() > 1 { args[1..].join(" ") } else { String::new() };
        gamecpp::entry::run(&cmd)
    }
    #[cfg(not(windows))]
    {
        gamecpp::posix_main::run(args)
    }
}

/// Run `ee-sim` with process arguments (`argv`, including `argv[0]`).
pub fn run_sim(args: &[String]) -> i32 {
    #[cfg(windows)]
    {
        sim_driver::ffi::sim_main(args)
    }
    #[cfg(not(windows))]
    {
        gamecpp::posix_main::run(args)
    }
}
