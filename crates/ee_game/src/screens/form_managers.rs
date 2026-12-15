//! Campaign and scenario introduction managers owned by the screens runtime.
#![cfg_attr(test, allow(dead_code))]

use std::collections::BTreeMap;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

use crate::screens::hud_fields::EeScreensSciFormFields;

/// `EESMMediaStrings`' strings in its order (ee/EESMMediaStrings.h).
const MEDIA_HINTS: usize = 1;
const MEDIA_HISTORY: usize = 2;
const MEDIA_SOUND: usize = 4;
const MEDIA_INSTRUCTIONS: usize = 5;
const MEDIA_MAP: usize = 6;

/// Scenario introduction flags, open files and copied media names.
#[derive(Default)]
#[allow(non_snake_case)]
pub struct EeScreensSciForm {
    pub mFields: EeScreensSciFormFields,
    /// Aftermath, hints, history, movie, sound, instructions and map.
    pub mMediaStrings: [Vec<u8>; 7],
}

static INTRO_FORMS: Mutex<BTreeMap<usize, EeScreensSciForm>> = Mutex::new(BTreeMap::new());

/// The campaign picker and the post-game summary share this mailbox-owned
/// selection. The game holds the campaign itself by handle for archive I/O.
pub(crate) struct CampaignManager {
    pub(crate) campaign: crate::gamecpp::OwnedPtr,
    pub(crate) description: Vec<u8>,
    pub(crate) campaign_name: Vec<u8>,
    pub(crate) scenario_name: Vec<u8>,
    pub(crate) first_scenario: Vec<u8>,
    pub(crate) difficulty: i32,
    pub(crate) checksum: u32,
    pub(crate) all_scenarios_open: bool,
}

impl CampaignManager {
    #[cfg(not(test))]
    pub(crate) fn new() -> Self {
        Self {
            campaign: crate::gamecpp::OwnedPtr::new(crate::gamecpp::campaign_new(), crate::gamecpp::campaign_delete),
            description: Vec::new(),
            campaign_name: Vec::new(),
            scenario_name: Vec::new(),
            first_scenario: Vec::new(),
            difficulty: crate::gamecpp::global_objects::with_pref(|p| p.mComputerPlayerDifficultyLevel),
            checksum: 0,
            all_scenarios_open: false,
        }
    }

    /// Match the wide-string assignment boundary of the campaign file format.
    pub(super) fn text(bytes: &[u8]) -> Vec<u8> {
        bytes.split(|&b| b == 0).next().unwrap_or_default().to_vec()
    }
}

#[test]
fn campaign_text_copies_the_first_string_without_reencoding() {
    assert_eq!(CampaignManager::text("Île 灯台\0discard".as_bytes()), "Île 灯台".as_bytes());
    assert_eq!(CampaignManager::text(b"\0discard"), b"");
    assert_eq!(CampaignManager::text(b"abc"), b"abc");
}

/// Borrow the live intro manager only for a local record operation. File and host
/// calls can reenter the manager, so run those between borrows.
pub(crate) fn with_sci<R>(m: usize, f: impl FnOnce(&mut EeScreensSciForm) -> R) -> R {
    let mut forms = INTRO_FORMS.lock().unwrap();
    f(forms.get_mut(&m).expect("missing scenario intro manager"))
}

pub(crate) fn with_sci_fields<R>(m: usize, f: impl FnOnce(&mut EeScreensSciFormFields) -> R) -> R {
    with_sci(m, |form| f(&mut form.mFields))
}

/// Mailbox owner of an intro form. Shims refer to the form by a non-reusing ID.
pub(crate) struct SciManager(usize);

impl SciManager {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let id =
            NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1)).expect("intro IDs exhausted");
        INTRO_FORMS.lock().unwrap().insert(id, EeScreensSciForm::default());
        Self(id)
    }

    pub(crate) fn handle(&self) -> usize {
        self.0
    }
}

impl Drop for SciManager {
    fn drop(&mut self) {
        // File deletion reenters the form. Keep it registered and unlocked until done.
        #[cfg(not(test))]
        crate::screens::sci_calls::ffi::ee_screens_sci_delete_objects(self.0);
        INTRO_FORMS.lock().unwrap().remove(&self.0);
    }
}

#[test]
fn intro_handles_keep_media_separate_and_expire_with_their_owner() {
    let first = SciManager::new();
    let other = SciManager::new();
    let id = first.handle();
    with_sci(id, |form| form.mMediaStrings[MEDIA_SOUND] = b"music".to_vec());
    assert!(media_has(id, MEDIA_SOUND));
    drop(first);
    assert!(!INTRO_FORMS.lock().unwrap().contains_key(&id));
    assert!(!media_has(other.handle(), MEDIA_SOUND));
    assert_ne!(id, SciManager::new().handle());
}

/// A media string's text out.
fn media_out(m: usize, which: usize, out: crate::screens::game_cpp::EeScreensShimOut) {
    with_sci(m, |form| out.0.extend_from_slice(&form.mMediaStrings[which]));
}

/// Whether a media string has text.
fn media_has(m: usize, which: usize) -> bool {
    with_sci(m, |form| !form.mMediaStrings[which].is_empty())
}

/// `EEShimOut(out, m->MapFileName())`.
pub(crate) fn sci_map_name(m: usize, out: crate::screens::game_cpp::EeScreensShimOut) {
    media_out(m, MEDIA_MAP, out)
}
/// `EEShimOut(out, m->SoundFileName())`.
pub(crate) fn sci_sound_name(m: usize, out: crate::screens::game_cpp::EeScreensShimOut) {
    media_out(m, MEDIA_SOUND, out)
}
/// `m->mMediaStrings.GetSection(3).GetLength() > 0` (the instructions).
pub(crate) fn sci_has_instructions(m: usize) -> bool {
    media_has(m, MEDIA_INSTRUCTIONS)
}
/// `GetSection(0)` (the hints).
pub(crate) fn sci_has_hints(m: usize) -> bool {
    media_has(m, MEDIA_HINTS)
}
/// `GetSection(2)` (the history).
pub(crate) fn sci_has_history(m: usize) -> bool {
    media_has(m, MEDIA_HISTORY)
}

/// The scenario intro's manager (`EEUISCIFormManager::Get()`).
#[cfg(not(test))]
fn intro() -> usize {
    crate::screens::sci_calls::ffi::ee_screens_sci_get()
}

/// `EEShimOut(out, UWideString(EEUISCIFormManager::Get()->GetBriefing()))` (the instructions).
#[cfg(not(test))]
pub(crate) fn gt_intro_briefing(out: crate::screens::game_cpp::EeScreensShimOut) {
    media_out(intro(), MEDIA_INSTRUCTIONS, out)
}
/// `GetHints()`.
#[cfg(not(test))]
pub(crate) fn gt_intro_hints(out: crate::screens::game_cpp::EeScreensShimOut) {
    media_out(intro(), MEDIA_HINTS, out)
}
/// `GetHistory()`.
#[cfg(not(test))]
pub(crate) fn gt_intro_history(out: crate::screens::game_cpp::EeScreensShimOut) {
    media_out(intro(), MEDIA_HISTORY, out)
}

/// `EEUISCIFormManager::Get()->SetFile(spec)`: the scenario file it owns replaced (the old one deleted).
#[cfg(not(test))]
pub(crate) fn intro_set_file(spec: usize) {
    let m = intro();
    sci_delete_file(m);
    with_sci_fields(m, |f| f.mFile = spec);
}

/// `EEScreensMedia::Prefix(EEUISCIFormManager::Get()->mMediaStrings)`: the sound's and the map's names below the
/// campaign's scenario prefix (`gU52A280 + name`).
#[cfg(not(test))]
pub(crate) fn uh_intro_media_prefix() {
    let mut prefix = Vec::new();
    crate::screens::str_direct::scenario_prefix(crate::screens::game_cpp::EeScreensShimOut::of(&mut prefix));
    with_sci(intro(), |form| prefix_media(&mut form.mMediaStrings, &prefix));
}

fn prefix_media(strings: &mut [Vec<u8>; 7], prefix: &[u8]) {
    for which in [MEDIA_SOUND, MEDIA_MAP] {
        let s = &mut strings[which];
        *s = CampaignManager::text(&[prefix, s.as_slice()].concat());
    }
}

/// `EEOpenSaveGameFile(UString(name), directory, (FSFileSpec*&)slot)`.
#[cfg(not(test))]
fn open_into(
    m: usize,
    name: crate::screens::game_cpp::EeScreensShimText,
    directory: &[u8],
    slot: fn(&mut EeScreensSciFormFields) -> &mut usize,
) -> i64 {
    use crate::screens::game_cpp::{Cpp, EeScreensShimPtrOut, EeScreensShimText, Ffi};
    let mut spec = with_sci_fields(m, |f| *slot(f));
    let r = Ffi.open_save_game_file(name, EeScreensShimText::of(directory), EeScreensShimPtrOut(&mut spec));
    with_sci_fields(m, |f| *slot(f) = spec);
    r as i64
}
/// `EEOpenSaveGameFile(name, "Scenarios\\", m->mMap)`.
#[cfg(not(test))]
pub(crate) fn sci_open_map(m: usize, name: crate::screens::game_cpp::EeScreensShimText) -> i64 {
    open_into(m, name, b"Scenarios\\", |f| &mut f.mMap)
}
/// `EEOpenSaveGameFile(name, "Scenarios\\", m->mFile)`.
#[cfg(not(test))]
pub(crate) fn sci_open_file(m: usize, name: crate::screens::game_cpp::EeScreensShimText) -> i64 {
    open_into(m, name, b"Scenarios\\", |f| &mut f.mFile)
}
/// `EEOpenSaveGameFile(name, "Sounds\\", m->mSound)`.
#[cfg(not(test))]
pub(crate) fn sci_open_sound(m: usize, name: crate::screens::game_cpp::EeScreensShimText) -> i64 {
    open_into(m, name, b"Sounds\\", |f| &mut f.mSound)
}

/// `FSDeleteFile(m->mMap)`, `->mFile`, `->mSound`.
#[cfg(not(test))]
pub(crate) fn sci_delete_map(m: usize) {
    let file = with_sci_fields(m, |f| core::mem::take(&mut f.mMap));
    crate::screens::fs_direct::spec_delete(file);
}
#[cfg(not(test))]
pub(crate) fn sci_delete_file(m: usize) {
    let file = with_sci_fields(m, |f| core::mem::take(&mut f.mFile));
    crate::screens::fs_direct::spec_delete(file);
}
#[cfg(not(test))]
pub(crate) fn sci_delete_sound(m: usize) {
    let file = with_sci_fields(m, |f| core::mem::take(&mut f.mSound));
    crate::screens::fs_direct::spec_delete(file);
}

#[test]
fn media_prefix_only_changes_the_sound_and_map_names() {
    let mut strings = core::array::from_fn(|_| b"original".to_vec());
    strings[MEDIA_MAP] = "東京".as_bytes().to_vec();
    strings[MEDIA_SOUND].clear();
    prefix_media(&mut strings, b"folder/");
    assert_eq!(strings[MEDIA_SOUND], b"folder/");
    assert_eq!(strings[MEDIA_MAP], "folder/東京".as_bytes());
    assert_eq!(strings[MEDIA_INSTRUCTIONS], b"original");
}
