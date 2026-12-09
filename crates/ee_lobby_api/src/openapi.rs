//! The OpenAPI document, derived from the types: [`document`]. `docs/lobby/openapi.yaml` is the committed copy;
//! `tests/openapi_spec.rs` fails when the two differ.
//!
//! The operations are declared on empty functions here; the server (P1) answers them with the same types. The
//! event stream and the relay are described as far as OpenAPI goes: the stream's items are [`crate::Event`]s
//! (OpenAPI 3.2 `itemSchema`), the relay's frames are in its description and in [`crate::relay`].

use std::borrow::Cow;

use utoipa::openapi::schema::{ObjectBuilder, Schema, Type};
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::openapi::{InfoBuilder, LicenseBuilder, OpenApiVersion, RefOr, Server, ServerVariableBuilder};
use utoipa::{Modify, OpenApi, PartialSchema, ToSchema};

/// The document's version (`info.version`).
pub const VERSION: &str = "0.1.0-draft";

/// The operations that need no bearer token (`security: []`).
pub const PUBLIC_OPERATIONS: [&str; 4] = ["getInfo", "createAccount", "signIn", "openRelay"];

const DESCRIPTION: &str = "\
Accounts, rooms, chat, the game list, staging, files and the game relay, all over HTTPS.

Draft for docs/progress/lobby-protocol-plan.md. Every request is HTTPS (http:// only on loopback when the client
allows it for tests). Authenticated requests carry `Authorization: Bearer <access token>`.

Pushed changes arrive on the event stream (`GET /v1/events`, server-sent events). The game's lockstep traffic goes
through the relay (`GET /v1/games/{gameId}/relay`, a WebSocket upgrade); its binary frames are
`[u8 channel][u16 peer, big-endian][payload]`, channel 0 = game stream, 1 = transfer stream, 2 = control.

Errors are RFC 9457 problem details with a stable `code` (see the Problem schema).";

/// The OpenAPI document of the lobby service.
pub fn document() -> utoipa::openapi::OpenApi {
    ApiDoc::openapi()
}

/// [`document`] as JSON.
pub fn document_json() -> serde_json::Value {
    serde_json::to_value(document()).expect("the OpenAPI document always serializes")
}

/// A file's bytes (`application/octet-stream`).
pub struct FileBytes;

impl PartialSchema for FileBytes {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new().schema_type(Type::String).content_media_type("application/octet-stream").into()
    }
}

impl ToSchema for FileBytes {
    fn name() -> Cow<'static, str> {
        Cow::Borrowed("FileBytes")
    }
}

/// The WebSocket upgrade.
#[derive(utoipa::ToSchema)]
#[allow(dead_code)] // (a schema only: the header's one value)
enum WebSocketUpgrade {
    #[schema(rename = "websocket")]
    WebSocket,
}

/// The parts the derive has no attribute for: the version, info, the bearer scheme, the public operations.
struct Finish;

impl Modify for Finish {
    fn modify(&self, doc: &mut utoipa::openapi::OpenApi) {
        doc.openapi = OpenApiVersion::Version32;
        doc.info = InfoBuilder::new()
            .title("Empire Earth lobby service")
            .version(VERSION)
            .description(Some(DESCRIPTION))
            .license(Some(LicenseBuilder::new().name("Same as the repository").build()))
            .build();
        let host = ServerVariableBuilder::new()
            .default_value("lobby.example.org")
            .description(Some("The configured server (config.yaml lobby.server)."))
            .build();
        let mut server = Server::new("https://{host}");
        server.variables = Some([("host".to_owned(), host)].into_iter().collect());
        doc.servers = Some(vec![server]);
        doc.security = Some(vec![utoipa::openapi::security::SecurityRequirement::new("bearer", Vec::<String>::new())]);
        let components = doc.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()),
        );
        for item in doc.paths.paths.values_mut() {
            let operations =
                [&mut item.get, &mut item.put, &mut item.post, &mut item.delete, &mut item.head, &mut item.patch];
            for operation in operations.into_iter().flatten() {
                if PUBLIC_OPERATIONS.contains(&operation.operation_id.as_deref().unwrap_or_default()) {
                    operation.security = Some(Vec::new());
                }
            }
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        operations::get_info,
        operations::create_account,
        operations::get_me,
        operations::update_me,
        operations::sign_in,
        operations::sign_out,
        operations::list_rooms,
        operations::create_room,
        operations::list_room_members,
        operations::join_room,
        operations::leave_room,
        operations::send_room_message,
        operations::whisper,
        operations::find_users,
        operations::list_friends,
        operations::add_friend,
        operations::remove_friend,
        operations::ignore_user,
        operations::unignore_user,
        operations::report_user,
        operations::list_games,
        operations::host_game,
        operations::get_staging,
        operations::dissolve_game,
        operations::join_game,
        operations::leave_game,
        operations::kick_player,
        operations::update_settings,
        operations::update_slot,
        operations::set_ready,
        operations::send_game_message,
        operations::launch_game,
        operations::open_relay,
        operations::has_file,
        operations::upload_file,
        operations::download_file,
        operations::events,
    ),
    components(schemas(crate::Problem, crate::Event, crate::relay::Control), responses(crate::Problem)),
    tags(
        (name = "info"),
        (name = "accounts"),
        (name = "rooms"),
        (name = "chat"),
        (name = "users"),
        (name = "games"),
        (name = "staging"),
        (name = "files"),
        (name = "events"),
        (name = "relay"),
    ),
    modifiers(&Finish),
)]
struct ApiDoc;

/// The operations, one empty function each (the derive reads their attributes; nothing calls them).
#[allow(dead_code)]
mod operations {
    use super::{FileBytes, WebSocketUpgrade};
    use crate::account::{Account, CreateAccount, Session, SignIn, UpdateAccount};
    use crate::event::Event;
    use crate::game::{
        CreateGame, GameChatText, GameListQuery, GameSettings, GameSummary, JoinGame, KickQuery, SetReady, SlotPatch,
        Staging,
    };
    use crate::info::ServerInfo;
    use crate::lobby::{ChatText, CreateRoom, JoinRoom, Report, Room, UserQuery, UserSummary};
    use crate::{Id, Problem, Sha256};

    #[utoipa::path(get, path = "/v1/info", tag = "info", operation_id = "getInfo",
        summary = "The server's name, MOTD, news, terms of use and the minimum client version.",
        responses((status = 200, description = "Server information.", body = ServerInfo)))]
    fn get_info() {}

    #[utoipa::path(post, path = "/v1/accounts", tag = "accounts", operation_id = "createAccount",
        summary = "Create an account (the terms of use must be accepted).",
        request_body = CreateAccount,
        responses(
            (status = 201, description = "Created; signed in.", body = Session),
            (status = 409, response = Problem),
            (status = 422, response = Problem),
            (status = 429, response = Problem)))]
    fn create_account() {}

    #[utoipa::path(get, path = "/v1/accounts/me", tag = "accounts", operation_id = "getMe",
        responses(
            (status = 200, description = "The signed-in account.", body = Account),
            (status = 401, response = Problem)))]
    fn get_me() {}

    #[utoipa::path(patch, path = "/v1/accounts/me", tag = "accounts", operation_id = "updateMe",
        summary = "Change the password or the email.",
        request_body = UpdateAccount,
        responses(
            (status = 200, description = "Updated.", body = Account),
            (status = 401, response = Problem),
            (status = 422, response = Problem)))]
    fn update_me() {}

    #[utoipa::path(post, path = "/v1/session", tag = "accounts", operation_id = "signIn",
        summary = "Sign in with a password, or refresh with a refresh token.",
        request_body = SignIn,
        responses(
            (status = 200, description = "Signed in.", body = Session),
            (status = 401, response = Problem),
            (status = 426, response = Problem),
            (status = 429, response = Problem)))]
    fn sign_in() {}

    #[utoipa::path(delete, path = "/v1/session", tag = "accounts", operation_id = "signOut",
        summary = "Sign out (revokes the refresh token).",
        responses((status = 204, description = "Signed out.")))]
    fn sign_out() {}

    #[utoipa::path(get, path = "/v1/rooms", tag = "rooms", operation_id = "listRooms",
        responses((status = 200, description = "The rooms.", body = Vec<Room>)))]
    fn list_rooms() {}

    #[utoipa::path(post, path = "/v1/rooms", tag = "rooms", operation_id = "createRoom",
        request_body = CreateRoom,
        responses(
            (status = 201, description = "Created and joined.", body = Room),
            (status = 409, response = Problem),
            (status = 422, response = Problem)))]
    fn create_room() {}

    #[utoipa::path(get, path = "/v1/rooms/{roomId}/members", tag = "rooms", operation_id = "listRoomMembers",
        params(("roomId" = Id, Path)),
        responses((status = 200, description = "The members.", body = Vec<UserSummary>)))]
    fn list_room_members() {}

    #[utoipa::path(post, path = "/v1/rooms/{roomId}/members", tag = "rooms", operation_id = "joinRoom",
        summary = "Join the room (leaves the current room).",
        params(("roomId" = Id, Path)),
        request_body = Option<JoinRoom>,
        responses(
            (status = 204, description = "Joined."),
            (status = 403, response = Problem),
            (status = 404, response = Problem)))]
    fn join_room() {}

    #[utoipa::path(delete, path = "/v1/rooms/{roomId}/members/me", tag = "rooms", operation_id = "leaveRoom",
        params(("roomId" = Id, Path)),
        responses((status = 204, description = "Left.")))]
    fn leave_room() {}

    #[utoipa::path(post, path = "/v1/rooms/{roomId}/messages", tag = "chat", operation_id = "sendRoomMessage",
        params(("roomId" = Id, Path)),
        request_body = ChatText,
        responses(
            (status = 202, description = "Sent; delivered as a chat event."),
            (status = 403, response = Problem),
            (status = 429, response = Problem)))]
    fn send_room_message() {}

    #[utoipa::path(post, path = "/v1/users/{userId}/messages", tag = "chat", operation_id = "whisper",
        params(("userId" = Id, Path)),
        request_body = ChatText,
        responses(
            (status = 202, description = "Sent."),
            (status = 403, response = Problem),
            (status = 404, response = Problem),
            (status = 429, response = Problem)))]
    fn whisper() {}

    #[utoipa::path(get, path = "/v1/users", tag = "users", operation_id = "findUsers",
        params(UserQuery),
        responses((status = 200, description = "Matching users.", body = Vec<UserSummary>)))]
    fn find_users() {}

    #[utoipa::path(get, path = "/v1/friends", tag = "users", operation_id = "listFriends",
        responses((status = 200, description = "Friends with their presence.", body = Vec<UserSummary>)))]
    fn list_friends() {}

    #[utoipa::path(put, path = "/v1/friends/{userId}", tag = "users", operation_id = "addFriend",
        params(("userId" = Id, Path)),
        responses((status = 204, description = "Added."), (status = 404, response = Problem)))]
    fn add_friend() {}

    #[utoipa::path(delete, path = "/v1/friends/{userId}", tag = "users", operation_id = "removeFriend",
        params(("userId" = Id, Path)),
        responses((status = 204, description = "Removed.")))]
    fn remove_friend() {}

    #[utoipa::path(put, path = "/v1/ignored/{userId}", tag = "users", operation_id = "ignoreUser",
        params(("userId" = Id, Path)),
        responses((status = 204, description = "Ignored (no chat or invites from them).")))]
    fn ignore_user() {}

    #[utoipa::path(delete, path = "/v1/ignored/{userId}", tag = "users", operation_id = "unignoreUser",
        params(("userId" = Id, Path)),
        responses((status = 204, description = "No longer ignored.")))]
    fn unignore_user() {}

    #[utoipa::path(post, path = "/v1/reports", tag = "users", operation_id = "reportUser",
        request_body = Report,
        responses((status = 202, description = "Recorded.")))]
    fn report_user() {}

    #[utoipa::path(get, path = "/v1/games", tag = "games", operation_id = "listGames",
        params(GameListQuery),
        responses((status = 200, description = "The game list.", body = Vec<GameSummary>)))]
    fn list_games() {}

    #[utoipa::path(post, path = "/v1/games", tag = "games", operation_id = "hostGame",
        summary = "Create a game; the caller is its host and enters its staging room.",
        request_body = CreateGame,
        responses(
            (status = 201, description = "Created.", body = Staging),
            (status = 409, response = Problem),
            (status = 422, response = Problem)))]
    fn host_game() {}

    #[utoipa::path(get, path = "/v1/games/{gameId}", tag = "staging", operation_id = "getStaging",
        summary = "The staging room's state (players in the game only).",
        params(("gameId" = Id, Path)),
        responses(
            (status = 200, description = "The state.", body = Staging),
            (status = 403, response = Problem),
            (status = 404, response = Problem)))]
    fn get_staging() {}

    #[utoipa::path(delete, path = "/v1/games/{gameId}", tag = "staging", operation_id = "dissolveGame",
        summary = "The host dissolves the game.",
        params(("gameId" = Id, Path)),
        responses((status = 204, description = "Dissolved."), (status = 403, response = Problem)))]
    fn dissolve_game() {}

    #[utoipa::path(post, path = "/v1/games/{gameId}/players", tag = "games", operation_id = "joinGame",
        summary = "Join; the password and the identity (build, data, mods) must match the host's.",
        params(("gameId" = Id, Path)),
        request_body = JoinGame,
        responses(
            (status = 200, description = "Joined.", body = Staging),
            (status = 403, response = Problem),
            (status = 404, response = Problem),
            (status = 409, response = Problem)))]
    fn join_game() {}

    #[utoipa::path(delete, path = "/v1/games/{gameId}/players/me", tag = "games", operation_id = "leaveGame",
        params(("gameId" = Id, Path)),
        responses((status = 204, description = "Left.")))]
    fn leave_game() {}

    #[utoipa::path(delete, path = "/v1/games/{gameId}/players/{userId}", tag = "staging", operation_id = "kickPlayer",
        summary = "The host removes a player (optionally banning them from this game).",
        params(("gameId" = Id, Path), ("userId" = Id, Path), KickQuery),
        responses((status = 204, description = "Removed."), (status = 403, response = Problem)))]
    fn kick_player() {}

    #[utoipa::path(patch, path = "/v1/games/{gameId}/settings", tag = "staging", operation_id = "updateSettings",
        summary = "The host changes the game's settings (JSON merge patch); everyone's ready flag clears.",
        params(("gameId" = Id, Path)),
        request_body(content = GameSettings, content_type = "application/merge-patch+json"),
        responses(
            (status = 200, description = "The new state.", body = Staging),
            (status = 403, response = Problem),
            (status = 422, response = Problem)))]
    fn update_settings() {}

    #[utoipa::path(patch, path = "/v1/games/{gameId}/slots/{slot}", tag = "staging", operation_id = "updateSlot",
        summary = "Change a slot (the host: any slot; a player: their own team and colour).",
        params(("gameId" = Id, Path), ("slot" = u8, Path, maximum = 15)),
        request_body(content = SlotPatch, content_type = "application/merge-patch+json"),
        responses(
            (status = 200, description = "The new state.", body = Staging),
            (status = 403, response = Problem),
            (status = 409, response = Problem)))]
    fn update_slot() {}

    #[utoipa::path(put, path = "/v1/games/{gameId}/ready", tag = "staging", operation_id = "setReady",
        params(("gameId" = Id, Path)),
        request_body = SetReady,
        responses((status = 204, description = "Set.")))]
    fn set_ready() {}

    #[utoipa::path(post, path = "/v1/games/{gameId}/messages", tag = "chat", operation_id = "sendGameMessage",
        summary = "Staging chat (to everyone, or to the sender's team).",
        params(("gameId" = Id, Path)),
        request_body = GameChatText,
        responses((status = 202, description = "Sent."), (status = 429, response = Problem)))]
    fn send_game_message() {}

    #[utoipa::path(post, path = "/v1/games/{gameId}/launch", tag = "staging", operation_id = "launchGame",
        summary = "The host starts; every player must be ready and have the game's files. Each player gets a launch event.",
        params(("gameId" = Id, Path)),
        responses(
            (status = 202, description = "Launching."),
            (status = 403, response = Problem),
            (status = 409, response = Problem)))]
    fn launch_game() {}

    #[utoipa::path(get, path = "/v1/games/{gameId}/relay", tag = "relay", operation_id = "openRelay",
        summary = "The game's relay, a WebSocket (RFC 6455) upgrade on this HTTPS origin.",
        description = "Authenticated by the launch event's ticket (`?ticket=`), not the bearer token. Binary messages \
carry the lockstep streams unchanged: `[u8 channel][u16 peer, big-endian][payload]`; channel 0 = game, 1 = transfer, \
2 = control (JSON RelayControl messages: peerJoined, peerLeft, keepAlive; the frame's peer is the peer the message \
is about). The host's connection carries every peer; a client's only its own (peer 0 = the host). A payload is at \
most 65536 bytes.",
        params(
            ("gameId" = Id, Path),
            ("ticket" = String, Query),
            ("Upgrade" = inline(WebSocketUpgrade), Header)),
        responses(
            (status = 101, description = "Switching protocols (WebSocket)."),
            (status = 401, response = Problem),
            (status = 410, response = Problem)))]
    fn open_relay() {}

    #[utoipa::path(head, path = "/v1/files/{sha256}", tag = "files", operation_id = "hasFile",
        params(("sha256" = Sha256, Path)),
        responses((status = 200, description = "The server has it."), (status = 404, description = "Not stored.")))]
    fn has_file() {}

    #[utoipa::path(put, path = "/v1/files/{sha256}", tag = "files", operation_id = "uploadFile",
        summary = "Upload a scenario or saved game (content-addressed; the server checks the hash).",
        params(
            ("sha256" = Sha256, Path),
            ("gameId" = Id, Query,
                description = "The game the file belongs to (files live as long as games that use them).")),
        request_body(content = inline(FileBytes), content_type = "application/octet-stream"),
        responses(
            (status = 201, description = "Stored."),
            (status = 413, response = Problem),
            (status = 422, response = Problem)))]
    fn upload_file() {}

    #[utoipa::path(get, path = "/v1/files/{sha256}", tag = "files", operation_id = "downloadFile",
        params(("sha256" = Sha256, Path)),
        responses(
            (status = 200, description = "The file (supports Range).", body = inline(FileBytes),
                content_type = "application/octet-stream"),
            (status = 404, response = Problem)))]
    fn download_file() {}

    #[utoipa::path(get, path = "/v1/events", tag = "events", operation_id = "events",
        summary = "The signed-in client's event stream (server-sent events).",
        description = "One stream per session. Each SSE message has `id` (resume with `Last-Event-ID`), `event` (the \
Event's `type`) and `data` (the Event as JSON). A keep-alive comment is sent every 15 s.",
        params(("Last-Event-ID" = Option<String>, Header, nullable = false)),
        responses(
            (status = 200, description = "The stream.", content_type = "text/event-stream", item_schema = Event),
            (status = 401, response = Problem)))]
    fn events() {}
}
