//! State owned by the scenario introduction and HUD status box.

#![allow(non_snake_case)]

/// `EEUISCIFormManager`'s flags and its open files (ee/EEUISCIFormManager.h).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    /// Open file handles (zero if closed) for the map picture (OpenMap), the scenario
    /// (SetFile, OpenScenario), the sound (OpenSound)
    pub mMap: usize,
    pub mFile: usize,
    pub mSound: usize,
}

#[derive(Clone, Debug, Default)]
pub struct EeScreensStatusBoxCallObjects {
    pub mBox: super::main_form_fields::StatusFields,
    pub mUnit: Option<ee_sim::ids::UnitId>,
    pub mComplex: Option<ee_sim::ids::UnitId>,
}
