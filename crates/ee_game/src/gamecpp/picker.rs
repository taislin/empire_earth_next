//! The unit picker's bodies (was EEUnitPicker.cpp; game core lane round 9): its walks' host (ee_gfx pick_walk.rs's
//! questions of the units, the classes and the picker), Contains, the two pickers' lock and reference, AddUnit's entry,
//! Clear, Reset and the fog factor. Each C++ call or member is a case of EEUnitPicker.cpp's `EEPickerOp` (chained
//! from EERenderObject.cpp's `EECore9OpA`); the methods forward here. Only a game with a window runs these.

use std::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DPlane, GeRectangle, GeTransformation};
use ee_base::ts::{EeTsSection, PlatHost};
use ee_render::ge::viewport::GeViewport;
use ee_render::geval::viewport_ffi::{ee_ge_viewport_default, ee_ge_viewport_frustum_planes};
use ee_render::gfx::pick::{admits, EeGfxPickAdd, EeGfxPickQuestion, EeGfxPickUnit};
use ee_render::gfx::pick_walk::{self, EeGfxPickBoxUnit, EeGfxPickEntry, EeGfxPickFindUnit, EeGfxPickView, PickHost};
use ee_render::model_cache::set_placed_model;
use ee_sim::geom::collision::{CollisionModelId, WeakCollisionStore};
use ee_sim::geom::model_handle::ModelHandle;
use std::sync::{Mutex, MutexGuard, OnceLock};

use super::P;

/// `EEUnitPicker`'s storage.
struct PickerFields {
    viewport: GeViewport,
    entries: Box<[EeGfxPickEntry]>,
    /// Registry that issued this frame's collision IDs, bound at the first admitted entry.
    models: WeakCollisionStore,
    count: u32,
    show_hidden: i32,
    orthographic: bool,
}

/// The renderer holds this recursive section across the frame. A separate guard
/// bounds each mutable borrow of the picker within that interval.
pub(crate) fn lock_default(enter: bool) {
    static SECTION: OnceLock<EeTsSection> = OnceLock::new();
    let section = SECTION.get_or_init(|| EeTsSection::new(&PlatHost));
    if enter {
        section.enter(&PlatHost)
    } else {
        section.leave(&PlatHost)
    }
}

struct PickGuard;
impl PickGuard {
    fn acquire() -> Self {
        lock_default(true);
        Self
    }
}
impl Drop for PickGuard {
    fn drop(&mut self) {
        lock_default(false);
    }
}

/// EEUnitPicker::Contains: search the active entries from the last one.
pub fn contains(id: u32) -> bool {
    let picker = unit_picker();
    picker.entries[..picker.count as usize].iter().rev().any(|entry| entry.unit_id == id)
}

/// Picks a unit from `gUnitPicker` at screen point `at`.
pub(crate) fn pick_default_at(at: [f32; 2], prefer_resources: i32, reference: bool) -> P {
    let _world = super::WorldReadGuard::acquire();
    let _guard = PickGuard::acquire();
    let unit = find_unit(Ge2DPoint { x: at[0], y: at[1] }, prefer_resources);
    if reference && unit != 0 {
        super::unit_reference(unit);
    }
    unit
}

fn set_entry_model(slot: &mut Option<ModelHandle>, model: Option<ModelHandle>) -> CollisionModelId {
    set_placed_model(slot, model)
}

/// Release the previous frame's models and adopt the current frame's view.
pub fn reset() {
    let mut k = unit_picker();
    let n = k.count as usize;
    for e in &mut k.entries[..n] {
        e.collision_model = set_entry_model(&mut e.model, None);
    }
    k.count = 0;
    k.models = WeakCollisionStore::default();
    k.viewport = super::rast::frame_viewport();
    k.orthographic = super::orthographic();
    k.show_hidden = super::global_objects::with_pref(|p| p.mL5BC);
}

/// EEUnitPicker::AddUnit: a unit at a transformation when there is room and it is big enough on screen (ee_gfx
/// pick.rs admits): its id, and its complex unit's physical model at the transformation, or its graphic's first model
/// at its stats' scale.
pub fn add_unit(
    owner: &crate::sim_world::WorldCell,
    camera: &ee_sim::world::camera_targets::CameraTargets,
    unit: P,
    loc: &GeTransformation,
    pixel_size: f32,
) {
    let mut picker = unit_picker();
    let index = picker.count;
    let free_camera = camera.free();
    let (admitted, id, model, simple_graphic) =
        super::records::read_unit_in(owner, super::records::UnitKey::Handle(unit), |world, u| {
            let class = &world.class(u.unit.mUnitClass?)?.fields;
            let add = EeGfxPickAdd {
                count: index as u32,
                capacity: picker.entries.len() as u32,
                pixel_size,
                unit_type: class.mUnitType,
                category: class.mCategory,
                projectile: class.mIsProjectile,
                free_camera,
            };
            let model = u.unit.mComplexUnit.and_then(|id| world.units().get(id)).map(|cx| {
                let pm = &cx.physical_model;
                (pm.model, pm.built_volumes, pm.collision_model, pm.scale, pm.frame)
            });
            let admitted = admits(&add);
            if admitted && index == 0 {
                picker.models = world.collision().downgrade();
            }
            let simple_graphic = if admitted && model.is_none() {
                let graphic = ee_sim::units::uc_anim::UnitGraphic::read(world, u);
                Some((graphic.model(), graphic.scale()))
            } else {
                None
            };
            Some((admitted, u.rts.mUnitID, model, simple_graphic))
        })
        .expect("live picker unit");
    if !admitted {
        return;
    }
    let entry = &mut picker.entries[index as usize];
    entry.unit_id = id;
    if let Some((model, volumes, collision_model, scale, frame)) = model {
        let _ = set_entry_model(&mut entry.model, model);
        entry.volumes = volumes;
        entry.collision_model = collision_model;
        entry.scale = scale;
        entry.frame = frame;
        entry.location = *loc;
    } else {
        entry.frame = 0;
        let (object, scale) = simple_graphic.expect("admitted pick without a physical model");
        let model = ee_render::gfx::effect_reads::Gobj(object as usize).model(0);
        entry.collision_model = set_entry_model(&mut entry.model, model);
        entry.volumes = None;
        let scale = scale.expect("live unit stats for picker scale");
        entry.location = *loc;
        entry.scale = scale;
    }
    picker.count += 1;
}

struct Walk {
    viewport: GeViewport,
    orthographic: bool,
    ids: Vec<u32>,
}

#[derive(Clone, Copy)]
struct Candidate {
    id: ee_sim::ids::UnitId,
    owner: P,
    land_building: bool,
}

impl Candidate {
    fn carrier(self, units: &ee_sim::world::unit::Units) -> Option<P> {
        // Geometric tests and ranking happen after releasing the arena.
        // Reject a successor that reused a previous hit's address.
        let handle = units.handle_of(self.id)?;
        Some(super::records::outer_part_with_id_in(units, self.id, handle as P).0)
    }
}

impl PickHost for Walk {
    type Candidate = Candidate;
    type Picked = P;
    fn find_unit(&mut self, _: u32, id: u32) -> Option<(Self::Candidate, EeGfxPickFindUnit)> {
        let key = super::records::UnitKey::message(id)?;
        let gaia = super::records::g_player(0) as u64;
        super::records::read_unit(key, |world, u| {
            let class = &world.class(u.unit.mUnitClass.expect("picked unit class")).expect("live class").fields;
            let owner = u.rts.mPlayer.map_or(0, |id| world.player_handle(id));
            let facts = EeGfxPickUnit {
                complex: u.unit.mComplexUnit.is_some_and(|id| world.units().get(id).is_some()),
                gaia: owner == gaia,
                wall: class.mIsWall,
                hit_points: u.unit.mHitPoints,
                family: class.mFamily,
                category: class.mCategory,
                resource_type: u.unit.mResourceType,
                resource_amount: u.unit.mResourceAmount as i32,
            };
            Some((
                Candidate {
                    id: world.units().id_of_handle(u.as_handle())?,
                    owner: owner as P,
                    land_building: ee_sim::units::cls_dispatch::is_land_building(class.mCategory as usize),
                },
                EeGfxPickFindUnit { facts, tile_x: u.rts.mTileX },
            ))
        })
    }

    fn ask(&mut self, unit: Self::Candidate, question: EeGfxPickQuestion) -> bool {
        if question == EeGfxPickQuestion::LandBuilding {
            return unit.land_building;
        }
        let current = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as P;
        super::map::player_is_ally(current, unit.owner)
    }

    fn group_nonempty(&mut self) -> bool {
        let player = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
        // SAFETY: the current player's objects
        let group = super::pobj(player).mSelectedGroup;
        crate::gamecpp::sim_calls::group_len(group.raw()) != 0
    }

    fn pixel_size(&mut self, entry: &EeGfxPickEntry) -> f32 {
        if let Some(volumes) = &entry.volumes {
            return ee_render::ge::rastobj::volumes_pixel_size(
                &entry.location,
                entry.scale,
                volumes,
                &self.viewport,
                self.orthographic,
            );
        }
        let info = ee_render::gfx::effect_reads::model_info(entry.model);
        ee_render::ge::rastobj::placed_pixel_size(
            &entry.location,
            entry.scale,
            entry.frame as usize,
            &info,
            &self.viewport,
            self.orthographic,
        )
    }

    fn carrier(&mut self, unit: Self::Candidate) -> Option<P> {
        super::records::read_unit(super::records::UnitKey::Id(unit.id), |world, _| unit.carrier(world.units()))
    }

    fn box_unit(&mut self, _: u32, id: u32) -> Option<EeGfxPickBoxUnit> {
        let key = super::records::UnitKey::message(id)?;
        super::records::read_unit(key, |w, u| {
            let units = w.units();
            let uid = units.id_of_handle(u.as_handle())?;
            let (_, oid) = super::records::outer_part_with_id_in(units, uid, u.as_handle() as P);
            let outer = units.get(oid).expect("live outer unit");
            let class = &w.class(u.unit.mUnitClass.expect("picked unit class")).expect("live class").fields;
            let player = u
                .rts
                .mPlayer
                .and_then(|pid| w.player(pid))
                .map_or(std::ptr::null(), |p| std::ptr::with_exposed_provenance::<c_void>(p.as_handle() as usize));
            Some(EeGfxPickBoxUnit {
                complex: u.unit.mComplexUnit.is_some(),
                pickable: ee_sim::units::cls_dispatch::pickable(
                    class.mCategory as usize,
                    class.mUnitType,
                    class.mIsFlare,
                ),
                alive: u.unit.mHitPoints > 0,
                category: class.mCategory,
                unit_type: class.mUnitType,
                player,
                outer_id: outer.rts.mUnitID,
                outer_land_building: outer
                    .unit
                    .mUnitClass
                    .and_then(|id| w.class(id))
                    .is_some_and(|c| ee_sim::units::cls_dispatch::is_land_building(c.fields.mCategory as usize)),
            })
        })
    }

    fn push(&mut self, id: u32) {
        self.ids.push(id);
    }
}

impl PickerFields {
    fn walk(&mut self) -> (Walk, &mut [EeGfxPickEntry]) {
        (
            Walk { viewport: self.viewport, orthographic: self.orthographic, ids: Vec::new() },
            &mut self.entries[..self.count as usize],
        )
    }
}

/// EEUnitPicker::FindUnit: PickUnit's search (the picker's lock held), over the frame's view (ee_gfx pick_walk.rs).
fn find_unit(point: Ge2DPoint, prefer_resources: i32) -> P {
    let mut k = unit_picker();
    let Some(models) = k.models.upgrade() else { return 0 };
    let view = EeGfxPickView {
        viewport: k.viewport,
        orthographic: k.orthographic,
        show_hidden: k.show_hidden != 0,
        free_camera: crate::sim_world::shared().camera.free(),
        window_width: super::global_objects::with_pref(|p| p.mGameWindowWidth),
    };
    let (mut host, entries) = k.walk();
    pick_walk::find_unit(&mut host, &models, entries, &view, point, prefer_resources != 0).unwrap_or_default()
}

/// The game's unit picker (was EEGraphics.cpp's `EEUnitPicker gUnitPicker(0x600)`).
fn unit_picker() -> MutexGuard<'static, PickerFields> {
    static PICKER: OnceLock<Mutex<PickerFields>> = OnceLock::new();
    PICKER
        .get_or_init(|| {
            let mut vp = GeViewport::default();
            ee_ge_viewport_default(&mut vp);
            let empty = EeGfxPickEntry {
                location: GeTransformation::IDENTITY,
                model: None,
                volumes: None,
                collision_model: CollisionModelId::NULL,
                scale: 1.0,
                frame: 0,
                unit_id: 0,
            };
            let entries = vec![empty; 0x600].into_boxed_slice();
            Mutex::new(PickerFields {
                viewport: vp,
                entries,
                models: WeakCollisionStore::default(),
                count: 0,
                show_hidden: 0,
                orthographic: false,
            })
        })
        .lock()
        .unwrap()
}

/// EEUnitPicker::PickBox (PickUnits and PickUnitsInRectangle): under the lock, the ids of the units inside a screen
/// rectangle's frustum (`all`: every pickable unit, else `player`'s of a type).
pub fn pick_ids(rectangle: &GeRectangle, all: bool, player: *mut c_void, kind: i32) -> Vec<u32> {
    let _world = super::WorldReadGuard::acquire();
    let _guard = PickGuard::acquire();
    let mut picker = unit_picker();
    let Some(models) = picker.models.upgrade() else { return Vec::new() };
    let (mut host, entries) = picker.walk();
    if !entries.is_empty() {
        let mut planes = [Ge3DPlane::default(); 6];
        ee_ge_viewport_frustum_planes(&host.viewport, rectangle, super::orthographic(), &mut planes);
        let sides = &[planes[2], planes[3], planes[4], planes[5]];
        if all {
            pick_walk::pick_units_in_rectangle(&mut host, &models, entries, Some(sides), kind as u32);
        } else {
            pick_walk::pick_units(&mut host, &models, entries, Some(sides), player, kind as u32);
        }
    }
    host.ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_sim::world::unit::{Unit, Units};

    #[test]
    fn a_ranked_pick_cannot_follow_a_recycled_slot() {
        let mut units = Units::new();
        let (id, handle) = units.insert(Box::new(Unit::new(false)), false);
        let hit = Candidate { id, owner: 0, land_building: false };
        assert_eq!(hit.carrier(&units), Some(handle as P));
        units.remove(id).unwrap();
        let (next, _) = units.insert(Box::new(Unit::new(false)), false);
        assert_ne!(id, next);
        assert_eq!(hit.carrier(&units), None);
    }
}
