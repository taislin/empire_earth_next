//! The scene's lights: the eight light slots the original kept on its Direct3D device (`DX7Rasterizer::AddLight`,
//! `UpdateLight`, `RemoveAllLights`), kept by the renderer for the model and terrain passes (R4 step 5: no light
//! goes through DX7 or GX any more).

use crate::renderer::models::ModelLight;
use crate::renderer::terrain::LIGHT_DIRECTIONAL;

/// The device's light slots.
pub const LIGHT_SLOTS: usize = 8;

/// D3D's `D3DLIGHT_POINT`: a light whose `GELight` style is 0.
const LIGHT_POINT: u32 = 1;

/// One light as the device stored it: its type, diffuse colour (the `GELight`'s computed colour) and direction (the
/// `GELight`'s, negated). Its specular colour was always black; its position, range and attenuation were read by
/// nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SceneLight {
    pub kind: u32,
    pub diffuse: [f32; 3],
    pub direction: [f32; 3],
}

impl SceneLight {
    /// `UpdateLight`'s light of a `GELight`: directional unless its style is 0, the direction negated.
    pub fn new(style: u32, computed_color: [f32; 3], direction: [f32; 3]) -> SceneLight {
        SceneLight {
            kind: if style != 0 { LIGHT_DIRECTIONAL } else { LIGHT_POINT },
            diffuse: computed_color,
            direction: [-direction[0], -direction[1], -direction[2]],
        }
    }
}

/// The light slots, each empty or in use with its light.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneLights {
    slots: [Option<SceneLight>; LIGHT_SLOTS],
}

impl SceneLights {
    /// `AddLight`: `light` in the first free slot, its index; none when every slot is in use.
    pub fn add(&mut self, light: SceneLight) -> Option<u32> {
        let index = self.slots.iter().position(Option::is_none)?;
        self.slots[index] = Some(light);
        Some(index as u32)
    }

    /// `UpdateLight`: slot `index`'s light replaced; false (and nothing changed) when the slot is not in use.
    pub fn update(&mut self, index: u32, light: SceneLight) -> bool {
        match self.slots.get_mut(index as usize) {
            Some(slot @ Some(_)) => {
                *slot = Some(light);
                true
            }
            _ => false,
        }
    }

    /// `RemoveAllLights`.
    pub fn clear(&mut self) {
        self.slots = [None; LIGHT_SLOTS];
    }

    /// The lights in use, in slot order.
    pub fn in_use(&self) -> impl Iterator<Item = &SceneLight> {
        self.slots.iter().flatten()
    }

    /// The model pass's lights: the directional lights in use with a colour (`to_light`: the light's direction).
    pub fn model_lights(&self) -> Vec<ModelLight> {
        self.in_use()
            .filter(|l| l.kind == LIGHT_DIRECTIONAL && l.diffuse != [0.0; 3])
            .map(|l| {
                let d = l.direction;
                ModelLight { diffuse: l.diffuse, specular: [0.0; 3], to_light: [-d[0], -d[1], -d[2]] }
            })
            .collect()
    }

    /// The terrain's view of the lights in use: (type, diffuse, direction) each (`TerrainLights::gather`).
    pub fn terrain_lights(&self) -> Vec<(u32, [f32; 3], [f32; 3])> {
        self.in_use().map(|l| (l.kind, l.diffuse, l.direction)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUN: [f32; 3] = [0.25, 0.5, 1.0];

    #[test]
    fn a_light_takes_the_first_free_slot_until_all_are_in_use() {
        let mut lights = SceneLights::default();
        let light = SceneLight::new(1, [0.1, 0.2, 0.3], SUN);
        for i in 0..LIGHT_SLOTS as u32 {
            assert_eq!(lights.add(light), Some(i));
        }
        assert_eq!(lights.add(light), None, "every slot in use");
        lights.clear();
        assert_eq!(lights.in_use().count(), 0);
        assert_eq!(lights.add(light), Some(0));
    }

    #[test]
    fn only_a_slot_in_use_is_updated() {
        let mut lights = SceneLights::default();
        let first = SceneLight::new(1, [0.1, 0.2, 0.3], SUN);
        assert!(!lights.update(0, first), "not in use");
        assert!(!lights.update(LIGHT_SLOTS as u32, first), "out of range");
        let index = lights.add(first).unwrap();
        let second = SceneLight::new(1, [1.0, 1.0, 1.0], [0.0, 0.0, -1.0]);
        assert!(lights.update(index, second));
        assert_eq!(lights.in_use().copied().collect::<Vec<_>>(), [second]);
    }

    #[test]
    fn a_light_is_stored_as_the_device_did_and_the_passes_read_its_direction_back() {
        let point = SceneLight::new(0, [0.1, 0.2, 0.3], SUN);
        assert_eq!((point.kind, point.direction), (LIGHT_POINT, [-0.25, -0.5, -1.0]));
        let mut lights = SceneLights::default();
        lights.add(point);
        lights.add(SceneLight::new(1, [0.0; 3], SUN));
        lights.add(SceneLight::new(1, [0.5, 0.5, 0.5], SUN));
        let model = lights.model_lights();
        assert_eq!(model.len(), 1, "only the directional light with a colour");
        assert_eq!((model[0].diffuse, model[0].specular, model[0].to_light), ([0.5; 3], [0.0; 3], SUN));
        let terrain = lights.terrain_lights();
        assert_eq!(terrain.len(), 3, "every light in use, in slot order");
        assert_eq!(terrain[2], (LIGHT_DIRECTIONAL, [0.5; 3], [-0.25, -0.5, -1.0]));
    }
}
