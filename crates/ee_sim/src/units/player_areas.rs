//! Town and herd membership, lifecycle and patrol transfer. Scan candidate areas
//! from the back, applying changes in the original order, and draw from the
//! simulation RNG only when a holder does not settle a multiple-herd tie.

use crate::units::player::{with_ref, EeUnitsPlayerRefs, Player, PlayerHost};
use AreaKind::{Herd, Town};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaKind {
    Town,
    Herd,
}

/// Sequences for the running game. Loading a file stages its counters on
/// the game state until StartGame publishes the new players.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AreaIds {
    pub town: i32,
    pub herd: u16,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Reservation {
    Town(u64),
    Herd { animal: i32, id: u16 },
}

pub(super) fn reserve(world: &mut crate::World, kind: AreaKind, player: u64, unit: u64) -> Option<Reservation> {
    match kind {
        Town => {
            use crate::astar::objects::PlayerArea;
            use crate::cp::town::EeTownFields;
            world.area_ids.town = world.area_ids.town.wrapping_add(1);
            let id = world.area_ids.town;
            let handle = EeTownFields::allocate(world, player);
            // A fresh town has no patrol to release. Its counters and continent are already zero.
            let town = &mut world.towns_mut().get_mut(handle).expect("new town").town;
            town.mTownID = id;
            town.mReach = 0x100;
            Some(Reservation::Town(handle))
        }
        Herd => {
            let u = world.units().get_by_handle(unit)?;
            let animal = world.class(u.unit.mUnitClass?)?.fields.mAnimalID;
            world.area_ids.herd = world.area_ids.herd.wrapping_add(1);
            Some(Reservation::Herd { animal, id: world.area_ids.herd })
        }
    }
}

const OFF_MAP: i32 = -10000;
pub(super) fn assignment_tile(tile: (i32, i32), building_x: i32, last: ee_base::math::types::Ge3DPoint) -> (i32, i32) {
    if building_x != OFF_MAP {
        return tile;
    }
    let floor = |v| ee_base::math::um::floor(v) as i32;
    (floor(last.x), floor(last.y))
}

/// Candidates are collected back to front. Search in roster order for the
/// holder's herd, drawing only if no herd contains the holder.
pub(super) fn select_herd(
    candidates: &[u64],
    holder: u64,
    mut contains: impl FnMut(u64, u64) -> bool,
    draw: impl FnOnce(i32) -> i32,
) -> u64 {
    candidates.iter().rev().copied().find(|&herd| holder != 0 && contains(herd, holder)).unwrap_or_else(|| {
        let i = draw(candidates.len() as i32 - 1);
        candidates.get(i as usize).copied().unwrap_or(0)
    })
}

/// Actions that can mutate the set of towns, herds or units must finish before
/// a new list link is resolved. The host keeps only handles between calls.
pub trait Areas {
    fn count(&self, kind: AreaKind) -> usize;
    fn at(&self, kind: AreaKind, index: usize) -> u64;
    fn town_unit(&self, unit: u64) -> bool;
    fn animal(&self, unit: u64) -> bool;
    fn can_take(&self, kind: AreaKind, area: u64, unit: u64) -> bool;
    fn herd_has(&self, herd: u64, unit: u64) -> bool;
    fn add(&mut self, kind: AreaKind, area: u64, unit: u64) -> bool;
    fn remove(&mut self, kind: AreaKind, area: u64, unit: u64);
    fn choose_herd(&mut self, unit: u64, candidates: &[u64]) -> u64;
    fn tiles(&self, area: u64) -> i32;
    fn town_contains(&self, town: u64, tile: (i32, i32)) -> bool;
    fn area_tile(&mut self, unit: u64) -> (i32, i32);
    fn assignment_tile(&self, unit: u64) -> (i32, i32);
    fn create(&mut self, kind: AreaKind, unit: u64) -> u64;
    fn publish(&mut self, area: u64);
    fn append(&mut self, kind: AreaKind, area: u64);
    fn unregister(&mut self, area: u64);
    fn erase(&mut self, kind: AreaKind, index: usize);
    fn delete(&mut self, kind: AreaKind, area: u64);
    fn merge_members(&mut self, town: u64, old: u64);
    fn group(&self, town: u64) -> u64;
    fn refresh(&mut self, town: u64);
    fn last_point(&self, group: u64) -> u64;
    fn remove_point(&mut self, group: u64, point: u64);
    fn unpatrol(&mut self, point: u64);
    fn kill(&mut self, point: u64);
    fn queue_kill(&mut self, point: u64);
    fn retain(&mut self, group: u64);
    fn release(&mut self, group: u64);
    fn next_patrol(&self, previous: u64) -> Option<(u64, u64)>;
    fn patrol_group(&self, goal: u64) -> u64;
    fn set_patrol(&mut self, goal: u64, group: u64);

    fn new_area(&mut self, kind: AreaKind, unit: u64) -> bool {
        let area = self.create(kind, unit);
        if area == 0 {
            return false;
        }
        self.publish(area);
        let added = self.add(kind, area, unit);
        if added {
            self.append(kind, area);
        } else {
            self.delete(kind, area);
        }
        added
    }
    fn remove_area(&mut self, kind: AreaKind, index: usize) {
        let area = self.at(kind, index);
        self.unregister(area);
        self.erase(kind, index);
        self.delete(kind, area);
    }
    fn merge(&mut self, town: u64, old: u64) -> u64 {
        self.merge_members(town, old);
        self.unregister(old);
        let Some(index) = (0..self.count(Town)).find(|&i| self.at(Town, i) == old) else { return 0 };
        self.erase(Town, index);
        let group = self.group(old);
        if group != 0 {
            loop {
                let point = self.last_point(group);
                if point == 0 {
                    break;
                }
                self.remove_point(group, point);
                self.unpatrol(point);
                self.kill(point);
                self.queue_kill(point);
            }
            self.retain(group);
        }
        self.delete(Town, old);
        group
    }
    fn repatrol(&mut self, town: u64, old: &[u64]) {
        let group = self.group(town);
        if group == 0 {
            return;
        }
        let mut previous = 0;
        while let Some((unit, goal)) = self.next_patrol(previous) {
            previous = unit;
            let current = self.patrol_group(goal);
            if current != 0 && old.contains(&current) {
                self.set_patrol(goal, group);
            }
        }
        for &g in old {
            self.release(g);
        }
    }
    fn ensure_patrol(&mut self, town: u64) {
        if self.group(town) == 0 {
            self.refresh(town);
        }
    }
}

impl<'a, H: PlayerHost + ?Sized> Player<'a, H> {
    /// unit `x`'s complex unit (0: none)
    fn complex_of(&mut self, x: u64) -> crate::units::player_units::EeUnitsPlayerUnit {
        self.h.unit_info(x)
    }

    /// `EEPlayer::AddUnitToTown`: a town building joins the only town that can take it, a new town when none can,
    /// or the largest of several after it merged the others (their patrols' units moving to its patrol group).
    pub fn add_unit_to_town(&mut self, unit: u64) -> bool {
        if !self.h.areas().town_unit(unit) {
            return false;
        }
        self.h.areas().area_tile(unit);
        let mut towns = Vec::new();
        for i in (0..self.h.areas().count(Town)).rev() {
            let town = self.h.areas().at(Town, i);
            if self.h.areas().can_take(Town, town, unit) {
                towns.push(town);
            }
        }
        match towns.len() {
            0 => self.h.areas().new_area(Town, unit),
            1 => self.h.areas().add(Town, towns[0], unit),
            n => {
                let mut town = towns[n - 1];
                let mut size = self.h.areas().tiles(town);
                for &other in towns[..n - 1].iter().rev() {
                    let other_size = self.h.areas().tiles(other);
                    if size < other_size {
                        town = other;
                        size = other_size;
                    }
                }
                let mut old_groups = Vec::new();
                for &other in towns.iter().rev() {
                    if other == town {
                        continue;
                    }
                    let group = self.h.areas().merge(town, other);
                    if group != 0 {
                        old_groups.push(group);
                    }
                }
                let result = self.h.areas().add(Town, town, unit);
                if !old_groups.is_empty() {
                    self.h.areas().repatrol(town, &old_groups);
                }
                result
            }
        }
    }

    /// `EEPlayer::AddUnitToHerd`: a herd animal on the map joins (unless a herd holds it already) a new herd when
    /// none can take it, the only one that can, or of several the one holding its holder, else one at random.
    pub fn add_unit_to_herd(&mut self, unit: u64) -> bool {
        if !self.h.areas().animal(unit) {
            return false;
        }
        let mut herds = Vec::new();
        for i in (0..self.h.areas().count(Herd)).rev() {
            let herd = self.h.areas().at(Herd, i);
            if self.h.areas().can_take(Herd, herd, unit) {
                herds.push(herd);
            }
            if self.h.areas().herd_has(herd, unit) {
                return true;
            }
        }
        match herds.len() {
            0 => self.h.areas().new_area(Herd, unit),
            1 => self.h.areas().add(Herd, herds[0], unit),
            _ => {
                let herd = self.h.areas().choose_herd(unit, &herds);
                self.h.areas().add(Herd, herd, unit)
            }
        }
    }

    /// `EEPlayer::RemoveUnitFromHerd`: out of every herd holding it; a herd left without tiles is dropped.
    pub fn remove_unit_from_herd(&mut self, unit: u64) {
        if !self.h.areas().animal(unit) {
            return;
        }
        for i in (0..self.h.areas().count(Herd)).rev() {
            let herd = self.h.areas().at(Herd, i);
            if self.h.areas().herd_has(herd, unit) {
                self.h.areas().remove(Herd, herd, unit);
                if self.h.areas().tiles(herd) == 0 {
                    self.h.areas().remove_area(Herd, i);
                }
            }
        }
    }

    /// `EEPlayer::RemoveUnitFromTown`: a town building out of every town containing its area tile; a town left
    /// without tiles is dropped.
    pub fn remove_unit_from_town(&mut self, unit: u64) {
        if !self.h.areas().town_unit(unit) {
            return;
        }
        let tile = self.h.areas().area_tile(unit);
        for i in (0..self.h.areas().count(Town)).rev() {
            let town = self.h.areas().at(Town, i);
            if self.h.areas().town_contains(town, tile) {
                self.h.areas().remove(Town, town, unit);
                if self.h.areas().tiles(town) == 0 {
                    self.h.areas().remove_area(Town, i);
                }
            }
        }
    }

    /// `EEPlayer::AssignHerds`: every herd animal on the map that no herd holds, from the last, into a herd.
    pub fn assign_herds(&mut self) {
        let mut units = Vec::new();
        let mut previous = 0;
        while let Some((x, unit)) = self.h.next_unit_info(previous) {
            previous = x;
            let c = unit.complex;
            if c != 0 && self.h.areas().animal(c) {
                let mut found = false;
                for i in (0..self.h.areas().count(Herd)).rev() {
                    let herd = self.h.areas().at(Herd, i);
                    found = self.h.areas().herd_has(herd, c);
                    if found {
                        break;
                    }
                }
                if !found {
                    units.push(c);
                }
            }
        }
        for &c in units.iter().rev() {
            self.add_unit_to_herd(c);
        }
    }

    /// `EEPlayer::AssignTowns`: every land building outside a container whose tile no town contains, from the last,
    /// into a town; then every town without a patrol group gets one.
    pub fn assign_towns(&mut self) {
        let mut units = Vec::new();
        let mut previous = 0;
        while let Some((x, u)) = self.h.next_unit_info(previous) {
            previous = x;
            let c = u.complex;
            if c != 0 {
                let cu = self.complex_of(c);
                if cu.land_building && cu.container == 0 {
                    let tile = self.h.areas().assignment_tile(x);
                    if tile.0 != OFF_MAP {
                        let mut found = false;
                        for i in (0..self.h.areas().count(Town)).rev() {
                            let town = self.h.areas().at(Town, i);
                            found = self.h.areas().town_contains(town, tile);
                            if found {
                                break;
                            }
                        }
                        if !found {
                            units.push(c);
                        }
                    }
                }
            }
        }
        for &c in units.iter().rev() {
            self.add_unit_to_town(c);
        }
        for k in (0..self.h.areas().count(Town)).rev() {
            let town = self.h.areas().at(Town, k);
            if town != 0 {
                self.h.areas().ensure_patrol(town);
            }
        }
    }
}

impl EeUnitsPlayerRefs {
    pub fn assign_herds(&self) {
        with_ref(self, |p| p.assign_herds());
    }
    pub fn assign_towns(&self) {
        with_ref(self, |p| p.assign_towns());
    }
}

#[cfg(test)]
#[path = "player_areas_tests.rs"]
mod tests;
