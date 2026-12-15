//! TEST ONLY: the area effects' records of the simulation capture (`ee/EEAECapture.h`; tools/sim_capture.py, every
//! profile; was `EEAECapture.cpp`'s bodies, UI lane round 12) in Rust over the one-statement shims of that unit. It
//! reads the world and writes nothing to it:
//!   AETP  every template as `Init` left it, once at the first tick: its index, its numbers, its graphic effects and
//!         media by table index (-1 none, -2 a media not in the table)
//!   AEFX  after each `EEAEManager::Tick`: the elapsed time; per unit (players 1.. in order, each player's units in
//!         order) that owns or is affected by an effect: its id, hit points, cloak flags, each own effect (kind, id,
//!         player, location, checksum, strength, radius, scale, immunity, the three modifiers of 1000, the morale
//!         count, its cover of its own unit) and each affecting effect (as its owner's id, its index in the owner's
//!         list, its kind); the unit count; the active list the same way; the running state's save bytes.
//! The physics session supplies the recording after the manager finishes its passes.

use ee_sim::app::capture::AreaTick;

use ee_sim::tech::area_effect::EE_AREA_EFFECT_MORALE_FROM_BUILDINGS;

use crate::screens::area_effect_obj as obj;
use crate::screens::game_cpp::AreaCpp;

fn tag(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

/// A record's payload (little-endian, as `EESimCaptureRecord`'s).
#[derive(Default)]
pub(crate) struct Record(pub Vec<u8>);

impl Record {
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i64) {
        self.0.extend_from_slice(&(v as i32).to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
}

/// A media's table index (-1 for none, -2 when the table does not hold it).
fn media_index<C: AreaCpp + ?Sized>(c: &mut C, media: usize) -> i64 {
    if media == 0 {
        return -1;
    }
    let mut i = 0;
    while i < c.aec_media_count() {
        if c.aec_media_at(i) == media {
            return i as i64;
        }
        i += 1;
    }
    -2
}

/// An effect as its owner's id and its index in the owner's own list (the last match), and its kind.
fn reference<C: AreaCpp + ?Sized>(c: &mut C, r: &mut Record, effect: usize) {
    let owner = c.aeh_owner(effect);
    let mut index: i64 = -1;
    if owner != 0 {
        let mut i = 0;
        while i < c.aes_own_count(owner) {
            if c.aes_own_at(owner, i) == effect {
                index = i as i64;
            }
            i += 1;
        }
    }
    r.u32(if owner != 0 { c.aes_unit_id(owner) as u32 } else { 0xffff_ffff });
    r.i32(index);
    let t = c.ae_template(effect);
    r.i32(obj::tfields(c.records(), t).mKind as i64);
}

/// An own effect's state.
fn own<C: AreaCpp + ?Sized>(world: &crate::sim_world::WorldCell, c: &mut C, r: &mut Record, effect: usize) {
    let t = c.ae_template(effect);
    let tf = obj::tfields(c.records(), t);
    let e = obj::fields(c.records(), effect);
    r.i32(tf.mKind as i64);
    r.i32(tf.mID as i64);
    r.i32(e.mPlayer as i64);
    let (x, y) = (c.aes_effect_x(effect), c.aes_effect_y(effect));
    r.f32(x);
    r.f32(y);
    r.i32(c.aec_checksum(effect));
    r.i32(obj::strength(c, effect) as i64);
    r.f32(obj::radius(c, effect));
    r.f32(obj::scale(c, effect));
    r.u32(ee_sim::tech::area_effect::is_immunity(&e) as u32);
    for kind in 1..=3 {
        let out = obj::modify(c, effect, kind, 1000);
        r.u32(out.is_some() as u32);
        r.i32(out.unwrap_or(-12345) as i64);
    }
    let morale = e.mKind == EE_AREA_EFFECT_MORALE_FROM_BUILDINGS;
    let (dirty, max, count): (bool, i32, i32) = if morale { (e.mDirty, e.mMax, e.mCount) } else { (false, 0, 0) };
    r.u32(morale as u32 | (dirty as u32) << 1);
    r.i32(max as i64);
    r.i32(count as i64);
    let owner = c.aeh_owner(effect);
    if owner != 0 {
        let point = ee_base::math::types::Ge2DPoint { x, y };
        let check = world.inspect(std::panic::Location::caller(), |w| {
            c.records().coverage_in(w, effect, owner as u64, Some((e.mPlayer, point)))
        });
        r.u32(check.is_some_and(ee_sim::tech::area_records::CoverageCheck::covers) as u32);
    } else {
        r.u32(2);
    }
}

/// AETP: every template.
fn templates<C: AreaCpp + ?Sized>(c: &mut C, commit: &mut impl FnMut(u32, &[u8])) {
    for i in 0..c.aec_template_count() {
        let t = c.aec_template_at(i);
        let mut r = Record::default();
        r.u32(i as u32);
        r.u32((t != 0) as u32);
        if t != 0 {
            let (f, indices, media) =
                c.records().capture_template(ee_sim::ids::AreaTemplateHandle::from_raw(t).expect("live area template"));
            for v in [f.mKind, f.mID, f.mShape, f.mMode] {
                r.i32(v as i64);
            }
            r.f32(f.mRadius);
            for v in [f.mUnitSet, f.mMaxLevel, f.mLevel, f.mL44, f.mL48, f.mL4C] {
                r.i32(v as i64);
            }
            for v in [f.mRed, f.mGreen, f.mBlue, f.mAlpha, f.mF60] {
                r.f32(v);
            }
            r.u32(
                f.mB64 as u32
                    | (f.mB65 as u32) << 1
                    | (f.mB66 as u32) << 2
                    | (f.mB67 as u32) << 3
                    | (f.mB68 as u32) << 4,
            );
            for v in [f.mColorRed, f.mColorGreen, f.mColorBlue, f.mColorAlpha] {
                r.f32(v);
            }
            for index in indices {
                r.i32(i64::from(index));
            }
            r.i32(media_index(c, media));
        }
        commit(tag(b"AETP"), &r.0);
    }
}

/// AEFX after a tick of `elapsed` (the templates' records first, once).
/// `commit` writes a record (tag, payload).
pub(crate) fn tick<C: AreaCpp + ?Sized>(
    world: &crate::sim_world::WorldCell,
    c: &mut C,
    elapsed: f32,
    mode: AreaTick,
    commit: &mut impl FnMut(u32, &[u8]),
) {
    match mode {
        AreaTick::Inactive => return,
        AreaTick::WithTemplates => templates(c, commit),
        AreaTick::EffectsOnly => {}
    }
    let mut r = Record::default();
    r.f32(elapsed);
    let mut units = 0u32;
    for p in 1..c.cbh_num_players() {
        let mut unit = c.civh_first_unit(p as i32);
        while unit != 0 {
            let u = c.aes_unit_complex(unit);
            if u != 0 && (c.aes_own_count(u) != 0 || c.aes_affecting_count(u) != 0) {
                units += 1;
                r.u32(c.aes_unit_id(u) as u32);
                r.i32(c.aeh_hit_points(u) as i64);
                r.u32(c.aec_cloakable(u) as u32 | (c.aec_cloaked(u) as u32) << 1);
                let n = c.aes_own_count(u);
                r.u32(n as u32);
                for i in 0..n {
                    let effect = c.aes_own_at(u, i);
                    own(world, c, &mut r, effect);
                }
                let n = c.aes_affecting_count(u);
                r.u32(n as u32);
                for i in 0..n {
                    let effect = c.aes_affecting_at(u, i);
                    reference(c, &mut r, effect);
                }
            }
            unit = c.aec_next_unit(unit);
        }
    }
    r.u32(units);
    let manager = c.aem_manager();
    let n = c.aem_effects_count(manager);
    r.u32(n as u32);
    for i in 0..n {
        let effect = c.aem_effects_at(manager, i);
        reference(c, &mut r, effect);
    }
    let bytes = super::area_effect_running::save_bytes(c);
    r.u32(bytes.len() as u32);
    r.0.extend_from_slice(&bytes);
    commit(tag(b"AEFX"), &r.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;

    #[test]
    fn off_it_records_nothing() {
        let mut fake = Fake::default();
        tick(crate::sim_world::cell(), &mut fake, 2000.0, AreaTick::Inactive, &mut |_, _: &[u8]| panic!("no record"));
        assert_eq!(fake.calls(), "");
    }

    #[test]
    fn templates_come_before_the_first_effect_frame() {
        let mut fake = Fake::default();
        fake.answer("aec_template_count", &[1]);
        let mut records = Vec::new();
        for mode in [AreaTick::WithTemplates, AreaTick::EffectsOnly] {
            tick(crate::sim_world::cell(), &mut fake, 1.0, mode, &mut |tag, p| records.push((tag, p.to_vec())));
        }
        assert_eq!(records.len(), 3);
        assert_eq!(records[0], (tag(b"AETP"), vec![0; 8]));
        assert_eq!(records[1].0, tag(b"AEFX"));
        assert_eq!(records[1], records[2]);
    }

    #[test]
    fn the_indexes_of_media() {
        let mut fake = Fake::default();
        fake.answer("aec_media_count", &[2, 2, 2, 2, 2, 2]);
        fake.answer("aec_media_at", &[10, 11, 10, 11]);
        assert_eq!(media_index(&mut fake, 0), -1);
        assert_eq!(media_index(&mut fake, 11), 1);
        assert_eq!(media_index(&mut fake, 12), -2);
    }

    #[test]
    fn an_empty_world_records_its_counts_and_the_save() {
        let mut fake = Fake::default();
        fake.answer("cbh_num_players", &[2, 0]).answer("civh_first_unit", &[0]);
        fake.answer("aem_manager", &[9, 9]);
        let mut records = Vec::new();
        tick(crate::sim_world::cell(), &mut fake, 2000.0, AreaTick::EffectsOnly, &mut |t, p: &[u8]| {
            records.push((t, p.to_vec()))
        });
        assert_eq!(
            fake.calls(),
            "cbh_num_players()\ncivh_first_unit(1)\naem_manager()\naem_effects_count(9)\n\
             cbh_num_players()\naem_manager()\naem_effects_count(9)"
        );
        let mut want = 2000.0f32.to_le_bytes().to_vec();
        want.extend_from_slice(&[0; 8]);
        want.extend_from_slice(&8u32.to_le_bytes());
        want.extend_from_slice(&[0; 8]);
        assert_eq!(records, [(tag(b"AEFX"), want)]);
    }

    #[test]
    fn a_unit_without_effects_is_skipped_and_a_reference_names_its_owner() {
        let mut fake = Fake::default();
        fake.answer("aeh_owner", &[30]).answer("aes_own_count", &[2, 2, 2]).answer("aes_own_at", &[40, 41]);
        let t = crate::screens::area_effect_store::fixture::template(
            &fake.areas,
            ee_sim::tech::area_effect::EeAreaEffectTemplateFields { mKind: 3, ..Default::default() },
        );
        fake.answer("aes_unit_id", &[77]).answer("ae_template", &[t.id as i64]);
        let mut r = Record::default();
        reference(&mut fake, &mut r, 41);
        assert_eq!(r.0, [77, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0]);
    }
}
