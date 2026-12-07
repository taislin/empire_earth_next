//! `EEUIFMainGame`'s and its main panel group's (`EEUIFMGMainGroup`) plain members as Rust records the C++ classes derive from (the UI thread lane, round 1:
//! `class EEUIFMainGame : public UIForm, public EeScreensMainFormFields`, ee/EEUIFMainGame.h). The members keep
//! their C++ names, types and order (the original's +0x520 `mKeyboardModes` .. +0x5f3 `mIsButtonBlinking`), so the
//! C++ that reads them by name is unchanged. The form's host's field ops (`EE_SCREENS_MF_OP_FIELD`, `SET_FIELD`)
//! and the modes' setters (`MOUSE_TEST`, `KEYBOARD_TEST`) read and write the record here, on the call's form; the
//! record's place in the class is registered by the constructor (`ee_screens_main_form_fields`).

#![allow(non_snake_case)]

use core::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::screens::main_form::*;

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
    pub mClockMode: i32,
    pub mEntityGroupSet: bool,
    /// the error log's strings changed
    pub mStringsChanged: bool,
    pub mIsCursorLocked: bool,
    pub mRefreshGroup: bool,
    pub mB5F0: bool,
    pub mB5F1: bool,
    pub mInfoBlinking: bool,
    pub mIsButtonBlinking: bool,
}

/// `EEUIFMainGame`'s C++ objects (ee/EEUIFMainGame.h; UI lane round 15), as untyped pointers the C++ casts at
/// its uses: the unit information background, the wheel zoom and grab scroll events, the error strings' lock, the
/// unit hack, the 200 ms poll and the mouse actions (scroll, click, lasso, build, calamity); and its wall and gate
/// placements (LLE/UI round 4); the main panel group (game core round 26; the C++ reads it typed).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeScreensMainFormObjects {
    /// the background 0x64 (Open)
    pub mUnitInfoBackground: *mut c_void,
    /// a `UIEvent*` (EE_SCREENS_CAM_WHEEL_ZOOM)
    pub mWheelZoom: *mut c_void,
    /// a `UIEvent*`: the middle button's pressed and unpressed event (EECreateGrabScroll)
    pub mGrabScroll: *mut c_void,
    /// a `TSCriticalSection*` guarding the error strings
    pub mErrorCriticalSection: *mut c_void,
    /// the unit hack (a `Box` the form owns: ui14a_direct.rs)
    pub mUnitHack: *mut crate::screens::unit_hack::UnitHack,
    /// a `TMPoll*` (200 ms)
    pub mPoll: *mut c_void,
    /// the actions: `EEAScroll*`, `EEAMouseClick*`, `EEALasso*`, `EEABuild*`, `EEACalamity*`
    pub mScroll: *mut c_void,
    pub mMouseClick: *mut c_void,
    pub mLasso: *mut c_void,
    pub mBuild: *mut c_void,
    pub mCalamity: *mut c_void,
    /// the wall and gate placements (`EEUIBuildWall`, `EEUIBuildGate`: the records; the constructor sets them,
    /// `ee_screens_wall_new(false)`, `ee_screens_gate_new(false)`)
    pub mBuildWall: crate::screens::mouse_modes::EeScreensBuildWallFields,
    pub mBuildGate: crate::screens::mouse_modes::EeScreensBuildGateFields,
    /// the main panel group (`EEUIFMGMainGroup*`, the C++ class; CreateGroup 0x26522b: the panel groups' first, the
    /// other five Rust's kinds, panel_groups.rs)
    pub mMainGroup: *mut EEUIFMGMainGroup,
}

/// The C++ main panel group (`class EEUIFMGMainGroup`, ee/EEUIFMGMainGroup.h), opaque here.
#[allow(clippy::upper_case_acronyms)]
pub struct EEUIFMGMainGroup {
    _opaque: [u8; 0],
}

/// `EEUIFMGStatusButton`'s plain members (ee/EEUIFMGStatusButton.h), in the class's order (the UI cluster lane,
/// round 1); its C++ objects (the button object, the icon, the dither, the queue text, `mU104`) stay members.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScreensStatusButtonFields {
    /// `TMGetTime()` of the last "cannot" chat line
    pub mLastErrorTime: u32,
    /// the technology (the main group matches the queued items' key)
    pub mTechnology: i32,
    pub mUnitType: u32,
    /// (= 40)
    pub mF134: f32,
    pub mF138: f32,
    pub mUnitID: u32,
    /// the main group's queue counts
    pub mCount: i32,
    /// the `EEButtonObject` index
    pub mButton: u32,
    /// an `EEButtonObject` command (else a tech tree node)
    pub mIsCommand: bool,
    pub mShowCount: bool,
    pub mAvailable: bool,
    pub mDrawIcon: bool,
}

/// `EEUIFMGStatusBox`'s members (ee/EEUIFMGStatusBox.h) as the record the class is (its only base, at offset 0:
/// the box's pointer is the record's): the attributes shown, the main game form's controls it fills (`UIControl*`s),
/// its form, the counts (the UI cluster lane, round 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EeScreensStatusBoxFields {
    /// (= -1) the icon index of each attribute shown
    pub mAttributes: [i32; 14],
    /// the main game form's controls 0x45..0x4d and 0x20..0x28
    pub mIcons: [*mut c_void; 9],
    pub mLabels: [*mut c_void; 9],
    /// the constructor's form
    pub mForm: *mut c_void,
    /// controls 0x1e, 0x1f, 0x2a (the portrait), 0x2b, 0x64, 0x29
    pub mC84: *mut c_void,
    pub mC88: *mut c_void,
    pub mC8C: *mut c_void,
    pub mC90: *mut c_void,
    pub mC94: *mut c_void,
    pub mC98: *mut c_void,
    pub mAttributeCount: i32,
    /// the next free icon
    pub mArmorAttributeCount: i32,
    pub mIsResourceShown: bool,
    /// controls 0x33, 0x32 (the third and fourth bars)
    pub mCA8: *mut c_void,
    pub mCAC: *mut c_void,
}

impl EeScreensStatusBoxFields {
    /// `GetBoxControl(id)`: the control an `EE_SCREENS_BOX_CTL_*` names (NULL past the slots).
    pub(crate) fn control(&self, id: i64) -> *mut c_void {
        use crate::screens::status_box::{EE_SCREENS_BOX_CTL_LABEL, EE_SCREENS_BOX_CTL_LEFT_BAR};
        let others = [self.mC84, self.mC88, self.mC8C, self.mC90, self.mC94, self.mC98, self.mCA8, self.mCAC];
        let slot = |v: &[*mut c_void], i: i64| v.get(i as usize).copied().unwrap_or(core::ptr::null_mut());
        if id < 0 {
            core::ptr::null_mut()
        } else if id < EE_SCREENS_BOX_CTL_LABEL {
            slot(&self.mIcons, id)
        } else if id < EE_SCREENS_BOX_CTL_LEFT_BAR {
            slot(&self.mLabels, id - EE_SCREENS_BOX_CTL_LABEL)
        } else {
            slot(&others, id - EE_SCREENS_BOX_CTL_LEFT_BAR)
        }
    }
}

/// `EEUIFMGStatusBox`'s constructor: no control bound, no attribute shown (-1), the form `form`.
///
/// # Safety
/// `record` is the new box's record.
pub unsafe fn ee_screens_status_box_init(record: *mut EeScreensStatusBoxFields, form: *mut c_void) {
    let null = core::ptr::null_mut();
    // SAFETY: the contract
    unsafe {
        record.write(EeScreensStatusBoxFields {
            mAttributes: [-1; 14],
            mIcons: [null; 9],
            mLabels: [null; 9],
            mForm: form,
            mC84: null,
            mC88: null,
            mC8C: null,
            mC90: null,
            mC94: null,
            mC98: null,
            mAttributeCount: 0,
            mArmorAttributeCount: 0,
            mIsResourceShown: false,
            mCA8: null,
            mCAC: null,
        })
    };
}

/// `EEUIFMGStatusBox::SetControls(index, icon, label)`: the attribute row's icon and label controls.
///
/// # Safety
/// `record` is a live box's record; `index` is below 9.
pub unsafe fn ee_screens_status_box_set_controls(
    record: *mut EeScreensStatusBoxFields,
    index: i64,
    icon: *mut c_void,
    label: *mut c_void,
) {
    // SAFETY: the contract
    unsafe {
        (*record).mIcons[index as usize] = icon;
        (*record).mLabels[index as usize] = label;
    }
}

/// `EEUIFMGStatusBox::GetBoxControl(id)`: the control an `EE_SCREENS_BOX_CTL_*` names.
///
/// # Safety
/// `record` is a live box's record.
pub unsafe fn ee_screens_status_box_control(record: *const EeScreensStatusBoxFields, id: i64) -> *mut c_void {
    // SAFETY: the contract
    unsafe { (*record).control(id) }
}

/// The button record's offset in `EEUIFMGStatusButton` (one class, one offset).
static BUTTON_OFFSET: AtomicUsize = AtomicUsize::new(usize::MAX);

/// `EEUIFMGStatusButton`'s constructor: the button `button` and its record `fields`.
pub fn ee_screens_status_button_fields(button: *mut c_void, fields: *mut EeScreensStatusButtonFields) {
    BUTTON_OFFSET.store(fields as usize - button as usize, Ordering::Relaxed);
}

/// The record of the command button `button` (an `EEUIFMGStatusButton*`); None before a button registered the
/// offset or for NULL.
pub(crate) fn button_record(button: *mut c_void) -> Option<*mut EeScreensStatusButtonFields> {
    let offset = BUTTON_OFFSET.load(Ordering::Relaxed);
    (!button.is_null() && offset != usize::MAX).then(|| (button as usize + offset) as *mut EeScreensStatusButtonFields)
}

/// The record's offset in `EEUIFMainGame` (the C++ registers it; one class, one offset).
static OFFSET: AtomicUsize = AtomicUsize::new(usize::MAX);

/// `EEUIFMainGame`'s constructor: the form `form` and its record `fields` (the record's offset is the class's).
pub fn ee_screens_main_form_fields(form: *mut c_void, fields: *mut EeScreensMainFormFields) {
    OFFSET.store(fields as usize - form as usize, Ordering::Relaxed);
}

/// The record of the form `form` (an `EEUIFMainGame*`); None before the offset is registered or for NULL.
pub(crate) fn record(form: *mut c_void) -> Option<*mut EeScreensMainFormFields> {
    let offset = OFFSET.load(Ordering::Relaxed);
    (!form.is_null() && offset != usize::MAX).then(|| (form as usize + offset) as *mut EeScreensMainFormFields)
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
        EE_SCREENS_MF_FIELD_STRINGS_CHANGED => flag!(mStringsChanged),
        EE_SCREENS_MF_FIELD_ELAPSED => ulong!(mElapsed),
        EE_SCREENS_MF_FIELD_REFRESH_GROUP => flag!(mRefreshGroup),
        EE_SCREENS_MF_FIELD_UI_STATE => long!(mUIState),
        EE_SCREENS_MF_FIELD_CLOCK_MODE => long!(mClockMode),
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

/// `EEUIFMGMainGroup`'s plain members (ee/EEUIFMGMainGroup.h, the original's +0x0c `mMode` .. +0x25 `mReset`), a
/// Rust record the C++ class derives from as `EeScreensMainFormFields` is the form's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    pub mReset: bool,
}

/// The record's offset in `EEUIFMGMainGroup`.
static GROUP_OFFSET: AtomicUsize = AtomicUsize::new(usize::MAX);

/// `EEUIFMGMainGroup`'s constructor: the group `group` and its record `fields`.
pub fn ee_screens_main_group_fields(group: *mut c_void, fields: *mut EeScreensMainGroupFields) {
    GROUP_OFFSET.store(fields as usize - group as usize, Ordering::Relaxed);
}

/// The record of the group `group` (an `EEUIFMGMainGroup*`).
pub(crate) fn group_record(group: *mut c_void) -> Option<*mut EeScreensMainGroupFields> {
    let offset = GROUP_OFFSET.load(Ordering::Relaxed);
    (!group.is_null() && offset != usize::MAX).then(|| (group as usize + offset) as *mut EeScreensMainGroupFields)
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
                r.mReset = v != 0;
            }
            r.mReset as i64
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
    fn the_record_follows_the_registered_offset() {
        assert!(record(core::ptr::null_mut()).is_none());
        ee_screens_main_form_fields(0x2000 as *mut c_void, 0x2040 as *mut EeScreensMainFormFields);
        assert_eq!(record(0x1000 as *mut c_void), Some(0x1040 as *mut EeScreensMainFormFields));
        assert!(group_record(core::ptr::null_mut()).is_none());
        ee_screens_main_group_fields(0x3000 as *mut c_void, 0x3008 as *mut EeScreensMainGroupFields);
        assert_eq!(group_record(0x10 as *mut c_void), Some(0x18 as *mut EeScreensMainGroupFields));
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
        assert!(r.mReset && r.mHitPoints == -3);
    }
}

#[cfg(test)]
mod set_controls_tests {
    use super::*;

    #[test]
    fn a_row_takes_its_icon_and_label() {
        let mut record = core::mem::MaybeUninit::<EeScreensStatusBoxFields>::uninit();
        // SAFETY: a local record, written whole by the init
        unsafe {
            ee_screens_status_box_init(record.as_mut_ptr(), core::ptr::null_mut());
            ee_screens_status_box_set_controls(record.as_mut_ptr(), 3, 0x10 as *mut c_void, 0x20 as *mut c_void);
            let r = record.assume_init();
            assert_eq!((r.mIcons[3] as usize, r.mLabels[3] as usize, r.mIcons[2] as usize), (0x10, 0x20, 0));
            assert_eq!(r.mAttributes[0], -1);
        }
    }
}
