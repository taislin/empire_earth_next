//! The computer players' schedule (was EEArtificialIntelligence.cpp, the AI Thread cluster's round 8): the game's
//! computer players collected after a game is set up, and the physics tick's AI step: the game log's tick, the sim
//! hash (EE_AI_TRACE), the next engine's micro step, then one computer player's Update per interval (1000 ms over
//! the players), timed for the EE-AIPROF lines while the trace is on. A child module of `next_game`.

use super::*;
use crate::cp::player_game::ScheduledPlayer;
use crate::units::player_native::PlayerMutation;
use crate::units::world_save::SavedSchedule;
use std::panic::Location;

/// `EEArtificialIntelligence`'s members: the players (`EEComputerPlayer*`), the interval, the next time and player.
#[derive(Debug)]
pub(crate) struct Schedule {
    players: Vec<u64>,
    interval: u32,
    cursor: SavedSchedule,
}

impl Schedule {
    pub(crate) const fn new() -> Self {
        Self { players: Vec::new(), interval: 1000, cursor: SavedSchedule { next_time: 0, next_player: 0 } }
    }
}

/// Collect computer players in slot order after the game is set up.
pub fn collect_computer_players(world: &mut crate::World) {
    let players = crate::ai::next_sync::computer_players(WorldView::from_world(world));
    let schedule = &mut world.ai_schedule;
    if !players.is_empty() {
        schedule.interval = 1000 / players.len() as u32;
    }
    schedule.players = players;
    schedule.cursor = SavedSchedule::default();
}

enum Work {
    Restore(MicroDeadline),
    Run(CpHandle, LuaHost),
    Strategy(u64, Option<ScheduledPlayer>),
}

/// Advance as many seats as possible without entering the host. Lua callbacks
/// can replace the VM, its units or another seat, so never scan ahead of one.
struct NextSeat<'a> {
    time: u32,
    scan: &'a mut crate::ai::units_bind::MicroScan,
    pending: Option<MicroDeadline>,
}

impl PlayerMutation for NextSeat<'_> {
    type Output = Option<Work>;
    fn apply_in(self, w: &mut crate::World) -> Self::Output {
        let live = |w: &mut crate::World, cp: CpHandle| {
            let player = w.player_by_handle_mut(cp.0).expect("registered player");
            LiveNext::ensure_in(&mut player.computer_mut().expect("computer player").objects)
        };
        if let Some(cp) = self.pending.and_then(|deadline| deadline.apply(w)) {
            if let Some(lua) = live(w, cp).apply(|s| s.lua.take()) {
                return Some(Work::Run(cp, lua));
            }
        }
        while let Some(deadline) = self.scan.next(w, self.time as i32) {
            let state = live(w, deadline.player);
            match state.apply(|s| micro_vm(s, deadline.due)) {
                MicroVm::Wait => continue,
                MicroVm::Restore => return Some(Work::Restore(deadline)),
                MicroVm::Ready => {
                    if let Some(cp) = deadline.apply(w) {
                        let lua = live(w, cp).apply(|s| s.lua.take()).expect("ready micro VM");
                        return Some(Work::Run(cp, lua));
                    }
                }
            }
        }
        let s = &w.ai_schedule;
        if self.time < s.cursor.next_time || s.players.is_empty() {
            return None;
        }
        let player = s.players.get(s.cursor.next_player as usize).copied().unwrap_or(0);
        Some(Work::Strategy(player, ScheduledPlayer::active_in(w, player)))
    }
}

/// One game-log tick. Unit checksums must precede the physics counter sample.
pub struct Tick {
    time: u32,
    session: Arc<Session>,
}

impl Tick {
    /// A restored player may have a micro step before the first scheduled strategy update.
    /// Leave the game catalog unloaded when there is no computer player at all.
    pub fn begin(owner: &dyn crate::world::game_hooks::GameWorld, time: u32, log: bool, inputs: &i32) -> Option<Self> {
        let mut sample = None;
        owner.read(Location::caller(), &mut |world| sample = trace::tick_in(world, time, log, inputs));
        let (tick, line) = sample?;
        if let Some(line) = line {
            debug_out(&cstr(line.as_bytes()));
        }
        Some(tick)
    }

    /// A scheduled player can be temporarily absent from the live slots.
    /// Conversely a restored micro script may need work before collection.
    pub(super) fn start_in(w: &crate::World, time: u32, log: bool) -> Option<(Self, bool)> {
        let session = &w.ai_session;
        if log {
            crate::ai::personality::set_trace_on(session);
        }
        let scheduled = !w.ai_schedule.players.is_empty();
        if !scheduled && !w.players().any(|(_, player)| player.computer().is_some()) {
            return None;
        }
        let trace_hash = scheduled && crate::ai::personality::trace_hash_on(session);
        Some((Self { time, session: session.clone() }, trace_hash))
    }

    /// Advance micro scripts, then prepare this interval's player, if due.
    pub fn prepare<T: FnOnce() -> i64>(
        self,
        scripts: ScriptInputs<'_>,
        start_profile: impl FnOnce() -> T,
    ) -> Option<Turn<'_, T>> {
        let Self { time, session } = self;
        let mut scan = crate::ai::units_bind::MicroScan::new();
        let mut pending = None;
        let (player, seat) = loop {
            let mut work = None;
            scripts.owner.write(Location::caller(), &mut |world| {
                work = NextSeat { time, scan: &mut scan, pending: pending.take() }.apply_in(world);
            });
            pending = match work? {
                Work::Restore(deadline) => ee_ai_next_prepare(&session, deadline.player, scripts).then_some(deadline),
                Work::Run(cp, lua) => micro_script(&session, time, cp, lua),
                Work::Strategy(player, seat) => break (player, seat),
            }
        };
        let profile = (seat.is_some() && trace_on(&session)).then(start_profile);
        let update = seat.map(|seat| crate::cp::player_game::Update::prepare(seat, scripts));
        Some(Turn { time, session, player: CpHandle(player), profile, update, scripts })
    }
}

/// A scheduled turn, including inactive players whose slot still advances.
#[must_use = "finish the scheduled turn after loading any selected civilization"]
pub struct Turn<'a, T> {
    time: u32,
    session: Arc<Session>,
    player: CpHandle,
    profile: Option<T>,
    update: Option<crate::cp::player_game::Update>,
    scripts: ScriptInputs<'a>,
}

pub(crate) struct FinishSeat {
    pub(crate) clear_kills: Option<u64>,
    pub(crate) time: u32,
}

impl PlayerMutation for FinishSeat {
    type Output = ();
    fn apply_in(self, w: &mut crate::World) {
        let schedule = &w.ai_schedule;
        let (cursor, seats, interval) = (schedule.cursor, schedule.players.len(), schedule.interval);
        let active = self.clear_kills.map(|player| {
            let p = w.player_by_handle_mut(player).expect("registered player");
            &mut p.computer_mut().expect("computer player").fields
        });
        w.ai_schedule.cursor = crate::cp::player_ops::finish_turn(active, cursor, seats, interval, self.time);
    }
}

impl<T: FnOnce() -> i64> Turn<'_, T> {
    pub fn civilization_file(&self) -> Option<(u64, &'static [u8])> {
        self.update.as_ref()?.civilization_file()
    }

    pub fn finish(self) {
        let Self { time, session, player, profile, update, scripts } = self;
        if let Some(update) = update {
            update.finish(time, scripts, profile.is_some());
            // Unprofiled updates already committed their cursor with the kill list.
            let Some(elapsed_us) = profile else { return };
            let microseconds = elapsed_us();
            trace::ee_ai_trace_profile(&session, player_id(player), time, microseconds);
        }
        scripts.owner.write(Location::caller(), &mut |world| {
            FinishSeat { clear_kills: None, time }.apply_in(world);
        });
    }
}

/// Save only the cursor. The roster itself is rebuilt at setup.
pub(crate) fn snapshot(world: &crate::World) -> SavedSchedule {
    world.ai_schedule.cursor
}

/// Run at the original first-tick position. Validate and restore in one
/// World edit, leaving any diagnostic output until after that edit ends.
pub fn queue_restore(saved: SavedSchedule, fixups: &crate::world::game_hooks::LoadQueue) {
    fixups.queue(crate::world::game_hooks::WorldFixup::Then(Box::new(move |world| {
        let schedule = &mut world.ai_schedule;
        let warning = schedule.cursor.restore(saved, schedule.players.len()).err()?;
        Some(Box::new(move || {
            ee_base::error::debug_out(warning.as_bytes());
            None
        }))
    })));
}

/// Drops a seat from the schedule (a queued resign carried out at the safe point): it leaves the game.
pub fn drop_seat(owner: &dyn crate::world::game_hooks::GameWorld, player: u64) {
    owner.update(|world| {
        world.ai_schedule.players.retain(|&p| p != player);
    });
}
