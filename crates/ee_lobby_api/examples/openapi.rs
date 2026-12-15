//! Prints the OpenAPI document derived from the types, as YAML (or JSON with `--json`): the text to bring
//! `docs/lobby/openapi.yaml` up to date with when `tests/openapi_spec.rs` reports a difference.
//!
//!     cargo run -q -p ee_lobby_api --example openapi [-- --json]

fn main() {
    let document = ee_lobby_api::openapi::document_json();
    if std::env::args().any(|arg| arg == "--json") {
        println!("{}", serde_json::to_string_pretty(&document).expect("JSON"));
    } else {
        print!("{}", serde_saphyr::to_string(&document).expect("YAML"));
    }
}
