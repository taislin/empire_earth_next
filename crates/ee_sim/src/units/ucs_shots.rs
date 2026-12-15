//! Unit creation, launch, flight effects, and target footprints.
//! The simulation reads the launcher upgrade before applying the launch edits.
use crate::units::uc_anim::*;
use crate::units::uc_body::*;
use crate::units::uc_create::*;
use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DPoint, GeColor, GeTransformation, GeVector};
use ee_base::math::um::{um_arccos, um_arctan2, um_cos};

pub(crate) struct CargoLaunch {
    class: u64,
    unit: u64,
    target: u64,
    at: [f32; 3],
    cargo: u64,
}

#[derive(Default)]
pub(crate) struct Footprint {
    pub origin: [i32; 2],
    pub size: i32,
    pub single_tile: u64,
}

/// Copy both the carrier parameters and the current placement from one
/// owner. A missing launcher leaves the placement intact.
struct LaunchSnapshot {
    transform: GeTransformation,
    launcher: crate::units::player_upgrades::Launcher,
}

impl LaunchSnapshot {
    fn read(world: &crate::World, unit: u64) -> Self {
        let transform =
            crate::units::rec::unit_in(world, unit).map_or(GeTransformation::IDENTITY, |u| u.physical_model.location);
        let launcher = crate::units::player_upgrades::launcher_in(world, unit).unwrap_or_default();
        Self { transform, launcher }
    }
}

pub(crate) trait ShotHost: UcHost {
    fn pitch(&mut self, unit: u64, from: [f32; 3], to: [f32; 3]) -> (bool, f32);
    fn launcher(&mut self, unit: u64) -> crate::units::player_upgrades::Launcher;
    fn launch_input(&mut self, unit: u64) -> (GeTransformation, crate::units::player_upgrades::Launcher) {
        let mut t = GeTransformation::IDENTITY;
        self.read_transform(unit, &mut t.m);
        (t, self.launcher(unit))
    }
    fn missile_input(&mut self, unit: u64) -> (f32, GeTransformation) {
        let pitch = self.launcher(unit).pitch;
        let mut t = GeTransformation::IDENTITY;
        self.read_transform(unit, &mut t.m);
        (pitch, t)
    }
    fn launch_edits<const N: usize>(&mut self, unit: u64, edits: [UnitEdit; N]) {
        for edit in edits {
            self.edit_unit(unit, edit);
        }
    }
    type Emission;
    fn trail(&mut self, class: u64) -> Option<Self::Emission>;
    fn ripple(&mut self, class: u64) -> Option<Self::Emission>;
    fn detailed(&mut self, effect: Self::Emission) -> bool;
    fn is_complex(&mut self, target: u64) -> bool;
    fn flight(&mut self, unit: u64) -> (i32, f32);
    fn update(&mut self, class: u64, unit: u64);
    fn find_drop(&mut self, unit: u64) -> (u64, [f32; 3]);
    fn first_cargo(&mut self, unit: u64) -> u64;
    fn unload(&mut self, unit: u64, cargo: u64);
    fn launch_cargo(&mut self, launch: CargoLaunch);
    fn tile(&mut self, unit: u64) -> u64;
    fn footprint(&mut self, unit: u64) -> Footprint;
}

const ACTION_ADVANCE: u32 = 10003;
const UNIT_TYPE_CP_ICBM: u32 = 0x2ee;
const UNIT_TYPE_BOMB_FOR_SAS_EXPLOSIVE_EXPERT: u32 = 0x305;
const GOAL_ATTACK_UNIT: u8 = crate::unit_ids::EEUnitGoalKind::kGoalAttackUnit as u8;
/// the flight animation
const ANIMATION_FLIGHT: u32 = 0xd;
const HALF_PI: f32 = std::f32::consts::FRAC_PI_2;

fn position(t: &GeTransformation) -> [f32; 3] {
    [t.m[0][3], t.m[1][3], t.m[2][3]]
}

/// The new shot's start: `BaseUnitCreated`, its contact location
fn created<H: ShotHost + ?Sized>(s: &mut UnitContext<'_, H>) {
    let (class, unit) = (s.class, s.unit);
    base_unit_created(s.h, class, unit);
    let [x, y, z] = s.h.physical_position(unit);
    s.h.edit_unit(unit, UnitEdit::Contact(Ge3DPoint { x, y, z }));
}

/// The flight's start: the flight animation, advancing
fn advance<H: ShotHost + ?Sized>(s: &mut UnitContext<'_, H>) {
    s.h.play_animation(s.unit, ANIMATION_FLIGHT);
    s.h.start_unit_action(s.unit, ACTION_ADVANCE);
    s.h.class_action_changed(s.class, s.unit);
}

/// `ProjectileUnitCreated(unit)`: its start point recorded, full speed, advancing.
pub(crate) fn projectile_created<H: ShotHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut s = UnitContext { h, class, unit };
    created(&mut s);
    s.h.edit_unit(unit, UnitEdit::FullSpeed);
    advance(&mut s);
}

/// `MissileUnitCreated(unit)`: its start point recorded, stopped; all but the ICBM advancing.
pub(crate) fn missile_created<H: ShotHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut s = UnitContext { h, class, unit };
    created(&mut s);
    s.h.edit_unit(unit, UnitEdit::Velocity(0.));
    if s.h.unit_type_id(unit) == UNIT_TYPE_CP_ICBM {
        return;
    }
    advance(&mut s);
}

/// The launch's end: the flight time reset, the orientation, the start point, the speed, the turned placement
fn launch<H: ShotHost + ?Sized>(
    s: &mut UnitContext<'_, H>,
    t: &mut GeTransformation,
    yaw: f32,
    pitch: f32,
    velocity: f32,
) {
    let unit = s.unit;
    let start = position(t);
    s.h.launch_edits(
        unit,
        [
            UnitEdit::FlightTime(0),
            UnitEdit::Orientation(ee_base::math::types::GeOrientation { yaw, pitch, roll: 0.0 }),
            UnitEdit::ProjectileStart(start),
            UnitEdit::Velocity(velocity),
        ],
    );
    t.set_orientation(RotationOrder::Ypr, yaw, pitch, 0.0);
    s.h.update_unit_tile(unit, &t.m);
}

/// The unit's forward direction (its transformation's y axis) and the yaw it gives
fn forward(t: &GeTransformation) -> (GeVector, f32) {
    let direction = t.apply_vector(GeVector { x: 0.0, y: 1.0, z: 0.0 });
    (direction, um_arctan2(-direction.x, direction.y))
}

/// `ProjectileLaunchProjectile(unit, location)`: the projectile launched at the ballistic pitch for its launcher's
/// stats; whether there is one.
pub(crate) fn projectile_launch<H: ShotHost + ?Sized>(h: &mut H, class: u64, unit: u64, location: [f32; 3]) -> bool {
    let mut s = UnitContext { h, class, unit };
    let mut t = GeTransformation::IDENTITY;
    s.h.read_transform(unit, &mut t.m);
    let (result, angle) = s.h.pitch(unit, position(&t), location);
    let (_, yaw) = forward(&t);
    let speed = s.h.launcher(unit).speed.unwrap_or_default();
    launch(&mut s, &mut t, yaw, angle, um_cos(angle) * speed);
    result
}

/// `BombLaunchProjectile(unit, location)`: the bomb dropped along its carrier's heading, pitched down by the
/// launcher's tilt (0 to -90 degrees), with the launch speed's horizontal part; true.
pub(crate) fn bomb_launch<H: ShotHost + ?Sized>(h: &mut H, class: u64, unit: u64) -> bool {
    let mut s = UnitContext { h, class, unit };
    let (mut t, launcher) = s.h.launch_input(unit);
    let speed = launcher.speed.unwrap_or_default();
    let (direction, yaw) = forward(&t);
    let tilt = launcher.pitch;
    // held to 0..-90 degrees (a NaN stays one, as in the original's two tests)
    let pitch = (um_arccos(-direction.z) - HALF_PI + tilt).clamp(-HALF_PI, 0.0);
    launch(&mut s, &mut t, yaw, pitch, um_cos(pitch) * speed);
    true
}

/// `MissileLaunchProjectile(unit, location)`: the missile tilted to its launcher's launch pitch, its launch delay and
/// a 300 s lifetime started; true.
pub(crate) fn missile_launch<H: ShotHost + ?Sized>(h: &mut H, _class: u64, unit: u64) -> bool {
    let mut rotation = GeTransformation::IDENTITY;
    let (pitch, here) = h.missile_input(unit);
    rotation.set_orientation(RotationOrder::Ypr, 0.0, pitch, 0.0);
    let t = here.compose(&rotation);
    h.update_unit_tile(unit, &t.m);
    h.launch_edits(unit, [UnitEdit::LaunchTimers, UnitEdit::Velocity(0.)]);
    true
}

/// `ProjectileUpdateEffects(unit)`: a living projectile's trail (when moving) and ripples, as the effect detail
/// allows them.
pub(crate) fn projectile_effects<H: ShotHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    if !h.living(unit) {
        return;
    }
    if h.trail(class).is_some_and(|trail| h.unit_velocity(unit) != 0.0 && h.detailed(trail)) {
        update_trail(h, class, unit);
    }
    if h.ripple(class).is_some_and(|ripple| h.detailed(ripple)) {
        update_ripples(h, class, unit);
    }
}

/// `BombUpdate(unit)`: an SAS explosive's target blinks red every half second while it attacks; then the
/// projectile's update.
pub(crate) fn bomb_update<H: ShotHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let s = UnitContext { h, class, unit };
    if s.h.unit_type_id(unit) == UNIT_TYPE_BOMB_FOR_SAS_EXPLOSIVE_EXPERT {
        let goal = s.h.current_goal(s.unit);
        if goal != 0 && s.h.goal_type(goal) == GOAL_ATTACK_UNIT {
            let attacked = s.h.attack_unit_target(goal);
            if attacked != 0 && s.h.is_complex(attacked) {
                let target = attacked;
                let time = (s.h.flight(unit).0 as u32) % 1000;
                if time > 500 {
                    s.h.edit_unit(target, UnitEdit::Tinted(true));
                    s.h.edit_unit(target, UnitEdit::Color(GeColor { red: 0.9, green: 0., blue: 0.2 }));
                } else {
                    s.h.edit_unit(target, UnitEdit::Tinted(false));
                }
            }
        }
    }
    s.h.update(class, unit);
}

/// `LaunchStoredMissile(unit)`: a carrier's first cargo unit (a bomb) dropped at its target and set moving.
pub(crate) fn launch_stored<H: ShotHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let s = UnitContext { h, class, unit };
    if s.h.passenger_count(unit) == 0 {
        return;
    }
    let (target, location) = s.h.find_drop(unit);
    let cargo = s.h.first_cargo(unit);
    s.h.unload(unit, cargo);
    s.h.launch_cargo(CargoLaunch { class, unit, target, at: location, cargo });
    s.h.play_animation(cargo, ANIMATION_FLIGHT);
    s.h.start_unit_action(cargo, ACTION_ADVANCE);
    s.h.unit_action_changed(cargo);
}

/// `EEIsOnTargetTiles(unit, target)`: whether the unit stands on one of the target's tiles (every part of a
/// multi-part target, its whole footprint).
pub(crate) fn on_target_tiles<H: ShotHost + ?Sized>(h: &mut H, unit: u64, target: u64) -> bool {
    let s = UnitContext { h, class: 0, unit: 0 };
    let mut part = s.h.complex_handle(target);
    let tile = s.h.tile(unit);
    let mut result = false;
    if part == 0 {
        return tile == s.h.tile(target);
    }
    loop {
        let previous = s.h.previous_part(part);
        if previous == 0 {
            break;
        }
        part = previous;
    }
    while part != 0 && !result {
        let Footprint { origin: [tx, ty], size, single_tile } = s.h.footprint(part);
        if size == 1 {
            result = tile == single_tile;
        } else {
            let mut x = tx as u32;
            let end_x = x.wrapping_add(size as u32);
            while x < end_x && !result {
                let mut y = ty as u32;
                let end_y = y.wrapping_add(size as u32);
                while y < end_y && !result {
                    result = tile == s.h.tile_at([x as i32, y as i32]);
                    y = y.wrapping_add(1);
                }
                x = x.wrapping_add(1);
            }
        }
        part = s.h.next_part(part);
    }
    result
}

#[cfg(not(test))]
mod game {
    use super::*;
    use crate::units::{rec, uc_body::game::Game};
    impl ShotHost for Game {
        fn pitch(&mut self, unit: u64, from: [f32; 3], to: [f32; 3]) -> (bool, f32) {
            let mut pitch = 0.;
            let ok = crate::units::uc_host_fwd::ballistic(unit, from, to, &mut pitch).unwrap_or(0) != 0;
            (ok, pitch)
        }
        fn launcher(&mut self, unit: u64) -> crate::units::player_upgrades::Launcher {
            self.launch_input(unit).1
        }
        fn launch_input(&mut self, unit: u64) -> (GeTransformation, crate::units::player_upgrades::Launcher) {
            let state = crate::units::player_units::UnitQuery::Unit(unit)
                .read(LaunchSnapshot::read)
                .expect("live launch world");
            (state.transform, state.launcher)
        }
        fn missile_input(&mut self, unit: u64) -> (f32, GeTransformation) {
            let (transform, launcher) = self.launch_input(unit);
            (launcher.pitch, transform)
        }
        fn launch_edits<const N: usize>(&mut self, unit: u64, edits: [UnitEdit; N]) {
            crate::units::step::UnitStep::live(unit, |step| {
                for edit in edits {
                    edit.apply_in(step.world, unit);
                }
            });
        }
        type Emission = crate::units::uc_view::ClassEffect;
        fn trail(&mut self, class: u64) -> Option<Self::Emission> {
            Self::Emission::trail(class).filter(Self::Emission::linked)
        }
        fn ripple(&mut self, class: u64) -> Option<Self::Emission> {
            Self::Emission::ripple(class).filter(Self::Emission::linked)
        }
        fn detailed(&mut self, effect: Self::Emission) -> bool {
            effect.detailed()
        }
        fn is_complex(&mut self, target: u64) -> bool {
            crate::world::RecordRead::scope(|t| rec::unit_view(t, target).is_some_and(|v| v.is_complex()))
        }
        fn flight(&mut self, unit: u64) -> (i32, f32) {
            rec::with_unit(unit, |u| (u.complex.mFlightTime, u.complex.mProjectileStart.z)).unwrap_or_default()
        }
        fn update(&mut self, class: u64, unit: u64) {
            crate::combat::shots::game::projectile_update(self.capture, class, unit);
        }
        fn find_drop(&mut self, unit: u64) -> (u64, [f32; 3]) {
            let mut at = [0.; 3];
            let target = crate::combat::cg_query::ee_units_cgq_find_drop_location(unit, 0, &mut at);
            (target, at)
        }
        fn first_cargo(&mut self, unit: u64) -> u64 {
            crate::world::RecordRead::scope(|t| rec::unit_view(t, unit).map_or(0, |u| u.cargo_handle(0)))
        }
        fn unload(&mut self, unit: u64, cargo: u64) {
            crate::units::cu_cargo::unload_cargo_now(&mut crate::units::cu_body::game::Game::default(), unit, cargo);
        }
        fn launch_cargo(&mut self, launch: CargoLaunch) {
            let CargoLaunch { class, unit, target, at, cargo } = launch;
            launch_shot(&mut Game::default(), class, unit, target, at, cargo);
        }
        fn tile(&mut self, unit: u64) -> u64 {
            rec::TileSource::Unit(unit).handle()
        }
        fn footprint(&mut self, unit: u64) -> Footprint {
            rec::with_unit_and_class(unit, |world, u, c| {
                let size = c.map_or(0, |c| c.fields.mTileSize);
                Footprint {
                    origin: [u.rts.mTileX, u.rts.mTileY],
                    size,
                    single_tile: if size == 1 { rec::tile_handle_in(world, u.rts.mTile) } else { 0 },
                }
            })
            .unwrap_or_default()
        }
    }
}

#[cfg(test)]
#[path = "ucs_shots_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "ucs_fixture.rs"]
pub(crate) mod fixture;
