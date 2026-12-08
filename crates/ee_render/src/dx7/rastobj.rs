//! `DX7Rasterizer` whole (`Common/DX7Rasterizer*.cpp`; `DX7TnLRasterizer` is its T&L flavour): the per-screen DX7
//! records, the debug colour, the light slots and the water clock, and every method of the class, over the GERasterizer
//! base's Rust object (`ee_ge::rastobj`: its screen records, colours, lock and statics are read and written here
//! directly). The C++ class keeps its vtable (the game calls it through `GERasterizer`) and one member, the object; every
//! call on another C++ object (screens, surfaces, textures, windows, lights, the lock) is one host operation
//! ([`EeDx7RastOp`]).
//!
//! No reference to the object lives across a host call: each method works on the raw pointer and re-reads what a call
//! may have changed (a host call can re-enter the rasterizer: a texture's `Promote`, a screen's `CreateSurface`).
#![allow(clippy::missing_safety_doc, clippy::unnecessary_cast)]

use core::ffi::{c_char, c_void};
use std::sync::Mutex;

use crate::ge::rastobj::{
    ee_ge_rast_add_screen, ee_ge_rast_color, ee_ge_rast_get, ee_ge_rast_screen, ee_ge_rast_screen_set, ee_ge_rast_set,
    ee_ge_rast_set_active, ee_ge_rast_set_ambient_color, ee_ge_rast_set_ambient_intensity, ee_ge_rast_set_blending,
    ee_ge_rast_set_fog_color, ee_ge_rast_set_fog_range, ee_ge_rast_set_viewport, EeGeRastColor, EeGeRastScreen,
    EeGeRastState, EeGeRastVal, EeGeRasterizer,
};
use crate::ge::viewport::GeViewport;

use crate::dx7::api::*;
use crate::dx7::gx::{direct_draw_enumerate, RawDevice, RawGx, RawHost};
use crate::dx7::raster::{
    self, view_and_projection, EnumerationHost, Flavor, FrameStats, LightParams, RasterHost, LIGHT_SLOTS,
};
use crate::dx7::screen::VideoMode;
use crate::dx7::state::{self, ScreenState, StageView};

/// The calls the rasterizer makes on other C++ objects. `obj` is the object called; `a`, `b` as each says.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeDx7RastOp {
    /// `new DX7Screen(NULL, (GXDirectDraw*)obj, (const char*)a, b & 1, b & 2)`, as its `GEScreen*`.
    ScreenNew = 1,
    /// `delete (DX7Screen*)obj`.
    ScreenDelete,
    /// `((DX7Screen*)obj)->mDirectDraw`.
    ScreenDirectDraw,
    /// `obj->GetIsFullScreen()`.
    ScreenIsFullScreen,
    /// `*(GEVideoMode*)a = obj->GetCurrentMode()`.
    ScreenCurrentMode,
    /// `obj->GetModeCount()`.
    ScreenModeCount,
    /// `*(GEVideoMode*)b = obj->GetMode(a)`.
    ScreenMode,
    /// `obj->CreateSurface(*(GESurfaceDescription*)a, (GESurface**)b)`.
    ScreenCreateSurface,
    /// `obj->SetTextureManager((GETextureManager*)a)`.
    ScreenSetTextureManager,
    /// `((GETextureManager*)obj)->SetScreen((GEScreen*)a)`.
    ManagerSetScreen,
    /// `obj->GetAttachedSurface(0)`.
    SurfaceAttached,
    /// `obj->AttachSurface((GESurface*)a)`.
    SurfaceAttach,
    /// `obj->Reference()` (a surface).
    SurfaceReference,
    /// `obj->Dereference()` (a surface).
    SurfaceDereference,
    /// `(GXSurface*)*static_cast<DX7Surface*>(obj)`.
    SurfaceGx,
    /// `(GXSurface*)*dynamic_cast<DX7Surface*>(obj)`.
    SurfaceGxChecked,
    /// `obj->GetWidth()` (a surface).
    SurfaceWidth,
    /// `obj->GetHeight()` (a surface).
    SurfaceHeight,
    /// `obj->Flip(a != 0)`.
    SurfaceFlip,
    /// `obj->HasChanged()` (a texture).
    TextureHasChanged,
    /// `obj->Reference()` (a texture).
    TextureReference,
    /// `obj->Dereference()` (a texture).
    TextureDereference,
    /// `obj->Promote()`.
    TexturePromote,
    /// `obj->GetStage()` (the texture's `GETStage`, an `EeGeTStage`).
    TextureStage,
    /// `(GXSurface*)*static_cast<DX7Surface*>(obj->GetStageTexture(0)->GetFrameSurface())`.
    TextureStageSurface,
    /// `obj->ValidateChanges()`.
    TextureValidate,
    /// `*(GE2DPoint*)a = obj->GetClientOrigin()` (a window).
    WindowOrigin,
    /// `obj->Enter()` (the drawing lock).
    LockEnter,
    /// `obj->Leave()`.
    LockLeave,
    /// `TMGetTime()`.
    Time,
    /// `ESVERIFY_AT(a != 0, b)`.
    Verify,
}

/// The host: `owner` is the C++ `DX7Rasterizer` of the object calling.
pub type EeDx7RastHostFn =
    unsafe fn(owner: *mut c_void, op: EeDx7RastOp, obj: *mut c_void, a: isize, b: isize) -> isize;

/// The rasterizer.
pub struct EeDx7Rasterizer {
    host: EeDx7RastHostFn,
    /// The C++ rasterizer (`this`).
    owner: usize,
    /// The `GERasterizer` base's object.
    base: *mut EeGeRasterizer,
    flavor: Flavor,
    /// `mDX7ScreenStates`: each record boxed (the draws hold its address for one call).
    #[allow(clippy::vec_box)]
    screens: Vec<Box<ScreenState>>,
    /// `mDebugColor`.
    debug_color: u32,
    /// The activation in progress (`ActivateScreen`/`ActivateRenderingSurface`): screen, manager, window.
    activation: (u32, usize, usize),
}

/// `gLightsInUse`: the D3D light slots in use, shared by every screen and rasterizer.
static LIGHTS_IN_USE: Mutex<[u32; LIGHT_SLOTS]> = Mutex::new([0; LIGHT_SLOTS]);
/// `sWaterTime`: the water animation clock `TransformToCamera` advances.
static WATER_TIME: Mutex<f32> = Mutex::new(0.0);

/// `kAlphaTestingRefValue`'s "force" seed: 2^32 (`4294967296.0f`).
const FORCE_REF_VALUE: f32 = 4_294_967_296.0;
/// `-16` of the `unsigned long` caches: the next set is sent.
const FORCE: u32 = (-16_i64) as u32;

/// # Safety
/// `p` is live; the reference is not held across a host call.
unsafe fn rs<'a>(p: *mut EeDx7Rasterizer) -> &'a mut EeDx7Rasterizer {
    &mut *p
}

/// `GERScreenState` of the base: the record of screen `screen` (NULL past the records).
///
/// # Safety
/// `p` is live.
unsafe fn ge<'a>(p: *mut EeDx7Rasterizer, screen: u32) -> &'a mut EeGeRastScreen {
    &mut *ee_ge_rast_screen(rs(p).base, screen)
}

/// The DX7 record of screen `screen`.
///
/// # Safety
/// `p` is live; `screen` is one of its screens.
unsafe fn dx<'a>(p: *mut EeDx7Rasterizer, screen: u32) -> &'a mut ScreenState {
    &mut rs(p).screens[screen as usize]
}

/// The rasterizer's calls on its screens, surfaces and texture managers, each one call of their Rust objects (a
/// `GEScreen` is `cppobj::CppScreen`, a `GESurface` a reference-counted object over its Rust surface, a
/// `GETextureManager` its Rust manager alone: `cppobj.rs`), made here rather than through the C++ host (a test's
/// fake host answers them instead). The surfaces' logical sizes stay the host's (the C++ surface holds them).
///
/// # Safety
/// The operation's objects and arguments are as [`EeDx7RastOp`] describes.
#[cfg(not(test))]
unsafe fn object_op(op: EeDx7RastOp, obj: H, a: isize, b: isize) -> Option<isize> {
    use crate::dx7::scrobj::{
        ee_dx7sc_create_surface, ee_dx7sc_current_mode, ee_dx7sc_direct_draw, ee_dx7sc_flag, ee_dx7sc_mode,
        ee_dx7sc_mode_count, EeDx7Screen,
    };
    use crate::dx7::surfobj::{ee_dx7sf_attach, ee_dx7sf_attached, ee_dx7sf_flip, ee_dx7sf_gx, EeDx7Surface};
    use crate::ge::cppobj::{self, CppScreen};
    let cpp_screen = || &mut *obj.cast::<CppScreen>();
    let screen = || cpp_screen().dx7.cast::<EeDx7Screen>();
    let surface = || cppobj::counted::<EeDx7Surface>(obj as usize);
    Some(match op {
        EeDx7RastOp::SurfaceWidth => cppobj::surface_logical_size(obj as usize, false) as isize,
        EeDx7RastOp::SurfaceHeight => cppobj::surface_logical_size(obj as usize, true) as isize,
        EeDx7RastOp::ScreenDirectDraw => ee_dx7sc_direct_draw(screen()) as isize,
        EeDx7RastOp::ScreenIsFullScreen => ee_dx7sc_flag(screen(), 1) as isize,
        EeDx7RastOp::ScreenCurrentMode => {
            *(a as *mut VideoMode) = *ee_dx7sc_current_mode(screen());
            0
        }
        EeDx7RastOp::ScreenModeCount => ee_dx7sc_mode_count(screen()) as isize,
        EeDx7RastOp::ScreenMode => {
            *(b as *mut VideoMode) = *ee_dx7sc_mode(screen(), a as u32);
            0
        }
        EeDx7RastOp::ScreenCreateSurface => {
            ee_dx7sc_create_surface(screen(), a as *mut _, b as *mut *mut c_void) as isize
        }
        EeDx7RastOp::ScreenSetTextureManager => {
            cpp_screen().texture_manager = a as *mut c_void;
            0
        }
        EeDx7RastOp::ManagerSetScreen => {
            crate::ge::texobj::ee_ge_texman_set_screen(cppobj::plain(obj as usize), a as *mut c_void);
            0
        }
        EeDx7RastOp::SurfaceAttached => ee_dx7sf_attached(surface(), 0) as isize,
        EeDx7RastOp::SurfaceAttach => ee_dx7sf_attach(surface(), a as *mut c_void) as isize,
        EeDx7RastOp::SurfaceGx | EeDx7RastOp::SurfaceGxChecked => ee_dx7sf_gx(surface()) as isize,
        EeDx7RastOp::SurfaceFlip => ee_dx7sf_flip(surface(), a != 0) as isize,
        // (GXSurface*)*obj->GetStageTexture(0)->GetFrameSurface()
        EeDx7RastOp::TextureStageSurface => {
            use crate::ge::texobj_tex::{ee_ge_tex_get, ee_ge_tex_stage, EeGeTexVal, EeGeTexture};
            let stage = &*ee_ge_tex_stage(cppobj::counted::<EeGeTexture>(obj as usize));
            let frame = ee_ge_tex_get(cppobj::counted::<EeGeTexture>(stage.texture as usize), EeGeTexVal::FrameSurface);
            ee_dx7sf_gx(cppobj::counted::<EeDx7Surface>(frame as usize)) as isize
        }
        EeDx7RastOp::WindowOrigin => {
            use crate::ge::smallobj::{ee_ge_win_origin, EeGeWin};
            *(a as *mut ee_base::math::types::Ge2DPoint) = *ee_ge_win_origin(cppobj::plain::<EeGeWin>(obj as usize));
            0
        }
        _ => return None,
    })
}

#[cfg(test)]
unsafe fn object_op(_op: EeDx7RastOp, _obj: H, _a: isize, _b: isize) -> Option<isize> {
    None
}

impl EeDx7Rasterizer {
    /// A host call made by rasterizer `p`.
    ///
    /// # Safety
    /// `p` is live; the operation's arguments are as [`EeDx7RastOp`] describes.
    pub(crate) unsafe fn op(p: *mut Self, op: EeDx7RastOp, obj: H, a: isize, b: isize) -> isize {
        // the drawing lock's calls and the clock end in ee_base, a texture's and a surface's reference count and a
        // texture's change flag, promotion and stage in their Rust objects (read in place: ge cppobj.rs): made here
        // (a test's fake host answers them instead)
        if let Some(r) = object_op(op, obj, a, b) {
            return r;
        }
        if !cfg!(test) {
            use crate::ge::cppobj;
            use crate::ge::texobj_tex::{ee_ge_tex_get, ee_ge_tex_stage, EeGeTexVal};
            use ee_base::ts::{ee_ts_section_enter, ee_ts_section_leave, EeTsSection};
            let texture = || cppobj::counted::<crate::ge::texobj_tex::EeGeTexture>(obj as usize);
            match op {
                EeDx7RastOp::TextureReference | EeDx7RastOp::SurfaceReference => {
                    cppobj::reference(obj as usize);
                    return 0;
                }
                EeDx7RastOp::TextureHasChanged => {
                    return (ee_ge_tex_get(texture(), EeGeTexVal::HasChanged) != 0) as isize
                }
                EeDx7RastOp::TexturePromote => {
                    crate::ge::texobj_tex::EeGeTexture::promote(texture());
                    return 0;
                }
                EeDx7RastOp::TextureStage => return ee_ge_tex_stage(texture()) as isize,
                EeDx7RastOp::TextureValidate => {
                    crate::ge::texobj_tex::EeGeTexture::set(texture(), EeGeTexVal::HasChanged, 0);
                    return 0;
                }
                EeDx7RastOp::LockEnter => {
                    ee_ts_section_enter(obj.cast::<EeTsSection>());
                    return 0;
                }
                EeDx7RastOp::LockLeave => {
                    ee_ts_section_leave(obj.cast::<EeTsSection>());
                    return 0;
                }
                EeDx7RastOp::ScreenNew => {
                    return cppobj::made::screen_make(
                        crate::dx7::surfobj::game_obj_host(),
                        obj,
                        a as *const std::ffi::c_char,
                        (b & 1) != 0,
                        (b & 2) != 0,
                    ) as isize;
                }
                EeDx7RastOp::ScreenDelete => {
                    cppobj::made::screen_free(obj);
                    return 0;
                }
                EeDx7RastOp::SurfaceDereference => {
                    cppobj::release(obj as usize);
                    return 0;
                }
                EeDx7RastOp::TextureDereference => {
                    crate::ge::texobj_tex::ee_ge_tex_dereference(texture());
                    return 0;
                }
                EeDx7RastOp::Verify => {
                    if a == 0 {
                        ee_base::error::verify("DX7Rasterizer", b as u32, "a != 0");
                    }
                    return 0;
                }
                EeDx7RastOp::Time => return ee_base::time::ee_time_get() as isize,
                _ => {}
            }
        }
        let (host, owner) = (rs(p).host, rs(p).owner);
        host(owner as *mut c_void, op, obj, a, b)
    }

    /// The base's object.
    pub(crate) fn base(&self) -> *mut EeGeRasterizer {
        self.base
    }

    /// The DX7 record of screen `screen`, for one draw call.
    pub(crate) fn record(&mut self, screen: u32) -> *mut ScreenState {
        self.screens[screen as usize].as_mut()
    }

    /// The base's record of screen `screen`.
    pub(crate) fn ge_record(&self, screen: u32) -> *mut EeGeRastScreen {
        // SAFETY: `self.base` is owned by the live rasterizer
        unsafe { ee_ge_rast_screen(self.base, screen) }
    }

    fn ge_screen(&self, screen: u32) -> &EeGeRastScreen {
        // SAFETY: `self.base` is live and `screen` is one of its screens
        unsafe { &*ee_ge_rast_screen(self.base, screen) }
    }

    fn ge_screen_mut(&mut self, screen: u32) -> &mut EeGeRastScreen {
        // SAFETY: `self.base` is live and `screen` is one of its screens
        unsafe { &mut *ee_ge_rast_screen(self.base, screen) }
    }

    fn set_ge_state(&self, screen: u32, state: EeGeRastState, value: isize) {
        // SAFETY: `self.base` is live
        unsafe { ee_ge_rast_screen_set(self.base, screen, state, value) };
    }

    pub(crate) fn device_of(&self, screen: u32) -> H {
        self.screens[screen as usize].mDevice
    }

    /// `DX7Rasterizer(inName)` (after the base's constructor): the dark blue debug colour; `tnl` makes it the
    /// `DX7TnLRasterizer`.
    pub fn create(host: EeDx7RastHostFn, owner: usize, base: *mut EeGeRasterizer, tnl: bool) -> *mut Self {
        Box::into_raw(Box::new(EeDx7Rasterizer {
            host,
            owner,
            base,
            flavor: if tnl { Flavor::Tnl } else { Flavor::Hal },
            screens: Vec::new(),
            debug_color: 0xff00_0040,
            activation: (0, 0, 0),
        }))
    }

    /// `~DX7Rasterizer()`: the records are freed (the original's vector freed only its array of pointers).
    ///
    /// # Safety
    /// `p` is live; it is freed.
    pub unsafe fn destroy(p: *mut Self) {
        drop(Box::from_raw(p));
    }

    // ---- activation -------------------------------------------------------------------------------------------------

    /// `ActivateRasterizer`: the DirectDraw devices enumerated into screens, then the active rasterizer.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn activate_rasterizer(p: *mut Self) -> i32 {
        let status = direct_draw_enumerate(device_enumerated, p.cast());
        raster::finish_activation(&mut RawHost, &mut Enumeration(p), status)
    }

    /// `AddValidScreen`: a fresh DX7 record, then the base's.
    fn add_valid_screen(&mut self, screen: H) {
        let state = ScreenState { mScreen: screen, mViewportChanged: true, ..Default::default() };
        self.screens.push(Box::new(state));
        // SAFETY: `self.base` is live
        unsafe { ee_ge_rast_add_screen(self.base, screen) };
    }

    /// `ActivateScreen`/`ActivateRenderingSurface`'s context.
    pub fn begin_activation(&mut self, screen: u32, manager: H, window: H) {
        self.activation = (screen, manager as usize, window as usize);
    }

    /// `ActivateScreen`.
    ///
    /// # Safety
    /// `p` is live; `begin_activation` named the screen.
    pub unsafe fn activate_screen(p: *mut Self, width: u32, height: u32, back: u32, z: bool, z_format: u32) -> i32 {
        raster::activate_screen(&mut Activation(p), width, height, back, z, z_format)
    }

    /// `ActivateRenderingSurface`.
    ///
    /// # Safety
    /// As `activate_screen`.
    pub unsafe fn activate_rendering_surface(p: *mut Self, width: u32, height: u32) -> i32 {
        raster::activate_rendering_surface(&mut Activation(p), width, height)
    }

    /// `ActivateTheScreen`: the device on the secondary surface (a `DX7Surface`).
    ///
    /// # Safety
    /// `p` is live; `screen` is one of its screens.
    pub unsafe fn activate_the_screen(p: *mut Self, screen: u32, secondary: H) -> i32 {
        let target = Self::op(p, EeDx7RastOp::SurfaceGxChecked, secondary, 0, 0) as H;
        let dd = Self::op(p, EeDx7RastOp::ScreenDirectDraw, dx(p, screen).mScreen, 0, 0) as H;
        let (width, height) = Self::surface_size(p, secondary);
        let mut local = *dx(p, screen);
        let flavor = rs(p).flavor;
        let result =
            raster::activate_the_screen(&mut RawGx, &mut RawHost, &mut local, dd, target, width, height, flavor);
        *dx(p, screen) = local;
        result
    }

    /// A surface's `GetWidth()`, `GetHeight()`.
    ///
    /// # Safety
    /// `p` is live; `surface` is a C++ surface.
    unsafe fn surface_size(p: *mut Self, surface: H) -> (u32, u32) {
        let width = Self::op(p, EeDx7RastOp::SurfaceWidth, surface, 0, 0) as u32;
        (width, Self::op(p, EeDx7RastOp::SurfaceHeight, surface, 0, 0) as u32)
    }

    /// The activation's commit: the texture manager and the screen joined, the base record's surfaces and window, the
    /// render target (referenced).
    ///
    /// # Safety
    /// `p` is live, in an activation.
    unsafe fn commit_activation(p: *mut Self, primary: H, secondary: H) {
        let (screen, manager, window) = rs(p).activation;
        let gscreen = ge(p, screen).screen;
        Self::op(p, EeDx7RastOp::ScreenSetTextureManager, gscreen, manager as isize, 0);
        Self::op(p, EeDx7RastOp::ManagerSetScreen, manager as H, gscreen as isize, 0);
        let g = ge(p, screen);
        g.primary_surface = primary;
        g.texture = NULL;
        g.render_target = NULL;
        g.secondary_surface = secondary;
        g.window = window as H;
        g.is_screen_activated = true;
        Self::set_render_target(p, secondary, screen);
        Self::op(p, EeDx7RastOp::SurfaceReference, secondary, 0, 0);
    }

    /// `ActivateScreen`'s defaults: every cached state forced, then sent, and the 3D transforms.
    fn apply_defaults(&mut self) {
        let s = self.activation.0;
        self.ge_screen_mut(s).alpha_testing = FORCE;
        self.set_alpha_testing(0, s);
        self.ge_screen_mut(s).alpha_testing_compare_state = FORCE;
        self.set_alpha_testing_compare_state(0, s);
        self.ge_screen_mut(s).alpha_testing_ref_value = FORCE_REF_VALUE;
        self.set_alpha_testing_ref_value(0.0, s);
        self.ge_screen_mut(s).anti_aliasing = FORCE;
        self.set_anti_aliasing(0, s);
        self.ge_screen_mut(s).blend_source = FORCE;
        self.ge_screen_mut(s).blend_destination = FORCE;
        self.set_blending(1, 0, s);
        self.ge_screen_mut(s).color_keying = FORCE;
        self.set_color_keying(0, s);
        // SAFETY: `self.base` is live
        unsafe { ee_ge_rast_set(self.base, EeGeRastVal::Culling, FORCE as isize) };
        self.set_culling(0);
        self.ge_screen_mut(s).dithering = FORCE;
        self.set_dithering(0, s);
        self.ge_screen_mut(s).draw_style = FORCE;
        self.set_draw_style(0, s);
        self.ge_screen_mut(s).fog_state = FORCE;
        self.set_fog(0, s);
        self.ge_screen_mut(s).lighting = FORCE;
        self.set_lighting(0, s);
        self.ge_screen_mut(s).projection_mode = FORCE;
        self.set_ge_state(s, EeGeRastState::ProjectionMode, 1);
        self.ge_screen_mut(s).shading = FORCE;
        self.set_shading(1, s);
        self.ge_screen_mut(s).shading_color_source = FORCE;
        self.set_shading_color_source(1, s);
        self.ge_screen_mut(s).specular = FORCE;
        self.set_specular(0, s);
        self.ge_screen_mut(s).z_buffer = FORCE;
        self.set_z_buffer(0, s);
        self.ge_screen_mut(s).z_compare = FORCE;
        self.set_z_compare(0, s);
        self.screens[s as usize].mIs3DMode = false;
        self.set_3d_mode(s);
    }

    /// `Deactivate`: each screen's texture, vertex buffer, lights, device and Direct3D released and its screen deleted,
    /// then the base's.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn deactivate(p: *mut Self) {
        let count = rs(p).screens.len();
        for i in 0..count {
            let screen = i as u32;
            Self::set_texture(p, NULL, screen);
            let state = dx(p, screen);
            if !state.mVertexBuffer.is_null() {
                RawGx.vb_release(state.mVertexBuffer);
                dx(p, screen).mVertexBuffer = NULL;
            }
            if !dx(p, screen).mDevice.is_null() {
                Self::remove_all_lights(p, screen);
                RawGx.device_release(dx(p, screen).mDevice);
                dx(p, screen).mDevice = NULL;
            }
            if !dx(p, screen).mDirect3D.is_null() {
                RawGx.dd_release(dx(p, screen).mDirect3D);
                dx(p, screen).mDirect3D = NULL;
            }
            let gscreen = dx(p, screen).mScreen;
            if !gscreen.is_null() {
                Self::op(p, EeDx7RastOp::ScreenDelete, gscreen, 0, 0);
            }
        }
        rs(p).screens.clear();
        crate::ge::rastobj::EeGeRasterizer::deactivate(rs(p).base);
    }

    // ---- scene, clears, memory ---------------------------------------------------------------------------------------

    /// `BeginScene`: the render target, then the scene (9 when the surface is lost).
    ///
    /// # Safety
    /// `p` is live; `screen` is one of its screens.
    pub unsafe fn begin_scene(p: *mut Self, target: H, screen: u32) -> i32 {
        Self::set_render_target(p, target, screen);
        raster::begin_scene(&mut RawGx, &mut RawHost, rs(p).device_of(screen))
    }

    /// `EndScene`.
    ///
    /// # Safety
    /// As `begin_scene`.
    pub unsafe fn end_scene(p: *mut Self, screen: u32) -> i32 {
        raster::end_scene(&mut RawGx, &mut RawHost, rs(p).device_of(screen))
    }

    /// `Clear`.
    pub fn clear(&self, rect: [f32; 4], rgb: [f32; 3], screen: u32) -> i32 {
        raster::clear(&mut RawGx, &mut RawHost, self.device_of(screen), rect, rgb)
    }

    /// `ClearZBuffer`.
    pub fn clear_z(&self, rect: [f32; 4], z: f32, screen: u32) -> i32 {
        raster::clear_z(&mut RawGx, &mut RawHost, self.device_of(screen), rect, z)
    }

    /// `GetVideoMemory`: (result, total, free).
    ///
    /// # Safety
    /// As `begin_scene`.
    pub unsafe fn video_memory(p: *mut Self, screen: u32) -> (i32, u32, u32) {
        let dd = Self::op(p, EeDx7RastOp::ScreenDirectDraw, dx(p, screen).mScreen, 0, 0) as H;
        raster::video_memory(&mut RawGx, dd)
    }

    /// `GetCanModulateTextureAlpha`, `GetDirtyRectangleSupport`.
    pub fn card_flags(&self, screen: u32) -> (bool, bool) {
        let state = &self.screens[screen as usize];
        (state.mCanModulateTextureAlpha, state.mDirtyRectangleSupport)
    }

    // ---- lights ---------------------------------------------------------------------------------------------------------

    /// The fields `AddLight`/`UpdateLight` read from a `GELight` (its record is Rust's: ee_render ge light.rs).
    ///
    /// # Safety
    /// `light` is a live C++ `GELight`.
    unsafe fn light_params(light: H) -> LightParams {
        (*light.cast::<crate::ge::light::EeGeLight>()).params()
    }

    /// `AddLight`: (result, the slot).
    ///
    /// # Safety
    /// As `begin_scene`; `light` is a C++ `GELight`.
    pub unsafe fn add_light(p: *mut Self, light: H, screen: u32) -> (i32, u32) {
        let (params, device) = (Self::light_params(light), rs(p).device_of(screen));
        let mut in_use = LIGHTS_IN_USE.lock().unwrap_or_else(|e| e.into_inner());
        raster::add_light(&mut RawGx, device, &mut in_use, &params)
    }

    /// `UpdateLight`.
    ///
    /// # Safety
    /// As `add_light`.
    pub unsafe fn update_light(p: *mut Self, index: u32, light: H, screen: u32) -> i32 {
        let (params, device) = (Self::light_params(light), rs(p).device_of(screen));
        let in_use = LIGHTS_IN_USE.lock().unwrap_or_else(|e| e.into_inner());
        raster::update_light(&mut RawGx, device, &in_use, index, &params)
    }

    /// `RemoveLight`.
    pub fn remove_light(&self, index: u32, screen: u32) -> i32 {
        let device = self.device_of(screen);
        let mut in_use = LIGHTS_IN_USE.lock().unwrap_or_else(|e| e.into_inner());
        raster::remove_light(&mut RawGx, device, &mut in_use, index)
    }

    /// `RemoveAllLights`.
    ///
    /// # Safety
    /// As `begin_scene`.
    pub unsafe fn remove_all_lights(p: *mut Self, screen: u32) -> i32 {
        let device = rs(p).device_of(screen);
        let mut in_use = LIGHTS_IN_USE.lock().unwrap_or_else(|e| e.into_inner());
        raster::remove_all_lights(&mut RawGx, device, &mut in_use)
    }

    /// Whether slot `index` is in use (`gLightsInUse[index] != 0`).
    pub(crate) fn light_in_use(index: usize) -> bool {
        LIGHTS_IN_USE.lock().unwrap_or_else(|e| e.into_inner())[index] != 0
    }

    // ---- transforms, target, viewport ----------------------------------------------------------------------------------

    /// `Set2DMode`.
    pub(crate) fn set_2d_mode(&mut self, screen: u32) -> i32 {
        raster::set_2d_mode(&mut RawGx, &mut self.screens[screen as usize])
    }

    /// `Set3DMode`: the camera view (y and z swapped after the camera's inverse) and the perspective or orthographic
    /// projection of the screen's viewport.
    pub(crate) fn set_3d_mode(&mut self, screen: u32) -> i32 {
        let g = self.ge_screen(screen);
        let (view, projection) = view_and_projection(&g.viewport, g.projection_mode);
        raster::set_3d_mode(&mut RawGx, &mut self.screens[screen as usize], view.m, projection.m)
    }

    /// `SetRenderTarget`: the target referenced (the previous one dereferenced), the device target and viewport size.
    ///
    /// # Safety
    /// As `begin_scene`; `target` is a C++ `DX7Surface`.
    pub unsafe fn set_render_target(p: *mut Self, target: H, screen: u32) {
        let current = ge(p, screen).render_target;
        if target == current {
            return;
        }
        if !current.is_null() {
            Self::op(p, EeDx7RastOp::SurfaceDereference, current, 0, 0);
        }
        ge(p, screen).render_target = target;
        Self::op(p, EeDx7RastOp::SurfaceReference, target, 0, 0);
        let gx_target = Self::op(p, EeDx7RastOp::SurfaceGx, target, 0, 0) as H;
        let (width, height) = Self::surface_size(p, target);
        raster::set_render_target(&mut RawGx, dx(p, screen), gx_target, width, height);
    }

    /// `SetViewport`: the base's, then the device viewport and depth range.
    pub fn set_viewport(&mut self, viewport: &GeViewport, screen: u32) {
        // SAFETY: `self.base` is live
        unsafe { ee_ge_rast_set_viewport(self.base, screen, viewport) };
        let r = viewport.view_rectangle;
        raster::set_viewport(
            &mut RawGx,
            &mut self.screens[screen as usize],
            [r.left, r.top, r.right, r.bottom],
            viewport.near_depth,
            viewport.far_depth,
        );
    }

    // ---- the cached render states ------------------------------------------------------------------------------------

    /// `SetAlphaTesting`.
    pub fn set_alpha_testing(&self, value: u32, screen: u32) {
        if state::set_alpha_testing(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).alpha_testing)
        {
            self.set_ge_state(screen, EeGeRastState::AlphaTesting, value as isize);
        }
    }

    /// `SetAlphaTestingCompareState`.
    pub fn set_alpha_testing_compare_state(&self, value: u32, screen: u32) {
        let current = self.ge_screen(screen).alpha_testing_compare_state;
        if state::set_alpha_testing_compare_state(&mut RawDevice(self.device_of(screen)), value, current) {
            self.set_ge_state(screen, EeGeRastState::AlphaTestingCompareState, value as isize);
        }
    }

    /// `SetAlphaTestingRefValue`.
    pub fn set_alpha_testing_ref_value(&self, value: f32, screen: u32) {
        let current = self.ge_screen(screen).alpha_testing_ref_value;
        if state::set_alpha_testing_ref_value(&mut RawDevice(self.device_of(screen)), value, current) {
            self.set_ge_state(screen, EeGeRastState::AlphaTestingRefValue, value.to_bits() as isize);
        }
    }

    /// `SetAmbientColor` (`color` is a `GEColor`) / `SetAmbientIntensity` (`color` None): the base's, then the
    /// computed ambient colour sent.
    pub fn set_ambient(&self, color: Option<&EeGeRastColor>, intensity: f32, screen: u32) {
        // SAFETY: `self.base` is live
        let c = unsafe {
            match color {
                None => ee_ge_rast_set_ambient_intensity(self.base, intensity),
                Some(c) => ee_ge_rast_set_ambient_color(self.base, c),
            }
            *ee_ge_rast_color(self.base, true)
        };
        state::set_ambient(&mut RawDevice(self.device_of(screen)), [c.red, c.green, c.blue]);
    }

    /// `SetAntiAliasing`.
    pub fn set_anti_aliasing(&self, value: u32, screen: u32) {
        if state::set_anti_aliasing(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).anti_aliasing)
        {
            self.set_ge_state(screen, EeGeRastState::AntiAliasing, value as isize);
        }
    }

    /// `SetBlending`.
    pub fn set_blending(&mut self, source: u32, destination: u32, screen: u32) {
        let (cs, cd) = (self.ge_screen(screen).blend_source, self.ge_screen(screen).blend_destination);
        let state = &mut self.screens[screen as usize];
        let mut device = RawDevice(state.mDevice);
        if state::set_blending(state, &mut device, source, destination, cs, cd) {
            // SAFETY: `self.base` is live
            unsafe { ee_ge_rast_set_blending(self.base, screen, source, destination) };
        }
    }

    /// `SetColorKeying`.
    pub fn set_color_keying(&self, value: u32, screen: u32) {
        if state::set_color_keying(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).color_keying) {
            self.set_ge_state(screen, EeGeRastState::ColorKeying, value as isize);
        }
    }

    /// `SetCulling`: every screen's device, when it changes.
    pub fn set_culling(&self, value: u32) {
        // SAFETY: `self.base` is live
        if value as isize == unsafe { ee_ge_rast_get(self.base, EeGeRastVal::Culling) } {
            return;
        }
        for s in &self.screens {
            let device = s.mDevice;
            if !device.is_null() {
                state::set_cull_mode(&mut RawDevice(device), value);
            }
        }
        // SAFETY: `self.base` is live
        unsafe { ee_ge_rast_set(self.base, EeGeRastVal::Culling, value as isize) };
    }

    /// `SetDebugColor`.
    pub fn set_debug_color(&mut self, rgb: [f32; 3]) {
        self.debug_color = state::debug_color(rgb);
    }

    /// `SetDithering`.
    pub fn set_dithering(&self, value: u32, screen: u32) {
        if state::set_dithering(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).dithering) {
            self.set_ge_state(screen, EeGeRastState::Dithering, value as isize);
        }
    }

    /// `SetDrawStyle`.
    pub fn set_draw_style(&self, value: u32, screen: u32) {
        if state::set_draw_style(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).draw_style) {
            self.set_ge_state(screen, EeGeRastState::DrawStyle, value as isize);
        }
    }

    /// `SetFog`.
    pub fn set_fog(&self, value: u32, screen: u32) {
        if state::set_fog(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).fog_state) {
            self.set_ge_state(screen, EeGeRastState::FogState, value as isize);
        }
    }

    /// `SetFogColor` (`color` is a `GEColor`).
    pub fn set_fog_color(&self, color: &EeGeRastColor, screen: u32) {
        let f = self.ge_screen(screen).fog.color;
        let equal = f.red == color.red && f.green == color.green && f.blue == color.blue;
        if state::set_fog_color(&mut RawDevice(self.device_of(screen)), [color.red, color.green, color.blue], equal) {
            // SAFETY: `self.base` is live
            unsafe { ee_ge_rast_set_fog_color(self.base, screen, color) };
        }
    }

    /// `SetFogRange`.
    pub fn set_fog_range(&self, start: f32, end: f32, screen: u32) {
        let f = self.ge_screen(screen).fog;
        state::set_fog_range(&mut RawDevice(self.device_of(screen)), start, end, f.start, f.end);
        // SAFETY: `self.base` is live
        unsafe { ee_ge_rast_set_fog_range(self.base, screen, start, end) };
    }

    /// `SetLighting`.
    pub fn set_lighting(&self, value: u32, screen: u32) {
        if state::set_lighting(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).lighting) {
            self.set_ge_state(screen, EeGeRastState::Lighting, value as isize);
        }
    }

    /// `SetShading`.
    pub fn set_shading(&self, value: u32, screen: u32) {
        if state::set_shading(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).shading) {
            self.set_ge_state(screen, EeGeRastState::Shading, value as isize);
        }
    }

    /// `SetShadingColorSource`.
    pub fn set_shading_color_source(&self, value: u32, screen: u32) {
        let current = self.ge_screen(screen).shading_color_source;
        if state::set_shading_color_source(&mut RawDevice(self.device_of(screen)), value, current) {
            self.set_ge_state(screen, EeGeRastState::ShadingColorSource, value as isize);
        }
    }

    /// `SetSpecular`.
    pub fn set_specular(&self, value: u32, screen: u32) {
        if state::set_specular(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).specular) {
            self.set_ge_state(screen, EeGeRastState::Specular, value as isize);
        }
    }

    /// `SetZBuffer`.
    pub fn set_z_buffer(&mut self, value: u32, screen: u32) {
        let current = self.ge_screen(screen).z_buffer;
        let state = &mut self.screens[screen as usize];
        let mut device = RawDevice(state.mDevice);
        if state::set_z_buffer(state, &mut device, value, current) {
            self.set_ge_state(screen, EeGeRastState::ZBuffer, value as isize);
        }
    }

    /// `SetZCompare`.
    pub fn set_z_compare(&self, value: u32, screen: u32) {
        if state::set_z_compare(&mut RawDevice(self.device_of(screen)), value, self.ge_screen(screen).z_compare) {
            self.set_ge_state(screen, EeGeRastState::ZCompare, value as isize);
        }
    }

    /// `SetTexture`: the texture referenced (the previous one dereferenced) and promoted, the texture-change count,
    /// then stage 0 from its stage settings (NULL: texturing off).
    ///
    /// # Safety
    /// As `begin_scene`; `texture` is NULL or a C++ `GETexture`.
    pub unsafe fn set_texture(p: *mut Self, texture: H, screen: u32) {
        let current = ge(p, screen).texture;
        if texture == current && (texture.is_null() || Self::op(p, EeDx7RastOp::TextureHasChanged, texture, 0, 0) == 0)
        {
            return;
        }
        let has = !texture.is_null();
        if has != ge(p, screen).has_texture {
            ge(p, screen).has_texture = has;
        }
        let current = ge(p, screen).texture;
        if !current.is_null() {
            Self::op(p, EeDx7RastOp::TextureDereference, current, 0, 0);
        }
        ge(p, screen).texture = texture;
        if has {
            Self::op(p, EeDx7RastOp::TextureReference, texture, 0, 0);
            Self::op(p, EeDx7RastOp::TexturePromote, texture, 0, 0);
        }
        let g = ge(p, screen);
        g.counters[3] = g.counters[3].wrapping_add(1);
        if !has {
            let state = dx(p, screen);
            let mut device = RawDevice(state.mDevice);
            state::clear_texture(state, &mut device);
            return;
        }
        let stage =
            &*(Self::op(p, EeDx7RastOp::TextureStage, texture, 0, 0) as *const crate::ge::texobj_tex::EeGeTStage);
        let view = StageView {
            surface: Self::op(p, EeDx7RastOp::TextureStageSurface, texture, 0, 0) as H,
            mColorMode: stage.color_mode,
            mAlphaMode: stage.alpha_mode,
            mTextureAddressingMode: stage.texture_addressing_mode,
            mMinFilterMode: stage.min_filter_mode,
            mMagFilterMode: stage.mag_filter_mode,
            mMipFilterMode: stage.mip_filter_mode,
            mMipMapBias: stage.mip_map_bias,
        };
        let state = dx(p, screen);
        let mut device = RawDevice(state.mDevice);
        state::apply_texture_stage(state, &mut device, &view);
        Self::op(p, EeDx7RastOp::TextureValidate, texture, 0, 0);
    }

    // ---- presentation ---------------------------------------------------------------------------------------------------

    /// `ShowScene`: the frame statistics (the clock read every 12 frames), then the flip (full screen) or the blit to
    /// the window's client area.
    ///
    /// # Safety
    /// As `begin_scene`.
    pub unsafe fn show_scene(p: *mut Self, screen: u32) -> i32 {
        let g = ge(p, screen);
        let mut stats = FrameStats {
            frame_counter: g.counters[0] as u32,
            scene_polys: g.counters[1] as u32,
            last_time: g.counters[2] as u32,
            texture_changes: g.counters[3] as u32,
            drawn_poly_count: g.drawn_poly_count as u32,
            drawn_poly_area: g.drawn_poly_area,
            area_per_frame: g.drawn_poly_area_per_frame,
            area_per_second: g.drawn_poly_area_per_second,
            polys_per_frame: g.drawn_polys_per_frame,
            polys_per_second: g.drawn_polys_per_second,
            frames_per_second: g.frames_per_second,
            scene_polys_per_frame: g.scene_polys_per_frame,
            scene_polys_per_second: g.scene_polys_per_second,
            texture_changes_per_frame: g.total_texture_changes_per_frame,
        };
        let time = if stats.frame_counter.wrapping_add(1) == 12 {
            Self::op(p, EeDx7RastOp::Time, NULL, 0, 0) as u32
        } else {
            0
        };
        raster::update_frame_stats(&mut stats, time);
        let g = ge(p, screen);
        g.counters = [
            stats.frame_counter as u32,
            stats.scene_polys as u32,
            stats.last_time as u32,
            stats.texture_changes as u32,
        ];
        g.drawn_poly_count = stats.drawn_poly_count as u32;
        g.drawn_poly_area = stats.drawn_poly_area;
        g.drawn_poly_area_per_frame = stats.area_per_frame;
        g.drawn_poly_area_per_second = stats.area_per_second;
        g.drawn_polys_per_frame = stats.polys_per_frame;
        g.drawn_polys_per_second = stats.polys_per_second;
        g.frames_per_second = stats.frames_per_second;
        g.scene_polys_per_frame = stats.scene_polys_per_frame;
        g.scene_polys_per_second = stats.scene_polys_per_second;
        g.total_texture_changes_per_frame = stats.texture_changes_per_frame;

        let (primary_surface, gscreen) = (g.primary_surface, g.screen);
        let primary = Self::op(p, EeDx7RastOp::SurfaceGx, primary_surface, 0, 0) as H;
        let full_screen = Self::op(p, EeDx7RastOp::ScreenIsFullScreen, gscreen, 0, 0) != 0;
        let (mut secondary, mut width, mut height, mut origin) = (NULL, 0, 0, [0.0f32; 2]);
        if !full_screen {
            let (secondary_surface, window) = (ge(p, screen).secondary_surface, ge(p, screen).window);
            secondary = Self::op(p, EeDx7RastOp::SurfaceGx, secondary_surface, 0, 0) as H;
            (width, height) = Self::surface_size(p, secondary_surface);
            Self::op(p, EeDx7RastOp::WindowOrigin, window, origin.as_mut_ptr() as isize, 0);
        }
        let wait = ge(p, screen).wait_for_vsync;
        raster::show_scene(&mut RawGx, &mut RawHost, full_screen, primary, secondary, width, height, origin, || {
            Self::op(p, EeDx7RastOp::SurfaceFlip, primary_surface, wait as isize, 0) as i32
        })
    }

    // ---- the water clock --------------------------------------------------------------------------------------------

    /// `sWaterTime`, for one `TransformToCamera`.
    pub(crate) fn with_water_time<R>(f: impl FnOnce(&mut f32) -> R) -> R {
        f(&mut WATER_TIME.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// TEST ONLY (the renderer's reference scenes: `ee_game` fixture/scene.rs's freeze): `sWaterTime` at 0. The
    /// ripple's clock advances by each frame's scaled time since the game began, so a frozen frame showed the
    /// waves of the run's history.
    pub fn restart_water_time() {
        Self::with_water_time(|t| *t = 0.0);
    }
}

/// `ActivateScreen`'s host: the base record's screen and the activation's surfaces.
struct Activation(*mut EeDx7Rasterizer);

impl Activation {
    fn screen(&self) -> H {
        // SAFETY: the object is live during its activation
        unsafe { ge(self.0, rs(self.0).activation.0).screen }
    }
    fn call(&self, op: EeDx7RastOp, obj: H, a: isize, b: isize) -> isize {
        // SAFETY: the object is live during its activation; the host's contract
        unsafe { EeDx7Rasterizer::op(self.0, op, obj, a, b) }
    }
}

impl RasterHost for Activation {
    fn is_full_screen(&mut self) -> bool {
        self.call(EeDx7RastOp::ScreenIsFullScreen, self.screen(), 0, 0) != 0
    }
    fn current_mode(&mut self) -> VideoMode {
        let mut m = VideoMode::default();
        self.call(EeDx7RastOp::ScreenCurrentMode, self.screen(), &mut m as *mut VideoMode as isize, 0);
        m
    }
    fn mode_count(&mut self) -> u32 {
        self.call(EeDx7RastOp::ScreenModeCount, self.screen(), 0, 0) as u32
    }
    fn mode(&mut self, index: u32) -> VideoMode {
        let mut m = VideoMode::default();
        self.call(EeDx7RastOp::ScreenMode, self.screen(), index as isize, &mut m as *mut VideoMode as isize);
        m
    }
    fn create_surface(&mut self, description: &mut SurfaceDescription) -> (i32, H) {
        let mut out = NULL;
        let d = core::ptr::from_mut(description) as isize;
        let r = self.call(EeDx7RastOp::ScreenCreateSurface, self.screen(), d, core::ptr::from_mut(&mut out) as isize);
        (r as i32, out)
    }
    fn attached_surface(&mut self, surface: H) -> H {
        self.call(EeDx7RastOp::SurfaceAttached, surface, 0, 0) as H
    }
    fn attach_surface(&mut self, surface: H, attached: H) -> i32 {
        self.call(EeDx7RastOp::SurfaceAttach, surface, attached as isize, 0) as i32
    }
    fn dereference(&mut self, surface: H) {
        self.call(EeDx7RastOp::SurfaceDereference, surface, 0, 0);
    }
    fn activate_the_screen(&mut self, _primary: H, secondary: H) -> i32 {
        // SAFETY: the object is live during its activation
        unsafe { EeDx7Rasterizer::activate_the_screen(self.0, rs(self.0).activation.0, secondary) }
    }
    fn commit_activation(&mut self, primary: H, secondary: H) {
        // SAFETY: as above
        unsafe { EeDx7Rasterizer::commit_activation(self.0, primary, secondary) }
    }
    fn apply_defaults(&mut self) {
        // SAFETY: as above
        unsafe { (&mut *self.0).apply_defaults() }
    }
    fn verify(&mut self, ok: bool, line: u32) {
        self.call(EeDx7RastOp::Verify, NULL, ok as isize, line as isize);
    }
}

/// `ActivateRasterizer`'s enumeration host.
struct Enumeration(*mut EeDx7Rasterizer);

impl EnumerationHost for Enumeration {
    fn new_screen(&mut self, dd: H, description: &[u8], attached: bool, primary: bool) -> H {
        let mut name = description.to_vec();
        name.push(0);
        let flags = attached as isize | (primary as isize) << 1;
        let name = name.as_ptr() as *const c_char as isize;
        // SAFETY: the object is live; the host's contract
        let screen = unsafe { EeDx7Rasterizer::op(self.0, EeDx7RastOp::ScreenNew, dd, name, flags) };
        screen as H
    }
    fn screen_is_valid(&mut self, screen: H) -> bool {
        // SAFETY: as above
        unsafe {
            let dd = EeDx7Rasterizer::op(self.0, EeDx7RastOp::ScreenDirectDraw, screen, 0, 0) as H;
            raster::is_screen_valid(&mut RawGx, &mut RawHost, dd, rs(self.0).flavor)
        }
    }
    fn add_valid_screen(&mut self, screen: H) {
        // SAFETY: as above
        unsafe { (&mut *self.0).add_valid_screen(screen) }
    }
    fn delete_screen(&mut self, screen: H) {
        // SAFETY: as above
        unsafe { EeDx7Rasterizer::op(self.0, EeDx7RastOp::ScreenDelete, screen, 0, 0) };
    }
    fn set_active(&mut self) {
        // SAFETY: as above
        unsafe { ee_ge_rast_set_active(rs(self.0).owner as *mut c_void) }
    }
}

unsafe extern "C" fn device_enumerated(
    guid: *mut c_void,
    description: *mut c_char,
    _name: *mut c_char,
    context: *mut c_void,
    monitor: *mut c_void,
) -> i32 {
    let bytes = core::ffi::CStr::from_ptr(description).to_bytes().to_vec();
    raster::on_device_enumerated(
        &mut RawGx,
        &mut RawHost,
        &mut Enumeration(context.cast::<EeDx7Rasterizer>()),
        guid.is_null(),
        monitor.is_null(),
        &bytes,
    );
    1 // TRUE: keep enumerating
}

// ---- the C ABI: DX7Rasterizer's forwarders ----------------------------------------------------------------------------

/// A cached render state (`ee_dx7r_set`): the `unsigned long` setters.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeDx7RastSet {
    AlphaTesting = 1,
    AlphaTestingCompareState,
    AntiAliasing,
    ColorKeying,
    Dithering,
    DrawStyle,
    Fog,
    Lighting,
    Shading,
    ShadingColorSource,
    Specular,
    ZBuffer,
    ZCompare,
}

/// A colour setter (`ee_dx7r_set_color`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeDx7RastColor {
    Ambient = 1,
    Fog,
    Debug,
}

/// `DX7Rasterizer(inName)`: `base` is the `GERasterizer`'s object.
pub unsafe fn ee_dx7r_new(
    host: EeDx7RastHostFn,
    owner: *mut c_void,
    base: *mut EeGeRasterizer,
    tnl: bool,
) -> *mut EeDx7Rasterizer {
    EeDx7Rasterizer::create(host, owner as usize, base, tnl)
}

/// `GERasterizer(name, tnl)`'s DX7 half: the DX7 rasterizer on `base`, which the 2D draw list then draws on for
/// `owner` (the C++ rasterizer).
///
/// # Safety
/// As [`ee_dx7r_new`].
pub unsafe fn ee_dx7r_new_direct(
    host: EeDx7RastHostFn,
    owner: *mut c_void,
    base: *mut EeGeRasterizer,
    tnl: bool,
) -> *mut EeDx7Rasterizer {
    let p = ee_dx7r_new(host, owner, base, tnl);
    crate::ge::list2d::ee_ge_draw2d_direct(owner, p.cast());
    p
}

/// `ActivateScreen`: `width`, `height` are the window's.
#[allow(clippy::too_many_arguments)]
pub unsafe fn ee_dx7r_activate_screen(
    p: *mut EeDx7Rasterizer,
    screen: u32,
    manager: *mut c_void,
    window: *mut c_void,
    width: u32,
    height: u32,
    back_buffers: u32,
    z_buffer: bool,
    z_format: u32,
) -> i32 {
    (&mut *p).begin_activation(screen, manager, window);
    EeDx7Rasterizer::activate_screen(p, width, height, back_buffers, z_buffer, z_format)
}

pub unsafe fn ee_dx7r_deactivate(p: *mut EeDx7Rasterizer) -> i32 {
    EeDx7Rasterizer::deactivate(p);
    K_OK
}

/// `Clear` (`color` a `GEColor`) or, `color` NULL, `ClearZBuffer` to `z`; `rect` is left, top, right, bottom.
pub unsafe fn ee_dx7r_clear(
    p: *mut EeDx7Rasterizer,
    ge_rect: *const [f32; 4],
    color: *const EeGeRastColor,
    z: f32,
    screen: u32,
) -> i32 {
    // a GERectangle's members (bottom, left, right, top) as left, top, right, bottom
    let [bottom, left, right, top] = *ge_rect;
    let rect = [left, top, right, bottom];
    let r = &*p;
    match color.as_ref() {
        Some(c) => r.clear(rect, [c.red, c.green, c.blue], screen),
        None => r.clear_z(rect, z, screen),
    }
}

/// `GetTotalVideoMemory` (`total`) or `GetAvailableVideoMemory`: `out` is written on success only.
pub unsafe fn ee_dx7r_video_memory(p: *mut EeDx7Rasterizer, screen: u32, total: bool, out: *mut u32) -> i32 {
    let (result, t, f) = EeDx7Rasterizer::video_memory(p, screen);
    if result == K_OK {
        *out = if total { t } else { f };
    }
    result
}

/// `GetDirtyRectangleSupport` (`dirty`) or `GetCanModulateTextureAlpha`.
pub unsafe fn ee_dx7r_card_flag(p: *mut EeDx7Rasterizer, screen: u32, dirty: bool) -> bool {
    let (modulate, dirty_rectangles) = (&*p).card_flags(screen);
    if dirty {
        dirty_rectangles
    } else {
        modulate
    }
}

/// `AddLight`: `light` is a `GELight`.
pub unsafe fn ee_dx7r_add_light(p: *mut EeDx7Rasterizer, light: *mut c_void, screen: u32, out_index: *mut u32) -> i32 {
    let (result, index) = EeDx7Rasterizer::add_light(p, light, screen);
    *out_index = index;
    result
}

pub unsafe fn ee_dx7r_set(p: *mut EeDx7Rasterizer, which: EeDx7RastSet, value: u32, screen: u32) {
    let r = &mut *p;
    match which {
        EeDx7RastSet::AlphaTesting => r.set_alpha_testing(value, screen),
        EeDx7RastSet::AlphaTestingCompareState => r.set_alpha_testing_compare_state(value, screen),
        EeDx7RastSet::AntiAliasing => r.set_anti_aliasing(value, screen),
        EeDx7RastSet::ColorKeying => r.set_color_keying(value, screen),
        EeDx7RastSet::Dithering => r.set_dithering(value, screen),
        EeDx7RastSet::DrawStyle => r.set_draw_style(value, screen),
        EeDx7RastSet::Fog => r.set_fog(value, screen),
        EeDx7RastSet::Lighting => r.set_lighting(value, screen),
        EeDx7RastSet::Shading => r.set_shading(value, screen),
        EeDx7RastSet::ShadingColorSource => r.set_shading_color_source(value, screen),
        EeDx7RastSet::Specular => r.set_specular(value, screen),
        EeDx7RastSet::ZBuffer => r.set_z_buffer(value, screen),
        EeDx7RastSet::ZCompare => r.set_z_compare(value, screen),
    }
}

/// `SetAmbientIntensity` (`intensity`) or `SetAlphaTestingRefValue`.
pub unsafe fn ee_dx7r_set_float(p: *mut EeDx7Rasterizer, intensity: bool, value: f32, screen: u32) {
    let r = &*p;
    if intensity {
        r.set_ambient(None, value, screen);
    } else {
        r.set_alpha_testing_ref_value(value, screen);
    }
}

/// `SetAmbientColor`, `SetFogColor`, `SetDebugColor`: `color` is a `GEColor`.
pub unsafe fn ee_dx7r_set_color(
    p: *mut EeDx7Rasterizer,
    which: EeDx7RastColor,
    color: *const EeGeRastColor,
    screen: u32,
) {
    let r = &mut *p;
    match which {
        EeDx7RastColor::Ambient => r.set_ambient(color.as_ref(), 0.0, screen),
        EeDx7RastColor::Fog => r.set_fog_color(&*color, screen),
        EeDx7RastColor::Debug => {
            let c = *color;
            r.set_debug_color([c.red, c.green, c.blue])
        }
    }
}

pub unsafe fn ee_dx7r_set_blending(p: *mut EeDx7Rasterizer, source: u32, destination: u32, screen: u32) {
    (&mut *p).set_blending(source, destination, screen)
}

pub unsafe fn ee_dx7r_set_culling(p: *mut EeDx7Rasterizer, value: u32) {
    (&*p).set_culling(value)
}

pub unsafe fn ee_dx7r_set_fog_range(p: *mut EeDx7Rasterizer, start: f32, end: f32, screen: u32) {
    (&*p).set_fog_range(start, end, screen)
}

pub unsafe fn ee_dx7r_show_scene(p: *mut EeDx7Rasterizer, screen: u32) -> i32 {
    if crate::dx7::digest2d::enabled() {
        crate::dx7::digest2d::frame();
    }
    EeDx7Rasterizer::show_scene(p, screen)
}
