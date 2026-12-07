//! `surface_px.rs`'s tests: each loop against the original's formulas on 32-bit and 16-bit surfaces (the scratch
//! golden over the unmodified GESurface.cpp ran the whole codecs through libjpeg, gone since; these pin the rows).

use super::*;

const A8R8G8B8: u32 = 0;
const R5G6B5: u32 = 7;
const A4R4G4B4: u32 = 2;

fn bytes_u32(px: &[u32]) -> Vec<u8> {
    px.iter().flat_map(|v| v.to_ne_bytes()).collect()
}
fn bytes_u16(px: &[u16]) -> Vec<u8> {
    px.iter().flat_map(|v| v.to_ne_bytes()).collect()
}
fn read_u32(bytes: &[u8]) -> Vec<u32> {
    bytes.as_chunks::<4>().0.iter().map(|&c| u32::from_ne_bytes(c)).collect()
}
fn read_u16(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_ne_bytes(c)).collect()
}

#[test]
fn a_row_out_in_each_order() {
    let row32 = bytes_u32(&[0x8011_2233, 0xff44_5566]);
    let mut out = [0u8; 6];
    ee_ge_surf_row_out(A8R8G8B8, 32, &row32, 2, EeGeSurfRow::Bgr, &mut out);
    assert_eq!(out, [0x33, 0x22, 0x11, 0x66, 0x55, 0x44]);
    ee_ge_surf_row_out(A8R8G8B8, 32, &row32, 2, EeGeSurfRow::Rgb, &mut out);
    assert_eq!(out, [0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
    ee_ge_surf_row_out(A8R8G8B8, 32, &row32, 2, EeGeSurfRow::Alpha, &mut out);
    assert_eq!(out, [0x80, 0x80, 0x80, 0xff, 0xff, 0xff]);
    let row16 = bytes_u16(&[0xf81f]);
    let mut out = [0u8; 3];
    ee_ge_surf_row_out(R5G6B5, 16, &row16, 1, EeGeSurfRow::Rgb, &mut out);
    let p = u32::from(0xf81fu16);
    assert_eq!(out, [unpack_red(R5G6B5, p), unpack_green(R5G6B5, p), unpack_blue(R5G6B5, p)]);
    assert_eq!(out[1], 0);
}

#[test]
fn a_scanline_in_packs_opaque_and_skips_the_padding() {
    let src = [1u8, 2, 3, 4, 5, 6];
    let mut px = vec![0u8; 16];
    let adv = ee_ge_surf_row_in(A4R4G4B4, 32, &src, false, &mut px, 1);
    assert_eq!(read_u32(&px)[..2], [0xff01_0203, 0xff04_0506]);
    assert_eq!(adv, 12);
    let mut px = vec![0u8; 6];
    let src = [0xffu8, 0x80, 0x10];
    let adv = ee_ge_surf_row_in(R5G6B5, 16, &src, false, &mut px, 2);
    assert_eq!(u32::from(read_u16(&px)[0]), pack(R5G6B5, 0xff, 0x80, 0x10, 0xff) & 0xffff);
    assert_eq!(adv, 6);
}

#[test]
fn a_scanline_in_merges_the_alpha_and_reads_past_the_line_as_zero() {
    let mut px = bytes_u32(&[0x0011_2233]);
    ee_ge_surf_row_in(A8R8G8B8, 32, &[0x9au8, 0, 0], true, &mut px, 0);
    assert_eq!(read_u32(&px)[0], 0x9a11_2233);
    let mut px = bytes_u16(&[0xffff]);
    ee_ge_surf_row_in(A4R4G4B4, 16, &[0x30u8, 0, 0], true, &mut px, 0);
    assert_eq!(read_u16(&px)[0], 0x3fff);
    // a one-component line of two bytes: the second pixel's green and blue are past it
    let mut px = vec![0u8; 8];
    ee_ge_surf_row_in(A8R8G8B8, 32, &[7u8, 8], false, &mut px, 0);
    assert_eq!(read_u32(&px)[0], 0xff07_0800);
    assert_eq!(read_u32(&px)[1], 0);
}

#[test]
fn a_png_is_stored_into_the_top_left_with_or_without_alpha() {
    let src = [0x10u8, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80];
    let mut px = vec![0u8; 24];
    ee_ge_surf_png_store(A8R8G8B8, 32, false, &src, 1, 2, &mut px, 12);
    assert_eq!(read_u32(&px), [0x4030_2010, 0, 0, 0x8070_6050, 0, 0]);
    let mut px = vec![0u8; 4];
    ee_ge_surf_png_store(A4R4G4B4, 16, true, &src, 2, 1, &mut px, 4);
    let px = read_u16(&px);
    assert_eq!(u32::from(px[0]), pack(A4R4G4B4, 0x30, 0x20, 0x10, 0xff));
    assert_eq!(u32::from(px[1]), pack(A4R4G4B4, 0x70, 0x60, 0x50, 0xff));
}
