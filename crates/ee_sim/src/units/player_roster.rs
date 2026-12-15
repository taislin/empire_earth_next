//! Owner lists and the 128 RTS unit buckets. The owner list is independent of
//! the map's tile links. Unit IDs in the list identify arena generations.

use crate::ids::{SavedUnitId, UnitId};
use crate::units::player_objects::{EeRtsUnitBucket, UnitPtrHandle};
use crate::world::unit::Units;
use crate::World;

struct PlayerUnitIds;
impl super::player::PlayerQuery for PlayerUnitIds {
    type Output = Vec<u32>;
    fn read(self, w: &World, player: u64) -> Self::Output {
        let Some(owner) = w.player_by_handle(player) else {
            return Vec::new();
        };
        crate::world::PlayerView::from_player(owner).units_in(w).map(|u| u.id()).collect()
    }
}

/// Snapshot the player chain before writing the save, without retaining
/// the world over any file operations.
pub fn unit_ids(player: u64) -> Vec<u32> {
    use super::player::PlayerQuery;
    PlayerUnitIds.query(player)
}

pub(super) struct PlayerOrder {
    pub units: Vec<u64>,
    pub heads: Vec<(usize, u64)>,
}

/// Keep the first occurrence of each saved unit. Insert unlisted units
/// immediately after their bucket's last member in current list order.
pub(super) fn restored_order(
    current: &[u64],
    ids: &[u32],
    resolve: impl Fn(u32) -> u64,
    unit_id: impl Fn(u64) -> u32,
) -> Result<Option<PlayerOrder>, ()> {
    let mut units = Vec::with_capacity(current.len());
    for &id in ids {
        let unit = resolve(id);
        if unit != 0 && !units.contains(&unit) {
            units.push(unit);
        }
    }
    let bucket = |unit| unit_id(unit) as usize & 0x7f;
    for &unit in current {
        if units.contains(&unit) {
            continue;
        }
        let wanted = bucket(unit);
        let at = units.iter().rposition(|&u| bucket(u) == wanted).map_or(units.len(), |i| i + 1);
        units.insert(at, unit);
    }
    if units.len() != current.len() {
        return Err(());
    }
    if units == current {
        return Ok(None);
    }
    let mut seen = [false; 0x80];
    let mut heads = Vec::new();
    for &unit in &units {
        let index = bucket(unit);
        if !seen[index] {
            heads.push((index, unit));
            seen[index] = true;
        }
    }
    Ok(Some(PlayerOrder { units, heads }))
}

struct RestoreOrder<'a> {
    player: u64,
    ids: &'a [u32],
}

impl RestoreOrder<'_> {
    fn restore(self, w: &mut World) -> bool {
        let Some(owner) = w.player_by_handle(self.player) else {
            return true;
        };
        let current: Vec<_> = crate::world::PlayerView::from_player(owner).units_in(w).map(|u| u.handle()).collect();
        let Ok(order) = restored_order(
            &current,
            self.ids,
            |id| super::player_units::find_bucket_unit(w.units(), owner.buckets[id as usize & 0x7f], id) as u64,
            |handle| w.units().get_by_handle(handle).expect("live player unit").rts.mUnitID,
        ) else {
            return false;
        };
        let Some(order) = order else {
            return true;
        };
        // Publish links, endpoints and bucket heads in one mutation. No
        // file or debug calls can see the partially reconstructed roster.
        let ids: Vec<_> =
            order.units.iter().map(|&unit| w.units().id_of_handle(unit).expect("live player unit")).collect();
        for (index, &id) in ids.iter().enumerate() {
            let unit = &mut w.units_mut().get_mut(id).unwrap().rts;
            unit.mPrevious = index.checked_sub(1).map(|i| ids[i]);
            unit.mNext = ids.get(index + 1).copied();
        }
        let owner = w.player_by_handle_mut(self.player).unwrap();
        owner.objects.mFirstUnit = UnitPtrHandle::from_raw(order.units[0] as usize);
        owner.objects.mLastUnit = UnitPtrHandle::from_raw(*order.units.last().unwrap() as usize);
        for (index, head) in order.heads {
            owner.buckets[index].first = head as usize;
        }
        true
    }
}

#[cfg(not(test))]
impl super::player_native::PlayerMutation for RestoreOrder<'_> {
    type Output = bool;
    fn apply_in(self, w: &mut World) -> bool {
        self.restore(w)
    }
}

#[cfg(not(test))]
pub fn restore_order(player: u64, ids: &[u32]) -> bool {
    use super::player_native::PlayerMutation;
    RestoreOrder { player, ids }.apply()
}

fn detach(units: &mut Units, unit: u64) {
    let links = &mut units.get_by_handle_mut(unit).expect("live unit").rts;
    let next = links.mNext.take();
    let prev = links.mPrevious.take();
    if let Some(u) = next.and_then(|id| units.get_mut(id)) {
        u.rts.mPrevious = prev;
    }
    if let Some(u) = prev.and_then(|id| units.get_mut(id)) {
        u.rts.mNext = next;
    }
}

fn insert(w: &mut World, player: u64, unit: u64, id: SavedUnitId) {
    let pl = w.player_by_handle_mut(player).expect("unit owner");
    pl.rts.mUnitCount = pl.rts.mUnitCount.wrapping_add(1);
    let bucket = &mut pl.buckets[id.sequence() as usize & 0x7f];
    let after = if pl.objects.mFirstUnit.is_null() {
        pl.objects.mFirstUnit = UnitPtrHandle::from_raw(unit as usize);
        0
    } else if bucket.count == 0 {
        pl.objects.mLastUnit.raw()
    } else {
        bucket.first
    };
    if after == 0 || bucket.count == 0 {
        *bucket = EeRtsUnitBucket { first: unit as usize, count: 1 };
    } else {
        bucket.count += 1;
    }
    let units = w.units_mut();
    detach(units, unit);
    let here = units.id_of_handle(unit);
    let prev = units.id_of_handle(after as u64);
    let next = prev.and_then(|id| units.get_mut(id)).and_then(|u| std::mem::replace(&mut u.rts.mNext, here));
    if let Some(u) = next.and_then(|id| units.get_mut(id)) {
        u.rts.mPrevious = here;
    }
    let links = &mut units.get_by_handle_mut(unit).expect("unit being inserted").rts;
    links.mNext = next;
    links.mPrevious = prev;
    if next.is_none() {
        w.player_by_handle_mut(player).unwrap().objects.mLastUnit = UnitPtrHandle::from_raw(unit as usize);
    }
}

fn remove(w: &mut World, player: u64, unit: u64, id: SavedUnitId) {
    let links = &w.units().get_by_handle(unit).expect("killed unit").rts;
    let next = w.units().handle_of_opt(links.mNext) as usize;
    let prev = w.units().handle_of_opt(links.mPrevious) as usize;
    let pl = w.player_by_handle_mut(player).expect("unit owner");
    if pl.objects.mFirstUnit.raw() == unit as usize {
        pl.objects.mFirstUnit = UnitPtrHandle::from_raw(next);
    }
    if pl.objects.mLastUnit.raw() == unit as usize {
        pl.objects.mLastUnit = UnitPtrHandle::from_raw(prev);
    }
    let bucket = &mut pl.buckets[id.sequence() as usize & 0x7f];
    bucket.count = bucket.count.wrapping_sub(1);
    if bucket.count == 0 {
        bucket.first = 0;
    } else if bucket.first == unit as usize {
        bucket.first = next;
    }
    detach(w.units_mut(), unit);
}

use super::player_lists::PlayerList::Killed;

/// Advance one batch of arena edits at a time. Each returned action runs
/// outside the borrow, and the next batch sees any changes it made.
#[derive(Debug, PartialEq)]
enum Action {
    SightOn { unit: u64, complex: Option<UnitId> },
    BeginKills,
    Killing { id: UnitId, unit: u64, next: Option<UnitId> },
    Next(usize),
    Removing { unit: u64, id: SavedUnitId, index: usize, sight: bool },
    Removed { unit: u64, index: usize },
    Release { unit: u64, index: usize },
    RemovalsDone,
    Invalidate(u64),
    InvalidUnit(u64),
    Done,
}

#[cfg(not(test))]
struct RosterStep {
    action: Action,
    player: u64,
}

#[cfg(not(test))]
impl super::player_native::PlayerMutation for RosterStep {
    type Output = Action;
    fn apply_in(self, w: &mut World) -> Action {
        self.action.advance(w, self.player)
    }
}

impl Action {
    // Sight callbacks can change the saved ID. Read it here, after the
    // callback, and retain the arena generation before publishing its links.
    fn attach(w: &mut World, player: u64, unit: u64, complex: Option<UnitId>) -> Self {
        let owner = w.player_by_handle(player).expect("unit owner").rts.mPlayerID;
        let id = w.units().id_of_handle(unit).expect("new unit");
        w.units_mut().add_holder(id);
        let u = &mut w.units_mut().get_mut(id).expect("retained unit").rts;
        let registered = u.mUnitID;
        u.mPlayer = crate::ids::PlayerId::new(owner as u8);
        if registered != u32::MAX {
            w.unit_ids.register(registered, unit as usize);
        }
        super::us_fill::insert(w, unit, Some((owner, player)));
        insert(w, player, unit, SavedUnitId::new(registered));
        // The complex part was selected before sight. Its activation depends
        // on the live placement and ID after sight and roster registration.
        let complex = w.units().handle_of_opt(complex);
        if complex != 0 && super::player_views::unit_info(w, complex).starts_active() {
            crate::app::active_ffi::queue_unit_in(w, complex, true);
        }
        Self::Done
    }

    // Kill can unlink the unit. Capture the successor's generation first,
    // then queue the killed unit and prepare that successor in one edit.
    fn prepare_kill(w: &mut World, player: u64, id: Option<UnitId>) -> Self {
        let units = w.units_mut();
        let Some((id, unit)) = id.and_then(|id| units.handle_of(id).map(|unit| (id, unit))) else {
            return Self::Next(0).advance(w, player);
        };
        let u = units.get(id).unwrap();
        let next = u.rts.mNext;
        let complex = u.unit.mComplexUnit;
        if let Some(cx) = complex.and_then(|id| units.get_mut(id)) {
            super::u12a_small::clear_collision_state(&mut cx.complex);
        }
        Self::Killing { id, unit, next }
    }

    fn advance(self, w: &mut World, player: u64) -> Self {
        match self {
            Self::SightOn { unit, complex } => Self::attach(w, player, unit, complex),
            Self::BeginKills => {
                let first = w.player_by_handle(player).expect("unit owner").objects.mFirstUnit.raw();
                let id = w.units().id_of_handle(first as u64);
                Self::prepare_kill(w, player, id)
            }
            Self::Killing { id, unit, next } => {
                if w.units().handle_of(id) == Some(unit) {
                    super::player_units::queue_kill_in(w, player, unit, false);
                }
                Self::prepare_kill(w, player, next)
            }
            Self::Next(index) | Self::Release { index, .. } => {
                // Re-read the queue after dereference: callbacks can append kills.
                let pl = w.player_by_handle(player).expect("unit owner");
                let Some(&unit) = pl.lists.as_ref().unwrap()[Killed].get(index) else {
                    return Self::RemovalsDone;
                };
                let u = &w.units().get_by_handle(unit).expect("queued unit").rts;
                Self::Removing {
                    unit,
                    id: SavedUnitId::new(u.mUnitID),
                    index,
                    sight: u.mTileNode.is_some() && pl.rts.mSaveVisMap,
                }
            }
            Self::Removing { unit, id, index, .. } => {
                remove(w, player, unit, id);
                w.with_unit_store_ctx(|s, _| s.remove_stored_unit(unit));
                Self::Removed { unit, index }
            }
            Self::Removed { unit, index } => {
                let count = &mut w.player_by_handle_mut(player).unwrap().rts.mUnitCount;
                *count = count.wrapping_sub(1);
                Self::Release { unit, index: index + 1 }
            }
            Self::RemovalsDone => {
                w.player_by_handle_mut(player).unwrap().lists.as_mut().unwrap()[Killed].clear();
                Self::Done
            }
            Self::Invalidate(unit) if !w.units().get_by_handle(unit).expect("unit").rts.mIsValid => {
                Self::InvalidUnit(unit)
            }
            Self::Invalidate(unit) | Self::InvalidUnit(unit) => {
                detach(w.units_mut(), unit);
                if w.units().get_by_handle(unit).unwrap().rts.mTileNode.is_some() {
                    super::placement::Change::Unlink.apply_in(w, unit);
                }
                w.units_mut().get_by_handle_mut(unit).unwrap().rts.mIsValid = false;
                Self::Done
            }
            Self::Done => unreachable!(),
        }
    }

    #[cfg(not(test))]
    fn run(self, player: u64) {
        use super::player::PlayerMutation;
        RosterStep { action: self, player }.apply().resume(player);
    }

    #[cfg(not(test))]
    fn resume(mut self, player: u64) {
        use super::{cu_fwd_view, player::PlayerMutation, player_rest, unit_calls::shims};
        loop {
            match self {
                Self::Killing { unit, .. } => super::unit_calls::game::kill(unit, false, false, false),
                Self::SightOn { unit, .. } => shims::sight_on_here(unit as usize),
                Self::Removing { unit, sight, .. } => {
                    if sight {
                        shims::sight_off_here(unit as usize);
                    }
                    player_rest::removing_unit(&mut player_rest::game::Game, unit);
                }
                Self::Removed { unit, .. } => {
                    player_rest::unit_removed(&mut player_rest::game::Game, unit);
                }
                Self::Release { unit, .. } => {
                    shims::invalidate(unit as usize);
                    cu_fwd_view::release_unit_ref(unit);
                }
                Self::RemovalsDone => super::group_obj::removals_done(&mut super::group_host::GameGroups, player),
                Self::InvalidUnit(_) => {
                    ee_base::error::verify(r"C:\EEX\RTS Engine\Units\RTSUnit.cpp", 80, "this->mIsValid == true")
                }
                Self::Done => break,
                Self::BeginKills | Self::Next(_) | Self::Invalidate(_) => unreachable!(),
            }
            self = RosterStep { action: self, player }.apply();
        }
    }
}

/// Capture the original complex unit and update population before assigning
/// the new ID. Sight callbacks may change both the unit and its ID.
struct RegisterUnit {
    player: u64,
    unit: u64,
    keep_id: bool,
}

impl super::player::PlayerMutation for RegisterUnit {
    type Output = Action;
    fn apply_in(self, w: &mut World) -> Self::Output {
        let Self { player, unit, keep_id } = self;
        let info = super::player_views::unit_info(w, unit);
        let complex = w.units().id_of_handle(info.complex);
        let owner = w.player_by_handle_mut(player).expect("unit owner");
        owner.saved.mPopulationCount = owner.saved.mPopulationCount.wrapping_add(info.population);
        if !keep_id {
            let pl = &mut owner.rts;
            let id = pl.mPlayerID.wrapping_mul(0x100_0000).wrapping_add(pl.mNextUniqueID);
            pl.mNextUniqueID = (pl.mNextUniqueID + 1) & 0xff_ffff;
            let u = &mut w.units_mut().get_by_handle_mut(unit).expect("new unit").rts;
            u.mUnitID = id;
            if u.mTileNode.is_some() {
                return Action::SightOn { unit, complex };
            }
        }
        Action::attach(w, player, unit, complex)
    }
}

#[cfg(not(test))]
pub(super) fn add_unit(player: u64, unit: u64, keep_id: bool) {
    use super::player::PlayerMutation;
    RegisterUnit { player, unit, keep_id }.apply().resume(player);
}

#[cfg(not(test))]
pub fn kill_all(player: u64) {
    Action::BeginKills.run(player);
    super::player_units::release_pending_units(player);
}

#[cfg(not(test))]
pub fn remove_killed_units(player: u64) {
    Action::Next(0).run(player);
}

#[cfg(not(test))]
pub(super) fn invalidate(unit: u64) {
    Action::Invalidate(unit).run(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    #[test]
    fn kill_all_captures_next_before_callback_and_queues_each_unit_once() {
        let mut w = World::new();
        let mut pl = Box::new(crate::world::Player::new());
        pl.lists = Some(Box::default());
        let player = w.register_unplaced_player(pl);
        let [(i, a), (j, b)] = [0, 1].map(|_| {
            let pair = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
            let u = w.units_mut().get_mut(pair.0).unwrap();
            u.unit.mComplexUnit = Some(pair.0);
            u.complex.mCollisionState = 2;
            pair
        });
        w.player_by_handle_mut(player).unwrap().objects.mFirstUnit = UnitPtrHandle::from_raw(a as usize);
        w.units_mut().get_mut(i).unwrap().rts.mNext = Some(j);
        let action = BeginKills.advance(&mut w, player);
        assert_eq!(action, Killing { id: i, unit: a, next: Some(j) });
        assert_eq!(w.units().get(i).unwrap().complex.mCollisionState, 0);
        assert_eq!(w.units().get(j).unwrap().complex.mCollisionState, 2);
        // The kill callback unlinks this unit and can already enqueue it.
        w.units_mut().get_mut(i).unwrap().rts.mNext = None;
        super::super::player_units::queue_kill_in(&mut w, player, a, false);
        let action = action.advance(&mut w, player);
        assert_eq!(action, Killing { id: j, unit: b, next: None });
        assert_eq!(w.units().get(j).unwrap().complex.mCollisionState, 0);
        assert!(matches!(action.advance(&mut w,player),Removing{unit,index:0,..} if unit==a));
        assert_eq!(w.player_by_handle(player).unwrap().lists.as_ref().unwrap()[Killed], [a, b]);
    }

    #[test]
    fn restore_saved_order_rebuilds_both_directions_and_keeps_unlisted_bucket_members() {
        use crate::units::player::PlayerQuery;
        let mut w = World::new();
        let player = w.register_unplaced_player(Box::new(crate::world::Player::new()));
        let [a, b, c] = [1, 2, 129].map(|id| {
            let mut u = Box::new(crate::world::Unit::new(false));
            u.rts.mUnitID = id;
            let unit = w.units_mut().insert(u, false).1;
            insert(&mut w, player, unit, SavedUnitId::new(id));
            unit
        });
        assert_eq!(PlayerUnitIds.read(&w, player), [1, 129, 2]);
        assert!(RestoreOrder { player, ids: &[2, 2, 999, 129] }.restore(&mut w));
        assert_eq!(PlayerUnitIds.read(&w, player), [2, 129, 1]);
        let p = w.player_by_handle(player).unwrap();
        assert_eq!(p.buckets[1].first, c as usize);
        assert_eq!(p.buckets[1].count, 2);
        assert_eq!(p.objects.mFirstUnit.raw(), b as usize);
        assert_eq!(p.objects.mLastUnit.raw(), a as usize);
        assert_eq!(w.units().get_by_handle(a).unwrap().rts.mPrevious, w.units().id_of_handle(c));
        assert_eq!(w.units().get_by_handle(b).unwrap().rts.mPrevious, None);
        assert_eq!(w.units().get_by_handle(a).unwrap().rts.mNext, None);
    }

    #[test]
    fn ids_buckets_and_the_owner_list() {
        let mut w = World::new();
        let mut pl = Box::new(crate::world::Player::new());
        pl.rts.mPlayerID = 2;
        pl.rts.mNextUniqueID = 0x7f;
        pl.lists = Some(Box::default());
        let p = w.register_unplaced_player(pl);
        let [a, b, c] =
            [0, 1, 2].map(|_| w.units_mut().insert(Box::new(crate::world::unit::Unit::new(false)), false).1);
        w.units_mut().get_by_handle_mut(c).unwrap().rts.mUnitID = 0x0200_00ff;
        use super::super::player::PlayerMutation;
        let class = crate::ids::ClassId::new(5);
        let mut cls = crate::world::unit_class::UnitClass::new();
        cls.fields.mWeight = 7;
        w.unit_classes_mut().insert(class, cls);
        for (unit, id) in [(a, 0x0200_007f), (b, 0x0200_0080), (c, 0x0200_00ff)] {
            let key = w.units().id_of_handle(unit).unwrap();
            let holders = w.units().holders(key).unwrap();
            let record = w.units_mut().get_mut(key).unwrap();
            record.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_UNIT;
            record.unit.mUnitClass = Some(class);
            assert_eq!(RegisterUnit { player: p, unit, keep_id: unit == c }.apply_in(&mut w), Done);
            assert_eq!(w.units().holders(key), Some(holders + 1));
            assert_eq!(w.unit_store.object_of(id), Some(unit));
            assert!(w.units().get_by_handle(unit).unwrap().rts.mInUnitStore);
            assert_eq!(w.unit_ids.resolve(id, crate::units::ffi::UnitLookup::Live), unit as usize);
        }
        let pl = w.player_by_handle_mut(p).unwrap();
        assert_eq!(pl.saved.mPopulationCount, 21);
        assert_eq!(pl.rts.mNextUniqueID, 0x81);
        assert_eq!(pl.rts.mUnitCount, 3);
        assert_eq!(pl.objects.mLastUnit.raw() as u64, b);
        assert_eq!((pl.buckets[0x7f].first as u64, pl.buckets[0x7f].count), (a, 2));
        pl.lists.as_mut().unwrap()[Killed].push(c);
        let next = |w: &World, handle| w.units().handle_of_opt(w.units().get_by_handle(handle).unwrap().rts.mNext);
        assert_eq!(next(&w, a), c);
        assert_eq!(next(&w, c), b);
        let mut action = Next(0);
        for (index, unit, id) in [(0, c, 0x0200_00ff), (1, a, 0x0200_007f)] {
            action = action.advance(&mut w, p);
            assert_eq!(action, Removing { unit, id: SavedUnitId::new(id), index, sight: false });
            action = action.advance(&mut w, p);
            assert_eq!(action, Removed { unit, index });
            assert_eq!(w.unit_store.object_of(id), None);
            assert!(!w.units().get_by_handle(unit).unwrap().rts.mInUnitStore);
            assert_eq!(w.player_by_handle(p).unwrap().rts.mUnitCount, 3 - index as u32);
            action = action.advance(&mut w, p);
            assert_eq!(action, Release { unit, index: index + 1 });
            if index == 0 {
                assert_eq!(next(&w, a), b);
                // An additional kill from a callback must join this pass.
                w.player_by_handle_mut(p).unwrap().lists.as_mut().unwrap()[Killed].push(a);
            }
        }
        assert_eq!(action.advance(&mut w, p), RemovalsDone);
        assert_eq!(RemovalsDone.advance(&mut w, p), Done);
        let pl = w.player_by_handle(p).unwrap();
        assert!(pl.lists.as_ref().unwrap()[Killed].is_empty());
        assert_eq!(pl.rts.mUnitCount, 1);
        assert_eq!(pl.objects.mFirstUnit.raw() as u64, b);
        assert_eq!(pl.buckets[0x7f].first, 0);
        assert_eq!(w.units().get_by_handle(b).unwrap().rts.mPrevious, None);
    }
    #[test]
    fn sight_can_change_the_unit_id_before_registration() {
        use super::super::player::PlayerMutation;

        let mut w = World::new();
        let mut owner = Box::new(crate::world::Player::new());
        owner.rts.mPlayerID = 2;
        owner.rts.mNextUniqueID = 7;
        let player = w.register_unplaced_player(owner);
        let (id, unit) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let u = w.units_mut().get_mut(id).unwrap();
        u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        u.unit.mComplexUnit = Some(id);
        u.rts.mTileNode = crate::ids::TileNodeHandle::from_u64(id.to_raw());
        let next = RegisterUnit { player, unit, keep_id: false }.apply_in(&mut w);
        assert_eq!(next, SightOn { unit, complex: Some(id) });
        assert_eq!(w.units().get(id).unwrap().rts.mUnitID, 0x0200_0007);
        assert_eq!(w.player_by_handle(player).unwrap().rts.mUnitCount, 0);
        // The callback runs here with the arena unlocked.
        let class = crate::ids::ClassId::new(4);
        w.unit_classes_mut().insert(class, crate::world::UnitClass::new());
        let u = w.units_mut().get_mut(id).unwrap();
        u.unit.mUnitClass = Some(class);
        u.rts.mTileX = 4;
        u.rts.mUnitID = 0x0200_0009;
        assert_eq!(next.advance(&mut w, player), Done);
        assert_eq!(crate::app::active_ffi::active_list_in(&w, crate::app::active::StepList::Activate), [0x0200_0009]);
        assert_eq!(w.unit_store.object_of(0x0200_0009), Some(unit));
        assert_eq!(w.unit_store.object_of(0x0200_0007), None);
        assert_eq!(w.player_by_handle(player).unwrap().rts.mUnitCount, 1);
    }

    #[test]
    fn invalidate_detaches_the_tile_chain_in_place() {
        let mut w = World::new();
        let (id, unit) = w.units_mut().insert(Box::new(crate::world::unit::Unit::new(false)), false);
        let rts = &mut w.units_mut().get_mut(id).unwrap().rts;
        rts.mIsValid = true;
        rts.mTileNode = crate::ids::TileNodeHandle::from_u64(id.to_raw());
        use crate::units::placement::{first_in, Change, HEAD};
        w.units_mut().get_mut(id).unwrap().tile_node = Some(Default::default());
        Change::Link(HEAD).apply_in(&mut w, unit);
        assert_eq!(first_in(w.units()), unit as usize);
        assert_eq!(Invalidate(unit).advance(&mut w, 0), Done);
        assert_eq!(first_in(w.units()), 0);
        assert!(!w.units().get(id).unwrap().rts.mIsValid);
    }
}
