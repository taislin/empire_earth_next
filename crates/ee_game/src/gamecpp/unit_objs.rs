//! Check the remaining game record layout at initialization.

#[cfg(not(test))]
/// Replaces `EEWorldLayout.cpp`'s `ee_world_layout_fill` record-base check.
pub(crate) fn world_record_bases_check() {
    use core::mem::offset_of;
    use ee_sim::world::heads::ee_world_record_bases_check;

    let bases = [ee_base::record_head::RecordBase {
        class: "EEServer",
        record: "EeServerFields",
        offset: offset_of!(ee_sim::world::heads::ServerHead, fields),
    }];
    assert!(ee_world_record_bases_check(&bases), "EE-WORLD-LAYOUT: a record base is not where its Rust head puts it");
}

#[cfg(test)]
mod tests {
    use ee_sim::world::unit::Unit;

    #[test]
    fn unit_object_invariants() {
        let simple = Unit::new(false);
        assert_eq!(simple.reference_count, 1);
        assert!(!simple.is_complex_alloc());
        let complex = Unit::new(true);
        assert!(complex.is_complex_alloc());
        assert_eq!(complex.physical_model.scale, 1.0);
    }
}
