//! Live toolkit host adapter for the in-game HUD (`form 11`), and the executor of the in-game screens' actions (the
//! HUD and its dialogs: `run_in_game_action`, lane P3-3).

#[cfg(not(test))]
use ee_ui::direct::{self, Cpp};

#[cfg(not(test))]
use super::super::actions::InGameAction;
#[cfg(not(test))]
use super::super::mailbox::mailbox;
#[cfg(not(test))]
use super::super::{chat_input, diplomacy, hud};

#[cfg(not(test))]
pub(super) struct LiveHudHost(pub(super) Cpp);

#[cfg(not(test))]
impl hud::HudHost for LiveHudHost {
    fn form_size(&mut self) -> (f32, f32) {
        direct::form_rect(self.0).map(|r| (r.width(), r.height())).unwrap_or((1024.0, 768.0))
    }

    fn background_state(&mut self, bg_id: u32) -> Option<(bool, [f32; 4])> {
        let bg = direct::form_background_by_id(self.0, bg_id);
        if bg.is_null() {
            return None;
        }
        direct::with_background(bg, |b| {
            (b.mIsVisible, [b.mRectangle.left, b.mRectangle.top, b.mRectangle.right, b.mRectangle.bottom])
        })
    }

    fn string(&mut self, id: u32) -> String {
        crate::screens::hud_direct::resource_string(id as i64)
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(&crate::screens::hud_direct::label_text(ctl)).into_owned()
    }

    fn is_visible(&mut self, control: u32) -> bool {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return false;
        }
        let (shown, id) = direct::with_fields(ctl, |f| (f.mDisplayMode == 1, f.mId)).unwrap_or((false, 0));
        if !shown {
            return false;
        }
        let group = direct::form_entity_group_by_id(self.0, id);
        if !group.is_null() && direct::group_call(group, ee_ui::groupobj::EeUiEntityGroupCall::IsEnabled, 0) == 0 {
            return false;
        }
        true
    }

    fn control_rect(&mut self, control: u32) -> Option<[f32; 4]> {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return None;
        }
        direct::with_fields(ctl, |f| [f.mRectangle.left, f.mRectangle.top, f.mRectangle.right, f.mRectangle.bottom])
    }

    fn is_pressed(&mut self, control: u32) -> bool {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return false;
        }
        direct::with_fields(ctl, |f| f.mLeftButtonDown).unwrap_or(false)
    }

    fn status_bar(&mut self, control: u32) -> Option<(i32, i32)> {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() || !direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false) {
            return None;
        }
        let refs = crate::screens::uit_direct::hud_status_bar_refs(ctl);
        let target = if !refs.bar.is_null() { refs.bar } else { ctl };
        let mut f = [0.0f32; 4];
        let cur = direct::status_call(target, ee_ui::statusobj::EeUiStatusBarCall::CurrentRangeValue, 0, 0, &mut f)?;
        let max = direct::status_call(target, ee_ui::statusobj::EeUiStatusBarCall::MaxRange, 0, 0, &mut f)?;
        Some((cur as i32, max as i32))
    }

    fn status_bar_detail(&mut self, control: u32) -> Option<hud::StatusBarDetail> {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() || !direct::with_fields(ctl, |f| f.mDisplayMode != 0).unwrap_or(false) {
            return None;
        }
        let refs = crate::screens::uit_direct::hud_status_bar_refs(ctl);
        let (cur, max) = if !refs.bar.is_null() {
            let mut f = [0.0f32; 4];
            let c = direct::status_call(refs.bar, ee_ui::statusobj::EeUiStatusBarCall::CurrentRangeValue, 0, 0, &mut f)
                .unwrap_or(0) as i32;
            let m = direct::status_call(refs.bar, ee_ui::statusobj::EeUiStatusBarCall::MaxRange, 0, 0, &mut f)
                .unwrap_or(0) as i32;
            (c, m)
        } else {
            (0, 0)
        };
        let value_bottom = if !refs.value_bottom.is_null() {
            String::from_utf8_lossy(&crate::screens::hud_direct::label_text(refs.value_bottom)).into_owned()
        } else {
            String::new()
        };
        let value_top = if !refs.value_top.is_null() {
            String::from_utf8_lossy(&crate::screens::hud_direct::label_text(refs.value_top)).into_owned()
        } else {
            String::new()
        };
        let (icon_index, color_code) = mailbox(|m| {
            (
                m.hud_box_visuals.bar_icons.get(&control).copied(),
                m.hud_box_visuals.bar_colors.get(&control).copied().unwrap_or(3),
            )
        });
        Some(hud::StatusBarDetail { cur, max, value_top, value_bottom, icon_index, color_code, enabled: refs.enabled })
    }

    fn button_icon_id(&mut self, control: u32) -> Option<i32> {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return None;
        }
        if control == hud::CTL_PORTRAIT {
            return crate::screens::uit_direct::hud_portrait_icon_id(ctl);
        }
        let is_cmd = (hud::CTL_ACTION_FIRST..hud::CTL_ACTION_FIRST + hud::CTL_ACTION_COUNT as u32).contains(&control)
            || (110..=205).contains(&control);
        if is_cmd {
            return crate::screens::uit_direct::hud_status_button_state(ctl).icon_id;
        }
        None
    }

    fn button_disabled(&mut self, control: u32) -> bool {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return false;
        }
        let is_cmd = (hud::CTL_ACTION_FIRST..hud::CTL_ACTION_FIRST + hud::CTL_ACTION_COUNT as u32).contains(&control)
            || (110..=205).contains(&control);
        if is_cmd {
            let st = crate::screens::uit_direct::hud_status_button_state(ctl);
            return st.draw_icon && !st.available;
        }
        false
    }

    fn button_queue_count(&mut self, control: u32) -> i32 {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return 0;
        }
        let is_cmd = (hud::CTL_ACTION_FIRST..hud::CTL_ACTION_FIRST + hud::CTL_ACTION_COUNT as u32).contains(&control)
            || (110..=205).contains(&control);
        if is_cmd {
            let st = crate::screens::uit_direct::hud_status_button_state(ctl);
            if st.show_count {
                st.count
            } else {
                0
            }
        } else {
            0
        }
    }

    fn attr_icon_indices(&mut self, control: u32) -> (Option<usize>, Option<usize>) {
        mailbox(|m| m.hud_box_visuals.attr_icons.get(&control).copied().unwrap_or((None, None)))
    }

    fn unit_icon_bar(&mut self) -> hud::UnitIconBarSnapshot {
        mailbox(|m| m.hud_icon_bar.clone())
    }

    fn portrait_progress(&mut self) -> hud::PortraitProgress {
        let ctl = direct::control(self.0, hud::CTL_PORTRAIT);
        if ctl.is_null() {
            return hud::PortraitProgress::default();
        }
        let rect = self.control_rect(hud::CTL_PORTRAIT).unwrap_or([0.0; 4]);
        let (training, improvement) = crate::screens::uit_direct::hud_portrait_progress(ctl, rect);
        hud::PortraitProgress { training, improvement }
    }

    fn control_help_id(&mut self, control: u32) -> u32 {
        let ctl = direct::control(self.0, control);
        if ctl.is_null() {
            return 0;
        }
        direct::with_fields(ctl, |f| f.mStringTableID).unwrap_or(0)
    }

    fn minimap(&mut self, rect_w: f32, rect_h: f32) -> hud::MinimapSnapshot {
        // When the wgpu renderer is active, the graphics thread feeds the zero-readback GPU minimap view once per
        // frame (`rts::frame::poll_gpu_minimap`), so skip redundant CPU compositing on the UI thread.
        if crate::rts::frame::is_wgpu_engine() {
            return hud::MinimapSnapshot::default();
        }
        let (fw, fh) = self.form_size();
        match crate::screens::mm_direct::minimap_snapshot(
            fw.round().max(1.0) as u32,
            fh.round().max(1.0) as u32,
            rect_w,
            rect_h,
        ) {
            Some((width, height, pixels, camera_lines)) => hud::MinimapSnapshot {
                source: hud::MinimapSource::CpuPixels { width, height, pixels },
                camera_lines,
                show_camera_lines: true,
            },
            None => hud::MinimapSnapshot::default(),
        }
    }

    fn covering_rects(&mut self) -> Vec<[f32; 4]> {
        use ee_ui::managerobj::EeUiManagerCall;
        let manager = direct::manager_of(self.0);
        if manager.is_null() {
            return Vec::new();
        }
        let count = direct::manager_call(manager, EeUiManagerCall::FormCount, 0, 0, 0).max(0);
        let mut above = false;
        let mut rects = Vec::new();
        for i in 0..count {
            let form = direct::manager_stacked_form(manager, i as usize);
            if form.is_null() {
                continue;
            }
            if form == self.0 {
                above = true;
                continue;
            }
            if above && direct::manager_is_form_visible(manager, form) {
                if let Some(r) = direct::form_rect(form) {
                    rects.push([r.left, r.top, r.right, r.bottom]);
                }
            }
        }
        rects
    }
}

#[cfg(not(test))]
pub(crate) fn read_hud_snapshot(form: Cpp) -> hud::Snapshot {
    let db = mailbox(|m| {
        if m.hud_db.is_none() {
            let loaded = hud::Form11Db::load_from_root(std::path::Path::new("."))
                .unwrap_or_else(|e| panic!("failed to load form 11 UI tables: {e}"));
            m.hud_db = Some(loaded);
        }
        m.hud_db.clone().expect("hud_db initialized")
    });
    hud::Snapshot::read_with_db(&mut LiveHudHost(form), &db)
}

#[cfg(not(test))]
pub(crate) fn dispatch_hud_action(form: Cpp, action: hud::Action) {
    use ee_ui::controlobj::EeUiControlSlot as S;
    use ee_ui::ctlslots::{slot_of, NO_F};
    use ee_ui::formobj::EeUiFormCall;

    let set_form_mouse = |x: f32, y: f32| {
        let mut pts = [x, y, 0.0, 0.0];
        direct::form_call_f(form, EeUiFormCall::UpdateMouseLocation, 0, 0, &mut pts);
    };

    match action {
        hud::Action::MainGameEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::main_game_ffi::dispatch(&mut host, event);
        }
        hud::Action::OptionsEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::main_game_options_ffi::dispatch(&mut host, event);
        }
        hud::Action::TriggerControl { control, right_button, shift } => {
            let ctl = direct::control(form, control);
            if !ctl.is_null() {
                if let Some(r) = direct::with_fields(ctl, |f| {
                    [f.mRectangle.left, f.mRectangle.top, f.mRectangle.right, f.mRectangle.bottom]
                }) {
                    set_form_mouse((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
                }
                run_trigger_control(right_button, shift, |is_right, modifiers| {
                    if !crate::screens::status_button::dispatch_live_click(form, ctl, is_right, modifiers) {
                        if is_right {
                            slot_of(ctl, S::MouseRButtonUp, 0, 0, &NO_F);
                        } else {
                            slot_of(ctl, S::ButtonUp, 0, 0, &NO_F);
                        }
                    }
                });
            }
        }
        hud::Action::Minimap(ev) => {
            let ctl = direct::control(form, hud::CTL_MINIMAP);
            if !ctl.is_null() {
                if let Some(r) = direct::with_fields(ctl, |f| {
                    [f.mRectangle.left, f.mRectangle.top, f.mRectangle.right, f.mRectangle.bottom]
                }) {
                    let mx = r[0] + ev.u.clamp(0.0, 1.0) * (r[2] - r[0]);
                    let my = r[1] + ev.v.clamp(0.0, 1.0) * (r[3] - r[1]);
                    set_form_mouse(mx, my);
                }
                match ev.button {
                    ee_iced::MinimapButton::Right => {
                        slot_of(ctl, S::MouseRButtonDown, 0, 0, &NO_F);
                        slot_of(ctl, S::MouseRButtonUp, 0, 0, &NO_F);
                    }
                    ee_iced::MinimapButton::Left => {
                        slot_of(ctl, S::MouseLButtonDown, 0, 0, &NO_F);
                        slot_of(ctl, S::MouseLButtonUp, 0, 0, &NO_F);
                    }
                }
            }
        }
        hud::Action::UnitIconClick(click) => {
            let ctl = direct::control(form, hud::CTL_UNIT_ICON_BAR);
            if !ctl.is_null() {
                let (icon_w, spacing) = mailbox(|m| (m.hud_icon_bar.icon_w, m.hud_icon_bar.spacing));
                if let Some(r) = direct::with_fields(ctl, |f| {
                    [f.mRectangle.left, f.mRectangle.top, f.mRectangle.right, f.mRectangle.bottom]
                }) {
                    let w = if icon_w > 1.0 { icon_w } else { (r[3] - r[1]).max(1.0) };
                    let step = w * spacing.clamp(0.05, 1.0) + 1.0;
                    let mx = (r[0] + (click.slot as f32 + 0.5) * step).clamp(r[0], r[2]);
                    let my = (r[1] + r[3]) * 0.5;
                    set_form_mouse(mx, my);
                }
                if click.right_button {
                    slot_of(ctl, S::MouseRButtonUp, 0, 0, &NO_F);
                } else {
                    slot_of(ctl, S::MouseLButtonUp, 0, 0, &NO_F);
                }
            }
        }
    }
}

/// Dispatches a HUD control trigger (`ButtonUp` / `MouseRButtonUp`) with the captured `shift`
/// modifier forwarded explicitly via [`crate::screens::status_button::ClickModifiers`].
pub(crate) fn run_trigger_control(
    right_button: bool,
    shift: bool,
    invoke_slot: impl FnOnce(bool, crate::screens::status_button::ClickModifiers),
) {
    invoke_slot(right_button, crate::screens::status_button::ClickModifiers { shift: Some(shift) });
}

/// One in-game action on `form` (the UI's lock held).
#[cfg(not(test))]
pub(super) fn run_in_game_action(form: Cpp, action: InGameAction) {
    match action {
        InGameAction::PauseMenuEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::main_game_options_ffi::dispatch(&mut host, event);
        }
        InGameAction::ChatEvent(event) => {
            let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
            crate::screens::chat_ffi::dispatch(&mut host, event);
        }
        InGameAction::Hud(act) => dispatch_hud_action(form, act),
        InGameAction::Diplomacy(act) => match act {
            diplomacy::Action::ToggleCheckbox { control, checked, event } => {
                let entity = direct::form_control_by_id(form, control);
                let mut host = crate::screens::menus_ffi::Form(form, entity);
                host.op(crate::screens::settings_form::EE_SCREENS_OP_SET_CHECKBOX, control, checked as u32, 0, 0);
                crate::screens::diplomacy_ffi::dispatch(&mut host, event);
            }
            diplomacy::Action::TributeClick { control, event } => {
                let entity = direct::form_control_by_id(form, control);
                let mut host = crate::screens::menus_ffi::Form(form, entity);
                crate::screens::diplomacy_ffi::dispatch(&mut host, event);
            }
            diplomacy::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::diplomacy_ffi::dispatch(&mut host, event);
            }
        },
        InGameAction::ChatInput(act) => match act {
            chat_input::Action::SetEditText(text) => {
                use crate::screens::menus::MenuHost;
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.set_edit_text(chat_input::CTL_EDIT, text.as_bytes());
            }
            chat_input::Action::SelectRecipient { control, event } => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                host.op(crate::screens::settings_form::EE_SCREENS_OP_CHECK_RADIO, control, 0, 0, 0);
                crate::screens::chat_ffi::dispatch(&mut host, event);
            }
            chat_input::Action::Event(event) => {
                let mut host = crate::screens::menus_ffi::Form(form, std::ptr::null_mut());
                crate::screens::chat_ffi::dispatch(&mut host, event);
            }
        },
    }
}
