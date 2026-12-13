//! Clear the game viewport's depth buffer before drawing effects.

use super::rast::rast;

/// EEROEffects::SceneStarting: the main viewport's view rectangle's z buffer cleared to 1.
pub fn ee_gamecpp_ov_effects_scene_starting() {
    let rect = super::rast::view_rectangle(super::rast::frame_viewport());
    rast().clear_z(1.0, &rect);
}

#[cfg(test)]
mod tests {
    use ee_render::gfx::effect_orbit::orbital_speed;

    #[test]
    fn a_name_without_the_prefix_does_not_orbit() {
        assert_eq!(orbital_speed(b"turret_01"), 0.0);
    }
}
