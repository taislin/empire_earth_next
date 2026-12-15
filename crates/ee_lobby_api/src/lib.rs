//! The lobby service's contract (docs/progress/lobby-protocol-plan.md, P0 "the contract"): every request, response
//! and pushed event of the HTTPS lobby as serde types, the problem codes, the relay's binary frame codec, the
//! client's `config.yaml` keys, and the OpenAPI document derived from them (`docs/lobby/openapi.yaml` is checked
//! against it).
//!
//! The JSON field names are the spec's (camelCase). Request bodies carry their constraints twice, once for the
//! document (`#[schema(...)]`) and once for the code ([`Validate`]); the tests keep the two equal.
//!
//! Shared by the server and the client; no game crate, no networking.

pub mod account;
pub mod config;
pub mod event;
pub mod game;
pub mod id;
pub mod info;
pub mod lobby;
pub mod openapi;
pub mod patch;
pub mod problem;
pub mod relay;
mod tagged;
pub mod validate;

pub use account::{Account, CreateAccount, PasswordGrant, RefreshGrant, Session, SignIn, UpdateAccount};
pub use config::{ConfigError, LobbyConfig, LobbySettings};
pub use event::Event;
pub use game::{
    CreateGame, GameChatText, GameMode, GameSettings, GameStatus, GameSummary, Identity, JoinGame, Launch, SetReady,
    SkillLevel, Slot, SlotKind, SlotPatch, Staging,
};
pub use id::{Id, Sha256};
pub use info::{NewsItem, ServerInfo};
pub use lobby::{
    ChatLine, ChatScope, ChatText, CreateRoom, JoinRoom, Presence, Report, ReportReason, Room, UserSummary,
};
pub use problem::{Problem, ProblemCode};
pub use validate::{Validate, ValidationError, Violation};
