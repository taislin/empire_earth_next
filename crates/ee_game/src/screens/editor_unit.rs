//! The scenario editor's Units tab. The editor model owns the palette, sort,
//! cargo, upgrades and both world gestures. The tab owns the placement actions
//! and drives the shell's wall and gate tools.
//!
//! The replay adapter retains logical slot numbers even for model-only controls.
//!
//! Build and Cancel can reenter the tab. Release the model lock before calling the host.

use std::sync::{
    atomic::{AtomicI32, Ordering},
    Arc,
};

pub mod classes;
pub mod status;

use crate::screens::editor_object::selection::{Button, Gesture, Pointer, Selection};

use crate::screens::editor_players::*;

// ---- the unit tab's host ops (`ee_screenscpp_seun`)

/// Recording host tag for an action request.
#[cfg(test)]
pub const EE_SCREENS_SEUN_OP_ACTION: u32 = 305;
/// Release the placement action p0.
pub const EE_SCREENS_SEUN_OP_RELEASE: u32 = 310;
/// The wall (p0 the shell, p1 the place wall action) placed from the build tool's start to its end for the player
/// i0 / the gate (p1 the place gate action) on its tile and direction.
pub const EE_SCREENS_SEUN_OP_PLACE_WALL: u32 = 311;
pub const EE_SCREENS_SEUN_OP_PLACE_GATE: u32 = 312;
/// The ghosts cleared (i0: inside the ghosts' lock).
pub const EE_SCREENS_SEUN_OP_CLEAR_GHOSTS: u32 = 313;
/// The colour of the gate tool's player's walls restored (p0 the shell; `EEClearGateHighlights`).
pub const EE_SCREENS_SEUN_OP_GATE_HIGHLIGHTS: u32 = 314;
/// The build tools' `Cancel` (once EESEUIBuildGate::Cancel, EESEUIBuildWall::Cancel): the tool p1's player into
/// p0 (`gWorld.mPlayers[tool->mPlayer]`), the gate's / the wall's; player p1's `UnloadUnitClassMedia` of the gate
/// p2's class type / of the wall p2's technology's class.
pub const EE_SCREENS_SEUN_OP_GATE_PLAYER: u32 = 2000;
pub const EE_SCREENS_SEUN_OP_WALL_PLAYER: u32 = 2001;
pub const EE_SCREENS_SEUN_OP_UNLOAD_GATE: u32 = 2002;
pub const EE_SCREENS_SEUN_OP_UNLOAD_WALL: u32 = 2003;
/// A frame's preview (p0 the shell): i0 0 the unit ghost at the mouse, 1 the wall ghosts, 2 the gate on a wall.
pub const EE_SCREENS_SEUN_OP_PREVIEW: u32 = 315;
/// The game view (i0: 1 right of the panel, 0 the full view), the camera flags cleared, the mini map's view, the
/// next frame requested.
pub const EE_SCREENS_SEUN_OP_GAME_VIEW: u32 = 316;
/// The form of the control p0: its manager redrawn / the editor's selection cleared.
pub const EE_SCREENS_SEUN_OP_REDRAW: u32 = 317;
pub const EE_SCREENS_SEUN_OP_CLEAR_SELECTION: u32 = 318;
/// The move action p0: -> whether a unit is picked up / cancelled / its unit i0 picked up / put down.
pub const EE_SCREENS_SEUN_OP_MOVING: u32 = 319;
pub const EE_SCREENS_SEUN_OP_CANCEL_MOVE: u32 = 320;
pub const EE_SCREENS_SEUN_OP_PICK_UP: u32 = 321;
pub const EE_SCREENS_SEUN_OP_PUT_DOWN: u32 = 322;
/// The place unit action p0's unit placed for the player i0.
pub const EE_SCREENS_SEUN_OP_PLACE_UNIT: u32 = 323;
/// The selected unit status read in the world trace.
pub const EE_SCREENS_SEUN_OP_SHOW_UNIT: u32 = 324;
/// The build tool i0 (0 the wall, 1 the gate) of the shell p0 cancelled (`Cancel`).
pub const EE_SCREENS_SEUN_OP_CANCEL_BUILD: u32 = 333;
/// The unit list p0's line i1 for the player i0: -> the player's id; i1 whether the player may place the class, i2
/// what it is (`EE_SCREENS_SEUN_KIND_*`).
pub const EE_SCREENS_SEUN_OP_PLACE_INFO: u32 = 334;
/// The wall (i2 = 0) or gate (1) tool of the shell p0 set from the unit list p1's line i1 and started for the
/// player i0.
pub const EE_SCREENS_SEUN_OP_START_BUILD: u32 = 335;
/// The unit list p1's line i0's class and the player id i1 posted to the editor's load thread (form p0; 0x402).
pub const EE_SCREENS_SEUN_OP_POST_GHOST: u32 = 336;
/// Number of selected units, a carrier's cargo count, and the trace of each cargo item.
pub const EE_SCREENS_SEUN_OP_SELECTED_COUNT: u32 = 338;
pub const EE_SCREENS_SEUN_OP_CARGO_COUNT: u32 = 339;
pub const EE_SCREENS_SEUN_OP_CARGO_ADD: u32 = 340;
/// Trace a class whose name and sort key are read for the unit palette.
pub const EE_SCREENS_SEUN_OP_LIST_ADD: u32 = 343;
/// -> the unit class count / the class i0's flags (`EE_SCREENS_SEUN_CLASS_*`; 0 for none), its type in i1.
pub const EE_SCREENS_SEUN_OP_CLASS_COUNT: u32 = 344;
pub const EE_SCREENS_SEUN_OP_CLASS: u32 = 345;
/// -> whether the game view contains f0, f1 / the mouse buttons (`EE_SCREENS_SEUN_MOUSE_*`).
pub const EE_SCREENS_SEUN_OP_IN_VIEW: u32 = 346;
pub const EE_SCREENS_SEUN_OP_MOUSE: u32 = 347;
/// The unit at f0, f1 -> its id (-1: none), i1 whether it is a gate.
pub const EE_SCREENS_SEUN_OP_PICK: u32 = 348;
/// The gate i0 lifted for re-placing: the shell p0's gate tool set from it, the gate killed, the tool started.
pub const EE_SCREENS_SEUN_OP_HOLD_GATE: u32 = 349;
/// The build tool i0 (0 wall, 1 gate) of the shell p0 follows the mouse at f0, f1 (`Update`).
pub const EE_SCREENS_SEUN_OP_BUILD_UPDATE: u32 = 350;
/// The ghosts' lock entered (i0 = 1) or left.
pub const EE_SCREENS_SEUN_OP_LOCK: u32 = 353;
/// -> the keys: bit 0 Delete just pressed, bit 1 Shift down.
pub const EE_SCREENS_SEUN_OP_KEYS: u32 = 354;
/// The current player's selection deleted (i0: the group flag, Shift).
pub const EE_SCREENS_SEUN_OP_DELETE_SELECTION: u32 = 355;

/// The actions: the click, the lasso, the wall, gate and unit placements, the move.
pub const EE_SCREENS_SEUN_ACTION_CLICK: i32 = 0;
pub const EE_SCREENS_SEUN_ACTION_LASSO: i32 = 1;
pub const EE_SCREENS_SEUN_ACTION_PLACE_UNIT: i32 = 2;
pub const EE_SCREENS_SEUN_ACTION_PLACE_GATE: i32 = 3;
pub const EE_SCREENS_SEUN_ACTION_PLACE_WALL: i32 = 4;
pub const EE_SCREENS_SEUN_ACTION_MOVE: i32 = 5;
pub const EE_SCREENS_SEUN_ACTION_ROTATE: i32 = 6;

/// What a picked class places: a unit, a wall (its node a wall technology), a gate.
pub const EE_SCREENS_SEUN_KIND_UNIT: i32 = 0;
pub const EE_SCREENS_SEUN_KIND_WALL: i32 = 1;
pub const EE_SCREENS_SEUN_KIND_GATE: i32 = 2;

/// A unit class's flags for the palettes: it exists and the editor lists it, gaia or players may place it, a hero
/// (by AI kind or category), its domains, a land building.
pub const EE_SCREENS_SEUN_CLASS_SELECTABLE: i32 = 1;
pub const EE_SCREENS_SEUN_CLASS_GAIA: i32 = 2;
pub const EE_SCREENS_SEUN_CLASS_PLAYER: i32 = 4;
pub const EE_SCREENS_SEUN_CLASS_HERO: i32 = 8;
pub const EE_SCREENS_SEUN_CLASS_AIR: i32 = 16;
pub const EE_SCREENS_SEUN_CLASS_BUILDING: i32 = 32;
pub const EE_SCREENS_SEUN_CLASS_LAND: i32 = 64;
pub const EE_SCREENS_SEUN_CLASS_SEA: i32 = 128;
pub const EE_SCREENS_SEUN_CLASS_SPACE: i32 = 256;

/// The mouse buttons: left double pressed, just pressed, just released, down; right just pressed, just released.
pub const EE_SCREENS_SEUN_MOUSE_L_DOUBLE: i32 = 1;
pub const EE_SCREENS_SEUN_MOUSE_L_PRESSED: i32 = 2;
pub const EE_SCREENS_SEUN_MOUSE_L_RELEASED: i32 = 4;
pub const EE_SCREENS_SEUN_MOUSE_L_DOWN: i32 = 8;
pub const EE_SCREENS_SEUN_MOUSE_R_PRESSED: i32 = 16;
pub const EE_SCREENS_SEUN_MOUSE_R_RELEASED: i32 = 32;
pub const EE_SCREENS_SEUN_MOUSE_R_DOWN: i32 = 64;

/// The unit palettes (`kUnitPalette*`).
pub const EE_SCREENS_SEUN_PALETTE_LAND: i32 = 0;
pub const EE_SCREENS_SEUN_PALETTE_AIR: i32 = 1;
pub const EE_SCREENS_SEUN_PALETTE_NAVAL: i32 = 2;
pub const EE_SCREENS_SEUN_PALETTE_STRUCTURES: i32 = 3;
pub const EE_SCREENS_SEUN_PALETTE_HEROES: i32 = 4;
pub const EE_SCREENS_SEUN_PALETTE_RESOURCES: i32 = 5;

// ---- the language's strings (`ee/EEStringIDs.h`; the host `static_assert`s them)

pub const EE_SCREENS_SEUN_IDS_ALPHA: u32 = 20536;
pub const EE_SCREENS_SEUN_IDS_CARGO: u32 = 20540;
pub const EE_SCREENS_SEUN_IDS_SORT: u32 = 20541;
pub const EE_SCREENS_SEUN_IDS_WORLD_PLAYER: u32 = 20553;
const IDS_SE_EPOCH: u32 = EE_SCREENS_SEUN_IDS_ALPHA + 1;
const IDS_FAMILY: u32 = EE_SCREENS_SEUN_IDS_ALPHA + 2;

/// The tab's control group.
pub(crate) const GROUP: u32 = 6;

/// Unit list filters. Both selectors always have exactly one active choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnitFilters {
    pub world: bool,
    pub sort: UnitSort,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum UnitSort {
    #[default]
    Alpha,
    Epoch,
    Family,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitFilter {
    World,
    Players,
    Sort(UnitSort),
}

impl UnitFilter {
    pub const OWNERS: [Self; 2] = [Self::World, Self::Players];
    pub const SORTS: [Self; 3] =
        [Self::Sort(UnitSort::Alpha), Self::Sort(UnitSort::Epoch), Self::Sort(UnitSort::Family)];

    pub fn select(self, filters: &mut UnitFilters) {
        match self {
            Self::World => filters.world = true,
            Self::Players => filters.world = false,
            Self::Sort(sort) => filters.sort = sort,
        }
    }

    pub fn checked(self, filters: UnitFilters) -> bool {
        match self {
            Self::World => filters.world,
            Self::Players => !filters.world,
            Self::Sort(sort) => filters.sort == sort,
        }
    }

    pub fn string(self) -> u32 {
        match self {
            Self::World => EE_SCREENS_SEUN_IDS_WORLD_PLAYER,
            Self::Players => EE_SCREENS_SEPL_IDS_SE_PLAYERS,
            Self::Sort(UnitSort::Alpha) => EE_SCREENS_SEUN_IDS_ALPHA,
            Self::Sort(UnitSort::Epoch) => IDS_SE_EPOCH,
            Self::Sort(UnitSort::Family) => IDS_FAMILY,
        }
    }

    pub(crate) fn id(self) -> u32 {
        match self {
            Self::World => 1000,
            Self::Players => 0x3ea,
            Self::Sort(sort) => 0x3ee + sort as u32,
        }
    }

    pub(crate) fn from_id(id: u32) -> Option<Self> {
        Self::OWNERS.into_iter().chain(Self::SORTS).find(|filter| filter.id() == id)
    }

    pub(crate) fn at(first: u32, slot: u32) -> Option<Self> {
        match slot.checked_sub(first)? {
            n @ 1..=2 => Some(Self::OWNERS[(n - 1) as usize]),
            n @ 11..=13 => Some(Self::SORTS[(n - 11) as usize]),
            _ => None,
        }
    }
}

/// The Units panel's icon order and the class filter use the same palette.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum UnitPalette {
    #[default]
    Land = EE_SCREENS_SEUN_PALETTE_LAND,
    Air = EE_SCREENS_SEUN_PALETTE_AIR,
    Naval = EE_SCREENS_SEUN_PALETTE_NAVAL,
    Structures = EE_SCREENS_SEUN_PALETTE_STRUCTURES,
    Heroes = EE_SCREENS_SEUN_PALETTE_HEROES,
    Resources = EE_SCREENS_SEUN_PALETTE_RESOURCES,
}

impl UnitPalette {
    pub(crate) fn from_id(id: u32) -> Option<Self> {
        Self::ALL.get(id.checked_sub(0x406)? as usize).copied()
    }

    pub(crate) fn at(first: u32, slot: u32) -> Option<Self> {
        Self::ALL.get(slot.checked_sub(first)?.checked_sub(4)? as usize).copied()
    }

    pub(crate) fn help(self) -> u32 {
        [8501, 8505, 8502, 8504, 8503, 8500][self as usize]
    }

    pub const ALL: [Self; 6] = [Self::Land, Self::Air, Self::Naval, Self::Structures, Self::Heroes, Self::Resources];
}

/// The Units tab's rotation is shared by placement, keyboard input and the iced arrow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UnitRotation {
    index: u8,
    held: Option<i32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum RotationInput {
    Step(i32),
    Cancel,
    Press(i32),
    Release(i32),
}

impl UnitRotation {
    pub(crate) fn index(self) -> u32 {
        self.index.into()
    }

    pub(crate) fn yaw(self) -> f32 {
        use core::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        const ANGLES: [f32; 8] = [FRAC_PI_4, 0.0, -FRAC_PI_4, -FRAC_PI_2, -2.356_194_5, PI, 2.356_194_5, FRAC_PI_2];
        ANGLES[self.index as usize]
    }

    /// Rotate on release, like the original arrow. Ignore releases for a key held outside the tab.
    pub(crate) fn input(&mut self, input: RotationInput) -> Option<f32> {
        let direction = match input {
            RotationInput::Cancel => {
                self.held = None;
                return None;
            }
            RotationInput::Press(direction) => {
                self.held = Some(direction);
                return None;
            }
            RotationInput::Release(direction) if self.held == Some(direction) => direction,
            RotationInput::Release(_) => return None,
            RotationInput::Step(direction) => direction,
        };
        self.held = None;
        self.index = (self.index + if direction < 0 { 7 } else { 1 }) % 8;
        Some(self.yaw())
    }
}

/// The unit tab (`EESEUnit`).
#[derive(Debug)]
pub struct UnitTab {
    #[cfg(not(test))]
    pub(super) owner: &'static crate::sim_world::WorldCell,
    pub(super) session: Arc<ee_sim::world::game_hooks::SharedWorld>,
    /// Shared directly with the simulation while this tab is attached.
    pub(super) under_mouse: Arc<AtomicI32>,
    /// Owning form for model updates even while the active editor changes.
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) form: usize,
    /// the C++ shell (its build tools)
    pub shell: usize,
    model: crate::screens::editor_form::SharedEditorModel,
    pub mouse_click: usize,
    pub lasso: usize,
    pub place_unit: usize,
    pub place_gate: usize,
    pub place_wall: usize,
    pub move_unit: usize,
    pub rotate_units: usize,
}

/// A single snapshot for the placement tools and the list they were built from.
/// Host callbacks can reenter this tab, so no guard survives a call into the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UnitState {
    /// the palette, sort and owner the list was last filled for
    pub type_mode: i32,
    pub sort_mode: i32,
    pub layer: i32,
    pub placing: bool,
    pub placing_wall: bool,
    pub placing_gate: bool,
    pub gate_held: bool,
}

fn op<H: SeplHost + ?Sized>(h: &mut H, op: u32, p: [usize; 3], ints: [i32; 4], floats: [f32; 4]) -> i32 {
    let (mut i, mut f) = (ints, floats);
    h.op(op, p, &mut i, &mut f)
}

pub enum UnitHandle {
    Action(i32),
    GatePlayer(usize),
    WallPlayer(usize),
}

fn clear_ghosts<H: SeplHost + ?Sized>(h: &mut H, locked: bool) {
    op(h, EE_SCREENS_SEUN_OP_CLEAR_GHOSTS, [0; 3], [locked as i32, 0, 0, 0], [0.0; 4]);
}

fn lock<H: SeplHost + ?Sized>(h: &mut H, enter: bool) {
    op(h, EE_SCREENS_SEUN_OP_LOCK, [0; 3], [enter as i32, 0, 0, 0], [0.0; 4]);
}

/// Whether a class with the flags `c` belongs to the palette `mode` (`RefreshUnitList`'s chain: heroes, air,
/// buildings, land, sea, space as air, the rest resources).
pub fn in_palette(c: i32, mode: i32) -> bool {
    let palette = if c & EE_SCREENS_SEUN_CLASS_HERO != 0 {
        EE_SCREENS_SEUN_PALETTE_HEROES
    } else if c & EE_SCREENS_SEUN_CLASS_AIR != 0 {
        EE_SCREENS_SEUN_PALETTE_AIR
    } else if c & EE_SCREENS_SEUN_CLASS_BUILDING != 0 {
        EE_SCREENS_SEUN_PALETTE_STRUCTURES
    } else if c & EE_SCREENS_SEUN_CLASS_LAND != 0 {
        EE_SCREENS_SEUN_PALETTE_LAND
    } else if c & EE_SCREENS_SEUN_CLASS_SEA != 0 {
        EE_SCREENS_SEUN_PALETTE_NAVAL
    } else if c & EE_SCREENS_SEUN_CLASS_SPACE != 0 {
        EE_SCREENS_SEUN_PALETTE_AIR
    } else {
        EE_SCREENS_SEUN_PALETTE_RESOURCES
    };
    palette == mode
}

/// Whether the owner `layer` (0 gaia, 1 players, 2 none) may place a class with the flags `c` that the editor lists.
pub fn placeable(c: i32, layer: i32) -> bool {
    c & EE_SCREENS_SEUN_CLASS_SELECTABLE != 0
        && ((layer == 0 && c & EE_SCREENS_SEUN_CLASS_GAIA != 0)
            || (layer == 1 && c & EE_SCREENS_SEUN_CLASS_PLAYER != 0))
}

impl UnitTab {
    pub(crate) fn state(&self) -> UnitState {
        self.model.lock().unit_state
    }

    pub(crate) fn under_mouse(&self) -> i32 {
        self.under_mouse.load(Ordering::Acquire)
    }

    pub(crate) fn set_under_mouse(&self, id: i32) {
        self.under_mouse.store(id, Ordering::Release);
    }

    /// Create the placement tools while preserving the form's logical control slots.
    pub(crate) fn new<H: SeplHost + ?Sized>(
        h: &mut H,
        shell: usize,
        form: usize,
        index: &mut u32,
        model: crate::screens::editor_form::SharedEditorModel,
        session: Arc<ee_sim::world::game_hooks::SharedWorld>,
        #[cfg(not(test))] owner: &'static crate::sim_world::WorldCell,
    ) -> UnitTab {
        let mut u = UnitTab {
            #[cfg(not(test))]
            owner,
            form,
            model,
            shell,
            session,
            under_mouse: Arc::new(AtomicI32::new(-1)),
            mouse_click: 0,
            lasso: 0,
            place_unit: 0,
            place_gate: 0,
            place_wall: 0,
            move_unit: 0,
            rotate_units: 0,
        };
        // The model owns the first seventeen logical slots, through the rotation arrow.
        // The two gestures retain their logical slots for the replay adapter.
        let view = h.unit_view();
        let command = crate::screens::command_units::gesture::Gesture::new(*index + 18, view, &u.session.camera);
        {
            let mut model = u.model.lock();
            model.unit_start = Some(*index);
            model.unit_state = UnitState { layer: 2, sort_mode: 3, type_mode: 6, ..Default::default() };
            model.unit_selection = Selection::new(*index + 17, view);
            model.unit_command = command;
        }
        let next = *index + 19;
        let action = |h: &mut H, kind: i32| h.unit_handle(UnitHandle::Action(kind));
        u.mouse_click = action(h, EE_SCREENS_SEUN_ACTION_CLICK);
        u.lasso = action(h, EE_SCREENS_SEUN_ACTION_LASSO);
        u.place_unit = action(h, EE_SCREENS_SEUN_ACTION_PLACE_UNIT);
        u.place_gate = action(h, EE_SCREENS_SEUN_ACTION_PLACE_GATE);
        u.place_wall = action(h, EE_SCREENS_SEUN_ACTION_PLACE_WALL);
        u.move_unit = action(h, EE_SCREENS_SEUN_ACTION_MOVE);
        u.rotate_units = action(h, EE_SCREENS_SEUN_ACTION_ROTATE);
        u.show_cargo(false);
        *index = next + status::SLOTS;
        u
    }

    /// Cancel outstanding gestures and release the placement and selection actions.
    pub fn destroy<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.release_gestures(h);
        for a in [
            self.mouse_click,
            self.lasso,
            self.place_unit,
            self.place_gate,
            self.place_wall,
            self.move_unit,
            self.rotate_units,
        ] {
            op(h, EE_SCREENS_SEUN_OP_RELEASE, [a, 0, 0], [0; 4], [0.0; 4]);
        }
    }

    /// The player the tab places for: 0 with World checked, else the player combo's line + 1.
    pub fn current_player(&self) -> i32 {
        let state = self.model.lock();
        if state.unit_filters.world {
            0
        } else {
            state.player_selector.index() as i32 + 1
        }
    }

    /// `PlaceWall`: the wall from the build tool's start to its end for the tab's player.
    pub fn place_wall<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let player = self.current_player();
        op(h, EE_SCREENS_SEUN_OP_PLACE_WALL, [self.shell, self.place_wall, 0], [player, 0, 0, 0], [0.0; 4]);
    }

    /// `EndWall`: the ghosts cleared, the placement ended.
    pub fn end_wall<H: SeplHost + ?Sized>(&self, h: &mut H) {
        clear_ghosts(h, false);
        {
            let mut model = self.model.lock();
            model.unit_state.placing_wall = false;
            model.unit_state.placing = false;
        }
    }

    /// `Update` (each frame): the unit ghost at the mouse, the wall ghosts, or a gate on the wall under the mouse.
    /// The original's early-out tested the move action, never NULL: it always runs.
    pub fn update<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let state = self.state();
        if !state.placing && self.move_unit == 0 {
            return;
        }
        let what = if !state.placing_wall && !state.placing_gate {
            0
        } else if state.placing_wall {
            1
        } else {
            2
        };
        op(h, EE_SCREENS_SEUN_OP_PREVIEW, [self.shell, 0, 0], [what, 0, 0, 0], [0.0; 4]);
    }

    /// `PlaceGate`: the gate on the build tool's tile and direction for the tab's player.
    pub fn place_gate<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let player = self.current_player();
        op(h, EE_SCREENS_SEUN_OP_PLACE_GATE, [self.shell, self.place_gate, 0], [player, 0, 0, 0], [0.0; 4]);
    }

    /// `EndGate`: the ghosts cleared, the placement ended, the player's walls' colour restored.
    pub fn end_gate<H: SeplHost + ?Sized>(&self, h: &mut H) {
        clear_ghosts(h, false);
        {
            let mut model = self.model.lock();
            model.unit_state.placing_gate = false;
            model.unit_state.placing = false;
            model.unit_state.gate_held = false;
        }
        op(h, EE_SCREENS_SEUN_OP_GATE_HIGHLIGHTS, [self.shell, 0, 0], [0; 4], [0.0; 4]);
    }

    /// The gate tool's `Cancel` (`gate` the C++ `EESEUIBuildGate`): its player read, `EndGate`, the gate class's
    /// media unloaded for that player.
    pub fn cancel_gate<H: SeplHost + ?Sized>(&self, h: &mut H, gate: usize) {
        let player = h.unit_handle(UnitHandle::GatePlayer(gate));
        self.end_gate(h);
        op(h, EE_SCREENS_SEUN_OP_UNLOAD_GATE, [0, player, gate], [0; 4], [0.0; 4]);
    }

    /// The wall tool's `Cancel` (`wall` the C++ `EESEUIBuildWall`): its player read, `EndWall`, the wall
    /// technology's class media unloaded for that player.
    pub fn cancel_wall<H: SeplHost + ?Sized>(&self, h: &mut H, wall: usize) {
        let player = h.unit_handle(UnitHandle::WallPlayer(wall));
        self.end_wall(h);
        op(h, EE_SCREENS_SEUN_OP_UNLOAD_WALL, [0, player, wall], [0; 4], [0.0; 4]);
    }

    /// `ReselectUnitType`: the list's class picked again while placing.
    pub fn reselect_unit_type<H: SeplHost + ?Sized>(&self, h: &mut H) {
        if self.state().placing {
            self.select_unit_type(h);
        }
    }

    /// `Leave`: the full game view, the player combo hidden, the selection cleared, a move cancelled, the
    /// placement ended and its ghosts cleared.
    pub fn leave<H: SeplHost + ?Sized>(&self, h: &mut H) {
        self.release_gestures(h);
        op(h, EE_SCREENS_SEUN_OP_GAME_VIEW, [0; 3], [0; 4], [0.0; 4]);
        self.model.lock().player_selector.visible = false;
        op(h, EE_SCREENS_SEUN_OP_REDRAW, [0; 3], [0; 4], [0.0; 4]);
        op(h, EE_SCREENS_SEUN_OP_CLEAR_SELECTION, [0; 3], [0; 4], [0.0; 4]);
        self.set_under_mouse(-1);
        if op(h, EE_SCREENS_SEUN_OP_MOVING, [self.move_unit, 0, 0], [0; 4], [0.0; 4]) != 0 {
            op(h, EE_SCREENS_SEUN_OP_CANCEL_MOVE, [self.move_unit, 0, 0], [0; 4], [0.0; 4]);
        }
        {
            let mut model = self.model.lock();
            model.unit_state.placing = false;
        }
        clear_ghosts(h, false);
    }

    pub fn show_cargo(&self, show: bool) {
        self.model.lock().cargo.shown = show;
    }

    /// `ShowUnitStatus`: the upgrade panel shows the unit (0: none).
    pub fn show_unit_status<H: SeplHost + ?Sized>(&self, h: &mut H, unit: usize) {
        let mut panel = h.unit_status(unit);
        let mut state = self.model.lock();
        if unit == 0 {
            // Hiding the old label did not clear its line.
            panel.name.clone_from(&state.unit_status.name);
        }
        state.unit_status = std::sync::Arc::new(panel);
    }

    pub fn get_layer(&self) -> i32 {
        i32::from(!self.model.lock().unit_filters.world)
    }

    pub fn get_sort_mode(&self) -> i32 {
        self.model.lock().unit_filters.sort as i32
    }

    /// `Enter`: the game view right of the panel, the player combo under the owner radios (shown with Players
    /// checked), the class list refreshed.
    pub fn enter<H: SeplHost + ?Sized>(&self, h: &mut H) {
        op(h, EE_SCREENS_SEUN_OP_GAME_VIEW, [0; 3], [1, 0, 0, 0], [0.0; 4]);
        {
            let mut state = self.model.lock();
            state.player_selector.origin = [0, 72];
            state.player_selector.visible = !state.unit_filters.world;
        }
        self.refresh_unit_list(h);
    }

    /// `SelectUnitType`: the list's class picked for placing by the tab's player when it may place it (a wall
    /// technology starts the wall tool, a gate the gate tool), then posted to the load thread (its ghost).
    pub fn select_unit_type<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let Some(line) = self.model.lock().unit_classes.selected else { return };
        let line = line as i32;
        self.cancel_builds(h);
        clear_ghosts(h, false);
        let player = self.current_player();
        let (mut i, mut f) = ([player, line, 0, 0], [0.0f32; 4]);
        let id = h.op(EE_SCREENS_SEUN_OP_PLACE_INFO, [self.form, 0, 0], &mut i, &mut f);
        if i[1] == 0 {
            return;
        }
        let wall = i[2] == EE_SCREENS_SEUN_KIND_WALL;
        let gate = i[2] == EE_SCREENS_SEUN_KIND_GATE;
        {
            let mut model = self.model.lock();
            let state = &mut model.unit_state;
            state.placing_wall = wall;
            state.placing_gate = gate;
            state.placing = true;
            if gate {
                state.gate_held = false;
            }
        }
        if wall || gate {
            op(
                h,
                EE_SCREENS_SEUN_OP_START_BUILD,
                [self.shell, self.form, 0],
                [player, line, i32::from(gate), 0],
                [0.0; 4],
            );
        }
        op(h, EE_SCREENS_SEUN_OP_POST_GHOST, [self.form, self.form, 0], [line, id, 0, 0], [0.0; 4]);
    }

    fn cancel_builds<H: SeplHost + ?Sized>(&self, h: &mut H) {
        if self.state().placing_gate {
            op(h, EE_SCREENS_SEUN_OP_CANCEL_BUILD, [self.shell, 0, 0], [1, 0, 0, 0], [0.0; 4]);
        }
        if self.state().placing_wall {
            op(h, EE_SCREENS_SEUN_OP_CANCEL_BUILD, [self.shell, 0, 0], [0, 0, 0, 0], [0.0; 4]);
        }
    }

    /// `UpdateSelection`: the cargo list refilled from the selected units' cargo, its selected line kept where it
    /// can be (else the last line).
    pub fn update_selection<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let count = op(h, EE_SCREENS_SEUN_OP_SELECTED_COUNT, [0, self.form, 0], [0; 4], [0.0; 4]);
        let mut entries = Vec::new();
        for k in 0..count {
            let cargo = op(h, EE_SCREENS_SEUN_OP_CARGO_COUNT, [0, self.form, 0], [k, 0, 0, 0], [0.0; 4]);
            for j in 0..cargo {
                if let Some(entry) = h.cargo_row(k, j) {
                    entries.push(entry);
                }
            }
        }
        self.model.lock().cargo.refill(entries);
    }

    /// `RefreshUnitList`: when the palette, owner or sort changed, any placement cancelled and the classes the
    /// editor lists, the owner may place and the palette holds listed (sorted by the list's comparator).
    pub fn refresh_unit_list<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let (mode, filters, listed) = {
            let model = self.model.lock();
            (model.unit_palette as i32, model.unit_filters, model.unit_state)
        };
        let sort = filters.sort as i32;
        let layer = i32::from(!filters.world);
        if (mode, sort, layer) == (listed.type_mode, listed.sort_mode, listed.layer) {
            return;
        }
        self.cancel_builds(h);
        clear_ghosts(h, true);
        self.model.lock().player_selector.visible = layer != 0;
        let mut rows = Vec::new();
        let count = op(h, EE_SCREENS_SEUN_OP_CLASS_COUNT, [0; 3], [0; 4], [0.0; 4]);
        for k in 0..count {
            let (mut i, mut f) = ([k, 0, 0, 0], [0.0f32; 4]);
            let c = h.op(EE_SCREENS_SEUN_OP_CLASS, [0; 3], &mut i, &mut f);
            if placeable(c, layer) && in_palette(c, mode) {
                rows.push(h.class_row(i[1], filters.sort));
            }
        }
        let list = classes::UnitClasses::new(rows, filters.sort);
        let mut model = self.model.lock();
        model.unit_classes = list;
        model.unit_state.layer = layer;
        model.unit_state.sort_mode = sort;
        model.unit_state.type_mode = mode;
    }

    fn release_gestures<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let was_active = {
            let mut model = self.model.lock();
            model.unit_command.cancel();
            model.unit_selection.cancel()
        };
        if was_active {
            h.selection_bounds(None);
        }
    }

    /// `MouseMove` over the game view at `x`, `y`: without a placement, selects (left), commands (right) or picks
    /// up a unit (a double click; a gate is held for re-placing); while placing a unit, tracks the unit under the
    /// mouse, places (left) or cancels (right release); the wall and gate tools follow the mouse.
    pub fn mouse_move<H: SeplHost + ?Sized>(&self, h: &mut H, x: f32, y: f32) {
        let xy = [x, y, 0.0, 0.0];
        let in_view = |h: &mut H| op(h, EE_SCREENS_SEUN_OP_IN_VIEW, [0; 3], [0; 4], xy) != 0;
        let mouse = |h: &mut H| op(h, EE_SCREENS_SEUN_OP_MOUSE, [0; 3], [0; 4], [0.0; 4]);
        let point = ee_base::math::types::Ge2DPoint { x, y };
        let mut command = self.model.lock().unit_command.clone();
        if command.active {
            let buttons = mouse(h);
            let released = buttons & EE_SCREENS_SEUN_MOUSE_R_RELEASED != 0;
            if !released && buttons & EE_SCREENS_SEUN_MOUSE_R_DOWN == 0 {
                // Losing focus must never turn a cancelled click into a deletion.
                self.model.lock().unit_command.cancel();
                return;
            }
            let (target, width) = h.command_target(point, command.point.z);
            let previous = command.facing;
            let angle = command.update(point, target, width);
            if released {
                command.cancel();
            }
            self.model.lock().unit_command = command;
            // UpdateMouse also runs while stationary. Dispatch a rotation only
            // when the drag changes direction, including its first facing.
            if let Some(changed) = angle.filter(|&yaw| previous != Some(yaw)) {
                h.rotate_units(self.rotate_units, changed);
            } else if released && angle.is_none() {
                h.delete_at_mouse();
            }
            return;
        }
        if self.model.lock().unit_selection.active() {
            let buttons = mouse(h);
            let input = Pointer {
                view: h.unit_view(),
                held: [buttons & EE_SCREENS_SEUN_MOUSE_L_DOWN != 0, false],
                released: [buttons & EE_SCREENS_SEUN_MOUSE_L_RELEASED != 0, false],
                ..Default::default()
            };
            let gesture = self.model.lock().unit_selection.update(point, input);
            if let Some(action) = gesture {
                match action {
                    Gesture::Click(..) => h.select_world(self.mouse_click, None),
                    Gesture::Box(_, rect) => h.select_world(self.lasso, Some(rect)),
                    _ => {}
                }
                h.selection_bounds(None);
            }
            return;
        }
        let moving = op(h, EE_SCREENS_SEUN_OP_MOVING, [self.move_unit, 0, 0], [0; 4], [0.0; 4]) != 0;
        if !self.state().placing && !moving {
            if !in_view(h) {
                return;
            }
            let buttons = mouse(h);
            if buttons & EE_SCREENS_SEUN_MOUSE_L_DOUBLE != 0 {
                let (mut i, mut f) = ([0i32; 4], xy);
                let unit = h.op(EE_SCREENS_SEUN_OP_PICK, [0; 3], &mut i, &mut f);
                if unit == -1 {
                    return;
                }
                if i[1] == 0 {
                    op(h, EE_SCREENS_SEUN_OP_PICK_UP, [self.move_unit, 0, 0], [unit, 0, 0, 0], [0.0; 4]);
                } else {
                    {
                        let mut model = self.model.lock();
                        model.unit_state.placing_gate = true;
                        model.unit_state.placing = true;
                        model.unit_state.gate_held = true;
                    }
                    op(h, EE_SCREENS_SEUN_OP_HOLD_GATE, [self.shell, 0, 0], [unit, 0, 0, 0], [0.0; 4]);
                }
                return;
            }
            if buttons & EE_SCREENS_SEUN_MOUSE_L_PRESSED != 0 {
                let view = h.unit_view();
                let input = Pointer { view, press: Some(Button::Left), ..Default::default() };
                let gesture = self.model.lock().unit_selection.update(point, input);
                if gesture == Some(Gesture::Begin) {
                    h.selection_bounds(Some(view));
                }
                return;
            }
            if buttons & EE_SCREENS_SEUN_MOUSE_R_PRESSED != 0 {
                if let Some(origin) = h.command_press(self.mouse_click, point) {
                    self.model.lock().unit_command.begin(point, origin, true);
                }
            }
            return;
        }
        let state = self.state();
        if !state.placing_wall && !state.placing_gate {
            lock(h, true);
            let (mut i, mut f) = ([0i32; 4], xy);
            let unit = h.op(EE_SCREENS_SEUN_OP_PICK, [0; 3], &mut i, &mut f);
            self.set_under_mouse(unit);
            if in_view(h) {
                let buttons = mouse(h);
                if buttons & EE_SCREENS_SEUN_MOUSE_L_PRESSED != 0 {
                    let player = self.current_player();
                    if self.state().placing {
                        op(h, EE_SCREENS_SEUN_OP_PLACE_UNIT, [self.place_unit, 0, 0], [player, 0, 0, 0], [0.0; 4]);
                    } else {
                        op(h, EE_SCREENS_SEUN_OP_PUT_DOWN, [self.move_unit, 0, 0], [0; 4], [0.0; 4]);
                        self.set_under_mouse(-1);
                    }
                } else if buttons & EE_SCREENS_SEUN_MOUSE_R_RELEASED != 0 {
                    clear_ghosts(h, false);
                    self.set_under_mouse(-1);
                    {
                        let mut model = self.model.lock();
                        model.unit_state.placing = false;
                    }
                    op(h, EE_SCREENS_SEUN_OP_CANCEL_MOVE, [self.move_unit, 0, 0], [0; 4], [0.0; 4]);
                }
            }
            lock(h, false);
        } else if state.placing_wall {
            op(h, EE_SCREENS_SEUN_OP_BUILD_UPDATE, [self.shell, 0, 0], [0; 4], xy);
        } else if state.placing_gate {
            if !state.gate_held {
                op(h, EE_SCREENS_SEUN_OP_BUILD_UPDATE, [self.shell, 0, 0], [1, 0, 0, 0], xy);
            } else {
                let buttons = mouse(h);
                let held =
                    EE_SCREENS_SEUN_MOUSE_L_RELEASED | EE_SCREENS_SEUN_MOUSE_L_DOWN | EE_SCREENS_SEUN_MOUSE_L_PRESSED;
                if buttons & held == 0 {
                    {
                        let mut model = self.model.lock();
                        model.unit_state.gate_held = false;
                    }
                }
            }
        }
    }

    /// `UpdateKeys`: Delete deletes the selected units (Shift: the action's group flag).
    pub fn update_keys<H: SeplHost + ?Sized>(&self, h: &mut H) {
        if op(h, EE_SCREENS_SEUN_OP_SELECTED_COUNT, [0; 3], [0; 4], [0.0; 4]) as u32 > 0 {
            let keys = op(h, EE_SCREENS_SEUN_OP_KEYS, [0; 3], [0; 4], [0.0; 4]);
            if keys & 1 != 0 {
                op(h, EE_SCREENS_SEUN_OP_DELETE_SELECTION, [0; 3], [(keys >> 1) & 1, 0, 0, 0], [0.0; 4]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording host: the controls as records, radios, displays, the list's lines, the classes.
    #[derive(Default)]
    struct Rec {
        next: usize,
        classes: Vec<i32>,
        place: (i32, i32, i32),
        rotations: Vec<(usize, f32)>,
        deletions: usize,
        capture: bool,
        selections: Vec<(usize, Option<ee_base::math::types::GeRectangle>)>,
        cargo: Vec<u32>,
        buttons: i32,
        pick: (i32, i32),
        log: Vec<(u32, [i32; 4])>,
    }

    impl SeplHost for Rec {
        fn command_press(
            &mut self,
            _: usize,
            at: ee_base::math::types::Ge2DPoint,
        ) -> Option<ee_base::math::types::Ge3DPoint> {
            (at.x > 250.0).then_some(ee_base::math::types::Ge3DPoint { x: at.x, y: at.y, z: 4.0 })
        }
        fn command_target(
            &mut self,
            at: ee_base::math::types::Ge2DPoint,
            height: f32,
        ) -> (ee_base::math::types::Ge3DPoint, f32) {
            assert_eq!(height, 4.0);
            (ee_base::math::types::Ge3DPoint { x: at.x, y: at.y, z: height }, 1000.)
        }
        fn rotate_units(&mut self, action: usize, angle: f32) {
            self.rotations.push((action, angle));
        }
        fn delete_at_mouse(&mut self) {
            self.deletions += 1;
        }
        fn unit_view(&mut self) -> ee_base::math::types::GeRectangle {
            ee_base::math::types::GeRectangle::new(225.0, 0.0, 1024.0, 606.0)
        }
        fn selection_bounds(&mut self, rect: Option<ee_base::math::types::GeRectangle>) {
            self.capture = rect.is_some();
        }
        fn select_world(&mut self, action: usize, rect: Option<ee_base::math::types::GeRectangle>) {
            self.selections.push((action, rect));
        }
        fn cargo_row(&mut self, carrier: i32, index: i32) -> Option<(u32, Vec<u8>)> {
            Some(((carrier * 10 + index) as u32, if carrier == 2 { b"Archer".to_vec() } else { b"Rider".to_vec() }))
        }
        fn unit_handle(&mut self, request: UnitHandle) -> usize {
            match request {
                UnitHandle::Action(kind) => {
                    self.next += 1;
                    self.log.push((EE_SCREENS_SEUN_OP_ACTION, [kind, 0, 0, 0]));
                    8000 + self.next
                }
                UnitHandle::GatePlayer(_) => {
                    self.log.push((EE_SCREENS_SEUN_OP_GATE_PLAYER, [0; 4]));
                    0
                }
                UnitHandle::WallPlayer(_) => {
                    self.log.push((EE_SCREENS_SEUN_OP_WALL_PLAYER, [0; 4]));
                    0
                }
            }
        }
        fn op(&mut self, op: u32, _p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
            match op {
                EE_SCREENS_SEUN_OP_CLASS_COUNT => return self.classes.len() as i32,
                EE_SCREENS_SEUN_OP_CLASS => {
                    i[1] = i[0] + 100;
                    return self.classes[i[0] as usize];
                }
                EE_SCREENS_SEUN_OP_PLACE_INFO => {
                    i[1] = self.place.1;
                    i[2] = self.place.2;
                    return self.place.0;
                }
                EE_SCREENS_SEUN_OP_SELECTED_COUNT => return self.cargo.len() as i32,
                EE_SCREENS_SEUN_OP_CARGO_COUNT => return self.cargo[i[0] as usize] as i32,
                EE_SCREENS_SEUN_OP_MOUSE => return self.buttons,
                EE_SCREENS_SEUN_OP_IN_VIEW => return 1,
                EE_SCREENS_SEUN_OP_PICK => {
                    i[1] = self.pick.1;
                    return self.pick.0;
                }
                _ => {}
            }
            self.log.push((op, *i));
            0
        }
    }

    fn logged(r: &Rec, op: u32) -> Vec<[i32; 4]> {
        r.log.iter().filter(|(o, _)| *o == op).map(|(_, i)| *i).collect()
    }

    fn tab(r: &mut Rec) -> UnitTab {
        let mut index = 55;
        let session = Arc::new(ee_sim::world::game_hooks::SharedWorld::default());
        let u = UnitTab::new(r, 1, 2, &mut index, Default::default(), session.clone());
        assert!(Arc::ptr_eq(&u.session, &session));
        u.model.lock().player_selector.reset(3);
        assert!(u.model.lock().player_selector.select(2));
        assert_eq!(index, 97);
        u
    }

    #[test]
    fn the_constructor_makes_the_controls_in_order_at_their_indexes() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        assert_eq!(u.model.lock().unit_command.slot, Some(73));
        assert_eq!((u.get_layer(), u.get_sort_mode()), (1, 0));
        assert!(!u.model.lock().cargo.shown);
        assert_eq!((u.state().layer, u.state().sort_mode, u.state().type_mode, u.under_mouse()), (2, 3, 6, -1));
    }

    #[test]
    fn unit_rotation_wraps_and_applies_each_key_on_release() {
        use RotationInput::*;
        let mut r = UnitRotation::default();
        assert_eq!(r.index(), 0);
        assert_eq!(r.yaw(), core::f32::consts::FRAC_PI_4);
        assert_eq!(r.input(Step(-1)), Some(core::f32::consts::FRAC_PI_2));
        assert_eq!(r.index(), 7);
        assert_eq!(r.input(Press(-1)), None);
        assert_eq!(r.input(Cancel), None);
        assert_eq!(r.input(Release(-1)), None);
        assert_eq!(r.input(Press(1)), None);
        assert_eq!(r.input(Release(-1)), None);
        assert_eq!(r.input(Release(1)), Some(core::f32::consts::FRAC_PI_4));
        assert_eq!(r.input(Release(1)), None);
        assert_eq!(r.input(Step(1)), Some(0.0));
        assert_eq!(r.input(Press(-1)), None);
        assert_eq!(r.input(Release(-1)), Some(core::f32::consts::FRAC_PI_4));
        assert_eq!(r.index(), 0);
    }

    #[test]
    fn scripted_filter_rows_match_their_control_ids() {
        for (slot, id) in [(56, 1000), (57, 0x3ea), (66, 0x3ee), (67, 0x3ef), (68, 0x3f0)] {
            assert_eq!(UnitFilter::at(55, slot).unwrap().id(), id);
            assert_eq!(UnitFilter::from_id(id), UnitFilter::at(55, slot));
        }
        assert_eq!(UnitFilter::at(55, 58), None);
        assert_eq!(UnitFilter::from_id(0x3f1), None);
    }

    #[test]
    fn scripted_palette_rows_follow_the_units_tab_start() {
        for (i, palette) in UnitPalette::ALL.into_iter().enumerate() {
            assert_eq!(UnitPalette::at(55, 59 + i as u32), Some(palette));
            assert_eq!(UnitPalette::from_id(0x406 + i as u32), Some(palette));
        }
        assert_eq!(UnitPalette::at(55, 58), None);
        assert_eq!(UnitPalette::at(55, 65), None);
        assert_eq!(UnitPalette::from_id(0x405), None);
    }

    #[test]
    fn palette_changes_refresh_only_the_owning_editor() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        let other = tab(&mut Rec::default());
        let s = EE_SCREENS_SEUN_CLASS_SELECTABLE | EE_SCREENS_SEUN_CLASS_PLAYER;
        r.classes = vec![s | EE_SCREENS_SEUN_CLASS_LAND, s | EE_SCREENS_SEUN_CLASS_SEA];
        u.refresh_unit_list(&mut r);
        assert_eq!(u.model.lock().unit_classes.ids.as_ref(), [100]);
        u.model.lock().unit_palette = UnitPalette::Naval;
        u.refresh_unit_list(&mut r);
        assert_eq!(u.model.lock().unit_classes.ids.as_ref(), [101]);
        assert_eq!(other.model.lock().unit_palette, UnitPalette::Land);
    }

    #[test]
    fn palettes_follow_the_original_chain() {
        let hero_air = EE_SCREENS_SEUN_CLASS_HERO | EE_SCREENS_SEUN_CLASS_AIR;
        assert!(in_palette(hero_air, EE_SCREENS_SEUN_PALETTE_HEROES));
        let air_building = EE_SCREENS_SEUN_CLASS_AIR | EE_SCREENS_SEUN_CLASS_BUILDING;
        assert!(in_palette(air_building, EE_SCREENS_SEUN_PALETTE_AIR));
        let building_land = EE_SCREENS_SEUN_CLASS_BUILDING | EE_SCREENS_SEUN_CLASS_LAND;
        assert!(in_palette(building_land, EE_SCREENS_SEUN_PALETTE_STRUCTURES));
        assert!(in_palette(EE_SCREENS_SEUN_CLASS_LAND | EE_SCREENS_SEUN_CLASS_SEA, EE_SCREENS_SEUN_PALETTE_LAND));
        assert!(in_palette(EE_SCREENS_SEUN_CLASS_SEA, EE_SCREENS_SEUN_PALETTE_NAVAL));
        assert!(in_palette(EE_SCREENS_SEUN_CLASS_SPACE, EE_SCREENS_SEUN_PALETTE_AIR));
        assert!(in_palette(0, EE_SCREENS_SEUN_PALETTE_RESOURCES));
        let s = EE_SCREENS_SEUN_CLASS_SELECTABLE;
        assert!(placeable(s | EE_SCREENS_SEUN_CLASS_GAIA, 0) && !placeable(s | EE_SCREENS_SEUN_CLASS_GAIA, 1));
        assert!(placeable(s | EE_SCREENS_SEUN_CLASS_PLAYER, 1) && !placeable(s | EE_SCREENS_SEUN_CLASS_PLAYER, 2));
        assert!(!placeable(EE_SCREENS_SEUN_CLASS_GAIA | EE_SCREENS_SEUN_CLASS_PLAYER, 0));
    }

    #[test]
    fn refresh_lists_only_on_a_change_and_selects_the_first_line() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        let s = EE_SCREENS_SEUN_CLASS_SELECTABLE | EE_SCREENS_SEUN_CLASS_PLAYER;
        r.classes =
            vec![s | EE_SCREENS_SEUN_CLASS_LAND, s | EE_SCREENS_SEUN_CLASS_SEA, s, s | EE_SCREENS_SEUN_CLASS_LAND];
        r.log.clear();
        u.refresh_unit_list(&mut r);
        assert_eq!(u.model.lock().unit_classes.ids.as_ref(), [100, 103]);
        assert_eq!(u.model.lock().unit_classes.selected, Some(0));
        assert_eq!(logged(&r, EE_SCREENS_SEUN_OP_CLEAR_GHOSTS), [[1, 0, 0, 0]]);
        assert_eq!((u.state().layer, u.state().sort_mode, u.state().type_mode), (1, 0, 0));
        r.log.clear();
        u.refresh_unit_list(&mut r);
        assert!(r.log.is_empty());
        // World checked: gaia's classes, the combo hidden
        UnitFilter::World.select(&mut u.model.lock().unit_filters);
        u.refresh_unit_list(&mut r);
        assert!(u.model.lock().unit_classes.ids.as_ref().is_empty());
        assert!(!u.model.lock().player_selector.visible);
        assert_eq!(u.current_player(), 0);
        UnitFilter::Players.select(&mut u.model.lock().unit_filters);
        for filter in UnitFilter::SORTS {
            r.log.clear();
            filter.select(&mut u.model.lock().unit_filters);
            u.refresh_unit_list(&mut r);
            assert!(u.model.lock().player_selector.visible);
            assert_eq!(u.current_player(), 3);
        }
    }

    #[test]
    fn selecting_a_class_starts_the_right_placement() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        u.select_unit_type(&mut r);
        assert!(!u.state().placing);
        {
            let classes = &mut u.model.lock().unit_classes;
            classes.ids = (0..5).collect();
            assert!(classes.select(4));
        }
        r.place = (3, 0, 0);
        u.select_unit_type(&mut r);
        assert!(!u.state().placing);
        r.place = (3, 1, EE_SCREENS_SEUN_KIND_WALL);
        r.log.clear();
        u.select_unit_type(&mut r);
        assert!(u.state().placing && u.state().placing_wall && !u.state().placing_gate);
        assert_eq!(logged(&r, EE_SCREENS_SEUN_OP_START_BUILD), [[3, 4, 0, 0]]);
        assert_eq!(logged(&r, EE_SCREENS_SEUN_OP_POST_GHOST), [[4, 3, 0, 0]]);
        // a gate next: the wall tool cancelled first
        r.place = (3, 1, EE_SCREENS_SEUN_KIND_GATE);
        r.log.clear();
        u.select_unit_type(&mut r);
        assert_eq!(logged(&r, EE_SCREENS_SEUN_OP_CANCEL_BUILD), [[0, 0, 0, 0]]);
        assert!(u.state().placing_gate && !u.state().placing_wall && !u.state().gate_held);
        u.end_gate(&mut r);
        assert!(!u.state().placing && !u.state().placing_gate);
    }

    #[test]
    fn the_cargo_keeps_its_line_or_takes_the_last() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        r.cargo = vec![2, 0, 1];
        u.show_cargo(true);
        u.update_selection(&mut r);
        {
            let cargo = &mut u.model.lock().cargo;
            assert!(cargo.shown);
            assert_eq!(cargo.ids.as_ref(), [20, 0, 1]);
            assert_eq!(cargo.selected_id(), Some(20));
            cargo.select(2);
        }
        r.cargo = vec![2];
        u.update_selection(&mut r);
        assert_eq!(u.model.lock().cargo.selected_id(), Some(1));
        r.cargo.clear();
        u.update_selection(&mut r);
        assert_eq!(u.model.lock().cargo.selected, None);
    }

    #[test]
    fn the_tools_cancel_reads_the_player_ends_then_unloads() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        r.log.clear();
        u.cancel_gate(&mut r, 77);
        let ops: Vec<u32> = r.log.iter().map(|(o, _)| *o).collect();
        let at = |o: u32| ops.iter().position(|&x| x == o).unwrap();
        assert!(at(EE_SCREENS_SEUN_OP_GATE_PLAYER) < at(EE_SCREENS_SEUN_OP_GATE_HIGHLIGHTS));
        assert!(at(EE_SCREENS_SEUN_OP_GATE_HIGHLIGHTS) < at(EE_SCREENS_SEUN_OP_UNLOAD_GATE));
        assert_eq!(*ops.last().unwrap(), EE_SCREENS_SEUN_OP_UNLOAD_GATE);
        r.log.clear();
        u.cancel_wall(&mut r, 78);
        let ops: Vec<u32> = r.log.iter().map(|(o, _)| *o).collect();
        assert_eq!(ops.first(), Some(&EE_SCREENS_SEUN_OP_WALL_PLAYER));
        assert_eq!(ops.last(), Some(&EE_SCREENS_SEUN_OP_UNLOAD_WALL));
    }

    #[test]
    fn clicks_and_lassos_release_once_and_leaving_cancels_the_gesture() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        let move_to = |host: &mut Rec, buttons, x, y| {
            host.buttons = buttons;
            u.mouse_move(host, x, y);
        };
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_L_PRESSED, 300.0, 80.0);
        assert!(r.capture);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_L_RELEASED, 301.0, 81.0);
        assert!(!r.capture);
        assert_eq!(r.selections, [(u.mouse_click, None)]);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_L_PRESSED, 300.0, 80.0);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_L_DOWN, 100.0, 700.0);
        assert!(u.model.lock().unit_selection.outline().is_some());
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_L_RELEASED, 100.0, 700.0);
        assert_eq!(r.selections[1].0, u.lasso);
        assert_eq!(r.selections[1].1.unwrap().left, 225.0);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_L_PRESSED, 300.0, 80.0);
        u.leave(&mut r);
        assert!(!r.capture);
        assert_eq!(r.selections.len(), 2);
    }

    #[test]
    fn right_click_deletes_but_turning_and_losing_capture_do_not() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        let move_to = |host: &mut Rec, buttons, x| {
            host.buttons = buttons;
            u.mouse_move(host, x, 100.);
        };
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_R_PRESSED, 240.);
        assert!(!u.model.lock().unit_command.active);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_R_PRESSED, 300.);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_R_RELEASED, 301.);
        assert_eq!(r.deletions, 1);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_R_PRESSED, 300.);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_R_DOWN, 335.);
        assert_eq!(r.rotations[0].0, u.rotate_units);
        assert_eq!(Some(r.rotations[0].1), u.model.lock().unit_command.facing);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_R_DOWN, 335.);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_R_RELEASED, 301.);
        assert_eq!(r.rotations.len(), 1);
        assert_eq!(u.model.lock().unit_command.facing, None);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_R_PRESSED, 300.);
        move_to(&mut r, 0, 300.);
        assert!(!u.model.lock().unit_command.active);
        move_to(&mut r, EE_SCREENS_SEUN_MOUSE_R_PRESSED, 300.);
        u.leave(&mut r);
        assert!(!u.model.lock().unit_command.active);
        assert_eq!(r.deletions, 1);
    }

    #[test]
    fn the_mouse_places_cancels_and_holds_gates() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        r.pick = (77, 1);
        r.buttons = EE_SCREENS_SEUN_MOUSE_L_DOUBLE;
        u.mouse_move(&mut r, 300.0, 200.0);
        assert!(u.state().placing && u.state().placing_gate && u.state().gate_held);
        assert_eq!(logged(&r, EE_SCREENS_SEUN_OP_HOLD_GATE), [[77, 0, 0, 0]]);
        r.buttons = EE_SCREENS_SEUN_MOUSE_L_DOWN;
        u.mouse_move(&mut r, 300.0, 200.0);
        assert!(u.state().gate_held);
        r.buttons = 0;
        u.mouse_move(&mut r, 300.0, 200.0);
        assert!(!u.state().gate_held);
        u.end_gate(&mut r);
        // placing a unit: the unit under the mouse tracked, a right release cancels
        u.model.lock().unit_state.placing = true;
        r.buttons = EE_SCREENS_SEUN_MOUSE_L_PRESSED;
        r.log.clear();
        u.mouse_move(&mut r, 300.0, 200.0);
        assert_eq!(u.under_mouse(), 77);
        assert_eq!(logged(&r, EE_SCREENS_SEUN_OP_PLACE_UNIT), [[3, 0, 0, 0]]);
        assert_eq!(logged(&r, EE_SCREENS_SEUN_OP_LOCK), [[1, 0, 0, 0], [0, 0, 0, 0]]);
        r.buttons = EE_SCREENS_SEUN_MOUSE_R_RELEASED;
        u.mouse_move(&mut r, 300.0, 200.0);
        assert!(!u.state().placing);
        assert_eq!(u.under_mouse(), -1);
    }

    #[test]
    fn placement_snapshot_retains_transport_id_and_clears_on_leave() {
        fn shared<T: Send + Sync>() {}
        shared::<UnitTab>();
        let mut r = Rec::default();
        let u = tab(&mut r);
        u.set_under_mouse(73);
        assert_eq!(u.under_mouse(), 73);
        u.leave(&mut r);
        assert_eq!(u.under_mouse(), -1);
    }

    #[test]
    fn the_destructor_releases_everything_once() {
        let mut r = Rec::default();
        let u = tab(&mut r);
        r.log.clear();
        u.destroy(&mut r);
        assert!(r.log.iter().all(|(op, _)| *op == EE_SCREENS_SEUN_OP_RELEASE));
        let released = logged(&r, EE_SCREENS_SEUN_OP_RELEASE);
        assert_eq!(released.len(), 7);
    }
}
