//! The simulation capture's combat records (`ee/EESimCapture.h`; `EECombatCapture` in `ee/EECombatFormulas.h`):
//! the tag, the input record's bytes, the output's bytes. `replay` recomputes each output here and compares it byte
//! for byte; the gate (`tools/sim_capture.py replay`) runs it over captures of the C++ formulas.

use crate::combat::decide::*;
use crate::combat::*;
use std::collections::BTreeMap;

/// The tags (the little-endian u32 of the four letters) and their formulas' names.
pub const TAGS: [(&[u8; 4], &str); 37] = [
    (b"CBAF", "attack factor"),
    (b"CBDM", "damage"),
    (b"CBEL", "elevation"),
    (b"CBMO", "morale"),
    (b"CBTH", "hit points"),
    (b"CBDE", "damage effect"),
    (b"CBRG", "regenerate"),
    (b"CBTM", "garrison timer"),
    (b"CBHL", "heal"),
    (b"CBHS", "heal step"),
    (b"CBCC", "conversion cost"),
    (b"CBCV", "conversion"),
    (b"CBBP", "ballistic pitch"),
    (b"CBPA", "projectile arc"),
    (b"CBRH", "range to hit"),
    (b"CBRC", "can reach"),
    (b"CBRW", "work reach"),
    (b"CBRT", "gather reach"),
    (b"CBHR", "heal range"),
    (b"CBDT", "damage row"),
    (b"CBCN", "can convert"),
    (b"CBCH", "can heal"),
    (b"CBDP", "drop point (model and tile)"),
    (b"CBTL", "tile line"),
    (b"CBWP", "weapon tag point height"),
    (b"CBLS", "shot launch"),
    (b"CBLT", "turret launch"),
    (b"CBAP", "attach point"),
    (b"CBPJ", "projectile launch step"),
    (b"CBPS", "projectile step"),
    (b"CBMA", "missile acceleration"),
    (b"CBMH", "missile homing"),
    (b"CBFS", "new target screen"),
    (b"CBHD", "hit distance"),
    (b"CBGI", "ground impact"),
    (b"CBWI", "water impact"),
    (b"CBEW", "effect weapon point"),
];

pub fn tag(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

/// One record of a capture file: its tag and payload.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record<'a> {
    pub tag: u32,
    pub payload: &'a [u8],
}

/// Splits a capture file into records; `Err` names the offset of a truncated one.
pub fn records(data: &[u8]) -> Result<Vec<Record<'_>>, String> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        if data.len() - at < 8 {
            return Err(format!("truncated record header at {at}"));
        }
        let tag = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
        at += 8;
        if data.len() - at < size {
            return Err(format!("truncated record payload at {at}"));
        }
        out.push(Record { tag, payload: &data[at..at + size] });
        at += size;
    }
    Ok(out)
}

/// The records here are 4-byte integer and float fields only, serialized in little-endian layout order.
pub trait Plain: Copy {
    fn read_le(r: &mut &[u8]) -> Self;
    fn write_le(&self, out: &mut Vec<u8>);
}

impl Plain for f32 {
    fn read_le(r: &mut &[u8]) -> Self {
        let (head, rest) = r.split_at(4);
        *r = rest;
        f32::from_le_bytes(head.try_into().unwrap())
    }
    fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_bits().to_le_bytes());
    }
}

impl Plain for i32 {
    fn read_le(r: &mut &[u8]) -> Self {
        let (head, rest) = r.split_at(4);
        *r = rest;
        i32::from_le_bytes(head.try_into().unwrap())
    }
    fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

impl Plain for u32 {
    fn read_le(r: &mut &[u8]) -> Self {
        let (head, rest) = r.split_at(4);
        *r = rest;
        u32::from_le_bytes(head.try_into().unwrap())
    }
    fn write_le(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

impl<T: Plain, const N: usize> Plain for [T; N] {
    fn read_le(r: &mut &[u8]) -> Self {
        std::array::from_fn(|_| T::read_le(r))
    }
    fn write_le(&self, out: &mut Vec<u8>) {
        for item in self {
            item.write_le(out);
        }
    }
}

macro_rules! impl_plain {
    ($ty:path { $($field:ident),+ $(,)? }) => {
        impl Plain for $ty {
            fn read_le(r: &mut &[u8]) -> Self {
                Self { $($field: Plain::read_le(r)),+ }
            }
            fn write_le(&self, out: &mut Vec<u8>) {
                $(self.$field.write_le(out);)+
            }
        }
        impl crate::combat::captured::CaptureBytes for $ty {
            fn write_capture_bytes(&self, out: &mut Vec<u8>) {
                <Self as Plain>::write_le(self, out);
            }
        }
    };
}

impl_plain!(EeCombatAttackFactorIn {
    factor,
    attackable,
    players_present,
    attacker_human,
    target_human,
    has_rule,
    scale_human_target,
    scale_human_attacker
});
impl_plain!(EeCombatDamageIn {
    form,
    attack,
    attack_factor,
    weapon_factor,
    armor,
    elevation,
    fanatic,
    same_player,
    allied,
    herd,
    friendly_factor,
    minimum_damage,
    fanatic_factor,
    elevation_step,
    ally_factor,
    herd_ally_factor,
    trample_damage,
    trample_threshold
});
impl_plain!(EeCombatDamageOut { hit, amount });
impl_plain!(EeCombatElevationIn {
    applies,
    own_z,
    target_z,
    high_height,
    low_height,
    high_bonus,
    high_factor,
    low_factor
});
impl_plain!(EeCombatMoraleIn { value, positive, negative, positive_share, negative_share });
impl_plain!(EeCombatHitPointsIn { hit_points, damage, max_hit_points });
impl_plain!(EeCombatHitPointsOut { hit_points, badly_hurt });
impl_plain!(EeCombatDamageEffectIn { old_hit_points, hit_points, max_hit_points, threshold });
impl_plain!(EeCombatRegenerateIn { timer, tick_ms, hit_points, regeneration, max_hit_points, interval });
impl_plain!(EeCombatRegenerateOut { timer, hit_points, set });
impl_plain!(EeCombatTimerIn { timer, tick_ms, interval });
impl_plain!(EeCombatTimerOut { timer, due });
impl_plain!(EeCombatHealIn { hit_points, healing, max_hit_points });
impl_plain!(EeCombatHealOut { hit_points, set });
impl_plain!(EeCombatHealStepIn { elapsed, tick_ms });
impl_plain!(EeCombatHealStepOut { elapsed, due });
impl_plain!(EeCombatConversionCostIn { cost, power });
impl_plain!(EeCombatConversionIn { work_timer, tick_seconds, resistance, adaptation, rate, factor });
impl_plain!(EeCombatConversionOut { timer, due, threshold, miss_timer });
impl_plain!(EeCombatBallisticIn { from_x, from_y, from_z, to_x, to_y, to_z, speed, acceleration, high });
impl_plain!(EeCombatBallisticOut { reached, angle });
impl_plain!(EeCombatArcIn { flight_time_ms, gravity, pitch, meteor, max_velocity, launcher_speed, own_speed });
impl_plain!(EeCombatArcOut { move_y, move_z, pitch });
impl_plain!(EeCombatRangeIn { range, heal_range, crusader, distance_squared, building, inner_sphere });
impl_plain!(EeCombatReachIn { distance_squared, radius, other_radius, scale, flag_a, flag_b });
impl_plain!(EeCombatDamageRowIn { percent, scale, twin1, twin2 });
impl_plain!(EeCombatDamageRowOut { base, scaled1, scaled2 });
impl_plain!(EeCombatCanConvertIn {
    crusader,
    building_priest,
    adaptation,
    same_player,
    enemy,
    conversion_rate,
    target_disabled,
    target_protected,
    resistance,
    target_town_center,
    target_settlement,
    target_hit_points,
    attackable,
    damage,
    same_category,
    converts_priests,
    power,
    cost,
    target_land_priest,
    converts_buildings,
    target_land_building,
    at_copper,
    priest_x,
    priest_y,
    priest_z,
    target_x,
    target_y,
    target_z,
    range,
    priest_cyber,
    target_cyber,
    shielded
});
impl_plain!(EeCombatCanConvertOut { result, flag_written, flag });
impl_plain!(EeCombatCanHealIn {
    has_set,
    repairable,
    hit_points,
    maximum,
    threshold,
    same_unit,
    same_player,
    allied,
    in_set
});
impl_plain!(EeCombatDropIn {
    kind,
    offset,
    scale,
    built,
    hit_points,
    max_hit_points,
    transformation,
    tile_x,
    tile_y,
    tile_height
});
impl_plain!(EeCombatDropOut { x, y, z });
impl_plain!(crate::combat::geometry::EeCombatWeaponIn {
    kind,
    list_present,
    location,
    scale,
    turret,
    yaw,
    point,
    top,
    chain
});
impl_plain!(crate::combat::launch::EeCombatLaunchIn {
    kind,
    special,
    has_special,
    capital,
    legionnaire,
    point_count,
    weapon_index,
    building,
    turn,
    location,
    scale,
    yaw,
    point,
    target,
    chain
});
impl_plain!(crate::combat::launch::EeCombatLaunchOut { index, flaming, result, launch, point, tile });
impl_plain!(crate::combat::flight::EeCombatFlightIn {
    location,
    start,
    target,
    yaw,
    move_y,
    move_z,
    pitch,
    gravity,
    step,
    speed,
    max_speed,
    accel,
    max_angular,
    ground_read,
    ground_z
});
impl_plain!(crate::combat::flight::EeCombatFlightOut { moved, speed, matrix });
impl_plain!(crate::combat::screen::EeCombatScreenIn { kind, hit_points, range, read, distance });
impl_plain!(crate::combat::screen::EeCombatHitDistanceIn { from, to, x, y });
impl_plain!(crate::combat::impact::EeCombatImpactIn {
    kind,
    bomb,
    flight_time,
    start_z,
    position,
    tile_present,
    tile_height,
    has_goal,
    goal_kind,
    goal_location,
    target_building,
    target_tile,
    target_size,
    unit_tile,
    shell_hole,
    launcher_cp_base,
    launcher_missile_base,
    ground_read,
    ground_z,
    on_target_read,
    on_target,
    same_tile_read,
    same_tile,
    move_read,
    can_move
});
impl_plain!(crate::combat::impact::EeCombatImpactOut { result, stage, goal, goal_point, decal, place, offset });
impl_plain!(crate::combat::goals::EeCombatRead { code, value });
impl_plain!(crate::combat::goals::EeCombatConditionIn {
    kind,
    event,
    unit_id,
    target_id,
    goal_kind,
    human,
    range,
    reload_timer,
    reload_time,
    fire_over_walls,
    herd,
    crusader,
    convert,
    paratrooper_bomber,
    cloaked,
    flight_time,
    flight_time_max,
    heal_threshold,
    has_target,
    target_hp,
    target_tile,
    goal_tile,
    target_complex,
    target_velocity,
    target_cloakable,
    target_cloaked,
    target_cloak_radius,
    target_container,
    target_same_player,
    target_enemy,
    target_enemy_of,
    target_family,
    target_category,
    target_land_building,
    target_attack,
    target_max_hp,
    reads,
    log
});
impl_plain!(crate::combat::goals::EeCombatConditionOut { result, action });
impl_plain!(crate::combat::goals::EeCombatStepOp { op, arg, value });
impl_plain!(crate::combat::goals::EeCombatStepIn {
    kind,
    command,
    unit_id,
    target_id,
    reload_time,
    fire_over_walls,
    count,
    log
});

fn bytes_of<T: Plain>(value: &T) -> Vec<u8> {
    let mut out = Vec::with_capacity(std::mem::size_of::<T>());
    value.write_le(&mut out);
    debug_assert_eq!(out.len(), std::mem::size_of::<T>());
    out
}

fn from_bytes<T: Plain>(mut bytes: &[u8]) -> T {
    assert_eq!(bytes.len(), std::mem::size_of::<T>());
    let value = T::read_le(&mut bytes);
    debug_assert!(bytes.is_empty());
    value
}

/// Recomputes one record's output: `None` for a tag that is not a combat formula's, `Err` for a payload of the
/// wrong size, else whether the output is the captured one, byte for byte.
fn check<I: Plain + crate::combat::captured::CaptureBytes, O: Plain + crate::combat::captured::CaptureBytes>(
    payload: &[u8],
    formula: impl Fn(&I) -> O,
) -> Result<bool, String> {
    let (input_size, output_size) = (std::mem::size_of::<I>(), std::mem::size_of::<O>());
    if payload.len() != input_size + output_size {
        return Err(format!("payload of {} bytes, not {}", payload.len(), input_size + output_size));
    }
    let input: I = from_bytes(&payload[..input_size]);
    Ok(bytes_of(&formula(&input)) == payload[input_size..])
}

/// Recomputes a record (see `check`).
pub fn replay(record: &Record) -> Option<Result<bool, String>> {
    let p = record.payload;
    let t = record.tag;
    Some(if t == tag(b"CBAF") {
        check(p, attack_factor)
    } else if t == tag(b"CBDM") {
        check(p, damage)
    } else if t == tag(b"CBEL") {
        check(p, elevation)
    } else if t == tag(b"CBMO") {
        check(p, morale)
    } else if t == tag(b"CBTH") {
        check(p, hit_points)
    } else if t == tag(b"CBDE") {
        check(p, damage_effect)
    } else if t == tag(b"CBRG") {
        check(p, regenerate)
    } else if t == tag(b"CBTM") {
        check(p, timer)
    } else if t == tag(b"CBHL") {
        check(p, heal)
    } else if t == tag(b"CBHS") {
        check(p, heal_step)
    } else if t == tag(b"CBCC") {
        check(p, conversion_cost)
    } else if t == tag(b"CBCV") {
        check(p, conversion)
    } else if t == tag(b"CBBP") {
        check(p, ballistic)
    } else if t == tag(b"CBPA") {
        check(p, arc)
    } else if t == tag(b"CBRH") {
        check(p, range)
    } else if t == tag(b"CBRC") {
        check(p, can_reach)
    } else if t == tag(b"CBRW") {
        check(p, work_reach)
    } else if t == tag(b"CBRT") {
        check(p, gather_reach)
    } else if t == tag(b"CBHR") {
        check(p, |v: &[f32; 2]| within_range(v[0], v[1]))
    } else if t == tag(b"CBDT") {
        check(p, damage_row)
    } else if t == tag(b"CBCN") {
        check(p, can_convert)
    } else if t == tag(b"CBCH") {
        check(p, can_heal)
    } else if t == tag(b"CBDP") {
        // the input, then the point and the target's id: only the model's and the tile's point are computed here
        let size = std::mem::size_of::<EeCombatDropIn>();
        if p.len() != size + 16 {
            return Some(Err(format!("payload of {} bytes, not {}", p.len(), size + 16)));
        }
        let input: EeCombatDropIn = from_bytes(&p[..size]);
        if input.kind != DROP_KIND_MODEL && input.kind != DROP_KIND_TILE {
            return None;
        }
        Ok(bytes_of(&drop_point(&input)) == p[size..size + 12])
    } else if t == tag(b"CBTL") {
        // the ends and flags, the count, the tiles
        if p.len() < 28 || p.len() != 28 + 8 * i32_at(p, 24) as usize {
            return Some(Err(format!("payload of {} bytes", p.len())));
        }
        let v: Vec<i32> = (0..p.len() / 4).map(|n| i32_at(p, n * 4)).collect();
        let line = crate::combat::geometry::tile_line(v[0], v[1], v[2], v[3], v[4] != 0, v[5] != 0);
        let tiles: Vec<(i32, i32)> = v[7..].chunks(2).map(|c| (c[0], c[1])).collect();
        Ok(line == tiles)
    } else if t == tag(b"CBWP") {
        // the input, its chain's matrices, the height
        let size = std::mem::size_of::<crate::combat::geometry::EeCombatWeaponIn>();
        if p.len() < size + 4 {
            return Some(Err(format!("payload of {} bytes", p.len())));
        }
        let input: crate::combat::geometry::EeCombatWeaponIn = from_bytes(&p[..size]);
        let chain = input.chain.max(0) as usize;
        if p.len() != size + 64 * chain + 4 {
            return Some(Err(format!("payload of {} bytes, not {}", p.len(), size + 64 * chain + 4)));
        }
        let links: Vec<[f32; 16]> = (0..chain).map(|n| from_bytes(&p[size + 64 * n..size + 64 * n + 64])).collect();
        let height = crate::combat::geometry::weapon_height(&input, &links);
        Ok(height.to_bits().to_le_bytes() == p[p.len() - 4..])
    } else if t == tag(b"CBEW") {
        // the site, the input, its chain's matrices, the start
        let size = std::mem::size_of::<crate::combat::geometry::EeCombatWeaponIn>();
        if p.len() < 4 + size + 12 {
            return Some(Err(format!("payload of {} bytes", p.len())));
        }
        let input: crate::combat::geometry::EeCombatWeaponIn = from_bytes(&p[4..4 + size]);
        let chain = input.chain.max(0) as usize;
        if p.len() != 4 + size + 64 * chain + 12 {
            return Some(Err(format!("payload of {} bytes, not {}", p.len(), 4 + size + 64 * chain + 12)));
        }
        let at = 4 + size;
        let links: Vec<[f32; 16]> = (0..chain).map(|n| from_bytes(&p[at + 64 * n..at + 64 * n + 64])).collect();
        let point = crate::combat::geometry::weapon_point(&input, &links);
        let bytes: Vec<u8> = [point.x, point.y, point.z].iter().flat_map(|v| v.to_bits().to_le_bytes()).collect();
        Ok(bytes == p[p.len() - 12..])
    } else if t == tag(b"CBFS") {
        check(p, crate::combat::screen::screen)
    } else if t == tag(b"CBHD") {
        check(p, crate::combat::screen::hit_distance)
    } else if t == tag(b"CBPJ") {
        check(p, crate::combat::flight::projectile_launch)
    } else if t == tag(b"CBPS") {
        check(p, crate::combat::flight::projectile_step)
    } else if t == tag(b"CBMA") {
        check(p, crate::combat::flight::missile_accelerate)
    } else if t == tag(b"CBMH") {
        check(p, crate::combat::flight::missile_home)
    } else if t == tag(b"CBGI") || t == tag(b"CBWI") {
        // the record as the test wrote it (its lazy reads), the outcome: the test over its eager part, the host
        // answering from the record, must write both again
        let (size, out) = (
            std::mem::size_of::<crate::combat::impact::EeCombatImpactIn>(),
            std::mem::size_of::<crate::combat::impact::EeCombatImpactOut>(),
        );
        if p.len() != size + out {
            return Some(Err(format!("payload of {} bytes, not {}", p.len(), size + out)));
        }
        let input: crate::combat::impact::EeCombatImpactIn = from_bytes(&p[..size]);
        let (record, outcome) = crate::combat::impact::replay(&input);
        Ok(bytes_of(&record) == p[..size] && bytes_of(&outcome) == p[size..])
    } else if t == tag(b"CBLS") || t == tag(b"CBLT") || t == tag(b"CBAP") {
        // the input, its chain's matrices, the output
        let size = std::mem::size_of::<crate::combat::launch::EeCombatLaunchIn>();
        let out = std::mem::size_of::<crate::combat::launch::EeCombatLaunchOut>();
        if p.len() < size + out {
            return Some(Err(format!("payload of {} bytes", p.len())));
        }
        let input: crate::combat::launch::EeCombatLaunchIn = from_bytes(&p[..size]);
        let chain = input.chain.max(0) as usize;
        if p.len() != size + 64 * chain + out {
            return Some(Err(format!("payload of {} bytes, not {}", p.len(), size + 64 * chain + out)));
        }
        let links: Vec<[f32; 16]> = (0..chain).map(|n| from_bytes(&p[size + 64 * n..size + 64 * n + 64])).collect();
        Ok(bytes_of(&crate::combat::launch::launch(&input, &links)) == p[size + 64 * chain..])
    } else {
        return None;
    })
}

fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

/// Per tag: records, equal records, errors.
pub type Counts = BTreeMap<String, [u64; 3]>;

/// Replays every combat record of a capture file's bytes; the first few differences go to `report`.
pub fn replay_all(data: &[u8], counts: &mut Counts, report: &mut dyn FnMut(String)) -> Result<(), String> {
    for record in records(data)? {
        let Some(result) = replay(&record) else { continue };
        let name = String::from_utf8_lossy(&record.tag.to_le_bytes()).into_owned();
        let entry = counts.entry(name.clone()).or_default();
        entry[0] += 1;
        match result {
            Ok(true) => entry[1] += 1,
            Ok(false) => {
                if entry[0] - entry[1] - entry[2] <= 3 {
                    report(format!("{name} differs: payload {:02x?}", record.payload));
                }
            }
            Err(e) => {
                entry[2] += 1;
                report(format!("{name}: {e}"));
            }
        }
    }
    Ok(())
}

/// A record's bytes as the C++ capture writes them (for tests and tools).
pub fn encode<I: Plain + crate::combat::captured::CaptureBytes, O: Plain + crate::combat::captured::CaptureBytes>(
    name: &[u8; 4],
    input: &I,
    output: &O,
) -> Vec<u8> {
    let (input, output) = (bytes_of(input), bytes_of(output));
    let mut out = Vec::with_capacity(8 + input.len() + output.len());
    out.extend_from_slice(&tag(name).to_le_bytes());
    out.extend_from_slice(&((input.len() + output.len()) as u32).to_le_bytes());
    out.extend_from_slice(&input);
    out.extend_from_slice(&output);
    out
}
