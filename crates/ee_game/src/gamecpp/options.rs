//! The game options' bodies (game core lane, round 11, lane B; were EEGameOptions.cpp's constructors,
//! `operator=`, `SetDefaults`, `Load`, `Save` and their host, `GetMapDimensions`, `GetCampaignMapName`,
//! `CanBuyCivilization` and the limits' reads): ee_game app game_options.rs's decisions over the C++ strings and
//! slots, each a one-statement case of EEGameLog.cpp's `EECore11OpB` ([`super::EeGameCpp`]'s `Eo` ops).
//!
//! `EEGameOptions` keeps its members in place (the UI, the lobby, the network messages and the saves read them):
//! the plain ones are `EeAppOptionsFields`, its base, each slot's `EeAppOptionsPlayerFields`; the strings and the
//! slots' names are `UWideString`s reached by address. The saves' gate (saveload) reads `Load` and `Save`.
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_sim::units::player_save::{
    EeUnitsPlayerSaveIo, EE_UNITS_PLAYER_SAVE_READ_BOOL, EE_UNITS_PLAYER_SAVE_READ_FLOAT,
    EE_UNITS_PLAYER_SAVE_READ_LONG, EE_UNITS_PLAYER_SAVE_READ_ULONG, EE_UNITS_PLAYER_SAVE_WRITE_BOOL,
    EE_UNITS_PLAYER_SAVE_WRITE_FLOAT, EE_UNITS_PLAYER_SAVE_WRITE_LONG, EE_UNITS_PLAYER_SAVE_WRITE_ULONG,
};

use crate::app::game_options::{
    self, EeAppOptionsFields, EeAppOptionsLimits, EeAppOptionsPlayerFields, EE_APP_OPTIONS_NAME_LOAD,
    EE_APP_OPTIONS_NAME_SAVE, EE_APP_OPTIONS_SLOTS, EE_APP_OPTIONS_STRING_LOAD, EE_APP_OPTIONS_STRING_SAVE,
    EE_APP_OPTIONS_VARIANT_KNOWN,
};
use crate::app::save_io::{
    EeAppSaveIo, SaveHost, EE_APP_SAVE_READ_BOOL, EE_APP_SAVE_READ_FLOAT, EE_APP_SAVE_READ_LONG,
    EE_APP_SAVE_READ_ULONG, EE_APP_SAVE_WRITE_BOOL, EE_APP_SAVE_WRITE_FLOAT, EE_APP_SAVE_WRITE_LONG,
    EE_APP_SAVE_WRITE_ULONG,
};

use super::global_objects as gobj;
use super::preferences::set_text;
use super::wstr::{self, WStr};
use super::P;

// ee_app save_io.rs mirrors EESavePrimitive's operations and record (ee_sim units player_save.rs)
const _: () = assert!(
    EE_APP_SAVE_READ_ULONG == EE_UNITS_PLAYER_SAVE_READ_ULONG
        && EE_APP_SAVE_READ_LONG == EE_UNITS_PLAYER_SAVE_READ_LONG
        && EE_APP_SAVE_READ_FLOAT == EE_UNITS_PLAYER_SAVE_READ_FLOAT
        && EE_APP_SAVE_READ_BOOL == EE_UNITS_PLAYER_SAVE_READ_BOOL
        && EE_APP_SAVE_WRITE_ULONG == EE_UNITS_PLAYER_SAVE_WRITE_ULONG
        && EE_APP_SAVE_WRITE_LONG == EE_UNITS_PLAYER_SAVE_WRITE_LONG
        && EE_APP_SAVE_WRITE_FLOAT == EE_UNITS_PLAYER_SAVE_WRITE_FLOAT
        && EE_APP_SAVE_WRITE_BOOL == EE_UNITS_PLAYER_SAVE_WRITE_BOOL
        && std::mem::size_of::<EeAppSaveIo>() == std::mem::size_of::<EeUnitsPlayerSaveIo>()
        && std::mem::offset_of!(EeAppSaveIo, f) == std::mem::offset_of!(EeUnitsPlayerSaveIo, f)
        && std::mem::offset_of!(EeAppSaveIo, b) == std::mem::offset_of!(EeUnitsPlayerSaveIo, b)
);

/// `kLoadTypeCount` (ee/EEGameOptions.h).
const LOAD_TYPES: u32 = 6;
/// The constructors' assertion: the file and the expression (ESVERIFY_AT's).
const OPTIONS_CPP: &std::ffi::CStr = c"C:\\EEX\\Empire Earth\\Empire Earth\\EEGameOptions.cpp";
const LOCK_EXPRESSION: &std::ffi::CStr = c"TSScheduler::CreateReadWriteLock(this->mLock) == keseOK";

/// The option strings by index (`EE_APP_OPTIONS_CAMPAIGN`, `_SCENARIO`, `_MAP_NAME`).
const STRINGS: [usize; 3] = [gobj::OPT_CAMPAIGN_NAME, gobj::OPT_SCENARIO_NAME, gobj::OPT_MAP_NAME];

fn fields<'a>(o: P) -> &'a mut EeAppOptionsFields {
    // SAFETY: the options' plain members (the base), used before the next C++ call that writes them
    super::records::at_head_mut(o, 0)
}

pub(crate) struct OptionRulesGuard(std::sync::RwLockReadGuard<'static, ee_data::rules::Rules>);

impl std::ops::Deref for OptionRulesGuard {
    type Target = ee_data::generated::rules_gen::GameOptionRules;
    fn deref(&self) -> &Self::Target {
        &self.0.game_options
    }
}

/// `EEGetRules().mGameOptions`: gameoptions.yaml's rules.
pub(crate) fn option_rules() -> OptionRulesGuard {
    OptionRulesGuard(ee_data::ffi::game_rules())
}

/// `EERuleLong` (ee/EERulesWorld.h): a rule number as an unsigned integer, a constant or a dbworld value.
pub(crate) fn rule_long(n: &ee_data::rules::RuleNumber) -> u32 {
    if n.world_row < 0 {
        return n.long as i32 as u32;
    }
    let e = ee_data::tables::ee_data_world_entry(n.world_row as u32);
    match n.world_value {
        0 => e.mFloatValue as i32 as u32,
        1 => e.mFloatValue2 as i32 as u32,
        2 => e.mLongValue as i32 as u32,
        _ => e.mLongValue2 as u32,
    }
}

/// `EEGameOptionsDefaults`: what the constructors read (the rules and the epoch count only: the global options are
/// made before the tables, the variants and the AI manifest exist).
fn defaults() -> EeAppOptionsLimits {
    let r = option_rules();
    EeAppOptionsLimits {
        epochs: ee_sim::tech::tech_ids::ee_tech_epoch_count() as i32,
        map_size_default: r.map_size_default as u32,
        speed_default: r.speed_default as u32,
        wonders_default: r.wonders_default as u32,
        ..Default::default()
    }
}

/// `EEGameOptions()`'s plain members (the constructors' defaults).
pub(crate) fn constructed_fields() -> EeAppOptionsFields {
    game_options::options_default(&defaults())
}

/// `EEGameOptionsLimits`: gameoptions.yaml's lists and numbers, the tables' sizes (the engine choices only for a
/// load).
fn limits(load: bool) -> EeAppOptionsLimits {
    use ee_data::tables::{ee_data_list_count, EeDataList};
    let r = option_rules();
    EeAppOptionsLimits {
        load_types: LOAD_TYPES,
        resource_levels: ee_data_list_count(EeDataList::StartingResources) as u32,
        variants: ee_data_list_count(EeDataList::GameVariants) as u32,
        epochs: ee_sim::tech::tech_ids::ee_tech_epoch_count() as i32,
        map_sizes: r.map_sizes.len() as u32,
        map_size_default: r.map_size_default as u32,
        difficulties: r.difficulties.len() as u32,
        speeds: r.speeds.len() as u32,
        speed_default: r.speed_default as u32,
        wonders_default: r.wonders_default as u32,
        wonders_maximum: rule_long(&r.wonders_maximum),
        unit_limit_minimum: rule_long(&r.unit_limit_minimum),
        unit_limit_maximum: rule_long(&r.unit_limit_maximum),
        unit_limit_default: rule_long(&r.unit_limit_default),
        engine_choices: if load { crate::cp_engine::ee_cp_engine_choice_count() as u32 } else { 0 },
    }
}

/// `o->mPlayers[i] = EEGameOptionsPlayer()`: an empty, closed slot with no name.
fn slot_empty(o: P, i: u32) {
    *super::records::opt_player_mut(gobj::opt_slot(o, i)) = crate::app::game_options::player_default();
    wstr::assign(gobj::opt_slot_name(o, i), b"");
}

/// `o->mPlayers[i] = src->mPlayers[i]` (every member).
fn slot_copy(o: P, src: P, i: u32) {
    *super::records::opt_player_mut(gobj::opt_slot(o, i)) = *super::records::opt_player_mut(gobj::opt_slot(src, i));
    wstr::assign_from(gobj::opt_slot_name(o, i), gobj::opt_slot_name(src, i));
}

/// The lock (`TSScheduler::CreateReadWriteLock`: ee_base's Thread System, asserted at the constructor's line) and
/// the defaults' plain members.
fn construct(o: P, line: u32) {
    match ee_base::ts::EeTsLock::create(&ee_base::ts::PlatHost) {
        Ok(lock) => {
            *super::records::at_head_mut::<*mut ee_base::ts::EeTsLock>(o, gobj::OPT_LOCK) = Box::into_raw(lock);
        }
        Err(_) => {
            ee_base::error::verify_bytes(OPTIONS_CPP.to_bytes(), line, LOCK_EXPRESSION.to_bytes());
        }
    }
    let l = defaults();
    *fields(o) = game_options::options_default(&l);
}

/// The four strings "" and the sixteen slots empty (`EEGameOptionsPlayer()`).
fn clear_strings_and_slots(o: P) {
    for off in [gobj::OPT_MAP_TYPE, gobj::OPT_CAMPAIGN_NAME, gobj::OPT_SCENARIO_NAME, gobj::OPT_MAP_NAME] {
        set_text(o + off, true, b"");
    }
    for i in 0..EE_APP_OPTIONS_SLOTS {
        slot_empty(o, i);
    }
}

/// `EEGameOptions()`: default options (random epochs, normal speed and map size, unit limit 50, three wonders to
/// win) with sixteen empty slots.
pub fn ee_gamecpp_options_init(options: *mut c_void) {
    let o = options as P;
    construct(o, 304);
    clear_strings_and_slots(o);
}

/// The options' twenty strings (the sixteen slots' names, then the four names), in member order.
fn strings_of(o: P) -> impl DoubleEndedIterator<Item = *mut ee_base::ustring::EeUWideStringObj> {
    (0..EE_APP_OPTIONS_SLOTS)
        .map(move |i| gobj::opt_slot_name(o, i))
        .chain(
            [gobj::OPT_CAMPAIGN_NAME, gobj::OPT_SCENARIO_NAME, gobj::OPT_MAP_TYPE, gobj::OPT_MAP_NAME]
                .map(|off| o + off),
        )
        .map(|a| a as *mut ee_base::ustring::EeUWideStringObj)
}

/// `EEGameOptions()` over zeroed memory Rust allocated (player/tech round 13: the save header's options): the
/// members' strings made, then the constructor.
#[cfg(not(test))]
pub(crate) fn construct_in_place(o: P) {
    for s in strings_of(o) {
        // SAFETY: the zeroed member of the caller's options
        *super::records::at_head_mut(s as usize, 0) = ee_base::ustring::EeUWideStringObj::new();
    }
    ee_gamecpp_options_init(o as *mut c_void);
}

/// `~EEGameOptions()` of options [`construct_in_place`] made: the lock freed, then the strings in reverse order.
pub(crate) fn destruct_in_place(o: P) {
    let lock = *super::records::at_head_mut::<*mut ee_base::ts::EeTsLock>(o, gobj::OPT_LOCK);
    if !lock.is_null() {
        super::take_boxed::<ee_base::ts::EeTsLock>(lock as P).destroy(&ee_base::ts::PlatHost);
    }
    for s in strings_of(o).rev() {
        super::wstr::free_wide(super::records::ref_mut(s));
    }
}

/// `EEGameOptions(const EEGameOptions&)`: its own lock, the defaults, then the assignment (the copy keeps the
/// defaults' mB407: the assignment leaves it).
pub fn ee_gamecpp_options_copy(options: *mut c_void, other: *const c_void) {
    construct(options as P, 349);
    ee_gamecpp_options_assign(options, other);
}

/// `operator=`: each out-of-range setting replaced with a default (game_options.rs assign); the names, flags and
/// the sixteen slots copied as they are. A new game's map type must be a known generator's, else the first one's.
pub fn ee_gamecpp_options_assign(options: *mut c_void, other: *const c_void) {
    let (o, src) = (options as P, other as P);
    let l = limits(false);
    let source = *fields(src);
    let mut target = *fields(o);
    game_options::assign(&mut target, &source, &l);
    *fields(o) = target;
    let map_type = src + gobj::OPT_MAP_TYPE;
    let name = wstr::bytes(map_type);
    let catalog = (source.mLoadType == 0).then(|| super::with_world_read_lock(ee_sim::rmap::object::generator_catalog));
    if let Some(fallback) = catalog.filter(|list| list.find_index(&name).is_none()) {
        first_generator(o, &fallback);
    } else {
        wstr::assign_from(o + gobj::OPT_MAP_TYPE, map_type);
    }
    for op in STRINGS {
        wstr::assign_from(o + op, src + op);
    }
    for i in 0..EE_APP_OPTIONS_SLOTS {
        slot_copy(o, src, i);
    }
}

/// The map type the first generator's name ("" with none).
fn first_generator(o: P, catalog: &ee_sim::rmap::object::GeneratorCatalog) {
    let map_type = o + gobj::OPT_MAP_TYPE;
    let first = (catalog.count() >= 1).then(|| catalog.text(0, false));
    if let Some(name) = first {
        wstr::assign_from(map_type, WStr::from_text(name.as_bytes()).0);
    } else {
        set_text(map_type, true, b"");
    }
}

/// `SetDefaults`: the lobby's defaults (all resources, random epochs, the first map type, cheats on, victory off,
/// the preferred difficulty) with sixteen empty slots.
pub fn ee_gamecpp_options_set_defaults(options: *mut c_void) {
    let o = options as P;
    // gLobbyGameOptions: the preferences' last game options
    let lobby = gobj::prefs() + gobj::PREFS_SETTINGS + gobj::SET_OPTIONS;
    ee_gamecpp_options_assign(options, lobby as *const c_void);
    let l = limits(false);
    let settings = gobj::prefs() + gobj::PREFS_SETTINGS;
    // SAFETY: gGamePreferences.mSettings' plain members (gDifficultyLevel is its computer players' level)
    let difficulty = super::records::at_head_mut::<crate::app::settings::EeAppSettingsFields>(settings as P, 0)
        .mComputerPlayerDifficultyLevel;
    game_options::set_defaults(fields(o), &l, difficulty as u32);
    first_generator(o, &super::with_world_read_lock(ee_sim::rmap::object::generator_catalog));
    for op in STRINGS {
        set_text(o + op, true, b"");
    }
    for i in 0..EE_APP_OPTIONS_SLOTS {
        slot_empty(o, i);
    }
}

/// `GetMapDimensions`: the map's width and height in tiles for the map size (0 x 0 for an unknown size).
pub fn ee_gamecpp_options_map_dimensions(options: *mut c_void) -> (i32, i32) {
    map_dimensions(fields(options as P).mMapSize)
}

pub(crate) fn map_dimensions(size: u32) -> (i32, i32) {
    let rules = option_rules();
    let sizes = &rules.map_sizes;
    let tiles = if (size as usize) < sizes.len() { sizes[size as usize].tiles as i32 } else { 0 };
    (tiles, tiles)
}

/// `GetCampaignMapName`: the campaign scenario's map name when the options name a campaign with a checksum and a
/// map, else "".
pub fn ee_gamecpp_options_campaign_map_name(options: *mut c_void, name: *mut c_void) -> bool {
    let o = options as P;
    let found = !wstr::bytes(o + gobj::OPT_CAMPAIGN_NAME).is_empty()
        && fields(o).mCampaignChecksum > 0
        && !wstr::bytes(o + gobj::OPT_MAP_NAME).is_empty();
    if found {
        wstr::assign_from(name as P, o + gobj::OPT_MAP_NAME);
    } else {
        set_text(name as P, true, b"");
    }
    found
}

/// `CanBuyCivilization`: not in the scenario editor and not in a scenario game.
pub fn ee_gamecpp_options_can_buy_civilization(options: *mut c_void) -> bool {
    !crate::screens::ui_objects::in_scenario_editor() && !fields(options as P).mIsScenarioGame
}

/// A saved game's file under the options: its primitives (`EESavePrimitive`), the slots' names and the strings.
struct OptionsFile {
    o: P,
    file: P,
}

impl SaveHost for OptionsFile {
    fn call(&mut self, op: i32, index: u32, io: &mut EeAppSaveIo) -> i32 {
        (match op {
            EE_APP_OPTIONS_NAME_LOAD
            | EE_APP_OPTIONS_NAME_SAVE
            | EE_APP_OPTIONS_STRING_LOAD
            | EE_APP_OPTIONS_STRING_SAVE => {
                let name = if matches!(op, EE_APP_OPTIONS_NAME_LOAD | EE_APP_OPTIONS_NAME_SAVE) {
                    if index >= EE_APP_OPTIONS_SLOTS {
                        return ee_base::fs::status::FAILED;
                    }
                    gobj::opt_slot_name(self.o, index)
                } else {
                    let Some(&offset) = STRINGS.get(index as usize) else {
                        return ee_base::fs::status::FAILED;
                    };
                    self.o + offset
                };
                let mut file = ee_base::fs::CppFile(self.file as *mut c_void);
                return if matches!(op, EE_APP_OPTIONS_NAME_LOAD | EE_APP_OPTIONS_STRING_LOAD) {
                    wstr::load(name, &mut file)
                } else {
                    wstr::save(name, &mut file)
                };
            }
            // gGameVariants[index] != NULL
            EE_APP_OPTIONS_VARIANT_KNOWN => i64::from(
                !ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::GameVariants, index as usize).is_null(),
            ),
            _ => {
                let mut sio = ee_sim::units::player_save::EeUnitsPlayerSaveIo { i: io.i, f: io.f, b: io.b };
                let r = ee_sim::units::save_prim::game::ee_units_save_primitive(
                    ee_sim::units::player_save::SaveCtx(self.file),
                    op,
                    &mut sio,
                );
                io.i = sio.i;
                io.f = sio.f;
                io.b = sio.b;
                i64::from(r)
            }
        }) as i32
    }
}

fn slots_in(o: P) -> Vec<EeAppOptionsPlayerFields> {
    (0..EE_APP_OPTIONS_SLOTS).map(|i| *super::records::opt_player_mut(gobj::opt_slot(o, i))).collect()
}

/// `Load`: the options and the sixteen slots from a saved game (game_options.rs load) -> the first read error.
pub fn ee_gamecpp_options_load(options: *mut c_void, major: u32, minor: u32, file: *mut c_void) -> i32 {
    let o = options as P;
    let l = limits(true);
    let mut f = *fields(o);
    let mut p = slots_in(o);
    let r = game_options::load(&mut OptionsFile { o, file: file as P }, &mut f, &mut p, major as u32, minor as u32, &l);
    *fields(o) = f;
    for (i, v) in p.iter().enumerate() {
        *super::records::opt_player_mut(gobj::opt_slot(o, i as u32)) = *v;
    }
    r as i32
}

/// `Save`: the sixteen slots and the options to a saved game (game_options.rs save) -> the first write error.
pub fn ee_gamecpp_options_save(options: *mut c_void, file: *mut c_void) -> i32 {
    let o = options as P;
    let f = *fields(o);
    let p = slots_in(o);
    game_options::save(&mut OptionsFile { o, file: file as P }, &f, &p) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::game_options::{EE_APP_OPTIONS_CAMPAIGN, EE_APP_OPTIONS_MAP_NAME, EE_APP_OPTIONS_SCENARIO};

    #[test]
    fn invalid_string_indices_fail_before_reading_options_or_file() {
        let mut host = OptionsFile { o: 0, file: 0 };
        for op in [EE_APP_OPTIONS_NAME_LOAD, EE_APP_OPTIONS_NAME_SAVE] {
            assert_eq!(host.op_at(op, EE_APP_OPTIONS_SLOTS), ee_base::fs::status::FAILED);
        }
        for op in [EE_APP_OPTIONS_STRING_LOAD, EE_APP_OPTIONS_STRING_SAVE] {
            assert_eq!(host.op_at(op, STRINGS.len() as u32), ee_base::fs::status::FAILED);
        }
    }

    #[test]
    fn the_strings_are_in_the_files_order() {
        assert_eq!(STRINGS[EE_APP_OPTIONS_CAMPAIGN as usize], gobj::OPT_CAMPAIGN_NAME);
        assert_eq!(STRINGS[EE_APP_OPTIONS_SCENARIO as usize], gobj::OPT_SCENARIO_NAME);
        assert_eq!(STRINGS[EE_APP_OPTIONS_MAP_NAME as usize], gobj::OPT_MAP_NAME);
        assert_eq!(LOAD_TYPES, 6);
    }
}
