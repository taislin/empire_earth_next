//! `extern "C"` for the scenario editor's actions whole in Rust (`editor_whole.rs`): the record an `EESEARust`
//! (`ee/EESEARust.h`) holds, made, begun, run and freed by it, and the calls of the actions' users (the rotation,
//! the trigger area's corner, the wall and gate placements). The host is `ee_screenscpp_sew` (`Scenario Editor
//! Actions/EESEARust.cpp`), its sequences composed in `editor_seax.rs`.

use core::ffi::c_void;

use std::sync::{Arc, Mutex};

use ee_base::math::types::GeTransformation;

use crate::screens::editor_events::{SeeHost, SeeKind};
use crate::screens::editor_place::SepHost;
use crate::screens::editor_seax;
use crate::screens::editor_seax_ffi::Seax;
use crate::screens::editor_whole::{SewAction, SewActionRef, SewElevation, SewGate, SewHost, SewWall};

#[derive(Default)]
struct Host<'a>(Option<crate::gamecpp::ghost_preview::PlacementOwner>, Option<&'a crate::sim_world::WorldCell>);

impl Host<'_> {
    fn world(&self) -> Option<&crate::sim_world::WorldCell> {
        self.0.as_ref().map(|placement| placement.world).or(self.1)
    }
}

impl SepHost for Host<'_> {
    fn with_placement<R: Default>(&mut self, work: impl FnOnce(&mut Self) -> R) -> R {
        let Some(preview) = &self.0 else { return R::default() };
        let _placement = preview.preview.section.lock();
        work(self)
    }

    fn parts(&mut self, id: i32, out: &mut [i32]) -> usize {
        editor_seax::parts(&mut Seax(self.world()), id, out)
    }
    fn sep(&mut self, op: u32, p: usize, t: &mut GeTransformation, i: &mut [i32; 8], f: &mut [f32; 4]) -> i32 {
        if op == super::editor_place::EE_SCREENS_SEP_GHOST_COUNT {
            return self.0.as_ref().map_or(0, |placement| {
                placement.world.inspect(std::panic::Location::caller(), ee_sim::app::ghosts::count_in) as i32
            });
        }
        if op == super::editor_place::EE_SCREENS_SEP_CLEAR_GHOSTS {
            if let Some(placement) = &self.0 {
                crate::gamecpp::world::clear_ghosts(placement.world);
            }
            return 0;
        }
        if op == super::editor_place::EE_SCREENS_SEP_GHOST_FOR {
            let Some(preview) = &self.0 else { return 0 };
            let source = preview.world.inspect(std::panic::Location::caller(), |w| {
                let unit = ee_sim::units::ffi::resolve_unit_in(w, i[0] as u32)?;
                let player = unit.rts.mPlayer.map_or(0, |id| w.player_handle(id));
                Some((player, w.class(unit.unit.mUnitClass?)?.fields.mUnitType))
            });
            if let Some((player, kind)) = source {
                ee_sim::units::ghost_make::create(
                    &mut crate::gamecpp::ghost_preview::footprint(preview.world, &preview.preview),
                    i64::from(kind),
                    player,
                    f[0],
                    true,
                );
            }
            return 0;
        }
        if let Some(r) = editor_seax::sep(&mut Seax(self.world()), op, t, i, f) {
            return r;
        }
        crate::screens::editor_seax_ffi::host(self.world(), editor_seax::EE_SCREENS_SEAX_SEP + op, p, 0, Some(t), i, f)
            as i32
    }
}

impl SewHost for Host<'_> {
    fn localize(&mut self, job: &super::editor_selt::Localization) {
        super::editor_selt_ffi::run_localization(job);
    }
    fn random_map(&mut self, players: &[i32], local: i32, style: i32, epoch: i32, size: i32) -> [f32; 3] {
        editor_seax::random_map(&mut Seax(self.world()), players, local, style, epoch, size)
    }
    fn op(&mut self, op: u32, p: usize, i: &mut [i32; 8], f: &mut [f32; 4]) -> i32 {
        use super::editor_whole::{EE_SCREENS_SEW_OP_CONTINENTS_BUILD, EE_SCREENS_SEW_OP_CONTINENTS_CLEAR};
        if matches!(op, EE_SCREENS_SEW_OP_CONTINENTS_CLEAR | EE_SCREENS_SEW_OP_CONTINENTS_BUILD) {
            let owner = self.1.expect("map creation runs in a world");
            let map = crate::gamecpp::records::g_rts().mMap as usize;
            if op == EE_SCREENS_SEW_OP_CONTINENTS_CLEAR {
                crate::gamecpp::app_direct::continents_clear(owner, map);
            } else {
                crate::gamecpp::app_direct::continents_build_regions(owner, map);
            }
            return 0;
        }
        if let Some(r) = editor_seax::sew(&mut Seax(self.world()), op, p, i, f) {
            return r;
        }
        crate::screens::editor_seax_ffi::host(self.world(), editor_seax::EE_SCREENS_SEAX_SEW + op, p, 0, None, i, f)
            as i32
    }
    fn delete(&mut self, what: crate::screens::editor_actions::SeuDelete) {
        crate::screens::editor_actions::delete_units(&mut crate::screens::editor_actions_ffi::Selection, what);
    }
    fn elevation(&mut self) -> Option<SewElevation> {
        editor_seax::elevation(&mut Seax(self.world()), crate::screens::editor_map_ffi::elevation_input())
    }
}

/// The action of `kind` (`EE_SCREENS_SEW_*`) for the `EESEARust` `owner`, with its object and arguments; `None` for
/// an unknown kind.
pub fn ee_screens_sew_new(
    owner: usize,
    kind: u32,
    object: usize,
    a: i32,
    b: i32,
    c: i32,
    d: i32,
) -> Option<SewActionRef> {
    SewAction::new(&mut Host::default(), owner, kind, object, a, b, c, d).map(SewActionRef::from_action)
}

/// After the `EESEARust` holds it: the kinds made posted post.
pub fn ee_screens_sew_begin(action: &SewActionRef) {
    action.with(|a| a.begin(&mut Host::default()));
}

/// `Virtual4`.
pub fn ee_screens_sew_run(action: &SewActionRef, owner: &crate::sim_world::WorldCell) {
    action.with(|a| a.run(&mut Host(action.placement(), Some(owner))));
}

/// The `EESEARust`'s destructor.
pub fn ee_screens_sew_free(action: &SewActionRef) {
    if let Some(action) = action.take() {
        action.free(&mut Host::default());
    }
}

/// The rotation's yaw kept and the action posted (`EESEARotateUnits::Rotate`).
pub fn ee_screens_sew_rotate(action: &SewActionRef, yaw: f32) {
    action.with(|a| a.rotate(&mut Host::default(), yaw));
}

/// The trigger area's dragged corner (`EESEAPaintArea::SetCorner`).
pub fn ee_screens_sew_area_corner(action: &SewActionRef, x: i32, y: i32) {
    action.with(|a| a.area_corner(&mut Host::default(), x, y));
}

/// `EESEAPlaceWall::Place`: a wall line queued and the action posted.
pub fn ee_screens_sew_wall(action: &SewActionRef, x0: f32, y0: f32, x1: f32, y1: f32, player: i32, technology: i32) {
    let wall = SewWall { start: (x0, y0), end: (x1, y1), player, technology };
    action.with(|a| a.place_wall(&mut Host::default(), wall));
}

/// `EESEAPlaceGate::Place`: a gate queued and the action posted when every ghost can be placed; 1 when it was.
pub fn ee_screens_sew_gate(
    action: &SewActionRef,
    x: i32,
    y: i32,
    player: i32,
    technology: i32,
    direction: i32,
    placement: crate::gamecpp::ghost_preview::PlacementOwner,
) -> u8 {
    let gate = SewGate { x, y, player, technology, direction };
    action.with(|a| u8::from(a.place_gate(&mut Host(Some(placement), None), gate))).unwrap_or(0)
}

/// `EESEAPlaceUnit::Place(player)`: 1 when any unit was queued (the action posted).
pub fn ee_screens_sew_place_unit(
    action: &SewActionRef,
    player: i32,
    placement: crate::gamecpp::ghost_preview::PlacementOwner,
) -> u8 {
    action.with(|a| u8::from(a.place_unit(&mut Host(Some(placement), None), player))).unwrap_or(0)
}

/// `EESEAMoveUnit::PickUp(id)`.
pub fn ee_screens_sew_pick_up(
    action: &SewActionRef,
    id: u32,
    placement: crate::gamecpp::ghost_preview::PlacementOwner,
) {
    action.with(|a| {
        action.retain_placement(&placement);
        a.pick_up(&mut Host(Some(placement), None), id);
    });
}

/// `EESEAMoveUnit::PutDown`.
pub fn ee_screens_sew_put_down(action: &SewActionRef, placement: crate::gamecpp::ghost_preview::PlacementOwner) {
    action.with(|a| {
        action.retain_placement(&placement);
        a.put_down(&mut Host(action.placement(), None));
    });
}

/// `EESEAMoveUnit::Cancel`.
pub fn ee_screens_sew_cancel(action: &SewActionRef) {
    action.with(|a| a.cancel(&mut Host(action.placement(), None)));
}

/// The move's `mIsMoving`: 1 while a unit is picked up.
pub fn ee_screens_sew_moving(action: &SewActionRef) -> u8 {
    u8::from(action.with_ref(|a| a.moving()).unwrap_or(false))
}

/// A unit queued for the placement without a ghost (the original's `mUnits.push_back`: no transport, not posted);
/// `t` is the unit's row-major transformation.
pub fn ee_screens_sew_place_push(
    action: &SewActionRef,
    player: i32,
    unit_type: i32,
    t: &[[f32; 4]; 4],
    animation: i32,
) {
    let transformation = GeTransformation { m: *t };
    let entry =
        crate::screens::editor_place::SepPlaced { container: -1, t: transformation, player, unit_type, animation };
    action.with(|a| a.place_push(entry));
}

// ---- the editor form's events whole in Rust (`editor_events.rs`; `EESEERust`; the host `ee_screenscpp_see` in
// `EEUIFSETRBPaintType.cpp`)

pub(crate) fn quick_file(owner: usize, save: bool) {
    let event = if save { SeeKind::QuickSave { owner } } else { SeeKind::QuickLoad { owner } };
    event.process(&mut Host::default(), 0);
}

pub(crate) fn post_viewport(mut rect: [f32; 4], show: bool) {
    SeeHost::op(
        &mut Host::default(),
        crate::screens::editor_events::EE_SCREENS_SEE_OP_POST_VIEWPORT,
        [0; 3],
        &mut [i32::from(show), 0, 0, 0],
        &mut rect,
    );
}

impl SeeHost for Host<'_> {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        use crate::screens::editor_tabsx as tabsx;
        if let Some(r) = tabsx::see(&mut crate::screens::editor_sefmx::cpp, &mut tabsx::seex, op, p, i, f) {
            return r;
        }
        use crate::screens::editor_events as ev;
        let statement = match op {
            ev::EE_SCREENS_SEE_OP_HAS_EDITOR => ev::EE_SCREENS_SEEX_HAS_EDITOR,
            _ => return 0,
        };
        tabsx::seex(statement, p, i, f)
    }
}

pub use crate::screens::editor_events::SeeEventRef;

/// Resolve a scenario event without borrowing the queue's storage.
pub fn see_from_ui_event(handle: usize) -> Option<SeeEventRef> {
    crate::screens::game_event::lookup(handle)?.handler::<crate::screens::cpp_events::ScenarioEvent>()?.0.clone()
}

/// The event of `kind` (`EE_SCREENS_SEE_*`; `object` the quick save/load action); `None` for an unknown kind.
pub fn ee_screens_see_new(kind: u32, object: *mut c_void) -> Option<SeeEventRef> {
    SeeKind::new(&mut Host::default(), kind, object as usize).map(|e| Arc::new(Mutex::new(Some(e))))
}

/// `ProcessEvent`: the event’s control `entity`.
pub fn ee_screens_see_process(event: &SeeEventRef, entity: usize) -> i32 {
    let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return 0;
    };
    if e == SeeKind::SaveTriggersOnly {
        return crate::screens::editor_form_ffi::save_triggers();
    }
    e.process(&mut Host::default(), entity)
}

/// The viewport change's rectangle (four floats: left, top, right, bottom) and whether the UI is hidden.
pub fn ee_screens_see_viewport(event: &SeeEventRef, rect: [f32; 4], hidden: bool) {
    if let Some(e) = event.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        e.set_viewport(rect, hidden);
    }
}

/// The `EESEERust`'s destructor.
pub fn ee_screens_see_free(event: &SeeEventRef) {
    // Freeing the action can reenter the editor. Unlock before the callback.
    let removed = event.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(e) = removed {
        e.free(&mut Host::default());
    }
}
