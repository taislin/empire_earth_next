//! Stable ownership for area effects and templates. The simulation keeps each object's
//! address in lists and save records. Only the two tables below allocate these addresses.
//! The links inside a record are typed handles, never followed by the store.

use ee_sim::world::heads::{AreaEffectHead, AreaEffectTemplateHead};
use std::collections::BTreeMap;
use std::sync::Mutex;

pub(super) static EFFECTS: Store<AreaEffectHead> = Store::new(|e| &mut e.count.mReferenceCount);
pub(super) static TEMPLATES: Store<AreaEffectTemplateHead> = Store::new(|t| &mut t.count.mReferenceCount);

/// Each allocation stays at one address until its final owner releases it.
/// No reference escapes the operation holding the table lock.
pub(super) struct Store<T> {
    objects: Mutex<BTreeMap<usize, Box<T>>>,
    count: fn(&mut T) -> &mut u32,
}

impl<T> Store<T> {
    const fn new(count: fn(&mut T) -> &mut u32) -> Self {
        Self { objects: Mutex::new(BTreeMap::new()), count }
    }

    pub(super) fn insert(&self, object: T) -> usize {
        let object = Box::new(object);
        let id = core::ptr::from_ref(&*object).expose_provenance();
        let previous = self.objects.lock().unwrap().insert(id, object);
        assert!(previous.is_none());
        id
    }

    /// Only copy values in this scope. Host calls must run after the guard drops.
    pub(super) fn read<R>(&self, id: usize, read: impl FnOnce(&T) -> R) -> R {
        let objects = self.objects.lock().unwrap();
        read(objects.get(&id).expect("live area record"))
    }

    /// Do not call a host or enter either table during an update.
    pub(super) fn update<R>(&self, id: usize, update: impl FnOnce(&mut T) -> R) -> R {
        let mut objects = self.objects.lock().unwrap();
        update(objects.get_mut(&id).expect("live area record"))
    }

    pub(super) fn retain(&self, id: usize) {
        self.update(id, |record| {
            let count = (self.count)(record);
            assert_ne!(*count, 0, "retaining a destroyed area record");
            *count = count.checked_add(1).expect("area reference overflow");
        });
    }

    pub(super) fn release(&self, id: usize, destroy: impl FnOnce()) {
        let last = self.update(id, |record| {
            let count = (self.count)(record);
            *count = count.checked_sub(1).expect("area reference underflow");
            *count == 0
        });
        if last {
            // Destructors need to read the dying record and release related records.
            // Keep it registered until they finish and hold no table lock during calls.
            destroy();
            let record = self.objects.lock().unwrap().remove(&id).expect("last area reference");
            drop(record);
        }
    }
}

#[cfg(test)]
pub(super) mod fixture {
    use super::*;
    use ee_sim::tech::area_effect::{EeAreaEffectCount, EeAreaEffectFields, EeAreaEffectTemplateFields};

    pub(crate) struct Record<T: 'static> {
        pub(crate) id: usize,
        store: &'static Store<T>,
    }

    impl<T> Drop for Record<T> {
        fn drop(&mut self) {
            self.store.release(self.id, || {});
        }
    }

    pub(crate) fn effect(fields: EeAreaEffectFields) -> Record<AreaEffectHead> {
        let id = EFFECTS.insert(AreaEffectHead { count: EeAreaEffectCount { mReferenceCount: 1 }, fields });
        Record { id, store: &EFFECTS }
    }

    pub(crate) fn template(fields: EeAreaEffectTemplateFields) -> Record<AreaEffectTemplateHead> {
        let id = TEMPLATES.insert(AreaEffectTemplateHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields,
            links: Default::default(),
        });
        Record { id, store: &TEMPLATES }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_sim::tech::area_effect::{
        EeAreaEffectCount, EeAreaEffectFields, EeAreaEffectTemplateFields, EeAreaEffectTemplateLinks,
    };

    #[test]
    fn affecting_template_resolves_the_live_graphic_and_kind() {
        let template = fixture::template(EeAreaEffectTemplateFields { mKind: 17, ..Default::default() });
        let effect = fixture::effect(EeAreaEffectFields {
            mTemplate: ee_sim::ids::AreaTemplateHandle::from_raw(template.id),
            ..Default::default()
        });
        assert_eq!(super::super::area_effect_obj::affecting_template(effect.id), (17, 0));
        TEMPLATES.update(template.id, |t| t.links.mGraphicEffect = ee_sim::ids::AreaGraphicHandle::from_raw(0x402));
        assert_eq!(super::super::area_effect_obj::affecting_template(effect.id), (17, 0x402));
    }

    #[test]
    fn last_reference_keeps_records_live_during_nested_destruction() {
        // Keep address-reuse assertions isolated from other tests' allocations.
        let templates = Store::new(|t: &mut AreaEffectTemplateHead| &mut t.count.mReferenceCount);
        let effects = Store::new(|e: &mut AreaEffectHead| &mut e.count.mReferenceCount);
        let template = templates.insert(AreaEffectTemplateHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields: EeAreaEffectTemplateFields::default(),
            links: EeAreaEffectTemplateLinks::default(),
        });
        let effect = effects.insert(AreaEffectHead {
            count: EeAreaEffectCount { mReferenceCount: 1 },
            fields: EeAreaEffectFields {
                mTemplate: ee_sim::ids::AreaTemplateHandle::from_raw(template),
                ..Default::default()
            },
        });
        effects.retain(effect);
        effects.update(effect, |e| e.fields.mLocation.x = 12.5);
        effects.release(effect, || panic!("still referenced"));
        assert_eq!(effects.read(effect, |e| e.count.mReferenceCount), 1);
        effects.release(effect, || {
            let fields = effects.read(effect, |e| e.fields);
            assert_eq!(fields.mLocation.x, 12.5);
            templates.release(fields.mTemplate.unwrap().raw(), || {
                assert_eq!(templates.read(template, |t| t.count.mReferenceCount), 0);
            });
        });
        assert!(!effects.objects.lock().unwrap().contains_key(&effect));
        assert!(!templates.objects.lock().unwrap().contains_key(&template));
    }
}
