//! Unit tests (Levels 1–3) for the iced Splash / Loading Screen (form 23, `splash_screen`).

use super::*;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

struct FakeSplashHost {
    registered_to: Option<String>,
    copyright: Option<String>,
    load_cur: i32,
    load_max: i32,
    load_label: String,
    players: Vec<(String, i32, i32)>,
}

impl SplashUiHost for FakeSplashHost {
    fn label_text(&mut self, control: u32) -> String {
        match control {
            CTL_REGISTERED_TO => self.registered_to.clone().unwrap_or_default(),
            CTL_COPYRIGHT => self.copyright.clone().unwrap_or_default(),
            CTL_LOAD_LABEL => self.load_label.clone(),
            c if (CTL_PLAYER_NAME_BASE..CTL_PLAYER_NAME_BASE + MAX_PLAYERS as u32).contains(&c) => {
                let idx = (c - CTL_PLAYER_NAME_BASE) as usize;
                self.players.get(idx).map_or(String::new(), |(n, _, _)| n.clone())
            }
            _ => String::new(),
        }
    }

    fn is_visible(&mut self, control: u32) -> bool {
        match control {
            CTL_REGISTERED_TO => self.registered_to.is_some(),
            CTL_COPYRIGHT => self.copyright.is_some(),
            c if (CTL_PLAYER_NAME_BASE..CTL_PLAYER_NAME_BASE + MAX_PLAYERS as u32).contains(&c) => {
                ((c - CTL_PLAYER_NAME_BASE) as usize) < self.players.len()
            }
            _ => true,
        }
    }

    fn status_bar(&mut self, control: u32) -> (i32, i32) {
        match control {
            CTL_LOAD_STATUS => (self.load_cur, self.load_max),
            c if (CTL_PLAYER_BAR_BASE..CTL_PLAYER_BAR_BASE + MAX_PLAYERS as u32).contains(&c) => {
                let idx = (c - CTL_PLAYER_BAR_BASE) as usize;
                self.players.get(idx).map_or((0, 100), |&(_, cur, max)| (cur, max))
            }
            _ => (0, 100),
        }
    }

    fn bar_color(&mut self, control: u32) -> [u8; 3] {
        // the players' colours by row (blue, red, green, ...)
        [[0, 0, 255], [255, 0, 0], [0, 255, 0], [255, 255, 0]][(control - CTL_PLAYER_BAR_BASE) as usize % 4]
    }
}

fn single_player_snapshot() -> Snapshot {
    Snapshot {
        registered_to: String::new(),
        copyright: String::new(),
        load_current: 45,
        load_max: 100,
        load_label: "Loading Terrain...".into(),
        players: Vec::new(),
    }
}

fn multiplayer_snapshot() -> Snapshot {
    Snapshot {
        registered_to: "Registered to: Commander".into(),
        copyright: "Empire Earth".into(),
        load_current: 80,
        load_max: 100,
        load_label: "Synchronizing Players...".into(),
        players: vec![
            PlayerProgress { name: "Caesar".into(), color: [0, 0, 255], current: 100, max: 100 },
            PlayerProgress { name: "Napoleon".into(), color: [255, 0, 0], current: 65, max: 100 },
            PlayerProgress { name: "Alexander".into(), color: [0, 255, 0], current: 40, max: 100 },
        ],
    }
}

fn simulator(s: &SplashScreen) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn progress_fraction_clamps_and_handles_zero_max() {
    assert_eq!(progress_fraction(0, 0), 0.0);
    assert_eq!(progress_fraction(50, -10), 0.0);
    assert_eq!(progress_fraction(-5, 100), 0.0);
    assert_eq!(progress_fraction(50, 100), 0.5);
    assert_eq!(progress_fraction(150, 100), 1.0);
}

#[test]
fn snapshot_read_reads_single_and_multiplayer_rows() {
    let mut host = FakeSplashHost {
        registered_to: Some("Reg".into()),
        copyright: Some("Copy".into()),
        load_cur: 75,
        load_max: 100,
        load_label: "Loading Units...".into(),
        players: vec![("Alice".into(), 90, 100), ("Bob".into(), 30, 100)],
    };
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.registered_to, "Reg");
    assert_eq!(snap.copyright, "Copy");
    assert_eq!(snap.load_fraction(), 0.75);
    assert_eq!(snap.load_label, "Loading Units...");
    assert_eq!(snap.players.len(), 2);
    assert_eq!(snap.players[0].name, "Alice");
    assert_eq!(snap.players[0].fraction(), 0.9);
    assert_eq!(snap.players[1].name, "Bob");
    assert_eq!(snap.players[1].fraction(), 0.3);
    assert_eq!((snap.players[0].color, snap.players[1].color), ([0, 0, 255], [255, 0, 0]));
}

#[test]
fn set_snapshot_updates_progress() {
    theme::load_test_fonts();
    let mut s = SplashScreen::new(Assets::synthetic(), single_player_snapshot());
    assert_eq!(s.snapshot().load_current, 45);
    s.set_snapshot(multiplayer_snapshot());
    assert_eq!(s.snapshot().load_current, 80);
    assert_eq!(s.snapshot().players.len(), 3);
}

// ---- Level 2: Interaction & Probe

#[test]
fn splash_renders_label_and_probe_order_matches_toolkit() {
    theme::load_test_fonts();
    let s = SplashScreen::new(Assets::synthetic(), multiplayer_snapshot());
    let mut ui = simulator(&s);
    ui.find("Synchronizing Players...").expect("load label");
    ui.find("Caesar").expect("player 1");
    ui.find("Napoleon").expect("player 2");

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(keys, vec!["load_progress", "load_label"]);
    assert_eq!(found[0].bounds, load_status_rect(SIZE));
    assert_eq!(found[1].bounds, load_label_rect(SIZE));
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_single_player_and_multiplayer() {
    theme::load_test_fonts();
    let sp = {
        let s = SplashScreen::new(Assets::synthetic(), single_player_snapshot());
        let mut ui = simulator(&s);
        check(&mut ui, "splash_single_player")
    };
    let mp = {
        let s = SplashScreen::new(Assets::synthetic(), multiplayer_snapshot());
        let mut ui = simulator(&s);
        check(&mut ui, "splash_multiplayer")
    };
    assert_ne!(sp, mp, "single-player and multiplayer splash screens should render differently");
}

#[test]
fn splash_screen_state_preload_and_snapshot_updates_rendered_probes() {
    theme::load_test_fonts();

    // Hidden registration/copyright lines and hidden player rows are omitted by Snapshot::read.
    let mut hidden_host = FakeSplashHost {
        registered_to: None,
        copyright: None,
        load_cur: 25,
        load_max: 100,
        load_label: "Initializing...".into(),
        players: Vec::new(),
    };
    let initial = Snapshot::read(&mut hidden_host);
    assert!(initial.registered_to.is_empty());
    assert!(initial.copyright.is_empty());
    assert!(initial.players.is_empty());
    assert_eq!(initial.load_fraction(), 0.25);

    let mut s = SplashScreen::new(Assets::synthetic(), initial);
    assert_eq!(s.preload_images().len(), 1, "splash background must be preloaded");

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let before = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    assert_eq!(before.iter().map(|p| p.key).collect::<Vec<_>>(), vec!["load_progress", "load_label"]);
    assert_eq!(before[1].label, "Initializing...");

    // Updating the snapshot refreshes both rendered text and probed widget metadata.
    s.set_snapshot(multiplayer_snapshot());
    let mut ui = simulator(&s);
    ui.find("Registered to: Commander").expect("registered_to line");
    ui.find("Empire Earth").expect("copyright line");
    ui.find("Synchronizing Players...").expect("updated load label");
    ui.find("Alexander").expect("third multiplayer player");

    let after = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    assert_eq!(after.iter().map(|p| p.key).collect::<Vec<_>>(), vec!["load_progress", "load_label"]);
    assert_eq!(after[0].bounds, load_status_rect(SIZE));
    assert_eq!(after[1].bounds, load_label_rect(SIZE));
    assert_eq!(after[1].label, "Synchronizing Players...");
}

#[test]
fn layout_renders_cleanly_at_800x600_and_1920x1080() {
    theme::load_test_fonts();
    for (name, snap, expected_label) in [
        ("splash_single_player", single_player_snapshot(), "Loading Terrain..."),
        ("splash_multiplayer", multiplayer_snapshot(), "Synchronizing Players..."),
    ] {
        let s = SplashScreen::new(Assets::synthetic(), snap);
        crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080(name, |vp| s.view::<Cpu>(vp));

        for viewport in crate::iced_ui::golden::LAYOUT_VIEWPORTS {
            let mut ui: Simulator<'_, Message, Theme, Cpu> =
                Simulator::with_size(Settings::default(), viewport, s.view::<Cpu>(viewport));
            ui.find(expected_label).unwrap_or_else(|e| panic!("{name} @ {viewport:?}: missing label: {e}"));

            let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
            let found = ee_iced::probe::probe(s.view::<Cpu>(viewport), viewport, &mut renderer);
            assert_eq!(found.iter().map(|p| p.key).collect::<Vec<_>>(), vec!["load_progress", "load_label"]);
            assert_eq!(found[0].bounds, load_status_rect(viewport));
            assert_eq!(found[1].bounds, load_label_rect(viewport));
            assert_eq!(found[1].label, expected_label);

            let _snap_img = ui.snapshot(&Theme::Dark).expect("splash snapshot");
        }
    }
}

#[test]
fn fixture_line_names_the_bars_and_the_rows() {
    assert_eq!(fixture_line(&single_player_snapshot()).split(" rows ").nth(1), Some("-\n"));
    let line = fixture_line(&multiplayer_snapshot());
    assert!(line.starts_with("splash load "), "{line}");
    assert!(line.contains(&format!(" players {} ", multiplayer_snapshot().players.len())), "{line}");
    assert!(!line.trim_end().split(" rows ").nth(1).unwrap().contains(' '), "{line}");
}

/// The model's defaults are form 23's rows: the bars' range, the controls shown before the open shows others.
#[test]
fn the_models_defaults_are_the_forms_rows() {
    let db = UiDb::repo();
    for control in [CTL_LOAD_STATUS, CTL_PLAYER_BAR_BASE, CTL_PLAYER_BAR_BASE + 15] {
        assert_eq!(db.control_at(FORM_SPLASH, control).unwrap().range[1], BAR_RANGE, "{control}");
    }
    for control in 0..52 {
        let row = db.control_at(FORM_SPLASH, control).unwrap();
        assert_eq!(shown_by_default(control), row.visible, "{control}");
    }
}

#[test]
fn splash_progress_and_player_rows_live_only_until_the_game_replaces_the_screen() {
    use crate::iced_ui::{nav::Nav, ScreenId};

    let mut nav = Nav::default();
    nav.push(ScreenId::MainMenu, &[]);
    nav.push(ScreenId::Splash, &[]);
    let model = nav.model_of(FORM_SPLASH).unwrap();
    model.set_label(CTL_LOAD_LABEL, b"Loading");
    model.set_bar_value(CTL_LOAD_STATUS, 45);
    for (row, name, colour, progress) in [(0, b"Alice".as_slice(), [0.0, 0.5, 1.0], 92), (1, b"Bob", [1.0; 3], 63)] {
        model.set_label(CTL_PLAYER_NAME_BASE + row, name);
        model.set_display_mode(CTL_PLAYER_NAME_BASE + row, 1);
        model.set_bar_colour(CTL_PLAYER_BAR_BASE + row, colour);
        model.set_bar_value(CTL_PLAYER_BAR_BASE + row, progress);
    }
    let snap = Snapshot::read(model);
    assert_eq!(snap.load_label, "Loading");
    assert_eq!(fixture_line(&snap), "splash load 45/100 players 2 rows Alice:92/100,Bob:63/100\n");
    assert_eq!(snap.players[0].color, [0, 128, 255]);
    assert_eq!(snap.players[1].color, [255; 3]);
    model.set_bar_value(CTL_LOAD_STATUS, -1);
    model.set_bar_value(CTL_PLAYER_BAR_BASE, 101);
    let clamped = Snapshot::read(model);
    assert_eq!((clamped.load_current, clamped.players[0].current), (0, 100));
    assert_eq!(nav.pop(&[]), Some(ScreenId::Splash));
    assert_eq!(nav.merged(&[11]), [12, 11]);
    assert!(nav.model_of(FORM_SPLASH).is_none());

    nav.push(ScreenId::Splash, &[]);
    let fresh = Snapshot::read(nav.model_of(FORM_SPLASH).unwrap());
    assert_eq!(fixture_line(&fresh), "splash load 0/100 players 0 rows -\n");
    assert!(fresh.load_label.is_empty());
}
