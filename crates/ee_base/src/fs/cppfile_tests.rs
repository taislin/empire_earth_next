use super::*;
use std::sync::Mutex;

/// The test double's file: a byte vector with a read position, every call logged.
pub(crate) struct MemFile {
    pub(crate) data: Vec<u8>,
    pub(crate) pos: usize,
    pub(crate) log: Vec<String>,
}

impl MemFile {
    pub(super) fn read_u32(&mut self, v: &mut u32) -> i32 {
        self.log.push("read_u32".into());
        if self.pos + 4 > self.data.len() {
            return 0x12;
        }
        *v = u32::from_le_bytes(self.data[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        0
    }
    pub(super) fn read_any(&mut self, out: &mut [u8], what: &str) -> (i32, u32) {
        self.log.push(format!("{what} {}", out.len()));
        let k = (self.data.len() - self.pos).min(out.len());
        out[..k].copy_from_slice(&self.data[self.pos..self.pos + k]);
        self.pos += k;
        (0, k as u32)
    }
    pub(super) fn write_u32(&mut self, v: u32) -> i32 {
        self.log.push(format!("write_u32 {v}"));
        self.data.extend_from_slice(&v.to_le_bytes());
        0
    }
    pub(super) fn write_any(&mut self, data: &[u8], what: &str) -> (i32, u32) {
        self.log.push(format!("{what} {}", data.len()));
        self.data.extend_from_slice(data);
        (0, data.len() as u32)
    }
    pub(super) fn read_i32(&mut self, v: &mut i32) -> i32 {
        let mut u = 0u32;
        let r = self.read_u32(&mut u);
        self.log.last_mut().unwrap().replace_range(.., "read_i32");
        if r == 0 {
            *v = u as i32;
        }
        r
    }
    pub(super) fn read_f32(&mut self, v: &mut f32) -> i32 {
        let mut u = 0u32;
        let r = self.read_u32(&mut u);
        self.log.last_mut().unwrap().replace_range(.., "read_f32");
        if r == 0 {
            *v = f32::from_bits(u);
        }
        r
    }
    pub(super) fn write_i32(&mut self, v: i32) -> i32 {
        let r = self.write_u32(v as u32);
        self.log.last_mut().unwrap().replace_range(.., &format!("write_i32 {v}"));
        r
    }
    pub(super) fn write_f32(&mut self, v: f32) -> i32 {
        let r = self.write_u32(v.to_bits());
        self.log.last_mut().unwrap().replace_range(.., &format!("write_f32 {v}"));
        r
    }
    pub(super) fn read_u8(&mut self, v: &mut u8) -> i32 {
        self.log.push("read_u8".into());
        let Some(&b) = self.data.get(self.pos) else { return 0x12 };
        *v = b;
        self.pos += 1;
        0
    }
    pub(super) fn read_u16(&mut self, v: &mut u16) -> i32 {
        self.log.push("read_u16".into());
        if self.pos + 2 > self.data.len() {
            return 0x12;
        }
        *v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        0
    }
    pub(super) fn write_u8(&mut self, v: u8) -> i32 {
        self.log.push(format!("write_u8 {v}"));
        self.data.push(v);
        0
    }
    pub(super) fn write_u16(&mut self, v: u16) -> i32 {
        self.log.push(format!("write_u16 {v}"));
        self.data.extend_from_slice(&v.to_le_bytes());
        0
    }
    pub(super) fn read_bool(&mut self, v: &mut bool) -> i32 {
        self.log.push("read_bool".into());
        if self.pos >= self.data.len() {
            return 0x12;
        }
        *v = self.data[self.pos] != 0;
        self.pos += 1;
        0
    }
    pub(super) fn write_bool(&mut self, v: bool) -> i32 {
        self.log.push(format!("write_bool {v}"));
        self.data.push(u8::from(v));
        0
    }
}

static LOCK: Mutex<()> = Mutex::new(());
thread_local! {
    /// Whether this test thread's `CppFile` calls target a [`MemFile`].
    static USE_MEM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn with_mem<R>(f: *mut c_void, op: impl FnOnce(&mut MemFile) -> R) -> Option<R> {
    USE_MEM.with(|u| u.get()).then(|| {
        // SAFETY: while `USE_MEM` is true on this thread, `CppFile.0` is the `&mut MemFile` from `with_file`.
        op(unsafe { &mut *(f as *mut MemFile) })
    })
}

struct ResetMem;
impl Drop for ResetMem {
    fn drop(&mut self) {
        USE_MEM.with(|u| u.set(false));
    }
}

/// Runs `f` on a logging test file holding `data` (one test at a time).
pub(crate) fn with_file<R>(data: &[u8], f: impl FnOnce(CppFile) -> R) -> (R, MemFile) {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    USE_MEM.with(|u| u.set(true));
    let _reset = ResetMem;
    let mut m = MemFile { data: data.to_vec(), pos: 0, log: Vec::new() };
    let r = f(CppFile(&mut m as *mut MemFile as *mut c_void));
    (r, m)
}

#[test]
fn a_long_is_read_through_a_32_bit_copy_kept_on_a_short_read() {
    let ((), m) = with_file(&[0xfe, 0xff, 0xff, 0xff, 1, 2], |mut f| {
        let mut v: i32 = 5;
        assert_eq!(f.read_i32(&mut v), 0);
        assert_eq!(v, -2);
        let mut u: u32 = 9;
        assert_eq!(f.read_u32(&mut u), 0x12);
        assert_eq!(u, 9);
    });
    assert_eq!(m.log, ["read_i32", "read_u32"]);
}

#[test]
fn the_calls_reach_the_registered_table() {
    let ((), m) = with_file(&[7, 0, 0, 0, b'a', b'b', b'c'], |mut f| {
        let mut v = 0;
        assert_eq!(f.read_u32(&mut v), 0);
        assert_eq!(v, 7);
        let mut two = [0u8; 2];
        assert_eq!(FsFile::read_bytes(&mut f, &mut two), (0, 2));
        assert_eq!(&two, b"ab");
        let mut rest = [0u8; 4];
        assert_eq!(CppFile::read_text(&mut f, &mut rest), (0, 1));
        assert_eq!(f.write_u32(9), 0);
        assert_eq!(FsWrite::write_bytes(&mut f, b"xy"), (0, 2));
        assert_eq!(CppFile::write_text(&mut f, b"z"), (0, 1));
    });
    assert_eq!(m.log, ["read_u32", "read_bytes 2", "read_text 4", "write_u32 9", "write_bytes 2", "write_text 1"]);
    assert_eq!(&m.data[7..], &[9, 0, 0, 0, b'x', b'y', b'z']);
}

#[test]
fn the_small_values_and_the_open_state_reach_the_table() {
    let ((), m) = with_file(&[7, 1, 2], |mut f| {
        assert!(f.is_open());
        let (mut b, mut s) = (0u8, 0u16);
        assert_eq!(f.read_u8(&mut b), 0);
        assert_eq!(f.read_u16(&mut s), 0);
        assert_eq!((b, s), (7, 0x201));
        assert_eq!(f.read_u8(&mut b), 0x12);
        assert_eq!(f.write_u8(5), 0);
        assert_eq!(f.write_u16(0x302), 0);
    });
    assert_eq!(m.log, ["is_open", "read_u8", "read_u16", "read_u8", "write_u8 5", "write_u16 770"]);
    assert_eq!(&m.data[3..], &[5, 2, 3]);
}

#[test]
fn a_bool_is_read_as_any_non_zero_byte_and_kept_on_a_short_read() {
    let ((), m) = with_file(&[3, 0], |mut f| {
        let mut v = false;
        assert_eq!(f.read_bool(&mut v), 0);
        assert!(v);
        assert_eq!(f.read_bool(&mut v), 0);
        assert!(!v);
        v = true;
        assert_eq!(f.read_bool(&mut v), 0x12);
        assert!(v);
        assert_eq!(f.write_bool(true), 0);
    });
    assert_eq!(m.log, ["read_bool", "read_bool", "read_bool", "write_bool true"]);
    assert_eq!(&m.data[2..], &[1]);
}

#[test]
fn a_memory_file_is_read_and_written_by_its_kind() {
    use crate::fs::memfile::EeFsMemFile;
    use crate::fs::spec::EeFsMemFileObj;
    let mut o = EeFsMemFileObj::new(EeFsMemFile::new(16, true, 1));
    let mut f = CppFile(&mut o as *mut EeFsMemFileObj as *mut c_void);
    assert!(f.is_open());
    assert_eq!(f.write_u32(0x0403_0201), 0);
    assert_eq!(f.write_bool(true), 0);
    assert_eq!(CppFile::write_text(&mut f, b"ab"), (0, 2));
    assert_eq!(f.set_position(0, 0, false), 0);
    let (mut v, mut b, mut t) = (0u32, false, [0u8; 2]);
    assert_eq!(f.read_u32(&mut v), 0);
    assert_eq!(f.read_bool(&mut b), 0);
    assert_eq!(CppFile::read_text(&mut f, &mut t), (0, 2));
    assert_eq!((v, b, &t), (0x0403_0201, true, b"ab"));
    assert_ne!(f.read_u8(&mut 0), 0);
}

#[test]
fn dropping_an_open_memory_file_removes_its_temporary_copy() {
    use crate::fs::spec::{EeFsMemFileObj, FsFileMut};
    use crate::plat_sys::file::safe::file_exists;
    let mut owner = EeFsMemFileObj::new(crate::fs::EeFsMemFile::new(16, true, 1));
    assert_eq!(owner.state_mut().write(b"payload"), (0, 7));
    assert_eq!(FsFileMut::Mem(&mut owner).fopen(c"rb"), 0);
    let path = owner.temporary_file_name.bytes().to_vec();
    assert!(file_exists(&path));
    drop(owner);
    assert!(!file_exists(&path));
}

#[test]
fn transferred_spec_keeps_its_strings() {
    use crate::fs::spec::TempSpec;
    let mut spec = TempSpec::new();
    spec.0.volume.assign_bytes(b"C:");
    spec.0.directory.assign_bytes(br"\test\");
    spec.0.file.assign_bytes(b"slot.sav");
    let transferred = TempSpec(spec.into_inner());
    assert_eq!(transferred.0.full_path_bytes(), br"C:\test\slot.sav");
}
