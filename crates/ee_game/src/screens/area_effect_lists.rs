//! Unit list operations re-resolve each handle after callbacks.

use crate::screens::game_cpp::AreaCpp;
use ee_sim::tech::area_effect::UnitEffectList;

/// The unit and list kind are resolved on each access. No address into a
/// unit survives a callback, even when a pass changes the unit arena.
#[derive(Clone, Copy)]
pub(crate) struct EffectList(pub usize, pub UnitEffectList);

impl std::fmt::Debug for EffectList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}({})", self.1, self.0)
    }
}

/// `Remove(kind)`: the first effect of the kind removed; whether there was one.
pub(crate) fn remove<C: AreaCpp + ?Sized>(c: &mut C, list: EffectList, kind: i64) -> bool {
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

/// Move and update each effect in list order.
pub(crate) fn move_and_update<C: AreaCpp + ?Sized>(c: &mut C, list: EffectList, x: f32, y: f32, value: f32) {
    let mut i = 0;
    while i < c.ael_count(list) {
        let effect = c.ael_at(list, i);
        c.ael_set_location(effect, x, y);
        c.ael_recount(effect, value);
        i += 1;
    }
}

pub(crate) fn tick<C: AreaCpp + ?Sized>(c: &mut C, list: EffectList, unit: usize, elapsed: f32) {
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
    #[test]
    fn remove_finds_the_kind() {
        let mut fake = Fake::default();
        fake.answer("ael_count", &[1]).answer("ael_at", &[40]).answer("aem_effect_kind", &[3]);
        assert!(remove(&mut fake, LIST, 3));
        assert!(!remove(&mut fake, LIST, 3));
    }

    #[test]
    fn the_walks_over_every_effect() {
        let mut fake = Fake::default();
        fake.answer("ael_count", &[1, 1, 1, 1, 1, 1]).answer("ael_at", &[40, 40, 40]);
        move_and_update(&mut fake, LIST, 2.0, 3.0, 4.5);
        tick(&mut fake, LIST, 9, 0.5);

        assert_eq!(fake.calls(), "ael_count(Affecting(1))\nael_at(Affecting(1), 0)\nael_set_location(40, 2.0, 3.0)\nael_recount(40, 4.5)\nael_count(Affecting(1))\nael_count(Affecting(1))\nael_at(Affecting(1), 0)\nael_tick(40, 9, 0.5)\nael_count(Affecting(1))");
    }
}
