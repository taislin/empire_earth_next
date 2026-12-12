//! AI military groups refer to objects by their scenario index. Names can repeat.
//! Keep saved IDs intact even when the corresponding object has been removed.
use std::sync::Arc;

pub(crate) const FIRST: u32 = 0x9bf;
pub(crate) const RECTS: [[f32; 4]; 2] = [[405.0, 641.0, 600.0, 731.0], [601.0, 641.0, 796.0, 731.0]];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MilitaryGroup {
    pub visible: bool,
    names: Arc<[Vec<u8>]>,
    included: Vec<bool>,
    pub added: Vec<u32>,
}

impl MilitaryGroup {
    pub fn load(&mut self, names: Vec<Vec<u8>>, added: Vec<u32>) {
        // Renumbering scenario objects can leave the saved IDs out of order.
        // Display rows in scenario order while preserving the original save data.
        self.included = vec![false; names.len()];
        for &id in &added {
            if let Some(included) = self.included.get_mut(id as usize) {
                *included = true;
            }
        }
        self.names = names.into();
        self.added = added;
    }

    fn ids(&self, side: usize) -> impl Iterator<Item = u32> + '_ {
        // Object zero is the editor's placeholder.
        self.included
            .iter()
            .enumerate()
            .skip(1)
            .filter_map(move |(id, &included)| (usize::from(included) == side).then_some(id as u32))
    }

    pub fn lines(&self, side: usize) -> Vec<String> {
        self.ids(side).map(|id| String::from_utf8_lossy(&self.names[id as usize]).into_owned()).collect()
    }

    pub fn move_line(&mut self, side: usize, line: usize) {
        if !self.visible {
            return;
        }
        let Some(id) = self.ids(side).nth(line) else {
            return;
        };
        self.included[id as usize] = side == 0;
        if side == 0 {
            let at = self.added.iter().position(|&item| id < item).unwrap_or(self.added.len());
            self.added.insert(at, id);
        } else {
            self.added.retain(|&item| item != id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_keep_scenario_order_and_validate_the_visible_line() {
        let mut group = MilitaryGroup::default();
        group.load((0..=5).map(|i| format!("Object {i}").into_bytes()).collect(), vec![2, 4]);
        group.move_line(0, 1);
        assert_eq!(group.added, [2, 4]);
        group.visible = true;
        group.move_line(0, 1);
        assert_eq!(group.added, [2, 3, 4]);
        assert_eq!(group.lines(0), ["Object 1", "Object 5"]);
        group.move_line(1, 0);
        group.move_line(2, 0);
        group.move_line(0, 9);
        assert_eq!(group.ids(0).collect::<Vec<_>>(), [1, 2, 5]);
        assert_eq!(group.lines(1), ["Object 3", "Object 4"]);
    }

    #[test]
    fn missing_entries_do_not_shift_the_clicked_object_or_erase_other_ids() {
        let mut group = MilitaryGroup::default();
        group.load(vec![vec![], b"Camp".to_vec(), b"Camp".to_vec()], vec![98, 2]);
        group.visible = true;
        assert_eq!(group.lines(1), ["Camp"]);
        group.move_line(1, 0);
        assert_eq!(group.ids(0).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(group.added, [98]);
    }

    #[test]
    fn renumbered_objects_use_scenario_order_without_rewriting_the_save() {
        let mut group = MilitaryGroup::default();
        group.load(vec![vec![], b"Scout".to_vec(), b"Cart".to_vec(), b"Guard".to_vec()], vec![3, 0, 1]);
        group.visible = true;
        assert_eq!(group.lines(1), ["Scout", "Guard"]);
        assert_eq!(group.added, [3, 0, 1]);
        group.move_line(1, 0);
        assert_eq!(group.lines(0), ["Scout", "Cart"]);
        assert_eq!(group.added, [3, 0]);
    }
}
