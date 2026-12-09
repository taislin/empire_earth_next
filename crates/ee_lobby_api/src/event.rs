//! The event stream (`GET /v1/events`, server-sent events): everything the server pushes. Each SSE message's
//! `event` is the [`Event`]'s `type` ([`Event::name`]) and its `data` the event as JSON.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::game::{GameSummary, Launch, Staging};
use crate::lobby::{ChatLine, Room, UserSummary};
use crate::tagged::tagged_union_schema;
use crate::Id;

/// A pushed change, tagged by `type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Chat(ChatEvent),
    Presence(PresenceEvent),
    RoomUpdated(RoomUpdatedEvent),
    RoomRemoved(RoomRemovedEvent),
    GameListed(GameListedEvent),
    GameUnlisted(GameUnlistedEvent),
    Staging(StagingEvent),
    RemovedFromGame(RemovedFromGameEvent),
    Launch(LaunchEvent),
    Announcement(AnnouncementEvent),
    SessionEnded(SessionEndedEvent),
}

tagged_union_schema!(Event, "Event", "type", "A pushed change, tagged by `type`.", {
    "chat" => ChatEvent,
    "presence" => PresenceEvent,
    "room_updated" => RoomUpdatedEvent,
    "room_removed" => RoomRemovedEvent,
    "game_listed" => GameListedEvent,
    "game_unlisted" => GameUnlistedEvent,
    "staging" => StagingEvent,
    "removed_from_game" => RemovedFromGameEvent,
    "launch" => LaunchEvent,
    "announcement" => AnnouncementEvent,
    "session_ended" => SessionEndedEvent,
});

impl Event {
    /// The event's `type` (the SSE message's `event` field).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Chat(_) => "chat",
            Self::Presence(_) => "presence",
            Self::RoomUpdated(_) => "room_updated",
            Self::RoomRemoved(_) => "room_removed",
            Self::GameListed(_) => "game_listed",
            Self::GameUnlisted(_) => "game_unlisted",
            Self::Staging(_) => "staging",
            Self::RemovedFromGame(_) => "removed_from_game",
            Self::Launch(_) => "launch",
            Self::Announcement(_) => "announcement",
            Self::SessionEnded(_) => "session_ended",
        }
    }
}

/// A chat line, in a room (`roomId`), a game's staging room (`gameId`), or a whisper (neither).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChatEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub room_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub game_id: Option<Id>,
    pub line: ChatLine,
}

/// A user's presence changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PresenceEvent {
    pub user: UserSummary,
}

/// A room was created or changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct RoomUpdatedEvent {
    pub room: Room,
}

/// A room is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomRemovedEvent {
    pub room_id: Id,
}

/// A game was listed or changed in the game list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct GameListedEvent {
    pub game: GameSummary,
}

/// A game left the game list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GameUnlistedEvent {
    pub game_id: Id,
}

/// The staging room's new state (to the players in the game).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct StagingEvent {
    pub staging: Staging,
}

/// Why a player is out of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RemovalReason {
    Kicked,
    Banned,
    Dissolved,
    HostLeft,
}

/// This player is out of a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovedFromGameEvent {
    pub game_id: Id,
    pub reason: RemovalReason,
}

/// The game starts: connect to its relay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LaunchEvent {
    pub launch: Launch,
}

/// A server announcement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AnnouncementEvent {
    pub text: String,
}

/// Why the server ended a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SessionEndReason {
    SignedInElsewhere,
    Banned,
    ServerShutdown,
}

/// The session is over (the stream ends after it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SessionEndedEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub reason: Option<SessionEndReason>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn user() -> Value {
        json!({"id": "user_0001", "name": "Max", "presence": "online"})
    }

    /// One JSON form of every event.
    fn samples() -> Vec<Value> {
        let game = json!({"id": "game_0001", "name": "Game", "host": user(), "players": 1, "maxPlayers": 2,
                          "status": "open", "passwordProtected": false});
        vec![
            json!({"type": "chat", "roomId": "room_0001",
                   "line": {"from": user(), "text": "hi", "at": "2026-12-09T10:00:00Z", "scope": "room"}}),
            json!({"type": "presence", "user": user()}),
            json!({"type": "room_updated",
                   "room": {"id": "room_0001", "name": "Lobby", "members": 2, "passwordProtected": false,
                            "official": true}}),
            json!({"type": "room_removed", "roomId": "room_0001"}),
            json!({"type": "game_listed", "game": game.clone()}),
            json!({"type": "game_unlisted", "gameId": "game_0001"}),
            json!({"type": "staging",
                   "staging": {"game": game, "slots": [], "settings": {"file": null, "fileName": null},
                               "revision": 1}}),
            json!({"type": "removed_from_game", "gameId": "game_0001", "reason": "host_left"}),
            json!({"type": "launch",
                   "launch": {"gameId": "game_0001", "ticket": "t", "relay": "wss://lobby.example.org/relay",
                              "peer": 1}}),
            json!({"type": "announcement", "text": "Restart in 5 minutes"}),
            json!({"type": "session_ended", "reason": "signed_in_elsewhere"}),
        ]
    }

    #[test]
    fn every_event_round_trips_and_names_its_type() {
        let samples = samples();
        assert_eq!(samples.len(), 11, "one sample per variant");
        for sample in samples {
            let event: Event = serde_json::from_value(sample.clone()).unwrap_or_else(|e| panic!("{sample}: {e}"));
            assert_eq!(event.name(), sample["type"], "{sample}");
            assert_eq!(serde_json::to_value(&event).unwrap(), sample);
        }
    }

    #[test]
    fn unknown_and_untyped_events_are_refused() {
        assert!(serde_json::from_value::<Event>(json!({"type": "nonsense"})).is_err());
        assert!(serde_json::from_value::<Event>(json!({"text": "no type"})).is_err());
        let ended: Event = serde_json::from_value(json!({"type": "session_ended"})).unwrap();
        assert_eq!(ended, Event::SessionEnded(SessionEndedEvent { reason: None }));
    }
}
