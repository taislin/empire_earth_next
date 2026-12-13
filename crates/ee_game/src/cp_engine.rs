//! The computer player's engine per computer seat and the AI manifest (`ee/EECPEngine.h`; docs/AI_LUA_PLAN.md §5 S0,
//! "AI manifest"), whole in Rust since the game's leaves round 1 (EECPEngine.cpp): the manifest's files (EE_AI_SCRIPTS's
//! folder, TEST ONLY, before Data\ai), its read once per process (the document's checks are ee_sim ai manifest.rs),
//! the lobby's choices, EE_AI_ENGINE's overrides (TEST ONLY), the resolve of random (ee_sim ai seat.rs), the AI
//! folder's hash and the engine's log lines. The seats' own state (EEComputerPlayer::mEngine, the next state's AI id)
//! stays with the computer player (EECPNext.cpp).

use std::sync::OnceLock;

use ee_sim::ai::json;
use ee_sim::ai::manifest::{self, Entry};
use ee_sim::ai::seat;

/// `EEComputerPlayer::mEngine`: the engine a computer player plays with.
/// cbindgen:enum-class=false
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types, clippy::enum_variant_names)]
pub enum EECPEngineKind {
    kEECPEngineClassic = 0,
    kEECPEngineNext = 1,
}

/// The lobby's choices (`EEGameOptionsPlayer::mEngine`; the engine box's lines, in this order): 0 classic, 1 random,
/// 2 + k the manifest's entry k.
/// cbindgen:enum-class=false
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types, clippy::enum_variant_names)]
pub enum EECPEngineChoice {
    kEECPChoiceClassic = 0,
}
const CHOICE_CLASSIC: u64 = EECPEngineChoice::kEECPChoiceClassic as u64;
const CHOICE_RANDOM: u64 = 1;
const CHOICE_FIRST_AI: u64 = 2;
/// The manifest's entries past this are not offered to the resolve (`kEECPMaxAIs`).
const MAX_AIS: usize = 64;

// ---- the platform: the game's file paths, folder walk, environment

/// The game's path form in the system's (`EECPAINative`: `\` as `/` off Windows), NUL ended.
#[cfg(test)]
fn native(path: &[u8]) -> Vec<u8> {
    let mut p: Vec<u8> = path.iter().map(|&c| if cfg!(windows) || c != b'\\' { c } else { b'/' }).collect();
    p.push(0);
    p
}

/// Resolve a game path to a native `PathBuf` (case-insensitive via `resolve_path` on Unix).
fn resolve_native(path: &[u8]) -> Option<std::path::PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let bytes = ee_base::plat_core::path::resolve_path(path)?;
        Some(std::path::PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }
    #[cfg(windows)]
    {
        Some(std::path::PathBuf::from(String::from_utf8_lossy(path).into_owned()))
    }
}

/// `EECPAIReadFile`: the whole file in binary mode (None: it does not open or a read fails).
fn read_file(path: &[u8]) -> Option<Vec<u8>> {
    std::fs::read(resolve_native(path)?).ok()
}

/// `EECPAIFileExists`
fn file_exists(path: &[u8]) -> bool {
    resolve_native(path).is_some_and(|p| std::fs::File::open(p).is_ok())
}

/// The process environment variable's value.
fn env(name: &str) -> Option<Vec<u8>> {
    let value = std::env::var_os(name)?;
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Some(value.into_vec())
    }
    #[cfg(windows)]
    {
        Some(value.to_string_lossy().into_owned().into_bytes())
    }
}

/// EE_AI_SCRIPTS's folder with a trailing separator (empty: unset).
fn override_folder() -> &'static [u8] {
    static DIR: OnceLock<Vec<u8>> = OnceLock::new();
    DIR.get_or_init(|| match env("EE_AI_SCRIPTS") {
        Some(mut d) if !d.is_empty() => {
            if !matches!(d.last(), Some(b'\\' | b'/')) {
                d.push(b'\\');
            }
            d
        }
        _ => Vec::new(),
    })
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

// ---- the log

/// `EECPEngineLog`'s line of an already formatted text (`%s`: up to its first NUL, cut at 899 bytes as the C++'s
/// 900-byte buffer): "EE-AI engine <text>" to the debug output, the game log when one is open, EE-SIM's stderr.
pub fn log(text: &[u8]) {
    let text = &text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())];
    let text = &text[..text.len().min(899)];
    let line = cat(&[b"EE-AI engine ", text, b"\n"]);
    // `ESDebugOut("%s", text)`: the Error System's filters and the debugger
    #[cfg(not(test))]
    ee_base::error::debug_out(&line);
    if crate::game_log::ee_game_log_on() {
        crate::game_log::log_line_bytes(&line);
    }
    if ee_base::plat_core::sim::gPlatSimMode.get() != 0 {
        use std::io::Write;
        let mut e = std::io::stderr().lock();
        let _ = e.write_all(b"SIM ");
        let _ = e.write_all(&line);
        let _ = e.flush();
    }
}

// ---- the manifest

/// The relative path of a script module (`.` as folders, `.lua`).
fn script_path(module: &[u8]) -> Vec<u8> {
    let mut p: Vec<u8> = module.iter().map(|&c| if c == b'.' { b'\\' } else { c }).collect();
    p.extend_from_slice(b".lua");
    p
}

/// `EECPAIScriptExists`: the script's file is in EE_AI_SCRIPTS's folder or Data\ai.
fn script_exists(module: &[u8]) -> bool {
    let rel = script_path(module);
    let o = override_folder();
    (!o.is_empty() && file_exists(&cat(&[o, &rel]))) || file_exists(&cat(&[b"Data\\ai\\", &rel]))
}

/// The summary line's list of ids ("none" when empty; "(not random)" after an AI the lobby's Random skips).
pub fn id_list(entries: &[Entry]) -> Vec<u8> {
    let mut ids = Vec::new();
    for a in entries {
        if !ids.is_empty() {
            ids.push(b',');
        }
        ids.extend_from_slice(&a.id);
        if !a.random {
            ids.extend_from_slice(b"(not random)");
        }
    }
    if ids.is_empty() {
        ids.extend_from_slice(b"none");
    }
    ids
}

fn read_manifest() -> Vec<Entry> {
    let o = override_folder();
    let (path, text) = match (!o.is_empty()).then(|| read_file(&cat(&[o, b"ais.json"]))).flatten() {
        Some(t) => (cat(&[o, b"ais.json"]), t),
        None => match read_file(b"Data\\ai\\ais.json") {
            Some(t) => (b"Data\\ai\\ais.json".to_vec(), t),
            None => {
                log(b"no Data/ai/ais.json: the lobby offers only classic and random");
                return Vec::new();
            }
        },
    };
    let m = manifest::read(json::parse(&text, serde_json::from_slice), &path, &mut |module| script_exists(module));
    for l in &m.log {
        log(l);
    }
    if !m.listed {
        return m.entries; // (the document is not a manifest: logged)
    }
    let count = m.entries.len().to_string();
    let hash = format!("{:08x}", folder_hash());
    let line = cat(&[
        cs(&path),
        b": ",
        count.as_bytes(),
        b" AIs (",
        cs(&id_list(&m.entries)),
        b") folder hash ",
        hash.as_bytes(),
    ]);
    log(&line);
    m.entries
}

/// A text as `%s` prints it: up to its first NUL.
fn cs(text: &[u8]) -> &[u8] {
    &text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())]
}

/// Keep the parsed records themselves for the lifetime of the process.
fn ais() -> &'static [Entry] {
    static AIS: OnceLock<Vec<Entry>> = OnceLock::new();
    AIS.get_or_init(read_manifest)
}

/// `EECPClassicAI`: the manifest's first AI marked "classic".
pub fn classic() -> Option<usize> {
    ais().iter().position(|a| a.classic)
}

/// `EECPAIByChoice`: choice 0 the "classic" AI, 2 + k the entry k; None for random or out of range.
pub fn by_choice(choice: u64) -> Option<usize> {
    if choice == CHOICE_CLASSIC {
        return classic();
    }
    let k = choice.checked_sub(CHOICE_FIRST_AI)? as usize;
    (k < ais().len()).then_some(k)
}

/// `EECPAIByID`
pub fn by_id(id: &[u8]) -> Option<usize> {
    find_id(ais(), id)
}

fn find_id(entries: &[Entry], id: &[u8]) -> Option<usize> {
    entries.iter().position(|a| a.id == id)
}

/// Safe manifest entry lookup by index.
pub fn entry_at(k: usize) -> Option<&'static Entry> {
    ais().get(k)
}

/// Safe manifest entry lookup by id.
pub fn entry_by_id(id: &[u8]) -> Option<&'static Entry> {
    by_id(id).and_then(entry_at)
}

/// Safe manifest entry lookup by lobby choice.
pub fn entry_by_choice(choice: u64) -> Option<&'static Entry> {
    by_choice(choice).and_then(entry_at)
}

/// Safe manifest entry for the "classic" AI.
pub fn classic_entry() -> Option<&'static Entry> {
    classic().and_then(entry_at)
}

/// `EECPEngineChoiceText`'s AI branch: the manifest entry a choice names, its lobby text (the id when it has none).
pub fn choice_name(choice: u64) -> Option<Vec<u8>> {
    by_choice(choice).and_then(|k| ais().get(k)).map(|e| e.name.clone())
}

/// `EECPChoiceByName`: classic and random need no manifest (it is read at its first use).
pub fn choice_by_name(name: &[u8]) -> i64 {
    let choice = seat::choice_by_name(name, &[]);
    if choice == CHOICE_CLASSIC as i64 || choice == CHOICE_RANDOM as i64 {
        return choice;
    }
    let ids: Vec<&[u8]> = ais().iter().map(|a| a.id.as_slice()).collect();
    seat::choice_by_name(name, &ids)
}

/// `EECPEngineChoiceCount`: 2 + the manifest's entries.
pub fn ee_cp_engine_choice_count() -> u64 {
    CHOICE_FIRST_AI + ais().len() as u64
}

/// The manifest's AI ids in order (EE-SIM's list of ids).
pub fn engine_ids() -> Vec<String> {
    ais().iter().map(|e| String::from_utf8_lossy(&e.id).into_owned()).collect()
}

// ---- the folder's hash

/// FNV-1a 32 of `data` from `h`; `skip_cr` drops carriage returns (the same scripts written on Windows and elsewhere
/// hash alike).
pub fn hash_bytes(mut h: u32, data: &[u8], skip_cr: bool) -> u32 {
    for &c in data {
        if skip_cr && c == b'\r' {
            continue;
        }
        h ^= u32::from(c);
        h = h.wrapping_mul(16_777_619);
    }
    h
}

/// Every ais.json (the root's) and *.lua under `folder` (game form, trailing backslash), relative paths with `\`.
fn list_files(folder: &[u8], relative: &[u8], depth: u32, out: &mut Vec<Vec<u8>>) {
    if depth > 8 {
        return;
    }
    let Some(dir_path) = resolve_native(&cat(&[folder, relative])) else { return };
    let Ok(entries) = std::fs::read_dir(dir_path) else { return };
    for entry in entries.flatten() {
        let os_name = entry.file_name();
        #[cfg(unix)]
        let name: Vec<u8> = {
            use std::os::unix::ffi::OsStrExt;
            os_name.as_bytes().to_vec()
        };
        #[cfg(windows)]
        let name: Vec<u8> = os_name.to_string_lossy().into_owned().into_bytes();
        if name == b"." || name == b".." {
            continue;
        }
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        if is_dir {
            list_files(folder, &cat(&[relative, &name, b"\\"]), depth + 1, out);
        } else {
            let lower = name.to_ascii_lowercase();
            let lua = lower.len() > 4 && lower.ends_with(b".lua");
            if lua || (relative.is_empty() && lower == b"ais.json") {
                out.push(cat(&[relative, &name]));
            }
        }
    }
}

/// The files' hash order: (the relative path with `/` and in lower case, the path), sorted.
pub fn hash_order(files: Vec<Vec<u8>>) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut keyed: Vec<(Vec<u8>, Vec<u8>)> = files
        .into_iter()
        .map(|f| (f.iter().map(|&c| if c == b'\\' { b'/' } else { c.to_ascii_lowercase() }).collect(), f))
        .collect();
    keyed.sort();
    keyed
}

fn hash_folder(folder: &[u8], mut h: u32) -> u32 {
    let mut files = Vec::new();
    list_files(folder, b"", 0, &mut files);
    for (key, path) in hash_order(files) {
        let Some(text) = read_file(&cat(&[folder, &path])) else { continue };
        let mut k = key.clone();
        k.push(0);
        h = hash_bytes(h, &k, false);
        h = hash_bytes(h, &text, true);
    }
    h
}

/// `EECPAIFolderHash`: ais.json and every .lua of Data\ai, then of EE_AI_SCRIPTS's folder (part of the checksum a
/// joiner must match), once.
pub fn folder_hash() -> u32 {
    static HASH: OnceLock<u32> = OnceLock::new();
    *HASH.get_or_init(|| {
        let h = hash_folder(b"Data\\ai\\", 2_166_136_261);
        let o = override_folder();
        if o.is_empty() {
            h
        } else {
            hash_folder(o, h)
        }
    })
}

/// `EECPAIFolderHash`
pub fn ee_cp_engine_folder_hash() -> u32 {
    folder_hash()
}

// ---- the resolve

/// EE_AI_ENGINE (TEST ONLY): the choices in turn by player id from player 1 (empty: unset); an unknown name is logged
/// and skipped.
fn overrides() -> &'static [i64] {
    static CHOICES: OnceLock<Vec<i64>> = OnceLock::new();
    CHOICES.get_or_init(|| {
        let mut out = Vec::new();
        let Some(value) = env("EE_AI_ENGINE").filter(|v| !v.is_empty()) else { return out };
        for name in value.split(|&c| c == b',') {
            let choice = choice_by_name(name);
            if choice >= 0 {
                out.push(choice);
            } else {
                log(&cat(&[b"EE_AI_ENGINE: unknown engine '", name, b"' ignored"]));
            }
        }
        out
    })
}

/// `EECPEngineResolve`: the choice a computer player of lobby slot `slot` plays with (seat.rs).
pub fn ee_cp_engine_resolve(choice: u64, seed: u64, slot: u64, player_id: u64) -> u64 {
    let o = overrides();
    let random: Vec<bool> = ais().iter().take(MAX_AIS).map(|a| a.random).collect();
    seat::resolve(choice, seed, slot, player_id, o, &random)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, random: bool) -> Entry {
        Entry { id: id.as_bytes().to_vec(), random, ..Default::default() }
    }

    #[test]
    fn saved_ai_ids_match_whole_manifest_ids() {
        let entries = [entry("boom", false), entry("boom_2", true)];
        assert_eq!(find_id(&entries, b"boom_2"), Some(1));
        assert_eq!(find_id(&entries, b"boom"), Some(0));
        assert_eq!(find_id(&entries, b"boom\0suffix"), None);
        assert_eq!(find_id(&entries, b"BOOM"), None);
        assert_eq!(find_id(&entries, b""), None);
    }

    #[test]
    fn the_summary_lists_ids_and_marks_the_unrandom() {
        assert_eq!(id_list(&[]), b"none");
        assert_eq!(id_list(&[entry("boom", true), entry("classic_lua", false)]), b"boom,classic_lua(not random)");
    }

    #[test]
    fn scripts_are_lua_files_under_folders() {
        assert_eq!(script_path(b"lib.boom"), b"lib\\boom.lua");
        assert_eq!(native(b"Data\\ai\\x")[..9], if cfg!(windows) { *b"Data\\ai\\x" } else { *b"Data/ai/x" });
    }

    #[test]
    fn the_hash_is_fnv1a_without_carriage_returns() {
        assert_eq!(hash_bytes(2_166_136_261, b"", false), 2_166_136_261);
        assert_eq!(hash_bytes(2_166_136_261, b"a", false), 0xe40c_292c);
        assert_eq!(hash_bytes(2_166_136_261, b"a\r", true), 0xe40c_292c);
        assert_ne!(hash_bytes(2_166_136_261, b"a\r", false), 0xe40c_292c);
    }

    #[test]
    fn files_hash_in_lower_case_slash_order() {
        let order = hash_order(vec![b"b.lua".to_vec(), b"Lib\\A.lua".to_vec(), b"ais.json".to_vec()]);
        let keys: Vec<&[u8]> = order.iter().map(|(k, _)| k.as_slice()).collect();
        assert_eq!(keys, [&b"ais.json"[..], b"b.lua", b"lib/a.lua"]);
        assert_eq!(order[2].1, b"Lib\\A.lua");
    }

    #[test]
    fn classic_and_random_need_no_manifest() {
        assert_eq!(choice_by_name(b"classic"), 0);
        assert_eq!(choice_by_name(b"random"), 1);
    }
}
