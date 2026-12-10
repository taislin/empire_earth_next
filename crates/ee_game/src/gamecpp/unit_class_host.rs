//! `EEUnitClass.cpp` hosts answered directly in Rust (sim round 4):
//! `ee_units_uc_host`, `ee_units_upgrade_call`, and `EEImprovementHost`.
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]
#![cfg_attr(test, allow(unused_imports, dead_code, unused_variables))]

use core::ffi::c_void;
use core::ptr::null_mut;

use ee_base::fs::CppFile;
use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeTransformation};
use ee_render::ge::cppobj;
use ee_render::ge::modobj::{ee_ge_mod_get, ee_ge_mod_ptr, ee_ge_pm_visible, EeGeModPtr, EeGeModVal, EeGeModel};
use ee_sim::ids::ClassId;
use ee_sim::world::{UnitClass, UnitClassUpgrade};

use crate::gamecpp::globals as g;
use crate::gamecpp::records::{self as rec};
use crate::gamecpp::{wstr, P};

/// `kFileAccessRead` (lle/FSFile.h).
const FILE_ACCESS_READ: u32 = 1;

fn with_unit_classes_mut<R>(f: impl FnOnce(&mut ee_sim::world::UnitClassTable) -> R) -> R {
    crate::sim_world::with_world_mut(|w| f(w.unit_classes_mut()))
}

struct UpgradeImpHost<'a> {
    upgrade: &'a mut UnitClassUpgrade,
    file: *mut c_void,
    /// The upgrade's class and that class's projectile class (0: none), resolved before the upgrade is borrowed
    /// from the World: `change_level` runs inside that borrow and must not take the World again.
    classes: (P, P),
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
    pub(crate) use ee_render::gfx::geffect_table::ee_gfx_geffect_get;
    pub(crate) use ee_sim::units::player_econ::game::ee_units_player_virtual;
    pub(crate) use ee_sim::units::pm::ee_units_pm_model;
    pub(crate) use ee_sim::units::save_prim::game::{
        ee_units_save_primitive, ee_units_save_read_levels, ee_units_save_write_levels,
    };
    pub(crate) use ee_sim::units::script::game::ee_units_script_get;
    pub(crate) use ee_sim::units::uc_class::game::ee_units_uc_class;
    pub(crate) use ee_sim::units::uc_rest::game::call as uc_rest_call;
    pub(crate) use ee_sim::units::upgrade_media::game::ee_units_upgrade_media;
}

fn uc_ref<'a>(cls: *mut c_void) -> &'a UnitClass {
    rec::at_head_mut(cls as usize, 0)
}

fn uc_mut<'a>(cls: *mut c_void) -> &'a mut UnitClass {
    rec::at_head_mut(cls as usize, 0)
}

fn change_level_with_classes(upg: &mut UnitClassUpgrade, cls: P, proj: P, imp: i32, delta: i32) {
    let cls_fields = rec::uc(cls);
    let cls_links = rec::uc_links(cls);
    let proj_fields = if proj == 0 { None } else { Some(rec::uc(proj)) };
    let imps =
        if cls_links.mImprovements.is_null() { None } else { Some(rec::ref_of(cls_links.mImprovements.as_ptr())) };
    ee_sim::units::improve::ee_units_improve_change_level_records(
        cls_fields,
        imps,
        &mut upg.fields,
        cls_fields,
        proj_fields,
        &mut upg.levels,
        &mut upg.total_cost,
        imp,
        delta,
    );
}

pub(crate) unsafe fn upgrade_media(
    upg: *mut UnitClassUpgrade,
    op: i32,
    arg: i32,
    player: *mut c_void,
    value: *mut c_void,
) -> u64 {
    #[cfg(not(test))]
    {
        sys::ee_units_upgrade_media(&mut *upg, op, arg, player as usize as u64, value as usize as u64)
    }
    #[cfg(test)]
    {
        let _ = (upg, op, arg, player, value);
        0
    }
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
    use ee_sim::units::ucg_ground::EE_UNITS_UCG_TILE_ADD;
    use ee_sim::units::ucg_sea::EE_UNITS_UCG_WORLD_LINE;
    use ee_sim::units::ucp_people::{EE_UNITS_UCP_CAN_CONVERT_CAPTURE, EE_UNITS_UCP_REMOVAL_EFFECT};
    use ee_sim::units::ucs_impact::EE_UNITS_UCS_CAPTURE_IMPACT;
    let cls_p = cls as usize;
    let unit_p = unit as usize;
    let cls = core::ptr::with_exposed_provenance_mut::<c_void>(cls_p);
    let unit = core::ptr::with_exposed_provenance_mut::<c_void>(unit_p);
    let f = io_f.as_deref().copied().unwrap_or([0.0; 4]);
    #[allow(unused_unsafe)]
    unsafe {
        match op {
            EE_UNITS_UC_RESEARCH_RESIZE => {
                uc_mut(cls).resize_research(b as usize);
                0
            }
            EE_UNITS_UC_RESEARCH_SET => {
                let rec = &*(unit as *const ee_data::tables::DbUnitClass);
                uc_mut(cls).set_research(b as usize, rec.mAttributes[b as usize] as i32);
                0
            }
            EE_UNITS_UC_LOS_WARNING => 0,
            EE_UNITS_UC_COPY_SCRIPT_NAME => {
                let rec = &*(unit as *const ee_data::tables::DbUnitClass);
                let bytes =
                    core::slice::from_raw_parts(rec.mAIScriptName.as_ptr().cast::<u8>(), rec.mAIScriptName.len());
                uc_mut(cls).set_ai_script_name_bytes(bytes);
                0
            }
            EE_UNITS_UC_COPY_NAME => {
                let rec = &*(unit as *const ee_data::tables::DbUnitClass);
                let bytes = core::slice::from_raw_parts(rec.mName.as_ptr().cast::<u8>(), rec.mName.len());
                uc_mut(cls).set_name_bytes(bytes);
                0
            }
            EE_UNITS_UC_RECORD_TECH_NODE => {
                let rec = &*(unit as *const ee_data::tables::DbUnitClass);
                let tree = crate::tech_tree::objects::global_tree();
                crate::tech_tree::objects::handle_of(crate::tech_tree::objects::get(tree, rec.mTechnology as i32))
                    as i64
            }
            EE_UNITS_UC_NUM_RESEARCH | EE_UNITS_UC_RESEARCH_COUNT => uc_ref(cls).research_technologies().len() as i64,
            EE_UNITS_UC_RESEARCH_TECH_NODE => crate::tech_tree::objects::handle_of(crate::tech_tree::objects::get(
                crate::tech_tree::objects::global_tree(),
                uc_ref(cls).research_technologies()[b as usize],
            )) as i64,
            EE_UNITS_UC_RESEARCH_NODE => crate::tech_tree::objects::handle_of(crate::tech_tree::objects::get(
                a as usize,
                uc_ref(cls).research_technologies()[b as usize],
            )) as i64,
            EE_UNITS_UC_SCRIPT_NAME_LENGTH => uc_ref(cls).ai_script_name_len() as i64,
            EE_UNITS_UC_SET_AI_SCRIPT => {
                #[cfg(not(test))]
                {
                    let c = uc_mut(cls);
                    let text = c.ai_script_name_str();
                    let script = sys::ee_units_script_get(text.as_bytes());
                    c.links.mAIScript = ee_sim::world::unit_class_fields::AiScriptHandle::from_raw(script as usize);
                }
                0
            }
            EE_UNITS_UC_DB_FIND => {
                let out_slot = a as usize as *mut *mut c_void;
                *out_slot = null_mut();
                crate::gamecpp::db_text::ee_gamecpp_db_find_file(
                    g::get!(gDataPath),
                    c"db\\dbobjects.dat".as_ptr(),
                    out_slot,
                ) as i64
            }
            EE_UNITS_UC_VERIFY => {
                #[cfg(not(test))]
                if b == 0 {
                    ee_base::error::verify("EEUnitClass.cpp", c as u32, "verify");
                }
                0
            }
            EE_UNITS_UC_DB_LOAD => {
                ee_data::tables::ee_data_objects_clear();
                let mut file = CppFile(core::ptr::with_exposed_provenance_mut(a as usize));
                let rec_size = ee_data::tables::ee_data_object_record_size();
                let mut buf = vec![0u8; rec_size];
                let mut count_bytes = [0u8; 4];
                file.open(FILE_ACCESS_READ);
                let mut res = file.as_file_mut().read_bytes(&mut count_bytes).0;
                let count = u32::from_le_bytes(count_bytes);
                if res == 0 {
                    ee_data::tables::ee_data_objects_begin(count as usize);
                    for i in 0..count as usize {
                        res = file.as_file_mut().read_bytes(&mut buf).0;
                        ee_data::tables::ee_data_objects_load(i, &buf);
                        if res != 0 {
                            break;
                        }
                    }
                }
                file.close();
                res as i64
            }
            EE_UNITS_UC_DB_DELETE => {
                #[cfg(not(test))]
                crate::screens::fs_direct::spec_delete(a as usize);
                0
            }
            EE_UNITS_UC_DB_COUNT => ee_data::tables::ee_data_objects_count() as i64,
            EE_UNITS_UC_DB_RECORD => ee_data::tables::ee_data_objects_get(b as usize) as usize as i64,
            EE_UNITS_UC_TABLE_ASSIGN | EE_UNITS_UC_R_TABLE_SET => {
                with_unit_classes_mut(|classes| {
                    if op == EE_UNITS_UC_TABLE_ASSIGN {
                        classes.assign_slots(b as usize);
                    } else {
                        classes.set_slot(ClassId::new(b as u16), a);
                    }
                });
                0
            }
            EE_UNITS_UC_NEW_CLASS => {
                #[cfg(not(test))]
                {
                    let pm = if b >= 0 { sys::ee_units_pm_model(b as i32) } else { null_mut() };
                    let handle = with_unit_classes_mut(|classes| classes.alloc_pending());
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
            EE_UNITS_UC_R_RTS_TILE_ADD | EE_UNITS_UCG_TILE_ADD => {
                #[cfg(not(test))]
                if a != 0 {
                    (*(core::ptr::with_exposed_provenance_mut::<ee_sim::world::Tile>(a as usize))).add_unit(b as u64);
                }
                0
            }
            EE_UNITS_UC_R_UPGRADE_REAPPLY => {
                #[cfg(not(test))]
                {
                    ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(a, |upg, (c, p)| {
                        let mut host = UpgradeImpHost { upgrade: upg, file: null_mut(), classes: (c as P, p as P) };
                        ee_sim::units::improvement::reapply(&mut host);
                    });
                }
                0
            }
            EE_UNITS_UC_EFFECT_OWNER => {
                let ae = (a as usize + core::mem::size_of::<usize>())
                    as *const ee_sim::tech::area_effect::EeAreaEffectFields;
                (*ae).mUnit as usize as i64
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
                rec::cx(a as usize).mBehavior = ee_sim::world::unit_fields::behavior_id_from_index(5);
                0
            }
            EE_UNITS_UC_IN_VIEW => {
                let pm = &(*(unit_p as *const ee_sim::world::unit::Unit)).physical_model;
                let placed = ee_render::ge::modobj::PlacedModel {
                    location: pm.location,
                    model: pm.model as *mut _,
                    scale: pm.scale,
                    frame: pm.frame,
                };
                let ortho = crate::gamecpp::render_object::orthographic();
                let viewport = crate::gamecpp::rast::game_viewport();
                i64::from(match &pm.built_volumes {
                    // a built model's (the farm's ground)
                    Some(volumes) => {
                        ee_render::ge::physical::volumes_visible(&pm.location, pm.scale, volumes, &*viewport, ortho)
                    }
                    None => ee_ge_pm_visible(core::ptr::from_ref(&placed).cast(), viewport, ortho),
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
            EE_UNITS_UC_CHAIN_RESET => {
                ee_sim::units::uc_create::chain_clear();
                0
            }
            EE_UNITS_UC_TAG_CHAIN => {
                let model = crate::gamecpp::gameops_direct::un_get_model(unit_p, &[], &[]) as usize
                    as *const crate::preload_media::EeGameGraphicObject;
                let anim = rec::cx(unit_p).mAnimation as usize;
                let list = (*model).mTagPoints[anim] as *const ee_render::gfx::tags::EeGfxTagList;
                let tp = (*list).point(c as usize);
                let frame = (*(unit_p as *const ee_sim::world::unit::Unit)).physical_model.frame;
                let launch_in = &mut *(core::ptr::with_exposed_provenance_mut::<
                    ee_sim::combat::launch::EeCombatLaunchIn,
                >(b as usize));
                let local =
                    crate::gamecpp::unit_gfx::ee_units_gemod_tag_point(tp.mModel as usize as u64, [tp.mIndex, frame]);
                launch_in.point = local;
                let mut link = tp.mModel as usize;
                while link != 0 {
                    let r = cppobj::counted::<EeGeModel>(link);
                    let mats = ee_ge_mod_ptr(r, EeGeModPtr::InternalTransforms) as *const GeTransformation;
                    let step = *mats.add(frame as usize);
                    for row in step.m {
                        ee_sim::units::uc_create::chain_push_row(&row);
                    }
                    launch_in.chain += 1;
                    link = ee_ge_mod_get(r, EeGeModVal::Parent) as usize;
                }
                0
            }
            EE_UNITS_UC_CHAIN_CAPTURE => {
                ee_sim::units::uc_create::chain_with(|chain| {
                    let inp = core::slice::from_raw_parts(
                        core::ptr::with_exposed_provenance::<u8>(b as usize),
                        core::mem::size_of::<ee_sim::combat::launch::EeCombatLaunchIn>(),
                    );
                    let out = core::slice::from_raw_parts(
                        core::ptr::with_exposed_provenance::<u8>(c as usize),
                        core::mem::size_of::<ee_sim::combat::launch::EeCombatLaunchOut>(),
                    );
                    ee_sim::combat::captured::chain_capture(a as u32, inp, chain, out);
                });
                0
            }
            EE_UNITS_UC_RESET_GROUP_PANEL => {
                #[cfg(not(test))]
                {
                    use crate::screens::main_form_fields::EeScreensMainFormObjects as MfObjects;
                    let form = crate::screens::ui_objects::main_game_form();
                    if !form.is_null() {
                        let main_group =
                            crate::screens::uit_direct::with_rec!(form as P, MainFormObjects, MfObjects, |r| r
                                .mMainGroup) as P;
                        crate::gamecpp::msg_direct::main_group_reset(main_group);
                    }
                }
                0
            }
            EE_UNITS_UC_SET_MEDIA_LOADED => {
                uc_mut(cls).is_media_loaded = b != 0;
                0
            }
            EE_UNITS_UCG_WORLD_LINE => {
                *(core::ptr::with_exposed_provenance_mut::<Ge3DLine>(a as usize)) = rec::g_rts().mLine;
                0
            }
            EE_UNITS_UCS_CAPTURE_IMPACT => {
                let tag = if b != 0 { u32::from_le_bytes(*b"CBWI") } else { u32::from_le_bytes(*b"CBGI") };
                let inp = core::slice::from_raw_parts(
                    core::ptr::with_exposed_provenance::<u8>(a as usize),
                    core::mem::size_of::<ee_sim::combat::impact::EeCombatImpactIn>(),
                );
                let out = core::slice::from_raw_parts(
                    core::ptr::with_exposed_provenance::<u8>(c as usize),
                    core::mem::size_of::<ee_sim::combat::impact::EeCombatImpactOut>(),
                );
                ee_sim::combat::captured::ee_combat_capture(tag, inp, out);
                0
            }
            EE_UNITS_UCP_REMOVAL_EFFECT => {
                #[cfg(not(test))]
                {
                    let pl = rec::unit_player(unit_p);
                    let tech = (*ee_sim::units::player_objects::objects_of(pl as u64)).mTechnologies;
                    let epoch =
                        crate::tech_tree::objects::current_epoch(ee_sim::tech::tree_objects::tree_raw(tech)) as i32;
                    let rules = ee_data::ffi::game_rules();
                    let idx = (epoch.clamp(0, rules.epochs.len().saturating_sub(1) as i32)) as usize;
                    let eff_id = rules.epochs[idx].removal_effects[b as usize] as u32;
                    let geff = sys::ee_gfx_geffect_get(eff_id as u32);
                    let pt = Ge3DPoint { x: f[0], y: f[1], z: f[2] };
                    crate::gamecpp::fx_world::ee_gamecpp_fw_placed(
                        crate::gamecpp::fx_world::current(),
                        &pt,
                        geff,
                        core::ptr::with_exposed_provenance_mut::<u32>(c as usize),
                    );
                }
                0
            }
            EE_UNITS_UCP_CAN_CONVERT_CAPTURE => {
                let inp = core::slice::from_raw_parts(
                    core::ptr::with_exposed_provenance::<u8>(a as usize),
                    core::mem::size_of::<ee_sim::combat::decide::EeCombatCanConvertIn>(),
                );
                let out = core::slice::from_raw_parts(
                    core::ptr::with_exposed_provenance::<u8>(b as usize),
                    core::mem::size_of::<ee_sim::combat::decide::EeCombatCanConvertOut>(),
                );
                ee_sim::combat::captured::ee_combat_capture(u32::from_le_bytes(*b"CBCN"), inp, out);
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
}

/// `ee_units_upgrade_call` (was `EEUnitClass.cpp`).
/// cbindgen:ignore
pub fn upgrade_call(op: i32, objs: [u64; 2], arg: i32) -> u64 {
    use ee_sim::units::upgrade_media::*;
    let [upgrade, value] = objs;
    let upg = core::ptr::with_exposed_provenance_mut::<UnitClassUpgrade>(upgrade as usize);
    let value = core::ptr::with_exposed_provenance_mut::<c_void>(value as usize);
    #[allow(unused_unsafe)]
    unsafe {
        match op {
            0 => upgrade_media(upg, EE_UNITS_UPGRADE_MEDIA_SET, arg, null_mut(), value),
            1 => {
                #[cfg(not(test))]
                if let Some(src_levels) = ee_sim::world::unit_class_upgrade::with_upgrade(upgrade, |u| u.levels) {
                    ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(
                        value as usize as u64,
                        |dst, (c, p)| {
                            let mut host = UpgradeImpHost { upgrade: dst, file: null_mut(), classes: (c as P, p as P) };
                            ee_sim::units::improvement::copy_levels_to(&mut host, &src_levels);
                        },
                    );
                }
                0
            }
            2 => {
                let name = wstr::bytes(value as P);
                ee_sim::world::unit_class_upgrade::with_upgrade_mut(upgrade, |u| u.name_mut().assign_bytes(&name));
                0
            }
            3 => {
                #[cfg(not(test))]
                {
                    let args = core::slice::from_raw_parts(value as *const u64, 3);
                    let file = core::ptr::with_exposed_provenance_mut::<c_void>(args[0] as usize);
                    // the load's reads are the file's (no World access) and its level changes take the classes
                    // read here: the whole load runs on the upgrade borrowed from the World
                    ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(upgrade, |u, (c, p)| {
                        let mut host = UpgradeImpHost { upgrade: u, file, classes: (c as P, p as P) };
                        ee_sim::units::improvement::upgrade_load(&mut host, args[1] as u32, args[2] as u32) as u64
                    })
                    .unwrap_or(0)
                }
                #[cfg(test)]
                0
            }
            4 => {
                #[cfg(not(test))]
                {
                    let args = core::slice::from_raw_parts(value as *const u64, 3);
                    // a save changes no level: no classes
                    let mut host = UpgradeImpHost {
                        upgrade: &mut *upg,
                        file: core::ptr::with_exposed_provenance_mut::<c_void>(args[0] as usize),
                        classes: (0, 0),
                    };
                    ee_sim::units::improvement::upgrade_save(&mut host) as u64
                }
                #[cfg(test)]
                0
            }
            5 => {
                let cls_id = ee_sim::world::unit_class::class_id_of_handle(value as usize as u64);
                let handle = ee_sim::world::unit_class_upgrade::new_upgrade(cls_id);
                #[cfg(not(test))]
                sys::uc_rest_call(ee_sim::units::uc_rest::EE_UNITS_UC_DO_R_UPGRADE_INIT, (0, 0), (handle, 0, 0));
                handle
            }
            6 => {
                if !upg.is_null() {
                    upgrade_media(upg, EE_UNITS_UPGRADE_MEDIA_DESTROY, 0, null_mut(), null_mut());
                    drop(ee_sim::world::unit_class_upgrade::remove_upgrade(upgrade));
                }
                0
            }
            7 => {
                #[cfg(not(test))]
                {
                    ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(upgrade, |u, (c, p)| {
                        change_level_with_classes(u, c as P, p as P, arg, value as usize as isize as i32);
                    });
                }
                0
            }
            8 => upgrade_media(
                upg,
                arg as i32,
                if arg as i32 == EE_UNITS_UPGRADE_MEDIA_LOAD { 0x7f } else { 0 },
                value,
                null_mut(),
            ),
            _ => 0,
        }
    }
}

#[cfg(test)]
mod upgrade_level_tests {
    use super::*;

    /// A level change on an upgrade borrowed from the World (UPGRADE_REAPPLY, COPY_LEVELS, CHANGE_LEVEL): its class
    /// and projectile class are read before the borrow, so the change takes the World no second time (it panicked
    /// as a nested World access).
    #[test]
    fn a_level_change_runs_inside_the_upgrade_borrow() {
        use ee_sim::ids::ClassId;
        let mut table = Box::<ee_data::tables::EeDataUpgradeFields>::default();
        let (cls, proj) = crate::sim_world::with_world_mut(|w| {
            let t = w.unit_classes_mut();
            let mut shooter = UnitClass::new();
            shooter.links.mProjectileClass = Some(ClassId::new(1));
            shooter.links.mImprovements =
                ee_sim::world::unit_class_fields::UpgradeDataHandle::from_ptr(core::ptr::from_mut(&mut *table));
            (t.insert(ClassId::new(0), shooter), t.insert(ClassId::new(1), UnitClass::new()))
        });
        let upgrade = ee_sim::world::unit_class_upgrade::new_upgrade(Some(ClassId::new(0)));
        let before = ee_sim::world::unit_class_upgrade::with_upgrade(upgrade, |u| u.levels).unwrap();
        let seen = ee_sim::world::unit_class_upgrade::with_upgrade_and_classes_mut(upgrade, |u, (c, p)| {
            change_level_with_classes(u, c as P, p as P, 9, 1);
            (c, p)
        });
        assert_eq!(seen, Some((cls, proj)));
        let after = ee_sim::world::unit_class_upgrade::with_upgrade(upgrade, |u| u.levels).unwrap();
        assert_eq!(after[9], before[9] + 1);
        drop(ee_sim::world::unit_class_upgrade::remove_upgrade(upgrade));
        crate::sim_world::with_world_mut(|w| w.unit_classes_mut().clear());
        drop(table);
    }
}
