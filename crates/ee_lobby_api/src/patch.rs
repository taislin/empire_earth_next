//! Partial updates: JSON merge patch (RFC 7396, `application/merge-patch+json`) and the nullable patch field.
//!
//! In a patch, a missing field leaves the value alone and `null` clears it. A field that can be cleared is an
//! `Option<Option<T>>` read and written through [`nullable`]: `None` missing, `Some(None)` null, `Some(Some(v))` a
//! value.

use serde_json::{Map, Value};

/// Applies `patch` to `target` (RFC 7396): objects merge key by key, `null` removes a key, anything else replaces.
pub fn merge_patch(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let Value::Object(target) = target else { unreachable!("made an object above") };
    for (key, value) in patch {
        if value.is_null() {
            target.remove(key);
        } else {
            merge_patch(target.entry(key.clone()).or_insert(Value::Null), value);
        }
    }
}

/// serde `with` for a patch field that can be cleared: `#[serde(default, skip_serializing_if = "Option::is_none",
/// with = "crate::patch::nullable")]` on an `Option<Option<T>>`.
pub mod nullable {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// `Some(None)` as null, `Some(Some(v))` as v (`None` is skipped by `skip_serializing_if`).
    pub fn serialize<T: Serialize, S: Serializer>(value: &Option<Option<T>>, serializer: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(inner) => inner.serialize(serializer),
            None => serializer.serialize_none(),
        }
    }

    /// A present field: null as `Some(None)`, a value as `Some(Some(v))` (a missing one is `default`'s `None`).
    pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Option<T>>, D::Error> {
        Option::<T>::deserialize(deserializer).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    #[test]
    fn rfc7396_examples() {
        // RFC 7396 appendix A, a selection
        let cases = [
            (json!({"a": "b"}), json!({"a": "c"}), json!({"a": "c"})),
            (json!({"a": "b"}), json!({"b": "c"}), json!({"a": "b", "b": "c"})),
            (json!({"a": "b"}), json!({"a": null}), json!({})),
            (json!({"a": "b", "b": "c"}), json!({"a": null}), json!({"b": "c"})),
            (json!({"a": ["b"]}), json!({"a": "c"}), json!({"a": "c"})),
            (json!({"a": {"b": "c"}}), json!({"a": {"b": "d", "c": null}}), json!({"a": {"b": "d"}})),
            (json!({"a": [{"b": "c"}]}), json!({"a": [1]}), json!({"a": [1]})),
            (json!(["a", "b"]), json!(["c", "d"]), json!(["c", "d"])),
            (json!({"a": "b"}), json!(["c"]), json!(["c"])),
            (json!({"e": null}), json!({"a": 1}), json!({"e": null, "a": 1})),
            (json!([1, 2]), json!({"a": "b", "c": null}), json!({"a": "b"})),
            (json!({}), json!({"a": {"bb": {"ccc": null}}}), json!({"a": {"bb": {}}})),
        ];
        for (mut target, patch, expected) in cases {
            merge_patch(&mut target, &patch);
            assert_eq!(target, expected, "patch {patch}");
        }
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Patch {
        #[serde(default, skip_serializing_if = "Option::is_none", with = "nullable")]
        value: Option<Option<u8>>,
    }

    #[test]
    fn nullable_fields_tell_missing_from_null() {
        for (text, patch) in [
            ("{}", Patch { value: None }),
            (r#"{"value":null}"#, Patch { value: Some(None) }),
            (r#"{"value":7}"#, Patch { value: Some(Some(7)) }),
        ] {
            assert_eq!(serde_json::from_str::<Patch>(text).unwrap(), patch, "{text}");
            assert_eq!(serde_json::to_string(&patch).unwrap(), text);
        }
    }
}
