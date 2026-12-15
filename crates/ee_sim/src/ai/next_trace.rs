//! The computer players' trace lines beyond the decisions (EECPTrace.cpp before; lane A, round 3; docs/AI_RESEARCH.md
//! §5): the stats lines every 30 game s, the losses' counters and the unit.death line, the income and the TEST ONLY
//! spending, the real-time profile, the sim hash line every 10 game s, the computer players' share of the
//! out-of-synch checksum and its TEST ONLY dump. A child module of `next_game`.

use super::*;

const MAX_TRACED: usize = 64;
const RESOURCE_ANY: i32 = 1;
const RESOURCE_IRON: usize = 6;
const GOAL_ATTACK_GROUND: u8 = 3;
const GOAL_PATROL: u8 = 9;
const GOAL_EXPLORE: u8 = 10;
const GOAL_LOAD_GARRISON: u8 = 12;
const ACTION_BUILD_BUILDING: u32 = 4000;
const ACTION_REPAIR_BUILDING: u32 = 4002;
const ACTION_GATHER_RESOURCE: u32 = 4004;
const ACTION_DROPOFF_RESOURCE: u32 = 4011;
const ACTION_MOVE_TO_WAITING_AREA: u32 = 4023;
const ACTION_IDLE: u32 = 5000;
const ACTION_MOVE_TO_RESOURCE: u32 = 8008;
const ACTION_MOVE_TO_STORAGE: u32 = 8009;
const ACTION_MOVE_TO_REPAIR_SITE: u32 = 8017;
const CAT_PROJECTILE: u64 = 9;

/// Measurements accumulated between successive trace lines for a single player.
#[derive(Clone, Copy, Debug, Default)]
struct Counters {
    next_stats: u32,
    next_profile: u32,
    profile_sum: i64,
    profile_max: i64,
    profile_count: u32,
    /// since the last stats line: citizens, buildings, other units
    lost: [i32; 3],
    /// citizens lost by distance from the town centre: <15, 15-30, more tiles
    lost_near: [i32; 3],
    /// citizens lost by their last attacker: a player's unit, a wild one (player 0), none
    lost_by: [i32; 3],
    income: [i32; RESOURCE_IRON + 1],
    spend: [[i32; 5]; 8],
}

#[derive(Debug)]
pub(crate) struct Stats {
    players: Box<[Counters]>,
    losses: Vec<Losses>,
    next_hash: u32,
}

impl Default for Stats {
    fn default() -> Self {
        Self { players: vec![Counters::default(); MAX_TRACED].into_boxed_slice(), losses: Vec::new(), next_hash: 0 }
    }
}

impl Stats {
    fn reset(&mut self) {
        self.players.fill(Counters::default());
        self.losses.clear();
        self.next_hash = 0;
    }

    fn hash_due(&mut self, time: u32) -> bool {
        if self.next_hash > time.wrapping_add(10000) {
            self.next_hash = 0;
        }
        if time < self.next_hash {
            return false;
        }
        self.next_hash = time.wrapping_add(10000);
        true
    }
}

/// Borrow the current game's counters for local arithmetic only. Release the
/// lock before calling any host, world or trace-output function.
fn with_stats<R>(session: &Session, f: impl FnOnce(&mut Stats) -> R) -> R {
    let mut stats = session.traces.stats.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut stats)
}

/// `EECPNewGame` (EEWorld::StartGame, before its players are made): the computer players' per-game statics cleared as
/// at the process's start, so a game plays and traces the same after another game in the process (EE-SIM --games) as
/// alone: the trace's counters and next sim hash time, the loss incidents (`EECPNextArmyNewGame`) and the reflexes'
/// cool-downs (`EECPReflexesNewGame`)
pub fn ee_ai_new_game(session: &Session) {
    with_stats(session, Stats::reset);
    session.reflexes.reset();
    crate::ai::offer::new_game();
    crate::ai::resign::new_game();
}

pub(super) fn with_losses<R>(session: &Session, id: usize, now: i32, f: impl FnOnce(&mut Losses) -> R) -> R {
    with_stats(session, |stats| {
        let all = &mut stats.losses;
        if all.len() < 64 {
            all.resize_with(64, Losses::default);
        }
        let l = &mut all[id];
        if now < l.time {
            // a new game in the same process
            l.hits.clear();
            l.incidents.clear();
            l.next_id = 0;
        }
        l.time = now;
        f(l)
    })
}

fn counters<R>(session: &Session, id: u32, f: impl FnOnce(&mut Counters) -> R) -> R {
    with_stats(session, |stats| f(&mut stats.players[id as usize]))
}

/// `EECPIsBuildingCategory`
fn building_category(c: u64) -> bool {
    matches!(c, 0x02 | 0x15 | 0x18 | 0x19 | 0x1d | 0x1e | 0x20)
}

/// `EECPTraceIncome`: a resource amount the player got (EEComputerPlayer::AddResource), for the next income line.
pub(crate) fn ee_ai_trace_income(session: &Session, player: u32, resource: i32, amount: i32) {
    if (player as usize) < MAX_TRACED && (0..=RESOURCE_IRON as i32).contains(&resource) && amount > 0 {
        counters(session, player, |c| c.income[resource as usize] = c.income[resource as usize].wrapping_add(amount));
    }
}

/// `EECPTraceSpend`'s count (TEST ONLY, EE_AI_EXP spending; the caller tests the trace and the experiment).
pub(crate) fn trace_spend(session: &Session, player: u32, spend_kind: i32, cost: &[i32; 5]) {
    if (player as usize) < MAX_TRACED && (0..8).contains(&spend_kind) {
        counters(session, player, |c| {
            for (s, &v) in c.spend[spend_kind as usize].iter_mut().zip(cost) {
                *s = s.wrapping_add(v);
            }
        });
    }
}

fn unit_goal_name(c: &UnitView<'_>) -> &'static str {
    match c.active_goal() {
        None => "none",
        Some((k, _)) => match k {
            GOAL_LOCATION => "move",
            GOAL_ATTACK_UNIT => "attack",
            GOAL_ATTACK_GROUND => "attack_ground",
            GOAL_PATROL => "patrol",
            GOAL_EXPLORE => "explore",
            GOAL_GATHER => "gather",
            GOAL_LOAD_GARRISON => "garrison",
            _ => "other",
        },
    }
}

/// `(long)sqrt((double)(dx * dx + dy * dy))` (the squares in `long`)
fn tiles(ax: i32, ay: i32, bx: i32, by: i32) -> i32 {
    let (dx, dy) = (ax.wrapping_sub(bx), ay.wrapping_sub(by));
    (dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as f64).sqrt() as i32
}

fn rts_xy(u: &UnitView<'_>) -> (i32, i32) {
    xy(u)
}

/// `EECPTraceSoldierLost`: one "unit.death" line (under "cp")
fn soldier_lost(g: &G<'_>, u: &UnitView<'_>, c: &UnitView<'_>) {
    if !trace_on(&g.session) {
        return;
    }
    let me = g.me_ptr;
    let (x, y) = rts_xy(u);
    let mut from_town = -1;
    if let Some((tx, ty)) = town(me).filter(|t| t.0 != NO_TILE) {
        if x != NO_TILE {
            from_town = tiles(x, y, tx, ty);
        }
    }
    let goal = unit_goal_name(c);
    let killer = g.unit(c.last_attacker_handle());
    let (mut kp, mut kc, mut kd, mut kind) = (-1 as i32, -1 as i32, -1 as i32, '-');
    let (mut kgoal, mut ktarget) = ("-", '-');
    if let Some((k, kclass)) = killer.as_ref().and_then(|k| Some((k, k.class()?))) {
        kp = k.player().map_or(-1, |p| p.id() as i32);
        kc = kclass.unit_type() as i32;
        let (kx, ky) = xy(k);
        if kx != NO_TILE && x != NO_TILE {
            kd = tiles(kx, ky, x, y);
        }
        kind = if kp == 0 {
            'a'
        } else if is_building(&kclass) {
            if is_tower(&kclass) {
                't'
            } else {
                'b'
            }
        } else if kclass.category() == CAT_LAND_CITIZEN {
            'c'
        } else if domains(&kclass) & MOVEMENT_SEA != 0 {
            'n'
        } else {
            's'
        };
    }
    if let Some((k, (gk, _))) = killer.as_ref().and_then(|k| Some((k, k.active_goal()?))) {
        kgoal = match gk {
            GOAL_ATTACK_UNIT => "attack",
            GOAL_LOCATION => "move",
            _ => "other",
        };
        if gk == GOAL_ATTACK_UNIT {
            if let Some(tc) =
                g.goal_target(k, GOAL_ATTACK_UNIT, next_host::GoalTargetKind::Attack).and_then(|t| t.class())
            {
                ktarget = if is_building(&tc) {
                    'b'
                } else if tc.category() == CAT_LAND_CITIZEN {
                    'c'
                } else if domains(&tc) & MOVEMENT_SEA != 0 {
                    'n'
                } else {
                    's'
                };
            }
        }
    }
    let name = u.class().map_or(Vec::new(), |k| class_name(&g.session, k.unit_type() as i32));
    let kname =
        if kc >= 0 { String::from_utf8_lossy(&class_name(&g.session, kc)).into_owned() } else { "-".to_string() };
    trace(
        me,
        Some("cp"),
        "unit.death",
        &format!(
            "unit={} x={x} y={y} d={from_town} goal={goal} killer={kp}:{kname}:{kind} kd={kd} kgoal={kgoal}:{ktarget} \
             sub=-1:-1:-1:-1:-1 grp=-1:-1",
            String::from_utf8_lossy(&name)
        ),
    );
}

/// `EECPTraceUnitLost`: a unit leaving the player (not swapped), by kind, for the next stats line.
pub(crate) fn ee_ai_trace_unit_lost(me: CpHandle, unit: u64) {
    me.read_world(|t| {
        let Some(g) = G::new(t, me) else { return };
        let session = &g.session;
        let id = g.id();
        let Some(u) = g.unit(unit) else { return };
        let (Some(k), Some(c)) = (u.class(), u.complex_unit()) else { return };
        if id as usize >= MAX_TRACED {
            return;
        }
        let category = k.category();
        if category == CAT_LAND_CITIZEN || category == CAT_NAVAL_CITIZEN {
            let killer = g.unit(c.last_attacker_handle());
            let by = match killer {
                None => 2,
                Some(k) if k.player().is_some_and(|p| p.id() != 0) => 0,
                Some(_) => 1,
            };
            let near = town(me).filter(|t| t.0 != NO_TILE).map(|(tx, ty)| {
                let (x, y) = xy(&u);
                let (dx, dy) = (x.wrapping_sub(tx), y.wrapping_sub(ty));
                let sq = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
                if sq < 225 {
                    0
                } else if sq < 900 {
                    1
                } else {
                    2
                }
            });
            counters(session, id, |n| {
                n.lost[0] += 1;
                n.lost_by[by] += 1;
                if let Some(k) = near {
                    n.lost_near[k] += 1;
                }
            });
            if !has_state(me) {
                soldier_lost(&g, &u, &c); // (a script's seat has its next.death line)
            }
        } else if building_category(category) {
            counters(session, id, |n| n.lost[1] += 1);
        } else if category != CAT_PROJECTILE {
            counters(session, id, |n| n.lost[2] += 1);
            soldier_lost(&g, &u, &c);
        }
    });
}

fn act_slot(act: u32) -> usize {
    match act {
        ACTION_GATHER_RESOURCE => 0,
        ACTION_DROPOFF_RESOURCE => 1,
        ACTION_MOVE_TO_RESOURCE => 2,
        ACTION_MOVE_TO_STORAGE => 3,
        ACTION_MOVE_TO_WAITING_AREA => 4,
        ACTION_IDLE | 0 => 5,
        _ => 6,
    }
}

fn food_slot(k: &ClassView<'_>) -> usize {
    let t = k.unit_type();
    let f = k.family();
    if t == TYPE_FORAGE_BUSH {
        0
    } else if f == FAMILY_ANIMAL {
        1
    } else if f == FAMILY_FISH || t == TYPE_FISH {
        2
    } else if t == TYPE_FARM || t == TYPE_ROBOTIC_FARM {
        3
    } else {
        4
    }
}

fn five(v: &[i32]) -> String {
    format!("{}/{}/{}/{}/{}", v[0], v[1], v[2], v[3], v[4])
}

/// `EECPTraceStats`: the stats lines per player every 30 game s (trace on).
pub(super) fn stats(session: &Session, me: CpHandle, time: u32) {
    if !trace_on(session) {
        return;
    }
    me.read_world(|t| {
        let Some(g) = G::new(t, me) else { return };
        let id = g.id();
        if id as usize >= MAX_TRACED {
            return;
        }
        let due = counters(session, id, |c| {
            if c.next_stats > time.wrapping_add(30000) {
                c.next_stats = 0; // a new game in the same process
            }
            if time < c.next_stats {
                return false;
            }
            c.next_stats = time.wrapping_add(30000);
            true
        });
        if !due {
            return;
        }
        let (mut citizens, mut buildings, mut other, mut unfinished, mut idle) = (0 as i32, 0, 0, 0, 0);
        let mut gatherers = [0 as i32; RESOURCE_IRON + 1];
        let mut food = [0 as i32; 5];
        let mut goals = [0 as i32; 16];
        let mut builders = [0 as i32; 6];
        let (mut build_class, mut other_action, mut other_health) = (-1 as i32, -1 as i32, -1 as i32);
        let mut gathered: Vec<UnitView<'_>> = Vec::new();
        let mut other_acts: BTreeMap<i32, i32> = BTreeMap::new();
        let mut acts = [0 as i32; 7];
        let mut stores: Vec<UnitView<'_>> = Vec::new();
        let mut drop_sites = [0 as i32; 3];
        let mut cursor = Scan::new(g.t, &g.me);
        while let Some((c, k)) = cursor.next_matching(|world, u| {
            let c = u.complex_unit_in(world)?;
            if hp(&u) <= 0 {
                return None;
            }
            Some((c, u.class_in(world)?))
        }) {
            let category = k.category();
            if category == CAT_LAND_CITIZEN || category == CAT_NAVAL_CITIZEN {
                citizens += 1;
                let goal = c.active_goal();
                goals[match goal {
                    None => 0,
                    Some((gk, _)) if (gk as usize) < 16 => gk as usize,
                    Some(_) => 15,
                }] += 1;
                if goal.is_some_and(|(gk, _)| gk == GOAL_BUILD_REPAIR) {
                    let target = g.goal_target(&c, GOAL_BUILD_REPAIR, next_host::GoalTargetKind::Build);
                    let built = target.as_ref().and_then(|t| t.complex_unit()).is_some_and(|tc| tc.is_built());
                    builders[built as usize] += 1;
                    if !built && build_class < 0 {
                        if let Some(tk) = target.as_ref().and_then(|t| t.class()) {
                            build_class = tk.unit_type() as i32;
                        }
                    }
                    let action = c.command_type();
                    builders[match action {
                        ACTION_BUILD_BUILDING => 2,
                        ACTION_REPAIR_BUILDING => 3,
                        ACTION_MOVE_TO_REPAIR_SITE => 4,
                        _ => 5,
                    }] += 1;
                    if !matches!(action, ACTION_BUILD_BUILDING | ACTION_REPAIR_BUILDING | ACTION_MOVE_TO_REPAIR_SITE)
                        && other_action < 0
                    {
                        if let Some(t) = &target {
                            other_action = action as i32;
                            other_health = um::lrintf(hp(t) as f32) as i32;
                        }
                    }
                }
                match goal {
                    None => idle += 1,
                    Some((GOAL_GATHER, _)) => {
                        let resource = g.goal_target(&c, GOAL_GATHER, next_host::GoalTargetKind::Gather);
                        let rtype = resource.as_ref().map_or(0, |r| r.resource_type() as usize);
                        let in_range = (RESOURCE_FOOD as usize..=RESOURCE_IRON).contains(&rtype);
                        gatherers[if in_range { rtype } else { 0 }] += 1;
                        if let Some(r) = resource.filter(|_| in_range) {
                            gathered.push(r);
                        }
                        let act = c.command_type();
                        acts[act_slot(act)] += 1;
                        if act_slot(act) == 6 {
                            *other_acts.entry(act as i32).or_default() += 1;
                        }
                        if rtype == RESOURCE_FOOD as usize {
                            if let Some(rk) = resource.and_then(|r| r.class()) {
                                food[food_slot(&rk)] += 1;
                            }
                        }
                    }
                    Some((GOAL_ATTACK_UNIT, _)) => food[1] += 1, // a citizen attacking: hunting
                    Some(_) => {}
                }
            } else if building_category(category) {
                buildings += 1;
                let ut = k.unit_type();
                if c.is_built() && is_drop_site(&k) {
                    stores.push(c);
                }
                if c.is_built() {
                    if ut == TYPE_SETTLEMENT {
                        drop_sites[0] += 1;
                    } else if ut == TYPE_TOWN_CENTER || ut == TYPE_CAPITOL {
                        drop_sites[1] += 1;
                    } else if ut == TYPE_GRANARY {
                        drop_sites[2] += 1;
                    }
                }
                if !c.is_built() {
                    unfinished += 1;
                }
            } else {
                other += 1;
            }
        }
        let mut free = 0usize; // the citizens idle or gathering
        visit_living(g.t, &g.me, |world, u, c| {
            if u.class_in(world).map(|k| k.category()) == Some(CAT_LAND_CITIZEN)
                && xy(&c).0 != NO_TILE
                && c.active_goal_in(world).is_none_or(|(gk, _)| gk == GOAL_GATHER)
            {
                free += 1;
            }
        });
        let epoch = g.tree().map_or(-1, |t| t.current_epoch() as i32);
        let saved = scope(session, "cp");
        let (lost, lost_near, lost_by) = counters(session, id, |n| {
            let v = (n.lost, n.lost_near, n.lost_by);
            n.lost = [0; 3];
            n.lost_near = [0; 3];
            n.lost_by = [0; 3];
            v
        });
        g.trace_line(
            None,
            "losses",
            format!(
                "citizens={} buildings={} other={} citizens_by_distance={}/{}/{} citizens_by_killer={}/{}/{}",
                lost[0], lost[1], lost[2], lost_near[0], lost_near[1], lost_near[2], lost_by[0], lost_by[1], lost_by[2]
            )
            .as_bytes(),
        );
        g.trace_line(
            None,
            "stats",
            format!(
                "epoch={epoch} pop={} cap={} limit={} citizens={citizens} idle={idle} free={free} gather={}/{} \
             buildings={buildings} unfinished={unfinished} other={other}",
                next_host::population(me, next_host::PopQuery::TotalWithPending),
                next_host::population(me, next_host::PopQuery::Cap),
                next_host::population(me, next_host::PopQuery::BaseLimit),
                five(&gatherers[2..7]),
                gatherers[0]
            )
            .as_bytes(),
        );
        // the resource units the player's resource centres hold, by resource
        let mut sites = [0 as u32; RESOURCE_IRON + 1];
        let centres = rc_count(me);
        for k in 0..centres {
            for u in rc(me, k).2.iter().filter_map(|&h| g.unit(h)) {
                let r = u.resource_type() as usize;
                if (RESOURCE_FOOD as usize..=RESOURCE_IRON).contains(&r) && hp(&u) > 0 {
                    sites[r] += 1;
                }
            }
        }
        let mining: i32 = g.me.player().fields.mMiningLimit;
        g.trace_line(
            None,
            "sites",
            format!(
                "units={}/{}/{}/{}/{} limit={mining} centers={centres}",
                sites[2], sites[3], sites[4], sites[5], sites[6]
            )
            .as_bytes(),
        );
        // the mean distance from each gatherer's resource to the nearest built drop site that takes it, by resource
        let mut trip = [0.0f64; RESOURCE_IRON + 1];
        let mut trips = [0 as i32; RESOURCE_IRON + 1];
        let mut far = [0 as i32; RESOURCE_IRON + 1];
        let mut no_drop = [0 as i32; RESOURCE_IRON + 1];
        let dropoff = next_host::population(me, next_host::PopQuery::DropOffDistance) as i32;
        // No orders are issued during this report. Read each store and
        // resource position once instead of resolving every pair of handles.
        let stores: Vec<_> = stores
            .into_iter()
            .map(|store| {
                let takes = store.class().map_or(0, |class| class_resource(&class));
                let [x, y, _] = store.location();
                (takes, [x, y])
            })
            .collect();
        for r in &gathered {
            let rtype = r.resource_type() as usize;
            let to = match r.complex_unit() {
                Some(complex) => {
                    let [x, y, _] = complex.location();
                    [x, y]
                }
                None => {
                    let (x, y) = r.tile_xy();
                    [x as i32 as f32, y as i32 as f32]
                }
            };
            let mut best = -1.0f32;
            for &(takes, from) in &stores {
                if takes != RESOURCE_ANY && takes != rtype as i32 {
                    continue;
                }
                let d = crate::units::unit_geom::distance_squared_y_first(from, to);
                if best < 0.0 || d < best {
                    best = d;
                }
            }
            if best < 0.0 {
                continue;
            }
            let k = r.class();
            let t = k.as_ref().map_or(u64::MAX, |k| k.unit_type());
            let f = k.as_ref().map_or(u64::MAX, |k| k.family());
            if f != FAMILY_ANIMAL && f != FAMILY_FISH && t != TYPE_FISH && t != TYPE_FARM && t != TYPE_ROBOTIC_FARM {
                let ready = if rtype == RESOURCE_WOOD as usize {
                    let (x, y) = xy(r);
                    drop_in(&ready_drops(&g, false), x, y, WOOD_SLACK)
                } else {
                    unit_drop_ready(&g, r)
                };
                if !ready {
                    no_drop[rtype] += 1;
                }
            }
            let length = (best as f64).sqrt();
            trip[rtype] += length;
            trips[rtype] += 1;
            if length > dropoff as f64 {
                far[rtype] += 1;
            }
        }
        let mut mean = [0 as i32; RESOURCE_IRON + 1];
        for r in 0..=RESOURCE_IRON {
            mean[r] = if trips[r] > 0 { (trip[r] / trips[r] as f64 + 0.5) as i32 } else { -1 };
        }
        g.trace_line(
            None,
            "trips",
            format!(
                "mean={} n={} far={} dropoff={dropoff} settlements={} towncenters={} granaries={} nodrop={}",
                five(&mean[2..7]),
                five(&trips[2..7]),
                five(&far[2..7]),
                drop_sites[0],
                drop_sites[1],
                drop_sites[2],
                five(&no_drop[2..7])
            )
            .as_bytes(),
        );
        let (mut top_other, mut top_count) = (-1 as i32, 0 as i32);
        for (&a, &n) in &other_acts {
            if n > top_count {
                top_count = n;
                top_other = a;
            }
        }
        g.trace_line(
            None,
            "gatheract",
            format!(
                "gather={} dropoff={} to_resource={} to_storage={} waiting={} idle={} other={} top_other={top_other}",
                acts[0], acts[1], acts[2], acts[3], acts[4], acts[5], acts[6]
            )
            .as_bytes(),
        );
        let income = counters(session, id, |n| n.income);
        g.trace_line(
            None,
            "income",
            format!("got={} gatherers={}", five(&income[2..7]), five(&trips[2..7])).as_bytes(),
        );
        if experiment(session, me, c"spending") {
            // TEST ONLY: what was bought since the last line
            const KINDS: [&str; 8] =
                ["citizens", "soldiers", "buildings", "techs", "epochs", "boats", "improve", "other"];
            let spend = counters(session, id, |n| std::mem::take(&mut n.spend));
            let mut line = String::new();
            for k in 0..8 {
                if line.len() >= 900 {
                    break;
                }
                line.push_str(&format!("{}{}={}", if k > 0 { " " } else { "" }, KINDS[k], five(&spend[k])));
            }
            truncate(&mut line, 1023);
            g.trace_line(None, "spend", line.as_bytes());
        }
        counters(session, id, |n| n.income = [0; RESOURCE_IRON + 1]);
        g.trace_line(
            None,
            "food",
            format!(
            "bush={} hunt={} fish={} farm={} other={} goals gather={} build={} move={} attack={} garrison={} none={}",
            food[0], food[1], food[2], food[3], food[4], goals[6], goals[4], goals[1], goals[2], goals[12], goals[0]
        )
            .as_bytes(),
        );
        g.trace_line(
            None,
            "builders",
            format!(
                "unbuilt={} built={} act build={} repair={} move={} other={} cls={build_class} \
             other_action={other_action} other_hp={other_health}",
                builders[0], builders[1], builders[2], builders[3], builders[4], builders[5]
            )
            .as_bytes(),
        );
        scope(session, saved);
    });
}

/// `EECPTraceProfile`: the AI's real time per player: every 60 game s the sum and the largest single update.
pub(crate) fn ee_ai_trace_profile(session: &Session, player: u32, time: u32, microseconds: i64) {
    if !trace_on(session) || player as usize >= MAX_TRACED {
        return;
    }
    let line = counters(session, player, |c| {
        c.profile_sum = c.profile_sum.wrapping_add(microseconds);
        c.profile_count = c.profile_count.wrapping_add(1);
        if microseconds > c.profile_max {
            c.profile_max = microseconds;
        }
        if c.next_profile > time.wrapping_add(60000) {
            c.next_profile = 0; // a new game in the same process
        }
        if time < c.next_profile {
            return None;
        }
        c.next_profile = time.wrapping_add(60000);
        let line = format!(
            "EE-AIPROF {time} p{player} updates={} sum_us={} max_us={}\n",
            c.profile_count, c.profile_sum, c.profile_max
        );
        c.profile_sum = 0;
        c.profile_max = 0;
        c.profile_count = 0;
        Some(line)
    });
    if let Some(line) = line {
        let c = cstr(line.as_bytes());
        debug_out(&c);
    }
}

/// Unit checksums precede physics counters and AI checksum. Only the
/// formatted line crosses the borrow boundary to the debugger.
pub(super) fn tick_in(
    world: &crate::World,
    time: u32,
    log: bool,
    inputs: &i32,
) -> Option<(schedule::Tick, Option<String>)> {
    let (tick, trace_hash) = schedule::Tick::start_in(world, time, log)?;
    if !trace_hash || !trace_on(&world.ai_session) || !with_stats(&world.ai_session, |s| s.hash_due(time)) {
        return Some((tick, None));
    }
    let (count, units) = crate::units::us_check::chain_hash(world);
    let published = WorldView::from_world(world);
    let current = published.and_then(|view| view.physics()).map_or(0, |r| r.mCurrentTick as u32);
    let hash = crate::ai::next_sync::TraceHash {
        time,
        units: [current, count, units],
        seed: world.shared.random.seed(),
        inputs: *inputs,
    };
    Some((tick, Some(hash.line(crate::ai::checksum(world)))))
}

/// Per-player checksum inputs for EE-SIM's state dump.
pub fn out_of_synch_dump(owner: &dyn crate::world::game_hooks::GameWorld) -> Vec<u8> {
    let mut text = next_host::areas_line();
    owner.read(std::panic::Location::caller(), &mut |world| {
        if let Some(view) = WorldView::from_world(world) {
            let players = view.published_players().map(|player| player.handle());
            crate::ai::next_sync::sync_state_in(world, players, Some(&mut text));
        }
    });
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_game_clears_the_per_game_statics() {
        let world = crate::World::new();
        let session = world.ai_session();
        counters(session, 5, |c| {
            c.lost[0] = 3;
            c.income[2] = 7;
            c.next_stats = 30000;
            c.profile_sum = 99;
        });
        with_stats(session, |s| s.next_hash = 20000);
        with_losses(session, 5, 1000, |l| {
            l.next_id = 4;
            l.incidents.push(Incident::default());
            l.hits.insert(1, LossHit::default());
        });
        ee_ai_new_game(session);
        counters(session, 5, |c| {
            assert_eq!((c.lost, c.income[2], c.next_stats, c.profile_sum), ([0; 3], 0, 0, 0));
        });
        assert_eq!(with_stats(session, |s| s.next_hash), 0);
        // a later time than before: the "new game" heuristic does not fire, the reset alone cleared them
        with_losses(session, 5, 2000, |l| {
            assert_eq!((l.next_id, l.incidents.len(), l.hits.len()), (0, 0, 0));
        });
    }
}
