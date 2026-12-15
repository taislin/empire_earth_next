//! Renderer view of the session's retained graphic effect records.
use ee_data::tables::EeDataGraphicEffectFields;
use ee_sim::world::game_hooks::test_shared;
use ee_sim::world::graphic_effects::GraphicKind;

pub(crate) struct TestEffect(pub usize, std::sync::Arc<ee_sim::world::graphic_effects::GraphicEffects>);
impl TestEffect {
    pub(crate) fn new(
        table: &std::sync::Arc<ee_sim::world::graphic_effects::GraphicEffects>,
        fields: EeDataGraphicEffectFields,
        object: usize,
    ) -> Self {
        Self(table.fixture(fields, object), table.clone())
    }
}
impl Drop for TestEffect {
    fn drop(&mut self) {
        self.1.release(self.0);
    }
}

#[path = "geffect_table_tests.rs"]
mod tests;
