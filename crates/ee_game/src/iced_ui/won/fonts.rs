//! The WON lobby's fonts for the iced lobby screens: the six named fonts of the lobby's resource file
//! (`_LobbyResource.cfg`'s `Font: DefaultFont Tahoma,Plain,10` ... for each translation), taken out of the `.cfg`
//! files once into this table (the game never parses a `.cfg` for its look; `lobby_fonts_match_the_resource_files`
//! keeps the table equal to the files), and the pixel size the lobby's platform font makes of a point size
//! (`ee_won_gui::platfont`: the point size as GDI's character height at 96 dpi, times the surface's pixel scale).
//!
//! Which control draws with which font is the lobby's screens': the game label and the column headings
//! `BoldFont` (`RoomLabelCtrl.cfg`, `PlayerOptionsCtrl.cfg`, `GameOptionsCtrl.cfg`), the push and option buttons
//! and the option tabs `MediumFont` (`_LobbySkin.cfg`), everything else `DefaultFont` (`_LobbySkin.cfg`
//! `SetDefaultFont`).

/// The lobby resource file's named fonts the iced lobby screens draw with (their place in the file's six:
/// `DefaultFont`, `BoldFont`, `TitleFont`, `MediumFont`, `LargeFont`, `HugeFont`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyFontId {
    Default = 0,
    Bold = 1,
    Medium = 3,
}

/// The face a lobby font names: Tahoma (the built-in Liberation Sans draws it), or a CJK face (the CJK fallback
/// font draws it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyFace {
    Tahoma,
    MalgunGothic,
    MicrosoftYaHei,
}

/// One named font: face, weight and point size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobbyFont {
    pub face: LobbyFace,
    pub bold: bool,
    pub points: i32,
}

impl LobbyFont {
    /// The font's pixel size on a surface drawn at `scale` (`EeWonPlatFont::new` / `for_scale`: `MulDiv(points, 96,
    /// 72)`, times the scale, rounded).
    pub fn px(&self, scale: f32) -> u32 {
        let base = points_to_px(self.points);
        if scale == 1.0 {
            return base.max(1) as u32;
        }
        ((base as f32 * scale + 0.5).floor() as i32).max(1) as u32
    }
}

/// A point size as GDI's character height at 96 dpi (`MulDiv(points, 96, 72)`, rounded half away from zero, as
/// `ee_won_gui::platfont` sizes the lobby's fonts).
fn points_to_px(points: i32) -> i32 {
    let p = points as i64 * 96;
    ((if p >= 0 { p + 36 } else { p - 36 }) / 72) as i32
}

/// A translation's six fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobbyFonts {
    pub language: &'static str,
    fonts: [LobbyFont; 6],
}

impl LobbyFonts {
    /// The font `id`.
    pub fn get(&self, id: LobbyFontId) -> LobbyFont {
        self.fonts[id as usize]
    }

    /// The six fonts in the resource file's order.
    #[cfg(test)]
    pub fn all(&self) -> [LobbyFont; 6] {
        self.fonts
    }

    /// The fonts of the lobby translation `language` (the folder name, `en`, `pt-BR`, `zh-TW`); English for a
    /// language without a lobby translation (`zh-CN` takes `zh-TW`'s, the one Chinese lobby).
    pub fn for_language(language: &str) -> LobbyFonts {
        let language = if language.eq_ignore_ascii_case("zh-CN") { "zh-TW" } else { language };
        LOBBY_FONTS.iter().find(|f| f.language.eq_ignore_ascii_case(language)).copied().unwrap_or(LOBBY_FONTS[0])
    }

    /// The fonts of the installed translation (the language of the game's resource strings, else the system's).
    pub fn installed() -> LobbyFonts {
        let strings = ee_base::util::strings::ee_util_resource_strings_language() as u32;
        let lang = if strings != 0 { strings } else { ee_base::util::system::ee_util_os_language() as u32 };
        LobbyFonts::for_language(language_of(lang))
    }
}

/// A Win32 LANGID's lobby translation folder.
pub fn language_of(lang_id: u32) -> &'static str {
    let (primary, sub) = (lang_id & 0x3ff, (lang_id >> 10) & 0x3f);
    match primary {
        0x07 => "de",
        0x0a => "es",
        0x0c => "fr",
        0x10 => "it",
        0x12 => "ko",
        0x15 => "pl",
        0x16 => "pt-BR",
        0x19 => "ru",
        0x04 if matches!(sub, 0x01 | 0x03 | 0x05) => "zh-TW",
        0x04 => "zh-CN",
        _ => "en",
    }
}

const fn font(face: LobbyFace, bold: bool, points: i32) -> LobbyFont {
    LobbyFont { face, bold, points }
}

const fn tahoma(medium: i32, large: i32) -> [LobbyFont; 6] {
    use LobbyFace::Tahoma as T;
    [
        font(T, false, 10),
        font(T, true, 10),
        font(T, true, 12),
        font(T, true, medium),
        font(T, true, large),
        font(T, true, 24),
    ]
}

const fn cjk(face: LobbyFace, large: i32) -> [LobbyFont; 6] {
    [
        font(face, false, 9),
        font(face, true, 9),
        font(face, true, 12),
        font(face, true, 10),
        font(face, true, large),
        font(face, true, 24),
    ]
}

/// Each translation's `Font:` entries (`src/Empire Earth/Language/WONLobby/<language>/_LobbyResource.cfg`), in
/// the file's order (`DefaultFont` .. `HugeFont`); English first (the fallback).
pub const LOBBY_FONTS: [LobbyFonts; 10] = [
    LobbyFonts { language: "en", fonts: tahoma(11, 16) },
    LobbyFonts { language: "de", fonts: tahoma(10, 13) },
    LobbyFonts { language: "es", fonts: tahoma(10, 13) },
    LobbyFonts { language: "fr", fonts: tahoma(9, 14) },
    LobbyFonts { language: "it", fonts: tahoma(10, 14) },
    LobbyFonts { language: "ko", fonts: cjk(LobbyFace::MalgunGothic, 14) },
    LobbyFonts { language: "pl", fonts: tahoma(11, 14) },
    LobbyFonts { language: "pt-BR", fonts: tahoma(10, 14) },
    LobbyFonts { language: "ru", fonts: tahoma(10, 13) },
    LobbyFonts { language: "zh-TW", fonts: cjk(LobbyFace::MicrosoftYaHei, 16) },
];

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod tests;
