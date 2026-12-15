//! Own scenario editor state by world form and dispatch lifecycle, input and tab callbacks.
//! Posted actions retain the current editor for the duration of each callback.

use core::ffi::c_void;

use crate::screens::editor_form::*;
use crate::screens::editor_players::SeplHost;

struct Host;

impl EditorFormHost for Host {
    fn open_world(
        &mut self,
        camera: &ee_sim::world::camera_targets::CameraTargets,
        players: usize,
        scroll: usize,
    ) -> [f32; 4] {
        super::editor_sefmx::open_world(&mut super::editor_sefmx::cpp, camera, players, scroll)
    }
    fn new_scroll(&mut self) -> usize {
        super::editor_sefmx::new_scroll(&mut super::editor_sefmx::cpp)
    }

    fn preview_placement(
        &mut self,
        owner: &'static crate::sim_world::WorldCell,
        session: &ee_sim::world::game_hooks::SharedWorld,
    ) {
        crate::gamecpp::ghost_preview::preview_at(
            owner,
            session,
            ee_render::gfx::input_views::mouse_position().unwrap_or_default(),
        );
    }
    fn load_thread(
        &mut self,
        owner: &'static crate::sim_world::WorldCell,
        session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
    ) -> usize {
        super::editor_selt_direct::new(owner, session)
    }
    fn handle(&mut self, request: EditorHandle<'_>) -> usize {
        super::editor_sefmx::handle(&mut super::editor_sefmx::cpp, request)
    }

    fn scenario_text(&mut self, list: i32, index: usize, description: bool) -> Vec<u8> {
        super::editor_sefmx::scenario_text(&mut super::editor_sefmx::cpp, list, index, description).unwrap_or_default()
    }

    fn write_trigger_report(&mut self, text: &[u8]) {
        super::editor_sefmx_direct::write_trigger_report(text);
    }

    fn post_initial_tab(&mut self, tab: &EditorTab) -> bool {
        if !crate::screens::uit_globals::sh_has_user_interface() {
            return false;
        }
        crate::screens::ui14a_direct::sh_post_select_tab(tab.flag as u8, tab.group as i32);
        true
    }

    fn shortcut(&mut self, form: &EditorForm, group: u32, key: i32, modifiers: [i32; 2], events: [usize; 3]) {
        use super::editor_sefmx_direct::sefm_key;
        let [first, second] = modifiers.map(sefm_key);
        super::hud_shortcuts::live::Owner::Editor(form).register(
            group,
            sefm_key(key),
            [first, second, ee_base::input::hotkey::KEY_NONE],
            [events[0], events[1], events[2], 0],
            false,
        );
    }

    fn quick_file(&mut self, save: bool) {
        quick_file(save);
    }
}

impl SeplHost for Host {
    fn technology_lists(
        &mut self,
        request: crate::screens::editor_players::tech::Request,
    ) -> crate::screens::editor_players::tech::Lists {
        request.run()
    }

    fn player_changed(&mut self) {
        player_changed();
    }

    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        if op >= 800 {
            return super::editor_sefmx::compose(&mut super::editor_sefmx::cpp, op, p, i, f);
        }
        crate::screens::editor_world::host(op, i, f, |i, f| crate::screens::editor_direct::sepl(op, p, i, f))
    }
}

static EDITORS: registry::EditorRegistry = registry::EditorRegistry::new();

/// Publish the editor before building the tabs that access its model.
pub(crate) fn construct_editor(
    form: *mut c_void,
    owner: &'static crate::sim_world::WorldCell,
    session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
) {
    let shell = form as usize;
    construct(&mut super::editor_sefmx::cpp, shell, || {
        let editor = EDITORS.register(shell, owner, session);
        super::camera_ffi::ee_screens_camera_grab_reset(1);
        editor.build(&mut Host);
    });
}

/// The reader must not call the host or reenter the registry.
fn read_editor<T>(shell: usize, read: impl FnOnce(&EditorForm) -> T) -> Option<T> {
    EDITORS.read(shell, read)
}

/// During construction the editor is registered but the manager may still point at a different form.
pub(crate) fn building_model(shell: usize) -> SharedEditorModel {
    read_editor(shell, |form| form.model.clone()).expect("editor registered before building its controls")
}

pub(super) fn building_tab(
    shell: usize,
) -> (SharedEditorModel, &'static crate::sim_world::WorldCell, std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>) {
    read_editor(shell, |form| (form.model.clone(), form.owner, form.session.clone()))
        .expect("editor registered before building the tab")
}

/// A radio check can immediately run the elevation file callback. Publish the mode first.
pub(crate) fn select_map_mode(shell: usize, mode: crate::screens::editor_map::MapMode) {
    update_model(shell, |model| model.map_mode = mode);
}

/// Edit one form's state without accessing its controls. Do not call the host from the edit.
pub(crate) fn update_model(shell: usize, edit: impl FnOnce(&mut EditorModel)) {
    read_editor(shell, |form| edit(&mut form.model.lock()));
}

/// Capture the placement owner alongside the model edit. Rotation itself can reenter the editor.
pub(super) fn rotate_units(
    shell: usize,
    input: super::editor_unit::RotationInput,
) -> Option<(f32, &'static crate::sim_world::WorldCell, std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>)> {
    read_editor(shell, |form| {
        let angle = form.model.lock().unit_rotation.input(input)?;
        Some((angle, form.owner, form.session.clone()))
    })
    .flatten()
}

/// Resolve localized slider text outside the model lock and retain it for Store.
pub(crate) fn update_effect_slider(
    shell: usize,
    index: usize,
    edit: impl FnOnce(&mut crate::screens::editor_players::options::PlayerSlider),
) {
    let mut changed = None;
    update_model(shell, |model| {
        if let Some(slider) = model.trigger_draft.effect_sliders.get_mut(index) {
            edit(&mut slider.track);
            changed = Some(*slider);
        }
    });
    let Some((label, text)) = changed.and_then(|slider| {
        slider.caption(|id| crate::screens::hud_direct::resource_string(i64::from(id)).unwrap_or_default().to_vec())
    }) else {
        return;
    };
    update_model(shell, |model| {
        model.trigger_draft.effect_captions[label as usize].text = text.into();
    });
}

pub(crate) fn edit_clause(edit: crate::screens::editor_trigger::ClauseEdit) {
    let form = crate::screens::ui_objects::editor_form() as usize;
    let mut action = None;
    update_model(form, |model| action = model.trigger_rows.edit(edit));
    if let Some(action) = action {
        crate::screens::editor_tabsx::statement_action(form, action);
    }
}

pub(crate) fn change_trigger_options(update: impl FnOnce(&mut crate::screens::editor_trigger::TriggerOptions)) {
    update_model(crate::screens::ui_objects::editor_form() as usize, |model| update(&mut model.trigger_options));
}

/// Update one field without holding a model lock across any callbacks.
pub(crate) fn set_trigger_text(description: bool, bytes: &[u8]) {
    read_editor(crate::screens::ui_objects::editor_form() as usize, |form| {
        form.model.lock().trigger_draft.set(description, bytes);
    });
}

pub(crate) fn player_selector(shell: usize) -> crate::screens::editor_players::PlayerSelector {
    read_editor(shell, |form| form.model.lock().player_selector).unwrap_or_default()
}

/// Release the editor registry and model before the event refreshes Units and Tech.
pub(crate) fn choose_player(line: usize) {
    let shell = crate::screens::ui_objects::editor_form() as usize;
    if read_editor(shell, |form| form.model.lock().player_selector.select(line)) == Some(true) {
        player_changed();
    }
}

pub(crate) fn player_changed() {
    let shell = crate::screens::ui_objects::editor_form();
    if !shell.is_null() {
        crate::screens::scenario_editor_ffi::dispatch(
            shell as usize,
            crate::screens::scenario_editor::EE_SCREENS_SE_NEW_PLAYER,
        );
    }
}

pub(crate) fn game_options(shell: usize) -> Option<crate::screens::editor_players::options::GameOptions> {
    read_editor(shell, |form| form.model.lock().game_options)
}

pub(crate) fn diplomacy_grid(shell: usize) -> Option<(crate::screens::editor_players::DiplomacyGrid, usize)> {
    read_editor(shell, |form| {
        let model = form.model.lock();
        (model.diplomacy.clone(), model.player_counts.count() as usize)
    })
}

fn show_pair_help(id: i32, delay: u32) {
    record_help(crate::screens::hud_direct::resource_string(i64::from(id)).unwrap_or_default(), delay);
}

pub(crate) fn toggle_diplomacy(shell: usize, control: u32) {
    let mut help = None;
    update_model(shell, |model| {
        if let Some(stance) = model.diplomacy.toggle(control) {
            if model.diplomacy.hovered == Some(control) {
                help = Some(stance.help());
            }
        }
    });
    if let Some(id) = help {
        show_pair_help(id, 0);
    }
}

pub(crate) fn player_counts(shell: usize) -> crate::screens::editor_players::PlayerCounts {
    read_editor(shell, |form| form.model.lock().player_counts).unwrap_or_default()
}

pub(crate) fn technologies(
    shell: usize,
) -> Option<(crate::screens::editor_players::tech::Lists, u32, crate::screens::editor_players::TechFilter, bool)> {
    read_editor(shell, |form| {
        let model = form.model.lock();
        (model.tech_lists.clone(), model.player_selector.index() as u32, model.tech_filter, model.display_epochs)
    })
}

pub(crate) fn tech_filter(shell: usize) -> crate::screens::editor_players::TechFilter {
    read_editor(shell, |form| form.model.lock().tech_filter).unwrap_or_default()
}

pub(crate) fn player_slider(shell: usize, id: u32) -> Option<crate::screens::editor_players::options::PlayerSlider> {
    read_editor(shell, |form| form.model.lock().player_slider(id).copied()).flatten()
}

pub(crate) fn player_civ(shell: usize, row: usize) -> crate::screens::editor_players::civs::Civilization {
    read_editor(shell, |form| form.model.lock().player_civs[row].clone()).unwrap_or_default()
}

pub(crate) fn player_engine(shell: usize, row: usize) -> crate::screens::editor_players::engine::EngineChoice {
    read_editor(shell, |form| form.model.lock().player_engines[row]).unwrap_or_default()
}

pub(crate) fn player_epochs(shell: usize, row: usize) -> crate::screens::editor_players::epochs::EpochRange {
    read_editor(shell, |form| form.model.lock().player_epochs[row]).unwrap_or_default()
}

pub(crate) fn player_identity(shell: usize, player: usize) -> crate::screens::editor_players::PlayerIdentity {
    read_editor(shell, |form| form.model.lock().player_identities[player].clone()).unwrap_or_default()
}

pub(crate) fn player_resource(shell: usize, field: crate::screens::editor_players::PlayerResource) -> (bool, String) {
    read_editor(shell, |form| {
        let model = form.model.lock();
        let (shown, text) = field.read(&model.player_resources);
        (shown, text.to_owned())
    })
    .unwrap_or_default()
}

pub(crate) fn player_check(shell: usize, check: crate::screens::editor_players::PlayerCheck) -> (bool, bool) {
    read_editor(shell, |form| check.state(&form.model.lock().player_checks)).unwrap_or_default()
}

pub(crate) fn display_epochs(shell: usize) -> bool {
    read_editor(shell, |form| form.model.lock().display_epochs).unwrap_or_default()
}

pub(crate) fn set_display_epochs(shell: usize, shown: bool) {
    if let Some(group) = update_tech_lists(shell, |model| model.display_epochs = shown) {
        crate::screens::editor_calls::with_players(group, |tab, h| tab.rebuild_tech_lists(h));
    }
}

pub(crate) fn select_tech_filter(shell: usize, filter: crate::screens::editor_players::TechFilter) {
    if let Some(group) = update_tech_lists(shell, |model| model.tech_filter = filter) {
        crate::screens::editor_calls::with_players(group, |tab, h| tab.fill_tech_lists(h));
    }
}

/// Return the group after releasing the model lock. Rebuilding reenters the model for sort keys.
fn update_tech_lists(shell: usize, update: impl FnOnce(&mut EditorModel)) -> Option<usize> {
    read_editor(shell, |form| {
        update(&mut form.model.lock());
        form.get(EE_SCREENS_SEFM_GROUP + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_PLAYERS as u32)
    })
}

pub(crate) fn player_page(shell: usize) -> crate::screens::editor_players::PlayerPage {
    read_editor(shell, |form| form.model.lock().player_page).unwrap_or_default()
}

pub(crate) fn unit_palette(shell: usize) -> crate::screens::editor_unit::UnitPalette {
    read_editor(shell, |form| form.model.lock().unit_palette).unwrap_or_default()
}

pub(crate) fn unit_status(shell: usize) -> std::sync::Arc<crate::screens::editor_unit::status::UnitStatus> {
    read_editor(shell, |form| form.model.lock().unit_status.clone()).unwrap_or_default()
}

pub(crate) fn cargo(shell: usize) -> crate::screens::editor_unit::classes::Cargo {
    read_editor(shell, |form| form.model.lock().cargo.clone()).unwrap_or_default()
}

pub(crate) fn unit_classes(shell: usize) -> crate::screens::editor_unit::classes::UnitClasses {
    read_editor(shell, |form| form.model.lock().unit_classes.clone()).unwrap_or_default()
}

pub(crate) fn select_unit_class(shell: usize, line: usize) {
    use crate::screens::editor_calls::{segr_tab, seun_call};
    let group = read_editor(shell, |form| {
        if !form.model.lock().unit_classes.select(line) {
            return 0;
        }
        form.get(EE_SCREENS_SEFM_GROUP + 3)
    });
    if let Some(group) = group.filter(|&g| g != 0) {
        seun_call(segr_tab(group), crate::screens::editor_unit_ffi::EE_SCREENS_SEUN_SELECT, 0, 0);
    }
}

pub(crate) fn unit_filters(shell: usize) -> crate::screens::editor_unit::UnitFilters {
    read_editor(shell, |form| form.model.lock().unit_filters).unwrap_or_default()
}

pub(crate) fn select_unit_filter(shell: usize, filter: crate::screens::editor_unit::UnitFilter) {
    change_unit_list(shell, |model| filter.select(&mut model.unit_filters));
}

pub(crate) fn select_unit_palette(shell: usize, palette: crate::screens::editor_unit::UnitPalette) {
    change_unit_list(shell, |model| model.unit_palette = palette);
}

fn change_unit_list(shell: usize, change: impl FnOnce(&mut EditorModel)) {
    use crate::screens::editor_calls::{segr_tab, seun_call, EE_SCREENS_SEUN_REFRESH};
    let group = read_editor(shell, |form| {
        change(&mut form.model.lock());
        form.get(EE_SCREENS_SEFM_GROUP + 3)
    });
    // Refresh can trigger selection and placement callbacks. Release both locks first.
    if let Some(group) = group.filter(|&g| g != 0) {
        seun_call(segr_tab(group), EE_SCREENS_SEUN_REFRESH, 0, 0);
    }
}

pub(crate) fn unit_rotation(shell: usize) -> crate::screens::editor_unit::UnitRotation {
    read_editor(shell, |form| form.model.lock().unit_rotation).unwrap_or_default()
}

/// Copy the gesture, then draw without holding the editor or model lock.
pub(crate) fn draw_unit_command() {
    let command = read_editor(crate::screens::ui_objects::editor_form() as usize, |form| {
        let model = form.model.lock();
        model.unit_command.facing.map(|_| model.unit_command.clone())
    })
    .flatten();
    if let Some(command) = command {
        command.draw();
    }
}

pub(crate) fn editor_selection_box() -> Option<ee_base::math::types::GeRectangle> {
    read_editor(crate::screens::ui_objects::editor_form() as usize, |form| {
        let model = form.model.lock();
        model.unit_selection.outline().or_else(|| model.object_selection.outline())
    })
    .flatten()
}

/// The editor can be scaled after construction. Help popups and the minimap use the same live bounds.
pub(crate) fn editor_bounds() -> Option<ee_base::plat_ui::rect::UiRect> {
    super::world_form::get(super::ui_objects::editor_form()).map(|form| form.rectangle())
}

pub(crate) fn editor_snapshot() -> EditorModel {
    read_editor(crate::screens::ui_objects::editor_form() as usize, EditorForm::snapshot).unwrap_or_default()
}

pub(crate) fn editor_handle(slot: u32) -> usize {
    read_editor(crate::screens::ui_objects::editor_form() as usize, |form| form.get(slot)).unwrap_or_default()
}

pub(crate) fn select_tab(index: u32) {
    if let Some(tab) = EDITOR_TABS.get(index as usize) {
        select_group(tab.flag, index as usize);
    }
}

/// The UI message supplies the group flag separately from the page index.
/// Selection can reenter the editor through the outgoing tab's save callbacks.
pub(crate) fn select_group(flag: u32, index: usize) {
    if let Some(form) = EDITORS.current() {
        form.select_tab(&mut Host, flag, index);
    }
}

/// The UI bridge and the scripted editor issue the same commands without looking up a button.
pub(crate) fn quick_file(save: bool) {
    let shell = crate::screens::ui_objects::editor_form() as usize;
    let Some(owner) = read_editor(shell, |form| form.quick_action.load(core::sync::atomic::Ordering::Relaxed)) else {
        return;
    };
    if owner != 0 {
        crate::screens::editor_whole_ffi::quick_file(owner, save);
    }
}

pub(crate) fn record_help(bytes: &[u8], delay_ms: u32) {
    let now = ee_base::plat_core::time::PlatTimeMilliseconds64();
    update_model(crate::screens::ui_objects::editor_form() as usize, |model| model.help.hover(bytes, delay_ms, now));
}

pub(crate) fn set_load_text(bytes: &[u8]) {
    update_model(crate::screens::ui_objects::editor_form() as usize, |model| model.status.set(bytes));
}

pub(crate) fn show_panels(show: bool) {
    let shell = crate::screens::ui_objects::editor_form() as usize;
    let mut next = None;
    update_model(shell, |model| next = model.viewport.request(!show));
    if let Some(rect) = next {
        crate::screens::editor_whole_ffi::post_viewport(rect, show);
    }
}

/// Copy the latest drag while the form remains in the registry.
pub(crate) fn unit_selection() -> Option<crate::screens::editor_object::selection::Selection> {
    read_editor(crate::screens::ui_objects::editor_form() as usize, |form| form.model.lock().unit_selection)
}

/// World actions and the paint area share the live editor's brush.
pub(crate) fn update_brush(edit: impl FnOnce(&mut EditorBrush)) {
    update_model(crate::screens::ui_objects::editor_form() as usize, |model| edit(&mut model.brush));
}

pub(crate) fn update_input(world: &super::world_form::WorldForm, pass: super::ui_helpers::WorldInput) {
    use super::ui_helpers::WorldInput;
    EDITORS.dispatch(world.address(), |editor| match pass {
        WorldInput::Keyboard => {
            if editor.update_keyboard(&mut Host) {
                super::hud_shortcuts::live::Owner::Editor(editor).dispatch();
            }
        }
        WorldInput::Mouse => {
            if editor.update_mouse(&mut Host) {
                super::camera_ffi::pointer(super::camera::View::Editor);
            }
        }
    });
}

/// The shared world form handles activation and deactivation.
pub(crate) fn editor_slot(world: &super::world_form::WorldForm, slot: super::world_form::Slot) -> Option<isize> {
    use super::world_form::Slot;
    match slot {
        Slot::Activate | Slot::Deactivate => None,
        Slot::Destroy => {
            EDITORS.destroy(world.address(), destroy_editor)?;
            Some(0)
        }
        Slot::Open => EDITORS.dispatch(world.address(), |editor| {
            editor.open(&mut Host);
            0
        }),
        Slot::Close => EDITORS.dispatch(world.address(), |editor| {
            super::editor_sefmx::close(&mut super::editor_sefmx::cpp, &editor.session.camera);
            0
        }),
        Slot::CopyData => EDITORS.dispatch(world.address(), |editor| {
            editor.copy_data(&mut Host);
            0
        }),
    }
}

/// Keep the editor available to action callbacks until all owned resources are released.
fn destroy_editor(form_state: &EditorForm) {
    form_state.destroy(&mut Host);
    super::camera_ffi::ee_screens_camera_grab_reset(1);
    let shortcuts = core::mem::take(&mut *form_state.shortcuts.lock().unwrap_or_else(|e| e.into_inner()));
    super::hud_shortcuts::live::destroy(shortcuts);
}

/// Some actions fire before the manager publishes the newly constructed editor.
pub(crate) fn active_handle(slot: u32) -> usize {
    EDITORS.current().map_or(0, |form| form.get(slot))
}

pub(crate) fn tab_group(shell: usize, tab: u32) -> usize {
    EDITORS.tab_group(shell, tab)
}

pub(crate) fn exit_after_save() {
    if let Some(form) = EDITORS.current() {
        form.set(EE_SCREENS_SEFM_EXIT_AFTER_SAVE, 1);
    }
}

pub(crate) fn selected_unit_count() -> u32 {
    EDITORS.current().map_or(0, |editor| editor.selected_count() as u32)
}

pub(crate) fn selected_unit_id(index: u32) -> u32 {
    EDITORS.current().map_or(u32::MAX, |editor| editor.selected_id(index as usize))
}

/// The selected ID and its registry belong to the same editor, even if
/// another form becomes active before the caller acts on the selection.
pub(super) fn selected_unit(index: u32) -> usize {
    let Some(editor) = EDITORS.current() else { return 0 };
    let id = editor.selected_id(index as usize);
    editor.owner.inspect(std::panic::Location::caller(), |w| ee_sim::units::ffi::UnitLookup::Live.resolve_in(w, id))
}

pub(crate) fn editor_owner(shell: usize) -> Option<&'static crate::sim_world::WorldCell> {
    if shell != 0 {
        if let Some(owner) = read_editor(shell, |form| form.owner) {
            return Some(owner);
        }
    }
    EDITORS.current().map(|editor| editor.owner)
}

/// Hold the active editor through callbacks that can synchronously change tabs.
pub(crate) fn sefm_call(what: u32, a: i32, p: usize, rect: Option<&[f32; 4]>) -> i32 {
    let Some(f) = EDITORS.current() else { return 0 };
    let h = &mut Host;
    match what {
        EE_SCREENS_SEFM_EXIT_EDITOR => f.exit_editor(h, a != 0),
        EE_SCREENS_SEFM_STORE_GROUP => f.store_group(h),
        EE_SCREENS_SEFM_RESUME_GROUP => f.resume_group(h),
        EE_SCREENS_SEFM_POST_LOAD_EVENT => f.post_suspended(h, EE_SCREENS_SEFM_POST_40B, p),
        EE_SCREENS_SEFM_POST_SHOW_LOADED => f.post_suspended(h, EE_SCREENS_SEFM_POST_40C, p),
        EE_SCREENS_SEFM_SELECT_UNIT => f.select_unit(h, p),
        EE_SCREENS_SEFM_DESELECT_UNIT => f.deselect_unit(h, p),
        EE_SCREENS_SEFM_DESELECT_FIRST => f.deselect_first(h),
        EE_SCREENS_SEFM_CLEAR_SELECTION => f.clear_selection(h),
        EE_SCREENS_SEFM_SET_GAME_VIEW => f.set_game_view(h, rect.copied().unwrap_or_default(), a != 0),
        EE_SCREENS_SEFM_SAVE_TRIGGERS => return save_triggers(),
        _ => {}
    }
    0
}

/// The trigger-only save (Ctrl+S): the scenario saved to ScenarioTriggers.scn, the report written; the open's
/// result.
pub(crate) fn save_triggers() -> i32 {
    EditorForm::save_triggers(&mut Host)
}
