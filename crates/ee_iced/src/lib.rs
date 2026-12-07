//! The iced UI shell (docs/progress/iced-migration-plan.md, MODERNIZATION_PLAN E3).
//!
//! iced draws into the game's back buffer on the game's own wgpu device (GX's `draw_overlay`), after the game's
//! frame and before its software pointer, so the pointer stays on top and the fixture's frame captures show the UI.
//! No winit: the game keeps SDL3, and [`events`] turns its platform events into iced's.
//!
//! - [`Overlay`]: one screen's runtime: the iced renderer (made on the first frame, made again when the device
//!   changes), the widget tree's cache, the events queued since the last frame; [`Overlay::frame`] lays the screen
//!   out, hands it the events, draws it and returns its messages.
//! - [`skin`]: the game's skinned widgets (a three-slice button over the db's button textures) and [`Rgba`] cuts.
//! - [`probe`]: what the test fixture lists of a screen (each probed widget's key, bounds and label).
//!
//! Screens (their state, view and messages) live in `ee_game`; this crate knows nothing of the game.

pub mod controls;
pub mod editor;
pub mod events;
pub mod overlay;
pub mod probe;
pub mod skin;

pub use controls::{
    ComboSkin, FlatButton, FlatButtonSkin, PanelSkin, SkinnedCombo, SkinnedPanel, SkinnedSlider, SkinnedToggle,
    SliderSkin, ToggleSkin,
};
pub use editor::{
    filter_palette_items, flatten_visible_nodes, palette_categories, toggle_tree_node, EditorWidgetSkin, FlatTreeNode,
    PaletteItem, PaletteList, PropertyChange, PropertyGrid, PropertyRow, PropertyValue, TreeNode, TreeView,
};
pub use overlay::{Overlay, Target};
pub use probe::{ProbeWrap, Probed};
pub use skin::{ButtonSkin, Rgba, SkinnedButton};

/// The renderer the game draws with (the tests draw the same widgets with `iced_tiny_skia`'s).
pub type Renderer = iced_wgpu::Renderer;
/// A screen's element (`R`: the game's renderer unless a test says otherwise).
pub type Element<'a, M, R = Renderer> = iced_core::Element<'a, M, iced_core::Theme, R>;

/// What the game's widgets and screens need of a renderer: pictures and text in the core's types. Both iced_wgpu's
/// renderer (the game) and iced_tiny_skia's (the tests: the CPU, the same pixels on every machine) are.
pub trait UiRenderer:
    iced_core::Renderer
    + iced_core::image::Renderer<Handle = iced_core::image::Handle>
    + iced_core::text::Renderer<Font = iced_core::Font>
{
}

impl<R> UiRenderer for R where
    R: iced_core::Renderer
        + iced_core::image::Renderer<Handle = iced_core::image::Handle>
        + iced_core::text::Renderer<Font = iced_core::Font>
{
}

/// Loads a font face (TrueType bytes that live as long as the program) into iced's text system.
pub fn load_font(bytes: &'static [u8]) {
    if bytes.is_empty() {
        return;
    }
    let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
    fonts.load_font(std::borrow::Cow::Borrowed(bytes));
}

/// Loads owned font face bytes (e.g. a CJK fallback font read from disk) into iced's text system.
/// Returns `true` when non-empty bytes were registered.
pub fn load_font_owned(bytes: Vec<u8>) -> bool {
    if bytes.is_empty() {
        return false;
    }
    let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
    fonts.load_font(std::borrow::Cow::Owned(bytes));
    true
}
