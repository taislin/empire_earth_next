//! Plain scalar records for [`Map`](crate::world::Map): `EeUnitsRtsMapFields`, `EeUnitsMapFields`,
//! `EeMapColoredRectangle`, and `EeMapTileRun`.

#![allow(non_snake_case)]

/// `RTSMap`'s plain members (ee/EEMap.h).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsRtsMapFields {
    /// the constructor's tile size (copied to `gMapTileSize`)
    pub mF1955F4: f32,
    pub mF1955F8: f32,
    pub mF1955FC: f32,
    pub mL195600: i32,
    pub mL195604: i32,
    pub mL195608: i32,
    pub mL19560C: i32,
    /// saved: `Create`'s height
    pub mL195610: i32,
    /// saved: `Create`'s width
    pub mL195614: i32,
    /// tiles per side
    pub mSize: i32,
    /// saved: the player count
    pub mU19561C: u32,
    /// the tiles exist
    pub mB195620: bool,
}

/// `EEMap`'s plain members (ee/EEMap.h).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsMapFields {
    /// saved
    pub mMapCharacteristics: u32,
    /// saved: the base terrain
    pub mU195650: u32,
    /// the next free entry of the tile array
    pub mNextTile: u32,
    pub mTileArrayCount: u32,
    /// saved: the cliff terrain
    pub mU19565C: u32,
    /// `ComputeChecksum` checks 64 x 64 tiles from here
    pub mChecksumCursor: u32,
}

/// A coloured tile rectangle (`RTSColoredRectangle`): the rectangle (bottom, left, right, top),
/// its colour, its opacity (0: the terrain's snapshot erases it) and a long.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeMapColoredRectangle {
    pub mRect: [i32; 4],
    pub mColor: [f32; 3],
    pub mOpacity: f32,
    pub mL20: i32,
}

/// A straight run of tiles from (`mStartX`, `mStartY`) to (`mEndX`, `mEndY`) (`RTSMapTileRun`):
/// a continent outline's piece, drawn as grid lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeMapTileRun {
    pub mStartX: i32,
    pub mStartY: i32,
    pub mEndX: i32,
    pub mEndY: i32,
}
