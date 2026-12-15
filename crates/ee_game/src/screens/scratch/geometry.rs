//! Results passed between successive screen picking and placement calls.
//! Each sequence runs on its caller's thread. Map callbacks write locals and
//! publish the result only after returning, so no borrow spans a callback.
use std::cell::Cell;

use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeVector};

const ORIGIN: Ge3DPoint = Ge3DPoint::new(0., 0., 0.);

thread_local! {
    pub(crate) static UNIT_POINT: Cell<Ge3DPoint> = const { Cell::new(ORIGIN) };
    pub(crate) static HOT_KEY_TARGET: Cell<Ge3DPoint> = const { Cell::new(ORIGIN) };
    pub(crate) static MOUSE_POINT: Cell<Ge3DPoint> = const { Cell::new(ORIGIN) };
    pub(crate) static MOUSE_IN_RANGE: Cell<bool> = const { Cell::new(false) };
    pub(crate) static CURSOR_SHIELDED: Cell<bool> = const { Cell::new(false) };
    pub(crate) static WALL_TILE: Cell<[i32; 2]> = const { Cell::new([0, 0]) };
    pub(crate) static SCREEN_LINE: Cell<Ge3DLine> = const {
        Cell::new(Ge3DLine { start: ORIGIN, direction: GeVector::new(0., 0., 0.) })
    };
    pub(crate) static PICK_POINT: Cell<Ge3DPoint> = const { Cell::new(ORIGIN) };
    // The paint tools only use the presence and height of the picked tile.
    pub(crate) static PICK_HEIGHT: Cell<Option<f32>> = const { Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_on_another_thread_do_not_replace_the_active_screen_pick() {
        let original = Ge3DPoint::new(3., 4., 1.);
        PICK_POINT.set(original);
        PICK_HEIGHT.set(Some(0.));
        std::thread::spawn(|| {
            assert_eq!(PICK_POINT.get(), ORIGIN);
            assert_eq!(PICK_HEIGHT.get(), None);
            PICK_POINT.set(Ge3DPoint::new(9., 8., 7.));
            PICK_HEIGHT.set(Some(7.));
        })
        .join()
        .unwrap();
        assert_eq!(PICK_POINT.take(), original);
        assert_eq!(PICK_HEIGHT.take(), Some(0.));
    }
}
