# The lobby protocol: one HTTPS service in place of WON

A plan for MODERNIZATION_PLAN H5 ("our own servers in place of WON's", the "modernized protocol" the iced plan's
Internet screens wait for). Draft, 2026-12-07. The API is specified in [../lobby/openapi.yaml](../lobby/openapi.yaml).

## Status

- **P0 done (2026-12-09, branch `lobby-p0`).** The crate `crates/ee_lobby_api` (no game crate, no networking, no
  `unsafe`: `unsafe_code = "forbid"` in its `[lints]`):
  - `account`, `info`, `lobby`, `game`, `event`, `problem`: the serde types of every operation, camelCase on the wire;
    `Id` and `Sha256` are validated newtypes; request bodies implement `Validate` (the spec's lengths, ranges and
    patterns, `validate::limits` and `validate::patterns`); passwords and tokens print as `***` in `Debug`.
  - `SignIn` (tagged by `grant`) and `Event` (tagged by `type`, `Event::name` is the SSE `event` field) are serde
    internally tagged enums of named structs; `patch` has RFC 7396 merge patch and the nullable patch field.
  - `relay`: the frame codec (`[u8 channel][u16 peer, big-endian][payload]`, payload at most 64 KiB), channels
    game/transfer/control, and the JSON control messages `peerJoined`/`peerLeft`/`keepAlive` (the frame's peer is the
    peer the message is about).
  - `config`: the `lobby` block of `config.yaml` (`server`, `allow_insecure_loopback`, `ca_file`) with its defaults
    (LAN only) and checks: https only; http only to 127.0.0.0/8 or ::1 and only when allowed (a name such as
    `localhost` is not trusted); no credentials, query or fragment. Not yet wired into the game's settings store (P2).
  - `openapi`: the document derived with utoipa 6; `tests/openapi_spec.rs` compares it with `docs/lobby/openapi.yaml`
    as values and lists every difference; `tests/constraints.rs` keeps the schema's literal limits equal to the code's;
    `cargo run -q -p ee_lobby_api --example openapi` prints the derived document.
- **What changed in the spec** (to match good Rust types; the intent is kept):
  - OpenAPI 3.2.0 (the draft already used 3.2's `itemSchema` for the event stream); `info.summary` folded into the
    description (utoipa has no `summary` there).
  - Path parameters are per operation; `components/parameters` is gone.
  - Inline schemas became named components: `ProblemCode`, `NewsItem`, `ReportReason`, `ChatScope`, `GameMode`,
    `RemovalReason`, `SessionEndReason`, `SetReady` (the ready body), `GameChatText` (was `allOf` `ChatText` +
    `teamOnly`), `SignIn` (the session body), `Sha256` (also `GameSettings.file`), and `RelayControl` (new, the
    control messages). `PasswordOnly` is `JoinRoom`.
  - `Event` is a `oneOf` of named variant schemas (`ChatEvent` ... `SessionEndedEvent`) with a discriminator mapping,
    as `SignIn` is for `PasswordGrant`/`RefreshGrant`; single-value `enum` in place of `const` (the tags, the
    `Upgrade` header).
  - `Launch.hostPeer` (always 0) is gone: `peer` 0 is the host (`relay::HOST_PEER`).
  - Integers carry their format (`int32`, `int64` for `revision`) and `minimum: 0`; `Problem.status` is 400..599;
    `Slot.index` is 0..15 like the slot path parameter; emails have `maxLength: 254`; `flags` has `propertyNames`;
    `joinRoom`'s optional body is `JoinRoom` or null.
  - Every schema has a description; the relay's description gives the payload limit and the control messages.
- Next: the owner's review of the spec, then P1.

## Goal

Internet play through one central service, reached only over HTTPS:
- **Everything over HTTPS.** Accounts, the lobby (rooms, chat, presence, friends), the game list, staging, file
  transfer, and the game's own lockstep traffic, which goes through the server's relay over a WebSocket on the same
  HTTPS origin (`wss://`). No other ports, no port forwarding, no NAT traversal: a player behind any NAT or proxy that
  allows HTTPS can play.
- **Configurable.** The server's URL is a setting (`config.yaml` `lobby.server`), so anyone can run their own; the
  server is open source in this repository and runs as one binary (or one container).
- **LAN play is unchanged.** The LAN lobby (UDP discovery, the TCP lockstep on 33334/33335) stays as it is; this plan
  only replaces the Internet path.

## Where things are

- The WON Internet stack (`ee_won_net`: routing, directory, auth, GameSpy, the HTTP client now on reqwest + rustls;
  `ee_won_lobby`'s Internet screens and logic) talks to servers that no longer exist. The owner keeps that code as a
  reference (memory: "WON Internet code: port, not delete"); this plan replaces its use, not the code.
- Networking is on tokio (C2 done): one runtime in `ee_net`, `reqwest` with `rustls` (`ring`), transport timeouts on
  real time, pacing on the game clock, inputs reach the sim through an ordered channel at tick boundaries.
- The lockstep transport (`ee_net` client/server, the `ee_net_tcp` plug-in) is peer-hosted: the host runs the
  lockstep server, the others connect to it over TCP. A whole tick's inputs are ordered by the server (arrival order;
  C2's open question on (player, sequence) order still stands).
- The iced Internet screens (`won_internet`, `won_dialogs`, `won_staging`) exist behind switches, wired to the WON
  logic; their parity with the original screens is still open (iced-followup.md). Their look stays the original's
  (owner rule); only what they talk to changes.
- Identity checks: the lobby compares a commit and a data sum (MODERNIZATION_PLAN G7/G8).

## Design

### Shape of the API

- **REST over HTTPS** for every action (`POST`/`PUT`/`DELETE`, JSON). Versioned paths (`/v1/...`).
- **Server-sent events** (`GET /v1/events`, `text/event-stream`) for everything pushed: chat lines, presence, room
  and game-list changes, the staging room's state, invites, the launch. One stream per signed-in client, resumable
  with `Last-Event-ID`. SSE is plain HTTPS, works through proxies, and reqwest reads it as a body stream.
- **The relay** (`GET /v1/games/{gameId}/relay`, upgraded to a WebSocket): carries the lockstep traffic during a
  game (below). OpenAPI cannot describe the frames; the spec documents the endpoint and the frame format is defined
  in this plan and in the shared types crate.
- **Errors**: RFC 9457 problem details (`application/problem+json`) with a stable `code` the client maps to the
  screens' messages (translated through the lobby string tables).
- **Spec and code stay one**: the request and response types live in a shared crate (`ee_lobby_api`, serde types),
  the crate derives the OpenAPI document from them (`utoipa`), and a test fails when the committed
  `docs/lobby/openapi.yaml` differs from the derived one.

### Accounts and sessions

- Username + password accounts (argon2id on the server), optional email (only for password reset), a terms-of-use
  acceptance the server records. No CD keys (no retail compatibility).
- `POST /v1/session` returns a short-lived access token (bearer, ~15 min) and a refresh token (rotating, ~30 days,
  stored in the user's profile folder; "remember password" stores only the refresh token, never the password).
- Guest play is an open question for the owner (see below).

### The lobby

- **Rooms**: listed, joined, created (optional password), left. A room has members and a chat. Presence (online, in
  room, in staging, in game) is pushed as events.
- **Chat**: room chat, whispers, friends, ignore (client- and server-side), server announcements. Length and rate
  limits on the server.
- **Server info**: MOTD, news, terms of use, the minimum client version, the server's name.

### Games: list, staging, launch

- A game is created by its host with its name, an optional password, the settings the staging room shows (map type
  and size, epochs, resources, variant, difficulty, speed, unit limit, wonders, flags), and its identity (build
  commit, data sum, mod set when H7 lands).
- **The game list** (`GET /v1/games`, filtered by status, room, text; updates pushed as events) shows name, players,
  skill, status and the relay round trip (the "ping" column: measured to the server, which is where the traffic goes).
- **Joining** checks the password and the identity (build and data must match the host's; the server refuses with a
  problem code the screen explains). Kick and ban are the host's.
- **Staging** is server-held state: slots (human, computer with difficulty, closed, open, observer), teams, colours,
  ready flags, settings, chat. Every change is a `PATCH`/`POST` from the client allowed to make it (the host for
  settings and other slots, each player for their own slot), and the new state is pushed to everyone in the game.
- **Files** (scenarios, saved games): content-addressed by SHA-256. The host uploads (`PUT /v1/files/{sha256}`), the
  joiners download (`GET`) what they lack; the staging room shows the transfer state. Size limits per file.
- **Launch**: the host starts; the server checks that everyone is ready, moves the game to `in_progress`, and sends
  each player a `launch` event with a relay ticket.

### The relay (the game's traffic over HTTPS)

- Each player opens `wss://<server>/v1/games/{gameId}/relay` with its ticket. The server is a **tunnel, not a game
  host**: it carries the existing `ee_net` lockstep byte streams unchanged between the host's lockstep server and each
  client, so the lockstep protocol, its ordering and its determinism do not change.
- Frames: binary WebSocket messages, `[u8 channel][u16 peer][payload]`; channel 0 game (33334's stream), 1 transfer
  (33335's stream), 2 control (peer joined/left, keep-alive). The host's relay connection carries every peer's
  streams multiplexed by `peer`; a client's carries only its own.
- On the client, the relay is a new implementation of `ee_net_tcp`'s `Host` trait (the seam C2.2 created): the plug-in
  and the lockstep code above it see sockets as before. The host's lockstep server accepts relay peers as if they were
  TCP connections.
- Latency: one extra hop through the server. The tick interval and the lag tuning (`tune.rs`) already absorb
  Internet latency; measure in the gate below. A direct peer path (host reachable) can be added later as an option;
  it is not part of "everything over HTTPS".
- Later (H4, H6): rejoin a running game, or the server hosting the lockstep itself (EE-SIM as host) — the relay is the
  place they plug in.

### Configuration (`config.yaml`)

```yaml
lobby:
  server: https://lobby.example.org     # the service; empty: no Internet play (LAN only)
  allow_insecure_loopback: false        # http:// only for 127.0.0.1/::1 (tests, local servers)
  ca_file: ""                           # an extra CA (a self-hosted server with a private CA)
```

TLS is always on except for loopback when allowed. The client sends a `User-Agent` with the game's version and
nothing that identifies the player beyond the account.

### The server (`crates/ee_lobby_server`, one binary)

- Rust, `axum` on tokio, the same `ee_lobby_api` types. Storage: SQLite by default (one file), PostgreSQL optional.
- In-memory state for rooms, presence, staging and the relay; durable state for accounts, bans, files' metadata.
- Rate limits per account and per address; size limits on every body; problem codes for every refusal.
- Ops: a health endpoint, structured logs (`tracing`), metrics (Prometheus text), a container image, a sample
  reverse-proxy config. TLS terminated by the server (rustls) or by a reverse proxy.

## Phases

Each phase is its own merge, with tests; nothing changes LAN play.

1. **P0, the contract** (done, see Status). `ee_lobby_api` (types, problem codes, event and relay frame types), the
   derived OpenAPI checked against `docs/lobby/openapi.yaml`, the configuration keys. Review the spec with the owner
   before P1.
2. **P1, the server, lobby part.** Accounts, sessions, server info, rooms, chat, presence, friends/ignore, the event
   stream, the game list. Integration tests in-process (axum + a test client).
3. **P2, the client.** `ee_net::lobby`: an async client on the existing runtime (reqwest + rustls), the event stream
   with resume, token refresh, a typed lobby model the UI reads, delivered to the UI thread through a channel. Tests
   against the in-process server.
4. **P3, the screens.** The iced Internet screens on the new client (login, create account, terms, rooms, chat, game
   list, host and join), keeping the original screens' look (the parity gate applies). The WON Internet path is no
   longer reached from the menus; its code stays (owner's decision).
5. **P4, staging and files.** Server-held staging, the iced staging screen on it, content-addressed files.
6. **P5, the relay and the launch.** The relay endpoint, the relay `Host` implementation, launch tickets; the first
   Internet game end to end.
7. **P6, hardening.** Identity checks (G7/G8, and the mod set with H7), rate limits, moderation (reports, bans),
   reconnect of the event stream and the relay within a game's timeout, the server's ops pieces.
8. **P7, a deployment.** Owner's call: who runs the default server, under which domain.

## Gates

- Unit and integration tests for every endpoint (the server in-process) and for the client against it.
- A spec check: the derived OpenAPI equals the committed one.
- **An Internet game gate** (`tools/harness/internet_game.py`, like `lan_game.py`): starts a local server on
  loopback (`allow_insecure_loopback`, or a test CA), two game instances sign in, chat, the host creates a game, the
  joiner finds and joins it, both ready, the host launches, 60 s of play through the relay. It joins `gates.sh` once
  P5 lands.
- `sim_bench` and the oracle unchanged (the relay is a transport: the sim must not see it).
- macOS and Linux runs of the gate (the client is cross-platform; cross-platform play itself needs MODERNIZATION_PLAN
  G10 first).

## Don't

- Don't change the lockstep protocol or the sim for this: the relay carries the existing streams.
- Don't put networking in `ee_sim`.
- Don't send anything that identifies the player except the account; don't log passwords or tokens.
- Don't delete the WON Internet code (owner's decision); stop reaching it from the menus.
- Don't change the Internet screens' look: they keep the original's (iced parity rule).

## Open questions for the owner

1. Accounts only, or also guest play (a name without an account, no friends or bans)?
2. Who runs the default server, and is its URL in the shipped `config.yaml` or empty by default?
3. Email for password reset: wanted, or no email at all (then a lost password is a lost account)?
4. Skill: keep the original's self-reported skill level column, or add rankings (a ladder) later?
5. The ping column: the round trip to the relay (what the traffic actually pays), or leave it out?
6. A direct peer-to-peer path as an option when the host is reachable, or strictly everything through the relay?
7. Lockstep input order (C2's open question): the relay keeps the host's arrival order; change it here or not?
8. Data retention: how long the server keeps accounts without logins, chat (not stored by default), files.
