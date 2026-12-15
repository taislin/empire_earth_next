//! Connect the editor load thread to the game world and dispatch owned localization jobs.

use core::ffi::c_void;

use crate::screens::editor_selt::*;

/// `kFPPrecision53` (`_PC_53`).
const FP_PRECISION53: u32 = 0x10000;

/// Acquires [`crate::gamecpp::world_write_lock`] when the calling thread holds no [`crate::sim_world`] guard yet.
pub(crate) struct WorldWriteIfUnlocked {
    acquired: bool,
}

impl WorldWriteIfUnlocked {
    pub(crate) fn acquire() -> Self {
        if crate::sim_world::is_locked_on_current_thread() {
            Self { acquired: false }
        } else {
            crate::gamecpp::world_write_lock(true);
            Self { acquired: true }
        }
    }
}

impl Drop for WorldWriteIfUnlocked {
    fn drop(&mut self) {
        if self.acquired {
            crate::gamecpp::world_write_lock(false);
        }
    }
}

/// Dispatch one synchronous operation while its borrowed inputs and outputs are live.
fn statement(
    owner: Option<&crate::sim_world::WorldCell>,
    op: u32,
    p: [usize; 2],
    a: [i64; 2],
    transfer: Transfer<'_>,
) -> i64 {
    use ee_base::util::fp;
    match op {
        EE_SCREENS_SELTX_TERRAIN => {
            let Transfer::Terrain(media) = transfer else { return 0 };
            let Some((terrain, name_id, classes)) = crate::gamecpp::db_media::editor_terrain_media(a[0] as i32) else {
                return 0;
            };
            *media = TerrainMedia { name_id, classes };
            terrain as i64
        }
        EE_SCREENS_SELTX_CLASS => {
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            let project = |class: ee_sim::world::view::ClassView<'_>| PlacementClass {
                name_id: class.fields().get().mNameStringID as i64,
                unit_type: class.unit_type() as i64,
                land_building: is_land_building(class.category() as u32),
            };
            let found = match owner.or_else(|| super::editor_form_ffi::editor_owner(0)) {
                Some(owner) => crate::gamecpp::records::with_class_at_in(owner, a[0] as usize, project),
                None => crate::gamecpp::records::with_class_at(a[0] as usize, project),
            };
            let present = found.is_some();
            if let (Some(info), Transfer::Class(out)) = (found, transfer) {
                *out = info;
            }
            i64::from(present)
        }
        EE_SCREENS_SELTX_R_FP_IS53 => (fp::ee_util_fp_precision() == FP_PRECISION53) as i64,
        EE_SCREENS_SELTX_R_FP_SET53 => {
            fp::ee_util_fp_set_precision(FP_PRECISION53);
            0
        }
        EE_SCREENS_SELTX_R_FP_ROUNDING => fp::ee_util_fp_rounding() as i64,
        EE_SCREENS_SELTX_R_FP_ROUND0 => {
            fp::ee_util_fp_set_rounding(0);
            0
        }
        EE_SCREENS_SELTX_RELEASE_EVENT => {
            crate::screens::game_event::release(p[1]);
            0
        }
        // a loaded object's release (UReferenceCounter's: Rust's)
        EE_SCREENS_SELTX_DEREFERENCE => {
            crate::gamecpp::game_actions_cpp_host::release(p[1]);
            0
        }
        EE_SCREENS_SELTX_MAP_EXISTS => {
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            !crate::gamecpp::records::g_rts().mMap.is_null() as i64
        }
        EE_SCREENS_SELTX_R_SLEEP => {
            ee_base::plat_core::time::PlatSleep(1);
            0
        }
        EE_SCREENS_SELTX_R_EDIT_TEXT => {
            let Transfer::Output(out) = transfer else { return 0 };
            *out = super::editor_instructions_ffi::draft(p[0]).localization.clone();
            out.len() as i64
        }
        EE_SCREENS_SELTX_LOCALIZATION => {
            use super::dialog::request::{Answer, Request};
            let Transfer::Localization(job, prompt) = transfer else { return 0 };
            if let Some(text) = prompt {
                let request = Request::new(text.to_vec(), [Some(Answer::Localization(job)), None]);
                super::dialog_inputs_ffi::show(super::dialog::EE_SCREENS_DIALOG_QUESTION, request, false);
            } else {
                post_localization(job);
            }
            0
        }
        EE_SCREENS_SELTX_TEXT_VERSION => EE_SCREENS_SELT_TEXT_VERSION,
        // player p1's mTechnologies->Get(a0)->LoadMedia(p1) / UnloadMedia(p1) (the tree is Rust's: tech_tree objects.rs)
        EE_SCREENS_SELTX_TECH_LOAD_MEDIA | EE_SCREENS_SELTX_TECH_UNLOAD_MEDIA => {
            use crate::tech_tree::objects::{ee_gamecpp_tech_obj_media, get, player_tree};
            let _world = WorldWriteIfUnlocked::acquire();
            let node = get(player_tree(p[1]), a[0] as u32 as i32).expect("the tree's tech node");
            ee_gamecpp_tech_obj_media(node, p[1] as *mut c_void, op == EE_SCREENS_SELTX_TECH_LOAD_MEDIA);
            0
        }
        // the manager's import errors (its Rust record): their count, error a0 into p2's a3 bytes
        EE_SCREENS_SELTX_ERROR_COUNT | EE_SCREENS_SELTX_ERROR => {
            use crate::screens::editor_world::current_manager;
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            let mid = current_manager().expect("live manager");
            ee_sim::scenario::store::with_manager(mid, |mgr| {
                let errors = &mgr.data.mImportErrors;
                if op == EE_SCREENS_SELTX_ERROR_COUNT {
                    return errors.items.len() as i64;
                }
                let Transfer::Output(out) = transfer else { return 0 };
                if let Some(error) = errors.items.get(a[0] as usize) {
                    *out = error.bytes_vec();
                }
                out.len() as i64
            })
            .unwrap_or(0)
        }
        // the spec p1's file name against the manager's export file name (`UWideString(GetFile())`), or stored there
        EE_SCREENS_SELTX_NAME_CHANGED | EE_SCREENS_SELTX_SET_EXPORT_NAME => {
            use crate::screens::editor_world::current_manager;
            let _world = WorldWriteIfUnlocked::acquire();
            let spec = ee_base::fs::CppFile(p[1] as *mut c_void);
            let file = spec.file_name_bytes();
            let mid = current_manager().expect("live manager");
            ee_sim::scenario::store::with_manager_mut(mid, |mgr| {
                let name = &mut mgr.data.mExportFileName;
                if op == EE_SCREENS_SELTX_NAME_CHANGED {
                    i64::from(file != name.bytes_vec().as_slice())
                } else {
                    name.assign_bytes(file);
                    0
                }
            })
            .unwrap_or(0)
        }
        EE_SCREENS_SELTX_WRITE_HEADER => {
            crate::screens::editor_more_direct::seltx(op, p, [EE_SCREENS_SELT_TEXT_VERSION, a[1]], transfer)
                .unwrap_or(0)
        }
        _ => world(op, p, a).or_else(|| crate::screens::editor_more_direct::seltx(op, p, a, transfer)).unwrap_or(0),
    }
}

/// The statements on the world, its players and the user interface (were `ee_screenscpp_seltx` cases: each the call
/// the C++ made, on the Rust object it forwarded to); None for the C++'s.
fn world(op: u32, p: [usize; 2], a: [i64; 2]) -> Option<i64> {
    use crate::gamecpp::{h, records, O};
    let player = p[1] as *mut c_void;
    use crate::screens::ui_objects::{self, UiSignal};
    let mesh = || crate::gamecpp::rast::render_terrain_of_mut(records::g_rts().mMap as usize);
    match op {
        EE_SCREENS_SELTX_LEAVE_EDITOR => UiSignal::CloseEditor.post(),
        EE_SCREENS_SELTX_START_TEST => UiSignal::SaveAndTest.post(),
        EE_SCREENS_SELTX_START_TEST2 => UiSignal::TestScenario.post(),
        EE_SCREENS_SELTX_POST_EVENT => {
            ui_objects::ui_post_event(p[1]);
        }
        EE_SCREENS_SELTX_SHOW_LOADED => {
            ui_objects::ui_post_with(0x40c, || {
                crate::gamecpp::game_actions_cpp_host::retain(p[1]);
                player
            });
        }
        EE_SCREENS_SELTX_READ_LOCK => crate::screens::input_direct::world_read_lock(),
        EE_SCREENS_SELTX_READ_UNLOCK => crate::screens::input_direct::world_read_unlock(),
        EE_SCREENS_SELTX_WRITE_LOCK => crate::screens::input_direct::world_write_lock(),
        EE_SCREENS_SELTX_WRITE_UNLOCK => crate::screens::input_direct::world_write_unlock(),
        EE_SCREENS_SELTX_PLAYER => {
            let _world = crate::gamecpp::WorldReadGuard::acquire();
            return Some(records::g_player(a[0] as usize) as i64);
        }
        EE_SCREENS_SELTX_LOAD_ALL_MEDIA => {
            let _world = WorldWriteIfUnlocked::acquire();
            ee_sim::units::player_rest::load_all_class_media(
                &mut ee_sim::units::player_rest::game::Game,
                player as u64,
            );
        }
        EE_SCREENS_SELTX_UNLOAD_ALL_MEDIA => {
            let _world = WorldWriteIfUnlocked::acquire();
            ee_sim::units::player_rest::unload_all_class_media(
                &mut ee_sim::units::player_rest::game::Game,
                player as u64,
            );
        }
        EE_SCREENS_SELTX_RELOAD_TECH => {
            let _world = WorldWriteIfUnlocked::acquire();
            let reload = ee_sim::units::player_rest::TechTreeReload::prepare(player as u64);
            crate::civilization::refresh_purchased(player as u64);
            reload.restore(a[0] != 0);
        }
        EE_SCREENS_SELTX_TERRAIN_LOAD => {
            let _world = WorldWriteIfUnlocked::acquire();
            crate::gamecpp::db_media::ee_gamecpp_db_terrain_mesh(player, mesh(), true);
        }
        EE_SCREENS_SELTX_TERRAIN_UNLOAD => {
            let _world = WorldWriteIfUnlocked::acquire();
            crate::gamecpp::db_media::ee_gamecpp_db_terrain_mesh(player, mesh(), false);
        }
        EE_SCREENS_SELTX_LOAD_CLASS_BUTTONS => {
            let _world = WorldWriteIfUnlocked::acquire();
            h(O::PlLoadButtons, p[1] as _, &[a[0] as i32 as i64]);
        }
        EE_SCREENS_SELTX_UNLOAD_CLASS_MEDIA => {
            let _world = WorldWriteIfUnlocked::acquire();
            h(O::PlUnloadClassMedia, p[1] as _, &[a[0] as i32 as i64]);
        }
        EE_SCREENS_SELTX_UNLOAD_CLASS_BUTTONS => {
            let _world = WorldWriteIfUnlocked::acquire();
            h(O::PlUnloadClassButtons, p[1] as _, &[a[0] as i32 as i64]);
        }
        EE_SCREENS_SELTX_ADD_PENDING => {
            let _world = WorldWriteIfUnlocked::acquire();
            h(O::PlAddPendingUnits, p[1] as _, &[0, 0]);
        }
        EE_SCREENS_SELTX_REMOVE_KILLED => {
            let _world = WorldWriteIfUnlocked::acquire();
            ee_sim::units::player_roster::remove_killed_units(player as u64);
        }
        EE_SCREENS_SELTX_RELEASE_PENDING => {
            let _world = WorldWriteIfUnlocked::acquire();
            ee_sim::units::player_units::release_pending_units(player as u64);
        }
        EE_SCREENS_SELTX_EXPORT_TEXT | EE_SCREENS_SELTX_IMPORT_TEXT => {
            let _world = WorldWriteIfUnlocked::acquire();
            let spec = ee_base::fs::CppFile(p[1] as *mut c_void);
            let export = op == EE_SCREENS_SELTX_EXPORT_TEXT;
            return Some(crate::sim_world::WorldScope::with_current(|scope| {
                ee_sim::scenario::entry::transfer_text::<crate::gamecpp::scenario_text::Language>(
                    scope.view(),
                    None,
                    spec,
                    export,
                    if export { 0 } else { a[0] as u32 },
                    !export && a[1] != 0,
                )
            }) as i64);
        }
        EE_SCREENS_SELTX_REFRESH_GROUP | EE_SCREENS_SELTX_RESUME_GROUP => {
            use crate::screens::editor_form::{EE_SCREENS_SEFM_RESUME_GROUP, EE_SCREENS_SEFM_STORE_GROUP};
            let what = if op == EE_SCREENS_SELTX_REFRESH_GROUP {
                EE_SCREENS_SEFM_STORE_GROUP
            } else {
                EE_SCREENS_SEFM_RESUME_GROUP
            };
            crate::screens::editor_calls::sefm_call(what, 0, 0, None);
        }
        // a new spec, its volume the startup volume, its directory the scenarios'
        EE_SCREENS_SELTX_SPEC_NEW => return Some(h(O::FileSpecNew, 0, &[])),
        EE_SCREENS_SELTX_SPEC_VOLUME => {
            h(O::FileSpecSetVolumeStartup, p[1] as _, &[]);
        }
        EE_SCREENS_SELTX_SPEC_DIRECTORY => {
            h(O::FileSpecSetStartupData, p[1] as _, &[0]);
        }
        _ => return None,
    }
    Some(0)
}

/// Post exactly once, either directly for a new file or on confirmation.
pub(crate) fn post_localization(job: Localization) {
    use super::editor_whole::{SewAction, SewActionRef, SewKind};
    let action =
        crate::gamecpp::game_actions_cpp_host::ga_new_with(super::game_actions::EE_SCREENS_GA_EDITOR_WHOLE, |owner| {
            let sew = SewAction { owner: owner.data.owner, kind: SewKind::Text(job) };
            owner.mAction = Some(SewActionRef::from_action(sew));
        });
    super::actions_ffi::ee_screens_actions_post(action);
    crate::gamecpp::game_actions_cpp_host::release(action);
}

pub(crate) fn run_worker(
    inbox: queue::Inbox,
    owner: &'static crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
) {
    main(
        &mut |op, p, a, transfer| {
            if op == EE_SCREENS_SELTX_FLUSH_PLACEMENTS {
                let _world = WorldWriteIfUnlocked::acquire();
                ee_sim::units::placement::flush_in(owner);
                0
            } else if op == EE_SCREENS_SELTX_GHOST {
                let _world = crate::screens::editor_selt_ffi::WorldWriteIfUnlocked::acquire();
                let rot = if a[1] != 0 {
                    let group = super::editor_form_ffi::active_handle(
                        crate::screens::editor_form::EE_SCREENS_SEFM_GROUP
                            + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS as u32,
                    );
                    crate::screens::editor_unit_ffi::ee_screens_seun_angle(group)
                } else {
                    0.0
                };
                ee_sim::units::ghost_make::create(
                    &mut crate::gamecpp::ghost_preview::footprint(owner, &session.ghost_units),
                    a[0],
                    p[1] as u64,
                    rot,
                    false,
                );
                0
            } else {
                statement(Some(owner), op, p, a, transfer)
            }
        },
        inbox,
    );
}

pub(crate) fn discard_post(thread: usize, item: queue::Command) {
    discard(&mut |op, p, a, t| statement(None, op, p, a, t), thread, item);
}

pub(crate) fn run_localization(job: &Localization) {
    job.run(&mut |op, p, a, t| statement(None, op, p, a, t));
}

pub(crate) fn import_localization(form: usize) {
    import_event(&mut |op, p, a, t| statement(None, op, p, a, t), form);
}

pub(crate) fn export_localization(form: usize) {
    export_event(&mut |op, p, a, t| statement(None, op, p, a, t), form);
}
