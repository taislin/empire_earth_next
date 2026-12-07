//! The ambient sounds' host (game core lane, round 11, lane B; was EEAmbientSoundManager.cpp's `EEAmbientHost`,
//! `Load`, `EEAmbientSound::Init` and the world analyzer's `CountUnit`, `CountTree` and `AddTree`): ee_game app
//! ambient_ffi.rs's callback answered in Rust, the sound records read from their file and the rendered units
//! counted, each C++ call or member a one-statement case of EEGameLog.cpp's `EECore11OpB` ([`super::EeGameCpp`]'s
//! `Ea` ops). The context is the manager; a sound is its slot in the manager's vector.
//!
//! The ambient sounds run on the UI thread (EERenderObject::FillRenderLists counts the units it draws): the tour
//! exercises them, no EE-SIM gate does.
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_sim::units::player_lists::{player_op, ListOp, EE_UNITS_LISTS_TOWNS};
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;

use crate::app::ambient::{
    self, AmbientHost, EeAppAmbientCounts, EeAppAmbientFields, EeAppAmbientRecord, EeAppAmbientSoundFields,
};

use ee_audio::sound::managerobj::{
    ee_sound_manager_node_set_parameters, ee_sound_manager_play, ee_sound_manager_play_node, ee_sound_manager_stop_node,
};
use ee_audio::sound::objects::ee_sound_node_dereference;
use ee_base::fs::CppFile;
use ee_base::random::EeURandom;

use super::{h, ptr, O, P};

/// An ambient sound (was the C++ class `EEAmbientSound`, ee/EEAmbientSound.h; game core round 25): its record, the
/// sound object and its playing instance. A dropped sound unloads its sound object's media (the C++ destructor).
#[repr(C)]
#[allow(non_snake_case)]
struct SoundM {
    fields: EeAppAmbientSoundFields,
    mSound: P,
    mInstance: usize,
}

impl SoundM {
    /// `EEAmbientSound()`: silent, no sound object, full probability, normal pitch.
    fn new() -> SoundM {
        SoundM { fields: EeAppAmbientSoundFields::default(), mSound: 0, mInstance: 0 }
    }
}

impl Drop for SoundM {
    fn drop(&mut self) {
        if self.mSound != 0 {
            // SAFETY: the sound's live sound object
            unsafe { crate::preload_media::ee_preload_sound_unload_media(self.mSound as *mut c_void) };
        }
    }
}

/// The manager's `mSounds` (was a `std::vector<EEAmbientSound>`): a Rust vector's parts (its pointer, length and
/// capacity; all 0 when it has none: the manager's constructor zeroes them).
fn take_sounds(m: P) -> Vec<SoundM> {
    // SAFETY: the live manager's parts, as store_sounds left them
    let w = unsafe { &mut (*(m as *mut AmbientHead)).mSounds };
    let v = if w[0] == 0 { Vec::new() } else { unsafe { Vec::from_raw_parts(w[0] as *mut SoundM, w[1], w[2]) } };
    *w = [0; 3];
    v
}

fn store_sounds(m: P, v: Vec<SoundM>) {
    let mut v = std::mem::ManuallyDrop::new(v);
    let parts = if v.capacity() == 0 { [0; 3] } else { [v.as_mut_ptr() as P, v.len(), v.capacity()] };
    // SAFETY: the live manager's parts
    unsafe { (*(m as *mut AmbientHead)).mSounds = parts };
}

/// The sounds' first and their count.
fn sounds(m: P) -> (P, u32) {
    // SAFETY: the live manager's parts
    let v = unsafe { (*(m as *const AmbientHead)).mSounds };
    (v[0], v[1] as u32)
}

/// `ClearSounds()` (the manager's destructor): every sound dropped, the vector freed.
pub fn ee_gamecpp_ambient_clear(manager: *mut c_void) {
    drop(take_sounds(manager as P));
}

/// `&m->mSounds[i]`.
fn sound_at(m: P, i: u32) -> P {
    sounds(m).0 + i as usize * std::mem::size_of::<SoundM>()
}

fn snd<'a>(s: P) -> &'a mut SoundM {
    // SAFETY: a live sound of the manager, used before the next call that could move the vector
    unsafe { &mut *(s as *mut SoundM) }
}

fn sound_manager() -> usize {
    super::globals::get!(gSoundManager) as usize
}

/// A sound object's `GetSampleID()` (`mSampleID` at the world layout's offset).
fn sample_id(object: P) -> u32 {
    // SAFETY: a live sound object's member
    crate::preload_media::sound_sample_id(object)
}

/// The world's terrain mesh's value `what`.
fn mesh_get(what: ee_render::ge::tmobj::EeGeTmVal) -> u32 {
    // SAFETY: the world's live mesh
    unsafe { ee_render::ge::tmobj::ee_ge_tm_get(super::rast::world_mesh(), what) }
}

fn mesh_get_f(what: ee_render::ge::tmobj::EeGeTmVal) -> f32 {
    // SAFETY: as mesh_get
    unsafe { ee_render::ge::tmobj::ee_ge_tm_get_f(super::rast::world_mesh(), what) }
}

// ee/EEUnitClassIDs.h, ee/EEUnitGoal.h, ee/EETechTreeTechID.h, ee/EEResourceType.h
const CATEGORY_LAND_CITIZEN: u32 = 6;
const TYPE_FARM: u32 = 0x2a;
const TYPE_RES_GOAT: u32 = 0x146;
const TYPE_RES_EAGLE: u32 = 0x147;
const FAMILY_BOMBER: u32 = 0x14;
const GOAL_ATTACK_UNIT: i64 = 2;
const EPOCH_STONE: i32 = 1;
const EPOCH_INDUSTRIAL: i32 = 8;
const EPOCH_ATOMIC_WW1: i32 = 9;
const RESOURCE_WOOD: i32 = 3;

/// `EEAmbientSoundRecord`'s size and its fields' offsets (ee/EEAmbientSound.h: 152 bytes on every target).
const RECORD_SIZE: usize = 152;
const RECORD_INDEX: usize = 0x68;

fn i32_at(r: &[u8; RECORD_SIZE], at: usize) -> i32 {
    i32::from_le_bytes([r[at], r[at + 1], r[at + 2], r[at + 3]])
}

fn f32_at(r: &[u8; RECORD_SIZE], at: usize) -> f32 {
    f32::from_bits(i32_at(r, at) as u32)
}

/// The fields `Init` copies from a database record: the sound, the volumes, the fades, the probability, the
/// interval.
pub fn record_of(r: &[u8; RECORD_SIZE]) -> EeAppAmbientRecord {
    EeAppAmbientRecord {
        sound_id: i32_at(r, 0x6c),
        maximum_volume: f32_at(r, 0x70),
        start_volume: f32_at(r, 0x74),
        fade_up: f32_at(r, 0x78),
        fade_down: f32_at(r, 0x7c),
        probability: f32_at(r, 0x80),
        interval_seconds: i32_at(r, 0x90),
    }
}

/// Direct Rust [`AmbientHost`] implementation for `EEAmbientSoundManager`.
struct AmbientIoHost(P);

impl AmbientHost for AmbientIoHost {
    fn sounds(&mut self) -> usize {
        sounds(self.0).1 as usize
    }
    fn sound(&mut self, slot: usize) -> *mut EeAppAmbientSoundFields {
        sound_at(self.0, slot as u32) as *mut EeAppAmbientSoundFields
    }
    fn random(&mut self) -> f32 {
        // SAFETY: the manager's generator
        unsafe { ee_base::random::ee_urandom_generate(random(self.0)) }
    }
    fn play(&mut self, slot: usize, volume: f32, pan: f32, pitch: f32) {
        let s = sound_at(self.0, slot as u32);
        ee_sound_manager_play(sound_manager(), sample_id(snd(s).mSound), volume, pan, pitch, false);
    }
    fn has_instance(&mut self, slot: usize) -> bool {
        snd(sound_at(self.0, slot as u32)).mInstance != 0
    }
    fn start(&mut self, slot: usize, volume: f32, pan: f32, pitch: f32, looping: bool) {
        let s = sound_at(self.0, slot as u32);
        let id = sample_id(snd(s).mSound);
        snd(s).mInstance = ee_sound_manager_play_node(sound_manager(), id, volume, pan, pitch, looping);
    }
    fn set_parameters(&mut self, slot: usize, volume: f32, pan: f32, pitch: f32) {
        let s = sound_at(self.0, slot as u32);
        ee_sound_manager_node_set_parameters(sound_manager(), snd(s).mInstance, volume, pan, pitch);
    }
    fn stop_instance(&mut self, slot: usize) {
        let s = sound_at(self.0, slot as u32);
        ee_sound_manager_stop_node(sound_manager(), snd(s).mInstance, true);
        if snd(s).mInstance != 0 {
            ee_sound_node_dereference(snd(s).mInstance);
        }
        snd(s).mInstance = 0;
    }
    fn load_sound(&mut self, slot: usize) -> (bool, Option<bool>) {
        let s = sound_at(self.0, slot as u32);
        let mut loaded = snd(s).mSound != 0;
        let mut looping = None;
        if !loaded {
            let index = snd(s).fields.mSoundIndex as u32;
            snd(s).mSound = crate::preload_media::sound_get(index);
            if snd(s).mSound != 0 {
                loaded = true;
                unsafe { crate::preload_media::ee_preload_sound_load_media(snd(s).mSound as *mut c_void) };
                looping = Some(unsafe { (*crate::preload_media::sound_fields(snd(s).mSound)).mLooping });
            }
        }
        (loaded, looping)
    }
    fn unload_sound(&mut self, slot: usize) {
        let s = sound_at(self.0, slot as u32);
        if snd(s).mSound != 0 {
            unsafe { crate::preload_media::ee_preload_sound_unload_media(snd(s).mSound as *mut c_void) };
        }
        snd(s).mSound = 0;
    }
    fn time_of_day(&mut self) -> f32 {
        super::records::g_fields().mTimeOfDay
    }
    fn time(&mut self) -> u32 {
        ee_base::time::ee_time_get()
    }
    fn visible_tiles(&mut self) -> u32 {
        mesh_get(ee_render::ge::tmobj::EeGeTmVal::NumVisibleTiles) as u32
    }
    fn visible_water(&mut self) -> f32 {
        mesh_get_f(ee_render::ge::tmobj::EeGeTmVal::VisibleWaterPercentage)
    }
    fn visible_space(&mut self) -> f32 {
        mesh_get_f(ee_render::ge::tmobj::EeGeTmVal::VisibleSpacePercentage)
    }
}

fn with_game<R>(body: impl FnOnce(&mut EeAppAmbientFields, &mut EeAppAmbientCounts, &mut AmbientIoHost) -> R) -> R {
    let (m, c, x) = game();
    // SAFETY: live manager and counts records; host does not alias either
    let (mut mm, mut cc) = unsafe { (*m, *c) };
    let r = body(&mut mm, &mut cc, &mut AmbientIoHost(x as P));
    // SAFETY: as above
    unsafe {
        *m = mm;
        *c = cc;
    }
    r
}

/// `Load`: the sound records from the file into their slots (a negative slot is unused) and the random generator
/// seeded with the time -> the last read's status.
pub fn ee_gamecpp_ambient_load(manager: *mut c_void, file: *mut c_void) -> i32 {
    let (m, f) = (manager as P, file as P);
    let mut count: u32 = 0;
    let mut record = [0u8; RECORD_SIZE];
    let mut cf = CppFile(file);
    cf.open(1);
    // mRandom.SetSeed(TMGetTime())
    // SAFETY: the manager's generator
    unsafe { (*random(m)).seed = ee_base::time::ee_time_get() };
    let mut result = h(O::MpFileReadUlong, f, &[ptr(&mut count)]);
    if result == 0 {
        let mut v = take_sounds(m);
        v.resize_with(count as usize, SoundM::new);
        store_sounds(m, v);
        for _ in 0..count {
            result = cf.as_file_mut().read_bytes(&mut record).0 as i64;
            let slot = i32_at(&record, RECORD_INDEX);
            if slot >= 0 {
                let s = sound_at(m, slot as u32);
                snd(s).mSound = 0;
                let r = record_of(&record);
                ambient::init(&mut snd(s).fields, &r);
            }
        }
    }
    cf.close();
    result as i32
}

/// What the analyzer counts of a visible unit's class: citizens, farms, goats, eagles.
pub fn count_class(c: &mut EeAppAmbientCounts, k: &EeUnitsUnitClassFields) {
    if k.mCategory == CATEGORY_LAND_CITIZEN {
        c.mNumCitizens += 1;
    }
    match k.mUnitType {
        TYPE_FARM => c.mNumFarms += 1,
        TYPE_RES_GOAT => c.mNumGoats += 1,
        TYPE_RES_EAGLE => c.mNumEagles += 1,
        _ => {}
    }
}

/// An attacker the ambient sounds hear: a man or horse of the stone to the industrial epoch attacking a unit.
pub fn is_attacker(goal_kind: Option<i64>, k: &EeUnitsUnitClassFields) -> bool {
    goal_kind == Some(GOAL_ATTACK_UNIT)
        && (k.mIsHuman || k.mIsHorse)
        && k.mEpoch >= EPOCH_STONE
        && k.mEpoch <= EPOCH_INDUSTRIAL
}

/// `EEAmbientWorldAnalyzer::CountUnit`: a visible unit counted (citizens, farms, goats, eagles, attackers), and an
/// enemy bomber over one of the local player's towns (from the atomic epochs on) as an air raider.
fn ee_gamecpp_ambient_count_unit(counts: *mut EeAppAmbientCounts, unit: *mut c_void) {
    let u = unit as P;
    // SAFETY: the unit's class record, copied
    let k = unsafe { *crate::gamecpp::records::uc_fields(crate::gamecpp::records::unit_class(u)) };
    // SAFETY: the analyzer's counts, the caller's
    let c = unsafe { &mut *counts };
    count_class(c, &k);
    let goal = crate::gamecpp::records::cx(u).mGoalState.map_or(0, ee_sim::ids::GoalId::to_raw) as usize;
    let goal_kind = (goal != 0).then(|| ee_sim::units::goal_obj::goal_kind_at(goal) as i64);
    if is_attacker(goal_kind, &k) {
        c.mNumAttackers += 1;
    }
    if k.mFamily != FAMILY_BOMBER || k.mIsParatrooperBomber {
        return;
    }
    let local = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
    let owner = crate::gamecpp::gameops_direct::un_player(u, &[], &[]) as usize;
    // SAFETY: the players' records, copied
    let id = unsafe { (*crate::gamecpp::records::pl_rts(owner)).mPlayerID } as usize;
    // SAFETY: as above
    let enemies = unsafe { (*crate::gamecpp::records::pl_saved(local)).mEnemies };
    if owner == local || enemies[id] == 0 {
        return;
    }
    // SAFETY: the unit's record, copied
    let r = unsafe { *crate::gamecpp::records::un_rts(u) };
    if crate::tech_tree::objects::current_epoch(crate::tech_tree::objects::player_tree(local)) < EPOCH_ATOMIC_WW1 as i64
    {
        return;
    }
    let towns = player_op(local as u64, EE_UNITS_LISTS_TOWNS, ListOp::Len) as i64;
    for i in (0..towns).rev() {
        // the town's area (an EEAIArea is its record)'s HullContains
        let town = player_op(local as u64, EE_UNITS_LISTS_TOWNS, ListOp::At(i as usize)) as usize;
        let area = (town) as *const ee_sim::astar::area::EeAStarAreaRecord;
        let point = ee_sim::astar::hull::EeHullPoint::new(r.mTileX as _, r.mTileY as _);
        // SAFETY: a live town of the player
        if ee_sim::astar::area_ops::ee_astar_area_hull_contains(unsafe { &*area }, point) {
            c.mNumAirRaiders += 1;
            break;
        }
    }
}

/// `CountTree`: a visible wood resource counted as a tree.
fn ee_gamecpp_ambient_count_tree(counts: *mut EeAppAmbientCounts, unit: *mut c_void) {
    let u = unit as P;
    // SAFETY: the unit's class record, read at once
    let resource =
        unsafe { (*crate::gamecpp::records::uc_fields(crate::gamecpp::records::unit_class(u))).mResourceType };
    if resource == RESOURCE_WOOD {
        ee_gamecpp_ambient_add_tree(counts, unit);
    }
}

/// `AddTree`: a visible tree counted and, while no forest type is known, the AI forest's at the unit.
pub fn ee_gamecpp_ambient_add_tree(counts: *mut EeAppAmbientCounts, unit: *mut c_void) {
    // SAFETY: the analyzer's counts, the caller's (no C++ call writes them)
    let c = unsafe { &mut *counts };
    c.mNumTrees += 1;
    if c.mForestType != 0 {
        return;
    }
    // gContinentManager.GetForestAt(unit)
    let forest =
        ee_sim::astar::world_view::registered().unit_area_at(ee_sim::astar::cm_queries::CmArea::Forest, unit as u64);
    if forest != 0 {
        c.mForestType = ee_sim::astar::cm_io::forest_resource_kind(forest) as i32;
    }
}

// ---- the game's manager (gAmbientSoundManager) by its record (were the hosts' Ambient* cases)

/// `EEAmbientSoundManager`'s head (ee/EEAmbientSoundManager.h, no vtables): its record, then the world analyzer's
/// counts (the C++ asserts the analyzer's offset in Empire Earth.cpp).
#[repr(C)]
#[allow(non_snake_case)]
struct AmbientHead {
    fields: EeAppAmbientFields,
    mAnalyzer: EeAppAmbientCounts,
    mRandom: EeURandom,
    mSounds: [P; 3],
}

/// The manager's `mRandom`.
fn random(m: P) -> *mut EeURandom {
    // SAFETY: a live manager's member (an address)
    unsafe { std::ptr::addr_of_mut!((*(m as *mut AmbientHead)).mRandom) }
}

/// The game's manager: its record, the analyzer's counts and the host's context (the manager).
fn game() -> (*mut EeAppAmbientFields, *mut EeAppAmbientCounts, *mut c_void) {
    // SAFETY: the manager's storage (constructed at start-up); only its address is taken
    let m = super::global_objects::gAmbientSoundManager.as_mut_ptr().cast::<AmbientHead>();
    // SAFETY: in the storage
    (m.cast(), unsafe { std::ptr::addr_of_mut!((*m).mAnalyzer) }, m.cast())
}

/// Initializes `gAmbientSoundManager` in place (was `EEAmbientSoundManager::EEAmbientSoundManager`).
#[cfg(not(test))]
pub(crate) unsafe fn init_game() {
    let m = super::global_objects::gAmbientSoundManager.as_mut_ptr().cast::<AmbientHead>();
    unsafe {
        ambient::clear(&mut (*m).mAnalyzer);
        (*m).mAnalyzer.mForestType = 0;
        (*m).mRandom = EeURandom { seed: 1, multiplier: 0x343fd, modulus: 0x8000_0000, increment: 0x269ec3 };
        (*m).mSounds = [0; 3];
        (*m).fields = EeAppAmbientFields::default();
    }
}

/// The game's analyzer's count of a complex unit (its class's kind) and of a tree (FillRenderLists' ambient frame).
pub fn game_count_unit(unit: P) {
    ee_gamecpp_ambient_count_unit(game().1, unit as *mut c_void);
}

pub fn game_count_tree(unit: P) {
    ee_gamecpp_ambient_count_tree(game().1, unit as *mut c_void);
}

/// `gAmbientSoundManager.ClearSounds()`.
pub fn game_clear_sounds() {
    ee_gamecpp_ambient_clear(game().2);
}

/// `gAmbientSoundManager.SetEnabled(enabled)`.
pub fn game_set_enabled(enabled: bool) {
    with_game(|m, _c, h| ambient::set_enabled(m, h, enabled));
}

/// `gAmbientSoundManager.SetEnabled(gAmbientSoundEnabled)` (the preferences' check box).
pub fn game_set_enabled_by_preference() {
    // SAFETY: the preference's place in gGamePreferences (a bool)
    game_set_enabled(unsafe { *(super::global_objects::gAmbientSoundEnabled.0 as *const bool) });
}

/// `gAmbientSoundManager.StopSounds()`.
pub fn game_stop_sounds() {
    with_game(|_m, _c, h| ambient::stop_sounds(h));
}

/// `gAmbientSoundManager.Pause()`: every sound stopped, the manager paused.
pub fn game_pause() {
    with_game(|m, _c, h| ambient::pause(m, h));
}

/// The render objects' frame (`++mFrameCount`), then whether an update is due (`IsUpdateDue`: the frame reached,
/// enabled, not paused).
pub fn game_count_frame() -> bool {
    // SAFETY: the game's manager's record
    let f = unsafe { &mut *game().0 };
    f.mFrameCount = f.mFrameCount.wrapping_add(1);
    f.mFrameCount >= f.mNextUpdateFrame && f.mIsEnabled && !f.mIsPaused
}

/// `gAmbientSoundManager.Update()`: one ambient update (the render objects' frame, when one is due).
pub fn game_update() {
    with_game(ambient::update);
}

/// `gAmbientSoundManager.Restart()`: unpaused, the next update straight away.
pub fn game_restart() {
    // SAFETY: the game's manager's record
    let f = unsafe { &mut *game().0 };
    f.mIsPaused = false;
    f.mFrameCount = f.mNextUpdateFrame;
}

/// `gAmbientSoundManager.Load(file)`.
pub fn game_load(file: P) -> i32 {
    ee_gamecpp_ambient_load(game().2, file as *mut c_void)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_s_fields_at_their_offsets() {
        let mut r = [0u8; RECORD_SIZE];
        r[RECORD_INDEX..RECORD_INDEX + 4].copy_from_slice(&7i32.to_le_bytes());
        r[0x6c..0x70].copy_from_slice(&42i32.to_le_bytes());
        r[0x70..0x74].copy_from_slice(&0.5f32.to_le_bytes());
        r[0x80..0x84].copy_from_slice(&0.25f32.to_le_bytes());
        r[0x90..0x94].copy_from_slice(&30i32.to_le_bytes());
        assert_eq!(i32_at(&r, RECORD_INDEX), 7);
        let a = record_of(&r);
        assert_eq!((a.sound_id, a.maximum_volume, a.probability, a.interval_seconds), (42, 0.5, 0.25, 30));
        assert_eq!((a.start_volume, a.fade_up, a.fade_down), (0.0, 0.0, 0.0));
    }

    #[test]
    fn the_counted_classes_and_attackers() {
        let mut c = EeAppAmbientCounts::default();
        let mut k =
            EeUnitsUnitClassFields { mCategory: CATEGORY_LAND_CITIZEN, mUnitType: TYPE_FARM, ..Default::default() };
        count_class(&mut c, &k);
        assert_eq!((c.mNumCitizens, c.mNumFarms, c.mNumGoats), (1, 1, 0));
        k.mUnitType = TYPE_RES_EAGLE;
        count_class(&mut c, &k);
        assert_eq!((c.mNumCitizens, c.mNumEagles), (2, 1));
        k.mIsHuman = true;
        k.mEpoch = EPOCH_INDUSTRIAL;
        assert!(is_attacker(Some(GOAL_ATTACK_UNIT), &k));
        assert!(!is_attacker(None, &k));
        k.mEpoch = EPOCH_ATOMIC_WW1;
        assert!(!is_attacker(Some(GOAL_ATTACK_UNIT), &k));
    }
}
