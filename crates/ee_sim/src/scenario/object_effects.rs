//! Scenario effects select an object by list index. Evaluating an object may
//! run additional effects, so only its generational ID crosses that boundary.

use super::lists::ScenarioElementKind;
use crate::ids::ScenarioElementId;

pub trait ObjectEffects {
    fn evaluate_object(&mut self, index: u32) -> Option<bool>;
    fn pick_object_class(&mut self, index: u32) -> Option<u32>;
}

pub(super) fn evaluate_indexed(
    index: u32,
    element: impl FnOnce(ScenarioElementKind, usize) -> Option<ScenarioElementId>,
    evaluate: impl FnOnce(ScenarioElementId) -> bool,
) -> Option<bool> {
    element(ScenarioElementKind::Objects, index as usize).map(evaluate)
}

#[cfg(not(test))]
pub(super) fn evaluate<G: super::entry::ScenarioGame>(
    scene: super::world_views::ScenarioContext<'_>,
    id: crate::ids::ScenarioElementId,
) -> bool {
    super::entry::ee_scenario_en_object_evaluate::<G>(scene, super::entry::elem_ptr(id), false)
}

#[cfg(not(test))]
impl<G: super::entry::ScenarioGame> ObjectEffects for super::host::EeScenarioHost<'_, G> {
    fn evaluate_object(&mut self, index: u32) -> Option<bool> {
        let scene = self.scene;
        evaluate_indexed(
            index,
            |kind, idx| super::entry::current_element(scene, kind, idx),
            |id| evaluate::<G>(scene, id),
        )
    }

    fn pick_object_class(&mut self, index: u32) -> Option<u32> {
        let id = super::entry::current_element(self.scene, ScenarioElementKind::Objects, index as usize)
            .expect("live object");
        u32::try_from(super::entry::ee_scenario_en_object_pick_unit_type::<G>(self.scene, super::entry::elem_ptr(id)))
            .ok()
    }
}

#[cfg(test)]
use super::effect_trace::Trace;
#[cfg(test)]
impl<T: super::host::Host> ObjectEffects for T {
    fn evaluate_object(&mut self, index: u32) -> Option<bool> {
        match self.record(Trace::ObjectEvaluate, &[i64::from(index)]) {
            -1 => None,
            value => Some(value == 1),
        }
    }

    fn pick_object_class(&mut self, index: u32) -> Option<u32> {
        self.record(Trace::ObjectPick, &[i64::from(index)]).try_into().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_object_skips_evaluation_and_keeps_unsigned_indices() {
        let id = ScenarioElementId::from_parts(3, 0x8000000A);
        let lookup = |kind: ScenarioElementKind, index: usize| {
            assert_eq!(kind, ScenarioElementKind::Objects);
            [id].get(index).copied()
        };
        assert_eq!(evaluate_indexed(u32::MAX, lookup, |_| unreachable!()), None);
        assert_eq!(
            evaluate_indexed(0, lookup, |object| {
                assert_eq!(object, id);
                false
            }),
            Some(false)
        );
    }
}
