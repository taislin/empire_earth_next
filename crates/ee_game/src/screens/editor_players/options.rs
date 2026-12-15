//! Options shared by the Players page, scenario persistence and the replay driver.

pub const UNIT_LIMIT: u32 = 0x160;
pub const PER_PLAYER_COUNT: u32 = 0x162;
pub const WONDERS: u32 = 0x164;
pub const CHECKS: [u32; 5] = [0x166, 0x167, 0x168, 0x169, 0x17c];
const IDS: [u32; 13] =
    [0x15f, UNIT_LIMIT, 0x16a, 0x161, PER_PLAYER_COUNT, 0x163, WONDERS, 0x165, 0x166, 0x167, 0x168, 0x169, 0x17c];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameOptions {
    first_slot: Option<u32>,
    pub population: PlayerSlider,
    pub wonders: PlayerSlider,
    pub checks: [bool; 5],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerSlider {
    pub value: i32,
    pub(crate) min: i32,
    pub max: i32,
    left: i32,
    pub rect: [i32; 4],
}

impl PlayerSlider {
    // Inclusive rectangles, with a square thumb measured as bottom minus top.
    fn travel(self) -> i32 {
        let [left, top, right, bottom] = self.rect;
        right + 1 - left - (bottom - top)
    }

    pub(crate) fn new(rect: [i32; 4], [min, max, value]: [i32; 3]) -> Self {
        let mut slider = Self { min, max: max.max(min), value: min, left: rect[0], rect };
        slider.set(value);
        slider
    }

    pub(super) fn citizens(player: usize) -> Self {
        let y = if player == 0 { 74 } else { 130 + (player as i32 - 1) * 26 };
        Self::new([570, y, 685, y + 19], [0, 100, 0])
    }

    pub fn set(&mut self, value: i32) {
        let value = value.clamp(self.min, self.max);
        if value == self.value {
            return;
        }
        self.value = value;
        self.left = if value == self.max {
            self.rect[0] + self.travel()
        } else {
            (self.rect[0] as f32 + (value - self.min) as f32 * (self.travel() as f32 / (self.max - self.min) as f32))
                .floor() as i32
        };
    }
    pub fn thumb(self) -> [i32; 4] {
        let [_, top, _, bottom] = self.rect;
        [self.left, top, self.left + bottom - top, bottom]
    }
    pub fn drag(&mut self, x: i32) {
        self.left = x.clamp(self.rect[0], self.rect[0] + self.travel());
        self.value = if self.left == self.rect[0] + self.travel() {
            self.max
        } else {
            ((self.left - self.rect[0]) as f32 * ((self.max - self.min) as f32 / self.travel() as f32)
                + self.min as f32)
                .floor() as i32
        };
    }
    pub fn page(&mut self, x: i32, y: i32) {
        let [left, top, right, bottom] = self.rect;
        if (left..=right).contains(&x) && (top..=bottom).contains(&y) {
            self.set(self.value + if x < self.left { -1 } else { 1 });
        }
    }
}

impl GameOptions {
    pub const SLOTS: u32 = IDS.len() as u32;
    pub fn new(first_slot: u32, [min, max, default, _]: [i32; 4]) -> Self {
        Self {
            first_slot: Some(first_slot),
            population: PlayerSlider::new([600, 114, 724, 133], [min, max, default]),
            wonders: PlayerSlider::new([600, 166, 724, 185], [0, 6, 3]),
            checks: [false; 5],
        }
    }
    pub fn has_control(&self, id: u32) -> bool {
        self.first_slot.is_some() && IDS.contains(&id)
    }
    pub fn control_at(&self, slot: u32) -> Option<u32> {
        IDS.get(slot.checked_sub(self.first_slot?)? as usize).copied()
    }
    pub fn per_player(&self, count: u32) -> u32 {
        (self.population.value as u32).checked_div(count).unwrap_or(0)
    }
    pub fn slider(&mut self, id: u32) -> Option<&mut PlayerSlider> {
        match id {
            UNIT_LIMIT => Some(&mut self.population),
            WONDERS => Some(&mut self.wonders),
            _ => None,
        }
    }
    pub fn check(&mut self, id: u32) -> Option<&mut bool> {
        let index = CHECKS.iter().position(|&k| k == id)?;
        Some(&mut self.checks[index])
    }
    pub fn label(&self, id: u32, count: u32, string: impl FnOnce(u32) -> String) -> Option<String> {
        Some(match id {
            0x15f => string(super::EE_SCREENS_SEPL_IDS_GAME_GAME_UNIT_LIMIT),
            0x16a => self.population.value.to_string(),
            0x161 => string(super::IDS_PER_PLAYER),
            PER_PLAYER_COUNT => self.per_player(count).to_string(),
            0x163 => string(super::IDS_WONDERS_FOR_VICTORY),
            0x165 => self.wonders.value.to_string(),
            0x166 => string(super::IDS_GAME_VICTORY_ALLOWED),
            0x167 => string(super::IDS_TEAMS_LOCKED),
            0x168 => string(super::IDS_GAME_CHEAT_CODES),
            0x169 => string(super::IDS_UNIT_IMPROVEMENTS),
            0x17c => string(super::EE_SCREENS_SEPL_IDS_USE_CARBON_RESOURCE),
            _ => return None,
        })
    }
}

#[test]
fn drag_keeps_the_thumb_between_steps_and_clicks_page_one_unit() {
    let mut options = GameOptions::new(800, [100, 1200, 1000, 0]);
    assert_eq!(options.per_player(3), 333);
    let slider = &mut options.population;
    assert_eq!(slider.thumb(), [686, 114, 705, 133]);
    slider.drag(-1);
    assert_eq!(slider.value, 100);
    slider.drag(800);
    assert_eq!(slider.value, 1200);
    slider.page(600, 114);
    assert_eq!(slider.value, 1199);
    options.wonders.drag(652);
    assert_eq!(options.wonders.value, 2);
    assert_eq!(options.wonders.thumb()[0], 652);
    options.wonders.page(720, 185);
    assert_eq!(options.wonders.value, 3);
    options.wonders.page(720, 186);
    assert_eq!(options.wonders.value, 3);
}

#[test]
fn citizen_slider_retains_drag_pixels_until_the_value_changes() {
    let mut slider = PlayerSlider::citizens(2);
    assert_eq!(slider.thumb(), [570, 156, 589, 175]);
    slider.set(45);
    assert_eq!(slider.thumb(), [613, 156, 632, 175]);
    slider.drag(618);
    assert_eq!(slider.value, 49);
    slider.set(49);
    assert_eq!(slider.thumb()[0], 618);
    slider.page(570, 156);
    assert_eq!(slider.value, 48);
    slider.drag(800);
    assert_eq!(slider.value, 100);
    assert_eq!(slider.thumb(), [667, 156, 686, 175]);
    slider.page(570, 176);
    assert_eq!(slider.value, 100);
    slider.drag(-1);
    assert_eq!(slider.value, 0);
}
