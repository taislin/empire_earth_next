//! HUD-specific safe widgets for the in-game HUD (form 11, `scott_main_game_form`).
//!
//! - [`TiledSprite`]: draws an `image::Handle` tiled `across` x `down` times across its layout bounds
//!   (matching `UIStretchedTiledBackground`: `tile_w = bounds.width / across`, `tile_h = bounds.height / down`),
//!   snapped to whole pixels and clipped to `bounds` so sub-tile edges never bleed.
//! - [`SpriteButton`]: draws a sprite-cut button (normal / pressed `image::Handle`, optional overlay icon,
//!   optional aligned text label, optional backdrop/border, disabled dimming) and reports itself to the
//!   fixture's [`ProbeTag`].
//! - [`HudMinimap`]: draws the minimap image inside a black frame with 4 crisp 1px camera viewport trapezoid
//!   lines clipped to `bounds`, and forwards left/right clicks with normalized `[0..1]` coordinates.
//! - [`HudStatusBar`]: draws a toolkit-style status bar (translucent track, optional border, proportional fill,
//!   optional centered readout).

use std::any::Any;

use iced_core::layout::{self, Layout};
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::{Operation, Widget};
use iced_core::{
    alignment, image, keyboard, mouse, overlay, renderer, text, Background, Border, Color, Element, Event, Length,
    Pixels, Point, Rectangle, Shell, Size, Vector,
};

use crate::probe::ProbeTag;

// =====================================================================================================================
// TiledSprite
// =====================================================================================================================

/// Draws `handle` stretched or tiled (`across` x `down`) across its layout bounds, clipped cleanly to `bounds`.
pub struct TiledSprite {
    handle: image::Handle,
    across: f32,
    down: f32,
    filter: image::FilterMethod,
    width: Length,
    height: Length,
}

impl TiledSprite {
    /// A single stretched sprite (`across = 1.0`, `down = 1.0`).
    pub fn single(handle: image::Handle) -> Self {
        Self {
            handle,
            across: 1.0,
            down: 1.0,
            filter: image::FilterMethod::Linear,
            width: Length::Fill,
            height: Length::Fill,
        }
    }

    /// A sprite tiled `across` times horizontally and `down` times vertically (`UIStretchedTiledBackground`).
    pub fn tiled(handle: image::Handle, across: f32, down: f32) -> Self {
        Self {
            handle,
            across: across.abs().max(0.01),
            down: down.abs().max(0.01),
            filter: image::FilterMethod::Linear,
            width: Length::Fill,
            height: Length::Fill,
        }
    }

    /// Sets the texture sampling filter (`Nearest` for `EEButtonObject` icons, `Linear` for UI chrome).
    pub fn filter_method(mut self, filter: image::FilterMethod) -> Self {
        self.filter = filter;
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for TiledSprite {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.width, self.height, Size::ZERO))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        // The original stretched tiles use inclusive `rect.width() = bounds.width - 1.0`,
        // tile span `w = rect_w / across`, stride `w + 1.0`, each tile's `[x, x + w]` rounded to nearest inclusive
        // pixel (`+ 1.0` exclusive). Single-tile sprites (`across == 1.0`, `down == 1.0`) fill `bounds` directly.
        if (self.across - 1.0).abs() < 1e-4 && (self.down - 1.0).abs() < 1e-4 {
            let picture = image::Image::new(self.handle.clone()).filter_method(self.filter).snap(false);
            renderer.draw_image(picture, bounds, clip);
            return;
        }
        let rect_w = (bounds.width - 1.0).max(0.0);
        let rect_h = (bounds.height - 1.0).max(0.0);
        let tile_w = rect_w / self.across;
        let tile_h = rect_h / self.down;
        let stride_x = tile_w + 1.0;
        let stride_y = tile_h + 1.0;
        let cols = if self.across <= 1.0 { 1 } else { ((rect_w / stride_x).floor() as u32 + 1).clamp(1, 64) };
        let rows = if self.down <= 1.0 { 1 } else { ((rect_h / stride_y).floor() as u32 + 1).clamp(1, 64) };

        for row in 0..rows {
            let fy = bounds.y + row as f32 * stride_y;
            let y0 = fy.round();
            let y1 = (fy + tile_h).round() + 1.0;
            if y1 <= y0 {
                continue;
            }
            for col in 0..cols {
                let fx = bounds.x + col as f32 * stride_x;
                let x0 = fx.round();
                let x1 = (fx + tile_w).round() + 1.0;
                if x1 <= x0 {
                    continue;
                }
                let tile_rect = Rectangle { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
                let picture = image::Image::new(self.handle.clone()).filter_method(self.filter).snap(false);
                renderer.draw_image(picture, tile_rect, clip);
            }
        }
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<TiledSprite> for Element<'a, M, iced_core::Theme, R> {
    fn from(w: TiledSprite) -> Self {
        Element::new(w)
    }
}

// =====================================================================================================================
// SpriteButton
// =====================================================================================================================

/// Click payload emitted by [`SpriteButton::on_click`], preserving mouse button and keyboard modifiers
/// (e.g. right-click to dequeue, Shift+click to queue 5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonClick {
    pub right_button: bool,
    pub double: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Default)]
struct SpriteButtonState {
    last_click: Option<mouse::Click>,
    pressed: bool,
    right_pressed: bool,
    hovered: bool,
    modifiers: keyboard::Modifiers,
}

/// Interactive HUD button drawn from sprite cuts (`normal` / `pressed`), with optional overlay icon and label.
pub struct SpriteButton<'a, M> {
    key: &'static str,
    underlay: Option<image::Handle>,
    dither: Option<image::Handle>,
    normal: Option<image::Handle>,
    pressed: Option<image::Handle>,
    overlay: Option<image::Handle>,
    backdrop: Option<Color>,
    border_color: Option<Color>,
    border_width: f32,
    label: String,
    count_label: String,
    font: iced_core::Font,
    text_size: f32,
    text_color: Color,
    text_shadow: Option<f32>,
    align_x: text::Alignment,
    disabled: bool,
    allow_cancel: bool,
    face_opacity: f32,
    width: Length,
    height: Length,
    on_press: Option<M>,
    on_click: Option<Box<dyn Fn(ButtonClick) -> M + 'a>>,
}

impl<'a, M: Clone> SpriteButton<'a, M> {
    pub fn new(key: &'static str) -> Self {
        Self {
            key,
            underlay: None,
            dither: None,
            normal: None,
            pressed: None,
            overlay: None,
            backdrop: None,
            border_color: None,
            border_width: 0.0,
            label: String::new(),
            count_label: String::new(),
            font: iced_core::Font::DEFAULT,
            text_size: 12.0,
            text_color: Color::WHITE,
            text_shadow: None,
            align_x: text::Alignment::Center,
            disabled: false,
            allow_cancel: false,
            face_opacity: 1.0,
            width: Length::Fill,
            height: Length::Fill,
            on_press: None,
            on_click: None,
        }
    }

    /// Fade the normal face, backdrop and border of an alert. Pressing it restores full opacity.
    pub fn face_opacity(mut self, opacity: f32) -> Self {
        self.face_opacity = opacity;
        self
    }

    /// Icon image drawn full-bleed UNDER the normal/pressed border sprite (e.g. `EEUIFMGStatusButton` icon).
    pub fn underlay(mut self, handle: Option<image::Handle>) -> Self {
        self.underlay = handle;
        self
    }

    /// Dither image drawn over `underlay` (under the border) when `disabled` is true.
    pub fn dither(mut self, handle: Option<image::Handle>) -> Self {
        self.dither = handle;
        self
    }

    /// Build-queue count drawn at the top-left corner `(x + 3, y + 1)`.
    pub fn count_label(mut self, label: impl Into<String>, font: iced_core::Font, size: f32) -> Self {
        self.count_label = label.into();
        self.font = font;
        self.text_size = size;
        self
    }

    /// Enables the toolkit `mStyle10` 1 px down-right drop shadow on button text (`tahoma_12_shadow`).
    pub fn text_shadow(mut self, offset: Option<f32>) -> Self {
        self.text_shadow = offset;
        self
    }

    pub fn normal(mut self, handle: Option<image::Handle>) -> Self {
        self.normal = handle;
        self
    }

    pub fn pressed(mut self, handle: Option<image::Handle>) -> Self {
        self.pressed = handle;
        self
    }

    pub fn overlay(mut self, handle: Option<image::Handle>) -> Self {
        self.overlay = handle;
        self
    }

    pub fn backdrop(mut self, color: Option<Color>) -> Self {
        self.backdrop = color;
        self
    }

    pub fn border(mut self, color: Color, width: f32) -> Self {
        self.border_color = Some(color);
        self.border_width = width;
        self
    }

    pub fn label(mut self, label: impl Into<String>, font: iced_core::Font, size: f32, color: Color) -> Self {
        self.label = label.into();
        self.font = font;
        self.text_size = size;
        self.text_color = color;
        self
    }

    pub fn align_x(mut self, align_x: text::Alignment) -> Self {
        self.align_x = align_x;
        self
    }

    /// A queued item can still be cancelled when buying another is disabled.
    pub fn allow_cancel(mut self, allow: bool) -> Self {
        self.allow_cancel = allow;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }

    /// Click callback receiving both left and right mouse button releases along with keyboard modifiers.
    pub fn on_click(mut self, click: impl Fn(ButtonClick) -> M + 'a) -> Self {
        self.on_click = Some(Box::new(click));
        self
    }
}

impl<M: Clone, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for SpriteButton<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SpriteButtonState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SpriteButtonState::default())
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.width, self.height, Size::ZERO))
    }

    fn operate(&mut self, _tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        if !self.key.is_empty() {
            let mut tag = ProbeTag { key: self.key, label: self.label.clone() };
            operation.custom(None, layout.bounds(), &mut tag);
        }
        if !self.label.is_empty() {
            operation.text(None, layout.bounds(), &self.label);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<SpriteButtonState>();
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) = event {
            state.modifiers = *mods;
        }
        let over = cursor.is_over(layout.bounds());
        state.hovered = over;
        if self.disabled {
            state.pressed = false;
            if !self.allow_cancel {
                state.right_pressed = false;
                return;
            }
        }
        let interactive = !self.disabled && (self.on_press.is_some() || self.on_click.is_some());
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over && interactive => {
                state.pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed => {
                state.pressed = false;
                if over {
                    if let Some(on_click) = &self.on_click {
                        let click = mouse::Click::new(
                            cursor.position().unwrap_or(layout.bounds().center()),
                            mouse::Button::Left,
                            state.last_click,
                        );
                        state.last_click = Some(click);
                        shell.publish(on_click(ButtonClick {
                            right_button: false,
                            double: click.kind() == mouse::click::Kind::Double,
                            shift: state.modifiers.shift(),
                            ctrl: state.modifiers.control(),
                            alt: state.modifiers.alt(),
                        }));
                    } else if let Some(m) = self.on_press.clone() {
                        shell.publish(m);
                    }
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if over && self.on_click.is_some() => {
                state.right_pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)) if state.right_pressed => {
                state.right_pressed = false;
                if over {
                    if let Some(on_click) = &self.on_click {
                        state.last_click = None;
                        shell.publish(on_click(ButtonClick {
                            right_button: true,
                            double: false,
                            shift: state.modifiers.shift(),
                            ctrl: state.modifiers.control(),
                            alt: state.modifiers.alt(),
                        }));
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &R,
    ) -> mouse::Interaction {
        if (!self.disabled || self.allow_cancel)
            && (self.on_press.is_some() || self.on_click.is_some())
            && cursor.is_over(layout.bounds())
        {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        let state = tree.state.downcast_ref::<SpriteButtonState>();
        let is_pressed = state.pressed && state.hovered;
        let opacity = if is_pressed { 1.0 } else { self.face_opacity };
        let fade = |color: Color| Color { a: color.a * opacity, ..color };

        if self.backdrop.is_some() || self.border_color.is_some() {
            let border = match self.border_color.map(fade) {
                Some(color) => Border { color, width: self.border_width, radius: 0.0.into() },
                None => Border::default(),
            };
            renderer.fill_quad(
                renderer::Quad { bounds, border, ..renderer::Quad::default() },
                Background::Color(fade(self.backdrop.unwrap_or(Color::TRANSPARENT))),
            );
        }

        if let Some(underlay) = &self.underlay {
            // `EEButtonObject` sets `MinFilterMode = 0, MagFilterMode = 0` (`db_media.rs`): point-sampled icons.
            let picture = image::Image::new(underlay.clone()).filter_method(image::FilterMethod::Nearest).snap(false);
            renderer.draw_image(picture, bounds, clip);
            if self.disabled {
                if let Some(dither) = &self.dither {
                    renderer.with_layer(clip, |renderer| {
                        let dp =
                            image::Image::new(dither.clone()).filter_method(image::FilterMethod::Linear).snap(false);
                        renderer.draw_image(dp, bounds, clip);
                    });
                }
            }
        }

        let sprite = if is_pressed { self.pressed.as_ref().or(self.normal.as_ref()) } else { self.normal.as_ref() };
        if let Some(handle) = sprite {
            let picture = image::Image::new(handle.clone())
                .filter_method(image::FilterMethod::Linear)
                .snap(false)
                .opacity(opacity);
            if self.underlay.is_some() {
                renderer.with_layer(clip, |renderer| renderer.draw_image(picture, bounds, clip));
            } else {
                renderer.draw_image(picture, bounds, clip);
            }
        }

        if let Some(overlay) = &self.overlay {
            let inset = (bounds.width.min(bounds.height) * 0.08).round();
            let inner = Rectangle {
                x: bounds.x + inset,
                y: bounds.y + inset,
                width: (bounds.width - inset * 2.0).max(1.0),
                height: (bounds.height - inset * 2.0).max(1.0),
            };
            let picture = image::Image::new(overlay.clone()).filter_method(image::FilterMethod::Linear).snap(false);
            renderer.draw_image(picture, inner, clip);
        }

        if self.disabled && (self.underlay.is_none() || self.dither.is_none()) {
            renderer.fill_quad(
                renderer::Quad { bounds, ..renderer::Quad::default() },
                Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.45)),
            );
        }

        if !self.count_label.is_empty() {
            let text = iced_core::Text {
                content: self.count_label.clone(),
                bounds: Size::new((bounds.width - 4.0).max(1.0), bounds.height),
                size: Pixels(self.text_size),
                line_height: text::LineHeight::default(),
                font: self.font,
                align_x: text::Alignment::Left,
                align_y: alignment::Vertical::Top,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            };
            let pos = Point::new(bounds.x + 3.0, bounds.y + 1.0);
            if let Some(sh) = self.text_shadow {
                renderer.fill_text(text.clone(), Point::new(pos.x + sh, pos.y + sh), Color::BLACK, clip);
            }
            renderer.fill_text(text, pos, Color::WHITE, clip);
        }

        if !self.label.is_empty() {
            let tx = match self.align_x {
                text::Alignment::Left => bounds.x + 3.0,
                text::Alignment::Right => bounds.x + bounds.width - 3.0,
                _ => bounds.center_x(),
            };
            let color = if self.disabled {
                Color::from_rgba(self.text_color.r, self.text_color.g, self.text_color.b, 0.5)
            } else {
                self.text_color
            };
            let text = iced_core::Text {
                content: self.label.clone(),
                bounds: Size::new((bounds.width - 4.0).max(1.0), bounds.height),
                size: Pixels(self.text_size),
                line_height: text::LineHeight::default(),
                font: self.font,
                align_x: self.align_x,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            };
            let pos = Point::new(tx, bounds.center_y());
            if let Some(sh) = self.text_shadow {
                let shade = if color.r + color.g + color.b > 0.1 { Color::BLACK } else { Color::WHITE };
                renderer.fill_text(text.clone(), Point::new(pos.x + sh, pos.y + sh), shade, clip);
            }
            renderer.fill_text(text, pos, color, clip);
        }
    }
}

impl<'a, M: Clone + 'a, R: crate::UiRenderer + 'a> From<SpriteButton<'a, M>> for Element<'a, M, iced_core::Theme, R> {
    fn from(w: SpriteButton<'a, M>) -> Self {
        Element::new(w)
    }
}

// =====================================================================================================================
// HudMinimap + Zero-Readback GPU Texture Primitive
// =====================================================================================================================

/// Mouse button for [`MinimapEvent`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinimapButton {
    Left,
    Right,
}

/// Interactive minimap pointer event with normalized `[0..1]` coordinates inside the minimap bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinimapEvent {
    pub u: f32,
    pub v: f32,
    pub button: MinimapButton,
    pub drag: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Default)]
struct HudMinimapState {
    dragging: bool,
    modifiers: keyboard::Modifiers,
}

const GPU_TEXTURE_SHADER: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var uvs = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(2.0, 1.0),
        vec2<f32>(0.0, -1.0),
    );
    var out: VsOut;
    out.pos = vec4<f32>(positions[idx], 0.0, 1.0);
    out.uv = uvs[idx];
    return out;
}

@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    return textureSample(tex, samp, in.uv);
}
"#;

/// Zero-readback `iced_wgpu` custom primitive that samples a shared `wgpu::TextureView` directly
/// inside `iced_wgpu`'s existing render pass.
#[derive(Debug)]
struct GpuTexturePrimitive {
    view: wgpu::TextureView,
    revision: u64,
}

struct GpuTexturePipeline {
    render_pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    bind_group: Option<wgpu::BindGroup>,
    cached_revision: u64,
}

impl iced_wgpu::primitive::Pipeline for GpuTexturePipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ee_iced gpu texture shader"),
            source: wgpu::ShaderSource::Wgsl(GPU_TEXTURE_SHADER.into()),
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ee_iced gpu texture bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ee_iced gpu texture layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });
        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ee_iced gpu texture pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ee_iced gpu texture sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        Self { render_pipeline, bind_group_layout, sampler, bind_group: None, cached_revision: 0 }
    }
}

impl iced_wgpu::primitive::Primitive for GpuTexturePrimitive {
    type Pipeline = GpuTexturePipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _bounds: &Rectangle,
        _viewport: &iced_graphics::Viewport,
    ) {
        if pipeline.bind_group.is_none() || pipeline.cached_revision != self.revision {
            pipeline.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ee_iced gpu texture bg"),
                layout: &pipeline.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&self.view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&pipeline.sampler) },
                ],
            }));
            pipeline.cached_revision = self.revision;
        }
    }

    fn draw(&self, pipeline: &Self::Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(bg) = &pipeline.bind_group else {
            return false;
        };
        render_pass.set_pipeline(&pipeline.render_pipeline);
        render_pass.set_bind_group(0, bg, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}

/// A signal flare with bounds in normalized minimap coordinates, including any part outside the map.
#[derive(Clone, Debug, PartialEq)]
pub struct MinimapFlare {
    pub image: image::Handle,
    /// Left, top, width and height.
    pub bounds: [f32; 4],
}

/// Minimap widget: black backdrop, minimap texture (CPU `image::Handle` or zero-readback `wgpu::TextureView`),
/// 4 crisp 1px white camera viewport trapezoid lines clipped to `bounds`, and interactive click/drag handling.
pub struct HudMinimap<'a, M> {
    image: Option<image::Handle>,
    gpu_texture: Option<(wgpu::TextureView, u64)>,
    /// Four line segments in normalized `[0..1]` minimap coordinates: `[x0, y0, x1, y1]`.
    camera_lines: [[f32; 4]; 4],
    show_lines: bool,
    flare: Option<MinimapFlare>,
    width: Length,
    height: Length,
    on_event: Option<Box<dyn Fn(MinimapEvent) -> M + 'a>>,
}

impl<'a, M> HudMinimap<'a, M> {
    pub fn new(image: Option<image::Handle>, camera_lines: [[f32; 4]; 4], show_lines: bool) -> Self {
        Self {
            image,
            gpu_texture: None,
            camera_lines,
            show_lines,
            flare: None,
            width: Length::Fill,
            height: Length::Fill,
            on_event: None,
        }
    }

    pub fn flare(mut self, flare: Option<MinimapFlare>) -> Self {
        self.flare = flare;
        self
    }

    /// Binds a shared GPU `wgpu::TextureView` directly for zero-readback rendering under `iced_wgpu`.
    pub fn gpu_texture(mut self, view: wgpu::TextureView, revision: u64) -> Self {
        self.gpu_texture = Some((view, revision));
        self
    }

    pub fn on_event(mut self, handler: impl Fn(MinimapEvent) -> M + 'a) -> Self {
        self.on_event = Some(Box::new(handler));
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }
}

/// Draws a 1px axis-stepped line clipped to `clip` using `renderer.fill_quad`.
fn draw_thin_line<R: iced_core::Renderer>(
    renderer: &mut R,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: Color,
    clip: Rectangle,
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let steps = dx.abs().max(dy.abs()).ceil() as i32;
    if steps <= 0 {
        return;
    }
    let steps = steps.min(512);
    // Fast path for horizontal/vertical lines: 1 quad instead of `steps` quads.
    if dy.abs() < 0.5 {
        let left = x0.min(x1).round();
        let right = x0.max(x1).round().max(left + 1.0);
        let y = y0.round();
        if let Some(q) = Rectangle::new(Point::new(left, y), Size::new(right - left, 1.0)).intersection(&clip) {
            renderer.fill_quad(renderer::Quad { bounds: q, ..renderer::Quad::default() }, Background::Color(color));
        }
        return;
    }
    if dx.abs() < 0.5 {
        let top = y0.min(y1).round();
        let bottom = y0.max(y1).round().max(top + 1.0);
        let x = x0.round();
        if let Some(q) = Rectangle::new(Point::new(x, top), Size::new(1.0, bottom - top)).intersection(&clip) {
            renderer.fill_quad(renderer::Quad { bounds: q, ..renderer::Quad::default() }, Background::Color(color));
        }
        return;
    }
    let inv = 1.0 / steps as f32;
    for i in 0..=steps {
        let t = i as f32 * inv;
        let px = (x0 + dx * t).round();
        let py = (y0 + dy * t).round();
        let pt = Rectangle::new(Point::new(px, py), Size::new(1.0, 1.0));
        if let Some(q) = pt.intersection(&clip) {
            renderer.fill_quad(renderer::Quad { bounds: q, ..renderer::Quad::default() }, Background::Color(color));
        }
    }
}

impl<M, R: crate::UiRenderer + 'static> Widget<M, iced_core::Theme, R> for HudMinimap<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<HudMinimapState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(HudMinimapState::default())
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.width, self.height, Size::ZERO))
    }

    fn operate(&mut self, _tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        let mut tag = ProbeTag { key: "hud_minimap", label: String::new() };
        operation.custom(None, layout.bounds(), &mut tag);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<HudMinimapState>();
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) = event {
            state.modifiers = *mods;
        }
        let bounds = layout.bounds();
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        let norm = |p: Point| -> (f32, f32) {
            (((p.x - bounds.x) / bounds.width).clamp(0.0, 1.0), ((p.y - bounds.y) / bounds.height).clamp(0.0, 1.0))
        };
        let emit = |shell: &mut Shell<'_, M>, on_event: &Option<Box<dyn Fn(MinimapEvent) -> M + '_>>, ev| {
            if let Some(f) = on_event {
                shell.publish(f(ev));
            }
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(p) = cursor.position_over(bounds) {
                    state.dragging = true;
                    let (u, v) = norm(p);
                    emit(
                        shell,
                        &self.on_event,
                        MinimapEvent {
                            u,
                            v,
                            button: MinimapButton::Left,
                            drag: false,
                            shift: state.modifiers.shift(),
                            ctrl: state.modifiers.control(),
                            alt: state.modifiers.alt(),
                        },
                    );
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.dragging => {
                let (u, v) = norm(*position);
                emit(
                    shell,
                    &self.on_event,
                    MinimapEvent {
                        u,
                        v,
                        button: MinimapButton::Left,
                        drag: true,
                        shift: state.modifiers.shift(),
                        ctrl: state.modifiers.control(),
                        alt: state.modifiers.alt(),
                    },
                );
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if let Some(p) = cursor.position_over(bounds) {
                    let (u, v) = norm(p);
                    emit(
                        shell,
                        &self.on_event,
                        MinimapEvent {
                            u,
                            v,
                            button: MinimapButton::Right,
                            drag: false,
                            shift: state.modifiers.shift(),
                            ctrl: state.modifiers.control(),
                            alt: state.modifiers.alt(),
                        },
                    );
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &R,
    ) -> mouse::Interaction {
        if self.on_event.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        renderer.fill_quad(renderer::Quad { bounds, ..renderer::Quad::default() }, Background::Color(Color::BLACK));
        let mut drew_gpu = false;
        if let Some((view, revision)) = &self.gpu_texture {
            if let Some(wgpu_renderer) = (renderer as &mut dyn Any).downcast_mut::<iced_wgpu::Renderer>() {
                use iced_wgpu::primitive::Renderer as _;
                wgpu_renderer.draw_primitive(bounds, GpuTexturePrimitive { view: view.clone(), revision: *revision });
                drew_gpu = true;
            }
        }
        if !drew_gpu {
            if let Some(handle) = &self.image {
                let picture = image::Image::new(handle.clone()).filter_method(image::FilterMethod::Nearest).snap(false);
                renderer.draw_image(picture, bounds, clip);
            }
        }
        if let Some(flare) = &self.flare {
            let [x, y, width, height] = flare.bounds;
            let rect = Rectangle {
                x: bounds.x + bounds.width * x,
                y: bounds.y + bounds.height * y,
                width: bounds.width * width,
                height: bounds.height * height,
            };
            // Keep the overlay separate from the cached texture. Off-map portions are clipped, never stretched.
            if let Some(visible) = rect.intersection(&clip) {
                renderer.with_layer(clip, |renderer| {
                    renderer.draw_image(image::Image::new(flare.image.clone()).snap(false), rect, visible);
                });
            }
        }
        if self.show_lines {
            // Draw camera lines in a new layer so iced_wgpu composites them ON TOP of the minimap image.
            renderer.with_layer(clip, |renderer| {
                for [nx0, ny0, nx1, ny1] in self.camera_lines {
                    let x0 = bounds.x + nx0 * bounds.width;
                    let y0 = bounds.y + ny0 * bounds.height;
                    let x1 = bounds.x + nx1 * bounds.width;
                    let y1 = bounds.y + ny1 * bounds.height;
                    draw_thin_line(renderer, x0, y0, x1, y1, Color::WHITE, clip);
                }
            });
        }
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'static> From<HudMinimap<'a, M>> for Element<'a, M, iced_core::Theme, R> {
    fn from(w: HudMinimap<'a, M>) -> Self {
        Element::new(w)
    }
}

// =====================================================================================================================
// HudStatusBar
// =====================================================================================================================

/// Toolkit-style status bar (HP / energy / progress) with optional left icon, top/bottom value labels,
/// proportional fill, and optional upgradeable backdrop.
pub struct HudStatusBar {
    fraction: f32,
    fill_color: Color,
    track_color: Color,
    border_color: Color,
    icon: Option<image::Handle>,
    show_backdrop: bool,
    text: String,
    value_top: String,
    value_bottom: String,
    font: iced_core::Font,
    text_size: f32,
    text_color: Color,
    width: Length,
    height: Length,
    exclude_rects: Vec<Rectangle>,
}

impl HudStatusBar {
    pub fn new(fraction: f32, fill_color: Color, track_color: Color, border_color: Color) -> Self {
        Self {
            fraction: fraction.clamp(0.0, 1.0),
            fill_color,
            track_color,
            border_color,
            icon: None,
            show_backdrop: true,
            text: String::new(),
            value_top: String::new(),
            value_bottom: String::new(),
            font: iced_core::Font::DEFAULT,
            text_size: 11.0,
            text_color: Color::WHITE,
            width: Length::Fill,
            height: Length::Fill,
            exclude_rects: Vec::new(),
        }
    }

    /// Excludes covering dialog rectangles from status-bar text draws (matching `UIForm::DrawClippedText`).
    pub fn clip_text_outside(mut self, rects: Vec<Rectangle>) -> Self {
        self.exclude_rects = rects;
        self
    }

    pub fn icon(mut self, icon: Option<image::Handle>) -> Self {
        self.icon = icon;
        self
    }

    pub fn show_backdrop(mut self, show: bool) -> Self {
        self.show_backdrop = show;
        self
    }

    /// Toolkit `EEUIFMGStatusBar` two-line right-aligned values (`value_top` above the bar, `value_bottom` below).
    pub fn values(
        mut self,
        value_top: impl Into<String>,
        value_bottom: impl Into<String>,
        font: iced_core::Font,
        size: f32,
        color: Color,
    ) -> Self {
        self.value_top = value_top.into();
        self.value_bottom = value_bottom.into();
        self.font = font;
        self.text_size = size;
        self.text_color = color;
        self
    }

    pub fn text(mut self, text: impl Into<String>, font: iced_core::Font, size: f32, color: Color) -> Self {
        self.text = text.into();
        self.font = font;
        self.text_size = size;
        self.text_color = color;
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for HudStatusBar {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.width, self.height, Size::ZERO))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };

        let toolkit_mode = self.icon.is_some() || !self.value_top.is_empty() || !self.value_bottom.is_empty();
        if toolkit_mode {
            // Match `EEUIFMGStatusBar` (`status_bar_calls.rs`): optional upgradeable backdrop, left square icon,
            // thin centered bar at `inset = height * 0.46`, top-right `value_top`, bottom-right `value_bottom`.
            if self.show_backdrop {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        border: Border { color: self.border_color, width: 1.0, radius: 0.0.into() },
                        ..renderer::Quad::default()
                    },
                    Background::Color(self.track_color),
                );
            }
            let border = 1.0;
            let icon_size = (bounds.width.min(bounds.height) - (border * 2.0 + 0.125)).max(1.0);
            if let Some(icon) = &self.icon {
                let icon_rect = Rectangle {
                    x: (bounds.x + border).round(),
                    y: (bounds.y + border).round(),
                    width: icon_size.round() + 1.0,
                    height: icon_size.round() + 1.0,
                };
                let picture = image::Image::new(icon.clone()).filter_method(image::FilterMethod::Linear).snap(false);
                renderer.draw_image(picture, icon_rect, clip);
            }
            let inset = bounds.height * 0.46;
            let bar_left = (bounds.x + icon_size).round();
            let bar_right = (bounds.x + bounds.width - (border + 2.0)).round();
            let bar_top = (bounds.y + inset).round();
            let bar_bottom = ((bounds.y + bounds.height - inset).round() + 1.0).max(bar_top + 2.0);
            let bar_w = (bar_right - bar_left).max(0.0);
            let bar_h = (bar_bottom - bar_top).max(2.0);
            if bar_w > 1.0 {
                let bar_rect = Rectangle { x: bar_left, y: bar_top, width: bar_w, height: bar_h };
                renderer.fill_quad(
                    renderer::Quad { bounds: bar_rect, ..renderer::Quad::default() },
                    Background::Color(Color::from_rgb8(116, 116, 116)),
                );
                let fill_w = (bar_w * self.fraction).round();
                if fill_w > 0.5 {
                    let fill_rect = Rectangle { x: bar_left, y: bar_top, width: fill_w, height: bar_h };
                    renderer.fill_quad(
                        renderer::Quad { bounds: fill_rect, ..renderer::Quad::default() },
                        Background::Color(self.fill_color),
                    );
                }
            }
            let text_right = bounds.x + bounds.width - border;
            let text_w = (bounds.width - border * 2.0).max(1.0);
            let pieces =
                if self.exclude_rects.is_empty() { vec![clip] } else { subtract_rects(clip, &self.exclude_rects) };
            if !self.value_top.is_empty() {
                let top_h = (bar_top - (bounds.y + border + 2.0)).max(self.text_size);
                for piece in &pieces {
                    let text_val = iced_core::Text {
                        content: self.value_top.clone(),
                        bounds: Size::new(text_w, top_h),
                        size: Pixels(self.text_size),
                        line_height: text::LineHeight::default(),
                        font: self.font,
                        align_x: text::Alignment::Right,
                        align_y: alignment::Vertical::Center,
                        shaping: text::Shaping::Advanced,
                        wrapping: text::Wrapping::None,
                    };
                    let pos = Point::new(text_right, bounds.y + border + 2.0 + top_h * 0.5);
                    if self.exclude_rects.is_empty() {
                        renderer.fill_text(text_val, pos, self.text_color, *piece);
                    } else {
                        renderer.with_layer(*piece, |r| r.fill_text(text_val, pos, self.text_color, clip));
                    }
                }
            }
            if !self.value_bottom.is_empty() {
                let bot_top = bar_bottom + 2.0;
                let bot_h = (bounds.y + bounds.height - border - bot_top).max(self.text_size);
                for piece in &pieces {
                    let text_val = iced_core::Text {
                        content: self.value_bottom.clone(),
                        bounds: Size::new(text_w, bot_h),
                        size: Pixels(self.text_size),
                        line_height: text::LineHeight::default(),
                        font: self.font,
                        align_x: text::Alignment::Right,
                        align_y: alignment::Vertical::Center,
                        shaping: text::Shaping::Advanced,
                        wrapping: text::Wrapping::None,
                    };
                    let pos = Point::new(text_right, bot_top + bot_h * 0.5);
                    if self.exclude_rects.is_empty() {
                        renderer.fill_text(text_val, pos, self.text_color, *piece);
                    } else {
                        renderer.with_layer(*piece, |r| r.fill_text(text_val, pos, self.text_color, clip));
                    }
                }
            }
            return;
        }

        if self.show_backdrop {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border { color: self.border_color, width: 1.0, radius: 0.0.into() },
                    ..renderer::Quad::default()
                },
                Background::Color(self.track_color),
            );
        }
        let inner_w = (bounds.width - 2.0).max(0.0) * self.fraction;
        let inner_h = (bounds.height - 2.0).max(0.0);
        if inner_w > 0.5 && inner_h > 0.5 {
            let fill_rect = Rectangle { x: bounds.x + 1.0, y: bounds.y + 1.0, width: inner_w, height: inner_h };
            renderer.fill_quad(
                renderer::Quad { bounds: fill_rect, ..renderer::Quad::default() },
                Background::Color(self.fill_color),
            );
        }
        if !self.text.is_empty() {
            let pieces =
                if self.exclude_rects.is_empty() { vec![clip] } else { subtract_rects(clip, &self.exclude_rects) };
            for piece in &pieces {
                let text_val = iced_core::Text {
                    content: self.text.clone(),
                    bounds: bounds.size(),
                    size: Pixels(self.text_size),
                    line_height: text::LineHeight::default(),
                    font: self.font,
                    align_x: text::Alignment::Center,
                    align_y: alignment::Vertical::Center,
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::None,
                };
                let pos = Point::new(bounds.center_x(), bounds.center_y());
                if self.exclude_rects.is_empty() {
                    renderer.fill_text(text_val, pos, self.text_color, *piece);
                } else {
                    renderer.with_layer(*piece, |r| r.fill_text(text_val, pos, self.text_color, clip));
                }
            }
        }
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<HudStatusBar> for Element<'a, M, iced_core::Theme, R> {
    fn from(w: HudStatusBar) -> Self {
        Element::new(w)
    }
}

// =====================================================================================================================
// PortraitProgressOverlay (`EEUICPortrait::DrawPolygons` training/research & improvement bars)
// =====================================================================================================================

/// Translucent training/research (green) and unit-improvement (yellow) progress bars drawn over the
/// selected unit/building portrait (`EEUICPortrait`), with a translucent red remainder.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PortraitProgressOverlay {
    /// Training / research progress (`0.0..=1.0`), rendered in translucent green + red remainder.
    pub training: Option<f32>,
    /// Unit-type improvement progress (`0.0..=1.0`), rendered in translucent yellow + red remainder.
    pub improvement: Option<f32>,
}

impl PortraitProgressOverlay {
    const TRAINING_COLOR: Color = Color::from_rgba(0.15, 1.0, 0.15, 0.5);
    const IMPROVEMENT_COLOR: Color = Color::from_rgba(1.0, 1.0, 0.15, 0.5);
    const REMAINDER_COLOR: Color = Color::from_rgba(1.0, 0.15, 0.15, 0.5);

    pub const fn new(training: Option<f32>, improvement: Option<f32>) -> Self {
        Self { training, improvement }
    }

    fn draw_bar<R: crate::UiRenderer>(renderer: &mut R, rect: Rectangle, frac: f32, fill: Color) {
        let f = frac.clamp(0.0, 1.0);
        let split_x = (rect.width * f).clamp(0.0, rect.width);
        if split_x > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle { x: rect.x, y: rect.y, width: split_x, height: rect.height },
                    ..renderer::Quad::default()
                },
                Background::Color(fill),
            );
        }
        let rem_w = (rect.width - split_x).max(0.0);
        if rem_w > 0.0 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle { x: rect.x + split_x, y: rect.y, width: rem_w, height: rect.height },
                    ..renderer::Quad::default()
                },
                Background::Color(Self::REMAINDER_COLOR),
            );
        }
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for PortraitProgressOverlay {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        let Some(clip) = bounds.intersection(viewport) else { return };
        // Draw in a dedicated layer so the translucent progress quads composite ON TOP OF the portrait image
        // (`iced_wgpu` draws same-layer quads before same-layer images).
        renderer.with_layer(clip, |renderer| match (self.training, self.improvement) {
            (Some(t), Some(i)) => {
                let half_h = bounds.height * 0.5;
                Self::draw_bar(
                    renderer,
                    Rectangle { x: bounds.x, y: bounds.y, width: bounds.width, height: half_h },
                    t,
                    Self::TRAINING_COLOR,
                );
                Self::draw_bar(
                    renderer,
                    Rectangle {
                        x: bounds.x,
                        y: bounds.y + half_h,
                        width: bounds.width,
                        height: bounds.height - half_h,
                    },
                    i,
                    Self::IMPROVEMENT_COLOR,
                );
            }
            (Some(t), None) => {
                Self::draw_bar(renderer, bounds, t, Self::TRAINING_COLOR);
            }
            (None, Some(i)) => {
                Self::draw_bar(renderer, bounds, i, Self::IMPROVEMENT_COLOR);
            }
            (None, None) => {}
        });
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<PortraitProgressOverlay> for Element<'a, M, iced_core::Theme, R> {
    fn from(w: PortraitProgressOverlay) -> Self {
        Element::new(w)
    }
}

// =====================================================================================================================
// HudUnitIconBar (selected-units strip, control 222 / EEUICUnitIconBar)
// =====================================================================================================================

/// One unit slot in [`HudUnitIconBar`].
#[derive(Clone, Debug)]
pub struct UnitIconSlot {
    pub icon: Option<image::Handle>,
    pub health: f32,
    pub marked: bool,
}

/// Click event emitted when a slot in [`HudUnitIconBar`] is clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitIconClick {
    pub slot: usize,
    pub right_button: bool,
    pub shift: bool,
    pub ctrl: bool,
}

#[derive(Default)]
struct HudUnitIconBarState {
    pressed_button: Option<mouse::Button>,
    modifiers: keyboard::Modifiers,
}

/// Selected-units icon strip (`EEUICUnitIconBar`, control 222): unit portrait icons with top HP bars and bevel frames.
pub struct HudUnitIconBar<'a, M> {
    slots: Vec<UnitIconSlot>,
    frame: Option<image::Handle>,
    icon_size: (f32, f32),
    spacing: f32,
    width: Length,
    height: Length,
    on_click: Option<Box<dyn Fn(UnitIconClick) -> M + 'a>>,
    on_shift_release: Option<Box<dyn Fn() -> M + 'a>>,
}

impl<'a, M> HudUnitIconBar<'a, M> {
    pub fn new(slots: Vec<UnitIconSlot>, frame: Option<image::Handle>, icon_size: (f32, f32), spacing: f32) -> Self {
        Self {
            slots,
            frame,
            icon_size,
            spacing: spacing.clamp(0.05, 1.0),
            width: Length::Fill,
            height: Length::Fill,
            on_click: None,
            on_shift_release: None,
        }
    }

    pub fn on_click(mut self, handler: impl Fn(UnitIconClick) -> M + 'a) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    pub fn on_shift_release(mut self, handler: impl Fn() -> M + 'a) -> Self {
        self.on_shift_release = Some(Box::new(handler));
        self
    }

    fn slot_at(&self, bounds: Rectangle, pos: Point) -> Option<usize> {
        if self.slots.is_empty() || bounds.width <= 0.0 || bounds.height <= 0.0 || !bounds.contains(pos) {
            return None;
        }
        let icon_h = if self.icon_size.1 > 1.0 { self.icon_size.1 } else { bounds.height };
        let icon_w = if self.icon_size.0 > 1.0 { self.icon_size.0 } else { icon_h };
        let step = icon_w * self.spacing + 1.0;
        if step <= 0.0 {
            return None;
        }
        let idx = ((pos.x - bounds.x) / step).floor() as isize;
        (idx >= 0 && (idx as usize) < self.slots.len()).then_some(idx as usize)
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for HudUnitIconBar<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<HudUnitIconBarState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(HudUnitIconBarState::default())
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.width, self.height, Size::ZERO))
    }

    fn operate(&mut self, _tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        let mut tag = ProbeTag { key: "hud_unit_icon_bar", label: String::new() };
        operation.custom(None, layout.bounds(), &mut tag);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<HudUnitIconBarState>();
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) = event {
            if state.modifiers.shift() && !mods.shift() {
                if let Some(release) = &self.on_shift_release {
                    shell.publish(release());
                }
            }
            state.modifiers = *mods;
        }
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(btn @ (mouse::Button::Left | mouse::Button::Right)))
                if self.on_click.is_some() && cursor.is_over(bounds) =>
            {
                state.pressed_button = Some(*btn);
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(btn @ (mouse::Button::Left | mouse::Button::Right)))
                if state.pressed_button == Some(*btn) =>
            {
                state.pressed_button = None;
                if let Some(pos) = cursor.position_over(bounds) {
                    if let Some(slot) = self.slot_at(bounds, pos) {
                        if let Some(on_click) = &self.on_click {
                            shell.publish(on_click(UnitIconClick {
                                slot,
                                right_button: *btn == mouse::Button::Right,
                                shift: state.modifiers.shift(),
                                ctrl: state.modifiers.control(),
                            }));
                        }
                    }
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &R,
    ) -> mouse::Interaction {
        if let Some(pos) = cursor.position_over(layout.bounds()) {
            if self.on_click.is_some() && self.slot_at(layout.bounds(), pos).is_some() {
                return mouse::Interaction::Pointer;
            }
        }
        mouse::Interaction::None
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        if self.slots.is_empty() || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        let icon_h = if self.icon_size.1 > 1.0 { self.icon_size.1 } else { bounds.height };
        let icon_w = if self.icon_size.0 > 1.0 { self.icon_size.0 } else { icon_h };
        let step = icon_w * self.spacing + 1.0;
        let draw_h = (bounds.height - 1.0).max(1.0);
        let offset = draw_h * 0.1;
        let black_h = (draw_h * 0.18 + offset).round();
        let bar_top = (bounds.y + draw_h * 0.09).ceil();
        let bar_bottom = (bounds.y + draw_h * 0.09 + offset).ceil().max(bar_top + 1.0);
        let bar_h = bar_bottom - bar_top;
        let icon_y = (bounds.y + black_h).round();
        let icon_draw_h = (icon_h - black_h + 1.0).max(1.0);
        let draw_w = icon_w + 1.0;

        // Pass 1: unit icons (`EEButtonObject` point-sampled, inclusive `+1.0` bitmap span).
        for (i, slot) in self.slots.iter().enumerate() {
            let x = (bounds.x + i as f32 * step).round();
            if x >= bounds.x + bounds.width {
                break;
            }
            if let Some(handle) = &slot.icon {
                let rect = Rectangle { x, y: icon_y, width: draw_w, height: icon_draw_h };
                let picture = image::Image::new(handle.clone()).filter_method(image::FilterMethod::Nearest).snap(false);
                renderer.draw_image(picture, rect, clip);
            }
        }

        // Pass 2: crisp pixel-snapped black/red/green HP bar strips on top of each icon.
        renderer.with_layer(clip, |renderer| {
            for (i, slot) in self.slots.iter().enumerate() {
                let x = (bounds.x + i as f32 * step).round();
                if x >= bounds.x + bounds.width {
                    break;
                }
                let hp = slot.health.clamp(0.0, 1.0);
                let black_rect = Rectangle { x, y: bounds.y, width: draw_w, height: black_h };
                renderer.fill_quad(
                    renderer::Quad { bounds: black_rect, ..renderer::Quad::default() },
                    Background::Color(Color::BLACK),
                );
                let bar_left = (x + icon_w * 0.1).round();
                let bar_right = (x + icon_w * 0.9).round() + 1.0;
                let bar_total = (bar_right - bar_left).max(0.0);
                let green_w = (bar_total * hp).round();
                let red_w = (bar_total - green_w).max(0.0);
                if red_w > 0.5 {
                    let red_rect = Rectangle { x: bar_left + green_w, y: bar_top, width: red_w, height: bar_h };
                    renderer.fill_quad(
                        renderer::Quad { bounds: red_rect, ..renderer::Quad::default() },
                        Background::Color(Color::from_rgb8(255, 0, 0)),
                    );
                }
                if green_w > 0.5 {
                    let green_rect = Rectangle { x: bar_left, y: bar_top, width: green_w, height: bar_h };
                    renderer.fill_quad(
                        renderer::Quad { bounds: green_rect, ..renderer::Quad::default() },
                        Background::Color(Color::from_rgb8(0, 255, 0)),
                    );
                }
            }
        });

        // Pass 3: bevel frame overlay + optional red selection outline.
        renderer.with_layer(clip, |renderer| {
            for (i, slot) in self.slots.iter().enumerate() {
                let x = (bounds.x + i as f32 * step).round();
                if x >= bounds.x + bounds.width {
                    break;
                }
                let frame_rect = Rectangle { x, y: bounds.y, width: draw_w, height: icon_h + 1.0 };
                if let Some(frame) = &self.frame {
                    let picture =
                        image::Image::new(frame.clone()).filter_method(image::FilterMethod::Linear).snap(false);
                    renderer.draw_image(picture, frame_rect, clip);
                }
                if slot.marked {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: frame_rect,
                            border: Border { color: Color::from_rgb8(255, 0, 0), width: 1.0, radius: 0.0.into() },
                            ..renderer::Quad::default()
                        },
                        Background::Color(Color::TRANSPARENT),
                    );
                }
            }
        });
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<HudUnitIconBar<'a, M>> for Element<'a, M, iced_core::Theme, R> {
    fn from(w: HudUnitIconBar<'a, M>) -> Self {
        Element::new(w)
    }
}

// =====================================================================================================================
// FixedCanvas
// =====================================================================================================================

/// Positions each child at an explicit [`Rectangle`] within the canvas without intermediate `Space`/`container`
/// wrappers that would occlude sibling widgets from mouse hit-testing in a `Stack`.
pub struct FixedCanvas<'a, M, R> {
    items: Vec<(Rectangle, Element<'a, M, iced_core::Theme, R>)>,
    /// Index where controls begin: items at `>= layer_split` are drawn in a fresh `renderer.with_layer` pass
    /// so `iced_wgpu` composites controls (text, buttons, minimap) ON TOP of any `LayeredQuad` backgrounds.
    layer_split: Option<usize>,
    width: Length,
    height: Length,
}

impl<'a, M, R: crate::UiRenderer> FixedCanvas<'a, M, R> {
    pub fn new(items: Vec<(Rectangle, Element<'a, M, iced_core::Theme, R>)>) -> Self {
        Self { items, layer_split: None, width: Length::Fill, height: Length::Fill }
    }

    pub fn with_layer_split(items: Vec<(Rectangle, Element<'a, M, iced_core::Theme, R>)>, split: usize) -> Self {
        Self { items, layer_split: Some(split), width: Length::Fill, height: Length::Fill }
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for FixedCanvas<'_, M, R> {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn children(&self) -> Vec<Tree> {
        self.items.iter().map(|(_, el)| Tree::new(el)).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let elements: Vec<&Element<'_, M, iced_core::Theme, R>> = self.items.iter().map(|(_, el)| el).collect();
        tree.diff_children(&elements);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        let total = limits.resolve(self.width, self.height, Size::ZERO);
        let mut nodes = Vec::with_capacity(self.items.len());
        for ((rect, el), child_tree) in self.items.iter_mut().zip(tree.children.iter_mut()) {
            let child_size = Size::new(rect.width.max(1.0), rect.height.max(1.0));
            let child_limits = layout::Limits::new(child_size, child_size);
            let mut node = el.as_widget_mut().layout(child_tree, renderer, &child_limits);
            node.move_to_mut(Point::new(rect.x, rect.y));
            nodes.push(node);
        }
        layout::Node::with_children(total, nodes)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, operation: &mut dyn Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.items.iter_mut().zip(&mut tree.children).zip(layout.children()).for_each(
                |(((_, child), state), child_layout)| {
                    child.as_widget_mut().operate(state, child_layout, renderer, operation);
                },
            );
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &R,
        clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        // Deliver events in reverse (topmost child first). Only mask the cursor if a higher child actually
        // captured the event, so overlapping decorative backgrounds never block buttons below or beside them.
        let mut child_cursor = cursor;
        for (((_, child), state), child_layout) in
            self.items.iter_mut().zip(&mut tree.children).zip(layout.children()).rev()
        {
            child.as_widget_mut().update(
                state,
                event,
                child_layout,
                child_cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
            if shell.is_event_captured() {
                child_cursor = mouse::Cursor::Unavailable;
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &R,
    ) -> mouse::Interaction {
        for (((_, child), state), child_layout) in self.items.iter().zip(&tree.children).zip(layout.children()).rev() {
            let interaction = child.as_widget().mouse_interaction(state, child_layout, cursor, viewport, renderer);
            if interaction != mouse::Interaction::None {
                return interaction;
            }
        }
        mouse::Interaction::None
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        theme: &iced_core::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let split = self.layer_split.unwrap_or(self.items.len()).min(self.items.len());
        let children: Vec<_> = self.items.iter().zip(&tree.children).zip(layout.children()).collect();
        for (((_, child), state), child_layout) in &children[..split] {
            child.as_widget().draw(state, renderer, theme, style, *child_layout, cursor, viewport);
        }
        if split < children.len() {
            let clip = layout.bounds().intersection(viewport).unwrap_or(*viewport);
            renderer.with_layer(clip, |renderer| {
                for (((_, child), state), child_layout) in &children[split..] {
                    child.as_widget().draw(state, renderer, theme, style, *child_layout, cursor, viewport);
                }
            });
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &R,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced_core::Theme, R>> {
        let overlays: Vec<_> = self
            .items
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
            .filter_map(|(((_, child), state), child_layout)| {
                child.as_widget_mut().overlay(state, child_layout, renderer, viewport, translation)
            })
            .collect();
        (!overlays.is_empty()).then(|| overlay::Group::with_children(overlays).overlay())
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<FixedCanvas<'a, M, R>> for Element<'a, M, iced_core::Theme, R> {
    fn from(w: FixedCanvas<'a, M, R>) -> Self {
        Element::new(w)
    }
}

// =====================================================================================================================
// LayeredQuad
// =====================================================================================================================

/// A solid or translucent rectangle drawn inside its own `renderer.with_layer` pass so `iced_wgpu`
/// composites it in exact z-order over any `draw_image` sprites drawn before it.
pub struct LayeredQuad {
    color: Color,
    width: Length,
    height: Length,
}

impl LayeredQuad {
    pub fn new(color: Color) -> Self {
        Self { color, width: Length::Fill, height: Length::Fill }
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for LayeredQuad {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.width, self.height, Size::ZERO))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        renderer.with_layer(clip, |renderer| {
            renderer.fill_quad(renderer::Quad { bounds, ..renderer::Quad::default() }, Background::Color(self.color));
        });
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<LayeredQuad> for Element<'a, M, iced_core::Theme, R> {
    fn from(w: LayeredQuad) -> Self {
        Element::new(w)
    }
}

// =====================================================================================================================
// DrawClippedText support: subtract_rects + ClippedLabel
// =====================================================================================================================

/// Splits `bounds` into non-overlapping rectangles outside every rectangle in `clips`
/// (matching `UIForm::DrawClippedText`).
pub fn subtract_rects(bounds: Rectangle, clips: &[Rectangle]) -> Vec<Rectangle> {
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return Vec::new();
    }
    let mut pieces = vec![bounds];
    for clip in clips {
        if clip.width <= 0.0 || clip.height <= 0.0 {
            continue;
        }
        let mut next = Vec::with_capacity(pieces.len());
        let cl = clip.x;
        let ct = clip.y;
        let cr = clip.x + clip.width;
        let cb = clip.y + clip.height;
        for r in pieces {
            let rl = r.x;
            let rt = r.y;
            let rr = r.x + r.width;
            let rb = r.y + r.height;
            if cr <= rl || cl >= rr || cb <= rt || ct >= rb {
                next.push(r);
                continue;
            }
            if ct > rt {
                next.push(Rectangle { x: rl, y: rt, width: rr - rl, height: ct - rt });
            }
            if cb < rb {
                next.push(Rectangle { x: rl, y: cb, width: rr - rl, height: rb - cb });
            }
            let mid_t = rt.max(ct);
            let mid_b = rb.min(cb);
            if mid_b > mid_t {
                if cl > rl {
                    next.push(Rectangle { x: rl, y: mid_t, width: cl - rl, height: mid_b - mid_t });
                }
                if cr < rr {
                    next.push(Rectangle { x: cr, y: mid_t, width: rr - cr, height: mid_b - mid_t });
                }
            }
        }
        pieces = next;
        if pieces.is_empty() {
            break;
        }
    }
    pieces
}

/// HUD text label that clips its text outside covering dialog rectangles (`UIForm::DrawClippedText`).
pub struct ClippedLabel {
    content: String,
    font: iced_core::Font,
    text_size: f32,
    text_color: Color,
    align_x: text::Alignment,
    pad_x: f32,
    background: Option<Color>,
    border_color: Color,
    border_width: f32,
    exclude_rects: Vec<Rectangle>,
}

impl ClippedLabel {
    pub fn new(
        content: impl Into<String>,
        font: iced_core::Font,
        text_size: f32,
        text_color: Color,
        align_x: text::Alignment,
        exclude_rects: Vec<Rectangle>,
    ) -> Self {
        Self {
            content: content.into(),
            font,
            text_size,
            text_color,
            align_x,
            pad_x: 0.0,
            background: None,
            border_color: Color::from_rgb8(120, 112, 92),
            border_width: 0.0,
            exclude_rects,
        }
    }

    pub fn pad_x(mut self, pad_x: f32) -> Self {
        self.pad_x = pad_x;
        self
    }

    pub fn background(mut self, background: Option<Color>) -> Self {
        self.background = background;
        self
    }

    pub fn border(mut self, color: Color, width: f32) -> Self {
        self.border_color = color;
        self.border_width = width;
        self
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for ClippedLabel {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        if self.background.is_some() || self.border_width > 0.0 {
            let border = Border { color: self.border_color, width: self.border_width, radius: 0.0.into() };
            renderer.fill_quad(
                renderer::Quad { bounds, border, ..renderer::Quad::default() },
                self.background.map(Background::Color).unwrap_or(Background::Color(Color::TRANSPARENT)),
            );
        }
        if self.content.is_empty() {
            return;
        }
        let pieces = subtract_rects(clip, &self.exclude_rects);
        if pieces.is_empty() {
            return;
        }
        let inner_w = (bounds.width - self.pad_x * 2.0).max(1.0);
        let tx = match self.align_x {
            text::Alignment::Left => bounds.x + self.pad_x,
            text::Alignment::Right => bounds.x + bounds.width - self.pad_x,
            _ => bounds.center_x(),
        };
        let pos = Point::new(tx, bounds.center_y());
        for piece in pieces {
            let text_val = iced_core::Text {
                content: self.content.clone(),
                bounds: Size::new(inner_w, bounds.height),
                size: Pixels(self.text_size),
                line_height: text::LineHeight::default(),
                font: self.font,
                align_x: self.align_x,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            };
            renderer.with_layer(piece, |r| r.fill_text(text_val, pos, self.text_color, clip));
        }
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<ClippedLabel> for Element<'a, M, iced_core::Theme, R> {
    fn from(w: ClippedLabel) -> Self {
        Element::new(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::Simulator;

    #[test]
    fn sprite_button_emits_left_right_and_shift_clicks() {
        let size = Size::new(100.0, 40.0);
        let center = Point::new(50.0, 20.0);

        let build = || -> Element<'static, ButtonClick, iced_core::Theme, iced_tiny_skia::Renderer> {
            SpriteButton::new("btn").on_click(|c| c).into()
        };

        // Right-click
        let mut sim = Simulator::with_size(iced_core::Settings::default(), size, build());
        sim.point_at(center);
        sim.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: center }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
        ]);
        let clicks: Vec<_> = sim.into_messages().collect();
        assert_eq!(clicks, vec![ButtonClick { right_button: true, ..Default::default() }]);

        // Shift + left-click
        let mut sim = Simulator::with_size(iced_core::Settings::default(), size, build());
        sim.point_at(center);
        sim.simulate([
            Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
            Event::Mouse(mouse::Event::CursorMoved { position: center }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        let clicks: Vec<_> = sim.into_messages().collect();
        assert_eq!(clicks, vec![ButtonClick { shift: true, ..Default::default() }]);

        let mut sim = Simulator::with_size(iced_core::Settings::default(), size, build());
        sim.point_at(center);
        for _ in 0..2 {
            sim.simulate([
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
        }
        let clicks: Vec<_> = sim.into_messages().collect();
        assert_eq!(clicks, vec![ButtonClick::default(), ButtonClick { double: true, ..Default::default() }]);
    }

    #[test]
    fn flare_is_drawn_over_the_minimap_and_clipped_at_its_edge() {
        use iced_core::{Font, Pixels, Theme};
        use iced_tiny_skia::Renderer;
        let blue = image::Handle::from_rgba(32, 32, [0u8, 0, 255, 255].repeat(32 * 32));
        let ping = MinimapFlare {
            image: image::Handle::from_rgba(16, 16, [255u8, 0, 0, 255].repeat(16 * 16)),
            bounds: [0.75, 0.25, 0.5, 0.5],
        };
        let view: Element<'_, (), Theme, Renderer> =
            HudMinimap::new(Some(blue), [[0.0; 4]; 4], false).width(32.0).flare(Some(ping)).into();
        let mut renderer = Renderer::new(Font::DEFAULT, Pixels(16.0));
        let size = Size::new(48.0, 32.0);
        let mut ui = iced_runtime::UserInterface::build(view, size, Default::default(), &mut renderer);
        ui.draw(&mut renderer, &Theme::Dark, &renderer::Style { text_color: Color::WHITE }, mouse::Cursor::Unavailable);
        let mut pixels = tiny_skia::Pixmap::new(48, 32).unwrap();
        let mut mask = tiny_skia::Mask::new(48, 32).unwrap();
        let viewport = iced_graphics::Viewport::with_physical_size(Size::new(48, 32), 1.0);
        renderer.draw(&mut pixels.as_mut(), &mut mask, &viewport, &[Rectangle::with_size(size)], Color::WHITE);
        let rgb = |x| {
            let p = pixels.pixel(x, 16).unwrap();
            // iced_tiny_skia stores BGRA in its native window back buffer.
            [p.blue(), p.green(), p.red()]
        };
        assert_eq!(rgb(21), [0, 0, 255]);
        assert_eq!(rgb(28), [255, 0, 0]);
        assert_eq!(rgb(36), [255, 255, 255]);
    }

    #[test]
    fn hud_minimap_emits_left_drag_and_right_events() {
        let size = Size::new(200.0, 100.0);
        let build = || -> Element<'static, MinimapEvent, iced_core::Theme, iced_tiny_skia::Renderer> {
            HudMinimap::new(None, [[0.0; 4]; 4], false).on_event(|e| e).into()
        };

        let p0 = Point::new(40.0, 50.0);
        let p1 = Point::new(160.0, 25.0);
        let mut sim = Simulator::with_size(iced_core::Settings::default(), size, build());
        sim.point_at(p0);
        sim.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: p0 }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::CursorMoved { position: p1 }),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        ]);
        let evs: Vec<_> = sim.into_messages().collect();
        assert_eq!(evs.len(), 3, "got {evs:?}");
        assert_eq!(evs[0].button, MinimapButton::Left);
        assert!(!evs[0].drag);
        assert!((evs[0].u - 0.2).abs() < 1e-4 && (evs[0].v - 0.5).abs() < 1e-4);
        assert_eq!(evs[1].button, MinimapButton::Left);
        assert!(evs[1].drag);
        assert!((evs[1].u - 0.8).abs() < 1e-4 && (evs[1].v - 0.25).abs() < 1e-4);
        assert_eq!(evs[2].button, MinimapButton::Right);
        assert!(!evs[2].drag);
    }

    #[test]
    fn hud_unit_icon_bar_emits_slot_button_and_modifiers() {
        let size = Size::new(200.0, 40.0);
        let slots = vec![
            UnitIconSlot { icon: None, health: 1.0, marked: false },
            UnitIconSlot { icon: None, health: 0.7, marked: false },
            UnitIconSlot { icon: None, health: 0.3, marked: true },
        ];
        let build = || -> Element<'static, UnitIconClick, iced_core::Theme, iced_tiny_skia::Renderer> {
            HudUnitIconBar::new(slots.clone(), None, (40.0, 40.0), 1.0).on_click(|c| c).into()
        };

        // Slot 2 starts at x = 2 * (40 * 1.0 + 1) = 82.
        let p = Point::new(100.0, 20.0);
        let mut sim = Simulator::with_size(iced_core::Settings::default(), size, build());
        sim.point_at(p);
        sim.simulate([
            Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
            Event::Mouse(mouse::Event::CursorMoved { position: p }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        let clicks: Vec<_> = sim.into_messages().collect();
        assert_eq!(clicks, vec![UnitIconClick { slot: 2, right_button: false, shift: true, ctrl: false }]);
    }

    #[test]
    fn subtract_rects_splits_around_covering_dialogs() {
        let base = Rectangle { x: 0.0, y: 560.0, width: 160.0, height: 20.0 };
        // Disjoint dialog leaves base untouched.
        let disjoint = Rectangle { x: 200.0, y: 50.0, width: 500.0, height: 400.0 };
        assert_eq!(subtract_rects(base, &[disjoint]), vec![base]);

        // Diplomacy dialog overlapping x >= 45 clips the right portion and preserves x = 0..45.
        let diplomacy = Rectangle { x: 45.0, y: 50.0, width: 936.0, height: 601.0 };
        assert_eq!(subtract_rects(base, &[diplomacy]), vec![Rectangle { x: 0.0, y: 560.0, width: 45.0, height: 20.0 }]);

        // Fully covered label (e.g. HP readout at x=88..170) yields no visible pieces.
        let hp_label = Rectangle { x: 88.0, y: 600.0, width: 82.0, height: 16.0 };
        assert!(subtract_rects(hp_label, &[diplomacy]).is_empty());
    }

    #[test]
    fn clipped_label_hides_text_inside_excluded_rect() {
        crate::load_test_fonts();
        let font = iced_core::Font::with_name("Liberation Sans");

        let (w, h) = (120u32, 32u32);
        let size = Size::new(w as f32, h as f32);
        let exclude = Rectangle { x: 40.0, y: 0.0, width: 80.0, height: 32.0 };
        let widget =
            ClippedLabel::new("Ancient Greece", font, 16.0, Color::WHITE, text::Alignment::Left, vec![exclude]);
        let mut renderer = iced_tiny_skia::Renderer::new(font, Pixels(16.0));
        let element: Element<'_, (), iced_core::Theme, iced_tiny_skia::Renderer> = widget.into();
        let cache = iced_runtime::user_interface::Cache::default();
        let mut ui = iced_runtime::UserInterface::build(element, size, cache, &mut renderer);
        let style = renderer::Style { text_color: Color::WHITE };
        ui.draw(&mut renderer, &iced_core::Theme::Dark, &style, mouse::Cursor::Unavailable);
        let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("pixmap");
        let mut mask = tiny_skia::Mask::new(w, h).expect("mask");
        let viewport = iced_graphics::Viewport::with_physical_size(Size::new(w, h), 1.0);
        renderer.draw(&mut pixmap.as_mut(), &mut mask, &viewport, &[Rectangle::with_size(size)], Color::TRANSPARENT);

        let left_ink = (0..40u32).any(|x| (0..h).any(|y| pixmap.pixel(x, y).unwrap().alpha() > 32));
        let right_xs: Vec<u32> = (40..w).filter(|&x| (0..h).any(|y| pixmap.pixel(x, y).unwrap().alpha() > 0)).collect();
        assert!(left_ink, "expected visible glyphs to the left of the excluded rect");
        assert!(right_xs.is_empty(), "expected zero ink inside the excluded dialog rect, got x={right_xs:?}");
    }

    #[test]
    fn sprite_button_text_shadow_draws_dark_offset_pixels() {
        crate::load_test_fonts();
        let font = iced_core::Font::with_name("Liberation Sans");
        let (w, h) = (96u32, 32u32);
        let size = Size::new(w as f32, h as f32);

        let render = |shadow: bool| {
            let widget: SpriteButton<'_, ()> = SpriteButton::new("btn")
                .backdrop(Some(Color::from_rgb8(180, 180, 180)))
                .label("123", font, 16.0, Color::WHITE)
                .text_shadow(shadow.then(|| crate::shadow_offset_logical(1.0)));
            let mut renderer = iced_tiny_skia::Renderer::new(font, Pixels(16.0));
            let element: Element<'_, (), iced_core::Theme, iced_tiny_skia::Renderer> = widget.into();
            let cache = iced_runtime::user_interface::Cache::default();
            let mut ui = iced_runtime::UserInterface::build(element, size, cache, &mut renderer);
            let style = renderer::Style { text_color: Color::WHITE };
            ui.draw(&mut renderer, &iced_core::Theme::Dark, &style, mouse::Cursor::Unavailable);
            let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("pixmap");
            let mut mask = tiny_skia::Mask::new(w, h).expect("mask");
            let viewport = iced_graphics::Viewport::with_physical_size(Size::new(w, h), 1.0);
            renderer.draw(
                &mut pixmap.as_mut(),
                &mut mask,
                &viewport,
                &[Rectangle::with_size(size)],
                Color::TRANSPARENT,
            );
            pixmap
        };

        let dark_pixels = |pm: &tiny_skia::Pixmap| -> usize {
            (0..w)
                .flat_map(|x| (0..h).map(move |y| (x, y)))
                .filter(|&(x, y)| {
                    let p = pm.pixel(x, y).unwrap();
                    p.red() < 80 && p.green() < 80 && p.blue() < 80
                })
                .count()
        };

        let plain = render(false);
        let shadowed = render(true);
        assert_eq!(dark_pixels(&plain), 0, "plain white label on light backdrop must have no dark shadow pixels");
        assert!(dark_pixels(&shadowed) > 0, "text_shadow(Some(..)) must draw dark drop-shadow pixels");
    }

    #[test]
    fn portrait_progress_overlay_renders_training_and_improvement_bars() {
        let (w, h) = (48u32, 48u32);
        let size = Size::new(w as f32, h as f32);
        let render = |overlay: PortraitProgressOverlay| {
            let mut renderer = iced_tiny_skia::Renderer::new(iced_core::Font::DEFAULT, Pixels(12.0));
            let element: Element<'_, (), iced_core::Theme, iced_tiny_skia::Renderer> = overlay.into();
            let cache = iced_runtime::user_interface::Cache::default();
            let mut ui = iced_runtime::UserInterface::build(element, size, cache, &mut renderer);
            let style = renderer::Style { text_color: Color::WHITE };
            ui.draw(&mut renderer, &iced_core::Theme::Dark, &style, mouse::Cursor::Unavailable);
            let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("pixmap");
            let mut mask = tiny_skia::Mask::new(w, h).expect("mask");
            let viewport = iced_graphics::Viewport::with_physical_size(Size::new(w, h), 1.0);
            renderer.draw(
                &mut pixmap.as_mut(),
                &mut mask,
                &viewport,
                &[Rectangle::with_size(size)],
                Color::TRANSPARENT,
            );
            pixmap
        };

        // `iced_tiny_skia` renders BGRA into `tiny_skia::Pixmap`, so `(p.blue(), p.green(), p.red(), p.alpha())` is RGBA.
        let rgba = |pm: &tiny_skia::Pixmap, x: u32, y: u32| {
            let p = pm.pixel(x, y).unwrap();
            (p.blue(), p.green(), p.red(), p.alpha())
        };

        // Idle: completely transparent.
        let idle = render(PortraitProgressOverlay::new(None, None));
        assert!(idle.pixels().iter().all(|p| p.alpha() == 0), "idle overlay must draw nothing");

        // Training only (50%): green on left half, red on right half.
        let training = render(PortraitProgressOverlay::new(Some(0.5), None));
        let (lr, lg, _lb, la) = rgba(&training, 10, 24);
        let (rr, rg, _rb, ra) = rgba(&training, 38, 24);
        assert!(la > 0 && lg > lr, "left half must be green, got rgba=({lr},{lg},{_lb},{la})");
        assert!(ra > 0 && rr > rg, "right half must be red, got rgba=({rr},{rg},{_rb},{ra})");

        // Both active (50% each): top-left green, bottom-left yellow, right halves red.
        let both = render(PortraitProgressOverlay::new(Some(0.5), Some(0.5)));
        let (tlr, tlg, _tlb, _) = rgba(&both, 10, 10);
        let (blr, blg, blb, _) = rgba(&both, 10, 38);
        let (trr, trg, _, _) = rgba(&both, 38, 10);
        let (brr, brg, _, _) = rgba(&both, 38, 38);
        assert!(tlg > tlr, "top-left must be green, got ({tlr},{tlg})");
        assert!(blr > 80 && blg > 80 && blb < 40, "bottom-left must be yellow, got ({blr},{blg},{blb})");
        assert!(trr > trg, "top-right must be red, got ({trr},{trg})");
        assert!(brr > brg, "bottom-right must be red, got ({brr},{brg})");
    }
}
