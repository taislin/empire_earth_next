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
            PlayerProgress { name: "Caesar".into(), current: 100, max: 100 },
            PlayerProgress { name: "Napoleon".into(), current: 65, max: 100 },
            PlayerProgress { name: "Alexander".into(), current: 40, max: 100 },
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
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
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
