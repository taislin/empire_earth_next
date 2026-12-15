//! Shared hosts for the condition and effect pages. Reentrant calls borrow
//! each page through its parent trigger tab.
use super::editor_form::SharedEditorModel;
use crate::screens::editor_players::SeplHost;
use crate::screens::editor_subscreens::{ConditionScreen, EffectScreen};

use ee_sim::world::graphic_effects::GraphicEffects;
use std::sync::Arc;

// Retain the effect table of the editor that built the page across reentrant callbacks.
struct DetailHost<'a> {
    condition: bool,
    owner: &'static crate::sim_world::WorldCell,
    graphics: &'a GraphicEffects,
}
impl SeplHost for DetailHost<'_> {
    fn technologies(&mut self, kept: &[i32]) -> Vec<(i32, Vec<u8>)> {
        let classes = self.owner.inspect(std::panic::Location::caller(), |world| {
            ee_sim::units::uc_rest::ScenarioUnitCatalog::snapshot(world.unit_classes())
        });
        super::editor_sorted::technologies(kept, self.condition, &classes)
    }

    fn scenario_graphics(&mut self) -> Vec<(u32, u32)> {
        self.graphics.scenario_choices()
    }
    fn scenario_unit_types(&mut self) -> Vec<ee_sim::units::uc_rest::ScenarioUnitType> {
        self.owner.inspect(std::panic::Location::caller(), |world| {
            ee_sim::units::uc_rest::ScenarioUnitCatalog::snapshot(world.unit_classes()).favorites()
        })
    }

    fn target_names(&mut self, kind: ee_sim::scenario::lists::NameList) -> Vec<Vec<u8>> {
        super::editor_trigx_ffi::scenario_names(kind)
    }

    fn op(&mut self, op: u32, args: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        self.trigger(op, &mut crate::screens::editor_trigx::Statement { args, ..Default::default() }, i, f)
    }

    fn trigger(
        &mut self,
        op: u32,
        call: &mut crate::screens::editor_trigx::Statement<'_>,
        i: &mut [i32; 4],
        f: &mut [f32; 4],
    ) -> i32 {
        if let Some(r) = crate::screens::editor_direct::seet(self.condition, op, call, i) {
            return r;
        }
        if let Some(r) = crate::screens::editor_trigx_ffi::seet(self.condition, op, call, i, f) {
            return r;
        }
        crate::screens::editor_hosts::seet(op, call)
    }
}
pub(super) struct ConditionPage(ConditionScreen, Arc<GraphicEffects>, &'static crate::sim_world::WorldCell);
impl ConditionPage {
    pub(super) fn new(
        index: &mut u32,
        model: SharedEditorModel,
        owner: &'static crate::sim_world::WorldCell,
        graphics: Arc<GraphicEffects>,
    ) -> Self {
        Self(ConditionScreen::new(index, model), graphics, owner)
    }
    pub(super) fn call(&self, what: u32, selection: i32) {
        self.0.call(&mut DetailHost { condition: true, graphics: &self.1, owner: self.2 }, what, selection);
    }
}
pub(super) struct EffectPage(EffectScreen, Arc<GraphicEffects>, &'static crate::sim_world::WorldCell);
impl EffectPage {
    pub(super) fn new(
        index: &mut u32,
        model: SharedEditorModel,
        owner: &'static crate::sim_world::WorldCell,
        graphics: Arc<GraphicEffects>,
    ) -> Self {
        Self(
            EffectScreen::new(&mut DetailHost { condition: false, graphics: &graphics, owner }, index, model),
            graphics,
            owner,
        )
    }
    pub(super) fn call(&self, what: u32, selection: i32) {
        self.0.call(&mut DetailHost { condition: false, graphics: &self.1, owner: self.2 }, what, selection);
    }
}
