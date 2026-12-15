//! TEST ONLY: the simulation capture's records as Rust builds them (ee/EESimCapture.h; the writer and its filters are
//! capture.rs): a record's little-endian fields, the FNV-1a digests the records hold, and the hulls' and areas'
//! geometry records (HULL, AREA; lle/U2DPolygon.h), moved from EEAIContinentCapture.cpp in the game's leaves round 1.

use super::capture::Recording;
use std::sync::Arc;

/// The FNV-1a 64 basis the captures' digests use.
/// cbindgen:ignore
pub const FNV_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// The FNV-1a 64 prime.
/// cbindgen:ignore
pub const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a 64 of `bytes`, continuing `hash`.
pub fn fnv(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash = (hash ^ u64::from(b)).wrapping_mul(FNV_PRIME);
    }
    hash
}

/// The FNV-1a of the C++ capture (`Fnv`, `FnvValue`).
#[derive(Clone, Copy)]
pub struct Fnv(pub u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(FNV_BASIS)
    }
}

impl Fnv {
    pub fn bytes(&mut self, data: &[u8]) {
        self.0 = fnv(self.0, data);
    }
    pub fn u8(&mut self, v: u8) {
        self.bytes(&[v]);
    }
    pub fn u16(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.bytes(&v.to_le_bytes());
    }
}

/// A record's payload being written (the C++'s `U32`, `I32`, `F32`, `Hash64`).
#[derive(Default)]
pub struct Payload(pub Vec<u8>);

impl Payload {
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn i32(&mut self, v: i32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn hash64(&mut self, v: u64) -> &mut Self {
        self.u32(v as u32).u32((v >> 32) as u32)
    }
}

/// The capture's tag of a four-letter name (`EECaptureTag`).
pub fn tag(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

/// A record being built (`EESimCaptureRecord`): little-endian fields.
#[derive(Debug, Default, Clone)]
pub struct Record {
    pub tag: u32,
    pub data: Vec<u8>,
    // Capture scopes can span reentrant calls. Keep the emitting session,
    // never a World borrow or a writer lock, until the record is committed.
    owner: Option<Arc<Recording>>,
}

impl Record {
    /// Build just the bytes when the surrounding capture supplies the sink.
    pub(crate) fn payload(tag: u32) -> Self {
        Self { tag, data: Vec::new(), owner: None }
    }

    /// Bind a record to its originating session before running callbacks.
    pub fn for_recording(tag: u32, owner: Arc<Recording>) -> Self {
        Self { tag, data: Vec::new(), owner: Some(owner) }
    }

    pub fn u32(&mut self, v: u32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.data.extend_from_slice(b);
    }
    pub fn commit(&self) {
        if let Some(owner) = &self.owner {
            owner.commit(self.tag, &self.data);
        }
    }
}

// ---- the hulls' and the areas' geometry records (lle/U2DPolygon.h: HULL, AREA; was EEAIContinentCapture.cpp)
/// The FNV-1a 32 of points (x, y as 32-bit words): a hull's identity in the geometry records.
pub fn geom_points_hash(points: impl IntoIterator<Item = (i32, i32)>) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for (x, y) in points {
        for b in x.to_le_bytes().into_iter().chain(y.to_le_bytes()) {
            hash = (hash ^ u32::from(b)).wrapping_mul(0x0100_0193);
        }
    }
    hash
}

/// Only these tag and operation pairs exist in the geometry capture format.
#[derive(Clone, Copy)]
pub(crate) enum Geometry {
    SetHullPoints,
    ClosestOutline,
    HullContains,
    ClosestPoints,
    ContinentClosestPoints,
    ClosestHullPoint,
    HullDistance,
    Tiles,
    ShoreInRegions,
}

impl Record {
    /// A HULL or AREA record starts with the operation number.
    pub(crate) fn geometry(kind: Geometry, owner: Arc<Recording>) -> Self {
        const HULL: u32 = u32::from_le_bytes(*b"HULL");
        const AREA: u32 = u32::from_le_bytes(*b"AREA");
        let (tag, number) = match kind {
            Geometry::SetHullPoints => (HULL, 1),
            Geometry::ClosestOutline => (HULL, 2),
            Geometry::HullContains => (HULL, 6),
            Geometry::ClosestPoints => (AREA, 1),
            Geometry::ContinentClosestPoints => (AREA, 2),
            Geometry::ClosestHullPoint => (AREA, 3),
            Geometry::HullDistance => (AREA, 4),
            Geometry::Tiles => (AREA, 5),
            Geometry::ShoreInRegions => (AREA, 6),
        };
        let mut record = Self::for_recording(tag, owner);
        record.u32(number);
        record
    }

    pub(crate) fn geom_point(&mut self, x: i32, y: i32) {
        self.i32(x);
        self.i32(y);
    }

    /// The point count followed by either the points themselves or their FNV-1a digest.
    pub(crate) fn geom_points<I>(&mut self, points: I, whole: bool)
    where
        I: IntoIterator<Item = (i32, i32)>,
        I::IntoIter: ExactSizeIterator,
    {
        let iter = points.into_iter();
        self.i32(iter.len() as i32);
        if whole {
            for (x, y) in iter {
                self.geom_point(x, y);
            }
        } else {
            self.u32(geom_points_hash(iter));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_matches_the_reference_values() {
        assert_eq!(fnv(FNV_BASIS, b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv(FNV_BASIS, b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv(FNV_BASIS, b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn record_fields_are_little_endian() {
        let mut r = Record::payload(0x4b43_5756);
        r.u32(1);
        r.i32(-2);
        r.f32(1.0);
        r.u64(0x0102_0304_0506_0708);
        assert_eq!(r.data, [1, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff, 0, 0, 0x80, 0x3f, 8, 7, 6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn geometry_records_hash_or_list_points() {
        let pts = [(1, 2), (-3, 4)];
        let mut rec = Record::geometry(Geometry::HullContains, Arc::default());
        rec.i32(-1);
        rec.geom_points(pts, false);
        let mut other = Record::geometry(Geometry::HullDistance, Arc::default());
        other.f32(1.5);
        rec.geom_points(pts, true);
        rec.geom_point(5, 6);
        assert_eq!(rec.tag, 0x4c4c_5548);
        assert_eq!(other.tag, 0x4145_5241);
        assert_eq!(other.data, [4, 0, 0, 0, 0, 0, 192, 63]);
        let mut want = Record::payload(0x4c4c_5548);
        want.u32(6);
        want.i32(-1);
        want.i32(2);
        want.u32(geom_points_hash([(1, 2), (-3, 4)]));
        for v in [2, 1, 2, -3, 4, 5, 6] {
            want.i32(v);
        }
        assert_eq!(rec.data, want.data);
        // FNV-1a 32 of no bytes is the basis; of the bytes 1,0,0,0, 2,0,0,0 the reference fold
        assert_eq!(geom_points_hash([]), 0x811c_9dc5);
        let mut h: u32 = 0x811c_9dc5;
        for b in [1u8, 0, 0, 0, 2, 0, 0, 0] {
            h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
        }
        assert_eq!(geom_points_hash([(1, 2)]), h);
    }
}
