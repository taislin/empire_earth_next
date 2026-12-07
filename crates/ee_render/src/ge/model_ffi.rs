//! The C ABI of the model `GEModel::StoreLoaded` stores (`model_store.rs`; the Rust model, `modobj.rs`, reads it).
//! `ee_openformats` decodes a glTF into a [`CemModel`] (`ee_of_find_model`, sub-models included), which the C++
//! hands to the model (opaque to it as `EeGeCemModel`) and frees with `ee_ge_cem_free`. The views the C++ walked it
//! through and the geometry's wrappers went with the C++ `GEModel` (R4.3, ninth part).

use crate::ge::model_store::CemModel;

/// One entry of the shared frames map (`std::map<unsigned long, long>`: frame, offset to the frame it shares).
#[derive(Clone, Copy, Debug)]
pub struct EeGeSharedFrame {
    pub frame: u32,
    pub offset: i32,
}

/// The shared frames a model load hands its file and its store (`GEModelManager::LoadModel`): `count` entries in the
/// frames' order (the original's `std::map<unsigned long, long>`; `frames` NULL when there are none).
#[derive(Clone, Copy, Debug)]
pub struct EeGeSharedFrames {
    pub frames: *const EeGeSharedFrame,
    pub count: usize,
}

impl EeGeSharedFrames {
    /// None shared.
    pub const NONE: EeGeSharedFrames = EeGeSharedFrames { frames: std::ptr::null(), count: 0 };

    /// The entries of `shared` (none for NULL, a NULL list or a count of 0).
    ///
    /// # Safety
    /// `shared` is NULL or valid, its frames NULL or holding its count of entries.
    pub unsafe fn entries<'a>(shared: *const EeGeSharedFrames) -> &'a [EeGeSharedFrame] {
        // SAFETY: the caller's contract
        unsafe {
            match shared.as_ref() {
                Some(s) if !s.frames.is_null() && s.count != 0 => std::slice::from_raw_parts(s.frames, s.count),
                _ => &[],
            }
        }
    }

    /// The entries of `frames` (which must outlive the load).
    pub fn of(frames: &[EeGeSharedFrame]) -> EeGeSharedFrames {
        if frames.is_empty() {
            return Self::NONE;
        }
        EeGeSharedFrames { frames: frames.as_ptr(), count: frames.len() }
    }
}

/// Frees a model (`ee_of_find_model`'s; not a sub-model's handle).
///
/// # Safety
/// `model` came from `ee_of_find_model` and is freed once.
pub unsafe fn ee_ge_cem_free(model: *mut CemModel) {
    if !model.is_null() {
        // SAFETY: the caller's contract
        drop(unsafe { Box::from_raw(model) });
    }
}
