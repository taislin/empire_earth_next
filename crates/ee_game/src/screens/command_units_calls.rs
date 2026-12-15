//! The facing arrow mesh and the original resource lifetime replay.
use ee_base::math::types::{Ge3DPoint, GeVector};
use ee_render::gfx::effects::EeGfxTexCoord;
use ee_render::gfx::mesh::{
    EeGfxMeshTriangle, EeGfxMeshVertex, EE_GFX_MESH_COORD, EE_GFX_MESH_NORMAL, EE_GFX_MESH_POINT,
};

#[cfg(test)]
use crate::screens::game_cpp::Fake;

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
#[cfg(test)]
fn construct(c: &mut Fake, cu: usize, listener: usize) {
    c.cu_set_listener(cu, listener);
    c.cu_listener_reference(cu);
    c.cu_always_dirty(cu);
    // the arrow's model with its quad (`arrow_mesh`), its ranges and its bounding volumes
    c.cu_model_new(cu);
    c.cu_model_reference(cu);
    // the "Unit Facing Arrow" texture with its stage (`obj_direct::cu_load_texture`: the renderer's, R4.5b step 5)
    let texture = c.cu_load_texture();
    c.cu_set_texture(cu, texture);
    // (the original then set the arrow's material 0 texture: the draw takes the arrow's texture itself,
    // `cu_direct::cu_model_draw`, so no material holds it)
}

/// The destructor's body.
#[cfg(test)]
fn destroy(c: &mut Fake, cu: usize) {
    c.cu_listener_dereference(cu);
    c.cu_model_dereference(cu);
    c.cu_texture_dereference(cu);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn the_arrow_model_and_texture() {
        let mut f = Fake::default();
        f.answer("cu_load_texture", &[9]);
        construct(&mut f, 0x10, 0x20);
        let calls = f.calls();
        assert!(calls
            .starts_with("cu_set_listener(16, 32)\ncu_listener_reference(16)\ncu_always_dirty(16)\ncu_model_new(16)"));
        assert!(calls.contains("cu_model_new(16)\ncu_model_reference(16)\ncu_load_texture()"));
        let (vertices, triangles) = arrow_mesh();
        assert_eq!(vertices[3].point, Ge3DPoint { x: -0.25, y: 0.0, z: 0.0 });
        assert_eq!(vertices[2].coord, EeGfxTexCoord { u: 1.0, v: 1.0 });
        assert_eq!(triangles.iter().map(|t| t.v).collect::<Vec<_>>(), [[0, 1, 2], [0, 2, 3]]);
        assert!(calls.ends_with("cu_load_texture()\ncu_set_texture(16, 9)"));
        let mut f = Fake::default();
        construct(&mut f, 0x10, 0x20);
        assert!(f.calls().ends_with("cu_set_texture(16, 0)"));
        destroy(&mut f, 0x10);
        assert!(f
            .calls()
            .ends_with("cu_listener_dereference(16)\ncu_model_dereference(16)\ncu_texture_dereference(16)"));
    }
}
