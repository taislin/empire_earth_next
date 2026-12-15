//! The game's entry wiring that was left in Empire Earth.cpp and EECommandLine.cpp (game core round 9): the data
//! checksum of a directory's files (EEGetFileChecksum), the network's start and the game version's checksum suffix
//! (EEInitializeNetwork), and the command line's commands (EEParseCommandLine: hostgame, joinbyip, update_saved_games,
//! loadgame, balancer; the client and the main menu without one). Each C++ call or member is a case of Empire
//! Earth.cpp's `EEStartupOp` ([`super::EeGameCpp`]); the C++ functions forward here.
//!
//! The checksum runs at every start (EE-SIM too: the oracle starts the network); the command line's no-command path
//! at every game's start (the tour, gates.sh); its commands only from a command line no gate passes.

#![allow(clippy::unnecessary_cast, non_snake_case)]

use std::ffi::{CStr, CString};

use ee_base::fs::spec::{EeFsSpec, FsFileMut, TempSpec};
use ee_base::fs::status;
use ee_base::ustring::{nested_tokenize, startup_path, tokenize};

use super::global_objects as gobj;
use super::{wstr, P};

/// `kErrorOK` / `keseOK`.
const ENTRY_OK: i64 = 0;
/// The checksum's read size.
const ENTRY_CHUNK: usize = 0x800;
/// EEInitializeNetwork's checksum directories under the start-up directory (were Empire Earth.cpp's
/// `kNetworkFolders`).
const NET_DB: &CStr = c"Data\\Db\\";
const NET_TAI: &CStr = c"Data\\Unit AI Scripts\\";
const NET_MODELS: &CStr = c"Data\\Models\\";
/// The commit this game was built from (build.rs: `git rev-parse HEAD`, or `unknown` without a checkout).
const ENTRY_COMMIT: &str = env!("EE_GIT_COMMIT");

/// Stands in for the executable in the lobby checksum: the build's commit folded to 32 bits (FNV-1a over its
/// text). The executable's bytes differ by architecture and by link, so an arm64 build and an x86_64 build of one
/// source could never join; the commit is the same on every platform, and builds of different commits refuse each
/// other with no constant to bump. Uncommitted changes do not change it.
const fn entry_lobby_code(commit: &str) -> u32 {
    let bytes = commit.as_bytes();
    let mut hash: u32 = 0x811c_9dc5;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u32;
        hash = hash.wrapping_mul(0x0100_0193);
        i += 1;
    }
    hash
}
/// The file name the checksum skips, encrypted (was Empire Earth.cpp's `gU530BE0`, 0x530be0).
const ENTRY_EXCLUDED: &[u8] = b"B7B226DDB7B226DDBCD9344624C93DE6C4A90DD4B7B20375";

/// `UEDecryptUString(gU530BE0, name)`: the skipped file's name (the text up to its first NUL, as the UString sink
/// kept it).
pub fn entry_excluded_name() -> CString {
    let (text, _) = ee_base::codec::encryption::decrypt_ustring(ENTRY_EXCLUDED);
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    CString::new(&text[..end]).unwrap_or_default()
}
/// The join-or-host action's kinds (EEAJoinOrHostAGame).
const ENTRY_HOST: i64 = 0;
const ENTRY_JOIN_BY_IP: i64 = 2;

/// A C string the C++ reads for the call's duration.
fn cstr(s: &[u8]) -> CString {
    CString::new(s.iter().copied().filter(|&b| b != 0).collect::<Vec<u8>>()).unwrap_or_default()
}

/// The checksum's sum of a file's bytes (wrapping, as the C++'s unsigned long).
pub fn entry_byte_sum(sum: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(sum, |s, &b| s.wrapping_add(b as u32))
}

/// EEGetFileChecksum reads matching files in bytewise name order. The
/// excluded name is case-insensitive. A missing directory contributes zero.
pub(crate) fn directory_checksum(mut directory: FsFileMut<'_>, pattern: &CStr) -> u32 {
    let mut found = TempSpec::startup();
    if directory.first_file(pattern, &mut found.0, startup_path(false), startup_path(true)) != status::OK {
        return 0;
    }
    let excluded = entry_excluded_name();
    let mut files = Vec::new();
    loop {
        let name = found.0.file.as_cstr().to_bytes();
        if ee_base::plat_core::utf8::compare_folded(name, excluded.as_bytes()) != 0 {
            files.push(TempSpec::clone_from(&found.0));
        }
        if directory.next_file(&mut found.0) != status::OK {
            break;
        }
    }
    files.sort_by(|a, b| a.0.file.bytes().cmp(b.0.file.bytes()));

    let mut checksum = 0;
    let mut buffer = [0u8; ENTRY_CHUNK];
    for mut file in files {
        if file.0.open(1) != status::OK {
            continue;
        }
        let mut length = 0;
        file.0.get_length(&mut length);
        while length > 0 {
            let amount = length.min(ENTRY_CHUNK as u32);
            let (_, read) = file.0.read_bytes(&mut buffer[..amount as usize]);
            if read == 0 || read > amount {
                break;
            }
            checksum = entry_byte_sum(checksum, &buffer[..read as usize]);
            length -= read;
        }
        file.0.close();
    }
    checksum
}

#[cfg(all(windows, not(test)))]
enum EntryCmd<'a> {
    ComInit,
    ComUninit,
    CreateMutex(&'a [u8], &'a mut (*mut std::ffi::c_void, u32)),
    CloseMutex(*mut std::ffi::c_void),
}

#[cfg(all(windows, not(test)))]
fn exec_entry(cmd: EntryCmd<'_>) -> i64 {
    // SAFETY: The Windows entry code owns the COM and mutex lifetimes and
    // passes a NUL-terminated mutex name kept alive through CreateMutexA.
    unsafe {
        match cmd {
            EntryCmd::ComInit => i64::from(windows_sys::Win32::System::Com::CoInitialize(std::ptr::null())),
            EntryCmd::ComUninit => {
                windows_sys::Win32::System::Com::CoUninitialize();
                0
            }
            EntryCmd::CreateMutex(name, out) => {
                use windows_sys::Win32::{Foundation::GetLastError, System::Threading::CreateMutexA};
                let handle = CreateMutexA(std::ptr::null(), 0, name.as_ptr().cast());
                *out = (handle, if handle.is_null() { 0 } else { GetLastError() });
                0
            }
            EntryCmd::CloseMutex(h) => {
                windows_sys::Win32::Foundation::CloseHandle(h);
                0
            }
        }
    }
}

/// `sscanf(text, "%ld", &value)`: the value when the text starts (after white space) with a number, else `previous`.
pub fn entry_scan_long(text: &[u8], previous: i32) -> i32 {
    let mut i = 0;
    while i < text.len() && (text[i] == b' ' || (b'\t'..=b'\r').contains(&text[i])) {
        i += 1;
    }
    let negative = i < text.len() && text[i] == b'-';
    if i < text.len() && (text[i] == b'-' || text[i] == b'+') {
        i += 1;
    }
    let start = i;
    let mut value: i32 = 0;
    while i < text.len() && text[i].is_ascii_digit() {
        value = value.wrapping_mul(10).wrapping_add((text[i] - b'0') as i32);
        i += 1;
    }
    if i == start {
        return previous;
    }
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// The game version's suffix: the checksum's low 13 bits (`".%04ld"`).
pub fn entry_version_suffix(checksum: u32) -> String {
    format!(".{:04}", checksum & 0x1fff)
}

/// The checksum of the start-up directory's files of a pattern (one EEGetFileChecksum).
fn folder_checksum(folder: &CStr, pattern: &CStr) -> u32 {
    let mut directory = TempSpec::startup();
    let mut path = directory.0.directory.bytes().to_vec();
    path.extend_from_slice(folder.to_bytes());
    directory.0.directory.assign_bytes(&path);
    directory_checksum(FsFileMut::Spec(&mut directory.0), pattern)
}

/// EEInitializeNetwork: the network engine started (with the game's tokio runtime handle) and its message types
/// registered, then the lobby checksum (the build's commit, the db tables, the unit AI scripts, the models, the
/// computer players' AIs and the archives' timestamps), its low 13 bits appended to the game version. The executable
/// is not summed.
pub fn ee_gamecpp_entry_initialize_network(net_handle: ee_net::runtime::NetHandle) {
    let result = i64::from(ee_net::net::ffi_protocol::initialize_with_runtime(net_handle));
    crate::gamecpp::gameops_direct::verify(0, &[(result == ENTRY_OK) as i64, 1578], &[]);
    let result = i64::from(ee_base::util::system::register_shutdown_fn(empty_shutdown));
    crate::gamecpp::gameops_direct::verify(0, &[(result == ENTRY_OK) as i64, 1586], &[]);
    ee_base::time::ee_time_get();
    // The original summed the executable (and, before that, the engine DLLs). Those bytes differ by
    // architecture and by link, so that sum cannot be a LAN check between machines. The build's commit is
    // the same on every platform. The data files below are what still have to match.
    let mut checksum = entry_lobby_code(ENTRY_COMMIT);
    // the db tables, which the game reads only as text (EEDbFindFile; the original summed the .dat files here)
    checksum = checksum.wrapping_add(folder_checksum(NET_DB, c"*.csv"));
    checksum = checksum.wrapping_add(folder_checksum(NET_DB, c"*.yaml"));
    checksum = checksum.wrapping_add(folder_checksum(NET_TAI, c"*.tai"));
    // the models (glTF only since D9: GEFindModelFile)
    checksum = checksum.wrapping_add(folder_checksum(NET_MODELS, c"*.glb"));
    checksum = checksum.wrapping_add(folder_checksum(NET_MODELS, c"*.gltf"));
    checksum = checksum.wrapping_add(folder_checksum(NET_MODELS, c"*.bin"));
    // port: the computer players' AIs (Data\ai: the manifest ais.json and every Lua script), so a joiner whose AI
    // folder differs from the host's is refused like any other data mismatch (kConnectionBadChecksum)
    checksum = checksum.wrapping_add(crate::cp_engine::ee_cp_engine_folder_hash());
    let mut timestamp: i32 = 0;
    let path = super::records::ref_of(super::cppobj_counted::<ee_base::fs::path_obj::EeFsPath>(super::globals::get!(
        gDataPath
    ) as usize));
    for i in 0..path.archive_count() {
        if let Some(value) = path.archive(i).and_then(|arch| arch.get_tag(b"Timestamp")) {
            timestamp = entry_scan_long(value, timestamp);
            checksum = checksum.wrapping_add(timestamp as u32);
        }
    }
    ee_base::time::ee_time_get();
    crate::gamecpp::globals::set!(gBinaryChecksum, checksum);
    let version = core::ptr::addr_of!(gobj::gGameVersion) as usize;
    if let Some(text) = wstr::c_string(version) {
        let bytes = text.as_bytes();
        let pos = bytes.iter().position(|&c| c == b'v').unwrap_or(bytes.len());
        wstr::assign(version, &bytes[pos..]);
    }
    wstr::append(version, entry_version_suffix(checksum).as_bytes());
}

/// A command line's command: the first argument token (lowered) starts with it (EEIsCommand).
pub fn entry_is_command(argument: &[u8], command: &[u8]) -> bool {
    argument.len() >= command.len() && argument[..command.len()].eq_ignore_ascii_case(command)
}

/// The tokens of `text` between `separators` as byte strings (UString::Tokenize; NestedTokenize with `"` quotes).
pub fn entry_tokens(text: &[u8], separators: &[u8], quoted: bool) -> Vec<Vec<u8>> {
    let pairs = if quoted { nested_tokenize(text, separators, b'"', b'"') } else { tokenize(text, separators) };
    pairs
        .into_iter()
        .map(|(first, last)| {
            let (first, end) = (first as usize, (last as usize).wrapping_add(1));
            if first < end && end <= text.len() {
                text[first..end].to_vec()
            } else {
                Vec::new()
            }
        })
        .collect()
}

/// What the command line asks (EEParseCommandLine's matches, in order).
#[derive(Debug, PartialEq, Eq)]
pub enum EntryCommand {
    Host(Vec<u8>, Vec<u8>),
    JoinByIp(Vec<u8>, Vec<u8>, i32),
    UpdateSavedGames,
    LoadGame(Vec<u8>),
    Balancer,
}

/// C's `atoi`.
fn atoi(text: &[u8]) -> i32 {
    entry_scan_long(text, 0) as i32
}

/// The command line's commands: the arguments split at `-` (quoted ones kept whole), each matched against the
/// commands; a command whose quoted arguments do not count right is ignored.
pub fn entry_commands(line: &[u8]) -> Vec<EntryCommand> {
    let mut out = Vec::new();
    for argument in entry_tokens(line, b"-", true) {
        let tokens = || entry_tokens(&argument, b"\"", false);
        if entry_is_command(&argument, b"hostgame") {
            let t = tokens();
            if t.len() == 4 {
                out.push(EntryCommand::Host(t[1].clone(), t[3].clone()));
            }
        } else if entry_is_command(&argument, b"joinbyip") {
            let t = tokens();
            if t.len() == 6 {
                out.push(EntryCommand::JoinByIp(t[1].clone(), t[3].clone(), atoi(&t[5])));
            }
        } else if entry_is_command(&argument, b"update_saved_games") {
            out.push(EntryCommand::UpdateSavedGames);
        } else if entry_is_command(&argument, b"loadgame") {
            let t = tokens();
            if t.len() == 2 {
                out.push(EntryCommand::LoadGame(t[1].clone()));
            }
        } else if entry_is_command(&argument, b"balancer") {
            let t = tokens();
            if t.len() == 2 {
                out.push(EntryCommand::Balancer);
            }
        }
    }
    out
}

/// The main menu, the screen stack's root (it is model-backed: iced_ui::nav; its open runs at the push).
fn push_main_menu() {
    crate::iced_ui::nav_push(crate::screens::ui_ids::EEFormID::kFormMainMenu as u32);
}

/// A new client as the communications, its threads started (the command line's client).
fn start_client(tries: Option<i32>) {
    super::entry_new_client();
    if let Some(tries) = tries {
        ee_net::net::ffi_client::ee_net_cl_set_max_num_connection_trys(super::net::global().client, tries as u32);
    }
    super::entry_client_start_threads();
}

/// "hostgame" / "joinbyip": a client, the player's name, the main menu and its multiplayer screen, then the join or
/// host action posted.
fn host_or_join(kind: i64, player: &[u8], other: &[u8], tries: Option<i32>) {
    super::comm_delete(false);
    super::session_objs::clear_communications();
    start_client(tries);
    let player_c = cstr(player);
    let other_c = cstr(other);
    gobj::set_network_name(gobj::NetworkName::Player, player_c.to_bytes());
    if kind == ENTRY_HOST {
        gobj::set_network_name(gobj::NetworkName::Host, other_c.to_bytes());
    }
    push_main_menu();
    // the main menu's Multiplayer (its screen has no form: the menus' event over a host without one)
    #[cfg(not(test))]
    crate::screens::menus::dispatch(
        &mut crate::screens::menus_ffi::Form(core::ptr::null_mut(), core::ptr::null_mut()),
        &crate::screens::menus_ffi::MENUS,
        crate::screens::menus::EE_SCREENS_MAIN_MULTI_PLAYER,
    );
    let action = {
        #[cfg(not(test))]
        {
            super::game_actions_cpp_host::ga_new_with(crate::screens::game_actions::EE_SCREENS_GA_JOIN, |obj| {
                obj.mJoinMode = kind as i32;
                obj.data.player_name = player_c.to_bytes().to_vec();
                obj.data.game_name = other_c.to_bytes().to_vec();
            }) as usize
        }
        #[cfg(test)]
        {
            0usize
        }
    };
    super::post_action(action);
    super::game_actions_cpp_host::release(action);
}

/// "loadgame": the saved game started on a local server (or a client when it cannot be opened), then the main menu.
fn load_game(name: &[u8]) {
    super::comm_delete(false);
    super::session_objs::clear_communications();
    let name_c = cstr(name);
    let mut full = b"Saved Games\\".to_vec();
    full.extend_from_slice(name_c.to_bytes());
    let mut file_ptr: *mut EeFsSpec = core::ptr::null_mut();
    let (opened, file_bytes) = {
        let fs_name = ee_base::ustring::OwnedUString::from_bytes(&full);
        let mut dir = TempSpec::startup();
        let r = super::startup::with_data_path(|path| path.find_file(&fs_name, &mut file_ptr, &mut dir.0))
            .unwrap_or(ee_base::fs::status::NOT_FOUND) as i64;
        let bytes = if r == ENTRY_OK { super::records::ref_of(file_ptr).file.bytes().to_vec() } else { Vec::new() };
        (r, bytes)
    };
    let file = file_ptr as P;
    if opened == ENTRY_OK {
        super::entry_options_write_lock(true);
        super::options::ee_gamecpp_options_set_defaults(super::records::lobby_options_ptr() as *mut std::ffi::c_void);
        super::records::lobby_options().mLoadType = 2;
        let map_type =
            super::records::g_world() + core::mem::offset_of!(gobj::WorldM, mLobbyOptions) + gobj::OPT_MAP_TYPE;
        wstr::assign(map_type, &file_bytes);
        super::entry_options_write_lock(false);
        super::file_spec_delete(file);
        super::records::g_state_options().mIsMultiplayer = false;
        super::entry_new_server();
        ee_net::net::ffi_server::ee_net_sv_start_threads(super::net::global().server);
        super::session_objs::with_server_tail(super::globals::get!(gCommunications) as P, |t| t.mNumLoadResponses = 0);
        super::records::g_state_options().mLoadType = 2;
        super::net::global().sv_set(ee_net::net::ffi_server::EeNetSvSet::Ping, 0);
        super::session_objs::with_server_tail(super::globals::get!(gCommunications) as P, |t| t.mLoadState = 1);
        if let Some(manager) = crate::screens::ui_objects::manager() {
            manager.set_in_editor(false);
        }
        // kMessageStartLoading {1, TMGetTime()} to the local input
        let values = [1, i64::from(ee_base::time::ee_time_get())].map(super::mrecord::EeGamecppMrValue::integer);
        let message = super::mrecord::new_record(ee_sim::message_ids::EEMessageID::kMessageStartLoading as u8, &values);
        super::net::global().local_input(message, 0xff);
    } else {
        start_client(None);
    }
    push_main_menu();
}

/// EEParseCommandLine: the command line's commands run in order; without one a client and the main menu. False when
/// the game should quit (update_saved_games).
pub fn ee_gamecpp_entry_parse_command_line(
    owner: &crate::sim_world::WorldCell,
    line: &[u8],
    session: &ee_sim::world::game_hooks::SharedWorld,
) -> bool {
    let commands = entry_commands(line);
    let mut result = true;
    for command in &commands {
        match command {
            EntryCommand::Host(player, game) => host_or_join(ENTRY_HOST, player, game, None),
            EntryCommand::JoinByIp(player, address, tries) => {
                host_or_join(ENTRY_JOIN_BY_IP, player, address, Some(*tries))
            }
            EntryCommand::UpdateSavedGames => {
                super::saved_games::ee_gamecpp_update_saved_games(owner, session);
                result = false;
            }
            EntryCommand::LoadGame(name) => load_game(name),
            EntryCommand::Balancer => {}
        }
    }
    if commands.is_empty() {
        super::comm_delete(false);
        start_client(None);
        push_main_menu();
    }
    result
}

/// The platform's window system and paths (ee_base: platform/PlatWindow.h, PlatMessage.h, PlatPath.h).
/// cbindgen:ignore
#[cfg(not(test))]
mod run_sys {

    pub(crate) use ee_base::plat_core::message::PlatMessageShow;
    pub(crate) use ee_base::plat_core::path::PlatPathEnterDataRoot;
    pub(crate) use ee_base::plat_winit::exports::PlatWindowLastError;
    pub(crate) use ee_base::plat_winit::exports::PlatWindowSetAppName;
    pub(crate) use ee_base::plat_winit::exports::PlatWindowSystemStart;
    pub(crate) use ee_base::plat_winit::exports::PlatWindowSystemStop;
}

/// The tests run no platform: a call is a bug of the test.
/// cbindgen:ignore
#[cfg(test)]
#[allow(non_snake_case)]
mod run_sys {
    use std::ffi::c_char;
    pub fn PlatWindowSetAppName(_: &str, _: u32) {
        panic!("no platform in the tests")
    }
    pub fn PlatWindowSystemStart() -> i32 {
        panic!("no platform in the tests")
    }
    pub fn PlatWindowSystemStop() {
        panic!("no platform in the tests")
    }
    pub fn PlatWindowLastError() -> std::ffi::CString {
        panic!("no platform in the tests")
    }
    pub fn PlatMessageShow(_: *const c_char, _: *const c_char, _: u32) {
        panic!("no platform in the tests")
    }
    pub fn PlatPathEnterDataRoot() -> i32 {
        panic!("no platform in the tests")
    }
}
use run_sys::*;

/// `PLAT_MESSAGE_ERROR`.
const ENTRY_MESSAGE_ERROR: u32 = 0x10;
/// `S_OK`, `S_FALSE`.
const ENTRY_S_OK: i64 = 0;
const ENTRY_S_FALSE: i64 = 1;

/// `CoInitialize(NULL)` on Windows (S_OK elsewhere).
fn com_initialize() -> i64 {
    #[cfg(all(windows, not(test)))]
    return exec_entry(EntryCmd::ComInit);
    #[allow(unreachable_code)]
    ENTRY_S_OK
}

/// `CoUninitialize()` on Windows.
fn com_uninitialize() {
    #[cfg(all(windows, not(test)))]
    {
        exec_entry(EntryCmd::ComUninit);
    }
}

/// EEEmptyShutdown: the network's shutdown routine does nothing.
fn empty_shutdown(_shutdown: bool) {}

/// A Rust panic's line (was EERust.cpp's EERustPanicLine): a panic aborts the process and a GUI exe has no stderr,
/// so the line goes to the debugger's output (the harness logs it), stderr, and the game log when a game is running.
fn panic_line(line: &str, log: Option<std::sync::Arc<ee_sim::world::game_log::GameLog>>) {
    use std::io::Write;
    let mut text = line.as_bytes().to_vec();
    text.push(b'\n');
    let text = CString::new(text).unwrap_or_default();
    ee_base::plat_core::message::PlatDebugOutput(&text);
    let mut stderr = std::io::stderr();
    let _ = stderr.write_all(text.as_bytes());
    let _ = stderr.flush();
    if let Some(log) = log {
        log.line(text.as_bytes());
    }
}

#[repr(C)]
struct ResourceFileObj {
    module: *mut std::ffi::c_void,
    language: u16,
    owns_module: bool,
}

/// Allocates and installs the global `gResource` (`ResourceFileObj`) for `instance`.
fn new_resource(instance: *mut std::ffi::c_void) -> i64 {
    let lang = ee_base::util::strings::ee_util_resource_strings_language();
    let lang = if lang != 0 { lang } else { ee_base::util::system::ee_util_os_language() };
    let ptr = Box::into_raw(Box::new(ResourceFileObj { module: instance, language: lang, owns_module: false })).cast();
    super::globals::set!(gResource, ptr);
    i64::from(!ptr.is_null())
}

/// Frees the global `gResource` (`ResourceFileObj`) if present.
pub(crate) fn delete_resource() {
    let ptr = super::globals::get!(gResource);
    if !ptr.is_null() {
        // SAFETY: allocated by `new_resource` above
        drop(super::take_boxed::<ResourceFileObj>(ptr as usize));
    }
}

/// EERun: the game's run from its entry point (`ee-aoc` / `ee-sim`): the Rust library's start, the fixture's switches,
/// the single instance, the window system, the engine's initialisation, the splash screen around the start-up, the
/// menus, the threads, the command line and the user interface's run, then the shutdown. 1 when the window system
/// cannot start, else 0.
///
/// TEST ONLY: on Windows, the test profile's build (`test_profile` feature, `tools/build_game.py --test-profile`)
/// first loads the harness's presentation bridge (`TestPresentation.dll`) when it is staged; the default exe has no
/// such load.
pub fn run(command_line: &str) -> i32 {
    let command_line = CString::new(command_line).unwrap_or_default();

    // Install debugger and stderr output before initialization. The process hook
    // only borrows this session's log once startup completes, without keeping it alive.
    let panic_log = std::sync::Arc::new(std::sync::OnceLock::new());
    let sink = panic_log.clone();
    let (world, session) =
        crate::init_game(move |line| panic_line(line, sink.get().and_then(std::sync::Weak::upgrade)));
    panic_log.set(std::sync::Arc::downgrade(&session.shared.log)).expect("fresh panic sink");
    let net_rt = ee_net::runtime::NetRuntime::new().expect("tokio network runtime");

    // SAFETY: The instance is the current module handle on Windows or null on POSIX.
    unsafe {
        #[cfg(all(windows, feature = "test_profile"))]
        windows_sys::Win32::System::LibraryLoader::LoadLibraryA(c"TestPresentation.dll".as_ptr().cast());
        #[cfg(windows)]
        let instance: *mut std::ffi::c_void =
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(core::ptr::null());
        #[cfg(not(windows))]
        let instance: *mut std::ffi::c_void = std::ptr::null_mut();
        #[cfg(not(test))]
        {
            // Replaces Empire Earth.cpp's static `gViewportConstructed`, EEGraphics.cpp's `sWonFrontHostSet` /
            // `sWonLobbyGameInit`, and EETestFixture.cpp's `sEETestFixtureRegistered`.
            ee_render::geval::viewport_ffi::ee_ge_viewport_default(&mut *gobj::gViewport.as_mut_ptr().cast());
            crate::won_glue::init_won_glue();
            crate::fixture::ffi::ee_fixture_configure();
        }
        let mut splash = super::start_screen::StartScreen::new(instance as usize);
        let sim = ee_base::plat_core::sim::gPlatSimMode.get() != 0;
        // the simulation: any number of copies at once
        if sim || EECreateInstanceMutex() {
            // the window system: the window class "Empire Earth Expansion" with the game's icon, its events pumped by
            // the UI thread's TSThread::Receive (this thread: EEUserInterface::Run runs on it)
            PlatWindowSetAppName("Empire Earth Expansion", 0x66);
            if PlatWindowSystemStart() == 0 {
                PlatMessageShow(c"Empire Earth".as_ptr(), PlatWindowLastError().as_ptr(), ENTRY_MESSAGE_ERROR);
                return 1;
            }
            super::window_pump::install();
            let com = com_initialize();
            crate::gamecpp::gameops_direct::verify(0, &[(com == ENTRY_S_OK || com == ENTRY_S_FALSE) as i64, 3600], &[]);
            ee_base::util::fp::ee_util_fp_set_precision(
                ee_base::lle_enums::UMFloatingPointPrecision::kFPPrecision53 as u32,
            );
            // (the original's UMFastMath::BuildSqrtTable here was empty: the square root table was not built)
            // (the original's first command-line pass here only chose whether to play the intro movies)
            super::globals::set!(gInstance, instance); // WinMain's instance (the original's 0x5319d8)
            ee_base::error::ee_error_initialize();
            // the game's directory is the data root (the executable's directory, or EE_DATA_ROOT), wherever it was
            // started from: its Data, Users and config.yaml are found relative to it (the original used the current
            // directory)
            PlatPathEnterDataRoot();
            session.ai.configure_modules(crate::cp_engine::lua_modules());
            let empty = ee_base::ustring::OwnedUString::with_capacity(0);
            ee_base::fs::spec::ee_fs_initialize(
                &empty,
                &mut *ee_base::ustring::ee_ustring_startup_path(false),
                &mut *ee_base::ustring::ee_ustring_startup_path(true),
            );
            let resource = new_resource(instance);
            crate::gamecpp::gameops_direct::verify(0, &[resource, 3632], &[]);
            super::preferences::ee_gamecpp_prefs_init_defaults();
            let loaded = super::preferences::load_g_prefs(&session.shared.graphic_effects) as i64;
            crate::gamecpp::gameops_direct::verify(0, &[(loaded == ENTRY_OK) as i64, 3637], &[]);
            if sim {
                sim_preferences();
            }
            super::startup::ee_gamecpp_startup_network_settings();
            super::startup::ee_gamecpp_startup_data_paths();
            // the original tests the constant 1 here
            if !sim {
                splash.start(); // the simulation shows no splash window
            }
            let mut initialized = super::startup::ee_gamecpp_startup_part1(net_rt.net_handle(), world, &session);
            if !sim {
                splash.stop();
            }
            if initialized {
                let shared = session.shared.clone();
                super::startup::ee_gamecpp_startup_menu_screen(world, &shared.camera);
                super::startup::ee_gamecpp_startup_part2(world, session.shared);
                crate::fixture::ffi::ee_fixture_start(); // TEST ONLY: the UI fixture's thread, only when EE_TEST_UI is set
                if sim {
                    crate::sim_driver::ffi::ee_sim_driver_start(); // TEST ONLY: the simulation driver's thread
                }
                if ee_gamecpp_entry_parse_command_line(world, command_line.as_bytes(), &shared) {
                    #[cfg(not(test))]
                    {
                        initialized =
                            crate::screens::ui_game_ffi::ee_screens_ui_run(super::globals::get!(gUserInterface)) as i64
                                == ENTRY_OK;
                    }
                    #[cfg(test)]
                    {
                        initialized = false;
                    }
                    super::startup::ee_gamecpp_startup_clear_game(world);
                    shared.begin_shutdown();
                    ee_base::util::system::ee_util_shutdown(initialized, false);
                    super::startup::release_data_path();
                }
            } else {
                session.shared.begin_shutdown();
                ee_base::util::system::ee_util_shutdown(initialized, false);
                super::startup::release_data_path();
            }
            com_uninitialize();
            PlatWindowSystemStop();
        }
        drop(splash);
    }
    drop(net_rt);
    0
}

/// The single-instance mutex's handle (was Empire Earth.cpp's sInstanceMutex).
#[cfg(all(windows, not(test)))]
static INSTANCE_MUTEX: std::sync::atomic::AtomicPtr<std::ffi::c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// The single-instance mutex's name. TEST ONLY: under the UI fixture (EE_TEST_UI), EE_TEST_INSTANCE=<name> names
/// the mutex per instance, so that a two-instance test (tools/harness/lan_game.py) can run both games on one
/// machine. (Out of line: the environment's reads keep their own GetLastError calls out of
/// [`EECreateInstanceMutex`]'s body, where the harness finds its one.)
#[inline(never)]
pub fn instance_mutex_name(test_ui: bool, instance: Option<&[u8]>) -> CString {
    let mut name = b"MadDocSoftwarePresentsEmpireEarthExpansion".to_vec();
    if let Some(instance) = instance.filter(|i| test_ui && !i.is_empty()) {
        name.push(b'-');
        name.extend_from_slice(instance);
    }
    CString::new(name).unwrap_or_default()
}

#[cfg(any(all(windows, not(test)), unix))]
#[inline(never)]
fn instance_mutex_name_of_environment() -> CString {
    let instance = std::env::var_os("EE_TEST_INSTANCE");
    let instance = instance.as_ref().and_then(|i| i.to_str()).map(str::as_bytes);
    instance_mutex_name(std::env::var_os("EE_TEST_UI").is_some(), instance)
}

/// EECreateInstanceMutex (was Empire Earth.cpp's; called by the start-up, the original's 0x540d73): the
/// single-instance mutex created; false when another copy of the game already holds it. Kept under its name and out
/// of line: the legacy harness hooks it by map name (tools/harness/game_session.py MUTEX_SYMBOL).
#[inline(never)]
pub fn EECreateInstanceMutex() -> bool {
    #[cfg(all(windows, not(test)))]
    {
        let name = instance_mutex_name_of_environment();
        let mut res = (std::ptr::null_mut(), 0u32);
        // CreateMutexA reads a NUL-ended name
        exec_entry(EntryCmd::CreateMutex(name.as_bytes_with_nul(), &mut res));
        let (handle, error) = res;
        INSTANCE_MUTEX.store(handle, std::sync::atomic::Ordering::Relaxed);
        !handle.is_null() && error == 0
    }
    #[cfg(all(windows, test))]
    {
        panic!("no platform in the tests")
    }
    #[cfg(unix)]
    {
        let name = instance_mutex_name_of_environment();
        ee_base::plat_core::message::PlatSystemSingleInstance(&name) != 0
    }
}

/// EEReleaseInstanceMutex (was Empire Earth.cpp's; a shutdown routine, registered by the start-up): the
/// single-instance mutex closed and the preferences saved.
pub(super) fn release_instance_mutex(_shutdown: bool) {
    #[cfg(all(windows, not(test)))]
    exec_entry(EntryCmd::CloseMutex(INSTANCE_MUTEX.load(std::sync::atomic::Ordering::Relaxed)));
    super::preferences::save_g_prefs();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_byte_sum_wraps_as_an_unsigned_long() {
        assert_eq!(entry_byte_sum(0, &[1, 2, 255]), 258);
        assert_eq!(entry_byte_sum(u32::MAX, &[2]), 1);
    }

    #[test]
    fn the_excluded_name_and_the_network_folders() {
        // the original's encrypted constant decrypts to a file name: text without a NUL, no path
        let name = entry_excluded_name();
        assert!(!name.as_bytes().is_empty());
        assert!(!name.as_bytes().contains(&b'\\'));
        assert_eq!(NET_DB.to_bytes(), b"Data\\Db\\");
        assert_eq!(NET_TAI.to_bytes(), b"Data\\Unit AI Scripts\\");
        assert_eq!(NET_MODELS.to_bytes(), b"Data\\Models\\");
    }

    #[test]
    fn directory_checksum_reuses_a_folder_and_reads_partial_final_chunks() {
        let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("ee_checksum_{}_{id}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let native = format!("{}{}", root.display(), std::path::MAIN_SEPARATOR);
        let path = if cfg!(windows) { native } else { format!("C:{}", native.replace('/', "\\")) };
        let (volume, folder) = path.as_bytes().split_at(2);
        let mut directory = TempSpec::new();
        directory.0.volume.assign_bytes(volume);
        directory.0.directory.assign_bytes(folder);

        let excluded = entry_excluded_name();
        let excluded = excluded.to_str().unwrap().to_ascii_uppercase();
        std::fs::write(root.join(excluded), [51, 52]).unwrap();
        std::fs::write(root.join("z.bin"), [1, 2]).unwrap();
        std::fs::write(root.join("a.bin"), [255; ENTRY_CHUNK + 1]).unwrap();
        std::fs::write(root.join("empty.bin"), []).unwrap();
        std::fs::write(root.join("other.csv"), [4, 5]).unwrap();

        let mut sum = |pattern| directory_checksum(FsFileMut::Spec(&mut directory.0), pattern);
        let bins = 3 + 255 * (ENTRY_CHUNK as u32 + 1);
        assert_eq!(sum(c"missing.bin"), 0);
        assert_eq!(sum(c"*.bin"), bins);
        assert_eq!(sum(c"z.bin"), 3);
        assert_eq!(sum(c"*"), bins + 9);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scan_long_is_sscanf_percent_ld() {
        assert_eq!(entry_scan_long(b"  1234x", 7), 1234);
        assert_eq!(entry_scan_long(b"-12", 7), -12);
        assert_eq!(entry_scan_long(b"abc", 7), 7);
        assert_eq!(entry_scan_long(b"", 9), 9);
    }

    #[test]
    fn the_lobby_code_is_fnv1a_of_the_commit() {
        // The published FNV-1a 32-bit values: the same on every platform, not std's seeded hasher.
        assert_eq!(entry_lobby_code(""), 0x811c_9dc5);
        assert_eq!(entry_lobby_code("a"), 0xe40c_292c);
        assert_eq!(entry_lobby_code("foobar"), 0xbf9c_f968);
        // commits that differ in one digit start different checksums
        let a = "f6d283f42b8a0e1c3d5f7a9b2c4e6f8a0b1c2d3e";
        let b = "f6d283f42b8a0e1c3d5f7a9b2c4e6f8a0b1c2d3f";
        assert_ne!(entry_lobby_code(a), entry_lobby_code(b));
        // build.rs sets the commit: 40 hex digits in a checkout, `unknown` without one
        let hex = ENTRY_COMMIT.len() >= 40 && ENTRY_COMMIT.bytes().all(|c| c.is_ascii_hexdigit());
        assert!(ENTRY_COMMIT == "unknown" || hex);
    }

    #[test]
    fn the_version_suffix_is_thirteen_bits_four_digits() {
        assert_eq!(entry_version_suffix(5), ".0005");
        assert_eq!(entry_version_suffix(0x2000 + 1234), ".1234");
        assert_eq!(entry_version_suffix(0x1fff), ".8191");
    }

    #[test]
    fn the_command_line_commands() {
        assert!(entry_commands(b"").is_empty());
        assert_eq!(
            entry_commands(b"-hostgame \"Max\" \"My Game\""),
            vec![EntryCommand::Host(b"Max".to_vec(), b"My Game".to_vec())]
        );
        assert_eq!(
            entry_commands(b"-JOINBYIP \"Max\" \"10.0.0.2\" \"3\""),
            vec![EntryCommand::JoinByIp(b"Max".to_vec(), b"10.0.0.2".to_vec(), 3)]
        );
        assert_eq!(entry_commands(b"-loadgame \"a b.ees\""), vec![EntryCommand::LoadGame(b"a b.ees".to_vec())]);
        assert_eq!(entry_commands(b"-update_saved_games"), vec![EntryCommand::UpdateSavedGames]);
        // a quoted argument keeps its dash; a wrong count is ignored
        assert_eq!(entry_commands(b"-loadgame \"x-y\""), vec![EntryCommand::LoadGame(b"x-y".to_vec())]);
        assert!(entry_commands(b"-hostgame \"Max\"").is_empty());
        assert!(entry_commands(b"-nothing").is_empty());
    }
}

/// EESimPreferences (TEST ONLY; was Empire Earth.cpp's): the settings the simulation runs with, over config.yaml
/// (after gGamePreferences.Load): a window (hidden: DX7Screen::CreateAWindow), the harness's pins (32-bit, Min = Max
/// PTs per Second, the driver's rate), the driver's autosave period, no music, no v-sync.
fn sim_preferences() {
    let (pt_rate, autosave) = crate::sim_driver::driver::driver().map_or((40, 0), |d| d.preferences());
    let settings = gobj::prefs() + gobj::PREFS_SETTINGS;
    // SAFETY: gGamePreferences.mSettings' plain members (ee_game app settings.rs), on the main thread at start-up
    let s = super::records::at_head_mut::<crate::app::settings::EeAppSettingsFields>(settings, 0);
    s.mFullScreen = false;
    s.mGameBitDepth = 32;
    s.mTextureBitDepth = 32;
    s.mGameWindowWidth = 800;
    s.mGameWindowHeight = 600;
    s.mMinPTsPerSecond = pt_rate;
    s.mMaxPTsPerSecond = pt_rate;
    s.mAutoSaveInMilliseconds = autosave as u32;
    s.mMusicEnabled = false;
    s.mWaitForVSync = false;
}
