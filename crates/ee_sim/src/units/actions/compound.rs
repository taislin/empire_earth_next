//! Compound action changes. Calls that can re-enter the game operate on handles,
//! and the next part is resolved again after every such call.
use super::{ActionNote, ActionReads};
#[cfg(not(test))]
use crate::units::rust_goal::GoalAction;
#[cfg(not(test))]
use crate::units::{
    audio::{self, Playback},
    rec,
    uai_fwd_view::{self as live, p},
    ucn_noted,
};
use ee_base::math::{
    types::{Ge3DPoint, GeTransformation, GeVector},
    um::um_arctan2,
};

fn remember_contact(at: &GeTransformation, position: &mut Ge3DPoint, heading: &mut f32) {
    let d = at.apply_vector(GeVector { x: 0., y: 1., z: 0. });
    let yaw = um_arctan2(-d.x, d.y);
    // Both the setter and the inline version keep the old signed zero on equality.
    if [position.x, position.y, position.z] != [at.x(), at.y(), 0.] {
        *position = Ge3DPoint { x: at.x(), y: at.y(), z: 0. };
    }
    if *heading != yaw {
        *heading = yaw;
    }
}

fn next_part<'a>(world: &'a crate::World, part: Option<&crate::world::Unit>) -> Option<&'a crate::world::Unit> {
    world.units().get(part?.complex.mNextPart?)
}

fn door(world: &crate::World, gate: Option<&crate::world::Unit>, second: bool) -> u64 {
    let first = next_part(world, gate);
    (if second { next_part(world, first) } else { first }).map_or(0, crate::world::Unit::as_handle)
}

fn start_doors(select: impl Fn(bool) -> u64, mut start: impl FnMut(u64)) {
    for second in [false, true] {
        let part = select(second);
        if part == 0 {
            break;
        }
        start(part);
    }
}

/// Both the outgoing link and the original unit's owner can change on a kill.
fn kill_chain(select: impl Fn(Option<u64>) -> Option<(u64, u64)>, mut kill: impl FnMut(u64, u64)) {
    let mut previous = None;
    while let Some((owner, current)) = select(previous) {
        kill(owner, current);
        previous = Some(current);
    }
}

fn takeoff(world: &crate::World, unit: &crate::world::Unit) -> Option<(crate::ids::AtcId, u64)> {
    let saved = i64::from(unit.complex.mExitingUnitID as u32);
    let (_, airport) = crate::units::cu_records::passenger(world.units(), unit, saved)?;
    let u = world.units().get_by_handle(airport)?;
    let owner = world.player_handle(u.rts.mPlayer?);
    let class = u.unit.mUnitClass.and_then(|id| world.class(id));
    let idx = class.map_or(1, |c| c.fields.mAirTrafficType as usize) - 1;
    Some((world.player_by_handle(owner)?.objects.mAirTraffic[idx]?, airport))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Height {
    Here,
    HereAndClearHeading,
    NextWaypoint,
}

impl Height {
    fn note(self) -> ActionNote {
        match self {
            Self::Here | Self::HereAndClearHeading => ActionNote::HeightHere,
            Self::NextWaypoint => ActionNote::HeightAtNextWaypoint,
        }
    }
}

impl crate::units::step::UnitStep<'_> {
    fn height_point(mut self, height: Height) -> Option<[f32; 3]> {
        self.note_action(height.note());
        let unit = self.key.and_then(|id| self.world.units().get(id));
        match height {
            Height::Here | Height::HereAndClearHeading => Some(unit.map_or([0.; 3], |u| {
                let m = &u.physical_model.location.m;
                [m[0][3], m[1][3], m[2][3]]
            })),
            Height::NextWaypoint => unit?.waypoints.as_deref()?.front().map(|wp| wp.location),
        }
    }

    fn finish_height(mut self, height: Height, value: f32) {
        if let Some(u) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) {
            if u.complex.mHeight != value {
                u.complex.mHeight = value;
            }
        }
        if height == Height::HereAndClearHeading {
            self.note_action(ActionNote::ClearHeading);
            crate::units::update_views::UnitStore::ClearHeading.apply_in(self.world, self.handle);
        }
    }

    pub(super) fn capture_contact(mut self, tag: ActionNote) {
        self.note_action(tag);
        if let Some(u) = self.key.and_then(|key| self.world.units_mut().get_mut(key)) {
            remember_contact(
                &u.physical_model.location,
                &mut u.complex.mInitialContactLocation,
                &mut u.complex.mInitialContactHeading,
            );
        }
    }
}

#[cfg(not(test))]
impl ActionReads<'_> {
    fn sound_parameters(&self, sound: u64) -> [f32; 3] {
        let mut params = [0.; 3];
        let [x, y, z] = &mut params;
        crate::units::uck_dispatch::game::ee_units_uck_sound(p(self.host.class), p(self.host.unit), p(sound), x, y, z);
        params
    }
}

impl ActionReads<'_> {
    fn remember_contact(&mut self, tag: ActionNote) {
        #[cfg(test)]
        self.note(tag, 0, 0);
        #[cfg(not(test))]
        self.host.step(|step| step.capture_contact(tag));
    }
    pub(super) fn contact_check_range(&mut self) {
        self.remember_contact(ActionNote::ContactCheckRange);
    }
    pub(super) fn contact_follow(&mut self) {
        self.remember_contact(ActionNote::ContactFollow);
    }
    pub(super) fn return_to_contact(&mut self, queue: bool) {
        self.note(ActionNote::ReturnToContact, i64::from(queue), 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            if let Some((at, heading)) = self
                .host
                .inspect_link(|_, u| u.map(|u| (u.complex.mInitialContactLocation, u.complex.mInitialContactHeading)))
            {
                let goal = crate::units::goal_calls::goal_new_location_in(
                    self.owner,
                    false,
                    crate::units::location::EeUnitsLocationGoal {
                        location: [at.x, at.y, at.z],
                        yaw: heading,
                        forced_move: false,
                        should_face: true,
                        auto_waypoint: false,
                        group_path_state: 0,
                        group_movement: false,
                    },
                );
                crate::units::goals::set_goal(
                    unit,
                    goal,
                    queue,
                    0,
                    &mut crate::units::goals::ScopedGoals(Some(self.owner)),
                );
            }
        }
    }
    pub(super) fn next_part_action(&mut self, action: u32) {
        self.note(ActionNote::NextPartAction, i64::from(action), 0);
        #[cfg(not(test))]
        {
            let part = self.host.inspect_link(|world, unit| door(world, unit, false));
            live::start_action(part, i64::from(action));
            let (part, class) = self
                .host
                .inspect_link(|world, unit| {
                    let next = next_part(world, unit)?;
                    let class = next.unit.mUnitClass.and_then(|id| world.class(id)).map_or(0, |c| c.as_handle());
                    Some((next.as_handle(), class))
                })
                .unwrap_or_default();
            crate::units::uck_kinds::game::action_changed_in(self.owner, class, part);
        }
    }
    pub(super) fn kill_unit_and_parts(&mut self) {
        self.note(ActionNote::KillUnitAndParts, 0, 0);
        #[cfg(not(test))]
        {
            kill_chain(
                |previous| {
                    self.host.inspect_link(|world, source| {
                        let part = match previous {
                            Some(handle) => next_part(world, world.units().get_by_handle(handle))?.as_handle(),
                            None => self.host.unit,
                        };
                        Some((rec::player_handle_in(world, source.and_then(|u| u.rts.mPlayer)), part))
                    })
                },
                |player, part| {
                    self.owner.update(|world| {
                        crate::units::player_units::queue_kill_in(world, player, part, false);
                    });
                },
            );
        }
    }
    pub(super) fn start_idle(&mut self) {
        self.note(ActionNote::StartIdle, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            live::start_action(unit, i64::from(super::ACTION_IDLE));
            let class = self.owner.inspect(|world| {
                self.host
                    .resolve(world)
                    .unit()
                    .and_then(|u| world.class(u.unit.mUnitClass?))
                    .map_or(0, crate::world::UnitClass::as_handle)
            });
            crate::units::uck_kinds::game::action_changed_in(self.owner, class, unit);
        }
    }
    pub(super) fn find_healee(&mut self) -> Option<u64> {
        self.note(ActionNote::FindHealee, 0, 0);
        #[cfg(test)]
        {
            self.host.healee
        }
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            use crate::units::cu_records::{FloatField, RecordQuery};
            let sight = self.host.inspect_target(|t| FloatField::LineOfSight.resolve(t.world, unit));
            crate::units::uc_rest::find_target_near(&mut crate::units::uc_body::game::Game::default(), unit, sight)
        }
    }
    pub(super) fn set_heal_goal(&mut self, healee: u64, queue: bool) {
        self.note(ActionNote::SetHealGoal, i64::from(queue), 0);
        #[cfg(test)]
        let _ = healee;
        #[cfg(not(test))]
        {
            let goal = crate::units::goal_calls::heal_in(self.owner, false, healee);
            crate::units::goals::set_goal(
                self.host.unit,
                goal,
                queue,
                0,
                &mut crate::units::goals::ScopedGoals(Some(self.owner)),
            );
        }
    }
    pub(super) fn play_death_sound(&mut self) {
        self.note(ActionNote::DeathSound, 0, 0);
        #[cfg(not(test))]
        {
            use crate::units::cu_records::RecordQuery;
            let cue = self.host.inspect_target(|t| audio::UnitCue::Death.resolve(t.world, self.host.unit));
            cue.play(Playback::Spatial(self.sound_parameters(cue.handle)));
        }
    }
    pub(super) fn find_storage_goal(&mut self, any: bool) {
        self.note(ActionNote::FindStorageGoal, i64::from(any), 0);
        #[cfg(not(test))]
        {
            let storage = ucn_noted::ee_units_ucn_find_storage(self.host.class, self.host.unit, any);
            if storage != 0 {
                let goal = crate::units::goal_calls::gather_in(self.owner, false, 0, storage);
                crate::units::goals::set_goal(
                    self.host.unit,
                    goal,
                    false,
                    0,
                    &mut crate::units::goals::ScopedGoals(Some(self.owner)),
                );
            }
        }
    }
    pub(super) fn retarget_nearest_building(&mut self) {
        self.note(ActionNote::RetargetNearestBuilding, 0, 0);
        #[cfg(not(test))]
        {
            let attack = self.host.inspect_link(|world, unit| {
                let id = unit?.complex.mGoalState?;
                let goal = world.goals().get(id)?;
                if goal.kind != crate::combat::goal_dispatch::GOAL_ATTACK_UNIT {
                    return None;
                }
                let crate::world::GoalKind::AttackUnit(attack) = &goal.state else { return None };
                (attack.target != 0).then_some((id.to_raw(), attack.target))
            });
            if let Some((goal, target)) = attack {
                let building = ucn_noted::ee_units_ucn_nearest_target_building(self.host.class, target);
                if building != 0 {
                    crate::units::goal_obj::invoke_in(self.owner, goal, GoalAction::SetTarget, (building, 0));
                }
            }
        }
    }
    pub(super) fn queue_takeoff(&mut self) {
        self.note(ActionNote::QueueTakeoff, 0, 0);
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            if let Some((atc, airport)) = self.host.inspect_link(|world, u| takeoff(world, u?)) {
                crate::units::atc::host_queue_request(atc, p(unit), p(airport), 0);
            }
        }
    }
    pub(super) fn gate_sound(&mut self) {
        self.note(ActionNote::GateSound, 0, 0);
        #[cfg(not(test))]
        {
            let catalog = self.host.inspect_link(|world, _| world.shared.sounds.clone());
            let sound = catalog.handle(crate::game_ids::EESoundID::kSoundGate as u32);
            if sound != 0 {
                catalog.one_shot(sound, self.sound_parameters(sound as u64));
            }
        }
    }
    pub(super) fn gate_parts_action(&mut self, action: u32) {
        self.note(ActionNote::GatePartsAction, i64::from(action), 0);
        #[cfg(not(test))]
        start_doors(
            |second| self.host.inspect_link(|world, unit| door(world, unit, second)),
            |part| {
                live::start_action(part, i64::from(action));
            },
        );
    }
    pub(super) fn set_height(&mut self, height: Height) {
        #[cfg(test)]
        {
            self.note(height.note(), 0, 0);
            if height == Height::HereAndClearHeading {
                self.clear_heading();
            }
        }
        #[cfg(not(test))]
        {
            let unit = self.host.unit;
            if let Some([x, y, z]) = self.host.step(|step| step.height_point(height)) {
                let value = ucn_noted::ee_units_ucn_height_at(self.host.class, unit, x, y, z);
                self.host.step(|step| step.finish_height(height, value));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn height_action_records_before_sampling_and_preserves_signed_zero() {
        use crate::units::step::UnitStep;
        let mut w = crate::World::new();
        let mut u = Box::new(crate::world::Unit::new(true));
        u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        u.complex.mHeight = -0.;
        u.complex.mInitialContactHeading = 3.;
        u.physical_model.location.m[0][3] = 4.;
        let (id, handle) = w.units_mut().insert(u, true);
        let mut expected = crate::units::notes::Notes::default();
        expected.action_begin(10);
        w.shared.recording.unit_notes().action_begin(10);
        assert_eq!(UnitStep::new(&mut w, handle, true).height_point(Height::NextWaypoint), None);
        let mode = Height::HereAndClearHeading;
        assert_eq!(UnitStep::new(&mut w, handle, true).height_point(mode).unwrap()[0], 4.);
        UnitStep::new(&mut w, handle, true).finish_height(mode, 0.);
        let u = w.units().get(id).unwrap();
        assert!(u.complex.mHeight.is_sign_negative());
        assert_eq!(u.complex.mInitialContactHeading, -10000.);
        for note in [ActionNote::HeightAtNextWaypoint, ActionNote::HeightHere, ActionNote::ClearHeading] {
            expected.action(note as i32, 0, 0);
        }
        expected.action_end();
        w.shared.recording.unit_notes().action_end();
        assert_eq!(w.shared.recording.unit_notes().commit(8), expected.commit(8));
    }

    #[test]
    fn starting_one_door_can_remove_or_replace_its_neighbor() {
        let mut world = crate::World::new();
        let mut insert = || world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        let (head, _) = insert();
        let (first, a) = insert();
        let (next, _) = insert();
        let (replacement, b) = insert();
        let (last, c) = insert();
        world.units_mut().get_mut(head).unwrap().complex.mNextPart = Some(first);
        world.units_mut().get_mut(first).unwrap().complex.mNextPart = Some(next);
        world.units_mut().get_mut(replacement).unwrap().complex.mNextPart = Some(last);
        let world = std::cell::RefCell::new(world);
        let select = |second| {
            let w = world.borrow();
            door(&w, w.units().get(head), second)
        };
        let mut started = vec![];
        start_doors(select, |id| {
            started.push(id);
            world.borrow_mut().units_mut().get_mut(head).unwrap().complex.mNextPart = Some(replacement);
        });
        assert_eq!(started, [a, c]);
        started.clear();
        start_doors(select, |id| {
            started.push(id);
            world.borrow_mut().units_mut().get_mut(head).unwrap().complex.mNextPart = None;
        });
        assert_eq!(started, [b]);
        start_doors(select, |_| panic!("missing gate door"));
    }

    #[test]
    fn kill_follows_links_after_each_callback() {
        let part = Cell::new((5, 2));
        let mut killed = vec![];
        kill_chain(
            |previous| match previous {
                None => Some((4, 1)),
                Some(1) => Some(part.get()),
                _ => None,
            },
            |owner, id| {
                killed.push((owner, id));
                part.set((6, 3));
            },
        );
        assert_eq!(killed, [(4, 1), (6, 3)]);
    }

    #[test]
    fn takeoff_resolves_a_high_saved_id_to_its_owners_control() {
        let mut world = crate::World::new();
        let player = crate::ids::PlayerId::new(1).unwrap();
        let control = world.atcs_mut().insert(Default::default());
        let mut p = Box::new(crate::world::Player::new());
        p.objects.mAirTraffic[0] = Some(control);
        world.set_player(player, p);
        let mut u = Box::new(crate::world::Unit::new(true));
        u.rts.mPlayer = Some(player);
        u.rts.mUnitID = 0xffff_1234;
        let (id, object) = world.units_mut().insert(u, true);
        let mut carrier = crate::world::Unit::new(true);
        carrier.complex.mExitingUnitID = 0xffff_1234u32 as _;
        carrier.complex.mCargo.push(Some(id));
        assert_eq!(takeoff(&world, &carrier), Some((control, object)));
        world.units_mut().remove(id);
        assert!(takeoff(&world, &carrier).is_none());
    }
    #[test]
    fn contact_is_flat_and_keeps_equal_signed_zeros() {
        let mut at = GeTransformation::default();
        at.m[1][1] = 1.;
        at.m[2][3] = 5.;
        let mut pos = Ge3DPoint { x: -0., y: 0., z: 0. };
        let mut yaw = 0.;
        remember_contact(&at, &mut pos, &mut yaw);
        assert!(pos.x.is_sign_negative());
        at.m[0][3] = 2.;
        remember_contact(&at, &mut pos, &mut yaw);
        assert_eq!([pos.x, pos.y, pos.z], [2., 0., 0.]);
    }
}
