//! WONLobby: the lobby's screens, logic and data model, and the Empire Earth lobby glue.

// `c_long`/`c_ulong` are `i32`/`u32` on Windows and `i64`/`u64` on Linux and macOS: a cast or `from` that one data
// model needs is to the same type on the other. The Windows gate keeps both lints; off Windows they would flag
// only those.
#![cfg_attr(not(windows), allow(clippy::unnecessary_cast, clippy::useless_conversion))]

#[cfg(test)]
mod chat_golden;
pub(crate) mod chatctl;
pub(crate) mod chatlink;
pub(crate) mod chatobj;
mod ctlgame;
pub(crate) mod dialogs;
pub(crate) mod dirread;
pub(crate) mod dlglogic;
pub(crate) mod eecolor;
pub mod eegame;
pub mod eeglue;
pub mod eeresource;
pub mod eesound;
pub(crate) mod eexfer;
pub mod evmap;
pub(crate) mod flow;
pub(crate) mod gamelogic;
pub mod gameprv;
pub mod gluesplit;
pub(crate) mod hostops;
pub(crate) mod imgtext;
pub(crate) mod lan;
pub(crate) mod lanlogic;
pub(crate) mod lanobj;
pub(crate) mod lanown;
pub mod lanview;
pub mod lobbyalloc;
pub(crate) mod lobbycfgrd;
pub(crate) mod lobbyconf;
pub(crate) mod lobbyctl;
pub(crate) mod lobbydlg;
pub(crate) mod lobbyevt;
pub(crate) mod lobbyhost;
pub(crate) mod lobbymap;
pub(crate) mod lobbyops;
pub(crate) mod lobbypopup;
pub mod lobbyprv;
pub mod lobbyrun;
pub(crate) mod lobbyscreens;
pub mod lobbystrings;
pub mod lobbytext;
pub(crate) mod logics;
pub(crate) mod model;
pub(crate) mod modelbuf;
pub mod modelobj;
pub(crate) mod netctl;
pub(crate) mod netdisp;
pub(crate) mod netlogicops;
pub(crate) mod netops;
pub(crate) mod persist;
pub(crate) mod persistobj;
pub(crate) mod prefsobj;
/// The records C++ classes derive from or embed (include/rust/won_lobby/records.h, declaring no function).
pub mod records;
pub mod resource;
pub(crate) mod rootscreen;
pub(crate) mod routelogic;
pub(crate) mod routing;
pub(crate) mod rows;
pub(crate) mod scrolltext;
pub mod srvlistctl;
pub(crate) mod staging;
pub(crate) mod stagingobj;
pub mod statusstr;
pub(crate) mod widgets;
pub mod wonfront;
pub mod wonnet;
// R6 WON round 34 (the dialog lane)
pub use ee_won_net::cfgval; // (ee_won_net's since R6 WON lobby and network round 46)
pub(crate) mod dlgsplit;
pub(crate) mod eesplit;
pub(crate) mod errscreen;
pub(crate) mod lobbyids;
pub(crate) mod logicmgr;
pub(crate) mod logicsplit;
// R6 WON lobby and network round 36 (the logic fork)
pub(crate) mod logicshell;
