//! Raster callbacks for draw list replay. The table connects the game viewport and lighting state
//! to the model, effect and world overlay recorders.

use ee_base::math::types::{GeRectangle, GeTransformation};
use ee_render::geval::viewport_ffi::ee_ge_viewport_set_depth_range;
use ee_render::gfx::effects::EeGfxColor;
use ee_render::gfx::raster::{EeGfxModel, EeGfxRaster};

use super::{rast, ro_models};

fn model_draw(model: EeGfxModel, opacity: f32) {
    if !ro_models::record(model, opacity) {
        ro_models::draw_model(model, opacity, super::orthographic());
    }
}
fn camera() -> GeTransformation {
    super::ro_views::snapshot().camera
}
fn camera_yaw() -> f32 {
    super::ro_views::snapshot().camera_yaw
}
/// The main viewport as the frame set it and the orthographic view (what `GetScreenPoint` projects through).
fn frame_view() -> (ee_render::geval::viewport::GeViewport, bool) {
    (*rast::frame_viewport_mut(), super::orthographic())
}
fn depth_range(near: f32, far: f32) {
    let viewport = rast::frame_viewport_mut();
    ee_ge_viewport_set_depth_range(viewport, near, far);
    rast::rast().set_viewport(viewport);
    rast::scene_viewport(viewport);
}

/// Goal text uses Tahoma 10 and the scene viewport.
fn draw_text(x: f32, y: f32, text: &[u8], color: EeGfxColor) {
    let rect = rast::scene(|s| s.view_rectangle);
    ro_models::record_label(text, x, y, [color.red, color.green, color.blue], 3, &[rect]);
}

/// The raster table's `label`: a transparent centred text in the labels' font (`font` 0 the default, 1 Tahoma 12,
/// 2 Tahoma 16) and `color` at (`x`, `y`), drawn clipped by the targets ee_gfx gives for its height: the main game
/// form's `view` and `strip`, or the scenario editor's `view`.
#[allow(clippy::too_many_arguments)]
fn label(
    text: &[u8],
    x: f32,
    y: f32,
    color: EeGfxColor,
    font: u32,
    view: &GeRectangle,
    strip: &GeRectangle,
    bottom: f32,
) {
    let free_camera = crate::gamecpp::globals::get!(gFreeCamera);
    let est_height = match font {
        1 => 12.0,
        2 => 16.0,
        _ => 10.0,
    };
    let rects = [*view, *strip];
    let clips = label_clips(&rects, y, est_height, bottom, free_camera);
    ro_models::record_label(text, x, y, [color.red, color.green, color.blue], font as u8, clips);
}

/// A label crossing the boundary is drawn once in each clip, in view then strip order.
fn label_clips(rects: &[GeRectangle; 2], y: f32, height: f32, bottom: f32, free_camera: bool) -> &[GeRectangle] {
    match ee_render::gfx::units::label_targets(y, height, bottom, free_camera) {
        1 | 4 => &rects[..1],
        2 => &rects[1..],
        3 => rects,
        _ => &[],
    }
}

fn texture_32bit() -> bool {
    let screen = super::global_objects::with_pref(|p| p.mScreenID as u32);
    super::screen_supports_32(super::ColorTarget::Texture, screen)
}
fn camera_inverse() -> GeTransformation {
    rast::frame_viewport_mut().camera_inverse
}
fn camera_pitch() -> f32 {
    super::ro_views::snapshot().camera_pitch
}
fn can_modulate_alpha() -> bool {
    rast::rast().can_modulate_alpha()
}

/// The rasterizer as the Rust draws call it, on the current screen (was `gEERustRaster`).
static RASTER: EeGfxRaster = EeGfxRaster {
    lighting: super::render_object::apply_lighting,
    model_draw,
    camera,
    depth_range,
    camera_yaw,
    frame_view,
    draw_text,
    load_texture: ro_models::load_texture,
    screen_line: super::gfxops_direct::draw_screen_line,
    texture_32bit,
    bar_set: ro_models::bar_set,
    bar_draw: ro_models::bar_draw,
    screen_lines: ro_models::record_placement_lines,
    label,
    camera_inverse,
    camera_pitch,
    batch_draw: ro_models::record_batch,
    can_modulate_alpha,
    lighting_inputs: super::render_object::lighting_inputs,
};

/// The raster table (the C++ hands it to ee_gfx's plane models and ground shadows).
pub fn ee_gamecpp_ro_raster() -> &'static EeGfxRaster {
    &RASTER
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_clip_against_the_view_strip_or_both() {
        let view = GeRectangle::default();
        let strip = GeRectangle { top: 100.0, ..view };
        let rects = [view, strip];
        assert_eq!(label_clips(&rects, 87.0, 12.0, 100.0, false), &[view]);
        assert_eq!(label_clips(&rects, 88.0, 12.0, 100.0, false), &rects);
        assert_eq!(label_clips(&rects, 112.0, 12.0, 100.0, false), &rects);
        assert_eq!(label_clips(&rects, 113.0, 12.0, 100.0, false), &[strip]);
        assert_eq!(label_clips(&rects, 113.0, 12.0, 100.0, true), &[view]);
    }

    #[test]
    fn replay_preserves_bar_updates_line_batches_and_text_boundaries() {
        use ee_render::gfx::raster::EeGfxScreenLine;
        use ee_render::renderer::world2d::BarSlot;

        let table = EeGfxRaster {
            bar_set: |slot, rect, colors| {
                assert_eq!(slot, BarSlot::Back);
                assert_eq!(rect, None);
                assert_eq!(colors, Some([EeGfxColor::default(); 4]));
            },
            bar_draw: |slot| assert_eq!(slot, BarSlot::Fill),
            screen_lines: |lines, start, end| {
                assert_eq!(lines.len(), 2);
                assert_eq!((start, end), (0.25, 0.75));
            },
            draw_text: |_, _, text, _| assert_eq!(text, b"goal"),
            label: |text, _, _, _, _, view, strip, _| {
                assert_eq!(text, b"unit");
                assert_eq!((view.top, strip.top), (0.0, 20.0));
            },
            ..RASTER
        };
        table.drawn(false, |list| {
            let color = EeGfxColor::default();
            list.bar_set(BarSlot::Back, None, Some(&[color; 4]));
            list.bar_draw(BarSlot::Fill);
            list.screen_lines(&[EeGfxScreenLine::default(); 2], 0.25, 0.75);
            list.draw_text(0.0, 0.0, "goal\0tail", color);
            let view = GeRectangle::default();
            let strip = GeRectangle { top: 20.0, ..view };
            list.label(b"unit\0tail", 0.0, 0.0, color, 0, &view, &strip, 0.0);
        });
    }

    #[test]
    fn the_table_is_one_static() {
        assert!(std::ptr::eq(ee_gamecpp_ro_raster(), &RASTER));
    }
}
