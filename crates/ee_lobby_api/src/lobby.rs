//! Rooms, chat, users, friends, ignore and reports.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use crate::validate::{check_length, check_optional_max, limits, Validate, ValidationError};
use crate::Id;

/// Where a user is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    Online,
    InRoom,
    InStaging,
    InGame,
    Away,
}

/// A user as others see them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UserSummary {
    pub id: Id,
    pub name: String,
    pub presence: Presence,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub room_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub game_id: Option<Id>,
}

/// A chat room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    pub id: Id,
    pub name: String,
    pub members: u32,
    pub password_protected: bool,
    /// A server-defined room (cannot be dissolved).
    #[serde(default)]
    pub official: bool,
}

/// A new room (the creator joins it).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CreateRoom {
    #[schema(min_length = 1, max_length = 32)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, max_length = 32, write_only)]
    pub password: Option<String>,
}

impl Validate for CreateRoom {
    fn validate(&self) -> Result<(), ValidationError> {
        check_length("name", &self.name, 1, limits::NAME_MAX)?;
        check_optional_max("password", self.password.as_deref(), limits::ROOM_PASSWORD_MAX)
    }
}

impl std::fmt::Debug for CreateRoom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreateRoom")
            .field("name", &self.name)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .finish()
    }
}

/// Joining a room: its password, if it has one.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct JoinRoom {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, write_only)]
    pub password: Option<String>,
}

impl std::fmt::Debug for JoinRoom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinRoom").field("password", &self.password.as_ref().map(|_| "***")).finish()
    }
}

/// A line of chat to send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChatText {
    #[schema(min_length = 1, max_length = 256)]
    pub text: String,
}

impl Validate for ChatText {
    fn validate(&self) -> Result<(), ValidationError> {
        check_length("text", &self.text, 1, limits::CHAT_TEXT_MAX)
    }
}

/// Where a chat line was said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChatScope {
    Room,
    Whisper,
    Game,
    Team,
    Announcement,
}

/// A line of chat as delivered (the `chat` event).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ChatLine {
    pub from: UserSummary,
    pub text: String,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub scope: ChatScope,
}

/// Why a user is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReportReason {
    Abuse,
    Cheating,
    Spam,
    Name,
    Other,
}

/// A report of a user to the moderators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub user_id: Id,
    pub reason: ReportReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, max_length = 512)]
    pub detail: Option<String>,
}

impl Validate for Report {
    fn validate(&self) -> Result<(), ValidationError> {
        check_optional_max("detail", self.detail.as_deref(), limits::REPORT_DETAIL_MAX)
    }
}

/// `GET /v1/users`: find users by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UserQuery {
    /// Text in the user's name.
    #[param(min_length = 1, max_length = 32)]
    pub name: String,
}

impl Validate for UserQuery {
    fn validate(&self) -> Result<(), ValidationError> {
        check_length("name", &self.name, 1, limits::USER_QUERY_MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn user_summaries_skip_missing_places() {
        let json = json!({"id": "user_0001", "name": "Max", "presence": "in_room", "roomId": "room_0001"});
        let user: UserSummary = serde_json::from_value(json.clone()).unwrap();
        assert_eq!((user.presence, user.game_id.as_ref()), (Presence::InRoom, None));
        assert_eq!(serde_json::to_value(&user).unwrap(), json);
    }

    #[test]
    fn rooms_default_to_unofficial() {
        let room: Room = serde_json::from_value(
            json!({"id": "room_0001", "name": "Lobby", "members": 3, "passwordProtected": false}),
        )
        .unwrap();
        assert!(!room.official);
    }

    #[test]
    fn chat_limits() {
        assert!(ChatText { text: "hi".into() }.validate().is_ok());
        assert!(ChatText { text: String::new() }.validate().is_err());
        assert!(ChatText { text: "x".repeat(257) }.validate().is_err());
        assert!(ChatText { text: "x".repeat(256) }.validate().is_ok());
    }

    #[test]
    fn rooms_validate() {
        assert!(CreateRoom { name: "Room".into(), password: None }.validate().is_ok());
        assert!(CreateRoom { name: String::new(), password: None }.validate().is_err());
        assert!(CreateRoom { name: "Room".into(), password: Some("p".repeat(33)) }.validate().is_err());
        assert!(
            !format!("{:?}", CreateRoom { name: "Room".into(), password: Some("hunter2".into()) }).contains("hunter2")
        );
    }

    #[test]
    fn reports_round_trip() {
        let json = json!({"userId": "user_0001", "reason": "spam"});
        let report: Report = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(report.reason, ReportReason::Spam);
        assert_eq!(serde_json::to_value(&report).unwrap(), json);
        assert!(Report { detail: Some("x".repeat(513)), ..report }.validate().is_err());
    }

    #[test]
    fn chat_lines_round_trip() {
        let json = json!({"from": {"id": "user_0001", "name": "Max", "presence": "online"}, "text": "gg",
            "at": "2026-12-09T10:00:00Z", "scope": "whisper"});
        let line: ChatLine = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(line.scope, ChatScope::Whisper);
        assert_eq!(serde_json::to_value(&line).unwrap(), json);
    }
}
