//! Computer-player runtime object references (`EeCpObjects`), owned inside [`crate::world::ComputerPlayer`].

#![allow(non_snake_case)]

use std::ffi::c_void;

/// `struct EECPPlacement` (a view of [`super::placement::EeCpPlacementObj`])
pub struct EeCxxCpPlacement {
    _opaque: [u8; 0],
}
/// `struct EECPNextState` (the next engine's state, Rust's `NextState`)
pub struct EeCxxCpNextState {
    _opaque: [u8; 0],
}

crate::units::player_objects::define_player_handle! {
    /// Opaque handle to `EECPPlacement`.
    CpPlacementHandle => EeCxxCpPlacement;
    /// Opaque handle to `EECPNextState`.
    CpNextStateHandle => EeCxxCpNextState;
    /// Opaque handle to the per-unit Lua interface state.
    CpUnitsStateHandle => c_void;
}

/// Computer-player runtime object handles and engine kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeCpObjects {
    /// the placement searches (with the town centre tile; made by `Init`, deleted by the destructor)
    pub mPlacement: CpPlacementHandle,
    /// the engine (`EECPEngineKind`: always kEECPEngineNext, 1)
    pub mEngine: u8,
    /// the next engine's state (null until made)
    pub mNextState: CpNextStateHandle,
    /// the per-unit Lua interface's state (null until used)
    pub mUnitsState: CpUnitsStateHandle,
}

impl Default for EeCpObjects {
    /// default values: null handles, the next engine
    fn default() -> Self {
        EeCpObjects {
            mPlacement: CpPlacementHandle::NONE,
            mEngine: 1,
            mNextState: CpNextStateHandle::NONE,
            mUnitsState: CpUnitsStateHandle::NONE,
        }
    }
}

/// Computer player `cp`'s runtime object pointers in place (`cp` is a live computer `Player` address).
pub fn objects_of(cp: u64) -> *mut EeCpObjects {
    with_objects(cp, std::ptr::from_mut)
}

/// Runs `f` with a short-lived exclusive borrow of computer player `cp`'s runtime objects.
pub(crate) fn with_objects<R>(cp: u64, f: impl FnOnce(&mut EeCpObjects) -> R) -> R {
    // SAFETY: `cp` is a live computer `Player` allocated by `Player::new_computer` / `ee_cp_pl_construct`
    let o = unsafe {
        let player = &mut *std::ptr::with_exposed_provenance_mut::<crate::world::player::Player>(cp as usize);
        &mut player.computer.as_deref_mut().expect("ee_sim::cp: player is not a computer player").objects
    };
    f(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_engine_is_next() {
        let o = EeCpObjects::default();
        assert_eq!(o.mEngine, 1);
        assert!(o.mPlacement.is_null());
        assert!(o.mNextState.is_null());
        assert!(o.mUnitsState.is_null());
    }
}
