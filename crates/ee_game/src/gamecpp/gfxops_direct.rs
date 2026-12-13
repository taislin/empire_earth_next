//! The Graphics Thread's direct Rust helpers (were EEGraphics.cpp's EEGraphicsOp, EECore9OpA,
//! EERoUnitsOp, EEPickOps and EECore9OpB cases): the render passes', the picker's and the effects'
//! calls on the GE objects (the window, the rasterizer's screens and surfaces, the texts, lines,
//! models and materials). Under `#[cfg(test)]`, stubbed out since unit tests run without a live
//! renderer.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

#[cfg(not(test))]
pub(crate) use imp::*;
#[cfg(test)]
pub(crate) use stubs::*;

#[cfg(test)]
mod stubs {
    use core::ffi::{c_void, CStr};

    use super::super::P;
    use ee_base::math::types::{Ge3DPoint, GeRectangle};

    pub(crate) fn light_set_attenuation(_: u8, _: f32) {}
    pub(crate) fn light_set_style(_: u32) {}
    pub(crate) fn light_set_color(_: [f32; 3]) {}
    pub(crate) fn light_set_intensity(_: f32) {}
    pub(crate) fn light_set_direction(_: [f32; 3]) {}
    pub(crate) fn rast_light(_: bool) {}
    pub(crate) fn draw_screen_line(_: f32, _: f32, _: f32, _: f32, _: f32, _: f32) -> i32 {
        0
    }
    pub(crate) fn window_size(_: bool) -> u32 {
        0
    }
    pub(crate) fn surface_lock(_: P, _: bool) {}
    pub(crate) fn visible_rect(_: bool) -> (u32, u32) {
        (0, 0)
    }
    pub(crate) fn glow_rows() -> u32 {
        0
    }
    pub(crate) fn show_all_backgrounds(_: bool) {}
    pub(crate) fn brush_rectangle() -> GeRectangle {
        GeRectangle { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 }
    }
    pub(crate) fn set_viewport_ortho_rect(_: &GeRectangle) {}
    pub(crate) fn create_surface(
        _: Option<u32>,
        _: &mut ee_render::dx7::api::SurfaceDescription,
        _: &mut *mut c_void,
    ) -> i32 {
        0
    }
    pub(crate) fn load_texture(_: P, _: &CStr) -> Result<i32, i32> {
        Ok(0)
    }
    pub(crate) fn area_effect(_: P, _: i32, _: u32, _: f32, _: f32) -> bool {
        false
    }
    pub(crate) fn world_placed_effect(_: &Ge3DPoint, _: P) -> i32 {
        0
    }
    pub(crate) fn gobj_frame_count(_: P, _: usize) -> u32 {
        0
    }
    pub(crate) fn weapon_point(
        _: P,
        _: i32,
        _: P,
        _: Option<(ee_sim::geom::model_handle::ModelHandle, u32)>,
        _: bool,
    ) -> Ge3DPoint {
        Ge3DPoint::default()
    }
    pub(crate) fn dx7_screen_info(
        _: super::super::rast::Rast,
    ) -> (Vec<u8>, bool, Vec<(u32, super::super::utilities::EeGamecppVideoMode)>) {
        (Vec::new(), false, Vec::new())
    }
    pub(crate) fn draw_unit_lists(
        _: &ee_render::gfx::raster::EeGfxRaster,
        _: &ee_render::gfx::rfil::EeGfxRfilFrame,
        _: ee_render::gfx::ro_units::EeGfxUnitsScene<'_>,
        _: bool,
    ) {
    }
}

/// cbindgen:ignore
#[cfg(not(test))]
mod imp {
    use std::ffi::{c_void, CStr};

    use super::super::global_objects as gobj;
    use super::super::globals;
    use super::super::records as rec;
    use super::super::{rast, P};
    use crate::rts::ge_direct as ge;
    use ee_base::math::types::GeRectangle;
    use ee_base::math::types::{Ge2DPoint, Ge3DPoint};
    use ee_render::dx7::draw_ffi::ee_dx7r_draw_lines;
    use ee_render::ge::cppobj::plain;
    use ee_render::ge::game_hosts::ee_ge_game_prim_new;
    use ee_render::ge::light::{
        ee_ge_light_set_color, ee_ge_light_set_direction, ee_ge_light_set_intensity, EeGeLight,
    };
    use ee_render::ge::prim::{ee_ge_prim_destroy, ee_ge_prim_set_opacities, ee_ge_prim_set_xy, EeGePrimKind};
    use ee_render::ge::smallobj::ee_ge_win_size;
    use ee_render::geval::viewport_ffi::ee_ge_viewport_set_orthographic_rectangle;
    use ee_render::gfx::effect_reads::Gobj;
    use ee_sim::combat::captured::effect_weapon_point;
    use ee_sim::combat::geometry::{
        EeCombatWeaponIn, EE_COMBAT_WEAPON_KIND_DEFAULT, EE_COMBAT_WEAPON_KIND_POINT, EE_COMBAT_WEAPON_KIND_TURRET,
    };

    fn rasterizer() -> usize {
        globals::get!(gRasterizer) as usize
    }

    /// The scene's one light (made on first use) and its slot in the renderer's scene lights (`LIGHT_SLOTS`: none).
    static LIGHT: std::sync::Mutex<Option<(EeGeLight, u32)>> = std::sync::Mutex::new(None);

    fn with_light<R>(f: impl FnOnce(&mut EeGeLight, &mut u32) -> R) -> R {
        let mut guard = LIGHT.lock().unwrap_or_else(|e| e.into_inner());
        let (light, slot) = guard.get_or_insert_with(|| (EeGeLight::new(), 0));
        f(light, slot)
    }

    pub(crate) fn light_set_attenuation(which: u8, v: f32) {
        with_light(|l, _| match which {
            0 => l.attenuation0 = v,
            1 => l.attenuation1 = v,
            _ => l.attenuation2 = v,
        });
    }

    pub(crate) fn light_set_style(style: u32) {
        with_light(|l, _| l.style = style);
    }

    pub(crate) fn light_set_color(c: [f32; 3]) {
        with_light(|l, _| ee_ge_light_set_color(l, c));
    }

    pub(crate) fn light_set_intensity(v: f32) {
        with_light(|l, _| ee_ge_light_set_intensity(l, v));
    }

    pub(crate) fn light_set_direction(d: [f32; 3]) {
        with_light(|l, _| ee_ge_light_set_direction(l, d));
    }

    /// `AddLight(light)` (its slot kept) or `UpdateLight(slot, light)` on the renderer's scene lights.
    pub(crate) fn rast_light(update: bool) {
        use ee_render::renderer::lights::LIGHT_SLOTS;
        with_light(|l, slot| {
            let light = l.scene_light();
            ee_render::gx::ffi::with_renderer(|r| {
                let lights = r.scene_lights_mut();
                if update {
                    lights.update(*slot, light);
                } else {
                    *slot = lights.add(light).unwrap_or(LIGHT_SLOTS as u32);
                }
            });
        });
    }

    fn physical_frame(cx: P) -> u32 {
        rec::with_unit(cx, |u| u.physical_model.frame)
    }

    fn physical_scale(cx: P) -> f32 {
        rec::with_unit(cx, |u| u.physical_model.scale)
    }

    fn texture_manager() -> usize {
        crate::gamecpp::texture_manager::current().map_or(0, |m| m.address() as usize)
    }

    fn game_window() -> usize {
        globals::get!(gGameWindow) as usize
    }

    fn screen_index() -> u32 {
        gobj::with_pref(|p| p.mScreenID as u32)
    }

    pub(crate) fn show_all_backgrounds(show: bool) {
        use crate::screens::main_form as mf;
        let which = if show { mf::EE_SCREENS_MF_DO_SHOW_BACKGROUNDS } else { mf::EE_SCREENS_MF_DO_HIDE_BACKGROUNDS };
        crate::screens::main_form_ffi::member_of(crate::screens::ui_objects::main_game_form(), which, 0);
    }

    pub(crate) fn brush_rectangle() -> GeRectangle {
        let [left, top, right, bottom] = crate::screens::editor_form_ffi::editor_snapshot().brush.rect;
        GeRectangle { left, top, right, bottom }
    }

    pub(crate) fn set_viewport_ortho_rect(rect: &GeRectangle) {
        let vp = rec::at_head_mut::<ee_render::ge::viewport::GeViewport>(rast::game_viewport() as P, 0);
        ee_ge_viewport_set_orthographic_rectangle(vp, rect);
    }

    pub(crate) fn create_surface(
        screen: Option<u32>,
        desc: &mut ee_render::dx7::api::SurfaceDescription,
        out: &mut *mut c_void,
    ) -> i32 {
        ge::raster_create_surface(rasterizer(), screen.unwrap_or_else(screen_index), desc, out)
    }

    /// Keep lookup failures distinct from PNG decode status for the callers' verification sites.
    pub(crate) fn load_texture(surface: P, name: &CStr) -> Result<i32, i32> {
        let file = ge::find_in_manager(texture_manager(), name).0?;
        Ok(ge::surf_load_png(surface, &file))
    }

    pub(crate) fn area_effect(cx: P, kind: i32, player: u32, x: f32, y: f32) -> bool {
        crate::screens::civ_whole_ffi::ee_screens_aem_find(
            kind,
            x,
            y,
            player,
            false,
            ee_sim::ids::AreaOwnerHandle::from_raw(cx),
        )
        .is_some()
    }

    pub(crate) fn world_placed_effect(point: &Ge3DPoint, effect: P) -> i32 {
        let manager = *rec::at_head_mut::<*mut c_void>(rec::g_fields().mEffectManager as P, 0);
        super::super::fx_world::ee_gamecpp_fw_placed(
            manager.cast(),
            point,
            core::ptr::with_exposed_provenance_mut(effect),
            std::ptr::null_mut(),
        )
    }

    /// Unified GE/DX7 call bridge for the graphics thread's live render objects.
    enum GfxCmd<'a> {
        ScreenLine(f32, f32, f32, f32, f32, f32),
        WindowSize(bool),
        GobjFrameCount(P, usize),
        DrawUnitLists(
            &'a ee_render::gfx::raster::EeGfxRaster,
            &'a ee_render::gfx::rfil::EeGfxRfilFrame,
            Box<ee_render::gfx::ro_units::EeGfxUnitsScene<'a>>,
            bool,
        ),
        WeaponTagChain(ee_sim::geom::model_handle::ModelHandle, usize, u32, &'a mut [f32; 3], &'a mut Vec<[f32; 16]>),
    }

    fn exec(cmd: GfxCmd<'_>) -> i64 {
        // SAFETY: live graphics-thread GE/DX7 objects owned by the game/scene globals
        unsafe {
            match cmd {
                GfxCmd::ScreenLine(x0, y0, x1, y1, op0, op1) => {
                    let mut prim = ee_ge_game_prim_new(std::ptr::null_mut(), EeGePrimKind::Line);
                    ee_ge_prim_set_xy(prim, 0, &Ge2DPoint { x: x0, y: y0 });
                    ee_ge_prim_set_xy(prim, 1, &Ge2DPoint { x: x1, y: y1 });
                    ee_ge_prim_set_opacities(prim, 2, op0, op1, 0.0, 0.0);
                    let r = ee_dx7r_draw_lines(
                        rast::rasterizer_objects().1,
                        screen_index(),
                        core::ptr::addr_of_mut!(prim).cast(),
                        1,
                    );
                    ee_ge_prim_destroy(prim);
                    r as i64
                }
                GfxCmd::WindowSize(height) => {
                    let window: *mut ee_render::ge::smallobj::EeGeWin = plain(game_window());
                    if window.is_null() {
                        0
                    } else {
                        i64::from(ee_ge_win_size(window, height))
                    }
                }
                GfxCmd::GobjFrameCount(gobj, idx) => {
                    ee_render::gfx::effect_reads::model_info(Gobj(gobj).model(idx)).frame_count() as i64
                }
                GfxCmd::DrawUnitLists(raster, frame, scene, labels) => {
                    ee_render::gfx::units_lists::draw_lists(raster, frame, *scene, labels);
                    0
                }
                GfxCmd::WeaponTagChain(pt_model, frame, idx, pt_out, chain) => {
                    // the tag point's model's record: the point at the frame, then the internal transforms at the
                    // frame up its parents
                    let info = ee_render::gfx::effect_reads::model_info(Some(pt_model));
                    let local = info.tag_point(idx as usize, frame).unwrap_or_default();
                    *pt_out = [local.x, local.y, local.z];
                    for step in info.chain_at(frame) {
                        let mut mat = [0.0f32; 16];
                        for r in 0..4 {
                            for c in 0..4 {
                                mat[r * 4 + c] = step.m[r][c];
                            }
                        }
                        chain.push(mat);
                    }
                    0
                }
            }
        }
    }

    /// A screen line of the effects' scene (a draw list's `ScreenLine`: the marching order lines), drawn by the old
    /// UI's 2D lines in the 3D scene's render states.
    pub(crate) fn draw_screen_line(x0: f32, y0: f32, x1: f32, y1: f32, op0: f32, op1: f32) -> i32 {
        crate::gamecpp::rast::rast().set_scene_states();
        exec(GfxCmd::ScreenLine(x0, y0, x1, y1, op0, op1)) as i32
    }
    pub(crate) fn window_size(height: bool) -> u32 {
        exec(GfxCmd::WindowSize(height)) as u32
    }
    pub(crate) fn surface_lock(p: P, lock: bool) {
        ge::surface_lock(p, lock);
    }
    /// The visible window's tile dimensions (`dims`) or its bottom-left point.
    pub(crate) fn visible_rect(dims: bool) -> (u32, u32) {
        let render = rast::world_render_terrain();
        if dims {
            render.visible_tile_size()
        } else {
            render.visible_bottom_left()
        }
    }
    /// The visible tile row count.
    pub(crate) fn glow_rows() -> u32 {
        rast::world_render_terrain().visible_rows().len() as u32
    }
    pub(crate) fn gobj_frame_count(gobj: P, idx: usize) -> u32 {
        exec(GfxCmd::GobjFrameCount(gobj, idx)) as u32
    }
    pub(crate) fn dx7_screen_info(
        rasterizer: rast::Rast,
    ) -> (Vec<u8>, bool, Vec<(u32, super::super::utilities::EeGamecppVideoMode)>) {
        rasterizer
            .with_display(|screen| {
                let name = rast::ustring_bytes(screen.name);
                let modes = (0..screen.mode_count()).map(|k| (k, screen.video_mode(k).into())).collect();
                (name, screen.device32, modes)
            })
            .unwrap_or_default()
    }
    pub(crate) fn draw_unit_lists(
        raster: &ee_render::gfx::raster::EeGfxRaster,
        frame: &ee_render::gfx::rfil::EeGfxRfilFrame,
        scene: ee_render::gfx::ro_units::EeGfxUnitsScene<'_>,
        labels: bool,
    ) {
        exec(GfxCmd::DrawUnitLists(raster, frame, Box::new(scene), labels));
    }

    pub(crate) fn weapon_point(
        cx: P,
        site: i32,
        ee_model: P,
        point: Option<(ee_sim::geom::model_handle::ModelHandle, u32)>,
        has_list: bool,
    ) -> Ge3DPoint {
        let loc = rec::with_unit(cx, |u| u.physical_model.location);
        let mut input = EeCombatWeaponIn { list_present: 1, scale: physical_scale(cx), ..Default::default() };
        for r in 0..4 {
            for c in 0..4 {
                input.location[r * 4 + c] = loc.m[r][c];
            }
        }
        let mut chain: Vec<[f32; 16]> = Vec::new();
        if !has_list {
            input.kind = EE_COMBAT_WEAPON_KIND_DEFAULT;
            input.top = crate::gamecpp::unit_gfx::ee_units_gobj_point(ee_model as u64, false);
        } else {
            let (model, index) = point.expect("weapon tag for active animation");
            if crate::preload_media::graphic_part_count(ee_model, true) != 0 {
                input.kind = EE_COMBAT_WEAPON_KIND_TURRET;
                let mut part: u32 = 0;
                if crate::preload_media::ee_preload_find_turret_part(ee_model as u64, Some(model), &mut part) == 0 {
                    input.turret = 1;
                    input.yaw = rec::cx(cx).mTurretAngles[part as usize];
                }
            } else {
                input.kind = EE_COMBAT_WEAPON_KIND_POINT;
            }
            let frame = physical_frame(cx) as usize;
            exec(GfxCmd::WeaponTagChain(model, frame, index, &mut input.point, &mut chain));
            input.chain = chain.len() as i32;
        }
        let mut start = [0.0f32; 3];
        effect_weapon_point(site, &input, &chain, &mut start);
        Ge3DPoint { x: start[0], y: start[1], z: start[2] }
    }
}
