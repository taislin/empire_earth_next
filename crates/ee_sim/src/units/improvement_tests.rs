//! The improvement record's bodies over a mock `ChangeLevel` and file.

use super::*;
use std::collections::VecDeque;

/// ChangeLevel raises the level and the points (one point a level); the file is a list of words.
struct Mock {
    levels: [i32; 16],
    total: i32,
    calls: Vec<(u32, i64)>,
    file: VecDeque<i32>,
    written: Vec<i32>,
    fail_at: Option<usize>,
    reads: usize,
    name: i32,
}

impl Mock {
    fn new() -> Mock {
        Mock {
            levels: [1; 16],
            total: 0,
            calls: Vec::new(),
            file: VecDeque::new(),
            written: Vec::new(),
            fail_at: None,
            reads: 0,
            name: 0,
        }
    }
}

impl LevelHost for Mock {
    fn levels(&self) -> &[i32; LEVELS] {
        &self.levels
    }
    fn levels_mut(&mut self) -> &mut [i32; LEVELS] {
        &mut self.levels
    }
    fn total(&self) -> i32 {
        self.total
    }
    fn set_total(&mut self, v: i32) {
        self.total = v;
    }
    fn change_level(&mut self, index: u32, delta: i64) {
        self.calls.push((index, delta));
        self.levels[index as usize] += delta as i32;
        self.total += delta as i32;
    }
}
impl ImprovementHost for Mock {
    fn read_levels(&mut self, out: &mut [i32; LEVELS]) -> i32 {
        self.reads += 1;
        if self.fail_at == Some(self.reads) {
            return 7;
        }
        for slot in out.iter_mut() {
            *slot = self.file.pop_front().unwrap_or(0);
        }
        0
    }
    fn write_levels(&mut self, levels: &[i32; LEVELS]) -> i32 {
        self.written.extend_from_slice(levels);
        0
    }
    fn read_long(&mut self, value: &mut i32) -> i32 {
        *value = self.file.pop_front().unwrap_or(0);
        0
    }
    fn write_long(&mut self, value: i32) -> i32 {
        self.written.push(value);
        0
    }
    fn name_load(&mut self) -> i32 {
        self.name
    }
    fn name_save(&mut self) -> i32 {
        self.name
    }
}

#[test]
fn reapply_recounts_the_points_from_the_raised_levels() {
    let mut m = Mock::new();
    m.levels[3] = 4;
    m.levels[11] = 2;
    m.total = 99;
    reapply(&mut m);
    assert_eq!(m.calls, vec![(3, 3), (11, 1)]);
    assert_eq!((m.levels[3], m.levels[11], m.total), (4, 2, 4));
}

#[test]
fn copy_levels_raises_the_target_one_level_at_a_time() {
    let mut source = Mock::new();
    source.levels[2] = 3;
    let mut target = Mock::new();
    copy_levels_to(&mut target, &source.levels);
    assert_eq!(target.calls, vec![(2, 1), (2, 1)]);
    assert_eq!(target.levels[2], 3);
}

#[test]
fn a_save_round_trips_the_levels_and_points() {
    let mut m = Mock::new();
    m.levels[5] = 3;
    m.total = 2;
    assert_eq!(upgrade_save(&mut m), 0);
    assert_eq!(m.written.len(), 17);
    let mut n = Mock::new();
    n.file = m.written.iter().copied().collect();
    reset(&mut n.levels, &mut n.total);
    // the current version: the levels and the points (read and cleared), then each raised level applied again
    assert_eq!(upgrade_load(&mut n, 0, 0x110), 0);
    assert_eq!(n.calls, vec![(5, 2)]);
    assert_eq!((n.levels[5], n.total), (3, 2));
}

#[test]
fn old_saves_read_the_old_words_and_drop_leadership() {
    let mut m = Mock::new();
    let mut words: Vec<i32> = vec![1; 16];
    words[LEADERSHIP] = 5;
    words[1] = 2;
    m.file = words.iter().copied().chain(std::iter::repeat_n(9, 16)).collect();
    // 0x17 < minor <= 0x6a: the levels, then the 16 old words (that read's status); leadership back to 1
    assert_eq!(load(&mut m, 0, 0x50), 0);
    assert_eq!(m.calls, vec![(1, 1)]);
    assert_eq!(m.levels[LEADERSHIP], 1);
    assert!(m.file.is_empty());
    // up to 0xa0: the levels only, no points read
    let mut m = Mock::new();
    m.file = words.iter().copied().collect();
    m.file.push_back(42);
    assert_eq!(load(&mut m, 0, 0x90), 0);
    assert_eq!(m.file, vec![42]);
    // a failed levels read skips the points and still applies what is there
    let mut m = Mock::new();
    m.fail_at = Some(1);
    m.levels[4] = 3;
    assert_eq!(load(&mut m, 0, 0x110), 7);
    assert_eq!(m.calls, vec![(4, 2)]);
    // a failed name read stops the upgrade's load
    let mut m = Mock::new();
    m.name = 3;
    assert_eq!(upgrade_load(&mut m, 0, 0x110), 3);
    assert_eq!(m.reads, 0);
}
