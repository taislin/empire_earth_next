//! Execute trigger effects in statement order. Units are identified by
//! their IDs and players by index. The active run owns temporary objects,
//! including groups, goals, calamity targets and placement results.

#![allow(clippy::unnecessary_cast, clippy::collapsible_match)]

use crate::scenario::aivar::{ai_variable, EeScenarioAiWrite};
use crate::scenario::class_attribute::modify_unit_attribute;
use crate::scenario::condition::{choose_player_recorded, shuffle};
use crate::scenario::effect_types::{AiToggle, Favorite};
use crate::scenario::fields::EeScenarioEffectFields;
use crate::scenario::host::ScenarioRead;
use crate::scenario::host::*;
use crate::scenario::placement::TileQuery;
use crate::scenario::player::PlayerChange;
use crate::tech::calamity_class::{EE_CALAMITY_TARGET_GLOBAL, EE_CALAMITY_TARGET_LOCATION, EE_CALAMITY_TARGET_UNIT};
use crate::tech::calamity_record::CastTarget;

/// One read of an effect target. Release the World borrow before an
/// action, then fetch the unit again if that action may have changed it.
#[derive(Default, Clone, Copy)]
pub struct EffectUnit {
    pub id: u32,
    pub(super) complex_handle: u64,
    pub(super) turns: bool,
    pub hit_points: i32,
    pub damaged: bool,
    pub tile: (i32, i32),
    pub on_tile: bool,
    pub player: i32,
    pub player_index: i32,
    pub unit_type: i32,
    pub category: u32,
    pub command: u32,
    pub disabled: bool,
    pub commandable: bool,
    pub deletable: bool,
    pub wall: bool,
    pub has_goal: bool,
    pub tree: bool,
    pub container: Option<u32>,
    pub container_type: i32,
    pub air: bool,
    pub land_building: bool,
    pub transport: bool,
    pub drop_site: bool,
    pub garrison: i32,
    pub cargo: usize,
}

impl EffectUnit {
    pub fn complex(&self) -> bool {
        self.complex_handle != 0
    }
    pub fn alive_complex(&self) -> bool {
        self.complex() && self.hit_points > 0
    }
    pub fn turns(&self) -> bool {
        self.complex() && self.turns
    }
}

/// Placement policy for a loaded graphic effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicKind {
    Weather,
    Pair,
    Marching,
    Single,
}
impl GraphicKind {
    pub(super) fn from_id(effect_id: i32) -> Self {
        match effect_id {
            0x2a | 0x3d => Self::Weather,            // rain and snow
            0x21 | 0x26 | 0x16 | 0x14 => Self::Pair, // tracers, shells, winter breath and smoke
            0x2d => Self::Marching,
            _ => Self::Single,
        }
    }
}

// the actions, categories and unit types the effects test (ee/EEUnitAction.h, ee/EEUnitCategory.h,
// ee/EEUnitTypes.h)
pub(crate) const EE_SCENARIO_K_ACTION_IDLE: i64 = 5000;
pub(crate) const EE_SCENARIO_K_ACTION_CIRCLE: i64 = 1008;
pub(crate) const EE_SCENARIO_K_ACTION_CLOSING: i64 = 15003;
pub(crate) const EE_SCENARIO_K_ACTION_RESOURCES_ROTTING: i64 = 6001;
pub(crate) const EE_SCENARIO_K_ACTION_UNIT_ROTTING: i64 = 6002;
pub(crate) const EE_SCENARIO_K_ACTION_DEAD: i64 = 6003;
pub(crate) const EE_SCENARIO_K_ACTION_RESOURCES_DEPLETING: i64 = 6004;
pub(crate) const EE_SCENARIO_K_CATEGORY_AIRPLANE: i64 = 3;
pub(crate) const EE_SCENARIO_K_CATEGORY_GATE: i64 = 0x19;
pub(crate) const EE_SCENARIO_K_CATEGORY_NAVAL_CITIZEN: i64 = 0x16;
pub(crate) const EE_SCENARIO_K_CATEGORY_PLANET_SPACESHIP: i64 = 0x22;
pub(crate) const EE_SCENARIO_K_TYPE_FARM: i64 = 0x2a;
pub(crate) const EE_SCENARIO_K_TYPE_CAMERA_OBJECT: i64 = 0x167;
pub(crate) const EE_SCENARIO_K_TYPE_AIRPORT: i64 = 0x42;
pub(crate) const EE_SCENARIO_K_TYPE_DOCK: i64 = 0x24;
pub(crate) const EE_SCENARIO_K_TYPE_NAVY_YARD: i64 = 0x41;
pub(crate) const EE_SCENARIO_K_TYPE_PATH_POINT: i64 = 0xdf;

/// `kSMUnitAttributeShockArmorPlus`: the first class attribute.
const ATTRIBUTE_CLASS_FIRST: u32 = 20;
/// `(unsigned long)-1`.
const NONE: u32 = u32::MAX;

pub(crate) fn unit<H: EffectHost>(h: &mut H, id: i64) -> EffectUnit {
    h.effect_unit(id as u32).unwrap_or_default()
}

pub(crate) fn exists<H: EffectHost>(h: &mut H, id: i64) -> bool {
    h.effect_unit(id as u32).is_some()
}
pub(crate) fn alive_complex<H: EffectHost>(h: &mut H, id: i64) -> bool {
    unit(h, id).alive_complex()
}
pub(crate) fn tile<H: EffectHost>(h: &mut H, id: i64) -> (i64, i64) {
    let (x, y) = unit(h, id).tile;
    (x.into(), y.into())
}

/// An aircraft's category (an airplane or a planet spaceship).
pub(crate) fn flies(category: i64) -> bool {
    category == EE_SCENARIO_K_CATEGORY_AIRPLANE || category == EE_SCENARIO_K_CATEGORY_PLANET_SPACESHIP
}

/// The object's unit count (`mUnits.size()`).
pub(crate) fn count<H: EffectHost>(h: &mut H, object: u32) -> u32 {
    h.read(ScenarioRead::ObjectUnitCount(object as i32)) as u32
}

/// The object's unit `i` (`mUnits[i]`).
pub(crate) fn unit_at<H: EffectHost>(h: &mut H, object: u32, i: u32) -> i64 {
    h.read(ScenarioRead::ObjectUnitAt(object as i32, i as i32))
}

/// A missing object never satisfies the check.
pub(crate) fn evaluate<H: EffectHost>(h: &mut H, object: u32) -> bool {
    h.evaluate_object(object).unwrap_or(false)
}

/// `GetArea(area)`: `None` for no area, else (unset, off the map).
pub(crate) fn area_state<H: EffectHost>(h: &mut H, area: u32) -> Option<(bool, bool)> {
    h.area_state(area)
}

/// Whether area `area` exists, is set and is on the map.
pub(crate) fn area_usable<H: EffectHost>(h: &mut H, area: u32) -> bool {
    area_state(h, area) == Some((false, false))
}

/// The chosen players of a choice that takes them (`ChoosePlayer(kind, &players, true)`).
pub(crate) fn players<H: EffectHost>(h: &mut H, kind: u32) -> Vec<i32> {
    choose_player_recorded(h, kind as i32, true, true).1
}

/// `EESMEffect::Execute`'s body: the effect `e` (its numbers as on entry; `cinematic` whether it runs in a
/// cinematic).
pub fn execute<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields, cinematic: bool) {
    match e.mType {
        1 => match e.mObjectAction {
            0 => {
                h.create_effect_units();
            }
            1 => freeze_units(h, e, true),
            2 => freeze_units(h, e, false),
            3 => kill_units(h, e, true),
            4 => kill_units(h, e, false),
            5 => crate::scenario::task::task_units_to_object(h, e),
            6 => crate::scenario::task::task_units_to_area(h, e),
            7 => set_units_stance(h, e),
            9 => set_units_owner(h, e),
            8 | 12 => change_attribute(h, e),
            10 => set_class_name(h, e),
            11 => face_object(h, e),
            _ => {}
        },
        2 => player_effect(h, e),
        3 => {
            use crate::scenario::effect_types::TriggerChange::*;
            let mut set = |change| {
                h.change_trigger(e.mTrigger, change);
            };
            match e.mTriggerState {
                0 => {
                    set(ResetTimer);
                    set(SetOn(true));
                }
                1 => set(SetOn(false)),
                2 => set(SetFired(true)),
                3 => set(SetFired(false)),
                _ => {}
            }
        }
        4 => media_effect(h, e, cinematic),
        5 => game_effect(h, e),
        6 => match e.mAIAction {
            0 => crate::scenario::effect_ai::modify_ai_military_target(h, e),
            1 => crate::scenario::effect_ai::create_ai_military_group(h, e),
            2 => crate::scenario::effect_ai::build_object(h, e),
            4 => set_ai_toggle(h, e),
            5 => set_ai_variable(h, e),
            6 => set_favorite_units(h, e),
            _ => {} // 3: MaintainObject does nothing
        },
        _ => {}
    }
}

fn player_effect<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let list = players(h, e.mPlayer);
    for &p in &list {
        let exists = |h: &mut H| h.read(ScenarioRead::PlayerExists(p)) != 0;
        match e.mPlayerAction {
            1 => {
                if h.current_player() == p {
                    script_camera(h, e);
                }
            }
            0 | 2 => {
                if p != 0 && exists(h) {
                    if !h.player_observer(p) {
                        h.player_result(p, e.mPlayerAction == 0);
                    }
                    if h.read(ScenarioRead::PlayerComputer(p)) != 0 {
                        h.set_computer_active(p, false);
                    }
                }
            }
            3 => {
                if exists(h) {
                    let others = players(h, e.mDiplomacyPlayer);
                    for &o in &others {
                        if o == p {
                            continue;
                        }
                        let id = h.read(ScenarioRead::PlayerId(p));
                        h.set_stance([id as i32, o], e.mDiplomacy as u32);
                        if e.mDiplomacy != 1 {
                            h.notice_target(p, o);
                        }
                    }
                }
            }
            7 => {
                if p == h.current_player() {
                    h.fade_screen(true);
                }
            }
            8 => {
                if h.in_cinematic() && p == h.current_player() {
                    h.fade_screen(false);
                }
            }
            4 => h.change_player(
                p as i32,
                PlayerChange::SetAttribute(
                    e.mPlayerAttribute,
                    e.mPlayerAttributeMode as i32,
                    e.mPlayerAttributeAmount as i32,
                ),
            ),
            5 => {
                if exists(h) {
                    if e.mIsAddTechnology {
                        h.add_technology(p);
                    } else {
                        h.remove_technology(p);
                    }
                    h.queue_technology_effect();
                }
            }
            9 | 10 => {
                if exists(h) {
                    h.set_sees_all(p, e.mPlayerAction == 9);
                }
            }
            6 => {
                if exists(h) {
                    h.award_civ_points(p, e.mCivPoints);
                }
            }
            11 => {
                if exists(h) {
                    if let Some(tile) = flare_tile(h, e) {
                        h.flare(p, tile);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The mini map flare's tile: the location area's centre (a map tile) or the location object's first existing unit's
/// (or its container's); `None` for no flare. (The original read through a missing area; none is skipped.)
fn flare_tile<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) -> Option<(i32, i32)> {
    if e.mUsesLocationArea {
        let (unset, off) = area_state(h, e.mLocationArea)?;
        if off || unset {
            return None;
        }
        let (x, y) = h.area_center(e.mLocationArea);
        return (h.read(ScenarioRead::MapTileExists(x, y)) != 0).then_some((x, y));
    }
    evaluate(h, e.mLocationObject);
    let mut found = None;
    let mut i = 0;
    while found.is_none() && i < count(h, e.mLocationObject) {
        let id = unit_at(h, e.mLocationObject, i);
        if exists(h, id) {
            found = Some(id);
        }
        i += 1;
    }
    h.flare_unit_tile(found? as u32)
}

fn media_effect<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields, cinematic: bool) {
    match e.mMediaAction {
        0 => {
            h.play_sound();
        }
        1 => {
            h.change_text(e.mTextObject, e.mIsClearText);
        }
        2 => {
            h.expand_message();
            let list = players(h, e.mMessagePlayer);
            for &p in &list {
                if p == h.current_player() {
                    h.dialogue(cinematic);
                } else {
                    h.display_empty();
                }
            }
        }
        3 => {
            h.expand_message();
            let list = players(h, e.mMessagePlayer);
            for &p in &list {
                if p != h.current_player() {
                    continue;
                }
                if e.mDuration > 0 {
                    h.chat_log();
                } else {
                    h.chat_box();
                }
            }
        }
        _ => {}
    }
}

/// `1.0f / 24.0f` (the original's .rdata float).
const HOUR_FRACTION: f32 = 1.0 / 24.0;

fn game_effect<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    match e.mGameAction {
        0 => {
            let hour = (e.mDaylightHour.wrapping_add(18) % 24) as f32;
            h.set_time_of_day(hour * HOUR_FRACTION);
        }
        1 => {
            h.set_time_of_day_running(e.mCycleTime > 0);
        }
        2 => calamity(h, e),
        3 => graphic_effect(h, e),
        4 => {
            h.start_cinematic();
            // the original rounds x * 0.1f, then adds 0.1f
            let mut speed = e.mDaylightHour as f32 * 0.1f32;
            speed += 0.1f32;
            h.set_game_speed(speed);
        }
        5 => {
            if h.dialog_idle() {
                h.end_cinematic();
            } else {
                h.timed_not_run();
            }
        }
        6 => {
            h.set_ambient_weather(e.mIsOn);
        }
        _ => {}
    }
}

/// The Calamity game action: a global calamity, one at a random tile of the place area or at the place object's
/// units (location kinds), or on the place object's units or every unit in the place area (unit kinds).
fn calamity<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let mut kind = e.mPlacedEffect;
    if kind == 0 {
        kind = h.read(ScenarioRead::Random(1, 0x21)) as u32;
    }
    let kind = super::calamity_effects::CalamityIndex(kind);
    let Some(ty) = h.select_calamity(kind) else { return };
    let object = e.mPlaceObject;
    let object_exists = |h: &mut H| h.read(ScenarioRead::ObjectExists(object as i32)) != 0;
    match ty {
        EE_CALAMITY_TARGET_GLOBAL => {
            if h.can_cast_calamity([0, 0], None) {
                h.cast_calamity(kind, CastTarget::Global);
            }
        }
        EE_CALAMITY_TARGET_LOCATION => {
            let area = area_state(h, e.mPlaceArea);
            if e.mUsesPlaceArea && area.is_some() {
                if area == Some((false, false)) {
                    let mut tiles = h.tiles(TileQuery::Area(e.mPlaceArea as i32));
                    shuffle(h, &mut tiles);
                    if let Some(&(x, y)) = tiles.first() {
                        if h.can_cast_calamity([x, y], None) {
                            h.cast_calamity(kind, CastTarget::Location(x, y));
                        }
                    }
                }
            } else if !e.mUsesPlaceArea && object_exists(h) && evaluate(h, object) {
                let mut i = 0;
                while i < count(h, object) {
                    let id = unit_at(h, object, i);
                    if exists(h, id) {
                        let (x, y) = tile(h, id);
                        if h.can_cast_calamity([x as i32, y as i32], u32::try_from(id).ok()) {
                            h.cast_calamity(kind, CastTarget::Location(x as i32, y as i32));
                        }
                    }
                    i += 1;
                }
            }
        }
        EE_CALAMITY_TARGET_UNIT => {
            if object_exists(h) && !e.mUsesPlaceArea && evaluate(h, object) {
                let mut i = 0;
                while i < count(h, object) {
                    let id = unit_at(h, object, i);
                    if exists(h, id) {
                        let (x, y) = tile(h, id);
                        if h.can_cast_calamity([x as i32, y as i32], u32::try_from(id).ok()) {
                            let target = unit_at(h, object, i);
                            h.cast_calamity(kind, CastTarget::Unit(target as u32));
                        }
                    }
                    i += 1;
                }
            }
            if e.mUsesPlaceArea && area_usable(h, e.mPlaceArea) {
                let tiles = h.tiles(TileQuery::Area(e.mPlaceArea as i32));
                let mut seen = std::collections::BTreeSet::new();
                for (x, y) in tiles {
                    for unit in h.tile_units(x, y) {
                        if unit != 0 && !seen.contains(&unit) && h.try_unit_calamity(kind, unit) {
                            seen.insert(unit);
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

/// The Graphic Effect game action: at a random tile of the place area (weather over all of it), or on (or between)
/// the place object's units.
fn graphic_effect<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let Some((graphic, kind)) = h.load_graphic(e.mPlacedEffect) else { return };
    if e.mUsesPlaceArea {
        if area_usable(h, e.mPlaceArea) {
            let mut tiles = h.tiles(TileQuery::Area(e.mPlaceArea as i32));
            if kind == GraphicKind::Weather {
                let tiles: Vec<_> = tiles.into_iter().map(|(x, y)| [x, y]).collect();
                h.weather(graphic, &tiles);
            } else {
                shuffle(h, &mut tiles);
                if let Some(&(x, y)) = tiles.first() {
                    if h.read(ScenarioRead::MapTileExists(x, y)) != 0 {
                        h.place_graphic(graphic, (x, y));
                    }
                }
            }
        }
    } else {
        let object = e.mPlaceObject;
        if h.read(ScenarioRead::ObjectExists(object as i32)) != 0 && evaluate(h, object) {
            let mut i = 0;
            while i < count(h, object) {
                let id = unit_at(h, object, i);
                if !exists(h, id) {
                    i += 1;
                    continue;
                }
                let next = if i + 1 < count(h, object) {
                    let n = unit_at(h, object, i + 1);
                    exists(h, n).then_some(n)
                } else {
                    None
                };
                let pair = kind == GraphicKind::Pair && unit(h, id).complex();
                match next {
                    Some(n) if pair || kind == GraphicKind::Marching => {
                        h.graphic_between(graphic, [id as u32, n as u32]);
                    }
                    _ => {
                        h.graphic_on_unit(graphic, id as u32);
                    }
                }
                i += 1;
            }
        }
    }
    h.unload_graphic(graphic);
}

/// Evaluates the object when the original did (a pick-on-map object only when dynamic or empty).
fn evaluate_for_units<H: EffectHost>(h: &mut H, object: u32) -> bool {
    let Some(f) = h.object(object as i32) else { return false };
    if !f.mIsSelectOnMap && (f.mIsDynamic || count(h, object) == 0) {
        evaluate(h, object);
    }
    true
}

/// Freeze (stopped, aircraft circle, gates close; disabled, not commandable or deletable) or Unfreeze the object's
/// living units.
fn freeze_units<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields, freeze: bool) {
    if !evaluate_for_units(h, e.mObject) {
        return;
    }
    let n = count(h, e.mObject);
    for i in 0..n {
        let id = unit_at(h, e.mObject, i);
        if !alive_complex(h, id) {
            continue;
        }
        if freeze {
            h.clear_goals(id as u32, 0);
            let target = unit(h, id);
            let category = i64::from(target.category);
            if flies(category) && i64::from(target.command) != EE_SCENARIO_K_ACTION_IDLE {
                h.unit_action(id as u32, EE_SCENARIO_K_ACTION_CIRCLE as i32);
            } else if category == EE_SCENARIO_K_CATEGORY_GATE {
                h.unit_action(id as u32, EE_SCENARIO_K_ACTION_CLOSING as i32);
            } else if !target.wall {
                h.unit_action(id as u32, EE_SCENARIO_K_ACTION_IDLE as i32);
            }
            h.set_deletable(id as u32, false);
        } else {
            let deletable = unit(h, id).deletable;
            h.set_deletable(id as u32, deletable);
        }
        h.set_disabled(id as u32, freeze);
        h.set_commandable(id as u32, !freeze);
    }
}

/// Kill (or Remove) the object's living units.
fn kill_units<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields, kill: bool) {
    if !evaluate_for_units(h, e.mObject) {
        return;
    }
    let n = count(h, e.mObject);
    for i in 0..n {
        let id = unit_at(h, e.mObject, i);
        if unit(h, id).hit_points > 0 {
            h.kill_unit(id as u32, kill);
        }
    }
}

/// Set Units Owner: the object's living units (farms last, the newest first) converted, each to a player picked from
/// the new-owner setting (nature never).
fn set_units_owner<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    if h.object(e.mObject as i32).is_none() {
        return; // (the original read through a missing object)
    }
    evaluate(h, e.mObject);
    let n = count(h, e.mObject);
    let mut units = Vec::new();
    for i in 0..n {
        let id = unit_at(h, e.mObject, i);
        let target = unit(h, id);
        if target.hit_points > 0 {
            let farm = i64::from(target.unit_type) == EE_SCENARIO_K_TYPE_FARM;
            units.push((farm, target.id, id));
        }
    }
    // EESMUnitPriorityLess: non-farms first, then the higher id first (a total order: ids are unique)
    units.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    for &(_, _, id) in &units {
        if unit(h, id).hit_points <= 0 {
            continue;
        }
        let player = choose_player_recorded(h, e.mNewOwner as i32, true, false).0;
        if player != -1 && player != 0 {
            h.convert_unit(id as u32, player);
        }
    }
}

/// `0.017453292f`: a degree in radians.
const DEGREE: f32 = 0.017_453_292;

/// Face Object: the object's idle living units turned to `mAttributeAmount` degrees.
fn face_object<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    if h.object(e.mObject as i32).is_none() {
        return; // (the original read through a missing object)
    }
    evaluate(h, e.mObject);
    let n = count(h, e.mObject);
    for i in 0..n {
        let id = unit_at(h, e.mObject, i);
        let target = unit(h, id);
        if !target.alive_complex()
            || (target.has_goal && i64::from(target.command) != EE_SCENARIO_K_ACTION_IDLE)
            || !target.turns()
        {
            continue;
        }
        let yaw = e.mAttributeAmount as f32 * DEGREE;
        let id = id as u32;
        if !h.needs_turn(id, yaw) {
            continue;
        }
        if e.mUsesPercent {
            h.turn_now(id, yaw);
        } else {
            h.turn_goal(id, yaw);
        }
    }
}

/// Whether the object selects its units beyond its class and owner (any check or a parent): then it is evaluated.
fn selects(f: &crate::scenario::fields::EeScenarioObjectFields) -> bool {
    f.mIsSelectOnMap
        || f.mInAreaCheck != 0
        || f.mHasAttributeCheck != 0
        || f.mNearCheck != 0
        || f.mSelectedByCheck != 0
        || f.mHasStateCheck != 0
        || f.mVisibleByCheck != 0
        || f.mParent != 0
}

/// Class-Name: the object's living units take the new name, or with no units each owner's upgrade of a picked type.
fn set_class_name<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let Some(f) = h.object(e.mObject as i32) else { return };
    if selects(&f) {
        evaluate(h, e.mObject);
    }
    let n = count(h, e.mObject);
    if n > 0 {
        for i in 0..n {
            let id = unit_at(h, e.mObject, i);
            if unit(h, id).hit_points > 0 {
                h.rename_unit(id as u32);
            }
        }
    } else {
        let list = players(h, f.mOwner);
        for &p in &list {
            if let Some(class) = h.pick_object_class(e.mObject) {
                h.rename_class(p, class);
            }
        }
    }
    h.refresh_panel();
}

/// Stance: explore, stop, lock or unlock (gates), patrol the town, or a behaviour.
fn set_units_stance<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    if h.object(e.mObject as i32).is_none() {
        return;
    }
    evaluate(h, e.mObject);
    let n = count(h, e.mObject);
    for i in 0..n {
        let id = unit_at(h, e.mObject, i);
        if !alive_complex(h, id) {
            continue;
        }
        match e.mStance {
            0 => {
                h.explore(id as u32);
            }
            1 => {
                h.clear_queue(id as u32, 0);
                let action = if flies(i64::from(unit(h, id).category)) { 0x3f0 } else { 0x1388 };
                h.unit_action(id as u32, action);
            }
            2 | 3 => {
                h.set_lock(id as u32, e.mStance == 2);
            }
            4 => {
                h.patrol_town(id as u32);
            }
            5..=10 => {
                h.change_behavior(id as u32, (e.mStance - 5) as usize);
            }
            _ => {}
        }
    }
}

/// Unit-Attribute / Class-Attribute: the object's units' attribute, or a class attribute of each (type, player) the
/// object covers; without an object, the effect's own unit or the player's class upgrade.
fn change_attribute<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let change = super::effect_types::AttributeChange {
        attribute: e.mAttribute,
        percent: e.mUsesPercent,
        amount: e.mAttributeAmount as i32,
        mode: e.mAttributeMode as i32,
    };
    let object = h.object(e.mObject as i32);
    match object {
        Some(f) if e.mAttributeUnit == NONE && e.mAttributeUnitType == 0 => {
            if e.mAttribute < ATTRIBUTE_CLASS_FIRST {
                evaluate(h, e.mObject);
                let n = count(h, e.mObject);
                for i in 0..n {
                    let id = unit_at(h, e.mObject, i);
                    if h.effect_unit(id as u32).is_some_and(|u| !f.mIsSelectOnMap || u.hit_points > 0 || u.tree) {
                        h.change_unit_attribute(u32::try_from(id).ok(), change);
                    }
                }
                return;
            }
            let mut targets: Vec<(Option<u32>, i32)> = Vec::new();
            if !selects(&f) {
                let list = players(h, f.mOwner);
                for &p in &list {
                    let Some(class) = h.pick_object_class(e.mObject) else { continue };
                    if !targets.contains(&(Some(class), p)) {
                        targets.push((Some(class), p));
                    }
                }
            } else {
                evaluate(h, e.mObject);
                let n = count(h, e.mObject);
                for i in 0..n {
                    let id = unit_at(h, e.mObject, i);
                    let u = unit(h, id);
                    if u.hit_points <= 0 {
                        continue;
                    }
                    let target = (u32::try_from(u.unit_type).ok(), u.player);
                    if !targets.contains(&target) {
                        targets.push(target);
                    }
                }
            }
            for &(class, p) in &targets {
                modify_unit_attribute(h, p, class, change);
            }
        }
        _ => {
            if e.mAttribute >= ATTRIBUTE_CLASS_FIRST {
                // the effect's own player (none below 0) and its upgrade of the unit type (none for type 0)
                let p = e.mAttributePlayer;
                let class = (p >= 0 && e.mAttributeUnitType != 0).then_some(e.mAttributeUnitType);
                modify_unit_attribute(h, p, class, change);
            } else {
                let id = (e.mAttributeUnit != NONE).then_some(e.mAttributeUnit);
                h.change_unit_attribute(id, change);
            }
        }
    }
}

/// The chosen players that are computer players (`!IsHuman()`), in the choice's order.
fn computer_players<H: EffectHost>(h: &mut H, kind: u32) -> Vec<i32> {
    let list = players(h, kind);
    let mut out = Vec::new();
    for &p in &list {
        if h.read(ScenarioRead::PlayerExists(p)) != 0 && !h.player_is_human(p) {
            out.push(p);
        }
    }
    out
}

fn set_ai_toggle<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let list = players(h, e.mPlayer);
    for &p in &list {
        if h.read(ScenarioRead::PlayerExists(p)) == 0 || h.player_is_human(p) {
            continue;
        }
        let toggle = match e.mAIToggle {
            0 => AiToggle::Active,
            1 => AiToggle::Cheating,
            2 => AiToggle::Attack,
            3 => AiToggle::Defense,
            4 => AiToggle::Building,
            5 => AiToggle::Exploration,
            6 => AiToggle::IgnoreOthers,
            7 => AiToggle::Gathering,
            _ => continue,
        };
        h.set_ai_toggle(p, toggle, e.mIsOn);
    }
}

/// Set AI Variable: the stores of [`crate::aivar`] on each chosen computer player; a deferred behaviour also queues a
/// copy of the effect for that player (player value id + 6).
fn set_ai_variable<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let mut writes: Vec<EeScenarioAiWrite> = Vec::new();
    let deferred = ai_variable(e, &mut writes);
    let list = players(h, e.mPlayer);
    for &p in &list {
        if h.read(ScenarioRead::PlayerExists(p)) == 0 || h.player_is_human(p) {
            continue;
        }
        for write in &writes {
            h.store_ai_variable(p, *write);
        }
        if deferred {
            let id = h.read(ScenarioRead::PlayerId(p));
            h.queue_ai_effect((id + 6) as u32);
        }
    }
}

/// Set Favorite Units: the air (`mObject`), land (`mIntValue1`) and sea (`mIntValue2`) unit types, each only when the
/// class is a moving unit of that kind (air and sea ones must attack).
fn set_favorite_units<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    for p in computer_players(h, e.mPlayer) {
        for (slot, class) in
            [(Favorite::Air, e.mObject as i32), (Favorite::Land, e.mIntValue1), (Favorite::Sea, e.mIntValue2)]
        {
            if h.can_favor(slot, class) {
                h.set_ai_favorite(p, slot, class as u32);
            }
        }
    }
}

/// `0.02f`: a zoom step.
const ZOOM_STEP: f32 = 0.02;
/// No point yet (`GE3DPoint(-10000, 0, 0)`).
const NO_POINT: (f32, f32, f32) = (-10000.0, 0.0, 0.0);

/// Script-Camera: along an object's camera-object units, else from the start area or unit to the end area or unit
/// over `mIntValue1`, at zoom level `mIntValue2`.
pub fn script_camera<H: EffectHost>(h: &mut H, e: &EeScenarioEffectFields) {
    let exists_object = |h: &mut H, o: u32| h.read(ScenarioRead::ObjectExists(o as i32)) != 0;
    let start_object = exists_object(h, e.mTargetObject);
    let end_object = exists_object(h, e.mLocationObject);
    let duration = e.mIntValue1;
    let mut zoom = e.mIntValue2;
    let start_is_area = e.mUsesTargetArea;
    let tracking = [e.mIsAttack, e.mUsesFavorites];
    h.camera_reset();
    if !start_is_area
        && start_object
        && e.mTargetObject != 0
        && !e.mUsesLocationArea
        && end_object
        && e.mLocationObject != 0
        && e.mLocationObject == e.mTargetObject
    {
        evaluate(h, e.mLocationObject);
        let n = count(h, e.mLocationObject);
        let units: Vec<i64> = (0..n).map(|i| unit_at(h, e.mLocationObject, i)).collect();
        let mut all = true;
        for &id in &units {
            if i64::from(unit(h, id).unit_type) != EE_SCENARIO_K_TYPE_CAMERA_OBJECT {
                all = false;
            }
        }
        if all {
            h.camera_turn_reset();
            if zoom != 0 {
                let level = zoom.wrapping_sub(1) as f32 * ZOOM_STEP - 1.0;
                h.camera_zoom(if level > 0.0 { level } else { 0.0 });
            }
            for (j, &id) in units.iter().enumerate() {
                let step = if units.len() == 1 || j != 0 { duration } else { 0 };
                h.camera_key(id as u32, step);
            }
            h.camera_start();
            return;
        }
    }
    let mut end_unit = None;
    let mut start_unit = None;
    let mut end = NO_POINT;
    let mut start = NO_POINT;
    let first_unit = |h: &mut H, o: u32| -> Option<u32> {
        evaluate(h, o);
        if count(h, o) == 0 {
            return None;
        }
        let id = unit_at(h, o, 0);
        (exists(h, id) && id >= 0).then_some(id as u32)
    };
    if e.mUsesLocationArea {
        if let Some(p) = area_point(h, e.mLocationArea) {
            end = p;
        }
    } else if end_object && e.mLocationObject != 0 {
        end_unit = first_unit(h, e.mLocationObject);
    }
    if !start_is_area {
        if start_object && e.mTargetObject != 0 {
            start_unit = first_unit(h, e.mTargetObject);
        }
    } else if let Some(p) = area_point(h, e.mTargetArea) {
        start = p;
    }
    let level = if zoom == 0 {
        -1.1f32
    } else {
        zoom = zoom.wrapping_sub(1);
        let level = zoom as f32 * ZOOM_STEP - 1.0;
        h.camera_mode();
        level
    };
    for (is_start, p) in [(false, end), (true, start)] {
        h.camera_point(is_start, ee_base::math::types::Ge3DPoint { x: p.0, y: p.1, z: p.2 });
    }
    h.camera_move(end_unit, start_unit, tracking, duration, level);
}

/// A set, on-map area's centre tile as a camera point (its middle, at the tile's height), `None` for no map tile.
/// (The original read through a missing area; none gives no point.)
pub(crate) fn area_point<H: EffectHost>(h: &mut H, area: u32) -> Option<(f32, f32, f32)> {
    if !area_usable(h, area) {
        return None;
    }
    let (x, y) = h.area_center(area);
    Some((x as f32 + 0.5, y as f32 + 0.5, h.tile_height(x, y)?))
}

#[cfg(test)]
#[path = "effect_tests.rs"]
mod tests;
