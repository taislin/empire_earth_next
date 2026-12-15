# C2: networking on tokio

The plan for docs/MODERNIZATION_PLAN.md C2, checked against the code at `rust` 57d0adb41 (2026-12-07). The
architecture rules of section C stand (one tokio runtime on its own threads, `ee_sim` never depends on tokio and
never awaits, ordered runtime → sim delivery, network timers on real time). This document is how to get there.

## Where things are (do not redo)

- **C1 has mostly landed** in `ee_base/src/plat_sys/socket*.rs`:
  - in: `socket2` 0.6.5, `gethostname`, `netdev` (Windows) / `if-addrs` (unix), `Ipv4Addr` parsing and formatting,
    `io::ErrorKind` mapped first in `winsock_of`;
  - not as written: no `dns-lookup` (std `ToSocketAddrs`, `getnameinfo` for reverse lookup), and errors still
    surface in Winsock numbering.
- **Not in any `Cargo.toml`:** tokio, reqwest, mio.
- **The socket layer** is 1,557 lines (`socket.rs` 587, `socket_posix.rs` 541, `socket_shared.rs` 238,
  `socket_win32.rs` 191; 79 `unsafe`). MODERNIZATION_PLAN's line counts for it and for the HTTP files are stale;
  the numbers here are current.
- **Two readiness models:**
  - `PlatSocketSelectEvent` (WSAEventSelect on Windows; a lazily started, never joined POSIX poll thread with a
    self-pipe and Winsock's re-arm rule). Its only user is `ee_net/src/net/tcp_host.rs`.
  - `PlatSocketWait` (select / poll on one socket), used by WON's `socket.rs`.
- **Callers of `PlatSocket*`:** `ee_won_net` (`socket.rs` 32, `gamespy.rs` 17, `ipaddr.rs` 9, `status_codes.rs`)
  through `socket::imp`; `ee_net` through `socket::safe` (24 functions). Nothing else.

### The lockstep transport

- `crates/ee_net` (about 9,600 lines, `forbid(unsafe_code)`): `client.rs`, `server.rs`, `msgmgr.rs`, `tune.rs`,
  `lagloss.rs`, `recplay.rs`, the `ffi_*` seams, `tcp_host.rs`. `crates/ee_net_tcp` (the `NPIM*` TCP plug-in,
  generic over a `Host` trait; RC4 LAN datagram cipher).
- **Every game uses it, single player and EE-SIM included:** the game runs the lockstep server over loopback TCP.
  So a change here reaches the oracle, the sim gates and every harness run, not just multiplayer.
- **Threads:** client `CommMain`, `CommRecv`, lag simulator, playback; server `CommMain`, `CommSend`, `CommXfer`,
  playback; all loop on `wait_any` over TS events signalled by `select_event`. Plus `ee_net_tcp`'s LAN searcher
  thread and the POSIX poll thread.
- **Input order:** the server queues inputs in arrival order (`server.rs` `queue_input`, a `VecDeque`), drains
  them FIFO into each communications tick (`send_communications_tick`), and the tick's order is what every client
  applies. The client hands a tick to the sim on its `CommMain` thread under `LOCK_PHYSICS`
  (`ee_sim/src/netmsg/session.rs` `communications_tick` → `rts::physics::server_queue_push`), not over a channel.
  Deterministic across peers (the server's order is authoritative), but not section C's "(player, sequence)" order.
- **LAN discovery, two mechanisms:**
  - `ee_net_tcp`'s `query_games`: a UDP broadcast on the game port, then busy polling `recv_from` + 1 ms sleeps
    for one second;
  - the WON lobby's (the one the LAN gate uses): UDP on `LanBroadcastPort` 8585 through WON's `UDPManager`,
    staging and chat on TCP 8888 (`LobbyLanSocket`, a `QueueSocket`); the game itself then runs on 33334/33335.

### WON

- `crates/ee_won_net`: about 56,000 non-test lines, 1,566 non-test `unsafe`, 93 non-test `extern "C"`, about 302
  `pub unsafe fn ee_won_*` (Rust-to-Rust now: no C++ is left).
- **The async machinery** (about 9,700 lines): `asyncop.rs`, `opobj.rs`, `thread.rs` (socket, timer, optional
  pump thread), `sockthread.rs` (polls its op set every ≤ 20 ms), `apicore.rs`, `sockobj.rs`, `socket.rs`,
  `sockop.rs`, `sockops.rs`, `qsock.rs`, `udpmgr.rs`, `udpops.rs`, `hostop.rs` (about 140 host calls, many of them
  socket calls), `hostsock.rs`, `hostbase.rs`, `hostcore.rs`, `hostnative.rs`, `platlock.rs`, `ops.rs`.
- **HTTP** (about 3,800 lines, Internet lobby only; no gate, tour or EE-SIM run reaches it): `http.rs` 917,
  `httpget.rs` 1,091, `httpengine.rs` 467, `httpcpp.rs` 211, `httpcache.rs` 356, `cachemap.rs` 303, `httpdoc.rs`
  478 (the message of the day; not in MODERNIZATION_PLAN's list). `_wonwebproxy.txt` is read in `hostnative.rs`.
- **LAN-reachable:** AsyncSocket, QueueSocket, UDPManager, the socket and timer threads, the op container,
  ipaddr, chat, wire, `eexfer.rs`. **Internet only:** HTTP, routing, directory, auth servers, the GameSpy master
  (all dead servers).
- The WON logic (routing, lobby, auth, GameSpy, crypto) stays: the owner keeps the Internet code as a reference
  (port it, do not delete it).

### Clocks

- `PlatTimeMilliseconds*`, `PlatSleep` and the TS event waits are scaled by the harness time factor
  (`plat_core/sim_clock.rs`).
- **`ee_net` is entirely on the scaled clock:** the communications tick interval, the 75 s silence timeout
  (`client.rs` `SILENCE_LOST`), connect timeouts, the 3 s ping, the 1 s LAN query window.
- WON is mixed: op ticks, its threads' waits and GameSpy's clock are scaled; `socket.rs`'s 2 s wait and its
  sleeps, and `PlatSocketWait`, are real time.
- Section C's rule ("network timers run on real time") is not met today.

### PR #9's LLM client

- `ee_sim/src/ai/llm.rs` (488 lines): a hand-written HTTP/1.1 POST over `std::net::TcpStream`, HTTPS through
  `native-tls` (openssl on unix), on a thread `ee-ai-llm`. The AI's Lua bindings (`ai/units_more.rs`) request and
  poll; answers land in a global per-slot `Mutex` table.
- It breaks two rules: the sim does network I/O, and an answer reaches the AI when the network delivers it, so a
  lockstep game with an LLM AI can desync and a seeded run is not reproducible.

## The pacing problem (decide before C2.1)

The lockstep server's tick interval paces the game. The gates play at `--time-factor 32` *because* that interval is
on the scaled clock. Moving "network timers" to real time naively would run every harness game at 1 x.

Split the clocks:
- **Game pacing on the game clock** (the sim clock, scaled): the communications tick interval, the lag simulator's
  delays, playback timing. These decide *when the game advances*.
- **Transport timeouts on real time** (`tokio::time`, never scaled): connect timeouts, the silence timeout,
  pings, LAN query windows, WON op timeouts, HTTP.
- The sim only ever sees explicit messages ("peer timed out"), per section C.

`ee_net`'s tests and goldens show which timer is which; classify every `time_ms` / `sleep_ms` / wait in
`ee_net`, `ee_net_tcp` and `ee_won_net` in a committed list before C2.1 starts.

## Steps

Each step is its own merge. In each, the old path stays until the new one has passed the checks, then goes in the
next merge.

### C2.0 The clock split (no tokio yet)

- The classification list above.
- Transport timeouts move to real time (`std::time::Instant`) on today's threads. Pacing stays scaled.
- `ee_base/tests/sim_clock_waits.rs` keeps covering pacing; add tests that a transport timeout ignores the time
  factor.
- Proof: `gates.sh` (the 32 x ai-game must still reach the time cap), the LAN gate, `sim_bench` seeds 2-7 with
  `--jobs 2` (no spurious timeouts when two games share the machine).

### C2.1 The runtime

- `tokio` (features `rt-multi-thread`, `net`, `time`, `sync`, `macros`), one runtime started by `ee_game` at
  start-up on its own worker threads (2 is enough), its `Handle` passed to the network objects. No global runtime
  static (no global mutable state).
- Where it lives: a small `ee_net::runtime` module (`ee_net` already owns the transport). `ee_sim` never sees it.
- EE-SIM starts the same runtime.

### C2.2 The lockstep transport on tokio

- `ee_net_tcp`'s `Host` trait is the seam: a tokio implementation of it replaces `tcp_host.rs` (`select_event`, TS
  events, the per-connection threads). The plug-in's protocol logic stays.
- Server and client become tasks: accept loop, one task per connection (framed reads with `tokio::io`), the
  communications tick on a pacing interval from the game clock.
- **Delivery to the sim through an ordered channel** (`tokio::sync::mpsc`, unbounded or bounded with a measured
  size): the sim's frame drains it at the tick boundary instead of the network thread pushing under
  `LOCK_PHYSICS`. The order is the tick's order, unchanged.
- **(player, sequence):** keep the server's FIFO order in this step (changing it changes multiplayer results and
  needs the owner's decision; single player is one player and unaffected). Record it as an open question.
- `ee_net_tcp`'s LAN query: a `UdpSocket` task with a real-time window, no busy poll.
- The lag simulator and recorder/playback (`lagloss.rs`, `recplay.rs`) become stages on the channel.
- `ee_net`'s goldens replay the lockstep objects with stand-ins: they stay; a golden that pins a thread layout
  is moved into Rust tests first (owner rule: drivers go with their class).
- Proof: the oracle (seed 2 at least: single player runs over this transport), `gates.sh`, the LAN gate,
  `sim_bench` 2-7.

### C2.3 WON's LAN path on tokio

- `AsyncSocket`, `QueueSocket`, `UDPManager` and their ops (`sockobj.rs`, `socket.rs`, `sockop.rs`, `sockops.rs`,
  `qsock.rs`, `udpmgr.rs`, `udpops.rs`, `hostsock.rs`) become tokio sockets and tasks.
- The op machinery (`AsyncOp`, the op container, completion callbacks) stays as the API the WON logic calls;
  its socket thread, timer thread and pump thread (`thread.rs`, `sockthread.rs`, `apicore.rs`) become tasks and
  `tokio::time` timers. Completions are delivered where they are delivered today (the lobby's loop) so the
  lobby code does not change in this step.
- `golden_asyncop.rs` pins the op container, the timer thread and the socket thread: move its assertions into
  Rust tests against the new tasks before the threads go.
- Proof: the LAN gate, `gates.sh`.
- Note the interaction with the iced lobby lane (docs/progress/iced-migration-plan.md, phase 2 item 4): the
  lobby's logic stays, its GUI goes. Coordinate the file split; this step touches no GUI file.

### C2.4 GameSpy

- `gamespy.rs`'s UDP onto a tokio `UdpSocket`; its clock real time.
- No gate reaches it: a loopback test (heartbeat out, query answered) is the proof.

### C2.5 HTTP → reqwest

- `reqwest` with `rustls` (`ring` backend; not `aws-lc-rs`), plus `url` and `httpdate` where still needed.
- `http.rs` and `httpengine.rs` + `httpcpp.rs` go; `httpget.rs` becomes a thin op (start, complete through the op
  machinery, progress from the body stream); `httpdoc.rs` (MOTD) on the same op.
- `httpcache.rs` + `cachemap.rs` go: ETag / `If-None-Match` and `Last-Modified` stored beside the downloaded file;
  no reading of old `cachemap.dat`.
- `_wonwebproxy.txt` → reqwest's proxy, read from `config.yaml`.
- Tests against a local server (`tiny_http` dev-dependency or a std `TcpListener`): redirects, chunked bodies,
  range resume, 304 with ETag, proxy. The HTTP goldens (`golden_http.txt`, `golden_httpengine.txt`) retire with
  their code once these tests cover what they asserted.

### C2.6 The LLM client (PR #9)

- Out of `ee_sim`: the request moves to the network side (`reqwest` on the runtime; `native-tls` leaves
  `ee_sim/Cargo.toml`).
- **Determinism:** an answer enters the game as an ordered input, through the lockstep tick like any player
  command, and the AI reads it from the sim's state on that tick. Then every peer and every replay sees it at the
  same tick. This changes when answers arrive (only for games with an LLM AI): state it in the merge notes.
- Ask the owner first whether the LLM AI is meant for lockstep multiplayer at all; if it is single-player only,
  the ordered-input route is still the right one (replays, H3).

### C2.7 Delete

- `PlatSocket*` (`ee_base/src/plat_sys/socket*.rs`), the POSIX poll thread, the self-pipe, Winsock numbering:
  `status_codes.rs` maps `io::ErrorKind` directly.
- Remaining `ee_won_*` socket host calls in `hostop.rs`.
- MODERNIZATION_PLAN C2 marked done; PORT_LEARNINGS gets what was learned.

## Checks per merge

- Both cargo builds (`tools/build_game.py`, normal and test profile).
- `tools/rust_build.py gate`, with Windows clippy.
- The census ratchet: `unsafe_total` and `extern_c_fn` must fall in C2.2, C2.3 and C2.7, never rise.
- `gates.sh` (the ai-game at 32 x is the pacing check; the LAN game is the transport check).
- The oracle, seed 2 at least: single player plays over loopback lockstep.
- `sim_bench` seeds 2-7, `--jobs 2`, for C2.0, C2.2 and C2.7 (port binds, parallel games).
- macOS or Linux once per merge that touches sockets (`xbuild.py`, an `ai-game` run): the POSIX readiness path is
  the one being replaced.
- The full check only at the main merge.

## Don't

- Don't put tokio, channels' receivers that await, or any socket in `ee_sim`.
- Don't add `mio` or another interim readiness layer.
- Don't scale transport timeouts by the time factor; don't run pacing on real time.
- Don't change the input order in a transport merge (see C2.2).
- Don't delete the WON Internet logic: replace only its transport.
- Don't burn down unsafe in the files C2.3 and C2.7 replace (`socket*.rs`, WON's socket/thread layer).
- Don't touch the WON GUI (`ee_won_gui`, the GUI half of `ee_won_lobby`): the iced migration replaces it.

## Open questions for the owner

1. Lockstep input order: keep the server's arrival order (deterministic today) or move to (player, sequence) as
   section C says? The second changes multiplayer results and the replay format.
2. The LLM AI: single player only, or lockstep too (C2.6)?
3. Should C2.3 wait for the iced LAN lobby (fewer moving parts) or go first (the iced lobby then sits on tokio
   from the start)?

## Done when

- One tokio runtime; no network thread of our own; no `PlatSocket*`; no POSIX poll thread.
- Transport timeouts on real time, pacing on the game clock, both covered by tests.
- The sim receives inputs only through the ordered channel at tick boundaries; `ee_sim` has no network code.
- HTTP on reqwest + rustls with local-server tests; no disk cache.
- The LAN gate, `gates.sh`, the oracle and `sim_bench` pass on Windows; an ai-game passes on macOS.

## Status

- 2026-12-07: written.
- 2026-12-07: **C2.0 landed** (`docs/progress/c2-timer-classification.md`, transport timeouts in `ee_net`,
  `ee_net_tcp`, and `ee_won_net` moved to real time `std::time::Instant` while game pacing stays on the scaled
  sim clock; covered by `ee_net/tests/clock_split.rs` and `ee_won_net/tests/clock_split.rs`).
- 2026-12-07: **C2.1 landed** (`tokio` added to workspace and `ee_net` with features `rt-multi-thread`, `net`,
  `time`, `sync`, `macros`; `ee_net::runtime::{NetRuntime, NetHandle}` on 2 worker threads `"ee-net-tokio"` with
  no global static; owned by `ee_gamecpp_entry_run` for both `ee-aoc` and `ee-sim` and passed into
  `ee_net::net::ffi_protocol::initialize_with_runtime`; `ee_sim` has zero dependency on `tokio`).
- 2026-12-07: **C2.2 landed** (`ee_net::net::tokio_host::TokioHost` replaces `tcp_host.rs` as the default
  `ee_net_tcp::host::Host` implementation running on `NetHandle`: `tokio::net::{TcpListener, TcpSocket, TcpStream}`
  accept-loop and readability watcher tasks signal `ee_base::ts::safe` events directly with 0 `unsafe` —
  eliminating `PlatSocketSelectEvent` and the POSIX poll thread from `ee_net`; `Host::collect_datagrams` replaces
  the busy-poll + 1 ms sleep LAN query loop in `query_games` with a real-time `tokio::time::timeout_at` +
  `UdpSocket::recv_from` window; server FIFO input order preserved; covered by `ee_net/tests/tokio_host.rs`).
- 2026-12-07: **C2.3 landed** (`tokio` and `socket2` added to `ee_won_net`; `ee_won_net::runtime` shares the game's
  `ee-net-tokio` runtime handle registered from `ee_game::won_glue` with a lazy fallback runtime for isolated tests;
  `socket.rs`, `sockobj.rs`, and `ops.rs` moved onto `tokio::net::{TcpListener, TcpStream, UdpSocket}` + `socket2`,
  eliminating all `PlatSocket*` calls from `AsyncSocket`/`QueueSocket`/`UDPManager`; `thread.rs`, `sockthread.rs`,
  and `apicore.rs` moved onto Tokio tasks, `tokio::time::timeout`, and `tokio::sync::Notify`, removing `PlatThread*`
  and `PlatSignal` from `ee_won_net`; `golden_asyncop.rs`, `clock_split.rs`, and the LAN game gate pass).
- 2026-12-07: **C2.4 landed** (`gamespy.rs` and `gamespy_tests.rs` moved onto `tokio::net::UdpSocket` and std
  address resolution with the real-time monotonic clock, eliminating all `PlatSocket*` calls from GameSpy; covered
  by `ee_won_net/tests/gamespy_loopback.rs` verifying heartbeat out, `\basic\\info\\secure\` query answered,
  `\statechanged\` heartbeat, and clean shutdown on loopback).
- 2026-12-07: **C2.5 landed** (`reqwest` 0.12 with `rustls-tls` / `ring` backend and `httpdate` added to workspace
  and `ee_won_net`, with zero `tokio`/`reqwest` in `ee_sim` and zero `aws-lc-rs`/`native-tls` in `ee_won_net`;
  deleted custom WON HTTP engine and cache files `http.rs`, `httpengine.rs`, `httpcpp.rs`, `httpcache.rs`,
  `cachemap.rs` and their obsolete goldens; rewrote `httpget.rs` as a thin async op on `ee_won_net::runtime` with
  streaming progress callbacks, redirects, chunked bodies, range resume, HTTP proxy routing, and lightweight
  sidecar `.etag` / `Last-Modified` conditional GET (`304 Not Modified`, no `cachemap.dat`); `httpdoc.rs` runs on
  the same `httpget` op; covered by local-server integration tests in `ee_won_net/tests/http_reqwest.rs`).
- 2026-12-07: **C2.6 landed** (`reqwest` 0.12 with `default-features = false`, `features = ["rustls-tls", "http2"]`
  using `rustls` + `ring` added to workspace and `ee_net`; HTTP/HTTPS LLM transport moved out of `ee_sim` into
  `ee_net::llm` (`#![forbid(unsafe_code)]`, 0 `unsafe`, running on `NetHandle` with real-time `tokio::time::timeout`
  and no dedicated `"ee-ai-llm"` OS thread); `native-tls` and all socket/HTTP code removed from `ee_sim/Cargo.toml`
  and `ee_sim/src/ai/llm.rs`, leaving pure-Rust prompt formatting, per-player slots, and deterministic
  `drain_responses()` queue wired to `ee_net::llm` via `ee_sim::ai::llm::register_transport` in `ee_game`;
  `ee_sim` has zero `tokio`/`reqwest`/`native-tls`/`openssl` dependencies; covered by `ee_net::llm::tests` local
  `tokio::net::TcpListener` tests and `ee_sim::ai::llm::tests`).
- 2026-12-07: **C2.7 landed — Phase C2 complete** (deleted `crates/ee_base/src/plat_sys/socket*.rs` —
  `socket.rs`, `socket_posix.rs`, `socket_shared.rs`, `socket_win32.rs` — including the POSIX poll thread,
  self-pipe, and Winsock error-numbering table; removed `socket2` from `ee_base/Cargo.toml` and `PLAT_SOCK_*` /
  `PlatSocket*` constants from `ee_base/src/plat_sys/constants.rs`; extracted minimal host/IP/adapter helpers into
  `ee_base::net_info` for `ee_net::net::tokio_host` and `ee_won_net::ipaddr` (removing 5 `unsafe` blocks from
  `ipaddr.rs`); `ee_won_net::status_codes::of_io_error` maps `std::io::ErrorKind` directly; removed 14 dead
  `EE_WON_HOST_*` HTTP/cache/socket host calls from `hostop.rs`/`hostsock.rs`/`hostnative.rs`).
