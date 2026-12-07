//! A list row whose state and virtuals are another crate's Rust object (R6 WONLobby round 16).
//!
//! WONGUI's lists hold their rows as C++ `ListItem`s and call their virtuals (Paint, CalcDimensions, Compare,
//! CanSelect, MouseDown). The lobby's own rows (the room tree's, the friends and user lists', the game room's
//! players') were C++ subclasses with a few members each. They are now two generic C++ shells, `RustRow : ListItem`
//! and `RustTextRow : TextListItem` (WONLobbyGUI.h), each holding one `EeWonRow`: a callback table the owning crate
//! registers with the row (`EeWonRowTable`, one per row kind; ee_won_lobby's rows.rs) and that crate's state. The
//! shells' virtuals are `ee_won_row_call`, their destructor `ee_won_row_free`.
//!
//! The list's other users reach a row's state from its `ListItem*` through `of`: the row is bound to its shell when
//! the owner made it (`bind`) and unbound when it is freed. Rows live on the window thread only; the registry is
//! that thread's.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// What a row's shell calls.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonRowCall {
    /// `Paint(*(Graphics*)a, list)`.
    Paint = 0,
    /// `CalcDimensions(list)`.
    CalcDimensions = 1,
    /// `Compare(other, list)`: `a` the other row's id (`RowRef::id`), `b` the other item.
    Compare = 2,
    /// `CanSelect(list, a, b)` (0 or 1).
    CanSelect = 3,
    /// `MouseDown(list, a, b, c)`.
    MouseDown = 4,
}

/// One row kind's calls (the owning crate's).
pub struct EeWonRowTable {
    /// a virtual of the row: (the owner's state, the call, the shell, the list, a, b, c)
    pub call: unsafe fn(*mut c_void, EeWonRowCall, *mut c_void, *mut c_void, isize, isize, isize) -> isize,
    /// the end of the row (its shell's destructor): the state's members released, the state freed
    pub free: unsafe fn(*mut c_void),
}

/// A Rust row: its kind's table and its state. Made by the owner (`new`), freed when its last `Arc` drops.
pub struct EeWonRow {
    id: usize,
    table: &'static EeWonRowTable,
    state: usize,
}

impl Drop for EeWonRow {
    fn drop(&mut self) {
        if let Ok(mut g) = by_id().lock() {
            g.remove(&self.id);
        }
        // SAFETY: the table's own contract over its state
        unsafe { (self.table.free)(self.state as *mut c_void) };
    }
}

/// Shared reference to a Rust row (`Arc<EeWonRow>`).
#[derive(Clone)]
pub struct RowRef(Arc<EeWonRow>);

impl RowRef {
    /// Stable non-zero identifier for this row.
    pub fn id(&self) -> usize {
        self.0.id
    }

    /// Calls a virtual of the row's table.
    pub fn call(&self, call: EeWonRowCall, item: isize, list: isize, a: isize, b: isize, c: isize) -> isize {
        // SAFETY: the table's own contract over its state
        unsafe {
            (self.0.table.call)(self.0.state as *mut c_void, call, item as *mut c_void, list as *mut c_void, a, b, c)
        }
    }

    /// The state of this row when it is of `table`.
    pub fn state(&self, table: &'static EeWonRowTable) -> Option<*mut c_void> {
        std::ptr::eq(self.0.table, table).then_some(self.0.state as *mut c_void)
    }
}

static NEXT_ID: AtomicUsize = AtomicUsize::new(1);

fn rows_by_item() -> &'static Mutex<BTreeMap<usize, Arc<EeWonRow>>> {
    static MAP: OnceLock<Mutex<BTreeMap<usize, Arc<EeWonRow>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn by_id() -> &'static Mutex<BTreeMap<usize, Weak<EeWonRow>>> {
    static MAP: OnceLock<Mutex<BTreeMap<usize, Weak<EeWonRow>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// A row of a kind over its state (not yet bound to a shell).
pub fn new(table: &'static EeWonRowTable, state: *mut c_void) -> RowRef {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let arc = Arc::new(EeWonRow { id, table, state: state as usize });
    if let Ok(mut g) = by_id().lock() {
        g.insert(id, Arc::downgrade(&arc));
    }
    RowRef(arc)
}

/// Binds the row to the shell made for it.
pub fn bind(row: RowRef, item: *mut c_void) {
    if let Ok(mut g) = rows_by_item().lock() {
        g.insert(item as usize, row.0);
    }
}

/// The row whose shell is `item`, if any.
pub fn row_of(item: *mut c_void) -> Option<RowRef> {
    rows_by_item().lock().ok()?.get(&(item as usize)).cloned().map(RowRef)
}

/// The state of the row whose shell is `item`, when it is a Rust row of this table.
pub fn of(item: *mut c_void, table: &'static EeWonRowTable) -> Option<*mut c_void> {
    row_of(item)?.state(table)
}

/// The state of a row by its id (`Compare`'s `a` argument), when it is of this table.
pub fn state(id: usize, table: &'static EeWonRowTable) -> Option<*mut c_void> {
    let arc = by_id().lock().ok()?.get(&id)?.upgrade()?;
    RowRef(arc).state(table)
}

/// Unbinds and drops the row attached to `item` (its shell's destructor).
pub fn free_item(item: *mut c_void) {
    if item.is_null() {
        return;
    }
    let removed = rows_by_item().lock().ok().and_then(|mut g| g.remove(&(item as usize)));
    drop(removed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    thread_local! {
        static LOG: RefCell<Vec<(u32, isize)>> = const { RefCell::new(Vec::new()) };
        static FREED: Cell<usize> = const { Cell::new(0) };
    }

    unsafe fn call(
        s: *mut c_void,
        c: EeWonRowCall,
        _i: *mut c_void,
        _l: *mut c_void,
        a: isize,
        _: isize,
        _: isize,
    ) -> isize {
        LOG.with(|l| l.borrow_mut().push((c as u32, a)));
        s as isize + a
    }
    unsafe fn free(s: *mut c_void) {
        FREED.with(|f| f.set(s as usize));
    }
    static TABLE: EeWonRowTable = EeWonRowTable { call, free };
    static OTHER: EeWonRowTable = EeWonRowTable { call, free };

    #[test]
    fn a_row_dispatches_to_its_table_and_frees_once() {
        let row = new(&TABLE, 0x40 as *mut c_void);
        let id = row.id();
        bind(row, 0x1234 as *mut c_void);
        let found = row_of(0x1234 as *mut c_void).expect("bound row");
        assert_eq!(found.id(), id);
        assert_eq!(of(0x1234 as *mut c_void, &TABLE), Some(0x40 as *mut c_void));
        assert_eq!(of(0x1234 as *mut c_void, &OTHER), None);
        assert_eq!(of(0x9999 as *mut c_void, &TABLE), None);
        assert_eq!(state(id, &TABLE), Some(0x40 as *mut c_void));
        let r = found.call(EeWonRowCall::Compare, 0x1234, 0, 2, 0, 0);
        assert_eq!(r, 0x42);
        assert_eq!(LOG.with(|l| l.borrow().clone()), vec![(2, 2)]);
        drop(found);
        free_item(0x1234 as *mut c_void);
        assert_eq!(FREED.with(|f| f.get()), 0x40);
        assert!(row_of(0x1234 as *mut c_void).is_none());
        free_item(std::ptr::null_mut());
    }
}
