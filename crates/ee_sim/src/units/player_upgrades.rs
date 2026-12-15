//! Player-owned upgrades and class queries. The world owns the backing
//! classes and upgrades, including staged players during a reload.

/// The number of slots (the vector's `size()`).
pub fn slots(player: u64) -> usize {
    crate::units::player::with_player(player, |p| p.objects.upgrades.len()).unwrap_or(0)
}

/// `mUnitClassUpgrades[i]`, or zero for a missing slot.
pub fn at(player: u64, i: usize) -> u64 {
    crate::units::player::with_player(player, |p| p.objects.upgrades.get(i).copied().unwrap_or(0)).unwrap_or(0)
}

/// `mUnitClassUpgrades.resize(n)`: the first entries kept, the new ones null (`Reset`).
pub fn resize(player: u64, n: usize) {
    crate::units::player::with_player_mut(player, |p| p.objects.upgrades.resize(n, 0));
}

/// `mUnitClassUpgrades.clear()` (the upgrades themselves deleted before).
pub fn clear(player: u64) {
    crate::units::player::with_player_mut(player, |p| p.objects.upgrades.clear());
}

/// The player's upgrade of unit class `class` (`GetUpgrade`; 0 past the vector or for none): EETechTree.cpp's
/// `TkUpgrade`.
pub fn upgrade(player: u64, class: i64) -> u64 {
    usize::try_from(class).map_or(0, |c| at(player, c))
}

/// A save can refer to a hole in the class table. Bounds alone gate the
/// player's upgrade, while class presence gates media and definition reads.
pub(super) struct ClassSlot {
    pub count: usize,
    pub handle: u64,
    pub details: Option<(u32, i32)>,
    pub(super) upgrade: u64,
}

pub(super) struct SlotAt(pub usize);

impl PlayerQuery for SlotAt {
    type Output = ClassSlot;
    fn read(self, world: &crate::World, player: u64) -> ClassSlot {
        let index = self.0;
        let table = world.unit_classes();
        let count = table.len();
        let class = u16::try_from(index).ok().and_then(|id| table.get(crate::ids::ClassId::new(id)));
        let upgrade = if player != 0 && index < count {
            world.player_by_handle(player).and_then(|p| p.objects.upgrades.get(index)).copied().unwrap_or(0)
        } else {
            0
        };
        ClassSlot {
            count,
            handle: class.map_or(0, crate::world::UnitClass::as_handle),
            details: class.map(|c| (c.fields.mUnitType, c.fields.mIsComplex)),
            upgrade,
        }
    }
}

use super::player::{Class, Improvement, PlayerQuery};

/// ResearchAll skips empty class slots, but still drops queued improvements
/// for classes without a player upgrade. Resolve both from the same world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResearchClass {
    pub index: usize,
    pub class: u64,
    pub upgrade: u64,
}

struct NextResearch(usize);
impl PlayerQuery for NextResearch {
    type Output = Option<ResearchClass>;

    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let table = world.unit_classes();
        let (index, class) = (self.0..table.len()).find_map(|i| Some((i, table.handle_at(i)?)))?;
        let upgrade = world.player_by_handle(player).and_then(|p| p.objects.upgrades.get(index)).copied().unwrap_or(0);
        Some(ResearchClass { index, class, upgrade })
    }
}

pub fn next_research_class(player: u64, start: usize) -> Option<ResearchClass> {
    NextResearch(start).query(player)
}

/// Resume a player's upgrade walk after a health change. Player slots and
/// the class table can change while the game applies the previous factor.
#[derive(Debug, Clone, Copy)]
pub struct HealthUpgrade {
    pub index: usize,
    pub upgrade: u64,
    pub unit_type: u32,
    pub factor: f32,
}

struct NextUpgrade(usize);
impl NextUpgrade {
    fn find(self, world: &crate::World, player: u64) -> Option<(usize, u64, Option<crate::ids::ClassId>)> {
        let upgrades = &world.player_by_handle(player)?.objects.upgrades;
        upgrades
            .iter()
            .take(world.class_count())
            .enumerate()
            .skip(self.0)
            .find_map(|(index, &handle)| Some((index, handle, world.upgrade(handle)?.class_id())))
    }
}

impl PlayerQuery for NextUpgrade {
    type Output = Option<HealthUpgrade>;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let (index, upgrade, class) = self.find(world, player)?;
        let unit_type = class.map_or(0, |id| u32::from(id.raw()));
        let factor = super::player_civ::variant_factor(world, unit_type);
        Some(HealthUpgrade { index, upgrade, unit_type, factor })
    }
}

pub fn next_upgrade(player: u64, start: usize) -> Option<HealthUpgrade> {
    NextUpgrade(start).query(player)
}

/// Keep only identifiers across a loader callback. The unit type for
/// unloading is read afterwards from the original upgrade, as in LoadAllClassMedia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadedClass {
    pub index: usize,
    pub stats: u64,
    pub class: u64,
}

pub(super) struct RecordLoadedClass {
    pub player: u64,
    pub media: LoadedClass,
}
impl RecordLoadedClass {
    pub fn record(self, world: &mut crate::World) {
        let kind = world
            .upgrade(self.media.stats)
            .and_then(|u| world.class(u.class_id()?))
            .map_or(0, |class| class.fields.mUnitType as u64);
        let lists = world
            .player_by_handle_mut(self.player)
            .and_then(|p| p.lists.as_deref_mut())
            .expect("live player for mLists");
        // SoundClasses holds plain type ids, with no retain or deduplication.
        lists[super::player_lists::PlayerList::SoundClasses].push(kind);
    }
}
#[cfg(not(test))]
impl super::player_native::PlayerMutation for RecordLoadedClass {
    type Output = ();
    fn apply_in(self, w: &mut crate::World) {
        self.record(w)
    }
}

/// Returns the next slot with live media. Re-enter at the following index
/// after a media callback since the callback can change the table.
pub(super) struct LoadedMedia(pub usize);
impl PlayerQuery for LoadedMedia {
    type Output = Option<LoadedClass>;
    fn read(self, w: &crate::World, player: u64) -> Self::Output {
        let upgrades = &w.player_by_handle(player)?.objects.upgrades;
        let end = w.unit_classes().len().min(upgrades.len());
        upgrades.get(self.0..end)?.iter().enumerate().find_map(|(i, &stats)| {
            let upgrade = w.upgrade(stats)?;
            if upgrade.fields.mMediaCount == 0 {
                return None;
            }
            let class = upgrade.class_id().and_then(|id| w.class(id)).map_or(0, crate::world::UnitClass::as_handle);
            Some(LoadedClass { index: self.0 + i, stats, class })
        })
    }
}

pub(super) struct MissingMedia {
    pub class: i32,
    pub buttons: bool,
}
impl PlayerQuery for MissingMedia {
    type Output = Option<Vec<u8>>;
    fn read(self, w: &crate::World, player: u64) -> Self::Output {
        let index = self.class as u32 as usize;
        let slot = SlotAt(index).read(w, player);
        if slot.upgrade == 0 {
            return None;
        }
        let count = w.upgrade(slot.upgrade).map_or(0, |up| {
            if self.buttons {
                up.fields.mButtonLoadCount
            } else {
                up.fields.mMediaCount
            }
        });
        if count != 0 {
            return None;
        }
        let name = w.unit_classes().by_handle(slot.handle).map_or(&[][..], |c| c.name_str().as_bytes());
        let id = w.player_by_handle(player)?.raw_id();
        Some(super::player_rest::media_warning(name, self.buttons, id))
    }
}

/// Lookup by class table position. The linked class of an upgrade may differ
/// from this class during reload, so the two are resolved independently.
pub(crate) struct ClassAt(pub usize);
impl PlayerQuery for ClassAt {
    type Output = Option<Class>;
    fn read(self, w: &crate::World, _: u64) -> Self::Output {
        let class = w.class(crate::ids::ClassId::new(self.0.try_into().ok()?))?;
        let f = &class.fields;
        Some(Class {
            handle: class.as_handle(),
            tech: f.mTechnology,
            weight: f.mWeight as i64,
            population: f.mWeight,
            teleporter: f.mUnitType == 0x313,
            hero: f.mAIKind == 0x1b,
            improvements: class.links.mImprovements.raw() != 0,
        })
    }
}

/// End of upgrades and an empty slot are distinct during a wonder scan.
pub(crate) struct UpgradeAt(pub usize);
impl PlayerQuery for UpgradeAt {
    type Output = Option<Option<u32>>;
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        let up = *w.player_by_handle(p)?.objects.upgrades.get(self.0)?;
        Some(w.upgrade(up).and_then(|u| w.class(u.class_id()?)).map(|c| c.fields.mUnitType))
    }
}

pub(crate) struct UpgradeStats(pub usize);
impl PlayerQuery for UpgradeStats {
    type Output = Option<[i32; 4]>;
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        let class = w.class(crate::ids::ClassId::new(self.0.try_into().ok()?))?;
        let u = w.upgrade(*w.player_by_handle(p)?.objects.upgrades.get(self.0)?)?;
        Some([class.fields.mFlightTime, u.fields.mFlightTime, u.fields.mPower, u.fields.mMaxHitPoints])
    }
}

pub(crate) struct UpgradeLevel(pub u32, pub i32);
impl PlayerQuery for UpgradeLevel {
    type Output = Option<i32>;
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        w.class(crate::ids::ClassId::new(self.0.try_into().ok()?))?;
        let up = w.upgrade(*w.player_by_handle(p)?.objects.upgrades.get(self.0 as usize)?)?;
        Some(up.levels.get(self.1 as usize).copied().unwrap_or(0))
    }
}

/// Table data is read after releasing the world. Only the linked class
/// determines upgrade eligibility.
pub(crate) struct Quote(pub u32, pub i32);
impl PlayerQuery for Quote {
    type Output = Option<(usize, Improvement)>;
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        let class = w.class(crate::ids::ClassId::new(self.0.try_into().ok()?))?;
        let up = w.upgrade(*w.player_by_handle(p)?.objects.upgrades.get(self.0 as usize)?)?;
        let can = up
            .class_id()
            .and_then(|id| w.class(id))
            .is_some_and(|linked| super::improve::ee_units_improve_can_upgrade_class(&linked.fields, self.1));
        Some((
            class.links.mImprovements.raw(),
            Improvement {
                can_upgrade: can,
                cost: super::improve::cost(self.1),
                total: up.total_cost,
                level: up.levels.get(self.1 as usize).copied().unwrap_or(0),
                ..Default::default()
            },
        ))
    }
}

impl Improvement {
    pub(crate) fn priced(
        mut self,
        index: usize,
        table: Option<&ee_data::tables::EeDataUpgradeFields>,
        limit: i32,
    ) -> Self {
        self.points_max = limit;
        self.max_level = table.map_or(0, |t| t.mMaxLevel);
        if let Some(f) = table.and_then(|t| t.mFactors.get(index)) {
            self.step = if index == 12 { 0. } else { f.mOffset };
            self.factor = f.mScale;
        }
        self
    }
}

pub(crate) struct Production {
    pub source: u64,
    pub made: usize,
}
impl PlayerQuery for Production {
    type Output = Option<(u64, u64, u64)>;
    fn read(self, w: &crate::World, _: u64) -> Self::Output {
        let unit = super::rec::unit_in(w, self.source)?;
        Some((
            w.class(unit.unit.mUnitClass?)?.as_handle(),
            w.units().handle_of_opt(unit.unit.mComplexUnit),
            w.unit_classes().handle_at(self.made).unwrap_or(0),
        ))
    }
}

pub(crate) struct UnitTechnology(pub u64);
impl PlayerQuery for UnitTechnology {
    type Output = Option<(Option<crate::ids::TechTreeId>, i32)>;
    fn read(self, w: &crate::World, _: u64) -> Self::Output {
        let unit = super::rec::unit_in(w, self.0)?;
        let owner = w.player_handle(unit.rts.mPlayer?);
        Some((w.player_by_handle(owner)?.objects.mTechnologies, w.class(unit.unit.mUnitClass?)?.fields.mTechnology))
    }
}

pub(crate) struct UpgradeLink(pub usize);
impl PlayerQuery for UpgradeLink {
    type Output = (u64, Option<crate::ids::ClassId>);
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        let handle = w.player_by_handle(p).and_then(|p| p.objects.upgrades.get(self.0)).copied().unwrap_or(0);
        let kind = w.upgrade(handle).and_then(|u| u.links.mUnitClass);
        (handle, kind)
    }
}

/// Resolve a unit, class and player together. The reload's explicit player
/// can be staged alongside a different player occupying its numbered slot.
pub(super) fn class_upgrade_in(world: &crate::World, unit: u64, player: u64) -> Option<u64> {
    let u = crate::units::rec::unit_in(world, unit)?;
    let class = u.unit.mUnitClass?;
    let ty = world.class(class)?.fields.mUnitType as usize;
    let owner = if player == 0 { crate::units::rec::player_handle_in(world, u.rts.mPlayer) } else { player };
    Some(world.player_by_handle(owner).and_then(|p| p.objects.upgrades.get(ty)).copied().unwrap_or(0))
}

/// Health scales with the owning player's upgrade, including a staged
/// player whose world slot still contains the previous game.
pub(super) fn max_hit_points_in(world: &crate::World, unit: u64) -> Option<i32> {
    let handle = class_upgrade_in(world, unit, 0)?;
    Some(world.upgrade(handle)?.fields.mMaxHitPoints)
}

/// During reload use the owner supplied to Init, before it replaces the
/// previous player in the world's slot.
pub(super) fn assign_stats_in(world: &mut crate::World, unit: u64, owner: u64) -> Option<()> {
    let upgrade = class_upgrade_in(world, unit, owner)?;
    crate::units::rec::unit_mut_in(world, unit)?.unit.mStats = crate::ids::StatsHandle::from_u64(upgrade);
    Some(())
}

/// The class remains usable before its player upgrade is installed.
#[derive(Default)]
pub(crate) struct Launcher {
    pub unit_type: u64,
    pub pitch: f32,
    pub speed: Option<f32>,
}

pub(crate) fn launcher_in(world: &crate::World, unit: u64) -> Option<Launcher> {
    let u = crate::units::rec::unit_in(world, unit)?;
    let class = world.class(u.complex.mLauncherClass?)?;
    let kind = class.fields.mUnitType;
    let owner = crate::units::rec::player_handle_in(world, u.rts.mPlayer);
    let speed = world
        .player_by_handle(owner)
        .and_then(|player| player.objects.upgrades.get(kind as usize))
        .and_then(|handle| world.upgrade(*handle))
        .map(|upgrade| upgrade.fields.mLaunchSpeed);
    Some(Launcher { unit_type: u64::from(kind), pitch: class.fields.mLaunchPitch, speed })
}

#[cfg(test)]
#[path = "player_upgrades_tests.rs"]
mod tests;
