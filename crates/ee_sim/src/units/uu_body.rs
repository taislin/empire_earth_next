//! Unit conversion, replacement, movement, combat searches and production.
//! Queries return owned values so changes to units and scripted callbacks
//! can run without retaining an arena borrow.

use crate::units::upgrade_media::Request as MediaRequest;
use crate::units::uu_note::Note;
use crate::world::unit_class_fields::{GraphicEffectHandle, GraphicObjectHandle};

// ---- the original's constants
const UNIT_TYPE_SETTLEMENT: i64 = 0x2b;
const UNIT_TYPE_TOWN_CENTER: i64 = 0x23;
const UNIT_TYPE_ARCH03_SIMPLE_BOWMAN_FLAMING: i64 = 0x2d6;
const UNIT_TYPE_ARCH05_COMPOSITE_BOW_FLAMING: i64 = 0x2d9;
const UNIT_TYPE_ARCH06_LONG_BOW_FLAMING: i64 = 0x2dd;
const UNIT_TYPE_ARCH03_SIMPLE_BOWMAN: i64 = 0xa;
const UNIT_TYPE_ARCH05_COMPOSITE_BOW: i64 = 0xf;
const UNIT_TYPE_ARCH06_LONG_BOW: i64 = 0x11;
const UNIT_TYPE_INF04_SHORT_SWORD_CRUSADER: i64 = 0x2e6;
const UNIT_TYPE_INF06_LONG_SWORD_CRUSADER: i64 = 0x2e7;
const UNIT_TYPE_CAV04_BRONZE_SPEAR_CAVALRY_CRUSADER: i64 = 0x2e8;
const UNIT_TYPE_CAV06_KNIGHT_CRUSADER: i64 = 0x2e9;
const UNIT_TYPE_INF04_SHORT_SWORD: i64 = 0x16;
const UNIT_TYPE_INF06_LONG_SWORD: i64 = 0x17;
const UNIT_TYPE_CAV04_BRONZE_SPEAR_CAVALRY: i64 = 0x89;
const UNIT_TYPE_CAV06_KNIGHT: i64 = 0x8b;
const UNIT_TYPE_EMISSARY: i64 = 0x2d4;
const UNIT_TYPE_PRIEST: i64 = 1;
const UNIT_TYPE_PATH_POINT: i64 = 0xdf;
const UNIT_TYPE_WALL_SPACE: i64 = 0x2fe;
const UNIT_TYPE_GATE_PALISADES: i64 = 0x311;
const UNIT_TYPE_ROBOTIC_FARM: i64 = 0x33a;
const UNIT_TYPE_SPACE_FALLOW_FARM: i64 = 0x33b;
const UNIT_TYPE_AIRPORT: i64 = 0x42;
const UNIT_TYPE_FOUNDATION6X6: i64 = 0x168;
const UNIT_TYPE_FOUNDATION_AIRPORT: i64 = 0x2cd;
const UNIT_TYPE_FARM: i64 = 0x2a;
const UNIT_TYPE_GRANARY: i64 = 0x34;
const UNIT_TYPE_GRANARY_IMPROVED: i64 = 0x2ba;
const CIV_POWER_FLAMING_ARROWS: i64 = 0x26;
const CIV_POWER_CRUSADERS: i64 = 0x29;
const CIV_POWER_EMISSARIES: i64 = 0x2b;
const CIV_POWER_ADAPTATION: i64 = 0x39;
const CATEGORY_GATE: i64 = 0x19;
const CATEGORY_AIRPLANE: i64 = 3;
const CATEGORY_PLANET_SPACESHIP: i64 = 0x22;
const CATEGORY_BUILDING: i64 = 2;
const CATEGORY_BUILDING19: i64 = 0x13;
const CATEGORY_MINING_BUILDING: i64 = 0x18;
const CATEGORY_FORTRESS: i64 = 0x1d;
const CATEGORY_BUILDING_PRIEST: i64 = 0x1e;
const ACTION_IDLE: i64 = 5000;
const ACTION_CIRCLE: i64 = 1008;
const ACTION_CHECK_RANGE: i64 = 2013;
const ACTION_MOVE_TO_RESOURCE: i64 = 8008;
const ACTION_MOVE_TO_REPAIR_SITE: i64 = 8017;

#[cfg(not(test))]
const MOVEMENT_AIR: i64 = 1;
const TECH_WALL_SPACE: i64 = 15013;
const TECH_GATE_SPACE: i64 = 15014;
/// `kTechNone` (PlayEffect's none)
#[cfg(not(test))]
const TECH_NONE: i64 = 100000;
/// the anti-air ammunition (`mAmmoType` 0x3c): its searches walk the unit list
const AMMO_ANTI_AIR: i64 = 0x3c;
/// the foundation upgrades of the sizes 1, 2 and 3-4 (`mUnitClassUpgrades[0x136 / 0x132 / 0x133]`)
const FOUNDATION_1: i64 = 0x136;
const FOUNDATION_2: i64 = 0x132;
const FOUNDATION_3: i64 = 0x133;

/// Operations requiring game-owned lobby rules or local input.
pub enum UnitAction {
    Grant { player: u64, upgrade: u32 },
    Replant { unit_id: u32 },
}

pub(super) fn influence_rect(
    [bottom, left, right, top]: [i32; 4],
    size: i32,
) -> Option<crate::cp::influence::EeCpRect> {
    (size > 0).then(|| crate::cp::influence::EeCpRect {
        left: left / size,
        top: top / size,
        right: right / size,
        bottom: bottom / size,
    })
}

fn split_upgrade(upgrade: u32) -> (u32, u32) {
    (upgrade >> 16, upgrade & 0xffff)
}

/// Replace the first placeholder only, preserving the localized string's bytes.
fn adaptation_message(format: &[u8], name: &[u8]) -> Vec<u8> {
    let Some(pos) = format.windows(2).position(|w| w == b"%s") else { return format.to_vec() };
    [&format[..pos], name, &format[pos + 2..]].concat()
}

#[derive(Debug, PartialEq)]
pub(super) enum WallState {
    GateCommand(i32),
    Animation(i32),
}

/// Read the old unit's state only after its successor has been initialized.
pub(super) fn wall_state(
    w: &crate::World,
    u: &crate::world::Unit,
    class: &crate::world::UnitClass,
) -> Option<WallState> {
    let old = u.unit.mComplexUnit.and_then(|id| w.units().get(id));
    if i64::from(class.fields.mCategory) == CATEGORY_GATE {
        let command = old.and_then(|u| u.complex.mCommand);
        let action = crate::units::script::action_kind_in(&w.scripts, crate::ids::ActionHandle::opt_u64(command));
        Some(WallState::GateCommand(action.unwrap_or(0) as i32))
    } else if class.fields.mIsWall {
        Some(WallState::Animation(old.map_or(0, |u| u.complex.mAnimation as i32)))
    } else {
        None
    }
}

impl super::step::UnitStep<'_> {
    /// Clear the converted building's queue before examining the original
    /// wall. Animation and action callbacks run after releasing this world.
    fn conversion_state(self, old: u64, class: u64) -> Option<WallState> {
        if let Some(unit) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) {
            unit.complex.mBuildQueue.clear();
        }
        let source = self.world.units().get_by_handle(old)?;
        wall_state(self.world, source, self.world.unit_classes().by_handle(class)?)
    }
}

/// Copy the stream together with the source purchases. The caller draws
/// only after power resolution, outside the world borrow.
pub struct AdaptationSource {
    purchases: Purchases,
    power_count: u32,
    category: u32,
    random: std::sync::Arc<ee_base::random::RandomStream>,
}

/// Copy the purchased list once, then resolve its powers outside the world borrow.
#[derive(Default, Clone)]
pub struct Purchases {
    powers: Vec<i32>,
    upgrades: Vec<u32>,
    points: u32,
}
impl Purchases {
    fn copy_from(civ: &crate::units::player_civ::EeGameCivFields) -> Self {
        Self {
            upgrades: civ.mPurchasedUpgrades.as_slice().to_vec(),
            points: civ.mAvailablePoints,
            ..Default::default()
        }
    }

    fn has(&self, power: i64) -> bool {
        self.powers.contains(&(power as i32))
    }
}

/// The player comes from the published roster. Resolve that exact handle
/// even when a staged game still shares the old game's numbered slots.
struct ConversionSource(u64);
impl crate::units::player::PlayerQuery for ConversionSource {
    type Output = (u64, Option<Purchases>, ClassSummary);
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let purchases = world.player_by_handle(player).map(|p| Purchases::copy_from(&p.civilization));
        let class = crate::units::rec::unit_in(world, self.0)
            .and_then(|u| world.class(u.unit.mUnitClass?))
            .map(ClassSummary::read)
            .unwrap_or_default();
        (player, purchases, class)
    }
}

/// Copy the producing classes in tree order before any queue callbacks.
struct Producers(u64);
impl crate::units::player::PlayerQuery for Producers {
    type Output = (i32, Vec<u32>);
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let technology = world.unit_classes().by_handle(self.0).map_or(0, |c| c.fields.mTechnology);
        let classes = crate::tech::nodes::PlayerTechnology(technology)
            .read(world, player)
            .and_then(|node| world.tech().node_data(node))
            .map(|d| d.unit_classes().to_vec())
            .unwrap_or_default();
        (technology, classes)
    }
}

/// A power takes priority over a shuffled ordinary upgrade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Acquisition {
    Power { power: u32, category: u32 },
    Upgrade(u32),
}

/// Restore the recipient's budget after a grant, using the original source
/// handle to resolve the sender again in case the grant changed its owner.
pub struct AdaptationGrant {
    source: u64,
    player: u64,
    points: u32,
}

impl AdaptationGrant {
    fn restore(&self, world: &mut crate::World) {
        if let Some(recipient) = world.player_by_handle_mut(self.player) {
            recipient.civilization.mAvailablePoints = self.points;
        }
    }

    fn sender(&self, step: &crate::units::step::UnitStep<'_>, viewer: u64) -> Option<([f32; 3], Vec<u8>)> {
        if viewer != self.player {
            return None;
        }
        let owner = step.world.units().get(step.key?)?.rts.mPlayer?;
        let player = step.world.player_by_handle(step.world.player_handle(owner))?;
        let c = player.objects.mColor;
        Some(([c.red, c.green, c.blue], player.names.mName.bytes_vec()))
    }
}

/// Construction and ownership changes may submit local input or grant an
/// upgrade. Hosts for queries and same-player transfers lack that capability.
pub trait ConstructionHost: UbHost {
    fn conversion_source(&self, unit: u64, index: i64) -> (u64, Purchases, ClassSummary);
    fn purchases(&self, player: u64) -> Purchases;
    fn adaptation_source(&self, unit: u64) -> Option<AdaptationSource>;
    fn shuffle(&mut self, upgrades: &mut [u32], random: &ee_base::random::RandomStream);
    fn acquisition(&mut self, kind: Acquisition) -> (u32, Vec<u8>);
    fn grant(&mut self, player: u64, upgrade: u32);
    fn finish_adaptation(&mut self, grant: AdaptationGrant, name: &[u8]);
    fn copy_from(&mut self, new: u64, source: u64);
    fn rebuild(&mut self, complex: u64);
    fn replace_children(&mut self, unit: u64, new: u64);
    fn finish_conversion(&mut self, unit: u64, new: u64, class: u64);
    fn replant(&mut self, unit: u64);
}

/// An owned search area lets the target walk re-enter the world after the
/// unit profile and influence map have both been released.
#[derive(Debug, PartialEq)]
pub enum TargetSearch {
    AlongList([i32; 2]),
    Regions { tile: [i32; 2], area: [i32; 4], scale: f32 },
}

/// Inputs read together before walking influence or unit lists.
#[derive(Default, Clone, Copy)]
pub struct TargetProfile {
    tile: [i32; 2],
    player_id: u32,
    range: f32,
    sight: f32,
    attacks: bool,
    anti_air: bool,
}

impl TargetProfile {
    fn read(w: &crate::World, u: &crate::world::Unit, class: Option<&crate::world::UnitClass>) -> Self {
        let stats = w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats));
        let player = crate::units::rec::player_handle_in(w, u.rts.mPlayer);
        Self {
            tile: [u.rts.mTileX, u.rts.mTileY],
            player_id: w.player_by_handle(player).map_or(0, |p| p.raw_id()),
            range: stats.map_or(0., |s| s.fields.mRange),
            // Unlike the subsequent search walk, a missing upgrade gives no sight bonus here.
            sight: stats.map_or(0., |s| s.fields.mLineOfSight + u.complex.mSight),
            attacks: stats.is_some_and(|s| s.fields.mAttack != 0.)
                || class.is_some_and(|c| i64::from(c.fields.mCategory) == CATEGORY_BUILDING_PRIEST),
            anti_air: class.is_some_and(|c| i64::from(c.fields.mAmmoType) == AMMO_ANTI_AIR),
        }
    }
    fn search(
        self,
        tile: Option<[i32; 2]>,
        scale: f32,
        influence: impl FnOnce(u32, [i32; 4]) -> bool,
    ) -> Option<TargetSearch> {
        if tile.is_none() && self.anti_air {
            return Some(TargetSearch::AlongList(self.tile));
        }
        if !self.attacks {
            return None;
        }
        let [x, y] = tile.unwrap_or(self.tile);
        let range = self.range * scale;
        let radius = ceil(if range > self.sight { range } else { self.sight });
        let area = [y.wrapping_add(radius), x.wrapping_sub(radius), x.wrapping_add(radius), y.wrapping_sub(radius)];
        (self.anti_air || influence(self.player_id, area)).then_some(TargetSearch::Regions {
            tile: [x, y],
            area,
            scale,
        })
    }
}

/// Immutable class properties used together by unit creation, conversion and combat.
/// Only owned values cross the subsequent world edits.
#[derive(Clone, Copy, Default)]
pub struct ClassSummary {
    pub(super) handle: u64,
    pub(super) kind: i64,
    category: i64,
    pub(super) technology: i32,
    pub(super) wall: bool,
    tower: bool,
    damage_effect: GraphicEffectHandle,
}

impl ClassSummary {
    pub(super) fn read(class: &crate::world::UnitClass) -> Self {
        let f = &class.fields;
        Self {
            handle: class.as_handle(),
            kind: i64::from(f.mUnitType),
            category: i64::from(f.mCategory),
            technology: f.mTechnology,
            wall: f.mIsWall,
            tower: f.mIsTower,
            damage_effect: class.links.mDamageEffect,
        }
    }

    pub(crate) fn in_world(w: &crate::World, key: impl Into<crate::units::rec::ClassRef>) -> Self {
        key.into().resolve(w).map(Self::read).unwrap_or_default()
    }

    pub(super) fn slot(unit_type: i64) -> Option<crate::units::rec::ClassRef> {
        Some(crate::units::rec::ClassRef::Slot(crate::ids::ClassId::new(u16::try_from(unit_type).ok()?)))
    }

    fn land_building(self) -> bool {
        self.handle != 0 && crate::units::cls_dispatch::is_land_building(self.category as usize)
    }
}

#[derive(Clone, Copy)]
pub struct Cast {
    target: [f32; 3],
    origin: [f32; 3],
    range: u32,
}

pub enum TargetSite {
    Single([i32; 2]),
    Linked(u64),
}

impl TargetSite {
    fn read(world: &crate::World, handle: u64) -> Self {
        let units = world.units();
        let Some(unit) = units.get_by_handle(handle) else { return Self::Single([0; 2]) };
        if units.handle_of_opt(unit.complex.mPreviousPart) == 0 && units.handle_of_opt(unit.complex.mNextPart) == 0 {
            return Self::Single([unit.rts.mTileX, unit.rts.mTileY]);
        }
        let head = crate::units::cu_inline::outermost_carrier(units, unit);
        Self::Linked(units.handle_of_opt(head.complex.mNextPart))
    }

    /// The end of a chain is only known after every targetability callback.
    /// A gate uses the nearer end, preferring the first on equal distances.
    fn center(
        self,
        target: u64,
        gate_ends: impl FnOnce(u64) -> Option<[(u64, f32); 2]>,
        tile_of: impl FnOnce(u64) -> [i32; 2],
    ) -> (u64, [i32; 2], u8) {
        match self {
            Self::Single(tile) => (target, tile, 2),
            Self::Linked(link) => {
                let selected = match gate_ends(link) {
                    Some([(first, a), (second, b)]) => {
                        if b < a {
                            second
                        } else {
                            first
                        }
                    }
                    None => link,
                };
                (selected, tile_of(selected), 1)
            }
        }
    }

    fn search(self, world: &crate::World, unit: u64, target: u64) -> (u64, [i32; 2], u8, u64) {
        let units = world.units();
        let (selected, tile, radius) = self.center(
            target,
            |link| {
                let class = world.class(units.get_by_handle(target)?.unit.mUnitClass?)?;
                if i64::from(class.fields.mCategory) != CATEGORY_GATE {
                    return None;
                }
                Some(
                    units
                        .get_by_handle(link)
                        .map(|u| super::uu_cases::gate_candidates(world, u, unit))
                        .unwrap_or_default(),
                )
            },
            |selected| units.get_by_handle(selected).map_or([0; 2], |u| [u.rts.mTileX, u.rts.mTileY]),
        );
        let goal = units.get_by_handle(unit).and_then(|u| u.complex.mActiveGoal).map_or(0, crate::ids::GoalId::to_raw);
        (selected, tile, radius, goal)
    }
}

/// Related placement and linkage values read before a callback can change the arena.
#[derive(Clone, Copy, Default)]
pub struct Placement {
    tile: [i32; 2],
    placed: bool,
    foundation: bool,
    pub(super) next: u64,
    pub(super) previous: u64,
    complex: u64,
    player: u64,
}
impl Placement {
    pub(super) fn read(w: &crate::World, unit: u64) -> Self {
        let Some(u) = w.units().get_by_handle(unit) else { return Self::default() };
        Self {
            tile: [u.rts.mTileX, u.rts.mTileY],
            placed: u.rts.mTileNode.is_some(),
            foundation: u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT
                && u.complex.mIsFoundation,
            next: w.units().handle_of_opt(u.complex.mNextPart),
            previous: w.units().handle_of_opt(u.complex.mPreviousPart),
            complex: w.units().handle_of_opt(u.unit.mComplexUnit),
            player: crate::units::rec::player_handle_in(w, u.rts.mPlayer),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Health {
    current: i32,
    maximum: i32,
    built: bool,
}
impl Health {
    pub(super) fn read(w: &crate::World, handle: u64) -> Self {
        let Some(unit) = w.units().get_by_handle(handle) else { return Self::default() };
        Self {
            current: unit.unit.mHitPoints,
            maximum: w
                .upgrade(crate::ids::StatsHandle::opt_u64(unit.unit.mStats))
                .map_or(0, |stats| stats.fields.mMaxHitPoints),
            built: unit
                .unit
                .mComplexUnit
                .and_then(|id| w.units().get(id))
                .is_some_and(|complex| complex.complex.mIsBuilt),
        }
    }
    pub(super) fn fraction(self) -> f32 {
        self.current as f32 / self.maximum as f32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Creation {
    class: u64,
    tile: [i32; 2],
    player: i32,
    foundation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    Converted,
    Replaced,
}

pub trait UbHost {
    fn health(&self, unit: u64) -> Health;
    fn set_hit_points(&mut self, unit: u64, value: i32);
    fn deselect(&mut self, unit: u64);
    fn update_group(&mut self, slot: usize, owner_and_unit: (u64, u64), replacement: Option<u64>);
    fn class_media(&mut self, player: u64, unit_type: i32, request: MediaRequest);
    fn create(&mut self, request: Creation) -> u64;
    /// Resolve the source generation and previous part in the same edit that retains the swap.
    fn swap_queues(&mut self, unit: u64, new: u64) -> (u64, bool);
    fn reset_production(&mut self, unit: u64);
    fn remove(&mut self, unit: u64, reason: Removal);
    fn drop_unsuited_goals(&mut self, unit: u64);
    fn reset_stats(&mut self, player: u64, series: i32);
    fn lower_death_stat(&mut self, unit: u64) -> Option<i32>;
    fn energy_wall(&mut self, unit: u64, gate: bool);
    fn add_unseen(&mut self, unit: u64);
    fn pay(&mut self, player: u64, class: u64);
    fn pay_placed_site(&mut self, unit: u64);
    fn start_action(&mut self, unit: u64, action: i64);
    fn action_changed(&mut self, class: u64, unit: u64);
    fn assign_farm(&mut self, worker: u64, farm: u64, gather: bool);
    fn attack_target(&self, goal: u64) -> u64;
    fn replace_goal_target(&mut self, goal: u64, targets: [u64; 2]);
    fn reset_path(&mut self, unit: u64);
    fn ignore_target(&mut self, unit: u64, target: u64);
    fn search_near_old(&mut self, unit: u64, target: u64, site: TargetSite);
    fn target_site(&self, unit: u64) -> TargetSite;
    fn can_target_part(&mut self, unit: u64, part: u64) -> bool;
    fn attack_goal(&self, unit: u64) -> u64;
    fn placement(&self, unit: u64) -> Placement;
    fn player_id(&self, player: u64) -> u32;
    fn tile_exists(&mut self, tile: [i32; 2]) -> bool;
    fn move_to(&mut self, unit: u64, tile: [i32; 2]);
    fn waypoint_height(&self, unit: u64) -> Option<f32>;
    fn set_height(&mut self, unit: u64, height: f32);
    fn visibility(&self, unit: u64, player: u64) -> u32;
    fn calamity_cast(&self, unit: u64) -> Option<Cast>;
    fn resource_neighbors(&mut self, unit: u64) -> Option<(Vec<u64>, f32)>;
    fn waiting_resource(&mut self, unit: u64) -> Option<(u64, u64)>;
    fn production_classes(&self, player: u64, class: u64) -> (i32, Vec<u32>);
    fn append_units(&mut self, player: u64, unit_type: u32, units: &mut Vec<u64>) -> bool;
    fn replace_research(&mut self, unit: u64, change: [i32; 2]);
    fn tech_available(&self, player: u64, technology: i64) -> bool;
    fn unload_last(&mut self, container: u64) -> Option<u64>;
    fn clear_garrison(&mut self, unit: u64);
    fn damage_pair(&self, transfer: DamageTransfer) -> Option<DamageEffect>;
    fn create_damage_effect(
        &mut self,
        provider: crate::world::effects::Provider,
        unit: u64,
        effect: GraphicEffectHandle,
    );
    fn unit_class(&self, unit: u64) -> ClassSummary;
    fn class(&self, handle: u64) -> ClassSummary;
    fn class_at(&self, unit_type: i64) -> ClassSummary;
    fn target_search(&mut self, unit: u64, tile: Option<[i32; 2]>, scale: f32) -> Option<TargetSearch>;
    fn search_regions(&mut self, unit: u64, area: [i32; 4], tile: [i32; 2], scale: f32) -> u64;
    fn search_list(&mut self, unit: u64, tile: [i32; 2]) -> u64;
    fn closest_tile(&mut self, point: [f32; 3]) -> [i32; 2];
    fn set_transform(&mut self, unit: u64, matrix: &[[f32; 4]; 4], update_tiles: bool);

    /// Read the next list link and its complex unit together. Only handles leave the read.
    fn next_complex_link(&mut self, player: u64, previous: u64) -> Option<(u64, u64)>;
    fn pending_complex(&mut self, player: u64, index: usize) -> Option<u64>;
    fn raise_max_hp(&mut self, upgrade: u64, factor: f32) -> Option<f32>;
    fn upgradeable_hp(&self, unit: u64, unit_type: u32) -> Option<i32>;
    fn location_matrix(&mut self, unit: u64) -> [[f32; 4]; 4];
}

/// `UMCeil`: the nearest integer, one higher when that is below `value`
fn ceil(value: f32) -> i32 {
    let r = ee_base::math::um::lrintf(value);
    if (r as f32) < value {
        r.wrapping_add(1)
    } else {
        r
    }
}

/// Preserve the original resource adapter's inverted result. Finding either
/// string stopped the formatter, leaving the acquisition name empty.
fn upgrade_text(
    value: f32,
    category: Option<Vec<u8>>,
    attribute: impl FnOnce() -> Option<Vec<u8>>,
    power: impl FnOnce() -> bool,
) -> Vec<u8> {
    if category.is_some() || attribute().is_some() || power() {
        return Vec::new();
    }
    let percent = (value * 100. + 0.5) as i32;
    format!(":  {percent}%").into_bytes()
}

/// `EEConvertUnit(unit, player, conversion)`: the unit converted to the player (the adaptation's grant, the class
/// the new owner may have, the new unit's state and the statistics); the new complex unit.
pub fn convert_unit<H: ConstructionHost + ?Sized>(h: &mut H, unit: u64, player_index: i64, conversion: bool) -> u64 {
    let note = Note::begin(86);
    note.u(unit).i(player_index).b(conversion);
    let (player, mut purchases, mut class) = h.conversion_source(unit, player_index);
    let mut old = 0u64;
    let class_type = class.kind;
    if (class_type == UNIT_TYPE_SETTLEMENT || class_type == UNIT_TYPE_TOWN_CENTER)
        && purchases.has(CIV_POWER_ADAPTATION)
        && h.health(unit).built
    {
        if adaptation(h, unit, player, &purchases) {
            purchases = h.purchases(player);
        }
        if class_type == UNIT_TYPE_TOWN_CENTER {
            class = h.class_at(UNIT_TYPE_SETTLEMENT);
        }
    }
    if !purchases.has(CIV_POWER_FLAMING_ARROWS) {
        let plain = match class.kind {
            UNIT_TYPE_ARCH03_SIMPLE_BOWMAN_FLAMING => Some(UNIT_TYPE_ARCH03_SIMPLE_BOWMAN),
            UNIT_TYPE_ARCH05_COMPOSITE_BOW_FLAMING => Some(UNIT_TYPE_ARCH05_COMPOSITE_BOW),
            UNIT_TYPE_ARCH06_LONG_BOW_FLAMING => Some(UNIT_TYPE_ARCH06_LONG_BOW),
            _ => None,
        };
        if let Some(t) = plain {
            class = h.class_at(t);
        }
    }
    if !purchases.has(CIV_POWER_CRUSADERS) {
        let plain = match class.kind {
            UNIT_TYPE_INF04_SHORT_SWORD_CRUSADER => Some(UNIT_TYPE_INF04_SHORT_SWORD),
            UNIT_TYPE_INF06_LONG_SWORD_CRUSADER => Some(UNIT_TYPE_INF06_LONG_SWORD),
            UNIT_TYPE_CAV04_BRONZE_SPEAR_CAVALRY_CRUSADER => Some(UNIT_TYPE_CAV04_BRONZE_SPEAR_CAVALRY),
            UNIT_TYPE_CAV06_KNIGHT_CRUSADER => Some(UNIT_TYPE_CAV06_KNIGHT),
            _ => None,
        };
        if let Some(t) = plain {
            class = h.class_at(t);
        }
    }
    if !purchases.has(CIV_POWER_EMISSARIES) && class.kind == UNIT_TYPE_EMISSARY {
        class = h.class_at(UNIT_TYPE_PRIEST);
    }
    let fraction = h.health(unit).fraction();
    h.deselect(unit);
    let source = h.placement(unit);
    for slot in 0..crate::units::player_objects::EE_UNITS_PLAYER_HOT_KEY_GROUPS {
        h.update_group(slot, (source.player, source.complex), None);
    }
    // The original Rust media bridge interpreted this unit handle as a class
    // key. Preserve its slot-zero fallback and the load/copy/unload ordering.
    let media_type = h.class(unit).kind as i32;
    h.class_media(player, media_type, MediaRequest::Load(0x7f));
    let new_unit = make_unit_copy(h, unit, player_index, class.handle);
    h.class_media(player, media_type, MediaRequest::Unload);
    if h.unit_class(unit).handle != class.handle && class.kind == UNIT_TYPE_SETTLEMENT {
        let c = h.placement(new_unit).complex;
        h.clear_garrison(c);
    }
    let new = h.placement(new_unit).complex;
    if new != 0 {
        let new_class = h.unit_class(new);
        if new_class.land_building() && h.health(new).built {
            if !new_class.wall || new_class.tower {
                h.start_action(new, ACTION_IDLE);
            }
            h.finish_conversion(unit, new, class.handle);
        } else {
            let category = class.category;
            let action = if category == CATEGORY_AIRPLANE || category == CATEGORY_PLANET_SPACESHIP {
                ACTION_CIRCLE
            } else {
                ACTION_IDLE
            };
            h.start_action(new, action);
        }
        let (source, first_part) = h.swap_queues(unit, new);
        old = source;
        if first_part {
            h.replace_children(unit, new);
        }
        h.reset_production(new);
        let new_class = h.unit_class(new);
        if !new_class.wall {
            h.action_changed(class.handle, new);
        }
    }
    h.remove(unit, Removal::Converted);
    if conversion {
        h.reset_stats(player, 5);
        if let Some(series) = h.lower_death_stat(unit) {
            h.reset_stats(player, series);
        }
        let unit_class = h.unit_class(unit);
        if unit_class.kind != UNIT_TYPE_PATH_POINT {
            let category = unit_class.category;
            let series =
                if [CATEGORY_BUILDING, CATEGORY_BUILDING19, CATEGORY_GATE, CATEGORY_MINING_BUILDING, CATEGORY_FORTRESS]
                    .contains(&category)
                {
                    1
                } else {
                    4
                };
            h.reset_stats(h.placement(unit).player, series);
        }
    }
    damage_effect(h, unit, new, old, fraction);
    note.u(new).c(if new != 0 { h.unit_class(new).handle } else { 0 });
    new
}

/// The replaced unit's damage effect on the new one (EEConvertUnit's `theFraction < mParam2`; EEReplaceUnit's
/// `mParam2 > theFraction`: the same test).
fn damage_effect<H: UbHost + ?Sized>(h: &mut H, unit: u64, new: u64, old: u64, fraction: f32) {
    if let Some(effect) = h.damage_pair(DamageTransfer { unit, new, old }) {
        if fraction < effect.threshold {
            h.create_damage_effect(effect.provider, new, effect.graphic);
        }
    }
}

/// The replacement graphic and its owner must survive the threshold check
/// without holding the class or unit arenas during effect creation.
pub struct DamageEffect {
    provider: crate::world::effects::Provider,
    graphic: GraphicEffectHandle,
    threshold: f32,
}

/// The old class determines the threshold and the replacement supplies
/// the effect. Check build status only after both graphics are present.
pub struct DamageTransfer {
    unit: u64,
    new: u64,
    old: u64,
}
impl DamageTransfer {
    fn sources(
        self,
        class: impl Fn(u64) -> ClassSummary,
        built: impl FnOnce(u64) -> bool,
    ) -> Option<(GraphicEffectHandle, GraphicEffectHandle)> {
        let Self { unit, new, old } = self;
        let source = class(unit).damage_effect;
        if source.is_null() {
            return None;
        }
        let target = class(new).damage_effect;
        (!target.is_null() && old != 0 && built(old)).then_some((source, target))
    }
}

/// EEConvertUnit's adaptation power: a civilization power the unit's owner has and the new one lacks, else a random
/// upgrade it bought that the new one lacks, bought for the new owner at no cost (the chat line for the local player).
fn adaptation<H: ConstructionHost + ?Sized>(h: &mut H, unit: u64, player: u64, recipient: &Purchases) -> bool {
    let Some(AdaptationSource { purchases: mut source, power_count, category, random }) = h.adaptation_source(unit)
    else {
        return false;
    };
    let first = crate::tech::civ::POWER_FIRST as u32;
    let missing =
        (first..first.wrapping_add(power_count)).find(|&p| source.has(i64::from(p)) && !recipient.has(i64::from(p)));
    let kind = if let Some(power) = missing {
        Acquisition::Power { power, category }
    } else {
        // Always shuffle the whole original list before filtering purchased entries.
        h.shuffle(&mut source.upgrades, &random);
        let Some(upgrade) = source.upgrades.into_iter().find(|v| !recipient.upgrades.contains(v)) else {
            return false;
        };
        Acquisition::Upgrade(upgrade)
    };
    let (upgrade, name) = h.acquisition(kind);
    h.grant(player, upgrade);
    h.finish_adaptation(AdaptationGrant { source: unit, player, points: recipient.points }, &name);
    true
}

/// `EEMakeUnitCopy(unit, player, class)`: a copy of the unit (or a unit of `class`) for the player on its tile, in
/// its state (a built land building set built again); the new `EEUnit*`.
pub fn make_unit_copy<H: ConstructionHost + ?Sized>(h: &mut H, unit: u64, player: i64, class: u64) -> u64 {
    let class = if class == 0 { h.unit_class(unit).handle } else { class };
    let source = h.placement(unit);
    let new = h.create(Creation { class, tile: source.tile, player: player as i32, foundation: source.foundation });
    h.copy_from(new, unit);
    let copy = h.placement(new);
    if copy.placed {
        let new_class = h.unit_class(new);
        if new_class.land_building() {
            let complex = copy.complex;
            if h.health(complex).built {
                h.rebuild(complex);
            }
        }
    }
    new
}

/// Parameters used to build the successor before releasing the original unit.
pub struct Replacement {
    pub unit: u64,
    pub player: i64,
    pub class: u64,
}

/// `EEReplaceUnit(unit, player, class)` (pack/unpack): a new unit of `class` with the hit point share, the groups and
/// the effects; the new complex unit.
pub fn replace_unit<H: ConstructionHost + ?Sized>(h: &mut H, unit: u64, player: i64, class: u64) -> u64 {
    replace(h, Replacement { unit, player, class }, true)
}

fn replace<H: ConstructionHost + ?Sized>(h: &mut H, request: Replacement, replace_children: bool) -> u64 {
    let Replacement { unit, player, class } = request;
    let note = Note::begin(85);
    note.u(unit).i(player).c(class);
    let new_unit = make_unit_copy(h, unit, player, class);
    let new = h.placement(new_unit).complex;
    let fraction = h.health(unit).fraction();
    let max = h.health(new).maximum;
    let scaled = ee_base::math::um::lrintf(max as f32 * fraction);
    let hit_points = if scaled > 1 { scaled } else { 1 };
    h.set_hit_points(new, hit_points);
    let (old, first_part) = h.swap_queues(unit, new);
    if replace_children && first_part {
        h.replace_children(unit, new);
    }
    let new_player = h.placement(new).player;
    if h.placement(old).player == new_player {
        for slot in 0..crate::units::player_objects::EE_UNITS_PLAYER_HOT_KEY_GROUPS {
            h.update_group(slot, (new_player, old), Some(new));
        }
    }
    h.remove(unit, Removal::Replaced);
    h.drop_unsuited_goals(new);
    damage_effect(h, unit, new, old, fraction);
    let new_class = h.unit_class(new);
    let site = h.placement(new);
    if new_class.kind == UNIT_TYPE_WALL_SPACE && !site.foundation && h.tech_available(site.player, TECH_WALL_SPACE) {
        space_energy_wall(h, new, false);
    } else if new_class.category == CATEGORY_GATE
        && site.previous == 0
        && site.next != 0
        && h.tech_available(site.player, TECH_GATE_SPACE)
        && new_class.kind != UNIT_TYPE_GATE_PALISADES
    {
        space_energy_wall(h, new, true);
    }
    note.u(new).i(i64::from(h.health(new).current));
    new
}

/// `EECreateSpaceWallEnergyWall` / `EECreateSpaceGateEnergyWall(unit)`: the energy wall effect, kept as the unit's
/// fire effect.
pub fn space_energy_wall<H: UbHost + ?Sized>(h: &mut H, unit: u64, gate: bool) {
    h.energy_wall(unit, gate);
}

/// `EEMakeBuilding(player, type, x, y)`: a paid building site (one hit point) of the type for the player at the
/// tile; the new `EEUnit*`.
pub fn make_building<H: ConstructionHost + ?Sized>(
    h: &mut H,
    player: u64,
    unit_type: i64,
    x: i64,
    y: i64,
    place_pending: impl FnOnce(&mut H, u64),
) -> u64 {
    let class = h.class_at(unit_type).handle;
    let unit =
        h.create(Creation { class, tile: [x as i32, y as i32], player: h.player_id(player) as i32, foundation: true });
    h.set_hit_points(unit, 1);
    if h.visibility(unit, player) == 1 {
        h.add_unseen(unit);
    }
    if unit_type == UNIT_TYPE_AIRPORT {
        // `dynamic_cast<EEComplexUnit*>`: the created unit itself (a complex unit, at the same address)
        let mut link = unit;
        loop {
            link = h.placement(link).next;
            if link == 0 {
                break;
            }
            h.set_hit_points(link, 1);
        }
    }
    let unit_class = h.unit_class(unit);
    let t = unit_class.kind;
    if t != UNIT_TYPE_FARM && t != UNIT_TYPE_ROBOTIC_FARM {
        h.pay(player, class);
        h.pay_placed_site(unit);
    }
    place_pending(h, player);
    let unit_class = h.unit_class(unit);
    let t = unit_class.kind;
    if t == UNIT_TYPE_GRANARY_IMPROVED || t == UNIT_TYPE_GRANARY {
        h.replant(unit);
    }
    unit
}

/// `EEReplaceQueuedTechnology(player, class, new)`: every living unit of the player whose class makes the class's
/// technology replaces it in its queue.
pub fn replace_queued_technology<H: UbHost + ?Sized>(h: &mut H, player: u64, class: u64, new_technology: i64) {
    let (id, producers) = h.production_classes(player, class);
    // Each successful search visits the entire accumulated list. Keep it
    // local so nested production callbacks cannot clobber this walk.
    let mut units = Vec::new();
    for unit_type in producers {
        if h.append_units(player, unit_type, &mut units) {
            for &unit in &units {
                h.replace_research(unit, [id, new_technology as i32]);
            }
        }
    }
}

/// `EEWorkFarm(target, unit)`: the unit gathers from a built, whole farm, else builds or repairs it.
pub fn work_farm<H: UbHost + ?Sized>(h: &mut H, target: u64, unit: u64) {
    let health = h.health(target);
    let complete = health.built && health.current == health.maximum;
    h.assign_farm(unit, target, complete);
    h.start_action(unit, if complete { ACTION_MOVE_TO_RESOURCE } else { ACTION_MOVE_TO_REPAIR_SITE });
    let class = h.unit_class(unit);
    h.action_changed(class.handle, unit);
}

/// `EERetargetAttack(unit, goal, target)`: the unit's attack goal moves on to the target and the attack restarts.
pub fn retarget_attack<H: UbHost + ?Sized>(h: &mut H, unit: u64, goal: u64, target: u64) {
    let old = h.attack_target(goal);
    if old != target {
        h.replace_goal_target(goal, [old, target]);
    }
    h.reset_path(unit);
    h.start_action(unit, ACTION_CHECK_RANGE);
    let class = h.unit_class(unit);
    h.action_changed(class.handle, unit);
}

/// `EEFindNewTargetNearOld(unit, target)`: another piece of a linked target (wall, gate), else the nearest living
/// enemy near it.
pub fn find_new_target_near_old<H: UbHost + ?Sized>(h: &mut H, unit: u64, target: u64) {
    h.ignore_target(unit, target);
    let mut link = match h.target_site(target) {
        site @ TargetSite::Single(_) => {
            h.search_near_old(unit, target, site);
            return;
        }
        TargetSite::Linked(next) => next,
    };
    while h.placement(link).next != 0 {
        if h.can_target_part(unit, link) {
            let goal = h.attack_goal(unit);
            retarget_attack(h, unit, goal, link);
            return;
        }
        link = h.placement(link).next;
    }
    h.search_near_old(unit, target, TargetSite::Linked(link));
}

/// `EEGetHelicopterPriestDestination(unit, out)`: where the unit casts its calamity from, 90% of the calamity's range
/// from the target along the line to the unit (the point at `out` untouched without the technology).
pub fn helicopter_priest_destination<H: UbHost + ?Sized>(h: &mut H, unit: u64, out: &mut [f32; 3]) {
    let note = Note::begin(64);
    note.u(unit);
    if note.on() {
        note.p(*out);
    }
    if let Some(Cast { target, origin, range }) = h.calamity_cast(unit) {
        let mut direction =
            ee_base::math::types::GeVector::new(origin[0] - target[0], origin[1] - target[1], origin[2] - target[2]);
        direction.normalize();
        let scale = range as f32 * 0.9;
        *out = [target[0] + direction.x * scale, target[1] + direction.y * scale, target[2] + direction.z * scale];
    }
    if note.on() {
        note.p(*out);
    }
}

/// Move to the requested transform or snap an off-map position to its closest tile.
/// The returned coordinates include the correction.
pub fn update_unit_tile<H: UbHost + ?Sized>(h: &mut H, matrix: &[[f32; 4]; 4], unit: u64) -> [i32; 2] {
    let note = Note::begin(81);
    if note.on() {
        note.m(matrix);
    }
    note.u(unit);
    let point = [matrix[0][3], matrix[1][3], matrix[2][3]];
    let mut tile = [ee_base::math::um::floor(point[0]), ee_base::math::um::floor(point[1])];
    if h.tile_exists(tile) {
        h.set_transform(unit, matrix, true);
    } else {
        tile = h.closest_tile(point);
        h.set_transform(unit, matrix, false);
        h.move_to(unit, tile);
        if let Some(height) = h.waypoint_height(unit) {
            h.set_height(unit, height);
        }
    }
    if note.on() {
        note.i(tile[0].into()).i(tile[1].into()).m(&h.location_matrix(unit));
    }
    tile
}

/// `EEGetWaitingGatherer(unit)`: a unit around the given one (searched in a random rotation) whose gather goal
/// waits to work on it.
pub fn waiting_gatherer<H: UbHost + ?Sized>(h: &mut H, unit: u64) -> u64 {
    let Some((mut units, random)) = h.resource_neighbors(unit) else { return 0 };
    crate::combat::search::permute(&mut units, ee_base::math::um::lrintf(random));
    units
        .into_iter()
        .find_map(|candidate| {
            let (complex, resource) = h.waiting_resource(candidate)?;
            (resource == unit).then_some(complex)
        })
        .unwrap_or(0)
}

/// Adjust the upgrade first. The ratio uses its unrounded value, even when
/// the stored maximum is rounded and clamped to one hit point.
pub(super) fn raise_max_hp(base: i32, max: &mut i32, factor: f32) -> Option<f32> {
    if base <= 0 {
        return None;
    }
    let bonus = base as f32 * factor;
    let ratio = (bonus + *max as f32) / *max as f32;
    *max = ee_base::math::um::lrintf(*max as f32 + bonus).max(1);
    Some(ratio)
}

/// `EEUpgradeHitPoints`: scale living, finished units only after the upgrade edit
/// has released the world. Saved games restore their unit health separately.
pub fn upgrade_hit_points<H: UbHost + ?Sized>(h: &mut H, upgrade: u64, unit_type: i64, factor: f32, player: u64) {
    if let Some(ratio) = h.raise_max_hp(upgrade, factor) {
        each_complex_of(h, player, &mut |h, unit| hit_point_apply(h, unit_type as u32, ratio, unit));
    }
}

pub fn hit_point_apply<H: UbHost + ?Sized>(h: &mut H, unit_type: u32, ratio: f32, unit: u64) {
    if let Some(hp) = h.upgradeable_hp(unit, unit_type) {
        let scaled = ee_base::math::um::lrintf(hp as f32 * ratio).max(1);
        h.set_hit_points(unit, scaled);
    }
}

/// Mark the live roster only. No host callbacks run during this walk, so the
/// same arena supplies the next link, complex part and effect table.
pub fn recompute_area_effects(player: u64) {
    use super::player::PlayerQuery;
    if player != 0 {
        GeneratedEffects.query(player);
    }
}

pub(crate) struct GeneratedEffects;
impl super::player::PlayerQuery for GeneratedEffects {
    type Output = ();
    fn read(self, world: &crate::World, player: u64) {
        let Some(owner) = world.player_by_handle(player) else { return };
        let units = world.units();
        let mut current = units.get_by_handle(owner.objects.mFirstUnit.raw() as u64);
        while let Some(unit) = current {
            if let Some(part) = unit.unit.mComplexUnit.and_then(|id| units.get(id)) {
                for effect in part.complex.mAreaEffects.items() {
                    world.shared.areas.mark_dirty(effect.raw());
                }
            }
            current = unit.rts.mNext.and_then(|id| units.get(id));
        }
    }
}

fn complex_in(w: &crate::World, unit: u64) -> u64 {
    w.units().handle_of_opt(w.units().get_by_handle(unit).and_then(|u| u.unit.mComplexUnit))
}

/// The hit-point update also visits pending units. Resolve the following link only
/// after the current complex-unit callback, which may have changed the list.
fn each_complex_of<H: UbHost + ?Sized>(h: &mut H, player: u64, apply: &mut dyn FnMut(&mut H, u64)) {
    if player == 0 {
        return;
    }
    let mut previous = 0;
    while let Some((unit, complex)) = h.next_complex_link(player, previous) {
        if complex != 0 {
            apply(h, complex);
        }
        previous = unit;
    }
    let mut index = 0;
    while let Some(complex) = h.pending_complex(player, index) {
        if complex != 0 {
            apply(h, complex);
        }
        index += 1;
    }
}

/// `EEMovePassengers(unit, container, conversion)`: the container's cargo into the unit (converted to its owner for
/// a conversion).
fn move_passengers<H: UbHost + ?Sized>(
    h: &mut H,
    player: u64,
    container: u64,
    mut transfer: impl FnMut(&mut H, u64, u64),
) {
    // Transferring may change the cargo list, so pop one at a time.
    while let Some(cargo) = h.unload_last(container) {
        transfer(h, cargo, player);
    }
}

/// Resolve a foundation in the same world as the source unit. Farm graphics
/// come from the class table even when no owner has been assigned yet.
pub fn foundation_graphic(
    world: &crate::World,
    owner: Option<crate::ids::PlayerId>,
    class: Option<&crate::world::UnitClass>,
) -> GraphicObjectHandle {
    let kind = class.map_or(0, |c| i64::from(c.fields.mUnitType));
    if kind == UNIT_TYPE_ROBOTIC_FARM {
        return world
            .class(crate::ids::ClassId::new(UNIT_TYPE_SPACE_FALLOW_FARM as u16))
            .map_or(GraphicObjectHandle::NONE, |c| c.links.mModel);
    }
    let upgrade = if kind == UNIT_TYPE_AIRPORT {
        UNIT_TYPE_FOUNDATION_AIRPORT
    } else {
        match class.map_or(0, |c| c.fields.mTileSize) {
            1 => FOUNDATION_1,
            2 => FOUNDATION_2,
            3 | 4 => FOUNDATION_3,
            _ => UNIT_TYPE_FOUNDATION6X6,
        }
    };
    owner
        .and_then(|id| world.player_by_handle(world.player_handle(id)))
        .and_then(|p| world.upgrade(*p.objects.upgrades.get(upgrade as usize)?))
        .map_or(GraphicObjectHandle::NONE, |u| u.links.mModel)
}

/// Model attachment and sound follow the complex link, but use the source
/// unit's class and player even when the linked foundation is another unit.
pub(super) fn linked_graphic(
    world: &crate::World,
    unit: &crate::world::Unit,
    class: Option<&crate::world::UnitClass>,
) -> GraphicObjectHandle {
    if unit.unit.mComplexUnit.and_then(|id| world.units().get(id)).is_some_and(|u| u.complex.mIsFoundation) {
        foundation_graphic(world, unit.rts.mPlayer, class)
    } else {
        world
            .upgrade(crate::ids::StatsHandle::opt_u64(unit.unit.mStats))
            .map_or(GraphicObjectHandle::NONE, |u| u.links.mModel)
    }
}

/// `EEFindTargetNear(unit, x, y, scale)`: the best target around the tile when the influence table shows enemies
/// within the unit's reach (anti-air ammunition always searches).
pub fn find_target_near<H: UbHost + ?Sized>(h: &mut H, unit: u64, tile: [i32; 2], scale: f32) -> u64 {
    search(h, unit, Some(tile), scale)
}

pub fn find_nearby_target<H: UbHost + ?Sized>(h: &mut H, unit: u64) -> u64 {
    search(h, unit, None, 1.)
}

fn search<H: UbHost + ?Sized>(h: &mut H, unit: u64, tile: Option<[i32; 2]>, scale: f32) -> u64 {
    match h.target_search(unit, tile, scale) {
        Some(TargetSearch::AlongList(at)) => h.search_list(unit, at),
        Some(TargetSearch::Regions { tile, area, scale }) => h.search_regions(unit, area, tile, scale),
        None => 0,
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;

    use crate::units::eu_more::UnitRecords;

    pub(in crate::units) struct Game<'a, C> {
        owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
        lifecycle: crate::units::eu_more::Game,
        commands: C,
    }

    impl<'a, C> Game<'a, C> {
        pub(in crate::units) fn new(commands: C) -> Self {
            Self { owner: None, commands, lifecycle: crate::units::eu_more::Game }
        }

        pub(in crate::units) fn for_owner(owner: &'a dyn crate::world::game_hooks::GameWorld, commands: C) -> Self {
            Self { owner: Some(owner), commands, lifecycle: crate::units::eu_more::Game }
        }

        fn inspect_world<R>(&self, read: impl FnOnce(&crate::World) -> R) -> R {
            match self.owner {
                Some(owner) => owner.inspect(read),
                None => crate::units::uu_cases::read_records(|v| read(v.0)),
            }
        }

        fn edit_world<R>(&mut self, change: impl FnOnce(&mut crate::World) -> R) -> R {
            match self.owner {
                Some(owner) => owner.update(change),
                None => self.lifecycle.records(change),
            }
        }

        fn step_unit<R>(&mut self, unit: u64, apply: impl FnOnce(crate::units::step::UnitStep<'_>) -> R) -> R {
            match self.owner {
                Some(owner) => owner.update(|w| apply(crate::units::step::UnitStep::for_tick(w, unit))),
                None => crate::units::step::UnitStep::live(unit, apply),
            }
        }
    }

    impl<C> UnitRecords for Game<'_, C> {
        fn records<R>(&mut self, change: impl FnOnce(&mut crate::World) -> R) -> R {
            self.edit_world(change)
        }
    }

    /// Place an order's foundation and submit any automatic replant before
    /// the caller resolves its network ID and assigns nearby farmers.
    pub(in crate::units) fn place(
        owner: &dyn crate::world::game_hooks::GameWorld,
        player: u64,
        unit_type: i32,
        [x, y]: [i32; 2],
        mut commands: impl FnMut(UnitAction),
    ) -> u64 {
        make_building(
            &mut Game::for_owner(owner, &mut commands),
            player,
            unit_type.into(),
            x.into(),
            y.into(),
            |_, player| {
                crate::units::player_units::add_pending_units(player, false, true);
                crate::units::placement::flush_in(owner);
            },
        )
    }

    /// A scenario conversion and all of its passenger conversions submit to
    /// the same command sink. The grant has to finish before the class copy.
    pub fn convert(unit: u64, player_index: i64, conversion: bool, mut commands: impl FnMut(UnitAction)) -> u64 {
        convert_unit(&mut Game::new(&mut commands), unit, player_index, conversion)
    }

    fn resource(id: i32) -> Option<Vec<u8>> {
        let Some(mut text) = ee_base::util::strings::resource_string_for_get(id as u16) else {
            ee_base::error::ee_error_record_native(1814);
            return None;
        };
        if let Some(end) = text.iter().position(|&b| b == 0) {
            text.truncate(end);
        }
        Some(text)
    }

    pub(crate) fn priest_destination(unit: u64, out: &mut [f32; 3]) {
        helicopter_priest_destination(&mut Game::new(()), unit, out);
    }

    pub fn update_tile(unit: u64, matrix: &[[f32; 4]; 4]) -> [i32; 2] {
        update_unit_tile(&mut Game::new(()), matrix, unit)
    }

    impl Purchases {
        fn resolve_powers(mut self) -> Self {
            use crate::tech::civ;
            let rules = civ::rules();
            self.powers =
                self.upgrades.iter().flat_map(|upgrade| civ::level_powers(&rules, upgrade & civ::LEVEL_MASK)).collect();
            self
        }
    }

    impl<C: FnMut(UnitAction)> ConstructionHost for Game<'_, &mut C> {
        fn conversion_source(&self, unit: u64, index: i64) -> (u64, Purchases, ClassSummary) {
            use crate::units::player::PlayerQuery;
            let (player, purchases, class) =
                ConversionSource(unit).query(crate::units::player_units::Roster::Slot(index as usize));
            (player, purchases.map(Purchases::resolve_powers).unwrap_or_default(), class)
        }
        fn purchases(&self, player: u64) -> Purchases {
            crate::units::player_objects::with_player_civ(player, |_, civ| Purchases::copy_from(civ))
                .map(Purchases::resolve_powers)
                .unwrap_or_default()
        }
        fn adaptation_source(&self, unit: u64) -> Option<AdaptationSource> {
            let mut source = crate::units::player_units::UnitQuery::Unit(unit)
                .read(|world, handle| {
                    let owner = world.units().get_by_handle(handle)?.rts.mPlayer?;
                    let player = world.player(owner)?;
                    let tables = &world.tech().civ;
                    Some(AdaptationSource {
                        purchases: Purchases::copy_from(&player.civilization),
                        power_count: tables.powers.len() as u32,
                        category: tables.powers_category,
                        random: world.shared.random.clone(),
                    })
                })
                .flatten()?;
            source.purchases = source.purchases.resolve_powers();
            Some(source)
        }
        fn shuffle(&mut self, upgrades: &mut [u32], random: &ee_base::random::RandomStream) {
            crate::units::uu_direct::ai_random_shuffle(upgrades, |low, high| random.generate_int(low, high))
        }
        fn acquisition(&mut self, kind: Acquisition) -> (u32, Vec<u8>) {
            use crate::tech::civ;
            match kind {
                Acquisition::Power { power, category } => {
                    let upgrade = civ::make_upgrade(category, civ::ee_tech_civ_power_level(power));
                    (upgrade, resource((power as i32).wrapping_add(32780)).unwrap_or_default())
                }
                Acquisition::Upgrade(upgrade) => {
                    let (category, level) = split_upgrade(upgrade);
                    let name = civ::upgrade_info(category, level).map_or_else(Vec::new, |info| {
                        upgrade_text(
                            info.level.mValue,
                            resource(info.name_id),
                            || resource(civ::ee_tech_civ_level_name_id(level)),
                            || civ::ee_tech_civ_is_power_level(level),
                        )
                    });
                    (upgrade, name)
                }
            }
        }
        fn finish_adaptation(&mut self, grant: AdaptationGrant, acquired: &[u8]) {
            let sender = self.step_unit(grant.source, |step| {
                grant.restore(step.world);
                let viewer = crate::world::WorldView::from_world(step.world)
                    .and_then(|v| v.current_player())
                    .map_or(0, |p| p.handle());
                grant.sender(&step, viewer).map(|sender| (sender, step.world.shared.clone()))
            });
            if let Some(((colour, name), assets)) = sender {
                let text = adaptation_message(&resource(32900).unwrap_or_default(), acquired);
                let message = crate::world::ui_posts::ChatMessage::announcement(colour, &name, &text);
                assets.ui.post_chat(message);
            }
        }
        fn grant(&mut self, player: u64, upgrade: u32) {
            (self.commands)(UnitAction::Grant { player, upgrade });
        }

        fn copy_from(&mut self, unit: u64, source: u64) {
            let owner = self.owner;
            crate::units::unit_calls::game::copy_from(unit, source, |other, owners| {
                let conversion = owners.conversion;
                // Only the command scope is shared with nested conversions.
                let mut child = Game { owner, commands: &mut *self.commands, lifecycle: crate::units::eu_more::Game };
                move_passengers(&mut child, owners.player, other, |h, mut cargo, player| {
                    if conversion {
                        let id = i64::from(h.player_id(player));
                        cargo = convert_unit(h, cargo, id, true);
                    }
                    board(unit, cargo, conversion);
                });
            });
        }

        fn rebuild(&mut self, complex: u64) {
            use crate::units::cu_body::game::{clear_built, set_built_with_input};
            clear_built(complex);
            set_built_with_input(complex, true, false, true, |unit_id| {
                (self.commands)(UnitAction::Replant { unit_id });
            });
        }

        fn finish_conversion(&mut self, unit: u64, new: u64, class: u64) {
            use crate::units::cu_body;
            let state = self.step_unit(new, |step| step.conversion_state(unit, class));
            let mut host = cu_body::game::Game::default();
            match state {
                Some(WallState::Animation(index)) => {
                    cu_body::set_animation(&mut host, new, i64::from(index), -1, false)
                }
                Some(WallState::GateCommand(action)) => cu_body::start_action(&mut host, new, i64::from(action)),
                None => {}
            }
        }
        fn replace_children(&mut self, unit: u64, new: u64) {
            let owner = self.owner;
            crate::units::ucb_gate::game::on_replaced(owner, unit, new, |request| replace(self, request, false));
        }

        fn replant(&mut self, unit: u64) {
            let unit_id =
                self.inspect_world(|w| crate::units::rec::unit_in(w, unit).map(|u| u.rts.mUnitID)).expect("live farm");
            (self.commands)(UnitAction::Replant { unit_id });
        }
    }

    /// Transfer only the garrison above the receiving class's initial count,
    /// then empty the source after the receiver has applied its capacity limit.
    pub(crate) fn take_over_load(unit: u64, other: u64) {
        use crate::units::{cu_body, cu_cargo, rec};
        let (amount, population) = rec::with_unit_and_class(unit, |w, _, class| {
            let (count, pop) =
                rec::unit_in(w, other).map_or((0, 0), |u| (u.complex.mGarrisonCount, u.complex.mGarrisonPopulation));
            let initial = class.map_or(0, |c| c.fields.mInitialGarrisonCount);
            (count - initial, pop)
        })
        .unwrap_or_default();
        cu_cargo::add_garrison(&mut cu_body::game::Game::default(), unit, i64::from(amount), i64::from(population));
        crate::units::uu_cases::clear_garrison(other);
    }

    fn board(unit: u64, cargo: u64, conversion: bool) {
        crate::units::cu_cargo::load_cargo(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            cargo,
            false,
            conversion,
        );
    }

    impl<C> UbHost for Game<'_, C> {
        fn health(&self, unit: u64) -> Health {
            self.inspect_world(|w| Health::read(w, unit))
        }

        fn set_hit_points(&mut self, unit: u64, value: i32) {
            crate::units::eu_body::game::set_hit_points(unit, i64::from(value));
        }

        fn deselect(&mut self, unit: u64) {
            let source = self.placement(unit);
            crate::units::selection::deselect_unit(
                &mut crate::units::group_host::GameGroups,
                source.player,
                source.complex,
            );
        }

        fn update_group(&mut self, slot: usize, (player, unit): (u64, u64), replacement: Option<u64>) {
            use crate::units::{
                group_host::GameGroups,
                group_obj::{self, GroupHost},
            };
            let group = std::ptr::with_exposed_provenance_mut(GameGroups.player_group(player, slot as i64) as usize);
            if GameGroups.inspect(|w, _| group_obj::contains(w, group, unit)) {
                match replacement {
                    Some(new) => group_obj::add(&mut GameGroups, group, new),
                    None => group_obj::remove_unit(&mut GameGroups, group, unit),
                }
            }
        }

        fn class_media(&mut self, player: u64, unit_type: i32, request: MediaRequest) {
            crate::units::host_fwd::player_class_media(player, unit_type, request);
        }

        fn create(&mut self, request: Creation) -> u64 {
            crate::units::uck_dispatch::game::create_unit(
                request.class,
                0,
                request.tile,
                request.player,
                request.foundation,
            ) as u64
        }

        fn swap_queues(&mut self, unit: u64, new: u64) -> (u64, bool) {
            self.edit_world(|world| {
                let old = Placement::read(world, unit).complex;
                let first_part = Placement::read(world, old).previous == 0;
                let cell = std::cell::RefCell::new(world);
                crate::app::active::Lists::InWorld(&cell).queue_swap(old, new);
                (old, first_part)
            })
        }

        fn reset_production(&mut self, unit: u64) {
            use crate::units::{
                cu_body, cu_misc,
                cu_records::{Change, Field},
                cu_small, cu_world,
            };
            let mut host = cu_body::game::Game::default();
            cu_small::clear_all_goal_queues(&mut host, unit);
            cu_world::clear_production(&mut host, unit);
            cu_misc::play_effect(&mut host, unit, TECH_NONE);
            self.step_unit(unit, |mut step| step.change(Change::Field(Field::ProductionTime(0))));
        }

        fn drop_unsuited_goals(&mut self, unit: u64) {
            crate::units::goals::ee_units_unit_drop_unsuited_goals(unit, 0);
        }
        fn remove(&mut self, unit: u64, reason: Removal) {
            crate::units::unit_calls::game::kill(
                unit,
                false,
                reason == Removal::Replaced,
                reason == Removal::Converted,
            );
        }

        fn reset_stats(&mut self, player: u64, series: i32) {
            crate::units::player_stats::series(player, series).raise(1);
        }

        fn lower_death_stat(&mut self, unit: u64) -> Option<i32> {
            let series = crate::units::player_rest::game::ee_units_dead_unit_statistic(unit);
            if series == 0 {
                return None;
            }
            crate::units::player_stats::series(self.placement(unit).player, series).lower(1);
            Some(series)
        }

        fn energy_wall(&mut self, unit: u64, gate: bool) {
            use crate::game_ids::EEGraphicEffectID;
            use crate::units::{uc_body, uu_cases};
            let id = if gate {
                EEGraphicEffectID::kGraphicEffectSpaceGateEnergyWall
            } else {
                EEGraphicEffectID::kGraphicEffectSpaceWallEnergyWall
            };
            let target = self.inspect_world(|w| uu_cases::Attachment::capture(w, unit));
            let created = target.create(id, false);
            if !created.handle.is_none() {
                target.commit(self, uc_body::UnitEdit::FireEffect(created.handle.0));
            }
        }

        fn add_unseen(&mut self, unit: u64) {
            use crate::units::dm_body;
            dm_body::add_for_unseen_unit(&mut dm_body::game::Game::for_optional_owner(self.owner), unit);
        }

        fn pay(&mut self, player: u64, class: u64) {
            let tech = self.inspect_world(|w| ClassSummary::in_world(w, class).technology);
            crate::units::host_fwd::pay_class_tech(player, i64::from(tech));
        }
        fn pay_placed_site(&mut self, unit: u64) {
            self.step_unit(unit, |step| step.pay_placed_site());
        }

        fn start_action(&mut self, unit: u64, action: i64) {
            crate::units::uai_fwd_view::start_action(unit, action);
        }
        fn action_changed(&mut self, class: u64, unit: u64) {
            match self.owner {
                Some(owner) => crate::units::uck_kinds::game::action_for_owner(owner, class, unit),
                None => crate::units::uai_fwd_view::action_changed(class, unit),
            }
        }
        fn assign_farm(&mut self, worker: u64, farm: u64, gather: bool) {
            use crate::units::{goal_calls, goals};
            let goal = if gather {
                goal_calls::gather(false, farm, 0)
            } else {
                goal_calls::build(false, self.placement(farm).player, farm)
            };
            goals::ee_units_unit_set_goal(worker, goal, false, 0);
        }
        fn attack_target(&self, goal: u64) -> u64 {
            let target = crate::combat::goal_attack::ee_combat_attack_of(goal).target;
            self.inspect_world(|w| {
                crate::units::rec::UnitKey::ComplexOf(target).resolve(w).map_or(0, |(_, u)| u.as_handle())
            })
        }
        fn replace_goal_target(&mut self, goal: u64, [old, new]: [u64; 2]) {
            crate::units::goal_calls::ee_units_goal_call3(
                crate::units::rust_goal::GoalAction::ReplaceUnit,
                goal,
                (old, new),
                [0, 0, 0],
            );
        }
        fn reset_path(&mut self, unit: u64) {
            use crate::units::{cu_body, cu_world, eu_more::record::UnitEdit, waypoints};
            self.edit_world(|world| UnitEdit::ClearCollisionCount.apply_in(world, unit));
            cu_world::set_blocking_unit(&mut cu_body::game::Game::default(), unit, 0);
            self.edit_world(|world| UnitEdit::ClearCollisionState.apply_in(world, unit));
            waypoints::ee_units_waypoints_drop(unit);
        }
        fn ignore_target(&mut self, unit: u64, target: u64) {
            crate::units::cu_small::ignore_target(&mut crate::units::cu_body::game::Game::default(), unit, target);
        }
        fn search_near_old(&mut self, unit: u64, target: u64, site: TargetSite) {
            use crate::units::{player_units::UnitQuery, uu_search};
            let (publication, (target, [x, y], radius, goal)) = UnitQuery::Unit(unit)
                .read(|world, handle| {
                    (Some(crate::units::uu_search::game::SearchSource::read(world)), site.search(world, handle, target))
                })
                .unwrap_or_default();
            uu_search::game::find_new_target_screened(
                publication,
                &uu_search::TargetScreen::NearOld { target, range: 25.0 },
                goal,
                unit,
                x,
                y,
                i32::from(radius),
                1,
                0,
            );
        }
        fn target_site(&self, unit: u64) -> TargetSite {
            crate::units::player_units::UnitQuery::Unit(unit)
                .read(TargetSite::read)
                .unwrap_or(TargetSite::Single([0; 2]))
        }
        fn can_target_part(&mut self, unit: u64, part: u64) -> bool {
            use crate::units::{cu_body, cu_small, uck_dispatch};
            !uck_dispatch::game::part_left_out(self.unit_class(part).handle, part)
                && !cu_small::is_target_ignored(&mut cu_body::game::Game::default(), unit, part, false)
        }
        fn attack_goal(&self, unit: u64) -> u64 {
            use crate::units::{goal_obj, player_units::UnitQuery};
            UnitQuery::Unit(unit)
                .read(|w, handle| {
                    let goal = w.units().get_by_handle(handle)?.complex.mActiveGoal?.to_raw();
                    (goal_obj::goal_kind_at_in(w, goal as usize)
                        == crate::unit_ids::EEUnitGoalKind::kGoalAttackUnit as u8)
                        .then_some(goal)
                })
                .flatten()
                .unwrap_or(0)
        }
        fn placement(&self, unit: u64) -> Placement {
            self.inspect_world(|w| Placement::read(w, unit))
        }
        fn player_id(&self, player: u64) -> u32 {
            self.inspect_world(|w| w.player_by_handle(player).map_or(0, crate::world::Player::raw_id))
        }
        fn tile_exists(&mut self, [x, y]: [i32; 2]) -> bool {
            self.inspect_world(|w| {
                crate::units::rec::MapSource::Active(0).select(w).is_some_and(|m| m.tile(x.into(), y.into()).is_some())
            })
        }
        fn move_to(&mut self, unit: u64, [x, y]: [i32; 2]) {
            crate::units::eu_body::game::move_to(unit, (x.into(), y.into()), true);
        }
        fn waypoint_height(&self, unit: u64) -> Option<f32> {
            let (class, [x, y, z]) = self.inspect_world(|w| {
                let u = crate::units::rec::unit_in(w, unit)?;
                let c = w.class(u.unit.mUnitClass?)?;
                if i64::from(c.fields.mDomains) & MOVEMENT_AIR == 0 {
                    return None;
                }
                Some((c.as_handle(), u.waypoints.as_deref()?.path_start()?.0))
            })?;
            Some(crate::units::ucn_noted::ee_units_ucn_height_at(class, unit, x, y, z))
        }
        fn set_height(&mut self, unit: u64, height: f32) {
            self.edit_world(|world| crate::units::eu_more::record::UnitEdit::Height(height).apply_in(world, unit));
        }

        fn visibility(&self, unit: u64, player: u64) -> u32 {
            use crate::units::player::PlayerQuery;
            crate::units::host_fwd::Visibility(unit).query(player)
        }

        fn calamity_cast(&self, unit: u64) -> Option<Cast> {
            use crate::units::{goal_calls, host_fwd, rust_goal::GoalAction, tech_cases};
            let goal = host_fwd::calamity_goal(unit);
            let mut target = [0.; 3];
            goal_calls::ee_units_goal_point(GoalAction::Location, goal, 0, &mut target, true);
            let tech_cases::Caster { origin, class, .. } =
                tech_cases::Caster::read(unit, goal_calls::calamity_type(goal))?;
            let range = class.map_or(0, |row| row.range as u32);
            Some(Cast { target, origin, range })
        }

        fn resource_neighbors(&mut self, unit: u64) -> Option<(Vec<u64>, f32)> {
            let mut tiles = Vec::new();
            if !crate::units::uu_ffi::resource_spots_if(unit, &mut tiles, |world| !world.shared.shutting_down()) {
                return None;
            }
            let mut units = Vec::new();
            let stream = crate::units::uu_ffi::units_on(&tiles, &mut units);
            // The random draw is required even when the list is empty.
            let random = stream.generate();
            Some((units, random))
        }

        fn waiting_resource(&mut self, unit: u64) -> Option<(u64, u64)> {
            use crate::units::{gather, goal_obj, player_units::UnitQuery, script};
            UnitQuery::Unit(unit).read(|w, handle| {
                let u = w.units().get_by_handle(handle)?;
                let complex = w.units().get(u.unit.mComplexUnit?)?;
                const WAIT_FOR_OPEN_POSITION: u32 = 4026;
                if script::command_kind(w, complex.complex.mCommand) != WAIT_FOR_OPEN_POSITION {
                    return None;
                }
                let goal = complex.complex.mGoalState?.to_raw();
                if goal_obj::goal_kind_at_in(w, goal as usize) != crate::unit_ids::EEUnitGoalKind::kGoalGather as u8 {
                    return None;
                }
                Some((complex.as_handle(), gather::resource_of_in(w, goal)))
            })?
        }

        fn production_classes(&self, player: u64, class: u64) -> (i32, Vec<u32>) {
            use crate::units::player::PlayerQuery;
            Producers(class).query(player)
        }

        fn append_units(&mut self, player: u64, unit_type: u32, units: &mut Vec<u64>) -> bool {
            let Some(pid) = crate::units::player::with_player(player, |pl| pl.raw_id() as i32) else {
                units.clear();
                return false;
            };
            crate::units::uu_ffi::player_units_of_type(unit_type as i32, pid, units) > 0
        }

        fn replace_research(&mut self, unit: u64, [old, new]: [i32; 2]) {
            use crate::units::rec::UnitKey;
            if let Some(complex) = self.inspect_world(|w| {
                UnitKey::ComplexOf(unit).resolve(w).and_then(|(_, u)| (u.unit.mHitPoints > 0).then(|| u.as_handle()))
            }) {
                crate::units::cu_cargo::replace_research(
                    &mut crate::units::cu_body::game::Game::default(),
                    complex,
                    i64::from(old),
                    i64::from(new),
                );
            }
        }

        fn tech_available(&self, player: u64, technology: i64) -> bool {
            crate::units::tech_cases::tech_available(player, technology)
        }

        fn unload_last(&mut self, container: u64) -> Option<u64> {
            const OFF_MAP: [[f32; 4]; 4] =
                [[1.0, 0.0, 0.0, -10000.0], [0.0, 1.0, 0.0, -10000.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
            let count = self
                .inspect_world(|w| crate::units::rec::unit_in(w, container).map(|u| u.complex.mCargo.len() as u32))?;
            let index = count.checked_sub(1)?;
            Some(crate::units::cu_body::game::unload_cargo_at_matrix(container, i64::from(index), &OFF_MAP))
        }

        fn clear_garrison(&mut self, unit: u64) {
            crate::units::uu_cases::clear_garrison(unit);
        }
        fn damage_pair(&self, transfer: DamageTransfer) -> Option<DamageEffect> {
            let (source, target, effects, provider) = crate::units::player_units::UnitQuery::Unit(transfer.unit)
                .read(|world, _| {
                    let class = |key| {
                        world
                            .units()
                            .get_by_handle(key)
                            .and_then(|u| u.unit.mUnitClass)
                            .and_then(|id| world.class(id))
                            .map(ClassSummary::read)
                            .unwrap_or_default()
                    };
                    let (source, target) = transfer.sources(class, |key| Health::read(world, key).built)?;
                    Some((source, target, world.shared.graphic_effects.clone(), world.shared.effects))
                })??;
            let threshold = effects.active_fields(source.raw() as u64).map_or(0., |f| f.mParam2);
            Some(DamageEffect { provider, graphic: target, threshold })
        }
        fn create_damage_effect(
            &mut self,
            provider: crate::world::effects::Provider,
            unit: u64,
            effect: GraphicEffectHandle,
        ) {
            crate::units::host_fwd::create_unit_effect(provider, unit, effect.raw() as u64, false);
        }
        fn unit_class(&self, unit: u64) -> ClassSummary {
            self.inspect_world(|w| {
                crate::units::rec::unit_in(w, unit)
                    .and_then(|u| w.class(u.unit.mUnitClass?))
                    .map(ClassSummary::read)
                    .unwrap_or_default()
            })
        }
        fn class(&self, handle: u64) -> ClassSummary {
            self.inspect_world(|w| ClassSummary::in_world(w, handle))
        }
        fn class_at(&self, unit_type: i64) -> ClassSummary {
            self.inspect_world(|w| {
                ClassSummary::slot(unit_type).map(|slot| ClassSummary::in_world(w, slot)).unwrap_or_default()
            })
        }
        fn next_complex_link(&mut self, player: u64, previous: u64) -> Option<(u64, u64)> {
            crate::units::player_units::UnitQuery::Next { player, previous }
                .read(|w, unit| (unit != 0).then(|| (unit, complex_in(w, unit))))
                .flatten()
        }

        fn pending_complex(&mut self, player: u64, index: usize) -> Option<u64> {
            crate::units::player_units::UnitQuery::Pending { player, index }.read(complex_in)
        }

        fn raise_max_hp(&mut self, upgrade: u64, factor: f32) -> Option<f32> {
            use crate::units::uu_cases::Updates;
            self.lifecycle.upgrade_max_hp(upgrade, factor)
        }

        fn upgradeable_hp(&self, unit: u64, unit_type: u32) -> Option<i32> {
            self.inspect_world(|w| {
                let u = crate::units::rec::unit_in(w, unit)?;
                let class = u.unit.mUnitClass.and_then(|id| w.class(id));
                let foundation =
                    u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT && u.complex.mIsFoundation;
                let hp = u.unit.mHitPoints;
                (class.map_or(0, |c| c.fields.mUnitType) == unit_type && hp > 0 && !foundation).then_some(hp)
            })
        }

        fn closest_tile(&mut self, point: [f32; 3]) -> [i32; 2] {
            let (_, x, y) = crate::terrain::ground::closest_tile(point);
            [x, y]
        }
        fn set_transform(&mut self, unit: u64, matrix: &[[f32; 4]; 4], update_tiles: bool) {
            if update_tiles {
                crate::units::u12a_small::game::set_transformation_of(unit, matrix, true);
            } else {
                use crate::units::uc_body::{EditTarget, UnitEdit};
                EditTarget::Direct(unit).edit(self, UnitEdit::Transform(*matrix));
            }
        }

        fn location_matrix(&mut self, unit: u64) -> [[f32; 4]; 4] {
            crate::units::host_fwd::unit_transform(unit)
        }
        fn target_search(&mut self, unit: u64, tile: Option<[i32; 2]>, scale: f32) -> Option<TargetSearch> {
            self.inspect_world(|world| {
                let u = crate::units::rec::unit_in(world, unit)?;
                let class = u.unit.mUnitClass.and_then(|id| world.class(id));
                TargetProfile::read(world, u, class).search(tile, scale, |player, area| {
                    let Some((table, size)) =
                        crate::world::WorldView::from_world(world).and_then(|w| w.influence_table())
                    else {
                        return false;
                    };
                    influence_rect(area, size).is_some_and(|rect| table.sum_others_value(player, rect) > 0)
                })
            })
        }
        fn search_regions(
            &mut self,
            unit: u64,
            [bottom, left, right, top]: [i32; 4],
            tile: [i32; 2],
            scale: f32,
        ) -> u64 {
            crate::units::uu_search::game::ee_units_sr_search_target(unit, [left, top, right, bottom], tile, scale)
        }
        fn search_list(&mut self, unit: u64, [x, y]: [i32; 2]) -> u64 {
            crate::units::uu_search::game::ee_units_sr_search_along_list(unit, x, y, 1.)
        }
    }

    /// Resolve the launch point, continent and destination in gameplay order. The
    /// pitch evaluation may re-enter the simulation, so read the wall flags afterwards.
    pub(crate) fn can_ballistic_hit(unit: u64, target: u64) -> bool {
        use crate::units::{cu_body, cu_world, rec, uu_fill, uu_line};
        let mut tag = [0.; 3];
        uu_fill::game::ee_units_lf_attach_point(unit, &mut tag);
        if cu_world::is_on_other_continent_than(&mut cu_body::game::Game::default(), unit, target) {
            return false;
        }
        let mut drop = [0.; 3];
        crate::combat::cg_query::ee_units_cgq_find_drop_location(unit, target, &mut drop);
        let stats = rec::with_unit(unit, |u| crate::ids::StatsHandle::opt_u64(u.unit.mStats)).unwrap_or(0);
        if uu_fill::game::ee_units_lf_ballistic_pitch(unit, stats, tag, drop, &mut 0.) == 0 {
            return false;
        }
        let over = rec::with_unit_and_class(unit, |w, u, c| {
            c.is_some_and(|c| c.fields.mShootsHigh)
                || w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats))
                    .is_some_and(|s| s.fields.mCanFireOverWalls)
        })
        .unwrap_or(false);
        over || !uu_line::line_blocked_in_game(unit, target)
    }

    pub(crate) fn can_priest_convert(unit: u64, target: u64) -> bool {
        use crate::units::{rec, ucp_people};
        target != 0
            && rec::with_unit_class(unit, |_, class| class.fields.is_priest()).unwrap_or(false)
            && ucp_people::game::conversion(unit, target).0
    }

    /// Pack or unpack a building. Its child replacements must use the same
    /// command stream as the parent.
    pub fn replace_for_player(request: Replacement, mut commands: impl FnMut(UnitAction)) -> u64 {
        replace(&mut Game::new(&mut commands), request, true)
    }

    pub(crate) fn replace_for_owner(
        owner: &dyn crate::world::game_hooks::GameWorld,
        request: Replacement,
        mut commands: impl FnMut(UnitAction),
    ) -> u64 {
        replace(&mut Game::for_owner(owner, &mut commands), request, true)
    }

    pub(crate) fn transfer_passengers(unit: u64, container: u64) {
        move_passengers(&mut Game::new(()), 0, container, |_, cargo, _| {
            board(unit, cargo, false);
        });
    }

    /// A fresh utility operation.
    pub fn host() -> impl UbHost {
        Game::new(())
    }
}

#[cfg(test)]
#[path = "uu_body_tests.rs"]
mod tests;
