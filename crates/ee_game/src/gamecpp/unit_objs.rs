//! Pure-Rust ownership of `EEUnit` and `EEComplexUnit` lifecycle over `ee_sim::world::unit::Units`
//! (`Arena<UnitId, UnitEntry>`, replacing `UMemoryPool<EEComplexUnit>`, `UList<EEComplexUnit*>::sNodePool`,
//! `Empire Earth.cpp`, and `EEWorldLayout.cpp`).

#![allow(non_snake_case)]
#![cfg_attr(test, allow(unused_imports, dead_code))]

use core::ffi::c_void;
use core::mem::offset_of;
use core::ptr::{addr_of_mut, null_mut};

use ee_sim::world::unit::Unit;

/// cbindgen:ignore
#[cfg(not(test))]
mod runtime {
    use super::*;

    use crate::gamecpp::unit_ai_host::rtsucpp_link_delete as ee_rtsucpp_link_delete;
    use crate::gamecpp::unit_complex_host::cu_leaked_push as ee_units_cu_leaked_push;
    use crate::rts::units::ffi::ee_rts_unit_construct;
    use crate::screens::area_effect_ffi::ee_screens_ael_clear;
    use ee_render::ge::modobj::ee_ge_pm_set_model;
    use ee_sim::units::eu_more::game::ee_units_eu_more;
    use ee_sim::units::goals::{ee_units_gq_copy, ee_units_gq_free, ee_units_gq_new};
    use ee_sim::units::unit_calls::game::ee_units_unit_call;
    use ee_sim::units::us_fill::game::ee_units_store_remove_object;
    use ee_sim::world::heads::ee_world_record_bases_check;
    use ee_sim::world::unit_arrays::free as ee_units_cu_arrays_free;

    use ee_sim::units::eu_more::{
        EE_UNITS_EUM_DO_CONSTRUCT, EE_UNITS_EUM_DO_CONSTRUCT_COMPLEX, EE_UNITS_EUM_DO_DESTROY, EE_UNITS_EUM_DO_INIT_AT,
    };
    use ee_sim::units::unit_calls::EE_UNITS_VC_FREE_NODE;

    /// In-place `EEUnit::EEUnit` on a freshly allocated arena [`Unit`].
    fn init_unit(u: &mut Unit) {
        let p = (u as *mut Unit).cast();
        ee_rts_unit_construct(p);
        ee_units_eu_more(EE_UNITS_EUM_DO_CONSTRUCT, p, null_mut(), 0, 0);
    }

    /// In-place `EEUnit::~EEUnit`.
    fn drop_unit(u: &mut Unit) {
        let p = (u as *mut Unit).cast();
        ee_units_eu_more(EE_UNITS_EUM_DO_DESTROY, p, null_mut(), 0, 0);
        u.rts.mObjectKind.mValue = 0;
        if u.rts.mIsValid {
            ee_base::error::verify("Empire Earth.cpp", 62, "this->mIsValid == false");
        }
        ee_units_store_remove_object(p as usize as u64);
        if let Some(node) = u.rts.mTileNode.take() {
            ee_rtsucpp_link_delete(node.raw());
        }
    }

    /// In-place `EEComplexUnit::EEComplexUnit` on a freshly allocated arena [`Unit`].
    fn init_complex(u: &mut Unit) {
        init_unit(u);
        u.waypoints = Some(Box::default());
        ee_units_eu_more(EE_UNITS_EUM_DO_CONSTRUCT_COMPLEX, (u as *mut Unit).cast(), null_mut(), 0, 0);
    }

    enum UoCmd<'a> {
        DropComplex(&'a mut Unit),
        GqFree(*mut ee_sim::units::goals::EeUnitsGoalQueue),
        GqCopy(*mut ee_sim::units::goals::EeUnitsGoalQueue),
    }

    fn exec_uo(cmd: UoCmd<'_>) -> usize {
        // SAFETY: live complex unit or goal queue owned by unit arena
        unsafe {
            match cmd {
                UoCmd::DropComplex(u) => {
                    ee_screens_ael_clear(addr_of_mut!(u.complex.mAffectingAreaEffects).cast());
                    ee_screens_ael_clear(addr_of_mut!(u.complex.mAreaEffects).cast());
                    ee_units_cu_arrays_free(&mut u.complex);
                    u.waypoints = None;
                    ee_ge_pm_set_model(addr_of_mut!(u.physical_model.model).cast(), null_mut());
                    u.physical_model.collision_model = ee_sim::geom::collision::CollisionModelId::NULL;
                    0
                }
                UoCmd::GqFree(q) => {
                    ee_units_gq_free(q);
                    0
                }
                UoCmd::GqCopy(proto) => ee_units_gq_copy(proto) as usize,
            }
        }
    }

    /// In-place `EEComplexUnit::~EEComplexUnit`.
    fn drop_complex(u: &mut Unit) {
        let p = (u as *mut Unit).cast();
        ee_units_unit_call(EE_UNITS_VC_FREE_NODE, p, 0, 0, 0, 0);
        exec_uo(UoCmd::DropComplex(u));
        u.clear_contacts();
        clear_goal_queues(u);
        drop_unit(u);
    }

    fn gq_free(q: *mut ee_sim::units::goals::EeUnitsGoalQueue) {
        exec_uo(UoCmd::GqFree(q));
    }

    fn clear_goal_queues(u: &mut Unit) {
        for q in u.drain_goal_queues() {
            gq_free(q as *mut ee_sim::units::goals::EeUnitsGoalQueue);
        }
    }

    fn resize_goal_queues(u: &mut Unit, new_len: usize) {
        let cur = u.goal_queues().len();
        if new_len < cur {
            for _ in new_len..cur {
                if let Some(q) = u.pop_goal_queue() {
                    gq_free(q as *mut ee_sim::units::goals::EeUnitsGoalQueue);
                }
            }
        } else if new_len > cur {
            let proto = ee_units_gq_new(u as *mut Unit as usize as u64);
            for _ in cur..new_len {
                u.push_goal_queue(exec_uo(UoCmd::GqCopy(proto)));
            }
            gq_free(proto);
        }
    }

    fn alloc_unit(complex: bool, pooled: bool) -> u64 {
        let (_, handle) = crate::gamecpp::records::with_units_mut(|u| u.insert(Box::new(Unit::new(complex)), pooled));
        handle
    }

    fn remove_unit_handle(handle: u64) {
        let _ = crate::gamecpp::records::with_units_mut(|u| {
            crate::gamecpp::records::unit_id_in(u, handle).and_then(|id| u.remove(id))
        });
    }

    // ---- Public Rust entry points replacing Empire Earth.cpp & EEWorldLayout.cpp

    pub(crate) fn unit_new() -> u64 {
        let handle = alloc_unit(false, false);
        init_unit(crate::gamecpp::records::at_head_mut::<Unit>(handle as usize, 0));
        handle
    }

    pub(crate) fn unit_create(cls: *mut c_void, x: i32, y: i32, player: *mut c_void) -> u64 {
        let u = unit_new() as usize as *mut c_void;
        let xy = ((x as u32) as i64) | (((y as u32) as u64) << 32) as i64;
        ee_units_eu_more(EE_UNITS_EUM_DO_INIT_AT, u, cls, xy, player as usize as i64);
        u as usize as u64
    }

    pub(crate) fn unit_delete(unit: *mut c_void) {
        if !unit.is_null() {
            let handle = unit as usize as u64;
            drop_unit(crate::gamecpp::records::at_head_mut::<Unit>(unit as usize, 0));
            remove_unit_handle(handle);
        }
    }

    pub(crate) fn complex_pool_op(op: i32, unit: *mut c_void, a: u64, b: i64, c: i64) -> i64 {
        use ee_sim::units::cu_cargo::EE_UNITS_CU_CONTACT_ADD_HEAD;
        use ee_sim::units::cu_life::*;
        use ee_sim::units::cu_small::*;
        use ee_sim::units::cu_world::*;
        use ee_sim::units::u12a_small::*;
        let handle = unit as usize as u64;
        match op {
            EE_UNITS_CU_T_POOL_NEW => {
                let new_handle = alloc_unit(true, b == 0);
                init_complex(crate::gamecpp::records::at_head_mut::<Unit>(new_handle as usize, 0));
                new_handle as i64
            }
            EE_UNITS_CU_T_NODE_POOL_SET_SIZE | EE_UNITS_CU_T_NODE_POOL_DUMP_STATS | EE_UNITS_CU_T_POOL_DUMP_STATS => 0,
            EE_UNITS_CU_T_POOL_SET_SIZE => crate::gamecpp::records::with_units_mut(|units| {
                i64::from(units.set_pool_size(b.max(0) as u32, c.max(0) as u32))
            }),
            EE_UNITS_CU_CONTACT_ADD_HEAD | EE_UNITS_CU_CONTACTS_CLEAR | EE_UNITS_CU_CONTACTS_REMOVE => {
                crate::gamecpp::records::with_units_mut(|units| {
                    if let Some(u) = crate::gamecpp::records::unit_id_in(units, handle).and_then(|id| units.get_mut(id))
                    {
                        match op {
                            EE_UNITS_CU_CONTACT_ADD_HEAD => u.add_contact_head(a),
                            EE_UNITS_CU_CONTACTS_CLEAR => u.clear_contacts(),
                            EE_UNITS_CU_CONTACTS_REMOVE => {
                                u.remove_contact(a);
                            }
                            _ => {}
                        }
                    }
                    0
                })
            }
            EE_UNITS_CU_T_POOL_RELEASE => {
                let mut entries = crate::gamecpp::records::with_units_mut(|u| u.drain_all());
                for entry in entries.iter_mut().rev() {
                    if entry.unit.is_complex_alloc() {
                        drop_complex(&mut entry.unit);
                    } else {
                        drop_unit(&mut entry.unit);
                    }
                }
                drop(entries);
                0
            }
            EE_UNITS_CU_S_LEAKED_GET => {
                let handles = crate::gamecpp::records::with_units(|u| u.pooled_handles());
                for h in handles {
                    ee_units_cu_leaked_push(h as usize);
                }
                0
            }
            EE_UNITS_CU_S_POOL_DELETE => {
                if !unit.is_null() {
                    drop_complex(crate::gamecpp::records::at_head_mut::<Unit>(unit as usize, 0));
                    remove_unit_handle(handle);
                }
                0
            }
            EE_UNITS_CU_RESET_GOAL_QUEUES => {
                clear_goal_queues(crate::gamecpp::records::at_head_mut::<Unit>(unit as usize, 0));
                0
            }
            EE_UNITS_CU_RESIZE_GOAL_QUEUES => {
                resize_goal_queues(crate::gamecpp::records::at_head_mut::<Unit>(unit as usize, 0), b as usize);
                0
            }
            _ => 0,
        }
    }

    /// Replaces `EEWorldLayout.cpp`'s `ee_world_layout_fill` record-base check.
    pub(crate) fn world_record_bases_check() {
        let bases = [ee_base::record_head::RecordBase {
            class: "EEServer",
            record: "EeServerFields",
            offset: offset_of!(ee_sim::world::heads::ServerHead, fields),
        }];
        assert!(
            ee_world_record_bases_check(&bases),
            "EE-WORLD-LAYOUT: a record base is not where its Rust head puts it"
        );
    }
}

#[cfg(not(test))]
pub(crate) use runtime::*;

#[cfg(test)]
mod tests {
    use super::*;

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
