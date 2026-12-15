//! A landing request can change the goal or restart ActionChanged. Keep
//! the selected airport local to its caller, outside all nested requests.
use super::{ActionNote, ActionReads};
#[cfg(not(test))]
use crate::units::{uc_body::game::Game, uca_air as air};
impl ActionReads<'_> {
    pub(super) fn approach_carrier(&mut self, landing: bool) {
        self.note(ActionNote::ApproachCarrier, i64::from(landing), 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::approach_carrier(&mut Game::default(), pair, landing)
        }
    }
    pub(super) fn board_carrier(&mut self) {
        self.note(ActionNote::BoardCarrier, 0, 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::board_carrier(&mut Game::default(), pair)
        }
    }
    pub(super) fn take_off_from_carrier(&mut self) {
        self.note(ActionNote::TakeOffFromCarrier, 0, 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::take_off_from_carrier(&mut Game::default(), pair)
        }
    }
    pub(super) fn find_nearest_airport(&mut self) -> u64 {
        self.note(ActionNote::FindNearestAirport, 0, 0);
        #[cfg(test)]
        {
            self.host.airport
        }
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::find_nearest_airport(&mut Game::default(), pair)
        }
    }
    pub(super) fn set_home_base_found(&mut self, airport: u64) {
        self.note(ActionNote::SetHomeBaseFound, 0, 0);
        #[cfg(test)]
        let _ = airport;
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::set_home_base_found(&mut Game::default(), pair, airport)
        }
    }
    pub(super) fn approach_landing(&mut self, landing: bool) {
        self.note(ActionNote::ApproachLanding, i64::from(landing), 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::approach_landing(&mut Game::default(), pair, landing)
        }
    }
    pub(super) fn secondary_target(&mut self) {
        self.note(ActionNote::SecondaryTarget, 0, 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::choose_secondary_target(&mut Game::default(), pair)
        }
    }
    pub(super) fn takeoff(&mut self) {
        self.note(ActionNote::Takeoff, 0, 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::takeoff(&mut Game::default(), pair)
        }
    }
    pub(super) fn queue_landing(&mut self) -> i32 {
        self.note(ActionNote::QueueLanding, 0, 0);
        #[cfg(test)]
        {
            0
        }
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::queue_landing(&mut Game::default(), pair)
        }
    }
    pub(super) fn bomber_ground_goal(&mut self) {
        self.note(ActionNote::BomberGroundGoal, 0, 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::bomber_ground_goal(&mut Game::default(), pair)
        }
    }
    pub(super) fn initial_attack_height(&mut self) {
        self.note(ActionNote::InitialAttackHeight, 0, 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::initial_attack_height(&mut Game::default(), pair)
        }
    }
    pub(super) fn contact_here(&mut self, through_setter: bool) {
        self.note(ActionNote::ContactHere, i64::from(through_setter), 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::contact_here(&mut Game::default(), pair)
        }
    }
    pub(super) fn landable_path(&mut self) {
        self.note(ActionNote::LandablePath, 0, 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            air::landable_path(&mut Game::default(), pair)
        }
    }
    pub(super) fn death_roll(&mut self, airplane: bool) {
        self.note(ActionNote::DeathRoll, i64::from(airplane), 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            if airplane {
                air::death_roll(&mut Game::default(), pair.0, pair.1, false);
            } else {
                air::air_animal_death_roll(&mut Game::default(), pair.0, pair.1);
            }
        }
    }
    pub(super) fn helicopter_path(&mut self, variant: super::Helicopter) {
        self.note(ActionNote::HelicopterPath, variant as i64, 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            match variant {
                super::Helicopter::Basic => air::helicopter_path(&mut Game::default(), pair.0, pair.1),
                super::Helicopter::Transport => {
                    crate::units::ucx_transports::helicopter_path(&mut Game::default(), pair.0, pair.1);
                }
                super::Helicopter::Priest => {
                    crate::units::uc_rest::helicopter_priest_path(
                        &mut crate::units::uc_body::game::Game::default(),
                        pair.0,
                        pair.1,
                    );
                }
            }
        }
    }
    pub(super) fn holding_pattern(&mut self, spaceship: bool) {
        self.note(ActionNote::HoldingPattern, i64::from(spaceship), 0);
        #[cfg(not(test))]
        {
            let pair = (self.host.class, self.host.unit);
            if spaceship {
                air::spaceship_holding(&mut Game::default(), pair.0, pair.1);
            } else {
                crate::units::cls_carrier_host::ee_units_cr_holding_pattern(pair.0, pair.1);
            }
        }
    }
}
