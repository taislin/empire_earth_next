use super::*;

#[test]
fn media_are_filed_by_kind_in_table_order() {
    let filed =
        file_by_kind(&[(10, Some(3)), (0, None), (11, Some(0x48)), (12, Some(3)), (13, Some(0)), (14, Some(u32::MAX))]);
    assert_eq!(filed.len(), EE_GFX_GEFFECT_KINDS);
    assert_eq!(filed[3], vec![10, 12]);
    assert_eq!(filed[0], vec![13]);
    assert_eq!(filed.iter().map(Vec::len).sum::<usize>(), 3);
}

static CALLS: Mutex<Vec<(bool, usize)>> = Mutex::new(Vec::new());

const HOST: EeGfxGeffectHost = EeGfxGeffectHost {
    media_count: |object| Some(u32::from(object == 22)),
    media_load: |object| CALLS.lock().unwrap().push((true, object)),
    media_unload: |object| CALLS.lock().unwrap().push((false, object)),
};

fn effect(kind: i32, id: u32, object: usize, linked: [u32; 3]) -> EffectRow {
    EffectRow { fields: EeDataGraphicEffectFields { mKind: kind, mID: id, ..Default::default() }, object, linked }
}

fn loads(handle: usize) -> i32 {
    EFFECTS.read().unwrap().records[&handle].loads.load(Ordering::Relaxed)
}

#[test]
fn record_keeps_legacy_reference_media_and_field_offsets() {
    use std::mem::{offset_of, size_of};
    assert_eq!(offset_of!(GraphicEffectRecord, ref_kind), 0);
    assert_eq!(offset_of!(GraphicEffectRecord, references), size_of::<usize>());
    assert_eq!(offset_of!(GraphicEffectRecord, media_kind), 2 * size_of::<usize>());
    assert_eq!(offset_of!(GraphicEffectRecord, fields), 3 * size_of::<usize>());
    assert_eq!(offset_of!(GraphicEffectRecord, linked), offset_of!(GraphicEffectRecord, object) + size_of::<usize>());
}

// One test owns the process-wide tables while other tests run in parallel.
#[test]
fn the_tables_and_the_loads() {
    ee_gfx_geffect_sort_media(&[(51, Some(5)), (0, None), (61, Some(6)), (52, Some(5))]);
    assert_eq!(ee_gfx_geffect_kind_count(5), 2);
    assert_eq!(ee_gfx_geffect_kind_at(5, 1) as usize, 52);
    assert_eq!(ee_gfx_geffect_kind_at(5, 2), std::ptr::null_mut());
    assert_eq!(ee_gfx_geffect_kind_at(5, -1), std::ptr::null_mut());
    assert_eq!(ee_gfx_geffect_kind_count(-3), 0);
    assert_eq!(ee_gfx_geffect_kind_count(0x48), 0);
    let none = [u32::MAX; 3];
    let rows =
        vec![Some(effect(1, 20, 21, [3, 1, 200])), None, Some(effect(1, 21, 22, none)), Some(effect(5, 30, 0, none))];
    replace_effects(rows, 11, 3, |_| panic!("empty table"));
    assert_eq!(ee_gfx_geffect_count(), 4);
    let first = ee_gfx_geffect_get(0) as usize;
    let second = ee_gfx_geffect_get(2) as usize;
    let follow = ee_gfx_geffect_get(3) as usize;
    assert_ne!(first, 0);
    assert_eq!(ee_gfx_geffect_get(1), std::ptr::null_mut());
    assert_eq!(ee_gfx_geffect_get(4), std::ptr::null_mut());
    assert_eq!(ee_gfx_geffect_index_of(second as *const c_void), 2);
    assert_eq!(ee_gfx_geffect_index_of(std::ptr::dangling()), 4);
    assert_eq!(EFFECTS.read().unwrap().records[&first].linked, [follow, 0, 0]);
    {
        use ee_sim::world::effects::Effects;
        let effects = &crate::gfx::sim_effects::RENDER_EFFECTS;
        assert_eq!(effects.graphic_effect_fields_by_handle(second as u64).map(|f| f.mKind), Some(1));
        assert_eq!(effects.graphic_effect_fields_by_handle(1), None);
        assert_eq!(effects.graphic_effect_fields_by_handle(0), None);
    }

    ee_gfx_geffect_load(first, true, &HOST);
    ee_gfx_geffect_load(second, true, &HOST);
    ee_gfx_geffect_unload(first, &HOST);
    assert_eq!(
        *CALLS.lock().unwrap(),
        vec![(true, 21), (true, 51), (true, 52), (true, 22), (false, 21), (false, 51), (false, 52)]
    );
    assert_eq!((loads(first), loads(follow), loads(second)), (0, 0, 1));
    assert_eq!(ee_gfx_geffect_ids(), vec![20]);

    // A running effect can still release its graphic after its table has gone.
    let mut retained = Vec::new();
    replace_effects(vec![None, None], 11, 3, |handle| {
        assert_eq!(ee_gfx_geffect_count(), 2);
        retained.push(handle);
    });
    assert_eq!(retained, vec![first, second, follow]);
    assert_eq!(geffect_fields_by_handle(second as u64), None);
    assert_eq!(geffect_fields(1), None);
    ee_gfx_geffect_unload(second, &HOST);
    assert_eq!(loads(second), 0);
    for handle in retained {
        release_effect(handle);
    }
    CALLS.lock().unwrap().clear();
    ee_gfx_geffect_load(first, true, &HOST);
    assert!(CALLS.lock().unwrap().is_empty());
    clear_effects(|_| panic!("missing effect slots hold no references"));
    assert_eq!(ee_gfx_geffect_count(), 0);
}
