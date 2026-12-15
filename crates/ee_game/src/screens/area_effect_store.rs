use ee_sim::tech::area_records::AreaRecords;
use ee_sim::world::heads::{AreaEffectHead, AreaEffectTemplateHead};
#[cfg(test)]
pub(super) mod fixture {
    use super::*;
    use ee_sim::tech::area_effect::{EeAreaEffectCount, EeAreaEffectFields, EeAreaEffectTemplateFields};

    pub(crate) struct Record {
        records: std::sync::Arc<AreaRecords>,
        pub(crate) id: usize,
        template: bool,
    }

    impl Drop for Record {
        fn drop(&mut self) {
            if self.template {
                self.records.templates.release(self.id, || {});
            } else {
                self.records.effects.release(self.id, || {});
            }
        }
    }

    pub(crate) fn effect(records: &std::sync::Arc<AreaRecords>, fields: EeAreaEffectFields) -> Record {
        let id = records.effects.insert(AreaEffectHead { count: EeAreaEffectCount { mReferenceCount: 1 }, fields });
        Record { records: records.clone(), id, template: false }
    }

    pub(crate) fn template(records: &std::sync::Arc<AreaRecords>, fields: EeAreaEffectTemplateFields) -> Record {
        let id = records.templates.insert(AreaEffectTemplateHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields,
            links: Default::default(),
        });
        Record { records: records.clone(), id, template: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_sim::tech::area_effect::{EeAreaEffectFields, EeAreaEffectTemplateFields};

    #[test]
    fn affecting_template_resolves_the_live_graphic_and_kind() {
        let records = std::sync::Arc::new(AreaRecords::default());
        let template = fixture::template(&records, EeAreaEffectTemplateFields { mKind: 17, ..Default::default() });
        let effect = fixture::effect(
            &records,
            EeAreaEffectFields {
                mTemplate: ee_sim::ids::AreaTemplateHandle::from_raw(template.id),
                ..Default::default()
            },
        );
        let handle = ee_sim::ids::AreaEffectHandle::from_raw(effect.id).unwrap();
        assert_eq!(records.affecting_template(handle), (17, None));
        records
            .templates
            .update(template.id, |t| t.links.mGraphicEffect = ee_sim::ids::AreaGraphicHandle::from_raw(0x402));
        assert_eq!(records.affecting_template(handle), (17, ee_sim::ids::AreaGraphicHandle::from_raw(0x402)));
    }
}
