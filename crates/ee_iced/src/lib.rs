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
pub mod golden;
pub mod hud_widgets;
pub mod overlay;
pub mod placed_text;
pub mod probe;
pub mod skin;

pub use controls::{
    BevelRect, ComboSkin, FlatButton, FlatButtonSkin, PanelSkin, SkinnedCombo, SkinnedPanel, SkinnedSlider,
    SkinnedToggle, SliderSkin, ToggleSkin,
};
pub use editor::{
    filter_palette_items, flatten_visible_nodes, palette_categories, toggle_tree_node, EditorWidgetSkin, FlatTreeNode,
    PaletteItem, PaletteList, PropertyChange, PropertyGrid, PropertyRow, PropertyValue, TreeNode, TreeView,
};
pub use hud_widgets::{
    subtract_rects, ButtonClick, ClippedLabel, FixedCanvas, HudMinimap, HudStatusBar, HudUnitIconBar, LayeredQuad,
    MinimapButton, MinimapEvent, SpriteButton, TiledSprite, UnitIconClick, UnitIconSlot,
};
pub use overlay::{Backdrop, Layer, Overlay, Target};
pub use placed_text::{LineMetrics, PlacedGlyph, PlacedText};
pub use probe::{ProbeWrap, Probed};
pub use skin::{ButtonSkin, Rgba, SkinnedButton};
pub use wgpu;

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

/// Removes every face iced's text system took from the machine (it loads the system's fonts when it starts), keeping
/// the faces loaded from bytes ([`load_font`], [`load_font_owned`] and iced's own), and names the built-in Liberation
/// faces as the generic families. Text then shapes the same on every machine: the tests' goldens call it first.
pub fn forget_system_fonts() {
    use iced_graphics::text::cosmic_text::fontdb::Source;
    let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
    let db = fonts.raw().db_mut();
    let system: Vec<_> = db.faces().filter(|f| !matches!(f.source, Source::Binary(_))).map(|f| f.id).collect();
    for id in system {
        db.remove_face(id);
    }
    db.set_sans_serif_family("Liberation Sans");
    db.set_serif_family("Liberation Serif");
}

/// The faces in iced's text system: each one's first family name, and whether it was loaded from bytes (not taken
/// from the machine).
pub fn font_faces() -> Vec<(String, bool)> {
    use iced_graphics::text::cosmic_text::fontdb::Source;
    let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
    fonts
        .raw()
        .db()
        .faces()
        .map(|f| {
            let family = f.families.first().map(|(name, _)| name.clone()).unwrap_or_default();
            (family, matches!(f.source, Source::Binary(_)))
        })
        .collect()
}
