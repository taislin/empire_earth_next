//! `GERasterizer`'s base state as a whole Rust object (R4.3, twelfth part): the ambient colours, the per-screen
//! render state records, the debug font and text, the drawing lock, the water ripple, the culling, the flags, the
//! name and the screen id, with every method of GERasterizer.cpp (the constructor's debug text, the destructor,
//! `Activate`, `AddValidScreen`, `CreateFontBitmap`, `Deactivate`, the two `GetPixelSize`s, the two model visibility
//! tests and the state setters) and the statics (the rasterizer list and the active rasterizer).
//!
//! As `bmpobj.rs`: the C++ `GERasterizer` stays the abstract base DX7Rasterizer derives from (its vtable, its pure
//! virtuals); its methods are one-line forwarders and its only member is this object. Every call the original made on
//! another object (the scheduler, the font, the text, the font bitmap, the surfaces, the textures, the models, the
//! placed models, its own `ActivateRasterizer`) is one host operation (`EeGeRastOp`, `GERasterizer::Host`), in the
//! original's order. Floats cross the host as their bits.
//!
//! A screen's record (`EeGeRastScreen`) is `GERScreenState`'s layout: the plug-in reads and writes its device-side
//! fields through `GERasterizer::GetScreenState`, a pointer into the record, as it read the C++ struct (GERasterizer.cpp
//! pins the layout). The viewport inside it is `GeViewport`, `GEViewport`'s mirror, so `GetViewport` still returns a
//! reference.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::ge::viewport::GeViewport;
use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation, GeVector};

/// `GEColor`: red, green, blue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeGeRastColor {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
}

/// `GEColor()`: white.
const WHITE: EeGeRastColor = EeGeRastColor { red: 1.0, green: 1.0, blue: 1.0 };

/// `GERFogAttributes` (sizeof 0x20 on Windows).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeGeRastFog {
    pub color: EeGeRastColor,
    pub kind: u32,
    pub density: f32,
    pub start: f32,
    pub end: f32,
    /// `1 / (end - start)`.
    pub scale: f32,
}

/// `GERScreenState`: one screen's render state, in the C++'s member order.
#[derive(Clone, Copy, Debug)]
pub struct EeGeRastScreen {
    pub viewport: GeViewport,
    pub fog: EeGeRastFog,
    pub screen: *mut c_void,
    pub primary_surface: *mut c_void,
    pub secondary_surface: *mut c_void,
    pub render_target: *mut c_void,
    pub texture: *mut c_void,
    pub window: *mut c_void,
    pub alpha_testing_ref_value: f32,
    pub drawn_poly_area: f32,
    pub drawn_poly_area_per_frame: f32,
    pub drawn_poly_area_per_second: f32,
    pub drawn_polys_per_frame: f32,
    pub drawn_polys_per_second: f32,
    pub frames_per_second: f32,
    pub scene_polys_per_frame: f32,
    pub scene_polys_per_second: f32,
    pub total_texture_changes_per_frame: f32,
    pub alpha_testing: u32,
    pub alpha_testing_compare_state: u32,
    pub anti_aliasing: u32,
    pub blend_source: u32,
    pub blend_destination: u32,
    pub color_keying: u32,
    pub dithering: u32,
    pub draw_style: u32,
    pub fog_state: u32,
    pub lighting: u32,
    pub projection_mode: u32,
    pub shading: u32,
    pub shading_color_source: u32,
    pub specular: u32,
    pub z_buffer: u32,
    pub z_compare: u32,
    pub drawn_poly_count: u32,
    /// The plug-in's frame counters (frames, scene polygons, the last time, texture changes).
    pub counters: [u32; 4],
    /// The plug-in's "a texture is set".
    pub has_texture: bool,
    pub is_screen_activated: bool,
    pub wait_for_vsync: bool,
}

impl EeGeRastScreen {
    /// `GERScreenState(inScreen)`: a default viewport and fog, no surfaces, zero statistics, waiting for the vertical
    /// sync. The render states and the alpha reference the original left unset are 0.
    fn new(screen: *mut c_void) -> EeGeRastScreen {
        EeGeRastScreen {
            viewport: GeViewport::default(),
            fog: EeGeRastFog { color: WHITE, kind: 0, density: 1.0, start: 0.0, end: 1.0, scale: 1.0 },
            screen,
            primary_surface: std::ptr::null_mut(),
            secondary_surface: std::ptr::null_mut(),
            render_target: std::ptr::null_mut(),
            texture: std::ptr::null_mut(),
            window: std::ptr::null_mut(),
            alpha_testing_ref_value: 0.0,
            drawn_poly_area: 0.0,
            drawn_poly_area_per_frame: 0.0,
            drawn_poly_area_per_second: 0.0,
            drawn_polys_per_frame: 0.0,
            drawn_polys_per_second: 0.0,
            frames_per_second: 0.0,
            scene_polys_per_frame: 0.0,
            scene_polys_per_second: 0.0,
            total_texture_changes_per_frame: 0.0,
            alpha_testing: 0,
            alpha_testing_compare_state: 0,
            anti_aliasing: 0,
            blend_source: 0,
            blend_destination: 0,
            color_keying: 0,
            dithering: 0,
            draw_style: 0,
            fog_state: 0,
            lighting: 0,
            projection_mode: 0,
            shading: 0,
            shading_color_source: 0,
            specular: 0,
            z_buffer: 0,
            z_compare: 0,
            drawn_poly_count: 0,
            counters: [0; 4],
            has_texture: false,
            is_screen_activated: false,
            wait_for_vsync: true,
        }
    }
}

/// The calls the rasterizer makes on other objects. `obj` is the object called; `a`, `b` as each says.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeRastOp {
    /// `new UString(*(const UString*)a)` (the name).
    NameNew = 1,
    /// `delete (UString*)obj`.
    NameDelete,
    /// `TSScheduler::CreateCriticalSection(*(TSCriticalSection**)a)`.
    LockCreate,
    /// `TSScheduler::DestroyCriticalSection((TSCriticalSection*)obj)`.
    LockDestroy,
    /// `ESVERIFY_AT(a != 0, b)`.
    Verify,
    /// `new GEFont("Arial Bold", 9, 0, kFontQualityAntialiased)`.
    FontNew,
    /// `obj->Dereference()` (a font).
    FontDereference,
    /// `new GEText((GEFont*)a)`.
    TextNew,
    /// `delete (GEText*)obj`.
    TextDelete,
    /// `obj->SetAlignment(a)`.
    TextSetAlignment,
    /// `obj->SetFgColor(*(const GEColor*)a)`.
    TextSetFgColor,
    /// `obj->SetBgColor(*(const GEColor*)a)`.
    TextSetBgColor,
    /// `obj->SetFont((GEFont*)a)`.
    TextSetFont,
    /// `obj->SetIsTransparent(a != 0)`.
    TextSetIsTransparent,
    /// `obj->SetLocation(a's bits, b's bits)`.
    TextSetLocation,
    /// The owner's `ActivateRasterizer()`.
    ActivateRasterizer,
    /// `new GEFontBitmap(owner, (GEFont*)a, b)`.
    FontBitmapNew,
    /// `obj->Dereference()` (a surface).
    SurfaceDereference,
    /// `obj->Dereference()` (a texture: GETexture's own).
    TextureDereference,
    /// `*(GE3DPoint*)a = obj->GetCenterPoint()` (a model).
    ModelCenter,
    /// `obj->GetBoundingRadius(a)`, as its bits.
    ModelBoundingRadius,
    /// `obj->GetGraphicsBoundingRadius()`, as its bits.
    ModelGraphicsRadius,
    /// `*(GEBoundingBox*)a = obj->GetGraphicsBoundingBox()`.
    ModelGraphicsBox,
    /// `obj->SetClipToPlane(a, b != 0)`.
    ModelSetClip,
    /// `*(GETransformation*)b = obj->GetInternalTransform(a)`.
    ModelInternalTransform,
    /// `obj->GetScale()` (a placed model), as its bits.
    PlacedScale,
    /// `obj->GetFrame()`.
    PlacedFrame,
    /// `obj->GetModel()`.
    PlacedModel,
    /// `*(GETransformation*)a = obj->GetLocation()`.
    PlacedLocation,
}

/// The host: `owner` is the C++ rasterizer of the object calling.
pub type EeGeRastHostFn = unsafe fn(owner: *mut c_void, op: EeGeRastOp, obj: *mut c_void, a: isize, b: isize) -> isize;

/// A field of the rasterizer (`ee_ge_rast_get`/`ee_ge_rast_set`). Floats cross as their bits.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeRastVal {
    /// `mAmbientIntensity` (bits; read only: `SetAmbientIntensity` sets it).
    AmbientIntensity = 1,
    /// `mCulling` (read only: `SetCulling` sets it).
    Culling,
    /// `mIsPolyAreaProfiling`.
    IsPolyAreaProfiling,
    /// `mIsActivated` (read only).
    IsActivated,
    /// `mName`: the C++ `UString*` (read only).
    Name,
    /// `mScreenStates.size()` (read only).
    ScreenCount,
    /// `mScreenID`.
    ScreenId,
    /// `mDrawingAccess` (read only).
    DrawingAccess,
    /// `mDebugFont` (read only).
    DebugFont,
    /// `mDebugText` (read only).
    DebugText,
}

/// A render state of one screen (`ee_ge_rast_screen_set`): the base's setters.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeRastState {
    AlphaTesting = 1,
    AlphaTestingCompareState,
    /// Bits of a float.
    AlphaTestingRefValue,
    AntiAliasing,
    ColorKeying,
    Dithering,
    DrawStyle,
    /// `SetFog`.
    FogState,
    /// `SetFogType`.
    FogType,
    /// `SetFogValue`: bits of a float.
    FogDensity,
    Lighting,
    ProjectionMode,
    Shading,
    ShadingColorSource,
    Specular,
    /// A bool.
    WaitForVSync,
    ZBuffer,
    ZCompare,
}

/// `GEModel::SetClipToPlane`'s planes.
const RAST_CLIP_FRONT: isize = 0;
const RAST_CLIP_REAR: isize = 1;
const RAST_CLIP_TOP: isize = 2;
const RAST_CLIP_BOTTOM: isize = 3;
const RAST_CLIP_LEFT: isize = 4;
const RAST_CLIP_RIGHT: isize = 5;

/// `kTextAlignLeft`.
const TEXT_ALIGN_LEFT: isize = 0;
/// `kCullCCW`.
const CULL_CCW: u32 = 2;
/// `kErrorOK`.
const ERROR_OK: isize = 0;

/// The rasterizer.
pub struct EeGeRasterizer {
    host: EeGeRastHostFn,
    /// The C++ rasterizer (`this`).
    owner: usize,
    ambient_color: EeGeRastColor,
    computed_ambient_color: EeGeRastColor,
    /// `mScreenStates`: each record boxed, its address handed to the plug-in.
    screens: Vec<*mut EeGeRastScreen>,
    debug_font: usize,
    debug_text: usize,
    drawing_access: usize,
    ambient_intensity: f32,
    water_ripple: [f32; 3],
    culling: u32,
    is_poly_area_profiling: bool,
    is_activated: bool,
    /// `mName`, a C++ `UString`.
    name: usize,
    screen_id: u32,
}

/// `GERasterizer::sRasterizers`: the plug-ins' rasterizers, in load order.
static RASTERIZERS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// `GERasterizer::sActiveRasterizer`.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// # Safety
/// `p` is a live object from `ee_ge_rast_new`.
unsafe fn rs<'a>(p: *mut EeGeRasterizer) -> &'a mut EeGeRasterizer {
    &mut *p
}

/// `GEViewport::NormalizePerspectiveCameraPoint`'s x and w.
fn perspective_x(v: &GeViewport, p: Ge3DPoint) -> (f32, f32) {
    (p.x * v.perspective_scale, p.y)
}

/// `GEViewport::NormalizeOrthographicCameraPoint`'s x.
fn orthographic_x(v: &GeViewport, p: Ge3DPoint) -> f32 {
    p.x * v.orthographic_scale
}

/// `GEVector::Scale(s, out)`.
fn scaled(v: GeVector, s: f32) -> GeVector {
    GeVector { x: s * v.x, y: s * v.y, z: s * v.z }
}

/// The width in pixels of a sphere of `radius` around the camera point `camera` (the end of both `GetPixelSize`s).
fn pixel_width(v: &GeViewport, mut camera: Ge3DPoint, radius: f32, orthographic: bool) -> f32 {
    let x = camera.x;
    camera.x = x - radius;
    let mut width;
    if !orthographic {
        let (px, w) = perspective_x(v, camera);
        let left = if w != 0.0 { px / w } else { 0.0 };
        camera.x = x + radius;
        let (px, w) = perspective_x(v, camera);
        width = if w != 0.0 { px / w - left } else { 0.0 };
    } else {
        let left = orthographic_x(v, camera);
        camera.x = x + radius;
        width = orthographic_x(v, camera) - left;
    }
    if width >= 0.0 {
        width *= v.half_width;
    } else {
        width = v.half_width * 2.0;
    }
    width
}

/// The rasterizer's calls on the debug text, the models and the placed models, each of which is one call or read of
/// their Rust objects (a `GEText` and a `GEModel` hold theirs, a `GEPhysicalModel` is `modobj.rs`'s `PlacedModel`:
/// `cppobj.rs`): made here rather than through the C++ host (a test's fake host answers them instead). Floats are
/// their bits, as the host's.
///
/// # Safety
/// The operation's objects and arguments are as `EeGeRastOp` describes.
unsafe fn direct_op(owner: usize, op: EeGeRastOp, obj: usize, a: isize, b: isize) -> Option<isize> {
    if cfg!(test) {
        return None;
    }
    use crate::ge::cppobj;
    use crate::ge::modobj::{
        ee_ge_mod_get, ee_ge_mod_ptr, ee_ge_mod_set_clip, EeGeModPtr, EeGeModVal, EeGeModel, PlacedModel,
    };
    use crate::ge::smallobj::{
        ee_ge_text_color, ee_ge_text_location, ee_ge_text_set_alignment, ee_ge_text_set_font,
        ee_ge_text_set_transparent, EeGeText,
    };
    let text = || cppobj::plain::<EeGeText>(obj);
    let model = || cppobj::counted::<EeGeModel>(obj);
    let ptr = |field: EeGeModPtr| ee_ge_mod_ptr(model(), field);
    let placed = || &*(obj as *const PlacedModel);
    Some(match op {
        EeGeRastOp::NameNew => cppobj::owned::str_new_copy(a as usize) as isize,
        EeGeRastOp::NameDelete => {
            cppobj::owned::str_delete(obj);
            0
        }
        EeGeRastOp::Verify => {
            if a == 0 {
                ee_base::error::verify("GERasterizer", b as u32, "a != 0");
            }
            0
        }
        EeGeRastOp::FontNew => {
            let mut name = cppobj::CppUString::from_str_bytes("Arial Bold");
            let f = cppobj::made::font_make(
                std::ptr::from_ref(&name).cast(),
                9,
                0,
                crate::gestate::GEFontQuality::kFontQualityAntialiased as u32,
            );
            name.free();
            f as isize
        }
        EeGeRastOp::FontDereference | EeGeRastOp::SurfaceDereference => {
            cppobj::release(obj);
            0
        }
        EeGeRastOp::TextureDereference => {
            crate::ge::texobj_tex::ee_ge_tex_dereference(cppobj::counted(obj));
            0
        }
        EeGeRastOp::TextNew => cppobj::made::ee_ge_text_make(a as *mut c_void) as isize,
        EeGeRastOp::TextDelete => {
            cppobj::made::ee_ge_text_free(obj as *mut c_void);
            0
        }
        EeGeRastOp::ActivateRasterizer => {
            #[cfg(not(test))]
            {
                let dx7 = *((owner as *const *mut crate::dx7::rastobj::EeDx7Rasterizer).add(1));
                if !dx7.is_null() {
                    crate::dx7::rastobj::EeDx7Rasterizer::activate_rasterizer(dx7) as isize
                } else {
                    0
                }
            }
            #[cfg(test)]
            {
                0
            }
        }
        EeGeRastOp::FontBitmapNew => {
            cppobj::made::font_bitmap_make(owner as *mut c_void, a as *mut c_void, b as u32);
            0
        }
        EeGeRastOp::TextSetAlignment => {
            ee_ge_text_set_alignment(text(), a as u32);
            0
        }
        EeGeRastOp::TextSetFgColor | EeGeRastOp::TextSetBgColor => {
            let color = ee_ge_text_color(text(), op == EeGeRastOp::TextSetFgColor);
            std::ptr::copy_nonoverlapping(a as *const f32, color, 3);
            0
        }
        EeGeRastOp::TextSetFont => {
            ee_ge_text_set_font(text(), a as *mut c_void);
            0
        }
        EeGeRastOp::TextSetIsTransparent => {
            ee_ge_text_set_transparent(text(), a != 0);
            0
        }
        EeGeRastOp::TextSetLocation => {
            let location = &mut *ee_ge_text_location(text());
            location.x = f32::from_bits(a as u32);
            location.y = f32::from_bits(b as u32);
            0
        }
        EeGeRastOp::ModelCenter => {
            *(a as *mut Ge3DPoint) = *ptr(EeGeModPtr::Center).cast::<Ge3DPoint>();
            0
        }
        EeGeRastOp::ModelBoundingRadius => {
            (*ptr(EeGeModPtr::BoundingRadii).cast::<f32>().add(a as usize)).to_bits() as isize
        }
        EeGeRastOp::ModelGraphicsRadius => {
            let frame = ee_ge_mod_get(model(), EeGeModVal::CurrentFrame) as u32 as usize;
            (*ptr(EeGeModPtr::BoundingRadii).cast::<f32>().add(frame)).to_bits() as isize
        }
        EeGeRastOp::ModelGraphicsBox => {
            *(a as *mut GeBoundingBox) = *ptr(EeGeModPtr::GraphicsBoundingBox).cast::<GeBoundingBox>();
            0
        }
        EeGeRastOp::ModelSetClip => {
            ee_ge_mod_set_clip(&mut *model(), a as u32, b != 0);
            0
        }
        EeGeRastOp::ModelInternalTransform => {
            *(b as *mut GeTransformation) =
                *ptr(EeGeModPtr::InternalTransforms).cast::<GeTransformation>().add(a as usize);
            0
        }
        EeGeRastOp::PlacedScale => placed().scale.to_bits() as isize,
        EeGeRastOp::PlacedFrame => placed().frame as isize,
        EeGeRastOp::PlacedModel => placed().model as isize,
        EeGeRastOp::PlacedLocation => {
            *(a as *mut GeTransformation) = placed().location;
            0
        }
        _ => return None,
    })
}

impl EeGeRasterizer {
    /// A host call made by this rasterizer.
    ///
    /// # Safety
    /// The operation's arguments are as `EeGeRastOp` describes.
    unsafe fn op(&self, op: EeGeRastOp, obj: usize, a: isize, b: isize) -> isize {
        if let Some(r) = direct_op(self.owner, op, obj, a, b) {
            return r;
        }
        // the drawing lock's creation and destruction end in ee_base (TSScheduler's one call each; the creation is
        // always kErrorOK): made here (a test's fake host answers them instead)
        if !cfg!(test) {
            use ee_base::ts::{ee_ts_section_free, ee_ts_section_new, EeTsSection};
            match op {
                EeGeRastOp::LockCreate => {
                    *(a as *mut usize) = ee_ts_section_new() as usize;
                    return 0;
                }
                EeGeRastOp::LockDestroy => {
                    ee_ts_section_free(obj as *mut EeTsSection);
                    return 0;
                }
                _ => {}
            }
        }
        (self.host)(self.owner as *mut c_void, op, obj as *mut c_void, a, b)
    }

    /// A float a host call answered as its bits.
    ///
    /// # Safety
    /// As `op`.
    unsafe fn float(&self, op: EeGeRastOp, obj: usize, a: isize) -> f32 {
        f32::from_bits(self.op(op, obj, a, 0) as u32)
    }

    /// `GERasterizer(inName)`: the name, the drawing lock, the white-on-black Arial 9 debug text; not activated,
    /// culling counter-clockwise, screen 1, no ripple.
    ///
    /// # Safety
    /// `host` answers every operation for `owner`; `name` is a C++ `UString`.
    pub unsafe fn create(host: EeGeRastHostFn, owner: usize, name: usize) -> *mut Self {
        let mut r = Box::new(EeGeRasterizer {
            host,
            owner,
            ambient_color: WHITE,
            computed_ambient_color: WHITE,
            screens: Vec::new(),
            debug_font: 0,
            debug_text: 0,
            drawing_access: 0,
            ambient_intensity: 0.0,
            water_ripple: [0.0; 3],
            culling: 0,
            is_poly_area_profiling: false,
            is_activated: false,
            name: 0,
            screen_id: 0,
        });
        r.name = r.op(EeGeRastOp::NameNew, 0, name as isize, 0) as usize;
        let mut lock: usize = 0;
        let result = r.op(EeGeRastOp::LockCreate, 0, std::ptr::from_mut(&mut lock) as isize, 0);
        r.drawing_access = lock;
        r.op(EeGeRastOp::Verify, 0, (result == ERROR_OK) as isize, 41);
        let font = r.op(EeGeRastOp::FontNew, 0, 0, 0) as usize;
        r.debug_font = font;
        let text = r.op(EeGeRastOp::TextNew, 0, font as isize, 0) as usize;
        r.debug_text = text;
        r.op(EeGeRastOp::TextSetAlignment, text, TEXT_ALIGN_LEFT, 0);
        let white = WHITE;
        r.op(EeGeRastOp::TextSetFgColor, text, std::ptr::from_ref(&white) as isize, 0);
        let black = EeGeRastColor { red: 0.0, green: 0.0, blue: 0.0 };
        r.op(EeGeRastOp::TextSetBgColor, text, std::ptr::from_ref(&black) as isize, 0);
        r.op(EeGeRastOp::TextSetFont, text, font as isize, 0);
        r.op(EeGeRastOp::TextSetIsTransparent, text, 0, 0);
        r.op(EeGeRastOp::TextSetLocation, text, 0.0f32.to_bits() as isize, 0.0f32.to_bits() as isize);
        r.is_activated = false;
        r.is_poly_area_profiling = false;
        r.culling = CULL_CCW;
        r.screen_id = 1;
        r.water_ripple = [0.0; 3];
        Box::into_raw(r)
    }

    /// `~GERasterizer()`: the debug font and text and the drawing lock released, then the name. The screen records
    /// are freed without releasing their surfaces (the original's vector freed only its array).
    ///
    /// # Safety
    /// `p` is live; it is freed.
    pub unsafe fn destroy(p: *mut Self) {
        let b = Box::from_raw(p);
        b.op(EeGeRastOp::FontDereference, b.debug_font, 0, 0);
        if b.debug_text != 0 {
            b.op(EeGeRastOp::TextDelete, b.debug_text, 0, 0);
        }
        b.op(EeGeRastOp::LockDestroy, b.drawing_access, 0, 0);
        b.op(EeGeRastOp::NameDelete, b.name, 0, 0);
        for &s in &b.screens {
            drop(Box::from_raw(s));
        }
    }

    /// `Activate()`: the plug-in's `ActivateRasterizer`, then activated (and the active rasterizer) on success.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn activate(p: *mut Self) -> isize {
        let result = (&*p).op(EeGeRastOp::ActivateRasterizer, 0, 0, 0);
        let activated = result == ERROR_OK;
        rs(p).is_activated = activated;
        ACTIVE.store(if activated { rs(p).owner } else { 0 }, Ordering::SeqCst);
        result
    }

    /// `Deactivate()`: every screen's record deleted (releasing its surfaces and texture), no active rasterizer.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn deactivate(p: *mut Self) {
        let screens = std::mem::take(&mut rs(p).screens);
        for s in screens {
            let state = *Box::from_raw(s);
            for (op, obj) in [
                (EeGeRastOp::SurfaceDereference, state.primary_surface),
                (EeGeRastOp::SurfaceDereference, state.secondary_surface),
                (EeGeRastOp::SurfaceDereference, state.render_target),
                (EeGeRastOp::TextureDereference, state.texture),
            ] {
                if !obj.is_null() {
                    (&*p).op(op, obj as usize, 0, 0);
                }
            }
        }
        ACTIVE.store(0, Ordering::SeqCst);
        rs(p).is_activated = false;
    }

    /// The record of screen `screen`, or NULL past the screens.
    fn screen(&self, screen: u32) -> *mut EeGeRastScreen {
        self.screens.get(screen as usize).copied().unwrap_or(std::ptr::null_mut())
    }

    /// A model's camera-space centre: `transform` then the viewport's camera inverse.
    ///
    /// # Safety
    /// `model` is a C++ model.
    unsafe fn camera_center(&self, model: usize, v: &GeViewport, t: &GeTransformation) -> Ge3DPoint {
        let mut center = Ge3DPoint::default();
        self.op(EeGeRastOp::ModelCenter, model, std::ptr::from_mut(&mut center) as isize, 0);
        v.camera_inverse.apply_point(t.apply_point(center))
    }

    /// `GetPixelSize(model, viewport, transformation, scale, orthographic)`: frame 0's radius.
    ///
    /// # Safety
    /// `model` is a C++ model.
    pub unsafe fn pixel_size(
        &self,
        model: usize,
        v: &GeViewport,
        t: &GeTransformation,
        scale: f32,
        orthographic: bool,
    ) -> f32 {
        let camera = self.camera_center(model, v, t);
        let radius = self.float(EeGeRastOp::ModelBoundingRadius, model, 0) * scale;
        pixel_width(v, camera, radius, orthographic)
    }

    /// `GetPixelSize(placed model, viewport, orthographic)`: its location times its frame's internal transform,
    /// scaled about its location, and its frame's radius.
    ///
    /// # Safety
    /// `placed` is a C++ `GEPhysicalModel` with a model.
    pub unsafe fn placed_pixel_size(&self, placed: usize, v: &GeViewport, orthographic: bool) -> f32 {
        let scale = self.float(EeGeRastOp::PlacedScale, placed, 0);
        let frame = self.op(EeGeRastOp::PlacedFrame, placed, 0, 0);
        let model = self.op(EeGeRastOp::PlacedModel, placed, 0, 0) as usize;
        let mut location = GeTransformation::IDENTITY;
        self.op(EeGeRastOp::PlacedLocation, placed, std::ptr::from_mut(&mut location) as isize, 0);
        let mut internal = GeTransformation::IDENTITY;
        self.op(EeGeRastOp::ModelInternalTransform, model, frame, std::ptr::from_mut(&mut internal) as isize);
        let mut t = location.compose(&internal);
        if scale != 1.0 {
            t.scale(scale, scale, scale);
            t.m[0][3] = location.m[0][3];
            t.m[1][3] = location.m[1][3];
            t.m[2][3] = location.m[2][3];
        }
        let camera = self.camera_center(model, v, &t);
        let radius = self.float(EeGeRastOp::ModelBoundingRadius, model, frame) * scale;
        pixel_width(v, camera, radius, orthographic)
    }

    /// `IsOrthographicModelVisible`: the model's box in camera space against the clipping distances and the
    /// orthographic rectangle, plane by plane; each plane crossed is set on the model as a clip plane.
    ///
    /// # Safety
    /// `model` is a C++ model.
    pub unsafe fn orthographic_visible(&self, model: usize, v: &GeViewport, t: &GeTransformation) -> (bool, bool) {
        let front = v.front_clipping_distance;
        let rear = v.rear_clipping_distance;
        let camera = v.camera_inverse.compose(t);
        let mut source = GeBoundingBox::default();
        self.op(EeGeRastOp::ModelGraphicsBox, model, std::ptr::from_mut(&mut source) as isize, 0);
        let b = source.transform(&camera);
        let rect = v.orthographic_rectangle;
        let y_clip = -v.y_clipping_plane;
        let top = rect.top * y_clip;
        let bottom = rect.bottom * y_clip;
        let (lo, hi) = (b.bottom_left_front, b.top_right_back);
        // (low, high, minimum, maximum, the planes at each end) in the original's order: y, x, z
        let tests = [
            (lo.y, hi.y, front, rear, RAST_CLIP_FRONT, RAST_CLIP_REAR),
            (lo.x, hi.x, rect.left, rect.right, RAST_CLIP_LEFT, RAST_CLIP_RIGHT),
            (lo.z, hi.z, bottom, top, RAST_CLIP_BOTTOM, RAST_CLIP_TOP),
        ];
        let mut clipped = false;
        for (low, high, minimum, maximum, min_plane, max_plane) in tests {
            if !(high >= minimum) {
                return (false, clipped);
            }
            let crosses = !(low >= minimum);
            self.op(EeGeRastOp::ModelSetClip, model, min_plane, crosses as isize);
            clipped |= crosses;
            if !(low <= maximum) {
                return (false, clipped);
            }
            let crosses = !(high <= maximum);
            self.op(EeGeRastOp::ModelSetClip, model, max_plane, crosses as isize);
            clipped |= crosses;
        }
        (true, clipped)
    }

    /// `IsPerspectiveModelVisible`: the model's sphere against the clipping distances and the four side planes;
    /// when visible, each plane the sphere crosses is set on the model as a clip plane.
    ///
    /// # Safety
    /// `model` is a C++ model.
    pub unsafe fn perspective_visible(
        &self,
        model: usize,
        scale: f32,
        v: &GeViewport,
        t: &GeTransformation,
    ) -> (bool, bool) {
        let planes = [v.left_plane, v.right_plane, v.top_plane, v.bottom_plane];
        let mut normals = planes.map(|plane| plane.normal);
        let center = self.camera_center(model, v, t);
        let radius = self.float(EeGeRastOp::ModelGraphicsRadius, model, 0) * scale;
        for n in &mut normals {
            *n = scaled(*n, radius);
        }
        if !(center.y + radius >= v.front_clipping_distance) || !(center.y - radius <= v.rear_clipping_distance) {
            return (false, false);
        }
        for (plane, n) in planes.iter().zip(&normals) {
            let point = Ge3DPoint { x: center.x + n.x, y: center.y + n.y, z: center.z + n.z };
            if !plane.is_point_on_or_above(point) {
                return (false, false);
            }
        }
        let mut count = 0u32;
        let mut clip = |plane: isize, crosses: bool| {
            self.op(EeGeRastOp::ModelSetClip, model, plane, crosses as isize);
            count += crosses as u32;
        };
        clip(RAST_CLIP_FRONT, center.y - radius < v.front_clipping_distance);
        clip(RAST_CLIP_REAR, center.y + radius > v.rear_clipping_distance);
        for ((plane, n), id) in
            planes.iter().zip(&normals).zip([RAST_CLIP_LEFT, RAST_CLIP_RIGHT, RAST_CLIP_TOP, RAST_CLIP_BOTTOM])
        {
            let point = Ge3DPoint { x: center.x - n.x, y: center.y - n.y, z: center.z - n.z };
            clip(id, plane.is_point_on_or_below(point));
        }
        (true, count != 0)
    }

    /// `SetAmbientColor` / `SetAmbientIntensity`: the computed colour is the colour times the intensity.
    fn compute_ambient(&mut self) {
        let (c, i) = (self.ambient_color, self.ambient_intensity);
        self.computed_ambient_color = EeGeRastColor { red: c.red * i, green: c.green * i, blue: c.blue * i };
    }
}

/// `GERasterizer(inName)`.
///
/// # Safety
/// `host` answers every operation for `owner`; `name` is a C++ `UString`.
pub unsafe fn ee_ge_rast_new(host: EeGeRastHostFn, owner: *mut c_void, name: *const c_void) -> *mut EeGeRasterizer {
    EeGeRasterizer::create(host, owner as usize, name as usize)
}

/// `GERasterizer(name)` whole: the rasterizer, then the 2D draw list's executor and vertex host set (the game's;
/// `None` leaves the list as it is, as a rasterizer made in a test does).
///
/// # Safety
/// As [`ee_ge_rast_new`].
pub unsafe fn ee_ge_rast_new_drawing(
    host: EeGeRastHostFn,
    owner: *mut c_void,
    name: *const c_void,
    exec: crate::ge::list2d::EeGeDraw2DExecFn,
    vertex_host: crate::ge::list2d::EeGeDraw2DVertexHost,
) -> *mut EeGeRasterizer {
    let p = ee_ge_rast_new(host, owner, name);
    if exec.is_some() || vertex_host.is_some() {
        crate::ge::list2d::ee_ge_draw2d_init(exec, vertex_host);
    }
    p
}

/// `AddValidScreen(inScreen)` (the base's): a record for another screen.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_rast_add_screen(p: *mut EeGeRasterizer, screen: *mut c_void) {
    let record = Box::into_raw(Box::new(EeGeRastScreen::new(screen)));
    rs(p).screens.push(record);
}

/// `CreateFontBitmap(inFont, inScreen)`: a font bitmap (it registers itself).
///
/// # Safety
/// `p` is live; `font` is a C++ font.
pub unsafe fn ee_ge_rast_create_font_bitmap(p: *mut EeGeRasterizer, font: *mut c_void, screen: u32) {
    (&*p).op(EeGeRastOp::FontBitmapNew, 0, font as isize, screen as isize);
}

/// `GetScreenState(inScreen)`: the screen's record (`GERScreenState`'s layout), NULL past the screens.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_rast_screen(p: *mut EeGeRasterizer, screen: u32) -> *mut EeGeRastScreen {
    (&*p).screen(screen)
}

/// A field read (the header's accessors).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_rast_get(p: *mut EeGeRasterizer, field: EeGeRastVal) -> isize {
    let r = rs(p);
    match field {
        EeGeRastVal::AmbientIntensity => r.ambient_intensity.to_bits() as isize,
        EeGeRastVal::Culling => r.culling as isize,
        EeGeRastVal::IsPolyAreaProfiling => r.is_poly_area_profiling as isize,
        EeGeRastVal::IsActivated => r.is_activated as isize,
        EeGeRastVal::Name => r.name as isize,
        EeGeRastVal::ScreenCount => r.screens.len() as isize,
        EeGeRastVal::ScreenId => r.screen_id as isize,
        EeGeRastVal::DrawingAccess => r.drawing_access as isize,
        EeGeRastVal::DebugFont => r.debug_font as isize,
        EeGeRastVal::DebugText => r.debug_text as isize,
    }
}

/// A field write (`SetPolyAreaProfiling`, `SetScreenID`, the base's `SetCulling`); the read-only fields are ignored.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_rast_set(p: *mut EeGeRasterizer, field: EeGeRastVal, value: isize) {
    let r = rs(p);
    match field {
        EeGeRastVal::Culling => r.culling = value as u32,
        EeGeRastVal::IsPolyAreaProfiling => r.is_poly_area_profiling = value != 0,
        EeGeRastVal::ScreenId => r.screen_id = value as u32,
        _ => {}
    }
}

/// `GetAmbientColor()` (`computed` false) or `GetComputedAmbientColor()`: the colour inside the object.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_rast_color(p: *mut EeGeRasterizer, computed: bool) -> *const EeGeRastColor {
    let r = rs(p);
    if computed {
        &r.computed_ambient_color
    } else {
        &r.ambient_color
    }
}

/// `SetAmbientColor(inColor, ...)` (the screen is ignored).
///
/// # Safety
/// `p` is live; `color` is valid.
pub unsafe fn ee_ge_rast_set_ambient_color(p: *mut EeGeRasterizer, color: *const EeGeRastColor) {
    let r = rs(p);
    r.ambient_color = *color;
    r.compute_ambient();
}

/// `GetAmbientIntensity()`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_rast_ambient_intensity(p: *mut EeGeRasterizer) -> f32 {
    rs(p).ambient_intensity
}

/// `SetAmbientIntensity(inIntensity, ...)` (the screen is ignored).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_rast_set_ambient_intensity(p: *mut EeGeRasterizer, intensity: f32) {
    let r = rs(p);
    r.ambient_intensity = intensity;
    r.compute_ambient();
}

/// `SetWaterRippleEffect` (`set`) or `GetWaterRippleEffect`: the three ripple values.
///
/// # Safety
/// `p` is live; `ripple` points at three floats.
pub unsafe fn ee_ge_rast_ripple(p: *mut EeGeRasterizer, ripple: *mut [f32; 3], set: bool) {
    if set {
        rs(p).water_ripple = *ripple;
    } else {
        *ripple = rs(p).water_ripple;
    }
}

/// `SetWaterRippleEffect(r0, r1, r2)`: the three ripple values.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_rast_ripple_values(p: *mut EeGeRasterizer, r0: f32, r1: f32, r2: f32) {
    rs(p).water_ripple = [r0, r1, r2];
}

/// One of the base's render state setters on screen `screen` (floats as their bits).
///
/// # Safety
/// `p` is live; `screen` is one of its screens.
pub unsafe fn ee_ge_rast_screen_set(p: *mut EeGeRasterizer, screen: u32, state: EeGeRastState, value: isize) {
    let s = &mut *(&*p).screen(screen);
    let v = value as u32;
    let f = f32::from_bits(value as u32);
    match state {
        EeGeRastState::AlphaTesting => s.alpha_testing = v,
        EeGeRastState::AlphaTestingCompareState => s.alpha_testing_compare_state = v,
        EeGeRastState::AlphaTestingRefValue => s.alpha_testing_ref_value = f,
        EeGeRastState::AntiAliasing => s.anti_aliasing = v,
        EeGeRastState::ColorKeying => s.color_keying = v,
        EeGeRastState::Dithering => s.dithering = v,
        EeGeRastState::DrawStyle => s.draw_style = v,
        EeGeRastState::FogState => s.fog_state = v,
        EeGeRastState::FogType => s.fog.kind = v,
        EeGeRastState::FogDensity => s.fog.density = f,
        EeGeRastState::Lighting => s.lighting = v,
        EeGeRastState::ProjectionMode => s.projection_mode = v,
        EeGeRastState::Shading => s.shading = v,
        EeGeRastState::ShadingColorSource => s.shading_color_source = v,
        EeGeRastState::Specular => s.specular = v,
        EeGeRastState::WaitForVSync => s.wait_for_vsync = value != 0,
        EeGeRastState::ZBuffer => s.z_buffer = v,
        EeGeRastState::ZCompare => s.z_compare = v,
    }
}

/// `SetBlending(inSource, inDestination, inScreen)`.
///
/// # Safety
/// `p` is live; `screen` is one of its screens.
pub unsafe fn ee_ge_rast_set_blending(p: *mut EeGeRasterizer, screen: u32, source: u32, destination: u32) {
    let s = &mut *(&*p).screen(screen);
    s.blend_source = source;
    s.blend_destination = destination;
}

/// `SetFogColor(inColor, inScreen)`.
///
/// # Safety
/// `p` is live; `screen` is one of its screens; `color` is valid.
pub unsafe fn ee_ge_rast_set_fog_color(p: *mut EeGeRasterizer, screen: u32, color: *const EeGeRastColor) {
    (*(&*p).screen(screen)).fog.color = *color;
}

/// `SetFogRange(inStart, inEnd, inScreen)`: the range and its scale `1 / (end - start)`.
///
/// # Safety
/// `p` is live; `screen` is one of its screens.
pub unsafe fn ee_ge_rast_set_fog_range(p: *mut EeGeRasterizer, screen: u32, start: f32, end: f32) {
    let fog = &mut (*(&*p).screen(screen)).fog;
    fog.start = start;
    fog.end = end;
    fog.scale = 1.0 / (end - start);
}

/// `SetViewport(inViewport, inScreen)`: `GEViewport::operator=`, field by field.
///
/// # Safety
/// `p` is live; `screen` is one of its screens; `viewport` is valid.
pub unsafe fn ee_ge_rast_set_viewport(p: *mut EeGeRasterizer, screen: u32, viewport: *const GeViewport) {
    (*(&*p).screen(screen)).viewport = *viewport;
}

/// `GetPixelSize(inModel, inViewport, inTransformation, inScale, inOrthographic)`.
///
/// # Safety
/// `p` is live; `model` is a C++ model; the pointers are valid.
pub unsafe fn ee_ge_rast_pixel_size(
    p: *mut EeGeRasterizer,
    model: *mut c_void,
    viewport: *const GeViewport,
    transformation: *const GeTransformation,
    scale: f32,
    orthographic: bool,
) -> f32 {
    let (v, t) = (*viewport, *transformation);
    (&*p).pixel_size(model as usize, &v, &t, scale, orthographic)
}

/// `GetPixelSize(inModel, inViewport, inOrthographic)` of a placed model.
///
/// # Safety
/// `p` is live; `placed` is a C++ `GEPhysicalModel` with a model; `viewport` is valid.
pub unsafe fn ee_ge_rast_placed_pixel_size(
    p: *mut EeGeRasterizer,
    placed: *const c_void,
    viewport: *const GeViewport,
    orthographic: bool,
) -> f32 {
    let v = *viewport;
    (&*p).placed_pixel_size(placed as usize, &v, orthographic)
}

/// `IsPerspectiveModelVisible` (`orthographic` false, `scale` used) or `IsOrthographicModelVisible`.
///
/// # Safety
/// `p` is live; `model` is a C++ model; the pointers are valid.
#[allow(clippy::too_many_arguments)]
pub unsafe fn ee_ge_rast_model_visible(
    p: *mut EeGeRasterizer,
    model: *mut c_void,
    scale: f32,
    viewport: *const GeViewport,
    transformation: *const GeTransformation,
    orthographic: bool,
    out_visible: *mut bool,
    out_clipped: *mut bool,
) {
    let (v, t) = (*viewport, *transformation);
    let (visible, clipped) = if orthographic {
        (&*p).orthographic_visible(model as usize, &v, &t)
    } else {
        (&*p).perspective_visible(model as usize, scale, &v, &t)
    };
    *out_visible = visible;
    *out_clipped = clipped;
}

/// `GERasterizer::GetActiveRasterizer()`.
pub fn ee_ge_rast_active() -> *mut c_void {
    ACTIVE.load(Ordering::SeqCst) as *mut c_void
}

/// `GERasterizer::SetActiveRasterizer(inRasterizer)` (the plug-in's activation).
pub fn ee_ge_rast_set_active(rasterizer: *mut c_void) {
    ACTIVE.store(rasterizer as usize, Ordering::SeqCst);
}

/// The rasterizer list (`sRasterizers`): `op` 0 clears it, 1 appends `rasterizer`, 2 answers its length, 3 its
/// entry `index` (NULL past the end).
pub fn ee_ge_rast_list(op: u32, rasterizer: *mut c_void, index: usize) -> *mut c_void {
    let mut list = RASTERIZERS.lock().unwrap_or_else(|e| e.into_inner());
    match op {
        0 => list.clear(),
        1 => list.push(rasterizer as usize),
        2 => return list.len() as *mut c_void,
        _ => return list.get(index).copied().unwrap_or(0) as *mut c_void,
    }
    std::ptr::null_mut()
}

#[cfg(test)]
#[path = "rastobj_tests.rs"]
mod tests;
