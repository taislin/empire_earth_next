//! The world's x-sorted unit chain. Link edits and their store updates are
//! atomic with respect to readers. No game callbacks run under a world borrow.
use crate::world::unit::{RtsUnitLink, Units};
use core::ffi::CStr;

/// The previous link of the first unit. Unit handles are aligned addresses,
/// so the tagged value 1 is never a unit. It is not a pointer or a saved ID.
pub const HEAD: usize = 1;
const _: () = assert!(core::mem::align_of::<crate::world::Unit>() > HEAD);

pub(super) fn first_in(units: &Units) -> usize {
    units.first_placed().map_or(0, |unit| unit.as_handle() as usize)
}

fn set_first(units: &mut Units, unit: usize) {
    units.chain_first = units.id_of_handle(unit as u64);
}

fn fields(units: &Units, unit: usize) -> &crate::world::unit_fields::EeUnitsRtsUnitFields {
    &units.get_by_handle(unit as u64).expect("live unit").rts
}

enum LinkSlot {
    Next,
    Prev,
}
fn link_pair(units: &Units, unit: usize) -> Option<(usize, usize)> {
    units.get_by_handle(unit as u64)?.tile_node.map(|l| (l.next, l.prev))
}
fn set_link(units: &mut Units, unit: usize, which: LinkSlot, value: usize) {
    if let Some(link) = units.get_by_handle_mut(unit as u64).and_then(|u| u.tile_node.as_mut()) {
        match which {
            LinkSlot::Next => link.next = value,
            LinkSlot::Prev => link.prev = value,
        }
    }
}
macro_rules! failed {
    ($c:expr, $where:expr, $what:expr, $unit:expr, $other:expr) => {
        list_failed($c, $where, $what, $unit, $other)
    };
}

/// `RTSUnitListFailed`: the broken chain reported on stderr (where, what, the unit and its links, the other unit's or
/// the chain head's), then the process stops (a test panics with `what`).
fn list_failed(c: &Units, where_: &CStr, what: &CStr, unit: usize, other: usize) {
    let text = |p: &CStr| p.to_string_lossy().into_owned();
    let mut line = format!("EE-UNITLIST FAILED in {}: {}; ", text(where_), text(what));
    let links = |c: &Units, u: usize| link_pair(c, u).map_or((0, 0), |(next, prev)| (prev, next));
    if unit != 0 {
        let (id, x, y, valid) = {
            let f = fields(c, unit);
            (f.mUnitID, f.mTileX, f.mTileY, f.mIsValid as i32)
        };
        let node = crate::ids::TileNodeHandle::opt_raw(fields(c, unit).mTileNode);
        let (prev, next) = links(c, unit);
        line += &format!(
            "unit {unit:#x} id {id:08x} x {x} y {y} valid {valid} node {node:#x} prev {prev:#x} next {next:#x}"
        );
    } else {
        line += "unit 0x0 id 00000000 x 0 y 0 valid -1 node 0x0 prev 0x0 next 0x0";
    }
    if other != 0 && other != HEAD {
        let (id, x, valid) = {
            let f = fields(c, other);
            (f.mUnitID, f.mTileX, f.mIsValid as i32)
        };
        let (prev, next) = links(c, other);
        line += &format!("; other {other:#x} id {id:08x} x {x} valid {valid} prev {prev:#x} next {next:#x}");
    } else if other != 0 {
        line += &format!("; other: the chain's head {other:#x}");
    }
    eprintln!("{line}");
    #[cfg(test)]
    panic!("{}", text(what));
    #[cfg(not(test))]
    std::process::abort();
}

/// A unit (or a chain head) is in a chain: a head always is; a unit has a previous link.
fn in_chain(c: &Units, unit: usize) -> bool {
    if unit == HEAD {
        return true;
    }
    link_pair(c, unit).is_some_and(|(_, prev)| prev != 0)
}

/// `RTSCheckNeighbours` (debugging): the unit's neighbours point back at it.
fn check_neighbours(c: &Units, unit: usize, where_: &core::ffi::CStr) {
    let (next, prev) = link_pair(c, unit).unwrap_or((0, 0));
    if prev == 0 {
        if next != 0 {
            failed!(c, where_, c"a next link without a previous one", unit, next);
        }
        return;
    }

    if prev == HEAD {
        if first_in(c) != unit {
            failed!(c, where_, c"the head's first unit is another", unit, prev);
        }
    } else if link_pair(c, prev).is_none_or(|(pnext, _)| pnext != unit) {
        failed!(c, where_, c"the previous unit's next is another", unit, prev);
    } else if !in_chain(c, prev) {
        failed!(c, where_, c"the previous unit is in no chain", unit, prev);
    }
    if next != 0 && link_pair(c, next).is_none_or(|(_, nprev)| nprev != unit) {
        failed!(c, where_, c"the next unit's previous is another", unit, next);
    }
}

/// `RTSCheckUnitList` (debugging, `EE_CHECK_UNIT_LIST`): a whole chain walked.
fn check_list(c: &Units, where_: &CStr) {
    if !c.checks_links() {
        return;
    }
    let mut prev = HEAD;
    let mut count: u32 = 0;
    let mut unit = first_in(c);
    while unit != 0 {
        let Some((unext, uprev)) = link_pair(c, unit) else {
            list_failed(c, where_, c"a unit in the chain has no node", unit, prev);
            return;
        };
        if uprev != prev {
            list_failed(c, where_, c"a unit's previous is not the unit before it", unit, prev);
        }
        if !fields(c, unit).mIsValid {
            list_failed(c, where_, c"an invalid (removed) unit is in the chain", unit, prev);
        }
        count += 1;
        if count > (1 << 22) {
            list_failed(c, where_, c"the chain loops (over 4M units)", unit, prev);
        }
        prev = unit;
        unit = unext;
    }
}

/// `RTSUnit::Link`: into the tile chain after `after` (a unit, or the chain's head: then first).
fn link_after(c: &mut Units, unit: usize, after: usize) {
    unlink_in(c, unit);
    let check = c.checks_links();
    if check && !fields(c, unit).mIsValid {
        failed!(c, c"RTSUnit::Link", c"linking a removed (invalid) unit", unit, after);
    }
    if check && !in_chain(c, after) {
        failed!(c, c"RTSUnit::Link", c"linking after a unit that is in no chain", unit, after);
    }

    let next = if after == HEAD {
        let first = first_in(c);
        set_link(c, unit, LinkSlot::Next, first);
        set_link(c, unit, LinkSlot::Prev, after);
        set_first(c, unit);
        first
    } else {
        let after_next = link_pair(c, after).map_or(0, |(n, _)| n);
        set_link(c, unit, LinkSlot::Next, after_next);
        set_link(c, unit, LinkSlot::Prev, after);
        set_link(c, after, LinkSlot::Next, unit);
        after_next
    };
    if next != 0 {
        set_link(c, next, LinkSlot::Prev, unit);
    }
    if check {
        check_neighbours(c, unit, c"RTSUnit::Link (after)");
    }
}

/// `RTSUnit::Unlink`: out of the tile chain.
fn unlink_in(c: &mut Units, unit: usize) {
    if c.checks_links() {
        check_neighbours(c, unit, c"RTSUnit::Unlink (before)");
    }
    let (next, prev) = link_pair(c, unit).unwrap_or((0, 0));
    if next != 0 {
        set_link(c, next, LinkSlot::Prev, prev);
    }
    if prev != 0 {
        if prev == HEAD {
            set_first(c, next);
        } else {
            set_link(c, prev, LinkSlot::Next, next);
        }
    }
    set_link(c, unit, LinkSlot::Next, 0);
    set_link(c, unit, LinkSlot::Prev, 0);
}

/// Locate the insertion point from the current neighbours. Resorting
/// stops between equal keys; fresh placements stop before the next equal
/// key. The chain head is a sentinel, never a unit.
fn resort_after(units: &Units, x: i32, link: RtsUnitLink) -> usize {
    let RtsUnitLink { prev, mut next } = link;
    let mut at = if prev == HEAD { next } else { prev };
    if next == 0 {
        next = prev;
    }
    while next != 0 && at != HEAD {
        let left = units.get_by_handle(at as u64).expect("live left neighbour");
        if left.rts.mTileX > x {
            next = at;
            at = left.tile_node.expect("linked neighbour").prev;
        } else {
            let right = units.get_by_handle(next as u64).expect("live right neighbour");
            if right.rts.mTileX >= x {
                break;
            }
            at = next;
            next = right.tile_node.expect("linked neighbour").next;
        }
    }
    at
}

fn place_after(units: &Units, mut at: usize, x: i32) -> usize {
    let mut next = first_in(units);
    if at == 0 {
        at = HEAD;
    } else {
        let anchor = units.get_by_handle(at as u64).expect("live creator");
        match x.cmp(&anchor.rts.mTileX) {
            std::cmp::Ordering::Equal => return at,
            std::cmp::Ordering::Less => {
                at = anchor.tile_node.expect("linked creator").prev;
                while at != HEAD {
                    let u = units.get_by_handle(at as u64).expect("live previous unit");
                    if x >= u.rts.mTileX {
                        break;
                    }
                    at = u.tile_node.expect("linked unit").prev;
                }
                return at;
            }
            std::cmp::Ordering::Greater => next = anchor.tile_node.expect("linked creator").next,
        }
    }
    while next != 0 {
        let u = units.get_by_handle(next as u64).expect("live next unit");
        if x <= u.rts.mTileX {
            break;
        }
        at = next;
        next = u.tile_node.expect("linked unit").next;
    }
    at
}

#[derive(Clone, Copy)]
pub(super) enum Change {
    Unlink,
    Link(usize),
    Queue(u64),
    Place { anchor: usize, x: i32 },
    Resort,
    Reset,
}

impl Change {
    pub(super) fn apply_in(self, w: &mut crate::World, handle: u64) {
        let units = w.units_mut();
        let mut unit = handle as usize;
        match self {
            Self::Queue(creator) => {
                if let Some(id) = units.id_of_handle(handle) {
                    units.add_holder(id);
                    w.active_lists.placements.push((handle, creator));
                }
                return;
            }
            Self::Reset => {
                units.chain_first = None;
                return;
            }
            Self::Unlink => unlink_in(units, unit),
            Self::Link(after) => link_after(units, unit, after),
            Self::Place { anchor, x } => {
                let at = place_after(units, anchor, x);
                link_after(units, unit, at);
            }
            Self::Resort => {
                let Some(cx) =
                    units.get_by_handle(handle).and_then(|u| u.unit.mComplexUnit).and_then(|id| units.get(id))
                else {
                    return;
                };
                let Some(link) = cx.tile_node else { return };
                if link.prev == HEAD && link.next == 0 {
                    return;
                }
                unit = cx.as_handle() as usize;
                let x = cx.rts.mTileX;
                unlink_in(units, unit);
                let at = resort_after(units, x, link);
                link_after(units, unit, at);
            }
        }
        // StoreLinked only publishes membership. An intermediate detached
        // state in a link/resort is never visible outside this transaction.
        w.with_unit_store_ctx(|s, _| s.sync_map_link(unit as u64));
    }
}

pub fn queue_in(world: &mut crate::World, unit: u64, creator: u64) {
    Change::Queue(creator).apply_in(world, unit)
}

pub fn link_in(world: &mut crate::World, unit: u64, after: usize) {
    Change::Link(after).apply_in(world, unit);
}
/// Capture the tile x before callbacks, and ignore an invalidated creator.
#[cfg(not(test))]
fn place_entry(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64, creator: u64) {
    use super::uck_dispatch::game;
    let Some((class, x, anchor)) = owner.inspect(|w| {
        let u = w.units().get_by_handle(unit)?;
        let cls = u.unit.mUnitClass.and_then(|id| w.class(id));
        if !u.rts.mIsValid {
            let (id, x, y) = (u.rts.mUnitID, u.rts.mTileX, u.rts.mTileY);
            let name = cls.map_or("", |cls| cls.name_str());
            eprintln!("EE-UNITLIST: placement skips a removed unit (id {id:08x}, {name}, tile {x},{y})");
            return None;
        }
        let anchor = w.units().get_by_handle(creator).map_or(0, |at| {
            if at.rts.mIsValid && at.rts.mTileNode.is_some() && at.tile_node.is_some_and(|l| l.prev != 0) {
                creator as usize
            } else {
                let id = at.rts.mUnitID;
                eprintln!("EE-UNITLIST: placement after a unit no longer in the list (id {id:08x}), from the head");
                0
            }
        });
        Some((cls.map_or(0, |c| c.as_handle()), u.rts.mTileX, anchor))
    }) else {
        return;
    };
    game::tile_membership(class, unit, true);
    let Some((tx, ty)) = owner.inspect(|w| w.units().get_by_handle(unit).map(|u| (u.rts.mTileX, u.rts.mTileY))) else {
        return;
    };
    crate::app::minimap::live::move_unit(unit, crate::app::minimap::live::Movement::Place([tx, ty]));
    let Some(region) = owner.inspect(|w| {
        let u = w.units().get_by_handle(unit)?;
        let cls = u.unit.mUnitClass.and_then(|id| w.class(id));
        u.rts.mTileNode?;
        Some(u.rts.mTile.and_then(|pos| w.map()?.tile_at_pos(pos)).map(|_| cls.map_or(0, |c| c.as_handle())))
    }) else {
        return;
    };
    if let Some(class) = region {
        game::region_membership(class, unit, true);
        super::host_fwd::update_influence(unit, crate::cp::influence::InfluenceChange::Place);
    }
    // Publish chain and store membership before either contact callback.
    let contacts = owner.update(|world| {
        Change::Place { anchor, x }.apply_in(world, unit);
        world.units().get_by_handle(unit).is_some_and(|u| u.unit.mHitPoints > 0 && u.complex.mIsCollidable != 0)
    });
    if contacts {
        crate::units::cu_world::clear_contacts(&mut crate::units::cu_body::game::Game::default(), unit);
        crate::units::cu_body::find_contacts(&mut crate::units::cu_body::game::Game::default(), unit);
    }
}

#[cfg(not(test))]
pub fn flush_in(owner: &dyn crate::world::game_hooks::GameWorld) {
    flush_with(owner, |_| {});
}

/// Run the optional chain check at the start of the physics flush, before
/// any queued placement can modify that chain.
#[cfg(not(test))]
pub fn flush_physics(owner: &dyn crate::world::game_hooks::GameWorld) {
    flush_with(owner, |units| check_list(units, c"EEPhysics::FlushWorld (start)"));
}

#[cfg(not(test))]
fn flush_with(owner: &dyn crate::world::game_hooks::GameWorld, check: impl FnOnce(&Units)) {
    let lists = crate::app::active::Lists::Session(owner);
    for (unit, creator) in lists.placements(check) {
        place_entry(owner, unit, creator);
    }
    for (unit, _) in lists.take_placements() {
        super::cu_fwd_view::release_unit_ref(unit);
    }
}

pub fn reset_in(world: &mut crate::World) {
    Change::Reset.apply_in(world, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placement_and_resort_keep_the_original_equal_x_order() {
        use crate::world::unit::{RtsUnitLink, Unit, Units};
        let mut units = Units::new();
        let head = HEAD;
        let [a, b, c] = [10, 20, 30].map(|x| {
            let mut unit = Unit::new(true);
            unit.rts.mTileX = x;
            units.insert(Box::new(unit), false).1 as usize
        });
        set_first(&mut units, a);
        for (prev, current, next) in [(head, a, b), (a, b, c), (b, c, 0)] {
            units.get_by_handle_mut(current as u64).unwrap().tile_node = Some(RtsUnitLink { prev, next });
        }
        assert_eq!(place_after(&units, 0, 20), a);
        assert_eq!(place_after(&units, b, 20), b);
        assert_eq!(place_after(&units, c, 20), b);
        assert_eq!(place_after(&units, b, 5), head);
        assert_eq!(place_after(&units, a, 35), c);
        assert_eq!(resort_after(&units, 20, RtsUnitLink { prev: a, next: b }), a);
        assert_eq!(resort_after(&units, 20, RtsUnitLink { prev: b, next: c }), b);
        assert_eq!(resort_after(&units, 5, RtsUnitLink { prev: c, next: 0 }), head);
        assert_eq!(resort_after(&units, 35, RtsUnitLink { prev: head, next: a }), c);
    }

    #[test]
    fn the_queue_is_placed_released_and_emptied() {
        let mut w = crate::World::new();
        let [(id, a), (next, b)] = [(); 2].map(|_| {
            let mut u = crate::world::Unit::new(true);
            u.rts.mIsValid = true;
            u.tile_node = Some(Default::default());
            w.units_mut().insert(Box::new(u), true)
        });
        let start = w.units().holders(id).unwrap();
        Change::Queue(0).apply_in(&mut w, a);
        Change::Queue(a).apply_in(&mut w, b);
        assert_eq!(w.units().holders(id), Some(start + 1));
        assert_eq!(w.units().holders(next), Some(start + 1));
        let snapshot = {
            let cell = std::cell::RefCell::new(&mut w);
            crate::app::active::Lists::InWorld(&cell).placements(|units| assert!(units.get_by_handle(a).is_some()))
        };
        assert_eq!(snapshot, [(a, 0), (b, a)]);
        for (unit, creator) in snapshot {
            Change::Place { anchor: creator as usize, x: 0 }.apply_in(&mut w, unit);
        }
        assert_eq!(first_in(w.units()), a as usize);
        assert_eq!(link_pair(w.units(), b as usize), Some((0, a as usize)));
        Change::Queue(a).apply_in(&mut w, b);
        let release = {
            let cell = std::cell::RefCell::new(&mut w);
            crate::app::active::Lists::InWorld(&cell).take_placements()
        };
        assert_eq!(release, [(a, 0), (b, a), (b, a)]);
        for (unit, _) in release {
            let id = w.units().id_of_handle(unit).unwrap();
            w.units_mut().release_holder(id);
        }
        assert!(w.active_lists.placements.is_empty());
        assert_eq!(w.units().holders(id), Some(start));
        assert_eq!(w.units().holders(next), Some(start));
    }

    #[test]
    fn the_tile_chain_links_after_a_head_or_a_unit() {
        let mut w = crate::World::new();
        let [a, b, c] = [(); 3].map(|_| {
            let mut u = crate::world::Unit::new(true);
            u.rts.mIsValid = true;
            u.tile_node = Some(Default::default());
            w.units_mut().insert(Box::new(u), true).1 as usize
        });
        for (unit, after) in [(a, HEAD), (b, HEAD), (c, b)] {
            Change::Link(after).apply_in(&mut w, unit as u64);
        }
        let chain = |world: &crate::World| {
            check_list(world.units(), c"test");
            let mut v = Vec::new();
            let mut u = first_in(world.units());
            while u != 0 {
                v.push(u);
                u = link_pair(world.units(), u).unwrap().0;
            }
            v
        };
        assert_eq!(chain(&w), [b, c, a]);
        let id = w.units().id_of_handle(b as u64).unwrap();
        let moving = w.units_mut().get_mut(id).unwrap();
        moving.unit.mComplexUnit = Some(id);
        moving.rts.mTileX = 1;
        Change::Resort.apply_in(&mut w, b as u64);
        assert_eq!(chain(&w), [c, a, b]);
        w.units_mut().get_mut(id).unwrap().rts.mTileX = -1;
        Change::Resort.apply_in(&mut w, b as u64);
        assert_eq!(chain(&w), [b, c, a]);
        Change::Unlink.apply_in(&mut w, b as u64);
        assert_eq!(chain(&w), [c, a]);
        assert_eq!(link_pair(w.units(), c).unwrap().1, HEAD);
        Change::Unlink.apply_in(&mut w, a as u64);
        assert_eq!(chain(&w), [c]);
        Change::Unlink.apply_in(&mut w, c as u64);
        assert!(chain(&w).is_empty());
    }
}
