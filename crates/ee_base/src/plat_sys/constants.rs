//! The values of `include/platform/Plat*.h`, the contract the C++ callers compile against, and the records that
//! cross the C ABI with their layout pinned.

use std::mem::{offset_of, size_of};

/// `PLAT_MAX_PATH`: the longest path the game builds, terminator included.
pub const PLAT_MAX_PATH: usize = 260;

/// `PlatFileResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatFileResult {
    Ok = 0,
    Exists = 1,
    BadPath = 2,
    NoMore = 3,
    NativeError = 4,
}

pub const PLAT_ATTR_READONLY: u32 = 0x01;
pub const PLAT_ATTR_HIDDEN: u32 = 0x02;
pub const PLAT_ATTR_SYSTEM: u32 = 0x04;
pub const PLAT_ATTR_DIRECTORY: u32 = 0x10;
pub const PLAT_ATTR_ARCHIVE: u32 = 0x20;
pub const PLAT_ATTR_NORMAL: u32 = 0x80;
pub const PLAT_ATTR_INVALID: u32 = 0xFFFF_FFFF;

pub const PLAT_FILE_READ: u32 = 0x1;
pub const PLAT_FILE_WRITE: u32 = 0x2;

pub const PLAT_SEEK_BEGIN: i32 = 0;
pub const PLAT_SEEK_CURRENT: i32 = 1;
pub const PLAT_SEEK_END: i32 = 2;

/// `PlatFindData`.
#[derive(Clone, Copy)]
pub struct PlatFindData {
    pub mName: [u8; PLAT_MAX_PATH],
    pub mAttributes: u32,
}

const _: () = assert!(size_of::<PlatFindData>() == 264);
const _: () = assert!(offset_of!(PlatFindData, mAttributes) == 260);

pub const PLAT_WAIT_INFINITE: u32 = 0xFFFF_FFFF;
pub const PLAT_WAIT_TIMEOUT: i32 = -1;
pub const PLAT_WAIT_FAILED: i32 = -2;
pub const PLAT_WAIT_MAX: u32 = 64;

pub const PLAT_THREAD_STILL_ACTIVE: u32 = 259;

pub const PLAT_PRIORITY_IDLE: i32 = -15;
pub const PLAT_PRIORITY_LOWEST: i32 = -2;
pub const PLAT_PRIORITY_BELOW_NORMAL: i32 = -1;
pub const PLAT_PRIORITY_NORMAL: i32 = 0;
pub const PLAT_PRIORITY_ABOVE_NORMAL: i32 = 1;
pub const PLAT_PRIORITY_HIGHEST: i32 = 2;
pub const PLAT_PRIORITY_TIME_CRITICAL: i32 = 15;
pub const PLAT_PRIORITY_ERROR: i32 = 0x7FFF_FFFF;

pub const PLAT_AF_INET: u16 = 2;

/// `PlatSockAddrIn`, laid out as Windows' `sockaddr_in`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlatSockAddrIn {
    pub mFamily: u16,
    pub mPort: u16,
    pub mAddress: u32,
    pub mZero: [u8; 8],
}

const _: () = assert!(size_of::<PlatSockAddrIn>() == 16);
const _: () = assert!(offset_of!(PlatSockAddrIn, mPort) == 2);
const _: () = assert!(offset_of!(PlatSockAddrIn, mAddress) == 4);

#[cfg(test)]
mod tests {
    use super::*;

    // The header's numbers, written out: the C++ callers and the WON library compare against them.
    #[test]
    fn header_values() {
        assert_eq!(PLAT_MAX_PATH, 260);
        assert_eq!(PlatFileResult::Ok as i32, 0);
        assert_eq!(PlatFileResult::Exists as i32, 1);
        assert_eq!(PlatFileResult::BadPath as i32, 2);
        assert_eq!(PlatFileResult::NoMore as i32, 3);
        assert_eq!(PlatFileResult::NativeError as i32, 4);
        assert_eq!(PLAT_WAIT_TIMEOUT, -1);
        assert_eq!(PLAT_WAIT_FAILED, -2);
        assert_eq!(PLAT_THREAD_STILL_ACTIVE, 259);
    }
}
