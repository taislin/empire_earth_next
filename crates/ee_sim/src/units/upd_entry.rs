//! `EEUnitClassUpdate` and `EEUnitClassActionChanged` (EEUnitUpdate.cpp): the update and ActionChanged sequences
//! (update.rs, actions.rs) over the C++ host table, the table and its context made here: the context is the C++
//! `EEUpdateContext` (the class, the unit, the heal and airport scratch), the table's read and act the C++
//! `ee_units_upd_read` and `ee_units_upd_act`. ActionChanged's USST notes (kind 13) bracket the sequence.

use crate::units::update::EeUnitsUpdateHost;
use crate::world::unit_fields::{EeCxxComplexUnit, EeCxxUnit, EeCxxUnitClass};

/// EEUnitUpdate.cpp's `EEUpdateContext` (units round 12: this record, rust/cbindgen.toml's rename): the class, the
/// unit, an ActionChanged's healee found (`EE_UNITS_ACT_FIND_HEALEE`) and the nearest airport found
/// (`EE_UNITS_ACT_FIND_NEAREST_AIRPORT`).
/// Update callback context (pure Rust).
#[allow(non_snake_case)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeUnitsUpdateContext {
    pub mClass: *mut EeCxxUnitClass,
    pub mUnit: *mut EeCxxComplexUnit,
    pub mHealee: *mut EeCxxUnit,
    pub mAirport: *mut EeCxxComplexUnit,
    pub sound_params: [f32; 3],
    pub waypoint_point: Option<[f32; 3]>,
}

impl EeUnitsUpdateContext {
    /// A sequence's fresh context: nothing found yet.
    pub fn new(class: u64, unit: u64) -> Self {
        Self {
            mClass: class as usize as *mut EeCxxUnitClass,
            mUnit: unit as usize as *mut EeCxxComplexUnit,
            mHealee: std::ptr::null_mut(),
            mAirport: std::ptr::null_mut(),
            sound_params: [0.0; 3],
            waypoint_point: None,
        }
    }
}

/// The unit identity copied before dispatch. Updates and notes can re-enter the World.
#[derive(Clone, Copy)]
pub struct UpdateTarget {
    pub unit: u64,
    pub id: u32,
    /// The physical model frame before the first update operation.
    pub frame: u32,
}

impl UpdateTarget {
    pub(crate) fn from_unit(unit: &crate::world::Unit) -> Self {
        Self { unit: unit.as_handle(), id: unit.rts.mUnitID, frame: unit.physical_model.frame }
    }

    #[cfg(not(test))]
    pub(crate) fn of(unit: u64) -> Self {
        crate::units::rec::with_unit(unit, Self::from_unit).expect("a live unit")
    }
}

/// The update sequences and their notes.
pub trait UpdEntry {
    fn update(&mut self, kind: i32, target: UpdateTarget, host: &EeUnitsUpdateHost<'_>);
    fn action_changed(&mut self, kind: i32, id: u32, unit: u64, host: &EeUnitsUpdateHost<'_>);
    fn note_action_begin(&mut self, id: u32);
    fn note_action_end(&mut self);
}

/// The host table over `context` (the C++ read and act).
pub fn host_of<'a>(
    context: &'a std::cell::Cell<EeUnitsUpdateContext>,
    read: fn(&EeUnitsUpdateContext, i32) -> i64,
    act: fn(&mut EeUnitsUpdateContext, i32, i64, i64) -> i64,
) -> EeUnitsUpdateHost<'a> {
    EeUnitsUpdateHost { ctx: context, read, act, class: context.get().mClass as usize as u64 }
}

/// `EEUnitClassUpdate(kind, class, unit)`
pub fn class_update<E: UpdEntry + ?Sized>(
    e: &mut E,
    kind: i32,
    class: u64,
    target: UpdateTarget,
    host: for<'a> fn(&'a std::cell::Cell<EeUnitsUpdateContext>) -> EeUnitsUpdateHost<'a>,
) {
    let unit = target.unit;
    let context = std::cell::Cell::new(EeUnitsUpdateContext::new(class, unit));
    let h = host(&context);
    e.update(kind, target, &h);
}

/// `EEUnitClassActionChanged(kind, class, unit)`: its USST notes around the sequence.
pub fn class_action_changed<E: UpdEntry + ?Sized>(
    e: &mut E,
    kind: i32,
    class: u64,
    target: UpdateTarget,
    host: for<'a> fn(&'a std::cell::Cell<EeUnitsUpdateContext>) -> EeUnitsUpdateHost<'a>,
) {
    let UpdateTarget { unit, id, .. } = target;
    e.note_action_begin(id);
    let context = std::cell::Cell::new(EeUnitsUpdateContext::new(class, unit));
    let h = host(&context);
    e.action_changed(kind, id, unit, &h);
    e.note_action_end();
}

/// cbindgen:ignore
#[cfg(not(test))]
mod game {
    use super::*;

    fn read(ctx: &EeUnitsUpdateContext, code: i32) -> i64 {
        crate::units::uai_fwd_view::upd_read_fwd(ctx, code).unwrap_or(0)
    }
    fn act(ctx: &mut EeUnitsUpdateContext, code: i32, a: i64, b: i64) -> i64 {
        crate::units::upd_calls::upd_call(ctx, code, a, b)
            // SAFETY: the statement on the objects its body passed (unverified: census-laundering.md)
            .or_else(|| crate::units::uai_fwd_view::upd_act_fwd(ctx, code, a, b))
            .unwrap_or(0)
    }

    pub fn host<'a>(context: &'a std::cell::Cell<EeUnitsUpdateContext>) -> EeUnitsUpdateHost<'a> {
        host_of(context, read, act)
    }

    pub struct Game;

    impl UpdEntry for Game {
        fn update(&mut self, kind: i32, target: UpdateTarget, host: &EeUnitsUpdateHost<'_>) {
            crate::units::update::ee_units_update(kind, target, host);
        }
        fn action_changed(&mut self, kind: i32, id: u32, unit: u64, host: &EeUnitsUpdateHost<'_>) {
            crate::units::actions::ee_units_action_changed(kind, id, unit, host);
        }
        fn note_action_begin(&mut self, id: u32) {
            crate::units::notes::ee_units_note_action_begin(id);
        }
        fn note_action_end(&mut self) {
            crate::units::notes::ee_units_note_action_end();
        }
    }
}

/// `EEUnitClassUpdate(kind, class, unit)` (handles: the `EEUnitClass*`, the `EEComplexUnit*`).
#[cfg(not(test))]
pub fn ee_units_class_update(kind: i32, class: u64, target: UpdateTarget) {
    class_update(&mut game::Game, kind, class, target, game::host);
}

/// `EEUnitClassActionChanged(kind, class, unit)`.
#[cfg(not(test))]
pub fn ee_units_class_action_changed(kind: i32, class: u64, target: UpdateTarget) {
    class_action_changed(&mut game::Game, kind, class, target, game::host);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        log: Vec<String>,
    }

    impl UpdEntry for Mock {
        fn update(&mut self, kind: i32, target: UpdateTarget, host: &EeUnitsUpdateHost<'_>) {
            let UpdateTarget { unit, id, frame } = target;
            let c = host.ctx.get();
            self.log.push(format!("update {kind} {id} {unit} {frame} {} {:?}", host.class, c));
        }
        fn action_changed(&mut self, kind: i32, id: u32, unit: u64, host: &EeUnitsUpdateHost<'_>) {
            self.log.push(format!("action {kind} {id} {unit} {}", host.class));
        }
        fn note_action_begin(&mut self, id: u32) {
            self.log.push(format!("begin {id}"));
        }
        fn note_action_end(&mut self) {
            self.log.push("end".into());
        }
    }

    fn read(_: &EeUnitsUpdateContext, _: i32) -> i64 {
        0
    }
    fn act(_: &mut EeUnitsUpdateContext, _: i32, _: i64, _: i64) -> i64 {
        0
    }
    fn test_host<'a>(c: &'a std::cell::Cell<EeUnitsUpdateContext>) -> EeUnitsUpdateHost<'a> {
        host_of(c, read, act)
    }

    #[test]
    fn the_update_runs_over_a_fresh_context_of_the_class_and_unit() {
        let mut m = Mock::default();
        class_update(&mut m, 3, 0x10, UpdateTarget { unit: 0x20, id: 33, frame: 17 }, test_host);
        assert_eq!(m.log, [format!("update 3 33 32 17 16 {:?}", EeUnitsUpdateContext::new(0x10, 0x20))]);
    }

    #[test]
    fn action_changed_is_bracketed_by_its_notes() {
        let mut m = Mock::default();
        class_action_changed(&mut m, 4, 0x10, UpdateTarget { unit: 0x20, id: 33, frame: 17 }, test_host);
        assert_eq!(m.log, ["begin 33", "action 4 33 32 16", "end"]);
    }
}
