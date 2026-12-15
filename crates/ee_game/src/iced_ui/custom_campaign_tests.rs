//! Unit tests (Levels 1–3) for the iced Custom Campaign Picker dialog (form 34, `choose_custom_campaign_form`).

use super::*;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

fn sample_snapshot(selected: Option<usize>) -> Snapshot {
    Snapshot {
        title: "Choose Custom Campaign".into(),
        list_label: "Campaigns".into(),
        description_label: "Description".into(),
        ok_label: "OK".into(),
        cancel_label: "Cancel".into(),
        campaigns: vec!["Rise of Rome".into(), "Age of Conquest".into(), "Space Odyssey".into()],
        selected,
        description: match selected {
            Some(1) => "Lead your empire across the medieval world.".into(),
            _ => "Conquer the Mediterranean as Julius Caesar.".into(),
        },
    }
}

fn simulator(s: &CustomCampaignDialog) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn selection_fires_once_before_confirmation() {
    let mut model = super::super::nav::Model::default();
    let list = CTL_CAMPAIGN_LIST;
    model.list_append(list, b"First");
    model.list_append(list, b"Second");
    model.set_selection_event(list, EVENT_SELECT);
    model.list_select(list, 0, false);
    let actions = [Action::SelectCampaign(1), Action::SelectCampaign(1), Action::Event(EE_SCREENS_CC_OK)];
    let events: Vec<_> = actions.into_iter().filter_map(|action| action.apply(&mut model)).collect();
    assert_eq!(events, [EVENT_SELECT, EE_SCREENS_CC_OK]);
    assert_eq!(model.list_selection(list), 1);
}

#[test]
fn update_dispatches_select_ok_and_cancel() {
    theme::load_test_fonts();
    let mut s = CustomCampaignDialog::new(Assets::synthetic(), sample_snapshot(Some(0)));
    assert_eq!(s.update(Message::SelectCampaign(2)), Some(Action::SelectCampaign(2)));
    assert_eq!(s.selected(), Some(2));
    assert_eq!(s.update(Message::SelectCampaign(99)), None);
    assert_eq!(s.selected(), Some(2));
    assert_eq!(s.update(Message::Ok), Some(Action::Event(EE_SCREENS_CC_OK)));
    assert_eq!(s.update(Message::Cancel), Some(Action::Event(EE_SCREENS_CC_CANCEL)));
}

#[test]
fn snapshot_read_populates_campaigns_and_description() {
    let mut model = crate::iced_ui::nav::Model::default();
    model.list_append(CTL_CAMPAIGN_LIST, b"Alpha");
    model.list_append(CTL_CAMPAIGN_LIST, b"Beta");
    model.list_select(CTL_CAMPAIGN_LIST, 1, false);
    model.set_label(CC_DESCRIPTION, b"Beta campaign desc");
    let mut snap = Snapshot::localized(|id| format!("S{id}"));
    snap.read_model(&model);
    assert_eq!(snap.title, "S7071");
    assert_eq!(snap.list_label, "S7043");
    assert_eq!(snap.description_label, "S7088");
    assert_eq!(snap.ok_label, "S7021");
    assert_eq!(snap.cancel_label, "S6023");
    assert_eq!(snap.campaigns, vec!["Alpha", "Beta"]);
    assert_eq!(snap.selected, Some(1));
    assert_eq!(snap.description, "Beta campaign desc");
}

#[test]
fn snapshot_read_handles_empty_list() {
    let mut snap = Snapshot::localized(|id| format!("S{id}"));
    snap.read_model(&Default::default());
    assert!(snap.campaigns.is_empty());
    assert_eq!(snap.selected, None);
}

// ---- Level 2: Interaction

#[test]
fn buttons_and_list_rows_click_and_probe_order_matches_toolkit() {
    theme::load_test_fonts();
    let s = CustomCampaignDialog::new(Assets::synthetic(), sample_snapshot(Some(0)));
    let mut ui = simulator(&s);
    ui.find("Choose Custom Campaign").expect("title");
    ui.find("Conquer the Mediterranean as Julius Caesar.").expect("description");
    ui.click("Age of Conquest").expect("campaign row");
    ui.click("OK").expect("OK button");
    ui.click("Cancel").expect("Cancel button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::SelectCampaign(1), Message::Ok, Message::Cancel]);

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(keys, vec!["campaign_list", "cancel", "ok"]);
    assert_eq!(found[0].bounds, list_box_rect(SIZE));
    assert_eq!(found[1].bounds, cancel_button_rect(SIZE));
    assert_eq!(found[2].bounds, ok_button_rect(SIZE));
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_first_and_second_selected() {
    theme::load_test_fonts();
    let first = {
        let s = CustomCampaignDialog::new(Assets::synthetic(), sample_snapshot(Some(0)));
        let mut ui = simulator(&s);
        check(&mut ui, "custom_campaign_first")
    };
    let second = {
        let s = CustomCampaignDialog::new(Assets::synthetic(), sample_snapshot(Some(1)));
        let mut ui = simulator(&s);
        check(&mut ui, "custom_campaign_second")
    };
    assert_ne!(first, second, "selecting a different campaign should change the rendered pixels");
}

#[test]
fn emitted_events_are_valid_toolkit_custom_campaign_events() {
    use crate::screens::custom_campaign::is_custom_campaign_event;
    let mut s = CustomCampaignDialog::new(Assets::synthetic(), sample_snapshot(Some(0)));
    assert!(is_custom_campaign_event(EVENT_SELECT));
    assert!(matches!(s.update(Message::Ok), Some(Action::Event(ev)) if is_custom_campaign_event(ev)));
    assert!(matches!(s.update(Message::Cancel), Some(Action::Event(ev)) if is_custom_campaign_event(ev)));
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = CustomCampaignDialog::new(Assets::synthetic(), sample_snapshot(Some(0)));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("custom_campaign", |size| s.view::<Cpu>(size));
}
