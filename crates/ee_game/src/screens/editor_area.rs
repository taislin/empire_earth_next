//! The trigger tab's area editor. The shared model owns both geometry and selection mode.
//! Iced renders the controls. The host supplies scenario data, map picking and pointer capture.

use crate::screens::editor_form::SharedEditorModel;

use crate::screens::editor_object::{
    EE_SCREENS_SEOB_SM_DELETE, EE_SCREENS_SEOB_SM_DOWN, EE_SCREENS_SEOB_SM_DUPLICATE, EE_SCREENS_SEOB_SM_NEW,
    EE_SCREENS_SEOB_SM_SORT, EE_SCREENS_SEOB_SM_UP,
};
use crate::screens::editor_players::SeplHost;

// ---- the screen's host (`ee_screenscpp_sear`)

/// The areas' list operation i0 (`EE_SCREENS_SEOB_SM_*`) on the area i1 (the selection + 2).
pub const EE_SCREENS_SEAR_OP_LIST: u32 = 600;
/// The trigger tab's text box hidden and alphabetic sort shown (`Activate`) / its text box shown (`Load`).
pub const EE_SCREENS_SEAR_OP_ACTIVATE: u32 = 605;
pub const EE_SCREENS_SEAR_OP_SHOW_TEXT: u32 = 606;
/// The area i0: -> whether there is one; its rectangle into f, its anchor into i1, i2, its flags into i3 (1 a
/// rectangle, 2 an anchor) and its select mode into i0 (`Load`'s reads, the name and text boxes set
/// from it).
pub const EE_SCREENS_SEAR_OP_LOAD: u32 = 607;
/// The area i0's name and text from the trigger tab's boxes, its select mode from i1 (`Store`'s
/// first lines) / its rectangle set to f (`EESMArea::SetRectangle`) / its anchor to (i1, i2) (`SetAnchor`).
pub const EE_SCREENS_SEAR_OP_STORE: u32 = 608;
pub const EE_SCREENS_SEAR_OP_SET_RECT: u32 = 609;
pub const EE_SCREENS_SEAR_OP_SET_ANCHOR: u32 = 610;
/// -> whether the point (f0, f1) (the mouse's with i0 = 1) is in the game view.
pub const EE_SCREENS_SEAR_OP_IN_VIEW: u32 = 612;
/// The tile under the point (f0, f1) (the mouse's with i0 = 1) -> whether the map picks one (`PickScreenTile`),
/// its x, y into i1, i2; / the ground point under it (`GetTileAt`, the screen line solved at the tile's height)
/// -> its x, y truncated into i1, i2.
pub const EE_SCREENS_SEAR_OP_PICK: u32 = 613;
pub const EE_SCREENS_SEAR_OP_GROUND: u32 = 614;
/// -> the left mouse button: 1 held (value above 0), 2 just pressed, 4 just released.
pub const EE_SCREENS_SEAR_OP_LBUTTON: u32 = 615;
/// Confine the mouse and edge scrolling to the view during a drag, then restore the window bounds.
pub const EE_SCREENS_SEAR_OP_PAINT_BEGIN: u32 = 616;
pub const EE_SCREENS_SEAR_OP_PAINT_END: u32 = 618;

/// The screen's slots (`ee_screens_sear_call`, with the selection): `Sort`, `Update`, `MoveDown`, `Delete`,
/// `Deactivate`, `Duplicate`, `Activate`, `Store`, `Hide`, `Load`, `MoveUp`, `New`, `Show`; `SetAreaMode(a)`.
pub const EE_SCREENS_SEAR_SORT: u32 = 1;
pub const EE_SCREENS_SEAR_UPDATE: u32 = 2;
pub const EE_SCREENS_SEAR_MOVE_DOWN: u32 = 3;
pub const EE_SCREENS_SEAR_DELETE: u32 = 4;
pub const EE_SCREENS_SEAR_DEACTIVATE: u32 = 5;
pub const EE_SCREENS_SEAR_DUPLICATE: u32 = 6;
pub const EE_SCREENS_SEAR_ACTIVATE: u32 = 7;
pub const EE_SCREENS_SEAR_STORE: u32 = 8;
pub const EE_SCREENS_SEAR_HIDE: u32 = 9;
pub const EE_SCREENS_SEAR_LOAD: u32 = 10;
pub const EE_SCREENS_SEAR_MOVE_UP: u32 = 11;
pub const EE_SCREENS_SEAR_NEW: u32 = 12;
pub const EE_SCREENS_SEAR_SHOW: u32 = 13;
pub const EE_SCREENS_SEAR_SET_MODE: u32 = 14;

/// Persisted scenario selection modes. Both tile modes use an anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum AreaMode {
    #[default]
    Rectangle,
    ContinentTile,
    TownTile,
}

impl AreaMode {
    pub const ALL: [Self; 3] = [Self::Rectangle, Self::ContinentTile, Self::TownTile];
    fn from_index(index: i32) -> Self {
        Self::ALL.get(index as usize).copied().unwrap_or_default()
    }
}

fn call<H: SeplHost + ?Sized>(h: &mut H, op: u32, i: [i32; 4], f: [f32; 4]) -> (i32, [i32; 4], [f32; 4]) {
    let (mut i, mut f) = (i, f);
    let r = h.op(op, [0; 3], &mut i, &mut f);
    (r, i, f)
}

fn op<H: SeplHost + ?Sized>(h: &mut H, op: u32, a: i32) -> i32 {
    call(h, op, [a, 0, 0, 0], [0.0; 4]).0
}

/// Area selected in the trigger editor, shared with the presentation and fixture readers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TriggerArea {
    pub rectangle: [f32; 4],
    pub point: [f32; 2],
    pub mode: AreaMode,
    pub no_selection_visible: bool,
    pub has_rectangle: bool,
    pub has_point: bool,
    pub(crate) drag: Option<AreaDrag>,
}

impl TriggerArea {
    fn point_rect(self) -> [f32; 4] {
        let [x, y] = self.point;
        [x, y, x, y]
    }

    /// The active geometry's center, using the original rectangle half-extent calculation.
    pub(crate) fn center(self) -> Option<[f32; 2]> {
        if self.mode == AreaMode::Rectangle {
            let [left, top, right, bottom] = self.rectangle;
            self.has_rectangle.then_some([(right - left) * 0.5 + left, (bottom - top) * 0.5 + top])
        } else {
            self.has_point.then_some(self.point)
        }
    }

    /// The original editor gate's mode, rectangle, anchor and painting bits.
    pub(crate) fn flags(self) -> u32 {
        (self.mode == AreaMode::Rectangle) as u32
            | (self.has_rectangle as u32) << 1
            | (self.has_point as u32) << 2
            | (self.drag.is_some() as u32) << 3
    }
}

/// A live preview is independent of the last rectangle committed to the scenario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AreaDrag {
    start: [i32; 2],
    end: [i32; 2],
}

impl AreaDrag {
    fn bounds(self) -> [f32; 4] {
        let [x, y] = self.start;
        let [u, v] = self.end;
        let (l, t, r, b) = crate::screens::editor_actions::area_rectangle(x, y, u, v);
        [l, t, r, b].map(|n| n as f32)
    }
}

#[derive(Debug, Default)]
pub struct AreaScreen {
    model: SharedEditorModel,
}

impl AreaScreen {
    pub(crate) fn state(&self) -> TriggerArea {
        self.model.lock().trigger_area
    }

    pub(crate) fn new(model: SharedEditorModel) -> AreaScreen {
        model.lock().trigger_area = TriggerArea::default();
        AreaScreen { model }
    }

    /// Publish the result and clear capture before going back to the host, which may re-enter the screen.
    fn end_paint<H: SeplHost + ?Sized>(&self, h: &mut H, commit: bool) {
        {
            let mut model = self.model.lock();
            let Some(drag) = model.trigger_area.drag.take() else { return };
            if commit {
                model.trigger_area.rectangle = drag.bounds();
                model.trigger_area.has_rectangle = true;
            }
        }
        op(h, EE_SCREENS_SEAR_OP_PAINT_END, 0);
    }

    fn show_area(&self, has: Option<[f32; 4]>, labels: bool) {
        let mut model = self.model.lock();
        model.brush.shown = has.is_some();
        if let Some(r) = has {
            model.brush.rect = r;
        }
        if labels {
            model.trigger_area.no_selection_visible = has.is_none();
        }
    }

    /// The slot `what` (`EE_SCREENS_SEAR_*`) with the sub-screen's selection `sel` and argument `a`.
    pub fn call<H: SeplHost + ?Sized>(&self, h: &mut H, what: u32, sel: i32, a: i32) {
        let area = sel.wrapping_add(2);
        let list = |h: &mut H, o: i32, k: i32| {
            call(h, EE_SCREENS_SEAR_OP_LIST, [o, k, 0, 0], [0.0; 4]);
        };
        if matches!(
            what,
            EE_SCREENS_SEAR_DEACTIVATE | EE_SCREENS_SEAR_LOAD | EE_SCREENS_SEAR_DELETE | EE_SCREENS_SEAR_NEW
        ) {
            self.end_paint(h, false);
        }
        match what {
            EE_SCREENS_SEAR_SORT => list(h, EE_SCREENS_SEOB_SM_SORT, 0),
            EE_SCREENS_SEAR_UPDATE => self.update(h),
            EE_SCREENS_SEAR_MOVE_DOWN => list(h, EE_SCREENS_SEOB_SM_DOWN, area),
            EE_SCREENS_SEAR_MOVE_UP => list(h, EE_SCREENS_SEOB_SM_UP, area),
            EE_SCREENS_SEAR_DELETE => {
                list(h, EE_SCREENS_SEOB_SM_DELETE, area);
                self.model.lock().brush.shown = false;
            }
            EE_SCREENS_SEAR_DEACTIVATE => self.model.lock().brush.shown = false,
            EE_SCREENS_SEAR_DUPLICATE => list(h, EE_SCREENS_SEOB_SM_DUPLICATE, area),
            EE_SCREENS_SEAR_NEW => list(h, EE_SCREENS_SEOB_SM_NEW, 0),
            EE_SCREENS_SEAR_ACTIVATE => {
                op(h, EE_SCREENS_SEAR_OP_ACTIVATE, 0);
            }
            EE_SCREENS_SEAR_STORE => self.store(h, area),
            EE_SCREENS_SEAR_HIDE => self.model.lock().trigger_area.no_selection_visible = false,
            EE_SCREENS_SEAR_LOAD => self.load(h, area),
            EE_SCREENS_SEAR_SHOW => {
                let mut model = self.model.lock();
                let area = &mut model.trigger_area;
                area.no_selection_visible = !area.has_rectangle && !area.has_point;
            }
            EE_SCREENS_SEAR_SET_MODE => self.set_area_mode(h, AreaMode::from_index(a)),
            _ => {}
        }
    }

    /// `Store` (0x57d272): the area's name, text and select mode, then its rectangle and anchor if the screen
    /// has them.
    fn store<H: SeplHost + ?Sized>(&self, h: &mut H, area: i32) {
        let state = self.state();
        call(h, EE_SCREENS_SEAR_OP_STORE, [area, state.mode as i32, 0, 0], [0.0; 4]);
        if state.has_rectangle {
            call(h, EE_SCREENS_SEAR_OP_SET_RECT, [area, 0, 0, 0], state.rectangle);
        }
        if state.has_point {
            let p = state.point;
            call(h, EE_SCREENS_SEAR_OP_SET_ANCHOR, [area, p[0] as i32, p[1] as i32, 0], [0.0; 4]);
        }
    }

    /// `Load` (0x57d41b): the area's texts and mode, its rectangle or anchor highlighted (or the label shown).
    fn load<H: SeplHost + ?Sized>(&self, h: &mut H, area: i32) {
        let (there, i, f) = call(h, EE_SCREENS_SEAR_OP_LOAD, [area, 0, 0, 0], [0.0; 4]);
        if there == 0 {
            return;
        }
        let state = {
            let mut model = self.model.lock();
            let state = &mut model.trigger_area;
            state.mode = AreaMode::from_index(i[0]);
            state.rectangle = f;
            state.point = [i[1] as f32, i[2] as f32];
            state.has_rectangle = i[3] & 1 != 0;
            state.has_point = i[3] & 2 != 0;
            *state
        };
        let has =
            state.has_rectangle.then_some(state.rectangle).or_else(|| state.has_point.then(|| state.point_rect()));
        self.show_area(has, true);
        // Selecting the loaded mode used to fire the combo's selection callback after loading the geometry.
        // Keep the initial brush rectangle but highlight only a shape belonging to the active mode.
        self.set_area_mode(h, state.mode);
    }

    /// `SetAreaMode` (0x57d5c5): rectangle or point mode; the area drawn in that mode highlighted, the label or
    /// the button shown unless the editor's UI is hidden.
    pub fn set_area_mode<H: SeplHost + ?Sized>(&self, h: &mut H, mode: AreaMode) {
        if mode != AreaMode::Rectangle {
            self.end_paint(h, false);
        }
        self.model.lock().trigger_area.mode = mode;
        let state = self.state();
        let has = if mode == AreaMode::Rectangle {
            state.has_rectangle.then_some(state.rectangle)
        } else {
            state.has_point.then(|| state.point_rect())
        };
        let labels = !self.model.lock().ui_hidden;
        self.show_area(has, labels);
    }

    /// The tile under the point (`mouse`: the mouse's), else the ground point under it.
    fn tile<H: SeplHost + ?Sized>(&self, h: &mut H, mouse: bool, x: f32, y: f32) -> (bool, i32, i32) {
        let (picked, i, _) = call(h, EE_SCREENS_SEAR_OP_PICK, [mouse as i32, 0, 0, 0], [x, y, 0.0, 0.0]);
        (picked != 0, i[1], i[2])
    }

    fn ground<H: SeplHost + ?Sized>(&self, h: &mut H, mouse: bool, x: f32, y: f32) -> (i32, i32) {
        let i = call(h, EE_SCREENS_SEAR_OP_GROUND, [mouse as i32, 0, 0, 0], [x, y, 0.0, 0.0]).1;
        (i[1], i[2])
    }

    fn corner(&self, x: i32, y: i32) {
        let mut model = self.model.lock();
        if let Some(drag) = &mut model.trigger_area.drag {
            if drag.end != [x, y] {
                drag.end = [x, y];
                model.brush.rect = drag.bounds();
            }
        }
    }

    /// `Update` (0x57d0eb): the painted rectangle's corner dragged to the tile under the mouse (or the ground point).
    pub fn update<H: SeplHost + ?Sized>(&self, h: &mut H) {
        let area = self.state();
        if area.mode != AreaMode::Rectangle || area.drag.is_none() {
            return;
        }
        if call(h, EE_SCREENS_SEAR_OP_IN_VIEW, [1, 0, 0, 0], [0.0; 4]).0 == 0 {
            return;
        }
        let (picked, mut x, mut y) = self.tile(h, true, 0.0, 0.0);
        if !picked {
            (x, y) = self.ground(h, true, 0.0, 0.0);
        }
        self.corner(x, y);
    }

    /// `MouseMove` (0x57d6a9) at (`mx`, `my`): in rectangle mode the left button paints the rectangle (begun on a
    /// tile, its corner dragged while held, ended on release); in point mode its release on a tile sets the anchor.
    pub fn mouse_move<H: SeplHost + ?Sized>(&self, h: &mut H, mx: f32, my: f32) {
        if call(h, EE_SCREENS_SEAR_OP_IN_VIEW, [0; 4], [mx, my, 0.0, 0.0]).0 == 0 {
            if self.state().drag.is_some() && op(h, EE_SCREENS_SEAR_OP_LBUTTON, 0) & 1 == 0 {
                self.end_paint(h, false);
                self.set_area_mode(h, AreaMode::Rectangle);
            }
            return;
        }
        let (picked, mut x, mut y) = self.tile(h, false, mx, my);
        let button = op(h, EE_SCREENS_SEAR_OP_LBUTTON, 0);
        if self.state().mode == AreaMode::Rectangle {
            if self.state().drag.is_some() {
                if button & 1 != 0 {
                    if !picked {
                        (x, y) = self.ground(h, false, mx, my);
                    }
                    self.corner(x, y);
                } else if button & 4 != 0 {
                    self.end_paint(h, true);
                } else if button & 2 == 0 {
                    self.end_paint(h, false);
                    self.set_area_mode(h, AreaMode::Rectangle);
                }
                return;
            }
            if button & 2 == 0 || !picked {
                return;
            }
            let drag = AreaDrag { start: [x, y], end: [x, y] };
            self.model.lock().trigger_area.drag = Some(drag);
            let labels = !self.model.lock().ui_hidden;
            self.show_area(Some(drag.bounds()), labels);
            op(h, EE_SCREENS_SEAR_OP_PAINT_BEGIN, 0);
        } else {
            if button & 4 == 0 || !picked {
                return;
            }
            let (rect, labels) = {
                let mut model = self.model.lock();
                model.trigger_area.has_point = true;
                model.trigger_area.point = [x as f32, y as f32];
                (model.trigger_area.point_rect(), !model.ui_hidden)
            };
            self.show_area(Some(rect), labels);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host with one loaded area and controllable tile picking.
    #[derive(Default)]
    struct Rec {
        ops: Vec<(u32, usize, [i32; 4], [f32; 4])>,
        outside: bool,
        select_mode: i32,
        button: i32,
        picked: bool,
    }

    impl SeplHost for Rec {
        fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
            self.ops.push((op, p[0], *i, *f));
            match op {
                EE_SCREENS_SEAR_OP_IN_VIEW => i32::from(!self.outside),
                EE_SCREENS_SEAR_OP_LBUTTON => self.button,
                EE_SCREENS_SEAR_OP_PICK => {
                    i[1] = 7;
                    i[2] = 9;
                    self.picked as i32
                }
                EE_SCREENS_SEAR_OP_GROUND => {
                    i[1] = 70;
                    i[2] = 90;
                    0
                }
                EE_SCREENS_SEAR_OP_LOAD => {
                    i[0] = self.select_mode;
                    *f = [10.0, 12.0, 20.0, 30.0];
                    i[1] = 5;
                    i[2] = 6;
                    i[3] = 2;
                    1
                }
                _ => 0,
            }
        }
    }

    fn screen() -> (Rec, AreaScreen) {
        (Rec::default(), AreaScreen::new(SharedEditorModel::default()))
    }

    #[test]
    fn model_center_defaults_to_none_and_follows_the_active_geometry() {
        let mut area = TriggerArea { mode: AreaMode::ContinentTile, ..TriggerArea::default() };
        assert_eq!(area.center(), None);
        area.point = [9.0, 12.0];
        area.has_point = true;
        area.rectangle = [-2.0, 8.0, 5.0, 11.0];
        area.has_rectangle = true;
        assert_eq!(area.center(), Some([9.0, 12.0]));
        area.mode = AreaMode::Rectangle;
        assert_eq!(area.center(), Some([1.5, 9.5]));
        assert_eq!(area.flags(), 7);
    }

    #[test]
    fn new_is_in_rectangle_mode_with_nothing_drawn() {
        let (_, s) = screen();
        assert_eq!(s.state().flags(), 1);
        assert_eq!(s.state().center(), None);
    }

    #[test]
    fn load_of_an_anchor_shows_the_button_and_highlights_the_point() {
        let (mut h, s) = screen();
        s.call(&mut h, EE_SCREENS_SEAR_LOAD, 1, 0);
        // the area's index is the selection + 2
        assert_eq!(h.ops[0].2[0], 3);
        assert_eq!(s.state().flags(), 1 | 4);
        assert_eq!(s.model.lock().brush.rect, [5., 6., 5., 6.]);
        assert!(!s.model.lock().brush.shown);
        assert!(s.state().no_selection_visible);
        // rectangle mode with no rectangle: no centre; point mode: the anchor
        assert_eq!(s.state().center(), None);
        s.call(&mut h, EE_SCREENS_SEAR_SET_MODE, 1, 1);
        assert_eq!(s.state().center(), Some([5.0, 6.0]));
    }

    #[test]
    fn point_mode_round_trips_without_reading_a_combo() {
        let (mut h, s) = screen();
        s.set_area_mode(&mut h, AreaMode::TownTile);
        h.ops.clear();
        s.call(&mut h, EE_SCREENS_SEAR_STORE, 0, 0);
        assert_eq!(h.ops, vec![(EE_SCREENS_SEAR_OP_STORE, 0, [2, 2, 0, 0], [0.0; 4])]);
        s.set_area_mode(&mut h, AreaMode::Rectangle);
        h.select_mode = 2;
        s.call(&mut h, EE_SCREENS_SEAR_LOAD, 0, 0);
        assert_eq!(s.state().center(), Some([5.0, 6.0]));
    }

    #[test]
    fn set_mode_with_the_ui_hidden_leaves_the_label_and_button() {
        let (mut h, s) = screen();
        s.model.lock().ui_hidden = true;
        s.set_area_mode(&mut h, AreaMode::TownTile);
        assert!(!s.state().no_selection_visible);
        assert!(!s.model.lock().brush.shown);
    }

    #[test]
    fn painting_a_rectangle_begins_drags_and_ends() {
        let (mut h, s) = screen();
        h.picked = true;
        h.button = 2;
        s.mouse_move(&mut h, 100.0, 100.0);
        assert_eq!(s.model.lock().brush.rect, [7., 9., 7., 9.]);
        assert_eq!(s.state().flags(), 1 | 8);
        h.button = 1;
        h.picked = false;
        s.mouse_move(&mut h, 120.0, 110.0);
        assert_eq!(s.model.lock().brush.rect, [7., 9., 70., 90.]);
        assert!(!s.state().has_rectangle);
        h.button = 4;
        s.mouse_move(&mut h, 120.0, 110.0);
        assert_eq!(s.state().flags(), 1 | 2);
        assert_eq!(s.state().rectangle, [7., 9., 70., 90.]);
        assert_eq!(s.state().center(), Some([38.5, 49.5]));
        // store: the rectangle set on the selected area, no anchor
        h.ops.clear();
        s.call(&mut h, EE_SCREENS_SEAR_STORE, 0, 0);
        let ops: Vec<u32> = h.ops.iter().map(|o| o.0).collect();
        assert_eq!(ops, vec![EE_SCREENS_SEAR_OP_STORE, EE_SCREENS_SEAR_OP_SET_RECT]);
    }

    #[test]
    fn changing_page_or_mode_ends_a_drag_once_without_storing_the_preview() {
        for change in [
            EE_SCREENS_SEAR_DEACTIVATE,
            EE_SCREENS_SEAR_SET_MODE,
            EE_SCREENS_SEAR_LOAD,
            EE_SCREENS_SEAR_DELETE,
            EE_SCREENS_SEAR_NEW,
        ] {
            let (mut h, s) = screen();
            h.picked = true;
            h.button = 2;
            s.mouse_move(&mut h, 100., 100.);
            assert!(s.state().drag.is_some());
            s.call(&mut h, change, 0, 1);
            assert!(s.state().drag.is_none());
            assert!(!s.state().has_rectangle);
            s.call(&mut h, EE_SCREENS_SEAR_DEACTIVATE, 0, 0);
            assert_eq!(h.ops.iter().filter(|o| o.0 == EE_SCREENS_SEAR_OP_PAINT_END).count(), 1);
        }
    }

    #[test]
    fn lost_button_restores_the_saved_rectangle() {
        let (mut h, s) = screen();
        let saved = [10., 20., 40., 50.];
        {
            let mut model = s.model.lock();
            model.trigger_area.rectangle = saved;
            model.trigger_area.has_rectangle = true;
        }
        h.picked = true;
        h.button = 2;
        s.mouse_move(&mut h, 100., 100.);
        h.button = 0;
        s.mouse_move(&mut h, 125., 120.);
        assert!(s.state().drag.is_none());
        assert_eq!(s.state().rectangle, saved);
        assert_eq!(s.model.lock().brush.rect, saved);
    }

    #[test]
    fn reverse_drag_previews_without_overwriting_the_saved_area_and_cancels_outside() {
        let (mut h, s) = screen();
        h.picked = true;
        h.button = 2;
        s.mouse_move(&mut h, 100., 100.);
        s.corner(1, 2);
        assert_eq!(s.model.lock().brush.rect, [1., 2., 7., 9.]);
        assert!(!s.state().has_rectangle);
        h.outside = true;
        h.button = 4;
        s.mouse_move(&mut h, -1., 5.);
        assert!(s.state().drag.is_none());
        assert!(!s.model.lock().brush.shown);
        assert!(!s.state().has_rectangle);
    }

    #[test]
    fn point_mode_sets_the_anchor_on_release_over_a_tile() {
        let (mut h, s) = screen();
        s.set_area_mode(&mut h, AreaMode::TownTile);
        h.button = 4;
        s.mouse_move(&mut h, 1.0, 1.0);
        assert_eq!(s.state().flags(), 0);
        h.picked = true;
        s.mouse_move(&mut h, 1.0, 1.0);
        assert_eq!(s.state().flags(), 4);
        assert_eq!(s.state().point, [7.0, 9.0]);
    }
}
