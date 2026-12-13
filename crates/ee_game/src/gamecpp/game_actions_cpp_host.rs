//! Game action storage, shared queue ownership and the gameplay command host.
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(unused_imports, dead_code, unused_variables))]

use crate::screens::game_actions::EeScreensGaFields;
use core::cell::RefCell;
use core::ffi::c_void;
use core::ptr::{addr_of, null_mut};
use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex};
use std::thread::ThreadId;

use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeRectangle};
use ee_base::time::{ee_time_get, EeTimePoll};

use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::records::{self as rec};
use crate::gamecpp::P;

#[derive(Debug, Default)]
pub(crate) struct ActionData {
    // Standalone minimap commands do not have a queue identity.
    pub(crate) owner: usize,
    point: Ge2DPoint,
    pub edges: GeRectangle,
    poll: EeTimePoll,
    pub text: Vec<u8>,
    pub player_name: Vec<u8>,
    pub game_name: Vec<u8>,
    pub file_name: Vec<u8>,
    pub description: Vec<u8>,
    pub name: Vec<u8>,
    detected_name: Vec<u8>,
    players: Vec<u32>,
}

struct Entry {
    references: usize,
    payload: Option<Box<EeScreensGaFields>>,
    thread: Option<ThreadId>,
}

// Only the ownership transfer is serialized. Host calls, new posts and the final
// release can all re-enter this registry and must run without the registry lock.
static ACTIONS: Mutex<BTreeMap<usize, Entry>> = Mutex::new(BTreeMap::new());
static AVAILABLE: Condvar = Condvar::new();

/// A temporary exclusive borrow that survives a nested release of the last
/// external owner. The action returns to its slot even if dispatch unwinds.
pub(crate) struct ActionBorrow {
    // The recursion check belongs to the acquiring thread.
    thread_bound: core::marker::PhantomData<std::rc::Rc<()>>,
    id: usize,
    payload: Option<Box<EeScreensGaFields>>,
}

impl core::ops::Deref for ActionBorrow {
    type Target = EeScreensGaFields;
    fn deref(&self) -> &Self::Target {
        self.payload.as_deref().unwrap()
    }
}

impl core::ops::DerefMut for ActionBorrow {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.payload.as_deref_mut().unwrap()
    }
}

impl ActionBorrow {
    fn take(id: usize) -> Option<Self> {
        let thread = std::thread::current().id();
        let mut actions = ACTIONS.lock().unwrap();
        loop {
            let entry = actions.get_mut(&id)?;
            if let Some(payload) = entry.payload.take() {
                entry.thread = Some(thread);
                return Some(Self { id, payload: Some(payload), thread_bound: core::marker::PhantomData });
            }
            // Recursive callbacks must never alias the active mutable borrow.
            if entry.thread == Some(thread) {
                return None;
            }
            actions = AVAILABLE.wait(actions).unwrap();
        }
    }
}

impl Drop for ActionBorrow {
    fn drop(&mut self) {
        let mut payload = self.payload.take().unwrap();
        {
            let mut actions = ACTIONS.lock().unwrap();
            if let Some(entry) = actions.get_mut(&self.id) {
                entry.payload = Some(payload);
                entry.thread = None;
                AVAILABLE.notify_all();
                return;
            }
        }
        free(&mut payload);
    }
}

fn free(fields: &mut EeScreensGaFields) {
    #[cfg(not(test))]
    crate::screens::game_actions_ffi::ee_screens_ga_free(fields);
    #[cfg(test)]
    let _ = fields;
}

pub(crate) fn with_fields<R>(id: usize, run: impl FnOnce(&mut EeScreensGaFields) -> R) -> Option<R> {
    let mut payload = ActionBorrow::take(id)?;
    Some(run(&mut payload))
}

pub(crate) fn retain(id: usize) {
    if id == 0 {
        return;
    }
    let mut actions = ACTIONS.lock().unwrap();
    let entry = actions.get_mut(&id).expect("retaining an expired action");
    entry.references = entry.references.checked_add(1).expect("too many action references");
}

pub(crate) fn release(id: usize) {
    if id == 0 {
        return;
    }
    let removed = {
        let mut actions = ACTIONS.lock().unwrap();
        let entry = actions.get_mut(&id).expect("releasing an expired action");
        entry.references -= 1;
        if entry.references != 0 {
            return;
        }
        actions.remove(&id).unwrap()
    };
    // If dispatch still holds the payload, its guard performs the final cleanup.
    AVAILABLE.notify_all();
    if let Some(mut fields) = removed.payload {
        free(&mut fields);
    }
}

/// Allocate a game action with one reference owned by the caller.
pub(crate) fn ga_new(kind: u32) -> usize {
    ga_new_with(kind, |_| {})
}

pub(crate) fn ga_new_with(kind: u32, configure: impl FnOnce(&mut EeScreensGaFields)) -> usize {
    GameAction::new_with(kind, configure).into_handle()
}

/// One independently owned reference. A default value denotes an empty HUD slot.
#[derive(Default, Debug)]
pub(crate) struct GameAction(usize);

impl GameAction {
    pub(crate) fn new(kind: u32) -> Self {
        Self::new_with(kind, |_| {})
    }

    pub(crate) fn new_with(kind: u32, configure: impl FnOnce(&mut EeScreensGaFields)) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        // Never recycle an ID. A stale delayed command cannot reach a new object.
        let id = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .expect("action handles exhausted");
        let mut payload = Box::new(EeScreensGaFields::zeroed(kind));
        payload.data.owner = id;
        payload.data.poll = EeTimePoll::new(&ee_base::time::TIME, &ee_base::time::PlatClock, 10, 0, false);
        #[cfg(not(test))]
        crate::screens::game_actions_ffi::ee_screens_ga_init(&mut payload, kind);
        let entry = Entry { references: 1, payload: Some(payload), thread: None };
        ACTIONS.lock().unwrap().insert(id, entry);
        let initial = Self(id);
        configure(&mut initial.fields());
        initial
    }

    /// Transfer this reference to an older caller that explicitly releases its ID.
    pub(crate) fn into_handle(mut self) -> usize {
        core::mem::take(&mut self.0)
    }

    pub(crate) fn handle(&self) -> usize {
        self.0
    }

    pub(crate) fn fields(&self) -> ActionBorrow {
        ActionBorrow::take(self.0).expect("HUD action must be available")
    }
}

impl Drop for GameAction {
    fn drop(&mut self) {
        release(self.0);
    }
}

/// Allocates an `EEAResetAllPlayerInfo` (`EEARust(EE_SCREENS_GA_RESET_PLAYERS)` with `players`).
pub(crate) fn reset_players_new(players: &[u32]) -> usize {
    ga_new_with(crate::screens::game_actions::EE_SCREENS_GA_RESET_PLAYERS, |action| {
        action.data.players.extend_from_slice(players);
    }) as usize
}

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub(crate) use crate::screens::actions_ffi::ee_screens_actions_post;
    pub(crate) use crate::screens::civ_whole_ffi::apply_player_civilization;
    pub(crate) use crate::screens::single_player_ffi::ee_screens_valid_name;

    pub(crate) use ee_render::gfx::geffect_table::ee_gfx_geffect_get;
    pub(crate) use ee_sim::combat::cg_query::ee_units_cgq_is_seen_by;
    pub(crate) use ee_sim::units::eu_body::game::ee_units_eu_can_gather;
    pub(crate) use ee_sim::units::player_econ::game::ee_units_player_econ;
    pub(crate) use ee_sim::units::player_events::ee_units_events_next;
    pub(crate) use ee_sim::units::uu_fill::game::ee_units_lf_can_heal;
}

#[derive(Default)]
struct GaScratch {
    msg: Vec<u8>,
    fmt: Vec<u8>,
    addr: Vec<u8>,
}

thread_local! {
    static GA_FARMERS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    static GA_SCRATCH: RefCell<GaScratch> = RefCell::new(GaScratch::default());
}

fn ga_format_s(fmt: &[u8], arg: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(fmt.len() + arg.len() + 1);
    let mut replaced = false;
    let mut idx = 0;
    while idx < fmt.len() {
        if !replaced && idx + 1 < fmt.len() && fmt[idx] == b'%' && fmt[idx + 1] == b's' {
            out.extend_from_slice(arg);
            replaced = true;
            idx += 2;
        } else {
            out.push(fmt[idx]);
            idx += 1;
        }
    }
    out.push(0);
    out
}

const fn ga_k(op: u32, field: i64) -> u32 {
    (op << 8) | (field as u32)
}

/// `ee_screenscpp_ga` (was `EEARust.cpp`).
/// cbindgen:ignore
#[allow(unused_variables)]
pub(crate) fn ga(
    op: u32,
    r: &mut crate::screens::game_actions::EeScreensGaFields,
    p: usize,
    i: &mut [i64; 8],
    f: &mut [f32; 8],
) -> i64 {
    use crate::screens::game_actions::*;
    use crate::screens::game_actions_host::*;
    let cur_pl = || rec::g_player(rec::g_fields().mCurrentPlayer as usize);
    match op {
        EE_SCREENS_GA_OP_SEND | EE_SCREENS_GAH_N_INPUT => {
            crate::gamecpp::net::global().local_input(p, 0xff);
            0
        }
        EE_SCREENS_GA_OP_MESSAGE_RELEASE => {
            crate::lle::nemsg::release(p);
            0
        }
        EE_SCREENS_GA_OP_SAVED_GROUP_RESET => {
            crate::gamecpp::msg_direct::statistics_record(cur_pl(), 1, 0x15, 1);
            0
        }
        EE_SCREENS_GA_OP_PICK => {
            #[cfg(not(test))]
            {
                let pt = [f[0], f[1]];
                crate::gamecpp::picker::pick_default_at(pt, 0, i[0] != 0) as usize as i64
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GA_OP_CAN_GATHER => {
            #[cfg(not(test))]
            {
                let other = i[0] as usize;
                let rts = rec::rts(other);
                i64::from(
                    sys::ee_units_eu_can_gather(
                        p as *mut c_void,
                        other as *mut c_void,
                        rts.mTileX as i64,
                        rts.mTileY as i64,
                        0,
                        0,
                    ) != 0,
                )
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GA_OP_CAN_HEAL => {
            #[cfg(not(test))]
            {
                i64::from(sys::ee_units_lf_can_heal(p as u64, i[0] as u64) != 0)
            }
            #[cfg(test)]
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_PROTECTED) => {
            let handle = if i[1] != 0 { p } else { rec::complex_of(p) };
            i64::from(
                rec::try_with_unit(handle, |u| {
                    u.complex.mIsDisabled && matches!(u.complex.mDisabledReason, 0x1a | 0x1c)
                })
                .unwrap_or(false),
            )
        }
        x if x == ga_k(EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_SEEN) => {
            #[cfg(not(test))]
            {
                i64::from(sys::ee_units_cgq_is_seen_by(p as u64, cur_pl() as u64, true))
            }
            #[cfg(test)]
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_IMPROVEMENT_LEVEL) => {
            let stats = rec::with_unit(p, |u| ee_sim::ids::StatsHandle::opt_raw(u.unit.mStats));
            ee_sim::world::unit_class_upgrade::with_upgrade(stats as u64, |u| u.levels().get(i[2] as usize).copied())
                .flatten()
                .map_or(0, i64::from)
        }
        EE_SCREENS_GAH_P_EVENT => {
            #[cfg(not(test))]
            {
                let next = crate::sim_world::with_world_mut(|w| {
                    w.player_by_handle_mut(cur_pl() as u64)
                        .and_then(|pl| pl.events.events.as_deref_mut())
                        .and_then(sys::ee_units_events_next)
                });
                let (x, y) = next.unwrap_or_default();
                i[1] = i64::from(x);
                i[2] = i64::from(y);
                i64::from(next.is_some())
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GAH_PT_CALL => {
            let pt = [f[0], f[1]];
            let mut tile = i[1] as usize as *mut c_void;
            let (mut x, mut y) = (i[2] as i32, i[3] as i32);
            let found = crate::gamecpp::utilities::ee_gamecpp_point_tile_xy(
                pt.as_ptr().cast(),
                &mut tile,
                &mut x,
                &mut y,
                i[0] != 0,
            );
            i[1] = tile as usize as i64;
            i[2] = i64::from(x);
            i[3] = i64::from(y);
            i64::from(found)
        }
        x if x == ga_k(EE_SCREENS_GA_OP_TILE, EE_SCREENS_GA_T_DOPPEL_COUNT) => {
            crate::gamecpp::map::tile_doppelgangers(p).len() as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_TILE, EE_SCREENS_GA_T_DOPPEL_PLAYER) => {
            let dop = crate::gamecpp::map::tile_doppelgangers(p)[i[1] as usize];
            rec::unit_player(rec::dop::unit(dop)) as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_TILE, EE_SCREENS_GA_T_DOPPEL_UNIT) => {
            let dop = crate::gamecpp::map::tile_doppelgangers(p)[i[1] as usize];
            rec::dop::unit(dop) as i64
        }
        EE_SCREENS_GAH_FD_CLEAR => {
            GA_FARMERS.with(|v| v.borrow_mut().clear());
            0
        }
        EE_SCREENS_GAH_FD_FILL => {
            #[cfg(not(test))]
            {
                let (_, v) = ee_sim::units::uu_ffi::farm_drop_sites(p as u64);
                GA_FARMERS.with(|s| s.borrow_mut().extend(v));
            }
            0
        }
        EE_SCREENS_GAH_FD_SIZE => GA_FARMERS.with(|v| v.borrow().len() as i64),
        EE_SCREENS_GAH_FD_FIRST_ID => GA_FARMERS.with(|v| rec::rts(v.borrow()[0] as usize).mUnitID as i64),
        EE_SCREENS_GAH_M_CLOSEST => {
            let pt = Ge3DPoint { x: f[0], y: f[1], z: f[2] };
            let (x, y) = crate::gamecpp::rast::terrain_of(rec::g_rts().mMap as P).closest_tile_to_point(pt);
            i[1] = i64::from(x);
            i[2] = i64::from(y);
            0
        }
        EE_SCREENS_GAH_FX_CREATE => {
            #[cfg(not(test))]
            {
                let pt = Ge3DPoint { x: f[0], y: f[1], z: f[2] };
                let geff = sys::ee_gfx_geffect_get(i[0] as u32);
                let mut handle = i[1] as u32;
                crate::gamecpp::fx_world::ee_gamecpp_fw_unit_to_point(
                    crate::gamecpp::fx_world::current(),
                    p as *mut c_void,
                    &pt,
                    geff,
                    &mut handle,
                    0,
                );
                i[1] = i64::from(handle);
            }
            0
        }
        EE_SCREENS_GAH_FX_LOCAL => {
            #[cfg(not(test))]
            {
                ee_render::gfx::ffi_manager::set_local(i[2] as u32, i[1] as i32);
            }
            0
        }
        // ---- Sim Round 6: cases ported from Empire Earth.cpp ee_screenscpp_ga_cpp
        EE_SCREENS_GA_OP_POST => {
            #[cfg(not(test))]
            {
                assert_ne!(r.data.owner, 0, "cannot post a standalone action");
                sys::ee_screens_actions_post(r.data.owner);
            }
            0
        }
        EE_SCREENS_GA_OP_ACTION => r.data.owner as i64,
        x if x == ga_k(EE_SCREENS_GA_OP_MINI_MAP, EE_SCREENS_GA_MM_APPLY) => {
            #[cfg(not(test))]
            {
                let pt = r.data.point;
                let m = crate::gamecpp::global_objects::minimap_transformation().m;
                f[0] = pt.y * m[0][1] + pt.x * m[0][0] + m[0][3];
                f[1] = pt.x * m[1][0] + pt.y * m[1][1] + m[1][3];
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_EDGES) => {
            let GeRectangle { bottom, left, right, top } = r.data.edges;
            f[..4].copy_from_slice(&[bottom, left, right, top]);
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_POLL_RUNNING) => i64::from(r.data.poll.running),
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_POLL) => {
            r.data.poll.poll(&ee_base::time::TIME, &ee_base::time::PlatClock) as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_POLL_START) => {
            r.data.poll.start(&ee_base::time::PlatClock);
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_POLL_STOP) => {
            r.data.poll.running = false;
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_VALID_NAME) => {
            #[cfg(not(test))]
            {
                let ws = if i[1] != 0 { &r.data.game_name } else { &r.data.player_name };
                i64::from(sys::ee_screens_valid_name(ws))
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GAH_N_PLAYER_NAME => {
            gobj::set_network_name(gobj::NetworkName::Player, &r.data.player_name);
            0
        }
        EE_SCREENS_GAH_N_HOST_NAME => {
            gobj::set_network_name(gobj::NetworkName::Host, &r.data.game_name);
            0
        }
        EE_SCREENS_GAH_N_OPT_COPY => {
            let dst = (rec::g_world() + core::mem::offset_of!(gobj::WorldM, mLobbyOptions)) as *mut c_void;
            let src = (addr_of!(gobj::gGamePreferences) as usize + gobj::SET_OPTIONS) as *const c_void;
            crate::gamecpp::options::ee_gamecpp_options_assign(dst, src);
            0
        }
        EE_SCREENS_GAH_N_SIERRA_ID => {
            gobj::set_network_name(gobj::NetworkName::Sierra, &r.data.player_name);
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_DETECTED_MATCH) => i64::from(
            r.data.description == b"EEService" && r.data.detected_name.as_slice() == r.data.game_name.as_slice(),
        ),
        EE_SCREENS_GAH_N_CLEAR_TEXT => {
            r.data.text.clear();
            0
        }
        EE_SCREENS_GAH_N_CLEAR_GAME_NAME => {
            r.data.game_name.clear();
            0
        }
        EE_SCREENS_GAH_N_CLEAR_NAME => {
            r.data.name.clear();
            0
        }
        EE_SCREENS_GAH_N_KEEP_TEXT | EE_SCREENS_GAH_N_KEEP_HUMAN | EE_SCREENS_GAH_N_KEEP_GAME_NAME => {
            use ee_sim::units::player_objects::{human_name, player_name};
            let player = rec::g_player(i[1] as usize) as u64;
            match op {
                EE_SCREENS_GAH_N_KEEP_HUMAN => r.data.name = human_name(player),
                EE_SCREENS_GAH_N_KEEP_TEXT => r.data.text = player_name(player),
                _ => r.data.game_name = player_name(player),
            }
            0
        }
        EE_SCREENS_GAH_E_APPLY_IMPROVEMENT => {
            #[cfg(not(test))]
            {
                let u = p;
                let (pl, ut) = rec::owner_and_type(u).expect("live unit class");
                let ut = ut as i32;
                if let Some(refs) = ee_sim::units::player::refs_of(pl as u64) {
                    sys::ee_units_player_econ(
                        &refs,
                        ee_sim::units::player_econ::EE_UNITS_ECON_APPLY_IMPROVEMENT,
                        null_mut(),
                        i64::from(ut),
                        i64::from(r.mImprovement as i32),
                        i64::from(i[1] != 0),
                        0,
                        0,
                        0.0,
                        null_mut(),
                    );
                }
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_RESET_COUNT) => r.data.players.len() as i64,
        EE_SCREENS_GAH_E_APPLY_CIV => {
            #[cfg(not(test))]
            {
                let pl_idx = r.data.players[i[1] as usize] as usize;
                let pl = rec::g_player(pl_idx);
                sys::apply_player_civilization(pl);
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_SAVE) => {
            crate::gamecpp::persist_save::ee_gamecpp_ps_save_game(
                &r.data.file_name,
                ee_time_get() as u32,
                r.mFlag,
                &r.data.description,
            ) as i64
        }
        EE_SCREENS_GAH_E_SPEC_QUICK | EE_SCREENS_GAH_E_SPEC_FILE_NAME => {
            // The editor allocated this spec for the current save/load request.
            if p == 0 {
                return 0;
            }
            let mut file = ee_base::fs::CppFile(p as *mut c_void);
            let ee_base::fs::spec::FsFileMut::Spec(spec) = file.as_file_mut() else { return 0 };
            if op == EE_SCREENS_GAH_E_SPEC_QUICK {
                let name = crate::gamecpp::persist_text::quick_save_name(r.data.name.as_slice());
                spec.file.assign_bytes(&name);
            } else {
                spec.file.assign_bytes(&r.data.file_name);
            }
            0
        }
        EE_SCREENS_GAH_E_TEXT_NAME => {
            let file = crate::gamecpp::persist_text::quick_save_name(r.data.name.as_slice());
            r.data.file_name = file;
            0
        }
        EE_SCREENS_GAH_E_WRITE => {
            let file = p as *mut c_void;
            crate::gamecpp::persist_save::ee_gamecpp_ps_write_save(&r.data.file_name, ee_time_get() as u32, file, file);
            0
        }
        EE_SCREENS_GAH_E_SAVE_INTO => {
            #[cfg(not(test))]
            {
                let mut source = ee_base::fs::CppFile(p as *mut c_void);
                if let ee_base::fs::spec::FsFileMut::Mem(memory) = source.as_file_mut() {
                    memory.state_mut().save_prefixed(&mut ee_base::fs::CppFile(i[1] as usize as *mut c_void));
                }
            }
            0
        }
        EE_SCREENS_GAH_N_STRING => {
            let mut s = crate::screens::hud_direct::resource_string(i[1]).unwrap_or(b"").to_vec();
            s.push(0);
            GA_SCRATCH.with(|sc| sc.borrow_mut().msg = s);
            0
        }
        EE_SCREENS_GAH_N_SHOW => {
            #[cfg(not(test))]
            {
                let cb: Option<fn(&[u8])> = if i[2] != 0 {
                    Some(crate::screens::single_player_ffi::ee_screens_join_restart_client)
                } else {
                    None
                };
                let mut text = GA_SCRATCH.with(|sc| sc.borrow().msg.clone());
                if text.last() == Some(&0) {
                    text.pop();
                }
                crate::gamecpp::server_direct::error_display(&text, cb, true);
            }
            0
        }
        EE_SCREENS_GAH_N_PAUSE | EE_SCREENS_GAH_E_PAUSE => {
            let c = super::net::global();
            if c.is_server() {
                ee_net::net::ffi_server::ee_net_sv_pause_game(c.server, true);
            }
            0
        }
        EE_SCREENS_GAH_N_UNPAUSE | EE_SCREENS_GAH_E_UNPAUSE => {
            let c = super::net::global();
            if c.is_server() {
                ee_net::net::ffi_server::ee_net_sv_pause_game(c.server, false);
            }
            0
        }
        EE_SCREENS_GAH_N_CLIENT_START => {
            let c = super::net::global();
            if c.is_client() {
                ee_net::net::ffi_client::ee_net_cl_start_threads(c.client);
            }
            0
        }
        EE_SCREENS_GAH_N_SERVER_START => {
            let c = super::net::global();
            if c.is_server() {
                ee_net::net::ffi_server::ee_net_sv_start_threads(c.server);
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_PUBLISHED) => {
            let c = super::net::global();
            i64::from(
                c.is_server()
                    && ee_net::net::ffi_server::ee_net_sv_get(
                        c.server,
                        ee_net::net::ffi_server::EeNetSvGet::GameWasPublished,
                    ) != 0,
            )
        }
        EE_SCREENS_GAH_N_FORMAT => {
            let s = crate::screens::hud_direct::resource_string(i[1]).unwrap_or(b"").to_vec();
            GA_SCRATCH.with(|sc| sc.borrow_mut().fmt = s);
            0
        }
        EE_SCREENS_GAH_N_PRINT_TEXT => {
            let arg = r.data.text.as_slice();
            GA_SCRATCH.with(|sc| {
                let mut sc = sc.borrow_mut();
                sc.msg = ga_format_s(&sc.fmt, arg);
            });
            0
        }
        EE_SCREENS_GAH_N_PRINT_GAME => {
            let arg = r.data.game_name.as_slice();
            GA_SCRATCH.with(|sc| {
                let mut sc = sc.borrow_mut();
                sc.msg = ga_format_s(&sc.fmt, arg);
            });
            0
        }
        EE_SCREENS_GAH_N_CHAT_LOG => {
            #[cfg(not(test))]
            {
                GA_SCRATCH.with(|sc| crate::gamecpp::wstr::add_chat_text(&sc.borrow().msg));
            }
            0
        }
        EE_SCREENS_GAH_N_ADDRESS_GAME => {
            let mut s = r.data.game_name.as_slice().to_vec();
            s.push(0);
            GA_SCRATCH.with(|sc| sc.borrow_mut().addr = s);
            0
        }
        EE_SCREENS_GAH_N_ADDRESS_NAME => {
            let mut s = r.data.name.as_slice().to_vec();
            s.push(0);
            GA_SCRATCH.with(|sc| sc.borrow_mut().addr = s);
            0
        }
        EE_SCREENS_GAH_N_SEARCH_OFF => {
            let c = super::net::global();
            if c.is_server() {
                ee_net::net::ffi_server::ee_net_sv_search_for_game(c.server, false);
            } else if c.is_client() {
                ee_net::net::ffi_client::ee_net_cl_search_for_game(c.client, false);
            }
            0
        }
        EE_SCREENS_GAH_N_CONNECT => {
            let c = super::net::global();
            GA_SCRATCH.with(|sc| {
                let b = sc.borrow();
                let addr = if b.addr.is_empty() {
                    &b""[..]
                } else {
                    let end = b.addr.iter().position(|&x| x == 0).unwrap_or(b.addr.len());
                    &b.addr[..end]
                };
                ee_net::net::ffi_client::ee_net_cl_connect_text(c.client, addr, b"EEService", b"") as i64
            })
        }
        EE_SCREENS_GAH_N_NEW_REQUEST => {
            #[cfg(not(test))]
            {
                super::server_direct::connection_request(i[1] != 0, r.data.player_name.as_slice()) as i64
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GAH_N_SEND_START => {
            let c = super::net::global();
            ee_net::net::ffi_client::ee_net_cl_send_start_connect_message(c.client, p);
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_DETECTED_COUNT) => {
            let c = super::net::global();
            ee_net::net::ffi_client::ee_net_cl_detected_game_count(c.client) as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_DETECTED) => {
            let c = super::net::global();
            let (res, game) = ee_net::net::ffi_client::ee_net_cl_detected_game(c.client, i[1] as u32);
            if let Some((name, host, address)) = game {
                r.data.file_name = name;
                r.data.description = host;
                r.data.detected_name = address;
            }
            res as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_CONNECT_DETECTED) => {
            let c = super::net::global();
            ee_net::net::ffi_client::ee_net_cl_connect_text(
                c.client,
                r.data.file_name.as_slice(),
                &r.data.description,
                r.data.detected_name.as_slice(),
            ) as i64
        }
        EE_SCREENS_GAH_N_SEND_TO_SERVER => {
            let c = super::net::global();
            ee_net::net::ffi_server::ee_net_sv_set_send_to_slot_for_player(
                c.server,
                rec::g_fields().mCurrentPlayer as u8,
                ee_net::msgid::NESlot::kSlotServer as u8,
            );
            0
        }
        EE_SCREENS_GAH_N_WAIT_START => {
            let c = super::net::global();
            ee_net::net::ffi_server::ee_net_sv_start_waiting_for_reconnects(c.server, i[1] as u32);
            0
        }
        EE_SCREENS_GAH_N_MY_SLOT_NONE => {
            let c = super::net::global();
            ee_net::net::ffi_client::ee_net_cl_set_my_send_to_slot(c.client, ee_net::msgid::NESlot::kSlotNone as u8);
            0
        }
        EE_SCREENS_GAH_N_NEW_RECONNECT => {
            let c = super::net::global();
            let cts = ee_net::net::ffi_comms::ee_net_comms_get(
                c.comms,
                ee_net::net::ffi_comms::EeNetCommsField::CtsProcessed,
            ) as i64;
            let vals = [cts, rec::g_fields().mCurrentPlayer as i64];
            crate::lle::netrecord::new_filled(
                ee_net::msgid::NEMessageID::kNetMessageClientReconnectionRequest as u8,
                &vals,
                &[],
            ) as usize as i64
        }
        EE_SCREENS_GAH_E_SHOW_UNIT => {
            #[cfg(not(test))]
            {
                let group = crate::screens::editor_form_ffi::active_handle(
                    crate::screens::editor_form::EE_SCREENS_SEFM_GROUP
                        + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS as u32,
                );
                use crate::screens::editor_unit_ffi::{send_unit_event, UnitEvent};
                send_unit_event(group, UnitEvent::ShowUnit(p));
            }
            0
        }
        key if key == EE_SCREENS_GAH_E_POST406
            || key == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_RESET_POST403)
            || key == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_RESET_POST407) =>
        {
            #[cfg(not(test))]
            {
                use crate::tech_tree::objects::{player_tree, with_tree};
                let players = &r.data.players;
                let pl_idx = players[i[1] as usize] as usize;
                let (message, epoch) = if key == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_RESET_POST403) {
                    (0x403, 0)
                } else {
                    let tree = player_tree(rec::g_player(pl_idx));
                    let epoch = with_tree(tree, |t| t.mStartEpoch as isize as usize);
                    (if key == EE_SCREENS_GAH_E_POST406 { 0x406 } else { 0x407 }, epoch)
                };
                crate::screens::editor_selt_direct::post_editor(message, pl_idx, epoch);
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_RESUME_GROUP) => {
            #[cfg(not(test))]
            {
                crate::screens::editor_form_ffi::sefm_call(
                    crate::screens::editor_form::EE_SCREENS_SEFM_RESUME_GROUP,
                    0,
                    0,
                    None,
                );
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_OBJECT_SELECTION) => {
            #[cfg(not(test))]
            {
                let grp = crate::screens::editor_form_ffi::active_handle(
                    crate::screens::editor_form::EE_SCREENS_SEFM_GROUP
                        + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_TRIGGERS as u32,
                );
                if let Some(tab) = crate::screens::editor_groups_ffi::trigger_tab(grp) {
                    tab.sub_op(
                        crate::screens::editor_ids::EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT as u32,
                        crate::screens::editor_object::EE_SCREENS_SEOB_UPDATE_SELECTION,
                        0,
                        0,
                    );
                }
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_LOAD_TEXT) => {
            #[cfg(not(test))]
            {
                crate::screens::editor_form_ffi::set_load_text(r.data.text.as_slice());
            }
            0
        }
        EE_SCREENS_GAH_N_NEW_SERVER => {
            let name = r.data.game_name.as_slice();
            let adapter = gobj::with_pref(|p| p.mNetworkAdapter as u32);
            crate::gamecpp::globals::set!(
                gCommunications,
                crate::gamecpp::session_objs::server_new(name, adapter, 0, 0, false, i[1] != 0)
            );
            0
        }
        EE_SCREENS_GAH_N_NEW_MIGRATED => {
            let adapter = gobj::with_pref(|p| p.mNetworkAdapter as u32);
            crate::gamecpp::globals::set!(
                gCommunications,
                crate::gamecpp::session_objs::server_new(
                    b"Migrated Server",
                    adapter,
                    i[1] as u32,
                    i[2] as u32,
                    false,
                    false,
                )
            );
            0
        }
        _ => 0,
    }
}

#[cfg(test)]
mod hud_action_tests {
    use super::GameAction;
    use crate::screens::game_actions::{EE_SCREENS_GA_BUILD, EE_SCREENS_GA_SCROLL};

    #[test]
    fn dispatch_reads_the_queued_payload_and_never_invents_a_parent_for_standalone_fields() {
        use crate::screens::game_actions::*;
        let slot = GameAction::new(EE_SCREENS_GA_SCROLL);
        let address = slot.handle();
        let mut f = [0.; 8];
        let mut query = |op, r: &mut EeScreensGaFields| super::ga(op, r, 0, &mut [0; 8], &mut f);
        assert_eq!(query(EE_SCREENS_GA_OP_ACTION, &mut slot.fields()) as usize, address);
        let mut standalone = EeScreensGaFields::zeroed(EE_SCREENS_GA_MINI_MAP);
        assert_eq!(query(EE_SCREENS_GA_OP_ACTION, &mut standalone), 0);
        slot.fields().data.edges = super::GeRectangle { left: 4., top: 7., right: 9., bottom: 11. };
        query(super::ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_EDGES), &mut slot.fields());
        assert_eq!(f[..4], [11., 4., 9., 7.]);
    }

    #[test]
    fn nested_release_keeps_active_fields_live_and_never_recycles_the_handle() {
        let id = super::ga_new(EE_SCREENS_GA_BUILD);
        super::with_fields(id, |fields| {
            assert!(super::with_fields(id, |_| ()).is_none());
            super::release(id);
            assert!(super::with_fields(id, |_| ()).is_none());
            fields.mTechnology = 99;
            assert_eq!(fields.mTechnology, 99);
        })
        .unwrap();
        let replacement = GameAction::new(EE_SCREENS_GA_BUILD);
        assert_ne!(replacement.handle(), id);
        assert!(super::with_fields(id, |_| ()).is_none());
    }

    #[test]
    fn pending_command_observes_the_completed_payload_even_after_its_producer_releases_it() {
        let owner = GameAction::new(EE_SCREENS_GA_BUILD);
        let mut fields = owner.fields();
        let id = owner.handle();
        super::retain(id);
        let (posted, ready) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            posted.send(()).unwrap();
            let value = super::with_fields(id, |r| r.mTechnology);
            super::release(id);
            value
        });
        ready.recv().unwrap();
        drop(owner);
        fields.mTechnology = 37;
        drop(fields);
        assert_eq!(worker.join().unwrap(), Some(37));
        assert!(super::with_fields(id, |_| ()).is_none());
    }

    #[test]
    fn unwinding_restores_the_payload_without_poisoning_the_registry() {
        let slot = GameAction::new(EE_SCREENS_GA_BUILD);
        let result = std::panic::catch_unwind(|| {
            super::with_fields(slot.handle(), |r| {
                r.mTechnology = 73;
                panic!("interrupted command");
            });
        });
        assert!(result.is_err());
        assert_eq!(slot.fields().mTechnology, 73);
    }

    #[test]
    fn replacing_and_releasing_a_slot_preserves_a_queued_action() {
        let mut slot = GameAction::new(EE_SCREENS_GA_BUILD);
        slot.fields().mTechnology = 47;
        super::retain(slot.handle());
        let queued = GameAction(slot.0);
        slot = GameAction::new(EE_SCREENS_GA_SCROLL);
        assert_ne!(slot.handle(), queued.handle());
        assert_eq!(slot.fields().mKind, EE_SCREENS_GA_SCROLL);
        assert_eq!(queued.fields().mKind, EE_SCREENS_GA_BUILD);
        drop(core::mem::take(&mut slot));
        assert_eq!(slot.handle(), 0);
        assert_eq!(queued.fields().mTechnology, 47);
    }
}
