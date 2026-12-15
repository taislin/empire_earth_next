//! The selected unit's debug sound controls (form 22). The form has no background record.

use ee_iced::{Element, FlatButton, SkinnedSlider, SliderSkin, UiRenderer};
use iced_core::{Color, Length, Rectangle, Size};
use iced_widget::Stack;

use super::theme::{self, place, scale_frac_rect};
use super::toolkit_text::{Align, ControlFont, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use super::FORM_DEBUG_SOUND as FORM;
use crate::screens::{debug_sound::event_for_control, menus::MenuHost};

/// Form 22's controls in form-index order. Control 0 closes the panel, then each
/// sound has a vertical slider, a name and a numeric label (dbuicontrols).
const RECTS: [[f32; 4]; 31] = [
    [0.48811013, 0.70951587, 0.5118899, 0.74290484],
    [0.26282853, 0.3338898, 0.28660825, 0.5843072],
    [0.2503129, 0.6494157, 0.2991239, 0.6828047],
    [0.2503129, 0.6844741, 0.2991239, 0.7161937],
    [0.31289113, 0.3338898, 0.33667085, 0.5843072],
    [0.30037546, 0.6494157, 0.3617021, 0.6828047],
    [0.30037546, 0.6844741, 0.3617021, 0.7161937],
    [0.3629537, 0.3338898, 0.3867334, 0.5843072],
    [0.35043806, 0.6494157, 0.39924905, 0.6828047],
    [0.35043806, 0.6844741, 0.39924905, 0.7161937],
    [0.41301626, 0.3338898, 0.436796, 0.5843072],
    [0.40050063, 0.6494157, 0.44931164, 0.6828047],
    [0.40050063, 0.6844741, 0.44931164, 0.7161937],
    [0.46307886, 0.3338898, 0.48685858, 0.5843072],
    [0.4505632, 0.6494157, 0.4993742, 0.6828047],
    [0.4505632, 0.6844741, 0.4993742, 0.7161937],
    [0.51314145, 0.3338898, 0.53692114, 0.5843072],
    [0.5006258, 0.6494157, 0.5494368, 0.6828047],
    [0.5006258, 0.6844741, 0.5494368, 0.7161937],
    [0.563204, 0.3338898, 0.58698374, 0.5843072],
    [0.5506884, 0.6494157, 0.59949934, 0.6828047],
    [0.5506884, 0.6844741, 0.59949934, 0.7161937],
    [0.6132666, 0.3338898, 0.63704634, 0.5843072],
    [0.6007509, 0.6494157, 0.64956194, 0.6828047],
    [0.6007509, 0.6844741, 0.64956194, 0.7161937],
    [0.6633292, 0.3338898, 0.6871089, 0.5843072],
    [0.6508135, 0.6494157, 0.69962454, 0.6828047],
    [0.6508135, 0.6844741, 0.69962454, 0.7161937],
    [0.7133917, 0.3338898, 0.7371715, 0.5843072],
    [0.7008761, 0.6494157, 0.74968714, 0.6828047],
    [0.7008761, 0.6844741, 0.74968714, 0.7161937],
];
const SLIDERS: [&str; 10] = [
    "ds_command_1_level",
    "ds_command_2_level",
    "ds_command_3_level",
    "ds_command_4_level",
    "ds_command_5_level",
    "ds_command_6_level",
    "ds_command_7_level",
    "ds_command_8_level",
    "ds_command_9_level",
    "ds_command_10_level",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Adjust { slot: usize, range: i32 },
    Close,
}

pub(crate) fn control_event(index: u32) -> Option<u32> {
    (index == 0).then(|| event_for_control(117))
}

impl Message {
    pub(crate) fn event(&self) -> Option<(u32, Option<i32>)> {
        match *self {
            Self::Adjust { slot, range } if slot < SLIDERS.len() && (0..=100).contains(&range) => {
                Some((event_for_control(107 + slot as u32), Some(range)))
            }
            Self::Close => Some((control_event(0)?, None)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texts {
    close: String,
    names: [String; 10],
}

impl Texts {
    pub fn read(host: &mut impl MenuHost) -> Self {
        let mut string = |id| String::from_utf8_lossy(&host.string(id)).into_owned();
        Self { close: string(30228), names: std::array::from_fn(|slot| string(29800 + slot as u32)) }
    }
}

pub struct Panel {
    texts: Texts,
    skin: SliderSkin,
    fonts: ScreenFonts,
    cache: FontCache,
    ranges: [i32; 10],
    values: crate::screens::debug_sound::Values,
}

impl Panel {
    pub fn load(db: &UiDb, texts: Texts) -> Result<Self, String> {
        Self::new(db, texts, theme::load_control_skins()?.slider)
    }

    fn new(db: &UiDb, texts: Texts, skin: SliderSkin) -> Result<Self, String> {
        let labels: Vec<_> = (0..31).filter(|i| i % 3 != 1).collect();
        let fonts = db.screen_fonts(&[(FORM, &labels)])?;
        Ok(Self { texts, skin, fonts, cache: FontCache::default(), ranges: [0; 10], values: Default::default() })
    }

    pub fn set_render_scale(&mut self, scale: f32) {
        self.cache.set_render_scale(scale);
    }

    pub fn update(&mut self, message: Message) -> Option<Message> {
        message.event()?;
        if let Message::Adjust { slot, range } = message {
            self.ranges[slot] = range;
        }
        Some(message)
    }

    pub fn show_values(&mut self, values: crate::screens::debug_sound::Values) {
        self.values = values;
    }

    fn label_rect(index: usize, size: Size) -> Rectangle {
        let mut rect = scale_frac_rect(RECTS[index], size);
        // The second pair extends into the next column in dbuicontrols.
        rect.width = rect.width.min(size.width / 20.0);
        rect
    }

    // Some localized names are wider than a column at the table font size.
    fn label_font(&self, index: usize, text: &str, layout: &TextLayout, rect: Rectangle) -> ControlFont {
        let mut font = self.fonts.of(FORM, index as u32);
        let width = rect.width - 3.0;
        while font.px > 6 && layout.font(font, rect, 0.0).is_some_and(|f| f.measure(text) as f32 > width) {
            font.px -= 1;
        }
        font
    }

    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let layout = TextLayout {
            fonts: &self.cache,
            window_height: size.height,
            designed_height: self.fonts.designed_height(FORM),
        };
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();
        for (slot, key) in SLIDERS.iter().enumerate() {
            let index = 1 + 3 * slot;
            let r = scale_frac_rect(RECTS[index], size);
            let slider = SkinnedSlider::new(self.skin.clone(), key, 0..=100, self.ranges[slot], move |range| {
                Message::Adjust { slot, range }
            })
            .vertical();
            layers.push(place(slider, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
            let name = &self.texts.names[slot];
            let value = self.values.0[slot].map(|v| v.to_string());
            for (i, text) in [(index + 1, name), (index + 2, value.as_ref().unwrap_or(name))] {
                let r = Self::label_rect(i, size);
                let font = self.label_font(i, text, &layout, r);
                if let Some(label) = layout.label(text, r, font, 0.0, Align::Center, false, Color::BLACK) {
                    layers.push(place(label, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
                }
            }
        }
        let r = scale_frac_rect(RECTS[0], size);
        let skin = theme::flat_button_skin(0.0, 12.0 * size.height / self.fonts.designed_height(FORM));
        let close = FlatButton::new(skin, "ds_ok_debug_sound_panel", self.texts.close.clone())
            .placed_label(layout.button(&self.texts.close, r, self.fonts.of(FORM, 0), 0.0, Color::BLACK))
            .on_press(Message::Close);
        layers.push(place(close, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "debug_sound_tests.rs"]
mod tests;
