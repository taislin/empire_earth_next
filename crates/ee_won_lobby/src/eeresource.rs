//! The EE game lobby's resource strings (EELobbyResource.cpp, R6 WONLobby round 5): every game lobby string global,
//! the section and key of the lobby's resource files it is read from, in the order the original read them
//! (`EELobbyResource_Load`, which looked a section up where it changed) and emptied them (`EELobbyResource_Destroy`,
//! the same order). The 73 globals are this module's strings since R6 WON GUI round 40 (each one `GUIString`, read in
//! place by the C++: `EELobbyResource_GetString` and `EE_LOBBY_STRING`, EELobbyGameCode.h); the C++ reads them from
//! the resource table over these rows, the string of row `i` the original table's entry `i`, and the reset is here.
//! `golden_eeresource.txt` holds the original's statements, read from the C++ before the port.

use std::ffi::{c_char, c_void, CStr};

/// One row: the section, the key, the global's name.
#[derive(Clone, Copy, Debug)]
pub struct EeRow {
    pub section: &'static CStr,
    pub key: &'static CStr,
    pub name: &'static CStr,
}

const fn r(section: &'static CStr, key: &'static CStr, name: &'static CStr) -> EeRow {
    EeRow { section, key, name }
}

/// The rows, in the original's order (its globals' definition order, its table's and its loads').
pub static EE_RESOURCES: &[EeRow] = &[
    r(c"GameOptionsCtrl", c"Epoch1", c"gEELobbyGameOptionsCtrl_Epoch1"),
    r(c"GameOptionsCtrl", c"Epoch2", c"gEELobbyGameOptionsCtrl_Epoch2"),
    r(c"GameOptionsCtrl", c"Epoch3", c"gEELobbyGameOptionsCtrl_Epoch3"),
    r(c"GameOptionsCtrl", c"Epoch4", c"gEELobbyGameOptionsCtrl_Epoch4"),
    r(c"GameOptionsCtrl", c"Epoch5", c"gEELobbyGameOptionsCtrl_Epoch5"),
    r(c"GameOptionsCtrl", c"Epoch6", c"gEELobbyGameOptionsCtrl_Epoch6"),
    r(c"GameOptionsCtrl", c"Epoch7", c"gEELobbyGameOptionsCtrl_Epoch7"),
    r(c"GameOptionsCtrl", c"Epoch8", c"gEELobbyGameOptionsCtrl_Epoch8"),
    r(c"GameOptionsCtrl", c"Epoch9", c"gEELobbyGameOptionsCtrl_Epoch9"),
    r(c"GameOptionsCtrl", c"Epoch10", c"gEELobbyGameOptionsCtrl_Epoch10"),
    r(c"GameOptionsCtrl", c"Epoch11", c"gEELobbyGameOptionsCtrl_Epoch11"),
    r(c"GameOptionsCtrl", c"Epoch12", c"gEELobbyGameOptionsCtrl_Epoch12"),
    r(c"GameOptionsCtrl", c"Epoch13", c"gEELobbyGameOptionsCtrl_Epoch13"),
    r(c"GameOptionsCtrl", c"Epoch14", c"gEELobbyGameOptionsCtrl_Epoch14"),
    r(c"GameOptionsCtrl", c"Epoch15", c"gEELobbyGameOptionsCtrl_Epoch15"),
    r(c"GameOptionsCtrl", c"Epoch16", c"gEELobbyGameOptionsCtrl_Epoch16"),
    r(c"GameOptionsCtrl", c"GameType1", c"gEELobbyGameOptionsCtrl_GameType1"),
    r(c"GameOptionsCtrl", c"GameType2", c"gEELobbyGameOptionsCtrl_GameType2"),
    r(c"GameOptionsCtrl", c"GameType3", c"gEELobbyGameOptionsCtrl_GameType3"),
    r(c"GameOptionsCtrl", c"MapSize1", c"gEELobbyGameOptionsCtrl_MapSize1"),
    r(c"GameOptionsCtrl", c"MapSize2", c"gEELobbyGameOptionsCtrl_MapSize2"),
    r(c"GameOptionsCtrl", c"MapSize3", c"gEELobbyGameOptionsCtrl_MapSize3"),
    r(c"GameOptionsCtrl", c"MapSize4", c"gEELobbyGameOptionsCtrl_MapSize4"),
    r(c"GameOptionsCtrl", c"MapSize5", c"gEELobbyGameOptionsCtrl_MapSize5"),
    r(c"GameOptionsCtrl", c"MapSize6", c"gEELobbyGameOptionsCtrl_MapSize6"),
    r(c"GameOptionsCtrl", c"Resources1", c"gEELobbyGameOptionsCtrl_Resources1"),
    r(c"GameOptionsCtrl", c"Resources2", c"gEELobbyGameOptionsCtrl_Resources2"),
    r(c"GameOptionsCtrl", c"Resources3", c"gEELobbyGameOptionsCtrl_Resources3"),
    r(c"GameOptionsCtrl", c"Resources4", c"gEELobbyGameOptionsCtrl_Resources4"),
    r(c"GameOptionsCtrl", c"Resources5", c"gEELobbyGameOptionsCtrl_Resources5"),
    r(c"GameOptionsCtrl", c"GameVariant1", c"gEELobbyGameOptionsCtrl_GameVariant1"),
    r(c"GameOptionsCtrl", c"GameVariant2", c"gEELobbyGameOptionsCtrl_GameVariant2"),
    r(c"GameOptionsCtrl", c"Difficulty1", c"gEELobbyGameOptionsCtrl_Difficulty1"),
    r(c"GameOptionsCtrl", c"Difficulty2", c"gEELobbyGameOptionsCtrl_Difficulty2"),
    r(c"GameOptionsCtrl", c"Difficulty3", c"gEELobbyGameOptionsCtrl_Difficulty3"),
    r(c"GameOptionsCtrl", c"GameSpeed1", c"gEELobbyGameOptionsCtrl_GameSpeed1"),
    r(c"GameOptionsCtrl", c"GameSpeed2", c"gEELobbyGameOptionsCtrl_GameSpeed2"),
    r(c"GameOptionsCtrl", c"GameSpeed3", c"gEELobbyGameOptionsCtrl_GameSpeed3"),
    r(c"GameOptionsCtrl", c"GameSpeed4", c"gEELobbyGameOptionsCtrl_GameSpeed4"),
    r(c"GameOptionsCtrl", c"OptionOn", c"gEELobbyGameOptionsCtrl_OptionOn"),
    r(c"GameOptionsCtrl", c"OptionOff", c"gEELobbyGameOptionsCtrl_OptionOff"),
    r(c"GameOptionsCtrl", c"WondersOff", c"gEELobbyGameOptionsCtrl_WondersOff"),
    r(c"GameOptionsCtrl", c"GameType", c"gEELobbyGameOptionsCtrl_GameType"),
    r(c"GameOptionsCtrl", c"MapSize", c"gEELobbyGameOptionsCtrl_MapSize"),
    r(c"GameOptionsCtrl", c"MapType", c"gEELobbyGameOptionsCtrl_MapType"),
    r(c"GameOptionsCtrl", c"Resources", c"gEELobbyGameOptionsCtrl_Resources"),
    r(c"GameOptionsCtrl", c"StartingEpoch", c"gEELobbyGameOptionsCtrl_StartingEpoch"),
    r(c"GameOptionsCtrl", c"EndingEpoch", c"gEELobbyGameOptionsCtrl_EndingEpoch"),
    r(c"GameOptionsCtrl", c"GameUnitLimit", c"gEELobbyGameOptionsCtrl_GameUnitLimit"),
    r(c"GameOptionsCtrl", c"GameVariant", c"gEELobbyGameOptionsCtrl_GameVariant"),
    r(c"GameOptionsCtrl", c"DifficultyLevel", c"gEELobbyGameOptionsCtrl_DifficultyLevel"),
    r(c"GameOptionsCtrl", c"GameSpeed", c"gEELobbyGameOptionsCtrl_GameSpeed"),
    r(c"GameOptionsCtrl", c"RevealMap", c"gEELobbyGameOptionsCtrl_RevealMap"),
    r(c"GameOptionsCtrl", c"UseCustomCivs", c"gEELobbyGameOptionsCtrl_UseCustomCivs"),
    r(c"GameOptionsCtrl", c"LockTeams", c"gEELobbyGameOptionsCtrl_LockTeams"),
    r(c"GameOptionsCtrl", c"LockSpeed", c"gEELobbyGameOptionsCtrl_LockSpeed"),
    r(c"GameOptionsCtrl", c"VictoryAllowed", c"gEELobbyGameOptionsCtrl_VictoryAllowed"),
    r(c"GameOptionsCtrl", c"CampaignInformation", c"gEELobbyGameOptionsCtrl_CampaignInformation"),
    r(c"GameOptionsCtrl", c"NumberOfWonders", c"gEELobbyGameOptionsCtrl_NumberOfWonders"),
    r(c"PlayerOptionsCtrl", c"TransferPercent", c"gEELobbyPlayerOptionsCtrl_TransferPercent"),
    r(c"EELobbyConnectDialog", c"LeaveGame", c"gEELobbyConnectDialog_LeaveGame"),
    r(c"EELobbyConnectDialog", c"AbortLaunch", c"gEELobbyConnectDialog_AbortLaunch"),
    r(c"EELobbyFileDialog", c"DeleteTitle", c"gEELobbyFileDialog_DeleteTitle"),
    r(c"EELobbyFileDialog", c"DeleteDetails", c"gEELobbyFileDialog_DeleteDetails"),
    r(c"EELobbyGameStatus", c"NotInSavedGame", c"gEELobbyGameStatus_NotInSavedGame"),
    r(c"EELobbyGameStatus", c"InvalidVersion", c"gEELobbyGameStatus_InvalidVersion"),
    r(c"EELobbyGameStatus", c"CorruptBinaries", c"gEELobbyGameStatus_CorruptBinaries"),
    r(c"EELobbyInterface", c"LoadGameError", c"gEELobbyInterface_LoadGameError"),
    r(c"EELobbyInterface", c"ErrorReadingFile", c"gEELobbyInterface_ErrorReadingFile"),
    r(c"EELobbyInterface", c"PlayerNotInGame", c"gEELobbyInterface_PlayerNotInGame"),
    r(c"EELobbyInterface", c"Players", c"gEELobbyInterface_Players"),
    r(c"EELobbyGame", c"StartGameError", c"gEELobbyGame_StartGameError"),
    r(c"EELobbyGame", c"EveryoneOnSameTeam", c"gEELobbyGame_EveryoneOnSameTeam"),
];

/// The statements the table stands for, as the golden writes them: a section lookup where the section changes, a
/// read per row, then an empty string per row in the same order.
pub fn statements() -> Vec<String> {
    let mut out = Vec::new();
    let mut section: Option<&CStr> = None;
    for row in EE_RESOURCES {
        if section != Some(row.section) {
            out.push(format!("config {}", row.section.to_str().unwrap_or("")));
            section = Some(row.section);
        }
        out.push(format!("get {} -> {}", row.key.to_str().unwrap_or(""), row.name.to_str().unwrap_or("")));
    }
    for row in EE_RESOURCES {
        out.push(format!("erase {}", row.name.to_str().unwrap_or("")));
    }
    out
}

// ---- the C ABI

/// A row for the C++: NUL-terminated texts; `new_section` when the section differs from the previous row's.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeWonEeResource {
    pub section: *const c_char,
    pub key: *const c_char,
    pub name: *const c_char,
    pub new_section: bool,
}

/// The row of a global's name (`EE_LOBBY_STRING`: the lobby's code names a string by its original global), `None` when
/// the table has none.
pub fn find(name: &CStr) -> Option<usize> {
    EE_RESOURCES.iter().position(|r| r.name == name)
}

// ---- the loader, the reset and the look-up (R6 WON round 34: EELobbyResource.cpp's bodies; its host keeps the
// string array and the resource table's reads, each one statement)

/// The loader's calls out (EELobbyResource.cpp's host). A read that threw (the table lacks the section or key)
/// answers [`EE_WON_EERES_THROWN`] with the exception kept; the C++ entry rethrows it.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeResOp {
    /// `((ResourceConfigTable*)table)->SafeGetConfig((const char*)a)` (the section's config).
    Config = 0,
    /// `strings[a] = ((ResourceConfig*)b)->SafeGetString((const char*)c)` (`strings[a]` the GUIString at
    /// `ee_won_eeresource_string(a)`).
    Read,
}

/// The strings (an empty text until first used).
static STRINGS: [crate::lobbytext::Slot; 73] = [const { crate::lobbytext::Slot::new() }; 73];

/// String `index`'s `GUIString` (`EELobbyResource_GetString`), the empty text until it is read.
pub(crate) fn ee_won_eeresource_string(index: usize) -> *mut c_void {
    let Some(slot) = STRINGS.get(index) else {
        eprintln!("EELobbyResource: no string {}", index as u32);
        std::process::abort();
    };
    if slot.get().is_null() {
        slot.set(0);
    }
    slot.ptr().cast()
}

/// The text of a global's string (`EELobbyResource_Named`'s, as characters).
pub(crate) fn named_text(name: &CStr) -> String {
    let data = string_data(index(name, STRINGS.len())) as isize;
    crate::lobbytext::units(data).into_iter().filter_map(char::from_u32).collect()
}

/// String `index`'s current `EeWonGstr*` (initializing to the empty text if unset).
pub(crate) fn string_data(index: usize) -> *mut ee_won_gui::guistrobj::EeWonGstr {
    let Some(slot) = STRINGS.get(index) else {
        eprintln!("EELobbyResource: no string {}", index as u32);
        std::process::abort();
    };
    if slot.get().is_null() {
        slot.set(0);
    }
    slot.get()
}

/// The string of a global's name (`EELobbyResource_Named`); the program stops for a name the table lacks.
pub fn named(name: &CStr) -> *mut c_void {
    ee_won_eeresource_string(index(name, STRINGS.len()))
}

/// The host: `(op, table, a, b, c) -> result`.
pub type EeWonEeResHostFn = Option<fn(op: EeWonEeResOp, table: *mut c_void, a: isize, b: isize, c: isize) -> isize>;

/// A host op's answer when its statement threw (WonGuard's `kWonThrown`).
pub const EE_WON_EERES_THROWN: isize = isize::MIN;

/// The original's check that the strings and the table agree (EELobbyResourceSlotFor): the program stops when not.
fn check_count(strings: usize) {
    if EE_RESOURCES.len() != strings {
        eprintln!("EELobbyResource: {} rows for {} strings", EE_RESOURCES.len() as u32, strings as u32);
        std::process::abort();
    }
}

#[cfg(test)]
fn call(host: EeWonEeResHostFn, op: EeWonEeResOp, table: *mut c_void, a: isize, b: isize, c: isize) -> isize {
    match host {
        Some(f) => f(op, table, a, b, c),
        None => 0,
    }
}

#[cfg(test)]
pub(crate) fn ee_won_eeresource_load(table: *mut c_void, strings: usize, host: EeWonEeResHostFn) -> isize {
    let mut config = 0;
    for (i, row) in EE_RESOURCES.iter().enumerate() {
        check_count(strings);
        if i == 0 || EE_RESOURCES[i - 1].section != row.section {
            config = call(host, EeWonEeResOp::Config, table, row.section.as_ptr() as isize, 0, 0);
            if config == EE_WON_EERES_THROWN {
                return EE_WON_EERES_THROWN;
            }
        }
        if call(host, EeWonEeResOp::Read, table, i as isize, config, row.key.as_ptr() as isize) == EE_WON_EERES_THROWN {
            return EE_WON_EERES_THROWN;
        }
    }
    0
}

/// EELobbyResource_Destroy: every string reset to the empty one (`= GetEmptyGUIStringData()`), in the rows' order.
pub extern "C" fn ee_won_eeresource_destroy() {
    check_count(STRINGS.len());
    for slot in &STRINGS {
        slot.set(0);
    }
}

/// EELobbyResource_Named's row: the string of a global's name; the program stops for a name the table lacks.
pub fn index(name: &CStr, strings: usize) -> usize {
    let Some(idx) = find(name) else {
        eprintln!("EELobbyResource: no string {}", name.to_string_lossy());
        std::process::abort();
    };
    if idx >= strings {
        eprintln!("EELobbyResource: no string {}", name.to_string_lossy());
        std::process::abort();
    }
    idx
}

/// EELobbyResource_Load in the game (R6 WON round 54: its C++ host went): every row's string read from its
/// section's group on the table's Rust object `table`; EE_WON_THROWN when a read threw (the rest not read).
fn game_load(table: *mut c_void) -> isize {
    let mut res = std::ptr::null_mut();
    for (i, row) in EE_RESOURCES.iter().enumerate() {
        if i == 0 || EE_RESOURCES[i - 1].section != row.section {
            res = match crate::resource::game_section(table, row.section) {
                Ok(r) => r,
                Err(t) => return t,
            };
        }
        let r = crate::resource::game_read_string(res, row.key, ee_won_eeresource_string(i) as isize);
        if r == ee_won_net::exc::EE_WON_THROWN {
            return r;
        }
    }
    0
}

/// `RegisterGlueResourceFunc(EELobbyResource_Load)` on the table's Rust object `table` in the game (0: the host's).
pub(crate) fn game_init(table: isize) {
    if table != 0 && ee_won_gui::compobj::is_real_game() {
        // SAFETY: the game's live table
        unsafe { ee_won_gui::compcfg::register_rust_glue(table as *mut c_void, game_load) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static THROW_AT: std::cell::Cell<isize> = const { std::cell::Cell::new(-1) };
    }

    fn host(op: EeWonEeResOp, _: *mut c_void, a: isize, b: isize, c: isize) -> isize {
        let text = |p: isize| unsafe { CStr::from_ptr(p as *const c_char) }.to_str().unwrap().to_string();
        let line = match op {
            EeWonEeResOp::Config => format!("config {}", text(a)),
            EeWonEeResOp::Read => format!("get {} -> {}", text(c), EE_RESOURCES[a as usize].name.to_str().unwrap()),
        };
        LOG.with(|l| l.borrow_mut().push(line));
        let n = LOG.with(|l| l.borrow().len()) as isize;
        if THROW_AT.with(|t| t.get()) == n {
            return EE_WON_EERES_THROWN;
        }
        if op == EeWonEeResOp::Config {
            0x100 + b
        } else {
            0
        }
    }

    #[test]
    fn the_loader_and_reset_run_the_tables_statements() {
        LOG.with(|l| l.borrow_mut().clear());
        assert_eq!(ee_won_eeresource_load(std::ptr::null_mut(), EE_RESOURCES.len(), Some(host)), 0);
        let reads: Vec<String> = statements().into_iter().filter(|s| !s.starts_with("erase ")).collect();
        assert_eq!(LOG.with(|l| l.take()), reads);
        // the reset: every string the empty text
        ee_won_eeresource_destroy();
        let empty = ee_won_gui::guistrobj::ee_won_gstr_empty();
        for i in 0..EE_RESOURCES.len() {
            assert_eq!(string_data(i), empty);
        }
    }

    #[test]
    fn a_read_that_threw_stops_the_loader() {
        LOG.with(|l| l.borrow_mut().clear());
        THROW_AT.with(|t| t.set(3));
        assert_eq!(ee_won_eeresource_load(std::ptr::null_mut(), EE_RESOURCES.len(), Some(host)), EE_WON_EERES_THROWN);
        THROW_AT.with(|t| t.set(-1));
        assert_eq!(LOG.with(|l| l.take()), statements()[..3].to_vec());
    }

    #[test]
    fn a_name_finds_its_row() {
        assert_eq!(index(c"gEELobbyGame_StartGameError", EE_RESOURCES.len()), 71);
    }

    #[test]
    fn the_table_is_the_originals_statements() {
        let golden: Vec<&str> = include_str!("golden_eeresource.txt").lines().collect();
        let got = statements();
        assert_eq!(got.len(), golden.len());
        for (k, (g, w)) in got.iter().zip(&golden).enumerate() {
            assert_eq!(g, w, "statement {k}");
        }
    }

    #[test]
    fn rows() {
        assert_eq!(EE_RESOURCES.len(), 73);
        let names: std::collections::BTreeSet<&CStr> = EE_RESOURCES.iter().map(|r| r.name).collect();
        assert_eq!(names.len(), EE_RESOURCES.len(), "each global once");
        // every global is its key's, after its section's prefix
        for row in EE_RESOURCES {
            let name = row.name.to_str().unwrap();
            assert!(name.starts_with("gEELobby") && name.ends_with(&format!("_{}", row.key.to_str().unwrap())));
        }
        assert_eq!(EE_RESOURCES[0].name, c"gEELobbyGameOptionsCtrl_Epoch1");
        assert_eq!(EE_RESOURCES[0].section, EE_RESOURCES[1].section);
        assert!(EE_RESOURCES.get(73).is_none());
    }

    #[test]
    fn a_global_is_found_by_its_name() {
        assert_eq!(find(c"gEELobbyGameOptionsCtrl_Epoch1"), Some(0));
        assert_eq!(find(c"gEELobbyInterface_LoadGameError"), Some(67));
        assert_eq!(find(c"gEELobbyGame_EveryoneOnSameTeam"), Some(72));
        assert_eq!(find(c"gEELobbyGame_Nothing"), None);
    }
}
