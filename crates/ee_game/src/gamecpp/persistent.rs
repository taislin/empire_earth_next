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
use super::{h, O, P};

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
    /// `Read(unsigned long&)`
    pub fn read_ulong(self, v: *mut u32) -> i64 {
        // SAFETY: `v` is a valid value (the callers' contract)
        self.f().read_u32(unsafe { &mut *v }) as i64
    }
    /// `Read(long&)`
    pub fn read_long(self, v: *mut i32) -> i64 {
        // SAFETY: as `read_ulong`
        self.f().read_i32(unsafe { &mut *v }) as i64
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
        // SAFETY: as `read_ulong`
        self.f().read_f32(unsafe { &mut *v }) as i64
    }
    /// `Read(bool&)`
    pub fn read_bool(self, v: *mut bool) -> i64 {
        // SAFETY: as `read_ulong`
        self.f().read_bool(unsafe { &mut *v }) as i64
    }
    /// `Read(char*, length, read)`: the result and the count read
    pub fn read_chars(self, out: *mut u8, len: u32) -> (i64, u32) {
        // SAFETY: `out` is valid for `len` bytes (the callers' contract)
        let (r, n) = self.f().read_text(unsafe { std::slice::from_raw_parts_mut(out, len as usize) });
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
    // SAFETY: a live checksum chunk (the caller matched its tag)
    unsafe { (*(p as *const ChecksumChunk)).rust }
}

/// A checksum chunk as an `ESChecksum*` (for the C++ calls that take one: the address of its set's pointer).
pub fn checksum_object(p: P) -> P {
    p + std::mem::offset_of!(ChecksumChunk, rust)
}

/// The C++ class of the object a template chunk of tag `tag` holds: its new and delete (Empire Earth.cpp).
fn object_ops(tag: i64) -> Option<(O, O)> {
    Some(match tag {
        PS_TAG_MAP => (O::StNewEmptyMap, O::StDeleteMap),
        PS_TAG_SCENARIO => (O::StNewScenarioManager, O::StDeleteScenario),
        PS_TAG_EFFECTS => (O::StNewEffectManager, O::StDeleteEffects),
        PS_TAG_ENVIRONMENT => (O::StNewEnvironmentManager, O::StDeleteEnvironment),
        _ => return None,
    })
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
    h(O::PersistRegister, p, &[]);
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
///
/// # Safety
/// `p` is a live `EEPTPRestorable<T>`.
unsafe fn object(p: *mut c_void) -> *mut c_void {
    // SAFETY: the function's contract
    unsafe { (*(p as *const ObjectChunk)).object }
}

/// `EEEffectManager::mRust` (its one member, at offset 0: no vtable; EESaveLoad.cpp's static_assert).
///
/// # Safety
/// `m` is a live `EEEffectManager`.
unsafe fn effects_rust(m: *mut c_void) -> *mut EeGfxEffectManager {
    // SAFETY: the function's contract
    unsafe { *(m as *const *mut EeGfxEffectManager) }
}

/// A saved-game persistent's tag (`EEPersistent::mTagID`, its kind); 0 for none.
///
/// # Safety
/// `p` is NULL or a live `EEPersistent`.
pub unsafe extern "C" fn ee_gamecpp_persistent_tag(p: *mut c_void) -> i32 {
    if p.is_null() {
        return 0;
    }
    // SAFETY: the function's contract
    unsafe { *(p as *const i32) }
}

/// A live (or NULL) saved-game persistent's tag.
pub fn tag_of(p: P) -> i32 {
    // SAFETY: the callers hold a live persistent (or none)
    unsafe { ee_gamecpp_persistent_tag(p as *mut c_void) }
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
    // SAFETY: a live seed chunk (the caller matched its tag)
    unsafe { (*(p as *const SeedChunk)).value }
}

/// A camera chunk's point (`EEPTRestorable<GE3DPoint>::mValue`).
pub fn camera_value(p: P) -> Ge3DPoint {
    // SAFETY: a live camera chunk (the caller matched its tag)
    unsafe { (*(p as *const CameraChunk)).value }
}

/// A template chunk's object (`EEPTPRestorable<T>::mObject`).
pub fn chunk_object(p: P) -> P {
    // SAFETY: a live object chunk (the caller matched its tag)
    unsafe { object(p as *mut c_void) as P }
}

/// A template chunk lets its object go (`mOwned = false`: its delete keeps the object).
pub fn chunk_unown(p: P) {
    // SAFETY: a live object chunk (the caller matched its tag)
    unsafe { (*(p as *mut ObjectChunk)).owned = false }
}

/// `CreateDefault` by kind (FSPersistentList's prototypes; kFSCppCalls, lle/FSMemoryFile.h): a new default object
/// of the persistent's kind; NULL for none or an unknown tag.
///
/// # Safety
/// `p` is NULL or a live `EEPersistent`.
pub unsafe extern "C" fn ee_gamecpp_persistent_create_default(p: *mut c_void) -> *mut c_void {
    // SAFETY: the function's contract
    let tag = unsafe { ee_gamecpp_persistent_tag(p) } as i64;
    (match tag {
        _ if p.is_null() => 0,
        PS_TAG_CHECKSUM => new_checksum(true),
        PS_TAG_SEED => new_seed(0),
        PS_TAG_CAMERA => new_camera(Ge3DPoint::default()),
        PS_TAG_MAP | PS_TAG_SCENARIO | PS_TAG_EFFECTS | PS_TAG_ENVIRONMENT => match object_ops(tag) {
            Some((make, _)) => new_object_chunk(tag, super::hp(make, 0, &[])),
            None => 0,
        },
        PS_TAG_PLAYERS => super::persist_parts::new_players(false),
        PS_TAG_WORLD => new_world(false),
        PS_TAG_MULTIPLAYER => new_multiplayer(),
        PS_TAG_CALAMITIES => super::persist_parts::new_calamities(),
        _ => 0,
    }) as *mut c_void
}

/// `EEPTGeneric<unsigned long>`'s Load or Save: the value as 4 bytes; 0xe for a short read or write.
///
/// # Safety
/// `p` is a live seed chunk; `file` a live C++ `FSFile*`.
unsafe fn seed_io(p: *mut c_void, file: *mut c_void, save: bool) -> i32 {
    // SAFETY: the function's contract
    let chunk = unsafe { &mut *(p as *mut SeedChunk) };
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
///
/// # Safety
/// `p` is NULL or a live `EEPersistent`; `file` a live C++ `FSFile*`.
unsafe fn persistent_io(p: *mut c_void, major: u32, minor: u32, file: *mut c_void, save: bool) -> i32 {
    use super::fx_world::{ee_gamecpp_fw_load, ee_gamecpp_fw_save};
    use super::map_more::{ee_gamecpp_mx_load, ee_gamecpp_mx_save};
    use super::persist_parts::*;
    use super::persist_world::{ee_gamecpp_pwh_load, ee_gamecpp_pwh_save};
    use super::weather::{ee_gamecpp_env_load, ee_gamecpp_env_save};
    use ee_sim::scenario::entry::{ee_scenario_en_manager_load, ee_scenario_en_manager_save};
    if p.is_null() {
        return 0;
    }
    // SAFETY: the function's contract; each kind's own record and body
    unsafe {
        match ee_gamecpp_persistent_tag(p) as i64 {
            PS_TAG_CHECKSUM if save => ee_gamecpp_pc_save(p, file),
            PS_TAG_CHECKSUM => ee_gamecpp_pc_load(p, file),
            PS_TAG_SEED => seed_io(p, file, save),
            PS_TAG_CAMERA if save => ee_ge_3d_point_save(&(*(p as *const CameraChunk)).value, file),
            PS_TAG_CAMERA => ee_ge_3d_point_load(&mut (*(p as *mut CameraChunk)).value, file),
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
            PS_TAG_MULTIPLAYER if save => ee_gamecpp_pmh_save(major, minor, file),
            PS_TAG_MULTIPLAYER => ee_gamecpp_pmh_load(major, minor, file),
            PS_TAG_CALAMITIES if save => ee_gamecpp_pch_save(major, minor, file),
            PS_TAG_CALAMITIES => ee_gamecpp_pch_load(p, major, minor, file),
            _ => 0,
        }
    }
}

/// `delete` by kind (a template chunk deletes its object when it owns it); nothing for NULL or an unknown tag.
///
/// # Safety
/// `p` is NULL or a live `EEPersistent` made by this module's `new_*` (or persist_parts.rs'); it is gone after the
/// call.
pub unsafe extern "C" fn ee_gamecpp_persistent_delete(p: *mut c_void) {
    // SAFETY: the function's contract
    let tag = unsafe { ee_gamecpp_persistent_tag(p) } as i64;
    // SAFETY (each kind): made by its `new_*`, as the tag says
    unsafe {
        match tag {
            _ if p.is_null() => {}
            PS_TAG_CHECKSUM => {
                let chunk = Box::from_raw(p as *mut ChecksumChunk);
                if !chunk.rust.is_null() {
                    drop(Box::from_raw(chunk.rust));
                }
            }
            PS_TAG_SEED => drop(Box::from_raw(p as *mut SeedChunk)),
            PS_TAG_CAMERA => drop(Box::from_raw(p as *mut CameraChunk)),
            PS_TAG_MAP | PS_TAG_SCENARIO | PS_TAG_EFFECTS | PS_TAG_ENVIRONMENT => {
                // `~EEPTPRestorable`: the object deleted when the chunk owns it
                let chunk = Box::from_raw(p as *mut ObjectChunk);
                if let (true, Some((_, delete))) = (chunk.owned && !chunk.object.is_null(), object_ops(tag)) {
                    h(delete, chunk.object as P, &[]);
                }
            }
            PS_TAG_PLAYERS => super::persist_parts::delete_players(p as P),
            PS_TAG_WORLD => drop(Box::from_raw(p as *mut WorldChunk)),
            PS_TAG_MULTIPLAYER => drop(Box::from_raw(p as *mut i32)),
            PS_TAG_CALAMITIES => super::persist_parts::delete_calamities(p as P),
            _ => {}
        }
    }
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
        // SAFETY: the live memory file's Rust state
        unsafe { &mut *(*(self.0 as *const EeFsMemFileObj)).state }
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
    pub unsafe fn free(p: P) {
        if p == 0 {
            return;
        }
        // SAFETY: the function's contract
        let EeFsMemFileObj { mut spec, mut temporary_file_name, state, owns_state } =
            *unsafe { Box::from_raw(p as *mut EeFsMemFileObj) };
        // SAFETY: the file's live parts (~FSMemoryFile, then ~UString, then ~FSFileSpec with ~FSFile's strings)
        unsafe {
            ee_base::fs::ffi::ee_fs_mem_finish(state, owns_state, &mut spec.stream, &temporary_file_name);
            temporary_file_name.free();
        }
        drop(ee_base::fs::spec::TempSpec(spec));
    }
}

impl Drop for MemFile {
    fn drop(&mut self) {
        // SAFETY: made by `new`, freed once
        unsafe { MemFile::free(self.0) };
    }
}

/// `FSPersistentList::RegisterPersistent(p)` in pure Rust (registers the Rust `EeFsCppCalls` table first).
///
/// # Safety
/// `p` is a live persistent object prototype from `persistent.rs`.
pub unsafe fn register_persistent(p: *mut c_void) -> i32 {
    use ee_base::fs::cppobj::{ee_fs_cpp_register, ee_fs_persistent_register_object, EeFsCppCalls};
    use ee_base::fs::EeFsMemFile;

    unsafe extern "C" fn new_mem_file(state: *mut EeFsMemFile) -> *mut c_void {
        MemFile::from_state(state.cast(), true).into_raw() as *mut c_void
    }
    unsafe extern "C" fn load(p: *mut c_void, ma: u32, mi: u32, d: *mut EeFsMemFile) -> i32 {
        let mf = MemFile::from_state(d.cast(), false);
        persistent_io(p, ma, mi, mf.0 as *mut c_void, false)
    }
    unsafe extern "C" fn save(p: *mut c_void, ma: u32, mi: u32, d: *mut EeFsMemFile) -> i32 {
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
    // SAFETY: `CALLS` is `'static` and `p` is a live persistent object
    unsafe {
        ee_fs_cpp_register(&CALLS);
        ee_fs_persistent_register_object(p)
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
