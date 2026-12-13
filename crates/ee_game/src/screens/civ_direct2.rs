//! More of the civilization builder's and the civilization manager's host calls Rust answers itself (player/tech
//! lane, round 8): the calls of [`Cpp`](crate::screens::game_cpp::Cpp) marked `= civ_direct2::x` in game_cpp.rs,
//! which were one-statement C++ shims of EECivilizationBuilder.cpp: the class upgrades' range and speed (ee_sim's
//! own exports on their records), the game variant's factor, a player's selection areas, a unit's sight, and the
//! civilization manager's reads of its db file (any C++ file through ee_base's cppfile.rs).

use core::ffi::c_void;
use std::ffi::CString;
use std::sync::{Mutex, OnceLock};

use ee_base::fs::cppfile::CppFile;
use ee_base::fs::spec::EeFsSpec;
use ee_base::ustring::startup_path;
use ee_sim::app::unit_sets::ee_unit_sets_contains;
use ee_sim::world::{ClassView, PlayerView, StatsView, WorldRead};

use crate::screens::game_cpp::{
    Cpp as _, EeScreensShimOut, EeScreensShimPtrOut, EeScreensShimText, EeScreensShimULongOut, Ffi,
};

fn token() -> WorldRead {
    // SAFETY: these calls come from hosts that hold the world (the module's threads)
    crate::gamecpp::records::world_read()
}

fn player_view(t: &WorldRead, index: i64) -> Option<PlayerView<'_>> {
    PlayerView::of(t, player_handle(index))
}

fn player_handle(index: i64) -> u64 {
    crate::gamecpp::records::PlayerRoster::capture().at(index) as u64
}

/// Take copies of class data before acquiring mutable access to the upgrade.
pub(crate) fn civh_put_range(up: usize, v: f32) {
    let (class, projectile) = {
        let t = token();
        let Some(class) = StatsView::of(&t, up as u64).and_then(|stats| stats.class()) else {
            return;
        };
        let projectile = ClassView::of(&t, class.projectile_class_handle()).map(|p| p.unit_class().fields);
        (class.unit_class().fields, projectile)
    };
    ee_sim::world::unit_class_upgrade::with_upgrade_mut(up as u64, |upgrade| {
        ee_sim::units::improve::ee_units_upgrade_set_range(&mut upgrade.fields, &class, projectile.as_ref(), v);
    });
}

pub(crate) fn civh_put_max_velocity(up: usize, v: f32) {
    use ee_sim::world::unit_class_upgrade::{with_upgrade_class, with_upgrade_mut};
    let Some(class) = with_upgrade_class(up as u64, |_, c| c.map(|c| c.fields)).flatten() else {
        return;
    };
    with_upgrade_mut(up as u64, |upgrade| {
        ee_sim::units::stats::ee_units_upgrade_set_max_velocity(&mut upgrade.fields, &class, v);
    });
}

/// `gWorld.GetGameVariant()->GetFactor(kind)`: the factor of the first (set, factor) pair whose unit set holds the
/// type, else 0.
pub(crate) fn civh_variant_factor(kind: i64) -> f32 {
    let v = crate::tech_tree::host::world_variant();
    for i in 0..10 {
        if v.mSets[i] > 0 && ee_unit_sets_contains(v.mSets[i] as usize, kind as i32 as u32) {
            return v.mFactors[i];
        }
    }
    0.0
}

/// `civh_variant_factor` for ee_sim's scenario events (event_native.rs: was EECivilizationBuilder.cpp's shim).
pub fn ee_screenscpp_civh_variant_factor(kind: i64) -> f32 {
    civh_variant_factor(kind)
}

/// `unit->SightOnHere()`.
pub(crate) fn civh_sight_on(unit: usize) {
    // (units round 19: the unit's call by kind, ee_sim units unit_calls.rs)
    ee_sim::units::unit_calls::shims::sight_on_here(unit)
}

/// `unit->SightOffHere()`.
pub(crate) fn civh_sight_off(unit: usize) {
    ee_sim::units::unit_calls::shims::sight_off_here(unit)
}

/// `gWorld.mPlayers[player]->mSelectedGroup->ShowSelectionAreas()` (the group's op 7).
pub(crate) fn civh_show_selection_areas(player: i32) {
    let Some(group) = player_view(&token(), player as i64).map(|p| p.selected_group_handle()) else {
        return;
    };
    ee_sim::units::group_host::ee_units_group_do(group as *mut _, 7, core::ptr::null_mut());
}

// ---- the civilization manager's db file (civ_manager_obj.rs)

struct Chunk {
    bytes: [u8; 0x1000],
    read: u32,
    byte: u8,
}

static CHUNK: Mutex<Chunk> = Mutex::new(Chunk { bytes: [0; 0x1000], read: 0, byte: 0 });

fn chunk<R>(f: impl FnOnce(&mut Chunk) -> R) -> R {
    f(&mut CHUNK.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `file->Open(kFileAccessRead)`.
pub(crate) fn civm_file_open(file: usize) -> i32 {
    CppFile(file as *mut c_void).open(1)
}

/// `file->Read(chunk, 0x1000, read)`.
pub(crate) fn civm_read_chunk(file: usize) -> i32 {
    chunk(|c| {
        let (status, read) = CppFile(file as *mut c_void).as_file_mut().read_bytes(&mut c.bytes);
        if let Some(count) = read {
            c.read = count;
        }
        status
    })
}

/// The chunk's 0x1000 bytes.
pub(crate) fn civm_chunk_bytes(o: EeScreensShimOut) {
    chunk(|c| shim_out(o, &c.bytes))
}

/// `file->Read(byte)`.
pub(crate) fn civm_read_byte(file: usize) -> i32 {
    chunk(|c| CppFile(file as *mut c_void).read_u8(&mut c.byte))
}

/// The byte `civm_read_byte` read.
pub(crate) fn civm_byte() -> u8 {
    chunk(|c| c.byte)
}

/// `file->Close()`.
pub(crate) fn civm_file_close(file: usize) {
    CppFile(file as *mut c_void).close();
}

// The civilization save/load spec lives for the process. Keep the mutable
// borrow of its disk record scoped to a single operation.
fn with_global_spec<R>(f: impl FnOnce(&mut EeFsSpec) -> R) -> R {
    static SPEC: OnceLock<Mutex<usize>> = OnceLock::new();
    let handle = SPEC.get_or_init(|| Mutex::new(Ffi.spec_new())).lock().unwrap_or_else(|e| e.into_inner());
    f(CppFile(*handle as *mut c_void).as_file_mut().as_spec_mut())
}

/// A shim's text as a C string, stopping at the first NUL.
fn c_text(t: EeScreensShimText) -> CString {
    CString::from_vec_with_nul(crate::screens::str_direct::shim_c_text(t)).expect("single trailing NUL")
}

fn shim_out(o: EeScreensShimOut, bytes: &[u8]) {
    o.0.extend_from_slice(bytes);
}

pub(crate) fn cbh_f_volume() {
    with_global_spec(|spec| spec.volume.assign(startup_path(false)));
}

pub(crate) fn cbh_f_directory(t: EeScreensShimText) {
    with_global_spec(|spec| spec.directory.assign_bytes(raw_bytes(&t)));
}

pub(crate) fn cbh_f_name(t: EeScreensShimText) {
    with_global_spec(|spec| spec.file.assign_bytes(raw_bytes(&t)));
}

pub(crate) fn cbh_f_open_read() -> i32 {
    with_global_spec(|spec| spec.open(1))
}

pub(crate) fn cbh_f_open_write() -> i32 {
    with_global_spec(|spec| spec.open(2))
}

pub(crate) fn cbh_f_close() -> i32 {
    with_global_spec(EeFsSpec::close)
}

pub(crate) fn cbh_f_delete() -> i32 {
    with_global_spec(|spec| spec.basic_delete())
}

pub(crate) fn cbh_f_create() -> i32 {
    with_global_spec(EeFsSpec::create)
}

pub(crate) fn cbh_f_write(t: EeScreensShimText) -> i32 {
    with_global_spec(|spec| spec.write_bytes(raw_bytes(&t)).0)
}

pub(crate) fn cbh_f_file(o: EeScreensShimOut) {
    with_global_spec(|spec| shim_out(o, spec.file_name_bytes()));
}

pub(crate) fn cbh_startup_directory(o: EeScreensShimOut) {
    shim_out(o, startup_path(true).bytes());
}

pub(crate) fn civl_global_close() {
    cbh_f_close();
}

pub(crate) fn civl_global_volume() {
    cbh_f_volume();
}

pub(crate) fn civl_global_directory(t: EeScreensShimText) {
    cbh_f_directory(t);
}

pub(crate) fn civl_global_file(t: EeScreensShimText) {
    cbh_f_name(t);
}

/// `*spec = gU565518`.
pub(crate) fn civl_spec_assign_global(s: usize) {
    with_global_spec(|spec| CppFile(s as *mut c_void).as_file_mut().as_spec_mut().assign(spec));
}

// ---- EELoadCivilization's file (civ_load.rs): a C++ spec of the data path's or the global's copy

static BYTES: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// `gDataPath->FindFile(path, *out)` (EEScreens.cpp's data_find_file).
pub(crate) fn civl_find(t: EeScreensShimText, out: EeScreensShimPtrOut) -> i32 {
    Ffi.data_find_file(t, out)
}

/// `new FSFileSpec` (EEScreens.cpp's spec_new).
pub(crate) fn civl_spec_new() -> usize {
    Ffi.spec_new()
}

pub(crate) fn civl_open(s: usize) -> i32 {
    CppFile(s as *mut c_void).open(1)
}

/// `spec->GetLength(*out)`.
pub(crate) fn civl_length(s: usize, out: EeScreensShimULongOut) -> i32 {
    CppFile(s as *mut c_void).length(out.0)
}

pub(crate) fn civl_buffer_resize(size: u64) {
    BYTES.lock().unwrap_or_else(|e| e.into_inner()).resize(size as usize, 0);
}

/// `spec->Read(buffer, size, read)`.
pub(crate) fn civl_read(s: usize, size: u64) -> i32 {
    let mut b = BYTES.lock().unwrap_or_else(|e| e.into_inner());
    let length = size as u32 as usize;
    CppFile(s as *mut c_void).as_file_mut().read_bytes(&mut b[..length]).0
}

pub(crate) fn civl_buffer(o: EeScreensShimOut) {
    let b = BYTES.lock().unwrap_or_else(|e| e.into_inner());
    shim_out(o, &b);
}

/// `PlatMessageShow("Empire Earth: civilization", text, PLAT_MESSAGE_ERROR)`.
pub(crate) fn civl_message(t: EeScreensShimText) {
    let s = c_text(t);
    ee_base::plat_core::message::show_message(Some(c"Empire Earth: civilization"), Some(&s), 0x10);
}

pub(crate) fn civl_close(s: usize) {
    CppFile(s as *mut c_void).close();
}

/// `delete spec` (EEScreens.cpp's spec_delete).
pub(crate) fn civl_delete(s: usize) {
    Ffi.spec_delete(s);
}

/// `civl_open` for ee_sim's scenario events (event_native.rs: was EECivilizationBuilder.cpp's shim).
pub fn ee_screenscpp_civl_open(s: usize) -> i32 {
    civl_open(s)
}

/// Scenario effects use the caller's fallback if obtaining the file length fails.
pub fn ee_screenscpp_civl_length(s: usize, fallback: u32) -> u32 {
    let mut length = fallback;
    civl_length(s, EeScreensShimULongOut::of(&mut length));
    length
}

// ---- the builder's file list's search path (civ_host.rs): a C++ path and spec of the builder's

// ---- the builder's calls other hosts already make (EEScreens.cpp's shims)

pub(crate) fn cbh_send_server(message: usize) {
    Ffi.send_to_server(message);
}

pub(crate) fn cbh_message_execute(message: usize) {
    Ffi.message_execute(message);
}

pub(crate) fn cbh_message_release(message: usize) {
    Ffi.message_dereference(message);
}

/// `gUIManager->DisplayMessage(text, 1, NULL, NULL, true)`.
pub(crate) fn cbh_message(t: EeScreensShimText) {
    Ffi.display_message(t, true);
}

pub(crate) fn cbh_post_action(action: usize) {
    Ffi.post_action(action);
}

pub(crate) fn cbh_action_release(action: usize) {
    Ffi.action_dereference(action);
}

pub(crate) fn civf_execute(message: usize) {
    Ffi.message_execute(message);
}

pub(crate) fn civf_release(message: usize) {
    Ffi.message_dereference(message);
}

// ---- the civilizations' and the players' names (their Rust records)

/// A shim's text up to a NUL (as `strcmp` reads it).
fn text_bytes(t: EeScreensShimText) -> Vec<u8> {
    c_text(t).into_bytes()
}

/// The civilization record's name (`EECivilization::mName`, a UWideString handle).
fn civ_name(civ: usize) -> Vec<u8> {
    super::civ_direct::civ(civ, |c| c.mName.bytes_vec())
}

/// `EEShimOut(out, civ->mName)`.
pub(crate) fn cbh_civ_name(civ: usize, o: EeScreensShimOut) {
    shim_out(o, &civ_name(civ));
}

/// `EEShimOutC(out, (const char*)civ->mName)`.
pub(crate) fn civc_civ_name(civ: usize, o: EeScreensShimOut) {
    shim_out(o, &civ_name(civ));
}

/// `gWorld.mPlayers[player]->mCivilizationFile + ".civ" == file`.
pub(crate) fn cbh_player_civ_file_is(player: u32, file: EeScreensShimText) -> bool {
    let t = token();
    let Some(p) = player_view(&t, player as i64) else {
        return false;
    };
    let mut name = p.player().names.mCivilizationFile.bytes_vec();
    name.extend_from_slice(b".civ");
    name == text_bytes(file)
}

// ---- the civilization files' loads and the upgrade lists (player/tech round 13: the lists were
// `std::vector<EECivUpgrade>` scratch slots and a C++ context's member behind EECivilizationBuilder.cpp's and
// EEScreens.cpp's shims; they are Rust lists, the messages made from them Rust's)

use crate::screens::civ_load::{load_civilization, upgrades_of};

/// `EEGetCivilizationDirectory(user)`: the user's full path (`gStartupDirectory + "Users\\default\\Civilizations\\"`)
/// or the relative one (`"Civilizations\\"`).
pub(crate) fn civl_directory(user: bool, o: EeScreensShimOut) {
    if user {
        o.0.extend_from_slice(startup_path(true).bytes());
        o.0.extend_from_slice(b"Users\\default\\");
    }
    o.0.extend_from_slice(b"Civilizations\\");
}

/// CVLD (TEST ONLY: the capture's record of one load; `out_name` the `UWideString*` as a C string).
pub(crate) fn civl_capture(
    name: EeScreensShimText,
    user: bool,
    result: i64,
    out_name: usize,
    upgrades: EeScreensShimText,
) {
    let civ_name = if out_name == 0 { Vec::new() } else { crate::gamecpp::wstr::bytes(out_name) };
    crate::screens::civ_capture::load(
        &mut Ffi,
        raw_bytes(&name),
        user,
        result as i32,
        &civ_name,
        &upgrades_of(raw_bytes(&upgrades)),
        &mut ee_sim::app::capture::commit,
    )
}

/// A shim text's bytes.
fn raw_bytes<'a>(t: &EeScreensShimText<'a>) -> &'a [u8] {
    t.bytes()
}

/// `new EEMRecord(kind, {player, points, upgrades, name})`: a civilization's upgrades
/// requested or purchased.
pub(crate) fn civ_upgrades_message(kind: u8, player: u8, points: i32, upgrades: &[u32], name: &[u8]) -> usize {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    let list = V::ids(crate::gamecpp::mrecord::Ids::Upgrades(upgrades));
    new_record(kind, &[V::integer(i64::from(player)), V::integer(points as i64), list, V::string(name)])
}

/// `new EEMRecord(kMessageCivUpgradesRequested, {player, 0, the upgrades, UWideString(name)})`.
pub(crate) fn cbh_request_new(player: u8, name: EeScreensShimText, upgrades: EeScreensShimText) -> usize {
    let kind = ee_sim::message_ids::EEMessageID::kMessageCivUpgradesRequested as u8;
    let list = upgrades_of(raw_bytes(&upgrades));
    civ_upgrades_message(kind, player, 0, &list, name.bytes())
}

/// The predefined civilizations' form's loaded upgrades (was EEScreens.cpp's sPdcsUpgrades).
static PDCS_UPGRADES: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn pdcs_upgrades() -> std::sync::MutexGuard<'static, Vec<u32>> {
    PDCS_UPGRADES.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn pdcs_upgrades_clear() {
    pdcs_upgrades().clear();
}

/// `EELoadCivilization(file, EEGetCivilizationDirectory(false), the form's name, the form's upgrades)`.
pub(crate) fn pdcs_load(file: EeScreensShimText) -> u32 {
    let mut list = std::mem::take(&mut *pdcs_upgrades());
    let name = crate::screens::str_direct::pdcs_name_at();
    let result = load_civilization(&mut Ffi, raw_bytes(&file), false, name, &mut list);
    *pdcs_upgrades() = list;
    result as u32
}

/// `new EEMRecord(kMessageCivUpgradesRequested, {gWorld.mCurrentPlayer, 0, the form's upgrades, the form's name})`.
pub(crate) fn civ_request_new() -> usize {
    let list = pdcs_upgrades().clone();
    let kind = ee_sim::message_ids::EEMessageID::kMessageCivUpgradesRequested as u8;
    let player = crate::screens::civ_direct::cbh_player_id();
    let name = crate::gamecpp::wstr::bytes(crate::screens::str_direct::pdcs_name_at());
    civ_upgrades_message(kind, player, 0, &list, &name)
}

/// The upgrades of the civilization last loaded for the choice form (its statistics list shows them).
pub(crate) fn pdcs_loaded_upgrades() -> Vec<u32> {
    pdcs_upgrades().clone()
}

/// `EELoadCivilization(*ctx->mFile, EEGetCivilizationDirectory(user), ctx->mName, ctx->mUpgrades)`.
pub(crate) fn civf_load(ctx: &mut crate::screens::civ_file_calls::CivFileContext, user: bool) -> i64 {
    load_civilization(&mut Ffi, &ctx.file, user, ctx.name.0, &mut ctx.upgrades) as i64
}

// ---- the list's line rectangle (`EEScratch<GERectangle>(kScratchCBRect)`: the record is Rust's) and the campaign's
// map name (player/tech round 13: were EECivilizationBuilder.cpp's one-statement shims)

/// `ee_gamecpp_options_campaign_map_name(&gWorld.mGameOptions, &EEScratch<UWideString>(kScratchCBString))`.
pub(crate) fn cbh_campaign_name() -> bool {
    let name = crate::screens::str_direct::cbh_string_at() as *mut c_void;
    crate::gamecpp::options::ee_gamecpp_options_campaign_map_name(crate::screens::civ_direct::game_options(), name)
}

// ---- the remaining shims of EECivilizationBuilder.cpp (deleted in sim round 2)

/// cbindgen:ignore
mod cb_sys {

    pub(crate) use ee_sim::units::player_econ::game::ee_units_player_virtual;
}

static CB_PLAYERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

pub(crate) fn cbh_close_form() -> i32 {
    crate::gamecpp::msg_direct::ui_close_form();
    0
}

fn print_builder_label(value: super::civ_whole::LabelValue<'_>) {
    use crate::screens::scratch::WideSlot as S;
    use ee_base::ustring::EeUWideStringObj;
    let format = EeUWideStringObj { rec: super::str_direct::scratch(S::kScratchCBFormat) };
    let bytes = super::civ_whole::format_label(format.bytes(), value);
    let mut output = EeUWideStringObj { rec: super::str_direct::scratch(S::kScratchCBString) };
    output.assign_bytes(&bytes);
}

pub(crate) fn cbh_print_float(value: f32) {
    print_builder_label(super::civ_whole::LabelValue::Percent(value));
}

pub(crate) fn cbh_print_text(text: EeScreensShimText) {
    print_builder_label(super::civ_whole::LabelValue::FileName(text.bytes()));
}

pub(crate) fn cbh_quote(text: EeScreensShimText, out: EeScreensShimOut) {
    shim_out(out, &ee_data::text::quote_text(raw_bytes(&text)));
}

pub(crate) fn cbh_question(text: EeScreensShimText, form: usize, answer: u32) {
    use super::dialog::request::{Answer, Question, Request};
    if answer > 2 {
        return;
    }
    let b = raw_bytes(&text);
    let line = b.split(|&v| v == 0).next().unwrap_or_default();
    let yes = Question::Civilization { which: i64::from(answer), form };
    super::dialog_inputs_ffi::show(
        super::dialog::EE_SCREENS_DIALOG_QUESTION,
        Request::new(line.to_vec(), [Some(Answer::Question(yes)), None]),
        false,
    );
}

pub(crate) fn cbh_set_blink_flag(value: bool) {
    crate::gamecpp::records::with_main_form(|f| {
        f.mIsButtonBlinking = value;
    });
}

pub(crate) fn cbh_players_clear() {
    CB_PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn cbh_players_push(player: u32) {
    CB_PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).push(player);
}

pub(crate) fn cbh_reset_players_new() -> usize {
    let players = CB_PLAYERS.lock().unwrap_or_else(|e| e.into_inner());
    crate::gamecpp::game_actions_cpp_host::reset_players_new(&players)
}

pub(crate) fn civf_send(message: usize) {
    crate::screens::es_direct::send_local(message);
}

pub(crate) fn civf_chat_type() {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    use ee_sim::message_ids::EEMessageID as M;
    let m = new_record(M::kMessageSelectPlayerChatType as u8, &[V::integer(0)]);
    crate::screens::es_direct::send_local(m);
}

pub(crate) fn civf_chat() {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    use crate::screens::scratch::WideSlot as S;
    use ee_sim::message_ids::EEMessageID as M;
    let text = crate::screens::str_direct::scratch_handle(S::kScratchCFText);
    let m = new_record(M::kMessageInGameChat as u8, &[V::string(&crate::gamecpp::wstr::bytes(text as usize))]);
    crate::screens::es_direct::send_local(m);
}

pub(crate) fn civf_random() {
    let _ = crate::gamecpp::app_direct::random_long(0, 1);
}

pub(crate) fn civh_hit_points(player: i32, kind: i64, factor: f32) {
    let p = player_handle(player as i64) as usize;
    if p == 0 {
        return;
    }
    let up = crate::screens::civ_direct::civh_upgrade(player, kind);
    crate::gamecpp::app_direct::upgrade_hit_points(up, kind, factor, p);
}

pub(crate) fn civh_population_limit(player: i32) -> i64 {
    let p = player_handle(player as i64) as usize;
    if p == 0 {
        return 0;
    }
    let refs = ee_sim::units::player::ee_units_player_refs(p as *const c_void);
    cb_sys::ee_units_player_virtual(
        &refs,
        ee_sim::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT,
        core::ptr::null_mut(),
        0,
        0,
        false,
    ) as i32 as i64
}

pub(crate) fn civh_sound(kind: i64) -> usize {
    crate::preload_media::sound_get(kind as i32 as u32)
}

pub(crate) fn civh_sound_load(sound: usize) {
    if sound != 0 {
        crate::preload_media::sound_load_media(sound);
    }
}

pub(crate) fn civh_effect(kind: i64) -> usize {
    ee_render::gfx::geffect_table::ee_gfx_geffect_get(kind as i32 as u32) as usize
}

fn effect_to_media(effect: usize) -> usize {
    effect + core::mem::offset_of!(crate::preload_media::EeGameGraphicEffect, media_kind)
}

pub(crate) fn civh_effect_load(effect: usize) {
    if effect != 0 {
        crate::preload_media::effect_load(effect, false);
    }
}

pub(crate) fn civh_add_effect(player: i32, effect: usize) {
    let p = player_handle(player as i64);
    if p == 0 || effect == 0 {
        return;
    }
    ee_sim::units::player_lists::player_op(
        p,
        ee_sim::units::player_lists::EE_UNITS_LISTS_MEDIA,
        ee_sim::units::player_lists::ListOp::Add(effect_to_media(effect) as u64),
    );
}

pub(crate) fn civm_powers_cost() -> i64 {
    crate::gamecpp::options::rule_long(&ee_data::ffi::game_rules().civ_builder.powers_cost) as i32 as i64
}
