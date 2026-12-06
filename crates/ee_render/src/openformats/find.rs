//! The game's models and textures on the data path (R4.3, fifteenth part; GEOpenFormatsFile.cpp before): a model's
//! `<name>.glb`, else `<name>.gltf` with its external buffers, and a texture's `<name>.png` with its further frames
//! `<name>@1.png`, `<name>@2.png`, ... (up to the first missing one), read whole and decoded here (`gltf_to_model`,
//! `png_to_texture`). The path's own order applies among the files found. A file that does not decode stops the game
//! with its name and the problem (`ESVerify`).
//!
//! The path and its files stay C++ (`FSPath::FindFile`, an `FSFileSpec` whose virtuals a memory file overrides):
//! every call on them is one host operation (`EeOfFileOp`, GEModel.cpp's `GEOpenFormatsHost`).

use std::ffi::{c_char, c_void, CStr};

use crate::ge::model_ffi::EeGeSharedFrames;
use crate::ge::model_store::{CemModel, SharedFrames};

use crate::openformats::gltf_to_model;
use ee_base::png::png_to_texture;
use ee_base::png::{PngFrame, PngTexture};

use crate::gx::compressed::{self, CompressedImage, GpuPayload, MaterialImage, RawImage};

/// The calls the lookups make on the path and its files. `obj` the path or a file (`FSFileSpec*`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeOfFileOp {
    /// `path->FindFile(UString((const char*)a), *(FSFileSpec**)b)` -> its result; the file (`new`) in `*b` when it
    /// is kErrorOK.
    PathFind = 1,
    /// `file->Open(kFileAccessRead)` -> the result.
    FileOpen,
    /// `file->GetLength(*(unsigned long*)a)` -> the result.
    FileLength,
    /// `file->Read((unsigned char*)a, b, read)` -> the bytes read, or -1 when the read fails.
    FileRead,
    /// `file->Close()`.
    FileClose,
    /// `delete file`.
    FileDelete,
    /// `ESVerify(__FILE__, __LINE__, (const char*)a)`: a file that does not decode stops the game.
    Verify,
}

/// The host.
pub type EeOfFileHostFn = unsafe fn(op: EeOfFileOp, obj: *mut c_void, a: isize, b: isize) -> isize;

/// The game's open-format file host over `ee_base::fs` (`FSPath` / `FSFileSpec`, was `GEOpenFormatsHost`).
///
/// # Safety
/// `obj` is a live `FSPath` (`PathFind`) or `FSFileSpec` (`File*`); `a`/`b` as [`EeOfFileOp`] describes.
pub(crate) unsafe fn fs_file_host(op: EeOfFileOp, obj: *mut c_void, a: isize, b: isize) -> isize {
    // SAFETY: the host contract
    unsafe {
        match op {
            EeOfFileOp::PathFind => {
                ee_base::fs::path_obj::path_find_file_status(obj, a as *const c_char, &mut *(b as *mut *mut c_void))
                    as isize
            }
            EeOfFileOp::FileOpen => ee_base::fs::cppfile::ee_fs_file_open(obj.cast(), a as u32) as isize,
            EeOfFileOp::FileLength => ee_base::fs::cppfile::ee_fs_file_get_length(obj.cast(), a as *mut u32) as isize,
            EeOfFileOp::FileRead => {
                let mut read: u32 = 0;
                if ee_base::fs::cppfile::ee_fs_file_read(obj.cast(), a as *mut u8, b as u32, &mut read) == 0 {
                    read as isize
                } else {
                    -1
                }
            }
            EeOfFileOp::FileClose => ee_base::fs::cppfile::ee_fs_file_close(obj.cast()) as isize,
            EeOfFileOp::FileDelete => {
                ee_base::fs::path_obj::delete_found_file(obj);
                0
            }
            EeOfFileOp::Verify => {
                ee_base::error::ee_error_verify(c"openformats".as_ptr(), 0, a as *const c_char);
                0
            }
        }
    }
}

const K_ERROR_OK: i32 = 0;
const K_ERROR_NOT_FOUND: i32 = 3;
const K_ERROR_FAILED: i32 = 9;
const K_FILE_ACCESS_READ: isize = 1;

struct Path {
    host: EeOfFileHostFn,
    path: *mut c_void,
}

impl Path {
    fn call(&self, op: EeOfFileOp, obj: *mut c_void, a: isize, b: isize) -> isize {
        // SAFETY: the host's contract (the path and its files are live C++ objects)
        unsafe { (self.host)(op, obj, a, b) }
    }

    /// A whole file's bytes; None when it cannot be read (it is closed after a successful open).
    fn read_whole(&self, file: *mut c_void) -> Option<Vec<u8>> {
        if self.call(EeOfFileOp::FileOpen, file, K_FILE_ACCESS_READ, 0) as i32 != K_ERROR_OK {
            return None;
        }
        let mut length: u32 = 0;
        let mut ok = self.call(EeOfFileOp::FileLength, file, &mut length as *mut u32 as isize, 0) as i32 == K_ERROR_OK;
        let mut data = Vec::new();
        if ok {
            data.resize(length as usize, 0);
            ok = length == 0
                || self.call(EeOfFileOp::FileRead, file, data.as_mut_ptr() as isize, length as isize)
                    == length as isize;
        }
        self.call(EeOfFileOp::FileClose, file, 0, 0);
        ok.then_some(data)
    }

    /// A file found on the path and read; None when it is not there (or cannot be read).
    fn read(&self, name: &[u8]) -> Option<Vec<u8>> {
        let mut c = name.to_vec();
        c.push(0);
        let mut found: *mut c_void = std::ptr::null_mut();
        let result = self.call(EeOfFileOp::PathFind, self.path, c.as_ptr() as isize, &mut found as *mut _ as isize);
        let file = if result as i32 == K_ERROR_OK { found } else { std::ptr::null_mut() };
        if file.is_null() {
            return None;
        }
        let data = self.read_whole(file);
        self.call(EeOfFileOp::FileDelete, file, 0, 0);
        data
    }

    /// A file that does not decode: the game stops with `<file>: <problem>`.
    fn failed(&self, file: &[u8], problem: &[u8]) -> i32 {
        let mut message = file.to_vec();
        message.extend_from_slice(b": ");
        message.extend_from_slice(problem);
        message.retain(|&b| b != 0);
        message.push(0);
        self.call(EeOfFileOp::Verify, std::ptr::null_mut(), message.as_ptr() as isize, 0);
        K_ERROR_FAILED
    }
}

/// "models\x" -> "models\" (the directory part, with its separator).
fn directory_of(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|&b| b == b'\\' || b == b'/') {
        Some(i) => &name[..=i],
        None => &[],
    }
}

/// A decoded PNG material map as RGBA8 (the shader reads R slope, G slope, B roughness, A shine).
fn raw_image(frame: PngFrame) -> RawImage {
    let pixels = match frame.channels {
        4 => frame.pixels,
        3 => frame.pixels.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        2 => frame.pixels.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        1 => frame.pixels.iter().flat_map(|&p| [p, p, p, 255]).collect(),
        _ => frame.pixels,
    };
    RawImage { width: frame.width, height: frame.height, pixels }
}

/// A texture's `<name>_m.png` material map, when it has one; a bad one is logged and ignored (the game does not stop
/// for an optional map).
fn png_material(path: &Path, file: &[u8]) -> Option<RawImage> {
    let bytes = path.read(file)?;
    match png_to_texture(&[bytes.as_slice()]) {
        Ok(texture) => texture.frames.into_iter().next().map(raw_image),
        Err(problem) => {
            crate::gx::plat::gx_log(&format!(
                "GX: {} not used: {}",
                String::from_utf8_lossy(file),
                String::from_utf8_lossy(&problem.0)
            ));
            None
        }
    }
}

/// A model on the path: `<name>.glb`, else `<name>.gltf` (its external buffers relative to it), decoded with the
/// frames the model shares; `*out` the model (freed with `ee_ge_cem_free`) -> kErrorOK, kErrorNotFound when neither
/// file is there, kErrorFailed (after `ESVerify`) when the file does not convert.
///
/// # Safety
/// `host` serves `path`; `name` is a C string; `shared` is NULL or its frames hold its count of entries; `out` is
/// valid for writing.
pub unsafe fn ee_of_find_model(
    host: EeOfFileHostFn,
    path: *mut c_void,
    name: *const c_char,
    shared: *const EeGeSharedFrames,
    out: *mut *mut CemModel,
) -> i32 {
    let p = Path { host, path };
    // SAFETY: the caller's contract
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    // SAFETY: the caller's contract
    let entries: Vec<(u32, i32)> =
        unsafe { EeGeSharedFrames::entries(shared) }.iter().map(|e| (e.frame, e.offset)).collect();
    // SAFETY: the caller's contract
    unsafe { *out = std::ptr::null_mut() };
    for extension in [&b".glb"[..], b".gltf"] {
        let mut file = name.to_vec();
        file.extend_from_slice(extension);
        let Some(source) = p.read(&file) else { continue };
        let directory = directory_of(name);
        // a glTF's external buffer: its uri relative to the .gltf, with Windows separators
        let mut fetch = |uri: &[u8]| -> Option<Vec<u8>> {
            let mut buffer = directory.to_vec();
            buffer.extend(uri.iter().map(|&b| if b == b'/' { b'\\' } else { b }));
            p.read(&buffer)
        };
        return match gltf_to_model(&source, Some(&mut fetch), SharedFrames(&entries)) {
            Ok(model) => {
                // SAFETY: the caller's contract
                unsafe { *out = Box::into_raw(Box::new(model)) };
                K_ERROR_OK
            }
            Err(f) => p.failed(&file, &f.0),
        };
    }
    K_ERROR_NOT_FOUND
}

/// A texture on the path: `<name>.png` and its further frames `<name>@1.png`, ... (up to the first missing one),
/// decoded; `*out` the texture (freed with `ee_of_texture_free`) -> kErrorOK, kErrorNotFound when `<name>.png` is not
/// there, kErrorFailed (after `ESVerify`) when a frame does not decode.
///
/// # Safety
/// `host` serves `path`; `name` is a C string; `out` is valid for writing.
pub unsafe fn ee_of_find_texture(
    host: EeOfFileHostFn,
    path: *mut c_void,
    name: *const c_char,
    out: *mut *mut PngTexture,
) -> i32 {
    let p = Path { host, path };
    // SAFETY: the caller's contract
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    // SAFETY: the caller's contract
    unsafe { *out = std::ptr::null_mut() };
    let with = |suffix: &[u8]| -> Vec<u8> { [name, suffix].concat() };
    let dds = |file: &[u8]| -> Option<CompressedImage> {
        if !compressed::bc_supported() {
            return None;
        }
        let bytes = p.read(file)?;
        match compressed::parse_dds(&bytes) {
            Ok(image) => Some(image),
            Err(problem) => {
                crate::gx::plat::gx_log(&format!("GX: {} not used: {problem}", String::from_utf8_lossy(file)));
                None
            }
        }
    };
    let material = dds(&with(b"_m.dds"))
        .map(MaterialImage::Compressed)
        .or_else(|| png_material(&p, &with(b"_m.png")).map(MaterialImage::Rgba));
    let payload = GpuPayload { color: dds(&with(b".dds")), material };
    let first = with(b".png");
    if payload.color.is_some() {
        // the colour goes to the GPU compressed: the CPU sees a small grey placeholder
        let texture = PngTexture {
            width: PLACEHOLDER,
            height: PLACEHOLDER,
            frames: vec![PngFrame {
                width: PLACEHOLDER,
                height: PLACEHOLDER,
                channels: 4,
                pixels: [128u8, 128, 128, 255].repeat((PLACEHOLDER * PLACEHOLDER) as usize),
            }],
        };
        let raw = Box::into_raw(Box::new(texture));
        compressed::register(raw as usize, payload);
        // SAFETY: the caller's contract
        unsafe { *out = raw };
        return K_ERROR_OK;
    }
    let Some(frame) = p.read(&first) else { return K_ERROR_NOT_FOUND };
    let mut frames = vec![frame];
    for i in 1u32.. {
        let mut file = name.to_vec();
        file.extend_from_slice(format!("@{i}.png").as_bytes());
        let Some(frame) = p.read(&file) else { break };
        frames.push(frame);
    }
    let slices: Vec<&[u8]> = frames.iter().map(|f| f.as_slice()).collect();
    match png_to_texture(&slices) {
        Ok(texture) => {
            let raw = Box::into_raw(Box::new(texture));
            if frames.len() == 1 {
                compressed::register(raw as usize, payload);
            }
            // SAFETY: the caller's contract
            unsafe { *out = raw };
            K_ERROR_OK
        }
        Err(f) => p.failed(&first, &f.0),
    }
}

/// The CPU's picture of a texture whose colour is a `.dds` (GX uploads the file's own blocks and levels).
const PLACEHOLDER: u32 = 8;

#[cfg(test)]
#[path = "find_tests.rs"]
mod tests;
