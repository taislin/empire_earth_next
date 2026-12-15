# C2.0 Timer Classification

Exhaustive audit of every clock read, sleep, and timed wait in `crates/ee_net/`, `crates/ee_net_tcp/`, and `crates/ee_won_net/`, prepared for Step C2.0 of `docs/progress/c2-tokio-plan.md` (base `3ebc04263`).

Each call site is classified into one of:

- **Game pacing (stays on scaled sim clock):** decides when the simulation advances, replays messages, simulates network lag, or throttles player inputs per game-second. Must scale with `PlatSimSetTimeFactor` so accelerated harness games (`--time-factor 32`) run at full speed.
- **Transport timeout (moves to real time `std::time::Instant`):** network connect/silence/reconnect/S2AW timeouts, keepalive pings, RTT measurement, LAN query windows, file-transfer pumps, WON async-op timeouts and thread waits, GameSpy heartbeat/query timing, HTTP timeouts. Never scaled by the harness time factor.
- **Unscaled / non-timeout (already real time, wall clock, infinite wait, or diagnostic):** infinite synchronization waits (`WAIT_INFINITE` / `0` poll), `SystemTime` wall-clock certificate/cache expiry, `PlatSocketWait` (OS `poll`/`select` on real time), or diagnostic `PerfTimer`.

## Summary Counts

| Crate | Game pacing (scaled) | Transport timeout (real time) | Already real-time / wall-clock / infinite |
|---|---:|---:|---:|
| `crates/ee_net` | 15 | 18 | 6 |
| `crates/ee_net_tcp` | 0 | 4 | 1 |
| `crates/ee_won_net` | 0 | 17 | 13 |
| **Total** | **15** | **39** | **20** |

---

## 1. `crates/ee_net`

### Game pacing (stays on scaled sim clock) — 15 sites

| File & Line | Call | Purpose |
|---|---|---|
| `src/net/server.rs:1530` | `self.host.time()` | `CommSend` (`send_thread`) initial `last_time` for communications tick cadence |
| `src/net/server.rs:1536` | `self.host.wait_any(&events, timeout)` | `CommSend` wait for next communications tick interval (paces the game) |
| `src/net/server.rs:1537` | `self.host.time()` | `CommSend` tick drift calculation (`last_time - now + send_interval`) |
| `src/net/client.rs:863` | `self.host.time()` | `process_user_input`: 10 inputs per game-second player input throttle |
| `src/net/lagloss.rs:52` | `host.time()` | `NELagLossSimulator::new` PRNG seed |
| `src/net/lagloss.rs:199` | `self.host.event_wait(queue_changed, timeout)` | `CommLagLoss` (`lag_thread`) wait until next lagged message release time |
| `src/net/lagloss.rs:217` | `self.host.time()` | `CommLagLoss` remaining delay until next queued message release |
| `src/net/lagloss.rs:240` | `self.host.time()` | `NELagLossSimulator::process` fixed lag release timestamp |
| `src/net/lagloss.rs:248` | `self.host.time()` | `NELagLossSimulator::process` random-range lag release timestamp |
| `src/net/recplay.rs:111` | `self.host.time()` | `CommRecPlay` (`playback_thread`) playback start timestamp |
| `src/net/recplay.rs:143` | `self.host.time()` | `CommRecPlay` message replay delay calculation |
| `src/net/recplay.rs:151,156,161` | `self.host.event_wait(..., 10)` | `CommRecPlay` 10 ms replay delay polling slices (quit / slow / normal toggles) |
| `src/net/recplay.rs:182` | `self.host.time()` | `NERecordPlayback::process` recording message timestamp |
| `src/net/recplay.rs:218` | `self.host.time()` | `record_mode_file` recording header start timestamp |
| `src/net/recplay.rs:228` | `self.host.time()` | `record_mode_network` recording start timestamp |

### Transport timeouts (moves to real time `std::time::Instant`) — 18 sites

| File & Line | Call | Purpose |
|---|---|---|
| `src/net/client.rs:628` | `self.host.wait_any_real(&events, timeout)` | `CommMain` connect timeout (10 s initial, 5 s retry) |
| `src/net/client.rs:706` | `self.host.real_time()` | `CommRecv` loop start timestamp read (trace-compatible) |
| `src/net/client.rs:707` | `self.host.wait_any_real(&events, timeout)` | `CommRecv` silence detection wait (`SILENCE_STEP` = 10 s, `SILENCE_LOST` = 75 s) |
| `src/net/client.rs:732` | `self.host.real_time()` | `CommRecv` reset `last_time` on packet receipt |
| `src/net/client.rs:737-738` | `self.host.real_time()` | `CommRecv` remaining silence step after empty read |
| `src/net/client.rs:826` | `self.host.real_time()` | `CommRecv` timestamp read on connection-lost transition |
| `src/net/client.rs:836` | `self.host.real_time()` | `CommRecv` reset `last_time` after silence step warning/timeout |
| `src/net/server.rs:211` | `EeNetMmOp::Time => s.host.real_time()` | `NEMessageManager` clock (feeds RTT & xfer progress below) |
| `src/net/server.rs:654` | `s.host.real_time()` | `NESynchronousServer` `application_start_time` |
| `src/net/server.rs:1189-1190` | `self.host.real_time()` | `send_communications_tick` 3 s keepalive ping interval (`MSG_PLAYER_CONNECTION_CHECK`) |
| `src/net/server.rs:1376` | `self.host.wait_any_real(&events, timeout)` | Server `CommMain` S2AW timeout & 20 s reconnect wait |
| `src/net/server.rs:1422,1434,1441,1452,1486,1495,1499` | `self.host.real_time()` | Server `CommMain` S2AW deadline/retry & reconnect wait deadlines (20 s / 3 s migrated) |
| `src/net/server.rs:1596` | `self.host.wait_any_real(&events, timeout)` | Server `CommXfer` 500 ms file-transfer pump interval |
| `src/net/server.rs:1613` | `self.host.sleep_real(1)` | Server `CommXfer` 1 ms yield between transfer pumps |
| `src/net/msgmgr.rs:356` | `self.host.time()` (via `EeNetMmOp::Time`) | Client RTT calculation (`now - time_sent`) |
| `src/net/msgmgr.rs:503,505` | `self.host.time()` (via `EeNetMmOp::Time`) | File-transfer progress notification throttle (2 s) |
| `src/net/msgmgr.rs:653` | `self.host.time()` (via `EeNetMmOp::Time`) | Guaranteed message `time_sent` timestamp for RTT |
| `src/net/tcp_host.rs:111-116` | `PlatHost::sleep_ms` / `PlatHost::time_ms` | `ee_net_tcp::Host` real-time sleep & clock backing LAN discovery and xfer retries |

### Unscaled / infinite waits (no change needed) — 6 groups

| File & Line | Call | Purpose |
|---|---|---|
| `src/net/client.rs:484,486,502,503,710` | `event_wait(..., WAIT_INFINITE)` | Thread start/stop/handshake barriers |
| `src/net/server.rs:838,840,1301,1302,1303,1318` | `event_wait(..., WAIT_INFINITE)` | Thread start/stop barriers |
| `src/net/lagloss.rs:148,161` | `event_wait(..., WAIT_INFINITE)` | Lag thread start/stop barriers |
| `src/net/lagloss.rs:202` | `event_wait(thread_exit, 0)` | Non-blocking 0 ms exit poll |
| `src/net/recplay.rs:99` | `event_wait(exiting, 0)` | Non-blocking 0 ms completion poll |
| `src/net/recplay.rs:270` | `event_wait(exiting, WAIT_INFINITE)` | Playback thread stop barrier |

*(Plumbing helpers in `src/net/native.rs`, `src/net/ffi.rs`, `src/net/ffi_client.rs`, `src/net/ffi_server.rs`, `src/net/qhost.rs` dispatch to either the scaled or real-time primitives according to the caller classification above.)*

---

## 2. `crates/ee_net_tcp`

### Game pacing (stays on scaled sim clock) — 0 sites

None. `ee_net_tcp` is a pure transport plug-in.

### Transport timeouts (moves to real time `std::time::Instant`) — 4 sites

All four go through `ee_net_tcp::Host::{time_ms, sleep_ms}`, implemented by `ee_net::net::tcp_host::PlatHost` on real time (`Instant` / `std::thread::sleep`):

| File & Line | Call | Purpose |
|---|---|---|
| `src/plugin.rs:188` | `self.host.time_ms()` | RC4 LAN datagram cipher PRNG seed |
| `src/plugin.rs:877` | `self.host.sleep_ms(1)` | `xfer_send_to` `EWOULDBLOCK` 1 ms retry backoff |
| `src/plugin.rs:924-925` | `self.host.time_ms()` | `query_games_with` 1 s LAN discovery response window |
| `src/plugin.rs:945` | `self.host.sleep_ms(1)` | `query_games_with` 1 ms non-blocking `recv_from` poll sleep |

### Already real-time — 1 site

| File & Line | Call | Purpose |
|---|---|---|
| `src/plugin.rs:965` | `inbox.recv_timeout(Duration::from_millis(50))` | Background LAN searcher thread cadence (`std::sync::mpsc`) |

---

## 3. `crates/ee_won_net`

### Game pacing (stays on scaled sim clock) — 0 sites

None. `ee_won_net` is entirely lobby/online/LAN transport and protocol machinery.

### Transport timeouts (moves to real time `std::time::Instant`) — 17 entries

All WON tick reads flow through `ops::tick()` (moved from `PlatTimeMilliseconds64` to monotonic `std::time::Instant`) and all WON thread signal waits flow through `PlatSignal::wait` (moved to an unscaled `Instant`-bounded wait):

| File & Line | Call | Purpose |
|---|---|---|
| `src/ops.rs:18-20` | `ops::tick()` | Core WON millisecond clock (`WONTickCount`) |
| `src/ops.rs:126,135,147,159` | `timing.time_left(tick())` | Blocking socket send/recv-line op timeout tracking |
| `src/opobj.rs:435,459,469,474` | `ops::tick()` | `AsyncOp::Run`, `RunAsTimer`, `TimeLeft`, `RealTimeLeft` |
| `src/sockops.rs:399,538,602,735` | `timing.time_left(ops::tick())` | `ConnectOp`, `SendBytesOp`, `RecvBytesOp`, `RecvMsgOp`, `AcceptOp` deadlines |
| `src/thread.rs:157` | `self.signal.wait(milliseconds)` | `EeWonThread::wait` (socket thread ≤ 20 ms poll wait, timer thread next-deadline wait) |
| `src/thread.rs:271,293,337` | `ops::tick()` | `TimerThread` op queue deadline insertion and pump |
| `src/thread.rs:473,476,491` | `ops::tick()`, `self.signal.wait(wait)` | `PumpThread` wait budget and loop exit |
| `src/apicore.rs:149,164` | `ee_won_tick()` (`ops::tick()`) | `WONAPICore::Pump` time-bounded pump budget |
| `src/ffi_net.rs:69-70` | `ee_won_tick()` (`ops::tick()`) | Public WON tick entry point |
| `src/hostnative.rs:294` | `EE_WON_HOST_TICK` -> `ops::tick()` | Host tick dispatch for WON ops |
| `src/hostop.rs:582-583` | `HostOp::tick()` -> `EE_WON_HOST_TICK` | Op host tick helper |
| `src/multiping.rs:144,165,203,232` | `h.tick()` | `MultiPingOp` server ping RTT and timeout tracking |
| `src/reqhost.rs:126,132` | `c.h.tick()` | `ServerRequestOp` routing/directory server request timeouts |
| `src/gamespy.rs:57-63` | `gamespy::current_time()` -> `ops::tick()` | GameSpy millisecond clock (`GetTickCount`) |
| `src/gamespy.rs:158` | `current_time()` | GameSpy PRNG seed |
| `src/gamespy.rs:491,520` | `current_time()` | GameSpy master server heartbeat interval tracking |
| `src/platlock.rs:93-96` | `PlatSignal::wait(milliseconds)` | Underlying event wait for WON socket/timer/pump threads (unscaled `Instant` deadline) |

### Already real-time / wall-clock / infinite / diagnostic — 13 entries

| File & Line | Call | Purpose |
|---|---|---|
| `src/socket.rs:108,118` | `PlatSocketWait` | OS `poll`/`select` socket readiness wait (already real time) |
| `src/gamespy.rs:67` | `std::thread::sleep` | GameSpy `msleep` (already real time) |
| `src/gamespy.rs:475` | `PlatSocketWait(..., 0)` | Non-blocking 0 ms UDP poll |
| `src/gamespy.rs:929` | `SystemTime::now()` | Wall-clock Unix timestamp |
| `src/thread.rs:171` | `PlatThreadWait(..., PLAT_WAIT_INFINITE)` | Infinite thread join on shutdown |
| `src/peerobj.rs:32-33` | `SystemTime::now()` | Peer certificate/session Unix epoch expiry |
| `src/hostnative.rs:67,300` | `SystemTime::now()` (`EE_WON_HOST_TIME`) | Wall-clock Unix time for auth/HTTP |
| `src/httpcpp.rs:146-147` | `SystemTime::now()` | `HttpEngine` wall-clock time (HTTP cache/header expiry) |
| `src/httpcache.rs:77-78` | `SystemTime::now()` | HTTP disk cache access/expiry timestamps |
| `src/socket.rs:53` | `SystemTime::now()` | Socket close/last-activity wall-clock seconds |
| `src/random.rs:126-127` | `SystemTime::now()`, `Instant::now()` | Crypto PRNG entropy gathering |
| `src/perftimer.rs:101,104` | `PlatCounterTicks` / `PlatCounterFrequency` | Diagnostic `PerfTimer` (non-transport profiling utility) |
| `src/debug.rs:56` | `PlatGetLocalTime` | Log line wall-clock formatting (never scaled) |
