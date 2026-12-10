//! The database's media tables in Rust (game core lane, round 10; was EETerrainTable.cpp, EEButtonObject.cpp,
//! EEAnimal.cpp): the db loaders' read of a counted record file, the terrains (their load, the mesh textures' use
//! count and attach, the list-box previews, the dump), the cliff terrains, the button images (their load, the
//! texture's use count and cell, the bitmaps, the reload) and the animal types (their load with their media and
//! sounds). The records and their copies are ee_data's (tables.rs), the use count pattern is ee_data's media.rs.
//!
//! Game core round 27: the objects are Rust allocations ([`EeGameTerrain`], [`EeGameCliff`], [`EeGameButton`],
//! [`EeGameAnimal`], [`EeGameTerrainColor`]); their C++ classes are views over them (never constructed in C++), and
//! the C++ calls the bodies made (textures, bitmaps, files, media) are ee_base's and ee_render's functions on the
//! objects' Rust parts (EEDataTextFile.cpp, which held their cases, is gone). The use counts' lock is one Rust
//! section (was that unit's `sDatabaseLock`).

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::cell::Cell;
use std::ffi::{c_char, c_void, CString};

use ee_base::math::types::{GeColor, GeRectangle};
use ee_base::ustring::EeUStringObj;
use ee_data::db_tables::{animals, buttons, cliff_terrains, terrain_colors, terrains};
use ee_data::media::{self, EeDataMediaLock, EeDataMediaStep, EeDataMediaUse};
use ee_data::tables::{
    ee_data_animal_from_record, ee_data_animal_record_size, ee_data_button_cell, ee_data_button_cell_offset,
    ee_data_button_from_record, ee_data_button_record_size, ee_data_cliff_terrain_from_record,
    ee_data_cliff_terrain_record_size, ee_data_terrain_from_record, ee_data_terrain_record_size, terrain_default,
    terrain_texture_file, EeDataAnimalFields, EeDataAnimalMedia, EeDataButtonFields, EeDataButtonTexture,
    EeDataCliffTerrainFields, EeDataName, EeDataTerrainExtra, EeDataTerrainFields,
};
use ee_render::ge::bmpobj::{
    ee_ge_bmp_quad, ee_ge_bmp_set_texture, ee_ge_bmp_set_xy_scale, EeGeBitmap, EeGeBmpQuadCall,
};
use ee_render::ge::cppobj::{counted, surface_logical_size};
use ee_render::ge::texobj::{ee_ge_texman_load, ee_ge_texman_reload, EeGeTextureDescription, EeGeTextureManager};
use ee_render::ge::texobj_tex::{ee_ge_tex_frame_texture, ee_ge_tex_get, ee_ge_tex_set_frame, EeGeTexVal, EeGeTexture};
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
    /// The terrain list's preview (a `GETexture*` the old UI's editor list draws; EELoadTerrainPreviews).
    pub mPreviewTexture: *mut c_void,
    /// The renderer's textures, `[mColumns * row + column]` (mRows * mColumns; empty while unloaded).
    pub mTextures: Vec<Option<AnimatedTextureId>>,
    /// The textures numbered over the table.
    pub mFirstTexture: i32,
    /// The mesh's texture set index.
    pub mTextureSetID: i32,
    /// The ambient unit classes (gUnitClassTable indices; a Rust array of mUnitClassCount).
    pub mUnitClasses: *mut i32,
    pub mUnitClassCount: u32,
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
    pub mCellU: f32,
    pub mCellV: f32,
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

/// `delete[] array` of a boxed slice of `count` elements (NULL: nothing).
///
/// # Safety
/// `array` is NULL or a boxed slice of `count` elements no one uses again.
fn free_array<T>(array: *mut T, count: usize) {
    super::free_boxed_slice(array, count);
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
            result = file_read(file, record.as_mut_ptr(), size as u32, &mut read);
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

fn run_step<F: FnMut() -> i32>(context: *mut c_void) -> i32 {
    super::records::at_head_mut::<F>(context as P, 0)()
}

/// A Rust closure as a step of the pattern (alive while the step is).
fn step<F: FnMut() -> i32>(f: &mut F) -> EeDataMediaStep {
    EeDataMediaStep { context: f as *mut F as *mut c_void, call: Some(run_step::<F>) }
}

/// Bytes as a C string (cut at a NUL, as the C++'s `c_str` would be read).
fn c_text(bytes: &[u8]) -> CString {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    CString::new(&bytes[..end]).unwrap_or_default()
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

// ---- the textures, bitmaps and surfaces (their C++ objects' Rust parts)

enum DbGeCmd<'a> {
    TexOp(P, Option<EeGeTexVal>, bool),
    SurfaceSize(P, bool),
    LoadTexture(*const c_char, &'a EeGeTextureDescription),
    ReloadTexture(*const c_char, &'a EeGeTextureDescription),
    ButtonBitmap(P, P, u32, &'a EeDataButtonTexture, f32, f32, bool, &'a GeRectangle),
}

fn exec_ge(cmd: DbGeCmd<'_>) -> isize {
    // SAFETY: live GE texture/surface/bitmap/terrain-mesh objects managed by the database media tables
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
            DbGeCmd::LoadTexture(name, desc) => ee_ge_texman_load(texture_manager(), name, desc) as isize,
            DbGeCmd::ReloadTexture(name, desc) => ee_ge_texman_reload(texture_manager(), name, desc) as isize,
            DbGeCmd::ButtonBitmap(bitmap, texture, screen, size, cell_u, cell_v, face, r) => {
                let bmp = counted::<EeGeBitmap>(bitmap);
                ee_ge_bmp_set_texture(bmp, texture as *mut c_void, screen);
                let cell = ee_data_button_cell(size, cell_u, cell_v, face, r.right - r.left, r.bottom - r.top);
                let corners: [[f32; 2]; 4] = [
                    [cell.left, cell.top],
                    [cell.right, cell.top],
                    [cell.left, cell.bottom],
                    [cell.right, cell.bottom],
                ];
                ee_ge_bmp_quad(
                    bmp,
                    EeGeBmpQuadCall::SetUvs,
                    corners[0].as_ptr().cast(),
                    corners[1].as_ptr().cast(),
                    corners[2].as_ptr().cast(),
                    corners[3].as_ptr().cast(),
                );
                ee_ge_bmp_set_xy_scale(bmp, cell.scale_x, cell.scale_y);
                0
            }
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

pub(crate) fn tex_get(texture: P, val: EeGeTexVal) -> isize {
    tex_op(texture, Some(val), false)
}

fn surface_size(surface: P, height: bool) -> u32 {
    exec_ge(DbGeCmd::SurfaceSize(surface, height)) as u32
}

/// `texture->GetSurface()`.
fn tex_surface(texture: P) -> P {
    tex_get(texture, EeGeTexVal::Surface) as P
}

/// `texture->GetWidth()` (`height` false) or `GetHeight()`: its surface's logical size.
fn tex_size(texture: P, height: bool) -> u32 {
    surface_size(tex_surface(texture), height)
}

/// `gTextureManager`'s Rust object.
fn texture_manager() -> *mut EeGeTextureManager {
    *super::records::at_head_mut::<*mut EeGeTextureManager>(super::globals::get!(gTextureManager) as P, 0)
}

/// `gTextureManager->LoadTexture(name, description)`.
fn load_texture_named(name: *const c_char, description: &EeGeTextureDescription) -> P {
    exec_ge(DbGeCmd::LoadTexture(name, description)) as P
}

/// A texture as the renderer's animated texture holds it: the named texture it shows a frame of (itself when the
/// manager holds it by name), which frame (None: itself, so the frame it shows when drawn), and each of the named
/// texture's frames' file name (`<name>`, `<name>@<frame>`) and load (a still texture has one frame). None for a
/// texture the manager knows no name for.
#[cfg_attr(test, allow(dead_code))]
pub(crate) struct TextureAnimation {
    pub(crate) owner: P,
    pub(crate) frame: Option<u32>,
    pub(crate) frames: Vec<(String, ee_render::renderer::textures::TextureLoad)>,
}

/// [`TextureAnimation`] of a texture.
///
/// # Safety
/// `texture` is 0 or a live texture; the texture manager and its textures are live.
#[cfg_attr(test, allow(dead_code))]
pub(crate) unsafe fn texture_animation(texture: P) -> Option<TextureAnimation> {
    if texture == 0 {
        return None;
    }
    let manager = &*texture_manager();
    let (owner, name, frame) = match manager.name_of(texture) {
        Some(n) => (texture, String::from_utf8_lossy(n).into_owned(), None),
        None => manager.entries().find_map(|(name, t)| {
            let count = ee_ge_tex_get(tex(t), EeGeTexVal::FrameCount) as u32;
            let frame = (1..count).find(|&i| ee_ge_tex_frame_texture(&*tex(t), i) as P == texture)?;
            Some((t, String::from_utf8_lossy(name).into_owned(), Some(frame)))
        })?,
    };
    // the load a texture's file is decoded with: its MIP levels dropped, its MIP chain, and whether its alpha is
    // ignored (a surface without alpha)
    let load = |t: P| ee_render::renderer::textures::TextureLoad {
        drop_levels: ee_ge_tex_get(tex(t), EeGeTexVal::NumMipLevelsToDrop) as u32,
        mip_maps: ee_ge_tex_get(tex(t), EeGeTexVal::CreateMipMaps) != 0,
        opaque: ee_ge_tex_get(tex(t), EeGeTexVal::NoAlpha) != 0,
    };
    // a texture of frame format 0 has a texture per frame (the first itself); any other shows its one surface
    let count = ee_ge_tex_get(tex(owner), EeGeTexVal::FrameCount) as u32;
    let frames = if ee_ge_tex_get(tex(owner), EeGeTexVal::FrameFormat) == 0 && count > 1 {
        (0..count)
            .map(|i| {
                let f = ee_ge_tex_frame_texture(&*tex(owner), i) as P;
                let file = if i == 0 { name.clone() } else { format!("{name}@{i}") };
                (file, load(if f != 0 { f } else { owner }))
            })
            .collect()
    } else {
        vec![(name, load(owner))]
    };
    Some(TextureAnimation { owner, frame, frames })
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

/// Owned `mAmbientUnitChance` per terrain index, mirroring `terrains()`.
static TERRAIN_AMBIENT: std::sync::LazyLock<std::sync::RwLock<Vec<i32>>> =
    std::sync::LazyLock::new(|| std::sync::RwLock::new(Vec::new()));

/// `EETerrainTable::Get(i)->mAmbientUnitChance` (0 if out of range).
pub(super) fn terrain_ambient_chance(i: i32) -> i32 {
    TERRAIN_AMBIENT.read().unwrap().get(i as u32 as usize).copied().unwrap_or(0)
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

pub(super) fn terrain_texture_set_id(t: P) -> i32 {
    terrain_obj(t).members.mTextureSetID
}

pub(super) fn terrain_set_texture_set_id(t: P, id: i32) {
    terrain_obj(t).members.mTextureSetID = id;
}

pub(super) fn terrain_color_at(i: u32) -> [f32; 3] {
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
            mUnitClasses: std::ptr::null_mut(),
            mUnitClassCount: 0,
        },
    });
    Box::into_raw(t) as P
}

/// `delete terrain`: its strings and classes freed (not its texture array, as the C++'s destructor did not).
fn terrain_delete(t: P) {
    if t == 0 {
        return;
    }
    let mut t = super::take_boxed::<EeGameTerrain>(t);
    let m = &mut t.members;
    super::wstr::free_narrow(&mut m.mName);
    super::wstr::free_narrow(&mut m.mTextureName);
    free_array(m.mUnitClasses, m.mUnitClassCount as usize);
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
            TERRAIN_AMBIENT.write().unwrap().resize(count as usize, 0);
            true
        },
        &mut |_| {
            let t = terrain_new();
            terrain.set(t);
            let m = &mut terrain_obj(t).members;
            m.mFirstTexture = base.get();
            // SAFETY: the terrain's live handle; the C++ file
            super::ustring_load_file(m.mTextureName.us(), file);
        },
        &mut |i, record| {
            let t = terrain.get();
            let mut extra = EeDataTerrainExtra::default();
            ee_data_terrain_from_record(record, terrain_fields(t), &mut extra);
            let m = &mut terrain_obj(t).members;
            copy_name(&mut m.mName, &extra.name);
            let mut classes: Vec<i32> = Vec::new();
            for k in 0..3 {
                if extra.first[k] > 0 && extra.last[k] > 0 {
                    let mut class = extra.first[k] as i32;
                    while (class as u32) <= extra.last[k] as u32 {
                        classes.push(class);
                        class = class.wrapping_add(1);
                    }
                }
            }
            if !classes.is_empty() {
                free_array(m.mUnitClasses, m.mUnitClassCount as usize);
                m.mUnitClassCount = classes.len() as u32;
                m.mUnitClasses = Box::into_raw(classes.into_boxed_slice()) as *mut i32;
            }
            m.mColor = GeColor { red: extra.color[0], green: extra.color[1], blue: extra.color[2] };
            let fields = *terrain_fields(t);
            if super::globals::get!(gDefaultTerrain) == -1 && m.mName.length() > 0 && fields.mID != -1 {
                super::globals::set!(gDefaultTerrain, fields.mID);
            }
            terrains().set(i as usize, t as *mut c_void);
            if let Some(slot) = TERRAIN_AMBIENT.write().unwrap().get_mut(i as usize) {
                *slot = fields.mAmbientUnitChance;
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
        if !o.members.mPreviewTexture.is_null() {
            let mut line = b"\t".to_vec();
            line.extend(o.members.mName.bytes());
            line.extend(b" was loaded for list box display\n");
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
        let mut load_step = || {
            ee_gamecpp_db_terrain_textures(t as *mut c_void);
            0
        };
        let mut after = || {
            if let Some(set) = render.texture_set_mut(id) {
                attach(t, set);
            }
            0
        };
        media::acquire(usage, &lock, &step(&mut load_step), &step(&mut after), false);
    } else {
        let mut unload = || {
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
            1
        };
        media::release(usage, &lock, &step(&mut unload));
    }
}

/// EETerrainTable::AttachTextures: the loaded textures (columns mirrored) into a texture set, once any load is done.
pub fn ee_gamecpp_db_terrain_attach(terrain: *mut c_void, texture_set: &mut TerrainTextureSet) {
    let t = terrain as P;
    let lock = media_lock();
    let usage = &terrain_obj(t).usage;
    let mut attach_step = || {
        if use_count(usage) > 0 {
            attach(t, texture_set);
        }
        0
    };
    media::locked(usage, &lock, &step(&mut attach_step));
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
    let end = file.iter().position(|&b| b == 0).unwrap_or(file.len());
    String::from_utf8_lossy(&file[..end]).into_owned()
}

fn load_texture(t: P, n: i32) -> Option<AnimatedTextureId> {
    ee_gamecpp_db_terrain_texture(t as *mut c_void, &texture_file(t, n))
}

/// EETerrainTable::LoadTexture for the old UI: a terrain's texture _n as a GE texture of the texture manager's
/// (referenced), with the terrain stage modes, for the editor's terrain list (2D, until iced Phase 3).
fn load_ge_texture(t: P, n: i32) -> P {
    let description = EeGeTextureDescription {
        surface_volatility: 1,
        frame_format: 0,
        pixel_depth: pixel_depth(),
        num_mip_levels_to_drop: super::records::settings().mTerrainMIPLevelsToDrop as i32,
        is_3d_renderable: false,
        is_transparency_enabled: false,
        has_alpha: terrain_fields(t).mHasAlpha,
        create_mipmaps: true,
        use_texture_pack: true,
    };
    let name = c_text(texture_file(t, n).as_bytes());
    let texture = load_texture_named(name.as_ptr(), &description);
    tex_reference(texture);
    tex_op(texture, None, true);
    tex_stage(texture, TexStage::AlphaMode, DB_STAGE_MODULATE);
    tex_stage(texture, TexStage::ColorMode, DB_STAGE_MODULATE);
    tex_stage(texture, TexStage::MinFilterMode, 1);
    tex_stage(texture, TexStage::MagFilterMode, 1);
    tex_mip_bias(texture, -1.0);
    tex_stage(texture, TexStage::TextureAddressingMode, DB_ADDRESSING_CLAMP);
    let mip = if super::global_objects::with_pref(|p| p.mTrilinearFilter) { DB_MIP_LINEAR } else { DB_MIP_POINT };
    tex_stage(texture, TexStage::MipFilterMode, mip);
    texture
}

/// EETerrainTable::LoadTextures: every texture of the grid (numbered _n, from the last down).
pub fn ee_gamecpp_db_terrain_textures(terrain: *mut c_void) {
    let t = terrain as P;
    let f = *terrain_fields(t);
    let count = f.mRows.wrapping_mul(f.mColumns) as u32 as usize;
    terrain_obj(t).members.mTextures = (1..=count).rev().map(|n| load_texture(t, n as i32)).collect();
}

/// EELoadTerrainPreviews (`load`) and EEReleaseTerrainPreviews: each terrain's list-box preview (its texture _1)
/// loaded or released, and its first unit class's button referenced or dereferenced.
pub fn ee_gamecpp_db_terrain_previews(load: bool) {
    let count = terrains().len() as u32;
    for i in 0..count {
        let t = terrain_get(i as i32);
        if t == 0 {
            continue;
        }
        if load {
            let preview = load_ge_texture(t, 1);
            terrain_obj(t).members.mPreviewTexture = preview as *mut c_void;
        } else {
            let m = &mut terrain_obj(t).members;
            tex_dereference(std::mem::replace(&mut m.mPreviewTexture, std::ptr::null_mut()) as P);
        }
        let m = &terrain_obj(t).members;
        if m.mUnitClassCount == 0 {
            continue;
        }
        let class =
            crate::tech_tree::objects::class_at(*super::records::at_head_mut::<i32>(m.mUnitClasses as P, 0) as i64);
        if class != 0 {
            let button = super::records::uc_links(class).mButton.raw();
            if load {
                button_acquire(button);
            } else {
                button_release(button);
            }
        }
    }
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
            buttons().resize(count as usize);
            true
        },
        &mut |_| {},
        &mut |i, record| {
            let b = Box::into_raw(Box::new(EeGameButton {
                fields: EeDataButtonFields::default(),
                usage: EeDataMediaUse::default(),
                members: EeGameButtonMembers {
                    mName: new_string(),
                    mTexture: std::ptr::null_mut(),
                    mCellU: 0.0,
                    mCellV: 0.0,
                },
            }));
            buttons().set(i as usize, b as *mut c_void);
            let o = button_obj(b as P);
            let name = ee_data_button_from_record(record, &mut o.fields);
            copy_name(&mut o.members.mName, &name);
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
    let mut load = || ee_gamecpp_db_button_load_texture(b as *mut c_void);
    let mut after = || 0;
    media::acquire(button_use(b), &lock, &step(&mut load), &step(&mut after), true)
}

fn button_release(b: P) -> i32 {
    let lock = media_lock();
    let mut unload = || {
        let m = &mut button_obj(b).members;
        tex_dereference(std::mem::replace(&mut m.mTexture, std::ptr::null_mut()) as P);
        1
    };
    media::release(button_use(b), &lock, &step(&mut unload));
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

/// A texture's size for the cell arithmetic (`surface_height`: its surface's height too).
fn button_texture(texture: P, surface_height: bool) -> EeDataButtonTexture {
    EeDataButtonTexture {
        width: tex_size(texture, false),
        height: tex_size(texture, true),
        drop: tex_get(texture, EeGeTexVal::NumMipLevelsToDrop) as u32,
        surface_height: if surface_height { tex_size(texture, true) } else { 0 },
    }
}

/// EEButtonObject::LoadTexture: the texture (a mip level dropped at 800 pixels wide or less, alpha for ids below 50)
/// and its cell's offset; 3 when the texture is missing.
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
    let texture = load_texture_named(button_obj(b).members.mName.string(), &description);
    button_obj(b).members.mTexture = texture as *mut c_void;
    if texture == 0 {
        return DB_NO_TEXTURE;
    }
    tex_reference(texture);
    tex_stage(texture, TexStage::MinFilterMode, 0);
    tex_stage(texture, TexStage::MagFilterMode, 0);
    tex_stage(texture, TexStage::MipFilterMode, DB_MIP_NONE);
    tex_mip_bias(texture, 0.0);
    let size = button_texture(texture, false);
    let mut cell = [0f32; 2];
    ee_data_button_cell_offset(fields.mColumn, fields.mRow, &size, &mut cell);
    let m = &mut button_obj(b).members;
    m.mCellU = cell[0];
    m.mCellV = cell[1];
    DB_OK as i32
}

/// EEButtonObject::SetFaceBitmap (`face`: inset by one texel; skipped without a texture or its surface) and
/// SetPressedBitmap: the button's cell on a bitmap scaled to a rectangle.
pub fn ee_gamecpp_db_button_bitmap(
    button: *mut c_void,
    face: bool,
    bitmap: *mut c_void,
    rectangle: *const c_void,
    screen: u32,
) {
    let b = button as P;
    let texture = button_obj(b).members.mTexture as P;
    if face && (texture == 0 || tex_surface(texture) == 0) {
        return;
    }
    let (cell_u, cell_v) = (button_obj(b).members.mCellU, button_obj(b).members.mCellV);
    let size = button_texture(texture, true);
    exec_ge(DbGeCmd::ButtonBitmap(
        bitmap as P,
        texture,
        screen,
        &size,
        cell_u,
        cell_v,
        face,
        super::records::ref_of(rectangle as *const GeRectangle),
    ));
}

/// EEButtonObject::Reload: every referenced button image's texture reloaded (as on its first load), under the lock;
/// the first error.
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
            result = exec_ge(DbGeCmd::ReloadTexture(button_obj(b).members.mName.string(), &description)) as i64;
        }
        i += 1;
    }
    lock_leave(lock);
    result as i32
}

/// EEButtonObject::GetHotKey (and the node's): the hot key of an index (its `UIHotKey*`), NULL out of range.
pub fn ee_gamecpp_db_hot_key(index: i32) -> *mut c_void {
    if index > 0 && index < ee_ui::hotkeyobj::ee_ui_hotkey_count() as i32 {
        return ee_ui::hotkeyobj::ee_ui_hotkey_at(index as u32);
    }
    std::ptr::null_mut()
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
            ee_data::db_tables::set_animal_unit_type(i as usize, animal_obj(a).fields.mUnitType);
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

/// `GESurfaceDescription` (lle/GESurface.h), member for member.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct DbSurfaceDescription {
    kind: u32,
    pixel_format: u32,
    volatility: u32,
    width: u32,
    height: u32,
    m14: u32,
    mip_level_count: i32,
    pixel_depth: u32,
    is_3d_renderable: bool,
    transparency: bool,
    no_alpha: bool,
}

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
    let description = DbSurfaceDescription {
        kind: DC_SYSTEM_MEMORY,
        pixel_format: DC_A8R8G8B8,
        volatility: 0,
        width: 16,
        height: 16,
        m14: 0,
        mip_level_count: 0,
        pixel_depth: 32,
        is_3d_renderable: false,
        transparency: false,
        no_alpha: false,
    };
    let mut surface: *mut c_void = std::ptr::null_mut();
    let mut result =
        super::gfxops_direct::create_surface(None, core::ptr::from_ref(&description).cast(), &mut surface) as i64;
    let surface = surface as P;
    verify(result == DB_OK, 76);
    let mut file: P = 0;
    // the original's .tga as PNG (RUST_PLAN D9)
    result = super::gfxops_direct::find_texture(DB_PALETTE.as_ptr().cast(), &mut file) as i64;
    verify(result == DB_OK, 81);
    verify(file != 0, 82);
    result = super::gfxops_direct::surface_load_png(surface, file) as i64;
    verify(result == DB_OK, 84);
    if file != 0 {
        super::db_text::file_delete(file);
    }
    super::gfxops_direct::surface_lock(surface, true);
    let pixels = super::surface_memory(surface) as *const u32;
    let row_length = super::surface_bytes_per_row(surface) / 4;
    if result == DB_OK {
        let count = surface_size(surface, false).wrapping_mul(surface_size(surface, true));
        terrain_colors().resize(count as usize);
        for i in 0..count {
            let idx = ((i / 16) * row_length + (i % 16)) as usize;
            let pixel = *super::records::at_head_mut::<u32>(pixels as P, idx * core::mem::size_of::<u32>());
            let color = Box::new(EeGameTerrainColor {
                mColor: GeColor {
                    red: ee_data::pixel::unpack_red(0, pixel) as f32 * DC_COLOR_SCALE,
                    green: ee_data::pixel::unpack_green(DC_A8R8G8B8, pixel) as f32 * DC_COLOR_SCALE,
                    blue: ee_data::pixel::unpack_blue(0, pixel) as f32 * DC_COLOR_SCALE,
                },
            });
            terrain_colors().set(i as usize, Box::into_raw(color) as *mut c_void);
        }
    }
    super::gfxops_direct::surface_lock(surface, false);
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
        assert_eq!(size_of::<DbSurfaceDescription>(), 9 * size_of::<u32>());
        assert_eq!(offset_of!(DbSurfaceDescription, is_3d_renderable), size_of::<[u32; 8]>());
        assert_eq!(DB_PALETTE.to_bytes(), b"textures\\ColorPalette.png");
        assert_eq!(DC_COLOR_SCALE, 1.0f32 / 255.0f32);
    }

    #[test]
    fn a_step_runs_its_closure_and_answers_its_status() {
        let mut runs = 0;
        let mut f = || {
            runs += 1;
            7
        };
        let s = step(&mut f);
        assert_eq!((s.call.unwrap())(s.context), 7);
        assert_eq!(runs, 1);
    }

    #[test]
    fn a_c_text_stops_at_a_nul_and_a_texture_name_keeps_255_bytes() {
        assert_eq!(c_text(b"ab\0cd").as_bytes(), b"ab");
        let mut long = terrain_texture_file(&[b'x'; 300], 1);
        long.truncate(DB_TEXTURE_NAME_ROOM - 1);
        assert_eq!(long.len(), 255);
    }

    #[test]
    fn a_terrain_is_made_with_its_defaults_and_freed() {
        let t = terrain_new();
        assert_eq!(terrain_fields(t).mColorType, -1);
        let m = &terrain_obj(t).members;
        assert_eq!((m.mColor.red, m.mColor.green, m.mColor.blue), (1.0, 1.0, 1.0));
        assert_eq!(m.mName.length(), 0);
        assert!(m.mTextures.is_empty() && m.mPreviewTexture.is_null() && m.mUnitClasses.is_null());
        copy_name(&mut terrain_obj(t).members.mName, &EeDataName(b"grass".to_vec()));
        assert_eq!(terrain_obj(t).members.mName.bytes(), b"grass");
        terrain_delete(t);
    }

    #[test]
    fn an_array_is_freed_and_null_is_nothing() {
        free_array(Box::into_raw(vec![0usize; 3].into_boxed_slice()) as *mut usize, 3);
        free_array(std::ptr::null_mut::<usize>(), 0);
    }
}
