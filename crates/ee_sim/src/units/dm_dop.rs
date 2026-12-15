//! Ownership of image links, unit references and media during load and repair.
use super::dm_body::{free, DmHost, Records};

/// Only supplied links are changed. A supplied zero clears a link.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Links {
    pub unit: Option<u64>,
    pub player: Option<u64>,
    pub tile: Option<u64>,
}
/// The fields needed immediately after updating links. A simple image has no
/// model tail; a complex one carries the transform and any pre-existing values
/// required by partial file reads.
#[derive(Default)]
pub struct LinkedImage {
    pub unit: u64,
    pub complex: Option<super::obj_fields::EeUnitsComplexDopFields>,
}

pub trait ImageRecord: DmHost {
    fn update(&mut self, image: u64, links: Links) -> LinkedImage;
    fn reference(&mut self, unit: u64);
    fn release(&mut self, unit: u64);
    fn media(&mut self, unit: u64, load: bool);
    fn resolve_unit(&self, id: u32) -> u64;
    fn write_flag(&mut self, flag: bool) -> i64;
    fn write_id(&mut self, id: u32) -> i64;
}

/// Retain the image's media owner before invoking any release callbacks.
pub(super) fn release_references<H: ImageRecord + ?Sized, R>(
    h: &mut H,
    d: u64,
    retain: impl FnOnce(&H::View) -> R,
) -> R {
    let (image, owner) = h.read(|v| (v.image(d), retain(v)));
    if image.unit != 0 {
        if !image.complex {
            h.media(image.unit, false)
        }
        h.release(image.unit);
    }
    owner
}

impl Links {
    pub(super) const CLEAR: Self = Self { unit: Some(0), player: Some(0), tile: Some(0) };
}

pub fn clear<H: ImageRecord + ?Sized, R>(
    h: &mut H,
    d: u64,
    retain: impl FnOnce(&H::View) -> R,
) -> (R, Option<crate::world::unit_class_fields::GraphicObjectHandle>) {
    let owner = release_references(h, d, retain);
    (owner, h.update(d, Links::CLEAR).complex.map(|c| c.mModel))
}

/// Link the image and return whether its complex tail needs initialization.
pub fn initialize<H: ImageRecord + ?Sized>(h: &mut H, d: u64, unit: u64, player: u64, tile: u64) -> bool {
    let image = h.update(d, Links { unit: Some(unit), player: Some(player), tile: None });
    if image.complex.is_none() {
        h.media(image.unit, true)
    }
    h.reference(unit);
    h.update(d, Links { tile: Some(tile), ..Default::default() });
    image.complex.is_some()
}

/// Preserve the target kind across reference callbacks.
pub fn initialize_copy<H: ImageRecord + ?Sized>(h: &mut H, d: u64, other: u64, player: u64) -> bool {
    let target = h.update(d, Links { player: Some(player), ..Default::default() });
    let unit = h.read(|v| v.image(other).unit);
    h.reference(unit);
    let source = h.read(|v| v.image(other));
    let image = h.update(d, Links { unit: Some(source.unit), tile: Some(source.tile), player: None });
    if image.complex.is_none() {
        h.media(image.unit, true)
    }
    target.complex.is_some()
}

pub fn load<H: ImageRecord + ?Sized>(h: &mut H, d: u64, file: u64) -> (i64, LinkedImage) {
    let status = h.set_file(file);
    if status != 0 {
        return (status, LinkedImage::default());
    }
    let id = h.read_value();
    h.update(d, Links { unit: Some(u64::from(id)), ..Default::default() });
    let (status, index) = h.read_coordinate();
    let image = h.update(d, Links { player: Some(index as u64), ..Default::default() });
    (status, image)
}

#[derive(Default, Clone, Copy)]
pub(super) struct SavedImage {
    pub unit: u32,
    pub player: i32,
    pub model: Option<u32>,
}

pub(super) fn repair_pointers<H: ImageRecord + ?Sized>(h: &mut H, d: u64, saved: SavedImage) -> i64 {
    let unit = h.resolve_unit(saved.unit);
    h.update(d, Links { unit: Some(unit), ..Default::default() });
    if unit != 0 {
        h.reference(unit)
    }
    let player = h.read(|v| v.player_at(i64::from(saved.player)));
    h.update(d, Links { player: Some(player), ..Default::default() });
    let image = h.read(|v| v.image(d));
    if unit == 0 || player == 0 {
        if image.complex {
            return 9;
        }
        // A surviving unit's media must balance the unload performed by clear.
        if image.unit != 0 {
            h.media(image.unit, true)
        }
        free(h, d);
    } else if !image.complex {
        h.link(image.tile, d, true);
        let unit = h.read(|v| v.image(d).unit);
        h.media(unit, true);
    }
    0
}

#[derive(Default)]
pub(super) struct SaveRecord<T> {
    pub ids: Option<(u32, u32)>,
    pub tail: Option<T>,
}

pub(super) trait SaveView {
    type Tail;
    fn save_record(&self, handle: u64) -> SaveRecord<Self::Tail>;
}

/// The scalar file writes go directly to disk or memory. Copy all fields
/// before starting I/O, and stop at the first failed write. A missing live
/// ID skips the base only, leaving a complex image's tail intact.
pub(super) fn save<T>(image: SaveRecord<T>, h: &mut (impl ImageRecord + ?Sized), file: u64) -> Result<Option<T>, i64> {
    let status = h.set_file(file);
    if status != 0 {
        return Err(status);
    }
    if let Some((unit, viewer)) = image.ids {
        let status = h.write_flag(image.tail.is_some());
        if status != 0 {
            return Err(status);
        }
        for id in [unit, viewer] {
            let status = h.write_id(id);
            if status != 0 {
                return Err(status);
            }
        }
    }
    Ok(image.tail)
}

#[cfg(test)]
#[path = "dm_dop_tests.rs"]
mod tests;
