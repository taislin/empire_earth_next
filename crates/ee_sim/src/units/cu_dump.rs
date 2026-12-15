//! Complex-unit diagnostics. Snapshot the fixed fields together and release the
//! world before each goal callback. Callbacks can change the live queue.

use crate::ids::{AreaEffectHandle, GoalId};
#[cfg(test)]
use crate::units::goals;
use crate::units::{goal_obj, rec, rust_goal::GoalAction, script, unit_queries::UnitQueries};

/// Snapshot the fixed fields of the dump from the same world as its two text sections.
fn dump_fill(w: &crate::World, record: &crate::world::Unit) -> crate::units::unit_bulk::EeUnitsComplexDumpIn {
    let c = &record.complex;
    let a = c.mAngularVelocity;
    let point = c.mProjectileStart;
    crate::units::unit_bulk::EeUnitsComplexDumpIn {
        player_id: record.rts.mPlayer.and_then(|id| w.player(id)).map_or(0, |p| p.rts.mPlayerID),
        tile_x: record.rts.mTileX,
        tile_y: record.rts.mTileY,
        angular_velocity: [a.yaw, a.pitch, a.roll],
        build_queue: c.mBuildQueue.len(),
        citizen_build_queue: c.mCitizenBuildQueue.len(),
        collision_tile: [c.mCollisionTile.mX, c.mCollisionTile.mY],
        frame: record.physical_model.frame as i32,
        projectile_start: [point.x, point.y, point.z],
        location: record.physical_model.location.m,
    }
}

/// One printable unit in the world's x-sorted chain. Formatting can invoke
/// simulation callbacks, so the next link is only read after formatting.
pub struct UnitDump {
    id: crate::ids::UnitId,
    unit: u64,
    parts: [String; 2],
    goal: Option<GoalId>,
    action: u32,
    group_action: Option<i32>,
    areas: std::sync::Arc<crate::tech::area_records::AreaRecords>,
    affecting: Vec<AreaEffectHandle>,
    generated: Vec<AreaEffectHandle>,
}

fn action_name(action: u32) -> String {
    let name = script::action_name(action);
    String::from_utf8_lossy(name.strip_suffix(b"\0").unwrap_or(name)).into_owned()
}

fn write_location(text: &mut String, call: goal_obj::GoalCall, point: &mut [f32; 3]) {
    *point = call.point(*point);
    for (axis, v) in ['x', 'y', 'z'].into_iter().zip(*point) {
        if v.is_finite() {
            text.push_str(&format!("OUT OF SYNCH DUMP:  Goal Location ({axis}): {:6.6}\n", f64::from(v)));
        }
    }
}

impl UnitDump {
    pub fn first(world: &crate::World, start: &crate::world::Unit) -> Option<Self> {
        Self::snapshot(world, start).or_else(|| Self::following(world, start))
    }

    pub fn following(world: &crate::World, previous: &crate::world::Unit) -> Option<Self> {
        let mut next = previous.tile_node?.next;
        loop {
            let record = world.units().get_by_handle(next as u64)?;
            if let Some(report) = Self::snapshot(world, record) {
                return Some(report);
            }
            next = record.tile_node?.next;
        }
    }

    pub fn id(&self) -> crate::ids::UnitId {
        self.id
    }

    fn snapshot(w: &crate::World, record: &crate::world::Unit) -> Option<Self> {
        if record.rts.mObjectKind.mValue != crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
            return None;
        }
        let class = w.class(record.unit.mUnitClass?)?;
        let stats = w.upgrade(record.unit.mStats?.raw_u64())?;
        let input = dump_fill(w, record);
        let parts = std::array::from_fn(|part| {
            crate::units::unit_bulk::dump(
                part as u32,
                &record.rts,
                &record.unit,
                &record.complex,
                &class.fields,
                &stats.fields,
                &input,
            )
        });
        let unit = record.as_handle();
        let id = w.units().id_of_handle(unit)?;
        Some(Self {
            id,
            unit,
            parts,
            goal: record.complex.mGoalState,
            action: crate::world::UnitView::from_world_id(w, id).map_or(0, |u| u.command_type()),
            group_action: record
                .complex
                .mActiveGroup
                .map(|group| w.groups().get(group).map_or(0, |g| g.fields.mAction)),
            areas: w.shared.areas.clone(),
            affecting: record.complex.mAffectingAreaEffects.items().to_vec(),
            generated: record.complex.mAreaEffects.items().to_vec(),
        })
    }
    /// Call after releasing the world borrow that produced this snapshot.
    pub fn render(self, format_goal: impl Fn(usize) -> String) -> String {
        self.render_in(&crate::astar::world_view::RegisteredWorld, format_goal)
    }

    /// Call after releasing the world borrow that produced this snapshot, resolving live queues in `owner`.
    pub fn render_in(
        self,
        owner: &dyn crate::world::game_hooks::GameWorld,
        format_goal: impl Fn(usize) -> String,
    ) -> String {
        let unit = self.unit;
        let [mut text, tail] = self.parts;
        let action = self.action;
        text.push_str(&format!("OUT OF SYNCH DUMP:  Action:             {}({})\n", action_name(action), action as i32));
        if let Some(action) = self.group_action {
            text.push_str(&format!("OUT OF SYNCH DUMP:  This unit has an active group with an action of {action}\n"));
        } else {
            text.push_str("OUT OF SYNCH DUMP:  This unit has no active group\n");
        }
        text.push_str("OUT OF SYNCH DUMP:  **************    GOALS        *************\n");
        let mut point = [0.; 3];
        let mut i = 0;
        let query = UnitQueries { unit, class: 0 };
        while let Some(len) = owner.inspect(|w| {
            let target = query.resolve(w);
            let u = target.unit()?;
            (i < u.goal_queues().len()).then(|| u.owned_goal_queue(i).map_or(0, |q| q.len()))
        }) {
            text.push_str(&format!(
                "OUT OF SYNCH DUMP:  ************** GOAL Queue({:6}) Number Of Goals({:6}) *************\n",
                i as i32, len
            ));
            for j in 0..len {
                // The formatter and the location call can each replace the queue.
                let queued = |u: &crate::world::Unit| u.owned_goal_queue(i)?.goal(j);
                let (first, kind) = owner.inspect(|w| {
                    let t = query.resolve(w);
                    let raw = t.unit().and_then(queued).unwrap_or(0);
                    (raw, goal_obj::goal_kind_at_in(t.world, raw as usize))
                });
                text.push_str(&format!(
                    "OUT OF SYNCH DUMP:  Goal Number({:6}) Has a type of:\t{:6}\n",
                    j as i32,
                    i32::from(kind)
                ));
                text.push_str(&format_goal(first as usize));
                let call = owner.inspect(|w| {
                    let t = query.resolve(w);
                    let id = t.unit().and_then(queued).and_then(GoalId::from_raw);
                    goal_obj::GoalLink::read(t.world, id).prepare(GoalAction::Location)
                });
                write_location(&mut text, call, &mut point);
                let (current, auto) = owner.inspect(|w| {
                    let t = query.resolve(w);
                    let raw = t.unit().and_then(queued).unwrap_or(0);
                    (raw, goal_obj::GoalOrder::read_in(t.world.goals(), raw).auto_waypoint())
                });
                if let Some(auto) = auto {
                    if auto {
                        text.push_str("OUT OF SYNCH DUMP:  Location Goal Is An AutoWaypoint\n");
                    } else {
                        text.push_str("OUT OF SYNCH DUMP:  Location Goal Is Not An AutoWaypoint\n");
                    }
                }
                // The original writes each goal a second time after its location.
                text.push_str(&format_goal(current as usize));
            }
            i += 1;
        }
        if let Some(goal) = self.goal {
            let (kind, call) = owner.inspect(|w| {
                let target = query.resolve(w);
                (
                    goal_obj::goal_kind_at_in(target.world, goal.to_raw() as usize),
                    target.current_goal().prepare(GoalAction::Location),
                )
            });
            text.push_str(&format!("OUT OF SYNCH DUMP:  Current Goal:\t{:6}\n", kind as i32));
            write_location(&mut text, call, &mut point);
        }
        text.push_str(&tail);
        if owner
            .inspect(|w| {
                rec::unit_in(w, unit).map(|u| {
                    let path = u.waypoints.as_ref();
                    let len = path.map_or(0, |wp| wp.len());
                    text.push_str(&format!("OUT OF SYNCH DUMP:  Waypoint Size:{len}\n"));
                    if let Some(wp) = path {
                        for i in 0..len {
                            let [x, y, z] = wp.get(i).unwrap().location;
                            text.push_str(&format!(
                                "OUT OF SYNCH DUMP:  Waypoint[{}]: X:{:.6}, Y:{:.6}, Z:{:.6}\n",
                                i as i32,
                                f64::from(x),
                                f64::from(y),
                                f64::from(z)
                            ));
                        }
                    }
                })
            })
            .is_none()
        {
            text.push_str("OUT OF SYNCH DUMP:  Waypoint Size:0\n");
        }
        text.push_str("OUT OF SYNCH DUMP:  **************************** Unit Area Effects ********************\n\n");
        if !self.affecting.is_empty() {
            text.push_str(
                "OUT OF SYNCH DUMP:  **************************** Unit Area Effects Affected By ********************\n",
            );
            for item in self.affecting {
                text.push_str(&self.areas.dump(item));
            }
        }
        if !self.generated.is_empty() {
            text.push_str(
                "\nOUT OF SYNCH DUMP:  **************************** Unit Area Effects Generated ********************\n",
            );
            for item in self.generated {
                text.push_str(&self.areas.dump(item));
            }
        }
        text
    }
}

/// `Describe(text)`'s own text after the base unit's: the action (`"act %s:"`, with a command), the collision state
/// (`"coll %d"`) and tile (`" / tile(%ld,%ld)"`, when colliding), `":"` and the velocity (`"vel %.4f:"`).
pub fn describe_text(action: Option<&str>, collision: u16, tile: (i32, i32), velocity: f32) -> String {
    let mut s = action.map_or(String::new(), |a| format!("act {a}:"));
    s.push_str(&format!("coll {collision}"));
    if collision != 0 {
        s.push_str(&format!(" / tile({},{})", tile.0, tile.1));
    }
    s.push_str(&format!(":vel {:.4}:", f64::from(velocity)));
    s
}

/// Owned fields of `EEComplexUnit::Describe(text)`. Read these alongside the
/// caller's unit diagnostics, then release the world before formatting the goal.
pub struct Description {
    base: crate::units::eu_describe::DescribeFields,
    action: Option<u32>,
    tile: (i32, i32),
    collision_state: u16,
    velocity: f32,
    goal: Option<GoalId>,
}

impl Description {
    pub fn read(world: &crate::World, unit: crate::ids::UnitId) -> Option<Self> {
        let record = world.units().get(unit)?;
        let cx = &record.complex;
        Some(Self {
            base: crate::units::eu_describe::DescribeFields::read(world, record, false),
            action: cx
                .mCommand
                .map(|_| crate::world::UnitView::from_world_id(world, unit).map_or(0, |u| u.command_type())),
            tile: (cx.mCollisionTile.mX, cx.mCollisionTile.mY),
            collision_state: cx.mCollisionState,
            velocity: cx.mVelocity,
            goal: cx.mGoalState,
        })
    }

    fn lines(&self) -> [String; 2] {
        let action = self.action.map(action_name);
        [
            crate::units::eu_describe::describe_text(&self.base),
            describe_text(action.as_deref(), self.collision_state, self.tile, self.velocity),
        ]
    }

    /// The goal's debug callback may reenter the simulation.
    pub fn append_to(self, text: &mut ee_base::ustring::EeUWideStringObj) {
        for line in self.lines() {
            text.append_str(&line);
        }
        if let Some(goal) = self.goal {
            use crate::units::rust_goal::EeUnitsGoalContext;
            let context = EeUnitsGoalContext { text: std::ptr::from_mut(text).cast(), ..Default::default() };
            crate::units::goal_obj::call_in(
                crate::units::rust_goal::GoalAction::DebugLine,
                goal.to_raw(),
                0,
                0,
                context,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dump_reloads_goals_after_reentrant_callbacks_and_writes_them_twice() {
        use crate::world::game_hooks::with_world_mut;
        let (id, unit, group, a, b, areas) = with_world_mut(|w| {
            let a = w.goals_mut().alloc(1, true, 0);
            let b = w.goals_mut().alloc(1, true, 0);
            w.goals_mut().set_kind_state(
                b.to_raw(),
                crate::world::GoalKind::Location(crate::units::location::EeUnitsLocationGoal {
                    auto_waypoint: true,
                    ..Default::default()
                }),
            );
            let group = w.groups_mut().alloc(Default::default());
            let mut u = Box::new(crate::world::Unit::new(true));
            u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            u.push_owned_goal_queue(Box::new(goals::EeUnitsGoalQueue {
                goals: vec![a.to_raw(), a.to_raw()],
                ..Default::default()
            }));
            let (id, unit) = w.units_mut().insert(u, false);
            (id, unit, group, a, b, w.shared.areas.clone())
        });
        let report = UnitDump {
            id,
            unit,
            parts: ["first section\n".into(), "second section\n".into()],
            action: 0,
            group_action: Some(77),
            goal: None,
            areas,
            affecting: Vec::new(),
            generated: Vec::new(),
        };
        let calls = std::cell::RefCell::new(Vec::new());
        let text = report.render(|goal| {
            calls.borrow_mut().push(goal as u64);
            if calls.borrow().len() == 1 {
                goals::fixture_queue(unit, 0, |q| q.goals[0] = b.to_raw());
            }
            "detail\n".to_owned()
        });
        assert_eq!(calls.into_inner(), [a.to_raw(), b.to_raw(), a.to_raw(), a.to_raw()]);
        assert!(text.starts_with("first section\n"));
        assert!(text.contains("detail\nsecond section\nOUT OF SYNCH DUMP:  Waypoint Size:0\n"));
        assert_eq!(text.matches("Goal Location (x)").count(), 2);
        assert_eq!(text.matches("Goal Location (z)").count(), 2);
        assert_eq!(text.matches("Location Goal Is An AutoWaypoint").count(), 1);
        assert_eq!(text.matches("Location Goal Is Not An AutoWaypoint").count(), 1);
        assert_eq!(text.matches("This unit has an active group with an action of 77").count(), 1);
        assert!(!text.contains("Unit Area Effects Generated"));
        with_world_mut(|w| {
            w.units_mut().remove(id);
            w.groups_mut().remove(group);
            w.goals_mut().remove(a);
            w.goals_mut().remove(b);
        });
    }

    #[test]
    fn snapshot_reads_action_and_class_data_from_the_same_world() {
        let mut w = crate::World::new();
        let group = w.groups_mut().alloc(Default::default());
        w.groups_mut().get_mut(group).unwrap().fields.mAction = -7;
        let class = crate::ids::ClassId::new(2);
        let mut item = crate::world::UnitClass::new();
        item.fields.mUnitType = 42;
        w.unit_classes_mut().insert(class, item);
        let mut stats = crate::world::UnitClassUpgrade::new(None);
        stats.fields.mMaxHitPoints = 75;
        let upgrade = w.register_upgrade(stats);
        let mut record = Box::new(crate::world::Unit::new(true));
        record.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        record.unit.mUnitClass = Some(class);
        record.unit.mStats = crate::ids::StatsHandle::from_u64(upgrade);
        record.complex.mActiveGroup = Some(group);
        let (id, unit) = w.units_mut().insert(record, false);
        let base = crate::units::eu_describe::DescribeFields::read(&w, w.units().get(id).unwrap(), false);
        assert_eq!((base.unit_type, base.max_hit_points), (42, 75));
        let mut simple = Box::new(crate::world::Unit::new(false));
        simple.tile_node = Some(crate::world::unit::RtsUnitLink { next: unit as usize, prev: 0 });
        let (first, _) = w.units_mut().insert(simple, false);
        let report = UnitDump::first(&w, w.units().get(first).unwrap()).unwrap();
        assert_eq!(report.id(), id);
        assert!(UnitDump::following(&w, w.units().get(id).unwrap()).is_none());
        // A callback can change the chain while the report is being rendered.
        w.units_mut().get_mut(first).unwrap().tile_node = None;
        assert!(UnitDump::following(&w, w.units().get(first).unwrap()).is_none());
        w.groups_mut().remove(group);
        assert_eq!(report.group_action, Some(-7));
        assert_eq!(report.action, 0);
    }

    #[test]
    fn description_outlives_the_unit_and_keeps_the_original_goal_generation() {
        let mut world = crate::World::new();
        let goal = world.goals_mut().alloc(6, false, 0);
        let mut record = Box::new(crate::world::Unit::new(true));
        record.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        record.rts.mUnitID = 0x0200_000b;
        record.rts.mTileX = 3;
        record.rts.mTileY = -1;
        record.unit.mResourceType = 1;
        record.unit.mResourceAmount = 4;
        record.unit.mHitPoints = 12;
        record.complex.mGoalState = Some(goal);
        record.complex.mCollisionState = 2;
        record.complex.mCollisionTile.mX = 7;
        record.complex.mCollisionTile.mY = -6;
        record.complex.mVelocity = -0.25;
        let (id, _) = world.units_mut().insert(record, true);
        let description = Description::read(&world, id).unwrap();
        world.units_mut().remove(id);
        world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
        world.goals_mut().remove(goal);
        let replacement = world.goals_mut().alloc(6, false, 0);
        assert!(Description::read(&world, id).is_none());
        assert_eq!(description.goal, Some(goal));
        assert_ne!(description.goal, Some(replacement));
        assert_eq!(description.lines(), ["uid 11, at 3,-1:res 1 / 4:obj 0:hp 12:", "coll 2 / tile(7,-6):vel -0.2500:"]);
    }

    #[test]
    fn describe_text_is_the_sprintfs() {
        assert_eq!(describe_text(Some("Idle"), 0, (3, 4), 1.5), "act Idle:coll 0:vel 1.5000:");
        assert_eq!(describe_text(None, 2, (3, -4), 0.25), "coll 2 / tile(3,-4):vel 0.2500:");
    }

    #[test]
    fn dump_includes_both_queues_and_the_full_transform() {
        let mut unit = crate::world::Unit::new(true);
        unit.rts.mTileX = 13;
        unit.rts.mTileY = -9;
        unit.complex.mBuildQueue.push(Default::default());
        unit.complex.mCitizenBuildQueue = vec![None, None];
        unit.complex.mCollisionTile.mX = 41;
        unit.complex.mCollisionTile.mY = -2;
        unit.complex.mAngularVelocity.yaw = 1.;
        unit.complex.mAngularVelocity.pitch = 2.;
        unit.complex.mAngularVelocity.roll = 3.;
        unit.complex.mProjectileStart.x = 4.;
        unit.complex.mProjectileStart.y = 5.;
        unit.complex.mProjectileStart.z = 6.;
        unit.physical_model.frame = u32::MAX;
        let matrix = std::array::from_fn(|r| std::array::from_fn(|c| (4 * r + c) as f32));
        unit.physical_model.location.m = matrix;
        let input = dump_fill(&crate::World::new(), &unit);
        assert_eq!((input.tile_x, input.tile_y, input.frame, input.player_id), (13, -9, -1, 0));
        assert_eq!((input.build_queue, input.citizen_build_queue), (1, 2));
        assert_eq!(input.collision_tile, [41, -2]);
        assert_eq!(input.angular_velocity, [1., 2., 3.]);
        assert_eq!(input.projectile_start, [4., 5., 6.]);
        assert_eq!(input.location, matrix);
    }
}
