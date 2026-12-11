//! The civilization list box (`EECBUIListBox`) as a model: its lines, its selection and its members, for the
//! model-backed screens' lists (the civilization choice's and the builder's; no toolkit list box of the class is
//! made any more).

use crate::screens::civ_whole::*;

/// A civilization list box whose lines live in Rust (a model-backed screen's: the screen has no toolkit form, so the
/// list has no toolkit control). It answers the list's ops (`EE_SCREENS_CBW_L_*`) as the toolkit's `UILBString` base
/// does (its lines, its selection) with the `EECBUIListBox` members beside them; the class's logic
/// ([`crate::screens::civ_list`]) runs on it through [`OwnList`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CivListBox {
    pub lines: Vec<Vec<u8>>,
    /// `mCurrentSelection`, `mHasSelection`.
    pub selection: u32,
    pub has_selection: bool,
    /// `mAutoSelect`.
    pub auto_select: bool,
    pub upgrades_only: bool,
    pub show_points: bool,
    pub sort: bool,
    pub copied_points: bool,
    pub tabable: bool,
    /// The first line shown (the scroll bar's value; the screen scrolls it).
    pub scroll: usize,
    /// The list's selection-changed trigger fired since [`CivListBox::take_fired`] (a selection change asked to
    /// fire): the screen runs the trigger's event after the change.
    fired: bool,
}

impl CivListBox {
    /// `EECBUIListBox(..)`: upgrades only, the points shown, sorted, `tabable` (its table's start-checked flag); its
    /// constructor's `ChangeSelectionIndex(0, false, false)` selects nothing in an empty list.
    pub fn new(tabable: bool) -> Self {
        CivListBox { upgrades_only: true, show_points: true, sort: true, tabable, ..CivListBox::default() }
    }

    /// The selected line, when there are lines and a selection (`GetCurrentSelection`'s OK).
    pub fn current(&self) -> Option<u32> {
        (!self.lines.is_empty() && self.has_selection).then_some(self.selection)
    }

    /// `UIListBox::ChangeSelectionIndex(index, fire, ..)`: past the end the last line; a change fires.
    pub fn select(&mut self, index: u32, fire: bool) {
        let count = self.lines.len() as u32;
        let index = if count > 0 && index >= count { count - 1 } else { index };
        if !self.has_selection || self.selection != index {
            self.selection = index;
            self.fired |= fire;
            self.has_selection = true;
        }
    }

    /// `DeleteAllEntries`: no line, no selection.
    pub fn delete_all(&mut self) {
        self.lines.clear();
        self.selection = 0;
        self.has_selection = false;
    }

    /// `DeleteLine(i)`: the line gone, the selection kept on its line.
    pub fn delete(&mut self, i: u32) {
        if (i as usize) < self.lines.len() {
            self.lines.remove(i as usize);
        }
        let count = self.lines.len() as u32;
        if self.has_selection && (self.selection > i || count > 0 && self.selection == count) {
            self.selection -= 1;
        }
    }

    /// Whether the selection-changed trigger fired since the last call.
    pub fn take_fired(&mut self) -> bool {
        std::mem::take(&mut self.fired)
    }
}

/// `GetCurrentSelection`'s error without a selection (`kErrorNotAllowed`).
const ERROR_NOT_ALLOWED: i64 = 0xd;

/// The list `p` of [`OwnList`]'s list ops: any non-zero value (the ops' callers take 0 for "no list").
pub const OWN_LIST: usize = 1;

/// A host whose list ops (`EE_SCREENS_CBW_L_*`) are a [`CivListBox`]'s (any list, [`OWN_LIST`] by convention) and
/// whose other ops are `host`'s (none without one): the list box class's logic ([`crate::screens::civ_list`]) over a
/// Rust list. The list answers as the toolkit's `UILBString` base did (its lines, its selection) with the
/// `EECBUIListBox` members beside them.
pub struct OwnList<'a, H: CbHost + ?Sized> {
    pub host: Option<&'a mut H>,
    pub list: &'a mut CivListBox,
}

impl<H: CbHost + ?Sized> CbHost for OwnList<'_, H> {
    fn op(&mut self, op: u32, p: usize, a: i64, b: i64, c: i64, text: &[u8], out: &mut EeScreensCbOut) -> i64 {
        let list = &mut *self.list;
        match op {
            EE_SCREENS_CBW_L_COUNT => list.lines.len() as i64,
            EE_SCREENS_CBW_L_LINE => {
                out.text = list.lines.get(a as usize).cloned().unwrap_or_default();
                0
            }
            EE_SCREENS_CBW_L_SET_LINE => {
                if let Some(line) = list.lines.get_mut(a as usize) {
                    *line = text.to_vec();
                }
                0
            }
            EE_SCREENS_CBW_L_APPEND => {
                list.lines.push(text.to_vec());
                0
            }
            EE_SCREENS_CBW_L_DELETE => {
                list.delete(a as u32);
                0
            }
            EE_SCREENS_CBW_L_DELETE_ALL => {
                list.delete_all();
                0
            }
            EE_SCREENS_CBW_L_SELECT => {
                list.select(a as u32, b != 0);
                0
            }
            EE_SCREENS_CBW_L_CURRENT => {
                out.values.push(list.selection as i64);
                if list.current().is_some() {
                    0
                } else {
                    ERROR_NOT_ALLOWED
                }
            }
            EE_SCREENS_CBW_L_AUTO => list.auto_select as i64,
            EE_SCREENS_CBW_L_HAS => list.has_selection as i64,
            EE_SCREENS_CBW_L_INDEX => list.selection as i64,
            EE_SCREENS_CBW_L_FLAG => {
                (match a {
                    EE_SCREENS_CBW_FLAG_UPGRADES_ONLY => list.upgrades_only,
                    EE_SCREENS_CBW_FLAG_SHOW_POINTS => list.show_points,
                    EE_SCREENS_CBW_FLAG_SORT => list.sort,
                    _ => list.copied_points,
                }) as i64
            }
            EE_SCREENS_CBW_L_SET_FLAG => {
                let value = b != 0;
                match a {
                    EE_SCREENS_CBW_FLAG_UPGRADES_ONLY => list.upgrades_only = value,
                    EE_SCREENS_CBW_FLAG_SHOW_POINTS => list.show_points = value,
                    EE_SCREENS_CBW_FLAG_SORT => list.sort = value,
                    _ => list.copied_points = value,
                }
                0
            }
            // redrawing is the screen's (it draws the lines every frame)
            _ if (EE_SCREENS_CBW_L_COUNT..=EE_SCREENS_CBW_L_DRAW_END).contains(&op) => 0,
            _ => self.host.as_deref_mut().map_or(0, |h| h.op(op, p, a, b, c, text, out)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_selects_deletes_and_answers_its_ops() {
        let mut l = CivListBox::new(true);
        assert_eq!(l.current(), None);
        l.select(3, true);
        // no line: line 3 kept, but no current selection
        assert_eq!((l.selection, l.current(), l.take_fired(), l.take_fired()), (3, None, true, false));
        l.lines = vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()];
        l.select(9, false);
        assert_eq!((l.current(), l.take_fired()), (Some(2), false));
        l.delete(0);
        assert_eq!((l.current(), l.lines.len()), (Some(1), 2));
        l.delete(1);
        assert_eq!(l.current(), Some(0));
        let mut out = EeScreensCbOut::default();
        let mut op = |l: &mut CivListBox, op: u32, a: i64, b: i64| {
            OwnList::<dyn CbHost> { host: None, list: l }.op(op, OWN_LIST, a, b, 0, b"", &mut out)
        };
        assert_eq!(op(&mut l, EE_SCREENS_CBW_L_CURRENT, 0, 0), 0);
        assert_eq!(op(&mut l, EE_SCREENS_CBW_L_FLAG, EE_SCREENS_CBW_FLAG_SORT, 0), 1);
        op(&mut l, EE_SCREENS_CBW_L_SET_FLAG, EE_SCREENS_CBW_FLAG_SORT, 0);
        assert!(!l.sort);
        l.delete_all();
        assert_eq!(op(&mut l, EE_SCREENS_CBW_L_CURRENT, 0, 0), 0xd);
        // no redrawing (the screen draws), no host for the other ops
        assert_eq!(op(&mut l, EE_SCREENS_CBW_L_DRAW_BEGIN, 0, 0), 0);
        assert_eq!(op(&mut l, EE_SCREENS_CBW_STRING, 7, 0), 0);
    }
}
