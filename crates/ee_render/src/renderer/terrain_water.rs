//! The terrain mesh's water animation: `SetGlobalWaterState`'s texture grid and `UpdateWaterAnimation`'s step
//! (`GETerrainMesh.cpp`). Drawing only: the simulation never reads them.

use ee_base::math::um::lrintf;

/// The side of `SetGlobalWaterState`'s water texture grid.
pub const WATER_GRID: usize = 33;

/// `SetGlobalWaterState`'s 33 x 33 grid of water texture indices over `texture_count` textures: a fresh `URandom`
/// (seed 1) draws one in 0..texture_count per cell, `UMFloatToLong` of `Generate() * count`, the count itself clamped
/// to the last.
pub fn water_texture_indices(texture_count: i32) -> Vec<Vec<u32>> {
    let mut random = ee_base::random::URandom::new(0);
    let last = texture_count.wrapping_sub(1);
    let mut grid = vec![vec![0u32; WATER_GRID]; WATER_GRID];
    for row in grid.iter_mut() {
        for cell in row.iter_mut() {
            let mut index = lrintf(random.generate() * (last.wrapping_add(1)) as f32) as i32;
            if index == last.wrapping_add(1) {
                index = last;
            }
            *cell = index as u32;
        }
    }
    grid
}

/// `UpdateWaterAnimation`'s step at clock `now`: the whole periods elapsed since `last` advance the frame (modulo the
/// frame count) and the last time; `None` before a period has passed.
pub fn water_animation_step(now: u32, last: u32, period: u32, frame: u32, frame_count: u32) -> Option<(u32, u32)> {
    let elapsed = now.wrapping_sub(last);
    if elapsed < period {
        return None;
    }
    let frames = elapsed / period;
    Some((frame.wrapping_add(frames) % frame_count, last.wrapping_add(period.wrapping_mul(frames))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_water_grid_draws_from_a_fresh_generator_in_range() {
        let g = water_texture_indices(6);
        assert_eq!(g.len(), WATER_GRID);
        assert!(g.iter().all(|r| r.len() == WATER_GRID && r.iter().all(|&i| i < 6)));
        // URandom(1): the first draw is 0x343fd + 0x269ec3 over 2^31; its index at 6 textures
        let mut r = ee_base::random::URandom::new(1);
        let first = lrintf(r.generate() * 6.0) as u32;
        assert_eq!(g[0][0], first);
        assert_eq!(water_texture_indices(6), g); // the same every time
        assert!(water_texture_indices(1).iter().all(|r| r.iter().all(|&i| i == 0)));
    }

    #[test]
    fn the_water_animation_advances_by_whole_periods() {
        assert_eq!(water_animation_step(100, 50, 80, 0, 4), None);
        assert_eq!(water_animation_step(130, 50, 80, 0, 4), Some((1, 130)));
        assert_eq!(water_animation_step(300, 50, 80, 3, 4), Some((2, 290))); // 3 periods: frame (3 + 3) % 4
        assert_eq!(water_animation_step(10, 0xffff_fff0, 80, 0, 4), None); // the clock wrapped: 26 elapsed
    }
}
