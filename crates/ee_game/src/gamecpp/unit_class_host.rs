//! Startup database loading for unit classes.

#[cfg(test)]
use ee_sim::world::UnitClass;

/// Validate the length prefix before reserving the DB table. A malformed
/// record count must not cause a huge allocation or publish partial rows.
fn object_records(bytes: &[u8]) -> Option<std::slice::ChunksExact<'_, u8>> {
    let (count, records) = bytes.split_first_chunk::<4>()?;
    let size = ee_data::tables::ee_data_object_record_size();
    let len = (u32::from_le_bytes(*count) as usize).checked_mul(size)?;
    Some(records.get(..len)?.chunks_exact(size))
}

pub(super) fn load_objects() -> Result<(), u32> {
    let Ok(bytes) = super::db_text::compile_table(br"db\dbobjects.dat") else {
        return Err(5710);
    };
    let Some(records) = object_records(&bytes) else {
        return Err(5713);
    };
    ee_data::tables::ee_data_objects_clear();
    ee_data::tables::ee_data_objects_begin(records.len());
    for (i, record) in records.enumerate() {
        ee_data::tables::ee_data_objects_load(i, record);
    }
    Ok(())
}

#[cfg(test)]
use ee_sim::units::improvement::change_level_with_classes;
#[cfg(test)]
mod upgrade_level_tests {
    use super::*;

    #[test]
    fn object_records_check_count_and_incomplete_rows_before_allocation() {
        assert!(object_records(&[0; 3]).is_none());
        assert!(object_records(&u32::MAX.to_le_bytes()).is_none());
        assert_eq!(object_records(&0u32.to_le_bytes()).unwrap().len(), 0);
        let size = ee_data::tables::ee_data_object_record_size();
        let mut bytes = 2u32.to_le_bytes().to_vec();
        bytes.resize(4 + 2 * size, 42);
        assert_eq!(object_records(&bytes).unwrap().collect::<Vec<_>>(), [&bytes[4..4 + size], &bytes[4 + size..]]);
        bytes.pop();
        assert!(object_records(&bytes).is_none());
    }

    #[test]
    fn media_reads_only_registered_upgrades_and_delete_is_idempotent() {
        use ee_sim::units::upgrade_media::{game::destroy_upgrade, MediaSlot};
        let mut upgrade = ee_sim::world::UnitClassUpgrade::new(None);
        upgrade.links.set_media_slot(MediaSlot::SelectionFirst, 123);
        let handle = crate::sim_world::with_world_mut(|w| w.register_upgrade(upgrade));
        let read = || crate::sim_world::with_world_mut(|w| w.upgrade_sound(handle, true, 0));
        assert_eq!(read(), 123);
        destroy_upgrade(handle);
        assert!(!crate::sim_world::with_world(|w| w.is_live_upgrade(handle)));
        assert_eq!(read(), 0);
        destroy_upgrade(handle);
        assert_eq!(crate::sim_world::with_world_mut(|w| w.upgrade_sound(0, true, 0)), 0);
    }

    /// A level change on an upgrade borrowed from the World (UPGRADE_REAPPLY, COPY_LEVELS, CHANGE_LEVEL): its class
    /// and projectile class are read before the borrow, so the change takes the World no second time (it panicked
    /// as a nested World access).
    #[test]
    fn a_level_change_runs_inside_the_upgrade_borrow() {
        use ee_data::tables::{ee_data_list_get, ee_data_list_load, ee_data_list_record_size, EeDataList};
        use ee_sim::ids::ClassId;
        let list = EeDataList::Upgrades;
        ee_data_list_load(list, 0, &vec![0; ee_data_list_record_size(list)]);
        let table = ee_data_list_get(list, 0);
        assert!(!table.is_null());
        let (cls, proj, upgrade) = crate::sim_world::with_world_mut(|w| {
            let t = w.unit_classes_mut();
            let mut shooter = UnitClass::new();
            shooter.links.mProjectileClass = Some(ClassId::new(1));
            shooter.links.mImprovements = ee_sim::world::unit_class_fields::UpgradeDataHandle::from_ptr(table.cast());
            let id = ClassId::new(0);
            let cls = t.insert(id, shooter);
            let proj = t.insert(ClassId::new(1), UnitClass::new());
            let upgrade = w.register_upgrade(ee_sim::world::UnitClassUpgrade::new(Some(id)));
            (cls, proj, upgrade)
        });
        let seen = crate::sim_world::with_world_mut(|w| {
            let (u, table) = w.upgrade_and_class_table_mut(upgrade).unwrap();
            let before = u.levels[9];
            let (c, p) = u.linked_classes(table);
            change_level_with_classes(u, c, p, 9, 1);
            assert_eq!(u.levels[9], before + 1);
            (c.unwrap().as_handle(), p.unwrap().as_handle())
        });
        assert_eq!(seen, (cls, proj));
        drop(crate::sim_world::with_world_mut(|w| {
            let owner = w.remove_upgrade(upgrade);
            w.unit_classes_mut().clear();
            owner
        }));
        ee_data::tables::ee_data_list_begin(list, 0);
    }
}
