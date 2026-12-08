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
    assert_eq!(
        host.take_log(),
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
