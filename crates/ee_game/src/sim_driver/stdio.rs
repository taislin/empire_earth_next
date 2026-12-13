//! EE-SIM process settings, output, per-game stderr redirection and RNG tracing.
//! On Windows the CRT owns descriptor 2 independently of the process standard
//! handles. Keep writes and redirection on the same CRT there.

#[cfg(not(test))]
use crate::gamecpp as gc;
use std::ffi::CString;
#[cfg(any(unix, not(test)))]
use std::io::Write as _;
use std::sync::Mutex;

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

/// HostQuit: the capture and the streams flushed, then the process ended with the code (Windows: TerminateProcess,
/// so no other thread runs on into the static destructors).
pub fn quit(code: i32) -> ! {
    #[cfg(not(test))]
    {
        ee_sim::app::capture::ee_app_capture_flush();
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
    #[cfg_attr(test, allow(dead_code))]
    file: Option<std::fs::File>,
    lines: u64,
}

static RNG: Mutex<Option<RngTrace>> = Mutex::new(None);

/// One trace line as the C++ printed it (`"%lu %08lx %ld u=%lu"`, then `" %llx"` per frame, then a new line).
pub fn rng_line(number: u64, seed: u32, ms: i32, unit: u64, frames: &[u64]) -> String {
    let mut line = format!("{number} {seed:08x} {ms} u={unit}");
    for f in frames {
        line.push_str(&format!(" {f:x}"));
    }
    line.push('\n');
    line
}

/// gURandomTraceHook (ee_base random).
#[cfg(not(test))]
mod rng_hook {
    use ee_base::random::{set_trace_hook, EeURandom, EeURandomTraceHook};

    pub fn set(on: bool) {
        let hook: EeURandomTraceHook = if on { Some(super::rng_draw) } else { None };
        set_trace_hook(hook);
    }

    pub fn seed(r: &EeURandom) -> u32 {
        r.seed
    }
}

/// The exe-relative return addresses of the hook's callers (Windows; none elsewhere, as the C++'s shim of
/// RtlCaptureStackBackTrace gave), skipping this function and the hook.
#[cfg(not(test))]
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

/// gURandomTraceHook: a draw of any generator; only the physics' stream after the trace's game ms is written.
#[cfg(not(test))]
#[inline(never)]
fn rng_draw(r: &ee_base::random::EeURandom) {
    let physics = gc::globals::get!(gPhysics);
    if physics.is_null() || !std::ptr::eq(crate::rts::physics::random_of(physics as usize), r) {
        return;
    }
    // Only borrow the saved block. The generator is still drawing from
    // the adjacent random field and must not be reborrowed through physics.
    let saved = physics.wrapping_byte_add(std::mem::offset_of!(crate::physics::EePhysicsObject, saved));
    let ms = gc::records::ref_of(saved.cast::<ee_sim::units::physics_save::EeUnitsPhysicsSaved>()).mGameTime;
    let mut guard = RNG.lock().unwrap_or_else(|e| e.into_inner());
    let Some(trace) = guard.as_mut() else { return };
    if ms <= trace.after_ms {
        return;
    }
    if trace.file.is_none() {
        match std::fs::File::create(&trace.path) {
            Ok(f) => trace.file = Some(f),
            Err(_) => {
                rng_hook::set(false);
                return;
            }
        }
    }
    trace.lines += 1;
    if trace.lines > RNG_TRACE_MAX {
        trace.file = None;
        rng_hook::set(false);
        return;
    }
    let stepping = crate::gamecpp::globals::get!(gPhysicsSteppingUnit) as usize;
    let unit = if stepping != 0 { gc::unit_id(stepping) as u64 } else { 0 };
    let mut line = rng_line(trace.lines, rng_hook::seed(r), ms, unit, &callers());
    if cfg!(windows) {
        line.insert(line.len() - 1, char::from(13u8)); // the C++'s text-mode FILE wrote CR LF
    }
    if let Some(f) = trace.file.as_mut() {
        let _ = f.write_all(line.as_bytes());
    }
}

/// HostRngTrace: the trace from game ms `ms` into the file.
pub fn rng_trace(ms: i32, path: &str) {
    *RNG.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(RngTrace { path: path.to_string(), after_ms: ms, file: None, lines: 0 });
    #[cfg(not(test))]
    rng_hook::set(true);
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
        rng_trace(600, "x.txt");
        let g = RNG.lock().unwrap();
        let t = g.as_ref().unwrap();
        assert_eq!((t.after_ms, t.path.as_str(), t.lines), (600, "x.txt", 0));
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
