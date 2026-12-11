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
pub mod font_audit;
pub mod golden;
pub mod hud_widgets;
pub mod overlay;
pub mod placed_text;
pub mod probe;
pub mod shortcuts;
pub mod skin;

pub use controls::{
    BevelRect, ComboSkin, FlatButton, FlatButtonSkin, PanelSkin, SkinnedCombo, SkinnedPanel, SkinnedSlider,
    SkinnedToggle, SliderSkin, ToggleSkin,
};
pub use editor::{
    filter_palette_items, flatten_visible_nodes, palette_categories, toggle_tree_node, EditorWidgetSkin, FlatTreeNode,
    PaletteItem, PaletteList, PropertyChange, PropertyGrid, PropertyRow, PropertyValue, TreeNode, TreeView,
};
pub use font_audit::{
    audit_rendered_fonts, audit_rendered_fonts_with_count, audit_rendered_fonts_with_host_fonts, FontAuditRenderer,
};
pub use hud_widgets::{
    subtract_rects, ButtonClick, ClippedLabel, FixedCanvas, HudMinimap, HudStatusBar, HudUnitIconBar, LayeredQuad,
    MinimapButton, MinimapEvent, PortraitProgressOverlay, SpriteButton, TiledSprite, UnitIconClick, UnitIconSlot,
};
pub use overlay::{Backdrop, Layer, Overlay, Target};
pub use placed_text::{LineMetrics, MonoBitmap, PlacedGlyph, PlacedText};
pub use probe::{ProbeWrap, Probed};
pub use shortcuts::KeyShortcuts;
pub use skin::{ButtonSkin, Rgba, SkinnedButton};
pub use wgpu;

/// The toolkit's drop-shadow offset in logical pixels on a target drawn at `render_scale` physical pixels per
/// logical one ([`Target::scale`]; `draw2d.rs`: `round(scale).max(1)` physical pixels down-right, divided by the
/// scale; a scale below 1 counts as 1).
pub fn shadow_offset_logical(render_scale: f32) -> f32 {
    let s = if render_scale > 1.0 { render_scale } else { 1.0 };
    s.round().max(1.0) / s
}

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

/// A host fallback font file loaded into iced's text system (e.g. a CJK fallback font on disk).
/// Returned directly to the caller (no process-global registry) so built-in font audits can distinguish host files
/// from compiled-in faces even though `cosmic-text` stores both as `fontdb::Source::Binary`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostFallbackFont {
    pub path: String,
    pub families: Vec<String>,
    face_ids: Vec<iced_graphics::text::cosmic_text::fontdb::ID>,
}

impl HostFallbackFont {
    /// Number of font faces registered from this host file.
    pub fn face_count(&self) -> usize {
        self.face_ids.len()
    }
}

/// Loads a font face (TrueType bytes that live as long as the program) into iced's text system.
pub fn load_font(bytes: &'static [u8]) {
    if bytes.is_empty() {
        return;
    }
    let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
    fonts.load_font(std::borrow::Cow::Borrowed(bytes));
}

/// Loads a host fallback font file from disk (e.g. a CJK fallback font) into iced's text system and returns a
/// [`HostFallbackFont`] handle containing its registered face IDs and family names so the caller owns the tracking
/// state without any process-global registry. Returns `None` when no face was registered.
pub fn load_host_fallback_font(path: impl Into<String>, bytes: Vec<u8>) -> Option<HostFallbackFont> {
    if bytes.is_empty() {
        return None;
    }
    let path = path.into();
    let (face_ids, families) = {
        let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
        let before: std::collections::HashSet<_> = fonts.raw().db().faces().map(|f| f.id).collect();
        fonts.load_font(std::borrow::Cow::Owned(bytes));
        let mut new_ids = Vec::new();
        let mut families = Vec::new();
        for f in fonts.raw().db().faces() {
            if !before.contains(&f.id) {
                new_ids.push(f.id);
                if let Some((name, _)) = f.families.first() {
                    if !families.contains(name) {
                        families.push(name.clone());
                    }
                }
            }
        }
        (new_ids, families)
    };
    if face_ids.is_empty() {
        return None;
    }
    Some(HostFallbackFont { path, families, face_ids })
}

/// Loads owned font face bytes (e.g. a CJK fallback font read from disk) into iced's text system and returns its
/// [`HostFallbackFont`] handle when at least one face was registered.
pub fn load_font_owned(bytes: Vec<u8>) -> Option<HostFallbackFont> {
    load_host_fallback_font("<owned>", bytes)
}

/// Removes the given caller-owned [`HostFallbackFont`] faces from iced's text system.
pub fn forget_host_fallback_fonts(host_fonts: &[HostFallbackFont]) {
    if host_fonts.is_empty() {
        return;
    }
    let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
    let db = fonts.raw().db_mut();
    for entry in host_fonts {
        for &id in &entry.face_ids {
            db.remove_face(id);
        }
    }
}

/// Removes every system-discovered face iced's text system took from the machine, keeping only compiled-in faces
/// ([`load_font`] and iced's own), and names the built-in Liberation faces as the generic families. Text then shapes
/// the same on every machine in both game runs and tests.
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
    db.set_monospace_family("Liberation Sans");
    db.set_cursive_family("Liberation Sans");
    db.set_fantasy_family("Liberation Serif");
}

/// The faces in iced's text system: each one's first family name, and whether it is a compiled-in face (neither
/// discovered from the host nor present in `host_fonts`).
pub fn font_faces_excluding(host_fonts: &[HostFallbackFont]) -> Vec<(String, bool)> {
    use iced_graphics::text::cosmic_text::fontdb::Source;
    let host_ids: std::collections::HashSet<_> = host_fonts.iter().flat_map(|h| h.face_ids.iter().copied()).collect();
    let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
    fonts
        .raw()
        .db()
        .faces()
        .map(|f| {
            let family = f.families.first().map(|(name, _)| name.clone()).unwrap_or_default();
            let is_builtin = matches!(f.source, Source::Binary(_)) && !host_ids.contains(&f.id);
            (family, is_builtin)
        })
        .collect()
}

/// The family of the first loaded face (in iced's text system) that has a glyph for `ch`: the face text shaping
/// falls back to for it; `None` when no loaded face covers it (it would draw as a box).
pub fn face_covering(ch: char) -> Option<String> {
    let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
    let raw = fonts.raw();
    let faces: Vec<_> =
        raw.db().faces().map(|f| (f.id, f.weight, f.families.first().map(|(n, _)| n.clone()))).collect();
    faces.into_iter().find_map(|(id, weight, family)| {
        let font = raw.get_font(id, weight)?;
        (font.as_swash().charmap().map(ch) != 0).then(|| family.unwrap_or_default())
    })
}

/// The faces in iced's text system: each one's first family name, and whether it is a compiled-in binary face.
pub fn font_faces() -> Vec<(String, bool)> {
    font_faces_excluding(&[])
}

/// Resolves `font` against iced's loaded font database and returns the matched face's primary family name, or `None`
/// when no loaded face matches (for example, an unknown family name).
pub fn resolve_font_family(font: iced_core::Font) -> Option<String> {
    use iced_core::font::{Family, Stretch, Style, Weight};
    use iced_graphics::text::cosmic_text::fontdb::{
        Family as DbFamily, Query, Stretch as DbStretch, Style as DbStyle, Weight as DbWeight,
    };

    let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
    let db = fonts.raw().db();
    let db_family = match font.family {
        Family::Name(name) => DbFamily::Name(name),
        Family::Serif => DbFamily::Serif,
        Family::SansSerif => DbFamily::SansSerif,
        Family::Cursive => DbFamily::Cursive,
        Family::Fantasy => DbFamily::Fantasy,
        Family::Monospace => DbFamily::Monospace,
    };
    let db_weight = match font.weight {
        Weight::Thin => DbWeight::THIN,
        Weight::ExtraLight => DbWeight::EXTRA_LIGHT,
        Weight::Light => DbWeight::LIGHT,
        Weight::Normal => DbWeight::NORMAL,
        Weight::Medium => DbWeight::MEDIUM,
        Weight::Semibold => DbWeight::SEMIBOLD,
        Weight::Bold => DbWeight::BOLD,
        Weight::ExtraBold => DbWeight::EXTRA_BOLD,
        Weight::Black => DbWeight::BLACK,
    };
    let db_stretch = match font.stretch {
        Stretch::UltraCondensed => DbStretch::UltraCondensed,
        Stretch::ExtraCondensed => DbStretch::ExtraCondensed,
        Stretch::Condensed => DbStretch::Condensed,
        Stretch::SemiCondensed => DbStretch::SemiCondensed,
        Stretch::Normal => DbStretch::Normal,
        Stretch::SemiExpanded => DbStretch::SemiExpanded,
        Stretch::Expanded => DbStretch::Expanded,
        Stretch::ExtraExpanded => DbStretch::ExtraExpanded,
        Stretch::UltraExpanded => DbStretch::UltraExpanded,
    };
    let db_style = match font.style {
        Style::Normal => DbStyle::Normal,
        Style::Italic => DbStyle::Italic,
        Style::Oblique => DbStyle::Oblique,
    };
    let id = db.query(&Query { families: &[db_family], weight: db_weight, stretch: db_stretch, style: db_style })?;
    let face = db.face(id)?;
    Some(face.families.first().map(|(name, _)| name.clone()).unwrap_or_default())
}

/// Verifies that no host/system fonts (nor any faces in `host_fonts`) remain in iced's font database and that `font`
/// resolves to a loaded built-in face, returning its resolved family name.
pub fn check_builtin_font_excluding(font: iced_core::Font, host_fonts: &[HostFallbackFont]) -> Result<String, String> {
    let host: Vec<String> = font_faces_excluding(host_fonts)
        .into_iter()
        .filter_map(|(family, from_bytes)| (!from_bytes).then_some(family))
        .collect();
    if !host.is_empty() {
        return Err(format!("system/host fonts still loaded in fontdb: {host:?}"));
    }
    resolve_font_family(font).ok_or_else(|| format!("font {font:?} did not resolve to any loaded built-in face"))
}

/// Verifies that no faces but the compiled-in ones and the caller's `host_fonts` (a translation's CJK fallback font)
/// are loaded, and that `font` resolves to a loaded face, returning its family name.
pub fn check_font_with_host_fonts(font: iced_core::Font, host_fonts: &[HostFallbackFont]) -> Result<String, String> {
    let host_ids: std::collections::HashSet<_> = host_fonts.iter().flat_map(|h| h.face_ids.iter().copied()).collect();
    let stray: Vec<String> = {
        use iced_graphics::text::cosmic_text::fontdb::Source;
        let mut fonts = iced_graphics::text::font_system().write().unwrap_or_else(|e| e.into_inner());
        fonts
            .raw()
            .db()
            .faces()
            .filter(|f| !matches!(f.source, Source::Binary(_)) && !host_ids.contains(&f.id))
            .map(|f| f.families.first().map(|(n, _)| n.clone()).unwrap_or_default())
            .collect()
    };
    if !stray.is_empty() {
        return Err(format!("system fonts still loaded in fontdb: {stray:?}"));
    }
    resolve_font_family(font).ok_or_else(|| format!("font {font:?} did not resolve to any loaded face"))
}

/// Verifies that no host/system fonts remain in iced's font database and that `font` resolves to a loaded built-in
/// face, returning its resolved family name. Returns `Err` if any system font is present or if `font` names an
/// unknown/unloaded family.
pub fn check_builtin_font(font: iced_core::Font) -> Result<String, String> {
    check_builtin_font_excluding(font, &[])
}

#[cfg(test)]
pub(crate) fn load_test_fonts() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        forget_system_fonts();
        for face in ee_base::plat_ui::font::builtin_sans().into_iter().chain(ee_base::plat_ui::font::builtin_serif()) {
            load_font(face);
        }
    });
}

#[cfg(test)]
mod font_tests {
    use super::*;
    use iced_core::Font;

    pub(crate) fn font_test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| std::sync::Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn only_builtin_faces_are_loaded_and_unknown_families_fail() {
        let _guard = font_test_lock();
        load_test_fonts();
        let faces = font_faces();
        assert!(!faces.is_empty(), "built-in faces must be loaded");
        assert!(faces.iter().all(|(_, from_bytes)| *from_bytes), "no host/system fonts allowed: {faces:?}");

        assert_eq!(check_builtin_font(Font::DEFAULT).as_deref(), Ok("Liberation Sans"));
        assert_eq!(check_builtin_font(Font::MONOSPACE).as_deref(), Ok("Liberation Sans"));
        assert_eq!(check_builtin_font(Font::with_name("Liberation Sans")).as_deref(), Ok("Liberation Sans"));
        assert_eq!(check_builtin_font(Font::with_name("Liberation Serif")).as_deref(), Ok("Liberation Serif"));

        for unknown in ["NoSuchFontFamily", "Arial", "Segoe UI", "Tahoma", "Times New Roman"] {
            assert!(
                resolve_font_family(Font::with_name(unknown)).is_none(),
                "unknown family {unknown:?} must not resolve"
            );
            assert!(
                check_builtin_font(Font::with_name(unknown)).is_err(),
                "unknown family {unknown:?} must fail check_builtin_font"
            );
        }
    }

    #[test]
    fn host_fallback_font_is_explicitly_tracked_and_distinguishable_from_builtins() {
        let _guard = font_test_lock();
        load_test_fonts();

        let sample_bytes = ee_base::plat_ui::font::builtin_sans()[0].to_vec();
        let loaded = load_host_fallback_font("/host/fonts/cjk_fallback.ttf", sample_bytes)
            .expect("host fallback font must register at least one face");
        let tracked = vec![loaded];

        assert_eq!(tracked[0].path, "/host/fonts/cjk_fallback.ttf");
        assert!(!tracked[0].families.is_empty());
        assert!(tracked[0].face_count() >= 1);

        // Caller-owned host fallback faces are reported as non-builtin (false) and caught by check_builtin_font_excluding().
        assert!(font_faces_excluding(&tracked).iter().any(|(_, is_builtin)| !is_builtin));
        assert!(check_builtin_font_excluding(Font::DEFAULT, &tracked).is_err());

        // forget_host_fallback_fonts() removes the tracked host fallback faces and restores built-in-only state.
        forget_host_fallback_fonts(&tracked);
        assert!(font_faces_excluding(&tracked).iter().all(|(_, is_builtin)| *is_builtin));
        assert_eq!(check_builtin_font_excluding(Font::DEFAULT, &tracked).as_deref(), Ok("Liberation Sans"));
    }
}
