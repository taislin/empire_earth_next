//! The calamity classes' world steps (was EECalamityUpdate.cpp's host: the calls every class shares and each class's
//! own steps, what the twenty EECC* units held, 0xaebb7..0xb5b7d): the answer to every call the Rust starts, stops
//! and updates (ee_sim tech calamity_start.rs, calamity_update.rs) make of the world. The C++ keeps the run's host
//! object (`EECalamityUpdateHost`: the class, the calamity, the two sounds, the units of the last search) and answers
//! each C++ call of these bodies in one case ([`super::EeGameCpp`]).
//!
//! The calamity's numeric members are written from the update's state before every call and read back after it, as
//! the C++ host did. Every capture record (CALW, CALT, CONT) is written by the call the C++ made, in its order.

// the C++'s own casts (`long` and `unsigned long` are 32-bit here, 64-bit on LP64), literals, products and
// loops, kept as written
#![allow(
    clippy::unnecessary_cast,
    clippy::excessive_precision,
    clippy::approx_constant,
    clippy::neg_multiply,
    clippy::assign_op_pattern,
    clippy::needless_range_loop,
    clippy::too_many_arguments
)]
// the C++'s own tests and literals, kept as written
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::ffi::c_void;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DPoint, GeOrientation, GeRectangle, GeTransformation, GeVector};
use ee_base::math::um::{floor, lrintf, um_arctan2, um_cos};
use ee_sim::tech::calamity_class::EeCalamityClassFields;
use ee_sim::tech::calamity_record::EeCalamityFields;
use ee_sim::tech::calamity_update::{EeCalamityCall, EeCalamityOp, EeCalamityReply, EeCalamityState};
use ee_sim::world::unit_class_fields::EeUnitsUnitClassFields;
use ee_sim::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

use super::{cptr, pa, position, ptr, set_position, P};
use ee_sim::tech::area_records::AreaRecords;

/// `EEContagionHelperAddUnit(helper, unit, true)`: the unit joins the helper's list, the functors told.
fn helper_add_unit(helper: P, unit: P) {
    // SAFETY: the calamity's live helper (the world's manager's, by address)
    let helper = super::records::at_head_mut::<ee_sim::tech::contagion_store::EeContagionHelper>(helper, 0);
    helper.add_unit(&mut crate::gamecpp::calamity_io::GameContagion, unit as u64, true);
}

/// The calamity classes (`EECalamityEnum`, ee/EECalamityManager.h).
mod kind {
    pub(crate) const CAL_K_EARTHQUAKE: i32 = 3;
    pub(crate) const CAL_K_HURRICANE: i32 = 4;
    pub(crate) const CAL_K_PLAGUE: i32 = 7;
    pub(crate) const CAL_K_LEPROSY: i32 = 8;
    pub(crate) const CAL_K_VOLCANO: i32 = 9;
    pub(crate) const CAL_K_FIRE: i32 = 10;
    pub(crate) const CAL_K_MORALE: i32 = 13;
    pub(crate) const CAL_K_TIME_WARP: i32 = 14;
    pub(crate) const CAL_K_TELEPORT: i32 = 15;
    pub(crate) const CAL_K_AREA_EFFECT: i32 = 16;
    pub(crate) const CAL_K_AE_EXTRA_DAMAGE: i32 = 17;
    pub(crate) const CAL_K_AE_MIND_CONTROL: i32 = 19;
    pub(crate) const CAL_K_CONSCRIPTION: i32 = 20;
    pub(crate) const CAL_K_LOGIC_BOMB: i32 = 21;
    pub(crate) const CAL_K_DROP_OBJECT: i32 = 22;
    pub(crate) const CAL_K_CLOAKING: i32 = 23;
}

/// The C++ constants the steps pass (EEGameOps.cpp `static_assert`s each).
mod k {
    pub(crate) const CAL_C_ACTION_ATTACK_ENEMY_UNIT: i64 = 2001;
    pub(crate) const CAL_C_ACTION_CALAMITY_PRE_CAST: i64 = 2030;
    pub(crate) const CAL_C_ACTION_SPECIAL_LOCATION: i64 = 2032;
    pub(crate) const CAL_C_ACTION_IDLE: i64 = 5000;
    pub(crate) const CAL_C_ACTION_OPEN: i64 = 15000;
    pub(crate) const CAL_C_MOVEMENT_AIR: u8 = 1;
    pub(crate) const CAL_C_MOVEMENT_SEA: u8 = 4;
    pub(crate) const CAL_C_UNIT_TYPE_CAPITOL: u64 = 0x29;
    pub(crate) const CAL_C_UNIT_CATEGORY_GATE: u64 = 0x19;
    pub(crate) const CAL_C_GOAL_CAST_CALAMITY: i64 = 11;
    pub(crate) const CAL_C_TECH_CONSCRIPTION_SPELL: i64 = 1920;
    pub(crate) const CAL_C_EFFECT_2D_LIGHTNING: i64 = 0x8;
    pub(crate) const CAL_C_EFFECT_3D_DISEASE: i64 = 0x23;
    pub(crate) const CAL_C_EFFECT_3D_TRACER_BEAM: i64 = 0x40;
    /// `kCalamityStartSound` (EECalamityStartOp).
    pub(crate) const CAL_C_START_SOUND: i64 = 2;
}

/// The CALW events (were ee/EETechCapture.h's `EECalamityCaptureOp`: the helper update 1 .. the destroyed effect 26).
mod cap {
    pub(crate) const CAL_W_HELPER_UPDATE: i64 = 1;
    pub(crate) const CAL_W_UNITS_NEAR: i64 = 2;
    pub(crate) const CAL_W_TAKE_HIT: i64 = 3;
    pub(crate) const CAL_W_IMMUNE: i64 = 4;
    pub(crate) const CAL_W_STRIKE: i64 = 5;
    pub(crate) const CAL_W_CRACKS: i64 = 6;
    pub(crate) const CAL_W_RANDOM: i64 = 7;
    pub(crate) const CAL_W_SHAKE: i64 = 8;
    pub(crate) const CAL_W_CREATE_STORM: i64 = 9;
    pub(crate) const CAL_W_LAUNCH_METEOR: i64 = 10;
    pub(crate) const CAL_W_CREATE_VOLCANO: i64 = 11;
    pub(crate) const CAL_W_WARP_TINT: i64 = 12;
    pub(crate) const CAL_W_WARP_DEPART: i64 = 13;
    pub(crate) const CAL_W_WARP_RETURN: i64 = 14;
    pub(crate) const CAL_W_WARP_BLINK: i64 = 15;
    pub(crate) const CAL_W_HOLD: i64 = 16;
    pub(crate) const CAL_W_TELEPORT: i64 = 17;
    pub(crate) const CAL_W_LOGIC_BOMB_MARK: i64 = 18;
    pub(crate) const CAL_W_LOGIC_BOMB_DISABLE: i64 = 19;
    pub(crate) const CAL_W_CREATE_HELPER: i64 = 20;
    pub(crate) const CAL_W_APPLY_EFFECT: i64 = 21;
    pub(crate) const CAL_W_PLACED_EFFECT: i64 = 22;
    pub(crate) const CAL_W_MORALE: i64 = 23;
    pub(crate) const CAL_W_SPECIAL_ATTACK: i64 = 24;
    pub(crate) const CAL_W_SPECIAL_LOCATION: i64 = 25;
    pub(crate) const CAL_W_DESTROY_EFFECT: i64 = 26;
}

// ---- the records and members the steps read

fn rts<'a>(u: P) -> &'a mut EeUnitsRtsUnitFields {
    // SAFETY: a live unit's record, used before the next C++ call
    crate::gamecpp::records::un_rts_mut(u)
}

fn uf<'a>(u: P) -> &'a mut EeUnitsUnitFields {
    // SAFETY: as rts
    crate::gamecpp::records::un(u)
}

fn cf<'a>(cx: P) -> &'a mut EeUnitsComplexUnitFields {
    // SAFETY: a live complex unit's record, as rts
    crate::gamecpp::records::cx(cx)
}

fn ucf<'a>(uc: P) -> &'a EeUnitsUnitClassFields {
    // SAFETY: a live unit class's record, as rts
    crate::gamecpp::records::uc(uc)
}

fn player_id(pl: P) -> u32 {
    // SAFETY: a live player's record, as rts
    crate::gamecpp::records::pl_rts_mut(pl).mPlayerID
}

fn enemy(pl: P, other: u32) -> u32 {
    // SAFETY: as player_id
    crate::gamecpp::records::saved(pl).mEnemies[other as usize]
}

fn cal<'a>(c: P) -> &'a mut EeCalamityFields {
    // SAFETY: the run's live calamity, as rts
    crate::gamecpp::records::cal_mut(c)
}

fn klass<'a>(kl: P) -> &'a EeCalamityClassFields {
    // SAFETY: the run's live class, as rts
    &*super::records::kl_mut(kl)
}

fn effect_handle<'a>(c: P) -> &'a mut u32 {
    &mut super::records::cal_links(c).mEffectHandle.mValue
}

fn complex(u: P) -> P {
    crate::gamecpp::records::complex_of(u)
}

fn unit_player(u: P) -> P {
    crate::gamecpp::gameops_direct::un_player(u, &[], &[]) as usize
}

fn unit_class(u: P) -> P {
    crate::gamecpp::records::unit_class(u)
}

fn target(c: P) -> P {
    super::records::cal_links(c).mTargetUnit as P
}

fn caster(c: P) -> P {
    super::records::cal_links(c).mCasterUnit as P
}

fn target_location(c: P) -> Ge3DPoint {
    super::records::cal_links(c).mTargetLocation
}

fn unit_position(u: P) -> Ge3DPoint {
    let mut p = Ge3DPoint::default();
    crate::gamecpp::gameops_direct::un_position(u, &[ptr(&mut p)], &[]);
    p
}

fn location(cx: P) -> GeTransformation {
    crate::gamecpp::gameops_direct::cx_location(cx)
}

fn set_transformation(cx: P, t: &GeTransformation) {
    crate::gamecpp::gameops_direct::cx_set_transformation(cx, &[cptr(t), 1], &[]);
}

fn effect(kl: P, n: u32) -> P {
    let k = klass(kl);
    (match n {
        1 => k.mGraphicEffect1,
        2 => k.mGraphicEffect2,
        3 => k.mGraphicEffect3,
        _ => k.mGraphicEffect4,
    }) as P
}

fn mesh_valid(x: i64, y: i64) -> bool {
    crate::gamecpp::gameops_direct::mesh_valid_tile(0, &[x, y], &[]) != 0
}

fn mesh_z(x: f32, y: f32) -> f32 {
    crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[x, y]) as f32
}

fn capture(op: i64, a: i64, b: i64, c: f32, d: f32) {
    crate::gamecpp::calamity_capture::ee_gamecpp_capture_calamity_event(op as i32, a as i32, b as i32, c, d);
}

fn start_point(p: &Ge3DPoint) {
    crate::gamecpp::calamity_capture::ee_gamecpp_capture_start_point(1, p.x, p.y, p.z);
}

// the effect manager's calls (a handle out when asked for)
fn eff_unit(u: P, effect: P, handle: Option<&mut u32>) -> i64 {
    crate::gamecpp::gameops_direct::eff_unit(u, &[pa(effect), handle.map_or(0, ptr), 0, 0, 0], &[])
}

fn eff_between_units(from: P, to: P, effect: P, handle: Option<&mut u32>) -> i64 {
    crate::gamecpp::gameops_direct::eff_between_units(from, &[pa(to), pa(effect), handle.map_or(0, ptr)], &[])
}

fn eff_at(u: P, at: &Ge3DPoint, effect: P, handle: Option<&mut u32>) -> i64 {
    crate::gamecpp::gameops_direct::eff_at(u, &[cptr(at), pa(effect), handle.map_or(0, ptr), 0], &[])
}

fn eff_placed(at: &Ge3DPoint, effect: P, handle: Option<&mut u32>) -> i64 {
    crate::gamecpp::gameops_direct::eff_placed(0, &[cptr(at), pa(effect), handle.map_or(0, ptr)], &[])
}

fn eff_between(from: &Ge3DPoint, to: &Ge3DPoint, effect: P) -> i64 {
    crate::gamecpp::gameops_direct::eff_between(0, &[cptr(from), cptr(to), pa(effect), 0], &[])
}

/// `gSoundManager->PlayAndReturnReferencedNode(sound's sample, volume, pan, pitch, sound's looping, NULL)`.
fn play_node(sound: P, volume: f32, pan: f32, pitch: f32) -> P {
    crate::gamecpp::gameops_direct::so_play_node(sound, &[], &[volume, pan, pitch]) as P
}

fn volume(sound: P) -> f32 {
    crate::gamecpp::gameops_direct::so_volume_f(sound, &[], &[]) as f32
}

/// `SetSound(node)` and the node's own reference dropped (the calamity keeps one).
fn keep_sound(c: P, node: P, secondary: bool) {
    if secondary {
        super::calamity_objects::calamity_set_sound(c, node, true);
        let n = super::records::cal_links(c).mSecondarySound as P;
        if n != 0 {
            crate::gamecpp::gameops_direct::node_dereference(n, &[], &[]);
        }
    } else {
        super::calamity_objects::calamity_set_sound(c, node, false);
        let n = super::records::cal_links(c).mSound as P;
        if n != 0 {
            crate::gamecpp::gameops_direct::node_dereference(n, &[], &[]);
        }
    }
}

fn start_action(cx: P, action: i64) {
    crate::gamecpp::gameops_direct::cx_start_action(cx, &[action], &[]);
    crate::gamecpp::gameops_direct::uc_action_changed(unit_class(cx), &[pa(cx)], &[]);
}

fn set_disabled(cx: P, disabled: bool, reason: i64) {
    crate::gamecpp::gameops_direct::cx_set_disabled(cx, &[disabled as i64, reason], &[]);
}

fn set_target(c: P, u: P) {
    super::calamity_objects::calamity_set_unit(c, u, true);
}

fn off_map(cx: P, reason: i64) {
    crate::gamecpp::gameops_direct::cx_take_off_map(cx, &[], &[]);
    ee_sim::units::player_lists::set_off_map_reason(cx as u64, reason as i32);
}

/// `ee_units_uu_find_placement` for the unit near the tile (the warp's and the teleport's): the transformation found.
fn find_placement(kl: P, cx: P, x: u32, y: u32) -> Option<GeTransformation> {
    let mut t = GeTransformation::IDENTITY;
    let found = Ge3DPoint::default();
    let size = ucf(unit_class(cx)).mTileSize as i32;
    let ok = ee_sim::units::uu_ffi::ee_units_uu_find_placement(
        [found.x, found.y, found.z],
        cx as u64,
        0,
        x,
        y,
        size,
        klass(kl).mPlacementRange as i32,
        1,
        1,
        0,
        0,
        &mut t.m,
        0,
    );
    (ok != 0).then_some(t)
}

/// The run's host (calamity_io.rs `CalHost`, a Rust object the run's ffi context points at).
fn ch<'a>(host: P) -> &'a mut super::calamity_io::CalHost {
    // SAFETY: the live run's host (class_run's), used on the run's thread
    super::records::at_head_mut(host, 0)
}

/// The host's tile list, emptied for a search.
fn host_tiles<'a>(host: P) -> &'a mut Vec<ee_sim::units::uu_tiles::Tile> {
    let t = &mut ch(host).tiles;
    t.clear();
    t
}

/// The host's unit list for a step's own search, emptied.
fn host_scratch<'a>(host: P) -> &'a mut Vec<u64> {
    let u = &mut ch(host).scratch;
    u.clear();
    u
}

// ---- the state around each call

fn state_to(s: &EeCalamityState, c: P) {
    cal(c).mTimeAlive = s.time_alive;
    cal(c).mFloatPlaceHolder1 = s.float1;
    cal(c).mFloatPlaceHolder2 = s.float2;
    cal(c).mIntPlaceHolder1 = s.int1 as i32;
    cal(c).mIntPlaceHolder2 = s.int2 as i32;
    super::records::cal_links(c).mTargetLocation = Ge3DPoint::new(s.target[0], s.target[1], s.target[2]);
    cal(c).mEpicenterFactor = s.epicenter_factor;
    *effect_handle(c) = s.effect_handle;
    cal(c).mBoolPlaceHolder1 = s.bool1;
    cal(c).mBoolPlaceHolder2 = s.bool2;
}

fn state_from(c: P, s: &mut EeCalamityState) {
    let f = *cal(c);
    let t = target_location(c);
    s.time_alive = f.mTimeAlive;
    s.float1 = f.mFloatPlaceHolder1;
    s.float2 = f.mFloatPlaceHolder2;
    s.int1 = f.mIntPlaceHolder1 as i32;
    s.int2 = f.mIntPlaceHolder2 as i32;
    s.target = [t.x, t.y, t.z];
    s.epicenter_factor = f.mEpicenterFactor;
    s.effect_handle = *effect_handle(c);
    s.bool1 = f.mBoolPlaceHolder1;
    s.bool2 = f.mBoolPlaceHolder2;
}

// ---- the classes' world steps (what each EECC* unit held; the original's addresses in each comment)

/// The class's first effect from the caster to (x, y, z) of the call (CALT records the point); its handle (none
/// asked for without `with_handle`).
fn caster_effect(kl: P, c: P, call: &EeCalamityCall, with_handle: bool) -> u32 {
    let at = Ge3DPoint::new(call.x, call.y, call.z);
    let mut handle = 0u32;
    start_point(&at);
    eff_at(caster(c), &at, effect(kl, 1), if with_handle { Some(&mut handle) } else { None });
    handle
}

/// A unit's orders cleared and the unit enabled (the time warp's start, the mind control's cure).
fn clear_orders(cx: P) {
    crate::gamecpp::gameops_direct::cx_clear_build_targets(cx, &[], &[]);
    let mut i: u32 = 0;
    while i < crate::gamecpp::gameops_direct::cx_num_goal_queues(cx, &[], &[]) as u32 {
        crate::gamecpp::gameops_direct::cx_clear_goal_queue(cx, &[i as i64], &[]);
        i = i.wrapping_add(1);
    }
    crate::gamecpp::gameops_direct::cx_clear_goals(cx, &[0], &[]);
    set_disabled(cx, false, 0);
}

/// The quake's area around the target: `GERectangle(top left, bottom right)`.
fn set_area(c: P, kl: P) {
    let at = target_location(c);
    let r = klass(kl).mRadius;
    let rect = GeRectangle { bottom: at.y + r, left: at.x - r, right: at.x + r, top: at.y - r };
    super::records::cal_links(c).mRectangle = rect;
}

/// EECCEarthquake::CreateCracks 0xb0502 (with SetAffectedArea 0xb06b5 and CreateCrack 0xb071c): the quake's area,
/// then cracks radiating from the target at roughly even, randomly jittered angles until one fails.
fn quake_cracks(random: &ee_base::random::RandomStream, kl: P, c: P) {
    let mut t = GeTransformation::IDENTITY;
    let mut direction = GeVector::default();
    let count = klass(kl).mCrackCount;
    let step = 6.2831855f32 / count as f32;
    set_area(c, kl);
    let center = target_location(c);
    let mut i: u32 = 0;
    while i < count as u32 {
        direction.y = random.generate() - 0.5 + klass(kl).mRadius;
        t.rotate(((random.generate() * 0.5 - 0.25) * step) + step, 0.0, 0.0);
        let offset = t.apply_vector(direction);
        let to = Ge3DPoint::new(center.x + offset.x, offset.y + center.y, 0.0);
        if eff_between(&center, &to, effect(kl, 1)) != 0 {
            break;
        }
        i = i.wrapping_add(1);
    }
}

/// EECCHurricane::CreateStorm 0xb1226: the storm unit centred on the target at the calamity's height, with the storm
/// effect on it, as the calamity's target; false if the unit could not be created.
fn create_storm(kl: P, c: P) -> bool {
    let mut t = GeTransformation::IDENTITY;
    let at = target_location(c);
    let index = klass(kl).mUnitClassIndex as i64;
    let half = ucf(crate::tech_tree::objects::class_at(index)).mTileSize as f32 * 0.5;
    set_position(&mut t, at.x - half, at.y - half, cal(c).mHeight);
    let u = super::calamity_objects::create_unit(c, index as i32, t.m, -1);
    if u == 0 {
        return false;
    }
    eff_unit(u, effect(kl, 2), None);
    crate::gamecpp::gameops_direct::cx_set_built(complex(u), &[1, 0, 1], &[]);
    set_target(c, u);
    true
}

/// The map tiles within the class's radius of the target (EECCAreaEffect 0xaf411: minus those an area effect makes
/// immune when immunity blocks it; EECCLeprosy 0xb1a97: all).
fn affected_tiles(run: &Run<'_>, immunity: bool) -> Vec<[i32; 2]> {
    let (areas, host, kl, c) = (run.areas, run.host, run.kl, run.c);
    let at = target_location(c);
    let v = host_tiles(host);
    ee_sim::units::uu_ffi::tiles_in_radius(
        Some(run.recording),
        floor(at.x),
        floor(at.y),
        klass(kl).mRadiusTiles as u32,
        true,
        v,
    );
    let player = (immunity && klass(kl).mIsBlockedByImmunity).then(|| cal(c).mPlayerNumber as u32);
    let Some((mut tiles, protected)) = run.owner.inspect(std::panic::Location::caller(), |world| {
        let published = ee_sim::world::WorldView::from_world(world)?.rts().get().mMap;
        let map = world.map_by_handle(published as u64)?;
        let tiles: Vec<_> =
            v.iter().copied().filter(|[x, y]| map.tile(i64::from(*x as u32), i64::from(*y as u32)).is_some()).collect();
        let protected = player.map(|p| areas.search_in(world, ee_sim::tech::area_records::Search::Effect(3), p, None));
        Some((tiles, protected))
    }) else {
        return Vec::new();
    };
    if let Some(search) = protected {
        tiles.retain(|[x, y]| search.find(ee_base::math::types::Ge2DPoint { x: *x as f32, y: *y as f32 }).is_none());
    }
    tiles
}

/// EECCAreaEffect::ApplyEffect 0xaf726 (also the extra damage's and the mind control's, which affects the caster's
/// own units too) and EECCLeprosy::ApplyEffect 0xb1dd3: the units in range whose type is in the unit set handed to
/// the contagion helper; the area effects take enemies of the caster (of nature without one), the leprosy every unit
/// but an immune one (which shows its immunity when immunity blocks the leprosy).
fn apply_effect(run: &Run<'_>) {
    let (host, kl, c) = (run.host, run.kl, run.c);
    let leprosy = klass(kl).mClassEnum as i32 == kind::CAL_K_LEPROSY;
    let at = target_location(c);
    affected_tiles(run, !leprosy);
    let units = ee_sim::units::uu_ffi::units_in_radius(at.x, at.y, klass(kl).mRadiusTiles as f32);
    *host_scratch(host) = units.clone();
    let helper = super::calamity_objects::contagion_helper(cal(c).mIntPlaceHolder1);
    for &u in units.iter().rev() {
        let u = u as P;
        let member = ee_sim::units::UnitMembership { unit: u as u64, index: klass(kl).mUnitSet as u32 as usize };
        if !member.read() {
            continue;
        }
        if leprosy {
            let immunity =
                if klass(kl).mIsBlockedByImmunity { ee_sim::units::cu_world::immunity_graphic(u as u64) } else { None };
            if let Some(effect_out) = immunity {
                if effect_out != 0 {
                    eff_unit(u, effect_out, None);
                }
            } else {
                helper_add_unit(helper, u);
            }
        } else if caster(c) != 0 {
            let caster_player = unit_player(caster(c));
            let player = unit_player(u);
            if (player != caster_player && enemy(caster_player, player_id(player)) != 0)
                || klass(kl).mClassEnum as i32 == kind::CAL_K_AE_MIND_CONTROL
            {
                helper_add_unit(helper, u);
            }
        } else {
            let gaia = crate::gamecpp::records::g_player(0);
            let player = unit_player(u);
            if player != gaia && enemy(gaia, player_id(player)) != 0 {
                helper_add_unit(helper, u);
            }
        }
    }
}

/// EECCLeprosy::ShowEffects 0xb1cca: the leprosy effect from the caster (or the target without one; 0xb1a52) to a
/// random point on every affected tile.
fn leprosy_effects(run: &Run<'_>) {
    let (random, kl, c) = (run.random, run.kl, run.c);
    let tiles = affected_tiles(run, false);
    let source = if caster(c) != 0 { position(&location(complex(caster(c)))) } else { target_location(c) };
    for t in tiles {
        let x = t[0] as f32 + (random.generate() - 0.5) + 0.5;
        let y = t[1] as f32 + (random.generate() - 0.5) + 0.5;
        let z = crate::gamecpp::gameops_direct::tile_height_f(
            crate::gamecpp::gameops_direct::map_tile(0, &[t[0] as i64, t[1] as i64], &[]) as usize,
            &[],
            &[],
        ) as f32;
        eff_between(&source, &Ge3DPoint::new(x, y, z), effect(kl, 1));
    }
}

/// EECCVolcano::ClearArea 0xb46bc: movable units off the volcano's footprint, to their next waypoint outside it, else
/// onto the first free ring tile (nearest the sort corner), their path dropped.
fn volcano_clear_area(run: &Run<'_>, uc: P, x: i32, y: i32) {
    let host = run.host;
    let size = ucf(uc).mTileSize;
    let half = size / 2;
    let left = x.wrapping_sub(half);
    let top = y.wrapping_sub(half);
    let extent = half - if size % 2 == 0 { 1 } else { 0 };
    let area = GeRectangle {
        bottom: y.wrapping_add(extent) as f32,
        left: left as f32,
        right: x.wrapping_add(extent) as f32,
        top: top as f32,
    };
    let v = host_scratch(host);
    ee_sim::units::uu_ffi::units_in_rectangle(run.recording, area.left, area.top, area.right, area.bottom, v);
    let units = v.clone();
    for &u in &units {
        let cx = complex(u as P);
        if cx == 0 || ee_sim::units::uu_ffi::ee_units_uu_is_unit_movable(cx as u64) == 0 {
            continue;
        }
        let mut moved = false;
        if crate::gamecpp::gameops_direct::cx_waypoint_count(cx, &[], &[]) > 0 {
            while crate::gamecpp::gameops_direct::cx_next_waypoint(cx, &[], &[]) == 0 {
                let mut waypoint = Ge3DPoint::default();
                let mut length = 0f32;
                if crate::gamecpp::gameops_direct::cx_get_path_start(cx, &[ptr(&mut waypoint), ptr(&mut length)], &[])
                    != 0
                {
                    continue;
                }
                let (wx, wy) = (waypoint.x, waypoint.y);
                if wx >= area.left && wx <= area.right && wy >= area.top && wy <= area.bottom {
                    continue;
                }
                let mut t = location(cx);
                set_position(&mut t, waypoint.x, waypoint.y, waypoint.z);
                set_transformation(cx, &t);
                moved = true;
                break;
            }
        }
        if moved {
            continue;
        }
        // the host's tile list (replaced: not appended), sorted nearest the corner first by MSVC's std::sort
        // (EETileDistanceLess: the order of tiles at one distance is the introsort's)
        let tv = &mut ch(host).tiles;
        ee_sim::units::uu_ffi::block_ring(
            Some(run.recording),
            0,
            left as i32,
            top as i32,
            size as i32,
            size as i32,
            tv,
            false,
            true,
        );
        let (cx0, cy0) = (left.wrapping_add(size).wrapping_sub(1), top);
        let d = |t: &ee_sim::units::uu_tiles::Tile| {
            let (dy, dx) = (cy0.wrapping_sub(t[1] as i32), cx0.wrapping_sub(t[0] as i32));
            dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
        };
        ee_sim::units::msvc_sort::sort_by(tv, |a, b| d(a) < d(b));
        let tiles = tv.clone();
        for t in tiles {
            let (tx, ty) = (t[0] as i64, t[1] as i64);
            let tile = crate::gamecpp::gameops_direct::map_tile(0, &[tx, ty], &[]) as usize;
            if tile == 0
                || super::map::tile_has_units(tile)
                || ee_sim::units::uu_ffi::ee_units_uu_can_stand_on(t[0], t[1], cx as u64) == 0
            {
                continue;
            }
            let mut tr = location(cx);
            let mut at = Ge3DPoint::new(t[0] as f32 + 0.5, t[1] as f32 + 0.5, tr.z());
            let class = unit_class(cx);
            if ucf(class).mDomains & k::CAL_C_MOVEMENT_AIR != 0 {
                at.z = crate::gamecpp::gameops_direct::uc_height_at_f(class, &[pa(cx), cptr(&at)], &[]) as f32;
            } else if mesh_valid(tx, ty) {
                at.z = mesh_z(at.x, at.y);
            }
            set_position(&mut tr, at.x, at.y, at.z);
            set_transformation(cx, &tr);
            crate::gamecpp::gameops_direct::cx_drop_path(cx, &[], &[]);
            start_action(cx, k::CAL_C_ACTION_IDLE);
            break;
        }
    }
}

/// The Windows `max(a, b)`: `(a > b) ? a : b`.
fn wmax(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}

/// EECCVolcano::GetMaximumHeight 0xb4b62: the highest terrain mesh height in the 7 by 7 tile block around the
/// location.
fn volcano_maximum_height(at: &Ge3DPoint) -> f32 {
    let z = |x: i32, y: i32| crate::gamecpp::gameops_direct::mesh_get_z_f(0, &[x as i64, y as i64], &[]) as f32;
    let mut maximum = -3.4028235e38f32;
    let radius = floor(3.5);
    let end_x = floor(at.x).wrapping_add(radius);
    let start_y = floor(at.y).wrapping_sub(radius);
    let end_y = floor(at.y).wrapping_add(radius);
    let mut y = end_y;
    while y > start_y {
        let mut x = floor(at.x).wrapping_sub(radius);
        while x < end_x {
            maximum = wmax(maximum, z(x, y + 1));
            maximum = wmax(maximum, z(x + 1, y + 1));
            maximum = wmax(maximum, z(x + 1, y));
            maximum = wmax(maximum, z(x, y));
            x += 1;
        }
        y -= 1;
    }
    maximum
}

/// EECCVolcano::CreateVolcano 0xb4d19: the volcano unit for the calamity's player centred on the target, units cleared
/// off its footprint, as the calamity's target.
fn create_volcano(run: &Run<'_>) {
    let (kl, c) = (run.kl, run.c);
    let mut t = GeTransformation::IDENTITY;
    let at = target_location(c);
    let index = klass(kl).mUnitClassIndex as i64;
    let uc = crate::tech_tree::objects::class_at(index);
    let half = ucf(uc).mTileSize as f32 * 0.5;
    set_position(&mut t, at.x - half, at.y - half, cal(c).mHeight - 0.9);
    let u = super::calamity_objects::create_unit(c, index as i32, t.m, cal(c).mPlayerNumber as i32);
    if u != 0 {
        crate::gamecpp::gameops_direct::cx_set_built(complex(u), &[1, 0, 1], &[]);
        volcano_clear_area(run, uc, floor(at.x - 0.5) as i32, floor(at.y - 0.5) as i32);
        set_target(c, u);
    }
}

/// EECCTimeWarp::PlayEffect 0xb3ede: the departure (main sound; the secondary one without it) or arrival (secondary
/// sound) effect at the location.
fn warp_effect(kl: P, at: &Ge3DPoint, c: P, departing: bool) {
    let mut handle = 0u32;
    let e = if departing { effect(kl, 2) } else { effect(kl, 3) };
    if e != 0 {
        eff_placed(at, e, Some(&mut handle));
        *effect_handle(c) = handle;
    }
    // the departure plays the main sound (the secondary one used to play here too, so the main sound was never heard)
    let main = klass(kl).mSound as P;
    let sound = if departing && main != 0 { main } else { klass(kl).mSecondarySound as P };
    let node = play_node(sound, volume(sound), 0.0, 1.0);
    keep_sound(c, node, !departing);
}

/// The ground under (x, y), 0 off the mesh.
fn ground_at(x: f32, y: f32) -> (f32, bool) {
    let valid = mesh_valid(floor(x) as i64, floor(y) as i64);
    (if valid { mesh_z(x, y) } else { 0.0 }, valid)
}

/// EECCTimeWarp::Return 0xb3fc9: the target back near its old tile (at its old height above ground if it flies, a
/// ship on the water, facing as before) with the arrival effects; killed if no place is found.
fn warp_return(kl: P, c: P) {
    let target_unit = target(c);
    if target_unit == 0 {
        return;
    }
    let cx = complex(target_unit);
    crate::gamecpp::gameops_direct::cx_set_is_tinted(cx, &[1], &[]);
    let tile = super::records::cal_tile(c);
    let Some(mut t) = find_placement(kl, cx, tile[0], tile[1]) else {
        crate::gamecpp::gameops_direct::un_kill(cx, &[1, 0, 0], &[]);
        return;
    };
    let (ground, valid) = ground_at(t.x(), t.y());
    let class = unit_class(cx);
    let domains = ucf(class).mDomains;
    if domains & k::CAL_C_MOVEMENT_AIR != 0 {
        t.m[2][3] = cal(c).mFloatPlaceHolder1 + ground;
    } else if domains & k::CAL_C_MOVEMENT_SEA != 0 && valid {
        // put the ship back on the water surface
        let mut g = position(&t);
        crate::gamecpp::gameops_direct::uc_ground_location(class, &[ptr(&mut g)], &[]);
        t.m[2][3] = g.z;
    }
    let mut at = position(&t);
    at.z = crate::gamecpp::gameops_direct::cx_effect_height_f(cx, &[1], &[]) as f32 * 0.5 + at.z;
    eff_placed(&at, effect(kl, 4), None);
    let mut at = position(&t);
    at.z = crate::gamecpp::gameops_direct::cx_effect_height_f(cx, &[1], &[]) as f32 + at.z + 0.2;
    warp_effect(kl, &at, c, false);
    t.set_orientation(RotationOrder::Ypr, cal(c).mFloatPlaceHolder2, 0.0, 0.0);
    set_transformation(cx, &t);
}

/// EECCTimeWarp::Depart 0xb41dd: the live target off the map (off-map reason 3), its height above ground, facing and
/// position remembered; otherwise the calamity is marked finished.
fn warp_depart(c: P) {
    let target_unit = target(c);
    if target_unit == 0 {
        return;
    }
    let cx = complex(target_unit);
    if rts(cx).mTileX == -10000 || !(uf(cx).mHitPoints > 0) {
        let f = cal(c);
        f.mIntPlaceHolder2 = -1;
        f.mBoolPlaceHolder1 = true;
        f.mBoolPlaceHolder2 = true;
        return;
    }
    crate::gamecpp::gameops_direct::cx_set_is_tinted(cx, &[0], &[]);
    let p = unit_position(cx);
    let (ground, _) = ground_at(p.x, p.y);
    cal(c).mFloatPlaceHolder1 = p.z - ground;
    let o: GeOrientation = location(cx).orientation();
    cal(c).mFloatPlaceHolder2 = o.yaw;
    super::records::cal_links(c).mTargetLocation = p;
    off_map(cx, 3);
}

/// The teleported caster placed at the tile (EECCTeleport::Teleport's two tries): its group told, the arrival
/// effect, its hit points scaled by the damage share (at least 1), enabled; false if no place is found.
fn teleport_to(kl: P, caster_unit: P, x: i32, y: i32) -> bool {
    let cx = complex(caster_unit);
    let Some(t) = find_placement(kl, cx, x as u32, y as u32) else { return false };
    set_transformation(cx, &t);
    let group = crate::gamecpp::records::cx(cx).mActiveGroup.map_or(0, ee_sim::ids::GroupId::to_raw) as P;
    if group != 0 {
        let at = position(&t);
        crate::gamecpp::gameops_direct::group_tell(group, &[pa(cx), cptr(&at)], &[]);
    }
    eff_unit(caster_unit, effect(kl, 2), None);
    let hit_points = lrintf(uf(cx).mHitPoints as f32 * klass(kl).mDamageShare);
    crate::gamecpp::gameops_direct::cx_set_hit_points(cx, &[if 1 > hit_points { 1 } else { hit_points as i64 }], &[]);
    set_disabled(cx, false, 0);
    true
}

/// EECCTeleport::Teleport 0xb3665: the live caster near the target, else near where it left, else killed; the
/// arrival sound.
fn teleport(kl: P, c: P) {
    let caster_unit = caster(c);
    if caster_unit == 0 || !(uf(caster_unit).mHitPoints > 0) {
        return;
    }
    let sound = klass(kl).mSecondarySound as P;
    let node = play_node(sound, volume(sound), 0.0, 1.0);
    keep_sound(c, node, true);
    let cx = complex(caster_unit);
    let at = target_location(c);
    // SAFETY: the unit's U2DPoint<float> member
    let left =
        *super::records::at_head_mut::<[f32; 2]>(crate::gamecpp::gameops_direct::cx_u0_dc(cx, &[], &[]) as usize, 0);
    if !teleport_to(kl, caster_unit, floor(at.x) as i32, floor(at.y) as i32)
        && !teleport_to(kl, caster_unit, floor(left[0]) as i32, floor(left[1]) as i32)
    {
        crate::gamecpp::gameops_direct::un_kill(cx, &[1, 0, 0], &[]);
    }
}

/// EECCTeleport::HoldCaster 0xb390b: the live caster off the map at its position, disabled, off-map reason 4.
fn teleport_hold(c: P) {
    let caster_unit = caster(c);
    if caster_unit == 0 || !(uf(caster_unit).mHitPoints > 0) {
        return;
    }
    let cx = complex(caster_unit);
    set_disabled(cx, true, 0);
    let t = location(cx);
    let p = [t.x(), t.y()];
    crate::gamecpp::gameops_direct::cx_set2_d_position(cx, &[cptr(&p)], &[]);
    off_map(cx, 4);
}

/// The first part of a unit's model, LOD 0's bounding radius (None without a model or part).
fn model_radius(u: P) -> Option<f32> {
    let model = crate::gamecpp::gameops_direct::un_get_model(u, &[], &[]) as usize;
    if model == 0 {
        return None;
    }
    let part = crate::gamecpp::gameops_direct::model_part0(model, &[], &[]) as usize;
    if part == 0 {
        return None;
    }
    Some(crate::gamecpp::gameops_direct::ge_model_radius_f(part, &[0], &[]) as f32)
}

/// EECCLogicBomb's AdjustLocation 0xb21c2: the location raised by the target model's first part's LOD-0 bounding
/// radius.
fn bomb_adjust(c: P, at: &mut Ge3DPoint) {
    let target_unit = target(c);
    if target_unit == 0 {
        return;
    }
    if let Some(r) = model_radius(target_unit) {
        at.z = r + at.z;
    }
}

/// EECCLogicBomb's disabling of a live target (its update): the disable effect above it, disabled (0x1c), a wonder
/// no more; halted, a gate opened.
fn bomb_disable(kl: P, c: P) {
    let target_unit = target(c);
    if target_unit == 0 {
        return;
    }
    let cx = crate::gamecpp::gameops_direct::un_get_complex(target_unit, &[], &[]) as usize;
    if !(uf(cx).mHitPoints > 0) {
        return;
    }
    let e = effect(kl, 3);
    if e != 0 {
        let mut handle = 0u32;
        let model = crate::gamecpp::gameops_direct::un_get_model(cx, &[], &[]) as usize;
        let height = crate::gamecpp::gameops_direct::ge_model_radius_f(
            crate::gamecpp::gameops_direct::model_part0(model, &[], &[]) as usize,
            &[0],
            &[],
        ) as f32;
        let mut p = unit_position(cx);
        p.z = p.z + height * 1.5;
        eff_placed(&p, e, Some(&mut handle));
        *effect_handle(c) = handle;
    }
    set_disabled(cx, true, 0x1c);
    let node =
        crate::tech_tree::objects::node_of_handle(crate::gamecpp::gameops_direct::un_tech_node(cx, &[], &[]) as usize);
    if node.is_some_and(|n| crate::tech_tree::objects::data_kind(n) == 4) {
        if let Some(refs) = ee_sim::units::player::refs_of(unit_player(cx) as u64) {
            ee_sim::units::player::with_ref(&refs, |p| p.remove_wonder(cx as u64));
        }
    }
    if ucf(unit_class(target_unit)).mCategory as u64 != k::CAL_C_UNIT_CATEGORY_GATE {
        crate::gamecpp::gameops_direct::cx_halt(cx, &[], &[]);
    } else {
        start_action(cx, k::CAL_C_ACTION_OPEN);
        let class = unit_class(target_unit);
        crate::gamecpp::gameops_direct::cx_set_open_fraction(cx, &[], &[1.0]);
        crate::gamecpp::gameops_direct::cx_set_open_fraction(
            crate::gamecpp::gameops_direct::uc_last_linked_carrier(class, &[pa(cx)], &[]) as usize,
            &[],
            &[1.0],
        );
        crate::gamecpp::gameops_direct::cx_set_open_fraction(
            crate::gamecpp::gameops_direct::uc_last_linked(class, &[pa(cx)], &[]) as usize,
            &[],
            &[1.0],
        );
    }
}

/// EECCMeteorStorm::LaunchMeteor 0xb2795: a nature-owned meteor 7 tiles north of and above a random point near the
/// target, diving onto that point.
fn launch_meteor(random: &ee_base::random::RandomStream, kl: P, c: P) {
    let at = target_location(c);
    let offset_x = (0.5 - random.generate()) * klass(kl).mRadius;
    let offset_y = (0.5 - random.generate()) * klass(kl).mRadius;
    let class = crate::tech_tree::objects::class_at(klass(kl).mUnitClassIndex as i64);
    let start = Ge3DPoint::new(at.x + offset_x, offset_y + (at.y + 7.0), at.z + 7.0);
    let goal_at = Ge3DPoint::new(start.x, at.y + offset_y, at.z);
    let gaia = crate::gamecpp::records::g_player(0);
    let u = crate::gamecpp::gameops_direct::uc_create_unit(
        class,
        &[floor(start.x) as i64, floor(start.y) as i64, player_id(gaia) as i64, 0, pa(caster(c))],
        &[],
    ) as usize;
    let meteor = complex(u);
    crate::gamecpp::gameops_direct::uc_play_creation_effect(class, &[pa(meteor)], &[]);
    crate::gamecpp::gameops_direct::cx_set_launcher_class(meteor, class);
    crate::gamecpp::gameops_direct::cx_set_owner(meteor, &[pa(meteor)], &[]);
    let goal = crate::gamecpp::gameops_direct::new_attack_ground(0, &[cptr(&goal_at), 0], &[]) as usize;
    crate::gamecpp::gameops_direct::cx_set_goal(meteor, &[pa(goal), 0, 0], &[]);
    crate::gamecpp::gameops_direct::cx_set_velocity(
        meteor,
        &[],
        &[crate::gamecpp::gameops_direct::cx_max_velocity_f(meteor, &[], &[]) as f32],
    );
    crate::gamecpp::gameops_direct::cx_set_projectile_start(meteor, &[cptr(&start)], &[]);
    crate::gamecpp::gameops_direct::cx_set_location(meteor, &[cptr(&start), 1], &[]);
    crate::gamecpp::gameops_direct::cx_set_height(meteor, &[], &[start.z]);
    let mut t = location(meteor);
    let p = position(&t);
    let direction = t.apply_vector(GeVector::new(0.0, 1.0, 0.0));
    let yaw = um_arctan2(-direction.x, direction.y);
    crate::gamecpp::gameops_direct::cx_set_flight_time(meteor, &[0], &[]);
    crate::gamecpp::gameops_direct::cx_set_orientation(meteor, &[], &[yaw, -0.707, 0.0]);
    crate::gamecpp::gameops_direct::cx_set_projectile_start(meteor, &[cptr(&p)], &[]);
    crate::gamecpp::gameops_direct::cx_set_velocity(
        meteor,
        &[],
        &[um_cos(-0.707) * crate::gamecpp::gameops_direct::cx_max_velocity_f(meteor, &[], &[]) as f32],
    );
    t.set_orientation(RotationOrder::Ypr, yaw, -0.707, 0.0);
    ee_sim::units::uu_body::game::update_tile(meteor as u64, &t.m);
}

/// EECCCloaking::CloakUnit 0xafd37: a living capitol that is not already casting casts cloaking on itself, its power
/// topped up to the cost first.
fn cloak_unit(c: P, cx: P) {
    let goal = crate::gamecpp::records::cx(cx).mGoalState.map_or(0, ee_sim::ids::GoalId::to_raw) as usize;
    if !(uf(cx).mHitPoints > 0)
        || (goal != 0 && (ee_sim::units::goal_obj::goal_kind_at(goal) as i64) == k::CAL_C_GOAL_CAST_CALAMITY)
    {
        return;
    }
    let cost = klass(super::records::cal_links(c).mClass as P).mCost;
    if cf(cx).mPower < cost && cf(cx).mPower != cost {
        cf(cx).mPower = cost;
    }
    let (x, y) = (rts(cx).mTileX, rts(cx).mTileY);
    let goal = crate::gamecpp::gameops_direct::new_cast_calamity(cx, &[0, x as i64, y as i64, 0x43d, 1], &[]) as usize;
    crate::gamecpp::gameops_direct::cx_set_goal(cx, &[pa(goal), 0, 0], &[]);
    start_action(cx, k::CAL_C_ACTION_CALAMITY_PRE_CAST);
}

/// EECCCloaking::CloakGroup 0xafb38: the player's capitols chained within twice the cloak radius of the caster, each
/// other one cloaked too (a capitol near several members is listed more than once).
fn cloak_group(areas: &AreaRecords, host: P, c: P, cx: P, area_effect: P) {
    let v = host_scratch(host);
    let player = player_id(unit_player(cx));
    ee_sim::units::uu_ffi::player_units_of_type(k::CAL_C_UNIT_TYPE_CAPITOL as i32, player as i32, v);
    let candidates = v.clone();
    let range = crate::gamecpp::gameops_direct::ae_radius_f(areas, area_effect) * 2.0;
    let mut group: Vec<P> = vec![cx];
    loop {
        let mut added = false;
        for &cand in &candidates {
            let cand = crate::gamecpp::gameops_direct::un_cast_complex(cand as P, &[], &[]) as usize;
            if group.contains(&cand) {
                continue;
            }
            let cl = unit_position(cand);
            let size = group.len();
            for m in 0..size {
                let ml = unit_position(group[m]);
                if (cl.x - ml.x).abs() <= range && (cl.y - ml.y).abs() <= range {
                    group.push(cand);
                    added = true;
                }
            }
        }
        if !added {
            break;
        }
    }
    for &m in &group {
        let m = crate::gamecpp::gameops_direct::un_cast_complex(m, &[], &[]) as usize;
        if m != cx {
            cloak_unit(c, m);
        }
    }
}

/// The run's objects.
struct Run<'a> {
    owner: &'a crate::sim_world::WorldCell,
    recording: &'a ee_sim::app::capture::Recording,
    random: &'a ee_base::random::RandomStream,
    table: &'a ee_sim::world::graphic_effects::GraphicEffects,
    areas: &'a AreaRecords,
    host: P,
    kl: P,
    c: P,
}

/// The classes' own steps of their Rust Start and Stop (EeCalamityOp::ClassStep, its index), by class.
fn class_step(r: &Run<'_>, call: &EeCalamityCall, out: &mut EeCalamityReply) -> bool {
    let (kl, c) = (r.kl, r.c);
    let target_unit = target(c);
    let caster_unit = caster(c);
    let class_enum = klass(kl).mClassEnum as i32;
    let step = class_enum.wrapping_mul(8).wrapping_add(call.index);
    let is = |kind: i32, index: i32| step == kind * 8 + index;
    if is(kind::CAL_K_EARTHQUAKE, 1) {
        // CreateSourceEffect's caster part: the quake's area around the target, the source effect from the caster
        let at = target_location(c);
        set_area(c, kl);
        let cx = complex(caster_unit);
        if cx != 0 {
            let source = position(&location(cx));
            out.ok = true;
            out.value = eff_between(&source, &at, effect(kl, 2)) as i32;
            out.x = source.distance_to(at);
        }
    } else if is(kind::CAL_K_HURRICANE, 1) {
        caster_effect(kl, c, call, false);
    } else if is(kind::CAL_K_LOGIC_BOMB, 4) || is(kind::CAL_K_DROP_OBJECT, 2) {
        caster_effect(kl, c, call, true);
    } else if is(kind::CAL_K_AREA_EFFECT, 1) || is(kind::CAL_K_AE_EXTRA_DAMAGE, 1) || is(kind::CAL_K_AE_MIND_CONTROL, 1)
    {
        // the area effects keep the handle
        out.id = caster_effect(kl, c, call, true);
    } else if is(kind::CAL_K_PLAGUE, 1) {
        // EECCPlague::ShowEffect 0xb3131: a disease effect between the caster's and the target's positions, or a
        // tracer beam between them
        if caster_unit != 0 {
            let e = effect(kl, 1);
            let kind = r.table.read(e, |row| row.fields.mKind as i64).unwrap_or_default();
            if kind == k::CAL_C_EFFECT_3D_DISEASE {
                let from = unit_position(caster_unit);
                let to = unit_position(target_unit);
                eff_between(&from, &to, e);
            } else if kind == k::CAL_C_EFFECT_3D_TRACER_BEAM {
                eff_between_units(caster_unit, target_unit, e, None);
            }
        }
    } else if is(kind::CAL_K_LEPROSY, 1) {
        leprosy_effects(r);
    } else if is(kind::CAL_K_VOLCANO, 1) {
        // the placed effect at the volcano, then the highest ground around it
        let at = Ge3DPoint::new(call.x, call.y, call.z);
        start_point(&at);
        eff_placed(&at, effect(kl, 1), None);
        out.x = volcano_maximum_height(&at);
    } else if is(kind::CAL_K_FIRE, 1) {
        eff_unit(target_unit, effect(kl, 1), None);
    } else if is(kind::CAL_K_MORALE, 1) {
        let mut handle = 0u32;
        eff_between_units(caster_unit, complex(target_unit), effect(kl, 1), Some(&mut handle));
        out.id = handle;
    } else if is(kind::CAL_K_MORALE, 2) {
        let f = cf(complex(target_unit));
        f.mPositiveMorale = f.mPositiveMorale.wrapping_sub(1);
    } else if is(kind::CAL_K_MORALE, 3) {
        let f = cf(complex(target_unit));
        f.mNegativeMorale = f.mNegativeMorale.wrapping_sub(1);
    } else if is(kind::CAL_K_TIME_WARP, 1) {
        let cx = complex(target_unit);
        set_disabled(cx, true, 0xf);
        crate::gamecpp::gameops_direct::cx_halt(complex(target_unit), &[], &[]);
    } else if is(kind::CAL_K_TIME_WARP, 2) {
        // the warp's effect above the unit
        let cx = complex(target_unit);
        let mut handle = 0u32;
        let mut at = unit_position(cx);
        at.z = crate::gamecpp::gameops_direct::cx_effect_height_f(cx, &[1], &[]) as f32 + at.z + 0.2;
        start_point(&at);
        eff_at(caster_unit, &at, effect(kl, 1), Some(&mut handle));
        out.id = handle;
    } else if is(kind::CAL_K_TIME_WARP, 3) {
        // untinted, its orders cleared, enabled; its category
        let cx = complex(target_unit);
        crate::gamecpp::gameops_direct::cx_set_is_tinted(cx, &[0], &[]);
        clear_orders(cx);
        out.value = ucf(unit_class(cx)).mCategory as i32;
    } else if is(kind::CAL_K_TIME_WARP, 4) {
        start_action(complex(target_unit), call.value as i64);
    } else if is(kind::CAL_K_TELEPORT, 1) {
        set_disabled(complex(caster_unit), true, 0x10);
        eff_unit(caster_unit, effect(kl, 1), None);
    } else if is(kind::CAL_K_TELEPORT, 2) {
        set_disabled(complex(caster_unit), false, 0);
    } else if is(kind::CAL_K_CONSCRIPTION, 1) {
        let player = unit_player(caster_unit);
        let tech = crate::tech_tree::objects::get(
            crate::tech_tree::objects::player_tree(player),
            k::CAL_C_TECH_CONSCRIPTION_SPELL as i32,
        );
        let unit_type = ucf(unit_class(caster_unit)).mUnitType as i64;
        let tech = crate::tech_tree::objects::handle_of(tech);
        out.ok = crate::gamecpp::gameops_direct::pl_can_afford(player, &[pa(tech), unit_type, 1], &[]) != 0;
    } else if is(kind::CAL_K_CONSCRIPTION, 2) {
        let target_cx = complex(target_unit);
        let player = unit_player(caster_unit);
        let tech = crate::tech_tree::objects::get(
            crate::tech_tree::objects::player_tree(player),
            k::CAL_C_TECH_CONSCRIPTION_SPELL as i32,
        );
        let unit_type = ucf(unit_class(caster_unit)).mUnitType as i64;
        let tech = crate::tech_tree::objects::handle_of(tech);
        crate::gamecpp::gameops_direct::pl_pay(player, &[pa(tech), unit_type], &[1.0]);
        crate::gamecpp::gameops_direct::cx_play_effect(target_cx, &[0x138d], &[]);
        crate::gamecpp::gameops_direct::play_unit_effect(target_cx, &[0x138d], &[]);
    } else if is(kind::CAL_K_LOGIC_BOMB, 1) {
        let mut at = Ge3DPoint::new(call.x, call.y, call.z);
        bomb_adjust(c, &mut at);
        out.x = at.x;
        out.y = at.y;
        out.z = at.z;
    } else if is(kind::CAL_K_LOGIC_BOMB, 2) {
        // the target enabled again; its node's kind (-1 without one)
        set_disabled(complex(target_unit), false, 0);
        crate::gamecpp::gameops_direct::uc_action_changed(unit_class(target_unit), &[pa(complex(target_unit))], &[]);
        let node = crate::gamecpp::gameops_direct::un_tech_node(target_unit, &[], &[]) as usize;
        out.value = crate::tech_tree::objects::node_of_handle(node)
            .map_or(-1, |n| crate::tech_tree::objects::data_kind(n) as i32);
    } else if is(kind::CAL_K_LOGIC_BOMB, 3) {
        crate::gamecpp::gameops_direct::pl_add_wonder(unit_player(target_unit), &[pa(complex(target_unit)), 0], &[]);
    } else if is(kind::CAL_K_DROP_OBJECT, 1) {
        // the dropped unit next to the target, attacking it
        let dropper = complex(caster_unit);
        let mut at = Ge3DPoint::default();
        let drop_target =
            crate::gamecpp::gameops_direct::combat_find_drop(dropper, &[pa(target_unit), ptr(&mut at)], &[]) as usize;
        let class = crate::tech_tree::objects::class_at(klass(kl).mUnitClassIndex as i64);
        let player = player_id(unit_player(dropper));
        let u = crate::gamecpp::gameops_direct::uc_create_unit(
            class,
            &[floor(at.x) as i64, floor(at.y) as i64, player as i64, 0, pa(dropper)],
            &[],
        ) as usize;
        crate::gamecpp::gameops_direct::cx_set_launcher_class(complex(u), class);
        crate::gamecpp::gameops_direct::cx_set_owner(complex(u), &[pa(complex(u))], &[]);
        let goal = crate::gamecpp::gameops_direct::new_attack_unit(
            crate::gamecpp::gameops_direct::un_get_complex(u, &[], &[]) as usize,
            &[pa(drop_target), 0, 0],
            &[],
        ) as usize;
        crate::gamecpp::gameops_direct::cx_set_goal(complex(u), &[pa(goal), 0, 0], &[]);
        crate::gamecpp::gameops_direct::cx_set_velocity(complex(u), &[], &[0.0]);
        crate::gamecpp::gameops_direct::cx_set_projectile_start(complex(u), &[cptr(&at)], &[]);
        crate::gamecpp::gameops_direct::cx_set_height(complex(u), &[], &[at.z]);
    } else if is(kind::CAL_K_CLOAKING, 1) {
        // the cloak's area effect on the caster, the target its position, the sound, the cloak flag; a capitol's
        // group
        // Resolve the caster and its variant together. A modified template
        // can use the morale bonus, and loading media can re-enter the game.
        let (cx, variant) =
            super::records::read_unit_in(r.owner, super::records::UnitKey::Handle(caster_unit), |world, unit| {
                use ee_sim::units::kinds::{EE_OBJECT_KIND_COMPLEX_UNIT, EE_UNIT_OBJECT_KINDS};
                let kind = unit.rts.mObjectKind.mValue as usize;
                let cx = if EE_UNIT_OBJECT_KINDS[kind] & EE_OBJECT_KIND_COMPLEX_UNIT != 0 { caster_unit } else { 0 };
                Some((cx, ee_sim::world::view::game_variant_id(world)))
            })
            .unwrap_or_default();
        let area_effect =
            r.areas.create(0x2e, ee_sim::ids::AreaOwnerHandle::from_raw(cx), variant).expect("live area effect");
        crate::gamecpp::gameops_direct::cx_area_effects_add(r.owner, r.areas, cx, area_effect);
        r.areas.release(area_effect);
        super::records::cal_links(c).mTargetLocation = unit_position(cx);
        let sound = klass(kl).mSound as P;
        let node = play_node(sound, volume(sound), 0.0, 1.0);
        keep_sound(c, node, false);
        cf(cx).mCloaked = 1;
        ch(r.host).pending = area_effect.raw();
        out.ok = ucf(unit_class(cx)).mUnitType as u64 == k::CAL_C_UNIT_TYPE_CAPITOL;
    } else if is(kind::CAL_K_CLOAKING, 2) {
        let cx = crate::gamecpp::gameops_direct::un_cast_complex(caster_unit, &[], &[]) as usize;
        cloak_group(r.areas, r.host, c, cx, ch(r.host).pending);
    } else if is(kind::CAL_K_CLOAKING, 3) {
        eff_unit(caster_unit, effect(kl, 1), None);
    } else if is(kind::CAL_K_CLOAKING, 4) {
        crate::gamecpp::gameops_direct::cx_area_effects_remove(
            r.owner,
            r.areas,
            crate::gamecpp::gameops_direct::un_cast_complex(caster_unit, &[], &[]) as usize,
            8,
        );
    } else if is(kind::CAL_K_CLOAKING, 5) {
        cf(crate::gamecpp::gameops_direct::un_cast_complex(caster_unit, &[], &[]) as usize).mCloaked = 0;
    } else {
        return false;
    }
    true
}

fn host_unit(host: P, index: i32) -> P {
    ch(host).units[index as usize] as P
}

/// Every call of the classes' Rust starts, stops and updates; false for one no class answers.
fn answer(r: &Run<'_>, call: &EeCalamityCall, out: &mut EeCalamityReply) -> bool {
    use EeCalamityOp as C;
    let (host, kl, c) = (r.host, r.kl, r.c);
    match call.op {
        // the handles the world views read through (calamity_views.rs: the target's, the caster's and the tiles'
        // plain members never reach this host)
        C::TargetHandle => out.key = target(c) as u64,
        C::CasterHandle => out.key = caster(c) as u64,
        C::WorldHandle => out.key = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize as u64,
        C::HelperUpdate => {
            let helper = super::calamity_objects::contagion_helper(call.index as i32);
            capture(cap::CAL_W_HELPER_UPDATE, call.index as i64, (helper != 0) as i64, 0.0, 0.0);
            if helper != 0 {
                crate::gamecpp::calamity_capture::ee_gamecpp_capture_contagion(
                    r.recording,
                    r.random,
                    helper as *mut c_void,
                    call.x,
                );
            }
        }
        C::Sound => {
            let sound = ch(host).sounds[(call.index != 0) as usize];
            super::calamity_objects::calamity_class_update_sound(c, sound, call.x, call.y, call.value != 0);
        }
        C::UnitsNear => {
            let at = [call.x, call.y, call.z];
            ch(host).units = ee_sim::units::uu_ffi::units_near(at, call.w);
            let near = ch(host).units.len() as i32;
            capture(cap::CAL_W_UNITS_NEAR, near as i64, 0, 0.0, 0.0);
            out.value = near;
            out.id = near as u32;
        }
        C::CasterContinent => out.value = crate::gamecpp::gameops_direct::continent_of_unit(caster(c), &[], &[]) as i32,
        C::QuakeUnit => {
            // the earthquake's tests in its order: a land building, alive, then the continent
            let u = host_unit(host, call.index);
            out.id = rts(u).mUnitID as u32;
            if crate::gamecpp::gameops_direct::uc_is_land_building(unit_class(u), &[], &[]) != 0 {
                out.flags |= 1;
                if uf(u).mHitPoints > 0 {
                    out.flags |= 2;
                    out.value = crate::gamecpp::gameops_direct::continent_of_unit(u, &[], &[]) as i32;
                }
            }
        }
        C::Immune => {
            let u = host_unit(host, call.index);
            if let Some(e) = ee_sim::units::cu_world::immunity_graphic(u as u64) {
                capture(cap::CAL_W_IMMUNE, rts(u).mUnitID as i64, 0, 0.0, 0.0);
                if e != 0 {
                    eff_unit(u, e, None);
                }
                out.ok = true;
            }
        }
        C::Carried => {
            let u = host_unit(host, call.index);
            if let Some(carrier) = crate::gamecpp::records::linked_carrier(u) {
                out.ok = true;
                out.key = carrier as u64;
            }
        }
        C::TakeHit => {
            let u = host_unit(host, call.index);
            let attacker = if call.x != 0.0 { target(c) } else { caster(c) };
            let mode: i64 = if klass(kl).mIsBlockedByImmunity { 2 } else { 3 };
            let player = cal(c).mPlayerNumber;
            capture(cap::CAL_W_TAKE_HIT, rts(u).mUnitID as i64, call.value as i64, player as f32, mode as f32);
            crate::gamecpp::gameops_direct::un_take_hit(
                u,
                &[pa(attacker), call.value as i64, player as i64, mode],
                &[],
            );
        }
        C::StormUnit => {
            // the hurricane's tests in its order, stopping at the first that skips the unit
            let storm = target(c);
            let storm_unit = complex(storm);
            let u = host_unit(host, call.index);
            out.id = rts(u).mUnitID as u32;
            let player = unit_player(u);
            let storm_player = unit_player(storm_unit);
            if rts(u).mUnitID == rts(storm).mUnitID {
                out.flags |= 1;
            } else if player == storm_player {
                out.flags |= 2;
            } else if enemy(storm_player, player_id(player)) != 0 {
                out.flags |= 4;
                let member =
                    ee_sim::units::UnitMembership { unit: u as u64, index: klass(kl).mUnitSet as u32 as usize };
                if member.read() {
                    out.flags |= 8;
                    if uf(u).mHitPoints > 0 {
                        out.flags |= 16;
                        out.x = ee_sim::units::uu_ffi::ee_units_uu_distance_squared(u as u64, storm_unit as u64);
                        out.y = ee_sim::units::uu_ffi::unit_radius(u as u64, storm_unit as u64);
                        if player == crate::gamecpp::records::g_player(0) {
                            out.flags |= 32;
                        }
                    }
                }
            }
        }
        C::Random => {
            let x = r.random.generate();
            capture(cap::CAL_W_RANDOM, 0, 0, x, 0.0);
            out.x = x;
        }
        C::RandomGenerate => {
            let x = r.random.generate();
            capture(cap::CAL_W_RANDOM, 0, 0, x, 0.0);
            out.x = x;
        }
        C::RandomRange => {
            let x = r.random.generate() * (call.y - call.x) + call.x;
            capture(cap::CAL_W_RANDOM, 1, 0, x, 0.0);
            out.x = x;
        }
        C::PlayClassSound => {
            super::calamity_objects::calamity_class_play_sound(kl, c);
        }
        C::DestroyEffect => {
            let handle = call.value as u32;
            capture(cap::CAL_W_DESTROY_EFFECT, handle as i32 as i64, 0, 0.0, 0.0);
            crate::gamecpp::gameops_direct::eff_destroy(0, &[handle as i64], &[]);
        }
        C::MeshZ => out.x = mesh_z(call.x, call.y),
        // the starts' and stops' (calamity_start.rs)
        C::StopSound => {
            super::calamity_objects::calamity_stop_sound(c, call.index != 0);
        }
        C::DestroyHelper => {
            let done = super::calamity_objects::contagion_rust()
                .destroy(&mut crate::gamecpp::calamity_io::GameContagion, call.index as i32);
            crate::gamecpp::gameops_direct::verify(0, &[done as i64, call.value as i64], &[]);
        }
        C::StartHelper => {
            let functor = klass(kl).mFunctor as P;
            let id = super::calamity_objects::contagion_create(functor, c, 0);
            out.ok = super::calamity_objects::contagion_helper(id) != 0;
            out.value = id as i32;
        }
        C::StartSound => {
            let sound = ch(host).sounds[0];
            let mut vol = volume(sound);
            let mut pan = 0.0f32;
            let mut pitch = 1.0f32;
            if call.value != 0 {
                let at = Ge3DPoint::new(call.x, call.y, call.z);
                crate::gamecpp::gameops_direct::so_calamity_params(
                    0,
                    &[cptr(&at), ptr(&mut vol), ptr(&mut pan), ptr(&mut pitch)],
                    &[volume(sound)],
                );
                crate::gamecpp::calamity_capture::ee_gamecpp_capture_start_event(
                    k::CAL_C_START_SOUND as i32,
                    0,
                    0,
                    vol,
                    pan,
                );
            }
            let node = play_node(sound, vol, pan, pitch);
            keep_sound(c, node, false);
        }
        C::SetHeight => cal(c).mHeight = call.x,
        C::KillTarget => {
            let u = target(c);
            crate::gamecpp::gameops_direct::un_kill(u, &[0, 0, 0], &[]);
            crate::gamecpp::gameops_direct::pl_deselect(
                r.owner,
                super::records::unit_player_in(r.owner, u),
                &[pa(u)],
                &[],
            );
            set_target(c, 0);
        }
        C::CasterSightOff => {
            crate::gamecpp::gameops_direct::cx_sight_off_here(complex(caster(c)), &[], &[]);
        }
        C::CasterSight => out.x = cf(complex(caster(c))).mSight,
        C::CasterSightOn => {
            let cx = complex(caster(c));
            crate::gamecpp::gameops_direct::cx_set_sight(cx, &[], &[call.x]);
            crate::gamecpp::gameops_direct::cx_sight_on_here(cx, &[], &[]);
        }
        C::TargetProtected => {
            out.ok = crate::gamecpp::gameops_direct::cx_is_protected(complex(target(c)), &[], &[]) != 0
        }
        // the classes' own (each answered for the classes whose runs send it)
        C::ClassStep => return class_step(r, call, out),
        C::Cracks => {
            capture(cap::CAL_W_CRACKS, 0, 0, 0.0, 0.0);
            quake_cracks(r.random, kl, c);
        }
        C::CameraDistance => {
            // the earthquake's UpdateEpicenterFactor: the distance from the camera to the target, in the view plane
            let at = target_location(c);
            let mut view = Ge3DPoint::default();
            crate::gamecpp::gameops_direct::viewport_inverse_apply(0, &[cptr(&at), ptr(&mut view)], &[]);
            view.y = 0.0;
            out.x = view.distance_to(Ge3DPoint::default());
        }
        C::Shake => {
            // the earthquake's ShakeCamera: the local player's camera (once per player and manager update)
            let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
            // SAFETY: the live player's record
            let shaken = &mut crate::gamecpp::records::pl_fields_mut(player).mEarthquakeShaken;
            if !*shaken {
                *shaken = true;
                let (angle, amplitude) = (call.x, call.y);
                capture(cap::CAL_W_SHAKE, 0, 0, angle, amplitude);
                let mut at = super::camera_io::location();
                at.x += um_cos(angle) * amplitude;
                at.y = at.y + um_cos(1.5707964 - angle) * amplitude;
                super::camera_io::set_location(&at, true, true);
                super::records::cal_links(c).mShakeLocation = at;
            }
        }
        C::CreateStorm => {
            let created = create_storm(kl, c);
            capture(cap::CAL_W_CREATE_STORM, created as i64, 0, 0.0, 0.0);
        }
        C::StormPrepare => {
            let storm_unit = complex(target(c));
            crate::gamecpp::gameops_direct::cx_set_is_deletable(storm_unit, &[0], &[]);
            let p = position(&location(storm_unit));
            out.x = p.x;
            out.y = p.y;
            out.z = p.z;
        }
        C::Strike => {
            let storm_unit = complex(target(c));
            let u = host_unit(host, call.index);
            capture(cap::CAL_W_STRIKE, rts(u).mUnitID as i64, 0, 0.0, 0.0);
            let e = effect(kl, 3);
            if r.table.read(e, |row| row.fields.mKind as i64).unwrap_or_default() == k::CAL_C_EFFECT_2D_LIGHTNING {
                eff_unit(u, e, None);
            } else {
                eff_between_units(storm_unit, u, e, None);
            }
        }
        C::LaunchMeteor => {
            capture(cap::CAL_W_LAUNCH_METEOR, 0, 0, 0.0, 0.0);
            launch_meteor(r.random, kl, c);
        }
        C::CreateVolcano => {
            create_volcano(r);
            let volcano = target(c);
            eff_unit(volcano, effect(kl, 3), None);
            let result = eff_unit(volcano, effect(kl, 2), None);
            capture(cap::CAL_W_CREATE_VOLCANO, result, 0, 0.0, 0.0);
            out.value = result as i32;
        }
        C::WarpTint | C::WarpAwayEffect => {
            // the time warp's departure: the unit tinted, its effect and sound above it; or the placed effect where
            // it leaves
            let cx = complex(target(c));
            let mut at = unit_position(cx);
            if call.op == C::WarpAwayEffect {
                at.z = crate::gamecpp::gameops_direct::cx_effect_height_f(cx, &[1], &[]) as f32 * 0.5 + at.z;
                eff_placed(&at, effect(kl, 4), None);
                return true;
            }
            at.z = crate::gamecpp::gameops_direct::cx_effect_height_f(cx, &[1], &[]) as f32 + at.z + 0.2;
            capture(cap::CAL_W_WARP_TINT, 0, 0, 0.0, 0.0);
            crate::gamecpp::gameops_direct::cx_set_is_tinted(cx, &[1], &[]);
            warp_effect(kl, &at, c, true);
        }
        C::WarpDepart => {
            capture(cap::CAL_W_WARP_DEPART, 0, 0, 0.0, 0.0);
            warp_depart(c);
        }
        C::WarpReturn => {
            capture(cap::CAL_W_WARP_RETURN, 0, 0, 0.0, 0.0);
            warp_return(kl, c);
        }
        C::WarpBlink => {
            let cx = complex(target(c));
            capture(cap::CAL_W_WARP_BLINK, 0, 0, 0.0, 0.0);
            // the warped unit's tint, blinking while it is away (were EEGameOps.cpp's sWarpColor and sBlackColor:
            // EECCTimeWarp's two .bss colours 0x4e5fb8/0x4e5fc8)
            const WARP: [f32; 3] = [0.484375, 0.0, 0.734375];
            const BLACK: [f32; 3] = [0.0, 0.0, 0.0];
            if crate::gamecpp::gameops_direct::cx_is_color(cx, &[], &WARP) != 0 {
                crate::gamecpp::gameops_direct::cx_set_color(cx, &[], &BLACK);
            } else {
                crate::gamecpp::gameops_direct::cx_set_color(cx, &[], &WARP);
            }
        }
        C::Hold => {
            capture(cap::CAL_W_HOLD, 0, 0, 0.0, 0.0);
            teleport_hold(c);
        }
        C::Teleport => {
            capture(cap::CAL_W_TELEPORT, 0, 0, 0.0, 0.0);
            teleport(kl, c);
        }
        C::LogicBombMark => {
            capture(cap::CAL_W_LOGIC_BOMB_MARK, 0, 0, 0.0, 0.0);
            let mut at = target_location(c);
            bomb_adjust(c, &mut at);
            at.z = mesh_z(at.x, at.y) + 0.05;
            eff_placed(&at, effect(kl, 2), None);
        }
        C::LogicBombDisable => {
            capture(cap::CAL_W_LOGIC_BOMB_DISABLE, 0, 0, 0.0, 0.0);
            bomb_disable(kl, c);
        }
        C::CreateHelper => {
            let id = super::calamity_objects::contagion_create(klass(kl).mFunctor as P, c, 0);
            capture(cap::CAL_W_CREATE_HELPER, id as i64, 0, 0.0, 0.0);
            out.value = id as i32;
        }
        C::ApplyEffect => {
            capture(cap::CAL_W_APPLY_EFFECT, 0, 0, 0.0, 0.0);
            apply_effect(r);
        }
        C::PlacedEffect => {
            let at = Ge3DPoint::new(call.x, call.y, call.z);
            let mut handle = 0u32;
            eff_placed(&at, effect(kl, 2), Some(&mut handle));
            capture(cap::CAL_W_PLACED_EFFECT, handle as i32 as i64, 0, at.x, at.z);
            out.id = handle;
        }
        C::Morale => {
            capture(cap::CAL_W_MORALE, 0, 0, 0.0, 0.0);
            let t = target(c);
            let e = crate::gamecpp::records::uc_links(unit_class(t)).mMoraleEffect.raw();
            if e != 0 {
                let mut handle = 0u32;
                eff_unit(t, e, Some(&mut handle));
                if *effect_handle(c) != 0 {
                    crate::gamecpp::gameops_direct::eff_destroy(0, &[*effect_handle(c) as i64], &[]);
                }
                *effect_handle(c) = handle;
            }
            let f = cf(complex(t));
            if klass(kl).mPositive {
                f.mPositiveMorale = f.mPositiveMorale.wrapping_add(1);
            } else {
                f.mNegativeMorale = f.mNegativeMorale.wrapping_add(1);
            }
            let sound = klass(kl).mSecondarySound as P;
            if sound != 0 {
                crate::gamecpp::gameops_direct::so_play(sound, &[], &[volume(sound), 0.0, 1.0]);
            }
        }
        C::SpecialAttack | C::SpecialLocation => {
            // the caster's order: a special attack on the target unit, or to the target location
            let cx = complex(caster(c));
            if call.op == C::SpecialAttack {
                let t = target(c);
                capture(cap::CAL_W_SPECIAL_ATTACK, rts(t).mUnitID as i64, 0, 0.0, 0.0);
                crate::gamecpp::gameops_direct::cx_clear_goals(cx, &[0], &[]);
                let goal = crate::gamecpp::gameops_direct::new_attack_unit(cx, &[pa(t), 1, 0], &[]) as usize;
                crate::gamecpp::gameops_direct::cx_set_goal(cx, &[pa(goal), 0, 0], &[]);
                cf(cx).mIsSpecialAttack = true;
                start_action(cx, k::CAL_C_ACTION_ATTACK_ENEMY_UNIT);
            } else {
                let at = target_location(c);
                capture(cap::CAL_W_SPECIAL_LOCATION, 0, 0, 0.0, 0.0);
                crate::gamecpp::gameops_direct::cx_clear_goals(cx, &[0], &[]);
                let goal = crate::gamecpp::gameops_direct::new_location(0, &[cptr(&at), 1, 1, 0, 0, 0], &[0.0]) as P;
                crate::gamecpp::gameops_direct::cx_set_goal(cx, &[pa(goal), 0, 0], &[]);
                start_action(cx, k::CAL_C_ACTION_SPECIAL_LOCATION);
            }
        }
        _ => return false,
    }
    true
}

/// The host of the classes' Rust runs (`EeCalamityHostFfi::call`, set by EECalamityUpdate.cpp's runs): the calamity
/// as the Rust update has it for the world step, and back after it.
pub fn calamity_call(
    owner: &crate::sim_world::WorldCell,
    env: &ee_sim::world::environment::Environment,
    host: &mut super::calamity_io::CalHost,
    state: &mut EeCalamityState,
    call: &EeCalamityCall,
) -> EeCalamityReply {
    let host_p = core::ptr::from_mut(host) as P;
    let r = Run {
        owner,
        recording: &env.calamities.recording,
        random: &env.random,
        table: env.graphic_effects(),
        areas: &env.areas,
        host: host_p,
        kl: host.class,
        c: host.calamity,
    };
    state_to(state, r.c);
    let mut out = EeCalamityReply::default();
    let answered = answer(&r, call, &mut out);
    crate::gamecpp::gameops_direct::verify(0, &[answered as i64, 1], &[]);
    state_from(r.c, state);
    out
}

/// The calamity's numeric members as a run's state (the run's start).
///
/// # Safety
/// `calamity` is a live `EECalamity`.
pub fn ee_gamecpp_calamity_state(calamity: *mut c_void) -> EeCalamityState {
    let mut s = EeCalamityState::default();
    state_from(calamity as P, &mut s);
    s
}

/// The run's state back into the calamity (the run's end).
pub fn ee_gamecpp_calamity_set_state(state: &EeCalamityState, calamity: *mut c_void) {
    state_to(state, calamity as P);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_max_keeps_the_first_on_a_tie_and_takes_the_second_against_nan() {
        assert_eq!(wmax(1.0, 2.0), 2.0);
        assert_eq!(wmax(2.0, 1.0), 2.0);
        assert!(wmax(f32::NAN, 1.0) == 1.0);
        assert!(wmax(1.0, f32::NAN).is_nan());
        assert_eq!(wmax(-0.0, 0.0).to_bits(), 0.0f32.to_bits());
    }

    #[test]
    fn the_class_steps_are_keyed_as_the_cpp_switch() {
        // ClassStep's `mClassEnum * 8 + index`: no two keys of the classes collide
        let keys = [
            kind::CAL_K_EARTHQUAKE * 8 + 1,
            kind::CAL_K_HURRICANE * 8 + 1,
            kind::CAL_K_LOGIC_BOMB * 8 + 4,
            kind::CAL_K_DROP_OBJECT * 8 + 2,
            kind::CAL_K_AREA_EFFECT * 8 + 1,
            kind::CAL_K_CLOAKING * 8 + 5,
        ];
        let mut sorted = keys.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), keys.len());
        assert_eq!(cap::CAL_W_DESTROY_EFFECT, 26);
        assert_eq!(k::CAL_C_ACTION_OPEN, 15000);
    }
}
