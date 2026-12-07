//! The classic_lua units host's operations whose bodies moved to Rust in the AI Thread cluster's round 8 (were
//! EECPNextUnits.cpp's): the enemies near a tile through the fog (the influence table's region sums and the regions'
//! units), the citizen upgrade test, the tribute, the epoch's wall and gate classes and the Lua verbs' placement
//! search. What only C++ holds is one `ee_ai_units_host_cpp` case each (EE_AI_UNITS_HOST_* from 134). (The wall path
//! and the wall routes are the Paths lane's: units_more.rs over ee_sim::astar pm_entry.rs, request.rs.)

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use super::more;
use super::*;
use crate::ai::CpHandle;
use crate::astar::modifier_obj::mod_host_influence;
use crate::world::{UnitView, WorldView};

// ---- the C++ host's cases these bodies ask (EECPNextUnits.cpp ee_ai_units_host_cpp)
/// the tech node `a`'s researched event; the event `a`'s effect count (-1: no event), its effect `b`; the effect
/// `a`'s kind (bits 48..63), unit class (16..47) and attribute (0..15) (-1: none)
pub const EE_AI_UNITS_HOST_NODE_EVENT: i32 = 134;
pub const EE_AI_UNITS_HOST_EVENT_EFFECTS: i32 = 135;
pub const EE_AI_UNITS_HOST_EVENT_EFFECT: i32 = 136;
pub const EE_AI_UNITS_HOST_EFFECT_FIELDS: i32 = 137;
/// the player `a`'s `TakeResource(b, c)`, `AddResource(b, c)`, `AddTribute(b >> 32, (int32_t)b, c)`
pub const EE_AI_UNITS_HOST_TAKE_RESOURCE: i32 = 138;
pub const EE_AI_UNITS_HOST_ADD_RESOURCE: i32 = 139;
pub const EE_AI_UNITS_HOST_ADD_TRIBUTE: i32 = 140;

use super::cpp_call as cpp;

/// The operations whose bodies are Rust (None: the others').
pub(super) fn op(op: i32, me: CpHandle, a: i64, b: i64, c: i64) -> Option<i64> {
    Some(match op {
        more::EE_AI_UNITS_HOST_ENEMY_NEAR_ALL => enemy_near_all(me, a as i32, b as i32) as i64,
        more::EE_AI_UNITS_HOST_CITIZEN_UPGRADE => i64::from(citizen_upgrade(me, a)),
        more::EE_AI_UNITS_HOST_TRIBUTE => {
            let (to, receiver_cp, sender) = crate::ai::ai_world_read(|t| {
                let receiver = WorldView::global(t).and_then(|w| w.player(a as usize));
                let sender = crate::ai::player_view(t, me).map_or(0, |p| p.id());
                (
                    receiver.map_or(0, |p| p.handle()) as i64,
                    receiver.map_or(0, |p| p.computer_player_handle()),
                    sender as i32,
                )
            });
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
            0
        }
        EE_AI_UNITS_HOST_WALL_CLASS => epoch_class(me, PLCE_WALL_CLASS, crate::cp::place_game::ee_cp_wall_class),
        more::EE_AI_UNITS_HOST_GATE_CLASS => epoch_class(me, PLCE_GATE_CLASS, crate::cp::place_game::ee_cp_gate_class),
        _ => return None,
    })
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
fn epoch_class(me: CpHandle, method: u32, class: fn(i32) -> i32) -> i64 {
    let scope = Plce::open(me, method);
    let epoch = crate::ai::ai_world_read(|t| {
        crate::ai::player_view(t, me).and_then(|p| p.tech_tree()).map_or(0, |tree| tree.current_epoch())
    });
    let r = class(epoch as i32) as i64;
    scope.i(r);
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
fn enemy_near_all(me: CpHandle, x: i32, y: i32) -> i32 {
    let (table, size) = mod_host_influence();
    let table = table.cast::<crate::cp::influence::EeCpInfluence>();
    if table.is_null() {
        return 0;
    }
    let size = size as i32;
    crate::ai::ai_world_read(|t| {
        let Some(w) = WorldView::global(t) else { return 0 };
        let Some(map) = w.map() else { return 0 };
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
        let Some(pid) = crate::ai::player_view(t, me).map(|p| p.id()) else { return 0 };
        // SAFETY: the live influence table
        let count = crate::cp::ffi::influence_enemies(unsafe { &*table }, w.handle(), pid, regions, true, true);
        if count <= 0 {
            return count;
        }
        let units_table = map.unit_regions();
        if units_table.is_null() {
            return 0;
        }
        // SAFETY: the map's live regions
        let units = unsafe { &*units_table }.collect(left, top, right, bottom);
        let unit_ids: Vec<crate::ids::UnitId> =
            crate::ai::ai_world(|world| units.iter().filter_map(|&u| crate::ai::unit_id_in(world, u as u64)).collect());
        let mut n: i32 = 0;
        for uid in unit_ids {
            let Some(v) = UnitView::of_id(t, uid) else { continue };
            let theirs = v.player().is_none_or(|q| q.handle() != me.0);
            let attack: f32 = v.stats().map_or(0.0, |s| s.upgrade().fields.mAttack);
            let timer: i32 = v.complex_fields().mTargetSearchTimer;
            if theirs && attack != 0.0 && timer <= 60000 {
                n += 1;
            }
        }
        n
    })
}

/// The classic research manager's citizen test (EECPResearchManager::ChooseResearch): a tech whose researched event
/// improves a citizen's gathering (effect kind 2 on the citizen classes 0x20, 0x1e0, attributes 0x1a-0x1d, 0x1f-0x21).
fn citizen_upgrade(me: CpHandle, node: i64) -> bool {
    let me_ptr = me.as_ptr();
    let event = cpp(EE_AI_UNITS_HOST_NODE_EVENT, me_ptr, node, 0, 0, std::ptr::null_mut());
    let n = cpp(EE_AI_UNITS_HOST_EVENT_EFFECTS, me_ptr, event, 0, 0, std::ptr::null_mut());
    for e in 0..n.max(0) {
        let effect = cpp(EE_AI_UNITS_HOST_EVENT_EFFECT, me_ptr, event, e, 0, std::ptr::null_mut());
        let f = cpp(EE_AI_UNITS_HOST_EFFECT_FIELDS, me_ptr, effect, 0, 0, std::ptr::null_mut());
        if f != -1 && effect_improves_citizen(f) {
            return true;
        }
    }
    false
}

/// [`EE_AI_UNITS_HOST_EFFECT_FIELDS`]'s packed fields: a citizen's gathering improved.
fn effect_improves_citizen(f: i64) -> bool {
    let (kind, class, attribute) = ((f >> 48) & 0xffff, (f >> 16) as u32, f & 0xffff);
    kind == 2 && (class == 0x20 || class == 0x1e0) && matches!(attribute, 0x1a..=0x1d | 0x1f..=0x21)
}
