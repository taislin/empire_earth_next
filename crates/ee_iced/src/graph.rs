//! Grid positions for the post-game timeline. Coordinates are inclusive and rounded only at paint time.

/// Positions from the near edge to the far edge of an axis split into equal intervals.
/// Zero divisions preserve the undefined coordinate recorded for empty legacy plots.
pub fn grid_positions(start: f32, extent: f32, divisions: u32) -> impl Iterator<Item = f32> {
    let step = extent / divisions as f32;
    (0..=divisions).map(move |index| start + index as f32 * step)
}

#[cfg(test)]
mod replay;
