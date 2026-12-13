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
    use ee_sim::units::player::{with_player, with_player_mut};
    use ee_sim::units::player_kind::EeUnitsPlayerKindTag;
    use ee_sim::world::player::Player;
    use std::ffi::c_void;

    /// A new player: `name` (a `UWideString*`, 0 for the unnamed constructor) and `id`.
    pub fn new(kind: NewKind, name: P, id: u32) -> P {
        let mut player = Box::new(Player::new());
        use ee_sim::units::player_objects::CivilizationFile;
        use ee_sim::wide_text::WideText;
        player.names.mName = WideText::new();
        player.names.mCivilizationFile = CivilizationFile::allocated();
        player.names.mHumanName = WideText::new();
        crate::civilization::ee_gamecpp_civ_init(&mut player.civilization);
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
            let name = crate::gamecpp::wstr::bytes(name);
            with_player_mut(p as u64, |pl| {
                pl.names.mName.assign_bytes(&name);
                pl.rts.mPlayerID = id;
                pl.rts.mSaveVisMap = id != 0;
            })
            .expect("registered player");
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
            NewKind::Human => with_player_mut(p as u64, |pl| {
                pl.kind.mKind = EeUnitsPlayerKindTag::Human;
                pl.names.mHumanName.assign_str("");
                pl.objects.mHumanPlayer = ee_sim::units::player_objects::HumanPlayerHandle::from_ptr(pv.cast());
            })
            .expect("registered player"),
            NewKind::Computer => ee_sim::cp::player_game::ee_cp_pl_construct(p as u64),
        }
        p
    }

    /// `EEPlayer::Delete`: tears down computer-player state (if any), runs the destructor body, detaches from
    /// `World`, releases owned member resources and drops the `Box<Player>`.
    pub fn delete(p: P) {
        if p == 0 {
            return;
        }
        let pu = p as u64;
        let Some(computer) = with_player(pu, Player::is_computer) else {
            return;
        };
        if computer {
            ee_sim::cp::player_game::ee_cp_pl_destroy(pu);
        }
        with_player_mut(pu, |pl| pl.kind.mKind = EeUnitsPlayerKindTag::Plain).expect("registered player");
        ee_sim::units::player_body::game::ee_units_player_body(
            p as *mut c_void,
            ee_sim::units::player_body::EE_UNITS_PLAYER_DO_DESTROY,
            0,
            0,
            0,
            0.0,
        );
        ee_sim::units::us_fill::game::ee_units_store_clear_player_object(pu);
        // Detach the allocation before releasing its owned resources. Audio
        // cleanup may re-enter the game and must not hold a World borrow.
        let Some(mut pl) = crate::sim_world::with_world_mut(|w| w.take_player_by_addr(p)) else {
            return;
        };
        ee_sim::units::player_events::ee_units_events_destroy(
            &mut pl.events,
            crate::gamecpp::player_hosts::ee_plcpp_events_host,
        );
        ee_sim::units::player_civ::ee_civ_free(&mut pl.civilization);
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
