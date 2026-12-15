//! The main menu (form 12) in iced: the title background, the five gold buttons, the build and copyright labels
//! and the button help line. Its buttons send the menus' own screen events (`screens::menus`), so what they do is
//! unchanged; the layout follows the form's db rows (`dbuicontrols.csv`, `main_menu_screen`), made at 1024 x 768
//! and scaled to the menu's size as the toolkit scales its fraction offsets.
//!
//! The menu is model-backed (iced_ui::nav): form 12 is never created. What its form and open event held is here: the
//! buttons by their toolkit control index ([`control_event`], the fixture's and EE-SIM's clicks), the copyright and
//! build labels, and the media dump's hot keys ([`hot_key_event`]).

use ee_iced::{ButtonSkin, Element, SkinnedButton, UiRenderer};
use iced_core::keyboard::{Key, Modifiers};
use iced_core::{Color, Length, Rectangle, Size};
use iced_widget::{container, text, Stack};

use super::theme::{self, DESIGN};
use crate::screens::main_game::{EE_SCREENS_MG_DUMP_MEDIA, EE_SCREENS_MG_DUMP_MEDIA_ALL};
use crate::screens::menus::{
    MenuHost, EE_SCREENS_EDITORS_OPEN, EE_SCREENS_MAIN_EXIT, EE_SCREENS_MAIN_GAME_SETTINGS,
    EE_SCREENS_MAIN_MULTI_PLAYER, EE_SCREENS_MAIN_SINGLE_PLAYER, EE_SCREENS_MAIN_TEST, EE_SCREENS_TEXT_VERSION,
};

/// The help banner's delay (`dbuiforms.csv` main_menu_screen: `mHelpTextTimeDelay` 2000).
pub const HELP_DELAY: theme::HelpDelay = theme::HelpDelay::ms(2000);

/// One button (form 12's controls 0..4, in order): the fixture's key, its label and help strings, its screen event and
/// its rectangle at 1024 x 768.
struct Button {
    key: &'static str,
    label: u32,
    help: u32,
    event: u32,
    rect: [f32; 4],
}

const BUTTONS: [Button; 5] = [
    Button {
        key: "single_player",
        label: 30200,
        help: 8550,
        event: EE_SCREENS_MAIN_SINGLE_PLAYER,
        rect: [312.0, 225.0, 712.0, 309.0],
    },
    Button {
        key: "multiplayer",
        label: 30201,
        help: 8551,
        event: EE_SCREENS_MAIN_MULTI_PLAYER,
        rect: [312.0, 328.0, 712.0, 412.0],
    },
    Button {
        key: "game_tools",
        label: 7108,
        help: 8553,
        event: EE_SCREENS_EDITORS_OPEN,
        rect: [312.0, 431.0, 712.0, 515.0],
    },
    Button {
        key: "game_settings",
        label: 7060,
        help: 8552,
        event: EE_SCREENS_MAIN_GAME_SETTINGS,
        rect: [312.0, 534.0, 712.0, 618.0],
    },
    Button { key: "exit", label: 30203, help: 8599, event: EE_SCREENS_MAIN_EXIT, rect: [312.0, 637.0, 712.0, 721.0] },
];
/// The copyright notice's string (`main_menu_copyright_notice_label`).
const COPYRIGHT: u32 = 7209;
/// The form's test button (control 6, `test_form_button_credits_here`): never drawn, its event does nothing.
const TEST_CONTROL: u32 = 6;
/// The build label (control 5): the open event set the game's version into it.
#[cfg(test)]
pub(crate) const BUILD_LABEL: u32 = 5;
/// The copyright label (control 8): the open event showed it.
#[cfg(test)]
pub(crate) const COPYRIGHT_LABEL: u32 = 8;

/// The toolkit's key codes the hot keys name (DirectInput's).
pub(crate) const KEY_D: u32 = 0x20;
pub(crate) const KEY_CONTROL: u32 = 0xe0;
pub(crate) const KEY_SHIFT: u32 = 0xe1;
pub(crate) const KEY_NONE: u32 = 0x7fff;

/// A hot key the menu's open event added to its form: the key, two modifiers, the event on the key's release.
pub(crate) struct HotKey {
    pub(crate) key: u32,
    pub(crate) m1: u32,
    pub(crate) m2: u32,
    pub(crate) event: u32,
}

/// The media dump (`EEUIEMGDumpLoadedMedia`): Ctrl+D the loaded media, Ctrl+Shift+D all of it.
pub(crate) const HOT_KEYS: [HotKey; 2] = [
    HotKey { key: KEY_D, m1: KEY_CONTROL, m2: KEY_NONE, event: EE_SCREENS_MG_DUMP_MEDIA },
    HotKey { key: KEY_D, m1: KEY_CONTROL, m2: KEY_SHIFT, event: EE_SCREENS_MG_DUMP_MEDIA_ALL },
];

/// The screen event of form 12's control `control` (the fixture's `click 12 n`, EE-SIM's), if it has one.
pub(crate) fn control_event(control: u32) -> Option<u32> {
    match control {
        TEST_CONTROL => Some(EE_SCREENS_MAIN_TEST),
        n => BUTTONS.get(n as usize).map(|b| b.event),
    }
}

/// The hot key's event for a key pressed with `modifiers` (the toolkit's match: every named modifier down, and with
/// `KEY_NONE` for the second, Shift up), if it is one of [`HOT_KEYS`].
pub(crate) fn hot_key_event(key: &Key, modifiers: Modifiers) -> Option<u32> {
    let pressed = |code: u32| match code {
        KEY_D => matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("d")),
        KEY_CONTROL => modifiers.control(),
        KEY_SHIFT => modifiers.shift(),
        _ => false,
    };
    HOT_KEYS
        .iter()
        .find(|k| pressed(k.key) && pressed(k.m1) && if k.m2 == KEY_NONE { !modifiers.shift() } else { pressed(k.m2) })
        .map(|k| k.event)
}

/// The menu's messages.
#[derive(Clone, Debug)]
pub enum Message {
    /// a button's screen event
    Press(u32),
    /// the pointer came over (true) or left (false) button `n`
    Hover(usize, bool),
}

/// The menu's texts, in the game's language (read on the UI thread when the menu opens).
#[derive(Clone, Debug, Default)]
pub struct Texts {
    labels: Vec<String>,
    helps: Vec<String>,
    copyright: String,
    version: String,
}

impl Texts {
    pub fn read(host: &mut impl MenuHost) -> Texts {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let labels = BUTTONS.iter().map(|b| string(b.label)).collect();
        let helps = BUTTONS.iter().map(|b| string(b.help)).collect();
        let copyright = string(COPYRIGHT);
        let version = String::from_utf8_lossy(&host.text(EE_SCREENS_TEXT_VERSION, 0)).into_owned();
        Texts { labels, helps, copyright, version }
    }
}

/// The menu's pictures (`dbuiback.csv` `main_screen_background`: `textures\bkg_title`, 4 x 3 tiles; the buttons'
/// `textures\eegenericbutton_gold`, normal rows 0..84 and pressed rows 85..169, the middle 84..147).
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    skin: ButtonSkin,
}

impl Assets {
    /// The pictures the overlay uploads before the screen's first frame (the full-screen background: iced_wgpu
    /// would upload it on a worker and draw nothing in its place for a few frames).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        vec![self.background.clone()]
    }

    /// Pictures for the tests (the retail textures are not in git).
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { background: theme::synthetic_background(90), skin: theme::synthetic_gold_button_skin() }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_title", 4, 3)?;
        let skin = theme::load_gold_button_skin()?;
        Ok(Assets { background, skin })
    }
}

/// The menu: its pictures, texts and the button the pointer is over (its help shows).
pub struct MainMenu {
    assets: Assets,
    texts: Texts,
    help: Option<usize>,
    /// the pointer's rest (the help banner's delay)
    pointer_rest: std::time::Duration,
}

/// Button `b`'s rectangle in a menu of `size` (the toolkit's fraction offsets: x with the width, y with the height).
fn button_rect(b: &Button, size: Size) -> Rectangle {
    theme::scale_rect(b.rect, size)
}

impl MainMenu {
    /// The screen's pictures to upload before its first frame ([`Assets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.preload_images()
    }

    /// How long the game's pointer has rested (the runtime's, each frame): the help banner waits for
    /// [`HELP_DELAY`].
    pub fn set_pointer_rest(&mut self, rested: std::time::Duration) {
        self.pointer_rest = rested;
    }

    /// The hovered button whose help waits (the runtime's help delay).
    pub fn help_key(&self) -> Option<theme::HelpKey> {
        self.help.map(|n| n as theme::HelpKey)
    }

    pub fn new(assets: Assets, texts: Texts) -> MainMenu {
        MainMenu { assets, texts, help: None, pointer_rest: std::time::Duration::ZERO }
    }

    /// The texts again (the menu opened again; the language or version may differ).
    pub fn set_texts(&mut self, texts: Texts) {
        self.texts = texts;
        self.help = None;
    }

    /// A message that stays on this side (the pointer over a button); a screen event goes to the caller.
    pub fn update(&mut self, message: Message) -> Option<u32> {
        match message {
            Message::Press(event) => Some(event),
            Message::Hover(n, true) => {
                self.help = Some(n);
                None
            }
            Message::Hover(n, false) => {
                if self.help == Some(n) {
                    self.help = None;
                }
                None
            }
        }
    }

    /// Whether button `n` is drawn in its focus colour: the form's focused control, Single Player (control 0), keeps
    /// it while another button is hovered with its help showing, as the toolkit's focus does; the hovered button
    /// itself is drawn hovered.
    pub(crate) fn shows_focus(&self, n: usize) -> bool {
        n == 0 && self.help != Some(0)
    }

    /// The menu laid out at `size` (`R`: the game's renderer, or a test's).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let mut layers: Vec<Element<'_, Message, R>> = vec![iced_widget::image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into()];
        let mut skin = self.assets.skin.clone();
        skin.text_size = 22.0 * sy;
        for (n, b) in BUTTONS.iter().enumerate() {
            let label = self.texts.labels.get(n).cloned().unwrap_or_default();
            let r = button_rect(b, size);
            let mut btn_skin = skin.clone();
            if self.shows_focus(n) {
                btn_skin.text_color = btn_skin.focus_color;
            }
            let button = SkinnedButton::new(btn_skin, b.key, label)
                .on_press(Message::Press(b.event))
                .on_hover(move |over| Message::Hover(n, over));
            layers.push(theme::place(button, r.x, r.y, Length::Fixed(r.width), Length::Fixed(r.height)));
        }
        let small = |s: &str, size: f32, weight| {
            text(s.to_owned()).size(size * sy).font(theme::sans(weight)).color(Color::WHITE)
        };
        layers.push(theme::place(
            small(&self.texts.version, 11.5, iced_core::font::Weight::Bold),
            7.0 * sx,
            1.0 * sy,
            Length::Fixed(349.0 * sx),
            Length::Shrink,
        ));
        layers.push(theme::place(
            container(small(&self.texts.copyright, 9.0, iced_core::font::Weight::Normal)).center_x(Length::Fill),
            1.0 * sx,
            755.0 * sy,
            Length::Fill,
            Length::Shrink,
        ));
        let help = HELP_DELAY.shown(self.help, self.pointer_rest);
        if let Some(help) = help.and_then(|n| self.texts.helps.get(n)).filter(|h| !h.is_empty()) {
            layers.push(theme::place(
                theme::help_banner(help, sx, sy),
                0.0,
                721.0 * sy,
                Length::Shrink,
                Length::Shrink,
            ));
        }
        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "main_menu_tests.rs"]
mod tests;
