//! Bind the pointer repair to the live unit and its owning player.

use super::*;
use crate::units::cu_body::game::Game;
use crate::units::dop_records::{RecordEdit, RecordUpdate};
use crate::units::{cu_body, goal_calls, goal_obj, goals, host_fwd, player_lists, rec, tech_cases};
use crate::world::unit::PendingComplexUnitRefs;
use crate::world::unit_fields::behavior_id_from_index;

struct Repair {
    unit: u64,
    version: Version,
}

impl GoalRepair for Repair {
    fn queues(&self) -> usize {
        goals::unit_queues(self.unit).len()
    }
    fn goal(&self, queue: usize, index: usize) -> Option<u64> {
        goals::with_queue(self.unit, queue, |q| q.goal(index)).flatten()
    }
    fn repair(&mut self, goal: u64) -> i32 {
        goal_obj::invoke(
            goal,
            crate::units::rust_goal::GoalAction::Repair,
            (self.version.major.into(), self.version.minor.into()),
        ) as i32
    }
    fn kind(&self, goal: u64) -> u8 {
        goal_obj::goal_kind_at(goal as usize)
    }
    fn restore_attacker(&mut self, goal: u64) {
        use crate::combat::goal_attack::*;
        if ee_combat_attack_of(goal).attacker != self.unit {
            set_attacker(goal, self.unit);
        }
    }
    fn repatrol(&mut self) {
        crate::units::player_rest::add_to_repatrol(
            &mut crate::units::player_rest::game::Game,
            self.player(),
            self.unit,
        );
    }
    fn auto(&self, goal: u64) -> bool {
        goal_calls::ee_units_location_goal_of(goal).auto_waypoint
    }
    fn resume_build(&mut self, goal: u64) {
        self.edit(UnitEdit::CurrentResearch(crate::units::build::technology(goal)));
    }
    fn clear(&mut self, queue: usize) {
        goals::clear_queue(self.unit, queue);
    }
    fn idle_after_failure(&mut self) {
        if self.has_class() && self.command() != 6000 {
            cu_body::start_action(&mut Game::default(), self.unit, ACTION_IDLE);
            if self.read(|u| u.complex.mCurrentPhysicsAction) != PHYSICS_ACTION_REPAIRED {
                self.edit(UnitEdit::PhysicsAction(PHYSICS_ACTION_REPAIRED));
            }
        }
    }
}

pub(crate) fn model_parts(unit: u64) -> i64 {
    let model = host_fwd::unit_model_state(unit);
    model.assets.graphics.turret_count(model.handle) as i64
}

impl Repair {
    fn read<R: Default>(&self, f: impl FnOnce(&Unit) -> R) -> R {
        rec::with_unit(self.unit, f).unwrap_or_default()
    }
    fn pending(&self, f: impl FnOnce(&PendingComplexUnitRefs) -> u32) -> u32 {
        self.read(|u| u.pending_load_refs().map_or(0, f))
    }
    fn player(&self) -> u64 {
        crate::units::unit_queries::UnitQueries { unit: self.unit, class: 0 }
            .inspect_target(|t| rec::player_handle_in(t.world, t.unit().and_then(|u| u.rts.mPlayer)))
    }
    fn has_class(&self) -> bool {
        self.read(|u| u.unit.mUnitClass.is_some())
    }
    fn edit(&self, edit: UnitEdit) {
        RecordEdit::Unit(edit).commit(self.unit);
    }
    fn command(&self) -> u32 {
        crate::world::RecordRead::scope(|t| rec::unit_view(t, self.unit).map_or(0, |u| u.command_type()))
    }

    fn patrol(&self, result: i32) -> i32 {
        crate::units::dop_records::RestorePatrol(result).commit(self.unit)
    }
    fn research(&self) {
        let current = self.read(|u| u.complex.mCurrentResearch);
        if current == TECH_NONE {
            self.edit(UnitEdit::ProductionTime(0));
        } else if current < TECH_LIMIT && !tech_cases::repair_technology(self.unit, current, false) {
            self.edit(UnitEdit::CurrentResearch(TECH_NONE));
            self.edit(UnitEdit::ProductionTime(0));
        }
        if crate::units::cls_dispatch::class_is_land_building(rec::unit_class_handle(self.unit)) {
            let current = self.read(|u| u.complex.mCurrentResearch);
            if current != TECH_NONE && current < TECH_LIMIT {
                tech_cases::repair_technology(self.unit, current, true);
            }
        }
        let queue = self.read(|u| u.complex.mBuildQueue.clone());
        let restored = repair_build_queue(queue, |tech| tech_cases::repair_technology(self.unit, tech, true));
        self.edit(UnitEdit::BuildQueue(restored));
    }

    fn gathered_and_owner(&self) -> bool {
        if let Some(gathered) = links::Resource::Gathered.commit(self.unit) {
            crate::units::cu_misc::set_gathered_resource(&mut Game::default(), self.unit, gathered);
        }
        let allow_ghosts = crate::save_versions::EESaveHasGhosts(self.version.major, self.version.minor);
        match (links::References { allow_ghosts }).commit(self.unit) {
            std::ops::ControlFlow::Continue(missing_owner) => missing_owner,
            std::ops::ControlFlow::Break(init) => {
                let unit = init.create();
                links::CreatedAttacker { unit, record: init.record }.commit(self.unit)
            }
        }
    }
    // Repair uses the stats graphic, even while the linked model is a foundation.
    fn stats_model(&self) -> host_fwd::UnitModel {
        crate::units::player_units::UnitQuery::Unit(self.unit)
            .read(|world, handle| {
                let record = rec::unit_in(world, handle);
                let model = record.and_then(|u| world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)));
                host_fwd::UnitModel::from_record(
                    world,
                    record,
                    model.map_or(0, |stats| stats.links.mModel.raw() as u64),
                )
            })
            .expect("repair on a registered game")
    }
    fn model_and_wonder(&self) {
        let parts = model_parts(self.unit) as usize;
        self.edit(UnitEdit::ResizeTurrets(parts));
        let model = self.stats_model();
        let (start, last) = model
            .assets
            .graphics
            .fields(model.handle)
            .map(|g| (g.mStartFrames[model.animation], g.mLastFrames[model.animation]))
            .unwrap_or_default();
        if last <= model.frame {
            crate::units::cu_small::set_animation_frame(&mut Game::default(), self.unit, start as i64);
        }
        let research = self.read(|u| u.complex.mCurrentResearch);
        if research != TECH_NONE {
            host_fwd::UnitMedia::LoadTechnology(research).post(self.unit);
        }
        let tech = rec::with_unit_class(self.unit, |_, class| class.fields.mTechnology).unwrap_or_default();
        let node = host_fwd::tech_node_ptr(self.player(), i64::from(tech));
        let kind = rec::with_node_data(node, |d| d.fields.mKind);
        let (hp, built) = self.read(|u| (u.unit.mHitPoints, u.complex.mIsBuilt));
        if let Some(loading) = wonder_timer(self.version, kind, hp, built) {
            let refs = crate::units::player::refs_of(self.player()).expect("a player host");
            crate::units::player::with_ref(&refs, |p| p.add_wonder(self.unit, loading));
        }
    }
    fn held_and_holder(&self, stranded: bool) {
        links::Held.commit(self.unit);
        if stranded {
            player_lists::player_op(
                self.player(),
                player_lists::PlayerList::Stranded,
                player_lists::ListOp::Add(self.unit),
            );
        }
    }

    fn behavior_and_resources(&self) {
        let index = self.pending(|p| p.behavior);
        let current = self.read(|u| u.complex.mBehavior);
        let class = rec::with_unit_class(self.unit, |_, class| class.links.mBehavior).flatten();
        self.edit(UnitEdit::Behavior(behavior(self.version, index, current, class, behavior_id_from_index)));
        if self.player() != 0 {
            let model = self.stats_model();
            let part = model.assets.graphics.part(model.handle, model.animation, crate::geom::graphic::Tags::Count);
            if part.tag_count.is_some_and(|count| count as u32 <= model.weapon_tag as u32) {
                self.edit(UnitEdit::WeaponTag(0));
            }
        }
        if let Some(last) = links::Resource::Last.commit(self.unit) {
            crate::units::cu_world::set_last_resource(&mut Game::default(), self.unit, last);
        }
    }

    fn effects_and_goals(&self, auto: bool) {
        use crate::tech::{area_effect::UnitEffectList, area_records::AreaLinks};
        let (saved, expired) =
            crate::units::unit_queries::UnitQueries { unit: self.unit, class: 0 }.inspect_target(|target| {
                let u = target.unit().expect("live effect owner");
                let expired = (u.unit.mHitPoints < 1).then(|| {
                    AreaLinks::capture(target.world, self.unit, UnitEffectList::Generated).expect("live effect owner")
                });
                (u.complex.mNumAreaEffects, expired)
            });
        if let Some(links) = expired {
            links.release();
            self.edit(UnitEdit::ClearReleasedEffects);
        } else {
            crate::units::cu_world::make_area_effects(&mut Game::default(), self.unit);
            if crate::save_versions::EESaveHasRunningState(self.version.major, self.version.minor) {
                self.edit(UnitEdit::AreaEffects(saved));
            }
        }
        goals::refresh_both(self.unit);
        if auto {
            trim_waypoints(goals::queue_len(self.unit, 0).unwrap_or(0), || {
                let goal = goals::with_queue(self.unit, 0, |q| q.goal(q.len().wrapping_sub(1))).flatten().unwrap_or(0);
                if goal == 0 || self.kind(goal) != Goal::kGoalLocation as u8 || !self.auto(goal) {
                    return false;
                }
                goals::pop_delete_queue(self.unit, 0, false);
                true
            });
        }
        let rot = rec::with_unit_class(self.unit, |_, class| class.fields.mRottingTime).unwrap_or(0);
        if rot < self.read(|u| u.complex.mRottingAwayTime) {
            self.edit(UnitEdit::RottingTime(rot));
        }
        if self.version.major == 0 && self.version.minor <= 0xca {
            RecordEdit::ClassDeletability.commit(self.unit);
        }
        let category = rec::with_unit_class(self.unit, |_, class| class.fields.mCategory).unwrap_or(0);
        if matches!(category, 6 | 0x16) && self.command() == 6001 && self.read(|u| u.unit.mResourceAmount) != 0 {
            self.edit(UnitEdit::Resource(0));
        }
    }
}

/// Repair may call back into the world through goals, media and reference
/// changes. Only the saved IDs needed for the next step are fetched at a time.
pub(crate) fn repair_pointers(unit: u64, major: u32, minor: u32) -> i64 {
    let version = Version { major, minor };
    let mut repair = Repair { unit, version };
    if repair.read(|u| u.complex.mCommand.is_none() && u.unit.mUnitClass.is_some()) {
        cu_body::start_action(&mut Game::default(), unit, ACTION_IDLE);
    }
    if !repair.has_class() {
        repair.edit(UnitEdit::ClearClassless);
        return repair_goals(&mut repair, version, false).0.into();
    }
    links::CitizensAndCargo.commit(unit);
    let (result, auto) = repair_goals(&mut repair, version, true);
    let result = repair.patrol(result);
    let missing_transport = links::Parts.commit(unit);
    repair.research();
    let missing_owner = repair.gathered_and_owner();
    repair.model_and_wonder();
    repair.held_and_holder(missing_transport || missing_owner);
    repair.behavior_and_resources();
    repair.effects_and_goals(auto);
    result.into()
}
