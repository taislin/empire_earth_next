//! Shared records for the remaining game and lobby callbacks.
#![allow(non_snake_case)]

pub use crate::modelobj::EeWonModelCursor;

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
