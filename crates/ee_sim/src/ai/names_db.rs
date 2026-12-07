//! The computer players' names of classes and techs (dbobjects / dbtechtree "id": "citizen", "b_barracks",
//! "inf01_clubman"), were EECPNext.cpp's: the db text loader hands each load's row ids here (`ee_ai_names_capture`,
//! EEDataTextFile.cpp: were EEDbRowIds' map), the tables are made from them at the first question and kept for the
//! process (as the C++'s statics were), and a key without an id is named "<table>_<key>".

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use super::names::Names;
use crate::world::view::ClassView;

/// The two tables: 0 dbobjects (the classes), 1 dbtechtree (the techs).
const TABLES: [(&[u8], &[u8]); 2] = [(b"dbobjects", b"dbobjects_"), (b"dbtechtree", b"dbtechtree_")];

/// The last load's row ids of each table (key -> id; a repeated key keeps its last id, as the C++ map did).
static IDS: Mutex<[BTreeMap<i64, Vec<u8>>; 2]> = Mutex::new([BTreeMap::new(), BTreeMap::new()]);
static NAMES: OnceLock<[Names; 2]> = OnceLock::new();

fn table_index(name: &[u8]) -> Option<usize> {
    TABLES.iter().position(|(t, _)| *t == name)
}

fn names(table: usize) -> &'static Names {
    &NAMES.get_or_init(|| {
        let ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
        [0, 1].map(|k| Names::new(ids[k].iter().map(|(&key, id)| (key, id.clone())), TABLES[k].1))
    })[table]
}

/// The row ids of a table just loaded from its text (dbobjects, dbtechtree; other tables: nothing): kept for the
/// names tables (emptied first; a table that does not parse leaves what was read before the failure).
pub fn capture(content: &mut ee_data::content::Content, name: &[u8]) {
    let Some(k) = table_index(name) else { return };
    let Ok(table_name) = std::str::from_utf8(name) else { return };
    let mut ids = IDS.lock().unwrap_or_else(|e| e.into_inner());
    ids[k].clear();
    if let Ok(table_ids) = content.ids(table_name) {
        for (&key, id) in &table_ids.ids {
            ids[k].insert(i64::from(key as i32), id.to_vec());
        }
    }
}

/// `EECPNextClassName`: a class's data id ("dbobjects_<n>" without one).
pub fn class_name(class: i64) -> Vec<u8> {
    names(0).name_of(class).into_owned()
}

/// `EECPNextTechName`: a tech's data id ("dbtechtree_<n>" without one).
pub fn tech_name(tech: i64) -> Vec<u8> {
    names(1).name_of(tech).into_owned()
}

/// `EECPNextClassByName`: the class of a data id, -1 for none or a class the game does not have.
pub fn class_by_name(name: &[u8]) -> i64 {
    let class = names(0).key_of(name);
    if class < 0 {
        return -1;
    }
    crate::ai::ai_world_read(|t| {
        if (class as u64) < ClassView::count(t) as u64 && ClassView::by_index(t, class as usize).is_some() {
            class
        } else {
            -1
        }
    })
}

/// `EECPNextTechByName`: the tech of a data id, -1 for none.
pub fn tech_by_name(name: &[u8]) -> i64 {
    names(1).key_of(name)
}

/// A name into `buf` (truncated past its length) -> its length: `op` 0 a class's, else a tech's (the game
/// log's orders, EEPhysics.cpp `ee_units_order_log_host`).
pub fn name_copy(op: u8, key: i64, buf: &mut [u8]) -> usize {
    let name = if op != 0 { tech_name(key) } else { class_name(key) };
    let n = name.len().min(buf.len());
    buf[..n].copy_from_slice(&name[..n]);
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_by_name() {
        assert_eq!(table_index(b"dbobjects"), Some(0));
        assert_eq!(table_index(b"dbtechtree"), Some(1));
        assert_eq!(table_index(b"dbworld"), None);
    }
}
