//! Unit-class queries and updates shared by creation, movement and combat.
//! Each read is scoped so path, audio and combat callbacks can re-enter the simulation.

use crate::combat::captured::FormulaTrace;
use crate::combat::EeCombatElevationIn;
use crate::ids::ClassId;
use crate::units::uc_body::*;
use crate::units::uc_create::*;
use ee_base::math::types::GeTransformation;
use ee_base::math::um::lrintf;

/// A selectable unit class in the localized order used by the scenario editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScenarioUnitType {
    pub unit_type: i32,
    pub domains: u8,
}

#[derive(Clone, Copy)]
struct ScenarioClass {
    name: i32,
    category: u32,
    selectable: Option<ScenarioUnitType>,
}

/// The editor needs slot order for object filters, registered type order for favorites,
/// and all names (including unselectable classes) for technology labels.
pub struct ScenarioUnitCatalog {
    slots: Vec<Option<ScenarioClass>>,
    registered: Vec<ClassId>,
}

impl ScenarioUnitCatalog {
    /// Own the class facts before localization or other callbacks may reenter the game.
    pub fn snapshot(table: &crate::world::UnitClassTable) -> Self {
        let mut slots = vec![None; table.len()];
        for (id, class) in table.iter() {
            let f = &class.fields;
            slots[id.index()] = Some(ScenarioClass {
                name: f.mNameStringID,
                category: f.mCategory,
                selectable: f
                    .mIsScenarioSelectable
                    .then_some(ScenarioUnitType { unit_type: f.mUnitType as i32, domains: f.mDomains }),
            });
        }
        ScenarioUnitCatalog { slots, registered: table.sorted_types().to_vec() }
    }

    pub fn class_name(&self, slot: i32) -> Option<i32> {
        self.slots.get(usize::try_from(slot).ok()?)?.map(|c| c.name)
    }

    pub fn favorites(&self) -> Vec<ScenarioUnitType> {
        self.registered.iter().filter_map(|id| self.slots.get(id.index())?.as_ref()?.selectable).collect()
    }

    /// Class zero means "any class" even when the table has no slot zero.
    pub fn objects(&self) -> Vec<(ClassId, Option<i32>)> {
        const PROJECTILE: u32 = 9;
        const MISSILE: u32 = 0xc;
        let mut entries = vec![(ClassId::new(0), self.class_name(0))];
        for (index, slot) in self.slots.iter().enumerate().skip(1) {
            let Some(class) = slot else { continue };
            if class.selectable.is_some() && !matches!(class.category, PROJECTILE | MISSILE) {
                entries.push((ClassId::new(index as u16), Some(class.name)));
            }
        }
        entries
    }
}

const GOAL_ATTACK_UNIT: u8 = crate::unit_ids::EEUnitGoalKind::kGoalAttackUnit as u8;
const GOAL_GATHER: u8 = crate::unit_ids::EEUnitGoalKind::kGoalGather as u8;
const GOAL_EXPLORE: u8 = crate::unit_ids::EEUnitGoalKind::kGoalExplore as u8;
const GOAL_CAST_CALAMITY: u8 = crate::unit_ids::EEUnitGoalKind::kGoalCastCalamity as u8;
const GOAL_HEAL_UNIT: u8 = crate::unit_ids::EEUnitGoalKind::kGoalHealUnit as u8;
const TERRAIN_DEEP_WATER: i32 = 1;
const TERRAIN_CLIFF: i32 = 9;
const TERRAIN_SPACE: i32 = 12;
/// `kWorldHighGroundHeight`, `kWorldLowGroundHeight`, `kWorldHighGroundAttackFactor`, `kWorldLowGroundAttackFactor`
/// (the world table's rows, ee/EEWorldConstants.h)
pub const WORLD_ELEVATION_ROWS: [i64; 4] = [53, 54, 55, 56];

/// Snapshot geometry while the attacker, target and classes share a world
/// borrow. Rule and constant lookups happen only after releasing that borrow.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct ElevationSite {
    category: u32,
    target_category: u32,
    launcher: (u32, f32),
    own_z: f32,
    target_z: f32,
    high_bonus: f32,
}

impl ElevationSite {
    fn read(world: &crate::World, class: crate::units::rec::ClassRef, unit: u64, target: u64) -> Self {
        let own = crate::units::rec::unit_in(world, unit);
        let other = crate::units::rec::unit_in(world, target);
        let category = |id| world.class(id).map_or(0, |c| c.fields.mCategory);
        Self {
            category: class.resolve(world).map_or(0, |c| c.fields.mCategory),
            target_category: other.and_then(|u| u.unit.mUnitClass).map_or(0, category),
            launcher: own.map_or((0, 0.), |u| (u.complex.mLauncherClass.map_or(0, category), u.complex.mHeight)),
            own_z: own.map_or(0., |u| u.physical_model.location.m[2][3]),
            target_z: other.map_or(0., |u| u.physical_model.location.m[2][3]),
            high_bonus: crate::world::UnitView::from_world_handle(world, unit)
                .and_then(|u| u.player_in(world))
                .map_or(0., |p| p.player().saved.mHighGroundBonus),
        }
    }
}

/// The source can be missing, but even the fallback path still draws from the session.
pub struct VolcanoSite {
    pub site: Option<([f32; 2], [f32; 3])>,
    pub random: std::sync::Arc<ee_base::random::RandomStream>,
}

/// The Rust these bodies call (as the C++ called it).
pub trait UcRestRust {
    fn drop_point(&mut self, unit: u64) -> [f32; 3];
    fn goal_destination(&mut self, goal: u64, unit: u64) -> [f32; 3];
    fn priest_destination(&mut self, unit: u64, point: &mut [f32; 3]);
    fn landing_point(&mut self, unit: u64, point: &mut [f32; 3]);
    fn priest_height(&mut self, objects: (u64, u64), point: [f32; 3]) -> f32;
    fn elevation_site(
        &mut self,
        class: crate::units::rec::ClassRef,
        unit: u64,
        target: u64,
    ) -> (ElevationSite, FormulaTrace);
    fn elevation_launcher(&mut self, unit: u64, category: u32) -> bool;
    fn elevation_applies(&mut self, category: u32, target: u32) -> bool;
    fn elevation_value(&mut self, row: i64) -> f32;
    fn capture_elevation(&mut self, trace: FormulaTrace, input: &EeCombatElevationIn) -> f32;
    fn sound_height(&mut self, unit: u64) -> f32;
    fn sound_source(&mut self, unit: u64) -> (u64, std::sync::Arc<crate::units::audio::Sounds>);
    fn sample_volume(&mut self, catalog: &crate::units::audio::Sounds, sound: u64) -> f32 {
        catalog.volume(sound)
    }
    fn spatial_sound(&mut self, volume: f32, point: [f32; 3]) -> [f32; 3];
    fn doppler_pitch(&mut self, unit: u64, volume: f32, pitch: &mut f32);

    fn sight_range(&mut self, unit: u64) -> f32;
    fn gathering_storage(&mut self, goal: u64) -> u64;
    fn accessible_storage(&mut self, storage: u64, unit: u64) -> bool;
    fn healing_candidate(&mut self, unit: u64, other: u64) -> bool;
    fn target_reachable(&mut self, unit: u64, other: u64) -> bool;
    fn target_continent(&mut self, target: u64) -> u64;
    fn tile_continent(&mut self, xy: [i32; 2]) -> u64;
    fn land_continent(&mut self, continent: u64) -> bool;
    fn facing_point(&mut self, objects: (u64, u64), xy: [f32; 2], tolerance: bool) -> bool;

    fn volcano_site(&mut self, unit: u64) -> VolcanoSite;
    fn missing_volcano(&mut self);
    fn erupt_at(&mut self, unit: u64, point: [f32; 3]);
    fn volcano_draw(&mut self, stream: &ee_base::random::RandomStream) -> f32 {
        stream.generate()
    }
    fn volcano_tile_height(&mut self, tile: [i32; 2]) -> Option<f32>;

    /// Replace one media slot, releasing or loading the object as needed.
    fn set_upgrade_media(
        &mut self,
        upgrade: crate::ids::StatsHandle,
        slot: crate::units::upgrade_media::MediaSlot,
        value: u64,
    );

    /// `ee_units_mv_path_toward(unit, from, to, snap)` (`PathToward`'s one call)
    fn path_toward(&mut self, unit: u64, from: [f32; 3], to: [f32; 3], snap: bool);
    /// `ee_units_uu_aim_point(unit, target, out)` (its UUTL note is the original call's)
    fn aim_point(&mut self, unit: u64, target: [f32; 3]) -> [f32; 3];
    /// `ee_units_uu_units_near(center, radius, units)`: the units
    fn units_near(&mut self, center: [f32; 3], radius: f32) -> Vec<u64>;
    /// `ee_units_uu_block_ring(corners, x, y, w, h, tiles, append, 1)`
    fn block_ring(&mut self, corners: i32, ring: [i32; 4], tiles: &mut Vec<[i32; 2]>, append: bool);
    /// `class->GetSurroundingTiles(unit, tiles, 1, false)` into a fresh list: the tiles (units round 21: was three
    /// statements on the C++'s `sUcTiles9`)
    fn surrounding_tiles(&mut self, class: u64, unit: u64) -> Vec<[i32; 2]>;
}

fn location<H: UcHost + ?Sized>(s: &mut UnitContext<'_, H>, unit: u64) -> GeTransformation {
    let mut t = GeTransformation::IDENTITY;
    s.h.read_transform(unit, &mut t.m);
    t
}

fn position_of(t: &GeTransformation) -> [f32; 3] {
    [t.m[0][3], t.m[1][3], t.m[2][3]]
}

/// `EEHelicopterPriestPathToGoal(class, unit)`: a path toward the goal's point (an attack's aim point, a cast's
/// priest destination, a heal's location; cruise altitude over an exploration), at its landing point.
pub fn helicopter_priest_path<H: UcHost + UcRestRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut s = UnitContext { h: &mut *h, class, unit };
    let position = position_of(&location(&mut s, unit));
    let goal = s.h.current_goal(s.unit);
    let mut target = [0.0f32; 3];
    let kind = s.h.goal_type(goal);
    if kind == GOAL_ATTACK_UNIT {
        let enemy = s.h.drop_point(unit);
        target = h.aim_point(unit, enemy);
    } else if kind == GOAL_CAST_CALAMITY {
        target = s.h.goal_destination(goal, unit);
        s.h.priest_destination(unit, &mut target);
    } else if kind == GOAL_HEAL_UNIT {
        s.h.read_goal_location(goal, &mut target);
    } else {
        target = s.h.goal_destination(goal, unit);
    }
    if h.goal_type(goal) == GOAL_EXPLORE {
        target[2] = h.class_profile(class).cruise;
    }
    h.landing_point(unit, &mut target);
    h.path_toward(unit, position, target, false);
}

/// `HelicopterPriestUnitCreated(unit)`: a new helicopter priest at its height over its point.
pub fn helicopter_priest_created<H: UcHost + UcRestRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut t = location(&mut UnitContext { h: &mut *h, class, unit }, unit);
    base_unit_created(&mut *h, class, unit);
    let z = h.priest_height((class, unit), position_of(&t));
    t.m[2][3] = z;
    h.apply_transform(unit, &t.m);
    h.edit_unit(unit, UnitEdit::Height(z));
}

/// Search within five lines of sight, trying reachable gather storage before the unit itself.
/// The caller supplies the search with its borrowed exclusion list.
pub fn find_next_resource<H: UcHost + UcRestRust + ?Sized>(
    h: &mut H,
    _class: u64,
    unit: u64,
    mut search: impl FnMut(u64, i32) -> u64,
) -> u64 {
    let goal = h.current_goal(unit);
    let range = lrintf(h.sight_range(unit) * 5.);
    if goal != 0 && h.goal_type(goal) == GOAL_GATHER {
        let storage = h.gathering_storage(goal);
        if storage != 0 && h.accessible_storage(storage, unit) {
            let found = search(storage, range);
            if found != 0 {
                return found;
            }
        }
    }
    search(unit, range)
}

/// `GetElevationFactor(unit, target)`: the attack's high or low ground factor (the rules' attacker, launcher and
/// target categories; the launcher's height for a launched shot).
pub fn elevation_factor<H: UcHost + UcRestRust + ?Sized>(h: &mut H, class: u64, unit: u64, target: u64) -> f32 {
    let (site, trace) = h.elevation_site(class.into(), unit, target);
    let (category, own_z) =
        if h.elevation_launcher(unit, site.category) { site.launcher } else { (site.category, site.own_z) };
    let mut input = EeCombatElevationIn {
        applies: i32::from(h.elevation_applies(category, site.target_category) && target != 0),
        ..Default::default()
    };
    if input.applies != 0 {
        input.own_z = own_z;
        input.target_z = site.target_z;
        input.high_height = h.elevation_value(WORLD_ELEVATION_ROWS[0]);
        input.low_height = h.elevation_value(WORLD_ELEVATION_ROWS[1]);
        input.high_bonus = site.high_bonus;
        input.high_factor = h.elevation_value(WORLD_ELEVATION_ROWS[2]);
        input.low_factor = h.elevation_value(WORLD_ELEVATION_ROWS[3]);
    }
    h.capture_elevation(trace, &input)
}

/// The sound parameters' outs (`float* outVolume, float* outPan, float* outPitch`)
pub struct SoundOuts<'a> {
    pub volume: &'a mut f32,
    pub pan: &'a mut f32,
    pub pitch: &'a mut f32,
}

/// Complex units use model coordinates. Simple units use the corner of their tile.
pub fn base_sound<H: UcHost + UcRestRust + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    sound: u64,
    outs: &mut SoundOuts<'_>,
) {
    let (owner, catalog) = h.sound_source(unit);
    let point = if owner != 0 {
        position_of(&location(&mut UnitContext { h, class, unit: 0 }, owner))
    } else {
        let [x, y] = h.tile_coords(unit);
        [x as f32, y as f32, h.sound_height(unit)]
    };
    let volume = if sound != 0 { h.sample_volume(&catalog, sound) } else { 1.0 };
    [*outs.volume, *outs.pan, *outs.pitch] = h.spatial_sound(volume, point);
}

pub fn land_priest_sound<H: UcHost + UcRestRust + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    sound: u64,
    outs: &mut SoundOuts<'_>,
) {
    base_sound(h, class, unit, sound, outs);
    let owner = h.complex_handle(unit);
    if owner != 0 && !h.seen_by_current(owner) {
        *outs.volume = 0.;
    }
}

pub fn moving_sound<H: UcHost + UcRestRust + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    sound: u64,
    outs: &mut SoundOuts<'_>,
) {
    base_sound(h, class, unit, sound, outs);
    h.doppler_pitch(unit, *outs.volume, outs.pitch);
}

pub fn helicopter_priest_sound<H: UcHost + UcRestRust + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    sound: u64,
    outs: &mut SoundOuts<'_>,
) {
    moving_sound(h, class, unit, sound, outs);
    if h.has_tile_node(unit) {
        let owner = h.complex_handle(unit);
        if !h.seen_by_current(owner) {
            *outs.volume = 0.;
        }
    }
}

/// `EEComplexUnit::UpdateOrbitals()`: each orbital's update.
pub fn update_orbitals<H: UcHost + ?Sized>(h: &mut H, unit: u64) {
    h.edit_unit(unit, UnitEdit::AdvanceOrbitals);
}

/// `BaseAddToTile(unit)` (`add`) / `BaseRemoveFromTile(unit)`: the unit on (off) its tile's list.
pub fn base_tile<H: UcHost + crate::units::ucg_ground::UcgRust + ?Sized>(h: &mut H, unit: u64, add: bool) {
    let tile = h.unit_tile(unit);
    if tile != 0 {
        h.tile_membership(tile, unit, add);
    }
}

/// Releasing a class empties its slot and drops the owned links. Keep the
/// slot count and the unpublished classes for the next load.
fn release_classes(table: &mut crate::world::UnitClassTable) {
    for index in 0..table.len() {
        table.set_slot(crate::ids::ClassId::new(index as u16), 0);
    }
}

/// Resolve the current class from the unit in this lifecycle transaction.
/// A missing unit or empty class slot leaves the counters unchanged.
pub(crate) fn unit_removed(world: &mut crate::World, unit: u64, now: impl FnOnce() -> i32) {
    let Some(id) = world.units().get_by_handle(unit).and_then(|u| u.unit.mUnitClass) else { return };
    let Some(class) = world.class_mut(id) else { return };
    class.fields.mNumUnits -= 1;
    if class.fields.mNumUnits == 0 {
        class.fields.mLastUnitGoneTime = now();
    }
}

/// `EEComplexUnit::GetInverseMaxVelocity()`: the active group's, or the unit's stats'.
pub(super) fn inverse_max_velocity(world: &crate::World, unit: &crate::world::Unit) -> f32 {
    use crate::units::cu_records::{FloatField, RecordQuery};
    unit.complex
        .mActiveGroup
        .and_then(|id| world.groups().get(id))
        .filter(|g| g.fields.mMovesTogether)
        .map_or_else(|| FloatField::InverseMaxVelocity.resolve(world, unit.as_handle()), |g| g.fields.mInverseSpeed)
}

/// Toggle the high bit under the same borrow as the timer read.
pub fn set_camouflaged<H: UcHost + ?Sized>(h: &mut H, unit: u64, value: bool) {
    h.edit_unit(unit, UnitEdit::Camouflaged(value));
}

/// `EruptVolcano(unit)`: an attack on a random point of the volcano calamity's around the unit (statements of the
/// buildings' host).
pub fn erupt_volcano<H: UcHost + UcRestRust + ?Sized>(h: &mut H, class: u64, unit: u64) -> bool {
    use ee_base::math::um::{floor, um_cos};
    let s = UnitContext { h, class, unit };
    let VolcanoSite { site, random } = s.h.volcano_site(unit);
    let ([min, max], center) = site.unwrap_or_else(|| {
        s.h.missing_volcano();
        ([0.; 2], s.h.world_position(unit))
    });
    // Each rejected tile consumes both draws, in the same order as GetRandomLocation.
    let point = loop {
        let angle = s.h.volcano_draw(&random) * std::f32::consts::TAU - std::f32::consts::PI;
        let fraction = s.h.volcano_draw(&random);
        let distance = (1.0 - fraction) * min + fraction * max;
        let x = um_cos(angle) * distance + center[0];
        let y = um_cos(std::f32::consts::FRAC_PI_2 - angle) * distance + center[1];
        if let Some(z) = s.h.volcano_tile_height([floor(x), floor(y)]) {
            break [x, y, z];
        }
    };
    s.h.erupt_at(unit, point);
    true
}

/// `GetLastLinked(unit)`: the last of the unit's linked parts.
pub fn last_linked<H: UcHost + ?Sized>(h: &mut H, mut unit: u64) -> u64 {
    loop {
        let next = h.next_part(unit);
        if next == 0 {
            return unit;
        }
        unit = next;
    }
}

/// `GetFourthPart(gate)`: the part before the last linked one's previous (`GetLastLinkedCarrier`'s).
pub fn fourth_part<H: UcHost + ?Sized>(h: &mut H, gate: u64) -> u64 {
    let last = last_linked(&mut *h, gate);
    let carrier = h.previous_part(last);
    if carrier != 0 {
        h.previous_part(carrier)
    } else {
        0
    }
}

/// `GetSecondPart(gate)`: the part before the fourth.
pub fn second_part<H: UcHost + ?Sized>(h: &mut H, gate: u64) -> u64 {
    let fourth = fourth_part(&mut *h, gate);
    if fourth != 0 {
        h.previous_part(fourth)
    } else {
        0
    }
}

/// `EEGetFirstPart(unit)`: the first of the unit's parts.
pub fn first_part<H: UcHost + ?Sized>(h: &mut H, mut unit: u64) -> u64 {
    loop {
        let previous = h.previous_part(unit);
        if previous == 0 {
            return unit;
        }
        unit = previous;
    }
}

/// Search from the end of the nearby-unit list. A zero range uses the healer's sight.
pub fn find_target_near<H: UcHost + UcRestRust + ?Sized>(h: &mut H, unit: u64, range: f32) -> Option<u64> {
    let range = if range == 0.0 { h.sight_range(unit) } else { range };
    let position = h.world_position(unit);
    h.units_near(position, range)
        .into_iter()
        .rev()
        .find(|&candidate| h.healing_candidate(unit, candidate) && h.target_reachable(unit, candidate))
}

/// `GetContainerContinent(unit, target)`: the continent of the last surrounding tile (asked from the end) that is
/// land, no cliff, and the target's continent when there is a target; else the first tile's.
pub fn container_continent<H: UcHost + UcRestRust + ?Sized>(h: &mut H, class: u64, unit: u64, target: u64) -> u64 {
    let target_continent = if target != 0 { h.target_continent(target) } else { 0 };
    let mut continent = 0;
    for xy in h.surrounding_tiles(class, unit).into_iter().rev() {
        continent = h.tile_continent(xy);
        let tile = h.tile_at(xy);
        if continent != 0
            && tile != 0
            && h.land_continent(continent)
            && h.ground_type(tile) != TERRAIN_CLIFF
            && (target_continent == 0 || continent == target_continent)
        {
            break;
        }
    }
    continent
}

/// `EEComplexUnit::DistanceSquared3D(point)`: the squared distance from the unit's point.
pub fn distance_3d<H: UcHost + ?Sized>(h: &mut H, unit: u64, point: [f32; 3]) -> f32 {
    let p = position_of(&location(&mut UnitContext { h, class: 0, unit }, unit));
    let dz = p[2] - point[2];
    let dy = p[1] - point[1];
    let dx = p[0] - point[0];
    dx * dx + dy * dy + dz * dz
}

/// `EEIsTileFree(unit, x, y)`: a map tile that is no cliff, deep water or space, and not on the map's edge.
pub fn tile_free<H: UcHost + ?Sized>(h: &mut H, x: u32, y: u32) -> bool {
    let xy = [x as i32, y as i32];
    let tile = h.tile_at(xy);
    tile != 0
        && !matches!(h.ground_type(tile), TERRAIN_CLIFF | TERRAIN_DEEP_WATER | TERRAIN_SPACE)
        && !h.on_map_edge(xy)
}

/// FacesPoint toward the target, using the tile centre for a simple unit.
pub fn faces_target<H: UcHost + UcRestRust + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    target: u64,
    tolerance: bool,
) -> bool {
    let mut s = UnitContext { h, class, unit };
    let owner = s.h.complex_handle(target);
    let mut f = [0.0f32; 4];
    if owner != 0 {
        let p = position_of(&location(&mut s, owner));
        f[0] = p[0];
        f[1] = p[1];
    } else {
        let [x, y] = s.h.tile_coords(target);
        f[0] = x as f32 + 0.5;
        f[1] = y as f32 + 0.5;
    }
    s.h.facing_point((class, unit), [f[0], f[1]], tolerance)
}

/// `BaseGetSurroundingTiles(unit, tiles, corners, append)`: the ring around the class's footprint at the unit's
/// tile (the list emptied first unless appending).
pub fn base_surrounding<H: UcHost + UcRestRust + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    tiles: &mut Vec<[i32; 2]>,
    corners: i32,
    append: bool,
) {
    if !append {
        tiles.clear();
    }
    let [x, y] = h.tile_coords(unit);
    let size = h.class_profile(class).tile_size;
    h.block_ring(corners, [x, y, size, size], tiles, append);
}

fn initial_media(
    u: &mut crate::world::UnitClassUpgrade,
    base: &crate::world::UnitClass,
) -> [(crate::units::upgrade_media::MediaSlot, usize); 7] {
    use crate::units::upgrade_media::MediaSlot;
    let links = &base.links;
    u.links.mButton = links.mButton;
    [
        (MediaSlot::Model, links.mModel.raw()),
        (MediaSlot::AcknowledgeFirst, links.mAcknowledgeSounds[0].raw()),
        (MediaSlot::AcknowledgeSecond, links.mAcknowledgeSounds[1].raw()),
        (MediaSlot::Creation, links.mCreationSound.raw()),
        (MediaSlot::Death, links.mDeathSound.raw()),
        (MediaSlot::SelectionFirst, links.mSelectionSounds[0].raw()),
        (MediaSlot::SelectionSecond, links.mSelectionSounds[1].raw()),
    ]
}

fn reset_stats(
    u: &mut crate::world::UnitClassUpgrade,
    base: &crate::world::UnitClass,
    projectile: Option<&crate::world::UnitClass>,
) {
    let class = &base.fields;
    crate::units::improve::ee_units_upgrade_set_range(
        &mut u.fields,
        class,
        projectile.map(|p| &p.fields),
        class.mRange,
    );
    crate::units::stats::init(&mut u.fields, class);
    crate::units::improvement::reapply(&mut crate::units::improvement::Record {
        upgrade: u,
        classes: (Some(base), projectile),
        file: (),
    });
    crate::units::stats::init_finish(&mut u.fields, class);
}

/// A new upgrade is private until registration. Its load counts are zero,
/// so setting media just copies links and cannot call a loader. Existing
/// upgrades, in contrast, must refresh each slot through the host.
pub(super) fn create_upgrade(world: &mut crate::World, id: ClassId) -> u64 {
    let Some(base) = world.class(id) else { return 0 };
    let mut upgrade = crate::world::UnitClassUpgrade::new(Some(id));
    for (slot, value) in initial_media(&mut upgrade, base) {
        upgrade.links.set_media_slot(slot, value as u64);
    }
    let projectile = base.links.mProjectileClass.and_then(|id| world.class(id));
    reset_stats(&mut upgrade, base, projectile);
    world.register_upgrade(upgrade)
}

use super::player::PlayerMutation;
use super::selection::{UpgradeCursor, UpgradeValues};

fn upgrade_values(upgrade: &crate::world::UnitClassUpgrade, base: Option<&crate::world::UnitClass>) -> UpgradeValues {
    let f = &upgrade.fields;
    let unit_type = base.map_or(0, |c| c.fields.mUnitType as i32 as i64);
    UpgradeValues { flight: f.mFlightTime, hit_points: f.mMaxHitPoints, kind: f.mAreaEffectTemplates[0], unit_type }
}

struct PrepareUpgrade<'a> {
    player: u64,
    cursor: &'a mut UpgradeCursor,
}
struct PreparedUpgrade {
    before: UpgradeValues,
    handle: crate::ids::StatsHandle,
    media: Option<[(super::upgrade_media::MediaSlot, usize); 7]>,
}

impl PlayerMutation for PrepareUpgrade<'_> {
    type Output = Option<PreparedUpgrade>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let slots = world.player_by_handle(self.player)?.objects.upgrades.as_slice();
        let handle = self.cursor.advance(world.unit_classes().len(), slots)?;
        let Some((u, classes)) = world.upgrade_and_class_table_mut(handle.raw_u64()) else {
            return Some(PreparedUpgrade { before: UpgradeValues::default(), handle, media: None });
        };
        let base = u.class_id().and_then(|id| classes.get(id));
        let before = upgrade_values(u, base);
        let media = base.map(|class| initial_media(u, class));
        Some(PreparedUpgrade { before, handle, media })
    }
}

struct FinishUpgrade(crate::ids::StatsHandle);
impl PlayerMutation for FinishUpgrade {
    type Output = UpgradeValues;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let Some((u, classes)) = world.upgrade_and_class_table_mut(self.0.raw_u64()) else {
            return UpgradeValues::default();
        };
        let (base, projectile) = u.linked_classes(classes);
        if let Some(base) = base {
            reset_stats(u, base, projectile);
        }
        upgrade_values(u, base)
    }
}

/// Capture the old statistics before swapping media. The swaps can reenter the
/// simulation, so resolve both links again before applying the new statistics.
pub(crate) fn refresh_upgrade<H: UcHost + UcRestRust + ?Sized>(
    h: &mut H,
    player: u64,
    cursor: &mut UpgradeCursor,
) -> Option<(UpgradeValues, UpgradeValues)> {
    let PreparedUpgrade { before, handle, media } = PrepareUpgrade { player, cursor }.apply()?;
    let Some(media) = media else { return Some((before, before)) };
    for (slot, value) in media {
        h.set_upgrade_media(handle, slot, value as u64);
    }
    Some((before, FinishUpgrade(handle).apply()))
}

#[cfg(not(test))]
pub mod game {
    use super::*;

    use crate::units::uc_body::game::Game;

    /// Give the body the caller's tile buffer, preserving append order across nested calls.
    pub(crate) fn collect_surrounding(objects: (u64, u64), corners: i64, append: bool, tiles: &mut Vec<[i32; 2]>) {
        let mut host = Game::default();
        base_surrounding(&mut host, objects.0, objects.1, tiles, corners as i32, append);
    }

    #[derive(Clone, Copy)]
    struct SoundSource;
    impl crate::units::cu_records::RecordQuery for SoundSource {
        type Value = (u64, std::sync::Arc<crate::units::audio::Sounds>);
        fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
            let owner = crate::units::rec::UnitKey::ComplexOf(unit).resolve(world).map_or(0, |(_, u)| u.as_handle());
            (owner, world.shared.sounds.clone())
        }
    }

    impl UcRestRust for Game {
        fn drop_point(&mut self, unit: u64) -> [f32; 3] {
            let mut at = [0.; 3];
            crate::combat::cg_query::ee_units_cgq_find_drop_location(unit, 0, &mut at);
            at
        }
        fn goal_destination(&mut self, goal: u64, unit: u64) -> [f32; 3] {
            let mut io = crate::units::rust_goal::EeUnitsGoalIo::default();
            crate::units::goal_obj::invoke_io(
                goal,
                crate::units::rust_goal::GoalAction::Destination,
                (unit, 0),
                &mut io,
            );
            [io.f[0], io.f[1], io.f[2]]
        }
        fn priest_destination(&mut self, unit: u64, point: &mut [f32; 3]) {
            crate::units::uu_body::game::priest_destination(unit, point);
        }
        fn landing_point(&mut self, unit: u64, point: &mut [f32; 3]) {
            crate::units::landing::ee_units_find_landing_point(unit, point);
        }
        fn priest_height(&mut self, (class, unit): (u64, u64), [x, y, z]: [f32; 3]) -> f32 {
            crate::units::ucn_noted::ee_units_ucn_height_at(class, unit, x, y, z)
        }
        fn elevation_site(
            &mut self,
            class: crate::units::rec::ClassRef,
            unit: u64,
            target: u64,
        ) -> (ElevationSite, FormulaTrace) {
            crate::units::player_units::UnitQuery::Unit(unit)
                .read(|world, handle| {
                    (ElevationSite::read(world, class, handle, target), FormulaTrace::for_session(&world.shared))
                })
                .unwrap_or_default()
        }
        fn elevation_launcher(&mut self, _: u64, category: u32) -> bool {
            crate::tech::civ::rules().combat.elevation_launchers.contains(&(category as i32))
        }
        fn elevation_applies(&mut self, category: u32, target: u32) -> bool {
            let combat = &crate::tech::civ::rules().combat;
            combat.elevation_attackers.contains(&(category as i32))
                && combat.elevation_targets.contains(&(target as i32))
        }
        fn elevation_value(&mut self, row: i64) -> f32 {
            crate::units::host_fwd::world_float(row as u32)
        }
        fn capture_elevation(&mut self, trace: FormulaTrace, input: &EeCombatElevationIn) -> f32 {
            trace.elevation(input)
        }
        fn sound_height(&mut self, unit: u64) -> f32 {
            crate::world::RecordRead::scope(|t| Some(crate::units::rec::unit_view(t, unit)?.tile()?.height()))
                .unwrap_or_default()
        }
        fn sound_source(&mut self, unit: u64) -> (u64, std::sync::Arc<crate::units::audio::Sounds>) {
            use crate::units::cu_records::RecordQuery;
            SoundSource.live(unit)
        }
        fn spatial_sound(&mut self, volume: f32, point: [f32; 3]) -> [f32; 3] {
            crate::units::uu_ffi::compute_sound(volume, point)
        }
        fn doppler_pitch(&mut self, unit: u64, volume: f32, pitch: &mut f32) {
            crate::units::uu_ffi::doppler_pitch(unit, volume, pitch, true);
        }

        fn sight_range(&mut self, unit: u64) -> f32 {
            crate::world::RecordRead::scope(|t| {
                let u = crate::units::rec::unit_view(t, unit)?;
                Some(u.stats()?.upgrade().fields.mLineOfSight + u.sight())
            })
            .unwrap_or_default()
        }
        fn gathering_storage(&mut self, goal: u64) -> u64 {
            crate::units::goal_obj::invoke(goal, crate::units::rust_goal::GoalAction::GatherFields, (0, 0)) as u64
        }
        fn accessible_storage(&mut self, storage: u64, unit: u64) -> bool {
            crate::astar::cm_inline::can_get_to_unit(storage, unit)
        }
        fn healing_candidate(&mut self, unit: u64, other: u64) -> bool {
            crate::units::uu_fill::game::ee_units_lf_can_heal(unit, other) != 0
        }
        fn target_reachable(&mut self, unit: u64, other: u64) -> bool {
            crate::units::cu_small::reach(&mut crate::units::cu_body::game::Game::default(), unit, other, false)
        }
        fn target_continent(&mut self, target: u64) -> u64 {
            crate::units::host_fwd::cm().unit_continent_at(target)
        }
        fn tile_continent(&mut self, [x, y]: [i32; 2]) -> u64 {
            use crate::units::uu::UuHost;
            crate::units::uu_host::Game.continent_at(x, y)
        }
        fn land_continent(&mut self, continent: u64) -> bool {
            crate::astar::objects::with_continent(continent, |c| c.category).unwrap_or(0)
                == crate::game_ids::EEAIContinentCategory::kContinentCategoryLand as u8
        }
        fn facing_point(&mut self, (class, unit): (u64, u64), [x, y]: [f32; 2], tolerance: bool) -> bool {
            crate::units::ucn_noted::faces_point(self.capture, class, unit, x, y, tolerance)
        }

        fn missing_volcano(&mut self) {
            ee_base::error::verify(
                "EEUnitClass.cpp",
                261,
                "EECalamityManager::Instance()->FindCalamityClass(keectVolcano, theVolcanoClass)",
            );
        }
        fn erupt_at(&mut self, unit: u64, point: [f32; 3]) {
            crate::units::uc_host_fwd::erupt_at(unit, point);
        }

        fn volcano_site(&mut self, unit: u64) -> VolcanoSite {
            use crate::tech::{calamity_class::ClassKey, calamity_update::kind};
            let query = crate::units::unit_queries::UnitQueries { unit, class: 0 };
            query.inspect_target(|target| {
                let shared = &target.world.shared;
                let site = target.view().and_then(|view| {
                    let class = shared.environment.calamities.class(ClassKey::Index(kind::VOLCANO as u32))?;
                    Some((class.radii, super::super::unit_geom::position(&view)))
                });
                VolcanoSite { site, random: shared.random.clone() }
            })
        }
        fn volcano_tile_height(&mut self, [x, y]: [i32; 2]) -> Option<f32> {
            crate::units::rec::MapSource::Active(0)
                .read(|_, m| m.tile(i64::from(x as u32), i64::from(y as u32)).map(|t| t.height()))
                .flatten()
        }

        fn set_upgrade_media(
            &mut self,
            upgrade: crate::ids::StatsHandle,
            slot: crate::units::upgrade_media::MediaSlot,
            value: u64,
        ) {
            crate::units::upgrade_media::game::set_slot(upgrade, slot, value);
        }

        fn path_toward(&mut self, unit: u64, from: [f32; 3], to: [f32; 3], snap: bool) {
            crate::units::cls_move_host::ee_units_mv_path_toward(
                unit,
                from[0],
                from[1],
                from[2],
                to[0],
                to[1],
                to[2],
                u8::from(snap),
            );
        }
        fn aim_point(&mut self, unit: u64, target: [f32; 3]) -> [f32; 3] {
            crate::units::uu_ffi::aim_point(unit, target)
        }
        fn units_near(&mut self, center: [f32; 3], radius: f32) -> Vec<u64> {
            crate::units::uu_ffi::units_near(center, radius)
        }
        fn surrounding_tiles(&mut self, class: u64, unit: u64) -> Vec<[i32; 2]> {
            crate::units::uu_host::surrounding_tiles_of(class, unit, 1)
        }
        fn block_ring(&mut self, corners: i32, ring: [i32; 4], tiles: &mut Vec<[i32; 2]>, append: bool) {
            crate::units::uu_ffi::block_ring(None, corners, ring[0], ring[1], ring[2], ring[3], tiles, append, true);
        }
    }

    pub(crate) fn erupt_volcano(class: u64, unit: u64) -> bool {
        super::erupt_volcano(&mut Game::default(), class, unit)
    }
    pub fn distance_3d(unit: u64, point: [f32; 3]) -> f32 {
        super::distance_3d(&mut Game::default(), unit, point)
    }
    pub fn last_linked(unit: u64) -> u64 {
        super::last_linked(&mut Game::default(), unit)
    }
    pub fn second_part(gate: u64) -> u64 {
        super::second_part(&mut Game::default(), gate)
    }
    pub fn fourth_part(gate: u64) -> u64 {
        super::fourth_part(&mut Game::default(), gate)
    }
    /// Clear pooled unit references and scripts before retiring class media.
    pub fn release_unit_database(world: &mut crate::World) {
        world.units_mut().clear_pooled_holders();
        crate::units::script::delete_all(&mut world.scripts);
        super::release_classes(world.unit_classes_mut());
    }
}

#[cfg(test)]
#[path = "uc_rest_tests.rs"]
pub(crate) mod tests;
