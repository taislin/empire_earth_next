//! The unit palette's sorted class IDs and captions. Ties retain the database order.

use super::UnitSort;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnitClasses {
    pub ids: Arc<[i32]>,
    pub labels: Arc<[String]>,
    pub selected: Option<usize>,
    pub top: usize,
}

/// Cargo from every selected carrier in stable display order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cargo {
    pub ids: Arc<[u32]>,
    pub labels: Arc<[String]>,
    pub selected: Option<usize>,
    pub shown: bool,
    pub top: usize,
}

impl Cargo {
    pub const SHOWN: usize = (98 - 6) / 17;
    pub fn refill(&mut self, mut entries: Vec<(u32, Vec<u8>)>) {
        entries.sort_by(|a, b| a.1.cmp(&b.1));
        self.ids = entries.iter().map(|e| e.0).collect();
        self.labels = entries.into_iter().map(|e| String::from_utf8_lossy(&e.1).into_owned()).collect();
        let line = self.selected.take().unwrap_or(0);
        self.top = 0;
        if let Some(last) = self.ids.len().checked_sub(1) {
            self.select(line.min(last));
        }
    }
    pub fn select(&mut self, line: usize) {
        if line < self.ids.len() {
            self.selected = Some(line);
            self.top = self.top.clamp((line + 1).saturating_sub(Self::SHOWN), line);
        }
    }
    pub fn selected_id(&self) -> Option<u32> {
        self.ids.get(self.selected?).copied()
    }
}

#[derive(Default)]
pub struct ClassRow {
    pub id: i32,
    pub name: Vec<u8>,
    pub rank: i32,
}

impl UnitClasses {
    // List rows use the font height plus one design pixel.
    pub const SHOWN: usize = (480 - 6) / 12;
    pub fn new(mut rows: Vec<ClassRow>, sort: UnitSort) -> Self {
        rows.sort_by(|a, b| a.rank.cmp(&b.rank).then_with(|| a.name.cmp(&b.name)));
        let selected = (!rows.is_empty()).then_some(0);
        let ids = rows.iter().map(|row| row.id).collect();
        let labels = rows
            .into_iter()
            .map(|row| {
                let name = String::from_utf8_lossy(&row.name);
                match sort {
                    UnitSort::Alpha => name.into_owned(),
                    UnitSort::Epoch => format!("{}: {name}", row.rank.wrapping_add(1)),
                    UnitSort::Family => format!("{}: {name}", row.rank),
                }
            })
            .collect();
        Self { ids, labels, selected, top: 0 }
    }
    pub fn select(&mut self, line: usize) -> bool {
        if line >= self.ids.len() {
            return false;
        }
        self.selected = Some(line);
        self.top = self.top.clamp((line + 1).saturating_sub(Self::SHOWN), line);
        true
    }
}

#[test]
fn class_labels_keep_equal_names_in_database_order_and_show_one_based_epochs() {
    let row = |id, rank, name: &str| ClassRow { id, rank, name: name.as_bytes().to_vec() };
    let rows = vec![row(7, 1, "Cart"), row(4, 0, "Zebra"), row(3, 1, "Archer"), row(2, 1, "Cart")];
    let mut list = UnitClasses::new(rows, UnitSort::Epoch);
    assert_eq!(list.ids.as_ref(), [4, 3, 7, 2]);
    assert_eq!(list.labels.as_ref(), ["1: Zebra", "2: Archer", "2: Cart", "2: Cart"]);
    assert_eq!(list.selected, Some(0));
    assert!(list.select(3));
    assert!(!list.select(4));
    assert_eq!(list.selected, Some(3));
    assert_eq!(UnitClasses::new(vec![], UnitSort::Alpha).selected, None);
}
