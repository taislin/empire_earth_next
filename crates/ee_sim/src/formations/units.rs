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
    let Some(slots) = place(&world.recording, kind, min_radius, frame, &radii, &|j, k| units[j] == units[k]) else {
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
/// its reference count, the object deleted at the last [`formation_dereference`]. The original's eight subclasses only
/// gave a type its constructor's members (capture.rs `shape_of`).
#[derive(Debug)]
struct Formation {
    fields: EeFormationFields,
    references: u32,
}

#[derive(Debug)]
pub(crate) struct FormationStore {
    next_id: u64,
    entries: HashMap<u64, Formation>,
}

impl FormationStore {
    pub(crate) fn new() -> Self {
        Self { next_id: 1, entries: HashMap::new() }
    }
}

/// [`formation_new`] operating directly on `world`.
pub fn formation_new_in(world: &mut crate::World, formation_type: i32) -> u64 {
    if !(0..8).contains(&formation_type) {
        return 0;
    }
    let fields = EeFormationFields {
        mOrientation: GeTransformation::IDENTITY.m,
        mCenter: [0.0; 3],
        mHeading: 0.0,
        mType: formation_type,
        mB5C: true,
        mMinRadius: 0.5,
    };
    let store = &mut world.formations;
    let id = store.next_id;
    store.next_id += 1;
    store.entries.insert(id, Formation { fields, references: 1 });
    id
}

/// `EEFormation::Create(kind)`: types 0-3 short, long, loose, staggered line; 4-5 deep, shallow wedge; 6-7 inward,
/// outward circle (one reference; the identity orientation, centre 0, heading 0, `mB5C` set, a circle's minimum
/// radius 0.5); 0 for another type.
pub fn formation_new(kind: i32) -> u64 {
    if !(0..8).contains(&kind) {
        return 0;
    }
    replace_formation(0, FormationSource::New(kind))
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

/// [`formation_dereference`] operating directly on `world`.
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
pub(crate) enum FormationSource {
    New(i32),
    Shared(u64),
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

/// Balance both references while holding one borrow of the formation store.
pub(crate) fn replace_formation(old: u64, source: FormationSource) -> u64 {
    crate::world::game_hooks::with_world_mut(|w| replace_in(w, old, source))
}

pub fn formation_dereference(formation: u64) {
    if formation != 0 {
        replace_formation(formation, FormationSource::Shared(0));
    }
}

/// Shared reference to the fields of live formation `formation` in `world`.
pub fn formation_fields_in(world: &crate::World, formation: u64) -> &EeFormationFields {
    &world.formations.entries.get(&formation).expect("live formation handle").fields
}

/// Mutable reference to the fields of live formation `formation` in `world`.
pub fn formation_fields_mut_in(world: &mut crate::World, formation: u64) -> &mut EeFormationFields {
    &mut world.formations.entries.get_mut(&formation).expect("live formation handle").fields
}

/// Runs `f` on the fields of the live formation `formation` (a [`formation_new`] handle).
pub fn with_formation_fields_ref<R>(formation: u64, f: impl FnOnce(&EeFormationFields) -> R) -> R {
    crate::world::game_hooks::with_world(|w| f(formation_fields_in(w, formation)))
}

/// Runs `f` mutably on the fields of the live formation `formation` (a [`formation_new`] handle).
pub fn with_formation_fields<R>(formation: u64, f: impl FnOnce(&mut EeFormationFields) -> R) -> R {
    crate::world::game_hooks::with_world_mut(|w| f(formation_fields_mut_in(w, formation)))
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

pub(crate) enum Placement<'a> {
    Group { group: u64, yaw: Option<f32> },
    Path { formation: u64, units: &'a [u64] },
}

/// Resolve the same formation and member list for both the update and placement.
fn place_at_in(w: &mut crate::World, center: Vec3, placement: Placement<'_>) -> Vec<EeFormationUnitSlot> {
    let (formation, yaw) = match placement {
        Placement::Group { group, yaw } => (crate::units::group_obj::formation_of_in(w, group), yaw),
        Placement::Path { formation, .. } => (formation, None),
    };
    let fields = formation_fields_mut_in(w, formation);
    fields.mCenter = center;
    if let Some(yaw) = yaw {
        fields.mHeading = yaw;
        let mut t = GeTransformation { m: fields.mOrientation };
        t.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
        fields.mOrientation = t.m;
    }
    match placement {
        Placement::Group { group, .. } => formation_arrange_in(w, formation, group),
        Placement::Path { units, .. } => formation_place_in(w, formation, units),
    }
}

#[cfg(not(test))]
pub(crate) fn place_at(center: Vec3, placement: Placement<'_>) -> Vec<EeFormationUnitSlot> {
    crate::world::game_hooks::with_world_mut(|w| place_at_in(w, center, placement))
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

/// Collects living complex units `(handle, location, outer_radius)` per non-nature player from `w`.
pub fn capture_sweep_units_in(w: &crate::World) -> Vec<Vec<(u64, Vec3, f32)>> {
    let mut out = Vec::new();
    for (pid, player) in w.players() {
        if pid.index() == 0 {
            continue;
        }
        let first = player.objects.mFirstUnit.raw() as u64;
        let all: Vec<(u64, Vec3, f32)> =
            std::iter::successors(w.units().get_by_handle(first), |u| u.rts.mNext.and_then(|id| w.units().get(id)))
                .filter(|u| u.unit.mHitPoints > 0)
                .filter_map(|u| u.unit.mComplexUnit.and_then(|cid| w.units().get(cid)))
                .map(|cu| {
                    let h = cu.as_handle();
                    let m = cu.physical_model.location.m;
                    let loc = [m[0][3], m[1][3], m[2][3]];
                    let r = outer_radius_in(w, h);
                    (h, loc, r)
                })
                .collect();
        out.push(all);
    }
    out
}

/// TEST ONLY: `EEFormationCaptureSweep`. With the capture on, EE-SIM calls this every few game minutes: every
/// formation type places groups of each player's newest living units (their real radii and positions), so that
/// lines and wedges, which the computer players never form, are captured too. Reads the world; changes nothing.
pub fn capture_sweep() {
    let Some((owner, per_player)) = crate::world::game_hooks::with_world(|w| {
        w.recording.active().then(|| (w.recording.clone(), capture_sweep_units_in(w)))
    }) else {
        return;
    };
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
        assert!(place_at_in(&mut w, center, Placement::Path { formation: shared, units: &[] }).is_empty());
        assert_eq!(formation_fields_in(&w, shared).mCenter, center);
        replace_in(&mut w, shared, FormationSource::Shared(0));
        assert!(w.formations.entries.is_empty());
    }

    #[test]
    fn active_group_uses_its_own_formation_and_preserves_unset_yaw() {
        let mut w = crate::World::new();
        let f = formation_new_in(&mut w, 6);
        let g = w.groups_mut().alloc(crate::world::Group { formation: f, ..Default::default() }).to_raw();
        let first = Placement::Group { group: g, yaw: Some(0.25) };
        place_at_in(&mut w, [0.0; 3], first);
        let orientation = formation_fields_in(&w, f).mOrientation;
        place_at_in(&mut w, [1.0; 3], Placement::Group { group: g, yaw: None });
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
