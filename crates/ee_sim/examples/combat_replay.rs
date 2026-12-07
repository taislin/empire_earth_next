//! TEST ONLY: replays the combat records of simulation captures (`tools/sim_capture.py replay`) through this crate
//! and compares every output, byte for byte, with the one the capture recorded. Exit 1 on any difference.

use ee_sim::combat::capture::{replay_all, Counts, TAGS};

/// The unit store's bridges of the combat reads (ee_game's in the game): a replay has no store.
fn ee_combat_store_unit_of(_object: u64) -> Option<ee_sim::combat::store::EeCombatStoredUnit> {
    None
}

fn ee_combat_store_player_of(_object: u64) -> Option<ee_sim::combat::store::EeCombatStoredPlayer> {
    None
}

fn ee_combat_store_stats_of(_object: u64) -> Option<ee_sim::combat::store::EeCombatStoredStats> {
    None
}

static STORE: ee_sim::combat::store::StoreHost = ee_sim::combat::store::StoreHost {
    unit_of: ee_combat_store_unit_of,
    player_of: ee_combat_store_player_of,
    stats_of: ee_combat_store_stats_of,
};

fn main() {
    ee_sim::combat::store::register(&STORE);
    let mut bad = 0u64;
    for path in std::env::args().skip(1) {
        let data = match std::fs::read(&path) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("{path}: {e}");
                bad += 1;
                continue;
            }
        };
        let mut counts = Counts::new();
        if let Err(e) = replay_all(&data, &mut counts, &mut |line| eprintln!("{path}: {line}")) {
            eprintln!("{path}: {e}");
            bad += 1;
        }
        for (tag, [records, equal, errors]) in &counts {
            let name = TAGS.iter().find(|(t, _)| t.as_slice() == tag.as_bytes()).map_or("?", |(_, n)| *n);
            println!("{path}: {tag} ({name}): {equal} of {records} equal, {errors} malformed");
            bad += records - equal;
        }
    }
    if bad != 0 {
        println!("combat replay: FAIL ({bad})");
        std::process::exit(1);
    }
    println!("combat replay: PASS");
}
