//! The game's own bodies in Rust over the C++ objects (game core lane, round 7): each C++ call or member a body makes
//! is one host operation ([`EeGameCpp`]), answered by a one-statement case of `ee_gamecpp` / `ee_gamecpp_f`
//! (`src/Empire Earth/Empire Earth/Empire Earth.cpp`; EEGameOps.cpp until game core round 25, whose cases
//! went to Rust: gameops_direct.rs). The pattern of the EE-SIM driver's hosts (`sim_driver::sim_ops`):
//! `p` the object, `a` the integer (and pointer) arguments, `f` the float arguments; a pointer is answered as an
//! integer, a float by `ee_gamecpp_f`.
//!
//! Plain members are read and written in place through the C++ classes' Rust records (`EeUnitsUnitFields`,
//! `EeCalamityFields`, ...: one case answers the base's address). The GE value types cross as their Rust mirrors
//! (`Ge3DPoint`, `GeTransformation`: the C++ casts the pointer back), and their algorithms are ee_base's, the ones the
//! C++ inlines forward to.
//!
//! Every C++ call that writes a capture record is made from Rust in the order the C++ made it.

// the C++'s own casts (`long` and `unsigned long` are 32-bit here, 64-bit on LP64), literals, products and
// loops, kept as written
#![allow(
    clippy::unnecessary_cast,
    clippy::excessive_precision,
    clippy::approx_constant,
    clippy::neg_multiply,
    clippy::assign_op_pattern,
    clippy::needless_range_loop,
    clippy::too_many_arguments
)]

pub mod calamity;
pub mod calamity_capture;
pub mod calamity_objects;
pub mod editor_actions_host;
pub mod game_actions_cpp_host;
pub(crate) mod gameops_direct;
mod gfxops_direct;
pub(crate) use gfxops_direct::window_size as game_window_size;
pub mod graphics;
pub mod message;
pub mod startup;
pub mod state;
pub(crate) mod texture_manager;
pub mod unit_ai_host;
pub mod unit_class_host;
pub mod unit_complex_host;
pub mod world;

// ---- round 9, lane A: the render objects (EERenderObject.cpp, the Graphics Thread's units)
pub mod picker;
pub mod render_object;
//
//

// ---- round 9, lane B: the effects' host and the map (EEEffectHost.cpp, Map)
pub mod calamity_hosts;
pub mod effect_host;
pub mod map;
pub mod minimap;
pub mod pm_host;
pub mod tile;
//
//

// ---- round 9, lane C: the persistent helpers (Persistent)
pub mod persist_parts;
pub mod persist_save;
pub mod persist_world;
pub mod persistent;
pub mod player_alloc;
pub mod player_hosts;
pub mod records;
//
//

// ---- round 9, lane D: the session, the civilization builder and the tech tree (Communications, Civ Builder, Tech Tree)
pub mod server;
pub mod sim_calls;
//
//

// ---- round 9, lane E: the entry points, the start screen, the fixture's host (Empire Earth)
pub mod entry;
pub(crate) mod unit_objs;
//
//

// ---- round 10, lane A: the Graphics Thread (EEGraphics.cpp's RenderTo, EEROUnits.cpp and the other draw units)
pub mod render_to;
pub mod ro_units;
pub mod ro_views;
//

// ---- round 10, lane B: the Database, the Tech Tree's loads and copies, Persistent
pub mod db_media;
pub mod db_text;
pub mod tech_capture;
//
//

// ---- round 10, lane C: Communications, the Civilization Builder's area effects and captures, Calamities, Map
pub mod mrecord;
pub mod msg_capture;
//
//

// ---- round 10, lane D: the Empire Earth directory's managers and utilities
pub mod camera_host;
pub mod cheats;
pub(crate) mod rmap_host;
/// cbindgen:ignore
#[cfg(not(test))]
pub(crate) mod scenario_host;
#[cfg(not(test))]
pub(crate) mod scenario_world;
pub mod utilities;
pub mod weather;
//
//

// ---- round 10, lane E: the entry, the start screen, the test drivers
/// cbindgen:ignore
pub mod saved_games;
/// cbindgen:ignore
pub mod start_screen;
/// cbindgen:ignore
pub mod world_stats;
//
//

// ---- round 11, lane A: the Graphics Thread and the Map
pub mod fx_world;
pub mod map_more;
pub mod ro_lists;
pub mod ro_misc;
pub mod ro_models;
pub mod ro_raster;
pub mod unit_gfx;
pub mod unit_map;
pub mod unit_media;
//
//

// ---- round 11, lane B: the Empire Earth directory's managers, the camera, the app captures
pub mod ambient_io;
pub(crate) mod app_direct;
pub(crate) mod app_direct_ops;
pub mod camera_io;
pub mod music_io;
pub mod options;
pub mod preferences;
pub mod stats_capture;
pub mod stats_history;
//
//

// ---- round 11, lane C: Communications, Calamities, Database, Tech Tree, Persistent
pub mod calamity_io;
pub mod msg_host;
pub mod msg_objs;
pub mod net;
pub mod persist_text;
pub mod session_objs;
// ---- game core round 24: the messages' strings and chat lines (were EEMessage.cpp's cases)
pub mod msg_direct;
pub mod server_direct;
pub mod wstr;
//
//

// ---- round 11, lane E: the test drivers, the entry, the world
//
//

// ---- round 12, fork A: the Graphics Thread and the Map (EECore11OpA)
#[cfg(test)]
mod cpp_consts_tests;
//
//

// ---- round 12, fork B: Player, Physics Thread, Data Pre-Loading, Campaign, Random Map (EECore11OpE)
//
//

// ---- round 12, fork C: Communications, Calamities, Database, Tech Tree, Persistent (EECore11OpC)
//
//

// ---- round 12, fork D: the Empire Earth directory (EECore11OpB)
//
/// cbindgen:ignore
pub mod globals;
pub mod posix_main;
pub mod teams;
/// cbindgen:ignore
pub mod window_pump;
//

// ---- round 13, fork A: the Empire Earth directory's start-up, globals and managers (EEStartupOp)
//
pub mod global_objects;
//

// ---- round 13, fork B: the world, the game state, Physics Thread, Player, Random Map, Campaign, Data Pre-Loading (EECore11OpE)
//
//

// ---- round 13, fork C: the test drivers, the actions, the Graphics Thread and the Map (EECore9OpA)
//
pub mod rast;
//

// ---- round 13, fork D: Communications, Persistent, Database, Tech Tree, Calamities, Civilization Builder (EECore11OpC2)
//
//

use ee_base::math::types::{Ge3DPoint, GeTransformation};

/// The host operations. Each names the C++ it runs (see Empire Earth.cpp for the exact call).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGameCpp {
    // External-caller variants retained only for screens/ (and shared screens/ call sites).
    CommDelete = 3,
    CommDeleteDetached,
    EntryClientStartThreads = 6,
    EntryDeleteCommunicationsKeep,
    EntryDereferenceEvent,
    EntryNewClient,
    EntryNewServer,
    EntryOptionsWriteLock,
    EntryOptionsWriteUnlock,
    FileSpecCreate,
    FileSpecNew,
    FileSpecSetStartupData,
    FileSpecSetVolumeStartup,
    FwGeffDeref,
    FwGeffLoad,
    FwGeffRef,
    FwGeffUnload,
    FxFileSpecDelete,
    MemFileDelete = Self::FxFileSpecDelete as u32 + 2,
    MemFileNew,
    OptPlayer,
    PlAddPendingUnits,
    PlLoadButtons,
    PlUnloadClassButtons,
    PlUnloadClassMedia,
}

pub use EeGameCpp as O;

/// An object as the host passes it (a C++ pointer; 0 is NULL).
pub type P = usize;

/// Player `pl`'s `mColor` (red, green, blue; its `EeUnitsPlayerObjects` record).
pub fn pcolor(pl: P) -> [f32; 3] {
    let c = pobj(pl).mColor;
    [c.red, c.green, c.blue]
}

/// Player `pl`'s pointer members in place (`EeUnitsPlayerObjects`, a base of `EEPlayer`: ee_sim player_objects.rs).
pub fn pobj<'a>(pl: P) -> &'a mut ee_sim::units::player_objects::EeUnitsPlayerObjects {
    // SAFETY: a live player (an `EEPlayer*` the caller holds), read or written in place on the thread that owns it
    records::at_head_mut(ee_sim::world::player_fields::objects_of(pl as u64) as P, 0)
}

/// Computer player `cp`'s record (`EeCpFields`), read or written in place (`cp` a live `EEComputerPlayer*`).
pub fn cpf<'a>(cp: P) -> &'a mut ee_sim::cp::fields::EeCpFields {
    records::cp_fields_mut(cp)
}

/// Computer player `cp`'s pointer members and engine (`EeCpObjects`), read or written in place.
pub fn cpo<'a>(cp: P) -> &'a mut ee_sim::cp::objects::EeCpObjects {
    // SAFETY: as `cpf`
    records::at_head_mut(ee_sim::cp::objects::objects_of(cp as u64) as P, 0)
}

/// `EEUnit::Reference()` on a unit (its head's counter; were EEContagionManager.cpp's `CgUnitReference`).
pub(crate) fn unit_reference(u: P) {
    // SAFETY: the callers hand live units
    ee_sim::units::cu_fwd_view::unit_reference(u as u64)
}

/// `EEUnit::Dereference()` on a unit (the count down, or its `LastDereference`; were `CgUnitDereference`).
pub(crate) fn unit_dereference(u: P) {
    // SAFETY: as `unit_reference`
    ee_sim::units::cu_fwd_view::unit_dereference(u as u64)
}

enum HostCmd<'a> {
    ReleaseCounted(P),
    ReferenceCounted(P),
    FwriteBytes(P, &'a [u8]),
    Fflush(P),
    UckDispatch(usize, P, u64, i64, i64, *mut f32),
    #[cfg(not(test))]
    RastClear(usize, ee_base::math::types::GeRectangle),
    EffectQueuesDraw(u32),
    #[cfg(not(test))]
    DeleteUiManager(*mut std::ffi::c_void),
    #[cfg(not(test))]
    UiEditorClearSelection,
    PlatMessageShow(*const std::ffi::c_char, *const std::ffi::c_char, u32),
    TexpackSet(*const std::ffi::c_char, u32, u32),
    #[cfg(not(test))]
    CurrentThreadId,
    CppObjCounted(usize),
    CppObjPlain(usize),
}

fn exec_host(cmd: HostCmd<'_>) -> isize {
    // SAFETY: each arm operates on live engine/GE/DX7/sim handles owned by the game globals or caller
    unsafe {
        match cmd {
            HostCmd::ReleaseCounted(p) => {
                ee_render::ge::cppobj::release(p);
                0
            }
            HostCmd::ReferenceCounted(p) => {
                ee_base::util::refcount::reference(core::ptr::with_exposed_provenance_mut(p));
                0
            }
            HostCmd::FwriteBytes(file, bytes) => {
                libc::fwrite(bytes.as_ptr().cast(), 1, bytes.len(), file as *mut libc::FILE);
                0
            }
            HostCmd::Fflush(file) => libc::fflush(core::ptr::with_exposed_provenance_mut(file)) as isize,
            HostCmd::UckDispatch(op, class, u, i0, i1, out) => {
                ee_sim::units::uck_dispatch::game::ee_units_uck_dispatch(
                    op,
                    core::ptr::with_exposed_provenance_mut(class),
                    core::ptr::null_mut(),
                    u,
                    i0,
                    i1,
                    out,
                ) as isize
            }
            #[cfg(not(test))]
            HostCmd::RastClear(surf, rect) => {
                use ee_render::dx7::gx::{RawGx, RawHost};
                use ee_render::dx7::surfobj::EeDx7Surface;
                EeDx7Surface::clear(
                    ee_render::ge::cppobj::counted::<EeDx7Surface>(surf),
                    &mut RawGx,
                    &mut RawHost,
                    Some(rect),
                    [0.0; 3],
                    1.0,
                );
                0
            }
            HostCmd::EffectQueuesDraw(kind) => {
                ee_render::gfx::effect_obj::ee_gfx_effect_queues_draw(kind);
                0
            }
            #[cfg(not(test))]
            HostCmd::DeleteUiManager(mgr) => {
                crate::screens::ui_make::ui_manager_delete(mgr);
                0
            }
            #[cfg(not(test))]
            HostCmd::UiEditorClearSelection => {
                crate::screens::editor_form_ffi::sefm_call(
                    crate::screens::editor_form::EE_SCREENS_SEFM_CLEAR_SELECTION,
                    0,
                    0,
                    None,
                );
                0
            }
            HostCmd::PlatMessageShow(title, text, flags) => {
                ee_base::plat_core::message::PlatMessageShow(title, text, flags);
                0
            }
            HostCmd::TexpackSet(dir, shift, drop) => {
                ee_render::ge::manager_ffi::ee_ge_texpack_set(dir, shift as i32, drop as i32);
                0
            }
            #[cfg(not(test))]
            HostCmd::CurrentThreadId => ee_base::plat_sys::thread::imp::current_thread_id() as isize,
            HostCmd::CppObjCounted(p) => ee_render::ge::cppobj::counted::<std::ffi::c_void>(p) as isize,
            HostCmd::CppObjPlain(p) => ee_render::ge::cppobj::plain::<std::ffi::c_void>(p) as isize,
        }
    }
}

pub(crate) fn plat_message_show(title: *const std::ffi::c_char, text: *const std::ffi::c_char, flags: u32) {
    exec_host(HostCmd::PlatMessageShow(title, text, flags));
}
pub(crate) fn gfx_resume_pause(resume: bool) {
    #[cfg(not(test))]
    crate::rts::graphics::request_pause(!resume);
    #[cfg(test)]
    let _ = resume;
}
pub(crate) fn texpack_set(dir: *const std::ffi::c_char, shift: i32, drop: i32) {
    exec_host(HostCmd::TexpackSet(dir, shift as u32, drop as u32));
}
pub(crate) fn campaign_load_file(campaign: P, file_str: P, err: P) -> bool {
    crate::campaign::campaign_load(campaign, &wstr::bytes(file_str), err, false)
}
pub(crate) fn urandom_int(rng: &mut ee_base::random::EeURandom, lo: i32, hi: i32) -> i32 {
    rng.generate_int(lo, hi)
}
#[cfg(not(test))]
pub(crate) fn current_thread_id() -> u32 {
    exec_host(HostCmd::CurrentThreadId) as u32
}
/// Releases a `UReferenceCounter`-backed object (`Dereference()`).
pub(crate) fn release_counted(p: P) {
    exec_host(HostCmd::ReleaseCounted(p));
}

/// Increments a `UReferenceCounter`-backed object's reference count (`Reference()`).
pub(crate) fn reference_counted(p: P) {
    exec_host(HostCmd::ReferenceCounted(p));
}

/// Loads or unloads an `EEMedia` handle (`EEGraphicObject` / `EESoundObject` / etc.).
pub(crate) fn media_load(p: P, load: bool) -> i32 {
    crate::preload_media::media_load_inner(p, load)
}

/// Loads or unloads a sound object by sound-table index.
pub(crate) fn sound_object_load(id: i32, load: bool) {
    let s = crate::preload_media::sound_get(id as u32);
    if s != 0 {
        media_load(s, load);
    }
}

/// `FSFile::Create` on a live file spec handle.
pub(crate) fn cpp_file_create(p: P) -> i64 {
    ee_base::fs::CppFile(core::ptr::with_exposed_provenance_mut(p)).create() as i64
}

/// `FSMemFile::Length` on a live memory file handle.
#[cfg(test)]
pub(crate) fn mem_file_length(p: P) -> u32 {
    let mut len = 0u32;
    ee_base::fs::CppFile(core::ptr::with_exposed_provenance_mut(p)).length(&mut len);
    len
}

/// Only the initialized part of the file can be read, and only during this call.
pub(crate) fn with_mem_bytes<R>(p: P, read: impl FnOnce(&[u8]) -> R) -> R {
    let file = records::ref_of(p as *const ee_base::fs::spec::EeFsMemFileObj);
    read(file.state().contents())
}

/// Rewinds an `FSFile` handle to byte offset 0 (`kFileOriginBegin`).
pub(crate) fn cpp_file_rewind(p: P) {
    ee_base::fs::CppFile(core::ptr::with_exposed_provenance_mut(p)).set_position(0, 0, false);
}

/// Reads bytes from an `FSFile` handle.
pub(crate) fn cpp_file_read_bytes(p: P, buf: &mut [u8]) -> i32 {
    ee_base::fs::CppFile(core::ptr::with_exposed_provenance_mut(p)).as_file_mut().read_bytes(buf).0 as i32
}

/// Writes bytes to an `FSFile` handle.
pub(crate) fn cpp_file_write_bytes(p: P, buf: &[u8]) -> i32 {
    ee_base::fs::CppFile(core::ptr::with_exposed_provenance_mut(p)).as_file_mut().write_bytes(buf).0 as i32
}

/// Allocates a new `GEBitmap` handle.
pub(crate) fn new_bitmap() -> P {
    ee_render::ge::cppobj::made::ee_ge_bitmap_make() as P
}

/// Whether the scenario editor brush highlight is shown.
pub(crate) fn brush_highlight_shown() -> bool {
    #[cfg(not(test))]
    {
        crate::screens::editor_form_ffi::editor_snapshot().brush.shown
    }
    #[cfg(test)]
    false
}

/// Whether unit `u` is a complex unit currently marked as a foundation.
pub(crate) fn is_foundation(u: P) -> bool {
    let cx = records::complex_of(u);
    cx != 0 && records::cx(cx).mIsFoundation
}

/// Sets player `pl`'s color and shade color from the player color table at `color_index`.
pub(crate) fn set_player_color(pl: P, color_index: usize) {
    let mut c = [0.0f32; 3];
    ee_data::tables::ee_data_player_color(color_index, 0, &mut c);
    let po = pobj(pl);
    ee_sim::units::player_rest::set_player_color(&mut po.mColor, &mut po.mShadeColor, c);
}

/// Loads graphic effect table entry `index` (`EEGraphicEffect::Load`).
pub(crate) fn gfx_effect_load(index: u32, on_demand: bool) {
    let eff = ee_render::gfx::geffect_table::ee_gfx_geffect_get(index) as usize;
    if eff != 0 {
        crate::preload_media::effect_load(eff, on_demand);
    }
}

/// Unloads graphic effect table entry `index` (`EEGraphicEffect::Unload`).
pub(crate) fn gfx_effect_unload(index: u32) {
    let eff = ee_render::gfx::geffect_table::ee_gfx_geffect_get(index) as usize;
    if eff != 0 {
        crate::preload_media::effect_unload(eff);
    }
}

/// Writes `bytes` to a C `FILE*` stream (`fwrite`).
pub(crate) fn fwrite_bytes(file: P, bytes: &[u8]) {
    if file != 0 && !bytes.is_empty() {
        exec_host(HostCmd::FwriteBytes(file, bytes));
    }
}

/// Flushes a C `FILE*` stream (`fflush`).
pub(crate) fn fflush_stream(file: P) {
    if file != 0 {
        exec_host(HostCmd::Fflush(file));
    }
}

/// Generates a uniform float in `[0, 1)` from a live `EeURandom`.
pub(crate) fn urandom_generate(rng: &mut ee_base::random::EeURandom) -> f32 {
    rng.generate()
}

/// `gPhysics->mRandom.Generate()`.
pub(crate) fn physics_random() -> f32 {
    crate::rts::physics::random(globals::get!(gPhysics) as usize)
}

/// Current local time of day.
pub(crate) fn time_of_day() -> ee_base::time::EeTimeOfDay {
    ee_base::time::time_of_day()
}

/// Dispatches a unit-class body call (`ee_units_uck_dispatch`).
pub(crate) fn uck_dispatch(op: usize, class: P, u: u64, i0: i64, i1: i64, out: *mut f32) -> i64 {
    exec_host(HostCmd::UckDispatch(op, class, u, i0, i1, out)) as i64
}

/// Saves or loads a calamity (`ee_gamecpp_calamity_io`).
pub(crate) fn calamity_io_call(calamity: P, file: P, loading: bool) -> i32 {
    calamity_io::ee_gamecpp_calamity_io(
        core::ptr::with_exposed_provenance_mut(calamity),
        core::ptr::with_exposed_provenance_mut(file),
        loading,
    )
}

pub fn h(op: O, p: P, a: &[i64]) -> i64 {
    hf(op, p, a, &[])
}

/// An operation with integer and float arguments (retained for external `screens/` callers).
pub fn hf(op: O, p: P, a: &[i64], _f: &[f32]) -> i64 {
    let a0 = a.first().copied().unwrap_or(0);
    let a1 = a.get(1).copied().unwrap_or(0);
    let a2 = a.get(2).copied().unwrap_or(0);
    match op {
        O::CommDelete | O::EntryDeleteCommunicationsKeep => {
            comm_delete(false);
            0
        }
        O::CommDeleteDetached => {
            comm_delete(true);
            0
        }
        O::EntryClientStartThreads => {
            entry_client_start_threads();
            0
        }
        O::EntryDereferenceEvent | O::FwGeffDeref => {
            release_counted(p);
            0
        }
        O::EntryNewClient => {
            entry_new_client();
            0
        }
        O::EntryNewServer => {
            entry_new_server();
            0
        }
        O::EntryOptionsWriteLock => {
            entry_options_write_lock(true);
            0
        }
        O::EntryOptionsWriteUnlock => {
            entry_options_write_lock(false);
            0
        }
        O::FileSpecCreate => cpp_file_create(p),
        O::FileSpecNew => file_spec_new() as i64,
        O::FileSpecSetStartupData => {
            set_directory_startup(p, if a0 != 0 { b"data\\Saved Games\\" } else { b"data\\Scenarios\\" });
            0
        }
        O::FileSpecSetVolumeStartup => {
            set_volume_startup(p);
            0
        }
        O::FwGeffLoad => {
            crate::preload_media::effect_load(p, a0 != 0);
            0
        }
        O::FwGeffRef => {
            reference_counted(p);
            0
        }
        O::FwGeffUnload => {
            crate::preload_media::effect_unload(p);
            0
        }
        O::FxFileSpecDelete => {
            file_spec_delete(p);
            0
        }
        O::MemFileNew => persistent::MemFile::new_with(a0 as usize, a1 != 0, a2 as usize).into_raw() as i64,
        O::MemFileDelete => {
            persistent::MemFile::free_handle(p);
            0
        }
        O::OptPlayer => global_objects::opt_slot(p, a0 as u32) as i64,
        O::PlAddPendingUnits => {
            app_direct_ops::pl_add_pending_units(p, a0 != 0, a1 != 0);
            0
        }
        O::PlLoadButtons => {
            player_class_media(p, a0 as i32, ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS);
            0
        }
        O::PlUnloadClassMedia => {
            player_class_media(p, a0 as i32, ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD);
            0
        }
        O::PlUnloadClassButtons => {
            player_class_media(p, a0 as i32, ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS);
            0
        }
    }
}

/// `player->GetName()`: the player's name (empty for no player).
pub fn player_name(pl: P) -> Vec<u8> {
    ee_sim::units::player_objects::player_name(pl as u64)
}

pub fn hp(op: O, p: P, a: &[i64]) -> P {
    h(op, p, a) as P
}

/// A pointer to a Rust value the C++ reads or writes for the call's duration (as an argument).
pub fn ptr<T>(x: &mut T) -> i64 {
    x as *mut T as usize as i64
}

/// A pointer to a Rust value the C++ only reads.
pub fn cptr<T>(x: &T) -> i64 {
    x as *const T as usize as i64
}

/// A pointer argument.
pub fn pa(p: P) -> i64 {
    p as i64
}

/// A C++ object the Rust made (its `new` op) and deletes when it goes (its `delete` op, on the object).
pub struct Owned(pub P, O);

impl Owned {
    pub fn new(make: O, delete: O) -> Owned {
        Owned(hp(make, 0, &[]), delete)
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        h(self.1, self.0, &[]);
    }
}

/// An owned native handle freed by a direct typed Rust drop function.
pub(crate) struct OwnedPtr(pub P, fn(P));

impl OwnedPtr {
    pub(crate) fn new(p: P, free_fn: fn(P)) -> Self {
        Self(p, free_fn)
    }
}

impl Drop for OwnedPtr {
    fn drop(&mut self) {
        (self.1)(self.0);
    }
}

/// Locks or unlocks `gWorld.mLobbyOptions`'s write lock.
pub(crate) fn entry_options_write_lock(lock: bool) {
    let slot =
        records::g_world() + core::mem::offset_of!(global_objects::WorldM, mLobbyOptions) + global_objects::OPT_LOCK;
    let l = ts_lock(*records::at_head_mut::<P>(slot, 0));
    if lock {
        l.write_lock(&ee_base::ts::PlatHost);
    } else {
        l.write_unlock(&ee_base::ts::PlatHost);
    }
}

/// Allocates a new `FSArchive` handle.
pub(crate) fn archive_new() -> P {
    #[cfg(not(test))]
    {
        crate::screens::fs_direct::archive_new()
    }
    #[cfg(test)]
    0
}

/// Frees an `FSArchive` handle.
pub(crate) fn archive_delete(p: P) {
    #[cfg(not(test))]
    crate::screens::fs_direct::archive_delete(p);
    #[cfg(test)]
    let _ = p;
}

/// Allocates a new `FSFileSpec` handle.
pub(crate) fn file_spec_new() -> P {
    ee_base::fs::path_obj::spec_object_new() as P
}

/// Frees an `FSFileSpec` or `FSMemFile` handle via `delete_found_file_handle`.
pub(crate) fn file_spec_delete(p: P) {
    if p != 0 {
        ee_base::fs::path_obj::delete_found_file_handle(p);
    }
}

/// Sets a file spec's volume to the startup volume.
pub(crate) fn set_volume_startup(spec: P) {
    #[cfg(not(test))]
    crate::screens::fs_direct::set_volume_startup(core::ptr::with_exposed_provenance_mut(spec));
    #[cfg(test)]
    let _ = spec;
}

/// Allocates a new `UWideString` handle.
pub(crate) fn str_new() -> P {
    Box::into_raw(Box::new(ee_base::ustring::EeUWideStringObj::new())) as P
}

/// Frees a `UWideString` handle allocated by `str_new`.
pub(crate) fn str_free(p: P) {
    let mut obj = take_boxed::<ee_base::ustring::EeUWideStringObj>(p);
    wstr::free_wide(&mut obj);
}

/// Loads or unloads a player's class media/buttons.
pub(crate) fn player_class_media(pl: P, class_id: i32, op: i32) {
    ee_sim::units::host_fwd::player_class_media(pl as u64, class_id, op);
}

/// Sets `gMouse`'s position and clamps to its bounds.
pub(crate) fn mouse_set_position_xy(x: f32, y: f32) {
    ee_render::gfx::input_views::set_mouse_position(ee_base::records::Ge2DPoint { x, y });
}

/// Quits the data preloading thread.
pub(crate) fn preload_shutdown() {
    crate::preload::shutdown();
}

/// Write the same prefix as fputs, bounded by the borrowed string.
pub(crate) fn write_dump_text(file: P, text: &str) {
    fwrite_bytes(file, text.split('\0').next().unwrap_or_default().as_bytes());
}

/// Frees `gArtificialIntelligence`.
pub(crate) fn delete_artificial_intelligence() {
    let ptr = globals::swap!(gArtificialIntelligence, core::ptr::null_mut());
    if !ptr.is_null() {
        drop(take_boxed::<u8>(ptr as P));
    }
}

/// Frees `gCheatCodes`.
pub(crate) fn delete_cheat_codes() {
    let ptr = globals::swap!(gCheatCodes, core::ptr::null_mut());
    if !ptr.is_null() {
        let outer = take_boxed::<*mut ee_sim::app::cheats::EeAppCheats>(ptr as P);
        if !(*outer).is_null() {
            drop(take_boxed::<ee_sim::app::cheats::EeAppCheats>(*outer as P));
        }
    }
}

#[repr(C)]
struct OptPlayerObj {
    fields: ee_sim::app::options_fields::EeAppOptionsPlayerFields,
    name: ee_base::ustring::EeUWideStringObj,
}

/// Allocates a default `EEGameOptionsPlayer` handle.
pub(crate) fn options_player_new() -> P {
    let slot = Box::new(OptPlayerObj {
        fields: crate::app::game_options::player_default(),
        name: ee_base::ustring::EeUWideStringObj::from_bytes(b""),
    });
    Box::into_raw(slot) as P
}

/// Frees an `EEGameOptionsPlayer` handle.
pub(crate) fn options_player_delete(p: P) {
    if p != 0 {
        drop(take_boxed::<OptPlayerObj>(p));
    }
}

/// Starts the network client threads.
pub(crate) fn entry_client_start_threads() {
    ee_net::net::ffi_client::ee_net_cl_start_threads(net::global().client);
}

/// Replaces `world.mMap`, deleting any previous map.
pub(crate) fn world_set_map(w: P, map: P) {
    let rts = records::world_rts(w);
    let old = rts.mMap as P;
    if old != 0 {
        app_direct_ops::st_delete_map(old);
    }
    rts.mMap = core::ptr::with_exposed_provenance_mut(map);
}

/// Deletes an `EEEnvironmentManager` handle.
pub(crate) fn delete_environment(p: P) {
    if p != 0 {
        weather::ee_gamecpp_env_delete_storms(core::ptr::with_exposed_provenance_mut(p));
        drop(take_boxed::<ee_sim::records::EeEnvironmentFields>(p));
    }
}

/// Allocates a new `EEScenarioManager` handle.
pub(crate) fn new_scenario_manager() -> P {
    #[cfg(not(test))]
    {
        app_direct_ops::scenario_manager_new() as P
    }
    #[cfg(test)]
    0
}

/// Creates a new client communications object in `gCommunications`.
pub(crate) fn entry_new_client() {
    globals::set!(gCommunications, session_objs::client_new());
}

/// Creates a new server communications object in `gCommunications`.
pub(crate) fn entry_new_server() {
    let adapter = global_objects::with_pref(|p| p.mNetworkAdapter as u32);
    globals::set!(gCommunications, session_objs::server_new(b"EEName", adapter, 0, 0, true, true));
}

/// Deletes `gCommunications` (clearing the global when `detach` is true).
pub(crate) fn comm_delete(detach: bool) {
    let c =
        if detach { globals::swap!(gCommunications, core::ptr::null_mut()) } else { globals::get!(gCommunications) };
    session_objs::comms_delete(c as P);
}

pub(crate) use crate::campaign::{campaign_delete, campaign_new};

/// Deletes `gGraphics`.
pub(crate) fn gfx_delete() {
    #[cfg(not(test))]
    {
        let ptr = globals::swap!(gGraphics, core::ptr::null_mut());
        if !ptr.is_null() {
            crate::rts::graphics::destruct_direct(ptr as usize);
            drop(take_boxed::<crate::rts::graphics::EeRtsGraphicsFields>(ptr as P));
        }
    }
}

/// Computes sound attenuation/pan/pitch at `at` for `volume`.
pub(crate) fn compute_sound(volume: f32, at: [f32; 3]) -> [f32; 3] {
    ee_sim::units::uu_ffi::ee_units_uu_compute_sound(volume, at)
}

/// Sets `gViewport`'s view rectangle.
pub(crate) fn viewport_set_view_rect(rect: &ee_base::math::types::GeRectangle) {
    let vp =
        records::at_head_mut::<ee_render::geval::viewport::GeViewport>(global_objects::gViewport.as_mut_ptr() as P, 0);
    ee_render::geval::viewport_ffi::ee_ge_viewport_set_view_rectangle(vp, rect);
}

pub(crate) enum ColorTarget {
    Display,
    Texture,
}

/// Queries 32-bit support on the selected screen.
pub(crate) fn screen_supports_32(target: ColorTarget, sid: u32) -> bool {
    #[cfg(not(test))]
    {
        rast::rast_on(sid)
            .with_display(|display| match target {
                ColorTarget::Display => display.device32,
                ColorTarget::Texture => display.texture32,
            })
            .unwrap_or(false)
    }
    #[cfg(test)]
    {
        let _ = (target, sid);
        false
    }
}

/// Clears the primary (`secondary=false`) or secondary (`secondary=true`) surface of `screen` to black.
pub(crate) fn rast_clear(secondary: bool, screen: u32, rect: &ee_base::math::types::GeRectangle) {
    #[cfg(not(test))]
    {
        let r = rast::rast_on(screen);
        let surf = if secondary { r.secondary_surface() } else { r.primary_surface() } as usize;
        exec_host(HostCmd::RastClear(surf, *rect));
    }
    #[cfg(test)]
    let _ = (secondary, screen, rect);
}

/// Loads or unloads a player's unit-class upgrade media.
pub(crate) fn pl_upgrade_media(pl: P, idx: usize, load: bool, on_demand: i32) {
    let upg = ee_sim::units::player_upgrades::at(pl as u64, idx);
    if upg != 0 {
        let op = if load {
            ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD
        } else {
            ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD
        };
        ee_sim::units::upgrade_media::game::ee_units_upgrade_media(
            upg,
            op,
            if load { on_demand } else { 0 },
            pl as u64,
            0,
        );
    }
}

/// OS window actions on `gGameWindow`: 0=hide, 1=raise, 2=set_fixed_size, 3=text_input_start.
pub(crate) fn window_os_op(op: u8) {
    #[cfg(not(test))]
    {
        use ee_base::plat_winit::exports as platform;
        let os = platform::token();
        if globals::get!(gGameWindow).is_null() || os.is_null() {
            return;
        }
        match op {
            0 => platform::PlatWindowShow(os, 0),
            1 => platform::PlatWindowRaise(os),
            2 => platform::PlatWindowSetFixedSize(os, 1),
            3 => platform::PlatTextInputStart(os, 0, 0, 0, 0),
            _ => {}
        }
    }
    #[cfg(test)]
    let _ = op;
}

/// Returns a shared reference to a live `EeTsLock` handle.
pub(crate) fn ts_lock<'a>(lock: P) -> &'a ee_base::ts::EeTsLock {
    records::at_head_mut::<ee_base::ts::EeTsLock>(lock, 0)
}

/// Returns a shared reference to a live `EeTsSection` handle.
pub(crate) fn ts_section<'a>(sec: P) -> &'a ee_base::ts::EeTsSection {
    records::at_head_mut::<ee_base::ts::EeTsSection>(sec, 0)
}

/// Reclaims a `Box<T>` previously leaked with `Box::into_raw`.
pub(crate) fn take_boxed<T>(p: P) -> Box<T> {
    // SAFETY: `p` was created by `Box::into_raw::<T>` and is uniquely owned here
    unsafe { Box::from_raw(core::ptr::with_exposed_provenance_mut::<T>(p)) }
}

/// Returns the inner Rust object of a `UReferenceCounter`-backed `cppobj` handle.
pub(crate) fn cppobj_counted<T>(p: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(exec_host(HostCmd::CppObjCounted(p)) as usize)
}

/// Returns the inner Rust object of a plain `cppobj` handle.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn cppobj_plain<T>(p: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(exec_host(HostCmd::CppObjPlain(p)) as usize)
}

/// Draws queued graphic effects of `kind` (`ee_gfx_effect_queues_draw`).
pub(crate) fn effect_queues_draw(kind: u32) {
    // Queue 3 is EEE3DGoal's 2D text overlay (R3.7 in-world 2D); queues 2, 4, 5, 6 are 3D effects (R3.6).
    let record = kind != 3;
    if record {
        ro_models::scene_effects(true);
    }
    exec_host(HostCmd::EffectQueuesDraw(kind));
    if record {
        ro_models::scene_effects(false);
    }
}

/// Acquires or releases [`crate::sim_world::WorldCell`] for reading.
pub(crate) fn world_read_lock(lock: bool) {
    if !crate::sim_world::is_lock_ready() {
        return;
    }
    if lock {
        crate::sim_world::read_lock();
    } else {
        crate::sim_world::read_unlock();
    }
}

/// Acquires or releases [`crate::sim_world::WorldCell`] for writing.
pub(crate) fn world_write_lock(lock: bool) {
    if !crate::sim_world::is_lock_ready() {
        return;
    }
    if lock {
        crate::sim_world::write_lock();
    } else {
        crate::sim_world::write_unlock();
    }
}

/// RAII shared read guard on [`crate::sim_world::WorldCell`]: acquires a read lock only when the
/// lock is active and the calling thread does not already hold a read or write guard on `World`.
pub(crate) struct WorldReadGuard {
    acquired: bool,
}

impl WorldReadGuard {
    pub(crate) fn acquire() -> Self {
        if !crate::sim_world::is_lock_ready() || crate::sim_world::is_locked_on_current_thread() {
            return Self { acquired: false };
        }
        crate::sim_world::read_lock();
        Self { acquired: true }
    }
}

impl Drop for WorldReadGuard {
    fn drop(&mut self) {
        if self.acquired {
            crate::sim_world::read_unlock();
        }
    }
}

/// Runs `f` while holding a scoped shared read guard on `World`.
pub(crate) fn with_world_read_lock<R>(f: impl FnOnce() -> R) -> R {
    let _guard = WorldReadGuard::acquire();
    f()
}

/// Enters or leaves `gWorld.mGhostUnitsLock`.
pub(crate) fn ghost_lock(enter: bool) {
    let s = ts_section(records::g_fields().mGhostUnitsLock as P);
    if enter {
        s.enter(&ee_base::ts::PlatHost);
    } else {
        s.leave(&ee_base::ts::PlatHost);
    }
}

/// `gOrthographicView`.
pub(crate) fn orthographic() -> bool {
    global_objects::with_pref(|p| p.mB5D6)
}

/// `unit->GetUnitID()` (0 for no unit).
pub(crate) fn unit_id(unit: P) -> i64 {
    if unit == 0 {
        0
    } else {
        records::with_unit(unit, |u| u.rts.mUnitID as i64)
    }
}

/// `player->GetPlayerID()`.
pub(crate) fn player_id(pl: P) -> i64 {
    records::pl_rts_mut(pl).mPlayerID as i64
}

/// `EEUnitCast<EEComplexUnit>(u)`.
pub(crate) fn complex_cast(u: P) -> P {
    if u == 0 {
        return 0;
    }
    let kind = records::with_unit(u, |unit| unit.rts.mObjectKind.mValue as usize);
    if ee_sim::units::kinds::EE_UNIT_OBJECT_KINDS[kind] & ee_sim::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT != 0 {
        u
    } else {
        0
    }
}

/// `unit->GetUnitClass()`'s record.
pub(crate) fn unit_class_of<'a>(unit: P) -> &'a ee_sim::world::unit_class_fields::EeUnitsUnitClassFields {
    records::uc(records::unit_class(unit))
}

/// `cx->mPhysicalModel.frame`.
pub(crate) fn physical_frame(cx: P) -> u32 {
    records::with_unit(cx, |u| u.physical_model.frame)
}

/// `cx->mPhysicalModel.scale`.
pub(crate) fn physical_scale(cx: P) -> f32 {
    records::with_unit(cx, |u| u.physical_model.scale)
}

/// `group->GetUnit(i)`.
pub(crate) fn group_unit(g: P, i: i32) -> P {
    ee_sim::units::group_host::ee_units_group_unit(g as *mut ee_sim::units::group_obj::EeUnitsGroup, i) as P
}

/// `cx->mGoalQueues[index].mGoals`.
pub(crate) fn goal_queue<'a>(cx: P, index: usize) -> &'a ee_sim::units::goals::EeUnitsGoalQueue {
    records::at_head_mut(ee_sim::units::goals::unit_queues(cx as u64)[index] as P, 0)
}

/// `EERustGoalCast(goal, kind)`: returns `goal` when it is of `kind`, else 0.
pub(crate) fn goal_cast(goal: P, kind: u8) -> P {
    if goal != 0 && ee_sim::units::goal_obj::goal_kind_at(goal) == kind {
        goal
    } else {
        0
    }
}

/// Reads a location goal's 3D point (`EE_UNITS_GOAL_LOCATION`).
pub(crate) fn goal_location(goal: P) -> ee_base::records::Ge3DPoint {
    let mut pt = [0.0f32; 3];
    ee_sim::units::goal_calls::ee_units_goal_point(
        ee_sim::units::rust_goal::EE_UNITS_GOAL_LOCATION,
        goal as u64,
        0,
        &mut pt,
        true,
    );
    ee_base::records::Ge3DPoint { x: pt[0], y: pt[1], z: pt[2] }
}

/// A packed snapshot of a locked 32-bit GE surface.
pub(crate) fn surface_pixels(surface: P) -> Option<Vec<u32>> {
    #[cfg(not(test))]
    {
        crate::rts::ge_direct::surf_pixels(surface)
    }
    #[cfg(test)]
    {
        let _ = surface;
        None
    }
}

/// Render target pixel format (`ge_direct::desc(render_target(screen)).mPixelFormat`).
pub(crate) fn target_pixel_format(screen: u32) -> i64 {
    #[cfg(not(test))]
    {
        let rt = crate::rts::ge_direct::rs(globals::get!(gRasterizer) as usize, screen).render_target() as usize;
        crate::rts::ge_direct::desc(rt).mPixelFormat as i64
    }
    #[cfg(test)]
    {
        let _ = screen;
        0
    }
}

/// Render target pixel depth (`ge_direct::desc(render_target(screen)).mPixelDepth`).
pub(crate) fn target_pixel_depth(screen: u32) -> i64 {
    #[cfg(not(test))]
    {
        let rt = crate::rts::ge_direct::rs(globals::get!(gRasterizer) as usize, screen).render_target() as usize;
        crate::rts::ge_direct::desc(rt).mPixelDepth as i64
    }
    #[cfg(test)]
    {
        let _ = screen;
        0
    }
}

/// Rewinds a live `EeFsMemFileObj` to byte offset 0.
pub(crate) fn mem_file_rewind(file: P) {
    records::at_head_mut::<ee_base::fs::spec::EeFsMemFileObj>(file, 0).state_mut().set_position(0, 0);
}

/// Copies an `EEGameOptionsPlayer` slot (`fields` + `mName`).
pub(crate) fn opt_player_assign(dst: P, src: P) {
    *records::opt_player_mut(dst) = *records::opt_player_mut(src);
    wstr::assign_from(global_objects::opt_player_name(dst), global_objects::opt_player_name(src));
}

/// Posts an action to the event/screen dispatcher (`es_direct::post_action`).
pub(crate) fn post_action(action: P) {
    #[cfg(not(test))]
    crate::screens::es_direct::post_action(action);
    #[cfg(test)]
    let _ = action;
}

/// Binds an archive to a file spec (`fs_direct::archive_set`).
pub(crate) fn archive_set(archive: P, file: P) {
    #[cfg(not(test))]
    crate::screens::fs_direct::archive_set(archive, file);
    #[cfg(test)]
    let _ = (archive, file);
}

/// Sets a file spec's directory to `<startup> + tail` (`fs_direct::set_directory_startup`).
pub(crate) fn set_directory_startup(spec: P, tail: &[u8]) {
    #[cfg(not(test))]
    crate::screens::fs_direct::set_directory_startup(core::ptr::with_exposed_provenance_mut(spec), tail);
    #[cfg(test)]
    let _ = (spec, tail);
}

/// Returns the scenario editor form handle (0 when absent or under tests).
pub(crate) fn editor_form() -> P {
    #[cfg(not(test))]
    {
        crate::screens::ui_objects::editor_form() as usize
    }
    #[cfg(test)]
    0
}

/// Constructs `gMouse` (`ge_direct::mouse_new`).
pub(crate) fn mouse_new() {
    #[cfg(not(test))]
    crate::rts::ge_direct::mouse_new();
}

/// Destroys `gMouse` (`ge_direct::mouse_delete`).
pub(crate) fn mouse_delete() {
    #[cfg(not(test))]
    crate::rts::ge_direct::mouse_delete();
}

/// Creates `gUIManager`.
pub(crate) fn new_ui_manager() {
    #[cfg(not(test))]
    {
        let mgr = crate::screens::ui_make::ui_manager_new();
        globals::set!(gUIManager, mgr);
    }
}

/// Deletes `gUIManager`.
pub(crate) fn delete_ui_manager() {
    #[cfg(not(test))]
    {
        let mgr = globals::gUIManager.swap(core::ptr::null_mut(), core::sync::atomic::Ordering::Relaxed);
        exec_host(HostCmd::DeleteUiManager(mgr));
    }
}

/// Posts `0x504` (release scene) to the graphics thread.
pub(crate) fn graphics_release_scene() {
    #[cfg(not(test))]
    scenario_host::graphics_post(0x504, 0);
}

/// Clears the scenario editor selection if active.
pub(crate) fn ui_editor_clear_selection() {
    #[cfg(not(test))]
    {
        exec_host(HostCmd::UiEditorClearSelection);
    }
}

/// Sets a player's civilization name from a `UWideString` handle and marks it modified.
pub(crate) fn pl_civ_set_name(pl: P, name: P) {
    let name = wstr::bytes(name);
    ee_sim::units::player_objects::with_player_civ_mut(pl as u64, |_, civ| {
        civ.mName.assign_bytes(&name);
        civ.mUnchanged = false;
    });
}

/// Copies a player's `mHumanName` into `dst` (`UWideString` handle).
pub(crate) fn human_get_name(pl: P, dst: P) {
    let names = records::at_head_mut::<ee_sim::units::player_objects::EeUnitsPlayerNames>(
        ee_sim::units::player_objects::names_of(pl as u64) as P,
        0,
    );
    wstr::assign(dst, names.mHumanName.bytes());
}

/// Assigns a player's `mHumanName` from `src` (`UWideString` handle).
pub(crate) fn human_set_name(pl: P, src: P) {
    let names = records::at_head_mut::<ee_sim::units::player_objects::EeUnitsPlayerNames>(
        ee_sim::units::player_objects::names_of(pl as u64) as P,
        0,
    );
    names.mHumanName.assign_bytes(&wstr::bytes(src));
}

/// `((FSFileSpec*)spec)->SetFile(name)` (the spec's record, ee_base fs spec.rs).
pub(crate) fn spec_set_file(spec: P, name: &[u8]) {
    records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(spec, 0).file.assign_bytes(name);
}

/// `spec->SetDirectory(gStartupDirectory + subdir)`.
pub(crate) fn spec_set_startup_dir(spec: P, subdir: &[u8]) {
    let startup_dir =
        records::at_head_mut::<ee_base::fs::spec::EeFsString>(ee_base::ustring::ee_ustring_startup_path(true) as P, 0);
    let mut dir = startup_dir.bytes().to_vec();
    dir.extend_from_slice(subdir);
    records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(spec, 0).directory.assign_bytes(&dir);
}

/// `((FSFileSpec*)spec)->Create()`.
pub(crate) fn spec_create(spec: P) {
    ee_base::fs::CppFile(spec as *mut std::ffi::c_void).create();
}

/// A transformation's position.
pub fn position(t: &GeTransformation) -> Ge3DPoint {
    Ge3DPoint::new(t.x(), t.y(), t.z())
}

/// `SetX`, `SetY`, `SetZ` of a transformation.
pub fn set_position(t: &mut GeTransformation, x: f32, y: f32, z: f32) {
    t.m[0][3] = x;
    t.m[1][3] = y;
    t.m[2][3] = z;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_positions_are_column_three() {
        let mut t = GeTransformation::IDENTITY;
        set_position(&mut t, 1.0, 2.0, 3.0);
        assert_eq!(position(&t), Ge3DPoint::new(1.0, 2.0, 3.0));
        assert_eq!(t.m[3], [0.0, 0.0, 0.0, 1.0]);
        let mut x = 5i32;
        assert_eq!(ptr(&mut x) as usize, &x as *const i32 as usize);
    }

    #[test]
    #[should_panic(expected = "no C++")]
    fn a_host_call_in_a_test_is_a_bug() {
        crate::gamecpp::gameops_direct::world_addr(0, &[], &[]);
    }
}
