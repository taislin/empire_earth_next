//! Games: the game list, hosting and joining, the staging room (slots, settings, ready, chat) and the launch.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use url::Url;
use utoipa::{IntoParams, ToSchema};

use crate::lobby::UserSummary;
use crate::validate::{check_length, check_optional_max, check_range, limits, Validate, ValidationError};
use crate::{Id, Sha256};

/// What must match between host and joiners (MODERNIZATION_PLAN G7/G8, H7).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub struct Identity {
    /// The build's commit.
    pub build: String,
    /// The data identity (db, rules, AI scripts).
    pub data: String,
    /// The active mod set's hash (once mod packages exist).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub mods: Option<String>,
}

/// Where a game is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    Open,
    Full,
    InProgress,
}

/// The host's self-reported skill level (the original game list's column).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkillLevel {
    Beginner,
    Intermediate,
    Advanced,
    Expert,
}

/// A game in the game list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GameSummary {
    pub id: Id,
    pub name: String,
    pub host: UserSummary,
    pub players: u8,
    pub max_players: u8,
    pub status: GameStatus,
    pub password_protected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub skill: Option<SkillLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub room_id: Option<Id>,
    /// Round trip from the host to the relay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub relay_rtt_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub identity: Option<Identity>,
}

/// What a game starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GameMode {
    RandomMap,
    Scenario,
    SavedGame,
}

/// The staging room's options (the values the game's settings tables define). As a request body it is a JSON
/// merge patch: missing fields stay, null clears `file` and `fileName`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GameSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub mode: Option<GameMode>,
    /// The scenario or saved game's sha256.
    #[serde(default)]
    pub file: Option<Sha256>,
    #[serde(default)]
    pub file_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub map_type: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub map_size: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub start_epoch: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub end_epoch: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub resources: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub variant: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub difficulty: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub speed: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub unit_limit: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub wonders: Option<u16>,
    /// Named on/off options (reveal map, lock teams, lock speed, custom civs, cheats...).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub flags: BTreeMap<String, bool>,
}

/// A new game; the caller is its host and enters its staging room.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateGame {
    #[schema(min_length = 1, max_length = 32)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, max_length = 32, write_only)]
    pub password: Option<String>,
    #[schema(minimum = 2, maximum = 8)]
    pub max_players: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub skill: Option<SkillLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub room_id: Option<Id>,
    pub identity: Identity,
    pub settings: GameSettings,
}

impl Validate for CreateGame {
    fn validate(&self) -> Result<(), ValidationError> {
        check_length("name", &self.name, 1, limits::NAME_MAX)?;
        check_optional_max("password", self.password.as_deref(), limits::ROOM_PASSWORD_MAX)?;
        check_range("maxPlayers", self.max_players, limits::MAX_PLAYERS_MIN, limits::MAX_PLAYERS_MAX)
    }
}

impl std::fmt::Debug for CreateGame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreateGame")
            .field("name", &self.name)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("max_players", &self.max_players)
            .field("skill", &self.skill)
            .field("room_id", &self.room_id)
            .field("identity", &self.identity)
            .field("settings", &self.settings)
            .finish()
    }
}

/// Joining a game: the password and the identity must match the host's.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct JoinGame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, write_only)]
    pub password: Option<String>,
    pub identity: Identity,
    #[serde(default)]
    #[schema(default = false)]
    pub observer: bool,
}

impl std::fmt::Debug for JoinGame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinGame")
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("identity", &self.identity)
            .field("observer", &self.observer)
            .finish()
    }
}

/// Who is in a staging slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Open,
    Closed,
    Human,
    Computer,
    Observer,
}

/// A staging slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[schema(maximum = 15)]
    pub index: u8,
    pub kind: SlotKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub user: Option<UserSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub computer_difficulty: Option<u8>,
    /// 0 = no team.
    #[serde(default)]
    pub team: u8,
    /// An index into the game's player colours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub color: Option<u8>,
    /// The civilization's name; null: the default.
    #[serde(default)]
    pub civilization: Option<String>,
    #[serde(default)]
    pub ready: bool,
    #[serde(default)]
    pub has_files: bool,
}

/// A change to a slot (the host: any slot; a player: their own team and colour), as a JSON merge patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub kind: Option<SlotKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub computer_difficulty: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub team: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub color: Option<u8>,
    /// Null: back to the default civilization.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::patch::nullable")]
    #[schema(value_type = Option<String>)]
    pub civilization: Option<Option<String>>,
}

impl SlotPatch {
    /// Applies the patch to `slot` (the server has checked who may change what).
    pub fn apply(&self, slot: &mut Slot) {
        if let Some(kind) = self.kind {
            slot.kind = kind;
        }
        if let Some(difficulty) = self.computer_difficulty {
            slot.computer_difficulty = Some(difficulty);
        }
        if let Some(team) = self.team {
            slot.team = team;
        }
        if let Some(color) = self.color {
            slot.color = Some(color);
        }
        if let Some(civilization) = &self.civilization {
            slot.civilization.clone_from(civilization);
        }
    }

    /// Whether the patch touches only what a player may change on their own slot (team and colour).
    pub fn is_players_own(&self) -> bool {
        self.kind.is_none() && self.computer_difficulty.is_none() && self.civilization.is_none()
    }
}

/// The staging room's whole state (pushed again as a `staging` event after every change).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Staging {
    pub game: GameSummary,
    pub slots: Vec<Slot>,
    pub settings: GameSettings,
    /// Increases with every change (events carry it too).
    pub revision: u64,
}

/// Whether the player is ready to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SetReady {
    pub ready: bool,
}

/// Staging chat (to everyone, or to the sender's team).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GameChatText {
    #[schema(min_length = 1, max_length = 256)]
    pub text: String,
    #[serde(default)]
    #[schema(default = false)]
    pub team_only: bool,
}

impl Validate for GameChatText {
    fn validate(&self) -> Result<(), ValidationError> {
        check_length("text", &self.text, 1, limits::CHAT_TEXT_MAX)
    }
}

/// The launch: how this player reaches the game's relay.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Launch {
    pub game_id: Id,
    /// Single use, short-lived.
    pub ticket: String,
    /// The relay's wss:// URL.
    pub relay: Url,
    /// This player's peer number on the relay (0 = the host).
    pub peer: u16,
}

impl Launch {
    /// Whether this player hosts the game's lockstep server.
    pub fn is_host(&self) -> bool {
        self.peer == crate::relay::HOST_PEER
    }
}

impl std::fmt::Debug for Launch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Launch")
            .field("game_id", &self.game_id)
            .field("ticket", &"***")
            .field("relay", &self.relay.as_str())
            .field("peer", &self.peer)
            .finish()
    }
}

/// `GET /v1/games`: the game list's filters.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub struct GameListQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(nullable = false)]
    pub status: Option<GameStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(nullable = false)]
    pub room_id: Option<Id>,
    /// Text in the game's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[param(nullable = false, max_length = 32)]
    pub q: Option<String>,
}

impl Validate for GameListQuery {
    fn validate(&self) -> Result<(), ValidationError> {
        check_optional_max("q", self.q.as_deref(), limits::GAME_QUERY_MAX)
    }
}

/// `DELETE /v1/games/{gameId}/players/{userId}`: also ban the player from this game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct KickQuery {
    #[serde(default)]
    #[param(default = false)]
    pub ban: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::merge_patch;
    use serde_json::json;

    fn identity() -> Identity {
        Identity { build: "59bdf152c".into(), data: "d4t4".into(), mods: None }
    }

    #[test]
    fn create_game_validates() {
        let mut game = CreateGame {
            name: "Game".into(),
            password: None,
            max_players: 8,
            skill: Some(SkillLevel::Expert),
            room_id: None,
            identity: identity(),
            settings: GameSettings::default(),
        };
        assert_eq!(game.validate(), Ok(()));
        game.max_players = 9;
        assert_eq!(game.validate().unwrap_err().field, "maxPlayers");
        game.max_players = 1;
        assert!(game.validate().is_err());
        game.max_players = 2;
        game.name = "n".repeat(33);
        assert_eq!(game.validate().unwrap_err().field, "name");
    }

    #[test]
    fn settings_patch_merges() {
        let settings = GameSettings {
            mode: Some(GameMode::Scenario),
            file: Some(Sha256::from_digest([1; 32])),
            file_name: Some("map.scn".into()),
            map_size: Some(2),
            flags: BTreeMap::from([("revealMap".to_owned(), true)]),
            ..Default::default()
        };
        let mut state = serde_json::to_value(&settings).unwrap();
        merge_patch(
            &mut state,
            &json!({"mode": "random_map", "file": null, "fileName": null, "speed": 3,
                                       "flags": {"lockTeams": true}}),
        );
        let merged: GameSettings = serde_json::from_value(state).unwrap();
        assert_eq!(merged.mode, Some(GameMode::RandomMap));
        assert_eq!((merged.file, merged.file_name), (None, None));
        assert_eq!((merged.map_size, merged.speed), (Some(2), Some(3)));
        assert_eq!(merged.flags.len(), 2);
    }

    #[test]
    fn settings_say_null_for_no_file() {
        assert_eq!(serde_json::to_value(GameSettings::default()).unwrap(), json!({"file": null, "fileName": null}));
        assert_eq!(serde_json::from_value::<GameSettings>(json!({})).unwrap(), GameSettings::default());
    }

    #[test]
    fn slot_patches() {
        let mut slot = Slot {
            index: 1,
            kind: SlotKind::Human,
            user: None,
            computer_difficulty: None,
            team: 0,
            color: Some(1),
            civilization: Some("Rome".into()),
            ready: true,
            has_files: true,
        };
        let patch: SlotPatch = serde_json::from_value(json!({"team": 2, "color": 4})).unwrap();
        assert!(patch.is_players_own());
        patch.apply(&mut slot);
        assert_eq!((slot.team, slot.color), (2, Some(4)));
        let patch: SlotPatch = serde_json::from_value(json!({"civilization": null})).unwrap();
        assert!(!patch.is_players_own());
        patch.apply(&mut slot);
        assert_eq!(slot.civilization, None);
        let patch: SlotPatch = serde_json::from_value(json!({"kind": "computer", "computerDifficulty": 3})).unwrap();
        patch.apply(&mut slot);
        assert_eq!((slot.kind, slot.computer_difficulty), (SlotKind::Computer, Some(3)));
    }

    #[test]
    fn staging_round_trips() {
        let json = json!({
            "game": {"id": "game_0001", "name": "Game", "players": 1, "maxPlayers": 4, "status": "open",
                     "passwordProtected": false,
                     "host": {"id": "user_0001", "name": "Max", "presence": "in_staging", "gameId": "game_0001"}},
            "slots": [{"index": 0, "kind": "human", "team": 0, "civilization": null, "ready": false,
                       "hasFiles": true,
                       "user": {"id": "user_0001", "name": "Max", "presence": "in_staging"}},
                      {"index": 1, "kind": "computer", "computerDifficulty": 2, "team": 1, "civilization": "Greece",
                       "ready": true, "hasFiles": true}],
            "settings": {"mode": "random_map", "file": null, "fileName": null, "mapType": 3},
            "revision": 7
        });
        let staging: Staging = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(staging.slots[1].kind, SlotKind::Computer);
        assert_eq!(serde_json::to_value(&staging).unwrap(), json);
    }

    #[test]
    fn launches() {
        let json = json!({"gameId": "game_0001", "ticket": "t-secret", "relay": "wss://lobby.example.org/v1/games/game_0001/relay",
                          "peer": 0});
        let launch: Launch = serde_json::from_value(json.clone()).unwrap();
        assert!(launch.is_host());
        assert_eq!(launch.relay.scheme(), "wss");
        assert_eq!(serde_json::to_value(&launch).unwrap(), json);
        assert!(!format!("{launch:?}").contains("t-secret"));
        assert!(serde_json::from_value::<Launch>(json!({"gameId": "game_0001", "ticket": "t", "relay": "no url",
                                                        "peer": 1}))
        .is_err());
    }

    #[test]
    fn join_and_chat_defaults() {
        let join: JoinGame = serde_json::from_value(json!({"identity": {"build": "b", "data": "d"}})).unwrap();
        assert!(!join.observer && join.password.is_none());
        let chat: GameChatText = serde_json::from_value(json!({"text": "hi"})).unwrap();
        assert!(!chat.team_only);
        assert!(chat.validate().is_ok());
    }

    #[test]
    fn list_query() {
        let query: GameListQuery = serde_json::from_value(json!({"status": "open", "q": "x"})).unwrap();
        assert_eq!(query.status, Some(GameStatus::Open));
        assert!(GameListQuery { q: Some("x".repeat(33)), ..query }.validate().is_err());
    }
}
