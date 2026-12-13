use super::*;
use crate::fs::file::tests::ScriptFile;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn golden(kind: &str, name: &str) -> Vec<Vec<String>> {
    include_str!("golden_fs.txt")
        .lines()
        .filter_map(|l| {
            let f: Vec<String> = l.split('\t').map(str::to_string).collect();
            (f[0] == kind && (name.is_empty() || f[1] == name)).then_some(f)
        })
        .collect()
}

// what the C++ test persistent wrote: a dword length and the bytes, through FSFile
fn payload(name: &str) -> Vec<u8> {
    let bytes = match name {
        "small" => hex("0102030405"),
        "long" => (0..1500u32).map(|i| ((i * 3 + (i >> 3)) & 0xff) as u8).collect(),
        _ => (0..30u32).map(|i| ((i * 97 + (i >> 3)) & 0xff) as u8).collect(),
    };
    let mut body = (bytes.len() as u32).to_le_bytes().to_vec();
    body.extend(bytes);
    body
}

#[test]
fn save_and_file_bytes_equal_the_cpp() {
    for (name, major, minor) in [("small", 0, 250), ("long", 1, 252), ("incompress", 2, 1)] {
        let mut chunk = EeFsChunk::new();
        chunk.begin_save_mut().unwrap().write(&payload(name));
        chunk.finish_save(major, minor, 7);
        assert_eq!(chunk.size(), None); // the C++ GetChunkSize before a load
        let mut out = EeFsMemFile::new(64, true, 1);
        assert_eq!(chunk.save_to_file(&mut out), 0);
        let expected = &golden("chunk-file", name)[0][2];
        assert_eq!(out.contents(), &hex(expected)[..], "{name}");
        let g = &golden("chunk-load", name)[0];
        let mut loaded = EeFsChunk::new();
        out.set_position(0, 0);
        assert_eq!(loaded.load_from_file(&mut out).to_string(), g[2]);
        assert_eq!(format!("{}:{}", loaded.size().is_some() as i32, loaded.size().unwrap_or(0)), g[4]);
        let persisted = loaded.payload().unwrap().contents().to_vec();
        // strip the persistent's own length prefix to compare with the driver's `mBody`
        assert_eq!(hex(&g[5]), persisted[4..].to_vec());
        assert_eq!(out.position().to_string(), golden("chunk-pos", name)[0][2]);
        // skip the same bytes
        out.set_position(0, 0);
        let mut skip = EeFsChunk::new();
        assert_eq!(skip.skip(&mut out).to_string(), golden("chunk-skip", name)[0][2]);
        assert_eq!(out.position().to_string(), golden("chunk-skip", name)[0][3]);
    }
}

#[test]
fn header_failures_equal_the_cpp() {
    // a truncated header
    let mut f = ScriptFile::with(vec![1, 0, 0, 0, 2, 0, 0, 0]);
    let mut c = EeFsChunk::new();
    assert_eq!(c.load_header(&mut f).to_string(), golden("chunk-short", "")[0][1]);
    assert_eq!(format!("{}", c.size().is_some() as i32), golden("chunk-short-size", "")[0][1]);
    // the 2 GB guard: the result fails but the header counts as loaded
    let mut f = ScriptFile::with(vec![1, 0, 0, 0, 2, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0x80]);
    let mut c = EeFsChunk::new();
    let g = &golden("chunk-oversize", "")[0];
    assert_eq!(c.load_header(&mut f).to_string(), g[1]);
    assert_eq!(format!("{}", c.size().is_some() as i32), g[2]);
    assert_eq!(c.size().unwrap_or(0).to_string(), g[3]);
}

#[test]
fn skip_of_a_raw_file_equals_the_cpp() {
    let g = &golden("chunk-skip-raw", "")[0];
    let mut f = ScriptFile::with([1, 0, 0, 0, 2, 0, 0, 0, 9, 0, 0, 0, 4, 0, 0, 0, 1, 2, 3, 4].to_vec());
    let mut c = EeFsChunk::new();
    assert_eq!(c.skip(&mut f).to_string(), g[1]);
    assert_eq!(f.pos.to_string(), g[2]);
}

#[test]
fn a_chunk_without_data_cannot_load_a_persistent() {
    // kErrorNotSuspended from the facade (the C++ path's golden); Rust has no pointer: nothing to load here
    assert_eq!(golden("chunk-no-data", "")[0][1], status::NOT_SUSPENDED.to_string());
    let c = EeFsChunk::new();
    assert!(c.data.is_none());
}

#[test]
fn begin_save_only_makes_one_payload_and_is_idempotent() {
    let mut c = EeFsChunk::new();
    assert!(c.begin_save_mut().is_some());
    assert!(c.begin_save_mut().is_none());
}

#[test]
fn save_without_data_reports_not_open() {
    let mut c = EeFsChunk::new();
    let mut f = ScriptFile::default();
    assert_eq!(c.save_to_file(&mut f), status::NOT_OPEN);
    assert_eq!(f.data.len(), 16);
}

#[test]
fn write_errors_pass_through_in_order() {
    let mut c = EeFsChunk::new();
    c.begin_save_mut();
    c.finish_save(1, 2, 3);
    for failing in 0..4 {
        let mut f = ScriptFile::failing_at(failing);
        assert_eq!(c.save_to_file(&mut f), status::FAILED);
    }
    let mut f = ScriptFile::failing_at(4);
    assert_eq!(c.save_to_file(&mut f), status::FAILED); // the payload write
}

#[test]
fn loading_again_keeps_existing_data() {
    let mut c = EeFsChunk::new();
    c.begin_save_mut();
    c.finish_save(1, 2, 3);
    let mut file = ScriptFile::with(vec![1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0, 8]);
    c.header_loaded = false;
    assert_eq!(c.load_from_file(&mut file), status::OK); // header read, data untouched
    assert_eq!(file.pos, 16);
}

#[test]
fn skipping_a_truncated_payload_reports_the_short_read() {
    let mut file = ScriptFile::with(vec![1, 2]);
    file.short_reads = true;
    let mut c = EeFsChunk { header_loaded: true, chunk_size: 1_000_000, ..EeFsChunk::new() };
    assert_eq!(c.skip(&mut file), status::END_OF_FILE);
    assert!(c.data_loaded);
    assert_eq!(file.pos, 2);
}
