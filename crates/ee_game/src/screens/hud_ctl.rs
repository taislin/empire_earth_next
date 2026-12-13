//! The raw control records are only used by legacy replay tests.
//! The former HUD control operations are confined to the replay tests.

#[cfg(test)]
mod reference;
#[cfg(test)]
pub use reference::*;

/// `GE2DPoint`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScreensPoint {
    pub x: f32,
    pub y: f32,
}

/// Each replay owns its record. Borrow only for the field read or write,
/// so a host callback can invoke another operation on the same record.
#[cfg(test)]
pub struct Rec<T>(std::cell::RefCell<T>);

#[cfg(test)]
impl<T> Rec<T> {
    pub fn new(fields: T) -> Self {
        Self(std::cell::RefCell::new(fields))
    }
    pub fn get<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.0.borrow())
    }
    pub fn set(&self, f: impl FnOnce(&mut T)) {
        f(&mut self.0.borrow_mut())
    }
}

/// The x64 build's float to `unsigned long` conversion (`cvttss2si` to 64 bits, the low 32 kept): NaN and values
/// outside the 64-bit range give 0, negative values wrap.
#[cfg(test)]
pub(crate) fn cvtt_u32(value: f32) -> u32 {
    if value.is_nan() || !(-9.223_372e18..9.223_372e18).contains(&value) {
        0
    } else {
        value as i64 as u32
    }
}

#[cfg(test)]
pub(crate) mod replay;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cvtt_wraps_and_zeroes_as_x64() {
        assert_eq!(cvtt_u32(2.9), 2);
        assert_eq!(cvtt_u32(-1.5), u32::MAX);
        assert_eq!(cvtt_u32(f32::NAN), 0);
        assert_eq!(cvtt_u32(1e19), 0);
        assert_eq!(cvtt_u32(4_294_967_296.0), 0);
        assert_eq!(cvtt_u32(4_294_967_295.0), 0);
    }

    #[test]
    fn rect_keeps_gerectangle_order() {
        let r = EeScreensRect::new(1.0, 2.0, 3.0, 4.0);
        assert_eq!(r.ltrb(), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!((r.bottom, r.left, r.right, r.top), (4.0, 1.0, 3.0, 2.0));
        assert_eq!(core::mem::size_of::<EeScreensRect>(), 16);
    }
}
