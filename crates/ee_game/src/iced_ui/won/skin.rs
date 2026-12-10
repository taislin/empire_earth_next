//! Pure safe Rust iced skin assets and widgets matching Empire Earth's WON Lobby look.
//!
//! All skin borders, palette colors, and screen/dialog geometry live directly in [`super::layout::WonLayout`]
//! (100% safe Rust — no runtime `.cfg` file parsing).

use std::path::{Path, PathBuf};

use ee_iced::{Element, ProbeWrap, Rgba, UiRenderer};
use iced_core::layout::{self, Layout};
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::Widget;
use iced_core::{
    alignment, image, mouse, renderer, text, Background, Border, Color, Event, Font, Length, Pixels, Point, Rectangle,
    Shell, Size,
};
use iced_widget::{container, Stack};

use super::fonts::LobbyFont;
use super::layout::WonLayout;
use crate::iced_ui::theme;
use crate::iced_ui::toolkit_text::FontCache;

/// WON Lobby standard palette (`_LobbySkin.cfg`).
pub const TEXT_NORMAL: Color = Color::WHITE;
pub const TEXT_ACTIVE: Color = Color::from_rgb8(0xFF, 0xE9, 0xA0);
pub const TEXT_DISABLED: Color = Color::from_rgb8(0x99, 0x99, 0x99);
pub const HILIGHT_BG: Color = Color::from_rgb8(0x31, 0x6A, 0xC5);
pub const BORDER_FACE: Color = Color::from_rgb8(0x4F, 0x47, 0x4B);
pub const BORDER_LIGHT: Color = Color::from_rgb8(0xFF, 0xFF, 0xFF);
pub const BORDER_SHADOW: Color = Color::from_rgb8(0xAC, 0xA8, 0x99);
pub const BORDER_DARK: Color = Color::from_rgb8(0x71, 0x6F, 0x64);
pub const TRANSLUCENT_BG: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.50);

/// A 9-slice image cut into 9 handles (`tl, t, tr, l, c, r, bl, b, br`).
#[derive(Clone, Debug)]
pub struct WonNineSlice {
    pub slices: [image::Handle; 9],
    pub borders: [f32; 4], // [left, top, right, bottom]
    pub center_size: [f32; 2],
    pub skip_center: bool,
    pub tile_horz: bool,
    pub tile_vert: bool,
}

impl WonNineSlice {
    pub fn cut(img: &Rgba, borders: [u32; 4], skip_center: bool) -> Self {
        Self::cut_tiled(img, borders, skip_center, false, false)
    }

    pub fn cut_tiled(img: &Rgba, borders: [u32; 4], skip_center: bool, tile_horz: bool, tile_vert: bool) -> Self {
        let w = img.width.max(1);
        let h = img.height.max(1);
        let l = borders[0].min(w / 2);
        let t = borders[1].min(h / 2);
        let r = borders[2].min(w - l);
        let b = borders[3].min(h - t);
        let x1 = l;
        let x2 = w.saturating_sub(r).max(x1);
        let y1 = t;
        let y2 = h.saturating_sub(b).max(y1);

        let cut_h = |xr: std::ops::Range<u32>, yr: std::ops::Range<u32>| {
            let xr = if xr.is_empty() { 0..1.min(w) } else { xr };
            let yr = if yr.is_empty() { 0..1.min(h) } else { yr };
            img.cut(xr, yr).handle()
        };

        WonNineSlice {
            slices: [
                cut_h(0..x1, 0..y1),
                cut_h(x1..x2, 0..y1),
                cut_h(x2..w, 0..y1),
                cut_h(0..x1, y1..y2),
                cut_h(x1..x2, y1..y2),
                cut_h(x2..w, y1..y2),
                cut_h(0..x1, y2..h),
                cut_h(x1..x2, y2..h),
                cut_h(x2..w, y2..h),
            ],
            borders: [l as f32, t as f32, r as f32, b as f32],
            center_size: [(x2 - x1).max(1) as f32, (y2 - y1).max(1) as f32],
            skip_center,
            tile_horz,
            tile_vert,
        }
    }

    pub fn draw<R: UiRenderer>(&self, renderer: &mut R, bounds: Rectangle, sx: f32, sy: f32, viewport: &Rectangle) {
        let Some(clip) = bounds.intersection(viewport) else { return };
        let x0 = bounds.x.round();
        let y0 = bounds.y.round();
        let x3 = (bounds.x + bounds.width).round();
        let y3 = (bounds.y + bounds.height).round();
        let bw = (x3 - x0).max(0.0);
        let bh = (y3 - y0).max(0.0);
        if bw <= 0.0 || bh <= 0.0 {
            return;
        }
        let l = (self.borders[0] * sx).round().min(bw * 0.5);
        let t = (self.borders[1] * sy).round().min(bh * 0.5);
        let r = (self.borders[2] * sx).round().min(bw - l);
        let b = (self.borders[3] * sy).round().min(bh - t);
        let x1 = x0 + l;
        let x2 = x3 - r;
        let y1 = y0 + t;
        let y2 = y3 - b;

        let rects = [
            Rectangle { x: x0, y: y0, width: x1 - x0, height: y1 - y0 },
            Rectangle { x: x1, y: y0, width: x2 - x1, height: y1 - y0 },
            Rectangle { x: x2, y: y0, width: x3 - x2, height: y1 - y0 },
            Rectangle { x: x0, y: y1, width: x1 - x0, height: y2 - y1 },
            Rectangle { x: x1, y: y1, width: x2 - x1, height: y2 - y1 },
            Rectangle { x: x2, y: y1, width: x3 - x2, height: y2 - y1 },
            Rectangle { x: x0, y: y2, width: x1 - x0, height: y3 - y2 },
            Rectangle { x: x1, y: y2, width: x2 - x1, height: y3 - y2 },
            Rectangle { x: x2, y: y2, width: x3 - x2, height: y3 - y2 },
        ];
        let tile_w = (self.center_size[0] * sx).round().max(1.0);
        let tile_h = (self.center_size[1] * sy).round().max(1.0);
        for (i, rect) in rects.into_iter().enumerate() {
            if i == 4 && self.skip_center {
                continue;
            }
            if rect.width <= 0.0 || rect.height <= 0.0 {
                continue;
            }
            let do_th = self.tile_horz && matches!(i, 1 | 4 | 7);
            let do_tv = self.tile_vert && matches!(i, 3..=5);
            if !do_th && !do_tv {
                let pic =
                    image::Image::new(self.slices[i].clone()).filter_method(image::FilterMethod::Nearest).snap(false);
                renderer.draw_image(pic, rect, clip);
            } else if let Some(sub_clip) = rect.intersection(&clip) {
                let step_x = if do_th { tile_w } else { rect.width };
                let step_y = if do_tv { tile_h } else { rect.height };
                let cols = if do_th { (rect.width / step_x).ceil().max(1.0) as u32 } else { 1 };
                let rows = if do_tv { (rect.height / step_y).ceil().max(1.0) as u32 } else { 1 };
                for rr in 0..rows {
                    let ty = rect.y + (rr as f32) * step_y;
                    for cc in 0..cols {
                        let tx = rect.x + (cc as f32) * step_x;
                        let trect = Rectangle { x: tx, y: ty, width: step_x, height: step_y };
                        if trect.intersection(&sub_clip).is_some() {
                            let pic = image::Image::new(self.slices[i].clone())
                                .filter_method(image::FilterMethod::Nearest)
                                .snap(false);
                            renderer.draw_image(pic, trect, sub_clip);
                        }
                    }
                }
            }
        }
    }
}

/// 5-state horizontal strip of 9-slice button frames: `[normal, pressed_or_checked, disabled, over, default]`.
#[derive(Clone, Debug)]
pub struct WonButtonFrames {
    pub frames: [WonNineSlice; 5],
}

impl WonButtonFrames {
    pub fn cut_strip(strip: &Rgba, borders: [u32; 4]) -> Self {
        Self::cut_strip_opts(strip, borders, false)
    }

    pub fn cut_strip_opts(strip: &Rgba, borders: [u32; 4], skip_center: bool) -> Self {
        let cell_w = (strip.width / 5).max(1);
        let h = strip.height.max(1);
        let frame = |i: u32| {
            let x0 = i * cell_w;
            let x1 = if i == 4 { strip.width } else { (x0 + cell_w).min(strip.width) };
            WonNineSlice::cut(&strip.cut(x0..x1, 0..h), borders, skip_center)
        };
        WonButtonFrames { frames: [frame(0), frame(1), frame(2), frame(3), frame(4)] }
    }
}

/// 8-state checkbox/radio strip (`Checkbox.png` / `Radio.png`, 160x20 -> 8 frames of 20x20).
#[derive(Clone, Debug)]
pub struct WonCheckFrames {
    pub frames: [image::Handle; 8],
}

impl WonCheckFrames {
    pub fn cut_strip(strip: &Rgba) -> Self {
        let cell_w = (strip.width / 8).max(1);
        let h = strip.height.max(1);
        let f = |i: u32| {
            let x0 = i * cell_w;
            let x1 = (x0 + cell_w).min(strip.width);
            strip.cut(x0..x1, 0..h).handle()
        };
        WonCheckFrames { frames: [f(0), f(1), f(2), f(3), f(4), f(5), f(6), f(7)] }
    }
}

/// Integer floor 9-slice resample matching `ee_won_gui::StretchImage` (`floor(d * src / dst)`).
fn stretch_9slice_floor(src: &Rgba, borders: [u32; 4], dw: u32, dh: u32) -> Rgba {
    let sw = src.width.max(1);
    let sh = src.height.max(1);
    let l = borders[0].min(sw / 2).min(dw / 2);
    let t = borders[1].min(sh / 2).min(dh / 2);
    let r = borders[2].min(sw - l).min(dw - l);
    let b = borders[3].min(sh - t).min(dh - t);
    let mut pixels = vec![0u8; (dw * dh * 4) as usize];
    let map = |d: u32, dl: u32, dr: u32, dlen: u32, slen: u32| -> u32 {
        if d < dl {
            d
        } else if d >= dlen - dr {
            slen - (dlen - d)
        } else {
            let smid = slen.saturating_sub(dl + dr).max(1);
            let dmid = dlen.saturating_sub(dl + dr).max(1);
            dl + ((d - dl) * smid) / dmid
        }
    };
    for dy in 0..dh {
        let sy = map(dy, t, b, dh, sh).min(sh - 1);
        for dx in 0..dw {
            let sx = map(dx, l, r, dw, sw).min(sw - 1);
            let si = ((sy * sw + sx) * 4) as usize;
            let di = ((dy * dw + dx) * 4) as usize;
            pixels[di..di + 4].copy_from_slice(&src.pixels[si..si + 4]);
        }
    }
    Rgba { width: dw, height: dh, pixels }
}

/// 4-state simple button strip (`CloseButton.png`, `ComboButton.png`, 80x20 -> 4 frames of 20x20).
#[derive(Clone, Debug)]
pub struct WonSimpleFrames {
    pub frames: [image::Handle; 4],
    pub slices: [WonNineSlice; 4],
    pub baked_18x23: [image::Handle; 4],
    pub baked_18x21: [image::Handle; 4],
}

impl WonSimpleFrames {
    pub fn cut_strip(strip: &Rgba) -> Self {
        Self::cut_strip_borders(strip, [1, 1, 1, 1])
    }

    pub fn cut_strip_borders(strip: &Rgba, borders: [u32; 4]) -> Self {
        let cell_w = (strip.width / 4).max(1);
        let h = strip.height.max(1);
        let cell = |i: u32| {
            let x0 = i * cell_w;
            let x1 = (x0 + cell_w).min(strip.width);
            strip.cut(x0..x1, 0..h)
        };
        let f = |i: u32| cell(i).handle();
        let s = |i: u32| WonNineSlice::cut(&cell(i), borders, false);
        let b23 = |i: u32| stretch_9slice_floor(&cell(i), borders, 18, 23).handle();
        let b21 = |i: u32| stretch_9slice_floor(&cell(i), borders, 18, 21).handle();
        WonSimpleFrames {
            frames: [f(0), f(1), f(2), f(3)],
            slices: [s(0), s(1), s(2), s(3)],
            baked_18x23: [b23(0), b23(1), b23(2), b23(3)],
            baked_18x21: [b21(0), b21(1), b21(2), b21(3)],
        }
    }
}

/// All artwork, 9-slice skins, and pure-Rust layout geometry for the WON Lobby screens.
#[derive(Clone, Debug)]
pub struct WonSkinAssets {
    pub layout: WonLayout,
    pub main_bg: image::Handle,
    pub main_bg_tile: image::Handle,
    pub fleet_bg: image::Handle,
    pub game_logo: image::Handle,
    pub sierra_logo: image::Handle,
    pub default_banner: image::Handle,
    pub tab_border: WonNineSlice,
    pub dialog_back: WonNineSlice,
    pub tabs: WonButtonFrames,
    pub menu_button: WonButtonFrames,
    pub option_button: WonButtonFrames,
    pub header_button: WonButtonFrames,
    pub checkbox: WonCheckFrames,
    pub radio: WonCheckFrames,
    pub combo_button: WonSimpleFrames,
    pub close_button: WonSimpleFrames,
    pub password_icon: image::Handle,
    /// `ServerListCtrl.GameNotExpanded` / `GameExpanded` (Icons/GameClosed.png, Icons/GameOpen.png, 16 x 16): the
    /// game list's details arrow
    pub game_closed_icon: image::Handle,
    pub game_open_icon: image::Handle,
    /// `ServerListCtrl.SkillNovice` .. `SkillExpert` (Icons/Skill*.png, 16 x 16): the Skill column's skills 1 to 4
    /// (`SkillOpen`, skill 0, is blank)
    pub skill_icons: [image::Handle; 4],
    /// `GameUserListCtrl.Ready` (Icons/BlueCheck.png), `LobbyGlobal.Searching` (Icons/Flashlight.png) and
    /// `ServerListCtrl.PingFailed` (Icons/Tombstone.png): the connect dialog's lines
    /// `HeaderButton` (Skin/Header.png, `HeaderButtonBorders` 2,2,2,2): a list control's column headers
    pub list_header: WonButtonFrames,
    pub ready_icon: image::Handle,
    pub searching_icon: image::Handle,
    pub failed_icon: image::Handle,
}

impl WonSkinAssets {
    /// Large WON background and logo pictures that must upload synchronously before frame 1
    /// (prevents `iced_wgpu` background-upload race where `bkg_fleet.jpg` misses the first frame).
    pub fn preload_handles(&self) -> Vec<image::Handle> {
        vec![
            self.main_bg.clone(),
            self.main_bg_tile.clone(),
            self.fleet_bg.clone(),
            self.game_logo.clone(),
            self.sierra_logo.clone(),
            self.default_banner.clone(),
        ]
    }
}

fn find_won_file(rel: &str) -> Option<PathBuf> {
    let base = Path::new("Data/WONLobby Resources");
    let direct = base.join(rel);
    if direct.is_file() {
        return Some(direct);
    }
    // Case-insensitive fallback for Linux filesystems.
    let mut cur = base.to_path_buf();
    for part in rel.split('/') {
        let next = cur.join(part);
        if next.exists() {
            cur = next;
            continue;
        }
        let entries = std::fs::read_dir(&cur).ok()?;
        let found = entries.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part))?;
        cur = found.path();
    }
    cur.is_file().then_some(cur)
}

fn load_won_png(rel: &str) -> Result<Rgba, String> {
    let path = find_won_file(rel).ok_or_else(|| format!("missing WON skin asset: {rel}"))?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let png = ee_base::png::png_to_texture(&[&bytes])
        .map_err(|e| format!("{}: {}", path.display(), String::from_utf8_lossy(&e.0)))?;
    let frame = png.frames.first().ok_or_else(|| format!("{}: no frame", path.display()))?;
    Ok(match frame.channels {
        4 => Rgba { width: frame.width, height: frame.height, pixels: frame.pixels.clone() },
        _ => Rgba::from_rgb(frame.width, frame.height, &frame.pixels),
    })
}

fn load_won_jpg(rel: &str) -> Result<Rgba, String> {
    let path = find_won_file(rel).ok_or_else(|| format!("missing WON image asset: {rel}"))?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut input = ee_base::jpeg::SliceInput { data: &bytes, pos: 0 };
    let (w, h, px) = ee_base::jpeg::decode_argb(&mut input)
        .map_err(|e| format!("{}: jpeg decode failed ({e:?})", path.display()))?;
    let mut pixels = Vec::with_capacity(px.len() * 4);
    for argb in px {
        let r = ((argb >> 16) & 0xFF) as u8;
        let g = ((argb >> 8) & 0xFF) as u8;
        let b = (argb & 0xFF) as u8;
        pixels.extend_from_slice(&[r, g, b, 255]);
    }
    Ok(Rgba { width: w, height: h, pixels })
}

fn load_won_handle(rel: &str) -> Result<image::Handle, String> {
    if rel.ends_with(".jpg") || rel.ends_with(".JPG") {
        Ok(load_won_jpg(rel)?.handle())
    } else {
        Ok(load_won_png(rel)?.handle())
    }
}

fn solid_rgba(w: u32, h: u32, rgba: [u8; 4]) -> Rgba {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        pixels.extend_from_slice(&rgba);
    }
    Rgba { width: w, height: h, pixels }
}

#[cfg(test)]
fn framed_rgba(w: u32, h: u32, fill: [u8; 4], border: [u8; 4]) -> Rgba {
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let edge = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            pixels.extend_from_slice(if edge { &border } else { &fill });
        }
    }
    Rgba { width: w, height: h, pixels }
}

impl WonSkinAssets {
    /// The lobby's big pictures (the backdrops, the logos, the banner), uploaded before a lobby screen's first frame
    /// (`Overlay::preload`): iced_wgpu draws nothing for a picture until its upload is done.
    pub fn preload_images(&self) -> Vec<image::Handle> {
        vec![
            self.main_bg.clone(),
            self.main_bg_tile.clone(),
            self.fleet_bg.clone(),
            self.game_logo.clone(),
            self.sierra_logo.clone(),
            self.default_banner.clone(),
        ]
    }

    /// Deterministic synthetic assets for headless unit tests.
    #[cfg(test)]
    pub fn synthetic() -> Self {
        let strip5 = |fill: [u8; 4], active: [u8; 4], border: [u8; 4]| {
            let mut pixels = vec![0u8; 160 * 24 * 4];
            for f in 0..5u32 {
                let c = match f {
                    1 | 3 => active,
                    2 => [64, 64, 64, 255],
                    _ => fill,
                };
                for y in 0..24u32 {
                    for x in 0..32u32 {
                        let gx = f * 32 + x;
                        let idx = ((y * 160 + gx) * 4) as usize;
                        let edge = x == 0 || y == 0 || x == 31 || y == 23;
                        pixels[idx..idx + 4].copy_from_slice(if edge { &border } else { &c });
                    }
                }
            }
            Rgba { width: 160, height: 24, pixels }
        };
        let strip8 = || {
            let mut pixels = vec![0u8; 160 * 20 * 4];
            for f in 0..8u32 {
                let checked = f >= 4;
                for y in 0..20u32 {
                    for x in 0..20u32 {
                        let gx = f * 20 + x;
                        let idx = ((y * 160 + gx) * 4) as usize;
                        let edge = x == 2 || y == 2 || x == 17 || y == 17;
                        let inner = checked && (6..14).contains(&x) && (6..14).contains(&y);
                        let px = if inner {
                            [95, 220, 110, 255]
                        } else if edge {
                            [190, 190, 190, 255]
                        } else if (3..17).contains(&x) && (3..17).contains(&y) {
                            [18, 22, 30, 255]
                        } else {
                            [0, 0, 0, 0]
                        };
                        pixels[idx..idx + 4].copy_from_slice(&px);
                    }
                }
            }
            Rgba { width: 160, height: 20, pixels }
        };
        let strip4 = |fill: [u8; 4]| {
            let mut pixels = vec![0u8; 80 * 20 * 4];
            for f in 0..4u32 {
                for y in 0..20u32 {
                    for x in 0..20u32 {
                        let gx = f * 20 + x;
                        let idx = ((y * 80 + gx) * 4) as usize;
                        let edge = x == 0 || y == 0 || x == 19 || y == 19;
                        let px = if edge { [200, 200, 200, 255] } else { fill };
                        pixels[idx..idx + 4].copy_from_slice(&px);
                    }
                }
            }
            Rgba { width: 80, height: 20, pixels }
        };
        WonSkinAssets {
            layout: WonLayout::new(),
            main_bg: solid_rgba(64, 48, [34, 24, 18, 255]).handle(),
            main_bg_tile: solid_rgba(32, 32, [214, 204, 192, 255]).handle(),
            fleet_bg: solid_rgba(64, 48, [18, 24, 34, 255]).handle(),
            game_logo: framed_rgba(64, 36, [236, 228, 210, 255], [140, 120, 90, 255]).handle(),
            sierra_logo: solid_rgba(32, 10, [110, 110, 110, 255]).handle(),
            default_banner: framed_rgba(96, 16, [230, 230, 230, 255], [60, 60, 60, 255]).handle(),
            tab_border: WonNineSlice::cut(&framed_rgba(16, 16, [0, 0, 0, 0], [180, 180, 180, 255]), [3, 3, 3, 3], true),
            dialog_back: WonNineSlice::cut(
                &framed_rgba(64, 64, [24, 34, 62, 255], [190, 198, 212, 255]),
                [12, 12, 12, 12],
                false,
            ),
            tabs: WonButtonFrames::cut_strip(
                &strip5([20, 20, 20, 255], [0, 0, 0, 255], [153, 153, 102, 255]),
                [6, 4, 6, 4],
            ),
            menu_button: WonButtonFrames::cut_strip(
                &strip5([20, 20, 20, 255], [36, 32, 22, 255], [153, 153, 102, 255]),
                [6, 4, 6, 4],
            ),
            option_button: WonButtonFrames::cut_strip(
                &strip5([12, 14, 18, 190], [28, 32, 42, 220], [180, 180, 180, 255]),
                [6, 4, 6, 4],
            ),
            header_button: WonButtonFrames::cut_strip(
                &strip5([12, 14, 18, 140], [28, 32, 42, 180], [200, 200, 200, 255]),
                [2, 2, 2, 2],
            ),
            checkbox: WonCheckFrames::cut_strip(&strip8()),
            radio: WonCheckFrames::cut_strip(&strip8()),
            combo_button: WonSimpleFrames::cut_strip(&strip4([75, 75, 82, 255])),
            close_button: WonSimpleFrames::cut_strip(&strip4([120, 52, 46, 255])),
            password_icon: solid_rgba(16, 16, [235, 200, 70, 255]).handle(),
            game_closed_icon: solid_rgba(16, 16, [206, 8, 8, 255]).handle(),
            game_open_icon: solid_rgba(16, 16, [8, 206, 8, 255]).handle(),
            skill_icons: std::array::from_fn(|i| solid_rgba(16, 16, [40 * i as u8, 200, 200, 255]).handle()),
            list_header: WonButtonFrames::cut_strip(&solid_rgba(10, 4, [124, 136, 154, 255]), [2, 2, 2, 2]),
            ready_icon: solid_rgba(16, 16, [60, 110, 230, 255]).handle(),
            searching_icon: solid_rgba(16, 16, [230, 220, 120, 255]).handle(),
            failed_icon: solid_rgba(16, 16, [150, 150, 150, 255]).handle(),
        }
    }

    /// Loads the real WON Lobby textures from `Data/WONLobby Resources/` with pure-Rust layout geometry.
    pub fn load() -> Result<Self, String> {
        let main_bg = load_won_handle("Images/main_menu_compilation.jpg")?;
        let main_bg_tile = load_won_handle("Images/MainBackgroundTile.jpg")?;
        let fleet_bg = load_won_handle("Images/bkg_fleet.jpg")?;
        let game_logo_img = load_won_jpg("Images/Logo.jpg")?;
        let sierra_logo_img = load_won_png("Images/SierraLogo.png")?;
        let default_banner_img = load_won_jpg("Images/DefaultBanner.jpg")?;

        let layout = WonLayout::new();
        let sk = &layout.skin;

        let tab_border_img = load_won_png("Skin/TabBorder.png")?;
        let dialog_back_img = load_won_png("Skin/Dialog2.png")?;
        let tabs_img = load_won_png("Skin/Tabs.png")?;
        let menu_btn_img = load_won_png("Skin/MenuButtons.png")?;
        let option_btn_img = load_won_png("Skin/OptionButtons.png")?;
        let checkbox_img = load_won_png("Skin/Checkbox.png")?;
        let radio_img = load_won_png("Skin/Radio.png")?;
        let combo_img = load_won_png("Skin/ComboButton.png")?;
        let close_img = load_won_png("Skin/CloseButton.png")?;

        let password_icon =
            load_won_handle("Icons/Password.png").unwrap_or_else(|_| solid_rgba(16, 16, [235, 200, 70, 255]).handle());
        let game_closed_icon = load_won_handle("Icons/GameClosed.png")?;
        let game_open_icon = load_won_handle("Icons/GameOpen.png")?;
        let skill_icons = [
            load_won_handle("Icons/SkillNovice.png")?,
            load_won_handle("Icons/SkillIntermediate.png")?,
            load_won_handle("Icons/SkillAdvanced.png")?,
            load_won_handle("Icons/SkillExpert.png")?,
        ];
        let list_header = WonButtonFrames::cut_strip(&load_won_png("Skin/Header.png")?, [2, 2, 2, 2]);
        let ready_icon = load_won_handle("Icons/BlueCheck.png")?;
        let searching_icon = load_won_handle("Icons/Flashlight.png")?;
        let failed_icon = load_won_handle("Icons/Tombstone.png")?;

        let tab_border = WonNineSlice::cut_tiled(
            &tab_border_img,
            sk.tab_frame_borders.edges,
            true,
            sk.tab_frame_borders.tile_horz,
            sk.tab_frame_borders.tile_vert,
        );
        let dialog_back = WonNineSlice::cut_tiled(
            &dialog_back_img,
            sk.dialog_back_borders.edges,
            false,
            sk.dialog_back_borders.tile_horz,
            sk.dialog_back_borders.tile_vert,
        );
        let tabs = WonButtonFrames::cut_strip(&tabs_img, sk.tab_button_borders.edges);
        let menu_button = WonButtonFrames::cut_strip(&menu_btn_img, sk.push_button_borders.edges);
        let option_button = WonButtonFrames::cut_strip(&option_btn_img, sk.push_button_borders.edges);
        // `TransparentHeaderButton` (`_LobbySkin.cfg`) uses `OptionButtons.png` with transparent interior.
        let header_button = WonButtonFrames::cut_strip_opts(&option_btn_img, sk.header_button_borders.edges, true);
        let combo_button = WonSimpleFrames::cut_strip_borders(&combo_img, sk.combo_button_borders.edges);

        Ok(WonSkinAssets {
            layout,
            main_bg,
            main_bg_tile,
            fleet_bg,
            game_logo: game_logo_img.handle(),
            sierra_logo: sierra_logo_img.handle(),
            default_banner: default_banner_img.handle(),
            tab_border,
            dialog_back,
            tabs,
            menu_button,
            option_button,
            header_button,
            checkbox: WonCheckFrames::cut_strip(&checkbox_img),
            radio: WonCheckFrames::cut_strip(&radio_img),
            combo_button,
            close_button: WonSimpleFrames::cut_strip(&close_img),
            password_icon,
            game_closed_icon,
            game_open_icon,
            skill_icons,
            list_header,
            ready_icon,
            searching_icon,
            failed_icon,
        })
    }
}

/// Static 9-slice panel widget (e.g. `TabBorder.png` or `Dialog2.png`).
pub struct NineSlicePanel {
    skin: WonNineSlice,
    sx: f32,
    sy: f32,
}

impl NineSlicePanel {
    pub fn new(skin: WonNineSlice, sx: f32, sy: f32) -> Self {
        NineSlicePanel { skin, sx, sy }
    }
}

impl<M, R: UiRenderer> Widget<M, iced_core::Theme, R> for NineSlicePanel {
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
        self.skin.draw(renderer, layout.bounds(), self.sx, self.sy, viewport);
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<NineSlicePanel> for Element<'a, M, R> {
    fn from(w: NineSlicePanel) -> Self {
        Element::new(w)
    }
}

/// 2px 3D etched horizontal separator (`MSSeperator`).
pub struct EtchedSeparator;

impl<M, R: UiRenderer> Widget<M, iced_core::Theme, R> for EtchedSeparator {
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
        let b = layout.bounds();
        let y = b.y.floor();
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle { x: b.x, y, width: b.width, height: 1.0 },
                border: Border::default(),
                shadow: Default::default(),
                snap: false,
            },
            Background::Color(BORDER_SHADOW),
        );
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle { x: b.x, y: y + 1.0, width: b.width, height: 1.0 },
                border: Border::default(),
                shadow: Default::default(),
                snap: false,
            },
            Background::Color(BORDER_LIGHT),
        );
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<EtchedSeparator> for Element<'a, M, R> {
    fn from(w: EtchedSeparator) -> Self {
        Element::new(w)
    }
}

/// Interactive WON 9-slice button or tab (`Tabs.png`, `OptionButtons.png`, `MenuButtons.png`).
pub struct WonButton<M> {
    frames: WonButtonFrames,
    label: String,
    font: Font,
    text_size: f32,
    single_line: bool,
    sx: f32,
    sy: f32,
    active: bool,
    default: bool,
    disabled: bool,
    translucent: bool,
    on_press: Option<M>,
    /// the label laid out by the lobby's font (`won::fonts::lobby_label`) and its size: drawn centred on whole
    /// pixels instead of `label`
    placed: Option<(ee_iced::PlacedText, Size)>,
}

#[derive(Default)]
struct ButtonState {
    pressed: bool,
}

impl<M> WonButton<M> {
    pub fn new(frames: WonButtonFrames, label: impl Into<String>, text_size: f32, sx: f32, sy: f32) -> Self {
        WonButton {
            frames,
            label: label.into(),
            font: theme::sans(iced_core::font::Weight::Bold),
            text_size,
            single_line: false,
            sx,
            sy,
            active: false,
            default: false,
            disabled: false,
            translucent: false,
            on_press: None,
            placed: None,
        }
    }

    /// Draws `label` (laid out by the lobby's font, `size` its text width and line height) centred, the lobby's
    /// `Button` text placement (whole pixels), instead of the label text.
    pub fn placed(mut self, label: Option<(ee_iced::PlacedText, Size)>) -> Self {
        self.placed = label;
        self
    }

    /// Draws the label in the lobby's `font` (`won::fonts::lobby_label`: whole pixels on or off where the lobby is
    /// drawn 1:1) when it fits on one line `max_width` wide; else as before, iced's text in `font`'s size.
    pub fn lobby_font(mut self, cache: &FontCache, font: LobbyFont, scale: f32, max_width: f32) -> Self {
        self.text_size = font.px(scale) as f32;
        self.font =
            theme::sans(if font.bold { iced_core::font::Weight::Bold } else { iced_core::font::Weight::Normal });
        let label = super::fonts::lobby_label(cache, font, scale, &self.label, TEXT_NORMAL);
        self.placed = label.filter(|(_, size)| size.width <= max_width);
        self
    }

    /// The dialog's default button (`ButtonState: Default`, the skin's fifth frame: a gold border, white text).
    pub fn default_button(mut self, default: bool) -> Self {
        self.default = default;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn translucent(mut self, translucent: bool) -> Self {
        self.translucent = translucent;
        self
    }

    pub fn single_line(mut self, single_line: bool) -> Self {
        self.single_line = single_line;
        self
    }

    pub fn on_press(mut self, msg: M) -> Self {
        self.on_press = Some(msg);
        self
    }

    pub fn on_press_maybe(mut self, msg: Option<M>) -> Self {
        self.on_press = msg;
        self
    }
}

impl<M: Clone, R: UiRenderer> Widget<M, iced_core::Theme, R> for WonButton<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<ButtonState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ButtonState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &R,
        operation: &mut dyn iced_core::widget::Operation,
    ) {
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
        if self.disabled || self.on_press.is_none() {
            return;
        }
        let state = tree.state.downcast_mut::<ButtonState>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(layout.bounds()) => {
                state.pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed => {
                state.pressed = false;
                if cursor.is_over(layout.bounds()) {
                    if let Some(msg) = &self.on_press {
                        shell.publish(msg.clone());
                    }
                }
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<ButtonState>();
        let hovered = !self.disabled && self.on_press.is_some() && cursor.is_over(bounds);
        let (frame_idx, color) = if self.disabled {
            (2, TEXT_DISABLED)
        } else if self.active || state.pressed {
            (1, TEXT_ACTIVE)
        } else if hovered {
            (3, TEXT_ACTIVE)
        } else if self.default {
            (4, TEXT_NORMAL)
        } else {
            (0, TEXT_NORMAL)
        };
        if self.translucent {
            renderer.fill_quad(
                renderer::Quad { bounds, border: Border::default(), shadow: Default::default(), snap: false },
                Background::Color(TRANSLUCENT_BG),
            );
        }
        self.frames.frames[frame_idx].draw(renderer, bounds, self.sx, self.sy, viewport);

        if let Some((placed, text_size)) = &self.placed {
            let origin = Point::new(
                (bounds.x + (bounds.width - text_size.width) / 2.0).floor(),
                (bounds.y + (bounds.height - text_size.height) / 2.0).floor(),
            );
            placed.draw_at(renderer, origin, color, *viewport);
            return;
        }
        let pad_x = if self.single_line {
            (4.0 * self.sx).round()
        } else if bounds.width > 96.0 * self.sx {
            (14.0 * self.sx).round()
        } else {
            (4.0 * self.sx).round()
        };
        let text_bounds = Size::new((bounds.width - pad_x * 2.0).max(1.0), bounds.height.max(1.0));
        renderer.fill_text(
            text::Text {
                content: self.label.clone(),
                bounds: text_bounds,
                size: Pixels(self.text_size.max(8.0)),
                line_height: text::LineHeight::Relative(1.15),
                font: self.font,
                align_x: text::Alignment::Center,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: if self.single_line { text::Wrapping::None } else { text::Wrapping::Word },
            },
            Point::new(bounds.center_x(), bounds.center_y()),
            color,
            *viewport,
        );
    }
}

impl<'a, M: Clone + 'a, R: UiRenderer + 'a> From<WonButton<M>> for Element<'a, M, R> {
    fn from(w: WonButton<M>) -> Self {
        Element::new(w)
    }
}

/// Interactive WON checkbox or radio button (`Checkbox.png` / `Radio.png` 20x20 sprite + label).
pub struct WonCheck<M> {
    frames: WonCheckFrames,
    checked: bool,
    disabled: bool,
    label: String,
    text_size: f32,
    sx: f32,
    sy: f32,
    on_press: Option<M>,
    /// the label in the lobby's font (`won::fonts::lobby_label`) and its size, drawn instead of `label`
    placed: Option<(ee_iced::PlacedText, Size)>,
}

impl<M> WonCheck<M> {
    /// Draws the label in the lobby's `font` (`won::fonts::lobby_label`: whole pixels on or off where the lobby is
    /// drawn 1:1), centred on the box's row beside it.
    pub fn lobby_font(mut self, cache: &FontCache, font: LobbyFont, scale: f32) -> Self {
        self.text_size = font.px(scale) as f32;
        self.placed = super::fonts::lobby_label(cache, font, scale, &self.label, TEXT_NORMAL);
        self
    }

    pub fn new(
        frames: WonCheckFrames,
        checked: bool,
        label: impl Into<String>,
        text_size: f32,
        sx: f32,
        sy: f32,
    ) -> Self {
        WonCheck {
            frames,
            checked,
            disabled: false,
            label: label.into(),
            text_size,
            sx,
            sy,
            on_press: None,
            placed: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_press_maybe(mut self, msg: Option<M>) -> Self {
        self.on_press = msg;
        self
    }
}

impl<M: Clone, R: UiRenderer> Widget<M, iced_core::Theme, R> for WonCheck<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<ButtonState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ButtonState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &R,
        operation: &mut dyn iced_core::widget::Operation,
    ) {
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
        if self.disabled || self.on_press.is_none() {
            return;
        }
        let state = tree.state.downcast_mut::<ButtonState>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(layout.bounds()) => {
                state.pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed => {
                state.pressed = false;
                if cursor.is_over(layout.bounds()) {
                    if let Some(msg) = &self.on_press {
                        shell.publish(msg.clone());
                    }
                }
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else { return };
        let state = tree.state.downcast_ref::<ButtonState>();
        let hovered = !self.disabled && self.on_press.is_some() && cursor.is_over(bounds);
        let base = if self.checked { 4 } else { 0 };
        let offset = if self.disabled {
            2
        } else if state.pressed {
            1
        } else if hovered {
            3
        } else {
            0
        };
        let icon_w = (20.0 * self.sx).round().max(10.0);
        let icon_h = (20.0 * self.sy).round().max(10.0);
        let icon_y = (bounds.y + (bounds.height - icon_h) * 0.5).round();
        let icon_rect = Rectangle { x: bounds.x.round(), y: icon_y, width: icon_w, height: icon_h };
        let pic = image::Image::new(self.frames.frames[base + offset].clone())
            .filter_method(image::FilterMethod::Nearest)
            .snap(false);
        renderer.draw_image(pic, icon_rect, clip);

        if let Some((placed, size)) = &self.placed {
            let text_x = icon_rect.x + icon_rect.width + (4.0 * self.sx).round();
            let text_y = (bounds.y + (bounds.height - size.height) / 2.0).floor();
            placed.draw_at(renderer, Point::new(text_x, text_y), TEXT_NORMAL, *viewport);
        } else if !self.label.is_empty() {
            let text_x = icon_rect.x + icon_rect.width + (4.0 * self.sx).round();
            let text_w = (bounds.x + bounds.width - text_x).max(1.0);
            renderer.fill_text(
                text::Text {
                    content: self.label.clone(),
                    bounds: Size::new(text_w, bounds.height.max(1.0)),
                    size: Pixels(self.text_size.max(8.0)),
                    line_height: text::LineHeight::Relative(1.1),
                    font: theme::sans(iced_core::font::Weight::Normal),
                    align_x: text::Alignment::Left,
                    align_y: alignment::Vertical::Center,
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::None,
                },
                Point::new(text_x, bounds.center_y()),
                TEXT_NORMAL,
                *viewport,
            );
        }
    }
}

impl<'a, M: Clone + 'a, R: UiRenderer + 'a> From<WonCheck<M>> for Element<'a, M, R> {
    fn from(w: WonCheck<M>) -> Self {
        Element::new(w)
    }
}

/// Interactive WON combo box cell (dark/translucent bordered field + `ComboButton.png` dropdown button).
pub struct WonCombo<M> {
    combo_btn: WonSimpleFrames,
    label: String,
    text_size: f32,
    sx: f32,
    show_button: bool,
    on_press: Option<M>,
    /// the text in the lobby's font (`won::fonts::lobby_label`) and its size, drawn instead of `label`
    placed: Option<(ee_iced::PlacedText, Size)>,
}

impl<M> WonCombo<M> {
    pub fn new(
        combo_btn: WonSimpleFrames,
        label: impl Into<String>,
        text_size: f32,
        sx: f32,
        _sy: f32,
        show_button: bool,
    ) -> Self {
        WonCombo { combo_btn, label: label.into(), text_size, sx, show_button, on_press: None, placed: None }
    }

    /// Draws the text in the lobby's `font` (`won::fonts::lobby_label`), centred on the box's height.
    pub fn lobby_font(mut self, cache: &FontCache, font: LobbyFont, scale: f32) -> Self {
        self.text_size = font.px(scale) as f32;
        self.placed = super::fonts::lobby_label(cache, font, scale, &self.label, TEXT_NORMAL);
        self
    }

    pub fn on_press_maybe(mut self, msg: Option<M>) -> Self {
        self.on_press = msg;
        self
    }
}

impl<M: Clone, R: UiRenderer> Widget<M, iced_core::Theme, R> for WonCombo<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<ButtonState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ButtonState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &R,
        operation: &mut dyn iced_core::widget::Operation,
    ) {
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
        if self.on_press.is_none() {
            return;
        }
        let state = tree.state.downcast_mut::<ButtonState>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(layout.bounds()) => {
                state.pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed => {
                state.pressed = false;
                if cursor.is_over(layout.bounds()) {
                    if let Some(msg) = &self.on_press {
                        shell.publish(msg.clone());
                    }
                }
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        let Some(clip) = b.intersection(viewport) else { return };
        let state = tree.state.downcast_ref::<ButtonState>();
        let hovered = self.on_press.is_some() && cursor.is_over(b);
        let btn_w = if self.show_button { (18.0 * self.sx).round().min(b.width * 0.5) } else { 0.0 };
        let box_rect =
            Rectangle { x: b.x.round(), y: b.y.round(), width: (b.width - btn_w).max(1.0), height: b.height.round() };

        let quad = |x: f32, y: f32, qw: f32, qh: f32| renderer::Quad {
            bounds: Rectangle { x, y, width: qw, height: qh },
            border: Border::default(),
            shadow: Default::default(),
            snap: false,
        };
        let (bx, by, bw, bh) = (box_rect.x, box_rect.y, box_rect.width, box_rect.height);
        renderer.fill_quad(quad(bx, by, bw, bh), Background::Color(Color::BLACK));
        // 2px sunken 3D bevel (`BORDER_DARK` / `BORDER_SHADOW` top-left, `BORDER_FACE` / `BORDER_LIGHT` bottom-right)
        renderer.fill_quad(quad(bx, by, bw, 1.0), Background::Color(BORDER_DARK));
        renderer.fill_quad(quad(bx, by, 1.0, bh), Background::Color(BORDER_DARK));
        renderer.fill_quad(quad(bx, by + bh - 1.0, bw, 1.0), Background::Color(BORDER_LIGHT));
        renderer.fill_quad(quad(bx + bw - 1.0, by, 1.0, bh), Background::Color(BORDER_LIGHT));
        if bw > 2.0 && bh > 2.0 {
            renderer.fill_quad(quad(bx + 1.0, by + 1.0, bw - 2.0, 1.0), Background::Color(BORDER_SHADOW));
            renderer.fill_quad(quad(bx + 1.0, by + 1.0, 1.0, bh - 2.0), Background::Color(BORDER_SHADOW));
            renderer.fill_quad(quad(bx + 1.0, by + bh - 2.0, bw - 2.0, 1.0), Background::Color(BORDER_FACE));
            renderer.fill_quad(quad(bx + bw - 2.0, by + 1.0, 1.0, bh - 2.0), Background::Color(BORDER_FACE));
        }

        let pad_x = (4.0 * self.sx).round();
        if let Some((placed, size)) = &self.placed {
            let origin = Point::new(box_rect.x + pad_x, (box_rect.y + (box_rect.height - size.height) / 2.0).floor());
            let text_clip = Rectangle { width: (box_rect.width - pad_x).max(0.0), ..box_rect }.intersection(&clip);
            if let Some(text_clip) = text_clip {
                placed.draw_at(renderer, origin, TEXT_NORMAL, text_clip);
            }
        } else {
            renderer.fill_text(
                text::Text {
                    content: self.label.clone(),
                    bounds: Size::new((box_rect.width - pad_x * 2.0).max(1.0), box_rect.height.max(1.0)),
                    size: Pixels(self.text_size.max(8.0)),
                    line_height: text::LineHeight::Relative(1.05),
                    font: theme::sans(iced_core::font::Weight::Normal),
                    align_x: text::Alignment::Left,
                    align_y: alignment::Vertical::Center,
                    shaping: text::Shaping::Advanced,
                    wrapping: text::Wrapping::None,
                },
                Point::new(box_rect.x + pad_x, box_rect.center_y() - 0.5),
                TEXT_NORMAL,
                clip,
            );
        }

        if self.show_button && btn_w > 0.0 {
            let btn_rect =
                Rectangle { x: box_rect.x + box_rect.width, y: box_rect.y, width: btn_w, height: box_rect.height };
            let idx = if state.pressed {
                1
            } else if hovered {
                3
            } else {
                0
            };
            if btn_rect.width.round() == 18.0 && btn_rect.height.round() == 23.0 {
                let pic = image::Image::new(self.combo_btn.baked_18x23[idx].clone())
                    .filter_method(image::FilterMethod::Nearest)
                    .snap(false);
                renderer.draw_image(pic, btn_rect, clip);
            } else if btn_rect.width.round() == 18.0 && btn_rect.height.round() == 21.0 {
                let pic = image::Image::new(self.combo_btn.baked_18x21[idx].clone())
                    .filter_method(image::FilterMethod::Nearest)
                    .snap(false);
                renderer.draw_image(pic, btn_rect, clip);
            } else {
                self.combo_btn.slices[idx].draw(renderer, btn_rect, 1.0, 1.0, &clip);
            }
        }
    }
}

impl<'a, M: Clone + 'a, R: UiRenderer + 'a> From<WonCombo<M>> for Element<'a, M, R> {
    fn from(w: WonCombo<M>) -> Self {
        Element::new(w)
    }
}

/// Interactive 4-state sprite button (`CloseButton.png`).
pub struct WonSpriteButton<M> {
    frames: WonSimpleFrames,
    on_press: Option<M>,
}

impl<M> WonSpriteButton<M> {
    pub fn new(frames: WonSimpleFrames, on_press: Option<M>) -> Self {
        WonSpriteButton { frames, on_press }
    }
}

impl<M: Clone, R: UiRenderer> Widget<M, iced_core::Theme, R> for WonSpriteButton<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<ButtonState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(ButtonState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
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
        if self.on_press.is_none() {
            return;
        }
        let state = tree.state.downcast_mut::<ButtonState>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(layout.bounds()) => {
                state.pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed => {
                state.pressed = false;
                if cursor.is_over(layout.bounds()) {
                    if let Some(msg) = &self.on_press {
                        shell.publish(msg.clone());
                    }
                }
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        let Some(clip) = b.intersection(viewport) else { return };
        let state = tree.state.downcast_ref::<ButtonState>();
        let idx = if self.on_press.is_none() {
            2
        } else if state.pressed {
            1
        } else if cursor.is_over(b) {
            3
        } else {
            0
        };
        let pic =
            image::Image::new(self.frames.frames[idx].clone()).filter_method(image::FilterMethod::Nearest).snap(false);
        renderer.draw_image(pic, b, clip);
    }
}

impl<'a, M: Clone + 'a, R: UiRenderer + 'a> From<WonSpriteButton<M>> for Element<'a, M, R> {
    fn from(w: WonSpriteButton<M>) -> Self {
        Element::new(w)
    }
}

/// Native-pixel repeating tile widget matching `ee_won_gui`'s `ImageComponent { Tile: true }`.
///
/// Unlike `TiledSprite` (which stretches tiles to match `UIStretchedTiledBackground`'s `w + 1` stride),
/// `ee_won_gui` blits `MainBackgroundTile.jpg` at exact `tile_w x tile_h` native pixel stride from `(0, 0)`.
pub struct WonTiledBg {
    handle: image::Handle,
    tile_w: f32,
    tile_h: f32,
}

impl WonTiledBg {
    pub fn new(handle: image::Handle, tile_w: f32, tile_h: f32) -> Self {
        WonTiledBg { handle, tile_w: tile_w.max(1.0), tile_h: tile_h.max(1.0) }
    }
}

impl<M, R: UiRenderer> Widget<M, iced_core::Theme, R> for WonTiledBg {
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
        let cols = (bounds.width / self.tile_w).ceil().max(1.0) as u32;
        let rows = (bounds.height / self.tile_h).ceil().max(1.0) as u32;
        for r in 0..rows {
            let y = bounds.y + (r as f32) * self.tile_h;
            for c in 0..cols {
                let x = bounds.x + (c as f32) * self.tile_w;
                let rect = Rectangle { x, y, width: self.tile_w, height: self.tile_h };
                if rect.intersection(&clip).is_some() {
                    let pic =
                        image::Image::new(self.handle.clone()).filter_method(image::FilterMethod::Nearest).snap(false);
                    renderer.draw_image(pic, rect, clip);
                }
            }
        }
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<WonTiledBg> for Element<'a, M, R> {
    fn from(w: WonTiledBg) -> Self {
        Element::new(w)
    }
}

/// Draws a bitmap at exact `1:1` native pixel dimensions anchored at `(bounds.x, bounds.y)`, clipped to `bounds`.
///
/// Matches `ee_won_gui`'s `ImageComponent { mStretch: false }` (e.g. `bkg_fleet.jpg` `1014x600` cropped to the tab body).
pub struct WonClippedImage {
    handle: image::Handle,
    native_w: f32,
    native_h: f32,
}

impl WonClippedImage {
    pub fn new(handle: image::Handle, native_w: f32, native_h: f32) -> Self {
        WonClippedImage { handle, native_w, native_h }
    }
}

impl<M, R: UiRenderer> Widget<M, iced_core::Theme, R> for WonClippedImage {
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
        let rect = Rectangle { x: bounds.x.round(), y: bounds.y.round(), width: self.native_w, height: self.native_h };
        let pic = image::Image::new(self.handle.clone()).filter_method(image::FilterMethod::Nearest).snap(false);
        renderer.draw_image(pic, rect, clip);
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<WonClippedImage> for Element<'a, M, R> {
    fn from(w: WonClippedImage) -> Self {
        Element::new(w)
    }
}

/// 1px sunken 3D frame matching `RectangleComponent3D { Up: false, Thickness: 1 }`.
pub struct SunkenFrame3D {
    pub thickness: f32,
    pub fill: Option<Color>,
}

impl<M, R: UiRenderer> Widget<M, iced_core::Theme, R> for SunkenFrame3D {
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
        let b = layout.bounds();
        let x0 = b.x.round();
        let y0 = b.y.round();
        let w = b.width.round();
        let h = b.height.round();
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let quad = |x: f32, y: f32, qw: f32, qh: f32| renderer::Quad {
            bounds: Rectangle { x, y, width: qw, height: qh },
            border: Border::default(),
            shadow: Default::default(),
            snap: false,
        };
        if let Some(bg) = self.fill {
            renderer.fill_quad(quad(x0, y0, w, h), Background::Color(bg));
        }
        if self.thickness >= 2.0 {
            // Outer 1px dark shadow (top/left) + light highlight (bottom/right)
            renderer.fill_quad(quad(x0, y0, w, 1.0), Background::Color(BORDER_DARK));
            renderer.fill_quad(quad(x0, y0, 1.0, h), Background::Color(BORDER_DARK));
            renderer.fill_quad(quad(x0, y0 + h - 1.0, w, 1.0), Background::Color(BORDER_LIGHT));
            renderer.fill_quad(quad(x0 + w - 1.0, y0, 1.0, h), Background::Color(BORDER_LIGHT));
            // Inner 1px shadow (top/left) + face (bottom/right)
            if w > 2.0 && h > 2.0 {
                renderer.fill_quad(quad(x0 + 1.0, y0 + 1.0, w - 2.0, 1.0), Background::Color(BORDER_SHADOW));
                renderer.fill_quad(quad(x0 + 1.0, y0 + 1.0, 1.0, h - 2.0), Background::Color(BORDER_SHADOW));
                renderer.fill_quad(quad(x0 + 1.0, y0 + h - 2.0, w - 2.0, 1.0), Background::Color(BORDER_FACE));
                renderer.fill_quad(quad(x0 + w - 2.0, y0 + 1.0, 1.0, h - 2.0), Background::Color(BORDER_FACE));
            }
        } else {
            renderer.fill_quad(quad(x0, y0, w, 1.0), Background::Color(BORDER_SHADOW));
            renderer.fill_quad(quad(x0, y0, 1.0, h), Background::Color(BORDER_SHADOW));
            renderer.fill_quad(quad(x0, y0 + h - 1.0, w, 1.0), Background::Color(BORDER_LIGHT));
            renderer.fill_quad(quad(x0 + w - 1.0, y0, 1.0, h), Background::Color(BORDER_LIGHT));
        }
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<SunkenFrame3D> for Element<'a, M, R> {
    fn from(w: SunkenFrame3D) -> Self {
        Element::new(w)
    }
}

/// 2px etched 3D group frame (`MSEtchedFrameGroup`: outer `BORDER_SHADOW`, inner `BORDER_LIGHT` on all 4 sides).
pub struct EtchedFrame3D {
    pub fill: Option<Color>,
}

impl<M, R: UiRenderer> Widget<M, iced_core::Theme, R> for EtchedFrame3D {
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
        let b = layout.bounds();
        let x0 = b.x.round();
        let y0 = b.y.round();
        let w = b.width.round();
        let h = b.height.round();
        if w <= 2.0 || h <= 2.0 {
            return;
        }
        let quad = |x: f32, y: f32, qw: f32, qh: f32| renderer::Quad {
            bounds: Rectangle { x, y, width: qw, height: qh },
            border: Border::default(),
            shadow: Default::default(),
            snap: false,
        };
        if let Some(bg) = self.fill {
            renderer.fill_quad(quad(x0 + 1.0, y0 + 1.0, w - 2.0, h - 2.0), Background::Color(bg));
        }
        // Top & left etched groove: outer shadow, inner light
        renderer.fill_quad(quad(x0, y0, w - 1.0, 1.0), Background::Color(BORDER_SHADOW));
        renderer.fill_quad(quad(x0, y0, 1.0, h - 1.0), Background::Color(BORDER_SHADOW));
        renderer.fill_quad(quad(x0 + 1.0, y0 + 1.0, w - 3.0, 1.0), Background::Color(BORDER_LIGHT));
        renderer.fill_quad(quad(x0 + 1.0, y0 + 1.0, 1.0, h - 3.0), Background::Color(BORDER_LIGHT));
        // Bottom & right etched groove: inner shadow, outer light
        renderer.fill_quad(quad(x0 + 1.0, y0 + h - 2.0, w - 2.0, 1.0), Background::Color(BORDER_SHADOW));
        renderer.fill_quad(quad(x0 + w - 2.0, y0 + 1.0, 1.0, h - 2.0), Background::Color(BORDER_SHADOW));
        renderer.fill_quad(quad(x0, y0 + h - 1.0, w, 1.0), Background::Color(BORDER_LIGHT));
        renderer.fill_quad(quad(x0 + w - 1.0, y0, 1.0, h), Background::Color(BORDER_LIGHT));
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<EtchedFrame3D> for Element<'a, M, R> {
    fn from(w: EtchedFrame3D) -> Self {
        Element::new(w)
    }
}

/// Places `content` at exact native pixel rectangle `[x0, y0, x1, y1]`.
pub fn place_native<'a, M: 'a, R: UiRenderer + 'a>(
    rect: [f32; 4],
    content: impl Into<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    let w = (rect[2] - rect[0]).max(0.0);
    let h = (rect[3] - rect[1]).max(0.0);
    theme::place(content, rect[0], rect[1], Length::Fixed(w), Length::Fixed(h))
}

/// Places `content` at a `1024x768` design rectangle `[x0, y0, x1, y1]` scaled to `size`.
pub fn place_design<'a, M: 'a, R: UiRenderer + 'a>(
    rect: [f32; 4],
    size: Size,
    content: impl Into<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    let r = theme::scale_rect(rect, size);
    theme::place(content, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height))
}

/// Places `content` from a `1024x768` rectangle inside `root.tab_bg` (`[9, 104, 1015, 687]`)
/// mapped proportionally into the live native-pixel `tab_bg` region for `size`.
pub fn place_in_tab_bg<'a, M: 'a, R: UiRenderer + 'a>(
    design_rect: [f32; 4],
    tab_bg_design: [f32; 4],
    size: Size,
    content: impl Into<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    let w = size.width.round();
    let h = size.height.round();
    let dw = w - theme::DESIGN.width;
    let dh = h - theme::DESIGN.height;
    let live_x0 = tab_bg_design[0];
    let live_y0 = tab_bg_design[1];
    let live_w = ((tab_bg_design[2] + dw) - live_x0).max(1.0);
    let live_h = ((tab_bg_design[3] + dh) - live_y0).max(1.0);
    let des_w = (tab_bg_design[2] - tab_bg_design[0]).max(1.0);
    let des_h = (tab_bg_design[3] - tab_bg_design[1]).max(1.0);
    let rx0 = live_x0 + ((design_rect[0] - tab_bg_design[0]) / des_w) * live_w;
    let ry0 = live_y0 + ((design_rect[1] - tab_bg_design[1]) / des_h) * live_h;
    let rx1 = live_x0 + ((design_rect[2] - tab_bg_design[0]) / des_w) * live_w;
    let ry1 = live_y0 + ((design_rect[3] - tab_bg_design[1]) / des_h) * live_h;
    place_native([rx0.round(), ry0.round(), rx1.round(), ry1.round()], content)
}

/// Shared WON Lobby `RootScreen` + `LanScreen` chrome (`MainBackgroundTile`, `Logo.jpg`, 5 top tabs,
/// `bkg_fleet.jpg`, `TabBorder`, `LowerDivider`, `SierraLogo`, `DefaultBanner`, `Logout` button).
///
/// Uses native-pixel edge-anchored layout matching `RootScreen.cfg` / `LanScreen.cfg`.
#[allow(clippy::too_many_arguments)]
pub fn won_root_chrome<'a, M: Clone + 'a, R: UiRenderer + 'a>(
    skin: &WonSkinAssets,
    size: Size,
    tab_labels: [&str; 5],
    active_tab: usize,
    game_tab_enabled: bool,
    logout_label: &str,
    logout_probe_key: &'static str,
    on_logout: Option<M>,
    content_layers: Vec<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    won_root_chrome_tabs(
        skin,
        size,
        tab_labels,
        [None, None, None, None, None],
        [None, None, None, None, None],
        active_tab,
        game_tab_enabled,
        logout_label,
        logout_probe_key,
        on_logout,
        content_layers,
    )
}

/// Renders the 6-tab `InternetScreen` chrome (`Quick Play`, `Lobby`, `Game`, `Community`, `Options`, `Help`).
#[allow(clippy::too_many_arguments)]
pub fn won_internet_chrome_tabs<'a, M: Clone + 'a, R: UiRenderer + 'a>(
    skin: &WonSkinAssets,
    size: Size,
    tab_labels: [&str; 6],
    tab_probe_keys: [Option<&'static str>; 6],
    tab_on_press: [Option<M>; 6],
    active_tab: usize,
    game_tab_enabled: bool,
    logout_label: &str,
    logout_probe_key: &'static str,
    on_logout: Option<M>,
    content_layers: Vec<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    won_root_chrome_tabs_slice(
        skin,
        size,
        &tab_labels,
        &tab_probe_keys,
        &tab_on_press,
        &skin.layout.internet.internet_tab_x,
        &skin.layout.internet.internet_tab_inactive_x,
        active_tab,
        game_tab_enabled,
        logout_label,
        logout_probe_key,
        on_logout,
        content_layers,
    )
}

/// Variant of [`won_root_chrome`] that also wires optional probe keys and click handlers for each of the 5 top tabs.
#[allow(clippy::too_many_arguments)]
pub fn won_root_chrome_tabs<'a, M: Clone + 'a, R: UiRenderer + 'a>(
    skin: &WonSkinAssets,
    size: Size,
    tab_labels: [&str; 5],
    tab_probe_keys: [Option<&'static str>; 5],
    tab_on_press: [Option<M>; 5],
    active_tab: usize,
    game_tab_enabled: bool,
    logout_label: &str,
    logout_probe_key: &'static str,
    on_logout: Option<M>,
    content_layers: Vec<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    won_root_chrome_tabs_slice(
        skin,
        size,
        &tab_labels,
        &tab_probe_keys,
        &tab_on_press,
        &skin.layout.root.top_tab_x,
        &skin.layout.root.top_tab_inactive_x,
        active_tab,
        game_tab_enabled,
        logout_label,
        logout_probe_key,
        on_logout,
        content_layers,
    )
}

#[allow(clippy::too_many_arguments)]
fn won_root_chrome_tabs_slice<'a, M: Clone + 'a, R: UiRenderer + 'a>(
    skin: &WonSkinAssets,
    size: Size,
    tab_labels: &[&str],
    tab_probe_keys: &[Option<&'static str>],
    tab_on_press: &[Option<M>],
    top_tab_x: &[[f32; 2]],
    top_tab_inactive_x: &[[f32; 2]],
    active_tab: usize,
    game_tab_enabled: bool,
    logout_label: &str,
    logout_probe_key: &'static str,
    on_logout: Option<M>,
    content_layers: Vec<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    let w = size.width.round();
    let h = size.height.round();
    let dw = w - theme::DESIGN.width;
    let dh = h - theme::DESIGN.height;
    let root = &skin.layout.root;
    let border_face = skin.layout.skin.border_face;

    // Edge-anchored native-pixel geometry solved from `RootScreen.cfg` / `LanScreen.cfg`.
    let logo_rect = [root.game_logo[0] + dw, root.game_logo[1], root.game_logo[2] + dw, root.game_logo[3]];
    let bf_w = root.lower_banner_frame[2] - root.lower_banner_frame[0];
    let bf_h = root.lower_banner_frame[3] - root.lower_banner_frame[1];
    let banner_frame_x = ((w - bf_w) * 0.5).floor();
    let banner_frame_y = root.lower_banner_frame[1] + dh;
    let banner_frame_rect = [banner_frame_x, banner_frame_y, banner_frame_x + bf_w, banner_frame_y + bf_h];
    let banner_rect =
        [banner_frame_x + 1.0, banner_frame_y + 1.0, banner_frame_x + bf_w - 1.0, banner_frame_y + bf_h - 1.0];
    let divider_rect = [0.0, root.lower_divider[1] + dh, w, root.lower_divider[3] + dh];
    let sierra_rect = [root.sierra_logo[0], root.sierra_logo[1] + dh, root.sierra_logo[2], root.sierra_logo[3] + dh];
    let logout_rect =
        [root.back_button[0] + dw, root.back_button[1] + dh, root.back_button[2] + dw, root.back_button[3] + dh];
    let tab_frame_rect = [root.tab_frame[0], root.tab_frame[1], root.tab_frame[2] + dw, root.tab_frame[3] + dh];
    let [bl, bt, br, bb] = skin.layout.skin.tab_frame_borders.edges;
    let tab_face_rect = [
        tab_frame_rect[0] + bl as f32,
        tab_frame_rect[1] + bt as f32,
        tab_frame_rect[2] - br as f32,
        tab_frame_rect[3] - bb as f32,
    ];
    let tab_bg_rect = [root.tab_bg[0], root.tab_bg[1], root.tab_bg[2] + dw, root.tab_bg[3] + dh];

    let mut stack = Stack::new().width(Length::Fill).height(Length::Fill);

    // 1. Tiled parchment/marble background (exact 100x100 native-pixel stride)
    stack = stack.push(Element::from(WonTiledBg::new(skin.main_bg_tile.clone(), 100.0, 100.0)));

    // 2. Top-right Empire Earth AoC Logo (166x93)
    stack = stack.push(place_native(
        logo_rect,
        iced_widget::image(skin.game_logo.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .filter_method(image::FilterMethod::Nearest)
            .content_fit(iced_core::ContentFit::Fill),
    ));

    // 3. Inactive top tabs (drawn right-to-left BEFORE TabBorder so left tab's right edge overlaps right tab's left edge)
    let tab_font_px = 18.5;
    let tab_count = tab_labels.len();
    for idx in (0..tab_count).rev() {
        if idx == active_tab {
            continue;
        }
        let label = tab_labels[idx];
        let disabled = idx == 2 && !game_tab_enabled;
        let rect = [
            top_tab_inactive_x[idx][0],
            root.top_tab_inactive_y[0],
            top_tab_inactive_x[idx][1],
            root.top_tab_inactive_y[1],
        ];
        if let Some(key) = tab_probe_keys[idx] {
            let probe_rect = [rect[0] + 4.0, rect[1], rect[2] - 4.0, rect[3]];
            stack = stack.push(place_native(
                probe_rect,
                ProbeWrap::new(key, label, iced_widget::Space::new().width(Length::Fill).height(Length::Fill)),
            ));
        }
        let msg = if disabled { None } else { tab_on_press[idx].clone() };
        stack = stack.push(place_native(
            rect,
            WonButton::new(skin.tabs.clone(), label, tab_font_px, 1.0, 1.0).disabled(disabled).on_press_maybe(msg),
        ));
    }

    // 4. Tab body 2px `3DFace` backing + `bkg_fleet.jpg` (1:1 unstretched 1014x600 clipped to tab interior)
    stack = stack.push(place_native(
        tab_face_rect,
        container(iced_widget::Space::new().width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(border_face)),
                ..Default::default()
            }),
    ));
    stack = stack.push(place_native(tab_bg_rect, WonClippedImage::new(skin.fleet_bg.clone(), 1014.0, 600.0)));

    // 5. Tab body outer 3px border (`TabBorder.png`)
    stack = stack.push(place_native(tab_frame_rect, NineSlicePanel::new(skin.tab_border.clone(), 1.0, 1.0)));

    // 6. Active top tab (drawn ON TOP of TabBorder)
    if active_tab < tab_count {
        let rect =
            [top_tab_x[active_tab][0], root.top_tab_active_y[0], top_tab_x[active_tab][1], root.top_tab_active_y[1]];
        if let Some(key) = tab_probe_keys[active_tab] {
            let probe_rect = [rect[0] + 4.0, rect[1], rect[2] - 4.0, rect[3]];
            stack = stack.push(place_native(
                probe_rect,
                ProbeWrap::new(
                    key,
                    tab_labels[active_tab],
                    iced_widget::Space::new().width(Length::Fill).height(Length::Fill),
                ),
            ));
        }
        stack = stack.push(place_native(
            rect,
            WonButton::new(skin.tabs.clone(), tab_labels[active_tab], tab_font_px, 1.0, 1.0)
                .active(true)
                .on_press_maybe(tab_on_press[active_tab].clone()),
        ));
    }

    // 7. Lower 3D etched separator
    stack = stack.push(place_native(divider_rect, EtchedSeparator));

    // 8. Sierra Logo (bottom-left, 81x21)
    stack = stack.push(place_native(
        sierra_rect,
        iced_widget::image(skin.sierra_logo.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .filter_method(image::FilterMethod::Nearest)
            .content_fit(iced_core::ContentFit::Fill),
    ));

    // 9. Lower Banner Frame (1px sunken bevel) + DefaultBanner.jpg (468x60)
    stack = stack.push(place_native(banner_frame_rect, SunkenFrame3D { thickness: 1.0, fill: Some(Color::BLACK) }));
    stack = stack.push(place_native(
        banner_rect,
        iced_widget::image(skin.default_banner.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .filter_method(image::FilterMethod::Nearest)
            .content_fit(iced_core::ContentFit::Fill),
    ));

    // 10. Logout button (bottom-right, 140x40, MenuButtons.png)
    let btn_font_px = 13.0;
    let logout_btn: Element<'a, M, R> =
        WonButton::new(skin.menu_button.clone(), logout_label, btn_font_px, 1.0, 1.0).on_press_maybe(on_logout).into();
    stack = stack.push(place_native(logout_rect, ProbeWrap::new(logout_probe_key, logout_label, logout_btn)));

    // 11. Caller's tab content and optional modal overlays
    for layer in content_layers {
        stack = stack.push(layer);
    }

    stack.into()
}
