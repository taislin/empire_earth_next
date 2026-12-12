//! Publish a cached promotion image from the UI thread to the lobby renderer.
//! A missing or invalid image falls back to the same bundled banner as offline play.

use std::path::Path;
use std::sync::{Arc, Mutex};

use ee_won_lobby::lanview::Promotion;
use iced_core::image::Handle;

#[derive(Default)]
struct Banner {
    source: Option<Arc<Promotion>>,
    image: Option<Handle>,
}

static CURRENT: Mutex<Banner> = Mutex::new(Banner { source: None, image: None });

impl Banner {
    fn matches(&self, source: Option<&Arc<Promotion>>) -> bool {
        match (&self.source, source) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

fn decode(path: &Path, bytes: &[u8]) -> Option<Handle> {
    let image = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        super::skin::decode_png(path, bytes)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        super::skin::decode_jpg(path, bytes)
    } else {
        return None;
    };
    image.ok().map(|rgba| rgba.handle())
}

pub(super) fn update(source: Option<Arc<Promotion>>) {
    if CURRENT.lock().unwrap_or_else(|e| e.into_inner()).matches(source.as_ref()) {
        return;
    }
    // Release the frame's cache lock before doing any I/O. Cache failures too.
    let image = source.as_ref().and_then(|p| decode(&p.image, &std::fs::read(&p.image).ok()?));
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = Banner { source, image };
}

pub(super) fn image(default: &Handle) -> Handle {
    let banner = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    banner.image.as_ref().unwrap_or(default).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_download_can_replace_an_invalid_image_at_the_same_path() {
        let source = Arc::new(Promotion { image: "cache/banner".into(), link: String::new() });
        let current = Banner { source: Some(source.clone()), image: None };
        assert!(current.matches(Some(&source)));
        assert!(!current.matches(Some(&Arc::new((*source).clone()))));
        assert!(!current.matches(None));
        assert!(decode(&source.image, b"invalid").is_none());
        assert!(decode(&source.image, &[0xff, 0xd8]).is_none());
    }

    #[test]
    fn a_valid_cached_png_needs_no_filename_extension() {
        // A single RGB pixel.
        let bytes = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144,
            119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 224, 22, 83, 4, 0, 0, 114, 0, 67, 48, 201, 105,
            138, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];
        assert!(decode(Path::new("cache/banner"), &bytes).is_some());
    }

    #[test]
    fn offline_lobby_uses_the_skin_banner() {
        update(None);
        let fallback = Handle::from_rgba(1, 1, vec![0; 4]);
        assert_eq!(image(&fallback).id(), fallback.id());
    }
}
