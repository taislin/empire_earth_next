//! Civilization builder actions backed by the world form, player and technology records.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' `u32` stay)
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;

use crate::screens::uit_globals::sound_manager;
use ee_sim::tech::area_records::AreaRecords;

use super::hud_views::dispatch;
use crate::gamecpp::records::{read_unit, read_unit_in, try_with_unit, UnitKey};
use ee_audio::sound::managerobj::{ee_sound_manager_load, ee_sound_manager_play, ee_sound_manager_unload};
use ee_base::math::types::Ge2DPoint;
use ee_net::net::ffi_comms::EeNetCommsField;
use ee_sim::ids::{AreaOwnerHandle, AreaTemplateHandle};
use ee_sim::units::player_lists;
use ee_sim::world::player_fields::EeUnitsPlayerSaved;

use crate::civilization::EeGameCivFields;
use crate::screens::game_cpp::{AreaFfi, EeScreensShimText};

/// A text handed in (the bytes of the call).
fn text(t: EeScreensShimText<'_>) -> &[u8] {
    t.bytes()
}

// ---- EECivilizationBuilder.cpp's builder host (civ_host.rs)

/// The physics thread blinks the options button only in the main game.
pub(crate) fn current_form_is_main_game() -> bool {
    super::world_form::get(super::world_stack::current_form_ptr())
        .is_some_and(|form| form.id() == crate::iced_ui::FORM_MAIN_GAME)
}

// ---- the builder's list box (EECBUIListBox: a UILBString, its lines and selection the Rust list's; civ_host.rs's
// list ops)

// ---- the list's constructor and copy (EECBUIListBox.cpp's: hud_bodies.rs)

// ---- the world's players and units through ee_sim's views (the builder's, the civilization capture's, the area
// effects' hosts: the simulation or UI thread inside a call from C++, which holds the world)

/// The published player at this index, including players staged for loading.
fn player_handle(index: i64) -> usize {
    let Ok(index) = usize::try_from(index) else { return 0 };
    dispatch(|screen| screen.live.and_then(|w| w.player(index)).map_or(0, |p| p.handle() as usize))
}

fn current_player_handle() -> usize {
    dispatch(|screen| screen.live.and_then(|w| w.current_player()).map_or(0, |p| p.handle() as usize))
}

/// The save reader normalizes each flag to a Rust bool. Copy the requested value
/// before the player view expires, using the original fallback for an empty slot.
fn read_current_saved<R: Default>(read: impl FnOnce(&EeUnitsPlayerSaved) -> R) -> R {
    dispatch(|screen| screen.live.and_then(|w| w.current_player()).map(|p| read(&p.player().saved)).unwrap_or_default())
}

/// `gWorld.GetCurrentPlayer()`.
pub(crate) fn cbh_current_player() -> usize {
    current_player_handle()
}

/// `(unsigned char)gWorld.mCurrentPlayer`.
pub(crate) fn cbh_player_id() -> u8 {
    super::hud_views::current_player_index() as u8
}

/// `gWorld.mNumPlayers`.
pub(crate) fn cbh_num_players() -> u32 {
    dispatch(|screen| screen.live.map_or(0, |w| w.num_players() as u32))
}

/// `gWorld.GetCurrentPlayer()->mCivilizationChosen`.
pub(crate) fn cbh_civ_chosen() -> bool {
    read_current_saved(|saved| saved.mCivilizationChosen)
}

/// `gWorld.GetCurrentPlayer()->mCivilizationLocked`.
pub(crate) fn cbh_civ_locked() -> bool {
    read_current_saved(|saved| saved.mCivilizationLocked)
}

/// `gWorld.GetCurrentPlayer()->mCivilizationChosen = value`.
pub(crate) fn cbh_set_civ_chosen(value: bool) {
    ee_sim::world::player_fields::with_player_fields_mut(current_player_handle() as u64, |saved, _| {
        saved.mCivilizationChosen = value;
    });
}

/// `gWorld.GetCurrentPlayer()->mCivilizationLocked = value`.
pub(crate) fn cbh_set_civ_locked(value: bool) {
    ee_sim::world::player_fields::with_player_fields_mut(current_player_handle() as u64, |saved, _| {
        saved.mCivilizationLocked = value;
    });
}

/// `gWorld.mPlayers[index]` (the civilization capture's).
pub(crate) fn civc_player(index: i64) -> usize {
    player_handle(index)
}

/// `gWorld.mNumPlayers` (the area effects' capture).
pub(crate) fn aec_num_players() -> u64 {
    cbh_num_players() as u64
}

/// `gWorld.mPlayers[index]`.
pub(crate) fn aec_player(index: u64) -> usize {
    player_handle(index as i64)
}

/// `unit->mNext`.
pub(crate) fn aec_next_unit(unit: usize) -> usize {
    crate::gamecpp::records::unit_next(unit)
}

/// `((EEComplexUnit*)unit)->mIsCloakable`.
pub(crate) fn aec_cloakable(unit: usize) -> bool {
    try_with_unit(unit, |u| u.complex.mIsCloakable).unwrap_or(false)
}

/// `((EEComplexUnit*)unit)->mIsCloaked`.
pub(crate) fn aec_cloaked(unit: usize) -> bool {
    try_with_unit(unit, |u| u.complex.mIsCloaked).unwrap_or(false)
}

/// `gWorld.mPlayers[player]->mFirstUnit` (the civilization manager's host).
pub(crate) fn civh_first_unit(player: i32) -> usize {
    dispatch(|screen| {
        let Some(owner) = screen.owner else { return 0 };
        screen
            .live
            .and_then(|w| w.player(player as usize))
            .and_then(|p| {
                let head = p.player().objects.mFirstUnit.raw();
                read_unit_in(owner, UnitKey::Handle(head), |_, unit| Some(unit.as_handle() as usize))
            })
            .unwrap_or_default()
    })
}

/// Recompute the player's area effects after changing its civilization.
pub(crate) fn civh_recompute_area_effects(player: i32) {
    ee_sim::units::uu_body::recompute_area_effects(player_handle(player as i64) as u64);
}

/// Record the sound among this player's loaded media.
pub(crate) fn civh_add_sound(player: i32, sound: usize) {
    player_lists::player_op(
        player_handle(player as i64) as u64,
        player_lists::PlayerList::Media,
        player_lists::ListOp::Add(sound as u64),
    );
}

/// `unit->mNext`.
pub(crate) fn civh_next_unit(unit: usize) -> usize {
    aec_next_unit(unit)
}

/// `unit->mUnitClass->mUnitType`.
pub(crate) fn civh_unit_type(unit: usize) -> u64 {
    crate::gamecpp::records::try_with_unit_class(unit, |c| c.fields.mUnitType as u64).unwrap_or(0)
}

// the area effects' host (area_effect_host.rs): the unit `t` an EEComplexUnit

/// `gWorld.mInCinematic`.
pub(crate) fn aeh_in_cinematic() -> bool {
    dispatch(|screen| screen.in_cinematic())
}

/// Resolve both published slots together. Allied and enemy flags can be
/// independent, including while a game is being loaded.
pub(crate) fn aeh_relation(a: i32, b: i32) -> i32 {
    dispatch(|screen| {
        let player = |i: i32| screen.live.and_then(|w| w.player(i as usize));
        let (p, q) = (player(a), player(b));
        let left = p.map_or(0, |p| p.handle());
        let right = q.map_or(0, |q| q.handle());
        let relation = ee_sim::world::player_fields::relation(left, right);
        super::area_effect_host::relation_bits(left == right, relation.allied, relation.enemy)
    })
}

/// `t->mIsBuilt`.
pub(crate) fn aeh_built(t: usize) -> bool {
    try_with_unit(t, |u| u.complex.mIsBuilt).unwrap_or(false)
}

/// Copy both coordinates from the same physical-model position.
pub(crate) fn aeh_position(t: usize, out: &mut [f32; 3]) {
    *out = try_with_unit(t, |u| {
        let m = &u.physical_model.location.m;
        [m[0][3], m[1][3], m[2][3]]
    })
    .unwrap_or_default();
}

pub(crate) fn aeh_carrier(t: usize) -> usize {
    crate::gamecpp::records::complex_of(t)
}

/// `t->mUnitClass->GetUnitType()`.
pub(crate) fn aeh_unit_type(t: usize) -> u64 {
    civh_unit_type(t)
}

/// `t->mPlanetID`.
pub(crate) fn aeh_planet(carrier: usize) -> i32 {
    try_with_unit(carrier, |u| u.complex.mPlanetID as i32).unwrap_or(0)
}

/// `t->mHitPoints`.
pub(crate) fn aeh_hit_points(t: usize) -> i32 {
    try_with_unit(t, |u| u.unit.mHitPoints as i32).unwrap_or(0)
}

/// `t->mStats->mMaxHitPoints`.
pub(crate) fn aeh_max_hit_points(t: usize) -> i32 {
    read_unit(UnitKey::Handle(t), |w, u| Some(w.upgrade(u.unit.mStats?.raw() as u64)?.fields.mMaxHitPoints as i32))
        .unwrap_or(0)
}

/// `owner->mStats->mAreaEffectScale`.
pub(crate) fn aeh_owner_scale(owner: usize) -> f32 {
    read_unit(UnitKey::Handle(owner), |w, u| Some(w.upgrade(u.unit.mStats?.raw() as u64)?.fields.mAreaEffectScale))
        .unwrap_or(0.0)
}

/// `owner->mStats->mLeadership`.
pub(crate) fn aeh_leadership(owner: usize) -> f32 {
    read_unit(UnitKey::Handle(owner), |w, u| Some(w.upgrade(u.unit.mStats?.raw() as u64)?.fields.mLeadership))
        .unwrap_or(0.0)
}

/// `owner->mUnitClass->mGarrisonBonus`.
pub(crate) fn aeh_garrison_bonus(owner: usize) -> f32 {
    crate::gamecpp::records::try_with_unit_class(owner, |c| c.fields.mGarrisonBonus).unwrap_or_default()
}

/// `((EEUnit*)unit)->mComplexUnit` (the running state's).
pub(crate) fn aes_unit_complex(unit: usize) -> usize {
    crate::gamecpp::records::complex_of(unit)
}

/// `unit->GetUnitID()`.
pub(crate) fn aes_unit_id(unit: usize) -> u64 {
    try_with_unit(unit, |u| u.rts.mUnitID as u64).unwrap_or(0)
}

// ---- the area effects' own members (their record, `EeAreaEffectFields`; player/tech lane, round 5)

/// `effect->mUnit`.
pub(crate) fn aeh_owner(records: &AreaRecords, effect: usize) -> usize {
    records.effects.read(effect, |e| AreaOwnerHandle::opt_raw(e.fields.mUnit))
}

/// `effect->mTemplate`.
pub(crate) fn ae_template(records: &AreaRecords, effect: usize) -> usize {
    records.effects.read(effect, |e| AreaTemplateHandle::opt_raw(e.fields.mTemplate))
}

/// `effect->mTemplate->mKind`.
pub(crate) fn aem_effect_kind(records: &AreaRecords, effect: usize) -> i64 {
    records.templates.read(ae_template(records, effect), |template| template.fields.mKind as i64)
}

/// `effect->mLocation.mX`.
pub(crate) fn aes_effect_x(records: &AreaRecords, effect: usize) -> f32 {
    records.effects.read(effect, |e| e.fields.mLocation.x)
}

/// `effect->mLocation.mY`.
pub(crate) fn aes_effect_y(records: &AreaRecords, effect: usize) -> f32 {
    records.effects.read(effect, |e| e.fields.mLocation.y)
}

/// `effect->mLocation.mX = v`.
pub(crate) fn aes_set_x(records: &AreaRecords, effect: usize, v: f32) {
    records.effects.update(effect, |e| e.fields.mLocation.x = v);
}

/// `effect->mLocation.mY = v`.
pub(crate) fn aes_set_y(records: &AreaRecords, effect: usize, v: f32) {
    records.effects.update(effect, |e| e.fields.mLocation.y = v);
}

/// `effect->mLocation = GE2DPoint(x, y)`.
pub(crate) fn ael_set_location(records: &AreaRecords, effect: usize, x: f32, y: f32) {
    records.effects.update(effect, |e| e.fields.mLocation = Ge2DPoint { x, y });
}

/// `effect->Checksum()`: the location's bits, the player and the owner's id (0 without one).
pub(crate) fn aec_checksum(records: &AreaRecords, effect: usize) -> i64 {
    let e = records.effects.read(effect, |e| e.fields);
    let unit_id = e.mUnit.map_or(0, |unit| aes_unit_id(unit.raw()) as u32 as i32);
    ee_sim::tech::area_effect::checksum(&e, e.mLocation, unit_id) as i64
}

/// `gAEManager.ClearEffects()`.
pub(crate) fn aes_clear_effects(owner: Option<&crate::sim_world::WorldCell>, records: &AreaRecords) {
    crate::screens::area_effect_obj::clear_effects(
        &mut AreaFfi { owner, records },
        super::ae_direct::aem_manager(records),
    );
}

/// `gAEManager.mEffects.Add(effect)`.
pub(crate) fn aes_add_active(records: &AreaRecords, effect: usize) {
    super::ae_direct::aem_effects_add(records, super::ae_direct::aem_manager(records), effect);
}

/// `gAEManager.mTemplates.size()`.
pub(crate) fn aec_template_count(records: &AreaRecords) -> usize {
    super::ae_direct::aem_templates_count(records, super::ae_direct::aem_manager(records))
}

/// `gAEManager.mTemplates[index]`.
pub(crate) fn aec_template_at(records: &AreaRecords, index: usize) -> usize {
    super::ae_direct::aem_template_at(records, super::ae_direct::aem_manager(records), index)
}

// ---- the game options, the unit sets, the powers, the classes and the tech nodes (Rust's records and tables)

/// Resolve the live options record while the world view is borrowed.
fn read_options<R>(
    read: impl FnOnce(ee_sim::world::view::Record<'_, ee_sim::app::options_fields::EeAppOptionsFields>) -> R,
) -> Option<R> {
    dispatch(|screen| {
        let options = screen.live?.game_options();
        (!options.ptr().is_null()).then(|| read(options))
    })
}

/// `&gWorld.mGameOptions` for a callee that takes the `EEGameOptions*`.
pub(crate) fn game_options() -> *mut c_void {
    read_options(|o| o.ptr().cast_mut().cast()).unwrap_or(core::ptr::null_mut())
}

/// `gWorld.mGameOptions.CanBuyCivilization()`.
pub(crate) fn cbh_can_buy() -> bool {
    let o = game_options();
    !o.is_null() && crate::gamecpp::options::ee_gamecpp_options_can_buy_civilization(o)
}

/// `gAllowCustomCivs` (`gWorld.mGameOptions.mAllowCustomCivs`).
pub(crate) fn cbh_custom_civs() -> bool {
    read_options(|o| o.get().mAllowCustomCivs).unwrap_or(false)
}

/// `gWorld.GetCurrentPlayer()->GetGameResult()`.
pub(crate) fn cbh_game_result() -> i32 {
    read_current_saved(|saved| saved.mGameResult as i32)
}

/// `gWorld.mGameOptions.CanBuyCivilization()` (the civilization files' host).
pub(crate) fn civf_can_buy() -> bool {
    cbh_can_buy()
}

/// `gAllowCustomCivs`.
pub(crate) fn civf_custom_civs() -> bool {
    cbh_custom_civs()
}

/// `gIsScenarioGame` (`gWorld.mGameOptions.mIsScenarioGame`).
pub(crate) fn civf_scenario_game() -> bool {
    read_options(|o| o.get().mIsScenarioGame).unwrap_or(false)
}

/// `node->mIsResearched` (false for none).
pub(crate) fn civh_node_researched(node: usize) -> bool {
    crate::tech_tree::objects::node_of_handle(node).is_some_and(|n| crate::tech_tree::objects::nf(n).mIsResearched)
}

/// `node->mIsAllowed = value` (nothing for none).
pub(crate) fn civh_node_set_allowed(node: usize, value: bool) {
    if let Some(n) = crate::tech_tree::objects::node_of_handle(node) {
        crate::tech_tree::objects::set_allowed(n, value);
    }
}

/// `gUnitSetManager.Contains(t->GetUnitClass()->GetUnitType(), set)`.
pub(crate) fn aeh_set_contains(t: usize, set: i32) -> bool {
    ee_sim::units::UnitMembership { unit: t as u64, index: set as u32 as usize }.read()
}

// ---- the communications, the sound manager, a unit set's types and a node's kind

/// `gCommunications->GetIsMultiplayerSession()` (false without communications).
pub(crate) fn cbh_multiplayer() -> bool {
    let n = crate::gamecpp::net::global();
    n.comms != 0 && n.get(EeNetCommsField::IsMultiplayerSession) != 0
}

/// `gCommunications->GetIsMultiplayerSession()` (the civilization files' host).
pub(crate) fn civf_multiplayer() -> bool {
    cbh_multiplayer()
}

/// `gSoundManager->Load(name, 0, 1)`.
pub(crate) fn cbh_sound_load(name: EeScreensShimText) -> u32 {
    let m = sound_manager();
    if m == 0 {
        return 0;
    }
    let name = ee_base::plat_ui::font::c_terminated(text(name));
    ee_sound_manager_load(m, name.strip_suffix(b"\0").unwrap_or(&name), 0, 1)
}

/// `gSoundManager->Unload(sound)`.
pub(crate) fn cbh_sound_unload(sound: u32) {
    let m = sound_manager();
    if m != 0 {
        ee_sound_manager_unload(m, sound);
    }
}

/// `gSoundManager->Play(sound, 1.0f, 0.0f, 1.0f, false, NULL)`.
pub(crate) fn cbh_sound_play(sound: u32) {
    let m = sound_manager();
    if m != 0 {
        ee_sound_manager_play(m, sound, 1.0, 0.0, 1.0, false);
    }
}

// ---- a civilization's plain members (its Rust base: ee_game civilization.rs)

pub(super) fn civ<R: Default>(c: usize, f: impl FnOnce(&EeGameCivFields) -> R) -> R {
    if c == 0 {
        return R::default();
    }
    if c == super::ui15a_direct::MENU_CIV {
        return super::ui15a_direct::read_menu_civ(f);
    }
    // The editable may still own the editor after its world form has closed.
    let owner = super::world_form::editor_owner(c)
        .or_else(|| super::civ_whole::editable().and_then(|edit| edit.retained_editor(c)));
    if let Some(editor) = owner {
        return f(&editor.lock().unwrap());
    }
    ee_sim::units::player_objects::with_player_civ(c as u64, |_, civ| f(civ)).unwrap_or_default()
}

/// `civ->GetAvailablePoints()`.
pub(crate) fn cbh_civ_available(c: usize) -> i32 {
    civ(c, |v| v.mAvailablePoints as i32 as i32)
}

/// `civ->GetUnchanged()`.
pub(crate) fn cbh_civ_unchanged(c: usize) -> i32 {
    civ(c, |v| v.mUnchanged as i32)
}

/// `civ->GetMaxPoints()`.
pub(crate) fn cbh_civ_max(c: usize) -> i32 {
    civ(c, |v| v.mMaxPoints as i32 as i32)
}

// ---- player/tech lane, round 4: the class upgrades, the tech trees, the player's powers and the civilization's
// upgrade lists (the C++'s one-statement shims of EECivilizationBuilder.cpp and EEAEManager.cpp)

/// `gWorld.mPlayers[player]->GetTechTree()->Research(kind, NULL)`.
pub(crate) fn civh_research(player: i32, kind: i64) {
    let caller = std::panic::Location::caller();
    dispatch(|screen| {
        let Ok(index) = usize::try_from(player) else { return };
        let Some(handle) = screen.live.and_then(|w| w.player(index)).map(|p| p.handle()) else { return };
        let Some(owner) = screen.owner else { return };
        let Some(tree) = owner.inspect(caller, |world| ee_sim::tech::nodes::active_tree(world, handle)) else {
            return;
        };
        ee_sim::tech::nodes::TreeWalk::in_owner(&crate::tech_tree::host::Game, owner, tree).research(kind as i32, None);
    });
}

/// `gWorld.mPlayers[player]->GetTechTree()->Get(kind)`.
pub(crate) fn civh_node(player: i32, kind: i64) -> usize {
    let caller = std::panic::Location::caller();
    let node = dispatch(|screen| {
        let index = usize::try_from(player).ok()?;
        let handle = screen.live.and_then(|w| w.player(index))?.handle();
        screen.owner?.inspect(caller, |world| {
            let tree = ee_sim::tech::nodes::active_tree(world, handle)?;
            world.tech().tree_get(tree, kind as i32)
        })
    });
    crate::tech_tree::objects::handle_of(node)
}

/// `node->ResearchNode(NULL)`.
pub(crate) fn civh_node_research(node: usize) {
    let node = crate::tech_tree::objects::live(node);
    dispatch(|screen| {
        let Some(owner) = screen.owner else { return };
        if let Some(walk) = ee_sim::tech::nodes::TreeWalk::of_node_in_owner(&crate::tech_tree::host::Game, owner, node)
        {
            walk.research_node_now(node);
        }
    });
}

/// `node->SetObsolete(true, false)`.
pub(crate) fn civh_node_set_obsolete(node: usize) {
    let node = crate::tech_tree::objects::live(node);
    dispatch(|screen| {
        let Some(owner) = screen.owner else { return };
        if let Some(walk) = ee_sim::tech::nodes::TreeWalk::of_node_in_owner(&crate::tech_tree::host::Game, owner, node)
        {
            walk.set_obsolete(node, true);
        }
    });
}

/// `gWorld.mPlayers[player]->GetTechTree()->Get(t->GetUnitClass()->mTechnology)`.
pub(crate) fn aeh_tech_kind(player: i32, t: usize) -> i64 {
    let caller = std::panic::Location::caller();
    dispatch(|screen| {
        let index = usize::try_from(player).ok()?;
        let handle = screen.live.and_then(|w| w.player(index))?.handle();
        let owner = screen.owner?;
        owner.inspect(caller, |world| {
            let technology = world
                .units()
                .get_by_handle(t as u64)
                .and_then(|u| u.unit.mUnitClass)
                .and_then(|id| world.class(id))
                .map_or(0, |c| c.fields.mTechnology);
            let tree = ee_sim::tech::nodes::active_tree(world, handle)?;
            let node = world.tech().tree_get(tree, technology)?;
            Some(world.tech().node_data(node)?.fields.mKind as i64)
        })
    })
    .unwrap_or_default()
}

/// `gWorld.mPlayers[player]->PulseSight(false, radius, kind)`.
pub(crate) fn civh_pulse_sight(player: i32, radius: f32, kind: i64) {
    dispatch(|screen| {
        let Some(owner) = screen.owner else { return };
        ee_sim::units::player_body::pulse_sight(
            &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
            player_handle(player as i64) as u64,
            false,
            radius,
            kind as i32,
        );
    });
}

/// `gWorld.mPlayers[player]->EnableCamouflagePower()`.
pub(crate) fn civh_camouflage(player: i32) {
    dispatch(|screen| {
        let Some(owner) = screen.owner else { return };
        ee_sim::units::player_body::camouflage(
            &mut ee_sim::units::group_host::GameGroups::for_owner(owner),
            player_handle(player as i64) as u64,
            true,
        );
    });
}

/// `gWorld.PauseGame()`.
pub(crate) fn cbh_pause() -> i32 {
    crate::gamecpp::world::ee_gamecpp_world_pause(true) as i32
}

/// `gWorld.UnpauseGame()`.
pub(crate) fn cbh_unpause() -> i32 {
    crate::gamecpp::world::ee_gamecpp_world_pause(false) as i32
}

/// Player keys are resolved on demand.
pub(crate) fn cbh_player_civ(player: usize) -> usize {
    player
}

/// `civ->GetPurchasedUpgrades().size()`.
pub(crate) fn cbh_civ_purchased_count(c: usize) -> u32 {
    civ(c, |v| v.mPurchasedUpgrades.as_slice().len() as u32)
}

/// `civ->GetPurchasedUpgrades()[i]`.
pub(crate) fn cbh_civ_purchased(c: usize, i: u32) -> u32 {
    civ(c, |v| v.mPurchasedUpgrades.as_slice()[i as usize])
}
