//! The scenario editor form's own events with state, whole in Rust behind one C++ event (`EESEERust`,
//! `ee/EESEARust.h`): the hide-UI check box (`EESEEHideUI`: the framed or the full game view posted as a viewport
//! change), the viewport change (`EESEEChangeViewport`: the editor's game view set, its UI shown or hidden, all
//! redrawn), the toolbar's quick load and quick save (`EESEEQuickLoad`, `EESEEQuickSave`: the editor's shared quick
//! save/load action while the event lives).

// ---- the kinds (`EESEERust`'s constructor)

/// `EESEEHideUI`.
pub const EE_SCREENS_SEE_HIDE_UI: u32 = 1;
/// `EESEEChangeViewport` (its rectangle and flag: `ee_screens_see_viewport`).
pub const EE_SCREENS_SEE_CHANGE_VIEWPORT: u32 = 2;
/// `EESEEQuickLoad` (object: the quick save/load action).
pub const EE_SCREENS_SEE_QUICK_LOAD: u32 = 3;
/// `EESEEQuickSave` (object: the quick save/load action).
pub const EE_SCREENS_SEE_QUICK_SAVE: u32 = 4;
/// `EEUIFSEEMapType` (object: the map tab, `EEUIFSEMap`).
#[cfg(test)]
pub const EE_SCREENS_SEE_MAP_TYPE: u32 = 13;
/// `EEUIETerrainTypeChange` (object: the terrain tab's group token): the tab's type change.
#[cfg(test)]
pub const EE_SCREENS_SEE_TERRAIN_TYPE: u32 = 4000;
/// `EEUIETerrainColorChange` (object: the terrain tab's group): the tab's colour change.
#[cfg(test)]
pub const EE_SCREENS_SEE_TERRAIN_COLOR: u32 = 4001;

// ---- the host's ops (`ee_screenscpp_see`: `p`, `q` and `r` pointers, `i` up to 4 integers, `f` up to 4 floats)

/// The object p referenced / released.
pub const EE_SCREENS_SEE_OP_REFERENCE: u32 = 1;
pub const EE_SCREENS_SEE_OP_DEREFERENCE: u32 = 2;
/// -> whether the check box p is checked.
#[cfg(test)]
pub const EE_SCREENS_SEE_OP_CHECKED: u32 = 3;
/// A viewport change to the rectangle f0..f3 (left, top, right, bottom), the UI hidden when i0, posted -> the
/// post's result.
pub const EE_SCREENS_SEE_OP_POST_VIEWPORT: u32 = 4;
/// -> whether the scenario editor's form exists.
pub const EE_SCREENS_SEE_OP_HAS_EDITOR: u32 = 5;
/// The editor's game view set to the rectangle f0..f3, its UI shown when i0 (`SetGameView`).
pub const EE_SCREENS_SEE_OP_SET_GAME_VIEW: u32 = 6;
/// Everything redrawn (`gUIManager->RedrawAll`).
pub const EE_SCREENS_SEE_OP_REDRAW_ALL: u32 = 7;
/// The scenario editor shows the loaded object p (`PostShowLoadedObject`; the event's form is the editor's).
pub const EE_SCREENS_SEE_OP_SHOW_LOADED: u32 = 8;
/// A quick save action of the quick save/load action p posted.
pub const EE_SCREENS_SEE_OP_QUICK_SAVE: u32 = 9;
/// -> the combo box p's selection, -1 for none.
#[cfg(test)]
pub const EE_SCREENS_SEE_OP_COMBO_SELECTION: u32 = 20;
/// The map tab p's elevation boxes shown (i0 != 0) or hidden (`ShowElevationControls`).
#[cfg(test)]
pub const EE_SCREENS_SEE_OP_MAP_ELEVATION: u32 = 23;
/// Whether the editor form exists.
pub const EE_SCREENS_SEEX_HAS_EDITOR: u32 = 4000;
/// The terrain tab of the group p told of its list q's change i0 (`EE_SCREENS_SETN_TYPE_CHANGE` or
/// `EE_SCREENS_SETN_COLOR_CHANGE`; `ee_screens_setn_call`, Rust).
#[cfg(test)]
pub const EE_SCREENS_SEE_OP_TERRAIN_CHANGE: u32 = 4000;

/// The form, the controls and the actions.
pub trait SeeHost {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32;
}

fn call<H: SeeHost + ?Sized>(h: &mut H, op: u32, p: usize, ints: [i32; 2], floats: [f32; 4]) -> i32 {
    call3(h, op, [p, 0, 0], [ints[0], ints[1], 0, 0], floats)
}

#[cfg(test)]
fn call2<H: SeeHost + ?Sized>(h: &mut H, op: u32, p: usize, q: usize, ints: [i32; 2], floats: [f32; 4]) -> i32 {
    call3(h, op, [p, q, 0], [ints[0], ints[1], 0, 0], floats)
}

fn call3<H: SeeHost + ?Sized>(h: &mut H, op: u32, p: [usize; 3], ints: [i32; 4], floats: [f32; 4]) -> i32 {
    let (mut i, mut f) = (ints, floats);
    h.op(op, p, &mut i, &mut f)
}

/// Shared state owned by a scenario event and its viewport updates.
pub type SeeEventRef = std::sync::Arc<std::sync::Mutex<Option<SeeKind>>>;

/// What an event does.
#[derive(Clone, Debug, PartialEq)]
pub enum SeeKind {
    /// the views posted unchecked and checked (the original's +0x0c and +0x1c rectangles): all zero when made,
    /// Historical host replay of the retired Hide UI checkbox.
    #[cfg(test)]
    HideUi {
        unchecked: [f32; 4],
        checked: [f32; 4],
    },
    ChangeViewport {
        rectangle: [f32; 4],
        hidden: bool,
    },
    QuickLoad {
        owner: usize,
    },
    QuickSave {
        owner: usize,
    },
    #[cfg(test)]
    MapType {
        map: usize,
    },
    /// the terrain tab's list change: `group` the tab's group, `what` its `EE_SCREENS_SETN_*_CHANGE`
    #[cfg(test)]
    TerrainChange {
        group: usize,
        what: u32,
    },
    /// the trigger-only save (Ctrl+S, once `EEUIESaveScenarioTriggersOnly`): run by the editor form's host
    /// (`editor_form.rs`), not by `process_in`
    SaveTriggersOnly,
}

impl SeeKind {
    /// The event of `kind` (`object`: the quick save/load action, referenced); None for an unknown kind.
    pub fn new<H: SeeHost + ?Sized>(h: &mut H, kind: u32, object: usize) -> Option<SeeKind> {
        Some(match kind {
            #[cfg(test)]
            EE_SCREENS_SEE_HIDE_UI => SeeKind::HideUi { unchecked: [0.0; 4], checked: [0.0; 4] },
            EE_SCREENS_SEE_CHANGE_VIEWPORT => SeeKind::ChangeViewport { rectangle: [0.0; 4], hidden: false },
            #[cfg(test)]
            EE_SCREENS_SEE_MAP_TYPE => SeeKind::MapType { map: object },
            #[cfg(test)]
            EE_SCREENS_SEE_TERRAIN_TYPE => SeeKind::TerrainChange {
                group: object,
                what: crate::screens::editor_terrain::EE_SCREENS_SETN_TYPE_CHANGE,
            },
            #[cfg(test)]
            EE_SCREENS_SEE_TERRAIN_COLOR => SeeKind::TerrainChange {
                group: object,
                what: crate::screens::editor_terrain::EE_SCREENS_SETN_COLOR_CHANGE,
            },
            crate::screens::editor_form::EE_SCREENS_SEE_SAVE_TRIGGERS_ONLY => SeeKind::SaveTriggersOnly,
            EE_SCREENS_SEE_QUICK_LOAD | EE_SCREENS_SEE_QUICK_SAVE => {
                call(h, EE_SCREENS_SEE_OP_REFERENCE, object, [0; 2], [0.0; 4]);
                if kind == EE_SCREENS_SEE_QUICK_LOAD {
                    SeeKind::QuickLoad { owner: object }
                } else {
                    SeeKind::QuickSave { owner: object }
                }
            }
            _ => return None,
        })
    }

    /// The viewport change's rectangle and flag.
    pub fn set_viewport(&mut self, to: [f32; 4], to_hidden: bool) {
        if let SeeKind::ChangeViewport { rectangle, hidden } = self {
            *rectangle = to;
            *hidden = to_hidden;
        }
    }

    /// The hide-UI event's two views (`EESETriggerScreen::Enter`: the original's inline `SetRectangles`).
    #[cfg(test)]
    pub fn set_hide_ui_views(&mut self, to_unchecked: [f32; 4], to_checked: [f32; 4]) {
        if let SeeKind::HideUi { unchecked, checked } = self {
            *unchecked = to_unchecked;
            *checked = to_checked;
        }
    }

    /// `ProcessEvent(form, entity)` for the events that do not read their form.
    pub fn process<H: SeeHost + ?Sized>(&self, h: &mut H, entity: usize) -> i32 {
        #[cfg(not(test))]
        let _ = entity;
        match self {
            #[cfg(test)]
            SeeKind::HideUi { unchecked, checked } => {
                let is_checked = call(h, EE_SCREENS_SEE_OP_CHECKED, entity, [0; 2], [0.0; 4]) != 0;
                let rectangle = if is_checked { *checked } else { *unchecked };
                // the check box read again for the flag, as the original's second GetIsChecked
                let hidden = call(h, EE_SCREENS_SEE_OP_CHECKED, entity, [0; 2], [0.0; 4]);
                call(h, EE_SCREENS_SEE_OP_POST_VIEWPORT, 0, [hidden, 0], rectangle)
            }
            SeeKind::ChangeViewport { rectangle, hidden } => {
                if call(h, EE_SCREENS_SEE_OP_HAS_EDITOR, 0, [0; 2], [0.0; 4]) != 0 {
                    call(h, EE_SCREENS_SEE_OP_SET_GAME_VIEW, 0, [i32::from(!*hidden), 0], *rectangle);
                    call(h, EE_SCREENS_SEE_OP_REDRAW_ALL, 0, [0; 2], [0.0; 4]);
                }
                0
            }
            SeeKind::QuickLoad { owner } => {
                call(h, EE_SCREENS_SEE_OP_SHOW_LOADED, *owner, [0; 2], [0.0; 4]);
                0
            }
            SeeKind::QuickSave { owner } => {
                call(h, EE_SCREENS_SEE_OP_QUICK_SAVE, *owner, [0; 2], [0.0; 4]);
                0
            }
            #[cfg(test)]
            SeeKind::MapType { map } => {
                // the original's unsigned `selection > 0` (none reads as -1: shown)
                let selection = call(h, EE_SCREENS_SEE_OP_COMBO_SELECTION, entity, [0; 2], [0.0; 4]) as u32;
                call(h, EE_SCREENS_SEE_OP_MAP_ELEVATION, *map, [i32::from(selection > 0), 0], [0.0; 4]);
                0
            }
            #[cfg(test)]
            SeeKind::TerrainChange { group, what } => {
                call2(h, EE_SCREENS_SEE_OP_TERRAIN_CHANGE, *group, entity, [*what as i32, 0], [0.0; 4]);
                0
            }
            // the editor form's host runs it (`ee_screens_see_process`)
            SeeKind::SaveTriggersOnly => 0,
        }
    }

    /// The event freed: the quick save/load action released.
    pub fn free<H: SeeHost + ?Sized>(&self, h: &mut H) {
        if let SeeKind::QuickLoad { owner } | SeeKind::QuickSave { owner } = self {
            call(h, EE_SCREENS_SEE_OP_DEREFERENCE, *owner, [0; 2], [0.0; 4]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rec {
        log: Vec<String>,
        checked: bool,
        editor: bool,
        selection: i32,
    }

    impl SeeHost for Rec {
        fn op(&mut self, op: u32, ptrs: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
            let [p, q, r] = ptrs;
            match op {
                EE_SCREENS_SEE_OP_COMBO_SELECTION => {
                    return self.selection;
                }
                EE_SCREENS_SEE_OP_TERRAIN_CHANGE => {
                    self.log.push(format!("{op} p{p} q{q} r{r} {i:?}"));
                    return 0;
                }
                EE_SCREENS_SEE_OP_CHECKED => return i32::from(self.checked),
                EE_SCREENS_SEE_OP_HAS_EDITOR => return i32::from(self.editor),
                EE_SCREENS_SEE_OP_POST_VIEWPORT => {
                    self.log.push(format!("post {f:?} {}", i[0]));
                    return 5;
                }
                _ => {}
            }
            self.log.push(format!("{op} p{p} {:?} {f:?}", &i[..2]));
            0
        }
    }

    fn rec() -> Rec {
        Rec { log: Vec::new(), checked: false, editor: true, selection: 0 }
    }

    #[test]
    fn hide_ui_posts_the_view_of_the_check_state() {
        let mut h = rec();
        let e = SeeKind::new(&mut h, EE_SCREENS_SEE_HIDE_UI, 0).unwrap();
        assert_eq!(e.process(&mut h, 2), 5);
        h.checked = true;
        e.process(&mut h, 2);
        assert_eq!(h.log, ["post [0.0, 0.0, 0.0, 0.0] 0", "post [0.0, 0.0, 0.0, 0.0] 1"]);
        // the trigger tab's views: unchecked the first, checked the second
        let mut e = e;
        e.set_hide_ui_views([0.0, 0.0, 1024.0, 606.0], [0.0, 0.0, 1024.0, 447.0]);
        h.log.clear();
        e.process(&mut h, 2);
        h.checked = false;
        e.process(&mut h, 2);
        assert_eq!(h.log, ["post [0.0, 0.0, 1024.0, 447.0] 1", "post [0.0, 0.0, 1024.0, 606.0] 0"]);
    }

    #[test]
    fn viewport_change_sets_the_view_when_the_editor_is_open() {
        let mut h = rec();
        let mut e = SeeKind::new(&mut h, EE_SCREENS_SEE_CHANGE_VIEWPORT, 0).unwrap();
        e.set_viewport([1.0, 2.0, 3.0, 4.0], true);
        e.process(&mut h, 0);
        assert_eq!(h.log, ["6 p0 [0, 0] [1.0, 2.0, 3.0, 4.0]", "7 p0 [0, 0] [0.0, 0.0, 0.0, 0.0]"]);
        h.log.clear();
        h.editor = false;
        e.process(&mut h, 0);
        assert!(h.log.is_empty());
        assert_eq!(SeeKind::new(&mut h, 99, 0), None);
    }

    #[test]
    fn quick_load_and_save_hold_their_action() {
        let mut h = rec();
        let l = SeeKind::new(&mut h, EE_SCREENS_SEE_QUICK_LOAD, 0x40).unwrap();
        let s = SeeKind::new(&mut h, EE_SCREENS_SEE_QUICK_SAVE, 0x40).unwrap();
        l.process(&mut h, 0);
        s.process(&mut h, 0);
        l.free(&mut h);
        s.free(&mut h);
        let ops: Vec<&str> = h.log.iter().map(|x| x.split(' ').next().unwrap()).collect();
        assert_eq!(ops, ["1", "1", "8", "9", "2", "2"]);
        assert!(h.log.iter().all(|x| x.contains("p64")));
    }

    #[test]
    fn map_type_shows_the_elevation_boxes_for_a_file() {
        let mut h = rec();
        let e = SeeKind::new(&mut h, EE_SCREENS_SEE_MAP_TYPE, 0x40).unwrap();
        for selection in [0, 2, -1] {
            h.selection = selection;
            e.process(&mut h, 1);
        }
        let shows: Vec<&str> = h.log.iter().map(|x| &x[..9]).collect();
        assert_eq!(shows, ["23 p64 [0", "23 p64 [1", "23 p64 [1"]);
    }

    #[test]
    fn terrain_changes_tell_the_tab_of_the_list() {
        let mut h = rec();
        let t = SeeKind::new(&mut h, EE_SCREENS_SEE_TERRAIN_TYPE, 0x50).unwrap();
        let c = SeeKind::new(&mut h, EE_SCREENS_SEE_TERRAIN_COLOR, 0x50).unwrap();
        assert_eq!(t.process(&mut h, 0x60), 0);
        c.process(&mut h, 0x70);
        t.free(&mut h);
        let op = EE_SCREENS_SEE_OP_TERRAIN_CHANGE;
        assert_eq!(h.log, [format!("{op} p80 q96 r0 [5, 0, 0, 0]"), format!("{op} p80 q112 r0 [6, 0, 0, 0]")]);
    }
}
