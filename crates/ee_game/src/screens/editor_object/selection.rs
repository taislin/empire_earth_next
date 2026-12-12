//! Drag state shared by the object editor, world picker and selection outline.
//! Click and lasso actions are dispatched only after dropping the editor lock.
use ee_base::math::types::{Ge2DPoint, GeRectangle};
use ee_render::gfx::select;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Button {
    #[default]
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pointer {
    pub view: GeRectangle,
    pub press: Option<Button>,
    pub released: [bool; 2],
    pub held: [bool; 2],
    pub double: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    Begin,
    Cancel,
    Click(Button, Ge2DPoint),
    Box(Button, GeRectangle),
    SameType,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    button: Button,
    start: Ge2DPoint,
    dragging: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Selection {
    pub slot: Option<u32>,
    pub rect: GeRectangle,
    pub end: Ge2DPoint,
    press: Option<Press>,
}

impl Selection {
    pub(crate) fn new(slot: u32, view: GeRectangle) -> Self {
        let rect = GeRectangle { left: view.left, top: view.top, right: view.left + 1.0, bottom: view.top + 1.0 };
        Self { slot: Some(slot), rect, end: Ge2DPoint::default(), press: None }
    }

    pub(crate) fn active(self) -> bool {
        self.press.is_some()
    }

    pub(crate) fn outline(self) -> Option<GeRectangle> {
        self.press?.dragging.then_some(self.rect)
    }

    pub(crate) fn cancel(&mut self) -> bool {
        self.press.take().is_some()
    }

    pub(crate) fn update(&mut self, at: Ge2DPoint, input: Pointer) -> Option<Gesture> {
        let view = input.view;
        let inside = at.x >= view.left && at.x <= view.right && at.y >= view.top && at.y <= view.bottom;
        if inside && input.double {
            self.press = None;
            return Some(Gesture::SameType);
        }
        let Some(press) = self.press.as_mut() else {
            let button = input.press?;
            if !inside {
                return None;
            }
            let start = select::start_point(at);
            self.end = start;
            self.rect = select::drag_box(start, start);
            self.press = Some(Press { button, start, dragging: false });
            return Some(Gesture::Begin);
        };
        let end = select::drag_end(at, &view);
        self.end = end;
        press.dragging |= select::starts_drag(press.start, end);
        self.rect = select::drag_box(press.start, end);
        self.rect.and_in_place(&view);
        let button = press.button;
        let index = usize::from(button == Button::Right);
        if input.held[index] && !input.released[index] {
            return None;
        }
        let result = if !input.released[index] {
            // Focus was lost while pressed. Drop capture without changing the selection.
            Gesture::Cancel
        } else if press.dragging {
            Gesture::Box(button, select::release_box(press.start, end))
        } else if inside {
            Gesture::Click(button, at)
        } else {
            Gesture::Cancel
        };
        self.press = None;
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pos(x: f32, y: f32) -> Ge2DPoint {
        Ge2DPoint { x, y }
    }
    fn input() -> Pointer {
        Pointer { view: GeRectangle { left: 0., top: 25., right: 100., bottom: 200. }, ..Default::default() }
    }

    #[test]
    fn left_and_right_clicks_and_double_clicks_require_a_view_press() {
        for button in [Button::Left, Button::Right] {
            let mut state = Selection::default();
            let mut event = input();
            event.press = Some(button);
            assert_eq!(state.update(pos(25., 23.), event), None);
            assert_eq!(state.update(pos(25., 30.), event), Some(Gesture::Begin));
            event.press = None;
            event.released[usize::from(button == Button::Right)] = true;
            assert_eq!(state.update(pos(26., 35.), event), Some(Gesture::Click(button, pos(26., 35.))));
            assert!(!state.active());
        }
        let mut state = Selection::default();
        assert_eq!(state.update(pos(25., 40.), Pointer { double: true, ..input() }), Some(Gesture::SameType));
    }

    #[test]
    fn a_right_drag_clamps_to_the_view_and_clears_the_outline_when_released() {
        let mut state = Selection::default();
        let mut event = input();
        event.press = Some(Button::Right);
        let start = pos(80., 120.);
        state.update(start, event);
        event.press = None;
        event.held[1] = true;
        assert_eq!(state.update(pos(71., 120.), event), None);
        assert_eq!(state.outline(), None);
        state.update(pos(-10., 0.), event);
        let end = pos(0., 25.);
        assert_eq!(state.outline(), Some(select::drag_box(start, end)));
        event.released[1] = true;
        assert_eq!(
            state.update(pos(-10., 0.), event),
            Some(Gesture::Box(Button::Right, select::release_box(start, end)))
        );
        assert_eq!(state.outline(), None);
    }

    #[test]
    fn lost_capture_and_subscreen_changes_do_not_issue_a_click() {
        let mut state = Selection::default();
        let start = pos(70., 100.);
        let event = Pointer { press: Some(Button::Left), ..input() };
        state.update(start, event);
        assert_eq!(state.update(start, input()), Some(Gesture::Cancel));
        state.update(start, event);
        assert!(state.cancel());
        assert!(!state.cancel());
        assert_eq!(state.update(start, Pointer { released: [true, false], ..input() }), None);
    }
}
