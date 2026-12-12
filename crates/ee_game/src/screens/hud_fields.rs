//! The game UI classes' members as Rust records the C++ classes derive from (UI lane round 15), under their C++
//! names: the plain values as they were, the C++ objects as untyped pointers the C++ casts at its uses (the
//! pattern of `EeScreensMainFormFields`, main_form_fields.rs). Each record is the class's second base, made zero by
//! the class's constructor.

#![allow(non_snake_case)]

use core::ffi::c_void;

/// `EEUISCIFormManager`'s flags and its open files (ee/EEUISCIFormManager.h).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeScreensSciFormFields {
    /// (Clear)
    pub mBA0: bool,
    /// the in-game LoadScenario clears it; SIE Back closes the form
    pub mIsInGame: bool,
    /// and sets this one; SIE Start posts the saved game
    pub mIsLoadingFromGame: bool,
    /// the CSSE StartScenario sets it: a campaign scenario
    pub mIsCampaign: bool,
    /// SIE Open sets it, Briefing scrolls to the end and clears it
    pub mScrollBriefingToEnd: bool,
    /// the open files, `FSFileSpec*` (the C++ casts them at its uses): the map picture (OpenMap), the scenario
    /// (SetFile, OpenScenario), the sound (OpenSound)
    pub mMap: *mut c_void,
    pub mFile: *mut c_void,
    pub mSound: *mut c_void,
}

/// The UI manager's call record's pointers (the C++ `EEUIManagerCall` derives from it; StartScenarioEditor's two
/// names follow).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeScreensManagerCallObjects {
    pub mManager: *mut c_void,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeScreensStatusBoxCallObjects {
    pub mBox: *mut c_void,
    pub mUnit: *mut c_void,
    pub mComplex: *mut c_void,
}
