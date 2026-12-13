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

    use super::super::P;

    pub(crate) fn data_path_find_file(_: P, _: &mut P) -> i32 {
        0
    }
    pub(crate) fn st_player_is_local_name(_: P) -> bool {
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
    pub(crate) fn data_archive_present() -> bool {
        false
    }
    pub(crate) fn pl_add_pending_units(_: P, _: bool, _: bool) {}
    pub(crate) fn mouse_pointer_post_surface() {}
    pub(crate) fn mouse_set_window_bounds() {}
    pub(crate) fn gfx_effects_sort_media() {}
    pub(crate) fn screen_mode(_: u32, _: Option<u32>) -> ee_render::dx7::screen::VideoMode {
        Default::default()
    }
    pub(crate) fn screen_desktop_rect() -> ee_base::math::types::GeRectangle {
        Default::default()
    }
    pub(crate) fn window_client_origin() -> ee_base::math::types::Ge2DPoint {
        Default::default()
    }
    pub(crate) fn new_data_preloading() {}
    pub(crate) fn preload_delete() {}
    pub(crate) fn new_user_interface() {}
    pub(crate) fn user_interface_delete() {}
    pub(crate) fn w_delete_influence(_: P) {}
    pub(crate) fn w_create_influence_table(_: P, _: P) {}
    pub(crate) fn st_delete_effects(_: P) {}
    pub(crate) fn w_set_effect_manager(_: P, _: P) {}
    pub(crate) fn tech_apply_saved(_: P) {}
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
    pub(crate) fn w_create_minimap(_: P) {}
    pub(crate) fn ge_initialize() -> i64 {
        0
    }
    pub(crate) fn create_game_window(_: f32, _: f32, _: u32, _: u32, _: u32) -> i64 {
        0
    }
    pub(crate) fn delete_game_window() {}
    pub(crate) fn st_delete_map(_: P) {}
    pub(crate) fn new_graphics() {}
}

#[cfg(not(test))]
mod imp {
    use core::ffi::c_void;
    use core::ptr::addr_of;

    use ee_base::fs::path_obj::EeFsPath;
    use ee_base::fs::spec::{EeFsSpec, EeFsString, TempSpec};
    use ee_base::ustring::{ee_ustring_startup_path, EeUStringObj};
    use ee_render::dx7::gx::{RawGx, RawHost};
    use ee_render::ge::cppobj;
    use ee_render::ge::smallobj::{ee_ge_win_resize, ee_ge_win_size};

    use super::super::global_objects as gobj;
    use super::super::globals as g;
    use super::super::rast::rast_on;
    use super::super::records as rec;
    use super::super::{wstr, P};

    /// cbindgen:ignore
    mod sys {
        pub(crate) use crate::rts::mouse_pointer::ee_rts_mouse_pointer_post;
        pub(crate) use crate::screens::ui_objects_ffi::ee_screens_ui_construct;
        pub(crate) use crate::screens::ui_objects_ffi::ee_screens_ui_destroy;

        pub(crate) use ee_base::plat_core::message::PlatMessageShow;
        pub(crate) use ee_base::plat_sys::file::imp::PlatPathGetAttributes;
        pub(crate) use ee_base::plat_winit::exports::PlatWindowGetDisplayLogicalSize;
        pub(crate) use ee_render::gfx::geffect_table::ee_gfx_geffect_sort_media;
        pub(crate) use ee_render::gx::ffi::gx_game_size;
        pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_manager;
        pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_round;
        pub(crate) use ee_sim::units::player_econ::game::ee_units_player_virtual;
        pub(crate) use ee_sim::units::player_rest::game::ee_units_player_rest;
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

    fn path_of(path: usize) -> *mut EeFsPath {
        super::super::cppobj_counted::<EeFsPath>(path)
    }

    fn ustring_global_bytes(g: *const c_void) -> Vec<u8> {
        wstr::narrow::bytes(g as usize)
    }

    fn game_window_rust() -> *mut ee_render::ge::smallobj::EeGeWin {
        super::super::cppobj_plain(g::get!(gGameWindow) as usize)
    }

    enum AppCmd<'a> {
        DataPathFindFile(P, &'a mut P),
        StPlayerIsLocalName(P),
        MessageShowError(P, P),
        WindowResize(u32, u32),
        GameSizeFromPreferences,
        DataAddArchive(P),
        DataArchivePresent,
        PlAddPendingUnits(P, bool, bool),
        MousePointerPostSurface,
        MouseSetWindowBounds,
        WindowClientOrigin(&'a mut ee_base::math::types::Ge2DPoint),
        NewDataPreLoading,
        PreloadDelete,
        NewUserInterface,
        UserInterfaceDelete,
        WDeleteInfluence(P),
        WCreateInfluenceTable(P, P),
        StDeleteEffects(P),
        WSetEffectManager(P, P),
        TechApplySaved(P),
        PrefSetRasterizerName,
        RasterizerIsPreferred,
        RastActivateScreen(bool, u32),
        ScreenCapture,
        ScreenReleaseWindow(u32),
        StNewEnvironmentManager,
        StDeleteScenario(P),
        WDeleteScenario(P),
        WCreateMiniMap(P),
        GeInitialize,
        CreateGameWindow(f32, f32, u32, u32, u32),
        DeleteGameWindow,
        StDeleteMap(P),
        NewGraphics,
    }

    fn exec(cmd: AppCmd<'_>) -> i64 {
        // SAFETY: each arm operates on live game/startup/world objects owned by the game globals
        unsafe {
            match cmd {
                AppCmd::DataPathFindFile(name_h, out) => {
                    let name = ee_base::ustring::OwnedUString::from_bytes(&wstr::bytes(name_h));
                    let mut dir = TempSpec::startup();
                    let mut spec: *mut EeFsSpec = core::ptr::null_mut();
                    let r = crate::gamecpp::startup::with_data_path(|path| path.find_file(&name, &mut spec, &mut dir.0))
                        .unwrap_or(ee_base::fs::status::NOT_FOUND) as i64;
                    *out = spec as P;
                    r
                }
                AppCmd::StPlayerIsLocalName(pl) => {
                    let owned = std::ffi::CString::new(ee_sim::units::player_objects::player_name(pl as u64))
                        .unwrap_or_default();
                    let other = wstr::c_string(gobj::settings() as usize + gobj::SET_PLAYER_NAME);
                    let other = other.as_deref().unwrap_or(c"");
                    (ee_base::plat_core::string::PlatMbsICmp(owned.as_bytes(), other.to_bytes()) == 0) as i64
                }
                AppCmd::MessageShowError(text_h, title_h) => {
                    // The platform dialog can process nested UI events that change either string.
                    let text = wstr::c_string(text_h);
                    let title = wstr::c_string(title_h);
                    // PLAT_MESSAGE_ERROR (1) | PLAT_MESSAGE_SYSTEM_MODAL (4) | PLAT_MESSAGE_FOREGROUND (8)
                    sys::PlatMessageShow(
                        text.as_ref().map_or(core::ptr::null(), |s| s.as_ptr()),
                        title.as_ref().map_or(core::ptr::null(), |s| s.as_ptr()),
                        1 | 4 | 8,
                    );
                    0
                }
                AppCmd::WindowResize(w, h) => {
                    ee_ge_win_resize(game_window_rust(), w, h);
                    0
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
                AppCmd::DataAddArchive(archive) => {
                    let _guard = crate::gamecpp::startup::DATA_PATH_ACCESS.lock().unwrap();
                    let data = g::get!(gDataPath);
                    if !data.is_null() {
                        crate::screens::file_archive::with(archive, |a| (*path_of(data as usize)).add_archive(a, true));
                    }
                    0
                }
                AppCmd::DataArchivePresent => {
                    let mut path = (*startup(false)).bytes().to_vec();
                    path.extend_from_slice((*startup(true)).bytes());
                    path.extend_from_slice(b"data\\data");
                    path.extend_from_slice(&ustring_global_bytes(addr_of!(gobj::gU530B88).cast()));
                    path.push(0);
                    (sys::PlatPathGetAttributes(path.as_ptr().cast()) != u32::MAX) as i64
                }
                AppCmd::PlAddPendingUnits(pl, a, b) => {
                    crate::rts::units::ffi::ee_rts_eeplayer_add_pending_units(ptr(pl), a, b);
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
                    ee_render::gfx::input_views::set_mouse_bounds(
                        ee_base::records::GeRectangle { left: 0.0, top: 0.0, right: w, bottom: h },
                        false,
                    );
                    0
                }
                AppCmd::WindowClientOrigin(out) => {
                    let window = game_window_rust();
                    if !window.is_null() {
                        *out = *ee_render::ge::smallobj::ee_ge_win_origin(window);
                    }
                    0
                }
                AppCmd::NewDataPreLoading => {
                    g::set!(gDataPreLoading, crate::preload::ee_preload_construct(0));
                    0
                }
                AppCmd::PreloadDelete => {
                    let ptr = g::swap!(gDataPreLoading, core::ptr::null_mut());
                    crate::preload::ee_preload_destruct(ptr);
                    0
                }
                AppCmd::NewUserInterface => {
                    let ptr = sys::ee_screens_ui_construct();
                    g::set!(gUserInterface, ptr.cast());
                    0
                }
                AppCmd::UserInterfaceDelete => {
                    let ptr = g::swap!(gUserInterface, core::ptr::null_mut());
                    if !ptr.is_null() {
                        sys::ee_screens_ui_destroy(ptr.cast());
                    }
                    0
                }
                AppCmd::WDeleteInfluence(w) => {
                    let tbl = rec::world(w).mInfluenceTable as *mut InfluenceTableObj;
                    if !tbl.is_null() {
                        drop(Box::from_raw(tbl));
                    }
                    0
                }
                AppCmd::WCreateInfluenceTable(w, map_h) => {
                    let old = rec::world(w).mInfluenceTable as *mut InfluenceTableObj;
                    if !old.is_null() {
                        drop(Box::from_raw(old));
                    }
                    let map_size = crate::rts::map::map_ref(map_h).rts.mSize;
                    let num_players = rec::world_rts(w).mNumPlayers;
                    let new_tbl = Box::into_raw(Box::new(InfluenceTableObj {
                        table: Box::new(ee_sim::cp::influence::EeCpInfluence::new(
                            map_size as u32,
                            9,
                            num_players as u32,
                        )),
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
                AppCmd::TechApplySaved(p) => {
                    ee_sim::tech::nodes::ee_tech_walk_tree(
                        ee_sim::tech::nodes::TechCtx(p),
                        crate::tech_tree::host::ee_gamecpp_tech_host,
                        ee_sim::tech::nodes::EeTechTreeOp::ApplySavedState,
                        crate::tech_tree::objects::live_tree(p),
                        i32::from(rec::g_fields().mLoadingSavedGame),
                        1,
                        core::ptr::null_mut(),
                    );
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
                    let Some(manager) = crate::gamecpp::texture_manager::current() else {
                        return ee_base::fs::status::NOT_FOUND as i64;
                    };
                    ee_render::dx7::rastobj::ee_dx7r_activate_screen(
                        dx7,
                        sid,
                        manager.address(),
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
                    rast_on(sid)
                        .with_display(|screen| {
                            ee_render::dx7::scrobj::EeDx7Screen::capture(
                                screen,
                                &mut RawGx,
                                &mut RawHost,
                                g::get!(gGameWindow),
                                full,
                            ) as i64
                        })
                        .expect("capture requires a display")
                }
                AppCmd::ScreenReleaseWindow(sid) => {
                    rast_on(sid).with_display(|screen| {
                        ee_render::dx7::scrobj::EeDx7Screen::release(
                            screen,
                            &mut RawGx,
                            &mut RawHost,
                            g::get!(gGameWindow),
                        );
                    });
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
                    if let Some(id) = ee_sim::ids::ScenarioManagerId::from_raw(target as u64) {
                        sys::ee_scenario_en_round(
                            id.to_raw() as usize as *mut c_void,
                            ee_sim::scenario::entry::EE_SCENARIO_MN_DESTROY,
                            core::ptr::null(),
                            0,
                            0,
                        );
                        ee_sim::scenario::store::remove_manager(id);
                    }
                    0
                }
                AppCmd::WCreateMiniMap(w) => {
                    let map = (*(cptr::<ee_sim::records::EeRtsWorldFields>(w))).mMap;
                    crate::rts::minimap::install();
                    super::super::minimap::ee_gamecpp_minimap_set_map(map as P);
                    0
                }
                AppCmd::GeInitialize => ee_render::ge::startup::ee_ge_initialize(g::get!(gInstance)) as i64,
                AppCmd::CreateGameWindow(x, y, w, h, flags) => {
                    let mut win = g::get!(gGameWindow);
                    let r = ee_render::ge::game_hosts::ee_dx7sc_game_create_window(
                        x,
                        y,
                        w,
                        h,
                        "Empire Earth: The Art of Conquest",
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
                AppCmd::StDeleteMap(p) => {
                    super::super::map_more::map_delete(ptr(p));
                    0
                }
                AppCmd::NewGraphics => {
                    let sid = gobj::with_pref(|p| p.mScreenID as u32);
                    let obj = Box::into_raw(Box::<crate::rts::graphics::EeRtsGraphicsFields>::default());
                    crate::rts::graphics::construct_direct(
                        obj as usize,
                        g::get!(gRasterizer) as usize,
                        sid,
                        g::get!(gMouse) as usize,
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
    pub(crate) fn st_player_is_local_name(pl: P) -> bool {
        exec(AppCmd::StPlayerIsLocalName(pl)) != 0
    }
    pub(crate) fn message_show_error(text: P, title: P) {
        exec(AppCmd::MessageShowError(text, title));
    }
    pub(crate) fn window_resize(w: u32, h: u32) {
        exec(AppCmd::WindowResize(w, h));
    }
    pub(crate) fn display_logical_size(w: &mut i32, h: &mut i32) -> i32 {
        let Some(size) = sys::PlatWindowGetDisplayLogicalSize(core::ptr::null_mut()) else { return 0 };
        (*w, *h) = size;
        1
    }
    pub(crate) fn game_size_from_preferences() {
        exec(AppCmd::GameSizeFromPreferences);
    }
    pub(crate) fn screen_mode_count(sid: u32) -> u32 {
        rast_on(sid).with_display(|screen| screen.mode_count()).unwrap_or_default()
    }
    pub(crate) fn screen_set_mode(sid: u32, idx: u32) {
        rast_on(sid).with_display(|screen| {
            screen.set_mode(&mut RawGx, &mut RawHost, idx);
        });
    }
    pub(crate) fn screen_current_mode_index() -> i64 {
        let sid = gobj::with_pref(|p| p.mScreenID as u32);
        rast_on(sid).with_display(|screen| i64::from(screen.current_mode)).unwrap_or_default()
    }
    pub(crate) fn data_add_archive(archive: P) {
        exec(AppCmd::DataAddArchive(archive));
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
        let rows: Vec<_> = ee_data::db_tables::media()
            .snapshot()
            .into_iter()
            .map(|p| {
                let kind = crate::preload_media::graphic_object_fields_by_handle(p as u64).map(|fields| fields.mKind);
                (p as usize, kind)
            })
            .collect();
        sys::ee_gfx_geffect_sort_media(&rows);
    }
    /// With no index, return the current mode. Missing screens and unavailable
    /// modes report the zero mode used by the headless renderer.
    pub(crate) fn screen_mode(sid: u32, index: Option<u32>) -> ee_render::dx7::screen::VideoMode {
        rast_on(sid).with_display(|screen| screen.video_mode(index.unwrap_or(screen.current_mode))).unwrap_or_default()
    }
    pub(crate) fn screen_desktop_rect() -> ee_base::math::types::GeRectangle {
        let sid = gobj::with_pref(|p| p.mScreenID as u32);
        rast_on(sid)
            .with_display(|screen| {
                let [bottom, left, right, top] = *screen.desktop_rectangle();
                ee_base::math::types::GeRectangle { bottom, left, right, top }
            })
            .unwrap_or_default()
    }
    pub(crate) fn window_client_origin() -> ee_base::math::types::Ge2DPoint {
        let mut origin = ee_base::math::types::Ge2DPoint::default();
        exec(AppCmd::WindowClientOrigin(&mut origin));
        origin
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
    pub(crate) fn tech_apply_saved(p: P) {
        exec(AppCmd::TechApplySaved(p));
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
        release_window_on(gobj::with_pref(|p| p.mScreenID as u32));
    }
    pub(crate) fn release_window_on(screen: u32) {
        exec(AppCmd::ScreenReleaseWindow(screen));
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
    pub(crate) fn w_create_minimap(w: P) {
        exec(AppCmd::WCreateMiniMap(w));
    }
    pub(crate) fn ge_initialize() -> i64 {
        exec(AppCmd::GeInitialize)
    }
    pub(crate) fn create_game_window(x: f32, y: f32, w: u32, h: u32, flags: u32) -> i64 {
        exec(AppCmd::CreateGameWindow(x, y, w, h, flags))
    }
    pub(crate) fn delete_game_window() {
        exec(AppCmd::DeleteGameWindow);
    }
    pub(crate) fn st_delete_map(p: P) {
        exec(AppCmd::StDeleteMap(p));
    }
    pub(crate) fn new_graphics() {
        exec(AppCmd::NewGraphics);
    }

    pub(crate) fn scenario_manager_new() -> *mut c_void {
        let id = ee_sim::scenario::store::new_manager();
        let handle = id.to_raw() as usize as *mut c_void;
        sys::ee_scenario_en_manager(handle, ee_sim::scenario::entry::EE_SCENARIO_MN_RESET);
        handle
    }

    #[repr(C)]
    struct InfluenceTableObj {
        table: Box<ee_sim::cp::influence::EeCpInfluence>,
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
                let citizen = if tech.is_none() {
                    None
                } else {
                    crate::tech_tree::objects::get(
                        ee_sim::tech::tree_objects::tree_raw(tech),
                        ee_sim::tech_tree_ids::EETechTreeTechID::kTechCitizen as i32,
                    )
                };
                if citizen.is_none() {
                    1
                } else if let Some(refs) = ee_sim::units::player::refs_of(pl as u64) {
                    // the player's virtual takes its object as a pointer-sized argument: the node's handle
                    let citizen = crate::tech_tree::objects::handle_of(citizen) as *mut c_void;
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
