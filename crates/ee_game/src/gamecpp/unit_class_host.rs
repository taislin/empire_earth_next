//! `EEUnitClass.cpp` hosts answered directly in Rust (sim round 4):
//! `ee_units_uc_host`, `ee_units_upgrade_call`, and `EEImprovementHost`.
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]
#![cfg_attr(test, allow(unused_imports, dead_code, unused_variables))]

use core::ffi::c_void;
use core::ptr::null_mut;

use ee_sim::ids::ClassId;
use ee_sim::world::{UnitClass, UnitClassUpgrade};

use crate::gamecpp::records::{self as rec};
use crate::gamecpp::P;

/// Validate the length prefix before reserving the DB table. A malformed
/// record count must not cause a huge allocation or publish partial rows.
fn object_records(bytes: &[u8]) -> Option<std::slice::ChunksExact<'_, u8>> {
    let (count, records) = bytes.split_first_chunk::<4>()?;
    let size = ee_data::tables::ee_data_object_record_size();
    let len = (u32::from_le_bytes(*count) as usize).checked_mul(size)?;
    Some(records.get(..len)?.chunks_exact(size))
}

fn load_objects() -> i64 {
    let Ok(bytes) = super::db_text::compile_table(br"db\dbobjects.dat") else {
        return 5710;
    };
    let Some(records) = object_records(&bytes) else {
        return 5713;
    };
    ee_data::tables::ee_data_objects_clear();
    ee_data::tables::ee_data_objects_begin(records.len());
    for (i, record) in records.enumerate() {
        ee_data::tables::ee_data_objects_load(i, record);
    }
    0
}

struct UpgradeImpHost<'a> {
    upgrade: &'a mut UnitClassUpgrade,
    file: *mut c_void,
    /// Both classes share the upgrade's world borrow. Level changes must not
    /// re-enter the world when resolving a projectile class.
    classes: (Option<&'a UnitClass>, Option<&'a UnitClass>),
}

#[cfg(not(test))]
impl ee_sim::units::improvement::ImprovementHost for UpgradeImpHost<'_> {
    fn levels(&self) -> &[i32; ee_sim::units::improvement::LEVELS] {
        &self.upgrade.levels
    }
    fn levels_mut(&mut self) -> &mut [i32; ee_sim::units::improvement::LEVELS] {
        &mut self.upgrade.levels
    }
    fn total(&self) -> i32 {
        self.upgrade.total_cost
    }
    fn set_total(&mut self, v: i32) {
        self.upgrade.total_cost = v;
    }
    fn change_level(&mut self, index: u32, delta: i64) {
        let (cls, proj) = self.classes;
        change_level_with_classes(self.upgrade, cls, proj, index as i32, delta as i32);
    }
    fn read_levels(&mut self, out: &mut [i32; ee_sim::units::improvement::LEVELS]) -> i32 {
        sys::ee_units_save_read_levels(ee_sim::units::player_save::SaveCtx::from_ptr(self.file), out)
    }
    fn write_levels(&mut self, levels: &[i32; ee_sim::units::improvement::LEVELS]) -> i32 {
        sys::ee_units_save_write_levels(ee_sim::units::player_save::SaveCtx::from_ptr(self.file), levels)
    }
    fn read_long(&mut self, value: &mut i32) -> i32 {
        let mut io = ee_sim::units::player_save::EeUnitsPlayerSaveIo { i: i64::from(*value), ..Default::default() };
        let r = sys::ee_units_save_primitive(
            ee_sim::units::player_save::SaveCtx::from_ptr(self.file),
            ee_sim::units::player_save::EE_UNITS_PLAYER_SAVE_READ_LONG,
            &mut io,
        );
        *value = io.i as i32;
        r
    }
    fn write_long(&mut self, value: i32) -> i32 {
        let mut io = ee_sim::units::player_save::EeUnitsPlayerSaveIo { i: i64::from(value), ..Default::default() };
        sys::ee_units_save_primitive(
            ee_sim::units::player_save::SaveCtx::from_ptr(self.file),
            ee_sim::units::player_save::EE_UNITS_PLAYER_SAVE_WRITE_LONG,
            &mut io,
        )
    }
    fn name_load(&mut self) -> i32 {
        self.upgrade.name_mut().load(&mut ee_base::fs::CppFile(self.file))
    }
    fn name_save(&mut self) -> i32 {
        self.upgrade.name().save(&mut ee_base::fs::CppFile(self.file))
    }
}

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub(crate) use crate::screens::area_effect_ffi::ee_screens_ae_covers;
    pub(crate) use ee_sim::units::player_econ::game::ee_units_player_virtual;
    pub(crate) use ee_sim::units::pm::ee_units_pm_model;
    pub(crate) use ee_sim::units::save_prim::game::{
        ee_units_save_primitive, ee_units_save_read_levels, ee_units_save_write_levels,
    };
    pub(crate) use ee_sim::units::script::game::ee_units_script_get;
    pub(crate) use ee_sim::units::uc_class::game::ee_units_uc_class;
    pub(crate) use ee_sim::units::uc_rest::game::call as uc_rest_call;
}

/// Read a registered dbobjects row by value. Its address identifies a byte
/// buffer, whose alignment is not guaranteed to match `DbUnitClass`.
struct ClassRow([u8; ee_data::tables::EE_DATA_OBJECT_RECORD]);

impl ClassRow {
    fn get(handle: u64) -> Option<Self> {
        ee_data::tables::object_bytes_by_addr(handle as usize).map(Self)
    }

    fn name(&self) -> &[u8] {
        let start = core::mem::offset_of!(ee_data::tables::DbUnitClass, mName);
        &self.0[start..start + 100]
    }

    fn script(&self) -> &[u8] {
        let start = core::mem::offset_of!(ee_data::tables::DbUnitClass, mAIScriptName);
        &self.0[start..start + 52]
    }

    fn technology(&self) -> i32 {
        let off = core::mem::offset_of!(ee_data::tables::DbUnitClass, mTechnology);
        i32::from_le_bytes(self.0[off..off + 4].try_into().unwrap())
    }

    fn research(&self, index: usize) -> Option<i32> {
        if index >= 200 {
            return None;
        }
        let off = core::mem::offset_of!(ee_data::tables::DbUnitClass, mAttributes) + index * 4;
        Some(i32::from_le_bytes(self.0[off..off + 4].try_into().unwrap()))
    }
}

/// Class construction runs before registration. The same operation must also
/// resolve registered classes when the game later loads their media.
enum ClassOp<'a> {
    Resize(usize),
    Research(usize, i32),
    Name(&'a [u8]),
    ScriptName(&'a [u8]),
    Script(usize),
    Count,
    Technology(usize),
    ScriptLength,
    MediaLoaded(bool),
    Allocate,
    Assign(usize),
    Register(ClassId, u64),
}

impl ClassOp<'_> {
    fn apply(self, classes: &mut ee_sim::world::UnitClassTable, handle: u64) -> Option<i64> {
        match self {
            Self::Allocate => return Some(classes.alloc_pending() as i64),
            Self::Assign(count) => classes.assign_slots(count),
            Self::Register(id, value) => classes.set_slot(id, value),
            op => {
                let class = classes.by_handle_mut(handle)?;
                match op {
                    Self::Resize(count) => class.resize_research(count),
                    Self::Research(i, value) => class.set_research(i, value),
                    Self::Name(bytes) => class.set_name_bytes(bytes),
                    Self::ScriptName(bytes) => class.set_ai_script_name_bytes(bytes),
                    Self::Script(script) => {
                        class.links.mAIScript = ee_sim::world::unit_class_fields::AiScriptHandle::from_raw(script)
                    }
                    Self::Count => return Some(class.research_technologies().len() as i64),
                    Self::Technology(i) => return class.research_technologies().get(i).copied().map(i64::from),
                    Self::ScriptLength => return Some(class.ai_script_name_len() as i64),
                    Self::MediaLoaded(loaded) => class.is_media_loaded = loaded,
                    _ => unreachable!(),
                }
            }
        }
        Some(0)
    }
}

fn change_level_with_classes(
    upg: &mut UnitClassUpgrade,
    cls: Option<&UnitClass>,
    proj: Option<&UnitClass>,
    imp: i32,
    delta: i32,
) {
    let Some(cls) = cls else { return };
    let imps = ee_data::tables::upgrade_by_addr(cls.links.mImprovements.raw() as usize);
    ee_sim::units::improve::ee_units_improve_change_level_records(
        &cls.fields,
        imps.as_ref(),
        &mut upg.fields,
        &cls.fields,
        proj.map(|p| &p.fields),
        &mut upg.levels,
        &mut upg.total_cost,
        imp,
        delta,
    );
}

pub(crate) fn tag_chain(unit: u64, index: usize) -> Option<ee_sim::units::uc_create::TagChain> {
    let unit = unit as usize;
    let (anim, frame) = rec::try_with_unit(unit, |u| (u.complex.mAnimation as usize, u.physical_model.frame))?;
    let model = super::gameops_direct::un_get_model(unit, &[], &[]) as u64;
    // Copy the tag under the graphic lock and release it before querying the model cache.
    let (model, tag) = crate::preload_media::with_graphic(model as usize, |graphic| {
        let list = graphic.mTags.as_ref()?.weapon(anim)?;
        list.points().get(index).map(|point| (point.model, point.index))
    })??;
    let point = super::unit_gfx::ee_units_gemod_tag_point(Some(model), [tag, frame]);
    let transforms = ee_render::gfx::effect_reads::model_info(Some(model))
        .chain_at(frame as usize)
        .into_iter()
        .map(|step| std::array::from_fn(|i| step.m[i / 4][i % 4]))
        .collect();
    Some(ee_sim::units::uc_create::TagChain { point, transforms })
}

/// `ee_units_uc_host` (was `EEUnitClass.cpp`).
/// cbindgen:ignore
#[allow(unused_variables)]
pub fn uc_host(op: i32, cls: u64, unit: u64, a: u64, b: i64, c: i64, io_f: Option<&mut [f32; 4]>) -> i64 {
    use ee_sim::units::uc_anim::EE_UNITS_UC_RESET_GROUP_PANEL;
    use ee_sim::units::uc_body::EE_UNITS_UC_IN_VIEW;
    use ee_sim::units::uc_class::*;
    use ee_sim::units::uc_create::*;
    use ee_sim::units::uc_media::*;
    use ee_sim::units::uc_produce::*;
    use ee_sim::units::uc_rest::*;
    let cls_p = cls as usize;
    let unit_p = unit as usize;
    let cls = core::ptr::with_exposed_provenance_mut::<c_void>(cls_p);
    let class_op =
        |action: ClassOp<'_>| crate::sim_world::with_world_mut(|w| action.apply(w.unit_classes_mut(), cls_p as u64));
    let f = io_f.as_deref().copied().unwrap_or([0.0; 4]);
    match op {
        EE_UNITS_UC_RESEARCH_RESIZE => class_op(ClassOp::Resize(b as usize)).unwrap_or_default(),
        EE_UNITS_UC_RESEARCH_SET => ClassRow::get(unit)
            .and_then(|row| row.research(b as usize))
            .and_then(|value| class_op(ClassOp::Research(b as usize, value)))
            .unwrap_or_default(),
        EE_UNITS_UC_LOS_WARNING => 0,
        EE_UNITS_UC_COPY_SCRIPT_NAME | EE_UNITS_UC_COPY_NAME => {
            if let Some(row) = ClassRow::get(unit) {
                class_op(if op == EE_UNITS_UC_COPY_NAME {
                    ClassOp::Name(row.name())
                } else {
                    ClassOp::ScriptName(row.script())
                });
            }
            0
        }
        EE_UNITS_UC_RECORD_TECH_NODE | EE_UNITS_UC_RESEARCH_TECH_NODE | EE_UNITS_UC_RESEARCH_NODE => {
            let technology = if op == EE_UNITS_UC_RECORD_TECH_NODE {
                ClassRow::get(unit).map(|row| row.technology())
            } else {
                class_op(ClassOp::Technology(b as usize)).map(|t| t as i32)
            };
            let Some(tech) = technology else { return 0 };
            let tree =
                if op == EE_UNITS_UC_RESEARCH_NODE { a as usize } else { crate::tech_tree::objects::global_tree() };
            crate::tech_tree::objects::handle_of(crate::tech_tree::objects::get(tree, tech)) as i64
        }
        EE_UNITS_UC_NUM_RESEARCH | EE_UNITS_UC_RESEARCH_COUNT => class_op(ClassOp::Count).unwrap_or_default(),
        EE_UNITS_UC_SCRIPT_NAME_LENGTH => class_op(ClassOp::ScriptLength).unwrap_or_default(),
        EE_UNITS_UC_SET_AI_SCRIPT => {
            #[cfg(not(test))]
            if let Some(row) = ClassRow::get(unit) {
                // Use the same NUL and UTF-8 conversion as UnitClass's name copy.
                // Script loading can call back into the world.
                let bytes = row.script().split(|&b| b == 0).next().unwrap_or_default();
                let script = sys::ee_units_script_get(String::from_utf8_lossy(bytes).as_bytes());
                class_op(ClassOp::Script(script as usize));
            }
            0
        }
        EE_UNITS_UC_VERIFY => {
            #[cfg(not(test))]
            if b == 0 {
                ee_base::error::verify("EEUnitClass.cpp", c as u32, "verify");
            }
            0
        }
        EE_UNITS_UC_DB_LOAD => load_objects(),
        EE_UNITS_UC_DB_COUNT => ee_data::tables::ee_data_objects_count() as i64,
        EE_UNITS_UC_DB_RECORD => ee_data::tables::ee_data_objects_get(b as usize) as usize as i64,
        EE_UNITS_UC_TABLE_ASSIGN => class_op(ClassOp::Assign(b as usize)).unwrap_or_default(),
        EE_UNITS_UC_R_TABLE_SET => class_op(ClassOp::Register(ClassId::new(b as u16), a)).unwrap_or_default(),
        EE_UNITS_UC_NEW_CLASS => {
            #[cfg(not(test))]
            {
                let pm = if b >= 0 { sys::ee_units_pm_model(b as i32) } else { null_mut() };
                let handle = class_op(ClassOp::Allocate).expect("new class");
                sys::ee_units_uc_class(
                    EE_UNITS_UC_DO_CONSTRUCT,
                    core::ptr::with_exposed_provenance_mut::<c_void>(handle as usize),
                    core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                    i64::from(i32::from(b >= 0)),
                    pm,
                );
                handle as i64
            }
            #[cfg(test)]
            0
        }
        EE_UNITS_UC_REFERENCE_RELATED => 0,
        EE_UNITS_UC_DB_CLEAR => {
            ee_data::tables::ee_data_objects_clear();
            0
        }
        EE_UNITS_UC_POPULATION_LIMIT => {
            #[cfg(not(test))]
            {
                let pl = rec::unit_player(unit_p) as u64;
                if let Some(refs) = ee_sim::units::player::refs_of(pl) {
                    sys::ee_units_player_virtual(
                        &refs,
                        ee_sim::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT,
                        null_mut(),
                        0,
                        0,
                        false,
                    )
                } else {
                    0
                }
            }
            #[cfg(test)]
            0
        }
        EE_UNITS_UC_R_UPGRADE_REAPPLY => {
            #[cfg(not(test))]
            {
                ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(a, |upg, (c, p)| {
                    let mut host = UpgradeImpHost { upgrade: upg, file: null_mut(), classes: (c, p) };
                    ee_sim::units::improvement::reapply(&mut host);
                });
            }
            0
        }
        EE_UNITS_UC_EFFECT_OWNER => {
            ee_sim::ids::AreaOwnerHandle::opt_raw(crate::screens::area_effect_obj::fields(a as usize).mUnit) as usize
                as i64
        }
        EE_UNITS_UC_EFFECT_COVERS => {
            #[cfg(not(test))]
            {
                i64::from(sys::ee_screens_ae_covers(a as usize, c as u32 as u64, b as usize, f[0], f[1]))
            }
            #[cfg(test)]
            0
        }
        EE_UNITS_UC_GATHER_BEHAVIOR => {
            let behavior = ee_sim::world::unit_fields::behavior_id_from_index(5);
            rec::with_unit_mut(a as usize, |u| u.complex.mBehavior = behavior);
            0
        }
        EE_UNITS_UC_IN_VIEW => {
            // Release the world borrow before accessing the renderer's model cache.
            let (placed, built) = rec::with_unit(unit_p, |u| {
                let pm = &u.physical_model;
                let placed = ee_render::model_cache::PlacedModel {
                    location: pm.location,
                    model: pm.model,
                    scale: pm.scale,
                    frame: pm.frame,
                };
                (placed, pm.built_volumes)
            });
            let ortho = crate::gamecpp::render_object::orthographic();
            let viewport = crate::gamecpp::rast::game_viewport_ref();
            i64::from(match built {
                Some(volumes) => {
                    ee_render::ge::physical::volumes_visible(&placed.location, placed.scale, &volumes, viewport, ortho)
                }
                None => placed.visible(viewport, ortho).unwrap_or(false),
            })
        }
        EE_UNITS_UC_SIMPLE_CREATE => {
            #[cfg(not(test))]
            {
                super::unit_objs::unit_create(
                    cls,
                    b as i32,
                    c as i32,
                    core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                ) as i64
            }
            #[cfg(test)]
            0
        }
        EE_UNITS_UC_RESET_GROUP_PANEL => {
            #[cfg(not(test))]
            {
                let form = crate::screens::ui_objects::main_game_form();
                if !form.is_null() {
                    let main_group = crate::screens::main_form_fields::main_group_key(form as usize);
                    crate::gamecpp::msg_direct::main_group_reset(main_group);
                }
            }
            0
        }
        EE_UNITS_UC_SET_MEDIA_LOADED => {
            class_op(ClassOp::MediaLoaded(b != 0));
            0
        }
        EE_UNITS_UCB_R_VOLCANO_VERIFY => {
            #[cfg(not(test))]
            ee_base::error::verify(
                "EEUnitClass.cpp",
                261,
                "EECalamityManager::Instance()->FindCalamityClass(keectVolcano, theVolcanoClass)",
            );
            0
        }
        _ => 0,
    }
}

/// Loading can change a level, which also needs the base and projectile classes.
/// The version and file travel as values, without a temporary argument pointer.
#[cfg(not(test))]
pub(crate) fn load_upgrade(upgrade: P, file: P, major: u32, minor: u32) -> i32 {
    ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(upgrade as u64, |upgrade, classes| {
        let mut host = UpgradeImpHost { upgrade, file: file as *mut c_void, classes };
        ee_sim::units::improvement::upgrade_load(&mut host, major, minor)
    })
    .unwrap_or(0)
}

#[cfg(not(test))]
pub(crate) fn save_upgrade(upgrade: P, file: P) -> i32 {
    ee_sim::world::unit_class_upgrade::with_upgrade_mut(upgrade as u64, |upgrade| {
        let mut host = UpgradeImpHost { upgrade, file: file as *mut c_void, classes: (None, None) };
        ee_sim::units::improvement::upgrade_save(&mut host)
    })
    .unwrap_or(0)
}

/// `ee_units_upgrade_call` (was `EEUnitClass.cpp`).
/// cbindgen:ignore
pub fn upgrade_call(op: i32, objs: [u64; 2], arg: i32) -> u64 {
    use ee_sim::units::upgrade_media::*;
    let [upgrade, value] = objs;
    match op {
        0 => game::ee_units_upgrade_media(upgrade, EE_UNITS_UPGRADE_MEDIA_SET, arg, 0, value),
        1 => {
            #[cfg(not(test))]
            if let Some(src_levels) = ee_sim::world::unit_class_upgrade::with_upgrade(upgrade, |u| u.levels) {
                ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(value, |dst, (c, p)| {
                    let mut host = UpgradeImpHost { upgrade: dst, file: null_mut(), classes: (c, p) };
                    ee_sim::units::improvement::copy_levels_to(&mut host, &src_levels);
                });
            }
            0
        }
        5 => {
            let cls_id = ee_sim::world::unit_class::class_id_of_handle(value);
            let handle = ee_sim::world::unit_class_upgrade::new_upgrade(cls_id);
            #[cfg(not(test))]
            sys::uc_rest_call(ee_sim::units::uc_rest::EE_UNITS_UC_DO_R_UPGRADE_INIT, (0, 0), (handle, 0, 0));
            handle
        }
        6 => {
            if upgrade != 0 {
                game::ee_units_upgrade_media(upgrade, EE_UNITS_UPGRADE_MEDIA_DESTROY, 0, 0, 0);
                drop(ee_sim::world::unit_class_upgrade::remove_upgrade(upgrade));
            }
            0
        }
        7 => {
            #[cfg(not(test))]
            {
                ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(upgrade, |u, (c, p)| {
                    change_level_with_classes(u, c, p, arg, value as i32);
                });
            }
            0
        }
        8 => game::ee_units_upgrade_media(
            upgrade,
            arg,
            if arg == EE_UNITS_UPGRADE_MEDIA_LOAD { 0x7f } else { 0 },
            value,
            0,
        ),
        _ => 0,
    }
}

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
        use ee_sim::units::upgrade_media::{EE_UNITS_MEDIA_SELECTION, EE_UNITS_UPGRADE_MEDIA_SELECTION_SOUND};
        use ee_sim::world::unit_class_upgrade::{is_live_upgrade, new_upgrade, with_upgrade_mut};
        let handle = new_upgrade(None);
        with_upgrade_mut(handle, |u| u.links.set_media_slot(EE_UNITS_MEDIA_SELECTION, 123)).unwrap();
        let read = || upgrade_call(8, [handle, 0], EE_UNITS_UPGRADE_MEDIA_SELECTION_SOUND);
        assert_eq!(read(), 123);
        upgrade_call(6, [handle, 0], 0);
        assert!(!is_live_upgrade(handle));
        assert_eq!(read(), 0);
        upgrade_call(6, [handle, 0], 0);
        assert_eq!(upgrade_call(8, [0, 0], EE_UNITS_UPGRADE_MEDIA_SELECTION_SOUND), 0);
    }

    #[test]
    fn class_construction_keeps_research_and_names_through_registration() {
        let mut row = ClassRow([0; ee_data::tables::EE_DATA_OBJECT_RECORD]);
        row.0[..6].copy_from_slice(b"Gold\0?");
        let script = core::mem::offset_of!(ee_data::tables::DbUnitClass, mAIScriptName);
        row.0[script..script + 3].copy_from_slice(b"abc");
        let last = core::mem::offset_of!(ee_data::tables::DbUnitClass, mAttributes) + 199 * 4;
        row.0[last..last + 4].copy_from_slice(&1337_i32.to_le_bytes());
        assert_eq!(row.research(200), None);
        assert_eq!(row.research(usize::MAX), None);
        let mut table = ee_sim::world::UnitClassTable::default();
        ClassOp::Assign(1).apply(&mut table, 0);
        let handle = ClassOp::Allocate.apply(&mut table, 0).unwrap() as u64;
        ClassOp::Name(row.name()).apply(&mut table, handle);
        ClassOp::ScriptName(row.script()).apply(&mut table, handle);
        ClassOp::Resize(1).apply(&mut table, handle);
        ClassOp::Research(0, row.research(199).unwrap()).apply(&mut table, handle);
        assert_eq!(ClassOp::ScriptLength.apply(&mut table, handle), Some(3));
        ClassOp::Register(ClassId::new(0), handle).apply(&mut table, 0);
        assert_eq!(table.by_handle(handle).unwrap().name_str(), "Gold");
        assert_eq!(ClassOp::Technology(0).apply(&mut table, handle), Some(1337));
        assert_eq!(ClassOp::Technology(1).apply(&mut table, handle), None);
        table.clear();
        assert_eq!(ClassOp::Count.apply(&mut table, handle), None);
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
        let (cls, proj) = crate::sim_world::with_world_mut(|w| {
            let t = w.unit_classes_mut();
            let mut shooter = UnitClass::new();
            shooter.links.mProjectileClass = Some(ClassId::new(1));
            shooter.links.mImprovements = ee_sim::world::unit_class_fields::UpgradeDataHandle::from_ptr(table.cast());
            (t.insert(ClassId::new(0), shooter), t.insert(ClassId::new(1), UnitClass::new()))
        });
        let upgrade = ee_sim::world::unit_class_upgrade::new_upgrade(Some(ClassId::new(0)));
        let before = ee_sim::world::unit_class_upgrade::with_upgrade(upgrade, |u| u.levels).unwrap();
        let seen = ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(upgrade, |u, (c, p)| {
            change_level_with_classes(u, c, p, 9, 1);
            (c.unwrap().as_handle(), p.unwrap().as_handle())
        });
        assert_eq!(seen, Some((cls, proj)));
        let after = ee_sim::world::unit_class_upgrade::with_upgrade(upgrade, |u| u.levels).unwrap();
        assert_eq!(after[9], before[9] + 1);
        drop(ee_sim::world::unit_class_upgrade::remove_upgrade(upgrade));
        crate::sim_world::with_world_mut(|w| w.unit_classes_mut().clear());
        ee_data::tables::ee_data_list_begin(list, 0);
    }
}
