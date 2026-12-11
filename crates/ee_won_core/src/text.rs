//! The lobby logic's text value (P3-6b): what the original kept as a `GUIString` (a counted pointer to a
//! `GUIStringData`, ee_won_gui's guistrobj.rs) the logic now keeps as a [`WonText`], an immutable run of `wchar_t`
//! units shared by its clones. The GUI makes a `GUIString` of one where it hands a text to a window (ee_won_lobby
//! lobbytext.rs); the model, the transfers and the persistent lists hold values.
//!
//! The units are the game's `wchar_t` values as guistring.rs reads them (UTF-16 units with a 2-byte `wchar_t`, code
//! points with a 4-byte one), so the algorithms there apply to [`WonText::units`] unchanged.

use std::fmt;
use std::sync::Arc;

use ee_won_net::chat::CrtChat;

use crate::guistring;

/// A lobby text: `wchar_t` units, shared by clones (the original's `GUIString` copy shared its data the same way).
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct WonText(Arc<[u32]>);

impl WonText {
    /// The empty text (`gEmptyString`).
    pub fn empty() -> Self {
        Self::default()
    }

    /// A text of `wchar_t` units.
    pub fn from_units(units: &[u32]) -> Self {
        WonText(units.into())
    }

    /// A text of UTF-16 units off the wire (`ReadWString`), in the game's `wchar_t` form.
    pub fn from_utf16(units: &[u16]) -> Self {
        if guistring::WCHAR == 2 {
            return WonText(units.iter().map(|&u| u32::from(u)).collect());
        }
        WonText(ee_won_net::text::utf32_from_utf16(units).into())
    }

    /// A text of the game's narrow text (UTF-8, `GUIString(const char*)`).
    pub fn from_narrow(bytes: &[u8]) -> Self {
        WonText(guistring::widen(bytes, guistring::WCHAR as u32).into())
    }

    /// The units.
    pub fn units(&self) -> &[u32] {
        &self.0
    }

    /// The length in units.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The game's narrow text (UTF-8, `GetString`).
    pub fn narrow(&self) -> Vec<u8> {
        guistring::narrow(&self.0, guistring::WCHAR as u32)
    }

    /// `CompareNoCase`: the C runtime's case map, as the original compared.
    pub fn compare_no_case(&self, other: &WonText) -> i32 {
        guistring::compare_no_case(&self.0, &other.0, &CrtChat)
    }
}

impl From<&str> for WonText {
    fn from(s: &str) -> Self {
        Self::from_narrow(s.as_bytes())
    }
}

impl fmt::Display for WonText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf8_lossy(&self.narrow()))
    }
}

impl fmt::Debug for WonText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_conversions() {
        let t = WonText::from("Bob");
        assert_eq!(t.units(), &[66, 111, 98]);
        assert_eq!(t.len(), 3);
        assert!(!t.is_empty());
        assert!(WonText::empty().is_empty());
        assert_eq!(t, WonText::from_units(&[66, 111, 98]));
        assert_eq!(t, WonText::from_utf16(&[66, 111, 98]));
        assert_eq!(t.narrow(), b"Bob");
        assert_eq!(t.to_string(), "Bob");
        assert_eq!(t.compare_no_case(&WonText::from("BOB")), 0);
        assert!(t.compare_no_case(&WonText::from("Bobby")) < 0);
        let shared = t.clone();
        assert_eq!(shared.units().as_ptr(), t.units().as_ptr());
    }

    #[test]
    fn utf16_beyond_the_bmp() {
        let t = WonText::from_utf16(&[0xd83d, 0xde00]);
        if guistring::WCHAR == 2 {
            assert_eq!(t.units(), &[0xd83d, 0xde00]);
        } else {
            assert_eq!(t.units(), &[0x1f600]);
        }
        assert_eq!(t.to_string(), "\u{1f600}");
    }
}
