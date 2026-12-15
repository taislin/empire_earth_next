//! Stable ownership for area effects and templates. The simulation keeps each object's
//! address in lists and save records. Only the two tables below allocate these addresses.
//! The links inside a record are typed handles, never followed by the store.

use crate::world::heads::{AreaEffectHead, AreaEffectTemplateHead};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[cfg(test)]
use crate::ids::AreaMediaHandle;
use crate::ids::{AreaEffectHandle, AreaGraphicHandle, AreaOwnerHandle, AreaTemplateHandle};
use crate::tech::area_effect::{
    self as ae, EeAreaEffectFields, EeAreaEffectManagerFields, EeAreaEffectTemplateFields, UnitEffectList,
};
use crate::units::rec;

/// A modifier walk pauses for each graphic. On resume the caller resolves
/// the same unit and borrows its current affecting list, not a saved copy.
#[derive(Clone, Copy)]
pub(crate) struct ModifierPass {
    index: usize,
    kind: i32,
    original: i32,
    pub(crate) value: i32,
}

pub(crate) struct ModifierGraphic {
    effects: crate::world::effects::Provider,
    graphic: AreaGraphicHandle,
    unit: u64,
}

impl ModifierGraphic {
    pub(crate) fn show(self) {
        use crate::world::effects::{EffectPlace, EffectRequest};
        self.effects.create(&EffectRequest {
            graphic_effect: self.graphic.raw() as u64,
            place: EffectPlace::Unit { unit: self.unit, keeps_unit: false, tag_point: 0, goal_index: 0 },
        });
    }
}

impl ModifierPass {
    pub(crate) fn damage(hit: i32) -> Self {
        Self { index: 0, kind: ae::EE_AREA_EFFECT_MODIFY_DAMAGE, original: hit, value: hit }
    }

    pub(crate) fn cloak() -> Self {
        Self { index: 0, kind: ae::EE_AREA_EFFECT_MODIFY_CLOAK, original: 0, value: 0 }
    }

    pub(crate) fn advance(&mut self, world: &crate::World, unit: &crate::world::Unit) -> Option<ModifierGraphic> {
        let records = &world.shared.areas;
        for &effect in unit.complex.mAffectingAreaEffects.items.iter().skip(self.index) {
            self.index += 1;
            let e = records.fields(effect.raw());
            let (template, graphic) = records
                .templates
                .read(e.mTemplate.expect("live template").raw(), |t| (t.fields, t.links.mGraphicEffect));
            let mut source = ModifierOwner { world, owner: e.mUnit };
            if let Some(modified) = ae::modify(&mut source, &e, &template, self.kind, self.original) {
                self.value = modified;
                if let Some(graphic) = graphic {
                    return Some(ModifierGraphic { effects: world.shared.effects, graphic, unit: unit.as_handle() });
                }
            }
        }
        None
    }

    pub(crate) fn has_cloak(&self, world: &crate::World, unit: &crate::world::Unit) -> bool {
        self.index != 0
            || unit
                .complex
                .mAffectingAreaEffects
                .items
                .iter()
                .any(|&effect| world.shared.areas.affecting_template(effect).0 == ae::EE_AREA_EFFECT_CLOAKING)
    }
}

struct ModifierOwner<'a> {
    world: &'a crate::World,
    owner: Option<AreaOwnerHandle>,
}
impl ae::AreaEffectHost for ModifierOwner<'_> {
    fn call(&mut self, call: &ae::EeAreaEffectCall) -> ae::EeAreaEffectReply {
        let mut reply = ae::EeAreaEffectReply::default();
        let Some(unit) = self.owner.and_then(|owner| rec::unit_in(self.world, owner.raw() as u64)) else {
            return reply;
        };
        match call.op {
            ae::EeAreaEffectOp::OwnerHitPoints => reply.value = unit.unit.mHitPoints,
            ae::EeAreaEffectOp::OwnerLeadership => {
                reply.x =
                    unit.unit.mStats.and_then(|s| self.world.upgrade(s.raw_u64())).map_or(0., |s| s.fields.mLeadership)
            }
            _ => unreachable!("unexpected damage or cloak owner query"),
        }
        reply
    }
}

pub struct AreaRecords {
    pub(crate) graphics: std::sync::Arc<crate::geom::graphic_store::GraphicLibrary>,
    pub(crate) graphic_effects: std::sync::Arc<crate::world::graphic_effects::GraphicEffects>,
    pub(crate) sounds: std::sync::Arc<crate::units::audio::Sounds>,
    pub effects: Store<AreaEffectHead>,
    pub templates: Store<AreaEffectTemplateHead>,
    pub manager: Mutex<EeAreaEffectManagerFields>,
}

impl Default for AreaRecords {
    fn default() -> Self {
        Self {
            graphics: Default::default(),
            graphic_effects: Default::default(),
            sounds: Default::default(),
            effects: Store::new(|e| &mut e.count.mReferenceCount),
            templates: Store::new(|t| &mut t.count.mReferenceCount),
            manager: Default::default(),
        }
    }
}
impl std::fmt::Debug for AreaRecords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AreaRecords").finish_non_exhaustive()
    }
}

/// Each allocation stays at one address until its final owner releases it.
/// No reference escapes the operation holding the table lock.
pub struct Store<T> {
    objects: Mutex<BTreeMap<usize, Box<T>>>,
    count: fn(&mut T) -> &mut u32,
}

impl<T> Store<T> {
    const fn new(count: fn(&mut T) -> &mut u32) -> Self {
        Self { objects: Mutex::new(BTreeMap::new()), count }
    }

    pub fn insert(&self, object: T) -> usize {
        let object = Box::new(object);
        let id = core::ptr::from_ref(&*object).expose_provenance();
        let previous = self.objects.lock().unwrap().insert(id, object);
        assert!(previous.is_none());
        id
    }

    /// Only copy values in this scope. Host calls must run after the guard drops.
    pub fn read<R>(&self, id: usize, read: impl FnOnce(&T) -> R) -> R {
        let objects = self.objects.lock().unwrap();
        read(objects.get(&id).expect("live area record"))
    }

    /// Do not call a host or enter either table during an update.
    pub fn update<R>(&self, id: usize, update: impl FnOnce(&mut T) -> R) -> R {
        let mut objects = self.objects.lock().unwrap();
        update(objects.get_mut(&id).expect("live area record"))
    }

    pub fn retain(&self, id: usize) {
        self.update(id, |record| {
            let count = (self.count)(record);
            assert_ne!(*count, 0, "retaining a destroyed area record");
            *count = count.checked_add(1).expect("area reference overflow");
        });
    }

    pub fn release(&self, id: usize, destroy: impl FnOnce()) {
        let last = self.update(id, |record| {
            let count = (self.count)(record);
            *count = count.checked_sub(1).expect("area reference underflow");
            *count == 0
        });
        if last {
            // Destructors need to read the dying record and release related records.
            // Keep it registered until they finish and hold no table lock during calls.
            destroy();
            let record = self.objects.lock().unwrap().remove(&id).expect("last area reference");
            drop(record);
        }
    }
}

/// Reverse the player test only for immunity searches.
#[derive(Clone, Copy)]
pub enum Search {
    Effect(i32),
    Immunity(i32),
}

/// Owned search inputs in manager order. Continent tests can inspect the map
/// and record CNTQ, so they run only after the arena borrow ends.
#[derive(Default)]
pub struct AreaSearch(Vec<Candidate>);

struct Candidate {
    handle: AreaEffectHandle,
    template: EeAreaEffectTemplateFields,
    location: ee_base::math::types::Ge2DPoint,
    scale: f32,
}

impl Candidate {
    fn contains(&self, at: ee_base::math::types::Ge2DPoint) -> bool {
        ae::is_within(&mut Owner(None), &self.template, at, self.location, self.scale, false)
    }
}

impl AreaSearch {
    pub fn find(&self, at: ee_base::math::types::Ge2DPoint) -> Option<AreaEffectHandle> {
        self.0.iter().find(|candidate| candidate.contains(at)).map(|candidate| candidate.handle)
    }
}

pub(crate) struct SpawnCloak {
    at: ee_base::math::types::Ge2DPoint,
    checks: Vec<(Candidate, Option<CoverageCheck>)>,
}

impl SpawnCloak {
    pub(crate) fn covered(self) -> bool {
        // Stop at the first area in range even if its owner cannot cloak this unit.
        self.checks
            .into_iter()
            .find(|(area, _)| area.contains(self.at))
            .and_then(|(_, check)| check)
            .is_some_and(CoverageCheck::covers)
    }
}

struct Relations<'a>(&'a crate::World);

impl ae::AreaEffectHost for Relations<'_> {
    fn call(&mut self, call: &ae::EeAreaEffectCall) -> ae::EeAreaEffectReply {
        debug_assert_eq!(call.op, ae::EeAreaEffectOp::Relation);
        ae::EeAreaEffectReply { value: relation_in(self.0, call.a, call.b), ..Default::default() }
    }
}

fn relation_in(world: &crate::World, player: i32, other: i32) -> i32 {
    let view = crate::world::WorldView::from_world(world);
    let at = |i: i32| view.as_ref().and_then(|v| v.player(i as usize));
    let p = at(player);
    let q = at(other);
    let a = p.map_or(0, |v| v.handle());
    let b = q.map_or(0, |v| v.handle());
    let mut bits = if a == b { ae::EE_AREA_EFFECT_SAME | ae::EE_AREA_EFFECT_ALLIED } else { 0 };
    if a != b && world.player_by_handle(a).zip(world.player_by_handle(b)).is_some_and(|(p, q)| p.is_allied_with(q)) {
        bits |= ae::EE_AREA_EFFECT_ALLIED;
    }
    if p.zip(q).is_some_and(|(p, q)| p.enemy(q.id() as usize) != 0) {
        bits |= ae::EE_AREA_EFFECT_AT_WAR;
    }
    bits
}

/// Only immutable owner queries used by area effect calculations. All effect and
/// template fields have been copied before entering the unit arena.
struct Owner(Option<crate::ids::AreaOwnerHandle>);

fn owner_scale(world: &crate::World, source: Option<AreaOwnerHandle>) -> Option<f32> {
    source.map(|owner| {
        rec::unit_in(world, owner.raw() as u64)
            .and_then(|u| u.unit.mStats)
            .and_then(|s| world.upgrade(s.raw_u64()))
            .map_or(0., |s| s.fields.mAreaEffectScale)
    })
}

impl ae::AreaEffectHost for Owner {
    fn call(&mut self, call: &ae::EeAreaEffectCall) -> ae::EeAreaEffectReply {
        use ae::EeAreaEffectOp::*;
        let mut r = ae::EeAreaEffectReply::default();
        if call.op == Continent {
            const NON_SPACE: i32 = 4;
            r.value = i32::from(crate::astar::world_view::registered().region_id(call.a, call.b, NON_SPACE));
            return r;
        }
        let Some(owner) = self.0 else { return r };
        let handle = owner.raw() as u64;
        r.ok = matches!(call.op, OwnerScale);
        rec::with_unit_and_class(handle, |world, unit, class| {
            let stats = || world.upgrade(unit.unit.mStats?.raw_u64());
            match call.op {
                OwnerScale => r.x = stats().map_or(0., |s| s.fields.mAreaEffectScale),
                OwnerHitPoints => r.value = unit.unit.mHitPoints,
                OwnerLeadership => r.x = stats().map_or(0., |s| s.fields.mLeadership),
                OwnerGarrisonBonus => r.x = class.map_or(0., |c| c.fields.mGarrisonBonus),
                _ => unreachable!("not an area owner query"),
            }
        });
        r
    }
}

/// The global pass needs only the unit arena. A local continent query can
/// record a CNTQ event, so its caller must first release the World borrow.
pub struct CoverageCheck {
    target: Coverage,
    effect: EeAreaEffectFields,
    template: EeAreaEffectTemplateFields,
    player: i32,
    other: i32,
    point: ee_base::math::types::Ge2DPoint,
}
impl CoverageCheck {
    pub fn covers(mut self) -> bool {
        ae::covers(&mut self.target, &self.effect, &self.template, self.player, self.other, self.point)
    }
    pub(crate) fn covers_global(self) -> bool {
        assert!(self.template.mRadius <= 0.);
        self.covers()
    }
}

struct Coverage {
    relation: i32,
    scale: Option<f32>,
    in_set: bool,
    built: bool,
    repairable: bool,
    position: [f32; 3],
    planet: Option<i32>,
    tech_kind4: bool,
}

impl ae::AreaEffectHost for Coverage {
    fn call(&mut self, call: &ae::EeAreaEffectCall) -> ae::EeAreaEffectReply {
        use ae::EeAreaEffectOp::*;
        let mut r = ae::EeAreaEffectReply::default();
        match call.op {
            TargetInSet => r.ok = self.in_set,
            TargetBuilt => r.ok = self.built,
            TargetRepairable => r.ok = self.repairable,
            TargetPosition => {
                r.x = self.position[0];
                r.y = self.position[1];
            }
            TargetCarrierPlanet => {
                r.ok = self.planet.is_some();
                r.value = self.planet.unwrap_or_default();
            }
            TargetTechKind4 => r.ok = self.tech_kind4,
            Relation => r.value = self.relation,
            OwnerScale => {
                r.ok = self.scale.is_some();
                r.x = self.scale.unwrap_or_default();
            }
            Continent => return Owner(None).call(call),
            _ => unreachable!("not a coverage query"),
        }
        r
    }
}

/// Releasing a template's reference is distinct from unloading its media.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AreaMedia {
    Effect(AreaGraphicHandle, bool),
    Object(crate::ids::AreaMediaHandle, bool),
    ReleaseEffect(AreaGraphicHandle),
}

#[cfg(not(test))]
impl AreaMedia {
    fn apply(self, records: &AreaRecords) {
        match self {
            Self::Effect(effect, load) => records.graphic_effects.load(&records.graphics, effect.raw(), load, false),
            Self::Object(object, load) => {
                crate::units::upgrade_media::load_object(
                    &records.graphics,
                    &records.graphic_effects,
                    &records.sounds,
                    object.raw(),
                    load,
                );
            }
            Self::ReleaseEffect(effect) => records.graphic_effects.release(effect.raw()),
        }
    }
}

fn media(links: ae::EeAreaEffectTemplateLinks, load: bool, mut emit: impl FnMut(AreaMedia)) {
    for graphic in [links.mGraphicEffect, links.mGraphicEffect18].into_iter().flatten() {
        emit(AreaMedia::Effect(graphic, load));
    }
    if let Some(m) = links.mMedia {
        emit(AreaMedia::Object(m, load));
    }
}

impl AreaRecords {
    /// Populate both effect links before the game resolves the optional sound.
    /// Only positive database indices replace an existing slot.
    pub fn init_template_effects(&self, id: AreaTemplateHandle, data: &ae::EeAreaEffectData) {
        self.templates.update(id.raw(), |t| ae::template_init(&mut t.fields, data));
        for (secondary, index) in [(false, data.mGraphicEffect), (true, data.mGraphicEffect18)] {
            if index <= 0 {
                continue;
            }
            let effect = AreaGraphicHandle::from_raw(self.graphic_effects.get(index as u32));
            self.templates.update(id.raw(), |t| {
                if secondary {
                    t.links.mGraphicEffect18 = effect;
                } else {
                    t.links.mGraphicEffect = effect;
                }
            });
            if let Some(effect) = effect {
                self.graphic_effects.retain(effect.raw());
            }
        }
    }

    /// Capture the links against the effect table that owns this template,
    /// without keeping either lock while the caller writes output.
    pub fn capture_template(&self, id: AreaTemplateHandle) -> (EeAreaEffectTemplateFields, [i32; 2], usize) {
        let (fields, links) = self.templates.read(id.raw(), |t| (t.fields, t.links));
        let indices = [links.mGraphicEffect, links.mGraphicEffect18]
            .map(|effect| effect.map_or(-1, |e| self.graphic_effects.index_of(e.raw()) as i32));
        (fields, indices, crate::ids::AreaMediaHandle::opt_raw(links.mMedia))
    }

    /// Resolve the manager, excluded unit, protected owners and diplomacy
    /// against the same arena. Only interval tests need a later map query.
    pub fn search_in(
        &self,
        world: &crate::World,
        search: Search,
        player: u32,
        exclude: Option<AreaOwnerHandle>,
    ) -> AreaSearch {
        let effects = self.manager.lock().unwrap().mEffects.items.clone();
        let excluded = exclude
            .and_then(|owner| rec::unit_in(world, owner.raw() as u64))
            .map_or(&[][..], |u| u.complex.mAreaEffects.items.as_slice());
        let mut matches = Vec::new();
        for effect in effects {
            if excluded.contains(&effect) {
                continue;
            }
            let e = self.fields(effect.raw());
            let t = self.template(&e);
            let mut host = Relations(world);
            let affects = match search {
                Search::Effect(id) => t.mKind == id && ae::affects_player(&mut host, &t, e.mPlayer, player as i32),
                Search::Immunity(id) => {
                    ae::is_immunity(&e)
                        && t.mKind == id
                        && ae::affects_player_reversed(&mut host, &t, e.mPlayer, player as i32)
                }
            };
            if !affects
                || e.mUnit
                    .and_then(|owner| rec::unit_in(world, owner.raw() as u64))
                    .is_some_and(|u| u.complex.mIsDisabled && matches!(u.complex.mDisabledReason, 0x1a | 0x1c))
            {
                continue;
            }
            matches.push(Candidate {
                handle: effect,
                template: t,
                location: e.mLocation,
                scale: owner_scale(world, e.mUnit).unwrap_or(1.),
            });
            if t.mRadius <= 0. {
                break;
            }
        }
        AreaSearch(matches)
    }

    pub(crate) fn spawn_cloak_in(
        &self,
        world: &crate::World,
        unit: u64,
        player: u32,
        at: ee_base::math::types::Ge2DPoint,
    ) -> SpawnCloak {
        let areas = self.search_in(world, Search::Effect(ae::EE_AREA_EFFECT_CLOAKING), player, None);
        let checks = areas
            .0
            .into_iter()
            .map(|area| {
                let check = self.coverage_in(world, area.handle.raw(), unit, None);
                (area, check)
            })
            .collect();
        SpawnCloak { at, checks }
    }

    #[cfg(not(test))]
    pub fn recount(&self, effect: AreaEffectHandle) {
        let mut e = self.fields(effect.raw());
        let t = self.template(&e);
        let (at, player) = (e.mLocation, e.mPlayer);
        ae::recount(&mut Owner(e.mUnit), &mut e, &t, at, |area| {
            use crate::units::uu_ffi::{collect_matching, RegionFilter};
            // Release the rules lock before inspecting any simulation records.
            let types = crate::tech::civ::rules().combat.morale_buildings.clone();
            collect_matching(
                area.rect,
                RegionFilter::Morale { slot: player as usize, area: &area, types: &types },
                &mut Vec::new(),
            )
        });
        self.effects.update(effect.raw(), |r| r.fields = e);
    }

    fn template_at(&self, index: u32) -> Option<AreaTemplateHandle> {
        self.manager.lock().unwrap().mTemplates.get(index as usize).copied().flatten()
    }

    #[cfg(not(test))]
    pub fn template_media(&self, index: u32, load: bool) {
        self.visit_template(index, load, |asset| asset.apply(self));
    }

    fn visit_template(&self, index: u32, load: bool, emit: impl FnMut(AreaMedia)) {
        if let Some(t) = self.template_at(index) {
            media(self.templates.read(t.raw(), |r| r.links), load, emit);
        }
    }

    fn construct(
        &self,
        index: u32,
        bonus: impl FnOnce() -> i32,
        emit: impl FnMut(AreaMedia),
    ) -> Option<AreaEffectHandle> {
        let t = self.template_at(index)?;
        let (fields, links) = self.templates.read(t.raw(), |r| (r.fields, r.links));
        if !ae::known_kind(fields.mKind) {
            return None;
        }
        self.templates.retain(t.raw());
        let bonus = if fields.mKind == ae::EE_AREA_EFFECT_MORALE_FROM_BUILDINGS { bonus() } else { 0 };
        let handle = self.effects.insert(AreaEffectHead {
            count: ae::EeAreaEffectCount { mReferenceCount: 1 },
            fields: EeAreaEffectFields { mTemplate: Some(t), ..ae::init(fields.mKind, fields.mMaxLevel, bonus) },
        });
        media(links, true, emit);
        AreaEffectHandle::from_raw(handle)
    }

    /// The media load precedes installing the owner. Reference the live unit
    /// before resolving its player, matching CreateAreaEffect.
    #[cfg(not(test))]
    pub fn create(&self, index: u32, owner: Option<AreaOwnerHandle>, variant: usize) -> Option<AreaEffectHandle> {
        let effect = self.construct(
            index,
            || ee_data::tables::game_variant(variant).expect("active world game variant").mMoraleBonus,
            |asset| asset.apply(self),
        )?;
        if let Some(u) = owner {
            self.effects.update(effect.raw(), |r| r.fields.mUnit = Some(u));
            crate::units::cu_fwd_view::unit_reference(u.raw() as u64);
            let id = crate::units::unit_geom::with_unit(u.raw() as u64, |v| v.player().map_or(0, |p| p.id() as i32))
                .unwrap_or(0);
            self.effects.update(effect.raw(), |r| r.fields.mPlayer = id);
        }
        Some(effect)
    }

    #[cfg(not(test))]
    pub fn release_template(&self, t: AreaTemplateHandle) {
        self.drop_template(t, |asset| asset.apply(self));
    }

    fn drop_template(&self, t: AreaTemplateHandle, mut emit: impl FnMut(AreaMedia)) {
        self.templates.release(t.raw(), || {
            let links = self.templates.read(t.raw(), |r| r.links);
            for graphic in [links.mGraphicEffect, links.mGraphicEffect18].into_iter().flatten() {
                emit(AreaMedia::ReleaseEffect(graphic));
            }
        });
    }

    /// Copy media before releasing the template. Owner destruction can reenter
    /// the simulation, and the dying effect stays visible throughout.
    fn destroy(
        &self,
        effect: AreaEffectHandle,
        release_owner: impl FnOnce(AreaOwnerHandle),
        mut emit: impl FnMut(AreaMedia),
    ) {
        self.effects.release(effect.raw(), || {
            let t = self.fields(effect.raw()).mTemplate.expect("live area template");
            let links = self.templates.read(t.raw(), |r| r.links);
            self.drop_template(t, &mut emit);
            if let Some(unit) = self.fields(effect.raw()).mUnit {
                release_owner(unit);
            }
            media(links, false, emit);
        });
    }

    #[cfg(not(test))]
    pub fn release(&self, effect: AreaEffectHandle) {
        self.destroy(
            effect,
            |u| crate::units::cu_fwd_view::unit_dereference(u.raw() as u64),
            |asset| asset.apply(self),
        );
    }

    pub fn fields(&self, effect: usize) -> EeAreaEffectFields {
        self.effects.read(effect, |e| e.fields)
    }
    fn template(&self, e: &EeAreaEffectFields) -> EeAreaEffectTemplateFields {
        self.templates.read(e.mTemplate.expect("live effect template").raw(), |t| t.fields)
    }
    /// Copy coverage inputs while the caller has the arena. A missing source
    /// uses the effect owner's live position during production. Run the
    /// returned check only after releasing the borrow (continent queries).
    pub fn coverage_in(
        &self,
        w: &crate::World,
        effect: usize,
        unit: u64,
        source: Option<(i32, ee_base::math::types::Ge2DPoint)>,
    ) -> Option<CoverageCheck> {
        use crate::world::UnitView;
        let e = self.fields(effect);
        let t = self.template(&e);

        let (player, point) = match source {
            Some(source) => source,
            None => {
                let owner = UnitView::from_world_handle(w, e.mUnit?.raw() as u64)?;
                let [x, y, _] = owner.location_in(w);
                (owner.player_in(w)?.id() as i32, ee_base::math::types::Ge2DPoint { x, y })
            }
        };
        let u = UnitView::from_world_handle(w, unit)?;
        let class = u.class_in(w);
        let kind = class.map_or(0, |c| c.unit_type());
        let built = u.is_complex() && u.is_built();
        let repairable = e.mKind == ae::EE_AREA_EFFECT_HEALING && built && {
            let hp = u.hit_points() as i32;
            hp > 0 && hp < u.stats().map_or(0, |s| s.max_hit_points() as i32)
        };
        let planet = match kind {
            // Only a space dock or turret can use its carrier's planet.
            0x2d8 | 0x302 => u.complex_unit_in(w).map(|c| c.complex_fields().mPlanetID as i32),
            _ => None,
        };
        let tech_kind4 = e.mKind == ae::EE_AREA_EFFECT_CLOAKING
            && crate::world::WorldView::from_world(w)
                .and_then(|world| world.player(player as usize))
                .and_then(|p| p.tech_tree())
                .and_then(|tree| w.tech().tree_get(tree.tree_id(), class.map_or(0, |c| c.technology() as i32)))
                .and_then(|id| w.tech().node_data(id))
                .is_some_and(|data| data.fields.mKind == 4);
        let other = u.player_in(w).map_or(0, |p| p.id() as i32);
        Some(CoverageCheck {
            target: Coverage {
                relation: relation_in(w, player, other),
                scale: owner_scale(w, e.mUnit),
                in_set: crate::app::unit_sets::contains_in(w, t.mUnitSet as u32 as usize, kind as u32),
                built,
                repairable,
                position: if t.mRadius > 0.0 && u.is_complex() { u.location_in(w) } else { [0.; 3] },
                planet,
                tech_kind4,
            },
            player,
            other,
            point,
            effect: e,
            template: t,
        })
    }

    /// Match the kind even if the live template has no graphic.
    pub fn affecting_template(&self, effect: AreaEffectHandle) -> (i32, Option<AreaGraphicHandle>) {
        let template = self.fields(effect.raw()).mTemplate.expect("affecting effect has a template");
        self.templates.read(template.raw(), |t| (t.fields.mKind, t.links.mGraphicEffect))
    }

    pub fn template_radius(&self, index: u32) -> f32 {
        let t = self.manager.lock().unwrap().mTemplates[index as usize].expect("live area template");
        self.templates.read(t.raw(), |t| t.fields.mRadius)
    }
    pub fn radius(&self, effect: usize) -> f32 {
        let e = self.fields(effect);
        ae::radius(&mut Owner(e.mUnit), &self.template(&e))
    }
    /// Same defaults as OwnerScale. A missing owner uses the template radius,
    /// but an owner without stats has scale zero.
    pub(crate) fn radius_in(&self, world: &crate::World, effect: AreaEffectHandle) -> f32 {
        let fields = self.fields(effect.raw());
        let scale = owner_scale(world, fields.mUnit).unwrap_or(1.);
        self.template(&fields).mRadius * scale
    }

    fn strength(&self, effect: AreaEffectHandle) -> u32 {
        let e = self.fields(effect.raw());
        ae::strength(&mut Owner(e.mUnit), &e, &self.template(&e)) as u32
    }

    /// Resolve groups using the template kind and strength using the instance
    /// kind. Ties keep the first occurrence. A stronger replacement goes last.
    fn winners(&self, items: &[AreaEffectHandle]) -> ae::EeAreaEffectList {
        let mut kept = Vec::new();
        let mut kinds = Vec::new();
        for &effect in items {
            let kind = self.template(&self.fields(effect.raw())).mKind;
            if let Some(i) = kinds.iter().position(|&k| ae::same_group(kind, k)) {
                if self.strength(effect) <= self.strength(kept[i]) {
                    continue;
                }
                kept.remove(i);
                kinds.remove(i);
            }
            kept.push(effect);
            kinds.push(kind);
        }
        ae::EeAreaEffectList { items: kept }
    }

    /// Selection reads only fields. Snapshot once so owner queries can freely
    /// borrow the unit arena. The original list still owns all its references.
    pub fn strongest(&self, unit: u64) -> ae::EeAreaEffectList {
        let list = rec::with_unit(unit, |u| u.complex.mAffectingAreaEffects.clone()).expect("live unit");
        self.winners(&list.items)
    }

    pub fn level(&self, effect: usize) -> i32 {
        let e = self.fields(effect);
        ae::level(&mut Owner(e.mUnit), &e, &self.template(&e))
    }
    pub fn max_level(&self, effect: usize) -> i32 {
        self.fields(effect).mTemplate.map_or(0, |t| self.templates.read(t.raw(), |t| t.fields.mMaxLevel))
    }
    pub fn mark_dirty(&self, effect: usize) {
        self.effects.update(effect, |e| ae::mark_dirty(&mut e.fields));
    }
    fn report_fields(&self, effect: AreaEffectHandle) -> (EeAreaEffectFields, Option<u32>) {
        let e = self.fields(effect.raw());
        let id = e.mUnit.map(|o| rec::with_unit(o.raw() as u64, |u| u.rts.mUnitID).unwrap_or(0));
        (e, id)
    }
    pub(crate) fn checksum_in(world: &crate::World, effect: AreaEffectHandle) -> i32 {
        let fields = world.shared.areas.fields(effect.raw());
        let owner = fields.mUnit.and_then(|unit| rec::unit_in(world, unit.raw() as u64));
        ae::checksum(&fields, fields.mLocation, owner.map_or(0, |u| u.rts.mUnitID as i32))
    }
    pub fn checksum(&self, effect: AreaEffectHandle) -> i32 {
        let (e, id) = self.report_fields(effect);
        ae::checksum(&e, e.mLocation, id.unwrap_or(0) as i32)
    }
    pub fn dump(&self, effect: AreaEffectHandle) -> String {
        let (e, id) = self.report_fields(effect);
        dump_text(&e, id)
    }
}

/// The handles are meaningful only in their original area table. Copy them
/// in list order so media callbacks can re-enter the unit arena.
#[derive(Default)]
pub struct AreaLinks {
    pub records: std::sync::Arc<AreaRecords>,
    pub items: Vec<AreaEffectHandle>,
}

impl AreaLinks {
    pub(crate) fn capture(world: &crate::World, unit: u64, kind: UnitEffectList) -> Option<Self> {
        let u = rec::unit_in(world, unit)?;
        Some(Self { records: world.shared.areas.clone(), items: kind.get(&u.complex).items.clone() })
    }

    /// Keep every winner alive before the first release. Callers install
    /// the replacement only once the final destructor returns.
    #[cfg(not(test))]
    pub(crate) fn replace_affecting(self) -> ae::EeAreaEffectList {
        let kept = self.records.winners(&self.items);
        for effect in &kept.items {
            self.records.effects.retain(effect.raw());
        }
        self.release();
        kept
    }
    #[cfg(not(test))]
    pub(crate) fn release(self) {
        for effect in self.items {
            self.records.release(effect);
        }
    }
}

/// The four lines of an area effect in an out-of-sync report.
pub(crate) fn dump_text(effect: &EeAreaEffectFields, owner: Option<u32>) -> String {
    format!(
        concat!(
            "OUT OF SYNCH DUMP:  Area Effect Position Location X: {:6.6}\n",
            "OUT OF SYNCH DUMP:  Area Effect Position Location Y: {:6.6}\n",
            "OUT OF SYNCH DUMP:  Area Effect Owning Unit ID #{:08x}\n",
            "OUT OF SYNCH DUMP:  Area Effect Player Number {}\n",
        ),
        f64::from(effect.mLocation.x),
        f64::from(effect.mLocation.y),
        owner.unwrap_or(u32::MAX),
        effect.mPlayer
    )
}

#[test]
fn effect_dump_preserves_fractional_coordinates_and_missing_owner() {
    use ee_base::math::types::Ge2DPoint;
    let fields = EeAreaEffectFields { mLocation: Ge2DPoint { x: -12.5, y: 0.25 }, mPlayer: 7, ..Default::default() };
    assert_eq!(
        dump_text(&fields, None),
        concat!(
            "OUT OF SYNCH DUMP:  Area Effect Position Location X: -12.500000\n",
            "OUT OF SYNCH DUMP:  Area Effect Position Location Y: 0.250000\n",
            "OUT OF SYNCH DUMP:  Area Effect Owning Unit ID #ffffffff\n",
            "OUT OF SYNCH DUMP:  Area Effect Player Number 7\n",
        )
    );
    assert!(dump_text(&fields, Some(0xabc)).contains("#00000abc\n"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::area_effect::{EeAreaEffectCount, EeAreaEffectTemplateLinks};

    #[test]
    fn coverage_checks_the_unit_set_build_state_and_template_radius() {
        use crate::app::unit_sets::{replace_records, DbUnitSet};
        use crate::world::game_hooks::with_world_mut;
        use ee_base::math::types::Ge2DPoint;
        let records = AreaRecords::default();
        let template = AreaTemplateHandle::from_raw(records.templates.insert(AreaEffectTemplateHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields: EeAreaEffectTemplateFields {
                mKind: ae::EE_AREA_EFFECT_CONVERSION_IMMUNITY,
                mMode: 4,
                mShape: 1,
                mUnitSet: 4,
                mRadius: 2.,
                ..Default::default()
            },
            links: Default::default(),
        }));
        records.manager.lock().unwrap().mTemplates.push(template);
        let effect = records.construct(0, || 0, |_| panic!("no template media")).unwrap();
        let (id, unit) = with_world_mut(|w| {
            let mut u = Box::new(crate::world::Unit::new(true));
            u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            u.complex.mIsBuilt = false;
            u.physical_model.location.m[0][3] = 5.;
            u.physical_model.location.m[1][3] = 6.;
            w.units_mut().insert(u, false)
        });
        let covers = |x| {
            crate::world::game_hooks::with_world(|w| {
                records.coverage_in(w, effect.raw(), unit, Some((0, Ge2DPoint { x, y: 6. })))
            })
            .is_some_and(CoverageCheck::covers)
        };
        replace_records(&[]);
        assert!(!covers(5.));
        let mut rows = vec![DbUnitSet::default(); 5];
        rows[4].mID = 4;
        replace_records(&rows);
        assert!(!covers(5.));
        with_world_mut(|w| w.units_mut().get_mut(id).unwrap().complex.mIsBuilt = true);
        assert!(covers(7.));
        assert!(!covers(7.1));
        replace_records(&[]);
        assert!(!covers(5.));
        with_world_mut(|w| {
            w.units_mut().remove(id);
        });
    }

    #[test]
    fn lookup_respects_immunity_direction_exclusions_and_protected_owners() {
        use crate::world::game_hooks::with_world_mut;
        use ee_base::math::types::Ge2DPoint;
        let records = AreaRecords::default();
        let immunity = ae::EE_AREA_EFFECT_CONVERSION_IMMUNITY;
        let t = AreaTemplateHandle::from_raw(records.templates.insert(AreaEffectTemplateHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields: EeAreaEffectTemplateFields { mKind: immunity, mMode: 1, ..Default::default() },
            links: Default::default(),
        }));
        records.manager.lock().unwrap().mTemplates.push(t);
        let a = records.construct(0, || 0, |_| panic!("no template media")).unwrap();
        let b = records.construct(0, || 0, |_| panic!("no template media")).unwrap();
        records.manager.lock().unwrap().mEffects.items = vec![a, b];
        let (id, unit) = with_world_mut(|w| {
            let mut owner = Box::new(crate::world::Unit::new(true));
            owner.complex.mAreaEffects.items.push(a);
            w.units_mut().insert(owner, false)
        });
        let owner = AreaOwnerHandle::from_raw(unit as usize);
        records.effects.update(a.raw(), |r| r.fields.mUnit = owner);
        let at = Ge2DPoint { x: 3., y: 4. };
        let player = records.fields(a.raw()).mPlayer as u32;
        let other = player.wrapping_add(1);
        let find = |search, at, player, exclude| {
            crate::world::game_hooks::with_world(|w| records.search_in(w, search, player, exclude)).find(at)
        };
        assert_eq!(find(Search::Effect(immunity), at, player, None), Some(a));
        assert_eq!(find(Search::Immunity(immunity), at, player, None), None);
        assert_eq!(find(Search::Immunity(immunity), at, other, owner), Some(b));
        with_world_mut(|w| {
            let cx = &mut w.units_mut().get_mut(id).unwrap().complex;
            cx.mIsDisabled = true;
            cx.mDisabledReason = 0x1a;
        });
        assert_eq!(find(Search::Effect(immunity), at, player, None), Some(b));
        with_world_mut(|w| {
            w.units_mut().remove(id);
        });
    }

    #[test]
    fn spawn_cloak_preserves_first_match_even_without_a_valid_owner() {
        use ee_base::math::types::Ge2DPoint;
        let mut world = crate::World::new();
        let (id, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let records = &world.shared.areas;
        let template = AreaTemplateHandle::from_raw(records.templates.insert(AreaEffectTemplateHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields: EeAreaEffectTemplateFields { mKind: ae::EE_AREA_EFFECT_CLOAKING, mMode: 4, ..Default::default() },
            links: Default::default(),
        }));
        records.manager.lock().unwrap().mTemplates.push(template);
        let create = || records.construct(0, || 0, |_| panic!("no template media")).unwrap();
        let first = create();
        let second = create();
        records.manager.lock().unwrap().mEffects.items = vec![first, second];
        let point = Ge2DPoint { x: 1., y: 2. };
        let check = records.spawn_cloak_in(&world, unit, 0, point);
        assert_eq!(check.checks.len(), 1);
        assert_eq!(check.checks[0].0.handle, first);
        assert!(!check.covered());
        records.effects.update(first.raw(), |r| r.fields.mUnit = AreaOwnerHandle::from_raw(unit as usize));
        world.units_mut().remove(id);
        assert!(!world.shared.areas.spawn_cloak_in(&world, unit, 0, point).covered());
    }

    #[test]
    fn template_lifetime_spans_the_last_effect_and_unloads_after_owner_release() {
        use std::cell::RefCell;
        let records = AreaRecords::default();
        let template = AreaTemplateHandle::from_raw(records.templates.insert(AreaEffectTemplateHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields: EeAreaEffectTemplateFields { mKind: 99, mMaxLevel: 4, ..Default::default() },
            links: Default::default(),
        }))
        .unwrap();
        records.manager.lock().unwrap().mTemplates = vec![Some(template), None];
        for i in 0..3 {
            assert!(records.construct(i, || panic!(), |_| panic!("no template media")).is_none());
        }
        records.templates.update(template.raw(), |r| r.fields.mKind = ae::EE_AREA_EFFECT_HEALING);
        let healing =
            records.construct(0, || panic!("no variant query for healing"), |_| panic!("no template media")).unwrap();
        records.destroy(healing, |_| panic!(), |_| panic!());
        records.templates.update(template.raw(), |r| r.fields.mKind = ae::EE_AREA_EFFECT_MORALE_FROM_BUILDINGS);
        let effect = records.construct(0, || 2, |_| panic!("no template media")).unwrap();
        assert_eq!(records.fields(effect.raw()).mMax, 6);
        let owner = AreaOwnerHandle::from_raw(1).unwrap();
        records.effects.update(effect.raw(), |r| r.fields.mUnit = Some(owner));
        let g = AreaGraphicHandle::from_raw(7).unwrap();
        let sound = AreaMediaHandle::from_raw(8).unwrap();
        let links = EeAreaEffectTemplateLinks { mGraphicEffect: None, mGraphicEffect18: Some(g), mMedia: Some(sound) };
        records.templates.update(template.raw(), |r| r.links = links);
        let (_, indices, media) = records.capture_template(template);
        // The empty table uses count (0) for an unknown non-null handle.
        assert_eq!((indices, media), ([-1, 0], 8));
        let events = RefCell::new(Vec::new());
        let record = |op| events.borrow_mut().push(Some(op));
        // The output may mutate the template without changing this traversal.
        records.visit_template(0, true, |request| {
            records.templates.update(template.raw(), |r| r.links = Default::default());
            record(request);
        });
        records.templates.update(template.raw(), |r| r.links = links);
        records.drop_template(template, |_| panic!("still referenced"));
        records.destroy(
            effect,
            |u| {
                assert_eq!(u, owner);
                assert_eq!(records.fields(effect.raw()).mUnit, Some(owner));
                assert!(!records.templates.objects.lock().unwrap().contains_key(&template.raw()));
                events.borrow_mut().push(None);
            },
            record,
        );
        assert_eq!(
            events.into_inner(),
            [
                Some(AreaMedia::Effect(g, true)),
                Some(AreaMedia::Object(sound, true)),
                Some(AreaMedia::ReleaseEffect(g)),
                None,
                Some(AreaMedia::Effect(g, false)),
                Some(AreaMedia::Object(sound, false))
            ]
        );
    }

    #[test]
    fn generated_effects_use_owner_id_and_mark_only_building_morale_dirty() {
        use crate::units::uc_body::UnitEdit;
        let (id, unit, records) = crate::world::game_hooks::with_world_mut(|w| {
            let mut u = Box::new(crate::world::Unit::new(true));
            u.rts.mUnitID = 0x123;
            let (id, unit) = w.units_mut().insert(u, false);
            (id, unit, w.shared.areas.clone())
        });
        let make = |kind| {
            let effect = records.effects.insert(AreaEffectHead {
                count: EeAreaEffectCount { mReferenceCount: 1 },
                fields: EeAreaEffectFields {
                    mKind: kind,
                    mUnit: crate::ids::AreaOwnerHandle::from_raw(unit as usize),
                    mPlayer: 5,
                    ..Default::default()
                },
            });
            let handle = AreaEffectHandle::from_raw(effect).unwrap();
            crate::world::game_hooks::with_world_mut(|w| UnitEdit::AddGeneratedEffect(handle).apply_in(w, unit))
                .unwrap();
            handle
        };
        let morale = make(ae::EE_AREA_EFFECT_MORALE_FROM_BUILDINGS);
        let healing = make(ae::EE_AREA_EFFECT_HEALING);
        crate::world::game_hooks::with_world_mut(|world| {
            use crate::units::player::PlayerQuery;
            let mut owner = Box::new(crate::world::Player::new());
            owner.objects.mFirstUnit = crate::units::player_objects::UnitPtrHandle::from_raw(unit as usize);
            world.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(id);
            let player = world.register_unplaced_player(owner);
            crate::units::uu_body::GeneratedEffects.read(world, player);
            world.take_player_by_addr(player as usize).unwrap();
        });
        let links =
            crate::world::game_hooks::with_world(|w| AreaLinks::capture(w, unit, UnitEffectList::Generated)).unwrap();
        assert_eq!(links.items, [morale, healing]);
        assert!(std::sync::Arc::ptr_eq(&links.records, &records));
        assert!(records.fields(morale.raw()).mDirty);
        assert!(!records.fields(healing.raw()).mDirty);
        assert_eq!(records.checksum(morale), 0x123 + 5);
        assert_eq!(crate::world::game_hooks::with_world(|w| AreaRecords::checksum_in(w, morale)), 0x123 + 5);
        assert!(records.dump(healing).contains("#00000123"));
        for effect in [morale, healing] {
            records.effects.release(effect.raw(), || {});
        }
        crate::world::game_hooks::with_world_mut(|w| {
            UnitEdit::ClearReleasedEffects(UnitEffectList::Generated).apply_in(w, unit).unwrap();
            assert!(w.units().get(id).unwrap().complex.mAreaEffects.items.is_empty());
            w.units_mut().remove(id);
        });
    }

    #[test]
    fn strongest_groups_preserve_ties_apply_unsigned_order_and_append_winners() {
        let world = crate::World::new();
        let records = &world.shared.areas;
        let make = |kind, level| {
            let t = records.templates.insert(AreaEffectTemplateHead {
                count: EeAreaEffectCount { mReferenceCount: 1 },
                fields: EeAreaEffectTemplateFields { mKind: kind, mLevel: level, ..Default::default() },
                links: Default::default(),
            });
            AreaEffectHandle::from_raw(records.effects.insert(AreaEffectHead {
                count: EeAreaEffectCount { mReferenceCount: 1 },
                fields: EeAreaEffectFields {
                    mTemplate: crate::ids::AreaTemplateHandle::from_raw(t),
                    mKind: kind,
                    mMax: level,
                    mCount: level,
                    ..Default::default()
                },
            }))
            .unwrap()
        };
        let first = make(ae::EE_AREA_EFFECT_MORALE_FROM_BUILDINGS, 3);
        let other = make(ae::EE_AREA_EFFECT_HEALING, 9);
        for (level, replace) in [(2, false), (3, false), (5, true), (-1, true)] {
            let next = make(ae::EE_AREA_EFFECT_MORALE, level);
            let got = records.winners(&[first, other, next]);
            assert_eq!(got.items, if replace { [other, next] } else { [first, other] });
        }
        let mut unit = crate::world::Unit::new(true);
        unit.complex.mAffectingAreaEffects.items = vec![first, other, make(ae::EE_AREA_EFFECT_MORALE, 5)];
        let mut damage = ModifierPass::damage(100);
        assert!(damage.advance(&world, &unit).is_none());
        assert_eq!(damage.value, 50);
        let mut cloak = ModifierPass::cloak();
        assert!(!cloak.has_cloak(&world, &unit));
        assert!(cloak.advance(&world, &unit).is_none());
        assert_eq!(cloak.value, 0);

        // Pause before the graphic callback, then see the updated list.
        // The replacement modifies the original 100, not the first result.
        let template = records.fields(first.raw()).mTemplate.unwrap();
        records.templates.update(template.raw(), |t| t.links.mGraphicEffect = AreaGraphicHandle::from_raw(7));
        let mut pass = ModifierPass::damage(100);
        let graphic = pass.advance(&world, &unit).unwrap();
        assert_eq!(pass.value, 70);
        graphic.show();
        unit.complex.mAffectingAreaEffects.items[2] = make(ae::EE_AREA_EFFECT_MORALE, 2);
        assert!(pass.advance(&world, &unit).is_none());
        assert_eq!(pass.value, 80);
    }

    #[test]
    fn worlds_do_not_share_area_tables_and_records_remain_accessible_during_teardown() {
        use crate::world::game_hooks::WorldAccess;
        let a = WorldAccess::new(crate::World::new());
        let b = WorldAccess::new(crate::World::new());
        let areas = a.areas();
        a.update(|world| assert!(std::sync::Arc::ptr_eq(&world.shared.areas, &a.areas())));
        assert!(!std::sync::Arc::ptr_eq(&areas, &b.areas()));
        let owned = std::sync::Arc::downgrade(&a.shared());
        let catalog = std::sync::Arc::downgrade(&a.shared().graphic_effects);
        let env = a.shared().environment.clone();
        a.update(|world| {
            assert!(std::sync::Arc::ptr_eq(&areas.graphics, &world.shared.graphics));
            assert!(std::sync::Arc::ptr_eq(&areas.graphic_effects, &world.shared.graphic_effects));
            assert!(std::sync::Arc::ptr_eq(&areas.sounds, &world.shared.sounds));
            assert!(std::sync::Arc::ptr_eq(&areas.graphic_effects, world.shared.environment.graphic_effects()));
        });
        drop(a);
        assert!(owned.upgrade().is_none());
        assert!(!std::sync::Arc::ptr_eq(&areas.graphics, &b.areas().graphics));
        assert!(!std::sync::Arc::ptr_eq(&areas.graphic_effects, b.shared().environment.graphic_effects()));
        assert!(std::sync::Arc::ptr_eq(&areas, &env.areas));
        drop(areas);
        assert!(catalog.upgrade().is_some());
        drop(env);
        assert!(catalog.upgrade().is_none());
    }

    #[test]
    fn last_reference_keeps_records_live_during_nested_destruction() {
        // Keep address-reuse assertions isolated from other tests' allocations.
        let templates = Store::new(|t: &mut AreaEffectTemplateHead| &mut t.count.mReferenceCount);
        let effects = Store::new(|e: &mut AreaEffectHead| &mut e.count.mReferenceCount);
        let template = templates.insert(AreaEffectTemplateHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields: EeAreaEffectTemplateFields::default(),
            links: EeAreaEffectTemplateLinks::default(),
        });
        let effect = effects.insert(AreaEffectHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields: EeAreaEffectFields {
                mTemplate: crate::ids::AreaTemplateHandle::from_raw(template),
                ..Default::default()
            },
        });
        effects.retain(effect);
        effects.update(effect, |e| e.fields.mLocation.x = 12.5);
        effects.release(effect, || panic!("still referenced"));
        assert_eq!(effects.read(effect, |e| e.count.mReferenceCount), 1);
        effects.release(effect, || {
            let fields = effects.read(effect, |e| e.fields);
            assert_eq!(fields.mLocation.x, 12.5);
            templates.release(fields.mTemplate.unwrap().raw(), || {
                assert_eq!(templates.read(template, |t| t.count.mReferenceCount), 0);
            });
        });
        assert!(!effects.objects.lock().unwrap().contains_key(&effect));
        assert!(!templates.objects.lock().unwrap().contains_key(&template));
    }
}
