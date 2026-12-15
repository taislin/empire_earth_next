//! Carrier operations for live aircraft.

#![cfg(not(test))]

use ee_base::math::types::{Ge3DPoint, GeOrientation, GeTransformation};
use ee_base::random::RandomStream;
use std::sync::Arc;

use crate::units::cls_carrier::{self as cr, CarrierHost};
use crate::units::cls_host::{self, ClsGame};
use crate::units::uu_host::Game;
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;

fn read_unit<R>(unit: u64, f: impl FnOnce(&crate::world::unit::Unit) -> R) -> Option<R> {
    crate::units::rec::with_unit(unit, f)
}

/// Unit `unit`'s `mPhysicalModel.GetLocation()`; `scaled`: `EETagPointList::Scale`d by its stats' scale (the
/// rotation rows, not the translation).
fn carrier_location(unit: u64, scaled: bool) -> GeTransformation {
    let mut m = read_unit(unit, |u| u.physical_model.location).expect("a live unit");
    if scaled {
        let s = crate::units::host_fwd::unit_stats_fields(unit).mScale;
        crate::geom::graphic::scale(&mut m, s);
    }
    m
}

impl CarrierHost for ClsGame {
    fn stats(&mut self, unit: u64) -> EeUnitsUnitClassUpgradeFields {
        crate::units::host_fwd::unit_stats_fields(unit)
    }
    fn home_base(&mut self, unit: u64) -> u64 {
        crate::units::cls_air::FlightHost::home_base(self, unit)
    }
    fn tag(&mut self, carrier: u64, plane: u64, index: i32) -> Option<Ge3DPoint> {
        // the carrier's tags at the plane's frame, the location scaled by the carrier's stats
        let model = crate::units::host_fwd::unit_model_state(carrier);
        let part = model.assets.graphics.part(model.handle, model.animation, crate::geom::graphic::Tags::Weapon);
        if part.points.is_empty() {
            return None;
        }
        let location = carrier_location(carrier, true);
        let tag = *part.points.get(usize::try_from(index).ok()?)?;
        let frame = crate::units::host_fwd::unit_frame(plane);
        let offset = model.assets.models.tag_chain(tag, frame).offset();
        Some(location.apply_point(offset))
    }
    fn set_orientation(&mut self, unit: u64, o: GeOrientation) {
        crate::units::cls_move::MoveHost::edit_cx(self, unit, |cx| cx.mOrientation = o);
    }
    fn cruise_and_command(&mut self, class: u64, unit: u64) -> (f32, i32) {
        crate::units::unit_queries::UnitQueries { unit, class }.inspect_link(|world, _| {
            let cruise = world.unit_classes().by_handle(class).map_or(0.0, |c| c.fields.mCruiseAltitude);
            (cruise, crate::units::cls_air::flight_command(world, unit))
        })
    }
    fn set_position(&mut self, unit: u64, p: Ge3DPoint) {
        // the location with the position p, then `SetTransformation(it, true)` (u12a_small.rs)
        let mut scratch = carrier_location(unit, false);
        scratch.m[0][3] = p.x;
        scratch.m[1][3] = p.y;
        scratch.m[2][3] = p.z;
        crate::units::u12a_small::game::set_transformation_of(unit, &scratch.m, true);
    }
    fn set_scale(&mut self, unit: u64, s: f32) {
        use crate::units::uc_body::{UcHost, UnitEdit};
        crate::units::uc_body::game::Game::default().edit_unit(unit, UnitEdit::ModelScale(s));
    }
    fn route_dock_waypoint(&mut self, class: u64, unit: u64) {
        crate::units::ucn_noted::ee_units_ucn_route_dock_waypoint(class, unit);
    }
    fn fly_to_goal(&mut self, class: u64, p: Ge3DPoint, unit: u64) {
        #[cfg(not(test))]
        crate::units::uca_air::fly_to_goal(
            &mut crate::units::uc_body::game::Game::default(),
            class,
            unit,
            [p.x, p.y, p.z],
        );
        #[cfg(test)]
        let _ = (class, unit, p);
    }
    fn has_air_traffic(&mut self, unit: u64) -> bool {
        cls_host::air_control(unit).is_some()
    }
    fn deck_goal(&mut self, unit: u64, deck: Ge3DPoint) {
        if let Some((goal, _)) = cls_host::movement_goal(unit) {
            crate::units::goal_calls::ee_units_goal_set_location_point_any(goal, deck.x, deck.y, deck.z);
        } else {
            cls_host::set_flight_goal(unit, deck, false);
        }
    }
    fn location_goal_point(&mut self, unit: u64) -> Ge3DPoint {
        cls_host::movement_goal(unit).map(|(_, point)| point).unwrap_or_default()
    }
    fn home_first_slot(&mut self, unit: u64) -> u64 {
        let airport = crate::units::rec::with_unit_and_class(unit, |world, u, class| {
            let id = cls_host::air_control_in(world, u, class)?;
            world.atcs().get(id).expect("live AtcId").slots.first().map(|slot| slot.airport_ptr())
        })
        .flatten();
        let mut host = crate::units::cu_body::game::Game::default();
        if let Some(airport) = airport {
            crate::units::cu_world::set_home_base(&mut host, unit, airport as usize as u64);
        } else {
            crate::units::cu_body::kill(&mut host, unit, true, false, false);
        }
        self.home_base(unit)
    }
    fn next_waypoint_at(&mut self, unit: u64) -> Option<Ge3DPoint> {
        crate::units::cls_air::ConditionHost::next_flight_point(self, unit)
    }
    fn holding_base(&mut self, home: u64) -> ([i32; 2], Arc<RandomStream>) {
        super::unit_queries::UnitQueries { unit: home, class: 0 }.inspect_target(|target| {
            let tile = target.unit().map_or([0, 0], |u| [u.rts.mTileX, u.rts.mTileY]);
            (tile, target.world.shared.random.clone())
        })
    }
    fn height_at(&mut self, class: u64, unit: u64, p: Ge3DPoint) -> f32 {
        crate::units::ucn_noted::ee_units_ucn_height_at(class, unit, p.x, p.y, p.z)
    }
    fn circling_map(&mut self, unit: u64) -> cr::CircleInput {
        super::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
            let space =
                super::rec::MapSource::Published.select(target.world).is_some_and(|map| map.terrain.is_space_map());
            let turn_rates =
                space.then(|| target.stats().map_or((0.0, 0.0), |s| (s.mMaxVelocity, s.mMaxAngularVelocity)));
            cr::CircleInput { turn_rates, random: target.world.shared.random.clone() }
        })
    }
    fn can_get_to(&mut self, unit: u64, x: i32, y: i32) -> bool {
        crate::units::uu_host::can_get_to(unit, x, y)
    }
}

fn game() -> ClsGame {
    ClsGame(Game)
}

/// `EEUnitClass::LandableReturnToAirport(unit)`.
pub fn ee_units_cr_return_to_airport(class: u64, unit: u64) -> u8 {
    u8::from(cr::return_to_airport(&mut game(), class, unit))
}

/// `EEUnitClass::RouteDockWaypoint(unit)`.
pub fn ee_units_cr_route_dock_waypoint(unit: u64) {
    cr::route_dock_waypoint(&mut game(), unit);
}

/// `EEUnitClass::ApproachCarrier(unit, steep)`.
pub fn ee_units_cr_approach_carrier(class: u64, unit: u64, steep: u8) {
    cr::approach_carrier(&mut game(), class, unit, steep != 0);
}

/// `EEUnitClass::TakeOffFromCarrier(unit)`.
pub fn ee_units_cr_take_off_from_carrier(class: u64, unit: u64) {
    cr::take_off_from_carrier(&mut game(), class, unit);
}

/// `EEUnitClass::IsAwayFromGoal(unit)`.
pub fn ee_units_cr_is_away_from_goal(unit: u64) -> u8 {
    u8::from(cr::is_away_from_goal(&mut game(), unit))
}

/// `EEAirplaneCircleSide(class, unit)`.
pub fn ee_units_cr_circle_side(unit: u64) {
    cr::circle_side(&mut game(), unit);
}

/// `EEAirplaneHoldingPattern(class, unit)`.
pub fn ee_units_cr_holding_pattern(class: u64, unit: u64) {
    cr::holding_pattern(&mut game(), class, unit);
}
