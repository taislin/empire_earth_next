//! The test switch that draws no text: `EE_TEST_BLANK_GLYPHS=1` gives every built-in face empty outlines, so the
//! toolkit (`font.rs`) and iced (cosmic-text) lay text out exactly as before (the advances, metrics and line breaks
//! are untouched) but draw no glyph. `tools/iced_compare.py --text-mask` runs each side once with it to find the
//! pixels that are text (a capture with text against one without) and to compare the screens with all text gone.

use std::sync::OnceLock;

/// The switch's environment variable (any value but empty or `0` turns it on).
pub const ENV: &str = "EE_TEST_BLANK_GLYPHS";

fn be16(d: &[u8], at: usize) -> Option<usize> {
    d.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
}

fn be32(d: &[u8], at: usize) -> Option<usize> {
    d.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// A copy of the TrueType face `data` whose glyphs are all empty: every `loca` offset is zero, so each glyph's range in
/// `glyf` is empty (no outline, no bitmap); the other tables (cmap, hmtx, hhea, OS/2) stay. `None` when `data` is not
/// a TrueType face with a `loca` table.
pub fn blank_outlines(data: &[u8]) -> Option<Vec<u8>> {
    let tables = be16(data, 4)?;
    let mut loca = None;
    for i in 0..tables {
        let rec = 12 + 16 * i;
        let tag = data.get(rec..rec + 4)?;
        if tag == b"loca" {
            loca = Some((rec, be32(data, rec + 8)?, be32(data, rec + 12)?));
        }
    }
    let (rec, offset, length) = loca?;
    if length == 0 {
        return None;
    }
    let mut out = data.to_vec();
    out.get_mut(offset..offset.checked_add(length)?)?.fill(0);
    // Keep the table directory checksum consistent with the all-zero `loca` table.
    out.get_mut(rec + 4..rec + 8)?.fill(0);
    Some(out)
}

/// Whether the switch is on (read once).
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os(ENV).is_some_and(|v| !v.is_empty() && v != "0"))
}

/// `faces` as the game should use them: themselves, or with the switch on their blank copies (made once for the
/// program's life: the font registry and iced keep `'static` bytes).
pub fn faces<const N: usize>(
    faces: [&'static [u8]; N],
    cache: &'static OnceLock<[&'static [u8]; N]>,
) -> [&'static [u8]; N] {
    if !enabled() {
        return faces;
    }
    *cache.get_or_init(|| {
        faces.map(|face| match blank_outlines(face) {
            Some(blank) => &*Box::leak(blank.into_boxed_slice()),
            None => face,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plat_ui::ttf;

    #[test]
    fn blank_copy_has_no_outline_but_the_same_metrics() {
        let face = crate::plat_ui::font::builtin_sans()[0];
        let blank = blank_outlines(face).expect("a TrueType face");
        assert_eq!(blank.len(), face.len());
        let (a, b) = (ttf::init_font(face).unwrap(), ttf::init_font(&blank).unwrap());
        let g = a.find_glyph_index('A' as i32);
        assert!(g > 0);
        assert_eq!(b.find_glyph_index('A' as i32), g);
        assert!(a.glyph_box(g).is_some());
        assert_eq!(b.glyph_box(g), None);
        assert_eq!(b.glyph_bitmap_box(g, 1.0, 1.0), (0, 0, 0, 0));
        assert_eq!(a.glyph_hmetrics(g), b.glyph_hmetrics(g));
        assert_eq!(a.vmetrics(), b.vmetrics());
    }

    #[test]
    fn not_a_face_is_none() {
        assert_eq!(blank_outlines(b""), None);
        assert_eq!(blank_outlines(&[0, 1, 0, 0, 0, 0]), None);
        let face = crate::plat_ui::font::builtin_sans()[0];
        assert_eq!(blank_outlines(&face[..64]), None);
    }

    #[test]
    fn all_builtin_ui_faces_blank_cleanly_with_zeroed_loca_checksum() {
        let all_faces = crate::plat_ui::font::builtin_sans().into_iter().chain(crate::plat_ui::font::builtin_serif());
        for face in all_faces {
            let blank = blank_outlines(face).expect("built-in face has loca table");
            assert_eq!(blank.len(), face.len());
            let tables = be16(&blank, 4).unwrap();
            let loca_checksum = (0..tables)
                .find_map(|i| {
                    let rec = 12 + 16 * i;
                    (blank.get(rec..rec + 4) == Some(b"loca")).then(|| be32(&blank, rec + 4).unwrap())
                })
                .expect("loca table record present");
            assert_eq!(loca_checksum, 0, "loca checksum must match all-zero table");
            let (orig, cleared) = (ttf::init_font(face).unwrap(), ttf::init_font(&blank).unwrap());
            for ch in ['A', 'g', '0', 'M'] {
                let gid = orig.find_glyph_index(ch as i32);
                assert!(gid > 0);
                assert_eq!(cleared.find_glyph_index(ch as i32), gid);
                assert_eq!(cleared.glyph_box(gid), None);
                assert_eq!(cleared.glyph_bitmap_box(gid, 1.0, 1.0), (0, 0, 0, 0));
                assert_eq!(orig.glyph_hmetrics(gid), cleared.glyph_hmetrics(gid));
            }
            assert_eq!(orig.vmetrics(), cleared.vmetrics());
        }
    }
}
