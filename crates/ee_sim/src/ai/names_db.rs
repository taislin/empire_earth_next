//! Class and technology names follow the world's loaded database. Startup publishes
//! both indexes after the class and technology tables have compiled.

use std::sync::RwLock;

use super::names::Names;
use crate::world::ClassView;

/// The two tables: 0 dbobjects (the classes), 1 dbtechtree (the techs).
const TABLES: [(&[u8], &[u8]); 2] = [(b"dbobjects", b"dbobjects_"), (b"dbtechtree", b"dbtechtree_")];

#[derive(Debug)]
pub(super) struct Tables(RwLock<[Names; 2]>);

impl Default for Tables {
    fn default() -> Self {
        Self(RwLock::new(TABLES.map(|(_, prefix)| Names::new([], prefix))))
    }
}

fn table_index(name: &[u8]) -> Option<usize> {
    TABLES.iter().position(|(t, _)| *t == name)
}

fn lookup<R>(session: &super::Session, table: usize, f: impl FnOnce(&Names) -> R) -> R {
    let tables = session.names.0.read().unwrap_or_else(|e| e.into_inner());
    f(&tables[table])
}

/// Resolve IDs before taking the table lock. Database loading may invoke other callbacks.
pub fn capture(session: &super::Session, content: &mut ee_data::content::Content, name: &[u8]) {
    let Some(k) = table_index(name) else { return };
    let Ok(table_name) = std::str::from_utf8(name) else { return };
    let ids = content.ids(table_name).ok();
    let rows = ids.iter().flat_map(|table| table.ids.iter()).map(|(&key, id)| (i64::from(key as i32), id.to_vec()));
    let index = Names::new(rows, TABLES[k].1);
    session.names.0.write().unwrap_or_else(|e| e.into_inner())[k] = index;
}

/// `EECPNextClassName`: a class's data id ("dbobjects_<n>" without one).
pub fn class_name(session: &super::Session, class: i64) -> Vec<u8> {
    lookup(session, 0, |table| table.name_of(class).into_owned())
}

/// `EECPNextTechName`: a tech's data id ("dbtechtree_<n>" without one).
pub fn tech_name(session: &super::Session, tech: i64) -> Vec<u8> {
    lookup(session, 1, |table| table.name_of(tech).into_owned())
}

pub(super) fn class_at(world: &crate::World, unit_type: i32) -> Option<ClassView<'_>> {
    world.unit_classes().at(usize::try_from(unit_type).ok()?).map(ClassView::from_class)
}

/// Resolve the data ID first, before the caller checks the active class table.
pub(super) fn class_key(session: &super::Session, name: &[u8]) -> i64 {
    lookup(session, 0, |table| table.key_of(name))
}

/// `EECPNextTechByName`: the tech of a data id, -1 for none.
pub fn tech_by_name(session: &super::Session, name: &[u8]) -> i64 {
    lookup(session, 1, |table| table.key_of(name))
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

    #[test]
    fn names_survive_map_reset_but_are_local_to_a_world() {
        let mut a = crate::World::new();
        let b = crate::World::new();
        a.ai_session.names.0.write().unwrap()[0] = Names::new([(1, b"worker".to_vec())], TABLES[0].1);
        a.clear();
        assert_eq!(class_name(&a.ai_session, 1), b"worker");
        assert_eq!(class_name(&b.ai_session, 1), b"dbobjects_1");
        assert_eq!(tech_name(&a.ai_session, 1), b"dbtechtree_1");
        assert_eq!(class_key(&a.ai_session, b"worker"), 1);
        assert_eq!(class_key(&b.ai_session, b"worker"), -1);
    }

    #[test]
    fn reads_only_filled_slots_in_the_requested_world() {
        let mut w = crate::World::new();
        let mut class = crate::world::unit_class::UnitClass::new();
        class.fields.mTechnology = -3;
        w.unit_classes_mut().insert(crate::ids::ClassId::new(2), class);
        assert_eq!(class_at(&w, 2).unwrap().technology(), -3);
        for i in [-1, 1, 3] {
            assert!(class_at(&w, i).is_none());
        }
        assert!(class_at(&crate::World::new(), 2).is_none());
    }
}
