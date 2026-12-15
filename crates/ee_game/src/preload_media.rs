//! The data pre-loading thread's media objects' bodies (world lane round 2): the graphic object table's dump and
//! delete and the turret part lookup (`EEGraphicObject`), the graphic effects' links, dump, unload and random graphic
//! (`EEGraphicEffect`), the sound table's dump and unload and a one-shot play (`EESoundObject`), the music table's
//! "New Music.txt" override and shared per-epoch songs.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

use ee_audio::sound::managerobj;
use ee_base::fs::{CppFile, FsFile};
use ee_base::ustring::{ustring_load, EeUStringObj, OwnedUString};
use ee_data::db_tables::media;
use ee_data::media::{EeDataMediaLock, EeDataMediaUse};
use ee_sim::ids::SoundInstanceHandle;
use ee_sim::units::audio::{Sample, Voice};

use ee_data::tables::{EeDataGraphicEffectFields, EeDataGraphicEffectLinks, EeDataSoundFields};
use ee_render::gfx::gobj_media::{self, GraphicMedia};

use ee_sim::geom::model_handle::ModelHandle;
#[cfg(test)]
use ee_sim::geom::{graphic::Tags, graphic_store::part_snapshot};
#[cfg(test)]
use ee_sim::world::unit_fields::EeUnitsWheel;

type P = usize;

// ---- Rust-allocated EEGraphicObject, EEGraphicEffect, EEMusicObject

pub use ee_sim::geom::graphic_store::EeGameGraphicObject;
#[cfg(test)]
use ee_sim::geom::graphic_store::{EeOrbital, EeTurretPart};
use ee_sim::geom::graphic_store::{
    GraphicAllocation, GraphicLease, GraphicParts, GraphicRow, GraphicTable, GRAPHIC_NAMES,
};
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

use ee_sim::geom::collision::CollisionStore;

struct GraphicRelease(Arc<GraphicRow>, CollisionStore);

impl ee_sim::geom::graphic_store::GraphicMedia for GraphicRelease {
    fn load_media(&self, load: bool) -> i32 {
        let row = &self.0;
        if load {
            ee_data::media::acquire(&row.usage, &rust_media_lock(), || graphic_load_step(row, &self.1), || {}, false)
        } else {
            ee_data::media::release(&row.usage, &rust_media_lock(), || graphic_unload_step(row));
            0
        }
    }
}

impl Drop for GraphicRelease {
    fn drop(&mut self) {
        let row = &self.0;
        if row.usage.count() != 0 && !row.storage.is_poisoned() {
            row.usage.set_count(1);
            ee_data::media::release(&row.usage, &rust_media_lock(), || graphic_unload_step(row));
        }
    }
}

fn graphic_row(handle: usize) -> Option<Arc<GraphicLease>> {
    crate::sim_world::shared().graphics.lookup(handle)
}

fn replace_graphics(file: Option<P>) -> i32 {
    let session = crate::sim_world::shared();
    let (result, table) = match file {
        Some(file) => read_graphics(file, &session.collision),
        None => (0, Some(GraphicTable::default())),
    };
    let Some(table) = table else { return result };
    let old = session.graphics.replace(table, |next| {
        media().resize(0);
        media().resize(next.row_count());
        for (&handle, &index) in next.indices() {
            media().set(index, std::ptr::with_exposed_provenance_mut(handle));
        }
    });
    drop(old);
    result
}

fn graphic_new(names: Box<[Box<[u8]>; GRAPHIC_NAMES]>) -> GraphicAllocation {
    let record =
        EeGameGraphicObject { file_name_hash: ee_render::gfx::rfil::text32(Some(&names[0])), ..Default::default() };
    GraphicAllocation { record, names, parts: GraphicParts::default() }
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
    edit(&mut view, parts)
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

fn graphic_load_step(object: &GraphicRow, collision: &CollisionStore) -> i32 {
    #[cfg(not(test))]
    {
        let data_path = crate::gamecpp::globals::get!(gDataPath);
        let load = crate::gamecpp::global_objects::with_pref(|p| gobj_media::EeGfxGobjLoad {
            collision,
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
        let _ = (object, collision);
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
    graphic_row(object).map_or(0, |row| row.load_media(true))
}

/// Last use releases the models, textures, sounds and parts.
pub fn graphic_unload_media(object: P) -> i32 {
    graphic_row(object).map_or(0, |row| row.load_media(false))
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
    record: ee_sim::units::audio::SoundRecord,
    usage: EeDataMediaUse,
}

impl Sound {
    fn new(filename: Box<[u8]>, fields: EeDataSoundFields) -> Self {
        Self { filename, record: ee_sim::units::audio::SoundRecord::new(fields), usage: EeDataMediaUse::default() }
    }

    pub(crate) fn fields(&self) -> EeDataSoundFields {
        self.record.snapshot().0
    }

    pub(crate) fn sample(&self) -> u32 {
        self.record.snapshot().1
    }

    fn load_sample(&self, load: impl FnOnce(&[u8], EeDataSoundFields) -> u32) -> Option<u32> {
        if self.filename.is_empty() {
            return None;
        }
        let id = load(&self.filename, self.fields());
        self.record.set_sample(id);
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
            self.record.set_sample(0);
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

    fn publish(&self, sounds: &ee_sim::units::audio::Sounds) {
        sounds.replace(self.rows.iter().map(|row| {
            let sample = Arc::downgrade(row);
            let sample: std::sync::Weak<dyn Sample> = sample;
            (Arc::as_ptr(row) as usize, sample)
        }));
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
    let owner = crate::sim_world::shared();
    let old = {
        let mut current = sounds();
        table.publish(&owner.sounds);
        std::mem::replace(&mut *current, table)
    };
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
    replace_graphics(None);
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
    let session = crate::sim_world::shared();
    let ids = session.graphic_effects.ids();
    print(file, b"\n\nMEDIA DUMP OF ALL GRAPHIC EFFECTS THAT WERE NOT LOADED CORRECTLY\n\n");
    for id in ids {
        let Some(fields) = session.graphic_effects.fields(id) else { continue };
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
    crate::sim_world::shared().graphic_effects.replace(Vec::new());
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
    sound.play_once([volume, pan, pitch])
}

impl Sound {
    fn play_once(&self, [volume, pan, pitch]: [f32; 3]) -> i32 {
        let Some(sample) = self.load_sample(load_sample) else { return 9 };
        let handle = managerobj::ee_sound_manager_play(sound_manager(), sample, volume, pan, pitch, false);
        if is_none32(i64::from(handle)) {
            managerobj::ee_sound_manager_unload(sound_manager(), sample);
            return 9;
        }
        managerobj::ee_sound_manager_register_one_shot(sound_manager(), sample, handle);
        0
    }
}

impl Sample for Sound {
    fn snapshot(&self) -> (EeDataSoundFields, u32) {
        self.record.snapshot()
    }
    fn load(&self) -> i32 {
        self.load_with(load_sample)
    }
    fn unload(&self) {
        self.unload_with(unload_sample)
    }
    fn one_shot(&self, params: [f32; 3]) {
        self.play_once(params);
    }
    fn play(&self, sample: u32, [volume, pan, pitch]: [f32; 3], looping: bool) {
        managerobj::ee_sound_manager_play(sound_manager(), sample, volume, pan, pitch, looping);
    }
    fn referenced(
        &self,
        sample: u32,
        [volume, pan, pitch]: [f32; 3],
        looping: bool,
    ) -> Option<(SoundInstanceHandle, Arc<dyn Voice>)> {
        let node = managerobj::ee_sound_manager_play_node(sound_manager(), sample, volume, pan, pitch, looping);
        let id = SoundInstanceHandle::from_raw(node)?;
        Some((id, Arc::new(Playing(id))))
    }
}

#[derive(Debug)]
struct Playing(SoundInstanceHandle);

impl Voice for Playing {
    fn retain(&self) -> Arc<dyn Voice> {
        ee_audio::sound::objects::ee_sound_node_reference(self.0.raw());
        Arc::new(Self(self.0))
    }
    fn instance(&self) -> u32 {
        managerobj::ee_sound_manager_node_instance_id(sound_manager(), self.0.raw())
    }
    fn sample(&self) -> u32 {
        managerobj::ee_sound_manager_node_sample_id(sound_manager(), self.0.raw())
    }
    fn looping(&self) -> bool {
        managerobj::ee_sound_manager_node_is_looping(sound_manager(), self.0.raw())
    }
    fn stop(&self, immediate: bool) {
        managerobj::ee_sound_manager_stop_node(sound_manager(), self.0.raw(), immediate);
    }
    fn parameters(&self, [volume, pan, pitch]: [f32; 3]) {
        managerobj::ee_sound_manager_node_set_parameters(sound_manager(), self.0.raw(), volume, pan, pitch);
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        ee_audio::sound::objects::ee_sound_node_dereference(self.0.raw());
    }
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
    replace_graphics(Some(file))
}

// Keep the registry that owns this table's model IDs through deferred loads.
fn read_graphics(file: P, collision: &CollisionStore) -> (i32, Option<GraphicTable>) {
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
            next.push(owner, |row| GraphicRelease(row, collision.shared()));
        },
    );
    (result, started.then_some(next))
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
            rows.push(is_effect.then(|| ee_sim::world::graphic_effects::EffectRow {
                fields,
                object: media_get(link.media as u64),
                linked: link.linked,
            }));
        },
    );
    crate::sim_world::shared().graphic_effects.replace(rows);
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

/// `EEMusicObject`.
pub const EE_MEDIA_KIND_MUSIC: usize = 2;

/// Ignore cleared or stale selections in the debug sound controls.
pub(crate) fn sound_set_volume(sound: usize, volume: f32) {
    if let Some(row) = sound_obj(sound) {
        row.record.set_volume(volume);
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

/// `((EESoundObject*)sound)->mSampleID`.
pub(crate) fn sound_sample_id(sound: usize) -> u32 {
    sound_obj(sound).map_or(0, |row| row.sample())
}

/// Identify legacy handles by their owners. Never dereference the kind word
/// of a stale media pointer. Player lists store complete effect handles,
/// so the final lookup can validate the handle against the effect table.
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
    if load {
        effect_load(handle, false);
    } else {
        effect_unload(handle);
    }
    0
}

/// Resolve and load a single row. Keep its owning table available for the
/// scenario's post-load kind check, since media loading may reenter play.
#[cfg(not(test))]
pub(crate) fn load_graphic_effect(
    index: u32,
) -> Option<(usize, std::sync::Arc<ee_sim::world::graphic_effects::GraphicEffects>)> {
    let session = crate::sim_world::shared();
    let table = &session.graphic_effects;
    let graphic = table.get(index);
    if graphic == 0 {
        return None;
    }
    table.load(&session.graphics, graphic, true, false);
    Some((graphic, std::sync::Arc::clone(table)))
}

/// Resolve every index after the previous load or release has completed.
pub(crate) fn effect_batch(indices: impl IntoIterator<Item = i64>, loading: bool) {
    let session = crate::sim_world::shared();
    for i in indices {
        let handle = session.graphic_effects.get(i as u32);
        if handle != 0 {
            session.graphic_effects.load(&session.graphics, handle, loading, false);
        }
    }
}

pub fn effect_load(effect: P, on_demand: bool) {
    let shared = crate::sim_world::shared();
    shared.graphic_effects.load(&shared.graphics, effect, true, on_demand);
}
pub fn effect_unload(effect: P) {
    let shared = crate::sim_world::shared();
    shared.graphic_effects.load(&shared.graphics, effect, false, false);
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
        let sounds = ee_sim::units::audio::Sounds::default();
        table.publish(&sounds);
        let pinned = sounds.record(key).unwrap();
        let playing = table.lookup(key).unwrap();
        let weak = Arc::downgrade(&playing);
        let other = Arc::downgrade(&table.rows[1]);
        playing.record.set_volume(0.75);
        assert_eq!(table.lookup(key).unwrap().fields().mVolume, 0.75);
        assert_eq!(table.rows[1].fields(), fields);
        drop(table);
        assert!(other.upgrade().is_none());
        assert_eq!(&*playing.filename, b"first.wav");
        assert!(playing.fields().mLooping);
        drop(playing);
        assert_eq!(pinned.snapshot().0.mVolume, 0.75);
        drop(pinned);
        assert!(weak.upgrade().is_none());
        assert!(sounds.record(key).is_none());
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
    fn absent_graphic_has_no_model_tags_or_parts() {
        let part = crate::sim_world::shared().graphics.part(0, 0, Tags::WeaponWithTurrets);
        assert!(part.model.is_none());
        assert_eq!(part.tag_count, None);
        assert!(part.points.is_empty());
        assert!(crate::sim_world::shared().graphics.turret(0, 0).is_none());
        assert_eq!(graphic_part_count(0, true), 0);
        assert_eq!(graphic_part_count(0, false), 0);
    }

    #[test]
    fn graphic_part_reads_one_animation_and_survives_teardown() {
        let mut row = graphic_new(Box::new(std::array::from_fn(|_| Box::<[u8]>::default())));
        let model = ModelHandle::new(2, std::num::NonZeroU32::MIN);
        row.record.mModel = Some(model);
        row.record.mModels[3] = Some(model);
        row.record.mSounds1[3] = 15;
        row.record.mSounds2[3] = 32;
        row.record.mTopPoint.z = 4.0;
        row.parts.turrets.push(EeTurretPart {
            mPosition: Default::default(),
            mTransformation: Default::default(),
            mModel: Some(model),
        });
        let missing = part_snapshot(&row, usize::MAX, Tags::Count);
        assert_eq!(missing.model, None);
        assert_eq!(missing.main, Some(model));
        assert_eq!(missing.sounds, [0, 0]);
        assert_eq!(missing.turrets, 1);
        assert!(missing.turret_models.is_empty());
        let part = part_snapshot(&row, 3, Tags::WeaponWithTurrets);
        drop(row);
        assert_eq!(part.model, Some(model));
        assert_eq!(part.sounds, [15, 32]);
        assert_eq!(part.top[2], 4.0);
        assert_eq!(part.turret_models, [Some(model)]);
        assert_eq!(part.tag_count, None);
        assert!(part.points.is_empty());
    }

    #[test]
    fn graphic_handles_expire_without_invalidating_an_in_flight_reader() {
        let mut table = GraphicTable::default();
        let registry = CollisionStore::new();
        let release = |row| GraphicRelease(row, registry.shared());
        let make = || graphic_new(Box::new(std::array::from_fn(|_| Box::<[u8]>::default())));
        let mut skipped = make();
        skipped.record.fields.mMediaIndex = 0;
        table.push(skipped, release);
        assert_eq!(table.row_count(), 1);
        assert!(table.indices().is_empty());
        assert!(table.lookup(0).is_none());
        let mut owner = make();
        owner.record.fields.mMediaIndex = 7;
        table.push(owner, release);
        let handle = *table.indices().keys().next().unwrap();
        for _ in 0..32 {
            table.push(make(), release);
        }
        let library = ee_sim::geom::graphic_store::GraphicLibrary::new();
        drop(library.replace(table, |_| {}));
        let reader = library.lookup(handle).unwrap();
        let weak = Arc::downgrade(&reader);
        assert_eq!(std::ptr::from_ref(&reader.storage.lock().unwrap().record).expose_provenance(), handle);
        assert_eq!(reader.storage.lock().unwrap().record.fields.mMediaIndex, 7);
        assert_eq!(reader.storage.lock().unwrap().record.file_name_hash, ee_render::gfx::rfil::text32(Some(b"")));
        edit_graphic(&reader, |_, parts| {
            parts.wheels.push(EeUnitsWheel { model: None, radius: 4.0, angle: 1.0 });
        });
        reader.usage.set_count(2);
        edit_graphic(&reader, |_, parts| {
            for i in 0..128 {
                parts.orbitals.push(EeOrbital { mModel: None, mSpeed: i as f32, mAngle: 0.0 });
            }
        });
        assert_eq!(library.components(handle as u64).wheels[0].radius, 4.0);
        assert_eq!(library.components(handle as u64).orbitals[127].speed, 127.0);
        drop(library.replace(GraphicTable::default(), |_| {}));
        assert!(library.lookup(handle).is_none());
        assert!(library.components(handle as u64).orbitals.is_empty());
        assert_eq!(reader.storage.lock().unwrap().parts.wheels[0].radius, 4.0);
        assert_eq!(reader.load_media(false), 0);
        assert_eq!(reader.usage.count(), 1);
        assert_eq!(reader.load_media(true), 0);
        assert_eq!(reader.usage.count(), 2);
        drop(reader);
        assert!(weak.upgrade().is_none());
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
