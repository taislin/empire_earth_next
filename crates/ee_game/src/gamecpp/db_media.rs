//! The database's media tables in Rust (game core lane, round 10; was EETerrainTable.cpp, EEButtonObject.cpp,
//! EEAnimal.cpp): the db loaders' read of a counted record file, the terrains (their load, the mesh textures' use
//! count and attach, the list-box previews, the dump), the cliff terrains, the button images (their load, the
//! texture's use count and reload) and the animal types (their load with their media and
//! sounds). The records and their copies are ee_data's (tables.rs), the use count pattern is ee_data's media.rs.
//!
//! Game core round 27: the objects are Rust allocations ([`EeGameTerrain`], [`EeGameCliff`], [`EeGameButton`],
//! [`EeGameAnimal`], [`EeGameTerrainColor`]); their C++ classes are views over them (never constructed in C++), and
//! the C++ calls the bodies made (textures, files, media) are ee_base's and ee_render's functions on the
//! objects' Rust parts (EEDataTextFile.cpp, which held their cases, is gone). The use counts' lock is one Rust
//! section (was that unit's `sDatabaseLock`).

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::cell::Cell;
use std::ffi::c_void;

use ee_base::math::types::GeColor;
use ee_base::ustring::EeUStringObj;
use ee_data::db_tables::{animals, buttons, cliff_terrains, terrain_colors, terrains};
use ee_data::media::{self, EeDataMediaLock, EeDataMediaUse};
use ee_data::tables::{
    ee_data_animal_from_record, ee_data_animal_record_size, ee_data_button_from_record, ee_data_button_record_size,
    ee_data_cliff_terrain_from_record, ee_data_cliff_terrain_record_size, ee_data_terrain_from_record,
    ee_data_terrain_record_size, terrain_default, terrain_texture_file, EeDataAnimalFields, EeDataAnimalMedia,
    EeDataButtonFields, EeDataCliffTerrainFields, EeDataName, EeDataTerrainExtra, EeDataTerrainFields,
};
use ee_render::ge::cppobj::surface_logical_size;
use ee_render::ge::texobj::EeGeTextureDescription;
use ee_render::ge::texobj_tex::{ee_ge_tex_get, ee_ge_tex_set_frame, EeGeTexVal, EeGeTexture};
use ee_render::gfx::raster::EeGfxTextureLoad;
use ee_render::renderer::terrain_state::{TerrainRender, TerrainTextureSet, TextureSetId};
use ee_render::renderer::textures::AnimatedTextureId;

use super::db_text::{file_close, file_open_read, file_read};
use super::persistent::Pf;
use super::rast::{tex_mip_bias, tex_reference, tex_stage, TexStage};
use super::P;

/// `kErrorOK`.
const DB_OK: i64 = 0;
/// LoadTexture's status for a missing button texture.
const DB_NO_TEXTURE: i32 = 3;
/// The texture stages' values (rust/render/gestate.h).
const DB_STAGE_MODULATE: i64 = 2;
const DB_ADDRESSING_CLAMP: i64 = 0;
const DB_MIP_NONE: i64 = 0;
const DB_MIP_POINT: i64 = 1;
const DB_MIP_LINEAR: i64 = 2;
/// The colour palette (the original's .tga as PNG: RUST_PLAN D9).
const DB_PALETTE: &std::ffi::CStr = c"textures\\ColorPalette.png";
/// The terrain texture file name's room (the original's 256-byte buffer, its NUL included).
const DB_TEXTURE_NAME_ROOM: usize = 256;

// ---- the objects (Rust allocations; their C++ classes, ee/EEDatabaseTables.h, ee/EEButtonObject.h, ee/EEAnimal.h,
// ee/EETerrainColorTable.h, derive from these records and are never constructed in C++)

/// `EETerrainTable`'s members after its records.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeGameTerrainMembers {
    pub mName: EeUStringObj,
    /// The lead string: the texture file, numbered _1 .. _n.
    pub mTextureName: EeUStringObj,
    pub mColor: GeColor,
    /// Reserved for the original terrain record layout. The editor owns its decoded thumbnails.
    pub mPreviewTexture: *mut c_void,
    /// The renderer's textures, `[mColumns * row + column]` (mRows * mColumns; empty while unloaded).
    pub mTextures: Vec<Option<AnimatedTextureId>>,
    /// The textures numbered over the table.
    pub mFirstTexture: i32,
    /// The mesh's texture set index.
    pub mTextureSetID: i32,
    /// Ambient unit class indices in the order defined by the terrain record.
    pub mUnitClasses: Box<[i32]>,
}

/// An `EETerrainTable` (db\dbterrain.dat's row): the record, the use count, the members.
#[repr(C)]
pub struct EeGameTerrain {
    pub fields: EeDataTerrainFields,
    pub usage: EeDataMediaUse,
    pub members: EeGameTerrainMembers,
}

/// `EECliffTerrainTable`'s members after its record.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeGameCliffMembers {
    pub mName: EeUStringObj,
}

/// An `EECliffTerrainTable` (db\dbcliffterrain.dat's row).
#[repr(C)]
pub struct EeGameCliff {
    pub fields: EeDataCliffTerrainFields,
    pub members: EeGameCliffMembers,
}

/// `EEButtonObject`'s members after its records.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeGameButtonMembers {
    /// The texture file's name.
    pub mName: EeUStringObj,
    /// The texture (a `GETexture*`, referenced; NULL while unloaded).
    pub mTexture: *mut c_void,
}

/// An `EEButtonObject` (db\dbbuttons.dat's row).
#[repr(C)]
pub struct EeGameButton {
    pub fields: EeDataButtonFields,
    pub usage: EeDataMediaUse,
    pub members: EeGameButtonMembers,
}

/// `EEAnimal`'s members after its record.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeGameAnimalMembers {
    /// Its media (an `EEMedia*`, loaded; NULL for none).
    pub mMedia: *mut c_void,
    /// Its sounds and list (Rust's).
    pub mLists: *mut c_void,
}

/// An `EEAnimal` (db\dbanimals.dat's row).
#[repr(C)]
pub struct EeGameAnimal {
    pub fields: EeDataAnimalFields,
    pub members: EeGameAnimalMembers,
}

/// An animal's lists (were its `std::vector`s): the record's positive list values (`mL04`, which nothing reads) and
/// its loaded sounds (`mSounds`, `EEMedia*`s).
#[derive(Default)]
struct AnimalLists {
    list: Vec<i32>,
    sounds: Vec<P>,
}

/// An `EETerrainColorTable` (one colour of the terrain palette).
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeGameTerrainColor {
    pub mColor: GeColor,
}

/// A new string handle (`UString()`).
fn new_string() -> EeUStringObj {
    EeUStringObj::new()
}

/// `EEDbCopyName(name, from)`: the record's name copied in (`Copy(text, 0, length, 0, true)`).
fn copy_name(name: &mut EeUStringObj, from: &EeDataName) {
    let b = from.as_bytes();
    if !b.is_empty() {
        if let Some(r) = name.as_record_mut() {
            r.assign_bytes(b);
            r.compact();
        }
    }
}

// ---- the record files and the use count

/// EEDbReadLeadRecords: opens the file, reads the count, calls `begin(count)` (false: no records), then for every
/// record `lead(index)` and `each(index, bytes)`; a failed read still hands the buffer on, and with `stop_on_error`
/// the loop ends after that record. Returns the last read status.
pub(super) fn read_records(
    file: P,
    size: usize,
    begin: &mut dyn FnMut(u32) -> bool,
    lead: &mut dyn FnMut(u32),
    each: &mut dyn FnMut(u32, &[u8]),
    stop_on_error: bool,
) -> i64 {
    let mut record = vec![0u8; size];
    let mut count: u32 = 0;
    file_open_read(file);
    let mut result = Pf(file).read_ulong(&mut count);
    if result == DB_OK && begin(count) {
        for i in 0..count {
            lead(i);
            let mut read: u32 = 0;
            result = file_read(file, &mut record, &mut read);
            each(i, &record);
            if stop_on_error && result != DB_OK {
                break;
            }
        }
    }
    file_close(file);
    result
}

fn lock_enter(lock: *mut c_void) {
    super::records::at_head_mut::<ee_base::ts::EeTsSection>(lock as P, 0).enter(&ee_base::ts::PlatHost);
}

fn lock_leave(lock: *mut c_void) {
    super::records::at_head_mut::<ee_base::ts::EeTsSection>(lock as P, 0).leave(&ee_base::ts::PlatHost);
}

fn lock_sleep() {
    ee_base::plat_core::time::PlatSleep(1);
}

/// The terrains' and buttons' lock (was EEDataTextFile.cpp's `sDatabaseLock`), made on first use and kept.
fn tables_lock() -> *mut c_void {
    static LOCK: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *LOCK.get_or_init(|| ee_base::ts::ee_ts_section_new() as usize) as *mut c_void
}

/// The tables' lock as the use count's lock.
fn media_lock() -> EeDataMediaLock {
    EeDataMediaLock { lock: tables_lock(), enter: lock_enter, leave: lock_leave, sleep: lock_sleep }
}

/// Stop at the first NUL in a database texture name.
fn before_nul(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())]
}

/// fprintf(file, "%s", text) on a media dump file (its stream).
fn print(file: P, text: &[u8]) {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let stream = super::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(file, 0).stream;
    super::fwrite_bytes(stream as P, &text[..end]);
}

fn use_count(usage: &EeDataMediaUse) -> u32 {
    usage.count()
}

// ---- the textures and surfaces (their C++ objects' Rust parts)

enum DbGeCmd {
    TexOp(P, Option<EeGeTexVal>, bool),
    SurfaceSize(P, bool),
}

fn exec_ge(cmd: DbGeCmd) -> isize {
    // SAFETY: live GE texture and surface objects managed by the database media tables
    unsafe {
        match cmd {
            DbGeCmd::TexOp(texture, val, set_frame_zero) => {
                let t = tex(texture);
                if let Some(v) = val {
                    ee_ge_tex_get(t, v)
                } else if set_frame_zero {
                    ee_ge_tex_set_frame(t, 0);
                    0
                } else {
                    ee_render::ge::texobj_tex::ee_ge_tex_dereference(t);
                    0
                }
            }
            DbGeCmd::SurfaceSize(surface, height) => surface_logical_size(surface, height) as isize,
        }
    }
}

fn tex_op(texture: P, val: Option<EeGeTexVal>, set_frame_zero: bool) -> isize {
    exec_ge(DbGeCmd::TexOp(texture, val, set_frame_zero))
}

/// `texture->Dereference()` (its manager's count; LLE/UI round 12's GETexture::Dereference).
pub(crate) fn tex_dereference(texture: P) {
    tex_op(texture, None, false);
}

/// A texture's Rust object.
fn tex(texture: P) -> *mut EeGeTexture {
    super::cppobj_counted::<EeGeTexture>(texture)
}

fn surface_size(surface: P, height: bool) -> u32 {
    exec_ge(DbGeCmd::SurfaceSize(surface, height)) as u32
}

/// `gTexturePixelDepth`.
fn pixel_depth() -> u32 {
    super::records::settings().mTextureBitDepth as u32
}

/// The primary surface's width on the game's screen (`gRasterizer->GetPrimarySurface(gScreenIndex)->GetWidth()`).
fn screen_width() -> u32 {
    surface_size(super::rast::rast().primary_surface() as P, false)
}

// ---- the terrains

/// Read-only editor data captured as each terrain loads. No terrain pointers
/// escape or need to stay live while the editor inspects its ambient classes.
pub(crate) struct TerrainAmbient {
    pub(crate) color_type: i32,
    pub(crate) chance: i32,
    pub(crate) ambients_only: bool,
    pub(crate) classes: Box<[i32]>,
    name_id: i32,
}

impl TerrainAmbient {
    fn capture(terrain: &EeGameTerrain) -> Self {
        Self {
            color_type: terrain.fields.mColorType,
            chance: terrain.fields.mAmbientUnitChance,
            ambients_only: terrain.fields.mIsAmbientsOnly,
            classes: terrain.members.mUnitClasses.clone(),
            name_id: terrain.fields.mNameID,
        }
    }

    pub(crate) fn class(&self, index: i32) -> Option<i32> {
        self.classes.get(index as usize).copied()
    }
}

type TerrainTable = Vec<Option<std::sync::Arc<TerrainAmbient>>>;
static TERRAIN_AMBIENT: std::sync::RwLock<TerrainTable> = std::sync::RwLock::new(Vec::new());

pub(crate) fn editor_terrain(index: i32) -> Option<std::sync::Arc<TerrainAmbient>> {
    TERRAIN_AMBIENT.read().unwrap().get(index as usize)?.clone()
}

/// `EETerrainTable::Get(i)->mAmbientUnitChance` (0 if out of range).
pub(super) fn terrain_ambient_chance(i: i32) -> i32 {
    editor_terrain(i).map_or(0, |terrain| terrain.chance)
}

fn terrain_obj<'a>(t: P) -> &'a mut EeGameTerrain {
    super::records::at_head_mut(t, 0)
}

/// `EETerrainTable::Get`: the loaded terrain at an index (`(unsigned long)` of it), 0 past the table or for a negative
/// id.
pub(super) fn terrain_get(i: i32) -> P {
    let t = terrains().at(i as u32 as usize) as P;
    if t != 0 && terrain_obj(t).fields.mID >= 0 {
        t
    } else {
        0
    }
}

/// Capture the ambient classes in table order before the editor starts loading or unloading media.
#[cfg(not(test))]
pub(crate) fn editor_terrain_media(index: i32) -> Option<(usize, i32, Box<[i32]>)> {
    let handle = terrain_get(index);
    if handle == 0 {
        return None;
    }
    let terrain = editor_terrain(index)?;
    Some((handle, terrain.name_id, terrain.classes.clone()))
}

pub(super) fn terrain_texture_set_id(t: P) -> i32 {
    terrain_obj(t).members.mTextureSetID
}

pub(super) fn terrain_set_texture_set_id(t: P, id: i32) {
    terrain_obj(t).members.mTextureSetID = id;
}

pub(crate) fn terrain_color_at(i: u32) -> [f32; 3] {
    let entry = terrain_colors().at(i as usize) as *const EeGameTerrainColor;
    // SAFETY: live terrain color entry in the table
    let c = super::records::at_head_mut::<EeGameTerrainColor>(entry as P, 0).mColor;
    [c.red, c.green, c.blue]
}

/// `EETerrainTable::Get(i)->mColor`.
#[cfg_attr(test, allow(dead_code))]
pub(super) fn terrain_color(i: i32) -> GeColor {
    terrain_obj(terrain_get(i)).members.mColor
}

/// A terrain's record (`EETerrainTable`'s base).
pub(super) fn terrain_fields<'a>(t: P) -> &'a mut EeDataTerrainFields {
    &mut terrain_obj(t).fields
}

/// The terrain colours' count (`EETerrainColorTable::GetCount`).
pub(super) fn terrain_color_count() -> u32 {
    terrain_colors().len() as u32
}

/// `EETerrainColorTable::Get(i) != NULL`.
pub(super) fn terrain_color_exists(i: u32) -> bool {
    !terrain_colors().at(i as usize).is_null()
}

/// The terrains' count (`EETerrainTable::GetNumTables`).
pub(super) fn terrains_len() -> u32 {
    terrains().len() as u32
}

/// `gDefaultTerrain`, as the host's 64-bit answer.
pub(super) fn default_terrain() -> i64 {
    super::globals::get!(gDefaultTerrain) as i64
}

/// `gFirstCliffTerrain`.
pub(super) fn first_cliff_terrain() -> i32 {
    super::globals::get!(gFirstCliffTerrain)
}

/// The cliff terrains' count (`EETerrainTable::GetNumCliffTerrains`).
pub(super) fn cliff_count() -> u32 {
    cliff_terrains().len() as u32
}

/// `EETerrainTable::GetCliff(i)`: the cliff terrain at an index.
pub(super) fn cliff_get(i: u32) -> P {
    cliff_terrains().at(i as usize) as P
}

/// A cliff terrain's record (`sCliffTable[i]`; None for an empty row or past the table).
pub(super) fn cliff_fields(i: u32) -> Option<EeDataCliffTerrainFields> {
    let c = cliff_terrains().at(i as usize);
    // SAFETY: a listed cliff terrain (its record first)
    (!c.is_null()).then(|| super::records::at_head_mut::<EeGameCliff>(c as P, 0).fields)
}

/// Each nonzero range is inclusive. Repeated classes affect the editor's
/// random selection, so preserve overlaps and the order of the three ranges.
fn ambient_classes(extra: &EeDataTerrainExtra) -> Box<[i32]> {
    extra
        .first
        .into_iter()
        .zip(extra.last)
        .filter(|&(first, last)| first != 0 && last != 0)
        .flat_map(|(first, last)| first..=last)
        .map(|id| id as i32)
        .collect()
}

/// `new EETerrainTable`: the record's defaults, no textures, no classes.
fn terrain_new() -> P {
    let fields = terrain_default();
    let t = Box::new(EeGameTerrain {
        fields,
        usage: EeDataMediaUse::default(),
        members: EeGameTerrainMembers {
            mName: new_string(),
            mTextureName: new_string(),
            mColor: GeColor { red: 1.0, green: 1.0, blue: 1.0 },
            mPreviewTexture: std::ptr::null_mut(),
            mTextures: Vec::new(),
            mFirstTexture: 0,
            mTextureSetID: 0,
            mUnitClasses: Box::default(),
        },
    });
    Box::into_raw(t) as P
}

/// Release the native strings. The terrain owns its textures and ambient class list.
fn terrain_delete(t: P) {
    if t == 0 {
        return;
    }
    let mut t = super::take_boxed::<EeGameTerrain>(t);
    let m = &mut t.members;
    super::wstr::free_narrow(&mut m.mName);
    super::wstr::free_narrow(&mut m.mTextureName);
}

/// The terrain's texture of index `i` (`mTextures[i]`; none while unloaded).
fn texture_at(t: P, i: i32) -> Option<AnimatedTextureId> {
    terrain_obj(t).members.mTextures.get(i as u32 as usize).copied().flatten()
}

/// EETerrainTable::Load(FSFileSpec*): the terrains read (each after its texture file name), their textures numbered
/// over the table, the first named one the default terrain.
pub fn ee_gamecpp_db_terrain_load(file: *mut c_void) -> i32 {
    let file = file as P;
    super::globals::set!(gDefaultTerrain, -1);
    let base = Cell::new(0 as i32);
    let terrain = Cell::new(0 as P);
    read_records(
        file,
        ee_data_terrain_record_size(),
        &mut |count| {
            terrains().resize(count as usize);
            *TERRAIN_AMBIENT.write().unwrap() = vec![None; count as usize];
            true
        },
        &mut |_| {
            let t = terrain_new();
            terrain.set(t);
            let m = &mut terrain_obj(t).members;
            m.mFirstTexture = base.get();
            if let Some(name) = m.mTextureName.as_record_mut() {
                ee_base::ustring::ustring_load(name, &mut ee_base::fs::CppFile(file as *mut c_void));
            }
        },
        &mut |i, record| {
            let t = terrain.get();
            let mut extra = EeDataTerrainExtra::default();
            ee_data_terrain_from_record(record, terrain_fields(t), &mut extra);
            let terrain = terrain_obj(t);
            let m = &mut terrain.members;
            copy_name(&mut m.mName, &extra.name);
            m.mUnitClasses = ambient_classes(&extra);
            m.mColor = GeColor { red: extra.color[0], green: extra.color[1], blue: extra.color[2] };
            let fields = terrain.fields;
            if super::globals::get!(gDefaultTerrain) == -1 && m.mName.length() > 0 && fields.mID != -1 {
                super::globals::set!(gDefaultTerrain, fields.mID);
            }
            terrains().set(i as usize, t as *mut c_void);
            if let Some(slot) = TERRAIN_AMBIENT.write().unwrap().get_mut(i as usize) {
                *slot = Some(std::sync::Arc::new(TerrainAmbient::capture(terrain)));
            }
            base.set(base.get().wrapping_add(fields.mNumTextures));
        },
        false,
    ) as i32
}

/// EETerrainTable::Unload: every terrain's textures released, the terrains destroyed, the table emptied.
pub fn ee_gamecpp_db_terrain_unload() {
    let count = terrains().len();
    for i in 0..count {
        let t = terrains().at(i) as P;
        if t == 0 {
            continue;
        }
        for texture in terrain_obj(t).members.mTextures.iter().flatten() {
            super::ro_models::release_loaded(*texture);
        }
        terrain_delete(t);
    }
    terrains().resize(0);
    TERRAIN_AMBIENT.write().unwrap().clear();
}

/// EETerrainTable::DumpAllLoadedMedia: each referenced terrain and each with a list-box preview.
pub fn ee_gamecpp_db_terrain_dump(file: *mut c_void) {
    let file = file as P;
    print(file, b"\n\n**********Terrain Table*********\n\n");
    let count = terrains().len() as u32;
    for i in 0..count {
        let t = terrain_get(i as i32);
        if t == 0 {
            continue;
        }
        let o = terrain_obj(t);
        let uses = use_count(&o.usage);
        if uses > 0 {
            let mut line = b"\t".to_vec();
            line.extend(o.members.mName.bytes());
            line.extend(format!(" has a media count of {}\n", uses as i32).bytes());
            print(file, &line);
        }
    }
}

/// Sets the terrain's textures (columns mirrored) into a texture set.
fn attach(t: P, set: &mut TerrainTextureSet) {
    let f = *terrain_fields(t);
    for y in 0..f.mRows {
        for x in 0..f.mColumns {
            let texture = texture_at(t, f.mColumns.wrapping_mul(y).wrapping_add(x));
            set.set((f.mColumns - x - 1) as u32, y as u32, texture);
        }
    }
}

/// EETerrainTable::Load(GETerrainMesh&) (`load`) and Unload(GETerrainMesh&): the first reference loads the textures
/// and attaches them to the map's terrain's texture set (`render`'s); the last detaches and releases them.
pub fn ee_gamecpp_db_terrain_mesh(terrain: *mut c_void, render: &mut TerrainRender, load: bool) {
    let t = terrain as P;
    let lock = media_lock();
    let usage = &terrain_obj(t).usage;
    let id = TextureSetId(terrain_obj(t).members.mTextureSetID as u32);
    if load {
        let load_step = || {
            ee_gamecpp_db_terrain_textures(t as *mut c_void);
            0
        };
        let after = || {
            if let Some(set) = render.texture_set_mut(id) {
                attach(t, set);
            }
        };
        media::acquire(usage, &lock, load_step, after, false);
    } else {
        let unload = || {
            let f = *terrain_fields(t);
            if let Some(set) = render.texture_set_mut(id) {
                for y in 0..f.mRows {
                    for x in 0..f.mColumns {
                        set.set(x as u32, y as u32, None);
                    }
                }
            }
            for texture in std::mem::take(&mut terrain_obj(t).members.mTextures).into_iter().flatten() {
                super::ro_models::release_loaded(texture);
            }
            true
        };
        media::release(usage, &lock, unload);
    }
}

/// EETerrainTable::AttachTextures: the loaded textures (columns mirrored) into a texture set, once any load is done.
pub fn ee_gamecpp_db_terrain_attach(terrain: *mut c_void, texture_set: &mut TerrainTextureSet) {
    let t = terrain as P;
    let lock = media_lock();
    let usage = &terrain_obj(t).usage;
    let attach_step = || {
        if use_count(usage) > 0 {
            attach(t, texture_set);
        }
    };
    media::locked(usage, &lock, attach_step);
}

/// EETerrainTable::LoadTexture: one terrain texture (the renderer's, R4.5b step 5 part 2) with its terrain stage
/// modes (modulated, clamped, MIP bias -1; the filters are the terrain pass's sampler's). One use of it, released
/// with the terrain's textures.
pub fn ee_gamecpp_db_terrain_texture(terrain: *mut c_void, name: &str) -> Option<AnimatedTextureId> {
    let mip = if super::global_objects::with_pref(|p| p.mTrilinearFilter) { DB_MIP_LINEAR } else { DB_MIP_POINT };
    let load = EeGfxTextureLoad {
        pixel_depth: pixel_depth(),
        mip_levels_to_drop: super::records::settings().mTerrainMIPLevelsToDrop as u32,
        frame_format: 0,
        volatility: 1,
        use_pack: true,
        has_alpha: terrain_fields(terrain as P).mHasAlpha,
        mip_maps: true,
        alpha_mode: DB_STAGE_MODULATE as u32,
        color_mode: DB_STAGE_MODULATE as u32,
        min_filter: 1,
        mag_filter: 1,
        mip_filter: mip as u32,
        mip_bias: -1.0,
        addressing: DB_ADDRESSING_CLAMP as u32,
    };
    super::ro_models::load_animated(name, &load)
}

/// A terrain texture's file: the terrain's texture name numbered _n before its extension (the original's 256-byte
/// buffer: at most 255 bytes kept).
fn texture_file(t: P, n: i32) -> String {
    let mut file = terrain_texture_file(terrain_obj(t).members.mTextureName.bytes(), n);
    file.truncate(DB_TEXTURE_NAME_ROOM - 1);
    String::from_utf8_lossy(before_nul(&file)).into_owned()
}

/// The terrain list shows the first unit button for ambient-only terrain, otherwise texture 1.
pub(crate) fn terrain_preview_name(t: P) -> Option<String> {
    // The shipped database uses Windows paths even on Unix. The PNG pack uses lowercase stems.
    let stem = |name: &str| {
        let file = name.rsplit(['\\', '/']).next()?;
        Some(std::path::Path::new(file).file_stem()?.to_str()?.to_ascii_lowercase())
    };
    let terrain = terrain_obj(t);
    if !terrain.fields.mIsAmbientsOnly || terrain.members.mUnitClasses.is_empty() {
        return stem(&texture_file(t, 1));
    }
    let first = terrain.members.mUnitClasses[0];
    let class = crate::tech_tree::objects::class_at(i64::from(first));
    if class == 0 {
        return None;
    }
    let button = super::records::uc_links(class).mButton.raw();
    if button == 0 {
        return None;
    }
    stem(&String::from_utf8_lossy(button_obj(button).members.mName.bytes()))
}

fn load_texture(t: P, n: i32) -> Option<AnimatedTextureId> {
    ee_gamecpp_db_terrain_texture(t as *mut c_void, &texture_file(t, n))
}

/// EETerrainTable::LoadTextures: every texture of the grid (numbered _n, from the last down).
pub fn ee_gamecpp_db_terrain_textures(terrain: *mut c_void) {
    let t = terrain as P;
    let f = *terrain_fields(t);
    let count = f.mRows.wrapping_mul(f.mColumns) as u32 as usize;
    terrain_obj(t).members.mTextures = (1..=count).rev().map(|n| load_texture(t, n as i32)).collect();
}

// ---- the cliff terrains

/// EECliffTerrainTable::Load: the cliff terrains (NULL for a row with a negative index); the first one noted.
pub fn ee_gamecpp_db_cliff_load(file: *mut c_void) -> i32 {
    let mut found = false;
    read_records(
        file as P,
        ee_data_cliff_terrain_record_size(),
        &mut |count| {
            cliff_terrains().resize(count as usize);
            true
        },
        &mut |_| {},
        &mut |i, record| {
            let mut cliff = Box::new(EeGameCliff {
                fields: EeDataCliffTerrainFields::default(),
                members: EeGameCliffMembers { mName: new_string() },
            });
            let mut name = EeDataName::default();
            let p = if ee_data_cliff_terrain_from_record(record, &mut cliff.fields, &mut name) {
                copy_name(&mut cliff.members.mName, &name);
                if !found {
                    super::globals::set!(gFirstCliffTerrain, i as i32);
                    found = true;
                }
                Box::into_raw(cliff) as *mut c_void
            } else {
                cliff_delete(Box::into_raw(cliff) as P);
                std::ptr::null_mut()
            };
            cliff_terrains().set(i as usize, p);
        },
        false,
    ) as i32
}

/// `delete cliff` (NULL: nothing).
fn cliff_delete(c: P) {
    if c != 0 {
        let mut c = super::take_boxed::<EeGameCliff>(c);
        super::wstr::free_narrow(&mut c.members.mName);
    }
}

/// EECliffTerrainTable::Unload: every cliff terrain destroyed, the table emptied; 0.
pub fn ee_gamecpp_db_cliff_unload() -> i32 {
    let count = cliff_terrains().len();
    for i in 0..count {
        cliff_delete(cliff_terrains().at(i) as P);
    }
    cliff_terrains().resize(0);
    0
}

// ---- the button images

/// Texture acquisition can mutate the media record independently of the
/// command palette. Publish only immutable row values to UI readers.
static BUTTON_FIELDS: std::sync::RwLock<std::collections::BTreeMap<P, EeDataButtonFields>> =
    std::sync::RwLock::new(std::collections::BTreeMap::new());

pub(crate) fn button_fields(button: P) -> Option<EeDataButtonFields> {
    BUTTON_FIELDS.read().unwrap().get(&button).copied()
}

/// Parse the complete record before exposing its identity to a tech node.
fn new_button(record: &[u8]) -> P {
    let mut button = Box::new(EeGameButton {
        fields: EeDataButtonFields::default(),
        usage: EeDataMediaUse::default(),
        members: EeGameButtonMembers { mName: new_string(), mTexture: std::ptr::null_mut() },
    });
    let name = ee_data_button_from_record(record, &mut button.fields);
    copy_name(&mut button.members.mName, &name);
    let fields = button.fields;
    let address = Box::into_raw(button) as P;
    BUTTON_FIELDS.write().unwrap().insert(address, fields);
    address
}

fn button_obj<'a>(b: P) -> &'a mut EeGameButton {
    super::records::at_head_mut(b, 0)
}

fn button_use<'a>(b: P) -> &'a EeDataMediaUse {
    &button_obj(b).usage
}

/// One mip level dropped at 800 pixels wide or less.
fn button_mip_drop() -> i32 {
    if screen_width() > 800 {
        0
    } else {
        1
    }
}

/// `delete button`: its texture released, its name freed (NULL: nothing).
fn button_delete(b: P) {
    if b == 0 {
        return;
    }
    BUTTON_FIELDS.write().unwrap().remove(&b);
    let mut o = super::take_boxed::<EeGameButton>(b);
    if !o.members.mTexture.is_null() {
        tex_dereference(o.members.mTexture as P);
    }
    super::wstr::free_narrow(&mut o.members.mName);
}

/// EEButtonObject::Load: the button images (stopping at the first read error).
pub fn ee_gamecpp_db_button_load(file: *mut c_void) -> i32 {
    read_records(
        file as P,
        ee_data_button_record_size(),
        &mut |count| {
            BUTTON_FIELDS.write().unwrap().clear();
            buttons().resize(count as usize);
            true
        },
        &mut |_| {},
        &mut |i, record| {
            let button = new_button(record);
            buttons().set(i as usize, button as *mut c_void);
        },
        true,
    ) as i32
}

/// EEButtonObject::Unload: every button image destroyed, the table emptied.
pub fn ee_gamecpp_db_button_unload() {
    let count = buttons().len();
    for i in 0..count {
        button_delete(buttons().at(i) as P);
    }
    buttons().resize(0);
}

/// EEButtonObject::DumpAllLoadedMedia: each referenced button image.
pub fn ee_gamecpp_db_button_dump(file: *mut c_void) {
    let file = file as P;
    print(file, b"\n\n**********Button Database Table*********\n\n");
    let count = buttons().len();
    for i in 0..count {
        let b = buttons().at(i) as P;
        if b != 0 && use_count(button_use(b)) > 0 {
            let mut line = b"\t".to_vec();
            line.extend(button_obj(b).members.mName.bytes());
            line.extend(format!(" (filename) has a media count of {}\n", use_count(button_use(b)) as i32).bytes());
            print(file, &line);
        }
    }
}

fn button_acquire(b: P) -> i32 {
    let lock = media_lock();
    let load = || ee_gamecpp_db_button_load_texture(b as *mut c_void);
    media::acquire(button_use(b), &lock, load, || {}, true)
}

fn button_release(b: P) -> i32 {
    let lock = media_lock();
    let unload = || {
        let m = &mut button_obj(b).members;
        tex_dereference(std::mem::replace(&mut m.mTexture, std::ptr::null_mut()) as P);
        true
    };
    media::release(button_use(b), &lock, unload);
    0
}

/// EEButtonObject::Acquire: a reference; the first loads the texture (a failed load leaves the count at 0).
pub fn ee_gamecpp_db_button_acquire(button: *mut c_void) -> i32 {
    button_acquire(button as P)
}

/// EEButtonObject::Release: a reference dropped once any load is done, the texture released with the last; 0.
pub fn ee_gamecpp_db_button_release(button: *mut c_void) -> i32 {
    button_release(button as P)
}

/// EEButtonObject::LoadTexture: the texture (a mip level dropped at 800 pixels wide or less, alpha for ids below 50).
/// Returns 3 when the texture is missing.
pub fn ee_gamecpp_db_button_load_texture(button: *mut c_void) -> i32 {
    let b = button as P;
    let pixel_depth = pixel_depth();
    let mip_levels_to_drop = button_mip_drop();
    let fields = button_obj(b).fields;
    let description = EeGeTextureDescription {
        surface_volatility: 1,
        frame_format: 0,
        pixel_depth,
        num_mip_levels_to_drop: mip_levels_to_drop,
        is_3d_renderable: false,
        is_transparency_enabled: false,
        has_alpha: fields.mID < 50,
        create_mipmaps: false,
        use_texture_pack: true,
    };
    let texture = super::texture_manager::load(button_obj(b).members.mName.as_cstr(), &description);
    button_obj(b).members.mTexture = texture as *mut c_void;
    if texture == 0 {
        return DB_NO_TEXTURE;
    }
    tex_reference(texture);
    tex_stage(texture, TexStage::MinFilterMode, 0);
    tex_stage(texture, TexStage::MagFilterMode, 0);
    tex_stage(texture, TexStage::MipFilterMode, DB_MIP_NONE);
    tex_mip_bias(texture, 0.0);
    DB_OK as i32
}

/// Reload referenced button textures under the table lock and return the first error.
pub fn ee_gamecpp_db_button_reload() -> i32 {
    let mut description = EeGeTextureDescription {
        surface_volatility: 1,
        frame_format: 0,
        pixel_depth: 16,
        num_mip_levels_to_drop: 0,
        is_3d_renderable: false,
        is_transparency_enabled: false,
        has_alpha: true,
        create_mipmaps: true,
        use_texture_pack: true,
    };
    let mut result = DB_OK;
    let lock = tables_lock();
    lock_enter(lock);
    description.pixel_depth = pixel_depth();
    description.create_mipmaps = false;
    description.num_mip_levels_to_drop = button_mip_drop();
    let count = buttons().len();
    let mut i = 0;
    while i < count && result == DB_OK {
        let b = buttons().at(i) as P;
        if b != 0 && use_count(button_use(b)) > 0 {
            description.has_alpha = button_obj(b).fields.mID < 50;
            result = super::texture_manager::reload(button_obj(b).members.mName.as_cstr(), &description) as i64;
        }
        i += 1;
    }
    lock_leave(lock);
    result as i32
}

// ---- the animal types

fn animal_obj<'a>(a: P) -> &'a mut EeGameAnimal {
    super::records::at_head_mut(a, 0)
}

fn animal_lists<'a>(a: P) -> &'a mut AnimalLists {
    super::records::at_head_mut(animal_obj(a).members.mLists as P, 0)
}

/// The animal type's destructor (`with_media`: its sounds and then its media released) and ClearSounds (its sounds
/// released, last first, and the list emptied).
pub fn ee_gamecpp_db_animal_free(animal: *mut c_void, with_media: bool) {
    let a = animal as P;
    let sounds = std::mem::take(&mut animal_lists(a).sounds);
    for &sound in sounds.iter().rev() {
        crate::preload_media::media_load(sound, false);
    }
    if with_media {
        let media = animal_obj(a).members.mMedia as P;
        if media != 0 {
            crate::preload_media::media_load(media, false);
        }
    }
}

/// `delete animal`: its sounds and media released, its lists freed.
fn animal_delete(a: P) {
    if a == 0 {
        return;
    }
    ee_gamecpp_db_animal_free(a as *mut c_void, true);
    let o = super::take_boxed::<EeGameAnimal>(a);
    drop(super::take_boxed::<AnimalLists>(o.members.mLists as P));
}

/// EEAnimal::Load: the animal types (any loaded ones unloaded first), each one's media and up to three sounds loaded.
pub fn ee_gamecpp_db_animal_load(file: *mut c_void) -> i32 {
    if !animals().is_empty() {
        ee_gamecpp_db_animal_unload();
    }
    read_records(
        file as P,
        ee_data_animal_record_size(),
        &mut |count| {
            animals().resize(count as usize);
            ee_data::db_tables::resize_animal_unit_types(count as usize);
            true
        },
        &mut |_| {},
        &mut |i, record| {
            let a = Box::into_raw(Box::new(EeGameAnimal {
                fields: EeDataAnimalFields::default(),
                members: EeGameAnimalMembers {
                    mMedia: std::ptr::null_mut(),
                    mLists: Box::into_raw(Box::<AnimalLists>::default()) as *mut c_void,
                },
            })) as P;
            let mut m = EeDataAnimalMedia::default();
            // SAFETY: a whole record; the animal's record and the media are live
            ee_data_animal_from_record(record, &mut animal_obj(a).fields, &mut m);
            animals().set(i as usize, a as *mut c_void);
            let fields = &animal_obj(a).fields;
            ee_data::db_tables::set_animal_unit_type(i as usize, fields);
            if m.media >= 0 {
                let media = crate::preload_media::media_get(m.media as u32 as u64);
                animal_obj(a).members.mMedia = media as *mut c_void;
                if media != 0 {
                    crate::preload_media::media_load(media, true);
                }
            }
            for k in 0..3 {
                let sound =
                    if m.sounds[k] >= 0 { crate::preload_media::media_get(m.sounds[k] as u32 as u64) } else { 0 };
                if sound != 0 {
                    crate::preload_media::media_load(sound, true);
                    animal_lists(a).sounds.push(sound);
                }
            }
            for k in 0..4 {
                if m.list[k] > 0 {
                    animal_lists(a).list.push(m.list[k] as i32);
                }
            }
        },
        false,
    ) as i32
}

/// EEAnimal::Unload: every animal type destroyed (last first), the table emptied.
pub fn ee_gamecpp_db_animal_unload() {
    let count = animals().len();
    for i in (0..count).rev() {
        animal_delete(animals().at(i) as P);
    }
    animals().resize(0);
    ee_data::db_tables::resize_animal_unit_types(0);
}

// ---- the terrain colours

use ee_render::dx7::api::SurfaceDescription;

/// `kSurfaceSystemMemory`, `kPixelFormatA8R8G8B8`.
const DC_SYSTEM_MEMORY: u32 = 4;
const DC_A8R8G8B8: u32 = 0;
/// The colour palette's components to 0..1 (the original's constant 1/255).
const DC_COLOR_SCALE: f32 = 1.0 / 255.0;

/// `ESVERIFY_AT(ok, line)` (the C++ case's file and expression).
fn verify(ok: bool, line: u32) {
    if !ok {
        ee_base::error::verify("C:\\EEX\\Empire Earth\\Database\\EEDataTextFile.cpp", line, "a[0] != 0");
    }
}

/// EETerrainColorTable::Load: the terrain colours from the pixels of the colour palette texture (16 per row; each
/// component / 255); the texture load status.
pub fn ee_gamecpp_db_colors_load() -> i32 {
    let mut description = SurfaceDescription {
        mType: DC_SYSTEM_MEMORY,
        mPixelFormat: DC_A8R8G8B8,
        mWidth: 16,
        mHeight: 16,
        mPixelDepth: 32,
        ..Default::default()
    };
    let mut surface: *mut c_void = std::ptr::null_mut();
    let created = super::gfxops_direct::create_surface(None, &mut description, &mut surface);
    let surface = surface as P;
    verify(created == 0, 76);
    // the original's .tga as PNG (RUST_PLAN D9)
    let loaded = super::gfxops_direct::load_texture(surface, DB_PALETTE);
    verify(loaded.is_ok(), 81);
    verify(loaded.is_ok(), 82);
    let result = loaded.unwrap_or_else(|error| error) as i64;
    verify(result == DB_OK, 84);
    super::gfxops_direct::surface_lock(surface, true);
    let pixels = super::surface_pixels(surface);
    super::gfxops_direct::surface_lock(surface, false);
    if result == DB_OK {
        let Some(pixels) = pixels else {
            super::release_counted(surface);
            verify(false, 84);
            return 1;
        };
        terrain_colors().resize(pixels.len());
        for (i, pixel) in pixels.into_iter().enumerate() {
            let color = Box::new(EeGameTerrainColor {
                mColor: GeColor {
                    red: ee_data::pixel::unpack_red(0, pixel) as f32 * DC_COLOR_SCALE,
                    green: ee_data::pixel::unpack_green(DC_A8R8G8B8, pixel) as f32 * DC_COLOR_SCALE,
                    blue: ee_data::pixel::unpack_blue(0, pixel) as f32 * DC_COLOR_SCALE,
                },
            });
            terrain_colors().set(i, Box::into_raw(color) as *mut c_void);
        }
    }
    super::release_counted(surface);
    result as i32
}

/// EETerrainColorTable::Unload: every colour destroyed, the table emptied.
pub fn ee_gamecpp_db_colors_unload() {
    let count = terrain_colors().len();
    for i in 0..count {
        let c = terrain_colors().at(i);
        if !c.is_null() {
            // SAFETY: a colour allocation of this module no one uses again
            drop(super::take_boxed::<EeGameTerrainColor>(c as P));
        }
    }
    terrain_colors().resize(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn the_surface_description_is_the_cpps() {
        assert_eq!(size_of::<SurfaceDescription>(), 9 * size_of::<u32>());
        assert_eq!(offset_of!(SurfaceDescription, mIs3DRenderable), size_of::<[u32; 8]>());
        assert_eq!(DB_PALETTE.to_bytes(), b"textures\\ColorPalette.png");
        assert_eq!(DC_COLOR_SCALE, 1.0f32 / 255.0f32);
    }

    #[test]
    fn command_metadata_is_copied_before_its_texture_owner_retires() {
        use ee_data::tables::DbButton;
        let mut row = vec![0; ee_data_button_record_size()];
        let id = offset_of!(DbButton, mID);
        row[id..id + 4].copy_from_slice(&417i32.to_le_bytes());
        let handle = new_button(&row);
        let copy = button_fields(handle).unwrap();
        button_delete(handle);
        assert!(button_fields(handle).is_none());
        assert_eq!(copy.mID, 417);
    }

    #[test]
    fn a_failed_button_load_reports_its_status_and_releases_its_use() {
        let mut runs = 0;
        let usage = EeDataMediaUse::default();
        let load = || {
            runs += 1;
            7
        };
        let lock = EeDataMediaLock { lock: std::ptr::null_mut(), enter: |_| {}, leave: |_| {}, sleep: || {} };
        assert_eq!(media::acquire(&usage, &lock, load, || {}, true), 7);
        assert_eq!((runs, usage.count()), (1, 0));
    }

    #[test]
    fn a_c_text_stops_at_a_nul_and_a_texture_name_keeps_255_bytes() {
        assert_eq!(before_nul(b"ab\0cd"), b"ab");
        let mut long = terrain_texture_file(&[b'x'; 300], 1);
        long.truncate(DB_TEXTURE_NAME_ROOM - 1);
        assert_eq!(long.len(), 255);
    }

    #[test]
    fn terrain_snapshot_preserves_class_order_and_bounds_after_teardown() {
        let t = terrain_new();
        let terrain = terrain_obj(t);
        terrain.fields.mNameID = 57;
        terrain.fields.mAmbientUnitChance = 12;
        terrain.fields.mIsAmbientsOnly = true;
        terrain.members.mUnitClasses = vec![9, 3, 9].into_boxed_slice();
        let snapshot = TerrainAmbient::capture(terrain);
        terrain_delete(t);
        assert_eq!((snapshot.name_id, snapshot.chance, snapshot.ambients_only), (57, 12, true));
        assert_eq!(snapshot.class(-1), None);
        assert_eq!(snapshot.class(0), Some(9));
        assert_eq!(snapshot.class(1), Some(3));
        assert_eq!(snapshot.class(2), Some(9));
        assert_eq!(snapshot.class(3), None);
    }

    #[test]
    fn a_terrain_is_made_with_its_defaults_and_freed() {
        let t = terrain_new();
        assert_eq!(terrain_fields(t).mColorType, -1);
        let m = &terrain_obj(t).members;
        assert_eq!((m.mColor.red, m.mColor.green, m.mColor.blue), (1.0, 1.0, 1.0));
        assert_eq!(m.mName.length(), 0);
        assert!(m.mTextures.is_empty() && m.mPreviewTexture.is_null() && m.mUnitClasses.is_empty());
        copy_name(&mut terrain_obj(t).members.mName, &EeDataName(b"grass".to_vec()));
        assert_eq!(terrain_obj(t).members.mName.bytes(), b"grass");
        copy_name(&mut terrain_obj(t).members.mTextureName, &EeDataName(br"textures\BaseGrass_1.sst".to_vec()));
        assert_eq!(terrain_preview_name(t).as_deref(), Some("basegrass_1_1"));
        terrain_delete(t);
    }

    #[test]
    fn terrain_owns_ordered_ambient_ranges_including_repeated_classes() {
        let t = terrain_new();
        let ranges = EeDataTerrainExtra { first: [7, 2, 8], last: [9, 2, 9], ..Default::default() };
        let classes = &mut terrain_obj(t).members.mUnitClasses;
        *classes = ambient_classes(&ranges);
        assert_eq!(classes.as_ref(), &[7, 8, 9, 2, 8, 9]);
        *classes = ambient_classes(&EeDataTerrainExtra { first: [0, 1, 5], last: [2, 0, 4], ..Default::default() });
        assert!(classes.is_empty());
        terrain_delete(t);
    }
}
