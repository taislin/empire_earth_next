//! The Graphics Thread's other render objects' bodies (were EEROUserInterface.cpp, EEUnitPicker.cpp's EEROWater,
//! EEROGroundShadows.cpp, EEROTerrain.cpp, EERenderSnapshot.cpp, EEMouse.cpp, EERenderCapture.cpp): the UI's frame,
//! z-buffer clears and polygons, the water's pass, the ground shadows' lists, the terrain's frame, sky media and
//! scene, the render snapshot, the mouse's extra pointers and RFIL's fill. Each C++ call or member is a case of
//! EERenderSnapshot.cpp's `EERoViewsOp` or EEMouse.cpp's `EEMouseOp`; the draws themselves are ee_gfx's.
//!
//! Only a game with a window runs the draws (the tour, gates.sh); RFIL's fill runs under its capture only.

use std::ffi::{c_void, CStr};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, OnceLock};

use ee_base::math::types::{GeRectangle, GeTransformation};
use ee_base::math::um::floor;
use ee_render::geval::viewport::GeViewport;
use ee_render::gfx::effect_obj::{ee_gfx_effect_storm_move, EeGfxEffectHead};
use ee_render::gfx::effect_state::EeGfxEffectRecord;
use ee_render::gfx::ffi_effect::ee_gfx_storm_bounds;
use ee_render::gfx::fill::EeGfxFillObject;
use ee_render::gfx::lighting::EeGfxLighting;
use ee_render::gfx::rfil::{self, EeGfxListUnit, EeGfxRfilPairs};
use ee_render::gfx::ro_terrain::{
    ee_gfx_ro_terrain_create, ee_gfx_ro_terrain_frame, ee_gfx_ro_terrain_release, ee_gfx_ro_terrain_render,
    EeGfxTerrainFrame, EeGfxTerrainMedia, EeGfxTerrainScene,
};
use ee_render::gfx::shadows::{ee_gfx_ground_shadows_render, EeGfxShadow, EeGfxShadowScene, EeGfxUnitShadow};
use ee_render::renderer::terrain_state::TerrainRender;
use ee_sim::terrain::TerrainField;
use ee_sim::world::map_fields::EeMapColoredRectangle;

use super::globals;
use super::rast::{
    frame_viewport, rast, scene, view_rectangle, world_render_terrain_mut, world_terrain, BLEND_INV_SRC_ALPHA,
    BLEND_SRC_ALPHA, COMPARE_LESS_EQUAL, CULL_NONE, Z_BUFFER_DISABLED, Z_BUFFER_TEST_ONLY,
};
use super::render_object::ee_gamecpp_ro_lighting;
use super::ro_units::{lists_view, raster, RU_UNIT_PANEL_ACTIVE};
use super::P;

/// The panel corners of the UI's z-buffer clears (.rdata 0x441c00..: the unit panel's right, the panels' top, the
/// right panel's left, as fractions of the game window).
const GU_UNIT_PANEL_RIGHT: f32 = 0.17;
const GU_PANEL_TOP: f32 = 0.716_666_64;
const GU_RIGHT_PANEL_LEFT: f32 = 0.8275;
/// The UI state of the free camera's full-window view (no panel clears).
const GU_STATE_NO_PANELS: i64 = 0x11;
/// `kUnitCategorySubmergedNaval`: no ground shadow.
const GS_SUBMERGED_NAVAL: i32 = 0xa;

fn pairs(p: &EeGfxRfilPairs) -> &[ee_render::gfx::rfil::EeGfxRfilPair] {
    if p.count == 0 {
        &[]
    } else {
        // SAFETY: the view's flattened multimap (valid until the next view)
        super::slice_from_raw(p.data, p.count)
    }
}

// ---- EEROUserInterface

/// One call on the user interface's render object's UI manager (rts render_objects.rs).
fn ui_manager(call: ee_ui::managerobj::EeUiManagerCall) {
    ee_ui::direct::manager_call(crate::rts::render_objects::ui_manager().cast(), call, 0, 0, 0);
}

/// EEROUserInterface::FrameStarting: the UI's frame data copied, and whether the unit panel is shown (the current
/// player has a selected unit or a viewed unit).
pub fn ee_gamecpp_gu_frame_starting(ro: *mut c_void) {
    let _ = ro;
    ui_manager(ee_ui::managerobj::EeUiManagerCall::CopyData);
    let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    let active = player != 0
        && ((super::pobj(player).mSelectedGroup.raw() != 0
            && super::group_unit(super::pobj(player).mSelectedGroup.raw(), 0) != 0)
            || super::pobj(super::records::world_current_player(super::records::g_world())).mSelectedViewedUnit.raw()
                != 0);
    RU_UNIT_PANEL_ACTIVE.store(active, Ordering::Relaxed);
}

/// EEROUserInterface::SceneStarting: the z buffer cleared under the bottom-right panel, and under the unit panel when
/// it is shown, so the world draws behind them (not with the free camera or in UI state 0x11).
pub fn ee_gamecpp_gu_scene_starting() {
    let zero = view_rectangle(frame_viewport());
    if crate::gamecpp::globals::get!(gFreeCamera)
        || super::records::main_form().map_or(0, |m| m.mUIState as i64) == GU_STATE_NO_PANELS
    {
        return;
    }
    let width = (super::records::settings().mGameWindowWidth as i64) as u32 as f32;
    let height = (super::records::settings().mGameWindowHeight as i64) as u32 as f32;
    let mut rectangle = GeRectangle {
        left: width * GU_RIGHT_PANEL_LEFT,
        top: height * GU_PANEL_TOP,
        right: zero.right,
        bottom: zero.bottom,
    };
    rast().clear_z(0.0, &rectangle);
    if !RU_UNIT_PANEL_ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    rectangle.left = 0.0;
    rectangle.top = height * GU_PANEL_TOP;
    rectangle.right = width * GU_UNIT_PANEL_RIGHT;
    rectangle.bottom = zero.bottom;
    rast().clear_z(0.0, &rectangle);
}

/// EEROUserInterface::RenderScene: the UI's polygons over the whole render target with fog, lighting, alpha test and
/// z buffer off, the fog and alpha reference restored (lighting stays off). The states are the rasterizer's (the
/// polygons' 2D) and the 3D scene's (the command units' arrow drawn among them).
pub fn ee_gamecpp_gu_render_scene(ro: *mut c_void) {
    let r = rast();
    let fog = r.fog();
    let alpha_ref = r.alpha_ref();
    r.set_fog(0);
    r.set_shading_color_source(1);
    r.set_lighting(0);
    r.set_alpha_ref(0.0);
    r.set_z_buffer(Z_BUFFER_DISABLED);
    r.set_culling(CULL_NONE);
    let (scene_fog, scene_alpha_ref) = scene(|s| {
        let kept = (s.fog_state, s.alpha_ref);
        s.fog_state = 0;
        s.shading_color_source = 1;
        s.lighting = 0;
        s.alpha_ref = 0.0;
        s.z_buffer = Z_BUFFER_DISABLED;
        s.culling = CULL_NONE;
        kept
    });
    let rectangle = GeRectangle {
        left: 0.0,
        top: 0.0,
        right: super::gfxops_direct::target_size(false) as f32,
        bottom: super::gfxops_direct::target_size(true) as f32,
    };
    let viewport = ui_viewport();
    // SAFETY: the UI's viewport (graphics thread only); the rectangle outlives the call
    ee_render::geval::viewport_ffi::ee_ge_viewport_set_view_rectangle(
        super::records::at_head_mut(viewport as P, 0),
        &rectangle,
    );
    r.set_viewport(viewport);
    super::rast::scene_viewport(super::records::ref_of(viewport));
    let _ = ro;
    ui_manager(ee_ui::managerobj::EeUiManagerCall::DrawPolygons);
    r.set_fog(fog);
    r.set_alpha_ref(alpha_ref);
    scene(|s| {
        s.fog_state = scene_fog;
        s.alpha_ref = scene_alpha_ref;
    });
}

/// `gUIViewport` (0x529518): the UI's viewport, default-made at its first use (graphics thread only).
fn ui_viewport() -> *mut GeViewport {
    static VIEWPORT: OnceLock<usize> = OnceLock::new();
    *VIEWPORT.get_or_init(|| {
        let v = Box::into_raw(Box::new(std::mem::MaybeUninit::<GeViewport>::uninit())).cast::<GeViewport>();
        // SAFETY: room for a viewport, made as GEViewport's default constructor makes it
        ee_render::geval::viewport_ffi::ee_ge_viewport_default(super::records::at_head_mut(v as P, 0));
        v as usize
    }) as *mut GeViewport
}

// ---- EEROWater

/// EEROWater::RenderScene: the water over the terrain (alpha-blended, z test only, no culling, no lighting, the
/// scene's fog; drawn by the wgpu renderer), then the effects' water pass (queue 6); the alpha
/// reference restored.
pub fn ee_gamecpp_wa_render_scene() {
    let alpha_ref = scene(|s| {
        let alpha_ref = s.alpha_ref;
        s.alpha_ref = 0.0;
        s.blending = (BLEND_SRC_ALPHA, BLEND_INV_SRC_ALPHA);
        s.z_buffer = Z_BUFFER_TEST_ONLY;
        s.z_compare = COMPARE_LESS_EQUAL;
        s.shading_color_source = 1;
        s.culling = CULL_NONE;
        alpha_ref
    });
    ee_gamecpp_ro_lighting(EeGfxLighting::Off as u32);
    ee_gamecpp_ro_lighting(EeGfxLighting::SceneFog as u32);
    let render = snapshot().render();
    if let Some(render) = render {
        draw_water(render);
    }
    draw_effect_queue(6);
    scene(|s| s.alpha_ref = alpha_ref);
}

/// Draws the water through the wgpu terrain pass, from the frame's terrain.
#[cfg(not(test))]
fn draw_water(render: &TerrainRender) {
    wa_water_frame(render);
    crate::rts::frame::run_pass(ee_render::renderer::Pass::Water);
}
#[cfg(test)]
fn draw_water(_: &TerrainRender) {}

/// The new renderer's water this frame (docs/progress/renderer-simplification-plan.md R3.3), at
/// the water's scene (after the water's frame start stepped its animation): the plan's water polygons over the
/// frame's terrain window, each water material's texture (its animation frame), the water's lit colour.
#[cfg(not(test))]
fn wa_water_frame(mesh: &TerrainRender) {
    use ee_render::renderer::water::{water_color, water_draw};
    let wanted = ee_render::gx::ffi::with_renderer(|r| r.frame_mut().is_some_and(|f| f.terrain.is_some()));
    if !wanted {
        return;
    }
    let named: Vec<_> = mesh.water_textures().into_iter().map(te_texture_named).collect();
    ee_render::gx::ffi::with_renderer(|r| {
        let textures: Vec<_> = named
            .iter()
            .map(|n| {
                n.as_ref().and_then(|(name, load, packed)| {
                    r.textures_mut().named(name, *load, || pass_texture_png(name, *packed))
                })
            })
            .collect();
        let color = water_color(mesh.water_color(), r.terrain_lights().water_light());
        if let Some(t) = r.frame_mut().and_then(|f| f.terrain.as_mut()) {
            t.water = water_draw(mesh.plan(), &textures, &t.window, color);
        }
    });
}

// ---- EEROGroundShadows

fn draw_effect_queue(kind: u32) {
    // SAFETY: live graphics thread effect queues
    super::effect_queues_draw(kind);
}

/// The snapshot mesh's water information at a tile (-1 off the map).
fn gs_tile_water(_: *mut c_void, x: u32, y: u32) -> i32 {
    let terrain = snapshot().terrain();
    if !terrain.is_valid_tile(x, y) {
        return -1;
    }
    terrain.tile(x, y).water_info as i32
}

fn gs_effects(_: *mut c_void) {
    // flush recorded ground shadows before the effects' ground queue (queue 2)
    super::ro_models::scene_shadows(false);
    draw_effect_queue(2);
}

/// EEROGroundShadows::RenderScene: the static shadows and the unit shadows (when ground shadows are on; not the
/// submerged units nor those without a shadow scale), then the effects' ground pass, by ee_gfx shadows.rs over the
/// frame's lists (`mShadows2`, `mUnits2` in their order).
// `!(x > 0.0)`: a NaN shadow scale casts no shadow, as the C++'s test
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn ee_gamecpp_gs_render_scene() {
    let mut shadows = Vec::new();
    let mut units = Vec::new();
    let draw = super::global_objects::with_pref(|p| p.mDisplayShadows);
    if draw {
        let frame = lists_view();
        for pair in pairs(&frame.maps[5]) {
            // SAFETY: a render shadow of the pool (EERenderShadow is EeGfxFillObject)
            let s = super::records::at_head_mut::<EeGfxFillObject>(pair.value as P, 0);
            shadows.push(EeGfxShadow {
                // the shadow's graphic object's texture (the map's key)
                texture: ee_render::gfx::raster::EeGfxTexture::loaded(
                    ee_render::renderer::terrain_state::texture_of_key(pair.key),
                ),
                location: ee_base::math::types::Ge3DPoint { x: s.location[0], y: s.location[1], z: s.location[2] },
                scale: s.scale,
                opacity: s.opacity,
            });
        }
        for pair in pairs(&frame.maps[2]) {
            // SAFETY: a render unit of the pool
            let list_u = super::records::at_head_mut::<EeGfxListUnit>(pair.value as P, 0);
            let u = &list_u.head;
            if u.category == GS_SUBMERGED_NAVAL || !(u.shadow_scale > 0.0) {
                continue;
            }
            let source = u.source as P;
            units.push(EeGfxUnitShadow {
                transformation: u.transformation,
                model: ee_render::gfx::raster::EeGfxModel::loaded(
                    ee_render::gfx::effect_reads::Gobj(source).shadow_model(),
                ),
                texture: ee_render::gfx::raster::EeGfxTexture::loaded(
                    ee_render::gfx::effect_reads::Gobj(source).shadow_texture(),
                ),
                category: u.category as i32,
                shadow_scale: u.shadow_scale,
                ground_z: u.ground_z,
                scale: u.scale,
                class_scale: list_u.class_scale,
                opacity: u.opacity,
            });
        }
    }
    let scene = EeGfxShadowScene {
        context: std::ptr::null_mut(),
        shadows: &shadows,
        units: &units,
        draw_shadows: draw,
        space_map: snapshot().space_map,
        tile_water: gs_tile_water,
        draw_effects: gs_effects,
    };
    super::ro_models::scene_shadows(true);
    ee_gfx_ground_shadows_render(raster(), &scene);
    super::ro_models::scene_shadows(false);
}

// ---- EEROTerrain

fn te_media() -> EeGfxTerrainMedia {
    EeGfxTerrainMedia {
        mip_levels_to_drop: super::global_objects::with_pref(|p| p.mMIPLevelsToDrop as u32),
        trilinear: super::global_objects::with_pref(|p| p.mTrilinearFilter),
        draw_clouds: super::global_objects::with_pref(|p| p.mDisplayClouds),
    }
}

/// EEROTerrain::FrameStarting: the sky colours and models, the clouds (a black fog on space maps instead), the fog
/// of war (all seen for see-all or the free camera), the map's grid runs and the terrain's snapshot.
pub fn ee_gamecpp_te_frame_starting(ro: *mut c_void) {
    super::render_object::ee_gamecpp_ro_fn10c036(ro);
    let (time_of_day, cloud_offset) = super::render_object::time_of_day_and_cloud_offset();
    let frame = EeGfxTerrainFrame {
        time_of_day,
        size: (crate::gamecpp::records::world_map_rts().mSize as i64) as i32,
        width: (crate::gamecpp::records::world_map_rts().mL195614 as i64) as i32,
        space_map: world_terrain().is_space_map(),
        cloud_offset,
        media: te_media(),
    };
    #[cfg(not(test))]
    te_sky_meshes(&frame);
    let out = ee_gfx_ro_terrain_frame(raster(), &frame);
    let current = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
    let (runs, mesh) = {
        let fog = super::gfxops_direct::fog_color_mut();
        (fog.red, fog.green, fog.blue) = (out.fog.red, out.fog.green, out.fog.blue);
        super::render_object::set_cloud_offset(out.cloud_offset);
        super::render_object::ee_gamecpp_ro_fn10e8d1(ro);
        let all_seen =
            super::records::ref_of(crate::gamecpp::records::pl_rts(current)).mSeesAll || globals::get!(gFreeCamera);
        let mesh = world_render_terrain_mut();
        mesh.update_fog_of_war(world_terrain(), all_seen);
        let runs = super::map_more::map_ref(super::map::world_map())
            .tile_runs
            .as_slice()
            .iter()
            .map(|r| [r.mStartX, r.mStartY, r.mEndX, r.mEndY])
            .collect();
        (runs, &*mesh)
    };
    snapshot().grid_runs = runs;
    sn_take_terrain();
    #[cfg(not(test))]
    te_terrain_frame(&frame, mesh);
    #[cfg(test)]
    let _ = mesh;
}

/// The texture pack's file and load a loaded texture's first frame was decoded from (owner-approved 2026-12-10), for
/// a pass that decodes the file again; None when it is the original's (the pass's own file and load then).
#[cfg(not(test))]
pub(crate) fn decoded_as(
    r: &mut ee_render::renderer::Renderer,
    texture: Option<ee_render::renderer::textures::AnimatedTextureId>,
) -> Option<(String, ee_render::renderer::textures::TextureLoad)> {
    texture.and_then(|t| r.animated_textures_mut().packed_as(t)).map(|(file, load)| (file.to_owned(), load))
}

/// A texture file's PNG as a pass decodes it: a pack file (`packed`) on the data path, else [`sky_texture_png`].
#[cfg(not(test))]
pub(crate) fn pass_texture_png(name: &str, packed: bool) -> Option<ee_base::png::PngTexture> {
    if packed {
        super::ro_models::texture_png(name)
    } else {
        sky_texture_png(name)
    }
}

/// A sky texture's PNG (`textures\<name>`: `Data/Textures/<name>.png` under the data root, the classic loads'
/// file).
#[cfg(not(test))]
pub(crate) fn sky_texture_png(name: &str) -> Option<ee_base::png::PngTexture> {
    let stem = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let bytes = std::fs::read(format!("Data/Textures/{stem}.png")).ok()?;
    ee_base::png::png_to_texture(&[&bytes]).ok()
}

/// The wgpu renderer's sky this frame (docs/progress/renderer-simplification-plan.md R3.1): the
/// meshes built from the sky facts, and their textures, into the frame's description.
#[cfg(not(test))]
fn te_sky_meshes(frame: &EeGfxTerrainFrame) {
    use ee_render::gfx::ro_terrain::{sky_meshes, CLOUD_TEXTURE_NAME, STAR_TEXTURE_NAME};
    use ee_render::renderer::{sky::SkyDraw, textures::TextureLoad};
    ee_render::gx::ffi::with_renderer(|r| {
        if r.frame_mut().is_none() {
            return;
        }
        let load =
            TextureLoad { drop_levels: frame.media.mip_levels_to_drop, mip_maps: frame.media.trilinear, opaque: false };
        let (mut cloud, mut stars) = (None, None);
        // the sky's own files and load, or the pack's file its load decoded
        let (cloud_texture, star_texture) = ee_render::gfx::ro_terrain::sky_textures();
        let mut sky = |name: &str, texture: ee_render::gfx::raster::EeGfxTexture| match decoded_as(
            r,
            texture.material().map(|m| m.texture),
        ) {
            Some((file, packed)) => r.textures_mut().named(&file, packed, || pass_texture_png(&file, true)),
            None => r.textures_mut().named(name, load, || sky_texture_png(name)),
        };
        if frame.space_map {
            stars = sky(STAR_TEXTURE_NAME, star_texture);
        } else if frame.media.draw_clouds {
            cloud = sky(CLOUD_TEXTURE_NAME, cloud_texture);
        }
        let meshes = sky_meshes(frame, cloud, stars);
        if let Some(f) = r.frame_mut() {
            f.sky = Some(SkyDraw::new(meshes));
        }
    });
}

/// The wgpu renderer's terrain this frame (docs/progress/renderer-simplification-plan.md R3.2), after frame start
/// planned, lit and moved it: the chunks of the map's points under the visible window that are new or changed, the
/// window's fog of war and ripple, the visible plan's polygons material by
/// material with their textures.
#[cfg(not(test))]
fn te_terrain_frame(frame: &EeGfxTerrainFrame, mesh: &TerrainRender) {
    use ee_render::renderer::terrain::{
        corners_by_material, grid_corners, grid_line_corners, highlight_corners, material_order, plan_polygons,
        plan_window, LineDraw, TerrainDraw, TerrainPoints, TerrainSampler,
    };
    use ee_render::renderer::textures::TextureLoad;
    if ee_render::gx::ffi::with_renderer(|r| r.frame_mut().is_none()) {
        return;
    }
    let terrain = world_terrain();
    // the materials' textures by name, with their loads (read outside the renderer)
    let map: Vec<(Option<PassFile>, u32)> =
        mesh.material_map_in_order().into_iter().map(|(texture, index)| (te_texture_named(texture), index)).collect();
    // the editor's brush, the map's coloured rectangles, and the map's grid runs
    let (highlights, grid_runs) = {
        let s = snapshot();
        let brush =
            s.brush_shown.then_some((s.brush_tiles, TE_BRUSH_COLOR, ee_render::gfx::ro_terrain::HIGHLIGHT_OPACITY));
        let highlights: Vec<_> =
            brush.into_iter().chain(s.colored.iter().map(|c| (c.mRect, c.mColor, c.mOpacity))).collect();
        (highlights, s.grid_runs.clone())
    };
    let grid_mode = crate::rts::render_objects::grid_mode() != 0;
    let grid_phase = globals::get!(gU4E9330);
    let sampler = TerrainSampler::for_settings(
        frame.media.trilinear,
        super::global_objects::with_pref(|p| p.mTextureFiltering) as u32,
    );
    ee_render::gx::ffi::with_renderer(|r| {
        let (ripple, time) = r.terrain_ripple();
        let points = mesh.points(terrain);
        let size = points.size();
        let plan = mesh.plan();
        let mut draw = TerrainDraw { points: size, sampler, ..TerrainDraw::default() };
        match plan_window(plan, size) {
            None => draw.empty_view = true,
            Some(window) => {
                let cliff_count = if terrain.is_space_map() { mesh.space_cliff_texture_count() as u32 } else { 0 };
                let resolved: Vec<_> = map
                    .iter()
                    .map(|(named, index)| {
                        let is_cliff = *index >= 1 && *index <= cliff_count;
                        let texture = named.as_ref().and_then(|(name, load, packed)| {
                            if is_cliff {
                                r.textures_mut().named_a4r4g4b4(name, *load, || pass_texture_png(name, *packed))
                            } else {
                                r.textures_mut().named(name, *load, || pass_texture_png(name, *packed))
                            }
                        });
                        (texture, *index)
                    })
                    .collect();
                let order = material_order(&resolved, terrain.is_space_map());
                let cliff_textures: Vec<Option<ee_render::renderer::textures::TextureId>> =
                    resolved.iter().filter(|&&(_, idx)| idx >= 1 && idx <= cliff_count).map(|&(t, _)| t).collect();
                draw.chunks = r.terrain_chunks(&points, window);
                draw.window = mesh.terrain_window(terrain, window, ripple, time);
                (draw.corners, draw.draws) = corners_by_material(&plan_polygons(plan), &order, &draw.window);
                if !cliff_textures.is_empty() {
                    for d in &mut draw.draws {
                        if d.texture.is_some() && cliff_textures.contains(&d.texture) {
                            d.point_sample = true;
                        }
                    }
                }
                let (x0, y0) = (plan.bottom_left_x, plan.bottom_left_y);
                let bounds = (
                    x0,
                    y0,
                    plan.tile_width.wrapping_add(x0).wrapping_add(1),
                    plan.tile_height.wrapping_add(y0).wrapping_add(1),
                );
                let visible = |x: u32, y: u32| plan.is_point_visible(x, y);
                for &(rect, color, opacity) in &highlights {
                    draw.highlights.extend(highlight_corners(rect, color, opacity, bounds, visible, |x, y| {
                        terrain.is_valid_tile(x, y)
                    }));
                }
                if grid_mode {
                    let start = draw.grid_corners.len() as u32;
                    draw.grid_corners.extend(grid_corners(bounds, visible));
                    let end = draw.grid_corners.len() as u32;
                    if end > start {
                        // Classic `DrawTerrainGrid` leaves the last terrain material's texture bound when no
                        // highlights were drawn, modulating the red grid lines by its texel at UV (0, 0).
                        let inherited =
                            if draw.highlights.is_empty() { order.last().and_then(|&(t, _)| t) } else { None };
                        draw.grid_draws.push(LineDraw { texture: inherited, corners: start..end });
                    }
                }
                if !grid_runs.is_empty() {
                    let area_load = TextureLoad { drop_levels: 0, mip_maps: false, opaque: true };
                    let area_tex = match decoded_as(r, area_effect_texture().material().map(|m| m.texture)) {
                        Some((file, packed)) => r.textures_mut().named(&file, packed, || pass_texture_png(&file, true)),
                        None => r
                            .textures_mut()
                            .named("textures\\AreaEffect", area_load, || sky_texture_png("textures\\AreaEffect")),
                    };
                    let start = draw.grid_corners.len() as u32;
                    draw.grid_corners.extend(grid_line_corners(
                        &grid_runs,
                        grid_phase,
                        area_tex.is_some(),
                        bounds,
                        visible,
                        |x, y| terrain.z(x, y),
                    ));
                    let end = draw.grid_corners.len() as u32;
                    if end > start {
                        draw.grid_draws.push(LineDraw { texture: area_tex, corners: start..end });
                    }
                }
            }
        }
        if let Some(f) = r.frame_mut() {
            f.terrain = Some(draw);
        }
    });
}

/// A file a pass decodes: its name, its load and whether it is the texture pack's.
#[cfg(not(test))]
type PassFile = (String, ee_render::renderer::textures::TextureLoad, bool);

/// A terrain or water texture's file and load as the new renderer decoded it (the pack's when it decoded the pack's
/// file) and whether it is the pack's (None: no texture).
#[cfg(not(test))]
pub(crate) fn te_texture_named(texture: Option<ee_render::renderer::textures::AnimatedTextureId>) -> Option<PassFile> {
    let texture = texture?;
    ee_render::gx::ffi::with_renderer(|r| {
        let a = r.animated_textures_mut();
        match a.packed_as(texture) {
            Some((file, load)) => Some((file.to_owned(), load, true)),
            None => a.loaded_as(texture).map(|(name, load)| (name.to_owned(), load, false)),
        }
    })
}

/// The lights the classic `Light` gathered, to the new renderer's terrain (its points are lit with them until the
/// next; None: none gathered, the last stay).
pub(crate) fn te_terrain_lights(lights: Option<ee_render::renderer::terrain::TerrainLights>) {
    #[cfg(not(test))]
    if let Some(lights) = lights {
        ee_render::gx::ffi::with_renderer(|r| r.set_terrain_lights(lights));
    }
    #[cfg(test)]
    let _ = lights;
}

/// The water's ripple and clock as `TransformToCamera` left them, to the new renderer's terrain (the underwater
/// points' heights).
pub(crate) fn te_terrain_ripple(ripple: (ee_render::renderer::terrain::Ripple, f32)) {
    #[cfg(not(test))]
    ee_render::gx::ffi::with_renderer(|r| r.set_terrain_ripple(ripple));
    #[cfg(test)]
    let _ = ripple;
}

/// The scene's camera and fog on the frame's terrain (when the new renderer draws it), before the terrain's scene.
#[cfg(not(test))]
pub fn te_place_terrain() {
    use ee_render::renderer::terrain::{polyline_3d_corners, LineDraw};
    let viewport = *super::rast::frame_viewport_mut();
    let orthographic = orthographic();
    let fog = super::render_object::scene_fog();
    let lines: Vec<_> = super::ro_lists::lines_snapshot().into_iter().collect();
    ee_render::gx::ffi::with_renderer(|r| {
        // (the lines' texture at the frame it shows: the area-effect texture's one)
        let resolved: Vec<_> = lines
            .iter()
            .map(|(pts, texture, width)| {
                let tex = texture.material().and_then(|m| r.animated_textures_mut().resolve(m)).and_then(|(t, _)| t);
                (pts, tex, *width)
            })
            .collect();
        if let Some(t) = r.frame_mut().and_then(|f| f.terrain.as_mut()) {
            ee_render::renderer::terrain::place_terrain(t, &viewport, orthographic, fog);
            for (pts, tex, width) in resolved {
                let start = t.grid_corners.len() as u32;
                t.grid_corners.extend(polyline_3d_corners(pts, width, tex.is_some()));
                let end = t.grid_corners.len() as u32;
                if end > start {
                    t.grid_draws.push(LineDraw { texture: tex, corners: start..end });
                }
            }
        }
    });
}

/// The scene's camera and lights on the frame's sky (when the new renderer draws it), before the terrain's scene.
#[cfg(not(test))]
pub fn te_place_sky() {
    let (fade, cloud) = super::render_object::sky_lights();
    let viewport = *super::rast::frame_viewport_mut();
    let orthographic = orthographic();
    ee_render::gx::ffi::with_renderer(|r| {
        if let Some(sky) = r.frame_mut().and_then(|f| f.sky.as_mut()) {
            ee_render::gfx::ro_terrain::place_sky(sky, &viewport, orthographic, fade, cloud);
        }
    });
}

/// EEROTerrain::CreateSkyModel: the sky dome, the stars, the clouds (when on) and the area-effect textures (ee_gfx
/// ro_terrain.rs).
pub fn ee_gamecpp_te_create_sky_model() {
    let media = te_media();
    // SAFETY: the raster table and the media live through the call
    let textures = ee_gfx_ro_terrain_create(raster(), &media);
    *area_textures() = Some(textures);
}

/// EEROTerrain::ReleaseSkyModels: the sky, cloud and star models and textures, and the area-effect textures.
pub fn ee_gamecpp_te_release_sky_models() {
    ee_gfx_ro_terrain_release();
    *area_textures() = None;
}

/// `gAreaEffectTexture` (0x5293f4: the area effects' ring texture, the ground circles' 3D lines, the grid lines) and
/// `gCircleAreaEffectTexture` (0x5293f8), the renderer's, from the sky model's creation to its release.
static AREA_TEXTURES: Mutex<Option<ee_render::gfx::ro_terrain::EeGfxTerrainTextures>> = Mutex::new(None);

fn area_textures() -> MutexGuard<'static, Option<ee_render::gfx::ro_terrain::EeGfxTerrainTextures>> {
    AREA_TEXTURES.lock().unwrap_or_else(|e| e.into_inner())
}

/// `gAreaEffectTexture`.
pub(crate) fn area_effect_texture() -> ee_render::gfx::raster::EeGfxTexture {
    area_textures().map_or(ee_render::gfx::raster::EeGfxTexture::NONE, |t| t.area_effect)
}

/// The brush highlight's colour (`gBrushHighlightColor` 0x5293e8: GEColor's default white).
#[cfg(not(test))]
const TE_BRUSH_COLOR: [f32; 3] = [1.0, 1.0, 1.0];

fn te_draw(_: *mut c_void) {
    #[cfg(not(test))]
    crate::rts::frame::run_pass(ee_render::renderer::Pass::Terrain);
}

fn te_effects(_: *mut c_void) {
    // SAFETY: the graphics thread's frame
    draw_effect_queue(4);
}

/// EEROTerrain::RenderScene: the terrain pass (with its highlights, grid, grid runs and 3D polylines) and the ground
/// effects (ee_gfx ro_terrain.rs), from the frame's snapshot; the sky is the wgpu sky pass's.
pub fn ee_gamecpp_te_render_scene(_ro: *mut c_void) {
    let scene = EeGfxTerrainScene { context: std::ptr::null_mut(), draw_terrain: te_draw, draw_effects: te_effects };
    // SAFETY: the raster table and the scene live through the call
    ee_gfx_ro_terrain_render(raster(), &scene);
}

// ---- the render snapshot (was ee/EERenderSnapshot.h's EERenderSnapshot)

/// The render phase's view of the world: plain data taken under the world's lock at the start of every frame (the
/// world-wide part by `ee_gamecpp_sn_take` in EEGraphics::FrameStarting, the terrain's in EEROTerrain's
/// FrameStarting) and read after the lock is released, while the physics tick runs.
#[derive(Default)]
pub(crate) struct Snapshot {
    /// the camera (`RTSWorld::mTransformation`, `mCameraYaw`, `mCameraPitch`): the effects' billboards and sprites
    pub(crate) camera: GeTransformation,
    pub(crate) camera_yaw: f32,
    pub(crate) camera_pitch: f32,
    /// `EEWorld::mInCinematic`: no rings, bars or labels
    pub(crate) in_cinematic: bool,
    /// the map (`gWorld.mMap`; 0 outside a game) whose terrain the frame draws: read in place, not copied (the
    /// heights and the tiles' viewer counts as the physics tick leaves them; r5a3's open item)
    map: usize,
    pub(crate) space_map: bool,
    /// the map's coloured rectangles with an opacity, back to front
    colored: Vec<EeMapColoredRectangle>,
    /// the scenario editor's brush highlight, in whole tiles (bottom, left, right, top)
    brush_shown: bool,
    brush_tiles: [i32; 4],
    /// the map's tile runs as of the frame (four longs each)
    grid_runs: Vec<[i32; 4]>,
}

impl Snapshot {
    /// The frame's map's terrain render state (None outside a game): drawn in place, not copied (its frame is the
    /// graphics thread's own).
    fn render(&self) -> Option<&'static TerrainRender> {
        (self.map != 0).then(|| super::rast::render_terrain_of(self.map))
    }

    /// The frame's map's terrain.
    fn terrain(&self) -> &'static TerrainField {
        super::rast::terrain_of(self.map)
    }
}

/// The frame's snapshot (graphics thread only).
pub(crate) fn snapshot() -> MutexGuard<'static, Snapshot> {
    static SNAPSHOT: OnceLock<Mutex<Snapshot>> = OnceLock::new();
    SNAPSHOT
        .get_or_init(|| Mutex::new(Snapshot { camera: GeTransformation::IDENTITY, ..Default::default() }))
        .lock()
        .unwrap()
}

/// `gOrthographicView`.
#[cfg(not(test))]
fn orthographic() -> bool {
    super::orthographic()
}

/// EETakeRenderSnapshot: the camera, its yaw and pitch, the cinematic, the terrain mesh and the space map, as the
/// render phase reads them after the world's lock is released.
pub fn ee_gamecpp_sn_take() {
    // the world's camera, read under the world's lock
    let camera = super::records::g_rts().mTransformation;
    let yaw = super::records::g_rts().mCameraYaw;
    let pitch = super::records::g_rts().mCameraPitch;
    let cinematic = super::records::g_fields().mInCinematic;
    let map = super::map::world_map();
    let mut s = snapshot();
    s.camera = camera;
    s.camera_yaw = yaw;
    s.camera_pitch = pitch;
    s.in_cinematic = cinematic;
    s.map = map;
    s.space_map = map != 0 && super::rast::terrain_of(map).is_space_map();
}

/// EETakeTerrainSnapshot (EEROTerrain's frame): the map's coloured rectangles back to front under their lock (a zero
/// opacity erases the element; the others are kept in that order) and the editor's brush highlight.
fn sn_take_terrain() {
    let map = super::map::world_map();
    let mut colored = Vec::new();
    if map != 0 {
        let m = crate::rts::map::map_mut(map);
        if !m.colored_rectangles.is_empty() {
            let lock = super::ts_section(m.colored_rectangles_lock_handle());
            lock.enter(&ee_base::ts::PlatHost);
            for i in (0..m.colored_rectangles.len()).rev() {
                let c = m.colored_rectangles[i];
                if c.mOpacity != 0.0 {
                    colored.push(c);
                } else {
                    m.colored_rectangles.remove(i);
                }
            }
            lock.leave(&ee_base::ts::PlatHost);
        }
    }
    let mut brush = None;
    if !super::records::ui_manager().mScenarioEditorForm.is_null() {
        let r = super::gfxops_direct::brush_rectangle();
        if super::brush_highlight_shown() {
            // the rectangle's left, top, right, bottom in whole tiles, stored as a U2DRectangle (bottom first)
            brush = Some([floor(r.bottom), floor(r.left), floor(r.right), floor(r.top)].map(|v| v as i32));
        }
    }
    let mut s = snapshot();
    s.colored = colored;
    s.brush_shown = brush.is_some();
    if let Some(tiles) = brush {
        s.brush_tiles = tiles;
    }
}

// ---- EEMouse

/// The extra mouse pointers, loaded in this order into the frame's slots 10..23 (0x4be124).
const MO_POINTER_FILES: [&CStr; 14] = [
    c"Textures\\Convert Pointer.png",
    c"Textures\\Board Transport Pointer.png",
    c"Textures\\Leave Transport Pointer.png",
    c"Textures\\Calamity Pointer.png",
    c"Textures\\Invalid Calamity Pointer.png",
    c"Textures\\Rally Point Pointer.png",
    c"Textures\\Protected Conversion Pointer.png",
    c"Textures\\Protected Calamity Pointer.png",
    c"Textures\\Heal.png",
    c"Textures\\Invalid Heal.png",
    c"Textures\\Patrol Pointer.png",
    c"Textures\\Garrison Pointer.png",
    c"Textures\\Flare Pointer.png",
    c"Textures\\Attack Ground Pointer.png",
];

/// EEMouse::Load: the 14 extra pointer images into the frame's slots 10..23 (RTSMouse::LoadPointer), then the
/// engine's pointers (RTSMouse::Load); the first load error.
#[cfg(not(test))]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn ee_gamecpp_mo_load(mouse: *mut c_void, screen: *mut c_void) -> i32 {
    exec_rv(RvCmd::MouseLoad(mouse as usize, screen as usize))
}

enum RvCmd<'a> {
    #[cfg(not(test))]
    MouseLoad(usize, usize),
    RfilWrite(&'a ee_sim::World, &'a rfil::EeGfxRfilFrame),
    StormMove(*mut c_void, i32, i32, &'a mut [i32; 4]),
}

fn exec_rv(cmd: RvCmd<'_>) -> i32 {
    // SAFETY: live mouse/screen, rfil record, and storm effect handles
    unsafe {
        match cmd {
            #[cfg(not(test))]
            RvCmd::MouseLoad(mouse, screen) => {
                use crate::rts::mouse::{load_pointer, MouseCpp};
                use ee_base::shim::ShimFfi;
                let mut result: i32 = 0;
                for (i, name) in MO_POINTER_FILES.iter().enumerate() {
                    if result != 0 {
                        break;
                    }
                    let slot = ShimFfi.slot(mouse, 10 + i as u32);
                    result = load_pointer(&mut ShimFfi, name, screen, &mut *slot);
                }
                if result == 0 {
                    result = crate::rts::mouse::ffi::load_direct(mouse, screen);
                }
                result
            }
            RvCmd::RfilWrite(w, f) => {
                rfil::write(w, f);
                0
            }
            RvCmd::StormMove(effect, x, y, b) => {
                ee_gfx_effect_storm_move(effect as *mut EeGfxEffectHead, x, y, b.as_mut_ptr()) as i32
            }
        }
    }
}

/// EEMouse::Release: the extra pointer images (the frame's op 5), then the engine's (RTSMouse::Release: op 6); 0.
#[cfg(not(test))]
pub fn ee_gamecpp_mo_release(mouse: *mut c_void) -> i32 {
    use crate::rts::mouse::MouseCpp;
    use ee_base::shim::ShimFfi;
    ShimFfi.frame_call(mouse as usize, 5, 0, std::ptr::null(), false);
    ShimFfi.frame_call(mouse as usize, 6, 0, std::ptr::null(), false);
    0
}

// ---- RFIL (TEST ONLY: ee/EERenderCapture.h)

/// RFIL's fill record of the frame (EERenderObject::FillRenderLists, under the world's read lock): the render lists'
/// view and the world's key. `info` is FillRenderLists' frame state (EERenderFrameInfo).
pub fn rc_fill(picked_unit: P, yaw: f32, fighting: f32, frame: u32, ambient: bool, sway: u32, unit_count: f32) {
    if !rfil::active() {
        return;
    }
    let mut f = lists_view();
    f.frame = frame;
    f.ticks = if super::globals::have!(gPhysics) {
        (crate::gamecpp::records::g_physics_rts().mTicksRun as i64) as u32
    } else {
        0
    };
    f.sway = sway;
    f.yaw = yaw;
    f.world_transformation = super::records::g_rts().mTransformation;
    f.flags = (if crate::gamecpp::globals::get!(gFreeCamera) { 1 } else { 0 })
        | (if super::orthographic() { 2 } else { 0 })
        | (if ambient { 4 } else { 0 });
    f.picked = if picked_unit != 0 { super::unit_id(picked_unit) as i32 } else { -1 };
    f.world_key = super::render_object::ee_gamecpp_ro_world_key();
    f.fighting = fighting;
    f.unit_count = unit_count;
    crate::sim_world::with_world(|w| exec_rv(RvCmd::RfilWrite(w, &f)));
}

// ---- EEEffect's storm bounds (EEEffectHost.cpp)

/// A `U2DRectangle<long>` as the C++ stores it: bottom, left, right, top.
pub struct EeGameCppTileBounds {
    bottom: i32,
    left: i32,
    right: i32,
    top: i32,
}

fn fx_put_bounds(out: &mut EeGameCppTileBounds, b: &[i32; 4]) {
    out.left = b[0] as i32;
    out.top = b[1] as i32;
    out.right = b[2] as i32;
    out.bottom = b[3] as i32;
}

/// EEEffect::Move (the weather storms'): every tile one step towards its place around the new centre, the storm
/// recentred on the terrain there; the tiles' bounds written when it moved (ee_gfx effect_storm.rs).
///
/// # Safety
/// `effect` is a live effect, `bounds` its caller's rectangle.
pub fn ee_gamecpp_fx_storm_move(effect: *mut c_void, x: i32, y: i32, out: &mut EeGameCppTileBounds) {
    let mut b = [out.left as i32, out.top as i32, out.right as i32, out.bottom as i32];
    if exec_rv(RvCmd::StormMove(effect, x as i32, y as i32, &mut b)) != 0 {
        fx_put_bounds(out, &b);
    }
}

/// EEEffect::GetBounds: the storm's tiles' bounds, written when it has tiles.
pub fn ee_gamecpp_fx_storm_bounds(record: *const c_void, bounds: &mut EeGameCppTileBounds) {
    let mut b = [0i32; 4];
    if ee_gfx_storm_bounds(super::records::ref_of(record.cast::<EeGfxEffectRecord>()), &mut b) {
        fx_put_bounds(bounds, &b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_files_and_the_panel_corners() {
        assert_eq!(MO_POINTER_FILES.len(), 14);
        assert_eq!(MO_POINTER_FILES[0].to_bytes(), b"Textures\\Convert Pointer.png");
        assert_eq!(MO_POINTER_FILES[13].to_bytes(), b"Textures\\Attack Ground Pointer.png");
        assert!(MO_POINTER_FILES.iter().all(|n| n.to_bytes().starts_with(b"Textures\\")));
        assert_eq!(GU_PANEL_TOP, 0.716_666_64_f32);
        assert_eq!((1024.0f32 * GU_RIGHT_PANEL_LEFT), 847.36);
    }

    #[test]
    fn an_empty_map_has_no_pairs() {
        let p = EeGfxRfilPairs { data: std::ptr::null(), count: 0 };
        assert!(pairs(&p).is_empty());
        let mut r = EeGameCppTileBounds { bottom: 0, left: 0, right: 0, top: 0 };
        fx_put_bounds(&mut r, &[1, 2, 3, 4]);
        assert_eq!((r.left, r.top, r.right, r.bottom), (1, 2, 3, 4));
    }
}
