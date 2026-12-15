use super::*;

/// A little-endian file in memory (a failed read leaves the value as it was and returns 1).
#[derive(Default)]
struct Mem {
    bytes: Vec<u8>,
    at: usize,
}

impl Mem {
    fn take(&mut self, n: usize) -> Option<Vec<u8>> {
        (self.at + n <= self.bytes.len()).then(|| {
            self.at += n;
            self.bytes[self.at - n..self.at].to_vec()
        })
    }
}

impl FilePrims for Mem {
    fn read_bytes(&mut self, data: &mut [u8], read: &mut u32) -> i32 {
        self.take(data.len()).map_or(1, |b| {
            data.copy_from_slice(&b);
            *read = data.len() as u32;
            0
        })
    }
    fn write_bytes(&mut self, data: &[u8], written: &mut u32) -> i32 {
        self.bytes.extend_from_slice(data);
        *written = data.len() as u32;
        0
    }
}

#[test]
fn values_round_trip_at_the_saved_games_widths() {
    let mut m = crate::cp::file::test_file::Bytes::default();
    assert_eq!(m.write_ulong(0xffff_fffe), 0);
    assert_eq!(m.write_long(-3), 0);
    assert_eq!(m.write_float(1.5), 0);
    assert_eq!(m.write_bool(true), 0);
    assert_eq!(m.write_ushort(0x2345), 0);
    assert_eq!(m.data, [254, 255, 255, 255, 253, 255, 255, 255, 0, 0, 192, 63, 1, 69, 35]);
    m.data[12] = 7;
    let (mut u, mut i, mut f, mut b, mut s) = (0, 0, 0., false, 0);
    assert_eq!(m.read_ulong(&mut u), 0);
    assert_eq!(m.read_long(&mut i), 0);
    assert_eq!(m.read_float(&mut f), 0);
    assert_eq!(m.read_bool(&mut b), 0);
    assert_eq!(m.read_ushort(&mut s), 0);
    assert_eq!((u, i, f, b, s), (0xffff_fffe, -3, 1.5, true, 0x2345));
}

#[test]
fn a_failed_read_preserves_seeded_fields() {
    let mut m = crate::cp::file::test_file::Bytes::default();
    let (mut u, mut i, mut b) = (u32::MAX, -5, true);
    assert_ne!(m.read_ulong(&mut u), 0);
    assert_ne!(m.read_long(&mut i), 0);
    assert_ne!(m.read_bool(&mut b), 0);
    assert_eq!((u, i, b), (u32::MAX, -5, true));
}

#[test]
fn levels_are_0x40_raw_bytes() {
    let mut m = Mem::default();
    let out: [i32; 16] = core::array::from_fn(|i| (i as i32) * 3 - 5);
    assert_eq!(write_levels(&mut m, &out), 0);
    assert_eq!(m.bytes.len(), 0x40);
    let mut back = [0i32; 16];
    assert_eq!(read_levels(&mut m, &mut back), 0);
    assert_eq!(back, out);
}
