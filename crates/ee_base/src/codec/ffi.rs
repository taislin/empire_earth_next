//! The C ABI behind `UEncryption` string forwarders still called by downstream crates.

#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::c_void;
use std::slice;

use crate::codec::encryption;

/// Receives output bytes (the forwarder copies them into a `UString`). Valid only during the call.
pub type EeCodecSink = unsafe extern "C" fn(context: *mut c_void, bytes: *const u8, length: usize);

/// `UEDecryptUString`. Returns whether the checksum matches.
///
/// # Safety
/// `text` is valid for `length` bytes; `sink` is called once.
pub unsafe fn ee_ue_decrypt_ustring(text: *const u8, length: usize, sink: EeCodecSink, context: *mut c_void) -> bool {
    // SAFETY: caller's contract on `text`/`length` and `sink`/`context`.
    unsafe {
        let input = if length == 0 { &[] } else { slice::from_raw_parts(text, length) };
        let (out, ok) = encryption::decrypt_ustring(input);
        sink(context, out.as_ptr(), out.len());
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn collect(context: *mut c_void, data: *const u8, length: usize) {
        // SAFETY: `context` is a `&mut Vec<u8>` passed by the test; `data` is valid for `length` bytes.
        unsafe {
            let out = &mut *context.cast::<Vec<u8>>();
            if length != 0 {
                out.extend_from_slice(slice::from_raw_parts(data, length));
            }
        }
    }

    #[test]
    fn encryption_entry_points_round_trip() {
        let out = encryption::encrypt_ustring(b"hello", 256);
        let mut text: Vec<u8> = Vec::new();
        assert!(unsafe {
            ee_ue_decrypt_ustring(out.as_ptr(), out.len(), collect, std::ptr::from_mut(&mut text).cast())
        });
        assert_eq!(text, b"hello");
    }
}
