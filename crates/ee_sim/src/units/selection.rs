//! A player's selection (the groups lane, round 1): `EEPlayer`'s selection members (EEPlayer.cpp: UpdateSelection,
//! TrySelectUnit, SelectUnit, SelectUnits, AddUnitToSelectedGroup, AddUnitsToSelectedGroup,
//! AddAndRemoveUnitsFromSelectedGroup, RemoveUnitFromSelectedGroup, DeselectUnit, PlayAcknowledgement) over the
//! group objects (group_obj.rs) and [`SelectionHost`]: the player's units by id, the class's selectable test, the
//! doppelgangers, the selection's sounds, the viewed unit and the acknowledgement's timing. The player's "active"
//! selection (`mActiveGroup`, an `EESelectedGroup`) is the one these members change; `mSelectedGroup` is the network
//! selection.

use crate::units::group_obj::{self as go, GroupHost, GroupRecords, G};

/// The C++ the selection's bodies call beyond the groups'.
pub trait SelectionHost: GroupHost {
    /// the unit's class's `IsSelectable(unit)`
    fn selectable(&mut self, unit: u64) -> bool;
    /// `gDoppelgangerManager.HasDoppelganger(unit's tile, unit, player id)`
    fn has_doppelganger(&mut self, player: u64, unit: u64) -> bool;
    /// Selection cues only advance during local selection. Acknowledgements are independent.
    fn play_sound(&mut self, player: u64, unit: u64, cue: Sound);
    /// the world table's acknowledgement delay
    fn acknowledgement_delay(&mut self) -> u32;
    /// the player's `mViewedUnit` and its store (no reference counted)
    fn viewed_unit(&mut self, player: u64) -> u64;
    fn set_viewed_unit(&mut self, player: u64, unit: u64);
    /// the player's `mSeesAll`
    fn sees_all(&mut self, player: u64) -> bool;
    /// the player's `mLastAcknowledgedGroup`, `mLastAcknowledgementTime` and their store
    fn acknowledged(&mut self, player: u64) -> (i32, i32);
    fn set_acknowledged(&mut self, player: u64, group: i32, time: i32);
    /// `EESelectPick(player, ids)` and its USPK record (TEST ONLY)
    fn select_pick(&mut self, player: u64, ids: &[u32]) -> Vec<u32>;
}

/// `kUnitTypePathPoint`, `kUnitTypeVolcano`, `kUnitTypeFarm`
const TYPE_PATH_POINT: i64 = 0xdf;
const TYPE_VOLCANO: i64 = 0x16e;
const TYPE_FARM: i64 = 0x2a;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    Selection,
    Acknowledgement,
}

fn active<H: SelectionHost>(h: &mut H, player: u64) -> G {
    h.player_selection(player).active as G
}

fn first_selected<H: SelectionHost>(h: &mut H, player: u64) -> u64 {
    let g = active(h, player);
    h.inspect(|w, _| go::first_unit(w, g))
}

/// `UpdateSelection(unit, flag)`: a unit with the flag empties the selection first; the unit becomes the viewed one
/// (the reference moves).
pub fn update_selection<H: SelectionHost>(h: &mut H, player: u64, unit: u64, flag: bool) {
    if unit != 0 && flag {
        let g = active(h, player);
        go::clear(h, g);
    }
    let old = h.viewed_unit(player);
    if old != 0 {
        h.dereference_unit(old);
    }
    h.set_viewed_unit(player, unit);
    if unit != 0 {
        h.reference_unit(unit);
    }
}

/// `TrySelectUnit(unit, flag)`: an own unit on the map joins the selection; a foreign unit is only viewed (refused
/// while own units are selected, with the flag).
pub fn try_select_unit<H: SelectionHost>(h: &mut H, player: u64, unit: u64, flag: bool) -> bool {
    let u = h.unit(unit);
    let mut result = true;
    if flag {
        if u.player == player {
            if u.has_tile_node {
                update_selection(h, player, 0, true);
                let g = active(h, player);
                if !h.inspect(|w, _| go::contains(w, g, u.complex)) {
                    go::add(h, g, u.complex);
                }
            }
        } else if first_selected(h, player) != 0 {
            result = false;
        } else {
            update_selection(h, player, unit, true);
        }
    } else if u.has_tile_node {
        update_selection(h, player, 0, true);
        let g = active(h, player);
        if !h.inspect(|w, _| go::contains(w, g, u.complex)) {
            go::add(h, g, u.complex);
        }
    } else {
        let g = active(h, player);
        if h.inspect(|world, _| go::len(world, g)) == 0 {
            update_selection(h, player, unit, true);
        }
    }
    result
}

/// `SelectUnit(id, flag, new_group)`: a selectable unit selected (a path point always; a living unit the player may
/// see, playing its sound for the local player's own; else a visible resource other than a farm); never a volcano.
pub fn select_unit<H: SelectionHost>(h: &mut H, player: u64, id: i64, flag: bool, new_group: bool) {
    let unit = h.inspect(|_, records| records.member_by_id(id as u32));
    update_selection(h, player, 0, true);
    if new_group {
        let g = active(h, player);
        go::clear(h, g);
    }
    if unit == 0 || !h.selectable(unit) {
        return;
    }
    let u = h.unit(unit);
    if u.unit_type == TYPE_PATH_POINT {
        try_select_unit(h, player, unit, flag);
    } else if u.unit_type != TYPE_VOLCANO {
        if u.hit_points > 0
            && (!flag || h.sees_all(player) || u.player == player || !h.has_doppelganger(player, unit))
            && try_select_unit(h, player, unit, flag)
        {
            let owner = u.player;
            if owner == player || h.player_id(owner) == 0 {
                if owner == player {
                    h.play_sound(player, unit, Sound::Selection);
                }
                return;
            }
        }
        if u.resource_amount > 0 && u.unit_type != TYPE_FARM && !h.has_doppelganger(player, unit) {
            try_select_unit(h, player, unit, flag);
        }
    }
}

/// `AddUnitToSelectedGroup(id, flag)`: selected, a new selection when adding (flag) a unit of another player than
/// the player's or the selection's.
pub fn add_unit_to_selected<H: SelectionHost>(h: &mut H, player: u64, id: i64, flag: bool) {
    let Some(owner) = h.inspect(|_, records| {
        let unit = records.member_by_id(id as u32);
        (unit != 0).then(|| records.snapshot(unit).player)
    }) else {
        return;
    };
    let owner_id = h.player_id(owner);
    let new_group = flag && {
        let first = first_selected(h, player);
        owner_id != h.player_id(player) || first == 0 || {
            let first_owner = h.unit(first).player;
            h.player_id(first_owner) != owner_id
        }
    };
    select_unit(h, player, id, flag, new_group);
}

/// `AddUnitsToSelectedGroup(ids)` (`toggle` false) and `AddAndRemoveUnitsFromSelectedGroup(ids)` (true): the
/// player's built units not selected yet (not path points) added, the others (when toggling) removed; the last added
/// plays its sound during a local selection.
pub fn add_units<H: SelectionHost>(h: &mut H, player: u64, ids: &[i32], toggle: bool) {
    let mut last = 0;
    let g = active(h, player);
    update_selection(h, player, 0, true);
    for &id in ids {
        let Some((complex, add)) = h.inspect(|world, records| {
            let unit = records.player_unit(player, id as u32);
            if unit == 0 {
                return None;
            }
            let complex = records.snapshot(unit).complex;
            let c = records.snapshot(complex);
            let selected = world.groups().get_raw(g as u64).is_some_and(|gr| gr.units.contains(&complex));
            Some((complex, !selected && c.built && c.unit_type != TYPE_PATH_POINT))
        }) else {
            continue;
        };
        if add {
            go::add(h, g, complex);
            last = complex;
        } else if toggle {
            go::remove_unit(h, g, complex);
        }
    }
    if last != 0 {
        h.play_sound(player, last, Sound::Selection);
    }
}

/// `SelectUnits(ids)`: the selection emptied, then the pick's units (`EESelectPick`) added; the last plays its sound
/// during a local selection.
pub fn select_units<H: SelectionHost>(h: &mut H, player: u64, ids: &[i32]) {
    let mut last = 0;
    let g = active(h, player);
    update_selection(h, player, 0, true);
    go::clear(h, g);
    let ids32: Vec<u32> = ids.iter().map(|&i| i as u32).collect();
    for id in h.select_pick(player, &ids32) {
        let complex = h.inspect(|_, records| records.snapshot(records.player_unit(player, id)).complex);
        go::add(h, g, complex);
        last = complex;
    }
    if last != 0 {
        h.play_sound(player, last, Sound::Selection);
    }
}

/// `DeselectUnit(unit)`: out of both selections, or (the viewed unit, or one with no complex unit) no longer viewed.
pub fn deselect_unit<H: SelectionHost>(h: &mut H, player: u64, unit: u64) {
    let viewed = h.viewed_unit(player);
    let complex = h.unit(unit).complex;
    if unit != viewed && complex != 0 {
        let (a, s) = {
            let groups = h.player_selection(player);
            (groups.active, groups.selected)
        };
        go::remove_unit(h, a as G, complex);
        go::remove_unit(h, s as G, complex);
    } else if viewed != 0 {
        h.dereference_unit(viewed);
        h.set_viewed_unit(player, 0);
    }
}

/// `RemoveUnitFromSelectedGroup(id)`.
pub fn remove_unit_from_selected<H: SelectionHost>(h: &mut H, player: u64, id: i64) {
    let unit = h.inspect(|_, records| records.member_by_id(id as u32));
    if unit != 0 {
        deselect_unit(h, player, unit);
    }
}

/// `PlayAcknowledgement(unit)`: the unit's acknowledgement, at most once per delay for the same selection.
pub fn play_acknowledgement<H: SelectionHost>(h: &mut H, player: u64, unit: u64) {
    let (last_group, last_time) = h.acknowledged(player);
    let g = active(h, player);
    let (change, now) = h.inspect(|w, _| (go::change_time_of(w, g as u64), w.shared.clock.presentation_ms()));
    let mut group = last_group;
    if last_group == change {
        let delay = h.acknowledgement_delay();
        if now.wrapping_sub(last_time as u32) <= delay {
            return;
        }
    } else {
        group = change;
    }
    h.set_acknowledged(player, group, now as i32);
    h.play_sound(player, unit, Sound::Acknowledgement);
}

/// Preserve the initial class count but re-read the player slots after every
/// media callback. A reloaded upgrade can replace a later slot.
#[derive(Default)]
pub struct UpgradeCursor {
    next: usize,
    end: Option<usize>,
}
impl UpgradeCursor {
    pub(crate) fn advance(&mut self, count: usize, slots: &[u64]) -> Option<crate::ids::StatsHandle> {
        let end = *self.end.get_or_insert(count);
        while self.next < end {
            let index = self.next;
            self.next += 1;
            if let Some(handle) = slots.get(index).and_then(|&h| crate::ids::StatsHandle::from_u64(h)) {
                return Some(handle);
            }
        }
        None
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct UpgradeValues {
    pub flight: i32,
    pub hit_points: i32,
    pub kind: i32,
    pub unit_type: i64,
}

/// The player calls of `RefreshUpgrades` beyond the selection's.
pub trait UpgradesHost: SelectionHost {
    /// the upgrade's `Init()`
    fn refresh_next(&mut self, player: u64, cursor: &mut UpgradeCursor) -> Option<(UpgradeValues, UpgradeValues)>;
    /// the unit's `SetHitPoints(v)`, the complex unit's `SetFlightTime(v)` and `MakeAreaEffects()`
    fn set_hit_points(&mut self, unit: u64, value: i32);
    fn rescale_flight_time(&mut self, complex: u64, old: i32, new: i32);
    fn make_area_effects(&mut self, complex: u64);
}

/// A value scaled from `old` to `new` as the original did: `(float)value / old * new`, rounded up (`UMCeil`).
fn rescale(value: i32, old: i32, new: i32) -> i32 {
    let scaled = (value as f32 / old as f32) * new as f32;
    crate::units::load::um_ceil(scaled) as f32 as i32
}

pub(super) fn scaled_flight(value: i32, old: i32, new: i32) -> Option<i32> {
    let result = rescale(value, old, new);
    (result > 0).then_some(result)
}

impl super::step::UnitStep<'_> {
    /// Re-resolve after the hit-point callback. A depleted aircraft stays depleted.
    pub(super) fn rescale_flight_time(self, old: i32, new: i32) {
        let Some(unit) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) else { return };
        let time = &mut unit.complex.mFlightTime;
        if let Some(value) = scaled_flight(*time, old, new) {
            *time = value;
        }
    }
}

/// `EEPlayer::RefreshUpgrades`: each class's upgrade made again from its class; where its hit points, flight time or
/// first area effect changed, the player's units of the class take them (hit points and flight time scaled, at least
/// one), before the game reapplies civilization upgrades.
pub fn refresh_upgrades<H: UpgradesHost>(h: &mut H, player: u64) {
    let mut cursor = UpgradeCursor::default();
    while let Some((before, after)) = h.refresh_next(player, &mut cursor) {
        let UpgradeValues { flight: old_flight, hit_points: old_hit_points, kind: old_kind, .. } = before;
        let UpgradeValues { flight, hit_points, kind, unit_type } = after;
        if old_hit_points == hit_points && old_flight == flight && old_kind == kind {
            continue;
        }
        for unit in h.player_units(player) {
            let Some((u, built)) = h.inspect(|_, records| {
                let u = records.snapshot(unit);
                if u.unit_type != unit_type {
                    return None;
                }
                Some((u, u.complex != 0 && records.snapshot(u.complex).built))
            }) else {
                continue;
            };
            let complex = u.complex;
            if old_hit_points != hit_points && (complex == 0 || built) {
                let v = rescale(u.hit_points as i32, old_hit_points, hit_points);
                if v > 0 {
                    h.set_hit_points(unit, v);
                }
            }
            if complex == 0 {
                continue;
            }
            if old_flight != flight {
                h.rescale_flight_time(complex, old_flight, flight);
            }
            if old_kind != kind {
                h.make_area_effects(complex);
            }
        }
    }
}
