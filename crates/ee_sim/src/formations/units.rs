//! `EEFormation::Place` and `Arrange` over the world's units, their capture record and the capture's sweep (was
//! `EEFormation.cpp`'s marshalling, `CapturePlace` and `EEFormationCaptureSweep`; game core round 14): the units'
//! outer collision radii are read through the world's views, the slots are written into the caller's
//! `EEFormationSlot`s.

use std::collections::HashMap;
use std::ffi::c_void;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::GeTransformation;

use crate::app::capture::Recording;
use crate::app::capture_record::Record;
use crate::formations::capture::{replay_shape, shape_of, shape_words};
use crate::formations::{EeFormationFrame, EeFormationSlot, Vec3};
use std::sync::Arc;

/// `EEFormationSlot` (ee/EEFormation.h): the position, the unit (an `EEComplexUnit*`) and the heading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeFormationUnitSlot {
    pub position: Vec3,
    pub unit: *mut c_void,
    pub heading: f32,
}

/// The types `EEFormation::IsCircle` names.
fn is_circle(kind: i32) -> bool {
    kind == 6 || kind == 7
}

/// The frame of a formation's members (`mOrientation`'s rotation rows, `mCenter`, `mHeading`).
fn frame_of(orientation: &GeTransformation, center: Vec3, heading: f32) -> EeFormationFrame {
    let mut rows = [[0.0f32; 3]; 3];
    for (row, m) in rows.iter_mut().zip(orientation.m.iter()) {
        row.copy_from_slice(&m[..3]);
    }
    EeFormationFrame { orientation: rows, center, heading }
}

/// `CapturePlace`'s record of one `Place`: the type, the frame, the shape's words, the radii and the slots (each
/// with the index of its unit in the input: the first equal one, as the C++'s search).
fn place_record(
    owner: Arc<Recording>,
    kind: i32,
    min_radius: f32,
    frame: &EeFormationFrame,
    radii: &[f32],
    slots: &[EeFormationSlot],
    same: &dyn Fn(usize, usize) -> bool,
) -> Record {
    let (tag, words) = shape_of(kind, min_radius).map_or((0, Vec::new()), |s| shape_words(&s));
    let mut record = Record::for_recording(tag, owner);
    record.i32(kind);
    for row in &frame.orientation {
        row.iter().for_each(|&v| record.f32(v));
    }
    frame.center.iter().for_each(|&v| record.f32(v));
    record.f32(frame.heading);
    words.iter().for_each(|&w| record.u32(w));
    record.u32(radii.len() as u32);
    radii.iter().for_each(|&r| record.f32(r));
    record.u32(slots.len() as u32);
    for slot in slots {
        slot.position.iter().for_each(|&v| record.f32(v));
        record.f32(slot.heading);
        let index = (0..radii.len()).find(|&j| same(j, slot.unit as usize)).map_or(u32::MAX, |j| j as u32);
        record.u32(index);
    }
    record
}

/// The slots of a `Place` of `kind` over `radii` and, while the capture runs, its record. None for an empty circle
/// (the C++ returned before placing).
fn place(
    owner: &Arc<Recording>,
    kind: i32,
    min_radius: f32,
    frame: &EeFormationFrame,
    radii: &[f32],
    same: &dyn Fn(usize, usize) -> bool,
) -> Option<Vec<EeFormationSlot>> {
    if is_circle(kind) && radii.is_empty() {
        return None;
    }
    let slots = shape_of(kind, min_radius).map_or(Vec::new(), |shape| replay_shape(&shape, frame, radii));
    if owner.active() {
        place_record(owner.clone(), kind, min_radius, frame, radii, &slots, same).commit();
    }
    Some(slots)
}

/// A complex unit's `mUnitClass->mOuterCollisionSphere`.
fn outer_radius_in(world: &crate::World, unit: u64) -> f32 {
    let u = world.units().get_by_handle(unit).expect("a formation's unit exists");
    let cid = u.unit.mUnitClass.expect("a formation's unit has a class");
    world.class(cid).expect("a formation's unit has a class").fields.mOuterCollisionSphere
}

/// Places `units` in `world` and writes one `EEFormationSlot` per unit into `out`.
fn place_into_in(
    world: &crate::World,
    kind: i32,
    min_radius: f32,
    frame: &EeFormationFrame,
    units: &[u64],
    out: &mut [EeFormationUnitSlot],
) {
    let radii: Vec<f32> = units.iter().map(|&u| outer_radius_in(world, u)).collect();
    let Some(slots) = place(&world.shared.recording, kind, min_radius, frame, &radii, &|j, k| units[j] == units[k])
    else {
        return;
    };
    debug_assert!(slots.len() == units.len(), "a Place fills one slot per unit");
    for (dst, slot) in out.iter_mut().zip(slots.iter()) {
        *dst = EeFormationUnitSlot {
            position: slot.position,
            unit: std::ptr::with_exposed_provenance_mut(units[slot.unit as usize] as usize),
            heading: slot.heading,
        };
    }
}

/// `EEFormation`'s members (the original's from `mOrientation` on; ee/EEFormation.h until units round 21: the groups'
/// and the herds' formation statements read and write them here).
#[derive(Debug)]
#[allow(non_snake_case)]
pub struct EeFormationFields {
    /// `mOrientation` (a `GETransformation`: its `mMatrix`)
    pub mOrientation: [[f32; 4]; 4],
    pub mCenter: Vec3,
    pub mHeading: f32,
    /// 0-3 short, long, loose, staggered line; 4-5 deep, shallow wedge; 6-7 inward, outward circle
    pub mType: i32,
    pub mB5C: bool,
    /// a circle's lower bound of the radius
    pub mMinRadius: f32,
}

/// A group formation (RTTI EEFormation > UReferenceCounter, vtable 0x43f838; units round 21: Rust's): its members and
/// its reference count, the object deleted at the last [`formation_dereference_in`]. The original's eight subclasses only
/// gave a type its constructor's members (capture.rs `shape_of`).
#[derive(Debug)]
pub struct Formation {
    fields: EeFormationFields,
    references: u32,
}

#[derive(Debug)]
pub(crate) struct FormationStore {
    next_id: u64,
    entries: HashMap<u64, Formation>,
}

impl FormationStore {
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn new() -> Self {
        Self { next_id: 1, entries: HashMap::new() }
    }
}

impl Formation {
    /// Build the initial reference without borrowing a world. A menu owns this
    /// value until the send and close callbacks have selected the destination.
    pub fn new(kind: i32) -> Option<Self> {
        if !(0..8).contains(&kind) {
            return None;
        }
        let fields = EeFormationFields {
            mOrientation: GeTransformation::IDENTITY.m,
            mCenter: [0.0; 3],
            mHeading: 0.0,
            mType: kind,
            mB5C: true,
            mMinRadius: 0.5,
        };
        Some(Self { fields, references: 1 })
    }

    fn install(self, store: &mut FormationStore) -> u64 {
        let id = store.next_id;
        store.next_id += 1;
        store.entries.insert(id, self);
        id
    }
}

/// Create and register a formation, or return zero for an unknown type.
pub fn formation_new_in(world: &mut crate::World, formation_type: i32) -> u64 {
    Formation::new(formation_type).map_or(0, |value| value.install(&mut world.formations))
}

/// Retain a live formation in its owning world.
pub fn formation_reference_in(world: &mut crate::World, formation: u64) {
    if formation == 0 {
        return;
    }
    if let Some(f) = world.formations.entries.get_mut(&formation) {
        f.references += 1;
    }
}

/// Release the owned formation reference and retire its storage when last.
pub fn formation_dereference_in(world: &mut crate::World, formation: u64) {
    if formation == 0 {
        return;
    }
    let store = &mut world.formations;
    let remove = if let Some(f) = store.entries.get_mut(&formation) {
        f.references -= 1;
        f.references == 0
    } else {
        false
    };
    if remove {
        store.entries.remove(&formation);
    }
}

/// A replacement either owns its initial reference or borrows an existing formation.
/// A shared zero handle releases the old reference without acquiring another.
pub enum FormationSource {
    New(i32),
    /// A saved active group must restore a missing formation as zero, even
    /// though an invalid ordinary order would keep the existing formation.
    Saved {
        kind: i32,
        fields: crate::units::group_obj::FormationState,
    },
    /// A network formation order also applies to the selection's saved group.
    Selection {
        kind: i32,
        b5c: bool,
    },
    Shared(u64),
    /// Borrow the formation from another group in the same world.
    FromGroup(u64),
    /// Take over the reference created before the UI posted the menu command.
    Menu(Formation),
}

fn replace_in(w: &mut crate::World, old: u64, source: FormationSource) -> u64 {
    let next = match source {
        FormationSource::New(kind) => {
            let f = formation_new_in(w, kind);
            if f == 0 {
                return old;
            }
            f
        }
        FormationSource::Saved { kind, fields } => {
            let next = formation_new_in(w, kind);
            if next != 0 {
                let f = formation_fields_mut_in(w, next);
                for (dst, src) in f.mOrientation.iter_mut().flatten().zip(fields.orientation) {
                    *dst = src;
                }
                f.mCenter = fields.center;
                f.mHeading = fields.heading;
                f.mB5C = fields.b5c;
            }
            next
        }
        FormationSource::Selection { kind, b5c } => {
            let next = formation_new_in(w, kind);
            formation_fields_mut_in(w, next).mB5C = b5c;
            next
        }
        FormationSource::Menu(mut formation) => {
            formation.fields.mB5C = true;
            formation.install(&mut w.formations)
        }
        FormationSource::FromGroup(group) => {
            let handle = crate::units::group_obj::formation_of_in(w, group);
            return replace_in(w, old, FormationSource::Shared(handle));
        }
        FormationSource::Shared(handle) => {
            if old == handle {
                return old;
            }
            formation_reference_in(w, handle);
            handle
        }
    };
    formation_dereference_in(w, old);
    next
}

pub(crate) fn replace_group_in(w: &mut crate::World, group: u64, source: FormationSource) -> u64 {
    let active = w.groups().get_raw(group).expect("live group");
    let saved = active.saved_group;
    let selection = matches!(source, FormationSource::Selection { .. });
    let next = replace_in(w, active.formation, source);
    w.groups_mut().get_raw_mut(group).unwrap().formation = next;
    // Only a distinct saved group needs its own reference to the new formation.
    if selection && saved != 0 && saved != group {
        replace_group_in(w, saved, FormationSource::Shared(next));
    }
    next
}

/// Shared reference to the fields of live formation `formation` in `world`.
pub fn formation_fields_in(world: &crate::World, formation: u64) -> &EeFormationFields {
    &world.formations.entries.get(&formation).expect("live formation handle").fields
}

/// Mutable reference to the fields of live formation `formation` in `world`.
pub fn formation_fields_mut_in(world: &mut crate::World, formation: u64) -> &mut EeFormationFields {
    &mut world.formations.entries.get_mut(&formation).expect("live formation handle").fields
}

/// `EEFormation::Place(units, slots)` in `world` into a fresh slot list (one slot per unit; a circle's appending
/// is the same into an empty list), and the capture's record of the call. An empty circle places and records nothing.
pub fn formation_place_in(world: &crate::World, formation: u64, units: &[u64]) -> Vec<EeFormationUnitSlot> {
    let f = formation_fields_in(world, formation);
    let frame = frame_of(&GeTransformation { m: f.mOrientation }, f.mCenter, f.mHeading);
    let mut out =
        vec![EeFormationUnitSlot { position: [0.0; 3], unit: std::ptr::null_mut(), heading: 0.0 }; units.len()];
    place_into_in(world, f.mType, f.mMinRadius, &frame, units, &mut out);
    out
}

/// Arrange the group's members in group order.
pub fn formation_arrange_in(world: &crate::World, formation: u64, group: u64) -> Vec<EeFormationUnitSlot> {
    let units: &[u64] =
        if group != 0 { world.groups().get_raw(group).map_or(&[], |gr| gr.units.as_slice()) } else { &[] };
    formation_place_in(world, formation, units)
}

/// A path request keeps its member order across all centres. Hold only the
/// request's slice and copied geometry, never the World or a formation borrow.
pub struct PathFormation<'a> {
    recording: Arc<Recording>,
    kind: i32,
    min_radius: f32,
    frame: EeFormationFrame,
    radii: Vec<f32>,
    units: &'a [u64],
}

impl<'a> PathFormation<'a> {
    pub(crate) fn new(w: &crate::World, formation: u64, units: &'a [u64]) -> Self {
        let f = formation_fields_in(w, formation);
        Self {
            recording: w.shared.recording.clone(),
            kind: f.mType,
            min_radius: f.mMinRadius,
            frame: frame_of(&GeTransformation { m: f.mOrientation }, f.mCenter, f.mHeading),
            radii: units.iter().map(|&unit| outer_radius_in(w, unit)).collect(),
            units,
        }
    }
}

impl crate::units::group_obj::PathLayout for PathFormation<'_> {
    fn positions(&self, center: Vec3) -> Vec<Vec3> {
        let frame = EeFormationFrame { center, ..self.frame };
        let slots = place(&self.recording, self.kind, self.min_radius, &frame, &self.radii, &|j, k| {
            self.units[j] == self.units[k]
        })
        .unwrap_or_default();
        debug_assert_eq!(slots.len(), self.units.len());
        let mut positions: Vec<_> = slots.into_iter().map(|slot| slot.position).collect();
        positions.resize(self.units.len(), [0.0; 3]);
        positions
    }
}

/// Active group placement persists its new centre and optional yaw.
pub(crate) fn place_at_in(
    w: &mut crate::World,
    center: Vec3,
    group: u64,
    yaw: Option<f32>,
) -> Vec<EeFormationUnitSlot> {
    let formation = crate::units::group_obj::formation_of_in(w, group);
    let fields = formation_fields_mut_in(w, formation);
    fields.mCenter = center;
    if let Some(yaw) = yaw {
        fields.mHeading = yaw;
        let mut t = GeTransformation { m: fields.mOrientation };
        t.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
        fields.mOrientation = t.m;
    }
    formation_arrange_in(w, formation, group)
}

/// `EEGetHeadingBetween` as the C++ sweep called it: the export, which keeps the leaf's note.
#[cfg(not(test))]
fn heading_between(from: Vec3, to: Vec3) -> f32 {
    crate::units::uu_ffi::heading_between(from, to)
}
#[cfg(test)]
fn heading_between(from: Vec3, to: Vec3) -> f32 {
    crate::units::uu_world::heading_between(from, to)
}

/// The group sizes the sweep places.
const SWEEP_SIZES: [usize; 16] = [1, 2, 3, 4, 5, 6, 9, 10, 11, 16, 20, 21, 22, 23, 43, 64];

/// The frame and minimum radius the sweep gives a formation of `kind` over `size` units from `first` towards
/// `yaw`: odd sizes keep the identity orientation (as the herds' circles), a circle of a size divisible by three
/// gets a minimum radius of its own.
fn sweep_formation(kind: i32, size: usize, first: Vec3, yaw: f32) -> (EeFormationFrame, f32) {
    let mut orientation = GeTransformation::IDENTITY;
    if size.is_multiple_of(2) {
        orientation.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
    }
    let min_radius = if is_circle(kind) && size.is_multiple_of(3) { size as f32 * 0.75 } else { 0.5 };
    (frame_of(&orientation, first, yaw), min_radius)
}

/// Collect the owning recording and living units together. A chain's order
/// determines which units belong to each trailing formation sample.
#[derive(Default)]
struct FormationSweep {
    owner: Option<Arc<Recording>>,
    per_player: Vec<Vec<(u64, Vec3, f32)>>,
}

impl crate::world::view::PlayerUnitScan for FormationSweep {
    fn begin(&mut self, world: &crate::World, _published: Option<&crate::world::WorldView<'_>>) -> bool {
        self.owner = world.shared.recording.active().then(|| world.shared.recording.clone());
        self.owner.is_some()
    }
    fn player<'a>(
        &mut self,
        world: &'a crate::World,
        _slot: usize,
        units: impl Iterator<Item = crate::world::UnitView<'a>>,
    ) {
        let all = units
            .filter_map(|unit| world.units().get(unit.unit_id()?))
            .filter(|u| u.unit.mHitPoints > 0)
            .filter_map(|u| world.units().get(u.unit.mComplexUnit?))
            .map(|cu| {
                let h = cu.as_handle();
                let m = cu.physical_model.location.m;
                let loc = [m[0][3], m[1][3], m[2][3]];
                (h, loc, outer_radius_in(world, h))
            })
            .collect();
        self.per_player.push(all);
    }
}

/// TEST ONLY: `EEFormationCaptureSweep`. With the capture on, EE-SIM calls this every few game minutes: every
/// formation type places groups of each player's newest living units (their real radii and positions), so that
/// lines and wedges, which the computer players never form, are captured too. Reads the world; changes nothing.
pub fn capture_sweep(token: &crate::world::WorldRead) {
    let mut scan = FormationSweep::default();
    if !token.scan_player_units(crate::world::view::PlayerSlots::AllInstalled, 1, &mut scan) {
        return;
    }
    let FormationSweep { owner: Some(owner), per_player } = scan else { return };
    for all in &per_player {
        for &size in SWEEP_SIZES.iter().take_while(|&&s| s <= all.len()) {
            let units = &all[all.len() - size..];
            let (first, last) = (units[0].1, units[size - 1].1);
            let yaw = heading_between(first, last);
            let radii: Vec<f32> = units.iter().map(|u| u.2).collect();
            for kind in 0..8 {
                let (frame, min_radius) = sweep_formation(kind, size, first, yaw);
                place(&owner, kind, min_radius, &frame, &radii, &|j, k| units[j].0 == units[k].0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formations::capture::{TAG_CIRCLE, TAG_LINE};

    #[test]
    fn direct_group_assignment_transfers_the_initial_reference() {
        let mut w = crate::World::new();
        let group = w.groups_mut().alloc(crate::world::Group::default()).to_raw();
        let change = |w: &mut crate::World, kind| replace_group_in(w, group, FormationSource::New(kind));
        let f = change(&mut w, 2);
        assert_eq!(w.formations.entries[&f].references, 1);
        assert_eq!(change(&mut w, -1), f);
        let next = change(&mut w, 3);
        assert!(!w.formations.entries.contains_key(&f));
        assert_eq!(w.groups().get_raw(group).unwrap().formation, next);
        assert_eq!(w.formations.entries[&next].references, 1);
    }

    #[test]
    fn the_menu_transfers_its_reference_only_to_the_current_group() {
        use crate::world::Group;
        let mut w = crate::World::new();
        let saved = w.groups_mut().alloc(Group::default()).to_raw();
        let active = w.groups_mut().alloc(Group { saved_group: saved, ..Default::default() }).to_raw();
        let original = replace_group_in(&mut w, saved, FormationSource::New(2));
        assert_eq!(replace_group_in(&mut w, active, FormationSource::FromGroup(saved)), original);
        assert_eq!(w.formations.entries[&original].references, 2);
        let mut menu = Formation::new(5).unwrap();
        menu.fields.mB5C = false;
        assert_eq!(w.formations.entries.len(), 1);
        let pending = replace_group_in(&mut w, active, FormationSource::Menu(menu));
        assert_eq!(formation_fields_in(&w, pending).mType, 5);
        assert_eq!(w.formations.entries[&original].references, 1);
        assert_eq!(w.formations.entries[&pending].references, 1);
        assert!(formation_fields_in(&w, pending).mB5C);
        assert_eq!(w.groups().get_raw(saved).unwrap().formation, original);
        assert_eq!(w.groups().get_raw(active).unwrap().formation, pending);
    }

    #[test]
    fn a_selection_and_its_saved_group_share_exactly_two_references() {
        use crate::world::Group;
        let mut w = crate::World::new();
        let saved = w.groups_mut().alloc(Group::default()).to_raw();
        let group = w.groups_mut().alloc(Group { saved_group: saved, ..Default::default() }).to_raw();
        let f = replace_group_in(&mut w, saved, FormationSource::New(0));
        let shared = FormationSource::Shared(f);
        assert_eq!(replace_group_in(&mut w, group, shared), f);
        assert_eq!(w.formations.entries[&f].references, 2);
        let next = replace_group_in(&mut w, group, FormationSource::Selection { kind: 6, b5c: false });
        assert_eq!(w.formations.entries.len(), 1);
        assert_eq!(w.formations.entries[&next].references, 2);
        assert!(!formation_fields_in(&w, next).mB5C);
        assert_eq!(w.groups().get_raw(saved).unwrap().formation, next);
        assert_eq!(w.groups().get_raw(group).unwrap().formation, next);
        w.groups_mut().get_raw_mut(group).unwrap().saved_group = 0;
        let other = replace_group_in(&mut w, group, FormationSource::Selection { kind: 2, b5c: true });
        assert_eq!(w.formations.entries[&next].references, 1);
        assert_eq!(w.formations.entries[&other].references, 1);
        assert_eq!(w.groups().get_raw(saved).unwrap().formation, next);
        assert_eq!(w.groups().get_raw(group).unwrap().formation, other);
        w.groups_mut().get_raw_mut(group).unwrap().saved_group = group;
        let own = replace_group_in(&mut w, group, FormationSource::Selection { kind: 4, b5c: true });
        assert_eq!(w.formations.entries[&own].references, 1);
        assert!(!w.formations.entries.contains_key(&other));
        assert_eq!(w.groups().get_raw(saved).unwrap().formation, next);
    }

    #[test]
    fn transferring_a_formation_preserves_the_shared_owner() {
        let mut w = crate::World::new();
        let first = replace_in(&mut w, 0, FormationSource::New(3));
        let shared = formation_new_in(&mut w, 6);
        assert_eq!(replace_in(&mut w, first, FormationSource::Shared(shared)), shared);
        assert!(!w.formations.entries.contains_key(&first));
        replace_in(&mut w, shared, FormationSource::Shared(shared));
        assert_eq!(w.formations.entries[&shared].references, 2);
        formation_dereference_in(&mut w, shared);
        let center = [8.0, 9.0, 3.0];
        use crate::units::group_obj::PathLayout;
        let original = formation_fields_in(&w, shared).mCenter;
        assert!(PathFormation::new(&w, shared, &[]).positions(center).is_empty());
        assert_eq!(formation_fields_in(&w, shared).mCenter, original);
        replace_in(&mut w, shared, FormationSource::Shared(0));
        assert!(w.formations.entries.is_empty());
    }

    #[test]
    fn projecting_a_path_matches_place_without_writing_the_shared_frame() {
        use crate::units::group_obj::PathLayout;
        let mut w = crate::World::new();
        let mut members = Vec::new();
        for (id, radius) in [1.0, 0.25, 0.75].into_iter().enumerate() {
            let class_id = crate::ids::ClassId::new(id as u16);
            let mut class = crate::world::unit_class::UnitClass::new();
            class.fields.mOuterCollisionSphere = radius;
            w.unit_classes_mut().insert(class_id, class);
            let mut unit = Box::new(crate::world::unit::Unit::new(true));
            unit.unit.mUnitClass = Some(class_id);
            members.push(w.units_mut().insert(unit, false).1);
        }
        members.push(members[0]);
        for kind in 0..=7 {
            let f = formation_new_in(&mut w, kind);
            let reference = formation_new_in(&mut w, kind);
            for handle in [f, reference] {
                let fields = formation_fields_mut_in(&mut w, handle);
                fields.mHeading = 0.75;
                fields.mMinRadius = 2.5;
                fields.mCenter = [11.5, 12.5, 0.0];
            }
            let layout = PathFormation::new(&w, f, &members);
            for center in [[5.5, 6.5, 0.0], [9.5, 12.5, 0.0]] {
                formation_fields_mut_in(&mut w, reference).mCenter = center;
                let slots = formation_place_in(&w, reference, &members);
                assert_eq!(layout.positions(center), slots.iter().map(|s| s.position).collect::<Vec<_>>());
                assert_eq!(formation_fields_in(&w, f).mCenter, [11.5, 12.5, 0.0]);
            }
        }
    }

    #[test]
    fn active_group_uses_its_own_formation_and_preserves_unset_yaw() {
        let mut w = crate::World::new();
        let f = formation_new_in(&mut w, 6);
        let g = w.groups_mut().alloc(crate::world::Group { formation: f, ..Default::default() }).to_raw();
        place_at_in(&mut w, [0.0; 3], g, Some(0.25));
        let orientation = formation_fields_in(&w, f).mOrientation;
        place_at_in(&mut w, [1.0; 3], g, None);
        let fields = formation_fields_in(&w, f);
        assert_eq!(fields.mCenter, [1.0; 3]);
        assert_eq!(fields.mHeading, 0.25);
        assert_eq!(fields.mOrientation, orientation);
        assert_eq!(replace_in(&mut w, f, FormationSource::New(-1)), f);
        let new = replace_in(&mut w, f, FormationSource::New(4));
        assert!(!w.formations.entries.contains_key(&f));
        assert_eq!(formation_fields_in(&w, new).mType, 4);
    }

    fn frame() -> EeFormationFrame {
        frame_of(&GeTransformation::IDENTITY, [10.0, 20.0, 1.0], 0.25)
    }

    #[test]
    fn the_frame_is_the_rotation_rows_the_center_and_the_heading() {
        let mut t = GeTransformation::IDENTITY;
        t.m[0] = [1.0, 2.0, 3.0, 4.0];
        t.m[2] = [7.0, 8.0, 9.0, 10.0];
        let f = frame_of(&t, [5.0, 6.0, 7.0], 0.5);
        assert_eq!(f.orientation, [[1.0, 2.0, 3.0], [0.0, 1.0, 0.0], [7.0, 8.0, 9.0]]);
        assert_eq!((f.center, f.heading), ([5.0, 6.0, 7.0], 0.5));
    }

    #[test]
    fn an_empty_circle_places_nothing_and_an_empty_line_places_no_slot() {
        assert_eq!(place(&Arc::default(), 6, 0.5, &frame(), &[], &|_, _| false), None);
        assert_eq!(place(&Arc::default(), 7, 0.5, &frame(), &[], &|_, _| false), None);
        assert_eq!(place(&Arc::default(), 0, 0.5, &frame(), &[], &|_, _| false), Some(Vec::new()));
    }

    #[test]
    fn a_place_fills_one_slot_per_unit() {
        let radii = [0.7f32, 1.2, 0.4, 1.0, 0.9];
        for kind in 0..8 {
            let slots = place(&Arc::default(), kind, 0.5, &frame(), &radii, &|j, k| j == k).unwrap();
            assert_eq!(slots.len(), radii.len(), "type {kind}");
            let mut seen: Vec<u32> = slots.iter().map(|s| s.unit).collect();
            seen.sort();
            assert_eq!(seen, [0, 1, 2, 3, 4], "type {kind}");
        }
    }

    #[test]
    fn the_record_is_the_cpp_layout() {
        let radii = [0.5f32, 0.75];
        let slots = place(&Arc::default(), 1, 0.5, &frame(), &radii, &|j, k| j == k).unwrap();
        let r = place_record(Arc::default(), 1, 0.5, &frame(), &radii, &slots, &|j, k| j == k);
        assert_eq!(r.tag, TAG_LINE);
        // the type, 9 rotation floats, the center, the heading, a long line's 14 words, the radii, the slots
        assert_eq!(r.data.len(), 4 + 36 + 12 + 4 + 14 * 4 + 4 + 2 * 4 + 4 + 2 * 20);
        assert_eq!(&r.data[..4], &1i32.to_le_bytes());
        assert_eq!(&r.data[4..8], &1.0f32.to_le_bytes());
        let slot0 = 4 + 36 + 12 + 4 + 56 + 4 + 8 + 4;
        assert_eq!(&r.data[slot0 + 16..slot0 + 20], &slots[0].unit.to_le_bytes());
        // a unit listed twice is found at its first place
        let twice = place_record(Arc::default(), 1, 0.5, &frame(), &radii, &slots, &|_, _| true);
        assert_eq!(&twice.data[slot0 + 16..slot0 + 20], &0u32.to_le_bytes());
        let none = place_record(Arc::default(), 6, 2.0, &frame(), &radii, &[], &|_, _| false);
        assert_eq!(none.tag, TAG_CIRCLE);
    }

    #[test]
    fn sweep_keeps_chain_order_and_duplicates_but_skips_dead_and_unlinked_units() {
        use crate::world::view::PlayerUnitScan;
        let mut world = crate::World::new();
        let class_id = crate::ids::ClassId::new(1);
        let mut class = crate::world::unit_class::UnitClass::new();
        class.fields.mOuterCollisionSphere = 0.25;
        world.unit_classes_mut().insert(class_id, class);
        let mut spawn = |x| {
            let mut unit = Box::new(crate::world::unit::Unit::new(true));
            unit.unit.mUnitClass = Some(class_id);
            unit.unit.mHitPoints = 1;
            unit.physical_model.location.m[0][3] = x;
            world.units_mut().insert(unit, false)
        };
        let (a, first) = spawn(3.);
        let (b, second) = spawn(8.);
        let (dead, _) = spawn(10.);
        let (missing, _) = spawn(11.);
        world.units_mut().get_mut(a).unwrap().unit.mComplexUnit = Some(a);
        world.units_mut().get_mut(b).unwrap().unit.mComplexUnit = Some(b);
        let dying = world.units_mut().get_mut(dead).unwrap();
        dying.unit.mComplexUnit = Some(dead);
        dying.unit.mHitPoints = 0;
        let mut scan = FormationSweep::default();
        let units =
            [b, dead, a, missing, b].into_iter().map(|id| crate::world::UnitView::from_world_id(&world, id).unwrap());
        scan.player(&world, 1, units);
        scan.player(&world, 3, std::iter::empty());
        assert_eq!(
            scan.per_player,
            [vec![(second, [8., 0., 0.], 0.25), (first, [3., 0., 0.], 0.25), (second, [8., 0., 0.], 0.25)], vec![]]
        );
    }

    #[test]
    fn the_sweep_turns_even_sizes_and_widens_circles_of_three() {
        let (odd, r) = sweep_formation(0, 3, [1.0, 2.0, 3.0], 0.5);
        assert_eq!(odd.orientation, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        assert_eq!((odd.center, odd.heading, r), ([1.0, 2.0, 3.0], 0.5, 0.5));
        let (even, r) = sweep_formation(6, 6, [0.0; 3], 0.5);
        assert_ne!(even.orientation, odd.orientation);
        assert_eq!(r, 4.5);
        assert_eq!(sweep_formation(7, 4, [0.0; 3], 0.5).1, 0.5);
        assert_eq!(sweep_formation(2, 6, [0.0; 3], 0.5).1, 0.5);
    }
}
