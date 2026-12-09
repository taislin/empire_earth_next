//! `fill.rs` replayed against the unmodified C++ (`golden_fill.txt`, see golden_fill.rs): every frame's world is
//! rebuilt as fake objects laid out like the game's classes (the records the views read, at offsets this test
//! registers as the world's layout), and `fill_unit_fields` / `fill_object_fields` run for every render unit and
//! object the C++'s `FillUnit` / `FillObject` filled, over a host answering what the driver's stand-in world
//! answered. Each entry starts from its pool slot's previous dump (the fill keeps the stale members the original kept)
//! and must end equal to the C++'s, member for member, with its health bars, name, selected and pointed-at lists and
//! debug label.
#![allow(clippy::too_many_lines)]

use std::collections::BTreeMap;

use ee_base::math::types::GeTransformation;
use ee_sim::ids::UnitId;
use ee_sim::world::player_fields::EePlayerHead;
use ee_sim::world::unit::Unit;
use ee_sim::world::UnitView;

use crate::gfx::effects::EeGfxColor;
use crate::gfx::fill::{
    fill_object_fields, fill_unit_fields, EeGfxFillFrame, EeGfxFillMorale, EeGfxFillObject, EeGfxFillPoint,
    EeGfxFillUnit, FillHost,
};

const GOLDEN: &str = include_str!("golden_fill.txt");

fn hex(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s.trim_end_matches(']'), 16).expect("a hex word"))
}

fn num<T: std::str::FromStr>(s: &str, prefix: &str) -> T
where
    T::Err: std::fmt::Debug,
{
    s.strip_prefix(prefix).unwrap_or(s).trim_end_matches(']').parse().expect("a number")
}

// ---- the fake objects (any layout: the test registers it)

#[derive(Default)]
pub(crate) struct FCommand {
    #[allow(dead_code)] // read via UnitView::command_type at offset 0
    pub(crate) kind: u32,
}

pub(crate) type FClass = ee_sim::world::unit_class::UnitClass;
pub(crate) type FStats = ee_sim::world::unit_class_upgrade::UnitClassUpgrade;

#[derive(Default)]
pub(crate) struct FPlayer {
    /// the vtable pointer and the four record bases, as every `EEPlayer` starts
    pub(crate) head: EePlayerHead,
}

fn addr<T>(b: &T) -> usize {
    std::ptr::from_ref(b) as usize
}

// ---- the golden's tables and frames

#[derive(Clone, Default)]
struct KClass {
    category: u32,
    tile: i32,
    family: u32,
    kind: u32,
    selection: f32,
    scale: f32,
    shadow: f32,
    l170: f32,
    ground: f32,
    tree: bool,
    flare: bool,
    obstacle: bool,
    faces: bool,
    land: bool,
    scaffolding: i64,
}

#[derive(Clone, Default)]
struct KStats {
    scale: f32,
    range: f32,
    max: i32,
    power: i32,
    model: u64,
    name: String,
}

#[derive(Clone, Default)]
struct KPlayer {
    color: [f32; 3],
    enemies: [u32; 4],
    human: bool,
    unchanged: bool,
    civ: String,
    name: String,
}

/// A unit's W line (and a complex unit's tail).
#[derive(Clone, Default)]
struct KUnit {
    id: u32,
    class: usize,
    stats: usize,
    player: usize,
    tile: (i32, i32),
    resource: (u32, i32),
    hp: i32,
    editor: bool,
    hidden: u8,
    complex: Option<KComplex>,
}

#[derive(Clone, Default)]
struct KComplex {
    transform: [[f32; 4]; 4],
    scale: f32,
    frame: u32,
    tinted: bool,
    color: [f32; 3],
    built: bool,
    foundation: bool,
    open: f32,
    fraction: f32,
    goal: i64,
    turrets: Vec<f32>,
    orbitals: usize,
    wheels: usize,
    cargo: Vec<u32>,
    power: i32,
    research: i32,
    production: i32,
    next_frame: i32,
    command: i64,
    animation: u32,
    effects: Vec<(i64, u32)>,
    previous: i64,
    next: i64,
    side: bool,
    waypoint: Option<[f32; 3]>,
}

#[derive(Default)]
struct KFrame {
    free: bool,
    skip: bool,
    music: bool,
    spheres: bool,
    sea: f32,
    current: usize,
    camera: [[f32; 4]; 4],
    units: Vec<KUnit>,
    tiles: Vec<((i32, i32), u32, Vec<u32>)>,
    viewed: i64,
    selected_viewed: i64,
    group: Vec<u32>,
    pointed: i64,
    rect: Vec<u32>,
    sway: u32,
    entries: Vec<Vec<String>>,
    objects: Vec<Vec<String>>,
    selected_units: Vec<usize>,
    selected_objects: Vec<usize>,
    selected_unit: i64,
    debug_unit: i64,
    debug_text: String,
}

struct Golden {
    model_frames: Vec<u64>,
    object_model0: Vec<usize>,
    classes: Vec<KClass>,
    stats: Vec<KStats>,
    players: Vec<KPlayer>,
    frames: Vec<KFrame>,
}

fn quoted(t: &[&str], at: usize) -> (String, usize) {
    // a 'quoted' token (no spaces in the golden's names)
    (t[at].trim_matches('\'').to_string(), at + 1)
}

fn parse() -> Golden {
    let mut g = Golden {
        model_frames: vec![],
        object_model0: vec![],
        classes: vec![],
        stats: vec![],
        players: vec![],
        frames: vec![],
    };
    let mut cur: Option<KFrame> = None;
    let mut pending = KFrame::default();
    for line in GOLDEN.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        let Some(&head) = t.first() else { continue };
        if head.starts_with("MO") {
            g.model_frames.push(t[1].parse().unwrap());
        } else if head.starts_with("OB") {
            g.object_model0.push(num(t[1], "m"));
        } else if head.starts_with('K') {
            let f = t[10].as_bytes();
            g.classes.push(KClass {
                category: t[1].parse().unwrap(),
                tile: t[2].parse().unwrap(),
                family: t[3].parse().unwrap(),
                kind: t[4].parse().unwrap(),
                selection: hex(t[5]),
                scale: hex(t[6]),
                shadow: hex(t[7]),
                l170: hex(t[8]),
                ground: hex(t[9]),
                tree: f[0] == b'1',
                flare: f[1] == b'1',
                obstacle: f[2] == b'1',
                faces: f[3] == b'1',
                land: f[4] == b'1',
                scaffolding: t[11].parse().unwrap(),
            });
        } else if head.starts_with('Q') {
            g.stats.push(KStats {
                scale: hex(t[1]),
                range: hex(t[2]),
                max: t[3].parse().unwrap(),
                power: t[4].parse().unwrap(),
                model: num(t[5], "o"),
                name: t[6].trim_matches('\'').to_string(),
            });
        } else if head.starts_with("PL") {
            g.players.push(KPlayer {
                color: [hex(t[1]), hex(t[2]), hex(t[3])],
                enemies: [t[5].parse().unwrap(), t[6].parse().unwrap(), t[7].parse().unwrap(), t[8].parse().unwrap()],
                human: t[9] == "h1",
                unchanged: t[10] == "u1",
                civ: t[11].trim_matches('\'').to_string(),
                name: t[12].trim_matches('\'').to_string(),
            });
        } else if head == "SEL" {
            pending.viewed = num(t[1], "v");
            pending.selected_viewed = num(t[2], "sv");
            pending.group = t[4..].iter().map(|s| s.parse().unwrap()).collect();
        } else if head == "E" {
            if let Some(f) = cur.take() {
                g.frames.push(f);
            }
            let mut f = std::mem::take(&mut pending);
            f.free = t[1] == "free1";
            f.music = t[3] == "music1";
            f.spheres = t[4] != "spheres0";
            f.skip = t[6] == "skip1";
            f.sea = hex(&t[10][3..]);
            f.current = num(t[14], "current");
            cur = Some(f);
        } else if head == "CAM" {
            let f = cur.as_mut().unwrap();
            for i in 0..16 {
                f.camera[i / 4][i % 4] = hex(t[1 + i]);
            }
        } else if head.starts_with('W') {
            cur.as_mut().unwrap().units.push(parse_unit(&t));
        } else if let Some(at) = head.strip_prefix('T') {
            let (x, y) = at.split_once(',').unwrap();
            let count = if t[2] == "s1" {
                2
            } else if t[1] == "v1" {
                1
            } else {
                0
            };
            let ids = t[4..].iter().map(|s| s.parse().unwrap()).collect();
            cur.as_mut().unwrap().tiles.push(((x.parse().unwrap(), y.parse().unwrap()), count, ids));
        } else if head.starts_with('F') && head[1..].chars().all(|c| c.is_ascii_digit()) {
            let f = cur.as_mut().unwrap();
            f.pointed = t.iter().find_map(|s| s.strip_prefix("picked").map(|v| v.parse().unwrap())).unwrap_or(-1);
        } else if head.starts_with('U') && head[1..].chars().all(|c| c.is_ascii_digit()) {
            cur.as_mut().unwrap().entries.push(t.iter().map(|s| s.to_string()).collect());
        } else if head.starts_with('S') && head[1..].chars().all(|c| c.is_ascii_digit()) {
            cur.as_mut().unwrap().objects.push(t.iter().map(|s| s.to_string()).collect());
        } else if head == "SU" {
            cur.as_mut().unwrap().selected_units = t[1..].iter().map(|s| s.parse().unwrap()).collect();
        } else if head == "SO" {
            cur.as_mut().unwrap().selected_objects = t[1..].iter().map(|s| s.parse().unwrap()).collect();
        } else if head == "X" {
            let f = cur.as_mut().unwrap();
            f.selected_unit = t[1].parse().unwrap();
            f.debug_unit = t[3].parse().unwrap();
            let (text, at) = quoted(&t, 4);
            f.debug_text = text;
            let sway = t.iter().position(|s| *s == "sway").unwrap();
            f.rect = t[at + 1..sway].iter().map(|s| s.parse().unwrap()).collect();
            f.sway = u32::from_str_radix(t[sway + 1], 16).unwrap();
        }
    }
    if let Some(f) = cur {
        g.frames.push(f);
    }
    g
}

fn parse_unit(t: &[&str]) -> KUnit {
    let (x, y) = t[4][1..].split_once(',').unwrap();
    let (kind, amount) = t[5][1..].split_once(',').unwrap();
    let mut u = KUnit {
        id: num(t[0], "W"),
        class: num(t[1], "c"),
        stats: num(t[2], "s"),
        player: num(t[3], "p"),
        tile: (x.parse().unwrap(), y.parse().unwrap()),
        resource: (kind.parse().unwrap(), amount.parse().unwrap()),
        hp: num(t[6], "hp"),
        editor: t[7] == "e1",
        hidden: num(t[8], "h"),
        complex: None,
    };
    if t.len() > 12 && t[12] == "C" {
        let mut c = KComplex::default();
        for i in 0..16 {
            c.transform[i / 4][i % 4] = hex(t[13 + i]);
        }
        let mut i = 29;
        c.scale = hex(t[i]);
        c.frame = t[i + 1].parse().unwrap();
        c.tinted = t[i + 2] == "tint1";
        c.color = [hex(t[i + 3]), hex(t[i + 4]), hex(t[i + 5])];
        c.built = t[i + 6] == "built1";
        c.foundation = t[i + 7] == "fnd1";
        c.open = hex(&t[i + 8][4..]);
        c.fraction = hex(&t[i + 9][2..]);
        c.goal = num(t[i + 10], "goal");
        i += 12; // past "tur"
        while !t[i].starts_with("orb") {
            c.turrets.push(hex(t[i]));
            i += 1;
        }
        c.orbitals = num(t[i], "orb");
        c.wheels = num(t[i + 1], "wh");
        i += 3; // past "cargo"
        while !t[i].starts_with("pw") {
            c.cargo.push(t[i].parse().unwrap());
            i += 1;
        }
        c.power = num(t[i], "pw");
        c.research = num(t[i + 1], "res");
        c.production = num(t[i + 2], "pt");
        c.next_frame = num(t[i + 3], "nf");
        c.command = num(t[i + 4], "cmd");
        c.animation = num(t[i + 5], "an");
        i += 7; // past "ae"
        while !t[i].starts_with("prev") {
            let (k, s) = t[i].split_once(':').unwrap();
            c.effects.push((k.parse().unwrap(), s.parse().unwrap()));
            i += 1;
        }
        c.previous = num(t[i], "prev");
        c.next = num(t[i + 1], "next");
        c.side = t[i + 2] == "side1";
        if t[i + 3] == "wp1" {
            c.waypoint = Some([hex(t[i + 4]), hex(t[i + 5]), hex(t[i + 6])]);
        }
        u.complex = Some(c);
    }
    u
}

// ---- a frame's fake world

// boxed: the fakes' addresses are their handles, taken while the vectors still grow
#[allow(clippy::vec_box)]
struct World {
    sim_world: ee_sim::World,
    unit_ids: Vec<UnitId>,
    unit_handles: Vec<u64>,
    classes: Vec<u64>,
    stats: Vec<Box<FStats>>,
    players: Vec<u64>,
    goals: Vec<u64>,
    commands: Vec<Box<FCommand>>,
    map: u64,
    by_id: BTreeMap<u32, usize>,
}

impl Drop for World {
    fn drop(&mut self) {
        for g in self.goals.drain(..) {
            ee_sim::units::goal_obj::dealloc(g);
        }
    }
}

fn build(g: &Golden, f: &KFrame) -> World {
    let mut w = World {
        sim_world: ee_sim::World::new(),
        unit_ids: vec![],
        unit_handles: vec![],
        classes: vec![],
        stats: vec![],
        players: vec![],
        goals: vec![],
        commands: vec![],
        map: 0,
        by_id: BTreeMap::new(),
    };
    for (i, k) in g.classes.iter().enumerate() {
        let mut c = FClass::new();
        c.fields.mCategory = k.category;
        c.fields.mTileSize = k.tile;
        c.fields.mFamily = k.family;
        c.fields.mUnitType = k.kind;
        c.fields.mSelectionSize = k.selection;
        c.fields.mScale = k.scale;
        c.fields.mShadowScale = k.shadow;
        c.fields.mL170 = k.l170;
        c.fields.mIsTree = k.tree;
        c.fields.mIsFlare = k.flare;
        c.fields.mIsObstacle = k.obstacle;
        c.fields.mFacesCamera = k.faces;
        c.fields.mIsLandBuildingClass = k.land;
        let h = w.sim_world.unit_classes_mut().insert(ee_sim::ids::ClassId::new(i as u16), c);
        w.classes.push(h);
    }
    for k in &g.stats {
        let mut s = FStats::new(None);
        s.fields.mScale = k.scale;
        s.fields.mRange = k.range;
        s.fields.mMaxHitPoints = k.max;
        s.fields.mPower = k.power;
        w.stats.push(s);
    }
    for (i, k) in g.players.iter().enumerate() {
        let mut p = Box::new(ee_sim::world::Player::new());
        p.rts.mPlayerID = i as u32;
        p.objects.mColor = ee_base::math::types::GeColor { red: k.color[0], green: k.color[1], blue: k.color[2] };
        p.saved.mEnemies[..4].copy_from_slice(&k.enemies);
        let h = p.as_handle();
        w.sim_world.set_player(ee_sim::ids::PlayerId::new(i as u8).unwrap(), p);
        w.players.push(h);
    }
    let mut map = Box::new(ee_sim::world::Map::new(1.0));
    map.rts.mSize = 64;
    map.rts.mU19561C = 4;
    map.reserve_tiles(64 * 64);
    map.reset_grid(64 * 64);
    for i in 0..64 * 64 {
        let (x, y) = (i % 64, i / 64);
        let (idx, _) = map.take_next_tile(map_z(x as f32, y as f32)).unwrap();
        map.set_grid_slot(x, y, Some(idx));
    }
    for ((x, y), count, _) in &f.tiles {
        let tile = map.tile_mut(*x as i64, *y as i64).unwrap();
        tile.set_visibility_word(0, count | count << 16);
        tile.set_visibility_word(1, count | count << 16);
    }
    w.map = w.sim_world.install_map(map);
    for k in &f.units {
        let mut u = Box::new(Unit::new(k.complex.is_some()));
        u.rts.mUnitID = k.id;
        u.rts.mTileX = k.tile.0;
        u.rts.mTileY = k.tile.1;
        u.rts.mIsEditorSelected = k.editor;
        u.unit.mResourceType = k.resource.0;
        u.unit.mResourceAmount = k.resource.1;
        u.unit.mHitPoints = k.hp;
        u.unit.mHiddenFlags = k.hidden;
        u.rts.mObjectKind.mValue = 1;
        u.rts.mTile = w
            .sim_world
            .map()
            .and_then(|m| m.tile(k.tile.0 as i64, k.tile.1 as i64))
            .map(|_| ee_sim::ids::TilePos::new(k.tile.0 as u16, k.tile.1 as u16));
        u.rts.mPlayer = ee_sim::ids::PlayerId::new(k.player as u8);
        u.unit.mUnitClass = Some(ee_sim::ids::ClassId::new(k.class as u16));
        u.unit.mStats = ee_sim::ids::StatsHandle::from_raw(addr(&*w.stats[k.stats]));
        if let Some(c) = &k.complex {
            u.rts.mObjectKind.mValue = 2;
            u.physical_model.location.m = c.transform;
            u.complex.mIsTinted = c.tinted;
            u.complex.mIsBuilt = c.built;
            u.complex.mIsFoundation = c.foundation;
            u.complex.mOpenFraction = c.open;
            u.complex.mAnimationFraction = c.fraction;
            u.complex.mPower = c.power;
            u.complex.mCurrentResearch = c.research;
            u.complex.mProductionTime = c.production;
            u.complex.mNextFrame = c.next_frame;
            u.complex.mAnimation = c.animation;
            if c.goal >= 0 {
                let goal = ee_sim::units::goal_obj::goal_new(c.goal as u8, false);
                w.goals.push(goal);
                u.complex.mActiveGoal = ee_sim::ids::GoalId::from_raw(goal);
            }
            if c.command >= 0 {
                w.commands.push(Box::new(FCommand { kind: c.command as u32 }));
                u.complex.mCommand = ee_sim::ids::ActionHandle::from_raw(addr(&**w.commands.last().unwrap()));
            }
        }
        w.by_id.insert(k.id, w.unit_ids.len());
        let (uid, handle) = w.sim_world.units_mut().insert(u, true);
        w.unit_ids.push(uid);
        w.unit_handles.push(handle);
    }
    // the pointers between units: a complex unit is its own, its parts, its cargo
    let handles: Vec<usize> = w.unit_handles.iter().map(|&h| h as usize).collect();
    for (i, k) in f.units.iter().enumerate() {
        if let Some(c) = &k.complex {
            let cargo_ids: Vec<Option<ee_sim::ids::UnitId>> =
                c.cargo.iter().map(|id| Some(w.unit_ids[w.by_id[id]])).collect();
            let prev_id = if c.previous >= 0 { Some(w.unit_ids[w.by_id[&(c.previous as u32)]]) } else { None };
            let next_id = if c.next >= 0 { Some(w.unit_ids[w.by_id[&(c.next as u32)]]) } else { None };
            let uid = w.unit_ids[i];
            let u = w.sim_world.units_mut().get_mut(uid).unwrap();
            u.unit.mComplexUnit = Some(uid);
            u.complex.mPreviousPart = prev_id;
            u.complex.mNextPart = next_id;
            u.complex.mCargo = cargo_ids;
        }
    }
    for ((x, y), _, ids) in &f.tiles {
        let tile = w.sim_world.map_mut().unwrap().tile_mut(*x as i64, *y as i64).unwrap();
        // the list as printed, first entry first (H5 prepend order)
        for id in ids.iter().rev() {
            tile.add_unit_raw(handles[w.by_id[id]] as u64);
        }
    }
    let current = w.sim_world.player_mut(ee_sim::ids::PlayerId::new(f.current as u8).unwrap()).unwrap();
    let viewed = if f.viewed >= 0 { handles[w.by_id[&(f.viewed as u32)]] } else { 0 };
    let selected_viewed = if f.selected_viewed >= 0 { handles[w.by_id[&(f.selected_viewed as u32)]] } else { 0 };
    current.objects.mViewedUnit = ee_sim::units::player_objects::RtsUnitHandle::from_raw(viewed);
    current.objects.mSelectedViewedUnit = ee_sim::units::player_objects::RtsUnitHandle::from_raw(selected_viewed);
    w
}

fn map_z(x: f32, y: f32) -> f32 {
    x * 0.25 - y * 0.125 + 1.5
}

// ---- the host: the driver's stand-in answers

#[derive(Default)]
struct Out {
    bars: Vec<f32>,
    name: String,
    selected: bool,
    pointed: bool,
    label: Option<String>,
    parts: Option<u64>,
}

struct Host<'a> {
    g: &'a Golden,
    f: &'a KFrame,
    w: &'a World,
    out: Out,
}

impl Host<'_> {
    fn unit_of(&self, handle: u64) -> &KUnit {
        let i = self.w.unit_handles.iter().position(|&h| h == handle).expect("a fake unit");
        &self.f.units[i]
    }
    fn class_of(&self, handle: u64) -> &KClass {
        let i = self.w.classes.iter().position(|&c| c == handle).expect("a fake class");
        &self.g.classes[i]
    }
}

impl FillHost for Host<'_> {
    fn mesh_z(&mut self, x: f32, y: f32) -> f32 {
        map_z(x, y)
    }
    fn model_frames(&mut self, object: u64, index: u64) -> u64 {
        assert_eq!(index, 0);
        self.g.model_frames[self.g.object_model0[object as usize - 1]]
    }
    fn water_tile(&mut self, x: i32, y: i32) -> bool {
        ((x + 2 * y) % 7 + 7) % 7 == 0
    }
    fn valid_tile(&mut self, x: i32, y: i32) -> bool {
        (0..64).contains(&x) && (0..64).contains(&y)
    }
    fn ground_z(&mut self, p: [f32; 3]) -> f32 {
        map_z(p[0], p[1]) - 0.25
    }
    fn physical_scale(&mut self, unit: u64) -> f32 {
        self.unit_of(unit).complex.as_ref().unwrap().scale
    }
    fn physical_frame(&mut self, unit: u64) -> u32 {
        self.unit_of(unit).complex.as_ref().unwrap().frame
    }
    fn tint(&mut self, unit: u64) -> EeGfxColor {
        let c = self.unit_of(unit).complex.as_ref().unwrap().color;
        EeGfxColor { red: c[0], green: c[1], blue: c[2] }
    }
    fn side_part(&mut self, unit: u64) -> bool {
        self.unit_of(unit).complex.as_ref().unwrap().side
    }
    fn land_building(&mut self, class: u64) -> bool {
        self.class_of(class).land
    }
    fn ground_location(&mut self, class: u64, p: [f32; 3]) -> [f32; 3] {
        [p[0], p[1], p[2] + self.class_of(class).ground]
    }
    fn group_contains(&mut self, _player: u64, unit: u64) -> bool {
        let id = self.unit_of(unit).id;
        self.f.group.contains(&id)
    }
    fn parts(&mut self, _out: *mut EeGfxFillUnit, unit: u64) {
        self.out.parts = Some(unit);
    }
    fn bars_resize(&mut self, _out: *mut EeGfxFillUnit, count: usize) {
        self.out.bars.resize(count, 0.0);
    }
    fn bars_set(&mut self, _out: *mut EeGfxFillUnit, index: usize, value: f32) {
        self.out.bars[index] = value;
    }
    fn bars_clear(&mut self, _out: *mut EeGfxFillUnit) {
        self.out.bars.clear();
    }
    fn name_clear(&mut self, _out: *mut EeGfxFillUnit) {
        self.out.name.clear();
    }
    fn name_from_stats(&mut self, _out: *mut EeGfxFillUnit, unit: u64) {
        let stats = self.unit_of(unit).stats;
        self.out.name = self.g.stats[stats].name.clone();
    }
    fn select(&mut self, _out: *mut EeGfxFillUnit) {
        self.out.selected = true;
    }
    fn point_at(&mut self, _out: *mut EeGfxFillUnit) {
        self.out.pointed = true;
    }
    fn label(&mut self, _out: *mut EeGfxFillUnit, player: u64) {
        let i = self.w.players.iter().position(|&p| p == player).unwrap();
        let p = &self.g.players[i];
        self.out.label = Some(if !p.human && !p.unchanged { p.civ.clone() } else { p.name.clone() });
    }
    fn morale(&mut self, unit: u64) -> EeGfxFillMorale {
        let effects = &self.unit_of(unit).complex.as_ref().unwrap().effects;
        match effects.iter().find(|(k, _)| *k == 2 || *k == 5 || *k == 6) {
            Some(&(_, s)) => EeGfxFillMorale { found: true, strength: s },
            None => EeGfxFillMorale::default(),
        }
    }
    fn scaffolding(&mut self, player: i32, class: u64) -> u64 {
        let s = self.class_of(class).scaffolding;
        if s < 0 {
            return 0;
        }
        // the upgrade table by type: the last class of the type wins (as the driver filled it)
        let kind = self.g.classes[s as usize].kind;
        let last = self.g.classes.iter().rposition(|c| c.kind == kind).unwrap();
        self.g.stats[player as usize * 24 + last].model + 1
    }
    fn unit(&mut self, _world: &ee_sim::World, id: i32) -> u64 {
        u32::try_from(id).ok().and_then(|id| self.w.by_id.get(&id)).map_or(0, |&i| self.w.unit_handles[i])
    }
    fn waypoint(&mut self, _world: &ee_sim::World, carrier: u64, _x: i32, _y: i32) -> EeGfxFillPoint {
        match self.unit_of(carrier).complex.as_ref().unwrap().waypoint {
            Some(p) => EeGfxFillPoint { found: true, point: p },
            None => EeGfxFillPoint::default(),
        }
    }
}

// ---- the dumps

/// A U line's render unit: its head and the C++ members the host keeps.
#[derive(Clone)]
struct Entry {
    head: EeGfxFillUnit,
    bars: Vec<f32>,
    turrets: Vec<f32>,
    name: String,
    source_unit: i64,
}

fn zero_head() -> EeGfxFillUnit {
    // SAFETY: a plain record of numbers
    let mut h: EeGfxFillUnit = unsafe { std::mem::zeroed() };
    h.transformation = GeTransformation::default();
    h.transformation.m = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    h.player_color = [1.0; 3];
    h.tint_color = [1.0; 3];
    h
}

fn parse_entry(t: &[String], classes: &[usize]) -> Entry {
    let mut h = zero_head();
    for i in 0..16 {
        h.transformation.m[i / 4][i % 4] = hex(&t[2 + i]);
    }
    h.player_color = [hex(&t[18]), hex(&t[19]), hex(&t[20])];
    h.tint_color = [hex(&t[21]), hex(&t[22]), hex(&t[23])];
    let mut i = 24;
    let mut vectors: Vec<Vec<String>> = vec![];
    for _ in 0..7 {
        let count: usize = t[i].trim_start_matches('[').trim_end_matches(']').parse().unwrap();
        vectors.push(t[i + 1..i + 1 + count].to_vec());
        i += 1 + count;
    }
    let name = t[i].trim_matches('\'').to_string();
    let class: i64 = num(&t[i + 1], "c");
    h.info = if class < 0 { 0 } else { classes[class as usize] as u64 };
    let source: i64 = num(&t[i + 2], "o");
    let source2: i64 = num(&t[i + 3], "o");
    h.source = (source + 1) as u64;
    h.source2 = (source2 + 1) as u64;
    let f: Vec<f32> = t[i + 4..i + 14].iter().map(|s| hex(s)).collect();
    (h.scale, h.selection_size, h.shadow_scale, h.ff4, h.ground_z) = (f[0], f[1], f[2], f[3], f[4]);
    (h.opacity, h.health, h.fraction, h.sub_model_offset_scale, h.fog_scale) = (f[5], f[6], f[7], f[8], f[9]);
    let n: Vec<i64> = t[i + 14..i + 27].iter().map(|s| s.parse().unwrap()).collect();
    h.category = n[0] as i32;
    h.unit_class_index = n[1] as u32;
    h.l118 = n[2] as i32;
    h.command_type = n[3] as i32;
    h.current_research = n[4] as i32;
    h.animation = n[5] as i32;
    h.grid_size = n[6] as i32;
    h.current_frame = n[7] as u32;
    h.next_frame = n[8] as u32;
    h.l134 = n[9] as i32;
    h.unit_id = n[10] as u32;
    h.player_id = n[11] as i32;
    h.area_effect_strength = n[12] as u32;
    let b = t[i + 27].as_bytes();
    h.can_place = b[0] == b'1';
    h.is_fogged = b[1] == b'1';
    h.is_tinted = b[2] == b'1';
    h.has_sub_model_offset = b[3] == b'1';
    h.second_full_opacity = b[4] == b'1';
    Entry {
        head: h,
        bars: vectors[0].iter().map(|s| hex(s)).collect(),
        turrets: vectors[1].iter().map(|s| hex(s)).collect(),
        name,
        source_unit: num(&t[1], "u"),
    }
}

fn head_words(h: &EeGfxFillUnit) -> Vec<String> {
    let mut v: Vec<String> = h.transformation.m.iter().flatten().map(|f| format!("{:08x}", f.to_bits())).collect();
    v.extend(h.player_color.iter().chain(h.tint_color.iter()).map(|f| format!("{:08x}", f.to_bits())));
    v.push(format!("info {:x} source {:x} source2 {:x}", h.info, h.source, h.source2));
    for f in [
        h.scale,
        h.selection_size,
        h.shadow_scale,
        h.ff4,
        h.ground_z,
        h.opacity,
        h.health,
        h.fraction,
        h.sub_model_offset_scale,
        h.fog_scale,
    ] {
        v.push(format!("{:08x}", f.to_bits()));
    }
    for n in [
        h.category as i64,
        h.unit_class_index as i64,
        h.l118 as i64,
        h.command_type as i64,
        h.current_research as i64,
        h.animation as i64,
        h.grid_size as i64,
        h.current_frame as i64,
        h.next_frame as i64,
        h.l134 as i64,
        h.unit_id as i64,
        h.player_id as i64,
        h.area_effect_strength as i64,
    ] {
        v.push(n.to_string());
    }
    v.push(format!(
        "{} {} {} {} {}",
        h.can_place, h.is_fogged, h.is_tinted, h.has_sub_model_offset, h.second_full_opacity
    ));
    v
}

fn frame_of(f: &KFrame, w: &World) -> EeGfxFillFrame {
    // the yaw: the camera's forward (0, 1, 0), as FillRenderLists turns it
    let m = &f.camera;
    let dx = 0.0 * m[0][2] + 1.0 * m[0][1] + 0.0 * m[0][0];
    let dy = 0.0 * m[1][0] + 0.0 * m[1][2] + 1.0 * m[1][1];
    let yaw = ee_base::math::um::um_arctan2(-dx, dy) - 0.785_398_2;
    let pointed = if f.pointed >= 0 {
        let i = w.by_id[&(f.pointed as u32)];
        if f.units[i].hp > 0 {
            w.unit_handles[i]
        } else {
            0
        }
    } else {
        0
    };
    EeGfxFillFrame {
        yaw,
        free_camera: f.free,
        sway_clock: f.sway,
        player: w.players[f.current],
        world_player: w.players[0],
        map: w.map,
        picked: f.rect.as_ptr(),
        picked_count: f.rect.len(),
        pointed,
        music_follows_battle: f.music,
        collision_spheres: f.spheres,
        sea_level: f.sea,
        space_turret_height: 0.7,
        space_station_height: 1.5,
    }
}

static REPLAY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn the_unit_and_object_fields_replay_the_cpp_bit_for_bit() {
    let _lock = REPLAY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let g = parse();
    assert_eq!(g.frames.len(), 40);
    let class_handles_of = |w: &World| -> Vec<usize> { w.classes.iter().map(|&c| c as usize).collect() };
    // the pools' slots as last dumped (the C++'s pool keeps a slot's members between frames)
    let mut pool: Vec<Option<Entry>> = vec![None; 0x200];
    let mut objects: Vec<Option<Vec<String>>> = vec![None; 0x600];
    let (mut units_checked, mut objects_checked) = (0, 0);
    for (k, f) in g.frames.iter().enumerate() {
        let mut w = build(&g, f);
        let classes = class_handles_of(&w);
        let frame = frame_of(f, &w);
        ee_sim::world::game_hooks::with_world_mut(|sw| std::mem::swap(sw, &mut w.sim_world));
        ee_sim::world::game_hooks::with_world(|sw| {
            for (i, line) in f.entries.iter().enumerate() {
                let want = parse_entry(line, &classes);
                let filled = !f.skip && want.source_unit >= 0 && want.head.unit_id as i64 == want.source_unit;
                if filled {
                    let ki = w.by_id[&(want.source_unit as u32)];
                    let unit = UnitView::from_world_id(sw, w.unit_ids[ki]).unwrap();
                    let mut head = pool[i].as_ref().map_or_else(zero_head, |e| {
                        let mut h = e.head;
                        // the class pointer of the earlier frame's world: the same class
                        h.info = e.head.info;
                        h
                    });
                    if let Some(prev) = &pool[i] {
                        let class = classes.iter().position(|&c| c as u64 == prev.head.info);
                        head.info = class.map_or(0, |c| classes[c] as u64);
                    }
                    head.source = want.head.source;
                    head.opacity = want.head.opacity;
                    // set after the fill (FillRenderLists' robotic farm pass)
                    head.second_full_opacity = want.head.second_full_opacity;
                    let bars = pool[i].as_ref().map_or(vec![0.0], |e| {
                        let mut b = e.bars.clone();
                        b.resize(1, 0.0);
                        b
                    });
                    let mut host = Host { g: &g, f, w: &w, out: Out { bars, ..Out::default() } };
                    // SAFETY: the head is a local; the fake world lives through the frame
                    unsafe { fill_unit_fields(sw, unit, &mut head, &frame, &mut host) };
                    assert_eq!(head_words(&head), head_words(&want.head), "frame {k} unit entry {i}: {line:?}");
                    assert_eq!(
                        host.out.bars.iter().map(|b| b.to_bits()).collect::<Vec<_>>(),
                        want.bars.iter().map(|b| b.to_bits()).collect::<Vec<_>>(),
                        "frame {k} unit {i}'s bars"
                    );
                    assert_eq!(host.out.name, want.name, "frame {k} unit {i}'s name");
                    assert_eq!(host.out.selected, f.selected_units.contains(&i), "frame {k} unit {i} selected");
                    assert_eq!(host.out.pointed, f.selected_unit == i as i64, "frame {k} unit {i} pointed at");
                    assert_eq!(host.out.label.is_some(), f.debug_unit == i as i64, "frame {k} unit {i} labelled");
                    if let Some(text) = &host.out.label {
                        assert_eq!(text, &f.debug_text);
                    }
                    let c = f.units[ki].complex.as_ref();
                    if host.out.parts.is_some() {
                        assert_eq!(&want.turrets, &c.unwrap().turrets, "frame {k} unit {i}'s turrets");
                    }
                    units_checked += 1;
                }
                pool[i] = Some(want);
            }
            for (i, line) in f.objects.iter().enumerate() {
                let source: i64 = num(&line[1], "u");
                let fogged = line[16] == "1";
                if !f.skip && source >= 0 && !fogged {
                    let ki = w.by_id[&(source as u32)];
                    let unit = UnitView::from_world_id(sw, w.unit_ids[ki]).unwrap();
                    let mut out = EeGfxFillObject {
                        location: [0.0; 3],
                        object: num::<u64>(&line[5], "o") + 1,
                        model_scale: 0.0,
                        selection_size: 0.0,
                        scale: 0.0,
                        f1c: 0.0,
                        health: 0.0,
                        opacity: hex(&line[11]),
                        fraction: 0.0,
                        model_index: 0,
                        current_frame: 0,
                        next_frame: 0,
                        is_fogged: true,
                        gap: [0; 3],
                    };
                    // the slot's earlier selection size (written only for a selected object)
                    out.selection_size = objects[i].as_ref().map_or(0.0, |p| hex(&p[7]));
                    let mut transformation = GeTransformation::default();
                    let mut host = Host { g: &g, f, w: &w, out: Out::default() };
                    let selected = fill_object_fields(sw, unit, &mut out, &frame, &mut transformation, &mut host);
                    let got = format!(
                        "{:08x} {:08x} {:08x} o{} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {:08x} {} {} {} {}",
                        out.location[0].to_bits(),
                        out.location[1].to_bits(),
                        out.location[2].to_bits(),
                        out.object - 1,
                        out.model_scale.to_bits(),
                        out.selection_size.to_bits(),
                        out.scale.to_bits(),
                        out.f1c.to_bits(),
                        out.health.to_bits(),
                        out.opacity.to_bits(),
                        out.fraction.to_bits(),
                        out.model_index,
                        out.current_frame,
                        out.next_frame,
                        out.is_fogged as i32
                    );
                    assert_eq!(got, line[2..].join(" "), "frame {k} object {i}");
                    assert_eq!(selected, f.selected_objects.contains(&i), "frame {k} object {i} selected");
                    objects_checked += 1;
                }
                objects[i] = Some(line.clone());
            }
        });
        ee_sim::world::game_hooks::with_world_mut(|sw| std::mem::swap(sw, &mut w.sim_world));
    }
    assert!(units_checked > 200 && objects_checked > 40, "{units_checked} units, {objects_checked} objects");
}

#[test]
// c_long is 32 or 64 bits by the data model
#[allow(clippy::unnecessary_cast)]
fn the_effect_readers_and_the_drawn_facts_read_the_golden_world() {
    let _lock = REPLAY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    use crate::gfx::effect_views;
    use crate::gfx::fill::unit_drawn_facts;
    use ee_sim::world::{PlayerView, TileView};
    let g = parse();
    let mut checked = 0;
    for f in g.frames.iter().take(12) {
        let mut w = build(&g, f);
        let current = w.players[f.current];
        ee_sim::world::game_hooks::with_world_mut(|sw| std::mem::swap(sw, &mut w.sim_world));
        for (i, k) in f.units.iter().enumerate() {
            let class = &g.classes[k.class];
            let stats = &g.stats[k.stats];
            ee_sim::world::game_hooks::with_world(|sw| {
                let u = UnitView::from_world_id(sw, w.unit_ids[i]);
                let p = PlayerView::from_world_handle(sw, current);
                assert_eq!(effect_views::unit_scale(u).to_bits(), stats.scale.to_bits());
                assert_eq!(effect_views::selection_size(sw, u).to_bits(), class.selection.to_bits());
                assert_eq!(effect_views::max_hit_points(u), stats.max as i32);
                assert_eq!(effect_views::unit_class_scale(sw, u).to_bits(), class.scale.to_bits());
                assert_eq!(effect_views::has_complex(sw, u), k.complex.is_some());
                let tile = effect_views::unit_tile(sw, u);
                assert_eq!((tile.size, tile.x, tile.y), (class.tile as f32, k.tile.0 as f32, k.tile.1 as f32));
                let owner = &g.players[k.player];
                let enemy = k.player != f.current && g.players[f.current].enemies[k.player] != 0 && k.player != 0;
                assert_eq!(effect_views::confirm_enemy(sw, u, p), enemy);
                if let Some(c) = &k.complex {
                    assert_eq!(effect_views::unit_location(sw, u).m, c.transform);
                    let color = effect_views::player_color(sw, u);
                    assert_eq!([color.red, color.green, color.blue], owner.color);
                    assert_eq!(effect_views::icons_owner(sw, u, p), k.player == f.current && c.built);
                    let vent = effect_views::vent_unit(sw, u);
                    assert_eq!((vent.dead, vent.max_hit_points), (c.command == 6003, stats.max as f32));
                    let farm = effect_views::farm_unit(sw, u);
                    assert_eq!(
                        (farm.tile_x, farm.tile_y, farm.tile_size, farm.built),
                        (k.tile.0 as i32, k.tile.1 as i32, class.tile as i32, c.built)
                    );
                    assert_eq!(effect_views::market_unbuilt(sw, u), class.kind == 0x321 && !c.built && !c.foundation);
                }
                // the drawn facts of a unit on its tile
                let raw_tile = sw.units().get(w.unit_ids[i]).unwrap().rts.mTile;
                let tile_handle = raw_tile.and_then(|pos| sw.map()?.tile_at_pos(pos)).map(|t| t.as_handle());
                let words =
                    sw.map().unwrap().tile(k.tile.0 as i64, k.tile.1 as i64).unwrap().visibility_word(0).unwrap_or(0);
                let Some(tile_handle) = tile_handle else {
                    return;
                };
                let unit = u.unwrap();
                let tile = TileView::from_world_handle(sw, tile_handle).unwrap();
                let player = p.unwrap();
                let facts = unit_drawn_facts(sw, unit, tile, player, f.free, 7, 9);
                assert_eq!(facts.seen, (words >> ((f.current & 1) << 4) & 0xff) > 1);
                assert_eq!(
                    (facts.food, facts.has_complex, facts.category, facts.owner_id, facts.unit_type, facts.tile_size),
                    (
                        k.resource.0 == 2 && k.resource.1 > 0,
                        k.complex.is_some(),
                        class.category as i32,
                        k.player as i32,
                        class.kind as i32,
                        class.tile as i32
                    )
                );
                assert_eq!(
                    (facts.mine, facts.id, facts.unit_count, facts.object_count),
                    (k.player == f.current, k.id as i32, 7, 9)
                );
                assert_eq!(facts.path_marker, class.kind == 0x104 || class.kind == 0xdf);
            });
            checked += 1;
        }
        ee_sim::world::game_hooks::with_world_mut(|sw| std::mem::swap(sw, &mut w.sim_world));
    }
    assert!(checked > 200, "{checked}");
}
