//! `GEModel` as a whole Rust object (R4.3, ninth part): a model's transforms, centre, name, shared frames, frame
//! arrays (internal transforms, vertex arrays, tag points, boxes, radii), LOD polygon arrays, materials, texture and
//! tag point names, sub-models and counts, with every method of GEModel.cpp and 'GEModel Load.cpp' (the
//! constructors, the destructor's releases, `AllocateInternalData`, `StoreLoaded`, `LoadTexturesForScreen`, the
//! bounding volumes, normals, transforms and scale removal, the frame setters over the sub-models, `SetSubModel`,
//! `SetTexture`, `SizeOf`, `SortTagPoints`, `Verify`) and the header's accessors.
//!
//! As the managers and GETexture (`manobj.rs`, `texobj.rs`, `texobj_tex.rs`): the C++ `GEModel` stays the type the
//! game, the renderer, the effects and the managers use; its methods are one-line forwarders and its only member is
//! this object. The calls the original made on other objects that cross into C++ (the rasterizer, the vertex and
//! polygon arrays, making and releasing the materials, the texture manager, its manager, its sub-models' releases,
//! making and deleting the `UString`s) are one host operation each (`EeGeModOp`, `GEModel::Host`), in the original's
//! order. Since R4.3 part 17 the rest is read in place (`cppobj.rs`): the materials' Rust objects (`smallobj.rs`) are
//! read and set directly, as are the strings' records (`ee_ustring`), the reference counts taken and a sub-model's
//! object, whose fields are read and written on it; the walks over the
//! sub-models (frames, opacity, textures, sizes, sorting, verification) recurse in Rust as the original's non-virtual
//! calls did. No reference to an object lives across a host call.
//!
//! The arrays the header's accessors return references into (transforms, boxes, tag points, radii) are Rust
//! vectors of the `#[repr(C)]` mirrors (`types.rs`), allocated once; the accessors index them in C++ as the inline
//! accessors indexed the members. The vertex and polygon arrays, the materials and the `UString`s stay C++ objects
//! (`GERasterizer`'s, `GEMaterial`, `new UString[n]`), held by pointer.

use std::ffi::c_void;
use std::ptr;

use crate::ge::cppobj;
use crate::ge::model_ffi::EeGeSharedFrames;
use crate::ge::model_geom;
use crate::ge::model_store::CemModel;
use crate::ge::smallobj::{ee_ge_mat_get, ee_ge_mat_name, ee_ge_mat_set, ee_ge_mat_set_texture, EeGeMat, EeGeMatField};
use crate::geval::viewport::GeViewport;
use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation, GeVector};

/// `kErrorOK`.
const OK: i32 = 0;
/// `kMipFilterPoint` (rust/render/gestate.h).
const MIP_FILTER_POINT: u32 = 1;
/// `SetStage...(mode, -1)`: every stage.
const EVERY_STAGE: isize = -1;
/// The pointers' size in `SizeOf`'s estimate (`sizeof(GEModel*)` and the like).
const POINTER: u32 = std::mem::size_of::<usize>() as u32;

/// The calls a model makes on other objects. `obj` is the object called; `a`..`c` as each says.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeModOp {
    /// `GERasterizer::GetActiveRasterizer()`.
    RasterActive = 1,
    /// `obj->CreateVertexArray(a, b)` (flags, count).
    RasterVertexArray,
    /// `obj->CreatePolygonArray(a)`.
    RasterPolygonArray,
    /// `obj->GetScreenID()`.
    RasterScreenId,
    /// `obj->GetScreen(a)->GetTextureManager()`.
    RasterTextureManager,
    /// `delete (GEVertexArray*)obj`.
    VertexDelete,
    /// `obj->GetPoint(((GE3DPoint*)b)[i], i)` for `i < a`.
    VertexGather,
    /// `obj->GetPoint(*(GE3DPoint*)b, a)`.
    VertexGetPoint,
    /// `obj->SetPoint(*(const GE3DPoint*)b, a)`.
    VertexSetPoint,
    /// `obj->GetNormal(*(GEVector*)b, a)`.
    VertexGetNormal,
    /// `obj->SetNormal(*(const GEVector*)b, a)`.
    VertexSetNormal,
    /// `obj->SetTextureCoordinate(GETextureCoordinate(b[0], b[1]), a)` (`b` two floats).
    VertexSetUv,
    /// `obj->GetSize()`.
    VertexSize,
    /// `obj->SizeOf()`.
    VertexSizeOf,
    /// `delete (GEPolygonArray*)obj`.
    PolygonDelete,
    /// `GetVertexIndex1`, `2` and `3` of each polygon `i < a` into `((uint32_t*)b)[3 i ..]`.
    PolygonGather,
    /// `obj->SetVertexIndex{c}(a, b)` (`c` 1, 2 or 3).
    PolygonSetIndex,
    /// `obj->SizeOf()`.
    PolygonSizeOf,
    /// `new GEMaterial(a, b)` (screens, LODs).
    MaterialNew,
    /// `obj->UReferenceCounter::Dereference()`.
    MaterialDereference,
    /// `obj->SizeOf()`.
    MaterialSizeOf,
    /// `new GEModel((GEModelManager*)obj)`.
    ModelNew,
    /// `obj->UReferenceCounter::Dereference()`.
    ModelBaseDereference,
    /// `((GEModelManager*)obj)->RemoveModel((GEModel*)a)`.
    ManagerRemove,
    /// `new UString`.
    StrNew,
    /// `delete (UString*)obj`.
    StrDelete,
    /// `new UString[a]`.
    StrArrayNew,
    /// `delete[] (UString*)obj`.
    StrArrayDelete,
    /// `((GETextureManager*)obj)->LoadTexture(*(const UString*)a, *(const GETextureDescription*)b)`.
    TexLoad,
    /// `obj->SetStageMinFilterMode(a, b)`.
    TexMinFilter,
    /// `obj->SetStageMagFilterMode(a, b)`.
    TexMagFilter,
    /// `obj->SetStageMipFilterMode(a, b)`.
    TexMipFilter,
}

/// The host: `owner` is the C++ model of the object calling.
pub type EeGeModHostFn =
    unsafe fn(owner: *mut c_void, op: EeGeModOp, obj: *mut c_void, a: isize, b: isize, c: isize) -> isize;

/// A field the header's accessors read (`ee_ge_mod_get`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeModVal {
    /// `mManager`.
    Manager = 1,
    /// `mParentModel`.
    Parent,
    /// `mGraphicsCurrentFrame`.
    CurrentFrame,
    /// `mGraphicsNextFrame`.
    NextFrame,
    /// `mSubModelCount`.
    SubModelCount,
    /// `mFrameCount`.
    FrameCount,
    /// `mMaterialCount`.
    MaterialCount,
    /// `mPolygonCount`.
    PolygonCount,
    /// `mVertexCount`.
    VertexCount,
    /// `mTagPointCount`.
    TagPointCount,
    /// `mLODCount`.
    LodCount,
    /// `mSharedFrames.size()`.
    SharedFrameCount,
}

/// A float the header's accessors read (`ee_ge_mod_getf`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeModFloat {
    /// `mGraphicsScale`.
    GraphicsScale = 1,
    /// `mModelOpacity`.
    Opacity,
    /// `mFractionalFramePosition`.
    FractionalFramePosition,
}

/// An array or member the header's accessors return a pointer to (`ee_ge_mod_ptr`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeModPtr {
    /// `mInternalTransforms` (`GETransformation[frames]`).
    InternalTransforms = 1,
    /// `mSubModels` (`GEModel*[sub-models]`).
    SubModels,
    /// `mPolygonArrays` (`GEPolygonArray*[LODs]`).
    PolygonArrays,
    /// `mVertexArrays` (`GEVertexArray*[frames]`).
    VertexArrays,
    /// `mMaterials` (`GEMaterial*[materials]`).
    Materials,
    /// `mFrameTagPoints` (`GE3DPoint*[frames]`).
    FrameTagPoints,
    /// `mBoundingBoxes` (`GEBoundingBox[frames]`).
    BoundingBoxes,
    /// `mGraphicsBoundingBox` (the current frame's box).
    GraphicsBoundingBox,
    /// `mTagPoints` (the current frame's tag points).
    TagPoints,
    /// `mTextureFilenames` (`UString[materials]`).
    TextureFilenames,
    /// `mTagPointNames` (`UString[tag points]`).
    TagPointNames,
    /// `mBoundingRadii` (`float[frames]`).
    BoundingRadii,
    /// `mName` (`UString`).
    Name,
    /// `mGraphicsPreModelTransform`.
    PreTransform,
    /// `mGraphicsPostModelTransform`.
    PostTransform,
    /// `mGraphicsTransform`.
    GraphicsTransform,
    /// `mCenterPoint`.
    Center,
}

/// A transform a setter writes (`ee_ge_mod_set_transform`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeModXf {
    /// `SetGraphicsPreModelTransform`.
    Pre = 1,
    /// `SetGraphicsPostModelTransform`.
    Post,
    /// `SetInternalTransform(frame, ...)`.
    Internal,
}

/// The model.
pub struct EeGeModel {
    host: EeGeModHostFn,
    /// The C++ model (`this`).
    owner: usize,
    pre: GeTransformation,
    post: GeTransformation,
    graphics: GeTransformation,
    center: Ge3DPoint,
    /// `mName`: a C++ `UString` (made with the object, freed with it).
    name: usize,
    /// `mSharedFrames` (frame -> offset to the frame whose arrays it uses), sorted by frame as the `std::map`.
    shared: Vec<(u32, i32)>,
    internal: Option<Vec<GeTransformation>>,
    manager: usize,
    parent: usize,
    subs: Option<Vec<usize>>,
    polygons: Option<Vec<usize>>,
    vertices: Option<Vec<usize>>,
    materials: Option<Vec<usize>>,
    /// `mFrameTagPoints`: per frame a `tag_len` array this object allocated (a shared frame's is its source's).
    frame_tags: Option<Vec<*mut Ge3DPoint>>,
    /// The tag point arrays' length (the tag point count when they were allocated).
    tag_len: usize,
    boxes: Option<Vec<GeBoundingBox>>,
    /// `mGraphicsBoundingBox`: the current frame's box.
    graphics_box: *mut GeBoundingBox,
    /// `mTagPoints`: the current frame's tag points.
    tags: *mut Ge3DPoint,
    /// `mTextureFilenames` (`new UString[materials]`, NULL before the allocation).
    texture_filenames: usize,
    /// `mTagPointNames` (`new UString[tag points]`, NULL without tag points).
    tag_point_names: usize,
    radii: Option<Vec<f32>>,
    graphics_scale: f32,
    opacity: f32,
    fractional: f32,
    current_frame: u32,
    next_frame: u32,
    sub_count: u32,
    frame_count: u32,
    material_count: u32,
    polygon_count: u32,
    vertex_count: u32,
    tag_count: u32,
    lod_count: u32,
    /// `mClipToPlane` (unset by the original's constructors: false here).
    clip: [bool; 6],
}

/// Every access to an object is one short statement: a host call may come back in and use it.
///
/// # Safety
/// `p` is a live object from `ee_ge_mod_new`.
unsafe fn md<'a>(p: *mut EeGeModel) -> &'a mut EeGeModel {
    // SAFETY: the caller's contract; the reference is not held across a host call
    unsafe { &mut *p }
}

/// A material's Rust object (the C++ `GEMaterial*` the model holds, read in place: `cppobj.rs`).
///
/// # Safety
/// `material` is a live material (never NULL: the original called through it).
unsafe fn mat(material: usize) -> *mut EeGeMat {
    // SAFETY: the caller's contract
    unsafe { cppobj::counted(material) }
}

/// `v[i]` of an optional array (0 or NULL past it or without it: the original read past its arrays).
fn at<T: Copy + Default>(v: &Option<Vec<T>>, i: u32) -> T {
    v.as_ref().and_then(|v| v.get(i as usize).copied()).unwrap_or_default()
}

/// `v[i] = value` where the array has an `i` (the original wrote past its arrays).
fn put<T>(v: &mut Option<Vec<T>>, i: u32, value: T) {
    if let Some(slot) = v.as_mut().and_then(|v| v.get_mut(i as usize)) {
        *slot = value;
    }
}

/// The base of an optional array (NULL without one).
fn base<T>(v: &mut Option<Vec<T>>) -> *mut T {
    v.as_mut().map_or(ptr::null_mut(), |v| v.as_mut_ptr())
}

/// `GEBoundingBox()`: the unit box at the origin.
fn unit_box() -> GeBoundingBox {
    GeBoundingBox::new(Ge3DPoint::default(), Ge3DPoint::new(1.0, 1.0, 1.0))
}

/// The model's calls that are one call of a Rust object: the active rasterizer, its screen id and a screen's texture
/// manager (a `GERasterizer`'s first member is its Rust object) and a texture's stage filters (`cppobj.rs`). Made here rather than through the
/// C++ host (a test's fake host answers them instead).
///
/// # Safety
/// The operation's objects and arguments are as `EeGeModOp` describes.
unsafe fn direct_op(op: EeGeModOp, obj: usize, a: isize, b: isize) -> Option<isize> {
    if cfg!(test) {
        return None;
    }
    use crate::ge::rastobj::{ee_ge_rast_active, ee_ge_rast_get, EeGeRastVal, EeGeRasterizer};
    use crate::ge::texobj_tex::{ee_ge_tex_set_stage, EeGeTexStageField as F, EeGeTexture};
    #[repr(C)]
    struct MatSizeLayout {
        kind: usize,
        count: u32,
        n: usize,
        c: [f32; 3],
        t: *mut c_void,
        s: u32,
        p: [*mut c_void; 2],
        f: [u32; 4],
        o: f32,
    }
    let field = match op {
        // the model's own strings (cppobj.rs `owned`; were the C++ host's news and deletes)
        EeGeModOp::StrNew => return Some(cppobj::owned::str_new() as isize),
        EeGeModOp::StrDelete => {
            // SAFETY: the model's string, from StrNew
            unsafe { cppobj::owned::str_delete(obj) };
            return Some(0);
        }
        EeGeModOp::StrArrayNew => return Some(cppobj::owned::str_array_new(a as usize) as isize),
        EeGeModOp::StrArrayDelete => {
            // SAFETY: the model's string array, from StrArrayNew
            unsafe { cppobj::owned::str_array_delete(obj) };
            return Some(0);
        }
        EeGeModOp::RasterVertexArray => {
            return Some(cppobj::made::vertex_array_make(a as u32, b as u32) as isize);
        }
        EeGeModOp::RasterPolygonArray => return Some(cppobj::made::polygon_array_make(a as u32) as isize),
        EeGeModOp::VertexDelete => {
            // SAFETY: from vertex_array_make
            unsafe { cppobj::made::vertex_array_free(obj as *mut c_void) };
            return Some(0);
        }
        EeGeModOp::PolygonDelete => {
            // SAFETY: from polygon_array_make
            unsafe { cppobj::made::polygon_array_free(obj as *mut c_void) };
            return Some(0);
        }
        EeGeModOp::MaterialNew => return Some(cppobj::made::material_make(a as u32, b as u32) as isize),
        EeGeModOp::MaterialDereference | EeGeModOp::ModelBaseDereference => {
            // SAFETY: live reference-counted object
            unsafe { cppobj::release(obj) };
            return Some(0);
        }
        EeGeModOp::MaterialSizeOf => {
            // SAFETY: live GEMaterial
            return Some(unsafe {
                crate::ge::smallobj::ee_ge_mat_size_of(
                    cppobj::counted(obj),
                    core::mem::size_of::<MatSizeLayout>(),
                    core::mem::size_of::<cppobj::CppUString>(),
                    core::mem::size_of::<*mut c_void>(),
                    core::mem::size_of::<u32>(),
                ) as isize
            });
        }
        EeGeModOp::ModelNew => {
            // SAFETY: live GEModelManager
            return Some(unsafe { cppobj::made::model_make_empty(obj as *mut c_void) as isize });
        }
        EeGeModOp::ManagerRemove => {
            // SAFETY: live GEModelManager and GEModel
            unsafe { crate::ge::manobj::ee_ge_modman_remove(cppobj::plain(obj), a as *mut c_void) };
            return Some(0);
        }
        EeGeModOp::TexLoad => {
            // SAFETY: live GETextureManager, UString and GETextureDescription
            return Some(unsafe {
                crate::ge::texobj::ee_ge_texman_load(
                    cppobj::plain(obj),
                    cppobj::str_text(a as usize),
                    b as *const crate::ge::texobj::EeGeTextureDescription,
                ) as isize
            });
        }
        EeGeModOp::RasterActive => return Some(ee_ge_rast_active() as isize),
        // SAFETY: a live GERasterizer
        EeGeModOp::RasterScreenId => {
            return Some(unsafe { ee_ge_rast_get(cppobj::plain::<EeGeRasterizer>(obj), EeGeRastVal::ScreenId) })
        }
        // `GetScreen(a)->GetTextureManager()`: the screen record's C++ screen, whose first member is its manager
        // (cppobj.rs CppScreen)
        EeGeModOp::RasterTextureManager => {
            // SAFETY: a live GERasterizer with screen `a`
            return Some(unsafe {
                let state = crate::ge::rastobj::ee_ge_rast_screen(cppobj::plain::<EeGeRasterizer>(obj), a as u32);
                (*((*state).screen as *const cppobj::CppScreen)).texture_manager as isize
            });
        }
        EeGeModOp::TexMinFilter => F::MinFilterMode,
        EeGeModOp::TexMagFilter => F::MagFilterMode,
        EeGeModOp::TexMipFilter => F::MipFilterMode,
        _ => return None,
    };
    // SAFETY: a live GETexture
    unsafe { ee_ge_tex_set_stage(cppobj::counted::<EeGeTexture>(obj), field, a as u32) };
    Some(0)
}

impl EeGeModel {
    /// A host call made by model `p`.
    ///
    /// # Safety
    /// `p` is live; the operation's arguments are as `EeGeModOp` describes.
    unsafe fn op(p: *mut Self, op: EeGeModOp, obj: usize, a: isize, b: isize, c: isize) -> isize {
        // SAFETY: the caller's contract
        if let Some(r) = unsafe { Self::array_op(op, obj, a, b, c) } {
            return r;
        }
        // SAFETY: the caller's contract
        if let Some(r) = unsafe { direct_op(op, obj, a, b) } {
            return r;
        }
        // SAFETY: the caller's contract (host and owner are copied out before the call)
        let (host, owner) = unsafe { (md(p).host, md(p).owner) };
        // SAFETY: the host's contract
        unsafe { host(owner as *mut c_void, op, obj as *mut c_void, a, b, c) }
    }

    /// A vertex or polygon array's call (`EeGeModOp::VertexGather` .. `PolygonSizeOf`, but the deletes) on the C++
    /// array's Rust array (`vertarr.rs`), as the C++ class's members make it; None for any other operation or an array
    /// without one (the tests' handles), which the host answers. Every C++ array has one: the store gate's capture
    /// is on them (`vertarr_capture.rs`).
    ///
    /// # Safety
    /// `obj` is the operation's array: a live C++ `GEVertexArray` or `GEPolygonArray` (or a handle of at least
    /// [`cppobj::CppArray`]'s size whose Rust array is NULL); the arguments are as `EeGeModOp` describes.
    #[allow(clippy::unnecessary_cast)] // c_ulong is u64 on LP64
    unsafe fn array_op(op: EeGeModOp, obj: usize, a: isize, b: isize, c: isize) -> Option<isize> {
        use crate::ge::vertarr::{self as va, EeGeVaField as F};
        use EeGeModOp as O;
        let array = matches!(
            op,
            O::VertexGather
                | O::VertexGetPoint
                | O::VertexSetPoint
                | O::VertexGetNormal
                | O::VertexSetNormal
                | O::VertexSetUv
                | O::VertexSize
                | O::VertexSizeOf
                | O::PolygonGather
                | O::PolygonSetIndex
                | O::PolygonSizeOf
        );
        if !array || obj == 0 {
            return None;
        }
        // SAFETY: the caller's contract
        let rust = unsafe { (*(obj as *const cppobj::CppArray)).rust };
        if rust.is_null() {
            return None;
        }
        let (v, pa) = (rust as *mut va::EeGeVertexArray, rust as *mut va::EeGePolygonArray);
        let (index, value) = (a as u32 as u32, b as *mut f32);
        // SAFETY: the caller's contract: `rust` is the array's, `b` the operation's floats or out array
        unsafe {
            match op {
                O::VertexGather => {
                    for i in 0..a as u32 {
                        va::ee_ge_va_get(v, F::Point, i as u32, (b as *mut Ge3DPoint).add(i as usize) as *mut f32);
                    }
                }
                O::VertexGetPoint => va::ee_ge_va_get(v, F::Point, index, value),
                O::VertexSetPoint => va::ee_ge_va_set(v, F::Point, index, value),
                O::VertexGetNormal => va::ee_ge_va_get(v, F::Normal, index, value),
                O::VertexSetNormal => va::ee_ge_va_set(v, F::Normal, index, value),
                O::VertexSetUv => va::ee_ge_va_set(v, F::Uv, index, value),
                O::VertexSize => return Some(va::ee_ge_va_size(v, false) as isize),
                O::VertexSizeOf => return Some(va::ee_ge_va_size(v, true) as isize),
                O::PolygonGather => {
                    for i in 0..a as u32 as u32 {
                        for k in 0..3 {
                            *(b as *mut u32).add(i as usize * 3 + k as usize) = va::ee_ge_pa_index(pa, i, k) as u32;
                        }
                    }
                }
                O::PolygonSetIndex => {
                    let corner = match c {
                        1 => 0,
                        2 => 1,
                        _ => 2,
                    };
                    va::ee_ge_pa_set_index(pa, index, corner, b as u32);
                }
                _ => return Some(va::ee_ge_pa_size(pa, true) as isize),
            }
        }
        Some(0)
    }

    /// The Rust object of model `model` (`p`'s own for `p`'s owner).
    ///
    /// # Safety
    /// `p` is live; `model` a live model.
    unsafe fn obj(p: *mut Self, model: usize) -> *mut Self {
        // SAFETY: the caller's contract
        unsafe {
            if model == md(p).owner {
                return p;
            }
            cppobj::counted(model)
        }
    }

    /// The sub-models' Rust objects (a NULL entry skipped: the original called through it).
    ///
    /// # Safety
    /// `p` is live.
    unsafe fn sub_objects(p: *mut Self, count: u32) -> Vec<*mut Self> {
        let mut out = Vec::new();
        for i in 0..count {
            // SAFETY: the caller's contract
            unsafe {
                let sub = at(&md(p).subs, i);
                if sub != 0 {
                    out.push(Self::obj(p, sub));
                }
            }
        }
        out
    }

    /// `&array[i]` of a C++ `UString` array.
    ///
    /// # Safety
    /// `p` is live; `array` a `UString` array with an `i`.
    unsafe fn str_at(_p: *mut Self, array: usize, i: u32) -> usize {
        cppobj::str_at(array, i as usize)
    }

    /// `*target = UString(bytes)`.
    ///
    /// # Safety
    /// `p` is live; `target` a `UString`.
    unsafe fn str_set(_p: *mut Self, target: usize, bytes: &[u8]) {
        // SAFETY: the caller's contract
        unsafe { cppobj::str_set_bytes(target, bytes) };
    }

    /// A frame's points (`GetPoint` of each of `count`), through the host.
    ///
    /// # Safety
    /// `p` is live; `array` a vertex array or NULL.
    unsafe fn gather_points(p: *mut Self, array: usize, count: u32) -> Vec<Ge3DPoint> {
        let mut points = vec![Ge3DPoint::default(); count as usize];
        if count > 0 && array != 0 {
            // SAFETY: the caller's contract; `points` holds `count`
            unsafe {
                Self::op(p, EeGeModOp::VertexGather, array, count as isize, points.as_mut_ptr() as isize, 0);
            }
        }
        points
    }

    /// A polygon array's vertex indices, three per polygon.
    ///
    /// # Safety
    /// `p` is live; `array` a polygon array or NULL.
    unsafe fn gather_indices(p: *mut Self, array: usize, count: u32) -> Vec<u32> {
        let mut indices = vec![0u32; count as usize * 3];
        if count > 0 && array != 0 {
            // SAFETY: the caller's contract; `indices` holds `3 count`
            unsafe {
                Self::op(p, EeGeModOp::PolygonGather, array, count as isize, indices.as_mut_ptr() as isize, 0);
            }
        }
        indices
    }

    fn fresh(host: EeGeModHostFn, owner: usize, manager: usize) -> Self {
        Self {
            host,
            owner,
            pre: GeTransformation::IDENTITY,
            post: GeTransformation::IDENTITY,
            graphics: GeTransformation::IDENTITY,
            center: Ge3DPoint::default(),
            name: 0,
            shared: Vec::new(),
            internal: None,
            manager,
            parent: 0,
            subs: None,
            polygons: None,
            vertices: None,
            materials: None,
            frame_tags: None,
            tag_len: 0,
            boxes: None,
            graphics_box: ptr::null_mut(),
            tags: ptr::null_mut(),
            texture_filenames: 0,
            tag_point_names: 0,
            radii: None,
            graphics_scale: 1.0,
            opacity: 1.0,
            fractional: 0.0,
            current_frame: 0,
            next_frame: 0,
            sub_count: 0,
            frame_count: 0,
            material_count: 0,
            polygon_count: 0,
            vertex_count: 0,
            tag_count: 0,
            lod_count: 1,
            clip: [false; 6],
        }
    }

    /// `GEModel(manager)`: an empty model with one LOD and no data (the counts and arrays the destructor reads are
    /// zero and NULL, as the port's constructor set them).
    ///
    /// # Safety
    /// `host` serves `owner` from now on.
    pub unsafe fn create(host: EeGeModHostFn, owner: usize, manager: usize) -> *mut Self {
        let p = Box::into_raw(Box::new(Self::fresh(host, owner, manager)));
        // SAFETY: `p` is live
        unsafe {
            let name = Self::op(p, EeGeModOp::StrNew, 0, 0, 0, 0) as usize;
            md(p).name = name;
        }
        p
    }

    /// `GEModel(counts, name, flags, manager)`: a named model with its data allocated (no shared frames).
    ///
    /// # Safety
    /// As `create`; `name` a `UString`.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn create_with_counts(
        host: EeGeModHostFn,
        owner: usize,
        counts: [u32; 6],
        name: usize,
        flags: u32,
        manager: usize,
    ) -> *mut Self {
        // SAFETY: the caller's contract
        unsafe {
            let p = Self::create(host, owner, manager);
            let own = md(p).name;
            cppobj::str_assign(own, name);
            let m = md(p);
            m.polygon_count = counts[0];
            m.vertex_count = counts[1];
            m.material_count = counts[2];
            m.tag_count = counts[3];
            m.frame_count = counts[4];
            m.sub_count = counts[5];
            Self::allocate(p, flags, &[]);
            p
        }
    }

    /// The destructor: the frames' vertex arrays and tag points (a shared frame's once, with its source), the LOD
    /// polygon arrays, the materials' references, the name arrays, the sub-models (`SetSubModel(NULL, i)`), the name;
    /// the object freed.
    ///
    /// # Safety
    /// `p` is live; it is freed.
    pub unsafe fn destroy(p: *mut Self) {
        // SAFETY: the caller's contract
        unsafe {
            let mut i: u32 = 0;
            while i < md(p).frame_count {
                if !Self::is_shared(p, i) {
                    let array = at(&md(p).vertices, i);
                    if array != 0 {
                        Self::op(p, EeGeModOp::VertexDelete, array, 0, 0, 0);
                    }
                    let tags = at(&md(p).frame_tags, i);
                    if !tags.is_null() {
                        let len = md(p).tag_len;
                        drop(Box::from_raw(ptr::slice_from_raw_parts_mut(tags, len)));
                    }
                }
                i += 1;
            }
            i = 0;
            while i < md(p).lod_count && md(p).polygons.is_some() {
                let array = at(&md(p).polygons, i);
                if array != 0 {
                    Self::op(p, EeGeModOp::PolygonDelete, array, 0, 0, 0);
                }
                i += 1;
            }
            let m = md(p);
            m.boxes = None;
            m.graphics_box = ptr::null_mut();
            m.radii = None;
            m.frame_tags = None;
            m.tags = ptr::null_mut();
            m.polygons = None;
            m.vertices = None;
            m.internal = None;
            if md(p).materials.is_some() {
                i = 0;
                while i < md(p).material_count {
                    let material = at(&md(p).materials, i);
                    if material != 0 {
                        Self::op(p, EeGeModOp::MaterialDereference, material, 0, 0, 0);
                    }
                    i += 1;
                }
                md(p).materials = None;
            }
            let names = md(p).texture_filenames;
            if names != 0 {
                Self::op(p, EeGeModOp::StrArrayDelete, names, 0, 0, 0);
                md(p).texture_filenames = 0;
            }
            let names = md(p).tag_point_names;
            if names != 0 {
                Self::op(p, EeGeModOp::StrArrayDelete, names, 0, 0, 0);
                md(p).tag_point_names = 0;
            }
            if md(p).subs.is_some() {
                i = 0;
                while i < md(p).sub_count {
                    Self::set_sub_model(p, 0, i);
                    i += 1;
                }
                md(p).subs = None;
            }
            let name = md(p).name;
            if name != 0 {
                Self::op(p, EeGeModOp::StrDelete, name, 0, 0, 0);
            }
            drop(Box::from_raw(p));
        }
    }

    /// Whether frame `i` is in `mSharedFrames`.
    ///
    /// # Safety
    /// `p` is live.
    unsafe fn is_shared(p: *mut Self, i: u32) -> bool {
        // SAFETY: the caller's contract
        unsafe { Self::shared_offset(p, i).is_some() }
    }

    /// `mSharedFrames.find(i)->second`.
    ///
    /// # Safety
    /// `p` is live.
    unsafe fn shared_offset(p: *mut Self, i: u32) -> Option<i32> {
        // SAFETY: the caller's contract
        let shared = unsafe { &md(p).shared };
        shared.binary_search_by_key(&i, |e| e.0).ok().map(|k| shared[k].1)
    }

    /// `AllocateInternalData`: a vertex array per frame not shared and the LOD 0 polygon array (the active
    /// rasterizer's), the transforms, sub-model slots, boxes, radii and tag point arrays per frame, a shared frame's
    /// arrays taken from the frame at its offset, the materials (one screen more than the rasterizer's id) and the
    /// name arrays. The original's allocation failures (`new` returning NULL) cannot happen: always `kErrorOK`.
    ///
    /// # Safety
    /// `p` is live.
    unsafe fn allocate(p: *mut Self, flags: u32, shared: &[(u32, i32)]) -> i32 {
        // SAFETY: the caller's contract; every host call is a statement of its own
        unsafe {
            md(p).current_frame = 0;
            let rasterizer = Self::op(p, EeGeModOp::RasterActive, 0, 0, 0, 0) as usize;
            let frames = md(p).frame_count;
            let mut sorted = shared.to_vec();
            sorted.sort_by_key(|e| e.0);
            sorted.dedup_by_key(|e| e.0);
            md(p).vertices = Some(vec![0; frames as usize]);
            for i in 0..frames {
                if sorted.binary_search_by_key(&i, |e| e.0).is_err() {
                    let count = md(p).vertex_count;
                    let array = Self::op(p, EeGeModOp::RasterVertexArray, rasterizer, flags as isize, count as isize, 0)
                        as usize;
                    put(&mut md(p).vertices, i, array);
                }
            }
            let lods = md(p).lod_count;
            md(p).polygons = Some(vec![0; lods as usize]);
            let count = md(p).polygon_count;
            let array = Self::op(p, EeGeModOp::RasterPolygonArray, rasterizer, count as isize, 0, 0) as usize;
            put(&mut md(p).polygons, 0, array);
            let m = md(p);
            m.shared = sorted;
            m.internal = Some(vec![GeTransformation::IDENTITY; frames as usize]);
            m.subs = Some(vec![0; m.sub_count as usize]);
            m.boxes = Some(vec![unit_box(); frames as usize]);
            m.graphics_box = base(&mut m.boxes).wrapping_add(m.current_frame as usize);
            m.radii = Some(vec![0.0; frames as usize]);
            m.tag_len = m.tag_count as usize;
            let mut tags = vec![ptr::null_mut::<Ge3DPoint>(); frames as usize];
            if m.tag_count > 0 {
                for (i, slot) in tags.iter_mut().enumerate() {
                    if m.shared.binary_search_by_key(&(i as u32), |e| e.0).is_err() {
                        let points = vec![Ge3DPoint::default(); m.tag_len].into_boxed_slice();
                        *slot = Box::into_raw(points) as *mut Ge3DPoint;
                    }
                }
            }
            m.tags = tags.first().copied().unwrap_or(ptr::null_mut());
            m.frame_tags = Some(tags);
            for k in 0..m.shared.len() {
                let (i, offset) = m.shared[k];
                if i >= frames {
                    continue;
                }
                let source = (offset as u32).wrapping_add(i);
                let array = at(&m.vertices, source);
                put(&mut m.vertices, i, array);
                let points = at(&m.frame_tags, source);
                put(&mut m.frame_tags, i, points);
            }
            md(p).materials = Some(vec![0; md(p).material_count as usize]);
            for i in 0..md(p).material_count {
                let screen = Self::op(p, EeGeModOp::RasterScreenId, rasterizer, 0, 0, 0) as u32;
                let lods = md(p).lod_count;
                let material =
                    Self::op(p, EeGeModOp::MaterialNew, 0, screen.wrapping_add(1) as isize, lods as isize, 0) as usize;
                put(&mut md(p).materials, i, material);
            }
            let count = md(p).material_count;
            let names = Self::op(p, EeGeModOp::StrArrayNew, 0, count as isize, 0, 0) as usize;
            md(p).texture_filenames = names;
            let count = md(p).tag_count;
            let names =
                if count > 0 { Self::op(p, EeGeModOp::StrArrayNew, 0, count as isize, 0, 0) as usize } else { 0 };
            md(p).tag_point_names = names;
            OK
        }
    }

    /// `StoreLoaded`: the arrays allocated from the decoded model's counts, then its name, centre, LOD polygons,
    /// material values and names, tag point names and frames stored where the original's `.cem` chunk readers stored
    /// them, then each decoded sub-model into a new model (its result ignored). A model the reader refused is left as
    /// constructed. Returns the model's result.
    ///
    /// # Safety
    /// `p` is live; `model` a decoded model (immutable for the call).
    pub unsafe fn store_loaded(p: *mut Self, model: &CemModel, shared: &[(u32, i32)]) -> i32 {
        let Some(c) = model.counts else {
            return model.result;
        };
        // SAFETY: the caller's contract; every host call is a statement of its own
        unsafe {
            let m = md(p);
            m.polygon_count = c.polygon as u32;
            m.vertex_count = c.vertex as u32;
            m.tag_count = c.tag_point as u32;
            m.material_count = c.material as u32;
            m.frame_count = c.frame as u32;
            m.sub_count = c.sub_model as u32;
            m.lod_count = c.lod as u32;
            Self::allocate(p, 0, shared);
            if !model.name.is_empty() {
                let name = md(p).name;
                Self::str_set(p, name, &model.name);
            }
            for (k, v) in model.center.iter().take(3).enumerate() {
                let center = &mut md(p).center;
                match k {
                    0 => center.x = *v,
                    1 => center.y = *v,
                    _ => center.z = *v,
                }
            }
            let rasterizer = Self::op(p, EeGeModOp::RasterActive, 0, 0, 0, 0) as usize;
            for i in 0..md(p).lod_count {
                let Some(lod) = model.lods.get(i as usize) else { continue };
                if let Some(count) = lod.created {
                    let array = Self::op(p, EeGeModOp::RasterPolygonArray, rasterizer, count as isize, 0, 0) as usize;
                    put(&mut md(p).polygons, i, array);
                }
                for (k, index) in lod.indices.iter().enumerate() {
                    let array = at(&md(p).polygons, i);
                    if array == 0 {
                        break;
                    }
                    let which = (k % 3 + 1) as isize;
                    Self::op(p, EeGeModOp::PolygonSetIndex, array, (k / 3) as isize, *index as isize, which);
                }
            }
            for i in 0..md(p).material_count {
                let Some(material) = model.materials.get(i as usize) else { continue };
                let target = at(&md(p).materials, i);
                if target == 0 {
                    continue;
                }
                if !material.name.is_empty() {
                    let name = &material.name;
                    cppobj::str_set_bytes(ee_ge_mat_name(mat(target)) as usize, name);
                }
                let lods = md(p).lod_count as usize;
                for (k, value) in material.values.iter().enumerate() {
                    let v = *value as u32 as isize;
                    let (which, lod) = if k == 0 {
                        (0, 0)
                    } else if k <= 2 * lods {
                        (if (k - 1) % 2 == 0 { 1 } else { 2 }, (k - 1) / 2)
                    } else if k == 2 * lods + 1 {
                        (3, 0)
                    } else {
                        (4, 0)
                    };
                    let field = [
                        EeGeMatField::TextureIndex,
                        EeGeMatField::PolygonStart,
                        EeGeMatField::PolygonLength,
                        EeGeMatField::VertexStart,
                        EeGeMatField::VertexLength,
                    ][which];
                    ee_ge_mat_set(mat(target), field, lod as u32, v as u32);
                }
                if !material.texture_filename.is_empty() && md(p).texture_filenames != 0 {
                    let names = md(p).texture_filenames;
                    let slot = Self::str_at(p, names, i);
                    Self::str_set(p, slot, &material.texture_filename);
                }
            }
            for i in 0..md(p).tag_count {
                let Some(name) = model.tag_point_names.get(i as usize) else { continue };
                if !name.is_empty() && md(p).tag_point_names != 0 {
                    let names = md(p).tag_point_names;
                    let slot = Self::str_at(p, names, i);
                    Self::str_set(p, slot, name);
                }
            }
            for i in 0..md(p).frame_count {
                let Some(frame) = model.frames.get(i as usize) else { continue };
                if let Some(radius) = frame.radius {
                    put(&mut md(p).radii, i, radius);
                }
                let target = frame.target as u32;
                let array = at(&md(p).vertices, target);
                for (k, point) in frame.points.iter().enumerate().filter(|_| array != 0) {
                    Self::op(p, EeGeModOp::VertexSetPoint, array, k as isize, point as *const Ge3DPoint as isize, 0);
                }
                for (k, normal) in frame.normals.iter().enumerate().filter(|_| array != 0) {
                    Self::op(p, EeGeModOp::VertexSetNormal, array, k as isize, normal as *const GeVector as isize, 0);
                }
                for (k, uv) in frame.uvs.iter().enumerate().filter(|_| array != 0) {
                    Self::op(p, EeGeModOp::VertexSetUv, array, k as isize, uv.as_ptr() as isize, 0);
                }
                let tags = at(&md(p).frame_tags, target);
                let len = md(p).tag_len;
                for (k, point) in frame.tag_points.iter().enumerate() {
                    if !tags.is_null() && k < len {
                        *tags.add(k) = *point;
                    }
                }
                if let Some(t) = md(p).internal.as_mut().and_then(|v| v.get_mut(i as usize)) {
                    for (k, value) in frame.transform.iter().take(16).enumerate() {
                        t.m[k / 4][k % 4] = *value;
                    }
                }
                if let Some(b) = md(p).boxes.as_mut().and_then(|v| v.get_mut(i as usize)) {
                    for (k, value) in frame.bbox.iter().take(6).enumerate() {
                        match k {
                            0 => b.bottom_left_front.x = *value,
                            1 => b.bottom_left_front.y = *value,
                            2 => b.bottom_left_front.z = *value,
                            3 => b.top_right_back.x = *value,
                            4 => b.top_right_back.y = *value,
                            _ => b.top_right_back.z = *value,
                        }
                    }
                    // GEBoundingBox::Load: the corners as read, the dimensions once both were (no reordering)
                    if frame.bbox.len() == 6 {
                        b.width = b.top_right_back.x - b.bottom_left_front.x;
                        b.height = b.top_right_back.z - b.bottom_left_front.z;
                        b.depth = b.top_right_back.y - b.bottom_left_front.y;
                    }
                }
            }
            for (i, sub) in model.sub_models.iter().enumerate() {
                let manager = md(p).manager;
                let created = Self::op(p, EeGeModOp::ModelNew, manager, 0, 0, 0) as usize;
                put(&mut md(p).subs, i as u32, created);
                let object = Self::obj(p, created);
                md(object).parent = md(p).owner;
                Self::store_loaded(object, sub, shared);
            }
            model.result
        }
    }

    /// `LoadTexturesForScreen`: each material's texture for one screen (none first; then the file's, point MIP
    /// filtering and the min and mag modes 1 on every stage), then the sub-models'.
    ///
    /// # Safety
    /// `p` is live; `description` a `GETextureDescription`.
    pub unsafe fn load_textures(p: *mut Self, description: usize, screen: u32) -> i32 {
        // SAFETY: the caller's contract; every host call is a statement of its own
        unsafe {
            let rasterizer = Self::op(p, EeGeModOp::RasterActive, 0, 0, 0, 0) as usize;
            let manager = Self::op(p, EeGeModOp::RasterTextureManager, rasterizer, screen as isize, 0, 0) as usize;
            let mut i: u32 = 0;
            while i < md(p).material_count {
                let material = at(&md(p).materials, i);
                if material != 0 {
                    ee_ge_mat_set_texture(mat(material), ptr::null_mut(), screen);
                }
                let names = md(p).texture_filenames;
                let name = if names != 0 { Self::str_at(p, names, i) } else { 0 };
                let length = if name != 0 { cppobj::str_length(name) } else { 0 };
                if length > 0 && material != 0 {
                    let texture =
                        Self::op(p, EeGeModOp::TexLoad, manager, name as isize, description as isize, 0) as usize;
                    if texture != 0 {
                        ee_ge_mat_set_texture(mat(material), texture as *mut c_void, screen);
                        Self::op(p, EeGeModOp::TexMinFilter, texture, 1, EVERY_STAGE, 0);
                        Self::op(p, EeGeModOp::TexMagFilter, texture, 1, EVERY_STAGE, 0);
                        Self::op(p, EeGeModOp::TexMipFilter, texture, MIP_FILTER_POINT as isize, EVERY_STAGE, 0);
                    }
                }
                i += 1;
            }
            i = 0;
            while i < md(p).sub_count {
                let sub = at(&md(p).subs, i);
                if sub != 0 {
                    let object = Self::obj(p, sub);
                    Self::load_textures(object, description, screen);
                }
                i += 1;
            }
            OK
        }
    }

    /// `ComputeBoundingBoxes`: each frame's box from its points, then the sub-models'.
    ///
    /// # Safety
    /// `p` is live.
    unsafe fn compute_bounding_boxes(p: *mut Self) {
        // SAFETY: the caller's contract
        unsafe {
            for i in 0..md(p).frame_count {
                let array = at(&md(p).vertices, i);
                let count = md(p).vertex_count;
                let points = Self::gather_points(p, array, count);
                put(&mut md(p).boxes, i, model_geom::frame_box(&points));
            }
            let count = md(p).sub_count;
            for sub in Self::sub_objects(p, count) {
                Self::compute_bounding_boxes(sub);
            }
        }
    }

    /// `ComputeBoundingVolumes`: the boxes, the sub-models' volumes, the centre (the frames' boxes' average) and each
    /// frame's radius about it.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn compute_bounding_volumes(p: *mut Self) {
        // SAFETY: the caller's contract
        unsafe {
            Self::compute_bounding_boxes(p);
            let count = md(p).sub_count;
            for sub in Self::sub_objects(p, count) {
                Self::compute_bounding_volumes(sub);
            }
            let m = md(p);
            let frames = (m.frame_count as usize).min(m.boxes.as_ref().map_or(0, |b| b.len()));
            m.center = model_geom::center(m.boxes.as_ref().map_or(&[][..], |b| &b[..frames]));
            for i in 0..md(p).frame_count {
                let array = at(&md(p).vertices, i);
                let count = md(p).vertex_count;
                let points = Self::gather_points(p, array, count);
                let radius = model_geom::radius(md(p).center, &points);
                put(&mut md(p).radii, i, radius);
            }
        }
    }

    /// `ComputeModelNormals`: each frame's vertex normals from LOD 0's polygons.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn compute_normals(p: *mut Self) {
        // SAFETY: the caller's contract
        unsafe {
            let polygons = at(&md(p).polygons, 0);
            let count = md(p).polygon_count;
            let indices = Self::gather_indices(p, polygons, count);
            for i in 0..md(p).frame_count {
                let array = at(&md(p).vertices, i);
                let count = md(p).vertex_count;
                let points = Self::gather_points(p, array, count);
                if points.is_empty() {
                    continue;
                }
                let normals = model_geom::vertex_normals(&points, &indices);
                for j in 0..md(p).vertex_count {
                    let n = normals.get(j as usize).copied().unwrap_or_default();
                    Self::op(p, EeGeModOp::VertexSetNormal, array, j as isize, &n as *const GeVector as isize, 0);
                }
            }
        }
    }

    /// `Dereference`: one reference dropped while others remain; at the last outside reference (the manager holds
    /// one) the model removes itself from its manager.
    ///
    /// # Safety
    /// `p` is live; it may be freed.
    pub unsafe fn dereference(p: *mut Self) {
        // SAFETY: the caller's contract
        unsafe {
            let owner = md(p).owner;
            let count = cppobj::reference_count(owner);
            if count > 2 {
                Self::op(p, EeGeModOp::ModelBaseDereference, owner, 0, 0, 0);
            } else {
                let manager = md(p).manager;
                if count > 1 {
                    Self::op(p, EeGeModOp::ModelBaseDereference, owner, 0, 0, 0);
                }
                Self::op(p, EeGeModOp::ManagerRemove, manager, owner as isize, 0, 0);
            }
        }
    }

    /// `GetPolygonCount(lod)`: the materials' polygon ranges at `lod`, summed.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn polygon_count_at(p: *mut Self, lod: u32) -> u32 {
        let mut count: u32 = 0;
        // SAFETY: the caller's contract
        unsafe {
            for i in 0..md(p).material_count {
                let material = at(&md(p).materials, i);
                let length = ee_ge_mat_get(mat(material), EeGeMatField::PolygonLength, lod);
                count = count.wrapping_add(length);
            }
        }
        count
    }

    /// `GetPolygonCountOfHierarchy(lod)`: the model's and every sub-model's.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn polygon_count_of_hierarchy(p: *mut Self, lod: u32) -> u32 {
        // SAFETY: the caller's contract
        unsafe {
            let mut count = Self::polygon_count_at(p, lod);
            let subs = md(p).sub_count;
            for sub in Self::sub_objects(p, subs) {
                count = count.wrapping_add(Self::polygon_count_of_hierarchy(sub, lod));
            }
            count
        }
    }

    /// `PrepareTransforms`: the current frame's graphics transform, then the sub-models'.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn prepare_transforms(p: *mut Self) {
        // SAFETY: the caller's contract
        unsafe {
            let subs = md(p).sub_count;
            let m = md(p);
            let internal = at(&m.internal, m.current_frame);
            m.graphics = model_geom::graphics_transform(&internal, &m.pre, &m.post, m.graphics_scale);
            for sub in Self::sub_objects(p, subs) {
                Self::prepare_transforms(sub);
            }
        }
    }

    /// `RemoveModelScale`: the frame's scale baked into its points, normals, tag points, box, radius and (frame 0)
    /// centre, its transform left unscaled; then the sub-models' with the accumulated scale.
    ///
    /// # Safety
    /// `p` is live.
    unsafe fn remove_model_scale(p: *mut Self, frame: u32, parent: &GeTransformation, x: f32, y: f32, z: f32) {
        // SAFETY: the caller's contract; every host call is a statement of its own
        unsafe {
            let subs = md(p).sub_count;
            let internal = at(&md(p).internal, frame);
            let removal = model_geom::scale_removal(&internal, parent, x, y, z);
            let scale = removal.scale;
            let m = md(p);
            if frame == 0 {
                m.center = scale.apply_point(m.center);
            }
            if let Some(r) = m.radii.as_mut().and_then(|v| v.get_mut(frame as usize)) {
                *r *= removal.largest;
            }
            if let Some(b) = m.boxes.as_mut().and_then(|v| v.get_mut(frame as usize)) {
                let t = b.transform(&scale);
                // operator=: the corners, then ComputeDimensions
                *b = GeBoundingBox::new(t.bottom_left_front, t.top_right_back);
            }
            let array = at(&md(p).vertices, frame);
            let count = Self::op(p, EeGeModOp::VertexSize, array, 0, 0, 0) as u32;
            for i in 0..count {
                let mut point = Ge3DPoint::default();
                Self::op(p, EeGeModOp::VertexGetPoint, array, i as isize, &mut point as *mut Ge3DPoint as isize, 0);
                let moved = scale.apply_point(point);
                Self::op(p, EeGeModOp::VertexSetPoint, array, i as isize, &moved as *const Ge3DPoint as isize, 0);
                let mut normal = GeVector::default();
                Self::op(p, EeGeModOp::VertexGetNormal, array, i as isize, &mut normal as *mut GeVector as isize, 0);
                let turned = scale.apply_vector(normal);
                Self::op(p, EeGeModOp::VertexSetNormal, array, i as isize, &turned as *const GeVector as isize, 0);
            }
            let m = md(p);
            let tags = at(&m.frame_tags, frame);
            if !tags.is_null() {
                for i in 0..(m.tag_count as usize).min(m.tag_len) {
                    *tags.add(i) = scale.apply_point(*tags.add(i));
                }
            }
            put(&mut m.internal, frame, removal.unscaled);
            for sub in Self::sub_objects(p, subs) {
                Self::remove_model_scale(sub, frame, &removal.transform, removal.x, removal.y, removal.z);
            }
        }
    }

    /// `RemoveScale`: every frame's scale removed, then frame 0 shown.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn remove_scale(p: *mut Self) {
        // SAFETY: the caller's contract
        unsafe {
            for i in 0..md(p).frame_count {
                Self::remove_model_scale(p, i, &GeTransformation::IDENTITY, 1.0, 1.0, 1.0);
            }
            Self::set_current_frame(p, 0);
        }
    }

    /// `SetFractionalFramePosition`, on the sub-models too.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn set_fractional(p: *mut Self, position: f32) {
        // SAFETY: the caller's contract
        unsafe {
            let subs = md(p).sub_count;
            md(p).fractional = position;
            for sub in Self::sub_objects(p, subs) {
                Self::set_fractional(sub, position);
            }
        }
    }

    /// `SetGraphicsCurrentFrame`: the frame, its tag points and box, on the sub-models too.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn set_current_frame(p: *mut Self, frame: u32) {
        // SAFETY: the caller's contract
        unsafe {
            let subs = md(p).sub_count;
            let m = md(p);
            // a rebuilt model may have fewer frames than the game asks for (a construction frame on a one-frame
            // model): use its last frame instead of indexing past its arrays
            let frame = frame.min(m.frame_count.saturating_sub(1));
            m.current_frame = frame;
            m.tags = at(&m.frame_tags, frame);
            m.graphics_box = base(&mut m.boxes).wrapping_add(frame as usize);
            for sub in Self::sub_objects(p, subs) {
                Self::set_current_frame(sub, frame);
            }
        }
    }

    /// `SetGraphicsNextFrame`, on the sub-models too.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn set_next_frame(p: *mut Self, frame: u32) {
        // SAFETY: the caller's contract
        unsafe {
            let subs = md(p).sub_count;
            md(p).next_frame = frame;
            for sub in Self::sub_objects(p, subs) {
                Self::set_next_frame(sub, frame);
            }
        }
    }

    /// The header's `SetOpacity`, on the sub-models too.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn set_opacity(p: *mut Self, opacity: f32) {
        // SAFETY: the caller's contract
        unsafe {
            md(p).opacity = opacity;
            let subs = md(p).sub_count;
            for sub in Self::sub_objects(p, subs) {
                Self::set_opacity(sub, opacity);
            }
        }
    }

    /// `SetSubModel`: the old sub-model's parent cleared and its reference dropped, the new one referenced and
    /// parented.
    ///
    /// # Safety
    /// `p` is live; `model` a live model or 0.
    pub unsafe fn set_sub_model(p: *mut Self, model: usize, index: u32) {
        // SAFETY: the caller's contract
        unsafe {
            let old = at(&md(p).subs, index);
            if old != 0 {
                md(Self::obj(p, old)).parent = 0;
                Self::op(p, EeGeModOp::ModelBaseDereference, old, 0, 0, 0);
            }
            if model != 0 {
                cppobj::reference(model);
                let owner = md(p).owner;
                md(Self::obj(p, model)).parent = owner;
            }
            put(&mut md(p).subs, index, model);
        }
    }

    /// `SetTexture`: one screen's texture on every material, on the sub-models too.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn set_texture(p: *mut Self, texture: usize, screen: u32) {
        // SAFETY: the caller's contract
        unsafe {
            let subs = md(p).sub_count;
            let materials = md(p).material_count;
            for i in 0..materials {
                let material = at(&md(p).materials, i);
                ee_ge_mat_set_texture(mat(material), texture as *mut c_void, screen);
            }
            for sub in Self::sub_objects(p, subs) {
                Self::set_texture(sub, texture, screen);
            }
        }
    }

    /// `SizeOf`: the original's estimate of the model's and its sub-models' memory, in its terms and order
    /// (`unsigned long`, wrapping).
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn size_of(p: *mut Self) -> u32 {
        // SAFETY: the caller's contract; every host call is a statement of its own
        unsafe {
            let name = md(p).name;
            let name_size = cppobj::str_size_of(name);
            let m = md(p);
            let shared = m.shared.len() as u32;
            let mut size = 0xd8u32 as u32;
            size = size.wrapping_add(name_size);
            size = size.wrapping_add(shared.wrapping_mul(8));
            size = size.wrapping_add(m.frame_count.wrapping_mul(0x40));
            size = size.wrapping_add(m.sub_count.wrapping_mul(POINTER));
            for i in 0..md(p).sub_count {
                let sub = at(&md(p).subs, i);
                if sub != 0 {
                    size = size.wrapping_add(Self::size_of(Self::obj(p, sub)));
                }
            }
            size = size.wrapping_add(md(p).lod_count.wrapping_mul(POINTER)).wrapping_add(4);
            for j in 0..md(p).lod_count {
                let array = at(&md(p).polygons, j);
                if array != 0 {
                    size = size.wrapping_add(Self::op(p, EeGeModOp::PolygonSizeOf, array, 0, 0, 0) as u32);
                }
            }
            let first = at(&md(p).vertices, 0);
            let vertex_size = if first != 0 { Self::op(p, EeGeModOp::VertexSizeOf, first, 0, 0, 0) as u32 } else { 0 };
            let m = md(p);
            let own_frames = m.frame_count.wrapping_sub(shared);
            size = size.wrapping_add(own_frames.wrapping_mul(vertex_size)).wrapping_add(8);
            size = size.wrapping_add(m.material_count.wrapping_mul(POINTER));
            for k in 0..md(p).material_count {
                let material = at(&md(p).materials, k);
                if material != 0 {
                    size = size.wrapping_add(Self::op(p, EeGeModOp::MaterialSizeOf, material, 0, 0, 0) as u32);
                }
            }
            let m = md(p);
            size = size.wrapping_add(own_frames.wrapping_mul(m.tag_count).wrapping_mul(0xc));
            size = size.wrapping_add(m.frame_count.wrapping_mul(0x24 + 4)).wrapping_add(0x14);
            let names = m.texture_filenames;
            if names != 0 {
                for l in 0..md(p).material_count {
                    let name = Self::str_at(p, names, l);
                    size = size.wrapping_add(cppobj::str_size_of(name));
                }
            }
            size = size.wrapping_add(4);
            let names = md(p).tag_point_names;
            if names != 0 {
                for n in 0..md(p).tag_count {
                    let name = Self::str_at(p, names, n);
                    size = size.wrapping_add(cppobj::str_size_of(name));
                }
            }
            size = size.wrapping_add(md(p).frame_count.wrapping_mul(POINTER)).wrapping_add(0x60);
            size
        }
    }

    /// `SortTagPoints`: the tag points ordered by their names' first characters (a selection sort's swaps, the
    /// names and every frame's points), then the sub-models'.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn sort_tag_points(p: *mut Self) {
        // SAFETY: the caller's contract; every host call is a statement of its own
        unsafe {
            let temp = Self::op(p, EeGeModOp::StrNew, 0, 0, 0, 0) as usize;
            let frames = md(p).frame_count;
            let count = md(p).tag_count;
            let names = md(p).tag_point_names;
            let mut first = Vec::with_capacity(count as usize);
            for i in 0..count {
                let name = Self::str_at(p, names, i);
                #[allow(clippy::unnecessary_cast)] // c_char is u8 on some targets
                first.push(*cppobj::str_text(name) as i8);
            }
            let order = model_geom::tag_point_order(&first);
            for i in 0..count {
                let minimum = order[i as usize] as u32;
                if minimum == i {
                    continue;
                }
                let a = Self::str_at(p, names, i);
                let b = Self::str_at(p, names, minimum);
                cppobj::str_assign(temp, a);
                cppobj::str_assign(a, b);
                cppobj::str_assign(b, temp);
                let m = md(p);
                for k in 0..frames {
                    let points = at(&m.frame_tags, k);
                    if !points.is_null() && (i as usize) < m.tag_len && (minimum as usize) < m.tag_len {
                        ptr::swap(points.add(i as usize), points.add(minimum as usize));
                    }
                }
            }
            let subs = md(p).sub_count;
            for sub in Self::sub_objects(p, subs) {
                Self::sort_tag_points(sub);
            }
            Self::op(p, EeGeModOp::StrDelete, temp, 0, 0, 0);
        }
    }

    /// `Verify`: false when a frame's LOD 0 triangle has two equal corners; then the sub-models', to the first
    /// that fails.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn verify(p: *mut Self) -> bool {
        // SAFETY: the caller's contract
        unsafe {
            let materials = md(p).material_count;
            let frames = md(p).frame_count;
            let mut result = true;
            let polygons = at(&md(p).polygons, 0);
            let count = md(p).polygon_count;
            let indices = Self::gather_indices(p, polygons, count);
            let mut ranges = Vec::with_capacity(materials as usize);
            for j in 0..materials {
                let material = at(&md(p).materials, j);
                let m = mat(material);
                let start = ee_ge_mat_get(m, EeGeMatField::PolygonStart, 0) as u32;
                let length = ee_ge_mat_get(m, EeGeMatField::PolygonLength, 0) as u32;
                let vertex = ee_ge_mat_get(m, EeGeMatField::VertexStart, 0) as u32;
                ranges.push([start, length, vertex]);
            }
            for i in 0..frames {
                let array = at(&md(p).vertices, i);
                let count = md(p).vertex_count;
                let points = Self::gather_points(p, array, count);
                if !model_geom::frame_is_sound(&points, &indices, &ranges) {
                    result = false;
                }
            }
            if result {
                let subs = md(p).sub_count;
                for sub in Self::sub_objects(p, subs) {
                    result = Self::verify(sub);
                    if !result {
                        break;
                    }
                }
            }
            result
        }
    }
}

// ---- the C++ forwarders' entry points

/// The physical walks' triangle (`EeGePhysicalModels::triangle`, physical_walk.rs): the three corners of polygon
/// `polygon` of LOD `lod`'s array at frame `frame`'s vertices, each index plus the material's first vertex
/// `vertex_start` (`unsigned long` arithmetic), as `GetVertexArray(frame)->GetPoint(GetPolygonArray(lod)->
/// GetVertexIndex1..3(polygon) + vertex_start)` read them.
///
/// # Safety
/// `model` is a live C++ `GEModel*` with arrays at `frame` and `lod`; `out` holds three points.
#[allow(clippy::unnecessary_cast)] // c_ulong is u64 on LP64
pub unsafe fn ee_ge_mod_triangle(
    model: *const c_void,
    frame: u32,
    lod: u32,
    polygon: u32,
    vertex_start: u32,
    out: *mut Ge3DPoint,
) {
    use crate::ge::vertarr::{ee_ge_pa_index, ee_ge_va_get, EeGePolygonArray, EeGeVaField, EeGeVertexArray};
    // SAFETY: the caller's contract (the model's Rust object; its arrays are C++ arrays over Rust ones)
    unsafe {
        let m = &*cppobj::counted::<EeGeModel>(model as usize);
        let vertices = m.vertices.as_ref().expect("a model's vertex arrays")[frame as usize];
        let polygons = m.polygons.as_ref().expect("a model's polygon arrays")[lod as usize];
        let v = (*(vertices as *const cppobj::CppArray)).rust as *const EeGeVertexArray;
        let p = (*(polygons as *const cppobj::CppArray)).rust as *const EeGePolygonArray;
        for corner in 0..3 {
            let index = ee_ge_pa_index(p, polygon as u32, corner).wrapping_add(vertex_start);
            ee_ge_va_get(v, EeGeVaField::Point, index as u32, out.add(corner as usize) as *mut f32);
        }
    }
}

/// `GEModel(manager)`.
///
/// # Safety
/// `host` serves `owner` until `crate::ge::modobj::EeGeModel::destroy`.
pub unsafe fn ee_ge_mod_new(host: EeGeModHostFn, owner: *mut c_void, manager: *mut c_void) -> *mut EeGeModel {
    // SAFETY: the caller's contract
    unsafe { EeGeModel::create(host, owner as usize, manager as usize) }
}

/// `GEModel(polygons, vertices, materials, tag points, frames, sub-models, name, flags, manager)`.
///
/// # Safety
/// As `ee_ge_mod_new`; `name` a `UString`.
pub unsafe fn ee_ge_mod_new_with_counts(
    host: EeGeModHostFn,
    owner: *mut c_void,
    counts: *const u32,
    name: *const c_void,
    flags: u32,
    manager: *mut c_void,
) -> *mut EeGeModel {
    // SAFETY: the caller's contract (`counts` holds six)
    unsafe {
        let c = std::slice::from_raw_parts(counts, 6);
        let counts = [c[0], c[1], c[2], c[3], c[4], c[5]];
        EeGeModel::create_with_counts(host, owner as usize, counts, name as usize, flags, manager as usize)
    }
}

/// `StoreLoaded(model, shared frames)`.
///
/// # Safety
/// `p` is live; `model` a decoded model; `shared` is NULL or its frames hold its count of entries.
pub unsafe fn ee_ge_mod_store_loaded(
    p: *mut EeGeModel,
    model: *const CemModel,
    shared: *const EeGeSharedFrames,
) -> i32 {
    // SAFETY: the caller's contract
    unsafe {
        let entries: Vec<(u32, i32)> =
            EeGeSharedFrames::entries(shared).iter().map(|e| (e.frame as u32, e.offset as i32)).collect();
        EeGeModel::store_loaded(p, &*model, &entries)
    }
}

/// `ComputeBoundingVolumes`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_compute_bounding_volumes(p: *mut EeGeModel) {
    // SAFETY: the caller's contract
    unsafe { EeGeModel::compute_bounding_volumes(p) }
}

/// `Dereference` (GEModel's own).
///
/// # Safety
/// `p` is live; it may be freed.
pub unsafe fn ee_ge_mod_dereference(p: *mut EeGeModel) {
    // SAFETY: the caller's contract
    unsafe { EeGeModel::dereference(p) }
}

/// `GEPhysicalModel::SetModel` (and its constructor's, assignment's and destructor's model): the old model in
/// `slot` released (`Dereference`), the new one stored and referenced; NULL for none.
///
/// # Safety
/// `slot` is a placed model's model member; the models are NULL or live C++ `GEModel`s.
pub unsafe extern "C" fn ee_ge_pm_set_model(slot: *mut *mut c_void, model: *mut c_void) {
    // SAFETY: the function's contract (the old model may be freed by its release)
    unsafe {
        let old = *slot;
        if !old.is_null() {
            ee_ge_mod_dereference(crate::ge::cppobj::counted::<EeGeModel>(old as usize));
        }
        *slot = model;
        if !model.is_null() {
            crate::ge::cppobj::reference(model as usize);
        }
    }
}

/// A `GEPhysicalModel`'s members (lle/GEPhysicalModel.h, field for field): the location, the model (referenced), the
/// scale and the frame.
#[repr(C)]
pub struct PlacedModel {
    pub location: GeTransformation,
    pub model: *mut c_void,
    pub scale: f32,
    pub frame: u32,
}

/// `GEPhysicalModel::operator=(from)`: the model reference replaced (`SetModel`), then the location and scale, then
/// the frame.
///
/// # Safety
/// `p` and `from` are live `GEPhysicalModel`s.
pub unsafe fn ee_ge_pm_assign(p: *mut c_void, from: *const c_void) {
    let (p, from) = (p as *mut PlacedModel, from as *const PlacedModel);
    // SAFETY: the caller's contract (the old model may be freed by its release: no reference lives across it)
    unsafe {
        ee_ge_pm_set_model(&mut (*p).model, (*from).model);
        (*p).location = (*from).location;
        (*p).scale = (*from).scale;
        (*p).frame = (*from).frame;
    }
}

/// `GEPhysicalModel::Intersects(viewport, orthographic)`: whether the placed model can be visible in the viewport
/// (`physical::model_visible`: its bounding sphere against the planes, or its box against the orthographic rectangle),
/// at its frame's internal transform, bounding radius and box.
///
/// # Safety
/// `p` is a live `GEPhysicalModel` with a model; `viewport` is valid.
pub unsafe fn ee_ge_pm_visible(p: *const c_void, viewport: *const GeViewport, orthographic: bool) -> bool {
    // SAFETY: the caller's contract (the model is a live GEModel: its Rust object, cppobj.rs)
    unsafe {
        let p = &*(p as *const PlacedModel);
        let m = &*cppobj::counted::<EeGeModel>(p.model as usize);
        let (internal, boxes, radii) = (m.internal.as_ref(), m.boxes.as_ref(), m.radii.as_ref());
        let (internal, boxes, radii) = (internal.expect("frames"), boxes.expect("frames"), radii.expect("frames"));
        if internal.is_empty() || boxes.is_empty() || radii.is_empty() {
            return false;
        }
        // a rebuilt model may have fewer frames than the game asks for (a construction frame on a one-frame
        // model): use its last frame instead of indexing past the arrays
        let f = (p.frame as usize).min(internal.len() - 1).min(boxes.len() - 1).min(radii.len() - 1);
        crate::ge::physical::model_visible(
            &p.location,
            p.scale,
            &internal[f],
            m.center,
            radii[f],
            &boxes[f],
            &*viewport,
            orthographic,
        )
    }
}

/// `PrepareTransforms`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_prepare_transforms(p: *mut EeGeModel) {
    // SAFETY: the caller's contract
    unsafe { EeGeModel::prepare_transforms(p) }
}

/// `SetGraphicsCurrentFrame`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_set_current_frame(p: *mut EeGeModel, frame: u32) {
    // SAFETY: the caller's contract
    unsafe { EeGeModel::set_current_frame(p, frame) }
}

/// `SetSubModel(model, index)`.
///
/// # Safety
/// `p` is live; `model` a live model or NULL.
pub unsafe fn ee_ge_mod_set_sub_model(p: *mut EeGeModel, model: *mut c_void, index: u32) {
    // SAFETY: the caller's contract
    unsafe { EeGeModel::set_sub_model(p, model as usize, index) }
}

/// `SetTexture(texture, screen)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_set_texture(p: *mut EeGeModel, texture: *mut c_void, screen: u32) {
    // SAFETY: the caller's contract
    unsafe { EeGeModel::set_texture(p, texture as usize, screen) }
}

/// A field of the header's accessors.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_get(p: *mut EeGeModel, field: EeGeModVal) -> isize {
    // SAFETY: the caller's contract
    let m = unsafe { md(p) };
    (match field {
        EeGeModVal::Manager => m.manager,
        EeGeModVal::Parent => m.parent,
        EeGeModVal::CurrentFrame => m.current_frame as usize,
        EeGeModVal::NextFrame => m.next_frame as usize,
        EeGeModVal::SubModelCount => m.sub_count as usize,
        EeGeModVal::FrameCount => m.frame_count as usize,
        EeGeModVal::MaterialCount => m.material_count as usize,
        EeGeModVal::PolygonCount => m.polygon_count as usize,
        EeGeModVal::VertexCount => m.vertex_count as usize,
        EeGeModVal::TagPointCount => m.tag_count as usize,
        EeGeModVal::LodCount => m.lod_count as usize,
        EeGeModVal::SharedFrameCount => m.shared.len(),
    }) as isize
}

/// A float of the header's accessors.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_getf(p: *mut EeGeModel, field: EeGeModFloat) -> f32 {
    // SAFETY: the caller's contract
    let m = unsafe { md(p) };
    match field {
        EeGeModFloat::GraphicsScale => m.graphics_scale,
        EeGeModFloat::Opacity => m.opacity,
        EeGeModFloat::FractionalFramePosition => m.fractional,
    }
}

/// `SetGraphicsScale`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_set_graphics_scale(p: *mut EeGeModel, scale: f32) {
    // SAFETY: the caller's contract
    unsafe { md(p).graphics_scale = scale };
}

/// A pointer the header's accessors return or index (NULL for an array not allocated).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_ptr(p: *mut EeGeModel, field: EeGeModPtr) -> *mut c_void {
    // SAFETY: the caller's contract
    let m = unsafe { md(p) };
    match field {
        EeGeModPtr::InternalTransforms => base(&mut m.internal).cast(),
        EeGeModPtr::SubModels => base(&mut m.subs).cast(),
        EeGeModPtr::PolygonArrays => base(&mut m.polygons).cast(),
        EeGeModPtr::VertexArrays => base(&mut m.vertices).cast(),
        EeGeModPtr::Materials => base(&mut m.materials).cast(),
        EeGeModPtr::FrameTagPoints => base(&mut m.frame_tags).cast(),
        EeGeModPtr::BoundingBoxes => base(&mut m.boxes).cast(),
        EeGeModPtr::GraphicsBoundingBox => m.graphics_box.cast(),
        EeGeModPtr::TagPoints => m.tags.cast(),
        EeGeModPtr::TextureFilenames => m.texture_filenames as *mut c_void,
        EeGeModPtr::TagPointNames => m.tag_point_names as *mut c_void,
        EeGeModPtr::BoundingRadii => base(&mut m.radii).cast(),
        EeGeModPtr::Name => m.name as *mut c_void,
        EeGeModPtr::PreTransform => (&mut m.pre as *mut GeTransformation).cast(),
        EeGeModPtr::PostTransform => (&mut m.post as *mut GeTransformation).cast(),
        EeGeModPtr::GraphicsTransform => (&mut m.graphics as *mut GeTransformation).cast(),
        EeGeModPtr::Center => (&mut m.center as *mut Ge3DPoint).cast(),
    }
}

/// `mSharedFrames`' entry `index` in frame order.
///
/// # Safety
/// `p` is live; the outputs are valid for writes.
pub unsafe fn ee_ge_mod_shared_frame(p: *mut EeGeModel, index: u32, frame: *mut u32, offset: *mut i32) {
    // SAFETY: the caller's contract
    unsafe {
        let (f, o) = md(p).shared.get(index as usize).copied().unwrap_or((0, 0));
        *frame = f;
        *offset = o;
    }
}

/// `GetClipToPlane(plane)` (false past the six planes).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_clip(p: *mut EeGeModel, plane: u32) -> bool {
    // SAFETY: the caller's contract
    unsafe { md(p).clip.get(plane as usize).copied().unwrap_or(false) }
}

/// `SetClipToPlane(plane, clip)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_set_clip(p: *mut EeGeModel, plane: u32, clip: bool) {
    // SAFETY: the caller's contract
    if let Some(slot) = unsafe { md(p).clip.get_mut(plane as usize) } {
        *slot = clip;
    }
}

/// `SetGraphicsPreModelTransform`, `SetGraphicsPostModelTransform` or `SetInternalTransform(frame, ...)`.
///
/// # Safety
/// `p` is live; `t` a transform.
pub unsafe fn ee_ge_mod_set_transform(p: *mut EeGeModel, which: EeGeModXf, frame: u32, t: *const GeTransformation) {
    // SAFETY: the caller's contract
    unsafe {
        let t = *t;
        let m = md(p);
        match which {
            EeGeModXf::Pre => m.pre = t,
            EeGeModXf::Post => m.post = t,
            EeGeModXf::Internal => put(&mut m.internal, frame, t),
        }
    }
}

/// `SetTagPoint(index, point)` (`frame` -1: the current frame's) or `SetTagPoint(frame, index, point)`.
///
/// # Safety
/// `p` is live; `point` a point.
pub unsafe fn ee_ge_mod_set_tag_point(p: *mut EeGeModel, frame: i32, index: u32, point: *const Ge3DPoint) {
    // SAFETY: the caller's contract
    unsafe {
        let m = md(p);
        let tags = if frame < 0 { m.tags } else { at(&m.frame_tags, frame as u32) };
        if !tags.is_null() && (index as usize) < m.tag_len {
            *tags.add(index as usize) = *point;
        }
    }
}

#[cfg(test)]
#[path = "modobj_tests.rs"]
mod tests;
