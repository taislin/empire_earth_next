//! The placement ghosts' creation (the units' lane, round 7; were EEGhostUnit.cpp): `EEGhostUnit::Create` (a unit's
//! ghost, an airport's runways, a granary's farm ghosts), `CreateGate` (a gate's three parts) and `EEBuildWallGhosts`
//! (one ghost per planned wall tile). Construction follows the original statement order.

use crate::units::{ghost_body::*, obj_fields::GhostEdit};
/// `kUnitTypeAirport`, `kUnitTypeAirportRunway`, the granaries, `kUnitTypeRoboticFarm`
const UNIT_TYPE_AIRPORT: i64 = 0x42;
const UNIT_TYPE_AIRPORT_RUNWAY: i64 = 0xf0;
const UNIT_TYPE_GRANARY: i64 = 0x34;
const UNIT_TYPE_GRANARY_IMPROVED: i64 = 0x2ba;
const UNIT_TYPE_ROBOTIC_FARM: i64 = 0x33a;
/// `kUnitCategoryMiningBuilding`
const CATEGORY_MINING_BUILDING: i64 = 0x18;
/// .rdata 0x446dc0: the four facing yaws
const WALL_ROTATIONS: [f32; 4] = [0.0, std::f32::consts::PI, -std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2];
/// the gate's direction for the creation and its three parts
const GATE_DIRECTION: i64 = 2;
const GATE_PARTS: [i64; 3] = [0, 2, 4];
/// the robotic farm piece's corner animation
const ANIMATION_CORNER: i64 = 0xb;

enum Piece {
    Ordinary,
    RoboticFarm,
    GateOrWall,
}

fn new_ghost<H: GhostHost + ?Sized>(h: &mut H, class: Class, player: u64, piece: Piece, rotation: f32) -> u64 {
    let no_media = matches!(piece, Piece::GateOrWall);
    let g = h.create(class, player, no_media);
    // Special pieces still need their part-dependent pose before publication.
    let target = match piece {
        Piece::Ordinary => GhostEdit::Publish(g),
        Piece::GateOrWall | Piece::RoboticFarm => GhostEdit::Update(g),
    };
    h.edit(target, |o| {
        o.fields.mNoMedia = no_media;
        o.yaw(if class.fixed { 0. } else { rotation });
    });
    g
}

pub fn create<H: GhostHost + ?Sized>(h: &mut H, kind: i64, player: u64, rotation: f32, is_move: bool) {
    let [class, runway] = h.classes([kind, UNIT_TYPE_AIRPORT_RUNWAY]);
    let _lock = h.lock();
    h.clear();
    let mut g = new_ghost(h, class, player, Piece::Ordinary, rotation);
    if kind == UNIT_TYPE_AIRPORT {
        for _ in 0..3 {
            g = new_ghost(h, runway, player, Piece::Ordinary, rotation);
        }
    }
    if matches!(class.kind, UNIT_TYPE_GRANARY_IMPROVED | UNIT_TYPE_GRANARY) && !is_move {
        let piece = h.class(h.farm_type(player));
        let side = (class.size as i32).max(3);
        for i in 0..side * side - 1 {
            if piece.kind == UNIT_TYPE_ROBOTIC_FARM {
                g = new_ghost(h, piece, player, Piece::RoboticFarm, rotation);
                let (part, corner) = h.wall_piece(if i >= 4 { i + 1 } else { i });
                if corner {
                    h.animate(g, ANIMATION_CORNER as i32);
                }
                h.edit(GhostEdit::Publish(g), |o| o.yaw(WALL_ROTATIONS[part]));
            } else {
                g = new_ghost(h, piece, player, Piece::Ordinary, rotation);
            }
        }
    }
    if class.category == CATEGORY_MINING_BUILDING {
        h.edit(g, |o| o.fields.mUnitSet = class.overlap);
    }
    h.changed(false);
}

pub fn create_gate<H: GhostHost + ?Sized>(h: &mut H, rotation: f32, class: u64, player: u64) {
    let class = h.gate_class(class);
    let _lock = h.lock();
    h.clear();
    for part in GATE_PARTS {
        let g = new_ghost(h, class, player, Piece::GateOrWall, rotation);
        h.turn_gate(g, GATE_DIRECTION as i32, part as i32);
        h.add(g);
    }
    h.changed(false);
}

pub fn build_wall_ghosts<H: GhostHost + ?Sized>(
    h: &mut H,
    tiles: &[[i32; 2]],
    corners: &[i32],
    technology: i64,
    player: u64,
    rotation: f32,
) {
    assert_eq!(tiles.len(), corners.len());
    let class = h.wall_class(player, technology);
    let _lock = h.lock();
    h.clear();
    for (&[x, y], &corner) in tiles.iter().zip(corners) {
        let g = new_ghost(h, class, player, Piece::GateOrWall, rotation);
        let on_map = h.terrain(x.into(), y.into()).is_some();
        h.orient_wall(g, corner);
        h.edit(GhostEdit::Publish(g), |o| o.tile(x, y));
        if on_map {
            fill_square(h, g);
        } else {
            h.edit(g, |o| o.fields.mCanPlace = false);
        }
        let cx = x as f32 + 0.5;
        let cy = y as f32 + 0.5;
        let mut z = if on_map { h.mesh_height(cx, cy) } else { 0. };
        if z < 0. {
            z = 0.;
        }
        h.edit(g, |o| o.position([cx, cy, z]));
    }
    h.changed(true);
}

#[cfg(test)]
#[path = "ghost_make_tests.rs"]
mod tests;
