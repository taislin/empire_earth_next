//! The data pre-loading thread's media objects' bodies (world lane round 2): the graphic object table's dump and
//! delete and the turret part lookup (`EEGraphicObject`), the graphic effects' links, dump, unload and random graphic
//! (`EEGraphicEffect`), the sound table's dump and unload and a one-shot play (`EESoundObject`), the music table's
//! "New Music.txt" override and shared per-epoch songs.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use ee_audio::sound::managerobj;
use ee_base::fs::{CppFile, FsFile};
use ee_base::ustring::{ustring_load, EeUStringObj, OwnedUString};
use ee_data::db_tables::media;
use ee_data::media::{EeDataMediaLock, EeDataMediaUse};

use ee_data::tables::{EeDataGraphicEffectFields, EeDataGraphicEffectLinks, EeDataSoundFields};
use ee_render::gfx::effect_reads::GraphicEffect;
use ee_render::gfx::geffect_table as table;
use ee_render::gfx::gobj_media::{self, GraphicMedia, PartSink};
use ee_render::renderer::textures::AnimatedTextureId;
use ee_sim::geom::model_handle::ModelHandle;
use ee_sim::world::unit_fields::EeUnitsWheel;

type P = usize;

// ---- Rust-allocated EEGraphicObject, EEGraphicEffect, EEMusicObject

pub use ee_render::gfx::geffect_table::GraphicEffectRecord as EeGameGraphicEffect;

/// Non-owning three-word view for renderer reads of turrets and orbitals.
#[repr(C)]
#[derive(Default)]
pub struct EePtrVec3 {
    pub first: usize,
    pub last: usize,
    pub end: usize,
}

impl EePtrVec3 {
    // Each Box<T> is one pointer for sized T. The renderer requires an array of
    // pointers and each part must stay put across reallocations of that array.
    #[allow(clippy::vec_box)]
    fn view<T>(parts: &mut Vec<Box<T>>) -> Self {
        if parts.is_empty() {
            return Self::default();
        }
        let first = parts.as_mut_ptr();
        Self {
            first: first.expose_provenance(),
            last: first.wrapping_add(parts.len()).expose_provenance(),
            end: first.wrapping_add(parts.capacity()).expose_provenance(),
        }
    }
}

#[derive(Default)]
#[allow(clippy::vec_box)] // Turret and orbital views expose pointers to stable parts.
struct GraphicParts {
    turrets: Vec<Box<EeTurretPart>>,
    orbitals: Vec<Box<EeOrbital>>,
    wheels: Vec<EeUnitsWheel>,
}

/// The renderer reads the first field using its registered offsets. The names
/// and parts remain owned by this allocation throughout its lifetime.
#[repr(C)]
struct GraphicAllocation {
    record: EeGameGraphicObject,
    names: Box<[Box<[u8]>; GRAPHIC_NAMES]>,
    parts: GraphicParts,
}

/// `EETurretPart` (ee/EEGraphicObject.h).
#[repr(C)]
#[allow(non_snake_case)]
#[derive(Clone, Copy)]
pub struct EeTurretPart {
    pub mPosition: ee_base::math::types::Ge3DPoint,
    pub mTransformation: ee_base::math::types::GeTransformation,
    pub mModel: Option<ModelHandle>,
}

/// `EEOrbital` (ee/EEGraphicObject.h).
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeOrbital {
    pub mModel: Option<ModelHandle>,
    pub mSpeed: f32,
    pub mAngle: f32,
}

/// Renderer view of an `EEGraphicObject`. The use counter is kept separately
/// so waiting users never need a mutable borrow of a loading record.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeGameGraphicObject {
    pub media_kind: usize,
    pub fields: ee_data::tables::EeDataGraphicObjectFields,
    pub mTurretParts: EePtrVec3,
    pub mOrbitals: EePtrVec3,
    pub mTags: Option<Box<ee_render::gfx::tags::EeGfxGraphicTags>>,
    pub mDefaultPoint: ee_base::math::types::Ge3DPoint,
    pub mTopPoint: ee_base::math::types::Ge3DPoint,
    pub mBar: ee_base::math::types::Ge3DPoint,
    pub file_name_hash: u32,
    /// The renderer's textures (R4.5b step 5; the original's `GETexture*`s)
    pub mTextures: [Option<AnimatedTextureId>; 14],
    pub mModels: [Option<ModelHandle>; 14],
    pub mModel: Option<ModelHandle>,
    pub mTexture: Option<AnimatedTextureId>,
    pub mShadowModel: Option<ModelHandle>,
    pub mShadowTexture: Option<AnimatedTextureId>,
    pub mSounds1: [usize; 14],
    pub mSounds2: [usize; 14],
}

/// A song shared by the epoch catalog and the music thread. The media kind
/// stays first so an EEMedia handle also identifies this song.
#[repr(C)]
pub(crate) struct EeGameMusicObject {
    media_kind: usize,
    pub(crate) fields: ee_data::tables::EeDataMusicFields,
    usage: EeDataMediaUse,
    filename: Box<[u8]>,
    score_id: AtomicI32,
}

struct GraphicRow {
    usage: EeDataMediaUse,
    storage: Mutex<GraphicAllocation>,
}

impl Drop for GraphicRow {
    fn drop(&mut self) {
        // The last Arc can only go away after all in-flight load steps return.
        if self.usage.count() != 0 && !self.storage.is_poisoned() {
            self.usage.set_count(1);
            ee_data::media::release(&self.usage, &rust_media_lock(), || graphic_unload_step(self));
        }
    }
}

#[derive(Default)]
struct GraphicTable {
    rows: Vec<Option<Arc<GraphicRow>>>,
    indices: BTreeMap<usize, usize>,
}

impl GraphicTable {
    fn push(&mut self, owner: GraphicAllocation) {
        if owner.record.fields.mMediaIndex == 0 {
            self.rows.push(None);
            return;
        }
        // Derive the renderer address only after moving the record into its
        // final allocation. Subsequent table growth only moves Arc handles.
        let row = Arc::new(GraphicRow { usage: EeDataMediaUse::default(), storage: Mutex::new(owner) });
        let handle = std::ptr::from_ref(&row.storage.lock().unwrap().record).expose_provenance();
        self.indices.insert(handle, self.rows.len());
        self.rows.push(Some(row));
    }

    fn lookup(&self, handle: usize) -> Option<Arc<GraphicRow>> {
        self.rows[*self.indices.get(&handle)?].clone()
    }
}

static GRAPHICS: Mutex<GraphicTable> = Mutex::new(GraphicTable { rows: Vec::new(), indices: BTreeMap::new() });

fn graphic_row(handle: usize) -> Option<Arc<GraphicRow>> {
    GRAPHICS.lock().unwrap().lookup(handle)
}

fn replace_graphics(table: GraphicTable) {
    // Mirror only addresses into the legacy index. Drop old rows in file
    // order, outside the registry lock, as unloading can call sound services.
    let old = {
        let mut current = GRAPHICS.lock().unwrap();
        media().resize(0);
        media().resize(table.rows.len());
        for (&handle, &index) in &table.indices {
            media().set(index, std::ptr::with_exposed_provenance_mut(handle));
        }
        std::mem::replace(&mut *current, table)
    };
    drop(old);
}

fn graphic_new(names: Box<[Box<[u8]>; GRAPHIC_NAMES]>) -> GraphicAllocation {
    let record = EeGameGraphicObject {
        media_kind: EE_MEDIA_KIND_GRAPHIC,
        fields: ee_data::tables::graphic_object_default(),
        mTurretParts: EePtrVec3::default(),
        mOrbitals: EePtrVec3::default(),
        mTags: None,
        mDefaultPoint: ee_base::math::types::Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
        mTopPoint: ee_base::math::types::Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
        mBar: ee_base::math::types::Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
        file_name_hash: ee_render::gfx::rfil::text32(Some(&names[0])),
        mTextures: [None; 14],
        mModels: [None; 14],
        mModel: None,
        mTexture: None,
        mShadowModel: None,
        mShadowTexture: None,
        mSounds1: [0; 14],
        mSounds2: [0; 14],
    };
    GraphicAllocation { record, names, parts: GraphicParts::default() }
}

/// The last reference may belong to a unit or a rendered effect after the
/// database has already detached its table.
fn effect_free(p: *mut c_void) {
    table::release_effect(p as usize);
}

impl EeGameMusicObject {
    fn from_record(record: &[u8]) -> Arc<Self> {
        let mut fields = ee_data::tables::EeDataMusicFields::default();
        let mut name = ee_data::tables::ee_data_music_from_record(record, &mut fields).0;
        name.extend_from_slice(b".sgt");
        Arc::new(Self {
            media_kind: EE_MEDIA_KIND_MUSIC,
            fields,
            usage: EeDataMediaUse::default(),
            filename: name.into_boxed_slice(),
            score_id: AtomicI32::new(-1),
        })
    }

    pub(crate) fn handle(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }

    pub(crate) fn score_id(&self) -> i32 {
        self.score_id.load(Ordering::Acquire)
    }

    fn load_with(&self, load: impl FnOnce(&[u8], &mut i32) -> i32) -> i32 {
        ee_data::media::acquire(
            &self.usage,
            &rust_media_lock(),
            || {
                let mut id = 0;
                let result = load(&self.filename, &mut id);
                if result == 0 {
                    self.score_id.store(id, Ordering::Release);
                }
                result
            },
            || {},
            true,
        )
    }

    pub(crate) fn load(&self) -> i32 {
        self.load_with(|name, id| {
            ee_audio::sound::conductorobj::ee_sound_conductor_load_score(conductor(), name, id) as i32
        })
    }

    fn unload_with(&self, unload: impl FnOnce(i32) -> i32) -> i32 {
        let mut result = 0;
        ee_data::media::release(&self.usage, &rust_media_lock(), || {
            result = unload(self.score_id());
            if result == 5 {
                // The conductor is busy. Keep the last use for the retry.
                return false;
            }
            self.score_id.store(-1, Ordering::Release);
            true
        });
        result
    }

    pub(crate) fn unload(&self) -> i32 {
        self.unload_with(|id| ee_audio::sound::conductorobj::ee_sound_conductor_unload_score(conductor(), id) as i32)
    }
}

#[derive(Default)]
struct EpochSongs {
    songs: Vec<usize>,
    shuffled: Vec<usize>,
}

#[derive(Default)]
struct MusicCatalog {
    songs: BTreeMap<usize, Arc<EeGameMusicObject>>,
    epochs: Vec<EpochSongs>,
}

impl MusicCatalog {
    fn add_epoch(&mut self, songs: impl IntoIterator<Item = Arc<EeGameMusicObject>>) {
        let mut epoch = EpochSongs::default();
        for song in songs {
            let handle = song.handle();
            epoch.songs.push(handle);
            self.songs.entry(handle).or_insert(song);
        }
        self.epochs.push(epoch);
    }

    fn add_rows(&mut self, songs: &[Arc<EeGameMusicObject>], rows: &[i32]) {
        self.add_epoch(rows.iter().filter_map(|&row| songs.get(usize::try_from(row).ok()?).cloned()));
    }

    fn pick(&mut self, epoch: i32, draw: impl FnMut(i32, i32) -> i32) -> Option<Arc<EeGameMusicObject>> {
        let epoch = self.epochs.get_mut(usize::try_from(epoch).ok()?)?;
        let handle = ee_data::tables::pick_song(&epoch.songs, &mut epoch.shuffled, draw)?;
        self.songs.get(&handle).cloned()
    }
}

fn catalog() -> std::sync::MutexGuard<'static, MusicCatalog> {
    static MUSIC: std::sync::LazyLock<Mutex<MusicCatalog>> = std::sync::LazyLock::new(Default::default);
    MUSIC.lock().unwrap_or_else(|e| e.into_inner())
}

/// Clearing the playlists releases their songs. The music thread keeps its
/// current track alive until it finishes unloading it.
pub fn clear_songs() {
    *catalog() = MusicCatalog::default();
}

/// The registry lock is released before entering media callbacks. Keep the
/// row alive and serialize access to its mutable fields through the last step.
fn edit_graphic<T>(object: &GraphicRow, edit: impl FnOnce(&mut GraphicMedia<'_>, &mut GraphicParts) -> T) -> T {
    let mut storage = object.storage.lock().unwrap();
    let GraphicAllocation { record, names, parts } = &mut *storage;
    record.mTurretParts = EePtrVec3::default();
    record.mOrbitals = EePtrVec3::default();
    let mut view = GraphicMedia {
        fields: &record.fields,
        tags: &mut record.mTags,
        default_point: &mut record.mDefaultPoint,
        top_point: &mut record.mTopPoint,
        bar: &mut record.mBar,
        model_name: &names[0][..],
        texture_name: &names[1][..],
        shadow_model_name: &names[30][..],
        shadow_texture_name: &names[31][..],
        model_names: std::array::from_fn(|i| &names[3 + 2 * i][..]),
        texture_names: std::array::from_fn(|i| &names[2 + 2 * i][..]),
        textures: &mut record.mTextures,
        models: &mut record.mModels,
        model: &mut record.mModel,
        texture: &mut record.mTexture,
        shadow_model: &mut record.mShadowModel,
        shadow_texture: &mut record.mShadowTexture,
        sounds: [&record.mSounds1, &record.mSounds2],
    };
    let result = edit(&mut view, parts);
    record.mTurretParts = EePtrVec3::view(&mut parts.turrets);
    record.mOrbitals = EePtrVec3::view(&mut parts.orbitals);
    result
}

impl PartSink for GraphicParts {
    fn turret(
        &mut self,
        position: ee_base::math::types::Ge3DPoint,
        at: &ee_base::math::types::GeTransformation,
        model: ModelHandle,
    ) {
        let part = EeTurretPart { mPosition: position, mTransformation: *at, mModel: Some(model) };
        self.turrets.push(Box::new(part));
    }

    fn orbital(&mut self, model: ModelHandle) {
        let info = ee_render::gfx::effect_reads::model_info(Some(model));
        let speed = ee_render::gfx::effect_orbit::orbital_speed(&info.name);
        self.orbitals.push(Box::new(EeOrbital { mModel: Some(model), mSpeed: speed, mAngle: 0.0 }));
    }

    fn maybe_wheel(&mut self, model: ModelHandle) {
        let info = ee_render::gfx::effect_reads::model_info(Some(model));
        if info.name.len() < 5 || !info.name[..5].eq_ignore_ascii_case(b"wheel") {
            return;
        }
        let radius = info.bounding_box(0).unwrap_or_default().height * 0.5;
        self.wheels.push(EeUnitsWheel { model: Some(model), radius, angle: 0.0 });
    }
}

const GOBJ_HOST: gobj_media::EeGfxGobjHost = gobj_media::EeGfxGobjHost {
    sound_load: |sound| {
        sound_load_media(sound);
    },
    sound_unload: |sound| {
        sound_unload_media(sound);
    },
    load_texture: crate::gamecpp::ro_models::load_animated,
    release_texture: crate::gamecpp::ro_models::release_loaded,
};

fn graphic_load_step(object: &GraphicRow) -> i32 {
    #[cfg(not(test))]
    {
        let data_path = crate::gamecpp::globals::get!(gDataPath);
        let load = crate::gamecpp::global_objects::with_pref(|p| gobj_media::EeGfxGobjLoad {
            data_path,
            pixel_depth: p.mTextureBitDepth as u32,
            mip_levels_to_drop: p.mMIPLevelsToDrop as u32,
            trilinear: p.mTrilinearFilter,
            host: &GOBJ_HOST,
        });
        edit_graphic(object, |view, parts| gobj_media::ee_gfx_gobj_load(view, parts, &load))
    }
    #[cfg(test)]
    {
        let _ = object;
        panic!("no graphics in the tests")
    }
}

fn graphic_unload_step(object: &GraphicRow) -> bool {
    edit_graphic(object, |view, parts| {
        gobj_media::ee_gfx_gobj_unload(view, &GOBJ_HOST);
        *parts = GraphicParts::default();
    });
    true
}

/// `EEGraphicObject::LoadMedia`: loads the models, textures, sounds and parts on first use.
pub fn graphic_load_media(object: P) -> i32 {
    let Some(row) = graphic_row(object) else { return 0 };
    ee_data::media::acquire(&row.usage, &rust_media_lock(), || graphic_load_step(&row), || {}, false)
}

/// Last use releases the models, textures, sounds and parts.
pub fn graphic_unload_media(object: P) -> i32 {
    if let Some(row) = graphic_row(object) {
        ee_data::media::release(&row.usage, &rust_media_lock(), || graphic_unload_step(&row));
    }
    0
}

#[cfg(not(test))]
fn conductor() -> usize {
    let mixer = crate::gamecpp::globals::get!(gConductor) as usize;
    ee_audio::sound::mixerobj::ee_sound_mixer_conductor(mixer)
}

#[cfg(test)]
fn conductor() -> usize {
    panic!("no conductor in the tests")
}

/// `EEMedia::GetCount()`: the media table's size (the area effects' capture).
#[cfg(not(test))]
pub(crate) fn media_count() -> u64 {
    media().len() as u64
}

/// `EEMedia::Get(index)`: the media table's entry, NULL past its end.
pub(crate) fn media_get(index: u64) -> P {
    if index < media().len() as u64 {
        media().at(index as usize) as P
    } else {
        0
    }
}

/// Validated snapshot of a live `EEGraphicObject`'s fields (`None` if not registered in the media table).
pub fn graphic_object_fields_by_handle(object: u64) -> Option<ee_data::tables::EeDataGraphicObjectFields> {
    with_graphic(object as P, |record| record.fields)
}

/// `media->LoadMedia()` (`load`) or `UnloadMedia()`: the kind's body.
pub(crate) fn media_load(media: P, load: bool) {
    media_load_inner(media, load);
}

/// `fprintf` of one line the Rust side formatted.
pub(crate) fn print(file: P, line: &[u8]) {
    if file == 0 {
        return;
    }
    let file = CppFile(file as *mut c_void);
    let stream = file.as_file().as_spec().stream;
    let text = line.split(|&byte| byte == 0).next().unwrap_or_default();
    crate::gamecpp::fwrite_bytes(stream as P, text);
}

/// `UIsNone32`: the sound manager's "none".
fn is_none32(value: i64) -> bool {
    value as u32 == 0xffff_ffff
}

/// Sound handles are opaque keys. A playback operation holds a reference while the
/// table is unlocked, including across callbacks into the sound manager.
pub(crate) struct Sound {
    filename: Box<[u8]>,
    fields: Mutex<EeDataSoundFields>,
    usage: EeDataMediaUse,
    sample: AtomicU32,
}

impl Sound {
    fn new(filename: Box<[u8]>, fields: EeDataSoundFields) -> Self {
        Self { filename, fields: Mutex::new(fields), usage: EeDataMediaUse::default(), sample: AtomicU32::new(0) }
    }

    pub(crate) fn fields(&self) -> EeDataSoundFields {
        *self.fields.lock().unwrap()
    }

    pub(crate) fn sample(&self) -> u32 {
        self.sample.load(Ordering::Acquire)
    }

    fn load_sample(&self, load: impl FnOnce(&[u8], EeDataSoundFields) -> u32) -> Option<u32> {
        if self.filename.is_empty() {
            return None;
        }
        let id = load(&self.filename, self.fields());
        self.sample.store(id, Ordering::Release);
        (id != u32::MAX).then_some(id)
    }

    fn load_with(&self, load: impl FnOnce(&[u8], EeDataSoundFields) -> u32) -> i32 {
        ee_data::media::acquire(
            &self.usage,
            &rust_media_lock(),
            || if self.load_sample(load).is_some() { 0 } else { 9 },
            || {},
            false,
        )
    }

    fn unload_with(&self, unload: impl FnOnce(u32)) {
        ee_data::media::release(&self.usage, &rust_media_lock(), || {
            unload(self.sample());
            self.sample.store(0, Ordering::Release);
            true
        });
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        if self.usage.count() != 0 {
            self.usage.set_count(1);
            self.unload_with(unload_sample);
        }
    }
}

#[derive(Default)]
struct SoundTable {
    rows: Vec<Arc<Sound>>,
    indices: BTreeMap<usize, usize>,
}

impl SoundTable {
    fn push(&mut self, sound: Sound) {
        let row = Arc::new(sound);
        self.indices.insert(Arc::as_ptr(&row) as usize, self.rows.len());
        self.rows.push(row);
    }

    fn handle(&self, index: u32) -> usize {
        self.rows.get(index as usize).map_or(0, |row| Arc::as_ptr(row) as usize)
    }

    fn lookup(&self, handle: usize) -> Option<Arc<Sound>> {
        self.indices.get(&handle).map(|&i| Arc::clone(&self.rows[i]))
    }
}

fn sounds() -> std::sync::MutexGuard<'static, SoundTable> {
    static TABLE: Mutex<SoundTable> = Mutex::new(SoundTable { rows: Vec::new(), indices: BTreeMap::new() });
    TABLE.lock().unwrap()
}

fn replace_sounds(table: SoundTable) {
    // Release the table lock before the old rows unload their samples.
    let old = std::mem::replace(&mut *sounds(), table);
    drop(old);
}

pub(crate) fn sound_obj(handle: P) -> Option<Arc<Sound>> {
    sounds().lookup(handle)
}

pub(crate) fn sound_fields(handle: P) -> EeDataSoundFields {
    sound_obj(handle).map_or_else(EeDataSoundFields::default, |sound| sound.fields())
}

/// `gSoundManager` (the game's; the tests run none).
#[cfg(not(test))]
fn sound_manager() -> usize {
    crate::gamecpp::globals::get!(gSoundManager) as usize
}

#[cfg(test)]
fn sound_manager() -> usize {
    panic!("no sound manager in the tests")
}

fn load_sample(name: &[u8], fields: EeDataSoundFields) -> u32 {
    managerobj::ee_sound_manager_load(sound_manager(), name, fields.mCategory as u32, fields.mMaxInstances as u32)
}

fn unload_sample(id: u32) {
    managerobj::ee_sound_manager_unload(sound_manager(), id);
}

/// Safe re-entrant mutex for the sounds' and songs' use-count lock (replaces `sDatabaseLock`).
struct RecursiveLock {
    state: std::sync::Mutex<(Option<std::thread::ThreadId>, usize)>,
    ready: std::sync::Condvar,
}

impl RecursiveLock {
    const fn new() -> Self {
        Self { state: std::sync::Mutex::new((None, 0)), ready: std::sync::Condvar::new() }
    }

    fn enter(&self) {
        let me = std::thread::current().id();
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while g.0.is_some() && g.0 != Some(me) {
            g = self.ready.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        g.0 = Some(me);
        g.1 += 1;
    }

    fn leave(&self) {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        g.1 = g.1.saturating_sub(1);
        if g.1 == 0 {
            g.0 = None;
            self.ready.notify_one();
        }
    }
}

static RUST_LOCK: RecursiveLock = RecursiveLock::new();

fn rust_lock_enter(_lock: *mut c_void) {
    RUST_LOCK.enter();
}

fn rust_lock_leave(_lock: *mut c_void) {
    RUST_LOCK.leave();
}

fn rust_media_lock() -> EeDataMediaLock {
    EeDataMediaLock { lock: std::ptr::null_mut(), enter: rust_lock_enter, leave: rust_lock_leave, sleep: lock_sleep }
}

// ---- EEGraphicObject

/// `EEDumpGraphicObjectTable`: each graphic object still loaded, with its file name and use count.
pub fn dump_graphic_objects(file: P) {
    print(file, b"\n\n**********Graphic Object Table*********\n\n");
    for object in media().snapshot() {
        if let Some(row) = graphic_row(object as usize) {
            let count = row.usage.count() as i32;
            if count > 0 {
                let name = row.storage.lock().unwrap().names[0].clone();
                print(file, &media_count_line(&name, b" (filename)", count));
            }
        }
    }
}

/// "\t<name><what> has a media count of <count>\n" (the dumps' `%s ... %ld`).
pub fn media_count_line(name: &[u8], what: &[u8], count: i32) -> Vec<u8> {
    [b"\t", name, what, format!(" has a media count of {count}\n").as_bytes()].concat()
}

/// `EEDeleteMediaTable`: every entry deleted, the table emptied.
pub fn delete_media_table() {
    replace_graphics(GraphicTable::default());
}

/// `FindTurretPart`: the index of the turret part on `model` (0, the index out) or 3.
pub fn find_turret_part(object: P, model: Option<ModelHandle>, index: &mut u32) -> i32 {
    let Some(row) = graphic_row(object) else { return 3 };
    let storage = row.storage.lock().unwrap();
    let Some(i) = storage.parts.turrets.iter().position(|part| part.mModel == model) else { return 3 };
    *index = i as u32;
    0
}

// ---- EEGraphicEffect

/// `DumpIDs`: each effect used without being preloaded (its recorded id read as a table index, as the original).
pub fn dump_effect_ids(file: P) {
    let ids = table::ee_gfx_geffect_ids();
    print(file, b"\n\nMEDIA DUMP OF ALL GRAPHIC EFFECTS THAT WERE NOT LOADED CORRECTLY\n\n");
    for id in ids {
        let Some(fields) = table::geffect_fields(id) else { continue };
        let id = fields.mID as i32;
        print(
            file,
            format!(
                "The Graphic Effect {id} (name not available in release) was used without being preloaded, notify a \
                 programmer about this.\n"
            )
            .as_bytes(),
        );
    }
}

pub fn unload_effects() {
    table::clear_effects(crate::gamecpp::release_counted);
}

/// `GetMedia`: the effect's graphic, else a random one of its kind (`kind_count`, `kind_at`: the kind's table).
pub fn effect_media(effect: P, kind_count: impl Fn(i32) -> i32, kind_at: impl Fn(i32, i32) -> P) -> P {
    let graphic = GraphicEffect(effect).object().map_or(0, |g| g.0);
    if graphic != 0 {
        return graphic;
    }
    let kind = ee_render::gfx::effect_reads::GraphicEffect(effect).fields().mKind;
    let count = kind_count(kind);
    let pick = physics_random(0, count.wrapping_sub(1));
    kind_at(kind, pick)
}

// ---- EESoundObject

/// `EESoundObject::Dump`: each sound still loaded, with its use count.
pub fn dump_sounds(file: P) {
    print(file, b"\n\n**********Sound Object Table*********\n\n");
    let rows = sounds().rows.clone();
    for row in rows {
        let count = row.usage.count() as i32;
        if count > 0 {
            print(file, &media_count_line(&row.filename, b"", count));
        }
    }
}

pub fn unload_sounds() {
    replace_sounds(SoundTable::default());
}

/// `EESoundObject::Play(volume, pan, pitch)`: loads the sample and plays it once (registered as a one-shot; the
/// sample unloaded again when it does not play); 9 when it fails.
pub fn play_sound(sound: P, volume: f32, pan: f32, pitch: f32) -> i32 {
    let Some(sound) = sound_obj(sound) else { return 9 };
    let Some(sample) = sound.load_sample(load_sample) else { return 9 };
    let handle = managerobj::ee_sound_manager_play(sound_manager(), sample, volume, pan, pitch, false);
    if is_none32(i64::from(handle)) {
        managerobj::ee_sound_manager_unload(sound_manager(), sample);
        return 9;
    }
    managerobj::ee_sound_manager_register_one_shot(sound_manager(), sample, handle);
    0
}

// ---- EEMusicObject

/// `ReadNewMusic`: "Data\Music\New Music.txt" (a score name and four reverb values) as a music record into `out`;
/// the result of the first failing file call, else 0.
pub fn read_new_music(out: &mut [u8]) -> i32 {
    use ee_base::fs::spec::TempSpec;
    let mut directory = TempSpec::startup();
    let startup = TempSpec::startup();
    let mut file = TempSpec::new();
    // the original's "Data\Music\\" (sic: "\M" is an M)
    directory.0.directory.append_str("DataMusic\\");
    let mut result = directory.0.first_file(c"New Music.txt", &mut file.0, &startup.0.volume, &startup.0.directory);
    if result == 0 {
        result = file.0.fopen(c"r");
        if result == 0 {
            let (name, reverb) = scan_new_music(&file.0.read_stream());
            let nlen = name.iter().position(|&b| b == 0).unwrap_or(name.len());
            ee_data::tables::ee_data_new_music_record(&name[..nlen], reverb, out);
            result = file.0.close();
        }
    }
    result
}

/// `fscanf(file, "%255s\n")` then four `fscanf(file, "%f\n")`: the score's name (at most 255 bytes, NUL-terminated)
/// and the reverb values (a value that does not scan stays 0, and so do the ones after it).
fn scan_new_music(text: &[u8]) -> ([u8; 0x100], [f32; 4]) {
    let mut name = [0u8; 0x100];
    let mut reverb = [0f32; 4];
    let mut words = text.split(|b| b.is_ascii_whitespace()).filter(|w| !w.is_empty());
    if let Some(word) = words.next() {
        let n = word.len().min(255);
        name[..n].copy_from_slice(&word[..n]);
        for value in reverb.iter_mut() {
            match words.next().and_then(|w| std::str::from_utf8(w).ok()).and_then(|w| w.parse::<f32>().ok()) {
                Some(v) => *value = v,
                None => break,
            }
        }
    }
    (name, reverb)
}

// ---- the tables' loads (EEDbReadLeadRecords' shape: the count, then each record after its lead strings)

/// Reads a counted table from an open file: the u32 count, `begin(count)` (false: no records), then for each record
/// `lead(index)` and `each(index, bytes)` (a failed read still hands the buffer on). Returns the last read status.
pub fn read_records<F: FsFile>(
    file: &mut F,
    size: usize,
    begin: impl FnMut(u32) -> bool,
    mut lead: impl FnMut(u32),
    mut each: impl FnMut(u32, &[u8]),
) -> i32 {
    read_prefixed(file, size, begin, |_, i| lead(i), |i, bytes, ()| each(i, bytes))
}

/// Move the row's owned prefix into its decoder, including on a short read.
fn read_prefixed<F: FsFile, T>(
    file: &mut F,
    size: usize,
    mut begin: impl FnMut(u32) -> bool,
    mut lead: impl FnMut(&mut F, u32) -> T,
    mut each: impl FnMut(u32, &[u8], T),
) -> i32 {
    let mut record = vec![0u8; size];
    let mut count = 0u32;
    let mut result = file.read_u32(&mut count);
    if result == 0 && begin(count) {
        for i in 0..count {
            let prefix = lead(file, i);
            result = file.read_bytes(&mut record).0 as i32;
            each(i, &record, prefix);
        }
    }
    result
}

/// [`read_records`] over the C++ file `file`, opened for reading first and closed after.
fn read_table<T>(
    file: P,
    size: usize,
    begin: impl FnMut(u32) -> bool,
    lead: impl FnMut(&mut CppFile, u32) -> T,
    each: impl FnMut(u32, &[u8], T),
) -> i32 {
    crate::gamecpp::gameops_direct::file_open_read(file, &[], &[]);
    let result = read_prefixed(&mut CppFile(file as *mut c_void), size, begin, lead, each);
    crate::gamecpp::gameops_direct::file_close(file, &[], &[]);
    result
}

/// `gPhysics->GetRandom(minimum, maximum)`.
#[cfg(not(test))]
fn physics_random(minimum: i32, maximum: i32) -> i32 {
    let physics = crate::gamecpp::globals::get!(gPhysics);
    // SAFETY: the game's live physics
    crate::rts::physics::physics_random_range(physics as usize, (minimum, maximum))
}

#[cfg(test)]
fn physics_random(_: i32, _: i32) -> i32 {
    panic!("no physics in the tests")
}

/// `EESoundObject::Get`: the sound at a table index, NULL past the end.
pub(crate) fn sound_get(index: u32) -> P {
    sounds().handle(index)
}

/// The calamity capture stores the table size for an unknown sound.
pub(crate) fn sound_object_index(sound: P) -> i64 {
    let table = sounds();
    table.indices.get(&sound).copied().unwrap_or(table.rows.len()) as i64
}

/// Publish the complete table after decoding all rows. As before, a missing
/// count leaves the old table intact and a short row is still decoded.
pub fn load_sounds(file: P) -> i32 {
    let mut next = SoundTable::default();
    let mut started = false;
    let result = read_table(
        file,
        ee_data::tables::ee_data_sound_record_size(),
        |_| {
            started = true;
            true
        },
        |file, _| {
            let mut name = OwnedUString(EeUStringObj::new());
            ustring_load(name.as_record_mut().expect("allocated sample name"), file);
            Box::<[u8]>::from(name.bytes())
        },
        |_, record, name| {
            let mut fields = EeDataSoundFields::default();
            ee_data::tables::ee_data_sound_from_record(record, &mut fields);
            next.push(Sound::new(name, fields));
        },
    );
    if started {
        replace_sounds(next);
    }
    result
}

/// File, texture, fourteen pairs of part names, shadow model and texture.
const GRAPHIC_NAMES: usize = 32;

fn graphic_names(file: &mut dyn FsFile) -> Box<[Box<[u8]>; GRAPHIC_NAMES]> {
    let mut name = OwnedUString(EeUStringObj::new());
    ustring_load(name.as_record_mut().expect("allocated scratch name"), file); // skipped name
    Box::new(std::array::from_fn(|_| {
        ustring_load(name.as_record_mut().expect("allocated scratch name"), file);
        Box::<[u8]>::from(name.bytes())
    }))
}

/// A graphic is published only after its record and sound links are complete.
pub fn load_graphic_objects(file: P) -> i32 {
    let mut next = GraphicTable::default();
    let mut started = false;
    let result = read_table(
        file,
        ee_data::tables::ee_data_graphic_object_record_size(),
        |_| {
            started = true;
            true
        },
        |file, _| graphic_names(file),
        |_, record, names| {
            let mut owner = graphic_new(names);
            let obj = &mut owner.record;
            let sounds = ee_data::tables::ee_data_graphic_object_from_record(record, &mut obj.fields);
            for k in 0..sounds.sound1.len() {
                let s1 = sound_get(sounds.sound1[k]);
                obj.mSounds1[k] = s1;
                if s1 == 0 {
                    obj.fields.mSound1Frames[k] = u32::MAX;
                }
                let s2 = sound_get(sounds.sound2[k]);
                obj.mSounds2[k] = s2;
                if s2 == 0 {
                    obj.fields.mSound2Frames[k] = u32::MAX;
                }
            }
            next.push(owner);
        },
    );
    if started {
        replace_graphics(next);
    }
    result
}

/// `EEGraphicEffect::LoadTable`: the effects (rows that are not effects stay NULL), their follow-on links, the table.
pub fn load_effects(file: P) -> i32 {
    let mut rows = Vec::new();
    let result = read_table(
        file,
        ee_data::tables::ee_data_graphic_effect_record_size(),
        |_| true,
        |_, _| {},
        |_, record, ()| {
            let mut fields = EeDataGraphicEffectFields::default();
            let mut link = EeDataGraphicEffectLinks::default();
            let is_effect = ee_data::tables::ee_data_graphic_effect_from_record(record, &mut fields, &mut link);
            rows.push(is_effect.then(|| table::EffectRow {
                fields,
                object: media_get(link.media as u64),
                linked: link.linked,
            }));
        },
    );
    // SAFETY: the renderer owns the registered graphic effect records, with
    // the UReferenceCounter prefix. Only its last release removes a record.
    let kind = unsafe {
        ee_base::util::refcount::ee_ref_kind_rust(ee_base::util::refcount::EeRefKind::GraphicEffect, effect_free)
    };
    table::replace_effects(rows, kind, EE_MEDIA_KIND_EFFECT, crate::gamecpp::release_counted);
    result
}

/// `EEMusicObject::LoadTable`: the songs by epoch (a "New Music.txt" override plays in every epoch instead of the
/// table); the rules' per-epoch music from each row's flags (a no-op when epochs.yaml names it).
pub fn load_music(file: P) -> i32 {
    let size = ee_data::tables::ee_data_music_record_size();
    let mut record = vec![0u8; size];
    let mut next = MusicCatalog::default();
    music_random().seed = ee_base::time::ee_time_get();
    let mut result = read_new_music(&mut record);
    if result != 0 {
        let mut songs = Vec::new();
        result = read_table(
            file,
            size,
            |_| true,
            |_, _| {},
            |index, row, ()| {
                songs.push(EeGameMusicObject::from_record(row));
                let mut flags = [false; 14];
                ee_data::tables::ee_data_music_epoch_flags(row, &mut flags);
                ee_data::ffi::game_rules_mut().set_music_from_flags(index as i32, &flags);
            },
        );
        for epoch in &ee_data::ffi::game_rules().epochs {
            next.add_rows(&songs, &epoch.music);
        }
    } else {
        let song = EeGameMusicObject::from_record(&record);
        for _ in &ee_data::ffi::game_rules().epochs {
            next.add_epoch([Arc::clone(&song)]);
        }
    }
    *catalog() = next;
    result
}

// ---- the media uses (ee/EEMediaUse.h's acquire and release over the sounds' and songs' Rust lock)

fn lock_sleep() {
    ee_base::plat_core::time::PlatSleep(1);
}

/// The first user loads the sample. Return 9 if it has no name or fails to load.
pub fn sound_load_media(sound: P) -> i32 {
    sound_obj(sound).map_or(9, |row| row.load_with(load_sample))
}

pub fn sound_unload_media(sound: P) -> i32 {
    if let Some(row) = sound_obj(sound) {
        row.unload_with(unload_sample);
    }
    0
}

/// `gMusicRandom` (EEMusicObject.cpp's song shuffle generator; `URandomIntegers()`: seed 1, reseeded by the
/// music table's load).
fn music_random() -> std::sync::MutexGuard<'static, ee_base::random::EeURandom> {
    static RANDOM: std::sync::Mutex<ee_base::random::EeURandom> = std::sync::Mutex::new(ee_base::random::EeURandom {
        seed: 1,
        multiplier: 0x343fd,
        modulus: 0x8000_0000,
        increment: 0x269ec3,
    });
    RANDOM.lock().unwrap_or_else(|e| e.into_inner())
}

/// Draw from the epoch's shuffled list. The caller owns the selected song.
pub(crate) fn random_song(epoch: i32) -> Option<Arc<EeGameMusicObject>> {
    catalog().pick(epoch, |minimum, maximum| music_random().generate_int(minimum, maximum))
}

// ---- the C++ forwards

pub fn ee_preload_delete_media_table() {
    delete_media_table()
}

pub fn ee_preload_find_turret_part(object: u64, model: Option<ModelHandle>, index: &mut u32) -> i32 {
    let mut found = 0;
    let result = find_turret_part(object as P, model, &mut found);
    if result == 0 {
        *index = found;
    }
    result
}

pub fn ee_preload_unload_effects() {
    unload_effects()
}

#[cfg_attr(test, allow(dead_code))]
pub(crate) fn effect_media_of(effect: P) -> P {
    effect_media(
        effect,
        |kind| table::ee_gfx_geffect_kind_count(kind) as i32,
        |kind, at| table::ee_gfx_geffect_kind_at(kind, at) as P,
    )
}

pub fn ee_preload_unload_sounds() {
    unload_sounds()
}

pub(crate) fn load_sounds_file(file: *mut c_void) -> i32 {
    load_sounds(file as P)
}

pub(crate) fn load_graphic_objects_file(file: *mut c_void) -> i32 {
    load_graphic_objects(file as P)
}

pub(crate) fn load_effects_file(file: *mut c_void) -> i32 {
    load_effects(file as P)
}

pub(crate) fn load_music_file(file: *mut c_void) -> i32 {
    load_music(file as P)
}

// ---- EEMedia's kinds (LLE/UI round 8: were its vtable's LoadMedia/UnloadMedia overrides)

/// `EEGraphicObject` (the media table's).
pub const EE_MEDIA_KIND_GRAPHIC: usize = 0;
/// `EEMusicObject`.
pub const EE_MEDIA_KIND_MUSIC: usize = 2;
/// `EEGraphicEffect`.
pub const EE_MEDIA_KIND_EFFECT: usize = 3;

/// Ignore cleared or stale selections in the debug sound controls.
pub(crate) fn sound_set_volume(sound: usize, volume: f32) {
    if let Some(row) = sound_obj(sound) {
        row.fields.lock().unwrap().mVolume = volume;
    }
}

/// Copy the aim point while the graphic is registered and its model is loaded.
pub(crate) fn graphic_default_point(object: usize) -> Option<ee_base::math::types::Ge3DPoint> {
    with_graphic(object, |record| record.mModel.map(|_| record.mDefaultPoint))?
}

pub(crate) fn graphic_sound(model: usize, second: bool, index: usize) -> usize {
    let Some(row) = graphic_row(model) else { return 0 };
    let storage = row.storage.lock().unwrap();
    let record = &storage.record;
    let slots = if second { &record.mSounds2 } else { &record.mSounds1 };
    slots.get(index).copied().unwrap_or_default()
}

pub(crate) fn graphic_orbital(handle: usize, index: usize) -> Option<ee_sim::world::unit_fields::EeUnitsOrbital> {
    let row = graphic_row(handle)?;
    let storage = row.storage.lock().unwrap();
    let src = storage.parts.orbitals.get(index)?;
    Some(ee_sim::world::unit_fields::EeUnitsOrbital { model: src.mModel, speed: src.mSpeed, angle: src.mAngle })
}

pub(crate) fn graphic_wheel(handle: usize, index: usize) -> Option<EeUnitsWheel> {
    let row = graphic_row(handle)?;
    let storage = row.storage.lock().unwrap();
    storage.parts.wheels.get(index).copied()
}

pub(crate) fn graphic_wheel_count(handle: usize) -> usize {
    graphic_row(handle).map_or(0, |row| row.storage.lock().unwrap().parts.wheels.len())
}

/// Take a snapshot before calling back into the game or renderer.
pub(crate) fn with_graphic<R>(handle: usize, read: impl FnOnce(&EeGameGraphicObject) -> R) -> Option<R> {
    let row = graphic_row(handle)?;
    let storage = row.storage.lock().unwrap();
    Some(read(&storage.record))
}

pub(crate) fn graphic_part_count(handle: usize, turrets: bool) -> usize {
    let Some(row) = graphic_row(handle) else { return 0 };
    let storage = row.storage.lock().unwrap();
    if turrets {
        storage.parts.turrets.len()
    } else {
        storage.parts.orbitals.len()
    }
}

pub(crate) fn graphic_turret(handle: usize, index: usize) -> Option<EeTurretPart> {
    let row = graphic_row(handle)?;
    let storage = row.storage.lock().unwrap();
    storage.parts.turrets.get(index).map(|p| **p)
}

/// `((EESoundObject*)sound)->mSampleID`.
pub(crate) fn sound_sample_id(sound: usize) -> u32 {
    sound_obj(sound).map_or(0, |row| row.sample())
}

/// Identify legacy handles by their owners. Never dereference the kind word
/// of a stale media pointer. The effect's media base follows its refcount.
pub(crate) fn media_load_inner(handle: P, load: bool) -> i32 {
    if handle == 0 {
        return 0;
    }
    if media().contains(handle as u64) {
        return if load { graphic_load_media(handle) } else { graphic_unload_media(handle) };
    }
    if let Some(row) = sound_obj(handle) {
        if load {
            return row.load_with(load_sample);
        }
        row.unload_with(unload_sample);
        return 0;
    }
    let song = catalog().songs.get(&handle).cloned();
    if let Some(song) = song {
        return if load { song.load() } else { song.unload() };
    }
    if let Some(effect) = handle.checked_sub(core::mem::offset_of!(EeGameGraphicEffect, media_kind)) {
        if load {
            effect_load(effect, false);
        } else {
            effect_unload(effect);
        }
    }
    0
}

const GEFFECT_HOST: table::EeGfxGeffectHost = table::EeGfxGeffectHost {
    media_count: |object| graphic_row(object).map(|row| row.usage.count()),
    media_load: |object| {
        if media().contains(object as u64) {
            graphic_load_media(object);
        }
    },
    media_unload: |object| {
        if media().contains(object as u64) {
            graphic_unload_media(object);
        }
    },
};

pub fn effect_load(effect: P, on_demand: bool) {
    table::ee_gfx_geffect_load(effect, on_demand, &GEFFECT_HOST);
}

pub fn effect_unload(effect: P) {
    table::ee_gfx_geffect_unload(effect, &GEFFECT_HOST);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_handles_resolve_by_row_and_playback_can_outlive_the_table() {
        let mut table = SoundTable::default();
        let fields = EeDataSoundFields { mVolume: 0.5, mCategory: 3, mLooping: true, ..Default::default() };
        table.push(Sound::new(Box::from(&b"first.wav"[..]), fields));
        let key = table.handle(0);
        table.push(Sound::new(Box::from(&b"second.wav"[..]), fields));
        assert_ne!(key, 0);
        assert_eq!(table.handle(0), key);
        assert_ne!(table.handle(1), key);
        assert_eq!(table.handle(2), 0);
        assert!(table.lookup(0).is_none());
        assert!(table.lookup(usize::MAX).is_none());
        let playing = table.lookup(key).unwrap();
        let weak = Arc::downgrade(&playing);
        let other = Arc::downgrade(&table.rows[1]);
        *playing.fields.lock().unwrap() = EeDataSoundFields { mVolume: 0.75, ..fields };
        assert_eq!(table.lookup(key).unwrap().fields().mVolume, 0.75);
        assert_eq!(table.rows[1].fields(), fields);
        drop(table);
        assert!(other.upgrade().is_none());
        assert_eq!(&*playing.filename, b"first.wav");
        assert!(playing.fields().mLooping);
        drop(playing);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn sound_first_load_and_last_release_share_one_sample() {
        let sound = Sound::new(Box::from(&b"test.wav"[..]), EeDataSoundFields::default());
        let first = sound.load_with(|name, _| {
            assert_eq!(name, b"test.wav");
            71
        });
        let second = sound.load_with(|_, _| unreachable!());
        let sample = sound.sample();
        let mut released = Vec::new();
        sound.unload_with(|id| released.push(id));
        let remaining = sound.sample();
        sound.unload_with(|id| released.push(id));
        assert_eq!((first, second), (0, 0));
        assert_eq!((sample, remaining), (71, 71));
        assert_eq!(released, [71]);
        assert_eq!(sound.sample(), 0);
        assert_eq!(sound.usage.count(), 0);
    }

    #[test]
    fn failed_sound_load_still_needs_the_matching_release() {
        for (name, expected) in [(&b""[..], 0), (&b"missing.wav"[..], u32::MAX)] {
            let sound = Sound::new(Box::from(name), EeDataSoundFields::default());
            let result = sound.load_with(|_, _| u32::MAX);
            let count = sound.usage.count();
            let mut released = None;
            sound.unload_with(|id| released = Some(id));
            assert_eq!((result, count, released), (9, 1, Some(expected)));
            assert_eq!(sound.sample(), 0);
        }
    }

    fn test_song(name: &[u8]) -> Arc<EeGameMusicObject> {
        let mut record = vec![0; ee_data::tables::ee_data_music_record_size()];
        ee_data::tables::ee_data_new_music_record(name, [0.25, 0.5, 0.75, 1.0], &mut record);
        EeGameMusicObject::from_record(&record)
    }

    #[test]
    fn epochs_share_songs_and_playback_outlives_catalog_teardown() {
        let mut library = MusicCatalog::default();
        let songs = [test_song(b"first"), test_song(b"second"), test_song(b"unused")];
        let unused = Arc::downgrade(&songs[2]);
        library.add_rows(&songs, &[-1, 0, 9, 1]);
        library.add_rows(&songs, &[1, 1]);
        drop(songs);
        assert!(unused.upgrade().is_none());
        assert_eq!(library.songs.len(), 2);
        assert!(library.pick(-1, |_, _| unreachable!()).is_none());
        assert!(library.pick(2, |_, _| unreachable!()).is_none());
        let selected = library.pick(0, |lo, _| lo).unwrap();
        assert_eq!(&*selected.filename, b"second.sgt");
        assert_eq!(selected.fields.mReverbGain, 0.25);
        assert_eq!(&*library.pick(0, |_, _| unreachable!()).unwrap().filename, b"first.sgt");
        assert!(Arc::ptr_eq(&selected, &library.pick(1, |lo, _| lo).unwrap()));
        assert!(Arc::ptr_eq(&selected, &library.pick(1, |_, _| unreachable!()).unwrap()));
        let weak = Arc::downgrade(&selected);
        drop(library);
        assert_eq!(Arc::strong_count(&selected), 1);
        drop(selected);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn score_load_failure_and_busy_unload_keep_the_expected_reference_counts() {
        let song = test_song(b"Theme");
        assert_eq!(song.load_with(|_, _| 9), 9);
        assert_eq!((song.score_id(), song.usage.count()), (-1, 0));
        assert_eq!(
            song.load_with(|name, id| {
                assert_eq!(name, b"Theme.sgt");
                *id = 12;
                0
            }),
            0
        );
        assert_eq!(song.load_with(|_, _| unreachable!()), 0);
        assert_eq!((song.score_id(), song.usage.count()), (12, 2));
        assert_eq!(song.unload_with(|_| unreachable!()), 0);
        assert_eq!(song.unload_with(|_| 5), 5);
        assert_eq!((song.score_id(), song.usage.count()), (12, 1));
        assert_eq!(
            song.unload_with(|id| {
                assert_eq!(id, 12);
                0
            }),
            0
        );
        assert_eq!((song.score_id(), song.usage.count()), (-1, 0));
    }

    #[test]
    fn the_dump_lines_are_the_printf_texts() {
        assert_eq!(media_count_line(b"a.cem", b" (filename)", 3), b"\ta.cem (filename) has a media count of 3\n");
        assert_eq!(media_count_line(b"boom", b"", -1), b"\tboom has a media count of -1\n");
    }

    #[test]
    fn none_is_all_ones_in_32_bits() {
        assert!(is_none32(0xffff_ffff));
        assert!(is_none32(-1));
        assert!(!is_none32(0));
        assert!(!is_none32(0x1_0000_0000));
    }

    #[test]
    fn stale_media_handles_do_not_read_unallocated_kind_words() {
        for handle in [0, 1, usize::MAX] {
            assert_eq!(media_load_inner(handle, true), 0);
            assert_eq!(media_load_inner(handle, false), 0);
        }
    }

    /// A table file in memory: count followed by optional lead strings and records.
    struct Mem(Vec<u8>, usize);

    impl FsFile for Mem {
        fn read_u32(&mut self, value: &mut u32) -> i32 {
            if self.1 + 4 > self.0.len() {
                return 1;
            }
            *value = u32::from_le_bytes(self.0[self.1..self.1 + 4].try_into().unwrap());
            self.1 += 4;
            0
        }
        fn read_bytes(&mut self, out: &mut [u8]) -> (i32, u32) {
            let n = out.len().min(self.0.len() - self.1);
            out[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
            self.1 += n;
            (if n == out.len() { 0 } else { 1 }, n as u32)
        }
    }

    #[test]
    fn graphic_names_keep_their_layout_and_row_ownership() {
        use std::mem::{offset_of, size_of};
        assert_eq!(offset_of!(GraphicAllocation, record), 0);
        assert_eq!(size_of::<EePtrVec3>(), 3 * size_of::<usize>());

        let mut data = 2_u32.to_le_bytes().to_vec();
        for row in 0..2u8 {
            for slot in 0..=GRAPHIC_NAMES {
                let name = format!("{row}-{slot}\0ignored\0");
                data.extend_from_slice(&(name.len() as u32).to_le_bytes());
                data.extend_from_slice(name.as_bytes());
            }
            data.push(row);
        }
        let mut file = Mem(data, 0);
        let mut owners = Vec::new();
        let result = read_prefixed(
            &mut file,
            1,
            |count| count == 2,
            |file, _| graphic_names(file),
            |row, record, names| {
                assert_eq!(record, &[row as u8]);
                owners.push(graphic_new(names));
            },
        );
        assert_eq!(result, 0);
        assert_eq!(owners.len(), 2);
        for (row, owner) in owners.iter().enumerate() {
            assert_eq!(owner.record.file_name_hash, ee_render::gfx::rfil::text32(Some(format!("{row}-1").as_bytes())));
            for (slot, name) in owner.names.iter().enumerate() {
                assert_eq!(name.as_ref(), format!("{row}-{}", slot + 1).as_bytes());
            }
        }
    }

    #[test]
    fn graphic_handles_expire_without_invalidating_an_in_flight_reader() {
        let mut table = GraphicTable::default();
        let make = || graphic_new(Box::new(std::array::from_fn(|_| Box::<[u8]>::default())));
        let mut skipped = make();
        skipped.record.fields.mMediaIndex = 0;
        table.push(skipped);
        assert!(table.rows[0].is_none());
        assert!(table.lookup(0).is_none());
        let mut owner = make();
        owner.record.fields.mMediaIndex = 7;
        table.push(owner);
        let handle = *table.indices.keys().next().unwrap();
        for _ in 0..32 {
            table.push(make());
        }
        let reader = table.lookup(handle).unwrap();
        let weak = Arc::downgrade(&reader);
        assert_eq!(std::ptr::from_ref(&reader.storage.lock().unwrap().record).expose_provenance(), handle);
        assert_eq!(reader.storage.lock().unwrap().record.fields.mMediaIndex, 7);
        assert_eq!(reader.storage.lock().unwrap().record.file_name_hash, ee_render::gfx::rfil::text32(Some(b"")));
        edit_graphic(&reader, |_, parts| {
            parts.wheels.push(EeUnitsWheel { model: None, radius: 4.0, angle: 1.0 });
        });
        reader.usage.set_count(2);
        drop(std::mem::take(&mut table));
        assert!(table.lookup(handle).is_none());
        assert_eq!(reader.storage.lock().unwrap().parts.wheels[0].radius, 4.0);
        drop(reader);
        assert!(weak.upgrade().is_none());
        drop(std::mem::take(&mut table));
    }

    #[test]
    fn part_views_follow_reallocation_and_clear() {
        let mut parts = GraphicParts::default();
        let mut first_orbital = None;
        for index in 0..128 {
            parts.orbitals.push(Box::new(EeOrbital { mModel: None, mSpeed: index as f32, mAngle: 0.0 }));
            let view = EePtrVec3::view(&mut parts.orbitals);
            assert_eq!(view.first, parts.orbitals.as_mut_ptr().expose_provenance());
            assert_eq!(view.last, parts.orbitals.as_mut_ptr().wrapping_add(index + 1).expose_provenance());
            assert_eq!(
                view.end,
                parts.orbitals.as_mut_ptr().wrapping_add(parts.orbitals.capacity()).expose_provenance()
            );
            let address = std::ptr::from_ref(parts.orbitals[0].as_ref());
            assert_eq!(*first_orbital.get_or_insert(address), address);
        }
        parts = GraphicParts::default();
        let view = EePtrVec3::view(&mut parts.orbitals);
        assert_eq!((view.first, view.last, view.end), (0, 0, 0));
    }

    #[test]
    fn empty_debug_selections_do_not_touch_records() {
        assert_eq!(graphic_sound(0, true, 13), 0);
        assert!(graphic_default_point(0).is_none());
        sound_set_volume(0, 0.5);
    }

    #[test]
    fn a_table_is_its_count_then_each_record_after_its_lead() {
        let mut file = Mem(vec![2, 0, 0, 0, 1, 2, 3, 4, 5, 6], 0);
        let mut seen = Vec::new();
        let mut leads = Vec::new();
        let result = read_records(
            &mut file,
            3,
            |n| {
                assert_eq!(n, 2);
                true
            },
            |i| leads.push(i),
            |i, r| seen.push((i, r.to_vec())),
        );
        assert_eq!(result, 0);
        assert_eq!(leads, [0, 1]);
        assert_eq!(seen, [(0, vec![1, 2, 3]), (1, vec![4, 5, 6])]);
    }

    #[test]
    fn a_short_record_is_still_handed_on_and_its_status_returned() {
        let mut file = Mem(vec![2, 0, 0, 0, 1, 2, 3, 4], 0);
        let mut seen = Vec::new();
        let result = read_records(&mut file, 3, |_| true, |_| {}, |i, r| seen.push((i, r.to_vec())));
        assert_eq!(result, 1);
        // the buffer keeps the last record's bytes past a short read
        assert_eq!(seen, [(0, vec![1, 2, 3]), (1, vec![4, 2, 3])]);
    }

    #[test]
    fn no_count_or_a_refused_begin_reads_no_record() {
        let mut file = Mem(vec![1, 0], 0);
        assert_eq!(read_records(&mut file, 3, |_| panic!("no count"), |_| {}, |_, _| panic!()), 1);
        let mut file = Mem(vec![1, 0, 0, 0, 9, 9, 9], 0);
        assert_eq!(read_records(&mut file, 3, |_| false, |_| panic!(), |_, _| panic!()), 0);
        assert_eq!(file.1, 4);
    }
}
