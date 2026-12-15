//! Gate building, replacement and placement. Tile and unit lists belong to the
//! current query, including nested fits during an editor highlight pass.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use ee_base::math::um::floor;

const ACTION_IDLE: u32 = 5000;
const ACTION_CLOSED: u32 = 15001;
/// a slow request's speed (`SpaceBuildingHasArrived`)
const ARRIVED_SPEED: f32 = 0.05;

#[derive(Clone, Copy)]
pub struct GatePlan {
    pub player: u64,
    pub class: u64,
}
pub enum WallFacing {
    Turned(u32),
    Highlight(u32),
    Clear,
}

impl WallFacing {
    /// Turning addresses the piece itself. Highlighting starts with a wall
    /// record and must follow its live complex link before changing colour.
    pub(super) fn apply(self, step: crate::units::step::UnitStep<'_>) -> Option<()> {
        let units = step.world.units_mut();
        let (tinted, direction) = match self {
            Self::Turned(direction) => {
                units.get_mut(step.key?)?.complex.mGateDirection = direction;
                return Some(());
            }
            Self::Clear => (false, 0),
            Self::Highlight(direction) => (true, direction),
        };
        let linked = units.get(step.key?)?.unit.mComplexUnit?;
        let c = &mut units.get_mut(linked)?.complex;
        if tinted && c.mIsTinted {
            return Some(());
        }
        let component = if tinted { 0. } else { 1. };
        c.mColor = ee_base::math::types::GeColor { red: component, green: 1., blue: component };
        c.mIsTinted = tinted;
        c.mGateDirection = direction;
        Some(())
    }
}

pub trait GateHost {
    fn owner_class(&mut self, index: i32, technology: i32) -> GatePlan;
    fn wall_type(&mut self, unit: u64) -> Option<u32>;
    fn condition(&mut self, unit: u64) -> f32;
    fn player_id(&mut self, player: u64) -> u32;
    fn rotate(&mut self, piece: u64, direction: i32, index: i32);
    fn link_parts(&mut self, a: u64, b: u64);
    fn start(&mut self, piece: u64, action: u32);
    fn post(&mut self, piece: u64) -> [f32; 3];
    fn height(&mut self, x: f32, y: f32) -> f32;
    fn place_post(&mut self, piece: u64, point: [f32; 3]);
    fn set_health(&mut self, piece: u64, health: f32);
    fn replacement(&mut self, unit: u64) -> (u64, i32);
    fn complex(&mut self, unit: u64) -> u64;
    fn part(&mut self, class: u64, gate: u64, index: i32) -> u64;
    fn owner(&mut self, unit: u64) -> u32;
    fn command(&mut self, unit: u64) -> u32;
    fn all_built_alive(&mut self, units: &[u64]) -> bool;
    fn tile(&mut self, unit: u64) -> [i32; 2];
    fn face(&mut self, unit: u64, facing: WallFacing);
    fn occupants(&mut self, tile: [i32; 2]) -> Vec<u64>;
    fn highlighted_on(&mut self, tile: [i32; 2]) -> Option<u32>;
    fn targetable(&mut self, unit: u64) -> bool;
    fn previous(&mut self, unit: u64) -> u64;
    fn next(&mut self, unit: u64) -> u64;
    fn append_part(&mut self, class: u64, unit: u64, corners: i32, out: &mut Vec<[i32; 2]>);
    fn created(&mut self, class: u64, unit: u64);
    fn close_head(&mut self, class: u64, unit: u64);
    fn complete_space(&mut self, unit: u64);
    fn sinking(&mut self, unit: u64) -> bool;
    fn waypoint(&mut self, unit: u64) -> [f32; 3];

    fn gate_tiles(&mut self, tile: [i32; 2], direction: i32) -> Vec<[i32; 2]>;
    fn on_tiles(&mut self, tiles: &[[i32; 2]], kind: Option<i32>, units: &mut Vec<u64>);
    fn level(&mut self, tiles: &[[i32; 2]]) -> bool;
    fn player_walls(&mut self, kind: i32, player: i32) -> Vec<u64>;
    fn fits(&mut self, tile: [i32; 2], direction: i32, kind: u32, units: &mut Vec<u64>) -> bool;
    fn ring(&mut self, unit: u64, radius: i32) -> Vec<[i32; 2]>;
}

/// The five pieces linked post 4, post 0, door 3, door 1, gate 2
/// (a missing piece's two links skipped: `gate_replaced`'s divergence; `build_gate` always has five)
fn link<H: GateHost + ?Sized>(h: &mut H, p: &[u64]) {
    for (a, b) in [(p[4], p[0]), (p[0], p[3]), (p[3], p[1]), (p[1], p[2])] {
        if a != 0 && b != 0 {
            h.link_parts(a, b);
        }
    }
}

/// `EEBuildGate(tile, player, technology, direction)`: the five wall pieces across a tile turned into a closed gate
/// of the technology's class for a player (the weakest wall's health, the posts on the lower ground); the energy
/// wall once space gates are available.
fn build_gate<H: GateHost + ?Sized>(
    h: &mut H,
    tile: [i32; 2],
    player: i32,
    technology: i32,
    direction: i32,
    mut replace: impl FnMut(&mut H, crate::units::uu_body::Replacement) -> u64,
) -> Option<(GatePlan, u64)> {
    let plan = h.owner_class(player, technology);
    let mut health = 1.0f32;
    let tiles = h.gate_tiles(tile, direction);
    let mut candidates = Vec::new();
    h.on_tiles(&tiles, None, &mut candidates);
    let walls: Vec<_> = candidates.into_iter().filter_map(|u| h.wall_type(u).map(|kind| (u, kind))).collect();
    let &(_, kind) = walls.first()?;
    if !h.fits(tile, direction, kind as u32, &mut Vec::new()) {
        return None;
    }
    let mut gate = Vec::new();
    for (j, &(wall, _)) in walls.iter().take(5).enumerate() {
        let ratio = h.condition(wall);
        if health >= ratio {
            health = ratio;
        }
        let id = h.player_id(plan.player);
        let piece =
            replace(h, crate::units::uu_body::Replacement { unit: wall, player: i64::from(id), class: plan.class });
        h.rotate(piece, direction, j as i32);
        gate.push(piece);
    }
    let mut post4 = h.post(gate[4]);
    let mut post0 = h.post(gate[0]);
    let z4 = h.height(post4[0], post4[1]);
    let z0 = h.height(post0[0], post0[1]);
    // `min(a, b)`: the macro's `a < b ? a : b`
    let z = if z4 < z0 { z4 } else { z0 };
    post4[2] = z;
    post0[2] = z;
    h.place_post(gate[4], post4);
    h.place_post(gate[0], post0);
    link(h, &gate);
    for index in [4, 0, 3, 1, 2] {
        h.start(gate[index], if index == 4 || index == 0 { ACTION_IDLE } else { ACTION_CLOSED });
    }
    h.set_health(gate[2], health);
    Some((plan, gate[2]))
}

/// `GateGateReplaced(gate, unit)`: the other four pieces of a gate whose gate piece was replaced (new owner and
/// class), turned and relinked; the posts idle, the doors on the new gate piece's action.
///
/// A deliberate divergence from the original (EEUCGate::GateReplaced, 0x6104ef): a piece that is gone
/// (`GetPart` null: a post or door destroyed while the gate piece lived) is skipped, with its links and its
/// action, where the original replaced the null unit and faulted (the transport capture's seed 7 at about 4,450
/// game s, an epoch's unit replacement on such a gate). On a broken chain `GetPart` can also answer the gate
/// piece itself or a piece already taken (the last linked part's previous part is then the gate): those are
/// skipped too, and a replacement inside a replacement (a piece left without a previous part looks like a gate
/// head to `EEReplaceUnit`) does nothing, where both recursed until the stack overflowed. A gate with all five
/// pieces is unchanged.
fn gate_replaced<H: GateHost + ?Sized>(
    h: &mut H,
    class: u64,
    gate: u64,
    unit: u64,
    mut replace_child: impl FnMut(&mut H, crate::units::uu_body::Replacement) -> u64,
) {
    let mut taken: Vec<u64> = Vec::with_capacity(4);
    let (new_class, direction) = h.replacement(unit);
    let mut pieces = [0u64; 5];
    pieces[2] = unit;
    for i in 0..=4 {
        if i == 2 {
            continue;
        }
        let complex = h.complex(gate);
        let old = h.part(class, complex, i);
        if old == 0 || old == complex || taken.contains(&old) {
            continue;
        }
        taken.push(old);
        let id = h.owner(unit);
        let piece =
            replace_child(h, crate::units::uu_body::Replacement { unit: old, player: i64::from(id), class: new_class });
        h.rotate(piece, direction, i);
        pieces[i as usize] = piece;
    }
    link(h, &pieces);
    let start = |h: &mut H, piece: u64, action: u32| {
        if piece != 0 {
            h.start(piece, action);
        }
    };
    start(h, pieces[4], ACTION_IDLE);
    start(h, pieces[0], ACTION_IDLE);
    if pieces[3] != 0 {
        let command = h.command(pieces[2]);
        start(h, pieces[3], command);
    }
    if pieces[1] != 0 {
        let command = h.command(pieces[2]);
        start(h, pieces[1], command);
    }
}

/// `EEDoesWallGateFit(tile, direction, unit type, out)`: five built, living walls of the type on level tiles across
/// the tile (else `out` emptied).
pub fn wall_gate_fit<H: GateHost + ?Sized>(
    h: &mut H,
    tile: [i32; 2],
    direction: i32,
    kind: i32,
    out: &mut Vec<u64>,
) -> bool {
    let tiles = h.gate_tiles(tile, direction);
    h.on_tiles(&tiles, Some(kind), out);
    if h.all_built_alive(out) && out.len() == 5 {
        // The original keeps the five walls when only the level check fails.
        h.level(&tiles)
    } else {
        out.clear();
        false
    }
}

/// `EEClearGateHighlights(player, unit type)`: the normal colour back on the player's walls of a type, their gate
/// direction cleared.
pub fn clear_gate_highlights<H: GateHost + ?Sized>(h: &mut H, player: u64, kind: i64) {
    let id = h.player_id(player);
    for u in h.player_walls(kind as i32, id as i32) {
        h.face(u, WallFacing::Clear);
    }
}

/// `EEHighlightGateWalls(player, unit type)`: the middle wall of a gate line through each of the player's walls of a
/// type highlighted when one or three of the four directions fit (the first fitting direction's).
pub fn highlight_gate_walls<H: GateHost + ?Sized>(h: &mut H, player: u64, kind: i64) {
    clear_gate_highlights(&mut *h, player, kind);
    let id = h.player_id(player);
    for u in h.player_walls(kind as i32, id as i32) {
        let mut sides: [Vec<u64>; 4] = Default::default();
        let fits: [bool; 4] = std::array::from_fn(|d| {
            let tile = h.tile(u);
            h.fits(tile, d as i32 + 1, kind as u32, &mut sides[d])
        });
        if fits[0] ^ fits[1] ^ fits[2] ^ fits[3] {
            if let Some(d) = fits.iter().position(|&f| f) {
                let side = &sides[d];
                let n = side.len();
                let middle = if n.is_multiple_of(2) { n / 2 - 1 } else { n / 2 };
                h.face(side[middle], WallFacing::Highlight(d as u32 + 1));
            }
        }
    }
}

/// `EEFindGateWall(tile, direction)`: a highlighted living wall on the tile that can take a gate, its direction.
pub fn find_gate_wall<H: GateHost + ?Sized>(h: &mut H, tile: [i32; 2]) -> Option<i64> {
    h.highlighted_on(tile).map(i64::from)
}

/// `FindNearestTargetBuilding(unit)`: the first living targetable land building in rings 1..19 around the unit's
/// tile.
pub fn nearest_target_building<H: GateHost + ?Sized>(h: &mut H, _class: u64, unit: u64) -> u64 {
    for ring in 1..0x14 {
        for tile in h.ring(unit, ring) {
            for u in h.occupants(tile) {
                if u != 0 && h.targetable(u) {
                    return u;
                }
            }
        }
    }
    0
}

/// `GateGetSurroundingTiles(unit, out, corners, append)`: the footprint tiles of every gate piece not left out,
/// sorted and unique.
pub fn gate_surrounding<H: GateHost + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    out: &mut Vec<[i32; 2]>,
    corners: i64,
    append: bool,
) {
    if !append {
        out.clear();
    }
    let mut piece = h.complex(unit);
    loop {
        let previous = h.previous(piece);
        if previous == 0 {
            break;
        }
        piece = previous;
    }
    while piece != 0 {
        h.append_part(class, piece, corners as i32, out);
        piece = h.next(piece);
    }
    crate::units::msvc_sort::sort_by(out, |p, q| p[1] < q[1] || (p[1] == q[1] && p[0] > q[0]));
    out.dedup();
}

/// `GateUnitCreated(unit)`: a building's set-up; the chain's first piece starts closed.
pub fn gate_unit_created<H: GateHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    h.created(class, unit);
    if h.previous(unit) == 0 && h.next(unit) != 0 {
        h.close_head(class, unit);
    }
}

/// `SpaceBuildingUnitCreated(unit)`: a building's set-up, already built.
pub fn space_unit_created<H: GateHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    h.created(class, unit);
    h.complete_space(unit);
}

/// `SpaceBuildingHasArrived(unit, value)`: already sinking, a slow request, or at the next waypoint's tile.
pub fn space_arrived<H: GateHost + ?Sized>(h: &mut H, _class: u64, unit: u64, value: f32) -> bool {
    if h.sinking(unit) || value <= ARRIVED_SPEED {
        return true;
    }
    let p = h.waypoint(unit);
    h.tile(unit) == [floor(p[0]) as i32, floor(p[1]) as i32]
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::units::cu_body::game::Game;
    use crate::units::uu::UuHost;
    use crate::units::{
        cu_body, cu_misc, eu_body, host_fwd, rec, tech_cases, u12a_small, uc_rest, ucb_release, uck_dispatch,
        uck_kinds, ucn_noted, unit_geom, uu_ffi,
    };
    pub struct GameG;

    trait GateOwner {
        fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
            None
        }
        fn inspect_unit<R>(
            &self,
            unit: u64,
            f: impl FnOnce(&crate::World, &crate::world::UnitView<'_>) -> R,
        ) -> Option<R> {
            match self.world_owner() {
                Some(owner) => owner.inspect(|w| crate::world::UnitView::from_world_handle(w, unit).map(|u| f(w, &u))),
                None => crate::units::unit_queries::UnitQueries { unit, class: 0 }
                    .inspect_target(|t| t.view().map(|u| f(t.world, &u))),
            }
        }
        fn inspect_world<R>(&self, f: impl FnOnce(&crate::World) -> R) -> R {
            match self.world_owner() {
                Some(owner) => owner.inspect(f),
                None => crate::units::uu_cases::read_records(|v| f(v.0)),
            }
        }
        fn step_unit<R>(&self, unit: u64, apply: impl FnOnce(crate::units::step::UnitStep<'_>) -> R) -> R {
            match self.world_owner() {
                Some(owner) => owner.update(|w| apply(crate::units::step::UnitStep::for_tick(w, unit))),
                None => crate::units::step::UnitStep::live(unit, apply),
            }
        }
    }

    impl GateOwner for GameG {}

    struct OwnedGate<'a>(&'a dyn crate::world::game_hooks::GameWorld);
    impl GateOwner for OwnedGate<'_> {
        fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
            Some(self.0)
        }
    }

    pub(crate) fn collect_surrounding(objects: (u64, u64), corners: i64, append: bool, tiles: &mut Vec<[i32; 2]>) {
        gate_surrounding(&mut GameG, objects.0, objects.1, tiles, corners, append);
    }

    /// Replace the five wall pieces in order, synchronously issuing any inputs
    /// before measuring and turning the next one.
    pub fn build(
        owner: &dyn crate::world::game_hooks::GameWorld,
        tile: [i32; 2],
        player: i32,
        technology: i32,
        direction: i32,
        mut commands: impl FnMut(crate::units::uu_body::UnitAction),
    ) {
        let mut host = OwnedGate(owner);
        let Some((GatePlan { player, class }, gate)) =
            build_gate(&mut host, tile, player, technology, direction, |_, request| {
                crate::units::uu_body::game::replace_for_owner(owner, request, &mut commands)
            })
        else {
            return;
        };
        use crate::units::player::PlayerQuery;
        let space_gates = |phase: tech_cases::GateResearch| {
            owner.inspect(|w| phase.read(w, player).map(|node| tech_cases::space_gates(w, node, class)))
        };
        let space = space_gates(tech_cases::GateResearch::BeforePlacement).unwrap_or_else(|| {
            crate::units::placement::flush_in(owner);
            crate::units::player_units::add_pending_units(player, false, true);
            crate::units::player_roster::remove_killed_units(player);
            space_gates(tech_cases::GateResearch::AfterPlacement).expect("gate research after placement")
        });
        if space {
            crate::units::uu_body::space_energy_wall(
                &mut crate::units::uu_body::game::Game::for_owner(owner, ()),
                owner.inspect(|w| rec::UnitKey::ComplexOf(gate).resolve(w).map_or(0, |(_, unit)| unit.as_handle())),
                true,
            );
        }
    }

    /// Child replacements share the parent conversion's command sink. Resolve
    /// the class before replacing any parts, outside the world borrow.
    pub(crate) fn on_replaced(
        owner: Option<&dyn crate::world::game_hooks::GameWorld>,
        gate: u64,
        unit: u64,
        mut replace_child: impl FnMut(crate::units::uu_body::Replacement) -> u64,
    ) {
        use crate::units::kinds::{class_kinds_of, EE_CLASS_KIND_GATE};
        let check = |class: &crate::world::UnitClass| {
            (class_kinds_of(class.fields.mCategory) & EE_CLASS_KIND_GATE != 0).then(|| class.as_handle())
        };
        let class = match owner {
            Some(owner) => {
                owner.inspect(|w| rec::unit_in(w, gate).and_then(|u| w.class(u.unit.mUnitClass?)).and_then(check))
            }
            None => crate::units::rec::with_unit_class(gate, |_, class| check(class)).flatten(),
        };
        if let Some(class) = class {
            match owner {
                Some(owner) => {
                    gate_replaced(&mut OwnedGate(owner), class, gate, unit, |_, request| replace_child(request))
                }
                None => gate_replaced(&mut GameG, class, gate, unit, |_, request| replace_child(request)),
            }
        }
    }

    /// The nested fit body has its own tile lists. Only the selected walls
    /// cross the call boundary, including any incoming contents for tracing.
    pub(crate) fn fit(tile: [i32; 2], direction: i32, kind: u32, walls: &mut Vec<u64>) -> bool {
        wall_gate_fit(&mut GameG, tile, direction, kind as i32, walls)
    }

    impl<T: GateOwner> GateHost for T {
        fn owner_class(&mut self, index: i32, technology: i32) -> GatePlan {
            tech_cases::gate_plan(index, technology)
        }
        fn wall_type(&mut self, unit: u64) -> Option<u32> {
            self.inspect_unit(unit, |w, u| {
                let class = u.class_in(w)?;
                class.wall().then(|| class.unit_type() as u32)
            })
            .flatten()
        }
        fn condition(&mut self, unit: u64) -> f32 {
            self.inspect_unit(unit, |_, u| {
                Some(u.hit_points() as i32 as f32 / u.stats()?.max_hit_points() as i32 as f32)
            })
            .flatten()
            .unwrap_or(0.)
        }
        fn player_id(&mut self, player: u64) -> u32 {
            match self.world_owner() {
                Some(owner) => owner.inspect(|w| w.player_by_handle(player).map_or(0, crate::world::Player::raw_id)),
                None => host_fwd::player_id_of(player),
            }
        }
        fn rotate(&mut self, piece: u64, direction: i32, index: i32) {
            let mut t = self
                .inspect_world(|w| rec::unit_in(w, piece).map(|u| u.physical_model.location))
                .unwrap_or(ee_base::math::types::GeTransformation::IDENTITY);
            let action = ucn_noted::turn_gate_part(&mut t, direction, index);
            u12a_small::game::set_transformation_of(piece, &t.m, true);
            cu_body::set_animation(&mut Game::default(), piece, action.into(), -1, false);
            self.face(piece, WallFacing::Turned(direction as u32));
        }
        fn link_parts(&mut self, a: u64, b: u64) {
            // Resolve both generations before link_part can release an old part.
            let (piece, previous) = self.inspect_world(|world| {
                let first = rec::unit_in(world, a);
                let piece = world.units().handle_of_opt(first.and_then(|u| u.unit.mComplexUnit));
                let previous = rec::UnitKey::ComplexOf(b).resolve(world).map_or(0, |(_, u)| u.as_handle());
                (piece, previous)
            });
            cu_misc::link_part(&mut Game::default(), piece, previous);
        }
        fn start(&mut self, piece: u64, action: u32) {
            let complex = self.complex(piece);
            cu_body::start_action(&mut Game::default(), complex, i64::from(action as i32));
        }
        fn post(&mut self, piece: u64) -> [f32; 3] {
            match self.world_owner() {
                Some(owner) => unit_geom::position_of_for(owner, rec::UnitKey::ComplexOf(piece)),
                None => unit_geom::position_of_for(
                    &crate::astar::world_view::RegisteredWorld,
                    rec::UnitKey::ComplexOf(piece),
                ),
            }
        }
        fn height(&mut self, x: f32, y: f32) -> f32 {
            match self.world_owner() {
                Some(owner) => {
                    owner.inspect(|w| rec::MapSource::terrain(0).select(w).expect("terrain map").terrain.mesh_z(x, y))
                }
                None => crate::terrain::ground::mesh_z(x, y),
            }
        }
        fn place_post(&mut self, piece: u64, point: [f32; 3]) {
            let complex = self.complex(piece);
            u12a_small::game::cu_set_location(complex, point[0], point[1], point[2], true);
        }
        fn set_health(&mut self, piece: u64, health: f32) {
            if let Some(max) = self.inspect_unit(piece, |_, u| u.stats().map(|s| s.max_hit_points())).flatten() {
                let hp = ((max as i32 as f32) * health).round_ties_even() as i32 as i64;
                eu_body::game::set_hit_points(piece, hp);
            }
        }
        fn replacement(&mut self, unit: u64) -> (u64, i32) {
            self.inspect_unit(unit, |w, u| {
                (
                    u.class_in(w).map_or(0, |c| c.handle()),
                    u.complex_unit_in(w).map_or(0, |c| c.complex_fields().mGateDirection as i32),
                )
            })
            .unwrap_or_default()
        }
        fn complex(&mut self, unit: u64) -> u64 {
            match self.world_owner() {
                Some(owner) => {
                    owner.inspect(|w| rec::UnitKey::ComplexOf(unit).resolve(w).map_or(0, |(_, u)| u.as_handle()))
                }
                None => rec::complex_handle(unit),
            }
        }
        fn part(&mut self, class: u64, gate: u64, index: i32) -> u64 {
            ucn_noted::ee_units_ucn_gate_part(class, gate, index)
        }
        fn owner(&mut self, unit: u64) -> u32 {
            self.inspect_world(|w| {
                crate::units::unit_queries::UnitQueries { unit, class: 0 }
                    .resolve(w)
                    .owner()
                    .map_or(0, crate::world::Player::raw_id)
            })
        }
        fn command(&mut self, unit: u64) -> u32 {
            self.inspect_unit(unit, |w, u| u.complex_unit_in(w).map_or(0, |c| c.command_type())).unwrap_or_default()
        }
        fn all_built_alive(&mut self, units: &[u64]) -> bool {
            units.is_empty()
                || self.inspect_world(|world| {
                    units.iter().all(|&unit| {
                        crate::world::UnitView::from_world_handle(world, unit).is_some_and(|u| {
                            u.complex_unit_in(world).is_some_and(|c| c.is_built()) && u.hit_points() > 0
                        })
                    })
                })
        }
        fn tile(&mut self, unit: u64) -> [i32; 2] {
            self.inspect_unit(unit, |_, u| {
                let (x, y) = u.tile_xy();
                [x as i32, y as i32]
            })
            .unwrap_or_default()
        }
        fn face(&mut self, unit: u64, facing: WallFacing) {
            self.step_unit(unit, |step| facing.apply(step));
        }
        fn occupants(&mut self, tile: [i32; 2]) -> Vec<u64> {
            match self.world_owner() {
                Some(owner) => owner
                    .inspect(|w| {
                        rec::MapSource::Active(0)
                            .select(w)?
                            .tile(tile[0].into(), tile[1].into())
                            .map(crate::world::Tile::unit_snapshot)
                    })
                    .unwrap_or_default(),
                None => {
                    let mut game = crate::units::uu_host::Game;
                    let map = game.map();
                    let handle = game.map_tile(map, tile[0], tile[1]);
                    if handle == 0 {
                        return Vec::new();
                    }
                    host_fwd::with_tile(handle, crate::world::Tile::unit_snapshot).unwrap_or_default()
                }
            }
        }
        fn highlighted_on(&mut self, tile: [i32; 2]) -> Option<u32> {
            use crate::units::uu::PlacementReader;
            self.inspect_world(|world| {
                let mut view = crate::units::uu_cases::View(world);
                let map = view.map_handle();
                view.occupants(map, tile).into_iter().find_map(|unit| {
                    let u = crate::world::UnitView::from_world_handle(world, unit)?;
                    if !u.class_in(world)?.wall() || u.hit_points() <= 0 || !u.has_tile_node() {
                        return None;
                    }
                    let c = u.complex_unit_in(world)?;
                    c.complex_fields().mIsTinted.then_some(c.complex_fields().mGateDirection)
                })
            })
        }
        fn targetable(&mut self, unit: u64) -> bool {
            let Some((class, true)) =
                self.inspect_unit(unit, |w, u| (u.class_in(w).map_or(0, |k| k.handle()), u.hit_points() > 0))
            else {
                return false;
            };
            crate::units::cls_dispatch::class_is_land_building(class)
                && uu_ffi::ee_units_uu_targetable(0, class, 0) != 0
        }
        fn previous(&mut self, unit: u64) -> u64 {
            self.inspect_unit(unit, |_, u| u.previous_part_handle()).unwrap_or_default()
        }
        fn next(&mut self, unit: u64) -> u64 {
            self.inspect_unit(unit, |_, u| u.next_part_handle()).unwrap_or_default()
        }
        fn append_part(&mut self, class: u64, unit: u64, corners: i32, out: &mut Vec<[i32; 2]>) {
            if !uck_dispatch::game::part_left_out(class, unit) {
                uc_rest::game::collect_surrounding((class, unit), corners.into(), true, out);
            }
        }
        fn created(&mut self, class: u64, unit: u64) {
            ucb_release::unit_created(&mut crate::units::uc_body::game::Game::default(), class, unit)
        }
        fn close_head(&mut self, class: u64, unit: u64) {
            cu_body::start_action(&mut Game::default(), unit, i64::from(ACTION_CLOSED));
            match self.world_owner() {
                Some(owner) => uck_kinds::game::action_for_owner(owner, class, unit),
                None => uck_kinds::game::action_changed(class, unit),
            }
        }
        fn complete_space(&mut self, unit: u64) {
            cu_body::game::complete_space(unit);
        }
        fn sinking(&mut self, unit: u64) -> bool {
            self.inspect_unit(unit, |_, u| u.complex_fields().mCollisionState == 8).unwrap_or(false)
        }
        fn waypoint(&mut self, unit: u64) -> [f32; 3] {
            self.inspect_world(|w| {
                rec::unit_in(w, unit).and_then(|u| u.waypoints.as_deref()?.path_start()).map(|v| v.0)
            })
            .unwrap_or_default()
        }

        fn gate_tiles(&mut self, [x, y]: [i32; 2], direction: i32) -> Vec<[i32; 2]> {
            let mut out = Vec::new();
            crate::units::ucn_noted::wall_gate_tiles_into(x, y, direction, &mut out);
            out
        }
        fn on_tiles(&mut self, tiles: &[[i32; 2]], kind: Option<i32>, units: &mut Vec<u64>) {
            if let Some(kind) = kind {
                crate::units::uu_ffi::units_of_type_on_tiles(tiles, kind, units);
            } else {
                crate::units::uu_ffi::units_on(tiles, units);
            }
        }
        fn level(&mut self, tiles: &[[i32; 2]]) -> bool {
            crate::units::ucn_noted::tiles_level(tiles)
        }
        fn player_walls(&mut self, kind: i32, player: i32) -> Vec<u64> {
            let mut out = Vec::new();
            crate::units::uu_ffi::player_units_of_type(kind, player, &mut out);
            out
        }
        fn fits(&mut self, [x, y]: [i32; 2], direction: i32, kind: u32, units: &mut Vec<u64>) -> bool {
            crate::units::ucn_noted::ee_units_ucn_wall_gate_fit(x, y, direction, kind, units)
        }
        fn ring(&mut self, unit: u64, radius: i32) -> Vec<[i32; 2]> {
            let (recording, [x, y]) = self.inspect_world(|w| {
                let tile = rec::unit_in(w, unit).map_or([0, 0], |u| [u.rts.mTileX, u.rts.mTileY]);
                (w.shared.recording.clone(), tile)
            });
            crate::units::uu_ffi::square_ring_tiles(Some(&recording), x, y, radius)
        }
    }
}

#[cfg(test)]
#[path = "ucb_gate_tests.rs"]
mod tests;
