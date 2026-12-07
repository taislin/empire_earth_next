//! The window's font cache as Rust (R6 WONGUI B round 2): `Window::GetFont`'s `std::map<FontDescriptor,
//! SmartPtr<Font>>`, keyed as `FontDescriptor::operator<` orders (the size, then the style, then the face compared
//! without case, `StringCompareNoCase`). A descriptor met once keeps its entry; an entry whose platform font was
//! NULL is filled at the next lookup, as the original's `insert(..., NULL)` then assignment did.
//!
//! The fonts are C++ objects: the map keeps their pointers, the C++ holding one reference for each (`Window`'s
//! `GetFont` adds it when it stores one, `~Window` releases what `ee_won_fontmap_pop` hands back, in key order).

use std::cmp::Ordering;
use std::sync::{Arc, Mutex};

use ee_won_net::strcase::compare_no_case;

struct Entry {
    face: Vec<u8>,
    style: i32,
    size: i32,
    font: usize,
}

/// `FontDescriptor::operator<` as an ordering (equal: neither is less).
fn order(face: &[u8], style: i32, size: i32, e: &Entry) -> Ordering {
    size.cmp(&e.size).then(style.cmp(&e.style)).then(compare_no_case(face, &e.face).cmp(&0))
}

/// The window's fonts.
#[derive(Default)]
pub struct EeWonFontMap {
    entries: Vec<Entry>,
}

/// Shared reference to a window's font map (`Arc<Mutex<EeWonFontMap>>`).
#[derive(Clone, Default)]
pub struct FontMapRef(Arc<Mutex<EeWonFontMap>>);

impl FontMapRef {
    /// A new, empty font map.
    pub fn new() -> Self {
        Self::default()
    }

    /// `GetFont`'s lookup of the descriptor (`face`): its font, or 0 (the entry is made).
    pub fn lookup(&self, face: &[u8], style: i32, size: i32) -> usize {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).lookup(face, style, size)
    }

    /// Stores the descriptor's font; returns the one it replaces (for the caller to release).
    pub fn store(&self, face: &[u8], style: i32, size: i32, font: usize) -> usize {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).store(face, style, size, font)
    }

    /// Removes the first entry: its font (0 for NULL), or -1 when the map is empty.
    pub fn pop(&self) -> isize {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).pop()
    }

    /// Window::FontMap's destructor: every font popped in the map's order and each one not NULL given back through
    /// `release` (none: `Release()`, the game's fonts).
    pub fn release_all(&self, release: Option<fn(isize)>) {
        loop {
            let font = self.pop();
            if font < 0 {
                break;
            }
            match (font, release) {
                (0, _) => {}
                (_, Some(r)) => r(font),
                // SAFETY: the map's reference to a live RefCount
                (_, None) => unsafe { ee_won_net::rc::release(font as *mut std::ffi::c_void) },
            }
        }
    }
}

impl EeWonFontMap {
    fn find(&self, face: &[u8], style: i32, size: i32) -> Result<usize, usize> {
        self.entries.binary_search_by(|e| order(face, style, size, e).reverse())
    }

    /// The font of the descriptor (0 when none is stored); the entry is made when it is new.
    pub fn lookup(&mut self, face: &[u8], style: i32, size: i32) -> usize {
        match self.find(face, style, size) {
            Ok(i) => self.entries[i].font,
            Err(i) => {
                self.entries.insert(i, Entry { face: face.to_vec(), style, size, font: 0 });
                0
            }
        }
    }

    /// Stores the font of the descriptor (made by a lookup); the previous one, which the C++ releases.
    pub fn store(&mut self, face: &[u8], style: i32, size: i32, font: usize) -> usize {
        let i = match self.find(face, style, size) {
            Ok(i) => i,
            Err(i) => {
                self.entries.insert(i, Entry { face: face.to_vec(), style, size, font: 0 });
                i
            }
        };
        std::mem::replace(&mut self.entries[i].font, font)
    }

    /// The first entry's font, removed (0 for a NULL font; -1 when the map is empty).
    pub fn pop(&mut self) -> isize {
        if self.entries.is_empty() {
            return -1;
        }
        self.entries.remove(0).font as isize
    }
}

/// `FontDescriptor::operator==`: the same size, the same style and the same face without case (`operator!=` is its
/// negation; `operator<` is the map's `order`).
#[cfg(test)]
pub(crate) fn font_desc_same(a: &[u8], style_a: i32, size_a: i32, b: &[u8], style_b: i32, size_b: i32) -> bool {
    size_a == size_b && style_a == style_b && compare_no_case(a, b) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Font.cpp's `operator==` at 71c097464: `if(mSize!=other.mSize) return false; if(mStyle!=other.mStyle) return
    /// false; return StringCompareNoCase(mFace,other.mFace)==0;`
    #[test]
    fn descriptors_are_the_same_by_size_style_and_face_without_case() {
        assert!(font_desc_same(b"Arial", 1, 12, b"ARIAL", 1, 12));
        assert!(!font_desc_same(b"Arial", 1, 12, b"Arial", 1, 11));
        assert!(!font_desc_same(b"Arial", 1, 12, b"Arial", 0, 12));
        assert!(!font_desc_same(b"Arial", 1, 12, b"Arial2", 1, 12));
        assert!(font_desc_same(b"", 0, 0, b"", 0, 0));
        assert!(font_desc_same(b"", 3, 4, b"", 3, 4));
        // equal exactly when neither is less in the map's order
        let faces: [&[u8]; 4] = [b"a", b"A", b"b", b""];
        for fa in faces {
            for fb in faces {
                for (sa, za, sb, zb) in [(0, 9, 0, 9), (0, 9, 1, 9), (1, 9, 1, 10)] {
                    let e = Entry { face: fb.to_vec(), style: sb, size: zb, font: 0 };
                    assert_eq!(font_desc_same(fa, sa, za, fb, sb, zb), order(fa, sa, za, &e) == Ordering::Equal);
                }
            }
        }
    }

    thread_local! { static RELEASED: std::cell::RefCell<Vec<isize>> = const { std::cell::RefCell::new(Vec::new()) }; }
    fn release(f: isize) {
        RELEASED.with(|r| r.borrow_mut().push(f));
    }

    /// Window::FontMap's destructor: each font in the map's order given back, an entry left NULL skipped.
    #[test]
    fn freeing_releases_every_font_once() {
        let m = FontMapRef::new();
        for (f, st, v) in [(&b"b"[..], 0, 0x10), (b"a", 0, 0x20), (b"c", 1, 0)] {
            m.lookup(f, st, 10);
            m.store(f, st, 10, v);
        }
        m.release_all(Some(release));
        RELEASED.with(|r| assert_eq!(*r.borrow(), [0x20, 0x10]));
    }

    #[test]
    fn a_descriptor_is_found_without_case_and_kept_once() {
        let mut m = EeWonFontMap::default();
        assert_eq!(m.lookup(b"Arial", 0, 12), 0);
        assert_eq!(m.store(b"Arial", 0, 12, 0x100), 0);
        assert_eq!(m.lookup(b"ARIAL", 0, 12), 0x100);
        assert_eq!(m.lookup(b"arial", 1, 12), 0);
        assert_eq!(m.lookup(b"arial", 0, 11), 0);
        assert_eq!(m.entries.len(), 3);
        // a NULL platform font leaves the entry to fill at the next lookup
        assert_eq!(m.store(b"arial", 1, 12, 0x200), 0);
        assert_eq!(m.lookup(b"Arial", 1, 12), 0x200);
        assert_eq!(m.entries.len(), 3);
    }

    #[test]
    fn the_entries_are_in_the_descriptors_order() {
        let mut m = EeWonFontMap::default();
        for (f, st, sz, v) in
            [(&b"b"[..], 0, 10, 1), (b"A", 0, 10, 2), (b"a", 1, 9, 3), (b"c", 0, 9, 4), (b"B", 2, 10, 5)]
        {
            m.lookup(f, st, sz);
            m.store(f, st, sz, v);
        }
        // size 9: style 0 "c", style 1 "a"; size 10: style 0 "A", "b", style 2 "B"
        let all: Vec<isize> = std::iter::from_fn(|| Some(m.pop()).filter(|&v| v >= 0)).collect();
        assert_eq!(all, vec![4, 3, 2, 1, 5]);
        assert_eq!(m.pop(), -1);
    }

    #[test]
    fn the_ref_round_trip() {
        let m = FontMapRef::new();
        assert_eq!(m.lookup(b"x", 0, 8), 0);
        assert_eq!(m.store(b"X", 0, 8, 7), 0);
        assert_eq!(m.lookup(b"", 0, 8), 0);
        assert_eq!(m.pop(), 0);
        assert_eq!(m.pop(), 7);
        assert_eq!(m.pop(), -1);
    }
}
