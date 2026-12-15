//! Option strings and game-variant validation share the game's typed save stream.
use ee_sim::units::save_prim::SaveIo;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    Slot(u32),
    Option(u32),
}
pub trait SaveHost: SaveIo {
    fn load_text(&mut self, text: Text) -> i32;
    fn save_text(&mut self, text: Text) -> i32;
    fn variant_known(&mut self, variant: u32) -> bool;
}
