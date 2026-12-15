//! Files under the game's startup directory (`gStartupDirectory`), listed and deleted on the native file system: what
//! the toolkit's file lists and file combo boxes found and deleted through their search paths, for the model-backed
//! screens that keep those lists themselves (the civilization builder's dialogs, the campaign editor's backgrounds).

/// The startup directory followed by `subdirectory` (the game's form: backslashes, ending in one).
pub(crate) fn directory(subdirectory: &[u8]) -> Vec<u8> {
    let mut directory = ee_base::ustring::startup_path(true).bytes().to_vec();
    directory.extend_from_slice(subdirectory);
    directory
}

/// A game-form path on the native file system.
pub(crate) fn native(path: &[u8]) -> Option<std::path::PathBuf> {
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

/// The names of the files (not the directories) in the game-form directory `directory`, in the order the file system
/// lists them; none when it cannot be read.
pub(crate) fn file_names(directory: &[u8]) -> Vec<Vec<u8>> {
    let mut names = Vec::new();
    if let Some(entries) = native(directory).and_then(|d| std::fs::read_dir(d).ok()) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                names.push(entry.file_name().to_string_lossy().into_owned().into_bytes());
            }
        }
    }
    names
}
