//! Snapshot the files reachable by Lua's restricted require() before any
//! seat runs. The save-check interpreter uses the same bytes as the game.

use ee_sim::ai::{lua_host::module_name, LuaModules};
use std::io::Read;
use std::path::Path;

pub(crate) fn lua_modules() -> LuaModules {
    let mut modules = snapshot(super::resolve_native(b"Data\\ai").as_deref());
    if let Some(path) = std::env::var("EE_AI_SCRIPTS").ok().filter(|s| !s.is_empty()) {
        modules.overlay(snapshot(super::resolve_native(path.as_bytes()).as_deref()));
    }
    modules
}

fn snapshot(root: Option<&Path>) -> LuaModules {
    let mut modules = LuaModules::default();
    if let Some(root) = root {
        collect(root, "", &mut modules);
    }
    modules
}

fn collect(folder: &Path, prefix: &str, modules: &mut LuaModules) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|item| item.file_name());
    for entry in entries {
        let Ok(name) = entry.file_name().into_string() else { continue };
        // Only the configured root may itself be a link. Do not follow
        // nested links, junctions or device files while scanning scripts.
        let Ok(metadata) = std::fs::symlink_metadata(entry.path()) else { continue };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
            if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                continue;
            }
        }
        let stem = if metadata.is_dir() {
            name.as_str()
        } else if metadata.is_file() {
            let Some((stem, suffix)) = name.rsplit_once('.') else { continue };
            if !suffix.eq_ignore_ascii_case("lua") {
                continue;
            }
            stem
        } else {
            continue;
        };
        // A Lua module is at most 96 ASCII bytes, dots included. Checking
        // directory names too bounds recursion without a second depth limit.
        if stem.is_empty() || stem.contains('.') || !module_name(format!("{prefix}{stem}").as_bytes()) {
            continue;
        }
        if metadata.is_dir() {
            collect(&entry.path(), &format!("{prefix}{stem}."), modules);
        } else {
            let Ok(mut file) = std::fs::File::open(entry.path()) else { continue };
            let mut bytes = Vec::new();
            let contents = file.read_to_end(&mut bytes).ok().map(|_| bytes);
            modules.insert(format!("ai\\{}{name}", prefix.replace('.', "\\")), contents);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_overlays_nested_modules_and_freezes_missing_and_present_files() {
        let dir = std::env::temp_dir().join(format!("ee_ai_snapshot_{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let base = dir.join("base");
        let overrides = dir.join("overrides");
        std::fs::create_dir_all(base.join("lib")).unwrap();
        std::fs::create_dir_all(overrides.join("Lib")).unwrap();
        std::fs::write(base.join("lib/choice.lua"), b"default").unwrap();
        std::fs::write(base.join("empty.lua"), b"").unwrap();
        std::fs::write(overrides.join("Lib/choice.LUA"), b"override").unwrap();
        std::fs::write(overrides.join("bad.name.lua"), b"invalid").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&base, overrides.join("outside")).unwrap();
        let mut modules = snapshot(Some(&base));
        modules.overlay(snapshot(Some(&overrides)));
        std::fs::write(base.join("missing.lua"), b"late").unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(modules.get(r"ai\lib\choice.lua"), Some(&b"override"[..]));
        assert_eq!(modules.get(r"ai\empty.lua"), Some(&b""[..]));
        assert_eq!(modules.get(r"ai\missing.lua"), None);
        assert_eq!(modules.get(r"ai\bad.name.lua"), None);
        assert_eq!(modules.get(r"ai\outside\empty.lua"), None);
    }
}
