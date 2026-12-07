//! The platform layer's leaves in Rust (docs/RUST_PLAN.md R1.1, R1.2). Each platform function or variable here
//! implements the contract formerly declared in `include/platform/Plat*.h` (`src/Platform/{Common,Win32,Posix}` is
//! gone). Text and paths are the game's bytes (RUST_PLAN.md 2.3), never `String`.
//!
//! The rest of the platform layer is still elsewhere and this crate calls it by name: `PlatEventSet` (POSIX timers)
//! and, on POSIX, the thread's last error (`seam`).

#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

pub mod config;
pub mod message;
pub mod path;
pub mod sim;
pub mod sim_clock;
pub mod string;
pub mod time;
pub mod utf8;

/// Copies between C strings and the game's byte strings.
pub(crate) mod c_text {
    use std::ffi::{c_char, CStr};

    /// The bytes of a C string, without its terminator; empty for NULL.
    pub(crate) unsafe fn bytes<'a>(text: *const c_char) -> &'a [u8] {
        if text.is_null() {
            &[]
        } else {
            CStr::from_ptr(text).to_bytes()
        }
    }

    /// `text` and a terminator, cut at its first NUL (a C string cannot go further).
    #[cfg(any(test, unix))]
    pub(crate) fn terminated(text: &[u8]) -> Vec<u8> {
        let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        let mut out = text[..end].to_vec();
        out.push(0);
        out
    }
}

/// Serialises the tests that touch process-wide state (environment, current directory, the multibyte code page).
#[cfg(test)]
pub(crate) static TEST_GLOBALS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Takes `TEST_GLOBALS`, also after another test failed while holding it.
#[cfg(test)]
pub(crate) fn test_globals() -> std::sync::MutexGuard<'static, ()> {
    TEST_GLOBALS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A process environment change for a test.
#[cfg(test)]
pub(crate) fn test_set_env(name: &str, value: &str) {
    std::env::set_var(name, value);
}

/// A fresh directory for a test's files, as bytes ending in a separator.
#[cfg(test)]
pub(crate) fn test_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ee_plat_core-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Removes a test's directory at its end. Another holder of the directory or of a file in it (a virus scanner or the
/// indexer on the files just written, another test thread's relative path while the directory was the current one)
/// makes Windows refuse the removal for a moment ("used by another process", seen once in 80 loaded runs of
/// `enter_data_root_changes_the_directory`): this waits for the removal instead of failing the test at its cleanup.
#[cfg(test)]
pub(crate) fn test_remove_dir(dir: impl AsRef<std::path::Path>) {
    let start = std::time::Instant::now();
    loop {
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) if start.elapsed() > std::time::Duration::from_secs(30) => {
                panic!("{}: still not removable after 30 s: {e}", dir.as_ref().display())
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}
