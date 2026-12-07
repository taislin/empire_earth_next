//! The Graphics Thread's cases answered in Rust (LLE/UI round 12; were EEGraphics.cpp's EEGraphicsOp, EECore9OpA,
//! EERoUnitsOp, EEPickOps and EECore9OpB cases): the render passes', the picker's and the effects' questions about the
//! units, classes, players, groups, graphic objects and effects, the render flags, and their calls on the GE objects
//! (the window, the rasterizer's screens and surfaces, the texts, lines, models and materials), each the C++
//! statement it replaced: a record read, a world-layout read or the Rust export the C++ member forwarded to. None: the
//! C++ answers. The tests run no C++, so there every operation is left to the test's own panic (as
//! gameops_direct.rs).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use super::{O, P};

/// The integer answer of `op`, None when it is not one of these.
#[cfg(not(test))]
pub(super) fn int(op: O, p: P, a: &[i64; 8], f: &[f32; 8]) -> Option<i64> {
    imp::int(op, p, a, f)
}

/// The float answer of `op`.
#[cfg(not(test))]
pub(super) fn float(op: O, p: P, a: &[i64; 8]) -> Option<f64> {
    imp::float(op, p, a)
}

#[cfg(not(test))]
pub(super) fn new_picker_storage() -> P {
    imp::new_picker_storage()
}

#[cfg(test)]
pub(super) fn int(_: O, _: P, _: &[i64; 8], _: &[f32; 8]) -> Option<i64> {
    None
}

#[cfg(test)]
pub(super) fn float(_: O, _: P, _: &[i64; 8]) -> Option<f64> {
    None
}

#[cfg(test)]
pub(super) fn new_picker_storage() -> P {
    0
}

/// cbindgen:ignore
#[cfg(not(test))]
mod imp {
    use std::ffi::c_void;

    use ee_base::fs::CppFile;
    use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeTransformation};
    use ee_base::math::types::{GeColor, GeRectangle, GeVector};
    use ee_base::ts::{
        ee_ts_lock_read, ee_ts_lock_read_unlock, ee_ts_lock_write, ee_ts_lock_write_unlock, ee_ts_section_enter,
        ee_ts_section_leave, EeTsLock, EeTsSection,
    };
    use ee_base::ts::{ee_ts_section_free, ee_ts_section_new};
    use ee_render::dx7::draw_ffi::ee_dx7r_draw_lines;
    use ee_render::dx7::draw_ffi::{ee_dx7r_draw_model, ee_dx7r_draw_rhombus};
    use ee_render::dx7::rastobj::ee_dx7r_add_light;
    use ee_render::dx7::scrobj::ee_dx7sc_flag;
    use ee_render::dx7::surfobj::{ee_dx7sf_lock, ee_dx7sf_unlock};
    use ee_render::ge::bmpobj::EeGeBmpOp;
    use ee_render::ge::cppobj::{self, counted, plain};
    use ee_render::ge::game_hosts::ee_ge_game_prim_new;
    use ee_render::ge::game_hosts::ee_ge_game_text_new;
    use ee_render::ge::light::{
        ee_ge_light_set_color, ee_ge_light_set_direction, ee_ge_light_set_intensity, EeGeLight,
    };
    use ee_render::ge::manobj::{ee_ge_modman_create, ee_ge_modman_create_sub};
    use ee_render::ge::modobj::{
        ee_ge_mod_compute_bounding_volumes, ee_ge_mod_get, ee_ge_mod_prepare_transforms, ee_ge_mod_ptr,
        ee_ge_mod_set_transform, EeGeModPtr, EeGeModVal, EeGeModXf, EeGeModel,
    };
    use ee_render::ge::modobj::{ee_ge_pm_assign, ee_ge_pm_set_model};
    use ee_render::ge::prim::{
        ee_ge_prim_destroy, ee_ge_prim_place, ee_ge_prim_set_texture, ee_ge_prim_vertices4, EeGePrim, EeGePrimKind,
    };
    use ee_render::ge::prim::{ee_ge_prim_set_opacities, ee_ge_prim_set_xy};
    use ee_render::ge::rastobj::ee_ge_rast_placed_pixel_size;
    use ee_render::ge::rastobj::EeGeRastFog;
    use ee_render::ge::smallobj::{
        ee_ge_mat_set, ee_ge_mat_set_texture, ee_ge_text_color, ee_ge_text_extent_of, ee_ge_text_location,
        ee_ge_text_set_alignment, ee_ge_text_set_font, ee_ge_text_set_transparent, ee_ge_win_size, EeGeMat,
        EeGeMatField,
    };
    use ee_render::ge::smallobj::{ee_ge_text_destroy, EeGeText};
    use ee_render::ge::texobj::{ee_ge_texman_load, EeGeTextureDescription};
    use ee_render::ge::viewport::GeViewport;
    use ee_render::geval::vertarr::{
        ee_ge_pa_set_index, ee_ge_pa_set_indices, ee_ge_va_set, EeGePolygonArray, EeGeVaField, EeGeVertexArray,
    };
    use ee_render::geval::viewport_ffi::ee_ge_viewport_frustum_planes;
    use ee_render::gfx::effect_reads::{Gobj, GraphicEffect};
    use ee_render::gfx::geffect_table::{ee_gfx_geffect_count, ee_gfx_geffect_get};
    use ee_render::gfx::mesh::{
        EeGfxMeshTriangle, EeGfxMeshVertex, EE_GFX_MESH_COLOR, EE_GFX_MESH_COORD, EE_GFX_MESH_NORMAL,
        EE_GFX_MESH_OPACITY, EE_GFX_MESH_POINT,
    };
    use ee_render::gfx::pick_walk::EeGfxPickEntry;
    use ee_render::gfx::scene::EeGfxSceneFade;
    use ee_render::gfx::tags::EeGfxTagList;
    use ee_sim::combat::captured::effect_weapon_point;
    use ee_sim::combat::geometry::{
        EeCombatWeaponIn, EE_COMBAT_WEAPON_KIND_DEFAULT, EE_COMBAT_WEAPON_KIND_POINT, EE_COMBAT_WEAPON_KIND_TURRET,
    };
    use ee_sim::units::goal_calls::{ee_units_goal_point, ee_units_location_goal_of};
    use ee_sim::units::goal_obj::ee_units_goal_call;
    use ee_sim::units::group_host::ee_units_group_unit;
    use ee_sim::units::rust_goal::{EE_UNITS_GOAL_LOAD_FIELDS, EE_UNITS_GOAL_LOCATION};
    use ee_ui::direct::manager_call;
    use ee_ui::managerobj::EeUiManagerCall;

    use super::super::global_objects as gobj;
    use super::super::globals;
    use super::super::records as rec;
    use super::super::{map, pobj, rast, O, P};
    use crate::rts::ge_direct as ge;
    use ee_base::math::types::Ge3DPlane;
    use ee_render::ge::tmobj::{
        ee_ge_tm_get, ee_ge_tm_get_pair, ee_ge_tm_plane, ee_ge_tm_point, ee_ge_tm_tile, EeGeTmVal,
    };
    use ee_render::geval::viewport_ffi::ee_ge_viewport_set_orthographic_rectangle;

    /// A preference global's value (`gOrthographicView`, ...: references into `gGamePreferences`).
    fn pref<T: Copy>(r: &gobj::EeRef) -> T {
        // SAFETY: the reference's constant address in the live preferences
        unsafe { *(r.0 as *const T) }
    }

    /// `gRasterizer`.
    fn rasterizer() -> usize {
        globals::get!(gRasterizer) as usize
    }

    /// `EEUnitPicker`'s members (no base; EEGraphics.cpp's EEPickOps::Op asserts their places).
    #[repr(C)]
    struct PickerFields {
        viewport: GeViewport,
        lock: *const EeTsSection,
        entries: *mut EeGfxPickEntry,
        capacity: u32,
        count: u32,
        show_hidden: i32,
        orthographic: bool,
    }

    pub(super) fn new_picker_storage() -> P {
        // SAFETY: zero-initialized PickerFields (immediately populated by pz_construct)
        let boxed: Box<PickerFields> = Box::new(unsafe { std::mem::zeroed() });
        Box::into_raw(boxed) as P
    }

    fn picker<'a>(p: P) -> &'a mut PickerFields {
        // SAFETY: a live picker (the callers' contract)
        unsafe { &mut *(p as *mut PickerFields) }
    }

    fn entry<'a>(e: P) -> &'a mut EeGfxPickEntry {
        // SAFETY: a live picker entry
        unsafe { &mut *(e as *mut EeGfxPickEntry) }
    }

    /// The scene's one light (was EERenderObject.cpp's gU4E9198, GELight's record, made by `ee_ge_light_init`) and
    /// its index in the rasterizer (gU4E9190); the DX7 rasterizer keeps the light's address.
    struct SceneLight(std::cell::UnsafeCell<Option<EeGeLight>>, std::cell::UnsafeCell<u32>);
    // SAFETY: the graphics thread alone reads and writes it (the render passes' ops)
    unsafe impl Sync for SceneLight {}
    static LIGHT: SceneLight = SceneLight(std::cell::UnsafeCell::new(None), std::cell::UnsafeCell::new(0));

    fn light() -> *mut EeGeLight {
        // SAFETY: the graphics thread's light, made on first use
        unsafe { (*LIGHT.0.get()).get_or_insert_with(EeGeLight::new) as *mut EeGeLight }
    }

    /// The render passes' storage (were EERenderObject.cpp's and EEROUnits.cpp's globals; the graphics thread's
    /// alone): the light fade and letterbox (sSceneFade), the ambient (gU4E9338) and fog (gU4E9220) colours, the sun
    /// direction (gU4E9210), the health bars' two rhombi (sBars) and the line batch (sLines, new GELine[n]: a GELine
    /// is its Rust line alone, so the batch is the lines' array the rasterizer draws).
    struct Scene {
        fade: EeGfxSceneFade,
        ambient: GeColor,
        fog: GeColor,
        sun: GeVector,
        bars: [*mut EeGePrim; 2],
        lines: Vec<*mut EeGePrim>,
    }
    struct SceneCell(std::cell::UnsafeCell<Scene>);
    // SAFETY: the graphics thread alone reads and writes it (the render passes' ops)
    unsafe impl Sync for SceneCell {}
    const WHITE: GeColor = GeColor { red: 1.0, green: 1.0, blue: 1.0 };
    static SCENE: SceneCell = SceneCell(std::cell::UnsafeCell::new(Scene {
        fade: EeGfxSceneFade {
            light_fade: 1.0,
            light_fade_start: 1.0,
            fade_down: 0,
            fade_rate: 0.0,
            fade_time: 0.0,
            letterbox_direction: 1,
            letterbox_start: 1.0,
            letterbox_rate: 0.0,
            letterbox_time: 0.0,
            bars_cleared: false,
        },
        ambient: WHITE,
        fog: WHITE,
        sun: GeVector { x: 0.0, y: 0.0, z: 0.0 },
        bars: [std::ptr::null_mut(); 2],
        lines: Vec::new(),
    }));

    fn scene<'a>() -> &'a mut Scene {
        // SAFETY: the graphics thread's storage (see SceneCell)
        unsafe { &mut *SCENE.0.get() }
    }

    /// `GELine::SetColor`/`SetTextureCoordinates` (both ends) and `GERhombus::SetColorPerVertex`.
    fn prim_set(prim: *mut EeGePrim, op: EeGeBmpOp, v: [*const c_void; 4]) {
        // SAFETY: a live line or rhombus; the values the caller holds
        unsafe { ee_ge_prim_vertices4(prim, op, v[0], v[1], v[2], v[3]) }
    }

    /// The line batch's line `i`.
    fn line(i: i64) -> *mut EeGePrim {
        scene().lines[i as usize]
    }

    /// A complex unit's physical model's scale and frame (from the `Units` arena).
    fn physical_frame(cx: P) -> u32 {
        rec::with_unit(cx, |u| u.physical_model.frame)
    }

    fn physical_scale(cx: P) -> f32 {
        rec::with_unit(cx, |u| u.physical_model.scale)
    }

    /// `gUIManager`'s Rust manager call.
    fn ui(call: EeUiManagerCall, a: isize) -> isize {
        manager_call(globals::get!(gUIManager) as ee_ui::direct::Cpp, call, a, 0, 0)
    }

    /// A `GEVertexArray*`'s or `GEPolygonArray*`'s Rust array (cppobj CppArray; the game's arrays are the classes
    /// themselves, never the store gate's subclass).
    fn array<T>(a: usize) -> *mut T {
        // SAFETY: a live array
        unsafe { (*(a as *const cppobj::CppArray)).rust.cast() }
    }

    /// `model->GetVertexArray(0)` / `GetPolygonArray(0)`'s Rust arrays.
    fn model_arrays(m: P) -> (*mut EeGeVertexArray, *mut EeGePolygonArray) {
        // SAFETY: a live model's tables
        unsafe {
            (
                array(*(ee_ge_mod_ptr(model(m), EeGeModPtr::VertexArrays) as *const usize)),
                array(*(ee_ge_mod_ptr(model(m), EeGeModPtr::PolygonArrays) as *const usize)),
            )
        }
    }

    /// The effects' meshes built in Rust (gfx mesh.rs: the farm's, the volcano's) stored into the model's first vertex
    /// and polygon arrays (was EEEffectHost.cpp's EEStoreMesh): only the values each record says its builder set.
    fn store_mesh(m: P, vertices: &[EeGfxMeshVertex], triangles: &[EeGfxMeshTriangle]) {
        let (va, pa) = model_arrays(m);
        // SAFETY: the model's live arrays
        let (va, pa) = unsafe { (&mut *va, &mut *pa) };
        for (i, v) in vertices.iter().enumerate() {
            let i = i as u32;
            if v.set & EE_GFX_MESH_POINT != 0 {
                ee_ge_va_set(va, EeGeVaField::Point, i, &[v.point.x, v.point.y, v.point.z]);
            }
            if v.set & EE_GFX_MESH_NORMAL != 0 {
                ee_ge_va_set(va, EeGeVaField::Normal, i, &[v.normal.x, v.normal.y, v.normal.z]);
            }
            if v.set & EE_GFX_MESH_COORD != 0 {
                ee_ge_va_set(va, EeGeVaField::Uv, i, &[v.coord.u, v.coord.v]);
            }
            if v.set & EE_GFX_MESH_COLOR != 0 {
                ee_ge_va_set(va, EeGeVaField::Color, i, &[v.color.red, v.color.green, v.color.blue]);
            }
            if v.set & EE_GFX_MESH_OPACITY != 0 {
                ee_ge_va_set(va, EeGeVaField::Opacity, i, &[v.opacity]);
            }
        }
        for (i, t) in triangles.iter().enumerate() {
            if t.set != 0 {
                for (corner, &index) in t.v.iter().enumerate() {
                    ee_ge_pa_set_index(pa, i as u32, corner as u32, index);
                }
            }
        }
    }

    /// `gCollisionSphereMode`.
    fn collision_sphere_mode() -> i32 {
        globals::get!(gCollisionSphereMode)
    }

    /// `gFontTahoma10` (`tahoma`) or the labels' default font `gU531994`.
    fn text_font(tahoma: bool) -> *mut c_void {
        if tahoma {
            globals::get!(gFontTahoma10)
        } else {
            globals::get!(gU531994)
        }
    }

    use ee_sim::units::dm_body::game::ee_units_dm_body;

    /// `gSoundManager` (the Rust manager itself).
    fn sound_manager() -> usize {
        globals::get!(gSoundManager) as usize
    }

    /// `gTextureManager`.
    fn texture_manager() -> usize {
        globals::get!(gTextureManager) as usize
    }

    /// `gModelManager`.
    fn model_manager() -> usize {
        globals::get!(gModelManager) as usize
    }

    /// `gOrthographicView`.
    fn orthographic() -> bool {
        pref::<bool>(&gobj::gOrthographicView)
    }

    /// `gGameWindow`.
    fn game_window() -> usize {
        globals::get!(gGameWindow) as usize
    }

    /// `gFontTahoma16` (`big`) or `gFontTahoma12`.
    fn font(big: bool) -> *mut c_void {
        if big {
            globals::get!(gFontTahoma16)
        } else {
            globals::get!(gFontTahoma12)
        }
    }

    /// `gScreenIndex`.
    fn screen_index() -> u32 {
        pref::<u32>(&gobj::gScreenIndex)
    }

    /// `gRasterizer->GetRenderTarget(screen)`.
    fn render_target(screen: u32) -> usize {
        ge::rs(rasterizer(), screen).render_target as usize
    }

    /// A `GEModel*`'s Rust model.
    fn model(m: P) -> *mut EeGeModel {
        // SAFETY: a live model (the callers' contract)
        unsafe { counted(m) }
    }

    /// `model->GetMaterial(0)`'s Rust material.
    fn material0(m: P) -> *mut EeGeMat {
        // SAFETY: a live model's material table
        unsafe { counted(*(ee_ge_mod_ptr(model(m), EeGeModPtr::Materials) as *const usize)) }
    }

    /// A `GEText*`'s or a `GELine*`'s Rust object (their only member).
    fn obj<T>(o: P) -> *mut T {
        // SAFETY: a live text or line
        unsafe { plain(o) }
    }

    /// `unit->mComplexUnit`.
    fn complex(unit: P) -> P {
        rec::complex_of(unit)
    }

    /// `unit->GetUnitClass()`'s record.
    fn class_of<'a>(unit: P) -> &'a ee_sim::world::unit_class_fields::EeUnitsUnitClassFields {
        rec::uc(rec::unit_class(unit))
    }

    /// `unit->GetUnitID()` (0 for no unit, as the callers' `!= NULL ? ... : 0`).
    fn unit_id(unit: P) -> i64 {
        if unit == 0 {
            0
        } else {
            rec::with_unit(unit, |u| u.rts.mUnitID as i64)
        }
    }

    /// `EEUnitCast<EEComplexUnit>(unit)`.
    fn complex_cast(u: P) -> P {
        if u == 0 {
            return 0;
        }
        let kind = rec::with_unit(u, |unit| unit.rts.mObjectKind.mValue as usize);
        if ee_sim::units::kinds::EE_UNIT_OBJECT_KINDS[kind] & ee_sim::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT != 0 {
            u
        } else {
            0
        }
    }

    fn group(g: P) -> *mut ee_sim::units::group_obj::EeUnitsGroup {
        g as *mut _
    }

    /// `cx->mGoalQueues[index].mGoals` (the C++ indexed the vector unchecked).
    fn goal_queue(cx: P, index: i64) -> *const ee_sim::units::goals::EeUnitsGoalQueue {
        ee_sim::units::goals::unit_queues(cx as u64)[index as usize]
    }

    /// `EERustGoalCast(goal, kind)`: the goal when it is of the kind, else 0.
    fn goal_cast(goal: P, kind: u8) -> i64 {
        if goal != 0 && ee_sim::units::goal_obj::goal_kind_at(goal) as i64 == kind as i64 {
            goal as i64
        } else {
            0
        }
    }

    fn current_player() -> P {
        rec::world_current_player(rec::g_world())
    }

    pub(super) fn int(op: O, p: P, a: &[i64; 8], f: &[f32; 8]) -> Option<i64> {
        // SAFETY (every unsafe block): the C++ case's call, over the live objects the caller passed
        Some(unsafe {
            match op {
                // ---- the render flags (gGamePreferences' settings)
                O::RoOrthographic => pref::<bool>(&gobj::gOrthographicView) as i64,
                O::RoUnitLighting => pref::<bool>(&gobj::gUnitLighting) as i64,
                O::RoHiddenUnitsMode => pref::<i32>(&gobj::gHiddenUnitsMode) as i64,
                O::PzWindowWidth => pref::<u32>(&gobj::gGameWindowWidth) as u32 as i64,
                O::FwScreen => screen_index() as u32 as i64,
                // ---- the units
                O::RoUnitId => unit_id(p),
                O::RoUnitIsTree => class_of(p).mIsTree as i64,
                O::RoUnitTileSize => class_of(p).mTileSize as i64,
                O::RoUnitIsObstacle => class_of(p).mIsObstacle as i64,
                O::RoUnitComplexIsFoundation => rec::with_unit(complex(p), |u| u.complex.mIsFoundation as i64),
                O::RoUnitNextPart => rec::with_units(|units| {
                    let cx_id = units.get_by_handle(p as u64)?.unit.mComplexUnit?;
                    let next = units.get(cx_id)?.complex.mNextPart;
                    Some(units.handle_of_opt(next) as i64)
                })
                .unwrap_or(0),
                O::RoUnitHitPoints | O::FxUnGetHitPoints => rec::with_unit(p, |u| u.unit.mHitPoints as i64),
                O::RoUnitHitPointsIsOne => rec::with_unit(p, |u| (u.unit.mHitPoints == 1) as i64),
                O::RoComplexIsFoundation | O::FxIsFoundation => rec::with_unit(p, |u| u.complex.mIsFoundation as i64),
                O::RoClassUnitType => rec::uc(p).mUnitType as i32 as i64,
                O::RoNodeNext => map::node_next(p) as i64,
                O::RoNodeUnit => map::node_unit(p) as i64,
                O::RoNodeUnitIsTree => class_of(map::node_unit(p)).mIsTree as i64,
                O::FxCxTileX => rec::with_unit(p, |u| u.rts.mTileX as i64),
                O::FxCxTileY => rec::with_unit(p, |u| u.rts.mTileY as i64),
                O::FxUnitTile => rec::unit_tile(p) as i64,
                O::FxCxGetPlayer => rec::unit_player(p) as i64,
                O::FxDynComplex => complex_cast(p) as i64,
                // ---- the players and their groups
                O::RoPlayerId => (*rec::pl_rts(p)).mPlayerID as i64,
                O::RoViewedUnitId => unit_id(pobj(p).mViewedUnit.raw()),
                O::RoSelectedViewedUnitId => unit_id(pobj(p).mSelectedViewedUnit.raw()),
                O::GuSelectedGroup => pobj(p).mSelectedGroup.raw() as i64,
                O::GuGroupFirstUnit => ee_units_group_unit(group(p), 0) as i64,
                O::GuCurrentViewedUnit => pobj(current_player()).mSelectedViewedUnit.raw() as i64,
                O::FxGroupUnit => ee_units_group_unit(group(p), a[0] as u32 as i32) as i64,
                O::GuMainUiState => rec::main_form().map_or(0, |m| m.mUIState as i64),
                // ---- the graphic objects and effects (the registered object layout)
                O::RoGobjModel => Gobj(p).model(a[0] as usize) as i64,
                O::RoGobjTexture => Gobj(p).texture(a[0] as usize) as i64,
                O::RoGobjShadowTexture | O::GsShadowTexture => Gobj(p).shadow_texture() as i64,
                O::GsShadowModel => Gobj(p).shadow_model() as i64,
                O::RoGobjFrameCount => {
                    ee_ge_mod_get(model(Gobj(p).model(a[0] as usize)), EeGeModVal::FrameCount) as u32 as i64
                }
                O::FxGeffObject => GraphicEffect(p).object().map_or(0, |g| g.0) as i64,
                O::FxGeffLinked2 => GraphicEffect(p).linked(1) as i64,
                O::FxGeffLinked1TagKind => {
                    GraphicEffect(GraphicEffect(p).linked(0) as usize).fields().mTagPointKind as i64
                }
                // ---- the counted objects' Reference (UReferenceCounter's, ee_base util refcount.rs)
                O::FwGeffRef | O::FxModelReference => {
                    ee_base::util::refcount::reference(core::ptr::with_exposed_provenance_mut(p));
                    0
                }
                // ---- the effects' manager
                O::FwManagerRust => {
                    let m = rec::g_fields().mEffectManager;
                    if m.is_null() {
                        0
                    } else {
                        *(m as *const usize) as i64
                    }
                }
                // ---- the window, the rasterizer's screens and surfaces
                O::RuWindowWidth | O::RuWindowHeight => {
                    ee_ge_win_size(plain(game_window()), op == O::RuWindowHeight) as i64
                }
                O::GuTargetWidth => cppobj::surface_logical_size(render_target(screen_index()), false) as i64,
                O::GuTargetHeight => cppobj::surface_logical_size(render_target(screen_index()), true) as i64,
                O::RtTargetPixelFormat => ge::desc(render_target(a[0] as u32)).mPixelFormat as i64,
                O::RtTargetPixelDepth => ge::desc(render_target(a[0] as u32)).mPixelDepth as i64,
                O::RtCreateSurface => ge::raster_create_surface(
                    rasterizer(),
                    a[2] as u32,
                    core::ptr::with_exposed_provenance::<c_void>(a[0] as usize),
                    a[1] as usize as *mut *mut c_void,
                ) as i64,
                O::FxCreateSurface => ge::raster_create_surface(
                    rasterizer(),
                    screen_index(),
                    core::ptr::with_exposed_provenance::<c_void>(a[0] as usize),
                    a[1] as usize as *mut *mut c_void,
                ) as i64,
                O::RrTexture32 => {
                    ee_dx7sc_flag(ge::screen_dx7(ge::rs(rasterizer(), screen_index()).screen as usize), 6) as i64
                }
                O::PkFogAttributes => {
                    *(core::ptr::with_exposed_provenance_mut::<EeGeRastFog>(a[0] as usize)) =
                        ge::rs(rasterizer(), screen_index()).fog;
                    0
                }
                O::FxSurfaceLock => {
                    ee_dx7sf_lock(ge::sf(p));
                    0
                }
                O::FxSurfaceUnlock => {
                    ee_dx7sf_unlock(ge::sf(p));
                    0
                }
                O::FxSurfaceMemory => ge::surf_memory(p) as i64,
                O::FxSurfaceBytesPerRow => ge::surf_bytes_per_row(p) as i64,
                // ---- the texts and lines (their Rust objects)
                O::RoTextSetTransparent => {
                    ee_ge_text_set_transparent(obj(p), true);
                    0
                }
                O::RoTextSetColor => {
                    *(ee_ge_text_color(obj(p), true) as *mut [f32; 3]) = [f[0], f[1], f[2]];
                    0
                }
                O::RoTextSetCentred => {
                    ee_ge_text_set_alignment(obj(p), 1); // kTextAlignCenter
                    0
                }
                O::RoTextSetLocation => {
                    *ee_ge_text_location(obj(p)) = Ge2DPoint { x: f[0], y: f[1] };
                    0
                }
                O::RoTextSetText => {
                    ee_render::ge::smallobj::text_set_c_string(
                        obj(p),
                        core::ptr::with_exposed_provenance::<std::ffi::c_char>(a[0] as usize),
                    );
                    0
                }
                // the game's or the scenario editor's form: DrawClippedText(rectangle, text, NULL)
                O::RoMainGameDrawText | O::RoEditorDrawText => {
                    let form = if op == O::RoMainGameDrawText {
                        crate::screens::ui_objects::main_game_form()
                    } else {
                        crate::screens::ui_objects::editor_form()
                    };
                    let mut r = *(a[0] as usize as *const [f32; 4]);
                    let call = ee_ui::formobj::EeUiFormCall::DrawClippedText;
                    ee_ui::direct::form_call_f(form, call, p as isize, 0, &mut r) as i32 as i64
                }
                O::RoShowAllBackgrounds | O::RoHideAllBackgrounds => {
                    use crate::screens::main_form as mf;
                    let which = if op == O::RoShowAllBackgrounds {
                        mf::EE_SCREENS_MF_DO_SHOW_BACKGROUNDS
                    } else {
                        mf::EE_SCREENS_MF_DO_HIDE_BACKGROUNDS
                    };
                    crate::screens::main_form_ffi::member_of(crate::screens::ui_objects::main_game_form(), which, 0);
                    0
                }
                O::RoNewBitmap => ee_render::ge::cppobj::made::ee_ge_bitmap_make() as i64,
                // a graphic object's or sound object's LoadMedia / UnloadMedia (EEMedia's kind first: preload_media.rs)
                O::GobjLoadMedia
                | O::GobjUnloadMedia
                | O::FxSoundObjectLoad
                | O::FxSoundObjectUnload
                | O::FwMediaUnload => {
                    let load = matches!(op, O::GobjLoadMedia | O::FxSoundObjectLoad);
                    crate::preload_media::ee_media_load(core::ptr::with_exposed_provenance_mut(p), load);
                    0
                }
                O::FwMediaLoad => {
                    crate::preload_media::ee_media_load(core::ptr::with_exposed_provenance_mut(p), true) as i32 as i64
                }
                // the tiles, the players, the gates (map.rs, records.rs; ee_units ucn_noted.rs)
                O::FxTileTerrainType => map::tile_terrain_type(p) as i64,
                O::FxTileVisibleTo => map::tile_visible_to(p, a[0] as usize) as i64,
                O::FxTileSeenBy => map::tile_seen_by(p, a[0] as usize) as i64,
                O::FxPlIsAlly => map::player_is_ally(p, a[0] as usize) as i64,
                O::FxGatePart => {
                    ee_sim::units::ucn_noted::ee_units_ucn_gate_part(p as u64, a[0] as u64, a[1] as i32) as i64
                }
                // gSoundManager (the Rust manager itself): a sound object played for a referenced node, a node stopped
                O::FxPlayNodeNamed => {
                    let sample = crate::preload_media::sound_sample_id(p);
                    let s = &*crate::preload_media::sound_fields(p);
                    let manager = sound_manager();
                    ee_audio::sound::managerobj::ee_sound_manager_play_node(
                        manager, sample, s.mVolume, 0.0, 1.0, s.mLooping,
                    ) as i64
                }
                O::FxSoundStop => {
                    let manager = sound_manager();
                    ee_audio::sound::managerobj::ee_sound_manager_stop_node(manager, p, false);
                    0
                }
                // an effect's graphic object (EEMedia first in it), `gAEManager.HasEffect(kind, x, y, player, false,
                // &cx->mAreaEffects)`
                O::FwGeffMedia => {
                    crate::preload_media::ee_preload_effect_media(core::ptr::with_exposed_provenance_mut(p)) as i64
                }
                O::FwAreaEffect => {
                    let manager = gobj::gAEManager.as_mut_ptr().cast::<c_void>();
                    let list = std::ptr::addr_of_mut!(rec::cx(p).mAreaEffects) as *mut c_void;
                    let player = a[1] as u32 as u32;
                    let found = crate::screens::civ_whole_ffi::ee_screens_aem_find(
                        manager,
                        a[0] as i32 as i32,
                        f[0],
                        f[1],
                        player,
                        false,
                        list,
                    );
                    (!found.is_null()) as i64
                }
                // the doppelganger manager's members (its bodies: ee_units dm_body.rs)
                O::FxDoppelgangerGet => {
                    let unit = a[0] as usize;
                    ee_units_dm_body(
                        5,
                        core::ptr::with_exposed_provenance_mut(rec::unit_tile(unit)),
                        unit as i64,
                        a[1] as u32 as i32 as i64,
                        0,
                    )
                }
                O::FxHasDoppelganger => {
                    let player = rec::g_fields().mCurrentPlayer as i64;
                    (ee_units_dm_body(3, core::ptr::with_exposed_provenance_mut(p), a[0], player, 0) != 0) as i64
                }
                O::FwDoppelgangerAny => {
                    (ee_units_dm_body(4, core::ptr::with_exposed_provenance_mut(rec::unit_tile(p)), p as i64, 0, 0)
                        != 0) as i64
                }
                // `gWorld.IsTileBlocked(x, y)`: the tile below the water line
                O::FwTileBlocked => {
                    let tile = map::map_tile(map::world_map(), a[0] as i32 as i64, a[1] as i32 as i64);
                    (map::tile_height(tile) < 0.0) as i64
                }
                O::FxMemoryData => (*(p as *const ee_base::fs::spec::EeFsMemFileObj))
                    .state()
                    .and_then(|s| s.data())
                    .unwrap_or(std::ptr::null()) as i64,
                // `gWorld.GetEffectManager()->CreatePlacedEffect(point, effect, NULL)` (the manager is its Rust object)
                O::FxWorldPlacedEffect => {
                    let manager = rec::g_fields().mEffectManager as *const *mut c_void;
                    let point = core::ptr::with_exposed_provenance::<ee_base::math::types::Ge3DPoint>(a[0] as usize);
                    super::super::fx_world::ee_gamecpp_fw_placed(
                        (*manager).cast(),
                        point,
                        core::ptr::with_exposed_provenance_mut::<c_void>(a[1] as usize),
                        std::ptr::null_mut(),
                    ) as i64
                }
                // the volcano's image: gTextureManager's path's FindFile, the surface's PNG load
                O::FxFindTexture => ge::find_in_manager(
                    texture_manager(),
                    core::ptr::with_exposed_provenance::<std::ffi::c_char>(a[0] as usize),
                    core::ptr::with_exposed_provenance_mut::<usize>(a[1] as usize),
                ) as i64,
                O::FxSurfaceLoadPng => ee_render::openformats::surface_file::surf_load(
                    core::ptr::with_exposed_provenance_mut(p),
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                    4,
                ) as i64,
                O::RuTextFont16 | O::RuTextFont12 => {
                    ee_ge_text_set_font(obj(p), font(op == O::RuTextFont16));
                    0
                }
                O::RoGeLineStart | O::RoGeLineEnd => {
                    ee_ge_prim_set_xy(obj(p), (op == O::RoGeLineEnd) as u32, &Ge2DPoint { x: f[0], y: f[1] });
                    0
                }
                O::RoGeLineOpacity => {
                    ee_ge_prim_set_opacities(obj(p), 2, f[0], f[1], 0.0, 0.0);
                    0
                }
                O::RoGeLineDraw => ee_dx7r_draw_lines(
                    ge::dx7r(rasterizer()),
                    screen_index(),
                    core::ptr::with_exposed_provenance_mut(p),
                    1,
                ) as i64,
                // ---- the models and their first material
                O::OvModelName => cppobj::str_text(ee_ge_mod_ptr(model(p), EeGeModPtr::Name) as usize) as i64,
                O::FxModelComputeNormals => {
                    ee_render::ge::modobj::EeGeModel::compute_normals(model(p));
                    0
                }
                O::FxModelComputeBounds => {
                    ee_ge_mod_compute_bounding_volumes(model(p));
                    0
                }
                O::FxModelPrepare => {
                    ee_ge_mod_prepare_transforms(model(p));
                    0
                }
                O::FxModelSetPostTransform => {
                    ee_ge_mod_set_transform(
                        model(p),
                        EeGeModXf::Post,
                        0,
                        core::ptr::with_exposed_provenance::<GeTransformation>(a[0] as usize),
                    );
                    0
                }
                O::FxModelCenter => {
                    *(core::ptr::with_exposed_provenance_mut::<Ge3DPoint>(a[0] as usize)) =
                        *(ee_ge_mod_ptr(model(p), EeGeModPtr::Center) as *const Ge3DPoint);
                    0
                }
                O::FxMaterialPolygonStart => {
                    ee_ge_mat_set(material0(p), EeGeMatField::PolygonStart, 0, 0);
                    0
                }
                O::FxMaterialPolygonLength => {
                    ee_ge_mat_set(material0(p), EeGeMatField::PolygonLength, 0, a[0] as u32);
                    0
                }
                O::FxMaterialVertexStart => {
                    ee_ge_mat_set(material0(p), EeGeMatField::VertexStart, 0, 0);
                    0
                }
                O::FxMaterialVertexLength => {
                    ee_ge_mat_set(material0(p), EeGeMatField::VertexLength, 0, a[0] as u32);
                    0
                }
                O::FxModelSetTexture => {
                    ee_ge_mat_set_texture(material0(p), Gobj(a[0] as usize).texture(0) as *mut c_void, screen_index());
                    0
                }
                // ---- the world's and the ghosts' locks
                O::WorldReadLock => {
                    ee_ts_lock_read(rec::g_rts().mLock as *const EeTsLock);
                    0
                }
                O::WorldReadUnlock => {
                    ee_ts_lock_read_unlock(rec::g_rts().mLock as *const EeTsLock);
                    0
                }
                O::WorldWriteLock => {
                    ee_ts_lock_write(rec::g_rts().mLock as *const EeTsLock);
                    0
                }
                O::WorldWriteUnlock => {
                    ee_ts_lock_write_unlock(rec::g_rts().mLock as *const EeTsLock);
                    0
                }
                O::RoGhostLock => {
                    ee_ts_section_enter(rec::g_fields().mGhostUnitsLock as *const EeTsSection);
                    0
                }
                O::RoGhostUnlock => {
                    ee_ts_section_leave(rec::g_fields().mGhostUnitsLock as *const EeTsSection);
                    0
                }
                // ---- the UI manager (its Rust manager)
                O::UiCurrentFormPresent => (ui(EeUiManagerCall::CurrentForm, 0) != 0) as i64,
                O::UiRedrawAll => {
                    ui(EeUiManagerCall::RedrawAll, 0);
                    0
                }
                O::UiLockForCopy | O::UiUnlockForCopy => {
                    ui(EeUiManagerCall::LockForCopy, (op == O::UiUnlockForCopy) as isize);
                    0
                }
                O::SnEditorPresent => (!rec::ui_manager().mScenarioEditorForm.is_null()) as i64,
                // ---- the scene's light
                O::RoLightAttenuation0 => {
                    (*light()).attenuation0 = f[0];
                    0
                }
                O::RoLightAttenuation1 => {
                    (*light()).attenuation1 = f[0];
                    0
                }
                O::RoLightAttenuation2 => {
                    (*light()).attenuation2 = f[0];
                    0
                }
                O::RoLightStyle => {
                    (*light()).style = a[0] as u32;
                    0
                }
                O::RoLightColor => {
                    ee_ge_light_set_color(&mut *light(), [f[0], f[1], f[2]]);
                    0
                }
                O::RoLightIntensity => {
                    ee_ge_light_set_intensity(&mut *light(), f[0]);
                    0
                }
                O::RoLightDirection => {
                    ee_ge_light_set_direction(&mut *light(), [f[0], f[1], f[2]]);
                    0
                }
                O::RoRastAddLight => {
                    ee_dx7r_add_light(ge::dx7r(rasterizer()), light().cast(), screen_index(), LIGHT.1.get());
                    0
                }
                O::RoRastUpdateLight => {
                    ee_render::dx7::rastobj::EeDx7Rasterizer::update_light(
                        ge::dx7r(rasterizer()),
                        *LIGHT.1.get() as u32,
                        light().cast(),
                        screen_index(),
                    );
                    0
                }
                // ---- the orbitals and the complex units' physical models
                O::OvSetSpeed => {
                    (*(p as *mut crate::preload_media::EeOrbital)).mSpeed = f[0];
                    0
                }
                O::OvSetModel => {
                    (*(p as *mut crate::preload_media::EeOrbital)).mModel =
                        core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize);
                    0
                }
                O::RoUnitPhysicalFrame => physical_frame(complex(p)) as i64,
                O::RrPhysicalFrame | O::RoCxFrame => physical_frame(p) as i64,
                // ---- the unit picker's members
                O::PkCount => std::ptr::addr_of_mut!(picker(p).count) as i64,
                O::PkCapacity => picker(p).capacity as i64,
                O::PkEntry => picker(p).entries.add(a[0] as usize) as i64,
                O::PkEntryId => (*picker(p).entries.add(a[0] as usize)).unit_id as i64,
                O::PkEntrySetId => {
                    entry(p).unit_id = a[0] as u32;
                    0
                }
                O::PkLock => {
                    ee_ts_section_enter(picker(p).lock);
                    0
                }
                O::PkUnlock => {
                    ee_ts_section_leave(picker(p).lock);
                    0
                }
                O::PzViewport => std::ptr::addr_of_mut!(picker(p).viewport) as i64,
                O::PzOrthographic => picker(p).orthographic as i64,
                O::PzShowHidden => (picker(p).show_hidden != 0) as i64,
                O::PzEntries => picker(p).entries as i64,
                O::PzSetCapacity => {
                    picker(p).capacity = a[0] as u32;
                    0
                }
                // the entries (EEUnitPickerEntry: GEPhysicalModel's identity, no model, scale 1, frame 0; the unit id),
                // Rust-allocated for the capacity; each model reference released on the delete (~GEPhysicalModel)
                O::PzNewEntries => {
                    let empty = EeGfxPickEntry {
                        location: GeTransformation::IDENTITY,
                        model: std::ptr::null(),
                        scale: 1.0,
                        frame: 0,
                        unit_id: 0,
                    };
                    let entries = vec![empty; a[0] as usize].into_boxed_slice();
                    picker(p).entries = Box::into_raw(entries) as *mut EeGfxPickEntry;
                    0
                }
                O::PzDeleteEntries => {
                    let fields = picker(p);
                    let entries = std::ptr::slice_from_raw_parts_mut(fields.entries, fields.capacity as usize);
                    for e in (*entries).iter_mut() {
                        ee_ge_pm_set_model(std::ptr::addr_of_mut!(e.model).cast(), std::ptr::null_mut());
                    }
                    drop(Box::from_raw(entries));
                    fields.entries = std::ptr::null_mut();
                    0
                }
                O::PzSetOrthographic => {
                    picker(p).orthographic = a[0] != 0;
                    0
                }
                O::PzSetShowHidden => {
                    picker(p).show_hidden = a[0] as i32;
                    0
                }
                // ---- the render passes' storage
                O::RoSceneFade => std::ptr::addr_of_mut!(scene().fade) as i64,
                O::RoAmbientColor => std::ptr::addr_of_mut!(scene().ambient) as i64,
                O::RoFogColor => std::ptr::addr_of_mut!(scene().fog) as i64,
                O::RoSunDirection => std::ptr::addr_of_mut!(scene().sun) as i64,
                O::RoCollisionSphereMode => collision_sphere_mode() as i64,
                O::RuBarNew => {
                    scene().bars[a[0] as usize] = ee_ge_game_prim_new(std::ptr::null_mut(), EeGePrimKind::Rhombus);
                    0
                }
                O::RuBarPresent => (!scene().bars[a[0] as usize].is_null()) as i64,
                O::RuBarDelete => {
                    ee_ge_prim_destroy(std::mem::replace(&mut scene().bars[a[0] as usize], std::ptr::null_mut()));
                    0
                }
                O::RuBarSetRect => {
                    ee_ge_prim_place(
                        scene().bars[a[0] as usize],
                        core::ptr::with_exposed_provenance::<GeRectangle>(a[1] as usize),
                        0.0,
                    );
                    0
                }
                O::RuBarSetColors => {
                    let c = core::ptr::with_exposed_provenance::<GeColor>(a[1] as usize);
                    prim_set(
                        scene().bars[a[0] as usize],
                        EeGeBmpOp::VertexSetColor,
                        [0, 1, 2, 3].map(|k| c.add(k).cast()),
                    );
                    0
                }
                O::RrBarDraw => {
                    let bar = std::ptr::addr_of_mut!(scene().bars[a[0] as usize]);
                    ee_dx7r_draw_rhombus(ge::dx7r(rasterizer()), screen_index(), bar.cast()) as i64
                }
                O::RuLinesNew => {
                    scene().lines =
                        (0..a[0]).map(|_| ee_ge_game_prim_new(std::ptr::null_mut(), EeGePrimKind::Line)).collect();
                    0
                }
                O::RuLinesDelete => {
                    for l in std::mem::take(&mut scene().lines) {
                        ee_ge_prim_destroy(l);
                    }
                    0
                }
                O::RuLineInitColor | O::RuLineColor => {
                    const GREEN: GeColor = GeColor { red: 0.0, green: 1.0, blue: 0.0 };
                    let c: *const GeColor = if op == O::RuLineColor {
                        core::ptr::with_exposed_provenance::<GeColor>(a[1] as usize)
                    } else {
                        &GREEN
                    };
                    prim_set(
                        line(a[0]),
                        EeGeBmpOp::VertexSetColor,
                        [c.cast(), c.cast(), std::ptr::null(), std::ptr::null()],
                    );
                    0
                }
                O::RuLineInitTexture => {
                    ee_ge_prim_set_texture(
                        line(a[0]),
                        core::ptr::with_exposed_provenance_mut::<c_void>(a[1] as usize),
                        screen_index(),
                    );
                    0
                }
                O::RuLineInitCoordinates | O::RuLineCoordinates => {
                    let uv =
                        if op == O::RuLineCoordinates { [[f[0], 0.0], [f[1], 0.0]] } else { [[0.0, 0.0], [3.0, 0.0]] };
                    prim_set(
                        line(a[0]),
                        EeGeBmpOp::VertexSetUv,
                        [uv[0].as_ptr().cast(), uv[1].as_ptr().cast(), std::ptr::null(), std::ptr::null()],
                    );
                    0
                }
                O::RuLineStart | O::RuLineEnd => {
                    ee_ge_prim_set_xy(
                        line(a[0]),
                        (op == O::RuLineEnd) as u32,
                        core::ptr::with_exposed_provenance::<Ge2DPoint>(a[1] as usize),
                    );
                    0
                }
                O::RuLinesDraw => ee_dx7r_draw_lines(
                    ge::dx7r(rasterizer()),
                    screen_index(),
                    scene().lines.as_mut_ptr().cast(),
                    a[0] as u32,
                ) as i64,
                // ---- the models and textures the raster table makes and draws
                O::RoLoadTexture => ee_ge_texman_load(
                    plain(texture_manager()),
                    core::ptr::with_exposed_provenance::<std::ffi::c_char>(a[0] as usize),
                    core::ptr::with_exposed_provenance::<EeGeTextureDescription>(a[1] as usize),
                ) as i64,
                O::RrCreateModel => ee_ge_modman_create(
                    plain(model_manager()),
                    a[0] as u32 as u32,
                    a[1] as u32 as u32,
                    1,
                    0,
                    1,
                    a[2] as u32 as u32,
                    core::ptr::with_exposed_provenance::<std::ffi::c_char>(a[3] as usize),
                    a[4] as u32 as u32,
                ) as i64,
                O::FxCreateVolcanoModel => ee_ge_modman_create(
                    plain(model_manager()),
                    a[0] as u32,
                    a[1] as u32,
                    1,
                    0,
                    1,
                    0,
                    c"volcano model".as_ptr(),
                    1,
                ) as i64,
                O::RrCreateSubModel => ee_ge_modman_create_sub(
                    plain(model_manager()),
                    a[0] as u32 as u32,
                    a[1] as u32 as u32,
                    1,
                    0,
                    1,
                    0,
                    0,
                    0,
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[2] as usize),
                ) as i64,
                O::RrModelDraw => ee_dx7r_draw_model(
                    ge::dx7r(rasterizer()),
                    screen_index(),
                    core::ptr::with_exposed_provenance_mut(p),
                    f[0],
                    orthographic(),
                ) as i32 as i64,
                O::RrDrawSky => {
                    ee_dx7r_draw_model(
                        ge::dx7r(rasterizer()),
                        screen_index(),
                        core::ptr::with_exposed_provenance_mut(p),
                        1.0,
                        a[0] != 0,
                    );
                    0
                }
                O::RoGhostClass => rec::ghost(p).mUnitClass as i64,
                // ---- the complex units' members and bodies
                O::RoUnitTint => {
                    *(core::ptr::with_exposed_provenance_mut::<GeColor>(a[0] as usize)) =
                        *(std::ptr::addr_of!(rec::cx(complex(p)).mColor) as *const GeColor);
                    0
                }
                O::RoUnitAreaEffectCount => rec::cx(complex(p)).mAffectingAreaEffects.mCount as i64,
                O::RoComplexLocation => {
                    (p + core::mem::offset_of!(ee_sim::world::unit::Unit, physical_model)
                        + core::mem::offset_of!(ee_sim::world::unit::UnitPhysicalModel, location))
                        as i64
                }
                O::RoWorldUnit => map::world_unit(a[0] as u32 as i64) as i64,
                O::FxCxGetClass => rec::unit_class(p) as i64,
                O::FxCxGetAnimation => rec::cx(p).mAnimation as u32 as i64,
                O::FxCxIsCloaked => {
                    let c = rec::cx(p);
                    (c.mIsCloakable && c.mIsCloaked) as i64
                }
                O::FxStoreMesh => {
                    let v = std::slice::from_raw_parts(
                        core::ptr::with_exposed_provenance::<EeGfxMeshVertex>(a[0] as usize),
                        a[1] as usize,
                    );
                    let t = std::slice::from_raw_parts(
                        core::ptr::with_exposed_provenance::<EeGfxMeshTriangle>(a[2] as usize),
                        a[3] as usize,
                    );
                    store_mesh(p, v, t);
                    0
                }
                O::FxPolygonSetIndices => {
                    ee_ge_pa_set_indices(&mut *array(p), a[0] as u32, a[1] as u32, a[2] as u32, a[3] as u32);
                    0
                }
                // ---- the picker's entries (GEPhysicalModel's members; the model referenced, ee_ge_pm_set_model)
                O::PkEntryReleaseModel => {
                    let e = picker(p).entries.add(a[0] as usize);
                    ee_ge_pm_set_model(std::ptr::addr_of_mut!((*e).model).cast(), std::ptr::null_mut());
                    0
                }
                O::PkEntrySetModel => {
                    ee_ge_pm_set_model(
                        std::ptr::addr_of_mut!(entry(p).model).cast(),
                        core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                    );
                    0
                }
                O::PkEntryAssignPhysical => {
                    let pm = &(*(core::ptr::with_exposed_provenance::<ee_sim::world::unit::Unit>(a[0] as usize)))
                        .physical_model;
                    let placed = ee_render::ge::modobj::PlacedModel {
                        location: pm.location,
                        model: pm.model as *mut _,
                        scale: pm.scale,
                        frame: pm.frame,
                    };
                    ee_ge_pm_assign(p as *mut _, core::ptr::from_ref(&placed).cast());
                    0
                }
                O::PkEntrySetLocation => {
                    entry(p).location = *(core::ptr::with_exposed_provenance::<GeTransformation>(a[0] as usize));
                    0
                }
                O::PkEntrySetFrame0 => {
                    entry(p).frame = 0;
                    0
                }
                O::PkEntrySetScale => {
                    entry(p).scale = f[0];
                    0
                }
                // ---- the files (FSFile's members: its record, ee_base fs cppfile.rs)
                O::FileSpecCreate => CppFile(p as *mut _).create() as i64,
                O::FxMemoryLength => {
                    CppFile(p as *mut _).length(&mut *core::ptr::with_exposed_provenance_mut::<u32>(a[0] as usize));
                    0
                }
                O::FwMemoryRewind => {
                    CppFile(p as *mut _).set_position(0, 0, false); // kFileOriginBegin
                    0
                }
                O::FwReadU32 | O::FwReadI32 => {
                    let buf =
                        std::slice::from_raw_parts_mut(core::ptr::with_exposed_provenance_mut::<u8>(a[0] as usize), 4);
                    CppFile(p as *mut _).as_file_mut().read_bytes(buf).0 as i64
                }
                O::FwWriteU32 | O::FwWriteI32 => {
                    let buf = std::slice::from_raw_parts(core::ptr::with_exposed_provenance::<u8>(a[0] as usize), 4);
                    CppFile(p as *mut _).as_file_mut().write_bytes(buf).0 as i64
                }
                // ---- the graphic effects' table and the models' tag points (gfx geffect_table.rs, tags.rs)
                O::FwGeffGet => ee_gfx_geffect_get(a[0] as u32 as u32) as i64,
                O::FwGeffCount => ee_gfx_geffect_count() as u32 as i64,
                O::FxLandRipple => ee_gfx_geffect_get(13) as i64, // kGraphicEffectLandRipple
                O::FxTagPoints => {
                    Gobj(p).tag_points(a[0] as usize, a[1] as i32).map_or(0, |t| t as *const EeGfxTagList as i64)
                }
                O::FxModelTagList => Gobj(p).weapon_tags(a[0] as usize).map_or(0, |t| t as *const EeGfxTagList as i64),
                O::FxTagCount => (*(p as *const EeGfxTagList)).len() as u32 as i64,
                // ---- the game's viewport (its storage is Rust's) and the world's terrain mesh (its Rust object)
                O::RtViewportViewRectangle => {
                    *(core::ptr::with_exposed_provenance_mut::<GeRectangle>(a[0] as usize)) =
                        (*rast::game_viewport()).view_rectangle;
                    0
                }
                O::RtViewportOrthoRectangle => {
                    *(core::ptr::with_exposed_provenance_mut::<GeRectangle>(a[0] as usize)) =
                        (*rast::game_viewport()).orthographic_rectangle;
                    0
                }
                O::RtSetViewportOrthoRectangle => {
                    ee_ge_viewport_set_orthographic_rectangle(
                        &mut *rast::game_viewport(),
                        &*core::ptr::with_exposed_provenance::<GeRectangle>(a[0] as usize),
                    );
                    0
                }
                O::FwViewport => rast::game_viewport() as i64,
                O::RtMeshFrontPlane | O::RtMeshLeftPlane => {
                    let which = if op == O::RtMeshFrontPlane { 0 } else { 2 };
                    *(core::ptr::with_exposed_provenance_mut::<Ge3DPlane>(a[0] as usize)) =
                        *ee_ge_tm_plane(rast::world_mesh(), which);
                    0
                }
                O::RoMeshWaterTile => {
                    ((*ee_ge_tm_tile(rast::world_mesh(), a[0] as u32, a[1] as u32)).water_info & 127 != 0) as i64
                    // kWaterInfoWaterMask
                }
                O::FwGlowRows => ee_ge_tm_get(rast::world_mesh(), EeGeTmVal::VisibleTileRows) as u32 as i64,
                O::FxVisibleBottomLeft | O::FxVisibleDimensions => {
                    let (x, y) = if op == O::FxVisibleBottomLeft {
                        (EeGeTmVal::BottomLeftX, EeGeTmVal::BottomLeftY)
                    } else {
                        (EeGeTmVal::VisibleTileWidth, EeGeTmVal::VisibleTileHeight)
                    };
                    ee_ge_tm_get_pair(
                        rast::world_mesh(),
                        x,
                        y,
                        core::ptr::with_exposed_provenance_mut::<u32>(a[0] as usize),
                        core::ptr::with_exposed_provenance_mut::<u32>(a[1] as usize),
                    );
                    0
                }
                O::FxVertexNormal => {
                    let point = ee_ge_tm_point(rast::world_mesh(), a[0] as u32, a[1] as u32);
                    *(core::ptr::with_exposed_provenance_mut::<GeVector>(a[2] as usize)) = *(*point).normal;
                    0
                }
                // ---- the passes' texts and lines, Rust-made (a GEText or GELine is its Rust object alone; only these
                // ops make and free them)
                O::RoTextNew | O::RuTextNew => {
                    let font = if op == O::RoTextNew { text_font(true) } else { text_font(false) };
                    Box::into_raw(Box::new(ee_ge_game_text_new(std::ptr::null_mut(), font))) as i64
                }
                O::RoTextDelete => {
                    let text = Box::from_raw(p as *mut *mut EeGeText);
                    ee_ge_text_destroy(*text);
                    0
                }
                O::RoGeLineNew => {
                    Box::into_raw(Box::new(ee_ge_game_prim_new(std::ptr::null_mut(), EeGePrimKind::Line))) as i64
                }
                O::RoGeLineDelete => {
                    let line = Box::from_raw(p as *mut *mut EeGePrim);
                    ee_ge_prim_destroy(*line);
                    0
                }
                O::NewMouse => {
                    ge::mouse_new();
                    0
                }
                O::DeleteMouse => {
                    ge::mouse_delete();
                    0
                }
                // ---- the picker's view, lock, frustum planes and entries' units
                O::PkEntryUnit => map::world_unit((*picker(p).entries.add(a[0] as usize)).unit_id as i64) as i64,
                O::PkTakeView => {
                    let k = picker(p);
                    k.viewport = *rast::frame_viewport();
                    k.orthographic = orthographic();
                    k.show_hidden = pref::<i32>(&gobj::gHiddenUnitsMode);
                    0
                }
                O::PkMainCameraInverse => std::ptr::addr_of!((*rast::frame_viewport()).camera_inverse) as i64,
                O::PzCreateLock => {
                    picker(p).lock = ee_ts_section_new();
                    0
                }
                O::PzDestroyLock => {
                    ee_ts_section_free(picker(p).lock as *mut EeTsSection);
                    0
                }
                O::PzPlanesNew => Box::into_raw(Box::new([Ge3DPlane::default(); 6])) as i64,
                O::PzPlanesDelete => {
                    drop(Box::from_raw(p as *mut [Ge3DPlane; 6]));
                    0
                }
                O::PzPlanesData => p as i64,
                O::PzFrustumPlanes => {
                    ee_ge_viewport_frustum_planes(
                        &picker(p).viewport,
                        &*core::ptr::with_exposed_provenance::<GeRectangle>(a[0] as usize),
                        orthographic(),
                        &mut *core::ptr::with_exposed_provenance_mut::<[Ge3DPlane; 6]>(a[1] as usize),
                    );
                    0
                }
                O::RoStatsName => {
                    (ee_sim::ids::StatsHandle::opt_raw(rec::un(p).mStats)
                        + ee_sim::world::UnitClassUpgrade::NAME_REC_OFFSET) as i64
                }
                O::FxWeaponPoint => {
                    let site = a[0] as i32;
                    let ee_model = a[1] as P;
                    let list = a[2] as P;
                    let has_list = a[3] != 0;
                    let out_start = core::ptr::with_exposed_provenance_mut::<Ge3DPoint>(a[4] as usize);
                    let loc = &(*(p as *const ee_sim::world::unit::Unit)).physical_model.location;
                    let mut input =
                        EeCombatWeaponIn { list_present: 1, scale: physical_scale(p), ..Default::default() };
                    for r in 0..4 {
                        for c in 0..4 {
                            input.location[r * 4 + c] = loc.m[r][c];
                        }
                    }
                    let mut chain: Vec<[f32; 16]> = Vec::new();
                    let gobj = ee_model as *const crate::preload_media::EeGameGraphicObject;
                    if !has_list {
                        input.kind = EE_COMBAT_WEAPON_KIND_DEFAULT;
                        let def = (*gobj).mDefaultPoint;
                        input.top = [def.x, def.y, def.z];
                    } else {
                        let tag_idx = rec::cx(p).mWeaponTagPoint as usize;
                        let point = (*(list as *const EeGfxTagList)).point(tag_idx);
                        if (*gobj).mTurretParts.first != (*gobj).mTurretParts.last {
                            input.kind = EE_COMBAT_WEAPON_KIND_TURRET;
                            let mut part: u32 = 0;
                            if crate::preload_media::ee_preload_find_turret_part(
                                ee_model as *mut c_void,
                                point.mModel,
                                &mut part,
                            ) == 0
                            {
                                input.turret = 1;
                                input.yaw = rec::cx(p).mTurretAngles[part as usize];
                            }
                        } else {
                            input.kind = EE_COMBAT_WEAPON_KIND_POINT;
                        }
                        let frame = physical_frame(p) as usize;
                        let pt_model = point.mModel as P;
                        let frames =
                            ee_ge_mod_ptr(model(pt_model), EeGeModPtr::FrameTagPoints) as *const *const Ge3DPoint;
                        let local = *(*frames.add(frame)).add(point.mIndex as usize);
                        input.point = [local.x, local.y, local.z];
                        let mut link = pt_model;
                        while link != 0 {
                            let step = *(ee_ge_mod_ptr(model(link), EeGeModPtr::InternalTransforms)
                                as *const GeTransformation)
                                .add(frame);
                            let mut mat = [0.0f32; 16];
                            for r in 0..4 {
                                for c in 0..4 {
                                    mat[r * 4 + c] = step.m[r][c];
                                }
                            }
                            chain.push(mat);
                            link = ee_ge_mod_get(model(link), EeGeModVal::Parent) as P;
                        }
                        input.chain = chain.len() as i32;
                    }
                    let mut start = [0.0f32; 3];
                    effect_weapon_point(site, &input, &chain, &mut start);
                    *out_start = Ge3DPoint { x: start[0], y: start[1], z: start[2] };
                    0
                }
                O::FxUnMaxHitPoints => {
                    rec::stats(ee_sim::ids::StatsHandle::opt_raw(rec::un(p).mStats)).mMaxHitPoints as i64
                }
                // the selection boxes (the main game's and the editor's) and the editor's brush
                O::RoEditorSelectUnits => crate::screens::ui_objects::editor_select_units() as i64,
                O::RoSelectionIsDrawn => (*crate::screens::ui_objects::select_units_fields(p)).mD1 as i64,
                O::RoSelectionRectangle => {
                    std::ptr::addr_of!((*crate::screens::ui_objects::select_units_fields(p)).mRA0) as i64
                }
                O::SnBrushRectangle => {
                    let g = &*crate::screens::ui_objects::editor_brush_group();
                    *(core::ptr::with_exposed_provenance_mut::<GeRectangle>(a[0] as usize)) =
                        GeRectangle { bottom: g.bottom, left: g.left, right: g.right, top: g.top };
                    0
                }
                O::SnBrushHighlightShown => (*crate::screens::ui_objects::editor_brush_group()).highlight_shown as i64,
                // the terrain's colour under a volcano and a farm
                O::FxTerrainColor => {
                    let tile = ee_ge_tm_tile(rast::world_mesh(), a[0] as u32, a[1] as u32);
                    *(core::ptr::with_exposed_provenance_mut::<GeColor>(a[2] as usize)) =
                        super::super::db_media::terrain_color((*tile).texture_set_id as u32 as i32);
                    0
                }
                // the sounds
                O::FxComputeSound => {
                    let out =
                        ee_sim::units::uu_ffi::ee_units_uu_compute_sound(f[0], *(a[0] as usize as *const [f32; 3]));
                    *core::ptr::with_exposed_provenance_mut::<f32>(a[1] as usize) = out[0];
                    *core::ptr::with_exposed_provenance_mut::<f32>(a[2] as usize) = out[1];
                    *core::ptr::with_exposed_provenance_mut::<f32>(a[3] as usize) = out[2];
                    0
                }
                O::FxPlayAnimationSound => super::super::utilities::ee_gamecpp_play_animation_sound(
                    core::ptr::with_exposed_provenance::<c_void>(a[0] as usize),
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[1] as usize),
                    0,
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[2] as usize),
                    a[3] as u32,
                    a[4] != 0,
                ) as i64,
                // the units' goal queues and goals
                O::FxQueueGoalCount => (*goal_queue(p, a[0])).len() as i64,
                O::FxQueueGoalAt => (*goal_queue(p, a[0])).goal(a[1] as usize).unwrap_or(0) as i64,
                O::FxQueueGoalGetAt => (*goal_queue(p, a[0])).goal(a[1] as u32 as usize).unwrap_or(0) as i64,
                O::FxLocationGoalCast => goal_cast(p, 1),  // kGoalLocation
                O::FxAttackUnitCast => goal_cast(p, 2),    // kGoalAttackUnit
                O::FxLoadGarrisonCast => goal_cast(p, 12), // kGoalLoadGarrison
                O::FxGoalForcedMove => ee_units_location_goal_of(p as u64).forced_move as i64,
                O::FxGoalAutoWaypoint => ee_units_location_goal_of(goal_cast(p, 1) as u64).auto_waypoint as i64,
                O::FxGoalLocation => {
                    ee_units_goal_point(
                        EE_UNITS_GOAL_LOCATION,
                        p as *const _,
                        0,
                        &mut *(a[0] as usize as *mut [f32; 3]),
                        true,
                    );
                    0
                }
                O::FxGoalLoadContainer => {
                    ee_units_goal_call(EE_UNITS_GOAL_LOAD_FIELDS, p as *const _, 0, 0, std::ptr::null_mut())
                }
                O::FxGoalAttackTarget => ee_sim::combat::goal_attack::ee_combat_attack_of(p as u64).target as i64,
                // the graphic effects' media
                O::FwGeffLoad => {
                    crate::preload_media::ee_preload_effect_load(core::ptr::with_exposed_provenance_mut(p), a[0] != 0);
                    0
                }
                O::FwGeffUnload => {
                    crate::preload_media::ee_preload_effect_unload(core::ptr::with_exposed_provenance_mut(p));
                    0
                }
                // the C++ file objects: `new FSMemoryFile`, `FSDeleteFile` (the files' C++ calls table)
                O::FwMemoryNew => ee_base::fs::path_obj::new_memory_file(Box::into_raw(Box::new(
                    ee_base::fs::EeFsMemFile::new(1000, true, 1),
                ))) as i64,
                O::FwMemoryDelete | O::FxFileSpecDelete => {
                    if p != 0 {
                        ee_base::fs::path_obj::delete_found_file(core::ptr::with_exposed_provenance_mut(p));
                    }
                    0
                }
                _ => return None,
            }
        })
    }

    /// `gViewport`.
    fn viewport<'a>() -> &'a GeViewport {
        // SAFETY: the game's viewport (Rust's storage)
        unsafe { &*rast::game_viewport() }
    }

    pub(super) fn float(op: O, p: P, a: &[i64; 8]) -> Option<f64> {
        Some(match op {
            O::RoZoomLock => pref::<f32>(&gobj::gZoomLock) as f64,
            O::RoSpaceTurretHeight => globals::get!(gSpaceTurretHeight) as f64,
            O::RoSpaceStationHeight => globals::get!(gSpaceStationHeight) as f64,
            O::RoClassShadowScale => rec::uc(p).mShadowScale as f64,
            O::RoClassF170 => rec::uc(p).mL170 as f64,
            O::FxGeffParam2 => GraphicEffect(p).fields().mParam2 as f64,
            O::RoUnitPhysicalScale => physical_scale(complex(p)) as f64,
            O::RrPhysicalScale => physical_scale(p) as f64,
            O::FwTickSeconds => rec::g_physics_saved().mTickSeconds as f64,
            O::FwTickTime => rec::g_physics_saved().mTickTime as f64,
            O::FwGameClock => rec::g_physics_saved().mGameClock as f64,
            O::RtViewportYClipping => viewport().y_clipping_plane as f64,
            O::MpViewHalfWidth => viewport().half_width as f64,
            O::MpViewXCenter => viewport().x_center as f64,
            O::MpViewYCenter => viewport().y_center as f64,
            O::MpViewFrontClip => viewport().front_clipping_distance as f64,
            O::MpViewRearClip => viewport().rear_clipping_distance as f64,
            O::FwMeshGetZ => {
                // SAFETY: the live map's mesh point
                unsafe { (*ee_ge_tm_point(rast::mesh_of(p), a[0] as i32 as u32, a[1] as i32 as u32)).z as f64 }
            }
            O::PkPixelSize => {
                // SAFETY: the picker's entry and viewport; the game's rasterizer
                unsafe {
                    let k = picker(p);
                    ee_ge_rast_placed_pixel_size(
                        plain(rasterizer()),
                        k.entries.add(a[0] as usize) as *const c_void,
                        &k.viewport,
                        k.orthographic,
                    ) as f64
                }
            }
            O::RuTextHeight => {
                // SAFETY: a live text's extent (GERectangle::GetHeight: bottom - top)
                let e = unsafe { &*ee_ge_text_extent_of(obj(p)) };
                (e.bottom - e.top) as f64
            }
            O::RulesSpeedFactor => {
                let n = ee_data::ffi::game_rules().game_options.speeds[a[0] as usize].factor;
                let v = if n.world_row < 0 {
                    n.float
                } else {
                    let e = ee_data::tables::ee_data_world_entry(n.world_row as u32);
                    if n.world_value == 0 {
                        e.mFloatValue
                    } else {
                        e.mFloatValue2
                    }
                };
                v as f64
            }
            O::DkModelHeight => {
                // SAFETY: `p` is a live `EEComplexUnit*`, `mModel` precedes `mScale` in `GEPhysicalModel`
                unsafe {
                    let model = (*(p as *const ee_sim::world::unit::Unit)).physical_model.model as usize;
                    let m = ee_render::ge::cppobj::counted::<ee_render::ge::modobj::EeGeModel>(model);
                    let boxes =
                        ee_render::ge::modobj::ee_ge_mod_ptr(m, ee_render::ge::modobj::EeGeModPtr::BoundingBoxes)
                            as *const ee_base::math::types::GeBoundingBox;
                    (*boxes).height as f64
                }
            }
            _ => return None,
        })
    }
}
