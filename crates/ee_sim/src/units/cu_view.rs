//! Typed complex-unit services and shared reads for goals, classes and combat.

use crate::units::atc;
use crate::units::cu_records::Query;
use crate::units::cu_records::RecordQuery;

use crate::units::goals;
use crate::units::rec;

fn pm<T>(h: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

/// `player->mAirTraffic[kind - 1]`
fn player_atc(player: u64, kind: i64) -> Option<crate::ids::AtcId> {
    crate::units::uc_view::player_atc(player, kind)
}

fn p(h: u64) -> *mut std::ffi::c_void {
    pm(h)
}

fn ulong(v: u32) -> i64 {
    v as u64 as i64
}

use crate::ids::GoalId;
use crate::units::rec::with_unit;

/// A unit object's records, by its handle.
#[derive(Clone, Copy)]
struct U(u64);

impl U {
    /// `mPlayer` (an `EEPlayer*`)
    fn player(self) -> u64 {
        LocalOwnership.live(self.0).owner
    }
    /// `mObjectKind`
    fn object_kind(self) -> u8 {
        with_unit(self.0, |u| u.rts.mObjectKind.mValue).unwrap_or(0)
    }
    /// `mPhysicalModel.frame`
    fn frame(self) -> u32 {
        with_unit(self.0, |u| u.physical_model.frame).unwrap_or(0)
    }
    /// `mComplexUnit`
    fn complex(self) -> U {
        U(rec::complex_handle(self.0))
    }
    /// `mCommand ? mCommand->mType : 0`
    fn command_type(self) -> u32 {
        crate::world::RecordRead::scope(|t| crate::units::rec::unit_view(t, self.0).map_or(0, |u| u.command_type()))
    }
    /// `mPhysicalModel.GetLocation()`'s x, y, z (the transformation's last column)
    fn location(self, i: usize) -> f32 {
        with_unit(self.0, |u| u.physical_model.location.m[i][3]).unwrap_or(0.0)
    }
}

/// `gWorld.mMap->GetTile(x, y)` (0 off the map or without a map; the arguments as the `unsigned long`s it takes)
pub(crate) fn map_tile(x: i64, y: i64) -> i64 {
    let ux = x as i32 as u32 as u64 as i64;
    let uy = y as i32 as u32 as u64 as i64;
    crate::units::rec::MapSource::Active(0)
        .read(|_, m| m.tile(ux, uy).map_or(0, |tile| tile.as_handle() as i64))
        .unwrap_or(0)
}

pub(super) use crate::units::eu_more::record::UnitEdit;

impl crate::units::uh_body::UnitProperties for crate::units::uh_body::game::UhGame<'_> {
    fn map_tile(&mut self, x: i64, y: i64) -> u64 {
        self.0.inspect(|w| {
            w.map().and_then(|m| m.tile(i64::from(x as u32), i64::from(y as u32))).map_or(0, |tile| tile.as_handle())
        })
    }
    fn tile_height(&mut self, tile: u64) -> f32 {
        self.tile(tile, crate::world::Tile::height).unwrap_or(0.)
    }
    fn object_id(&mut self, unit: u64) -> u32 {
        self.0.inspect(|w| w.units().get_by_handle(unit).map_or(0, |u| u.rts.mUnitID))
    }
    fn set_shift_queued(&mut self, unit: u32) {
        self.0.update(|w| {
            let actor = w.unit_ids.resolve(unit, crate::units::ffi::UnitLookup::Live) as u64;
            UnitEdit::QueueShiftBuild.apply_in(w, actor);
        });
    }
    fn player_id(&mut self, player: u64) -> u32 {
        self.0.inspect(|w| w.player_by_handle(player).map_or(0, |p| p.rts.mPlayerID))
    }
    fn resolve_unit(&mut self, unit: u32) -> u64 {
        self.0.inspect(|w| w.unit_ids.resolve(unit, crate::units::ffi::UnitLookup::Live) as u64)
    }
    fn max_velocity(&mut self, unit: u32) -> f32 {
        self.inspect_order(unit, |order| {
            order
                .unit()
                .and_then(|u| order.world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)))
                .map_or(0., |stats| stats.fields.mMaxVelocity)
        })
    }
    fn goal_state(&mut self, unit: u32) -> u64 {
        self.inspect_order(unit, |order| order.unit().and_then(|u| u.complex.mGoalState).map_or(0, GoalId::to_raw))
    }
    fn goal_kind(&mut self, goal: u64) -> u8 {
        self.0.inspect(|w| crate::units::goal_obj::goal_kind_at_in(w, goal as usize))
    }
    fn has_tile_node(&mut self, unit: u64) -> bool {
        self.0.inspect(|w| w.units().get_by_handle(unit).is_some_and(|u| u.rts.mTileNode.is_some()))
    }
    fn can_garrison(&mut self, unit: u32) -> bool {
        self.inspect_order(unit, |order| {
            order.unit().and_then(|u| order.world.class(u.unit.mUnitClass?)).is_some_and(|c| c.fields.mCanGarrison)
        })
    }
}

/// Keep the distinction between a missing viewer and an unowned unit.
#[derive(Clone, Copy)]
pub(super) struct Ownership {
    pub(super) viewer: Option<u64>,
    pub(super) owner: u64,
}

#[derive(Clone, Copy)]
struct ObstacleWait;
impl RecordQuery for ObstacleWait {
    type Value = Option<(u64, std::sync::Arc<ee_base::random::RandomStream>)>;

    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let record = rec::unit_in(world, unit);
        if record.is_some_and(|u| u.complex.mBlockingUnit.is_some()) {
            return None;
        }
        let goal = record.and_then(|u| u.complex.mActiveGoal).map_or(0, GoalId::to_raw);
        Some((goal, world.shared.random.clone()))
    }
}

#[derive(Clone, Copy)]
pub(super) struct LocalOwnership;
impl RecordQuery for LocalOwnership {
    type Value = Ownership;
    fn resolve(self, world: &crate::World, unit: u64) -> Ownership {
        let viewer = crate::world::WorldView::from_world(world).and_then(|w| w.current_player()).map(|p| p.handle());
        let owner = rec::player_handle_in(world, rec::unit_in(world, unit).and_then(|u| u.rts.mPlayer));
        Ownership { viewer, owner }
    }
}

/// `mGoalQueues[queue].mGoals[index]` of a unit (None past the queues; 0 past the goals)
fn goal_at(unit: u64, queue: usize, index: usize) -> Option<u64> {
    goals::with_queue(unit, queue, |q| q.goal(index).unwrap_or(0))
}

fn traffic_for(unit: u64, traffic: Option<i64>) -> Option<crate::ids::AtcId> {
    crate::units::player_units::UnitQuery::Unit(unit).read(|world, handle| {
        let unit = world.units().get_by_handle(handle)?;
        let kind = match traffic {
            Some(kind) => kind,
            None => i64::from(world.class(unit.unit.mUnitClass?)?.fields.mAirTrafficType),
        };
        atc::controller(world, unit, kind)
    })?
}
impl crate::units::uai_cond::UaiHost for crate::units::cls_host::ClsGame {
    fn behavior(&mut self, unit: u64) -> ee_data::tables::EeDataUnitBehaviorFields {
        let id = crate::units::rec::with_unit(unit, |u| u.complex.mBehavior).flatten();
        crate::world::unit_fields::behavior_fields(id).unwrap_or_default()
    }
    fn conversion(&mut self, priest: u64, target: u64) -> (bool, Option<bool>) {
        crate::units::ucp_people::game::conversion(priest, target)
    }

    fn uai_location(&mut self, unit: u64) -> [f32; 3] {
        crate::units::cls_condition::CondHost::location(self, unit)
    }
    fn goal_kind(&mut self, goal: u64) -> u8 {
        crate::units::goal_obj::goal_kind_at(goal as usize)
    }
    fn nearby_search(&mut self, unit: u64, goal: u64) -> Option<crate::units::uai_cond::NearbySearch> {
        crate::units::player_units::UnitQuery::Unit(unit)
            .read(|world, unit| crate::units::uai_cond::NearbySearch::read(world, unit, goal))?
    }
    fn goal_b1c(&mut self, goal: u64) -> bool {
        crate::units::goal_obj::goal_b1c(goal)
    }
    fn find_target_near(&mut self, unit: u64, x: i32, y: i32, radius: f32) -> u64 {
        crate::units::uu_body::find_target_near(&mut crate::units::uu_body::game::host(), unit, [x, y], radius)
    }
    fn find_nearby_target(&mut self, unit: u64) -> u64 {
        crate::units::uu_body::find_nearby_target(&mut crate::units::uu_body::game::host(), unit)
    }
    fn goal_state(&mut self, unit: u64) -> u64 {
        with_unit(unit, |u| u.complex.mGoalState.map_or(0, GoalId::to_raw)).unwrap_or(0)
    }
    fn obstacle_state(&mut self, unit: u64) -> crate::units::uai_cond::ObstacleState {
        use crate::units::uai_cond::ObstacleState;
        let Some((goal, stream)) = ObstacleWait.live(unit) else { return ObstacleState::Blocked };
        let random = stream.generate() * (1.25 - 0.75) + 0.75;
        ObstacleState::Waiting { goal, random }
    }
    fn is_land_building(&mut self, target: u64) -> bool {
        crate::units::cls_dispatch::class_is_land_building(crate::units::uai_fwd_view::class_of(target))
    }
    fn attack_of(&mut self, target: u64) -> f32 {
        crate::units::cu_records::FloatField::Attack.live(target)
    }
    fn category(&mut self, unit: u64) -> u32 {
        rec::with_unit_class(unit, |_, cls| cls.fields.mCategory).unwrap_or(0)
    }
    fn as_complex(&mut self, target: u64) -> u64 {
        if target != 0 && U(target).object_kind() == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
            target
        } else {
            0
        }
    }
    fn new_attack(&mut self, unit: u64, target: u64) -> u64 {
        crate::units::uai_fwd_view::new_attack(unit, target, false) as u64
    }
    fn set_goal(&mut self, unit: u64, goal: u64, keep: bool) {
        crate::units::goals::ee_units_unit_set_goal(unit, goal, keep, 0);
    }
    fn notice_foreign(&mut self, unit: u64, target: u64) {
        crate::units::uai_fwd_view::notice_foreign(crate::units::cu_fwd_view::owner(unit), target);
    }
    fn restart_search(&mut self, unit: u64) {
        crate::units::step::UnitStep::live(unit, |mut step| {
            step.change(crate::units::cu_records::Change::RestartSearch)
        });
    }
    fn find_drop(&mut self, unit: u64, point: &mut [f32; 3]) -> u64 {
        crate::combat::cg_query::ee_units_cgq_find_drop_location(unit, 0, point)
    }
    fn owner_state(&mut self, unit: u64) -> crate::units::uai_cond::OwnerState {
        crate::units::uai_cond::ReadOwner.live(unit)
    }
    fn default_response_range(&mut self) -> f32 {
        ee_data::tables::cp_behavior(48).mFloatValue
    }
    fn valid_tile(&mut self, x: u32, y: u32) -> bool {
        rec::MapSource::terrain(0).read(|_, m| m.terrain.is_valid_tile(x, y)).unwrap_or(false)
    }
    fn in_space(&mut self, unit: u64) -> bool {
        Query::InSpace.live(unit) != 0
    }
    fn stray(&mut self, unit: u64) -> bool {
        let Some((m, tx, ty, height)) =
            with_unit(unit, |u| (u.physical_model.location.m, u.rts.mTileX, u.rts.mTileY, u.complex.mHeight))
        else {
            return false;
        };
        let pt = ee_base::math::types::Ge3DPoint { x: tx as f32 + 0.5, y: ty as f32 + 0.5, z: height };
        let dist = ee_base::math::types::GeTransformation { m }.distance_to_point(pt);
        let max = crate::units::host_fwd::world_float(
            ee_data::world_constants::EEWorldConstant::kWorldTileStrayDistance as u32,
        );
        dist > max
    }
    fn motion(&mut self, unit: u64) -> crate::units::uai_cond::Motion {
        rec::with_unit_and_class(unit, |_, u, cls| crate::units::uai_cond::Motion {
            melee: cls.is_some_and(|c| c.fields.mIsMelee),
            category: cls.map_or(0, |c| c.fields.mCategory),
            velocity: u.complex.mVelocity,
            collisions: u.complex.mCollisionResolutionCount,
        })
        .unwrap_or_default()
    }
    fn clear_collision_count(&mut self, unit: u64) {
        use crate::units::eu_more::UnitRecords;
        crate::units::eu_more::Game.records(|w| UnitEdit::ClearCollisionCount.apply_in(w, unit));
    }
    fn ground_point(&mut self, point: [f32; 3]) -> f32 {
        crate::terrain::ground::project(0, point)[2]
    }
    fn has_queued_build(&mut self, unit: u64) -> bool {
        with_unit(unit, |u| !u.complex.mCitizenBuildQueue.is_empty()).unwrap_or(false)
    }
    fn pop_build_target(&mut self, unit: u64) -> u64 {
        crate::units::cu_world::pop_build_target(&mut crate::units::cu_body::game::Game::default(), unit)
    }
    fn new_build_repair(&mut self, unit: u64, site: u64) -> u64 {
        crate::units::goal_calls::build(true, crate::units::cu_fwd_view::owner(unit), site)
    }
    fn start_action(&mut self, unit: u64, action: i32) {
        crate::units::uai_fwd_view::start_action(unit, i64::from(action));
    }
    fn select_to_release(&mut self, unit: u64, class: u64) -> bool {
        crate::units::ucn_noted::ee_units_ucn_select_to_release(class, unit)
    }
    fn erupt_volcano(&mut self, unit: u64, class: u64) -> bool {
        crate::units::uc_rest::game::erupt_volcano(class, unit)
    }
    fn has_sunk(&mut self, unit: u64, class: u64) -> bool {
        crate::units::uck_dispatch::game::has_sunk(class, unit)
    }
    fn enemies_near(&mut self, unit: u64, class: u64) -> bool {
        crate::units::ucn_noted::ee_units_ucn_gate_near(class, unit, false)
    }
    fn passer_near(&mut self, unit: u64, class: u64) -> bool {
        crate::units::ucn_noted::ee_units_ucn_gate_near(class, unit, true)
    }
    fn traffic_queue_length(&mut self, unit: u64) -> u32 {
        crate::units::rec::with_unit_and_class(unit, |world, airport, class| {
            let id = atc::controller(world, airport, i64::from(class?.fields.mAirTrafficType))?;
            Some(world.atcs().get(id).expect("live AtcId").queue_length(unit))
        })
        .flatten()
        .unwrap_or_default()
    }
    fn exiting_id(&mut self, unit: u64) -> Option<u32> {
        let id = with_unit(unit, |u| u.complex.mExitingUnitID).unwrap_or(0);
        (id != -1).then_some(id as u32)
    }
    fn find_passenger(&mut self, unit: u64, id: u32) -> u64 {
        crate::units::uai_fwd_view::find_passenger(unit, id)
    }
    fn clearance(&mut self, cargo: u64) -> bool {
        with_unit(cargo, |u| u.complex.mIsClearanceGranted).unwrap_or(false)
    }
    fn clear_exiting(&mut self, unit: u64) {
        use crate::units::eu_more::UnitRecords;
        crate::units::eu_more::Game.records(|w| UnitEdit::ExitingUnit(-1).apply_in(w, unit));
    }
    fn world_unit(&mut self, id: u32) -> u64 {
        crate::units::player_units::UnitQuery::WorldId(id).read(|_, h| h).unwrap_or_default()
    }
    fn complex_of(&mut self, target: u64) -> u64 {
        U(target).complex().0
    }
    fn remove_plane(&mut self, unit: u64, plane: u64) {
        if let Some(c) = traffic_for(unit, None) {
            atc::host_remove_plane(c, p(unit), p(plane));
        }
    }
}

impl crate::units::cu_body::UnitProperties for crate::units::cu_body::game::Game {
    fn keep_strongest(&mut self, unit: u64) {
        use crate::units::cu_records::{Change, Field};
        let kept = crate::tech::area_effect::UnitEffectList::Affecting
            .live(unit)
            .expect("live effect owner")
            .replace_affecting();
        crate::units::step::UnitStep::live(unit, |mut step| step.change(Change::Field(Field::ReplaceAffecting(kept))));
    }
    fn release_container(&mut self, unit: u64) {
        let target = crate::units::cu_records::Query::Container.live(unit) as u64;
        crate::units::cu_cargo::release_cargo(&mut crate::units::cu_body::game::Game::default(), target, unit);
    }
    fn build_target_dereference(&mut self, unit: u64, index: i64) {
        let target = crate::units::cu_records::Query::BuildTarget(index as usize).live(unit) as u64;
        crate::units::cu_fwd_view::unit_dereference(target);
    }
    fn build_queue(&mut self, unit: u64, step: crate::units::cu_world::BuildQueueStep) -> Option<u64> {
        crate::units::step::UnitStep::live(unit, |u| u.build_queue(step))
    }
    fn citizen_front_dereference(&mut self, _unit: u64, target: u64) {
        crate::units::cu_fwd_view::unit_dereference(target);
    }
    fn cargo_dereference_at(&mut self, unit: u64, index: i64) {
        let target = crate::units::cu_records::Query::Cargo(index as usize).live(unit) as u64;
        crate::units::cu_fwd_view::unit_dereference(target);
    }
    fn first_queue_len(&mut self, unit: u64) -> usize {
        goals::queue_len(unit, 0).unwrap_or(0)
    }
    fn queue_front_goal(&mut self, unit: u64, queue: usize) -> u64 {
        goal_at(unit, queue, 0).unwrap_or(0)
    }
    fn queue_goal_count(&mut self, unit: u64, queue: usize) -> usize {
        goals::queue_len(unit, queue).unwrap_or(0)
    }

    fn queue_goal_at(&mut self, unit: u64, slot: (usize, usize)) -> u64 {
        let (queue, index) = slot;
        goal_at(unit, queue, index).unwrap_or(0)
    }

    fn goal_changed(&mut self, unit: u64, goal: u64, slot: (usize, usize)) -> bool {
        let (queue, index) = slot;
        goals::with_queue(unit, queue, |q| q.goal(index) != Some(goal)).unwrap_or(false)
    }
    fn model_start_frame(&mut self, graphic: &super::cu_body::AnimationModel, part: i64) -> i32 {
        graphic.fields().map(|g| g.mStartFrames[part as usize] as i32).unwrap_or(0)
    }
    fn model_last_frame(&mut self, graphic: &super::cu_body::AnimationModel, part: i64) -> i32 {
        graphic.fields().map(|g| g.mLastFrames[part as usize] as i32).unwrap_or(0)
    }
    fn model_sound1_frame(&mut self, graphic: &super::cu_body::AnimationModel, part: i64) -> u32 {
        graphic.fields().map(|g| g.mSound1Frames[part as usize]).unwrap_or(0)
    }
    fn model_sound2_frame(&mut self, graphic: &super::cu_body::AnimationModel, part: i64) -> u32 {
        graphic.fields().map(|g| g.mSound2Frames[part as usize]).unwrap_or(0)
    }
    fn graphic_start_frame(&mut self, graphic: &super::cu_body::AnimationModel, part: i64) -> u32 {
        graphic.fields().map(|g| g.mStartFrames[part as usize]).unwrap_or(0)
    }
    fn graphic_frame_count(&mut self, graphic: &super::cu_body::AnimationModel, part: i64) -> u32 {
        graphic.fields().map(|g| g.mFrameCounts[part as usize]).unwrap_or(0)
    }
    fn graphic_last_frame(&mut self, graphic: &super::cu_body::AnimationModel, part: i64) -> u32 {
        graphic.fields().map(|g| g.mLastFrames[part as usize]).unwrap_or(0)
    }
    fn refund_total(&mut self, player: u64, index: i64) -> i32 {
        crate::units::player::with_player(crate::units::player::PlayerLookup::SlotOf(player), |p| {
            p.saved.mInsuranceRefunds.get(index as usize).copied()
        })
        .flatten()
        .unwrap_or(0)
    }
    fn resource(&mut self, player: u64, index: i64) -> i32 {
        crate::units::player::with_player(crate::units::player::PlayerLookup::SlotOf(player), |p| {
            p.saved.mResourceCaps.get(index as usize).copied()
        })
        .flatten()
        .unwrap_or(0)
    }
    fn set_refund_total(&mut self, player: u64, refund: (i64, i64)) {
        let (index, total) = refund;
        crate::units::player::with_player_mut(crate::units::player::PlayerLookup::SlotOf(player), |p| {
            if let Some(slot) = p.saved.mInsuranceRefunds.get_mut(index as usize) {
                *slot = total as i32;
            }
        });
    }
    fn add_contact(&mut self, owner: u64, other: u64) {
        crate::units::cu_cargo::add_contact(&mut crate::units::cu_body::game::Game::default(), owner, other);
    }
    fn replace_cargo_with_this(&mut self, unit: u64, replacement: (u64, u64)) {
        let (container, other) = replacement;
        crate::units::cu_cargo::replace_cargo(
            &mut crate::units::cu_body::game::Game::default(),
            container,
            other,
            unit,
        );
    }
    fn unit_start_action(&mut self, other: u64, action: i64) {
        crate::units::cu_body::start_action(
            &mut crate::units::cu_body::game::Game::default(),
            other,
            action as i32 as i64,
        );
    }
    fn part_atc_add_airport(&mut self, part: u64, controller: (u64, i64)) {
        let (player, traffic) = controller;
        if let Some(control) = player_atc(player, traffic) {
            atc::host_add_airport(control, p(part));
        }
    }
    fn cargo_added(&mut self, unit: u64, cargo: u64, flag: bool) {
        if !flag {
            crate::units::uck_dispatch::game::cargo_population(unit, cargo, false);
        }
    }
    fn cargo_removed(&mut self, unit: u64, cargo: u64) {
        crate::units::uck_dispatch::game::cargo_population(unit, cargo, true);
    }
    fn cargo_unloaded(&mut self, unit: u64, cargo: u64) {
        crate::units::uck_dispatch::game::cargo_population(unit, cargo, true);
    }
    fn map_tile(&mut self, x: i64, y: i64) -> u64 {
        map_tile(x, y) as u64
    }
    fn can_stand_on(&mut self, unit: u64, tile: (i64, i64)) -> bool {
        let (x, y) = tile;
        crate::units::uu_ffi::ee_units_uu_can_stand_on(x as i32, y as i32, unit) != 0
    }
    fn move_to_tile(&mut self, unit: u64, tile: (i32, i32)) {
        let (x, y) = tile;
        crate::units::eu_body::game::move_to(unit, (i64::from(x), i64::from(y)), false);
    }
    fn move_to_update(&mut self, unit: u64, update: bool, tile: (i32, i32)) {
        let (x, y) = tile;
        crate::units::eu_body::game::move_to(unit, (i64::from(x), i64::from(y)), update);
    }
    fn tile_destination(&mut self, x: i64, y: i64, dest: &mut [f32; 4]) {
        let tile = map_tile(x, y);
        if tile != 0 {
            dest[0] = x as i32 as f32;
            dest[1] = y as i32 as f32;
            dest[2] = rec::with_tile_mut(tile as u64, |t| t.height()).unwrap_or(0.0);
        }
    }
    fn move_to_location(&mut self, unit: u64, update: bool, point: [f32; 2]) {
        crate::units::cu_world::move_to_location(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            point[0],
            point[1],
            update,
        );
    }

    fn command_type(&mut self, unit: u64) -> u32 {
        U(unit).command_type()
    }
    fn unit_tile(&mut self, unit: u64) -> u64 {
        rec::TileSource::Unit(unit).handle()
    }
    fn goal_queue_count(&mut self, unit: u64) -> usize {
        goals::unit_queues(unit).len()
    }
    fn create_death_unit(&mut self, unit: u64) {
        crate::units::uc_body::create_death_unit(
            &mut crate::units::uc_body::game::Game::default(),
            rec::unit_class_handle(unit),
            unit,
        );
    }
    fn start_action(&mut self, unit: u64, action: i64) {
        crate::units::cu_body::start_action(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            action as i32 as i64,
        );
    }
    fn play_effect(&mut self, unit: u64, technology: i64) {
        crate::units::cu_misc::play_effect(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            technology as i32 as i64,
        );
    }
    fn clear_goals(&mut self, unit: u64) {
        crate::units::cu_life::clear_goals(&mut crate::units::cu_body::game::Game::default(), unit, 0);
    }
    fn update_jit(&mut self, unit: u64) {
        crate::units::cu_cargo::update_jit(&mut crate::units::cu_body::game::Game::default(), unit);
    }
    fn kill_cargo(&mut self, unit: u64) {
        crate::units::cu_cargo::kill_cargo(&mut crate::units::cu_body::game::Game::default(), unit);
    }
    fn cancel_queued_production(&mut self, unit: u64) {
        crate::units::cu_cargo::cancel_queued_production(&mut crate::units::cu_body::game::Game::default(), unit);
    }
    fn release_fire_effect(&mut self, unit: u64) {
        crate::units::cu_misc::release_fire_effect(&mut crate::units::cu_body::game::Game::default(), unit);
    }
    fn release_conversion_effect(&mut self, unit: u64) {
        crate::units::cu_world::release_conversion_effect(&mut crate::units::cu_body::game::Game::default(), unit);
    }
    fn update_camouflage(&mut self, unit: u64, action: i64) {
        crate::units::cu_misc::update_camouflage(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            crate::units::cu_misc::CamouflageCommand::Requested(action as u32),
        );
    }
    fn update_camouflage_command(&mut self, unit: u64) {
        crate::units::cu_misc::update_camouflage(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            crate::units::cu_misc::CamouflageCommand::Current,
        );
    }
    fn relink_inactive_part(&mut self, unit: u64, part: u64) {
        crate::units::cu_misc::unlink_previous(self, unit);
        crate::units::step::UnitStep::live(unit, |mut step| {
            crate::units::cu_misc::attach_part(&mut step, part);
            crate::app::active_ffi::queue_unit_in(step.world, unit, false);
        });
    }
    fn add_build_target_unit(&mut self, unit: u64, target: u64) {
        crate::units::cu_cargo::add_build_target(&mut crate::units::cu_body::game::Game::default(), unit, target);
    }
    fn release_cargo(&mut self, unit: u64, cargo: u64) {
        crate::units::cu_cargo::release_cargo(&mut crate::units::cu_body::game::Game::default(), unit, cargo);
    }
    fn take_off_map(&mut self, _unit: u64, other: u64) {
        crate::units::cu_misc::take_off_map(&mut crate::units::cu_body::game::Game::default(), other);
    }
    fn set_animation_state(&mut self, unit: u64, animation: i64) {
        crate::units::cu_body::set_animation(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            animation as i32 as i64,
            -1,
            false,
        );
    }
    fn update_water_state_off(&mut self, unit: u64) {
        crate::units::cu_misc::update_water_state(&mut crate::units::cu_body::game::Game::default(), unit, false);
    }
    fn set_hit_points(&mut self, unit: u64, hit_points: i64) {
        crate::units::eu_body::game::set_hit_points(unit, hit_points as i32 as i64);
    }
    fn clear_gathered_resource(&mut self, unit: u64) {
        crate::units::cu_misc::set_gathered_resource(&mut crate::units::cu_body::game::Game::default(), unit, 0);
    }
    fn clear_goal_queue(&mut self, unit: u64, index: usize) {
        crate::units::cu_misc::clear_goal_queue(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            index as u32 as i64,
        );
    }
    fn pay_insurance(&mut self, unit: u64, amount: f32) {
        crate::units::cu_body::pay_insurance(&mut crate::units::cu_body::game::Game::default(), unit, amount);
    }
    fn copy_animation(&mut self, unit: u64, other: u64) {
        let anim = with_unit(other, |x| x.complex.mAnimation as i32 as i64).unwrap_or(0);
        crate::units::cu_body::set_animation(&mut crate::units::cu_body::game::Game::default(), unit, anim, -1, false);
    }
    fn clear_holder(&mut self, unit: u64) {
        crate::units::u12a_small::clear_holder(&mut crate::units::cu_body::game::Game::default(), unit);
    }
    fn set_owner(&mut self, unit: u64, owner: u64) {
        crate::units::u12a_small::set_owner(&mut crate::units::cu_body::game::Game::default(), unit, owner);
    }
    fn release_heal_effect(&mut self, unit: u64) {
        crate::units::cu_small::release_heal_effect(&mut crate::units::cu_body::game::Game::default(), unit);
    }
    fn release_sound(&mut self, unit: u64) {
        crate::units::cu_small::release_sound(&mut crate::units::cu_body::game::Game::default(), unit);
    }
    fn copy_sound(&mut self, unit: u64, other: u64) {
        let sound = with_unit(other, |u| crate::ids::SoundInstanceHandle::opt_raw(u.complex.mSound)).unwrap_or(0);
        crate::units::cu_small::set_sound(&mut crate::units::cu_body::game::Game::default(), unit, sound as u64);
    }
    fn set_animation_frame(&mut self, unit: u64, frame: i64) {
        crate::units::cu_small::set_animation_frame(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            frame as u32 as i64,
        );
    }
    fn copy_animation_frame(&mut self, unit: u64, other: u64) {
        crate::units::cu_small::set_animation_frame(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            ulong(U(other).frame()),
        );
    }
    fn patrol_remove(&mut self, unit: u64, group: u64) {
        crate::units::patrol_group::game_remove(group, unit);
    }
    fn patrol_dereference(&mut self, _unit: u64, group: u64) {
        crate::units::patrol_group::game_dereference(group);
    }

    fn atc_remove_airport(&mut self, unit: u64, traffic_type: i64) {
        if let Some(c) = traffic_for(unit, Some(traffic_type)) {
            atc::ee_units_atc_remove_airport(c, p(unit));
        }
    }
    fn atc_remove_cargo(&mut self, unit: u64, traffic_type: i64) {
        if let Some(c) = traffic_for(unit, Some(traffic_type)) {
            atc::host_remove_cargo_weight(c, p(unit));
        }
    }
    fn atc_add_airport(&mut self, unit: u64, traffic_type: i64) {
        if let Some(c) = traffic_for(unit, Some(traffic_type)) {
            atc::host_add_airport(c, p(unit));
        }
    }
    fn atc_clear_airport_queue(&mut self, unit: u64, queue: i64) {
        if let Some(c) = traffic_for(unit, None) {
            atc::host_clear_airport_queue(c, p(unit), queue as u32 as i32);
        }
    }
    fn approach_attach(&mut self, unit: u64) {
        crate::units::uu_fill::game::ee_units_lf_attach_point(unit, &mut [0.0; 3]);
    }
    fn model_frame(&mut self, unit: u64) -> u32 {
        U(unit).frame()
    }
    fn unit_player(&mut self, unit: u64) -> u64 {
        U(unit).player()
    }
    fn location_x(&mut self, unit: u64) -> f32 {
        U(unit).location(0)
    }
    fn location_y(&mut self, unit: u64) -> f32 {
        U(unit).location(1)
    }

    fn in_reach(&mut self, unit: u64, target: u64) -> bool {
        crate::combat::cg_query::cgq_in_reach(unit, target)
    }
    fn cloaked_enemy(&mut self, unit: u64) -> bool {
        crate::units::uu_reads::cloaked_enemy(unit)
    }
    fn not_current_player(&mut self, unit: u64) -> bool {
        let Ownership { viewer, owner } = LocalOwnership.live(unit);
        viewer.is_some_and(|player| player != owner)
    }
    fn drop_path(&mut self, unit: u64) {
        crate::units::waypoints::ee_units_waypoints_drop(unit);
    }
    fn drop_finished_goals(&mut self, unit: u64) {
        goals::ee_units_unit_drop_finished_goals(unit, false);
    }
    fn is_transport(&mut self, unit: u64) -> bool {
        rec::with_unit_class(unit, |_, c| c.fields.is_transport()).unwrap_or(false)
    }
    fn is_air_base(&mut self, unit: u64) -> bool {
        rec::with_unit_class(unit, |_, c| c.fields.is_air_base()).unwrap_or(false)
    }
    fn water_level(&mut self, unit: u64) -> Option<i8> {
        rec::TileSource::Unit(unit)
            .read(|tile| crate::units::cu_misc::water_or_space(tile.terrain_type()).then(|| tile.ai_value()))
            .flatten()
    }
    fn complex_unit(&mut self, _unit: u64, other: u64) -> u64 {
        U(other).complex().0
    }
    fn queued_goal(&mut self, unit: u64, index: i64) -> u64 {
        goals::queued_goal(unit, index as u32 as usize)
    }
    fn refresh_goals(&mut self, unit: u64) {
        goals::refresh_both(unit);
    }
}
