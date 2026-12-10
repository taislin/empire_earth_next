//! The right-drag command control's constructor and destructor bodies in Rust over one-statement C++ shims (UI
//! lane round 8; the shims are `ee_screenscpp_cu_*` in `User Interface Thread/EEUICCommandUnits.cpp`): the facing
//! arrow's textured quad model and its "Unit Facing Arrow" texture. `cu` is the `EEUICCommandUnits*`.

use ee_base::math::types::{Ge3DPoint, GeVector};
use ee_render::gfx::effects::EeGfxTexCoord;
use ee_render::gfx::mesh::{
    EeGfxMeshTriangle, EeGfxMeshVertex, EE_GFX_MESH_COORD, EE_GFX_MESH_NORMAL, EE_GFX_MESH_POINT,
};

use crate::screens::game_cpp::{Cpp, EeScreensShimText};

/// The arrow's corners and their texture coordinates.
const CU_POINTS: [[f32; 3]; 4] = [[-0.25, 0.5, 0.0], [0.25, 0.5, 0.0], [0.25, 0.0, 0.0], [-0.25, 0.0, 0.0]];
const CU_COORDINATES: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// The arrow's quad as the constructor wrote it into the model: each corner's point, normal (up) and texture
/// coordinate; the triangles (0, 1, 2) and (0, 2, 3).
pub(crate) fn arrow_mesh() -> (Vec<EeGfxMeshVertex>, Vec<EeGfxMeshTriangle>) {
    let vertices = CU_POINTS
        .iter()
        .zip(&CU_COORDINATES)
        .map(|(p, t)| EeGfxMeshVertex {
            set: EE_GFX_MESH_POINT | EE_GFX_MESH_NORMAL | EE_GFX_MESH_COORD,
            point: Ge3DPoint { x: p[0], y: p[1], z: p[2] },
            normal: GeVector { x: 0.0, y: 0.0, z: 1.0 },
            coord: EeGfxTexCoord { u: t[0], v: t[1] },
            ..EeGfxMeshVertex::default()
        })
        .collect();
    let triangles = (0..2).map(|i| EeGfxMeshTriangle { set: 1, v: [0, i + 1, i + 2] }).collect();
    (vertices, triangles)
}

/// The constructor's body after the record and the display mode (`listener` the `EEAMouseClick*`).
pub(crate) fn construct(c: &mut impl Cpp, cu: usize, listener: usize) {
    c.cu_set_listener(cu, listener);
    c.cu_listener_reference(cu);
    c.cu_always_dirty(cu);
    // the arrow's model with its quad (`arrow_mesh`), its ranges and its bounding volumes
    c.cu_model_new(cu);
    c.cu_model_reference(cu);
    c.cu_set_description();
    let description = c.cu_description();
    let texture = c.texture_load(EeScreensShimText::of(b"textures\\Unit Facing Arrow"), description);
    c.cu_set_texture(cu, texture);
    if texture != 0 {
        c.texture_reference(texture);
        c.texture_alpha_texture(texture);
        c.texture_color_texture(texture);
        c.texture_min_filter(texture, 1);
        c.texture_mag_filter(texture, 1);
        c.texture_mip_point(texture);
        c.texture_mip_bias(texture, -1.0);
        c.texture_clamp(texture);
    }
    // (the original then set the arrow's material 0 texture: the draw takes the arrow's texture itself,
    // `cu_direct::cu_model_draw`, so no material holds it)
}

/// The destructor's body.
pub(crate) fn destroy(c: &mut impl Cpp, cu: usize) {
    c.cu_listener_dereference(cu);
    c.cu_model_dereference(cu);
    c.cu_texture_dereference(cu);
}

#[cfg(not(test))]
pub(crate) mod ffi {
    use crate::screens::game_cpp::Ffi;

    /// `EEUICCommandUnits`' constructor's body after the record and the display mode.
    pub fn ee_screens_cu_construct(cu: usize, listener: usize) {
        super::construct(&mut Ffi, cu, listener)
    }
    /// `~EEUICCommandUnits`' body.
    pub fn ee_screens_cu_destroy(cu: usize) {
        super::destroy(&mut Ffi, cu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn the_arrow_model_and_texture() {
        let mut f = Fake::default();
        f.answer("texture_load", &[9]);
        construct(&mut f, 0x10, 0x20);
        let calls = f.calls();
        assert!(calls
            .starts_with("cu_set_listener(16, 32)\ncu_listener_reference(16)\ncu_always_dirty(16)\ncu_model_new(16)"));
        assert!(calls.contains("cu_model_new(16)\ncu_model_reference(16)\ncu_set_description()"));
        let (vertices, triangles) = arrow_mesh();
        assert_eq!(vertices[3].point, Ge3DPoint { x: -0.25, y: 0.0, z: 0.0 });
        assert_eq!(vertices[2].coord, EeGfxTexCoord { u: 1.0, v: 1.0 });
        assert_eq!(triangles.iter().map(|t| t.v).collect::<Vec<_>>(), [[0, 1, 2], [0, 2, 3]]);
        assert!(calls.contains("cu_set_texture(16, 9)\ntexture_reference(9)\ntexture_alpha_texture(9)"));
        assert!(calls.ends_with("texture_mip_bias(9, -1.0)\ntexture_clamp(9)"));
        let mut f = Fake::default();
        construct(&mut f, 0x10, 0x20);
        assert!(f.calls().ends_with("cu_set_texture(16, 0)"));
        destroy(&mut f, 0x10);
        assert!(f
            .calls()
            .ends_with("cu_listener_dereference(16)\ncu_model_dereference(16)\ncu_texture_dereference(16)"));
    }
}
