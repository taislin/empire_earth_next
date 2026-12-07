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
// the UI toolkit's algorithms behind the C++ UI* classes (ee_ui); its FFI imports C++ host functions, absent from a
// test binary
#[cfg(not(test))]
use ee_ui as _;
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

// The platform layer (PlatFile, PlatThread, PlatSocket, PlatWindow on SDL3, PlatFont).
use ee_base as _;

// the WON library's leaves (ee_won/src/ffi.rs): the buffers' and text helpers, CRC-16, MD5, Blowfish, ElGamal, the auth
// blocks and the CD keys behind the C++ forwarders of src/Empire Earth/WONAPI
use ee_won_gui as _;
use ee_won_lobby as _;
use ee_won_net as _;

// the unit registry behind EEUnitHandle<T> and the unit store (ee_units/src/ffi.rs), called by RTSUnit.cpp and
// EEComplexUnit.cpp (EEUnitStoreMoved); its host imports the C++ world calls (EEUnitHost.cpp), absent from a test binary
#[cfg(not(test))]
use ee_sim as _;

/// The combat reads' bridge to the unit store (ee_combat store.rs: ee_combat cannot depend on ee_units, whose host
/// imports C++): the record of the unit object (an `EEUnit*`'s address: ee_units' object index) into `out`; a unit
/// the store has no record of (one out of every player's list) filled from the object by the store's own C++ fill.
/// False for no object (always in a test binary, which has no store's host).
pub fn ee_combat_store_unit_of(object: u64) -> Option<ee_sim::combat::store::EeCombatStoredUnit> {
    #[cfg(not(test))]
    {
        if object == 0 {
            return None;
        }
        let r = match ee_sim::units::store::with_store(|s| s.by_object(object).copied()) {
            Some(r) => r,
            None => {
                let mut r = ee_sim::units::store::EeUnitRecord::default();
                host::ee_combat_host_unit_record(object, &mut r);
                r
            }
        };
        Some(combat_stored(&r))
    }
    #[cfg(test)]
    {
        let _ = object;
        None
    }
}

/// The bridge of the stats (ee_combat store.rs, ee_units stats.rs): the record of the stats object (an
/// `EEUnitClassUpgrade*`'s address, a unit record's `stats`), read in place. None for absent (always
/// in a test binary).
pub fn ee_combat_store_stats_of(object: u64) -> Option<ee_sim::combat::store::EeCombatStoredStats> {
    #[cfg(not(test))]
    {
        let s = ee_sim::units::stats::stats_of(object)?;
        Some(ee_sim::combat::store::EeCombatStoredStats {
            scale: s.scale,
            range: s.range,
            max_velocity: s.max_velocity,
            attack: s.attack,
            flight_time: s.flight_time,
            reload_time: s.reload_time,
            max_hit_points: s.max_hit_points,
            healing_points: s.healing_points,
            armor: s.armor,
            can_fire_over_walls: s.can_fire_over_walls,
        })
    }
    #[cfg(test)]
    {
        let _ = object;
        None
    }
}

/// The bridge of the players' tables (ee_combat store.rs): the table of the player object (an `EEPlayer*`'s address);
/// one without a table read from the object by the C++. None for no object (always in a test binary).
pub fn ee_combat_store_player_of(object: u64) -> Option<ee_sim::combat::store::EeCombatStoredPlayer> {
    #[cfg(not(test))]
    {
        if object == 0 {
            return None;
        }
        let table = match ee_sim::units::players::with_players(|p| p.get(object).copied()) {
            Some(p) => ee_sim::combat::store::EeCombatStoredPlayer { id: p.id, enemies: p.enemies },
            None => {
                let mut t = ee_sim::combat::store::EeCombatStoredPlayer::default();
                host::ee_combat_host_player_table(object, &mut t.id, &mut t.enemies);
                t
            }
        };
        Some(table)
    }
    #[cfg(test)]
    {
        let _ = object;
        None
    }
}

/// The store's C++ fills the bridges fall back on (ee_sim us_fill.rs; declared nowhere else: cbindgen must not).
/// cbindgen:ignore
#[cfg(not(test))]
mod host {
    pub(crate) use ee_sim::units::us_fill::game::ee_combat_host_player_table;
    pub(crate) use ee_sim::units::us_fill::game::ee_combat_host_unit_record;
}

#[cfg(not(test))]
fn combat_stored(r: &ee_sim::units::store::EeUnitRecord) -> ee_sim::combat::store::EeCombatStoredUnit {
    ee_sim::combat::store::EeCombatStoredUnit {
        object: r.object,
        player: r.player,
        id: r.id,
        object_kind: r.object_kind,
        complex: r.complex,
        built: r.built,
        cloakable: r.cloakable,
        cloaked: r.cloaked,
        herd: r.herd,
        container: r.container,
        crusader: r.crusader,
        paratrooper_bomber: r.paratrooper_bomber,
        class_flags: r.class_flags,
        domains: r.domains,
        land_building: r.land_building,
        goal_kind: r.goal_kind,
        tile_x: r.tile_x,
        tile_y: r.tile_y,
        hit_points: r.hit_points,
        unit_type: r.unit_type,
        category: r.category,
        command: r.command,
        location: r.location,
        velocity: r.velocity,
        heal_threshold: r.heal_threshold,
        target_search_timer: r.target_search_timer,
        reload_timer: r.reload_timer,
        rotting_away_time: r.rotting_away_time,
        flight_time: r.flight_time,
        cloak_timer: r.cloak_timer,
        family: r.family,
        cloak_radius: r.cloak_radius,
        resource_amount: r.resource_amount,
        stats: r.stats,
    }
}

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
pub fn ee_rust_init(log: fn(line: &str)) {
    ee_base::panic::install(log);
    // the game's functions the simulation calls (sim_host.rs; ee_sim host.rs)
    #[cfg(not(test))]
    sim_host::register();
    // the combat goals' bodies behind ee_units' goal dispatch (attack unit, attack ground: ee_combat goal_dispatch.rs)
    #[cfg(not(test))]
    ee_sim::units::rust_goal::register_other_goal_kinds(ee_sim::combat::goal_dispatch::rust_goal);
    // the game messages' unit orders through the units lane's bodies (ee_netmsg bodies.rs)
    #[cfg(not(test))]
    ee_sim::netmsg::bodies::register_unit_orders(unit_order);
    // the simulation's effects on the renderer's effect manager (ee_sim world/effects.rs, ee_render sim_effects.rs)
    #[cfg(not(test))]
    ee_sim::world::effects::register(&ee_render::gfx::sim_effects::RENDER_EFFECTS);
    // the random map's statements on the map and its mesh (gamecpp rmap_host.rs)
    #[cfg(not(test))]
    ee_sim::rmap::object::register_game(gamecpp::rmap_host::answer);
    // the continent manager's host: its map passes, players, randoms and regrown trees (continent_host.rs)
    ee_sim::astar::cm_io::ee_astar_cm_set_host(continent_host::host);
    // the random map's loading progress on the loading screen (ee_sim rmap object.rs)
    #[cfg(not(test))]
    ee_sim::rmap::object::register_load_progress(screens::ui_objects::ui_set_load_progress);
    // the world's units by id for ee_sim's bodies (ee_sim world game_hooks.rs)
    #[cfg(not(test))]
    ee_sim::world::game_hooks::register(ee_sim::world::game_hooks::GameHooks {
        world_unit: world_unit_hook,
        after_load: physics::after_load_rust,
        after_load_world: physics::after_load_world_rust,
        rts_free_node: |unit| {
            rts::units::ffi::ee_rts_unit_free_node(core::ptr::with_exposed_provenance_mut::<core::ffi::c_void>(
                unit as usize,
            ))
        },
        rts_reset: |unit| {
            rts::units::ffi::ee_rts_unit_reset(core::ptr::with_exposed_provenance_mut::<core::ffi::c_void>(
                unit as usize,
            ))
        },
        rts_initialize: |unit, linked| {
            rts::units::ffi::ee_rts_unit_initialize(
                core::ptr::with_exposed_provenance_mut::<core::ffi::c_void>(unit as usize),
                linked as i32,
            )
        },
        msg_group_command: |group, target, player_id, command, queue| {
            gamecpp::message::ee_gamecpp_msg_group_command(
                core::ptr::with_exposed_provenance_mut::<core::ffi::c_void>(group as usize),
                core::ptr::with_exposed_provenance_mut::<core::ffi::c_void>(target as usize),
                player_id,
                command,
                queue,
            )
        },
        player_kill_unit: |player, unit| {
            rts::units::ffi::ee_rts_player_kill_unit(
                core::ptr::with_exposed_provenance_mut::<core::ffi::c_void>(player as usize),
                core::ptr::with_exposed_provenance_mut::<core::ffi::c_void>(unit as usize),
                false,
            )
        },
        scenario_world: gamecpp::scenario_world::answer,
        world_read: |caller, f| sim_world::with_world_at(caller, |w| f(w)),
        world_write: |caller, f| sim_world::with_world_mut_at(caller, |w| f(w)),
        world_address: || gamecpp::records::g_world() as u64,
        world_rts_fields: |w| {
            core::ptr::with_exposed_provenance(w as usize + core::mem::offset_of!(gamecpp::global_objects::WorldM, rts))
        },
        world_fields: |w| {
            core::ptr::with_exposed_provenance_mut(
                w as usize + core::mem::offset_of!(gamecpp::global_objects::WorldM, fields),
            )
        },
        world_game_options: |w| w + core::mem::offset_of!(gamecpp::global_objects::WorldM, mGameOptions) as u64,
        world_lobby_options: |w| w + core::mem::offset_of!(gamecpp::global_objects::WorldM, mLobbyOptions) as u64,
        world_units_first: || gamecpp::records::world_units_first() as u64,
        is_world_units_head: |link| gamecpp::app_direct::dummy_head(link as usize) != 0,
        tech_host: tech_tree::host::ee_gamecpp_tech_host,
        physics_ptr: || gamecpp::globals::get!(gPhysics) as usize as u64,
        physics_saved: || {
            let p = gamecpp::globals::get!(gPhysics) as usize;
            if p == 0 {
                core::ptr::null()
            } else {
                core::ptr::with_exposed_provenance(p + core::mem::offset_of!(physics::EePhysicsObject, saved))
            }
        },
        physics_generate: physics::random_generate,
        effect_detail: || gamecpp::global_objects::with_pref(|p| p.mEffectDetail as u32),
        graphic_effect_fields: |fx| {
            core::ptr::with_exposed_provenance(
                fx as usize + core::mem::offset_of!(preload_media::EeGameGraphicEffect, fields),
            )
        },
        graphic_object_fields: |obj| {
            core::ptr::with_exposed_provenance_mut(
                obj as usize + core::mem::offset_of!(preload_media::EeGameGraphicObject, fields),
            )
        },
        sound_sample_id: |sound| preload_media::sound_sample_id(sound as usize),
    });
    // the game's list box classes' overrides (ee_ui listobj.rs EeUiListKind: screens list_kinds.rs)
    #[cfg(not(test))]
    ee_ui::listobj::register_list_kinds(screens::list_kinds::virt);
    // the game's background classes' overrides (ee_ui bgobj.rs EeUiBgKind: screens list_kinds.rs)
    #[cfg(not(test))]
    ee_ui::bgobj::register_bg_kinds(screens::list_kinds::bg_virt);
    // the game's form classes' overrides (ee_ui formobj.rs EeUiFormKind: screens list_kinds.rs)
    #[cfg(not(test))]
    ee_ui::formobj::register_form_kinds(screens::list_kinds::form_virt);
    #[cfg(not(test))]
    ee_ui::formobj::register_form_drop(screens::ui_make::drop_form);
    // the game's control kinds' overrides (ee_ui controlobj.rs EeUiControlKind: the shells', screens list_kinds.rs)
    #[cfg(not(test))]
    ee_ui::controlobj::register_control_kinds(screens::list_kinds::control_virt);
    #[cfg(not(test))]
    ee_ui::ctlslots::register(screens::ctl_slots::slot);
    #[cfg(not(test))]
    ee_ui::ctlslots::register_drop(screens::ctl_slots::drop);
    // the game's UIEvent kinds (ee_ui eventobj.rs EeUiEventKind: screens cpp_events.rs)
    #[cfg(not(test))]
    ee_ui::eventobj::register_event_kinds(screens::cpp_events::event_kind);
    // Rust-owned global objects (was Empire Earth.cpp's EE_CONSTRUCT_GLOBAL; constructed in original link order)
    #[cfg(not(test))]
    // SAFETY: called once at startup before any game thread reads global objects
    unsafe {
        gamecpp::global_objects::init_globals();
    }
    // gTechTree, the database's tree: constructed here (was Empire Earth.cpp's EE_CONSTRUCT_GLOBAL; its storage is
    // global_objects.rs'; never freed, as the process ends with it)
    tech_tree::load::ee_gamecpp_tech_tree_init(tech_tree::objects::global_tree() as *mut core::ffi::c_void);
    // the players' trees: made, freed, copied from gTechTree and saved here (ee_sim tech tree_objects.rs)
    ee_sim::tech::tree_objects::register_tree_bodies(ee_sim::tech::tree_objects::TreeBodies {
        new: tech_tree::objects::player_tree_new,
        delete: tech_tree::objects::player_tree_delete,
        copy_global: tech_tree::objects::player_tree_copy_global,
        file: tech_tree::objects::player_tree_file,
        save_version: tech_tree::objects::save_version,
    });
    // the AI language model HTTP/HTTPS transport on ee_net's Tokio runtime (docs/progress/c2-tokio-plan.md C2.6)
    #[cfg(not(test))]
    ee_sim::ai::llm::register_transport(std::sync::Arc::new(dispatch_llm_request));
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

/// `gWorld.GetUnit(id)` for ee_sim (rts/world.rs).
#[cfg(not(test))]
fn world_unit_hook(id: u32) -> usize {
    rts::world::g_world_unit(id)
}

/// A game message's unit order (ee_netmsg bodies.rs) by the units lane's body for it (ee_units ffi.rs): the sender (or
/// the message's player) and its selection (0 for the orders that take none); a path's point as the body moved it, a
/// hacked unit's class (its bits in `.0`).
#[cfg(not(test))]
fn unit_order(player: u64, group: u64, order: ee_sim::netmsg::bodies::Order) -> ee_sim::netmsg::bodies::OrderResult {
    use ee_sim::netmsg::bodies::Order::*;
    use ee_sim::units::ffi::*;
    let (p, g) = (player as *mut std::ffi::c_void, group as *mut std::ffi::c_void);
    match order {
        AddPatrolPoint { x, y } => ee_units_add_patrol_point(p, g, x, y),
        AttackGround { x, y } => ee_units_attack_ground(p, g, x, y),
        AttackUnit { target, queued, convert } => ee_units_attack_unit(p, g, target, queued, convert),
        BuildUnit { technology, x, y, queued } => ee_units_build_unit(p, g, technology, x, y, queued),
        BuildWall { technology, start, end } => ee_units_build_wall(p, g, technology, start.0, start.1, end.0, end.1),
        CastCalamity { caster, target, x, y, technology } => {
            ee_units_cast_calamity(p, g, caster, target, x, y, technology)
        }
        ClearAirportCommands => ee_units_clear_airport_commands(g),
        DropoffResource { target } => ee_units_dropoff_resource(p, g, target),
        Explore => ee_units_explore(p, g),
        Gather { target, queued } => ee_units_gather(p, g, target, queued),
        HackNewUnit { unit_type, x, y, player_id } => {
            return (f32::from_bits(ee_units_hack_new_unit(p, unit_type, x, y, player_id) as u32), 0.0)
        }
        HealUnit { target } => ee_units_heal_unit(p, g, target),
        LoadGarrison { target } => ee_units_load_garrison(p, g, target),
        LoadTransport { transport, passenger } => ee_units_load_transport(p, g, transport, passenger),
        PathTo { mut x, mut y, facing, forced, rotating, queued, group_movement } => {
            // SAFETY: two locals for the call
            ee_units_path_to(p, g, &mut x, &mut y, facing, forced, rotating, queued, group_movement);
            return (x, y);
        }
        Patrol { target } => ee_units_patrol(p, g, target),
        Repair { target, queued } => ee_units_repair(p, g, target, queued),
        Research { building, technology, five } => ee_units_research_technology(p, g, building, technology, five),
        SetAirportCommand { x, y, command, target, queued } => {
            ee_units_set_airport_command(p, g, x, y, command, target, queued)
        }
        SetRallyGoal { building, x, y, target, queued } => ee_units_set_rally_goal(p, building, x, y, target, queued),
        SmartFarmers { target } => ee_units_smart_farmers(p, g, target),
        StopActiveGroup => ee_units_stop_active_group(g),
        UnloadTransport { x, y } => ee_units_unload_transport(p, g, x, y),
    }
    (0.0, 0.0)
}

// ee_combat's mirrors of ee_units' goal host and block, and the operation numbers it copies
#[cfg(not(test))]
const _: () = {
    use std::mem::{align_of, size_of};
    assert!(
        size_of::<ee_sim::units::rust_goal::EeUnitsGoalIo>()
            == size_of::<ee_sim::combat::goal_objects::EeCombatGoalIo>()
    );
    assert!(
        align_of::<ee_sim::units::rust_goal::EeUnitsGoalIo>()
            == align_of::<ee_sim::combat::goal_objects::EeCombatGoalIo>()
    );
    assert!(
        size_of::<ee_sim::units::rust_goal::EeUnitsGoalHost>()
            == size_of::<ee_sim::combat::goal_objects::EeCombatGoalTable>()
    );
    assert!(ee_sim::units::rust_goal::EE_UNITS_GOAL_SET_PATH_ATTEMPTS == 22);
    assert!(ee_sim::units::rust_goal::EE_UNITS_GOAL_SUITS == 19);
    assert!(ee_sim::units::rust_goal::EE_UNITS_GOAL_DESTROY == 1);
    assert!(ee_sim::units::rust_goal::EE_UNITS_GOAL_HOST_NEW_GOAL == 16);
    assert!(ee_sim::units::rust_goal::EE_UNITS_GOAL_HOST_APPEND == 20);
    assert!(ee_sim::units::rust_goal::EE_UNITS_GOAL_HOST_UNIT_ID == 3);
    assert!(ee_sim::units::rust_goal::EE_UNITS_GOAL_HOST_UNIT_TILE == 4);
    assert!(ee_sim::units::rust_goal::EE_UNITS_GOAL_HOST_HIT_POINTS == 64);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_is_exported_unchanged() {
        assert_eq!(ee_rust_abi_version(), EE_RUST_ABI_VERSION);
    }
}

/// The goal operation tables of ee_units (the generic `EEUGRust`'s bodies, `EE_UNITS_GOAL_*`, and its host's,
/// `EE_UNITS_GOAL_HOST_*`) and ee_combat (its mirrors of the common bodies, `OP_*`; its own bodies,
/// `EE_COMBAT_GOAL_*`; its host operations, `EE_COMBAT_G_*`, the host's default case) share one number space each:
/// a number both crates define for different operations sends one crate's call to the other's body (round 12's
/// `SetPathAttempts` and core round 18's `AddCreatedUnit` were both 20). Read from the sources.
#[cfg(test)]
mod goal_op_tables {
    use std::collections::BTreeMap;

    fn consts(source: &str, prefix: &str) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for line in source.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("pub const ").or_else(|| line.strip_prefix("pub(crate) const ")) else {
                continue;
            };
            let Some((name, value)) = rest.split_once(": i32 = ") else { continue };
            if !name.starts_with(prefix) {
                continue;
            }
            if let Ok(v) = value.trim_end_matches(';').trim().parse::<i64>() {
                out.insert(name.to_string(), v);
            }
        }
        out
    }

    const UNITS: &str = include_str!("../../ee_sim/src/units/rust_goal.rs");
    const DISPATCH: &str = include_str!("../../ee_sim/src/combat/goal_dispatch.rs");
    const OBJECTS: &str = include_str!("../../ee_sim/src/combat/goal_objects.rs");
    const ATTACK: &str = include_str!("../../ee_sim/src/combat/goal_attack.rs");
    const HEAL: &str = include_str!("../../ee_sim/src/combat/goal_heal.rs");

    #[test]
    fn the_crates_goal_operations_do_not_overlap() {
        let all = consts(UNITS, "EE_UNITS_GOAL_");
        let host: BTreeMap<_, _> = all.iter().filter(|(k, _)| k.starts_with("EE_UNITS_GOAL_HOST_")).collect();
        let bodies: BTreeMap<_, _> = all.iter().filter(|(k, _)| !k.starts_with("EE_UNITS_GOAL_HOST_")).collect();
        assert!(host.len() > 20 && bodies.len() > 20, "the tables were not read: {} {}", host.len(), bodies.len());
        // the mirrors: each of combat's OP_* is ee_units' body of the same name, with the same number
        let mirrors = consts(DISPATCH, "OP_");
        assert!(mirrors.len() >= 20);
        for (name, value) in &mirrors {
            let units = format!("EE_UNITS_GOAL_{}", &name[3..]);
            let units = if units == "EE_UNITS_GOAL_REPLACE" { "EE_UNITS_GOAL_REPLACE_UNIT".to_string() } else { units };
            assert_eq!(all.get(&units), Some(value), "{name} mirrors {units}");
        }
        // combat's own bodies and host operations are numbers ee_units does not use
        let mut combat = consts(DISPATCH, "EE_COMBAT_GOAL_");
        combat.extend(consts(DISPATCH, "EE_COMBAT_G_"));
        combat.extend(consts(OBJECTS, "EE_COMBAT_G_"));
        combat.extend(consts(ATTACK, "EE_COMBAT_G_"));
        combat.extend(consts(HEAL, "EE_COMBAT_G_"));
        assert!(combat.len() > 10, "the combat tables were not read: {}", combat.len());
        for (name, value) in &combat {
            for (other, v) in bodies.iter().chain(host.iter()) {
                assert_ne!(value, *v, "{name} = {value} is also {other}");
            }
        }
    }
}

/// The crate ee_app before the restructure.
pub mod app;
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
// the capture's tile sight record, TSGT (TEST ONLY; ee/EESightCapture.h)
pub mod sight_capture;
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
// the table of the game's functions the simulation calls (ee_sim host.rs), registered by ee_rust_init
#[cfg(not(test))]
mod sim_host;
// game-side ownership of the simulation World (Phase 3 WP0)
pub mod sim_world;
// the continent manager's host (was EEAIContinentSave.cpp; player/tech round 8)
pub mod continent_host;
// the next engine's host and the seats' engine (was EECPNext.cpp; player/tech round 8)
pub mod ai_host;
// the EE lobby glue's field ops on the game options' records (R6 WON lobby and network round 41)
pub mod won_glue;
// the WON front-end screens host (R6 WON round 58; was include/ee/EEWonFrontHost.inl)
pub mod won_front;
// direct Rust host ops for the UI test fixture and EE-SIM drivers (TEST ONLY)
pub mod test_fixture;

/// Run `ee-aoc` with process arguments (`argv`, including `argv[0]`).
pub fn run_aoc(args: &[String]) -> i32 {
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
