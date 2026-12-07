//! The events' statements that were EEEvent.cpp's last C++ host (`ee_scenariocpp_event`; the scenario/RTS lane,
//! round 2): each answered here on the Rust records and exports, or by the one C++ call that does the same work
//! elsewhere (a unit's sight, the button, media and sound tables, the UI's posts, the variant's factor, the class
//! host's behaviour and unit replacement, the upgrade's media slots, level copy and name). The arguments are
//! event.rs's (`a[0..4]`, pointers as integers, a float its bits in the low 32 bits).

// the C++ member names; c_long/c_ulong are 32 bits on Windows
#![allow(non_snake_case, non_upper_case_globals, clippy::unnecessary_cast)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::scenario::event::*;
use crate::units::upgrade_media::{
    EE_UNITS_MEDIA_ACKNOWLEDGE, EE_UNITS_MEDIA_BUTTON, EE_UNITS_MEDIA_CREATION, EE_UNITS_MEDIA_DEATH,
    EE_UNITS_MEDIA_MODEL, EE_UNITS_MEDIA_SELECTION,
};
use crate::world::view::{ClassView, WorldRead};

/// `gEventsEnabled` (ee/EEEvent.h; .data 0x4c5a84 = 1): the events run (EETechTree clears it while it changes the
/// tree: EEPlayer.cpp's `O::TkEventsEnabled`).
static EVENTS_ENABLED: AtomicBool = AtomicBool::new(true);

/// Read whether scenario events are enabled.
pub fn events_enabled() -> bool {
    EVENTS_ENABLED.load(Ordering::Relaxed)
}

/// Update whether scenario events are enabled.
pub fn set_events_enabled(enabled: bool) {
    EVENTS_ENABLED.store(enabled, Ordering::Relaxed);
}

/// The upgrade calls of `ee_units_upgrade_call` (EEUnitClass.cpp).
const UPGRADE_MEDIA_SET: i32 = 0;
const UPGRADE_COPY_LEVELS: i32 = 1;
const UPGRADE_SET_NAME: i32 = 2;

/// `UMFloatToLong(f(bits))`'s string (`EE_SCENARIO_EV_NAME_TEXT`, kept as the original's `sEvText`: a missing string
/// leaves the last one).
static EV_TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn f(bits: i64) -> f32 {
    f32::from_bits(bits as u32)
}

fn ptr(v: i64) -> *mut c_void {
    core::ptr::with_exposed_provenance_mut(v as usize)
}

/// Unit `u`'s `mComplexUnit` (0: none).
fn complex_of(u: i64) -> i64 {
    crate::scenario::world_views::read_world(|w| {
        crate::scenario::world_views::unit_id_in(w, u as u64)
            .and_then(|id| w.units().get(id))
            .map_or(0, |unit| w.units().handle_of_opt(unit.unit.mComplexUnit) as i64)
    })
}

/// `EEPlayerClassStats(player, class)`: the player's upgrade of class `class` (0 past the classes or without one).
fn class_stats(player: i64, class: i64) -> u64 {
    let count = crate::scenario::world_views::with_read(|t| ClassView::count(t)) as u32;
    if (class as u32) < count {
        crate::units::player_upgrades::at(player as u64, class as u32 as usize)
    } else {
        0
    }
}

/// The player's class setter `slot` (`EEPlayer::SetClass*`: the upgrade's media slot set, when it has one).
fn set_class_media(player: i64, class: i64, slot: usize, value: i64) -> i64 {
    let up = class_stats(player, class);
    if up != 0 {
        // SAFETY: `up` is a live upgrade record from `class_stats`
        unsafe {
            (crate::host::game().ee_units_upgrade_call)(
                UPGRADE_MEDIA_SET,
                core::ptr::with_exposed_provenance_mut(up as usize),
                slot as i32,
                ptr(value),
            );
        }
    }
    0
}

/// `gUserInterface->Post(message, p1)`.
fn ui_post(message: u32, p1: i64) {
    (crate::host::game().ee_screens_ui_post)(message, ptr(p1), core::ptr::null_mut());
}

/// The answer of event statement `op`, or None for an operation this host does not name (the C++ host answered 0).
///
/// # Safety
/// The handles in `a` are the operation's live objects (event.rs's contract), on the simulation thread.
pub fn event(op: u32, a: &[i64; 4]) -> Option<i64> {
    // SAFETY (every statement): the caller's contract
    unsafe {
        Some(match op {
            EE_SCENARIO_EV_EVENTS_ENABLED => events_enabled() as i64,
            EE_SCENARIO_EV_MAKE_AREA_EFFECTS => {
                use crate::units::cu_world::EE_UNITS_CU_DO_MAKE_AREA_EFFECTS;
                crate::units::cu_body::game::ee_units_cu_body(
                    EE_UNITS_CU_DO_MAKE_AREA_EFFECTS,
                    ptr(complex_of(a[0])),
                    0,
                    0,
                    0,
                );
                0
            }
            EE_SCENARIO_EV_SIGHT_OFF => {
                crate::units::unit_calls::shims::sight_off_here(ptr(a[0]) as usize);
                0
            }
            EE_SCENARIO_EV_SIGHT_ON => {
                crate::units::unit_calls::shims::sight_on_here(ptr(a[0]) as usize);
                0
            }
            EE_SCENARIO_EV_SET_FLIGHT => {
                // mComplexUnit->SetFlightTime(a1) (inline: the member set when it differs)
                crate::scenario::world_views::mutate_complex(a[0] as u64, |u| {
                    if u.complex.mFlightTime != a[1] as i32 {
                        u.complex.mFlightTime = a[1] as i32;
                    }
                });
                0
            }
            EE_SCENARIO_EV_SET_HIT_POINTS => {
                use crate::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS;
                crate::units::eu_body::game::ee_units_eu_body(
                    EE_UNITS_EU_DO_SET_HIT_POINTS,
                    ptr(a[0]),
                    a[1] as i32 as i64,
                    0,
                    0,
                );
                0
            }
            EE_SCENARIO_EV_NODE_SET_BUTTON => {
                (crate::host::game().ee_gamecpp_tech_node_set_button)(ptr(a[0]), a[1] as u32);
                0
            }
            EE_SCENARIO_EV_BUTTON => {
                // `EEButtonObject::Get(index)` (NULL past the table)
                let index = a[0] as u32 as u32 as usize;
                ee_data::db_tables::buttons().at(index) as i64
            }
            EE_SCENARIO_EV_SET_CLASS_BUTTON => set_class_media(a[0], a[1], EE_UNITS_MEDIA_BUTTON, a[2]),
            EE_SCENARIO_EV_SET_CLASS_MODEL => set_class_media(a[0], a[1], EE_UNITS_MEDIA_MODEL, a[2]),
            EE_SCENARIO_EV_SET_CREATION => set_class_media(a[0], a[1], EE_UNITS_MEDIA_CREATION, a[2]),
            EE_SCENARIO_EV_SET_DEATH => set_class_media(a[0], a[1], EE_UNITS_MEDIA_DEATH, a[2]),
            EE_SCENARIO_EV_SET_ACKNOWLEDGE => {
                let slot = (EE_UNITS_MEDIA_ACKNOWLEDGE as i32).wrapping_add(a[3] as i32);
                set_class_media(a[0], a[1], slot as usize, a[2])
            }
            EE_SCENARIO_EV_SET_SELECTION => {
                let slot = (EE_UNITS_MEDIA_SELECTION as i32).wrapping_add(a[3] as i32);
                set_class_media(a[0], a[1], slot as usize, a[2])
            }
            EE_SCENARIO_EV_GROUP_FIRST => {
                // mGroups[a1]->GetFirstUnit()
                let o = crate::world::player_fields::objects_of(a[0] as u64);
                let g = (*o).mGroups[a[1] as usize];
                crate::units::group_host::ee_units_group_unit(g.cast(), 0) as usize as i64
            }
            EE_SCENARIO_EV_UI_EXISTS => (!(*(crate::host::game().g_user_interface)()).is_null()) as i64,
            EE_SCENARIO_EV_POST_REFRESH_GROUP => {
                ui_post(0x435, a[0]);
                0
            }
            EE_SCENARIO_EV_POST_BACKGROUND => {
                ui_post(0x403, 0);
                0
            }
            // EEMedia::Get(a0) as an EEGraphicObject* (its first base: the same address)
            EE_SCENARIO_EV_MEDIA => (crate::host::game().ee_screenscpp_aec_media_at)(a[0] as u32 as u64) as i64,
            EE_SCENARIO_EV_UPGRADE_MODEL => {
                (*core::ptr::with_exposed_provenance::<crate::world::UnitClassUpgrade>(a[0] as usize)).model_handle()
                    as i64
            }
            EE_SCENARIO_EV_SWAP_GRAPHIC => {
                use crate::units::cu_life::EE_UNITS_CU_DO_SWAP_GRAPHIC;
                crate::units::cu_body::game::ee_units_cu_body(EE_UNITS_CU_DO_SWAP_GRAPHIC, ptr(a[0]), a[1], a[2], 0);
                0
            }
            // EESoundObject::Get(a0), its Play() (the effect run's same two statements)
            EE_SCENARIO_EV_SOUND => crate::world::game_hooks::scenario_world(
                core::ptr::null_mut(),
                crate::scenario::effect_text::EE_SCENARIO_WY_SOUND_OBJECT,
                a,
            )
            .unwrap_or_else(|| {
                (crate::host::game().ee_scenariocpp_world_y)(
                    crate::scenario::entry::EeScenarioYCtx::None,
                    crate::scenario::effect_text::EE_SCENARIO_WY_SOUND_OBJECT,
                    &[a[0], a[1], a[2], a[3], 0, 0],
                    None,
                )
            }),
            EE_SCENARIO_EV_PLAY => {
                if crate::world::game_hooks::scenario_world(
                    core::ptr::null_mut(),
                    crate::scenario::effect_text::EE_SCENARIO_WY_SOUND_PLAY,
                    a,
                )
                .is_none()
                {
                    (crate::host::game().ee_scenariocpp_world_y)(
                        crate::scenario::entry::EeScenarioYCtx::None,
                        crate::scenario::effect_text::EE_SCENARIO_WY_SOUND_PLAY,
                        &[a[0], a[1], a[2], a[3], 0, 0],
                        None,
                    );
                }
                0
            }
            EE_SCENARIO_EV_MAKE_OBSOLETE => {
                let t = crate::tech::tree_objects::player_tree(a[0] as usize);
                crate::tech::tree_objects::walk_tree(
                    t,
                    crate::tech::nodes::EeTechTreeOp::MakeObsolete,
                    a[1] as i32 as i32,
                    0,
                    0,
                );
                0
            }
            EE_SCENARIO_EV_SET_PREREQUISITE => {
                let t = crate::tech::tree_objects::player_tree(a[0] as usize);
                let op = crate::tech::nodes::EeTechTreeOp::SetPrerequisite;
                crate::tech::tree_objects::walk_tree(t, op, a[1] as i32 as i32, a[2] as i32 as i32, 0);
                0
            }
            EE_SCENARIO_EV_SET_CONTAINS => {
                crate::app::unit_sets::ee_unit_sets_contains(a[0] as u32 as usize, a[1] as u32 as u32) as i64
            }
            EE_SCENARIO_EV_UNIT_SET => crate::app::unit_sets::ee_unit_sets_get(a[0] as u32 as usize) as usize as i64,
            EE_SCENARIO_EV_COPY_LEVELS => {
                (crate::host::game().ee_units_upgrade_call)(UPGRADE_COPY_LEVELS, ptr(a[0]), 0, ptr(a[1]));
                0
            }
            EE_SCENARIO_EV_REPLACE_QUEUED => {
                use crate::units::uu_body::EE_UNITS_UB_DO_REPLACE_QUEUED_TECHNOLOGY as W;
                crate::units::uu_body::game::ee_units_ub_body(W, a[0] as u64, a[1] as u64, a[2] as i32 as i64, 0, 0);
                0
            }
            EE_SCENARIO_EV_MOVE_QUEUED => {
                crate::world::game_hooks::with_world_mut(|w| {
                    if let Some(p) = w.player_id_of_addr(a[0] as usize).and_then(|id| w.player_mut(id)) {
                        crate::units::player::ee_units_queued_op(&mut p.fields.mQueued, 1, a[1] as u32, a[2] as u32);
                    }
                });
                0
            }
            EE_SCENARIO_EV_REPLACE_UNIT => {
                // EEReplaceUnit(a0, a1, a2): the class host's statement
                use crate::units::ucb_gate::EE_UNITS_UCB_REPLACE_UNIT;
                let mut f = [0.0f32; 4];
                let null = core::ptr::null_mut();
                crate::units::uc_body::game::ee_units_uc_host(
                    EE_UNITS_UCB_REPLACE_UNIT,
                    null,
                    null,
                    a[0] as u64,
                    a[1] as u32 as i64,
                    a[2],
                    &mut f,
                )
            }
            EE_SCENARIO_EV_SET_BEHAVIOR => {
                // SetBehavior(GetClass()->mBehavior): the class host's statement on the unit and its class
                use crate::units::uc_create::EE_UNITS_UC_SET_BEHAVIOR;
                let class = crate::units::rec::unit_class_handle(a[0] as u64) as i64;
                let mut f = [0.0f32; 4];
                crate::units::uc_body::game::ee_units_uc_host(
                    EE_UNITS_UC_SET_BEHAVIOR,
                    ptr(class),
                    ptr(a[0]),
                    0,
                    0,
                    0,
                    &mut f,
                );
                0
            }
            EE_SCENARIO_EV_VARIANT_FACTOR => crate::scenario::world_route::ee_scenario_f32_bits((crate::host::game()
                .ee_screenscpp_civh_variant_factor)(
                a[0] as i32 as i64
            )),
            // the class lists (`new std::vector<EEUnitClass*>` .. `delete`): a Rust list
            EE_SCENARIO_EV_CLASSES_NEW => Box::into_raw(Box::<Vec<i64>>::default()) as usize as i64,
            EE_SCENARIO_EV_CLASSES_IN_SET => {
                // EEUnitClass::GetClassesInSet(a1, *a0): each class whose unit type the set holds (uc_anim.rs)
                let list = &mut *core::ptr::with_exposed_provenance_mut::<Vec<i64>>(a[0] as usize);
                list.clear();
                let t = WorldRead::begin();
                for i in 0..ClassView::count(&t) {
                    if let Some(k) = ClassView::by_index(&t, i) {
                        if crate::app::unit_sets::ee_unit_sets_contains(a[1] as u32 as usize, k.unit_type() as u32) {
                            list.push(k.handle() as i64);
                        }
                    }
                }
                0
            }
            EE_SCENARIO_EV_CLASSES_SIZE => {
                (&*core::ptr::with_exposed_provenance::<Vec<i64>>(a[0] as usize)).len() as i64
            }
            EE_SCENARIO_EV_CLASSES_AT => {
                (&*core::ptr::with_exposed_provenance::<Vec<i64>>(a[0] as usize))[a[1] as usize]
            }
            EE_SCENARIO_EV_CLASSES_FREE => {
                drop(Box::from_raw(core::ptr::with_exposed_provenance_mut::<Vec<i64>>(a[0] as usize)));
                0
            }
            // the upgrade's SetRange and SetMaxVelocity (the class attributes' same statements)
            EE_SCENARIO_EV_SET_RANGE => {
                set_range(a[0] as u64, crate::scenario::world_route::ee_scenario_bits_f32(a[1]));
                0
            }
            EE_SCENARIO_EV_SET_MAX_VELOCITY => {
                set_max_velocity(a[0] as u64, crate::scenario::world_route::ee_scenario_bits_f32(a[1]));
                0
            }
            EE_SCENARIO_EV_PATHFINDING => {
                // set a0's ForEach of the functor (player a1, terrain a2, enabled a3): every unit type in order
                let set = &*core::ptr::with_exposed_provenance::<crate::app::unit_sets::EeUnitSet>(a[0] as usize);
                let mut unit_type = crate::app::unit_sets::ee_unit_set_next(set, 0);
                while unit_type != 0
                    && pathfinding(&mut EeScenarioEvGame, a[1], a[2] as i32, a[3] != 0, unit_type as i32)
                {
                    unit_type = crate::app::unit_sets::ee_unit_set_next(set, unit_type);
                }
                0
            }
            EE_SCENARIO_EV_NAME_TEXT => {
                let id = ee_base::random::float_to_long(f(a[0])) as i32;
                if let Some(text) = ee_base::util::strings::resource_string_for_get(id as u16) {
                    let mut kept = EV_TEXT.lock().unwrap_or_else(|e| e.into_inner());
                    *kept = text;
                }
                0
            }
            EE_SCENARIO_EV_SET_NAME_TEXT => {
                let kept = EV_TEXT.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let mut name = ee_base::ustring::EeUWideStringObj::from_bytes(&kept);
                (crate::host::game().ee_units_upgrade_call)(
                    UPGRADE_SET_NAME,
                    ptr(a[0]),
                    0,
                    core::ptr::from_mut(&mut name).cast(),
                );
                name.free();
                0
            }
            // the load's file calls (FSFileSpec's virtual Open and GetLength: the tables are memory files)
            EE_SCENARIO_EV_FILE_OPEN => (crate::host::game().ee_screenscpp_civl_open)(a[0] as usize) as i64,
            EE_SCENARIO_EV_FILE_LENGTH_INTO => (crate::host::game().ee_screenscpp_civl_length)(
                a[0] as usize,
                core::ptr::with_exposed_provenance_mut(a[1] as usize),
            ) as i64,
            EE_SCENARIO_EV_EFFECTS_READ => {
                read(a[0], core::ptr::with_exposed_provenance_mut(a[1] as usize), a[2] as u32)
            }
            EE_SCENARIO_EV_READ_NAME => {
                let mut name = [0u8; 100];
                read(a[0], name.as_mut_ptr(), 100)
            }
            EE_SCENARIO_EV_READ_EFFECTS => {
                let e = &*core::ptr::with_exposed_provenance::<EeScenarioEvent>(a[1] as usize);
                read(a[0], e.mEffects.cast(), e.mNumEffects.wrapping_mul(4))
            }
            _ => return None,
        })
    }
}

/// File `file`'s `Read(char*, length, read)` (its virtual) into `out`: the status.
///
/// # Safety
/// `file` a live `FSFile`, `out` `length` bytes.
unsafe fn read(file: i64, out: *mut u8, length: u32) -> i64 {
    let n = length as usize;
    let mut buf = vec![0u8; n];
    let (status, got) = ee_base::fs::cppfile::CppFile(ptr(file)).read_text(&mut buf);
    // SAFETY: the caller's contract
    unsafe { core::ptr::copy_nonoverlapping(buf.as_ptr(), out, (got as usize).min(n)) };
    status as i64
}

/// `upgrade->SetRange(value)`: `ee_units_upgrade_set_range(upgrade, upgrade->mUnitClass,
/// upgrade->mUnitClass->mProjectileClass, value)` on the records (the class attribute's and the event's statement).
pub fn set_range(upgrade: u64, value: f32) {
    use crate::world::view::{ClassView, StatsView};
    // SAFETY: a live upgrade (the C++ statement's), its class and projectile class
    unsafe {
        let t = crate::world::view::WorldRead::begin();
        let Some(s) = StatsView::of(&t, upgrade) else { return };
        let Some(class) = s.class() else { return };
        let own = class.fields().get();
        let projectile = ClassView::of(&t, class.projectile_class_handle());
        crate::units::improve::ee_units_upgrade_set_range(
            &mut *s.fields().ptr().cast_mut(),
            own,
            projectile.map(|k| k.fields().get()),
            value,
        );
    }
}

/// `upgrade->SetMaxVelocity(value)`: `ee_units_upgrade_set_max_velocity(upgrade, upgrade->mUnitClass, value)`.
pub fn set_max_velocity(upgrade: u64, value: f32) {
    use crate::world::view::StatsView;
    // SAFETY: a live upgrade (the C++ statement's) and its class
    unsafe {
        let t = crate::world::view::WorldRead::begin();
        let Some(s) = StatsView::of(&t, upgrade) else { return };
        let Some(class) = s.class() else { return };
        crate::units::stats::ee_units_upgrade_set_max_velocity(
            &mut *s.fields().ptr().cast_mut(),
            class.fields().get(),
            value,
        );
    }
}
