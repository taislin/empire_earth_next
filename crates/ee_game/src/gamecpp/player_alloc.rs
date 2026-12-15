//! Game-side player resources. Build the strings, civilization and alerts before
//! handing the player to the simulation. Recover the allocation on deletion
//! before shutting down the alerts and freeing the civilization.

use super::P;

pub use ee_sim::units::player_body::NewKind;

#[cfg(not(test))]
mod game {
    use super::{NewKind, P};
    use ee_sim::units::player::{with_player, with_player_mut};
    use ee_sim::units::player_kind::EeUnitsPlayerKindTag;
    use ee_sim::world::player::Player;

    /// A new player: `name` (a `UWideString*`, 0 for the unnamed constructor) and `id`.
    pub fn new(kind: NewKind, name: P, id: u32) -> P {
        let mut player = Box::new(Player::new());
        // RTSPlayer::Reset starts with empty lists, zero counters and no lobby slot.
        player.rts.mSlot = 0xff;
        use ee_sim::units::player_objects::CivilizationFile;
        use ee_sim::wide_text::WideText;
        player.names.mName = WideText::new();
        player.names.mCivilizationFile = CivilizationFile::allocated();
        player.names.mHumanName = WideText::new();
        crate::civilization::ee_gamecpp_civ_init(&mut player.civilization);
        player.statistics.mName = WideText::new();
        player.events =
            ee_sim::units::player_events::EeUnitsPlayerEventList::new(crate::gamecpp::player_hosts::Alerts::load());
        if name != 0 {
            player.names.mName.assign_bytes(&crate::gamecpp::wstr::bytes(name));
            player.rts.mPlayerID = id;
            player.rts.mSaveVisMap = id != 0;
        }
        ee_sim::units::player_body::game::construct(player, kind, name != 0, crate::tech_tree::host::Game) as P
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
        let Some(mut pl) = ee_sim::units::player_body::game::destroy(pu) else {
            return;
        };
        pl.events.shutdown();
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
