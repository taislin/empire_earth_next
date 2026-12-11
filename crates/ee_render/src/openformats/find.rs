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
use ee_base::math::types::{Ge3DPoint, GeBoundingBox, GeTransformation};
use ee_base::png::{png_to_texture, PngFrame, PngTexture};
use ee_sim::geom::collision::{CollisionFrame, CollisionMaterial, CollisionModel, CollisionModelId};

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
    if let Some(packed) = crate::renderer::texture_files::model_pack_name(name) {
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

/// Looks up and decodes a model on an `FSPath` handle, preloading its meshes straight into the renderer's `MeshTable`
/// when the wgpu models pass is active (R4.1).
pub fn find_model_in_path(path: usize, name: &[u8], shared: &[(u32, i32)]) -> (i32, Option<CemModel>) {
    let (status, model) = find_model(&FsPathHost(path), name, shared);
    #[cfg(not(test))]
    if let Some(ref cem) = model {
        crate::gx::ffi::with_active_renderer(|r| {
            r.preload_cem_model(cem, shared);
        });
    }
    (status, model)
}

/// Converts a decoded [`CemModel`] node into sim-owned [`CollisionModel`] data matching the original's
/// `GEModel::AllocateInternalData` + `StoreLoaded` (the model cache's store) bit-for-bit (vertex/triangle ordering, shared frames, materials, transforms, radii, boxes).
pub fn cem_to_collision_model(
    model: &CemModel,
    shared: &[(u32, i32)],
    has_parent: bool,
    sub_models: Vec<CollisionModelId>,
) -> Option<CollisionModel> {
    let counts = model.counts?;
    let polygon_count = counts.polygon;
    let vertex_count = counts.vertex;
    let material_count = counts.material;
    let frame_count = counts.frame;
    let lod_count = counts.lod;

    let mut center = Ge3DPoint::default();
    for (k, v) in model.center.iter().take(3).enumerate() {
        match k {
            0 => center.x = *v,
            1 => center.y = *v,
            _ => center.z = *v,
        }
    }

    let mut lod_indices = Vec::with_capacity(lod_count as usize);
    for i in 0..lod_count {
        let mut indices = if i == 0 { vec![0u16; polygon_count as usize * 3] } else { Vec::new() };
        if let Some(lod) = model.lods.get(i as usize) {
            if let Some(count) = lod.created {
                indices = vec![0u16; count as usize * 3];
            }
            if !indices.is_empty() {
                for (k, &idx) in lod.indices.iter().enumerate() {
                    if let Some(dst) = indices.get_mut(k) {
                        *dst = idx as u16;
                    }
                }
            }
        }
        lod_indices.push(indices);
    }

    let lods = lod_count as usize;
    let mut materials = Vec::with_capacity(material_count as usize);
    for i in 0..material_count {
        let mut mat = CollisionMaterial { vertex_start: 0, lod_ranges: vec![(0, 0); lods] };
        if let Some(src) = model.materials.get(i as usize) {
            for (k, &value) in src.values.iter().enumerate() {
                if k == 0 {
                    continue;
                } else if k <= 2 * lods {
                    let lod = (k - 1) / 2;
                    if (k - 1) % 2 == 0 {
                        mat.lod_ranges[lod].0 = value;
                    } else {
                        mat.lod_ranges[lod].1 = value;
                    }
                } else if k == 2 * lods + 1 {
                    mat.vertex_start = value;
                }
            }
        }
        materials.push(mat);
    }

    let mut sorted = shared.to_vec();
    sorted.sort_by_key(|e| e.0);
    sorted.dedup_by_key(|e| e.0);

    let mut vertex_arrays: Vec<Vec<Ge3DPoint>> = Vec::new();
    let mut frame_slots: Vec<Option<usize>> = vec![None; frame_count as usize];
    for i in 0..frame_count {
        if sorted.binary_search_by_key(&i, |e| e.0).is_err() {
            let slot = vertex_arrays.len();
            vertex_arrays.push(vec![Ge3DPoint::default(); vertex_count as usize]);
            frame_slots[i as usize] = Some(slot);
        }
    }
    for &(i, offset) in &sorted {
        if i >= frame_count {
            continue;
        }
        let source = (offset as u32).wrapping_add(i);
        frame_slots[i as usize] = frame_slots.get(source as usize).copied().flatten();
    }

    let unit_box = GeBoundingBox::new(Ge3DPoint::default(), Ge3DPoint::new(1.0, 1.0, 1.0));
    let mut frames: Vec<CollisionFrame> = (0..frame_count as usize)
        .map(|i| CollisionFrame {
            internal_transform: GeTransformation::IDENTITY,
            radius: 0.0,
            bbox: unit_box,
            vertex_slot: frame_slots[i],
        })
        .collect();

    for i in 0..frame_count {
        let Some(frame) = model.frames.get(i as usize) else { continue };
        if let Some(radius) = frame.radius {
            frames[i as usize].radius = radius;
        }
        if let Some(Some(slot)) = frame_slots.get(frame.target as usize).copied() {
            let verts = &mut vertex_arrays[slot];
            for (k, point) in frame.points.iter().enumerate() {
                if let Some(dst) = verts.get_mut(k) {
                    *dst = *point;
                }
            }
        }
        let t = &mut frames[i as usize].internal_transform;
        for (k, value) in frame.transform.iter().take(16).enumerate() {
            t.m[k / 4][k % 4] = *value;
        }
        let b = &mut frames[i as usize].bbox;
        for (k, value) in frame.bbox.iter().take(6).enumerate() {
            match k {
                0 => b.bottom_left_front.x = *value,
                1 => b.bottom_left_front.y = *value,
                2 => b.bottom_left_front.z = *value,
                3 => b.top_right_back.x = *value,
                4 => b.top_right_back.y = *value,
                _ => b.top_right_back.z = *value,
            }
        }
        if frame.bbox.len() == 6 {
            b.width = b.top_right_back.x - b.bottom_left_front.x;
            b.height = b.top_right_back.z - b.bottom_left_front.z;
            b.depth = b.top_right_back.y - b.bottom_left_front.y;
        }
    }

    Some(CollisionModel { has_parent, center, lod_count, materials, lod_indices, vertex_arrays, frames, sub_models })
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
