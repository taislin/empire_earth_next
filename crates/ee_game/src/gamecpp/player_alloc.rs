//! `EEPlayer` as a Rust allocation (player/tech round 12): a player is a `PlayerHead` (a computer player a
//! `ComputerPlayerHead`) Rust allocates zeroed, its records made as the C++ constructors made them (the strings, the
//! civilization, the statistics, the event list), then the original constructor's body (`RTSPlayer::Reset`, the name
//! and id, `ee_units_player_body` construct). There is no C++ constructor or destructor: [`delete`] runs the
//! destructor's body and the members' in reverse, then frees the memory. Was EEPlayer.cpp's `NewHuman`,
//! `NewComputer`, `Delete` and the constructors of `EEPlayer`, `EECivilization`, `EEPlayerStatistics` and
//! `EEPPlayerEventList`.

use super::P;

/// The kind a new player is made as (`EEPlayer::NewHuman` / `NewComputer`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewKind {
    Human,
    Computer,
}

#[cfg(not(test))]
mod game {
    use super::{NewKind, P};
    use ee_base::ustring::EeUStringObj;
    use ee_sim::units::player_kind::EeUnitsPlayerKindTag;
    use ee_sim::world::player::Player;
    use std::ffi::c_void;

    fn player_mut<'a>(p: P) -> &'a mut Player {
        // SAFETY: `p` is a live `Player` made by `new`
        crate::gamecpp::records::at_head_mut(p as usize, 0)
    }

    /// A new player: `name` (a `UWideString*`, 0 for the unnamed constructor) and `id`.
    pub fn new(kind: NewKind, name: P, id: u32) -> P {
        let mut player = Box::new(Player::new());
        use ee_sim::units::player_objects::UStringHandle;
        use ee_sim::wide_text::WideText;
        player.names.mName = WideText::new();
        player.names.mCivilizationFile = UStringHandle::from_ptr(EeUStringObj::new().rec);
        player.names.mHumanName = WideText::new();
        player.civilization.mName = WideText::new();
        crate::civilization::ee_gamecpp_civ_init(std::ptr::from_mut(&mut player.civilization).cast());
        player.statistics.mName = WideText::new();
        ee_sim::units::player_events::ee_units_events_init(
            &mut player.events,
            crate::gamecpp::player_hosts::ee_plcpp_events_host,
        );
        let pv = std::ptr::from_mut(&mut *player).cast::<c_void>();
        let p = crate::sim_world::with_world_mut(|w| w.register_unplaced_player(player)) as P;
        // the constructor's body
        ee_sim::units::player::ee_units_player_set_host(crate::gamecpp::player_hosts::ee_plcpp_host);
        crate::rts::units::ffi::ee_rts_player_reset(pv);
        if name != 0 {
            let pl = player_mut(p);
            pl.names.mName.assign_bytes(&crate::gamecpp::wstr::bytes(name));
            pl.rts.mPlayerID = id as _;
            pl.rts.mSaveVisMap = id != 0;
        }
        ee_sim::units::player_body::game::ee_units_player_body(
            pv,
            ee_sim::units::player_body::EE_UNITS_PLAYER_DO_CONSTRUCT,
            0,
            (name != 0) as i64,
            if name != 0 { id as i64 } else { 0 },
            0.0,
        );
        match kind {
            NewKind::Human => {
                let pl = player_mut(p);
                pl.kind.mKind = EeUnitsPlayerKindTag::Human;
                pl.names.mHumanName.assign_str("");
                pl.objects.mHumanPlayer = ee_sim::units::player_objects::HumanPlayerHandle::from_ptr(pv.cast());
            }
            NewKind::Computer => ee_sim::cp::player_game::ee_cp_pl_construct(player_mut(p)),
        }
        p
    }

    /// `EEPlayer::Delete`: tears down computer-player state (if any), runs the destructor body, frees owned member
    /// resources in reverse order, detaches from `World` if installed, and drops the `Box<Player>`.
    pub fn delete(p: P) {
        if p == 0 {
            return;
        }
        let pu = p as u64;
        if player_mut(p).is_computer() {
            ee_sim::cp::player_game::ee_cp_pl_destroy(player_mut(p));
        }
        player_mut(p).kind.mKind = EeUnitsPlayerKindTag::Plain;
        ee_sim::units::player_body::game::ee_units_player_body(
            p as *mut c_void,
            ee_sim::units::player_body::EE_UNITS_PLAYER_DO_DESTROY,
            0,
            0,
            0,
            0.0,
        );
        ee_sim::units::us_fill::game::ee_units_store_clear_player_object(pu);
        let pl = player_mut(p);
        ee_sim::units::player_events::ee_units_events_destroy(
            &mut pl.events,
            crate::gamecpp::player_hosts::ee_plcpp_events_host,
        );
        // the texts are the records' own (dropped with the player); the UString record was allocated in `new`
        ee_sim::units::player_civ::ee_civ_free(&mut pl.civilization);
        // SAFETY: the owned UString record allocated in `new`, not used after
        unsafe { pl.names.mCivilizationFile.as_obj().free() };
        // Take ownership out of `World` (whether placed in `players` or still in `unplaced_players`) and drop it.
        let _ = crate::sim_world::with_world_mut(|w| w.take_player_by_addr(p));
    }
}

#[cfg(not(test))]
pub use game::{delete, new};

/// The tests run no C++: a call is a bug of the test.
#[cfg(test)]
pub fn new(kind: NewKind, _: P, _: u32) -> P {
    panic!("no players in the tests ({kind:?})")
}
#[cfg(test)]
pub fn delete(_: P) {
    panic!("no players in the tests")
}
