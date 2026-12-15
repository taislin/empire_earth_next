//! Ground projection and pitch/roll shared by unit physics and the map editor.
//! Keep the original single-precision operation order for replay parity.

use super::TerrainField;
use crate::app::capture_record::Record;
use crate::world::map_fields::EeUnitsRtsMapFields;
use ee_base::math::ffi::ee_ge_um_arccos;
use ee_base::math::types::{Ge3DPoint, GeTransformation, GeVector};
use ee_base::math::um;

impl crate::world::Map {
    /// Count corners at least 0.4 above the lowest one, ignoring holes in the tile grid.
    pub(crate) fn raised_corners(&self, x: u32, y: u32) -> i32 {
        super::raise::terrain_raised_corners(&self.terrain, |tx, ty| self.tile(tx.into(), ty.into()).is_some(), x, y)
    }

    pub(crate) fn tile_flat(&self, x: u32, y: u32) -> bool {
        super::raise::terrain_tile_flat(
            &self.terrain,
            |tx, ty| self.tile(tx.into(), ty.into()).is_some(),
            self.rts.mF1955F4,
            x,
            y,
        )
    }

    /// The ground point at the tile's centre, absent off the playable diamond.
    pub(crate) fn tile_location(&self, x: i32, y: i32) -> Option<[f32; 3]> {
        self.tile(i64::from(x), i64::from(y))?;
        let px = x as f32 + 0.5;
        let py = y as f32 + 0.5;
        Some([px, py, self.terrain.mesh_z(px, py)])
    }
}

/// Resolve the slope first, then record it after releasing the map.
pub(crate) fn terrain_tilt(map: crate::units::rec::MapSource, transform: &GeTransformation, axis: SlopeAxis) -> f32 {
    let (result, owner) =
        map.read(|world, m| (slope(&m.terrain, transform, axis), world.shared.recording.clone())).expect("terrain map");
    if owner.active() {
        let mut record = Record::for_recording(u32::from_le_bytes(*b"MAPP"), owner);
        write_slope(&mut record, axis, transform, result);
        record.commit();
    }
    result
}

#[cfg(not(test))]
pub(crate) fn project(map: u64, [x, y, z]: [f32; 3]) -> [f32; 3] {
    let at = Ge3DPoint::new(x, y, z);
    let point =
        crate::units::rec::MapSource::terrain(map).read(|_, m| ground_point(&m.terrain, &at)).expect("terrain map");
    [point.x, point.y, point.z]
}

#[cfg(not(test))]
pub(crate) fn closest_tile(point: [f32; 3]) -> (u64, i32, i32) {
    crate::units::rec::MapSource::terrain(0).read(|_, m| closest_tile_in(m, point)).expect("terrain map")
}

#[cfg(not(test))]
pub(crate) fn closest_tile_in(m: &crate::world::Map, [x, y, z]: [f32; 3]) -> (u64, i32, i32) {
    let (tx, ty) = m.terrain.closest_tile_to_point(Ge3DPoint::new(x, y, z));
    let handle = m.tile(i64::from(tx as u32), i64::from(ty as u32)).map_or(0, |tile| tile.as_handle());
    (handle, tx, ty)
}

#[cfg(not(test))]
pub(crate) fn mesh_z(x: f32, y: f32) -> f32 {
    crate::units::rec::MapSource::terrain(0).read(|_, m| m.terrain.mesh_z(x, y)).expect("terrain map")
}

/// `kSlopeScale` (0x441cf8: GetTerrainPitch / GetTerrainRoll).
const MP_SLOPE_SCALE: f32 = -0.769_230_8;
/// The pitch's and roll's quarter turn.
const MP_QUARTER_TURN: f32 = 1.570_796_4;

/// The MAPP stream stores pitch as 0 and roll as 1.
#[derive(Clone, Copy)]
pub enum SlopeAxis {
    Pitch = 0,
    Roll = 1,
}

pub fn is_edge_tile(map: &EeUnitsRtsMapFields, x: i32, y: i32) -> bool {
    x.wrapping_add(y) == map.mL195608
        || y.wrapping_sub(x) == map.mL195610
        || x.wrapping_add(y) == map.mL19560C
        || x.wrapping_sub(y) == map.mL195610
}

/// The inline `GETransformation::Apply(const GEVector&, GEVector&)`, in its order of terms.
fn apply_vector(t: &GeTransformation, v: GeVector) -> GeVector {
    let m = &t.m;
    GeVector {
        x: v.z * m[0][2] + v.y * m[0][1] + v.x * m[0][0],
        y: v.x * m[1][0] + v.z * m[1][2] + v.y * m[1][1],
        z: v.x * m[2][0] + v.z * m[2][2] + v.y * m[2][1],
    }
}

/// `EEMap::GetGroundPoint` over the map's mesh: x and y kept, z the mesh's height there on a valid tile (the tile
/// under the point's floor), the point's own z off the map.
pub fn ground_point(terrain: &TerrainField, at: &Ge3DPoint) -> Ge3DPoint {
    let (x, y) = (um::floor_unsigned(at.x) as u32, um::floor_unsigned(at.y) as u32);
    let z = if terrain.is_valid_tile(x, y) { terrain.mesh_z(at.x, at.y) } else { at.z };
    Ge3DPoint { x: at.x, y: at.y, z }
}

/// The ground's slope under a location along `offset` (0.65 ahead and behind, or to either side).
pub fn slope(terrain: &TerrainField, t: &GeTransformation, axis: SlopeAxis) -> f32 {
    let (offset, back) = match axis {
        SlopeAxis::Pitch => (GeVector::new(0.0, 0.65, 0.0), GeVector::new(0.0, -0.65, 0.0)),
        SlopeAxis::Roll => (GeVector::new(0.65, 0.0, 0.0), GeVector::new(-0.65, 0.0, 0.0)),
    };
    let mut front = Ge3DPoint::new(t.x(), t.y(), t.z());
    let mut behind = front;
    let d = apply_vector(t, offset);
    front = Ge3DPoint::new(front.x + d.x, front.y + d.y, front.z + d.z);
    let front_ground = ground_point(terrain, &front);
    let d = apply_vector(t, back);
    behind = Ge3DPoint::new(behind.x + d.x, behind.y + d.y, behind.z + d.z);
    let back_ground = ground_point(terrain, &behind);
    ee_ge_um_arccos((front_ground.z - back_ground.z) * MP_SLOPE_SCALE) - MP_QUARTER_TURN
}
fn write_slope(r: &mut Record, axis: SlopeAxis, location: &GeTransformation, result: f32) {
    r.u32(axis as u32);
    for row in &location.m {
        for &value in row {
            r.f32(value);
        }
    }
    r.f32(result);
}

/// Use the editor's published map, which can differ from the active simulation map.
pub fn editor_pitch(location: &GeTransformation) -> f32 {
    terrain_tilt(crate::units::rec::MapSource::Published, location, SlopeAxis::Pitch)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tile_queries_respect_grid_holes_and_scale() {
        let mut map = crate::world::Map::new(1.0);
        map.terrain.create_flat_mesh(8, 8);
        map.rts.mSize = 16;
        map.reserve_tiles(1);
        map.reset_grid(16 * 16);
        let (index, _) = map.take_next_tile(7.0).unwrap();
        map.set_grid_slot(8, 8, Some(index));
        assert_eq!(map.tile_location(8, 8), Some([8.5, 8.5, 0.0]));
        assert_eq!(map.tile_location(-1, 8), None);
        assert!(map.tile_flat(8, 8));
        map.terrain.set_z(8, 8, 1.0);
        assert_eq!(map.raised_corners(8, 8), 1);
        assert!(!map.tile_flat(8, 8));
        map.rts.mF1955F4 = 2.0;
        assert!(map.tile_flat(8, 8));
        assert!(!map.tile_flat(7, 8));
        assert_eq!(map.raised_corners(7, 8), 0);
        assert_eq!(map.tile_location(7, 8), None);
    }

    #[test]
    fn selection_runs_replace_old_edges_and_ignore_unpaired_areas() {
        let mut runs = Vec::new();
        let areas = [[2, 3, 6, 7], [7, 9, 10, 11]];
        super::super::raise::selection_runs(&areas, &[1], false, &mut |_, _| unreachable!(), &mut runs);
        let lines: Vec<_> = runs.iter().map(|r| [r.mStartX, r.mStartY, r.mEndX, r.mEndY]).collect();
        assert_eq!(lines, [[2, 6, 3, 6], [2, 7, 3, 7], [2, 6, 2, 7], [3, 6, 3, 7]]);
        super::super::raise::selection_runs(&areas, &[], true, &mut |_, _| unreachable!(), &mut runs);
        assert!(runs.is_empty());
    }

    #[test]
    fn off_map_projection_preserves_the_input_height() {
        let terrain = TerrainField::default();
        let at = Ge3DPoint::new(-0.25, 7.5, -3.5);
        assert_eq!(ground_point(&terrain, &at), at);
    }
    #[test]
    fn slope_keeps_row_order_and_float_bits() {
        let mut location = GeTransformation::default();
        location.m[1][3] = -0.0;
        location.m[3][1] = f32::from_bits(0x7fc01234);
        let mut r = Record::default();
        write_slope(&mut r, SlopeAxis::Roll, &location, 0.5);
        let words: Vec<u32> = r.data.as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes).collect();
        assert_eq!(words.len(), 18);
        assert_eq!((words[0], words[8], words[14], words[17]), (1, 0x80000000, 0x7fc01234, 0.5f32.to_bits()));
    }

    #[test]
    fn the_inline_apply_rotates_a_vector() {
        let t = GeTransformation::IDENTITY;
        assert_eq!(apply_vector(&t, GeVector::new(1.0, 2.0, 3.0)), GeVector::new(1.0, 2.0, 3.0));
    }
}
