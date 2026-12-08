//! The iced Civilization Builder screen (form 7 + modal sub-dialogs 15, 16, 17):
//! Level 1 logic, fake-host snapshot reading, layout scaling and toolkit event parity;
//! Level 2 headless interaction through `iced_test::Simulator` on `iced_tiny_skia` and fixture probe ordering;
//! Level 3 CPU pixel snapshots against the golden hashes in `crates/ee_game/snapshots/`.

use super::*;
use crate::screens::factories::control_event_for;
use iced_core::{Point, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

fn sample_main() -> MainSnapshot {
    MainSnapshot {
        civ_name: "Custom Civilization".into(),
        purchased_label: "Purchased Bonuses".into(),
        cost_label: "Cost".into(),
        available_label: "Available Bonuses".into(),
        points_spent_label: "Total Points Spent:".into(),
        points_spent: "25".into(),
        points_left_label: "Points Left:".into(),
        points_left: "75".into(),
        show_points_left: true,
        new_civ_label: "Rename".into(),
        show_new_civ: true,
        show_load: true,
        show_save: true,
        show_accept: true,
        show_exit: true,
        help_load: "Load a saved civilization".into(),
        help_save: "Save this civilization".into(),
        help_accept: "Accept changes and play".into(),
        help_exit: "Cancel changes and exit".into(),
        purchased: vec![
            UpgradeRow::Header { category: "Economy".into(), is_special: false },
            UpgradeRow::Upgrade {
                line: 1,
                upgrade_id: 0x0001_0002,
                label: "15% Hit Points".into(),
                points: "25".into(),
                selected: false,
            },
        ],
        purchased_show_points: true,
        available: vec![
            UpgradeRow::Header { category: "Special Powers".into(), is_special: true },
            UpgradeRow::Upgrade {
                line: 1,
                upgrade_id: 0x0000_000f,
                label: "Cybernetic".into(),
                points: "30".into(),
                selected: false,
            },
            UpgradeRow::Header { category: "Infantry - Ranged".into(), is_special: false },
            UpgradeRow::Upgrade {
                line: 3,
                upgrade_id: 0x0002_0001,
                label: "20% Attack".into(),
                points: "15".into(),
                selected: true,
            },
            UpgradeRow::Upgrade {
                line: 4,
                upgrade_id: 0x0002_0004,
                label: "10% Armor".into(),
                points: "10".into(),
                selected: false,
            },
        ],
        available_show_points: true,
        locked: false,
    }
}

fn sample_snapshot(dialog: DialogSnapshot) -> Snapshot {
    Snapshot { main: sample_main(), dialog }
}

fn screen_with(dialog: DialogSnapshot) -> CivBuilderScreen {
    theme::load_test_fonts();
    CivBuilderScreen::new(Assets::synthetic(), sample_snapshot(dialog))
}

fn simulator(s: &CivBuilderScreen) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

fn probed_keys(s: &CivBuilderScreen) -> Vec<(&'static str, Rectangle)> {
    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer).into_iter().map(|p| (p.key, p.bounds)).collect()
}

// ---- Level 1: logic, fake host, layout, toolkit event parity

#[test]
fn every_civ_builder_event_matches_toolkit_factory() {
    let expected = [
        (51, EE_SCREENS_CB_ACCEPT_CHANGE_NAME),
        (52, EE_SCREENS_CB_SAVE_NAME_SELECTED),
        (53, EE_SCREENS_CB_ACCEPT_LOAD),
        (54, EE_SCREENS_CB_ACCEPT_SAVE),
        (60, EE_SCREENS_CB_ACCEPT_CHANGES),
        (61, EE_SCREENS_CB_CANCEL_CHANGES),
        (62, EE_SCREENS_CB_CANCEL_NAME),
        (63, EE_SCREENS_CB_SHOW_SAVE),
        (64, EE_SCREENS_CB_CANCEL_SAVE),
        (65, EE_SCREENS_CB_SHOW_LOAD),
        (66, EE_SCREENS_CB_CANCEL_LOAD),
        (105, EE_SCREENS_CB_DELETE),
        (118, EE_SCREENS_CB_DELETE),
        (119, EE_SCREENS_CB_ACCEPT_CHANGE_NAME),
        (120, EE_SCREENS_CB_ACCEPT_LOAD),
        (121, EE_SCREENS_CB_ACCEPT_SAVE),
        (123, EE_SCREENS_CB_SHOW_CHANGE_NAME),
    ];
    for (db_event_id, screen_event) in expected {
        assert_eq!(control_event_for(db_event_id, false, false), screen_event, "db event {db_event_id}");
    }
}

#[test]
fn update_dispatches_buttons_upgrades_and_hover_help() {
    let mut s = screen_with(DialogSnapshot::None);
    assert_eq!(s.active_form(), FORM_CIV_BUILDER);
    assert_eq!(s.update(Message::Press(EE_SCREENS_CB_SHOW_LOAD)), vec![Action::Event(EE_SCREENS_CB_SHOW_LOAD)]);
    assert_eq!(s.update(Message::BuyUpgrade(3)), vec![Action::BuyUpgrade { line: 3 }]);
    assert_eq!(s.update(Message::ReturnUpgrade(1)), vec![Action::ReturnUpgrade { line: 1 }]);

    // Hover shows help, another button's leave keeps it, own leave clears it.
    assert!(s.update(Message::Hover(HelpTarget::Save, true)).is_empty());
    assert_eq!(s.help_text(), Some("Save this civilization"));
    assert!(s.update(Message::Hover(HelpTarget::Exit, false)).is_empty());
    assert_eq!(s.help_text(), Some("Save this civilization"));
    assert!(s.update(Message::Hover(HelpTarget::Save, false)).is_empty());
    assert_eq!(s.help_text(), None);

    // Locked mode suppresses buy/return.
    let mut locked_snap = sample_snapshot(DialogSnapshot::None);
    locked_snap.main.locked = true;
    s.refresh_snapshot(locked_snap);
    assert!(s.update(Message::BuyUpgrade(3)).is_empty());
    assert!(s.update(Message::ReturnUpgrade(1)).is_empty());
}

#[test]
fn update_handles_sub_dialog_inputs_and_selections() {
    let mut name_dlg = screen_with(DialogSnapshot::Name {
        title: "Civilization Name".into(),
        name: "Old".into(),
        ok_label: "OK".into(),
        cancel_label: "Cancel".into(),
    });
    assert_eq!(name_dlg.active_form(), FORM_CIV_NAME);
    assert_eq!(
        name_dlg.update(Message::NameDialogInput("Greeks".into())),
        vec![Action::SetEditText { form: FORM_CIV_NAME, control: CTL_NEW_NAME_EDIT, text: "Greeks".into() }]
    );
    assert_eq!(name_dlg.update(Message::NameDialogSubmit), vec![Action::Event(EE_SCREENS_CB_ACCEPT_CHANGE_NAME)]);

    let mut save_dlg = screen_with(DialogSnapshot::Save {
        title: "Save Civilization".into(),
        name_label: "Civilization Name".into(),
        name: "Custom".into(),
        files: vec!["roman".into(), "greek".into()],
        selected: None,
        delete_label: "Delete".into(),
        save_label: "Save".into(),
        cancel_label: "Cancel".into(),
    });
    assert_eq!(save_dlg.active_form(), FORM_CIV_SAVE);
    assert_eq!(
        save_dlg.update(Message::SelectSaveFile(1)),
        vec![Action::SelectFile {
            form: FORM_CIV_SAVE,
            control: CTL_SAVE_FILE_LIST,
            line: 1,
            event: Some(EE_SCREENS_CB_SAVE_NAME_SELECTED),
        }]
    );
    assert_eq!(
        save_dlg.update(Message::SaveNameInput("my_civ".into())),
        vec![Action::SetEditText { form: FORM_CIV_SAVE, control: CTL_SAVE_NAME_EDIT, text: "my_civ".into() }]
    );
    assert_eq!(save_dlg.update(Message::SaveNameSubmit), vec![Action::Event(EE_SCREENS_CB_ACCEPT_SAVE)]);

    let mut load_dlg = screen_with(DialogSnapshot::Load {
        title: "Load".into(),
        files: vec!["austria".into(), "britain".into()],
        selected: Some(0),
        delete_label: "Delete".into(),
        load_label: "Load".into(),
        cancel_label: "Cancel".into(),
    });
    assert_eq!(load_dlg.active_form(), FORM_CIV_LOAD);
    assert_eq!(
        load_dlg.update(Message::SelectLoadFile(1)),
        vec![Action::SelectFile { form: FORM_CIV_LOAD, control: CTL_LOAD_FILE_LIST, line: 1, event: None }]
    );
}

#[test]
fn refresh_and_set_snapshot_manage_help_state() {
    let mut s = screen_with(DialogSnapshot::None);
    s.update(Message::Hover(HelpTarget::Load, true));
    assert_eq!(s.help_text(), Some("Load a saved civilization"));

    // Refreshing on the same form keeps hover help intact.
    s.refresh_snapshot(sample_snapshot(DialogSnapshot::None));
    assert_eq!(s.help_text(), Some("Load a saved civilization"));

    // Refreshing when switching to a modal clears hover help.
    s.refresh_snapshot(sample_snapshot(DialogSnapshot::Load {
        title: "Load".into(),
        files: vec![],
        selected: None,
        delete_label: "Delete".into(),
        load_label: "Load".into(),
        cancel_label: "Cancel".into(),
    }));
    assert_eq!(s.help_text(), None);

    // set_snapshot always clears hover help.
    s.set_snapshot(sample_snapshot(DialogSnapshot::None));
    assert_eq!(s.help_text(), None);
}

struct FakeCivHost {
    locked: bool,
    power_level: u32,
}

impl CivUiHost for FakeCivHost {
    fn string(&mut self, id: u32) -> String {
        if id == IDS_SPECIAL_POWERS as u32 {
            "Special Powers".into()
        } else {
            format!("S{id}")
        }
    }

    fn label_text(&mut self, form: u32, control: u32) -> String {
        format!("L{form}.{control}")
    }

    fn edit_text(&mut self, form: u32, control: u32) -> String {
        format!("E{form}.{control}")
    }

    fn is_visible(&mut self, _form: u32, control: u32) -> bool {
        control != CTL_NEW_CIV
    }

    fn upgrade_list_lines(&mut self, _form: u32, control: u32) -> (Vec<Vec<u8>>, Option<u32>, bool) {
        if control == CTL_AVAILABLE_LIST {
            let lines = vec![
                b"Special Powers/0/Category".to_vec(),
                b"Special Powers/Cybernetic/0/15/30/30/100%".to_vec(),
                b"Infantry/0/Category".to_vec(),
                b"Infantry/Attack/20/131073/15/15/20%".to_vec(),
            ];
            (lines, Some(3), true)
        } else {
            let lines = vec![b"Economy/0/Category".to_vec(), b"Economy/Hit Points/15/65538/25/25/15%".to_vec()];
            (lines, None, true)
        }
    }

    fn is_power_level(&mut self, level: u32) -> bool {
        level == self.power_level
    }

    fn file_list(&mut self, _form: u32, _control: u32) -> (Vec<String>, Option<usize>) {
        (vec!["alpha".into(), "beta".into()], Some(1))
    }

    fn is_locked(&mut self) -> bool {
        self.locked
    }
}

#[test]
fn snapshot_reads_main_and_dialogs_from_fake_host() {
    let mut host = FakeCivHost { locked: false, power_level: 15 };
    let snap = Snapshot::read(&mut host, FORM_CIV_BUILDER);
    assert_eq!(snap.main.civ_name, "L7.196");
    assert_eq!(snap.main.points_spent, "L7.206");
    assert_eq!(snap.main.points_left, "L7.210");
    assert!(!snap.main.show_new_civ);
    assert!(snap.main.show_load && snap.main.show_save && snap.main.show_accept && snap.main.show_exit);
    assert!(snap.main.show_points_left);
    assert_eq!(snap.main.purchased_label, "S7038");
    assert_eq!(snap.main.available_label, "S7039");
    assert_eq!(snap.main.available.len(), 4);
    assert_eq!(snap.main.available[0], UpgradeRow::Header { category: "Special Powers".into(), is_special: true });
    // Power level omits value prefix ("Cybernetic", not "100% Cybernetic").
    assert_eq!(
        snap.main.available[1],
        UpgradeRow::Upgrade {
            line: 1,
            upgrade_id: 15,
            label: "Cybernetic".into(),
            points: "30".into(),
            selected: false
        }
    );
    assert_eq!(snap.main.available[2], UpgradeRow::Header { category: "Infantry".into(), is_special: false });
    assert_eq!(
        snap.main.available[3],
        UpgradeRow::Upgrade {
            line: 3,
            upgrade_id: 131073,
            label: "20% Attack".into(),
            points: "15".into(),
            selected: true,
        }
    );
    assert_eq!(snap.dialog, DialogSnapshot::None);

    let save = Snapshot::read(&mut host, FORM_CIV_SAVE);
    assert_eq!(
        save.dialog,
        DialogSnapshot::Save {
            title: "S7002".into(),
            name_label: "S7064".into(),
            name: "E16.562".into(),
            files: vec!["alpha".into(), "beta".into()],
            selected: Some(1),
            delete_label: "S7003".into(),
            save_label: "S7001".into(),
            cancel_label: "S7004".into(),
        }
    );

    let load = Snapshot::read(&mut host, FORM_CIV_LOAD);
    assert_eq!(
        load.dialog,
        DialogSnapshot::Load {
            title: "S7000".into(),
            files: vec!["alpha".into(), "beta".into()],
            selected: Some(1),
            delete_label: "S7003".into(),
            load_label: "S7000".into(),
            cancel_label: "S7004".into(),
        }
    );

    let name = Snapshot::read(&mut host, FORM_CIV_NAME);
    assert_eq!(
        name.dialog,
        DialogSnapshot::Name {
            title: "S7064".into(),
            name: "E15.410".into(),
            ok_label: "S7021".into(),
            cancel_label: "S7004".into(),
        }
    );
}

#[test]
fn layout_scales_proportionally_with_viewport() {
    let base = control_rect(RECT_AVAILABLE_LIST, Size::new(1024.0, 768.0));
    let small = control_rect(RECT_AVAILABLE_LIST, Size::new(800.0, 600.0));
    let large = control_rect(RECT_AVAILABLE_LIST, Size::new(1600.0, 1200.0));
    // whole inclusive pixels, as the toolkit lays controls out: within a pixel of the proportional place
    assert!((small.x - base.x * 800.0 / 1024.0).abs() <= 1.0);
    assert!((small.y - base.y * 600.0 / 768.0).abs() <= 1.0);
    assert!((large.width - small.width * 2.0).abs() <= 2.0);
    assert!((large.height - small.height * 2.0).abs() <= 2.0);
    assert!([base, small, large].iter().all(|r| r.x.fract() == 0.0 && r.width.fract() == 0.0));
}

// ---- Level 2: headless simulator interaction & probe ordering

#[test]
fn clicking_upgrades_emits_buy_and_return_messages() {
    let s = screen_with(DialogSnapshot::None);
    let mut sim = simulator(&s);
    sim.click("20% Attack").expect("available upgrade clickable");
    assert_eq!(sim.into_messages().collect::<Vec<_>>(), vec![Message::BuyUpgrade(3)]);

    let mut sim = simulator(&s);
    sim.click("15% Hit Points").expect("purchased upgrade clickable");
    assert_eq!(sim.into_messages().collect::<Vec<_>>(), vec![Message::ReturnUpgrade(1)]);
}

#[test]
fn clicking_medallion_buttons_and_hovering_emit_expected_messages() {
    let s = screen_with(DialogSnapshot::None);
    let probed = probed_keys(&s);
    let expected = [
        ("new_civ", EE_SCREENS_CB_SHOW_CHANGE_NAME),
        ("load_civ", EE_SCREENS_CB_SHOW_LOAD),
        ("save_civ", EE_SCREENS_CB_SHOW_SAVE),
        ("exit_civ", EE_SCREENS_CB_CANCEL_CHANGES),
        ("accept_civ", EE_SCREENS_CB_ACCEPT_CHANGES),
    ];
    for (key, event) in expected {
        let bounds = probed.iter().find(|(k, _)| *k == key).expect(key).1;
        let center = bounds.center();
        let mut sim = simulator(&s);
        sim.point_at(center);
        sim.simulate(ee_iced::events::click_at(center));
        let msgs: Vec<_> = sim.into_messages().collect();
        assert!(msgs.contains(&Message::Press(event)), "{key} should emit Press({event:#x}), got {msgs:?}");
    }

    // Hovering load button publishes Hover(Load, true).
    let load_bounds = probed.iter().find(|(k, _)| *k == "load_civ").unwrap().1;
    let center = load_bounds.center();
    let mut sim = simulator(&s);
    sim.point_at(center);
    sim.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: center })]);
    let msgs: Vec<_> = sim.into_messages().collect();
    assert!(msgs.contains(&Message::Hover(HelpTarget::Load, true)), "got {msgs:?}");
}

#[test]
fn save_and_load_dialogs_interact_through_simulator() {
    let save = screen_with(DialogSnapshot::Save {
        title: "Save Civilization".into(),
        name_label: "Civilization Name".into(),
        name: "Custom".into(),
        files: vec!["roman".into(), "greek".into()],
        selected: Some(0),
        delete_label: "Delete".into(),
        save_label: "Save".into(),
        cancel_label: "Cancel".into(),
    });
    let mut sim = simulator(&save);
    sim.click("greek").expect("file item clickable");
    assert_eq!(sim.into_messages().collect::<Vec<_>>(), vec![Message::SelectSaveFile(1)]);

    let mut sim = simulator(&save);
    sim.click("Save").expect("save button clickable");
    assert_eq!(sim.into_messages().collect::<Vec<_>>(), vec![Message::Press(EE_SCREENS_CB_ACCEPT_SAVE)]);

    let mut sim = simulator(&save);
    sim.click("Delete").expect("delete button clickable");
    assert_eq!(sim.into_messages().collect::<Vec<_>>(), vec![Message::Press(EE_SCREENS_CB_DELETE)]);

    let mut sim = simulator(&save);
    sim.click("Cancel").expect("cancel button clickable");
    assert_eq!(sim.into_messages().collect::<Vec<_>>(), vec![Message::Press(EE_SCREENS_CB_CANCEL_SAVE)]);

    // Type into save name edit box.
    let edit_bounds = probed_keys(&save).into_iter().find(|(k, _)| *k == "save_civ_name").unwrap().1;
    let center = Point::new(edit_bounds.center_x(), edit_bounds.center_y());
    let mut sim = simulator(&save);
    sim.point_at(center);
    sim.simulate(ee_iced::events::click_at(center));
    sim.typewrite("2");
    let msgs: Vec<_> = sim.into_messages().collect();
    assert!(msgs.iter().any(|m| matches!(m, Message::SaveNameInput(t) if t.ends_with('2'))), "got {msgs:?}");

    // Load dialog click.
    let load = screen_with(DialogSnapshot::Load {
        title: "Load Civilization".into(),
        files: vec!["austria".into(), "britain".into()],
        selected: Some(0),
        delete_label: "Delete".into(),
        load_label: "Load".into(),
        cancel_label: "Cancel".into(),
    });
    let mut sim = simulator(&load);
    sim.click("britain").expect("load file clickable");
    assert_eq!(sim.into_messages().collect::<Vec<_>>(), vec![Message::SelectLoadFile(1)]);

    let mut sim = simulator(&load);
    sim.click("Load").expect("load button clickable");
    assert_eq!(sim.into_messages().collect::<Vec<_>>(), vec![Message::Press(EE_SCREENS_CB_ACCEPT_LOAD)]);
}

#[test]
fn probe_lists_controls_in_toolkit_order() {
    let main = screen_with(DialogSnapshot::None);
    let keys: Vec<_> = probed_keys(&main).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["new_civ", "load_civ", "available_list", "purchased_list", "save_civ", "exit_civ", "accept_civ"]);

    let name = screen_with(DialogSnapshot::Name {
        title: "Civilization Name".into(),
        name: "Test".into(),
        ok_label: "OK".into(),
        cancel_label: "Cancel".into(),
    });
    let keys: Vec<_> = probed_keys(&name).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["new_civ_name", "new_civ_ok", "new_civ_cancel"]);

    let save = screen_with(DialogSnapshot::Save {
        title: "Save Civilization".into(),
        name_label: "Civilization Name".into(),
        name: "Test".into(),
        files: vec!["roman".into()],
        selected: Some(0),
        delete_label: "Delete".into(),
        save_label: "Save".into(),
        cancel_label: "Cancel".into(),
    });
    let keys: Vec<_> = probed_keys(&save).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["save_file_list", "save_delete", "save_ok", "save_cancel", "save_civ_name"]);

    let load = screen_with(DialogSnapshot::Load {
        title: "Load Civilization".into(),
        files: vec!["austria".into()],
        selected: Some(0),
        delete_label: "Delete".into(),
        load_label: "Load".into(),
        cancel_label: "Cancel".into(),
    });
    let keys: Vec<_> = probed_keys(&load).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["load_file_list", "load_delete", "load_ok", "load_cancel"]);
}

// ---- Level 3: CPU renderer pixel snapshots

fn check_snapshot(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) {
    crate::iced_ui::golden::check(ui, name);
}

#[test]
fn snapshot_main_plain() {
    let s = screen_with(DialogSnapshot::None);
    let mut sim = simulator(&s);
    check_snapshot(&mut sim, "civ_builder_main");
}

#[test]
fn snapshot_main_hover_help() {
    let mut s = screen_with(DialogSnapshot::None);
    s.update(Message::Hover(HelpTarget::Accept, true));
    let mut sim = simulator(&s);
    check_snapshot(&mut sim, "civ_builder_hover");
}

#[test]
fn snapshot_save_dialog() {
    let s = screen_with(DialogSnapshot::Save {
        title: "Save Civilization".into(),
        name_label: "Civilization Name".into(),
        name: "Custom".into(),
        files: vec!["roman".into(), "greek".into(), "austria".into()],
        selected: Some(1),
        delete_label: "Delete".into(),
        save_label: "Save".into(),
        cancel_label: "Cancel".into(),
    });
    let mut sim = simulator(&s);
    check_snapshot(&mut sim, "civ_builder_save");
}

#[test]
fn snapshot_load_dialog() {
    let s = screen_with(DialogSnapshot::Load {
        title: "Load Civilization".into(),
        files: vec!["austria".into(), "britain".into(), "carthage".into()],
        selected: Some(0),
        delete_label: "Delete".into(),
        load_label: "Load".into(),
        cancel_label: "Cancel".into(),
    });
    let mut sim = simulator(&s);
    check_snapshot(&mut sim, "civ_builder_load");
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = screen_with(DialogSnapshot::None);
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("civ_builder", |size| s.view::<Cpu>(size));
}

#[test]
fn scrollbar_appears_only_when_upgrade_or_file_list_overflows() {
    assert!(!list_needs_scrollbar(0, 415.0, 17.0));
    assert!(!list_needs_scrollbar(24, 415.0, 17.0));
    assert!(list_needs_scrollbar(25, 415.0, 17.0));
    assert!(!list_needs_scrollbar(5, 0.0, 17.0));

    // Short lists in sample_main() have no scrollbars.
    let short_keys: Vec<_> = probed_keys(&screen_with(DialogSnapshot::None)).into_iter().map(|(k, _)| k).collect();
    assert!(!short_keys.contains(&"available_scrollbar"));
    assert!(!short_keys.contains(&"purchased_scrollbar"));

    // Overflowing Available Bonuses (and Purchased Bonuses) place a 20px scrollbar at the right edge.
    let mut snap = sample_snapshot(DialogSnapshot::None);
    snap.main.available = (0..40)
        .map(|i| UpgradeRow::Upgrade {
            line: i,
            upgrade_id: i,
            label: format!("Bonus {i}"),
            points: "15".into(),
            selected: false,
        })
        .collect();
    snap.main.purchased = snap.main.available.clone();
    theme::load_test_fonts();
    let s = CivBuilderScreen::new(Assets::synthetic(), snap);
    let probes = probed_keys(&s);
    for (list_key, bar_key) in [("available_list", "available_scrollbar"), ("purchased_list", "purchased_scrollbar")] {
        let list_b = probes.iter().find(|(k, _)| *k == list_key).expect("list probe").1;
        let bar_b = probes.iter().find(|(k, _)| *k == bar_key).expect("scrollbar probe").1;
        assert!((bar_b.width - SCROLL_BAR_WIDTH).abs() < 0.5, "{bar_key} width={}", bar_b.width);
        assert!(
            ((bar_b.x + bar_b.width) - (list_b.x + list_b.width)).abs() < 1.0,
            "{bar_key} right edge should align with {list_key}"
        );
        assert!((bar_b.y - list_b.y).abs() < 1.0);
        assert!((bar_b.height - list_b.height).abs() < 1.0);
    }

    // Overflowing Save As file list renders its scrollbar on the right edge inside the list.
    let many_files: Vec<String> = (0..30).map(|i| format!("civ_{i:02}")).collect();
    let save_s = screen_with(DialogSnapshot::Save {
        title: "Save As".into(),
        name_label: "Civilization Name".into(),
        name: "roman".into(),
        files: many_files,
        selected: Some(0),
        delete_label: "Delete".into(),
        save_label: "Save".into(),
        cancel_label: "Cancel".into(),
    });
    let save_probes = probed_keys(&save_s);
    let list_b = save_probes.iter().find(|(k, _)| *k == "save_file_list").expect("save_file_list").1;
    let bar_b = save_probes.iter().find(|(k, _)| *k == "save_file_scrollbar").expect("save_file_scrollbar").1;
    assert!((bar_b.width - SCROLL_BAR_WIDTH).abs() < 0.5);
    assert!(((bar_b.x + bar_b.width) - (list_b.x + list_b.width)).abs() <= 2.0);
}
