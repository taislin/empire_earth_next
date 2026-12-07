//! The UI backgrounds' logic (`User Interface/UIBackground.cpp`, `UIBitmapBackground.cpp`, `UITiledBackground.cpp`,
//! `UILRTiledBackground.cpp`, `UITBTiledBackground.cpp`, `UIStretchedTiledBackground.cpp`, `UIFullBackground.cpp`
//! and `UIForm::DrawBackground`'s tiling): which tiles cover a redraw rectangle and the source and destination
//! rectangles of each, the screen rectangle a background is laid out in, and the moves' and visibility changes'
//! redraws.
//!
//! Each tile is handed to the C++ to draw (a host call: the bitmap's stretch, location and the rasterizer's `Draw`
//! stay C++), in the C++'s order; the last draw's result is returned as the C++ did.

use crate::form_state::and_in_place;
use crate::rect::{um_floor, UiRect};

/// `GERectangle::And(other, out)`: the overlap, `None` when there is none.
pub fn and(r: &UiRect, other: &UiRect) -> Option<UiRect> {
    let mut out = *r;
    and_in_place(&mut out, other).then_some(out)
}

/// The tile kinds' redraws: the tile (its source) and the part to draw (its destination).
pub trait TileHost {
    /// `DrawStrectchedBackground(source, destination)` -> its result.
    fn draw(&mut self, source: UiRect, destination: UiRect) -> i32;
}

/// `UIBitmapBackground::DrawBackground`: the overlap with the background, stretched from the whole background.
pub(crate) fn bitmap_draw(h: &mut impl TileHost, rect: UiRect, redraw: UiRect) -> i32 {
    match and(&redraw, &rect) {
        Some(clip) => h.draw(rect, clip),
        None => 0,
    }
}

/// `UITiledBackground::DrawTiledBackground`: each tile of the rows and columns (`w` x `h` plus one pixel apart from
/// the background's top left), rounded, clipped to `clip` and rounded again.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_tiled(
    host: &mut impl TileHost,
    rect: UiRect,
    clip: UiRect,
    first_row: u32,
    last_row: u32,
    first_column: u32,
    last_column: u32,
    w: f32,
    h: f32,
) -> i32 {
    let mut result = 0;
    let mut row = first_row;
    while row <= last_row {
        let mut column = first_column;
        while column <= last_column {
            let x = column as f32 * (w + 1.0) + rect.left;
            let y = rect.top + (h + 1.0) * row as f32;
            let mut tile = UiRect::new(x, y, x + w, y + h);
            tile.round_to_nearest();
            if let Some(mut clipped) = and(&tile, &clip) {
                clipped.round_to_nearest();
                result = host.draw(tile, clipped);
            }
            if column == u32::MAX {
                break;
            }
            column += 1;
        }
        if row == u32::MAX {
            break;
        }
        row += 1;
    }
    result
}

/// The tiled kinds (`DrawBackground` of the classes that tile).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tiling {
    /// `UITiledBackground`: texture-sized tiles across and down.
    Both,
    /// `UILRTiledBackground`: one row of texture-wide tiles as high as the background.
    LeftRight,
    /// `UITBTiledBackground`: one column of texture-high tiles as wide as the background.
    TopBottom,
    /// `UIStretchedTiledBackground`: a given number of tiles across and down, stretched.
    Stretched { across: f32, down: f32 },
}

/// What a tiling class's `DrawBackground` hands its (virtual) `DrawTiledBackground`: the redraw rectangle's overlap
/// with the background, the rows and columns of tiles under it (longs passed as unsigned longs, as the C++ did) and
/// the tile size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TilePlan {
    pub clip: UiRect,
    pub first_row: u32,
    pub last_row: u32,
    pub first_column: u32,
    pub last_column: u32,
    pub w: f32,
    pub h: f32,
}

/// The `DrawBackground` of a tiling class up to its `DrawTiledBackground` call; `None` when the redraw rectangle
/// misses the background (the C++ returns 0).
pub(crate) fn tiled_plan(kind: Tiling, rect: UiRect, texture: UiRect, redraw: UiRect) -> Option<TilePlan> {
    let clip = and(&redraw, &rect)?;
    let rows = |h: f32| (um_floor((clip.top - rect.top) / h), um_floor((clip.bottom - rect.top) / h));
    let columns = |w: f32| (um_floor((clip.left - rect.left) / w), um_floor((clip.right - rect.left) / w));
    let (w, h, (r0, r1), (c0, c1)) = match kind {
        Tiling::Both => {
            let (w, h) = (texture.width() - 1.0, texture.height() - 1.0);
            (w, h, rows(h), columns(w))
        }
        Tiling::LeftRight => {
            let (w, h) = (texture.width() - 1.0, rect.height());
            (w, h, (0, 0), columns(w))
        }
        Tiling::TopBottom => {
            let (w, h) = (rect.width(), texture.height() - 1.0);
            (w, h, rows(h), (0, 0))
        }
        Tiling::Stretched { across, down } => {
            let (w, h) = (rect.width() / across, rect.height() / down);
            (w, h, rows(h + 1.0), columns(w + 1.0))
        }
    };
    Some(TilePlan {
        clip,
        first_row: r0 as u32,
        last_row: r1 as u32,
        first_column: c0 as u32,
        last_column: c1 as u32,
        w,
        h,
    })
}

/// A full-screen background's tiles: `draw(index, tile, clipped)`.
pub trait FullHost {
    fn draw(&mut self, index: u32, tile: UiRect, clipped: UiRect) -> i32;
}

/// `UIFullBackground::DrawBackground`: the grid of `columns` x `rows` textures, designed for a screen of
/// `designed`, scaled to the window; each tile under the redraw rectangle stretched onto its overlap.
pub(crate) fn full_draw(
    h: &mut impl FullHost,
    redraw: UiRect,
    texture: (u32, u32),
    window: (u32, u32),
    designed: (u32, u32),
    grid: (u32, u32),
) -> i32 {
    let mut result = 0;
    let (columns, rows) = grid;
    let tile_w = window.0 as f32 / designed.0 as f32 * texture.0 as f32;
    let tile_h = window.1 as f32 / designed.1 as f32 * texture.1 as f32;
    let first_row = um_floor(redraw.top / tile_h) as u32;
    let mut last_row = um_floor(redraw.bottom / tile_h) as u32;
    let first_column = um_floor(redraw.left / tile_w) as u32;
    let mut last_column = um_floor(redraw.right / tile_w) as u32;
    if last_row >= rows {
        last_row = rows.wrapping_sub(1);
    }
    if last_column >= columns {
        last_column = columns.wrapping_sub(1);
    }
    let mut row = first_row;
    while row <= last_row {
        let mut column = first_column;
        while column <= last_column {
            let index = columns.wrapping_mul(row).wrapping_add(column);
            let top = row as f32 * tile_h;
            let bottom = top + tile_h - 1.0;
            let left = column as f32 * tile_w;
            let right = left + tile_w - 1.0;
            let tile = UiRect::new(left, top, right, bottom);
            if let Some(clipped) = and(&tile, &redraw) {
                result = h.draw(index, tile, clipped);
            }
            if column == u32::MAX {
                break;
            }
            column += 1;
        }
        if row == u32::MAX {
            break;
        }
        row += 1;
    }
    result
}

/// `UIBFull::DrawBackground`: a form-sized grid of `grid` (columns, rows) tiles, each `texture` (the first tile's
/// texture size) scaled by the form's size plus one over the texture rectangle's; the tiles under the redraw
/// rectangle's overlap with the form (the whole form when they do not overlap: `And` in place leaves it) drawn
/// onto their overlap with it, rows then columns, in tiles `GERectangle(top left, width, height)` lays out (right
/// and bottom one pixel in). The last draw's result (`kErrorOK` without one).
pub(crate) fn bfull_draw(
    h: &mut impl FullHost,
    form: UiRect,
    redraw: UiRect,
    texture: (u32, u32),
    texture_rect: UiRect,
    grid: (u32, u32),
) -> i32 {
    let (columns, rows) = grid;
    let mut draw = form;
    and_in_place(&mut draw, &redraw);
    let tile_w = (form.width() + 1.0) / texture_rect.width() * texture.0 as f32;
    let tile_h = (form.height() + 1.0) / texture_rect.height() * texture.1 as f32;
    let (left, top) = (form.left, form.top);
    let first_row = um_floor((draw.top - top) / tile_h) as u32;
    let mut last_row = um_floor((draw.bottom - top) / tile_h) as u32;
    let first_column = um_floor((draw.left - left) / tile_w) as u32;
    let mut last_column = um_floor((draw.right - left) / tile_w) as u32;
    if last_row >= rows {
        last_row = rows.wrapping_sub(1);
    }
    if last_column >= columns {
        last_column = columns.wrapping_sub(1);
    }
    let mut result = 0;
    let mut row = first_row;
    while row <= last_row {
        let mut column = first_column;
        while column <= last_column {
            let index = columns.wrapping_mul(row).wrapping_add(column);
            let x = column as f32 * tile_w + left;
            let y = row as f32 * tile_h + top;
            let tile = UiRect::new(x, y, x + (tile_w - 1.0), y + (tile_h - 1.0));
            if let Some(clipped) = and(&draw, &tile) {
                result = h.draw(index, tile, clipped);
            }
            if column == u32::MAX {
                break;
            }
            column += 1;
        }
        if row == u32::MAX {
            break;
        }
        row += 1;
    }
    result
}

/// `UIFullBackground::LoadBackground`'s file name of the tile at `row`, `column` (from 0): the name with
/// `_row_column` (from 1) before its extension, the text after its last `.` (kept: a `.` in a directory of a name
/// without one takes the suffix before it), or after the whole name without a `.`. The C++ built the first form in a
/// 256-byte buffer and the numbers of the second in 3 bytes; past those (names over 240 bytes, grids over 99) it
/// wrote past them, here the name is whole. `NUL`-terminated, as `name` is.
pub(crate) fn full_tile_name(name: &[u8], row: u32, column: u32) -> Vec<u8> {
    let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())];
    // `%ld` of an unsigned long, as `sprintf` and `PlatIToA` printed it
    let (row, column) = (row.wrapping_add(1) as i32, column.wrapping_add(1) as i32);
    let mut out = Vec::with_capacity(name.len() + 16);
    match name.iter().rposition(|&b| b == b'.') {
        Some(dot) => {
            out.extend_from_slice(&name[..dot]);
            out.extend_from_slice(format!("_{row}_{column}").as_bytes());
            out.extend_from_slice(&name[dot..]);
        }
        None => {
            out.extend_from_slice(name);
            out.extend_from_slice(format!("_{row}_{column}").as_bytes());
        }
    }
    out.push(0);
    out
}

/// The rectangle a background is laid out in: the window, inclusive coordinates unless `exclusive`
/// (`UIBackground::Open`; `RelayoutBackground` always inclusive).
pub(crate) fn screen_rect(width: u32, height: u32, exclusive: bool) -> UiRect {
    let offset = if exclusive { 0.0 } else { 1.0 };
    UiRect::new(0.0, 0.0, width as f32 - offset, height as f32 - offset)
}

/// A background's form as its moves and visibility changes ask about it.
pub trait MoveHost {
    /// `mIsVisible`, `mRectangle`.
    fn visible(&self) -> bool;
    fn set_visible(&mut self, v: bool);
    fn rect(&self) -> UiRect;
    fn set_rect(&mut self, r: UiRect);
    /// `mForm == mForm->GetManager()->GetCurrentForm()`.
    fn form_is_current(&self) -> bool;
    /// The form's `LockDrawBackground` / `UnlockDrawBackground`.
    fn lock(&mut self);
    fn unlock(&mut self);
    /// The form's `RedrawIntersectControls(r)` and the manager's `AddDirtyRectangle(r, form)`.
    fn redraw(&mut self, r: UiRect);
    fn dirty(&mut self, r: UiRect);
}

/// `UIBackground::SetRectangle`: moved under the form's lock; on the current form, the old and the new area redrawn.
pub fn set_rectangle(h: &mut impl MoveHost, r: UiRect) {
    let current = h.visible() && h.form_is_current();
    h.lock();
    if current {
        let old = h.rect();
        h.redraw(old);
        let old = h.rect();
        h.dirty(old);
    }
    h.set_rect(r);
    if current {
        let new = h.rect();
        h.redraw(new);
        let new = h.rect();
        h.dirty(new);
    }
    h.unlock();
}

/// `UIBackground::SetVisibility`: a change shown or hidden under the form's lock, its area redrawn.
pub(crate) fn set_visibility(h: &mut impl MoveHost, visible: bool) {
    if visible == h.visible() {
        return;
    }
    h.lock();
    h.set_visible(visible);
    let r = h.rect();
    h.redraw(r);
    let r = h.rect();
    h.dirty(r);
    h.unlock();
}

/// `UIForm::DrawBackground(bitmap, rect, draw, tile)`: a bitmap tiled over the tile area from its top left, one piece
/// per tile under the rectangle; `draw(piece, location)` gets the piece of the bitmap's draw rectangle and where it
/// goes. The tile size is the draw rectangle's, floored to whole pixels.
pub trait FormTileHost {
    fn draw(&mut self, piece: UiRect, location: (f32, f32));
}

/// See [`FormTileHost`].
pub(crate) fn form_tiles(h: &mut impl FormTileHost, rect: UiRect, draw: UiRect, tiles: UiRect) {
    let Some(clipped) = and(&rect, &tiles) else {
        return;
    };
    let tile_w = um_floor(draw.width()) as u32;
    let tile_h = um_floor(draw.height()) as u32;
    let first_row = um_floor((clipped.top - tiles.top) / tile_h as f32) as u32;
    let last_row = um_floor((clipped.bottom - tiles.top) / tile_h as f32) as u32;
    let first_column = um_floor((clipped.left - tiles.left) / tile_w as f32) as u32;
    let last_column = um_floor((clipped.right - tiles.left) / tile_w as f32) as u32;
    let mut row = first_row;
    while row <= last_row {
        let mut column = first_column;
        while column <= last_column {
            let px = tiles.left + column.wrapping_mul(tile_w) as f32;
            let py = tiles.top + row.wrapping_mul(tile_h) as f32;
            let mut tile = UiRect::new(px, py, px + tile_w as f32, py + tile_h as f32);
            if and_in_place(&mut tile, &clipped) && tile.width() > 0.0 && tile.height() > 0.0 {
                let location = (tile.left, tile.top);
                let (ox, oy) = (draw.left, draw.top);
                tile.left = tile.left + ox - px;
                tile.right = tile.right + ox - px;
                tile.bottom = oy + tile.bottom - py;
                tile.top = tile.top + oy - py;
                h.draw(tile, location);
            }
            if column == u32::MAX {
                break;
            }
            column += 1;
        }
        if row == u32::MAX {
            break;
        }
        row += 1;
    }
}

#[cfg(test)]
mod bfull_tests;
#[cfg(test)]
mod tests;
