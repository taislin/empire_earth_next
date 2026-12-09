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
//! vectors of the C-layout mirrors (`types.rs`), allocated once; the accessors index them in C++ as the inline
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

struct CachedMeshKey {
    va0_handle: usize,
    va0_rev: u64,
    pa0_handle: usize,
    pa0_rev: u64,
    center: [u32; 3],
    lod_count: u32,
    material_count: u32,
    key: crate::renderer::models::MeshKey,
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
    /// Generational handle in `World::collision` (NULL for procedural / unloaded models).
    collision_id: ee_sim::geom::collision::CollisionModelId,
    /// Generational handle in `Renderer::model_store` for static (glTF/CEM) models (`None` until registered).
    render_model_id: Option<crate::renderer::model_store::ModelId>,
    /// Separate generational handle in `Renderer::model_store` for dynamic/procedural/effect draws, so drawing a
    /// static model through `RecordTarget::Effects` never overwrites its static `render_model_id`.
    dynamic_render_model_id: Option<crate::renderer::model_store::ModelId>,
    /// `true` once a root model has been populated by `store_loaded` (glTF/CEM load). Allows lazy static
    /// registration on first draw when `store_loaded` ran before DirectDraw/device initialization, without allocating
    /// renderer meshes in headless `ee-sim`.
    static_loaded: bool,
    /// Cached `MeshKey` tagged with the frame-0 vertex array and LOD-0 polygon array write revisions so steady
    /// dynamic/Effects/`draw_model_with_state` frames reuse the key in O(1) without re-hashing every vertex.
    cached_mesh_key: Option<CachedMeshKey>,
    /// What the draws set on this model as a root (R4.5b step 1): the per-frame transforms, scale, opacity, frames
    /// and fraction of it and of its sub-models (sparse `NodeOverride`s), kept until set again as the original's
    /// fields were. The raster table's setters write it ([`Self::with_root_draw`]); the draw reads it whole.
    draw: crate::renderer::model_store::ModelDrawState,
    #[cfg(test)]
    mesh_key_computes: u32,
}

/// Every access to an object is one short statement: a host call may come back in and use it.
///
/// # Safety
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
            cppobj::owned::str_delete(obj);
            return Some(0);
        }
        EeGeModOp::StrArrayNew => return Some(cppobj::owned::str_array_new(a as usize) as isize),
        EeGeModOp::StrArrayDelete => {
            cppobj::owned::str_array_delete(obj);
            return Some(0);
        }
        EeGeModOp::RasterVertexArray => {
            return Some(cppobj::made::vertex_array_make(a as u32, b as u32) as isize);
        }
        EeGeModOp::RasterPolygonArray => return Some(cppobj::made::polygon_array_make(a as u32) as isize),
        EeGeModOp::VertexDelete => {
            cppobj::made::vertex_array_free(obj as *mut c_void);
            return Some(0);
        }
        EeGeModOp::PolygonDelete => {
            cppobj::made::polygon_array_free(obj as *mut c_void);
            return Some(0);
        }
        EeGeModOp::MaterialNew => return Some(cppobj::made::material_make(a as u32, b as u32) as isize),
        EeGeModOp::MaterialDereference | EeGeModOp::ModelBaseDereference => {
            cppobj::release(obj);
            return Some(0);
        }
        EeGeModOp::MaterialSizeOf => {
            return Some(crate::ge::smallobj::ee_ge_mat_size_of(
                cppobj::counted(obj),
                core::mem::size_of::<MatSizeLayout>(),
                core::mem::size_of::<cppobj::CppUString>(),
                core::mem::size_of::<*mut c_void>(),
                core::mem::size_of::<u32>(),
            ) as isize);
        }
        EeGeModOp::ModelNew => {
            return Some(cppobj::made::model_make_empty(obj as *mut c_void) as isize);
        }
        EeGeModOp::ManagerRemove => {
            crate::ge::manobj::ee_ge_modman_remove(cppobj::plain(obj), a as *mut c_void);
            return Some(0);
        }
        EeGeModOp::TexLoad => {
            return Some(crate::ge::texobj::ee_ge_texman_load(
                cppobj::plain(obj),
                cppobj::str_text(a as usize),
                b as *const crate::ge::texobj::EeGeTextureDescription,
            ) as isize);
        }
        EeGeModOp::RasterActive => return Some(ee_ge_rast_active() as isize),
        EeGeModOp::RasterScreenId => {
            return Some(ee_ge_rast_get(cppobj::plain::<EeGeRasterizer>(obj), EeGeRastVal::ScreenId))
        }
        // `GetScreen(a)->GetTextureManager()`: the screen record's C++ screen, whose first member is its manager
        // (cppobj.rs CppScreen)
        EeGeModOp::RasterTextureManager => {
            let state = crate::ge::rastobj::ee_ge_rast_screen(cppobj::plain::<EeGeRasterizer>(obj), a as u32);
            return Some((*((*state).screen as *const cppobj::CppScreen)).texture_manager as isize);
        }
        EeGeModOp::TexMinFilter => F::MinFilterMode,
        EeGeModOp::TexMagFilter => F::MagFilterMode,
        EeGeModOp::TexMipFilter => F::MipFilterMode,
        _ => return None,
    };
    ee_ge_tex_set_stage(cppobj::counted::<EeGeTexture>(obj), field, a as u32);
    Some(0)
}

impl EeGeModel {
    /// A host call made by this model.
    ///
    /// # Safety
    /// The operation's arguments are as `EeGeModOp` describes.
    unsafe fn op(&self, op: EeGeModOp, obj: usize, a: isize, b: isize, c: isize) -> isize {
        if let Some(r) = Self::array_op(op, obj, a, b, c) {
            return r;
        }
        if let Some(r) = direct_op(op, obj, a, b) {
            return r;
        }
        (self.host)(self.owner as *mut c_void, op, obj as *mut c_void, a, b, c)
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
        let rust = (*(obj as *const cppobj::CppArray)).rust;
        if rust.is_null() {
            return None;
        }
        let (v, pa) = (rust.cast::<va::EeGeVertexArray>(), rust.cast::<va::EeGePolygonArray>());
        let (index, value) = (a as u32, b as *mut f32);
        match op {
            O::VertexGather => {
                let v = &*v;
                for i in 0..a as u32 {
                    let mut p = [0.0f32; 3];
                    va::ee_ge_va_get(v, F::Point, i, &mut p);
                    *(b as *mut Ge3DPoint).add(i as usize) = Ge3DPoint { x: p[0], y: p[1], z: p[2] };
                }
            }
            O::VertexGetPoint => va::ee_ge_va_get(&*v, F::Point, index, std::slice::from_raw_parts_mut(value, 3)),
            O::VertexSetPoint => va::ee_ge_va_set(&mut *v, F::Point, index, std::slice::from_raw_parts(value, 3)),
            O::VertexGetNormal => va::ee_ge_va_get(&*v, F::Normal, index, std::slice::from_raw_parts_mut(value, 3)),
            O::VertexSetNormal => va::ee_ge_va_set(&mut *v, F::Normal, index, std::slice::from_raw_parts(value, 3)),
            O::VertexSetUv => va::ee_ge_va_set(&mut *v, F::Uv, index, std::slice::from_raw_parts(value, 2)),
            O::VertexSize => return Some(va::ee_ge_va_size(&*v, false) as isize),
            O::VertexSizeOf => return Some(va::ee_ge_va_size(&*v, true) as isize),
            O::PolygonGather => {
                let pa = &*pa;
                for i in 0..a as u32 {
                    for k in 0..3u32 {
                        *(b as *mut u32).add(i as usize * 3 + k as usize) = va::ee_ge_pa_index(pa, i, k);
                    }
                }
            }
            O::PolygonSetIndex => {
                let corner = match c {
                    1 => 0,
                    2 => 1,
                    _ => 2,
                };
                va::ee_ge_pa_set_index(&mut *pa, index, corner, b as u32);
            }
            _ => return Some(va::ee_ge_pa_size(&*pa, true) as isize),
        }
        Some(0)
    }

    /// The Rust object of model `model` (`self` for `self.owner`).
    ///
    /// # Safety
    /// `model` is a live model.
    unsafe fn obj(&self, model: usize) -> *mut Self {
        if model == self.owner {
            return ptr::from_ref(self).cast_mut();
        }
        cppobj::counted(model)
    }

    /// The sub-models' Rust objects (a NULL entry skipped: the original called through it).
    ///
    /// # Safety
    /// Every non-zero entry in `self.subs` is a live model.
    unsafe fn sub_objects(&self, count: u32) -> Vec<*mut Self> {
        let mut out = Vec::new();
        for i in 0..count {
            let sub = at(&self.subs, i);
            if sub != 0 {
                out.push(self.obj(sub));
            }
        }
        out
    }

    /// A frame's points (`GetPoint` of each of `count`), through the host.
    ///
    /// # Safety
    /// `array` is a vertex array or NULL.
    unsafe fn gather_points(&self, array: usize, count: u32) -> Vec<Ge3DPoint> {
        let mut points = vec![Ge3DPoint::default(); count as usize];
        if count > 0 && array != 0 {
            self.op(EeGeModOp::VertexGather, array, count as isize, points.as_mut_ptr() as isize, 0);
        }
        points
    }

    /// A polygon array's vertex indices, three per polygon.
    ///
    /// # Safety
    /// `array` is a polygon array or NULL.
    unsafe fn gather_indices(&self, array: usize, count: u32) -> Vec<u32> {
        let mut indices = vec![0u32; count as usize * 3];
        if count > 0 && array != 0 {
            self.op(EeGeModOp::PolygonGather, array, count as isize, indices.as_mut_ptr() as isize, 0);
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
            collision_id: ee_sim::geom::collision::CollisionModelId::NULL,
            render_model_id: None,
            dynamic_render_model_id: None,
            static_loaded: false,
            cached_mesh_key: None,
            draw: crate::renderer::model_store::ModelDrawState::default(),
            #[cfg(test)]
            mesh_key_computes: 0,
        }
    }

    /// `GEModel(manager)`: an empty model with one LOD and no data (the counts and arrays the destructor reads are
    /// zero and NULL, as the port's constructor set them).
    ///
    /// # Safety
    /// `host` serves `owner` from now on.
    pub unsafe fn create(host: EeGeModHostFn, owner: usize, manager: usize) -> *mut Self {
        let mut m = Box::new(Self::fresh(host, owner, manager));
        m.name = m.op(EeGeModOp::StrNew, 0, 0, 0, 0) as usize;
        Box::into_raw(m)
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
        let p = Self::create(host, owner, manager);
        let m = &mut *p;
        cppobj::str_assign(m.name, name);
        m.polygon_count = counts[0];
        m.vertex_count = counts[1];
        m.material_count = counts[2];
        m.tag_count = counts[3];
        m.frame_count = counts[4];
        m.sub_count = counts[5];
        m.allocate(flags, &[]);
        p
    }

    /// The destructor: the frames' vertex arrays and tag points (a shared frame's once, with its source), the LOD
    /// polygon arrays, the materials' references, the name arrays, the sub-models (`SetSubModel(NULL, i)`), the name;
    /// the object freed.
    ///
    /// # Safety
    /// `p` is live; it is freed.
    pub unsafe fn destroy(p: *mut Self) {
        let mut m = Box::from_raw(p);
        if !m.collision_id.is_null() {
            let cid = m.collision_id;
            ee_sim::world::game_hooks::with_world_mut(|w| {
                w.collision_mut().remove(cid);
            });
            m.collision_id = ee_sim::geom::collision::CollisionModelId::NULL;
        }
        // Unconditionally clear both model handles before unregistering. Use `with_initialized_renderer` rather than
        // `with_active_renderer` so destroying a model after DirectDraw teardown (mode switch / shutdown) still removes
        // its `ModelId` from `ModelStore` without leaking, while headless `ee-sim` (where GX is never initialized)
        // remains a no-op.
        {
            let static_id = m.render_model_id.take();
            let dyn_id = m.dynamic_render_model_id.take();
            if static_id.is_some() || dyn_id.is_some() {
                with_initialized_renderer(|r| {
                    if let Some(id) = static_id {
                        r.unregister_model(id);
                    }
                    if let Some(id) = dyn_id {
                        r.unregister_model(id);
                    }
                });
            }
        }
        for i in 0..m.frame_count {
            if !m.is_shared(i) {
                let array = at(&m.vertices, i);
                if array != 0 {
                    m.op(EeGeModOp::VertexDelete, array, 0, 0, 0);
                }
                let tags = at(&m.frame_tags, i);
                if !tags.is_null() {
                    let len = m.tag_len;
                    drop(Box::from_raw(ptr::slice_from_raw_parts_mut(tags, len)));
                }
            }
        }
        if m.polygons.is_some() {
            for i in 0..m.lod_count {
                let array = at(&m.polygons, i);
                if array != 0 {
                    m.op(EeGeModOp::PolygonDelete, array, 0, 0, 0);
                }
            }
        }
        m.boxes = None;
        m.graphics_box = ptr::null_mut();
        m.radii = None;
        m.frame_tags = None;
        m.tags = ptr::null_mut();
        m.polygons = None;
        m.vertices = None;
        m.internal = None;
        if m.materials.is_some() {
            for i in 0..m.material_count {
                let material = at(&m.materials, i);
                if material != 0 {
                    m.op(EeGeModOp::MaterialDereference, material, 0, 0, 0);
                }
            }
            m.materials = None;
        }
        let names = m.texture_filenames;
        if names != 0 {
            m.op(EeGeModOp::StrArrayDelete, names, 0, 0, 0);
            m.texture_filenames = 0;
        }
        let names = m.tag_point_names;
        if names != 0 {
            m.op(EeGeModOp::StrArrayDelete, names, 0, 0, 0);
            m.tag_point_names = 0;
        }
        if m.subs.is_some() {
            for i in 0..m.sub_count {
                m.set_sub_model(0, i);
            }
            m.subs = None;
        }
        let name = m.name;
        if name != 0 {
            m.op(EeGeModOp::StrDelete, name, 0, 0, 0);
        }
    }

    /// Whether frame `i` is in `mSharedFrames`.
    fn is_shared(&self, i: u32) -> bool {
        self.shared_offset(i).is_some()
    }

    /// `mSharedFrames.find(i)->second`.
    fn shared_offset(&self, i: u32) -> Option<i32> {
        self.shared.binary_search_by_key(&i, |e| e.0).ok().map(|k| self.shared[k].1)
    }

    /// `AllocateInternalData`: a vertex array per frame not shared and the LOD 0 polygon array (the active
    /// rasterizer's), the transforms, sub-model slots, boxes, radii and tag point arrays per frame, a shared frame's
    /// arrays taken from the frame at its offset, the materials (one screen more than the rasterizer's id) and the
    /// name arrays. The original's allocation failures (`new` returning NULL) cannot happen: always `kErrorOK`.
    ///
    /// # Safety
    /// The model's host is live.
    unsafe fn allocate(&mut self, flags: u32, shared: &[(u32, i32)]) -> i32 {
        self.invalidate_mesh_key();
        self.current_frame = 0;
        let rasterizer = self.op(EeGeModOp::RasterActive, 0, 0, 0, 0) as usize;
        let frames = self.frame_count;
        let mut sorted = shared.to_vec();
        sorted.sort_by_key(|e| e.0);
        sorted.dedup_by_key(|e| e.0);
        self.vertices = Some(vec![0; frames as usize]);
        for i in 0..frames {
            if sorted.binary_search_by_key(&i, |e| e.0).is_err() {
                let count = self.vertex_count;
                let array =
                    self.op(EeGeModOp::RasterVertexArray, rasterizer, flags as isize, count as isize, 0) as usize;
                put(&mut self.vertices, i, array);
            }
        }
        let lods = self.lod_count;
        self.polygons = Some(vec![0; lods as usize]);
        let count = self.polygon_count;
        let array = self.op(EeGeModOp::RasterPolygonArray, rasterizer, count as isize, 0, 0) as usize;
        put(&mut self.polygons, 0, array);
        self.shared = sorted;
        self.internal = Some(vec![GeTransformation::IDENTITY; frames as usize]);
        self.subs = Some(vec![0; self.sub_count as usize]);
        self.boxes = Some(vec![unit_box(); frames as usize]);
        self.graphics_box = base(&mut self.boxes).wrapping_add(self.current_frame as usize);
        self.radii = Some(vec![0.0; frames as usize]);
        self.tag_len = self.tag_count as usize;
        let mut tags = vec![ptr::null_mut::<Ge3DPoint>(); frames as usize];
        if self.tag_count > 0 {
            for (i, slot) in tags.iter_mut().enumerate() {
                if self.shared.binary_search_by_key(&(i as u32), |e| e.0).is_err() {
                    let points = vec![Ge3DPoint::default(); self.tag_len].into_boxed_slice();
                    *slot = Box::into_raw(points).cast();
                }
            }
        }
        self.tags = tags.first().copied().unwrap_or(ptr::null_mut());
        self.frame_tags = Some(tags);
        for k in 0..self.shared.len() {
            let (i, offset) = self.shared[k];
            if i >= frames {
                continue;
            }
            let source = (offset as u32).wrapping_add(i);
            let array = at(&self.vertices, source);
            put(&mut self.vertices, i, array);
            let points = at(&self.frame_tags, source);
            put(&mut self.frame_tags, i, points);
        }
        self.materials = Some(vec![0; self.material_count as usize]);
        for i in 0..self.material_count {
            let screen = self.op(EeGeModOp::RasterScreenId, rasterizer, 0, 0, 0) as u32;
            let lods = self.lod_count;
            let material =
                self.op(EeGeModOp::MaterialNew, 0, screen.wrapping_add(1) as isize, lods as isize, 0) as usize;
            put(&mut self.materials, i, material);
        }
        let count = self.material_count;
        self.texture_filenames = self.op(EeGeModOp::StrArrayNew, 0, count as isize, 0, 0) as usize;
        let count = self.tag_count;
        self.tag_point_names =
            if count > 0 { self.op(EeGeModOp::StrArrayNew, 0, count as isize, 0, 0) as usize } else { 0 };
        OK
    }

    /// `StoreLoaded`: the arrays allocated from the decoded model's counts, then its name, centre, LOD polygons,
    /// material values and names, tag point names and frames stored where the original's `.cem` chunk readers stored
    /// them, then each decoded sub-model into a new model (its result ignored). A model the reader refused is left as
    /// constructed. Returns the model's result.
    ///
    /// # Safety
    /// The model's host is live.
    pub unsafe fn store_loaded(&mut self, model: &CemModel, shared: &[(u32, i32)]) -> i32 {
        let Some(c) = model.counts else {
            return model.result;
        };
        self.invalidate_mesh_key();
        self.polygon_count = c.polygon;
        self.vertex_count = c.vertex;
        self.tag_count = c.tag_point;
        self.material_count = c.material;
        self.frame_count = c.frame;
        self.sub_count = c.sub_model;
        self.lod_count = c.lod;
        self.allocate(0, shared);
        if !model.name.is_empty() {
            cppobj::str_set_bytes(self.name, &model.name);
        }
        for (k, v) in model.center.iter().take(3).enumerate() {
            match k {
                0 => self.center.x = *v,
                1 => self.center.y = *v,
                _ => self.center.z = *v,
            }
        }
        let rasterizer = self.op(EeGeModOp::RasterActive, 0, 0, 0, 0) as usize;
        for i in 0..self.lod_count {
            let Some(lod) = model.lods.get(i as usize) else { continue };
            if let Some(count) = lod.created {
                let array = self.op(EeGeModOp::RasterPolygonArray, rasterizer, count as isize, 0, 0) as usize;
                put(&mut self.polygons, i, array);
            }
            for (k, index) in lod.indices.iter().enumerate() {
                let array = at(&self.polygons, i);
                if array == 0 {
                    break;
                }
                let which = (k % 3 + 1) as isize;
                self.op(EeGeModOp::PolygonSetIndex, array, (k / 3) as isize, *index as isize, which);
            }
        }
        for i in 0..self.material_count {
            let Some(material) = model.materials.get(i as usize) else { continue };
            let target = at(&self.materials, i);
            if target == 0 {
                continue;
            }
            let target_mat = cppobj::counted::<EeGeMat>(target);
            if !material.name.is_empty() {
                cppobj::str_set_bytes(ee_ge_mat_name(&*target_mat) as usize, &material.name);
            }
            let lods = self.lod_count as usize;
            for (k, value) in material.values.iter().enumerate() {
                let v = *value as isize;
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
                ee_ge_mat_set(target_mat, field, lod as u32, v as u32);
            }
            if !material.texture_filename.is_empty() && self.texture_filenames != 0 {
                let slot = cppobj::str_at(self.texture_filenames, i as usize);
                cppobj::str_set_bytes(slot, &material.texture_filename);
            }
        }
        for i in 0..self.tag_count {
            let Some(name) = model.tag_point_names.get(i as usize) else { continue };
            if !name.is_empty() && self.tag_point_names != 0 {
                let slot = cppobj::str_at(self.tag_point_names, i as usize);
                cppobj::str_set_bytes(slot, name);
            }
        }
        for i in 0..self.frame_count {
            let Some(frame) = model.frames.get(i as usize) else { continue };
            if let Some(radius) = frame.radius {
                put(&mut self.radii, i, radius);
            }
            let target = frame.target;
            let array = at(&self.vertices, target);
            for (k, point) in frame.points.iter().enumerate().filter(|_| array != 0) {
                self.op(EeGeModOp::VertexSetPoint, array, k as isize, ptr::from_ref(point) as isize, 0);
            }
            for (k, normal) in frame.normals.iter().enumerate().filter(|_| array != 0) {
                self.op(EeGeModOp::VertexSetNormal, array, k as isize, ptr::from_ref(normal) as isize, 0);
            }
            for (k, uv) in frame.uvs.iter().enumerate().filter(|_| array != 0) {
                self.op(EeGeModOp::VertexSetUv, array, k as isize, uv.as_ptr() as isize, 0);
            }
            let tags = at(&self.frame_tags, target);
            let len = self.tag_len;
            for (k, point) in frame.tag_points.iter().enumerate() {
                if !tags.is_null() && k < len {
                    *tags.add(k) = *point;
                }
            }
            if let Some(t) = self.internal.as_mut().and_then(|v| v.get_mut(i as usize)) {
                for (k, value) in frame.transform.iter().take(16).enumerate() {
                    t.m[k / 4][k % 4] = *value;
                }
            }
            if let Some(b) = self.boxes.as_mut().and_then(|v| v.get_mut(i as usize)) {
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
            let created = self.op(EeGeModOp::ModelNew, self.manager, 0, 0, 0) as usize;
            put(&mut self.subs, i as u32, created);
            let object = &mut *self.obj(created);
            object.parent = self.owner;
            object.store_loaded(sub, shared);
        }
        let mut sub_ids = Vec::with_capacity(self.sub_count as usize);
        if let Some(subs) = self.subs.as_ref() {
            for &sub in subs {
                let id = if sub != 0 {
                    (*self.obj(sub)).collision_id
                } else {
                    ee_sim::geom::collision::CollisionModelId::NULL
                };
                sub_ids.push(id);
            }
        }
        if let Some(collision) =
            crate::openformats::find::cem_to_collision_model(model, shared, self.parent != 0, sub_ids)
        {
            let old = self.collision_id;
            self.collision_id =
                ee_sim::world::game_hooks::with_world_mut(|w| w.collision_mut().insert_or_replace(old, collision));
        }
        // Mark root glTF/CEM models as statically loaded and register immediately when the graphics device is active.
        // If loaded before DirectDraw exists, `render_model_id` stays `None` and the first draw registers it lazily as
        // static via `Renderer::register_static_loaded` (while headless `ee-sim`, which never draws, allocates nothing).
        if self.parent == 0 {
            self.static_loaded = true;
        }
        if self.parent == 0 {
            let old_static = self.render_model_id.take();
            let old_dyn = self.dynamic_render_model_id.take();
            if old_static.is_some() || old_dyn.is_some() {
                with_initialized_renderer(|r| {
                    if let Some(id) = old_static {
                        r.unregister_model(id);
                    }
                    if let Some(id) = old_dyn {
                        r.unregister_model(id);
                    }
                });
            }
            with_active_renderer(|r| {
                self.render_model_id = r.register_cem_model(model, shared);
            });
        }
        model.result
    }

    /// `LoadTexturesForScreen`: each material's texture for one screen (none first; then the file's, point MIP
    /// filtering and the min and mag modes 1 on every stage), then the sub-models'.
    ///
    /// # Safety
    /// `description` is a `GETextureDescription`.
    pub unsafe fn load_textures(&mut self, description: usize, screen: u32) -> i32 {
        let rasterizer = self.op(EeGeModOp::RasterActive, 0, 0, 0, 0) as usize;
        let manager = self.op(EeGeModOp::RasterTextureManager, rasterizer, screen as isize, 0, 0) as usize;
        for i in 0..self.material_count {
            let material = at(&self.materials, i);
            if material != 0 {
                ee_ge_mat_set_texture(cppobj::counted(material), ptr::null_mut(), screen);
            }
            let names = self.texture_filenames;
            let name = if names != 0 { cppobj::str_at(names, i as usize) } else { 0 };
            let length = if name != 0 { cppobj::str_length(name) } else { 0 };
            if length > 0 && material != 0 {
                let texture = self.op(EeGeModOp::TexLoad, manager, name as isize, description as isize, 0) as usize;
                if texture != 0 {
                    ee_ge_mat_set_texture(cppobj::counted(material), texture as *mut c_void, screen);
                    self.op(EeGeModOp::TexMinFilter, texture, 1, EVERY_STAGE, 0);
                    self.op(EeGeModOp::TexMagFilter, texture, 1, EVERY_STAGE, 0);
                    self.op(EeGeModOp::TexMipFilter, texture, MIP_FILTER_POINT as isize, EVERY_STAGE, 0);
                }
            }
        }
        for sub in self.sub_objects(self.sub_count) {
            (*sub).load_textures(description, screen);
        }
        OK
    }

    /// `ComputeBoundingBoxes`: each frame's box from its points, then the sub-models'.
    ///
    /// # Safety
    /// The model's vertex arrays and sub-models are live.
    unsafe fn compute_bounding_boxes(&mut self) {
        for i in 0..self.frame_count {
            let array = at(&self.vertices, i);
            let points = self.gather_points(array, self.vertex_count);
            put(&mut self.boxes, i, model_geom::frame_box(&points));
        }
        for sub in self.sub_objects(self.sub_count) {
            (*sub).compute_bounding_boxes();
        }
    }

    /// `ComputeBoundingVolumes`: the boxes, the sub-models' volumes, the centre (the frames' boxes' average) and each
    /// frame's radius about it.
    ///
    /// # Safety
    /// The model's vertex arrays and sub-models are live.
    pub unsafe fn compute_bounding_volumes(&mut self) {
        self.compute_bounding_boxes();
        for sub in self.sub_objects(self.sub_count) {
            (*sub).compute_bounding_volumes();
        }
        let frames = (self.frame_count as usize).min(self.boxes.as_ref().map_or(0, |b| b.len()));
        self.center = model_geom::center(self.boxes.as_ref().map_or(&[][..], |b| &b[..frames]));
        self.invalidate_mesh_key();
        for i in 0..self.frame_count {
            let array = at(&self.vertices, i);
            let points = self.gather_points(array, self.vertex_count);
            let radius = model_geom::radius(self.center, &points);
            put(&mut self.radii, i, radius);
        }
    }

    /// `ComputeModelNormals`: each frame's vertex normals from LOD 0's polygons.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn compute_normals(p: *mut Self) {
        (*p).invalidate_mesh_key();
        let m = &*p;
        let polygons = at(&m.polygons, 0);
        let indices = m.gather_indices(polygons, m.polygon_count);
        for i in 0..m.frame_count {
            let array = at(&m.vertices, i);
            let points = m.gather_points(array, m.vertex_count);
            if points.is_empty() {
                continue;
            }
            let normals = model_geom::vertex_normals(&points, &indices);
            for j in 0..m.vertex_count {
                let n = normals.get(j as usize).copied().unwrap_or_default();
                m.op(EeGeModOp::VertexSetNormal, array, j as isize, ptr::from_ref(&n) as isize, 0);
            }
        }
    }

    /// `Dereference`: one reference dropped while others remain; at the last outside reference (the manager holds
    /// one) the model removes itself from its manager.
    ///
    /// # Safety
    /// `p` is live; it may be freed.
    pub unsafe fn dereference(p: *mut Self) {
        let m = &*p;
        let owner = m.owner;
        let count = cppobj::reference_count(owner);
        if count > 2 {
            m.op(EeGeModOp::ModelBaseDereference, owner, 0, 0, 0);
        } else {
            let manager = m.manager;
            let host = m.host;
            if count > 1 {
                m.op(EeGeModOp::ModelBaseDereference, owner, 0, 0, 0);
            }
            if direct_op(EeGeModOp::ManagerRemove, manager, owner as isize, 0).is_none() {
                host(owner as *mut c_void, EeGeModOp::ManagerRemove, manager as *mut c_void, owner as isize, 0, 0);
            }
        }
    }

    /// `GetPolygonCount(lod)`: the materials' polygon ranges at `lod`, summed.
    ///
    /// # Safety
    /// The model's materials are live.
    pub unsafe fn polygon_count_at(&self, lod: u32) -> u32 {
        let mut count: u32 = 0;
        for i in 0..self.material_count {
            let material = at(&self.materials, i);
            let length = ee_ge_mat_get(cppobj::counted(material), EeGeMatField::PolygonLength, lod);
            count = count.wrapping_add(length);
        }
        count
    }

    /// `GetPolygonCountOfHierarchy(lod)`: the model's and every sub-model's.
    ///
    /// # Safety
    /// The model's materials and sub-models are live.
    pub unsafe fn polygon_count_of_hierarchy(&self, lod: u32) -> u32 {
        let mut count = self.polygon_count_at(lod);
        for sub in self.sub_objects(self.sub_count) {
            count = count.wrapping_add((*sub).polygon_count_of_hierarchy(lod));
        }
        count
    }

    /// `PrepareTransforms`: the current frame's graphics transform, then the sub-models'.
    ///
    /// # Safety
    /// The model's sub-models are live.
    pub unsafe fn prepare_transforms(&mut self) {
        let internal = at(&self.internal, self.current_frame);
        self.graphics = model_geom::graphics_transform(&internal, &self.pre, &self.post, self.graphics_scale);
        for sub in self.sub_objects(self.sub_count) {
            (*sub).prepare_transforms();
        }
    }

    /// `RemoveModelScale`: the frame's scale baked into its points, normals, tag points, box, radius and (frame 0)
    /// centre, its transform left unscaled; then the sub-models' with the accumulated scale.
    ///
    /// # Safety
    /// The model's vertex arrays and sub-models are live.
    unsafe fn remove_model_scale(&mut self, frame: u32, parent: &GeTransformation, x: f32, y: f32, z: f32) {
        let internal = at(&self.internal, frame);
        let removal = model_geom::scale_removal(&internal, parent, x, y, z);
        let scale = removal.scale;
        if frame == 0 {
            self.center = scale.apply_point(self.center);
            self.invalidate_mesh_key();
        }
        if let Some(r) = self.radii.as_mut().and_then(|v| v.get_mut(frame as usize)) {
            *r *= removal.largest;
        }
        if let Some(b) = self.boxes.as_mut().and_then(|v| v.get_mut(frame as usize)) {
            let t = b.transform(&scale);
            // operator=: the corners, then ComputeDimensions
            *b = GeBoundingBox::new(t.bottom_left_front, t.top_right_back);
        }
        let array = at(&self.vertices, frame);
        let count = self.op(EeGeModOp::VertexSize, array, 0, 0, 0) as u32;
        for i in 0..count {
            let mut point = Ge3DPoint::default();
            self.op(EeGeModOp::VertexGetPoint, array, i as isize, ptr::from_mut(&mut point) as isize, 0);
            let moved = scale.apply_point(point);
            self.op(EeGeModOp::VertexSetPoint, array, i as isize, ptr::from_ref(&moved) as isize, 0);
            let mut normal = GeVector::default();
            self.op(EeGeModOp::VertexGetNormal, array, i as isize, ptr::from_mut(&mut normal) as isize, 0);
            let turned = scale.apply_vector(normal);
            self.op(EeGeModOp::VertexSetNormal, array, i as isize, ptr::from_ref(&turned) as isize, 0);
        }
        let tags = at(&self.frame_tags, frame);
        if !tags.is_null() {
            for i in 0..(self.tag_count as usize).min(self.tag_len) {
                *tags.add(i) = scale.apply_point(*tags.add(i));
            }
        }
        put(&mut self.internal, frame, removal.unscaled);
        for sub in self.sub_objects(self.sub_count) {
            (*sub).remove_model_scale(frame, &removal.transform, removal.x, removal.y, removal.z);
        }
    }

    /// `RemoveScale`: every frame's scale removed, then frame 0 shown.
    ///
    /// # Safety
    /// The model's vertex arrays and sub-models are live.
    pub unsafe fn remove_scale(&mut self) {
        for i in 0..self.frame_count {
            self.remove_model_scale(i, &GeTransformation::IDENTITY, 1.0, 1.0, 1.0);
        }
        self.set_current_frame(0);
    }

    /// `SetFractionalFramePosition`, on the sub-models too.
    ///
    /// # Safety
    /// The model's sub-models are live.
    pub unsafe fn set_fractional(&mut self, position: f32) {
        self.fractional = position;
        for sub in self.sub_objects(self.sub_count) {
            (*sub).set_fractional(position);
        }
    }

    /// `SetGraphicsCurrentFrame`: the frame, its tag points and box, on the sub-models too.
    ///
    /// # Safety
    /// The model's sub-models are live.
    pub unsafe fn set_current_frame(&mut self, frame: u32) {
        // a rebuilt model may have fewer frames than the game asks for (a construction frame on a one-frame
        // model): use its last frame instead of indexing past its arrays
        let frame = frame.min(self.frame_count.saturating_sub(1));
        self.current_frame = frame;
        self.tags = at(&self.frame_tags, frame);
        self.graphics_box = base(&mut self.boxes).wrapping_add(frame as usize);
        for sub in self.sub_objects(self.sub_count) {
            (*sub).set_current_frame(frame);
        }
    }

    /// `SetGraphicsNextFrame`, on the sub-models too.
    ///
    /// # Safety
    /// The model's sub-models are live.
    pub unsafe fn set_next_frame(&mut self, frame: u32) {
        self.next_frame = frame;
        for sub in self.sub_objects(self.sub_count) {
            (*sub).set_next_frame(frame);
        }
    }

    /// The header's `SetOpacity`, on the sub-models too.
    ///
    /// # Safety
    /// The model's sub-models are live.
    pub unsafe fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity;
        for sub in self.sub_objects(self.sub_count) {
            (*sub).set_opacity(opacity);
        }
    }

    /// `SetSubModel`: the old sub-model's parent cleared and its reference dropped, the new one referenced and
    /// parented.
    ///
    /// # Safety
    /// `model` is a live model or 0.
    pub unsafe fn set_sub_model(&mut self, model: usize, index: u32) {
        let old = at(&self.subs, index);
        if old != 0 {
            (*self.obj(old)).parent = 0;
            self.op(EeGeModOp::ModelBaseDereference, old, 0, 0, 0);
        }
        if model != 0 {
            cppobj::reference(model);
            (*self.obj(model)).parent = self.owner;
        }
        put(&mut self.subs, index, model);
    }

    /// `SetTexture`: one screen's texture on every material, on the sub-models too.
    ///
    /// # Safety
    /// The model's materials and sub-models are live.
    pub unsafe fn set_texture(&mut self, texture: usize, screen: u32) {
        for i in 0..self.material_count {
            let material = at(&self.materials, i);
            ee_ge_mat_set_texture(cppobj::counted(material), texture as *mut c_void, screen);
        }
        for sub in self.sub_objects(self.sub_count) {
            (*sub).set_texture(texture, screen);
        }
    }

    /// `SizeOf`: the original's estimate of the model's and its sub-models' memory, in its terms and order
    /// (`unsigned long`, wrapping).
    ///
    /// # Safety
    /// The model's strings, arrays, materials and sub-models are live.
    pub unsafe fn size_of(&self) -> u32 {
        let name_size = cppobj::str_size_of(self.name);
        let shared = self.shared.len() as u32;
        let mut size = 0xd8u32;
        size = size.wrapping_add(name_size);
        size = size.wrapping_add(shared.wrapping_mul(8));
        size = size.wrapping_add(self.frame_count.wrapping_mul(0x40));
        size = size.wrapping_add(self.sub_count.wrapping_mul(POINTER));
        for i in 0..self.sub_count {
            let sub = at(&self.subs, i);
            if sub != 0 {
                size = size.wrapping_add((*self.obj(sub)).size_of());
            }
        }
        size = size.wrapping_add(self.lod_count.wrapping_mul(POINTER)).wrapping_add(4);
        for j in 0..self.lod_count {
            let array = at(&self.polygons, j);
            if array != 0 {
                size = size.wrapping_add(self.op(EeGeModOp::PolygonSizeOf, array, 0, 0, 0) as u32);
            }
        }
        let first = at(&self.vertices, 0);
        let vertex_size = if first != 0 { self.op(EeGeModOp::VertexSizeOf, first, 0, 0, 0) as u32 } else { 0 };
        let own_frames = self.frame_count.wrapping_sub(shared);
        size = size.wrapping_add(own_frames.wrapping_mul(vertex_size)).wrapping_add(8);
        size = size.wrapping_add(self.material_count.wrapping_mul(POINTER));
        for k in 0..self.material_count {
            let material = at(&self.materials, k);
            if material != 0 {
                size = size.wrapping_add(self.op(EeGeModOp::MaterialSizeOf, material, 0, 0, 0) as u32);
            }
        }
        size = size.wrapping_add(own_frames.wrapping_mul(self.tag_count).wrapping_mul(0xc));
        size = size.wrapping_add(self.frame_count.wrapping_mul(0x24 + 4)).wrapping_add(0x14);
        let names = self.texture_filenames;
        if names != 0 {
            for l in 0..self.material_count {
                let name = cppobj::str_at(names, l as usize);
                size = size.wrapping_add(cppobj::str_size_of(name));
            }
        }
        size = size.wrapping_add(4);
        let names = self.tag_point_names;
        if names != 0 {
            for n in 0..self.tag_count {
                let name = cppobj::str_at(names, n as usize);
                size = size.wrapping_add(cppobj::str_size_of(name));
            }
        }
        size = size.wrapping_add(self.frame_count.wrapping_mul(POINTER)).wrapping_add(0x60);
        size
    }

    /// `SortTagPoints`: the tag points ordered by their names' first characters (a selection sort's swaps, the
    /// names and every frame's points), then the sub-models'.
    ///
    /// # Safety
    /// The model's tag point names and sub-models are live.
    pub unsafe fn sort_tag_points(&mut self) {
        let temp = self.op(EeGeModOp::StrNew, 0, 0, 0, 0) as usize;
        let frames = self.frame_count;
        let count = self.tag_count;
        let names = self.tag_point_names;
        let mut first = Vec::with_capacity(count as usize);
        for i in 0..count {
            let name = cppobj::str_at(names, i as usize);
            #[allow(clippy::unnecessary_cast)] // c_char is u8 on some targets
            first.push(*cppobj::str_text(name) as i8);
        }
        let order = model_geom::tag_point_order(&first);
        for i in 0..count {
            let minimum = order[i as usize];
            if minimum == i {
                continue;
            }
            let a = cppobj::str_at(names, i as usize);
            let b = cppobj::str_at(names, minimum as usize);
            cppobj::str_assign(temp, a);
            cppobj::str_assign(a, b);
            cppobj::str_assign(b, temp);
            for k in 0..frames {
                let points = at(&self.frame_tags, k);
                if !points.is_null() && (i as usize) < self.tag_len && (minimum as usize) < self.tag_len {
                    ptr::swap(points.add(i as usize), points.add(minimum as usize));
                }
            }
        }
        for sub in self.sub_objects(self.sub_count) {
            (*sub).sort_tag_points();
        }
        self.op(EeGeModOp::StrDelete, temp, 0, 0, 0);
    }

    /// `Verify`: false when a frame's LOD 0 triangle has two equal corners; then the sub-models', to the first
    /// that fails.
    ///
    /// # Safety
    /// The model's arrays, materials and sub-models are live.
    pub unsafe fn verify(&self) -> bool {
        let mut result = true;
        let polygons = at(&self.polygons, 0);
        let indices = self.gather_indices(polygons, self.polygon_count);
        let mut ranges = Vec::with_capacity(self.material_count as usize);
        for j in 0..self.material_count {
            let material = at(&self.materials, j);
            let m = cppobj::counted(material);
            let start = ee_ge_mat_get(m, EeGeMatField::PolygonStart, 0);
            let length = ee_ge_mat_get(m, EeGeMatField::PolygonLength, 0);
            let vertex = ee_ge_mat_get(m, EeGeMatField::VertexStart, 0);
            ranges.push([start, length, vertex]);
        }
        for i in 0..self.frame_count {
            let array = at(&self.vertices, i);
            let points = self.gather_points(array, self.vertex_count);
            if !model_geom::frame_is_sound(&points, &indices, &ranges) {
                result = false;
            }
        }
        if result {
            for sub in self.sub_objects(self.sub_count) {
                result = (*sub).verify();
                if !result {
                    break;
                }
            }
        }
        result
    }
}

// ---- the C++ forwarders' entry points

/// `GEModel(manager)`.
///
/// # Safety
/// `host` serves `owner` until `crate::ge::modobj::EeGeModel::destroy`.
pub unsafe fn ee_ge_mod_new(host: EeGeModHostFn, owner: *mut c_void, manager: *mut c_void) -> *mut EeGeModel {
    EeGeModel::create(host, owner as usize, manager as usize)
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
    let c = std::slice::from_raw_parts(counts, 6);
    let counts = [c[0], c[1], c[2], c[3], c[4], c[5]];
    EeGeModel::create_with_counts(host, owner as usize, counts, name as usize, flags, manager as usize)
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
    let entries: Vec<(u32, i32)> = EeGeSharedFrames::entries(shared).iter().map(|e| (e.frame, e.offset)).collect();
    (*p).store_loaded(&*model, &entries)
}

/// `ComputeBoundingVolumes`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_compute_bounding_volumes(p: *mut EeGeModel) {
    (*p).compute_bounding_volumes();
}

/// `Dereference` (GEModel's own).
///
/// # Safety
/// `p` is live; it may be freed.
pub unsafe fn ee_ge_mod_dereference(p: *mut EeGeModel) {
    EeGeModel::dereference(p);
}

/// `GEPhysicalModel::SetModel` (and its constructor's, assignment's and destructor's model): the old model in
/// `slot` released (`Dereference`), the new one stored and referenced; NULL for none. Returns the new model's
/// [`ee_sim::geom::collision::CollisionModelId`].
///
/// # Safety
/// `slot` is a placed model's model member; the models are NULL or live C++ `GEModel`s.
pub unsafe fn ee_ge_pm_set_model(
    slot: *mut *mut c_void,
    model: *mut c_void,
) -> ee_sim::geom::collision::CollisionModelId {
    let old = *slot;
    if !old.is_null() {
        ee_ge_mod_dereference(crate::ge::cppobj::counted::<EeGeModel>(old as usize));
    }
    *slot = model;
    if !model.is_null() {
        crate::ge::cppobj::reference(model as usize);
        (*crate::ge::cppobj::counted::<EeGeModel>(model as usize)).collision_id
    } else {
        ee_sim::geom::collision::CollisionModelId::NULL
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
    let (p, from) = (p.cast::<PlacedModel>(), from.cast::<PlacedModel>());
    ee_ge_pm_set_model(&mut (*p).model, (*from).model);
    (*p).location = (*from).location;
    (*p).scale = (*from).scale;
    (*p).frame = (*from).frame;
}

/// `GEPhysicalModel::Intersects(viewport, orthographic)`: whether the placed model can be visible in the viewport
/// (`physical::model_visible`: its bounding sphere against the planes, or its box against the orthographic rectangle),
/// at its frame's internal transform, bounding radius and box.
///
/// # Safety
/// `p` is a live `GEPhysicalModel` with a model; `viewport` is valid.
pub unsafe fn ee_ge_pm_visible(p: *const c_void, viewport: *const GeViewport, orthographic: bool) -> bool {
    let p = &*p.cast::<PlacedModel>();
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

/// `SetSubModel(model, index)`.
///
/// # Safety
/// `p` is live; `model` a live model or NULL.
pub unsafe fn ee_ge_mod_set_sub_model(p: *mut EeGeModel, model: *mut c_void, index: u32) {
    (*p).set_sub_model(model as usize, index);
}

/// `SetTexture(texture, screen)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_set_texture(p: *mut EeGeModel, texture: *mut c_void, screen: u32) {
    (*p).set_texture(texture as usize, screen);
}

/// A field of the header's accessors.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_get(p: *mut EeGeModel, field: EeGeModVal) -> isize {
    let m = &*p;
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
    let m = &*p;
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
    (*p).graphics_scale = scale;
}

/// A pointer the header's accessors return or index (NULL for an array not allocated).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_mod_ptr(p: *mut EeGeModel, field: EeGeModPtr) -> *mut c_void {
    let m = &mut *p;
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
        EeGeModPtr::PreTransform => ptr::from_mut(&mut m.pre).cast(),
        EeGeModPtr::PostTransform => ptr::from_mut(&mut m.post).cast(),
        EeGeModPtr::GraphicsTransform => ptr::from_mut(&mut m.graphics).cast(),
        EeGeModPtr::Center => ptr::from_mut(&mut m.center).cast(),
    }
}

/// `mSharedFrames`' entry `index` in frame order.
pub fn ee_ge_mod_shared_frame(m: &EeGeModel, index: u32) -> (u32, i32) {
    m.shared.get(index as usize).copied().unwrap_or((0, 0))
}

/// `GetClipToPlane(plane)` (false past the six planes).
pub fn ee_ge_mod_clip(m: &EeGeModel, plane: u32) -> bool {
    m.clip.get(plane as usize).copied().unwrap_or(false)
}

/// `SetClipToPlane(plane, clip)`.
pub fn ee_ge_mod_set_clip(m: &mut EeGeModel, plane: u32, clip: bool) {
    if let Some(slot) = m.clip.get_mut(plane as usize) {
        *slot = clip;
    }
}

/// `SetGraphicsPreModelTransform`, `SetGraphicsPostModelTransform` or `SetInternalTransform(frame, ...)`.
///
/// # Safety
/// `p` is live; `t` a transform.
pub unsafe fn ee_ge_mod_set_transform(p: *mut EeGeModel, which: EeGeModXf, frame: u32, t: *const GeTransformation) {
    let t = *t;
    let m = &mut *p;
    match which {
        EeGeModXf::Pre => m.pre = t,
        EeGeModXf::Post => m.post = t,
        EeGeModXf::Internal => put(&mut m.internal, frame, t),
    }
}

/// `SetTagPoint(index, point)` (`frame` -1: the current frame's) or `SetTagPoint(frame, index, point)`.
///
/// # Safety
/// `p` is live; `point` a point.
pub unsafe fn ee_ge_mod_set_tag_point(p: *mut EeGeModel, frame: i32, index: u32, point: *const Ge3DPoint) {
    let m = &mut *p;
    let tags = if frame < 0 { m.tags } else { at(&m.frame_tags, frame as u32) };
    if !tags.is_null() && (index as usize) < m.tag_len {
        *tags.add(index as usize) = *point;
    }
}

impl EeGeModel {
    /// Typed read-only accessors for the new renderer (no integer dispatch).
    pub fn name_handle(&self) -> usize {
        self.name
    }
    pub fn vertex_count(&self) -> u32 {
        self.vertex_count
    }
    pub fn frame_count(&self) -> u32 {
        self.frame_count
    }
    pub fn polygon_count(&self) -> u32 {
        self.polygon_count
    }
    pub fn lod_count(&self) -> u32 {
        self.lod_count
    }
    pub fn material_count(&self) -> u32 {
        self.material_count
    }
    pub fn center(&self) -> [f32; 3] {
        [self.center.x, self.center.y, self.center.z]
    }
    pub fn vertex_array_handle(&self, frame: u32) -> usize {
        self.vertices.as_ref().and_then(|v| v.get(frame as usize).copied()).unwrap_or(0)
    }
    pub fn polygon_array_handle(&self, lod: u32) -> usize {
        self.polygons.as_ref().and_then(|p| p.get(lod as usize).copied()).unwrap_or(0)
    }

    /// The Rust vertex array of `frame` (None for a missing frame or a C++ array without one).
    ///
    /// # Safety
    /// The frame's vertex array handle, when not 0, is a live `CppArray` whose Rust array is an
    /// [`crate::geval::vertarr::EeGeVertexArray`] that outlives the borrow of `self`.
    unsafe fn vertex_array(&self, frame: u32) -> Option<&crate::geval::vertarr::EeGeVertexArray> {
        let handle = self.vertex_array_handle(frame);
        if handle == 0 {
            return None;
        }
        let arr = &*core::ptr::with_exposed_provenance::<cppobj::CppArray>(handle);
        arr.rust.cast::<crate::geval::vertarr::EeGeVertexArray>().as_ref()
    }

    /// The Rust polygon array of level of detail `lod` (None for a missing level or a C++ array without one).
    ///
    /// # Safety
    /// The level's polygon array handle, when not 0, is a live `CppArray` whose Rust array is an
    /// [`crate::geval::vertarr::EeGePolygonArray`] that outlives the borrow of `self`.
    unsafe fn polygon_array(&self, lod: u32) -> Option<&crate::geval::vertarr::EeGePolygonArray> {
        let handle = self.polygon_array_handle(lod);
        if handle == 0 {
            return None;
        }
        let arr = &*core::ptr::with_exposed_provenance::<cppobj::CppArray>(handle);
        arr.rust.cast::<crate::geval::vertarr::EeGePolygonArray>().as_ref()
    }

    pub fn sub_model_handles(&self) -> &[usize] {
        self.subs.as_deref().unwrap_or(&[])
    }
    /// Yields `(index, ptr)` for each non-null child `GEModel*` handle without exposing raw integer round-trips to callers.
    pub fn sub_model_ptrs(&self) -> impl Iterator<Item = (usize, crate::dx7::draw::Handle)> + '_ {
        self.sub_model_handles()
            .iter()
            .enumerate()
            .filter(|&(_, &addr)| addr != 0)
            .map(|(i, &addr)| (i, core::ptr::with_exposed_provenance_mut(addr)))
    }
    pub fn material_handles(&self) -> &[usize] {
        self.materials.as_deref().unwrap_or(&[])
    }
    pub fn frame_radii(&self) -> &[f32] {
        self.radii.as_deref().unwrap_or(&[])
    }
    pub fn frame_boxes(&self) -> &[GeBoundingBox] {
        self.boxes.as_deref().unwrap_or(&[])
    }
    pub fn internal_transforms(&self) -> &[GeTransformation] {
        self.internal.as_deref().unwrap_or(&[])
    }
    pub fn render_model_id(&self) -> Option<crate::renderer::model_store::ModelId> {
        self.render_model_id
    }
    pub fn set_render_model_id(&mut self, id: Option<crate::renderer::model_store::ModelId>) {
        self.render_model_id = id;
    }
    pub fn dynamic_render_model_id(&self) -> Option<crate::renderer::model_store::ModelId> {
        self.dynamic_render_model_id
    }
    pub fn set_dynamic_render_model_id(&mut self, id: Option<crate::renderer::model_store::ModelId>) {
        self.dynamic_render_model_id = id;
    }
    pub fn is_static_loaded(&self) -> bool {
        self.static_loaded
    }

    /// The draw state the draws set on this model as a root ([`Self::with_root_draw`]).
    pub fn draw_state(&self) -> &crate::renderer::model_store::ModelDrawState {
        &self.draw
    }

    /// `f` on the draw state a setter on model `p` writes: its root's (up the `parent` links), with `p`'s sub-model
    /// path from that root (empty for a root). A parent that does not list `p` ends the walk there.
    ///
    /// # Safety
    /// `p` is live, and so is every parent up its `parent` links.
    pub unsafe fn with_root_draw<R>(
        p: *mut Self,
        f: impl FnOnce(&mut crate::renderer::model_store::ModelDrawState, &[u32]) -> R,
    ) -> R {
        let mut path = Vec::new();
        let mut node = p;
        while (*node).parent != 0 {
            let parent: *mut Self = cppobj::counted((*node).parent);
            let me = (*node).owner;
            let Some(index) = (*parent).sub_model_handles().iter().position(|&h| h == me) else {
                break;
            };
            path.push(index as u32);
            node = parent;
        }
        path.reverse();
        f(&mut (*node).draw, &path)
    }
    #[cfg(test)]
    pub fn has_parent(&self) -> bool {
        self.parent != 0
    }
    #[cfg(test)]
    pub fn collision_id(&self) -> ee_sim::geom::collision::CollisionModelId {
        self.collision_id
    }

    /// Invalidates any cached `MeshKey` on this model.
    pub fn invalidate_mesh_key(&mut self) {
        self.cached_mesh_key = None;
    }

    /// Number of times `mesh_key` performed a full vertex/index hash on this model (test inspection).
    #[cfg(test)]
    pub(crate) fn mesh_key_computes(&self) -> u32 {
        self.mesh_key_computes
    }

    /// This GE model's mesh key: its name, its sub-model indices from the root, its vertex, frame and polygon counts,
    /// and a 64-bit content hash over its frame-0 vertices and LOD-0 indices so distinct models with identical node
    /// names and counts (such as maple vs spruce tree variants) or per-unit coloured rings never collide.
    ///
    /// Cached on `self` against the frame-0 vertex array and LOD-0 polygon array write revisions so steady frames
    /// reuse the key in O(1) without re-hashing every vertex.
    ///
    /// # Safety
    /// The model's name, vertex arrays, and polygon arrays are live.
    pub unsafe fn mesh_key(&mut self, path: &[u32]) -> crate::renderer::models::MeshKey {
        use crate::geval::vertarr::EeGeVertexArray;
        use crate::renderer::models::MeshHasher;
        let va0_handle = self.vertex_array_handle(0);
        let va0_rev = self.vertex_array(0).map_or(0, EeGeVertexArray::revision);

        let pa0_handle = self.polygon_array_handle(0);
        let pa0_rev = self.polygon_array(0).map_or(0, |a| a.0.revision());

        let name = self.name_handle();
        let name_bytes = if name == 0 { &[][..] } else { cppobj::ustr(name).text_bytes() };
        let center_bits = self.center().map(f32::to_bits);
        let lod_count = self.lod_count();
        let material_count = self.material_count();
        let vertex_count = self.vertex_count();
        let frame_count = self.frame_count();
        let polygon_count = self.polygon_count();

        if let Some(cached) = self.cached_mesh_key.as_ref() {
            if cached.va0_handle == va0_handle
                && cached.va0_rev == va0_rev
                && cached.pa0_handle == pa0_handle
                && cached.pa0_rev == pa0_rev
                && cached.center == center_bits
                && cached.lod_count == lod_count
                && cached.material_count == material_count
                && cached.key.vertices == vertex_count
                && cached.key.frames == frame_count
                && cached.key.polygons == polygon_count
                && cached.key.path.as_slice() == path
                && cached.key.name.as_slice() == name_bytes
            {
                return cached.key.clone();
            }
        }

        #[cfg(test)]
        {
            self.mesh_key_computes += 1;
        }

        let (va0, pa0) = (self.vertex_array(0), self.polygon_array(0));
        let mut hasher = MeshHasher::default();
        for c in self.center() {
            hasher.write_f32(c);
        }
        hasher.write_u32(lod_count);
        hasher.write_u32(material_count);
        match va0 {
            Some(EeGeVertexArray::Standard(a)) => {
                hasher.write_u32(0);
                for v in a.vertices() {
                    hasher.write_f32(v.x);
                    hasher.write_f32(v.y);
                    hasher.write_f32(v.z);
                    hasher.write_f32(v.nx);
                    hasher.write_f32(v.ny);
                    hasher.write_f32(v.nz);
                    hasher.write_f32(v.tu);
                    hasher.write_f32(v.tv);
                }
            }
            Some(EeGeVertexArray::Color(a)) => {
                hasher.write_u32(1);
                for v in a.vertices() {
                    hasher.write_f32(v.x);
                    hasher.write_f32(v.y);
                    hasher.write_f32(v.z);
                    hasher.write_f32(v.nx);
                    hasher.write_f32(v.ny);
                    hasher.write_f32(v.nz);
                    hasher.write_u32(v.color);
                    hasher.write_f32(v.tu);
                    hasher.write_f32(v.tv);
                }
            }
            None => {}
        }
        if let Some(a) = pa0 {
            for &idx in a.0.indices() {
                hasher.write_u16(idx);
            }
        }
        let key = crate::renderer::models::MeshKey {
            name: name_bytes.to_vec(),
            path: path.to_vec(),
            vertices: vertex_count,
            frames: frame_count,
            polygons: polygon_count,
            content_hash: hasher.finish(),
        };
        self.cached_mesh_key = Some(CachedMeshKey {
            va0_handle,
            va0_rev,
            pa0_handle,
            pa0_rev,
            center: center_bits,
            lod_count,
            material_count,
            key: key.clone(),
        });
        key
    }

    /// This GE model's mesh: every frame's vertex array (standard ones white, as the classic's copy), every level of
    /// detail's polygon array.
    ///
    /// # Safety
    /// The model's vertex arrays and polygon arrays are live (see [`Self::vertex_array`], [`Self::polygon_array`]).
    pub unsafe fn mesh_data(&self) -> crate::renderer::models::MeshData {
        use crate::geval::vertarr::EeGeVertexArray;
        use crate::renderer::models::{MeshData, ModelVertex};
        let vertex_count = self.vertex_count();
        let frame_count = self.frame_count();
        let lod_count = self.lod_count();
        let mut data = MeshData { vertex_count, frame_count, ..MeshData::default() };
        for frame in 0..frame_count {
            let mut vertices: Vec<ModelVertex> = match self.vertex_array(frame) {
                Some(EeGeVertexArray::Standard(a)) => a
                    .vertices()
                    .iter()
                    .map(|v| ModelVertex {
                        position: [v.x, v.y, v.z],
                        normal: [v.nx, v.ny, v.nz],
                        color: 0xffff_ffff,
                        uv: [v.tu, v.tv],
                    })
                    .collect(),
                Some(EeGeVertexArray::Color(a)) => a
                    .vertices()
                    .iter()
                    .map(|v| ModelVertex {
                        position: [v.x, v.y, v.z],
                        normal: [v.nx, v.ny, v.nz],
                        color: v.color,
                        uv: [v.tu, v.tv],
                    })
                    .collect(),
                None => Vec::new(),
            };
            vertices.resize(vertex_count as usize, ModelVertex::default());
            data.vertices.extend(vertices);
        }
        for lod in 0..lod_count {
            let start = data.indices.len() as u32;
            if let Some(a) = self.polygon_array(lod) {
                data.indices.extend_from_slice(a.0.indices());
            }
            data.lods.push(start..data.indices.len() as u32);
        }
        data
    }

    /// Builds a [`crate::renderer::gltf_mesh::LoadedNode`] for this model node (without sub-models), uploading or
    /// reusing its mesh in `meshes` under `key` ([`Self::mesh_data`] on a `MeshTable` miss) and populating materials (`name`, `texture_filename`, `texture_index`, `lod_ranges`,
    /// `vertex_start`, `vertex_count`, `diffuse`, `opacity`), bounding volumes, and internal transforms.
    ///
    /// # Safety
    /// The model's vertex/polygon arrays, materials, and texture filename strings are live.
    pub unsafe fn build_loaded_node(
        &self,
        key: &crate::renderer::models::MeshKey,
        meshes: &mut crate::renderer::models::MeshTable,
    ) -> crate::renderer::gltf_mesh::LoadedNode {
        use crate::ge::smallobj::{ee_ge_mat_color, ee_ge_mat_opacity};
        use crate::renderer::gltf_mesh::{LoadedMaterial, LoadedNode, ModelBounds};

        let mesh = meshes.id(key.clone(), || self.mesh_data());
        let lods = meshes.get(mesh).map(|e| e.lods.clone()).unwrap_or_default();
        let lod_count = self.lod_count();
        let mat_handles = self.material_handles();
        let mut materials = Vec::with_capacity(mat_handles.len());
        for (mat_idx, &mh) in mat_handles.iter().enumerate() {
            if mh == 0 {
                materials.push(LoadedMaterial::default());
                continue;
            }
            let mat: *mut EeGeMat = cppobj::counted(mh);
            let mat_name_addr = ee_ge_mat_name(&*mat).addr();
            let name = if mat_name_addr != 0 { cppobj::ustr(mat_name_addr).text_bytes().to_vec() } else { Vec::new() };
            let texture_filename = if self.texture_filenames != 0 {
                let slot = cppobj::str_at(self.texture_filenames, mat_idx);
                if slot != 0 {
                    cppobj::ustr(slot).text_bytes().to_vec()
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
            let mut lod_ranges = Vec::with_capacity(lod_count as usize);
            for lod in 0..lod_count {
                lod_ranges.push((
                    ee_ge_mat_get(mat, EeGeMatField::PolygonStart, lod),
                    ee_ge_mat_get(mat, EeGeMatField::PolygonLength, lod),
                ));
            }
            let c = core::slice::from_raw_parts(ee_ge_mat_color(mat), 3);
            materials.push(LoadedMaterial {
                name,
                texture_filename,
                texture_index: ee_ge_mat_get(mat, EeGeMatField::TextureIndex, 0),
                lod_ranges,
                vertex_start: ee_ge_mat_get(mat, EeGeMatField::VertexStart, 0),
                vertex_count: ee_ge_mat_get(mat, EeGeMatField::VertexLength, 0),
                diffuse: [c[0], c[1], c[2]],
                opacity: ee_ge_mat_opacity(mat),
                ..LoadedMaterial::default()
            });
        }
        let frame_boxes = self
            .frame_boxes()
            .iter()
            .map(|b| ModelBounds {
                min: [b.bottom_left_front.x, b.bottom_left_front.y, b.bottom_left_front.z],
                max: [b.top_right_back.x, b.top_right_back.y, b.top_right_back.z],
            })
            .collect();
        let internal_transforms = self.internal_transforms().iter().map(|t| t.m).collect();
        LoadedNode {
            mesh,
            name: key.name.clone(),
            key: key.clone(),
            center: self.center(),
            frame_radii: self.frame_radii().to_vec(),
            frame_boxes,
            internal_transforms,
            lods,
            materials,
            frame_count: self.frame_count(),
            vertex_count: self.vertex_count(),
            sub_models: Vec::new(),
        }
    }
}

fn with_initialized_renderer<R>(f: impl FnOnce(&mut crate::renderer::Renderer) -> R) -> Option<R> {
    #[cfg(not(test))]
    {
        crate::gx::ffi::with_initialized_renderer(f)
    }
    #[cfg(test)]
    {
        tests::with_initialized_test_renderer(f)
    }
}

fn with_active_renderer<R>(f: impl FnOnce(&mut crate::renderer::Renderer) -> R) -> Option<R> {
    #[cfg(not(test))]
    {
        crate::gx::ffi::with_active_renderer(f)
    }
    #[cfg(test)]
    {
        tests::with_active_test_renderer(f)
    }
}

#[cfg(test)]
#[path = "modobj_tests.rs"]
pub(crate) mod tests;
