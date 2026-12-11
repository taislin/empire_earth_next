//! The forms' managers (`UIFormManager`'s kinds, lle/UIFormManager.h; LLE/UI round 13): the scenario intro's
//! (`EEUISCIFormManager`, [`EeScreensSciForm`]) and the campaign selection's ([`EeScreensCampaignForm`]) are Rust-made
//! whole, the game room's is ee_won_lobby wonfront.rs's,
//! the post-game summary's ee_ui's (its kind word alone). A form deletes its manager by the kind word in the
//! original's vtable slot ([`ee_screens_form_manager_delete`], ee_ui lle_chains.rs `form_manager_delete`).
#![cfg_attr(test, allow(dead_code))]

use core::ffi::c_void;

use ee_base::ustring::EeUWideStringObj;

use crate::screens::hud_fields::EeScreensSciFormFields;

/// `kUIFormManagerScenarioIntro`.
const FORM_MANAGER_SCENARIO_INTRO: usize = 2;
/// `kUIFormManagerCampaign`.
const FORM_MANAGER_CAMPAIGN: usize = 3;

/// `EESMMediaStrings`' strings in its order (ee/EESMMediaStrings.h).
const MEDIA_HINTS: usize = 1;
const MEDIA_HISTORY: usize = 2;
const MEDIA_SOUND: usize = 4;
const MEDIA_INSTRUCTIONS: usize = 5;
const MEDIA_MAP: usize = 6;

/// `EEUISCIFormManager`, the scenario intro form's manager, whole (LLE/UI round 13: Rust-made, the C++ class gone):
/// its kind word, its flags and open files, and its copy of the scenario's media strings.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeScreensSciForm {
    /// `kUIFormManagerScenarioIntro` (the original's vtable slot)
    pub mKind: usize,
    pub mFields: EeScreensSciFormFields,
    /// `EESMMediaStrings mMediaStrings`: its seven handles in its order (aftermath, hints, history, movie, sound,
    /// instructions, map; the C++ reads them as the class)
    pub mMediaStrings: [EeUWideStringObj; 7],
}

/// `EECampaignFormManager`, the campaign scenario selection form's manager, whole (LLE/UI round 13: Rust-made, the
/// C++ class gone): its kind word, its campaign (a C++ `EECampaign`, ee/EECampaignFormManager.h, made and deleted by
/// the game's host; it was the class's member), its four texts and three values.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeScreensCampaignForm {
    /// `kUIFormManagerCampaign` (the original's vtable slot)
    pub mKind: usize,
    /// the campaign chosen (`EECampaign*`)
    pub mCampaign: *mut c_void,
    pub mDescription: EeUWideStringObj,
    pub mCampaignName: EeUWideStringObj,
    pub mScenarioName: EeUWideStringObj,
    pub mFirstScenario: EeUWideStringObj,
    /// (`gDifficultyLevel` as made; the CSSE's SelectDifficultyLevel)
    pub mDifficultyLevel: i32,
    /// (0 as made; UpdateChecksum; GetBuiltInCampaign's value must match)
    pub mChecksum: u32,
    /// (cleared when a custom campaign is picked; the learning campaign sets it: the CSSE then lists every scenario)
    pub mAllScenariosOpen: bool,
}

/// `EECampaignFormManager`, owned: no form holds it (the campaign scenario selection screen is model-backed), so the
/// screens' runtime does, from its first use until the UI manager goes (`iced_ui::campaign_form_manager`), as the
/// form that held it did. It is the crate's owner of a game object ([`crate::gamecpp::OwnedPtr`]): dropping it is
/// `~EECampaignFormManager` (its campaign and texts).
#[cfg(not(test))]
pub(crate) struct CampaignManager(crate::gamecpp::OwnedPtr);

#[cfg(not(test))]
impl CampaignManager {
    /// `new EECampaignFormManager`: an empty campaign, empty texts, the current difficulty, no checksum.
    pub(crate) fn new() -> Self {
        let text = || EeUWideStringObj { rec: ee_base::ustring::ee_uwstring_new() };
        let m = Box::new(EeScreensCampaignForm {
            mKind: FORM_MANAGER_CAMPAIGN,
            mCampaign: crate::gamecpp::h(crate::gamecpp::O::CampaignNew, 0, &[]) as usize as *mut c_void,
            mDescription: text(),
            mCampaignName: text(),
            mScenarioName: text(),
            mFirstScenario: text(),
            mDifficultyLevel: crate::gamecpp::global_objects::with_pref(|p| p.mComputerPlayerDifficultyLevel),
            mChecksum: 0,
            mAllScenariosOpen: false,
        });
        CampaignManager(crate::gamecpp::OwnedPtr::new(Box::into_raw(m) as usize, campaign_delete))
    }

    /// The manager as the game's calls take it (`EECampaignFormManager*`; it stays where it is while it lives).
    pub(crate) fn as_ptr(&self) -> *mut EeScreensCampaignForm {
        self.0 .0 as *mut EeScreensCampaignForm
    }
}

/// `delete m` (`~EECampaignFormManager`: its campaign and texts): [`CampaignManager`]'s drop, of the manager its
/// `new` made.
#[cfg(not(test))]
fn campaign_delete(m: usize) {
    // SAFETY: `m` is the box `CampaignManager::new` made, dropped once with its owner
    let mut m = unsafe { Box::from_raw(m as *mut EeScreensCampaignForm) };
    crate::gamecpp::h(crate::gamecpp::O::CampaignDelete, m.mCampaign as usize, &[]);
    for s in [&mut m.mDescription, &mut m.mCampaignName, &mut m.mScenarioName, &mut m.mFirstScenario] {
        // SAFETY: the manager's own strings, not used again
        unsafe { s.free() };
    }
}

/// The manager `m`.
///
/// # Safety
/// `m` is a live manager [`sci_new`] made.
unsafe fn sci<'a>(m: usize) -> &'a mut EeScreensSciForm {
    // SAFETY: the contract
    unsafe { &mut *(m as *mut EeScreensSciForm) }
}

/// The manager's record (its flags and files).
pub(crate) fn sci_fields<'a>(m: usize) -> &'a mut EeScreensSciFormFields {
    // SAFETY: the scenario intro's live manager (the shims' contract)
    unsafe { &mut sci(m).mFields }
}

/// `new EEUISCIFormManager`: empty strings, no files, every flag cleared (its constructor's `Clear`).
pub(crate) fn sci_new() -> usize {
    let m = EeScreensSciForm {
        mKind: FORM_MANAGER_SCENARIO_INTRO,
        mFields: EeScreensSciFormFields {
            mBA0: false,
            mIsInGame: false,
            mIsLoadingFromGame: false,
            mIsCampaign: false,
            mScrollBriefingToEnd: false,
            mMap: core::ptr::null_mut(),
            mFile: core::ptr::null_mut(),
            mSound: core::ptr::null_mut(),
        },
        mMediaStrings: core::array::from_fn(|_| EeUWideStringObj { rec: ee_base::ustring::ee_uwstring_new() }),
    };
    Box::into_raw(Box::new(m)) as usize
}

/// `delete m` (`~EEUISCIFormManager`: `DeleteObjects`, then the strings).
///
/// # Safety
/// `m` is a manager [`sci_new`] made, not used again.
#[cfg(not(test))]
unsafe fn sci_free(m: usize) {
    crate::screens::sci_calls::ffi::ee_screens_sci_delete_objects(m);
    // SAFETY: the contract
    let mut m = unsafe { Box::from_raw(m as *mut EeScreensSciForm) };
    for s in &mut m.mMediaStrings {
        // SAFETY: the manager's own strings
        unsafe { s.free() };
    }
}

/// A media string's text out.
fn media_out(m: usize, which: usize, out: crate::screens::game_cpp::EeScreensShimOut) {
    // SAFETY: the live manager (the shims' contract)
    let s = unsafe { &sci(m).mMediaStrings[which] };
    crate::screens::str_direct::out_wide(out, s.rec);
}

/// Whether a media string has text.
fn media_has(m: usize, which: usize) -> bool {
    // SAFETY: the live manager (the shims' contract)
    unsafe { !sci(m).mMediaStrings[which].bytes().is_empty() }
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
    let f = sci_fields(intro());
    crate::screens::fs_direct::spec_delete(f.mFile as usize);
    f.mFile = spec as *mut c_void;
}

/// `EEScreensMedia::Prefix(EEUISCIFormManager::Get()->mMediaStrings)`: the sound's and the map's names below the
/// campaign's scenario prefix (`gU52A280 + name`).
#[cfg(not(test))]
pub(crate) fn uh_intro_media_prefix() {
    let mut prefix = Vec::new();
    crate::screens::str_direct::scenario_prefix(crate::screens::game_cpp::EeScreensShimOut::of(&mut prefix));
    // SAFETY: the live manager
    let m = unsafe { sci(intro()) };
    for which in [MEDIA_SOUND, MEDIA_MAP] {
        let s = &mut m.mMediaStrings[which];
        let text: Vec<u8> = prefix.iter().chain(s.bytes()).copied().chain([0]).collect();
        // SAFETY: the manager's own string; a C string
        unsafe { ee_base::ustring::ee_uwstring_assign_text(s.rec, text.as_ptr().cast::<core::ffi::c_char>()) };
    }
}

/// `EEOpenSaveGameFile(UString(name), directory, (FSFileSpec*&)slot)`.
#[cfg(not(test))]
fn open_into(name: crate::screens::game_cpp::EeScreensShimText, directory: &[u8], slot: &mut *mut c_void) -> i64 {
    use crate::screens::game_cpp::{Cpp, EeScreensShimPtrOut, EeScreensShimText, Ffi};
    let mut spec = *slot as usize;
    let r = Ffi.open_save_game_file(name, EeScreensShimText::of(directory), EeScreensShimPtrOut(&mut spec));
    *slot = spec as *mut c_void;
    r as i64
}
/// `EEOpenSaveGameFile(name, "Scenarios\\", m->mMap)`.
#[cfg(not(test))]
pub(crate) fn sci_open_map(m: usize, name: crate::screens::game_cpp::EeScreensShimText) -> i64 {
    open_into(name, b"Scenarios\\", &mut sci_fields(m).mMap)
}
/// `EEOpenSaveGameFile(name, "Scenarios\\", m->mFile)`.
#[cfg(not(test))]
pub(crate) fn sci_open_file(m: usize, name: crate::screens::game_cpp::EeScreensShimText) -> i64 {
    open_into(name, b"Scenarios\\", &mut sci_fields(m).mFile)
}
/// `EEOpenSaveGameFile(name, "Sounds\\", m->mSound)`.
#[cfg(not(test))]
pub(crate) fn sci_open_sound(m: usize, name: crate::screens::game_cpp::EeScreensShimText) -> i64 {
    open_into(name, b"Sounds\\", &mut sci_fields(m).mSound)
}

/// `FSDeleteFile(m->mMap)`, `->mFile`, `->mSound`.
#[cfg(not(test))]
pub(crate) fn sci_delete_map(m: usize) {
    crate::screens::fs_direct::spec_delete(sci_fields(m).mMap as usize)
}
#[cfg(not(test))]
pub(crate) fn sci_delete_file(m: usize) {
    crate::screens::fs_direct::spec_delete(sci_fields(m).mFile as usize)
}
#[cfg(not(test))]
pub(crate) fn sci_delete_sound(m: usize) {
    crate::screens::fs_direct::spec_delete(sci_fields(m).mSound as usize)
}

/// The form's manager `m` deleted by its kind (ee_ui lle_chains.rs `form_manager_delete`'s, for every kind but the
/// post-game summary's; the campaign scenario selection's is no form's: [`CampaignManager`]).
///
/// # Safety
/// `m` is a live form manager the form owned, not used again.
#[cfg(not(test))]
pub unsafe fn ee_screens_form_manager_delete(m: usize) {
    // SAFETY: the kind word at 0 (every manager's)
    match unsafe { *(m as *const usize) } {
        // SAFETY: the contract (the kind names the maker)
        FORM_MANAGER_SCENARIO_INTRO => unsafe { sci_free(m) },
        ee_won_lobby::wonfront::GAMES_MANAGER_KIND => unsafe {
            ee_won_lobby::wonfront::ee_won_front_games_manager_free(m as *mut c_void)
        },
        _ => {}
    }
}
