//! Pure-Cargo entry point for `ee-aoc` (`cargo build --release --bin ee-aoc`).
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    std::process::exit(ee_game::run_aoc(&args));
}
