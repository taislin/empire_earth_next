//! `GESurface`'s image files (R4.3, fifteenth part): `Load`, `Save` and `GetImageFileAttributes` with every
//! per-format member of GESurface.cpp (the BMP writer, the JPEG and JPG2 readers and writers, the PNG reader), in the
//! original's statements. The rows are `ee_ge`'s (`surface_px.rs`), the PNG decoder this crate's (`png.rs`).
//!
//! `GESurface` stays the C++ abstract class the renderer implements (`DX7Surface`); its image members are one-line
//! forwarders. File operations go through `ee_base::fs::CppFile` (`SurfFile`), and surface queries go through
//! `SurfTarget` (`dx7::surfobj`). The C stream's own calls (`fseek`, `ftell`, `fread`, `fwrite`, `_getw`/`_putw`) are
//! made here, on the `FILE*` the file's `FOpen` opened.
//!
//! The JPEGs were libjpeg 6b's until libjpeg left the tree (2026-11-17): they are decoded by ee_base's `jpeg` (libjpeg
//! 6b's decode in Rust, read through the stream as libjpeg's stdio source read it) and written by the `jpeg-encoder`
//! crate at quality 80. Its bytes differ from libjpeg's; only this game reads them back. Where libjpeg's error manager
//! ended the process (a corrupt file, an empty image), the member now fails.

#![allow(clippy::unnecessary_cast)] // `c_ulong` is `u32` on Windows, `u64` on Linux and macOS

use std::ffi::{c_int, c_void, CStr};

use crate::ge::surface_px::{ee_ge_surf_png_store, ee_ge_surf_row_in, ee_ge_surf_row_out, EeGeSurfRow};

use ee_base::jpeg;
use ee_base::png::png_to_picture;

const K_ERROR_OK: i32 = 0;
const K_ERROR_FAILED: i32 = 9;
const K_FILE_ACCESS_READ: u32 = 1;
const K_FILE_ACCESS_WRITE: u32 = 2;
const K_FILE_ACCESS_READ_WRITE: u32 = 3;
const K_FILE_ACCESS_APPEND: u32 = 4;
const K_FILE_ORIGIN_BEGIN: u32 = 0;

/// `GEImageFileType`.
const K_IMAGE_FILE_BMP: u8 = 1;
const K_IMAGE_FILE_JPG: u8 = 2;
const K_IMAGE_FILE_JPG2: u8 = 3;
const K_IMAGE_FILE_PNG: u8 = 4;

const SEEK_SET: c_int = 0;
const EOF: c_int = -1;

/// The C runtime's stream calls on the file's `FILE*`.
/// cbindgen:ignore
mod crt {
    use std::ffi::{c_int, c_void};

    extern "C" {
        pub fn fseek(stream: *mut c_void, offset: i32, origin: c_int) -> c_int;
        pub fn ftell(stream: *mut c_void) -> i32;
        pub fn fread(buffer: *mut c_void, size: usize, count: usize, stream: *mut c_void) -> usize;
        pub fn fwrite(buffer: *const c_void, size: usize, count: usize, stream: *mut c_void) -> usize;
    }
}
use crt::{fread, fseek, ftell, fwrite};

/// `_getw`: a 4-byte int in the file's (little-endian) order; `EOF` on a short read.
///
/// # Safety
/// `stream` is an open C stream.
unsafe fn get_word(stream: *mut c_void) -> c_int {
    let mut word = [0u8; 4];
    // SAFETY: the caller's contract
    if unsafe { fread(word.as_mut_ptr().cast(), 4, 1, stream) } == 1 {
        i32::from_le_bytes(word)
    } else {
        EOF
    }
}

/// `_putw`.
///
/// # Safety
/// `stream` is an open C stream.
unsafe fn put_word(word: c_int, stream: *mut c_void) {
    let bytes = word.to_le_bytes();
    // SAFETY: the caller's contract
    unsafe { fwrite(bytes.as_ptr().cast(), 4, 1, stream) };
}

/// Surface queries and locking needed by image file load/save.
pub(crate) trait SurfTarget {
    fn format(&self) -> u32;
    fn pixel_depth(&self) -> u32;
    fn bytes_per_row(&self) -> u32;
    fn memory(&self) -> *mut u8;
    fn pixel_width(&self) -> u32;
    fn pixel_height(&self) -> u32;
    fn no_alpha(&self) -> bool;
    fn lock(&self) -> i32;
    fn unlock(&self) -> i32;
}

/// File operations needed by image file load/save/attributes (implemented over `ee_base::fs::CppFile`).
pub(crate) trait SurfFile {
    fn is_open(&self) -> bool;
    fn access(&self) -> u32;
    fn open(&mut self, access: u32) -> i32;
    fn close(&mut self) -> i32;
    fn fopen(&mut self, mode: &CStr) -> i32;
    fn stream(&self) -> *mut c_void;
    fn position(&self, out: &mut i32) -> i32;
    fn set_position(&mut self, offset: i32, origin: u32, extend: bool) -> i32;
    fn write(&mut self, data: &[u8]) -> i32;
    fn write_u16(&mut self, value: u16) -> i32;
    fn write_i32(&mut self, value: i32) -> i32;
    fn read(&mut self, out: &mut [u8], read: &mut u32) -> i32;
    fn length(&self, out: &mut u32) -> i32;
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
enum SurfQuery {
    Format,
    Depth,
    BytesPerRow,
    Memory,
    PixelWidth,
    PixelHeight,
    NoAlpha,
    Lock,
    Unlock,
}

/// The surface's calls, on its Rust object (`dx7::surfobj`: a `GESurface` is a reference-counted object over its
/// `EeDx7Surface`).
#[cfg(not(test))]
struct Dx7SurfTarget(*mut c_void);

#[cfg(not(test))]
impl Dx7SurfTarget {
    fn query(&self, op: SurfQuery) -> isize {
        use crate::dx7::surfobj::*;
        // SAFETY: `self.0` is a live `GESurface` validated by `surf_load`/`surf_save`.
        unsafe {
            let s = crate::ge::cppobj::counted::<EeDx7Surface>(self.0 as usize);
            let desc = || *ee_dx7sf_description(s);
            match op {
                SurfQuery::Format => desc().mPixelFormat as isize,
                SurfQuery::Depth => desc().mPixelDepth as isize,
                SurfQuery::BytesPerRow => ee_dx7sf_bytes_per_row(s) as isize,
                SurfQuery::Memory => ee_dx7sf_memory(s) as isize,
                SurfQuery::PixelWidth => desc().mWidth as isize,
                SurfQuery::PixelHeight => desc().mHeight as isize,
                SurfQuery::NoAlpha => desc().mNoAlpha as isize,
                SurfQuery::Lock => ee_dx7sf_lock(s) as isize,
                SurfQuery::Unlock => ee_dx7sf_unlock(s) as isize,
            }
        }
    }
}

#[cfg(not(test))]
impl SurfTarget for Dx7SurfTarget {
    fn format(&self) -> u32 {
        self.query(SurfQuery::Format) as u32
    }
    fn pixel_depth(&self) -> u32 {
        self.query(SurfQuery::Depth) as u32
    }
    fn bytes_per_row(&self) -> u32 {
        self.query(SurfQuery::BytesPerRow) as u32
    }
    fn memory(&self) -> *mut u8 {
        self.query(SurfQuery::Memory) as *mut u8
    }
    fn pixel_width(&self) -> u32 {
        self.query(SurfQuery::PixelWidth) as u32
    }
    fn pixel_height(&self) -> u32 {
        self.query(SurfQuery::PixelHeight) as u32
    }
    fn no_alpha(&self) -> bool {
        self.query(SurfQuery::NoAlpha) != 0
    }
    fn lock(&self) -> i32 {
        self.query(SurfQuery::Lock) as i32
    }
    fn unlock(&self) -> i32 {
        self.query(SurfQuery::Unlock) as i32
    }
}

#[cfg(not(test))]
impl SurfFile for ee_base::fs::CppFile {
    fn is_open(&self) -> bool {
        ee_base::fs::CppFile::is_open(self)
    }
    fn access(&self) -> u32 {
        self.as_file().as_spec().file_access
    }
    fn open(&mut self, access: u32) -> i32 {
        ee_base::fs::CppFile::open(self, access)
    }
    fn close(&mut self) -> i32 {
        ee_base::fs::CppFile::close(self)
    }
    fn fopen(&mut self, mode: &CStr) -> i32 {
        self.as_file_mut().fopen(mode)
    }
    fn stream(&self) -> *mut c_void {
        self.as_file().as_spec().stream
    }
    fn position(&self, out: &mut i32) -> i32 {
        ee_base::fs::CppFile::position(self, out)
    }
    fn set_position(&mut self, offset: i32, origin: u32, extend: bool) -> i32 {
        ee_base::fs::CppFile::set_position(self, offset, origin, extend)
    }
    fn write(&mut self, data: &[u8]) -> i32 {
        self.write_text(data).0
    }
    fn write_u16(&mut self, value: u16) -> i32 {
        self.as_file_mut().write_bytes(&value.to_ne_bytes()).0
    }
    fn write_i32(&mut self, value: i32) -> i32 {
        self.as_file_mut().write_bytes(&value.to_ne_bytes()).0
    }
    fn read(&mut self, out: &mut [u8], read: &mut u32) -> i32 {
        let (status, got) = self.as_file_mut().read_bytes(out);
        if let Some(g) = got {
            *read = g;
        }
        status
    }
    fn length(&self, out: &mut u32) -> i32 {
        ee_base::fs::CppFile::length(self, out)
    }
}

/// One image operation's surface and file.
struct Io<'a> {
    surface: Option<&'a dyn SurfTarget>,
    file: &'a mut dyn SurfFile,
}

impl<'a> Io<'a> {
    fn surf(&self) -> &dyn SurfTarget {
        self.surface.expect("surface target required for load/save")
    }
    fn format(&self) -> u32 {
        self.surf().format()
    }
    /// `GetPixelDepth() == 32 ? 32 : 16`.
    fn depth(&self) -> u32 {
        if self.surf().pixel_depth() == 32 {
            32
        } else {
            16
        }
    }
    fn bytes_per_row(&self) -> u32 {
        self.surf().bytes_per_row()
    }
    fn memory(&self) -> *mut u8 {
        self.surf().memory()
    }
    fn pixel_width(&self) -> u32 {
        self.surf().pixel_width()
    }
    fn pixel_height(&self) -> u32 {
        self.surf().pixel_height()
    }
    fn no_alpha(&self) -> bool {
        self.surf().no_alpha()
    }
    fn lock(&self) -> i32 {
        self.surf().lock()
    }
    fn unlock(&self) -> i32 {
        self.surf().unlock()
    }
    fn is_open(&self) -> bool {
        self.file.is_open()
    }
    fn access(&self) -> u32 {
        self.file.access()
    }
    fn open(&mut self, access: u32) -> i32 {
        self.file.open(access)
    }
    fn close(&mut self) -> i32 {
        self.file.close()
    }
    fn fopen(&mut self, mode: &CStr) -> i32 {
        self.file.fopen(mode)
    }
    fn stream(&self) -> *mut c_void {
        self.file.stream()
    }
    fn position(&self, out: &mut i32) -> i32 {
        self.file.position(out)
    }
    fn set_position(&mut self, position: i32, extend: bool) -> i32 {
        self.file.set_position(position, K_FILE_ORIGIN_BEGIN, extend)
    }
    fn write(&mut self, data: &[u8]) -> i32 {
        self.file.write(data)
    }
    /// The skip after each row: the row's pixels past the width (`(GetBytesPerRow() - GetPixelWidth() * bytes) /
    /// bytes`, its operands left to right).
    fn skip(&self, depth: u32) -> u32 {
        let bytes = depth / 8;
        let bytes_per_row = self.bytes_per_row();
        let width = self.pixel_width();
        bytes_per_row.wrapping_sub(width.wrapping_mul(bytes)) / bytes
    }
}

/// The BMP and JPEG rows' size: `width * 3 + width % 4` (the original's padding).
fn row_size(width: u32) -> u32 {
    width.wrapping_mul(3).wrapping_add(width % 4)
}

/// `SaveAsBMP`: a bottom-up 24-bit BMP (the file must be open for writing, or is opened and closed), the two
/// trailing bytes after the pixels.
fn save_bmp(io: &mut Io<'_>) -> i32 {
    let format = io.format();
    let width = io.pixel_width();
    let height = io.pixel_height();
    let was_open = io.is_open();
    let mut result = if was_open {
        if io.access() != K_FILE_ACCESS_WRITE {
            K_ERROR_FAILED
        } else {
            K_ERROR_OK
        }
    } else {
        io.open(K_FILE_ACCESS_WRITE)
    };
    if result == K_ERROR_OK {
        let size = row_size(width);
        let mut buffer = vec![0u8; size as usize];
        let mut header = Vec::with_capacity(14);
        header.extend_from_slice(&0x4d42u16.to_le_bytes());
        header.extend_from_slice(&size.wrapping_mul(height).wrapping_add(14 + 40 + 2).to_le_bytes());
        header.extend_from_slice(&[0, 0, 0, 0]);
        header.extend_from_slice(&54u32.to_le_bytes());
        result = io.write(&header);
        if result == K_ERROR_OK {
            let mut info = Vec::with_capacity(40);
            for v in [40u32, width, height] {
                info.extend_from_slice(&v.to_le_bytes());
            }
            info.extend_from_slice(&1u16.to_le_bytes());
            info.extend_from_slice(&24u16.to_le_bytes());
            for v in [0u32, 0, 2834, 2834, 0, 0] {
                info.extend_from_slice(&v.to_le_bytes());
            }
            result = io.write(&info);
            if result == K_ERROR_OK {
                result = io.lock();
                if result == K_ERROR_OK {
                    // bottom row first, each as blue, green, red
                    let bytes_per_row = io.bytes_per_row();
                    let depth = io.depth();
                    let pitch = bytes_per_row / (depth / 8) * (depth / 8);
                    let last = height.wrapping_sub(1).wrapping_mul(pitch) as usize;
                    let mut row = io.memory().wrapping_add(last);
                    let row_bytes = width as usize * (if depth == 32 { 4 } else { 2 });
                    for _ in 0..height {
                        // SAFETY: the locked surface holds `height` rows of `pitch` bytes
                        let src = unsafe { std::slice::from_raw_parts(row, row_bytes) };
                        ee_ge_surf_row_out(format, depth, src, width, EeGeSurfRow::Bgr, &mut buffer);
                        io.write(&buffer);
                        row = row.wrapping_sub(pitch as usize);
                    }
                    io.unlock();
                    result = io.file.write_u16(0);
                }
            }
        }
        drop(buffer);
        if !was_open {
            result = io.close();
        }
    }
    result
}

/// The readers' open: a file that was open has its position taken and is closed (the C stream reopens it).
fn close_at(io: &mut Io<'_>, position: &mut i32) -> bool {
    let was_open = io.is_open();
    if was_open && io.position(position) == K_ERROR_OK {
        io.close();
    }
    was_open
}

/// The C stream a JPEG is read from, as libjpeg's stdio source (jdatasrc.c) read it: 4 KB `fread`s, a skip read
/// through (past the end, the decoder's fake end of image follows), so the stream's position after a decode is where
/// libjpeg left it.
struct StreamInput(*mut c_void);

impl jpeg::Input for StreamInput {
    fn read_max(&mut self, out: &mut [u8]) -> (usize, i32) {
        // SAFETY: an open C stream; `out` holds out.len() bytes
        (unsafe { fread(out.as_mut_ptr().cast(), 1, out.len(), self.0) }, 0)
    }
    fn skip(&mut self, n: u32) -> i32 {
        let mut scratch = [0u8; 4096];
        let mut left = n as usize;
        while left > 0 {
            let (got, _) = self.read_max(&mut scratch[..left.min(4096)]);
            if got == 0 {
                break;
            }
            left -= got;
        }
        0
    }
}

/// A JPEG decoded from the stream's position into the locked surface from its first pixel: opaque colour, or
/// (`alpha`) the first sample of each pixel as the alpha of the pixel there. A grey JPEG's sample is all three
/// (libjpeg's rows of one sample were read three to a pixel). False when it does not decode or is larger than the
/// surface (libjpeg's error manager ended the process; libjpeg's rows ran past a smaller surface).
fn read_jpeg(io: &Io<'_>, format: u32, stream: *mut c_void, alpha: bool) -> bool {
    let Ok(p) = jpeg::decode(&mut StreamInput(stream)) else {
        return false;
    };
    let width = p.width as usize;
    if width == 0 || p.height == 0 || p.width as u32 > io.pixel_width() || p.height as u32 > io.pixel_height() {
        return false;
    }
    let mut row = vec![0u8; width * 3];
    let depth = io.depth();
    let skip = io.skip(depth);
    let mut pixel = io.memory();
    let px_size = if depth == 32 { 4 } else { 2 };
    for source in p.rows.chunks_exact(width * p.comps) {
        for (x, rgb) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            if p.comps < 3 {
                rgb.fill(source[x * p.comps]);
            } else {
                rgb.copy_from_slice(&source[x * p.comps..x * p.comps + 3]);
            }
        }
        // SAFETY: the locked surface holds the image's rows (checked above)
        let dst = unsafe { std::slice::from_raw_parts_mut(pixel, width * px_size) };
        let adv = ee_ge_surf_row_in(format, depth, &row, alpha, dst, skip);
        pixel = pixel.wrapping_add(adv);
    }
    true
}

/// `GetJPGFileAttributes`: the width, height and components times 8 of a JPEG (the file opened and closed); of a
/// JPG2 (`jpg2`), its colour JPEG's after the two-word header.
fn jpg_attributes(io: &mut Io<'_>, out: &mut [u32; 3], jpg2: bool) -> i32 {
    let result = io.fopen(c"rb");
    if result != K_ERROR_OK {
        return result;
    }
    let stream = io.stream();
    let mut ok = true;
    if !stream.is_null() {
        if jpg2 {
            // SAFETY: the file's open C stream
            unsafe { fseek(stream, 8, SEEK_SET) };
        }
        match jpeg::info(&mut StreamInput(stream)) {
            Ok((width, height, comps)) => *out = [width as u32, height as u32, (comps * 8) as u32],
            Err(_) => ok = false,
        }
    }
    let result = io.close();
    if ok {
        result
    } else {
        K_ERROR_FAILED
    }
}

/// After a read through the C stream: a file that was open is reopened for reading at `position`, else closed.
fn reopen_read(io: &mut Io<'_>, was_open: bool, position: i32) -> i32 {
    if !was_open {
        return io.close();
    }
    let mut result = io.close();
    if result == K_ERROR_OK {
        result = io.open(K_FILE_ACCESS_READ);
        if result == K_ERROR_OK {
            result = io.set_position(position, false);
        }
    }
    result
}

/// `LoadJPG`: a JPEG from the file's position (a file that was open is read from its position and reopened after the
/// image), opaque.
fn load_jpg(io: &mut Io<'_>) -> i32 {
    let format = io.format();
    let mut position: i32 = 0;
    let was_open = close_at(io, &mut position);
    let result = io.fopen(c"rb");
    if result != K_ERROR_OK {
        return result;
    }
    let stream = io.stream();
    let mut ok = true;
    if !stream.is_null() {
        // SAFETY: the file's open C stream
        unsafe { fseek(stream, position, SEEK_SET) };
        if io.lock() == K_ERROR_OK {
            ok = read_jpeg(io, format, stream, false);
            io.unlock();
        }
        if was_open {
            // SAFETY: as above
            position = unsafe { ftell(stream) };
        }
    }
    let result = reopen_read(io, was_open, position);
    if ok {
        result
    } else {
        K_ERROR_FAILED
    }
}

/// `LoadJPG2`: the colour JPEG, then the alpha JPEG at the offset of the two-word header, merged into the pixels'
/// alpha; a file that was open is reopened at the end offset.
fn load_jpg2(io: &mut Io<'_>) -> i32 {
    let format = io.format();
    let mut position: i32 = 0;
    let mut end: i32 = 0;
    let was_open = close_at(io, &mut position);
    let result = io.fopen(c"rb");
    if result != K_ERROR_OK {
        return result;
    }
    let stream = io.stream();
    let mut ok = true;
    if !stream.is_null() {
        // SAFETY: the file's open C stream
        let alpha_position = unsafe {
            fseek(stream, position, SEEK_SET);
            let alpha = get_word(stream);
            end = get_word(stream);
            alpha
        };
        if io.lock() == K_ERROR_OK {
            ok = read_jpeg(io, format, stream, false);
            if ok {
                // SAFETY: as above
                unsafe { fseek(stream, alpha_position, SEEK_SET) };
                ok = read_jpeg(io, format, stream, true);
            }
            io.unlock();
        }
    }
    let result = reopen_read(io, was_open, end);
    if ok {
        result
    } else {
        K_ERROR_FAILED
    }
}

/// The JPEG writers' open: a file that was open appended to (its position taken first), else created.
fn open_for_jpeg(io: &mut Io<'_>, position: &mut i32) -> (bool, i32) {
    let was_open = io.is_open();
    if !was_open {
        return (false, io.fopen(c"wb"));
    }
    let mut result = io.position(position);
    if result == K_ERROR_OK {
        result = io.close();
    }
    if result == K_ERROR_OK {
        result = io.fopen(c"ab");
    }
    (true, result)
}

/// One JPEG's pixels, three bytes each: the locked surface's rows (`kind`: colour, or the alpha in all three), or
/// black rows when the lock failed.
fn jpeg_pixels(io: &Io<'_>, format: u32, width: u32, height: u32, locked: bool, kind: EeGeSurfRow) -> Vec<u8> {
    let w3 = width as usize * 3;
    let mut data = vec![0u8; w3 * height as usize];
    if locked && w3 != 0 {
        let bytes_per_row = io.bytes_per_row();
        let depth = io.depth();
        let row_bytes = width as usize * (if depth == 32 { 4 } else { 2 });
        let mut buffer = vec![0u8; row_size(width) as usize];
        for (y, out) in data.chunks_exact_mut(w3).enumerate() {
            let offset = (y as u32).wrapping_mul(bytes_per_row / (depth / 8)).wrapping_mul(depth / 8);
            let row = io.memory().wrapping_add(offset as usize);
            // SAFETY: the locked surface holds the row
            let src = unsafe { std::slice::from_raw_parts(row, row_bytes) };
            ee_ge_surf_row_out(format, depth, src, width, kind, &mut buffer);
            out.copy_from_slice(&buffer[..w3]);
        }
    }
    data
}

/// The pixels as a quality-80 JPEG (the `jpeg-encoder` crate) written to the stream, of their first samples alone
/// (`grey`: the alpha, a greyscale JPEG where libjpeg wrote it three times as colour). False when they cannot be (an
/// empty image or a side over 65,535: libjpeg's error manager ended the process) or the write falls short.
fn write_jpeg(stream: *mut c_void, data: &[u8], width: u32, height: u32, grey: bool) -> bool {
    let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
        return false;
    };
    let (data, kind) = if grey {
        (data.iter().step_by(3).copied().collect(), jpeg_encoder::ColorType::Luma)
    } else {
        (data.to_vec(), jpeg_encoder::ColorType::Rgb)
    };
    let mut bytes: Vec<u8> = Vec::new();
    if jpeg_encoder::Encoder::new(&mut bytes, 80).encode(&data, w, h, kind).is_err() {
        return false;
    }
    // SAFETY: the file's open C stream; `bytes` holds bytes.len() bytes
    unsafe { fwrite(bytes.as_ptr().cast(), 1, bytes.len(), stream) == bytes.len() }
}

/// `SaveAsJPG`: a quality-80 JPEG, written at the position of a file that was open (reopened for appending after).
fn save_jpg(io: &mut Io<'_>) -> i32 {
    let format = io.format();
    let width = io.pixel_width();
    let height = io.pixel_height();
    let mut position: i32 = 0;
    let (was_open, result) = open_for_jpeg(io, &mut position);
    if result != K_ERROR_OK {
        return result;
    }
    let stream = io.stream();
    let mut ok = true;
    if !stream.is_null() {
        // SAFETY: the file's open C stream
        unsafe { fseek(stream, position, SEEK_SET) };
        let locked = io.lock() == K_ERROR_OK;
        let data = jpeg_pixels(io, format, width, height, locked, EeGeSurfRow::Rgb);
        if locked {
            io.unlock();
        }
        ok = write_jpeg(stream, &data, width, height, false);
    }
    let result = if !was_open || stream.is_null() {
        io.close()
    } else {
        // SAFETY: as above
        let position = unsafe { ftell(stream) };
        let mut result = io.close();
        if result == K_ERROR_OK {
            result = io.open(K_FILE_ACCESS_APPEND);
            if result == K_ERROR_OK {
                result = io.set_position(position, false);
            }
        }
        result
    };
    if ok {
        result
    } else {
        K_ERROR_FAILED
    }
}

/// `SaveAsJPG2`: placeholder offsets, the colour JPEG and the alpha JPEG (the surface locked over both), then the
/// two offsets patched in through the file reopened for reading and writing.
fn save_jpg2(io: &mut Io<'_>) -> i32 {
    let format = io.format();
    let width = io.pixel_width();
    let height = io.pixel_height();
    let mut position: i32 = 0;
    let mut alpha: i32 = 0;
    let mut end: i32 = 0;
    let (was_open, result) = open_for_jpeg(io, &mut position);
    if result != K_ERROR_OK {
        return result;
    }
    let stream = io.stream();
    let mut ok = true;
    if !stream.is_null() {
        // SAFETY: the file's open C stream
        unsafe {
            // `_putw` takes an int: the file holds 4-byte words on every data model
            put_word(alpha as c_int, stream);
            put_word(end as c_int, stream);
        }
        let locked = io.lock() == K_ERROR_OK;
        let colour = jpeg_pixels(io, format, width, height, locked, EeGeSurfRow::Rgb);
        let alphas = jpeg_pixels(io, format, width, height, locked, EeGeSurfRow::Alpha);
        if locked {
            io.unlock();
        }
        ok = write_jpeg(stream, &colour, width, height, false);
        // SAFETY: as above
        alpha = unsafe { ftell(stream) };
        ok = write_jpeg(stream, &alphas, width, height, true) && ok;
        // SAFETY: as above
        end = unsafe { ftell(stream) };
    }
    let mut result = io.close();
    if result == K_ERROR_OK {
        result = io.open(K_FILE_ACCESS_READ_WRITE);
        if result == K_ERROR_OK {
            result = io.set_position(position, false);
            if result == K_ERROR_OK {
                result = io.file.write_i32(alpha);
                if result == K_ERROR_OK {
                    result = io.file.write_i32(end);
                    if was_open && result == K_ERROR_OK {
                        result = io.set_position(end, false);
                    }
                }
            }
            if !was_open {
                result = io.close();
            }
        }
    }
    if ok {
        result
    } else {
        K_ERROR_FAILED
    }
}

/// A PNG file's bytes, read whole from its start (an open file must be open for reading and stays open; a closed one
/// is opened and closed again).
fn read_png_file(io: &mut Io<'_>, out: &mut Vec<u8>) -> i32 {
    let was_open = io.is_open();
    let mut result = if was_open {
        if io.access() != K_FILE_ACCESS_READ {
            K_ERROR_FAILED
        } else {
            io.set_position(0, true)
        }
    } else {
        io.open(K_FILE_ACCESS_READ)
    };
    if result != K_ERROR_OK {
        return result;
    }
    let mut length: u32 = 0;
    result = io.file.length(&mut length);
    if result == K_ERROR_OK {
        out.resize(length as usize, 0);
        let mut read: u32 = 0;
        if length != 0 {
            result = io.file.read(out, &mut read);
            if result == K_ERROR_OK && read != length {
                result = K_ERROR_FAILED;
            }
        }
    }
    if !was_open {
        let close = io.close();
        if result == K_ERROR_OK {
            result = close;
        }
    }
    result
}

/// A PNG file decoded (`png.rs`: B, G, R, A per pixel, top row first): the width, height, depth (32 with alpha, else
/// 24) and the pixels.
fn decode_png(io: &mut Io<'_>) -> Result<(u32, u32, u32, Vec<u8>), i32> {
    let mut data = Vec::new();
    let result = read_png_file(io, &mut data);
    if result != K_ERROR_OK {
        return Err(result);
    }
    match png_to_picture(&data) {
        Ok(p) => Ok((p.width as u32, p.height as u32, p.depth as u32, p.bgra)),
        Err(_) => Err(K_ERROR_FAILED),
    }
}

/// `LoadPNG`: the picture into the surface's top left corner (its alpha, or 0xff without one or when the surface has
/// no alpha), packed to the surface's format; a picture larger than the surface is refused.
fn load_png(io: &mut Io<'_>) -> i32 {
    let format = io.format();
    let no_alpha = io.no_alpha();
    let (width, height, _, pixels) = match decode_png(io) {
        Ok(p) => p,
        Err(result) => return result,
    };
    if width > io.pixel_width() || height > io.pixel_height() {
        return K_ERROR_FAILED;
    }
    let result = io.lock();
    if result != K_ERROR_OK {
        return result;
    }
    // the store's arguments right to left, as clang-cl's MSVC ABI evaluates them
    let bytes_per_row = io.bytes_per_row();
    let memory = io.memory();
    let depth = io.depth();
    let total = height as usize * bytes_per_row as usize;
    if total > 0 {
        // SAFETY: the locked surface holds `height` rows of `bytes_per_row` bytes
        let mem = unsafe { std::slice::from_raw_parts_mut(memory, total) };
        ee_ge_surf_png_store(format, depth, no_alpha, &pixels, width, height, mem, bytes_per_row);
    }
    io.unlock()
}

/// `GESurface::Load(file, type)`: BMP fails (never read), JPG, JPG2, PNG; any other type fails (TGA: no longer read,
/// D9).
pub(crate) fn load_surface(surface: &dyn SurfTarget, file: &mut dyn SurfFile, kind: u8) -> i32 {
    let mut io = Io { surface: Some(surface), file };
    match kind {
        K_IMAGE_FILE_JPG => load_jpg(&mut io),
        K_IMAGE_FILE_JPG2 => load_jpg2(&mut io),
        K_IMAGE_FILE_PNG => load_png(&mut io),
        _ => K_ERROR_FAILED,
    }
}

/// `GESurface::Save(file, type)`: BMP, JPG, JPG2; any other type fails.
pub(crate) fn save_surface(surface: &dyn SurfTarget, file: &mut dyn SurfFile, kind: u8) -> i32 {
    let mut io = Io { surface: Some(surface), file };
    match kind {
        K_IMAGE_FILE_BMP => save_bmp(&mut io),
        K_IMAGE_FILE_JPG => save_jpg(&mut io),
        K_IMAGE_FILE_JPG2 => save_jpg2(&mut io),
        _ => K_ERROR_FAILED,
    }
}

/// `GESurface::GetImageFileAttributes(file, type, ...)`: `out` the width, height and depth (written only as the
/// original wrote them). BMP fails, JPG, JPG2 (its colour image's size, after the header; 32 bits), PNG; any other
/// type fails.
pub(crate) fn image_file_attributes(file: &mut dyn SurfFile, kind: u8, out: &mut [u32; 3]) -> i32 {
    let mut io = Io { surface: None, file };
    match kind {
        K_IMAGE_FILE_JPG => jpg_attributes(&mut io, out, false),
        K_IMAGE_FILE_JPG2 => {
            let result = jpg_attributes(&mut io, out, true);
            out[2] = 32;
            result
        }
        K_IMAGE_FILE_PNG => match decode_png(&mut io) {
            Ok((width, height, depth, _)) => {
                *out = [width, height, depth];
                K_ERROR_OK
            }
            Err(result) => result,
        },
        _ => K_ERROR_FAILED,
    }
}

/// `surface->Load(*file, kind)` (`GESurface::Load`).
///
/// # Safety
/// `surface` is a live `GESurface`, `file` a live `FSFileSpec`.
#[cfg(not(test))]
pub unsafe fn surf_load(surface: *mut c_void, file: *mut c_void, kind: u8) -> i32 {
    load_surface(&Dx7SurfTarget(surface), &mut ee_base::fs::CppFile(file), kind)
}

/// `surface->Save(*file, kind)` (`GESurface::Save`).
///
/// # Safety
/// As [`surf_load`].
#[cfg(not(test))]
pub unsafe fn surf_save(surface: *mut c_void, file: *mut c_void, kind: u8) -> i32 {
    save_surface(&Dx7SurfTarget(surface), &mut ee_base::fs::CppFile(file), kind)
}

/// `GESurface::GetImageFileAttributes(*file, kind, width, height, depth)`.
///
/// # Safety
/// `file` is a live `FSFileSpec`; the outputs are writable.
#[cfg(not(test))]
pub unsafe fn surf_attributes(file: *mut c_void, kind: u8, width: *mut u32, height: *mut u32, depth: *mut u32) -> i32 {
    // SAFETY: the caller's contract (the outputs start as the caller's values, as the C++'s array did)
    let mut values = unsafe { [*width, *height, *depth] };
    let result = image_file_attributes(&mut ee_base::fs::CppFile(file), kind, &mut values);
    // SAFETY: as above
    unsafe { (*width, *height, *depth) = (values[0], values[1], values[2]) };
    result
}

#[cfg(test)]
#[path = "surface_file_tests.rs"]
mod tests;
