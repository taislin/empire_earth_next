//! TEST ONLY (EE-SIM --effect-sweep; tools/sim_capture.py --profile effects): the effects' sweep (R4.4, fourteenth
//! round; in Rust since the graphics + LLE cluster's second round). No gate game makes most effect kinds, so when the
//! game ends this makes each kind of [`SWEEP`] in the game's world, through each entry point that makes it, from the
//! first two graphic effects of the kind (0x43 and 0x44 have none in the data: they borrow the first blast wave's and
//! teleport's, their kind set for the creation only), on the newest unit on the map of the first player with one (A)
//! and of the next (B; A's own when none): on A, at A's position, from A to B, from A to B's position, between the two
//! positions, at A's location (a transformation) or along the line from A's position to B's; the weapon-point kinds on
//! the armed unit. Then three manager updates, the effect saved, a load-time effect of its kind loaded from those
//! bytes, its pointers repaired and saved again (the copy is left out of the manager: its resources released, the
//! object kept), forty updates more and the effect destroyed. EFSW holds one record per case: the kind, the graphic
//! effect's row, the entry, the creation's result, whether it made an effect, whether the effect lived to its save, the
//! load's and repair's results and the length and FNV-1a 64 of both saves, then the first save's bytes. Only EFSW,
//! EFST and EFMU are written, and no other thread's records while it runs.

// the C longs' widths differ by platform (a cast to the same type on Windows)
#![allow(clippy::unnecessary_cast)]

use crate::gfx::effect_reads::EffectScope;
use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeTransformation, GeVector};
use ee_sim::world::view::{PlayerSlots, PlayerUnitScan};
use ee_sim::world::UnitView;

use crate::gfx::effect_manager::EeGfxEffectEntry;
use crate::gfx::effect_obj::{self as obj};
use crate::gfx::effect_reads::{self, Gobj};
use crate::gfx::ffi_manager::{self as mgr, EeGfxEffectArgs, EeGfxEffectManager, EFMU, EFST};

const EFSW: u32 = mgr::tag(b"EFSW");

#[derive(Clone, Copy)]
enum Entry {
    OnUnit,
    AtPoint,
    BetweenUnits,
    UnitToPoint,
    BetweenPoints,
    Transformation,
    Line,
}

/// One case: the kind, the entry, the kind whose graphic effects it borrows (0: its own), made by the armed unit.
struct Case(i32, Entry, i32, bool);

use Entry::*;

/// The swept cases, in the capture's order (see tools/sim_capture.py's effects profile).
const SWEEP: &[Case] = &[
    Case(0x18, OnUnit, 0, false),
    Case(0x18, AtPoint, 0, false),
    Case(0x1b, AtPoint, 0, false),
    Case(0x21, BetweenUnits, 0, false),
    Case(0x23, OnUnit, 0, false),
    Case(0x25, BetweenPoints, 0, false),
    Case(0x26, BetweenUnits, 0, false),
    Case(0x27, OnUnit, 0, false),
    Case(0x33, UnitToPoint, 0, false),
    Case(0x3f, OnUnit, 0, false),
    Case(0x42, OnUnit, 0, false),
    Case(0x43, UnitToPoint, 0x18, false),
    Case(0x44, OnUnit, 0x3f, false),
    Case(0x45, OnUnit, 0, false),
    Case(0x46, OnUnit, 0, false),
    // the other 3D kinds an entry point makes (not 0x39: its first row faults in GetMedia from its SetUp)
    Case(0x24, OnUnit, 0, false),
    Case(0x28, OnUnit, 0, false),
    Case(0x47, OnUnit, 0, false),
    Case(0x3c, AtPoint, 0, false),
    Case(0x02, OnUnit, 0, false),
    Case(0x02, AtPoint, 0, false),
    Case(0x40, BetweenUnits, 0, false),
    Case(0x40, UnitToPoint, 0, false),
    Case(0x41, OnUnit, 0, false),
    Case(0x41, UnitToPoint, 0, false),
    Case(0x34, OnUnit, 0, false),
    Case(0x35, OnUnit, 0, false),
    Case(0x29, OnUnit, 0, false),
    Case(0x2b, OnUnit, 0, false),
    Case(0x2b, AtPoint, 0, false),
    Case(0x2c, OnUnit, 0, false),
    Case(0x1e, OnUnit, 0, false),
    Case(0x3a, OnUnit, 0, false),
    Case(0x3a, AtPoint, 0, false),
    Case(0x3b, OnUnit, 0, false),
    Case(0x3b, AtPoint, 0, false),
    Case(0x20, AtPoint, 0, false),
    // the 2D kinds (not 0x09, 0x14, 0x30 on an unarmed unit: their start faults without weapon tag points)
    Case(0x03, OnUnit, 0, false),
    Case(0x04, OnUnit, 0, false),
    Case(0x05, OnUnit, 0, false),
    Case(0x06, OnUnit, 0, false),
    Case(0x07, OnUnit, 0, false),
    Case(0x08, OnUnit, 0, false),
    Case(0x0a, OnUnit, 0, false),
    Case(0x0d, OnUnit, 0, false),
    Case(0x0e, OnUnit, 0, false),
    Case(0x0f, OnUnit, 0, false),
    Case(0x10, OnUnit, 0, false),
    Case(0x12, OnUnit, 0, false),
    Case(0x2e, OnUnit, 0, false),
    Case(0x2f, OnUnit, 0, false),
    Case(0x06, AtPoint, 0, false),
    Case(0x08, AtPoint, 0, false),
    Case(0x0b, AtPoint, 0, false),
    Case(0x12, AtPoint, 0, false),
    Case(0x22, AtPoint, 0, false),
    Case(0x2e, AtPoint, 0, false),
    Case(0x31, AtPoint, 0, false),
    Case(0x32, AtPoint, 0, false),
    Case(0x16, BetweenUnits, 0, false),
    Case(0x22, Transformation, 0, false),
    Case(0x32, Transformation, 0, false),
    Case(0x0c, Line, 0, false),
    Case(0x2e, Line, 0, false),
    // the three weapon-point kinds on the armed unit (none: the cases are skipped)
    Case(0x09, OnUnit, 0, true),
    Case(0x14, BetweenUnits, 0, true),
    Case(0x14, UnitToPoint, 0, true),
    Case(0x30, BetweenUnits, 0, true),
    Case(0x30, UnitToPoint, 0, true),
    // the square marching icons with the circular ones' graphic effects
    Case(0x0f, OnUnit, 0x10, false),
];

/// A swept unit: on the map, alive, with stats (and a tile node), its complex unit placed.
fn placed(world: &ee_sim::World, u: &UnitView<'_>) -> bool {
    let Some(c) = u.complex_unit_in(world) else { return false };
    u.hit_points() > 0 && u.stats().is_some() && c.has_tile_node() && c.tile_xy().0 != -10000
}

/// The simulation is stopped for the entire sweep. Model lookups and effect
/// callbacks run after collecting the candidates, outside the world borrow.
#[derive(Clone, Copy)]
struct Endpoint {
    handle: u64,
    position: Option<Ge3DPoint>,
    location: GeTransformation,
}

#[derive(Default)]
struct SweepUnits {
    units: [Option<Endpoint>; 2],
    candidates: Vec<(Endpoint, usize, u32)>,
}

impl PlayerUnitScan for SweepUnits {
    fn player<'a>(&mut self, sim_world: &'a ee_sim::World, _slot: usize, chain: impl Iterator<Item = UnitView<'a>>) {
        let mut newest = None;
        for u in chain {
            if !placed(sim_world, &u) {
                continue;
            }
            let c = u.complex_unit_in(sim_world).expect("a placed unit's complex unit");
            let source = Endpoint {
                handle: u.handle(),
                position: effect_reads::try_unit_position_in(sim_world, &u),
                location: effect_reads::physical(&c).location,
            };
            newest = Some(source);
            self.candidates.push((source, effect_reads::animation(&c), c.complex_fields().mWeaponTagPoint));
        }
        if let Some(slot) = self.units.iter_mut().find(|slot| slot.is_none()) {
            *slot = newest;
        }
    }
}

/// Run after the simulation stops. Resolve the manager through the registered game
/// so the driver cannot pass a stale manager from a previous game.
pub fn ee_gfx_effects_sweep(world: &ee_sim::world::WorldRead) {
    let w = mgr::mworld();
    let m = (w.current)();
    if m.is_null() {
        return;
    }
    let session = mgr::session(m);
    let token = EffectScope { world, session: &session };
    let tags = [EFSW, EFST, EFMU];
    let recording = &session.recording;
    recording.only(&tags);
    recording.exclusive(true);
    let graphic = obj::world().unit_graphic;
    let mut scan = SweepUnits::default();
    assert!(token.world.scan_player_units(PlayerSlots::Installed, 1, &mut scan), "the world");
    let SweepUnits { units, candidates } = scan;
    let mut armed = None;
    for (source, anim, weapon) in candidates {
        let model = graphic(std::ptr::null_mut(), source.handle);
        if model == 0 {
            continue;
        }
        if let Some(list) = Gobj(model as usize).weapon_tags(anim) {
            if (weapon as usize) < list.len() {
                armed = Some(source);
            }
        }
    }
    if let Some(first) = units[0] {
        let b = units[1].unwrap_or(first);
        token.session.graphic_effects.with_capture_detail(|| {
            for case in SWEEP {
                let &Case(kind, entry, borrowed, needs_arms) = case;
                let a = if needs_arms {
                    let Some(armed) = armed else { continue };
                    armed
                } else {
                    first
                };
                let source = if borrowed != 0 { borrowed } else { kind };
                let mut rows = 0;
                let count = token.session.graphic_effects.count();
                let mut row = 0u32;
                while row < count && rows < 2 {
                    let g = token.session.graphic_effects.get(row) as u64;
                    if g == 0 || token.graphic(g as usize).fields().mKind as i32 != source {
                        row += 1;
                        continue;
                    }
                    rows += 1;
                    sweep_case(token, m, kind, entry, g, row, [a, b]);
                    row += 1;
                }
            }
        });
    }
    recording.exclusive(false);
    recording.only(&[]);
}

/// One case's creation, steps, save, copy, destruction and record.
fn sweep_case(
    token: EffectScope<'_>,
    m: *mut EeGfxEffectManager,
    kind: i32,
    entry: Entry,
    g: u64,
    row: u32,
    [a, b]: [Endpoint; 2],
) {
    let w = mgr::mworld();
    // As in the live constructors, only a selected endpoint needs a tile.
    let at = a.position.expect("the unit's tile");
    let to = b.position.expect("the unit's tile");
    let location = a.location;
    let (a, b) = (a.handle, b.handle);
    let mut handle = 0u32;
    let own_kind = token.graphic(g as usize).fields().mKind;
    token.graphic(g as usize).set_kind(kind as _);
    let mut args = EeGfxEffectArgs { graphic_effect: g, ..EeGfxEffectArgs::default() };
    match entry {
        OnUnit => {
            args.entry = EeGfxEffectEntry::Unit;
            args.unit = a;
        }
        AtPoint => {
            args.entry = EeGfxEffectEntry::Placed;
            args.at = at;
        }
        BetweenUnits => {
            args.entry = EeGfxEffectEntry::BetweenUnits;
            args.unit = a;
            args.to_unit = b;
        }
        UnitToPoint => {
            args.entry = EeGfxEffectEntry::UnitToPoint;
            args.unit = a;
            args.at = to;
        }
        Transformation => {
            args.entry = EeGfxEffectEntry::Transformation;
            args.transformation = location;
        }
        Line => {
            args.entry = EeGfxEffectEntry::Line;
            args.line = Ge3DLine { start: at, direction: GeVector { x: to.x - at.x, y: to.y - at.y, z: to.z - at.z } };
        }
        BetweenPoints => {
            args.entry = EeGfxEffectEntry::Between;
            args.at = at;
            args.to = to;
        }
    }
    let result = mgr::create_with(token, m, &args, &mut handle);
    token.graphic(g as usize).set_kind(own_kind);
    for _ in 0..3 {
        mgr::ee_gfx_manager_update(token.world, m);
    }
    let made = mgr::ee_gfx_manager_find(m, handle);
    let (mut load, mut repair) = (-1, -1);
    let mut lengths = [0u32; 2];
    let mut hashes = [mgr::FNV_START; 2];
    let mut bytes = Vec::new();
    if !made.is_null() {
        let first = (w.memory_file)();
        // SAFETY: a live effect; the memory file
        unsafe { obj::ee_gfx_effect_save(token, made, &first, w.save_major, w.save_minor) };
        let copy = mgr::ee_gfx_effect_new_loaded(kind as u32);
        let second = (w.memory_file)();
        if !copy.is_null() {
            (w.memory_file_rewind)(first.context);
            // SAFETY: the copy; the memory files
            unsafe {
                load = obj::ee_gfx_effect_load(token, copy, &first, w.save_major, w.save_minor);
                repair = obj::ee_gfx_effect_repair(token, copy);
                obj::ee_gfx_effect_save(token, copy, &second, w.save_major, w.save_minor);
            }
            obj::ee_gfx_effect_release_resources(copy);
        }
        for (i, f) in [&first, &second].into_iter().enumerate() {
            let data = mgr::memory_bytes(f);
            lengths[i] = data.len() as u32;
            hashes[i] = mgr::fnv(mgr::FNV_START, &data);
            if i == 0 {
                bytes = data;
            }
        }
        (w.memory_file_free)(first.context);
        (w.memory_file_free)(second.context);
    }
    for _ in 0..40 {
        mgr::ee_gfx_manager_update(token.world, m);
    }
    if handle != 0 {
        mgr::ee_gfx_manager_destroy(m, handle);
    }
    mgr::ee_gfx_manager_update(token.world, m);
    let mut words = vec![
        kind as u32,
        row,
        entry as u32,
        result as u32,
        u32::from(handle != 0),
        u32::from(!made.is_null()),
        load as u32,
        repair as u32,
    ];
    for i in 0..2 {
        words.extend_from_slice(&[lengths[i], hashes[i] as u32, (hashes[i] >> 32) as u32]);
    }
    token.session.recording.commit(EFSW, &mgr::capture_payload(&words, &bytes));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The cases as (kind, entry, borrowed kind, armed).
    pub(crate) fn cases() -> Vec<(i32, u32, i32, bool)> {
        SWEEP.iter().map(|&Case(k, e, b, a)| (k, e as u32, b, a)).collect()
    }
}
