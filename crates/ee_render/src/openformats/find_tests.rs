//! `find.rs`'s tests: the lookups over a recording host (a path of in-memory files, faults per file) in the original's
//! order: what is looked up, opened, read, closed and deleted, and what stops the game.

use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Default)]
struct World {
    files: BTreeMap<String, Vec<u8>>,
    /// a file's fault: 1 the open fails, 2 the length fails, 3 a short read
    faults: BTreeMap<String, u8>,
    open: Vec<String>,
    log: Vec<String>,
}

struct TestHost {
    world: RefCell<World>,
}

impl TestHost {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let mut world = World::default();
        for (n, d) in files {
            world.files.insert((*n).to_string(), d.to_vec());
        }
        Self { world: RefCell::new(world) }
    }

    fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut self.world.borrow_mut().log)
    }

    fn set_fault(&self, name: &str, fault: u8) {
        self.world.borrow_mut().faults.insert(name.into(), fault);
    }

    fn is_open_empty(&self) -> bool {
        self.world.borrow().open.is_empty()
    }
}

impl OpenFormatHost for TestHost {
    type File = String;

    fn find_file(&self, name: &[u8]) -> Option<String> {
        let wanted = std::str::from_utf8(name).unwrap().to_string();
        let mut w = self.world.borrow_mut();
        let found = w.files.contains_key(&wanted);
        w.log.push(format!("find {wanted} {found}"));
        found.then_some(wanted)
    }

    fn open(&self, file: &mut String, access: u32) -> i32 {
        assert_eq!(access, K_FILE_ACCESS_READ);
        let mut w = self.world.borrow_mut();
        w.log.push(format!("open {file}"));
        if w.faults.get(file) == Some(&1) {
            return 5;
        }
        w.open.push(file.clone());
        0
    }

    fn length(&self, file: &String, out: &mut u32) -> i32 {
        let w = self.world.borrow();
        if w.faults.get(file) == Some(&2) {
            return 4;
        }
        *out = w.files[file].len() as u32;
        0
    }

    fn read(&self, file: &mut String, out: &mut [u8]) -> Option<u32> {
        let w = self.world.borrow();
        let data = &w.files[file];
        let count = if w.faults.get(file) == Some(&3) { data.len() / 2 } else { data.len() };
        let n = out.len().min(count);
        out[..n].copy_from_slice(&data[..n]);
        Some(count as u32)
    }

    fn close(&self, file: &mut String) -> i32 {
        let mut w = self.world.borrow_mut();
        w.open.retain(|o| o != file);
        w.log.push(format!("close {file}"));
        0
    }

    fn delete(&self, _file: String) {}

    fn verify(&self, message: &[u8]) {
        let message = std::str::from_utf8(message).unwrap().to_string();
        self.world.borrow_mut().log.push(format!("verify {message}"));
    }
}

/// A 1x1 RGB PNG (stored zlib block; the CRCs are not checked).
fn png(rgb: [u8; 3]) -> Vec<u8> {
    let mut p = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let chunk = |out: &mut Vec<u8>, kind: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&[0, 0, 0, 0]);
    };
    chunk(&mut p, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    let raw = [0u8, rgb[0], rgb[1], rgb[2]];
    let mut z = vec![0x78, 0x01, 1, 4, 0, 0xfb, 0xff];
    z.extend_from_slice(&raw);
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &raw {
        a = (a + v as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    chunk(&mut p, b"IDAT", &z);
    chunk(&mut p, b"IEND", &[]);
    p
}

#[test]
fn a_texture_is_its_png_and_the_further_frames_up_to_the_first_missing_one() {
    let (a, b) = (png([1, 2, 3]), png([4, 5, 6]));
    let host = TestHost::new(&[("t\\x.png", &a), ("t\\x@1.png", &b), ("t\\x@3.png", &a)]);
    let (r, t, _) = find_texture(&host, b"t\\x");
    assert_eq!(r, K_ERROR_OK);
    // a test binary whose GPU has BC support looks for the .dds files too; this test is about the PNG frames
    let log: Vec<String> = host.take_log().into_iter().filter(|l| !l.ends_with(".dds false")).collect();
    assert_eq!(
        log,
        [
            "find t\\x_m.png false",
            "find t\\x.png true",
            "open t\\x.png",
            "close t\\x.png",
            "find t\\x@1.png true",
            "open t\\x@1.png",
            "close t\\x@1.png",
            "find t\\x@2.png false"
        ]
    );
    assert_eq!(t.unwrap().frames.len(), 2);
    assert!(host.is_open_empty());

    let host = TestHost::new(&[]);
    let (r, t, _) = find_texture(&host, b"t\\missing");
    assert_eq!(r, K_ERROR_NOT_FOUND);
    assert!(t.is_none());
}

#[test]
fn a_frame_that_does_not_decode_stops_the_game_with_the_first_files_name() {
    let a = png([1, 2, 3]);
    let host = TestHost::new(&[("t\\x.png", &a), ("t\\x@1.png", b"not a png")]);
    let (r, t, _) = find_texture(&host, b"t\\x");
    assert_eq!(r, K_ERROR_FAILED);
    assert!(t.is_none());
    assert_eq!(host.take_log().last().unwrap(), "verify t\\x.png: not a PNG file");
}

#[test]
fn a_file_that_cannot_be_read_counts_as_missing_and_is_closed() {
    let a = png([1, 2, 3]);
    for fault in 1..=3u8 {
        let host = TestHost::new(&[("t\\x.png", &a)]);
        host.set_fault("t\\x.png", fault);
        assert_eq!(find_texture(&host, b"t\\x").0, K_ERROR_NOT_FOUND);
        let log = host.take_log();
        // a failed open is not closed; a failed length or short read is
        assert_eq!(log.contains(&"close t\\x.png".to_string()), fault != 1);
        assert!(host.is_open_empty());
    }
    // an empty file is read without a read call and refused by the decoder
    let host = TestHost::new(&[("t\\e.png", b"")]);
    assert_eq!(find_texture(&host, b"t\\e").0, K_ERROR_FAILED);
}

#[test]
fn a_model_is_glb_first_then_gltf_with_its_buffers_beside_it() {
    let doc = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":3,"uri":"sub/a.bin"}]}"#;
    let host = TestHost::new(&[("models\\m.gltf", doc), ("models\\sub\\a.bin", &[1, 2, 3])]);
    let (r, m) = find_model(&host, b"models\\m", &[(1, -1)]);
    // no node with a mesh: the lookup's order and the buffer's name are under test
    assert_eq!(r, K_ERROR_FAILED);
    assert!(m.is_none());
    let log = host.take_log();
    assert_eq!(log[0], "find models\\m.glb false");
    assert_eq!(log[1], "find models\\m.gltf true");
    assert!(log.contains(&"find models\\sub\\a.bin true".to_string()));
    assert_eq!(log.last().unwrap(), "verify models\\m.gltf: no node with a mesh");

    let host = TestHost::new(&[("models\\m.glb", b"glTF bad")]);
    let (r, _) = find_model(&host, b"models\\m", &[]);
    assert_eq!(r, K_ERROR_FAILED);
    assert!(!host.take_log().iter().any(|l| l.contains(".gltf")));

    let host = TestHost::new(&[]);
    let (r, m) = find_model(&host, b"models\\none", &[]);
    assert_eq!(r, K_ERROR_NOT_FOUND);
    assert!(m.is_none());
    assert_eq!(host.take_log(), ["find models\\none.glb false", "find models\\none.gltf false"]);
}

#[test]
fn the_goliath_pack_comes_first_and_its_buffers_fall_back_to_the_original() {
    let doc = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":3,"uri":"a.bin"}]}"#;
    let host = TestHost::new(&[
        ("models-goliath\\m.gltf", doc),
        ("models-goliath\\a.bin", &[4, 5, 6]),
        ("models\\m.gltf", doc),
        ("models\\a.bin", &[1, 2, 3]),
    ]);
    let (r, m) = find_model_in(&host, b"models-goliath\\m", &[], b"models\\m");
    assert_eq!(r, K_ERROR_FAILED);
    assert!(m.is_none());
    let log = host.take_log();
    assert_eq!(log[0], "find models-goliath\\m.glb false");
    assert_eq!(log[1], "find models-goliath\\m.gltf true");
    assert_eq!(log[2], "open models-goliath\\m.gltf");
    assert_eq!(log[3], "close models-goliath\\m.gltf");
    assert_eq!(log[4], "find models-goliath\\a.bin true");
    assert!(log.contains(&"verify models-goliath\\m.gltf: no node with a mesh".to_string()));
    assert!(!log.iter().any(|l| l == "find models\\a.bin true"));

    // a buffer that only the original has is found beside the original model
    let host = TestHost::new(&[("models-goliath\\m.gltf", doc), ("models\\a.bin", &[1, 2, 3])]);
    let (r, _) = find_model_in(&host, b"models-goliath\\m", &[], b"models\\m");
    assert_eq!(r, K_ERROR_FAILED);
    let log = host.take_log();
    assert_eq!(log[0], "find models-goliath\\m.glb false");
    assert_eq!(log[1], "find models-goliath\\m.gltf true");
    assert_eq!(log[2], "open models-goliath\\m.gltf");
    assert_eq!(log[3], "close models-goliath\\m.gltf");
    assert_eq!(log[4], "find models-goliath\\a.bin false");
    assert_eq!(log[5], "find models\\a.bin true");
}

#[test]
fn the_directory_is_the_names_part_up_to_its_last_separator() {
    assert_eq!(directory_of(b"models\\a\\b"), b"models\\a\\");
    assert_eq!(directory_of(b"models/b"), b"models/");
    assert_eq!(directory_of(b"b"), b"");
}

#[test]
fn cem_to_collision_model_preserves_lods_shared_frames_and_walks() {
    use crate::ge::model_store::{CemFrame, CemMaterial, CemPolygons, Counts};
    use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeTransformation, GeVector};
    use ee_sim::geom::collision::CollisionStore;
    use ee_sim::geom::physical_walk::{line_walk, Models, TriangleKey};

    let cem = CemModel {
        result: 0,
        counts: Some(Counts { polygon: 2, vertex: 4, tag_point: 0, material: 1, frame: 2, sub_model: 0, lod: 2 }),
        name: b"quad".to_vec(),
        center: vec![0.0, 0.0, 0.0],
        lods: vec![
            CemPolygons { created: None, indices: vec![0, 1, 2, 0, 2, 3] },
            CemPolygons { created: Some(1), indices: vec![0, 1, 2] },
        ],
        materials: vec![CemMaterial {
            name: b"m0".to_vec(),
            // texture=0, lod0=(0,2), lod1=(0,1), vertex_start=0, vertex_len=4
            values: vec![0, 0, 2, 0, 1, 0, 4],
            texture_filename: vec![],
        }],
        tag_point_names: vec![],
        frames: vec![
            CemFrame {
                radius: Some(2.0),
                target: 0,
                points: vec![
                    Ge3DPoint::new(-1.0, -1.0, 0.0),
                    Ge3DPoint::new(1.0, -1.0, 0.0),
                    Ge3DPoint::new(1.0, 1.0, 0.0),
                    Ge3DPoint::new(-1.0, 1.0, 0.0),
                ],
                normals: vec![],
                uvs: vec![],
                tag_points: vec![],
                transform: vec![1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                bbox: vec![-1.0, -1.0, -1.0, 1.0, 1.0, 1.0],
            },
            // Frame 1 shares vertex array with frame 0 via offset -1, shifted +4 along X.
            CemFrame {
                radius: Some(2.0),
                target: 0,
                points: vec![],
                normals: vec![],
                uvs: vec![],
                tag_points: vec![],
                transform: vec![1.0, 0.0, 0.0, 4.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
                bbox: vec![-1.0, -1.0, -1.0, 1.0, 1.0, 1.0],
            },
        ],
        sub_models: vec![],
    };

    let cm = cem_to_collision_model(&cem, &[(1, -1)], false, vec![]).expect("valid collision model");
    let mut store = CollisionStore::new();
    let id = store.insert(cm);

    assert_eq!(store.lod_count(id), 2);
    assert_eq!(store.polygon_count(id, 0), 2);
    assert_eq!(store.polygon_count(id, 1), 1);
    assert_eq!(store.bbox(id, 0).width, 2.0);
    assert_eq!(
        store.triangle(id, TriangleKey { frame: 1, lod: 1, polygon: 0, vertex_start: 0 }),
        [Ge3DPoint::new(-1.0, -1.0, 0.0), Ge3DPoint::new(1.0, -1.0, 0.0), Ge3DPoint::new(1.0, 1.0, 0.0)]
    );

    let ray = Ge3DLine { start: Ge3DPoint::new(4.0, 0.0, 2.0), direction: GeVector::new(0.0, 0.0, -4.0) };
    let mut dist = 0.0f32;
    assert!(line_walk(&store, 1.0, &GeTransformation::IDENTITY, id, 1, &ray, 2, &mut dist, true));
    assert!((dist - 0.5).abs() < 1e-5);
}

// ---- Differential collision tests on real decoded glTF models (Item 5) ----

/// Minimal base64 encoder for embedding a binary buffer in a self-contained glTF test asset.
fn test_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
        let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// Self-contained glTF 2.0 asset with a 2-material, 2-LOD, 2-frame root node and a translated child sub-model.
fn multi_node_multi_lod_gltf() -> Vec<u8> {
    let mut bin = Vec::new();
    let push_f32 = |buf: &mut Vec<u8>, vals: &[f32]| {
        for &v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    };
    let push_u16 = |buf: &mut Vec<u8>, vals: &[u16]| {
        for &v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    };

    // Primitive 0 (left half quad: x in [0.0, 0.5], y in [0.0, 1.0], z = 0.0)
    let p0_pos_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 1.0, 0.0, 0.0, 1.0, 0.0]);
    let p0_nrm_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let p0_uv_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]);
    let p0_morph_off = bin.len();
    push_f32(&mut bin, &[0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 0.0, 0.0]);
    let p0_idx_off = bin.len();
    push_u16(&mut bin, &[0, 1, 2, 0, 2, 3]);

    // Primitive 1 (right half quad: x in [0.5, 1.0], y in [0.0, 1.0], z = 0.0)
    let p1_pos_off = bin.len();
    push_f32(&mut bin, &[0.5, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.5, 1.0, 0.0]);
    let p1_nrm_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let p1_uv_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]);
    let p1_morph_off = bin.len();
    push_f32(&mut bin, &[0.0; 12]);
    let p1_idx_off = bin.len();
    push_u16(&mut bin, &[0, 1, 2, 0, 2, 3]);

    // LOD 1 indices for root: 1 triangle per material (6 indices total)
    let lod1_idx_off = bin.len();
    push_u16(&mut bin, &[0, 1, 2, 0, 1, 2]);

    // Child sub-model triangle (offset in z = 0.5)
    let c_pos_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 0.5, 1.0, 0.0, 0.5, 0.0, 1.0, 0.5]);
    let c_nrm_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let c_uv_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let c_idx_off = bin.len();
    push_u16(&mut bin, &[0, 1, 2]);
    bin.extend_from_slice(&[0, 0]);

    let total_len = bin.len();
    let b64 = test_base64(&bin);
    format!(
        concat!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"#,
            r#""nodes":["#,
            r#"{{"name":"axes","matrix":[1,0,0,0,0,0,-1,0,0,1,0,0,0,0,0,1],"children":[1]}},"#,
            r#"{{"name":"root.001","mesh":0,"children":[2],"extensions":{{"EE_model":{{"lods":[{{"ranges":[[0,1],[1,1]],"indices":10}}]}}}}}},"#,
            r#"{{"name":"child_part","mesh":1,"translation":[2.0,0.0,0.0]}}"#,
            r#"],"#,
            r#""meshes":["#,
            r#"{{"primitives":["#,
            r#"{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":4,"material":0,"targets":[{{"POSITION":3}}]}},"#,
            r#"{{"attributes":{{"POSITION":5,"NORMAL":6,"TEXCOORD_0":7}},"indices":9,"material":1,"targets":[{{"POSITION":8}}]}}"#,
            r#"]}},"#,
            r#"{{"primitives":[{{"attributes":{{"POSITION":11,"NORMAL":12,"TEXCOORD_0":13}},"indices":14,"material":0}}]}}"#,
            r#"],"#,
            r#""materials":["#,
            r#"{{"name":"mat_a","pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}},"extras":{{"ee_textureIndex":3}}}},"#,
            r#"{{"name":"mat_b","pbrMetallicRoughness":{{"baseColorTexture":{{"index":1}}}},"extras":{{"ee_textureIndex":5}}}}"#,
            r#"],"#,
            r#""textures":[{{"source":0}},{{"source":1}}],"#,
            r#""images":[{{"uri":"tex_a.png"}},{{"uri":"tex_b.png"}}],"#,
            r#""accessors":["#,
            r#"{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":1,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":2,"componentType":5126,"count":4,"type":"VEC2"}},"#,
            r#"{{"bufferView":3,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":4,"componentType":5123,"count":6,"type":"SCALAR"}},"#,
            r#"{{"bufferView":5,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":6,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":7,"componentType":5126,"count":4,"type":"VEC2"}},"#,
            r#"{{"bufferView":8,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":9,"componentType":5123,"count":6,"type":"SCALAR"}},"#,
            r#"{{"bufferView":10,"componentType":5123,"count":6,"type":"SCALAR"}},"#,
            r#"{{"bufferView":11,"componentType":5126,"count":3,"type":"VEC3"}},"#,
            r#"{{"bufferView":12,"componentType":5126,"count":3,"type":"VEC3"}},"#,
            r#"{{"bufferView":13,"componentType":5126,"count":3,"type":"VEC2"}},"#,
            r#"{{"bufferView":14,"componentType":5123,"count":3,"type":"SCALAR"}}"#,
            r#"],"#,
            r#""bufferViews":["#,
            r#"{{"buffer":0,"byteOffset":{p0_pos_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p0_nrm_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p0_uv_off},"byteLength":32}},"#,
            r#"{{"buffer":0,"byteOffset":{p0_morph_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p0_idx_off},"byteLength":12}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_pos_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_nrm_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_uv_off},"byteLength":32}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_morph_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_idx_off},"byteLength":12}},"#,
            r#"{{"buffer":0,"byteOffset":{lod1_idx_off},"byteLength":12}},"#,
            r#"{{"buffer":0,"byteOffset":{c_pos_off},"byteLength":36}},"#,
            r#"{{"buffer":0,"byteOffset":{c_nrm_off},"byteLength":36}},"#,
            r#"{{"buffer":0,"byteOffset":{c_uv_off},"byteLength":24}},"#,
            r#"{{"buffer":0,"byteOffset":{c_idx_off},"byteLength":6}}"#,
            r#"],"#,
            r#""buffers":[{{"byteLength":{total_len},"uri":"data:application/octet-stream;base64,{b64}"}}]"#,
            r#"}}"#
        ),
        p0_pos_off = p0_pos_off,
        p0_nrm_off = p0_nrm_off,
        p0_uv_off = p0_uv_off,
        p0_morph_off = p0_morph_off,
        p0_idx_off = p0_idx_off,
        p1_pos_off = p1_pos_off,
        p1_nrm_off = p1_nrm_off,
        p1_uv_off = p1_uv_off,
        p1_morph_off = p1_morph_off,
        p1_idx_off = p1_idx_off,
        lod1_idx_off = lod1_idx_off,
        c_pos_off = c_pos_off,
        c_nrm_off = c_nrm_off,
        c_uv_off = c_uv_off,
        c_idx_off = c_idx_off,
        total_len = total_len,
        b64 = b64,
    )
    .into_bytes()
}

/// Reference `Models` implementation reading directly from decoded `CemModel` arrays (matching `EeGeModel::store_loaded`
/// vertex, polygon, transform, bounding-box, and LOD storage) for differential testing against `CollisionStore`.
struct CemReferenceModels {
    nodes: Vec<(CemModel, bool, Vec<usize>)>,
}

impl CemReferenceModels {
    fn insert_tree(&mut self, model: &CemModel, has_parent: bool) -> usize {
        let mut sub_indices = Vec::with_capacity(model.sub_models.len());
        for sub in &model.sub_models {
            sub_indices.push(self.insert_tree(sub, true));
        }
        let idx = self.nodes.len();
        self.nodes.push((model.clone(), has_parent, sub_indices));
        idx
    }

    fn node(&self, h: usize) -> Option<&(CemModel, bool, Vec<usize>)> {
        h.checked_sub(1).and_then(|i| self.nodes.get(i))
    }
}

impl ee_sim::geom::physical_walk::Models for CemReferenceModels {
    type M = usize;

    fn is_null(&self, h: usize) -> bool {
        self.node(h).is_none()
    }

    fn has_parent(&self, h: usize) -> bool {
        self.node(h).is_some_and(|n| n.1)
    }

    fn center(&self, h: usize) -> ee_base::math::types::Ge3DPoint {
        let Some((m, _, _)) = self.node(h) else { return ee_base::math::types::Ge3DPoint::default() };
        if m.center.len() >= 3 {
            ee_base::math::types::Ge3DPoint::new(m.center[0], m.center[1], m.center[2])
        } else {
            ee_base::math::types::Ge3DPoint::default()
        }
    }

    fn radius(&self, h: usize, frame: u32) -> f32 {
        self.node(h).and_then(|(m, _, _)| m.frames.get(frame as usize)).and_then(|f| f.radius).unwrap_or(0.0)
    }

    fn bbox(&self, h: usize, frame: u32) -> ee_base::math::types::GeBoundingBox {
        let unit = || ee_base::math::types::GeBoundingBox {
            bottom_left_front: ee_base::math::types::Ge3DPoint::default(),
            top_right_back: ee_base::math::types::Ge3DPoint::new(1.0, 1.0, 1.0),
            width: 1.0,
            height: 1.0,
            depth: 1.0,
        };
        let Some((m, _, _)) = self.node(h) else { return unit() };
        let Some(f) = m.frames.get(frame as usize) else { return unit() };
        if f.bbox.len() == 6 {
            ee_base::math::types::GeBoundingBox {
                bottom_left_front: ee_base::math::types::Ge3DPoint::new(f.bbox[0], f.bbox[1], f.bbox[2]),
                top_right_back: ee_base::math::types::Ge3DPoint::new(f.bbox[3], f.bbox[4], f.bbox[5]),
                width: f.bbox[3] - f.bbox[0],
                height: f.bbox[5] - f.bbox[2],
                depth: f.bbox[4] - f.bbox[1],
            }
        } else {
            unit()
        }
    }

    fn internal_transform(&self, h: usize, frame: u32) -> ee_base::math::types::GeTransformation {
        let Some((m, _, _)) = self.node(h) else { return ee_base::math::types::GeTransformation::IDENTITY };
        let Some(f) = m.frames.get(frame as usize) else { return ee_base::math::types::GeTransformation::IDENTITY };
        if f.transform.len() == 16 {
            let mut mat = [[0.0f32; 4]; 4];
            for (r, row) in mat.iter_mut().enumerate() {
                for (c, cell) in row.iter_mut().enumerate() {
                    *cell = f.transform[r * 4 + c];
                }
            }
            ee_base::math::types::GeTransformation { m: mat }
        } else {
            ee_base::math::types::GeTransformation::IDENTITY
        }
    }

    fn lod_count(&self, h: usize) -> u32 {
        self.node(h).and_then(|(m, _, _)| m.counts.as_ref()).map_or(0, |c| c.lod)
    }

    fn polygon_count(&self, h: usize, lod: u32) -> u32 {
        let Some((m, _, _)) = self.node(h) else { return 0 };
        let Some(counts) = m.counts.as_ref() else { return 0 };
        let Some(l) = m.lods.get(lod as usize) else { return 0 };
        l.created.unwrap_or(counts.polygon)
    }

    fn material_count(&self, h: usize) -> u32 {
        self.node(h).map_or(0, |(m, _, _)| m.materials.len() as u32)
    }

    fn material(&self, h: usize, index: u32, lod: u32) -> ee_sim::geom::physical_walk::GePhysicalMaterial {
        let Some((m, _, _)) = self.node(h) else {
            return ee_sim::geom::physical_walk::GePhysicalMaterial {
                polygon_start: 0,
                polygon_length: 0,
                vertex_start: 0,
            };
        };
        let lods = m.counts.as_ref().map_or(0, |c| c.lod) as usize;
        let Some(mat) = m.materials.get(index as usize) else {
            return ee_sim::geom::physical_walk::GePhysicalMaterial {
                polygon_start: 0,
                polygon_length: 0,
                vertex_start: 0,
            };
        };
        let l = lod as usize;
        let polygon_start = mat.values.get(1 + 2 * l).copied().unwrap_or(0);
        let polygon_length = mat.values.get(2 + 2 * l).copied().unwrap_or(0);
        let vertex_start = mat.values.get(1 + 2 * lods).copied().unwrap_or(0);
        ee_sim::geom::physical_walk::GePhysicalMaterial { polygon_start, polygon_length, vertex_start }
    }

    fn triangle(
        &self,
        h: usize,
        key: ee_sim::geom::physical_walk::TriangleKey,
    ) -> [ee_base::math::types::Ge3DPoint; 3] {
        let zero = [ee_base::math::types::Ge3DPoint::default(); 3];
        let Some((m, _, _)) = self.node(h) else { return zero };
        let Some(lod) = m.lods.get(key.lod as usize) else { return zero };
        let base = (key.polygon as usize) * 3;
        if base + 2 >= lod.indices.len() {
            return zero;
        }
        let Some(frame) = m.frames.get(key.frame as usize) else { return zero };
        let mut out = zero;
        for (k, pt) in out.iter_mut().enumerate() {
            let vi = (key.vertex_start as usize) + (lod.indices[base + k] as usize);
            *pt = frame.points.get(vi).copied().unwrap_or_default();
        }
        out
    }

    fn sub_model_count(&self, h: usize) -> u32 {
        self.node(h).map_or(0, |(_, _, subs)| subs.len() as u32)
    }

    fn sub_model(&self, h: usize, index: u32) -> usize {
        self.node(h).and_then(|(_, _, subs)| subs.get(index as usize)).map_or(0, |&i| i + 1)
    }

    fn retry_line(
        &self,
        location: &ee_base::math::types::GeTransformation,
        model: usize,
        frame: u32,
        scale: f32,
        line: &ee_base::math::types::Ge3DLine,
        lod: u32,
    ) -> bool {
        let mut dist = 0.0f32;
        ee_sim::geom::physical_walk::line_walk(self, scale, location, model, frame, line, lod, &mut dist, false)
    }
}

fn insert_cem_collision_tree(
    store: &mut ee_sim::geom::collision::CollisionStore,
    model: &CemModel,
    shared: &[(u32, i32)],
    has_parent: bool,
) -> ee_sim::geom::collision::CollisionModelId {
    let mut sub_ids = Vec::with_capacity(model.sub_models.len());
    for sub in &model.sub_models {
        sub_ids.push(insert_cem_collision_tree(store, sub, shared, true));
    }
    let cm = cem_to_collision_model(model, shared, has_parent, sub_ids).expect("valid CemModel");
    store.insert(cm)
}

fn verify_differential_against<R: ee_sim::geom::physical_walk::Models>(
    store: &ee_sim::geom::collision::CollisionStore,
    cid: ee_sim::geom::collision::CollisionModelId,
    reference: &R,
    rid: R::M,
    node_frames: impl Fn(&R, R::M) -> u32,
    label: &str,
) -> (usize, usize)
where
    R::M: Copy,
{
    use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeTransformation, GeVector};
    use ee_sim::geom::physical_walk::{line_walk, scaled_walk, Models, Placed, TriangleKey};

    // 1. Structural parity across every node, frame, LOD, material, and triangle.
    let mut stack = vec![(cid, rid)];
    while let Some((c, r)) = stack.pop() {
        assert_eq!(store.has_parent(c), reference.has_parent(r), "{label}: has_parent");
        assert_eq!(store.center(c), reference.center(r), "{label}: center");
        assert_eq!(store.lod_count(c), reference.lod_count(r), "{label}: lod_count");
        assert_eq!(store.material_count(c), reference.material_count(r), "{label}: material_count");
        assert_eq!(store.sub_model_count(c), reference.sub_model_count(r), "{label}: sub_model_count");

        let n_frames = node_frames(reference, r).max(1);
        for f in 0..n_frames.min(4) {
            assert_eq!(store.radius(c, f).to_bits(), reference.radius(r, f).to_bits(), "{label}: radius f={f}");
            assert_eq!(store.bbox(c, f), reference.bbox(r, f), "{label}: bbox f={f}");
            assert_eq!(store.internal_transform(c, f), reference.internal_transform(r, f), "{label}: xf f={f}");
        }
        for lod in 0..store.lod_count(c) {
            assert_eq!(store.polygon_count(c, lod), reference.polygon_count(r, lod), "{label}: poly_count lod={lod}");
            for mi in 0..store.material_count(c) {
                let cm = store.material(c, mi, lod);
                let rm = reference.material(r, mi, lod);
                assert_eq!(cm, rm, "{label}: material mi={mi} lod={lod}");
                for p in 0..cm.polygon_length.min(16) {
                    let key =
                        TriangleKey { frame: 0, lod, polygon: cm.polygon_start + p, vertex_start: cm.vertex_start };
                    assert_eq!(store.triangle(c, key), reference.triangle(r, key), "{label}: tri {key:?}");
                }
            }
        }
        for s in 0..store.sub_model_count(c) {
            stack.push((store.sub_model(c, s), reference.sub_model(r, s)));
        }
    }

    // 2. Differential `line_walk` over a deterministic grid of rays around the model's bounding box.
    let bb = store.bbox(cid, 0);
    let cx = 0.5 * (bb.bottom_left_front.x + bb.top_right_back.x);
    let cy = 0.5 * (bb.bottom_left_front.y + bb.top_right_back.y);
    let cz = 0.5 * (bb.bottom_left_front.z + bb.top_right_back.z);
    let span = bb.width.max(bb.height).max(bb.depth).max(1.0);
    let frames = node_frames(reference, rid).clamp(1, 3);
    let mut line_hits = 0usize;

    for frame in 0..frames {
        for &scale in &[0.75f32, 1.0, 1.5] {
            for ix in -2..=3 {
                for iy in -1..=2 {
                    let rx = cx + (ix as f32) * 0.45 * span;
                    let ry = cy + (iy as f32) * 0.45 * span;
                    let ray = Ge3DLine {
                        start: Ge3DPoint::new(rx, ry, cz + 3.0 * span),
                        direction: GeVector::new(0.0, 0.0, -6.0 * span),
                    };
                    for &want_dist in &[true, false] {
                        let (mut dc, mut dr) = (0.0f32, 0.0f32);
                        let hc = line_walk(
                            store,
                            scale,
                            &GeTransformation::IDENTITY,
                            cid,
                            frame,
                            &ray,
                            2,
                            &mut dc,
                            want_dist,
                        );
                        let hr = line_walk(
                            reference,
                            scale,
                            &GeTransformation::IDENTITY,
                            rid,
                            frame,
                            &ray,
                            2,
                            &mut dr,
                            want_dist,
                        );
                        assert_eq!(hc, hr, "{label}: line_walk hit mismatch f={frame} scale={scale} ix={ix} iy={iy}");
                        if want_dist && hc {
                            assert_eq!(
                                dc.to_bits(),
                                dr.to_bits(),
                                "{label}: line_walk dist mismatch f={frame} scale={scale} dc={dc} dr={dr}"
                            );
                        }
                        if hc {
                            line_hits += 1;
                        }
                    }
                }
            }
        }
    }

    // 3. Differential `scaled_walk` (model-vs-model) across overlapping, offset, and separated placements.
    let mut scaled_hits = 0usize;
    let offsets = [0.0f32, 0.25 * span, 0.75 * span, 2.0 * span, 6.0 * span];
    let zero_line = Ge3DLine::default();
    for &dx in &offsets {
        for &dy in &[0.0f32, 0.25 * span, 2.0 * span] {
            let mut xf_b = GeTransformation::IDENTITY;
            xf_b.m[0][3] = dx;
            xf_b.m[1][3] = dy;
            let pa_c = Placed { scale: 1.0, location: GeTransformation::IDENTITY, model: cid, frame: 0 };
            let pa_r = Placed { scale: 1.0, location: GeTransformation::IDENTITY, model: rid, frame: 0 };
            let hc = scaled_walk(store, &pa_c, &xf_b, cid, 0, &zero_line, false, 2, 1.0, 1.0, 1.0);
            let hr = scaled_walk(reference, &pa_r, &xf_b, rid, 0, &zero_line, false, 2, 1.0, 1.0, 1.0);
            assert_eq!(hc, hr, "{label}: scaled_walk mismatch dx={dx} dy={dy}");
            if hc {
                scaled_hits += 1;
            }
        }
    }
    (line_hits, scaled_hits)
}

fn verify_differential_collision(model: &CemModel, label: &str) -> (usize, usize) {
    use ee_sim::geom::collision::CollisionStore;

    let mut store = CollisionStore::new();
    let cid = insert_cem_collision_tree(&mut store, model, &[], false);

    let mut reference = CemReferenceModels { nodes: Vec::new() };
    let rid = reference.insert_tree(model, false) + 1;

    verify_differential_against(
        &store,
        cid,
        &reference,
        rid,
        |r, h| r.node(h).and_then(|(m, _, _)| m.counts.as_ref()).map_or(1, |c| c.frame),
        label,
    )
}

/// Reference `Models` implementation reading directly from `EeGeModel`'s GE arrays populated by
/// `EeGeModel::store_loaded` (vertex arrays, polygon arrays, materials, bounding boxes, radii, internal transforms, and
/// sub-models) to differentially verify `store_loaded` -> `World::collision` against the stored GE arrays.
struct GeModelReferenceModels;

impl ee_sim::geom::physical_walk::Models for GeModelReferenceModels {
    type M = usize;

    fn is_null(&self, h: usize) -> bool {
        h == 0
    }

    fn has_parent(&self, h: usize) -> bool {
        if h == 0 {
            return false;
        }
        // SAFETY: live CppCounted EeGeModel owned by the test fixture for the duration of verification.
        unsafe { (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h)).has_parent() }
    }

    fn center(&self, h: usize) -> ee_base::math::types::Ge3DPoint {
        if h == 0 {
            return ee_base::math::types::Ge3DPoint::default();
        }
        // SAFETY: live EeGeModel.
        let c = unsafe { (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h)).center() };
        ee_base::math::types::Ge3DPoint::new(c[0], c[1], c[2])
    }

    fn radius(&self, h: usize, frame: u32) -> f32 {
        if h == 0 {
            return 0.0;
        }
        // SAFETY: live EeGeModel.
        unsafe {
            (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h))
                .frame_radii()
                .get(frame as usize)
                .copied()
                .unwrap_or(0.0)
        }
    }

    fn bbox(&self, h: usize, frame: u32) -> ee_base::math::types::GeBoundingBox {
        let unit = || ee_base::math::types::GeBoundingBox {
            bottom_left_front: ee_base::math::types::Ge3DPoint::default(),
            top_right_back: ee_base::math::types::Ge3DPoint::new(1.0, 1.0, 1.0),
            width: 1.0,
            height: 1.0,
            depth: 1.0,
        };
        if h == 0 {
            return unit();
        }
        // SAFETY: live EeGeModel.
        unsafe {
            (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h))
                .frame_boxes()
                .get(frame as usize)
                .copied()
                .unwrap_or_else(unit)
        }
    }

    fn internal_transform(&self, h: usize, frame: u32) -> ee_base::math::types::GeTransformation {
        if h == 0 {
            return ee_base::math::types::GeTransformation::IDENTITY;
        }
        // SAFETY: live EeGeModel.
        unsafe {
            (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h))
                .internal_transforms()
                .get(frame as usize)
                .copied()
                .unwrap_or(ee_base::math::types::GeTransformation::IDENTITY)
        }
    }

    fn lod_count(&self, h: usize) -> u32 {
        if h == 0 {
            return 0;
        }
        // SAFETY: live EeGeModel.
        unsafe { (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h)).lod_count() }
    }

    fn polygon_count(&self, h: usize, lod: u32) -> u32 {
        if h == 0 {
            return 0;
        }
        // SAFETY: live EeGeModel with real CppArray polygon arrays.
        unsafe {
            let m = &*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h);
            let pa = m.polygon_array_handle(lod);
            if pa == 0 {
                return 0;
            }
            let arr = &*core::ptr::with_exposed_provenance::<crate::ge::cppobj::CppArray>(pa);
            arr.rust
                .cast::<crate::geval::vertarr::EeGePolygonArray>()
                .as_ref()
                .map_or(0, |a| (a.0.indices().len() / 3) as u32)
        }
    }

    fn material_count(&self, h: usize) -> u32 {
        if h == 0 {
            return 0;
        }
        // SAFETY: live EeGeModel.
        unsafe { (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h)).material_count() }
    }

    fn material(&self, h: usize, index: u32, lod: u32) -> ee_sim::geom::physical_walk::GePhysicalMaterial {
        use crate::ge::smallobj::{ee_ge_mat_get, EeGeMat, EeGeMatField};
        let empty =
            ee_sim::geom::physical_walk::GePhysicalMaterial { polygon_start: 0, polygon_length: 0, vertex_start: 0 };
        if h == 0 {
            return empty;
        }
        // SAFETY: live EeGeModel and EeGeMat.
        unsafe {
            let m = &*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h);
            let Some(&mh) = m.material_handles().get(index as usize) else { return empty };
            if mh == 0 {
                return empty;
            }
            let mat: *mut EeGeMat = crate::ge::cppobj::counted(mh);
            ee_sim::geom::physical_walk::GePhysicalMaterial {
                polygon_start: ee_ge_mat_get(mat, EeGeMatField::PolygonStart, lod),
                polygon_length: ee_ge_mat_get(mat, EeGeMatField::PolygonLength, lod),
                vertex_start: ee_ge_mat_get(mat, EeGeMatField::VertexStart, 0),
            }
        }
    }

    fn triangle(
        &self,
        h: usize,
        key: ee_sim::geom::physical_walk::TriangleKey,
    ) -> [ee_base::math::types::Ge3DPoint; 3] {
        use crate::geval::vertarr::{EeGePolygonArray, EeGeVertexArray};
        let zero = [ee_base::math::types::Ge3DPoint::default(); 3];
        if h == 0 {
            return zero;
        }
        // SAFETY: live EeGeModel with real CppArray vertex and polygon arrays.
        unsafe {
            let m = &*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h);
            let pa = m.polygon_array_handle(key.lod);
            let va = m.vertex_array_handle(key.frame);
            if pa == 0 || va == 0 {
                return zero;
            }
            let p_arr = &*core::ptr::with_exposed_provenance::<crate::ge::cppobj::CppArray>(pa);
            let Some(polys) = p_arr.rust.cast::<EeGePolygonArray>().as_ref() else { return zero };
            let indices = polys.0.indices();
            let base = (key.polygon as usize) * 3;
            if base + 2 >= indices.len() {
                return zero;
            }
            let v_arr = &*core::ptr::with_exposed_provenance::<crate::ge::cppobj::CppArray>(va);
            let Some(verts) = v_arr.rust.cast::<EeGeVertexArray>().as_ref() else { return zero };
            let mut out = zero;
            for (k, pt) in out.iter_mut().enumerate() {
                let vi = (key.vertex_start as usize) + (indices[base + k] as usize);
                *pt = match verts {
                    EeGeVertexArray::Standard(a) => {
                        a.vertices().get(vi).map_or_default(|v| ee_base::math::types::Ge3DPoint::new(v.x, v.y, v.z))
                    }
                    EeGeVertexArray::Color(a) => {
                        a.vertices().get(vi).map_or_default(|v| ee_base::math::types::Ge3DPoint::new(v.x, v.y, v.z))
                    }
                };
            }
            out
        }
    }

    fn sub_model_count(&self, h: usize) -> u32 {
        if h == 0 {
            return 0;
        }
        // SAFETY: live EeGeModel.
        unsafe { (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h)).sub_model_handles().len() as u32 }
    }

    fn sub_model(&self, h: usize, index: u32) -> usize {
        if h == 0 {
            return 0;
        }
        // SAFETY: live EeGeModel.
        unsafe {
            (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h))
                .sub_model_handles()
                .get(index as usize)
                .copied()
                .unwrap_or(0)
        }
    }

    fn retry_line(
        &self,
        location: &ee_base::math::types::GeTransformation,
        model: usize,
        frame: u32,
        scale: f32,
        line: &ee_base::math::types::Ge3DLine,
        lod: u32,
    ) -> bool {
        let mut dist = 0.0f32;
        ee_sim::geom::physical_walk::line_walk(self, scale, location, model, frame, line, lod, &mut dist, false)
    }
}

/// Exercises `EeGeModel::store_loaded` end-to-end, comparing the `World::collision` (`CollisionStore`) entry it
/// inserts directly against the `EeGeModel` GE arrays stored by `store_loaded`.
fn verify_store_loaded_differential_collision(model: &CemModel, label: &str) -> (usize, usize) {
    // SAFETY: `load_real_ge_model` backs all GE vertex/polygon arrays, materials, and sub-models until `destroy`.
    unsafe {
        let (root_handle, root_ptr) = crate::ge::modobj::tests::load_real_ge_model(model, &[]);
        let cid = (*root_ptr).collision_id();
        assert!(!cid.is_null(), "{label}: store_loaded must populate World::collision");
        let hits = ee_sim::world::game_hooks::with_world(|w| {
            verify_differential_against(
                w.collision(),
                cid,
                &GeModelReferenceModels,
                root_handle,
                |_, h| (*crate::ge::cppobj::counted::<crate::ge::modobj::EeGeModel>(h)).frame_count(),
                label,
            )
        });
        crate::ge::modobj::EeGeModel::destroy(root_ptr);
        hits
    }
}

#[test]
fn gltf_differential_collision_multi_node_multi_lod_multi_material() {
    let bytes = multi_node_multi_lod_gltf();
    let cem = crate::openformats::gltf_to_model(&bytes, None, crate::ge::model_store::SharedFrames(&[]))
        .expect("decode multi-node multi-LOD glTF");
    let counts = cem.counts.as_ref().expect("root counts");
    assert_eq!(counts.lod, 2, "expected 2 LODs from EE_model.lods");
    assert_eq!(counts.material, 2, "expected 2 materials on root");
    assert_eq!(counts.frame, 2, "expected 2 frames from morph target");
    assert_eq!(cem.sub_models.len(), 1, "expected 1 child sub-model");

    let (line_hits, scaled_hits) = verify_differential_collision(&cem, "embedded_multi_node_lod");
    assert!(line_hits > 0, "expected real line_walk hits on embedded glTF");
    assert!(scaled_hits > 0, "expected real scaled_walk hits on embedded glTF");

    let (ge_line_hits, ge_scaled_hits) =
        verify_store_loaded_differential_collision(&cem, "embedded_multi_node_lod_store_loaded");
    assert_eq!((ge_line_hits, ge_scaled_hits), (line_hits, scaled_hits));
}

/// Differential collision verification on real decoded retail glTF models:
/// 1. `gltf_to_model` -> `cem_to_collision_model` -> `CollisionStore` vs `CemReferenceModels`
/// 2. `EeGeModel::store_loaded` -> `World::collision` (`CollisionStore`) vs `EeGeModel` GE arrays
///
/// Emits `RETAIL_GLTF_DIFF: PASS (3 models)` or `RETAIL_GLTF_DIFF: SKIP (no data root)`.
#[test]
fn gltf_differential_collision_retail_models_when_data_root_present() {
    use std::path::PathBuf;

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let candidates = [
        std::env::var_os("EE_DATA_ROOT").map(PathBuf::from),
        Some(repo_root.join("build/data-root")),
        Some(repo_root.join("build/open_data/tree")),
    ];
    let Some(models_dir) = candidates.into_iter().flatten().map(|root| root.join("Data/Models")).find(|d| d.is_dir())
    else {
        eprintln!("RETAIL_GLTF_DIFF: SKIP (no data root)");
        return;
    };

    let sample_names = ["air_a10_10.gltf", "air_apache_10.gltf", "bld_capitol_15.gltf"];
    let mut tested = 0usize;
    for name in sample_names {
        let path = models_dir.join(name);
        assert!(path.is_file(), "expected retail sample model {name} at {path:?}");
        let bytes = std::fs::read(&path).expect("read retail glTF");
        let dir = path.parent().unwrap().to_path_buf();
        let mut resolve = |uri: &[u8]| std::str::from_utf8(uri).ok().and_then(|s| std::fs::read(dir.join(s)).ok());
        let cem =
            crate::openformats::gltf_to_model(&bytes, Some(&mut resolve), crate::ge::model_store::SharedFrames(&[]))
                .unwrap_or_else(|e| panic!("decode retail {name}: {e:?}"));
        let (line_hits, scaled_hits) = verify_differential_collision(&cem, name);
        assert!(line_hits > 0, "expected line_walk hits on retail model {name}");
        assert!(scaled_hits > 0, "expected scaled_walk hits on retail model {name}");
        let (ge_line_hits, ge_scaled_hits) =
            verify_store_loaded_differential_collision(&cem, &format!("{name}[store_loaded]"));
        assert_eq!((ge_line_hits, ge_scaled_hits), (line_hits, scaled_hits));
        tested += 1;
    }
    assert_eq!(tested, sample_names.len(), "all retail sample models must be verified");
    eprintln!("RETAIL_GLTF_DIFF: PASS ({tested} models)");
}
