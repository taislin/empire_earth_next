//! The classic_lua units host's operations whose bodies moved to Rust in the AI Thread cluster's round 8 (were
//! EECPNextUnits.cpp's): the enemies near a tile through the fog (the influence table's region sums and the regions'
//! units), the citizen upgrade test, the tribute, the epoch's wall and gate classes and the Lua verbs' placement
//! search. What only C++ holds is one `ee_ai_units_host_cpp` case each (EE_AI_UNITS_HOST_* from 134). (The wall path
//! and the wall routes are the Paths lane's: units_more.rs over ee_sim::astar pm_entry.rs, request.rs.)

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use super::more;
use super::*;
use crate::ai::CpHandle;
use crate::world::UnitView;

// ---- the C++ host's cases these bodies ask (EECPNextUnits.cpp ee_ai_units_host_cpp)
/// the player `a`'s `TakeResource(b, c)`, `AddResource(b, c)`, `AddTribute(b >> 32, (int32_t)b, c)`
pub const EE_AI_UNITS_HOST_TAKE_RESOURCE: i32 = 138;
pub const EE_AI_UNITS_HOST_ADD_RESOURCE: i32 = 139;
pub const EE_AI_UNITS_HOST_ADD_TRIBUTE: i32 = 140;

use super::cpp_call as cpp;

/// The caller has validated the destination before charging any resource.
/// Resolve it again for each transfer, since notifications may reenter the game.
pub(super) fn tribute(g: &Game<'_>, other: i32, resource: u64, amount: i32) {
    let receiver = g.world.player(other as usize);
    let to = receiver.as_ref().map_or(0, |p| p.handle()) as i64;
    let receiver_cp = receiver.as_ref().map_or(0, |p| p.computer_player_handle());
    let sender = g.me.id() as i32;
    let me = g.me_ptr;
    let (b, c) = (resource as i64, amount as i64);
    let me_ptr = me.as_ptr();
    let me64 = me.0 as i64;
    cpp(EE_AI_UNITS_HOST_TAKE_RESOURCE, me_ptr, me64, b, c, std::ptr::null_mut());
    cpp(EE_AI_UNITS_HOST_ADD_TRIBUTE, me_ptr, me64, b & 0xffff_ffff, c, std::ptr::null_mut());
    cpp(EE_AI_UNITS_HOST_ADD_RESOURCE, me_ptr, to, b, c, std::ptr::null_mut());
    cpp(EE_AI_UNITS_HOST_ADD_TRIBUTE, me_ptr, to, (1 << 32) | (b & 0xffff_ffff), c, std::ptr::null_mut());
    if receiver_cp != 0 {
        crate::ai::next_game::next_event_add(
            CpHandle(receiver_cp),
            crate::ai::names::EVENT_TRIBUTE as i32,
            sender,
            c as i32,
        );
    }
}

pub(super) fn wall_class(g: &Game<'_>) -> i32 {
    epoch_class(g, PLCE_WALL_CLASS, crate::cp::place_game::ee_cp_wall_class)
}

pub(super) fn gate_class(g: &Game<'_>) -> i32 {
    epoch_class(g, PLCE_GATE_CLASS, crate::cp::place_game::ee_cp_gate_class)
}

/// PLCE's methods (ee/EECPPlaceCapture.h kPlce*)
const PLCE_GATE_CLASS: u32 = 43;
const PLCE_WALL_CLASS: u32 = 45;
const PLCE_NEXT_PLACE_SEARCH: u32 = 47;

/// A PLCE scope (TEST ONLY), closed when dropped.
struct Plce(std::cell::RefCell<Option<crate::cp::place_capture::EeCpPlaceScope>>);

impl Plce {
    fn open(me: CpHandle, method: u32) -> Plce {
        Plce(std::cell::RefCell::new(crate::cp::place_capture::scope_begin(me.0, method, false)))
    }
    fn i(&self, w: i64) -> &Self {
        if let Some(s) = self.0.borrow_mut().as_mut() {
            s.word(w as u32);
        }
        self
    }
    fn centers(&self, player: u64) {
        if let Some(s) = self.0.borrow_mut().as_mut() {
            s.record_centers(player);
        }
    }
}

impl Drop for Plce {
    fn drop(&mut self) {
        crate::cp::place_capture::scope_end(self.0.get_mut().take(), false)
    }
}

/// `EECPWallClass`, `EECPGateClass`: the class of the player's epoch.
fn epoch_class(g: &Game<'_>, method: u32, class: fn(i32) -> i32) -> i32 {
    let scope = Plce::open(g.me_ptr, method);
    let epoch = g.me.tech_tree().map_or(0, |tree| tree.current_epoch());
    let r = class(epoch as i32);
    scope.i(i64::from(r));
    r
}

/// `EECPNextPlaceSearch`: the Lua verbs' placement search (ee_sim::cp::placement next_place_search).
pub(super) fn place(me: CpHandle, p: &mut more::EeAiUnitsPlace<'_>) -> bool {
    let scope = Plce::open(me, PLCE_NEXT_PLACE_SEARCH);
    let units: Vec<i64> = p.units.iter().map(|&u| u as i64).collect();
    scope.i(p.unit_type as i64).i(p.mode as i64).i(p.x as i64).i(p.y as i64).i(p.first as i64).i(p.last as i64);
    scope.i(units.len() as i64);
    for &u in &units {
        scope.i(u);
    }
    scope.i(p.site as i64);
    let ctx = crate::cp::player_game::ctx_of(me.0);
    let found =
        crate::cp::place_game::next_place_search(&ctx, p.unit_type, p.mode, p.x, p.y, p.first, p.last, &units, p.site);
    p.out_x = found.x;
    p.out_y = found.y;
    p.out_gap = found.gap;
    let result = found.found != 0;
    scope.i(i64::from(result)).i(p.out_x as i64).i(p.out_y as i64).i(p.out_gap as i64);
    scope.centers(me.0);
    result
}

/// The classic build manager's HasEnemyNear through the fog (the manifest's "sees_all"): every armed unit not the
/// player's in the influence regions round the tile (one tile on small island and planet maps), idle searchers left
/// out -> their count (the enemy influence when it is 0 or less).
pub(super) fn enemy_near_all(g: &Game<'_>, map: &crate::world::MapView<'_>, x: i32, y: i32) -> i32 {
    let Some((table, size)) = g.world.influence_table() else { return 0 };
    let flags: u32 = map.as_map().fields.mMapCharacteristics;
    let height: i32 = map.as_map().rts.mL195610;
    let small = (flags & 1 == 1 || flags & 4 == 4) && height <= 0x2a;
    let r = if small { 1 } else { size };
    let (left, right, top, bottom) = (x - r, x + r, y - r, y + r);
    let regions = crate::cp::influence::EeCpRect {
        left: left / size,
        top: top / size,
        right: right / size,
        bottom: bottom / size,
    };
    let pid = g.me.id();
    let count = crate::cp::ffi::influence_enemies(table, g.world.handle(), pid, regions, true, true);
    if count <= 0 {
        return count;
    }
    let Some(units_table) = map.unit_regions_ref() else {
        return 0;
    };
    let units = units_table.collect(left, top, right, bottom);
    // Region collection may call into the engine. Once complete, all
    // unit and owner reads below can share a single world borrow.
    crate::ai::ai_world(|world| {
        units
            .into_iter()
            .filter_map(|handle| UnitView::from_world_handle(world, handle as u64))
            .filter(|v| {
                let theirs = v.player_in(world).is_none_or(|q| q.handle() != g.me_ptr.0);
                let attack = v.stats().map_or(0.0, |s| s.upgrade().fields.mAttack);
                theirs && attack != 0.0 && v.complex_fields().mTargetSearchTimer <= 60000
            })
            .count() as i32
    })
}

/// The classic research manager's citizen test (EECPResearchManager::ChooseResearch): a tech whose researched event
/// improves a citizen's gathering (effect kind 2 on the citizen classes 0x20, 0x1e0, attributes 0x1a-0x1d, 0x1f-0x21).
pub(super) fn citizen_upgrade(world: &crate::World, event_id: i32) -> bool {
    let table = &world.event_table;
    let Some(event) = table.event_by_id(event_id) else { return false };
    event.effects.iter().take(event.mNumEffects as usize).any(|&id| {
        table.effect_by_index(id as u32).is_some_and(|effect| {
            crate::ai::units_research::gathering_improvement(effect.mKind, effect.mUnitClass, effect.mAttribute)
        })
    })
}
