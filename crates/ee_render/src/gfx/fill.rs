//! The render fill over the world's views (`EERenderObject.cpp`'s `FillObjectFields` and `FillUnitFields`, the object
//! plan's Lane R): every read and field write of a filled entry, in the C++'s order, through `ee_sim::world`'s views;
//! what is not a view (the terrain mesh, the graphic objects, the physical model, virtual class members, the render
//! lists' vectors and names) through [`FillHost`]. The C++ keeps the calls into other objects (the media, the ambient
//! counters, the picker, the texture maps) around these functions (docs/progress/obj-lane-r.md).

use std::os::raw::c_void;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::GeTransformation;
use ee_base::math::um;
use ee_sim::world::{ClassView, MapView, PlayerView, StatsView, TileView, UnitView};
use ee_sim::World;

use crate::gfx::capture::{object_place, object_scale, sway_fraction};
use crate::gfx::effects::EeGfxColor;
use crate::gfx::walk::{owned_food, unit_drawn, waypoint_tint, EeGfxDrawnHost, EeGfxUnitFacts};

const EE_GFX_FILL_RESOURCE_FOOD: u64 = 2;
const EE_GFX_FILL_TECH_NONE: i32 = 100000;
const EE_GFX_FILL_CATEGORY_GATE: u64 = 0x19;
const EE_GFX_FILL_GOAL_ATTACK_UNIT: u8 = 2;
const EE_GFX_FILL_GOAL_ATTACK_GROUND: u8 = 3;
const EE_GFX_FILL_GOAL_CAST_CALAMITY: u8 = 11;
const EE_GFX_FILL_TYPE_PRIEST_TOWER: u64 = 0x2f0;
const EE_GFX_FILL_TYPE_SPACE_TURRET: u64 = 0x302;
const EE_GFX_FILL_TYPE_ORBITAL_SPACE_STATION: u64 = 0x31f;
const EE_GFX_FILL_TYPE_WAYPOINT: u64 = 0x104;
const EE_GFX_FILL_TYPE_PATH_POINT: u64 = 0xdf;
const EE_GFX_FILL_ACTION_DEAD: u32 = 6003;

/// `EERenderShadow` (ee/EERenderLists.h), field for field (the C++ static_asserts every offset).
#[derive(Clone, Copy, Debug)]
pub struct EeGfxFillObject {
    pub location: [f32; 3],
    /// `EEGraphicObject*` (the C++ sets it before the fill)
    pub object: u64,
    pub model_scale: f32,
    pub selection_size: f32,
    pub scale: f32,
    pub f1c: f32,
    pub health: f32,
    pub opacity: f32,
    pub fraction: f32,
    pub model_index: u32,
    pub current_frame: u32,
    pub next_frame: u32,
    pub is_fogged: bool,
    pub gap: [u8; 3],
}

/// `EERenderUnit`'s head (ee/EERenderLists.h): every member but the vectors and the name, which follow it (the C++
/// static_asserts every offset).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeGfxFillUnit {
    pub transformation: GeTransformation,
    pub player_color: [f32; 3],
    pub tint_color: [f32; 3],
    /// `EEUnitClass*`, `EEGraphicObject*` twice (the C++ sets `source` before the fill)
    pub info: u64,
    pub source: u64,
    pub source2: u64,
    pub scale: f32,
    pub selection_size: f32,
    pub shadow_scale: f32,
    pub ff4: f32,
    pub ground_z: f32,
    pub opacity: f32,
    pub health: f32,
    pub fraction: f32,
    pub sub_model_offset_scale: f32,
    pub fog_scale: f32,
    pub category: i32,
    pub unit_class_index: u32,
    pub l118: i32,
    pub command_type: i32,
    pub current_research: i32,
    pub animation: i32,
    pub grid_size: i32,
    pub current_frame: u32,
    pub next_frame: u32,
    pub l134: i32,
    pub unit_id: u32,
    pub player_id: i32,
    pub area_effect_strength: u32,
    pub can_place: bool,
    pub is_fogged: bool,
    pub is_tinted: bool,
    pub has_sub_model_offset: bool,
    pub second_full_opacity: bool,
}

/// The frame's values the fill reads (`EERenderFrameInfo` and the render globals).
#[derive(Clone, Copy, Debug)]
pub struct EeGfxFillFrame {
    /// `EERenderFrameInfo::mYaw`
    pub yaw: f32,
    /// `gFreeCamera`
    pub free_camera: bool,
    /// the objects' sway clock (`sSwayClock`)
    pub sway_clock: u32,
    /// the current player (`gWorld.GetCurrentPlayer()`), the world player (`gWorld.mPlayers[0]`) and the map
    pub player: u64,
    pub world_player: u64,
    pub map: u64,
    /// `gU4E9230`: the rectangle's picked unit ids
    pub picked: *const u32,
    pub picked_count: usize,
    /// `EERenderFrameInfo::mPickedUnit` (the unit under the pointer, 0: none)
    pub pointed: u64,
    /// `gMusicFollowsBattle`, `gCollisionSphereMode`
    pub music_follows_battle: bool,
    pub collision_spheres: bool,
    /// `gRenderEnvironment.mSeaLevel`, `gSpaceTurretHeight`, `gSpaceStationHeight`
    pub sea_level: f32,
    pub space_turret_height: f32,
    pub space_station_height: f32,
}

/// `FillUnitFields`' answers from the frame: the fighting count it adds to and whether the priest tower's circle is
/// drawn.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeGfxFillUnitResult {
    pub fighting: f32,
    pub circle: bool,
}

/// A point the host answers (`found` false: none).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeGfxFillPoint {
    pub found: bool,
    pub point: [f32; 3],
}

/// What the fill asks of the C++ that is not a view.
pub trait FillHost {
    /// `theMap->mTerrainMesh.GetMeshZ(x, y)`
    fn mesh_z(&mut self, x: f32, y: f32) -> f32;
    /// `inObject->mModels[inIndex]->GetFrameCount()` of an `EEGraphicObject*`
    fn model_frames(&mut self, object: u64, index: u64) -> u64;
    /// `GetIsWaterTile(x, y)`, `GetIsValidTile(x, y)` of the mesh
    fn water_tile(&mut self, x: i32, y: i32) -> bool;
    fn valid_tile(&mut self, x: i32, y: i32) -> bool;
    /// `theMap->GetGroundPoint(point)`'s z
    fn ground_z(&mut self, point: [f32; 3]) -> f32;
    /// a complex unit's `mPhysicalModel.GetScale()` and `GetFrame()`
    fn physical_scale(&mut self, unit: u64) -> f32;
    fn physical_frame(&mut self, unit: u64) -> u32;
    /// a complex unit's `mColor`
    fn tint(&mut self, unit: u64) -> EeGfxColor;
    /// the gate class's `IsSidePart(unit)`, the class's `IsLandBuilding()`, `GroundLocation(point)`
    fn side_part(&mut self, unit: u64) -> bool;
    fn land_building(&mut self, class: u64) -> bool;
    fn ground_location(&mut self, class: u64, point: [f32; 3]) -> [f32; 3];
    /// the current player's `mSelectedGroup->Contains(unit)`
    fn group_contains(&mut self, player: u64, unit: u64) -> bool;
    /// the turning parts' vectors of the render unit from the complex unit (not a foundation)
    fn parts(&mut self, out: *mut EeGfxFillUnit, unit: u64);
    /// the render unit's health bars: resized (new bars 0) or one set
    fn bars_resize(&mut self, out: *mut EeGfxFillUnit, count: usize);
    fn bars_set(&mut self, out: *mut EeGfxFillUnit, index: usize, value: f32);
    fn bars_clear(&mut self, out: *mut EeGfxFillUnit);
    /// the render unit's name: cleared, or the complex unit's stats' name
    fn name_clear(&mut self, out: *mut EeGfxFillUnit);
    fn name_from_stats(&mut self, out: *mut EeGfxFillUnit, unit: u64);
    /// the render lists: a selected unit, the pointed-at unit; the debug label's unit and its owner's name
    fn select(&mut self, out: *mut EeGfxFillUnit);
    fn point_at(&mut self, out: *mut EeGfxFillUnit);
    fn label(&mut self, out: *mut EeGfxFillUnit, player: u64);
    /// the strength of the first morale area effect on the complex unit (`found` false: none)
    fn morale(&mut self, unit: u64) -> EeGfxFillMorale;
    /// the scaffolding's model: `gWorld.mPlayers[player]->GetUpgrade(class->mScaffoldingClass's type)->mModel`, 0
    /// without a scaffolding class
    fn scaffolding(&mut self, player: i32, class: u64) -> u64;
    /// `gWorld.GetUnit(id)` (0: none)
    fn unit(&mut self, world: &World, id: i32) -> u64;
    /// the carrier's `FindWaypointAtTile(x, y)`: the waypoint's location
    fn waypoint(&mut self, world: &World, carrier: u64, x: i32, y: i32) -> EeGfxFillPoint;
}

/// A morale area effect's strength.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeGfxFillMorale {
    pub found: bool,
    pub strength: u32,
}

/// The C++'s [`FillHost`]: its context and the calls.
pub struct EeGfxFillHost {
    pub context: *mut c_void,
    pub mesh_z: fn(*mut c_void, f32, f32) -> f32,
    pub model_frames: fn(*mut c_void, u64, u64) -> u64,
    pub water_tile: fn(*mut c_void, i32, i32) -> bool,
    pub valid_tile: fn(*mut c_void, i32, i32) -> bool,
    pub ground_z: fn(*mut c_void, f32, f32, f32) -> f32,
    pub physical_scale: fn(*mut c_void, u64) -> f32,
    pub physical_frame: fn(*mut c_void, u64) -> u32,
    pub tint: fn(*mut c_void, u64) -> EeGfxColor,
    pub side_part: fn(*mut c_void, u64) -> bool,
    pub land_building: fn(*mut c_void, u64) -> bool,
    pub ground_location: fn(*mut c_void, u64, *mut f32),
    pub group_contains: fn(*mut c_void, u64, u64) -> bool,
    pub parts: fn(*mut c_void, *mut EeGfxFillUnit, u64),
    pub bars_resize: fn(*mut c_void, *mut EeGfxFillUnit, usize),
    pub bars_set: fn(*mut c_void, *mut EeGfxFillUnit, usize, f32),
    pub bars_clear: fn(*mut c_void, *mut EeGfxFillUnit),
    pub name_clear: fn(*mut c_void, *mut EeGfxFillUnit),
    pub name_from_stats: fn(*mut c_void, *mut EeGfxFillUnit, u64),
    pub select: fn(*mut c_void, *mut EeGfxFillUnit),
    pub point_at: fn(*mut c_void, *mut EeGfxFillUnit),
    pub label: fn(*mut c_void, *mut EeGfxFillUnit, u64),
    pub morale: fn(*mut c_void, u64) -> EeGfxFillMorale,
    pub scaffolding: fn(*mut c_void, i32, u64) -> u64,
    pub unit: fn(*mut c_void, i32) -> u64,
    pub waypoint: fn(*mut c_void, u64, i32, i32) -> EeGfxFillPoint,
}

impl FillHost for &EeGfxFillHost {
    fn mesh_z(&mut self, x: f32, y: f32) -> f32 {
        (self.mesh_z)(self.context, x, y)
    }
    fn model_frames(&mut self, object: u64, index: u64) -> u64 {
        (self.model_frames)(self.context, object, index)
    }
    fn water_tile(&mut self, x: i32, y: i32) -> bool {
        (self.water_tile)(self.context, x, y)
    }
    fn valid_tile(&mut self, x: i32, y: i32) -> bool {
        (self.valid_tile)(self.context, x, y)
    }
    fn ground_z(&mut self, p: [f32; 3]) -> f32 {
        (self.ground_z)(self.context, p[0], p[1], p[2])
    }
    fn physical_scale(&mut self, unit: u64) -> f32 {
        (self.physical_scale)(self.context, unit)
    }
    fn physical_frame(&mut self, unit: u64) -> u32 {
        (self.physical_frame)(self.context, unit)
    }
    fn tint(&mut self, unit: u64) -> EeGfxColor {
        (self.tint)(self.context, unit)
    }
    fn side_part(&mut self, unit: u64) -> bool {
        (self.side_part)(self.context, unit)
    }
    fn land_building(&mut self, class: u64) -> bool {
        (self.land_building)(self.context, class)
    }
    fn ground_location(&mut self, class: u64, point: [f32; 3]) -> [f32; 3] {
        let mut p = point;
        (self.ground_location)(self.context, class, p.as_mut_ptr());
        p
    }
    fn group_contains(&mut self, player: u64, unit: u64) -> bool {
        (self.group_contains)(self.context, player, unit)
    }
    fn parts(&mut self, out: *mut EeGfxFillUnit, unit: u64) {
        (self.parts)(self.context, out, unit)
    }
    fn bars_resize(&mut self, out: *mut EeGfxFillUnit, count: usize) {
        (self.bars_resize)(self.context, out, count)
    }
    fn bars_set(&mut self, out: *mut EeGfxFillUnit, index: usize, value: f32) {
        (self.bars_set)(self.context, out, index, value)
    }
    fn bars_clear(&mut self, out: *mut EeGfxFillUnit) {
        (self.bars_clear)(self.context, out)
    }
    fn name_clear(&mut self, out: *mut EeGfxFillUnit) {
        (self.name_clear)(self.context, out)
    }
    fn name_from_stats(&mut self, out: *mut EeGfxFillUnit, unit: u64) {
        (self.name_from_stats)(self.context, out, unit)
    }
    fn select(&mut self, out: *mut EeGfxFillUnit) {
        (self.select)(self.context, out)
    }
    fn point_at(&mut self, out: *mut EeGfxFillUnit) {
        (self.point_at)(self.context, out)
    }
    fn label(&mut self, out: *mut EeGfxFillUnit, player: u64) {
        (self.label)(self.context, out, player)
    }
    fn morale(&mut self, unit: u64) -> EeGfxFillMorale {
        (self.morale)(self.context, unit)
    }
    fn scaffolding(&mut self, player: i32, class: u64) -> u64 {
        (self.scaffolding)(self.context, player, class)
    }
    fn unit(&mut self, _world: &World, id: i32) -> u64 {
        (self.unit)(self.context, id)
    }
    fn waypoint(&mut self, _world: &World, carrier: u64, x: i32, y: i32) -> EeGfxFillPoint {
        (self.waypoint)(self.context, carrier, x, y)
    }
}

/// `GetTileHasTree`: whether a unit on the tile (none off the map) is of a tree class.
pub fn tile_has_tree(world: &World, tile: Option<TileView<'_>>) -> bool {
    let mut result = false;
    if let Some(tile) = tile {
        for unit in tile.units_in(world) {
            if result {
                break;
            }
            // a node of no unit: the C++ would read through NULL; the game's nodes always hold a unit
            result = unit.and_then(|u| u.class_in(world)).is_some_and(|c| c.tree());
        }
    }
    result
}

fn picked(frame: &EeGfxFillFrame, id: u32) -> bool {
    if frame.picked.is_null() || frame.picked_count == 0 {
        return false;
    }
    // SAFETY: the C++ passes its vector's elements
    let ids = unsafe { std::slice::from_raw_parts(frame.picked, frame.picked_count) };
    ids.iter().any(|&p| p as u64 == id as u64)
}

fn tile_size(class: ClassView<'_>) -> i32 {
    class.tile_size() as _
}

fn max_hit_points(stats: StatsView<'_>) -> i32 {
    stats.max_hit_points() as _
}

fn stats_power(stats: StatsView<'_>) -> i32 {
    stats.power() as _
}

/// `(float)a / b` of two C++ longs (the division in float)
fn ratio(a: i32, b: i32) -> f32 {
    a as f32 / b as f32
}

/// `FillObjectFields`: a map object's entry (its place in its tiles, its health, size jitter, shadow, selection ring
/// and sway) and the picker's transformation; returns whether the object is selected (the viewed unit, or in the free
/// camera an editor-selected or rectangle-picked one). `out.object` is set.
pub fn fill_object_fields<H: FillHost>(
    world: &World,
    unit: UnitView<'_>,
    out: &mut EeGfxFillObject,
    frame: &EeGfxFillFrame,
    transformation: &mut GeTransformation,
    host: &mut H,
) -> bool {
    let mut selected = false;
    let player = PlayerView::from_world_handle(world, frame.player).expect("a current player");
    let map = MapView::from_world_handle(world, frame.map).expect("a map");
    let id = unit.id();
    let class = unit.class_in(world).expect("a unit's class");
    let size = tile_size(class);
    let stats = unit.stats().expect("a unit's stats");
    let (tile_x, tile_y) = unit.tile_xy();
    let (x, y) = object_place(id as i32, size, tile_x as i32, tile_y as i32);
    out.location[0] = x;
    out.location[1] = y;
    out.location[2] = host.mesh_z(out.location[0], out.location[1]);
    transformation.set_orientation(RotationOrder::Ypr, frame.yaw, 0.0, 0.0);
    transformation.m[0][3] = out.location[0];
    transformation.m[1][3] = out.location[1];
    transformation.m[2][3] = out.location[2];
    transformation.m[3] = [0.0, 0.0, 0.0, 1.0];
    out.health = ratio(unit.hit_points() as i32, max_hit_points(stats));
    out.is_fogged = false;
    out.model_scale = stats.scale();
    out.model_scale *= object_scale(id as i32);
    if !tile_has_tree(world, map.tile(tile_x - 1, tile_y - 1))
        || !tile_has_tree(world, map.tile(tile_x + 1, tile_y + 1))
    {
        out.scale = class.unit_class().fields.mShadowScale;
        out.f1c = class.unit_class().fields.mL170;
    } else {
        out.scale = 0.0;
        out.f1c = 0.0;
    }
    let editor_selected = unit.rts_fields().mIsEditorSelected;
    if unit.handle() == player.viewed_unit_handle() || frame.free_camera && (editor_selected || picked(frame, id)) {
        out.selection_size = class.unit_class().fields.mSelectionSize;
        selected = true;
    }
    out.model_index = 0;
    out.current_frame = 0;
    out.next_frame = out.current_frame;
    if host.model_frames(out.object, out.model_index as u64) > 1 {
        out.current_frame += 1;
        out.fraction = sway_fraction(frame.sway_clock, id as i32);
    } else {
        out.fraction = 0.0;
    }
    selected
}

/// The complex unit's cargo's bars, the unit's own bar and its power's (a selected or pointed-at complex unit).
fn bars<H: FillHost>(
    world: &World,
    unit: UnitView<'_>,
    complex: UnitView<'_>,
    current: PlayerView<'_>,
    out: *mut EeGfxFillUnit,
    head: &mut EeGfxFillUnit,
    host: &mut H,
) {
    let owner = complex.player_in(world).expect("a unit's owner");
    let cargo = complex.cargo_len();
    if cargo > 0 && (owner.handle() == current.handle() || owner.enemy(current.id() as usize) == 0) {
        host.bars_resize(out, cargo + 1);
        for j in 0..cargo {
            let c = complex.cargo_in(world, j).expect("a cargo unit");
            let max = max_hit_points(c.stats().expect("a cargo unit's stats"));
            host.bars_set(out, j + 1, ratio(c.hit_points() as i32, max));
        }
    }
    let stats = unit.stats().expect("a unit's stats");
    host.bars_set(out, 0, ratio(unit.hit_points() as i32, max_hit_points(stats)));
    let power = stats_power(stats);
    head.health = if power == 0 { -1.0 } else { ratio(complex.power() as i32, power) };
}

/// `FillUnitFields`: a unit's render entry (its class's fields, owner and fog; a complex unit's scale, tint, gate
/// offset, turning parts, bars, name, frames, orientation, command, morale ring, scaffolding and build height; a
/// placed object's place on its footprint or its carrier's waypoint) and its ground height. `out.source` is set. The
/// result's `circle`: the priest tower's range circle is drawn; `fighting`: what it adds to the frame's count.
///
/// # Safety
/// `out` is a valid render unit head (the host gets it back for the vectors and the name).
pub unsafe fn fill_unit_fields<H: FillHost>(
    world: &World,
    unit: UnitView<'_>,
    out: *mut EeGfxFillUnit,
    frame: &EeGfxFillFrame,
    host: &mut H,
) -> EeGfxFillUnitResult {
    let mut result = EeGfxFillUnitResult::default();
    // SAFETY: the caller passes a valid render unit head
    let head = unsafe { &mut *out };
    let current = PlayerView::from_world_handle(world, frame.player).expect("a current player");
    let tile = unit.tile_in(world);
    let complex = unit.complex_unit_in(world);
    let class = unit.class_in(world).expect("a unit's class");
    let stats = unit.stats().expect("a unit's stats");
    let owner = unit.player_in(world).expect("a unit's owner");
    let (tile_x, tile_y) = unit.tile_xy();
    let category = class.category();
    let food = unit.resource_type() == EE_GFX_FILL_RESOURCE_FOOD && unit.resource_amount() > 0;
    let fogged = owned_food(food, complex.is_some(), category as u32 as i32, owner.id() as i32);
    head.info = class.handle();
    head.grid_size = tile_size(class);
    head.player_color = owner.color();
    head.category = category as i32;
    head.unit_class_index = class.unit_type() as u32;
    head.l118 = class.family() as i32;
    let alive = unit.hit_points() > 0;
    let class_fields = &class.unit_class().fields;
    head.shadow_scale = if alive { class_fields.mShadowScale } else { 0.0 };
    head.ff4 = if alive { class_fields.mL170 } else { 0.0 };
    head.selection_size = class_fields.mSelectionSize;
    head.player_id = owner.id() as i32;
    head.current_research = EE_GFX_FILL_TECH_NONE;
    head.unit_id = unit.id();
    head.source2 = 0;
    head.is_tinted = false;
    head.has_sub_model_offset = false;
    host.name_clear(out);
    head.area_effect_strength = 0;
    if !frame.free_camera && fogged {
        let tile = tile.expect("a unit's tile");
        head.is_fogged = !(tile.visibility(current.id() as usize) > 1 || current.sees_all());
    } else {
        head.is_fogged = false;
    }
    let editor_selected = unit.rts_fields().mIsEditorSelected;
    if let Some(c) = complex {
        let ch = c.handle();
        let c_class = c.class_in(world).expect("a unit's class");
        let cf = c.complex_fields();
        head.scale = host.physical_scale(ch);
        head.is_tinted = cf.mIsTinted;
        if head.is_tinted {
            let tint = host.tint(ch);
            head.tint_color = [tint.red, tint.green, tint.blue];
            head.fog_scale = 0.6;
        }
        if c_class.category() == EE_GFX_FILL_CATEGORY_GATE && c.hit_points() > 0 && host.side_part(ch) {
            head.sub_model_offset_scale = cf.mOpenFraction;
            head.has_sub_model_offset = true;
        }
        if frame.music_follows_battle
            && c.hit_points() != 0
            && c.active_goal_in(world).is_some_and(|(kind, _)| {
                kind == EE_GFX_FILL_GOAL_ATTACK_UNIT
                    || kind == EE_GFX_FILL_GOAL_ATTACK_GROUND
                    || kind == EE_GFX_FILL_GOAL_CAST_CALAMITY
            })
        {
            result.fighting += 1.0;
        }
        if c_class.unit_type() == EE_GFX_FILL_TYPE_PRIEST_TOWER
            && c.is_built()
            && host.group_contains(current.handle(), ch)
        {
            result.circle = true;
        }
        let foundation = cf.mIsFoundation;
        if !foundation {
            host.parts(out, ch);
        }
        let selected = (!frame.free_camera
            && (host.group_contains(current.handle(), ch) || current.selected_viewed_unit_handle() == unit.handle()))
            || (frame.free_camera && editor_selected)
            || picked(frame, unit.id());
        if selected {
            if !host.land_building(class.handle()) || unit.hit_points() != 0 {
                head.selection_size = class_fields.mSelectionSize;
                bars(world, unit, c, current, out, head, host);
                host.select(out);
            }
        } else if frame.pointed == unit.handle() {
            host.name_from_stats(out, ch);
            bars(world, unit, c, current, out, head, host);
            host.point_at(out);
            let gaia = frame.world_player;
            if owner.handle() != gaia && owner.handle() != current.handle() {
                host.label(out, owner.handle());
            }
        } else if frame.collision_spheres {
            host.name_from_stats(out, ch);
        }
        let research = cf.mCurrentResearch;
        let production = cf.mProductionTime;
        if research != EE_GFX_FILL_TECH_NONE && production > 0 {
            head.current_research = research;
        }
        if !foundation {
            head.current_frame = host.physical_frame(ch);
            head.next_frame = cf.mNextFrame as u32;
            head.fraction = cf.mAnimationFraction;
        } else {
            head.current_frame = 0;
            head.next_frame = 0;
            head.fraction = 0.0;
        }
        head.transformation = GeTransformation { m: c.transform() };
        if c_class.unit_class().fields.mFacesCamera {
            // Apply(up (0, 1, 0)): the vector's z, as GETransformation::Apply sums it
            let m = &head.transformation.m;
            let forward_z = 0.0 * m[2][0] + 0.0 * m[2][2] + 1.0 * m[2][1];
            head.transformation.set_orientation(
                RotationOrder::Ypr,
                frame.yaw,
                um::um_arccos(-forward_z) - 1.5707964,
                0.0,
            );
        }
        head.command_type = c.command_type() as i32;
        head.animation = cf.mAnimation as i32;
        if unit.hit_points() > 0 {
            let morale = host.morale(ch);
            if morale.found {
                head.area_effect_strength = morale.strength;
            }
        }
        if !c.is_built() && !foundation {
            head.source2 = host.scaffolding(head.player_id, head.info);
            let z = head.transformation.m[2][3];
            head.transformation.m[2][3] = 0.0;
            head.transformation.scale(1.0, 1.0, ratio(unit.hit_points() as i32, max_hit_points(stats)));
            head.transformation.m[2][3] = z;
        } else if foundation {
            if c_class.unit_type() == EE_GFX_FILL_TYPE_SPACE_TURRET {
                head.transformation.m[2][3] -= frame.space_turret_height;
            } else if c_class.unit_type() == EE_GFX_FILL_TYPE_ORBITAL_SPACE_STATION {
                head.transformation.m[2][3] -= frame.space_station_height;
            }
        }
    } else {
        head.scale = stats.scale();
        if unit.handle() == current.selected_viewed_unit_handle()
            || (frame.free_camera && editor_selected)
            || picked(frame, unit.id())
        {
            head.health = -1.0;
            host.bars_clear(out);
            host.select(out);
        }
        let mut point = [
            head.grid_size as f32 * 0.5 + tile_x as i32 as f32,
            head.grid_size as f32 * 0.5 + tile_y as i32 as f32,
            0.0,
        ];
        point[2] = host.mesh_z(point[0], point[1]);
        let path_marker =
            class.unit_type() == EE_GFX_FILL_TYPE_WAYPOINT || class.unit_type() == EE_GFX_FILL_TYPE_PATH_POINT;
        let carrier_id = unit.hit_points() as i32;
        if path_marker && host.unit(world, carrier_id) != 0 {
            let carrier =
                UnitView::from_world_handle(world, host.unit(world, carrier_id)).and_then(|u| u.complex_unit_in(world));
            if let Some(carrier) = carrier {
                let waypoint = host.waypoint(world, carrier.handle(), tile_x as i32, tile_y as i32);
                if waypoint.found {
                    point = waypoint.point;
                    if host.valid_tile(um_floor(point[0]), um_floor(point[1])) {
                        point[2] = host.mesh_z(point[0], point[1]);
                    }
                    let tint = waypoint_tint(carrier.id() as i32);
                    head.tint_color = [tint.red, tint.green, tint.blue];
                }
            }
        }
        point = host.ground_location(class.handle(), point);
        if path_marker && tile.expect("a unit's tile").height() < frame.sea_level {
            point[2] = frame.sea_level;
        }
        let faces = class_fields.mFacesCamera;
        head.transformation.set_orientation(RotationOrder::Ypr, if faces { frame.yaw } else { 0.0 }, 0.0, 0.0);
        head.transformation.m[0][3] = point[0];
        head.transformation.m[1][3] = point[1];
        head.transformation.m[2][3] = point[2];
        head.current_frame = 0;
        head.next_frame = 0;
        head.fraction = 0.0;
        head.command_type = 0;
        head.animation = 0;
    }
    let m = head.transformation.m;
    if host.water_tile(tile_x as i32, tile_y as i32) && m[2][3] >= 0.0 {
        head.ground_z = 0.0;
    } else {
        head.ground_z = host.ground_z([m[0][3], m[1][3], m[2][3]]);
    }
    result
}

/// `UMFloor`: rounded to nearest (as fld/fistp), then down when above.
fn um_floor(value: f32) -> i32 {
    let mut r = value.round_ties_even() as i32;
    if r as f32 > value {
        r -= 1;
    }
    r
}

/// `IsUnitDrawn`'s facts of a unit on a tile of the walk (walk.rs `unit_drawn` decides over them): its class's,
/// stats' and owner's, the tile's sight by the current player, the complex unit's command, class and foundation.
pub fn unit_drawn_facts(
    world: &World,
    unit: UnitView<'_>,
    tile: TileView<'_>,
    current: PlayerView<'_>,
    free_camera: bool,
    unit_count: u32,
    object_count: u32,
) -> EeGfxUnitFacts {
    let complex = unit.complex_unit_in(world);
    let class = unit.class_in(world).expect("a unit's class");
    let owner = unit.player_in(world).expect("a unit's owner");
    let (tile_x, tile_y) = unit.tile_xy();
    let mut f = EeGfxUnitFacts {
        food: unit.resource_type() == EE_GFX_FILL_RESOURCE_FOOD && unit.resource_amount() > 0,
        has_complex: complex.is_some(),
        category: class.category() as u32 as i32,
        owner_id: owner.id() as i32,
        seen: tile.visibility(current.id() as usize) > 1 || current.sees_all(),
        free_camera,
        scale: unit.stats().expect("a unit's stats").scale(),
        is_tree: class.tree(),
        unit_type: class.unit_type() as u32 as i32,
        unit_count,
        object_count,
        tile_size: tile_size(class),
        mine: owner.handle() == current.handle(),
        // EEUnit::Fn27C0B4: the original's ICF-folded `return false`
        marker_shown: false,
        path_marker: class.unit_type() == EE_GFX_FILL_TYPE_WAYPOINT || class.unit_type() == EE_GFX_FILL_TYPE_PATH_POINT,
        id: unit.id() as i32,
        tile_x: tile_x as i32,
        tile_y: tile_y as i32,
        ..EeGfxUnitFacts::default()
    };
    if let Some(c) = complex {
        let c_class = c.class_in(world).expect("a unit's class");
        f.dead = c.command_handle() != 0 && c.command_type() == EE_GFX_FILL_ACTION_DEAD;
        f.complex_gate = c_class.category() == EE_GFX_FILL_CATEGORY_GATE;
        f.complex_path_point = c_class.unit_type() == EE_GFX_FILL_TYPE_PATH_POINT;
        f.complex_flare = c_class.unit_class().fields.mIsFlare;
        f.foundation = c.complex_fields().mIsFoundation;
    }
    f
}

/// `IsUnitDrawn` (EERenderObject.cpp) through Rust: the facts over the views, the decision walk.rs's.
///
/// # Safety
/// `host` is a valid pointer.
pub unsafe fn ee_gfx_fill_unit_drawn(
    unit: u64,
    tile: u64,
    player: u64,
    free_camera: bool,
    unit_count: u32,
    object_count: u32,
    host: *mut EeGfxDrawnHost,
) -> bool {
    let facts = ee_sim::world::game_hooks::with_world(|world| {
        let unit = UnitView::from_world_handle(world, unit).expect("a unit");
        let tile = TileView::from_world_handle(world, tile).expect("a tile");
        let current = PlayerView::from_world_handle(world, player).expect("a current player");
        unit_drawn_facts(world, unit, tile, current, free_camera, unit_count, object_count)
    });
    // SAFETY: the function's contract
    unsafe { unit_drawn(&facts, &mut *host) }
}

/// `GetUnitOpacity`'s calls that are not views.
pub struct EeGfxOpacityHost {
    pub context: *mut c_void,
    /// `Fn23CEE2(complex, translucent, opacity)`: the complex unit's own translucency (`opacity` in and out)
    pub own: fn(*mut c_void, u64, bool, *mut f32) -> bool,
    /// the class's `IsLandBuilding()`
    pub land_building: fn(*mut c_void, u64) -> bool,
    /// the unit's `GetModel()->mModels[index]`: its centre point and its bounding radius at `frame`
    pub model_center: fn(*mut c_void, u64, u32) -> ee_base::math::types::Ge3DPoint,
    pub model_radius: fn(*mut c_void, u64, u32, u32) -> f32,
    /// the complex unit's `mPhysicalModel.GetScale()`, `GetFrame()`; the mesh's height
    pub physical_scale: fn(*mut c_void, u64) -> f32,
    pub physical_frame: fn(*mut c_void, u64) -> u32,
    pub mesh_z: fn(*mut c_void, f32, f32) -> f32,
}

/// `GETransformation::Apply(point)` (the C++ inline's sums in its order)
fn apply_point(m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 3] {
    [
        p[2] * m[0][2] + p[1] * m[0][1] + p[0] * m[0][0] + m[0][3],
        p[0] * m[1][0] + p[2] * m[1][2] + p[1] * m[1][1] + m[1][3],
        p[0] * m[2][0] + p[2] * m[2][2] + p[1] * m[2][1] + m[2][3],
    ]
}

fn point3(p: ee_base::math::types::Ge3DPoint) -> [f32; 3] {
    [p.x, p.y, p.z]
}

const EE_GFX_FILL_HIDDEN_MOVED: u8 = 0x10;
const EE_GFX_FILL_SEE_THROUGH: f32 = 0.35;

/// Snapshot of the unit fields read by [`unit_opacity_from_facts`] so the `&World` borrow ends before
/// `ee_units_update_hidden` or host callbacks run.
struct UnitOpacityFacts {
    unit_handle: u64,
    class_handle: u64,
    obstacle: bool,
    hidden_flags: u8,
    complex: Option<(u64, u32, [[f32; 4]; 4])>,
    tile_xy: (i64, i64),
    stats_scale: f32,
}

impl UnitOpacityFacts {
    fn of(world: &World, unit: UnitView<'_>) -> Self {
        let complex = unit.complex_unit_in(world);
        let class = unit.class_in(world).expect("a unit's class");
        Self {
            unit_handle: unit.handle(),
            class_handle: class.handle(),
            obstacle: class.unit_class().fields.mIsObstacle,
            hidden_flags: unit.hidden_flags(),
            complex: complex.map(|c| (c.handle(), c.complex_fields().mAnimation, c.transform_in(world))),
            tile_xy: unit.tile_xy(),
            stats_scale: if complex.is_none() { unit.stats().expect("a unit's stats").scale() } else { 0.0 },
        }
    }
}

/// `GetUnitOpacity`: a unit's opacity this frame (the see-through modes, its own fade, a land building fading in
/// front of the near clipping plane) and whether it is drawn translucent.
#[allow(clippy::too_many_arguments)]
fn unit_opacity_from_facts(
    facts: &UnitOpacityFacts,
    show_hidden: i32,
    in_cinematic: bool,
    orthographic: bool,
    viewport: &crate::ge::viewport::GeViewport,
    host: &EeGfxOpacityHost,
    opacity: &mut f32,
) -> bool {
    let ctx = host.context;
    let mut result = false;
    *opacity = 1.0;
    if show_hidden == 1 {
        if (facts.obstacle || facts.hidden_flags & EE_GFX_FILL_HIDDEN_MOVED == EE_GFX_FILL_HIDDEN_MOVED)
            // the unit's `UpdateHidden()` (ee_sim units hidden.rs; it may write the hidden flags)
            && ee_sim::units::hidden::ee_units_update_hidden(facts.unit_handle)
        {
            result = true;
            *opacity = EE_GFX_FILL_SEE_THROUGH;
        }
    } else if show_hidden == 2 && facts.obstacle {
        result = true;
        *opacity = EE_GFX_FILL_SEE_THROUGH;
    }
    if let Some((c_handle, _, _)) = facts.complex {
        result = (host.own)(ctx, c_handle, result, opacity);
    }
    if (host.land_building)(ctx, facts.class_handle) && !in_cinematic && !orthographic {
        let (center, scale, frame, index);
        if let Some((c_handle, anim, transform)) = facts.complex {
            index = anim;
            scale = (host.physical_scale)(ctx, c_handle);
            frame = (host.physical_frame)(ctx, c_handle);
            center = apply_point(&transform, point3((host.model_center)(ctx, facts.unit_handle, index)));
        } else {
            let (x, y) = facts.tile_xy;
            let mut m = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
            m[0][3] = x as i32 as f32 + 0.5;
            m[1][3] = y as i32 as f32 + 0.5;
            m[2][3] = (host.mesh_z)(ctx, m[0][3], m[1][3]);
            index = 0;
            frame = 0;
            scale = facts.stats_scale;
            center = apply_point(&m, point3((host.model_center)(ctx, facts.unit_handle, index)));
        }
        let radius = (host.model_radius)(ctx, facts.unit_handle, index, frame);
        let point = ee_base::math::types::Ge3DPoint { x: center[0], y: center[1], z: center[2] };
        (result, *opacity) = crate::gfx::view::near_fade(viewport, point, radius, scale, result, *opacity);
    }
    result
}

/// `GetUnitOpacity` (EERenderObject.cpp) through Rust.
///
/// # Safety
/// `viewport`, `host` and `opacity` are valid pointers.
pub unsafe fn ee_gfx_fill_unit_opacity(
    unit: u64,
    show_hidden: i32,
    in_cinematic: bool,
    orthographic: bool,
    viewport: *const crate::ge::viewport::GeViewport,
    host: *const EeGfxOpacityHost,
    opacity: *mut f32,
) -> bool {
    let facts = ee_sim::world::game_hooks::with_world(|world| {
        let unit = UnitView::from_world_handle(world, unit).expect("a unit");
        UnitOpacityFacts::of(world, unit)
    });
    // SAFETY: the function's contract
    unsafe {
        unit_opacity_from_facts(&facts, show_hidden, in_cinematic, orthographic, &*viewport, &*host, &mut *opacity)
    }
}
