//! The records C++ classes derive from or embed (the data records pass, docs/progress/headers.md "How to add a
//! record"). Their C declarations, and those of the types they name, go to `include/rust/won_lobby/records.h`
//! (xtask split.rs), a header that declares no function, so a class header that includes only it is not rebuilt
//! by a change to a function. A record is listed here by a `pub use` of its definition, or defined here.
#![allow(non_snake_case)]

pub use crate::modelobj::EeWonModelCursor;

// ---- the WON front end's plain records (R6 WON lobby and network round 42): `EEWonNetGameInfo`'s numbers and the
// three list boxes' lines (ee/EEUICWonNet*Box.h); each C++ class derives from its record (its first and only base,
// so the object's address is the record's); wonnet.rs and wonfront.rs read and write the fields

/// `EEWonNetGameInfo`'s numbers (the original's +0x3c..+0x4c, after the three texts).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonNetInfoFields {
    pub mHumans: u32,
    /// humans and computers
    pub mPlayers: u32,
    pub mHostClientId: u32,
    /// bit 0 open (Start clears it), bit 1 firewalled (EEWonNet::mIsBehindFirewall)
    pub mFlags: u32,
    pub mRoomGroupId: u16,
}

/// A games box line's numbers and flags (`EEUICWNGBLine`, the original's +0x14..+0x1e, after the name).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonFrontGamesFields {
    /// EEAWonNet::Virtual4 0x564a: the action's mL84
    pub mHumans: i32,
    /// likewise mL88
    pub mPlayers: i32,
    /// joining asks for the password first
    pub mHasPassword: bool,
    pub mIsPrivate: bool,
    /// joining shows message 0x8023
    pub mIsInProgress: bool,
}

/// A rooms box line's counts (`EEUICWNRBLine`, the original's +0x28 and +0x2c, after the name and description).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonFrontRoomsFields {
    /// the action's mL84
    pub mNumPlayers: i32,
    /// the action's mL8C
    pub mNumGames: i32,
}

/// A stat box line's eight dwords (`EEUICWNSBStat`, the original's +0x14..+0x30, after the text: DrawTextA prints
/// +0x14..+0x2c with "%ld", the percentages +0x20/+0x24/+0x28 over +0x1c and the time +0x30 / +0x1c).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonFrontStatFields {
    pub mL14: u32,
    pub mL18: u32,
    /// the divisor
    pub mNumGames: u32,
    pub mL20: u32,
    pub mL24: u32,
    pub mL28: u32,
    /// Refresh: -6
    pub mL2C: i32,
    /// seconds times mNumGames
    pub mTotalTime: u32,
}
