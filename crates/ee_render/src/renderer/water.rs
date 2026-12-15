//! The water pass's description (R3.3): what the classic `DrawWater(GETerrainMesh&)` drew, as data built on the CPU.
//!
//! - **The polygons** are the visible plan's water polygons (`renderer/terrain_visible.rs`): each water tile's two
//!   triangles over the water's surface points, the shore's corners at alpha 0 and the open water's at 0.5, the
//!   texture coordinates 0..1 a tile; drawn material by material in the water material list's order, each material
//!   showing its frame of the water's animation (`UpdateWaterAnimation`: material i the frame after i).
//! - **The surface's height** is the wave `TransformToCamera` gives each water point
//!   ([`super::terrain::water_height`]), in the terrain's window texture beside the point's visibility, so the water
//!   reads the frame's fog of war and wave where the terrain reads them.
//! - **The colour** is the mesh's water colour lit by the ambient and the lights from above (`Light`'s water arm),
//!   one colour for the frame; each corner is darkened by its point's visibility, as the terrain's.
//!
//! No render state here: the pass ([`super::terrain_pass`]'s water draw) knows its few: alpha blending, depth
//! LESS_EQUAL without writes, no culling, the texture modulating the corner colour, the scene's linear fog.

use super::terrain::{
    corners_by_material, CornerAt, CornerColor, MaterialDraw, PlannedPolygon, TerrainCorner, WindowUpload,
};
use super::textures::TextureId;
use crate::renderer::terrain_visible::{VisiblePlan, WATER_POLYGON_CAPACITY};

/// The frame's water.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterDraw {
    /// the water's lit colour (the mesh's water colour times the water's light), 0..1
    pub color: [f32; 3],
    pub corners: Vec<TerrainCorner>,
    pub draws: Vec<MaterialDraw>,
}

/// The plan's water polygons on the map's points: a corner `[a][b]` is the water over the point (left + a,
/// bottom + b), coloured by the water and darkened by that point's visibility. The first
/// [`WATER_POLYGON_CAPACITY`] only (the classic arrays' size).
pub fn water_polygons(plan: &VisiblePlan) -> Vec<PlannedPolygon> {
    let (x0, y0) = (plan.bottom_left_x, plan.bottom_left_y);
    plan.water_polygons
        .iter()
        .take(WATER_POLYGON_CAPACITY)
        .map(|p| {
            let point = |i: usize| (x0.wrapping_add(p.vertices[i].a), y0.wrapping_add(p.vertices[i].b));
            let points = [point(0), point(1), point(2)];
            PlannedPolygon {
                corners: points.map(|(x, y)| CornerAt::Water(x, y)),
                visibility: points.map(Some),
                color: [CornerColor::Water; 3],
                alpha: p.alpha,
                uv: p.uv,
                material: p.material,
            }
        })
        .collect()
}

/// The water's light on its colour: (colour x light), per channel.
pub fn water_color(color: [f32; 3], light: [f32; 3]) -> [f32; 3] {
    [color[0] * light[0], color[1] * light[1], color[2] * light[2]]
}

/// The frame's water from the plan, the water materials' textures (material i's, in list order: None where a
/// texture is not known to the renderer, drawn untextured) and the frame's window (the visibility the classic
/// skipped invisible polygons by); None without a visible tile row (the classic draws no water then).
pub fn water_draw(
    plan: &VisiblePlan,
    textures: &[Option<TextureId>],
    window: &WindowUpload,
    color: [f32; 3],
) -> Option<WaterDraw> {
    if plan.rows.is_empty() {
        return None;
    }
    let order: Vec<(Option<TextureId>, u32)> =
        textures.iter().enumerate().map(|(i, &texture)| (texture, i as u32)).collect();
    let (corners, draws) = corners_by_material(&water_polygons(plan), &order, window);
    Some(WaterDraw { color, corners, draws })
}
