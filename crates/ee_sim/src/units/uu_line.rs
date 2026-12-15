//! Line of fire and its capture records. A single arena read supplies the inputs for each
//! walk. Only the detailed, non-melee path needs to resolve graphic assets.

use crate::app::capture::Recording;
use crate::app::capture_record::Record;
use std::sync::Arc;

use crate::combat::geometry::{
    tile_line, weapon_height, EeCombatWeaponIn, EE_COMBAT_WEAPON_KIND_BARE, EE_COMBAT_WEAPON_KIND_BOX,
    EE_COMBAT_WEAPON_KIND_POINT, EE_COMBAT_WEAPON_KIND_TURRET,
};
use crate::combat::walks::{line_blocked, EeCombatLineIn, EeCombatTargetTop, LineHost};
use crate::geom::graphic::{GraphicPart, Tag};
use crate::units::rec::unit_in;

/// Keep only the recording that supplied the input. A path can outlive
/// the read that prepared it and may span several game callbacks.
#[derive(Clone, Default)]
pub struct CombatCapture(Option<Arc<Recording>>);

impl CombatCapture {
    pub(crate) fn new(recording: &Arc<Recording>) -> Self {
        Self(recording.active().then(|| recording.clone()))
    }

    pub(crate) fn record(&self, tag: u32) -> Option<Record> {
        Some(Record::for_recording(tag, self.0.clone()?))
    }
}

/// `EE_COMBAT_TAG(a, b, c, d)`: the first letter in the low byte.
pub(crate) const TAG_CBLB: u32 = u32::from_le_bytes(*b"CBLB");
pub(crate) const TAG_CBWP: u32 = u32::from_le_bytes(*b"CBWP");
pub(crate) const TAG_CBTL: u32 = u32::from_le_bytes(*b"CBTL");

pub trait LfHost {
    type Model;
    fn records<R>(&self, read: impl FnOnce(&crate::World) -> R) -> R;
    fn model(&mut self, unit: u64) -> Self::Model;
    fn part(&mut self, model: &Self::Model, animation: usize) -> GraphicPart;
    fn box_top(&mut self, model: &Self::Model, animation: usize, frame: u32) -> [f32; 3];
    fn sound_frame(&mut self, unit: u64) -> u32;
    fn tag_chain(&mut self, model: &Self::Model, tag: Tag, frame: u32) -> crate::units::uc_create::TagChain;
    /// `EEIsTileTopAbove(x, y, height, &wall, bare)` (uu_world.rs, noted): above, the wall found
    fn tile_top_above(&mut self, x: i32, y: i32, height: f32, bare: bool) -> (bool, u64);
    fn active_capture(&self, w: &crate::World) -> CombatCapture {
        CombatCapture::new(&w.shared.recording)
    }
    /// a record's `Commit()`
    fn commit(&mut self, record: &Record);
}

pub(super) fn location(unit: Option<&crate::world::Unit>) -> [f32; 16] {
    let Some(u) = unit else {
        return [0.; 16];
    };
    let m = &u.physical_model.location.m;
    std::array::from_fn(|i| m[i / 4][i % 4])
}

pub(super) fn stats<'a>(
    w: &'a crate::World,
    unit: Option<&crate::world::Unit>,
) -> Option<&'a crate::world::unit_class_upgrade::UnitClassUpgrade> {
    w.upgrade(crate::ids::StatsHandle::opt_u64(unit?.unit.mStats))
}

/// `EEGetTileLine(x1, y1, x2, y2, &tiles, ends, thin)`: the tiles (ee_combat's rasteriser); CBTL records them.
pub fn tile_line_recorded<H: LfHost + ?Sized>(
    h: &mut H,
    capture: &CombatCapture,
    [x1, y1]: [i32; 2],
    [x2, y2]: [i32; 2],
    ends: bool,
    thin: bool,
) -> Vec<(i32, i32)> {
    let tiles = tile_line(x1, y1, x2, y2, ends, thin);
    if let Some(mut r) = capture.record(TAG_CBTL) {
        for v in [x1, y1, x2, y2, i32::from(ends), i32::from(thin)] {
            r.i32(v);
        }
        r.i32(tiles.len() as i32);
        for &(x, y) in &tiles {
            r.i32(x);
            r.i32(y);
        }
        h.commit(&r);
    }
    tiles
}

/// The shot's start: the shooter's height, or (not bare) its weapon tag point's. The model's data at its frame
/// (the tag point, the model chain's transforms, the turret's yaw, the box); the arithmetic is ee_combat's
/// `weapon_height`; CBWP records it.
fn start_height<H: LfHost + ?Sized>(h: &mut H, recording: &CombatCapture, unit: u64, bare: bool) -> f32 {
    let (complex, matrix) = h.records(|w| {
        let complex = unit_in(w, unit).and_then(|u| w.units().get(u.unit.mComplexUnit?));
        (complex.map_or(0, crate::world::Unit::as_handle), location(complex))
    });
    let mut i = EeCombatWeaponIn { location: matrix, ..Default::default() };
    let mut chain = Vec::new();
    if bare {
        i.kind = EE_COMBAT_WEAPON_KIND_BARE;
    } else {
        let model = h.model(unit);
        let (slot, frame, index, scale) = h.records(|w| {
            let Some(u) = unit_in(w, complex) else { return (0, 0, 0, 1.) };
            (
                u.complex.mAnimation as usize,
                u.physical_model.frame,
                u.complex.mWeaponTagPoint as usize,
                u.physical_model.scale,
            )
        });
        let part = h.part(&model, slot);
        i.list_present = i32::from(part.tag_count.is_some());
        i.scale = scale;
        let tag = part.points.get(index).copied();
        if part.turrets > 0 {
            i.kind = EE_COMBAT_WEAPON_KIND_TURRET;
            if let Some(turret) = part.turret_for(index) {
                i.turret = 1;
                i.yaw = h.records(|w| unit_in(w, complex).map_or(0., |u| u.complex.mTurretAngles[turret as usize]));
            }
        } else if part.tag_count.is_some() && tag.is_some() {
            i.kind = EE_COMBAT_WEAPON_KIND_POINT;
        } else {
            i.kind = EE_COMBAT_WEAPON_KIND_BOX;
            i.top = h.box_top(&model, slot, frame);
        }
        if let Some(tag) = tag.filter(|_| i.kind != EE_COMBAT_WEAPON_KIND_BOX) {
            let data = h.tag_chain(&model, tag, frame);
            i.point = data.point;
            chain = data.transforms;
            i.chain = chain.len() as i32;
        }
    }
    let height = weapon_height(&i, &chain);
    if let Some(mut r) = recording.record(TAG_CBWP) {
        weapon_in_bytes(&mut r, &i);
        for step in &chain {
            step.iter().for_each(|&v| r.f32(v));
        }
        r.f32(height);
        h.commit(&r);
    }
    height
}

/// `theRecord.Bytes(&in, sizeof(in))` of an `EeCombatWeaponIn` (its fields in order: no padding).
fn weapon_in_bytes(r: &mut Record, i: &EeCombatWeaponIn) {
    r.i32(i.kind);
    r.i32(i.list_present);
    i.location.iter().for_each(|&v| r.f32(v));
    r.f32(i.scale);
    r.i32(i.turret);
    r.f32(i.yaw);
    i.point.iter().for_each(|&v| r.f32(v));
    i.top.iter().for_each(|&v| r.f32(v));
    r.i32(i.chain);
}

/// The target's top (nothing for a target without a complex unit).
fn target_top<H: LfHost + ?Sized>(h: &mut H, target: u64) -> EeCombatTargetTop {
    let Some((complex, frame)) = h.records(|w| {
        let u = w.units().get(unit_in(w, target)?.unit.mComplexUnit?)?;
        Some((u.as_handle(), u.physical_model.frame))
    }) else {
        return Default::default();
    };
    let model = h.model(target);
    let (slot, mut top) = h.records(|w| {
        let u = unit_in(w, complex);
        (
            u.map_or(0, |u| u.complex.mAnimation as usize),
            EeCombatTargetTop {
                present: 1,
                scale: stats(w, unit_in(w, target)).map_or(0., |s| s.fields.mScale),
                built: i32::from(u.is_some_and(|u| u.complex.mIsBuilt)),
                hit_points: u.map_or(0, |u| u.unit.mHitPoints),
                max_hit_points: stats(w, u).map_or(0, |s| s.fields.mMaxHitPoints),
                z: u.map_or(0., |u| u.physical_model.location.m[2][3]),
                box_top: 0.,
            },
        )
    });
    top.box_top = h.box_top(&model, slot, frame)[2];
    top
}

/// The line of fire's world (the C++'s `EELineOfFireHost`): the shooter, the target, the blocker written.
struct Line<'h, H: LfHost + ?Sized> {
    h: &'h mut H,
    capture: &'h CombatCapture,
    unit: u64,
    target: u64,
    blocker: Option<u64>,
}

impl<H: LfHost + ?Sized> LineHost for Line<'_, H> {
    fn start_height(&mut self, bare: bool) -> f32 {
        start_height(self.h, self.capture, self.unit, bare)
    }
    fn tile_line(&mut self, from_x: i32, from_y: i32, to_x: i32, to_y: i32) -> Vec<(i32, i32)> {
        tile_line_recorded(self.h, self.capture, [from_x, from_y], [to_x, to_y], false, true)
    }
    fn target_top(&mut self) -> EeCombatTargetTop {
        target_top(self.h, self.target)
    }
    fn tile_top_above(&mut self, x: i32, y: i32, height: f32, bare: bool) -> bool {
        let (above, wall) = self.h.tile_top_above(x, y, height, bare);
        self.blocker = Some(wall);
        above
    }
}

/// `EEIsLineToUnitBlocked(unit, target, &blocker, &x, &y)`: whether a wall on the tile line blocks the unit's shot;
/// the blocker (when one was asked), the last tile reached. CBLB records it.
pub fn line_to_unit_blocked<H: LfHost + ?Sized>(h: &mut H, unit: u64, target: u64) -> (bool, Option<u64>, i32, i32) {
    let (i, recording) = h.records(|w| {
        let from = unit_in(w, unit);
        let to = unit_in(w, target);
        let class = from.and_then(|u| w.class(u.unit.mUnitClass?));
        let input = EeCombatLineIn {
            from_x: from.map_or(0, |u| u.rts.mTileX),
            from_y: from.map_or(0, |u| u.rts.mTileY),
            to_x: to.map_or(0, |u| u.rts.mTileX),
            to_y: to.map_or(0, |u| u.rts.mTileY),
            skips_check: i32::from(class.is_some_and(|c| c.fields.mSkipsLineOfFireCheck)),
            target_alive: i32::from(to.is_some_and(|u| u.unit.mHitPoints > 0)),
            bare: i32::from(class.is_some_and(|c| c.fields.mIsMelee)),
        };
        (input, h.active_capture(w))
    });
    let mut line = Line { h, capture: &recording, unit, target, blocker: None };
    let out = line_blocked(&i, &mut line);
    let blocker = line.blocker;
    let blocked = out.blocked != 0;
    if let Some(mut r) = recording.record(TAG_CBLB) {
        let (ids, b) = h.records(|w| {
            let id = |handle| if handle == 0 { -1 } else { unit_in(w, handle).map_or(0, |u| u.rts.mUnitID as i32) };
            ([id(unit), id(target)], blocker.map_or(-1, id))
        });
        ids.iter().for_each(|&v| r.i32(v));
        for v in [i.from_x, i.from_y, i.to_x, i.to_y] {
            r.i32(v);
        }
        r.i32(i32::from(blocked));
        r.i32(out.x);
        r.i32(out.y);
        r.i32(i32::from(blocker.is_some()));
        r.i32(b);
        h.commit(&r);
    }
    (blocked, blocker, out.x, out.y)
}

/// `EEIsLineToUnitBlocked(unit, target, ...)`'s answer for an explicit simulation owner.
#[cfg(not(test))]
pub(crate) fn line_blocked_for(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    unit: u64,
    target: u64,
) -> bool {
    line_to_unit_blocked(&mut game::Game::for_owner(owner), unit, target).0
}

/// `EEIsLineToUnitBlocked(unit, target, ...)`'s answer (the combat goals' line read, combat/cg_goal.rs).
#[cfg(not(test))]
pub(crate) fn line_blocked_in_game(unit: u64, target: u64) -> bool {
    line_blocked_for(None, unit, target)
}

/// The game's line of fire host (uu_fill.rs's bodies ask the same statements).
#[cfg(not(test))]
pub(crate) fn game_host() -> impl LfHost {
    game::Game::default()
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;
    use crate::world::game_hooks::GameWorld;

    #[derive(Default)]
    pub(crate) struct Game<'a> {
        owner: Option<&'a dyn GameWorld>,
    }

    impl<'a> Game<'a> {
        pub(crate) fn for_owner(owner: Option<&'a dyn GameWorld>) -> Self {
            Self { owner }
        }
    }

    impl LfHost for Game<'_> {
        type Model = crate::units::host_fwd::UnitModel;
        fn records<R>(&self, read: impl FnOnce(&crate::World) -> R) -> R {
            crate::combat::world_views::inspect_or_global(self.owner, read)
        }
        fn model(&mut self, unit: u64) -> Self::Model {
            crate::units::host_fwd::unit_model_state(unit)
        }
        fn part(&mut self, model: &Self::Model, animation: usize) -> GraphicPart {
            model.assets.graphics.part(model.handle, animation, crate::geom::graphic::Tags::WeaponWithTurrets)
        }
        fn box_top(&mut self, model: &Self::Model, animation: usize, frame: u32) -> [f32; 3] {
            let assets = &model.assets;
            let source = assets.graphics.model(model.handle, animation);
            let p = assets.models.frame(source, frame).bounds.top_right_back;
            [p.x, p.y, p.z]
        }
        fn sound_frame(&mut self, unit: u64) -> u32 {
            let model = self.model(unit);
            if model.handle == 0 {
                return 0;
            }
            model.assets.graphics.fields(model.handle).map_or(0, |g| g.mSound1Frames[0])
        }
        fn tag_chain(&mut self, model: &Self::Model, tag: Tag, frame: u32) -> crate::units::uc_create::TagChain {
            model.assets.models.tag_chain(tag, frame)
        }
        fn tile_top_above(&mut self, x: i32, y: i32, height: f32, bare: bool) -> (bool, u64) {
            crate::units::uu_ffi::tile_top_above(x, y, height, bare)
        }
        fn commit(&mut self, record: &Record) {
            record.commit();
        }
    }

    pub(crate) fn line_blocked_with_blocker(
        owner: Option<&dyn GameWorld>,
        unit: u64,
        target: u64,
    ) -> (bool, Option<u64>, i32, i32) {
        line_to_unit_blocked(&mut Game::for_owner(owner), unit, target)
    }

    /// `EEIsLineToUnitBlocked`: `blocker` written only when a tile was asked; `x`, `y` the last tile reached.
    pub fn ee_units_lf_line_blocked(unit: u64, target: u64, blocker: &mut u64, x: &mut i32, y: &mut i32) -> u8 {
        let (blocked, wall, last_x, last_y) = line_blocked_with_blocker(None, unit, target);
        if let Some(w) = wall {
            *blocker = w;
        }
        *x = last_x;
        *y = last_y;
        u8::from(blocked)
    }
}

#[cfg(test)]
#[path = "uu_line_tests.rs"]
pub(super) mod tests;
