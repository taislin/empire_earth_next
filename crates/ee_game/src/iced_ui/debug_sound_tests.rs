use super::*;
use crate::screens::debug_sound::{self, DebugSoundHost, Values};
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

fn panel(db: &UiDb) -> Panel {
    let string = |id| ee_base::util::strings::resource_string(id).unwrap().to_string();
    let texts = Texts { close: string(30228), names: std::array::from_fn(|slot| string(29800 + slot as u16)) };
    Panel::new(db, texts, theme::synthetic_control_skins().slider).unwrap()
}

#[test]
fn panel_routes_all_database_controls() {
    theme::load_test_fonts();
    let db = UiDb::repo();
    let panel = panel(&db);
    assert_eq!(db.controls_of(FORM).count(), RECTS.len());
    for size in [Size::new(800.0, 600.0), Size::new(1024.0, 768.0)] {
        let layout = TextLayout {
            fonts: &panel.cache,
            window_height: size.height,
            designed_height: panel.fonts.designed_height(FORM),
        };
        let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
        let found = ee_iced::probe::probe(panel.view::<Cpu>(size), size, &mut renderer);
        assert_eq!(found.len(), 11);
        for (slot, &key) in SLIDERS.iter().enumerate() {
            let index = 1 + 3 * slot as u32;
            let slider = db.control(key).unwrap();
            assert_eq!((slider.form, slider.form_index, slider.range), (FORM, index, [0, 100, 0]));
            for label in [index + 1, index + 2] {
                assert_eq!(db.control_at(FORM, label).unwrap().strings[0], 29800 + slot as i32);
                let rect = Panel::label_rect(label as usize, size);
                if slot < SLIDERS.len() - 1 {
                    let next = Panel::label_rect(label as usize + 3, size);
                    assert!(rect.x + rect.width <= next.x + 1.0);
                }
                let text = &panel.texts.names[slot];
                let font = panel.label_font(label as usize, text, &layout, rect);
                let width = layout.font(font, rect, 0.0).unwrap().measure(text) as f32;
                assert!(width <= rect.width, "{text} exceeds its column at {size:?}");
            }
            let bounds = found.iter().find(|p| p.key == key).unwrap().bounds;
            assert_eq!(bounds, scale_frac_rect(RECTS[index as usize], size));
            let mut ui = Simulator::with_size(Settings::default(), size, panel.view::<Cpu>(size));
            let center = bounds.center();
            ui.point_at(center);
            ui.simulate(ee_iced::events::click_at(center));
            let message = Message::Adjust { slot, range: 50 };
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![message.clone()]);
            let event = db.control_events_at(FORM, index).next().unwrap();
            assert_eq!(event.trigger, 1000);
            assert_eq!(
                message.event(),
                Some((crate::screens::factories::control_event_for(event.event_id, true, false), Some(50)))
            );
        }
        let mut ui: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), size, panel.view::<Cpu>(size));
        ui.click("OK").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Message::Close]);
        assert_eq!(db.control_at(FORM, 0).unwrap().strings[0], 30228);
        assert_eq!(db.control_events_at(FORM, 0).next().unwrap().event_id, 117);
        assert_eq!(control_event(0), Some(debug_sound::EE_SCREENS_DSU_HIDE));
    }
}

#[derive(Default)]
struct Host {
    selected: bool,
    range: Option<i32>,
    values: Values,
    volume: Option<f32>,
}

impl DebugSoundHost for Host {
    fn select_sound(&mut self, _: u32) -> bool {
        self.selected
    }
    fn slider_value(&mut self) -> Option<i32> {
        self.range
    }
    fn set_volume(&mut self, volume: f32) {
        self.volume = Some(volume);
    }
    fn show_value(&mut self, id: u32, value: i32) {
        self.values.set(id, value);
    }
    fn close(&mut self) {
        unreachable!()
    }
}

#[test]
fn only_selected_sounds_change_their_value_labels() {
    let mut panel = panel(&UiDb::repo());
    let mut host = Host::default();
    for slot in 0..10 {
        let range = slot as i32 * 10;
        let (event, value) = panel.update(Message::Adjust { slot, range }).unwrap().event().unwrap();
        host.range = value;
        host.selected = false;
        let before = host.values;
        assert_eq!(debug_sound::dispatch(&mut host, event), Some(3));
        assert_eq!(host.values, before);
        assert_eq!(panel.ranges[slot], range);
        host.selected = true;
        assert_eq!(debug_sound::dispatch(&mut host, event), Some(0));
        assert_eq!(host.volume, Some((100 - range) as f32 * 0.01));
        panel.show_values(host.values);
        assert_eq!(panel.values.0[slot], Some((100 - range) as u8));
    }
    assert_eq!(panel.update(Message::Adjust { slot: 10, range: 50 }), None);
    assert_eq!(panel.update(Message::Adjust { slot: 1, range: 101 }), None);
}

#[test]
fn pixels_and_layout_of_adjusted_sounds() {
    theme::load_test_fonts();
    let mut panel = panel(&UiDb::repo());
    let mut values = Values::default();
    for (slot, range) in [0, 10, 20, 30, 40, 50, 60, 70, 80, 100].into_iter().enumerate() {
        panel.update(Message::Adjust { slot, range }).unwrap();
        values.0[slot] = Some((100 - range) as u8);
    }
    panel.show_values(values);
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("debug_sound", |size| panel.view::<Cpu>(size));
    let size = Size::new(1024.0, 768.0);
    let mut ui = Simulator::with_size(Settings::default(), size, panel.view::<Cpu>(size));
    crate::iced_ui::golden::check(&mut ui, "debug_sound_panel");
}

#[test]
fn panel_stacks_over_gameplay_and_discards_labels_on_close() {
    use crate::iced_ui::{nav, ScreenId, FORM_MAIN_GAME};

    let game = [FORM_MAIN_GAME];
    let mut nav = nav::Nav::default();
    assert_eq!(nav::model_backed(FORM), Some(ScreenId::DebugSound));
    assert!(!crate::iced_ui::creates_toolkit_form(FORM));
    nav.push(ScreenId::DebugSound, &game);
    assert_eq!(nav.drawn(&game), vec![(ScreenId::DebugSound, 1)]);
    assert_eq!(nav.merged(&game), vec![FORM_MAIN_GAME, FORM]);
    let db = UiDb::repo();
    let first_value = db.control("ds_command_1_value").unwrap();
    assert_eq!(first_value.form_index, 3);
    assert_eq!(db.control_row(606), Some(first_value));
    let model = nav.model_of(FORM).unwrap();
    model.sound_values.set(606, 37);
    assert_eq!(model.sound_values.0[0], Some(37));
    assert_eq!(
        nav::control_event(ScreenId::DebugSound, 0, nav::GameState::default()),
        Some(debug_sound::EE_SCREENS_DSU_HIDE)
    );
    assert_eq!(nav.pop(&game), Some(ScreenId::DebugSound));
    assert!(nav.model_of(FORM).is_none());
    nav.push(ScreenId::DebugSound, &game);
    assert_eq!(nav.model_of(FORM).unwrap().sound_values, Values::default());
}
