//! Safe Rust entry points for the game's shared rules, `.civ` reader, and animal lookup
//! (formerly the C-ABI layer in `include/rust/ee_rust.h`).

use crate::node::Kind;
use crate::rules::Rules;
use crate::text;
use std::ffi::c_void;
use std::sync::{OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// A keyed .civ text's upgrades: each key with its line.
pub type CivKeys = Vec<(Vec<u8>, i32)>;

/// A keyed .civ text read: its name and its upgrades' keys with their lines; the error's
/// text on a parse error, a document that is not a mapping or a bad name.
pub fn civ_read(text: &[u8], w: &[u8]) -> Result<(Vec<u8>, CivKeys), Vec<u8>> {
    let doc = match text::parse_yaml(text) {
        Ok(d) if d.kind == Kind::Map => d,
        Ok(_) => {
            let mut e = w.to_vec();
            e.extend_from_slice(b": not a civilization");
            return Err(e);
        }
        Err(f) => return Err(f.text),
    };
    let name = text::node_text(doc.find(b"name"), w, "name").map_err(|f| f.text)?;
    let mut keys = Vec::new();
    if let Some(list) = doc.find(b"upgrades").filter(|l| l.kind == Kind::List) {
        for item in &list.items {
            let key: &[u8] = if item.kind == Kind::Scalar { &item.text } else { &[] };
            keys.push((key.to_vec(), item.line as i32));
        }
    }
    Ok((name, keys))
}

/// `EEAnimal::Find`: the last animal type of a unit type, or null.
pub fn ee_data_animal_find(unit_type: i32) -> *mut c_void {
    crate::db_tables::find_animal(unit_type)
}

// ------------------------------------------------------------------------------------------------ rules

static GAME_RULES: OnceLock<RwLock<Rules>> = OnceLock::new();

fn game_rules_lock() -> &'static RwLock<Rules> {
    GAME_RULES.get_or_init(|| RwLock::new(Rules::default()))
}

/// The game's rules as their last load left them (shared read lock).
pub fn game_rules() -> RwLockReadGuard<'static, Rules> {
    game_rules_lock().read().unwrap_or_else(|e| e.into_inner())
}

/// Mutable access to the game's rules (used during database load).
pub fn game_rules_mut() -> RwLockWriteGuard<'static, Rules> {
    game_rules_lock().write().unwrap_or_else(|e| e.into_inner())
}

/// The number of unit category names (`rules_gen::UNIT_CATEGORY_NAMES`), for a consistency check in tests.
pub fn ee_data_rule_category_count() -> usize {
    crate::generated::rules_gen::UNIT_CATEGORY_NAMES.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::Content;
    use crate::dump::dump_table;
    use crate::spec::find_table;
    use std::collections::HashMap;

    const WORLD: &str =
        "#eedata dbworld\n#format 3\nrow,id,mFloatValue,mFloatValue2,mLongValue,mLongValue2\n0,alpha,1.5,0,7,2\n";

    #[test]
    fn compile_and_dump_round_trip() {
        let map: HashMap<String, Vec<u8>> = [("dbworld".to_string(), WORLD.as_bytes().to_vec())].into_iter().collect();
        let mut c = Content::new(Box::new(move |name: &str| map.get(name).cloned()));
        let t = find_table(b"dbworld").unwrap();
        let bytes = c.compile(t).unwrap();
        assert!(!bytes.is_empty());
        let mut dumped = Vec::new();
        dump_table("dbworld", &bytes, &mut dumped).unwrap();
        assert!(std::str::from_utf8(&dumped).unwrap().starts_with("\"dbworld\":["));
    }

    #[test]
    fn civ_read_parses_name_and_upgrades() {
        let (name, keys) = civ_read(b"name: Custom\nupgrades:\n  - a\n  - b\n", b"test.civ").unwrap();
        assert_eq!(name, b"Custom");
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].0, b"a");
        assert_eq!(keys[1].0, b"b");
    }
}
