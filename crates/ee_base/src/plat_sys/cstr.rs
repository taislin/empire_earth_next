//! Heap-allocation helper shared by the implementations.

#[cfg(test)]
/// `strncpy` of a string without its terminator: at most `dst.len()` bytes copied, the rest of `dst` zero-filled. The
/// result is terminated only when `src` is shorter than `dst`, as `strncpy`.
pub fn strncpy(dst: &mut [u8], src: &[u8]) {
    let n = src.len().min(dst.len());
    dst[..n].copy_from_slice(&src[..n]);
    dst[n..].fill(0);
}

/// Allocates `value` on the heap and returns a raw pointer to be freed with `Box::from_raw`.
pub fn try_box<T>(value: T) -> *mut T {
    Box::into_raw(Box::new(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strncpy_copies_and_pads() {
        let mut d = [0xAAu8; 8];
        strncpy(&mut d[..5], b"abc");
        assert_eq!(&d, b"abc\0\0\xAA\xAA\xAA");
    }

    #[test]
    fn strncpy_truncates_without_terminator() {
        let mut d = [0xAAu8; 4];
        strncpy(&mut d, b"abcdef");
        assert_eq!(&d, b"abcd");
        let mut empty = [1u8; 2];
        strncpy(&mut empty, b"");
        assert_eq!(empty, [0, 0]);
    }

    #[test]
    fn try_box_holds_the_value() {
        let p = try_box(0x1234_5678u64);
        assert!(!p.is_null());
        let b = unsafe { Box::from_raw(p) };
        assert_eq!(*b, 0x1234_5678);
    }
}
