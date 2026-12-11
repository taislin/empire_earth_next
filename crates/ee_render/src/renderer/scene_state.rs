//! The 3D scene's draw state (R4 step 5, part 2): what the original kept per screen in `GERasterizer`'s screen
//! records and sent through the DX7 rasterizer's state filters to the device, for the passes that draw the 3D world
//! now (models, effects, shadows, terrain, water). The setters the 3D draws call (the raster table's, the lighting
//! set-ups, the render objects' scenes, the command units' arrow) write it; the recorders read it into each draw's
//! [`ModelState`]. Each field holds the last value set, as GE's record did. DX7's filters and GE's records serve the
//! old UI's 2D draws only (iced Phase 3 deletes them).

use ee_base::math::types::GeRectangle;

use crate::renderer::lights::SceneLights;
use crate::renderer::models::{Blend, Compare, Depth, Lighting, ModelState};
use crate::renderer::terrain::{Fog, Ripple, TerrainLights};

/// GE's fog attributes (`GERFogAttributes` less its density, which nothing reads).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogAttributes {
    /// `SetFogType`'s kind
    pub kind: u32,
    pub color: [f32; 3],
    pub start: f32,
    pub end: f32,
    /// `1 / (end - start)`: the linear fade a unit of distance
    pub scale: f32,
}

/// The 3D scene's render states (GE's values: `kZBuffer*`, `kCompare*`, `kBlend*`, `kCull*`; 0 off, 1 on).
#[derive(Clone, Debug, PartialEq)]
pub struct SceneState {
    pub lighting: u32,
    /// the ambient colour as set, its intensity, and their product (`GetComputedAmbientColor`)
    ambient_color: [f32; 3],
    ambient_intensity: f32,
    computed_ambient: [f32; 3],
    pub fog_state: u32,
    pub fog: FogAttributes,
    /// (source, destination)
    pub blending: (u32, u32),
    pub z_buffer: u32,
    pub z_compare: u32,
    pub alpha_testing: u32,
    pub alpha_compare: u32,
    pub alpha_ref: f32,
    pub shading_color_source: u32,
    pub culling: u32,
    pub specular: u32,
    pub color_keying: u32,
    /// the viewport last set by a 3D scene (`SetViewport`): its view rectangle and depth range (near, far)
    pub view_rectangle: GeRectangle,
    pub depth_range: (f32, f32),
    /// the water's ripple (`SetWaterRippleEffect`) and its clock (`TransformToCamera`'s `sWaterTime`)
    pub ripple: Ripple,
    water_time: f32,
}

impl Default for SceneState {
    /// GE's record as made (`GERScreenState`, `GERasterizer`): white fog over 0..1, a white ambient colour of
    /// intensity 0 whose computed colour starts white, an empty view rectangle over the depth range 0..1, every state 0.
    fn default() -> SceneState {
        SceneState {
            lighting: 0,
            ambient_color: [1.0; 3],
            ambient_intensity: 0.0,
            computed_ambient: [1.0; 3],
            fog_state: 0,
            fog: FogAttributes { kind: 0, color: [1.0; 3], start: 0.0, end: 1.0, scale: 1.0 },
            blending: (0, 0),
            z_buffer: 0,
            z_compare: 0,
            alpha_testing: 0,
            alpha_compare: 0,
            alpha_ref: 0.0,
            shading_color_source: 0,
            culling: 0,
            specular: 0,
            color_keying: 0,
            view_rectangle: GeRectangle::default(),
            depth_range: (0.0, 1.0),
            ripple: Ripple::default(),
            water_time: 0.0,
        }
    }
}

impl SceneState {
    /// `SetAmbientColor`: the computed colour is the colour times the intensity.
    pub fn set_ambient_color(&mut self, color: [f32; 3]) {
        self.ambient_color = color;
        self.compute_ambient();
    }

    /// `SetAmbientIntensity`.
    pub fn set_ambient_intensity(&mut self, intensity: f32) {
        self.ambient_intensity = intensity;
        self.compute_ambient();
    }

    fn compute_ambient(&mut self) {
        let i = self.ambient_intensity;
        self.computed_ambient = self.ambient_color.map(|c| c * i);
    }

    /// `GetAmbientColor` (the colour as set).
    pub fn ambient_color(&self) -> [f32; 3] {
        self.ambient_color
    }

    /// `GetAmbientIntensity`.
    pub fn ambient_intensity(&self) -> f32 {
        self.ambient_intensity
    }

    /// `GetComputedAmbientColor`.
    pub fn computed_ambient(&self) -> [f32; 3] {
        self.computed_ambient
    }

    /// `SetViewport`: the viewport's view rectangle and depth range.
    pub fn set_viewport(&mut self, view_rectangle: GeRectangle, near: f32, far: f32) {
        self.view_rectangle = view_rectangle;
        self.depth_range = (near, far);
    }

    /// `SetFogColor`.
    pub fn set_fog_color(&mut self, color: [f32; 3]) {
        self.fog.color = color;
    }

    /// `SetFogRange`: the range and its scale.
    pub fn set_fog_range(&mut self, start: f32, end: f32) {
        self.fog.start = start;
        self.fog.end = end;
        self.fog.scale = 1.0 / (end - start);
    }

    /// The state a model, an effect or a shadow is drawn in now, lit by `lights` when the lighting is on: the
    /// ambient as the device took it (each channel a byte).
    pub fn model_state(&self, lights: &SceneLights) -> ModelState {
        let lighting = (self.lighting != 0).then(|| {
            let byte = |v: f32| crate::geval::vertarr::float_to_long(v * 255.0).clamp(0, 255) as f32 / 255.0;
            Lighting { ambient: self.computed_ambient.map(byte), lights: lights.model_lights() }
        });
        let fog = (self.fog_state == 1).then(|| Fog {
            start: self.fog.start,
            end: self.fog.end,
            color: self.fog.color.map(|c| (c * 255.0) as i32 as u8),
        });
        let blend = match self.blending {
            (4, 5) => Blend::Alpha,
            (1, 1) => Blend::Add,
            (a, b) => Blend::Other(a, b),
        };
        ModelState {
            lighting,
            vertex_color: self.shading_color_source != 0,
            fog,
            blend,
            depth: Depth::from_ge(self.z_buffer, self.z_compare, self.depth_range),
            alpha_test: (self.alpha_testing != 0)
                .then(|| (Compare::from_ge(self.alpha_compare), (self.alpha_ref * 255.0) as i32 as f32)),
            culling: self.culling,
            color_key: self.color_keying != 0,
            specular: self.specular != 0,
        }
    }

    /// `Light(mesh)`: the terrain's lights (the computed ambient and `lights`), none with no visible tile row.
    pub fn terrain_lights(&self, lights: &SceneLights, visible_rows: usize) -> Option<TerrainLights> {
        (visible_rows != 0).then(|| TerrainLights::gather(self.computed_ambient, lights.terrain_lights()))
    }

    /// `TransformToCamera(mesh, ...)`'s water clock: advanced by `scale` times the ripple's rate when a tile row is
    /// visible, unless only the water moves (`water_only`) and the ripple or the water is nil. The ripple and the
    /// clock after.
    pub fn transform_to_camera(
        &mut self,
        visible_rows: usize,
        water_percentage: f32,
        scale: f32,
        water_only: bool,
    ) -> (Ripple, f32) {
        let ripple = self.ripple;
        if visible_rows != 0 && !((ripple.time_rate == 0.0 || water_percentage == 0.0) && water_only) {
            self.water_time += scale * ripple.time_rate;
        }
        (ripple, self.water_time)
    }

    /// The water clock back at 0 (a new map).
    pub fn restart_water_time(&mut self) {
        self.water_time = 0.0;
    }
}

#[cfg(test)]
#[path = "scene_state_tests.rs"]
mod tests;
