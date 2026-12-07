//! WONGUI's named integer constants used by the Rust GUI runtime.
#![allow(non_camel_case_types, clippy::enum_variant_names, clippy::upper_case_acronyms)]

/// a popup's flags (bits)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonGuiPopupFlags {
    PopupFlag_DontWantMouse = 0x4000,
    PopupFlag_StandardTip = 0x6247,
}

/// Cursor's standard cursors (the table GetStandardCursor reads)
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonGuiStandardCursor {
    StandardCursor_Arrow = 0,
    StandardCursor_Hand = 1,
    StandardCursor_IBeam = 2,
    StandardCursor_EastWest = 3,
    StandardCursor_NorthSouth = 4,
    StandardCursor_NorthSouthEastWest = 5,
    StandardCursor_Max = 6,
}

/// a font's style bits
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonGuiFontStyles {
    FontStyle_Underline = 4,
}
