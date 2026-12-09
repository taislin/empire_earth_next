//! The committed `docs/lobby/openapi.yaml` must equal the document derived from the types, compared as values
//! (key order, YAML style and number spelling do not matter). On a difference the test lists every differing
//! place; `cargo run -q -p ee_lobby_api --example openapi` prints the derived document.

use std::path::PathBuf;

use serde_json::Value;

fn committed_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/lobby/openapi.yaml")
}

/// Numbers compared by value: an integral float (`0.0`) equals the integer (`0`).
fn normalize(value: Value) -> Value {
    match value {
        Value::Number(number) => match number.as_f64() {
            Some(float) if number.is_f64() && float.fract() == 0.0 && float.abs() < 9.0e15 => Value::from(float as i64),
            _ => Value::Number(number),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(normalize).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(key, value)| (key, normalize(value))).collect()),
        other => other,
    }
}

/// A JSON pointer segment (RFC 6901).
fn segment(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn brief(value: &Value) -> String {
    let text = value.to_string();
    if text.chars().count() > 160 {
        format!("{}...", text.chars().take(160).collect::<String>())
    } else {
        text
    }
}

/// Every place where `committed` and `derived` differ, as `pointer: committed != derived` lines.
fn differences(pointer: &str, committed: &Value, derived: &Value, out: &mut Vec<String>) {
    match (committed, derived) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in a {
                let at = format!("{pointer}/{}", segment(key));
                match b.get(key) {
                    Some(other) => differences(&at, value, other, out),
                    None => out.push(format!("{at}: only in the committed spec: {}", brief(value))),
                }
            }
            for (key, value) in b {
                if !a.contains_key(key) {
                    out.push(format!("{pointer}/{}: only in the derived spec: {}", segment(key), brief(value)));
                }
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (index, (x, y)) in a.iter().zip(b).enumerate() {
                differences(&format!("{pointer}/{index}"), x, y, out);
            }
        }
        _ if committed != derived => {
            out.push(format!("{pointer}:\n    committed: {}\n    derived:   {}", brief(committed), brief(derived)))
        }
        _ => {}
    }
}

#[test]
fn committed_spec_equals_the_derived_one() {
    let path = committed_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let committed: Value = serde_saphyr::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let derived = ee_lobby_api::openapi::document_json();
    let (committed, derived) = (normalize(committed), normalize(derived));
    let mut out = Vec::new();
    differences("", &committed, &derived, &mut out);
    assert!(
        out.is_empty(),
        "docs/lobby/openapi.yaml differs from the document derived from ee_lobby_api's types in {} places \
         (`cargo run -q -p ee_lobby_api --example openapi` prints the derived one):\n{}",
        out.len(),
        out.join("\n")
    );
}

#[test]
fn the_diff_finds_differences() {
    let a = serde_json::json!({"x": {"y": [1, 2]}, "a/b": 1, "gone": true});
    let b = serde_json::json!({"x": {"y": [1, 3]}, "a/b": 1.0, "new": false});
    let mut out = Vec::new();
    differences("", &normalize(a), &normalize(b), &mut out);
    out.sort();
    assert_eq!(out.len(), 3, "{out:#?}");
    assert!(out[0].starts_with("/gone: only in the committed spec"), "{out:#?}");
    assert!(out[1].starts_with("/new: only in the derived spec"), "{out:#?}");
    assert!(
        out[2].starts_with(
            "/x/y/1:
    committed: 2
    derived:   3"
        ),
        "{out:#?}"
    );
}

#[test]
fn the_document_is_openapi_3_2_with_every_operation() {
    let derived = ee_lobby_api::openapi::document_json();
    assert_eq!(derived["openapi"], "3.2.0");
    let operations: usize = derived["paths"]
        .as_object()
        .unwrap()
        .values()
        .map(|item| item.as_object().unwrap().keys().filter(|key| key.as_str() != "parameters").count())
        .sum();
    assert_eq!(operations, 37);
    // every operation is either public or behind the bearer scheme (the default)
    for item in derived["paths"].as_object().unwrap().values() {
        for (_, operation) in item.as_object().unwrap() {
            let id = operation["operationId"].as_str().unwrap();
            let public = ee_lobby_api::openapi::PUBLIC_OPERATIONS.contains(&id);
            assert_eq!(operation.get("security") == Some(&serde_json::json!([])), public, "{id}");
        }
    }
}
