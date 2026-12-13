//! The computer players' schedule (was EEArtificialIntelligence.cpp, the AI Thread cluster's round 8): the game's
//! computer players collected after a game is set up, and the physics tick's AI step: the game log's tick, the sim
//! hash (EE_AI_TRACE), the next engine's micro step, then one computer player's Update per interval (1000 ms over
//! the players), timed for the EE-AIPROF lines while the trace is on. A child module of `next_game`. What only C++
//! holds is one `ee_ai_next_host` case each (EE_AI_NEXT_HOST_* from 66).

use super::*;

/// `EEGameLogTick(a)`
pub const EE_AI_NEXT_HOST_GAME_LOG_TICK: i32 = 66;

/// `EEArtificialIntelligence`'s members: the players (`EEComputerPlayer*`), the interval, the next time and player.
#[derive(Debug)]
pub(crate) struct Schedule {
    players: Vec<u64>,
    interval: u32,
    next_time: u32,
    next_player: u32,
}

impl Schedule {
    pub(crate) const fn new() -> Self {
        Self { players: Vec::new(), interval: 1000, next_time: 0, next_player: 0 }
    }
}

/// `CollectComputerPlayers` (after a game is set up): the players' computer players in slot order.
pub fn ee_ai_collect_computer_players() {
    let players: Vec<u64> = crate::ai::ai_world_read(|t| {
        WorldView::global(t).map_or(Vec::new(), |w| {
            (0..w.num_players())
                .filter_map(|i| w.player(i as usize))
                .map(|p| computer(&p))
                .filter(|&c| c != 0)
                .collect()
        })
    });
    crate::ai::ai_world_mut(|w| {
        let s = &mut w.ai_schedule;
        if !players.is_empty() {
            s.interval = 1000 / players.len() as u32;
        }
        s.players = players;
        s.next_player = 0;
        s.next_time = 0;
    });
}

fn computer(p: &PlayerView<'_>) -> u64 {
    p.computer_player_handle()
}

/// `diplo_safe_point`'s resigns (`ai.resign`, diplo.c's `g_resign_queue`): each queued player's own `EEMResign`
/// between simulation steps, then out of the schedule (it is out of the game; its units are gone from under it).
fn resign_queued() {
    for me in crate::ai::resign::take() {
        crate::ai::units_bind::resign_now(CpHandle(me));
        crate::ai::ai_world_mut(|w| w.ai_schedule.players.retain(|&p| p != me));
    }
}

/// `Update` (the physics tick): the queued resigns (diplo.c's safe point), the game log's tick, the sim hash, the
/// micro step, then the computer player whose turn it is.
pub fn ee_ai_update() {
    resign_queued();
    let time = now();
    host(EE_AI_NEXT_HOST_GAME_LOG_TICK, CpHandle::NULL, time as i64, 0, 0);
    let count = crate::ai::ai_world(|w| w.ai_schedule.players.len());
    if crate::ai::personality::trace_hash_on() && count > 0 {
        trace::ee_ai_trace_hash(time);
    }
    ee_ai_next_micro_tick(time);
    let (player, ready) = crate::ai::ai_world(|w| {
        let s = &w.ai_schedule;
        let ready = time >= s.next_time && !s.players.is_empty();
        (s.players.get(s.next_player as usize).copied().unwrap_or(0), ready)
    });
    if !ready {
        return;
    }
    let active = player != 0 && crate::cp::player_game::ctx_of(player).record().mActive;
    if active {
        let me = CpHandle(player);
        if trace_on() {
            // the AI's real-time cost (EE-AIPROF lines; never fed back into the simulation)
            let start = std::time::Instant::now();
            crate::cp::player_game::ee_cp_pl_update(player, time);
            let microseconds = start.elapsed().as_micros() as i64;
            trace::ee_ai_trace_profile(player_id(me), time, microseconds);
        } else {
            crate::cp::player_game::ee_cp_pl_update(player, time);
        }
    }
    crate::ai::ai_world_mut(|w| {
        let s = &mut w.ai_schedule;
        s.next_player += 1;
        if s.next_player as usize == s.players.len() {
            s.next_player = 0;
        }
        s.next_time = s.interval.wrapping_add(time);
    });
}

/// The save's part (EEPWorldHelper: `EE_UNITS_WORLD_AI_SCHEDULE`): the next player and time -> the player count.
pub fn ee_ai_schedule_get(next_player: &mut i64, next_time: &mut i64) -> i64 {
    crate::ai::ai_world(|w| {
        let s = &w.ai_schedule;
        *next_player = s.next_player as i64;
        *next_time = s.next_time as i64;
        s.players.len() as i64
    })
}

/// A load's schedule (`EE_UNITS_WORLD_AI_SET_SCHEDULE`) -> 0.
pub fn ee_ai_schedule_set(next_player: i64, next_time: i64) -> i64 {
    crate::ai::ai_world_mut(|w| {
        let s = &mut w.ai_schedule;
        s.next_player = next_player as u32;
        s.next_time = next_time as u32;
    });
    0
}
