use super::*;
use std::mem::{offset_of, size_of};

const GOLDEN: &str = include_str!("golden_window.txt");

#[test]
fn plat_event_layout_matches_the_c_header() {
    let offset = |name: &str| -> usize {
        GOLDEN
            .lines()
            .filter_map(|l| l.strip_prefix("pl ").or_else(|| l.strip_prefix("ol ")))
            .find_map(|l| l.strip_prefix(name).map(|r| r.trim().parse().unwrap()))
            .unwrap_or_else(|| panic!("no {name}"))
    };
    assert_eq!(size_of::<PlatInputEvent>(), offset("sizeof_PlatInputEvent "));
    assert_eq!(offset_of!(PlatInputEvent, event_type), offset("mType "));
    assert_eq!(offset_of!(PlatInputEvent, time), offset("mTime "));
    assert_eq!(offset_of!(PlatInputEvent, window), offset("mWindow "));
    let data = offset_of!(PlatInputEvent, data);
    assert_eq!(data + offset_of!(PlatKeyData, scan_code), offset("mKey.mScanCode "));
    assert_eq!(data + offset_of!(PlatKeyData, virtual_key), offset("mKey.mVirtualKey "));
    assert_eq!(data + offset_of!(PlatKeyData, modifiers), offset("mKey.mModifiers "));
    assert_eq!(data + offset_of!(PlatKeyData, repeat), offset("mKey.mRepeat "));
    assert_eq!(data + offset_of!(PlatMouseData, x), offset("mMouse.mX "));
    assert_eq!(data + offset_of!(PlatMouseData, y), offset("mMouse.mY "));
    assert_eq!(data + offset_of!(PlatMouseData, delta_x), offset("mMouse.mDeltaX "));
    assert_eq!(data + offset_of!(PlatMouseData, delta_y), offset("mMouse.mDeltaY "));
    assert_eq!(data + offset_of!(PlatMouseData, button), offset("mMouse.mButton "));
    assert_eq!(data + offset_of!(PlatMouseData, clicks), offset("mMouse.mClicks "));
    assert_eq!(data + offset_of!(PlatMouseData, wheel), offset("mMouse.mWheel "));
    assert_eq!(data + offset_of!(PlatMouseData, modifiers), offset("mMouse.mModifiers "));
    assert_eq!(data + offset_of!(PlatTextData, text), offset("mText.mText "));
    assert_eq!(data + offset_of!(PlatTextData, cursor), offset("mText.mCursor "));
    assert_eq!(data + offset_of!(PlatTextData, length), offset("mText.mLength "));
    assert_eq!(data + offset_of!(PlatSizeData, width), offset("mSize.mWidth "));
    assert_eq!(data + offset_of!(PlatSizeData, height), offset("mSize.mHeight "));
}

#[test]
fn event_tags_match_the_game_and_lobby_protocol() {
    let tags = [
        PLAT_EVENT_NONE,
        PLAT_EVENT_QUIT,
        PLAT_EVENT_CLOSE,
        PLAT_EVENT_RESIZED,
        PLAT_EVENT_FOCUS_GAINED,
        PLAT_EVENT_FOCUS_LOST,
        PLAT_EVENT_MINIMIZED,
        PLAT_EVENT_RESTORED,
        PLAT_EVENT_EXPOSED,
        PLAT_EVENT_KEY_DOWN,
        PLAT_EVENT_KEY_UP,
        PLAT_EVENT_TEXT,
        PLAT_EVENT_TEXT_EDITING,
        PLAT_EVENT_MOUSE_MOVE,
        PLAT_EVENT_MOUSE_DOWN,
        PLAT_EVENT_MOUSE_UP,
        PLAT_EVENT_MOUSE_WHEEL,
        PLAT_EVENT_WAKE,
    ];
    for (expected, tag) in tags.into_iter().enumerate() {
        assert_eq!(tag, expected as u32);
    }
}

#[test]
fn empty_event_has_no_tag_time_or_window() {
    let event = PlatInputEvent::zeroed();
    assert_eq!(event.event_type, PLAT_EVENT_NONE);
    assert_eq!(event.time, 0);
    assert!(event.window.is_null());
}

#[test]
fn text_payload_includes_a_terminator_even_at_capacity() {
    for n in [0, 1, 62, 63, 64, 127] {
        let input = "a".repeat(n);
        let (payload, rest) = PlatTextData::take_prefix(&input);
        let end = n.min(63);
        assert_eq!(&payload.text[..end], &input.as_bytes()[..end]);
        assert!(payload.text[end..].iter().all(|&b| b == 0));
        assert_eq!((payload.cursor, payload.length), (0, 0));
        assert_eq!(rest, &input[end..]);
    }
}

#[test]
fn multibyte_text_round_trips_at_every_split_position() {
    for ch in ['é', '中', '🌍'] {
        for n in 59..=63 {
            let input = format!("{}{ch}{}", "x".repeat(n), "€".repeat(40));
            let mut remaining = input.as_str();
            let mut reconstructed = String::new();
            while !remaining.is_empty() {
                let (payload, rest) = PlatTextData::take_prefix(remaining);
                let end = payload.text.iter().position(|&b| b == 0).unwrap();
                assert!(end > 0);
                let chunk = std::str::from_utf8(&payload.text[..end]).unwrap();
                assert_eq!(chunk, &remaining[..remaining.floor_char_boundary(63)]);
                reconstructed.push_str(chunk);
                remaining = rest;
            }
            assert_eq!(reconstructed, input);
        }
    }
}

#[test]
fn payloads_preserve_native_words_and_clear_unused_space() {
    let key = PlatEventData::from(PlatKeyData { scan_code: 0x1122, virtual_key: 0x1234, modifiers: 3, repeat: -1 });
    assert_eq!(key.0[..4], [0x1122, 0x1234, 3, u32::MAX]);
    assert_eq!(key.key().repeat, -1);
    assert!(key.0[4..].iter().all(|&word| word == 0));
    let mouse = PlatEventData::from(PlatMouseData {
        x: -1,
        y: 3,
        delta_x: -10,
        delta_y: 20,
        button: 2,
        clicks: 4,
        wheel: -0.0,
        modifiers: 16,
    });
    assert_eq!(mouse.0[..8], [u32::MAX, 3, (-10i32) as u32, 20, 2, 4, 0x8000_0000, 16]);
    let position = mouse.mouse();
    assert_eq!((position.x, position.y, position.delta_x, position.delta_y), (-1, 3, -10, 20));
    assert_eq!(
        (position.button, position.clicks, position.wheel.to_bits(), position.modifiers),
        (2, 4, 0x8000_0000, 16)
    );
    assert!(mouse.text().text[32..].iter().all(|&byte| byte == 0));
    let size = PlatEventData::from(PlatSizeData { width: 800, height: 600 });
    assert_eq!((size.key().scan_code, size.key().virtual_key), (800, 600));
    assert!(size.0[2..].iter().all(|&word| word == 0));
}

#[test]
fn preedit_bytes_keep_their_offsets_and_the_event_log_prefix() {
    let text = std::array::from_fn(|i| i as u8);
    let payload = PlatEventData::from(PlatTextData { text, cursor: -1, length: 16 });
    assert_eq!(payload.key().scan_code, u32::from_ne_bytes([0, 1, 2, 3]));
    assert_eq!(payload.key().virtual_key, u32::from_ne_bytes([4, 5, 6, 7]));
    assert_eq!(payload.0[16..], [u32::MAX, 16]);
    let result = payload.text();
    assert_eq!(result.text, text);
    assert_eq!((result.cursor, result.length), (-1, 16));
}
