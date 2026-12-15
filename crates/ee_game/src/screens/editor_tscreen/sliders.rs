//! Horizontal sliders shared by the effect pages. Changing pages retains the range, value
//! and dimensions. The current page decides which caption to update.
use crate::screens::editor_effects::{IDS_GAME_OFF, IDS_INGAME_FAST, IDS_INGAME_SLOW, IDS_SNAP};
use crate::screens::editor_players::options::PlayerSlider;
use crate::screens::editor_tabsx::c_float_text;

pub(crate) const FIRST: u32 = 0x9a6;
pub(crate) const COUNT: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Role {
    #[default]
    None,
    Dialogue,
    Hour,
    Speed,
    Scroll,
    Zoom,
    Attribute {
        label: u32,
        scale: i32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EffectSlider {
    pub track: PlayerSlider,
    pub visible: bool,
    pub role: Role,
}

impl Default for EffectSlider {
    fn default() -> Self {
        Self { track: PlayerSlider::new([0, 0, 99, 19], [0; 3]), visible: false, role: Role::None }
    }
}

impl EffectSlider {
    pub fn resize(&mut self, x: f32, y: f32, width: f32, height: f32) {
        self.track = PlayerSlider::new(
            [x as i32, y as i32, (x + width) as i32, (y + height) as i32],
            [self.track.min, self.track.max, self.track.value],
        );
    }

    pub fn locate(&mut self, x: f32, y: f32) {
        let [l, t, r, b] = self.track.rect;
        self.resize(x, y, (r - l) as f32, (b - t) as f32);
    }

    pub fn range(&mut self, low: i32, high: i32) {
        self.track = PlayerSlider::new(self.track.rect, [low, high, self.track.value]);
    }

    pub fn event_name(self) -> &'static str {
        match self.role {
            Role::None => "",
            Role::Dialogue | Role::Hour | Role::Speed => " e0=EESEERust",
            _ => " e0=UIESliderChange",
        }
    }

    pub fn caption(self, mut string: impl FnMut(u32) -> Vec<u8>) -> Option<(u32, Vec<u8>)> {
        let value = self.track.value;
        let number = |v: i32| v.to_string().into_bytes();
        Some(match self.role {
            Role::None => return None,
            Role::Dialogue => (
                8,
                match value {
                    0 => string(IDS_GAME_OFF),
                    1 => string(IDS_SNAP),
                    _ => number(value - 1),
                },
            ),
            Role::Hour => (3, c_float_text(b"%2.0f", value as f64)),
            Role::Speed => (3, c_float_text(b"%#2.1f", (value as f32 * 0.1 + 0.1) as f64)),
            Role::Scroll => (
                9,
                match value {
                    0 => string(IDS_SNAP),
                    1 => string(IDS_INGAME_FAST),
                    100 => string(IDS_INGAME_SLOW),
                    _ => number(value),
                },
            ),
            Role::Zoom => (
                10,
                match value - 51 {
                    -51 => b"Current".to_vec(),
                    -50 => b"HighPitch".to_vec(),
                    -1 => b"LowPitch".to_vec(),
                    0 => b"None".to_vec(),
                    1 => b"Close In".to_vec(),
                    50 => b"UpFarBack".to_vec(),
                    v => number(v),
                },
            ),
            Role::Attribute { label, scale } => {
                let modifier = if scale == 0 { 1.0 } else { 1.0 / scale as f32 };
                (label, ee_render::gx::cformat::format_g((value as f32 * modifier) as f64).into_bytes())
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_survives_page_switches_and_negative_ranges() {
        let mut slider = EffectSlider::default();
        slider.resize(634.0, 637.0, 110.0, 20.0);
        slider.range(0, 11);
        slider.track.drag(1000);
        assert_eq!(slider.track.value, 11);
        slider.locate(220.0, 666.0);
        assert_eq!(slider.track.rect, [220, 666, 330, 686]);
        slider.range(-10, 10);
        assert_eq!(slider.track.thumb(), [311, 666, 331, 686]);
        slider.track.page(221, 671);
        assert_eq!(slider.track.value, 9);
        slider.track.drag(0);
        assert_eq!(slider.track.value, -10);
    }

    #[test]
    fn captions_match_named_steps_and_scaled_values() {
        let mut slider = EffectSlider::default();
        slider.range(0, 999);
        let mut caption = |role, value| {
            slider.role = role;
            slider.track.set(value);
            slider.caption(|id| id.to_string().into_bytes()).unwrap()
        };
        assert_eq!(caption(Role::Dialogue, 1), (8, IDS_SNAP.to_string().into_bytes()));
        assert_eq!(caption(Role::Dialogue, 4), (8, b"3".to_vec()));
        assert_eq!(caption(Role::Hour, 7), (3, b" 7".to_vec()));
        assert_eq!(caption(Role::Speed, 12), (3, b"1.3".to_vec()));
        assert_eq!(caption(Role::Scroll, 100), (9, IDS_INGAME_SLOW.to_string().into_bytes()));
        assert_eq!(caption(Role::Zoom, 60), (10, b"9".to_vec()));
        assert_eq!(caption(Role::Zoom, 101), (10, b"UpFarBack".to_vec()));
        assert_eq!(caption(Role::Attribute { label: 12, scale: 100 }, 7), (12, b"0.07".to_vec()));
    }
}
