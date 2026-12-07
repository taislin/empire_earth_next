//! The game options' plain members (`EEGameOptions`, `EEGameOptionsPlayer`; ee/EEGameOptions.h) as the records
//! the C++ classes derive from. Their bodies are ee_game's (app game_options.rs, which re-exports them); the records
//! are here so the simulation reads the options through the world's view (`WorldView::game_options`).

#![allow(non_snake_case)]

/// `EEGameOptionsPlayer`'s plain members (its name stays a C++ `UWideString`), in the class's order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeAppOptionsPlayerFields {
    /// 0/1 human, 2 computer, 3 closed
    pub mType: u32,
    pub mLoadedType: i32,
    /// the lobby's ping meter
    pub mPing: f32,
    /// the slot index
    pub mSlot: u32,
    pub mColor: u32,
    pub mTeam: u32,
    pub mStartingCitizens: u32,
    /// a transfer in progress when > 0
    pub mTransferID: u32,
    pub mIsLocal: bool,
    pub mIsReady: bool,
    pub mB36: bool,
    /// a computer slot's engine choice (ee/EECPEngine.h: 0 classic, 1 random, 2 + k the manifest's entry k)
    pub mEngine: u32,
}

/// `EEGameOptions`' plain members (the slots, strings and lock stay C++), in the class's order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeAppOptionsFields {
    pub mGameSpeed: u32,
    /// 0 new game, 1 scenario, 2 saved game ... (< `load_types`)
    pub mLoadType: u32,
    pub mMapSize: u32,
    pub mEpochStart: i32,
    pub mEpochEnd: i32,
    pub mVariant: u32,
    pub mResources: u32,
    pub mUnitLimit: u32,
    pub mWondersForVictory: u32,
    pub mDifficulty: u32,
    pub mCampaignChecksum: u32,
    pub mVictory: bool,
    pub mLockTeams: bool,
    pub mLockSpeed: bool,
    pub mRevealMap: bool,
    pub mCheatCodes: bool,
    pub mRecordGames: bool,
    pub mAllowCustomCivs: bool,
    pub mB407: bool,
    pub mIsMultiplayer: bool,
    pub mIsScenarioGame: bool,
}
