//! Run a herd operation on an owned snapshot so nested calls can access the live herd.
#![cfg(not(test))]
// `c_long`/`c_ulong` are 32 bits on Windows and 64 elsewhere
#![allow(clippy::unnecessary_cast, clippy::useless_conversion)]

use super::file::SaveFile;
use super::herd::{EeHerdFields, EeHerdPoint, Herd};
use super::herd_world::Game;
use crate::astar::objects::{AreaEdit, HerdSnapshot};
use crate::units::player_save::SaveCtx;
use crate::world::game_hooks::GameWorld;

fn edit_herd_in<'a, R>(
    owner: &'a dyn GameWorld,
    edit: AreaEdit<EeHerdFields>,
    body: impl FnOnce(&mut Herd<'_, Game<&'a dyn GameWorld>>) -> R,
) -> (u64, R) {
    edit.run_with_in(
        owner,
        |world| world.shared.clone(),
        |herd, fields, runtime, assets| {
            let mut game = Game { tick: owner, herd, runtime, assets };
            (herd, body(&mut Herd::new(&mut game, fields)))
        },
    )
}

fn with_herd_in<'a, R>(
    owner: &'a dyn GameWorld,
    h: u64,
    body: impl FnOnce(&mut Herd<'_, Game<&'a dyn GameWorld>>) -> R,
) -> R {
    edit_herd_in(owner, AreaEdit::Update(h), body).1
}

/// `kAIAreaHerd` (ee/EEAIKindIDs.h)
const AREA_KIND_HERD: i32 = 9;

/// `new EEHerd()`: no units, leader, target or path request, then `Clear`. Its handle (the `EEAIArea*`).
pub(crate) fn new_default(owner: &dyn GameWorld) -> u64 {
    let snapshot = owner.update(|w| {
        let (_, handle) = w.areas_mut().alloc_herd(AREA_KIND_HERD);
        HerdSnapshot::archive(w, handle)
    });
    snapshot.run(owner, |herd, fields, runtime, assets| {
        let mut game = Game { tick: owner, herd, runtime, assets };
        let mut h = Herd::new(&mut game, fields);
        h.reset_handles();
        h.clear();
        herd
    })
}

/// `new EEHerd(player, animal, id)` in `owner`: its handle.
pub fn new_herd_in(owner: &dyn GameWorld, player: u64, (animal, id): (i32, u16)) -> u64 {
    edit_herd_in(owner, AreaEdit::Create(AREA_KIND_HERD), |x| x.construct(player, animal, id)).0
}

/// `delete` of a herd in `owner` (0: nothing).
pub fn delete_herd_in(owner: &dyn GameWorld, h: u64) {
    if h == 0 {
        return;
    }
    edit_herd_in(owner, AreaEdit::Delete(h), |x| x.clear());
}

/// The unit's herd's `AttackBack(unit, true)` or `HandleUnitHit(unit)` in `owner`.
pub fn unit_herd_act_in(owner: &dyn GameWorld, unit: u64, attack_back: bool) {
    let h = owner.inspect(|w| crate::world::UnitView::from_world_handle(w, unit).map_or(0, |u| u.herd_handle()));
    if attack_back {
        with_herd_in(owner, h, |x| x.attack_back(unit, true));
    } else {
        with_herd_in(owner, h, |x| x.handle_unit_hit(unit));
    }
}

/// `AddUnit` in `owner`.
pub fn add_unit_in(owner: &dyn GameWorld, herd: u64, unit: u64) -> bool {
    edit_herd_in(owner, AreaEdit::TimedUpdate(herd), |h| h.add_unit(unit)).1
}

/// `RemoveUnit` in `owner`.
pub fn remove_unit_in(owner: &dyn GameWorld, herd: u64, unit: u64) -> bool {
    with_herd_in(owner, herd, |h| h.remove_unit(unit))
}

/// `HasUnit` in `owner`.
pub fn has_unit_in(owner: &dyn GameWorld, herd: u64, unit: u64) -> bool {
    with_herd_in(owner, herd, |h| h.has_unit(unit))
}

/// `CanTake` in `owner`.
pub fn can_take_in(owner: &dyn GameWorld, herd: u64, unit: u64, check_range: bool) -> bool {
    with_herd_in(owner, herd, |h| h.can_take(unit, check_range))
}

/// `Update`.
pub(crate) fn update(
    owner: &dyn crate::world::game_hooks::GameWorld,
    step: crate::astar::objects::HerdSnapshot,
    time: u32,
) {
    step.run(owner, |herd, fields, runtime, assets| {
        let mut game = Game { tick: owner, herd, runtime, assets };
        Herd::new(&mut game, fields).update(time);
    });
}

/// `Create` (the area's override) over `tiles` in `owner`.
pub fn herd_create_in(owner: &dyn GameWorld, herd: u64, tiles: &[EeHerdPoint]) {
    with_herd_in(owner, herd, |h| h.create(tiles))
}

/// Release the roster borrow before touching the archive or invoking game callbacks.
pub(crate) fn transfer(
    owner: &dyn GameWorld,
    snapshot: HerdSnapshot,
    major: u32,
    minor: u32,
    mut stream: SaveCtx,
    save: bool,
) -> i32 {
    let mut file = SaveFile::new(&mut stream);
    snapshot.run(owner, |herd, fields, runtime, assets| {
        let mut game = Game { tick: owner, herd, runtime, assets };
        let mut h = Herd::new(&mut game, fields);
        if save {
            h.save(major, minor, &mut file)
        } else {
            h.load(major, minor, &mut file)
        }
    })
}

/// `RepairPointers` in `owner`.
pub fn repair_pointers_in(owner: &dyn GameWorld, herd: u64, (major, minor): (u32, u32)) -> i32 {
    with_herd_in(owner, herd, |h| h.repair_pointers(major, minor))
}
