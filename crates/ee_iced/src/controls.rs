//! Reusable skinned UI controls for Empire Earth screens: framed panels ([`SkinnedPanel`]), checkboxes/radio
//! buttons/tabs ([`SkinnedToggle`]), framed buttons ([`FlatButton`]), sliders ([`SkinnedSlider`]), and
//! combo boxes ([`SkinnedCombo`]).
//!
//! All widgets are generic over [`crate::UiRenderer`] so they render on both `iced_wgpu` (the game) and
//! `iced_tiny_skia` (headless unit tests), and report [`ProbeTag`]s to the test fixture.

use iced_core::layout::{self, Layout};
use iced_core::overlay;
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::{Operation, Widget};
use iced_core::{
    alignment, image, keyboard, mouse, renderer, text, Background, Border, Color, Element, Event, Font, Length, Pixels,
    Point, Rectangle, Shell, Size, Vector,
};

use crate::placed_text::PlacedText;
use crate::probe::ProbeTag;
use crate::skin::Rgba;

// =====================================================================================================================
// SkinnedPanel (EEGenericBack)
// =====================================================================================================================

/// Corner and edge sprites cut from `EEGenericBack.png` (64 x 64).
#[derive(Clone, Debug)]
pub struct PanelSkin {
    pub edge_left: image::Handle,
    pub edge_right: image::Handle,
    pub edge_top: image::Handle,
    pub edge_bottom: image::Handle,
    /// Small 7x7 corners: `[top_left, bottom_left, bottom_right, top_right]`.
    pub small_corners: [image::Handle; 4],
    /// Large 28x38 ornate corners: `[top_left, bottom_left, bottom_right, top_right]`.
    pub large_corners: [image::Handle; 4],
}

impl PanelSkin {
    /// Cuts `EEGenericBack.png` (64 x 64, or 2x/4x upscaled multiples) into edges and corners matching `screens::frame`.
    pub fn cut(texture: &Rgba) -> PanelSkin {
        let s = if texture.width >= 64 && texture.width.is_multiple_of(64) { texture.width / 64 } else { 1 };
        // Cut `56..64` (8 texels wide, including the `x=56` transparent-white neighbor from the 64x64 `EEGenericBack`
        // texture) and clip to the 7-texel edge rect in `SkinnedPanel::draw`, so hardware linear filtering blends the
        // `x=57` border with `x=56` identically to the toolkit's full-texture draw at every scale.
        let edge_l = texture.cut(56 * s..64 * s, 0..64 * s);
        let edge_r = edge_l.flip_h();
        let edge_t = edge_l.rotate_ccw();
        let edge_b = edge_t.flip_v();

        let sc_tl = texture.cut(49 * s..56 * s, 0..7 * s);
        let sc_bl = sc_tl.flip_v();
        let sc_br = sc_bl.flip_h();
        let sc_tr = sc_tl.flip_h();

        let lc_tl = texture.cut(0..28 * s, 0..38 * s);
        let lc_bl = lc_tl.flip_v();
        let lc_br = lc_bl.flip_h();
        let lc_tr = lc_tl.flip_h();

        PanelSkin {
            edge_left: edge_l.handle(),
            edge_right: edge_r.handle(),
            edge_top: edge_t.handle(),
            edge_bottom: edge_b.handle(),
            small_corners: [sc_tl.handle(), sc_bl.handle(), sc_br.handle(), sc_tr.handle()],
            large_corners: [lc_tl.handle(), lc_bl.handle(), lc_br.handle(), lc_tr.handle()],
        }
    }
}

/// A framed translucent panel (`EEGenericBack`, `dbuiback.csv` type 101).
pub struct SkinnedPanel {
    skin: PanelSkin,
    fill: Color,
    ornate: bool,
    scale_x: f32,
    scale_y: f32,
    width: Length,
    height: Length,
    clip_bounds: Option<Rectangle>,
}

impl SkinnedPanel {
    pub fn new(skin: PanelSkin, opacity: f32, ornate: bool, scale_x: f32, scale_y: f32) -> Self {
        SkinnedPanel {
            skin,
            fill: Color::from_rgba(0.0, 0.0, 0.0, opacity),
            ornate,
            scale_x,
            scale_y,
            width: Length::Fill,
            height: Length::Fill,
            clip_bounds: None,
        }
    }

    /// Overrides the panel's interior fill colour (default is translucent black at `opacity`).
    pub fn with_fill(mut self, color: Color) -> Self {
        self.fill = color;
        self
    }

    /// Clips the panel fill, edges, and corners to `bounds` using the toolkit's `screens::frame` cropping rules
    /// (e.g. when a form's `EEGenericBack` extends past its `dbuiforms.csv` rectangle).
    pub fn clip_to(mut self, bounds: Rectangle) -> Self {
        self.clip_bounds = Some(bounds);
        self
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for SkinnedPanel {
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
        let raw = layout.bounds();
        let x0 = raw.x.round();
        let y0 = raw.y.round();
        let x1 = (raw.x + raw.width).round();
        let y1 = (raw.y + raw.height).round();
        let b = Rectangle { x: x0, y: y0, width: (x1 - x0).max(0.0), height: (y1 - y0).max(0.0) };
        let vis = match self.clip_bounds {
            Some(c) => match b.intersection(&c) {
                Some(v) => v,
                None => return,
            },
            None => b,
        };
        let Some(vis_vp) = vis.intersection(viewport) else { return };
        let (sx, sy) = (self.scale_x, self.scale_y);
        let ew = (7.0 * sx).max(1.0);
        let eh = (7.0 * sy).max(1.0);

        // Translucent dark interior matching `EEUIBGenericBackground::DrawBackground` (`frame.rs`)
        if self.fill.a > 0.0 {
            renderer.fill_quad(
                renderer::Quad { bounds: vis_vp, border: Border::default(), ..renderer::Quad::default() },
                Background::Color(self.fill),
            );
        }

        let mut draw_img_clipped = |handle: &image::Handle, rect: Rectangle, clip_rect: Rectangle| {
            if rect.width > 0.0 && rect.height > 0.0 {
                if let Some(clip) = clip_rect.intersection(&vis_vp) {
                    let picture =
                        image::Image::new(handle.clone()).filter_method(image::FilterMethod::Linear).snap(false);
                    renderer.with_layer(clip, |renderer| {
                        renderer.draw_image(picture, rect, clip);
                    });
                }
            }
        };

        // Four edges (8-texel sprites with the `x=56` neighbor extended 1 texel outside and clipped to the 7-texel bar).
        // When clipped by `vis`, right (`FRAME_FLIP_H`) and bottom (`FRAME_FLIP_V`) edges shift inward by the cropped
        // span to match `screens::frame::edge` (which computes UVs on the clipped destination before flipping).
        let tx = ew / 7.0;
        let ty = eh / 7.0;
        let inner_h = (b.height - 2.0 * eh).max(0.0);
        let inner_w = (b.width - 2.0 * ew).max(0.0);
        let left_bar = Rectangle { x: b.x, y: b.y + eh, width: ew, height: inner_h };
        draw_img_clipped(
            &self.skin.edge_left,
            Rectangle { x: b.x - tx, y: b.y + eh, width: ew + tx, height: inner_h },
            left_bar,
        );
        let right_bar = Rectangle { x: b.x + b.width - ew, y: b.y + eh, width: ew, height: inner_h };
        if let Some(rc) = right_bar.intersection(&vis) {
            let right_crop = ((b.x + b.width) - (rc.x + rc.width)).max(0.0);
            draw_img_clipped(
                &self.skin.edge_right,
                Rectangle { x: b.x + b.width - ew - right_crop, y: b.y + eh, width: ew + tx, height: inner_h },
                rc,
            );
        }
        let top_bar = Rectangle { x: b.x + ew, y: b.y, width: inner_w, height: eh };
        draw_img_clipped(
            &self.skin.edge_top,
            Rectangle { x: b.x + ew, y: b.y, width: inner_w, height: eh + ty },
            top_bar,
        );
        let bottom_bar = Rectangle { x: b.x + ew, y: b.y + b.height - eh, width: inner_w, height: eh };
        if let Some(bc) = bottom_bar.intersection(&vis) {
            let bottom_crop = ((b.y + b.height) - (bc.y + bc.height)).max(0.0);
            draw_img_clipped(
                &self.skin.edge_bottom,
                Rectangle { x: b.x + ew, y: b.y + b.height - eh - ty - bottom_crop, width: inner_w, height: eh + ty },
                bc,
            );
        }

        let mut draw_corner = |handle: &image::Handle, corner_rect: Rectangle, flip_h: bool, flip_v: bool| {
            if let Some(cc) = corner_rect.intersection(&vis) {
                let dx = if flip_h { ((corner_rect.x + corner_rect.width) - (cc.x + cc.width)).max(0.0) } else { 0.0 };
                let dy =
                    if flip_v { ((corner_rect.y + corner_rect.height) - (cc.y + cc.height)).max(0.0) } else { 0.0 };
                draw_img_clipped(
                    handle,
                    Rectangle {
                        x: corner_rect.x - dx,
                        y: corner_rect.y - dy,
                        width: corner_rect.width,
                        height: corner_rect.height,
                    },
                    cc,
                );
            }
        };

        // Four corners
        if self.ornate {
            let cw = (28.0 * sx).max(1.0);
            let ch = (38.0 * sy).max(1.0);
            draw_corner(&self.skin.large_corners[0], Rectangle { x: b.x, y: b.y, width: cw, height: ch }, false, false);
            draw_corner(
                &self.skin.large_corners[1],
                Rectangle { x: b.x, y: b.y + b.height - ch, width: cw, height: ch },
                false,
                true,
            );
            draw_corner(
                &self.skin.large_corners[2],
                Rectangle { x: b.x + b.width - cw, y: b.y + b.height - ch, width: cw, height: ch },
                true,
                true,
            );
            draw_corner(
                &self.skin.large_corners[3],
                Rectangle { x: b.x + b.width - cw, y: b.y, width: cw, height: ch },
                true,
                false,
            );
        } else {
            draw_corner(&self.skin.small_corners[0], Rectangle { x: b.x, y: b.y, width: ew, height: eh }, false, false);
            draw_corner(
                &self.skin.small_corners[1],
                Rectangle { x: b.x, y: b.y + b.height - eh, width: ew, height: eh },
                false,
                true,
            );
            draw_corner(
                &self.skin.small_corners[2],
                Rectangle { x: b.x + b.width - ew, y: b.y + b.height - eh, width: ew, height: eh },
                true,
                true,
            );
            draw_corner(
                &self.skin.small_corners[3],
                Rectangle { x: b.x + b.width - ew, y: b.y, width: ew, height: eh },
                true,
                false,
            );
        }
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<SkinnedPanel> for Element<'a, M, iced_core::Theme, R> {
    fn from(panel: SkinnedPanel) -> Self {
        Element::new(panel)
    }
}

// =====================================================================================================================
// SkinnedToggle (Checkbox, Radio Button, Radio Tab)
// =====================================================================================================================

/// Sprite and text look for a checkbox, radio button, or radio tab (`uicontrols.png`).
#[derive(Clone, Debug)]
pub struct ToggleSkin {
    pub checked: image::Handle,
    pub checked_pressed: image::Handle,
    pub unchecked: image::Handle,
    pub unchecked_pressed: image::Handle,
    pub font: Font,
    pub text_size: f32,
    pub text_color: Color,
    pub focus_color: Color,
    pub icon_size: f32,
    pub gap: f32,
}

#[derive(Default)]
struct ToggleState {
    pressed: bool,
    hovered: bool,
}

/// A checkbox, radio button, or radio tab with a skinned icon on the left and a label on the right.
pub struct SkinnedToggle<'a, M> {
    skin: ToggleSkin,
    key: &'static str,
    label: String,
    placed: Option<PlacedText>,
    checked: bool,
    on_press: Option<M>,
    on_hover: Option<Box<dyn Fn(bool) -> M + 'a>>,
}

impl<'a, M: Clone> SkinnedToggle<'a, M> {
    pub fn new(skin: ToggleSkin, key: &'static str, label: impl Into<String>, checked: bool) -> Self {
        SkinnedToggle { skin, key, label: label.into(), placed: None, checked, on_press: None, on_hover: None }
    }

    /// The label laid out by the caller (glyphs relative to the control's top left; the toolkit's check box and
    /// radio button label), drawn instead of the skin's text in the label's colour (the focus colour on hover).
    pub fn placed_label(mut self, placed: impl Into<Option<PlacedText>>) -> Self {
        self.placed = placed.into();
        self
    }

    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }

    pub fn on_hover(mut self, hover: impl Fn(bool) -> M + 'a) -> Self {
        self.on_hover = Some(Box::new(hover));
        self
    }
}

impl<M: Clone, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for SkinnedToggle<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<ToggleState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ToggleState::default())
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn operate(&mut self, _tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        let mut tag = ProbeTag { key: self.key, label: self.label.clone() };
        operation.custom(None, layout.bounds(), &mut tag);
        operation.text(None, layout.bounds(), &self.label);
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
        let state = tree.state.downcast_mut::<ToggleState>();
        let over = cursor.is_over(layout.bounds());
        if over != state.hovered {
            state.hovered = over;
            if let Some(hover) = &self.on_hover {
                shell.publish(hover(over));
            }
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over && self.on_press.is_some() => {
                state.pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed => {
                state.pressed = false;
                if over {
                    if let Some(msg) = &self.on_press {
                        shell.publish(msg.clone());
                    }
                }
                shell.capture_event();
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
        if self.on_press.is_some() && cursor.is_over(layout.bounds()) {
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
        let state = tree.state.downcast_ref::<ToggleState>();
        let b = layout.bounds();
        let pressed = state.pressed && state.hovered;
        let icon = match (self.checked, pressed) {
            (true, true) => &self.skin.checked_pressed,
            (true, false) => &self.skin.checked,
            (false, true) => &self.skin.unchecked_pressed,
            (false, false) => &self.skin.unchecked,
        };
        let icon_dim = self.skin.icon_size.min(b.height).round().max(1.0);
        let icon_rect = Rectangle {
            x: b.x.round(),
            y: (b.y + (b.height - icon_dim) * 0.5).floor(),
            width: icon_dim,
            height: icon_dim,
        };
        let picture = image::Image::new(icon.clone()).filter_method(image::FilterMethod::Linear).snap(false);
        renderer.draw_image(picture, icon_rect, *viewport);

        let hover = state.hovered && self.on_press.is_some();
        if let Some(placed) = &self.placed {
            let color = if hover { self.skin.focus_color } else { placed.color() };
            placed.draw_at(renderer, Point::new(b.x.round(), b.y.round()), color, *viewport);
        } else if !self.label.is_empty() {
            let color = if hover { self.skin.focus_color } else { self.skin.text_color };
            let text_x = icon_rect.x + icon_rect.width + self.skin.gap;
            let text_w = (b.x + b.width - text_x).max(0.0);
            text::Renderer::fill_text(
                renderer,
                text::Text {
                    content: self.label.clone(),
                    bounds: Size::new(text_w, b.height),
                    size: Pixels(self.skin.text_size),
                    line_height: text::LineHeight::default(),
                    font: self.skin.font,
                    align_x: text::Alignment::Left,
                    align_y: alignment::Vertical::Center,
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::None,
                },
                Point::new(text_x, b.center_y()),
                color,
                *viewport,
            );
        }
    }
}

impl<'a, M: Clone + 'a, R: crate::UiRenderer + 'a> From<SkinnedToggle<'a, M>> for Element<'a, M, iced_core::Theme, R> {
    fn from(toggle: SkinnedToggle<'a, M>) -> Self {
        Element::new(toggle)
    }
}

// =====================================================================================================================
// FlatButton (Framed dark translucent button: OK, Reset Defaults, Cancel, Test Sound Volume)
// =====================================================================================================================

/// Standard Empire Earth 3D bevel border colours (`UIControl::SetBorderColors` in `startup.rs`).
pub const DARK_BEVEL: Color = Color::from_rgb(0.34765625, 0.39453125, 0.390625);
pub const LIGHT_BEVEL: Color = Color::from_rgb(0.69140625, 0.76171875, 0.7578125);

/// Snaps a rectangle's four edges to whole pixels to prevent subpixel border bleed.
fn snap_rect(r: Rectangle) -> Rectangle {
    let x0 = r.x.round();
    let y0 = r.y.round();
    let x1 = (r.x + r.width).round();
    let y1 = (r.y + r.height).round();
    Rectangle { x: x0, y: y0, width: (x1 - x0).max(0.0), height: (y1 - y0).max(0.0) }
}

/// Draws a toolkit-style 3D bevelled border (`UIControl::DrawBorder`).
/// `raised`: top/left light and bottom/right dark; `!raised` (sunken): top/left dark and bottom/right light.
pub fn draw_bevel_border<R: crate::UiRenderer>(renderer: &mut R, bounds: Rectangle, thickness: f32, raised: bool) {
    let bounds = snap_rect(bounds);
    let t = thickness.round().max(1.0);
    let (tl, br) = if raised { (LIGHT_BEVEL, DARK_BEVEL) } else { (DARK_BEVEL, LIGHT_BEVEL) };
    let mut quad = |r: Rectangle, color: Color| {
        renderer.fill_quad(
            renderer::Quad { bounds: r, border: Border::default(), ..renderer::Quad::default() },
            Background::Color(color),
        );
    };
    // Top
    quad(Rectangle { x: bounds.x, y: bounds.y, width: bounds.width, height: t }, tl);
    // Left
    quad(Rectangle { x: bounds.x, y: bounds.y + t, width: t, height: (bounds.height - t).max(0.0) }, tl);
    // Bottom
    quad(Rectangle { x: bounds.x, y: bounds.y + bounds.height - t, width: bounds.width, height: t }, br);
    // Right
    quad(
        Rectangle {
            x: bounds.x + bounds.width - t,
            y: bounds.y + t,
            width: t,
            height: (bounds.height - 2.0 * t).max(0.0),
        },
        br,
    );
}

/// A solid/translucent rectangle framed with a toolkit-style 3D bevel border (`UIControl::DrawBorder`).
#[derive(Clone, Copy, Debug)]
pub struct BevelRect {
    background: Color,
    thickness: f32,
    raised: bool,
}

impl BevelRect {
    pub fn new(background: Color, thickness: f32, raised: bool) -> Self {
        BevelRect { background, thickness, raised }
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for BevelRect {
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
        _viewport: &Rectangle,
    ) {
        let b = snap_rect(layout.bounds());
        if self.background.a > 0.0 {
            renderer.fill_quad(
                renderer::Quad { bounds: b, border: Border::default(), ..renderer::Quad::default() },
                Background::Color(self.background),
            );
        }
        draw_bevel_border(renderer, b, self.thickness, self.raised);
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<BevelRect> for Element<'a, M, iced_core::Theme, R> {
    fn from(rect: BevelRect) -> Self {
        Element::new(rect)
    }
}

/// Look of a framed dark translucent button (`UIButton` without texture).
#[derive(Clone, Debug)]
pub struct FlatButtonSkin {
    pub background: Color,
    pub pressed_background: Color,
    pub border_color: Color,
    pub font: Font,
    pub text_size: f32,
    pub text_color: Color,
    pub focus_color: Color,
}

#[derive(Default)]
struct FlatButtonState {
    pressed: bool,
    hovered: bool,
}

/// A framed translucent button that reports a [`ProbeTag`].
pub struct FlatButton<'a, M> {
    skin: FlatButtonSkin,
    key: &'static str,
    label: String,
    placed: Option<PlacedText>,
    border_width: f32,
    focused: bool,
    on_press: Option<M>,
    on_hover: Option<Box<dyn Fn(bool) -> M + 'a>>,
}

impl<'a, M: Clone> FlatButton<'a, M> {
    pub fn new(skin: FlatButtonSkin, key: &'static str, label: impl Into<String>) -> Self {
        FlatButton {
            skin,
            key,
            label: label.into(),
            placed: None,
            border_width: 2.0,
            focused: false,
            on_press: None,
            on_hover: None,
        }
    }

    /// Sets the bevel border thickness in pixels (default 2.0; e.g. 1.0 for `EEUIFError` buttons).
    pub fn border_width(mut self, width: f32) -> Self {
        self.border_width = width;
        self
    }

    /// The label laid out by the caller (glyphs relative to the button's top left; the toolkit's button text), drawn
    /// instead of the skin's centred text (a pixel down and right while pressed, as the toolkit's).
    pub fn placed_label(mut self, placed: impl Into<Option<PlacedText>>) -> Self {
        self.placed = placed.into();
        self
    }

    /// Highlights the button with a keyboard focus ring (`mFocusedLine*`) and enables Enter/Space activation.
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }

    pub fn on_hover(mut self, hover: impl Fn(bool) -> M + 'a) -> Self {
        self.on_hover = Some(Box::new(hover));
        self
    }
}

impl<M: Clone, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for FlatButton<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<FlatButtonState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(FlatButtonState::default())
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn operate(&mut self, _tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        let mut tag = ProbeTag { key: self.key, label: self.label.clone() };
        operation.custom(None, layout.bounds(), &mut tag);
        operation.text(None, layout.bounds(), &self.label);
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
        let state = tree.state.downcast_mut::<FlatButtonState>();
        let over = cursor.is_over(layout.bounds());
        if over != state.hovered {
            state.hovered = over;
            if let Some(hover) = &self.on_hover {
                shell.publish(hover(over));
            }
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over && self.on_press.is_some() => {
                state.pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed => {
                state.pressed = false;
                if over {
                    if let Some(msg) = &self.on_press {
                        shell.publish(msg.clone());
                    }
                }
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Enter | keyboard::key::Named::Space),
                ..
            }) if self.focused => {
                if let Some(msg) = &self.on_press {
                    shell.publish(msg.clone());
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
        if self.on_press.is_some() && cursor.is_over(layout.bounds()) {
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
        let state = tree.state.downcast_ref::<FlatButtonState>();
        let b = snap_rect(layout.bounds());
        let pressed = state.pressed && state.hovered;
        let bg = if pressed { self.skin.pressed_background } else { self.skin.background };
        renderer.fill_quad(
            renderer::Quad { bounds: b, border: Border::default(), ..renderer::Quad::default() },
            Background::Color(bg),
        );
        if self.focused {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: b,
                    border: Border { color: self.skin.focus_color, width: 2.0, radius: 0.0.into() },
                    ..renderer::Quad::default()
                },
                Background::Color(Color::TRANSPARENT),
            );
        } else {
            draw_bevel_border(renderer, b, self.border_width, !pressed);
        }
        let color = if (state.hovered || self.focused) && self.on_press.is_some() {
            self.skin.focus_color
        } else {
            self.skin.text_color
        };
        let nudge = if pressed { 1.0 } else { 0.0 };
        if let Some(placed) = &self.placed {
            let color = if color == self.skin.text_color { placed.color() } else { color };
            placed.draw_at(renderer, Point::new(b.x + nudge, b.y + nudge), color, *viewport);
            return;
        }
        text::Renderer::fill_text(
            renderer,
            text::Text {
                content: self.label.clone(),
                bounds: b.size(),
                size: Pixels(self.skin.text_size),
                line_height: text::LineHeight::default(),
                font: self.skin.font,
                align_x: text::Alignment::Center,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            },
            Point::new(b.center_x(), b.center_y() + nudge),
            color,
            *viewport,
        );
    }
}

impl<'a, M: Clone + 'a, R: crate::UiRenderer + 'a> From<FlatButton<'a, M>> for Element<'a, M, iced_core::Theme, R> {
    fn from(button: FlatButton<'a, M>) -> Self {
        Element::new(button)
    }
}

// =====================================================================================================================
// SkinnedSlider (Track + orb thumb)
// =====================================================================================================================

/// Look of a skinned slider (`UISlider`).
#[derive(Clone, Debug)]
pub struct SliderSkin {
    pub thumb: image::Handle,
    pub track_background: Color,
    pub border_color: Color,
}

#[derive(Default)]
struct SliderState {
    dragging: bool,
    hovered: bool,
}

/// A slider with a dark framed track and orb thumb.
pub struct SkinnedSlider<'a, M> {
    vertical: bool,
    skin: SliderSkin,
    key: &'static str,
    min: i32,
    max: i32,
    value: i32,
    on_change: Box<dyn Fn(i32) -> M + 'a>,
    on_hover: Option<Box<dyn Fn(bool) -> M + 'a>>,
}

impl<'a, M> SkinnedSlider<'a, M> {
    pub fn new(
        skin: SliderSkin,
        key: &'static str,
        range: std::ops::RangeInclusive<i32>,
        value: i32,
        on_change: impl Fn(i32) -> M + 'a,
    ) -> Self {
        SkinnedSlider {
            vertical: false,
            skin,
            key,
            min: *range.start(),
            max: *range.end(),
            value,
            on_change: Box::new(on_change),
            on_hover: None,
        }
    }

    pub fn on_hover(mut self, hover: impl Fn(bool) -> M + 'a) -> Self {
        self.on_hover = Some(Box::new(hover));
        self
    }

    /// Run the track from top (minimum) to bottom (maximum).
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    fn value_at(&self, bounds: Rectangle, point: Point) -> i32 {
        let (start, length, position) =
            if self.vertical { (bounds.y, bounds.height, point.y) } else { (bounds.x, bounds.width, point.x) };
        let thumb = bounds.height.min(bounds.width);
        let travel = (length - thumb).max(1.0);
        let t = ((position - (start + thumb * 0.5)) / travel).clamp(0.0, 1.0);
        let span = (self.max - self.min) as f32;
        (self.min as f32 + t * span).round() as i32
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for SkinnedSlider<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SliderState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SliderState::default())
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn operate(&mut self, _tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        let mut tag = ProbeTag { key: self.key, label: self.value.to_string() };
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
        let state = tree.state.downcast_mut::<SliderState>();
        let b = layout.bounds();
        let over = cursor.is_over(b);
        if over != state.hovered {
            state.hovered = over;
            if let Some(hover) = &self.on_hover {
                shell.publish(hover(over));
            }
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => {
                state.dragging = true;
                if let Some(pos) = cursor.position() {
                    let v = self.value_at(b, pos);
                    if v != self.value {
                        shell.publish((self.on_change)(v));
                    }
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.dragging => {
                let v = self.value_at(b, *position);
                if v != self.value {
                    shell.publish((self.on_change)(v));
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &R,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<SliderState>();
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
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
        let b = snap_rect(layout.bounds());
        renderer.fill_quad(
            renderer::Quad { bounds: b, border: Border::default(), ..renderer::Quad::default() },
            Background::Color(self.skin.track_background),
        );
        draw_bevel_border(renderer, b, 2.0, false);
        let span = (self.max - self.min).max(1) as f32;
        let t = ((self.value - self.min) as f32 / span).clamp(0.0, 1.0);
        let (length, thickness) = if self.vertical { (b.height, b.width) } else { (b.width, b.height) };
        let thumb_dim = thickness.max(4.0).min(length).round();
        let along = t * (length - thumb_dim).max(0.0);
        let across = (thickness - thumb_dim) * 0.5;
        let (dx, dy) = if self.vertical { (across, along) } else { (along, across) };
        let thumb_rect =
            Rectangle { x: (b.x + dx).round(), y: (b.y + dy).round(), width: thumb_dim, height: thumb_dim };
        let picture = image::Image::new(self.skin.thumb.clone()).filter_method(image::FilterMethod::Linear).snap(false);
        renderer.draw_image(picture, thumb_rect, *viewport);
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<SkinnedSlider<'a, M>> for Element<'a, M, iced_core::Theme, R> {
    fn from(slider: SkinnedSlider<'a, M>) -> Self {
        Element::new(slider)
    }
}

// =====================================================================================================================
// SkinnedCombo (Combo box with down-arrow button and dropdown overlay)
// =====================================================================================================================

/// Look of a skinned combo box (`UIComboBox` with `uicontrols.png` down-arrow).
#[derive(Clone, Debug)]
pub struct ComboSkin {
    pub arrow: image::Handle,
    pub arrow_pressed: image::Handle,
    pub background: Color,
    pub menu_background: Color,
    pub hover_background: Color,
    pub border_color: Color,
    pub font: Font,
    pub text_size: f32,
    pub text_color: Color,
    pub focus_color: Color,
}

#[derive(Default)]
struct ComboState {
    open: bool,
    hovered: bool,
    hovered_item: Option<usize>,
}

/// A skinned combo box whose dropdown opens in an iced overlay above sibling layers.
pub struct SkinnedCombo<'a, M> {
    skin: ComboSkin,
    key: &'static str,
    options: Vec<String>,
    selected: usize,
    placed: Option<PlacedText>,
    on_select: Box<dyn Fn(usize) -> M + 'a>,
    on_hover: Option<Box<dyn Fn(bool) -> M + 'a>>,
}

impl<'a, M> SkinnedCombo<'a, M> {
    pub fn new(
        skin: ComboSkin,
        key: &'static str,
        options: Vec<String>,
        selected: usize,
        on_select: impl Fn(usize) -> M + 'a,
    ) -> Self {
        SkinnedCombo { skin, key, options, selected, placed: None, on_select: Box::new(on_select), on_hover: None }
    }

    /// The selected line laid out by the caller (glyphs relative to the combo box's top left; the toolkit's text
    /// box label), drawn instead of the skin's text.
    pub fn placed_label(mut self, placed: impl Into<Option<PlacedText>>) -> Self {
        self.placed = placed.into();
        self
    }

    pub fn on_hover(mut self, hover: impl Fn(bool) -> M + 'a) -> Self {
        self.on_hover = Some(Box::new(hover));
        self
    }

    fn current_label(&self) -> &str {
        self.options.get(self.selected).map(String::as_str).unwrap_or("")
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for SkinnedCombo<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<ComboState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ComboState::default())
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn operate(&mut self, _tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        let label = self.current_label().to_owned();
        let mut tag = ProbeTag { key: self.key, label: label.clone() };
        operation.custom(None, layout.bounds(), &mut tag);
        operation.text(None, layout.bounds(), &label);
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
        let state = tree.state.downcast_mut::<ComboState>();
        let over = cursor.is_over(layout.bounds());
        if over != state.hovered {
            state.hovered = over;
            if let Some(hover) = &self.on_hover {
                shell.publish(hover(over));
            }
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            if over {
                state.open = !state.open;
                state.hovered_item = Some(self.selected);
                shell.capture_event();
            }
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
        if cursor.is_over(layout.bounds()) {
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
        let state = tree.state.downcast_ref::<ComboState>();
        let b = snap_rect(layout.bounds());
        let arrow_dim = b.height.round().max(1.0);
        let box_w = (b.width - arrow_dim).max(0.0);

        // Text bar with sunken 2px bevel border (`UIControl::DrawBorder`)
        let bar = snap_rect(Rectangle { x: b.x, y: b.y, width: box_w, height: b.height });
        renderer.fill_quad(
            renderer::Quad { bounds: bar, border: Border::default(), ..renderer::Quad::default() },
            Background::Color(self.skin.background),
        );
        draw_bevel_border(renderer, bar, 2.0, false);

        let text_color = if state.hovered { self.skin.focus_color } else { self.skin.text_color };
        let pad_x = 4.0;
        if let Some(placed) = &self.placed {
            let color = if state.hovered { self.skin.focus_color } else { placed.color() };
            placed.draw_at(renderer, b.position(), color, *viewport);
        } else {
            text::Renderer::fill_text(
                renderer,
                text::Text {
                    content: self.current_label().to_owned(),
                    bounds: Size::new((box_w - pad_x * 2.0).max(0.0), b.height),
                    size: Pixels(self.skin.text_size),
                    line_height: text::LineHeight::default(),
                    font: self.skin.font,
                    align_x: text::Alignment::Left,
                    align_y: alignment::Vertical::Center,
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::None,
                },
                Point::new(b.x + pad_x, b.center_y()),
                text_color,
                *viewport,
            );
        }

        // Down arrow sprite on the right
        let arrow_rect = Rectangle { x: (b.x + box_w).round(), y: b.y.round(), width: arrow_dim, height: arrow_dim };
        let handle = if state.open { &self.skin.arrow_pressed } else { &self.skin.arrow };
        let picture = image::Image::new(handle.clone()).filter_method(image::FilterMethod::Linear).snap(false);
        renderer.draw_image(picture, arrow_rect, *viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &R,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced_core::Theme, R>> {
        let state = tree.state.downcast_mut::<ComboState>();
        if !state.open || self.options.is_empty() {
            return None;
        }
        let b = layout.bounds();
        let item_height = b.height.max(16.0);
        let list_height = item_height * self.options.len() as f32;
        let x = b.x + translation.x;
        let below = b.y + b.height + translation.y;
        let y = if below + list_height <= viewport.y + viewport.height {
            below
        } else {
            (b.y + translation.y - list_height).max(viewport.y)
        };
        let bounds = Rectangle { x, y, width: b.width, height: list_height };
        Some(overlay::Element::new(Box::new(ComboOverlay {
            state,
            skin: &self.skin,
            options: &self.options,
            selected: self.selected,
            on_select: &self.on_select,
            bounds,
            item_height,
        })))
    }
}

struct ComboOverlay<'a, M> {
    state: &'a mut ComboState,
    skin: &'a ComboSkin,
    options: &'a [String],
    selected: usize,
    on_select: &'a dyn Fn(usize) -> M,
    bounds: Rectangle,
    item_height: f32,
}

impl<M, R: crate::UiRenderer> overlay::Overlay<M, iced_core::Theme, R> for ComboOverlay<'_, M> {
    fn layout(&mut self, _renderer: &R, _bounds: Size) -> layout::Node {
        layout::Node::new(self.bounds.size()).move_to(self.bounds.position())
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, M>,
    ) {
        let b = layout.bounds();
        if let Some(pos) = cursor.position_in(b) {
            let idx = ((pos.y / self.item_height) as usize).min(self.options.len().saturating_sub(1));
            self.state.hovered_item = Some(idx);
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            if let Some(pos) = cursor.position_in(b) {
                let idx = ((pos.y / self.item_height) as usize).min(self.options.len().saturating_sub(1));
                self.state.open = false;
                if idx != self.selected {
                    shell.publish((self.on_select)(idx));
                }
                shell.capture_event();
            } else {
                self.state.open = false;
            }
        }
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &R) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn draw(
        &self,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let b = layout.bounds();
        renderer.fill_quad(
            renderer::Quad {
                bounds: b,
                border: Border { color: self.skin.border_color, width: 1.0, radius: 0.0.into() },
                ..renderer::Quad::default()
            },
            Background::Color(self.skin.menu_background),
        );
        let pad_x = 4.0;
        for (i, option) in self.options.iter().enumerate() {
            let row = Rectangle {
                x: b.x + 1.0,
                y: b.y + i as f32 * self.item_height,
                width: (b.width - 2.0).max(0.0),
                height: self.item_height,
            };
            let is_hl = self.state.hovered_item == Some(i) || i == self.selected;
            if is_hl {
                renderer.fill_quad(
                    renderer::Quad { bounds: row, border: Border::default(), ..renderer::Quad::default() },
                    Background::Color(self.skin.hover_background),
                );
            }
            text::Renderer::fill_text(
                renderer,
                text::Text {
                    content: option.clone(),
                    bounds: Size::new((row.width - pad_x * 2.0).max(0.0), row.height),
                    size: Pixels(self.skin.text_size),
                    line_height: text::LineHeight::default(),
                    font: self.skin.font,
                    align_x: text::Alignment::Left,
                    align_y: alignment::Vertical::Center,
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::None,
                },
                Point::new(row.x + pad_x, row.center_y()),
                if is_hl { self.skin.focus_color } else { self.skin.text_color },
                b,
            );
        }
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<SkinnedCombo<'a, M>> for Element<'a, M, iced_core::Theme, R> {
    fn from(combo: SkinnedCombo<'a, M>) -> Self {
        Element::new(combo)
    }
}

#[cfg(test)]
#[path = "controls_tests.rs"]
mod widget_tests;
