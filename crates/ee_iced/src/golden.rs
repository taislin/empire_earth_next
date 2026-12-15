//! The pixel tests' goldens (docs/progress/iced-migration-plan.md, "Testing", level 3): a snapshot's hash in
//! `<crate>/snapshots/<name>-tiny-skia.sha256`.
//!
//! iced's `matches_hash` writes a golden that is missing and passes, so a golden deleted (or never committed) would
//! pass unseen. A missing golden fails here unless [`NEW_GOLDENS`] is set to `1`: a new golden, or a deliberate
//! re-baseline, is then written by that run (look at the picture, say why in the commit).

use std::path::Path;

/// The environment variable that lets a test run write missing goldens (`EE_ICED_NEW_GOLDENS=1`).
pub const NEW_GOLDENS: &str = "EE_ICED_NEW_GOLDENS";

/// Whether golden `file` may be compared (or written): it exists, or [`NEW_GOLDENS`] allows writing it.
pub fn require(file: &Path) -> Result<(), String> {
    if file.exists() || std::env::var_os(NEW_GOLDENS).is_some_and(|v| v == "1") {
        return Ok(());
    }
    Err(format!(
        "the golden {} is missing: run with {NEW_GOLDENS}=1 to write it (a new golden or a deliberate re-baseline: look \
         at the picture and say why in the commit)",
        file.display()
    ))
}

/// The snapshot `name` of `ui` against its golden in this crate's `snapshots/`; returns the golden hash.
#[cfg(test)]
pub(crate) fn check<M>(
    ui: &mut iced_test::simulator::Simulator<'_, M, iced_core::Theme, iced_tiny_skia::Renderer>,
    name: &str,
) -> String {
    crate::load_test_fonts();
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let golden = format!("{path}-tiny-skia.sha256");
    require(Path::new(&golden)).unwrap_or_else(|problem| panic!("{name}: {problem}"));
    let snapshot = ui.snapshot(&iced_core::Theme::Dark).expect("a snapshot");
    assert!(snapshot.matches_hash(&path).expect("the golden"), "{name}: the pixels changed ({golden})");
    std::fs::read_to_string(golden).expect("the golden")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_golden_fails_unless_new_ones_may_be_written() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(require(&here).is_ok(), "an existing golden");
        let missing = Path::new(env!("CARGO_MANIFEST_DIR")).join("snapshots/no-such-golden-tiny-skia.sha256");
        if std::env::var_os(NEW_GOLDENS).is_none() {
            let problem = require(&missing).expect_err("a missing golden fails");
            assert!(problem.contains(NEW_GOLDENS) && problem.contains("no-such-golden"), "{problem}");
        }
    }
}
