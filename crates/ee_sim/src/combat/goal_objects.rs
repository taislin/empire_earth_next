//! Simulation host and record access for attack and heal goals.
use crate::combat::goals::CombatGoal;
use crate::combat::world_views::{inspect_or_global, read_player_for, update_or_global, write_unit_for};
use crate::units::goal_obj::GoalFile;
use crate::units::rust_goal::{GoalHost as UnitGoalHost, GoalService, OpHost};
use crate::world::goal::GoalKind;
use crate::world::UnitView;

/// `kActionInitialAttackState` (ee/EEUnitAction.h).
pub const ACTION_INITIAL_ATTACK_STATE: i64 = 2016;
/// `kActionCheckRange`: the attack goals' first action.
pub const ACTION_CHECK_RANGE: i32 = 2013;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attacker {
    pub human: bool,
    pub projectile: bool,
    pub priest: bool,
}

/// Values recorded after a goal call. Keep signed tiles and raw float bits
/// separate until the final little-endian capture record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalCapture {
    Destination { kind: u8, grouped: bool, point: [u32; 3], tile: [i32; 2] },
    Suits { kind: u8, result: bool, point: [u32; 3] },
    HealWork { elapsed: u32 },
}

impl GoalCapture {
    fn emit(self, [unit, target]: [u32; 2], hp: i32, fold: impl FnOnce(crate::combat::capture_fold::Batch, &[u8])) {
        use crate::combat::capture_fold::Batch;

        let words = match self {
            Self::Destination { kind, grouped, point: [x, y, z], tile: [tx, ty] } => {
                [1, u32::from(kind), unit, target, u32::from(grouped), x, y, z, tx as u32, ty as u32]
            }
            Self::Suits { kind, result, point: [x, y, z] } => {
                [2, u32::from(kind), unit, target, u32::from(result), x, y, z, 0, 0]
            }
            Self::HealWork { elapsed } => {
                let words = [6, unit, target, hp as u32, elapsed];
                return fold(Batch::Shots, words.map(u32::to_le_bytes).as_flattened());
            }
        };
        fold(Batch::GoalObjects, words.map(u32::to_le_bytes).as_flattened());
    }
}

/// Combat goal operations supplied by the simulation or a test host.
pub trait GoalHost {
    fn file(&mut self) -> impl GoalFile + '_;
    fn world_owner(&self) -> Option<&dyn crate::world::game_hooks::GameWorld> {
        None
    }
    fn capture(&mut self, unit: u64, target: u64, sample: GoalCapture) {
        #[cfg(not(test))]
        {
            let Some((owner, ids, hp)) = inspect_or_global(self.world_owner(), |w| {
                if !w.shared.recording.active() {
                    return None;
                }
                let lookup =
                    |handle| crate::combat::world_views::unit_id_in(w, handle).and_then(|id| w.units().get(id));
                let unit = lookup(unit);
                let target = lookup(target);
                Some((
                    w.shared.recording.clone(),
                    [unit.map_or(0, |u| u.rts.mUnitID), target.map_or(0, |u| u.rts.mUnitID)],
                    target.map_or(0, |u| u.unit.mHitPoints),
                ))
            }) else {
                return;
            };
            sample.emit(ids, hp, |which, data| owner.fold_combat(which, data));
        }
        #[cfg(test)]
        panic!("unexpected combat capture {unit} {target} {sample:?}")
    }
    fn step(&mut self, kind: CombatGoal, unit: u64, goal: u64, target: u64) {
        #[cfg(not(test))]
        {
            use crate::combat::cg_goal::game::{step_for_owner, GoalStepCall};
            step_for_owner(self.world_owner(), GoalStepCall { kind, unit, goal, target });
        }
        #[cfg(test)]
        panic!("unexpected step {kind:?} {unit} {goal} {target}")
    }
    fn evaluate(&mut self, kind: CombatGoal, unit: u64, event: u32, target: u64, goal: u64) -> i32 {
        #[cfg(not(test))]
        {
            use crate::combat::cg_goal::game::{condition_for_owner, GoalConditionCall};
            condition_for_owner(self.world_owner(), GoalConditionCall { kind, unit, event, target, goal, class: 0 })
        }
        #[cfg(test)]
        panic!("unexpected condition {kind:?} {unit} {event} {target} {goal}")
    }
    #[cfg(test)]
    fn records_world(&self) -> Option<&crate::World> {
        None
    }
    // These three text-only requests used to fall through the live host
    // unanswered. Keep the zeros in dumps and debug strings. Gameplay uses
    // the real unit_id, tile and hit_points below.
    fn text_id(&mut self, _unit: u64) -> u32 {
        0
    }
    fn text_tile(&mut self, _unit: u64) -> (i32, i32) {
        (0, 0)
    }
    fn text_health(&mut self, _unit: u64) -> i32 {
        0
    }

    fn unit_id(&mut self, unit: u64) -> u32 {
        query(self.world_owner(), unit, |_, u| Some(u.id()))
    }
    fn tile(&mut self, unit: u64) -> [i32; 2] {
        query(self.world_owner(), unit, |_, u| Some([u.rts_fields().mTileX, u.rts_fields().mTileY]))
    }
    fn location(&mut self, unit: u64) -> [u32; 3] {
        query(self.world_owner(), unit, |w, u| Some(u.location_in(w).map(f32::to_bits)))
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        query(self.world_owner(), unit, |_, u| Some(u.unit_fields().mHitPoints))
    }
    fn max_hit_points(&mut self, unit: u64) -> i32 {
        query(self.world_owner(), unit, |_, u| Some(u.stats()?.upgrade().fields.mMaxHitPoints))
    }
    fn on_tile(&mut self, unit: u64) -> bool {
        query(self.world_owner(), unit, |_, u| Some(u.has_tile_node()))
    }
    fn complex(&mut self, unit: u64) -> u64 {
        query(self.world_owner(), unit, |w, u| Some(u.complex_unit_handle_in(w)))
    }
    fn linked_parts(&mut self, unit: u64) -> u8 {
        query(self.world_owner(), unit, |w, u| Some(linked_parts(w, u)))
    }
    fn family(&mut self, unit: u64) -> u32 {
        query(self.world_owner(), unit, |w, u| Some(u.class_in(w)?.unit_class().fields.mFamily))
    }
    fn category(&mut self, unit: u64) -> u32 {
        query(self.world_owner(), unit, |w, u| Some(u.class_in(w)?.unit_class().fields.mCategory))
    }
    fn velocity(&mut self, unit: u64) -> f32 {
        query(self.world_owner(), unit, |_, u| Some(u.complex_fields().mVelocity))
    }
    fn player(&mut self, unit: u64) -> u64 {
        query(self.world_owner(), unit, |w, u| Some(u.player_in(w)?.handle()))
    }
    fn ammo_type(&mut self, unit: u64) -> i32 {
        query(self.world_owner(), unit, |w, u| Some(u.class_in(w)?.unit_class().fields.mAmmoType))
    }
    fn has_group(&mut self, unit: u64) -> bool {
        query(self.world_owner(), unit, |_, u| Some(u.active_group_handle() != 0))
    }
    fn has_projectile(&mut self, unit: u64) -> bool {
        query(self.world_owner(), unit, |w, u| {
            Some(w.class(u.class_in(w)?.unit_class().links.mProjectileClass?).is_some())
        })
    }
    fn path_attempts(&mut self, goal: u64) -> i32 {
        crate::units::goal_obj::goal_path_attempts(goal)
    }
    fn can_damage(&mut self, unit: u64, ammo: i32) -> bool {
        query(self.world_owner(), unit, |w, u| {
            let class = u.class_in(w)?;
            let fields = &class.unit_class().fields;
            Some(!fields.mIsFlare && w.unit_classes().damage_factor(fields.mFamily as i32, ammo) > 0.0)
        })
    }
    fn heal_environment(&mut self) -> (bool, i32) {
        inspect_or_global(self.world_owner(), |w| {
            crate::world::WorldView::from_world(w)
                .map_or((false, 0), |view| (view.in_cinematic(), view.tick_ms() as i32))
        })
    }
    fn player_id(&mut self, player: u64) -> u32 {
        read_player_for(self.world_owner(), player, |p| p.rts.mPlayerID).unwrap_or(0)
    }
    fn is_enemy(&mut self, player: u64, other: u32) -> bool {
        read_player_for(self.world_owner(), player, |p| p.saved.mEnemies.get(other as usize).copied().unwrap_or(0) != 0)
            .unwrap_or(false)
    }
    fn attackers(&mut self, unit: u64) -> u32 {
        query(self.world_owner(), unit, |_, u| Some(u.complex_fields().mNumAttackers))
    }
    fn add_attacker(&mut self, unit: u64) {
        write_unit_for(self.world_owner(), unit, |u| u.complex.mNumAttackers = u.complex.mNumAttackers.wrapping_add(1));
    }
    fn remove_attacker(&mut self, unit: u64) {
        write_unit_for(self.world_owner(), unit, |u| u.complex.mNumAttackers = u.complex.mNumAttackers.wrapping_sub(1));
    }
    fn begin_attack(&mut self, unit: u64, restored_live: bool) {
        let player = self.player(unit);
        if player != 0 {
            crate::units::player::with_player_mut(crate::units::player::PlayerLookup::SlotOf(player), |pl| {
                if pl.fields.mNumAttacks == 0 && !restored_live {
                    pl.saved.mCombatState = 2;
                }
                pl.fields.mNumAttacks = pl.fields.mNumAttacks.wrapping_add(1);
            });
        }
    }
    fn end_attack(&mut self, unit: u64) {
        let player = self.player(unit);
        if player != 0 {
            crate::units::player::with_player_mut(crate::units::player::PlayerLookup::SlotOf(player), |pl| {
                pl.fields.mNumAttacks = pl.fields.mNumAttacks.wrapping_sub(1);
                if pl.fields.mNumAttacks == 0 {
                    pl.saved.mCombatState = 1;
                }
            });
        }
    }
    fn attacker(&mut self, unit: u64) -> Attacker {
        #[cfg(not(test))]
        {
            if unit == 0 {
                return Attacker::default();
            }
            let Some((player, projectile, priest)) = inspect_or_global(self.world_owner(), |w| {
                let u = UnitView::from_world_handle(w, unit)?;
                let player = u.player_in(w).map_or(0, |p| p.handle());
                let class = u.class_in(w)?;
                Some((
                    player,
                    class.unit_class().fields.mIsProjectile,
                    matches!(class.category(), 0xd | 0xe | 0x1a | 0x1e),
                ))
            }) else {
                return Attacker::default();
            };
            // The host call may reenter the simulation after the read ends.
            let human = crate::units::uu::UuHost::is_human(&mut crate::units::uu_host::Game, player);
            Attacker { human, projectile, priest }
        }
        #[cfg(test)]
        panic!("unexpected attacker {unit}")
    }
    fn attack_part(&mut self, unit: u64, target: u64) -> u64 {
        crate::units::uu_direct::attack_part(unit, target)
    }
    fn attack_position(&mut self, attacker: u64, target: u64, firing: bool, point: &mut [f32; 3]) {
        #[cfg(not(test))]
        crate::combat::cg_query::attack_position_for(self.world_owner(), firing, (attacker, target), point);
        #[cfg(test)]
        panic!("unexpected attack position {attacker} {target} {firing} {point:?}")
    }
    fn can_reach(&mut self, unit: u64, tile: [i32; 2]) -> bool {
        #[cfg(not(test))]
        return crate::units::cu_world::can_reach_tile(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            tile[0].into(),
            tile[1].into(),
        );
        #[cfg(test)]
        panic!("unexpected reach {unit} {tile:?}")
    }
    fn can_heal(&mut self, unit: u64, target: u64) -> bool {
        #[cfg(not(test))]
        return crate::units::uu_fill::game::ee_units_lf_can_heal(unit, target) != 0;
        #[cfg(test)]
        panic!("unexpected heal {unit} {target}")
    }
    fn release_heal_effect(&mut self, unit: u64) {
        #[cfg(not(test))]
        crate::units::cu_small::release_heal_effect(&mut crate::units::cu_body::game::Game::default(), unit);
        #[cfg(test)]
        panic!("unexpected heal release {unit}")
    }
    #[cfg(not(test))]
    fn unit_host(&self) -> OpHost<'_>;
    #[cfg(test)]
    fn unit_host(&self) -> OpHost<'_> {
        panic!("expected a live unit host")
    }
    fn verify_target(&mut self, attacker: u64, target: u64) {
        (self.unit_host().0.op)(GoalService::VerifyTarget { attacker, target });
    }
    fn reference(&mut self, unit: u64) {
        self.unit_host().reference(unit, false);
    }
    fn dereference(&mut self, unit: u64) {
        self.unit_host().dereference(unit, false);
    }
    fn find_unit(&mut self, id: u32, complex: bool) -> u64 {
        self.unit_host().find_unit(id, complex)
    }
    fn restore_target(&mut self, id: u32) -> u64 {
        crate::units::gather::GatherHost::restore_target(&mut self.unit_host(), id, false)
    }
    fn start_attack(&mut self, unit: u64) {
        self.unit_host().start_action(unit, ACTION_INITIAL_ATTACK_STATE);
    }
    fn set_hit_points(&mut self, unit: u64, hp: i32) {
        crate::units::build::BuildHost::set_hit_points(&mut self.unit_host(), unit, hp);
    }
    fn tell_group(&mut self, unit: u64, point: [u32; 3]) {
        #[cfg(not(test))]
        crate::units::group_host::notify_group(unit, point.map(f32::from_bits));
        #[cfg(test)]
        panic!("unexpected notification for unit {unit} at {point:?}");
    }
    fn allocate_goal(&mut self, kind: u8, arg: bool) -> u64;
    /// the unit's class's name (empty without a class)
    fn class_name(&mut self, _unit: u64) -> String {
        String::new()
    }
}

/// The common goal I/O block (`EeUnitsGoalIo`: same type, no mirror mismatch).
pub type EeCombatGoalIo = crate::units::rust_goal::EeUnitsGoalIo;

/// The common goal host (`EeUnitsGoalHost`: same type, no mirror mismatch).
pub type EeCombatGoalTable = crate::units::rust_goal::EeUnitsGoalHost;

/// The combat adapter borrows the goal's file and text context.
pub struct TableHost<'a>(pub &'a EeCombatGoalTable);

/// The original checks for an open file before each float transfer.
pub(crate) fn save_point(file: &mut impl GoalFile, point: [u32; 3]) -> i32 {
    for bits in point {
        if !file.is_open() {
            return 4;
        }
        let status = file.write_f32(f32::from_bits(bits));
        if status != 0 {
            return status;
        }
    }
    0
}

/// Keep partial reads, including a value written by a failing transfer.
pub(crate) fn load_point(file: &mut impl GoalFile, point: &mut [u32; 3]) -> i32 {
    for bits in point {
        if !file.is_open() {
            return 4;
        }
        let mut value = f32::from_bits(*bits);
        let status = file.read_f32(&mut value);
        *bits = value.to_bits();
        if status != 0 {
            return status;
        }
    }
    0
}

/// Return an owned answer, releasing the world before another host call.
fn query<R: Default>(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    read: impl FnOnce(&crate::World, &UnitView<'_>) -> Option<R>,
) -> R {
    inspect_or_global(owner, |w| UnitView::from_world_handle(w, unit).and_then(|u| read(w, &u))).unwrap_or_default()
}

/// Resolve both links in one snapshot. A stale arena id is not a live part.
fn linked_parts(w: &crate::World, u: &UnitView<'_>) -> u8 {
    u8::from(w.units().handle_of_opt(u.next_part_id()) != 0)
        | (u8::from(w.units().handle_of_opt(u.previous_part_id()) != 0) << 1)
}

impl GoalHost for TableHost<'_> {
    fn file(&mut self) -> impl GoalFile + '_ {
        ee_base::fs::CppFile(self.0.context.file)
    }
    fn unit_host(&self) -> OpHost<'_> {
        OpHost(self.0)
    }
    fn allocate_goal(&mut self, kind: u8, arg: bool) -> u64 {
        crate::units::goal_obj::goal_new(kind, arg)
    }
    fn class_name(&mut self, unit: u64) -> String {
        inspect_or_global(self.world_owner(), |w| {
            let u = w.units().get_by_handle(unit)?;
            let cls = w.unit_classes().get(u.unit.mUnitClass?)?;
            Some(cls.name_str().to_owned())
        })
        .unwrap_or_default()
    }
}

// ---- the records

/// An attack-ground goal: `mTarget`, the point attacked (float bits).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroundGoal {
    pub target: [u32; 3],
}

fn bits(p: [f32; 3]) -> [u32; 3] {
    [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]
}

/// The attack-ground goal's target point (float bits; 0 for a goal without a record).
pub fn ground_target_bits(goal: u64) -> [u32; 3] {
    ground_of(goal).target
}

/// Reads the goal-kind state of `goal` from `w`.
pub(crate) fn goal_kind_in(w: &crate::World, goal: u64) -> Option<&GoalKind> {
    w.goals().kind_state(goal)
}

pub(crate) fn with_goal_kind_for<R>(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    goal: u64,
    f: impl FnOnce(Option<&GoalKind>) -> R,
) -> R {
    inspect_or_global(owner, |w| f(goal_kind_in(w, goal)))
}

/// Runs `f` with the goal-kind state of `goal` under a single [`crate::World`] read lock.
pub(crate) fn with_goal_kind<R>(goal: u64, f: impl FnOnce(Option<&GoalKind>) -> R) -> R {
    with_goal_kind_for(None, goal, f)
}

pub(crate) fn set_goal_kind_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, goal: u64, kind: GoalKind) {
    update_or_global(owner, |w| w.goals_mut().set_kind_state(goal, kind));
}

/// Sets the goal-kind state of `goal` under a single [`crate::World`] write lock.
pub(crate) fn set_goal_kind(goal: u64, kind: GoalKind) {
    set_goal_kind_for(None, goal, kind);
}

fn ground_of_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, goal: u64) -> GroundGoal {
    with_goal_kind_for(owner, goal, |k| match k {
        Some(GoalKind::AttackGround(x)) => *x,
        _ => GroundGoal::default(),
    })
}

fn ground_of(goal: u64) -> GroundGoal {
    ground_of_for(None, goal)
}

// ---- the attack-ground goal's bodies

/// `EEUGAttackGround::GetDestination(inUnit, outLocation)`: where the unit stands when it can reach the target's tile,
/// else the target; the unit's group told. Returns the location's bits.
pub fn ground_destination<H: GoalHost>(h: &mut H, goal: u64, unit: u64) -> [u32; 3] {
    let target = ground_of(goal).target;
    let y = ee_base::math::um::floor(f32::from_bits(target[1]));
    let x = ee_base::math::um::floor(f32::from_bits(target[0]));
    let out = if h.can_reach(unit, [x as i32, y as i32]) { h.location(unit) } else { target };
    h.tell_group(unit, out);
    out
}

/// `EEUGAttackGround::GetOutOfSynchChecksum`'s own part: the target's coordinates' raw bits summed (`long`s).
pub fn ground_checksum(goal: u64) -> i32 {
    let t = ground_of(goal).target;
    (t[2] as i32).wrapping_add((t[0] as i32).wrapping_add(t[1] as i32))
}

/// `Save`'s own part after the base goal's: the target point (`GE3DPoint::Save`: x, y, z as floats, the first error).
pub fn ground_save<H: GoalHost>(h: &mut H, goal: u64) -> i32 {
    save_point(&mut h.file(), ground_of(goal).target)
}

/// `Load`'s own part after the base goal's: the target point (`GE3DPoint::Load`: each coordinate read in place, the
/// first error stops; the ones read are kept).
pub fn ground_load<H: GoalHost>(h: &mut H, goal: u64) -> i32 {
    let mut t = ground_of(goal).target;
    let result = load_point(&mut h.file(), &mut t);
    set_goal_kind(goal, GoalKind::AttackGround(GroundGoal { target: t }));
    result
}

// ---- the C ABI (the accessors' reads; the bodies are goal_dispatch.rs's)

/// The attack-ground goal's target into `out` (0, 0, 0 for a goal without a record).
pub fn ee_combat_ground_target(goal: u64, out: &mut [f32; 3]) {
    let t = ground_of(goal).target;
    *out = [f32::from_bits(t[0]), f32::from_bits(t[1]), f32::from_bits(t[2])];
}

pub(crate) fn ground_target_point_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    goal: u64,
) -> ee_base::math::types::Ge3DPoint {
    let t = ground_of_for(owner, goal).target;
    ee_base::math::types::Ge3DPoint { x: f32::from_bits(t[0]), y: f32::from_bits(t[1]), z: f32::from_bits(t[2]) }
}

/// The attack-ground goal's target point by value (`GetGroundTarget()`).
pub fn ee_combat_ground_target_point(goal: u64) -> ee_base::math::types::Ge3DPoint {
    ground_target_point_for(None, goal)
}

/// A new attack-ground goal's record (its target point).
pub fn ground_create(goal: u64, point: [f32; 3]) {
    set_goal_kind(goal, GoalKind::AttackGround(GroundGoal { target: bits(point) }));
}

pub(crate) fn goal_drop_for(owner: Option<&dyn crate::world::game_hooks::GameWorld>, goal: u64) {
    update_or_global(owner, |w| w.goals_mut().clear_kind_state(goal));
}

/// The goal object goes: its record with it (any kind).
pub fn goal_drop(goal: u64) {
    goal_drop_for(None, goal);
}

#[cfg(test)]
#[path = "goal_objects_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) mod test_file {
    use super::GoalFile;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Field {
        U32(u32),
        I32(i32),
        Bool(bool),
        Float(u32),
    }

    #[derive(Default)]
    pub struct File<const ERROR: i32> {
        pub fields: Vec<Field>,
        pub read_at: usize,
        pub fail_at: Option<usize>,
        pub closed: bool,
    }

    impl<const ERROR: i32> File<ERROR> {
        fn write(&mut self, value: Field) -> i32 {
            if self.fail_at == Some(self.fields.len()) {
                return ERROR;
            }
            self.fields.push(value);
            0
        }

        fn read(&mut self, read: impl FnOnce(Field)) -> i32 {
            if self.fail_at == Some(self.read_at) {
                return ERROR;
            }
            read(self.fields[self.read_at]);
            self.read_at += 1;
            0
        }
    }

    impl<const ERROR: i32> GoalFile for &mut File<ERROR> {
        fn is_open(&mut self) -> bool {
            !self.closed
        }
        fn write_u32(&mut self, v: u32) -> i32 {
            self.write(Field::U32(v))
        }
        fn write_i32(&mut self, v: i32) -> i32 {
            self.write(Field::I32(v))
        }
        fn write_bool(&mut self, v: bool) -> i32 {
            self.write(Field::Bool(v))
        }
        fn write_f32(&mut self, v: f32) -> i32 {
            self.write(Field::Float(v.to_bits()))
        }
        fn read_u32(&mut self, v: &mut u32) -> i32 {
            self.read(|field| match field {
                Field::U32(x) => *v = x,
                _ => panic!("expected u32, got {field:?}"),
            })
        }
        fn read_i32(&mut self, v: &mut i32) -> i32 {
            self.read(|field| match field {
                Field::I32(x) => *v = x,
                _ => panic!("expected i32, got {field:?}"),
            })
        }
        fn read_bool(&mut self, v: &mut bool) -> i32 {
            self.read(|field| match field {
                Field::Bool(x) => *v = x,
                _ => panic!("expected bool, got {field:?}"),
            })
        }
        fn read_f32(&mut self, v: &mut f32) -> i32 {
            self.read(|field| match field {
                Field::Float(x) => *v = f32::from_bits(x),
                _ => panic!("expected float, got {field:?}"),
            })
        }
    }
}
