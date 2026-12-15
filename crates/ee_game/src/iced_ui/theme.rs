//! Shared menu theme configuration, asset loaders, UI sound playback, CJK font discovery,
//! and layout helpers for iced menu screens (`docs/progress/iced-migration-plan.md`).
//!
//! Textures, 9-slice margins, colours, sounds and fonts follow the game's UI database
//! (`dbuiforms.csv`, `dbuiback.csv`, `dbuicontrols.csv`), consolidated into [`ThemeConfig`]
//! (loadable from `Data/ui_theme.json` with built-in defaults).

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use ee_iced::{ButtonSkin, ComboSkin, Element, FlatButtonSkin, PanelSkin, Rgba, SliderSkin, ToggleSkin, UiRenderer};
use iced_core::{Color, Font, Length, Rectangle, Size};
use iced_widget::{column, container, row, text, Space};
use serde::Deserialize;

/// The design resolution of the full-screen menus (`dbuiforms.csv`: 1024 x 768).
pub const DESIGN: Size = Size::new(1024.0, 768.0);

/// The gold menu button texture (`dbuicontrols.csv`: `textures\eegenericbutton_gold.sst`).
pub const GOLD_BUTTON_TEXTURE: &str = "eegenericbutton_gold";
/// The generic silver-framed panel texture (`dbuiback.csv`: `textures\EEGenericBack.sst`).
pub const GENERIC_BACK_TEXTURE: &str = "eegenericback";
/// The gold-framed panel texture (`dbuiback.csv`: `textures\EEGenericBack_gold.sst`).
pub const GENERIC_BACK_GOLD_TEXTURE: &str = "eegenericback_gold";
pub const GOLD_PANEL_TEXTURE: &str = "eegenericback_gold";
/// The shared UI controls sprite sheet (`textures\uicontrols.png`, 128 x 128, 20 x 20 cells).
pub const UI_CONTROLS_TEXTURE: &str = "uicontrols";
/// The stretched middle columns (`mNormalLeft`..`mNormalRight`) and frame rows (`mNormalTop`..`mNormalBottom`,
/// `mPressedTop`..`mPressedBottom`) of [`GOLD_BUTTON_TEXTURE`].
pub const GOLD_BUTTON_MIDDLE: Range<u32> = 84..147;
pub const GOLD_BUTTON_NORMAL_ROWS: Range<u32> = 0..84;
pub const GOLD_BUTTON_PRESSED_ROWS: Range<u32> = 85..169;

/// The button click sound (`dbuicontrols.csv` `mButtonDownSound`).
pub const BUTTON_DOWN_SOUND: &str = r"sounds\button3.wav";

/// Default path for the optional data-driven theme override file.
pub const THEME_CONFIG_PATH: &str = "Data/ui_theme.json";

/// Standard menu colours (`dbuicontrols.csv`).
pub const BUTTON_TEXT_COLOR: Color = Color::WHITE;
pub const BUTTON_FOCUS_COLOR: Color = Color::from_rgb8(236, 201, 8);
pub const HELP_BG_COLOR: Color = Color::from_rgb8(233, 218, 187);
pub const HELP_TEXT_COLOR: Color = Color::BLACK;

/// Data-driven theme record consolidating textures, 9-slice margins, colours, sound paths, and fonts.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeConfig {
    pub design_width: f32,
    pub design_height: f32,
    pub gold_button_texture: String,
    pub generic_back_texture: String,
    pub generic_back_gold_texture: String,
    pub ui_controls_texture: String,
    pub gold_button_middle: Range<u32>,
    pub gold_button_normal_rows: Range<u32>,
    pub gold_button_pressed_rows: Range<u32>,
    pub button_down_sound: String,
    pub button_text_color: [u8; 4],
    pub button_focus_color: [u8; 4],
    pub help_bg_color: [u8; 4],
    pub help_text_color: [u8; 4],
    pub control_border_color: [u8; 4],
    pub primary_font: String,
    pub cjk_fallback_fonts: Vec<String>,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        ThemeConfig {
            design_width: DESIGN.width,
            design_height: DESIGN.height,
            gold_button_texture: GOLD_BUTTON_TEXTURE.to_owned(),
            generic_back_texture: GENERIC_BACK_TEXTURE.to_owned(),
            generic_back_gold_texture: GENERIC_BACK_GOLD_TEXTURE.to_owned(),
            ui_controls_texture: UI_CONTROLS_TEXTURE.to_owned(),
            gold_button_middle: GOLD_BUTTON_MIDDLE,
            gold_button_normal_rows: GOLD_BUTTON_NORMAL_ROWS,
            gold_button_pressed_rows: GOLD_BUTTON_PRESSED_ROWS,
            button_down_sound: BUTTON_DOWN_SOUND.to_owned(),
            button_text_color: [255, 255, 255, 255],
            button_focus_color: [236, 201, 8, 255],
            help_bg_color: [233, 218, 187, 255],
            help_text_color: [0, 0, 0, 255],
            control_border_color: [170, 185, 190, 255],
            primary_font: "Liberation Sans".to_owned(),
            // Noto Sans CJK (SIL Open Font License), the region subsets the media release ships in Data/Fonts
            // (tools/fetch_posix.py fonts-cjk -> tools/open_data.py -> tools/fetch_data.py)
            cjk_fallback_fonts: CJK_FONT_FILES.iter().map(|f| format!("{CJK_FONT_DIR}/{f}")).collect(),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RgbaInput {
    Rgb([u8; 3]),
    Rgba([u8; 4]),
}

impl RgbaInput {
    fn into_rgba(self) -> [u8; 4] {
        match self {
            Self::Rgb([r, g, b]) => [r, g, b, 255],
            Self::Rgba(c) => c,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeConfigOverride {
    design_width: Option<f32>,
    design_height: Option<f32>,
    gold_button_texture: Option<String>,
    generic_back_texture: Option<String>,
    generic_back_gold_texture: Option<String>,
    ui_controls_texture: Option<String>,
    gold_button_middle: Option<[u32; 2]>,
    gold_button_normal_rows: Option<[u32; 2]>,
    gold_button_pressed_rows: Option<[u32; 2]>,
    button_down_sound: Option<String>,
    button_text_color: Option<RgbaInput>,
    button_focus_color: Option<RgbaInput>,
    help_bg_color: Option<RgbaInput>,
    help_text_color: Option<RgbaInput>,
    control_border_color: Option<RgbaInput>,
    primary_font: Option<String>,
    cjk_fallback_fonts: Option<Vec<String>>,
}

impl ThemeConfig {
    /// Parses a JSON object overriding any subset of [`ThemeConfig::default()`].
    pub fn from_json(json: &str) -> Result<Self, String> {
        let ov: ThemeConfigOverride = serde_json::from_str(json).map_err(|e| format!("invalid theme json: {e}"))?;
        let mut cfg = ThemeConfig::default();
        if let Some(w) = ov.design_width {
            cfg.design_width = w;
        }
        if let Some(h) = ov.design_height {
            cfg.design_height = h;
        }
        if let Some(s) = ov.gold_button_texture {
            cfg.gold_button_texture = s;
        }
        if let Some(s) = ov.generic_back_texture {
            cfg.generic_back_texture = s;
        }
        if let Some(s) = ov.generic_back_gold_texture {
            cfg.generic_back_gold_texture = s;
        }
        if let Some(s) = ov.ui_controls_texture {
            cfg.ui_controls_texture = s;
        }
        if let Some([start, end]) = ov.gold_button_middle {
            cfg.gold_button_middle = start..end;
        }
        if let Some([start, end]) = ov.gold_button_normal_rows {
            cfg.gold_button_normal_rows = start..end;
        }
        if let Some([start, end]) = ov.gold_button_pressed_rows {
            cfg.gold_button_pressed_rows = start..end;
        }
        if let Some(s) = ov.button_down_sound {
            cfg.button_down_sound = s;
        }
        if let Some(c) = ov.button_text_color {
            cfg.button_text_color = c.into_rgba();
        }
        if let Some(c) = ov.button_focus_color {
            cfg.button_focus_color = c.into_rgba();
        }
        if let Some(c) = ov.help_bg_color {
            cfg.help_bg_color = c.into_rgba();
        }
        if let Some(c) = ov.help_text_color {
            cfg.help_text_color = c.into_rgba();
        }
        if let Some(c) = ov.control_border_color {
            cfg.control_border_color = c.into_rgba();
        }
        if let Some(s) = ov.primary_font {
            cfg.primary_font = s;
        }
        if let Some(list) = ov.cjk_fallback_fonts {
            cfg.cjk_fallback_fonts = list;
        }
        Ok(cfg)
    }

    /// Loads an optional theme JSON override file from `path`: returns `Ok(ThemeConfig::default())`
    /// only when `path` does not exist; fails loudly (`Err`) if the file exists but cannot be read or parsed.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_json(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn color(rgba: [u8; 4]) -> Color {
        Color::from_rgba8(rgba[0], rgba[1], rgba[2], f32::from(rgba[3]) / 255.0)
    }

    pub fn button_text_color(&self) -> Color {
        Self::color(self.button_text_color)
    }

    pub fn button_focus_color(&self) -> Color {
        Self::color(self.button_focus_color)
    }

    pub fn help_bg_color(&self) -> Color {
        Self::color(self.help_bg_color)
    }

    pub fn help_text_color(&self) -> Color {
        Self::color(self.help_text_color)
    }

    pub fn control_border_color(&self) -> Color {
        Self::color(self.control_border_color)
    }
}

/// Returns the active process-wide [`ThemeConfig`] (loaded once from [`THEME_CONFIG_PATH`] if present;
/// fails loudly if an existing theme override file is corrupt).
pub fn active_theme() -> &'static ThemeConfig {
    static THEME: OnceLock<ThemeConfig> = OnceLock::new();
    THEME.get_or_init(|| {
        ThemeConfig::load_from_path(Path::new(THEME_CONFIG_PATH))
            .unwrap_or_else(|e| panic!("failed to load {THEME_CONFIG_PATH}: {e}"))
    })
}

// =====================================================================================================================
// UI Click Sound Playback (mButtonDownSound, sounds\button3.wav)
// =====================================================================================================================

/// Caches loaded UI sound sample IDs by relative sound path (owned by the iced runtime, invalidated cleanly
/// on sound-manager lifecycle rather than keyed by raw pointer addresses).
#[derive(Default)]
pub struct SoundCache {
    samples: HashMap<String, u32>,
}

impl SoundCache {
    const NONE: u32 = u32::MAX;

    /// Clears all cached sample IDs (call on sound-manager teardown / session reset).
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// Plays `sound_path` using `load_fn` (on cache miss) and `play_fn`.
    /// When `manager_ready` is `false`, clears any stale cached sample IDs and returns `false`.
    pub fn play_with(
        &mut self,
        manager_ready: bool,
        sound_path: &str,
        mut load_fn: impl FnMut(&[u8]) -> u32,
        mut play_fn: impl FnMut(u32) -> u32,
    ) -> bool {
        if !manager_ready {
            self.samples.clear();
            return false;
        }
        if sound_path.is_empty() {
            return false;
        }
        let sample_id = if let Some(&cached) = self.samples.get(sound_path) {
            cached
        } else {
            let loaded = load_fn(sound_path.as_bytes());
            if loaded == Self::NONE {
                return false;
            }
            self.samples.insert(sound_path.to_owned(), loaded);
            loaded
        };
        play_fn(sample_id) != Self::NONE
    }

    /// Plays a UI sound effect by relative path (e.g. `sounds\button3.wav`) on the UI thread via `ee_audio`.
    /// Safe no-op if `gSoundManager` is not initialized or under unit tests.
    pub fn play_ui_sound(&mut self, sound_path: &str) -> bool {
        #[cfg(test)]
        {
            let _ = sound_path;
            false
        }
        #[cfg(not(test))]
        {
            let manager = crate::gamecpp::globals::get!(gSoundManager) as usize;
            self.play_with(
                manager != 0,
                sound_path,
                |name| ee_audio::sound::managerobj::ee_sound_manager_load(manager, name, 0, 1),
                |id| ee_audio::sound::managerobj::ee_sound_manager_play(manager, id, 1.0, 0.0, 1.0, false),
            )
        }
    }

    /// Plays the configured button click sound (`mButtonDownSound`, defaulting to `sounds\button3.wav`).
    pub fn play_button_click_sound(&mut self) -> bool {
        self.play_ui_sound(&active_theme().button_down_sound)
    }
}

// =====================================================================================================================
// CJK Fallback Font Discovery (ko, zh-CN, zh-TW)
// =====================================================================================================================

/// CJK translation locales needing a fallback font beyond built-in Liberation Sans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CjkLocale {
    Korean,
    SimplifiedChinese,
    TraditionalChinese,
}

impl CjkLocale {
    /// Parses a BCP-47 language tag (`ko`, `ko-KR`, `zh-CN`, `zh-Hans`, `zh-TW`, `zh-Hant`, `zh-HK`, `zh-SG`).
    pub fn from_lang_tag(tag: &str) -> Option<Self> {
        let lower = tag.trim().to_ascii_lowercase().replace('_', "-");
        if lower == "ko" || lower.starts_with("ko-") {
            return Some(Self::Korean);
        }
        if lower.starts_with("zh-") {
            if lower.contains("tw") || lower.contains("hk") || lower.contains("mo") || lower.contains("hant") {
                return Some(Self::TraditionalChinese);
            }
            return Some(Self::SimplifiedChinese);
        }
        if lower == "zh" {
            return Some(Self::SimplifiedChinese);
        }
        None
    }

    /// Maps a Win32 LANGID (from `ee_util_resource_strings_language` / `ee_util_os_language`) to [`CjkLocale`].
    pub fn from_win32_lang_id(lang_id: u32) -> Option<Self> {
        let primary = lang_id & 0x03FF;
        let sub = (lang_id >> 10) & 0x3F;
        match primary {
            0x12 => Some(Self::Korean),
            0x04 => match sub {
                0x01 | 0x03 | 0x05 => Some(Self::TraditionalChinese),
                _ => Some(Self::SimplifiedChinese),
            },
            _ => None,
        }
    }
}

/// Where the CJK fallback fonts are, below the data root.
pub const CJK_FONT_DIR: &str = "Data/Fonts";
/// The CJK fallback fonts (Noto Sans CJK 2.004's region subsets, Regular and Bold).
pub const CJK_FONT_FILES: [&str; 6] = [
    "NotoSansKR-Regular.otf",
    "NotoSansKR-Bold.otf",
    "NotoSansSC-Regular.otf",
    "NotoSansSC-Bold.otf",
    "NotoSansTC-Regular.otf",
    "NotoSansTC-Bold.otf",
];

impl CjkLocale {
    /// The region subset of Noto Sans CJK that covers the locale's text (`KR`, `SC`, `TC`).
    pub fn region(self) -> &'static str {
        match self {
            CjkLocale::Korean => "KR",
            CjkLocale::SimplifiedChinese => "SC",
            CjkLocale::TraditionalChinese => "TC",
        }
    }

    /// The translation's name in an error message.
    pub fn name(self) -> &'static str {
        match self {
            CjkLocale::Korean => "Korean",
            CjkLocale::SimplifiedChinese => "Simplified Chinese",
            CjkLocale::TraditionalChinese => "Traditional Chinese",
        }
    }
}

/// The configured CJK fallback font files for `locale` (`config.cjk_fallback_fonts`, relative to `root`): the ones
/// whose name carries the locale's region (`NotoSansKR-...` for Korean) when any does, else all of them.
fn cjk_font_candidates(root: &Path, config: &ThemeConfig, locale: Option<CjkLocale>) -> Vec<PathBuf> {
    let all: Vec<PathBuf> = config
        .cjk_fallback_fonts
        .iter()
        .map(|rel| {
            let p = Path::new(rel);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                root.join(p)
            }
        })
        .collect();
    let region = |p: &PathBuf, r: &str| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.contains(r));
    match locale {
        Some(l) if all.iter().any(|p| region(p, l.region())) => {
            all.into_iter().filter(|p| region(p, l.region())).collect()
        }
        _ => all,
    }
}

/// Discovers the open-license CJK fallback font files for `locale` that are in `root` (`config.cjk_fallback_fonts`
/// only; host OS font directories such as `C:\Windows\Fonts`, `/System/Library/Fonts`, and `/usr/share/fonts` are
/// never read).
pub fn discover_cjk_fonts(root: &Path, config: &ThemeConfig, locale: Option<CjkLocale>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for candidate in cjk_font_candidates(root, config, locale) {
        if candidate.is_file() && !found.contains(&candidate) {
            found.push(candidate);
        }
    }
    found
}

/// Loads the CJK fallback fonts for `locale` from `root` into iced's text system (`cosmic-text` fontdb) and returns
/// the loaded [`ee_iced::HostFallbackFont`] handles to the caller (no process-global registry; no host OS font
/// paths). A CJK translation without its fonts is an error naming the files (the translation's text would draw
/// as boxes), as is a font file that cannot be read or holds no face.
pub fn load_cjk_fallback_fonts(
    root: &Path,
    config: &ThemeConfig,
    locale: CjkLocale,
) -> Result<Vec<ee_iced::HostFallbackFont>, String> {
    let found = discover_cjk_fonts(root, config, locale.into());
    if found.is_empty() {
        let tried: Vec<String> =
            cjk_font_candidates(root, config, Some(locale)).iter().map(|p| p.display().to_string()).collect();
        return Err(format!(
            "the {} translation needs a CJK font and none is there ({}): the media release ships them \
             (python -I tools/fetch_data.py)",
            locale.name(),
            tried.join(", ")
        ));
    }
    let mut loaded = Vec::new();
    for path in found {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let entry = ee_iced::load_host_fallback_font(path.display().to_string(), bytes)
            .ok_or_else(|| format!("{}: no font face in the file", path.display()))?;
        loaded.push(entry);
    }
    Ok(loaded)
}

/// The game's built-in faces (Liberation Sans and Serif, regular and bold: built into the binary, no file).
fn builtin_faces() -> impl Iterator<Item = &'static [u8]> {
    ee_base::plat_ui::font::builtin_sans().into_iter().chain(ee_base::plat_ui::font::builtin_serif())
}

/// Loads only the game's built-in Liberation Sans and Serif faces (dropping host system fonts unconditionally),
/// plus the CJK fallback fonts from the data root when `locale` is `Some(_)`, returning the loaded host fallback
/// handles to the caller (empty for `None`); a CJK locale without its fonts is an error (see
/// [`load_cjk_fallback_fonts`]).
pub fn load_runtime_fonts_for_locale(locale: Option<CjkLocale>) -> Result<Vec<ee_iced::HostFallbackFont>, String> {
    ee_iced::forget_system_fonts();
    builtin_faces().for_each(ee_iced::load_font);
    match locale {
        Some(locale) => load_cjk_fallback_fonts(Path::new("."), active_theme(), locale),
        None => Ok(Vec::new()),
    }
}

/// Loads only the game's built-in Liberation Sans and Serif faces (dropping host system fonts unconditionally),
/// plus the CJK fallback fonts when the active locale is CJK (see [`load_runtime_fonts_for_locale`]).
pub fn load_runtime_fonts() -> Result<Vec<ee_iced::HostFallbackFont>, String> {
    let locale = {
        let strings = ee_base::util::strings::ee_util_resource_strings_language() as u32;
        let os = ee_base::util::system::ee_util_os_language() as u32;
        let lang = if strings != 0 { strings } else { os };
        CjkLocale::from_win32_lang_id(lang)
    };
    load_runtime_fonts_for_locale(locale)
}

/// Liberation Sans (the game's Tahoma) in a weight.
pub fn sans(weight: iced_core::font::Weight) -> Font {
    Font { family: iced_core::font::Family::Name("Liberation Sans"), weight, ..Font::DEFAULT }
}

/// Liberation Serif (the game's Times New Roman, used for major menu titles) in a weight.
pub fn serif(weight: iced_core::font::Weight) -> Font {
    Font { family: iced_core::font::Family::Name("Liberation Serif"), weight, ..Font::DEFAULT }
}

// =====================================================================================================================
// Texture Loading with 4x Texture Pack Support (Data/Textures-4x)
// =====================================================================================================================

/// Resolves the PNG path for `name` under `root`, honouring `texture_resolution` (0 = original,
/// 2 or 4 = prefer `Data/Textures-4x/<name>.png`, falling back cleanly to `Data/Textures/<name>.png`).
/// Returns `(path, from_4x_pack)`.
pub fn resolve_texture_path(root: &Path, name: &str, texture_resolution: i32) -> (PathBuf, bool) {
    if matches!(texture_resolution, 2 | 4) {
        for dir in ["Data/Textures-4x", "Data/textures-4x"] {
            let candidate = root.join(format!("{dir}/{name}.png"));
            if candidate.is_file() {
                return (candidate, true);
            }
        }
    }
    (root.join(format!("Data/Textures/{name}.png")), false)
}

/// Loads `<name>.png` from `root` with `texture_resolution` (downsampling 2x when `texture_resolution == 2`
/// and the texture came from `Data/Textures-4x`, matching `DX7Surface::CopyWithFilter`).
pub fn texture_from_root(root: &Path, name: &str, texture_resolution: i32) -> Result<Rgba, String> {
    let (path, from_4x) = resolve_texture_path(root, name, texture_resolution);
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let png = ee_base::png::png_to_texture(&[&bytes])
        .map_err(|e| format!("{}: {}", path.display(), String::from_utf8_lossy(&e.0)))?;
    let frame = png.frames.first().ok_or_else(|| format!("{}: no frame", path.display()))?;
    let rgba = match frame.channels {
        4 => Rgba { width: frame.width, height: frame.height, pixels: frame.pixels.clone() },
        _ => Rgba::from_rgb(frame.width, frame.height, &frame.pixels),
    };
    if from_4x && texture_resolution == 2 {
        Ok(rgba.downsample_2x())
    } else {
        Ok(rgba)
    }
}

/// Loads `Data/Textures/<name>.png` (or `Data/Textures-4x/<name>.png` when the game's
/// `mTextureResolution` setting is 2 or 4 and the 4x file exists, falling back cleanly).
pub fn texture(name: &str) -> Result<Rgba, String> {
    #[cfg(not(test))]
    let resolution = crate::gamecpp::records::settings().mTextureResolution;
    #[cfg(test)]
    let resolution = 0;
    texture_from_root(Path::new("."), name, resolution)
}

/// Loads a `columns` x `rows` tiled background (`<prefix>_<row>_<col>.png`, 1-based).
pub fn tiled_background(prefix: &str, columns: usize, rows: usize) -> Result<iced_core::image::Handle, String> {
    let mut tiles = Vec::with_capacity(columns * rows);
    for row in 1..=rows {
        for column in 1..=columns {
            tiles.push(texture(&format!("{prefix}_{row}_{column}"))?);
        }
    }
    Ok(Rgba::tiles(&tiles, columns).handle())
}

/// Builds the gold menu [`ButtonSkin`] from a loaded `eegenericbutton_gold` texture (1x, 2x, or 4x).
pub fn gold_button_skin(button: &Rgba) -> ButtonSkin {
    let cfg = active_theme();
    let s = if button.width >= 256 && button.width.is_multiple_of(256) { button.width / 256 } else { 1 };
    let scale_range = |r: &Range<u32>| (r.start * s)..(r.end * s);
    ButtonSkin {
        normal: ee_iced::skin::Slices::cut(
            button,
            scale_range(&cfg.gold_button_middle),
            scale_range(&cfg.gold_button_normal_rows),
        ),
        pressed: ee_iced::skin::Slices::cut(
            button,
            scale_range(&cfg.gold_button_middle),
            scale_range(&cfg.gold_button_pressed_rows),
        ),
        font: sans(iced_core::font::Weight::Bold),
        text_size: 22.0,
        text_color: cfg.button_text_color(),
        focus_color: cfg.button_focus_color(),
    }
}

/// Loads [`GOLD_BUTTON_TEXTURE`] and cuts it into a [`ButtonSkin`].
pub fn load_gold_button_skin() -> Result<ButtonSkin, String> {
    let button = texture(&active_theme().gold_button_texture)?;
    Ok(gold_button_skin(&button))
}

/// Loads [`GENERIC_BACK_TEXTURE`] and cuts it into a [`PanelSkin`].
pub fn load_panel_skin() -> Result<PanelSkin, String> {
    let tex = texture(&active_theme().generic_back_texture)?;
    Ok(PanelSkin::cut(&tex))
}

/// Loads [`GENERIC_BACK_GOLD_TEXTURE`] and cuts it into a [`PanelSkin`].
pub fn load_gold_panel_skin() -> Result<PanelSkin, String> {
    let tex = texture(&active_theme().generic_back_gold_texture)?;
    Ok(PanelSkin::cut(&tex))
}

/// Shared control skins cut from `uicontrols.png` (20 x 20 grid).
#[derive(Clone, Debug)]
pub struct ControlSkins {
    pub checkbox: ToggleSkin,
    /// UIManager's CheckNot frame for three-state filters.
    pub check_not: iced_core::image::Handle,
    pub radio: ToggleSkin,
    pub slider: SliderSkin,
    pub combo: ComboSkin,
    /// A scroll bar's up and down arrows (`UIScrollBar`'s normal bitmaps); its thumb is the slider's.
    pub scroll_up: iced_core::image::Handle,
    pub scroll_down: iced_core::image::Handle,
}

/// Border colour of toolkit framed controls (buttons, sliders, combo boxes).
pub const CONTROL_BORDER_COLOR: Color = Color::from_rgb8(170, 185, 190);

/// Builds [`ControlSkins`] from a loaded `uicontrols.png` (128 x 128, or 2x/4x upscaled multiples).
pub fn control_skins(sheet: &Rgba) -> ControlSkins {
    let font = sans(iced_core::font::Weight::Normal);
    let s = if sheet.width >= 128 && sheet.width.is_multiple_of(128) { sheet.width / 128 } else { 1 };
    let cell = |x0: u32, x1: u32, y0: u32, y1: u32| sheet.cut(x0 * s..x1 * s, y0 * s..y1 * s).handle();
    ControlSkins {
        check_not: cell(0, 20, 60, 80),
        checkbox: ToggleSkin {
            checked: cell(0, 20, 0, 20),
            checked_pressed: cell(20, 40, 0, 20),
            unchecked: cell(40, 60, 0, 20),
            unchecked_pressed: cell(60, 80, 0, 20),
            font,
            text_size: 14.0,
            text_color: Color::WHITE,
            focus_color: BUTTON_FOCUS_COLOR,
            icon_size: 19.0,
            gap: 4.0,
        },
        radio: ToggleSkin {
            checked: cell(80, 100, 0, 20),
            checked_pressed: cell(100, 120, 0, 20),
            unchecked: cell(0, 20, 20, 40),
            unchecked_pressed: cell(20, 40, 20, 40),
            font,
            text_size: 14.0,
            text_color: Color::WHITE,
            focus_color: BUTTON_FOCUS_COLOR,
            icon_size: 19.0,
            gap: 4.0,
        },
        slider: SliderSkin {
            thumb: cell(80, 100, 40, 60),
            track_background: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
            border_color: CONTROL_BORDER_COLOR,
        },
        combo: ComboSkin {
            arrow: cell(100, 120, 20, 40),
            arrow_pressed: cell(80, 100, 20, 40),
            background: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
            menu_background: Color::from_rgba(0.05, 0.05, 0.05, 0.94),
            hover_background: Color::from_rgba(0.22, 0.28, 0.34, 0.92),
            border_color: CONTROL_BORDER_COLOR,
            font,
            text_size: 14.0,
            text_color: Color::WHITE,
            focus_color: BUTTON_FOCUS_COLOR,
        },
        scroll_up: cell(40, 60, 20, 40),
        scroll_down: cell(80, 100, 20, 40),
    }
}

/// Loads [`UI_CONTROLS_TEXTURE`] and cuts it into [`ControlSkins`].
pub fn load_control_skins() -> Result<ControlSkins, String> {
    let sheet = texture(&active_theme().ui_controls_texture)?;
    Ok(control_skins(&sheet))
}

/// Builds a [`FlatButtonSkin`] for dark translucent framed buttons (`OK`, `Reset Defaults`, `Cancel`, etc.).
pub fn flat_button_skin(opacity: f32, text_size: f32) -> FlatButtonSkin {
    FlatButtonSkin {
        background: Color::from_rgba(0.0, 0.0, 0.0, opacity),
        pressed_background: Color::from_rgba(0.15, 0.15, 0.15, (opacity + 0.1).min(1.0)),
        border_color: CONTROL_BORDER_COLOR,
        font: sans(iced_core::font::Weight::Normal),
        text_size,
        text_color: Color::WHITE,
        focus_color: BUTTON_FOCUS_COLOR,
    }
}

/// Scales a `[x0, y0, x1, y1]` design rectangle (at 1024 x 768) to `size` (matching the toolkit's fraction offsets).
pub fn scale_rect(rect: [f32; 4], size: Size) -> Rectangle {
    let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
    let [x0, y0, x1, y1] = rect;
    Rectangle { x: x0 * sx, y: y0 * sy, width: (x1 - x0) * sx, height: (y1 - y0) * sy }
}

/// Scales a fractional `[left, top, right, bottom]` rectangle (0.0..=1.0 of form size) to `size`,
/// matching `ee_base::plat_ui::layout::Layout::calculate` (inclusive `0..=W-1` / `0..=H-1` rounded to whole pixels).
pub fn scale_frac_rect(rect: [f32; 4], size: Size) -> Rectangle {
    let [x0, y0, x1, y1] = rect;
    let max_x = (size.width - 1.0).max(0.0);
    let max_y = (size.height - 1.0).max(0.0);
    let l = (x0 * max_x).round();
    let t = (y0 * max_y).round();
    let r = (x1 * max_x).round();
    let b = (y1 * max_y).round();
    Rectangle { x: l, y: t, width: (r - l + 1.0).max(0.0), height: (b - t + 1.0).max(0.0) }
}

/// A form's dynamic map backdrop (`EEUIBMapBackground`, id -2): the picture its `LoadBackground` decoded and the
/// picture's size in pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapBackdrop {
    pub handle: iced_core::image::Handle,
    pub width: u32,
    pub height: u32,
}

/// The size [`map_backdrop`] draws a `width` x `height` picture at over a `size` window: `UIBFull::DrawBackground`
/// maps the texture rectangle `0..=w-1` (its width `w - 1`) onto the whole form (`0..=W-1`, its width plus one: `W`),
/// so each picture pixel spans `W / (w - 1)` and the picture overhangs the window's right and bottom edges by one
/// pixel's span.
pub fn map_backdrop_size(width: u32, height: u32, size: Size) -> Size {
    let span = |n: u32, total: f32| if n > 1 { total * n as f32 / (n - 1) as f32 } else { total };
    Size::new(span(width, size.width), span(height, size.height))
}

/// The unclipped destination rectangle [`map_backdrop`] draws a `width` x `height` picture at over `bounds`:
/// anchored at `(bounds.x, bounds.y)` with size [`map_backdrop_size`], matching `UIBFull::DrawBackground`.
pub fn map_backdrop_rect(width: u32, height: u32, bounds: Rectangle) -> Rectangle {
    let drawn = map_backdrop_size(width, height, bounds.size());
    Rectangle { x: bounds.x, y: bounds.y, width: drawn.width, height: drawn.height }
}

/// Draws a [`MapBackdrop`] directly at [`map_backdrop_rect`] clipped to the window bounds, with `FilterMethod::Linear`
/// and `snap(false)`. Unlike `container(iced_widget::image(...).width(drawn))`, which clamped the child's layout to the
/// container's `size` and snapped vertex coordinates to integer pixels, this preserves the exact floating-point
/// `UIBFull::DrawBackground` UV mapping (`(px + 0.5) * (w - 1) / W`) across DX12 and Vulkan/llvmpipe.
struct MapBackdropWidget {
    handle: iced_core::image::Handle,
    width: u32,
    height: u32,
    window: Size,
}

impl<M, R: UiRenderer> iced_core::Widget<M, iced_core::Theme, R> for MapBackdropWidget {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.window.width), Length::Fixed(self.window.height))
    }

    fn layout(
        &mut self,
        _tree: &mut iced_core::widget::Tree,
        _renderer: &R,
        limits: &iced_core::layout::Limits,
    ) -> iced_core::layout::Node {
        iced_core::layout::Node::new(limits.resolve(
            Length::Fixed(self.window.width),
            Length::Fixed(self.window.height),
            self.window,
        ))
    }

    fn draw(
        &self,
        _tree: &iced_core::widget::Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &iced_core::renderer::Style,
        layout: iced_core::Layout<'_>,
        _cursor: iced_core::mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        let rect = map_backdrop_rect(self.width, self.height, bounds);
        let picture = iced_core::image::Image::new(self.handle.clone())
            .filter_method(iced_core::image::FilterMethod::Linear)
            .snap(false);
        renderer.draw_image(picture, rect, clip);
    }
}

/// The full-window layer of a [`MapBackdrop`], drawn the toolkit's way ([`map_backdrop_rect`]) and clipped to the
/// window.
pub fn map_backdrop<'a, M: 'a, R: UiRenderer + 'a>(backdrop: &MapBackdrop, size: Size) -> Element<'a, M, R> {
    Element::new(MapBackdropWidget {
        handle: backdrop.handle.clone(),
        width: backdrop.width,
        height: backdrop.height,
        window: size,
    })
}

/// The pixels a toolkit bitmap control's picture covers for its fractional rectangle: the control's inclusive
/// rectangle (`scale_frac_rect`) and one pixel more right and down (the toolkit's 2D bitmap spans
/// `left..=right + 1`, measured on the scenario intro's icons at 1024 x 768: a 128 x 128 cut in a 107 x 108
/// control covers 108 x 109).
pub fn bitmap_frac_rect(rect: [f32; 4], size: Size) -> Rectangle {
    let r = scale_frac_rect(rect, size);
    Rectangle { width: r.width + 1.0, height: r.height + 1.0, ..r }
}

/// Places `content` at `(x, y)` sized `width` x `height` in a full-size layer.
pub fn place<'a, M: 'a, R: UiRenderer + 'a>(
    content: impl Into<Element<'a, M, R>>,
    x: f32,
    y: f32,
    width: Length,
    height: Length,
) -> Element<'a, M, R> {
    column![Space::new().height(y), row![Space::new().width(x), container(content).width(width).height(height)]].into()
}

/// A form's help delay (`dbuiforms.csv` `mHelpTextTimeDelay`): the toolkit's form starts its help poll when the
/// pointer enters a control with help, and shows that help once the poll has run this long (`UIFormObj`
/// `SetMouseOverControl` / `UpdateHelpText`). Leaving the control, or the form losing the top (`Deactivate`), starts
/// the wait again; moving within the control or pressing it does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HelpDelay(std::time::Duration);

impl HelpDelay {
    pub const fn ms(ms: u64) -> HelpDelay {
        HelpDelay(std::time::Duration::from_millis(ms))
    }

    /// The help to show of the hovered control's `help`, the pointer at rest for `rested`: none before the delay.
    pub fn shown<T>(self, help: Option<T>, rested: std::time::Duration) -> Option<T> {
        help.filter(|_| rested >= self.0)
    }
}

/// A hovered control's identity for the help delay (`Runtime`'s `PointerRest`): the same control keeps its wait,
/// another one starts it again.
pub type HelpKey = u64;

/// A tooltip/help banner styled like the toolkit's `*_tool_tips` control.
pub fn help_banner<'a, M: 'a, R: UiRenderer + 'a>(help: &str, sx: f32, sy: f32) -> Element<'a, M, R> {
    container(text(help.to_owned()).size(11.0 * sy).font(sans(iced_core::font::Weight::Normal)).color(HELP_TEXT_COLOR))
        .padding([1.0 * sy, 4.0 * sx])
        .style(|_| container::Style { background: Some(HELP_BG_COLOR.into()), ..Default::default() })
        .into()
}

/// Use the same eight-bit values as the original iced skins.
const fn bevel_color([r, g, b]: [f32; 3]) -> Color {
    const fn channel(v: f32) -> u8 {
        (v * 255.0 + 0.5) as u8
    }
    Color::from_rgb8(channel(r), channel(g), channel(b))
}

/// Toolkit 3D bevel highlight (`EEUIControl` raised top/left, sunken bottom/right).
pub const BEVEL_LIGHT: Color = bevel_color(ee_base::plat_ui::control::BEVEL_LIGHT);
/// Toolkit 3D bevel shadow (`EEUIControl` sunken top/left, raised bottom/right).
pub const BEVEL_DARK: Color = bevel_color(ee_base::plat_ui::control::BEVEL_DARK);

/// Wraps `content` in a crisp `thickness`-pixel 3D bevel (sunken when `sunken == true`, raised otherwise).
pub fn bevel_frame<'a, M: 'a, R: UiRenderer + 'a>(
    content: Element<'a, M, R>,
    thickness: f32,
    sunken: bool,
) -> Element<'a, M, R> {
    let (tl, br) = if sunken { (BEVEL_DARK, BEVEL_LIGHT) } else { (BEVEL_LIGHT, BEVEL_DARK) };
    let t = thickness.max(1.0);
    let h_bar = |c: Color| {
        container(Space::new().width(Length::Fill).height(Length::Fixed(t)))
            .width(Length::Fill)
            .height(Length::Fixed(t))
            .style(move |_| container::Style { background: Some(c.into()), ..Default::default() })
    };
    let v_bar = |c: Color| {
        container(Space::new().width(Length::Fixed(t)).height(Length::Fill))
            .width(Length::Fixed(t))
            .height(Length::Fill)
            .style(move |_| container::Style { background: Some(c.into()), ..Default::default() })
    };
    let inner = row![v_bar(tl), container(content).width(Length::Fill).height(Length::Fill), v_bar(br)]
        .width(Length::Fill)
        .height(Length::Fill);
    column![h_bar(tl), inner, h_bar(br)].width(Length::Fill).height(Length::Fill).into()
}

/// Loads the game's built-in fonts into iced's text system once, and only them (for headless unit tests: a face
/// the tests name and did not load must not come from the machine's fonts, or the goldens would differ between
/// machines).
#[cfg(test)]
pub(crate) fn load_test_fonts() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        builtin_faces().for_each(ee_iced::load_font);
        ee_iced::forget_system_fonts();
        // the toolkit's faces, for the screens' text laid out the toolkit's way (toolkit_text.rs)
        ee_base::plat_ui::font::PlatFontRegisterBuiltIn();
    });
}

/// Synthetic gradient background for unit tests (the retail textures are not in git).
#[cfg(test)]
pub(crate) fn synthetic_background(blue: u8) -> iced_core::image::Handle {
    Rgba {
        width: 64,
        height: 48,
        pixels: (0..48u32)
            .flat_map(|y| (0..64u32).flat_map(move |x| [(x * 3) as u8, (y * 4) as u8, blue, 255]))
            .collect(),
    }
    .handle()
}

/// Synthetic gold button skin of the game's 256 x 170 layout for unit tests.
#[cfg(test)]
pub(crate) fn synthetic_gold_button_skin() -> ButtonSkin {
    let mut pixels = Vec::with_capacity(256 * 170 * 4);
    for y in 0..170u32 {
        for x in 0..256u32 {
            let base: [u8; 3] = if y < 85 { [120, 100, 30] } else { [90, 60, 30] };
            let cap = !GOLD_BUTTON_MIDDLE.contains(&x);
            pixels.extend(base.iter().map(|&c| if cap { c.saturating_add(60) } else { c }));
            pixels.push(255);
        }
    }
    gold_button_skin(&Rgba { width: 256, height: 170, pixels })
}

/// Synthetic `EEGenericBack` panel skin (64 x 64) for unit tests.
#[cfg(test)]
pub(crate) fn synthetic_panel_skin() -> PanelSkin {
    synthetic_panel_skin_tinted([170, 195, 200], [210, 230, 235], [200, 205, 195])
}

/// Synthetic `EEGenericBack_gold` panel skin (64 x 64) for unit tests.
#[cfg(test)]
pub(crate) fn synthetic_gold_panel_skin() -> PanelSkin {
    synthetic_panel_skin_tinted([195, 170, 90], [235, 210, 120], [215, 185, 100])
}

#[cfg(test)]
fn synthetic_panel_skin_tinted(edge: [u8; 3], small: [u8; 3], large: [u8; 3]) -> PanelSkin {
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u32 {
        for x in 0..64u32 {
            let color = if x >= 57 {
                [edge[0], edge[1], edge[2], 255]
            } else if (49..56).contains(&x) && y < 7 {
                [small[0], small[1], small[2], 255]
            } else if x < 28 && y < 38 {
                [large[0], large[1], large[2], 255]
            } else {
                [0, 0, 0, 0]
            };
            pixels.extend_from_slice(&color);
        }
    }
    PanelSkin::cut(&Rgba { width: 64, height: 64, pixels })
}

/// Synthetic `uicontrols` sheet (128 x 128) for unit tests.
#[cfg(test)]
pub(crate) fn synthetic_control_skins() -> ControlSkins {
    let mut pixels = Vec::with_capacity(128 * 128 * 4);
    for y in 0..128u32 {
        for x in 0..128u32 {
            let cell_x = x / 20;
            let cell_y = y / 20;
            let color = match (cell_y, cell_x) {
                (0, 0 | 1) => [40, 210, 60, 255],
                (0, 2 | 3) => [40, 40, 40, 255],
                (0, 4 | 5) => [80, 220, 120, 255],
                (1, 0 | 1) => [160, 170, 175, 255],
                (1, 4 | 5) => [180, 185, 190, 255],
                (2, 4) => [200, 210, 220, 255],
                _ => [0, 0, 0, 0],
            };
            pixels.extend_from_slice(&color);
        }
    }
    control_skins(&Rgba { width: 128, height: 128, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_bevel_colors_match_the_original_iced_skins() {
        assert_eq!(BEVEL_DARK, Color::from_rgb8(89, 101, 100));
        assert_eq!(BEVEL_LIGHT, Color::from_rgb8(176, 194, 193));
    }

    /// Encodes a minimal valid uncompressed RGBA PNG of `width` x `height` filled with `rgba` (no external crate).
    fn encode_test_png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
        fn crc32(data: &[u8]) -> u32 {
            let mut crc = 0xFFFF_FFFFu32;
            for &b in data {
                crc ^= u32::from(b);
                for _ in 0..8 {
                    crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
                }
            }
            !crc
        }
        fn adler32(data: &[u8]) -> u32 {
            let (mut a, mut b) = (1u32, 0u32);
            for &byte in data {
                a = (a + u32::from(byte)) % 65521;
                b = (b + a) % 65521;
            }
            (b << 16) | a
        }
        fn chunk(tag: &[u8; 4], payload: &[u8], out: &mut Vec<u8>) {
            out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
            let start = out.len();
            out.extend_from_slice(tag);
            out.extend_from_slice(payload);
            let crc = crc32(&out[start..]);
            out.extend_from_slice(&crc.to_be_bytes());
        }

        let mut row = Vec::with_capacity(1 + (width as usize) * 4);
        row.push(0); // filter type None
        for _ in 0..width {
            row.extend_from_slice(&rgba);
        }
        let mut raw = Vec::with_capacity(row.len() * (height as usize));
        for _ in 0..height {
            raw.extend_from_slice(&row);
        }
        // Zlib wrapper with a single stored (uncompressed) deflate block
        assert!(raw.len() <= 65535);
        let len = raw.len() as u16;
        let mut zlib = vec![0x78, 0x01, 0x01];
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw);
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA

        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
        chunk(b"IHDR", &ihdr, &mut png);
        chunk(b"IDAT", &zlib, &mut png);
        chunk(b"IEND", &[], &mut png);
        png
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ee_iced_theme_test_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn sound_cache_loads_once_and_clears_on_lifecycle() {
        let mut cache = SoundCache::default();
        let mut loads = 0usize;
        let mut plays = Vec::new();

        // Unavailable manager or empty path is a safe no-op
        assert!(!cache.play_with(false, BUTTON_DOWN_SOUND, |_| 42, |_| 1));
        assert!(!cache.play_with(true, "", |_| 42, |_| 1));

        // First call loads and plays; second call hits cache
        for _ in 0..2 {
            assert!(cache.play_with(
                true,
                BUTTON_DOWN_SOUND,
                |name| {
                    loads += 1;
                    assert_eq!(name, BUTTON_DOWN_SOUND.as_bytes());
                    7
                },
                |id| {
                    plays.push(id);
                    99
                },
            ));
        }
        assert_eq!(loads, 1);
        assert_eq!(plays, vec![7, 7]);

        // A failed load (u32::MAX) does not cache or play
        assert!(!cache.play_with(true, r"sounds\missing.wav", |_| u32::MAX, |_| 1));

        // Manager teardown (manager_ready == false) clears cached sample IDs; next session reloads cleanly
        assert!(!cache.play_with(false, BUTTON_DOWN_SOUND, |_| 42, |_| 1));
        assert!(cache.play_with(
            true,
            BUTTON_DOWN_SOUND,
            |_| {
                loads += 1;
                8
            },
            |id| {
                plays.push(id);
                100
            },
        ));
        assert_eq!(loads, 2);
        assert_eq!(plays.last(), Some(&8));
    }

    #[test]
    fn resolve_and_load_4x_textures_with_2x_downsample_and_fallback() {
        let root = temp_dir("4x");
        std::fs::create_dir_all(root.join("Data/Textures")).unwrap();
        std::fs::create_dir_all(root.join("Data/Textures-4x")).unwrap();

        // Write a 2x2 red standard texture and an 8x8 green 4x texture
        std::fs::write(root.join("Data/Textures/sample.png"), encode_test_png(2, 2, [200, 10, 10, 255])).unwrap();
        std::fs::write(root.join("Data/Textures-4x/sample.png"), encode_test_png(8, 8, [10, 200, 10, 255])).unwrap();
        // Standard-only texture (missing in 4x pack)
        std::fs::write(root.join("Data/Textures/only_std.png"), encode_test_png(2, 2, [10, 10, 200, 255])).unwrap();

        // resolution 0 -> original 2x2 red
        let (p0, is4x0) = resolve_texture_path(&root, "sample", 0);
        assert!(!is4x0);
        assert!(p0.ends_with("Data/Textures/sample.png"));
        let t0 = texture_from_root(&root, "sample", 0).unwrap();
        assert_eq!((t0.width, t0.height), (2, 2));
        assert_eq!(&t0.pixels[0..4], &[200, 10, 10, 255]);

        // resolution 4 -> full 8x8 green from Textures-4x
        let (p4, is4x4) = resolve_texture_path(&root, "sample", 4);
        assert!(is4x4);
        assert!(p4.ends_with("Data/Textures-4x/sample.png"));
        let t4 = texture_from_root(&root, "sample", 4).unwrap();
        assert_eq!((t4.width, t4.height), (8, 8));
        assert_eq!(&t4.pixels[0..4], &[10, 200, 10, 255]);

        // resolution 2 -> downsampled 4x4 green from Textures-4x
        let t2 = texture_from_root(&root, "sample", 2).unwrap();
        assert_eq!((t2.width, t2.height), (4, 4));
        assert_eq!(&t2.pixels[0..4], &[10, 200, 10, 255]);

        // resolution 4 on missing 4x texture -> falls back cleanly to Data/Textures
        let (pf, is4xf) = resolve_texture_path(&root, "only_std", 4);
        assert!(!is4xf);
        assert!(pf.ends_with("Data/Textures/only_std.png"));
        let tf = texture_from_root(&root, "only_std", 4).unwrap();
        assert_eq!((tf.width, tf.height), (2, 2));
        assert_eq!(&tf.pixels[0..4], &[10, 10, 200, 255]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn theme_config_defaults_and_partial_json_override() {
        let def = ThemeConfig::default();
        assert_eq!(def.gold_button_texture, GOLD_BUTTON_TEXTURE);
        assert_eq!(def.gold_button_middle, GOLD_BUTTON_MIDDLE);
        assert_eq!(def.button_down_sound, BUTTON_DOWN_SOUND);
        assert_eq!(def.primary_font, "Liberation Sans");
        assert!(!def.cjk_fallback_fonts.is_empty());

        let custom = ThemeConfig::from_json(
            r#"{
                "gold_button_texture": "custom_gold",
                "gold_button_middle": [80, 150],
                "button_focus_color": [255, 180, 0],
                "button_down_sound": "sounds\\custom_click.wav",
                "cjk_fallback_fonts": ["Data/Fonts/my_cjk.ttf"]
            }"#,
        )
        .expect("valid partial json");
        assert_eq!(custom.gold_button_texture, "custom_gold");
        assert_eq!(custom.gold_button_middle, 80..150);
        assert_eq!(custom.button_focus_color, [255, 180, 0, 255]);
        assert_eq!(custom.button_down_sound, r"sounds\custom_click.wav");
        assert_eq!(custom.cjk_fallback_fonts, vec!["Data/Fonts/my_cjk.ttf".to_owned()]);
        // Unspecified fields retain defaults
        assert_eq!(custom.generic_back_texture, GENERIC_BACK_TEXTURE);
        assert_eq!(custom.primary_font, "Liberation Sans");

        // Invalid JSON, invalid field types, and unknown fields return Err
        assert!(ThemeConfig::from_json("not json").is_err());
        assert!(ThemeConfig::from_json(r#"{"gold_button_middle": [1]}"#).is_err());
        assert!(ThemeConfig::from_json(r#"{"button_focus_color": [999, 0, 0]}"#).is_err());
        assert!(
            ThemeConfig::from_json(r#"{"unknown_theme_field": 123}"#).is_err(),
            "unknown JSON fields must be rejected by deny_unknown_fields"
        );
        assert!(
            ThemeConfig::from_json(r#"{"gold_button_tex": "typo"}"#).is_err(),
            "typos in override field names must return Err"
        );

        // Missing file returns default cleanly; valid file overrides; corrupt or unknown-field file fails loudly
        let missing = ThemeConfig::load_from_path(Path::new("/nonexistent/ee_ui_theme.json")).expect("missing ok");
        assert_eq!(missing, def);

        let root = temp_dir("theme_files");
        let valid_path = root.join("valid_theme.json");
        std::fs::write(&valid_path, br#"{"primary_font": "Custom Font"}"#).unwrap();
        let loaded = ThemeConfig::load_from_path(&valid_path).expect("valid override file");
        assert_eq!(loaded.primary_font, "Custom Font");

        let unknown_path = root.join("unknown_field_theme.json");
        std::fs::write(&unknown_path, br#"{"not_a_real_field": true}"#).unwrap();
        assert!(ThemeConfig::load_from_path(&unknown_path).is_err());

        let bad = root.join("ui_theme.json");
        std::fs::write(&bad, b"{not valid json").unwrap();
        assert!(ThemeConfig::load_from_path(&bad).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cjk_locale_parsing_and_font_discovery() {
        assert_eq!(CjkLocale::from_lang_tag("ko"), Some(CjkLocale::Korean));
        assert_eq!(CjkLocale::from_lang_tag("ko-KR"), Some(CjkLocale::Korean));
        assert_eq!(CjkLocale::from_lang_tag("zh-CN"), Some(CjkLocale::SimplifiedChinese));
        assert_eq!(CjkLocale::from_lang_tag("zh_Hans"), Some(CjkLocale::SimplifiedChinese));
        assert_eq!(CjkLocale::from_lang_tag("zh-TW"), Some(CjkLocale::TraditionalChinese));
        assert_eq!(CjkLocale::from_lang_tag("zh-Hant"), Some(CjkLocale::TraditionalChinese));
        assert_eq!(CjkLocale::from_lang_tag("zh-HK"), Some(CjkLocale::TraditionalChinese));
        assert_eq!(CjkLocale::from_lang_tag("en-US"), None);

        assert_eq!(CjkLocale::from_win32_lang_id(0x0412), Some(CjkLocale::Korean));
        assert_eq!(CjkLocale::from_win32_lang_id(0x0804), Some(CjkLocale::SimplifiedChinese));
        assert_eq!(CjkLocale::from_win32_lang_id(0x0404), Some(CjkLocale::TraditionalChinese));
        assert_eq!(CjkLocale::from_win32_lang_id(0x0409), None);

        // Discovery loads ONLY open-license Data/Fonts candidates under `root`, never host OS font paths, and only
        // the locale's region subset
        let root = temp_dir("cjk");
        assert!(discover_cjk_fonts(&root, &ThemeConfig::default(), Some(CjkLocale::Korean)).is_empty());
        let font_file = root.join("Data/Fonts/NotoSansKR-Regular.otf");
        std::fs::create_dir_all(font_file.parent().unwrap()).unwrap();
        std::fs::write(&font_file, b"fake-otf").unwrap();
        std::fs::write(root.join("Data/Fonts/NotoSansSC-Regular.otf"), b"fake-otf").unwrap();
        let found = discover_cjk_fonts(&root, &ThemeConfig::default(), Some(CjkLocale::Korean));
        assert_eq!(found, vec![font_file]);
        assert_eq!(CjkLocale::TraditionalChinese.region(), "TC");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cjk_locale_without_its_font_is_a_visible_error() {
        // a Korean or Chinese player without the CJK fonts would read boxes: the load fails and names the files
        let root = temp_dir("cjk-missing");
        for locale in [CjkLocale::Korean, CjkLocale::SimplifiedChinese, CjkLocale::TraditionalChinese] {
            let err = load_cjk_fallback_fonts(&root, &ThemeConfig::default(), locale).unwrap_err();
            assert!(err.contains(locale.name()), "{err}");
            assert!(err.contains(&format!("NotoSans{}-Regular.otf", locale.region())), "{err}");
            assert!(err.contains("fetch_data.py"), "{err}");
        }
        // a file that is not a font is an error too, not a silent skip
        let bad = root.join("Data/Fonts/NotoSansKR-Regular.otf");
        std::fs::create_dir_all(bad.parent().unwrap()).unwrap();
        std::fs::write(&bad, b"not a font").unwrap();
        let err = load_cjk_fallback_fonts(&root, &ThemeConfig::default(), CjkLocale::Korean).unwrap_err();
        assert!(err.contains("no font face"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn map_backdrop_draws_unclamped_ubfull_overhang() {
        // 4x4 image: columns 0..3 and rows 0..3 are black, while the final column (x=3) and final row (y=3)
        // are bright red. UIBFull maps texels 0..=3 (width 3) onto a 12x12 window (drawn size 16x16, clipped
        // to 12x12), so the rightmost/bottommost texel center (3.5) lies past the window edge (x=14 > 12).
        // Previously, wrapping `iced_widget::image` in `container(...).width(12)` clamped the image to 12x12,
        // pulling the bright red texel onto x=10..11 (R >= 180). With direct `MapBackdropWidget` drawing,
        // pixel (11, 5) samples at tex_x = 11.5 * 3 / 12 = 2.875 (mostly black texel 2, R < 128).
        let mut pixels = Vec::with_capacity(4 * 4 * 4);
        for y in 0..4u32 {
            for x in 0..4u32 {
                if x == 3 || y == 3 {
                    pixels.extend_from_slice(&[255, 0, 0, 255]);
                } else {
                    pixels.extend_from_slice(&[0, 0, 0, 255]);
                }
            }
        }
        let backdrop = MapBackdrop { handle: Rgba { width: 4, height: 4, pixels }.handle(), width: 4, height: 4 };
        let win = Size::new(12.0, 12.0);
        let rect = map_backdrop_rect(4, 4, Rectangle::new(iced_core::Point::ORIGIN, win));
        assert_eq!(rect.x, 0.0);
        assert_eq!(rect.y, 0.0);
        assert!((rect.width - 16.0).abs() < 1e-4);
        assert!((rect.height - 16.0).abs() < 1e-4);

        use iced_core::renderer::Headless;
        let mut renderer = iced_tiny_skia::Renderer::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
        let mut elem: Element<'_, (), iced_tiny_skia::Renderer> = map_backdrop(&backdrop, win);
        let mut tree = iced_core::widget::Tree::new(&elem);
        let node = elem.as_widget_mut().layout(&mut tree, &renderer, &iced_core::layout::Limits::new(Size::ZERO, win));
        let viewport = Rectangle::with_size(win);
        elem.as_widget().draw(
            &tree,
            &mut renderer,
            &iced_core::Theme::Dark,
            &iced_core::renderer::Style { text_color: Color::WHITE },
            iced_core::Layout::new(&node),
            iced_core::mouse::Cursor::Unavailable,
            &viewport,
        );
        let rgba = renderer.screenshot(iced_core::Size::new(12, 12), 1.0, Color::BLACK);
        let px = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 12 + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        };
        // Center of the 12x12 window is purely black (texels 0..2).
        assert_eq!(px(4, 4)[0], 0);
        // Rightmost pixel x=11, y=5 samples at tex_x = 2.875 (between black texel 2 at 2.5 and red texel 3 at 3.5 -> ~37.5% red).
        // If container had clamped the image to 12x12, tex_x would be 11.5 * 4 / 12 = 3.833 -> 100% red (255).
        assert!(px(11, 5)[0] < 160, "right edge pixel should not be clamped to full red: {:?}", px(11, 5));
        assert!(px(5, 11)[0] < 160, "bottom edge pixel should not be clamped to full red: {:?}", px(5, 11));
    }
}

#[cfg(test)]
#[path = "font_audit_tests.rs"]
mod font_audit_tests;
