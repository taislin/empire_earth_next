//! Window events, key mappings, fonts and layout shared by the game and UI.
//! Native window handling lives in `plat_winit`. Text uses UTF-8 throughout.

pub mod blank_glyphs;
pub mod control;
pub mod event;
pub mod font;
pub mod keys;
pub mod label_fit;
pub mod layout;
pub mod rect;
pub mod scrollbar;
pub mod slider;
pub mod text_box;
pub mod ttf;
pub mod window;
pub mod wrap;
