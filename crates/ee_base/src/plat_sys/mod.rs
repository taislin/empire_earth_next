//! The OS part of the platform layer: PlatFile and PlatThread, implementing the contracts formerly
//! declared in `include/platform/Plat*.h`. One implementation per function replaces `src/Platform/{Win32,Posix}`; the
//! differences between systems are `cfg(windows)` / `cfg(unix)` modules.
//!
//! Windows: the same Win32 imports as the C++ (`CreateFileA`, `WaitForSingleObject`, a `CRITICAL_SECTION` per
//! `PlatMutex`, ...), because the test harness patches the exe's import slots and casts a `PlatMutex*` to a
//! `CRITICAL_SECTION*` (PORT_LEARNINGS "Cross-platform: the platform layer").
//! POSIX: the game's Windows-form paths go through `PlatPathToNative` / `PlatPathFromNative` (`native_path`).

#![allow(non_snake_case, non_camel_case_types)]

pub mod constants;

#[cfg(any(windows, test))]
mod cstr;
#[allow(clippy::missing_safety_doc)]
pub mod file;
#[allow(clippy::missing_safety_doc)]
pub mod thread;
pub mod udp;

#[cfg(unix)]
pub(crate) mod last_error;
#[cfg(unix)]
mod native_path;
#[cfg(any(unix, test))]
mod text_mode;
#[cfg(any(unix, test))]
mod wildcard;

#[cfg(test)]
mod test_util;
