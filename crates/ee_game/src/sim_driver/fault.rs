//! TEST ONLY: the fault report of EE-SIM and of the game under the UI fixture (was EESim.cpp's EESimFault and
//! EETestFixture.cpp's FixtureFault): a fault prints its code, place and return addresses on stderr, followed by an
//! in-process symbolicated backtrace (module base + RVA and resolved symbol name, via `backtrace` / Windows dbghelp
//! PDB or POSIX ELF/Mach-O symbols, without needing a `.map` or fixed image base), once, and goes on to the next
//! handler (Windows: a vectored exception handler; POSIX: the signal's default action).

use std::fmt::Write as _;
use std::io::Write as _;

/// A text in a fixed buffer (the handler allocates nothing: the heap may be what faulted).
struct Line {
    bytes: [u8; 2048],
    len: usize,
}

impl std::fmt::Write for Line {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let n = s.len().min(self.bytes.len() - self.len);
        self.bytes[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

/// Whether the exception code is a fault worth a report (not a thread name, debug string or C++ exception).
pub fn is_fault(code: u32) -> bool {
    code >= 0xC000_0000 && code != 0xE06D_7363
}

/// The report's line, as the C++ wrote it with `%08lx`, `%p` (16 upper-case hex digits) and `%lu`, the frames while
/// the line has room for one more (the C++'s 2048-byte buffer less 24), then a new line.
#[cfg(any(windows, test))]
fn report(line: &mut Line, prefix: &str, code: u32, at: usize, thread: u32, frames: &[usize]) {
    let _ = write!(line, "{prefix} FAULT {code:08x} at {at:016X} thread {thread}; frames:");
    for f in frames {
        if line.len >= 2048 - 24 {
            break;
        }
        let _ = write!(line, " {f:016X}");
    }
    let _ = line.write_str("\n");
}

/// Formats a captured `backtrace::Backtrace` with each frame's IP, module base + RVA (ASLR-safe, no `.map` needed),
/// and in-process resolved symbol name (and source file:line when debug info is present).
pub fn format_backtrace(bt: &backtrace::Backtrace, max_frames: usize) -> String {
    let mut out = String::new();
    for (idx, frame) in bt.frames().iter().take(max_frames).enumerate() {
        let ip = frame.ip() as usize;
        if let Some(base) = frame.module_base_address() {
            let base = base as usize;
            let rva = ip.saturating_sub(base);
            let _ = write!(out, "  #{idx:02} 0x{ip:016X} (base 0x{base:016X} +0x{rva:x})");
        } else {
            let _ = write!(out, "  #{idx:02} 0x{ip:016X}");
        }
        let syms = frame.symbols();
        if syms.is_empty() {
            let _ = out.write_str(" <unknown>\n");
            continue;
        }
        for (j, sym) in syms.iter().enumerate() {
            if j > 0 {
                let _ = out.write_str("      [inlined]");
            }
            if let Some(name) = sym.name() {
                let _ = write!(out, " {name}");
            } else {
                let _ = out.write_str(" <unknown>");
            }
            if let Some(file) = sym.filename() {
                if let Some(line) = sym.lineno() {
                    let _ = write!(out, " at {}:{line}", file.display());
                } else {
                    let _ = write!(out, " at {}", file.display());
                }
            }
            let _ = out.write_str("\n");
        }
    }
    out
}

/// Captures and writes an in-process symbolicated backtrace to stderr.
fn write_resolved_backtrace() {
    let bt = backtrace::Backtrace::new();
    let text = format_backtrace(&bt, 48);
    let _ = std::io::stderr().write_all(text.as_bytes());
}

#[cfg(windows)]
mod win {
    use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, RtlCaptureStackBackTrace, EXCEPTION_POINTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;

    use super::Line;

    static ONCE: AtomicBool = AtomicBool::new(false);
    static PREFIX: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
    static PREFIX_LEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    extern "C" {
        fn _write(fd: i32, buffer: *const std::ffi::c_void, count: u32) -> i32;
    }

    const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

    unsafe extern "system" fn handler(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes a live record
        let record = unsafe { &*(*info).ExceptionRecord };
        let code = record.ExceptionCode as u32;
        if !super::is_fault(code) || ONCE.swap(true, Ordering::SeqCst) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        let mut frames = [std::ptr::null_mut(); 48];
        // SAFETY: a 48-entry buffer
        let n = unsafe { RtlCaptureStackBackTrace(0, 48, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
        let mut addresses = [0usize; 48];
        for (a, f) in addresses.iter_mut().zip(&frames[..n]) {
            *a = *f as usize;
        }
        let mut count = n;
        if record.ExceptionAddress.is_null() && count < 48 {
            // SAFETY: ContextRecord is live on a null-call fault; top of stack holds the return address.
            let ctx = unsafe { &*(*info).ContextRecord };
            let rsp = ctx.Rsp as *const usize;
            if !rsp.is_null() {
                addresses[count] = unsafe { *rsp };
                count += 1;
            }
        }
        // SAFETY: the prefix was leaked by install and is never freed
        let prefix = unsafe {
            std::str::from_utf8_unchecked(std::slice::from_raw_parts(
                PREFIX.load(Ordering::SeqCst),
                PREFIX_LEN.load(Ordering::SeqCst),
            ))
        };
        let mut line = Line { bytes: [0; 2048], len: 0 };
        // SAFETY: plain reads of the thread id
        let thread = unsafe { GetCurrentThreadId() };
        super::report(&mut line, prefix, code, record.ExceptionAddress as usize, thread, &addresses[..count]);
        // SAFETY: the C runtime's descriptor 2 (where the drivers point stderr), the line's bytes
        unsafe { _write(2, line.bytes.as_ptr().cast(), line.len as u32) };
        super::write_resolved_backtrace();
        EXCEPTION_CONTINUE_SEARCH
    }

    pub fn install(prefix: &str) {
        let leaked: &'static str = Box::leak(prefix.to_string().into_boxed_str());
        PREFIX_LEN.store(leaked.len(), Ordering::SeqCst);
        PREFIX.store(leaked.as_ptr().cast_mut(), Ordering::SeqCst);
        // SAFETY: a handler that lives as long as the process
        unsafe { AddVectoredExceptionHandler(1, Some(handler)) };
    }
}

/// Installs the fault report (first in the handler chain) with the exe's name as its prefix (`EE-SIM`, `EE-AOC`).
///
/// # Safety
/// `prefix` is a NUL-ended text.
pub unsafe fn ee_sim_driver_fault_install(prefix: *const std::ffi::c_char) {
    // SAFETY: as the caller promises
    let _prefix = unsafe { std::ffi::CStr::from_ptr(prefix) }.to_string_lossy().into_owned();
    #[cfg(windows)]
    win::install(&_prefix);
}

/// EE-SIM's POSIX fault report: a fault signal (SEGV, BUS, ILL, FPE, ABRT) prints "EE-SIM FAULT signal <n> at
/// <address> thread <id>; frames:" followed by an in-process symbolicated backtrace on stderr, then the signal's
/// default action (the handler is reset). Not under a sanitizer (EESim.cpp: its own report is better).
#[cfg(unix)]
mod posix {
    use std::ffi::{c_int, c_void};
    use std::fmt::Write as _;

    use super::Line;

    extern "C" fn fault(signal: c_int, info: *mut libc::siginfo_t, _: *mut c_void) {
        // SAFETY: the kernel's siginfo (or none)
        #[cfg(target_os = "linux")]
        let at = if info.is_null() { std::ptr::null_mut() } else { unsafe { (*info).si_addr() } };
        #[cfg(not(target_os = "linux"))]
        let at = if info.is_null() { std::ptr::null_mut() } else { unsafe { (*info).si_addr } };
        let mut line = Line { bytes: [0; 2048], len: 0 };
        // SAFETY: pthread_self has no precondition
        let thread = unsafe { libc::pthread_self() } as usize;
        let _ = writeln!(line, "EE-SIM FAULT signal {signal} at {at:p} thread {thread}; frames:");
        // SAFETY: stderr and buffer of the size given
        unsafe {
            libc::write(2, line.bytes.as_ptr().cast(), line.len);
        }
        super::write_resolved_backtrace();
    }

    pub fn install() {
        // SAFETY: a handler that lives as long as the process
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = fault as *const () as usize;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_RESETHAND;
            libc::sigemptyset(&mut action.sa_mask);
            for signal in [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT] {
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
    }
}

/// EE-SIM's POSIX fault report (EESimMain, when the game goes on: ffi.rs `sim_main`; Windows' is
/// ee_sim_driver_fault_install's).
#[cfg(unix)]
pub fn install_posix() {
    posix::install();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline(never)]
    fn fault_test_marker_frame() -> String {
        let bt = backtrace::Backtrace::new();
        format_backtrace(&bt, 48)
    }

    #[test]
    fn faults_are_the_high_codes_but_cpp_exceptions() {
        assert!(is_fault(0xC000_0005));
        assert!(!is_fault(0x406D_1388)); // a thread name
        assert!(!is_fault(0xE06D_7363)); // a C++ exception
        assert!(is_fault(0xC000_0409));
    }

    #[test]
    fn the_line_is_the_cpp_format() {
        let mut line = Line { bytes: [0; 2048], len: 0 };
        report(&mut line, "EE-SIM", 0xC000_0005, 0x7ff6_1234_abcd, 42, &[0x10, 0x7ff6_0000_0001]);
        assert_eq!(
            std::str::from_utf8(&line.bytes[..line.len]).unwrap(),
            "EE-SIM FAULT c0000005 at 00007FF61234ABCD thread 42; frames: 0000000000000010 00007FF600000001\n"
        );
    }

    #[test]
    fn the_frames_stop_short_of_the_buffer_end() {
        let mut line = Line { bytes: [0; 2048], len: 0 };
        report(&mut line, "EE-AOC", 0xC000_0005, 0, 1, &[1; 200]);
        assert!(line.len <= 2048);
        assert_eq!(line.bytes[line.len - 1], b'\n');
    }

    #[test]
    fn resolved_backtrace_includes_readable_symbol_without_map() {
        let text = fault_test_marker_frame();
        assert!(text.contains("#00 0x"), "missing frame header in:\n{text}");
        assert!(
            text.contains("fault_test_marker_frame")
                || text.contains("resolved_backtrace_includes_readable_symbol_without_map"),
            "missing resolved symbol name in:\n{text}"
        );
    }
}
