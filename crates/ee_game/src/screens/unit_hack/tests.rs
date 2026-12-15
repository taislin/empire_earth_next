use super::*;

struct Class {
    exists: bool,
    enabled: bool,
    placeable: bool,
    category: i32,
    unit_type: i32,
    name: &'static [u8],
}

const fn class(name: &'static [u8]) -> Class {
    Class { exists: true, enabled: true, placeable: true, category: 1, unit_type: 5, name }
}

#[derive(Default)]
struct Fake {
    classes: Vec<Class>,
    log: Vec<String>,
    combo_selection: u32,
    lists: [(i32, u32); 3],
    second_player_code: Option<i32>,
    keys: [i32; 2],
    tile: bool,
    skipped: Vec<i32>,
    in_view: bool,
    buttons: [bool; 2],
    point: Option<[f32; 2]>,
    list_calls: u32,
}

impl Fake {
    fn hack(&self) -> UnitHack {
        let mut classes = ee_sim::world::UnitClassTable::new();
        for (index, row) in self.classes.iter().enumerate() {
            if !row.exists {
                continue;
            }
            let mut class = ee_sim::world::UnitClass::new();
            class.fields.mIsEnabled = row.enabled;
            class.fields.mIsPlayerPlaceable = row.placeable;
            class.fields.mCategory = row.category as u32;
            class.fields.mUnitType = row.unit_type as u32;
            class.set_name_bytes(row.name);
            classes.insert(ee_sim::ids::ClassId::new(index as u16), class);
        }
        UnitHack::new(&classes)
    }
}

impl UnitHackHost for Fake {
    fn combo_clear(&mut self) {
        self.log.push("clear".into());
    }
    fn combo_append(&mut self, line: &[u8]) {
        self.log.push(format!("append {}", String::from_utf8_lossy(line)));
    }
    fn combo_select_first(&mut self) {
        self.log.push("select 0".into());
    }
    fn combo_selection(&mut self) -> Option<u32> {
        (self.combo_selection != u32::MAX).then_some(self.combo_selection)
    }
    fn list_selection(&mut self, list: HackList, selection: &mut u32) -> i32 {
        self.list_calls += 1;
        let index = match list {
            HackList::Objects => 1,
            HackList::Players => 2,
        };
        let (code, chosen) = self.lists[index];
        *selection = chosen;
        if list == HackList::Players && self.list_calls > 1 {
            if let Some(second) = self.second_player_code {
                return second;
            }
        }
        code
    }
    fn has_tile(&mut self, point: [f32; 2]) -> bool {
        self.log.push(format!("tile {} {}", point[0], point[1]));
        self.tile
    }
    fn key(&mut self, key: HackKey) -> i32 {
        self.keys[key as usize]
    }
    fn player_skipped(&mut self, player: i32) -> bool {
        self.skipped.contains(&player)
    }
    fn local_player(&mut self) -> i32 {
        1
    }
    fn send_place(&mut self, unit_type: i32, player: i32, tile: [f32; 2]) {
        self.log.push(format!("place {unit_type} {} {} {player}", tile[0], tile[1]));
    }
    fn send_load(&mut self, class: i32) {
        self.log.push(format!("load {class}"));
    }
    fn in_view(&mut self, _: [f32; 2]) -> bool {
        self.in_view
    }
    fn left_just_pressed(&mut self) -> bool {
        self.buttons[0]
    }
    fn left_just_released(&mut self) -> bool {
        self.buttons[1]
    }
    fn point_under(&mut self, point: [f32; 2]) -> Option<[f32; 2]> {
        self.log.push(format!("point {} {}", point[0], point[1]));
        self.point
    }
}

fn world() -> Fake {
    let mut long = class(b"");
    long.name = b"Zeppelin with a name longer than the first buffer of sixty-four bytes, surely";
    Fake {
        classes: vec![
            class(b"Spearman"),
            Class { exists: false, ..class(b"none") },
            class(b"Archer"),
            Class { enabled: false, ..class(b"Disabled") },
            Class { category: 9, ..class(b"Arrow") },
            Class { category: 0x14, ..class(b"Torpedo") },
            Class { placeable: false, ..class(b"Fixed") },
            Class { unit_type: 0x104, ..class(b"Waypoint") },
            Class { unit_type: 0x168, ..class(b"Foundation") },
            class(b"Archer"),
            class(b"archer"),
            long,
            class(b"Arch"),
        ],
        tile: true,
        in_view: true,
        ..Fake::default()
    }
}

#[test]
fn the_list_is_sorted_by_bytes_and_filtered() {
    let h = world();
    let hack = h.hack();
    let names: Vec<&[u8]> = hack.names.iter().map(|n| n.as_slice()).collect();
    assert_eq!(
        names,
        [
            &b"Arch"[..],
            b"Archer",
            b"Archer",
            b"Spearman",
            b"Zeppelin with a name longer than the first buffer of sixty-four bytes, surely",
            b"archer"
        ]
    );
    // equal names keep their table order: the later goes after
    assert_eq!(hack.class_ids, [12, 2, 9, 0, 11, 10]);
    assert_eq!((hack.mode, hack.l28), (0, -1));
}

#[test]
fn the_combo_box_and_the_reload() {
    let mut h = world();
    let hack = h.hack();
    hack.fill_combo_box(&mut h);
    assert_eq!(h.log.len(), 8);
    assert_eq!(h.log[0], "clear");
    assert_eq!(h.log[1], "append Arch");
    assert_eq!(h.log[7], "select 0");
    h.log.clear();
    h.combo_selection = 3;
    hack.load_unit_data(&mut h);
    h.combo_selection = u32::MAX;
    hack.load_unit_data(&mut h);
    assert_eq!(h.log, ["load 0"]);
}

#[test]
fn no_placement_in_mode_0() {
    let mut h = world();
    let hack = h.hack();
    h.keys = [1, 1];
    hack.place_unit(&mut h, [3.5, 4.0]);
    assert_eq!(h.log, ["tile 3.5 4"]);
    assert_eq!(hack.selection(&mut h), 0);
}

#[test]
fn placement_in_mode_1() {
    let mut h = world();
    let mut hack = h.hack();
    hack.mode = 1;
    h.lists[1] = (0, 1);
    // neither key: nothing
    hack.place_unit(&mut h, [2.0, 2.0]);
    // Shift: the local player
    h.keys = [1, 0];
    hack.place_unit(&mut h, [2.0, 2.0]);
    // Ctrl with the player list's third entry (index 2): the third player past the empty slots and the local player
    h.keys = [0, 1];
    h.lists[2] = (0, 2);
    h.skipped = vec![1, 3];
    hack.place_unit(&mut h, [2.0, 2.0]);
    // the list's error code 0xd on the second call counts too
    h.list_calls = 0;
    h.lists[2] = (5, 0);
    h.second_player_code = Some(0xd);
    hack.place_unit(&mut h, [2.0, 2.0]);
    // another code: the local player
    h.list_calls = 0;
    h.second_player_code = Some(7);
    hack.place_unit(&mut h, [2.0, 2.0]);
    // no tile: nothing
    h.tile = false;
    hack.place_unit(&mut h, [9.0, 9.0]);
    assert_eq!(
        h.log,
        [
            "tile 2 2",
            "tile 2 2",
            "place 2 2 2 1",
            "tile 2 2",
            "place 2 2 2 5",
            "tile 2 2",
            "place 2 2 2 2",
            "tile 2 2",
            "place 2 2 2 1",
            "tile 9 9",
        ]
    );
}

#[test]
fn the_mouse() {
    let mut h = world();
    let mut hack = h.hack();
    hack.mode = 1;
    h.keys = [1, 0];
    h.point = Some([7.0, 8.0]);
    // a press finds the point and does nothing more
    h.buttons = [true, true];
    hack.update(&mut h, [100.0, 50.0]);
    // a release places at the point
    h.buttons = [false, true];
    hack.update(&mut h, [100.0, 50.0]);
    // outside the view: nothing
    h.in_view = false;
    hack.update(&mut h, [100.0, 50.0]);
    // no point found: nothing
    h.in_view = true;
    h.point = None;
    hack.update(&mut h, [1.0, 2.0]);
    assert_eq!(h.log, ["point 100 50", "point 100 50", "tile 7 8", "place 12 7 8 1", "point 1 2"]);
}
