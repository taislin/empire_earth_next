//! Shared lifetime operations for lobby objects.

/// A host's reference op answered in Rust in the game (ee_won_net rc.rs, R6 WON lobby and network round 44):
/// `p->AddRef()` (`hold`) or `p->Release()` on a `RefCount*`, the C++ hosts' one-statement cases gone.
pub(crate) fn rc(hold: bool, p: isize) -> Option<isize> {
    // SAFETY: the hosts' contract: a live RefCount (a reference held for a release)
    unsafe { ee_won_net::rc::hold(p as *mut std::ffi::c_void, hold) };
    Some(0)
}

/// A logic's game given back (lobbyhost.rs in the game).
pub(crate) fn lobby_ref(op: crate::lobbyhost::EeWonLobbyOp, a: isize) -> Option<isize> {
    use crate::lobbyhost::EeWonLobbyOp as O;
    match op {
        O::GameRelease => rc(false, a),
        _ => None,
    }
}

pub(crate) fn logicmgr_ref(op: crate::logicmgr::EeWonLogicMgrOp, a: isize) -> Option<isize> {
    use crate::logicmgr::EeWonLogicMgrOp as O;
    match op {
        O::AddRef => rc(true, a),
        O::Release => rc(false, a),
        _ => None,
    }
}
