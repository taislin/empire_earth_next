//! The WON lobby's primitives below its GUI (docs/progress/iced-phase3-plan.md P3-6 step 1): what the lobby's logic
//! uses that is not a window: the shared-object cells and handle tables, the texts' algorithms, the sounds, the
//! formatted texts, the logic's text value (`text::WonText`), the list orders and the game mark. ee_won_gui and ee_won_lobby build on it; it depends only on
//! ee_won_net.

pub mod game;
pub mod guistring;
pub mod handles;
pub mod items;
pub mod localize;
pub mod sound;
pub mod soundobj;
pub mod text;
