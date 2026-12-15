//! The camera events' host over the C++ calls (`camera.rs`; `UI Events/EEScreens.cpp`) and the forms' grab scroll
//! records.

use std::sync::Mutex;

use crate::screens::camera::{CameraGrab, CameraGrabs, CameraHost};
use crate::screens::menus_ffi::Form;

/// The main game form's and the scenario editor's grab scrolls.
static GRABS: Mutex<CameraGrabs> = Mutex::new([CameraGrab { grabbing: false }; 2]);

/// One of the camera events and its result; `None` for another form's.
pub(crate) fn dispatch(host: &mut Form, event: u32) -> Option<i32> {
    if !super::camera::is_camera_event(event) {
        return None;
    }
    let Some(owner) = super::ui_objects::manager() else { return Some(0) };
    let camera = crate::gamecpp::camera_io::CameraIoHost::new(owner.owner, &owner.session.camera);
    super::camera::dispatch(&mut Input { form: host, camera }, &GRABS, event)
}

/// Route wheel and middle-button input for the active world view.
pub(crate) fn pointer(view: super::camera::View) {
    use ee_base::input::{bindings::EntityHandle, hotkey::HotKeyEvent};
    use ee_base::lle_enums::ISMouseEntity as Axis;
    let mouse = |axis: Axis| EntityHandle::mouse(axis as u32);
    let middle = mouse(Axis::kMouseMiddleButton);
    let grabbing = GRABS.lock().unwrap()[view as usize].grabbing;
    let pointer = super::camera::CameraPointer {
        moved: grabbing && (mouse(Axis::kMouseXAxis).value() != 0 || mouse(Axis::kMouseYAxis).value() != 0),
        wheel: mouse(Axis::kMouseZAxis).value() != 0,
        pressed: middle.test(HotKeyEvent::JustPressed),
        released: middle.test(HotKeyEvent::JustUnpressed),
    };
    let mut host = Form::model();
    for event in pointer.events(view, grabbing) {
        dispatch(&mut host, event);
    }
}

/// Retain one manager's camera across a gesture, including any reentrant form calls.
struct Input<'a> {
    form: &'a mut Form,
    camera: crate::gamecpp::camera_io::CameraIoHost<'a>,
}

impl CameraHost for Input<'_> {
    fn revolve(&mut self, yaw: f32, pitch: f32) {
        self.camera.revolve(yaw, pitch);
    }
    fn rotate(&mut self, yaw: f32, pitch: f32) {
        self.camera.rotate(yaw, pitch);
    }
    fn scroll(&mut self, dx: f32, dy: f32) {
        self.camera.scroll(dx, dy);
    }
    fn set_zoom(&mut self, zoom: f32) {
        self.camera.set_zoom(zoom);
    }
    fn reset_zoom(&mut self) {
        self.camera.set_zoom(1.);
    }
    fn set_changed(&mut self) {
        self.camera.set_changed();
    }

    fn call(&mut self, op: u32, a: u32, b: u32) -> u32 {
        self.form.op(op, a, b, 0, 0)
    }
}

/// Clear any previous grab when the game or editor starts or closes.
pub fn ee_screens_camera_grab_reset(form: u32) {
    crate::screens::camera::reset_grab(&GRABS, form as usize);
}
