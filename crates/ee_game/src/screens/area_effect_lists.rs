//! `EEAreaEffectTemplate.cpp`'s logic in Rust over one-statement shims (UI lane round 11): the template's media
//! load and unload, and a unit's area-effect list members (`EEUnitAreaEffectList`: the strongest of a group kept,
//! the modifiers, the removal by kind, the recount marks, the move, the tick), in the original's order; the lists
//! are walked by index with the count asked afresh each step (the original's `!= end()`).

use crate::screens::game_cpp::Cpp;
use ee_sim::ids::AreaEffectHandle;
use ee_sim::tech::area_effect::{same_group, EeAreaEffectList, UnitEffectList};

/// The unit and list kind are resolved on each access. No address into a
/// unit survives a callback, even when a pass changes the unit arena.
#[derive(Clone, Copy)]
pub(crate) struct EffectList(pub usize, pub UnitEffectList);

impl std::fmt::Debug for EffectList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}({})", self.1, self.0)
    }
}

/// The template's graphic effects' and sound media's load.
pub(crate) fn template_load<C: Cpp + ?Sized>(c: &mut C, t: usize, on_demand: bool) {
    let effect = c.ael_t_effect(t);
    if effect != 0 {
        c.ael_effect_load(effect, on_demand);
    }
    let effect = c.ael_t_effect18(t);
    if effect != 0 {
        c.ael_effect_load(effect, on_demand);
    }
    let media = c.ael_t_media(t);
    if media != 0 {
        c.ael_media_load(media);
    }
}

/// The template's graphic effects' and sound media's unload.
pub(crate) fn template_unload<C: Cpp + ?Sized>(c: &mut C, t: usize) {
    let media = template_media_of(c, t);
    media_unload(c, media);
}

/// The template's two graphic effects and its sound media (0 for none).
pub(crate) fn template_media_of<C: Cpp + ?Sized>(c: &mut C, t: usize) -> [usize; 3] {
    [c.ael_t_effect(t), c.ael_t_effect18(t), c.ael_t_media(t)]
}

/// Those media unloaded (the graphic effects, then the sound).
pub(crate) fn media_unload<C: Cpp + ?Sized>(c: &mut C, [effect, effect18, media]: [usize; 3]) {
    if effect != 0 {
        c.ael_effect_unload(effect);
    }
    if effect18 != 0 {
        c.ael_effect_unload(effect18);
    }
    if media != 0 {
        c.ael_media_unload(media);
    }
}

/// Pick the first effect of the group unless a strictly stronger one
/// arrives. Replacements go to the end, preserving retail application order.
fn add_area_effect<C: Cpp + ?Sized>(c: &mut C, kept: &mut EeAreaEffectList, effect: AreaEffectHandle) {
    let kind = c.aem_effect_kind(effect.raw()) as i32;
    if let Some(at) = kept.items.iter().position(|e| same_group(kind, c.aem_effect_kind(e.raw()) as i32)) {
        let strength = c.ael_strength(effect.raw()) as u32;
        if strength <= c.ael_strength(kept.items[at].raw()) as u32 {
            return;
        }
        kept.items.remove(at);
    }
    kept.items.push(effect);
}

/// The original list holds every reference during selection. The host
/// retains the survivors before releasing the old list.
pub(crate) fn keep_strongest<C: Cpp + ?Sized>(c: &mut C, list: EffectList) {
    let mut kept = EeAreaEffectList::default();
    let mut i = 0;
    while i < c.ael_count(list) {
        let effect = AreaEffectHandle::from_raw(c.ael_at(list, i)).expect("live effect");
        add_area_effect(c, &mut kept, effect);
        i += 1;
    }
    c.ael_replace(list, kept);
}

/// Each effect reads the original value. Only a matching effect replaces the result.
/// Both host callers start the result at the input and keep it in a separate slot.
pub(crate) fn apply_modifiers<C: Cpp + ?Sized>(c: &mut C, list: EffectList, kind: i32, value: i32, unit: usize) -> i32 {
    let mut out = value;
    let mut i = 0;
    while i < c.ael_count(list) {
        let effect = c.ael_at(list, i);
        if c.ael_modify(effect, kind, value, &mut out) {
            c.ael_show_on(effect, unit);
        }
        i += 1;
    }
    out
}

/// `Remove(kind)`: the first effect of the kind removed; whether there was one.
pub(crate) fn remove<C: Cpp + ?Sized>(c: &mut C, list: EffectList, kind: i64) -> bool {
    let mut i = 0;
    while i < c.ael_count(list) {
        let effect = c.ael_at(list, i);
        if c.aem_effect_kind(effect) == kind {
            c.ael_remove(list, effect);
            return true;
        }
        i += 1;
    }
    false
}

/// `MarkDirty`, `MoveAndUpdate(x, y, value)` and `Tick(unit, elapsed)` over every effect.
pub(crate) fn mark_dirty<C: Cpp + ?Sized>(c: &mut C, list: EffectList) {
    let mut i = 0;
    while i < c.ael_count(list) {
        let effect = c.ael_at(list, i);
        c.ael_mark_dirty(effect);
        i += 1;
    }
}

pub(crate) fn move_and_update<C: Cpp + ?Sized>(c: &mut C, list: EffectList, x: f32, y: f32, value: f32) {
    let mut i = 0;
    while i < c.ael_count(list) {
        let effect = c.ael_at(list, i);
        c.ael_set_location(effect, x, y);
        c.ael_recount(effect, value);
        i += 1;
    }
}

pub(crate) fn tick<C: Cpp + ?Sized>(c: &mut C, list: EffectList, unit: usize, elapsed: f32) {
    let mut i = 0;
    while i < c.ael_count(list) {
        let effect = c.ael_at(list, i);
        c.ael_tick(effect, unit, elapsed);
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::game_cpp::Fake;
    const LIST: EffectList = EffectList(1, UnitEffectList::Affecting);
    use ee_sim::tech::area_effect::{
        EE_AREA_EFFECT_HEALING, EE_AREA_EFFECT_MORALE, EE_AREA_EFFECT_MORALE_FROM_BUILDINGS,
    };

    fn effect(id: usize) -> AreaEffectHandle {
        AreaEffectHandle::from_raw(id).unwrap()
    }

    #[test]
    fn a_weaker_effect_is_removed_and_the_winner_appended_after_other_groups() {
        let mut fake = Fake::default();
        fake.answer("aem_effect_kind", &[EE_AREA_EFFECT_MORALE as i64, EE_AREA_EFFECT_MORALE_FROM_BUILDINGS as i64]);
        fake.answer("ael_strength", &[5, 3]);
        let mut kept = EeAreaEffectList { items: vec![effect(40), effect(41)] };
        add_area_effect(&mut fake, &mut kept, effect(50));
        assert_eq!(kept.items, [effect(41), effect(50)]);
    }

    #[test]
    fn ties_keep_the_first_and_strength_is_unsigned() {
        for (strength, winner) in [(3, 40), (2, 40), (-1, 50)] {
            let mut fake = Fake::default();
            fake.answer("aem_effect_kind", &[EE_AREA_EFFECT_HEALING as i64; 2]);
            fake.answer("ael_strength", &[strength, 3]);
            let mut kept = EeAreaEffectList { items: vec![effect(40)] };
            add_area_effect(&mut fake, &mut kept, effect(50));
            assert_eq!(kept.items, [effect(winner)]);
        }
    }

    #[test]
    fn modifiers_read_the_original_input_and_keep_the_last_matching_result() {
        let mut fake = Fake::default();
        assert_eq!(apply_modifiers(&mut fake, LIST, 1, -7, 9), -7);
        fake.answer("ael_count", &[3; 4]).answer("ael_at", &[40, 41, 42]).answer("ael_modify", &[1, 1, 0]);
        fake.out("ael_modify", 8).out("ael_modify", 0);
        assert_eq!(apply_modifiers(&mut fake, LIST, 3, -7, 9), 0);
        let calls = fake.calls();
        assert!(calls.contains("ael_modify(41, 3, -7, 8)"));
        assert!(calls.contains("ael_modify(42, 3, -7, 0)"));
        assert!(!calls.contains("ael_show_on(42, 9)"));
    }

    #[test]
    fn the_modifiers_show_where_they_applied_and_remove_finds_the_kind() {
        let mut fake = Fake::default();
        fake.answer("ael_count", &[2, 2, 2]).answer("ael_at", &[40, 41]).answer("ael_modify", &[0, 1]);
        fake.out("ael_modify", 100).out("ael_modify", 200);
        assert_eq!(apply_modifiers(&mut fake, LIST, 2, 100, 9), 200);
        assert!(fake.calls().ends_with("ael_modify(41, 2, 100, 100)\nael_show_on(41, 9)\nael_count(Affecting(1))"));
        let mut fake = Fake::default();
        fake.answer("ael_count", &[1]).answer("ael_at", &[40]).answer("aem_effect_kind", &[3]);
        assert!(remove(&mut fake, LIST, 3));
        assert!(!remove(&mut fake, LIST, 3));
    }

    #[test]
    fn the_template_media_skip_the_missing() {
        let mut fake = Fake::default();
        fake.answer("ael_t_effect18", &[7]);
        template_load(&mut fake, 1, true);
        assert_eq!(fake.calls(), "ael_t_effect(1)\nael_t_effect18(1)\nael_effect_load(7, true)\nael_t_media(1)");
    }

    #[test]
    fn keep_strongest_delivers_only_surviving_handles() {
        let mut fake = Fake::default();
        fake.answer("ael_count", &[2, 2, 2]).answer("ael_at", &[40, 50]);
        fake.answer("aem_effect_kind", &[EE_AREA_EFFECT_HEALING as i64; 3]);
        fake.answer("ael_strength", &[9, 5]);
        keep_strongest(&mut fake, LIST);
        let kept = EeAreaEffectList { items: vec![effect(50)] };
        assert!(fake.calls().ends_with(&format!("ael_replace({LIST:?}, {kept:?})")));
    }

    #[test]
    fn the_walks_over_every_effect() {
        let mut fake = Fake::default();
        fake.answer("ael_count", &[1, 1, 1, 1, 1, 1]).answer("ael_at", &[40, 40, 40]);
        mark_dirty(&mut fake, LIST);
        move_and_update(&mut fake, LIST, 2.0, 3.0, 4.5);
        tick(&mut fake, LIST, 9, 0.5);
        template_unload(&mut fake, 2);
        assert_eq!(fake.calls(), "ael_count(Affecting(1))\nael_at(Affecting(1), 0)\nael_mark_dirty(40)\nael_count(Affecting(1))\nael_count(Affecting(1))\nael_at(Affecting(1), 0)\nael_set_location(40, 2.0, 3.0)\nael_recount(40, 4.5)\nael_count(Affecting(1))\nael_count(Affecting(1))\nael_at(Affecting(1), 0)\nael_tick(40, 9, 0.5)\nael_count(Affecting(1))\nael_t_effect(2)\nael_t_effect18(2)\nael_t_media(2)");
    }
}
