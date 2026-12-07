//! Pure-Cargo entry point for `ee-sim` (`cargo build --release --bin ee-sim`).

use std::ffi::{c_char, c_int, CString};

fn main() {
    let c_args: Vec<CString> = std::env::args().map(|s| CString::new(s).unwrap_or_default()).collect();
    let ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
    // SAFETY: `ptrs` holds `ptrs.len()` valid NUL-terminated C strings.
    #[cfg(windows)]
    let code = unsafe { ee_game::sim_driver::ffi::ee_sim_exe_main(ptrs.len() as c_int, ptrs.as_ptr()) };
    #[cfg(not(windows))]
    let code = unsafe { ee_game::gamecpp::posix_main::ee_game_main(ptrs.len() as c_int, ptrs.as_ptr()) };
    std::process::exit(code);
}
