//! Civilization entries retain the exact file bytes used by the simulation. Their
//! localized labels are for display only. A single catalog is shared by all rows.
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub(crate) entries: Arc<[(String, Vec<u8>)]>,
    pub(crate) unknown: Arc<str>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Civilization {
    pub shown: bool,
    pub highlight: Option<u32>,
    catalog: Catalog,
    missing: bool,
}

impl Civilization {
    pub(crate) fn row(id: u32) -> Option<usize> {
        if id == 407 {
            return Some(0);
        }
        let offset = id.checked_sub(426)?;
        (offset < 16 * 24 && offset.is_multiple_of(24)).then_some(1 + (offset / 24) as usize)
    }

    pub(crate) fn load(&mut self, catalog: Catalog, file: &[u8]) {
        self.catalog = catalog;
        self.highlight =
            self.catalog.entries.iter().position(|(_, name)| name == file).filter(|&k| k != 0).map(|k| k as u32);
        self.missing = !file.is_empty() && self.highlight.is_none();
    }

    pub(crate) fn select(&mut self, index: u32) {
        if (index as usize) < self.catalog.entries.len() && (self.missing || index != self.highlight.unwrap_or(0)) {
            self.missing = false;
            self.highlight = Some(index);
        }
    }

    pub(crate) fn to_save(&self) -> Option<&[u8]> {
        if self.missing {
            return None;
        }
        self.catalog.entries.get(self.highlight.unwrap_or(0) as usize).map(|(_, file)| file.as_slice())
    }

    pub(crate) fn index(&self) -> usize {
        if self.missing {
            self.catalog.entries.len()
        } else {
            self.highlight.unwrap_or(0) as usize
        }
    }

    pub(crate) fn label(&self) -> &str {
        if self.missing {
            &self.catalog.unknown
        } else {
            self.catalog.entries.get(self.index()).map_or("", |(s, _)| s.as_str())
        }
    }

    pub(crate) fn names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.catalog.entries.iter().map(|(s, _)| s.as_str())
    }

    pub(crate) fn labels(&self) -> Vec<String> {
        let mut labels: Vec<_> = self.names().map(String::from).collect();
        if self.missing {
            labels.push(self.catalog.unknown.to_string());
        }
        labels
    }
}
