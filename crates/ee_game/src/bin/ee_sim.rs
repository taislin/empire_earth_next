//! Pure-Cargo entry point for `ee-sim` (`cargo build --release --bin ee-sim`).

fn main() {
    let args: Vec<String> = std::env::args().collect();
    std::process::exit(ee_game::run_sim(&args));
}
