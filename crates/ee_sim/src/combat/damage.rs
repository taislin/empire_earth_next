//! Applies direct and area hits, including target reactions, kill counts and hunting yields.
//! Combat records and effects are produced in the order of the original simulation.
//! Determinism (RUST_PLAN 2.1): the food share is `long x float` rounded by `lrintf` (ApplyHit) or the x86 ceiling
//! (the splash), as the original; the formulas are lib.rs's; no random draw.

use crate::combat::reads::Stored;
use crate::combat::walks::{area_victims, AreaHost, EeCombatAreaIn, EeCombatHandle};
use crate::combat::world::{EeCombatWorldHost, WorldHost};
use crate::combat::{
    ceil, damage, hit_factor, EeCombatDamageIn, EeCombatDamageOut, DAMAGE_DIRECT, DAMAGE_SPLASH, DAMAGE_TRAMPLE,
};
use ee_base::math::um::lrintf;

const TYPE_VOLCANO_PROJECTILE: u32 = 0x16f;
const CATEGORY_LAND: u32 = 5;
const CATEGORY_LAND_CITIZEN: u32 = 6;
const RESOURCE_FOOD: u32 = 2;

/// One hit's damage arguments (`ComputeDamage`'s after the units).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCombatDamageCall {
    /// `DAMAGE_DIRECT`, `DAMAGE_SPLASH` or `DAMAGE_TRAMPLE`
    pub form: i32,
    pub attack: f32,
    /// the attack's ammunition kind (the to-hit table's column) and weapon (the armour's index)
    pub ammo: i32,
    pub weapon: i32,
    /// splash on the own player's units
    pub friendly_factor: f32,
    /// out: the damage when the call answers true
    pub amount: i32,
}

/// `EEUnitClass::ComputeDamage(form, unit, target, ...)`: the record (the C++'s tables, stats and rules; the players,
/// the herd from the store; the elevation and the fanatic only for a damaging hit, as the original read them), the
/// formula; the damage when the hit does any.
pub fn compute_damage<H: WorldHost>(
    h: &mut H,
    unit: EeCombatHandle,
    target: EeCombatHandle,
    call: &EeCombatDamageCall,
) -> Option<i32> {
    let mut i = EeCombatDamageIn { form: call.form, attack: call.attack, ..Default::default() };
    let want_factors = i.form != DAMAGE_DIRECT || i.attack > 0.0;
    h.damage_inputs(unit, target, want_factors.then_some((call.ammo, call.weapon)), &mut i);
    i.armor = h.armor(target, call.weapon);
    i.elevation = 1.0;
    let (player, other) = (h.unit_player(unit), h.unit_player(target));
    i.same_player = i32::from(other == player);
    // `inUnit->mPlayer->mEnemies[inTarget->mPlayer->GetPlayerID()] == 0`
    let id = h.player_id(other);
    i.allied = i32::from(!h.is_enemy(player, id));
    i.herd = i32::from(h.has_herd(unit));
    i.friendly_factor = call.friendly_factor;
    if call.form != DAMAGE_TRAMPLE && hit_factor(&i) > 0.0 {
        let complex = h.complex_unit(target);
        i.elevation = h.elevation_factor(unit, complex);
        let owner = h.unit_owner(unit);
        let fanatic = if owner != 0 { owner } else { unit };
        // `IsCloaked()`: `mCloaked > 0` (an unsigned long)
        i.fanatic = i32::from(call.form == DAMAGE_DIRECT && h.cloak_timer(fanatic) != 0);
    }
    let out: EeCombatDamageOut = damage(&i);
    h.capture_damage(unit, target, &i, &out);
    (out.hit != 0).then_some(out.amount)
}

/// The weapon and splash properties sampled before applying a hit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HitClass {
    attack: f32,
    radius: f32,
    ammo: i32,
    weapon: i32,
    category: u32,
    friendly_factor: f32,
    splash_category: u32,
    dead_food_share: f32,
    shot_effect: bool,
}

/// The special weapon changes direct damage only. Splash remains the launcher's.
fn hit_sources(class: u64, launcher: u64, special: Option<u64>) -> (u64, u64) {
    let splash = if launcher == 0 { class } else { launcher };
    (special.unwrap_or(splash), splash)
}

#[cfg(not(test))]
pub(super) fn hit_class(owner: Option<&dyn crate::world::game_hooks::GameWorld>, class: u64, unit: u64) -> HitClass {
    use crate::world::view::{ClassView, UnitView};
    let dead_food_share = crate::tech::civ::rules().combat.dead_food_share;
    crate::combat::world_views::inspect_or_global(owner, |w| {
        let source = UnitView::from_world_handle(w, unit);
        let launcher = source
            .as_ref()
            .and_then(|u| u.launcher_class_id())
            .and_then(|id| w.unit_classes().handle_at(id.index()))
            .unwrap_or(0);
        let special = source.as_ref().is_some_and(|u| {
            u.class_in(w).is_some_and(|c| c.category() == 0x1f) && u.complex_fields().mIsSpecialAttack
        });
        let (hit, splash) = hit_sources(class, launcher, special.then(|| w.unit_classes().handle_at(777).unwrap_or(0)));
        let mut result = HitClass {
            dead_food_share,
            shot_effect: w.unit_classes().by_handle(class).is_some_and(|c| !c.links.mShotEffect.is_null()),
            ..Default::default()
        };
        if let Some(s) = ClassView::from_world_handle(w, splash) {
            result.friendly_factor = s.unit_class().fields.mFriendlyDamageFactor;
            result.splash_category = s.category() as u32;
        }
        if let Some(k) = ClassView::from_world_handle(w, hit) {
            let fields = &k.unit_class().fields;
            let upgrade = source
                .as_ref()
                .and_then(|u| u.player_in(w))
                .and_then(|p| p.player().objects.upgrades.get(fields.mUnitType as usize).copied())
                .unwrap_or(0);
            (result.attack, result.radius) = if upgrade == 0 {
                (fields.mAttack as f32, fields.mAreaEffect)
            } else {
                w.upgrade(upgrade).map_or((0., 0.), |s| (s.fields.mAttack, s.fields.mAreaEffect))
            };
            result.ammo = fields.mAmmoType;
            result.weapon = fields.mWeapon;
            result.category = k.category() as u32;
        }
        result
    })
}

/// The volcano projectile's hit only plays the victim's effect 3 (when it has one).
fn volcano_effect<H: WorldHost>(h: &mut H, unit: EeCombatHandle, victim: EeCombatHandle) -> bool {
    h.unit_type(unit) == TYPE_VOLCANO_PROJECTILE && victim != 0 && h.volcano_effect(victim)
}

/// A hunted animal just killed keeps `share` of its food (`round` the rounding): not after a citizen's attack, only
/// a land unit with food that had hit points before and has none now.
fn hunted_food<H: WorldHost>(
    h: &mut H,
    category: u32,
    victim: EeCombatHandle,
    before: i32,
    share: f32,
    round: fn(f32) -> i32,
) {
    if category == CATEGORY_LAND_CITIZEN
        || victim == 0
        || before == 0
        || h.hit_points(victim) != 0
        || h.category(victim) != CATEGORY_LAND
        || h.resource_type(victim) != RESOURCE_FOOD
    {
        return;
    }
    let amount = h.resource_amount(victim);
    let remaining = round(amount as f32 * share);
    if amount != remaining {
        h.set_food(victim, remaining);
    }
}

/// `ApplyAreaDamage`'s world: the walk's reads and each victim's hit.
struct AreaWorld<'a, H: WorldHost> {
    h: &'a mut H,
    unit: EeCombatHandle,
    class: HitClass,
    victims: Vec<u64>,
}

impl<H: WorldHost> AreaHost for AreaWorld<'_, H> {
    fn tile_units(&mut self, x: i32, y: i32) -> Vec<EeCombatHandle> {
        self.h.tile_units(x, y)
    }
    fn complex_unit(&mut self, unit: EeCombatHandle) -> EeCombatHandle {
        self.h.occupant_complex(unit)
    }
    fn distance_squared(&mut self, unit: EeCombatHandle) -> f32 {
        self.h.distance_squared(unit)
    }
    fn targetable(&mut self, unit: EeCombatHandle) -> bool {
        self.h.class_targetable(unit, true)
    }
    fn same_player(&mut self, unit: EeCombatHandle) -> bool {
        self.h.unit_player(unit) == self.h.unit_player(self.unit)
    }
    /// One victim: the volcano's effect only, else the splash damage, the kill count and a hunted animal's food.
    fn hit(&mut self, victim: EeCombatHandle) {
        self.victims.push(victim);
        let (h, unit, c) = (&mut *self.h, self.unit, self.class);
        if volcano_effect(h, unit, victim) {
            return;
        }
        let call = EeCombatDamageCall {
            form: DAMAGE_SPLASH,
            attack: c.attack,
            ammo: c.ammo,
            weapon: c.weapon,
            friendly_factor: c.friendly_factor,
            amount: 0,
        };
        let Some(amount) = compute_damage(h, unit, victim, &call) else { return };
        let before = h.hit_points(victim);
        h.take_hit(victim, unit, amount);
        if h.hit_points(victim) <= 0 {
            h.gain_experience(unit);
        }
        hunted_food(h, c.splash_category, victim, before, c.dead_food_share, ceil);
    }
}

/// `EEUnitClass::ApplyAreaDamage(unit, radius, ...)`: every victim of the walk (walks.rs `area_victims`) around the
/// unit's tile takes its splash hit; `target` (its complex unit) counts as hit already.
fn area_damage<H: WorldHost>(h: &mut H, unit: EeCombatHandle, class: HitClass, target: EeCombatHandle) {
    let (x, y) = (h.tile_x(unit), h.tile_y(unit));
    let complex = if target != 0 { h.complex_unit(target) } else { 0 };
    let input = EeCombatAreaIn {
        tile_x: x,
        tile_y: y,
        radius: class.radius,
        friendly_factor: class.friendly_factor,
        target: complex,
    };
    let mut world = AreaWorld { h: &mut *h, unit, class, victims: Vec::new() };
    area_victims(&input, &mut world);
    let victims = world.victims;
    h.capture_area(unit, target, &victims, [x, y], class.radius, class.friendly_factor > 0.0);
}

/// `EEUnitClass::ApplyHit(unit, target)` (the class: the host's): the volcano projectile only plays the target's
/// effect; else the splash (an area effect), then the direct damage, the target's reaction (`UnitDamaged`, unless
/// the class has a shot effect), the kill count and a hunted animal's food.
pub fn apply_hit<H: WorldHost>(h: &mut H, unit: EeCombatHandle, target: EeCombatHandle) {
    hit(h, unit, target);
    h.capture_hit(unit, target);
}

fn hit<H: WorldHost>(h: &mut H, unit: EeCombatHandle, target: EeCombatHandle) {
    let complex = if target != 0 { h.complex_unit(target) } else { 0 };
    if volcano_effect(h, unit, complex) {
        return;
    }
    let class = h.hit_class(unit);
    if class.radius != 0.0 {
        area_damage(h, unit, class, target);
    }
    if target == 0 {
        return;
    }
    let before = h.hit_points(target);
    let call = EeCombatDamageCall {
        form: DAMAGE_DIRECT,
        attack: class.attack,
        ammo: class.ammo,
        weapon: class.weapon,
        friendly_factor: 0.0,
        amount: 0,
    };
    let Some(amount) = compute_damage(h, unit, target, &call) else { return };
    h.take_hit(target, unit, amount);
    if complex != 0 && !class.shot_effect {
        h.notify_damage(target, unit, amount);
    }
    if h.hit_points(target) <= 0 {
        h.gain_experience(unit);
    }
    if amount > 0 {
        hunted_food(h, class.category, complex, before, class.dead_food_share, lrintf);
    }
}

// ---- the C ABI

/// `ComputeDamage` of `unit` on `target` over `host` (the trample's): true with `call.amount` set when it does damage.
pub fn ee_combat_compute_damage(
    call: &mut EeCombatDamageCall,
    unit: u64,
    target: u64,
    host: &EeCombatWorldHost,
) -> bool {
    let mut world = *host;
    match compute_damage(&mut Stored::new(&mut world), unit, target, call) {
        Some(amount) => {
            call.amount = amount;
            true
        }
        None => false,
    }
}

#[cfg(test)]
#[path = "damage_tests.rs"]
mod tests;
