//! The game's models and textures on the data path (R4.3, fifteenth part; GEOpenFormatsFile.cpp before): a model's
//! `<name>.glb`, else `<name>.gltf` with its external buffers, and a texture's `<name>.png` with its further frames
//! `<name>@1.png`, `<name>@2.png`, ... (up to the first missing one), read whole and decoded here (`gltf_to_model`,
//! `png_to_texture`). The path's own order applies among the files found. A file that does not decode stops the game
//! with its name and the problem (`ESVerify`).

use std::ffi::c_void;

use crate::ge::model_store::{CemModel, SharedFrames};
use crate::openformats::gltf_to_model;
use ee_base::fs::path_obj::{delete_found_file_handle, path_find_file_handle};
use ee_base::fs::CppFile;
use ee_base::png::{png_to_texture, PngTexture};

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

/// A model on the path: `<name>.glb`, else `<name>.gltf` (its external buffers relative to it), decoded with the
/// frames the model shares -> `(kErrorOK, Some(model))`, `(kErrorNotFound, None)` when neither file is there, or
/// `(kErrorFailed, None)` (after `ESVerify`) when the file does not convert.
pub fn find_model<H: OpenFormatHost>(host: &H, name: &[u8], shared: &[(u32, i32)]) -> (i32, Option<CemModel>) {
    for extension in [&b".glb"[..], b".gltf"] {
        let mut file = name.to_vec();
        file.extend_from_slice(extension);
        let Some(source) = read_from_path(host, &file) else { continue };
        let directory = directory_of(name);
        // a glTF's external buffer: its uri relative to the .gltf, with Windows separators
        let mut fetch = |uri: &[u8]| -> Option<Vec<u8>> {
            let mut buffer = directory.to_vec();
            buffer.extend(uri.iter().map(|&b| if b == b'/' { b'\\' } else { b }));
            read_from_path(host, &buffer)
        };
        return match gltf_to_model(&source, Some(&mut fetch), SharedFrames(shared)) {
            Ok(model) => (K_ERROR_OK, Some(model)),
            Err(f) => (failed(host, &file, &f.0), None),
        };
    }
    (K_ERROR_NOT_FOUND, None)
}

/// A texture on the path: `<name>.png` and its further frames `<name>@1.png`, ... (up to the first missing one),
/// decoded -> `(kErrorOK, Some(texture))`, `(kErrorNotFound, None)` when `<name>.png` is not there, or
/// `(kErrorFailed, None)` (after `ESVerify`) when a frame does not decode.
pub fn find_texture<H: OpenFormatHost>(host: &H, name: &[u8]) -> (i32, Option<PngTexture>) {
    let mut first = name.to_vec();
    first.extend_from_slice(b".png");
    let Some(frame) = read_from_path(host, &first) else { return (K_ERROR_NOT_FOUND, None) };
    let mut frames = vec![frame];
    for i in 1u32.. {
        let mut file = name.to_vec();
        file.extend_from_slice(format!("@{i}.png").as_bytes());
        let Some(frame) = read_from_path(host, &file) else { break };
        frames.push(frame);
    }
    let slices: Vec<&[u8]> = frames.iter().map(|f| f.as_slice()).collect();
    match png_to_texture(&slices) {
        Ok(texture) => (K_ERROR_OK, Some(texture)),
        Err(f) => (failed(host, &first, &f.0), None),
    }
}

/// Looks up and decodes a model on an `FSPath` handle.
pub fn find_model_in_path(path: usize, name: &[u8], shared: &[(u32, i32)]) -> (i32, Option<CemModel>) {
    find_model(&FsPathHost(path), name, shared)
}

/// Looks up and decodes a texture on an `FSPath` handle.
pub fn find_texture_in_path(path: usize, name: &[u8]) -> (i32, Option<PngTexture>) {
    find_texture(&FsPathHost(path), name)
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod tests;
