//! EE-SIM process settings, output, per-game stderr redirection and RNG tracing.
//! On Windows the CRT owns descriptor 2 independently of the process standard
//! handles. Keep writes and redirection on the same CRT there.

use std::ffi::CString;
use std::io::Write as _;
use std::sync::{Arc, Mutex};

/// A NUL-ended copy of the text (any NUL in it dropped).
fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// HostSetEnv: the C library's environment (`_putenv_s` / `setenv`), which the game's `getenv` reads.
pub fn set_env(name: &str, value: &str) {
    let (n, v) = (c(name), c(value));
    #[cfg(not(test))]
    // SAFETY: startup only, before worker threads are started. Both strings are NUL terminated.
    unsafe {
        #[cfg(windows)]
        libc::putenv_s(n.as_ptr(), v.as_ptr());
        #[cfg(not(windows))]
        libc::setenv(n.as_ptr(), v.as_ptr(), 1);
    }
    #[cfg(test)]
    let _ = (n, v);
}

/// The batch's original stderr. Keep the duplicate alive for markers and
/// restoration without handing arbitrary descriptor numbers to the driver.
pub struct SavedStderr {
    #[cfg(unix)]
    file: std::fs::File,
    #[cfg(windows)]
    fd: i32,
}

#[cfg(windows)]
impl Drop for SavedStderr {
    fn drop(&mut self) {
        // SAFETY: this object owns the successful _dup result.
        unsafe { libc::close(self.fd) };
    }
}

impl SavedStderr {
    pub fn capture() -> Option<Self> {
        #[cfg(unix)]
        {
            use std::os::fd::AsFd;
            let fd = std::io::stderr().as_fd().try_clone_to_owned().ok()?;
            Some(Self { file: fd.into() })
        }
        #[cfg(windows)]
        {
            // SAFETY: descriptor 2 is the CRT stderr, and failure leaves no owner.
            let fd = unsafe { libc::dup(2) };
            if fd < 0 {
                None
            } else {
                Some(Self { fd })
            }
        }
    }

    /// Write a batch marker even while stderr is redirected to a game.
    pub fn marker(&self, bytes: &[u8]) {
        #[cfg(unix)]
        {
            let _ = std::io::stdout().flush();
            let _ = (&self.file).write_all(bytes);
        }
        #[cfg(windows)]
        // SAFETY: the saved descriptor is live, and each count fits the CRT.
        unsafe {
            libc::fflush(std::ptr::null_mut());
            for chunk in bytes.chunks(i32::MAX as usize) {
                if libc::write(self.fd, chunk.as_ptr().cast(), chunk.len() as u32) != chunk.len() as i32 {
                    break;
                }
            }
        }
    }

    /// Redirect to a game file or restore the captured stream. No redirection
    /// is attempted if capture failed, so stderr can always be restored.
    pub fn redirect(&self, path: Option<&str>) {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            let opened;
            let file = if let Some(path) = path {
                let Ok(file) = std::fs::File::create(path.replace('\0', "")) else { return };
                opened = file;
                &opened
            } else {
                &self.file
            };
            let _ = std::io::stdout().flush();
            let _ = std::io::stderr().flush();
            // SAFETY: both possible sources remain owned through dup2. No FILE
            // or Rust stream object is closed by the caller.
            unsafe {
                libc::fflush(std::ptr::null_mut());
                libc::dup2(file.as_raw_fd(), 2);
            }
        }
        #[cfg(windows)]
        // SAFETY: the CRT file stays live through _dup2, which duplicates its
        // descriptor. Restoration borrows the original _dup result.
        unsafe {
            libc::fflush(std::ptr::null_mut());
            if let Some(path) = path {
                let file = libc::fopen(c(path).as_ptr(), c"w".as_ptr());
                if !file.is_null() {
                    libc::dup2(libc::fileno(file), 2);
                    libc::fclose(file);
                }
            } else {
                libc::dup2(self.fd, 2);
            }
        }
    }
}

/// Stdout (1) or stderr (2), flushed when asked and always for stderr.
pub fn write(stream: i32, bytes: &[u8], flush: bool) {
    #[cfg(all(unix, not(test)))]
    if stream == 1 {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(bytes);
        if flush {
            let _ = out.flush();
        }
    } else {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(bytes);
        let _ = err.flush();
    }
    #[cfg(all(windows, not(test)))]
    {
        extern "C" {
            fn __acrt_iob_func(index: u32) -> *mut libc::FILE;
        }
        // SAFETY: the standard UCRT streams, the bytes borrowed through fwrite.
        unsafe {
            let out = __acrt_iob_func(if stream == 1 { 1 } else { 2 });
            if !bytes.is_empty() {
                libc::fwrite(bytes.as_ptr().cast(), 1, bytes.len(), out);
            }
            if flush || stream == 2 {
                libc::fflush(out);
            }
        }
    }
    #[cfg(test)]
    let _ = (stream, bytes, flush);
}

/// HostQuit: flush the standard streams and exit with the code (Windows: TerminateProcess,
/// so no other thread runs on into the static destructors).
pub fn quit(code: i32) -> ! {
    #[cfg(not(test))]
    {
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
    }
    #[cfg(not(test))]
    // SAFETY: the C library's flush and exit; TerminateProcess on this process
    unsafe {
        libc::fflush(std::ptr::null_mut());
        #[cfg(windows)]
        windows_sys::Win32::System::Threading::TerminateProcess(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            code as u32,
        );
        libc::_exit(code)
    }
    #[cfg(test)]
    std::process::exit(code)
}

// ------------------------------------------------------------------------------------------------ --rng-trace

/// --rng-trace MS=FILE (the save/load fidelity hunt): every draw of the physics random stream after game ms MS
/// (gURandomTraceHook, lle/URandom.h), one line each: the draw's number, the new seed, the game ms, the unit being
/// stepped (0 outside UpdateUnits) and the callers as exe-relative addresses (tools/sim.py resolve adds the map's
/// preferred base). The same MS in a continued game and in the game loaded from its save at MS gives two traces
/// whose first differing caller names the state that differs. At most this many draws; the hook reads only.
pub const RNG_TRACE_MAX: u64 = 50_000;

/// The trace's settings and file (the file opened at the first traced draw, each line written unbuffered).
struct RngTrace {
    path: String,
    after_ms: i32,
    file: Option<std::fs::File>,
    lines: u64,
}

/// One trace line as the C++ printed it (`"%lu %08lx %ld u=%lu"`, then `" %llx"` per frame, then a new line).
pub fn rng_line(number: u64, seed: u32, ms: i32, unit: u64, frames: &[u64]) -> String {
    let mut line = format!("{number} {seed:08x} {ms} u={unit}");
    for f in frames {
        line.push_str(&format!(" {f:x}"));
    }
    line.push('\n');
    line
}

/// The exe-relative return addresses of the hook's callers (Windows; none elsewhere, as the C++'s shim of
/// RtlCaptureStackBackTrace gave), skipping this function and the hook.
#[inline(never)]
fn callers() -> Vec<u64> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleA;
        let mut frames = [std::ptr::null_mut::<c_void>(); 16];
        // SAFETY: a 16-entry buffer; this process's module
        let (count, base) = unsafe {
            (
                windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace(
                    2,
                    16,
                    frames.as_mut_ptr(),
                    std::ptr::null_mut(),
                ),
                GetModuleHandleA(std::ptr::null()) as u64,
            )
        };
        frames[..count as usize].iter().map(|f| *f as u64).filter(|f| *f >= base).map(|f| f - base).collect()
    }
    #[cfg(not(windows))]
    Vec::new()
}

/// The observer runs after the session has advanced its stream and released its lock.
#[inline(never)]
fn rng_draw(trace: &mut RngTrace, stream: &ee_base::random::RandomStream, seed: u32, ms: i32, unit: u64) {
    if ms <= trace.after_ms {
        return;
    }
    if trace.file.is_none() {
        match std::fs::File::create(&trace.path) {
            Ok(f) => trace.file = Some(f),
            Err(_) => {
                stream.set_trace(None);
                return;
            }
        }
    }
    trace.lines += 1;
    if trace.lines > RNG_TRACE_MAX {
        trace.file = None;
        stream.set_trace(None);
        return;
    }
    let mut line = rng_line(trace.lines, seed, ms, unit, &callers());
    if cfg!(windows) {
        line.insert(line.len() - 1, char::from(13u8)); // the C++'s text-mode FILE wrote CR LF
    }
    if let Some(f) = trace.file.as_mut() {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Attach only to the physics stream for this game. Do not keep the game alive.
pub fn rng_trace(shared: &Arc<ee_sim::world::game_hooks::SharedWorld>, ms: i32, path: &str) {
    let trace = Mutex::new(RngTrace { path: path.to_owned(), after_ms: ms, file: None, lines: 0 });
    let owner = Arc::downgrade(shared);
    shared.random.set_trace(Some(Arc::new(move |stream, seed| {
        let Some(game) = owner.upgrade() else { return };
        let Some(clock) = game.clock.snapshot() else { return };
        let unit = game.stepping_unit.load(std::sync::atomic::Ordering::Relaxed);
        let mut trace = trace.lock().unwrap_or_else(|e| e.into_inner());
        rng_draw(&mut trace, stream, seed, clock.mGameTime, u64::from(unit));
    })));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_line_is_the_cs_format() {
        assert_eq!(rng_line(1, 0xab, 1500, 0, &[]), "1 000000ab 1500 u=0\n");
        assert_eq!(rng_line(50000, 0x1234_5678, -1, 77, &[0x1a2b, 0x10]), "50000 12345678 -1 u=77 1a2b 10\n");
    }

    #[test]
    fn rng_trace_records_the_settings() {
        let path = std::env::temp_dir().join(format!("ee-rng-trace-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let game = Arc::new(ee_sim::world::game_hooks::SharedWorld::default());
        let other = ee_sim::world::game_hooks::SharedWorld::default();
        rng_trace(&game, 600, path.to_str().unwrap());
        game.clock.publish();
        game.clock.update(|s| s.mGameTime = 600);
        game.random.generate();
        assert!(!path.exists());
        game.clock.update(|s| s.mGameTime = 601);
        other.random.generate();
        assert!(!path.exists());
        game.stepping_unit.store(15, std::sync::atomic::Ordering::Relaxed);
        game.random.generate();
        game.random.set_trace(None);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert!(text.starts_with(&format!("1 {:08x} 601 u=15", game.random.seed())));
    }

    #[test]
    fn c_strips_nuls() {
        assert_eq!(c("a\0b").as_bytes(), b"ab");
    }

    #[cfg(unix)]
    #[test]
    fn batch_stderr_redirect_and_restore_in_a_child() {
        // Never change the test runner's process-wide descriptor.
        const CHILD: &str = "EE_SIM_STDERR_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["batch_stderr_redirect_and_restore_in_a_child", "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            assert_eq!(output.stderr, b"marker\nrestored\n");
            return;
        }
        let dir = std::env::temp_dir().join(format!("ee-stderr-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("game.err");
        let saved = SavedStderr::capture().unwrap();
        saved.redirect(Some(path.to_str().unwrap()));
        eprintln!("game");
        saved.marker(b"marker\n");
        saved.redirect(None);
        eprintln!("restored");
        assert_eq!(std::fs::read(&path).unwrap(), b"game\n");
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
