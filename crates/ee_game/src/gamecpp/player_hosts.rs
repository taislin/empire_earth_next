//! The player's C++ hosts in Rust (player/tech round 13: were EEPlayer.cpp's): the event list's world
//! (`ee_plcpp_events_host`: the sight's mesh reference, the mini map's cells and ping, the alert sounds, the chat
//! text). The ee_sim callers keep their symbols; the C++ that is left is reached through the gamecpp ops.

#[cfg(not(test))]
pub use game::*;
#[cfg(not(test))]
pub use hosts::*;

// the tests' stand-ins of the calls world.rs makes
#[cfg(test)]
pub fn player_save(_: crate::gamecpp::P, _: u32, _: u32, _: crate::gamecpp::P) -> i32 {
    0
}
#[cfg(test)]
pub fn player_load(_: crate::gamecpp::P, _: u32, _: u32, _: crate::gamecpp::P) -> i32 {
    0
}
#[cfg(test)]
pub fn share_bonus(_: bool) {}
#[cfg(test)]
pub fn player_update(_: crate::gamecpp::P, _: u32) {}

#[cfg(not(test))]
mod game {
    use crate::gamecpp::P;
    use ee_sim::units::player_events::{EeUnitsPlayerEvent, EeUnitsPlayerEventList};
    use ee_sim::units::player_events::{EE_UNITS_EVENTS_PLAYING, EE_UNITS_EVENTS_STOP_PING, EE_UNITS_EVENTS_TEXT};
    use ee_sim::units::player_events_split::*;

    use ee_audio::sound::managerobj::{ee_sound_manager_node_is_playing, ee_sound_manager_play_node};
    use ee_audio::sound::objects::{ee_sound_node_dereference, ee_sound_node_reference};

    /// The alert sounds (the event's kind - 1): kSoundUnderAttack, kSoundGarrison, kSoundFlare, 0x7d0, 0x7d0.
    const EVENT_SOUNDS: [u32; 5] = [397, 134, 8, 0x7d0, 0x7d0];

    pub(super) fn sound_manager() -> usize {
        crate::gamecpp::globals::get!(gSoundManager) as usize
    }

    /// An `EESoundObject`'s `GetSampleID()`.
    pub(super) fn sample_id(sound: P) -> u32 {
        // SAFETY: a live sound object's member at the world layout's offset
        crate::preload_media::sound_sample_id(sound)
    }

    /// The event list's world, one statement an operation (were EEPlayer.cpp's; the compound ones are
    /// player_events_split.rs').
    pub fn ee_plcpp_events_host(l: &mut EeUnitsPlayerEventList, _player: u64, op: i32, ev: &EeUnitsPlayerEvent) -> i32 {
        let sound_at = |l: &EeUnitsPlayerEventList| l.mSounds[(ev.kind - 1) as usize].raw();
        {
            match op {
                EE_UNITS_EVENTS_PLAYING => {
                    return (!l.mSound.is_null() && ee_sound_manager_node_is_playing(sound_manager(), l.mSound.raw()))
                        as i32
                }
                EE_UNITS_EVENTS_TEXT => {
                    if ev.text != -1 {
                        let text = crate::screens::hud_direct::resource_string(ev.text as i64).unwrap_or(b"");
                        crate::gamecpp::wstr::add_chat_text(text);
                    }
                }
                EE_UNITS_EVENTS_STOP_PING => {
                    crate::rts::minimap::with_map_mut(|map| map.mB12185 = false);
                }
                EE_UNITS_EVENTS_X_CELL_ON => crate::gamecpp::minimap::count_cell(ev.x, ev.y, true),
                EE_UNITS_EVENTS_X_CELL_OFF => crate::gamecpp::minimap::count_cell(ev.x, ev.y, false),
                EE_UNITS_EVENTS_X_TILE_ON => crate::gamecpp::rast::terrain_of_mut(crate::gamecpp::map::world_map())
                    .reference_tile(ev.x as _, ev.y as _),
                EE_UNITS_EVENTS_X_TILE_OFF => crate::gamecpp::rast::terrain_of_mut(crate::gamecpp::map::world_map())
                    .dereference_tile(ev.x as _, ev.y as _),
                EE_UNITS_EVENTS_X_PLAY => {
                    l.mPlayed = ee_sim::units::player_events::EventSoundInstHandle::from_raw(
                        ee_sound_manager_play_node(sound_manager(), sample_id(sound_at(l)), 1.0, 0.0, 1.0, false),
                    )
                }
                EE_UNITS_EVENTS_X_CURRENT_RELEASE => ee_sound_node_dereference(l.mSound.raw()),
                EE_UNITS_EVENTS_X_PLAYED_REFERENCE => ee_sound_node_reference(l.mPlayed.raw()),
                EE_UNITS_EVENTS_X_PING_X => {
                    crate::rts::minimap::with_map_mut(|map| map.mU1216C.x = ev.source_x as f32);
                }
                EE_UNITS_EVENTS_X_PING_Y => {
                    crate::rts::minimap::with_map_mut(|map| map.mU1216C.y = ev.source_y as f32);
                }
                EE_UNITS_EVENTS_X_PING_ON => {
                    crate::rts::minimap::with_map_mut(|map| map.mB12185 = true);
                }
                EE_UNITS_EVENTS_X_SOUND_GET => {
                    l.mSounds[(ev.kind - 1) as usize] = ee_sim::world::unit_class_fields::SoundObjectHandle::from_raw(
                        crate::preload_media::sound_get(EVENT_SOUNDS[(ev.kind - 1) as usize] as _),
                    )
                }
                EE_UNITS_EVENTS_X_SOUND_LOAD => {
                    crate::preload_media::sound_load_media(sound_at(l));
                }
                EE_UNITS_EVENTS_X_SOUND_UNLOAD => {
                    crate::preload_media::sound_unload_media(sound_at(l));
                }
                _ => {}
            }
        }
        0
    }
}

/// The other hosts (player/tech round 13: were EEPlayer.cpp's): the player's (`ee_plcpp_host`), its bodies'
/// (`ee_units_player_body_host`), the computer player's and the herds' (`ee_cp_player_host`, `ee_cp_animal_host`),
/// the player's load and save with their units, and the share bonus. A C++ callee is one gamecpp op.
#[cfg(not(test))]
pub(crate) mod hosts {
    use crate::gamecpp::{pa, records, P};
    use ee_base::math::types::GeTransformation;
    use ee_sim::cp::place_game::{EeCpPlaceCtx, EeCpPlaceIo};
    use ee_sim::cp::player_game::{
        EE_CP_PLAYER_BASE_LOAD, EE_CP_PLAYER_BASE_SAVE, EE_CP_PLAYER_DEFER_RESTORE, EE_CP_PLAYER_EXPLORE_UNSEEN,
        EE_CP_PLAYER_SPACE_MAP,
    };
    use ee_sim::units::player::{with_player, with_player_mut};
    use ee_sim::units::player::{EeUnitsPlayerIo, EE_UNITS_PLAYER_UPDATE_JIT};
    use ee_sim::units::player_body::*;
    use ee_sim::units::player_rest::*;
    use ee_sim::units::player_save::*;
    use ee_sim::units::player_save_split::*;
    use ee_sim::units::player_split::*;
    use ee_sim::units::player_split_more::*;
    use ee_sim::units::player_units::*;
    use std::ffi::c_void;

    /// cbindgen:ignore
    mod sys {
        pub(crate) use crate::gamecpp::unit_class_host::upgrade_call as ee_units_upgrade_call;
        pub(crate) use ee_sim::units::save_prim::game::ee_units_save_primitive;
        pub(crate) use ee_sim::units::tile_sight_host::ee_units_tile_sight_map;
        pub(crate) use ee_sim::units::u12a_small::game::ee_units_cu_tiny;
        pub(crate) use ee_sim::units::uc_create::game::ee_units_uc_create_at;
        pub(crate) use ee_sim::units::unit_calls::game::ee_units_unit_call;

        pub(crate) use ee_sim::units::unit_file::ee_units_unit_file;
    }
    use sys::*;

    /// `ee_units_upgrade_call`'s operations (EEUnitClass.cpp).
    use crate::gamecpp::unit_class_host::{load_upgrade, save_upgrade};
    const UPGRADE_NEW: i32 = 5;
    const UPGRADE_DELETE: i32 = 6;
    const UPGRADE_CHANGE_LEVEL: i32 = 7;
    /// `kSightExploreUnseen` (ee/EESightCapture.h).
    const SIGHT_EXPLORE_UNSEEN: u32 = 16;
    /// `kSoundSlavery`, `kCivPowerCamouflage`.
    const SOUND_SLAVERY: u32 = 1058;
    const CIV_POWER_CAMOUFLAGE: i32 = 0x31;
    use ee_sim::units::u12a_small::EE_UNITS_CU_T_DO_CREATE;
    use ee_sim::units::unit_calls::{EE_UNITS_VC_CLEAR, EE_UNITS_VC_REPAIR_POINTERS};

    fn ptr(p: P) -> *mut c_void {
        p as *mut c_void
    }

    /// The player's upgrade of class `k` (`mUnitClassUpgrades[k]`).
    fn upgrade(p: P, k: usize) -> P {
        with_player(p as u64, |pl| pl.objects.upgrades.get(k).copied()).flatten().unwrap_or(0) as P
    }

    /// `gWorld.mMap->mTerrainMesh`'s terrain.
    fn terrain<'a>() -> &'a mut ee_sim::terrain::TerrainField {
        crate::gamecpp::rast::terrain_of_mut(crate::gamecpp::map::world_map())
    }

    /// `gWorld.mMap->mTerrainMesh.GetIsSpaceMap()`.
    fn space_map() -> bool {
        terrain().is_space_map()
    }

    fn player_id(p: P) -> u32 {
        with_player(p as u64, |pl| pl.rts.mPlayerID).expect("live player")
    }

    // ---- the tick

    /// `EEPlayer::UpdatePlayer` (the physics tick's; `game_time` the physics' game time): the PLST capture (TEST
    /// ONLY), then the Rust body (ee_units player_tick.rs).
    pub fn player_update(p: P, game_time: u32) {
        ee_sim::app::player_capture::capture_player_state(p as u64, game_time);
        ee_sim::units::player_tick::ee_units_player_update(p as u64);
    }

    // ---- the share bonus

    /// EEWorld::ApplyShareBonus (`remove` false) and RemoveShareBonus over every player's records (ee_units
    /// player_units.rs; was EEPlayer.cpp's EEPlayerShareBonus).
    pub fn share_bonus(remove: bool) {
        let n = crate::gamecpp::map::num_players() as usize;
        if n == 0 {
            return;
        }
        let e = ee_data::tables::ee_data_world_entry(
            ee_data::world_constants::EEWorldConstant::kWorldWonderPopulationBonus as u32,
        );
        let limit = records::g_rts().mPlayerPopulationLimit;
        crate::sim_world::with_world_mut(|world| {
            ee_sim::units::player_units::apply_share_bonus(world, n, remove, e.mFloatValue, e.mFloatValue2, limit);
        });
    }

    // ---- the player's host (ee_units player.rs: the economy, the units, the compound operations)

    /// The player's host (ee_units_player_set_host's; the economy's and the unit bookkeeping's world).
    pub fn ee_plcpp_host(player: ee_sim::units::player::PlayerHostCtx, op: i32, io: &mut EeUnitsPlayerIo) -> i64 {
        let p = player.0;
        let a = io.i;
        match op {
            EE_UNITS_PLAYER_UPDATE_JIT => {
                crate::screens::ui_objects::UiSignal::RefreshGroup.post();
            }
            EE_UNITS_PLAYER_STATE => {
                let w = records::g_fields();
                return w.mLoadingSavedGame as i64
                    | (w.mGameScreenActive as i64) << 1
                    | (w.mClearing as i64) << 2
                    | (ee_base::util::system::ee_util_shutdown_in_progress() as i64) << 3
                    | (w.mVictoryEnabled as i64) << 4
                    | ((crate::gamecpp::globals::get!(gUserInterface) as usize != 0) as i64) << 5;
            }
            EE_UNITS_PLAYER_FOUNDATION => return i64::from(crate::gamecpp::is_foundation(a[0] as P)),
            EE_UNITS_PLAYER_UPGRADE_HIT_POINTS => {
                let up = upgrade(p, a[0] as usize);
                let kind = records::stats_links(up).mUnitClass.map_or(0, |id| i64::from(id.raw()));
                crate::gamecpp::app_direct::upgrade_hit_points(up, kind, io.f[0], p);
            }
            EE_UNITS_PLAYER_CHANGE_LEVEL => {
                ee_units_upgrade_call(
                    UPGRADE_CHANGE_LEVEL,
                    [upgrade(p, a[0] as usize) as u64, a[2] as i32 as isize as usize as u64],
                    a[1] as i32,
                );
            }
            EE_UNITS_PLAYER_SLAVERY_SOUND => {
                let sound = crate::preload_media::sound_get(SOUND_SLAVERY);
                ee_audio::sound::managerobj::ee_sound_manager_play(
                    super::game::sound_manager(),
                    super::game::sample_id(sound),
                    1.0,
                    0.0,
                    1.0,
                    false,
                );
            }
            EE_UNITS_PLAYER_X_SHARE_REMOVE => share_bonus(true),
            EE_UNITS_PLAYER_X_SHARE_APPLY => share_bonus(false),
            EE_UNITS_PLAYER_X_MINIMAP => return i64::from(crate::rts::minimap::installed()),
            EE_UNITS_PLAYER_X_MINIMAP_REDRAW => crate::gamecpp::minimap::ee_gamecpp_minimap_redraw(),
            EE_UNITS_PLAYER_X_VARIANT_FACTOR => io.f[0] = crate::gamecpp::app_direct::variant_factor(a[0]),
            _ => {}
        }
        0
    }

    // ---- the bodies' host (ee_units player_body.rs, player_rest.rs)

    /// cbindgen:ignore
    /// The C++ of EEPlayer's Rust bodies (EE_UNITS_PLAYER_BODY_*): `a` an object or index, `b`, `c` values, `swaps`
    /// UnitsSwapped's vector.
    ///
    /// # Safety
    /// `player` is a live player; the objects are the bodies' live ones.
    pub fn ee_units_player_body_host(op: i32, player: u64, a: u64, b: i64, c: i64, swaps: u64) -> i64 {
        let p = player as P;
        let ua = a as P;
        // SAFETY (every arm): the caller's contract
        unsafe {
            match op {
                EE_UNITS_PLAYER_BODY_EXECUTE => crate::lle::nemsg::execute(ua),
                EE_UNITS_PLAYER_BODY_ATC_REPLACE => {
                    // the physics' swaps (physics.rs: the (old, new) pairs and their count, game core round 27)
                    let list = &*(swaps as usize as *const crate::physics::EePhysicsSwapList);
                    let atc = with_player(player, |pl| pl.objects.mAirTraffic[b as usize]).flatten();
                    let swaps = if list.len == 0 || list.data.is_null() {
                        &[]
                    } else {
                        std::slice::from_raw_parts(
                            list.data.cast::<(ee_sim::units::atc::Unit, ee_sim::units::atc::Unit)>(),
                            list.len,
                        )
                    };
                    if let Some(atc) = atc {
                        ee_sim::units::atc::ee_units_atc_replace(atc, swaps);
                    }
                }
                EE_UNITS_PLAYER_BODY_UPGRADE_NEW => {
                    let class = records::uc_at(b as usize);
                    let upgrade = if class != 0 { ee_units_upgrade_call(UPGRADE_NEW, [0, class as u64], 0) } else { 0 };
                    with_player_mut(player, |pl| pl.objects.upgrades[b as usize] = upgrade).expect("live player");
                }
                EE_UNITS_PLAYER_BODY_UPGRADE_DELETE => {
                    let up = upgrade(p, b as usize);
                    if up != 0 {
                        ee_units_upgrade_call(UPGRADE_DELETE, [up as u64, 0], 0);
                    }
                }
                // the control's id crosses the body's integer answer (`EE_UNITS_PLAYER_BODY_ATC_SET` decodes it)
                EE_UNITS_PLAYER_BODY_ATC_NEW => return ee_sim::units::atc::ee_units_atc_new_game().to_raw() as i64,
                EE_UNITS_PLAYER_BODY_EFFECT => {
                    let eff = ee_render::gfx::geffect_table::ee_gfx_geffect_get(b as u32) as usize;
                    return if eff == 0 {
                        0
                    } else {
                        (eff + core::mem::offset_of!(crate::preload_media::EeGameGraphicEffect, media_kind)) as i64
                    };
                }
                EE_UNITS_PLAYER_BODY_MEDIA_LOAD => {
                    crate::preload_media::media_load_inner(ua, true);
                }
                EE_UNITS_PLAYER_BODY_MEDIA_UNLOAD => {
                    crate::preload_media::media_load_inner(ua, false);
                }
                EE_UNITS_PLAYER_BODY_NEW_PATROL_GOAL => {
                    return ee_sim::units::goal_calls::ee_units_goal_new_io(
                        9,
                        true,
                        ee_sim::units::rust_goal::EE_UNITS_GOAL_NEW_PATROL,
                        b as u64,
                        ua as u64,
                        None,
                    ) as usize as i64;
                }
                EE_UNITS_PLAYER_BODY_HOT_KEY_REMOVE => {
                    crate::screens::hud_shortcuts::live::dock(None);
                }
                EE_UNITS_PLAYER_BODY_NOT_SPACE => return !space_map() as i64,
                EE_UNITS_PLAYER_BODY_HOT_KEY_ADD => {
                    crate::screens::hud_shortcuts::live::dock(Some(b as i32));
                }
                EE_UNITS_PLAYER_BODY_CAMOUFLAGE_SET => {
                    let Some(power) = ee_sim::tech::civ::ee_tech_civ_power_record(CIV_POWER_CAMOUFLAGE) else {
                        return 0;
                    };
                    return ee_sim::app::unit_sets::set_handle(power.mUnitSet as u32 as usize) as i64;
                }
                EE_UNITS_PLAYER_BODY_TILE_VISIBILITY => {
                    let t = crate::gamecpp::map::map_tile(crate::gamecpp::map::world_map(), b, c);
                    let v = crate::gamecpp::map::tile_visibility(t, player_id(p) as usize);
                    terrain().set_tile_reference_count(b as u32, c as u32, v as u16);
                }
                EE_UNITS_PLAYER_BODY_TECH_CHECKSUM => {
                    let tree = ee_sim::tech::tree_objects::tree_raw(
                        with_player(player, |pl| pl.objects.mTechnologies).flatten(),
                    );
                    let sum =
                        crate::tech_tree::objects::tree_walk(tree, ee_sim::tech::nodes::EeTechTreeOp::Checksum, 0, 0);
                    crate::rts::units::ffi::player_calls::checksum_add(ua, c"EETechTree", sum as u32);
                }
                EE_UNITS_PLAYER_BODY_ANIMAL_OF_TYPE => return ee_data::ffi::ee_data_animal_find(b as i32) as i64,
                EE_UNITS_PLAYER_BODY_ANIMAL_ID => {
                    return (*(ua as *const ee_data::tables::EeDataAnimalFields)).mAnimalID as i64
                }
                EE_UNITS_PLAYER_BODY_HERDS_PUSH => {
                    (*core::ptr::with_exposed_provenance_mut::<Vec<usize>>(ua)).push(b as usize);
                }
                EE_UNITS_PLAYER_BODY_GOAL_QUEUES => return ee_sim::units::goals::unit_queues(a).len() as i64,
                EE_UNITS_PLAYER_BODY_GOALS0_SIZE => return ee_sim::units::goals::queue_len(a, 0).unwrap_or(0) as i64,
                EE_UNITS_PLAYER_BODY_MOVE_TO => {
                    let point = core::ptr::with_exposed_provenance::<f32>(b as usize);
                    let mut t = GeTransformation::default();
                    crate::gamecpp::gameops_direct::cx_location(ua, &[pa(&mut t as *mut GeTransformation as P)], &[]);
                    t.m[0][3] = *point;
                    t.m[1][3] = *point.add(1);
                    t.m[2][3] = *point.add(2);
                    let at = pa(&t as *const GeTransformation as P);
                    crate::gamecpp::gameops_direct::cx_set_transformation(ua, &[at, 1], &[]);
                }
                EE_UNITS_PLAYER_BODY_TILE_EMPTY => {
                    let m = crate::gamecpp::map::world_map();
                    let empty = m != 0
                        && crate::rts::map::map_ref(m).tile(b, c).is_some_and(ee_sim::world::Tile::is_units_empty);
                    return empty as i64;
                }
                EE_UNITS_PLAYER_BODY_MESH_VALID => return terrain().is_valid_tile(b as u32, c as u32) as i64,
                EE_UNITS_PLAYER_BODY_MESH_Z => {
                    let at = ua as *const f32;
                    return terrain().mesh_z(*at, *at.add(1)).to_bits() as i64;
                }
                EE_UNITS_PLAYER_BODY_MEMORY_FILE_NEW => {
                    return crate::gamecpp::persistent::MemFile::new_with(1000, true, 1).into_raw() as i64;
                }
                EE_UNITS_PLAYER_BODY_MEMORY_FILE_DELETE => {
                    crate::gamecpp::persistent::MemFile::free_handle(ua);
                }
                EE_UNITS_PLAYER_BODY_SHARE_REMOVE => share_bonus(true),
                EE_UNITS_PLAYER_BODY_MEMORY_FILE_REWIND => {
                    crate::gamecpp::mem_file_rewind(ua);
                }
                EE_UNITS_PLAYER_BODY_UNLOAD_CLASS_MEDIA => {
                    crate::gamecpp::player_class_media(
                        p,
                        b as i32,
                        ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
                    );
                }
                EE_UNITS_PLAYER_BODY_CLASS_NAME => {
                    let cls = records::uc_at(b as usize);
                    return (*records::class_ptr(cls)).name_ustring().as_ptr() as usize as i64;
                }
                EE_UNITS_PLAYER_BODY_DUMP_HEADER => {
                    let name = ee_sim::units::player_objects::player_name(player);
                    let head = format!("Media Information For Player {}, The Players Name is ", player_id(p) as i32);
                    crate::preload_media::print(ua, &[head.as_bytes(), &name, b"\n\n"].concat());
                }
                EE_UNITS_PLAYER_BODY_DUMP_COUNT => {
                    let upg = core::ptr::with_exposed_provenance::<ee_sim::world::UnitClassUpgrade>(b as usize);
                    let count = (*upg).fields.mMediaCount;
                    if count > 0 {
                        let cls = records::class_handle((*upg).links.mUnitClass) as *const ee_sim::world::UnitClass;
                        let name = (*cls).name_str().as_bytes();
                        let file = (*core::ptr::with_exposed_provenance::<ee_base::fs::spec::EeFsSpec>(a as usize))
                            .stream as P;
                        let mut out = Vec::with_capacity(name.len() + 40);
                        out.push(b'\t');
                        out.extend_from_slice(name);
                        out.extend_from_slice(format!(" has a media count of {count}\n").as_bytes());
                        crate::gamecpp::fwrite_bytes(file, &out);
                    }
                }
                _ => {}
            }
        }
        0
    }

    // ---- the computer player's and the herds' hosts (ee_sim cp)

    pub fn player_chat_result(title: &[u8], line: &[u8]) {
        let time = crate::gamecpp::wstr::chat_time().wrapping_mul(2);
        crate::gamecpp::wstr::add_chat_line([1.0, 1.0, 1.0], title, line, time, 0);
    }

    pub fn apply_computer_civilization(player: u64, file: &[u8]) {
        crate::screens::civ_whole_ffi::apply_civilization_file(file, player as P);
    }

    /// cbindgen:ignore
    /// The base player's load and save, the space map, the deferred restore, the map's ExploreUnseen.
    pub fn ee_cp_player_host(ctx: &EeCpPlaceCtx, op: i32, a: u64, _b: u64, io: &mut EeCpPlaceIo) -> i64 {
        let (p, v) = (ctx.player as P, io.v);
        match op {
            EE_CP_PLAYER_SPACE_MAP => return space_map() as i64,
            EE_CP_PLAYER_DEFER_RESTORE => return crate::gamecpp::globals::get!(gDeferComputerPlayerRestore) as i64,
            EE_CP_PLAYER_BASE_LOAD => return player_load(p, v[0] as u32, v[1] as u32, a as P) as i64,
            EE_CP_PLAYER_BASE_SAVE => return player_save(p, v[0] as u32, v[1] as u32, a as P) as i64,
            EE_CP_PLAYER_EXPLORE_UNSEEN => {
                let map = crate::gamecpp::map::world_map();
                crate::sight_capture::ee_app_sight_open_whole(SIGHT_EXPLORE_UNSEEN, ptr(p));
                ee_units_tile_sight_map(records::g_world() as u64, map as u64, 1, p as u64);
                crate::sight_capture::ee_app_sight_close();
            }
            _ => {}
        }
        0
    }

    /// cbindgen:ignore
    /// The animal table's reads the herds ask (ee_sim cp herd_world.rs EE_CP_ANIMAL_*).
    pub fn ee_cp_animal_host(op: i32, v: u64) -> u64 {
        use ee_sim::cp::herd_world::*;
        let a = v as P;
        match op {
            EE_CP_ANIMAL_GET => ee_data::db_tables::animals().at(v as i32 as usize) as u64,
            // (EEAnimal derives from its record alone, at offset 0)
            EE_CP_ANIMAL_FIELDS => v,
            EE_CP_ANIMAL_MEDIA | EE_CP_ANIMAL_CLASS => {
                if op == EE_CP_ANIMAL_MEDIA {
                    records::at_head_mut::<crate::gamecpp::db_media::EeGameAnimal>(a, 0).members.mMedia as u64
                } else {
                    let kind = records::at_head_mut::<ee_data::tables::EeDataAnimalFields>(a, 0).mUnitType;
                    records::uc_at(kind as usize) as u64
                }
            }
            EE_CP_ANIMAL_FIND => ee_data::ffi::ee_data_animal_find(v as i32) as u64,
            _ => 0,
        }
    }

    /// Reads the `EeDataAnimalFields` record of animal handle `v` by value.
    pub fn cp_animal_fields(v: u64) -> ee_data::tables::EeDataAnimalFields {
        if v == 0 {
            return ee_data::tables::EeDataAnimalFields::default();
        }
        *records::at_head_mut::<ee_data::tables::EeDataAnimalFields>(v as P, 0)
    }

    // ---- the player's load and save (ee_units player_save.rs) and its units'

    /// The context of the load's and save's operations and of a unit's (was `EEPlayerSaveContext`).
    struct SaveCtx {
        player: P,
        file: P,
        major: u32,
        minor: u32,
        unit: P,
        dummy: P,
    }

    /// The file's primitives (`EESaveIsPrimitive`).
    fn is_primitive(op: i32) -> bool {
        (EE_UNITS_PLAYER_SAVE_READ_ULONG..=EE_UNITS_PLAYER_SAVE_WRITE_BOOL).contains(&op)
            || op == EE_UNITS_PLAYER_SAVE_READ_USHORT
            || op == EE_UNITS_PLAYER_SAVE_WRITE_USHORT
    }

    /// `EEPlayer::Load` (the mirror of [`player_save`]): the read status.
    pub fn player_load(p: P, major: u32, minor: u32, file: P) -> i32 {
        let mut c = SaveCtx { player: p, file, major: major as u32, minor: minor as u32, unit: 0, dummy: 0 };
        ee_sim::units::player_save::ee_units_player_load(
            std::ptr::from_mut(&mut c).cast(),
            save_op,
            p as u64,
            (major, minor),
            ptr(file),
        )
    }

    /// `EEPlayer::Save`: the write status.
    pub fn player_save(p: P, major: u32, minor: u32, file: P) -> i32 {
        let mut c = SaveCtx { player: p, file, major: major as u32, minor: minor as u32, unit: 0, dummy: 0 };
        ee_sim::units::player_save::ee_units_player_save(
            std::ptr::from_mut(&mut c).cast(),
            save_op,
            p as u64,
            (major, minor),
            ptr(file),
        )
    }

    /// The load's and save's C++ parts: the file's primitives, the upgrades' load and save, the load's stand-in.
    fn save_op(ctx: ee_sim::units::player_save::SaveCtx, op: i32, index: u32, io: &mut EeUnitsPlayerSaveIo) -> i32 {
        // SAFETY: the context made above; the caller's record
        let c = crate::gamecpp::records::at_head_mut::<SaveCtx>(ctx.as_ptr::<SaveCtx>() as P, 0);
        if is_primitive(op) {
            return ee_units_save_primitive(ee_sim::units::player_save::SaveCtx(c.file), op, io);
        }
        let (major, minor) = (c.major as u32, c.minor as u32);
        let i = io.i;
        match op {
            EE_UNITS_PLAYER_SAVE_X_DUMMY_DELETE => {
                if c.dummy != 0 {
                    ee_units_upgrade_call(UPGRADE_DELETE, [c.dummy as u64, 0], 0);
                }
                0
            }
            EE_UNITS_PLAYER_SAVE_UPGRADE_SAVE => save_upgrade(upgrade(c.player, index as usize), c.file),
            EE_UNITS_PLAYER_SAVE_X_DUMMY_CLEAR => {
                c.dummy = 0;
                0
            }
            EE_UNITS_PLAYER_SAVE_X_DUMMY_NEW => {
                let class = records::uc_at(index as usize);
                c.dummy = ee_units_upgrade_call(UPGRADE_NEW, [0, class as u64], 0) as P;
                0
            }
            EE_UNITS_PLAYER_SAVE_X_DUMMY_VERIFY => {
                if c.dummy == 0 {
                    verify(index as i64);
                }
                0
            }
            EE_UNITS_PLAYER_SAVE_X_UPGRADE_LOAD => load_upgrade(upgrade(c.player, i as usize), c.file, major, minor),
            EE_UNITS_PLAYER_SAVE_X_DUMMY_LOAD => load_upgrade(c.dummy, c.file, major, minor),
            _ => {
                verify(op as i64);
                0
            }
        }
    }

    /// `ESVERIFY_AT(false, value)` (EEPlayer.cpp's).
    fn verify(value: i64) {
        ee_base::error::verify("C:\\EEX\\Empire Earth\\Player\\EEPlayer.cpp", value as u32, "false");
    }

    /// LoadUnit's and SaveUnit's parts (ee_units player_save.rs load_unit, save_unit; the base player's load
    /// passes it: player_save_members.rs): the file's primitives, the units' making, load, kill and release.
    ///
    /// # Safety
    /// `ctx` is a load's or save's context; `io` a live record.
    #[allow(non_snake_case)]
    pub fn EEPlayerUnitOperation(
        ctx: ee_sim::units::player_save::SaveCtx,
        op: i32,
        _index: u32,
        io: &mut EeUnitsPlayerSaveIo,
    ) -> i32 {
        // SAFETY: the caller's context
        let c = crate::gamecpp::records::at_head_mut::<SaveCtx>(ctx.as_ptr::<SaveCtx>() as P, 0);
        if is_primitive(op) {
            return ee_units_save_primitive(ee_sim::units::player_save::SaveCtx(c.file), op, io);
        }
        let it = io.i as P;
        let kind = |u: P| records::rts(u).mObjectKind.mValue as i32;
        match op {
            EE_UNITS_PLAYER_SAVE_UNIT_SAVE => {
                ee_units_unit_file(false, ptr(c.unit), kind(c.unit), c.major, c.minor, ptr(c.file)) as i32
            }
            EE_UNITS_PLAYER_SAVE_X_UNIT_CREATE => {
                let class = records::uc_at(io.i as u64 as usize);
                let off = (-10000i32 as u32) as f32 + 0.5;
                let far = -10000i32 as u32;
                let none = std::ptr::null_mut();
                io.i = ee_units_uc_create_at(ptr(class), ptr(c.player), off, off, far, far, none, 3.1415927) as i64;
                0
            }
            EE_UNITS_PLAYER_SAVE_X_UNIT_LOAD => {
                ee_units_unit_file(true, ptr(it), kind(it), c.major, c.minor, ptr(c.file)) as i32
            }
            EE_UNITS_PLAYER_SAVE_X_UNIT_KILL => {
                crate::rts::units::ffi::ee_rts_player_kill_unit(ptr(c.player), ptr(it), true);
                0
            }
            EE_UNITS_PLAYER_SAVE_X_COMPLEX_NEW => {
                let none = std::ptr::null_mut();
                io.i = ee_units_cu_tiny(EE_UNITS_CU_T_DO_CREATE, none, std::ptr::null(), 0, 0, 0.0, 0.0, 0.0);
                0
            }
            EE_UNITS_PLAYER_SAVE_X_UNIT_NEW => {
                io.i = crate::gamecpp::unit_objs::unit_new() as i64;
                0
            }
            EE_UNITS_PLAYER_SAVE_X_UNIT_REPAIR => {
                ee_units_unit_call(EE_UNITS_VC_REPAIR_POINTERS, ptr(it), c.major as i64, c.minor as i64, 0, 0);
                0
            }
            EE_UNITS_PLAYER_SAVE_X_UNIT_CLEAR => {
                ee_units_unit_call(EE_UNITS_VC_CLEAR, ptr(it), 0, 0, 0, 0);
                0
            }
            EE_UNITS_PLAYER_SAVE_X_UNIT_RELEASE => {
                ee_sim::units::unit_calls::shims::dereference(it);
                0
            }
            EE_UNITS_PLAYER_SAVE_X_SAVED_TYPE => {
                records::try_with_unit_class(c.unit, |class| class.fields.mUnitType as i32).expect("saved unit class")
            }
            EE_UNITS_PLAYER_SAVE_X_SAVED_COMPLEX => records::un(c.unit).mComplexUnit.is_some() as i32,
            _ => 0,
        }
    }

    /// `RTSPlayer::SaveUnit`'s save of one unit (rts units.rs save_units; was EEPlayer.cpp's ee_rtspcpp_save_unit).
    pub fn save_unit(player: usize, unit: usize, major: u32, minor: u32, file: usize) -> i32 {
        let mut c = SaveCtx { player, file, major, minor, unit, dummy: 0 };
        // SAFETY: the live player, its unit and the open file
        {
            ee_sim::units::player_save::ee_units_player_unit(
                std::ptr::from_mut(&mut c).cast(),
                EEPlayerUnitOperation,
                ptr(player),
                true,
                major as u32,
                minor as u32,
            ) as i32
        }
    }
}
