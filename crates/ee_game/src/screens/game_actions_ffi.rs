//! Game and editor entry points for the actions in `game_actions.rs`. Each call borrows the action
//! record through dispatch. The remaining native host cases use the original object and argument layout.

use crate::gamecpp::camera_io::CameraIoHost;
use core::ffi::c_void;
use ee_sim::world::game_hooks::SharedWorld;

use crate::screens::game_actions::{EeScreensGaFields, EeScreensGaValue, Ga, GaEditorCall, GaHost};
use crate::screens::game_actions_host::{ee_screens_gah_run, GaCpp};

mod sys {
    pub(crate) use crate::gamecpp::game_actions_cpp_host::ga as ee_screenscpp_ga;
    pub(crate) use crate::gamecpp::persist_save::ee_gamecpp_ps_load_saved_game_file;
    pub(crate) use crate::gamecpp::session_objs::ee_gamecpp_client_reset_fast;
    pub(crate) use crate::gamecpp::session_objs::{boot, reconnect_wait_timed_out};
    pub(crate) use crate::gamecpp::utilities::ee_gamecpp_first_selected_unit;
    pub(crate) use crate::gamecpp::utilities::ee_gamecpp_order_at_cursor;
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_footprint_visible;
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_targetable;
}

use super::hud_views::{dispatch, ScreenWorld};

impl ScreenWorld<'_> {
    fn action_owner(&self) -> &crate::sim_world::WorldCell {
        self.owner.expect("camera operation without a session owner")
    }

    fn action_session(&self) -> &SharedWorld {
        self.queued_session.expect("camera operation outside the UI action queue")
    }

    fn action_camera(&self) -> CameraIoHost<'_> {
        CameraIoHost::new(self.action_owner(), &self.action_session().camera)
    }
}

impl GaCpp for ScreenWorld<'_> {
    fn cpp(&mut self, key: u32, r: &mut EeScreensGaFields, p: usize, i: &mut [i64; 8], f: &mut [f32; 8]) -> i64 {
        if let Some(answer) = record_case(self, key, p, i, f) {
            return answer;
        }
        #[cfg(not(test))]
        if let Some(v) = direct_case(self, key, r, p, i, f) {
            return v;
        }
        sys::ee_screenscpp_ga(self.owner, key, r, p, i, f)
    }
}

/// The cases the world's records and Rust's objects answer (were `ee_screenscpp_ga`'s one-statement reads and
/// writes of the units', classes', groups', players', tiles' and world's plain members, the group calls and Rust's
/// globals): None for the others, which the C++ cases run. `p` is the case's object (a unit: an `EEUnit*` or, with
/// i1 set, an `EEComplexUnit*`, the same address; a tile; a class), the current player's selection the groups'.
fn record_case(screen: &ScreenWorld<'_>, key: u32, p: usize, i: &mut [i64; 8], f: &mut [f32; 8]) -> Option<i64> {
    use crate::gamecpp::globals::{get, have};
    use crate::gamecpp::message::{group, group_contains, group_len, group_unit, unit_id};
    use crate::gamecpp::{h, O};
    use crate::screens::game_actions::*;
    use crate::screens::game_actions_host::*;
    use ee_net::net::ffi_comms::EeNetCommsField;
    use ee_sim::units::{group_host::GameGroups, group_obj};
    use ee_sim::world::view::{ClassView, TileView};

    // the globals' records (gMouse, gWorld.mLobbyOptions, gPhysics), answered before the world's views
    match key {
        EE_SCREENS_GA_OP_MOUSE_FROZEN => {
            return Some(ee_render::gfx::input_views::mouse_frozen().unwrap_or(false) as i64)
        }
        EE_SCREENS_GAH_N_OPT_MULTI => {
            crate::gamecpp::records::lobby_options().mIsMultiplayer = true;
            return Some(0);
        }
        EE_SCREENS_GAH_N_OPT_NO_CHEATS => {
            crate::gamecpp::records::lobby_options().mCheatCodes = false;
            return Some(0);
        }
        EE_SCREENS_GAH_E_NO_OWED => {
            crate::gamecpp::records::g_physics_rts().clear_ticks_owed();
            return Some(0);
        }
        _ => {}
    }
    let world = screen.live?;
    let token = screen.token;
    if let Some(value) = tech(&world, key, i) {
        return Some(value);
    }
    let unit = || ee_sim::world::UnitView::of(token, p as u64);
    // AsComplex: the object itself (i1 set) or its unit's complex unit
    let complex = || if i[1] != 0 { unit() } else { unit().and_then(|u| u.complex_unit()) };
    let class = || unit().and_then(|u| u.class());
    let current = || world.current_player();
    let selection = || current().map_or(0, |pl| pl.selected_group_handle() as usize);
    let comms = crate::gamecpp::net::global;
    let comms_ptr = || get!(gCommunications) as usize;
    let (op, field) = (key >> 8, (key & 0xff) as i64);
    Some(match (op, field) {
        // the units (GetUnitID, GetPlayer()->GetPlayerID(), GetPlayer(), GetComplexUnit(), GetTileNode() != NULL, ...)
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_ID) => unit()?.id() as i64,
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_PLAYER_ID) => unit()?.player()?.id() as i64,
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_PLAYER) => unit()?.player().map_or(0, |pl| pl.handle() as i64),
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_COMPLEX) => unit()?.complex_unit_handle() as i64,
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_TILE_NODE) => unit()?.has_tile_node() as i64,
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_TILE_X) => unit()?.tile_xy().0,
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_TILE_Y) => unit()?.tile_xy().1,
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_HIT_POINTS) => unit()?.hit_points(),
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_MAX_HIT_POINTS) => unit()?.stats()?.max_hit_points(),
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_RESOURCE_TYPE) => unit()?.resource_type() as u32 as i64,
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_RESOURCE_AMOUNT) => unit()?.resource_amount(),
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_DISABLED) => {
            let disabled: bool = complex()?.complex_fields().mIsDisabled;
            disabled as i64
        }
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_BUILT) => complex()?.is_built() as i64,
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_TILE) => unit()?.tile().map_or(0, |t| t.handle() as i64),
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_CLASS_PTR) => class().map_or(0, |c| c.handle() as i64),
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_CONTAINER) => complex()?.container_handle() as i64,
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_TILE_HEIGHT) => {
            f[0] = unit()?.tile()?.height();
            0
        }
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_LOCATION) => {
            f[..2].copy_from_slice(&complex()?.location()[..2]);
            0
        }
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_POSITION) => {
            f[..3].copy_from_slice(&complex()?.location());
            0
        }
        // the unit classes (of the unit p): the getters' members
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_TYPE) => class()?.unit_type() as u32 as i32 as i64,
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_LAND_BUILDING) => {
            i64::from(ee_sim::units::cls_dispatch::is_land_building(class()?.category() as usize))
        }
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_CATEGORY) => class()?.category() as u32 as i64,
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_FAMILY) => class()?.family() as u32 as i64,
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_ANIMAL_ID) => {
            let id: i32 = class()?.unit_class().fields.mAnimalID;
            id as i64
        }
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_AIR_TRAFFIC) => {
            let kind: i32 = class()?.unit_class().fields.mAirTrafficType;
            kind as i64
        }
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_CAN_RALLY) => {
            let b: bool = class()?.unit_class().fields.mCanSetRallyPoint;
            b as i64
        }
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_TOWER) => {
            let b: bool = class()?.unit_class().fields.mIsTower;
            b as i64
        }
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_TREE) => class()?.tree() as i64,
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_MEDIC) => {
            let b: bool = class()?.unit_class().fields.mIsMedic;
            b as i64
        }
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_DROP_SITE) => i64::from(class()?.unit_class().fields.is_drop_site()),
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_TRANSPORT) => i64::from(class()?.unit_class().fields.is_transport()),
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_AIR_BASE) => i64::from(class()?.unit_class().fields.is_air_base()),
        _ if key == EE_SCREENS_GAH_K_CLASS_TILE_SIZE => {
            // SAFETY: the case's object is a live class
            { ClassView::of(token, p as u64) }?.tile_size()
        }
        // the current player's selected group (the group's Rust calls, as EEGroup's inline members make them)
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_COUNT) => group_len(selection()) as i64,
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_KIND_FLAGS) => {
            current().and_then(|p| p.selected_group(token)).map_or(0, |g| g.kind_flags()) as u32 as i64
        }
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_COUNT_KIND) => i64::from(group_obj::count_units_of_kind(
            &mut GameGroups::for_owner(screen.owner?),
            group(selection()),
            i[1] as i32 as i64,
        )),
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_UNIT) => group_unit(selection(), i[1] as i32) as i64,
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_TYPE_COUNT) => {
            i64::from(current().and_then(|p| p.selected_group(token)).map_or(0, |g| g.unit_type_count(i[1] as i32)))
        }
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_FIND_CATEGORY) => group_obj::find_unit_of_category(
            &mut GameGroups::for_owner(screen.owner?),
            group(selection()),
            i[1] as i32 as i64,
        ) as i64,
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_FIND_FLAGS) => {
            group_obj::find_unit_with_flags(&mut GameGroups::for_owner(screen.owner?), group(selection()), i[1] as u32)
                as i64
        }
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_CONTAINS) => group_contains(selection(), p) as i64,
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_FOREST) => {
            // `GetFlags().mFlags[kAITileForest] == true` (ee_sim units group_obj.rs flags; units round 20)
            let flags = ee_sim::units::group_host::ee_units_group_flags(selection() as *mut _);
            (flags[4] != 0) as i64
        }
        _ if key == EE_SCREENS_GAH_G_BOUNDS => {
            let g = selection() as *mut ee_sim::units::group_obj::EeUnitsGroup;
            let mut bounds = [0.0f32; 4];
            ee_sim::units::group_host::ee_units_group_bounds(g, &mut bounds);
            f[..4].copy_from_slice(&bounds);
            0
        }
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_FIRST_ID) => unit_id(group_unit(selection(), 0)) as i64,
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_ACTIVE_COUNT) => {
            group_len(current()?.active_group_handle() as usize) as i64
        }
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_ACTIVE_UNIT) => {
            group_unit(current()?.active_group_handle() as usize, i[1] as i32) as i64
        }
        // the current player
        (EE_SCREENS_GA_OP_PLAYER, EE_SCREENS_GA_P_PTR) => current().map_or(0, |pl| pl.handle() as i64),
        (EE_SCREENS_GA_OP_PLAYER, EE_SCREENS_GA_P_ID | EE_SCREENS_GA_P_CURRENT_ID) => current()?.id() as i64,
        (EE_SCREENS_GA_OP_PLAYER, EE_SCREENS_GA_P_ENEMY) => {
            // GetEnemy: mEnemies[i1] as a long
            let enemies: [u32; 17] = current()?.player().saved.mEnemies;
            *enemies.get(i[1] as u32 as usize)? as i32 as i64
        }
        // the tile p: IsVisibleTo(the current player); its unit at a given index
        (EE_SCREENS_GA_OP_TILE, EE_SCREENS_GA_T_VISIBLE) => {
            let pl = current()?;
            // SAFETY: the case's object is a live tile
            let tile = { TileView::of(token, p as u64) }?;
            (tile.visibility(pl.id() as usize) > 0 || pl.sees_all()) as i64
        }
        (EE_SCREENS_GA_OP_TILE, EE_SCREENS_GA_T_UNIT_AT) => {
            let index = i[1].max(0) as usize;
            TileView::of(token, p as u64)
                .and_then(|tile| tile.as_tile().units().get(index).copied())
                .unwrap_or_default() as i64
        }
        // the map: its presence, tile (i1, i2) (0 off the map), the tile p's height
        (EE_SCREENS_GA_OP_MAP, EE_SCREENS_GA_M_EXISTS) => world.map().is_some() as i64,
        (EE_SCREENS_GA_OP_MAP, EE_SCREENS_GA_M_TILE) => {
            let Some(tile) = world.map()?.tile(i[1] as u32 as i64, i[2] as u32 as i64) else { return Some(0) };
            f[0] = tile.height();
            1
        }
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_NUM_PLAYERS) => world.num_players() as u32 as i64,
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_LOADING_SAVED) => world.loading_saved_game() as i64,
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_USER_PAUSED) => world.user_paused() as i64,
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_PLAYER) => {
            let player = world.player(i[1] as usize);
            let me = current().map(|p| p.handle());
            i[..4].copy_from_slice(&migration_fields(player, me));
            0
        }
        _ if key == EE_SCREENS_GAH_N_ACTIVE_CLEAR => {
            ee_sim::units::group_obj::clear(
                &mut GameGroups::for_owner(screen.owner?),
                crate::gamecpp::message::group(world.player(i[1] as usize)?.active_group_handle() as usize),
            );
            0
        }
        _ if key == EE_SCREENS_GAH_N_COPY_SELECTION => {
            let pl = current()?;
            group_obj::copy_selection(
                &mut GameGroups::for_owner(screen.owner?),
                group(pl.selected_group_handle() as usize),
                group(pl.active_group_handle() as usize),
            );
            0
        }
        _ if key == EE_SCREENS_GAH_N_CURRENT_TICK => i64::from(world.physics()?.mCurrentTick),
        // mUserPaused = i1; a player's mSlot = i2, the current player's 0xfe (their records written in place)
        _ if key == EE_SCREENS_GAH_N_SET_USER_PAUSED => {
            crate::gamecpp::records::world(world.handle() as usize).mUserPaused = i[1] != 0;
            0
        }
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_LAG_CLEAR) => {
            crate::gamecpp::records::world(world.handle() as usize).mLagStatus = 0;
            0
        }
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_SET_SLOT) => {
            let player = world.player(i[1] as usize)?;
            crate::gamecpp::records::pl_rts_mut(player.handle() as usize).mSlot = i[2] as u8;
            0
        }
        _ if key == EE_SCREENS_GAH_N_SLOT_FE => {
            crate::gamecpp::records::pl_rts_mut(current()?.handle() as usize).mSlot = 0xfe;
            0
        }
        // Recorded EE1 calls have no connected service in AoC.
        _ if matches!(key, EE_SCREENS_GAH_N_WON | EE_SCREENS_GAH_N_WON_CLEAR | EE_SCREENS_GAH_N_WON_REJOIN) => 0,
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_COMMS) => have!(gCommunications) as i64,
        _ if key == EE_SCREENS_GAH_N_CLEAR => {
            crate::gamecpp::session_objs::clear_communications();
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_FOLLOWING_OFF) => {
            screen.action_session().camera.set_following(false);
            0
        }
        // the communications' state (the network engine's) and the client's and server's plain tails (only a LAN
        // game reaches these)
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_IS_SERVER) => (crate::gamecpp::net::global().server != 0) as i64,
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_CTS_PROCESSED) => {
            (comms().get(EeNetCommsField::CtsProcessed) > 0) as i64
        }
        _ if key == EE_SCREENS_GAH_N_CTS => comms().get(EeNetCommsField::CtsProcessed) as i64,
        (EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_PAUSED) => (comms().get(EeNetCommsField::IsGamePaused) != 0) as i64,
        _ if key == EE_SCREENS_GAH_N_LAST_TICK => {
            comms().set(EeNetCommsField::LastTickReceived, -2i32 as u32);
            0
        }
        _ if key == EE_SCREENS_GAH_N_MULTI_SESSION => {
            comms().set(EeNetCommsField::IsMultiplayerSession, 1);
            0
        }
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_HAS_LEFT) => {
            crate::gamecpp::session_objs::with_client_tail(comms_ptr(), |c| c.mHasLeftGame) as i64
        }
        _ if key == EE_SCREENS_GAH_N_FAST_ID => {
            crate::gamecpp::session_objs::with_client_tail(comms_ptr(), |c| c.mFastSelectionID) as i64
        }
        _ if key == EE_SCREENS_GAH_N_CLIENT_MIGRATING => {
            crate::gamecpp::session_objs::with_client_tail(comms_ptr(), |c| c.mIsMigrating = true);
            0
        }
        _ if key == EE_SCREENS_GAH_N_SERVER_FAST_ID => {
            crate::gamecpp::session_objs::with_server_tail(comms_ptr(), |s| s.mFastSelectionID = i[1] as u8);
            0
        }
        _ if key == EE_SCREENS_GAH_N_SERVER_MIGRATING => {
            crate::gamecpp::session_objs::with_server_tail(comms_ptr(), |s| s.mIsMigrating = true);
            0
        }
        // the edge scroll's speed (the preferences' settings record: GetSideScrollSpeed)
        (EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_SPEED) => {
            f[0] = crate::gamecpp::global_objects::with_pref(|prefs| prefs.mSideScrollSpeed);
            0
        }
        // the camera's and the mini map's Rust calls (as the inline members make them)
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_SET_LOCATION) => {
            let at = ee_base::math::types::Ge3DPoint::new(f[0], f[1], f[2]);
            screen.action_camera().set_location(at, false, true);
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_KEEP_ZOOM) => {
            let zoom = screen.action_session().camera.zoom();
            screen.action_camera().set_zoom(zoom);
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_CHANGED) => {
            screen.action_camera().set_changed();
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_ZOOM) => {
            f[0] = screen.action_session().camera.zoom();
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_SCROLL) => {
            screen.action_camera().scroll(f[0], f[1]);
            0
        }
        _ if key == EE_SCREENS_GAH_CAM_SET_ZOOM => {
            screen.action_camera().set_zoom(f[0]);
            0
        }
        _ if key == EE_SCREENS_GAH_CAM_SET_MODE => {
            screen.action_camera().set_mode(i[1] as i32);
            0
        }
        _ if key == EE_SCREENS_GAH_CAM_UPDATE => {
            crate::gamecpp::camera_host::update(screen.action_owner(), screen.action_session(), f[0]);
            0
        }
        (EE_SCREENS_GA_OP_MINI_MAP, EE_SCREENS_GA_MM_REFRESH) => {
            crate::gamecpp::minimap::ee_gamecpp_minimap_refresh();
            0
        }
        // The world's unit i0, references and releases.
        _ if key == EE_SCREENS_GA_OP_WORLD_UNIT => {
            crate::gamecpp::gameops_direct::world_unit(0, &[i[0] as u32 as i64], &[])
        }
        _ if key == EE_SCREENS_GA_OP_UNIT_REFERENCE => {
            crate::gamecpp::unit_reference(p);
            0
        }
        _ if key == EE_SCREENS_GA_OP_UNIT_RELEASE => {
            crate::gamecpp::unit_dereference(p);
            0
        }
        // the network's and the editor's statements the game's cases already make word for word
        _ if key == EE_SCREENS_GAH_N_DELETE => h(O::EntryDeleteCommunicationsKeep, 0, &[]),
        _ if key == EE_SCREENS_GAH_N_NEW_CLIENT => h(O::EntryNewClient, 0, &[]),
        _ if key == EE_SCREENS_GAH_N_OPT_LOCK => h(O::EntryOptionsWriteLock, 0, &[]),
        _ if key == EE_SCREENS_GAH_N_OPT_UNLOCK => h(O::EntryOptionsWriteUnlock, 0, &[]),
        (EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_JIT) => {
            crate::gamecpp::msg_direct::ui_update_jit();
            0
        }
        (EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_CLOSE_FORM) => {
            crate::gamecpp::msg_direct::ui_close_form();
            0
        }
        (EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_SAVE_ERROR) => {
            crate::gamecpp::msg_direct::ui_show_load_save_error();
            0
        }
        (EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_DELETE_FILE) => {
            crate::gamecpp::persistent::MemFile::free_handle(p);
            0
        }
        _ if key == EE_SCREENS_GAH_E_NEW_SPEC => h(O::FileSpecNew, 0, &[]),
        _ if key == EE_SCREENS_GAH_E_DELETE_SPEC => h(O::FxFileSpecDelete, p, &[]),
        _ if key == EE_SCREENS_GAH_E_NEW_MEMORY => {
            crate::gamecpp::persistent::MemFile::new(0x400, 1000).into_raw() as i64
        }
        _ if key == EE_SCREENS_GAH_E_SPEC_VOLUME => h(O::FileSpecSetVolumeStartup, p, &[]),
        _ if key == EE_SCREENS_GAH_E_CREATE => {
            h(O::FileSpecCreate, p, &[]);
            0
        }
        _ if key == EE_SCREENS_GAH_E_MASTER => {
            f[0] = crate::gamecpp::persist_save::volume(false);
            0
        }
        _ if key == EE_SCREENS_GAH_E_MUSIC => {
            f[0] = crate::gamecpp::persist_save::volume(true);
            0
        }
        _ if key == EE_SCREENS_GAH_E_SET_MASTER => crate::gamecpp::persist_save::set_volume(false, f[0]),
        _ if key == EE_SCREENS_GAH_E_SET_MUSIC => crate::gamecpp::persist_save::set_volume(true, f[0]),
        _ => return None,
    })
}

/// The current player's technologies (the tree is Rust's: tech_tree objects.rs): `gUnitClassTable[the node i1's
/// mData->mUnitClass]`, the node i1's `Contains(i2)`. None for the other keys.
fn tech(world: &ee_sim::world::WorldView<'_>, key: u32, i: &[i64; 8]) -> Option<i64> {
    use crate::screens::game_actions::{EE_SCREENS_GA_K_NODE_CONTAINS, EE_SCREENS_GA_OP_TECH};
    use crate::screens::game_actions_host::EE_SCREENS_GAH_K_CLASS;
    use crate::tech_tree::objects::{class_at, get, player_tree};
    if key != EE_SCREENS_GAH_K_CLASS && key != (EE_SCREENS_GA_OP_TECH << 8 | EE_SCREENS_GA_K_NODE_CONTAINS as u32) {
        return None;
    }
    let player = world.current_player()?.handle() as usize;
    let node = get(player_tree(player), i[1] as i32).expect("the tree's tech node");
    let (class, contains) =
        ee_sim::tech::tree_objects::with_node_data(node, |d| (d.fields.mUnitClass, d.contains_class(i[2] as i32)))
            .expect("a loaded tech node's data");
    if key == EE_SCREENS_GAH_K_CLASS {
        return Some(class_at(class as i64) as i64);
    }
    Some(i64::from(contains))
}

impl GaHost for ScreenWorld<'_> {
    fn select_units(
        &mut self,
        _: &mut EeScreensGaFields,
        rect: ee_base::math::types::GeRectangle,
        ty: i32,
        kind: u8,
    ) -> usize {
        crate::gamecpp::msg_objs::ee_gamecpp_msg_select_units(rect, ty, kind)
    }

    fn op(&mut self, op: u32, r: &mut EeScreensGaFields, p: usize, i: &mut [i64; 8], f: &mut [f32; 8]) -> i64 {
        ee_screens_gah_run(self, op, r, p, i, f)
    }
    fn record(&mut self, kind: u32, values: &[EeScreensGaValue]) -> usize {
        crate::gamecpp::mrecord::action_record(kind, values)
    }
    fn editor_call(&mut self, call: GaEditorCall) -> i64 {
        use crate::screens::editor_actions_ffi as sea;
        use crate::screens::editor_whole_ffi as sew;
        match call {
            GaEditorCall::Click(message) => sea::ee_screens_seu_click(message as *mut c_void),
            GaEditorCall::ClickExecute { rotating } => return sea::ee_screens_seu_click_execute(rotating) as i64,
            GaEditorCall::Lasso(message) => sea::ee_screens_seu_lasso_message(message as *mut c_void),
            GaEditorCall::LassoInRectangle { action, rectangle } => {
                sea::ee_screens_seu_lasso_in_rectangle(action, rectangle)
            }
            GaEditorCall::PaintRun(paint) => sea::ee_screens_sea_paint_run(&paint, &self.action_session().camera),
            GaEditorCall::PaintSetArea(paint, [l, t, r, b]) => {
                return i64::from(sea::ee_screens_sea_paint_set_area(&paint, l, t, r, b))
            }
            GaEditorCall::PaintFree(paint) => sea::ee_screens_sea_paint_free(&paint),
            GaEditorCall::WholeRun(action) => {
                sew::ee_screens_sew_run(&action, self.owner.expect("editor action world"))
            }
            GaEditorCall::WholeFree(action) => sew::ee_screens_sew_free(&action),
            GaEditorCall::UndoRedo(undo) => {
                use crate::screens::actions_ffi as actions;
                return (if undo {
                    actions::ee_screens_actions_undo()
                } else {
                    actions::ee_screens_actions_redo(self.action_session())
                }) as i64;
            }
        }
        0
    }
}

fn dispatch_queued(session: &SharedWorld, run: impl FnOnce(&mut ScreenWorld<'_>)) {
    crate::sim_world::WorldScope::with_current(|scope| {
        let mut h = ScreenWorld::new(scope);
        h.queued_session = Some(session);
        run(&mut h);
    });
}

/// The minimap matrix belongs to the current world. Sample it when processing the queue.
pub(crate) fn run_minimap(action: crate::screens::actions::MinimapAction, session: &SharedWorld) {
    let m = crate::gamecpp::global_objects::minimap_transformation().m;
    dispatch_queued(session, |h| Ga::hud_minimap(h, action, [m[0][0], m[0][1], m[0][3], m[1][0], m[1][1], m[1][3]]));
}

/// The constructor's members (the record value-initialised): its kind set, then the kind's defaults.
pub fn ee_screens_ga_init(r: &mut EeScreensGaFields, kind: u32) {
    r.mKind = kind;
    dispatch(|h| Ga::new(r, h).init())
}

/// The destructor's releases.
pub fn ee_screens_ga_free(r: &mut EeScreensGaFields) {
    dispatch(|h| Ga::new(r, h).free())
}

/// `Virtual4`.
pub fn ee_screens_ga_run(r: &mut EeScreensGaFields, session: &SharedWorld) {
    dispatch_queued(session, |h| Ga::new(r, h).run())
}

/// The mouse click's `Execute`.
#[allow(clippy::too_many_arguments)]
pub fn ee_screens_ga_click_execute(
    r: &mut EeScreensGaFields,
    x: f32,
    y: f32,
    mv: bool,
    modifiers: u32,
    rotating: bool,
    facing: f32,
    force: bool,
) {
    dispatch(|h| Ga::new(r, h).click_execute(x, y, mv, modifiers, rotating, facing, force))
}

/// The mouse click's `SelectAtMouse`.
pub fn ee_screens_ga_select_at_mouse(r: &mut EeScreensGaFields, modifiers: u32) {
    dispatch(|h| Ga::new(r, h).select_at_mouse(modifiers))
}

/// Select units in a rectangle. The selection message copies the bounds during this call.
pub fn ee_screens_ga_select_units(
    r: &mut EeScreensGaFields,
    rect: &ee_base::math::types::GeRectangle,
    flags: i32,
    unit_type: Option<u32>,
    patrol_group: i32,
) {
    dispatch(|h| Ga::new(r, h).lasso_select(*rect, flags, unit_type, patrol_group))
}

/// The build's `BuildGate`.
pub fn ee_screens_ga_build_gate(r: &mut EeScreensGaFields, x: f32, y: f32, side: i32) {
    dispatch(|h| Ga::new(r, h).build_gate(x, y, side))
}

/// The build's `BuildWall`.
pub fn ee_screens_ga_build_wall(r: &mut EeScreensGaFields, x0: f32, y0: f32, x1: f32, y1: f32) {
    dispatch(|h| Ga::new(r, h).build_wall(x0, y0, x1, y1))
}

/// The camera's `SetLocation`.
pub fn ee_screens_ga_set_location(r: &mut EeScreensGaFields, x: i32, y: i32) {
    dispatch(|h| Ga::new(r, h).set_location(x, y))
}

/// Resolve the selection by id at dispatch. An expired unit is a no-op.
pub(crate) fn set_camera_unit(r: &mut EeScreensGaFields, id: u32) {
    dispatch(|h| {
        let unit = h.owner.map_or(0, |owner| {
            owner.inspect(std::panic::Location::caller(), |w| ee_sim::units::ffi::UnitLookup::Live.resolve_in(w, id))
        });
        Ga::new(r, h).set_unit(unit)
    })
}

/// The edge scroll's `Update`.
pub fn ee_screens_ga_scroll_update(r: &mut EeScreensGaFields, x: f32, y: f32) -> bool {
    dispatch(|h| Ga::new(r, h).scroll_update((x, y)))
}

/// Apply the editor selection tool to the borrowed rectangle.
pub fn ee_screens_ga_select_in_rectangle(r: &mut EeScreensGaFields, rect: &ee_base::math::types::GeRectangle) {
    dispatch(|h| Ga::new(r, h).select_in_rectangle(*rect))
}

/// The editor paint's `SetArea` (left, top, right, bottom, in tiles): whether it queued the area.
pub fn ee_screens_ga_paint_set_area(r: &mut EeScreensGaFields, left: i32, top: i32, right: i32, bottom: i32) -> bool {
    dispatch(|h| Ga::new(r, h).paint_set_area([left, top, right, bottom]))
}

/// The improvement's constructor: the improvement, raise (else lower) and in-game (else the scenario editor's)
/// flags set, the unit (an `EEUnit*`) referenced and held, the action posted.
///
pub(crate) fn ee_screens_ga_upgrade_begin(
    r: &mut EeScreensGaFields,
    unit: usize,
    improvement: i32,
    raise: bool,
    in_game: bool,
) {
    r.mImprovement = improvement;
    r.mRaise = raise;
    r.mIsInGame = in_game;
    dispatch(|h| Ga::new(r, h).upgrade_begin(unit))
}

/// Additional `ee_screenscpp_ga` cases answered directly in Rust (sim round 2).
#[cfg(not(test))]
#[allow(clippy::unnecessary_cast)]
fn direct_case(
    screen: &ScreenWorld<'_>,
    key: u32,
    r: &EeScreensGaFields,
    p: usize,
    i: &mut [i64; 8],
    f: &mut [f32; 8],
) -> Option<i64> {
    use crate::gamecpp::calamity_objects as cal;
    use crate::gamecpp::globals::get;
    use crate::gamecpp::records::rts;
    use crate::screens::game_actions::*;
    use crate::screens::game_actions_host::*;

    let (op, field) = (key >> 8, (key & 0xff) as i64);
    let terrain = crate::gamecpp::rast::world_terrain;
    let cur_pl = || screen.live.and_then(|w| w.current_player()).map_or(0, |p| p.handle());
    Some(match key {
        EE_SCREENS_GA_OP_MOUSE => {
            let position = crate::gamecpp::msg_direct::mouse_position();
            f[..2].copy_from_slice(&[position.x, position.y]);
            0
        }
        EE_SCREENS_GAH_FS_CALL => {
            let mut out: *mut c_void = core::ptr::with_exposed_provenance_mut::<c_void>(i[1] as usize);
            let res = sys::ee_gamecpp_first_selected_unit(&mut out) as i64;
            i[1] = out as usize as i64;
            res
        }
        EE_SCREENS_GAH_M_PLANE => {
            let ee_base::math::types::Ge3DPlane { point, normal } = terrain().planes()[i[1] as usize];
            f[..6].copy_from_slice(&[point.x, point.y, point.z, normal.x, normal.y, normal.z]);
            0
        }
        EE_SCREENS_GAH_A_SCREEN_TO_WORLD => {
            let dst = crate::gamecpp::world::screen_to_world(crate::gamecpp::rast::game_viewport_ref(), [f[0], f[1]]);
            f[3..6].copy_from_slice(&dst);
            0
        }
        EE_SCREENS_GAH_A_TRANSFORM => {
            let pt = ee_base::records::Ge3DPoint { x: f[3], y: f[4], z: f[5] };
            let out = screen.live?.rts().get().mTransformation.apply_point(pt);
            f[0] = out.x;
            f[1] = out.y;
            f[2] = out.z;
            0
        }
        EE_SCREENS_GAH_CAM_MOVE_TO => {
            let cx = crate::gamecpp::records::complex_of(p);
            screen.action_camera().focus_unit(cx);
            0
        }
        EE_SCREENS_GAH_N_POST_PAUSE => {
            crate::screens::ui_objects::UiSignal::PauseInformation(i[1] != 0).post();
            0
        }
        EE_SCREENS_GAH_N_SLEEP => {
            ee_base::plat_core::time::PlatSleep(i[1] as u32);
            0
        }
        EE_SCREENS_GAH_N_RUN_OWED => {
            crate::physics::ee_physics_run_owed_ticks(get!(gPhysics));
            0
        }
        EE_SCREENS_GAH_N_RESET_FAST => {
            sys::ee_gamecpp_client_reset_fast(get!(gCommunications) as usize);
            0
        }
        EE_SCREENS_GAH_N_CLEAR_SERVER_MESSAGES => {
            crate::physics::ee_physics_clear_server_messages(get!(gPhysics));
            0
        }
        EE_SCREENS_GAH_N_WAIT_TIMED_OUT => {
            sys::reconnect_wait_timed_out(get!(gCommunications) as usize);
            0
        }
        EE_SCREENS_GAH_E_SPEC_DIRECTORY => {
            crate::screens::fs_direct::set_directory_startup(
                p as *mut ee_base::fs::spec::EeFsSpec,
                b"data\\Scenarios\\",
            );
            0
        }
        EE_SCREENS_GAH_E_LOAD => {
            (sys::ee_gamecpp_ps_load_saved_game_file(p as *mut c_void, true, true, true) != 0) as i64
        }
        EE_SCREENS_GAH_E_OPEN => (ee_base::fs::CppFile(p as *mut c_void).open(2) == 0) as i64,
        EE_SCREENS_GAH_E_CLOSE => {
            ee_base::fs::CppFile(p as *mut c_void).close();
            0
        }
        _ => match (op, field) {
            (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_ANIMAL_ON_MAP) => {
                let cx = if i[1] != 0 { p } else { crate::gamecpp::records::complex_of(p) };
                screen
                    .owner
                    .map_or(0, |owner| i64::from(ee_sim::cp::herd_world::game::is_animal_on_map_in(owner, cx as u64)))
            }
            (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_FOOTPRINT_VISIBLE) => {
                (sys::ee_units_uu_footprint_visible(p as u64, cur_pl()) != 0) as i64
            }
            (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_HANDLE) => crate::rts::units::unit_handle_id(rts(p)) as i64,
            (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_RESOLVE) => screen.owner.map_or(0, |owner| {
                owner.inspect(std::panic::Location::caller(), |w| {
                    ee_sim::units::ffi::UnitLookup::Live.resolve_in(w, i[2] as u32)
                })
            }) as i64,
            (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_TARGETABLE) => {
                let cls = crate::gamecpp::records::unit_class(p) as u64;
                sys::ee_units_uu_targetable(0, cls, 0) as i64
            }
            (EE_SCREENS_GA_OP_MAP, EE_SCREENS_GA_M_VALID_TILE) => {
                terrain().is_valid_tile(i[1] as i32 as u32, i[2] as i32 as u32) as i64
            }
            (EE_SCREENS_GA_OP_MAP, EE_SCREENS_GA_M_MESH_Z) => {
                f[0] = terrain().mesh_z(f[0], f[1]);
                0
            }
            (EE_SCREENS_GA_OP_TECH, EE_SCREENS_GA_K_CAN_PRODUCE) => {
                ee_sim::units::player_kind::can_produce(cur_pl(), (i[1] as i32, 0x20, 1), true, 3, None) as i64
            }
            (EE_SCREENS_GA_OP_CALAMITY, EE_SCREENS_GA_A_DEFAULT_TARGET) => {
                cal::ee_gamecpp_calamity_class_default_target(p as *mut c_void) as i64
            }
            (EE_SCREENS_GA_OP_CALAMITY, EE_SCREENS_GA_A_ORDER_AT_CURSOR) => {
                let pt = [f[0], f[1]];
                let owner = screen.action_owner();
                let owned_session;
                let session = match screen.queued_session {
                    Some(session) => session,
                    None => {
                        owned_session = owner.shared();
                        &owned_session
                    }
                };
                sys::ee_gamecpp_order_at_cursor(
                    owner,
                    session,
                    pt.as_ptr().cast(),
                    core::ptr::with_exposed_provenance_mut::<c_void>(i[1] as usize),
                );
                0
            }
            (EE_SCREENS_GA_OP_CALAMITY, EE_SCREENS_GA_A_CAN_CAST) => {
                let pt = [f[0], f[1], f[2]];
                use crate::gamecpp::records::{read_unit_in, UnitKey};
                use ee_sim::tech::calamity_cast_world::Cast;
                let request = screen.owner.and_then(|owner| {
                    read_unit_in(owner, UnitKey::Handle(i[1] as usize), |world, caster| {
                        Cast::prepare(world, [p as u64, caster.as_handle(), i[5] as u64])
                    })
                });
                i64::from(request.map_or(1, |cast| cast.check(&pt, [i[2] as u32, i[3] as u32], i[4] != 0)))
            }
            (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_POP) => {
                if !crate::iced_ui::nav_pop() {
                    super::world_stack::pop();
                }
                0
            }
            (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_BOOT_PLAYER) => {
                sys::boot(get!(gCommunications) as usize, r.mPlayer as i64, r.mB0D, r.mIsExiting);
                0
            }
            // The retired EE1 WonNet dispatcher in AoC always returned zero.
            (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_FIREWALL) => 0,
            (EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_SOUND) => {
                let sid = if i[1] == 1 {
                    ee_sim::game_ids::EESoundID::kSoundButton1 as u32
                } else {
                    ee_sim::game_ids::EESoundID::kSoundButton2 as u32
                };
                let snd = crate::preload_media::sound_get(sid);
                let sample = crate::preload_media::sound_sample_id(snd);
                ee_audio::sound::managerobj::ee_sound_manager_play(
                    get!(gSoundManager) as usize,
                    sample as u32,
                    1.0,
                    0.0,
                    1.0,
                    false,
                );
                0
            }
            _ => return None,
        },
    })
}
