//! The Network Engine (its TCP plug-in is the crate ee_net_tcp, reached through its C ABI).

// `c_long`/`c_ulong` are `i32`/`u32` on Windows and `i64`/`u64` on Linux and macOS: a cast or `from` that one data
// model needs is to the same type on the other. The Windows gate keeps both lints; off Windows they would flag
// only those.
#![forbid(unsafe_code)]
#![cfg_attr(not(windows), allow(clippy::unnecessary_cast, clippy::useless_conversion))]

/// Asynchronous HTTP/HTTPS transport for the AI language model (`docs/progress/c2-tokio-plan.md` C2.6).
pub mod llm;
/// The Network Engine's named constants (message ids, slots, connection results) for its C++ headers.
pub mod msgid;
/// The crate ee_net before the restructure.
pub mod net;
/// The single async networking runtime (`tokio`, docs/progress/c2-tokio-plan.md C2.1).
pub mod runtime;
