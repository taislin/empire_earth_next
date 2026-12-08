//! Direct Rust app/startup/world lifecycle helpers (were `EEMap.cpp` and `Empire Earth.cpp`
//! `EECommandLineOp`, `EEGameStateOp`, `ee_gamecpp`, `EEStartupOp`, `EECore10OpD` host cases).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64
#![allow(clippy::too_many_lines)]

#[cfg(not(test))]
pub(crate) use imp::*;
#[cfg(test)]
pub(crate) use stubs::*;

#[cfg(test)]
mod stubs {
    use core::ffi::c_void;

    use super::super::P;

    pub(crate) fn data_path_find_file(_: P, _: &mut P) -> i32 {
        0
    }
    pub(crate) fn st_player_is_local_name(_: P, _: bool) -> bool {
        false
    }
    pub(crate) fn message_show_error(_: P, _: P) {}
    pub(crate) fn window_resize(_: u32, _: u32) {}
    pub(crate) fn display_logical_size(_: &mut i32, _: &mut i32) -> i32 {
        0
    }
    pub(crate) fn game_size_from_preferences() {}
    pub(crate) fn screen_mode_count(_: u32) -> u32 {
        0
    }
    pub(crate) fn screen_set_mode(_: u32, _: u32) {}
    pub(crate) fn screen_current_mode_index() -> i64 {
        0
    }
    pub(crate) fn fs_path_add_archive(_: P, _: P) {}
    pub(crate) fn data_archive_present() -> bool {
        false
    }
    pub(crate) fn pl_add_pending_units(_: P, _: bool, _: bool) {}
    pub(crate) fn mouse_pointer_post_surface() {}
    pub(crate) fn mouse_set_window_bounds() {}
    pub(crate) fn gfx_effects_sort_media() {}
    pub(crate) fn screen_current_mode(_: u32, _: *mut c_void) {}
    pub(crate) fn screen_mode(_: u32, _: u32, _: *mut c_void) {}
    pub(crate) fn screen_desktop_rect(_: *mut f32) {}
    pub(crate) fn ui_set_border_colors(_: [f32; 3], _: [f32; 3]) {}
    pub(crate) fn window_client_origin(_: *mut c_void) {}
    pub(crate) fn new_music_manager() {}
    pub(crate) fn music_manager_delete() {}
    pub(crate) fn new_data_preloading() {}
    pub(crate) fn preload_delete() {}
    pub(crate) fn new_user_interface() {}
    pub(crate) fn user_interface_delete() {}
    pub(crate) fn w_delete_influence(_: P) {}
    pub(crate) fn w_create_influence_table(_: P, _: P) {}
    pub(crate) fn st_delete_effects(_: P) {}
    pub(crate) fn w_set_effect_manager(_: P, _: P) {}
    pub(crate) fn campaign_progress_delete(_: P) {}
    pub(crate) fn campaign_restore_civilization(_: P, _: P) {}
    pub(crate) fn tech_apply_saved(_: P) {}
    pub(crate) fn minimap_delete() {}
    pub(crate) fn pref_set_rasterizer_name() {}
    pub(crate) fn rasterizer_is_preferred() -> bool {
        false
    }
    pub(crate) fn rast_activate_screen(_: bool, _: u32) -> i64 {
        0
    }
    pub(crate) fn screen_capture() -> i64 {
        0
    }
    pub(crate) fn screen_release_window() {}
    pub(crate) fn st_new_environment_manager() -> P {
        0
    }
    pub(crate) fn st_delete_scenario(_: P) {}
    pub(crate) fn w_delete_scenario(_: P) {}
    pub(crate) fn w_create_minimap(_: P, _: P) {}
    pub(crate) fn ge_initialize() -> i64 {
        0
    }
    pub(crate) fn new_texture_manager() {}
    pub(crate) fn delete_texture_manager() {}
    pub(crate) fn new_model_manager() {}
    pub(crate) fn delete_model_manager() {}
    pub(crate) fn create_game_window(_: f32, _: f32, _: u32, _: u32, _: u32) -> i64 {
        0
    }
    pub(crate) fn delete_game_window() {}
    pub(crate) fn font_create(_: P, _: bool, _: i64) -> P {
        0
    }
    pub(crate) fn st_delete_map(_: P) {}
    pub(crate) fn new_graphics() {}
}

#[cfg(not(test))]
mod imp {
    use core::ffi::c_void;
    use core::ptr::addr_of;

    use ee_base::fs::archive_obj::EeFsArchiveObj;
    use ee_base::fs::path_obj::EeFsPath;
    use ee_base::fs::spec::{EeFsSpec, EeFsString, TempSpec};
    use ee_base::ustring::{ee_ustring_startup_path, EeUStringObj, EeUWideStringObj};
    use ee_render::dx7::scrobj::{ee_dx7sc_current_mode_index, ee_dx7sc_flag, ee_dx7sc_mode_count, ee_dx7sc_set_mode};
    use ee_render::ge::cppobj;
    use ee_render::ge::smallobj::{ee_ge_win_resize, ee_ge_win_size};

    use super::super::global_objects as gobj;
    use super::super::globals as g;
    use super::super::records as rec;
    use super::super::{wstr, PtrVec, P};
    use crate::rts::ge_direct as ge;
    use crate::rts::minimap::EeRtsMiniMapFields;

    /// cbindgen:ignore
    mod sys {
        pub(crate) use crate::rts::minimap::ffi::ee_rts_minimap_construct;
        pub(crate) use crate::rts::minimap::ffi::ee_rts_minimap_destruct;
        pub(crate) use crate::rts::mouse_pointer::ee_rts_mouse_pointer_post;
        pub(crate) use crate::screens::ui_objects_ffi::ee_screens_ui_construct;
        pub(crate) use crate::screens::ui_objects_ffi::ee_screens_ui_destroy;

        pub(crate) use ee_base::plat_core::message::PlatMessageShow;
        pub(crate) use ee_base::plat_sdl::exports::PlatWindowGetDisplayLogicalSize;
        pub(crate) use ee_base::plat_sys::file::imp::PlatPathGetAttributes;
        pub(crate) use ee_render::gfx::geffect_table::ee_gfx_geffect_sort_media;
        pub(crate) use ee_render::gx::ffi::gx_game_size;
        pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_manager;
        pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_round;
        pub(crate) use ee_sim::units::player_econ::game::ee_units_player_virtual;
        pub(crate) use ee_sim::units::player_rest::game::ee_units_player_rest;
        pub(crate) use ee_ui::lle_hosts::ee_ui_font_table_host;
    }

    #[inline]
    fn ptr<T>(h: usize) -> *mut T {
        core::ptr::with_exposed_provenance_mut(h)
    }

    #[inline]
    fn cptr<T>(h: usize) -> *const T {
        core::ptr::with_exposed_provenance(h)
    }

    fn startup(directory: bool) -> *const EeFsString {
        ee_ustring_startup_path(directory) as *const EeFsString
    }

    struct TempUStr(EeFsString);
    impl TempUStr {
        fn from_bytes(b: &[u8]) -> Self {
            Self(EeFsString::from_bytes(b))
        }
    }
    impl Drop for TempUStr {
        fn drop(&mut self) {
            super::super::wstr::free_fs_str(&mut self.0);
        }
    }

    fn path_of(path: usize) -> *mut EeFsPath {
        super::super::cppobj_counted::<EeFsPath>(path)
    }

    fn ustring_global_bytes(g: *const c_void) -> &'static [u8] {
        wstr::narrow::obj(g as usize).bytes()
    }

    fn game_window_rust() -> *mut ee_render::ge::smallobj::EeGeWin {
        super::super::cppobj_plain(g::get!(gGameWindow) as usize)
    }

    fn screen_dx7_at(id: u32) -> *mut ee_render::dx7::scrobj::EeDx7Screen {
        let rast = g::get!(gRasterizer) as usize;
        ge::screen_dx7(ge::rs(rast, id).screen as usize)
    }

    enum AppCmd<'a> {
        DataPathFindFile(P, &'a mut P),
        StPlayerIsLocalName(P, bool),
        MessageShowError(P, P),
        WindowResize(u32, u32),
        DisplayLogicalSize(&'a mut i32, &'a mut i32),
        GameSizeFromPreferences,
        ScreenModeCount(u32),
        ScreenSetMode(u32, u32),
        ScreenCurrentModeIndex,
        FsPathAddArchive(P, P),
        DataArchivePresent,
        PlAddPendingUnits(P, bool, bool),
        MousePointerPostSurface,
        MouseSetWindowBounds,
        GfxEffectsSortMedia,
        ScreenCurrentMode(u32, *mut c_void),
        ScreenMode(u32, u32, *mut c_void),
        ScreenDesktopRect(*mut f32),
        UiSetBorderColors([f32; 3], [f32; 3]),
        WindowClientOrigin(*mut c_void),
        NewMusicManager,
        MusicManagerDelete,
        NewDataPreLoading,
        PreloadDelete,
        NewUserInterface,
        UserInterfaceDelete,
        WDeleteInfluence(P),
        WCreateInfluenceTable(P, P),
        StDeleteEffects(P),
        WSetEffectManager(P, P),
        CampaignProgressDelete(P),
        CampaignRestoreCivilization(P, P),
        TechApplySaved(P),
        MiniMapDelete,
        PrefSetRasterizerName,
        RasterizerIsPreferred,
        RastActivateScreen(bool, u32),
        ScreenCapture,
        ScreenReleaseWindow,
        StNewEnvironmentManager,
        StDeleteScenario(P),
        WDeleteScenario(P),
        WCreateMiniMap(P, P),
        GeInitialize,
        NewTextureManager,
        DeleteTextureManager,
        NewModelManager,
        DeleteModelManager,
        CreateGameWindow(f32, f32, u32, u32, u32),
        DeleteGameWindow,
        FontCreate(P, bool, i64),
        StDeleteMap(P),
        NewGraphics,
    }

    fn exec(cmd: AppCmd<'_>) -> i64 {
        // SAFETY: each arm operates on live game/startup/world objects owned by the game globals
        unsafe {
            match cmd {
                AppCmd::DataPathFindFile(name_h, out) => {
                    let name = TempUStr::from_bytes((*(cptr::<EeUWideStringObj>(name_h))).bytes());
                    let path = path_of(g::get!(gDataPath) as usize);
                    let mut dir = TempSpec::startup();
                    let mut spec: *mut EeFsSpec = core::ptr::null_mut();
                    let r = (*path).find_file(&name.0, &mut spec, &mut dir.0) as i64;
                    *out = spec as P;
                    r
                }
                AppCmd::StPlayerIsLocalName(pl, won) => {
                    let pl_name = (*ee_sim::units::player_objects::names_of(pl as u64)).mName.as_obj().string();
                    let other = if won {
                        wstr::obj(gobj::gWonPlayerName.0 as usize).string()
                    } else {
                        wstr::obj(gobj::gPlayerName.0 as usize).string()
                    };
                    (ee_base::plat_core::string::PlatMbsICmp(pl_name.cast(), other.cast()) == 0) as i64
                }
                AppCmd::MessageShowError(text_h, title_h) => {
                    let text = (*(cptr::<EeUWideStringObj>(text_h))).string();
                    let title = (*(cptr::<EeUWideStringObj>(title_h))).string();
                    // PLAT_MESSAGE_ERROR (1) | PLAT_MESSAGE_SYSTEM_MODAL (4) | PLAT_MESSAGE_FOREGROUND (8)
                    sys::PlatMessageShow(text, title, 1 | 4 | 8);
                    0
                }
                AppCmd::WindowResize(w, h) => {
                    ee_ge_win_resize(game_window_rust(), w, h);
                    0
                }
                AppCmd::DisplayLogicalSize(w, h) => {
                    sys::PlatWindowGetDisplayLogicalSize(core::ptr::null_mut(), w, h) as i64
                }
                AppCmd::GameSizeFromPreferences => {
                    let pr = gobj::settings();
                    sys::gx_game_size(
                        (*pr).mUIScale as u32,
                        !(*pr).mFullScreen,
                        core::ptr::addr_of_mut!((*pr).mGameWindowWidth),
                        core::ptr::addr_of_mut!((*pr).mGameWindowHeight),
                    );
                    0
                }
                AppCmd::ScreenModeCount(sid) => ee_dx7sc_mode_count(screen_dx7_at(sid)) as i64,
                AppCmd::ScreenSetMode(sid, idx) => {
                    ee_dx7sc_set_mode(screen_dx7_at(sid), idx);
                    0
                }
                AppCmd::ScreenCurrentModeIndex => {
                    ee_dx7sc_current_mode_index(screen_dx7_at(gobj::with_pref(|p| p.mScreenID as u32))) as i64
                }
                AppCmd::FsPathAddArchive(p, arch) => {
                    (*path_of(p)).add_archive(&*cptr::<EeFsArchiveObj>(arch), true);
                    0
                }
                AppCmd::DataArchivePresent => {
                    let mut path = (*startup(false)).bytes().to_vec();
                    path.extend_from_slice((*startup(true)).bytes());
                    path.extend_from_slice(b"data\\data");
                    path.extend_from_slice(ustring_global_bytes(addr_of!(gobj::gU530B88).cast()));
                    path.push(0);
                    (sys::PlatPathGetAttributes(path.as_ptr().cast()) != u32::MAX) as i64
                }
                AppCmd::PlAddPendingUnits(pl, a, b) => {
                    let lists = &mut *(*ee_sim::units::player_objects::objects_of(pl as u64)).mGroupLists.as_ptr();
                    crate::rts::units::ffi::ee_rts_eeplayer_add_pending_units(ptr(pl), lists, a, b);
                    0
                }
                AppCmd::MousePointerPostSurface => {
                    let sid = gobj::with_pref(|p| p.mScreenID as u32);
                    let surf = super::super::rast::rast_on(sid).primary_surface();
                    sys::ee_rts_mouse_pointer_post(0x405, surf);
                    0
                }
                AppCmd::MouseSetWindowBounds => {
                    let win = g::get!(gGameWindow) as usize;
                    let w = ee_ge_win_size(cppobj::plain(win), false) as f32;
                    let h = ee_ge_win_size(cppobj::plain(win), true) as f32;
                    let mouse = g::get!(gMouse) as *mut crate::rts::mouse::EeRtsMouseFields;
                    (*mouse).mBounds = ee_base::records::GeRectangle { left: 0.0, top: 0.0, right: w, bottom: h };
                    0
                }
                AppCmd::GfxEffectsSortMedia => {
                    let media = ee_data::db_tables::media().snapshot();
                    sys::ee_gfx_geffect_sort_media(&media);
                    0
                }
                AppCmd::ScreenCurrentMode(sid, out) => {
                    let scr = super::super::rast::screen_dx7(super::super::rast::rast_on(sid).screen_object());
                    let mode = ee_render::dx7::scrobj::ee_dx7sc_current_mode(scr);
                    *(out as *mut ee_render::dx7::screen::VideoMode) = *mode;
                    0
                }
                AppCmd::ScreenMode(sid, idx, out) => {
                    let scr = super::super::rast::screen_dx7(super::super::rast::rast_on(sid).screen_object());
                    let mode = ee_render::dx7::scrobj::ee_dx7sc_mode(scr, idx);
                    *(out as *mut ee_render::dx7::screen::VideoMode) = *mode;
                    0
                }
                AppCmd::ScreenDesktopRect(out) => {
                    let sid = gobj::with_pref(|p| p.mScreenID as u32);
                    let scr = super::super::rast::screen_dx7(super::super::rast::rast_on(sid).screen_object());
                    let rect = ee_render::dx7::scrobj::ee_dx7sc_desktop_rectangle(scr);
                    core::ptr::copy_nonoverlapping(rect, out, 4);
                    0
                }
                AppCmd::UiSetBorderColors(d, l) => {
                    let dark = [d[0], d[1], d[2], 1.0f32];
                    let light = [l[0], l[1], l[2], 1.0f32];
                    ee_ui::lle_control::ee_ui_set_border_colors(dark.as_ptr(), light.as_ptr());
                    0
                }
                AppCmd::WindowClientOrigin(out) => {
                    let origin = *ee_render::ge::smallobj::ee_ge_win_origin(game_window_rust());
                    *(out as *mut ee_base::math::types::Ge2DPoint) = origin;
                    0
                }
                AppCmd::NewMusicManager => {
                    let mut m = Box::new(core::mem::zeroed::<super::super::music_io::EeGamecppMusicMembers>());
                    m.mConductor = ee_audio::sound::mixerobj::ee_sound_mixer_conductor(g::get!(gConductor) as usize)
                        as *mut c_void;
                    let ptr = Box::into_raw(m) as *mut c_void;
                    super::super::music_io::ee_gamecpp_music_init(ptr, 0);
                    g::set!(gMusicManager, ptr);
                    0
                }
                AppCmd::MusicManagerDelete => {
                    let ptr = g::swap!(gMusicManager, core::ptr::null_mut());
                    if !ptr.is_null() {
                        super::super::music_io::ee_gamecpp_music_destroy(ptr);
                        drop(Box::from_raw(ptr as *mut super::super::music_io::EeGamecppMusicMembers));
                    }
                    0
                }
                AppCmd::NewDataPreLoading => {
                    let ptr =
                        Box::into_raw(Box::new(core::mem::zeroed::<crate::preload::EePreloadFields>())) as *mut c_void;
                    crate::preload::ee_preload_construct(ptr, 0);
                    g::set!(gDataPreLoading, ptr);
                    0
                }
                AppCmd::PreloadDelete => {
                    let ptr = g::swap!(gDataPreLoading, core::ptr::null_mut());
                    if !ptr.is_null() {
                        crate::preload::ee_preload_destruct(ptr);
                        drop(Box::from_raw(ptr as *mut crate::preload::EePreloadFields));
                    }
                    0
                }
                AppCmd::NewUserInterface => {
                    let ptr = Box::into_raw(Box::new(core::mem::zeroed::<
                        crate::screens::ui_objects::EeScreensUserInterfaceFields,
                    >()))
                    .cast();
                    sys::ee_screens_ui_construct(ptr);
                    g::set!(gUserInterface, ptr.cast());
                    0
                }
                AppCmd::UserInterfaceDelete => {
                    let ptr = g::swap!(gUserInterface, core::ptr::null_mut());
                    if !ptr.is_null() {
                        sys::ee_screens_ui_destroy(ptr.cast());
                        drop(Box::from_raw(ptr as *mut crate::screens::ui_objects::EeScreensUserInterfaceFields));
                    }
                    0
                }
                AppCmd::WDeleteInfluence(w) => {
                    let tbl = rec::world(w).mInfluenceTable as *mut InfluenceTableObj;
                    if !tbl.is_null() {
                        let b = Box::from_raw(tbl);
                        ee_sim::cp::ffi::ee_cp_influence_free(b.table);
                    }
                    0
                }
                AppCmd::WCreateInfluenceTable(w, map_h) => {
                    let old = rec::world(w).mInfluenceTable as *mut InfluenceTableObj;
                    if !old.is_null() {
                        let b = Box::from_raw(old);
                        ee_sim::cp::ffi::ee_cp_influence_free(b.table);
                    }
                    let map_size = crate::rts::map::map_ref(map_h).rts.mSize;
                    let num_players = rec::world_rts(w).mNumPlayers;
                    let new_tbl = Box::into_raw(Box::new(InfluenceTableObj {
                        table: ee_sim::cp::ffi::ee_cp_influence_new(map_size as u32, 9, num_players as u32),
                        region_size: 9,
                        num_players,
                    }));
                    rec::world(w).mInfluenceTable = new_tbl.cast();
                    0
                }
                AppCmd::StDeleteEffects(p) => {
                    if p != 0 {
                        let b = Box::from_raw(p as *mut *mut ee_render::gfx::ffi_manager::EeGfxEffectManager);
                        ee_render::gfx::ffi_manager::ee_gfx_manager_free(*b);
                    }
                    0
                }
                AppCmd::WSetEffectManager(w, mgr) => {
                    let old = rec::world(w).mEffectManager as *mut *mut ee_render::gfx::ffi_manager::EeGfxEffectManager;
                    if !old.is_null() {
                        let b = Box::from_raw(old);
                        ee_render::gfx::ffi_manager::ee_gfx_manager_free(*b);
                    }
                    rec::world(w).mEffectManager = ptr(mgr);
                    0
                }
                AppCmd::CampaignProgressDelete(p) => {
                    if p != 0 {
                        let b = Box::from_raw(p as *mut *mut crate::campaign::EeCampaignProgress);
                        crate::campaign::ee_campaign_progress_free(*b);
                    }
                    0
                }
                AppCmd::CampaignRestoreCivilization(prog_h, st_h) => {
                    let prog = *(prog_h as *const *mut crate::campaign::EeCampaignProgress);
                    let opts = rec::state_options_ptr(st_h);
                    let camp = wstr::obj(opts.wrapping_add(gobj::OPT_CAMPAIGN_NAME)).string();
                    let scen = wstr::obj(opts.wrapping_add(gobj::OPT_SCENARIO_NAME)).string();
                    let csum = rec::state_options(st_h).mCampaignChecksum;
                    crate::campaign::ee_campaign_progress_restore(prog, c"default".as_ptr(), camp, scen, csum);
                    0
                }
                AppCmd::TechApplySaved(p) => {
                    ee_sim::tech::nodes::ee_tech_walk_tree(
                        ptr(p),
                        crate::tech_tree::host::ee_gamecpp_tech_host,
                        ee_sim::tech::nodes::EeTechTreeOp::ApplySavedState,
                        ptr(p),
                        i32::from(rec::g_fields().mLoadingSavedGame),
                        1,
                        core::ptr::null_mut(),
                    );
                    0
                }
                AppCmd::MiniMapDelete => {
                    let ptr = g::get!(gMiniMap) as *mut EeRtsMiniMapFields;
                    if !ptr.is_null() {
                        super::super::minimap::free_rust((*ptr).mRust);
                        sys::ee_rts_minimap_destruct(ptr.cast());
                        drop(Box::from_raw(ptr));
                    }
                    0
                }
                AppCmd::PrefSetRasterizerName => {
                    let rast = g::get!(gRasterizer) as *const *mut ee_render::ge::rastobj::EeGeRasterizer;
                    let rname = ee_render::ge::rastobj::ee_ge_rast_get(*rast, ee_render::ge::rastobj::EeGeRastVal::Name)
                        as *const EeUStringObj;
                    let dst =
                        (addr_of!(gobj::gGamePreferences) as usize + gobj::SET_RASTERIZER_NAME) as *mut EeUStringObj;
                    (*dst).assign_bytes((*rname).bytes());
                    0
                }
                AppCmd::RasterizerIsPreferred => {
                    let rast = g::get!(gRasterizer) as *const *mut ee_render::ge::rastobj::EeGeRasterizer;
                    let rname = ee_render::ge::rastobj::ee_ge_rast_get(*rast, ee_render::ge::rastobj::EeGeRastVal::Name)
                        as *const EeUStringObj;
                    let pref =
                        (addr_of!(gobj::gGamePreferences) as usize + gobj::SET_RASTERIZER_NAME) as *const EeUStringObj;
                    let a_ptr = (*rname).string();
                    let b_ptr = (*pref).string();
                    let eq = if a_ptr.is_null() || b_ptr.is_null() {
                        a_ptr.is_null() && b_ptr.is_null()
                    } else {
                        (*rname).bytes() == (*pref).bytes()
                    };
                    i64::from(eq)
                }
                AppCmd::RastActivateScreen(full, format) => {
                    let rast = g::get!(gRasterizer) as *const [*mut c_void; 2];
                    let dx7 = (*rast)[1] as *mut ee_render::dx7::rastobj::EeDx7Rasterizer;
                    let win = g::get!(gGameWindow);
                    let win_rust = game_window_rust();
                    let (sid, mode) = gobj::with_pref(|p| (p.mScreenID as u32, p.mScreenMode as u32));
                    ee_render::dx7::rastobj::ee_dx7r_activate_screen(
                        dx7,
                        sid,
                        g::get!(gTextureManager),
                        win,
                        ee_ge_win_size(win_rust, false) as u32,
                        ee_ge_win_size(win_rust, true) as u32,
                        mode,
                        full,
                        format,
                    ) as i64
                }
                AppCmd::ScreenCapture => {
                    let (sid, full) = gobj::with_pref(|p| (p.mScreenID as u32, p.mFullScreen));
                    ee_render::dx7::scrobj::ee_dx7sc_capture(screen_dx7_at(sid), g::get!(gGameWindow), full) as i64
                }
                AppCmd::ScreenReleaseWindow => {
                    let sid = gobj::with_pref(|p| p.mScreenID as u32);
                    ee_render::dx7::scrobj::ee_dx7sc_release(screen_dx7_at(sid), g::get!(gGameWindow));
                    0
                }
                AppCmd::StNewEnvironmentManager => {
                    let obj = Box::into_raw(Box::new(core::mem::zeroed::<ee_sim::records::EeEnvironmentFields>()));
                    super::super::weather::ee_gamecpp_env_init(obj.cast());
                    obj as usize as i64
                }
                AppCmd::StDeleteScenario(p) | AppCmd::WDeleteScenario(p) => {
                    let target =
                        if matches!(cmd, AppCmd::WDeleteScenario(_)) { rec::world(p).mScenarioManager as P } else { p };
                    if target != 0 {
                        let mut obj = super::super::take_boxed::<ScenarioManagerObj>(target);
                        sys::ee_scenario_en_round(
                            core::ptr::from_mut(&mut *obj).cast(),
                            ee_sim::scenario::entry::EE_SCENARIO_MN_DESTROY,
                            core::ptr::null(),
                            0,
                            0,
                        );
                        ee_sim::scenario::manager::ee_scenario_lists_free(obj.fields.mLists.cast());
                        obj.messages.free();
                        obj.data.free();
                        obj.data.mExportFileName.free();
                        obj.data.mLastChatText.free();
                        for s in &mut obj.media_strings {
                            s.free();
                        }
                    }
                    0
                }
                AppCmd::WCreateMiniMap(w, st_h) => {
                    let old = g::get!(gMiniMap) as *mut EeRtsMiniMapFields;
                    if !old.is_null() {
                        super::super::minimap::free_rust((*old).mRust);
                        sys::ee_rts_minimap_destruct(old.cast());
                        drop(Box::from_raw(old));
                    }
                    let mm = Box::into_raw(Box::new(core::mem::zeroed::<EeRtsMiniMapFields>()));
                    let rast = ee_render::ge::rastobj::ee_ge_rast_active() as usize;
                    let screen_idx = *(gobj::gScreenIndex.0 as *const u32);
                    let screen = ge::rs(rast, screen_idx).screen;
                    let state = cptr::<ee_sim::records::EeGameStateFields>(st_h);
                    let player = super::super::state::ee_gamecpp_state_player((*state).mLocalPlayer);
                    sys::ee_rts_minimap_construct(mm.cast(), player, screen);
                    super::super::minimap::ee_gamecpp_minimap_construct(mm.cast(), core::ptr::null_mut());
                    g::set!(gMiniMap, mm.cast());
                    let map = (*(cptr::<ee_sim::records::EeRtsWorldFields>(w))).mMap;
                    super::super::minimap::ee_gamecpp_minimap_set_map(mm.cast(), map.cast());
                    crate::screens::mini_map_calls::ffi::ee_screens_mm_update(mm as usize);
                    0
                }
                AppCmd::GeInitialize => ee_render::ge::startup::ee_ge_initialize(g::get!(gInstance)) as i64,
                AppCmd::NewTextureManager => {
                    let slot =
                        Box::into_raw(Box::new(core::ptr::null_mut::<ee_render::ge::texobj::EeGeTextureManager>()));
                    *slot = ee_render::ge::game_hosts::ee_ge_game_texman_new(slot.cast(), g::get!(gDataPath));
                    g::set!(gTextureManager, slot.cast());
                    0
                }
                AppCmd::DeleteTextureManager => {
                    let old = g::swap!(gTextureManager, core::ptr::null_mut());
                    if !old.is_null() {
                        let slot = old as *mut *mut ee_render::ge::texobj::EeGeTextureManager;
                        ee_render::ge::texobj::ee_ge_texman_free(*slot);
                        drop(Box::from_raw(slot));
                    }
                    0
                }
                AppCmd::NewModelManager => {
                    let slot =
                        Box::into_raw(Box::new(core::ptr::null_mut::<ee_render::ge::manobj::EeGeModelManager>()));
                    *slot = ee_render::ge::game_hosts::ee_ge_game_modman_new(slot.cast(), g::get!(gDataPath));
                    g::set!(gModelManager, slot.cast());
                    0
                }
                AppCmd::DeleteModelManager => {
                    let old = g::swap!(gModelManager, core::ptr::null_mut());
                    if !old.is_null() {
                        let slot = old as *mut *mut ee_render::ge::manobj::EeGeModelManager;
                        ee_render::ge::manobj::ee_ge_modman_free(*slot);
                        drop(Box::from_raw(slot));
                    }
                    0
                }
                AppCmd::CreateGameWindow(x, y, w, h, flags) => {
                    let mut win = g::get!(gGameWindow);
                    let r = ee_render::ge::game_hosts::ee_dx7sc_game_create_window(
                        x,
                        y,
                        w,
                        h,
                        c"Empire Earth: The Art of Conquest".as_ptr(),
                        flags,
                        &mut win,
                    ) as i64;
                    g::set!(gGameWindow, win);
                    r
                }
                AppCmd::DeleteGameWindow => {
                    let win = g::swap!(gGameWindow, core::ptr::null_mut());
                    ee_render::ge::game_hosts::ge_win_delete(win);
                    0
                }
                AppCmd::FontCreate(name_h, bold, size) => ee_ui::fonttableobj::ee_ui_font_tables(
                    ee_ui::fonttableobj::EeUiFontsCall::FindOrCreateFont,
                    name_h as isize,
                    bold as isize,
                    2,
                    size as isize,
                    Some(sys::ee_ui_font_table_host),
                ) as i64,
                AppCmd::StDeleteMap(p) => {
                    super::super::map_more::map_delete(ptr(p));
                    0
                }
                AppCmd::NewGraphics => {
                    let sid = gobj::with_pref(|p| p.mScreenID as u32);
                    let obj = Box::into_raw(Box::new(core::mem::zeroed::<crate::rts::graphics::EeRtsGraphicsFields>()));
                    crate::rts::graphics::construct_direct(
                        obj as usize,
                        g::get!(gRasterizer) as usize,
                        sid,
                        g::get!(gMouse) as usize,
                        g::get!(gUIManager) as usize,
                        ee_dx7sc_flag(screen_dx7_at(sid), 1),
                        0,
                    );
                    g::set!(gGraphics, obj.cast());
                    0
                }
            }
        }
    }

    pub(crate) fn data_path_find_file(name: P, out: &mut P) -> i32 {
        exec(AppCmd::DataPathFindFile(name, out)) as i32
    }
    pub(crate) fn st_player_is_local_name(pl: P, won: bool) -> bool {
        exec(AppCmd::StPlayerIsLocalName(pl, won)) != 0
    }
    pub(crate) fn message_show_error(text: P, title: P) {
        exec(AppCmd::MessageShowError(text, title));
    }
    pub(crate) fn window_resize(w: u32, h: u32) {
        exec(AppCmd::WindowResize(w, h));
    }
    pub(crate) fn display_logical_size(w: &mut i32, h: &mut i32) -> i32 {
        exec(AppCmd::DisplayLogicalSize(w, h)) as i32
    }
    pub(crate) fn game_size_from_preferences() {
        exec(AppCmd::GameSizeFromPreferences);
    }
    pub(crate) fn screen_mode_count(sid: u32) -> u32 {
        exec(AppCmd::ScreenModeCount(sid)) as u32
    }
    pub(crate) fn screen_set_mode(sid: u32, idx: u32) {
        exec(AppCmd::ScreenSetMode(sid, idx));
    }
    pub(crate) fn screen_current_mode_index() -> i64 {
        exec(AppCmd::ScreenCurrentModeIndex)
    }
    pub(crate) fn fs_path_add_archive(path: P, archive: P) {
        exec(AppCmd::FsPathAddArchive(path, archive));
    }
    pub(crate) fn data_archive_present() -> bool {
        exec(AppCmd::DataArchivePresent) != 0
    }
    pub(crate) fn pl_add_pending_units(pl: P, a: bool, b: bool) {
        exec(AppCmd::PlAddPendingUnits(pl, a, b));
    }
    pub(crate) fn mouse_pointer_post_surface() {
        exec(AppCmd::MousePointerPostSurface);
    }
    pub(crate) fn mouse_set_window_bounds() {
        exec(AppCmd::MouseSetWindowBounds);
    }
    pub(crate) fn gfx_effects_sort_media() {
        exec(AppCmd::GfxEffectsSortMedia);
    }
    pub(crate) fn screen_current_mode(sid: u32, out: *mut c_void) {
        exec(AppCmd::ScreenCurrentMode(sid, out));
    }
    pub(crate) fn screen_mode(sid: u32, idx: u32, out: *mut c_void) {
        exec(AppCmd::ScreenMode(sid, idx, out));
    }
    pub(crate) fn screen_desktop_rect(out: *mut f32) {
        exec(AppCmd::ScreenDesktopRect(out));
    }
    pub(crate) fn ui_set_border_colors(dark: [f32; 3], light: [f32; 3]) {
        exec(AppCmd::UiSetBorderColors(dark, light));
    }
    pub(crate) fn window_client_origin(out: *mut c_void) {
        exec(AppCmd::WindowClientOrigin(out));
    }
    pub(crate) fn new_music_manager() {
        exec(AppCmd::NewMusicManager);
    }
    pub(crate) fn music_manager_delete() {
        exec(AppCmd::MusicManagerDelete);
    }
    pub(crate) fn new_data_preloading() {
        exec(AppCmd::NewDataPreLoading);
    }
    pub(crate) fn preload_delete() {
        exec(AppCmd::PreloadDelete);
    }
    pub(crate) fn new_user_interface() {
        exec(AppCmd::NewUserInterface);
    }
    pub(crate) fn user_interface_delete() {
        exec(AppCmd::UserInterfaceDelete);
    }
    pub(crate) fn w_delete_influence(w: P) {
        exec(AppCmd::WDeleteInfluence(w));
    }
    pub(crate) fn w_create_influence_table(w: P, map: P) {
        exec(AppCmd::WCreateInfluenceTable(w, map));
    }
    pub(crate) fn st_delete_effects(p: P) {
        exec(AppCmd::StDeleteEffects(p));
    }
    pub(crate) fn w_set_effect_manager(w: P, mgr: P) {
        exec(AppCmd::WSetEffectManager(w, mgr));
    }
    pub(crate) fn campaign_progress_delete(p: P) {
        exec(AppCmd::CampaignProgressDelete(p));
    }
    pub(crate) fn campaign_restore_civilization(prog: P, st: P) {
        exec(AppCmd::CampaignRestoreCivilization(prog, st));
    }
    pub(crate) fn tech_apply_saved(p: P) {
        exec(AppCmd::TechApplySaved(p));
    }
    pub(crate) fn minimap_delete() {
        exec(AppCmd::MiniMapDelete);
    }
    pub(crate) fn pref_set_rasterizer_name() {
        exec(AppCmd::PrefSetRasterizerName);
    }
    pub(crate) fn rasterizer_is_preferred() -> bool {
        exec(AppCmd::RasterizerIsPreferred) != 0
    }
    pub(crate) fn rast_activate_screen(full: bool, format: u32) -> i64 {
        exec(AppCmd::RastActivateScreen(full, format))
    }
    pub(crate) fn screen_capture() -> i64 {
        exec(AppCmd::ScreenCapture)
    }
    pub(crate) fn screen_release_window() {
        exec(AppCmd::ScreenReleaseWindow);
    }
    pub(crate) fn st_new_environment_manager() -> P {
        exec(AppCmd::StNewEnvironmentManager) as P
    }
    pub(crate) fn st_delete_scenario(p: P) {
        exec(AppCmd::StDeleteScenario(p));
    }
    pub(crate) fn w_delete_scenario(w: P) {
        exec(AppCmd::WDeleteScenario(w));
    }
    pub(crate) fn w_create_minimap(w: P, st: P) {
        exec(AppCmd::WCreateMiniMap(w, st));
    }
    pub(crate) fn ge_initialize() -> i64 {
        exec(AppCmd::GeInitialize)
    }
    pub(crate) fn new_texture_manager() {
        exec(AppCmd::NewTextureManager);
    }
    pub(crate) fn delete_texture_manager() {
        exec(AppCmd::DeleteTextureManager);
    }
    pub(crate) fn new_model_manager() {
        exec(AppCmd::NewModelManager);
    }
    pub(crate) fn delete_model_manager() {
        exec(AppCmd::DeleteModelManager);
    }
    pub(crate) fn create_game_window(x: f32, y: f32, w: u32, h: u32, flags: u32) -> i64 {
        exec(AppCmd::CreateGameWindow(x, y, w, h, flags))
    }
    pub(crate) fn delete_game_window() {
        exec(AppCmd::DeleteGameWindow);
    }
    pub(crate) fn font_create(name: P, bold: bool, size: i64) -> P {
        exec(AppCmd::FontCreate(name, bold, size)) as P
    }
    pub(crate) fn st_delete_map(p: P) {
        exec(AppCmd::StDeleteMap(p));
    }
    pub(crate) fn new_graphics() {
        exec(AppCmd::NewGraphics);
    }

    #[repr(C)]
    pub(crate) struct ScenarioManagerObj {
        fields: ee_sim::scenario::manager::EeScenarioManagerFields,
        k008: crate::app::camera::EeAppCameraKey,
        data: ee_sim::scenario::elements::EeScenarioManagerData,
        messages: ee_sim::scenario::elements::EeScenarioMessages,
        media_strings: [EeUWideStringObj; 7],
    }

    pub(crate) fn scenario_manager_new() -> *mut ScenarioManagerObj {
        let mut obj: ScenarioManagerObj = super::super::mem_zeroed();
        obj.k008.mT00 = ee_base::math::types::GeTransformation::IDENTITY;
        obj.k008.mT40 = ee_base::math::types::GeTransformation::IDENTITY;
        obj.data.mExportFileName = EeUWideStringObj::new();
        obj.data.mLastChatText = EeUWideStringObj::new();
        for s in &mut obj.media_strings {
            *s = EeUWideStringObj::new();
        }
        obj.fields.mTimedEffects = ee_sim::scenario::ffi::ee_scenario_timed_new().cast();
        obj.fields.mLists = ee_sim::scenario::manager::ee_scenario_lists_new().cast();
        let ptr = Box::into_raw(Box::new(obj));
        sys::ee_scenario_en_manager(ptr.cast(), ee_sim::scenario::entry::EE_SCENARIO_MN_RESET);
        ptr
    }

    /// Rust-owned `std::vector<T>`-layout buffer (`{ begin, end, cap_end }`), compatible with `{ begin, end }` readers.
    /// cbindgen:ignore
    pub fn ee_units_uu_host_tiles_new() -> u64 {
        Box::into_raw(Box::new(PtrVec::<[i32; 2]>::new())) as usize as u64
    }

    /// cbindgen:ignore
    pub fn ee_units_uu_host_tiles_delete(tiles: u64) {
        if tiles != 0 {
            drop(super::super::take_boxed::<PtrVec<[i32; 2]>>(tiles as usize));
        }
    }

    /// cbindgen:ignore
    pub fn ee_units_uu_host_tiles_set(out: u64, slice: &[[i32; 2]]) {
        rec::at_head_mut::<PtrVec<[i32; 2]>>(out as usize, 0).assign(slice);
    }

    /// cbindgen:ignore
    pub fn ee_units_uu_host_units_new() -> u64 {
        Box::into_raw(Box::new(PtrVec::<usize>::new())) as usize as u64
    }

    /// cbindgen:ignore
    pub fn ee_units_uu_host_units_delete(units: u64) {
        if units != 0 {
            drop(super::super::take_boxed::<PtrVec<usize>>(units as usize));
        }
    }

    /// cbindgen:ignore
    pub fn ee_units_uu_host_units_set(out: u64, units: &[u64]) {
        rec::at_head_mut::<PtrVec<usize>>(out as usize, 0).with_vec(|buf| {
            buf.clear();
            buf.reserve(units.len());
            for &u in units {
                buf.push(u as usize);
            }
        });
    }

    #[repr(C)]
    struct InfluenceTableObj {
        table: *mut ee_sim::cp::influence::EeCpInfluence,
        region_size: i32,
        num_players: u32,
    }

    /// `EEWorld::CheckGameOver`'s host (was `ee_units_game_over_host` in `Empire Earth.cpp`).
    /// cbindgen:ignore
    pub fn ee_units_game_over_host(op: i32, a: i64, b: i64) -> i64 {
        use ee_sim::units::game_over_host::*;
        match op {
            EE_UNITS_GAME_OVER_DEFEAT_RULE => {
                i64::from(ee_data::ffi::game_rules().game_options.defeat_without_recovery)
            }
            EE_UNITS_GAME_OVER_TEAM_STATE => crate::civilization::ee_gamecpp_wonder_state(a as usize) as i64,
            EE_UNITS_GAME_OVER_IS_HUMAN => {
                let pl = rec::g_player(a as usize);
                i64::from(
                    ee_sim::units::player_kind::kind_of(pl as u64)
                        == ee_sim::units::player_kind::EeUnitsPlayerKindTag::Human,
                )
            }
            EE_UNITS_GAME_OVER_REMOVE => {
                crate::gamecpp::world::ee_gamecpp_world_remove_player(rec::g_world() as *mut c_void, b != 0, a as u32);
                0
            }
            EE_UNITS_GAME_OVER_SET_RESULT => {
                let pl = rec::g_player(a as usize);
                sys::ee_units_player_rest(
                    pl as *mut c_void,
                    ee_sim::units::player_rest::EE_UNITS_PLAYER_REST_SET_GAME_RESULT,
                    0,
                    b as i32 as i64,
                    0,
                );
                0
            }
            EE_UNITS_GAME_OVER_CAN_TRAIN => {
                let pl = rec::g_player(a as usize);
                let tech = super::super::pobj(pl).mTechnologies;
                let citizen = if tech.is_null() {
                    core::ptr::null_mut()
                } else {
                    crate::tech_tree::objects::ee_gamecpp_tech_obj_get(
                        tech.cast(),
                        ee_sim::tech_tree_ids::EETechTreeTechID::kTechCitizen as i32,
                    )
                };
                if citizen.is_null() {
                    1
                } else if let Some(refs) = ee_sim::units::player::refs_of(pl as u64) {
                    i64::from(
                        sys::ee_units_player_virtual(
                            &refs,
                            ee_sim::units::player::EE_UNITS_PLAYER_CAN_AFFORD,
                            citizen,
                            ee_sim::unit_ids::EEUnitTypeID::kUnitTypeCitizen as i64,
                            1,
                            true,
                        ) != 0,
                    )
                } else {
                    0
                }
            }
            _ => 0,
        }
    }
}
