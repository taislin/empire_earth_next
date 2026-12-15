//! TEST ONLY: the scripted scenario editor's steps (EE-SIM.exe --editor-script; was EESimEditor.cpp's
//! `EESimEditorStep`): one script line's command built and run as a step on the UI thread (the host's
//! `ee_simcpp_sed_run`: an action of its own in the UI thread's action queue, so under the UI copy lock and the
//! world's write lock, as every editor action runs, then a marker; the clock pinned by step). The language is
//! [`super::editor`]'s; the C++ objects are reached through [`super::sed_host`].
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use crate::gamecpp as gc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::GeTransformation;
use ee_render::gx::cformat::{atof, strtoul_0};

use super::editor::Step;
use super::options::c_atol;
use super::sed_digest::{self as d, g, head_of, rect_text};
use super::sed_host::{self as x, h, hf, hs, ht, EeSimDriverSed as O};
use crate::screens::editor_form::{
    EE_SCREENS_SEFM_CLEAR_SELECTION, EE_SCREENS_SEFM_DESELECT_FIRST, EE_SCREENS_SEFM_DESELECT_UNIT,
    EE_SCREENS_SEFM_RESUME_GROUP, EE_SCREENS_SEFM_SELECT_UNIT, EE_SCREENS_SEFM_SET_GAME_VIEW,
    EE_SCREENS_SEFM_STORE_GROUP,
};
use crate::screens::editor_tscreen::EE_SCREENS_SETS_SCREEN_REFRESH;
use crate::screens::hud_ctl::EeScreensPoint;
use crate::screens::mouse_modes::EeScreensSeUnitParts;

// the editor's long-lived actions (the tabs keep one of each and post it again)
static ROTATE: AtomicUsize = AtomicUsize::new(0);
static MOVE: AtomicUsize = AtomicUsize::new(0);
static PLACE: AtomicUsize = AtomicUsize::new(0);

/// The action in `slot`, made of `kind` the first time.
fn kept(slot: &AtomicUsize, kind: u32) -> usize {
    if slot.load(Ordering::Relaxed) == 0 {
        slot.store(x::sea_new(kind, 0, &[]), Ordering::Relaxed);
    }
    slot.load(Ordering::Relaxed)
}

// the editor's whole actions' kinds (ee/EESEARust.h kSEA*)
const SEA_QUICK_SAVE: u32 = 4;
const SEA_ROTATE: u32 = 6;
const SEA_PAINT_AREA: u32 = 7;
const SEA_BLANK_MAP: u32 = 8;
const SEA_RANDOM_MAP: u32 = 9;
const SEA_PLACE_WALL: u32 = 10;
const SEA_PLACE_GATE: u32 = 11;
const SEA_PLACE_UNIT: u32 = 12;
const SEA_MOVE_UNIT: u32 = 13;
const SEA_DELETE_UNIT: u32 = 14;
// the paints (kSEAPaint*)
use crate::screens::editor_actions::SePaintKind;
// the messages (ee/EEMessageID.h)
const MESSAGE_SELECT_UNIT: i64 = 0x48;
const MESSAGE_ADD_UNIT_TO_SELECTED_GROUP: i64 = 0x49;
const MESSAGE_UNSELECT_ALL_UNITS: i64 = 0x4b;
const MESSAGE_SELECT_UNITS: i64 = 0x4e;
const MESSAGE_ADD_UNITS_TO_SELECTED_GROUP: i64 = 0x4f;
const MESSAGE_ADD_AND_REMOVE_UNITS: i64 = 0x50;
const MESSAGE_ALWAYS_ADD_UNIT_TO_SELECTED_GROUP: i64 = 0x76;
// the trigger tab's members (editor_tscreen_ffi.rs EE_SCREENS_SETS_*)
const SETS_ALPHA_SORT: u32 = 1;
const SETS_SELECT_ENTRY: u32 = 2;
const SETS_CHOOSE_ENTRY: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TriggerSlider {
    Hour,
    Effect(usize),
}

/// Scripts address controls by either their resource IDs or their original form indices.
fn trigger_slider(word: &str, effect_start: Option<u32>) -> Option<TriggerSlider> {
    use crate::screens::editor_tscreen::sliders::{COUNT, FIRST};
    let index = match word.strip_prefix('%').map(strtoul_0) {
        Some(x::CONDITION_HOUR_INDEX) => return Some(TriggerSlider::Hour),
        Some(index) => index.checked_sub(effect_start?)?,
        None => match strtoul_0(word) {
            0x942 => return Some(TriggerSlider::Hour),
            id => id.checked_sub(FIRST)?,
        },
    };
    (index < COUNT as u32).then_some(TriggerSlider::Effect(index as usize))
}

/// The former trigger tab radios occupied logical indices 98..=102.
fn trigger_radio(word: &str) -> Option<u32> {
    use crate::screens::editor_tscreen::EE_SCREENS_SETS_TAB_FIRST;
    let page = match word.strip_prefix('%') {
        Some(index) => strtoul_0(index).checked_sub(98)?,
        None => strtoul_0(word).checked_sub(EE_SCREENS_SETS_TAB_FIRST)?,
    };
    (page < 5).then_some(page)
}

/// Scripts use the index of the old radio control or its control id.
fn object_radio(word: &str) -> Option<crate::screens::editor_object::ObjectMode> {
    use crate::screens::editor_object::ObjectMode;
    match word.strip_prefix('%') {
        Some(index) => match strtoul_0(index) {
            228 => Some(ObjectMode::Map),
            229 => Some(ObjectMode::Specification),
            _ => None,
        },
        None => match strtoul_0(word) {
            0x834 => Some(ObjectMode::Map),
            0x835 => Some(ObjectMode::Specification),
            _ => None,
        },
    }
}

/// The Instructions controls retain their original script indices. Hints and History share the retail id 0x457.
fn instruction_control(word: &str, first: u32) -> Option<u32> {
    use crate::screens::editor_instructions::{HISTORY, LOCALIZATION};
    use ee_render::gx::cformat::strtoul_0;
    if let Some(index) = word.strip_prefix('%') {
        return Some(match strtoul_0(index).checked_sub(first)? {
            7 => 0x453,
            8 => 0x455,
            9 => 0x457,
            10 => HISTORY,
            11 => 0x44d,
            12 => 0x44f,
            13 => 0x451,
            14 => 0x458,
            15 => 0x459,
            17 => LOCALIZATION,
            _ => return None,
        });
    }
    match strtoul_0(word) {
        id @ (0x453 | 0x455 | 0x457 | HISTORY | LOCALIZATION | 0x44d | 0x44f | 0x451 | 0x458 | 0x459) => Some(id),
        _ => None,
    }
}

#[test]
fn instructions_script_addresses_are_relative_to_the_tab() {
    assert_eq!(instruction_control("0x453", 896), Some(0x453));
    assert_eq!(instruction_control("0x455", 896), Some(0x455));
    assert_eq!(instruction_control("%889", 896), None);
    assert_eq!(instruction_control("%889", 880), Some(0x457));
    assert_eq!(instruction_control("%906", 896), Some(crate::screens::editor_instructions::HISTORY));
}

#[cfg(not(test))]
fn instruction_id(word: &str) -> Option<u32> {
    instruction_control(word, super::sed_host::editor_snapshot().instructions.first_index)
}

fn object_number(word: &str) -> Option<crate::screens::editor_object::ObjectNumber> {
    use crate::screens::editor_object::ObjectNumber;
    match (word, strtoul_0(word)) {
        ("%231", _) | (_, 0x837) => Some(ObjectNumber::Minimum),
        ("%233", _) | (_, 0x838) => Some(ObjectNumber::Maximum),
        ("%253", _) | (_, 0x84a) => Some(ObjectNumber::AttributeMin),
        ("%255", _) | (_, 0x84c) => Some(ObjectNumber::AttributeMax),
        _ => None,
    }
}

fn object_category(word: &str) -> Option<crate::screens::editor_object::ObjectCategory> {
    use crate::screens::editor_object::ObjectCategory;
    match word.strip_prefix('%').map(strtoul_0) {
        Some(238) => Some(ObjectCategory::Family),
        Some(240) => Some(ObjectCategory::Class),
        None if strtoul_0(word) == 0x841 => Some(ObjectCategory::Class),
        _ => None,
    }
}

fn object_reference(word: &str) -> Option<crate::screens::editor_object::ObjectReference> {
    use crate::screens::editor_object::ObjectReference;
    match word.strip_prefix('%').map(strtoul_0) {
        Some(242) => Some(ObjectReference::Parent),
        Some(246) => Some(ObjectReference::Area),
        Some(249) => Some(ObjectReference::Near),
        Some(_) => None,
        None if strtoul_0(word) == 0x849 => Some(ObjectReference::Near),
        None => ObjectReference::from_id(strtoul_0(word)),
    }
}

fn object_player(word: &str) -> Option<crate::screens::editor_object::ObjectPlayer> {
    use crate::screens::editor_object::ObjectPlayer;
    match word.strip_prefix('%').map(strtoul_0) {
        Some(236) => Some(ObjectPlayer::Owner),
        Some(259) => Some(ObjectPlayer::VisibleBy),
        Some(263) => Some(ObjectPlayer::SelectedBy),
        Some(_) => None,
        // Owner, family and class shared an ID. A lookup by ID still selects class.
        None if strtoul_0(word) == 0x841 => None,
        None => ObjectPlayer::from_id(strtoul_0(word)),
    }
}

fn object_choice(word: &str) -> Option<crate::screens::editor_object::ObjectChoice> {
    use crate::screens::editor_object::ObjectChoice;
    match word.strip_prefix('%').map(strtoul_0) {
        Some(248) => Some(ObjectChoice::Proximity),
        Some(251) => Some(ObjectChoice::Attribute),
        Some(261) => Some(ObjectChoice::State),
        Some(_) => None,
        // Form::control_by_id searches backwards. ID 0x849 selected the later
        // near-object list, so only the indexed slot selects proximity.
        None if strtoul_0(word) == 0x849 => None,
        None => ObjectChoice::from_id(strtoul_0(word)),
    }
}

fn object_filter(word: &str) -> Option<crate::screens::editor_object::ObjectFilter> {
    use crate::screens::editor_object::ObjectFilter;
    match word.strip_prefix('%').map(strtoul_0) {
        Some(245) => Some(ObjectFilter::Area),
        Some(247) => Some(ObjectFilter::Near),
        Some(250) => Some(ObjectFilter::Attribute),
        Some(258) => Some(ObjectFilter::VisibleBy),
        Some(260) => Some(ObjectFilter::HasState),
        Some(262) => Some(ObjectFilter::SelectedBy),
        Some(_) => None,
        None => ObjectFilter::from_id(strtoul_0(word)),
    }
}

fn object_flag(word: &str) -> Option<crate::screens::editor_object::ObjectFlag> {
    use crate::screens::editor_object::ObjectFlag;
    match (word, strtoul_0(word)) {
        ("%234", _) | (_, 0x844) => Some(ObjectFlag::Dynamic),
        ("%257", _) | (_, 0x857) => Some(ObjectFlag::Percent),
        _ => None,
    }
}

/// Scripted list selection clamps the requested index before calling SelectEntry, even
/// when that leaves the selection unchanged. A stale iced click is handled separately.
fn scripted_trigger_row(requested: u32, count: usize) -> Option<u32> {
    Some(requested.min(count.checked_sub(1)? as u32))
}

const SETS_DEC_PRIORITY: u32 = 5;
const SETS_DELETE_ENTRY: u32 = 6;
const SETS_DUPLICATE_ENTRY: u32 = 7;
const SETS_SHOW_TAB: u32 = 8;
const SETS_INC_PRIORITY: u32 = 16;
const SETS_NEW_ENTRY: u32 = 18;
const SETS_SELECT_NAME: u32 = 20;
// the unit tab's (editor_unit_ffi.rs EE_SCREENS_SEUN_*)
const SEUN_GET_UNDER_MOUSE: u32 = 22;
const SEUN_GET_FLAGS: u32 = 23;
const SEUN_GET_LISTED_MODE: u32 = 24;
const SEUN_GET_LISTED_SORT: u32 = 25;
const SEUN_GET_LISTED_LAYER: u32 = 26;
// the sub-screens' (EE_SCREENS_SESC_*)

/// An identity transformation turned by `yaw` (SetOrientationYPR) and put at (x, y, z) (SetPosition).
fn placed(yaw: f32, x: f32, y: f32, z: f32) -> GeTransformation {
    let mut t = GeTransformation::IDENTITY;
    t.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
    t.m[0][3] = x;
    t.m[1][3] = y;
    t.m[2][3] = z;
    t
}

/// A tile's height, 0 off the map.
fn tile_height(tx: i32, ty: i32) -> f32 {
    let tile = crate::gamecpp::gameops_direct::map_tile(0, &[tx as i64, ty as i64], &[]) as usize;
    if tile != 0 {
        crate::gamecpp::gameops_direct::tile_height_f(tile, &[], &[]) as f32
    } else {
        0.0
    }
}

/// `sscanf(text, "%ld,%ld")`: both numbers.
pub fn two_longs(text: &str) -> Option<(i32, i32)> {
    fn number(b: &[u8], mut i: usize) -> Option<(i32, usize)> {
        while i < b.len() && (b[i] == b' ' || (9..=13).contains(&b[i])) {
            i += 1;
        }
        let start = i;
        if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
            i += 1;
        }
        let digits = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == digits {
            return None;
        }
        Some((std::str::from_utf8(&b[start..i]).ok()?.parse::<i64>().ok()? as i32, i))
    }
    let b = text.as_bytes();
    let (x, i) = number(b, 0)?;
    if b.get(i) != Some(&b',') {
        return None;
    }
    let (y, _) = number(b, i + 1)?;
    Some((x, y))
}

/// A unit by its id, or "@X,Y": the last unit (a player's, not the world's) on that tile.
pub fn unit_ref(word: &str) -> u32 {
    let Some(rest) = word.strip_prefix('@') else { return strtoul_0(word) as u32 };
    let Some((tx, ty)) = two_longs(rest) else { return 0xffff_ffff };
    if gc::records::g_rts().mMap.is_null() {
        return 0xffff_ffff;
    }
    let tile = crate::gamecpp::gameops_direct::map_tile(0, &[tx as i64, ty as i64], &[]) as usize;
    let mut id: u32 = 0xffff_ffff;
    for u in gc::map::tile_units(tile) {
        if u != 0 {
            let p = h(O::NodeUnitPlayer, u, &[]) as usize;
            if p != 0 && gc::player_id(p) != 0 {
                id = gc::unit_id(u) as u32;
            }
        }
    }
    id
}

/// The ghosts put on the tile (X, Y) as EEPreviewPlacement puts them under the mouse over the map: each on the tile
/// (a farm ghost on its slot), at the tile's centre (an even size: its corner) at the mesh's height, FillSquare
/// deciding whether it can be placed, its tile from its class.
fn put_ghosts(
    owner: &'static crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
    tx: i32,
    ty: i32,
) {
    let guard = session.ghost_units.section.lock();
    session.ghost_units.set_visible(true);
    use ee_sim::{app::ghosts, units::obj_fields::GhostKey};
    let n = owner.inspect(std::panic::Location::caller(), ghosts::count_in);
    for i in 0..n {
        let Some((id, class, multiple)) = owner.update(std::panic::Location::caller(), |world| {
            let id = ghosts::at_in(world, i)?;
            let fields = &mut world.ghost_mut(id)?.fields;
            (fields.mTileX, fields.mTileY) = (tx, ty);
            let class = GhostKey::Handle(id.to_raw()).snapshot_in(world)?.class;
            Some((id, class, ghosts::count_in(world) != 1))
        }) else {
            continue;
        };
        // Keep the recorded farm-slot calculation outside the arena borrow.
        let [gx, gy] = if matches!(class.kind, 0x2a | 0x33a) && multiple {
            let slot = ee_sim::units::uu_ffi::slot_tile(tx, ty, i as i32);
            owner.update(std::panic::Location::caller(), |world| {
                if let Some(ghost) = world.ghost_mut(id) {
                    (ghost.fields.mTileX, ghost.fields.mTileY) = (slot[0], slot[1]);
                }
            });
            slot
        } else {
            [tx, ty]
        };
        let half = if class.size & 1 == 0 { 0.0f32 } else { 0.5f32 };
        let px = gx as f32 + half;
        let py = gy as f32 + half;
        let mut pz = 0.0f32;
        if h(O::MapGetTile, 0, &[gx as i64, gy as i64]) != 0 {
            let map = h(O::WorldMap, 0, &[]) as usize;
            // the tile under the point exists
            pz = crate::gamecpp::rast::terrain_of(map).mesh_z(px, py);
            if pz < 0.0 {
                pz = 0.0;
            }
        }
        owner.update(std::panic::Location::caller(), |world| {
            if let Some(ghost) = world.ghost_mut(id) {
                let m = &mut ghost.transformation.m;
                (m[0][3], m[1][3], m[2][3]) = (px, py, pz);
            }
        });
        gc::ghost_preview::fill_ghost_square(owner, session, id.to_raw());
        let Some([gx, gy]) =
            owner.update(std::panic::Location::caller(), |world| ghosts::locate(world, id, [px, py, pz]))
        else {
            continue;
        };
        if h(O::MapGetTile, 0, &[gx as i64, gy as i64]) == 0 {
            owner.update(std::panic::Location::caller(), |world| {
                if let Some(ghost) = world.ghost_mut(id) {
                    ghost.fields.mCanPlace = false;
                }
            });
        }
    }
    drop(guard);
}

/// Copy each tile and its placement result from the same world, in list order.
fn ghost_text(owner: &crate::sim_world::WorldCell, session: &ee_sim::world::game_hooks::SharedWorld) -> String {
    let _guard = session.ghost_units.section.lock();
    owner.inspect(std::panic::Location::caller(), |world| {
        use ee_sim::units::obj_fields::GhostKey;
        let mut s = "  ghosts".to_string();
        for i in 0..ee_sim::app::ghosts::count_in(world) {
            let Some(g) = GhostKey::Index(i).snapshot_in(world) else {
                s.push_str(" 0@0,0-");
                continue;
            };
            s += &format!(
                " {}@{},{}{}",
                g.class.kind as i32,
                g.fields.mTileX,
                g.fields.mTileY,
                if g.fields.mCanPlace { "+" } else { "-" }
            );
        }
        s
    })
}

fn clear_ghosts(owner: &'static crate::sim_world::WorldCell, session: &ee_sim::world::game_hooks::SharedWorld) {
    #[cfg(test)]
    let _ = owner;
    let guard = session.ghost_units.section.lock();
    #[cfg(not(test))]
    crate::gamecpp::world::clear_ghosts(owner);
    drop(guard);
}

/// An elevation file's heights: a ridge of land rising to 300 across the middle, water down to -200 at the two
/// ends (row by row, as shorts).
pub fn elevation_heights(width: i32, height: i32) -> Vec<i16> {
    let mut data = Vec::with_capacity((width * height).max(0) as usize);
    for yy in 0..height {
        for xx in 0..width {
            data.push((300 - ((2 * yy - height).abs() * 500) / height + (xx * 37) % 41 - 20) as i16);
        }
    }
    data
}

/// An elevation file pair: NAME.txt holds "W H", NAME.dat W x H shorts.
fn write_elevation_file(name: &str, width: i32, height: i32) {
    const DIRECTORY: &str = "data\\Scenarios\\Elevation Maps\\";
    let dir = x::spec_in(DIRECTORY);
    crate::gamecpp::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(dir, 0).create_directory();
    gc::h(gc::O::FxFileSpecDelete, dir, &[]);
    let data: Vec<u8> = elevation_heights(width, height).iter().flat_map(|v| v.to_le_bytes()).collect();
    let info = format!("{width} {height}\n");
    for (extension, bytes) in [(".dat", data.as_slice()), (".txt", info.as_bytes())] {
        let file = x::spec_in(DIRECTORY);
        hs(O::SpecSetFile, file, &format!("{name}{extension}"));
        gc::spec_create(file);
        if h(O::SpecOpenWrite, file, &[]) == 0 {
            ee_base::fs::CppFile(file as *mut _).as_file_mut().write_bytes(bytes);
            crate::gamecpp::gameops_direct::file_close(file, &[], &[]);
        }
        gc::h(gc::O::FxFileSpecDelete, file, &[]);
    }
}

/// A paint action over an area, posted when it paints anything.
fn paint(kind: SePaintKind, area: [i32; 4]) {
    #[cfg(not(test))]
    {
        let action = crate::screens::ui14a_direct::editor_paint(kind);
        let [l, t, r, b] = area;
        if crate::screens::editor_actions_ffi::ee_screens_sea_paint_set_area(&action.paint, l, t, r, b) != 0 {
            x::post_action(action.owner.handle());
        }
    }
    #[cfg(test)]
    let _ = (kind, area);
}
/// The text of a word ('_' a space).
fn spaced(word: Option<&String>) -> String {
    word.map_or_else(String::new, |w| w.replace('_', " "))
}

type Code<'a> = Box<dyn FnMut(&mut Vec<String>) + 'a>;

/// One script line's command (its words) -> its output lines (`Step::Done`), `Unknown`, or `Unfinished` (the step
/// did not finish within a minute).
pub fn step(w: &[String]) -> Step {
    let Some(c) = w.first().map(String::as_str) else { return Step::Unknown };
    // Reject unknown commands before waiting on the UI. The closure only borrows
    // these words, so rebuild it on the UI thread from its owned copy.
    with_command(w, None, |_| {
        // Drain load text actions before queuing a form read. Synchronizing from
        // inside the step would leave those actions behind the read.
        if matches!(c, "form" | "players" | "unittab" | "formstate") {
            d::sync_load_thread();
        }
        super::sed_run::run(w)
    })
}

pub(super) fn execute(
    w: &[String],
    owner: &'static crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
) -> Step {
    with_command(w, Some((owner, session)), |mut code| {
        let mut out = Vec::new();
        code(&mut out);
        Step::Done(out)
    })
}

fn with_command(
    w: &[String],
    session: Option<(&'static crate::sim_world::WorldCell, &ee_sim::world::game_hooks::SharedWorld)>,
    run: impl FnOnce(Code<'_>) -> Step,
) -> Step {
    let l = |i: usize| if i < w.len() { c_atol(&w[i]) } else { 0 };
    let f = |i: usize| if i < w.len() { atof(&w[i]) as f32 } else { 0.0 };
    let c = w[0].as_str();
    let w1 = w.get(1).map_or("", |s| s.as_str());
    // Command probing constructs a closure but never executes it. Only the
    // thread that actually runs the command supplies a placement session.
    let target = || session.expect("editor commands execute on their UI session");
    let owner = || target().1;
    let placement = || crate::gamecpp::ghost_preview::PlacementOwner::new(target().0, owner());
    let code: Code = match c {
        "tab" => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            crate::screens::editor_form_ffi::select_tab(l(1) as u32);
        }),
        "blank" => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            crate::screens::editor_map_ffi::capture_blank_map_inputs();
            x::deref(x::sea_new(SEA_BLANK_MAP, 0, &[l(1), l(2), l(3)]));
        }),
        "random" => Box::new(|_: &mut Vec<String>| x::deref(x::sea_new(SEA_RANDOM_MAP, 0, &[l(1), l(2)]))),
        "terrain" => Box::new(|_: &mut Vec<String>| {
            let color = h(O::TerrainColorType, 0, &[l(1) as i64]);
            let a = SePaintKind::Terrain { terrain: l(1), texture: color as i32 };
            paint(a, [l(2), l(3), l(4), l(5)]);
        }),
        "bulldoze" => Box::new(|_: &mut Vec<String>| {
            let a = SePaintKind::Bulldozer;
            paint(a, [l(1), l(2), l(3), l(4)]);
        }),
        "elevation" => Box::new(|_: &mut Vec<String>| {
            use crate::screens::editor_elevation::ElevationTool;
            let tool = match w1 {
                "raise" => ElevationTool::Hills,
                "hills" => ElevationTool::Cliffs,
                _ => ElevationTool::CliffPaths,
            };
            x::select_elevation_tool(tool);
            let a = SePaintKind::Elevation { level: l(2) as i8 };
            paint(a, [l(3), l(4), l(5), l(6)]);
        }),
        "area" => Box::new(|_: &mut Vec<String>| {
            let a = x::sea_new(SEA_PAINT_AREA, 0, &[l(1), l(2)]);
            // SAFETY: the action's Rust record
            x::ee_screens_sew_area_corner(x::sea_action(a), l(3) as i32, l(4) as i32);
            x::deref(a);
        }),
        "place" => Box::new(|_: &mut Vec<String>| {
            // place PLAYER TYPE X Y YAW [ANIMATION]
            let a = x::sea_new(SEA_PLACE_UNIT, 0, &[]);
            let t = placed(f(5), f(3), f(4), tile_height(f(3) as i32, f(4) as i32));
            let animation = if w.len() > 6 { l(6) } else { 7 };
            x::ee_screens_sew_place_push(x::sea_action(a), l(1) as i32, l(2) as i32, &t.m, animation as i32);
            x::post_action(a);
            x::deref(a);
        }),
        "select" | "toggle" | "add" | "clear" => Box::new(|_: &mut Vec<String>| {
            let a = h(O::ClickNew, 0, &[]) as usize;
            let id = if c == "clear" { 0 } else { unit_ref(w1) };
            let m = match c {
                "select" => x::record(MESSAGE_SELECT_UNIT, Some(id)),
                "toggle" => x::record(MESSAGE_ADD_UNIT_TO_SELECTED_GROUP, Some(id)),
                "add" => x::record(MESSAGE_ALWAYS_ADD_UNIT_TO_SELECTED_GROUP, Some(id)),
                _ => x::record(MESSAGE_UNSELECT_ALL_UNITS, None),
            };
            h(O::ClickSetMessage, a, &[m as i64]);
            x::post_action(a);
            x::deref(a);
        }),
        "mouseclick" => Box::new(|_: &mut Vec<String>| {
            // mouseclick X Y [ROTATING]: EESEAMouseClick::Execute with the mouse at (X, Y)
            hf(O::MouseSetPosition, 0, &[], &[f(1), f(2)]);
            let a = h(O::ClickNew, 0, &[]) as usize;
            hf(O::ClickExecute, a, &[(l(3) != 0) as i64], &[f(1), f(2)]);
            x::deref(a);
        }),
        "lasso" => Box::new(|_: &mut Vec<String>| {
            // lasso select|add|addremove L T R B [TYPE]: EESEALasso with that EEMSelectUnits
            let kind = match w1 {
                "select" => MESSAGE_SELECT_UNITS,
                "add" => MESSAGE_ADD_UNITS_TO_SELECTED_GROUP,
                _ => MESSAGE_ADD_AND_REMOVE_UNITS,
            };
            let a = h(O::LassoNew, 0, &[]) as usize;
            hf(O::LassoSetSelect, a, &[l(6) as i64, kind], &[f(2), f(3), f(4), f(5)]);
            x::post_action(a);
            x::deref(a);
        }),
        "lassorect" => Box::new(|_: &mut Vec<String>| {
            // lassorect L T R B: EESEALasso::SelectInRectangle (deselects, posts)
            let a = h(O::LassoNew, 0, &[]) as usize;
            hf(O::LassoSelectInRectangle, a, &[], &[f(1), f(2), f(3), f(4)]);
            x::deref(a);
        }),
        "units" => Box::new(|out: &mut Vec<String>| {
            // every unit's id, type, player and tile (no hit points: they follow the epochs)
            crate::physics::flush_with_camera(&owner().camera);
            for i in 0..gc::map::num_players() {
                let p = crate::gamecpp::records::g_player(i as usize);
                if p == 0 {
                    continue;
                }
                let mut u = gc::pobj(p).mFirstUnit.raw();
                while u != 0 {
                    out.push(format!(
                        "  unit {} type={} player={i} tile={},{}",
                        gc::unit_id(u) as u32,
                        super::dump::unit_type_raw(u) as i32,
                        (crate::gamecpp::records::rts(u).mTileX as i64) as i32,
                        (crate::gamecpp::records::rts(u).mTileY as i64) as i32
                    ));
                    u = crate::gamecpp::records::unit_next(u);
                }
            }
        }),
        "selection" => Box::new(|out: &mut Vec<String>| out.push(d::selection_line())),
        "rotate" => Box::new(|_: &mut Vec<String>| {
            let a = kept(&ROTATE, SEA_ROTATE);
            // SAFETY: the action's Rust record
            x::ee_screens_sew_rotate(x::sea_action(a), f(1));
        }),
        "delete" => Box::new(|_: &mut Vec<String>| {
            // delete UNIT | delete PLAYER group|first (the player's selection)
            if w.len() > 2 {
                x::deref(x::sea_new(SEA_DELETE_UNIT, 0, &[-1, l(1), (w[2] == "group") as i32]));
            } else {
                x::deref(x::sea_new(SEA_DELETE_UNIT, 0, &[unit_ref(w1) as i32 as i32]));
            }
        }),
        "pickup" => Box::new(|_: &mut Vec<String>| {
            // pickup UNIT: the move's first half (lifted off the map, a ghost at the mouse)
            let a = kept(&MOVE, SEA_MOVE_UNIT);
            // SAFETY: the action's Rust record
            x::ee_screens_sew_pick_up(x::sea_action(a), unit_ref(w1) as u32, placement());
        }),
        "putdown" => Box::new(|_: &mut Vec<String>| {
            // putdown X Y YAW: the picked-up unit's ghosts on the tile, turned, then PutDown
            let a = MOVE.load(Ordering::Relaxed);
            if a == 0 {
                return;
            }
            let guard = owner().ghost_units.section.lock();
            let world = target().0;
            let count = world.inspect(std::panic::Location::caller(), ee_sim::app::ghosts::count_in);
            for k in 0..count {
                let id = world.inspect(std::panic::Location::caller(), |w| ee_sim::app::ghosts::at_in(w, k));
                let t = placed(f(3), l(1) as f32 + 0.5, l(2) as f32 + 0.5, tile_height(l(1), l(2)));
                world.update(std::panic::Location::caller(), |w| {
                    if let Some(ghost) = id.and_then(|id| w.ghost_mut(id)) {
                        ghost.transformation = t;
                        (ghost.fields.mTileX, ghost.fields.mTileY) = (l(1) as i32, l(2) as i32);
                        ghost.fields.mCanPlace = true;
                    }
                });
            }
            drop(guard);
            x::ee_screens_seun_set_under_mouse(x::unit_tab(), -1);
            x::ee_screens_sew_put_down(x::sea_action(a), placement());
        }),
        "wall" => Box::new(|_: &mut Vec<String>| {
            // wall PLAYER TECHNOLOGY X0 Y0 X1 Y1
            let a = x::sea_new(SEA_PLACE_WALL, 0, &[]);
            // SAFETY: the action's Rust record
            x::ee_screens_sew_wall(x::sea_action(a), f(3), f(4), f(5), f(6), l(1) as i32, l(2) as i32);
            x::deref(a);
        }),
        "gate" => Box::new(|_: &mut Vec<String>| {
            // gate PLAYER TECHNOLOGY X Y DIRECTION
            let a = x::sea_new(SEA_PLACE_GATE, 0, &[]);
            // SAFETY: the action's Rust record
            x::ee_screens_sew_gate(
                x::sea_action(a),
                l(3) as i32,
                l(4) as i32,
                l(1) as i32,
                l(2) as i32,
                l(5) as i32,
                placement(),
            );
            x::deref(a);
        }),
        "quicksave" => Box::new(|_: &mut Vec<String>| {
            // quicksave NAME: the toolbar's quick save (written to data\Scenarios)
            let save = hs(O::QuickSaveNew, 0, w1) as usize;
            let a = x::sea_new(SEA_QUICK_SAVE, save, &[]);
            x::post_action(a);
            x::deref(a);
            x::deref(save);
        }),
        "savefile" => Box::new(|out: &mut Vec<String>| {
            // savefile NAME: the body of the quick save NAME
            let name = x::hts(O::SaveTextName, 0, 1, &format!("EEQuickSave{w1}"));
            out.push(format!("savefile {w1}"));
            d::file_digest(&name, out);
        }),
        "elevfile" => Box::new(|out: &mut Vec<String>| {
            // elevfile NAME W H WCUT WDEPTH LHEIGHT LCUT | elevfile -
            if w1 == "-" {
                return x::pick_map(0x75, 0);
            }
            write_elevation_file(w1, l(2), l(3));
            let found = x::select_elevation_file(w1);
            // kSEMapWaterCutoff, kSEMapWaterDepth, kSEMapLandHeight, kSEMapLandCutoff
            for (i, id) in [0x7d, 0x7c, 0x79, 0x78].into_iter().enumerate() {
                x::edit_map(id, l(4 + i).to_string());
            }
            out.push(format!("  elevation file {w1} {}", if found { "listed" } else { "missing" }));
        }),
        "ghost" => Box::new(|out: &mut Vec<String>| {
            // ghost PLAYER TYPE X Y YAW
            let slot = l(1);
            if (0..17).contains(&slot) {
                let player = gc::records::g_player(slot as usize);
                ee_sim::units::ghost_make::create(
                    &mut gc::ghost_preview::footprint(target().0, &owner().ghost_units),
                    i64::from(l(2) as i32),
                    player as u64,
                    f(5),
                    false,
                );
            }
            put_ghosts(target().0, owner(), l(3), l(4));
            out.push(ghost_text(target().0, owner()));
        }),
        "ghostat" => Box::new(|out: &mut Vec<String>| {
            put_ghosts(target().0, owner(), l(1), l(2));
            out.push(ghost_text(target().0, owner()));
        }),
        "placeghost" | "drop" => Box::new(|out: &mut Vec<String>| {
            // placeghost PLAYER [UNIT] | drop [UNIT]
            crate::physics::flush_with_camera(&owner().camera); // the units placed before are in the world, as a person finds them
            let screen = x::unit_tab();
            let word = if c == "drop" { 1 } else { 2 };
            let under = if w.len() > word { unit_ref(&w[word]) as i32 } else { -1 };
            x::ee_screens_seun_set_under_mouse(screen, under);
            let mut placed = true;
            if c == "drop" {
                let a = MOVE.load(Ordering::Relaxed);
                if a != 0 {
                    x::ee_screens_sew_put_down(x::sea_action(a), placement());
                }
            } else {
                let a = kept(&PLACE, SEA_PLACE_UNIT);
                placed = x::ee_screens_sew_place_unit(x::sea_action(a), l(1) as i32, placement()) != 0;
            }
            x::ee_screens_seun_set_under_mouse(screen, -1);
            clear_ghosts(target().0, owner());
            out.push(format!("  placed {}", if placed { "1" } else { "0" }));
        }),
        "cancelmove" => Box::new(|_: &mut Vec<String>| {
            let a = MOVE.load(Ordering::Relaxed);
            if a != 0 {
                // SAFETY: the action's Rust record
                x::ee_screens_sew_cancel(x::sea_action(a));
            }
            clear_ghosts(target().0, owner());
        }),
        // check ID 0|1: SetChecked, which fires the box's checked or unchecked event. The hide-UI box (0x12) shows
        // the UI while checked: EESEEHideUI posts the check state as EESEEChangeViewport's flag, which calls
        // SetGameView(view, flag == false), so checked -> GetIsUIHidden() false (the original's 0x5af4c1, 0x5af55a)
        "check" => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            {
                use crate::screens::editor_trigger::{ClauseEdit, TriggerFlag};
                if let Some(check) = x::player_check(w1) {
                    return crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        *check.value(&mut m.player_checks) = l(2) != 0;
                    });
                }
                if let Some(id) = x::game_option(w1) {
                    return crate::screens::editor_form_ffi::update_model(x::editor(), |model| {
                        if let Some(check) = model.game_options.check(id) {
                            *check = l(2) != 0;
                        }
                    });
                }
                if x::display_epochs(w1) {
                    return crate::screens::editor_form_ffi::set_display_epochs(x::editor(), l(2) != 0);
                }
                if x::toolbar_row(w1) == Some(crate::screens::editor_form::ToolbarRow::HideUi) {
                    crate::screens::editor_form_ffi::show_panels(l(2) != 0);
                    return;
                }
                if let Some(index) = match (w1, strtoul_0(w1)) {
                    ("%166", _) | (_, 0x924) => Some(0),
                    ("%167", _) | (_, 0x925) => Some(1),
                    ("%168", _) | (_, 0x926) => Some(2),
                    _ => None,
                } {
                    return crate::screens::editor_tabsx::set_condition_check(x::editor(), index, l(2) != 0);
                }
                if let Some(flag) = object_flag(w1) {
                    crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        flag.set(&mut m.object_fields, l(2) != 0)
                    });
                    return;
                }
                if let Some(slot) = match (w1, strtoul_0(w1)) {
                    ("%126", _) | (_, 0x9cc) => Some(0),
                    ("%127", _) | (_, 0x9cd) => Some(1),
                    _ => None,
                } {
                    crate::screens::editor_form_ffi::edit_clause(ClauseEdit::Negate(slot, l(2) != 0));
                    return;
                }
                // Legacy scripts use either the logical form index or the scenario control ID.
                let flag = match (w1, strtoul_0(w1)) {
                    ("%146", _) | (_, 0x9e0) => Some(TriggerFlag::On),
                    ("%147", _) | (_, 0x9e1) => Some(TriggerFlag::Timer),
                    ("%149", _) | (_, 0x9e3) => Some(TriggerFlag::Looping),
                    ("%150", _) | (_, 0x9e8) => Some(TriggerFlag::Cinematic),
                    _ => None,
                };
                if let Some(flag) = flag {
                    let checked = l(2) != 0;
                    crate::screens::editor_form_ffi::change_trigger_options(|options| *options.flag(flag) = checked);
                }
            }
        }),
        "view" => Box::new(|out: &mut Vec<String>| {
            out.push(format!(
                "  view {} hidden={}",
                rect_text(x::view_rect()),
                u8::from(x::editor_snapshot().ui_hidden)
            ));
        }),
        "click" => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            crate::screens::editor_form_ffi::quick_file(true);
        }),
        "editorsave" => Box::new(|out: &mut Vec<String>| {
            // the editor's own quick save file (EEQuickSave + the scenario extension)
            out.push("editorsave".into());
            d::file_digest(&ht(O::EditorSaveName, 0, 0), out);
        }),
        "trigger" => Box::new(|_: &mut Vec<String>| x::trigger_call(SETS_SHOW_TAB, (0x7d0 + l(1)) as u32)),
        "newentry" => Box::new(|_: &mut Vec<String>| x::trigger_call(SETS_NEW_ENTRY, 0)),
        "ctype" => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            crate::screens::editor_tabsx::select_trigger_type(
                x::editor(),
                crate::screens::editor_subscreens::TypeChoice::Condition(l(1) as u32),
            );
        }),
        "etype" => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            crate::screens::editor_tabsx::select_trigger_type(
                x::editor(),
                crate::screens::editor_subscreens::TypeChoice::Effect(l(1) as u32),
            );
            #[cfg(not(test))]
            crate::screens::editor_tabsx::select_effect_choice(x::editor(), (0, l(2) as usize));
        }),
        "ctl" if w.len() > 2 && (w[2] == "list" || w[2] == "combo") => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            if w[2] == "list" {
                crate::screens::editor_form_ffi::update_model(x::editor(), |model| {
                    model.trigger_draft.military.move_line(l(3) as usize, l(4) as usize)
                });
            } else {
                crate::screens::editor_tabsx::select_effect_choice(x::editor(), (l(3) as usize, l(4) as usize));
            }
        }),
        "ctl" => Box::new(|_: &mut Vec<String>| {
            // ctl c|e check|slide|radio INDEX [VALUE]: a condition (c) or effect (e) control
            #[cfg(not(test))]
            let i = l(3) as usize;
            let w2 = w.get(2).map_or("", |s| s.as_str());
            if w1 == "c" {
                match w2 {
                    "check" => {
                        #[cfg(not(test))]
                        crate::screens::editor_tabsx::set_condition_check(x::editor(), i, l(4) != 0);
                    }
                    "slide" => {
                        #[cfg(not(test))]
                        crate::screens::editor_tabsx::update_condition_hour(x::editor(), |hour| hour.set(l(4) as i32));
                    }
                    _ =>
                    {
                        #[cfg(not(test))]
                        if i < 2 {
                            crate::screens::editor_tabsx::compare_condition_player(x::editor(), i == 1);
                        }
                    }
                }
            } else {
                match w2 {
                    "check" => {
                        #[cfg(not(test))]
                        crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                            if let Some(field) = m.trigger_draft.effect_checks.get_mut(i) {
                                field.checked = l(4) != 0;
                            }
                        });
                    }
                    "slide" => {
                        #[cfg(not(test))]
                        crate::screens::editor_form_ffi::update_effect_slider(x::editor(), i, |s| s.set(l(4) as i32));
                    }
                    _ => {
                        #[cfg(not(test))]
                        crate::screens::editor_tabsx::choose_effect_radio(x::editor(), i);
                    }
                }
            }
        }),
        "ectl" => Box::new(|_: &mut Vec<String>| {
            // ectl edit|edit2|text INDEX TEXT | player|scen|ecombo INDEX LINE: an effect control's text typed
            // ('_' a space) or its line set (the player picker's player, a scenario or effect combo box's line;
            // no event: the next Store reads them)
            #[cfg(not(test))]
            let i = l(2) as usize;
            #[cfg(not(test))]
            let text = spaced(w.get(3));
            match w1 {
                "edit" =>
                {
                    #[cfg(not(test))]
                    if i == 0 {
                        crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                            m.trigger_draft.effect_amount.text =
                                crate::screens::editor_tscreen::TriggerDraft::number_text(&text).into();
                        });
                    }
                }
                "edit2" | "text" => {
                    #[cfg(not(test))]
                    {
                        use crate::screens::editor_tscreen::EffectText;
                        let field = match (w1, i) {
                            ("edit2", 0) => EffectText::Message,
                            ("edit2", 1) => EffectText::Dialogue,
                            ("text", _) => EffectText::Line,
                            _ => return,
                        };
                        crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                            m.trigger_draft.effect_text[field as usize].text = field.edit(&text).as_bytes().into();
                        });
                    }
                }
                "edit48" => {} // The unused fourth editor had no store operation.
                "player" => {
                    #[cfg(not(test))]
                    crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        if let Some(picker) = m.trigger_draft.effect_players.get_mut(i) {
                            picker.set_player(l(3) as u32);
                        }
                    });
                }
                "scen" => {
                    #[cfg(not(test))]
                    crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        if let Some(choice) = m.trigger_draft.effect_targets.choices.get_mut(i) {
                            choice.select(l(3) as u32);
                        }
                    });
                }
                _ => {
                    #[cfg(not(test))]
                    crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        if let Some(choice) = m.trigger_draft.effect_choices.get_mut(i.saturating_add(4)) {
                            choice.select(l(3) as u32);
                        }
                    });
                }
            }
        }),
        "cctl" => Box::new(|_: &mut Vec<String>| {
            // cctl edit|text INDEX TEXT | player|combo|scen INDEX LINE: a condition control's text typed ('_' a
            // space) or its line set (no event: the next Store reads them)
            #[cfg(not(test))]
            let i = l(2) as usize;
            #[cfg(not(test))]
            #[cfg(not(test))]
            let text = spaced(w.get(3));
            match w1 {
                "edit" => {
                    #[cfg(not(test))]
                    crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        m.trigger_draft.set_number(i, &text)
                    });
                }
                "text" => {
                    #[cfg(not(test))]
                    crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        m.trigger_draft.set_chat(text.as_bytes())
                    });
                }
                "player" => {
                    #[cfg(not(test))]
                    crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        m.trigger_draft.condition_players.set_player(i, l(3) as u32)
                    });
                }
                "scen" =>
                {
                    #[cfg(not(test))]
                    if i == 0 {
                        crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                            m.trigger_draft.condition_trigger.select(l(3) as usize)
                        });
                    }
                }
                _ => {
                    #[cfg(not(test))]
                    crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        if let Some(choice) = m.trigger_draft.choices.get_mut(i) {
                            choice.select(l(3) as usize);
                        }
                    });
                }
            }
        }),
        "crefresh" => Box::new(|_: &mut Vec<String>| x::trigger_sub_slot(1, EE_SCREENS_SETS_SCREEN_REFRESH)),
        "conditionstate" => Box::new(|out: &mut Vec<String>| d::condition_state(out)),
        "areaset" | "areapoint" => Box::new(|_: &mut Vec<String>| {
            // areaset AREA L T R B | areapoint AREA X Y: a scenario area's rectangle or anchor set (EESMArea::
            // SetRectangle, SetAnchor), as the area screen's Store sets them
            let a = h(O::SmGetArea, x::sm(), &[l(1) as u32 as i64]) as usize;
            if c == "areaset" {
                hf(O::AreaSetRectangle, a, &[], &[f(2), f(3), f(4), f(5)]);
            } else {
                h(O::AreaSetAnchor, a, &[l(2) as i64, l(3) as i64]);
            }
        }),
        "areastate" => Box::new(|out: &mut Vec<String>| d::area_digest(out)),
        "align" => Box::new(|out: &mut Vec<String>| {
            // align c|e: the condition's or effect's labels' text alignments
            let mut s = "  align".to_string();
            if w1 == "c" {
                for caption in x::editor_snapshot().trigger_draft.condition_captions.items {
                    if let Some(value) = caption.alignment {
                        s += &format!(" {value}");
                    } else {
                        s += " -";
                    }
                }
                s += " -"; // The fifth slot was never assigned a label.
                out.push(s);
                return;
            }
            for caption in &x::editor_snapshot().trigger_draft.effect_captions {
                if let Some(value) = caption.alignment {
                    s += &format!(" {value}");
                } else {
                    s += " -";
                }
            }
            out.push(s);
        }),
        "media" => Box::new(|out: &mut Vec<String>| {
            // the scenario's media texts (hints, aftermath, history, instructions) and export file
            let m = x::sm();
            for (k, name) in ["hints", "aftermath", "history", "instructions"].into_iter().enumerate() {
                let text = x::htb(O::SmMediaSection, m, k as i64);
                let head: Vec<u8> = head_of(&text, 60).iter().map(|&b| if b == b'\n' { b'|' } else { b }).collect();
                out.push(format!("  {name} {} '{}'", text.len(), String::from_utf8_lossy(&head)));
            }
            out.push(format!("  export '{}'", ht(O::SmExportFileName, m, 0)));
        }),
        "seed" => Box::new(|out: &mut Vec<String>| {
            out.push(format!("  seed {}", gc::records::user_interface().seed() as i64 as i32))
        }),
        "erefresh" => Box::new(|_: &mut Vec<String>| x::trigger_sub_slot(2, EE_SCREENS_SETS_SCREEN_REFRESH)),
        "effectstate" => Box::new(|out: &mut Vec<String>| d::effect_state(out)),
        "ui" => Box::new(|out: &mut Vec<String>| d::controls_digest(w1 == "c", out)),
        "combo" | "slider" | "radio" => Box::new(|_: &mut Vec<String>| {
            if c == "combo" {
                if let Some(row) =
                    x::player_row_id(w1).and_then(crate::screens::editor_players::civs::Civilization::row)
                {
                    return x::pick_civ(row, l(2) as u32);
                }
                if let Some(row) =
                    x::player_row_id(w1).and_then(crate::screens::editor_players::engine::EngineChoice::row)
                {
                    return x::pick_engine(row, l(2) as u32);
                }
                if let Some(field) =
                    x::player_row_id(w1).and_then(crate::screens::editor_players::epochs::EpochField::by_id)
                {
                    return x::pick_epoch(field, l(2) as u32);
                }
            }
            #[cfg(not(test))]
            if c == "slider" {
                match trigger_slider(w1, x::editor_snapshot().trigger_draft.effect_slider_start) {
                    Some(TriggerSlider::Hour) => {
                        return crate::screens::editor_tabsx::update_condition_hour(x::editor(), |hour| {
                            hour.set(l(2) as i32)
                        })
                    }
                    Some(TriggerSlider::Effect(index)) => {
                        return crate::screens::editor_form_ffi::update_effect_slider(x::editor(), index, |s| {
                            s.set(l(2) as i32)
                        })
                    }
                    None => {}
                }
                if let Some(id) = x::game_option(w1).or_else(|| {
                    x::player_row_id(w1).filter(|&id| crate::screens::editor_players::citizens_row(id).is_some())
                }) {
                    return crate::screens::editor_form_ffi::update_model(x::editor(), |model| {
                        if let Some(slider) = model.player_slider(id) {
                            slider.set(l(2) as i32);
                        }
                    });
                }
            }
            if c == "combo" && x::player_selector(w1) {
                return x::choose_player(l(2) as usize);
            }
            #[cfg(not(test))]
            if c == "radio" {
                match (w1, strtoul_0(w1)) {
                    ("%169", _) | (_, 0x91a) => {
                        return crate::screens::editor_tabsx::compare_condition_player(x::editor(), false)
                    }
                    ("%170", _) | (_, 0x91b) => {
                        return crate::screens::editor_tabsx::compare_condition_player(x::editor(), true)
                    }
                    _ => {}
                }
            }
            if c == "radio" {
                #[cfg(not(test))]
                if let Some(crate::screens::editor_form::ToolbarRow::Tab(tab)) = x::toolbar_row(w1) {
                    if x::editor_snapshot().current_tab != tab {
                        crate::screens::editor_form_ffi::select_tab(tab as u32);
                    }
                    return;
                }
                if let Some(mode) = object_radio(w1) {
                    x::select_object_mode(mode);
                    return;
                }
                if let Some(page) = trigger_radio(w1) {
                    if x::editor_snapshot().trigger_screen != Some(page as usize) {
                        x::trigger_call(
                            SETS_SHOW_TAB,
                            crate::screens::editor_tscreen::EE_SCREENS_SETS_TAB_FIRST + page,
                        );
                    }
                    return;
                }
            }
            #[cfg(not(test))]
            if c == "combo" {
                use crate::screens::editor_tscreen::TriggerPlayer;
                if let Some(role) = match (w1, strtoul_0(w1)) {
                    ("%171", _) | (_, 0x92e) => Some(TriggerPlayer::Primary),
                    ("%172", _) | (_, 0x92f) => Some(TriggerPlayer::Other),
                    _ => None,
                } {
                    return crate::screens::editor_tabsx::select_condition_player(x::editor(), role, l(2) as u32);
                }
                let slot = match (w1, strtoul_0(w1)) {
                    ("%156", _) | (_, 0x933) => Some(0),
                    ("%157", _) | (_, 0x934) => Some(1),
                    ("%158", _) | (_, 0x935) => Some(2),
                    _ => None,
                };
                if let Some(slot) = slot {
                    return crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        m.trigger_draft.choices[slot].select(l(2) as usize)
                    });
                }
                if w1 == "%159" || strtoul_0(w1) == 0x936 {
                    return crate::screens::editor_tabsx::select_condition_trigger(x::editor(), l(2) as usize);
                }
                if let Some(category) = object_category(w1) {
                    return crate::screens::editor_tabsx::select_object_category(x::editor(), category, l(2) as usize);
                }
                if let Some(reference) = object_reference(w1) {
                    return crate::screens::editor_tabsx::select_object_reference(x::editor(), reference, l(2) as u32);
                }
                if let Some(role) = object_player(w1) {
                    return crate::screens::editor_tabsx::select_object_player(x::editor(), role, l(2) as u32);
                }
                if let Some(choice) = object_choice(w1) {
                    return crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                        choice.select(&mut m.object_fields, l(2) as u32)
                    });
                }
            }
            // The retired area combo now selects the model mode directly, just as the iced dropdown does.
            if c == "combo" && strtoul_0(w1) == 0x898 {
                let mode = l(2) as u32;
                if mode < crate::screens::editor_area::AreaMode::ALL.len() as u32 {
                    x::ee_screens_sets_sub_op(
                        x::trigger_tab(),
                        4,
                        crate::screens::editor_area::EE_SCREENS_SEAR_SET_MODE,
                        mode,
                        0,
                    );
                }
                return;
            }
            // combo|slider ID VALUE | radio ID: an editor control by id: a combo box's line picked and its
            // selection-changed event processed, a slider moved and its range-changed event processed, a radio
            // checked (it fires unless it was checked)
            use crate::screens::editor_elevation::ElevationRow;
            if let ("radio", Some(filter)) = (c, x::tech_filter(w1)) {
                return x::select_tech_filter(filter);
            }
            if let ("radio", Some(page)) = (c, x::player_page(w1)) {
                return x::select_player_page(page);
            }
            if let ("radio", Some(filter)) = (c, x::unit_filter(w1)) {
                return x::select_unit_filter(filter);
            }
            if let ("radio", Some(palette)) = (c, x::unit_palette(w1)) {
                return x::check_palette(palette);
            }
            if let ("radio", Some(crate::screens::editor_terrain::TerrainRow::Radio(mode))) = (c, x::terrain_row(w1)) {
                return x::terrain_mode(mode);
            }
            if let Some(row) = x::map_row(w1) {
                if c == "combo" {
                    return x::pick_map(row.id, l(2) as usize);
                }
                if c == "radio" {
                    if let Some(mode) = crate::screens::editor_map::MapMode::from_radio(row.id) {
                        return x::select_map_mode(mode);
                    }
                }
            }
            match (c, x::elevation_row(w1)) {
                ("radio", Some(ElevationRow::Radio(tool))) => return x::select_elevation_tool(tool),
                ("slider", Some(ElevationRow::Slider(tool))) => return x::set_elevation(tool, l(2)),
                _ => {}
            }
            if c == "radio" {
                if let Some(crate::screens::editor_brush::BrushRow::Preset(size)) = x::brush_row(w1) {
                    x::select_brush(size);
                }
            }
        }),
        "controls" => Box::new(|out: &mut Vec<String>| {
            // controls ID...: editor controls' display modes (and a label's first line)
            let editor = x::editor_snapshot();
            let headings = editor.player_headings;
            for word in &w[1..] {
                use crate::screens::editor_players::PlayerIdentity;
                if let Some(slot) = editor.object_selection.slot {
                    if word.strip_prefix('%').map_or_else(
                        || strtoul_0(word) == crate::screens::editor_object::EE_SCREENS_SEOB_SELECT_UNITS,
                        |i| strtoul_0(i) == slot,
                    ) {
                        out.push(format!("  {word} mode={}", u8::from(editor.object_selection.active())));
                        continue;
                    }
                }
                let row_id = x::player_row_id(word);
                if let Some(row) = row_id.and_then(crate::screens::editor_players::civs::Civilization::row) {
                    out.push(format!("  {word} mode={}", u8::from(editor.player_civs[row].shown)));
                    continue;
                }
                if let Some(row) = row_id.and_then(crate::screens::editor_players::engine::EngineChoice::row) {
                    out.push(format!("  {word} mode={}", u8::from(editor.player_engines[row].shown)));
                    continue;
                }
                if let Some(field) = row_id.and_then(crate::screens::editor_players::epochs::EpochField::by_id) {
                    out.push(format!("  {word} mode={}", u8::from(editor.player_epochs[field.row].shown)));
                    continue;
                }
                if let Some((id, row)) =
                    row_id.and_then(|id| crate::screens::editor_players::citizens_row(id & !1).map(|row| (id, row)))
                {
                    let settings = editor.player_checks[row];
                    let mut line = format!("  {word} mode={}", u8::from(settings.show_ai));
                    if !id.is_multiple_of(2) {
                        line += &format!(" '{}'", settings.citizens.value);
                    }
                    out.push(line);
                    continue;
                }
                let title = if word.starts_with('%') {
                    row_id.and_then(PlayerIdentity::title_row)
                } else {
                    (row_id == Some(0x13d)).then_some(16)
                };
                if let Some(player) = title {
                    let identity = &editor.player_identities[player];
                    let title = PlayerIdentity::title(player, d::editor_string);
                    out.push(format!("  {word} mode={} '{title}'", u8::from(identity.title_shown)));
                    continue;
                }
                if let Some(player) = row_id.and_then(PlayerIdentity::color_row) {
                    out.push(format!("  {word} mode={}", u8::from(editor.player_identities[player].title_shown)));
                    continue;
                }
                if let Some(player) = row_id.and_then(PlayerIdentity::name_row) {
                    out.push(format!("  {word} mode={}", u8::from(editor.player_identities[player].name_shown)));
                    continue;
                }
                use crate::screens::editor_form::{
                    HELP_ID, HELP_INDEX, MINIMAP_ID, MINIMAP_INDEX, STATUS_ID, STATUS_INDEX,
                };
                if word
                    .strip_prefix('%')
                    .map_or_else(|| strtoul_0(word) == MINIMAP_ID, |i| strtoul_0(i) == MINIMAP_INDEX)
                {
                    out.push(format!("  {word} mode={}", u8::from(x::editor_snapshot().minimap_visible)));
                    continue;
                }
                if let Some(field) =
                    x::player_row_id(word).and_then(crate::screens::editor_players::PlayerResource::by_id)
                {
                    let (shown, _) = field.read(&editor.player_resources);
                    out.push(format!("  {word} mode={}", u8::from(shown)));
                    continue;
                }
                if let Some(check) = x::player_check(word) {
                    let (shown, _) = check.state(&x::editor_snapshot().player_checks);
                    out.push(format!("  {word} mode={}", u8::from(shown)));
                    continue;
                }
                if x::player_selector(word) {
                    out.push(format!("  {word} mode={}", u8::from(x::editor_snapshot().player_selector.visible)));
                    continue;
                }
                if let Some(id) = x::unit_list_control(word) {
                    let shown = id == 0x3f1 || editor.cargo.shown;
                    let mut line = format!("  {word} mode={}", u8::from(shown));
                    if id == 0x3f3 {
                        line +=
                            &format!(" '{}'", d::editor_string(crate::screens::editor_unit::EE_SCREENS_SEUN_IDS_CARGO));
                    }
                    out.push(line);
                    continue;
                }
                if let Some(id) = x::game_option(word) {
                    let mut line = format!("  {word} mode=1");
                    if !crate::screens::editor_players::options::CHECKS.contains(&id) {
                        if let Some(label) =
                            editor.game_options.label(id, editor.player_counts.count(), d::editor_string)
                        {
                            line += &format!(" '{label}'");
                        }
                    }
                    out.push(line);
                    continue;
                }
                let label_id = match word.strip_prefix('%') {
                    Some(slot) => editor.diplomacy.label_at(strtoul_0(slot)),
                    None => Some(strtoul_0(word)),
                };
                if let Some((label, shown, _)) =
                    label_id.and_then(|id| editor.diplomacy.label(id, editor.player_counts.count()))
                {
                    out.push(format!("  {word} mode={} '{label}'", u8::from(shown)));
                    continue;
                }
                if let Some(control) = x::diplomacy_control(word) {
                    let count = x::editor_snapshot().player_counts.count();
                    let shown = crate::screens::editor_players::DiplomacyGrid::position(control)
                        .is_some_and(|(_, col)| col <= count);
                    out.push(format!("  {word} mode={}", u8::from(shown)));
                    continue;
                }
                if x::tech_side(word).is_some()
                    || x::tech_arrow(word).is_some()
                    || x::display_epochs(word)
                    || x::max_players(word)
                    || x::set_all_players(word)
                    || x::player_page(word).is_some()
                    || x::tech_filter(word).is_some()
                {
                    out.push(format!("  {word} mode=1"));
                    continue;
                }
                let heading = match word.strip_prefix('%') {
                    Some(slot) => headings.at(strtoul_0(slot)),
                    None => headings.by_id(strtoul_0(word)),
                };
                if let Some(heading) = heading {
                    out.push(format!(
                        "  {word} mode={} '{}'",
                        u8::from(heading.shown),
                        d::editor_string(heading.string)
                    ));
                    continue;
                }
                if word.strip_prefix('%').map_or_else(|| strtoul_0(word) == HELP_ID, |i| strtoul_0(i) == HELP_INDEX) {
                    let help = x::editor_snapshot().help;
                    out.push(format!("  {word} mode={} '{}'", u8::from(help.visible), help.text));
                    continue;
                }
                if word.strip_prefix('%').map_or_else(|| strtoul_0(word) == STATUS_ID, |i| strtoul_0(i) == STATUS_INDEX)
                {
                    let status = x::editor_snapshot().status;
                    out.push(format!("  {word} mode={} '{}'", u8::from(status.visible), status.text));
                    continue;
                }
                if let Some(row) = x::toolbar_row(word) {
                    out.push(format!("  {word} mode={}", u8::from(row.visible(&x::editor_snapshot()))));
                    continue;
                }
                if let Some(filter) = object_filter(word) {
                    let state = x::editor_snapshot().object_fields.filters[filter as usize];
                    out.push(format!("  {word} mode=1 state={}", state as u32));
                    continue;
                }
                if word.strip_prefix('%').map_or_else(
                    || matches!(strtoul_0(word), 0xa1 | 0xcd),
                    |index| {
                        let i = strtoul_0(index);
                        editor.elevation_start.is_some_and(|first| first - 1 == i)
                            || editor.terrain_start.is_some_and(|first| first + 6 == i)
                    },
                ) {
                    out.push(format!("  {word} mode=1"));
                    continue;
                }
                if let Some(row) = x::terrain_row(word) {
                    use crate::screens::editor_terrain::TerrainRow;
                    let mut line =
                        format!("  {word} mode={}", u8::from(row.visible(x::editor_snapshot().terrain.mode)));
                    if matches!(row, TerrainRow::TypeLabel | TerrainRow::ColourLabel) {
                        line += &format!(" '{}'", row.text(d::editor_string));
                    }
                    out.push(line);
                    continue;
                }
                if let Some(row) = x::map_row(word) {
                    let m = x::editor_snapshot();
                    let mut line = format!("  {word} mode={}", u8::from(row.visible(&m.map, m.map_mode)));
                    if row.kind == crate::screens::editor_map::MapKind::Label {
                        line += &format!(" '{}'", m.map.text(row.id, &mut d::editor_string));
                    }
                    out.push(line);
                    continue;
                }
                if let Some(row) = x::elevation_row(word) {
                    use crate::screens::editor_elevation::ElevationRow;
                    let state = x::editor_snapshot().elevation;
                    let mut line = format!("  {word} mode={}", u8::from(row.visible(state.tool)));
                    if matches!(row, ElevationRow::Terrain | ElevationRow::Elevation | ElevationRow::Value) {
                        line += &format!(" '{}'", row.text(state, d::editor_string));
                    }
                    out.push(line);
                    continue;
                }
                if let Some(row) = x::brush_row(word) {
                    let mut line = format!("  {word} mode=1");
                    if row == crate::screens::editor_brush::BrushRow::Header {
                        line += &format!(" '{}'", d::brush_label(row));
                    }
                    out.push(line);
                    continue;
                }
                // An unknown script id has the default hidden display mode.
                out.push(format!("  {word} mode=0"));
            }
        }),
        "unitlist" => Box::new(|out: &mut Vec<String>| {
            let classes = x::editor_snapshot().unit_classes;
            let mut s = format!("  units {}:", classes.labels.len());
            for label in classes.labels.iter().take(6) {
                s += &format!(" '{label}'");
            }
            out.push(s);
        }),
        "unittab" => Box::new(|out: &mut Vec<String>| {
            // the unit tab's placement state, its list state, rotation, cargo and ghosts
            let s = x::unit_tab();
            let get = |what: u32| x::ee_screens_seun_get(s, what);
            let angle = x::ee_screens_seun_angle(s);
            let mut line = format!(
                "  unit tab flags={} under={} list={}/{}/{} angle={:.4} ghosts={}",
                get(SEUN_GET_FLAGS),
                get(SEUN_GET_UNDER_MOUSE),
                get(SEUN_GET_LISTED_MODE),
                get(SEUN_GET_LISTED_SORT),
                get(SEUN_GET_LISTED_LAYER),
                angle as f64,
                target().0.inspect(std::panic::Location::caller(), ee_sim::app::ghosts::count_in) as u32
            );
            let cargo = x::editor_snapshot().cargo;
            line += &format!(" cargo {}:", cargo.ids.len());
            for label in cargo.labels.iter() {
                line += &format!(" '{label}'");
            }
            if let Some(selected) = cargo.selected {
                line += &format!(" selected {selected}");
            }
            out.push(line);
        }),
        "unitpick" => Box::new(|out: &mut Vec<String>| {
            // unitpick NAME: the unit list's first line starting with NAME ('_' a space) picked
            let name = spaced(w.get(1));
            let classes = x::editor_snapshot().unit_classes;
            if let Some((k, line)) = classes.labels.iter().enumerate().find(|(_, line)| line.starts_with(&name)) {
                #[cfg(not(test))]
                crate::screens::editor_form_ffi::select_unit_class(x::editor(), k);
                out.push(format!("  picked {k} '{line}'"));
                return;
            }
            out.push(format!("  no line {name}"));
        }),
        "unitbuild" => Box::new(|_: &mut Vec<String>| {
            // unitbuild wall X0 Y0 X1 Y1 | gate X Y DIRECTION | cancel: the tab's build tools
            let s = x::ee_screens_segr_parts(x::tab_group(3));
            let Some(tools) = EeScreensSeUnitParts::lookup(s) else { return };
            let flags = x::ee_screens_seun_get(x::unit_tab(), SEUN_GET_FLAGS);
            match w1 {
                "wall" => {
                    let start = EeScreensPoint { x: f(2), y: f(3) };
                    let end = EeScreensPoint { x: f(4), y: f(5) };
                    tools.wall.set(|w| {
                        w.start = start;
                        w.end = end;
                    });
                    x::ee_screens_wall_build(&tools.wall);
                }
                "gate" => {
                    let (x, y, direction) = (l(2) as i32, l(3) as i32, l(4) as i32);
                    tools.gate.set(|g| {
                        g.tile_x = x;
                        g.tile_y = y;
                        g.direction = direction;
                    });
                    x::ee_screens_gate_build(&tools.gate, f(2), f(3), direction);
                }
                _ => {
                    if flags & 2 != 0 {
                        x::ee_screens_wall_cancel(&tools.wall);
                    }
                    if x::ee_screens_seun_get(x::unit_tab(), SEUN_GET_FLAGS) & 4 != 0 {
                        x::ee_screens_gate_cancel(&tools.gate);
                    }
                }
            }
        }),
        "epoch" => Box::new(|out: &mut Vec<String>| {
            // epoch ROW START END: a player row's end epoch set, then its start epoch picked
            use crate::screens::editor_players::epochs::EpochField;
            let row = l(1) as usize;
            if row > 16 {
                out.push("  end epochs 0 selection none".into());
                return;
            }
            x::pick_epoch(EpochField { row, start: false }, l(3) as u32);
            x::pick_epoch(EpochField { row, start: true }, l(2) as u32);
            let range = x::editor_snapshot().player_epochs[row];
            out.push(format!("  end epochs {} selection {}", range.end_count(), range.end_index()));
        }),
        "form" => Box::new(|out: &mut Vec<String>| {
            // form FIRST LAST [GROUP]: the editor form's controls by index
            d::form_digest(l(1) as u32, l(2) as u32, if w.len() > 3 { l(3) } else { -1 }, out);
        }),
        "players" => Box::new(|out: &mut Vec<String>| d::players_digest(out)),
        "edit" => Box::new(|_: &mut Vec<String>| {
            // edit ID TEXT: an editor edit box's text set ("-" for none)
            let w2 = w.get(2).map_or("", |s| s.as_str());
            let text = if w2 == "-" { "" } else { w2 };
            #[cfg(not(test))]
            if let Some(id) = instruction_id(w1) {
                crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                    m.instructions_mut().edit(id, text.as_bytes().to_vec());
                });
                return;
            }
            #[cfg(not(test))]
            if let Some(player) =
                x::player_row_id(w1).and_then(crate::screens::editor_players::PlayerIdentity::name_row)
            {
                crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                    m.player_identities[player].edit(text.as_bytes())
                });
                return;
            }
            #[cfg(not(test))]
            if let Some(field) = x::player_row_id(w1).and_then(crate::screens::editor_players::PlayerResource::by_id) {
                crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                    field.edit(&mut m.player_resources, text)
                });
                return;
            }
            #[cfg(not(test))]
            if let Some(field) = crate::screens::editor_tscreen::EffectText::from_id(match w1 {
                "%203" => 0x97e,
                "%204" => 0x97f,
                "%205" => 0x983,
                _ => strtoul_0(w1),
            }) {
                crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                    m.trigger_draft.effect_text[field as usize].text = field.edit(text).as_bytes().into();
                });
                return;
            }
            #[cfg(not(test))]
            if w1 == "%201" || strtoul_0(w1) == 0x979 {
                crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                    m.trigger_draft.effect_amount.text =
                        crate::screens::editor_tscreen::TriggerDraft::number_text(text).into();
                });
                return;
            }
            #[cfg(not(test))]
            if let Some(index) = match (w1, strtoul_0(w1)) {
                ("%163", _) | (_, 0x910) => Some(0),
                ("%164", _) | (_, 0x911) => Some(1),
                _ => None,
            } {
                crate::screens::editor_form_ffi::update_model(x::editor(), |m| m.trigger_draft.set_number(index, text));
                return;
            }
            #[cfg(not(test))]
            if w1 == "%165" || strtoul_0(w1) == 0x915 {
                crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                    m.trigger_draft.set_chat(text.as_bytes())
                });
                return;
            }
            #[cfg(not(test))]
            if let Some(field) = object_number(w1) {
                crate::screens::editor_form_ffi::update_model(x::editor(), |m| field.edit(&mut m.object_fields, text));
                return;
            }
            #[cfg(not(test))]
            if let Some(slot) = match (w1, strtoul_0(w1)) {
                ("%132", _) | (_, 0x9d2) => Some(0),
                ("%133", _) | (_, 0x9d3) => Some(1),
                _ => None,
            } {
                crate::screens::editor_form_ffi::edit_clause(crate::screens::editor_trigger::ClauseEdit::Delay(
                    slot,
                    text.into(),
                ));
                return;
            }
            #[cfg(not(test))]
            if w1 == "%148" || strtoul_0(w1) == 0x9e2 {
                crate::screens::editor_form_ffi::change_trigger_options(|options| options.duration = text.into());
                return;
            }
            #[cfg(not(test))]
            if matches!(strtoul_0(w1), 0x7db | 0x963) {
                crate::screens::editor_form_ffi::set_trigger_text(strtoul_0(w1) == 0x963, text.as_bytes());
                return;
            }
            if let Some(row) = x::map_row(w1) {
                x::edit_map(row.id, text.to_owned());
            }
        }),
        "buttonup" => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            match instruction_id(w1) {
                Some(0x458) => return crate::screens::editor_instructions_ffi::import_localization(x::editor()),
                Some(0x459) => return crate::screens::editor_instructions_ffi::export_localization(x::editor()),
                _ => {}
            }
            #[cfg(not(test))]
            match x::unit_list_control(w1) {
                Some(0x3f4) => return crate::screens::ui15a_direct::remove_cargo(x::editor()),
                Some(0x3f1) => return x::unit_call(crate::screens::editor_unit_ffi::EE_SCREENS_SEUN_SELECT),
                _ => {}
            }
            if let Some(filter) = x::tech_filter(w1) {
                return x::select_tech_filter(filter);
            }
            #[cfg(not(test))]
            if let Some(id) = x::game_option(w1) {
                return crate::screens::editor_form_ffi::update_model(x::editor(), |model| {
                    if let Some(check) = model.game_options.check(id) {
                        *check = !*check;
                    }
                });
            }
            if let Some(control) = x::diplomacy_control(w1) {
                return x::toggle_diplomacy(control);
            }
            if let Some(arrow) = x::tech_arrow(w1) {
                // The script sends only ButtonUp. Single transfers start on ButtonDown.
                if !arrow.single() {
                    x::move_technology(arrow);
                }
                return;
            }
            if x::set_all_players(w1) {
                return x::copy_first_player_to_all();
            }
            if let Some(page) = x::player_page(w1) {
                return x::select_player_page(page);
            }
            #[cfg(not(test))]
            if let Some(filter) = object_filter(w1) {
                return crate::screens::editor_tabsx::cycle_object_filter(x::editor(), filter);
            }
            if let Some(filter) = x::unit_filter(w1) {
                return x::select_unit_filter(filter);
            }
            if let Some(palette) = x::unit_palette(w1) {
                return x::check_palette(palette);
            }
            if x::map_row(w1).is_some_and(|r| r.kind == crate::screens::editor_map::MapKind::Create) {
                x::create_map();
            }
        }),
        "changesel" => Box::new(|_: &mut Vec<String>| {
            if let Some(row) = x::player_row_id(w1).and_then(crate::screens::editor_players::civs::Civilization::row) {
                return x::pick_civ(row, l(2) as u32);
            }
            if let Some(row) = x::player_row_id(w1).and_then(crate::screens::editor_players::engine::EngineChoice::row)
            {
                return x::pick_engine(row, l(2) as u32);
            }
            if let Some(field) =
                x::player_row_id(w1).and_then(crate::screens::editor_players::epochs::EpochField::by_id)
            {
                return x::pick_epoch(field, l(2) as u32);
            }
            #[cfg(not(test))]
            if let Some(i) = instruction_id(w1).and_then(crate::screens::editor_instructions::media_index) {
                return crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                    m.instructions_mut().files[i].pick(l(2) as usize);
                });
            }
            if x::player_selector(w1) {
                return x::choose_player(l(2) as usize);
            }
            if x::max_players(w1) {
                return x::choose_player_count(l(2) as usize);
            }
            if let Some(row) = x::map_row(w1) {
                x::pick_map(row.id, l(2) as usize);
                #[cfg(not(test))]
                return;
            }
            #[cfg(not(test))]
            if let Some(category) = object_category(w1) {
                return crate::screens::editor_tabsx::select_object_category(x::editor(), category, l(2) as usize);
            }
            #[cfg(not(test))]
            if let Some(reference) = object_reference(w1) {
                return crate::screens::editor_tabsx::select_object_reference(x::editor(), reference, l(2) as u32);
            }
            #[cfg(not(test))]
            if let Some(role) = object_player(w1) {
                return crate::screens::editor_tabsx::select_object_player(x::editor(), role, l(2) as u32);
            }
            #[cfg(not(test))]
            if let Some(choice) = object_choice(w1) {
                return crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                    choice.select(&mut m.object_fields, l(2) as u32)
                });
            }
            // changesel ID LINE: the original script called SetCurrentSelection and then
            // ChangeSelection. Both fire the operator event, which may have advanced the rows.
            #[cfg(not(test))]
            {
                let id = match w1.strip_prefix('%').map(strtoul_0) {
                    Some(index @ 128..=137) => 0x9ce + index - 128,
                    _ => strtoul_0(w1),
                };
                if matches!(id, 0x9ce..=0x9d1|0x9d4..=0x9d7) {
                    let edit = crate::screens::editor_trigger::ClauseEdit::Select(id, l(2) as u32);
                    crate::screens::editor_form_ffi::edit_clause(edit.clone());
                    if matches!(id, 0x9d0 | 0x9d1 | 0x9d6 | 0x9d7) {
                        crate::screens::editor_form_ffi::edit_clause(edit);
                    }
                }
            }
        }),
        "enter" => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            if let Some(id) = instruction_id(w1) {
                // SetText and Load place the caret at the start, where a multiline Enter inserts a newline.
                crate::screens::editor_form_ffi::update_model(x::editor(), |m| {
                    if id != crate::screens::editor_instructions::LOCALIZATION {
                        if let Some(bytes) = m.instructions.field(id) {
                            let mut value = bytes.to_vec();
                            value.insert(0, b'\n');
                            m.instructions_mut().edit(id, value);
                        }
                    }
                });
                return;
            }
            #[cfg(not(test))]
            if matches!(
                object_number(w1),
                Some(
                    crate::screens::editor_object::ObjectNumber::Minimum
                        | crate::screens::editor_object::ObjectNumber::Maximum
                )
            ) {
                crate::screens::editor_tabsx::commit_object_counts(x::editor());
                return;
            }
            if w1 == "%165" || matches!(strtoul_0(w1), 0x7db | 0x915) {
                x::trigger_call(SETS_SELECT_NAME, 0);
            }
        }),
        "tscreen" => Box::new(|_: &mut Vec<String>| {
            // tscreen select N|new|dup|delete|up|down|sort|name: the trigger tab's list buttons
            match w1 {
                "select" => {
                    let count = x::editor_snapshot().trigger_entries.names.len();
                    match scripted_trigger_row(l(2) as u32, count) {
                        Some(row) => x::trigger_call(SETS_CHOOSE_ENTRY, row),
                        None => x::trigger_call(SETS_SELECT_ENTRY, 0),
                    }
                }
                "new" => x::trigger_call(SETS_NEW_ENTRY, 0),
                "dup" => x::trigger_call(SETS_DUPLICATE_ENTRY, 0),
                "delete" => x::trigger_call(SETS_DELETE_ENTRY, 0),
                "up" => x::trigger_call(SETS_INC_PRIORITY, 0),
                "down" => x::trigger_call(SETS_DEC_PRIORITY, 0),
                "sort" => x::trigger_call(SETS_ALPHA_SORT, 0),
                _ => x::trigger_call(SETS_SELECT_NAME, 0),
            }
        }),
        "tsclick" => Box::new(|_: &mut Vec<String>| {
            // tsclick select|add UNIT: the object screen's click (EESETSAMouseClick) posted
            let a = h(O::TsClickNew, 0, &[]) as usize;
            let id = unit_ref(w.get(2).map_or("", |s| s.as_str()));
            let kind = if w1 == "select" { MESSAGE_SELECT_UNIT } else { MESSAGE_ALWAYS_ADD_UNIT_TO_SELECTED_GROUP };
            h(O::ClickSetMessage, a, &[x::record(kind, Some(id)) as i64]);
            x::post_action(a);
            x::deref(a);
        }),
        "fire" => Box::new(|_: &mut Vec<String>| {
            if x::unit_palette(w1).is_some() {
                return x::fire_palette();
            }
            let id = match w1.strip_prefix('%').map(strtoul_0) {
                Some(index @ 138..=145) => 0x9d8 + index - 138,
                _ => strtoul_0(w1),
            };
            if let Some(action) = crate::screens::editor_trigger::StatementAction::from_control(id) {
                let (what, arg) = action.command();
                x::ee_screens_sets_sub_op(x::trigger_tab(), 0, what, arg, 0);
                return;
            }
            if strtoul_0(w1) == 0x89a {
                #[cfg(not(test))]
                {
                    crate::screens::scenario_editor_ffi::dispatch(
                        x::editor(),
                        crate::screens::scenario_editor::EE_SCREENS_SE_CENTER_CAMERA_ON_AREA,
                    );
                }
            }
        }),
        "tscreenstate" => Box::new(|out: &mut Vec<String>| {
            // the trigger tab's list, open sub-screen and the sub-screens' selections
            let s = x::trigger_tab();
            let state = x::editor_snapshot();
            let screen = state.trigger_screen.unwrap_or(0);
            let entries = state.trigger_entries;
            let n = entries.names.len();
            let mut line = format!("  tscreen screen={screen} storing={} list {n}:", h(O::TriggerStoring, 0, &[]));
            for name in entries.names.iter().take(6) {
                line += &format!(" '{name}'");
            }
            match entries.selected {
                Some(v) => line += &format!(" selected {v}"),
                None => line += " none",
            }
            for k in 0..5u32 {
                let mut selection = 0i32;
                let mut has = false;
                x::ee_screens_sets_sub(s, k, &mut selection, &mut has);
                line += &format!(" s{k}={selection}{}", if has { "+" } else { "-" });
            }
            out.push(line);
        }),
        "triggerstate" => Box::new(|out: &mut Vec<String>| d::trigger_digest(out)),
        "object" => Box::new(|out: &mut Vec<String>| d::object_digest(out)),
        "sm" => Box::new(|out: &mut Vec<String>| d::scenario_list_step(w, out)),
        "formstate" => Box::new(|out: &mut Vec<String>| d::form_state(out)),
        "loadtext" => Box::new(|_: &mut Vec<String>| {
            // loadtext TEXT|-: the form's SetLoadText ('_' a space)
            #[cfg(not(test))]
            let text = if w1 == "-" { String::new() } else { spaced(w.get(1)) };
            #[cfg(not(test))]
            crate::screens::editor_form_ffi::set_load_text(text.as_bytes());
        }),
        "fsel" => Box::new(|_: &mut Vec<String>| {
            // fsel add|remove UNIT | fsel first | fsel clear: the form's selection members
            match w1 {
                "first" => {
                    x::form_call(EE_SCREENS_SEFM_DESELECT_FIRST, 0, 0, None);
                }
                "clear" => {
                    x::form_call(EE_SCREENS_SEFM_CLEAR_SELECTION, 0, 0, None);
                }
                _ => {
                    let id = unit_ref(w.get(2).map_or("", |s| s.as_str())) as u32;
                    let u = target().0.inspect(std::panic::Location::caller(), |world| {
                        ee_sim::units::ffi::UnitLookup::Live.resolve_in(world, id)
                    });
                    if u != 0 && w1 == "add" {
                        x::form_call(EE_SCREENS_SEFM_SELECT_UNIT, 0, u, None);
                    } else if u != 0 {
                        x::form_call(EE_SCREENS_SEFM_DESELECT_UNIT, 0, u, None);
                    }
                }
            }
        }),
        "formcall" => Box::new(|_: &mut Vec<String>| {
            // formcall store|resume: the form's RefreshCurrentGroup / ResumeCurrentGroup
            let what = if w1 == "store" { EE_SCREENS_SEFM_STORE_GROUP } else { EE_SCREENS_SEFM_RESUME_GROUP };
            x::form_call(what, 0, 0, None);
        }),
        "gameview" => Box::new(|_: &mut Vec<String>| {
            // gameview L T R B HIDDEN: the form's SetGameView
            x::form_call(EE_SCREENS_SEFM_SET_GAME_VIEW, i32::from(l(5) != 0), 0, Some(&[f(1), f(2), f(3), f(4)]));
        }),
        "trigreport" => Box::new(|out: &mut Vec<String>| d::trigger_report(w1 == "setup", out)),
        "terrainstate" => Box::new(|out: &mut Vec<String>| d::terrain_digest(out)),
        "terrainpick" | "terraincolor" => Box::new(|_: &mut Vec<String>| {
            // Scripted list clicks clamp to the last available row.
            if let Some(tab) = x::terrain_tab() {
                let colour = c == "terraincolor";
                let n = if colour { tab.ramps.len() } else { tab.entries.len() };
                if n > 0 {
                    x::pick_terrain((l(1) as u32).min(n as u32 - 1), colour);
                }
            }
        }),
        "terrainpaint" => Box::new(|out: &mut Vec<String>| {
            // terrainpaint L T R B: the paint area's CreatePaintAction over an area, posted
            use crate::screens::editor_terrain::PaintAction;
            let a = match x::terrain_paint() {
                PaintAction::None => None,
                PaintAction::Terrain(t, c) => Some(SePaintKind::Terrain { terrain: t, texture: c }),
                PaintAction::Bulldozer => Some(SePaintKind::Bulldozer),
            };
            let centered = x::editor_snapshot().terrain_centered;
            out.push(format!(
                "  paint {} centered={}",
                if a.is_some() { "action" } else { "none" },
                if centered { "1" } else { "0" }
            ));
            if let Some(a) = a {
                paint(a, [l(1), l(2), l(3), l(4)]);
            }
        }),
        "terrainmouse" => Box::new(|_: &mut Vec<String>| {
            // terrainmouse X Y | terrainmouse update: the tab's MouseMove or Update
            use crate::screens::editor_form::{EE_SCREENS_SEFM_GROUP_MOUSE_MOVE, EE_SCREENS_SEFM_GROUP_UPDATE};
            let t = x::tab_group(2);
            // SAFETY: the terrain tab group's Rust object
            {
                if w1 == "update" {
                    x::ee_screens_segr_call(t, EE_SCREENS_SEFM_GROUP_UPDATE, 0.0, 0.0);
                } else {
                    x::ee_screens_segr_call(t, EE_SCREENS_SEFM_GROUP_MOUSE_MOVE, f(1), f(2));
                }
            }
        }),
        "brushhl" => Box::new(|_: &mut Vec<String>| {
            x::brush_highlight([f(1), f(2)], l(3) != 0);
        }),
        "techfill" => Box::new(|_: &mut Vec<String>| {
            #[cfg(not(test))]
            if let Some(side) = x::tech_side(w1) {
                crate::screens::editor_players::tech::live::transfer(x::editor(), side, l(2) as usize..=l(3) as usize);
            }
        }),
        "techstate" => Box::new(|out: &mut Vec<String>| d::tech_digest(out)),
        "digest" => Box::new(|out: &mut Vec<String>| {
            // the world flushed first: the physics thread flushes it on its own clock otherwise
            crate::physics::flush_with_camera(&owner().camera);
            d::digest(w1, out);
        }),
        _ => return Step::Unknown,
    };
    run(code)
}

/// `%g` of a value the C++ printed as a float (kept for the unit tests' formats).
pub fn g_text(v: f32) -> String {
    g(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_commands_do_not_require_a_live_ui_queue() {
        assert_eq!(step(&[]), Step::Unknown);
        assert_eq!(step(&["unknown-command".into()]), Step::Unknown);
    }

    #[test]
    fn trigger_slider_ids_and_reserved_form_indices_address_the_same_model() {
        assert_eq!(trigger_slider("%173", None), Some(TriggerSlider::Hour));
        assert_eq!(trigger_slider("0x942", None), Some(TriggerSlider::Hour));
        for index in 0..4 {
            let slider = Some(TriggerSlider::Effect(index));
            assert_eq!(trigger_slider(&format!("%{}", 216 + index), Some(216)), slider);
            assert_eq!(trigger_slider(&format!("{:#x}", 0x9a6 + index), None), slider);
        }
        for other in ["%172", "%174", "%215", "%220", "0x9a5", "0x9aa", "173", "216", "0x160", "416"] {
            assert_eq!(trigger_slider(other, Some(216)), None);
        }
        assert_eq!(trigger_slider("%216", None), None);
    }

    #[test]
    fn object_mode_replay_recognizes_only_the_two_radio_ids_and_indices() {
        use crate::screens::editor_object::ObjectMode;
        assert_eq!(object_radio("%228"), Some(ObjectMode::Map));
        assert_eq!(object_radio("%229"), Some(ObjectMode::Specification));
        assert_eq!(object_radio("0x834"), Some(ObjectMode::Map));
        assert_eq!(object_radio("0x835"), Some(ObjectMode::Specification));
        assert_eq!(object_radio("228"), None);
        assert_eq!(object_radio("%230"), None);
        assert_eq!(object_choice("%248"), Some(crate::screens::editor_object::ObjectChoice::Proximity));
        assert_eq!(object_choice("0x849"), None);
        assert_eq!(object_choice("%251"), object_choice("0x84b"));
        assert_eq!(object_choice("%249"), None);
        assert_eq!(object_reference("%249"), object_reference("0x849"));
        assert_eq!(object_reference("%246"), object_reference("0x847"));
        assert_eq!(object_reference("%242"), object_reference("0x859"));
        assert_eq!(object_player("%236"), Some(crate::screens::editor_object::ObjectPlayer::Owner));
        assert_eq!(object_player("%259"), object_player("0x84f"));
        assert_eq!(object_player("%263"), object_player("0x853"));
        assert_eq!(object_player("0x841"), None);
        assert_eq!(object_category("%238"), Some(crate::screens::editor_object::ObjectCategory::Family));
        assert_eq!(object_category("%240"), object_category("0x841"));
        assert_eq!(object_choice("%261"), object_choice("0x851"));
        assert_eq!(object_filter("%250"), Some(crate::screens::editor_object::ObjectFilter::Attribute));
        assert_eq!(object_filter("0x84a"), object_filter("%250"));
        assert_eq!(object_number("%253"), object_number("0x84a"));
        assert_eq!(object_flag("%234"), Some(crate::screens::editor_object::ObjectFlag::Dynamic));
    }

    #[test]
    fn scripted_trigger_page_and_list_selection_match_the_retired_controls() {
        for page in 0..5 {
            assert_eq!(trigger_radio(&format!("%{}", 98 + page)), Some(page));
            assert_eq!(trigger_radio(&format!("{:#x}", 0x7d0 + page)), Some(page));
        }
        for word in ["%97", "%103", "0x7cf", "0x7d5"] {
            assert_eq!(trigger_radio(word), None);
        }
        assert_eq!(scripted_trigger_row(9, 1), Some(0));
        assert_eq!(scripted_trigger_row(9, 3), Some(2));
        assert_eq!(scripted_trigger_row(1, 3), Some(1));
        assert_eq!(scripted_trigger_row(0, 0), None);
    }

    #[test]
    fn sscanf_two_longs() {
        assert_eq!(two_longs("3,4"), Some((3, 4)));
        assert_eq!(two_longs(" -3, 4x"), Some((-3, 4)));
        assert_eq!(two_longs("3 ,4"), None);
        assert_eq!(two_longs("3"), None);
        assert_eq!(two_longs(",4"), None);
    }

    #[test]
    fn elevation_pattern() {
        let d = elevation_heights(3, 2);
        assert_eq!(d.len(), 6);
        // y 0: |0 - 2| * 500 / 2 = 500 -> 300 - 500 - 20 + (x * 37) % 41
        assert_eq!(d[0], -220);
        assert_eq!(d[1], -220 + 37);
        assert_eq!(d[3], 280);
    }

    #[test]
    fn placement_matrix() {
        let t = placed(0.0, 1.5, 2.5, 3.0);
        assert_eq!((t.m[0][3], t.m[1][3], t.m[2][3]), (1.5, 2.5, 3.0));
        assert_eq!(t.m[0][0], 1.0);
        assert_eq!(g_text(0.25), "0.25");
    }
}
