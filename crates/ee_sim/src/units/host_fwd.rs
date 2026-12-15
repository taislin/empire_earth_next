//! Calls from the unit, sight, doppelganger and ghost hosts into the simulation.
//! These operations cover area effects, activation, physics, world tables, civilization powers and combat.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]
#![deny(unreachable_patterns, non_snake_case)]

use crate::units::audio::{self, Playback};
use crate::units::cu_records::RecordQuery;
use std::os::raw::c_void;

use super::cu_small::ModelChange;
use super::step::UnitStep;
use crate::app::minimap::live::{move_unit, Movement};
use crate::units::goal_obj::invoke;
use crate::units::rec::with_unit;
use crate::units::uc_body::UnitEdit;

/// Player handles also cover players still under construction or destruction.
pub(crate) fn player_view<'t>(
    t: &'t crate::world::RecordRead,
    player: u64,
) -> Option<crate::world::view::PlayerView<'t>> {
    crate::units::rec::player_view(t, player)
}

pub(crate) use crate::units::rec::with_unit_and_class;

/// Copies the [`crate::world::unit_class_fields::EeUnitsUnitClassFields`] of `class` in `world`, if present.
pub(crate) fn class_fields_in(
    world: &crate::World,
    class: u64,
) -> Option<crate::world::unit_class_fields::EeUnitsUnitClassFields> {
    crate::units::rec::ClassRef::Handle(class).resolve(world).map(|c| c.fields)
}

/// Copies the [`crate::world::unit_class_fields::EeUnitsUnitClassFields`] of `class`, if present.
pub(crate) fn class_fields_opt(class: u64) -> Option<crate::world::unit_class_fields::EeUnitsUnitClassFields> {
    if class == 0 {
        return None;
    }
    (super::unit_queries::UnitQueries { unit: 0, class }).inspect_target(|t| class_fields_in(t.world, class))
}

pub(crate) use crate::units::player::with_player;

/// Runs `f` on the [`crate::world::map::Tile`] identified by `tile`, if present.
pub(crate) fn with_tile<R>(tile: u64, f: impl FnOnce(&crate::world::map::Tile) -> R) -> Option<R> {
    crate::units::rec::MapSource::Active(0)
        .read(|_, m| m.array_index_of_handle(tile).and_then(|idx| m.tile_by_array_index(idx as usize)).map(f))
        .flatten()
}

/// Copies the [`crate::world::stats_fields::EeUnitsUnitClassUpgradeFields`] of `unit`'s stats.
pub(crate) fn unit_stats_fields(unit: u64) -> crate::world::stats_fields::EeUnitsUnitClassUpgradeFields {
    crate::world::RecordRead::scope(|t| {
        crate::units::rec::unit_view(t, unit)
            .and_then(|u| u.stats())
            .map_or_else(Default::default, |s| s.upgrade().fields)
    })
}

/// `player->mTechnologies->mCurrentEpoch`.
pub(crate) fn unit_epoch(unit: u64) -> i32 {
    super::unit_queries::UnitQueries { unit, class: 0 }
        .inspect_target(|target| {
            let tree = target.view()?.player_in(target.world)?.player().objects.mTechnologies?;
            Some(target.world.tech().tree_fields(tree).mCurrentEpoch as i32)
        })
        .unwrap_or_default()
}

/// `EEGetRules().Epoch(epoch).mHighTechTools`
pub(crate) fn epoch_high_tech_tools(epoch: i32) -> bool {
    let rules = ee_data::ffi::game_rules();
    if rules.epochs.is_empty() {
        return false;
    }
    let idx = (epoch.max(0) as usize).min(rules.epochs.len() - 1);
    rules.epochs[idx].high_tech_tools
}

/// `EESoundObject::Get(EEGetRules().Epoch(epoch).mRemovalSound)` (`thunder == false`)
/// or `mRemovalThunder` (`thunder == true`).
pub(crate) fn epoch_sound(epoch: i32, thunder: bool) -> u32 {
    let rules = ee_data::ffi::game_rules();
    let id = if rules.epochs.is_empty() {
        let none = ee_data::rules::epoch_none();
        if thunder {
            none.mRemovalThunder
        } else {
            none.mRemovalSound
        }
    } else {
        let idx = (epoch.max(0) as usize).min(rules.epochs.len() - 1);
        let e = &rules.epochs[idx];
        (if thunder { e.removal_thunder } else { e.removal_sound }) as i32
    };
    id as u32
}

/// `EEPlayer::SetUnitClassMedia` / `UnloadUnitClassMedia` / `LoadUnitClassButtons` / `UnloadUnitClassButtons`:
/// looks up `player->mUnitClassUpgrades[unit_type]` (if in bounds) and calls `EEUnitClassUpgrade::Media`.
pub fn player_class_media(player: u64, unit_type: i32, media_op: crate::units::upgrade_media::Request) {
    crate::units::upgrade_media::game::player_slot(player, unit_type as u32 as usize, media_op);
}

use crate::units::upgrade_media::game::unit_class_media;

/// `gWorld.mMap->mTerrainMesh->GetIsSpaceMap()`
pub(crate) fn is_space_map() -> bool {
    crate::units::rec::MapSource::terrain(0).read(|_, m| m.terrain.is_space_map()).unwrap_or(false)
}

/// `ee_gamecpp_player_add_event(&player->mEvents, player, x, y, from, kind, text, false)`
pub(crate) fn add_event(player: u64, x: i32, y: i32, from: (i32, i32), kind: i32, text: i32) {
    crate::units::player_events::player_add_from(player, (x, y), from, kind, text);
}

/// No source location (`AddEvent`'s -10000, -10000)
pub(crate) const NO_SOURCE: (i32, i32) = (-10000, -10000);

pub(crate) fn p(h: u64) -> *mut c_void {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

/// `EERustGoalCast(goal, kind)`: the goal when it is of the kind, else 0
fn goal_cast(goal: u64, kind: crate::unit_ids::EEUnitGoalKind) -> u64 {
    if goal != 0 && crate::units::goal_obj::goal_kind_at(goal as usize) == kind as u8 {
        goal
    } else {
        0
    }
}

pub(crate) fn class_of_kind_in(world: &crate::World, class: u64, mask: u64) -> u64 {
    if class == 0 {
        return 0;
    }
    let Some(cat) = class_fields_in(world, class).map(|f| f.mCategory as usize) else {
        return 0;
    };
    if cat < crate::units::kinds::EE_UNIT_CLASS_KINDS.len() && crate::units::kinds::EE_UNIT_CLASS_KINDS[cat] & mask != 0
    {
        class
    } else {
        0
    }
}

/// `EEUnitClassOfKind<kind>(class)`: returns `class` if its category has bit `mask`, else 0.
pub(crate) fn class_of_kind(class: u64, mask: u64) -> u64 {
    if class == 0 {
        return 0;
    }
    (super::unit_queries::UnitQueries { unit: 0, class }).inspect_target(|t| class_of_kind_in(t.world, class, mask))
}

/// `EEComplexUnit::mPhysicalModel.GetLocation()` as a 4x4 matrix.
pub(crate) fn unit_transform(unit: u64) -> [[f32; 4]; 4] {
    with_unit(unit, |u| u.physical_model.location.m).unwrap_or([[0.0; 4]; 4])
}

/// `unit->mPhysicalModel.GetModel() != NULL`: a GE model or a built model's bounds (the farm's ground).
pub(crate) fn unit_has_model(unit: u64) -> bool {
    with_unit(unit, |u| u.physical_model.model.is_some() || u.physical_model.built_volumes.is_some()).unwrap_or(false)
}

/// `unit->mPhysicalModel.GetScale()` / `SetScale(s)`.
pub(crate) fn unit_scale(unit: u64) -> f32 {
    with_unit(unit, |u| u.physical_model.scale).unwrap_or(1.0)
}
/// `unit->mPhysicalModel.GetFrame()` / `SetFrame(frame)`.
pub(crate) fn unit_frame(unit: u64) -> u32 {
    with_unit(unit, |u| u.physical_model.frame).unwrap_or(0)
}
/// The model and its current animation are consumed together by sound and tag queries.
pub(crate) struct UnitModel {
    pub assets: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
    pub handle: u64,
    pub animation: usize,
    pub weapon_tag: usize,
    pub frame: u32,
}

impl UnitModel {
    pub(crate) fn linked(world: &crate::World, record: Option<&crate::world::Unit>) -> Self {
        let model = record.map_or(0, |u| {
            let class = u.unit.mUnitClass.and_then(|id| world.class(id));
            crate::units::uu_body::linked_graphic(world, u, class).raw() as u64
        });
        UnitModel::from_record(world, record, model)
    }

    pub(super) fn from_record(world: &crate::World, record: Option<&crate::world::Unit>, handle: u64) -> Self {
        Self {
            assets: world.shared.clone(),
            handle,
            animation: record.map_or(0, |u| u.complex.mAnimation as usize),
            weapon_tag: record.map_or(0, |u| u.complex.mWeaponTagPoint as usize),
            frame: record.map_or(0, |u| u.physical_model.frame),
        }
    }
}

pub(crate) fn unit_model_state(unit: u64) -> UnitModel {
    super::player_units::UnitQuery::Unit(unit)
        .read(|world, handle| UnitModel::linked(world, world.units().get_by_handle(handle)))
        .expect("model query on a registered game")
}

/// `EEComplexUnit::mPhysicalModel.GetLocation()` position `[x, y, z]`.
pub(crate) fn unit_location(unit: u64) -> [f32; 3] {
    with_unit(unit, |u| {
        let m = &u.physical_model.location.m;
        [m[0][3], m[1][3], m[2][3]]
    })
    .unwrap_or([0.0; 3])
}

/// `RTSDummyHead(link) != NULL`: whether `link` is `&gWorld.mUnits`.
pub(crate) fn is_dummy_head(link: u64) -> bool {
    link == crate::units::placement::HEAD as u64
}

/// `EEComplexUnit::CanAttackClass(class)`.
pub(crate) fn can_attack_class(unit: u64, class: u64) -> bool {
    crate::units::ag_host::can_attack_class(unit, class)
}

/// `player->GetPlayerID()`.
pub(crate) fn player_id_of(player: u64) -> u32 {
    with_player(player, |pl| pl.raw_id()).unwrap_or(0)
}

/// `player->GetTechTree()->Get(id)` (0 for none).
pub(crate) fn tech_node_ptr(player: u64, id: i64) -> u64 {
    crate::world::RecordRead::scope(|t| {
        player_view(t, player).and_then(|pl| pl.tech_tree()).and_then(|tt| tt.node(id)).map_or(0, |n| n.handle())
    })
}

/// Charge the player for the class technology (shared by the UB and world statements).
pub(super) fn pay_class(player: u64, class: u64) {
    let tech_id = (super::unit_queries::UnitQueries { unit: 0, class }).inspect_target(|t| {
        crate::units::rec::ClassRef::Handle(class).resolve(t.world).map_or(0, |c| i64::from(c.fields.mTechnology))
    });
    pay_class_tech(player, tech_id);
}

pub(super) fn pay_class_tech(player: u64, tech_id: i64) {
    let node = tech_node_ptr(player, tech_id);
    crate::units::player_kind::ee_units_player_pay(p(player), p(node), 0x20, 1.);
}

/// Resolve the unit's tile and the observer under the same borrow.
pub(super) struct Visibility(pub u64);
impl crate::units::player::PlayerQuery for Visibility {
    type Output = u32;
    fn read(self, w: &crate::World, player: u64) -> u32 {
        let pid = w.player_id_of_addr(player as usize).and_then(|id| w.player(id)).map_or(0, |pl| pl.raw_id() as usize);
        w.units()
            .get_by_handle(self.0)
            .and_then(|u| w.map()?.tile_at_pos(u.rts.mTile?))
            .map_or(0, |tile| tile.visibility(pid))
    }
}

/// Preserve the manager's status and handle separately: a caller may use either one.
pub(crate) fn create_unit_effect(
    provider: crate::world::effects::Provider,
    unit: u64,
    effect: u64,
    keeps_unit: bool,
) -> crate::world::effects::EffectCreated {
    use crate::world::effects::{EffectPlace, EffectRequest};
    provider.create(&EffectRequest {
        graphic_effect: effect,
        place: EffectPlace::Unit { unit, keeps_unit, tag_point: 0, goal_index: 0 },
    })
}

pub(super) use super::uu_cases::linked_tail_in;

/// `kCivPowerInsurance`, `kCivPowerCamouflage`, `kCivPowerParatroopers` (rust/sim/tech_consts.h)
const POWER_INSURANCE: i32 = 45;
const POWER_CAMOUFLAGE: i32 = 49;
const POWER_PARATROOPERS: i32 = 52;

/// `gCivPowersManager.HasPower(unit's player, id)`
pub(crate) fn has_power(unit: u64, id: i32) -> bool {
    super::player_civ::power_in(super::player_units::Roster::OwnerOf(unit), id)
}

/// `gUnitSetManager.GetSet(GetPowerRecord(kCivPowerCamouflage)->mUnitSet)`
fn camouflage_set(missing: usize) -> u64 {
    crate::units::uu_cases::power_set(POWER_CAMOUFLAGE, missing)
}

/// Camouflage can outlast a cloak aura. Visibility is sampled before
/// restoring the class default, but the tile is resolved after the chain.
fn restore_cloak(unit: u64) {
    if has_power(unit, POWER_CAMOUFLAGE)
        && crate::units::rec::with_unit_and_class(unit, |world, unit, class| {
            let Some(power) = world.tech().civ.power(POWER_CAMOUFLAGE) else { return false };
            let index = power.mUnitSet as u32 as usize;
            let cx = &unit.complex;
            crate::tech::area_effect::camouflage_active(
                crate::units::script::command_kind(world, cx.mCommand) == 5000,
                cx.mCamouflageTimer,
                cx.mU32C > 0,
            ) && crate::app::unit_sets::contains_in(world, index, class.map_or(0, |c| c.fields.mUnitType))
        })
        .unwrap_or(false)
    {
        return;
    }
    let (visible, cloakable) = crate::units::rec::with_unit_and_class(unit, |world, unit, class| {
        (crate::units::uu_reads::cloaked_from_viewer(world, unit), class.is_some_and(|c| c.fields.mIsCloakable))
    })
    .unwrap_or_default();
    crate::units::player_rest::game::CloakChange::Cloakable(cloakable).apply(unit);
    if visible {
        move_unit(unit, Movement::Show);
    }
}

/// the world table's row: `GetLongValue`, `GetLongValue2` (`unsigned long`s), `GetFloatValue`, `GetFloatValue2`
pub(crate) fn world_long(row: u32) -> u32 {
    ee_data::tables::ee_data_world_entry(row).mLongValue as u32
}
fn world_long2(row: u32) -> u32 {
    ee_data::tables::ee_data_world_entry(row).mLongValue2 as u32
}
pub(crate) fn world_float(row: u32) -> f32 {
    ee_data::tables::ee_data_world_entry(row).mFloatValue
}
use ee_data::world_constants::EEWorldConstant as W;

/// `&gContinentManager.mRecord` (astar world_view.rs: its registered record)
pub(crate) fn cm() -> &'static crate::astar::cm::EeAStarCmRecord {
    crate::astar::world_view::registered()
}

use crate::astar::cm_unit::PATH_NON_SPACE;
use crate::world::preload::MediaPost;

pub(super) enum UnitMedia {
    Class { load: bool },
    LoadTechnology(i32),
    UnloadTechnology,
}

impl UnitMedia {
    /// Resolve the media and the owning player together, then release the
    /// unit before posting to the preloader. Ownerless records use player 0.
    pub(super) fn post(self, unit: u64) {
        let (assets, message, player, value) = super::player_units::UnitQuery::Unit(unit)
            .read(|world, key| {
                let record = world.units().get_by_handle(key);
                let player = record
                    .and_then(|u| u.rts.mPlayer)
                    .and_then(|id| crate::world::PlayerView::from_slot_in(world, id))
                    .map_or(0, |p| p.player().raw_id() as i32);
                let (message, value) = match self {
                    Self::Class { load } => {
                        let class = record.and_then(|u| u.unit.mUnitClass).and_then(|id| world.class(id));
                        (MediaPost::class(load), class.map_or(0, |c| c.fields.mUnitType as i32))
                    }
                    Self::LoadTechnology(technology) => (MediaPost::LoadTechnology, technology),
                    Self::UnloadTechnology => {
                        (MediaPost::UnloadTechnology, record.map_or(0, |u| u.complex.mCurrentResearch))
                    }
                };
                (world.shared.clone(), message, player, value)
            })
            .expect("unit media requires an installed simulation");
        assets.preload.post_media(message, player, value);
    }
}

/// `gUserInterface->PostIconBarOnce()` (the 0x424 post)
pub(super) fn post_424(owner: &crate::world::game_hooks::SharedWorld) {
    if let Some(ui) = owner.ui.current() {
        ui.icon_bar_once();
    }
}

fn current_order(unit: u64, kind: K) -> u64 {
    super::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
        let goal = target.current_goal();
        if goal.is_kind(kind) {
            goal.handle
        } else {
            0
        }
    })
}

pub(super) fn calamity_goal(unit: u64) -> u64 {
    current_order(unit, K::kGoalCastCalamity)
}

use crate::unit_ids::EEUnitGoalKind as K;
use crate::units::goal_calls;

/// Plan each model change from a single snapshot. Resolving a graphic against
/// the shared graphics catalog and releasing the old model happen afterwards.
#[derive(Clone, Copy)]
enum ModelSource {
    Scaled(u64),
    Animation,
    Part(u64, usize),
    Graphic(u64),
    Foundation,
}

enum ModelAsset {
    Direct(u64),
    Part(u64, usize),
    Main(u64),
}

impl super::cu_records::RecordQuery for ModelSource {
    type Value = Option<(
        crate::ids::UnitId,
        Option<crate::geom::model_handle::ModelHandle>,
        ModelAsset,
        std::sync::Arc<crate::world::game_hooks::SharedWorld>,
    )>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let id = world.units().id_of_handle(unit)?;
        let u = world.units().get(id)?;
        let class = || world.class(u.unit.mUnitClass?);
        let asset = match self {
            Self::Scaled(raw) => ModelAsset::Direct(raw),
            Self::Animation => ModelAsset::Part(
                super::uu_body::linked_graphic(world, u, class()).raw() as u64,
                u.complex.mAnimation as usize,
            ),
            Self::Part(graphic, part) => ModelAsset::Part(graphic, part),
            Self::Graphic(graphic) => ModelAsset::Part(graphic, u.complex.mAnimation as usize),
            Self::Foundation => {
                ModelAsset::Main(super::uu_body::foundation_graphic(world, u.rts.mPlayer, class()).raw() as u64)
            }
        };
        Some((id, u.physical_model.model, asset, world.shared.clone()))
    }
}
impl ModelSource {
    fn place(self, unit: u64, change: ModelChange) {
        use super::cu_records::RecordQuery;
        let Some((id, cur, asset, assets)) = self.live(unit) else { return };
        let model = match asset {
            ModelAsset::Main(graphic) => assets.graphics.main(graphic),
            ModelAsset::Part(graphic, part) => assets.graphics.model(graphic, part),
            ModelAsset::Direct(raw) => crate::geom::model_handle::ModelHandle::from_raw(raw),
        };
        // Revalidate the generation after collision cleanup and publish the
        // model together with its frame or scale.
        let placement = crate::units::cu_small::ModelPlacement::replace(&assets.models, cur, model);
        UnitStep::live(unit, |step| change.install(step, id, placement));
    }
}
/// Mutate only after the influence lookup releases the World and table view.
pub(super) fn update_influence(unit: u64, change: crate::cp::influence::InfluenceChange) {
    use crate::world::unit_arrays::mut_at;
    if let Some((table, movement)) = change.prepare(unit) {
        // SAFETY: the loaded world's influence table is exclusively updated by the simulation thread.
        movement.apply(unsafe { mut_at(table) });
    }
}

/// Only queue media after releasing the owner and class records.
pub(super) fn unit_media(unit: u64, load: bool, background: bool) {
    if background {
        UnitMedia::Class { load }.post(unit);
    } else {
        use crate::units::upgrade_media::{EE_UNITS_UPGRADE_MEDIA_LOAD, EE_UNITS_UPGRADE_MEDIA_UNLOAD};
        unit_class_media(unit, if load { EE_UNITS_UPGRADE_MEDIA_LOAD } else { EE_UNITS_UPGRADE_MEDIA_UNLOAD });
    }
}

/// `EEMap::IsEdgeTile(x, y)` of the world's map (the record's edge sums)
pub(crate) fn is_edge_tile(x: i32, y: i32) -> bool {
    let Some(m) = crate::units::rec::MapSource::Active(0).read(|_, m| m.rts) else {
        return false;
    };
    crate::terrain::ground::is_edge_tile(&m, x, y)
}

/// Placement reads the player's upgrade for the class's actual unit type.
/// Missing classes fall back to sound slot zero but never supply a scale.
pub(super) struct PlacementUpgrade {
    pub(super) origin: Option<[i64; 2]>,
    creation_sound: Option<audio::Cue>,
}

pub(super) enum Placement {
    Origin(i32, [f32; 2]),
    Finish(crate::units::uh_body::Creation),
}

pub(super) fn placement_upgrade(world: &crate::World, player: i64, phase: Placement) -> PlacementUpgrade {
    use crate::units::uh_body::Creation;
    let view = crate::world::WorldView::from_world(world);
    let local = matches!(phase, Placement::Finish(_))
        && player == i64::from(view.as_ref().and_then(|w| w.current_player()).map_or(0, |p| p.rts().get().mPlayerID));
    let (unit_type, center) = match phase {
        Placement::Origin(kind, center) => (kind, Some(center)),
        Placement::Finish(Creation::Unit { kind, .. }) => (kind, None),
        Placement::Finish(Creation::Building(unit)) => {
            let creation_sound = if local {
                crate::units::rec::unit_in(world, unit)
                    .and_then(|u| world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)))
                    .map_or(0, |u| u.links.mCreationSound.raw() as u64)
            } else {
                0
            };
            return PlacementUpgrade { origin: None, creation_sound: Some(audio::Cue::new(world, creation_sound)) };
        }
    };
    let player = view.as_ref().and_then(|w| w.player(player as usize));
    let class = world.unit_classes().at(unit_type as usize);
    let slot = class.map_or(0, |k| k.fields.mUnitType as usize);
    let upgrade = player
        .as_ref()
        .and_then(|p| world.player_by_handle(p.handle()))
        .and_then(|p| p.objects.upgrades.get(slot))
        .and_then(|&id| world.upgrade(id));
    let origin = center.and_then(|point| {
        let map = view?.map()?;
        let scale = class.and(upgrade).map_or(0., |u| u.fields.mScale);
        crate::units::hack::building_origin(point, scale, |x, y| map.tile(x, y).is_some())
    });
    let creation_sound = player.map(|_| upgrade.filter(|_| local).map_or(0, |u| u.links.mCreationSound.raw() as u64));
    PlacementUpgrade { origin, creation_sound: creation_sound.map(|id| audio::Cue::new(world, id)) }
}

impl crate::units::uh_body::PlacementServices for crate::units::uh_body::game::UhGame<'_> {
    fn finish_placement(&mut self, source: crate::units::uh_body::Creation, player: i64) {
        let cue = self
            .0
            .update(|w| {
                if let crate::units::uh_body::Creation::Unit { handle, .. } = source {
                    crate::units::uc_body::ready_placed_unit(w, handle);
                }
                placement_upgrade(w, player, Placement::Finish(source))
            })
            .creation_sound
            .expect("live player");
        if cue.handle != 0 {
            cue.play(Playback::DefaultVolume);
        }
    }
    fn can_cast_at(&mut self, unit: u32, class: u64, point: [i32; 2], target: u32) -> i32 {
        use crate::units::ffi::UnitLookup;
        let cast = self.0.inspect(|world| {
            // Resolve both IDs through the reload-aware registry, including
            // its sentinel handling for an absent caster or target.
            let [caster, target] = [unit, target].map(|id| world.unit_ids.resolve(id, UnitLookup::Live) as u64);
            crate::tech::calamity_cast_world::Cast::prepare(world, [class, caster, target])
        });
        cast.map_or(1, |cast| cast.check(&[0.; 3], point.map(|v| v as u32), true))
    }
}

/// Gather goals count only on the pursuer walk, which also excludes launchers.
pub(crate) fn pursuing(candidate: u64, target: u64, include_gather: bool) -> bool {
    super::unit_queries::UnitQueries { unit: candidate, class: 0 }.inspect_target(|query| {
        let Some(unit) = query.unit() else { return false };
        if include_gather && unit.complex.mLauncherClass.is_some() {
            return false;
        }
        let goal = query.current_goal();
        if goal.is_kind(K::kGoalAttackUnit) {
            let attacked = match goal.record.map(|g| &g.state) {
                Some(crate::world::GoalKind::AttackUnit(attack)) => attack.target,
                _ => 0,
            };
            return super::rec::UnitKey::ComplexOf(attacked).resolve(query.world).map_or(0, |(_, u)| u.as_handle())
                == target;
        }
        include_gather && goal.is_kind(K::kGoalGather) && goal.gather_resource() == target
    })
}

pub(super) fn deposit_resource(container: u64, carrier: u64, amount: i32, carried: i32, near: bool, bonus: f32) {
    let (player, res_type, stream) =
        super::unit_queries::UnitQueries { unit: carrier, class: 0 }.inspect_target(|target| {
            let player = super::player_units::Roster::OwnerOf(container).resolve(target.world);
            (
                player,
                target.unit().map_or(0, |u| u.unit.mResourceType),
                target.world.shared.recording.utilities.existing(),
            )
        });
    super::uu_note::event(stream, [amount, i32::from(near), 3]);
    crate::units::player_kind::ee_units_player_add_resource(p(player), res_type as i32, amount);
    let traced = crate::units::player::with_player(player, |pl| {
        (pl.is_computer() && crate::ai::personality::trace_on(pl.ai_session()))
            .then(|| (pl.raw_id(), pl.ai_session().clone()))
    })
    .flatten();
    if let Some((pid, session)) = traced {
        if session.switches().experiment(u64::from(pid), "deposits") {
            let (b_id, b_cls, a_id, now) =
                super::unit_queries::UnitQueries { unit: carrier, class: 0 }.inspect_target(|target| {
                    let unit = target.unit();
                    let class = unit.and_then(|u| target.world.class(u.unit.mUnitClass?));
                    let store = crate::units::rec::unit_in(target.world, container);
                    let now = target.world.shared.clock.snapshot().map_or(0, |p| p.mGameTime);
                    (
                        unit.map_or(0, |u| u.rts.mUnitID),
                        class.map_or(0, |c| c.fields.mUnitType),
                        store.map_or(0, |u| u.rts.mUnitID),
                        now,
                    )
                });
            let msg = format!(
                "unit={} cls={} res={} carried={} amount={} bonus={:.3} store={} t={}",
                b_id,
                b_cls,
                res_type,
                carried,
                amount,
                f64::from(bonus),
                a_id,
                i64::from(now),
            );
            crate::ai::trace_line::trace_out(
                crate::ai::CpHandle::from_ptr(p(player)),
                None,
                b"deposit",
                msg.as_bytes(),
            );
        }
    }
}

impl crate::units::cu_body::UnitActions for crate::units::cu_body::game::Game {
    fn set_scaled_model(&mut self, unit: u64, model: u64) {
        ModelSource::Scaled(model).place(unit, ModelChange::Scaled);
    }
    fn dereference_sound(&mut self, unit: u64) {
        let audio = audio::PlaybackSource.live(unit);
        if let Some(id) = audio.current {
            audio.catalog.release(id);
        }
    }
    fn reference_sound(&mut self, unit: u64) {
        let audio = audio::PlaybackSource.live(unit);
        if let Some(id) = audio.current {
            audio.catalog.retain(id);
        }
    }
    fn stop_sound(&mut self, unit: u64, unless_looping: bool) {
        if let Some(node) = audio::PlaybackSource.live(unit).voice() {
            node.stop(unless_looping && !node.looping());
        }
    }
    fn play_frame_sound(&mut self, unit: u64, sound: u64, parameters: &mut [f32; 4]) {
        let audio = audio::PlaybackSource.live(unit);
        let node = audio.catalog.referenced(sound as usize, [parameters[0], parameters[1], parameters[2]]);
        crate::units::cu_small::set_sound(self, unit, crate::ids::SoundInstanceHandle::opt_u64(node));
    }
    fn affecting_removed_from(&mut self, unit: u64, index: usize) {
        let cloak = super::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
            let u = target.unit().expect("live effect owner");
            let item = u.complex.mAffectingAreaEffects.items()[index];
            crate::tech::area_effect::affects_cloak(&target.world.shared.areas.fields(item.raw()))
        });
        if cloak {
            restore_cloak(unit);
        }
    }
    fn affecting_checksum(&mut self, unit: u64, index: usize) -> i32 {
        super::cu_records::AreaChecksum(crate::tech::area_effect::UnitEffectList::Affecting, index).live(unit)
    }
    fn area_effect_checksum(&mut self, unit: u64, index: usize) -> i32 {
        super::cu_records::AreaChecksum(crate::tech::area_effect::UnitEffectList::Generated, index).live(unit)
    }
    fn unit_stats_reset(&mut self, other: u64, series: i64) {
        crate::units::player_stats::series(crate::units::player_units::Roster::OwnerOf(other), series as i32).raise(1);
    }
    fn unit_stats_lower(&mut self, other: u64, series: i32) {
        crate::units::player_stats::series(crate::units::player_units::Roster::OwnerOf(other), series).lower(1);
    }
    fn take_over_load(&mut self, unit: u64, other: u64) {
        crate::units::uu_body::game::take_over_load(unit, other);
    }
    fn create_remains_unit(&mut self, unit: u64) {
        crate::units::uc_create::create_remains_unit(
            &mut crate::units::uc_body::game::Game::default(),
            crate::units::rec::unit_class_handle(unit),
            unit,
        );
    }
    fn ignore_target(&mut self, unit: u64, target: u64) {
        crate::combat::cg_context::with_stored_query(unit, 0, |h| crate::combat::world::ignore_target(h, unit, target));
    }
    fn target_ignored(&mut self, unit: u64, target: u64, check_location: bool) -> bool {
        crate::combat::cg_context::with_stored_query(unit, 0, |h| {
            crate::combat::world::is_target_ignored(h, unit, target, check_location)
        })
    }
    fn capture_ignored(&mut self, unit: u64, target: u64, ignored: bool, check_location: bool) {
        use crate::combat::cg_query::{cgq_capture_ignored, EE_COMBAT_XR_IS_IGNORED};
        cgq_capture_ignored(EE_COMBAT_XR_IS_IGNORED, unit, target, i32::from(ignored), u32::from(check_location));
    }
    fn can_get_to(&mut self, unit: u64, tile: (i64, i64)) -> bool {
        let (x, y) = tile;
        crate::astar::cm_unit::ee_astar_cm_can_get_to(unit, x as i32, y as i32)
    }
    fn tile_continent_non_space(&mut self, x: i64, y: i64) -> u16 {
        cm().region_id(x as i32, y as i32, PATH_NON_SPACE)
    }
    fn release_gatherer(&mut self, unit: u64) -> Option<u64> {
        let resource = super::step::UnitStep::live(unit, |step| step.release_resource())?;
        Some(if resource == 0 {
            0
        } else {
            crate::units::uu_body::waiting_gatherer(&mut crate::units::uu_body::game::host(), resource)
        })
    }
    fn append_goal_copy(&mut self, unit: u64, entry: crate::units::goals::QueueEntry) {
        crate::units::goals::append_copy(unit, entry);
    }
    fn queue_goal(&mut self, unit: u64, entry: (u64, i64)) {
        let (goal, queue) = entry;
        crate::units::goals::ee_units_unit_queue_goal(unit, goal, queue as u32);
    }
    fn next_waypoint_point(&mut self, unit: u64, point: &mut [f32; 4]) {
        point[..3].fill(0.0);
        if let Some((start, _)) = crate::units::waypoints::with_list(unit, |w| w.path_start()).flatten() {
            point[..3].copy_from_slice(&start);
        }
    }
    fn set_goal(&mut self, unit: u64, goal: u64, options: (bool, i64)) {
        let (keep, queue) = options;
        crate::units::goals::ee_units_unit_set_goal(unit, goal, keep, queue as i32);
    }
    fn flee_goal(&mut self, unit: u64, point: &mut [f32; 4]) {
        let goal = goal_calls::ee_units_goal_new_location(true, point[0], point[1], 0.0, true, false, 0.0, false, 0);
        crate::units::goals::ee_units_unit_set_goal(unit, goal, false, 0);
    }
    fn new_location_goal(&mut self, point: [f32; 2]) -> u64 {
        goal_calls::ee_units_goal_new_location(false, point[0], point[1], 0.0, true, false, 0.0, false, 0) as u64
    }
    fn ground_target(&mut self, target: u64, vertical: bool) -> f32 {
        let t = crate::combat::goal_objects::ee_combat_ground_target_point(target);
        if vertical {
            t.y
        } else {
            t.x
        }
    }
    fn goal_replace(&mut self, unit: u64, goal: u64, replacement: (u64, u64)) {
        let (old, new) = replacement;
        goal_calls::ee_units_goal_call3(
            crate::units::rust_goal::GoalAction::ReplaceUnit,
            goal,
            (old, new),
            [unit as i64, 0, 0],
        );
    }
    fn goal_checksum(&mut self, unit: u64, slot: (usize, usize)) -> i32 {
        let (queue, index) = slot;
        let g = crate::units::goals::with_queue(unit, queue, |q| q.goal(index)).flatten().unwrap_or(0);
        invoke(g, crate::units::rust_goal::GoalAction::Checksum, (0, 0)) as i32
    }
    fn move_sight_circle(&mut self, unit: u64, path: &mut [f32; 4]) {
        let (player, radius) = super::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
            let Some(view) = target.view() else { return (0, 0.0) };
            let player = view.player_in(target.world).map_or(0, |p| p.handle());
            (player, crate::units::unit_geom::line_of_sight(&view))
        });
        use crate::units::tile_sight_host as ts;
        ts::with_player(player, |game| {
            ts::circle(
                game,
                crate::app::sight_capture::Sight::CircleMove,
                player,
                [path[0], path[1], path[2], path[3], radius],
            )
        });
    }
    fn show_on_minimap(&mut self, unit: u64) {
        move_unit(unit, Movement::Show);
    }
    fn start_gathering(&mut self, unit: u64, resource: u64) {
        super::step::UnitStep::live(unit, |worker| worker.acquire_resource(resource));
    }
    fn unload_buttons(&mut self, unit: u64) {
        unit_class_media(unit, crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS);
    }
    fn load_buttons(&mut self, unit: u64) {
        unit_class_media(unit, crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS);
    }
    fn part_load_buttons(&mut self, part: u64) {
        unit_class_media(part, crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS);
    }
    fn set_animation_model(&mut self, unit: u64, frame: u32) {
        ModelSource::Animation.place(unit, ModelChange::Frame(frame));
    }
    fn set_part_model(&mut self, unit: u64, graphic_part: (u64, i64), frame: u32, paused: bool) {
        let (graphic, part) = graphic_part;
        ModelSource::Part(graphic, part as usize).place(unit, ModelChange::Animation { frame, paused });
    }
    fn model_sound1(&mut self, graphic: &super::cu_body::AnimationModel, part: i64) -> u64 {
        graphic.assets.graphics.part(graphic.handle, part as usize, crate::geom::graphic::Tags::Count).sounds[0] as u64
    }
    fn model_sound2(&mut self, graphic: &super::cu_body::AnimationModel, part: i64) -> u64 {
        graphic.assets.graphics.part(graphic.handle, part as usize, crate::geom::graphic::Tags::Count).sounds[1] as u64
    }
    fn set_foundation_model(&mut self, unit: u64) {
        ModelSource::Foundation.place(unit, ModelChange::Placement);
    }
    fn set_graphic_model(&mut self, unit: u64, graphic: u64) {
        ModelSource::Graphic(graphic).place(unit, ModelChange::Placement);
    }
    fn clear_effects(&mut self, unit: u64, list: crate::tech::area_effect::UnitEffectList) {
        let links = list.live(unit).expect("live effect owner");
        if links.items.is_empty() {
            return;
        }
        // Destructors can inspect the complete list. Re-resolve the unit after the final release.
        links.release();
        UnitStep::live(unit, |step| {
            UnitEdit::ClearReleasedEffects(list).apply_in(step.world, unit);
        });
    }
    fn set_height_at_point(&mut self, unit: u64, point: [f32; 3]) {
        let height = crate::units::ucn_noted::ee_units_ucn_height_at(
            crate::units::rec::unit_class_handle(unit),
            unit,
            point[0],
            point[1],
            point[2],
        );
        UnitStep::live(unit, |step| {
            UnitEdit::Height(height).apply_in(step.world, unit);
        });
    }
    fn start_fanaticism(&mut self, unit: u64) {
        let duration = world_long(W::kWorldFanaticism as u32);
        UnitStep::live(unit, |step| {
            let time = step.world.shared.clock.snapshot().map_or(0, |p| p.mGameTime as u32);
            let until = time.wrapping_add(duration);
            UnitEdit::Cloaked(until).apply_in(step.world, unit);
        });
    }
    fn initialize_collision(&mut self, unit: u64, class: u64) {
        use crate::unit_ids::{EEUnitFamily, EEUnitMovementFlag, EEUnitTypeID};
        UnitStep::live(unit, |step| {
            let Some(id) = step.key else { return };
            let class = if class == 0 {
                step.world.units().get(id).and_then(|u| step.world.class(u.unit.mUnitClass?))
            } else {
                step.world.unit_classes().by_handle(class)
            };
            let Some(k) = class.map(|c| &c.fields) else { return };
            let air = k.mDomains & EEUnitMovementFlag::kMovementAir as u8 != 0;
            let collidable = k.mIsCollidable
                && (!air || crate::units::cls_dispatch::flies_over(k.mCategory as usize, k.mDomains))
                && !k.mIsProjectile
                && k.mUnitType != EEUnitTypeID::kUnitTypeWaypoint as u32;
            let hideable = (!air && !k.mIsObstacle && !k.mIsProjectile && k.mMaxVelocity > 0.0)
                || k.mFamily == EEUnitFamily::kUnitFamilyAABuilding as u32;
            if let Some(unit) = step.world.units_mut().get_mut(id) {
                unit.complex.mIsCollidable = i32::from(collidable);
                unit.complex.mCanBeHidden = hideable;
            }
        });
    }

    fn world_can_reach(&mut self, unit: u64, target: u64) -> bool {
        crate::combat::cg_context::with_stored_query(unit, 0, |h| crate::combat::world::can_reach_unit(h, unit, target))
    }
    fn world_bordering(&mut self, unit: u64, target: u64) -> bool {
        crate::combat::cg_context::with_stored_query(unit, 0, |h| {
            crate::combat::world::on_tile_bordering(h, unit, target)
        })
    }

    fn has_camouflage(&mut self, unit: u64) -> bool {
        has_power(unit, POWER_CAMOUFLAGE)
    }
    fn camouflage_set(&mut self, _unit: u64) -> u64 {
        camouflage_set(0)
    }

    fn model(&mut self, unit: u64) -> super::cu_body::AnimationModel {
        let model = unit_model_state(unit);
        super::cu_body::AnimationModel { handle: model.handle, assets: model.assets }
    }
    fn has_insurance(&mut self, unit: u64) -> bool {
        has_power(unit, POWER_INSURANCE)
    }
    fn has_paratroopers(&mut self, unit: u64) -> bool {
        has_power(unit, POWER_PARATROOPERS)
    }
    fn camouflage_timing2(&mut self, _unit: u64) -> u32 {
        world_long2(W::kWorldCamouflageTiming as u32)
    }
    fn camouflage_timing(&mut self, _unit: u64) -> u32 {
        world_long(W::kWorldCamouflageTiming as u32)
    }
    fn reset_statistics(&mut self, unit: u64, series: i64) {
        crate::units::player_stats::series(crate::units::player_units::Roster::OwnerOf(unit), series as i32).raise(1);
    }
    fn lower_statistics(&mut self, unit: u64, series: i32) {
        crate::units::player_stats::series(crate::units::player_units::Roster::OwnerOf(unit), series).lower(1);
    }
    fn notice_if_selected(&mut self, unit: u64, passenger: u64) {
        if let Some(owner) = super::player_units::UnitQuery::Unit(unit).selected_panel_for(passenger) {
            post_424(&owner);
        }
    }
    fn post_unload_technology(&mut self, unit: u64) {
        UnitMedia::UnloadTechnology.post(unit);
    }
    fn post_load_technology(&mut self, unit: u64, technology: i64) {
        UnitMedia::LoadTechnology(technology as i32).post(unit);
    }
    fn fanaticism_cost(&mut self, _unit: u64) -> f32 {
        ee_data::tables::ee_data_world_entry(W::kWorldFanaticism as u32).mFloatValue
    }
    fn reload_range(&mut self, _unit: u64) -> (f32, f32) {
        let row = ee_data::tables::ee_data_world_entry(W::kWorldReloadTimeRandomRange as u32);
        (row.mFloatValue, row.mFloatValue2)
    }
    fn unload_failed_text(&mut self, unit: u64) -> i32 {
        crate::units::cls_dispatch::unload_failed_text(crate::units::cu_fwd_view::transport_class(unit))
    }
    fn capture_ignore(&mut self, unit: u64, target: u64) {
        crate::combat::cg_query::cgq_capture_ignored(crate::combat::cg_query::EE_COMBAT_XR_IGNORE, unit, target, 0, 0);
    }
    fn continent_non_space(&mut self, unit: u64) -> u16 {
        cm().unit_region_id(unit, PATH_NON_SPACE)
    }
    fn is_space_map(&mut self, _unit: u64) -> bool {
        is_space_map()
    }
    fn add_event(&mut self, unit: u64, event: i32) {
        crate::units::player_events::UnitAlert::Text(event).post(unit);
    }
    fn goal_queue_clear(&mut self, unit: u64, index: usize) {
        crate::units::goals::clear_queue(unit, index);
    }
    fn queue_pop_front_goal(&mut self, unit: u64, index: usize) {
        crate::units::goals::pop_delete_queue(unit, index, true);
    }
    fn waypoint_count(&mut self, unit: u64) -> usize {
        crate::units::waypoints::with_list(unit, |w| w.len()).unwrap_or(0)
    }
    fn attack_goal_of(&mut self, _unit: u64, other: u64) -> u64 {
        current_order(other, K::kGoalAttackUnit)
    }
    fn attack_target_is_this(&mut self, unit: u64, attack: u64) -> bool {
        crate::combat::goal_attack::ee_combat_attack_of(attack).target == unit
    }
    fn ground_goal_of(&mut self, _unit: u64, other: u64) -> u64 {
        current_order(other, K::kGoalAttackGround)
    }
    fn gather_goal(&mut self, unit: u64) -> u64 {
        current_order(unit, K::kGoalGather)
    }
    fn find_gather_spot(&mut self, unit: u64, goal: u64) -> bool {
        invoke(goal, crate::units::rust_goal::GoalAction::GatherFindSpot, (unit, 0)) != 0
    }
    fn set_unload_transport(&mut self, unit: u64, goal: u64) {
        invoke(
            goal_cast(goal, K::kGoalUnloadTransport),
            crate::units::rust_goal::GoalAction::UnloadSetTransport,
            (unit, 0),
        );
    }
    fn goal_clone(&mut self, _unit: u64, goal: u64) -> u64 {
        crate::units::goal_obj::clone_unit_order(goal)
    }
    fn goal_suits(&mut self, unit: u64, goal: u64) -> bool {
        invoke(goal, crate::units::rust_goal::GoalAction::Suits, (unit, 0)) != 0
    }
    fn goal_start(&mut self, unit: u64, goal: u64) {
        invoke(goal, crate::units::rust_goal::GoalAction::Start, (unit, 0));
    }
    fn abandon_goal(&mut self, unit: u64, index: usize) {
        let g = crate::units::goals::with_queue(unit, 0, |q| q.goal(index)).flatten().unwrap_or(0);
        invoke(g, crate::units::rust_goal::GoalAction::Abandon, (unit, 0));
    }
    fn queue_abandon_front(&mut self, unit: u64, index: usize) {
        let g = crate::units::goals::with_queue(unit, index, |q| q.goal(0)).flatten().unwrap_or(0);
        invoke(g, crate::units::rust_goal::GoalAction::Abandon, (unit, 0));
    }
    fn sight_ready(&mut self, unit: u64) -> bool {
        crate::units::uu_cases::sight_ready(unit) != 0
    }
    fn install_area_effect(&mut self, unit: u64, template: super::cu_body::AreaTemplate) {
        let records = template.records;
        let effect = records
            .create(template.index, crate::ids::AreaOwnerHandle::from_raw(unit as usize), template.variant)
            .expect("live area effect");
        records.effects.retain(effect.raw());
        UnitStep::live(unit, |step| {
            UnitEdit::AddGeneratedEffect(effect).apply_in(step.world, unit);
        });
        records.release(effect);
    }
    fn unit_model_parts(&mut self, _unit: u64, other: u64) -> usize {
        let model = unit_model_state(other);
        model.assets.graphics.turret_count(model.handle)
    }
    fn graphic_num_parts(&mut self, _unit: u64, other: &super::cu_body::AnimationModel) -> usize {
        other.assets.graphics.turret_count(other.handle)
    }
}
