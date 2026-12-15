//! A player's progress through a campaign (`EECampaignProgress`, world lane round 1) whole in Rust: the completed
//! scenarios, their civilization keys and civ points, read from and written to the player's progress archive
//! (`Users\<player>\<campaign><checksum>.ssa`), and the civilization a campaign scenario starts with.

use ee_base::fs::path_obj::EeFsPath;
use ee_base::fs::spec::{EeFsSpec, TempSpec};
use ee_base::ustring::OwnedUString;
use std::collections::BTreeMap;
use std::ffi::{c_void, CStr, CString};
use std::sync::Mutex;

use crate::gamecpp::wstr::WStr;

/// Campaign file and game operations. String and output arguments live only for the call.
#[derive(Debug)]
pub enum EeCampaignCpp<'a> {
    /// `gStartupVolume`
    StartupVolume,
    StartupDirectory,
    /// the saved-game extension (`gU530B88`, ".ssa")
    ArchiveExtension,
    SpecDelete,
    /// `Delete()` of the file
    SpecRemove,
    ArchiveNew,
    ArchiveOpen,
    ArchiveClose,
    ArchiveDelete,
    AvailablePoints,
    AddPoints(u32),
    CivBuilderEdit,
    CivBuilderSave(&'a CStr),
    /// Apply a named civilization to the current player.
    ApplyCivilization(&'a CStr),
    /// Find a file on the global data path, returning its owned file handle.
    DataPathFindFile(&'a CStr, &'a mut usize),
    DataPathExists(&'a CStr),
    ErrorReadingTag,
    ErrorCouldntOpen,
    // ---- EECampaign's editor side (Save, the file lists; p: the object named)
    /// Append to the wide string.
    WideAppend(&'a CStr),
    /// `gScenarioExtension`
    ScenarioExtension,
    /// `gCampaignExtension`
    CampaignExtension,
    /// `gU52A280` (the campaign scenarios' prefix)
    ScenarioPrefix,
    /// Load a localized resource by ID.
    ResourceString(i64),
    /// Format two strings using a wide string format.
    Sprintf(usize, &'a CStr, &'a CStr),
    /// `new FSFileSpec`
    SpecNew,
    SpecSetStartupVolume,
    SpecSetDirectory(&'a CStr),
    SpecSetFile(&'a CStr),
    SpecCreate,
    SpecOpenWrite,
    SpecClose,
    /// Copy the file without preserving timestamps.
    SpecCopy(&'a CStr),
    /// volume + directory + file
    SpecPathText,
    /// Determine whether the data path serves the file from an archive.
    ArchiveStatus(&'a CStr, &'a mut bool),
    /// Name of a built-in campaign.
    BuiltInName(usize),
    /// Expected checksum of a built-in campaign.
    BuiltInChecksum(usize),
}

use EeCampaignCpp as O;

type P = usize;

#[cfg(test)]
fn h_impl(op: O<'_>, _: P, _: &mut Vec<u8>) -> i64 {
    panic!("campaign host unavailable in tests ({op:?})")
}

#[cfg(not(test))]
use crate::campaign_host::answer as h_impl;

fn mbs_icmp(a: &[u8], b: &[u8]) -> i32 {
    ee_base::plat_core::utf8::compare_folded(a, b)
}

fn h(op: O<'_>, p: P) -> i64 {
    h_impl(op, p, &mut Vec::new())
}

fn text(op: O<'_>, p: P) -> Vec<u8> {
    let mut out = Vec::new();
    h_impl(op, p, &mut out);
    out
}

fn c_string(bytes: &[u8]) -> CString {
    CString::new(list_name(bytes)).expect("text ends before its first NUL")
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

const ERROR_OK: i32 = 0;
const SCENARIO_NAME_KEY: &str = "ScenarioName";
const NUM_SCENARIOS_COMPLETED_KEY: &[u8] = b"NumScenariosCompleted";
const NUM_CIV_POINTS_AVAILABLE_KEY: &str = "NumCivPointsAvailable";
const CHECKSUM_KEY: &[u8] = b"Checksum";
/// `gU5656B8`, `gU5656C8`: the campaign civilizations' folder and extension
const CIVILIZATIONS: &[u8] = b"Civilizations";
const CIV_EXTENSION: &[u8] = b".civ";

/// `atoi`: leading white space, a sign, the digits (wrapping as the C runtime's 32-bit `long`).
pub fn atoi(text: &[u8]) -> i32 {
    let mut i = 0;
    while i < text.len() && matches!(text[i], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        i += 1;
    }
    let negative = match text.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut value: i32 = 0;
    while let Some(&c) = text.get(i).filter(|c| c.is_ascii_digit()) {
        value = value.wrapping_mul(10).wrapping_add((c - b'0') as i32);
        i += 1;
    }
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// `MakeKey`: a saved civilization's key "<campaign>.<scenario>.<checksum>".
pub fn make_key(campaign: &[u8], scenario: &[u8], checksum: u32) -> Vec<u8> {
    cat(&[campaign, b".", scenario, b".", format!("{}", checksum as i32).as_bytes()])
}

/// "<name><index, at least three digits>" (`"%s%.03ld"`).
fn indexed(name: &str, index: u32) -> Vec<u8> {
    format!("{}{:03}", name, index as i32).into_bytes()
}

/// `EECampaignProgress`' lists (the C++ class's handle).
#[derive(Debug, Default)]
pub struct EeCampaignProgress {
    pub completed: Vec<Vec<u8>>,
    pub keys: Vec<Vec<u8>>,
    pub points: Vec<i32>,
    pub count: i32,
}

/// GetTag leaves a previous value intact if the key is missing. The archive
/// owns the source, so copy its first string before releasing the borrow.
fn get_tag(archive: P, name: &[u8], value: &mut Vec<u8>) -> i32 {
    crate::screens::file_archive::with(archive, |file| {
        let Some(text) = file.get_tag(list_name(name)) else {
            return ee_base::fs::status::NOT_FOUND;
        };
        value.clear();
        value.extend_from_slice(list_name(text));
        ERROR_OK
    })
}

/// "<startup volume><startup directory>Users\<user>\<file>" as a new spec (the caller deletes it).
fn user_spec(user: &[u8], file: &[u8]) -> P {
    let directory = cat(&[&text(O::StartupDirectory, 0), b"Users\\", user, b"\\"]);
    new_spec(&directory, file)
}

/// The player's folder added to a path.
fn add_user_directory(path: &mut EeFsPath, user: &[u8]) {
    let mut directory = TempSpec::startup();
    let bytes = cat(&[directory.0.directory.bytes(), b"Users\\", user, b"\\"]);
    directory.0.directory.assign_bytes(list_name(&bytes));
    path.add_directory(&directory.0, true);
}

pub(crate) fn path_find_file(path: &EeFsPath, name: &CStr, out: &mut P) -> i32 {
    let name = OwnedUString::from_bytes(name.to_bytes());
    let mut file = std::ptr::null_mut();
    let status = path.find_file(&name, &mut file, &mut TempSpec::startup().0);
    *out = file as usize;
    status
}

/// Match FSArchive::FindFile's case conversion. The returned file owns
/// the decompressed bytes, even after the archive is closed.
fn archive_member(archive: P, name: &CStr) -> Result<ee_base::fs::EeFsMemFile, i32> {
    let mut lower = OwnedUString::from_bytes(name.to_bytes());
    lower.change_case(false);
    let (result, member) = crate::screens::file_archive::with(archive, |a| a.find_member(lower.bytes()));
    if result != ERROR_OK {
        return Err(result);
    }
    member.ok_or(ee_base::fs::status::NOT_FOUND)
}

/// Hold each record through archive creation. Only the path up to the first
/// NUL was part of the old name. Ordering and duplicates are significant.
fn archive_names<'a>(names: impl IntoIterator<Item = &'a Vec<u8>>) -> Vec<OwnedUString> {
    names.into_iter().map(|s| OwnedUString::from_bytes(list_name(s))).collect()
}

fn create_archive<'a>(archive: P, directory: &EeFsSpec, names: impl IntoIterator<Item = &'a Vec<u8>>) -> i32 {
    let owners = archive_names(names);
    let files: Vec<_> = owners.iter().map(|s| ee_base::fs::spec::EeFsString { rec: s.rec }).collect();
    crate::screens::file_archive::with(archive, |a| a.create_list(directory, &files, 0x1000))
}

fn read_scenario_line(file: &mut dyn ee_base::fs::FsFile) -> Option<Vec<u8>> {
    let mut line = OwnedUString::from_bytes(b"");
    let status = ee_base::ustring::fileio::ustring_load(line.as_record_mut()?, file);
    (status == ERROR_OK).then(|| line.bytes().to_vec())
}

fn write_scenario_line(file: &mut dyn ee_base::fs::FsWrite, name: &[u8]) -> i32 {
    let line = OwnedUString::from_bytes(list_name(name));
    ee_base::ustring::fileio::ustring_save(line.as_record().expect("new scenario line"), file)
}

fn user_file(user: &[u8], tail: &[&[u8]]) -> Vec<u8> {
    let volume = text(O::StartupVolume, 0);
    let directory = text(O::StartupDirectory, 0);
    let mut parts: Vec<&[u8]> = vec![&volume, &directory, b"Users\\", user, b"\\"];
    parts.extend_from_slice(tail);
    cat(&parts)
}

impl EeCampaignProgress {
    fn clear(&mut self) {
        self.keys.clear();
        self.completed.clear();
        self.points.clear();
    }

    /// `Load`: the player's progress archive for a campaign (its completed scenarios, their civ points and saved
    /// civilizations, optionally extracted to the player's folder); cleared on an error; no archive is no error.
    pub fn load(&mut self, user: &[u8], campaign: &[u8], checksum: u32, extract: bool) -> i32 {
        let checksum_text = format!("{}", checksum as i32);
        let mut path = EeFsPath::default();
        add_user_directory(&mut path, user);
        let file = c_string(&cat(&[campaign, checksum_text.as_bytes(), &text(O::ArchiveExtension, 0)]));
        let mut spec: usize = 0;
        let mut result = path_find_file(&path, &file, &mut spec);
        let mut archive: P = 0;
        if result == ERROR_OK {
            archive = h(O::ArchiveNew, spec) as P;
            result = h(O::ArchiveOpen, archive) as i32;
            if result == ERROR_OK {
                let mut scenario: Vec<u8> = Vec::new();
                let mut points: Vec<u8> = Vec::new();
                get_tag(archive, NUM_SCENARIOS_COMPLETED_KEY, &mut scenario);
                self.count = atoi(&scenario);
                self.completed.clear();
                self.keys.clear();
                self.points.clear();
                let mut i: u32 = 0;
                while i < self.count as u32 {
                    get_tag(archive, &indexed(SCENARIO_NAME_KEY, i), &mut scenario);
                    let key = make_key(campaign, &scenario, checksum);
                    let available =
                        if get_tag(archive, &indexed(NUM_CIV_POINTS_AVAILABLE_KEY, i), &mut points) == ERROR_OK {
                            atoi(&points)
                        } else {
                            0
                        };
                    self.completed.push(scenario.clone());
                    self.keys.push(key.clone());
                    self.points.push(available);
                    let civilization = c_string(&cat(&[CIVILIZATIONS, b"\\", &key, CIV_EXTENSION]));
                    let mut memory = match archive_member(archive, &civilization) {
                        Ok(file) => file,
                        Err(status) => {
                            result = status;
                            break;
                        }
                    };
                    i += 1;
                    if !extract {
                        continue;
                    }
                    let destination = c_string(&user_file(user, &[CIVILIZATIONS, b"\\", &key, CIV_EXTENSION]));
                    result = ee_base::fs::ffi::mem_copy_disk(&mut memory, &destination, false);
                    if result != ERROR_OK {
                        break;
                    }
                }
            }
            h(O::ArchiveClose, archive);
            h(O::SpecDelete, spec);
        } else {
            result = ERROR_OK;
        }
        if result != ERROR_OK {
            self.clear();
            self.count = 0;
        }
        h(O::ArchiveDelete, archive);
        result
    }

    /// `RestoreCivilization`: before a scenario of a player's campaign, the progress loaded and the current player
    /// given the civilization saved after the previous scenario and the civ points then available.
    pub fn restore_civilization(&mut self, user: &[u8], campaign: &[u8], scenario: &[u8], checksum: u32) -> i32 {
        let mut path = EeFsPath::default();
        if built_in_campaign(campaign) != 0 {
            return ERROR_OK;
        }
        let mut extracted = false;
        let mut key: Vec<u8> = Vec::new();
        let mut result = self.load(user, campaign, checksum, false);
        if result == ERROR_OK {
            let checksum_text = format!("{}", checksum as i32);
            add_user_directory(&mut path, user);
            let file = c_string(&cat(&[campaign, checksum_text.as_bytes(), &text(O::ArchiveExtension, 0)]));
            let mut spec: usize = 0;
            result = path_find_file(&path, &file, &mut spec);
            if result == ERROR_OK {
                let archive = h(O::ArchiveNew, spec) as P;
                result = h(O::ArchiveOpen, archive) as i32;
                if result == ERROR_OK {
                    let mut available: u32 = 0;
                    let mut previous: Vec<u8> = Vec::new();
                    let mut completed = self.completed.clone();
                    if !completed.iter().any(|c| c.as_slice() == scenario) {
                        completed.push(scenario.to_vec());
                    }
                    for i in 0..completed.len() {
                        if i > 0 {
                            previous = completed[i - 1].clone();
                            available = self.points[i - 1] as u32;
                        }
                        if mbs_icmp(&completed[i], scenario) == 0 {
                            break;
                        }
                    }
                    if !previous.is_empty() {
                        key = make_key(campaign, &previous, checksum);
                        let civilization = c_string(&cat(&[CIVILIZATIONS, b"\\", &key, CIV_EXTENSION]));
                        match archive_member(archive, &civilization) {
                            Err(status) => result = status,
                            Ok(mut memory) => {
                                let destination =
                                    c_string(&user_file(user, &[CIVILIZATIONS, b"\\", &key, CIV_EXTENSION]));
                                result = ee_base::fs::ffi::mem_copy_disk(&mut memory, &destination, false);
                                if result == ERROR_OK {
                                    extracted = true;
                                    result = h(O::ApplyCivilization(&c_string(&key)), 0) as i32;
                                    if result == ERROR_OK && available > 0 {
                                        h(O::AddPoints(available), 0);
                                    }
                                }
                            }
                        }
                    }
                }
                h(O::ArchiveClose, archive);
                h(O::ArchiveDelete, archive);
                h(O::SpecDelete, spec);
            } else {
                result = ERROR_OK;
            }
            if extracted {
                let temporary_name = c_string(&cat(&[CIVILIZATIONS, b"\\", &key, CIV_EXTENSION]));
                let mut temporary: usize = 0;
                if path_find_file(&path, &temporary_name, &mut temporary) == 0 {
                    h(O::SpecRemove, temporary);
                    h(O::SpecDelete, temporary);
                }
            }
        }
        // the search path is released on every path (it was released only when a civilization was extracted)
        result
    }

    /// `SaveCompletedScenario`: the current civilization saved, then the player's progress archive rewritten with
    /// every completed scenario, its civ points and civilization file.
    pub fn save_completed_scenario(&mut self, user: &[u8], campaign: &[u8], scenario: &[u8], checksum: u32) -> i32 {
        let key = make_key(campaign, scenario, checksum);
        let checksum_text = format!("{}", checksum as i32);
        let mut path = EeFsPath::default();
        add_user_directory(&mut path, user);
        let available = h(O::AvailablePoints, 0) as i32;
        let already = self.completed.iter().any(|c| c.as_slice() == scenario);
        h(O::CivBuilderEdit, 0);
        let key_c = c_string(&key);
        let mut result = h(O::CivBuilderSave(&key_c), 0) as i32;
        if result == ERROR_OK {
            if !already {
                self.count = self.count.wrapping_add(1);
                self.completed.push(scenario.to_vec());
                self.keys.push(key.clone());
                self.points.push(available);
            }
            let file = cat(&[campaign, checksum_text.as_bytes(), &text(O::ArchiveExtension, 0)]);
            let spec = user_spec(user, &file);
            let archive = h(O::ArchiveNew, spec) as P;
            let set = |name: &[u8], value: &[u8]| {
                crate::screens::file_archive::with(archive, |file| file.set_tag(list_name(name), list_name(value)));
            };
            set(CHECKSUM_KEY, checksum_text.as_bytes());
            set(NUM_SCENARIOS_COMPLETED_KEY, format!("{}", self.count).as_bytes());
            let mut temporary: Vec<Vec<u8>> = Vec::new();
            let mut complete = true;
            let mut i: u32 = 0;
            while i < self.count as u32 {
                let index = i as usize;
                set(&indexed(SCENARIO_NAME_KEY, i), &self.completed[index]);
                let points = if already && mbs_icmp(&self.completed[index], scenario) == 0 {
                    available
                } else {
                    self.points[index]
                };
                set(&indexed(NUM_CIV_POINTS_AVAILABLE_KEY, i), format!("{}", points).as_bytes());
                let file_name = cat(&[CIVILIZATIONS, b"\\", &self.keys[index], CIV_EXTENSION]);
                let file_c = c_string(&file_name);
                let mut found: usize = 0;
                if path_find_file(&path, &file_c, &mut found) != 0 {
                    complete = false;
                    break;
                }
                temporary.push(file_name);
                h(O::SpecDelete, found);
                i += 1;
            }
            if complete {
                result =
                    create_archive(archive, ee_base::fs::CppFile(spec as *mut c_void).as_file().as_spec(), &temporary);
            }
            for name in &temporary {
                let name_c = c_string(name);
                let mut found: usize = 0;
                if path_find_file(&path, &name_c, &mut found) == 0 {
                    h(O::SpecRemove, found);
                    h(O::SpecDelete, found);
                }
            }
            h(O::ArchiveClose, archive);
            h(O::ArchiveDelete, archive);
            h(O::SpecDelete, spec);
        }
        // the edited civilization deleted (ee_screens civ_whole.rs)
        crate::screens::civ_whole::free_editable();
        result
    }
}

// ---- EECampaign::Load (a campaign archive's tags, password and scenario list)

/// Campaigns are shared between the picker, game and editor by opaque ID.
/// Never keep the lock across archive, resource, or other game callbacks.
#[derive(Default)]
struct Campaign {
    info: CampaignInfo,
    scenarios: Vec<Vec<u8>>,
}

#[derive(Clone, Default)]
struct CampaignInfo {
    author_email: Vec<u8>,
    author_name: Vec<u8>,
    background: Vec<u8>,
    description: Vec<u8>,
    name: Vec<u8>,
    directory: Vec<u8>,
    password: Vec<u8>,
    required_civ: Vec<u8>,
}

#[derive(Clone, Copy)]
pub(crate) enum Field {
    AuthorEmail,
    AuthorName,
    Background,
    Description,
    Name,
    Directory,
    Password,
    RequiredCiv,
}

impl CampaignInfo {
    fn field(&mut self, field: Field) -> &mut Vec<u8> {
        match field {
            Field::AuthorEmail => &mut self.author_email,
            Field::AuthorName => &mut self.author_name,
            Field::Background => &mut self.background,
            Field::Description => &mut self.description,
            Field::Name => &mut self.name,
            Field::Directory => &mut self.directory,
            Field::Password => &mut self.password,
            Field::RequiredCiv => &mut self.required_civ,
        }
    }
}

struct Campaigns {
    next: usize,
    records: BTreeMap<usize, Campaign>,
}

static CAMPAIGNS: Mutex<Campaigns> = Mutex::new(Campaigns { next: 1, records: BTreeMap::new() });

fn register_campaign(startup: &[u8]) -> usize {
    let directory = cat(&[list_name(startup), b"data\\"]);
    let mut campaigns = CAMPAIGNS.lock().unwrap();
    let id = campaigns.next;
    campaigns.next = id.checked_add(1).expect("campaign IDs exhausted");
    let info = CampaignInfo { directory, ..CampaignInfo::default() };
    campaigns.records.insert(id, Campaign { info, scenarios: Vec::new() });
    id
}

pub(crate) fn campaign_new() -> usize {
    register_campaign(ee_base::ustring::startup_path(true).bytes())
}

pub(crate) fn campaign_delete(id: usize) {
    CAMPAIGNS.lock().unwrap().records.remove(&id);
}

pub(crate) fn field_text(id: usize, field: Field) -> Vec<u8> {
    let mut campaigns = CAMPAIGNS.lock().unwrap();
    campaigns.records.get_mut(&id).map(|c| c.info.field(field).clone()).unwrap_or_default()
}

pub(crate) fn set_field(id: usize, field: Field, value: &[u8]) {
    if let Some(c) = CAMPAIGNS.lock().unwrap().records.get_mut(&id) {
        *c.info.field(field) = list_name(value).to_vec();
    }
}

/// Use the same metadata for the output filename and the archive tags.
fn campaign_info(id: usize) -> CampaignInfo {
    CAMPAIGNS.lock().unwrap().records.get(&id).map(|c| c.info.clone()).unwrap_or_default()
}

fn save_tags(archive: P, info: &CampaignInfo) {
    crate::screens::file_archive::with(archive, |file| {
        file.set_tag(TAG_REQUIRED_CIV, if info.required_civ.is_empty() { b" " } else { &info.required_civ });
        file.set_tag(TAG_BACKGROUND_IMAGE, &info.background);
        file.set_tag(TAG_CAMPAIGN_NAME, &info.name);
        file.set_tag(TAG_DESCRIPTION, &info.description);
        file.set_tag(TAG_AUTHOR_NAME, &info.author_name);
        file.set_tag(TAG_AUTHOR_EMAIL, &info.author_email);
        if !info.password.is_empty() {
            file.set_tag(TAG_PASSWORD, &encrypt_password(&info.password));
        }
    });
}

/// Preserve the original partial update on a missing required tag. The
/// optional background keeps its old value, unlike the civilization and password.
fn load_tags(campaign: P, archive: P) -> bool {
    let mut value = Vec::new();
    get_tag(archive, TAG_REQUIRED_CIV, &mut value);
    set_field(campaign, Field::RequiredCiv, if value == b" " { b"" } else { &value });
    if get_tag(archive, TAG_BACKGROUND_IMAGE, &mut value) == ERROR_OK {
        set_field(campaign, Field::Background, &value);
    }
    for (key, field) in [
        (TAG_CAMPAIGN_NAME, Field::Name),
        (TAG_DESCRIPTION, Field::Description),
        (TAG_AUTHOR_NAME, Field::AuthorName),
        (TAG_AUTHOR_EMAIL, Field::AuthorEmail),
    ] {
        if get_tag(archive, key, &mut value) != ERROR_OK {
            return false;
        }
        set_field(campaign, field, &value);
    }
    value.clear();
    get_tag(archive, TAG_PASSWORD, &mut value);
    if !value.is_empty() {
        value = decrypt_password(&value);
    }
    set_field(campaign, Field::Password, &value);
    true
}

/// The original removes four characters only from names longer than the extension.
fn scenario_stem(line: &[u8]) -> &[u8] {
    use ee_base::plat_core::utf8::{bytes_of_chars, char_len};
    let name = list_name(line);
    let len = char_len(name);
    if len > 4 {
        &name[..bytes_of_chars(name, len - 4)]
    } else {
        name
    }
}

/// `EECampaign::Load`: the campaign archive's tags (the required civilization, " " for none), its decrypted password
/// and scenario list (each scenario checked on disk when asked, its extension dropped); false with an error text.
pub fn campaign_load(campaign: P, file: &[u8], error: P, check: bool) -> bool {
    let file = c_string(file);
    let mut spec: usize = 0;
    let mut result = false;
    if h(O::DataPathFindFile(&file, &mut spec), 0) as i32 == ERROR_OK {
        let archive = h(O::ArchiveNew, spec) as P;
        if h(O::ArchiveOpen, archive) as i32 == ERROR_OK {
            if load_tags(campaign, archive) {
                let list_file = c_string(&scenario_list_file());
                if let Ok(mut file) = archive_member(archive, &list_file) {
                    let mut names = Vec::new();
                    result = true;
                    while let Some(line) = read_scenario_line(&mut file) {
                        if check {
                            let path = c_string(&cat(&[b"Scenarios\\", &line]));
                            if h(O::DataPathExists(&path), 0) == 0 {
                                format_error(error, IDS_SCENARIO_DIDNT_EXIST_ON_DISK, &[&line]);
                                names.clear();
                                result = false;
                                break;
                            }
                        }
                        names.push(scenario_stem(&line).to_vec());
                    }
                    replace_scenarios(campaign, names);
                } else {
                    h(O::ErrorReadingTag, error);
                }
            } else {
                h(O::ErrorReadingTag, error);
            }
        } else {
            h(O::ErrorCouldntOpen, error);
        }
        h(O::ArchiveDelete, archive);
        h(O::SpecDelete, spec);
    } else {
        h(O::ErrorCouldntOpen, error);
    }
    result
}

// ---- EECampaign's editor side (the campaign editor's Save and file list)

/// The string ids the editor side reads (ee/EEStringIDs.h).
const IDS_THERE_WAS_ERROR_WRITING_CAMPAIGN: i64 = 7115;
const IDS_YOU_MUST_ENTER_NAME_FOR_YOUR_CAMPAIGN: i64 = 7120;
const IDS_COULDNT_OPEN_CAMPAIGN_FOR_WRITING: i64 = 7125;
const IDS_FILES_BELOW_ARE_USED_IN_SCENARIO: i64 = 7126;
const IDS_SCENARIO_DIDNT_EXIST_ON_DISK: i64 = 7163;
const IDS_SE_MAP_NONE: i64 = 20009;
const IDS_CAMPAIGN_HAS_SCENARIO_WHICH_DIFFERS: i64 = 31847;

/// The archive's tag keys (the original's kEECampaign*Key).
const TAG_REQUIRED_CIV: &[u8] = b"RequiredCivName";
const TAG_BACKGROUND_IMAGE: &[u8] = b"BackgroundImage";
const TAG_CAMPAIGN_NAME: &[u8] = b"CampaignName";
const TAG_DESCRIPTION: &[u8] = b"CampaignDescription";
const TAG_AUTHOR_NAME: &[u8] = b"AuthorName";
const TAG_AUTHOR_EMAIL: &[u8] = b"AuthorEmail";
const TAG_PASSWORD: &[u8] = b"CampaignPassword";
const SCENARIO_LIST_KEY: &[u8] = b"ScenarioList.txt";

#[cfg(not(test))]
pub(crate) fn background_image(campaign: P) -> Vec<u8> {
    field_text(campaign, Field::Background)
}

#[cfg(not(test))]
pub(crate) fn description(campaign: P) -> Vec<u8> {
    field_text(campaign, Field::Description)
}

#[cfg(not(test))]
pub(crate) fn required_civ(campaign: P) -> Vec<u8> {
    field_text(campaign, Field::RequiredCiv)
}

fn wide_append(wide: P, value: &[u8]) {
    let value = c_string(value);
    h(O::WideAppend(&value), wide);
}

pub(crate) fn scenario_count(campaign: P) -> usize {
    CAMPAIGNS.lock().unwrap().records.get(&campaign).map_or(0, |c| c.scenarios.len())
}

pub(crate) fn scenario_at(campaign: P, index: usize) -> Vec<u8> {
    CAMPAIGNS.lock().unwrap().records.get(&campaign).and_then(|c| c.scenarios.get(index)).cloned().unwrap_or_default()
}

pub(crate) fn scenarios(campaign: P) -> Vec<Vec<u8>> {
    CAMPAIGNS.lock().unwrap().records.get(&campaign).map(|c| c.scenarios.clone()).unwrap_or_default()
}

fn replace_scenarios(campaign: P, names: Vec<Vec<u8>>) {
    if let Some(c) = CAMPAIGNS.lock().unwrap().records.get_mut(&campaign) {
        c.scenarios = names;
    }
}

#[cfg(not(test))]
pub(crate) fn replace_editor_scenarios(names: &[Vec<u8>]) {
    replace_scenarios(
        crate::campaign_host::editor_campaign(),
        names.iter().map(|name| list_name(name).to_vec()).collect(),
    );
}

/// Names are byte strings. Keep the original UWideString boundary at the first NUL.
fn list_name(value: &[u8]) -> &[u8] {
    value.split(|&b| b == 0).next().unwrap_or_default()
}

pub(crate) fn list_push(list: &mut Vec<Vec<u8>>, value: &[u8]) {
    list.push(list_name(value).to_vec());
}

fn add_media(files: &mut Vec<Vec<u8>>, file: &[u8]) {
    let name = list_name(file);
    if !files.iter().any(|item| item == name) {
        files.push(name.to_vec());
    }
}

/// `gDataPath->FindFile(UString(file), spec)`: the found spec (the caller deletes it).
fn find_data(file: &[u8]) -> Option<P> {
    let file = c_string(file);
    let mut spec: usize = 0;
    (h(O::DataPathFindFile(&file, &mut spec), 0) as i32 == ERROR_OK).then_some(spec)
}

fn data_exists(file: &[u8]) -> bool {
    let file = c_string(file);
    h(O::DataPathExists(&file), 0) != 0
}

/// `NotArchived`: the file lies outside the game's archives.
fn not_archived(file: &[u8]) -> bool {
    let file = c_string(file);
    let mut archived = false;
    h(O::ArchiveStatus(&file, &mut archived), 0);
    !archived
}

/// `ToLower` (`PlatMbsLwr`: the UTF-8 fold in place).
fn lower(text: &[u8]) -> Vec<u8> {
    let mut v = text.to_vec();
    ee_base::plat_core::utf8::map_in_place(&mut v, ee_base::plat_core::utf8::fold);
    v
}

/// `UString::Find(needle, 0)`: the first position, or the length.
fn find(text: &[u8], needle: &[u8]) -> usize {
    ee_base::ustring::find(text, needle, 0) as usize
}

/// `sprintf(*error, <string id>, args...)` (at most two `%s` arguments).
fn format_error(error: P, id: i64, args: &[&[u8]]) {
    let format = WStr::new();
    h(O::ResourceString(id), format.0);
    let first = c_string(args.first().copied().unwrap_or(b""));
    let second = c_string(args.get(1).copied().unwrap_or(b""));
    h(O::Sprintf(format.0, &first, &second), error);
}

fn resource_text(id: i64) -> Vec<u8> {
    let wide = WStr::new();
    h(O::ResourceString(id), wide.0);
    crate::gamecpp::wstr::bytes(wide.0)
}

/// The codec's text as the C++'s `UString` kept it: up to its first NUL.
fn up_to_nul(mut text: Vec<u8>) -> Vec<u8> {
    if let Some(end) = text.iter().position(|&c| c == 0) {
        text.truncate(end);
    }
    text
}

/// `EECampaign::EncryptPassword` (`UEEncryptUString` of a `UString` made from the text: capacity length + 1).
pub fn encrypt_password(password: &[u8]) -> Vec<u8> {
    let password = up_to_nul(password.to_vec());
    up_to_nul(ee_base::codec::encryption::encrypt_ustring(&password, password.len() + 1))
}

/// `EECampaign::DecryptPassword` (`UEDecryptUString`; a failed checksum still gives its text).
pub fn decrypt_password(password: &[u8]) -> Vec<u8> {
    let password = up_to_nul(password.to_vec());
    up_to_nul(ee_base::codec::encryption::decrypt_ustring(&password).0)
}

/// `GetScenarioListFile`: "Campaigns\<prefix>ScenarioList.txt".
fn scenario_list_file() -> Vec<u8> {
    cat(&[b"Campaigns\\", &text(O::ScenarioPrefix, 0), SCENARIO_LIST_KEY])
}

/// A spec of "<startup volume><directory><file>".
fn new_spec(directory: &[u8], file: &[u8]) -> P {
    let spec = h(O::SpecNew, 0) as P;
    h(O::SpecSetStartupVolume, spec);
    let directory = c_string(directory);
    h(O::SpecSetDirectory(&directory), spec);
    let file = c_string(file);
    h(O::SpecSetFile(&file), spec);
    spec
}

/// The file name a sound effect's file has on disk: as it is when it ends in .wav or .mp3, else with .wav, else
/// with .mp3; empty when none exists (`exists` answers for the data path).
pub fn sound_file(name: &[u8], exists: &mut dyn FnMut(&[u8]) -> bool) -> Vec<u8> {
    let n = name.len();
    if n > 4 && (name[n - 4..].eq_ignore_ascii_case(b".wav") || name[n - 4..].eq_ignore_ascii_case(b".mp3")) {
        return if exists(name) { name.to_vec() } else { Vec::new() };
    }
    for extension in [&b".wav"[..], b".mp3"] {
        let file = cat(&[name, extension]);
        if exists(&file) {
            return file;
        }
    }
    Vec::new()
}

/// `inPrefixed`'s file name: the prefix inserted where the sound's name starts (unchanged when it is not there).
pub fn prefixed_at(file: &[u8], name: &[u8], prefix: &[u8]) -> Vec<u8> {
    let position = find(file, name);
    if position == file.len() {
        return file.to_vec();
    }
    cat(&[&file[..position], prefix, &file[position..]])
}

/// `ListEffectSound`: a play-sound or dialogue effect's sound (.wav or .mp3, optionally prefixed) into the list
/// unless archived or listed; false with its name as the error when the sound is missing.
fn list_effect_sound(
    (ty, action, sound): (i32, i32, &[u8]),
    files: &mut Vec<Vec<u8>>,
    error: &mut Vec<u8>,
    prefixed: bool,
) -> bool {
    use ee_sim::scenario::ids::{
        EE_SCENARIO_SM_EFFECT_MEDIA, EE_SCENARIO_SM_MEDIA_ACTION_PLAY_SOUND, EE_SCENARIO_SM_MEDIA_ACTION_SEND_DIALOGUE,
    };
    if ty != EE_SCENARIO_SM_EFFECT_MEDIA
        || (action != EE_SCENARIO_SM_MEDIA_ACTION_PLAY_SOUND && action != EE_SCENARIO_SM_MEDIA_ACTION_SEND_DIALOGUE)
    {
        return true;
    }
    if sound.is_empty() {
        return true;
    }
    let name = cat(&[b"Sounds\\", sound]);
    let mut file = sound_file(&name, &mut |file| data_exists(file));
    if file.is_empty() {
        *error = cat(&[&name, b"\n"]);
        return false;
    }
    if not_archived(&file) {
        if prefixed {
            file = prefixed_at(&file, sound, &text(O::ScenarioPrefix, 0));
        }
        add_media(files, &file);
    }
    true
}

/// `ListEffectSounds`: the sounds of every effect of the scenario's saved scenario manager; the missing ones'
/// names appended to `error`.
fn list_effect_sounds(file: &[u8], files: &mut Vec<Vec<u8>>, error: &mut Vec<u8>, prefixed: bool) -> bool {
    let Ok(effects) = crate::gamecpp::persist_save::load_scenario_effects(file) else {
        return false;
    };
    let mut result = true;
    let mut missing = Vec::new();
    for (ty, action, sound) in &effects {
        if !list_effect_sound((*ty, *action, sound.as_slice()), files, &mut missing, prefixed) {
            result = false;
            error.extend_from_slice(&missing);
        }
    }
    result
}

/// Resolve a scenario header's sound and map together. Only a complete list
/// is used, but both missing names must be reported in order.
fn header_media(
    scenario: &[u8],
    names: [Vec<u8>; 2],
    prefix: Option<&[u8]>,
    find: &mut dyn FnMut(&str) -> bool,
) -> Result<Vec<Vec<u8>>, Vec<u8>> {
    use ee_sim::scenario::entry::{media_file, EE_SCENARIO_IDS_SE_MAP_NONE};
    let none = ee_base::util::strings::resource_string(EE_SCENARIO_IDS_SE_MAP_NONE).unwrap_or("");
    let prefix = prefix.map(String::from_utf8_lossy);
    let mut files = Vec::new();
    let mut missing = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let name = String::from_utf8_lossy(name);
        match media_file(&name, none, index + 1, prefix.as_deref(), find) {
            Ok(Some(file)) => files.push(file.to_ascii_lowercase().into_bytes()),
            Ok(None) => {}
            Err(first) => {
                if ee_base::ustring::tokenize(list_name(scenario), b"/.\\").len() != 3 {
                    ee_base::error::verify_bytes(
                        b"C:\\EEX\\Empire Earth\\Scenario Manager\\EESMMediaStrings.cpp",
                        182,
                        b"theTokens.size() == 3",
                    );
                }
                missing.extend_from_slice(first.as_bytes());
                missing.push(b'\n');
            }
        }
    }
    if missing.is_empty() {
        Ok(files)
    } else {
        Err(missing)
    }
}

/// `ListScenarioMedia`: a scenario's media files (lower case) and effect sounds that are not archived into the list
/// (no duplicates); false with an error naming the missing ones (or the differing scenario).
fn list_scenario_media(campaign: P, file: &[u8], files: &mut Vec<Vec<u8>>, error: P, prefixed: bool) -> bool {
    let mut media_error = Vec::new();
    let mut result = false;
    let mut media_failed = false;
    if let Some(spec) = find_data(file) {
        let header = crate::gamecpp::persist_parts::ee_gamecpp_hdr_new() as usize;
        let loaded =
            crate::gamecpp::persist_parts::ee_gamecpp_hdr_load_from_file(header as *mut c_void, spec as *mut c_void);
        if loaded == ERROR_OK {
            // Copy just the sound and map names, releasing the header before looking up files.
            let names = crate::gamecpp::persist_parts::hdr_media(header, |src| {
                [src[4].bytes().to_vec(), src[6].bytes().to_vec()]
            });
            let prefix = prefixed.then(|| text(O::ScenarioPrefix, 0));
            match header_media(file, names, prefix.as_deref(), &mut |path| data_exists(path.as_bytes())) {
                Ok(media) => {
                    for item in media {
                        if !not_archived(&item) {
                            continue;
                        }
                        add_media(files, &lower(&item));
                    }
                    result = true;
                }
                Err(missing) => {
                    media_error = missing;
                    media_failed = true;
                }
            }
            if !list_effect_sounds(file, files, &mut media_error, prefixed) {
                result = false;
                media_failed = true;
            }
        }
        crate::gamecpp::persist_parts::ee_gamecpp_hdr_delete(header as *mut core::ffi::c_void);
        h(O::SpecDelete, spec);
    }
    if !result {
        if media_failed {
            format_error(error, IDS_FILES_BELOW_ARE_USED_IN_SCENARIO, &[file]);
            wide_append(error, &cat(&[b"\n\n", &media_error]));
        } else {
            let name = field_text(campaign, Field::Name);
            format_error(error, IDS_CAMPAIGN_HAS_SCENARIO_WHICH_DIFFERS, &[&name, file]);
        }
    }
    result
}

/// `ListScenarioFiles`: every scenario file (when `add`; optionally prefixed) with its media and sounds, then the
/// background image; false at the first scenario whose files are missing.
pub fn list_scenario_files(campaign: P, files: &mut Vec<Vec<u8>>, error: P, add: bool, prefixed: bool) -> bool {
    let extension = text(O::ScenarioExtension, 0);
    let prefix = text(O::ScenarioPrefix, 0);
    let mut result = true;
    for scenario in scenarios(campaign) {
        let file = cat(&[b"Scenarios\\", &scenario, &extension]);
        if add {
            list_push(
                files,
                &if prefixed { cat(&[b"Scenarios\\", &prefix, &scenario, &extension]) } else { file.clone() },
            );
        }
        if !list_scenario_media(campaign, &file, files, error, prefixed) {
            result = false;
            break;
        }
    }
    let none = resource_text(IDS_SE_MAP_NONE);
    let background = field_text(campaign, Field::Background);
    if !background.is_empty() && background != none {
        list_push(files, &cat(&[b"Scenarios\\", if prefixed { &prefix } else { b"" }, &background]));
    }
    result
}

/// `CopyScenarioFiles`: each file of `sources` copied beside itself under the prefixed name `copies` gets (the
/// prefixed list, filled here); whether every one was copied.
fn copy_scenario_files(campaign: P, sources: &[Vec<u8>], copies: &mut Vec<Vec<u8>>) -> bool {
    let error = WStr::new();
    let mut result = false;
    if list_scenario_files(campaign, copies, error.0, true, true) {
        let mut copied = 0;
        for (k, copy) in copies.iter().enumerate() {
            let Some(source) = sources.get(k) else { break };
            let Some(spec) = find_data(source) else { break };
            let path = text(O::SpecPathText, spec);
            let position = find(&lower(&path), &lower(source)).min(path.len());
            let destination = c_string(&cat(&[&path[..position], copy]));
            let failed = h(O::SpecCopy(&destination), spec) as i32 != ERROR_OK;
            h(O::SpecDelete, spec);
            if failed {
                break;
            }
            copied += 1;
        }
        result = copied == copies.len();
    }
    result
}

/// `CreateScenarioList`: the scenario list (a scenario file name per line) written to `file` in the campaign's
/// directory; false with an error text.
fn create_scenario_list(campaign: P, file: &[u8], error: P) -> bool {
    let spec = new_spec(&field_text(campaign, Field::Directory), file);
    h(O::SpecRemove, spec);
    let mut result = h(O::SpecCreate, spec) as i32;
    if result == ERROR_OK {
        result = h(O::SpecOpenWrite, spec) as i32;
    }
    if result == ERROR_OK {
        let extension = text(O::ScenarioExtension, 0);
        for scenario in scenarios(campaign) {
            if result != ERROR_OK {
                break;
            }
            result =
                write_scenario_line(&mut ee_base::fs::CppFile(spec as *mut c_void), &cat(&[&scenario, &extension]));
        }
        if result != ERROR_OK {
            h(O::ResourceString(IDS_THERE_WAS_ERROR_WRITING_CAMPAIGN), error);
        }
    } else {
        h(O::ResourceString(IDS_COULDNT_OPEN_CAMPAIGN_FOR_WRITING), error);
    }
    let written = result == ERROR_OK && h(O::SpecClose, spec) as i32 == ERROR_OK;
    h(O::SpecDelete, spec);
    written
}

/// `SaveArchive`: the archive made of the scenario list file and the copies of every scenario file, the copies
/// deleted afterwards.
fn save_archive(campaign: P, archive: P, error: P) -> bool {
    let mut files = Vec::new();
    let mut copied = Vec::new();
    let mut result = false;
    if list_scenario_files(campaign, &mut files, error, true, false) {
        let list_file = scenario_list_file();
        if create_scenario_list(campaign, &list_file, error) {
            if copy_scenario_files(campaign, &files, &mut copied) {
                let directory = h(O::SpecNew, 0) as P;
                let path = c_string(&field_text(campaign, Field::Directory));
                h(O::SpecSetDirectory(&path), directory);
                if create_archive(
                    archive,
                    ee_base::fs::CppFile(directory as *mut c_void).as_file().as_spec(),
                    copied.iter().chain(std::iter::once(&list_file)),
                ) == ERROR_OK
                {
                    result = true;
                } else {
                    h(O::ResourceString(IDS_THERE_WAS_ERROR_WRITING_CAMPAIGN), error);
                }
                h(O::SpecDelete, directory);
            }
            if !list_file.is_empty() {
                copied.push(list_file);
            }
            for name in copied {
                if let Some(spec) = find_data(&name) {
                    h(O::SpecRemove, spec);
                    h(O::SpecDelete, spec);
                }
            }
        }
    }
    result
}

/// `EECampaign::Save`: the archive "Campaigns\<name><extension>" in the campaign's directory with its tags (the
/// password encrypted), then its files; needs a name; false with an error text.
pub fn campaign_save(campaign: P, error: P) -> bool {
    let info = campaign_info(campaign);
    if info.name.is_empty() {
        h(O::ResourceString(IDS_YOU_MUST_ENTER_NAME_FOR_YOUR_CAMPAIGN), error);
        return false;
    }
    let extension = text(O::CampaignExtension, 0);
    let spec = new_spec(&info.directory, &cat(&[b"Campaigns\\", &info.name, &extension]));
    let archive = h(O::ArchiveNew, spec) as P;
    save_tags(archive, &info);
    let result = save_archive(campaign, archive, error);
    h(O::ArchiveDelete, archive);
    h(O::SpecDelete, spec);
    result
}

/// `EECampaignFormManager::UpdateChecksum`: the chosen campaign file's checksum ("Campaigns\<name><extension>" on
/// the data path; 0 when it is missing).
#[cfg(not(test))]
pub(crate) fn campaign_checksum(campaign_name: &[u8]) -> u32 {
    let name = cat(&[campaign_name, &text(O::CampaignExtension, 0)]);
    let Some(spec) = find_data(&cat(&[b"Campaigns\\", &name])) else {
        return 0;
    };
    let mut directory = ee_base::fs::CppFile(spec as *mut c_void);
    directory.as_file_mut().as_spec_mut().file.assign_bytes(b"");
    let pattern = OwnedUString::from_bytes(list_name(&name));
    let checksum = crate::gamecpp::entry::directory_checksum(directory.as_file_mut(), pattern.as_cstr());
    h(O::SpecDelete, spec);
    checksum
}

/// The built-in campaigns (the three AoC campaigns, the demo, the tutorial: `BuiltInName`'s indices).
const BUILT_IN_CAMPAIGNS: usize = 5;

/// `EECampaignFormManager::GetBuiltInCampaign`: the expected checksum of a built-in campaign (the last that matches,
/// ignoring case), else 0.
pub fn built_in_campaign(name: &[u8]) -> u32 {
    let mut result: u32 = 0;
    for index in 0..BUILT_IN_CAMPAIGNS {
        let built_in = text(O::BuiltInName(index), 0);
        if mbs_icmp(name, &built_in) == 0 {
            result = h(O::BuiltInChecksum(index), 0) as u32;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn campaign_handles_own_independent_text_and_scenario_snapshots() {
        let first = register_campaign(b"C:\\Games\\");
        let second = register_campaign(b"");
        assert_ne!(first, second);
        assert_eq!(field_text(first, Field::Directory), b"C:\\Games\\data\\");
        assert_eq!(field_text(second, Field::Directory), b"data\\");
        set_field(first, Field::Name, "Île 灯台\0ignore".as_bytes());
        assert!(field_text(second, Field::Name).is_empty());
        let name = field_text(first, Field::Name);
        assert_eq!(name, "Île 灯台".as_bytes());
        replace_scenarios(first, vec![name.clone(), b"two".to_vec(), name.clone()]);
        assert_eq!(scenario_count(first), 3);
        assert_eq!(scenario_at(first, 2), name);
        assert!(scenario_at(first, 3).is_empty());
        let selected = scenarios(first);
        assert_eq!(selected, [name.clone(), b"two".to_vec(), name]);
        replace_scenarios(first, Vec::new());
        campaign_delete(first);
        campaign_delete(first);
        let next = register_campaign(b"");
        assert_ne!(next, first);
        assert_eq!(scenario_count(first), 0);
        assert!(scenario_at(first, 0).is_empty());
        assert_eq!(selected[1], b"two");
        set_field(first, Field::Name, b"stale");
        assert!(field_text(first, Field::Name).is_empty());
        assert!(field_text(next, Field::Name).is_empty());
        campaign_delete(second);
        campaign_delete(next);
    }

    #[test]
    fn campaign_tags_preserve_partial_load_and_optional_field_rules() {
        use crate::screens::file_archive;
        let id = register_campaign(b"");
        set_field(id, Field::Background, b"previous.jpg");
        set_field(id, Field::RequiredCiv, b"old.civ");
        set_field(id, Field::Description, b"old");
        set_field(id, Field::Password, b"previous");
        let archive = file_archive::create(None);
        file_archive::with(archive, |file| {
            file.set_tag(TAG_CAMPAIGN_NAME, b"New");
            file.set_tag(TAG_REQUIRED_CIV, b" ");
            file.set_tag(TAG_AUTHOR_NAME, b"Author");
        });
        let mut previous = b"prior tag".to_vec();
        assert_eq!(get_tag(archive, b"absent", &mut previous), ee_base::fs::status::NOT_FOUND);
        assert_eq!(previous, b"prior tag");
        assert!(!load_tags(id, archive));
        assert!(field_text(id, Field::RequiredCiv).is_empty());
        assert_eq!(field_text(id, Field::Name), b"New");
        assert_eq!(field_text(id, Field::Description), b"old");
        assert!(field_text(id, Field::AuthorName).is_empty());
        assert_eq!(field_text(id, Field::Password), b"previous");
        file_archive::with(archive, |file| {
            file.set_tag(TAG_DESCRIPTION, b"Desc");
            file.set_tag(TAG_AUTHOR_EMAIL, b"abc@def");
        });
        assert!(load_tags(id, archive));
        assert_eq!(field_text(id, Field::Background), b"previous.jpg");
        assert!(field_text(id, Field::Password).is_empty());
        file_archive::with(archive, |file| {
            file.set_tag(TAG_REQUIRED_CIV, b"player.civ");
            file.set_tag(TAG_PASSWORD, &encrypt_password(b"secret"));
            file.set_tag(TAG_BACKGROUND_IMAGE, b"new.jpg");
        });
        assert!(load_tags(id, archive));
        file_archive::delete(archive);
        assert_eq!(field_text(id, Field::AuthorEmail), b"abc@def");
        assert_eq!(field_text(id, Field::AuthorName), b"Author");
        assert_eq!(field_text(id, Field::RequiredCiv), b"player.civ");
        assert_eq!(field_text(id, Field::Password), b"secret");
        assert_eq!(field_text(id, Field::Background), b"new.jpg");
        campaign_delete(id);
    }

    #[test]
    fn campaign_metadata_round_trips_with_encrypted_password_and_blank_civilization() {
        use crate::screens::file_archive;
        let source = register_campaign(b"source");
        let destination = register_campaign(b"destination");
        let fields = [
            (Field::Name, "Île"),
            (Field::AuthorEmail, "a@example.org"),
            (Field::AuthorName, "作者"),
            (Field::Background, "bg.jpg"),
            (Field::Description, "A story"),
            (Field::Password, "secret"),
        ];
        for (field, text) in fields {
            set_field(source, field, text.as_bytes());
        }
        let archive = file_archive::create(None);
        save_tags(archive, &campaign_info(source));
        campaign_delete(source);
        file_archive::with(archive, |file| {
            assert_eq!(file.get_tag(TAG_REQUIRED_CIV), Some(b" ".as_slice()));
            assert_eq!(file.get_tag(TAG_PASSWORD), Some(encrypt_password(b"secret").as_slice()));
            assert!(file.get_tag(b"Directory").is_none());
        });
        assert!(load_tags(destination, archive));
        file_archive::delete(archive);
        for (field, text) in fields {
            assert_eq!(field_text(destination, field), text.as_bytes());
        }
        assert!(field_text(destination, Field::RequiredCiv).is_empty());
        assert_eq!(field_text(destination, Field::Directory), b"destinationdata\\");
        campaign_delete(destination);
    }

    #[test]
    fn civilization_member_is_case_insensitive_and_outlives_its_archive() {
        use crate::screens::file_archive;
        let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("ee_campaign_{}_{id}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("start.civ"), b"civilization data").unwrap();
        let native = format!("{}{}", root.display(), std::path::MAIN_SEPARATOR);
        let path = if cfg!(windows) { native } else { format!("C:{}", native.replace('/', "\\")) };
        let (volume, folder) = path.as_bytes().split_at(2);
        let mut directory = TempSpec::new();
        directory.0.volume.assign_bytes(volume);
        directory.0.directory.assign_bytes(folder);
        let mut search = EeFsPath::default();
        search.add_directory(&directory.0, true);
        let mut found = 0;
        assert_eq!(path_find_file(&search, c"missing.civ", &mut found), ee_base::fs::status::NOT_FOUND);
        assert_eq!(found, 0);
        assert_eq!(path_find_file(&search, c"start.civ", &mut found), ERROR_OK);
        assert_ne!(found, 0);
        ee_base::fs::path_obj::delete_found_file_handle(found);

        let mut target = TempSpec::clone_from(&directory.0);
        target.0.file.assign_bytes(b"progress.ssa");
        let archive = file_archive::create(Some(&target.0));
        assert_eq!(create_archive(archive, &directory.0, &[b"start.civ".to_vec()]), ERROR_OK);
        assert_eq!(file_archive::with(archive, |file| file.open()), ERROR_OK);
        assert_eq!(archive_member(archive, c"missing.civ").err(), Some(ee_base::fs::status::NOT_FOUND));
        let member = archive_member(archive, c"START.CIV").unwrap();
        file_archive::delete(archive);
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(member.contents(), b"civilization data");
    }

    #[test]
    fn archive_members_retain_order_duplicates_and_the_original_nul_boundary() {
        let names = [b"prefix\\one.civ\0tail".to_vec(), b"two.civ".to_vec(), b"two.civ".to_vec()];
        let members = archive_names(&names);
        drop(names);
        assert_eq!(
            members.iter().map(|name| name.bytes()).collect::<Vec<_>>(),
            [b"prefix\\one.civ".as_slice(), b"two.civ", b"two.civ"]
        );
    }

    #[test]
    fn scenario_lines_round_trip_and_ignore_an_incomplete_last_record() {
        let mut file = ee_base::fs::EeFsMemFile::new(8, true, 1);
        for name in ["灯台.scn", "two.scn\0tail", ""] {
            assert_eq!(write_scenario_line(&mut file, name.as_bytes()), ERROR_OK);
        }
        // Four bytes promised, only two present.
        assert_eq!(file.write(&[4, 0, 0, 0, b'x', b'y']), (ERROR_OK, 6));
        assert_eq!(file.set_position(0, 0), ERROR_OK);
        for name in ["灯台.scn", "two.scn", ""] {
            assert_eq!(read_scenario_line(&mut file).as_deref(), Some(name.as_bytes()));
        }
        assert_eq!(read_scenario_line(&mut file), None);
    }

    #[test]
    fn campaign_names_preserve_order_duplicates_and_character_boundaries() {
        let mut scenarios = Vec::new();
        for line in ["灯台.scn", "Été.scn", "灯台.scn", ".scn", "x.scn\0ignored"] {
            list_push(&mut scenarios, scenario_stem(line.as_bytes()));
        }
        assert_eq!(scenarios, ["灯台", "Été", "灯台", ".scn", "x"].map(|s| s.as_bytes().to_vec()));
    }

    #[test]
    fn scenario_header_keeps_sound_before_map_and_reports_all_missing_files() {
        let names = [b"Voice".to_vec(), b"Island".to_vec()];
        let scenario = b"Scenarios\\test.scn";
        let files = header_media(scenario, names.clone(), Some(b"Pre_"), &mut |path| {
            matches!(path, "Sounds\\Voice.mp3" | "Scenarios\\Island.jpg")
        });
        assert_eq!(files, Ok(vec![b"sounds\\pre_voice.mp3".to_vec(), b"scenarios\\pre_island.jpg".to_vec()]));
        assert_eq!(header_media(scenario, names, None, &mut |_| false), Err(b"Voice.wav\nIsland.jpg\n".to_vec()));
    }

    #[test]
    fn media_is_unique_by_exact_name_up_to_the_terminator() {
        let mut files = vec![b"voice.wav".to_vec()];
        add_media(&mut files, b"voice.wav\0suffix");
        add_media(&mut files, b"Voice.wav");
        add_media(&mut files, b"\xff.mp3");
        add_media(&mut files, b"\xff.mp3");
        assert_eq!(files, [b"voice.wav".to_vec(), b"Voice.wav".to_vec(), b"\xff.mp3".to_vec()]);
    }

    #[test]
    fn a_sound_is_found_as_named_or_with_an_extension() {
        let have = |names: &'static [&'static [u8]]| move |file: &[u8]| names.contains(&file);
        assert_eq!(sound_file(b"Sounds/a.WAV", &mut have(&[b"Sounds/a.WAV"])), b"Sounds/a.WAV");
        assert_eq!(sound_file(b"Sounds/a.mp3", &mut have(&[])), b"");
        assert_eq!(sound_file(b"Sounds/a", &mut have(&[b"Sounds/a.wav", b"Sounds/a.mp3"])), b"Sounds/a.wav");
        assert_eq!(sound_file(b"Sounds/a", &mut have(&[b"Sounds/a.mp3"])), b"Sounds/a.mp3");
        assert_eq!(sound_file(b"Sounds/a", &mut have(&[])), b"");
        // four characters or fewer never count as an extension
        assert_eq!(sound_file(b".wav", &mut have(&[b".wav.wav"])), b".wav.wav");
    }

    #[test]
    fn the_prefix_goes_where_the_name_starts() {
        assert_eq!(prefixed_at(b"Sounds/a.wav", b"a", b"Pre_"), b"Sounds/Pre_a.wav");
        assert_eq!(prefixed_at(b"Sounds/b.wav", b"x", b"Pre_"), b"Sounds/b.wav");
        assert_eq!(find(b"abcabc", b"c"), 2);
        assert_eq!(find(b"abc", b"d"), 3);
    }

    #[test]
    fn a_password_survives_its_encryption() {
        for password in [&b"secret"[..], b"a", b"Pass word 123"] {
            let encrypted = encrypt_password(password);
            assert_ne!(encrypted, password);
            assert_eq!(decrypt_password(&encrypted), password);
        }
    }

    #[test]
    fn lower_folds_as_platmbslwr() {
        assert_eq!(lower(b"Scenarios/ABC.Scn"), b"scenarios/abc.scn");
    }

    use super::*;

    #[test]
    fn atoi_reads_as_the_c_runtime() {
        assert_eq!(atoi(b"  42x"), 42);
        assert_eq!(atoi(b"-7"), -7);
        assert_eq!(atoi(b"+3"), 3);
        assert_eq!(atoi(b"abc"), 0);
        assert_eq!(atoi(b""), 0);
    }

    #[test]
    fn keys_and_tags_are_the_sprintf_texts() {
        assert_eq!(make_key(b"Camp", b"Scen 1", 0xffff_ffff), b"Camp.Scen 1.-1".to_vec());
        assert_eq!(make_key(b"A", b"B", 12), b"A.B.12".to_vec());
        assert_eq!(indexed(SCENARIO_NAME_KEY, 7), b"ScenarioName007".to_vec());
        assert_eq!(indexed(NUM_CIV_POINTS_AVAILABLE_KEY, 1234), b"NumCivPointsAvailable1234".to_vec());
    }

    #[test]
    fn a_new_progress_is_empty() {
        let p = EeCampaignProgress::default();
        assert!(p.completed.is_empty() && p.points.is_empty() && p.count == 0);
    }
}
