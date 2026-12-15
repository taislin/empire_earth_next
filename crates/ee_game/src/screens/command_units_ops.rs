//! Screen projection, picking and rendering for the command gesture.

#[cfg(test)]
use crate::screens::command_units::*;
use crate::screens::game_cpp::Cpp;
use ee_base::math::types::{Ge2DPoint, Ge3DLine, Ge3DPoint, GeVector};
use ee_sim::{geom::viewport::GeViewport, world::camera_targets::CameraTargets};

/// Save and restore the world render state around the arrow mesh. The model
/// owner supplies the draw so the live form never needs a control pointer.
pub(crate) fn draw_arrow<C: Cpp + ?Sized>(
    c: &mut C,
    camera: &CameraTargets,
    apply: impl FnOnce(&GeViewport),
    f: &[f32],
    submit: impl FnOnce(&mut C, u32, f32),
) {
    c.cu_save_ambient_color();
    c.cu_transform_reset();
    c.cu_save_viewport();
    let screen = c.cu_screen();
    let intensity = c.cu_ambient_intensity();
    let lighting = c.cu_lighting(screen);
    let zbuffer = c.cu_zbuffer(screen);
    let zcompare = c.cu_zcompare(screen);
    apply(&camera.frame.set_depth_range(0., 0.));
    c.cu_set_zbuffer_test_only(screen);
    c.cu_set_zcompare_less(screen);
    c.cu_set_ambient_white(screen);
    c.cu_set_ambient_intensity(1.0, screen);
    c.cu_set_lighting(0, screen);
    c.cu_transform_yaw(f[0]);
    c.cu_transform_position(f[1], f[2], f[3]);
    let zoom = camera.zoom();
    submit(c, screen, zoom + 0.5);
    camera.frame.set_depth_range(0., 1.);
    c.cu_restore_viewport(screen);
    c.cu_set_zbuffer(zbuffer, screen);
    c.cu_set_zcompare(zcompare, screen);
    c.cu_restore_ambient_color(screen);
    c.cu_set_ambient_intensity(intensity, screen);
    c.cu_set_lighting(lighting, screen);
}

/// Intersect a single frame's pick ray with the plane at the original press height.
pub(crate) fn ground(view: &GeViewport, at: Ge2DPoint, height: f32, ortho: bool) -> Option<Ge3DPoint> {
    let scale = 1.0f32 / view.half_width;
    let x = (at.x - view.x_center) * scale;
    let y = -((at.y - view.y_center) * scale);
    let near = Ge3DPoint { x, y, z: 0. };
    let far = Ge3DPoint { x, y, z: 1. };
    let (a, b) = if ortho {
        (view.denormalize_orthographic_point(near), view.denormalize_orthographic_point(far))
    } else {
        (
            view.denormalize_perspective_point(near, view.front_clipping_distance),
            view.denormalize_perspective_point(far, view.rear_clipping_distance),
        )
    };
    let ray = Ge3DLine { start: a, direction: GeVector { x: b.x - a.x, y: b.y - a.y, z: b.z - a.z } };
    ray.solve_for_z_point(height).map(|(_, p)| p)
}

pub(crate) fn point_at(c: &mut impl Cpp, f: &mut [f32]) -> bool {
    c.cu_point_set(f[2], f[3], f[4]);
    let hit = c.cu_point_at(f[0], f[1]);
    f[2] = c.cu_target_x();
    f[3] = c.cu_target_y();
    f[4] = c.cu_target_z();

    hit
}

#[cfg(test)]
/// The command control's op `op` on `ctl` (its `EEUIRustControl*`) with the op's floats `f`; `None` for another
/// host's.
fn op(c: &mut crate::screens::game_cpp::Fake, ctl: usize, op: u32, a: i64, b: i64, f: &mut [f32]) -> Option<i64> {
    match op {
        EE_SCREENS_CU_POINT_AT => return Some(point_at(c, f) as i64),
        EE_SCREENS_CU_GROUP_CENTER => {
            c.cu_bounds_reset();
            c.cu_group_bounds();
            c.cu_bounds_center();
            f[0] = c.cu_center_x();
            f[1] = c.cu_center_y();
        }
        EE_SCREENS_CU_EXECUTE => c.cu_execute(
            ctl,
            f[0],
            f[1],
            b & EE_SCREENS_CU_EXECUTE_HIT != 0,
            a as u32 as u64,
            b & EE_SCREENS_CU_EXECUTE_FACING != 0,
            f[2],
            b & EE_SCREENS_CU_EXECUTE_DRAGGED != 0,
        ),
        _ => return None,
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn the_arrow_draw_puts_the_rasterizer_back() {
        let mut fake = Fake::default();
        fake.answer("cu_screen", &[1]).answer("cu_lighting", &[3]);
        let camera = CameraTargets::default();
        camera.set_zoom(2.);
        draw_arrow(
            &mut fake,
            &camera,
            |v| assert_eq!((v.near_depth, v.far_depth), (0., 0.)),
            &[0.5, 1., 2., 3.],
            |c, screen, scale| {
                assert_eq!(camera.frame.snapshot().far_depth, 0.);
                c.cu_model_scale(9, scale);
                c.cu_model_draw(9, screen);
            },
        );
        let v = camera.frame.snapshot();
        assert_eq!((v.near_depth, v.far_depth), (0., 1.));
        let calls = fake.calls();
        assert!(calls.contains("cu_transform_yaw(0.5)\ncu_transform_position(1.0, 2.0, 3.0)"));
        assert!(calls.contains("cu_model_scale(9, 2.5)"));
        assert!(calls.ends_with("cu_set_ambient_intensity(0.0, 1)\ncu_set_lighting(3, 1)"));
    }

    #[test]
    fn both_projections_use_the_same_frame_and_press_plane() {
        let mut v = GeViewport { half_width: 2., x_center: 10., y_center: 20., ..GeViewport::default() };
        let at = Ge2DPoint { x: 14., y: 16. };
        assert_eq!(ground(&v, at, 5., true), Some(Ge3DPoint { x: 2., y: 2., z: 5. }));
        assert_eq!(ground(&v, at, 5., false), Some(Ge3DPoint { x: 11., y: 11., z: 5. }));
        v.orthographic_denormalization.m[2][2] = 0.;
        assert_eq!(ground(&v, at, 5., true), None);
    }

    #[test]
    fn the_click_unpacks_its_flags() {
        let mut fake = Fake::default();
        let mut f = [1.0, 2.0, 3.0];
        let flags = EE_SCREENS_CU_EXECUTE_HIT | EE_SCREENS_CU_EXECUTE_DRAGGED;
        op(&mut fake, 9, EE_SCREENS_CU_EXECUTE, 4, flags, &mut f);
        assert_eq!(fake.calls(), "cu_execute(9, 1.0, 2.0, true, 4, false, 3.0, true)");
        assert_eq!(op(&mut fake, 9, EE_SCREENS_CU_ROTATE, 0, 0, &mut f), None);
    }
}
