//! WONLobby: the lobby's screens, logic and data model, and the Empire Earth lobby glue.

// `c_long`/`c_ulong` are `i32`/`u32` on Windows and `i64`/`u64` on Linux and macOS: a cast or `from` that one data
// model needs is to the same type on the other. The Windows gate keeps both lints; off Windows they would flag
// only those.
#![cfg_attr(not(windows), allow(clippy::unnecessary_cast, clippy::useless_conversion))]

mod account_data;
pub(crate) mod account_validation;
#[cfg(test)]
mod chat_golden;
pub(crate) mod chatobj;
pub(crate) mod dirread;
pub(crate) mod dlglogic;
pub mod eegame;
pub mod eeglue;
pub mod eeresource;
pub mod eesound;
pub(crate) mod eexfer;
pub(crate) mod flow;
pub(crate) mod gamelogic;
pub mod gameprv;
pub mod gluesplit;
pub(crate) mod hostops;
pub(crate) mod lan;
pub(crate) mod lanlogic;
pub(crate) mod lanobj;
pub(crate) mod lanown;
pub mod lanview;
mod lobby_data;
mod lobby_options;
pub(crate) mod lobbyconf;
pub(crate) mod lobbyhost;
pub(crate) mod lobbymap;
pub(crate) mod lobbyops;
pub mod lobbyprv;
pub(crate) mod lobbyqueue;
pub mod lobbyrun;
pub mod lobbystrings;
pub mod lobbytext;
pub(crate) mod logics;
pub(crate) mod model;
pub(crate) mod modelbuf;
pub mod modelobj;
pub(crate) mod netdisp;
pub(crate) mod netlogicops;
pub(crate) mod netops;
pub(crate) mod persist;
pub(crate) mod persistobj;
mod player_colors;
pub(crate) mod prefsobj;
/// The records C++ classes derive from or embed (include/rust/won_lobby/records.h, declaring no function).
pub mod records;
pub mod resource;
pub(crate) mod routelogic;
pub(crate) mod routing;
pub mod server_filter;
pub(crate) mod staging;
pub(crate) mod stagingobj;
pub mod statusstr;
mod text_handle;
pub mod wonnet;
// R6 WON round 34 (the dialog lane)
pub use ee_won_net::cfgval; // (ee_won_net's since R6 WON lobby and network round 46)
pub(crate) mod dlgsplit;
pub(crate) mod eesplit;
pub(crate) mod logicmgr;
// R6 WON lobby and network round 36 (the logic fork)
pub(crate) mod logicshell;

/// Bind the lobby runtime before the first network object is created.
/// Model dispatch needs the game marker even without component layouts.
pub fn init_runtime() {
    ee_won_net::rc::ee_won_rc_set_free(Some(text_handle::free));
    ee_won_core::game::set_game();
    ee_won_net::cfgobject::set_game_base();
}
