//! TEST ONLY: the "sim state is always finite" check (docs/MODERNIZATION_PLAN.md G3; EE-SIM --assert-finite, on by
//! itself in a debug build). x86 makes its default NaN with the sign bit set, ARM without; the out-of-synch checksum
//! sums float bit patterns and the sim orders floats by `total_cmp`, so one NaN (or infinity) in the state is a
//! desync between platforms. After every physics tick (the physics' after-tick hook, the world held) this scans the
//! float state of the units and the players and names the first value that is not finite. Reads only.
//!
//! Scanned so far: the physics clock; each player's saved and other float members; each unit's hit points (an
//! integer, skipped) and, for a complex unit, every `f32` of its record (`EeUnitsComplexUnitFields`: the plain
//! members, the points, orientations and colour), its location, velocity and path waypoints.

use super::dump::hexf;
use super::sim_ops::{h, hdd, EeSimDriverSim as O};
use crate::gamecpp as gc;
use ee_base::math::types::{Ge3DPoint, GeOrientation};

/// The first non-finite value: "what=value".
struct Scan(Option<String>);

impl Scan {
    fn f(&mut self, what: impl FnOnce() -> String, v: f32) {
        self.d(what, f64::from(v));
    }
    fn d(&mut self, what: impl FnOnce() -> String, v: f64) {
        if self.0.is_none() && !v.is_finite() {
            self.0 = Some(format!("{}={}", what(), hexf(v)));
        }
    }
    fn point(&mut self, what: &str, p: Ge3DPoint) {
        for (axis, v) in [("x", p.x), ("y", p.y), ("z", p.z)] {
            self.f(|| format!("{what}.{axis}"), v);
        }
    }
    fn orientation(&mut self, what: &str, o: GeOrientation) {
        for (axis, v) in [("yaw", o.yaw), ("pitch", o.pitch), ("roll", o.roll)] {
            self.f(|| format!("{what}.{axis}"), v);
        }
    }
}

/// The first float of the sim state that is not finite, named ("unit 123 mHeight=nan"), or None.
pub fn first_non_finite() -> Option<String> {
    let mut s = Scan(None);
    let physics = super::sim_host::physics_record();
    s.f(|| "physics mGameClock".into(), physics.mGameClock);
    let players = gc::map::num_players() as usize;
    for i in 0..players {
        let p = gc::records::g_player(i);
        if p == 0 {
            continue;
        }
        let saved: &ee_sim::world::player_fields::EeUnitsPlayerSaved =
            gc::records::at_head_mut(gc::records::pl_saved(p) as usize, 0);
        let fields: &ee_sim::world::player_fields::EeUnitsPlayerFields =
            gc::records::at_head_mut(gc::records::pl_fields(p) as usize, 0);
        s.f(|| format!("player {i} mHighGroundBonus"), saved.mHighGroundBonus);
        s.f(|| format!("player {i} mHealTimer"), saved.mHealTimer);
        s.f(|| format!("player {i} mConversionFactor"), fields.mConversionFactor);
        s.f(|| format!("player {i} mTributeFee"), fields.mTributeFee);
    }
    let mut u = h(O::DmWorldFirstUnit, 0, &[]) as usize;
    while u != 0 && s.0.is_none() {
        unit(&mut s, u);
        u = crate::gamecpp::records::unit_tile_next(u);
    }
    s.0
}

fn unit(s: &mut Scan, u: usize) {
    let c = gc::complex_cast(u);
    let x = crate::gamecpp::records::complex_of(c);
    if x == 0 {
        return;
    }
    let id = gc::unit_id(u) as u32;
    // SAFETY: as above: the complex unit's record
    let r = crate::gamecpp::records::cx(x);
    let named = |field: &str| format!("unit {id} {field}");
    for (field, v) in [
        ("mHeight", r.mHeight),
        ("mInitialContactHeading", r.mInitialContactHeading),
        ("mOpacity", r.mOpacity),
        ("mF21C", r.mF21C),
        ("mF220", r.mF220),
        ("mLaunchYaw", r.mLaunchYaw),
        ("mOpenFraction", r.mOpenFraction),
        ("mHealSearchTimer", r.mHealSearchTimer),
        ("mPushVelocityX", r.mPushVelocityX),
        ("mPushVelocityY", r.mPushVelocityY),
        ("mVelocity", r.mVelocity),
        ("mAnimationFraction", r.mAnimationFraction),
        ("mGrowth", r.mGrowth),
        ("mCollisionRadius", r.mCollisionRadius),
        ("mCollisionResolutionCount", r.mCollisionResolutionCount),
        ("mF24C", r.mF24C),
        ("mSight", r.mSight),
        ("mRoll", r.mRoll),
        ("mU0DC.x", r.mU0DC.x),
        ("mU0DC.y", r.mU0DC.y),
        ("mColor.red", r.mColor.red),
        ("mColor.green", r.mColor.green),
        ("mColor.blue", r.mColor.blue),
    ] {
        s.f(|| named(field), v);
    }
    s.point(&named("mProjectileStart"), r.mProjectileStart);
    s.point(&named("mInitialContactLocation"), r.mInitialContactLocation);
    s.point(&named("mLastMapPosition"), r.mLastMapPosition);
    s.orientation(&named("mAngularVelocity"), r.mAngularVelocity);
    s.orientation(&named("mOrientation"), r.mOrientation);
    for (axis, op) in [("x", O::DmCxLocX), ("y", O::DmCxLocY), ("z", O::DmCxLocZ)] {
        s.d(|| named(&format!("location.{axis}")), hdd(op, x, &[]));
    }
    s.d(|| named("velocity"), f64::from(crate::gamecpp::records::cx(x).mVelocity));
    for w in 0..h(O::DmCxWpCount, x, &[]) {
        for (part, op) in [
            ("x", O::DmCxWpX),
            ("y", O::DmCxWpY),
            ("z", O::DmCxWpZ),
            ("distance", O::DmCxWpDistance),
            ("start", O::DmCxWpStart),
        ] {
            s.d(|| named(&format!("waypoint {w}.{part}")), hdd(op, x, &[w]));
        }
    }
}
