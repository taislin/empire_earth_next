//! The game's models and textures on the data path (R4.3, fifteenth part; GEOpenFormatsFile.cpp before): a model's
//! `<name>.glb`, else `<name>.gltf` with its external buffers, and a texture's `<name>.png` with its further frames
//! `<name>@1.png`, `<name>@2.png`, ... (up to the first missing one), read whole and decoded here (`gltf_to_model`,
//! `png_to_texture`). The path's own order applies among the files found. A file that does not decode stops the game
//! with its name and the problem (`ESVerify`).

use std::ffi::c_void;

use crate::ge::model_store::{CemModel, SharedFrames};
use crate::gx::compressed::{self, CompressedImage, GpuPayload, MaterialImage, RawImage};
use crate::openformats::gltf_to_model;
use ee_base::fs::path_obj::{delete_found_file_handle, path_find_file_handle};
use ee_base::fs::CppFile;
use ee_base::png::{png_to_texture, PngFrame, PngTexture};

const K_ERROR_OK: i32 = 0;
const K_ERROR_NOT_FOUND: i32 = 3;
const K_ERROR_FAILED: i32 = 9;
const K_FILE_ACCESS_READ: u32 = 1;

/// Host operations for looking up and reading open-format assets from a search path.
pub trait OpenFormatHost {
    type File;

    /// Finds `name` on the search path, returning an owned file handle when found.
    fn find_file(&self, name: &[u8]) -> Option<Self::File>;
    /// Opens a found file for reading (`K_FILE_ACCESS_READ`).
    fn open(&self, file: &mut Self::File, access: u32) -> i32;
    /// Queries the byte length of an open file.
    fn length(&self, file: &Self::File, out: &mut u32) -> i32;
    /// Reads into `out`, returning the byte count on success or `None` on failure.
    fn read(&self, file: &mut Self::File, out: &mut [u8]) -> Option<u32>;
    /// Closes an open file.
    fn close(&self, file: &mut Self::File) -> i32;
    /// Releases a found file handle.
    fn delete(&self, file: Self::File);
    /// Reports a fatal decode failure (`ESVerify`).
    fn verify(&self, message: &[u8]);
}

/// The game's open-format file host over `ee_base::fs` (`FSPath` / `FSFileSpec`).
pub struct FsPathHost(pub usize);

impl OpenFormatHost for FsPathHost {
    type File = usize;

    fn find_file(&self, name: &[u8]) -> Option<usize> {
        let name = std::str::from_utf8(name).ok()?;
        let found = path_find_file_handle(self.0, name);
        (found != 0).then_some(found)
    }

    fn open(&self, file: &mut usize, access: u32) -> i32 {
        CppFile(*file as *mut c_void).open(access)
    }

    fn length(&self, file: &usize, out: &mut u32) -> i32 {
        CppFile(*file as *mut c_void).length(out)
    }

    fn read(&self, file: &mut usize, out: &mut [u8]) -> Option<u32> {
        let (status, got) = CppFile(*file as *mut c_void).read_text(out);
        (status == K_ERROR_OK).then_some(got)
    }

    fn close(&self, file: &mut usize) -> i32 {
        CppFile(*file as *mut c_void).close()
    }

    fn delete(&self, file: usize) {
        delete_found_file_handle(file);
    }

    fn verify(&self, message: &[u8]) {
        ee_base::error::verify_bytes(b"openformats", 0, message);
    }
}

/// A whole file's bytes; None when it cannot be read (it is closed after a successful open).
fn read_whole<H: OpenFormatHost>(host: &H, file: &mut H::File) -> Option<Vec<u8>> {
    if host.open(file, K_FILE_ACCESS_READ) != K_ERROR_OK {
        return None;
    }
    let mut length: u32 = 0;
    let mut ok = host.length(file, &mut length) == K_ERROR_OK;
    let mut data = Vec::new();
    if ok {
        data.resize(length as usize, 0);
        ok = length == 0 || host.read(file, &mut data) == Some(length);
    }
    host.close(file);
    ok.then_some(data)
}

/// A file found on the path and read; None when it is not there (or cannot be read).
fn read_from_path<H: OpenFormatHost>(host: &H, name: &[u8]) -> Option<Vec<u8>> {
    let mut file = host.find_file(name)?;
    let data = read_whole(host, &mut file);
    host.delete(file);
    data
}

/// A file that does not decode: the game stops with `<file>: <problem>`.
fn failed<H: OpenFormatHost>(host: &H, file: &[u8], problem: &[u8]) -> i32 {
    let mut message = file.to_vec();
    message.extend_from_slice(b": ");
    message.extend_from_slice(problem);
    message.retain(|&b| b != 0);
    host.verify(&message);
    K_ERROR_FAILED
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
fn png_material<H: OpenFormatHost>(host: &H, file: &[u8]) -> Option<RawImage> {
    let bytes = read_from_path(host, file)?;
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
/// frames the model shares -> `(kErrorOK, Some(model))`, `(kErrorNotFound, None)` when neither file is there, or
/// `(kErrorFailed, None)` (after `ESVerify`) when the file does not convert. The Goliath pack's copy of the model is
/// tried first; a model it does not have comes from the original directory.
pub fn find_model<H: OpenFormatHost>(host: &H, name: &[u8], shared: &[(u32, i32)]) -> (i32, Option<CemModel>) {
    if let Some(packed) = crate::ge::managers::model_pack_name(name) {
        let found = find_model_in(host, &packed, shared, name);
        if found.0 != K_ERROR_NOT_FOUND {
            return found;
        }
    }
    find_model_in(host, name, shared, name)
}

/// [`find_model`]'s lookup of `name`, its glTF's external buffers first relative to it and then to `fallback` (the
/// original model's directory, when `name` is the pack's).
fn find_model_in<H: OpenFormatHost>(
    host: &H,
    name: &[u8],
    shared: &[(u32, i32)],
    fallback: &[u8],
) -> (i32, Option<CemModel>) {
    for extension in [&b".glb"[..], b".gltf"] {
        let mut file = name.to_vec();
        file.extend_from_slice(extension);
        let Some(source) = read_from_path(host, &file) else { continue };
        let directory = directory_of(name);
        let else_directory = directory_of(fallback);
        // a glTF's external buffer: its uri relative to the .gltf, with Windows separators
        let mut fetch = |uri: &[u8]| -> Option<Vec<u8>> {
            let relative = |base: &[u8]| -> Vec<u8> {
                let mut buffer = base.to_vec();
                buffer.extend(uri.iter().map(|&b| if b == b'/' { b'\\' } else { b }));
                buffer
            };
            read_from_path(host, &relative(directory)).or_else(|| {
                (else_directory != directory).then(|| read_from_path(host, &relative(else_directory))).flatten()
            })
        };
        return match gltf_to_model(&source, Some(&mut fetch), SharedFrames(shared)) {
            Ok(model) => (K_ERROR_OK, Some(model)),
            Err(f) => (failed(host, &file, &f.0), None),
        };
    }
    (K_ERROR_NOT_FOUND, None)
}

/// A texture on the path: `<name>.png` and its further frames `<name>@1.png`, ... (up to the first missing one),
/// decoded -> `(kErrorOK, Some(texture), payload)`, `(kErrorNotFound, None, None)` when `<name>.png` is not there, or
/// `(kErrorFailed, None, None)` (after `ESVerify`) when a frame does not decode. A compressed colour (`<name>.dds`) or
/// material map (`<name>_m.dds`/`<name>_m.png`) travels in the payload for GX.
pub fn find_texture<H: OpenFormatHost>(host: &H, name: &[u8]) -> (i32, Option<PngTexture>, Option<GpuPayload>) {
    let with = |suffix: &[u8]| -> Vec<u8> { [name, suffix].concat() };
    let dds = |file: &[u8]| -> Option<CompressedImage> {
        if !compressed::bc_supported() {
            return None;
        }
        let bytes = read_from_path(host, file)?;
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
        .or_else(|| png_material(host, &with(b"_m.png")).map(MaterialImage::Rgba));
    let payload = GpuPayload { color: dds(&with(b".dds")), material };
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
        return (K_ERROR_OK, Some(texture), Some(payload));
    }
    let first = with(b".png");
    let Some(frame) = read_from_path(host, &first) else { return (K_ERROR_NOT_FOUND, None, None) };
    let mut frames = vec![frame];
    for i in 1u32.. {
        let mut file = name.to_vec();
        file.extend_from_slice(format!("@{i}.png").as_bytes());
        let Some(frame) = read_from_path(host, &file) else { break };
        frames.push(frame);
    }
    let slices: Vec<&[u8]> = frames.iter().map(|f| f.as_slice()).collect();
    match png_to_texture(&slices) {
        Ok(texture) => {
            let payload = (frames.len() == 1 && payload.material.is_some()).then_some(payload);
            (K_ERROR_OK, Some(texture), payload)
        }
        Err(f) => (failed(host, &first, &f.0), None, None),
    }
}

/// Looks up and decodes a model on an `FSPath` handle.
pub fn find_model_in_path(path: usize, name: &[u8], shared: &[(u32, i32)]) -> (i32, Option<CemModel>) {
    find_model(&FsPathHost(path), name, shared)
}

/// Looks up and decodes a texture on an `FSPath` handle.
pub fn find_texture_in_path(path: usize, name: &[u8]) -> (i32, Option<PngTexture>, Option<GpuPayload>) {
    find_texture(&FsPathHost(path), name)
}

/// The CPU's picture of a texture whose colour is a `.dds` (GX uploads the file's own blocks and levels).
const PLACEHOLDER: u32 = 8;

#[cfg(test)]
#[path = "find_tests.rs"]
mod tests;
