//! `GEModelManager` as a whole Rust object (R4.3, seventh part; `texobj.rs` is its twin, GETextureManager): the cache of models by name (the original's
//! `std::map<UString, GEModel*>`, in `strcmp` order), the model search path (held), the lock and the memory footprint,
//! with every method of GEModelManager.cpp.
//!
//! The C++ `GEModelManager` stays the type the game and `GEModel` use (`gModelManager`, `GEModel::mManager`); its
//! methods are one-line forwarders and its only member is this object. Everything the original did to another object
//! goes through the C++ host (`GEModelManagerHost`), one operation per call the original made, in its order: the lock
//! (`TSCriticalSection`, recursive: a model's load may come back into its manager), the path's references, the models'
//! constructors, `SetSubModel`, `StoreLoaded`, `SizeOf`, `Verify`, `UReferenceCounter::Dereference` and reads of their
//! reference counts, the file lookup and the dump's lines. The models, files and paths are opaque addresses here.
//!
//! **Calls back in.** A host operation may call the manager again (a model's load may create models; a released
//! model's destructor releases textures, and a future one models): no Rust reference to the object lives across a host
//! call, and the cache is walked by key (the next name after the current one), so a walk goes on as the original's
//! `std::map` iterator did around an insertion or another entry's removal.

use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CStr};
use std::ops::Bound::{Excluded, Unbounded};

use crate::ge::managers::{self, NOT_FOUND, OK};

/// A call the managers make on another object (the C++ hosts `GEModelManagerHost` and `GETextureManagerHost`).
/// `obj`, `a`, `b` and `c` are the operation's arguments as each describes; the result is the call's.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeManOp {
    /// `TSScheduler::CreateCriticalSection(*(TSCriticalSection**)a)`: the lock into `a`; the result (`LockVerify`'s).
    LockCreate = 1,
    /// `TSScheduler::DestroyCriticalSection(obj)`.
    LockDestroy,
    /// `obj->Enter()`.
    LockEnter,
    /// `obj->Leave()`.
    LockLeave,
    /// `ESVERIFY_AT(a == keseOK, ...)`: the check of `LockCreate`'s result (each manager's own line).
    LockVerify,
    /// `obj->Reference()` (an `FSPath`).
    PathReference,
    /// `obj->Dereference()` (an `FSPath`).
    PathDereference,
    /// `obj->mReferenceCount` (a model or texture).
    RefCount,
    /// `obj->UReferenceCounter::Dereference()` (a model or texture).
    BaseDereference,
    /// `fprintf(*(FSFileSpec*)obj, "%s", a)`: the dump's heading or one of its lines (`a` a `const char*`).
    DumpText,
    /// `new GEModel(*a, UString(b), this)`: `a` the counts and flags (`EeGeModelCreate*`), `b` the created name
    /// (`const char*`).
    ModelNew = 20,
    /// `new GEModel(*a, *(const UString*)b, this)`: a sub-model named `b` (its parent's name, `ModelName`).
    ModelNewSub,
    /// `GEFindModelFile(obj, UString(a), *b, *c)`: `obj` the path, `a` the name (`const char*`), `b` the shared
    /// frames (`const EeGeSharedFrames*`), `c` the file's out pointer (`EeGeCemModel**`); the result.
    ModelFindFile,
    /// `new GEModel(this)`.
    ModelNewEmpty,
    /// `ee_ge_mod_store_loaded(obj's model, a, b's frames)`: `a` the file, `b` the shared frames
    /// (`const EeGeSharedFrames*`); the result.
    ModelStoreLoaded,
    /// `obj->SizeOf()`.
    ModelSizeOf,
    /// `obj->Verify()` (the result ignored, as the original did).
    ModelVerify,
    /// `ee_ge_cem_free(obj)`.
    ModelFreeFile,
    /// `&obj->GetName()` (a `const UString*`).
    ModelName,
    /// `obj->SetSubModel((GEModel*)a, b)`.
    ModelSetSub,
    /// `GEFindTextureFile(obj, UString(a), *c)`: `obj` the path, `a` the name (`const char*`), `c` the file's out
    /// pointer (`EeOfTexture**`); the result.
    TexFindFile = 40,
    /// `ee_of_texture_free(obj)`.
    TexFreeFile,
    /// `new GETexture(this)`.
    TexNew,
    /// `new GETexture(obj, this)` (`obj` a `GESurface*`).
    TexNewFromSurface,
    /// `obj->Load(a's file, *a's description, b, a's MIP maps, drop and frame format)`: `a` an `EeGeTexLoad*`, `b`
    /// the screen; the result.
    TexLoad,
    /// A field of the texture `obj` (`a` an `EeGeTexField`).
    TexGet,
    /// The field `a` (`EeGeTexField`) of the texture `obj` = `b`.
    TexSet,
    /// `obj->SetLogicalShift(a)`.
    TexSetLogicalShift,
    /// `obj->GetStage()`'s setting `a` (`EeGeTexStage`; the bias as its bits).
    TexStage,
    /// `obj->SetStage...(b, -1)` for the setting `a` (`EeGeTexStage`; the bias as its bits).
    TexSetStage,
    /// `obj->GetFrameTexture(a)`.
    TexFrame,
    /// `obj->Reference()`.
    TexReference,
    /// `obj->Dereference()` (`GETexture`'s: it may remove the texture from its manager).
    TexDereference,
    /// The description `a` (`GESurfaceDescription*`) given `obj->GetSurface()`'s pixel format, depth, volatility and
    /// 3D and transparency flags.
    TexSurfaceDescription,
    /// `obj->Recreate(a)` (`a` the screen); the result.
    TexRecreate,
    /// `obj->GetAllocatedSize()`.
    TexAllocatedSize,
    /// The texture pack's log line of `obj` named `a` with `b` MIP levels dropped (when `EE_TEXTURE_PACK_LOG` is set).
    TexPackLog,
}

/// The managers' calls that end in Rust, made here rather than through the C++ host (a test's fake host answers them
/// instead): the lock's (`TSScheduler::CreateCriticalSection`, `DestroyCriticalSection`, `Enter`, `Leave`: one call
/// each of ee_base's thread system; `LockVerify` checks a creation's result, always kErrorOK), a path's `Reference()`,
/// a model's or texture's `mReferenceCount` (read in place: `cppobj.rs`), the decoded files' frees and a loaded
/// model's store.
///
/// # Safety
/// The operation's arguments are as `EeGeManOp` describes.
pub(crate) unsafe fn direct_op(
    owner: *mut c_void,
    op: EeGeManOp,
    obj: usize,
    a: isize,
    b: isize,
    c: isize,
) -> Option<isize> {
    if cfg!(test) {
        return None;
    }
    use crate::ge::cppobj;
    use ee_base::ts::{ee_ts_section_enter, ee_ts_section_free, ee_ts_section_leave, ee_ts_section_new, EeTsSection};
    extern "C" {
        fn fputs(s: *const std::ffi::c_char, stream: *mut c_void) -> std::ffi::c_int;
    }
    match op {
        EeGeManOp::LockCreate => *(a as *mut usize) = ee_ts_section_new() as usize,
        EeGeManOp::LockVerify => {}
        EeGeManOp::LockDestroy => ee_ts_section_free(obj as *mut EeTsSection),
        EeGeManOp::LockEnter => ee_ts_section_enter(obj as *const EeTsSection),
        EeGeManOp::LockLeave => ee_ts_section_leave(obj as *const EeTsSection),
        EeGeManOp::PathReference => cppobj::reference(obj),
        EeGeManOp::PathDereference | EeGeManOp::BaseDereference => cppobj::release(obj),
        EeGeManOp::DumpText => {
            let stream = ee_base::fs::CppFile(obj as *mut c_void).as_file().as_spec().stream;
            if !stream.is_null() {
                fputs(a as *const std::ffi::c_char, stream);
            }
        }
        EeGeManOp::ModelNew => {
            let args = &*(a as *const EeGeModelCreate);
            let bytes = std::ffi::CStr::from_ptr(b as *const std::ffi::c_char).to_bytes();
            let mut name = cppobj::CppUString::from_bytes(bytes);
            let m = cppobj::made::model_make_counts(
                args.counts.as_ptr(),
                std::ptr::from_ref(&name).cast(),
                args.flags,
                owner,
            );
            name.free();
            return Some(m as isize);
        }
        EeGeManOp::ModelNewSub => {
            let args = &*(a as *const EeGeModelCreate);
            return Some(
                cppobj::made::model_make_counts(args.counts.as_ptr(), b as *const c_void, args.flags, owner) as isize
            );
        }
        EeGeManOp::ModelNewEmpty => return Some(cppobj::made::model_make_empty(owner) as isize),
        EeGeManOp::ModelFindFile => {
            let name = std::ffi::CStr::from_ptr(a as *const std::ffi::c_char).to_bytes();
            let entries: Vec<(u32, i32)> =
                crate::ge::model_ffi::EeGeSharedFrames::entries(b as *const crate::ge::model_ffi::EeGeSharedFrames)
                    .iter()
                    .map(|e| (e.frame, e.offset))
                    .collect();
            let (r, model) = crate::openformats::find::find_model_in_path(obj, name, &entries);
            *(c as *mut *mut crate::ge::model_store::CemModel) =
                model.map_or(std::ptr::null_mut(), |m| Box::into_raw(Box::new(m)));
            return Some(r as isize);
        }
        EeGeManOp::TexFindFile => {
            let name = std::ffi::CStr::from_ptr(a as *const std::ffi::c_char).to_bytes();
            let (r, tex, payload) = crate::openformats::find::find_texture_in_path(obj, name);
            let raw = match tex {
                Some(texture) => {
                    let raw = Box::into_raw(Box::new(texture));
                    if let Some(payload) = payload {
                        crate::gx::compressed::register(raw as usize, payload);
                    }
                    raw
                }
                None => std::ptr::null_mut(),
            };
            *(c as *mut *mut ee_base::png::PngTexture) = raw;
            return Some(r as isize);
        }
        EeGeManOp::TexNew => return Some(cppobj::made::texture_make(owner) as isize),
        EeGeManOp::TexNewFromSurface => {
            return Some(cppobj::made::texture_make_on_surface(obj as *mut c_void, owner) as isize);
        }
        EeGeManOp::RefCount => return Some(cppobj::reference_count(obj) as isize),
        EeGeManOp::TexFreeFile => crate::openformats::ffi::ee_of_texture_free(obj as *mut ee_base::png::PngTexture),
        EeGeManOp::ModelFreeFile => crate::ge::model_ffi::ee_ge_cem_free(obj as *mut crate::ge::model_store::CemModel),
        // a model's own Rust calls (GEModel's one-statement members: GetName, SetSubModel, SizeOf, Verify)
        EeGeManOp::ModelName => {
            let model = cppobj::counted(obj);
            return Some(crate::ge::modobj::ee_ge_mod_ptr(model, crate::ge::modobj::EeGeModPtr::Name) as isize);
        }
        EeGeManOp::ModelSetSub => {
            crate::ge::modobj::ee_ge_mod_set_sub_model(cppobj::counted(obj), a as *mut c_void, b as u32)
        }
        EeGeManOp::ModelSizeOf => {
            return Some((*cppobj::counted::<crate::ge::modobj::EeGeModel>(obj)).size_of() as isize)
        }
        EeGeManOp::ModelVerify => {
            (*cppobj::counted::<crate::ge::modobj::EeGeModel>(obj)).verify();
        }
        EeGeManOp::ModelStoreLoaded => {
            return Some(crate::ge::modobj::ee_ge_mod_store_loaded(
                cppobj::counted(obj),
                a as *const crate::ge::model_store::CemModel,
                b as *const crate::ge::model_ffi::EeGeSharedFrames,
            ) as isize)
        }
        _ => return None,
    }
    Some(0)
}

/// The C++ host: `owner` is the C++ manager the object belongs to.
pub type EeGeManHostFn =
    unsafe fn(owner: *mut c_void, op: EeGeManOp, obj: *mut c_void, a: isize, b: isize, c: isize) -> isize;

/// `CreateModel`'s and `CreateSubModel`'s counts (polygons, vertices, materials, tag points, frames, sub-models) and
/// flags: `EeGeManOp::ModelNew`'s `a`, which the C++ constructor takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeGeModelCreate {
    pub counts: [u32; 6],
    pub flags: u32,
}

/// The dump's line of a cached model or texture (`kind`) named `name` with reference count `count`, NUL-terminated
/// (the original's `"The %s %s file is loaded in memory with a reference count of %ld.\n"`).
pub(crate) fn dump_line(kind: &str, name: &[u8], count: i32) -> Vec<u8> {
    let mut line = b"The ".to_vec();
    line.extend(name.iter().copied().take_while(|&b| b != 0));
    line.extend(format!(" {kind} file is loaded in memory with a reference count of {count}.\n").into_bytes());
    line.push(0);
    line
}

/// The original's buffer for a created model's name (`char theBuffer[1024]`): the name is cut to 1,023 bytes.
const CREATED_NAME_CAPACITY: usize = 1024;

/// The cached models' memory budget. Past it, the least recently used file-loaded models with no reference beyond
/// the cache are released; a model still in use is never removed. The game reloads an evicted type from its file.
const MODEL_CACHE_BUDGET: u64 = 2 << 30;

/// The prefix of a made model's cache name (not loaded from a file, so it is never evicted by the budget).
const CREATED_MODEL_PREFIX: &[u8] = b"GEModelManager::CreateModel(";

/// The C string at `s` as bytes (empty for NULL).
///
/// # Safety
/// `s` is NULL or NUL-terminated.
pub(crate) unsafe fn c_bytes<'a>(s: *const c_char) -> &'a [u8] {
    if s.is_null() {
        &[]
    } else {
        CStr::from_ptr(s).to_bytes()
    }
}

/// `bytes` NUL-terminated (a name from a C string or the counters' format: no NUL inside).
pub(crate) fn c_string(bytes: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(bytes.len() + 1);
    v.extend(bytes.iter().copied().take_while(|&b| b != 0));
    v.push(0);
    v
}

/// The entry after `key` in `map` (the first for `None`): the walk of a `std::map` that its callees may change.
pub(crate) fn next_after(map: &BTreeMap<Vec<u8>, usize>, key: Option<&[u8]>) -> Option<(Vec<u8>, usize)> {
    match key {
        None => map.iter().next(),
        Some(k) => map.range::<[u8], _>((Excluded(k), Unbounded)).next(),
    }
    .map(|(k, v)| (k.clone(), *v))
}

/// The cache's eviction order: every file-loaded model, oldest `last_use` first (made models are kept).
fn trim_order(models: &BTreeMap<Vec<u8>, usize>, last_use: &BTreeMap<usize, u64>) -> Vec<(Vec<u8>, usize)> {
    let mut victims: Vec<(Vec<u8>, usize, u64)> = models
        .iter()
        .filter(|(key, _)| !key.starts_with(CREATED_MODEL_PREFIX))
        .map(|(key, &model)| (key.clone(), model, *last_use.get(&model).unwrap_or(&0)))
        .collect();
    victims.sort_by_key(|&(_, _, used)| used);
    victims.into_iter().map(|(key, model, _)| (key, model)).collect()
}

/// The model manager's dump heading.
const MODEL_DUMP_HEADER: &[u8] = b"\n\n*********Model Manager - Current Loaded Files In Memory*********\n\n\0";

/// The model manager.
pub struct EeGeModelManager {
    host: EeGeManHostFn,
    owner: *mut c_void,
    /// `mModels`: name -> model (the cache's reference).
    models: BTreeMap<Vec<u8>, usize>,
    /// `mPath` (referenced).
    path: usize,
    /// `mCriticalSection`.
    lock: usize,
    /// `mMemoryFootprint`: the file-loaded cached models' `SizeOf`s (the original's `unsigned long`).
    footprint: u32,
    /// The same footprint in 64 bits: the true total, which the trim's budget compares.
    cache_bytes: u64,
    /// The trim's budget (`MODEL_CACHE_BUDGET`; tests keep the golden replay untrimmed).
    budget: u64,
    /// The cache's least-recently-used order: model -> the `clock` at its last load (a hit or an insert).
    last_use: BTreeMap<usize, u64>,
    /// The clock `last_use` counts.
    clock: u64,
}

impl EeGeModelManager {
    /// A host call.
    ///
    /// # Safety
    /// The operation's arguments are as `EeGeManOp` describes.
    unsafe fn op(&self, op: EeGeManOp, obj: usize, a: isize, b: isize, c: isize) -> isize {
        if let Some(r) = direct_op(self.owner, op, obj, a, b, c) {
            return r;
        }
        (self.host)(self.owner, op, obj as *mut c_void, a, b, c)
    }

    /// Marks `model` as the most recently used cached model.
    fn touch(&mut self, model: usize) {
        self.clock = self.clock.wrapping_add(1);
        self.last_use.insert(model, self.clock);
    }

    /// Releases the least recently used file-loaded models that nobody else references until the cache is back under
    /// [`MODEL_CACHE_BUDGET`]. `keep` (the model just loaded, before its caller has taken its reference) and made
    /// models are never evicted. The lock is held by the caller.
    fn trim(&mut self, keep: usize) {
        if self.cache_bytes <= self.budget {
            return;
        }
        for (key, model) in trim_order(&self.models, &self.last_use) {
            if self.cache_bytes <= self.budget {
                break;
            }
            if model == keep || self.models.get(&key).copied() != Some(model) {
                continue;
            }
            // SAFETY: the cache's models are live and the lock is held
            let _ = unsafe { self.remove_entry(&key, model) };
        }
    }
    /// The cache's removal of `model` (named `key`) at its reference count: released and uncached when the cache's
    /// reference is the last; the decision's result.
    ///
    /// # Safety
    /// `model` is a live model.
    unsafe fn remove_entry(&mut self, key: &[u8], model: usize) -> i32 {
        let count = self.op(EeGeManOp::RefCount, model, 0, 0, 0) as u32;
        let (remove, result) = managers::remove_decision(count);
        if remove {
            let size = self.op(EeGeManOp::ModelSizeOf, model, 0, 0, 0) as u32;
            self.footprint = self.footprint.wrapping_sub(size);
            self.cache_bytes = self.cache_bytes.saturating_sub(size as u64);
            self.op(EeGeManOp::BaseDereference, model, 0, 0, 0);
            self.models.remove(key);
            self.last_use.remove(&model);
        }
        result
    }

    /// `VerifyModels`: every cached model's self check (results ignored).
    ///
    /// # Safety
    /// The manager's host and cached models are live.
    pub unsafe fn verify(&self) {
        self.op(EeGeManOp::LockEnter, self.lock, 0, 0, 0);
        let mut at: Option<Vec<u8>> = None;
        while let Some((key, model)) = next_after(&self.models, at.as_deref()) {
            self.op(EeGeManOp::ModelVerify, model, 0, 0, 0);
            at = Some(key);
        }
        self.op(EeGeManOp::LockLeave, self.lock, 0, 0, 0);
    }
}

/// `GEModelManager::GEModelManager(path)`: the object of the C++ manager `owner`.
///
/// # Safety
/// `host` serves `owner` until `ee_ge_modman_free`.
pub unsafe fn ee_ge_modman_new(host: EeGeManHostFn, owner: *mut c_void, path: *mut c_void) -> *mut EeGeModelManager {
    let path = path as usize;
    let mut mgr = Box::new(EeGeModelManager {
        host,
        owner,
        models: BTreeMap::new(),
        path,
        lock: 0,
        footprint: 0,
        cache_bytes: 0,
        budget: MODEL_CACHE_BUDGET,
        last_use: BTreeMap::new(),
        clock: 0,
    });
    if path != 0 {
        mgr.op(EeGeManOp::PathReference, path, 0, 0, 0);
    }
    let mut lock: usize = 0;
    let created = mgr.op(EeGeManOp::LockCreate, 0, std::ptr::from_mut(&mut lock) as isize, 0, 0);
    mgr.op(EeGeManOp::LockVerify, 0, created, 0, 0);
    mgr.lock = lock;
    Box::into_raw(mgr)
}

/// `~GEModelManager`.
///
/// # Safety
/// `p` is from `ee_ge_modman_new` (freed).
pub unsafe fn ee_ge_modman_free(p: *mut EeGeModelManager) {
    let mut mgr = Box::from_raw(p);
    ee_ge_modman_remove_all(&mut *mgr);
    if mgr.path != 0 {
        mgr.op(EeGeManOp::PathDereference, mgr.path, 0, 0, 0);
    }
    mgr.op(EeGeManOp::LockDestroy, mgr.lock, 0, 0, 0);
}

/// `CreateModel(polygons, vertices, materials, tag points, frames, sub-models, name, flags)`.
///
/// # Safety
/// `p` is live; `name` is NUL-terminated.
#[allow(clippy::too_many_arguments)] // the C++ member's arguments
pub unsafe fn ee_ge_modman_create(
    p: *mut EeGeModelManager,
    polygons: u32,
    vertices: u32,
    materials: u32,
    tag_points: u32,
    frames: u32,
    sub_models: u32,
    name: *const c_char,
    flags: u32,
) -> *mut c_void {
    let args = EeGeModelCreate { counts: [polygons, vertices, materials, tag_points, frames, sub_models], flags };
    let mgr = &mut *p;
    mgr.op(EeGeManOp::LockEnter, mgr.lock, 0, 0, 0);
    let mut created = managers::next_created_model_name(c_bytes(name));
    created.truncate(CREATED_NAME_CAPACITY - 1);
    let key = c_string(&created);
    let model = mgr.op(EeGeManOp::ModelNew, 0, std::ptr::from_ref(&args) as isize, key.as_ptr() as isize, 0) as usize;
    mgr.models.insert(key[..key.len() - 1].to_vec(), model);
    mgr.op(EeGeManOp::LockLeave, mgr.lock, 0, 0, 0);
    model as *mut c_void
}

/// `CreateSubModel(polygons, vertices, materials, tag points, frames, sub-models, flags, index, parent)`.
///
/// # Safety
/// `p` is live; `parent` a model.
#[allow(clippy::too_many_arguments)] // the C++ member's arguments
pub unsafe fn ee_ge_modman_create_sub(
    p: *mut EeGeModelManager,
    polygons: u32,
    vertices: u32,
    materials: u32,
    tag_points: u32,
    frames: u32,
    sub_models: u32,
    flags: u32,
    index: u32,
    parent: *mut c_void,
) -> *mut c_void {
    let args = EeGeModelCreate { counts: [polygons, vertices, materials, tag_points, frames, sub_models], flags };
    let mgr = &*p;
    let parent = parent as usize;
    mgr.op(EeGeManOp::LockEnter, mgr.lock, 0, 0, 0);
    let name = mgr.op(EeGeManOp::ModelName, parent, 0, 0, 0);
    let model = mgr.op(EeGeManOp::ModelNewSub, 0, std::ptr::from_ref(&args) as isize, name, 0) as usize;
    mgr.op(EeGeManOp::ModelSetSub, parent, model as isize, index as isize, 0);
    mgr.op(EeGeManOp::BaseDereference, model, 0, 0, 0);
    mgr.op(EeGeManOp::LockLeave, mgr.lock, 0, 0, 0);
    model as *mut c_void
}

/// `DumpAllLoadedMedia(file)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_modman_dump(p: *mut EeGeModelManager, file: *mut c_void) {
    let mgr = &*p;
    let file = file as usize;
    mgr.op(EeGeManOp::LockEnter, mgr.lock, 0, 0, 0);
    mgr.op(EeGeManOp::DumpText, file, MODEL_DUMP_HEADER.as_ptr() as isize, 0, 0);
    let mut at: Option<Vec<u8>> = None;
    while let Some((key, model)) = next_after(&mgr.models, at.as_deref()) {
        let count = mgr.op(EeGeManOp::RefCount, model, 0, 0, 0) as i32;
        let line = dump_line("model", &key, count);
        mgr.op(EeGeManOp::DumpText, file, line.as_ptr() as isize, 0, 0);
        at = Some(key);
    }
    mgr.op(EeGeManOp::LockLeave, mgr.lock, 0, 0, 0);
}

/// `LoadModel(name, shared)`: `shared` the frames the model shares (the original's `std::map<unsigned long, long>`).
///
/// # Safety
/// `p` is live; `name` is NUL-terminated; `shared` is live.
pub unsafe fn ee_ge_modman_load(
    p: *mut EeGeModelManager,
    name: *const c_char,
    shared: *const crate::ge::model_ffi::EeGeSharedFrames,
) -> *mut c_void {
    let mgr = &mut *p;
    let textures = shared.cast_mut().cast::<c_void>();
    mgr.op(EeGeManOp::LockEnter, mgr.lock, 0, 0, 0);
    let key = c_bytes(name).to_vec();
    let mut model = 0;
    if let Some(&cached) = mgr.models.get(&key) {
        model = cached;
        mgr.touch(model);
    } else {
        let mut file: usize = 0;
        let path = mgr.path;
        let found = mgr.op(
            EeGeManOp::ModelFindFile,
            path,
            name as isize,
            textures as isize,
            std::ptr::from_mut(&mut file) as isize,
        ) as i32;
        if found == OK {
            model = mgr.op(EeGeManOp::ModelNewEmpty, 0, 0, 0, 0) as usize;
            let stored = mgr.op(EeGeManOp::ModelStoreLoaded, model, file as isize, textures as isize, 0);
            if stored as i32 == OK {
                mgr.models.insert(key, model);
                mgr.touch(model);
                let size = mgr.op(EeGeManOp::ModelSizeOf, model, 0, 0, 0) as u32;
                mgr.footprint = mgr.footprint.wrapping_add(size);
                mgr.cache_bytes = mgr.cache_bytes.saturating_add(size as u64);
                mgr.trim(model);
            } else {
                mgr.op(EeGeManOp::BaseDereference, model, 0, 0, 0);
                model = 0;
            }
            mgr.op(EeGeManOp::ModelFreeFile, file, 0, 0, 0);
        }
    }
    mgr.op(EeGeManOp::LockLeave, mgr.lock, 0, 0, 0);
    model as *mut c_void
}

/// `RemoveAllModels`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_modman_remove_all(p: *mut EeGeModelManager) -> i32 {
    let mgr = &mut *p;
    let mut result = OK;
    mgr.op(EeGeManOp::LockEnter, mgr.lock, 0, 0, 0);
    let mut at: Option<Vec<u8>> = None;
    while let Some((key, model)) = next_after(&mgr.models, at.as_deref()) {
        let decision = mgr.remove_entry(&key, model);
        if decision != OK {
            result = decision;
        }
        at = Some(key);
    }
    mgr.op(EeGeManOp::LockLeave, mgr.lock, 0, 0, 0);
    result
}

/// `RemoveModel(model)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_modman_remove(p: *mut EeGeModelManager, model: *mut c_void) -> i32 {
    let mgr = &mut *p;
    let model = model as usize;
    let mut result = NOT_FOUND;
    mgr.op(EeGeManOp::LockEnter, mgr.lock, 0, 0, 0);
    let mut at: Option<Vec<u8>> = None;
    while let Some((key, cached)) = next_after(&mgr.models, at.as_deref()) {
        if cached == model {
            result = mgr.remove_entry(&key, model);
            break;
        }
        at = Some(key);
    }
    mgr.op(EeGeManOp::LockLeave, mgr.lock, 0, 0, 0);
    result
}

/// `SetModelPath(path)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_modman_set_path(p: *mut EeGeModelManager, path: *mut c_void) {
    let mgr = &mut *p;
    let path = path as usize;
    let old = mgr.path;
    if old != 0 {
        mgr.op(EeGeManOp::PathDereference, old, 0, 0, 0);
    }
    mgr.path = path;
    if path != 0 {
        mgr.op(EeGeManOp::PathReference, path, 0, 0, 0);
    }
}

#[cfg(test)]
#[path = "manobj_tests.rs"]
pub(crate) mod tests;
