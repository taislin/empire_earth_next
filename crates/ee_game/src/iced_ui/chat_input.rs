//! The In-Game Chat Input Popup dialog (form 18, `chat_in_game_pop_up_dialog`) in iced: the ornate silver bar
//! (`EEGenericBack`), "Chat:" label, text input box (Enter sends via `EE_SCREENS_CH_SEND`), and four recipient
//! radio buttons (Allies, All, Enemies, Custom; hidden for observers). All actions dispatch through
//! `screens::chat`.

use ee_iced::{Element, PanelSkin, ProbeWrap, SkinnedPanel, SkinnedToggle, ToggleSkin, UiRenderer};
use iced_core::{Border, Color, Length, Size};
use iced_widget::{container, text_input, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::{Align, FontCache, TextLayout};
use super::ui_db::{ScreenFonts, UiDb};
use crate::screens::chat::{
    ChatHost, EE_SCREENS_CH_ESCAPE, EE_SCREENS_CH_SEND, EE_SCREENS_CH_SEND_TYPE_ALL, EE_SCREENS_CH_SEND_TYPE_ALLIES,
    EE_SCREENS_CH_SEND_TYPE_CUSTOM, EE_SCREENS_CH_SEND_TYPE_ENEMIES, EE_SCREENS_GAME_CH_OBSERVER,
};
use crate::screens::menus::EE_SCREENS_TEXT_EDIT;
use crate::screens::settings_form::EE_SCREENS_OP_RADIO;

/// Form ID (`dbuiforms.csv`, `chat_in_game_pop_up_dialog`).
pub const FORM_CHAT_INPUT: u32 = 18;
/// Edit box control ID (`dbuicontrols.csv`, `chat_text_edit_box`).
pub const CTL_EDIT: u32 = 1;
/// Radio button control IDs (`dbuicontrols.csv`).
pub const CTL_ALLY: u32 = 2;
pub const CTL_ALL: u32 = 3;
pub const CTL_ENEMY: u32 = 4;
pub const CTL_CUSTOM: u32 = 5;

/// String IDs (`dbuicontrols.csv`).
const IDS_TITLE: u32 = 7066;
const IDS_ALLY: u32 = 7067;
const IDS_ALL: u32 = 7068;
const IDS_ENEMY: u32 = 7069;
const IDS_CUSTOM: u32 = 7070;

/// Fractional rectangles from `dbuiback.csv` and `dbuicontrols.csv`.
const RECT_PANEL: [f32; 4] = [0.23028786, 0.6327212, 0.76971215, 0.72621036];
const RECT_TITLE: [f32; 4] = [0.23779725, 0.6427379, 0.32415518, 0.6828047];
pub(crate) const RECT_EDIT: [f32; 4] = [0.3266583, 0.6427379, 0.76220274, 0.6828047];
const RECT_RADIOS: [[f32; 4]; 4] = [
    [0.23779725, 0.6844741, 0.36795995, 0.7161937], // control 2: ally
    [0.36921152, 0.6844741, 0.4993742, 0.7161937],  // control 3: all
    [0.5006258, 0.6844741, 0.6307885, 0.7161937],   // control 4: enemy
    [0.63204, 0.6844741, 0.76220274, 0.7161937],    // control 5: custom
];

/// Chat recipient channel (matches controls 2..=5 in toolkit order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Recipient {
    Allies,
    #[default]
    All,
    Enemies,
    Custom,
}

impl Recipient {
    pub const ALL: [Recipient; 4] = [Recipient::Allies, Recipient::All, Recipient::Enemies, Recipient::Custom];

    pub const fn key(self) -> &'static str {
        match self {
            Recipient::Allies => "ally",
            Recipient::All => "all",
            Recipient::Enemies => "enemy",
            Recipient::Custom => "custom",
        }
    }

    pub const fn control(self) -> u32 {
        match self {
            Recipient::Allies => CTL_ALLY,
            Recipient::All => CTL_ALL,
            Recipient::Enemies => CTL_ENEMY,
            Recipient::Custom => CTL_CUSTOM,
        }
    }

    pub const fn event(self) -> u32 {
        match self {
            Recipient::Allies => EE_SCREENS_CH_SEND_TYPE_ALLIES,
            Recipient::All => EE_SCREENS_CH_SEND_TYPE_ALL,
            Recipient::Enemies => EE_SCREENS_CH_SEND_TYPE_ENEMIES,
            Recipient::Custom => EE_SCREENS_CH_SEND_TYPE_CUSTOM,
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Recipient::Allies => 0,
            Recipient::All => 1,
            Recipient::Enemies => 2,
            Recipient::Custom => 3,
        }
    }
}

/// Messages produced by the Chat Input dialog widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Text in the chat edit box changed.
    EditText(String),
    /// User submitted the chat message (Enter).
    Send,
    /// User cancelled / closed the chat popup (Escape).
    Cancel,
    /// User clicked a recipient radio button.
    SelectRecipient(Recipient),
}

/// Actions sent from the graphics thread back to the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Sync the typed text into toolkit edit control 1.
    SetEditText(String),
    /// Check radio `control` and dispatch `EE_SCREENS_CH_SEND_TYPE_*`.
    SelectRecipient { control: u32, event: u32 },
    /// Dispatch a `screens::chat` event (`EE_SCREENS_CH_SEND` / `EE_SCREENS_CH_ESCAPE`).
    Event(u32),
}

/// Snapshot of localized strings, initial text, recipient channel, and observer status (read on the UI thread).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub title: String,
    pub radio_labels: [String; 4],
    pub text: String,
    pub recipient: Recipient,
    pub is_observer: bool,
}

impl Snapshot {
    /// Reads labels, initial edit text, observer flag, and active recipient radio from `host`.
    pub fn read(host: &mut impl ChatHost) -> Snapshot {
        let mut string = |id: u32| String::from_utf8_lossy(&host.string(id)).into_owned();
        let title = string(IDS_TITLE);
        let radio_labels = [string(IDS_ALLY), string(IDS_ALL), string(IDS_ENEMY), string(IDS_CUSTOM)];
        let text = String::from_utf8_lossy(&host.text(EE_SCREENS_TEXT_EDIT, CTL_EDIT)).into_owned();
        let is_observer = host.call(EE_SCREENS_GAME_CH_OBSERVER, 0, 0, 0) != 0;

        let recipient = if host.call(EE_SCREENS_OP_RADIO, CTL_ALLY, 0, 0) != 0 {
            Recipient::Allies
        } else if host.call(EE_SCREENS_OP_RADIO, CTL_ENEMY, 0, 0) != 0 {
            Recipient::Enemies
        } else if host.call(EE_SCREENS_OP_RADIO, CTL_CUSTOM, 0, 0) != 0 {
            Recipient::Custom
        } else {
            Recipient::All
        };

        Snapshot { title, radio_labels, text, recipient, is_observer }
    }
}

/// Graphics assets for the Chat Input dialog (`EEGenericBack.png` and `uicontrols.png` radio skin).
#[derive(Clone)]
pub struct Assets {
    panel: PanelSkin,
    radio: ToggleSkin,
    /// The controls' fonts (their `dbuicontrols` records).
    fonts: ScreenFonts,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets {
            panel: theme::synthetic_panel_skin(),
            radio: theme::synthetic_control_skins().radio,
            fonts: fonts(&UiDb::repo()).expect("form 18's fonts"),
        }
    }

    pub fn load(db: &UiDb) -> Result<Assets, String> {
        let panel = theme::load_panel_skin()?;
        let radio = theme::load_control_skins()?.radio;
        Ok(Assets { panel, radio, fonts: fonts(db)? })
    }
}

/// Chat Input Popup dialog state on the graphics thread.
pub struct ChatInputDialog {
    assets: Assets,
    snapshot: Snapshot,
    /// The toolkit's fonts for the labels (`toolkit_text`).
    fonts: FontCache,
}

/// The dialog's text controls (`dbuicontrols` form 18): the title (`chat_title`) and the four recipient radio
/// buttons.
const CTL_TITLE: u32 = 0;

/// The fonts of the dialog's text controls, from their `dbuicontrols` records.
fn fonts(db: &UiDb) -> Result<ScreenFonts, String> {
    let mut controls = vec![CTL_TITLE];
    controls.extend(Recipient::ALL.map(|r| r.control()));
    db.screen_fonts(&[(FORM_CHAT_INPUT, &controls)])
}

/// A placed text as an element (nothing when there is no text).
fn placed<'a, R: UiRenderer + 'static>(text: Option<ee_iced::PlacedText>) -> Element<'a, Message, R> {
    match text {
        Some(t) => t.into(),
        None => Space::new().into(),
    }
}

#[cfg(test)]
pub(crate) fn radio_rect(recipient: Recipient, size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_RADIOS[recipient.index()], size)
}

#[cfg(test)]
pub(crate) fn edit_rect(size: Size) -> iced_core::Rectangle {
    theme::scale_frac_rect(RECT_EDIT, size)
}

impl ChatInputDialog {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        ChatInputDialog { assets, snapshot, fonts: FontCache::default() }
    }

    /// Replaces the snapshot when form 18 (re)opens.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    pub fn text(&self) -> &str {
        &self.snapshot.text
    }

    pub fn recipient(&self) -> Recipient {
        self.snapshot.recipient
    }

    /// Processes a widget message and returns actions for the UI thread.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        match message {
            Message::EditText(text) => {
                self.snapshot.text = text.clone();
                vec![Action::SetEditText(text)]
            }
            Message::Send => vec![Action::SetEditText(self.snapshot.text.clone()), Action::Event(EE_SCREENS_CH_SEND)],
            Message::Cancel => vec![Action::Event(EE_SCREENS_CH_ESCAPE)],
            Message::SelectRecipient(r) => {
                self.snapshot.recipient = r;
                vec![Action::SelectRecipient { control: r.control(), event: r.event() }]
            }
        }
    }

    /// Lays out form 18 at `size` (`R`: `iced_wgpu` in game or `iced_tiny_skia` in unit tests).
    /// Probed widgets in toolkit control order: chat_input (1), then radios ally (2), all (3), enemy (4), custom (5)
    /// when not an observer.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        // Form 18 is designed at 800x600 (`dbuiforms.csv`); `EEUIBGenericBackground` scales edges to 800x600.
        let (psx, psy) = (size.width / 800.0, size.height / 600.0);
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        // Silver-framed panel (`dbuiback.csv` row 44: `attr=(1,0,0)` small corners, opacity 0.5)
        let pr = theme::scale_frac_rect(RECT_PANEL, size);
        let panel = SkinnedPanel::new(self.assets.panel.clone(), 0.5, false, psx, psy);
        layers.push(theme::place(panel, pr.x, pr.y, Length::Fixed(pr.width), Length::Fixed(pr.height)));

        // Title label (`chat_title`, control 0: `tahoma_16_bold`, right-aligned)
        let tr = theme::scale_frac_rect(RECT_TITLE, size);
        let fonts = &self.assets.fonts;
        let designed_height = fonts.designed_height(FORM_CHAT_INPUT);
        let tk = TextLayout { fonts: &self.fonts, window_height: size.height, designed_height };
        let title = placed(tk.label(
            &self.snapshot.title,
            tr,
            fonts.of(FORM_CHAT_INPUT, CTL_TITLE),
            0.0,
            Align::Right,
            false,
            Color::WHITE,
        ));
        layers.push(theme::place(title, tr.x, tr.y, Length::Fixed(tr.width), Length::Fixed(tr.height)));

        // Chat edit box (`chat_text_edit_box`, control 1: solid black fill with silver border)
        let er = theme::scale_frac_rect(RECT_EDIT, size);
        let input = text_input("", &self.snapshot.text)
            .size(15.0 * sy)
            .font(theme::sans(iced_core::font::Weight::Normal))
            .padding([4.0 * sy, 6.0 * sx])
            .style(|_theme, _status| text_input::Style {
                background: Color::BLACK.into(),
                border: Border::default(),
                icon: Color::WHITE,
                placeholder: Color::from_rgba(1.0, 1.0, 1.0, 0.5),
                value: Color::WHITE,
                selection: Color::from_rgb8(0, 80, 200),
            })
            .on_input(Message::EditText)
            .on_submit(Message::Send);
        let input_inner = container(input)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_y(Length::Fill)
            .style(|_| container::Style { background: Some(Color::BLACK.into()), ..Default::default() });
        let input_box = theme::bevel_frame(input_inner.into(), 2.0, true);
        layers.push(theme::place(
            ProbeWrap::new("chat_input", "", input_box),
            er.x,
            er.y,
            Length::Fixed(er.width),
            Length::Fixed(er.height),
        ));

        // Recipient radio buttons (controls 2..=5; hidden for observers)
        if !self.snapshot.is_observer {
            let mut radio_skin = self.assets.radio.clone();
            radio_skin.text_size = 13.5 * sy;
            radio_skin.icon_size = 20.0;
            for recipient in Recipient::ALL {
                let rr = theme::scale_frac_rect(RECT_RADIOS[recipient.index()], size);
                let checked = self.snapshot.recipient == recipient;
                let label = self.snapshot.radio_labels[recipient.index()].clone();
                let placed_label =
                    tk.toggle(&label, rr, fonts.of(FORM_CHAT_INPUT, recipient.control()), 0.0, false, Color::WHITE);
                let toggle = SkinnedToggle::new(radio_skin.clone(), recipient.key(), label, checked)
                    .placed_label(placed_label)
                    .on_press(Message::SelectRecipient(recipient));
                layers.push(theme::place(toggle, rr.x, rr.y, Length::Fixed(rr.width), Length::Fixed(rr.height)));
            }
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }
}

#[cfg(test)]
#[path = "chat_input_tests.rs"]
mod tests;
