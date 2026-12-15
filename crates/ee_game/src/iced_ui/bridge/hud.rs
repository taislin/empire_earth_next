//! Live model adapter for the in-game HUD (`form 11`), and the executor of the in-game screens' actions (the
//! HUD and its dialogs: `run_in_game_action`, lane P3-3).

#[cfg(not(test))]
use super::super::actions::InGameAction;
#[cfg(not(test))]
use super::super::mailbox::mailbox;
#[cfg(not(test))]
use super::super::{chat_input, diplomacy, hud};

#[cfg(not(test))]
struct LiveHudHost<'a> {
    db: &'a hud::Form11Db,
    model: super::super::hud_model::HudModel,
    size: (f32, f32),
}

#[cfg(not(test))]
impl hud::HudHost for LiveHudHost<'_> {
    fn form_size(&mut self) -> (f32, f32) {
        self.size
    }

    fn background_state(&mut self, bg: &hud::BgDef) -> Option<(bool, [f32; 4])> {
        Some((self.model.background_visible(bg), hud::layout_pixels(bg.rect_frac, self.form_size())))
    }

    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        if let Some(line) = self.model.label(control) {
            return line.to_owned();
        }
        self.db.initial_label(control, |id| self.string(id))
    }

    fn is_visible(&mut self, ctl: &hud::ControlDef) -> bool {
        self.model.visible(ctl)
    }

    fn control_rect(&mut self, ctl: &hud::ControlDef) -> Option<[f32; 4]> {
        let mut rect = ctl.layout_pixels(self.form_size());
        if super::super::hud_model::chat::slot(ctl.index).is_some() {
            let offset = self.model.chat.offset as f32;
            rect[1] += offset;
            rect[3] += offset;
        }
        Some(rect)
    }

    fn player_color(&self, control: u32) -> Option<[f32; 3]> {
        self.model.player_colors.get(&control).copied()
    }

    fn status_bar(&mut self, control: u32) -> Option<(i32, i32)> {
        self.status_bar_detail(control).map(|d| (d.cur, d.max))
    }

    fn status_bar_detail(&mut self, control: u32) -> Option<hud::StatusBarDetail> {
        // Fill sets the range and current value before showing any bar, including garrisons.
        self.model.bar(control)
    }

    fn blink_start(&self, control: u32) -> Option<u64> {
        self.model.blinking.get(&control).copied()
    }

    fn command_sprite(&self, control: u32) -> Option<u32> {
        self.model.command_sprite(control)
    }

    fn command_face(&mut self, control: u32) -> hud::CommandFace {
        self.model.command(control).unwrap_or_default()
    }

    fn attr_icon_indices(&mut self, control: u32) -> (Option<usize>, Option<usize>) {
        self.model.attr_icons(control)
    }

    fn unit_icon_bar(&mut self) -> hud::UnitIconBarSnapshot {
        let mut bar = std::mem::take(&mut self.model.icon_bar);
        for &index in &self.model.icon_selection.select_icons {
            if let Some(slot) = bar.slots.get_mut(index as usize) {
                slot.marked = true;
            }
        }
        bar
    }

    fn portrait(&mut self, width: f32) -> hud::PortraitFace {
        let mut portrait = self.model.portrait.face;
        if let Some(progress) = &mut portrait.progress.improvement {
            *progress = (*progress + 1.0 / width.max(1.0)).clamp(0.0, 1.0);
        }
        portrait
    }

    fn portrait_help(&mut self) -> [String; 2] {
        self.model.portrait.help.clone()
    }

    fn dialog(&mut self) -> hud::DialogFrame {
        std::mem::take(&mut self.model.dialog.frame)
    }

    fn chat_line(&mut self, control: u32) -> Option<hud::ChatLine> {
        let slot = super::super::hud_model::chat::slot(control)?;
        let line = &self.model.chat.lines[slot];
        (line.expires > ee_base::plat_core::time::PlatTimeMilliseconds64()).then(|| line.clone())
    }

    fn improvement_help(&mut self, ctl: &hud::ControlDef) -> Option<String> {
        let improvement = self.model.improvement(ctl.index);
        let command = self.model.command_input(ctl.index);
        if improvement.is_none() && command.is_none() {
            return None;
        }
        let [left, top, right, bottom] = ctl.layout_pixels(self.size);
        let point = crate::gamecpp::msg_direct::mouse_position();
        if point.x < left || point.x > right || point.y < top || point.y > bottom {
            return None;
        }
        if let Some((target, _)) = command {
            return Some(crate::screens::status_button::hud_command_help(target));
        }
        crate::screens::upgrade::hud_help(improvement?)
    }

    fn control_help_id(&mut self, control: u32) -> u32 {
        self.model.help_ids.get(&control).copied().unwrap_or_default()
    }

    fn minimap(&mut self, rect_w: f32, rect_h: f32) -> hud::MinimapSnapshot {
        live_minimap(self.size, rect_w, rect_h)
    }

    fn covering_rects(&mut self) -> Vec<[f32; 4]> {
        std::mem::take(&mut self.model.covering_rects)
    }
}

#[cfg(not(test))]
pub(super) fn live_minimap((fw, fh): (f32, f32), rect_w: f32, rect_h: f32) -> hud::MinimapSnapshot {
    let (w, h) = (fw.round().max(1.0) as u32, fh.round().max(1.0) as u32);
    // GPU frames already receive their minimap pixels from the renderer.
    let cpu = !crate::rts::frame::is_wgpu_engine();
    let (point, snapshot) = crate::screens::ui_objects::manager()
        .and_then(|manager| {
            let session = &manager.session;
            session.minimap.visit(|map| {
                let point = crate::screens::mini_map::signal_point(map, session.camera.free());
                let snapshot = cpu.then(|| crate::screens::mm_direct::minimap_snapshot(map, w, h, rect_w, rect_h));
                (point, snapshot)
            })
        })
        .unwrap_or_default();
    // Release the map before acquiring the sprite lock.
    let flare = super::super::minimap_flare::current(point, w, h, rect_w, rect_h);
    match snapshot {
        Some((width, height, pixels, camera_lines)) => hud::MinimapSnapshot {
            source: hud::MinimapSource::CpuPixels { width, height, pixels },
            camera_lines,
            show_camera_lines: true,
            flare,
        },
        None => hud::MinimapSnapshot { flare, ..Default::default() },
    }
}

#[cfg(not(test))]
pub(crate) fn read_hud_snapshot() -> hud::Snapshot {
    // Take a consistent copy of the model in one lock. Localized strings and the minimap
    // resolve outside the lock, and the immutable layout is shared across frames.
    let (db, model) = mailbox(|m| (super::super::hud_model::layout(m).clone(), m.hud.clone()));
    let size = super::super::hud_model::form_size();
    hud::Snapshot::read_with_db(&mut LiveHudHost { db: &db, model, size }, &db)
}

#[cfg(not(test))]
pub(crate) fn dispatch_hud_action(action: hud::Action) {
    match action {
        hud::Action::MainGameEvent(event) => {
            use crate::screens::main_game::{EE_SCREENS_MG_CANCEL_UI_MODE, EE_SCREENS_MG_FLARE};
            use crate::screens::menus_ffi::Form;
            // Targeting still needs the world input form for mouse modes and placement previews.
            let mut host = match event {
                EE_SCREENS_MG_CANCEL_UI_MODE | EE_SCREENS_MG_FLARE => {
                    Form(crate::screens::ui_objects::main_game_form(), std::ptr::null_mut())
                }
                _ => Form::model(),
            };
            crate::screens::main_game_ffi::dispatch(&mut host, event);
        }
        hud::Action::OptionsEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::main_game_options_ffi::dispatch(&mut host, event);
        }
        hud::Action::Command { control, right_button, shift } => {
            super::super::hud_model::dispatch_command(control, right_button, shift);
        }
        hud::Action::SelectIdle { unit, shift } => {
            let Some(manager) = crate::screens::ui_objects::manager() else { return };
            crate::screens::hot_keys_ffi::select_idle(manager.owner, unit, shift, &manager.session.camera);
        }
        hud::Action::SavedGroup { group, click } => {
            let Some(saved) = mailbox(|m| m.hud.saved_groups.get(group as usize).copied()) else { return };
            crate::screens::shells_saved::hud_saved_group_click(
                &mut crate::screens::game_cpp::Ffi,
                group,
                click,
                saved.occupied,
                super::super::hud_model::record_saved_group,
            );
        }
        hud::Action::CancelPortrait { top } => {
            let Some(manager) = crate::screens::ui_objects::manager() else { return };
            if let Some(id) = mailbox(|m| m.hud.portrait.unit_id) {
                crate::screens::portrait_ffi::cancel_hud(manager.owner, id, top);
            }
        }
        hud::Action::Upgrade { control, right_button } => {
            let Some(mut improvement) = mailbox(|m| m.hud.improvement(control)) else { return };
            let last = improvement.last_message;
            crate::screens::upgrade::dispatch_hud(&mut improvement, right_button);
            if improvement.last_message != last {
                mailbox(|m| m.hud.record_refusal(control, improvement.last_message));
            }
        }
        hud::Action::Minimap { event, size_fraction, border } => {
            use crate::screens::mini_map_calls::{hud_target, HudTarget};
            let Some(manager) = crate::screens::ui_objects::manager() else { return };
            let Some(target) =
                hud_target(&mut crate::screens::game_cpp::Ffi, &manager.session.minimap, event, size_fraction, border)
            else {
                return;
            };
            match target {
                HudTarget::Queued(action) => crate::screens::actions_ffi::post_minimap(action),
                HudTarget::Flare { x, y } => {
                    crate::screens::ui14a_direct::mm_send_flare(x, y);
                    crate::screens::uit_direct::mm_pointer_clear();
                    crate::screens::main_form_ffi::set_ui_state_of(crate::screens::ui_objects::main_game_form(), 0);
                }
            }
        }
        hud::Action::UnitIconClick(click) => {
            // Game sends can re-enter the UI. Only collecting a mark mutates this input state.
            let (mut selection, count) = mailbox(|m| (m.hud.icon_selection.clone(), m.hud.icon_count));
            let before = selection.select_ids.len();
            selection.hud_click(&mut crate::screens::icon_bar::HudInput, count, click);
            if selection.select_ids.len() != before {
                mailbox(|m| m.hud.icon_selection = selection);
            }
        }
        hud::Action::FinishIconSelection => {
            let mut selection = mailbox(|m| {
                let selection = &mut m.hud.icon_selection;
                let show_cargo = selection.show_cargo;
                std::mem::replace(
                    selection,
                    crate::screens::icon_bar::IconSelection { show_cargo, ..Default::default() },
                )
            });
            selection.finish(&mut crate::screens::icon_bar::HudInput);
        }
    }
}

/// Execute one in-game action under the frame and world locks.
#[cfg(not(test))]
pub(super) fn run_in_game_action(action: InGameAction) {
    match action {
        InGameAction::PauseMenuEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::main_game_options_ffi::dispatch(&mut host, event);
        }
        InGameAction::ChatEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form::model();
            crate::screens::chat_ffi::dispatch(&mut host, event);
        }
        InGameAction::Hud(act) => dispatch_hud_action(act),
        InGameAction::Diplomacy(act) => match act {
            // the box set on the screen's model, which fires the event its open hung on the check or uncheck
            diplomacy::Action::ToggleCheckbox { control, checked } => {
                crate::screens::diplomacy_ffi::set_checked(control, checked);
            }
            // the clicked button is the event's entity (its index, the model's)
            diplomacy::Action::TributeClick { control, event } => {
                diplomacy::with_model(|m| m.set_entity(control));
                let mut host = crate::screens::menus_ffi::Form::model();
                crate::screens::diplomacy_ffi::dispatch(&mut host, event);
            }
            diplomacy::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form::model();
                crate::screens::diplomacy_ffi::dispatch(&mut host, event);
            }
        },
        InGameAction::DebugSound(message) => crate::screens::debug_sound_ffi::run(message),
        InGameAction::ChatInput(act) => match act {
            chat_input::Action::SetEditText(text) => {
                use crate::screens::menus::MenuHost;
                let mut host = crate::screens::menus_ffi::Form::model();
                host.set_edit_text(chat_input::CTL_EDIT, text.as_bytes());
            }
            // the radio checked on the screen's model, which fires the event its open hung on the radio's check
            // (the recipients' chat type), as the toolkit's radio did
            chat_input::Action::SelectRecipient(control) => {
                let mut host = crate::screens::menus_ffi::Form::model();
                host.op(crate::screens::settings_form::EE_SCREENS_OP_CHECK_RADIO, control, 0, 0, 0);
            }
            chat_input::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form::model();
                crate::screens::chat_ffi::dispatch(&mut host, event);
            }
        },
    }
}
