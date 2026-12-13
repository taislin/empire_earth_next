//! A forest's RegrowTrees (AI Thread cluster round 8; was EEAIContinentManager.cpp's): new trees at random forest tiles
//! round a felled one; the areas' random points (AI Thread cluster round 9; were EEAIRectangleArea.cpp's
//! AreaRandomPoint and EEAIRectangleArea::GetRandomPoint). What only C++ holds is one host case each
//! (EE_ASTAR_CM_* 46..49). (UpdateWallUnit is the Paths lane's: cm_unit.rs.)

#![cfg(not(test))]
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::astar::cm_io::{self, EeAStarCmIo};

/// `gPhysics->GetRandom(i0, i1)` (the longs')
pub const EE_ASTAR_CM_RANDOM_RANGE: i32 = 46;
/// `gUnitClassTable[kUnitTypeResEagle]->CreateUnit(i0, i1, 0, false, NULL)->mComplexUnit`; its `mIsRegrowing = true`
pub const EE_ASTAR_CM_REGROW_UNIT: i32 = 47;
pub const EE_ASTAR_CM_SET_REGROWING: i32 = 48;
/// `&gPhysics->mRandom` (the physics' `URandom`, an `EeURandom`)
pub const EE_ASTAR_CM_PHYSICS_RANDOM: i32 = 49;
/// One `gPhysics->mRandom.Generate()` draw returned as `f32::to_bits() as i64`.
pub const EE_ASTAR_CM_PHYSICS_RANDOM_DRAW: i32 = 50;

fn host(op: i32, h: u64, i: [i64; 4]) -> i64 {
    let mut io = EeAStarCmIo { h: [h, 0], i };
    cm_io::call_host(op, &mut io)
}

/// `EEAIForest::RegrowTrees`: when the tile is in the forest, `count` trees (unit type 0x147) at random forest
/// tiles within `radius` of it (11 tries each, else the tile), flagged as regrowing -> whether it is in the forest.
pub fn ee_astar_forest_regrow(forest: u64, x: i32, y: i32, radius: i32, count: i32) -> bool {
    if !cm_io::contains(forest, x, y) {
        return false;
    }
    // U2DRectangle: Set((x, y)), then Grow(radius, true)
    let (left, top) = ((x - radius).max(0), (y - radius).max(0));
    let (right, bottom) = (x + radius, y + radius);
    for _ in 0..count.max(0) {
        let mut point = (x, y);
        let mut found = false;
        let mut tries = 10;
        while tries >= 0 && !found {
            let ty = host(EE_ASTAR_CM_RANDOM_RANGE, 0, [top as i64, bottom as i64, 0, 0]) as i32;
            let tx = host(EE_ASTAR_CM_RANDOM_RANGE, 0, [left as i64, right as i64, 0, 0]) as i32;
            point = (tx, ty);
            found = cm_io::contains(forest, tx, ty);
            tries -= 1;
        }
        if !found {
            point = (x, y);
        }
        let unit = host(EE_ASTAR_CM_REGROW_UNIT, 0, [point.0 as i64, point.1 as i64, 0, 0]) as u64;
        host(EE_ASTAR_CM_SET_REGROWING, unit, [0; 4]);
    }
    true
}

/// `EEAIArea::AreaRandomPoint`: a random tile of the area from the physics' stream (`URandom::Generate` draws, as
/// the tile set's `GetRandomPoint(gPhysics->mRandom)`), (0, 0) when it is empty.
pub(crate) fn ee_astar_area_random_point(area: u64) -> crate::astar::hull::EeHullPoint {
    crate::astar::cm_inline::area_random_point(area, || {
        f32::from_bits(host(EE_ASTAR_CM_PHYSICS_RANDOM_DRAW, 0, [0; 4]) as u32)
    })
}

/// `EEAIRectangleArea::GetRandomPoint` uses a shuffled on-map fallback
/// when the initial tile is outside the map.
pub(crate) fn ee_astar_rect_random_point(area: u64) -> crate::astar::hull::EeHullPoint {
    let result = ee_astar_area_random_point(area);
    let tiles =
        crate::world::game_hooks::with_world(|world| crate::astar::cm_inline::rect_candidates(world, area, result));
    let pick = crate::astar::cm_inline::rect_on_map_point(tiles, |a, b| {
        host(EE_ASTAR_CM_RANDOM_RANGE, 0, [a as i64, b as i64, 0, 0]) as i32
    });
    pick.map_or(result, |p| crate::astar::hull::EeHullPoint::new(p.x, p.y))
}
