//! Unit, interaction (`iced_test::Simulator`), layout (800x600 & 1920x1080), event-parity, and
//! deterministic `iced_tiny_skia` golden tests for the rebuilt form 11 data-driven HUD (`hud.rs`).

use std::collections::{BTreeMap, BTreeSet};

use ee_iced::hud_widgets::{ButtonClick, MinimapButton, MinimapEvent, UnitIconClick};
use ee_iced::probe::Probed;
use ee_iced::Rgba;
use iced_core::{image, keyboard, mouse, Event, Point, Size};
use iced_test::Simulator;

use super::*;
use crate::iced_ui::golden;

/// Fake [`HudHost`] driving form 11's live backgrounds, controls, status bars, and minimap.
struct FakeHudHost {
    form_size: (f32, f32),
    strings: BTreeMap<u32, String>,
    labels: BTreeMap<u32, String>,
    visible_bgs: BTreeSet<u32>,
    visible_ctls: BTreeSet<u32>,
    status_bars: BTreeMap<u32, (i32, i32)>,
    help_ids: BTreeMap<u32, u32>,
    improvement_help: BTreeMap<u32, String>,
    queue_counts: BTreeMap<u32, i32>,
    portrait: PortraitFace,
    minimap: MinimapSnapshot,
}

impl FakeHudHost {
    fn idle() -> Self {
        let mut strings = BTreeMap::new();
        strings.insert(IDS_HELP_OPTIONS, "Game Menu (F10)".to_owned());
        strings.insert(IDS_HELP_DIPLOMACY, "Diplomacy".to_owned());
        strings.insert(IDS_HELP_CIV_BUILDER, "Tech Tree / Civilization".to_owned());
        strings.insert(IDS_HELP_BRIEFING, "Objectives & Briefing".to_owned());
        strings.insert(IDS_HELP_PREV_MESSAGES, "Previous Messages".to_owned());
        strings.insert(IDS_HELP_CHAT, "Chat (Enter)".to_owned());
        strings.insert(IDS_HELP_CANCEL_MODE, "Cancel (Esc)".to_owned());
        strings.insert(40001, "Idle Citizen (.)".to_owned());
        strings.insert(40002, "Toggle Hidden Units".to_owned());
        strings.insert(40003, "Signal Flare".to_owned());

        let mut labels = BTreeMap::new();
        labels.insert(CTL_FOOD, "200".to_owned());
        labels.insert(CTL_WOOD, "175".to_owned());
        labels.insert(CTL_STONE, "210".to_owned());
        labels.insert(CTL_GOLD, "0".to_owned());
        labels.insert(CTL_IRON, "0".to_owned());
        labels.insert(CTL_POPULATION, "5/250".to_owned());
        labels.insert(CTL_TITLE, "Prehistoric Age".to_owned());

        let db = Form11Db::builtin();
        let visible_bgs: BTreeSet<u32> = db.backgrounds.iter().filter(|b| b.default_visible).map(|b| b.id).collect();

        let mut visible_ctls = BTreeSet::new();
        for ctl in [
            CTL_OPTIONS,
            CTL_DIPLOMACY,
            CTL_CHAT,
            CTL_FOOD,
            CTL_WOOD,
            CTL_STONE,
            CTL_GOLD,
            CTL_IRON,
            CTL_POPULATION,
            CTL_TITLE,
            CTL_MINIMAP,
            CTL_IDLE_CITIZEN,
            CTL_HIDDEN_UNITS,
            CTL_MINIMAP_FLARE,
        ] {
            visible_ctls.insert(ctl);
        }
        for i in 0..CTL_CONTROL_GROUP_COUNT as u32 {
            visible_ctls.insert(CTL_CONTROL_GROUP_FIRST + i);
        }

        let mut help_ids = BTreeMap::new();
        help_ids.insert(CTL_OPTIONS, IDS_HELP_OPTIONS);
        help_ids.insert(CTL_DIPLOMACY, IDS_HELP_DIPLOMACY);
        help_ids.insert(CTL_CIV_BUILDER, IDS_HELP_CIV_BUILDER);
        help_ids.insert(CTL_BRIEFING, IDS_HELP_BRIEFING);
        help_ids.insert(CTL_PREV_MESSAGES, IDS_HELP_PREV_MESSAGES);
        help_ids.insert(CTL_CHAT, IDS_HELP_CHAT);
        help_ids.insert(CTL_CANCEL_UI_MODE, IDS_HELP_CANCEL_MODE);
        help_ids.insert(CTL_IDLE_CITIZEN, 40001);
        help_ids.insert(CTL_HIDDEN_UNITS, 40002);
        help_ids.insert(CTL_MINIMAP_FLARE, 40003);

        // Synthetic 16x16 minimap with explored patch + blue unit dot + camera trapezoid.
        let mut mm_pixels = vec![0u8; 16 * 16 * 4];
        for y in 0..16 {
            for x in 0..16 {
                let dst = (y * 16 + x) * 4;
                let explored = (9..=13).contains(&x) && (9..=13).contains(&y);
                let unit = x == 11 && y == 11;
                let c = if unit {
                    [40, 80, 240, 255]
                } else if explored {
                    [145, 128, 72, 255]
                } else {
                    [0, 0, 0, 255]
                };
                mm_pixels[dst..dst + 4].copy_from_slice(&c);
            }
        }
        let minimap = MinimapSnapshot {
            source: MinimapSource::CpuPixels { width: 16, height: 16, pixels: mm_pixels },
            camera_lines: [
                [0.55, 0.55, 0.85, 0.55],
                [0.85, 0.55, 0.80, 0.85],
                [0.80, 0.85, 0.60, 0.85],
                [0.60, 0.85, 0.55, 0.55],
            ],
            show_camera_lines: true,
            flare: None,
        };

        FakeHudHost {
            form_size: (1024.0, 768.0),
            strings,
            labels,
            visible_bgs,
            visible_ctls,
            status_bars: BTreeMap::new(),
            help_ids,
            improvement_help: BTreeMap::new(),
            queue_counts: BTreeMap::new(),
            portrait: PortraitFace::default(),
            minimap,
        }
    }

    fn with_unit_selected() -> Self {
        let mut h = Self::idle();
        h.visible_bgs.remove(&BG_NO_UNIT_INFO);
        for bg in [BG_UNIT_INFO_TRANSLUCENT, BG_UNIT_INFO_TOP_EDGE, BG_UNIT_INFO_TOP_RIGHT, BG_UNIT_INFO_BOTTOM_RIGHT] {
            h.visible_bgs.insert(bg);
        }
        for ctl in [CTL_CIV_NAME, CTL_UNIT_NAME, CTL_PORTRAIT, CTL_HP_BAR, CTL_SECONDARY_BAR, CTL_CANCEL_UI_MODE] {
            h.visible_ctls.insert(ctl);
        }
        h.labels.insert(CTL_CIV_NAME, "Greek".to_owned());
        h.labels.insert(CTL_UNIT_NAME, "Citizen".to_owned());
        h.status_bars.insert(CTL_HP_BAR, (65, 100));
        h.status_bars.insert(CTL_SECONDARY_BAR, (40, 100));

        for (i, label) in [(0u32, "Build"), (1, "Gather"), (2, "Stop"), (6, "House"), (7, "Barracks")] {
            let ctl = CTL_ACTION_FIRST + i;
            h.visible_ctls.insert(ctl);
            h.labels.insert(ctl, label.to_owned());
            let help_id = 50000 + i;
            h.help_ids.insert(ctl, help_id);
            h.strings.insert(help_id, format!("Command: {label}"));
        }
        h
    }

    /// The capitol selected: its name, hit points and the buildings' commands (no secondary bar: no resources).
    fn with_building_selected() -> Self {
        let mut h = Self::with_unit_selected();
        h.visible_ctls.remove(&CTL_SECONDARY_BAR);
        h.status_bars.remove(&CTL_SECONDARY_BAR);
        h.labels.insert(CTL_UNIT_NAME, "Capitol".to_owned());
        h.status_bars.insert(CTL_HP_BAR, (3000, 3000));
        for i in 0..CTL_ACTION_COUNT as u32 {
            h.visible_ctls.remove(&(CTL_ACTION_FIRST + i));
        }
        for (i, label) in [(0u32, "Citizen"), (1, "Set Gather Point"), (2, "Ungarrison")] {
            let ctl = CTL_ACTION_FIRST + i;
            h.visible_ctls.insert(ctl);
            h.labels.insert(ctl, label.to_owned());
        }
        h
    }
}

impl HudHost for FakeHudHost {
    fn form_size(&mut self) -> (f32, f32) {
        self.form_size
    }

    fn background_state(&mut self, def: &BgDef) -> Option<(bool, [f32; 4])> {
        let (w, h) = self.form_size;
        let r = [def.rect_frac[0] * w, def.rect_frac[1] * h, def.rect_frac[2] * w, def.rect_frac[3] * h];
        Some((self.visible_bgs.contains(&def.id), r))
    }

    fn string(&mut self, id: u32) -> String {
        self.strings.get(&id).cloned().unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        assert_ne!(control, CTL_PORTRAIT, "the portrait has no label");
        self.labels.get(&control).cloned().unwrap_or_default()
    }

    fn player_color(&self, control: u32) -> Option<[f32; 3]> {
        (control == 14).then_some([0.2, 0.3, 0.4])
    }

    fn is_visible(&mut self, control: &ControlDef) -> bool {
        self.visible_ctls.contains(&control.index)
    }

    fn control_rect(&mut self, def: &ControlDef) -> Option<[f32; 4]> {
        let (w, h) = self.form_size;
        Some([def.rect_frac[0] * w, def.rect_frac[1] * h, def.rect_frac[2] * w, def.rect_frac[3] * h])
    }

    fn status_bar(&mut self, control: u32) -> Option<(i32, i32)> {
        if !self.visible_ctls.contains(&control) {
            return None;
        }
        self.status_bars.get(&control).copied()
    }

    fn improvement_help(&mut self, ctl: &ControlDef) -> Option<String> {
        self.improvement_help.get(&ctl.index).cloned()
    }

    fn control_help_id(&mut self, control: u32) -> u32 {
        self.help_ids.get(&control).copied().unwrap_or(0)
    }

    fn minimap(&mut self, _rect_w: f32, _rect_h: f32) -> MinimapSnapshot {
        self.minimap.clone()
    }

    fn portrait(&mut self, _width: f32) -> PortraitFace {
        self.portrait
    }

    fn command_face(&mut self, control: u32) -> CommandFace {
        CommandFace { queue_count: self.queue_counts.get(&control).copied().unwrap_or(0), ..Default::default() }
    }
}

fn sim_of(screen: &HudScreen, size: Size) -> Simulator<'_, Message, iced_core::Theme, iced_tiny_skia::Renderer> {
    Simulator::with_size(iced_core::Settings::default(), size, screen.view(size))
}

fn collect_probes(screen: &HudScreen, size: Size) -> Vec<Probed> {
    let mut renderer = iced_tiny_skia::Renderer::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    ee_iced::probe::probe(screen.view::<iced_tiny_skia::Renderer>(size), size, &mut renderer)
}

fn click_key(screen: &HudScreen, size: Size, key: &str) -> Vec<Message> {
    let probed = collect_probes(screen, size);
    let target = probed.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("probe key {key:?} not found"));
    let p = target.bounds.center();
    let mut sim = sim_of(screen, size);
    sim.point_at(p);
    sim.simulate(ee_iced::events::click_at(p));
    sim.into_messages().collect()
}

// =====================================================================================================================
// Level 1: Logic, Sprite Cutting, Minimap Seam, Snapshot, Event Parity, World Pass-Through & Multi-Resolution Layout
// =====================================================================================================================

#[test]
fn sprite_cut_handles_normal_and_flipped_uv_rects() {
    // 4x2 image where pixel (x, y) has R = x*60, G = y*120.
    let mut pixels = Vec::new();
    for y in 0..2u8 {
        for x in 0..4u8 {
            pixels.extend_from_slice(&[x * 60, y * 120, 0, 255]);
        }
    }
    let tex = Rgba { width: 4, height: 2, pixels };

    let normal = cut_sprite(&tex, [0, 0, 4, 2]);
    assert_eq!((normal.width, normal.height), (4, 2));
    assert_eq!(normal.pixels[0], 0);
    assert_eq!(normal.pixels[12], 180);

    // Horizontal flip (`left > right`, as in `dbuiback.csv` `(199,70,-1,140)` -> `0..199` mirrored).
    let flipped_h = cut_sprite(&tex, [3, 0, -1, 2]);
    assert_eq!((flipped_h.width, flipped_h.height), (3, 2));
    assert_eq!(flipped_h.pixels[0], 120);
    assert_eq!(flipped_h.pixels[8], 0);

    // Horizontal + vertical flip (as in control group pressed `(40,40,0,0)`).
    let flipped_hv = cut_sprite(&tex, [4, 2, 0, 0]);
    assert_eq!((flipped_hv.width, flipped_hv.height), (4, 2));
    assert_eq!((flipped_hv.pixels[0], flipped_hv.pixels[1]), (180, 120));
}

#[test]
fn normalize_texture_stem_strips_dir_and_extension() {
    assert_eq!(normalize_texture_stem(r"textures\ingamebackground_01a"), "ingamebackground_01a");
    assert_eq!(normalize_texture_stem(r"textures\topbuttons.sst"), "topbuttons");
    assert_eq!(normalize_texture_stem(r"textures\but_cancel input.sst"), "but_cancel input");
    assert_eq!(normalize_texture_stem(r"textures/MGBevels.SST"), "mgbevels");
}

#[test]
fn minimap_source_seam_supports_empty_cpu_and_gpu_texture() {
    assert!(MinimapSource::Empty.to_handle().is_none());

    let cpu = MinimapSource::CpuPixels { width: 2, height: 2, pixels: vec![255; 16] };
    assert!(cpu.to_handle().is_some());

    // Malformed CPU pixel length safely returns None rather than panicking.
    let bad_cpu = MinimapSource::CpuPixels { width: 2, height: 2, pixels: vec![0; 4] };
    assert!(bad_cpu.to_handle().is_none());

    let gpu_handle = image::Handle::from_rgba(2, 2, vec![128; 16]);
    let gpu = MinimapSource::GpuTexture(gpu_handle);
    assert!(gpu.to_handle().is_some());
}

#[test]
fn snapshot_read_idle_and_unit_selected_mirror_form11() {
    let mut idle_host = FakeHudHost::idle();
    let idle = Snapshot::read(&mut idle_host);
    // Backgrounds are in draw priority order; unit info panel is hidden when idle.
    assert!(idle.backgrounds.iter().any(|b| b.id == BG_TOP_BAR_TILEABLE));
    assert!(idle.backgrounds.iter().any(|b| b.id == BG_RESOURCE_BAR));
    assert!(idle.backgrounds.iter().any(|b| b.id == BG_NO_UNIT_INFO));
    assert!(!idle.backgrounds.iter().any(|b| b.id == BG_UNIT_INFO_TRANSLUCENT));
    // Resource & epoch readouts present.
    assert_eq!(idle.controls.iter().find(|c| c.index == CTL_FOOD).map(|c| c.text.as_str()), Some("200"));
    assert_eq!(idle.controls.iter().find(|c| c.index == CTL_TITLE).map(|c| c.text.as_str()), Some("Prehistoric Age"));
    assert!(idle.minimap.show_camera_lines);
    assert!(matches!(idle.minimap.source, MinimapSource::CpuPixels { width: 16, height: 16, .. }));

    let mut sel_host = FakeHudHost::with_unit_selected();
    let sel = Snapshot::read(&mut sel_host);
    assert!(sel.backgrounds.iter().any(|b| b.id == BG_UNIT_INFO_TRANSLUCENT));
    assert!(!sel.backgrounds.iter().any(|b| b.id == BG_NO_UNIT_INFO));
    assert_eq!(sel.controls.iter().find(|c| c.index == CTL_UNIT_NAME).map(|c| c.text.as_str()), Some("Citizen"));
    assert_eq!(sel.controls.iter().find(|c| c.index == CTL_HP_BAR).and_then(|c| c.status), Some((65, 100)));
    assert_eq!(sel.controls.iter().find(|c| c.index == CTL_ACTION_FIRST).map(|c| c.text.as_str()), Some("Build"));
    assert!(sel.controls.iter().any(|c| c.index == CTL_CANCEL_UI_MODE));
}

#[test]
fn update_dispatches_all_controls_and_matches_toolkit_event_table() {
    let mut host = FakeHudHost::with_unit_selected();
    let mut screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));

    // Verify every button with a dedicated toolkit event matches the toolkit's event constants.
    let expected_events: &[(u32, Action)] = &[
        (CTL_OPTIONS, Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_OPTIONS)),
        (CTL_DIPLOMACY, Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_DIPLOMACY)),
        (CTL_CIV_BUILDER, Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_CIV_BUILDER)),
        (CTL_GAME_CLOCK, Action::MainGameEvent(EE_SCREENS_MG_TOGGLE_CLOCK)),
        (CTL_BRIEFING, Action::OptionsEvent(EE_SCREENS_GO_DISPLAY_INTRO)),
        (CTL_PREV_MESSAGES, Action::MainGameEvent(EE_SCREENS_MG_PREVIOUS_MESSAGES)),
        (CTL_CHAT, Action::MainGameEvent(EE_SCREENS_MG_DISPLAY_CHAT)),
        (CTL_HIDDEN_UNITS, Action::MainGameEvent(EE_SCREENS_MG_TOGGLE_HIDDEN)),
        (CTL_MINIMAP_FLARE, Action::MainGameEvent(EE_SCREENS_MG_FLARE)),
        (CTL_CANCEL_UI_MODE, Action::MainGameEvent(EE_SCREENS_MG_CANCEL_UI_MODE)),
        (CTL_IDLE_CITIZEN, Action::SelectIdle { unit: IdleUnit::Citizen, shift: false }),
        (CTL_ACTION_FIRST, Action::Command { control: CTL_ACTION_FIRST, right_button: false, shift: false }),
        (CTL_ACTION_FIRST + 8, Action::Command { control: CTL_ACTION_FIRST + 8, right_button: false, shift: false }),
        (CTL_CONTROL_GROUP_FIRST, Action::SavedGroup { group: 0, click: ButtonClick::default() }),
        (CTL_CONTROL_GROUP_FIRST + 9, Action::SavedGroup { group: 9, click: ButtonClick::default() }),
    ];
    for &(ctl, ref expected) in expected_events {
        assert_eq!(
            screen.update(Message::ControlClicked(ctl, ButtonClick::default())),
            Some(expected.clone()),
            "control {ctl}"
        );
    }
}

#[test]
fn hit_rects_pass_through_transparent_center_viewport_at_800x600_and_1920x1080() {
    for viewport in [Size::new(800.0, 600.0), Size::new(1024.0, 768.0), Size::new(1920.0, 1080.0)] {
        let mut host = FakeHudHost::idle();
        // Turn on floating chat lines and win/lose banner: they must STILL pass clicks through to the 3D world!
        host.visible_ctls.insert(CTL_WIN_LOSE);
        host.visible_ctls.insert(CTL_CHAT_LINE_FIRST);
        host.labels.insert(CTL_WIN_LOSE, "Victory!".to_owned());
        host.labels.insert(CTL_CHAT_LINE_FIRST, "Player 1: hello".to_owned());

        let screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));
        let rects = screen.hit_rects(viewport);

        // Center 3D world & upper-left chat region stay transparent to mouse clicks.
        assert!(!is_point_in_rects(Point::new(viewport.width * 0.5, viewport.height * 0.5), &rects));
        assert!(!is_point_in_rects(Point::new(viewport.width * 0.25, viewport.height * 0.4), &rects));
        assert!(!is_point_in_rects(Point::new(viewport.width * 0.10, viewport.height * 0.05), &rects));
        // HUD panels capture clicks.
        assert!(is_point_in_rects(Point::new(viewport.width * 0.5, viewport.height * 0.014), &rects)); // top bar
        assert!(is_point_in_rects(Point::new(viewport.width * 0.5, viewport.height * 0.92), &rects)); // resource bar
        assert!(is_point_in_rects(Point::new(viewport.width * 0.92, viewport.height * 0.85), &rects)); // minimap
        assert!(is_point_in_rects(Point::new(viewport.width * 0.5, viewport.height * 0.97), &rects)); // bottom strip
                                                                                                      // Unit-info area is free when no unit is selected.
        assert!(!is_point_in_rects(Point::new(viewport.width * 0.08, viewport.height * 0.80), &rects));

        // Selecting a unit adds the unit-info & command-card hit rects, while center world stays free.
        let mut sel_host = FakeHudHost::with_unit_selected();
        let sel_screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut sel_host));
        let sel_rects = sel_screen.hit_rects(viewport);
        assert!(is_point_in_rects(Point::new(viewport.width * 0.08, viewport.height * 0.80), &sel_rects));
        assert!(is_point_in_rects(Point::new(viewport.width * 0.24, viewport.height * 0.88), &sel_rects));
        assert!(!is_point_in_rects(Point::new(viewport.width * 0.5, viewport.height * 0.5), &sel_rects));
    }
}

#[test]
fn layout_bounds_fit_viewport_at_800x600_and_1920x1080() {
    let mut host = FakeHudHost::with_unit_selected();
    host.visible_ctls.insert(CTL_CIV_BUILDER);
    host.visible_ctls.insert(CTL_BRIEFING);
    host.visible_ctls.insert(CTL_PREV_MESSAGES);
    let screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));

    for viewport in [Size::new(800.0, 600.0), Size::new(1920.0, 1080.0)] {
        let probed = collect_probes(&screen, viewport);
        assert!(!probed.is_empty());
        for p in &probed {
            assert!(
                p.bounds.x >= 0.0 && p.bounds.y >= 0.0,
                "{} out of top-left at {viewport:?}: {:?}",
                p.key,
                p.bounds
            );
            assert!(
                p.bounds.x + p.bounds.width <= viewport.width + 1.0
                    && p.bounds.y + p.bounds.height <= viewport.height + 1.0,
                "{} overflows at {viewport:?}: {:?}",
                p.key,
                p.bounds
            );
        }
    }
}

// =====================================================================================================================
// Level 2: iced_test::Simulator Interaction & Probe Verification
// =====================================================================================================================

#[test]
fn simulator_clicks_top_bar_and_quick_buttons() {
    let mut host = FakeHudHost::idle();
    host.visible_ctls.insert(CTL_CIV_BUILDER);
    host.visible_ctls.insert(CTL_BRIEFING);
    host.visible_ctls.insert(CTL_PREV_MESSAGES);
    let screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));
    let size = DESIGN;

    for (key, ctl) in [
        ("hud_options", CTL_OPTIONS),
        ("hud_diplomacy", CTL_DIPLOMACY),
        ("hud_civ_builder", CTL_CIV_BUILDER),
        ("hud_briefing", CTL_BRIEFING),
        ("hud_prev_messages", CTL_PREV_MESSAGES),
        ("hud_chat", CTL_CHAT),
        ("hud_idle_citizen", CTL_IDLE_CITIZEN),
        ("hud_hidden_units", CTL_HIDDEN_UNITS),
        ("hud_flare", CTL_MINIMAP_FLARE),
    ] {
        let msgs = click_key(&screen, size, key);
        assert!(msgs.contains(&Message::ControlClicked(ctl, ButtonClick::default())), "key {key} emitted {msgs:?}");
    }
}

#[test]
fn simulator_clicks_command_card_cancel_and_control_groups() {
    let mut host = FakeHudHost::with_unit_selected();
    let screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));
    let size = DESIGN;

    for (key, ctl) in [
        ("hud_cmd_1", CTL_ACTION_FIRST),
        ("hud_cmd_2", CTL_ACTION_FIRST + 1),
        ("hud_cmd_7", CTL_ACTION_FIRST + 6),
        ("hud_cancel_mode", CTL_CANCEL_UI_MODE),
        ("hud_grp_1", CTL_CONTROL_GROUP_FIRST),
        ("hud_grp_10", CTL_CONTROL_GROUP_FIRST + 9),
    ] {
        let msgs = click_key(&screen, size, key);
        assert!(msgs.contains(&Message::ControlClicked(ctl, ButtonClick::default())), "key {key} emitted {msgs:?}");
    }
}

#[test]
fn simulator_hover_renders_and_clears_the_help_strip() {
    theme::load_test_fonts();
    let mut host = FakeHudHost::idle();
    let mut screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));
    let p = collect_probes(&screen, DESIGN).into_iter().find(|p| p.key == "hud_diplomacy").unwrap().bounds.center();
    let initial = render_screen_rgba(&screen);
    let mut sim = sim_of(&screen, DESIGN);
    sim.point_at(p);
    sim.simulate([Event::Mouse(mouse::Event::CursorMoved { position: p })]);
    assert!(sim.into_messages().next().is_none(), "hover should not dispatch a command");
    screen.set_pointer(p, true, DESIGN, 10);
    assert!(render_screen_rgba(&screen) == initial);
    screen.set_pointer(p, true, DESIGN, 11);
    assert_eq!(screen.button_help.as_ref().unwrap().text, "Diplomacy");
    let hovered = render_screen_rgba(&screen);
    let bottom = initial.len() - DESIGN.width as usize * 4 * 16;
    assert!(hovered[bottom..] != initial[bottom..]);
    screen.set_pointer(Point::new(400.0, 300.0), true, DESIGN, 12);
    assert!(screen.button_help.is_none());
    assert!(render_screen_rgba(&screen) == initial);
}

// =====================================================================================================================
// Level 3: Deterministic iced_tiny_skia Pixel Goldens
// =====================================================================================================================

#[test]
fn pixels_idle_selected_and_topbar_states() {
    theme::load_test_fonts();
    let assets = Assets::synthetic();
    let size = DESIGN;

    let mut idle_host = FakeHudHost::idle();
    let idle_screen = HudScreen::new(assets.clone(), Snapshot::read(&mut idle_host));
    let mut idle_sim = sim_of(&idle_screen, size);
    golden::check(&mut idle_sim, "hud_idle");

    let mut sel_host = FakeHudHost::with_unit_selected();
    let sel_screen = HudScreen::new(assets.clone(), Snapshot::read(&mut sel_host));
    let mut sel_sim = sim_of(&sel_screen, size);
    golden::check(&mut sel_sim, "hud_selected");

    // The widget owns the press between frames, without a second snapshot from the host.
    let probes = collect_probes(&sel_screen, size);
    let p = probes.iter().find(|p| p.key == "hud_grp_1").unwrap().bounds.center();
    sel_sim.point_at(p);
    sel_sim.simulate([Event::Mouse(mouse::Event::CursorMoved { position: p })]);
    golden::check(&mut sel_sim, "hud_selected");
    sel_sim.simulate([Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))]);
    let pressed = sel_sim.snapshot(&iced_core::Theme::Dark).unwrap();
    assert!(!pressed.matches_hash(concat!(env!("CARGO_MANIFEST_DIR"), "/snapshots/hud_selected")).unwrap());
    sel_sim.simulate([Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))]);
    golden::check(&mut sel_sim, "hud_selected");

    let mut top_host = FakeHudHost::idle();
    top_host.visible_ctls.insert(CTL_CIV_BUILDER);
    top_host.visible_ctls.insert(CTL_BRIEFING);
    top_host.visible_ctls.insert(CTL_PREV_MESSAGES);
    top_host.visible_ctls.insert(CTL_GAME_CLOCK);
    top_host.visible_ctls.insert(CTL_WIN_LOSE);
    top_host.visible_ctls.insert(CTL_CHAT_LINE_FIRST);
    top_host.labels.insert(CTL_GAME_CLOCK, "05:30".to_owned());
    top_host.labels.insert(CTL_WIN_LOSE, "Victory!".to_owned());
    top_host.labels.insert(CTL_CHAT_LINE_FIRST, "Ally: Attack now!".to_owned());
    let top_screen = HudScreen::new(assets, Snapshot::read(&mut top_host));
    let mut top_sim = sim_of(&top_screen, size);
    golden::check(&mut top_sim, "hud_topbar_chat");
}

#[test]
fn r38_gpu_minimap_seam_overrides_and_falls_back() {
    let mut host = FakeHudHost::idle();
    let mut screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));

    // Initially using CPU fallback (`classic` / headless).
    assert_eq!(screen.gpu_minimap_revision(), 0);
    assert!(matches!(screen.active_minimap().source, MinimapSource::CpuPixels { .. }));
    assert!(screen.active_minimap().show_camera_lines);

    // Install R3.8 GPU-composited minimap readback (`render.engine == wgpu`).
    let gpu_rgba = vec![0x44u8; 32 * 32 * 4];
    let lines = [[0.1, 0.1, 0.9, 0.1], [0.9, 0.1, 0.8, 0.9], [0.8, 0.9, 0.2, 0.9], [0.2, 0.9, 0.1, 0.1]];
    let gpu_snap = MinimapSnapshot::from_gpu_readback(32, 32, gpu_rgba, lines, true);
    assert!(matches!(gpu_snap.source, MinimapSource::GpuTexture(_)));
    assert!(!gpu_snap.show_camera_lines, "GPU shader already composited camera lines");

    screen.set_gpu_minimap(0xDEAD_BEEF, gpu_snap);
    assert_eq!(screen.gpu_minimap_revision(), 0xDEAD_BEEF);
    assert!(matches!(screen.active_minimap().source, MinimapSource::GpuTexture(_)));

    // Renders cleanly through Simulator with GpuTexture active.
    {
        let mut sim = sim_of(&screen, DESIGN);
        let _ = sim.snapshot(&iced_core::Theme::Dark);
    }

    // Clearing GPU override restores CPU fallback cleanly.
    screen.clear_gpu_minimap();
    assert_eq!(screen.gpu_minimap_revision(), 0);
    assert!(matches!(screen.active_minimap().source, MinimapSource::CpuPixels { .. }));
}

#[test]
fn unit_selected_detail_status_bar_and_icon_bar_render() {
    let mut host = FakeHudHost::with_unit_selected();
    let mut snap = Snapshot::read(&mut host);
    // Attach detailed status bar + unit icon bar slots and verify clean layout/rendering.
    if let Some(hp) = snap.controls.iter_mut().find(|c| c.index == CTL_HP_BAR) {
        hp.status_detail = Some(StatusBarDetail {
            cur: 65,
            max: 65,
            value_top: "+ 0".to_owned(),
            value_bottom: "65/65".to_owned(),
            icon_index: Some(0),
            color_code: 3,
            enabled: false,
        });
    }
    snap.unit_icon_bar = UnitIconBarSnapshot {
        icon_w: 36.0,
        icon_h: 36.0,
        spacing: 1.0,
        slots: vec![
            LiveUnitIcon { button_id: 0, health: 1.0, marked: false },
            LiveUnitIcon { button_id: 0, health: 0.5, marked: true },
        ],
    };
    let screen = HudScreen::new(Assets::synthetic(), snap);
    let mut sim = sim_of(&screen, DESIGN);
    let _ = sim.snapshot(&iced_core::Theme::Dark);
}

#[test]
fn simulator_minimap_left_click_drag_and_right_click_capture_the_view_layout() {
    let mut host = FakeHudHost::idle();
    let mut screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));
    let size = DESIGN;
    let probed = collect_probes(&screen, size);
    let mm = probed.iter().find(|p| p.key == "hud_minimap").expect("hud_minimap probe");

    // Left-click at (25%, 75%) of minimap -> camera jump action with matching normalized coords.
    let p_left = Point::new(mm.bounds.x + mm.bounds.width * 0.25, mm.bounds.y + mm.bounds.height * 0.75);
    let p_drag = Point::new(mm.bounds.x + mm.bounds.width * 0.75, mm.bounds.y + mm.bounds.height * 0.50);
    let mut sim = sim_of(&screen, size);
    sim.point_at(p_left);
    sim.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: p_left }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::CursorMoved { position: p_drag }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    let msgs: Vec<_> = sim.into_messages().collect();
    let actions: Vec<_> = msgs.into_iter().filter_map(|m| screen.update(m)).collect();
    assert!(
        actions.iter().any(|a| matches!(
            a,
            Action::Minimap { event: MinimapEvent { button: MinimapButton::Left, drag: false, u, v, .. }, .. }
                if (*u - 0.25).abs() < 0.05 && (*v - 0.75).abs() < 0.05
        )),
        "expected left-click Action::Minimap, got {actions:?}"
    );
    assert!(
        actions.iter().any(|a| matches!(
            a,
            Action::Minimap { event: MinimapEvent { button: MinimapButton::Left, drag: true, u, v, .. }, .. }
                if (*u - 0.75).abs() < 0.05 && (*v - 0.50).abs() < 0.05
        )),
        "expected left-drag Action::Minimap, got {actions:?}"
    );

    // Right-click at center of minimap with Shift held -> minimap order action.
    let p_right = mm.bounds.center();
    let mut sim = sim_of(&screen, size);
    sim.point_at(p_right);
    sim.simulate([
        Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
        Event::Mouse(mouse::Event::CursorMoved { position: p_right }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
    ]);
    let msgs: Vec<_> = sim.into_messages().collect();
    let actions: Vec<_> = msgs.into_iter().filter_map(|m| screen.update(m)).collect();
    assert!(
        actions.iter().any(|a| matches!(
            a,
            Action::Minimap { event: MinimapEvent { button: MinimapButton::Right, drag: false, shift: true, u, v, .. }, .. }
                if (*u - 0.5).abs() < 0.05 && (*v - 0.5).abs() < 0.05
        )),
        "expected right-click Action::Minimap, got {actions:?}"
    );
}

#[test]
fn simulator_unit_icon_bar_clicks_reach_toolkit_action() {
    let mut host = FakeHudHost::with_unit_selected();
    host.visible_ctls.insert(CTL_UNIT_ICON_BAR);
    let mut db = Form11Db::builtin();
    db.controls.push(ControlDef {
        index: CTL_UNIT_ICON_BAR,
        role: ControlRole::UnitIconBar,
        rect_frac: [0.01, 0.945, 0.48, 0.995],
        normal: None,
        pressed: None,
        backdrop: None,
        border_width: 0.0,
        font: None,
        text_color: [255, 255, 255, 255],
        align: TextAlign::Left,
        group: 0,
        default_visible: false,
        help_id: 0,
        fit_text: false,
        blocks_world_clicks: true,
    });
    let mut assets = Assets::synthetic();
    assets.db = db.clone();
    let mut snap = Snapshot::read_with_db(&mut host, &db);
    snap.unit_icon_bar = UnitIconBarSnapshot {
        icon_w: 36.0,
        icon_h: 36.0,
        spacing: 1.0,
        slots: vec![
            LiveUnitIcon { button_id: 1, health: 1.0, marked: false },
            LiveUnitIcon { button_id: 2, health: 0.5, marked: false },
            LiveUnitIcon { button_id: 3, health: 0.25, marked: true },
        ],
    };
    let mut screen = HudScreen::new(assets, snap);
    let size = DESIGN;
    let probed = collect_probes(&screen, size);
    let bar = probed.iter().find(|p| p.key == "hud_unit_icon_bar").expect("hud_unit_icon_bar probe");

    // Left-click slot 1 (step = 37px -> center at x + 37 + 18 = x + 55).
    let p_slot1 = Point::new(bar.bounds.x + 55.0, bar.bounds.center_y());
    let mut sim = sim_of(&screen, size);
    sim.point_at(p_slot1);
    sim.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: p_slot1 }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    let actions: Vec<_> = sim.into_messages().filter_map(|m| screen.update(m)).collect();
    assert_eq!(
        actions,
        vec![Action::UnitIconClick(UnitIconClick { slot: 1, right_button: false, shift: false, ctrl: false })]
    );

    // Releasing Shift without moving the pointer finalizes the collection exactly once.
    let mut sim = sim_of(&screen, size);
    sim.point_at(p_slot1);
    sim.simulate([
        Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::empty())),
        Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::CTRL)),
    ]);
    let actions: Vec<_> = sim.into_messages().filter_map(|m| screen.update(m)).collect();
    assert_eq!(
        actions,
        vec![
            Action::UnitIconClick(UnitIconClick { slot: 1, right_button: false, shift: true, ctrl: false }),
            Action::FinishIconSelection
        ]
    );

    // Right-click slot 2 with Ctrl held.
    let p_slot2 = Point::new(bar.bounds.x + 92.0, bar.bounds.center_y());
    let mut sim = sim_of(&screen, size);
    sim.point_at(p_slot2);
    sim.simulate([
        Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::CTRL)),
        Event::Mouse(mouse::Event::CursorMoved { position: p_slot2 }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
    ]);
    let actions: Vec<_> = sim.into_messages().filter_map(|m| screen.update(m)).collect();
    assert_eq!(
        actions,
        vec![Action::UnitIconClick(UnitIconClick { slot: 2, right_button: true, shift: false, ctrl: true })]
    );
}

#[test]
fn simulator_sprite_button_right_click_and_shift_click_reach_toolkit_action() {
    let mut host = FakeHudHost::with_unit_selected();
    let mut screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));
    let size = DESIGN;
    let probed = collect_probes(&screen, size);
    let cmd1 = probed.iter().find(|p| p.key == "hud_cmd_1").expect("hud_cmd_1 probe");
    let p = cmd1.bounds.center();

    // Right-click on train/command button -> dequeue (`right_button: true`).
    let mut sim = sim_of(&screen, size);
    sim.point_at(p);
    sim.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: p }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
    ]);
    let actions: Vec<_> = sim.into_messages().filter_map(|m| screen.update(m)).collect();
    assert_eq!(actions, vec![Action::Command { control: CTL_ACTION_FIRST, right_button: true, shift: false }]);

    // Shift+left-click on train/command button -> +5 queue (`shift: true`).
    let mut sim = sim_of(&screen, size);
    sim.point_at(p);
    sim.simulate([
        Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
        Event::Mouse(mouse::Event::CursorMoved { position: p }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    let actions: Vec<_> = sim.into_messages().filter_map(|m| screen.update(m)).collect();
    assert_eq!(actions, vec![Action::Command { control: CTL_ACTION_FIRST, right_button: false, shift: true }]);

    // Shift+right-click -> dequeue 5 (`right_button: true, shift: true`).
    let mut sim = sim_of(&screen, size);
    sim.point_at(p);
    sim.simulate([
        Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
        Event::Mouse(mouse::Event::CursorMoved { position: p }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
    ]);
    let actions: Vec<_> = sim.into_messages().filter_map(|m| screen.update(m)).collect();
    assert_eq!(actions, vec![Action::Command { control: CTL_ACTION_FIRST, right_button: true, shift: true }]);
}

#[test]
fn form11_db_fails_loudly_on_missing_or_corrupt_csv_tables() {
    // Missing directory fails loudly (no silent fallback to builtin).
    assert!(Form11Db::load_from_root(Path::new("/nonexistent/ee_form11_db")).is_err());

    // Corrupt CSV (unterminated quote) fails loudly via `ee_data::text::parse_csv`.
    let bad_csv = b"#eedata 1\n#table dbuiback\nmFormID,mBackgroundID\n\"unterminated";
    assert!(Form11Db::parse_bytes(bad_csv, bad_csv).is_err());

    // Valid `#eedata` CSV with quoted fields parses cleanly via `ee_data::text::parse_csv`.
    let back_csv = b"#eedata 1\n#table dbuiback\nmFormID,mBackgroundID,mDrawPriority,mBackgroundType,mLeftOffset,mTopOffset,mRightOffset,mBottomOffset,mVisible,mRed,mGreen,mBlue,mOpacity\nscott_main_game_form,101,1,101,0.0,0.0,1.0,0.1,1,10,20,30,0.5\n";
    let ctl_csv = b"#eedata 1\n#table dbuicontrols\nmFormID,mFormIndex,mControlType,mLeftOffset,mTopOffset,mRightOffset,mBottomOffset,mNormalFileName,mPressedFileName,mBackgroundOpacity,mBorderThickness,mFontTableIndex,mTextForegroundRed,mTextForegroundGreen,mTextForegroundBlue,mTextAlignment\nscott_main_game_form,26,1001,0.8,0.7,1.0,0.95,,,0,0,Arial12,255,255,255,0\n";
    let db = Form11Db::parse_bytes(back_csv, ctl_csv).expect("valid eedata csv");
    assert_eq!(db.backgrounds.len(), 1);
    assert_eq!(db.controls.len(), 1);
    assert_eq!(db.controls[0].index, CTL_MINIMAP);
}

#[test]
fn hovered_improvements_replace_static_help_and_restore_it_after_the_pointer_moves() {
    let db = Form11Db::parse_bytes(
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuiback.csv")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuicontrols.csv")),
    )
    .unwrap();
    let mut host = FakeHudHost::with_unit_selected();
    for index in [CTL_HP_BAR, CTL_UPGRADE_FIRST] {
        assert!(!crate::iced_ui::creates_toolkit_control(FORM_MAIN_GAME, index));
        host.visible_ctls.insert(index);
        host.help_ids.insert(index, IDS_HELP_CHAT);
        host.improvement_help.insert(index, "+ 25".into());
        let help = |host: &mut FakeHudHost| {
            Snapshot::read_with_db(host, &db).controls.into_iter().find(|ctl| ctl.index == index).unwrap().help
        };
        assert_eq!(help(&mut host), "+ 25");
        host.improvement_help.remove(&index);
        assert_eq!(help(&mut host), "Chat (Enter)");
    }
}

#[test]
fn help_uses_the_database_string_unless_a_writer_overrides_it() {
    let db = Form11Db::parse_bytes(
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuiback.csv")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuicontrols.csv")),
    )
    .unwrap();
    let mut host = FakeHudHost::idle();
    let help = |host: &mut FakeHudHost| {
        Snapshot::read_with_db(host, &db).controls.into_iter().find(|c| c.index == CTL_DIPLOMACY).unwrap().help
    };
    host.help_ids.clear();
    assert_eq!(help(&mut host), "Diplomacy");
    host.help_ids.insert(CTL_DIPLOMACY, IDS_HELP_CHAT);
    assert_eq!(help(&mut host), "Chat (Enter)");
}

#[test]
fn top_bar_events_match_toolkit_event_for_control() {
    use crate::screens::factories::control_event_for;
    use crate::screens::main_game::is_main_game_event;
    for (ctl_ev, expected) in [
        (23, crate::screens::main_game::EE_SCREENS_MG_DISPLAY_DIPLOMACY),
        (24, crate::screens::main_game::EE_SCREENS_MG_DISPLAY_CIV_BUILDER),
        (25, crate::screens::main_game::EE_SCREENS_MG_DISPLAY_CHAT),
        (26, crate::screens::main_game::EE_SCREENS_MG_DISPLAY_OPTIONS),
        (204, crate::screens::main_game::EE_SCREENS_MG_FLARE),
        (249, crate::screens::main_game::EE_SCREENS_MG_PREVIOUS_MESSAGES),
    ] {
        let ev = control_event_for(ctl_ev, true, false);
        assert_eq!(ev, expected, "control event {ctl_ev}");
        assert!(is_main_game_event(ev), "control event {ctl_ev} -> {ev:#x}");
    }
}

#[test]
fn command_click_uses_captured_shift_and_hit_test() {
    use crate::screens::status_button::{
        self, ButtonHost, EE_SCREENS_SB_OP_CAN_PRODUCE, EE_SCREENS_SB_OP_CLASS_LAND_BUILDING,
        EE_SCREENS_SB_OP_CLASS_PRESENT, EE_SCREENS_SB_OP_IS_COMMAND, EE_SCREENS_SB_OP_MOUSE_INSIDE,
        EE_SCREENS_SB_OP_NODE_CLASS, EE_SCREENS_SB_OP_NODE_KIND, EE_SCREENS_SB_OP_RELEASE_MOUSE, EE_SCREENS_SB_OP_SEND,
        EE_SCREENS_SB_OP_SHIFT, EE_SCREENS_SB_SEND_REMOVE, EE_SCREENS_SB_SEND_RESEARCH,
    };

    struct MockUnitTrainHost {
        live_shift: bool,
        sends: Vec<(i64, i64)>,
        can_produce_counts: Vec<i64>,
    }

    impl MockUnitTrainHost {
        fn new(live_shift: bool) -> Self {
            Self { live_shift, sends: Vec::new(), can_produce_counts: Vec::new() }
        }
    }

    impl ButtonHost for MockUnitTrainHost {
        fn op(&mut self, op: u32, a: i64, b: i64, _c: i64) -> i64 {
            match op {
                EE_SCREENS_SB_OP_IS_COMMAND => 0,
                EE_SCREENS_SB_OP_NODE_KIND => 1,
                EE_SCREENS_SB_OP_NODE_CLASS => 7,
                EE_SCREENS_SB_OP_CLASS_PRESENT => 1,
                EE_SCREENS_SB_OP_CLASS_LAND_BUILDING => 0,
                EE_SCREENS_SB_OP_MOUSE_INSIDE | EE_SCREENS_SB_OP_RELEASE_MOUSE => panic!("iced owns the pointer"),
                EE_SCREENS_SB_OP_SHIFT => self.live_shift as i64,
                EE_SCREENS_SB_OP_CAN_PRODUCE => {
                    self.can_produce_counts.push(a);
                    1
                }
                EE_SCREENS_SB_OP_SEND => {
                    self.sends.push((a, b));
                    0
                }
                _ => 0,
            }
        }
    }

    fn dispatch_to_status_button(click: ButtonClick, host: &mut MockUnitTrainHost) {
        let Some(Action::Command { right_button, shift, .. }) = action_for_control_click(110, click) else {
            panic!("expected a research command");
        };
        status_button::dispatch_hud_click(host, right_button, shift);
    }

    // Shift+left-click queues 5 units even when live key state reports Shift is not held.
    let mut host = MockUnitTrainHost::new(false);
    dispatch_to_status_button(ButtonClick { right_button: false, shift: true, ..Default::default() }, &mut host);
    assert_eq!(host.can_produce_counts, vec![5]);
    assert_eq!(host.sends, vec![(EE_SCREENS_SB_SEND_RESEARCH, 1)]);

    // Unshifted left-click queues 1 unit even when live key state reports Shift is held.
    let mut host = MockUnitTrainHost::new(true);
    dispatch_to_status_button(ButtonClick { right_button: false, shift: false, ..Default::default() }, &mut host);
    assert_eq!(host.can_produce_counts, vec![1]);
    assert_eq!(host.sends, vec![(EE_SCREENS_SB_SEND_RESEARCH, 0)]);

    // Shift+right-click cancels 5 queued units even when live key state reports Shift is not held.
    let mut host = MockUnitTrainHost::new(false);
    dispatch_to_status_button(ButtonClick { right_button: true, shift: true, ..Default::default() }, &mut host);
    assert_eq!(host.sends, vec![(EE_SCREENS_SB_SEND_REMOVE, 1)]);

    // Direct toolkit calls still use live key state.
    let mut host = MockUnitTrainHost::new(true);
    status_button::button_up(&mut host);
    assert_eq!(host.can_produce_counts, vec![5]);
    assert_eq!(host.sends, vec![(EE_SCREENS_SB_SEND_RESEARCH, 1)]);
}

#[test]
fn covering_dialog_clips_hud_text() {
    theme::load_test_fonts();
    let mut snap = Snapshot::read(&mut FakeHudHost::with_unit_selected());
    assert!(snap.text_clip_rects.is_empty());

    // Simulate the Diplomacy dialog (`[45, 50, 980, 650]` over `1023 x 767`) covering the HUD status box text.
    snap.text_clip_rects.push([45.0 / 1023.0, 50.0 / 767.0, 980.0 / 1023.0, 650.0 / 767.0]);
    let screen = HudScreen::new(Assets::synthetic(), snap);
    let mut ui: Simulator<'_, Message, iced_core::Theme, iced_tiny_skia::Renderer> =
        Simulator::with_size(iced_core::Settings::default(), DESIGN, screen.view::<iced_tiny_skia::Renderer>(DESIGN));
    assert!(ui.snapshot(&iced_core::Theme::Dark).is_ok());
}

#[test]
fn controls_take_their_fonts_from_their_dbuicontrols_records() {
    // the fonts come from the UI database read at run time (`UiDb`), not a table in the code: the command buttons
    // are `tahoma_12` at the table's size, the unit name its own record's font
    let ui_db = crate::iced_ui::ui_db::UiDb::repo();
    let mut db = Form11Db::builtin();
    db.resolve_fonts(&ui_db);
    let font = |index: u32| db.controls.iter().find(|c| c.index == index).and_then(|c| c.font);
    assert_eq!(font(CTL_DIPLOMACY), None, "a bitmap button has no font");
    let name = font(CTL_UNIT_NAME).expect("the unit name's font");
    assert_eq!(name, ui_db.control_font_at(FORM_MAIN_GAME, CTL_UNIT_NAME).unwrap());
    let cmd = ui_db.control_font_at(FORM_MAIN_GAME, 78).expect("a command button's font");
    assert_eq!((cmd.px, cmd.bold, cmd.shadow, cmd.scale), (12, false, false, FontScale::Table));
    // the size `SetupFont` gives a control-scaled font: the closest size to the control's height (less its border)
    theme::load_test_fonts();
    let fonts = FontCache::default();
    let rect = Rectangle { x: 0.0, y: 0.0, width: 100.0, height: 21.0 };
    let label = ControlFont::tahoma(22, true, FontScale::Control);
    assert_eq!(fonts.control_px(label, rect, 0.0, 768.0, 1200.0), Some(16));
    assert_eq!(fonts.control_px(cmd, rect, 0.0, 768.0, 1200.0), Some(12));
}

/// Each HUD selection state the parity milestones capture has its own golden: one unit (`hud-one-unit`), several
/// units (`hud-selected`: the group's icon bar), a building (`hud-building`) and a building's training queue
/// (`hud-training-queue`: the count on the trained unit's button).
#[test]
fn pixels_one_unit_several_units_building_and_training_queue() {
    theme::load_test_fonts();
    let assets = Assets::synthetic();

    let one = Snapshot::read(&mut FakeHudHost::with_unit_selected());
    assert!(one.unit_icon_bar.slots.is_empty());
    let one_hash = golden::check(&mut sim_of(&HudScreen::new(assets.clone(), one), DESIGN), "hud_one_unit");

    // the group's icon bar (control 222) from the committed form 11 tables: the built-in layout leaves it out
    let tables = Form11Db::parse_bytes(
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuiback.csv")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuicontrols.csv")),
    )
    .expect("the committed form 11 tables");
    let bar_def = tables.controls.into_iter().find(|c| c.index == CTL_UNIT_ICON_BAR).expect("control 222");
    let mut group_assets = assets.clone();
    group_assets.db.controls.push(bar_def);
    let mut several_host = FakeHudHost::with_unit_selected();
    several_host.visible_ctls.insert(CTL_UNIT_ICON_BAR);
    let mut several = Snapshot::read_with_db(&mut several_host, &group_assets.db);
    several.unit_icon_bar = UnitIconBarSnapshot {
        icon_w: 36.0,
        icon_h: 36.0,
        spacing: 1.0,
        slots: (0..5).map(|i| LiveUnitIcon { button_id: 0, health: 1.0 - 0.1 * i as f32, marked: false }).collect(),
    };
    let several_screen = HudScreen::new(group_assets, several);
    let probes = collect_probes(&several_screen, DESIGN);
    assert!(
        probes.iter().any(|p| p.key == "hud_unit_icon_bar"),
        "the group's icon bar: {:?}",
        probes.iter().map(|p| (p.key, p.bounds)).collect::<Vec<_>>()
    );
    let several_hash = golden::check(&mut sim_of(&several_screen, DESIGN), "hud_several_units");

    let mut building_host = FakeHudHost::with_building_selected();
    let building = Snapshot::read(&mut building_host);
    assert_eq!(building.controls.iter().find(|c| c.index == CTL_UNIT_NAME).map(|c| c.text.as_str()), Some("Capitol"));
    assert!(building.controls.iter().all(|c| c.queue_count == 0));
    let building_hash = golden::check(&mut sim_of(&HudScreen::new(assets.clone(), building), DESIGN), "hud_building");

    building_host.queue_counts.insert(CTL_ACTION_FIRST, 1);
    let queue = Snapshot::read(&mut building_host);
    assert_eq!(queue.controls.iter().find(|c| c.index == CTL_ACTION_FIRST).map(|c| c.queue_count), Some(1));
    let queue_hash = golden::check(&mut sim_of(&HudScreen::new(assets, queue), DESIGN), "hud_training_queue");

    let hashes = [("one", &one_hash), ("several", &several_hash), ("building", &building_hash), ("queue", &queue_hash)];
    for (i, (na, a)) in hashes.iter().enumerate() {
        for (nb, b) in &hashes[i + 1..] {
            assert_ne!(a, b, "the HUD's {na} and {nb} states drew the same pixels");
        }
    }
}

#[test]
fn a_portrait_swaps_the_icon_and_both_bars_together_and_hides_them_on_deselection() {
    let mut host = FakeHudHost::with_building_selected();
    let icon =
        |snapshot: &Snapshot| snapshot.controls.iter().find(|c| c.index == CTL_PORTRAIT).and_then(|c| c.button_icon_id);
    host.portrait = PortraitFace {
        icon_id: Some(42),
        progress: PortraitProgress { training: Some(0.75), improvement: Some(0.25) },
    };
    let building = Snapshot::read(&mut host);
    assert_eq!(icon(&building), Some(42));
    assert_eq!(building.portrait_progress, host.portrait.progress);

    host.visible_ctls.remove(&CTL_PORTRAIT);
    let hidden = Snapshot::read(&mut host);
    assert_eq!(icon(&hidden), None);
    assert_eq!(hidden.portrait_progress, PortraitProgress::default());

    host.visible_ctls.insert(CTL_PORTRAIT);
    host.portrait = PortraitFace { icon_id: Some(7), ..Default::default() };
    let next = Snapshot::read(&mut host);
    assert_eq!(icon(&next), Some(7));
    assert_eq!(next.portrait_progress, PortraitProgress::default());
}

#[test]
fn portrait_halves_dispatch_and_update_help_independently() {
    assert!(!crate::iced_ui::creates_toolkit_control(FORM_MAIN_GAME, CTL_PORTRAIT));
    let mut snapshot = Snapshot::read(&mut FakeHudHost::with_building_selected());
    snapshot.portrait_progress = PortraitProgress { training: Some(0.7), improvement: Some(0.3) };
    snapshot.portrait_help = ["Cancel training".into(), "Cancel improvement".into()];
    let mut screen = HudScreen::new(Assets::synthetic(), snapshot);
    for (key, top, expected) in
        [("hud_portrait_top", true, "Cancel training"), ("hud_portrait_bottom", false, "Cancel improvement")]
    {
        let point = collect_probes(&screen, DESIGN).into_iter().find(|p| p.key == key).unwrap().bounds.center();
        screen.set_pointer(point, true, DESIGN, 1);
        screen.set_pointer(point, true, DESIGN, 2);
        assert_eq!(screen.button_help.as_ref().map(|label| label.text.as_str()), Some(expected));
        let event = Message::PortraitClicked { top };
        assert!(click_key(&screen, DESIGN, key).contains(&event));
        assert_eq!(screen.update(event), Some(Action::CancelPortrait { top }));
    }
}

fn render_hud_rgba(assets: Assets, snap: Snapshot) -> Vec<u8> {
    render_screen_rgba(&HudScreen::new(assets, snap))
}

fn render_screen_rgba(screen: &HudScreen) -> Vec<u8> {
    use iced_core::renderer::Headless;
    let mut renderer = iced_tiny_skia::Renderer::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let mut elem = screen.view::<iced_tiny_skia::Renderer>(DESIGN);
    let mut tree = iced_core::widget::Tree::new(&elem);
    let node = elem.as_widget_mut().layout(&mut tree, &renderer, &iced_core::layout::Limits::new(Size::ZERO, DESIGN));
    let viewport = Rectangle::with_size(DESIGN);
    elem.as_widget().draw(
        &tree,
        &mut renderer,
        &iced_core::Theme::Dark,
        &iced_core::renderer::Style { text_color: Color::WHITE },
        iced_core::Layout::new(&node),
        iced_core::mouse::Cursor::Unavailable,
        &viewport,
    );
    renderer.screenshot(iced_core::Size::new(DESIGN.width as u32, DESIGN.height as u32), 1.0, Color::BLACK)
}

#[test]
fn only_panel_frame_sprites_composite_their_edge_shadows_twice() {
    theme::load_test_fonts();
    let mut assets = Assets::synthetic();
    let mut snapshot = Snapshot::default();
    let frames = [
        BG_UNIT_INFO_TOP_EDGE,
        BG_UNIT_INFO_TOP_RIGHT,
        BG_UNIT_INFO_BOTTOM_RIGHT,
        BG_MINIMAP_BOTTOM_LEFT,
        BG_MINIMAP_TOP_LEFT,
        BG_MINIMAP_TOP_EDGE,
    ];
    // Draw one half-opaque white sample of each sprite over black. The epoch
    // bookend is also a bitmap but belongs to a single-pass part of the HUD.
    // The opaque resource bar covers the first pass of the bottom frame corners.
    let bar = assets.db.backgrounds.iter().find(|b| b.id == BG_RESOURCE_BAR).unwrap();
    let BgFillSpec::Tiled { cut, .. } = &bar.fill else { panic!("expected a tiled resource bar") };
    assets.sprites.insert(cut.clone(), Rgba { width: 8, height: 8, pixels: [0, 0, 0, 255].repeat(64) }.handle());
    snapshot.backgrounds.push(LiveBackground { id: BG_RESOURCE_BAR, rect_frac: [0.25, 0.55, 0.5, 0.65] });
    let white = Rgba { width: 8, height: 8, pixels: [255, 255, 255, 128].repeat(64) }.handle();
    for (i, id) in frames.into_iter().chain([BG_EPOCH_LEFT_BOOKEND]).enumerate() {
        let bg = assets.db.backgrounds.iter().find(|b| b.id == id).unwrap();
        let BgFillSpec::Bitmap(cut) = &bg.fill else { panic!("expected a frame sprite") };
        assets.sprites.insert(cut.clone(), white.clone());
        let x = i as f32 / 8.0;
        snapshot.backgrounds.push(LiveBackground { id, rect_frac: [x, 0.35, x + 0.1, 0.65] });
    }
    let pixels = render_hud_rgba(assets, snapshot);
    for i in 0..=frames.len() {
        let x = (DESIGN.width * (i as f32 / 8.0 + 0.05)) as usize;
        let offset = 4 * (DESIGN.height as usize / 2 * DESIGN.width as usize + x);
        let expected = if i == frames.len() { 128 } else { 192 };
        assert_eq!(pixels[offset], expected, "sprite {i}");
        if i == 2 || i == 3 {
            let y = (DESIGN.height * 0.6) as usize;
            let over_bar = 4 * (y * DESIGN.width as usize + x);
            assert_eq!(pixels[over_bar], 128, "sprite {i} over resource bar");
        }
    }
}

#[test]
fn scenario_lines_scroll_inside_the_retail_panel_and_clip_under_a_dialog() {
    theme::load_test_fonts();
    let mut assets = Assets::synthetic();
    let mut db = Form11Db::parse_bytes(
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuiback.csv")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuicontrols.csv")),
    )
    .unwrap();
    db.resolve_fonts(&UiDb::repo());
    db.controls.retain(|c| c.index == CTL_DIALOG_MESSAGE);
    db.backgrounds.clear();
    assets.db = db;
    let mut host = FakeHudHost::idle();
    host.visible_ctls.insert(CTL_DIALOG_MESSAGE);
    let mut snap = Snapshot::read_with_db(&mut host, &assets.db);
    assert_eq!(snap.controls.len(), 1);
    snap.dialog = DialogFrame {
        lines: vec!["First line".into(), "A different second line".into()].into(),
        line_height: 18,
        offset: 0,
    };
    let render = |snap: &Snapshot| render_hud_rgba(assets.clone(), snap.clone());
    let first = render(&snap);
    snap.dialog.offset = 18;
    assert!(first != render(&snap));
    snap.text_clip_rects.push([0.0, 0.0, 1.0, 1.0]);
    let covered = render(&snap);
    snap.dialog.offset = 0;
    assert!(covered == render(&snap));
}

#[test]
fn portrait_training_progress_overlay_renders_only_when_active() {
    theme::load_test_fonts();
    let idle_snap = Snapshot::read(&mut FakeHudHost::with_unit_selected());
    assert_eq!(idle_snap.portrait_progress, PortraitProgress::default());

    let mut active_snap = idle_snap.clone();
    active_snap.portrait_progress = PortraitProgress { training: Some(0.5), improvement: None };

    let idle_rgba = render_hud_rgba(Assets::synthetic(), idle_snap);
    let active_rgba = render_hud_rgba(Assets::synthetic(), active_snap);
    assert_ne!(idle_rgba, active_rgba, "active training progress must paint over the unit portrait");

    // Sample the portrait region (`CTL_PORTRAIT` = 42) in the active render: left side greener, right side redder.
    let db = Form11Db::builtin();
    let portrait = db.controls.iter().find(|c| c.index == CTL_PORTRAIT).expect("portrait control");
    let x0 = (portrait.rect_frac[0] * DESIGN.width).round() as usize;
    let x1 = (portrait.rect_frac[2] * DESIGN.width).round() as usize;
    let y0 = (portrait.rect_frac[1] * DESIGN.height).round() as usize;
    let y1 = (portrait.rect_frac[3] * DESIGN.height).round() as usize;
    let cy = (y0 + y1) / 2;
    let lx = x0 + (x1 - x0) / 4;
    let rx = x0 + 3 * (x1 - x0) / 4;
    let stride = DESIGN.width as usize * 4;
    let left_off = cy * stride + lx * 4;
    let right_off = cy * stride + rx * 4;
    let (lr, lg) = (active_rgba[left_off], active_rgba[left_off + 1]);
    let (rr, rg) = (active_rgba[right_off], active_rgba[right_off + 1]);
    assert!(lg > lr, "left half of training portrait must be green-tinted (r={lr}, g={lg})");
    assert!(rr > rg, "right half of training portrait must be red-tinted (r={rr}, g={rg})");
}

#[test]
fn right_click_on_a_market_command_preserves_shift_without_toolkit_redispatch() {
    use crate::screens::status_button::*;

    #[derive(Default)]
    struct Market(Vec<(i64, i64, i64)>);
    impl ButtonHost for Market {
        fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
            match op {
                EE_SCREENS_SB_OP_IS_COMMAND | EE_SCREENS_SB_OP_CAN_AFFORD_TRADE => 1,
                EE_SCREENS_SB_OP_BUTTON => 0x5dc,
                EE_SCREENS_SB_OP_DECODE_TRADE => 3,
                EE_SCREENS_SB_OP_BUTTON_UP | EE_SCREENS_SB_OP_SHIFT | EE_SCREENS_SB_OP_RELEASE_MOUSE => {
                    panic!("iced owns the pointer and modifiers")
                }
                EE_SCREENS_SB_OP_SEND => {
                    self.0.push((a, b, c));
                    0
                }
                _ => 0,
            }
        }
    }

    let mut market = Market::default();
    dispatch_hud_click(&mut market, true, true);
    dispatch_hud_click(&mut market, true, false);
    assert_eq!(market.0, vec![(EE_SCREENS_SB_SEND_EXCHANGE, 3, 1), (EE_SCREENS_SB_SEND_EXCHANGE, 3, 0)]);
}

#[test]
fn saved_groups_and_idle_citizens_use_dedicated_hud_actions() {
    let click = ButtonClick { shift: true, right_button: true, ..Default::default() };
    for group in 0..CTL_CONTROL_GROUP_COUNT as u32 {
        assert_eq!(
            action_for_control_click(CTL_CONTROL_GROUP_FIRST + group, click),
            Some(Action::SavedGroup { group, click })
        );
    }
    assert_eq!(
        action_for_control(CTL_IDLE_CITIZEN),
        Some(Action::SelectIdle { unit: IdleUnit::Citizen, shift: false })
    );
    assert_eq!(IdleUnit::Citizen.event(), crate::screens::factories::control_event_for(138, true, false));
    assert_eq!(action_for_control_click(CTL_IDLE_CITIZEN, click), None);
}

#[test]
fn every_visible_form_11_button_up_binding_dispatches_its_database_event() {
    let (controls, rows) = parse_eedata_csv(
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuicontrols.csv")),
        "dbuicontrols.csv",
    )
    .unwrap();
    let mut by_id = HashMap::new();
    for row in &rows {
        let get = |name| csv_col(&controls, row, name);
        if get("mFormID") == "scott_main_game_form" {
            let index = get("mFormIndex").parse::<u32>().unwrap();
            if control_role_for_type(index, get("mControlType").parse().unwrap()) == Some(ControlRole::Button) {
                assert!(action_for_control(index).is_some(), "slot {index} is missing a HUD action");
                by_id.insert(get("id"), index);
            }
        }
    }

    let (events, bindings) = parse_eedata_csv(
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuicontrolevents.csv")),
        "dbuicontrolevents.csv",
    )
    .unwrap();
    let mut checked = 0;
    for row in &bindings {
        let get = |name| csv_col(&events, row, name);
        let Some(&index) = by_id.get(get("mOwnerID")) else { continue };
        if get("mEventType") != "1008" {
            continue;
        }
        let expected = crate::screens::factories::control_event_for(get("mEventID").parse().unwrap(), true, false);
        let action = action_for_control_click(index, ButtonClick { shift: true, ..Default::default() });
        let event = match action.expect("bound button") {
            Action::MainGameEvent(e) | Action::OptionsEvent(e) => e,
            Action::SelectIdle { unit, shift: true } => unit.event(),
            other => panic!("slot {index} did not route its button-up event: {other:?}"),
        };
        assert_eq!(event, expected, "slot {index}");
        checked += 1;
    }
    assert_eq!(checked, 27);
}

#[test]
fn only_enabled_bars_offer_an_upgrade_action() {
    for enabled in [false, true] {
        let mut snapshot = Snapshot::read(&mut FakeHudHost::with_unit_selected());
        let hp = snapshot.controls.iter_mut().find(|ctl| ctl.index == CTL_HP_BAR).unwrap();
        hp.status_detail = Some(StatusBarDetail { enabled, ..Default::default() });
        let screen = HudScreen::new(Assets::synthetic(), snapshot);
        assert_eq!(collect_probes(&screen, DESIGN).iter().any(|p| p.key == "hud_hp_bar"), enabled);
        if enabled {
            assert!(click_key(&screen, DESIGN, "hud_hp_bar")
                .contains(&Message::ControlClicked(CTL_HP_BAR, ButtonClick::default())));
        }
    }
}

#[test]
fn upgrade_slots_accept_both_buttons_and_unbound_clicks_are_inert() {
    for right_button in [false, true] {
        let click = ButtonClick { right_button, ..Default::default() };
        for control in (CTL_UPGRADE_FIRST..CTL_UPGRADE_FIRST + CTL_UPGRADE_COUNT as u32).chain([
            CTL_HP_BAR,
            CTL_MIDDLE_STATUS,
            CTL_SMALL_STATUS_BAR,
            CTL_SECONDARY_BAR,
        ]) {
            assert_eq!(action_for_control_click(control, click), Some(Action::Upgrade { control, right_button }));
        }
        assert_eq!(action_for_control_click(CTL_UPGRADE_FIRST - 1, click), None);
        assert_eq!(action_for_control_click(u32::MAX, click), None);
    }
}

#[test]
fn unaffordable_production_allows_shift_right_cancel_only_when_queued() {
    let mut host = FakeHudHost::with_unit_selected();
    for count in [0, 3] {
        let mut snapshot = Snapshot::read(&mut host);
        let button = snapshot.controls.iter_mut().find(|c| c.index == CTL_ACTION_FIRST).unwrap();
        button.disabled = true;
        button.queue_count = count;
        let mut screen = HudScreen::new(Assets::synthetic(), snapshot);
        let probes = collect_probes(&screen, DESIGN);
        let p = probes.iter().find(|p| p.key == "hud_cmd_1").unwrap().bounds.center();
        let mut sim = sim_of(&screen, DESIGN);
        sim.point_at(p);
        sim.simulate([
            Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::SHIFT)),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
        ]);
        let actions: Vec<_> = sim.into_messages().filter_map(|m| screen.update(m)).collect();
        if count == 0 {
            assert!(actions.is_empty());
        } else {
            assert_eq!(actions, [Action::Command { control: CTL_ACTION_FIRST, right_button: true, shift: true }]);
        }
    }
}

#[test]
fn fitted_hud_labels_match_the_game_at_1024_by_640() {
    theme::load_test_fonts();
    let mut db = Form11Db::parse_bytes(
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuiback.csv")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuicontrols.csv")),
    )
    .unwrap();
    db.resolve_fonts(&UiDb::repo());
    let help = db.controls.iter().find(|c| c.index == CTL_HELP_INFO).unwrap();
    let fonts = FontCache::default();
    let clock = db.controls.iter().find(|c| c.index == CTL_GAME_CLOCK).unwrap();
    assert!(help.fit_text && clock.fit_text);
    assert_eq!(fitted_label(&fonts, clock, "0", (1023.0, 639.0), 1200.0), Some([830.0, 1.0, 843.0, 15.0]));
    let mut host = FakeHudHost::idle();
    host.visible_ctls.extend([14, 15]);
    let snapshot = Snapshot::read_with_db(&mut host, &db);
    let color = |i| snapshot.controls.iter().find(|c| c.index == i).unwrap().player_color;
    assert_eq!(color(14), Some([0.2, 0.3, 0.4]));
    assert_eq!(color(15), None);
    // The original form's final label bounds for an idle citizen, a command and cancel.
    for (text, right) in [("Idle Citizen (Tab)", 105.0), ("Populate (G)", 79.0), ("Cancel Action", 87.0)] {
        assert_eq!(fitted_label(&fonts, help, text, (1023.0, 639.0), 1200.0), Some([0.0, 624.0, right, 639.0]));
    }
}

#[test]
fn cancel_mode_binds_both_button_releases_in_iced() {
    let mut host = FakeHudHost::with_unit_selected();
    let mut screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));
    let probes = collect_probes(&screen, DESIGN);
    let pos = probes.iter().find(|p| p.key == "hud_cancel_mode").unwrap().bounds.center();
    for button in [mouse::Button::Left, mouse::Button::Right] {
        let mut sim = sim_of(&screen, DESIGN);
        sim.point_at(pos);
        sim.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: pos }),
            Event::Mouse(mouse::Event::ButtonPressed(button)),
            Event::Mouse(mouse::Event::ButtonReleased(button)),
        ]);
        let actions: Vec<_> = sim.into_messages().filter_map(|m| screen.update(m)).collect();
        assert_eq!(actions, [Action::MainGameEvent(EE_SCREENS_MG_CANCEL_UI_MODE)]);
    }
}

#[test]
fn lag_indicators_take_each_players_colour_and_reuse_their_texture() {
    let assets = Assets::synthetic();
    let source = image::Handle::from_rgba(1, 1, vec![255, 192, 128, 177]);
    let make = |slot, rgb| assets.network_icon(slot, source.clone(), rgb);
    let blue = make(252, [0.0, 0.5, 1.0]);
    let image::Handle::Rgba { pixels, .. } = &blue else { panic!("missing lag sprite") };
    assert_eq!(pixels.as_ref(), &[0u8, 96, 128, 177]);
    assert_eq!(make(252, [0.0, 0.5, 1.0]).id(), blue.id());
    assert_ne!(make(245, [1.0, 0.0, 0.0]).id(), blue.id());
    assert_ne!(make(252, [1.0, 0.0, 0.0]).id(), blue.id());
    assert_eq!(assets.button_cache.lock().unwrap().network.len(), 2);
    for i in 245..=252 {
        assert!(is_lag_icon(i));
        assert!(!crate::iced_ui::creates_toolkit_control(FORM_MAIN_GAME, i));
    }
    assert!(!is_lag_icon(244));
    assert!(!is_lag_icon(253));
}

#[test]
fn model_buttons_show_fitted_help_only_after_rest_and_drop_it_on_cover_or_removal() {
    for slot in [0, 1, 2, 206, 207, 208, 209, 210, 225, 227, 244, 253] {
        assert!(!crate::iced_ui::creates_toolkit_control(FORM_MAIN_GAME, slot));
    }
    let mut host = FakeHudHost::idle();
    let mut screen = HudScreen::new(Assets::synthetic(), Snapshot::read(&mut host));
    let point = collect_probes(&screen, DESIGN).into_iter().find(|p| p.key == "hud_diplomacy").unwrap().bounds.center();
    let help = |s: &HudScreen| s.controls().find(|ctl| ctl.index == CTL_HELP_INFO).map(|ctl| ctl.text.clone());
    screen.set_pointer(point, true, DESIGN, 1);
    assert_eq!(help(&screen), None);
    screen.set_pointer(point, true, DESIGN, 2);
    assert_eq!(help(&screen).as_deref(), Some("Diplomacy"));
    // Hover changes restart the delay. Snapshot changes refresh text in place.
    host.improvement_help.insert(CTL_DIPLOMACY, "changed price".into());
    screen.set_snapshot(Snapshot::read(&mut host));
    screen.set_pointer(point, true, DESIGN, 2);
    assert_eq!(help(&screen).as_deref(), Some("changed price"));
    host.improvement_help.remove(&CTL_DIPLOMACY);
    screen.set_snapshot(Snapshot::read(&mut host));
    screen.set_pointer(point, false, DESIGN, 3);
    assert!(screen.button_help.is_none());
    screen.set_pointer(point, true, DESIGN, 4);
    assert_eq!(help(&screen), None);
    screen.set_pointer(point, true, DESIGN, 5);
    assert!(screen.button_help.is_none());
    let point = Point::new(point.x + 1.0, point.y);
    screen.set_pointer(point, true, DESIGN, 6);
    screen.set_pointer(point, true, DESIGN, 7);
    assert_eq!(help(&screen).as_deref(), Some("Diplomacy"));
    screen.snapshot.controls.retain(|ctl| ctl.index != CTL_DIPLOMACY);
    screen.set_pointer(point, true, DESIGN, 8);
    assert!(screen.button_help.is_none());
}

#[test]
fn action_buttons_can_use_both_sprites_of_a_hidden_menu_item() {
    let mut assets = Assets::synthetic();
    assets.db = Form11Db::parse_bytes(
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuiback.csv")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuicontrols.csv")),
    )
    .unwrap();
    let screen = HudScreen::new(assets, Snapshot::default());
    let action = &screen.assets.db.controls[screen.ctl_by_index[&CTL_ACTION_FIRST]];
    for slot in [228, 229, 232, 233].into_iter().chain(236..=243) {
        assert!(!crate::iced_ui::creates_toolkit_control(FORM_MAIN_GAME, slot));
        let live = LiveControl { index: CTL_ACTION_FIRST, sprite_source: Some(slot), ..Default::default() };
        let faces = screen.button_sprites(&live, action);
        assert_eq!(faces.index, slot);
        assert!(faces.normal.is_some() && faces.pressed.is_some());
        assert_ne!(faces.normal, action.normal);
        assert_ne!(faces.pressed, action.pressed);
    }
}

#[test]
fn blink_rates_and_face_opacity_follow_the_hud_table() {
    let mut assets = Assets::synthetic();
    assets.db = Form11Db::parse_bytes(
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuiback.csv")),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/db/dbuicontrols.csv")),
    )
    .unwrap();
    let mut screen = HudScreen::new(assets, Snapshot::default());
    for (index, rate) in [(3, 250), (5, 500), (109, 500), (234, 500), (235, 500)] {
        assert!(!crate::iced_ui::creates_toolkit_control(FORM_MAIN_GAME, index));
        assert_eq!(screen.assets.db.blink_rates.get(&index), Some(&rate));
        let mut ctl = LiveControl { index, blink_start: Some(100), ..Default::default() };
        for (offset, expected) in [(0, 0.0), (rate / 2, std::f32::consts::FRAC_1_SQRT_2), (rate, 1.0), (rate * 2, 0.0)]
        {
            screen.now_ms = 100 + offset;
            assert!((screen.button_opacity(&ctl) - expected).abs() < 1e-5);
        }
        ctl.blink_start = None;
        assert_eq!(screen.button_opacity(&ctl), 1.0);
    }
}

#[test]
fn editor_refresh_updates_and_clears_ping_while_keeping_last_image_and_camera() {
    let mut mm = MinimapSnapshot::from_gpu_readback(1, 1, vec![128; 4], [[0.5; 4]; 4], false);
    let original = mm.clone();
    let ping = ee_iced::hud_widgets::MinimapFlare {
        image: image::Handle::from_rgba(1, 1, vec![255; 4]),
        bounds: [0.4, 0.4, 0.1, 0.1],
    };
    mm.refresh(MinimapSnapshot { flare: Some(ping.clone()), ..Default::default() });
    assert_eq!(mm.flare, Some(ping));
    assert_eq!(mm.source, original.source);
    mm.refresh(MinimapSnapshot::default());
    assert_eq!(mm, original);
}
