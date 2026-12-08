//! Two small Graphics Thread bodies in Rust (game core lane, round 11): EEOrbital::Init (the orbiting part's model and
//! its speed from the model's name) and EEROEffects::SceneStarting (the game view's z buffer cleared before the
//! effects draw). Each C++ call or member is a case of EERenderObject.cpp's `EECore9OpA`.

use std::ffi::c_void;

use super::rast::rast;
use super::P;

/// EEOrbital::Init: attached to `model`, its speed from the model's name (degrees per second; 0 first, as the C++).
pub fn ee_gamecpp_ov_orbital_init(orbital: *mut c_void, model: *mut c_void) {
    let (o, m) = (orbital as P, model as P);
    super::records::at_head_mut::<crate::preload_media::EeOrbital>(o, 0).mSpeed = 0.0;
    super::records::at_head_mut::<crate::preload_media::EeOrbital>(o, 0).mModel =
        core::ptr::with_exposed_provenance_mut(m);
    let name_ptr = super::mod_ptr(m, ee_render::ge::modobj::EeGeModPtr::Name) as usize;
    let speed = super::orbital_speed_from_name(name_ptr);
    super::records::at_head_mut::<crate::preload_media::EeOrbital>(o, 0).mSpeed = speed;
}

/// EEROEffects::SceneStarting: the main viewport's view rectangle's z buffer cleared to 1.
pub fn ee_gamecpp_ov_effects_scene_starting() {
    let rect = super::rast::view_rectangle(super::rast::frame_viewport());
    rast().clear_z(1.0, &rect);
}

#[cfg(test)]
mod tests {
    use ee_render::gfx::effect_orbit::ee_gfx_orbital_speed;

    #[test]
    fn a_name_without_the_prefix_does_not_orbit() {
        // SAFETY: a NUL-terminated name
        assert_eq!(unsafe { ee_gfx_orbital_speed(c"turret_01".as_ptr()) }, 0.0);
    }
}
