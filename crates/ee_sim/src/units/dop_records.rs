//! Record operations used when loading or repairing a complex unit and its
//! doppelganger. File I/O, saved-ID callbacks and action dispatch stay with
//! the caller. Each edit uses the supplied unit or World for its whole lifetime.

use crate::ids::{BehaviorId, HerdHandle, PatrolGroupId};
use crate::units::obj_fields::{doppelganger_id, EeUnitsComplexDopFields};
use crate::units::rec;
use crate::units::waypoints::EeUnitsWaypoint;
use crate::world::unit_class_fields::GraphicObjectHandle;
use crate::world::unit_fields::EeUnitsProductionEntry;
use crate::world::Unit;
use crate::World;
use ee_base::math::types::{Ge3DPoint, GeOrientation, GeTransformation};

pub(super) enum UnitEdit {
    SavedLink(crate::units::unit_load::Link, u32),
    Frame(u32),
    CollisionX(i32),
    CollisionY(i32),
    Location(GeTransformation),
    Scale(f32),
    ClearWaypoints,
    PushWaypoint(EeUnitsWaypoint),
    BuildQueue(Vec<EeUnitsProductionEntry>),
    ClearCitizens,
    ClearCargo,
    RestoreCargo(Vec<Option<crate::ids::UnitId>>),
    ClearClassless,
    ResizeTurrets(usize),
    Patrol(Option<PatrolGroupId>),
    CurrentResearch(i32),
    Behavior(Option<BehaviorId>),
    Herd(Option<HerdHandle>),
    EraseHeld(usize),
    PhysicsAction(u32),
    ProductionTime(i32),
    TurretAngle(usize, f32),
    WeaponTag(u32),
    ClearReleasedEffects,
    AreaEffects(u32),
    RottingTime(i32),
    Resource(i32),
    PushCitizen(u32),
    PushBuild(EeUnitsProductionEntry),
    ResizeHeld(usize),
    Held(usize, u32),
    Variable(usize, i32),
    PushCargo(u32),
    ClearLastAttacker,
    ClearOwner,
    ConversionEffect(u32),
    HealEffect(u32),
    FireEffect(u32),
    ProjectileStart(Ge3DPoint),
    LastMapPosition(Ge3DPoint),
    AngularVelocity(GeOrientation),
    Orientation(GeOrientation),
    Pair([f32; 2]),
    Color([f32; 3]),
    ContactX(f32),
    ContactY(f32),
    ContactZ(f32),
}

impl UnitEdit {
    pub(super) fn apply(self, u: &mut Unit) {
        let x = &mut u.complex;
        match self {
            Self::SavedLink(link, id) => link.save_id(u, id),
            Self::Frame(frame) => u.physical_model.frame = frame,
            Self::CollisionX(xpos) => x.mCollisionTile.mX = xpos,
            Self::CollisionY(ypos) => x.mCollisionTile.mY = ypos,
            Self::Location(t) => u.physical_model.location = t,
            Self::Scale(v) => u.physical_model.scale = v,
            Self::ClearWaypoints => {
                if let Some(ws) = u.waypoints.as_deref_mut() {
                    ws.clear();
                }
            }
            Self::PushWaypoint(point) => {
                if let Some(ws) = u.waypoints.as_deref_mut() {
                    ws.push_back(point);
                }
            }
            Self::BuildQueue(queue) => x.mBuildQueue = queue,
            Self::ClearCitizens => {
                x.mCitizenBuildQueue.clear();
                if let Some(p) = u.pending_load_refs.as_deref_mut() {
                    p.citizen_build_queue.clear();
                }
            }
            Self::ClearCargo => {
                x.mCargo.clear();
                if let Some(p) = u.pending_load_refs.as_deref_mut() {
                    p.cargo.clear();
                }
            }
            Self::RestoreCargo(cargo) => {
                x.mCargo = cargo;
                if let Some(p) = u.pending_load_refs.as_deref_mut() {
                    p.cargo.clear();
                }
            }
            Self::ClearClassless => crate::units::dop_repair::clear_classless(u),
            Self::ResizeTurrets(parts) => crate::units::dop_repair::resize_turrets(x, parts),
            Self::Patrol(id) => x.mPatrolGroup = id,
            Self::CurrentResearch(v) => x.mCurrentResearch = v,
            Self::Behavior(id) => x.mBehavior = id,
            Self::Herd(id) => x.mHerd = id,
            Self::EraseHeld(i) => {
                x.mHeldUnits.remove(i);
            }
            Self::PhysicsAction(v) => x.mCurrentPhysicsAction = v,
            Self::ProductionTime(v) => x.mProductionTime = v,
            Self::TurretAngle(i, v) => x.mTurretAngles[i] = v,
            Self::WeaponTag(v) => x.mWeaponTagPoint = v,
            Self::ClearReleasedEffects => x.mAreaEffects.clear(),
            Self::AreaEffects(v) => x.mNumAreaEffects = v,
            Self::RottingTime(v) => x.mRottingAwayTime = v,
            Self::Resource(v) => u.unit.mResourceAmount = v,
            Self::PushCitizen(id) => {
                x.mCitizenBuildQueue.push(None);
                u.pending_load_refs_mut().citizen_build_queue.push(id);
            }
            Self::PushBuild(entry) => x.mBuildQueue.push(entry),
            Self::ResizeHeld(n) => {
                x.mHeldUnits.resize(n, None);
                u.pending_load_refs_mut().held_units.resize(n, 0);
            }
            Self::Held(i, id) => u.pending_load_refs_mut().held_units[i] = id,
            Self::Variable(i, value) => x.mUnitVariables[i] = value,
            Self::PushCargo(id) => u.pending_load_refs_mut().cargo.push(id),
            Self::ClearLastAttacker => x.mLastAttacker = None,
            Self::ClearOwner => x.mOwner = None,
            Self::ConversionEffect(v) => x.mConversionEffect.mValue = v,
            Self::HealEffect(v) => x.mHealEffect.mValue = v,
            Self::FireEffect(v) => x.mFireEffect.mValue = v,
            Self::ProjectileStart(v) => x.mProjectileStart = v,
            Self::LastMapPosition(v) => x.mLastMapPosition = v,
            Self::AngularVelocity(v) => x.mAngularVelocity = v,
            Self::Orientation(v) => x.mOrientation = v,
            Self::Pair([a, b]) => {
                x.mU0DC.x = a;
                x.mU0DC.y = b;
            }
            Self::Color([r, g, b]) => {
                x.mColor.red = r;
                x.mColor.green = g;
                x.mColor.blue = b;
            }
            Self::ContactX(v) => x.mInitialContactLocation.x = v,
            Self::ContactY(v) => x.mInitialContactLocation.y = v,
            Self::ContactZ(v) => x.mInitialContactLocation.z = v,
        }
    }
}

pub(super) enum Appearance {
    Complex(u64),
    Simple { scale: f32, position: [f32; 3] },
}

/// Resolve the observed unit and the destination generation again after the model
/// lookup. Only a surviving image acquires a reference to the returned graphic.
pub(super) struct Observation {
    pub unit: u64,
    pub model: GraphicObjectHandle,
    pub appearance: Appearance,
}

impl RecordUpdate for Observation {
    type Output = Option<GraphicObjectHandle>;
    fn apply(self, world: &mut World, target: u64) -> Self::Output {
        let Self { unit, model, appearance } = self;
        let id = doppelganger_id(target)?;
        let mut view = world.doppelganger(id)?.complex;
        view.mModel = model;
        match appearance {
            Appearance::Complex(source) => {
                let u = rec::unit_in(world, source);
                view.mFrame = u.map_or(0, |u| u.physical_model.frame);
                view.mAnimation = u.map_or(0, |u| u.complex.mAnimation);
                if u.is_some_and(|u| u.complex.mIsBuilt) {
                    view.mPackedHitPoints |= i32::MIN;
                }
                view.mTransformation = u.map(|u| u.physical_model.location).unwrap_or_default();
                view.mScale = u.map_or(0., |u| u.physical_model.scale);
                view.mIsFoundation = u.is_some_and(|u| {
                    u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT && u.complex.mIsFoundation
                });
            }
            Appearance::Simple { scale, position } => {
                crate::units::dop_file::place_simple(&mut view, scale);
                for (row, v) in view.mTransformation.m.iter_mut().zip(position) {
                    row[3] = v;
                }
            }
        }
        (view.mTileX, view.mTileY) =
            rec::unit_in(world, unit).map(|u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or_default();
        world.doppelganger_mut(id)?.complex = view;
        Some(view.mModel)
    }
}

/// A legacy foundation's media must be unloaded after releasing the arena.
#[derive(Debug, PartialEq)]
pub(super) struct FoundationMedia {
    pub player: u64,
    pub kind: u32,
}

fn finish_fractions(world: &mut World, unit: u64, legacy: bool) -> Option<FoundationMedia> {
    let u = rec::unit_in(world, unit)?;
    let stats = world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats));
    let class = u.unit.mUnitClass.and_then(|id| world.class(id));
    let input = crate::units::unit_load::EeUnitsFinishLoadIn {
        max_hit_points: stats.map_or(0, |s| s.fields.mMaxHitPoints),
        flight_time: stats.map_or(0, |s| s.fields.mFlightTime),
        power: stats.map_or(0, |s| s.fields.mPower),
        garrison_capacity: class.map_or(0, |c| c.fields.mGarrisonCapacity),
    };
    let kind = class.map_or(0, |c| c.fields.mUnitType);
    let land =
        legacy && class.is_some_and(|c| crate::units::cls_dispatch::is_land_building(c.fields.mCategory as usize));
    let u = rec::unit_mut_in(world, unit)?;
    crate::units::unit_load::finish_fractions(&mut u.complex, &input);
    if !legacy || !crate::units::dop_more::old_foundation(u, land, kind) {
        return None;
    }
    let owner = u.rts.mPlayer;
    Some(FoundationMedia { player: rec::player_handle_in(world, owner), kind })
}

/// The replacement for a complex image's model record. A copy may name
/// the destination itself, so snapshot the source before mutating the target.
pub(super) enum ModelView {
    Copy(u64),
    Decoded(EeUnitsComplexDopFields),
    Unloaded,
}

pub(super) enum RecordEdit {
    Unit(UnitEdit),
    PackAmount(u64),
    Model(ModelView),
    FinishFractions { legacy: bool },
    LauncherClass(u32),
    Scale { saved: f32, scenario: bool },
    ClassDeletability,
}

/// A repair phase owns its inputs and returns only data independent of the
/// borrowed arena. Media and goal calls belong between phases.
pub(super) trait RecordUpdate: Sized {
    type Output;
    fn apply(self, world: &mut World, target: u64) -> Self::Output;
    fn commit_in(self, owner: &dyn crate::world::game_hooks::GameWorld, target: u64) -> Self::Output {
        owner.update(|world| self.apply(world, target))
    }
    fn commit_for(self, owner: Option<&dyn crate::world::game_hooks::GameWorld>, target: u64) -> Self::Output {
        match owner {
            Some(owner) => self.commit_in(owner, target),
            None => self.commit(target),
        }
    }
    fn commit(self, target: u64) -> Self::Output {
        self.commit_in(&crate::astar::world_view::RegisteredWorld, target)
    }
}

/// Read the pending ID, find its owning player's route and transfer the
/// unit reference without exposing an unretained group between operations.
pub(super) struct RestorePatrol(pub i32);

impl RecordUpdate for RestorePatrol {
    type Output = i32;

    fn apply(self, world: &mut World, target: u64) -> i32 {
        use super::player::PlayerQuery;
        use super::player_body::PatrolById;
        let Some(unit) = rec::unit_in(world, target) else { return 3 };
        let saved = unit.pending_load_refs().map_or(0, |p| p.patrol_group);
        let id = if saved == u32::MAX {
            None
        } else {
            let player = rec::player_handle_in(world, unit.rts.mPlayer);
            PatrolGroupId::from_raw(PatrolById(saved).read(world, player))
        };
        UnitEdit::Patrol(id).apply(rec::unit_mut_in(world, target).expect("live patrol unit"));
        if let Some(group) = id {
            world.patrol_groups_mut().get_raw_mut(group.to_raw()).expect("live patrol group handle").retain();
        } else if saved != u32::MAX {
            return 3;
        }
        self.0
    }
}

/// A live image inherits its owner's footprint and tile. Save records
/// supply their own kind before the links are read from disk.
pub(super) enum NewImage {
    Live,
    Saved(bool),
}
pub(super) struct CreatedImage {
    pub id: u64,
    pub tile: u64,
    pub complex: u64,
}
impl RecordUpdate for NewImage {
    type Output = CreatedImage;
    fn apply(self, world: &mut World, unit: u64) -> CreatedImage {
        let (large, tile, complex) = match self {
            Self::Saved(large) => (large, 0, 0),
            Self::Live => {
                let raw = rec::unit_in(world, unit);
                let tile = rec::tile_handle_in(world, raw.and_then(|u| u.rts.mTile));
                let complex = world.units().handle_of_opt(raw.and_then(|u| u.unit.mComplexUnit));
                let large = raw.is_some_and(|u| {
                    u.rts.mObjectKind.mValue >= crate::units::kinds::EE_OBJECT_UNIT
                        && (complex != 0
                            || u.unit.mUnitClass.and_then(|id| world.class(id)).is_some_and(|c| c.fields.mTileSize > 1))
                });
                (large, tile, complex)
            }
        };
        let mut obj = super::obj_fields::DoppelgangerObj::default();
        obj.base.mIsComplex = large;
        if large {
            obj.complex.reset();
        }
        CreatedImage { id: world.register_doppelganger(obj).to_raw(), tile, complex }
    }
}

/// Register an image after its nested load and before attaching its tile.
/// The queue only appends an ID here. Actual repair runs later, outside
/// both the queue lock and the arena borrow.
pub(super) struct QueueImage {
    pub tile: u64,
}

impl RecordUpdate for QueueImage {
    type Output = ();
    fn apply(self, world: &mut World, target: u64) {
        let Some(id) = doppelganger_id(target) else { return };
        world.shared.restorables.push(crate::world::restore::Restorable::Doppelganger(id));
        super::dm_dop::Links { tile: Some(self.tile), ..Default::default() }.apply(world, target);
    }
}

impl RecordUpdate for super::dm_dop::Links {
    type Output = super::dm_dop::LinkedImage;
    fn apply(self, w: &mut World, target: u64) -> Self::Output {
        use crate::units::player_objects::{HumanPlayerHandle, UnitPtrHandle};
        let tile = self.tile.map(|t| if t == 0 { None } else { w.map()?.array_index_of_handle(t) });
        let Some(d) = doppelganger_id(target).and_then(|id| w.doppelganger_mut(id)) else {
            return Self::Output::default();
        };
        if let Some(unit) = self.unit {
            d.base.mUnit = UnitPtrHandle::from_raw(unit as usize);
        }
        if let Some(player) = self.player {
            d.base.mPlayer = HumanPlayerHandle::from_raw(player as usize);
        }
        if let Some(tile) = tile {
            d.base.mTile = tile;
        }
        super::dm_dop::LinkedImage { unit: d.base.mUnit.raw() as u64, complex: d.base.mIsComplex.then_some(d.complex) }
    }
}

/// On destruction the second clear normally finds no model. Unlink
/// and retire the generation together unless a callback installed media.
pub(super) enum RetireImage {
    Unlink,
    AfterUnload,
}
impl RecordUpdate for RetireImage {
    type Output = Option<GraphicObjectHandle>;
    fn apply(self, world: &mut World, target: u64) -> Self::Output {
        if let Self::Unlink = self {
            let image = super::dm_dop::Links::CLEAR.apply(world, target);
            if let Some(model) = image.complex.map(|c| c.mModel).filter(|m| !m.is_null()) {
                return Some(model);
            }
        }
        world.remove_doppelganger(doppelganger_id(target)?);
        None
    }
}

impl RecordUpdate for RecordEdit {
    type Output = Option<FoundationMedia>;
    fn apply(self, world: &mut World, target: u64) -> Self::Output {
        match self {
            Self::Unit(edit) => {
                if let Some(u) = rec::unit_mut_in(world, target) {
                    edit.apply(u);
                }
            }
            Self::PackAmount(source) => {
                let amount = rec::unit_in(world, source).map_or(0, |u| {
                    let class = u.unit.mUnitClass.and_then(|id| world.class(id));
                    if class.is_some_and(|c| {
                        c.fields.mCategory == crate::unit_ids::EEUnitCategory::kUnitCategoryResource as u32
                    }) {
                        u.unit.mResourceAmount | i32::MIN
                    } else {
                        u.unit.mHitPoints
                    }
                });
                if let Some(d) = doppelganger_id(target).and_then(|id| world.doppelganger_mut(id)) {
                    d.complex.mPackedHitPoints = amount;
                }
            }
            Self::Model(source) => {
                let view = match source {
                    ModelView::Copy(other) => {
                        doppelganger_id(other).and_then(|id| world.doppelganger(id)).map(|d| d.complex)
                    }
                    ModelView::Decoded(fields) => Some(fields),
                    ModelView::Unloaded => None,
                };
                let target = &mut world.doppelganger_mut(doppelganger_id(target)?)?.complex;
                if let Some(view) = view {
                    *target = view;
                } else if matches!(source, ModelView::Unloaded) {
                    target.reset();
                } else {
                    *target = EeUnitsComplexDopFields { mTransformation: target.mTransformation, ..Default::default() };
                }
            }
            Self::FinishFractions { legacy } => return finish_fractions(world, target, legacy),
            Self::LauncherClass(index) => {
                if let Some(id) = world.units().id_of_handle(target) {
                    crate::units::unit_load::restore_launcher_class(world, id, index);
                }
            }
            Self::Scale { saved, scenario } => {
                let scale = crate::units::unit_load::saved_scale(saved, scenario, || {
                    let class = rec::unit_in(world, target)?.unit.mUnitClass?;
                    Some(world.class(class)?.fields.mScale)
                });
                if let Some(u) = rec::unit_mut_in(world, target) {
                    UnitEdit::Scale(scale).apply(u);
                }
            }
            Self::ClassDeletability => {
                let deletable = rec::unit_in(world, target)
                    .and_then(|u| world.class(u.unit.mUnitClass?))
                    .is_some_and(|c| c.fields.mIsDeletable);
                if let Some(u) = rec::unit_mut_in(world, target) {
                    u.complex.mIsDeletable = deletable;
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::world::unit_fields::EeUnitsIgnoredTarget;

    #[test]
    fn repair_queue_and_tile_are_owned_by_the_loading_world() {
        use crate::world::restore::Restorable;
        let mut w = World::new();
        let mut map = Box::new(crate::world::Map::new(1.));
        map.reserve_tiles(2);
        map.take_next_tile(0.).unwrap();
        let (index, tile) = map.take_next_tile(0.).unwrap();
        w.install_map(map);
        let image = NewImage::Saved(true).apply(&mut w, 0);
        let id = doppelganger_id(image.id).unwrap();
        w.shared.restorables.push(Restorable::Effects(3));
        QueueImage { tile }.apply(&mut w, 0);
        QueueImage { tile }.apply(&mut w, image.id);
        assert_eq!(w.doppelganger(id).unwrap().base.mTile, Some(index));
        assert_eq!(w.shared.restorables.at(0), Some(Restorable::Effects(3)));
        assert_eq!(w.shared.restorables.at(1), Some(Restorable::Doppelganger(id)));
        assert_eq!(w.shared.restorables.at(2), None);
        assert_eq!(World::new().shared.restorables.at(0), None);
    }

    #[test]
    fn retirement_waits_for_a_reentrant_model_and_cannot_release_a_reused_slot() {
        let mut w = World::new();
        let mut unit = Box::new(Unit::new(true));
        unit.rts.mIsValid = true;
        unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        let (uid, handle) = w.units_mut().insert(unit, false);
        w.units_mut().get_mut(uid).unwrap().unit.mComplexUnit = Some(uid);
        let live = NewImage::Live.apply(&mut w, handle);
        assert_eq!((live.tile, live.complex), (0, handle));
        assert!(w.doppelganger(doppelganger_id(live.id).unwrap()).unwrap().base.mIsComplex);
        let empty = NewImage::Saved(false).apply(&mut w, 0);
        assert_eq!(RetireImage::Unlink.apply(&mut w, empty.id), None);
        assert!(w.doppelganger(doppelganger_id(empty.id).unwrap()).is_none());
        let saved = NewImage::Saved(true).apply(&mut w, 0);
        let id = doppelganger_id(saved.id).unwrap();
        let obj = w.doppelganger_mut(id).unwrap();
        assert_eq!(obj.complex.mTileX, -10000);
        let model = GraphicObjectHandle::from_raw(53);
        obj.complex.mModel = model;
        obj.base.mUnit = crate::units::player_objects::UnitPtrHandle::from_raw(handle as usize);
        assert_eq!(RetireImage::Unlink.apply(&mut w, saved.id), Some(model));
        assert_eq!(w.remove_doppelganger(id).unwrap().base.mUnit.raw(), 0);
        let other = NewImage::Saved(false).apply(&mut w, 0);
        assert!(RetireImage::AfterUnload.apply(&mut w, saved.id).is_none());
        assert!(w.doppelganger(doppelganger_id(other.id).unwrap()).is_some());
    }
    #[test]
    fn load_resolves_the_class_and_only_reconstructs_old_foundations() {
        let mut world = World::new();
        let mut class = crate::world::UnitClass::new();
        class.fields.mUnitType = 43;
        class.fields.mCategory = 2;
        class.fields.mScale = 1.25;
        let id = crate::ids::ClassId::new(3);
        world.unit_classes_mut().insert(id, class);
        let mut unit = Box::new(Unit::new(true));
        unit.unit.mUnitClass = Some(id);
        unit.unit.mHitPoints = 1;
        unit.complex.mIsBuilt = false;
        unit.complex.mIsFoundation = false;
        let (_, handle) = world.units_mut().insert(unit, false);
        RecordEdit::Scale { saved: 2.0, scenario: true }.apply(&mut world, handle);
        RecordEdit::LauncherClass(3).apply(&mut world, handle);
        let result = RecordEdit::FinishFractions { legacy: false }.apply(&mut world, handle);
        assert_eq!(result, None);
        let u = rec::unit_in(&world, handle).unwrap();
        assert!(!u.complex.mIsFoundation);
        assert_eq!(u.physical_model.scale, 1.25);
        assert_eq!(u.complex.mLauncherClass, Some(id));
        RecordEdit::Scale { saved: 2.0, scenario: false }.apply(&mut world, handle);
        let result = RecordEdit::FinishFractions { legacy: true }.apply(&mut world, handle);
        assert_eq!(result, Some(FoundationMedia { player: 0, kind: 43 }));
        let u = rec::unit_in(&world, handle).unwrap();
        assert!(u.complex.mIsFoundation);
        assert_eq!(u.physical_model.scale, 2.0);
    }

    #[test]
    fn loaded_ids_remain_pending_until_repair_and_clears_reset_both_lists() {
        use UnitEdit::*;
        let mut unit = Unit::new(true);
        unit.complex.mUnitVariables = vec![0; 2];
        let entry = EeUnitsProductionEntry { mTechnology: 42, mFlag: -1 };
        for edit in [PushCitizen(91), PushCargo(45), ResizeHeld(2), Held(1, 23), Variable(1, -42), PushBuild(entry)] {
            edit.apply(&mut unit);
        }
        let pending = unit.pending_load_refs().unwrap();
        assert_eq!(pending.citizen_build_queue, [91]);
        assert_eq!(pending.cargo, [45]);
        assert_eq!(pending.held_units, [0, 23]);
        assert_eq!(unit.complex.mHeldUnits, [None, None]);
        assert_eq!(unit.complex.mCitizenBuildQueue, [None]);
        assert_eq!(unit.complex.mUnitVariables, [0, -42]);
        assert_eq!(unit.complex.mBuildQueue, [entry]);
        for edit in [ClearCitizens, ClearCargo, BuildQueue(Vec::new()), EraseHeld(0)] {
            edit.apply(&mut unit);
        }
        assert!(unit.complex.mCitizenBuildQueue.is_empty());
        let pending = unit.pending_load_refs().unwrap();
        assert!(pending.citizen_build_queue.is_empty() && pending.cargo.is_empty());
        assert_eq!(unit.complex.mHeldUnits, [None]);
        RestoreCargo(vec![None]).apply(&mut unit);
        assert!(unit.complex.mBuildQueue.is_empty());
        BuildQueue(vec![entry]).apply(&mut unit);
        assert_eq!(unit.complex.mBuildQueue, [entry]);
        assert_eq!(unit.complex.mCargo, [None]);
    }

    #[test]
    fn save_queries_resolve_citizens_in_the_supplied_world_and_preserve_scalar_widths() {
        let mut w = World::new();
        let mut target = Box::new(Unit::new(true));
        target.rts.mIsValid = true;
        target.rts.mUnitID = u32::MAX - 1;
        let (id, _) = w.units_mut().insert(target, false);
        let mut u = Box::new(Unit::new(true));
        u.complex.mCitizenBuildQueue = vec![Some(id), None];
        u.complex.mNumTurretAngles = 2;
        u.complex.mIgnoredTargets.push(EeUnitsIgnoredTarget {
            mTileX: -3,
            mTileY: 5,
            mFromX: 71,
            mFromY: -1,
            mUnitID: u32::MAX,
            mTime: 33,
        });
        u.complex.mTurretAngles = vec![1.0, 2.0];
        UnitEdit::TurretAngle(1, -3.25).apply(&mut u);
        let (_, h) = w.units_mut().insert(u, false);
        let saved = rec::unit_in(&w, h).unwrap();
        assert_eq!(saved.complex.mTurretAngles[1], -3.25);
        assert_eq!(crate::units::dop_save::citizen_id(&w, saved.complex.mCitizenBuildQueue[0]), Some(u32::MAX - 1));
        assert_eq!(crate::units::dop_save::citizen_id(&w, saved.complex.mCitizenBuildQueue[1]), None);
        assert_eq!(crate::units::dop_save::citizen_id(&World::new(), saved.complex.mCitizenBuildQueue[0]), None);
        RecordEdit::Unit(UnitEdit::ResizeTurrets(0)).apply(&mut w, h);
        assert!(rec::unit_in(&w, h).unwrap().complex.mTurretAngles.is_empty());
    }

    #[test]
    fn live_fields_stay_on_the_target_and_fraction_repair_uses_class_defaults() {
        use UnitEdit::*;
        let mut w = World::new();
        let (_, h) = w.units_mut().insert(Box::new(Unit::new(true)), false);
        let half = 0.5_f32.to_bits() as i32;
        for e in [
            Patrol(None),
            CurrentResearch(-2),
            Behavior(None),
            Herd(None),
            ClearOwner,
            ClearLastAttacker,
            PhysicsAction(u32::MAX),
            ProductionTime(3),
            WeaponTag(84),
            ClearReleasedEffects,
            AreaEffects(3),
            RottingTime(-3),
            Resource(50),
        ] {
            RecordEdit::Unit(e).apply(&mut w, h);
        }
        let x = &mut rec::unit_mut_in(&mut w, h).unwrap().complex;
        x.mFlightTime = half;
        x.mGarrisonCount = half;
        x.mLastHitPoints = 0;
        x.mPower = 0;
        RecordEdit::ClassDeletability.apply(&mut w, h);
        assert_eq!((RecordEdit::FinishFractions { legacy: false }).apply(&mut w, h), None);
        let u = rec::unit_in(&w, h).unwrap();
        let x = &u.complex;
        assert!(!x.mIsDeletable);
        assert_eq!((x.mLastHitPoints, x.mFlightTime, x.mGarrisonCount, x.mPower), (0, 1, 1, 0));
        assert_eq!((x.mCurrentPhysicsAction, x.mCurrentResearch, x.mProductionTime), (u32::MAX, -2, 3));
        assert_eq!((x.mWeaponTagPoint, x.mNumAreaEffects, x.mRottingAwayTime, u.unit.mResourceAmount), (84, 3, -3, 50));
    }

    #[test]
    fn loaded_model_tail_and_late_unload_respect_the_image_generation() {
        let mut world = World::new();
        let image = world.register_doppelganger(Default::default());
        let mut tail = EeUnitsComplexDopFields { mFrame: 9, mTileX: 42, ..Default::default() };
        tail.mTransformation.m[0][3] = 4.5;
        RecordEdit::Model(ModelView::Decoded(tail)).apply(&mut world, image.to_raw());
        assert_eq!(world.doppelganger(image).unwrap().complex, tail);
        RecordEdit::Model(ModelView::Unloaded).apply(&mut world, image.to_raw());
        let reset = &world.doppelganger(image).unwrap().complex;
        assert_eq!((reset.mTileX, reset.mFrame), (-10000, 0));
        assert_eq!(reset.mTransformation, tail.mTransformation);
        world.remove_doppelganger(image).unwrap();
        let replacement = world.register_doppelganger(Default::default());
        let original = world.doppelganger(replacement).unwrap().complex;
        for source in [ModelView::Decoded(tail), ModelView::Unloaded] {
            RecordEdit::Model(source).apply(&mut world, image.to_raw());
            assert_eq!(world.doppelganger(replacement).unwrap().complex, original);
        }
    }

    #[test]
    fn doppelganger_copies_the_seen_unit_and_can_copy_its_own_transform() {
        let mut w = World::new();
        let mut u = Box::new(Unit::new(true));
        u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        u.complex.mIsFoundation = true;
        u.unit.mResourceAmount = 55;
        u.unit.mHitPoints = 9;
        u.physical_model.frame = 11;
        u.physical_model.scale = 1.25;
        u.complex.mAnimation = 48;
        let (_, source) = w.units_mut().insert(u, false);
        let id = w.register_doppelganger(Default::default());
        let h = id.to_raw();
        let cid = crate::ids::ClassId::new(3);
        let mut cls = crate::world::unit_class::UnitClass::new();
        cls.fields.mCategory = crate::unit_ids::EEUnitCategory::kUnitCategoryResource as u32;
        w.unit_classes_mut().insert(cid, cls);
        rec::unit_mut_in(&mut w, source).unwrap().unit.mUnitClass = Some(cid);
        RecordEdit::PackAmount(source).apply(&mut w, h);
        let model = GraphicObjectHandle::from_raw(37);
        assert_eq!(
            Observation { unit: source, model, appearance: Appearance::Complex(source) }.apply(&mut w, h),
            Some(model)
        );
        let d = &w.doppelganger(id).unwrap().complex;
        assert!(d.mIsFoundation);
        assert_eq!(d.mModel.raw(), 37);
        assert_eq!((d.mPackedHitPoints, d.mFrame, d.mAnimation, d.mScale), (i32::MIN | 55, 11, 48, 1.25));
        rec::unit_mut_in(&mut w, source).unwrap().unit.mUnitClass = None;
        RecordEdit::PackAmount(source).apply(&mut w, h);
        let rts = &mut rec::unit_mut_in(&mut w, source).unwrap().rts;
        (rts.mTileX, rts.mTileY) = (-10000, 8);
        let simple = Appearance::Simple { scale: 0., position: [1., 2., 3.] };
        assert_eq!(Observation { unit: source, model, appearance: simple }.apply(&mut w, h), Some(model));
        RecordEdit::Model(ModelView::Copy(h)).apply(&mut w, h);
        let other = w.register_doppelganger(Default::default());
        RecordEdit::Model(ModelView::Copy(h)).apply(&mut w, other.to_raw());
        assert_eq!(w.doppelganger(other).unwrap().complex, w.doppelganger(id).unwrap().complex);
        RecordEdit::Model(ModelView::Copy(0)).apply(&mut w, other.to_raw());
        assert_eq!(
            w.doppelganger(other).unwrap().complex.mTransformation,
            w.doppelganger(id).unwrap().complex.mTransformation
        );
        let d = &w.doppelganger(id).unwrap().complex;
        assert_eq!((d.mTileX, d.mTileY, d.mScale, d.mPackedHitPoints), (-10000, 8, 0.0, i32::MIN | 9));
        let m = &d.mTransformation.m;
        assert_eq!([m[0][3], m[1][3], m[2][3]], [1.0, 2.0, 3.0]);
        w.remove_doppelganger(id).unwrap();
        let replacement = w.register_doppelganger(Default::default());
        assert_eq!(Observation { unit: source, model, appearance: Appearance::Complex(source) }.apply(&mut w, h), None);
        assert!(w.doppelganger(replacement).unwrap().complex.mModel.is_null());
    }

    #[test]
    fn loaded_waypoints_require_complex_storage_and_keep_the_model_transform() {
        use UnitEdit::*;
        let mut u = Unit::new(true);
        let mut t = GeTransformation::IDENTITY;
        t.m[1][3] = -4.0;
        Location(t).apply(&mut u);
        Scale(1.25).apply(&mut u);
        let point = EeUnitsWaypoint { distance: 5.0, ..Default::default() };
        PushWaypoint(point).apply(&mut u);
        assert!(u.waypoints.is_none());
        u.waypoints = Some(Box::default());
        PushWaypoint(point).apply(&mut u);
        assert_eq!(u.waypoints.as_ref().unwrap().front().unwrap().distance, 5.0);
        ClearWaypoints.apply(&mut u);
        assert!(u.waypoints.as_ref().unwrap().is_empty());
        assert_eq!(u.physical_model.location.m[1][3], -4.0);
        assert_eq!(u.physical_model.scale, 1.25);
    }

    #[test]
    fn decoded_parts_update_only_the_selected_components() {
        use UnitEdit::*;
        let mut u = Unit::new(true);
        for edit in [
            ConversionEffect(9),
            HealEffect(10),
            FireEffect(11),
            Pair([5.0, -2.0]),
            Color([0.25, 0.5, 0.75]),
            ProjectileStart(Ge3DPoint { x: 7.0, ..Default::default() }),
            LastMapPosition(Ge3DPoint { y: 8.0, ..Default::default() }),
            AngularVelocity(GeOrientation { roll: -1.0, ..Default::default() }),
            Orientation(GeOrientation { pitch: 1.0, ..Default::default() }),
            ContactX(1.0),
            ContactY(2.0),
            ContactZ(3.0),
            ContactY(-2.0),
        ] {
            edit.apply(&mut u);
        }
        let x = &u.complex;
        assert_eq!((x.mConversionEffect.mValue, x.mHealEffect.mValue, x.mFireEffect.mValue), (9, 10, 11));
        assert_eq!((x.mU0DC.x, x.mU0DC.y), (5.0, -2.0));
        assert_eq!((x.mColor.red, x.mColor.green, x.mColor.blue), (0.25, 0.5, 0.75));
        assert_eq!(
            (x.mProjectileStart.x, x.mLastMapPosition.y, x.mAngularVelocity.roll, x.mOrientation.pitch),
            (7.0, 8.0, -1.0, 1.0)
        );
        assert_eq!(x.mInitialContactLocation, Ge3DPoint { x: 1.0, y: -2.0, z: 3.0 });
    }
}
