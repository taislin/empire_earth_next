//! The unit utilities' target searches over their C++ statements (the units' lane, round 8; were
//! EEFOFindNewTargetNearOldTarget.cpp): `EESearchTarget`, `EESearchTargetAlongList`, `EEGetPursuerOf` and
//! `EEFindNewTarget`, with their candidates' tests, their inputs and their capture records (CBST, CBSL, CBPU, CBFT).
//! The walks and scores are ee_combat's (`search_target`, `search_along_list`, `pursuer_of`, `units_in_area`,
//! `choose_target` over the views). Copy the search inputs before invoking a walk. List entries
//! may have no complex unit, while region entries are already complex units.

use crate::app::capture_record::Record;
use crate::combat::search::*;
use crate::combat::search_ffi::SearchCallbacks;
use crate::combat::walks::{EeCombatFindTargetIn, TargetCheck};
use crate::combat::walks_ffi::TargetCallbacks;

/// `EEFindNewTarget`'s screen (units round 19: was the C++ family EEFOFindNewTargetScreenBase, its virtual
/// `Virtual04`/`Virtual08`, one ICF body in each class): which candidates the search may pick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TargetScreen {
    /// `EEFOFindNewTargetNearOldTarget(target, distance squared)`: alive and nearer to the old target
    /// (`ee_units_cgq_near_old_screen`)
    NearOld { target: u64, range: f32 },
    /// `EEFOFindNewTargetInMeleeRange(unit, target)`: alive and nearer to the unit than its target was
    /// (`ee_units_melee_screen`; `range` the target's hit distance squared, from the constructor)
    Melee { unit: u64, range: f32 },
}
/// `EEIsLineToUnitBlocked`'s outputs for a search (the blocker and two tiles, from -10000).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsSrLine {
    pub blocker: u64,
    pub x: i32,
    pub y: i32,
}

/// `EE_COMBAT_TAG(a, b, c, d)`: the first letter in the low byte.
const fn tag(t: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*t)
}
pub(crate) const TAG_CBST: u32 = tag(b"CBST");
pub(crate) const TAG_CBSL: u32 = tag(b"CBSL");
pub(crate) const TAG_CBPU: u32 = tag(b"CBPU");
pub(crate) const TAG_CBFT: u32 = tag(b"CBFT");

#[derive(Default, Clone, Copy)]
pub struct Candidate {
    pub(super) enemy: bool,
    hp: i32,
    disabled: bool,
    pub(super) nature: bool,
    kind_six: bool,
}

#[derive(Clone, Copy)]
pub enum TechnologyOwner {
    Skip,
    Observer,
    Target,
}

pub(super) fn candidate(
    w: &crate::World,
    observer: &crate::world::Unit,
    target: Option<&crate::world::Unit>,
) -> Candidate {
    let Some(target) = target else {
        return Candidate::default();
    };
    let player = |unit: &crate::world::Unit| unit.rts.mPlayer.and_then(|id| w.player(id));
    let them = player(target);
    let enemy = observer.rts.mPlayer != target.rts.mPlayer
        && player(observer).zip(them).is_some_and(|(us, them)| us.saved.mEnemies[them.raw_id() as usize] != 0);
    Candidate {
        enemy,
        nature: them.is_some_and(|p| p.raw_id() == 0),
        kind_six: false,
        hp: target.unit.mHitPoints,
        disabled: target.complex.mIsDisabled && !matches!(target.complex.mDisabledReason, 0x1a | 0x1c),
    }
}

pub(super) fn neighbors(units: &crate::world::unit::Units, unit: u64) -> [u64; 2] {
    let links = units
        .get_by_handle(unit)
        .and_then(|u| crate::ids::UnitId::from_raw(crate::ids::TileNodeHandle::opt_u64(u.rts.mTileNode)))
        .and_then(|id| units.get(id)?.tile_node);
    links.map_or([0, 0], |links| [links.prev as u64, links.next as u64])
}

pub(super) fn search_stats(
    w: &crate::World,
    u: &crate::world::Unit,
    class: Option<&crate::world::UnitClass>,
) -> EeCombatSearchIn {
    let stats = w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats));
    EeCombatSearchIn {
        attack: stats.map_or(0., |s| s.fields.mAttack),
        reach: stats.map_or(0., |s| s.fields.mLineOfSight) + u.complex.mSight,
        max_velocity: stats.map_or(0., |s| s.fields.mMaxVelocity),
        range: stats.map_or(0., |s| s.fields.mRange),
        min_range: class.map_or(0., |c| c.fields.mMinRange),
        melee: i32::from(class.is_some_and(|c| c.fields.mIsMelee)),
        shoots_high: i32::from(class.is_some_and(|c| c.fields.mShootsHigh)),
        over_walls: i32::from(stats.is_some_and(|s| s.fields.mCanFireOverWalls)),
        unit_x: u.rts.mTileX,
        unit_y: u.rts.mTileY,
        ..Default::default()
    }
}

pub trait SrHost {
    fn stats(&mut self, unit: u64) -> EeCombatSearchIn;
    fn candidate(&mut self, unit: u64, t: u64, technology: TechnologyOwner) -> Candidate;
    fn neighbors(&mut self, unit: u64) -> [u64; 2];
    fn dummy_head(&mut self, unit: u64) -> bool;
    fn complex(&mut self, unit: u64) -> u64;
    fn id(&mut self, unit: u64) -> i32;
    fn class(&mut self, unit: u64) -> u64;
    fn attacked_by(&mut self, unit: u64, t: u64) -> bool;
    fn foundation(&mut self, t: u64) -> bool;
    fn seen(&mut self, unit: u64, t: u64) -> bool;
    fn other_continent(&mut self, unit: u64, t: u64) -> bool;
    fn part_left_out(&mut self, t: u64, complex: u64) -> bool;
    fn priest(&mut self, class: u64) -> bool;
    fn can_convert(&mut self, unit: u64, t: u64) -> bool;
    fn can_attack_class(&mut self, unit: u64, class: u64) -> bool;
    fn has_ignored(&mut self, unit: u64) -> bool;
    fn ignored(&mut self, unit: u64, t: u64, check_location: bool) -> bool;
    fn ignore(&mut self, unit: u64, t: u64);
    fn pursuing(&mut self, t: u64, unit: u64, include_gather: bool) -> bool;
    fn retarget(&mut self, unit: u64, goal: u64, t: u64);
    fn distance_squared(&mut self, unit: u64, t: u64, x: f32, y: f32) -> f32;
    fn attack_factor(&mut self, unit: u64, t: u64) -> f32;
    /// `ee_units_uu_targetable(unit, class, 1)`
    fn can_target(&mut self, unit: u64, target: u64) -> bool;
    /// `ee_data_ai_targeting_table` (zero when not loaded)
    fn targeting_table(&mut self) -> [i32; 30];
    /// `EESimCaptureRecord::Active()`
    fn begin_record(&self, tag: u32) -> Option<Record>;
    /// a record's `Commit()`
    fn commit(&mut self, record: &Record);
    fn line_blocked(&mut self, unit: u64, target: u64, line: &mut EeUnitsSrLine) -> bool;
    fn reachable(&mut self, unit: u64, target: u64, tile: &mut [i32; 2]) -> bool;
    fn footprint_tile(&mut self, unit: u64, target: u64, tile: &mut [i32; 2]);
    fn screen_unit(&mut self, unit: u64, screen: u64, candidate: u64) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Regions,
    AlongList,
    Pursuer,
}

/// A search's state (the C++'s `EESearchContext`): the kind, the searching unit, the list search's reach tile
/// (kept across its calls), the capture's trace.
struct Search<'h, H: SrHost + ?Sized> {
    h: &'h mut H,
    kind: Kind,
    unit: u64,
    tile: [i32; 2],
    record: Option<Record>,
    trace: Vec<i32>,
}

impl<H: SrHost + ?Sized> Search<'_, H> {
    /// a handle's complex unit: the region's own, a list unit's `mComplexUnit`
    fn complex(&mut self, handle: u64) -> u64 {
        if self.kind == Kind::Regions {
            handle
        } else {
            self.h.complex(handle)
        }
    }
}

impl<H: SrHost + ?Sized> SearchCallbacks for Search<'_, H> {
    fn list_links(&mut self, unit: u64) -> [u64; 2] {
        self.h.neighbors(unit)
    }
    fn dummy_head(&mut self, unit: u64) -> bool {
        self.h.dummy_head(unit)
    }
    fn candidate(&mut self, t: u64) -> bool {
        if self.kind != Kind::Regions {
            return false;
        }
        let c = self.h.candidate(self.unit, t, TechnologyOwner::Skip);
        c.enemy && c.hp > 0 && !c.disabled
    }
    fn attacked_by(&mut self, t: u64) -> bool {
        self.h.attacked_by(self.unit, t)
    }
    fn can_target_class(&mut self, t: u64) -> bool {
        self.h.can_target(self.unit, t)
    }
    fn foundation(&mut self, t: u64) -> bool {
        let target = self.complex(t);
        target != 0 && self.h.foundation(target)
    }
    fn seen(&mut self, t: u64) -> bool {
        let target = self.complex(t);
        self.h.seen(self.unit, target)
    }
    fn other_continent(&mut self, t: u64) -> bool {
        self.kind == Kind::Regions && self.h.other_continent(self.unit, t)
    }
    fn part_left_out(&mut self, t: u64) -> bool {
        let target = self.complex(t);
        self.h.part_left_out(t, target)
    }
    fn priest(&mut self, t: u64) -> bool {
        // Region scoring tests the candidate. List scoring tests the searching unit.
        let class = self.h.class(if self.kind == Kind::Regions { t } else { self.unit });
        self.h.priest(class)
    }
    fn can_priest_convert(&mut self, t: u64) -> bool {
        let target = self.complex(t);
        target != 0 && self.h.can_convert(self.unit, target)
    }
    fn can_attack_class(&mut self, t: u64) -> bool {
        // List scoring still asks for the class of a missing complex unit.
        let target = self.complex(t);
        let class = self.h.class(target);
        self.h.can_attack_class(self.unit, class)
    }
    fn ignored(&mut self, t: u64) -> bool {
        if !self.h.has_ignored(self.unit) {
            return false;
        }
        let target = self.complex(t);
        target != 0 && self.h.ignored(self.unit, target, true)
    }
    fn attacks_unit(&mut self, t: u64) -> bool {
        let target = self.complex(t);
        target != 0 && self.h.pursuing(target, self.unit, false)
    }
    fn list_target(&mut self, t: u64) -> TargetCheck {
        let c = self.h.candidate(self.unit, t, TechnologyOwner::Target);
        TargetCheck { enemy: c.enemy, nature: c.nature, kind_six: c.kind_six }
    }
    fn pursues(&mut self, t: u64) -> bool {
        if self.kind == Kind::Regions {
            return false;
        }
        let target = self.complex(t);
        target != 0 && self.h.pursuing(target, self.unit, true)
    }
    fn hit_distance_squared(&mut self, unit: u64, x: f32, y: f32) -> f32 {
        self.h.distance_squared(self.unit, unit, x, y)
    }
    fn attack_factor(&mut self, unit: u64) -> f32 {
        self.h.attack_factor(self.unit, unit)
    }
    fn line_blocked(&mut self, unit: u64) -> bool {
        let mut line = EeUnitsSrLine { blocker: 0, x: -10000, y: -10000 };
        self.h.line_blocked(self.unit, unit, &mut line)
    }
    fn reachable(&mut self, unit: u64) -> bool {
        if self.kind == Kind::Regions {
            let mut tile: [i32; 2] = [0, 0];
            return self.h.reachable(self.unit, unit, &mut tile);
        }
        let x = self.h.complex(unit);
        self.h.reachable(self.unit, x, &mut self.tile)
    }
    fn ignore(&mut self, unit: u64) {
        let x = self.complex(unit);
        self.h.ignore(self.unit, x);
    }
    fn footprint_tile(&mut self, unit: u64) -> (i32, i32) {
        let mut tile: [i32; 2] = [0, 0];
        self.h.footprint_tile(self.unit, unit, &mut tile);
        (tile[0], tile[1])
    }
    /// the capture's trace: the candidate's id (a pursuer's complex unit's), its outcome (a pursuer's distance), the
    /// score
    fn trace(&mut self, unit: u64, code: i32, score: i32) {
        if self.record.is_none() {
            return;
        }
        let of = if self.kind == Kind::Pursuer { self.h.complex(unit) } else { unit };
        let id = self.h.id(of);
        self.trace.push(id);
        self.trace.push(code);
        if self.kind != Kind::Pursuer {
            self.trace.push(score);
        }
    }
}

/// The search's inputs from the unit (`EEUUTargetSearch`'s constructor's reads; `EESearchTargetAlongList`'s locals).
fn input<H: SrHost + ?Sized>(h: &mut H, stats: EeCombatSearchIn, [x, y]: [i32; 2], scale: f32) -> EeCombatSearchIn {
    EeCombatSearchIn { scale, x, y, table: h.targeting_table(), ..stats }
}

fn search<H: SrHost + ?Sized>(h: &mut H, kind: Kind, unit: u64) -> Search<'_, H> {
    let record = h.begin_record(match kind {
        Kind::Regions => TAG_CBST,
        Kind::AlongList => TAG_CBSL,
        Kind::Pursuer => TAG_CBPU,
    });
    Search { h, kind, unit, tile: [0, 0], record, trace: Vec::new() }
}

/// a unit's id in the CB** records (-1: none)
fn capture_id<H: SrHost + ?Sized>(h: &mut H, unit: u64) -> i32 {
    if unit == 0 {
        -1
    } else {
        h.id(unit)
    }
}

/// A search over the views: `ee_combat`'s walk with its inputs, the unit regions and the callbacks.
pub type Walk<'w> = dyn FnMut(
        &EeCombatSearchIn,
        Option<&crate::combat::regions::EeCombatUnitRegions>,
        &mut dyn SearchCallbacks,
    ) -> EeCombatSearchOut
    + 'w;

/// `EESearchTarget(unit, area, x, y, scale)`: the best target around (x, y) in the area's regions, scored by an
/// `EEUUTargetSearch` (`walk`: ee_combat's `search_target`); CBST records it.
#[allow(clippy::too_many_arguments)]
pub fn search_target<H: SrHost + ?Sized>(
    h: &mut H,
    unit: u64,
    area: [i32; 4],
    [x, y]: [i32; 2],
    regions: Option<&crate::combat::regions::EeCombatUnitRegions>,
    stats: EeCombatSearchIn,
    scale: f32,
    walk: &mut Walk<'_>,
) -> u64 {
    let mut i = input(h, stats, [x, y], scale);
    i.left = area[0];
    i.top = area[1];
    i.right = area[2];
    i.bottom = area[3];
    i.region_size = regions.map_or(0, |r| r.size());
    let mut s = search(h, Kind::Regions, unit);
    let out = walk(&i, regions, &mut s);
    let trace = std::mem::take(&mut s.trace);
    if let Some(mut r) = s.record {
        r.i32(capture_id(h, unit));
        r.i32(x);
        r.i32(y);
        r.f32(scale);
        for v in area {
            r.i32(v);
        }
        r.i32(i.melee);
        r.i32(i.tick_random);
        r.i32((trace.len() / 3) as i32);
        trace.iter().for_each(|&v| r.i32(v));
        r.i32(capture_id(h, out.best));
        r.i32(out.score);
        r.i32(out.done);
        h.commit(&r);
    }
    out.best
}

/// `EESearchTargetAlongList(unit, x, y, scale)`: the best target around (x, y) along the x-sorted unit list (`walk`:
/// ee_combat's `search_along_list` from the unit); CBSL records it.
pub fn search_along_list<H: SrHost + ?Sized>(
    h: &mut H,
    unit: u64,
    x: i32,
    y: i32,
    scale: f32,
    walk: &mut Walk<'_>,
) -> u64 {
    let stats = h.stats(unit);
    let i = input(h, stats, [x, y], scale);
    let mut s = search(h, Kind::AlongList, unit);
    let out = walk(&i, None, &mut s);
    let trace = std::mem::take(&mut s.trace);
    if let Some(mut r) = s.record {
        r.i32(capture_id(h, unit));
        r.i32(x);
        r.i32(y);
        // the scaled range, as the C++ search's record had it (it wrote its inScale after `inScale = theRange * inScale`)
        r.f32(i.range * scale);
        r.i32((trace.len() / 3) as i32);
        trace.iter().for_each(|&v| r.i32(v));
        r.i32(capture_id(h, out.best));
        r.i32(out.score);
        h.commit(&r);
    }
    out.best
}

/// The pursuer walk: ee_combat's `pursuer_of(unit, x, y)` over the callbacks.
pub type PursuerWalk<'w> = dyn FnMut(u64, i32, i32, &mut dyn SearchCallbacks) -> u64 + 'w;

/// `EEGetPursuerOf(unit)`: the nearest unit that attacks or gathers from the unit (its complex unit); CBPU records it.
pub fn pursuer_of<H: SrHost + ?Sized>(h: &mut H, unit: u64, walk: &mut PursuerWalk<'_>) -> u64 {
    let EeCombatSearchIn { unit_x: x, unit_y: y, .. } = h.stats(unit);
    let mut s = search(h, Kind::Pursuer, unit);
    let pursuer = walk(unit, x, y, &mut s);
    let trace = std::mem::take(&mut s.trace);
    let record = s.record;
    let result = if pursuer != 0 { h.complex(pursuer) } else { 0 };
    if let Some(mut r) = record {
        r.i32(capture_id(h, unit));
        r.i32(x);
        r.i32(y);
        r.i32((trace.len() / 2) as i32);
        trace.iter().for_each(|&v| r.i32(v));
        r.i32(capture_id(h, result));
        h.commit(&r);
    }
    result
}

/// `EEFindNewTarget`'s screen and tests (the C++'s `EENewTargetHost`).
struct NewTarget<'h, H: SrHost + ?Sized> {
    h: &'h mut H,
    screen: u64,
    unit: u64,
    ignore_argument: i64,
}

impl<H: SrHost + ?Sized> TargetCallbacks for NewTarget<'_, H> {
    fn screen(&mut self, unit: u64) -> bool {
        self.h.screen_unit(self.unit, self.screen, unit)
    }
    fn check_target(&mut self, t: u64, skip_kind: bool) -> TargetCheck {
        let technology = if skip_kind { TechnologyOwner::Skip } else { TechnologyOwner::Observer };
        let c = self.h.candidate(self.unit, t, technology);
        TargetCheck { enemy: c.enemy && !c.disabled, nature: c.nature, kind_six: c.kind_six }
    }
    fn attacked_by(&mut self, t: u64) -> bool {
        self.h.attacked_by(self.unit, t)
    }
    fn can_target_class(&mut self, t: u64) -> bool {
        self.h.can_target(self.unit, t)
    }
    fn foundation(&mut self, t: u64) -> bool {
        self.h.foundation(t)
    }
    fn seen(&mut self, t: u64) -> bool {
        self.h.seen(self.unit, t)
    }
    fn part_left_out(&mut self, t: u64) -> bool {
        self.h.part_left_out(t, t)
    }
    fn can_attack_class(&mut self, t: u64) -> bool {
        let class = self.h.class(t);
        self.h.can_attack_class(self.unit, class)
    }
    fn ignored(&mut self, t: u64) -> bool {
        self.h.has_ignored(self.unit) && self.h.ignored(self.unit, t, self.ignore_argument != 0)
    }
}

/// The new target walk: ee_combat's `units_in_area` then `choose_target` (the candidates, the index chosen).
pub type TargetWalk<'w> = dyn FnMut(&EeCombatFindTargetIn, &mut dyn TargetCallbacks) -> (Vec<u64>, Option<usize>) + 'w;

/// `EEFindNewTarget(screen, goal, unit, tile, radius, arg6, arg7)`: gives the unit's goal the first enemy near the
/// tile that passes the screen (`EERetargetAttack`); false when none. CBFT records it.
#[allow(clippy::too_many_arguments)]
pub fn find_new_target<H: SrHost + ?Sized>(
    h: &mut H,
    screen: u64,
    goal: u64,
    unit: u64,
    tile: (i32, i32),
    radius: i32,
    skip_kind: bool,
    ignore_argument: i64,
    walk: &mut TargetWalk<'_>,
) -> bool {
    let i = EeCombatFindTargetIn {
        left: tile.0.wrapping_sub(radius),
        top: tile.1.wrapping_sub(radius),
        right: tile.0.wrapping_add(radius),
        bottom: tile.1.wrapping_add(radius),
        skip_kind: i32::from(skip_kind),
    };
    let (units, choice) = walk(&i, &mut NewTarget { h, screen, unit, ignore_argument });
    if let Some(n) = choice {
        h.retarget(unit, goal, units[n]);
    }
    if let Some(mut r) = h.begin_record(TAG_CBFT) {
        r.i32(capture_id(h, unit));
        r.i32(tile.0);
        r.i32(tile.1);
        r.i32(radius);
        r.i32(i32::from(skip_kind));
        r.i32(ignore_argument as i32);
        r.i32(units.len() as i32);
        for &u in &units {
            let id = capture_id(h, u);
            r.i32(id);
        }
        r.i32(i32::from(choice.is_some()));
        let chosen = choice.map_or(0, |n| units[n]);
        r.i32(capture_id(h, chosen));
        h.commit(&r);
    }
    choice.is_some()
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::combat::search_ffi::SearchWorld;
    use crate::combat::walks_ffi::TargetWorld;

    use crate::app::capture::Recording;
    use std::sync::Arc;

    /// Keep the map and recorder from the same session while scoring runs outside the world read.
    pub(crate) struct SearchSource {
        publication: crate::world::WorldRead,
        recording: Arc<Recording>,
    }

    impl SearchSource {
        pub(crate) fn read(world: &crate::World) -> Self {
            Self {
                publication: crate::world::view::WorldPublication::from_world(world).read(),
                recording: world.shared.recording.clone(),
            }
        }
    }

    #[derive(Default)]
    struct Game<'a> {
        owner: Option<&'a dyn crate::world::game_hooks::GameWorld>,
        recording: Option<Arc<Recording>>,
        screen: Option<TargetScreen>,
    }

    impl Game<'_> {
        fn world_owner(&self) -> &dyn crate::world::game_hooks::GameWorld {
            self.owner.unwrap_or(&crate::astar::world_view::RegisteredWorld)
        }
    }

    use crate::units::{cu_body, cu_fwd_view, cu_small, cu_world, host_fwd, rec, uc_is, uck_dispatch, uu_body};
    impl SrHost for Game<'_> {
        fn stats(&mut self, unit: u64) -> EeCombatSearchIn {
            let mut recording = None;
            let stats = self.world_owner().inspect(|world| {
                recording = Some(world.shared.recording.clone());
                let Some((source, cls)) = rec::unit_and_class_in(world, unit) else {
                    return EeCombatSearchIn::default();
                };
                search_stats(world, source, cls)
            });
            self.recording = recording;
            stats
        }
        fn candidate(&mut self, unit: u64, t: u64, technology: TechnologyOwner) -> Candidate {
            use crate::units::player::PlayerQuery;
            self.world_owner()
                .inspect(|w| {
                    let (target, class) = rec::unit_and_class_in(w, t)?;
                    let observer = rec::unit_in(w, unit)?;
                    // List searches use the candidate's tree. Retargeting uses the observer's.
                    let owner = match technology {
                        TechnologyOwner::Skip => None,
                        TechnologyOwner::Target => Some(target),
                        TechnologyOwner::Observer => Some(observer),
                    };
                    let kind_six = owner.zip(class).is_some_and(|(owner, class)| {
                        let player = rec::player_handle_in(w, owner.rts.mPlayer);
                        player != 0
                            && crate::tech::nodes::PlayerTechnology(class.fields.mTechnology)
                                .read(w, player)
                                .and_then(|node| w.tech().node_data(node))
                                .is_some_and(|data| data.fields.mKind == 6)
                    });
                    Some(Candidate { kind_six, ..candidate(w, observer, Some(target)) })
                })
                .unwrap_or_default()
        }
        fn neighbors(&mut self, unit: u64) -> [u64; 2] {
            self.world_owner().inspect(|w| neighbors(w.units(), unit))
        }
        fn dummy_head(&mut self, unit: u64) -> bool {
            host_fwd::is_dummy_head(unit)
        }
        fn complex(&mut self, unit: u64) -> u64 {
            self.world_owner().inspect(|w| rec::complex_handle_in(w, unit))
        }
        fn id(&mut self, unit: u64) -> i32 {
            self.world_owner().inspect(|w| rec::unit_in(w, unit).map_or(0, |u| u.rts.mUnitID as i32))
        }
        fn class(&mut self, unit: u64) -> u64 {
            self.world_owner().inspect(|w| rec::unit_class_handle_in(w, unit))
        }
        fn attacked_by(&mut self, unit: u64, t: u64) -> bool {
            crate::combat::cg_context::with_stored_query(unit, 0, |h| crate::combat::leaves::is_attacked_by(h, unit, t))
        }
        fn foundation(&mut self, t: u64) -> bool {
            self.world_owner().inspect(|w| cu_fwd_view::is_foundation_in(w, t))
        }
        fn seen(&mut self, unit: u64, t: u64) -> bool {
            let player = self
                .world_owner()
                .inspect(|world| rec::player_handle_in(world, rec::unit_in(world, unit).and_then(|u| u.rts.mPlayer)));
            crate::combat::cg_query::is_seen_by_for(self.owner, t, player, true)
        }
        fn other_continent(&mut self, unit: u64, t: u64) -> bool {
            cu_world::is_on_other_continent_than(&mut cu_body::game::Game::default(), unit, t)
        }
        fn part_left_out(&mut self, t: u64, complex: u64) -> bool {
            let class = self.world_owner().inspect(|w| rec::unit_class_handle_in(w, t));
            uck_dispatch::game::part_left_out(class, complex)
        }
        fn priest(&mut self, class: u64) -> bool {
            uc_is::is_priest(class)
        }
        fn can_convert(&mut self, unit: u64, t: u64) -> bool {
            uu_body::game::can_priest_convert(unit, t)
        }
        fn can_attack_class(&mut self, unit: u64, class: u64) -> bool {
            host_fwd::can_attack_class(unit, class)
        }
        fn has_ignored(&mut self, unit: u64) -> bool {
            self.world_owner().inspect(|w| rec::unit_in(w, unit).is_some_and(|u| !u.complex.mIgnoredTargets.is_empty()))
        }
        fn ignored(&mut self, unit: u64, t: u64, check_location: bool) -> bool {
            cu_small::is_target_ignored(&mut cu_body::game::Game::default(), unit, t, check_location)
        }
        fn ignore(&mut self, unit: u64, t: u64) {
            cu_small::ignore_target(&mut cu_body::game::Game::default(), unit, t)
        }
        fn pursuing(&mut self, t: u64, unit: u64, include_gather: bool) -> bool {
            host_fwd::pursuing(t, unit, include_gather)
        }
        fn retarget(&mut self, unit: u64, goal: u64, t: u64) {
            uu_body::retarget_attack(&mut uu_body::game::Game::new(()), unit, goal, t)
        }
        fn distance_squared(&mut self, unit: u64, t: u64, x: f32, y: f32) -> f32 {
            crate::combat::cg_query::cgq_hit_distance_squared(unit, t, x, y)
        }
        fn attack_factor(&mut self, unit: u64, t: u64) -> f32 {
            crate::combat::captured::ee_combat_attack_factor_of(unit, t, None)
        }
        fn line_blocked(&mut self, unit: u64, target: u64, line: &mut EeUnitsSrLine) -> bool {
            crate::units::uu_line::game::ee_units_lf_line_blocked(
                unit,
                target,
                &mut line.blocker,
                &mut line.x,
                &mut line.y,
            ) != 0
        }
        fn reachable(&mut self, unit: u64, target: u64, tile: &mut [i32; 2]) -> bool {
            let [tx, ty] = tile;
            crate::combat::cg_query::cgq_is_attack_reachable(unit, target, tx, ty)
        }
        fn footprint_tile(&mut self, unit: u64, target: u64, tile: &mut [i32; 2]) {
            let (_, x, y) =
                self.world_owner().inspect(|w| crate::units::eu_body::game::nearest_tile_in(w, (unit, target)));
            tile[0] = x as i32;
            tile[1] = y as i32;
        }
        fn screen_unit(&mut self, _unit: u64, _screen: u64, candidate: u64) -> bool {
            match self.screen {
                Some(TargetScreen::NearOld { target, range }) => {
                    crate::combat::cg_query::cgq_near_old_screen(candidate, target, range)
                }
                Some(TargetScreen::Melee { unit, range }) => {
                    // The walk only runs when this session supplied a map.
                    let Some(owner) = &self.recording else { return false };
                    let hp =
                        self.world_owner().inspect(|w| rec::unit_in(w, candidate).map_or(0, |u| u.unit.mHitPoints));
                    crate::combat::screen::ee_units_melee_screen(owner, unit, candidate, hp, range)
                }
                None => false,
            }
        }
        fn can_target(&mut self, unit: u64, target: u64) -> bool {
            let input = self.world_owner().inspect(|w| {
                let (_, class) = rec::unit_and_class_in(w, target)?;
                Some(crate::units::uh_body::targetable_input(w, unit, crate::world::ClassView::from_class(class?)))
            });
            // Anti-air exceptions can reacquire the world for damage factors.
            input.is_some_and(|i| crate::combat::leaves::can_target_class(&i))
        }
        fn targeting_table(&mut self) -> [i32; 30] {
            let mut t = [0i32; 30];
            ee_data::tables::ee_data_ai_targeting_table(&mut t);
            t
        }
        fn begin_record(&self, tag: u32) -> Option<Record> {
            let owner = self.recording.as_ref()?;
            owner.active().then(|| Record::for_recording(tag, owner.clone()))
        }
        fn commit(&mut self, record: &Record) {
            record.commit();
        }
    }

    pub fn search_target_in(
        owner: &dyn crate::world::game_hooks::GameWorld,
        unit: u64,
        area: [i32; 4],
        [x, y]: [i32; 2],
        scale: f32,
    ) -> u64 {
        // Snapshot stats and the current tick before any scoring callbacks.
        // The publication and recorder survive the world read. A search without
        // published regions still contributes its empty capture.
        let (source, stats) = owner.inspect(|world| {
            let source = SearchSource::read(world);
            let mut stats = rec::unit_and_class_in(world, unit)
                .map(|(u, cls)| {
                    let mut stats = search_stats(world, u, cls);
                    let m = &u.physical_model.location.m;
                    stats.position_x = m[0][3];
                    stats.position_y = m[1][3];
                    stats
                })
                .unwrap_or_default();
            stats.tick_random = source.publication.view().and_then(|v| v.physics()).map_or(0, |p| p.mTickRandom);
            (source, stats)
        });
        let regions = rec::published_map(&source.publication).and_then(|m| m.unit_regions_ref());
        let mut game = Game { owner: Some(owner), screen: None, recording: Some(source.recording) };
        search_target(&mut game, unit, area, [x, y], regions, stats, scale, &mut |i, table, calls| {
            let Some(table) = table else { return EeCombatSearchOut::default() };
            crate::combat::search::search_target(i, &mut SearchWorld { unit_regions: Some(table), calls })
        })
    }

    pub fn ee_units_sr_search_target(unit: u64, area: [i32; 4], [x, y]: [i32; 2], scale: f32) -> u64 {
        search_target_in(&crate::astar::world_view::RegisteredWorld, unit, area, [x, y], scale)
    }

    pub fn search_along_list_in(
        owner: &dyn crate::world::game_hooks::GameWorld,
        unit: u64,
        [x, y]: [i32; 2],
        scale: f32,
    ) -> u64 {
        let mut game = Game { owner: Some(owner), ..Default::default() };
        search_along_list(&mut game, unit, x, y, scale, &mut |i, _r, calls| {
            crate::combat::search::search_along_list(i, unit, &mut SearchWorld { unit_regions: None, calls })
        })
    }

    /// `EESearchTargetAlongList` (`unit` the searching unit, as an `EEUnit*` in the list).
    pub fn ee_units_sr_search_along_list(unit: u64, x: i32, y: i32, scale: f32) -> u64 {
        search_along_list_in(&crate::astar::world_view::RegisteredWorld, unit, [x, y], scale)
    }

    pub fn pursuer_of_in(owner: &dyn crate::world::game_hooks::GameWorld, unit: u64) -> u64 {
        let mut game = Game { owner: Some(owner), ..Default::default() };
        pursuer_of(&mut game, unit, &mut |u, x, y, calls| {
            crate::combat::pursuer::pursuer_of(u, x, y, &mut SearchWorld { unit_regions: None, calls })
        })
    }

    /// `EEGetPursuerOf`
    pub fn ee_units_sr_pursuer_of(unit: u64) -> u64 {
        pursuer_of_in(&crate::astar::world_view::RegisteredWorld, unit)
    }

    /// `EEFindNewTarget(screen, goal, unit, (x, y), radius, skip_kind, ignore_argument)` (units round 19: its C++
    /// callers and their screens are Rust's)
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn find_new_target_screened(
        source: Option<SearchSource>,
        screen: &TargetScreen,
        goal: u64,
        unit: u64,
        x: i32,
        y: i32,
        radius: i32,
        skip_kind: u8,
        ignore_argument: i32,
    ) -> u8 {
        let tile = (x, y);
        let publication = source.as_ref().map(|s| &s.publication);
        let mut game =
            Game { owner: None, screen: Some(*screen), recording: source.as_ref().map(|s| s.recording.clone()) };
        u8::from(find_new_target(
            &mut game,
            0,
            goal,
            unit,
            tile,
            radius,
            skip_kind != 0,
            i64::from(ignore_argument),
            &mut |i, calls| {
                publication
                    .and_then(rec::published_map)
                    .and_then(|m| m.unit_regions_ref())
                    .map(|unit_regions| {
                        let mut w = TargetWorld { unit_regions, calls };
                        let units = crate::combat::walks::units_in_area(i, &mut w);
                        let choice = crate::combat::walks::choose_target(&units, i.skip_kind != 0, &mut w);
                        (units, choice)
                    })
                    .unwrap_or_default()
            },
        ))
    }
}

#[cfg(test)]
#[path = "uu_search_tests.rs"]
mod tests;
