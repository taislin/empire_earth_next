//! Shared menu theme constants, asset loaders and layout helpers for iced menu screens
//! (`docs/progress/iced-migration-plan.md`).
//!
//! Textures, 9-slice margins, colours and fonts follow the game's UI database (`dbuiforms.csv`, `dbuiback.csv`,
//! `dbuicontrols.csv`). Button click sound playback (`BUTTON_DOWN_SOUND`) is deferred until a safe sound-play
//! wrapper is exposed outside `gamecpp`/`ee_ui`.

use std::ops::Range;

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
/// Playback is deferred until a safe sound-play wrapper is exposed on the sound manager.
pub const BUTTON_DOWN_SOUND: &str = r"sounds\button3.wav";

/// Standard menu colours (`dbuicontrols.csv`).
pub const BUTTON_TEXT_COLOR: Color = Color::WHITE;
pub const BUTTON_FOCUS_COLOR: Color = Color::from_rgb8(236, 201, 8);
pub const HELP_BG_COLOR: Color = Color::from_rgb8(233, 218, 187);
pub const HELP_TEXT_COLOR: Color = Color::BLACK;

/// Liberation Sans (the game's Tahoma) in a weight.
pub fn sans(weight: iced_core::font::Weight) -> Font {
    Font { family: iced_core::font::Family::Name("Liberation Sans"), weight, ..Font::DEFAULT }
}

/// Loads `Data/Textures/<name>.png` (the data root being the working directory).
pub fn texture(name: &str) -> Result<Rgba, String> {
    let path = format!("Data/Textures/{name}.png");
    let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    let png =
        ee_base::png::png_to_texture(&[&bytes]).map_err(|e| format!("{path}: {}", String::from_utf8_lossy(&e.0)))?;
    let frame = png.frames.first().ok_or_else(|| format!("{path}: no frame"))?;
    Ok(match frame.channels {
        4 => Rgba { width: frame.width, height: frame.height, pixels: frame.pixels.clone() },
        _ => Rgba::from_rgb(frame.width, frame.height, &frame.pixels),
    })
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

/// Builds the gold menu [`ButtonSkin`] from a loaded `eegenericbutton_gold` texture.
pub fn gold_button_skin(button: &Rgba) -> ButtonSkin {
    ButtonSkin {
        normal: ee_iced::skin::Slices::cut(button, GOLD_BUTTON_MIDDLE, GOLD_BUTTON_NORMAL_ROWS),
        pressed: ee_iced::skin::Slices::cut(button, GOLD_BUTTON_MIDDLE, GOLD_BUTTON_PRESSED_ROWS),
        font: sans(iced_core::font::Weight::Bold),
        text_size: 22.0,
        text_color: BUTTON_TEXT_COLOR,
        focus_color: BUTTON_FOCUS_COLOR,
    }
}

/// Loads [`GOLD_BUTTON_TEXTURE`] and cuts it into a [`ButtonSkin`].
pub fn load_gold_button_skin() -> Result<ButtonSkin, String> {
    let button = texture(GOLD_BUTTON_TEXTURE)?;
    Ok(gold_button_skin(&button))
}

/// Loads [`GENERIC_BACK_TEXTURE`] and cuts it into a [`PanelSkin`].
pub fn load_panel_skin() -> Result<PanelSkin, String> {
    let tex = texture(GENERIC_BACK_TEXTURE)?;
    Ok(PanelSkin::cut(&tex))
}

/// Loads [`GENERIC_BACK_GOLD_TEXTURE`] and cuts it into a [`PanelSkin`].
pub fn load_gold_panel_skin() -> Result<PanelSkin, String> {
    let tex = texture(GENERIC_BACK_GOLD_TEXTURE)?;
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

/// Builds [`ControlSkins`] from a loaded `uicontrols.png` (128 x 128).
pub fn control_skins(sheet: &Rgba) -> ControlSkins {
    let font = sans(iced_core::font::Weight::Normal);
    ControlSkins {
        checkbox: ToggleSkin {
            checked: sheet.cut(0..20, 0..20).handle(),
            checked_pressed: sheet.cut(20..40, 0..20).handle(),
            unchecked: sheet.cut(40..60, 0..20).handle(),
            unchecked_pressed: sheet.cut(60..80, 0..20).handle(),
            font,
            text_size: 14.0,
            text_color: Color::WHITE,
            focus_color: BUTTON_FOCUS_COLOR,
            icon_size: 18.0,
            gap: 4.0,
        },
        radio: ToggleSkin {
            checked: sheet.cut(80..100, 0..20).handle(),
            checked_pressed: sheet.cut(100..120, 0..20).handle(),
            unchecked: sheet.cut(0..20, 20..40).handle(),
            unchecked_pressed: sheet.cut(20..40, 20..40).handle(),
            font,
            text_size: 14.0,
            text_color: Color::WHITE,
            focus_color: BUTTON_FOCUS_COLOR,
            icon_size: 18.0,
            gap: 4.0,
        },
        slider: SliderSkin {
            thumb: sheet.cut(80..100, 40..60).handle(),
            track_background: Color::from_rgba(0.0, 0.0, 0.0, 0.5),
            border_color: CONTROL_BORDER_COLOR,
        },
        combo: ComboSkin {
            arrow: sheet.cut(80..100, 20..40).handle(),
            arrow_pressed: sheet.cut(100..120, 20..40).handle(),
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
    let sheet = texture(UI_CONTROLS_TEXTURE)?;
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
