//! Unit tests (Levels 1–3) for the iced in-game chat log dialog (form 29, `chat_log_form`).

use super::*;
use iced_core::{Point, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

/// The game's chat log and the screen's model: the open event's log ops land on the model's label, as the formless
/// host's (`screens::chat_ffi::log_op` / `log_put`) do.
struct FakeChatHost {
    player: String,
    entries: Vec<(String, String)>,
    model: crate::iced_ui::nav::Model,
}

impl FakeChatHost {
    fn new(player: &str, entries: &[(&str, &str)]) -> FakeChatHost {
        FakeChatHost {
            player: player.into(),
            entries: entries.iter().map(|&(n, t)| (n.into(), t.into())).collect(),
            model: Default::default(),
        }
    }

    /// The dialog's open event run, then its texts read from the model.
    fn opened(mut self) -> Texts {
        assert_eq!(crate::screens::chat::dispatch(&mut self, crate::screens::chat::EE_SCREENS_CL_OPEN), Some(0));
        let (log, centered) = (self.model.label(CTL_LOG), self.model.label_centered(CTL_LOG));
        Texts::read(&mut self, &log, centered)
    }
}

impl ChatHost for FakeChatHost {
    fn call(&mut self, op: u32, _a: u32, _b: u32, _c: u32) -> u32 {
        use crate::screens::chat::*;
        match op {
            EE_SCREENS_GAME_CL_COUNT => return self.entries.len() as u32,
            EE_SCREENS_OP_CL_BEGIN => {
                self.model.set_label(CTL_LOG, b"");
                self.model.set_label_centered(CTL_LOG, false);
            }
            EE_SCREENS_OP_CL_CENTER => self.model.set_label_centered(CTL_LOG, true),
            _ => {}
        }
        0
    }

    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        use crate::screens::chat::*;
        match which {
            EE_SCREENS_TEXT_CL_PLAYER => self.player.as_bytes().to_vec(),
            EE_SCREENS_TEXT_CL_NAME => {
                self.entries.get(arg as usize).map_or(Vec::new(), |(n, _)| n.as_bytes().to_vec())
            }
            EE_SCREENS_TEXT_CL_TEXT => {
                self.entries.get(arg as usize).map_or(Vec::new(), |(_, t)| t.as_bytes().to_vec())
            }
            _ => Vec::new(),
        }
    }

    fn put_text(&mut self, which: u32, _arg: u32, text: &[u8]) {
        if which == crate::screens::chat::EE_SCREENS_TEXT_CL_APPEND {
            self.model.label_append(CTL_LOG, text);
        }
    }

    fn string(&mut self, id: u32) -> Vec<u8> {
        format!("S{id}").into_bytes()
    }
}

fn texts_with_messages() -> Texts {
    Texts {
        title: "Previous Messages".into(),
        close_label: "Close".into(),
        empty_message: "No chat messages.".into(),
        lines: vec!["  - Game started.".into(), "  <Caesar> Attack at dawn!".into(), "  [Napoleon] On my way.".into()],
    }
}

fn texts_empty() -> Texts {
    Texts {
        title: "Previous Messages".into(),
        close_label: "Close".into(),
        empty_message: "No chat messages.".into(),
        lines: Vec::new(),
    }
}

fn simulator(s: &ChatLogDialog) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn close_message_emits_cl_close_event() {
    theme::load_test_fonts();
    let mut s = ChatLogDialog::new(Assets::synthetic(), texts_with_messages());
    assert_eq!(s.update(Message::Close), Some(EE_SCREENS_CL_CLOSE));
}

#[test]
fn the_open_event_fills_the_model_with_system_self_and_other_messages() {
    let host = FakeChatHost::new("Caesar", &[("", "Game started."), ("Caesar", "Attack!"), ("Alexander", "Ready.")]);
    let t = host.opened();
    assert_eq!(t.title, "S7133");
    assert_eq!(t.close_label, "S31706");
    assert_eq!(t.empty_message, "S31707");
    assert_eq!(t.lines, vec!["  - Game started.", "  <Caesar> Attack!", "  [Alexander] Ready."]);
}

#[test]
fn the_open_event_of_an_empty_log_centres_its_message() {
    let mut host = FakeChatHost::new("Caesar", &[]);
    assert_eq!(crate::screens::chat::dispatch(&mut host, crate::screens::chat::EE_SCREENS_CL_OPEN), Some(0));
    assert!(host.model.label_centered(CTL_LOG));
    assert_eq!(host.model.label(CTL_LOG), b"S31707\n");
    let t = host.opened();
    assert!(t.lines.is_empty());
    assert_eq!(t.empty_message, "S31707");
}

#[test]
fn a_reopened_log_starts_over_left_aligned() {
    let mut host = FakeChatHost::new("Caesar", &[]);
    crate::screens::chat::dispatch(&mut host, crate::screens::chat::EE_SCREENS_CL_OPEN);
    host.entries.push(("Caesar".into(), "Hi".into()));
    let t = host.opened();
    assert_eq!(t.lines, vec!["  <Caesar> Hi"]);
}

#[test]
fn close_is_the_close_buttons_control_event() {
    assert_eq!(control_event(2), Some(EE_SCREENS_CL_CLOSE));
    assert_eq!(control_event(0), None);
    assert_eq!(control_event(1), None);
}

#[test]
fn set_texts_replaces_entries() {
    theme::load_test_fonts();
    let mut s = ChatLogDialog::new(Assets::synthetic(), texts_empty());
    assert!(s.texts.lines.is_empty());
    s.set_texts(texts_with_messages());
    assert_eq!(s.texts.lines.len(), 3);
}

// ---- Level 2: Interaction

#[test]
fn close_button_clicks_to_close_message_and_probe_matches() {
    theme::load_test_fonts();
    let s = ChatLogDialog::new(Assets::synthetic(), texts_with_messages());
    let mut ui = simulator(&s);
    ui.find("Previous Messages").expect("title");
    ui.find("  <Caesar> Attack at dawn!").expect("player line");
    ui.click("Close").expect("Close button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::Close]);

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].key, "close");
    assert_eq!(found[0].label, "Close");
    assert_eq!(found[0].bounds, close_button_rect(SIZE));
}

/// A press outside the form's rectangle closes the log (`EE_SCREENS_CL_MOUSE_PRESSED`); one inside it does nothing.
#[test]
fn a_press_outside_the_form_closes_the_log() {
    theme::load_test_fonts();
    let s = ChatLogDialog::new(Assets::synthetic(), texts_with_messages());
    let panel = theme::scale_frac_rect(PANEL_RECT, SIZE);
    let mut ui = simulator(&s);
    // inside the panel, off the close button: the form keeps the press
    let inside = Point::new(panel.x + 20.0, panel.y + panel.height * 0.5);
    ui.point_at(inside);
    ui.simulate(ee_iced::events::click_at(inside));
    // below the panel: outside the form
    let outside = Point::new(SIZE.width * 0.5, panel.y + panel.height + 40.0);
    ui.point_at(outside);
    ui.simulate(ee_iced::events::click_at(outside));
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::PressedOutside]);

    let mut s = s;
    assert_eq!(s.update(Message::PressedOutside), Some(EE_SCREENS_CL_CLOSE));
}

#[test]
fn empty_log_displays_empty_message() {
    theme::load_test_fonts();
    let s = ChatLogDialog::new(Assets::synthetic(), texts_empty());
    let mut ui = simulator(&s);
    ui.find("No chat messages.").expect("empty state message");
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_populated_and_empty() {
    theme::load_test_fonts();
    let populated = {
        let s = ChatLogDialog::new(Assets::synthetic(), texts_with_messages());
        let mut ui = simulator(&s);
        check(&mut ui, "chat_log_populated")
    };
    let empty = {
        let s = ChatLogDialog::new(Assets::synthetic(), texts_empty());
        let mut ui = simulator(&s);
        check(&mut ui, "chat_log_empty")
    };
    assert_ne!(populated, empty);
}

#[test]
fn close_event_matches_toolkit_event_for_control() {
    use crate::screens::chat::is_chat_event;
    use crate::screens::factories::control_event_for;
    let mut s = ChatLogDialog::new(Assets::synthetic(), texts_with_messages());
    let ev = s.update(Message::Close).expect("close event");
    assert_eq!(ev, control_event_for(213, true, false));
    assert!(is_chat_event(ev));
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = ChatLogDialog::new(Assets::synthetic(), texts_with_messages());
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("chat_log", |size| s.view::<Cpu>(size));
}
