//! Per-tick unit behavior, including the animation clock, turret movement, terrain effects,
//! garrison healing, regeneration and region membership. Combat captures are emitted in
//! execution order, after releasing the borrow that provided each input.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::animate::{animate as animate_clock, EeUnitsAnimateIn};
use crate::units::turret::{turn_turrets as turn, EeUnitsTurretsIn};
use crate::units::uc_body::*;
use ee_base::math::transform::RotationOrder;
use ee_base::math::types::GeTransformation;
use ee_base::math::um::{floor, um_arctan2};

const GOAL_ATTACK_UNIT: u8 = crate::unit_ids::EEUnitGoalKind::kGoalAttackUnit as u8;
const GOAL_ATTACK_GROUND: u8 = crate::unit_ids::EEUnitGoalKind::kGoalAttackGround as u8;
const GOAL_CAST_CALAMITY: u8 = crate::unit_ids::EEUnitGoalKind::kGoalCastCalamity as u8;
const GOAL_HEAL_UNIT: u8 = crate::unit_ids::EEUnitGoalKind::kGoalHealUnit as u8;
const TERRAIN_SNOW: i32 = 5;
const TERRAIN_DEEP_WATER: i32 = 1;
const TERRAIN_SHALLOW_WATER: i32 = 10;
/// the horse breath's tag point kind and the ripples'
#[cfg(not(test))]
pub(super) const TAGS_HORSE_BREATH: i32 = 0x16;

/// Sample after the graphics tag callback, releasing the unit and its tile
/// before asking the environment for the current storm coverage.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum BreathWeather {
    Cold,
    CheckStorm([i32; 2]),
    MissingUnit,
}

impl super::step::UnitStep<'_> {
    pub(super) fn breath_weather(self, time: f32) -> BreathWeather {
        if !(time < 0.45 && time > 0.075) {
            return BreathWeather::Cold;
        }
        let Some(unit) = self.key.and_then(|key| self.world.units().get(key)) else {
            return BreathWeather::MissingUnit;
        };
        let tile = unit.rts.mTile.and_then(|pos| self.world.map()?.tile_at_pos(pos));
        if tile.is_some_and(|t| t.terrain_type() == TERRAIN_SNOW) {
            BreathWeather::Cold
        } else {
            BreathWeather::CheckStorm([unit.rts.mTileX, unit.rts.mTileY])
        }
    }
}

/// A placed unit's tile and complex handle are captured before editing the active map.
pub trait UcRegions {
    fn region_member(&mut self, simple: u64) -> Option<([i32; 2], u64)>;
    fn edit_regions(&mut self, edit: impl FnOnce(&mut crate::combat::regions::EeCombatUnitRegions));
}

/// Tick-local copy. No reference to a unit or class survives the graphics lookup.
pub(super) struct AnimationSnapshot {
    random: std::sync::Arc<ee_base::random::RandomStream>,
    graphics: std::sync::Arc<crate::geom::graphic_store::GraphicLibrary>,
    model: Option<u64>,
    fallback_model: u64,
    foundation: bool,
    input: EeUnitsAnimateIn,
}

impl AnimationSnapshot {
    pub(super) fn sample(class: u64, unit: u64) -> Self {
        crate::units::player_units::UnitQuery::Unit(unit)
            .read(|world, handle| {
                let tick = crate::world::WorldView::from_world(world).map(|v| v.tick_ms() as u32);
                Self::read(world, world.units().get_by_handle(handle), class, tick)
            })
            .expect("animation requires a live world")
    }

    fn read(w: &crate::World, unit: Option<&crate::world::Unit>, class: u64, tick_ms: Option<u32>) -> Self {
        let fields = w.unit_classes().by_handle(class).map(|c| &c.fields);
        let graphic = unit.map(|u| UnitGraphic::read(w, u));
        let stats = graphic.as_ref().and_then(|g| g.stats);
        // Foundations use player-specific graphics. Keep their clock
        // sampling after the graphics lookup.
        let model = match (unit, fields, stats, tick_ms) {
            (Some(u), Some(_), Some(stats), Some(_)) if !u.complex.mIsFoundation => {
                Some(stats.links.mModel.raw() as u64)
            }
            _ => None,
        };
        let fallback_model = model.unwrap_or_else(|| graphic.as_ref().map_or(0, UnitGraphic::model));
        let foundation = unit.is_some_and(|u| {
            use crate::units::kinds::{object_kinds_of, EE_OBJECT_KIND_COMPLEX_UNIT};
            u.complex.mIsFoundation && object_kinds_of(u.rts.mObjectKind.mValue) & EE_OBJECT_KIND_COMPLEX_UNIT != 0
        });
        Self {
            graphics: w.shared.graphics.clone(),
            random: w.shared.random.clone(),
            model,
            fallback_model,
            foundation,
            input: EeUnitsAnimateIn {
                paused: unit.is_some_and(|u| u.complex.mIsAnimationPaused),
                state: unit.map_or(0, |u| u.complex.mAnimation),
                time: unit.map_or(0, |u| u.complex.mAnimationTime),
                frame: unit.map_or(0, |u| u.physical_model.frame),
                tick_ms: tick_ms.unwrap_or_default(),
                can_fire_over_walls: stats.is_some_and(|s| s.fields.mCanFireOverWalls),
                velocity: unit.map_or(0., |u| u.complex.mVelocity),
                yaw_velocity: unit.map_or(0., |u| u.complex.mAngularVelocity.yaw),
                max_velocity: fields.map_or(0., |c| c.mMaxVelocity),
                max_angular_velocity: fields.map_or(0., |c| c.mMaxAngularVelocity),
                ..Default::default()
            },
        }
    }

    pub(super) fn for_tick(
        class: u64,
        unit: u64,
    ) -> (Option<EeUnitsAnimateIn>, std::sync::Arc<ee_base::random::RandomStream>) {
        let before = Self::sample(class, unit);
        if let Some(model) = before.model {
            // The normal case freezes the entire clock before looking up the graphic.
            // A missing graphic still enters the legacy retry after any reentrant edits.
            let input = before.graphics.fields(model).map(|g| before.input(&g));
            return (input, before.random);
        }
        let mut input =
            EeUnitsAnimateIn { state: before.input.state, paused: before.input.paused, ..Default::default() };
        if let Some(graphic) = before.graphics.fields(before.fallback_model) {
            apply_animation_model(&mut input, &graphic);
        }
        // Keep the state and pause decision, but read the clock after the lookup.
        let after = Self::sample(class, unit);
        after.complete_late(&mut input);
        (Some(input), before.random)
    }

    fn complete_late(self, input: &mut EeUnitsAnimateIn) {
        input.can_fire_over_walls = input.paused && input.loops && input.state == 8 && self.input.can_fire_over_walls;
        input.foundation = !input.paused && !input.loops && self.foundation;
        self.apply_clock(input);
    }

    pub(super) fn apply_clock(self, input: &mut EeUnitsAnimateIn) {
        input.tick_ms = self.input.tick_ms;
        input.time = self.input.time;
        input.frame = self.input.frame;
        if !input.paused && input.speed_scaled {
            input.velocity = self.input.velocity;
            input.max_velocity = self.input.max_velocity;
            input.yaw_velocity = self.input.yaw_velocity;
            input.max_angular_velocity = self.input.max_angular_velocity;
        }
    }

    pub(super) fn input(&self, graphic: &ee_data::tables::EeDataGraphicObjectFields) -> EeUnitsAnimateIn {
        let mut input = self.input;
        apply_animation_model(&mut input, graphic);
        input.can_fire_over_walls &= input.paused && input.loops && input.state == 8;
        if input.paused || !input.speed_scaled {
            input.velocity = 0.0;
            input.yaw_velocity = 0.0;
            input.max_velocity = 0.0;
            input.max_angular_velocity = 0.0;
        }
        input
    }
}

fn apply_animation_model(input: &mut EeUnitsAnimateIn, graphic: &ee_data::tables::EeDataGraphicObjectFields) {
    let i = input.state as usize;
    input.loops = graphic.mLoops[i];
    input.speed_scaled = graphic.mIsSpeedScaled[i];
    input.shares_frames = graphic.mSharesFrames[i];
    input.hold_time = graphic.mHoldTimes[i];
    input.start_frame = graphic.mStartFrames[i];
    input.last_frame = graphic.mLastFrames[i];
    input.frame_count = graphic.mFrameCounts[i];
    input.frame_time = graphic.mFrameTimes[i];
    input.sound1_frame = graphic.mSound1Frames[i];
    input.sound2_frame = graphic.mSound2Frames[i];
}

/// Resolve the unit's own graphic and scale from the same borrowed upgrade.
/// No renderer calls occur while these records are borrowed.
pub struct UnitGraphic<'w> {
    world: &'w crate::World,
    unit: &'w crate::world::Unit,
    stats: Option<&'w crate::world::UnitClassUpgrade>,
}

impl<'w> UnitGraphic<'w> {
    pub fn read(world: &'w crate::World, unit: &'w crate::world::Unit) -> Self {
        let stats = unit.unit.mStats.and_then(|id| world.upgrade(id.raw_u64()));
        Self { world, unit, stats }
    }

    pub fn scale(&self) -> Option<f32> {
        self.stats.map(|stats| stats.fields.mScale)
    }

    /// Foundation graphics use the actual unit class even when a different
    /// class dispatched Animate. The clock still uses the dispatching class.
    pub fn model(&self) -> u64 {
        let u = self.unit;
        if u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT && u.complex.mIsFoundation {
            let class = u.unit.mUnitClass.and_then(|id| self.world.class(id));
            crate::units::uu_body::foundation_graphic(self.world, u.rts.mPlayer, class).raw() as u64
        } else {
            self.stats.map_or(0, |s| s.model_handle())
        }
    }

    #[cfg(not(test))]
    pub(crate) fn attack_set(world: &'w crate::World, unit: Option<&'w crate::world::Unit>) -> u32 {
        unit.filter(|u| u.rts.mObjectKind.mValue == super::kinds::EE_OBJECT_COMPLEX_UNIT)
            .map_or(0, |u| Self::read(world, u).attack_state())
    }

    pub(super) fn attack_state(&self) -> u32 {
        let Some(class) = self.unit.unit.mUnitClass.and_then(|id| self.world.class(id)) else { return 0 };
        let Some(stats) = self.stats else { return 0 };
        let cx = &self.unit.complex;
        crate::units::cu_wheel::attack_frame_set(
            cx.mIsSpecialAttack,
            class.fields.mUnitType,
            stats.fields.mCanFireOverWalls,
            cx.mIsFiringHigh,
        ) as u32
    }
}

pub(super) enum FrameSet {
    Current,
    Attack,
}

pub(super) fn animation_model(unit: u64, frames: FrameSet, input: &mut EeUnitsAnimateIn) {
    let query = crate::units::unit_queries::UnitQueries { unit, class: 0 };
    let Some((graphics, model)) = query.inspect_target(|target| {
        let graphic = UnitGraphic::read(target.world, target.unit()?);
        if matches!(frames, FrameSet::Attack) {
            input.state = graphic.attack_state();
        }
        Some((target.world.shared.graphics.clone(), graphic.model()))
    }) else {
        return;
    };
    if let Some(graphic) = graphics.fields(model) {
        apply_animation_model(input, &graphic);
    }
}

fn animation_fields<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) -> EeUnitsAnimateIn {
    let mut i =
        EeUnitsAnimateIn { state: h.animation_state(unit), paused: h.animation_paused(unit), ..Default::default() };
    h.animation_model(unit, &mut i);
    i.can_fire_over_walls = i.paused && i.loops && i.state == 8 && h.fires_over_walls(unit);
    i.foundation = !i.paused && !i.loops && h.foundation(unit);
    h.animation_clock(class, unit, &mut i);
    i
}

/// `Animate(unit)`: the unit's animation advanced by this tick (the clock animate.rs's), the idle pick and the
/// horse's breath, the frame sounds; the number of frames stepped.
pub fn animate<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) -> u32 {
    let (input, stream) = h.animation_input(class, unit);
    let i = input.unwrap_or_else(|| animation_fields(h, class, unit));
    let o = animate_clock(&i);
    if o.set_paused {
        h.edit_unit(unit, UnitEdit::AnimationPaused(o.paused));
    }
    if o.set_frame {
        h.set_model_frame(unit, o.frame);
    }
    if o.set_time {
        h.edit_unit(unit, UnitEdit::AnimationTime(o.time));
    }
    if o.stop_sound {
        let audio = h.unit_audio(unit);
        if audio.current.is_some() {
            h.stop_unit_sound(unit, &audio);
        }
    }
    if o.idle_pick {
        let random = stream.generate();
        if random < 0.5 || random.is_nan() || h.fires_over_walls(unit) {
            h.play_animation(unit, 7);
        } else {
            h.play_animation(unit, 8);
        }
        if h.class_profile(class).horse {
            h.update_horse_breath(unit, i.state);
        }
    }
    let sound = match o.sound {
        1 | 2 => h.model_sounds(unit, Some(i.state as usize))[o.sound as usize - 1],
        _ => 0,
    };
    if !i.paused {
        h.edit_unit(unit, UnitEdit::AnimationFrame { next: o.next_frame as i32, fraction: o.fraction });
    }
    let steps = o.steps;
    if sound == 0 {
        return steps;
    }
    let audio = h.unit_audio(unit);
    let same = h.sample_id(&audio.catalog, sound) == h.playing_sample(&audio);
    if !same && audio.current.is_some() {
        h.stop_unit_sound(unit, &audio);
    }
    let params = h.sound_parameters(UnitSound { class, unit, sound });
    if same && audio.voice().is_some_and(|n| n.looping()) {
        h.adjust_sound(unit, params);
    } else {
        h.play_animation_sound(unit, sound, params, &audio.catalog);
    }
    steps
}

/// `FireOnAttackFrame(unit, steps, frame)`: a shot fired when an attacking unit's animation steps across one of its
/// attack set's sound frames.
pub fn fire_on_attack_frame<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64, steps: u32, frame: u32) {
    let frames = h.attack_animation(unit);
    let index = frames.state;
    let (first, last) = (frames.sound1_frame, frames.sound2_frame);
    let Some(old) = h.advancing_attack_frame(unit, index, steps != 0) else { return };
    if (first > frame && (old >= first || old <= frame))
        || (frame > first && (old <= frame && old >= first))
        || (last > frame && (old >= last || old <= frame))
        || (frame > last && (old <= frame && old >= last))
    {
        h.fire_shot(class, unit);
    }
}

/// The turrets' turn for one tick (turret.rs): aim at (`x`, `y`) or turn back; each angle stored back where it
/// differs.
fn turn_turrets_toward<H: UcHost + ?Sized>(h: &mut H, unit: u64, aim: bool, x: f32, y: f32) {
    let alive = h.living(unit);
    if !aim && !alive {
        return;
    }
    let (scale, turn_rate, tick_seconds) = h.turret_motion(unit);
    let mut input =
        EeUnitsTurretsIn { aim, alive, turn_rate, tick_seconds, scale, target_x: x, target_y: y, ..Default::default() };
    h.read_transform(unit, &mut input.location);
    let mut parts = h.turret_parts(unit);
    turn(&input, &mut parts);
    for (index, part) in parts.iter().enumerate() {
        if h.turret_yaw(unit, index) != part.angle {
            h.edit_unit(unit, UnitEdit::TurretAngle(index, part.angle));
        }
    }
}

/// `TurnTurretsBack(unit)`: each turret of a living unit turned back toward straight ahead.
pub fn turn_turrets_back<H: UcHost + ?Sized>(h: &mut H, _class: u64, unit: u64) {
    turn_turrets_toward(h, unit, false, 0.0, 0.0);
}

/// `TurnTurrets(unit)`: each turret turned toward the unit's attack, heal or calamity target; else back.
pub fn turn_turrets<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let goal = h.current_goal(unit);
    let kind = if goal != 0 { h.goal_type(goal) } else { 0 };
    if goal == 0
        || (kind != GOAL_ATTACK_UNIT
            && kind != GOAL_ATTACK_GROUND
            && kind != GOAL_CAST_CALAMITY
            && kind != GOAL_HEAL_UNIT)
    {
        turn_turrets_back(h, class, unit);
        return;
    }
    let mut target = [0.0f32; 3];
    if kind == GOAL_ATTACK_UNIT {
        let attacked = h.attack_unit_target(goal);
        let complex = h.complex_handle(attacked);
        if complex != 0 {
            target = h.physical_position(complex);
        } else {
            let [x, y] = h.tile_coords(attacked);
            target[0] = x as f32;
            target[1] = y as f32;
        }
    } else {
        h.read_goal_location(goal, &mut target);
    }
    turn_turrets_toward(h, unit, true, target[0], target[1]);
}

/// `UpdateTrail(unit)`: the trail timer counted down; the class's trail effect each time it runs out.
pub fn update_trail<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    if h.advance_trail(unit) {
        return;
    }
    if let Some(duration) = h.emit_trail(class, unit) {
        h.edit_unit(unit, UnitEdit::TrailTimer(duration));
    }
}

pub struct RippleStep {
    pub(super) timer: i32,
    pub(super) rate: f32,
    pub(super) interval: [u32; 2],
    pub(super) tick: i32,
}

impl RippleStep {
    pub(super) fn water(terrain: i32) -> bool {
        matches!(terrain, TERRAIN_DEEP_WATER | TERRAIN_SHALLOW_WATER)
    }

    #[cfg(not(test))]
    pub(super) fn read(class: u64, unit: u64) -> Option<Self> {
        use crate::units::uc_view::ClassEffect;
        let queries = crate::units::unit_queries::UnitQueries { class, unit };
        let (timer, rate, tick, effect) = queries.inspect_target(|target| {
            let world = target.world;
            let unit = target.unit()?;
            let terrain = world.map()?.tile_at_pos(unit.rts.mTile?)?.terrain_type();
            if !Self::water(terrain) {
                return None;
            }
            let rate = crate::units::uc_rest::inverse_max_velocity(world, unit) * unit.complex.mVelocity;
            let tick = world.shared.clock.snapshot().map_or(0, |p| p.mTickTimeMs);
            let effect =
                target.dispatch().map(|ctx| ClassEffect::new(world, ctx.class.links.mRippleEffect.raw() as u64));
            Some((unit.complex.mWakeTimer, rate, tick, effect))
        })?;
        // Lock the effect catalog only after releasing the world.
        let interval = effect.map_or([0; 2], |r| {
            let fx = r.fields();
            [fx.mTime1, fx.mTime2 as u32]
        });
        Some(Self { timer, rate, tick, interval })
    }
}

/// The interval between ripples shrinks as a unit approaches its maximum speed.
pub fn update_ripples<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let Some(RippleStep { timer, rate, interval: [min, max], tick }) = h.ripple_step(class, unit) else { return };
    if (timer as f32) < max as f32 - max.wrapping_sub(min) as f32 * rate {
        if tick != 0 {
            h.edit_unit(unit, UnitEdit::WakeTimer(timer.wrapping_add(tick)));
        }
    } else {
        create_ripples(h, class, unit);
        // Emission can update the unit before the timer reset.
        if h.wake_timer(unit) != 0 {
            h.edit_unit(unit, UnitEdit::WakeTimer(0));
        }
    }
}

/// Only visible units leave ripples, at model tags below the water surface.
pub fn create_ripples<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let count = h.ripple_points(unit);
    if count == 0 || !h.seen_by_current(unit) {
        return;
    }
    let mut model = GeTransformation::IDENTITY;
    h.read_transform(unit, &mut model.m);
    crate::geom::graphic::scale(&mut model, h.physical_scale(unit));
    let mut effect = GeTransformation::IDENTITY;
    for index in 0..count {
        let location = model.apply_point(h.ripple_offset(unit, index));
        let tile = h.tile_at([floor(location.x) as i32, floor(location.y) as i32]);
        if tile != 0 && h.ground_height(tile) < 0.0 && location.z < 0.0 {
            effect.set_orientation(RotationOrder::Ypr, um_arctan2(model.m[1][0], model.m[0][0]), 0.0, 0.0);
            effect.m[0][3] = location.x;
            effect.m[1][3] = location.y;
            effect.m[2][3] = location.z;
            h.emit_ripple(class, &effect);
        }
    }
}

impl super::step::UnitStep<'_> {
    /// Resolve the healer, upgrade and cargo eligibility together. The actual
    /// cargo slots must be read after the timer capture, one passenger at a time.
    pub(super) fn regeneration(
        self,
        garrison: bool,
        tick_ms: Option<i32>,
    ) -> Option<crate::combat::EeCombatRegenerateIn> {
        let unit = self.key.and_then(|key| self.world.units().get(key));
        let stats = unit.and_then(|u| self.world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)));
        if garrison
            && (stats.is_none_or(|s| s.fields.mHealingPoints == 0) || unit.is_none_or(|u| u.complex.mCargo.is_empty()))
        {
            return None;
        }
        let (Some(u), Some(stats), Some(tick_ms)) = (unit, stats, tick_ms) else {
            // Even a missing record produces the base regeneration capture.
            return Some(Default::default());
        };
        Some(crate::combat::EeCombatRegenerateIn {
            timer: u.complex.mRegenerationTimer,
            tick_ms,
            hit_points: u.unit.mHitPoints,
            regeneration: stats.fields.mRegeneration,
            max_hit_points: stats.fields.mMaxHitPoints,
            interval: 0,
        })
    }
}

/// `HealGarrison(unit)`: the living units garrisoned in a living unit healed by its healing points each second.
pub fn heal_garrison<H: UcHost + ?Sized>(h: &mut H, _class: u64, unit: u64) {
    let Some((state, trace)) = h.regeneration_input(unit, true) else { return };
    let timer = trace.timer(&crate::combat::EeCombatTimerIn {
        timer: state.timer,
        tick_ms: state.tick_ms,
        interval: state.interval,
    });
    if timer.due != 0 && state.hit_points > 0 {
        let mut healed = false;
        let mut scan = GarrisonScan::new(unit);
        while !scan.finished() {
            let Some((cargo, input)) = h.healing_input(&mut scan) else { break };
            let change = trace.heal(&input);
            if change.set != 0 {
                h.set_unit_hit_points(cargo, change.hit_points);
                healed = true;
            }
        }
        if healed {
            h.refresh_active_group(unit);
        }
    }
    h.edit_unit(unit, UnitEdit::RegenerationTimer(timer.timer));
}

/// `Regenerate(unit)`: a living unit's hit points regenerated each second up to its maximum (not in cinematics).
pub fn regenerate<H: UcHost + ?Sized>(h: &mut H, _class: u64, unit: u64) {
    let Some((state, trace)) = h.regeneration_input(unit, false) else { return };
    let change = trace.regenerate(&state);
    if change.set != 0 {
        h.set_unit_hit_points(unit, change.hit_points);
        h.refresh_active_group(unit);
    }
    h.edit_unit(unit, UnitEdit::RegenerationTimer(change.timer));
}

/// `BaseAddToRegion(unit)` (`add`) / `BaseRemoveFromRegion(unit)`: a placed unit (not a path marker) added to or
/// removed from the map's unit region of its tile.
pub fn region<H: UcRegions + ?Sized>(h: &mut H, _class: u64, simple: u64, add: bool) {
    let Some((tile, complex)) = h.region_member(simple) else { return };
    h.edit_regions(|table| {
        let size = table.size();
        let [x, y] = tile.map(|axis| axis.wrapping_div(size) as u32);
        if add {
            table.add(x, y, complex)
        } else {
            table.remove(x, y, complex)
        }
    });
}

#[cfg(not(test))]
impl UcRegions for crate::units::uc_body::game::Game {
    fn region_member(&mut self, simple: u64) -> Option<([i32; 2], u64)> {
        crate::units::rec::with_unit_and_class(simple, |world, u, class| {
            u.rts.mTileNode?;
            if class.is_some_and(|c| matches!(c.fields.mUnitType, 0x104 | 0xdf)) {
                return None;
            }
            let complex = world.units().handle_of_opt(u.unit.mComplexUnit);
            Some(([u.rts.mTileX, u.rts.mTileY], complex))
        })?
    }
    fn edit_regions(&mut self, edit: impl FnOnce(&mut crate::combat::regions::EeCombatUnitRegions)) {
        crate::units::rec::MapSource::Active(0).edit(|map| {
            if let Some(table) = map.unit_regions_mut() {
                edit(table);
            }
        });
    }
}

#[cfg(test)]
#[path = "uc_anim_tests.rs"]
mod tests;
