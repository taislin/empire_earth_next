//! The platform's input events (`ee_base::plat_ui::event`'s `PLAT_EVENT_*`, SDL's underneath) as iced events.
//!
//! Positions are not taken from the platform: the cursor is the game's own pointer, which the frame passes to
//! [`crate::Overlay::frame`] in the game's pixels (so it is exactly where the pointer is drawn, and the fixture's
//! pointer commands move it too).

use iced_core::keyboard::{self, key, Key, Location, Modifiers};
use iced_core::{input_method, mouse, Event, SmolStr};

/// `PLAT_EVENT_KEY_DOWN`, `_UP`, `_TEXT`, `_TEXT_EDITING` (ee_base/src/plat_ui/event.rs).
pub const PLAT_EVENT_KEY_DOWN: u32 = 9;
pub const PLAT_EVENT_KEY_UP: u32 = 10;
pub const PLAT_EVENT_TEXT: u32 = 11;
pub const PLAT_EVENT_TEXT_EDITING: u32 = 12;

/// `PLAT_EVENT_FOCUS_GAINED`, `_LOST` (ee_base/src/plat_ui/event.rs).
pub const PLAT_EVENT_FOCUS_GAINED: u32 = 4;
pub const PLAT_EVENT_FOCUS_LOST: u32 = 5;

/// `PLAT_EVENT_MOUSE_DOWN`, `_UP`, `_WHEEL` (ee_base/src/plat_ui/event.rs).
pub const PLAT_EVENT_MOUSE_DOWN: u32 = 14;
pub const PLAT_EVENT_MOUSE_UP: u32 = 15;
pub const PLAT_EVENT_MOUSE_WHEEL: u32 = 16;

/// `PLAT_MOD_*` bits (ee_base/src/plat_ui/keys.rs).
pub const PLAT_MOD_SHIFT: u32 = 0x1;
pub const PLAT_MOD_CONTROL: u32 = 0x2;
pub const PLAT_MOD_ALT: u32 = 0x4;
pub const PLAT_MOD_GUI: u32 = 0x8;

/// The platform's mouse button (SDL's: 1 left, 2 middle, 3 right, 4 and 5 the side buttons).
fn button(platform: u32) -> mouse::Button {
    match platform {
        1 => mouse::Button::Left,
        2 => mouse::Button::Middle,
        3 => mouse::Button::Right,
        4 => mouse::Button::Back,
        5 => mouse::Button::Forward,
        other => mouse::Button::Other(other as u16),
    }
}

/// A platform mouse event (`event_type`, its button and wheel) as iced's; `None` for every other event.
pub fn mouse_event(event_type: u32, platform_button: u32, wheel: f32) -> Option<Event> {
    let event = match event_type {
        PLAT_EVENT_MOUSE_DOWN => mouse::Event::ButtonPressed(button(platform_button)),
        PLAT_EVENT_MOUSE_UP => mouse::Event::ButtonReleased(button(platform_button)),
        PLAT_EVENT_MOUSE_WHEEL => mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: wheel } },
        _ => return None,
    };
    Some(Event::Mouse(event))
}

/// Platform `PLAT_MOD_*` bits as iced [`Modifiers`].
pub fn modifiers(platform: u32) -> Modifiers {
    let mut out = Modifiers::empty();
    if platform & PLAT_MOD_SHIFT != 0 {
        out |= Modifiers::SHIFT;
    }
    if platform & PLAT_MOD_CONTROL != 0 {
        out |= Modifiers::CTRL;
    }
    if platform & PLAT_MOD_ALT != 0 {
        out |= Modifiers::ALT;
    }
    if platform & PLAT_MOD_GUI != 0 {
        out |= Modifiers::LOGO;
    }
    out
}

/// A Win32/PlatKeys virtual key code as an iced [`Key`].
fn virtual_key(vk: u32) -> Option<Key> {
    use key::Named;
    let named = match vk {
        0x08 => Named::Backspace,
        0x09 => Named::Tab,
        0x0D => Named::Enter,
        0x1B => Named::Escape,
        0x20 => Named::Space,
        0x21 => Named::PageUp,
        0x22 => Named::PageDown,
        0x23 => Named::End,
        0x24 => Named::Home,
        0x25 => Named::ArrowLeft,
        0x26 => Named::ArrowUp,
        0x27 => Named::ArrowRight,
        0x28 => Named::ArrowDown,
        0x2D => Named::Insert,
        0x2E => Named::Delete,
        0x70 => Named::F1,
        0x71 => Named::F2,
        0x72 => Named::F3,
        0x73 => Named::F4,
        0x74 => Named::F5,
        0x75 => Named::F6,
        0x76 => Named::F7,
        0x77 => Named::F8,
        0x78 => Named::F9,
        0x79 => Named::F10,
        0x7A => Named::F11,
        0x7B => Named::F12,
        0x30..=0x39 => return Some(Key::Character(SmolStr::from((vk as u8 as char).to_string()))),
        0x41..=0x5A => return Some(Key::Character(SmolStr::from((((vk as u8) + 32) as char).to_string()))),
        _ => return None,
    };
    Some(Key::Named(named))
}

/// Fields of a platform key event (`PlatKeyData` + `event_type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub event_type: u32,
    pub virtual_key: u32,
    pub modifiers: u32,
    pub repeat: bool,
}

/// Fields of a platform text / IME event (`PlatTextData` + `event_type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextInput<'a> {
    pub event_type: u32,
    pub bytes: &'a [u8],
    pub cursor: i32,
    pub length: i32,
}

/// A platform key event (`PLAT_EVENT_KEY_DOWN` / `_UP`) as iced's; `None` for other events or unmapped keys.
///
/// `text` is left `None` on `KeyPressed` because SDL delivers typed characters separately via [`PLAT_EVENT_TEXT`]
/// (converted by [`text_event`]).
pub fn key_event(input: KeyInput) -> Option<Event> {
    let key = virtual_key(input.virtual_key)?;
    let mods = modifiers(input.modifiers);
    let modified_key = match &key {
        Key::Character(c) if mods.shift() => Key::Character(SmolStr::from(c.to_uppercase())),
        other => other.clone(),
    };
    let physical_key = key::Physical::Unidentified(key::NativeCode::Unidentified);
    let event = match input.event_type {
        PLAT_EVENT_KEY_DOWN => keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            location: Location::Standard,
            modifiers: mods,
            text: None,
            repeat: input.repeat,
        },
        PLAT_EVENT_KEY_UP => keyboard::Event::KeyReleased {
            key,
            modified_key,
            physical_key,
            location: Location::Standard,
            modifiers: mods,
        },
        _ => return None,
    };
    Some(Event::Keyboard(event))
}

/// A platform text / IME event (`PLAT_EVENT_TEXT`, `PLAT_EVENT_TEXT_EDITING`) as an iced [`input_method::Event`].
/// `input.bytes` is a NUL-terminated UTF-8 buffer (as in `PlatTextData::text`).
pub fn text_event(input: TextInput<'_>) -> Option<Event> {
    let end = input.bytes.iter().position(|&b| b == 0).unwrap_or(input.bytes.len());
    let text = String::from_utf8_lossy(&input.bytes[..end]).into_owned();
    let event = match input.event_type {
        PLAT_EVENT_TEXT => {
            if text.is_empty() {
                return None;
            }
            input_method::Event::Commit(text)
        }
        PLAT_EVENT_TEXT_EDITING => {
            let range = if input.cursor >= 0 && input.length >= 0 {
                let start = (input.cursor as usize).min(text.len());
                let finish = start.saturating_add(input.length as usize).min(text.len());
                Some(start..finish)
            } else {
                None
            };
            input_method::Event::Preedit(text, range)
        }
        _ => return None,
    };
    Some(Event::InputMethod(event))
}

/// A platform window event as iced's: the window's keyboard focus gained or lost (a focused text input stops
/// blinking); `None` for every other event. A resize needs none: the screens are laid out at the frame's size.
pub fn window_event(event_type: u32) -> Option<Event> {
    match event_type {
        PLAT_EVENT_FOCUS_GAINED => Some(Event::Window(iced_core::window::Event::Focused)),
        PLAT_EVENT_FOCUS_LOST => Some(Event::Window(iced_core::window::Event::Unfocused)),
        _ => None,
    }
}

/// Whether `event` is a press of Ctrl+V (the paste: the platform's clipboard is read for it).
pub fn is_paste(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Character(c), modifiers, .. })
            if c.as_str() == "v" && modifiers.command()
    )
}

/// Whether `event` is the Escape key (pressed or released).
pub fn is_escape(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(
            keyboard::Event::KeyPressed { key: Key::Named(key::Named::Escape), .. }
                | keyboard::Event::KeyReleased { key: Key::Named(key::Named::Escape), .. }
        )
    )
}

/// A left click at `position` (the fixture's `iclick`): the cursor moves there, presses and releases.
pub fn click_at(position: iced_core::Point) -> [Event; 3] {
    [
        Event::Mouse(mouse::Event::CursorMoved { position }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use key::Named;

    #[test]
    fn buttons_and_the_wheel_convert() {
        assert_eq!(mouse_event(14, 1, 0.0), Some(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))));
        assert_eq!(mouse_event(15, 3, 0.0), Some(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right))));
        assert_eq!(
            mouse_event(16, 0, -1.0),
            Some(Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 } }))
        );
        assert_eq!(mouse_event(13, 0, 0.0), None);
    }

    #[test]
    fn named_keys_and_arrows_convert() {
        let cases = [
            (0x0D, Named::Enter),
            (0x1B, Named::Escape),
            (0x09, Named::Tab),
            (0x08, Named::Backspace),
            (0x2E, Named::Delete),
            (0x25, Named::ArrowLeft),
            (0x26, Named::ArrowUp),
            (0x27, Named::ArrowRight),
            (0x28, Named::ArrowDown),
            (0x24, Named::Home),
            (0x23, Named::End),
        ];
        for (vk, expected) in cases {
            let down =
                key_event(KeyInput { event_type: PLAT_EVENT_KEY_DOWN, virtual_key: vk, modifiers: 0, repeat: false });
            assert!(
                matches!(
                    down,
                    Some(Event::Keyboard(keyboard::Event::KeyPressed {
                        key: Key::Named(n),
                        repeat: false,
                        text: None,
                        ..
                    })) if n == expected
                ),
                "vk 0x{vk:02x} -> {down:?}"
            );
            let up =
                key_event(KeyInput { event_type: PLAT_EVENT_KEY_UP, virtual_key: vk, modifiers: 0, repeat: false });
            assert!(
                matches!(up, Some(Event::Keyboard(keyboard::Event::KeyReleased { key: Key::Named(n), .. })) if n == expected),
                "up vk 0x{vk:02x} -> {up:?}"
            );
        }
        assert_eq!(
            key_event(KeyInput { event_type: PLAT_EVENT_MOUSE_DOWN, virtual_key: 0x0D, modifiers: 0, repeat: false }),
            None
        );
        assert_eq!(
            key_event(KeyInput { event_type: PLAT_EVENT_KEY_DOWN, virtual_key: 0, modifiers: 0, repeat: false }),
            None
        );
    }

    #[test]
    fn modifiers_and_letters_convert() {
        assert_eq!(
            modifiers(PLAT_MOD_SHIFT | PLAT_MOD_CONTROL | PLAT_MOD_ALT | PLAT_MOD_GUI),
            Modifiers::SHIFT | Modifiers::CTRL | Modifiers::ALT | Modifiers::LOGO
        );
        let ev = key_event(KeyInput {
            event_type: PLAT_EVENT_KEY_DOWN,
            virtual_key: 0x41,
            modifiers: PLAT_MOD_SHIFT,
            repeat: true,
        });
        assert!(matches!(
            ev,
            Some(Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Character(ref k),
                modified_key: Key::Character(ref mk),
                modifiers: m,
                repeat: true,
                ..
            })) if k == "a" && mk == "A" && m == Modifiers::SHIFT
        ));
    }

    #[test]
    fn focus_events_convert_and_others_do_not() {
        assert_eq!(window_event(PLAT_EVENT_FOCUS_GAINED), Some(Event::Window(iced_core::window::Event::Focused)));
        assert_eq!(window_event(PLAT_EVENT_FOCUS_LOST), Some(Event::Window(iced_core::window::Event::Unfocused)));
        assert_eq!(window_event(3), None, "a resize: the frame's size lays the screens out");
        assert_eq!(window_event(PLAT_EVENT_KEY_DOWN), None);
    }

    #[test]
    fn paste_and_escape_are_recognized() {
        let press = |vk, modifiers| {
            key_event(KeyInput { event_type: PLAT_EVENT_KEY_DOWN, virtual_key: vk, modifiers, repeat: false }).unwrap()
        };
        // the platform's command key: Ctrl, Cmd on macOS
        let command = if cfg!(target_os = "macos") { PLAT_MOD_GUI } else { PLAT_MOD_CONTROL };
        assert!(is_paste(&press(0x56, command)));
        assert!(!is_paste(&press(0x56, 0)), "a plain v is typed");
        assert!(!is_paste(&press(0x43, command)));
        assert!(is_escape(&press(0x1B, 0)));
        assert!(is_escape(
            &key_event(KeyInput { event_type: PLAT_EVENT_KEY_UP, virtual_key: 0x1B, modifiers: 0, repeat: false })
                .unwrap()
        ));
        assert!(!is_escape(&press(0x0D, 0)));
    }

    #[test]
    fn text_and_preedit_convert() {
        let mut buf = [0u8; 64];
        buf[..5].copy_from_slice(b"Hello");
        assert_eq!(
            text_event(TextInput { event_type: PLAT_EVENT_TEXT, bytes: &buf, cursor: 0, length: 0 }),
            Some(Event::InputMethod(input_method::Event::Commit("Hello".into())))
        );
        assert_eq!(text_event(TextInput { event_type: PLAT_EVENT_TEXT, bytes: &[0; 4], cursor: 0, length: 0 }), None);
        assert_eq!(
            text_event(TextInput { event_type: PLAT_EVENT_TEXT_EDITING, bytes: &buf, cursor: 1, length: 3 }),
            Some(Event::InputMethod(input_method::Event::Preedit("Hello".into(), Some(1..4))))
        );
        assert_eq!(text_event(TextInput { event_type: PLAT_EVENT_KEY_DOWN, bytes: &buf, cursor: 0, length: 0 }), None);
    }
}
