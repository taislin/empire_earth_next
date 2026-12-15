//! Compound unit operations preserve the order of model queries, actions and trace events.

/// the UUTL notes' third values (the C++'s UUEvent)
const EVENT_BUILD_TARGET: i32 = 1;
const EVENT_RESTART: i32 = 2;
/// `kUnitTypePathPoint`
const TYPE_PATH_POINT: i32 = 0xdf;
/// `kUnitCategoryGate`
const CATEGORY_GATE: i32 = 0x19;
/// a gate's rise
const GATE_RISE_Z: f32 = 1.2;
/// `kUnitTypeWallSpace`
const TYPE_WALL_SPACE: i32 = 0x2fe;

/// Read-only unit data for one uninterrupted part of an operation.
/// Calls that may change the world are unavailable until this borrow ends.
pub trait Records {
    fn utility_stream(&self) -> Option<super::notes::NoteStream<128>>;
    fn unit_id(&mut self, unit: u64) -> i32;
    fn class_type(&mut self, unit: u64) -> i32;
    fn deletable(&mut self, unit: u64) -> bool;
    fn resource_amount(&mut self, unit: u64) -> i32;
    fn complex(&mut self, unit: u64) -> u64;
    fn player(&mut self, unit: u64) -> u64;
    fn transport_capacity(&mut self, unit: u64) -> i32;
    fn cargo_room(&mut self, unit: u64) -> i32;
    fn is_wall_not_tower(&mut self, unit: u64) -> bool;
    fn max_hit_points(&mut self, unit: u64) -> i32;
    fn paid(&mut self, unit: u64) -> bool;
    fn category(&mut self, unit: u64) -> i32;
    fn complex_built(&mut self, unit: u64) -> bool;
    fn unit_under_mouse(&mut self) -> i32;
    fn world_unit(&mut self, id: i32) -> u64;
    fn type_weight(&mut self, kind: i32) -> i32;
    fn type_can_enter(&mut self, unit: u64, kind: i32) -> bool;
    fn stats_scale(&mut self, unit: u64) -> f32;
    fn complex_hp(&mut self, unit: u64) -> f32;
    fn complex_max_hp(&mut self, unit: u64) -> f32;
    fn hit_points(&mut self, unit: u64) -> i32;
    fn position(&mut self, unit: u64) -> [f32; 3];
    fn has_complex(&mut self, unit: u64) -> bool;
    fn is_ambient(&mut self, unit: u64) -> bool;
    fn gate_positions(&mut self, gate: u64) -> [[f32; 3]; 2];
    fn scale(&mut self, unit: u64) -> f32;
    fn apply(&mut self, unit: u64, point: [f32; 3]) -> [f32; 3];
}

/// Simulation operations used by the live world and the order-checking tests.
pub trait UuOps {
    fn read<R>(&mut self, f: impl FnOnce(&mut dyn Records) -> R) -> R;
    fn add_build_target(&mut self, unit: u64, piece: u64);
    fn clear_goals(&mut self, unit: u64);
    fn start_idle(&mut self, unit: u64);
    fn action_changed(&mut self, unit: u64);
    fn tile_add(&mut self, tile: u64, unit: u64);
    fn tile_remove(&mut self, tile: u64, unit: u64);
    fn prepare_ambient_removal(&mut self, unit: u64) -> bool;
    fn kill(&mut self, unit: u64);
    fn player_kill(&mut self, unit: u64);
    fn step_aside(&mut self, unit: u64, player: u64, class: u64, x: i32, y: i32, force: bool);
    fn create_unit(&mut self, class: u64, player: u64, x: i32, y: i32, foundation: bool) -> u64;
    fn raised_corners(&mut self, x: i32, y: i32) -> i32;
    fn set_hit_points(&mut self, unit: u64, amount: i32);
    fn tile_visibility(&mut self, unit: u64, player: u64) -> u32;
    fn add_unseen(&mut self, unit: u64);
    fn pay(&mut self, class: u64, player: u64);
    fn add_construction_site(&mut self, unit: u64);
    fn space_wall_available(&mut self, player: u64) -> bool;
    fn space_energy_wall(&mut self, unit: u64);
    fn ensure_paid(&mut self, unit: u64);
    fn path_area(&mut self, x: i32, y: i32) -> u64;
    fn path_area_id(&mut self, area: u64) -> u16;
    fn top_point(&mut self, unit: u64) -> Option<[f32; 3]>;
    fn box_top(&mut self, unit: u64) -> [f32; 3];
    /// `UUEvent(a, b, c)` (TEST ONLY: UUTL)
    fn note_event(&mut self, stream: Option<super::notes::NoteStream<128>>, words: [i32; 3]) {
        super::uu_note::event(stream, words);
    }
    /// `ee_units_uu_shape_wall(complex, corner, raised)`
    fn shape_wall(&mut self, complex: u64, corner: i32, raised: i32);
}

/// `AddBuildTarget` with its UUTL note
pub fn add_build_target<H: UuOps + ?Sized>(h: &mut H, unit: u64, piece: u64) {
    let (a, b, stream) = h.read(|records| (records.unit_id(unit), records.unit_id(piece), records.utility_stream()));
    h.note_event(stream, [a, b, EVENT_BUILD_TARGET]);
    h.add_build_target(unit, piece);
}

/// the goals cleared and the idle action restarted, with its UUTL note
pub fn restart_idle<H: UuOps + ?Sized>(h: &mut H, unit: u64) {
    let (a, stream) = h.read(|r| (r.unit_id(unit), r.utility_stream()));
    h.note_event(stream, [a, 0, EVENT_RESTART]);
    h.clear_goals(unit);
    h.start_idle(unit);
    h.action_changed(unit);
}

/// a tile's unit added or removed
pub fn tile_unit<H: UuOps + ?Sized>(h: &mut H, tile: u64, unit: u64, add: bool) {
    if add {
        h.tile_add(tile, unit);
    } else {
        h.tile_remove(tile, unit);
    }
}

/// The resource check is last and only runs on removable ambient units.
pub(super) fn ambient_resource(r: &mut dyn Records, unit: u64) -> Option<bool> {
    if !r.is_ambient(unit) || r.class_type(unit) == TYPE_PATH_POINT || !r.deletable(unit) {
        return None;
    }
    Some(r.resource_amount(unit) != 0)
}

/// `EEClearUnderBuilding`'s unit: a deletable ambient object (not a path point) emptied and killed
pub fn clear_ambient<H: UuOps + ?Sized>(h: &mut H, unit: u64) {
    if !h.prepare_ambient_removal(unit) {
        return;
    }
    h.kill(unit);
    h.player_kill(unit);
}

/// `StepAside` with its UUTL note
pub fn step_aside<H: UuOps + ?Sized>(h: &mut H, complex: u64, player: u64, class: u64, x: i32, y: i32, force: bool) {
    let (a, stream) = h.read(|r| (r.unit_id(complex), r.utility_stream()));
    h.note_event(stream, [a, x, y]);
    h.step_aside(complex, player, class, x, y, force);
}

/// `EEEditorCanPlace`'s transport under the mouse takes a unit of the type
pub fn editor_transport_takes<H: UuOps + ?Sized>(h: &mut H, player: u64, unit_type: i32) -> bool {
    h.read(|r| {
        let id = r.unit_under_mouse();
        if id == -1 {
            return false;
        }
        let carrier = r.world_unit(id);
        let transport = if carrier != 0 { r.complex(carrier) } else { 0 };
        transport != 0
            && r.player(transport) == player
            && r.transport_capacity(carrier) > 0
            && r.cargo_room(transport) >= r.type_weight(unit_type)
            && r.type_can_enter(transport, unit_type)
    })
}

/// `EEPlanWall`'s new piece (its CreateUnit, shape, health, payment and paid flag, in the C++'s order)
pub fn make_wall_piece<H: UuOps + ?Sized>(
    h: &mut H,
    class: u64,
    player: u64,
    x: i32,
    y: i32,
    corner: i32,
    placement: &mut crate::units::uu_world::WallPlacement<'_>,
) -> u64 {
    use crate::units::uu_world::WallPlacement;
    let foundation = matches!(placement, WallPlacement::Foundation);
    let piece = h.create_unit(class, player, x, y, foundation);
    let complex = h.read(|r| r.complex(piece));
    let raised = h.raised_corners(x, y);
    h.shape_wall(complex, corner, raised);
    match placement {
        WallPlacement::Foundation => {
            h.set_hit_points(piece, 1);
            // (the original calls RTSTile::GetVisibility out of line through a helper level, 0x2035cf)
            let visibility = h.tile_visibility(piece, player);
            if visibility > 0 && h.tile_visibility(piece, player) <= 1 {
                h.add_unseen(piece);
            }
            h.pay(class, player);
            if h.read(|r| r.is_wall_not_tower(complex)) {
                h.add_construction_site(complex);
            }
        }
        WallPlacement::Complete(complete) => {
            let maximum = h.read(|r| r.max_hit_points(piece));
            h.set_hit_points(piece, maximum);
            complete(complex);
            if h.read(|r| r.class_type(complex)) == TYPE_WALL_SPACE && h.space_wall_available(player) {
                h.space_energy_wall(complex);
            }
        }
    }
    h.ensure_paid(complex);
    piece
}

/// `EEIsTileTopAbove`'s wall rise: its box top's z (a gate's 1.2) by its scale, in part while it is built
// (the C++'s operand order)
#[allow(clippy::assign_op_pattern)]
pub fn wall_rise<H: UuOps + ?Sized>(h: &mut H, wall: u64) -> f32 {
    let z = if h.read(|r| r.category(wall)) != CATEGORY_GATE {
        // the z of the wall's location applied to its model's box top (the original's `Apply` into a local point)
        let top = h.box_top(wall);
        h.read(|r| r.apply(wall, top))[2]
    } else {
        GATE_RISE_Z
    };
    h.read(|r| {
        let mut rise = z * r.stats_scale(wall);
        if !r.complex_built(wall) {
            let hp = r.complex_hp(wall);
            let max = r.complex_max_hp(wall);
            rise = (hp / max) * rise;
        }
        rise
    })
}

/// Transform a dead unit's model top when available, otherwise return its position.
pub fn drop_point<H: UuOps + ?Sized>(h: &mut H, target: u64) -> [f32; 3] {
    if let Some(position) = h.read(|r| (r.hit_points(target) > 0 || !r.has_complex(target)).then(|| r.position(target)))
    {
        return position;
    }
    // Model projection may change the unit. Resolve the transform or the
    // fallback position only after the graphic query has returned.
    let top = h.top_point(target);
    h.read(|r| {
        let Some(mut top) = top else { return r.position(target) };
        top[0] *= r.scale(target);
        top[1] *= r.scale(target);
        r.apply(target, top)
    })
}

pub fn path_area_id<H: UuOps + ?Sized>(h: &mut H, x: i32, y: i32) -> u16 {
    let area = h.path_area(x, y);
    if area == 0 {
        0
    } else {
        h.path_area_id(area)
    }
}

#[cfg(test)]
#[path = "uu_world_ops_tests.rs"]
mod tests;
