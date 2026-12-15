//! Session-owned graphic effect rows. Active indices are replaced together,
//! but running effects and units may retain detached records until release.
use crate::geom::graphic_store::GraphicLibrary;
use ee_data::tables::EeDataGraphicEffectFields;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, RwLock};

pub const KINDS: usize = 0x48;

/// Database effect kinds can include modded values outside the stock enum.
/// Only the first 72 kinds have a corresponding graphic media list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphicKind(pub i32);

impl GraphicKind {
    fn media_index(self) -> Option<usize> {
        usize::try_from(self.0).ok().filter(|&i| i < KINDS)
    }
}

/// The three follow-on effects are table indices until all rows exist.
pub struct EffectRow {
    pub fields: EeDataGraphicEffectFields,
    pub object: usize,
    pub linked: [u32; 3],
}

pub struct GraphicEffectRecord {
    pub fields: EeDataGraphicEffectFields,
    pub object: usize,
    pub linked: [usize; 3],
    references: u32,
    loads: std::sync::atomic::AtomicI32,
}

impl GraphicEffectRecord {
    fn from_row(row: &EffectRow) -> Box<Self> {
        Box::new(Self {
            fields: row.fields,
            object: row.object,
            linked: [0; 3],
            references: 1,
            loads: Default::default(),
        })
    }
}

#[derive(Default)]
struct Rows {
    indices: Vec<usize>,
    records: BTreeMap<usize, Box<GraphicEffectRecord>>,
}

#[derive(Default)]
pub struct GraphicEffects {
    detail: AtomicU32,
    capture_depth: AtomicU32,
    rows: RwLock<Rows>,
    by_kind: RwLock<Vec<Vec<usize>>>,
    ids: Mutex<BTreeSet<u32>>,
}

impl std::fmt::Debug for GraphicEffects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphicEffects").finish_non_exhaustive()
    }
}

impl GraphicEffects {
    /// Applies to existing effects as well as rows loaded after the change.
    pub fn set_detail(&self, level: u32) {
        self.detail.store(level, Ordering::Relaxed);
    }

    pub fn detail(&self) -> u32 {
        if self.capture_depth.load(Ordering::Relaxed) != 0 {
            0xff
        } else {
            self.detail.load(Ordering::Relaxed)
        }
    }

    /// Exercise every detail level during the effects sweep. Leave the actual
    /// preference untouched, including changes published while the sweep runs.
    pub fn with_capture_detail(&self, run: impl FnOnce()) {
        struct Restore<'a>(&'a AtomicU32);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::Relaxed);
            }
        }
        self.capture_depth.fetch_add(1, Ordering::Relaxed);
        let _restore = Restore(&self.capture_depth);
        run();
    }

    pub fn read<T>(&self, handle: usize, f: impl FnOnce(&GraphicEffectRecord) -> T) -> Option<T> {
        self.rows.read().unwrap().records.get(&handle).map(|r| f(r))
    }
    pub fn set_kind(&self, handle: usize, kind: GraphicKind) {
        if let Some(record) = self.rows.write().unwrap().records.get_mut(&handle) {
            record.fields.mKind = kind.0;
        }
    }
    pub fn retain(&self, handle: usize) {
        if let Some(record) = self.rows.write().unwrap().records.get_mut(&handle) {
            record.references += 1;
        }
    }
    pub fn release(&self, handle: usize) {
        let mut rows = self.rows.write().unwrap();
        if let Some(record) = rows.records.get_mut(&handle) {
            record.references -= 1;
            if record.references == 0 {
                rows.records.remove(&handle);
            }
        }
    }

    #[cfg(any(test, feature = "test-world"))]
    pub fn fixture(&self, fields: EeDataGraphicEffectFields, object: usize) -> usize {
        let mut owner = GraphicEffectRecord::from_row(&EffectRow { fields, object, linked: [0; 3] });
        let handle = std::ptr::from_mut(owner.as_mut()) as usize;
        self.rows.write().unwrap().records.insert(handle, owner);
        handle
    }

    pub fn replace(&self, rows: Vec<Option<EffectRow>>) {
        let mut records: Vec<_> = rows.iter().map(|row| row.as_ref().map(GraphicEffectRecord::from_row)).collect();
        let indices: Vec<_> = records
            .iter_mut()
            .map(|record| record.as_deref_mut().map_or(0, |r| std::ptr::from_mut(r) as usize))
            .collect();
        let old = {
            let mut table = self.rows.write().unwrap();
            for ((&handle, record), row) in indices.iter().zip(records).zip(rows) {
                if let (Some(mut record), Some(row)) = (record, row) {
                    record.linked = row.linked.map(|index| indices.get(index as usize).copied().unwrap_or(0));
                    table.records.insert(handle, record);
                }
            }
            std::mem::replace(&mut table.indices, indices)
        };
        for handle in old.into_iter().filter(|&handle| handle != 0) {
            self.release(handle);
        }
    }

    pub fn get(&self, index: u32) -> usize {
        self.rows.read().unwrap().indices.get(index as usize).copied().unwrap_or_default()
    }
    /// Scenario editor selection rows follow database order and exclude
    /// gaps, hidden entries and rows retained from a previous table.
    pub fn scenario_choices(&self) -> Vec<(u32, u32)> {
        let table = self.rows.read().unwrap();
        table
            .indices
            .iter()
            .filter_map(|handle| {
                let f = &table.records.get(handle)?.fields;
                f.mIsScenarioListed.then_some((f.mID, f.mNameStringId as u32))
            })
            .collect()
    }
    pub fn fields(&self, index: u32) -> Option<EeDataGraphicEffectFields> {
        let table = self.rows.read().unwrap();
        table.records.get(table.indices.get(index as usize)?).map(|r| r.fields)
    }
    pub fn active_fields(&self, handle: u64) -> Option<EeDataGraphicEffectFields> {
        let table = self.rows.read().unwrap();
        let handle = handle as usize;
        if !table.indices.contains(&handle) {
            return None;
        }
        table.records.get(&handle).map(|r| r.fields)
    }
    pub fn count(&self) -> u32 {
        self.rows.read().unwrap().indices.len() as u32
    }
    pub fn index_of(&self, handle: usize) -> u32 {
        let table = self.rows.read().unwrap();
        table.indices.iter().position(|&h| h == handle).unwrap_or(table.indices.len()) as u32
    }
    pub fn file_media(&self, media: &[(usize, Option<u32>)]) {
        let mut by_kind = self.by_kind.write().unwrap();
        by_kind.resize(KINDS, Vec::new());
        for &(handle, kind) in media {
            if let Some(list) = kind.and_then(|k| by_kind.get_mut(k as usize)) {
                list.push(handle);
            }
        }
    }
    pub fn kind_list(&self, kind: GraphicKind) -> Vec<usize> {
        let Some(index) = kind.media_index() else { return Vec::new() };
        self.by_kind.read().unwrap().get(index).cloned().unwrap_or_default()
    }
    /// An explicit graphic takes precedence. Otherwise draw once even if
    /// the kind has no media. Release the table locks before the draw,
    /// which can invoke a trace observer.
    pub fn media(&self, effect: usize, random: &ee_base::random::RandomStream) -> usize {
        let (object, kind) = self.read(effect, |row| (row.object, row.fields.mKind)).unwrap_or_default();
        if object != 0 {
            return object;
        }
        let list = self.kind_list(GraphicKind(kind));
        let pick = random.generate_int(0, (list.len() as i32).wrapping_sub(1));
        list.get(pick as usize).copied().unwrap_or(0)
    }

    pub fn ids(&self) -> Vec<u32> {
        self.ids.lock().unwrap().iter().copied().collect()
    }

    /// Visit this row and then its three links in order. Neither the table
    /// nor the object registry is locked while media is loaded or released.
    pub fn load(&self, graphics: &GraphicLibrary, handle: usize, loading: bool, on_demand: bool) {
        self.visit(handle, loading, &mut |object, id| {
            if let Some(row) = graphics.lookup(object) {
                if on_demand && row.usage.count() == 0 {
                    if let Some(id) = id {
                        self.ids.lock().unwrap().insert(id);
                    }
                }
                row.load_media(loading);
            }
        });
    }

    fn visit(&self, handle: usize, loading: bool, apply: &mut impl FnMut(usize, Option<u32>)) {
        let Some((object, kind, id, linked)) = self.read(handle, |record| {
            record.loads.fetch_add(if loading { 1 } else { -1 }, std::sync::atomic::Ordering::Relaxed);
            (record.object, record.fields.mKind, record.fields.mID, record.linked)
        }) else {
            return;
        };
        if object != 0 {
            apply(object, Some(id));
        } else {
            for object in self.kind_list(GraphicKind(kind)) {
                apply(object, None);
            }
        }
        for next in linked.into_iter().filter(|&next| next != 0) {
            self.visit(next, loading, apply);
        }
    }
}

#[test]
fn capture_restores_the_latest_detail_for_its_own_catalog() {
    let left = GraphicEffects::default();
    let right = GraphicEffects::default();
    assert_eq!(left.detail(), 0);
    left.set_detail(2);
    right.set_detail(1);
    left.with_capture_detail(|| {
        assert_eq!(left.detail(), 0xff);
        assert_eq!(right.detail(), 1);
    });
    assert_eq!(left.detail(), 2);
    left.with_capture_detail(|| {
        left.set_detail(0);
        assert_eq!(left.detail(), 0xff);
    });
    assert_eq!(left.detail(), 0);
    assert_eq!(right.detail(), 1);
}

#[test]
fn explicit_media_skips_the_draw_and_random_kinds_always_advance() {
    let table = GraphicEffects::default();
    let random = ee_base::random::RandomStream::default();
    let mut expected = ee_base::random::EeURandom::default();
    let direct = table.fixture(Default::default(), 31);
    let fallback = table.fixture(EeDataGraphicEffectFields { mKind: 4, ..Default::default() }, 0);
    assert_eq!(table.media(direct, &random), 31);
    assert_eq!(random.seed(), expected.seed);
    assert_eq!(table.media(fallback, &random), 0);
    assert_eq!(random.seed(), expected.next_in_series());
    table.file_media(&[(32, Some(5)), (33, Some(4))]);
    assert_eq!(table.media(fallback, &random), 33);
    assert_eq!(random.seed(), expected.next_in_series());
}
