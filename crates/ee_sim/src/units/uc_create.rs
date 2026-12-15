//! Unit creation, placement, launch and death. Allocation precedes the class
//! callback. The pending list takes ownership before the caller releases its reference.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::combat::captured::FormulaTrace;
use crate::combat::launch::{launch, launch_index, EeCombatLaunchIn, EeCombatLaunchOut};
use crate::units::eu_more::UnitRecords;
use crate::units::uc_body::*;
use crate::units::uc_produce::*;
use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DPoint, GeTransformation};
use ee_base::math::um::{floor, um_arctan2};
use std::f32::consts::{FRAC_PI_2, PI};

/// Construction inputs read together. Re-read after callbacks such as UnitCreated.
#[derive(Default, Clone, Copy)]
pub struct ClassProfile {
    pub handle: u64,
    pub land_building: bool,
    pub projectile: u64,
    pub complex: i32,
    pub category: i64,
    pub family: i64,
    pub tile_size: i32,
    pub weight: i32,
    pub traffic: i32,
    pub cruise: f32,
    pub horse: bool,
    pub special_attack: bool,
    pub physics: bool,
    pub unit_type: i64,
    pub domains: u8,
    pub pitch: bool,
    pub roll: bool,
    pub goal_queues: u32,
    pub attached_effect: u64,
    pub creation_effect: u64,
    pub death_effect: u64,
}

impl ClassProfile {
    pub fn in_world(world: &crate::World, class: impl Into<super::rec::ClassRef>) -> Option<Self> {
        let record = class.into().resolve(world)?;
        Some(Self::from_class(record, world.unit_classes()))
    }
    pub(crate) fn read(class: impl Into<super::rec::ClassRef>) -> Option<Self> {
        let key = class.into();
        (super::unit_queries::UnitQueries { unit: 0, class: 0 })
            .inspect_target(|target| Self::in_world(target.world, key))
    }
    pub(super) fn from_class(record: &crate::world::UnitClass, classes: &crate::world::UnitClassTable) -> Self {
        let k = &record.fields;
        Self {
            handle: record.as_handle(),
            land_building: k.mIsLandBuildingClass,
            projectile: record.links.mProjectileClass.and_then(|id| classes.get(id)).map_or(0, |k| k.as_handle()),
            complex: k.mIsComplex,
            category: i64::from(k.mCategory),
            family: i64::from(k.mFamily),
            tile_size: k.mTileSize,
            weight: k.mWeight,
            traffic: k.mAirTrafficType,
            cruise: k.mCruiseAltitude,
            horse: k.mIsHorse,
            special_attack: k.mHasSpecialAttack,
            physics: !record.links.mPhysicsModel.is_null(),
            unit_type: i64::from(k.mUnitType),
            domains: k.mDomains,
            pitch: k.mPitchesWithTerrain,
            roll: k.mRollsWithTerrain,
            goal_queues: crate::units::cls_answers::num_goal_queues(k) as u32,
            attached_effect: record.links.mAttachedEffect.raw() as u64,
            creation_effect: record.links.mCreationEffect.raw() as u64,
            death_effect: record.links.mDeathEffect.raw() as u64,
        }
    }
    // The production and transport code reads the unsigned type field as a signed long.
    pub fn signed_type(self) -> i64 {
        i64::from(self.unit_type as i32)
    }
    fn reaches_planet(self) -> bool {
        reaches_planet(i64::from(self.domains), self.unit_type)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    Tile([i32; 2]),
    Complex { matrix: [[f32; 4]; 4], queues: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CreationEvent {
    SimpleCreated(u64),
    ComplexCreated(u64),
    Pending {
        player: u64,
        unit: u64,
        /// Some(0) queues placement from the head. None only registers the pending unit.
        place_after: Option<u64>,
    },
    ClassMedia {
        player: u64,
        buttons: bool,
    },
    UnitMedia {
        unit: u64,
        foundation: bool,
    },
    Runways {
        unit: u64,
        player: u64,
        foundation: bool,
    },
    #[cfg(test)]
    Attach {
        unit: u64,
        effect: u64,
        keep: bool,
    },
    Count {
        unlisted: Option<u64>,
    },
    Release(u64),
}

/// Publish the unlisted record before releasing the temporary creation reference.
fn count_unit(records: &mut impl UnitRecords, class: u64, unlisted: Option<u64>) {
    records.records(|world| {
        if let Some(c) = world.unit_classes_mut().by_handle_mut(class) {
            c.fields.mNumUnits += 1;
        }
        if let Some(unit) = unlisted {
            crate::units::us_fill::insert(world, unit, None);
        }
    });
}

/// Each queue owns its own holder. Publish both before any class callback.
fn add_pending(world: &mut crate::World, player: u64, unit: u64, place_after: Option<u64>) {
    let lists =
        world.player_by_handle_mut(player).and_then(|p| p.lists.as_deref_mut()).expect("live player for mLists");
    lists[crate::units::player_lists::PlayerList::Pending].push(unit);
    if let Some(id) = world.units().id_of_handle(unit) {
        world.units_mut().add_holder(id);
    }
    if let Some(creator) = place_after {
        crate::units::placement::Change::Queue(creator).apply_in(world, unit);
    }
}

#[cfg(not(test))]
impl CreationEvent {
    pub(super) fn apply(self, records: &mut impl UnitRecords, class: u64) {
        use crate::units::{
            cu_fwd_view, uc_host_fwd,
            uck_dispatch::game::{simple_unit_created, unit_created},
        };
        match self {
            Self::SimpleCreated(unit) => {
                simple_unit_created(class, unit);
            }
            Self::ComplexCreated(unit) => {
                unit_created(class, unit);
            }
            Self::Pending { player, unit, place_after } => {
                records.records(|w| add_pending(w, player, unit, place_after))
            }
            Self::ClassMedia { player, buttons } => {
                let Some((unit_type, assets)) = (crate::units::unit_queries::UnitQueries { class, unit: 0 })
                    .inspect_target(|target| {
                        let ctx = target.dispatch()?;
                        Some((ctx.class.fields.mUnitType as i32, ctx.world.shared.clone()))
                    })
                else {
                    return;
                };
                if buttons && assets.camera.free() {
                    return;
                }
                crate::units::player_rest::media_check(
                    &mut crate::units::player_rest::game::Game,
                    player,
                    unit_type,
                    buttons,
                );
            }
            Self::UnitMedia { unit, foundation } => crate::units::unit_calls::game::load_media(unit, foundation),
            Self::Runways { unit, player, foundation } => {
                if let Some(id) = uc_host_fwd::player_id(player) {
                    crate::units::cls_level_host::ee_units_lv_create_runways(
                        class,
                        unit,
                        id as i32 as i64,
                        u8::from(foundation),
                    );
                }
            }
            Self::Count { unlisted } => count_unit(records, class, unlisted),
            Self::Release(unit) => cu_fwd_view::unit_dereference(unit),
        }
    }
}

const UNIT_TYPE_PATH_POINT: i64 = 0xdf;
const UNIT_TYPE_SPACE_DOCK: i64 = 0x2d8;
const UNIT_TYPE_SPACE_TURRET: i64 = 0x302;
const UNIT_TYPE_ORBITAL_SPACE_STATION: i64 = 0x31f;
const UNIT_TYPE_AIRPORT: i64 = 0x42;
const UNIT_TYPE_SP15_CAPITAL_SHIP: u32 = 0x2da;
const UNIT_TYPE_CAPITAL_SHIP_YAMATO: u32 = 0x33c;
const UNIT_TYPE_X04_ROMAN_LEGIONNAIRE: u32 = 0x2dc;
const UNIT_TYPE_CP_ICBM: u32 = 0x2ee;
const UNIT_TYPE_ROBOTIC_FARM: u32 = 0x33a;
pub(super) const CATEGORY_BUILDING: i64 = 2;
const CATEGORY_MINING_BUILDING: i64 = 0x18;
const CATEGORY_GATE: i64 = 0x19;
const CATEGORY_FORTRESS: i64 = 0x1d;
pub(super) const CATEGORY_BOMB: i64 = 0xb;
const MOVEMENT_AIR: i64 = 1;
const ACTION_IDLE: u32 = 5000;
const ACTION_PREPARE_TO_MOVE: u32 = 8000;
/// `kWorldTileStrayDistance` (the world table's row)
#[cfg(not(test))]
#[cfg(not(test))]
pub(super) const WORLD_TILE_STRAY_DISTANCE: i64 = 78;
/// `EE_COMBAT_TAG('C', 'B', 'L', 'S')`, `EE_COMBAT_TAG('C', 'B', 'L', 'T')`
/// `EE_COMBAT_TAG('C', 'B', 'L', 'S')`: the first letter in the low byte
const TAG_CBLS: u64 = u32::from_le_bytes(*b"CBLS") as u64;
const TAG_CBLT: u64 = u32::from_le_bytes(*b"CBLT") as u64;
/// `EE_COMBAT_LAUNCH_KIND_SHOT`, `EE_COMBAT_LAUNCH_KIND_TURRET`
const LAUNCH_KIND_SHOT: i32 = crate::combat::launch::EE_COMBAT_LAUNCH_KIND_SHOT;
const LAUNCH_KIND_TURRET: i32 = crate::combat::launch::EE_COMBAT_LAUNCH_KIND_TURRET;
/// the wall pieces' yaws (`kWallRotations`)
const WALL_ROTATIONS: [f32; 4] = [0.0, PI, -FRAC_PI_2, FRAC_PI_2];
/// `3.1415927f` (the created unit's yaw)
const YAW_PI: f32 = PI;

/// Owned per launch. Nested model queries cannot overwrite an earlier transform.
#[derive(Default)]
pub struct TagChain {
    pub point: [f32; 3],
    pub transforms: Vec<[f32; 16]>,
}

impl TagChain {
    /// Apply each transform separately, from the tagged part to its root.
    pub fn offset(&self) -> ee_base::math::types::Ge3DPoint {
        let [x, y, z] = self.point;
        let local = ee_base::math::types::Ge3DPoint::new(x, y, z);
        self.transforms.iter().fold(local, |point, rows| unflatten(rows).apply_point(point))
    }
}

/// The unit utilities' Rust these bodies call (their FFI functions, as the C++ called them) and the launch chain.
pub trait UcCreateRust: UcRust {
    /// Retain the weapon points for the launch or the passenger exit. An empty list is valid.
    fn weapon_points(&mut self, unit: u64) -> (Option<usize>, FormulaTrace);
    /// Select the weapon's turret and retain its model points for the following launch.
    fn turret_part(&mut self, unit: u64) -> Option<(u32, FormulaTrace)>;
    /// `ee_units_uu_block_takes(player, unit_type, x, y, w, h, 0)`
    #[allow(clippy::too_many_arguments)]
    fn block_takes(&mut self, player: u64, unit_type: i32, x: i32, y: i32, w: i32, h: i32) -> bool;
    /// `ee_units_uu_escape_point(unit, &point)`: the point when one is found
    fn escape_point(&mut self, unit: u64) -> Option<[f32; 2]>;
    fn tag_chain(&mut self, unit: u64, index: usize) -> Option<TagChain>;
}

/// The unit and class passed to a group of related operations.
pub(crate) struct UnitContext<'h, H: UcHost + ?Sized> {
    pub(crate) h: &'h mut H,
    pub(crate) class: u64,
    pub(crate) unit: u64,
}

fn set_position(t: &mut GeTransformation, p: [f32; 3]) {
    t.m[0][3] = p[0];
    t.m[1][3] = p[1];
    t.m[2][3] = p[2];
}

fn position(t: &GeTransformation) -> [f32; 3] {
    [t.m[0][3], t.m[1][3], t.m[2][3]]
}

fn is_building_category(category: i64) -> bool {
    category == CATEGORY_BUILDING
        || category == CATEGORY_MINING_BUILDING
        || category == CATEGORY_GATE
        || category == CATEGORY_FORTRESS
}

fn reaches_planet(domains: i64, unit_type: i64) -> bool {
    domains & MOVEMENT_AIR != 0
        || unit_type == UNIT_TYPE_SPACE_DOCK
        || unit_type == UNIT_TYPE_SPACE_TURRET
        || unit_type == UNIT_TYPE_ORBITAL_SPACE_STATION
}

/// `CreateUnitAtTile`'s and `CreateUnitAtPoint`'s body: a unit of `class` for `player` at `point` (tile `x`, `y`)
/// with `heading`, grounded and levelled on `map` when one is given, queued in the player's pending units.
#[allow(clippy::too_many_arguments)]
pub fn create_at_point<H: UcHost + ?Sized>(
    h: &mut H,
    class: u64,
    player: u64,
    point: [f32; 3],
    x: i64,
    y: i64,
    map: u64,
    heading: f32,
) -> u64 {
    let kind = h.class_profile(class);
    let unit = place_pending_unit(h, (class, kind), player, point, [x, y], map, heading);
    h.created(class, CreationEvent::Release(unit));
    unit
}

/// The caller resolved this class together with its placement profile.
/// Profile reads following game callbacks still use the current class.
/// The caller must release the creator reference after the pending list takes its holder.
pub(crate) fn place_pending_unit<H: UcHost + ?Sized>(
    h: &mut H,
    (class, kind): (u64, ClassProfile),
    player: u64,
    point: [f32; 3],
    [x, y]: [i64; 2],
    map: u64,
    heading: f32,
) -> u64 {
    let unit;
    if kind.complex == 0 && kind.unit_type != UNIT_TYPE_PATH_POINT {
        unit = h.allocate_unit(class, player, Placement::Tile([x as i32, y as i32]));
        if map != 0 {
            h.created(class, CreationEvent::SimpleCreated(unit));
        }
    } else {
        let mut t = GeTransformation::IDENTITY;
        set_position(&mut t, point);
        if map != 0 {
            let mut ground = point;
            ground = h.project_ground(map, ground);
            h.ground_location(class, &mut ground);
            set_position(&mut t, ground);
            if !is_building_category(h.class_profile(class).category) {
                orient(h, class, &mut t, map, heading);
            }
        }
        let goal_count = h.class_profile(class).goal_queues;
        if map != 0 {
            let mut f = [t.m[2][3], 0.0, 0.0, 0.0];
            h.level_ground(class, map, [x as i32, y as i32], &mut f[0]);
            t.m[2][3] = f[0];
        }
        let complex = h.allocate_unit(class, player, Placement::Complex { matrix: t.m, queues: goal_count });
        unit = complex;
        if map != 0 {
            h.created(class, CreationEvent::ComplexCreated(complex));
        }
    }
    h.created(class, CreationEvent::Pending { player, unit, place_after: None });
    h.created(class, CreationEvent::Count { unlisted: None });
    unit
}

/// A unit's yaw `heading` with the terrain's pitch and roll where the class follows them; the pitch and roll
fn orient<H: UcHost + ?Sized>(h: &mut H, class: u64, t: &mut GeTransformation, map: u64, heading: f32) -> (f32, f32) {
    let mut pitch = 0.0f32;
    let mut roll = 0.0f32;
    t.set_orientation(RotationOrder::Ypr, heading, 0.0, 0.0);
    let kind = h.class_profile(class);
    if kind.pitch {
        pitch = h.terrain_tilt(map, t, crate::terrain::ground::SlopeAxis::Pitch);
    }
    if kind.roll {
        roll = h.terrain_tilt(map, t, crate::terrain::ground::SlopeAxis::Roll);
    }
    t.set_orientation(RotationOrder::Ypr, heading, pitch, roll);
    (pitch, roll)
}

/// The tail both creations share: the media, the pending entry, the world entry, an airport's runways and the
/// attached effect (`keep` its keeps-unit argument)
#[allow(clippy::too_many_arguments)]
fn add_created<H: UcHost + ?Sized>(
    h: &mut H,
    class: u64,
    player: u64,
    unit: u64,
    complex: u64,
    foundation: bool,
    creator: u64,
    keep: bool,
) {
    if !foundation {
        h.created(class, CreationEvent::ClassMedia { player, buttons: false });
    }
    h.created(class, CreationEvent::UnitMedia { unit, foundation });
    h.created(class, CreationEvent::Pending { player, unit, place_after: Some(creator) });
    if h.class_profile(class).unit_type == UNIT_TYPE_AIRPORT {
        h.created(class, CreationEvent::Runways { unit: complex, player, foundation });
    }
    let (provider, profile) = h.attachment_profile(class);
    if profile.attached_effect != 0 {
        h.attach_effect(unit, provider, profile.attached_effect, keep);
    }
}

/// The buttons a mobile unit's class preloads
fn check_buttons<H: UcHost + ?Sized>(h: &mut H, class: u64, placement: &PlacementWorld) {
    if !placement.land_building {
        h.created(class, CreationEvent::ClassMedia { player: placement.player, buttons: true });
    }
}

/// `BaseCreateUnitAt(transformation, player, foundation, creator)`: a unit of the class at a transformation for a
/// player, added to the world (an airport gets its runways).
pub fn base_create_unit_at<H: UcHost + ?Sized>(
    h: &mut H,
    class: u64,
    transformation: [[f32; 4]; 4],
    player_id: i64,
    foundation: bool,
    creator: u64,
) -> u64 {
    let mut t = GeTransformation { m: transformation };
    let mut complex = 0u64;
    let placement = h.placement_world(class, player_id as usize);
    let player = placement.player;
    check_buttons(h, class, &placement);
    let unit;
    let kind = h.class_profile(class);
    if kind.complex != 1 && kind.unit_type != UNIT_TYPE_PATH_POINT {
        let x = floor(t.m[0][3]);
        let y = floor(t.m[1][3]);
        unit = h.allocate_unit(class, player, Placement::Tile([x, y]));
        h.created(class, CreationEvent::SimpleCreated(unit));
    } else {
        let id = h.class_profile(class).goal_queues;
        let x = floor(t.m[0][3]);
        let y = floor(t.m[1][3]);
        let map = placement.map();
        let mut f = [t.m[2][3], 0.0, 0.0, 0.0];
        h.level_ground(class, map, [x, y], &mut f[0]);
        t.m[2][3] = f[0];
        complex = h.allocate_unit(class, player, Placement::Complex { matrix: t.m, queues: id });
        unit = complex;
        h.created(class, CreationEvent::ComplexCreated(complex));
        if h.class_profile(class).reaches_planet() {
            h.set_land_planet(complex);
        }
    }
    add_created(h, class, player, unit, complex, foundation, creator, true);
    h.created(class, CreationEvent::Count { unlisted: None });
    h.created(class, CreationEvent::Release(unit));
    unit
}

/// `BaseCreateUnit(x, y, player, foundation, creator)`: a unit of the class at a tile for a player (yaw pi), added
/// to the world (an airport gets its runways).
pub fn base_create_unit<H: UcHost + ?Sized>(
    h: &mut H,
    class: u64,
    x: i64,
    y: i64,
    player_id: i64,
    foundation: bool,
    creator: u64,
) -> u64 {
    let placement = h.placement_world(class, player_id as usize);
    let player = placement.player;
    let map = placement.map();
    let mut point = [x as i32 as f32, y as i32 as f32, 0.0f32];
    let mut complex = 0u64;
    if x != -10000 && y != -10000 {
        point[0] += 0.5;
        point[1] += 0.5;
    }
    check_buttons(h, class, &placement);
    let unit;
    let kind = h.class_profile(class);
    if kind.complex == 0 && kind.unit_type != UNIT_TYPE_PATH_POINT {
        unit = h.allocate_unit(class, player, Placement::Tile([x as i32, y as i32]));
        h.created(class, CreationEvent::SimpleCreated(unit));
    } else {
        let mut t = GeTransformation::IDENTITY;
        let mut ground = point;
        let world_map = placement.map();
        ground = h.project_ground(world_map, ground);
        set_position(&mut t, ground);
        let mut pitch = 0.0f32;
        let mut roll = 0.0f32;
        if !is_building_category(h.class_profile(class).category) {
            (pitch, roll) = orient(h, class, &mut t, map, YAW_PI);
        }
        let goal_count = h.class_profile(class).goal_queues;
        let mut f = [t.m[2][3], 0.0, 0.0, 0.0];
        let world_map = placement.map();
        h.level_ground(class, world_map, [x as i32, y as i32], &mut f[0]);
        t.m[2][3] = f[0];
        complex = h.allocate_unit(class, player, Placement::Complex { matrix: t.m, queues: goal_count });
        unit = complex;
        h.created(class, CreationEvent::ComplexCreated(complex));
        if h.class_profile(class).reaches_planet() {
            h.set_land_planet(complex);
        }
        h.edit_unit(complex, UnitEdit::Orientation(ee_base::math::types::GeOrientation { yaw: YAW_PI, pitch, roll }));
    }
    add_created(h, class, player, unit, complex, foundation, creator, false);
    h.created(class, CreationEvent::Count { unlisted: Some(unit) });
    h.created(class, CreationEvent::Release(unit));
    unit
}

/// `ReplantFarm(unit, player)`: the player's farms planted on the free plots of the 3x3 grid around the unit, each
/// with one hit point (a wall farm's pieces turned to their places).
pub fn replant_farm<H: UcCreateRust + ?Sized>(h: &mut H, unit: u64, player: u64) {
    let farm_type = h.farm_type(player);
    let (farm_class, farm) = h.class_by_type(farm_type);
    let [center_x, center_y] = h.tile_coords(unit).map(i64::from);
    let size = i64::from(farm.tile_size);
    let Some(player_id) = h.farm_owner(player, farm_class) else { return };
    let offset: i64 = match size {
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 10,
        _ => 0,
    };
    let left = center_x.wrapping_sub(offset) as i32 as i64;
    let mut x = left;
    let mut y = (offset + center_y) as i32 as i64;
    let mut row = 0i64;
    while row < 9 {
        for column in 0..3i64 {
            if (x != center_x || y != center_y)
                && h.block_takes(player, farm_type as i32, x as i32, y as i32, size as i32, size as i32)
            {
                let wall = h.spawn_on_tile(farm_class, None, [x as i32, y as i32], player_id as i32);
                h.set_unit_hit_points(wall, 1);
                h.move_unit_to(wall, [x as i32, y as i32]);
                if farm_type == UNIT_TYPE_ROBOTIC_FARM {
                    let (piece, corner) = crate::units::ucb_release::wall_piece_part(row + column);
                    if corner {
                        let complex = h.complex_handle(wall);
                        h.play_animation(complex, 0xb);
                    }
                    let mut t = GeTransformation::IDENTITY;
                    let complex = h.complex_handle(wall);
                    h.read_transform(complex, &mut t.m);
                    t.set_orientation(RotationOrder::Ypr, WALL_ROTATIONS[piece as usize], 0.0, 0.0);
                    let complex = h.complex_handle(wall);
                    h.edit_unit(complex, UnitEdit::Transform(t.m));
                }
            }
            x += size;
        }
        y -= size;
        x = left;
        row += 3;
    }
}

pub struct RemainsSite {
    pub class: u64,
    pub transform: GeTransformation,
    pub tile: [i32; 2],
    pub size: i32,
    pub human: bool,
}

/// Placement can replace records. Each spawn consults its current
/// source unit, class and owner before the next placement runs.
impl super::rec::ClassUnit<'_> {
    pub(super) fn spawn(self) -> Option<DeathSpawn> {
        let class = self.world.class(self.class.links.mDeathSpawnClass?)?.as_handle();
        let owner = self
            .unit
            .and_then(|u| crate::world::view::UnitView::from_world_handle(self.world, u.as_handle()))
            .and_then(|u| u.player_in(self.world))
            .map(|p| p.id());
        let origin = self.unit.map(|u| u.complex.mContainer.and_then(|id| self.world.units().get(id)).unwrap_or(u));
        let position = origin.map_or([0.; 3], |u| {
            let m = &u.physical_model.location.m;
            [m[0][3], m[1][3], m[2][3]]
        });
        let tile = origin.map_or([0; 2], |u| [u.rts.mTileX, u.rts.mTileY]);
        Some(DeathSpawn { class, owner, position, tile })
    }

    pub(super) fn remains(self) -> Option<RemainsSite> {
        use crate::units::player_kind::EeUnitsPlayerKindTag;
        let class = self.world.class(self.class.links.mRemainsClass?)?.as_handle();
        let owner = self
            .unit
            .and_then(|u| u.rts.mPlayer)
            .and_then(|id| self.world.player_by_handle(self.world.player_handle(id)));
        Some(RemainsSite {
            class,
            transform: self
                .unit
                .map_or(GeTransformation::IDENTITY, |u| GeTransformation { m: u.physical_model.location.m }),
            tile: self.unit.map_or([0; 2], |u| [u.rts.mTileX, u.rts.mTileY]),
            size: self.class.fields.mTileSize,
            human: owner.is_some_and(|p| p.kind.mKind == EeUnitsPlayerKindTag::Human),
        })
    }

    #[cfg(not(test))]
    pub(super) fn immediate(self) -> Option<(u64, i32, [i32; 2])> {
        let unit = self.unit?;
        let class = self.world.class(self.class.links.mDeathClass?)?.as_handle();
        self.world.map()?.tile_at_pos(unit.rts.mTile?)?;
        let owner = crate::world::WorldView::from_world(self.world)?.player(0)?.id() as i32;
        Some((class, owner, [unit.rts.mTileX, unit.rts.mTileY]))
    }
}

/// `CreateRemainsUnit(unit)`: the class's remains unit for the dead unit's player at a free spot near where it died.
pub fn create_remains_unit<H: UcRust + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let Some(RemainsSite { class: remains, transform: mut t, tile, size, human }) = h.remains_site(class, unit) else {
        return;
    };
    let p = FindPlacement {
        point: position(&t),
        unit: 0,
        class: remains,
        x: tile[0] as u32,
        y: tile[1] as u32,
        size,
        rings: 1,
        flags: [!human, false, false, false],
        target: unit,
    };
    if !h.find_placement(&p, &mut t.m) {
        return;
    }
    if t.m[2][3] <= 0.0 || t.m[2][3].is_nan() {
        t.m[2][3] = 0.3;
    }
    let id = h.unit_player_id(unit) as i32;
    h.spawn_at(remains, None, t.m, id);
}

fn flatten(t: &GeTransformation) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for (r, row) in t.m.iter().enumerate() {
        out[r * 4..r * 4 + 4].copy_from_slice(row);
    }
    out
}

fn unflatten(rows: &[f32; 16]) -> GeTransformation {
    let mut t = GeTransformation::IDENTITY;
    for (r, row) in t.m.iter_mut().enumerate() {
        row.copy_from_slice(&rows[r * 4..r * 4 + 4]);
    }
    t
}

/// Both launch paths install the effect before setting the launcher and attack goal.
fn arm_shot<H: UcHost + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    shot: u64,
    shot_class: u64,
    target: u64,
    location: [f32; 3],
) {
    let (provider, profile) = h.attachment_profile(class);
    if profile.creation_effect != 0 {
        h.attach_effect(shot, provider, profile.creation_effect, false);
    }
    let complex = h.complex_handle(shot);
    h.edit_unit(complex, UnitEdit::Launcher(class));
    h.set_projectile_owner(complex, unit);
    let goal = if target != 0 {
        let complex = h.complex_handle(shot);
        h.new_attack_goal(complex, target)
    } else {
        h.ground_attack(location)
    };
    let complex = h.complex_handle(shot);
    h.assign_unit_goal(complex, goal);
    let velocity = h.unit_velocity(unit);
    let complex = h.complex_handle(shot);
    h.edit_unit(complex, UnitEdit::Velocity(velocity));
    let here = h.physical_position(unit);
    let complex = h.complex_handle(shot);
    h.edit_unit(complex, UnitEdit::Height(here[2]));
    h.launch_projectile(shot_class, complex, location);
}

/// Launch and capture the same owned chain, from the local tag to its parents.
fn chained_launch<H: UcCreateRust + ?Sized>(
    h: &mut H,
    unit: u64,
    input: &mut EeCombatLaunchIn,
    index: i32,
    tag: u64,
    trace: FormulaTrace,
) -> EeCombatLaunchOut {
    let chain = if let Some(tag) = usize::try_from(index).ok().and_then(|index| h.tag_chain(unit, index)) {
        input.point = tag.point;
        tag.transforms
    } else {
        Vec::new()
    };
    input.chain = chain.len() as i32;
    let out = launch(input, &chain);
    h.capture_formula(
        trace,
        crate::combat::captured::UnitCapture::Launch { tag: tag as u32, input, chain: &chain, output: &out },
    );
    out
}

/// The source's class supplies the unit type. The launcher, which may be
/// another class, supplies the projectile and the building and special flags.
pub struct Shot {
    pub projectile: u64,
    pub unit_type: u32,
    pub special: bool,
    pub has_special: bool,
    pub building: bool,
    pub bomb: bool,
    pub tag: u32,
    pub location: GeTransformation,
    pub scale: f32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SpecialShot {
    Ordinary,
    Special,
    Flaming { class: u64, player: i32 },
}

impl super::step::UnitStep<'_> {
    pub(super) fn shot(self, class: u64) -> Shot {
        let unit = self.key.and_then(|id| self.world.units().get(id));
        let launcher = self.world.unit_classes().by_handle(class);
        let projectile = launcher.and_then(|c| self.world.class(c.links.mProjectileClass?));
        let stats = unit.and_then(|u| self.world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)));
        Shot {
            projectile: projectile.map_or(0, |c| c.as_handle()),
            unit_type: unit.and_then(|u| self.world.class(u.unit.mUnitClass?)).map_or(0, |c| c.fields.mUnitType),
            special: unit.is_some_and(|u| u.complex.mIsSpecialAttack),
            has_special: launcher.is_some_and(|c| c.fields.mHasSpecialAttack),
            building: launcher.is_some_and(|c| i64::from(c.fields.mCategory) == CATEGORY_BUILDING),
            bomb: projectile.is_some_and(|c| i64::from(c.fields.mCategory) == CATEGORY_BOMB),
            tag: unit.map_or(0, |u| u.complex.mWeaponTagPoint),
            location: unit.map_or(GeTransformation::IDENTITY, |u| u.physical_model.location),
            scale: stats.map_or(0., |s| s.fields.mScale),
        }
    }

    /// Re-check after tag projection and combat capture, before spawning.
    pub(super) fn special_shot(self, flaming: bool) -> SpecialShot {
        let Some(id) = self.key else { return SpecialShot::Ordinary };
        if !self.world.units().get(id).is_some_and(|u| u.complex.mIsSpecialAttack) {
            return SpecialShot::Ordinary;
        }
        if !flaming {
            return SpecialShot::Special;
        }
        let power = crate::tech_consts::EECivPowerID::kCivPowerFlamingArrows as i32;
        let ty = self.world.tech().civ.power(power).map_or(0, |p| p.mUnitType);
        let class = self.world.unit_classes().handle_at(ty as usize).unwrap_or(0);
        let player = crate::world::view::UnitView::from_world_id(self.world, id)
            .and_then(|u| u.player_in(self.world))
            .map_or(0, |p| p.id() as i32);
        SpecialShot::Flaming { class, player }
    }
}

/// `LaunchShot(unit, target, location, cargo)`: a projectile (or the carried cargo) launched from the unit's weapon
/// tag point toward the target or ground point (the launch, its tile and the special attack's choices ee_combat's).
pub fn launch_shot<H: UcCreateRust + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    target: u64,
    location: [f32; 3],
    cargo: u64,
) {
    let mut input = EeCombatLaunchIn::default();
    let mut created = 0u64;
    let (points, trace) = h.weapon_points(unit);
    let shot = h.shot(class, unit);
    let mut shot_class = shot.projectile;
    input.kind = LAUNCH_KIND_SHOT;
    input.special = i32::from(shot.special);
    input.has_special = i32::from(shot.has_special);
    input.capital =
        i32::from(shot.unit_type == UNIT_TYPE_SP15_CAPITAL_SHIP || shot.unit_type == UNIT_TYPE_CAPITAL_SHIP_YAMATO);
    input.legionnaire = i32::from(shot.unit_type == UNIT_TYPE_X04_ROMAN_LEGIONNAIRE);
    input.point_count = points.unwrap_or_default() as i32;
    input.weapon_index = shot.tag as i32;
    input.building = i32::from(shot.building);
    input.turn = i32::from(!shot.bomb);
    input.location = flatten(&shot.location);
    input.scale = shot.scale;
    input.target = location;
    let index = launch_index(&input);
    let out = chained_launch(h, unit, &mut input, index, TAG_CBLS, trace);
    let t = unflatten(&out.launch);
    let mut x = i64::from(out.tile[0]);
    let mut y = i64::from(out.tile[1]);
    if h.tile_at([x as i32, y as i32]) == 0 {
        [x, y] = h.closest_launch_tile(position(&t)).map(i64::from);
    }
    let special = h.special_shot(unit, out.flaming != 0);
    if special != SpecialShot::Ordinary {
        if let SpecialShot::Flaming { class, player } = special {
            shot_class = class;
            created = h.spawn_on_tile(shot_class, Some(unit), [x as i32, y as i32], player);
        }
        if !h.can_attack_target(unit, target) {
            h.start_unit_action(unit, ACTION_IDLE);
        }
        h.edit_unit(unit, UnitEdit::SpecialAttack(false));
    }
    if cargo != 0 {
        created = cargo;
        shot_class = h.class_of_unit(cargo);
        h.move_unit_to(cargo, [x as i32, y as i32]);
    }
    if created == 0 {
        let projectile = h.projectile_class(class);
        let id = h.unit_player_id(unit) as i32;
        created = h.spawn_on_tile(projectile, Some(unit), [x as i32, y as i32], id);
        shot_class = h.projectile_class(class);
    }
    if h.paratrooper_bomber(unit) {
        let complex = h.complex_handle(created);
        h.transfer_passengers(unit, complex);
    }
    let complex = h.complex_handle(created);
    h.edit_unit(complex, UnitEdit::Transform(t.m));
    arm_shot(h, class, unit, created, shot_class, target, location);
}

/// `LaunchFromTurret(unit, target, location)`: the class's projectile fired from the unit's turret weapon point
/// (ee_combat's launch_from_turret); without a turret part, a plain `LaunchShot`.
pub fn launch_from_turret<H: UcCreateRust + ?Sized>(h: &mut H, class: u64, unit: u64, target: u64, location: [f32; 3]) {
    let mut input = EeCombatLaunchIn::default();
    let index = h.weapon_tag(unit);
    let Some((part, trace)) = h.turret_part(unit) else {
        launch_shot(h, class, unit, target, location, 0);
        return;
    };
    input.kind = LAUNCH_KIND_TURRET;
    let mut here = GeTransformation::IDENTITY;
    h.read_transform(unit, &mut here.m);
    input.location = flatten(&here);
    input.scale = h.unit_stats_scale(unit);
    input.yaw = h.turret_yaw(unit, part as usize);
    let out = chained_launch(h, unit, &mut input, index as i32, TAG_CBLT, trace);
    let t = unflatten(&out.launch);
    let projectile = h.projectile_class(class);
    let id = h.unit_player_id(unit) as i32;
    let shot = h.spawn_at(projectile, Some(unit), t.m, id);
    let projectile = h.projectile_class(class);
    arm_shot(h, class, unit, shot, projectile, target, location);
}

/// `UnitDied(unit)`: the death class spawned, the death effect and sound (not for ICBMs), the dying animation (not
/// for walls); the unit uncommandable, its path dropped.
pub fn unit_died<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    h.place_death_class(class, unit);
    if h.unit_type_id(unit) != UNIT_TYPE_CP_ICBM {
        let (provider, profile) = h.attachment_profile(class);
        if profile.death_effect != 0 {
            h.attach_effect(unit, provider, profile.death_effect, false);
        }
        let cue = h.death_sound(unit);
        let sound = cue.handle;
        if sound != 0 {
            let params = h.sound_parameters(UnitSound { class, unit, sound });
            h.play_death_sound(cue, params);
        }
    }
    h.edit_unit(unit, UnitEdit::PhysicsAction(2));
    if !h.unit_is_wall(unit) {
        h.play_animation(unit, 4);
    }
    h.edit_unit(unit, UnitEdit::DisableCommands);
    h.drop_unit_path(unit);
}

/// `FindSafeLocation(unit)`: a computer player's unit sent to an escape point, when one is found.
pub fn find_safe_location<H: UcCreateRust + ?Sized>(h: &mut H, unit: u64) {
    if !h.computer_controlled(unit) {
        return;
    }
    let Some(point) = h.escape_point(unit) else {
        return;
    };
    h.drop_unit_path(unit);
    let goal = h.new_location_2d(point);
    h.assign_unit_goal(unit, goal);
    h.start_unit_action(unit, ACTION_PREPARE_TO_MOVE);
    h.unit_action_changed(unit);
}

/// `MoveToTileCentre(unit)`: a goalless unit sent to the centre of its tile; with a goal, faced to the centre and
/// placed there (short of it by the stray distance).
pub fn move_to_tile_centre<H: UcHost + ?Sized>(h: &mut H, unit: u64) {
    if h.current_goal(unit) == 0 {
        h.edit_unit(unit, UnitEdit::PhysicsAction(0));
        h.drop_unit_path(unit);
        let [x, y] = h.tile_coords(unit).map(|v| v as f32 + 0.5);
        let z = if h.unit_can_fly(unit) { h.flight_height(unit) } else { h.unit_ground_height(unit) };
        let goal = h.new_location([x, y, z]);
        h.assign_unit_goal(unit, goal);
    } else {
        let [tx, ty] = h.tile_coords(unit).map(|v| v as f32 + 0.5);
        let here = h.physical_position(unit);
        let target = [tx, ty, here[2]];
        let current = here;
        let dx = target[0] - current[0];
        let heading = um_arctan2(-dx, target[1] - current[1]);
        let mut t = GeTransformation::IDENTITY;
        set_position(&mut t, target);
        t.set_orientation(RotationOrder::Ypr, heading, 0.0, 0.0);
        h.edit_unit(
            unit,
            UnitEdit::Orientation(ee_base::math::types::GeOrientation { yaw: heading, pitch: 0.0, roll: 0.0 }),
        );
        let depth = 1.0f32 - h.stray_distance();
        let p = t.apply_point(Ge3DPoint { x: 0.0, y: depth, z: 0.0 });
        set_position(&mut t, [p.x, p.y, p.z]);
        h.update_unit_tile(unit, &t.m);
    }
}

/// `BaseUnitCreated(unit)`: full hit points, ammunition, behaviour, heal timer, standing still and idle.
pub fn base_unit_created<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    h.edit_unit(unit, UnitEdit::HealDelayFrom(class));
    h.restore_health(unit);
    h.edit_unit(unit, UnitEdit::RememberMaxHitPoints);
    h.edit_unit(unit, UnitEdit::Velocity(0.));
    h.edit_unit(unit, UnitEdit::LoadoutFrom(class));
    h.start_unit_action(unit, ACTION_IDLE);
    h.class_action_changed(class, unit);
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::uc_body::game::Game;

    impl UcCreateRust for Game {
        fn weapon_points(&mut self, unit: u64) -> (Option<usize>, FormulaTrace) {
            let model = crate::units::host_fwd::unit_model_state(unit);
            let part = model.assets.graphics.part(model.handle, model.animation, crate::geom::graphic::Tags::Weapon);
            self.tags = part.points;
            (part.tag_count.map(|_| self.tags.len()), FormulaTrace::for_session(&model.assets))
        }
        fn turret_part(&mut self, unit: u64) -> Option<(u32, FormulaTrace)> {
            let model = crate::units::host_fwd::unit_model_state(unit);
            let part = model.assets.graphics.part(
                model.handle,
                model.animation,
                crate::geom::graphic::Tags::WeaponWithTurrets,
            );
            let turret = part.turret_for(model.weapon_tag);
            self.tags = part.points;
            turret.map(|p| (p, FormulaTrace::for_session(&model.assets)))
        }
        fn block_takes(&mut self, player: u64, unit_type: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
            crate::units::uu_ffi::ee_units_uu_block_takes(player, unit_type, x, y, w, h, 0) != 0
        }
        fn escape_point(&mut self, unit: u64) -> Option<[f32; 2]> {
            let mut point = [0.0f32; 2];
            crate::units::uu_ffi::escape_point(unit, &mut point).then_some(point)
        }
        fn tag_chain(&mut self, unit: u64, index: usize) -> Option<TagChain> {
            // Both launch paths selected the weapon mounts before computing
            // their index. Use the same list for the launch as for the count.
            let tag = *self.tags.get(index)?;
            let model = crate::units::host_fwd::unit_model_state(unit);
            Some(model.assets.models.tag_chain(tag, model.frame))
        }
    }

    pub fn replant(unit: u64, player: u64) {
        replant_farm(&mut Game::default(), unit, player);
    }
}

#[cfg(test)]
#[path = "uc_create_tests.rs"]
mod tests;
