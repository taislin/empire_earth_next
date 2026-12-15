//! State shared by the game's HUD and scenario editor. The world stack and
//! queued actions identify each form by its stable game record address.

use core::ffi::c_void;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use ee_base::plat_ui::{
    layout::Layout,
    rect::{UiPoint, UiRect},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Open,
    Close,
    Activate,
    Deactivate,
    #[cfg(not(test))]
    CopyData,
    #[cfg(not(test))]
    Destroy,
}

#[derive(Default)]
pub(crate) struct FormSpec {
    pub form_id: u32,
    pub layout: Layout,
    pub music: Vec<u8>,
    pub use_tool_tips: bool,
    #[cfg(test)]
    pub designed_width: u32,
    #[cfg(test)]
    pub designed_height: u32,
    #[cfg(test)]
    pub use_exclusive_coords: bool,
}

#[derive(Default)]
struct View {
    destroying: bool,
    mouse: UiPoint,
    rect: UiRect,
    music: Vec<u8>,
    shadow: bool,
}

pub(super) type EditorCiv = Arc<Mutex<crate::civilization::EeGameCivFields>>;

pub(crate) struct WorldForm {
    editor: Option<EditorCiv>,
    pub(super) hud: Option<Box<super::main_form_fields::RustMainGameForm>>,
    address: usize,
    id: u32,
    layout: Layout,
    view: Mutex<View>,
}

// A lookup retains only the Rust state. No game callback runs under either
// lock, so a handler may change the stack or release its own form.
static FORMS: Mutex<BTreeMap<usize, Arc<WorldForm>>> = Mutex::new(BTreeMap::new());

pub(crate) fn by_id(id: u32) -> Option<Arc<WorldForm>> {
    FORMS.lock().unwrap().values().find(|form| form.id == id).cloned()
}

pub(crate) fn get(form: *mut c_void) -> Option<Arc<WorldForm>> {
    get_by_key(form as usize)
}

/// Form actions carry the registry key directly. No pointer is needed to retain the owner.
pub(super) fn get_by_key(key: usize) -> Option<Arc<WorldForm>> {
    FORMS.lock().unwrap().get(&key).cloned()
}

/// In production the registry only accepts allocations of the matching form type.
/// Tests can use a token to exercise layout and stack operations without the game.
#[cfg(test)]
pub(crate) fn register<T>(record: core::ptr::NonNull<T>, spec: FormSpec) {
    register_address(record.as_ptr() as usize, spec, None, None);
}

pub(super) fn register_hud(
    spec: FormSpec,
    owner: &'static crate::sim_world::WorldCell,
    session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
) -> *mut c_void {
    assert_eq!(spec.form_id, crate::iced_ui::FORM_MAIN_GAME);
    let mut hud = Box::new(super::main_form_fields::RustMainGameForm::new(owner, session));
    let form = core::ptr::from_mut(&mut *hud).cast::<c_void>();
    super::main_form_fields::register_objects(form as usize);
    register_address(form as usize, spec, Some(hud), None);
    form
}

pub(super) fn group_owner(key: usize) -> Option<Arc<WorldForm>> {
    if key == 0 {
        return None;
    }
    FORMS
        .lock()
        .unwrap()
        .values()
        .find(|state| {
            state.hud.as_ref().is_some_and(|hud| hud.group_key.load(std::sync::atomic::Ordering::Acquire) == key)
        })
        .cloned()
}

pub(super) fn editor_owner(address: usize) -> Option<EditorCiv> {
    get(address as *mut c_void)?.editor.clone()
}

pub(super) fn register_editor(editor: crate::civilization::EeGameCivFields) -> *mut c_void {
    // The editor and its civilization share a stable identity for the builder.
    let owner = Arc::new(Mutex::new(editor));
    let form = core::ptr::from_mut(&mut *owner.lock().unwrap()).cast::<c_void>();
    register_address(
        form as usize,
        FormSpec { form_id: crate::iced_ui::FORM_SCENARIO_EDITOR, ..FormSpec::default() },
        None,
        Some(owner),
    );
    form
}

fn register_address(
    address: usize,
    spec: FormSpec,
    hud: Option<Box<super::main_form_fields::RustMainGameForm>>,
    editor: Option<EditorCiv>,
) {
    let state = WorldForm {
        editor,
        hud,
        address,
        id: spec.form_id,
        layout: spec.layout,
        view: Mutex::new(View { music: spec.music, shadow: spec.use_tool_tips, ..View::default() }),
    };
    let old = FORMS.lock().unwrap().insert(address, Arc::new(state));
    assert!(old.is_none(), "world form registered twice");
}

impl WorldForm {
    pub(crate) fn address(&self) -> usize {
        self.address
    }

    /// A destroy callback may attempt to release its own form again.
    pub(super) fn begin_destroy(&self) -> bool {
        !core::mem::replace(&mut self.view.lock().unwrap().destroying, true)
    }

    pub(crate) fn unregister(&self) {
        let state = FORMS.lock().unwrap().remove(&self.address);
        drop(state);
    }

    /// The HUD and editor use separate records and update routines. The caller
    /// retains the state through any stack changes made by the callback.
    #[cfg(not(test))]
    pub(crate) fn dispatch(&self, slot: Slot) -> isize {
        match self.id {
            crate::iced_ui::FORM_MAIN_GAME => super::main_form_ffi::lifecycle(self, slot),
            crate::iced_ui::FORM_SCENARIO_EDITOR => {
                match slot {
                    Slot::Activate => self.activate(),
                    Slot::Deactivate => {}
                    _ => return super::editor_form_ffi::editor_slot(self, slot).unwrap_or_default(),
                }
                0
            }
            _ => unreachable!("unknown world form"),
        }
    }

    pub(crate) fn id(&self) -> u32 {
        self.id
    }

    pub(crate) fn rectangle(&self) -> UiRect {
        self.view.lock().unwrap().rect
    }

    pub(crate) fn set_rectangle(&self, rect: UiRect) {
        self.view.lock().unwrap().rect = rect;
    }

    /// Client rectangles include both endpoints, including after a display-mode change.
    pub(crate) fn relayout_at(&self, width: u32, height: u32) {
        let parent = UiRect::new(0., 0., width as f32 - 1., height as f32 - 1.);
        self.set_rectangle(self.layout.calculate(&parent, false));
    }

    pub(crate) fn mouse_location(&self) -> UiPoint {
        self.view.lock().unwrap().mouse
    }

    pub(crate) fn update_mouse_location(&self, point: UiPoint) {
        self.view.lock().unwrap().mouse = point;
    }

    pub(crate) fn set_music(&self, bytes: &[u8]) {
        let mut view = self.view.lock().unwrap();
        view.music.clear();
        view.music.extend_from_slice(bytes.split(|&b| b == 0).next().unwrap_or_default());
    }

    pub(crate) fn activation_music(&self) -> Vec<u8> {
        self.view.lock().unwrap().music.clone()
    }

    pub(crate) fn tooltip_shadow(&self) -> bool {
        self.view.lock().unwrap().shadow
    }

    pub(crate) fn set_tooltip_shadow(&self, enabled: bool) {
        self.view.lock().unwrap().shadow = enabled;
    }

    pub(crate) fn open(&self) {
        let (width, height) = window_size();
        self.relayout_at(width, height);
    }

    pub(crate) fn activate(&self) {
        #[cfg(not(test))]
        ee_audio::sound::menu_music::select(super::uit_globals::sound_manager(), &self.activation_music());
    }
}

pub(crate) fn window_size() -> (u32, u32) {
    (super::obj_direct::window_size(false), super::obj_direct::window_size(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_editor_survives_unregistration_until_the_builder_closes() {
        let key = register_editor(Default::default());
        let held = editor_owner(key as usize).unwrap();
        let weak = Arc::downgrade(&held);
        get(key).unwrap().unregister();
        assert!(editor_owner(key as usize).is_none());
        assert_eq!(core::ptr::from_mut(&mut *held.lock().unwrap()).cast::<c_void>(), key);
        drop(held);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn destroy_keeps_the_record_visible_but_claims_it_only_once() {
        let mut token = 0u8;
        let key = core::ptr::from_mut(&mut token).cast();
        register(core::ptr::NonNull::from(&mut token), FormSpec { form_id: 303, ..Default::default() });
        let form = get(key).unwrap();
        assert!(form.begin_destroy());
        assert!(!get(key).unwrap().begin_destroy());
        form.unregister();
        assert!(get(key).is_none());
    }

    #[test]
    fn resizing_a_form_recomputes_its_bounds_and_preserves_its_view_state() {
        let mut token = 0u8;
        let key = core::ptr::from_mut(&mut token).cast();
        register(core::ptr::NonNull::from(&mut token), FormSpec { form_id: 11, ..Default::default() });
        let form = get(key).unwrap();
        assert_eq!(form.id(), 11);
        form.set_music(b"editor.mp3\0ignored");
        form.set_tooltip_shadow(true);
        form.update_mouse_location(UiPoint { x: 20., y: 40. });
        for (width, height) in [(800, 600), (1280, 960)] {
            form.relayout_at(width, height);
            assert_eq!(form.rectangle(), UiRect::new(0., 0., (width - 1) as f32, (height - 1) as f32));
            form.relayout_at(1024, 768);
            assert_eq!(form.rectangle(), UiRect::new(0., 0., 1023., 767.));
            assert_eq!(form.activation_music(), b"editor.mp3");
            assert!(form.tooltip_shadow());
            assert_eq!(form.mouse_location(), UiPoint { x: 20., y: 40. });
            form.activate();
        }
        form.unregister();
        assert!(get(key).is_none());
    }
}
