//! Shared menu theme configuration, asset loaders, UI sound playback, CJK font discovery,
//! and layout helpers for iced menu screens (`docs/progress/iced-migration-plan.md`).
//!
//! Textures, 9-slice margins, colours, sounds and fonts follow the game's UI database
//! (`dbuiforms.csv`, `dbuiback.csv`, `dbuicontrols.csv`), consolidated into [`ThemeConfig`]
//! (loadable from `Data/ui_theme.json` with built-in defaults).

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
#[cfg(not(test))]
use std::sync::Mutex;
use std::sync::OnceLock;

use ee_iced::{ButtonSkin, ComboSkin, Element, FlatButtonSkin, PanelSkin, Rgba, SliderSkin, ToggleSkin, UiRenderer};
use iced_core::{Color, Font, Length, Rectangle, Size};
use iced_widget::{column, container, row, text, Space};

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
            cjk_fallback_fonts: vec![
                "Data/Fonts/NotoSansCJK-Regular.ttc".to_owned(),
                "Data/Fonts/NotoSansKR-Regular.ttf".to_owned(),
                "Data/Fonts/NotoSansSC-Regular.ttf".to_owned(),
                "Data/Fonts/NotoSansTC-Regular.ttf".to_owned(),
                "Data/Fonts/cjk.ttc".to_owned(),
                "Data/Fonts/cjk.ttf".to_owned(),
            ],
        }
    }
}

impl ThemeConfig {
    /// Parses a JSON object overriding any subset of [`ThemeConfig::default()`].
    pub fn from_json(json: &str) -> Result<Self, String> {
        let val: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("invalid theme json: {e}"))?;
        let obj = val.as_object().ok_or_else(|| "theme json must be an object".to_owned())?;
        let mut cfg = ThemeConfig::default();

        let read_str = |key: &str| -> Result<Option<String>, String> {
            match obj.get(key) {
                None => Ok(None),
                Some(v) => v.as_str().map(|s| Some(s.to_owned())).ok_or_else(|| format!("{key}: expected string")),
            }
        };
        let read_f32 = |key: &str| -> Result<Option<f32>, String> {
            match obj.get(key) {
                None => Ok(None),
                Some(v) => v.as_f64().map(|n| Some(n as f32)).ok_or_else(|| format!("{key}: expected number")),
            }
        };
        let read_range = |key: &str| -> Result<Option<Range<u32>>, String> {
            match obj.get(key) {
                None => Ok(None),
                Some(v) => {
                    let arr = v.as_array().ok_or_else(|| format!("{key}: expected [start, end]"))?;
                    if arr.len() != 2 {
                        return Err(format!("{key}: expected 2 elements"));
                    }
                    let start = arr[0].as_u64().ok_or_else(|| format!("{key}[0]: expected u32"))? as u32;
                    let end = arr[1].as_u64().ok_or_else(|| format!("{key}[1]: expected u32"))? as u32;
                    Ok(Some(start..end))
                }
            }
        };
        let read_rgba = |key: &str| -> Result<Option<[u8; 4]>, String> {
            match obj.get(key) {
                None => Ok(None),
                Some(v) => {
                    let arr = v.as_array().ok_or_else(|| format!("{key}: expected [r, g, b] or [r, g, b, a]"))?;
                    if arr.len() != 3 && arr.len() != 4 {
                        return Err(format!("{key}: expected 3 or 4 channel values"));
                    }
                    let mut out = [0u8, 0, 0, 255];
                    for (i, item) in arr.iter().enumerate() {
                        let n = item.as_u64().ok_or_else(|| format!("{key}[{i}]: expected 0..=255"))?;
                        out[i] = u8::try_from(n).map_err(|_| format!("{key}[{i}]: out of u8 range"))?;
                    }
                    Ok(Some(out))
                }
            }
        };

        if let Some(w) = read_f32("design_width")? {
            cfg.design_width = w;
        }
        if let Some(h) = read_f32("design_height")? {
            cfg.design_height = h;
        }
        if let Some(s) = read_str("gold_button_texture")? {
            cfg.gold_button_texture = s;
        }
        if let Some(s) = read_str("generic_back_texture")? {
            cfg.generic_back_texture = s;
        }
        if let Some(s) = read_str("generic_back_gold_texture")? {
            cfg.generic_back_gold_texture = s;
        }
        if let Some(s) = read_str("ui_controls_texture")? {
            cfg.ui_controls_texture = s;
        }
        if let Some(r) = read_range("gold_button_middle")? {
            cfg.gold_button_middle = r;
        }
        if let Some(r) = read_range("gold_button_normal_rows")? {
            cfg.gold_button_normal_rows = r;
        }
        if let Some(r) = read_range("gold_button_pressed_rows")? {
            cfg.gold_button_pressed_rows = r;
        }
        if let Some(s) = read_str("button_down_sound")? {
            cfg.button_down_sound = s;
        }
        if let Some(c) = read_rgba("button_text_color")? {
            cfg.button_text_color = c;
        }
        if let Some(c) = read_rgba("button_focus_color")? {
            cfg.button_focus_color = c;
        }
        if let Some(c) = read_rgba("help_bg_color")? {
            cfg.help_bg_color = c;
        }
        if let Some(c) = read_rgba("help_text_color")? {
            cfg.help_text_color = c;
        }
        if let Some(c) = read_rgba("control_border_color")? {
            cfg.control_border_color = c;
        }
        if let Some(s) = read_str("primary_font")? {
            cfg.primary_font = s;
        }
        if let Some(v) = obj.get("cjk_fallback_fonts") {
            let arr = v.as_array().ok_or_else(|| "cjk_fallback_fonts: expected array of strings".to_owned())?;
            let mut list = Vec::with_capacity(arr.len());
            for (i, item) in arr.iter().enumerate() {
                let s = item.as_str().ok_or_else(|| format!("cjk_fallback_fonts[{i}]: expected string"))?;
                list.push(s.to_owned());
            }
            cfg.cjk_fallback_fonts = list;
        }

        Ok(cfg)
    }

    /// Reads and parses a theme JSON file from `path`.
    pub fn try_load_from_path(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_json(&text)
    }

    /// Loads a theme JSON file if present and valid, else returns [`ThemeConfig::default()`].
    pub fn load_from_path(path: &Path) -> Self {
        Self::try_load_from_path(path).unwrap_or_default()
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

/// Returns the active process-wide [`ThemeConfig`] (loaded once from [`THEME_CONFIG_PATH`] if present).
pub fn active_theme() -> &'static ThemeConfig {
    static THEME: OnceLock<ThemeConfig> = OnceLock::new();
    THEME.get_or_init(|| ThemeConfig::load_from_path(Path::new(THEME_CONFIG_PATH)))
}

// =====================================================================================================================
// UI Click Sound Playback (mButtonDownSound, sounds\button3.wav)
// =====================================================================================================================

/// Caches loaded UI sound sample IDs per `(sound_manager_handle, sound_path)` so button clicks
/// only load `sounds\button3.wav` once and play without blocking the graphics thread.
#[derive(Default)]
pub struct SoundCache {
    samples: HashMap<(usize, String), u32>,
}

impl SoundCache {
    const NONE: u32 = u32::MAX;

    /// Plays `sound_path` on `manager` using `load_fn` (on cache miss) and `play_fn`.
    /// Returns `true` if a valid sample was dispatched to `play_fn`.
    pub fn play_with(
        &mut self,
        manager: usize,
        sound_path: &str,
        mut load_fn: impl FnMut(usize, &[u8]) -> u32,
        mut play_fn: impl FnMut(usize, u32) -> u32,
    ) -> bool {
        if manager == 0 || sound_path.is_empty() {
            return false;
        }
        let key = (manager, sound_path.to_owned());
        let sample_id = if let Some(&cached) = self.samples.get(&key) {
            cached
        } else {
            let loaded = load_fn(manager, sound_path.as_bytes());
            if loaded == Self::NONE {
                return false;
            }
            self.samples.insert(key, loaded);
            loaded
        };
        play_fn(manager, sample_id) != Self::NONE
    }
}

/// Plays a UI sound effect by relative path (e.g. `sounds\button3.wav`) on the UI thread via `ee_audio`.
/// Safe no-op if `gSoundManager` is not initialized or under unit tests.
pub fn play_ui_sound(sound_path: &str) -> bool {
    #[cfg(test)]
    {
        let _ = sound_path;
        false
    }
    #[cfg(not(test))]
    {
        static CACHE: OnceLock<Mutex<SoundCache>> = OnceLock::new();
        let manager = crate::gamecpp::globals::get!(gSoundManager) as usize;
        let cache = CACHE.get_or_init(|| Mutex::new(SoundCache::default()));
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        guard.play_with(
            manager,
            sound_path,
            |m, name| ee_audio::sound::managerobj::ee_sound_manager_load(m, name, 0, 1),
            |m, id| ee_audio::sound::managerobj::ee_sound_manager_play(m, id, 1.0, 0.0, 1.0, false),
        )
    }
}

/// Plays the configured button click sound (`mButtonDownSound`, defaulting to `sounds\button3.wav`).
pub fn play_button_click_sound() -> bool {
    play_ui_sound(&active_theme().button_down_sound)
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

/// Returns candidate system CJK font paths ordered by `locale` preference.
pub fn system_cjk_font_candidates(locale: Option<CjkLocale>) -> Vec<PathBuf> {
    let ko: &[&str] = &[
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
        "/usr/share/fonts/truetype/unfonts-core/UnDotum.ttf",
        "/System/Library/Fonts/AppleSDGothicNeo.ttc",
        r"C:\Windows\Fonts\malgun.ttf",
        r"C:\Windows\Fonts\gulim.ttc",
    ];
    let zh_cn: &[&str] = &[
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    let zh_tw: &[&str] = &[
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        r"C:\Windows\Fonts\msjh.ttc",
        r"C:\Windows\Fonts\mingliu.ttc",
    ];
    let fallback: &[&str] =
        &["/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf", "/Library/Fonts/Arial Unicode.ttf"];

    let groups: [&[&str]; 4] = match locale {
        Some(CjkLocale::Korean) => [ko, zh_cn, zh_tw, fallback],
        Some(CjkLocale::TraditionalChinese) => [zh_tw, zh_cn, ko, fallback],
        Some(CjkLocale::SimplifiedChinese) | None => [zh_cn, zh_tw, ko, fallback],
    };

    let mut out = Vec::new();
    for group in groups {
        for &p in group {
            let pb = PathBuf::from(p);
            if !out.contains(&pb) {
                out.push(pb);
            }
        }
    }
    out
}

/// Discovers existing CJK fallback font files from `root` (`config.cjk_fallback_fonts` first) and system font paths.
pub fn discover_cjk_fonts(root: &Path, config: &ThemeConfig, locale: Option<CjkLocale>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for rel in &config.cjk_fallback_fonts {
        let p = Path::new(rel);
        let candidate = if p.is_absolute() { p.to_path_buf() } else { root.join(p) };
        if candidate.is_file() && !found.contains(&candidate) {
            found.push(candidate);
        }
    }
    for candidate in system_cjk_font_candidates(locale) {
        if candidate.is_file() && !found.contains(&candidate) {
            found.push(candidate);
        }
    }
    found
}

/// Loads up to `max_fonts` discovered CJK fallback fonts into iced's text system (`cosmic-text` fontdb).
/// Returns the number of font files loaded.
pub fn load_cjk_fallback_fonts(
    root: &Path,
    config: &ThemeConfig,
    locale: Option<CjkLocale>,
    max_fonts: usize,
) -> usize {
    let mut loaded = 0usize;
    for path in discover_cjk_fonts(root, config, locale).into_iter().take(max_fonts) {
        if let Ok(bytes) = std::fs::read(&path) {
            if ee_iced::load_font_owned(bytes) {
                loaded += 1;
            }
        }
    }
    loaded
}

/// Loads the game's built-in Liberation Sans faces, Liberation Serif faces (if present in `fonts/`),
/// and any discovered CJK fallback fonts into iced.
pub fn load_runtime_fonts() {
    for face in ee_base::plat_ui::font::builtin_sans() {
        ee_iced::load_font(face);
    }
    for rel in [
        "fonts/LiberationSerif-Regular.ttf",
        "fonts/LiberationSerif-Bold.ttf",
        "Data/Fonts/LiberationSerif-Regular.ttf",
        "Data/Fonts/LiberationSerif-Bold.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(rel) {
            let _ = ee_iced::load_font_owned(bytes);
        }
    }
    let locale = {
        let strings = ee_base::util::strings::ee_util_resource_strings_language() as u32;
        let os = ee_base::util::system::ee_util_os_language() as u32;
        let lang = if strings != 0 { strings } else { os };
        CjkLocale::from_win32_lang_id(lang)
    };
    let _ = load_cjk_fallback_fonts(Path::new("."), active_theme(), locale, 2);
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
    pub radio: ToggleSkin,
    pub slider: SliderSkin,
    pub combo: ComboSkin,
}

/// Border colour of toolkit framed controls (buttons, sliders, combo boxes).
pub const CONTROL_BORDER_COLOR: Color = Color::from_rgb8(170, 185, 190);

/// Builds [`ControlSkins`] from a loaded `uicontrols.png` (128 x 128, or 2x/4x upscaled multiples).
pub fn control_skins(sheet: &Rgba) -> ControlSkins {
    let font = sans(iced_core::font::Weight::Normal);
    let s = if sheet.width >= 128 && sheet.width.is_multiple_of(128) { sheet.width / 128 } else { 1 };
    let cell = |x0: u32, x1: u32, y0: u32, y1: u32| sheet.cut(x0 * s..x1 * s, y0 * s..y1 * s).handle();
    ControlSkins {
        checkbox: ToggleSkin {
            checked: cell(0, 20, 0, 20),
            checked_pressed: cell(20, 40, 0, 20),
            unchecked: cell(40, 60, 0, 20),
            unchecked_pressed: cell(60, 80, 0, 20),
            font,
            text_size: 14.0,
            text_color: Color::WHITE,
            focus_color: BUTTON_FOCUS_COLOR,
            icon_size: 18.0,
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
            icon_size: 18.0,
            gap: 4.0,
        },
        slider: SliderSkin {
            thumb: cell(80, 100, 40, 60),
            track_background: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
            border_color: CONTROL_BORDER_COLOR,
        },
        combo: ComboSkin {
            arrow: cell(80, 100, 20, 40),
            arrow_pressed: cell(100, 120, 20, 40),
            background: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
            menu_background: Color::from_rgba(0.05, 0.05, 0.05, 0.94),
            hover_background: Color::from_rgba(0.22, 0.28, 0.34, 0.92),
            border_color: CONTROL_BORDER_COLOR,
            font,
            text_size: 14.0,
            text_color: Color::WHITE,
            focus_color: BUTTON_FOCUS_COLOR,
        },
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

/// Scales a fractional `[left, top, right, bottom]` rectangle (0.0..=1.0 of form size) to `size`.
pub fn scale_frac_rect(rect: [f32; 4], size: Size) -> Rectangle {
    let [x0, y0, x1, y1] = rect;
    Rectangle {
        x: x0 * size.width,
        y: y0 * size.height,
        width: (x1 - x0) * size.width,
        height: (y1 - y0) * size.height,
    }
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

/// A tooltip/help banner styled like the toolkit's `*_tool_tips` control.
pub fn help_banner<'a, M: 'a, R: UiRenderer + 'a>(help: &str, sx: f32, sy: f32) -> Element<'a, M, R> {
    container(text(help.to_owned()).size(11.0 * sy).font(sans(iced_core::font::Weight::Normal)).color(HELP_TEXT_COLOR))
        .padding([1.0 * sy, 4.0 * sx])
        .style(|_| container::Style { background: Some(HELP_BG_COLOR.into()), ..Default::default() })
        .into()
}

/// Loads the game's built-in fonts into iced's text system once (for headless unit tests).
#[cfg(test)]
pub(crate) fn load_test_fonts() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        for face in ee_base::plat_ui::font::builtin_sans() {
            ee_iced::load_font(face);
        }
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
    fn sound_cache_loads_once_per_manager_and_handles_missing_manager() {
        let mut cache = SoundCache::default();
        let mut loads = 0usize;
        let mut plays = Vec::new();

        // Null manager (0) or empty path is a safe no-op
        assert!(!cache.play_with(0, BUTTON_DOWN_SOUND, |_, _| 42, |_, _| 1));
        assert!(!cache.play_with(0x1000, "", |_, _| 42, |_, _| 1));

        // First call loads and plays; second call hits cache
        for _ in 0..2 {
            assert!(cache.play_with(
                0x1000,
                BUTTON_DOWN_SOUND,
                |_, name| {
                    loads += 1;
                    assert_eq!(name, BUTTON_DOWN_SOUND.as_bytes());
                    7
                },
                |mgr, id| {
                    plays.push((mgr, id));
                    99
                },
            ));
        }
        assert_eq!(loads, 1);
        assert_eq!(plays, vec![(0x1000, 7), (0x1000, 7)]);

        // A failed load (u32::MAX) does not cache or play
        assert!(!cache.play_with(0x1000, r"sounds\missing.wav", |_, _| u32::MAX, |_, _| 1));

        // Different manager handle reloads cleanly
        assert!(cache.play_with(
            0x2000,
            BUTTON_DOWN_SOUND,
            |_, _| {
                loads += 1;
                8
            },
            |mgr, id| {
                plays.push((mgr, id));
                100
            },
        ));
        assert_eq!(loads, 2);
        assert_eq!(plays.last(), Some(&(0x2000, 8)));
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

        // Invalid JSON and invalid field types return Err
        assert!(ThemeConfig::from_json("not json").is_err());
        assert!(ThemeConfig::from_json(r#"{"gold_button_middle": [1]}"#).is_err());
        assert!(ThemeConfig::from_json(r#"{"button_focus_color": [999, 0, 0]}"#).is_err());

        // Missing file falls back cleanly to defaults
        let missing = ThemeConfig::load_from_path(Path::new("/nonexistent/ee_ui_theme.json"));
        assert_eq!(missing, def);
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

        // Discovery puts Data/Fonts candidates from ThemeConfig first when present
        let root = temp_dir("cjk");
        let font_file = root.join("Data/Fonts/NotoSansKR-Regular.ttf");
        std::fs::create_dir_all(font_file.parent().unwrap()).unwrap();
        std::fs::write(&font_file, b"fake-ttf").unwrap();
        let found = discover_cjk_fonts(&root, &ThemeConfig::default(), Some(CjkLocale::Korean));
        assert_eq!(found.first(), Some(&font_file));

        let _ = std::fs::remove_dir_all(&root);
    }
}
