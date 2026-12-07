//! Stub for the retired EE1 `EEWonNet` (`gWonNet`) object.
//!
//! In AoC `gWonNet` is always null (its constructor is never called); only the
//! public types and entry points referenced by `ee_game` are retained.

use core::ffi::c_void;

/// Opaque placeholder for the retired `EEWonNet` object.
pub struct EeWonNet;

impl EeWonNet {
    /// Retired `mRoomName` accessor (never called with a live instance in AoC).
    pub fn room_name_utf8(&self) -> Vec<u8> {
        Vec::new()
    }
}

/// Retired `EEWonNet` sub-object pointers.
#[repr(C)]
#[derive(Debug)]
pub struct EeWonNetObjects {
    pub lock: *mut c_void,
    pub lock8: *mut c_void,
    pub routing: *mut c_void,
    pub dir_servers: *mut c_void,
    pub auth_servers: *mut c_void,
    pub lobby: *mut c_void,
    pub user: *mut c_void,
    pub servers: *mut c_void,
    pub motd_op: *mut c_void,
    pub login_op: *mut c_void,
    pub dir_op: *mut c_void,
    pub account_op: *mut c_void,
    pub cancelled: bool,
    pub join_room_cancelled: bool,
}

/// Retired `EEWonNet` call opcodes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonNetCall {
    Construct,
    ConnectToLobby,
    FnCFFDD,
    FnCFFF2,
    SelectServer,
    HostGame,
    JoinGame,
    JoinRoom,
    LeaveRoom,
    GetGameInfo,
    SetGameInfo,
    ClearGameList,
    RejoinRoom,
    RefreshGameList,
    UpdateGameList,
    UpdateAccount,
    OpenUpdateAccount,
    SendChat,
    UpdateRoomList,
    CreateGame,
    UpdateGameObject,
    Disconnect,
    LeaveGroups,
    ClearGames,
    Initialize,
    GetTitanServerList,
    Login,
    GameListPort,
    RoomListChanged,
    IsBehindFirewall,
    RoomName,
}

/// Free a retired `EeWonNet` handle (always null in AoC).
///
/// # Safety
/// `obj` must be null.
pub unsafe fn ee_won_wonnet_free(_obj: *mut EeWonNet) {}

/// Access the sub-object slots of a retired `EeWonNet` handle (always null in AoC).
///
/// # Safety
/// `obj` must be null.
pub unsafe fn ee_won_wonnet_objects(_obj: *const EeWonNet) -> *mut EeWonNetObjects {
    core::ptr::null_mut()
}

/// Dispatch a call on a retired `EeWonNet` handle (always null in AoC).
///
/// # Safety
/// `obj` must be null.
pub unsafe extern "C" fn ee_won_wonnet_call(
    _obj: *const EeWonNet,
    _call: EeWonNetCall,
    _a: isize,
    _b: isize,
    _c: isize,
) -> isize {
    0
}
