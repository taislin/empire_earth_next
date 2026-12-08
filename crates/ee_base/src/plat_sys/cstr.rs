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
#[path = "cstr_tests.rs"]
mod tests;
