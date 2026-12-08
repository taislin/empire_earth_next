//! The persistent helpers' file layer (game core lane, round 9): an `FSFile`'s typed reads and writes with the
//! overload the C++ called, each one case of EESaveLoad.cpp's `EECore9OpC` ([`super::EeGameCpp`]'s lane C section).
//! A value crosses by its address (a member's, as the C++ read into it, or a Rust local's), so the bytes in the file
//! are the C++'s own: `unsigned long` and `long` as 4 bytes on every data model (FSFile's `Read(long&)` and
//! `Write(const long&)`), `float`, `bool`, `unsigned short`, `signed char`, `unsigned char` as themselves.
//!
//! The bodies over it: [`super::persist_world`] (EEPWorldHelper.cpp), [`super::persist_save`] (EESaveLoad.cpp,
//! EEGameStateLoader.cpp), [`super::persist_parts`] (the players', header's, multiplayer, calamity and checksum chunks).

use std::ffi::c_void;

use ee_base::fs::spec::EeFsMemFileObj;
use ee_base::fs::{CppFile, FsFile};
use ee_base::math::types::Ge3DPoint;
use ee_render::geval::values::{ee_ge_3d_point_load, ee_ge_3d_point_save};
use ee_render::gfx::ffi_manager::EeGfxEffectManager;

use super::persist_save::{
    PS_TAG_CALAMITIES, PS_TAG_CAMERA, PS_TAG_CHECKSUM, PS_TAG_EFFECTS, PS_TAG_ENVIRONMENT, PS_TAG_MAP,
    PS_TAG_MULTIPLAYER, PS_TAG_PLAYERS, PS_TAG_SCENARIO, PS_TAG_SEED, PS_TAG_WORLD,
};
use super::P;

/// `kErrorOK`.
pub(super) const PF_OK: i64 = 0;
/// `kErrorFailed`.
pub(super) const PF_FAILED: i64 = 9;
/// `kErrorBeyondEnd`.
pub(super) const PF_BEYOND_END: i64 = 0xa;

/// An `FSFile*` (any of its kinds: the memory file of a save, a file spec).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pf(pub P);

// (c_long/c_ulong: 32 bits on Windows, 64 on LP64)
#[allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref)]
impl Pf {
    fn f(self) -> CppFile {
        CppFile(self.0 as *mut c_void)
    }
    fn mut_ref<'a, T>(v: *mut T) -> &'a mut T {
        // SAFETY: `v` is a valid value (the callers' contract)
        super::records::at_head_mut(v as usize, 0)
    }
    /// `Read(unsigned long&)`
    pub fn read_ulong(self, v: *mut u32) -> i64 {
        self.f().read_u32(Self::mut_ref(v)) as i64
    }
    /// `Read(long&)`
    pub fn read_long(self, v: *mut i32) -> i64 {
        self.f().read_i32(Self::mut_ref(v)) as i64
    }
    /// `Read(unsigned short&)`
    pub fn read_u16(self, v: &mut u16) -> i64 {
        self.f().read_u16(v) as i64
    }
    /// `Read(signed char&)`
    pub fn read_i8(self, v: &mut i8) -> i64 {
        let mut b = *v as u8;
        let r = self.f().read_u8(&mut b);
        *v = b as i8;
        r as i64
    }
    /// `Read(unsigned char&)`
    pub fn read_u8(self, v: &mut u8) -> i64 {
        self.f().read_u8(v) as i64
    }
    /// `Read(float&)`
    pub fn read_f32(self, v: *mut f32) -> i64 {
        self.f().read_f32(Self::mut_ref(v)) as i64
    }
    /// `Read(bool&)`
    pub fn read_bool(self, v: *mut bool) -> i64 {
        self.f().read_bool(Self::mut_ref(v)) as i64
    }
    /// `Read(char*, length, read)`: the result and the count read
    pub fn read_chars(self, out: *mut u8, len: u32) -> (i64, u32) {
        // SAFETY: `out` is valid for `len` bytes (the callers' contract)
        let (r, n) = self.f().read_text(super::slice_from_raw_mut(out, len as usize));
        (r as i64, n)
    }
    /// `Write(const unsigned long&)` (4 bytes)
    pub fn write_ulong(self, v: u32) -> i64 {
        self.f().write_i32(v as u32 as i32) as i64
    }
    /// `Write(const long&)` (4 bytes)
    pub fn write_long(self, v: i32) -> i64 {
        self.f().write_i32(v as i32) as i64
    }
    /// `Write(const unsigned short&)`
    pub fn write_u16(self, v: u16) -> i64 {
        self.f().write_u16(v) as i64
    }
    /// `Write(const signed char&)`
    pub fn write_i8(self, v: i8) -> i64 {
        self.f().write_u8(v as u8) as i64
    }
    /// `Write(const unsigned char&)`
    pub fn write_u8(self, v: u8) -> i64 {
        self.f().write_u8(v) as i64
    }
    /// `Write(const float&)`
    pub fn write_f32(self, v: f32) -> i64 {
        self.f().write_f32(v) as i64
    }
    /// `Write(const bool&)`
    pub fn write_bool(self, v: bool) -> i64 {
        self.f().write_bool(v) as i64
    }
    /// `Write(const char*, length, written)`
    pub fn write_chars(self, data: &[u8]) -> i64 {
        self.f().write_text(data).0 as i64
    }
    /// `Write(const char*, length, written)`: the result and the count written
    pub fn write_chars_count(self, data: &[u8]) -> (i64, u32) {
        let (r, n) = self.f().write_text(data);
        (r as i64, n)
    }
    /// `Open(access)`
    pub fn open(self, access: i64) -> i64 {
        self.f().open(access as u32) as i64
    }
    /// `Close()`
    pub fn close(self) -> i64 {
        self.f().close() as i64
    }
    /// `GetIsOpen()`
    pub fn is_open(self) -> bool {
        self.f().is_open()
    }
}

/// A Rust callback the loaded game runs at its first tick (`EEAfterLoad`): `run(data)`, which owns `data`.
pub fn after_load(run: extern "C" fn(usize), data: usize) {
    crate::physics::ee_physics_after_load_call(false, run, data);
}

// ------------------------------------------------------------------------- the saved-game persistents by kind
// (player/tech round 10: was EESaveLoad.cpp's EEPersistentCall, a C++ switch on the tag over these bodies)

/// `EEPTGeneric<unsigned long>` (ee/EEPersistentTemplates.h): the seed chunk.
#[repr(C)]
struct SeedChunk {
    tag: i32,
    value: u32,
}

/// `EEPTRestorable<GE3DPoint>`: the camera chunk.
#[repr(C)]
struct CameraChunk {
    tag: i32,
    value: Ge3DPoint,
}

/// `EEPChecksum` (EEPersistent, ESChecksum; player/tech round 13: a Rust allocation): the tag, the Rust set.
#[repr(C)]
struct ChecksumChunk {
    tag: i32,
    rust: *mut ee_base::error::checksum::EeErrorChecksum,
}

/// `EEPTPRestorable<T>`: a chunk holding a restorable game object (the map, scenario, effects, environment; player/
/// tech round 13: a Rust allocation, the object made and deleted by its C++ class: Empire Earth.cpp's St cases).
#[repr(C)]
struct ObjectChunk {
    tag: i32,
    object: *mut c_void,
    owned: bool,
}

/// `EEPWorldHelper` (ee/EEPWorldHelper.h): the tag, the scenario manager, the plain members (EESaveLoad.cpp's
/// static_assert pins the offsets).
#[repr(C)]
struct WorldChunk {
    tag: i32,
    scenario: P,
    fields: super::persist_world::EePWorldHelperFields,
}

/// The chunks Rust allocates (player/tech round 11: were C++ `new`s): the seed (`EEPTGeneric<unsigned long>`), the
/// camera (`EEPTRestorable<GE3DPoint>`), the world (`EEPWorldHelper`; `from_world`: the game's, else empty) and the
/// multiplayer (`EEPMultiplayerHelper`: its tag alone).
pub fn new_seed(value: u32) -> P {
    Box::into_raw(Box::new(SeedChunk { tag: PS_TAG_SEED as i32, value })) as P
}
pub fn new_camera(value: Ge3DPoint) -> P {
    Box::into_raw(Box::new(CameraChunk { tag: PS_TAG_CAMERA as i32, value })) as P
}
pub fn new_world(from_world: bool) -> P {
    let p = Box::into_raw(Box::new(WorldChunk { tag: PS_TAG_WORLD as i32, scenario: 0, fields: Default::default() }));
    if from_world {
        super::persist_world::ee_gamecpp_pwh_from_world(p.cast(), super::records::g_world() as *mut c_void);
    } else {
        super::persist_world::ee_gamecpp_pwh_init(p.cast());
    }
    p as P
}
pub fn new_multiplayer() -> P {
    Box::into_raw(Box::new(PS_TAG_MULTIPLAYER as i32)) as P
}

/// `new EEPChecksum(verbose)`: an empty checksum chunk.
pub fn new_checksum(verbose: bool) -> P {
    let rust = Box::into_raw(Box::new(ee_base::error::checksum::EeErrorChecksum::new(verbose)));
    Box::into_raw(Box::new(ChecksumChunk { tag: PS_TAG_CHECKSUM as i32, rust })) as P
}

/// A checksum chunk's set (`static_cast<ESChecksum*>(chunk)->mRust`).
pub fn checksum_rust(p: P) -> *mut ee_base::error::checksum::EeErrorChecksum {
    super::records::at_head_mut::<ChecksumChunk>(p, 0).rust
}

/// A checksum chunk as an `ESChecksum*` (for the C++ calls that take one: the address of its set's pointer).
pub fn checksum_object(p: P) -> P {
    p + std::mem::offset_of!(ChecksumChunk, rust)
}

/// The delete op of the object a template chunk of tag `tag` holds.
fn delete_object_for_tag(tag: i64, object: P) {
    match tag {
        PS_TAG_MAP => {
            super::app_direct_ops::st_delete_map(object);
        }
        PS_TAG_SCENARIO => {
            super::app_direct_ops::st_delete_scenario(object);
        }
        PS_TAG_EFFECTS => {
            super::app_direct_ops::st_delete_effects(object);
        }
        PS_TAG_ENVIRONMENT => super::delete_environment(object),
        _ => {}
    }
}

fn new_object_for_tag(tag: i64) -> P {
    match tag {
        PS_TAG_MAP => super::map_more::map_new_empty() as P,
        PS_TAG_SCENARIO => super::new_scenario_manager(),
        PS_TAG_EFFECTS => Box::into_raw(Box::new(ee_render::gfx::ffi_manager::ee_gfx_manager_new())) as P,
        PS_TAG_ENVIRONMENT => super::app_direct_ops::st_new_environment_manager(),
        _ => 0,
    }
}

/// `new EEPTPRestorable<T>(object, tag)`: a template chunk holding (and owning) `object`.
pub fn new_object_chunk(tag: i64, object: P) -> P {
    Box::into_raw(Box::new(ObjectChunk { tag: tag as i32, object: object as *mut c_void, owned: true })) as P
}

/// `FSPersistentList::RegisterPersistent` of the prototypes Rust allocates (EERegisterPersistents' seed, camera, world
/// and multiplayer).
pub fn register_prototype(tag: i64) {
    let p = match tag {
        PS_TAG_SEED => new_seed(0),
        PS_TAG_CAMERA => new_camera(Ge3DPoint::default()),
        PS_TAG_WORLD => new_world(false),
        PS_TAG_PLAYERS => super::persist_parts::new_players(false),
        PS_TAG_CALAMITIES => super::persist_parts::new_calamities(),
        PS_TAG_CHECKSUM => new_checksum(true),
        PS_TAG_MAP | PS_TAG_SCENARIO | PS_TAG_EFFECTS | PS_TAG_ENVIRONMENT => new_object_chunk(tag, 0),
        _ => new_multiplayer(),
    };
    // SAFETY: newly allocated persistent prototype
    register_persistent(p as *mut c_void);
}

const _: () = assert!(
    std::mem::offset_of!(SeedChunk, value) == size_of::<i32>()
        && std::mem::offset_of!(CameraChunk, value) == size_of::<i32>()
        && std::mem::offset_of!(ObjectChunk, object) == size_of::<usize>()
        && std::mem::offset_of!(ObjectChunk, owned) == 2 * size_of::<usize>()
        && std::mem::offset_of!(WorldChunk, scenario) == size_of::<usize>()
        && std::mem::offset_of!(WorldChunk, fields) == 2 * size_of::<usize>()
);

/// A template chunk's object (`EEPTPRestorable<T>::mObject`).
fn object(p: *mut c_void) -> *mut c_void {
    chunk_object(p as P) as *mut c_void
}

/// `EEEffectManager::mRust` (its one member, at offset 0: no vtable; EESaveLoad.cpp's static_assert).
fn effects_rust(m: *mut c_void) -> *mut EeGfxEffectManager {
    *super::records::at_head_mut::<*mut EeGfxEffectManager>(m as P, 0)
}

/// A saved-game persistent's tag (`EEPersistent::mTagID`, its kind); 0 for none.
pub fn ee_gamecpp_persistent_tag(p: *mut c_void) -> i32 {
    tag_of(p as P)
}

/// A live (or NULL) saved-game persistent's tag.
pub fn tag_of(p: P) -> i32 {
    if p == 0 {
        0
    } else {
        *super::records::at_head_mut::<i32>(p, 0)
    }
}

/// A loaded persistent's scenario manager (`EEPTPRestorable<EEScenarioManager>::mObject`), or 0 for another kind.
pub fn scenario_object(p: P) -> P {
    if tag_of(p) as i64 != PS_TAG_SCENARIO {
        return 0;
    }
    chunk_object(p)
}

/// A seed chunk's value (`EEPTGeneric<unsigned long>::mValue`).
pub fn seed_value(p: P) -> u32 {
    super::records::at_head_mut::<SeedChunk>(p, 0).value
}

/// A camera chunk's point (`EEPTRestorable<GE3DPoint>::mValue`).
pub fn camera_value(p: P) -> Ge3DPoint {
    super::records::at_head_mut::<CameraChunk>(p, 0).value
}

/// A template chunk's object (`EEPTPRestorable<T>::mObject`).
pub fn chunk_object(p: P) -> P {
    super::records::at_head_mut::<ObjectChunk>(p, 0).object as P
}

/// A template chunk lets its object go (`mOwned = false`: its delete keeps the object).
pub fn chunk_unown(p: P) {
    super::records::at_head_mut::<ObjectChunk>(p, 0).owned = false;
}

/// `CreateDefault` by kind (FSPersistentList's prototypes; kFSCppCalls, lle/FSMemoryFile.h): a new default object
/// of the persistent's kind; NULL for none or an unknown tag.
///
/// # Safety
/// `p` is NULL or a live `EEPersistent`.
pub fn ee_gamecpp_persistent_create_default(p: *mut c_void) -> *mut c_void {
    let tag = ee_gamecpp_persistent_tag(p) as i64;
    (match tag {
        _ if p.is_null() => 0,
        PS_TAG_CHECKSUM => new_checksum(true),
        PS_TAG_SEED => new_seed(0),
        PS_TAG_CAMERA => new_camera(Ge3DPoint::default()),
        PS_TAG_MAP | PS_TAG_SCENARIO | PS_TAG_EFFECTS | PS_TAG_ENVIRONMENT => {
            new_object_chunk(tag, new_object_for_tag(tag))
        }
        PS_TAG_PLAYERS => super::persist_parts::new_players(false),
        PS_TAG_WORLD => new_world(false),
        PS_TAG_MULTIPLAYER => new_multiplayer(),
        PS_TAG_CALAMITIES => super::persist_parts::new_calamities(),
        _ => 0,
    }) as *mut c_void
}

/// `EEPTGeneric<unsigned long>`'s Load or Save: the value as 4 bytes; 0xe for a short read or write.
fn seed_io(p: *mut c_void, file: *mut c_void, save: bool) -> i32 {
    let chunk = super::records::at_head_mut::<SeedChunk>(p as P, 0);
    let mut bytes = (chunk.value as u32).to_le_bytes();
    let f = Pf(file as P);
    let (r, n) = if save {
        f.write_chars_count(&bytes)
    } else {
        let (r, read) = f.read_chars(bytes.as_mut_ptr(), 4);
        chunk.value = u32::from_le_bytes(bytes);
        (r, read)
    };
    if r == PF_OK && n != 4 {
        0xe
    } else {
        r as i32
    }
}

/// `Load` (`save` false) or `Save` by kind: the persistent's own body over a file; 0 for none or an unknown tag.
fn persistent_io(p: *mut c_void, major: u32, minor: u32, file: *mut c_void, save: bool) -> i32 {
    use super::fx_world::{ee_gamecpp_fw_load, ee_gamecpp_fw_save};
    use super::map_more::{ee_gamecpp_mx_load, ee_gamecpp_mx_save};
    use super::persist_parts::*;
    use super::persist_world::{ee_gamecpp_pwh_load, ee_gamecpp_pwh_save};
    use super::weather::{ee_gamecpp_env_load, ee_gamecpp_env_save};
    use ee_sim::scenario::entry::{ee_scenario_en_manager_load, ee_scenario_en_manager_save};
    if p.is_null() {
        return 0;
    }
    match ee_gamecpp_persistent_tag(p) as i64 {
        PS_TAG_CHECKSUM if save => pc_save(p as P, Pf(file as P)),
        PS_TAG_CHECKSUM => pc_load(p as P, Pf(file as P)),
        PS_TAG_SEED => seed_io(p, file, save),
        PS_TAG_CAMERA if save => {
            ee_ge_3d_point_save(&super::records::at_head_mut::<CameraChunk>(p as P, 0).value, file)
        }
        PS_TAG_CAMERA => ee_ge_3d_point_load(&mut super::records::at_head_mut::<CameraChunk>(p as P, 0).value, file),
        PS_TAG_MAP if save => ee_gamecpp_mx_save(object(p), file, major, minor),
        PS_TAG_MAP => ee_gamecpp_mx_load(object(p), file, major, minor),
        PS_TAG_SCENARIO if save => ee_scenario_en_manager_save(object(p), file, major, minor),
        PS_TAG_SCENARIO => ee_scenario_en_manager_load(object(p), file, major, minor),
        PS_TAG_EFFECTS if save => ee_gamecpp_fw_save(effects_rust(object(p)), file, major, minor),
        PS_TAG_EFFECTS => ee_gamecpp_fw_load(effects_rust(object(p)), file, major, minor),
        PS_TAG_ENVIRONMENT if save => ee_gamecpp_env_save(object(p), file),
        PS_TAG_ENVIRONMENT => ee_gamecpp_env_load(object(p), file),
        PS_TAG_PLAYERS if save => ee_gamecpp_pph_save(p, major, minor, file),
        PS_TAG_PLAYERS => ee_gamecpp_pph_load(p, major, minor, file),
        PS_TAG_WORLD if save => ee_gamecpp_pwh_save(p, major, minor, file),
        PS_TAG_WORLD => ee_gamecpp_pwh_load(p, major, minor, file),
        PS_TAG_MULTIPLAYER if save => pmh_save(major, minor, Pf(file as P)),
        PS_TAG_MULTIPLAYER => pmh_load(major, minor, Pf(file as P)),
        PS_TAG_CALAMITIES if save => pch_save(major, minor, Pf(file as P)),
        PS_TAG_CALAMITIES => pch_load(p as P, major, minor, Pf(file as P)),
        _ => 0,
    }
}

/// `delete` by kind (a template chunk deletes its object when it owns it); nothing for NULL or an unknown tag.
///
/// # Safety
/// `p` is NULL or a live `EEPersistent` made by this module's `new_*` (or persist_parts.rs'); it is gone after the
/// call.
/// Deletes a persistent object handle.
pub(crate) fn delete_handle(p: P) {
    if p == 0 {
        return;
    }
    let tag = ee_gamecpp_persistent_tag(p as *mut c_void) as i64;
    match tag {
        PS_TAG_CHECKSUM => {
            let chunk = super::take_boxed::<ChecksumChunk>(p);
            if !chunk.rust.is_null() {
                drop(super::take_boxed::<ee_base::error::checksum::EeErrorChecksum>(chunk.rust as P));
            }
        }
        PS_TAG_SEED => drop(super::take_boxed::<SeedChunk>(p)),
        PS_TAG_CAMERA => drop(super::take_boxed::<CameraChunk>(p)),
        PS_TAG_MAP | PS_TAG_SCENARIO | PS_TAG_EFFECTS | PS_TAG_ENVIRONMENT => {
            // `~EEPTPRestorable`: the object deleted when the chunk owns it
            let chunk = super::take_boxed::<ObjectChunk>(p);
            if chunk.owned && !chunk.object.is_null() {
                delete_object_for_tag(tag, chunk.object as P);
            }
        }
        PS_TAG_PLAYERS => super::persist_parts::delete_players(p),
        PS_TAG_WORLD => drop(super::take_boxed::<WorldChunk>(p)),
        PS_TAG_MULTIPLAYER => drop(super::take_boxed::<i32>(p)),
        PS_TAG_CALAMITIES => super::persist_parts::delete_calamities(p),
        _ => {}
    }
}

/// `delete` by kind (a template chunk deletes its object when it owns it); nothing for NULL or an unknown tag.
///
/// # Safety
/// `p` is NULL or a live `EEPersistent` made by this module's `new_*` (or `persist_parts.rs`); it is gone after the
/// call.
pub unsafe fn ee_gamecpp_persistent_delete(p: *mut c_void) {
    delete_handle(p as P);
}

// ------------------------------------------------------------------------- the memory files Rust makes

/// A memory file Rust makes and frees (`new FSMemoryFile(block_size, true, block_count)`, an `FSMemoryFile` laid out
/// as [`EeFsMemFileObj`]; player/tech round 12: were EESaveLoad.cpp's PsMemFileNew/PsMemFileNew1000/PsMemFileDelete):
/// the startup volume and directory, open and empty. Freed on drop unless [`MemFile::into_raw`] gave it away.
pub struct MemFile(pub P);

impl MemFile {
    pub fn new(block_size: usize, block_count: usize) -> MemFile {
        Self::new_with(block_size, true, block_count)
    }

    pub fn new_with(block_size: usize, growable: bool, block_count: usize) -> MemFile {
        use ee_base::fs::spec::{TempSpec, EE_FS_KIND_MEMORY};
        use ee_base::ustring::EeUStringObj;
        let mut spec = TempSpec::startup().into_inner();
        spec.kind = EE_FS_KIND_MEMORY;
        let state = Box::into_raw(Box::new(ee_base::fs::EeFsMemFile::new(block_size, growable, block_count)));
        let temporary_file_name = EeUStringObj::new();
        MemFile(Box::into_raw(Box::new(EeFsMemFileObj { spec, temporary_file_name, state, owns_state: true })) as P)
    }

    /// `Load(inFile)`: the contents from a length-prefixed block of `file` (a C++ `FSFile*`).
    /// `new FSMemoryFile(state, owns_state)`: wraps an existing `EeFsMemFile*`.
    pub fn from_state(state: *mut c_void, owns_state: bool) -> MemFile {
        use ee_base::fs::spec::{TempSpec, EE_FS_KIND_MEMORY};
        use ee_base::ustring::EeUStringObj;
        let mut spec = TempSpec::startup().into_inner();
        spec.kind = EE_FS_KIND_MEMORY;
        let temporary_file_name = EeUStringObj::new();
        MemFile(
            Box::into_raw(Box::new(EeFsMemFileObj { spec, temporary_file_name, state: state.cast(), owns_state })) as P
        )
    }

    #[allow(clippy::mut_from_ref)]
    fn state(&self) -> &mut ee_base::fs::EeFsMemFile {
        let ptr = super::records::at_head_mut::<EeFsMemFileObj>(self.0, 0).state as P;
        super::records::at_head_mut(ptr, 0)
    }

    /// `Load(inFile)`: the contents from a length-prefixed block of `file` (a C++ `FSFile*`).
    pub fn load(&self, file: P) -> i64 {
        self.state().load_prefixed(&mut CppFile(file as *mut c_void)) as i64
    }
    /// `Save(outFile)`: the length, then the compacted contents, to `file`.
    pub fn save(&self, file: P) -> i64 {
        self.state().save_prefixed(&mut CppFile(file as *mut c_void)) as i64
    }

    /// The file, no longer freed here ([`MemFile::free`] frees it).
    pub fn into_raw(self) -> P {
        std::mem::ManuallyDrop::new(self).0
    }

    /// `delete` of a file [`MemFile::new`] made: its contents and temporary file, then the spec's open file.
    ///
    /// # Safety
    /// `p` came from [`MemFile::into_raw`] and is not used again.
    pub(crate) fn free_handle(p: P) {
        if p == 0 {
            return;
        }
        let EeFsMemFileObj { mut spec, mut temporary_file_name, state, owns_state } =
            *super::take_boxed::<EeFsMemFileObj>(p);
        exec_ps_mem(PsMemCmd::Finish(state, owns_state, &mut spec.stream, &temporary_file_name));
        super::wstr::free_fs_str(&mut temporary_file_name);
        drop(ee_base::fs::spec::TempSpec(spec));
    }

    /// Frees a `MemFile` handle returned by [`MemFile::into_raw`].
    ///
    /// # Safety
    /// `p` is 0 or a live `MemFile` handle not used after the call.
    pub unsafe fn free(p: P) {
        Self::free_handle(p);
    }
}

impl Drop for MemFile {
    fn drop(&mut self) {
        // SAFETY: made by `new`, freed once
        MemFile::free_handle(self.0);
    }
}

/// `FSPersistentList::RegisterPersistent(p)` in pure Rust (registers the Rust `EeFsCppCalls` table first).
fn register_persistent(p: *mut c_void) -> i32 {
    use ee_base::fs::cppobj::{ee_fs_cpp_register, EeFsCppCalls};
    use ee_base::fs::EeFsMemFile;

    fn new_mem_file(state: *mut EeFsMemFile) -> *mut c_void {
        MemFile::from_state(state.cast(), true).into_raw() as *mut c_void
    }
    unsafe fn load(p: *mut c_void, ma: u32, mi: u32, d: *mut EeFsMemFile) -> i32 {
        let mf = MemFile::from_state(d.cast(), false);
        persistent_io(p, ma, mi, mf.0 as *mut c_void, false)
    }
    unsafe fn save(p: *mut c_void, ma: u32, mi: u32, d: *mut EeFsMemFile) -> i32 {
        let mf = MemFile::from_state(d.cast(), false);
        persistent_io(p, ma, mi, mf.0 as *mut c_void, true)
    }

    static CALLS: EeFsCppCalls = EeFsCppCalls {
        new_mem_file,
        create_default: ee_gamecpp_persistent_create_default,
        load,
        save,
        tag: ee_gamecpp_persistent_tag,
        delete: ee_gamecpp_persistent_delete,
    };
    ee_fs_cpp_register(&CALLS);
    exec_ps_mem(PsMemCmd::Register(p))
}

enum PsMemCmd<'a> {
    Finish(*mut ee_base::fs::EeFsMemFile, bool, &'a mut *mut c_void, &'a ee_base::fs::spec::EeFsString),
    Register(*mut c_void),
}

fn exec_ps_mem(cmd: PsMemCmd<'_>) -> i32 {
    // SAFETY: live MemFile or Persistent prototype
    unsafe {
        match cmd {
            PsMemCmd::Finish(state, owns, stream, temp) => {
                ee_base::fs::ffi::ee_fs_mem_finish(state, owns, stream, temp);
                0
            }
            PsMemCmd::Register(p) => ee_base::fs::cppobj::ee_fs_persistent_register_object(p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_error_codes_are_the_engines() {
        assert_eq!((PF_OK, PF_FAILED, PF_BEYOND_END), (0, 9, 10));
    }
}
