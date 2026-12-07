//! `values.rs`'s tests: the codecs stop at the first error with what they read so far, and viewport copy keeps every
//! bit.

use super::*;
use crate::geval::io::BufferIo;

fn sample() -> GeTransformation {
    let mut t = GeTransformation::IDENTITY;
    for (i, row) in t.m.iter_mut().enumerate() {
        for (j, e) in row.iter_mut().enumerate() {
            *e = (i * 4 + j) as f32 * 0.5 - 3.0;
        }
    }
    t.m[1][2] = -0.0;
    t.m[2][1] = f32::from_bits(0x7fc0_1234);
    t
}

fn bits(t: &GeTransformation) -> Vec<u32> {
    t.m.iter().flatten().map(|e| e.to_bits()).collect()
}

#[test]
fn a_transformation_saves_row_by_row_and_a_short_file_keeps_what_was_read() {
    let s = sample();
    let mut out = BufferIo::writer();
    let mut src = s;
    assert_eq!(t_io(&mut src, &mut out, true), OK);
    assert_eq!(out.bytes.len(), 64);
    assert_eq!(&out.bytes[4..8], &s.m[0][1].to_le_bytes());
    let mut back = GeTransformation::IDENTITY;
    assert_eq!(t_io(&mut back, &mut BufferIo::reader(out.bytes.clone()), false), OK);
    assert_eq!(bits(&back), bits(&s));
    // 5 floats and a half: rows 0 and [1][0] read, the rest as they were
    let mut part = GeTransformation::IDENTITY;
    let r = t_io(&mut part, &mut BufferIo::reader(out.bytes[..22].to_vec()), false);
    assert_eq!(r, crate::geval::io::END_OF_FILE);
    assert_eq!(part.m[0], s.m[0]);
    assert_eq!(part.m[1][0], s.m[1][0]);
    assert_eq!(part.m[1][1..], GeTransformation::IDENTITY.m[1][1..]);
    assert_eq!(part.m[3], GeTransformation::IDENTITY.m[3]);
    // a write refused at the third float stops there
    let mut limited = BufferIo { write_limit: 10, ..BufferIo::writer() };
    assert_eq!(t_io(&mut src, &mut limited, true), crate::geval::io::FAILED);
    assert_eq!(limited.bytes.len(), 8);
}

#[test]
fn a_closed_file_is_not_open_and_reads_nothing() {
    let mut v = [1.0f32, 2.0, 3.0];
    let mut io = BufferIo::reader(vec![0; 12]);
    let [a, b, c] = &mut v;
    let r = fields_io(&mut [a, b, c], &mut io, 0, false, false);
    assert_eq!(r, 4);
    assert_eq!(io.position, 0);
    assert_eq!(v, [1.0, 2.0, 3.0]);
}

#[test]
fn the_fields_go_in_the_order_given_and_stop_at_the_first_error() {
    // GERectangle: left, top, right, bottom (not its member order)
    let mut rect = [10.0f32, 20.0, 30.0, 40.0];
    let mut out = BufferIo::writer();
    let [r0, r1, r2, r3] = &mut rect;
    assert_eq!(fields_io(&mut [r1, r0, r2, r3], &mut out, 1, true, false), OK);
    assert_eq!(&out.bytes[0..4], &20.0f32.to_le_bytes());
    // an unasked open state (-1, GEColor) reads all; a short file keeps what was read
    let mut back = [0.0f32; 4];
    let [b0, b1, b2, b3] = &mut back;
    let r = fields_io(&mut [b0, b1, b2, b3], &mut BufferIo::reader(out.bytes[..9].to_vec()), -1, false, false);
    assert_eq!(r, crate::geval::io::END_OF_FILE);
    assert_eq!(back, [20.0, 10.0, 0.0, 0.0]);
}

#[test]
fn a_failed_texture_coordinate_sets_the_position_back() {
    let mut uv = [0.5f32, 0.25];
    let [u, v] = &mut uv;
    let mut io = BufferIo::reader(vec![0; 6]);
    io.position = 2;
    let r = fields_io(&mut [u, v], &mut io, 1, false, true);
    assert_eq!(r, crate::geval::io::END_OF_FILE);
    assert_eq!(io.position, 2);
    assert_eq!(uv, [0.0, 0.25]);
    // without the restore the position stays after the read field
    io.position = 2;
    let [u, v] = &mut uv;
    fields_io(&mut [u, v], &mut io, 1, false, false);
    assert_eq!(io.position, 6);
}

#[test]
fn a_viewport_copy_is_every_field() {
    let v = GeViewport { half_width: 3.0, far_depth: -0.0, ..GeViewport::default() };
    let mut out = GeViewport::default();
    ee_ge_viewport_copy(&mut out, &v);
    assert_eq!(out, v);
    assert_eq!(out.far_depth.to_bits(), 0x8000_0000);
}
