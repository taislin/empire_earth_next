//! The unit stream binds independent save and load sequences to the arena.
//! Release the arena before every file transfer or goal callback.

#![cfg(not(test))]

use crate::units::cu_body::game::Game;
use crate::units::cu_records::RecordQuery;
use crate::units::dop_load::Restore;
use crate::units::dop_records::{RecordEdit, RecordUpdate, UnitEdit};
use crate::units::dop_save;
use crate::units::eu_more::UnitRecords;
use crate::units::player_save::{SaveCtx, SaveFile};
use crate::units::rec;
use crate::units::save_prim::SaveIo;
use crate::units::unit_load::*;
use crate::units::unit_save::*;
use crate::units::unit_save_views::{self as views, Collection, RetainedLink};
use crate::world::game_hooks::GameWorld;
use crate::world::view::UnitView;
use ee_base::fs::{CppFile, FsFile};
use ee_base::math::types::GeTransformation;

struct OwnerRecords<'a>(&'a dyn GameWorld);
impl UnitRecords for OwnerRecords<'_> {
    fn records<R>(&mut self, change: impl FnOnce(&mut crate::World) -> R) -> R {
        self.0.update(change)
    }
}

/// The save's or load's context (the original's `EEUnitSaveContext`): the unit (its `RTSUnit*`), the file, the
/// version and the complex unit's stand-in goal queue (a load's queues past its own).
struct Context<'a> {
    owner: &'a dyn GameWorld,
    unit: u64,
    file: SaveCtx,
    major: u32,
    minor: u32,
    spare: Option<crate::units::goals::EeUnitsGoalQueue>,
    loading_scenario: bool,
}

/// `RTSUnit::Load`/`Save` (`kind` 0), `EEUnit`'s (1) and `EEComplexUnit`'s (2) on `unit`: the result.
pub(super) fn transfer_unit(owner: &dyn GameWorld, load: bool, u: u64, kind: u8, archive: SaveFile) -> i32 {
    let depth = i32::from(kind);
    let (major, minor, file) = (archive.major, archive.minor, SaveCtx(archive.file));
    let is_complex = depth >= 2;
    let spare = (load && is_complex).then(|| crate::units::goals::EeUnitsGoalQueue { unit: u, ..Default::default() });
    let mut ctx = Context {
        owner,
        unit: u,
        file,
        major,
        minor,
        spare,
        loading_scenario: load && owner.inspect(|world| world.scenario().loading_scenario()),
    };
    let input = EeUnitsUnitSaveIn {
        major,
        minor,
        live_state: u8::from(is_complex && crate::save_versions::EESaveHasLiveState(major, minor)),
        running_state: u8::from(is_complex && crate::save_versions::EESaveHasRunningState(major, minor)),
    };
    let r = if load {
        load_with(&mut ctx, &mut OwnerRecords(owner), u, depth, &input)
    } else {
        save_unit(owner, &mut ctx, u, depth, &input)
    };
    if let Some(mut spare) = ctx.spare {
        spare.clear_owned(&mut crate::units::goals::Goals);
    }
    r
}

impl SaveIo for Context<'_> {
    fn transfer(&mut self, field: crate::units::save_prim::Primitive<'_>) -> i32 {
        self.file.transfer(field)
    }
}

// Primitive writes and host calls can separate two queries. Resolve each
// linked generation against the same owner as the source unit for that query.
impl RecordQuery for Collection {
    type Value = Option<views::Section>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        views::section(world, &UnitView::from_world_handle(world, unit)?, self)
    }
}
impl RecordQuery for SavedId {
    type Value = Option<i64>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        views::saved_id(world, &UnitView::from_world_handle(world, unit)?, self)
    }
}
impl RecordQuery for Maximum {
    type Value = Option<i64>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        views::maximum(world, &UnitView::from_world_handle(world, unit)?, self)
    }
}

#[derive(Clone, Copy)]
enum SavedFloat {
    Scale,
    Contact(usize),
}
impl RecordQuery for SavedFloat {
    type Value = Option<f32>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let u = UnitView::from_world_handle(world, unit)?;
        u.is_complex().then(|| match self {
            Self::Scale => u.model_scale_in(world),
            Self::Contact(axis) => u.contact_location()[axis],
        })
    }
}

#[derive(Clone, Copy)]
struct CollisionTile;
impl RecordQuery for CollisionTile {
    type Value = Option<(i64, i64)>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let u = UnitView::from_world_handle(world, unit)?;
        u.is_complex().then(|| u.collision_tile())
    }
}

#[derive(Clone, Copy)]
struct CountCitizens;
impl RecordQuery for CountCitizens {
    type Value = Option<dop_save::CitizenCount>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let u = world.units().get_by_handle(unit)?;
        Some(dop_save::citizen_count(world, &u.complex.mCitizenBuildQueue))
    }
}
#[derive(Clone, Copy)]
struct CitizenAt(usize);
impl RecordQuery for CitizenAt {
    type Value = Option<u32>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let u = world.units().get_by_handle(unit)?;
        dop_save::citizen_id(world, u.complex.mCitizenBuildQueue[self.0])
    }
}

#[derive(Clone, Copy)]
struct ResumeAction(u32);
impl RecordQuery for ResumeAction {
    type Value = Option<i64>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let u = UnitView::from_world_handle(world, unit)?;
        let class = u.class_in(world)?;
        saved_action(self.0, |id| crate::units::script::class_action(world, class.unit_class(), id as i32) != 0)
    }
}
impl RecordQuery for RetainedLink {
    type Value = Option<u64>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        self.retained_in(world, unit)
    }
}

impl Context<'_> {
    fn query<Q: RecordQuery>(&self, query: Q) -> Q::Value {
        self.owner.inspect(|world| query.resolve(world, self.unit))
    }
    fn read<R>(&self, f: impl FnOnce(&crate::world::Unit) -> R) -> Option<R> {
        self.owner.inspect(|world| rec::unit_in(world, self.unit).map(f))
    }
    fn apply<U: RecordUpdate>(&self, update: U) -> U::Output {
        self.owner.update(|world| update.apply(world, self.unit))
    }
    fn collection(&mut self, collection: Collection) -> i32 {
        self.query(collection).map_or(0, |s| s.write(self))
    }
    fn release_link(&mut self, link: RetainedLink) {
        if let Some(handle) = self.query(link) {
            crate::units::cu_fwd_view::unit_dereference(handle);
            self.edit(match link {
                RetainedLink::LastAttacker => UnitEdit::ClearLastAttacker,
                RetainedLink::Owner => UnitEdit::ClearOwner,
            });
        }
    }
}

impl Writer for Context<'_> {
    fn id(&mut self, key: SavedId) -> i64 {
        self.query(key).unwrap_or_default()
    }
    fn maximum(&mut self, key: Maximum) -> i64 {
        self.query(key).unwrap_or_default()
    }
    fn scale(&mut self) -> f32 {
        self.query(SavedFloat::Scale).unwrap_or_default()
    }
    fn collision_tile(&mut self) -> (i64, i64) {
        self.query(CollisionTile).unwrap_or_default()
    }
    fn contact(&mut self, axis: usize) -> f32 {
        self.query(SavedFloat::Contact(axis)).unwrap_or_default()
    }
    fn save_build_queue(&mut self) -> i32 {
        self.collection(Collection::BuildQueue)
    }
    fn save_cargo(&mut self) -> i32 {
        self.collection(Collection::Cargo)
    }
    fn save_held_units(&mut self) -> i32 {
        self.collection(Collection::HeldUnits)
    }
    fn save_unit_variables(&mut self) -> i32 {
        self.collection(Collection::UnitVariables)
    }
    fn save_bounded_path_tiles(&mut self) -> i32 {
        self.collection(Collection::BoundedPathTiles)
    }
    fn save_contacts(&mut self) -> i32 {
        self.collection(Collection::Contacts)
    }

    fn save_citizen_queue(&mut self) -> i32 {
        let counts = self.query(CountCitizens).unwrap_or_default();
        dop_save::citizens(self, counts, |ctx, slot| ctx.query(CitizenAt(slot)))
    }
    fn save_waypoints(&mut self) -> i32 {
        let n = self.read(|u| u.waypoints.as_deref().map_or(0, |v| v.len())).unwrap_or_default();
        dop_save::waypoints(self, n, |ctx, i| {
            let p = ctx.read(|u| u.waypoints.as_deref().map(|v| v[i])).flatten().unwrap_or_default();
            let [x, y, z] = p.location;
            let pt = ee_base::math::types::Ge3DPoint { x, y, z };
            (ee_data::value_codecs::point_3d_save(&pt, CppFile(ctx.file.as_ptr())), p)
        })
    }
    fn save_turret_angles(&mut self) -> i32 {
        let owner = self.owner;
        let unit = self.unit;
        let n = owner.inspect(|w| {
            let model = crate::units::host_fwd::UnitModel::linked(w, rec::unit_in(w, unit));
            model.assets.graphics.turret_count(model.handle) as i32
        });
        dop_save::turrets(self, n, |i| {
            owner.inspect(|w| rec::unit_in(w, unit).map(|u| u.complex.mTurretAngles[i])).unwrap_or_default()
        })
    }
    fn save_goal_queues(&mut self) -> i32 {
        let unit = self.unit;
        let count = self.read(|u| u.goal_queues().len()).unwrap_or_default();
        dop_save::queues(self, count, |ctx, i| {
            let q = ctx
                .read(|u| u.owned_goal_queue(i).cloned())
                .flatten()
                .unwrap_or_else(|| crate::units::goals::EeUnitsGoalQueue { unit, ..Default::default() });
            crate::units::goals::ee_units_gq_save_file(&q, ctx.file.as_ptr(), ctx.major, ctx.minor)
        })
    }
    fn save_ignored_targets(&mut self) -> i32 {
        let owner = self.owner;
        let unit = self.unit;
        let count = self.read(|u| u.complex.mIgnoredTargets.len()).unwrap_or_default();
        dop_save::ignored(self, count, |i| {
            owner.inspect(|w| rec::unit_in(w, unit).map(|u| u.complex.mIgnoredTargets[i])).unwrap_or_default()
        })
    }
    fn save_path(&mut self) -> i32 {
        let goal = match crate::astar::pm::call(crate::astar::pm::PathCall::PathGoal { unit: self.unit }) {
            crate::astar::pm::PathReply::Goal(goal) => goal,
            _ => None,
        };
        let r = self.write_bool(goal.is_none());
        if r != 0 {
            return r;
        }
        let (x, y) = goal.unwrap_or_default();
        ee_base::math::u2d::point_io_long(&mut CppFile(self.file.as_ptr()), &mut [x, y], true)
    }
    fn save_projectile_start(&mut self) -> i32 {
        let pt = self.read(|u| u.complex.mProjectileStart).unwrap_or_default();
        ee_data::value_codecs::point_3d_save(&pt, CppFile(self.file.as_ptr()))
    }
    fn save_location(&mut self) -> i32 {
        let loc = self.read(|u| u.physical_model.location).unwrap_or_default();
        ee_data::value_codecs::transform_save(&loc, CppFile(self.file.as_ptr()))
    }
    fn save_angular_velocity(&mut self) -> i32 {
        let v = self.read(|u| u.complex.mAngularVelocity).unwrap_or_default();
        ee_data::value_codecs::orientation_save(&v, CppFile(self.file.as_ptr()))
    }
    fn save_orientation(&mut self) -> i32 {
        let v = self.read(|u| u.complex.mOrientation).unwrap_or_default();
        ee_data::value_codecs::orientation_save(&v, CppFile(self.file.as_ptr()))
    }
    fn save_pair(&mut self) -> i32 {
        let p = self.read(|u| u.complex.mU0DC).unwrap_or_default();
        let mut pair = [p.x, p.y];
        ee_base::math::u2d::point_io_float(&mut CppFile(self.file.as_ptr()), &mut pair, true)
    }
    fn save_color(&mut self) -> i32 {
        let c = self.read(|u| u.complex.mColor).unwrap_or_default();
        ee_data::value_codecs::color_save(&[c.red, c.green, c.blue], CppFile(self.file.as_ptr()))
    }
    fn save_fire_effect(&mut self) -> i32 {
        let v = self.read(|u| u.complex.mFireEffect.mValue).unwrap_or(0);
        self.write_ulong(v)
    }
    fn save_last_map_position(&mut self) -> i32 {
        let pt = self.read(|u| u.complex.mLastMapPosition).unwrap_or_default();
        ee_data::value_codecs::point_3d_save(&pt, CppFile(self.file.as_ptr()))
    }
}
impl Restore for Context<'_> {
    fn edit(&mut self, edit: UnitEdit) {
        self.apply(RecordEdit::Unit(edit));
    }
    fn turrets(&self) -> Vec<f32> {
        self.read(|u| {
            let x = &u.complex;
            x.mTurretAngles.iter().take(x.mNumTurretAngles.max(0) as usize).copied().collect()
        })
        .unwrap_or_default()
    }
    fn defer(&mut self, state: crate::units::dop_load::EeUnitsLiveState) {
        crate::units::dop_contacts::register_live_state(self.owner, self.unit, state);
    }
}

impl Loader for Context<'_> {
    fn launcher_class(&mut self, index: u32) {
        self.apply(RecordEdit::LauncherClass(index));
    }
    fn scale(&mut self, saved: f32) {
        self.apply(RecordEdit::Scale { saved, scenario: self.loading_scenario });
    }
    fn start_action(&mut self, action: u32) {
        if let Some(value) = self.query(ResumeAction(action)) {
            crate::units::cu_body::start_action(&mut Game::default(), self.unit, value);
        }
    }
    fn release_attacker(&mut self) {
        self.release_link(RetainedLink::LastAttacker);
    }
    fn release_owner(&mut self) {
        self.release_link(RetainedLink::Owner);
    }
    fn allocate_turrets(&mut self, count: u32) {
        crate::units::cu_more::resize_turret_angles(&mut Game::default(), self.unit, count);
    }
    fn path(&mut self) -> i32 {
        let mut f = CppFile(self.file.as_ptr());
        let (r, pending) = pending_path(self, || {
            let mut pair = [0, 0];
            let r = ee_base::math::u2d::point_io_long(&mut f, &mut pair, false);
            (r, pair)
        });
        if let Some([x, y]) = pending {
            let id = self.read(|u| u.rts.mUnitID).unwrap_or_default();
            crate::astar::pm::call(crate::astar::pm::PathCall::AddPending { unit: id, tile: (x, y) });
        }
        r
    }
    fn location(&mut self) -> i32 {
        let mut t = GeTransformation::IDENTITY;
        let r = ee_data::value_codecs::transform_load(&mut t, CppFile(self.file.as_ptr()));
        if r == 0 {
            self.edit(UnitEdit::Location(t));
        }
        r
    }
    fn waypoints(&mut self) -> i32 {
        self.edit(UnitEdit::ClearWaypoints);
        let mut n = 0;
        let mut r = self.read_long(&mut n);
        for _ in 0..n {
            if r != 0 {
                break;
            }
            let mut point = ee_base::math::types::Ge3DPoint::default();
            r = ee_data::value_codecs::point_3d_load(&mut point, CppFile(self.file.as_ptr()));
            if r != 0 {
                break;
            }
            let mut waypoint = crate::units::waypoints::EeUnitsWaypoint {
                location: [point.x, point.y, point.z],
                ..Default::default()
            };
            r = self.read_float(&mut waypoint.distance);
            if r == 0 {
                r = self.read_float(&mut waypoint.start_distance);
            }
            if r == 0 {
                self.edit(UnitEdit::PushWaypoint(waypoint));
            }
        }
        r
    }
    fn goal_queues(&mut self) -> i32 {
        let mut r = load_queues(self, |ctx, index| {
            let file = ctx.file.as_ptr();
            let Some(mut q) = ctx.apply(TakeSavedQueue(index as usize)) else {
                let q = ctx.spare.as_mut().expect("spare goal queue for complex load");
                return crate::units::goals::ee_units_gq_load_file(q, file, ctx.major, ctx.minor);
            };
            let r = crate::units::goals::ee_units_gq_load_file(&mut q, file, ctx.major, ctx.minor);
            ctx.apply(crate::units::goals::QueueChange::Restore(index as usize, q));
            r
        });
        if r == 0 {
            let mut v = self.read(|u| u.complex.mConversionEffect.mValue).unwrap_or(0);
            r = self.read_ulong(&mut v);
            self.edit(UnitEdit::ConversionEffect(v));
        }
        if r == 0 {
            let mut v = self.read(|u| u.complex.mHealEffect.mValue).unwrap_or(0);
            r = self.read_ulong(&mut v);
            self.edit(UnitEdit::HealEffect(v));
        }
        r
    }
    fn turret(&mut self, index: usize) -> i32 {
        let mut v = self.read(|u| u.complex.mTurretAngles[index]).unwrap_or(0.0);
        let r = CppFile(self.file.as_ptr()).read_f32(&mut v);
        self.edit(UnitEdit::TurretAngle(index, v));
        r
    }
    fn projectile_start(&mut self) -> i32 {
        let mut pt = self.read(|u| u.complex.mProjectileStart).unwrap_or_default();
        let r = ee_data::value_codecs::point_3d_load(&mut pt, CppFile(self.file.as_ptr()));
        self.edit(UnitEdit::ProjectileStart(pt));
        r
    }
    fn angular_velocity(&mut self) -> i32 {
        let mut v = self.read(|u| u.complex.mAngularVelocity).unwrap_or_default();
        let r = ee_data::value_codecs::orientation_load(&mut v, CppFile(self.file.as_ptr()));
        self.edit(UnitEdit::AngularVelocity(v));
        r
    }
    fn orientation(&mut self) -> i32 {
        let mut v = self.read(|u| u.complex.mOrientation).unwrap_or_default();
        let r = ee_data::value_codecs::orientation_load(&mut v, CppFile(self.file.as_ptr()));
        self.edit(UnitEdit::Orientation(v));
        r
    }
    fn pair(&mut self) -> i32 {
        let p = self.read(|u| u.complex.mU0DC).unwrap_or_default();
        let mut pair = [p.x, p.y];
        let r = ee_base::math::u2d::point_io_float(&mut CppFile(self.file.as_ptr()), &mut pair, false);
        self.edit(UnitEdit::Pair(pair));
        r
    }
    fn color(&mut self) -> i32 {
        let c = self.read(|u| u.complex.mColor).unwrap_or_default();
        let mut rgb = [c.red, c.green, c.blue];
        let r = ee_data::value_codecs::color_load(&mut rgb, CppFile(self.file.as_ptr()));
        self.edit(UnitEdit::Color(rgb));
        r
    }
    fn fire_effect(&mut self) -> i32 {
        let mut v = self.read(|u| u.complex.mFireEffect.mValue).unwrap_or(0);
        let r = CppFile(self.file.as_ptr()).read_u32(&mut v);
        self.edit(UnitEdit::FireEffect(v));
        r
    }
    fn last_map_position(&mut self) -> i32 {
        let mut pt = self.read(|u| u.complex.mLastMapPosition).unwrap_or_default();
        let r = ee_data::value_codecs::point_3d_load(&mut pt, CppFile(self.file.as_ptr()));
        self.edit(UnitEdit::LastMapPosition(pt));
        r
    }
    fn contact_x(&mut self) -> i32 {
        let mut v = self.read(|u| u.complex.mInitialContactLocation.x).unwrap_or(0.0);
        let r = CppFile(self.file.as_ptr()).read_f32(&mut v);
        self.edit(UnitEdit::ContactX(v));
        r
    }
    fn contact_y(&mut self) -> i32 {
        let mut v = self.read(|u| u.complex.mInitialContactLocation.y).unwrap_or(0.0);
        let r = CppFile(self.file.as_ptr()).read_f32(&mut v);
        self.edit(UnitEdit::ContactY(v));
        r
    }
    fn contact_z(&mut self) -> i32 {
        let mut v = self.read(|u| u.complex.mInitialContactLocation.z).unwrap_or(0.0);
        let r = CppFile(self.file.as_ptr()).read_f32(&mut v);
        self.edit(UnitEdit::ContactZ(v));
        r
    }
}
