//! The start and end dropdowns share an absolute epoch range. Only the end dropdown uses relative indices.

use ee_sim::tech::tech_ids;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EpochRange {
    pub start: u32,
    pub end: u32,
    // When a list is rebuilt with its first line current, that line has no list highlight yet.
    end_highlight: bool,
    pub shown: bool,
}

fn count() -> u32 {
    tech_ids::epoch_count().max(0) as u32
}

impl EpochRange {
    pub(super) fn load(&mut self, start: u32, end: u32) {
        let last = count().saturating_sub(1);
        self.start = start.min(last);
        self.end = end.clamp(self.start, last);
        self.end_highlight = self.end != self.start;
    }

    pub(super) fn copy_shown(&mut self, source: Self) {
        if self.shown {
            // Set All picks the source end in the old list before the start change rebuilds it.
            // An end before that list's first epoch is out of range and leaves the old end intact.
            let end = if source.end >= self.start { source.end } else { self.end };
            self.load(source.start, end);
        }
    }

    pub(crate) fn set_start(&mut self, index: u32) {
        if index < count() {
            self.load(index, self.end);
        }
    }

    pub(crate) fn set_end(&mut self, index: u32) {
        if index < self.end_count() {
            self.end_highlight |= index != 0;
            self.end = self.start + index;
        }
    }

    pub(crate) fn end_count(self) -> u32 {
        count().saturating_sub(self.start)
    }

    pub(crate) fn end_index(self) -> u32 {
        self.end - self.start
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EpochField {
    pub row: usize,
    pub start: bool,
}

impl EpochField {
    pub(crate) fn by_id(id: u32) -> Option<Self> {
        if matches!(id, 405 | 406) {
            return Some(Self { row: 0, start: id == 406 });
        }
        let offset = id.checked_sub(424)?;
        (offset < 16 * 24 && offset % 24 <= 1)
            .then_some(Self { row: 1 + (offset / 24) as usize, start: offset % 24 == 1 })
    }

    pub(crate) fn select(self, rows: &mut [EpochRange; 17], index: u32) {
        let row = &mut rows[self.row];
        if self.start {
            row.set_start(index);
        } else {
            row.set_end(index);
        }
    }

    pub(crate) fn origin(self) -> (usize, usize) {
        (if self.start { 440 } else { 620 }, if self.row == 0 { 74 } else { 130 + 26 * (self.row - 1) })
    }

    pub(crate) fn lines(self, row: EpochRange, mut text: impl FnMut(u32) -> String) -> Vec<String> {
        let first = if self.start { 0 } else { row.start };
        (first..count()).map(|epoch| text(tech_ids::ee_tech_epoch_title_id(epoch as i32) as u32)).collect()
    }

    pub(crate) fn index(self, row: EpochRange) -> u32 {
        if self.start {
            row.start
        } else {
            row.end_index()
        }
    }

    pub(crate) fn highlight(self, row: EpochRange) -> Option<u32> {
        (self.start || row.end_highlight).then(|| self.index(row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_resolve_both_directions_and_hide_neighbour_controls() {
        assert_eq!(EpochField::by_id(405), Some(EpochField { row: 0, start: false }));
        assert_eq!(EpochField::by_id(406), Some(EpochField { row: 0, start: true }));
        for i in 0..16 {
            let id = 424 + i * 24;
            let end = EpochField::by_id(id).unwrap();
            let start = EpochField::by_id(id + 1).unwrap();
            assert_eq!(end.row, i as usize + 1);
            assert_eq!(start.row, end.row);
            assert!(start.start && !end.start);
            assert_eq!(EpochField::by_id(id - 1), None);
            assert_eq!(EpochField::by_id(id + 2), None);
        }
        assert_eq!(EpochField::by_id(424 + 16 * 24), None);
    }

    #[test]
    fn start_refills_end_preserving_the_absolute_epoch_and_the_first_line_label() {
        let mut rows = [EpochRange::default(); 17];
        let start = EpochField::by_id(425).unwrap();
        let end = EpochField::by_id(424).unwrap();
        end.select(&mut rows, 8);
        start.select(&mut rows, 5);
        assert_eq!(end.highlight(rows[1]), Some(3));
        assert_eq!(end.lines(rows[1], |n| n.to_string()).len(), count() as usize - 5);
        start.select(&mut rows, 9);
        assert_eq!(end.index(rows[1]), 0);
        assert_eq!(end.highlight(rows[1]), None);
        end.select(&mut rows, 1);
        end.select(&mut rows, 0);
        assert_eq!(end.highlight(rows[1]), Some(0));
        start.select(&mut rows, count());
        assert_eq!(rows[1].start, 9);
    }

    #[test]
    fn new_start_refills_only_the_end_list_and_invalid_picks_do_nothing() {
        let mut rows = [EpochRange::default(); 17];
        let start = EpochField::by_id(406).unwrap();
        let end = EpochField::by_id(405).unwrap();
        end.select(&mut rows, 14);
        start.select(&mut rows, 5);
        assert_eq!(rows[0].end_index(), 9);
        let lines = |field: EpochField| field.lines(rows[0], |id| id.to_string());
        assert_eq!(lines(end), lines(start)[5..]);
        let old = rows[0];
        end.select(&mut rows, u32::MAX);
        start.select(&mut rows, u32::MAX);
        assert_eq!(rows[0], old);
    }

    #[test]
    fn set_all_honours_the_old_end_lists_bounds() {
        let mut range = EpochRange { shown: true, ..Default::default() };
        range.load(10, 13);
        let mut source = EpochRange::default();
        source.load(1, 5);
        range.copy_shown(source);
        assert_eq!((range.start, range.end), (1, 13));
        range.copy_shown(source);
        assert_eq!((range.start, range.end), (1, 5));
    }
}
