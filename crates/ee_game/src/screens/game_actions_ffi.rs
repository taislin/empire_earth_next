//! `extern "C"` for the game's actions whole in Rust (`game_actions.rs`): the calls of `EEARust` (`ee/EEARust.h`),
//! its constructor, destructor and run, and its users' (the click's execute and selection, the lasso's selection, the
//! build placements, the calamity's cast and check, the camera's targets, the edge scroll's update, the improvement's
//! begin). The host is `ee_screenscpp_ga` (`Actions/EEARust.cpp`); records are gamecpp mrecord.rs's.

use core::ffi::c_void;

use crate::screens::game_actions::{EeScreensGaFields, EeScreensGaValue, Ga, GaEditorCall, GaHost};
use crate::screens::game_actions_host::{ee_screens_gah_run, GaCpp};

// (the record's editor parts are pointers to Rust boxes C++ never looks into)
/// cbindgen:ignore
#[allow(improper_ctypes)]
mod sys {

    pub(crate) use crate::gamecpp::game_actions_cpp_host::ga as ee_screenscpp_ga;
    pub(crate) use crate::gamecpp::persist_save::ee_gamecpp_ps_load_saved_game_file;
    pub(crate) use crate::gamecpp::session_objs::ee_gamecpp_client_reset_fast;
    pub(crate) use crate::gamecpp::session_objs::ee_gamecpp_session;
    pub(crate) use crate::gamecpp::utilities::ee_gamecpp_first_selected_unit;
    pub(crate) use crate::gamecpp::utilities::ee_gamecpp_order_at_cursor;
    pub(crate) use crate::gamecpp::world::ee_gamecpp_world_screen_to_world;
    pub(crate) use crate::screens::ui_objects_ffi::ee_screens_ui_post;
    pub(crate) use ee_render::ge::tmobj::ee_ge_tm_is_valid;
    pub(crate) use ee_sim::cp::herd_world::game::ee_cp_is_animal_on_map;
    pub(crate) use ee_sim::units::player_kind::ee_units_player_can_produce;
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_footprint_visible;
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_targetable;
    pub(crate) use ee_won_lobby::wonnet::ee_won_wonnet_call;
}

struct Host;

/// The C++ cases (`ee_screenscpp_ga`: one statement each).
struct Cpp;

impl GaCpp for Cpp {
    fn cpp(&mut self, key: u32, r: *mut EeScreensGaFields, p: usize, i: &mut [i64; 8], f: &mut [f32; 8]) -> i64 {
        if let Some(answer) = record_case(key, p, i, f) {
            return answer;
        }
        if let Some(v) = tech(key, i) {
            return v;
        }
        #[cfg(not(test))]
        if let Some(v) = direct_case(key, r, p, i, f) {
            return v;
        }
        unsafe { sys::ee_screenscpp_ga(key, r.cast(), p as *mut c_void, i.as_mut_ptr(), f.as_mut_ptr()) }
    }
}

/// `IsDropSite`, `IsTransport`, `IsAirBase` of a class (ee_sim units uc_is.rs, which the inline members call).
fn uc_is(class: u64, which: i32) -> i64 {
    ee_sim::units::uc_is::ee_units_uc_is(class, which) as i64
}

/// The cases the world's records and Rust's objects answer (were `ee_screenscpp_ga`'s one-statement reads and
/// writes of the units', classes', groups', players', tiles' and world's plain members, the group calls and Rust's
/// globals): None for the others, which the C++ cases run. `p` is the case's object (a unit: an `EEUnit*` or, with
/// i1 set, an `EEComplexUnit*`, the same address; a tile; a class), the current player's selection the groups'.
fn record_case(key: u32, p: usize, i: &[i64; 8], f: &mut [f32; 8]) -> Option<i64> {
    use crate::gamecpp::camera_io as camera;
    use crate::gamecpp::globals::{get, have, set};
    use crate::gamecpp::message::{group_contains, group_do, group_get, group_len, group_unit, group_with, unit_id};
    use crate::gamecpp::{h, O};
    use crate::screens::game_actions::*;
    use crate::screens::game_actions_host::*;
    use ee_net::net::ffi_comms::EeNetCommsField;
    use ee_sim::units::uc_is::{EE_UNITS_UC_IS_AIR_BASE, EE_UNITS_UC_IS_DROP_SITE, EE_UNITS_UC_IS_TRANSPORT};
    use ee_sim::world::view::{ClassView, TileView, WorldView};

    // the globals' records (gMouse, gWorld.mLobbyOptions, gPhysics), answered before the world's views
    match key {
        EE_SCREENS_GA_OP_MOUSE_FROZEN => return Some(crate::gamecpp::records::g_mouse_rts().mIsFrozen as i64),
        EE_SCREENS_GAH_N_OPT_MULTI => {
            crate::gamecpp::records::lobby_options().mIsMultiplayer = true;
            return Some(0);
        }
        EE_SCREENS_GAH_N_OPT_NO_CHEATS => {
            crate::gamecpp::records::lobby_options().mCheatCodes = false;
            return Some(0);
        }
        EE_SCREENS_GAH_E_NO_OWED => {
            let physics = crate::gamecpp::records::g_physics_rts();
            // SAFETY: the live physics' record; the member is volatile (the timer thread writes it)
            unsafe { std::ptr::write_volatile(std::ptr::addr_of_mut!(physics.mTicksOwed), 0) };
            return Some(0);
        }
        _ => {}
    }
    if !ee_sim::world::game_hooks::is_installed() {
        return None;
    }
    // SAFETY: the actions run on the UI thread over the world the C++ cases read in place, as they did
    let token = crate::gamecpp::records::world_read();
    let world = WorldView::global(&token)?;
    let unit = || crate::gamecpp::records::arena_unit_view(&token, p as u64);
    // AsComplex: the object itself (i1 set) or its unit's complex unit
    let complex = || if i[1] != 0 { unit() } else { unit().and_then(|u| u.complex_unit()) };
    let class = || unit().and_then(|u| u.class());
    let current = || world.current_player();
    let selection = || current().map_or(0, |pl| pl.selected_group_handle() as usize);
    let active = |pl: usize| crate::gamecpp::pobj(pl).mActiveGroup.raw();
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
        // the physical model's location x, y (GetPhysicalModel().GetLocation().GetX(), GetY()), its position
        _ if key == EE_SCREENS_GAH_U_LOC_X => {
            f[0] = complex()?.location()[0];
            0
        }
        _ if key == EE_SCREENS_GAH_U_LOC_Y => {
            f[0] = complex()?.location()[1];
            0
        }
        (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_POSITION) => {
            f[..3].copy_from_slice(&complex()?.location());
            0
        }
        // the unit classes (of the unit p): the getters' members
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_TYPE) => class()?.unit_type() as u32 as i32 as i64,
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
        // IsDropSite, IsTransport, IsAirBase (ee_sim units uc_is.rs, as the inline members call it)
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_DROP_SITE) => uc_is(class()?.handle(), EE_UNITS_UC_IS_DROP_SITE),
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_TRANSPORT) => uc_is(class()?.handle(), EE_UNITS_UC_IS_TRANSPORT),
        (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_AIR_BASE) => uc_is(class()?.handle(), EE_UNITS_UC_IS_AIR_BASE),
        _ if key == EE_SCREENS_GAH_K_CLASS_TILE_SIZE => {
            // SAFETY: the case's object is a live class
            unsafe { ClassView::of(&token, p as u64) }?.tile_size()
        }
        // the current player's selected group (the group's Rust calls, as EEGroup's inline members make them)
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_COUNT) => group_len(selection()) as i64,
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_KIND_FLAGS) => {
            ee_sim::units::group_obj::kind_flags_of(selection() as u64) as u32 as i64
        }
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_COUNT_KIND) => {
            group_get(selection(), 0, i[1] as i32 as i64) as i32 as i64
        }
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_UNIT) => group_unit(selection(), i[1] as i32) as i64,
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_TYPE_COUNT) => {
            group_get(selection(), 2, i[1] as i32 as i64) as i32 as i64
        }
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_FIND_CATEGORY) => group_get(selection(), 3, i[1] as i32 as i64),
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_FIND_FLAGS) => group_get(selection(), 4, i[1] as u32 as i64),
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
            group_len(active(current()?.handle() as usize)) as i64
        }
        (EE_SCREENS_GA_OP_GROUP, EE_SCREENS_GA_G_ACTIVE_UNIT) => {
            group_unit(active(current()?.handle() as usize), i[1] as i32) as i64
        }
        // the current player
        (EE_SCREENS_GA_OP_PLAYER, EE_SCREENS_GA_P_PTR) => current().map_or(0, |pl| pl.handle() as i64),
        (EE_SCREENS_GA_OP_PLAYER, EE_SCREENS_GA_P_ID | EE_SCREENS_GA_P_CURRENT_ID) => current()?.id() as i64,
        (EE_SCREENS_GA_OP_PLAYER, EE_SCREENS_GA_P_ENEMY) => {
            // GetEnemy: mEnemies[i1] as a long
            let enemies: [u32; 17] = current()?.player().saved.mEnemies;
            *enemies.get(i[1] as u32 as usize)? as i32 as i64
        }
        // the tile p: IsVisibleTo(the current player); its unit list's first node, a node's next and unit
        (EE_SCREENS_GA_OP_TILE, EE_SCREENS_GA_T_VISIBLE) => {
            let pl = current()?;
            // SAFETY: the case's object is a live tile
            let tile = unsafe { TileView::of(&token, p as u64) }?;
            (tile.visibility(pl.id() as usize) > 0 || pl.sees_all()) as i64
        }
        _ if key == EE_SCREENS_GAH_T_FIRST => {
            // SAFETY: live `Tile`
            unsafe { TileView::of(&token, p as u64) }
                .map_or(0, |t| ee_sim::world::map::tile_cursor::first(t.as_tile()) as i64)
        }
        _ if key == EE_SCREENS_GAH_T_NEXT => ee_sim::world::map::tile_cursor::next(p as u64) as i64,
        _ if key == EE_SCREENS_GAH_T_NODE_UNIT => ee_sim::world::map::tile_cursor::unit(p as u64) as i64,
        // the map: its presence, tile (i1, i2) (0 off the map), the tile p's height
        (EE_SCREENS_GA_OP_MAP, EE_SCREENS_GA_M_EXISTS) => world.map().is_some() as i64,
        _ if key == EE_SCREENS_GAH_M_TILE_PTR => {
            world.map()?.tile(i[1] as u32 as i64, i[2] as u32 as i64).map_or(0, |t| t.handle() as i64)
        }
        _ if key == EE_SCREENS_GAH_M_TILE_HEIGHT => {
            // SAFETY: the case's object is a live tile
            f[0] = unsafe { TileView::of(&token, p as u64) }?.height();
            0
        }
        // the world's and its players' members (only a LAN game reaches most)
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_NUM_PLAYERS) => world.num_players() as u32 as i64,
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_LOADING_SAVED) => world.loading_saved_game() as i64,
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_USER_PAUSED) => world.user_paused() as i64,
        _ if key == EE_SCREENS_GAH_N_PLAYER_SLOT => world.player(i[1] as usize)?.slot() as i64,
        _ if key == EE_SCREENS_GAH_N_PLAYER_FIREWALL => {
            let behind: bool = world.player(i[1] as usize)?.player().fields.mBehindFirewall;
            behind as i64
        }
        _ if key == EE_SCREENS_GAH_N_PLAYER_CURRENT => {
            let of = |pl: Option<ee_sim::world::view::PlayerView<'_>>| pl.map_or(0, |pl| pl.handle());
            (of(current()) == of(world.player(i[1] as usize))) as i64
        }
        _ if key == EE_SCREENS_GAH_N_ACTIVE_CLEAR => {
            group_do(active(world.player(i[1] as usize)?.handle() as usize), 2, 0);
            0
        }
        _ if key == EE_SCREENS_GAH_N_COPY_SELECTION => {
            let pl = current()?.handle() as usize;
            group_with(crate::gamecpp::message::selected_group(pl), 2, active(pl));
            0
        }
        _ if key == EE_SCREENS_GAH_N_CURRENT_TICK => {
            // SAFETY: live physics saved fields under WorldRead
            let tick: u32 = unsafe { (*world.physics()?.ptr()).mCurrentTick };
            tick as i64
        }
        // mUserPaused = i1; a player's mSlot = i2, the current player's 0xfe (their records written in place)
        _ if key == EE_SCREENS_GAH_N_SET_USER_PAUSED => {
            // SAFETY: the world's record's bool member
            unsafe { (*(world.fields().ptr() as *mut ee_sim::records::EeWorldFields)).mUserPaused = i[1] != 0 };
            0
        }
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_LAG_CLEAR) => {
            // SAFETY: the world's record's member
            unsafe { (*(world.fields().ptr() as *mut ee_sim::records::EeWorldFields)).mLagStatus = 0 };
            0
        }
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_SET_SLOT) => {
            let rts =
                world.player(i[1] as usize)?.rts().ptr() as *mut ee_sim::world::player_fields::EeUnitsRtsPlayerFields;
            // SAFETY: the live player's record
            unsafe { (*rts).mSlot = i[2] as u8 };
            0
        }
        _ if key == EE_SCREENS_GAH_N_SLOT_FE => {
            let rts = current()?.rts().ptr() as *mut ee_sim::world::player_fields::EeUnitsRtsPlayerFields;
            // SAFETY: as above
            unsafe { (*rts).mSlot = 0xfe };
            0
        }
        // Rust's globals: gWonNet set, gCommunications set, cleared; gCameraFollowing cleared
        _ if key == EE_SCREENS_GAH_N_WON => have!(gWonNet) as i64,
        (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_COMMS) => have!(gCommunications) as i64,
        _ if key == EE_SCREENS_GAH_N_CLEAR => {
            set!(gCommunications, std::ptr::null_mut());
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_FOLLOWING_OFF) => {
            set!(gCameraFollowing, false);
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
            // SAFETY: the preferences' settings record, read in place
            f[0] = unsafe { (*crate::gamecpp::global_objects::settings()).mSideScrollSpeed };
            0
        }
        // the camera's and the mini map's Rust calls (as the inline members make them)
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_SET_LOCATION) => {
            let at = ee_base::math::types::Ge3DPoint::new(f[0], f[1], f[2]);
            camera::set_location(&at, false, true);
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_KEEP_ZOOM) => {
            camera::set_zoom(camera::zoom());
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_CHANGED) => {
            camera::set_changed();
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_ZOOM) => {
            f[0] = camera::zoom();
            0
        }
        (EE_SCREENS_GA_OP_CAMERA, EE_SCREENS_GA_CAM_SCROLL) => {
            camera::scroll(f[0], f[1]);
            0
        }
        _ if key == EE_SCREENS_GAH_CAM_SET_ZOOM => {
            camera::set_zoom(f[0]);
            0
        }
        _ if key == EE_SCREENS_GAH_CAM_SET_MODE => {
            camera::set_mode(i[1] as i32);
            0
        }
        _ if key == EE_SCREENS_GAH_CAM_UPDATE => {
            camera::update(f[0]);
            0
        }
        (EE_SCREENS_GA_OP_MINI_MAP, EE_SCREENS_GA_MM_REFRESH) => {
            crate::gamecpp::minimap::ee_gamecpp_minimap_refresh(get!(gMiniMap));
            0
        }
        // the class table's size; the world's unit i0; a unit referenced, released (the game's shared cases)
        _ if key == EE_SCREENS_GA_OP_CLASS_COUNT => ClassView::count(&token) as i64,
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
        _ if key == EE_SCREENS_GAH_N_WON_CLEAR => {
            crate::gamecpp::sim_calls::won_call(ee_won_lobby::wonnet::EeWonNetCall::ClearGameList);
            0
        }
        _ if key == EE_SCREENS_GAH_N_WON_REJOIN => {
            crate::gamecpp::server_direct::won_call(ee_won_lobby::wonnet::EeWonNetCall::RejoinRoom, 0);
            0
        }
        _ if key == EE_SCREENS_GAH_N_DELETE => h(O::EntryDeleteCommunicationsKeep, 0, &[]),
        _ if key == EE_SCREENS_GAH_N_NEW_CLIENT => h(O::EntryNewClient, 0, &[]),
        _ if key == EE_SCREENS_GAH_N_OPT_LOCK => h(O::EntryOptionsWriteLock, 0, &[]),
        _ if key == EE_SCREENS_GAH_N_OPT_UNLOCK => h(O::EntryOptionsWriteUnlock, 0, &[]),
        _ if key == EE_SCREENS_GAH_N_EVENT_RELEASE => h(O::EntryDereferenceEvent, p, &[]),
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
            // SAFETY: the quick save's memory file (EE_SCREENS_GAH_E_NEW_MEMORY), freed once
            unsafe { crate::gamecpp::persistent::MemFile::free(p) };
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
fn tech(key: u32, i: &[i64; 8]) -> Option<i64> {
    use crate::screens::game_actions::{EE_SCREENS_GA_K_NODE_CONTAINS, EE_SCREENS_GA_OP_TECH};
    use crate::screens::game_actions_host::EE_SCREENS_GAH_K_CLASS;
    use crate::tech_tree::objects::{class_at, get, node_data, player_tree};
    if key != EE_SCREENS_GAH_K_CLASS && key != (EE_SCREENS_GA_OP_TECH << 8 | EE_SCREENS_GA_K_NODE_CONTAINS as u32) {
        return None;
    }
    // SAFETY: the actions run on the UI thread inside the game's call, which holds the world
    let t = crate::gamecpp::records::world_read();
    let player = ee_sim::world::WorldView::global(&t)?.current_player()?.handle() as usize;
    let data = node_data(get(player_tree(player), i[1] as i32));
    if key == EE_SCREENS_GAH_K_CLASS {
        // SAFETY: the node's live data
        return Some(class_at(unsafe { (*data).mUnitClass } as i64) as i64);
    }
    // SAFETY: as above
    Some(i64::from(unsafe { &*data }.contains_class(i[2] as i32)))
}

impl GaHost for Host {
    fn op(&mut self, op: u32, r: *mut EeScreensGaFields, p: usize, i: &mut [i64; 8], f: &mut [f32; 8]) -> i64 {
        ee_screens_gah_run(&mut Cpp, op, r, p, i, f)
    }
    fn record(&mut self, kind: u32, values: &[EeScreensGaValue]) -> usize {
        // SAFETY: the values' slice
        unsafe { crate::gamecpp::mrecord::ee_screenscpp_ga_record(kind, values.as_ptr(), values.len() as u32) as usize }
    }
    fn editor_call(&mut self, call: GaEditorCall) -> i64 {
        use crate::screens::editor_actions_ffi as sea;
        use crate::screens::editor_whole_ffi as sew;
        match call {
            GaEditorCall::Click(message) => sea::ee_screens_seu_click(message as *mut c_void),
            GaEditorCall::ClickExecute { action, rotating } => {
                sea::ee_screens_seu_click_execute(action as *mut c_void, u8::from(rotating))
            }
            GaEditorCall::Lasso(message) => sea::ee_screens_seu_lasso_message(message as *mut c_void),
            GaEditorCall::LassoInRectangle { action, rectangle } => {
                sea::ee_screens_seu_lasso_in_rectangle(action as *mut c_void, rectangle as *const c_void)
            }
            GaEditorCall::PaintRun(paint) => sea::ee_screens_sea_paint_run(&paint),
            GaEditorCall::PaintSetArea(paint, [l, t, r, b]) => {
                return i64::from(sea::ee_screens_sea_paint_set_area(&paint, l, t, r, b))
            }
            GaEditorCall::PaintFree(paint) => sea::ee_screens_sea_paint_free(&paint),
            GaEditorCall::WholeRun(action) => sew::ee_screens_sew_run(&action),
            GaEditorCall::WholeFree(action) => sew::ee_screens_sew_free(&action),
            GaEditorCall::UndoRedo(undo) => {
                use crate::screens::actions_ffi as actions;
                return (if undo { actions::ee_screens_actions_undo() } else { actions::ee_screens_actions_redo() })
                    as i64;
            }
        }
        0
    }
}

/// `code` over the action's record and the C++ host.
///
/// # Safety
/// `r` is a live `EEARust`'s record.
unsafe fn with<R>(r: *mut EeScreensGaFields, code: impl FnOnce(&mut Ga<'_, Host>) -> R) -> R {
    let mut host = Host;
    let mut ga = unsafe { Ga::new(r, &mut host) };
    code(&mut ga)
}

/// The constructor's members (the record value-initialised): its kind set, then the kind's defaults.
pub fn ee_screens_ga_init(r: &mut EeScreensGaFields, kind: u32) {
    (r.mKind = kind);
    unsafe { with(r, |g| g.init()) }
}

/// The destructor's releases.
pub fn ee_screens_ga_free(r: &mut EeScreensGaFields) {
    unsafe { with(r, |g| g.free()) }
}

/// `Virtual4`.
///
/// # Safety
/// As `ee_screens_ga_init`.
pub unsafe fn ee_screens_ga_run(r: *mut EeScreensGaFields) {
    unsafe { with(r, |g| g.run()) }
}

/// The mouse click's `Execute`.
///
/// # Safety
/// As `ee_screens_ga_init`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn ee_screens_ga_click_execute(
    r: *mut EeScreensGaFields,
    x: f32,
    y: f32,
    mv: bool,
    modifiers: u32,
    rotating: bool,
    facing: f32,
    force: bool,
) {
    unsafe { with(r, |g| g.click_execute(x, y, mv, modifiers, rotating, facing, force)) }
}

/// The mouse click's `SelectAtMouse`.
pub fn ee_screens_ga_select_at_mouse(r: &mut EeScreensGaFields, modifiers: u32) {
    unsafe { with(r, |g| g.select_at_mouse(modifiers)) }
}

/// The lasso's `SelectUnits` over the rectangle `rect` (a `GERectangle*`, handed to the message).
///
/// # Safety
/// As `ee_screens_ga_init`; `rect` lives for the call.
pub unsafe fn ee_screens_ga_select_units(
    r: *mut EeScreensGaFields,
    rect: *const c_void,
    flags: i32,
    unit_type: u32,
    patrol_group: i32,
) {
    unsafe { with(r, |g| g.lasso_select(rect as usize, flags, unit_type, patrol_group)) }
}

/// The build's `Build`.
pub fn ee_screens_ga_build(r: &mut EeScreensGaFields, x: f32, y: f32) {
    unsafe { with(r, |g| g.build(x, y)) }
}

/// The build's `BuildGate`.
pub fn ee_screens_ga_build_gate(r: &mut EeScreensGaFields, x: f32, y: f32, side: i32) {
    unsafe { with(r, |g| g.build_gate(x, y, side)) }
}

/// The build's `BuildWall`.
pub fn ee_screens_ga_build_wall(r: &mut EeScreensGaFields, x0: f32, y0: f32, x1: f32, y1: f32) {
    unsafe { with(r, |g| g.build_wall(x0, y0, x1, y1)) }
}

/// The calamity's `Cast`.
pub fn ee_screens_ga_cast(r: &mut EeScreensGaFields, x: f32, y: f32) {
    unsafe { with(r, |g| g.cast((x, y))) }
}

/// The calamity's `Check`.
pub fn ee_screens_ga_check(r: &mut EeScreensGaFields, x: f32, y: f32) -> i32 {
    unsafe { with(r, |g| g.check((x, y))) }
}

/// The camera's `SetLocation`.
///
/// # Safety
/// As `ee_screens_ga_init`.
pub unsafe fn ee_screens_ga_set_location(r: *mut EeScreensGaFields, x: i32, y: i32) {
    unsafe { with(r, |g| g.set_location(x, y)) }
}

/// The camera's `SetUnit` (an `EEUnit*`).
///
/// # Safety
/// As `ee_screens_ga_init`.
pub unsafe fn ee_screens_ga_set_unit(r: *mut EeScreensGaFields, unit: *mut c_void) {
    unsafe { with(r, |g| g.set_unit(unit as usize)) }
}

/// The edge scroll's `Update`.
///
/// # Safety
/// As `ee_screens_ga_init`.
pub unsafe fn ee_screens_ga_scroll_update(r: *mut EeScreensGaFields, x: f32, y: f32) -> bool {
    unsafe { with(r, |g| g.scroll_update((x, y))) }
}

/// The lasso's `SelectInRectangle` (`rect` a `GERectangle*`; the editor's lassos).
///
/// # Safety
/// As `ee_screens_ga_init`; `rect` lives for the call.
pub unsafe fn ee_screens_ga_select_in_rectangle(r: *mut EeScreensGaFields, rect: *const c_void) {
    unsafe { with(r, |g| g.select_in_rectangle(rect as usize)) }
}

/// The editor paint's `SetArea` (left, top, right, bottom, in tiles): whether it queued the area.
///
/// # Safety
/// As `ee_screens_ga_init`.
pub unsafe fn ee_screens_ga_paint_set_area(
    r: *mut EeScreensGaFields,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) -> bool {
    unsafe { with(r, |g| g.paint_set_area([left, top, right, bottom])) }
}

/// The improvement's constructor: the improvement, raise (else lower) and in-game (else the scenario editor's)
/// flags set, the unit (an `EEUnit*`) referenced and held, the action posted.
///
/// # Safety
/// As `ee_screens_ga_init`.
pub unsafe fn ee_screens_ga_upgrade_begin(
    r: *mut EeScreensGaFields,
    unit: *mut c_void,
    improvement: i32,
    raise: bool,
    in_game: bool,
) {
    unsafe {
        (*r).mImprovement = improvement;
        (*r).mRaise = raise;
        (*r).mIsInGame = in_game;
    }
    unsafe { with(r, |g| g.upgrade_begin(unit as usize)) }
}

/// Additional `ee_screenscpp_ga` cases answered directly in Rust (sim round 2).
#[cfg(not(test))]
#[allow(clippy::unnecessary_cast)]
fn direct_case(key: u32, r: *mut EeScreensGaFields, p: usize, i: &mut [i64; 8], f: &mut [f32; 8]) -> Option<i64> {
    use core::ptr::null_mut;

    use crate::gamecpp::calamity_objects as cal;
    use crate::gamecpp::globals::get;
    use crate::gamecpp::pobj;
    use crate::gamecpp::records::{g_player, g_rts, g_world, rts, world_current_player};
    use crate::screens::game_actions::*;
    use crate::screens::game_actions_host::*;

    let (op, field) = (key >> 8, (key & 0xff) as i64);
    let mesh = || crate::gamecpp::rast::world_mesh() as *const ee_render::ge::tmobj::EeGeTerrainMesh;
    let cur_pl = || world_current_player(g_world());
    // SAFETY: live game objects and host pointers on the UI/action thread
    unsafe {
        Some(match key {
            EE_SCREENS_GA_OP_MOUSE => {
                let mouse = get!(gMouse) as *const crate::rts::mouse::EeRtsMouseFields;
                f[0] = (*mouse).mPosition.x;
                f[1] = (*mouse).mPosition.y;
                0
            }
            EE_SCREENS_GAH_FS_CALL => {
                let mut out: *mut c_void = core::ptr::with_exposed_provenance_mut::<c_void>(i[1] as usize);
                let res = sys::ee_gamecpp_first_selected_unit(&mut out) as i64;
                i[1] = out as usize as i64;
                res
            }
            EE_SCREENS_GAH_M_PLANE => {
                let plane = *ee_render::ge::tmobj::ee_ge_tm_plane(mesh(), i[1] as u32);
                *(f.as_mut_ptr() as *mut ee_base::math::types::Ge3DPlane) = plane;
                0
            }
            EE_SCREENS_GAH_A_SCREEN_TO_WORLD => {
                let src = [f[0], f[1]];
                let mut dst = [0.0f32; 3];
                sys::ee_gamecpp_world_screen_to_world(&src, &mut dst);
                f[3] = dst[0];
                f[4] = dst[1];
                f[5] = dst[2];
                0
            }
            EE_SCREENS_GAH_A_TRANSFORM => {
                let pt = ee_base::records::Ge3DPoint { x: f[3], y: f[4], z: f[5] };
                let out = g_rts().mTransformation.apply_point(pt);
                f[0] = out.x;
                f[1] = out.y;
                f[2] = out.z;
                0
            }
            EE_SCREENS_GAH_CAM_MOVE_TO => {
                let cx = crate::gamecpp::records::complex_of(p);
                let off = ee_base::records::Ge3DPoint { x: -10000.0, y: 0.0, z: 0.0 };
                crate::gamecpp::scenario_host::camera_move_to(cx, off, false, 0.0, cx, off, false, 0.0, 0.0, 0.0);
                0
            }
            EE_SCREENS_GAH_N_CHAT => {
                let mgr = get!(gUIManager).cast();
                let form = ee_ui::direct::form_by_id(mgr, crate::screens::ui_ids::EEFormID::kFormLobby as u32);
                ee_ui::direct::control(form, 8) as usize as i64 // kLobbyChatPreviousMessages
            }
            EE_SCREENS_GAH_N_POST_PAUSE => {
                sys::ee_screens_ui_post(
                    get!(gUserInterface).cast(),
                    0x427,
                    (i[1] != 0) as usize as *mut c_void,
                    null_mut(),
                );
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
            EE_SCREENS_GAH_N_PLAYER_HUMAN => (!pobj(g_player(i[1] as usize)).mHumanPlayer.is_null()) as i64,
            EE_SCREENS_GAH_N_RESET_FAST => {
                sys::ee_gamecpp_client_reset_fast(get!(gCommunications));
                0
            }
            EE_SCREENS_GAH_N_CLEAR_SERVER_MESSAGES => {
                crate::physics::ee_physics_clear_server_messages(get!(gPhysics));
                0
            }
            EE_SCREENS_GAH_N_WAIT_TIMED_OUT => {
                sys::ee_gamecpp_session(
                    get!(gCommunications),
                    true,
                    ee_sim::netmsg::session::EE_NETMSG_SESS_DO_RECONNECT_TIMED_OUT,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                );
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
            EE_SCREENS_GAH_E_OPEN => (ee_base::fs::cppfile::file_open(p as *mut c_void, 2) == 0) as i64,
            EE_SCREENS_GAH_E_CLOSE => {
                ee_base::fs::cppfile::file_close(p as *mut c_void);
                0
            }
            _ => match (op, field) {
                (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_ANIMAL_ON_MAP) => {
                    let cx = if i[1] != 0 { p } else { crate::gamecpp::records::complex_of(p) };
                    sys::ee_cp_is_animal_on_map(cx as u64) as i64
                }
                (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_FOOTPRINT_VISIBLE) => {
                    (sys::ee_units_uu_footprint_visible(p as u64, cur_pl() as u64) != 0) as i64
                }
                (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_HANDLE) => {
                    crate::rts::units::ee_rts_unit_handle_id(rts(p)) as i64
                }
                (EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_RESOLVE) => {
                    crate::rts::units::ee_rts_unit_resolve(i[2] as u32) as usize as i64
                }
                (EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_TARGETABLE) => {
                    let cls = crate::gamecpp::records::unit_class(p) as u64;
                    sys::ee_units_uu_targetable(0, cls, 0) as i64
                }
                (EE_SCREENS_GA_OP_MAP, EE_SCREENS_GA_M_VALID_TILE) => {
                    sys::ee_ge_tm_is_valid(mesh().cast(), i[1] as i32 as u32, i[2] as i32 as u32, true) as i64
                }
                (EE_SCREENS_GA_OP_MAP, EE_SCREENS_GA_M_MESH_Z) => {
                    f[0] = ee_render::ge::tmobj::ee_ge_tm_mesh_z(mesh(), f[0], f[1]);
                    0
                }
                (EE_SCREENS_GA_OP_TECH, EE_SCREENS_GA_K_CAN_PRODUCE) => {
                    sys::ee_units_player_can_produce(cur_pl() as *mut c_void, i[1] as i32, 0x20, 1, true, 3, null_mut())
                        as i64
                }
                (EE_SCREENS_GA_OP_CALAMITY, EE_SCREENS_GA_A_DEFAULT_TARGET) => {
                    cal::ee_gamecpp_calamity_class_default_target(p as *mut c_void) as i64
                }
                (EE_SCREENS_GA_OP_CALAMITY, EE_SCREENS_GA_A_ORDER_AT_CURSOR) => {
                    let pt = [f[0], f[1]];
                    sys::ee_gamecpp_order_at_cursor(
                        pt.as_ptr().cast(),
                        core::ptr::with_exposed_provenance_mut::<c_void>(i[1] as usize),
                    );
                    0
                }
                (EE_SCREENS_GA_OP_CALAMITY, EE_SCREENS_GA_A_CAN_CAST) => {
                    let pt = [f[0], f[1], f[2]];
                    cal::ee_gamecpp_calamity_class_can_cast(
                        p as *mut c_void,
                        core::ptr::with_exposed_provenance_mut::<c_void>(i[1] as usize),
                        &pt,
                        i[2] as u32,
                        i[3] as u32,
                        i[4] != 0,
                        core::ptr::with_exposed_provenance_mut::<c_void>(i[5] as usize),
                    ) as i64
                }
                (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_LOBBY_CURRENT) => {
                    let mgr = get!(gUIManager).cast();
                    let cur =
                        ee_ui::direct::manager_call(mgr, ee_ui::managerobj::EeUiManagerCall::CurrentForm, 0, 0, 0);
                    let lobby =
                        ee_ui::direct::form_by_id(mgr, crate::screens::ui_ids::EEFormID::kFormLobby as u32) as usize;
                    (cur as usize == lobby) as i64
                }
                (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_POP) => {
                    let mgr = get!(gUIManager).cast();
                    ee_ui::direct::manager_call(mgr, ee_ui::managerobj::EeUiManagerCall::Pop, 0, 0, 0);
                    0
                }
                (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_BOOT_PLAYER) => {
                    sys::ee_gamecpp_session(
                        get!(gCommunications),
                        true,
                        ee_sim::netmsg::session::EE_NETMSG_SESS_DO_BOOT,
                        (*r).mPlayer as i64,
                        (*r).mB0D as i64,
                        (*r).mIsExiting as i64,
                        0,
                        null_mut(),
                        null_mut(),
                    );
                    0
                }
                (EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_FIREWALL) => {
                    let w = get!(gWonNet);
                    if w.is_null() {
                        0
                    } else {
                        (sys::ee_won_wonnet_call(
                            w.cast(),
                            ee_won_lobby::wonnet::EeWonNetCall::IsBehindFirewall,
                            0,
                            0,
                            0,
                        ) != 0) as i64
                    }
                }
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
}
