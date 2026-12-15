//! The registered HUD owns its fields and command group. Short accesses
//! release the lock before a game callback can replace either record.
#![allow(non_snake_case)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use crate::screens::main_form::*;

use super::mouse_modes::{EeScreensBuildGateFields, EeScreensBuildWallFields, Placement};

pub(crate) struct RustMainGameForm {
    pub(super) owner: &'static crate::sim_world::WorldCell,
    pub(super) session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
    wall: Placement<EeScreensBuildWallFields>,
    pub(super) gate: Placement<EeScreensBuildGateFields>,
    fields: Mutex<EeScreensMainFormFields>,
    shortcuts: Mutex<Option<Box<super::hud_shortcuts::Groups>>>,
    group: Mutex<Option<EEUIFMGMainGroup>>,
    pub(super) group_key: AtomicUsize,
}

impl RustMainGameForm {
    pub(super) fn new(
        owner: &'static crate::sim_world::WorldCell,
        session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
    ) -> Self {
        Self {
            owner,
            session,
            wall: Placement::new(EeScreensBuildWallFields::new(false)),
            gate: Placement::new(EeScreensBuildGateFields::new(false)),
            fields: Default::default(),
            shortcuts: Default::default(),
            group: Default::default(),
            group_key: Default::default(),
        }
    }
}

/// A simulation-driven mode change may terminate a live placement.
pub(crate) fn wall(form: usize) -> Option<Placement<EeScreensBuildWallFields>> {
    Some(super::world_form::get_by_key(form)?.hud.as_ref()?.wall.clone())
}

pub(crate) fn gate(form: usize) -> Option<Placement<EeScreensBuildGateFields>> {
    Some(super::world_form::get_by_key(form)?.hud.as_ref()?.gate.clone())
}

pub(crate) fn with_fields<R>(form: usize, f: impl FnOnce(&mut EeScreensMainFormFields) -> R) -> Option<R> {
    with_registered_fields(form, |fields, _, _| f(fields))
}

/// Retain the same session across a form call, even if reentry replaces the HUD.
pub(super) fn with_registered_fields<R>(
    form: usize,
    f: impl FnOnce(
        &mut EeScreensMainFormFields,
        &'static crate::sim_world::WorldCell,
        &std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
    ) -> R,
) -> Option<R> {
    let state = super::world_form::get_by_key(form)?;
    let hud = state.hud.as_ref()?;
    let mut fields = hud.fields.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(&mut fields, hud.owner, &hud.session))
}

/// A local-player simulation update can rebuild command shortcuts.
pub(crate) fn with_shortcuts<R>(
    form: usize,
    f: impl FnOnce(&mut Option<Box<super::hud_shortcuts::Groups>>) -> R,
) -> Option<R> {
    let state = super::world_form::get_by_key(form)?;
    let mut shortcuts = state.hud.as_ref()?.shortcuts.lock().unwrap_or_else(|e| e.into_inner());
    Some(f(&mut shortcuts))
}

thread_local! {
    // Actions, timers and the debug tool belong to the UI thread. Simulation
    // and render callbacks access the shared fields and group above.
    static OBJECTS: RefCell<BTreeMap<usize, Rc<RefCell<EeScreensMainFormObjects>>>> = const { RefCell::new(BTreeMap::new()) };
}

pub(super) fn register_objects(form: usize) {
    let old = OBJECTS.with_borrow_mut(|all| all.insert(form, Default::default()));
    assert!(old.is_none(), "HUD objects registered twice");
}

pub(super) fn remove_objects(form: usize) {
    let old = OBJECTS.with_borrow_mut(|all| all.remove(&form));
    drop(old);
}

/// Extract handles, owned values or snapshots before calling back into the game.
pub(crate) fn with_objects<R>(form: usize, f: impl FnOnce(&mut EeScreensMainFormObjects) -> R) -> Option<R> {
    let objects = OBJECTS.with_borrow(|all| all.get(&form).cloned())?;
    let mut objects = objects.borrow_mut();
    Some(f(&mut objects))
}

/// Only the identity travels through legacy command callbacks. Replacing a
/// group gives it a fresh identity even if the allocator reuses memory.
pub(crate) fn main_group_key(form: usize) -> usize {
    super::world_form::get_by_key(form)
        .and_then(|f| f.hud.as_ref().map(|hud| hud.group_key.load(Ordering::Acquire)))
        .unwrap_or(0)
}

pub(super) fn replace_group(form: usize, create: bool) {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let Some(state) = super::world_form::get_by_key(form) else { return };
    let Some(hud) = state.hud.as_ref() else { return };
    let mut slot = hud.group.lock().unwrap_or_else(|e| e.into_inner());
    let key = if create { NEXT.fetch_add(1, Ordering::Relaxed) } else { 0 };
    *slot = create.then(|| EEUIFMGMainGroup { owner: form, fields: Default::default(), status: Default::default() });
    if let Some(group) = slot.as_ref() {
        hud.session.ui.register_panel(&group.fields.mReset);
    }
    hud.group_key.store(key, Ordering::Release);
}

pub(crate) fn with_group<R>(key: usize, f: impl FnOnce(&mut EEUIFMGMainGroup) -> R) -> Option<R> {
    let state = super::world_form::group_owner(key)?;
    let hud = state.hud.as_ref()?;
    let mut group = hud.group.lock().unwrap_or_else(|e| e.into_inner());
    if hud.group_key.load(Ordering::Acquire) != key {
        return None;
    }
    Some(f(group.as_mut()?))
}

/// `EEUIFMainGame`'s plain members (ee/EEUIFMainGame.h), in the class's order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScreensMainFormFields {
    /// the keyboard and mouse modes of each interface state (`EE_SCREENS_MF_MODE_*`; 2: the cinematic's keys)
    pub mKeyboardModes: [i32; 22],
    pub mMouseModes: [i32; 22],
    /// the interface state (5: gate, 6: wall, 0x11: no scrolling)
    pub mUIState: i32,
    /// the background media (-1: none)
    pub mMediaID: i32,
    /// the enabled entity group and the index into the panel groups
    pub mEntityGroup: i32,
    pub mCurrentGroup: u32,
    /// the poll's elapsed time
    pub mElapsed: u32,
    pub mHotKeyMode: u32,
    pub mEntityGroupSet: bool,
    pub mIsCursorLocked: bool,
    pub mRefreshGroup: bool,
    pub mB5F0: bool,
    pub mB5F1: bool,
    pub mInfoBlinking: bool,
    pub mIsButtonBlinking: bool,
}

/// Timers and actions owned by the HUD's UI thread.
#[derive(Debug, Default)]
pub struct EeScreensMainFormObjects {
    /// the unit hack (a `Box` the form owns: ui14a_direct.rs)
    pub(crate) mUnitHack: Option<Box<crate::screens::unit_hack_calls::UnitHackState>>,
    /// The HUD owns the 200 ms timer between construction and teardown.
    pub(crate) mPoll: Option<Box<ee_base::time::EeTimePoll>>,
    /// Each action slot holds the initial reference until released or replaced.
    pub(crate) mScroll: crate::gamecpp::game_actions_cpp_host::GameAction,
    pub(crate) mMouseClick: crate::gamecpp::game_actions_cpp_host::GameAction,
    pub(crate) mLasso: crate::gamecpp::game_actions_cpp_host::GameAction,
    pub(crate) mBuild: crate::gamecpp::game_actions_cpp_host::GameAction,
    pub(crate) mCalamity: crate::gamecpp::game_actions_cpp_host::GameAction,
}

#[derive(Debug)]
#[allow(clippy::upper_case_acronyms)]
pub(crate) struct EEUIFMGMainGroup {
    pub(crate) fields: EeScreensMainGroupFields,
    pub(crate) owner: usize,
    pub(crate) status: StatusFields,
}

/// Fill and Refresh share these slots. A nested callback can replace the group
/// while a previous update still has its own reference to the slots.
pub type StatusFields = std::sync::Arc<std::sync::Mutex<EeScreensStatusBoxFields>>;

/// The status plan retains the attribute slots between Fill and Refresh. The rendered
/// controls and their labels live entirely in the HUD or editor model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeScreensStatusBoxFields {
    pub mAttributes: [i32; 14],
    pub mAttributeCount: i32,
    pub mArmorAttributeCount: i32,
    pub mIsResourceShown: bool,
}

impl Default for EeScreensStatusBoxFields {
    fn default() -> Self {
        Self { mAttributes: [-1; 14], mAttributeCount: 0, mArmorAttributeCount: 0, mIsResourceShown: false }
    }
}

/// `EE_SCREENS_MF_OP_FIELD` (`set` None) or `SET_FIELD` (`set` the value) of the field `id` on the record: the
/// C++'s `member = (decltype(member))value; return (int64_t)member;`. None for a field the record does not hold
/// (the gate's direction, the wall's state, the tooltip shadow, the build's tech: the C++'s).
pub(crate) fn field(r: &mut EeScreensMainFormFields, id: i64, set: Option<i64>) -> Option<i64> {
    macro_rules! long {
        ($m:ident) => {{
            if let Some(v) = set {
                r.$m = v as i32;
            }
            r.$m as i64
        }};
    }
    macro_rules! ulong {
        ($m:ident) => {{
            if let Some(v) = set {
                r.$m = v as u32;
            }
            r.$m as i64
        }};
    }
    macro_rules! flag {
        ($m:ident) => {{
            if let Some(v) = set {
                r.$m = v != 0;
            }
            r.$m as i64
        }};
    }
    Some(match id {
        EE_SCREENS_MF_FIELD_STRINGS_CHANGED => 0, // The hidden diagnostic line is stored in the HUD model.
        EE_SCREENS_MF_FIELD_ELAPSED => ulong!(mElapsed),
        EE_SCREENS_MF_FIELD_REFRESH_GROUP => flag!(mRefreshGroup),
        EE_SCREENS_MF_FIELD_UI_STATE => long!(mUIState),
        EE_SCREENS_MF_FIELD_CURSOR_LOCKED => flag!(mIsCursorLocked),
        EE_SCREENS_MF_FIELD_INFO_BLINKING => flag!(mInfoBlinking),
        EE_SCREENS_MF_FIELD_BUTTON_BLINKING => flag!(mIsButtonBlinking),
        EE_SCREENS_MF_FIELD_ENTITY_GROUP => long!(mEntityGroup),
        EE_SCREENS_MF_FIELD_CURRENT_GROUP => ulong!(mCurrentGroup),
        EE_SCREENS_MF_FIELD_MEDIA_ID => long!(mMediaID),
        EE_SCREENS_MF_FIELD_ENTITY_GROUP_SET => flag!(mEntityGroupSet),
        EE_SCREENS_MF_FIELD_B5F0 => flag!(mB5F0),
        EE_SCREENS_MF_FIELD_HOT_KEY_MODE => ulong!(mHotKeyMode),
        _ => return None,
    })
}

/// The form host's ops on the record: the fields, and the modes' setters (`mMouseModes[a] = b`,
/// `mKeyboardModes[a] = b`); None for the host's others.
pub(crate) fn op(r: &mut EeScreensMainFormFields, op: u32, a: i64, b: i64) -> Option<i64> {
    match op {
        EE_SCREENS_MF_OP_FIELD => field(r, a, None),
        EE_SCREENS_MF_OP_SET_FIELD => field(r, a, Some(b)),
        EE_SCREENS_MF_OP_MOUSE_TEST => {
            r.mMouseModes[a as usize] = b as i32;
            Some(0)
        }
        EE_SCREENS_MF_OP_KEYBOARD_TEST => {
            r.mKeyboardModes[a as usize] = b as i32;
            Some(0)
        }
        _ => None,
    }
}

/// Only the reset flag is shared with simulation, through a weak registration.
#[derive(Debug, Default)]
pub struct EeScreensMainGroupFields {
    /// the mode: 0, 3, 4 (the market's unit type 0x321); 1, 2 tested
    pub mMode: i32,
    /// the shown unit's hit points, id and the previous id
    pub mHitPoints: i32,
    pub mUnitID: u32,
    pub mPreviousID: u32,
    pub mL1C: i32,
    /// the unit class's `mL294`
    pub mL20: i32,
    /// a unit is shown; the group was reset (`Reset`)
    pub mHasUnit: bool,
    pub mReset: std::sync::Arc<ee_sim::world::ui_posts::PanelReset>,
}

/// The main group host's `EE_SCREENS_MGR_OP_FIELD` / `SET_FIELD` on the record (the C++'s
/// `member = (decltype(member))value; return (int64_t)member;`); None for its other ops.
pub(crate) fn group_op(r: &mut EeScreensMainGroupFields, op: u32, a: i64, b: i64) -> Option<i64> {
    use crate::screens::main_group::*;
    let set = match op {
        EE_SCREENS_MGR_OP_FIELD => None,
        EE_SCREENS_MGR_OP_SET_FIELD => Some(b),
        _ => return None,
    };
    macro_rules! put {
        ($m:ident, $t:ty) => {{
            if let Some(v) = set {
                r.$m = v as $t;
            }
            r.$m as i64
        }};
    }
    Some(match a {
        EE_SCREENS_MGR_FIELD_MODE => put!(mMode, i32),
        EE_SCREENS_MGR_FIELD_HIT_POINTS => put!(mHitPoints, i32),
        EE_SCREENS_MGR_FIELD_UNIT_ID => put!(mUnitID, u32),
        EE_SCREENS_MGR_FIELD_PREVIOUS_ID => put!(mPreviousID, u32),
        EE_SCREENS_MGR_FIELD_L1C => put!(mL1C, i32),
        EE_SCREENS_MGR_FIELD_L20 => put!(mL20, i32),
        EE_SCREENS_MGR_FIELD_HAS_UNIT => {
            if let Some(v) = set {
                r.mHasUnit = v != 0;
            }
            r.mHasUnit as i64
        }
        EE_SCREENS_MGR_FIELD_RESET => {
            if let Some(v) = set {
                r.mReset.set(v != 0);
            }
            r.mReset.pending() as i64
        }
        // (the C++ answered 0 for another field)
        _ => 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_keep_the_cpp_conversions() {
        let mut r = EeScreensMainFormFields::default();
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_SET_FIELD, EE_SCREENS_MF_FIELD_UI_STATE, 6), Some(6));
        assert_eq!(r.mUIState, 6);
        // a bool stores != 0 and answers 0 or 1
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_SET_FIELD, EE_SCREENS_MF_FIELD_CURSOR_LOCKED, 5), Some(1));
        assert!(r.mIsCursorLocked);
        // an unsigned long answers zero-extended, a long sign-extended
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_SET_FIELD, EE_SCREENS_MF_FIELD_ELAPSED, -1), Some(u32::MAX as i64));
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_SET_FIELD, EE_SCREENS_MF_FIELD_MEDIA_ID, -1), Some(-1));
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_FIELD, EE_SCREENS_MF_FIELD_MEDIA_ID, 0), Some(-1));
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_FIELD, EE_SCREENS_MF_FIELD_HOT_KEY_MODE, 0), Some(0));
        // the gate's direction and the others stay the C++'s
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_FIELD, EE_SCREENS_MF_FIELD_GATE_DIRECTION, 0), None);
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_FIELD, EE_SCREENS_MF_FIELD_TOOLTIP_SHADOW, 0), None);
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_MOUSE_TEST, 21, 4), Some(0));
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_KEYBOARD_TEST, 0, 2), Some(0));
        assert_eq!((r.mMouseModes[21], r.mKeyboardModes[0]), (4, 2));
        assert_eq!(op(&mut r, EE_SCREENS_MF_OP_POLL, 0, 0), None);
    }

    #[test]
    fn replaced_and_removed_groups_never_resolve_to_a_new_panel() {
        let session = std::sync::Arc::new(ee_sim::world::game_hooks::SharedWorld::default());
        let form = super::super::world_form::register_hud(
            super::super::world_form::FormSpec { form_id: crate::iced_ui::FORM_MAIN_GAME, ..Default::default() },
            crate::sim_world::cell(),
            session.clone(),
        );
        let address = form as usize;
        assert_eq!(main_group_key(address), 0);
        assert_eq!(wall(address).unwrap().snapshot().start.x, -99.0);
        assert_eq!(gate(address).unwrap().snapshot().tile_x, -99);
        let placement = gate(address).unwrap();
        std::thread::spawn(move || {
            gate(address).unwrap().set(|g| g.wall_type = 12);
            with_fields(address, |f| f.mRefreshGroup = true).unwrap();
        })
        .join()
        .unwrap();
        assert_eq!(placement.snapshot().wall_type, 12);
        assert_eq!(with_fields(address, |f| f.mRefreshGroup), Some(true));
        assert_eq!(with_shortcuts(address, |keys| keys.is_none()), Some(true));
        let scope = crate::sim_world::WorldScope::read();
        let mut call = super::super::hud_direct::FormCallHead::new(&scope);
        call.o.mForm = form;
        assert_eq!(call.with_fields(|fields| op(fields, EE_SCREENS_MF_OP_PREVIEW_GATE, 0, 0)), Some(None));
        assert!(call.owner.is_some());
        assert!(call.session.is_some());
        replace_group(address, true);
        let first = main_group_key(address);
        let old_reset = with_group(first, |g| g.fields.mReset.clone()).unwrap();
        old_reset.set(false);
        let status = with_group(first, |g| {
            assert_eq!(g.owner, address);
            g.fields.mMode = 3;
            g.status.clone()
        })
        .unwrap();
        replace_group(address, true);
        assert!(with_registered_fields(address, |_, _, live| std::sync::Arc::ptr_eq(live, &session)).unwrap());
        let second = main_group_key(address);
        assert_ne!(first, second);
        with_group(second, |g| g.fields.mReset.set(false)).unwrap();
        session.ui.reset_panel();
        assert_eq!(with_group(second, |g| g.fields.mReset.pending()), Some(true));
        assert!(!old_reset.pending());
        assert!(with_group(first, |_| ()).is_none());
        assert_eq!(with_group(second, |g| g.fields.mMode), Some(0));
        status.lock().unwrap().mAttributeCount = 4;
        assert_eq!(with_group(second, |g| g.status.lock().unwrap().mAttributeCount), Some(0));
        replace_group(address, false);
        assert!(with_group(second, |_| ()).is_none());
        super::super::world_form::get(form).unwrap().unregister();
        remove_objects(address);
        let mut stale = super::super::hud_direct::FormCallHead::new(&scope);
        stale.o.mForm = form;
        assert!(stale.with_fields(|_| ()).is_none());
        let mut host = super::super::game_cpp::Fake::default();
        let mut io = EeScreensMainFormIo { n: [42, 0], ..Default::default() };
        assert_eq!(
            super::super::main_form_calls::call(&mut host, &mut stale, EE_SCREENS_MF_OP_PREVIEW_GATE, 0, 0, &mut io),
            Some(0)
        );
        assert_eq!(io.n[0], 42);
        assert!(host.calls().is_empty());
        assert!(stale.owner.is_none());
        assert!(stale.session.is_none());
        assert!(std::sync::Arc::ptr_eq(call.session.as_ref().unwrap(), &session));
        assert!(with_fields(address, |_| ()).is_none());
    }

    #[test]
    fn hud_starts_without_registered_actions() {
        let hud = EeScreensMainFormObjects::default();
        assert!(hud.mUnitHack.is_none());
        assert!(hud.mPoll.is_none());
        for action in [&hud.mScroll, &hud.mMouseClick, &hud.mLasso, &hud.mBuild, &hud.mCalamity] {
            assert_eq!(action.handle(), 0);
        }
    }

    #[test]
    fn objects_are_released_without_retaining_a_registry_borrow() {
        let key = 0x1001;
        register_objects(key);
        with_objects(key, |o| {
            remove_objects(key);
            assert!(with_objects(key, |_| ()).is_none());
            assert!(o.mUnitHack.is_none());
        })
        .unwrap();
    }

    #[test]
    fn the_group_fields() {
        use crate::screens::main_group::*;
        let mut r = EeScreensMainGroupFields::default();
        assert_eq!(
            group_op(&mut r, EE_SCREENS_MGR_OP_SET_FIELD, EE_SCREENS_MGR_FIELD_UNIT_ID, -1),
            Some(u32::MAX as i64)
        );
        assert_eq!(group_op(&mut r, EE_SCREENS_MGR_OP_SET_FIELD, EE_SCREENS_MGR_FIELD_HIT_POINTS, -3), Some(-3));
        assert_eq!(group_op(&mut r, EE_SCREENS_MGR_OP_SET_FIELD, EE_SCREENS_MGR_FIELD_RESET, 9), Some(1));
        assert_eq!(group_op(&mut r, EE_SCREENS_MGR_OP_FIELD, EE_SCREENS_MGR_FIELD_HAS_UNIT, 0), Some(0));
        assert_eq!(group_op(&mut r, EE_SCREENS_MGR_OP_FIELD, 99, 0), Some(0));
        assert_eq!(group_op(&mut r, EE_SCREENS_MGR_OP_UI_STATE, 0, 0), None);
        assert!(r.mReset.pending() && r.mHitPoints == -3);
    }
}
