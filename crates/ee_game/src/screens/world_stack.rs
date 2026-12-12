//! Navigation for the HUD and scenario editor. Iced menu layers are tracked
//! separately. A covered world stays on the stack and reopens when uncovered.

mod layers;

use super::world_form::{self, Slot};
use crate::frame::FrameGuard;
use core::ffi::c_void;
use ee_base::plat_ui::rect::UiRect;
use std::sync::Mutex;

pub(crate) type Handle = *mut c_void;

#[derive(Default)]
struct State {
    stack: Vec<usize>,
    visible: Vec<usize>,
    covered: bool,
    input_requested: bool,
}

static STATE: Mutex<State> =
    Mutex::new(State { stack: Vec::new(), visible: Vec::new(), covered: false, input_requested: false });

fn handle(address: usize) -> Handle {
    core::ptr::with_exposed_provenance_mut(address)
}

pub(crate) fn current_form_ptr() -> Handle {
    handle(STATE.lock().unwrap().stack.last().copied().unwrap_or_default())
}

pub(crate) fn form_by_id(id: u32) -> Handle {
    world_form::by_id(id).map_or(core::ptr::null_mut(), |state| handle(state.address()))
}

pub(crate) fn is_visible(form: Handle) -> bool {
    STATE.lock().unwrap().visible.contains(&(form as usize))
}

pub(crate) fn on_stack(form: Handle) -> bool {
    STATE.lock().unwrap().stack.contains(&(form as usize))
}

pub(crate) fn visible_forms() -> Vec<usize> {
    STATE.lock().unwrap().visible.clone()
}

pub(crate) fn stacked_forms() -> Vec<usize> {
    STATE.lock().unwrap().stack.clone()
}

pub(crate) fn stack_snapshot() -> Vec<(Handle, bool)> {
    let state = STATE.lock().unwrap();
    state.stack.iter().map(|&f| (handle(f), state.visible.contains(&f))).collect()
}

pub(crate) fn set_top_covered(covered: bool) {
    STATE.lock().unwrap().covered = covered;
}

pub(crate) fn top_covered() -> bool {
    STATE.lock().unwrap().covered
}

pub(crate) fn request_input_update() {
    STATE.lock().unwrap().input_requested = true;
}

pub(crate) fn input_requested() -> bool {
    STATE.lock().unwrap().input_requested
}

pub(crate) fn finish_input() {
    STATE.lock().unwrap().input_requested = false;
}

pub(crate) fn reset() {
    *STATE.lock().unwrap() = State::default();
}

pub(crate) fn forget(form: Handle) {
    let mut state = STATE.lock().unwrap();
    state.stack.retain(|&f| f != form as usize);
    state.visible.retain(|&f| f != form as usize);
}

// Hold the recursive frame guard through each transition, releasing the
// collection mutex before calling game code that can query the same stack.
pub(crate) fn push(form: Handle) {
    let _guard = FrameGuard::hold();
    if world_form::get(form).is_some() {
        layers::push(&mut Live, form as usize);
    }
}

pub(crate) fn pop() {
    let _guard = FrameGuard::hold();
    layers::pop(&mut Live);
}

pub(crate) fn pop_to(form: Handle) {
    let _guard = FrameGuard::hold();
    layers::pop_to(&mut Live, form as usize);
}

pub(crate) fn swap(form: Handle) {
    let _guard = FrameGuard::hold();
    if world_form::get(form).is_some() {
        layers::swap_form(&mut Live, form as usize);
    }
}

struct Live;

impl Live {
    fn notify(&self, form: usize, slot: Slot) {
        if let Some(state) = world_form::get(handle(form)) {
            #[cfg(not(test))]
            state.dispatch(slot);
            #[cfg(test)]
            match slot {
                Slot::Open => state.open(),
                Slot::Activate => state.activate(),
                Slot::Close | Slot::Deactivate => {}
            }
        }
    }
}

impl layers::StackHost for Live {
    fn stack_len(&self) -> usize {
        STATE.lock().unwrap().stack.len()
    }
    fn stack(&self, i: usize) -> usize {
        STATE.lock().unwrap().stack[i]
    }
    fn stack_push(&mut self, form: usize) {
        STATE.lock().unwrap().stack.push(form);
    }
    fn stack_pop(&mut self) {
        STATE.lock().unwrap().stack.pop();
    }
    fn visible_len(&self) -> usize {
        STATE.lock().unwrap().visible.len()
    }
    fn visible(&self, i: usize) -> usize {
        STATE.lock().unwrap().visible[i]
    }
    fn visible_push(&mut self, form: usize) {
        STATE.lock().unwrap().visible.push(form);
    }
    fn visible_pop(&mut self) {
        STATE.lock().unwrap().visible.pop();
    }
    fn visible_insert(&mut self, i: usize, form: usize) {
        STATE.lock().unwrap().visible.insert(i, form);
    }
    fn visible_erase(&mut self, i: usize) {
        STATE.lock().unwrap().visible.remove(i);
    }
    fn rect(&self, form: usize) -> UiRect {
        world_form::get(handle(form)).map_or_else(UiRect::default, |state| state.rectangle())
    }
    fn open(&mut self, form: usize) {
        self.notify(form, Slot::Open);
    }
    fn close(&mut self, form: usize) {
        self.notify(form, Slot::Close);
    }
    fn activate(&mut self, form: usize) {
        self.notify(form, Slot::Activate);
    }
    fn deactivate(&mut self, form: usize) {
        self.notify(form, Slot::Deactivate);
    }
    #[cfg(test)]
    fn forms_len(&self) -> usize {
        self.stack_len()
    }
    #[cfg(test)]
    fn forms(&self, i: usize) -> usize {
        self.stack(i)
    }
    #[cfg(test)]
    fn form_id(&self, form: usize) -> u32 {
        world_form::get(handle(form)).unwrap().id()
    }
    #[cfg(test)]
    fn relayout(&mut self, form: usize, rect: UiRect) {
        world_form::get(handle(form)).unwrap().set_rectangle(rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr::NonNull;

    #[test]
    fn snapshots_preserve_stack_order_while_a_covering_world_hides_the_previous_one() {
        let mut first = 0u8;
        let mut second = 0u8;
        let a = NonNull::from(&mut first);
        let b = NonNull::from(&mut second);
        world_form::register(a, world_form::FormSpec { form_id: 301, ..Default::default() });
        world_form::register(b, world_form::FormSpec { form_id: 302, ..Default::default() });
        let a = a.as_ptr().cast();
        let b = b.as_ptr().cast();
        push(a);
        push(b);
        assert_eq!(stacked_forms(), [a as usize, b as usize]);
        assert_eq!(visible_forms(), [b as usize]);
        assert_eq!(stack_snapshot(), [(a, false), (b, true)]);
        set_top_covered(true);
        request_input_update();
        assert!(top_covered() && input_requested());
        finish_input();
        assert!(top_covered() && !input_requested());
        set_top_covered(false);
        pop_to(a);
        assert_eq!(visible_forms(), [a as usize]);
        forget(a);
        assert!(stack_snapshot().is_empty());
        reset();
        world_form::get(a).unwrap().unregister();
        world_form::get(b).unwrap().unregister();
    }
}
