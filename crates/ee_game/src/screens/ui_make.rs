//! Rust-allocated game UI backgrounds and controls (UI round 16): replaces C++ `new` shims for
//! `EEUIBGenericBackground`, `EEUIBMapBackground`, `EEUICPing`, `EEUICPortrait`,
//! `EEUICCommandUnits`, `EEUIFMGAttribute`, and `EEUIFMGStatusBar` with direct `Box::into_raw`
//! allocations, allowing all 11 corresponding C++ headers to be deleted.

#![cfg(not(test))]
#![allow(clippy::unnecessary_cast)]

use core::ffi::{c_char, c_void};
use core::mem::offset_of;
use core::ptr::{self, addr_of_mut};

use ee_base::ustring::{
    ee_uwstring_assign, ee_uwstring_delete, ee_uwstring_new, ee_uwstring_new_copy, ee_uwstring_new_text,
    EeUWideStringObj,
};
use ee_render::ge::cppobj::{counted, CppUString, CppUWideString};
use ee_render::ge::smallobj::{ee_ge_font_value, EeGeFontValue};
use ee_ui::bgobj::{
    ee_ui_bg_call, ee_ui_bg_init, ee_ui_bg_texture, EeUiBackgroundFields, EeUiBgCall, EeUiBgKind,
    EeUiTextureDescription,
};
use ee_ui::bgtableobj::EeUiBgTableFields;
use ee_ui::buttonobj::{ee_ui_button_call, ee_ui_button_new, EeUiButton, EeUiButtonCall};
use ee_ui::checkobj::ee_ui_button_box_rect;
use ee_ui::comboobj::EeUiCombo;
use ee_ui::controlobj::EeUiControlKind;
use ee_ui::direct::{self, Cpp};
use ee_ui::editobj::{ee_ui_edit_flags, ee_ui_edit_new, EeUiEdit};
use ee_ui::formobj::{
    ee_ui_form_free, ee_ui_form_kind, ee_ui_form_new, ee_ui_form_new_db, ee_ui_form_set_kind, ee_ui_form_virtual,
    EeUiFormCall, EeUiFormKind, EeUiFormSlot, FormRef,
};
use ee_ui::ids::UIControlType;
use ee_ui::layout::Layout;
use ee_ui::listobj::{EeUiLineOps, EeUiListKind};
use ee_ui::lle_control::{free_box, RustControlHead};
use ee_ui::lle_make::{
    ee_ui_make_list_box_raw, init_head, init_lbstring_in_place, make_tristate, manager_bitmap, CppWideVec, RustLBString,
};
use ee_ui::managerobj::{ee_ui_manager_new, EeUiManagerCall, ManagerRef};
use ee_ui::rect::UiRect;
use ee_ui::sliderobj::{ee_ui_slider_new, EeUiSlider};
use ee_ui::tableobj::{ee_ui_controls_table_data, EeUiTableKind, EeUiTableMake};

/// cbindgen:ignore
#[allow(improper_ctypes)]
mod ui_sys {

    // the toolkit's game-side hosts and makers (ee_ui lle_*.rs)
    pub(crate) use ee_ui::lle_bg_edit::ee_ui_background_host;
    pub(crate) use ee_ui::lle_bg_edit::ee_ui_edit_host;
    pub(crate) use ee_ui::lle_combo::ee_ui_combo_construct;
    pub(crate) use ee_ui::lle_control::ee_ui_control_construct;
    pub(crate) use ee_ui::lle_form::ee_ui_form_host;
    pub(crate) use ee_ui::lle_hosts::{ee_ui_button_host, ee_ui_slider_host};
    pub(crate) use ee_ui::lle_manager::ee_ui_manager_destroy;
    pub(crate) use ee_ui::lle_manager::ee_ui_manager_host;
    pub(crate) use ee_ui::lle_manager::ee_ui_manager_start;
}
use ui_sys::{
    ee_ui_background_host, ee_ui_button_host, ee_ui_combo_construct, ee_ui_control_construct, ee_ui_edit_host,
    ee_ui_form_host, ee_ui_manager_destroy, ee_ui_manager_host, ee_ui_manager_start, ee_ui_slider_host,
};

use crate::screens::backgrounds_calls::ffi::ee_screens_gb_construct;
use crate::screens::command_units::{EeScreensCommandUnitsFields, EE_SCREENS_CU_DO_INIT};
use crate::screens::command_units_calls::ffi::ee_screens_cu_construct;
use crate::screens::editor_shells::{
    BUTTON as SH_BUTTON, CHECK as SH_CHECK, COMBO as SH_COMBO, CONTROL as SH_CONTROL, EDIT as SH_EDIT,
    EE_SCREENS_SHELL_COMBO, EE_SCREENS_SHELL_TRISTATE, LIST as SH_LIST, RADIO as SH_RADIO, SLIDER as SH_SLIDER,
};
use crate::screens::editor_whole::EE_SCREENS_SEW_ROTATE;
use crate::screens::game_cpp::EeScreensShimText;
use crate::screens::hud_bodies_ffi::ee_screens_upb_construct;
use crate::screens::hud_ctl::{
    ee_screens_rc_control_kind, ee_screens_upk_control_kind, EE_SCREENS_RC_COMMAND_UNITS, EE_SCREENS_RC_MINI_MAP,
    EE_SCREENS_RC_NONE, EE_SCREENS_RC_PING, EE_SCREENS_RC_PORTRAIT, EE_SCREENS_RC_SELECT_UNITS,
    EE_SCREENS_RC_TRIGGER_SELECT_UNITS,
};
use crate::screens::hud_ctl_ffi::{ee_screens_command_units, ee_screens_ping_init, ee_screens_su_construct};
use crate::screens::hud_fields::{
    EeScreensAttributeFields, EeScreensBackgroundFields, EeScreensCommandUnitsObjects, EeScreensMiniMapFields,
    EeScreensPortraitFields, EeScreensSelectUnitsObjects, EeScreensShellSlots, EeScreensStatusBarFields,
    EeScreensStatusButtonObjects, EeScreensUpgradeFields,
};
use crate::screens::hud_more_ffi::ee_screens_att_construct;
use crate::screens::main_form_fields::{ee_screens_status_button_fields, EeScreensStatusButtonFields};
use crate::screens::mini_map_calls::ffi::ee_screens_mm_construct;
use crate::screens::ping::EeScreensPingFields;
use crate::screens::portrait_ffi::ee_screens_portrait_init;
use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};
use crate::screens::select_units::EeScreensSelectUnitsFields;
use crate::screens::shells::{EeScreensShell, EE_SCREENS_SK_ERROR_LOG};
use crate::screens::shells_chat::EE_SCREENS_SK_CHAT_LINE;
use crate::screens::shells_ffi::ee_screens_shell_make;
use crate::screens::shells_files::EE_SCREENS_SK_FILE_COMBO;
use crate::screens::shells_icon_bar::EE_SCREENS_SK_ICON_BAR;
use crate::screens::shells_saved::EE_SCREENS_SK_SAVED_GROUP;
use crate::screens::status_bar_calls::ffi::ee_screens_sba_construct;
use crate::screens::status_button_calls::ffi::ee_screens_sbt_construct;
use crate::screens::str_direct;
use crate::screens::uit_direct::Rec;
use crate::screens::upgrade::{EE_SCREENS_UPK_ATTRIBUTE, EE_SCREENS_UPK_STATUS_BAR};

// ---- Layouts ----

/// `EEUIBGenericBackground`: `UIBitmapBackground` (`EeUiBackgroundFields`) + `EeScreensBackgroundFields`.
#[repr(C)]
pub(crate) struct RustGenericBackground {
    pub base: EeUiBackgroundFields,
    pub fields: EeScreensBackgroundFields,
}

/// `UIBackgroundTable`: `EeUiBgTableFields` + `UString mTextureFile` (verified by `static_assert` in `User Interface.cpp`).
#[repr(C)]
struct RustBgTable {
    fields: EeUiBgTableFields,
    texture_file: CppUString,
}

/// `EEUICPing`: `EEUIRustControl` (`RustControlHead`) + `EeScreensPingFields`.
#[repr(C)]
pub(crate) struct RustPing {
    pub head: RustControlHead,
    pub fields: EeScreensPingFields,
}

/// `EEUICPortrait`: `EEUIRustControl` (`RustControlHead`) + `EeScreensPortraitFields`.
#[repr(C)]
pub(crate) struct RustPortrait {
    pub head: RustControlHead,
    pub fields: EeScreensPortraitFields,
}

/// `EEUICCommandUnits`: `EEUIRustControl` (`RustControlHead`) + `EeScreensCommandUnitsFields` + `EeScreensCommandUnitsObjects`.
#[repr(C)]
pub(crate) struct RustCommandUnits {
    pub head: RustControlHead,
    pub fields: EeScreensCommandUnitsFields,
    pub objects: EeScreensCommandUnitsObjects,
}

/// `EEUIBUpgrade` head: `UIButton` (`RustControlHead` + `EeUiButton*`) + `EeScreensUpgradeFields`.
#[repr(C)]
pub(crate) struct RustUpgradeHead {
    pub head: RustControlHead,
    pub rust: Option<ee_ui::buttonobj::ButtonRef>,
    pub upgrade: EeScreensUpgradeFields,
}

/// `EEUIFMGAttribute`: `EEUIBUpgrade` + `EeScreensAttributeFields`.
#[repr(C)]
pub(crate) struct RustAttribute {
    pub base: RustUpgradeHead,
    pub attribute: EeScreensAttributeFields,
}

/// `EEUIFMGStatusBar`: `EEUIBUpgrade` + `EeScreensStatusBarFields`.
#[repr(C)]
pub(crate) struct RustStatusBar {
    pub base: RustUpgradeHead,
    pub status_bar: EeScreensStatusBarFields,
}

/// `EEUIShell` base subobject (`mState`, `mOver`).
#[repr(C)]
pub(crate) struct RustShellData {
    pub state: *mut EeScreensShell,
    pub over: u64,
}

/// `EEUIShellSlider` (and other shell controls holding a typed `Arc<T>`).
#[repr(C)]
pub(crate) struct RustShellObj<T> {
    pub head: RustControlHead,
    pub rust: Option<std::sync::Arc<T>>,
    pub shell: RustShellData,
}

/// `EEUIShellList`: `UILBString` + `EEUIShell`.
#[repr(C)]
pub(crate) struct RustShellList {
    pub base: RustLBString,
    pub shell: RustShellData,
}

/// `EEUIShellControl`: `EEUIRustControl` + `EEUIShell` + `EeScreensShellSlots`.
#[repr(C)]
pub(crate) struct RustShellControl {
    pub head: RustControlHead,
    pub shell: RustShellData,
    pub slots: EeScreensShellSlots,
}

/// `EEUIMiniMap`: `EEUIRustControl` + `EeScreensMiniMapFields`.
#[repr(C)]
pub(crate) struct RustMiniMap {
    pub head: RustControlHead,
    pub fields: EeScreensMiniMapFields,
}

/// `EEUICSelectUnits`: `EEUIRustControl` + `EeScreensSelectUnitsFields` + `EeScreensSelectUnitsObjects`.
#[repr(C)]
pub(crate) struct RustSelectUnits {
    pub head: RustControlHead,
    pub fields: EeScreensSelectUnitsFields,
    pub objects: EeScreensSelectUnitsObjects,
}

/// `EEUIFMGStatusButton`: `UIButton` + `EeScreensStatusButtonFields` + `EeScreensStatusButtonObjects`.
#[repr(C)]
pub(crate) struct RustStatusButton {
    pub head: RustControlHead,
    pub rust: Option<ee_ui::buttonobj::ButtonRef>,
    pub fields: EeScreensStatusButtonFields,
    pub objects: EeScreensStatusButtonObjects,
}

/// Plain `UIForm`: `mRust: Option<FormRef>`.
#[repr(C)]
pub(crate) struct RustPlainForm {
    pub rust: Option<FormRef>,
}

/// `EEUIShellForm`: `UIForm` + `EEUIShell`.
#[repr(C)]
pub(crate) struct RustShellForm {
    pub rust: Option<FormRef>,
    pub shell: RustShellData,
}

/// `EEUIFMainGame`: `UIForm` + `EeScreensMainFormFields` + `EeScreensMainFormObjects` + `UWideString mStrings[0x24]`.
#[repr(C)]
pub(crate) struct RustMainGameForm {
    pub rust: Option<FormRef>,
    pub fields: crate::screens::main_form_fields::EeScreensMainFormFields,
    pub objects: crate::screens::main_form_fields::EeScreensMainFormObjects,
    pub strings: [EeUWideStringObj; 0x24],
}

/// `EEUIFScenarioEditor`: `UIForm` + `EECivilization mC1A0` + `EeScreensSeForm* mRust`.
#[repr(C)]
pub(crate) struct RustScenarioEditorForm {
    pub rust: Option<FormRef>,
    pub civ: ee_sim::units::player_civ::EeGameCivFields,
    pub se_rust: *mut crate::screens::editor_form_ffi::EeScreensSeForm,
}

/// `UIManager` / `EEUIManager`: `EeScreensUiManagerFields` + `mRust: Option<ManagerRef>`.
#[repr(C)]
pub(crate) struct RustUiManager {
    pub fields: crate::screens::ui_objects::EeScreensUiManagerFields,
    pub rust: Option<ManagerRef>,
}

/// `EEAction` followed by `EeScreensGaFields` (`EEARust` in `ee/EEARust.h`).
#[repr(C)]
struct RustEeAction {
    ref_count: crate::preload_media::EeRefCounter,
    is_undoable: bool,
    class: u8,
}

#[repr(C)]
struct RustEeActionHead {
    action: RustEeAction,
    fields: crate::screens::game_actions::EeScreensGaFields,
}

/// Record offsets for game UI and sim types (replaced `ee_screenscpp_rec_offset`).
pub(crate) fn rec_offset(kind: Rec) -> isize {
    match kind {
        Rec::Background => offset_of!(RustGenericBackground, fields) as isize,
        Rec::Portrait => offset_of!(RustPortrait, fields) as isize,
        Rec::MiniMap => offset_of!(RustMiniMap, fields) as isize,
        Rec::Upgrade => offset_of!(RustUpgradeHead, upgrade) as isize,
        Rec::Attribute => offset_of!(RustAttribute, attribute) as isize,
        Rec::StatusBar => offset_of!(RustStatusBar, status_bar) as isize,
        Rec::StatusButton => offset_of!(RustStatusButton, fields) as isize,
        Rec::StatusButtonObjects => offset_of!(RustStatusButton, objects) as isize,
        Rec::UiManager => offset_of!(RustUiManager, fields) as isize,
        Rec::MainForm => offset_of!(RustMainGameForm, fields) as isize,
        Rec::MainFormObjects => offset_of!(RustMainGameForm, objects) as isize,
        Rec::MainFormStrings => offset_of!(RustMainGameForm, strings) as isize,
        Rec::Action => offset_of!(RustEeActionHead, fields) as isize,
        Rec::CommandUnits => offset_of!(RustCommandUnits, objects) as isize,
        Rec::UserInterface | Rec::ButtonObject | Rec::DialogMessage | Rec::SelectedGroup | Rec::Ghost => 0,
        Rec::ShellSlots => offset_of!(RustShellControl, slots) as isize,
        Rec::SelectUnits => offset_of!(RustSelectUnits, objects) as isize,
        Rec::ClassName => ee_sim::world::UnitClass::NAME_REC_OFFSET as isize,
        Rec::UpgradeName => ee_sim::world::UnitClassUpgrade::NAME_REC_OFFSET as isize,
    }
}

/// `EEUIShell::Of(UIControl*)`: returns the `EEUIShell*` subobject of a shell control, or NULL.
///
/// # Safety
/// `ctl` is NULL or a live `UIControl*`.
pub unsafe fn ee_screens_shell_of_control(ctl: *mut c_void) -> *mut c_void {
    if ctl.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `ctl` begins with `RustControlHead`
    let kind = unsafe { (*(ctl as *const RustControlHead)).fields.mControlKind };
    let off = match kind {
        EeUiControlKind::ShellButton
        | EeUiControlKind::ShellRadio
        | EeUiControlKind::ShellCheck
        | EeUiControlKind::ShellCombo
        | EeUiControlKind::ShellEdit
        | EeUiControlKind::ShellSlider => offset_of!(RustShellObj<EeUiSlider>, shell),
        EeUiControlKind::ShellList => offset_of!(RustShellList, shell),
        EeUiControlKind::ShellControl => offset_of!(RustShellControl, shell),
        _ => return ptr::null_mut(),
    };
    (ctl as usize + off) as *mut c_void
}

// ---- Helpers ----

fn rect_floats(r: UiRect) -> [f32; 4] {
    [r.bottom, r.left, r.right, r.top]
}

#[allow(clippy::too_many_arguments)]
unsafe fn init_rust_control<T>(
    ctl: *mut c_void,
    head: &mut RustControlHead,
    id: u32,
    rect: UiRect,
    form: *mut c_void,
    index: u32,
    border: u32,
    rc_kind: u32,
    kind_record: *mut c_void,
) {
    let rf = rect_floats(rect);
    // SAFETY: `head` is at the start of `ctl`
    unsafe {
        head.entity_type = 1;
        ee_ui_control_construct(
            &mut *addr_of_mut!(head.fields),
            ctl,
            UIControlType::kControlTypeCustom as u32,
            id,
            rf.as_ptr(),
            form,
            index,
            border,
            0,
        );
        head.fields.mRustFree = Some(free_box::<T>);
        head.fields.mControlKind = ee_screens_rc_control_kind(rc_kind);
        head.fields.mKindRecord = kind_record;
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn init_upgrade_in_place<T>(
    base: *mut RustUpgradeHead,
    id: u32,
    x: f32,
    y: f32,
    width: u32,
    height: u32,
    form: *mut c_void,
    index: u32,
    scenario_editor: bool,
    border: u32,
    upk_kind: u32,
) {
    let rect = UiRect::new(x, y, x + (width as f32 - 1.0), y + (height as f32 - 1.0));
    let rf = rect_floats(rect);
    let ctl = base as *mut c_void;
    // SAFETY: `base` is freshly allocated
    unsafe {
        (*base).head.entity_type = 1;
        ee_ui_control_construct(
            &mut *addr_of_mut!((*base).head.fields),
            ctl,
            UIControlType::kControlTypeButton as u32,
            id,
            rf.as_ptr(),
            form,
            index,
            border,
            1,
        );
        (*base).head.fields.mRustFree = Some(free_box::<T>);
        ptr::write(
            addr_of_mut!((*base).rust),
            Some(ee_ui_button_new(ctl, Some(ee_ui_button_host), ptr::null_mut(), ptr::null_mut(), ptr::null_mut())),
        );
        (*base).upgrade = EeScreensUpgradeFields {
            mAttribute: 0,
            mCostLabel: ptr::null_mut(),
            mLastMessageTime: 0,
            mLevel: 0,
            mNumQueued: 0,
            mScenarioEditor: scenario_editor,
            mDisabled: false,
        };
        (*base).head.fields.mControlKind = ee_screens_upk_control_kind(upk_kind);
        ee_screens_upb_construct(ctl as usize);
    }
}

fn table_data(table: usize) -> ee_ui::tableobj::EeUiControlsTableData {
    let rust = direct::table(table as Cpp).expect("live UIControlsTable");
    ee_ui_controls_table_data(&rust)
}

fn scratch_plain<T>(slot: S) -> *mut T {
    // SAFETY: plain POD scratch slot
    unsafe { ee_screens_scratch(slot, core::mem::size_of::<T>(), core::mem::align_of::<T>(), None) as *mut T }
}

fn scratch_um_rect() -> UiRect {
    // SAFETY: `kScratchUMRect` holds a `UiRect` (`GERectangle`)
    unsafe { *scratch_plain::<UiRect>(S::kScratchUMRect) }
}

// ---- Backgrounds ----

/// `new EEUIBMapBackground(id, file, *description, GERectangle(), UILayoutUtility(), form, priority, 0, 0, true)`.
pub(crate) fn map_background_new(
    id: u32,
    file: EeScreensShimText,
    description: usize,
    form: usize,
    priority: u32,
) -> usize {
    let name = str_direct::shim_c_text(file);
    let layout = Layout::default();
    let zero_rect = [0.0f32; 4];
    // SAFETY: zeroed storage initialized immediately below
    let bg = Box::into_raw(Box::new(unsafe { core::mem::zeroed::<EeUiBackgroundFields>() }));
    // SAFETY: `bg` is freshly allocated; `description` is a live `EeUiTextureDescription`
    unsafe {
        ee_ui_bg_init(
            bg,
            bg.cast(),
            Some(ee_ui_background_host),
            id as u32,
            &layout,
            form as *mut c_void,
            priority as u32,
            true,
            bg.cast(),
        );
        ee_ui_bg_texture(bg, zero_rect.as_ptr(), description as *const EeUiTextureDescription, name.as_ptr().cast());
        ee_ui_bg_call(bg, EeUiBgCall::BFullInit, 0, 0, ptr::null_mut());
        (*bg).mKind = EeUiBgKind::Map;
    }
    bg as usize
}

#[allow(clippy::too_many_arguments)]
unsafe fn make_generic_background(
    id: u32,
    file_cstr: *const c_char,
    desc: &EeUiTextureDescription,
    layout: &Layout,
    form: *mut c_void,
    priority: u32,
    color: [f32; 3],
    visible: bool,
    opacity: f32,
    scale_x: f32,
    scale_y: f32,
    flags: u32,
) -> usize {
    let zero_rect = [0.0f32; 4];
    // SAFETY: zeroed storage initialized immediately below
    let bg = Box::into_raw(Box::new(unsafe { core::mem::zeroed::<RustGenericBackground>() }));
    // SAFETY: `bg` is freshly allocated
    unsafe {
        let base = addr_of_mut!((*bg).base);
        ee_ui_bg_init(base, base.cast(), Some(ee_ui_background_host), id, layout, form, priority, visible, bg.cast());
        (*base).mRustFree = Some(free_box::<RustGenericBackground>);
        ee_ui_bg_texture(base, zero_rect.as_ptr(), desc, file_cstr);
        ee_ui_bg_call(base, EeUiBgCall::BitmapInit, 0, 0, ptr::null_mut());
        (*base).mKind = EeUiBgKind::Bitmap;
        ee_screens_gb_construct(bg as usize, opacity, flags, color.as_ptr() as usize, scale_x, scale_y);
        (*base).mKind = EeUiBgKind::Generic;
    }
    bg as usize
}

/// `new EEUIBGenericBackground(...)` from `UIManager::CreateUserDefinedBackground`.
pub(crate) fn um_new_generic_background(manager: usize, table: usize, form: usize, flags: u32) -> usize {
    // SAFETY: `table` is a live `RustBgTable` (`UIBackgroundTable`), `manager` is a live `UIManager`
    unsafe {
        let t = &*(table as *const RustBgTable);
        let depth = direct::manager_call(manager as Cpp, EeUiManagerCall::TextureBitDepth, 0, 0, 0) as u32;
        let desc = EeUiTextureDescription {
            mSurfaceVolatility: 1,
            mFrameFormat: 0,
            mPixelDepth: depth,
            mNumMipLevelsToDrop: 0,
            mIs3DRenderable: false,
            mIsTransparencyEnabled: false,
            mHasAlpha: t.fields.mHasAlpha,
            mCreateMIPMaps: true,
            mUseTexturePack: false,
        };
        let file = ee_base::ustring::ee_ustring_text(t.texture_file.rec);
        make_generic_background(
            t.fields.mBackgroundID,
            file,
            &desc,
            &t.fields.mLayout,
            form as *mut c_void,
            t.fields.mDrawPriority,
            [t.fields.mColor.red, t.fields.mColor.green, t.fields.mColor.blue],
            t.fields.mVisible,
            t.fields.mOpacity,
            1.0,
            1.0,
            flags,
        )
    }
}

/// `new EEUIBGenericBackground(...)` from `EEUIFError` dialog.
pub(crate) fn dlg_new_background(dialog: usize) -> usize {
    // SAFETY: `dialog` is a live `UIForm`, scratch layout and floats are live
    unsafe {
        let mgr = direct::form_call(dialog as Cpp, EeUiFormCall::Manager, 0, 0) as Cpp;
        let depth = direct::manager_call(mgr, EeUiManagerCall::TextureBitDepth, 0, 0, 0) as u32;
        let desc = EeUiTextureDescription {
            mSurfaceVolatility: 1,
            mFrameFormat: 0,
            mPixelDepth: depth,
            mNumMipLevelsToDrop: 0,
            mIs3DRenderable: false,
            mIsTransparencyEnabled: false,
            mHasAlpha: true,
            mCreateMIPMaps: true,
            mUseTexturePack: false,
        };
        let layout = &*scratch_plain::<Layout>(S::kScratchDialogLayout);
        let floats = &*scratch_plain::<[f32; 9]>(S::kScratchDialogFloats);
        let color = [floats[4], floats[5], floats[6]];
        make_generic_background(
            0,
            c"textures\\EEGenericBack_Gold".as_ptr(),
            &desc,
            layout,
            dialog as *mut c_void,
            0,
            color,
            true,
            1.0,
            1.0,
            1.0,
            3,
        )
    }
}

// ---- Controls ----

/// `new EEUICPing(table.id, kScratchUMRect.GetTopLeft(), form, table.index)`.
pub(crate) fn ct_new_ping(table: usize, form: usize) -> usize {
    // SAFETY: live `UIControlsTable` and `kScratchUMRect`
    unsafe {
        let d = table_data(table);
        let tl = scratch_um_rect().top_left();
        let rect = UiRect::new(tl.x, tl.y, tl.x + 59.0, tl.y + 9.0);
        let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustPing>()));
        init_rust_control::<RustPing>(
            ctl.cast(),
            &mut *addr_of_mut!((*ctl).head),
            d.fields.id as u32,
            rect,
            form as *mut c_void,
            d.fields.form_index as u32,
            0,
            EE_SCREENS_RC_PING,
            addr_of_mut!((*ctl).fields).cast(),
        );
        ee_screens_ping_init(&mut *addr_of_mut!((*ctl).fields), ctl.cast(), tl.x, tl.y);
        ctl as usize
    }
}

/// `new EEUICPortrait(form, rect, id, index, show_level)`.
pub(crate) fn make_portrait(form: usize, rect: UiRect, id: u32, index: u32, show_level: bool) -> usize {
    // SAFETY: zeroed storage initialized immediately below
    unsafe {
        let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustPortrait>()));
        init_rust_control::<RustPortrait>(
            ctl.cast(),
            &mut *addr_of_mut!((*ctl).head),
            id as u32,
            rect,
            form as *mut c_void,
            index as u32,
            0,
            EE_SCREENS_RC_PORTRAIT,
            ptr::null_mut(),
        );
        ee_screens_portrait_init(ctl.cast(), rect.left, rect.top, rect.right, rect.bottom, show_level);
        ctl as usize
    }
}

/// `new EEUICPortrait(form, kScratchUMRect, table.id, table.index, false)`.
pub(crate) fn ct_new_portrait(table: usize, form: usize) -> usize {
    // SAFETY: live `UIControlsTable`
    let d = table_data(table);
    make_portrait(form, scratch_um_rect(), d.fields.id as u32, d.fields.form_index as u32, false)
}

/// `new EEUICCommandUnits(form, id, index, listener, editor)`.
pub(crate) fn make_command_units(form: usize, id: u32, index: u32, listener: usize, editor: bool) -> usize {
    // SAFETY: zeroed storage initialized immediately below
    unsafe {
        let vp = crate::screens::obj_direct::view_rect();
        let rect = UiRect::new(vp.left, vp.top, vp.left + 1.0, vp.top + 1.0);
        let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustCommandUnits>()));
        init_rust_control::<RustCommandUnits>(
            ctl.cast(),
            &mut *addr_of_mut!((*ctl).head),
            id as u32,
            rect,
            form as *mut c_void,
            index as u32,
            0,
            EE_SCREENS_RC_COMMAND_UNITS,
            addr_of_mut!((*ctl).fields).cast(),
        );
        ee_screens_command_units(addr_of_mut!((*ctl).fields), ctl.cast(), EE_SCREENS_CU_DO_INIT, 0.0, 0.0);
        (*ctl).head.fields.mDisplayMode = 0; // kDisplayModeHidden
        ee_screens_cu_construct(ctl as usize, listener);
        if editor {
            use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
            let zero = [0i32; 4];
            (*ctl).fields.mEditor = true;
            (*ctl).objects.mRotateAction = ee_screenscpp_sea_new(EE_SCREENS_SEW_ROTATE, ptr::null_mut(), zero.as_ptr());
        }
        ctl as usize
    }
}

/// `new EEUICCommandUnits(form, table.id, table.index, manager->GetMainGameForm()->mMouseClick, false)`.
pub(crate) fn ct_new_command_units(manager: usize, table: usize, form: usize) -> usize {
    // SAFETY: live `UIManager` and `UIControlsTable`
    unsafe {
        let d = table_data(table);
        let main_form = (*crate::screens::uit_direct::rec::<crate::screens::ui_objects::EeScreensUiManagerFields>(
            manager,
            Rec::UiManager,
        ))
        .mMainGameForm as usize;
        let mouse_click =
            (*crate::screens::uit_direct::rec::<crate::screens::main_form_fields::EeScreensMainFormObjects>(
                main_form,
                Rec::MainFormObjects,
            ))
            .mMouseClick as usize;
        make_command_units(form, d.fields.id as u32, d.fields.form_index as u32, mouse_click, false)
    }
}

/// `new EEUIMiniMap(rect, form, index, id, border)`.
pub(crate) fn make_mini_map(rect: UiRect, form: usize, index: u32, id: u32, border: u32) -> usize {
    // SAFETY: `Box::into_raw` allocates a zeroed `RustMiniMap`; `mRustFree` pairs with `free_box::<RustMiniMap>`
    unsafe {
        let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustMiniMap>()));
        init_rust_control::<RustMiniMap>(
            ctl as *mut c_void,
            &mut *addr_of_mut!((*ctl).head),
            id as u32,
            rect,
            form as *mut c_void,
            index as u32,
            border as u32,
            EE_SCREENS_RC_MINI_MAP,
            ptr::null_mut(),
        );
        ee_screens_mm_construct(ctl as usize, &rect as *const UiRect as usize, border);
        ctl as usize
    }
}

/// `new EEUIMiniMap(kScratchUMRect, form, table.index, table.id, 0)`.
pub(crate) fn ct_new_mini_map(table: usize, form: usize) -> usize {
    // SAFETY: live `UIControlsTable`
    let d = table_data(table);
    make_mini_map(scratch_um_rect(), form, d.fields.form_index as u32, d.fields.id as u32, 0)
}

/// `new EEUICSelectUnits(form, id, index, click, lasso, trigger)`.
pub(crate) fn make_select_units(form: usize, id: u32, index: u32, click: usize, lasso: usize, trigger: bool) -> usize {
    let view = crate::screens::obj_direct::view_rect();
    let rect = UiRect::new(view.left, view.top, view.left + 1.0, view.top + 1.0);
    let rc_kind = if trigger { EE_SCREENS_RC_TRIGGER_SELECT_UNITS } else { EE_SCREENS_RC_SELECT_UNITS };
    // SAFETY: `Box::into_raw` allocates a zeroed `RustSelectUnits`; `mRustFree` pairs with `free_box::<RustSelectUnits>`
    unsafe {
        let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustSelectUnits>()));
        (*ctl).objects = EeScreensSelectUnitsObjects { mClick: click as *mut c_void, mLasso: lasso as *mut c_void };
        init_rust_control::<RustSelectUnits>(
            ctl as *mut c_void,
            &mut *addr_of_mut!((*ctl).head),
            id as u32,
            rect,
            form as *mut c_void,
            index as u32,
            0,
            rc_kind,
            addr_of_mut!((*ctl).fields) as *mut c_void,
        );
        ee_screens_su_construct(ctl as *mut c_void);
        if trigger {
            (*ctl).fields.mTrigger = true;
            (*ctl).fields.mRightButton = false;
        }
        ctl as usize
    }
}

/// `new EEUICSelectUnits(form, table.id, table.index, main_form->mMouseClick, main_form->mLasso, false)`.
pub(crate) fn ct_new_select_units(manager: usize, table: usize, form: usize) -> usize {
    // SAFETY: live `UIManager` and `UIControlsTable`
    unsafe {
        let d = table_data(table);
        let main_form = (*crate::screens::uit_direct::rec::<crate::screens::ui_objects::EeScreensUiManagerFields>(
            manager,
            Rec::UiManager,
        ))
        .mMainGameForm as usize;
        let objs = &*crate::screens::uit_direct::rec::<crate::screens::main_form_fields::EeScreensMainFormObjects>(
            main_form,
            Rec::MainFormObjects,
        );
        make_select_units(
            form,
            d.fields.id as u32,
            d.fields.form_index as u32,
            objs.mMouseClick as usize,
            objs.mLasso as usize,
            false,
        )
    }
}

/// `new EEUIFMGStatusButton(manager, kScratchUMRect, table)`.
pub(crate) fn ct_new_status_button(manager: usize, table: usize) -> usize {
    let rect = scratch_um_rect();
    let rf = rect_floats(rect);
    // SAFETY: live `UIManager` and `UIControlsTable`; `mRustFree` pairs with `free_box::<RustStatusButton>`
    unsafe {
        let d = table_data(table);
        let form = direct::manager_call(manager as Cpp, EeUiManagerCall::FormById, d.fields.form_id as isize, 0, 0)
            as *mut c_void;
        let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustStatusButton>()));
        (*ctl).head.entity_type = 1;
        ee_ui_control_construct(
            &mut *addr_of_mut!((*ctl).head.fields),
            ctl as *mut c_void,
            UIControlType::kControlTypeButton as u32,
            d.fields.id as u32,
            rf.as_ptr(),
            form,
            d.fields.form_index as u32,
            0,
            1,
        );
        (*ctl).head.fields.mRustFree = Some(free_box::<RustStatusButton>);
        ptr::write(
            addr_of_mut!((*ctl).rust),
            Some(ee_ui_button_new(
                ctl as *mut c_void,
                Some(ee_ui_button_host),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )),
        );
        (*ctl).head.fields.mControlKind = EeUiControlKind::StatusButton;
        ee_screens_status_button_fields(ctl as *mut c_void, addr_of_mut!((*ctl).fields));
        ee_screens_sbt_construct(ctl as usize, manager, &rect as *const UiRect as usize, table);
        ctl as usize
    }
}

/// `new EEUIFMGAttribute(font, form, rect, index, id, text_color, scenario_editor, border)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_attribute(
    font: usize,
    form: usize,
    rect: UiRect,
    index: u32,
    id: u32,
    text_color: [f32; 3],
    scenario_editor: bool,
    border: u32,
) -> usize {
    // SAFETY: zeroed storage initialized immediately below
    unsafe {
        let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustAttribute>()));
        init_upgrade_in_place::<RustAttribute>(
            addr_of_mut!((*ctl).base),
            id as u32,
            rect.left,
            rect.top,
            rect.width() as u32,
            rect.height() as u32,
            form as *mut c_void,
            index as u32,
            scenario_editor,
            border as u32,
            EE_SCREENS_UPK_ATTRIBUTE,
        );
        ee_screens_att_construct(ctl as usize, font, text_color.as_ptr() as usize);
        ctl as usize
    }
}

/// `new EEUIFMGAttribute(table.font, form, kScratchUMRect, table.index, table.id, table.text_fg, false, table.border)`.
pub(crate) fn ct_new_attribute(table: usize, form: usize) -> usize {
    // SAFETY: live `UIControlsTable`
    let d = table_data(table);
    make_attribute(
        d.font as usize,
        form,
        scratch_um_rect(),
        d.fields.form_index as u32,
        d.fields.id as u32,
        [d.text_foreground.red, d.text_foreground.green, d.text_foreground.blue],
        false,
        d.fields.border_thickness as u32,
    )
}

/// `new EEUIFMGStatusBar(id, index, ..., rect, form, scenario_editor, enabled, arg10)`.
pub(crate) fn make_status_bar(
    id: u32,
    index: u32,
    rect: UiRect,
    form: usize,
    scenario_editor: bool,
    enabled: bool,
    arg10: bool,
) -> usize {
    // SAFETY: zeroed storage initialized immediately below
    unsafe {
        let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustStatusBar>()));
        init_upgrade_in_place::<RustStatusBar>(
            addr_of_mut!((*ctl).base),
            id as u32,
            rect.left,
            rect.top,
            rect.width() as u32,
            rect.height() as u32,
            form as *mut c_void,
            index as u32,
            scenario_editor,
            u32::from(scenario_editor),
            EE_SCREENS_UPK_STATUS_BAR,
        );
        (*ctl).status_bar.mEnabled = enabled;
        ee_screens_sba_construct(ctl as usize, &rect as *const UiRect as usize, form, scenario_editor, arg10);
        ctl as usize
    }
}

/// `new EEUIFMGStatusBar(table.form_id, table.index, ..., kScratchUMRect, form, false, true, table.loop_movie)`.
pub(crate) fn ct_new_status_bar(table: usize, form: usize) -> usize {
    // SAFETY: live `UIControlsTable`
    let d = table_data(table);
    make_status_bar(
        d.fields.form_id as u32,
        d.fields.form_index as u32,
        scratch_um_rect(),
        form,
        false,
        true,
        d.fields.loop_movie,
    )
}

// ---- Rust-allocated EEUIShell* control makers (replaces ee_screenscpp_shell_new & EEUIShell.h control classes) ----

fn shell_control_kind(base: u32) -> EeUiControlKind {
    match base {
        SH_BUTTON => EeUiControlKind::ShellButton,
        SH_RADIO => EeUiControlKind::ShellRadio,
        SH_CHECK => EeUiControlKind::ShellCheck,
        SH_COMBO => EeUiControlKind::ShellCombo,
        SH_LIST => EeUiControlKind::ShellList,
        SH_EDIT => EeUiControlKind::ShellEdit,
        SH_SLIDER => EeUiControlKind::ShellSlider,
        _ => EeUiControlKind::ShellControl,
    }
}

unsafe fn finish_shell(head: *mut RustControlHead, shell: *mut RustShellData, base: u32, kind: u32, args: &[i64]) {
    // SAFETY: `head` and `shell` are freshly allocated inside the same control
    unsafe {
        (*head).fields.mControlKind = shell_control_kind(base);
        ee_screens_shell_make(
            addr_of_mut!((*shell).state),
            addr_of_mut!((*shell).over),
            kind,
            head.cast(),
            args.as_ptr(),
            args.len() as u32,
        );
    }
}

/// Replaces `ee_screenscpp_shell_new` (EEUIFScenarioEditor.cpp): allocates any of the 8 `EEUIShell*`
/// control classes or the 3 toolkit controls (`TRISTATE`, `COMBO`, `LIST`) directly in Rust.
///
/// # Safety
/// `m` holds valid pointers for `base`; `lines` points to `line_count` live `UWideString`s (or is null).
pub(crate) unsafe fn make_shell(
    m: &EeUiTableMake,
    base: u32,
    kind: u32,
    args: &[i64],
    lines: *const c_void,
    line_count: u32,
) -> *mut c_void {
    let form = m.form as *mut c_void;
    let font = m.font as *mut c_void;
    let rect = m.rect;
    let text_cstr = if !m.chars.is_null() { m.chars } else { c"".as_ptr() };
    // SAFETY: every arm mirrors its C++ shell constructor's exact base-init sequence
    unsafe {
        match base {
            SH_BUTTON => {
                let ctl = Box::into_raw(Box::new(RustShellObj::<EeUiButton> {
                    head: core::mem::zeroed(),
                    rust: None,
                    shell: core::mem::zeroed(),
                }));
                init_head::<RustShellObj<EeUiButton>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeButton,
                    m.id,
                    rect,
                    form,
                    m.index,
                    m.border,
                    1,
                );
                (*ctl).rust = Some(ee_ui_button_new(
                    ctl.cast(),
                    Some(ee_ui_button_host),
                    m.normal as *mut c_void,
                    m.focused as *mut c_void,
                    m.pressed as *mut c_void,
                ));
                (*ctl).head.fields.mControlKind = EeUiControlKind::Button;
                finish_shell(addr_of_mut!((*ctl).head), addr_of_mut!((*ctl).shell), base, kind, args);
                ctl.cast()
            }
            SH_RADIO => {
                let ctl = Box::into_raw(Box::new(RustShellObj::<EeUiButton> {
                    head: core::mem::zeroed(),
                    rust: None,
                    shell: core::mem::zeroed(),
                }));
                let rad_off = manager_bitmap(form, 17);
                let rad_down = manager_bitmap(form, 18);
                let box_rect = ee_ui_button_box_rect(rect, m.flag_c);
                init_head::<RustShellObj<EeUiButton>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeButton,
                    m.id,
                    box_rect,
                    form,
                    m.index,
                    m.border,
                    1,
                );
                let btn = ee_ui_button_new(ctl.cast(), Some(ee_ui_button_host), rad_off, ptr::null_mut(), rad_down);
                (*ctl).head.fields.mControlKind = EeUiControlKind::RadioButton;
                let text = CppUWideString { rec: ee_uwstring_new_text(text_cstr) };
                let mut f = [
                    rect.height(),
                    if m.flag_a { 1.0 } else { 0.0 },
                    if m.flag_b { 1.0 } else { 0.0 },
                    if m.flag_c { 1.0 } else { 0.0 },
                ];
                ee_ui_button_call(
                    &btn,
                    EeUiButtonCall::RadioInit,
                    &text as *const CppUWideString as isize,
                    m.font,
                    f.as_mut_ptr(),
                );
                (*ctl).rust = Some(btn);
                ee_uwstring_delete(text.rec);
                finish_shell(addr_of_mut!((*ctl).head), addr_of_mut!((*ctl).shell), base, kind, args);
                ctl.cast()
            }
            SH_CHECK => {
                let ctl = Box::into_raw(Box::new(RustShellObj::<EeUiButton> {
                    head: core::mem::zeroed(),
                    rust: None,
                    shell: core::mem::zeroed(),
                }));
                let chk_off = manager_bitmap(form, 11);
                let chk_down = manager_bitmap(form, 12);
                let box_rect = ee_ui_button_box_rect(rect, m.flag_a);
                init_head::<RustShellObj<EeUiButton>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeButton,
                    m.id,
                    box_rect,
                    form,
                    m.index,
                    m.border,
                    1,
                );
                let btn = ee_ui_button_new(ctl.cast(), Some(ee_ui_button_host), chk_off, ptr::null_mut(), chk_down);
                (*ctl).head.fields.mControlKind = EeUiControlKind::CheckBox;
                let text = CppUWideString { rec: ee_uwstring_new_text(text_cstr) };
                let mut f = [rect.height(), if m.flag_a { 1.0 } else { 0.0 }, 0.0, 0.0];
                ee_ui_button_call(
                    &btn,
                    EeUiButtonCall::CheckInit,
                    &text as *const CppUWideString as isize,
                    m.font,
                    f.as_mut_ptr(),
                );
                (*ctl).rust = Some(btn);
                ee_uwstring_delete(text.rec);
                finish_shell(addr_of_mut!((*ctl).head), addr_of_mut!((*ctl).shell), base, kind, args);
                ctl.cast()
            }
            SH_COMBO => {
                let ctl = Box::into_raw(Box::new(RustShellObj::<EeUiCombo> {
                    head: core::mem::zeroed(),
                    rust: None,
                    shell: core::mem::zeroed(),
                }));
                init_head::<RustShellObj<EeUiCombo>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeComboBox,
                    m.id,
                    rect,
                    form,
                    m.index,
                    0,
                    0,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::ComboBox;
                let vec = CppWideVec::from_raw(lines, line_count as usize);
                (*ctl).rust = ee_ui_combo_construct(
                    ctl.cast(),
                    m.style as u32,
                    core::ptr::from_ref(&vec).cast(),
                    font,
                    &rect,
                    m.list_height as u32,
                    form,
                    m.max_chars as u32,
                    m.border,
                );
                finish_shell(addr_of_mut!((*ctl).head), addr_of_mut!((*ctl).shell), base, kind, args);
                ctl.cast()
            }
            SH_LIST => {
                let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustShellList>()));
                let vec = CppWideVec::from_raw(lines, line_count as usize);
                init_lbstring_in_place::<RustShellList>(
                    addr_of_mut!((*ctl).base),
                    m.id,
                    core::ptr::from_ref(&vec).cast(),
                    font,
                    m.flag_a,
                    rect,
                    form,
                    m.index,
                    m.border,
                    EeUiListKind::ShellList,
                );
                finish_shell(addr_of_mut!((*ctl).base.head), addr_of_mut!((*ctl).shell), base, kind, args);
                ctl.cast()
            }
            SH_EDIT => {
                let ctl = Box::into_raw(Box::new(RustShellObj::<EeUiEdit> {
                    head: core::mem::zeroed(),
                    rust: None,
                    shell: core::mem::zeroed(),
                }));
                init_head::<RustShellObj<EeUiEdit>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeEditBox,
                    m.id,
                    rect,
                    form,
                    m.index,
                    m.border,
                    0,
                );
                (*ctl).rust = Some(ee_ui_edit_new(
                    ctl.cast(),
                    Some(ee_ui_edit_host),
                    font,
                    m.max_chars as u32,
                    ee_ui_edit_flags(m.flag_a, m.flag_b, m.flag_c),
                    m.border,
                ));
                (*ctl).head.fields.mControlKind = EeUiControlKind::EditBox;
                finish_shell(addr_of_mut!((*ctl).head), addr_of_mut!((*ctl).shell), base, kind, args);
                ctl.cast()
            }
            SH_SLIDER => {
                let ctl = Box::into_raw(Box::new(RustShellObj::<EeUiSlider> {
                    head: core::mem::zeroed(),
                    rust: None,
                    shell: core::mem::zeroed(),
                }));
                init_head::<RustShellObj<EeUiSlider>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeSlider,
                    m.id,
                    rect,
                    form,
                    m.index,
                    m.border,
                    0,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::Slider;
                (*ctl).rust = Some(ee_ui_slider_new(ctl.cast(), Some(ee_ui_slider_host), m.style as u32));
                finish_shell(addr_of_mut!((*ctl).head), addr_of_mut!((*ctl).shell), base, kind, args);
                ctl.cast()
            }
            SH_CONTROL => {
                let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustShellControl>()));
                init_rust_control::<RustShellControl>(
                    ctl.cast(),
                    &mut *addr_of_mut!((*ctl).head),
                    m.id,
                    rect,
                    form,
                    m.index,
                    m.border,
                    EE_SCREENS_RC_NONE,
                    ptr::null_mut(),
                );
                finish_shell(addr_of_mut!((*ctl).head), addr_of_mut!((*ctl).shell), base, kind, args);
                ctl.cast()
            }
            EE_SCREENS_SHELL_TRISTATE => {
                let text = CppUWideString { rec: ee_uwstring_new_text(text_cstr) };
                let ctl = make_tristate(m.id, core::ptr::from_ref(&text).cast(), font, rect, form, m.index, m.border);
                ee_uwstring_delete(text.rec);
                ctl
            }
            EE_SCREENS_SHELL_COMBO => {
                let vec = CppWideVec::from_raw(lines, line_count as usize);
                let mut m2 = *m;
                m2.kind = EeUiTableKind::ComboBox;
                m2.strings = (&vec as *const CppWideVec) as isize;
                ee_ui::lle_make::make_control(&m2)
            }
            _ => {
                let vec = CppWideVec::from_raw(lines, line_count as usize);
                let mut m2 = *m;
                m2.kind = EeUiTableKind::ListBox;
                m2.strings = (&vec as *const CppWideVec) as isize;
                ee_ui::lle_make::make_control(&m2)
            }
        }
    }
}

/// `EEUIShellNewFileCombo`: references `path` and constructs an `EEUIShellCombo` of `EE_SCREENS_SK_FILE_COMBO`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_file_combo(
    path: usize,
    pattern: &core::ffi::CStr,
    id: u32,
    font: usize,
    x: f32,
    y: f32,
    width: u32,
    form: usize,
    index: u32,
) -> usize {
    crate::screens::obj_direct::ref_reference(path);
    let rect = UiRect::new(x, y, x + (width as f32 - 1.0), y + 19.0);
    let mut m = EeUiTableMake::of(EeUiTableKind::ComboBox, id as u32, form as *mut c_void, index as u32, 2, rect);
    m.style = 1;
    m.font = font as isize;
    m.list_height = 400;
    let args = [path as i64, pattern.as_ptr() as i64];
    // SAFETY: live form, font, path, and pattern CStr
    unsafe { make_shell(&m, SH_COMBO, EE_SCREENS_SK_FILE_COMBO, &args, ptr::null(), 0) as usize }
}

/// `new EEUIShellButton(kind, {}, index, NULL, NULL, NULL, GERectangle(0,0,50,20), dialog, index, 1)`.
pub(crate) fn dlg_new_button(dialog: usize, kind: u32, index: u32) -> usize {
    let rect = UiRect::new(0.0, 0.0, 49.0, 19.0);
    let m = EeUiTableMake::of(EeUiTableKind::Button, index as u32, dialog as *mut c_void, index as u32, 1, rect);
    // SAFETY: live dialog form
    unsafe { make_shell(&m, SH_BUTTON, kind, &[], ptr::null(), 0) as usize }
}

/// `new EEUIShellList(EE_SCREENS_SK_ERROR_LOG, {}, table.id, {}, table.font, false, kScratchUMRect, form, table.index, 0)`.
pub(crate) fn ct_new_error_log(table: usize, form: usize) -> usize {
    // SAFETY: live `UIControlsTable`
    let d = table_data(table);
    let mut m = EeUiTableMake::of(
        EeUiTableKind::ListBox,
        d.fields.id as u32,
        form as *mut c_void,
        d.fields.form_index as u32,
        0,
        scratch_um_rect(),
    );
    m.font = d.font as isize;
    // SAFETY: live form and font
    unsafe { make_shell(&m, SH_LIST, EE_SCREENS_SK_ERROR_LOG, &[], ptr::null(), 0) as usize }
}

/// `new EEUIShellButton(EE_SCREENS_SK_SAVED_GROUP, {}, table.id, NULL, NULL, NULL, kScratchUMRect, form, table.index, 0)`.
pub(crate) fn ct_new_saved_group(table: usize, form: usize) -> usize {
    // SAFETY: live `UIControlsTable`
    let d = table_data(table);
    let m = EeUiTableMake::of(
        EeUiTableKind::Button,
        d.fields.id as u32,
        form as *mut c_void,
        d.fields.form_index as u32,
        0,
        scratch_um_rect(),
    );
    // SAFETY: live form
    unsafe { make_shell(&m, SH_BUTTON, EE_SCREENS_SK_SAVED_GROUP, &[], ptr::null(), 0) as usize }
}

/// `new EEUIShellControl(EE_SCREENS_SK_ICON_BAR, {}, table.id, kScratchUMRect, form, table.index, 0)`.
pub(crate) fn sf_icon_bar_new(table: usize, form: usize) -> usize {
    // SAFETY: live `UIControlsTable`
    let d = table_data(table);
    let m = EeUiTableMake::of(
        EeUiTableKind::Button,
        d.fields.id as u32,
        form as *mut c_void,
        d.fields.form_index as u32,
        0,
        scratch_um_rect(),
    );
    // SAFETY: live form
    unsafe { make_shell(&m, SH_CONTROL, EE_SCREENS_SK_ICON_BAR, &[], ptr::null(), 0) as usize }
}

/// `new EEUIShellControl(EE_SCREENS_SK_CHAT_LINE, {opacity_bits}, table.id, kScratchUMRect, form, table.index, table.border)`.
pub(crate) fn sf_chat_line_new(table: usize, form: usize, opacity_bits: i64) -> usize {
    // SAFETY: live `UIControlsTable`
    let d = table_data(table);
    let m = EeUiTableMake::of(
        EeUiTableKind::Button,
        d.fields.id as u32,
        form as *mut c_void,
        d.fields.form_index as u32,
        d.fields.border_thickness as u32,
        scratch_um_rect(),
    );
    // SAFETY: live form
    unsafe { make_shell(&m, SH_CONTROL, EE_SCREENS_SK_CHAT_LINE, &[opacity_bits], ptr::null(), 0) as usize }
}

// ---- Rust-allocated UIEvent, GEFontBitmap, UWideString, and EEScreenCapture shims (UI round 16) ----

/// `EECreateScreenEvent(code)` exported under the old C++ shim name for `gamecpp::server_direct`.
///
/// cbindgen:ignore
pub fn ee_screenscpp_event_new(code: u32) -> *mut c_void {
    if code == 0 {
        ptr::null_mut()
    } else {
        ee_ui::eventobj::event_new(ee_ui::eventobj::EeUiEventKind::Screen, code as usize, 0, 0)
    }
}

pub(crate) fn slider_event_new(form: usize, label: u32) -> usize {
    let ctl = direct::form_call(form as Cpp, EeUiFormCall::Control, label as isize, 0) as *mut c_void;
    ee_ui::slider_change::slider_change_event_new(ctl, 1.0, 0) as usize
}

pub(crate) fn um_new_cancel(form: usize) -> usize {
    ee_ui::eventobj::event_new(
        ee_ui::eventobj::EeUiEventKind::Screen,
        crate::screens::cpp_events::EE_SCREENS_EV_CANCEL as usize,
        form,
        0,
    ) as usize
}

pub(crate) fn um_new_wns_open() -> usize {
    ee_ui::eventobj::event_new(
        ee_ui::eventobj::EeUiEventKind::WonFront,
        ee_won_lobby::wonfront::EeWonFrontCall::StatsOpen as usize,
        0,
        0,
    ) as usize
}

pub(crate) fn um_new_wns_cancel() -> usize {
    ee_ui::eventobj::event_new(
        ee_ui::eventobj::EeUiEventKind::WonFront,
        ee_won_lobby::wonfront::EeWonFrontCall::StatsCancel as usize,
        0,
        0,
    ) as usize
}

pub(crate) fn select_server_event_new() -> usize {
    ee_ui::eventobj::event_new(
        ee_ui::eventobj::EeUiEventKind::WonFront,
        ee_won_lobby::wonfront::EeWonFrontCall::SsOpenScreen as usize,
        0,
        0,
    ) as usize
}

pub(crate) fn mg_hot_key_event_new(button: usize, pressed: bool) -> usize {
    ee_ui::eventobj::event_new(
        ee_ui::eventobj::EeUiEventKind::Screen,
        crate::screens::cpp_events::EE_SCREENS_EV_HOT_KEY as usize,
        button,
        usize::from(pressed),
    ) as usize
}

pub(crate) fn sba_font_bitmap_new(font: usize, form: usize) {
    let mgr = direct::form_call(form as Cpp, EeUiFormCall::Manager, 0, 0) as Cpp;
    let rast = direct::manager_call(mgr, EeUiManagerCall::Rasterizer, 0, 0, 0) as *mut c_void;
    let screen = direct::manager_call(mgr, EeUiManagerCall::Screen, 0, 0, 0) as u32;
    // SAFETY: live rasterizer and font; release the initial reference immediately as C++ did
    let fb = unsafe { ee_render::ge::cppobj::made::font_bitmap_make(rast, font as *mut c_void, screen) };
    crate::screens::obj_direct::ref_release(fb as usize);
}

pub(crate) fn uim_delete_wstring(text: usize) {
    // SAFETY: `text` is NULL or a `UWideString*` allocated by `owned::wstr_new` / `new UWideString`
    unsafe { ee_render::ge::cppobj::owned::wstr_delete(text) };
}

pub(crate) fn uh_post_screen_shot(size: i32, plain: bool) {
    let cap = Box::into_raw(Box::new(crate::gamecpp::render_to::ScreenCapture {
        width: size as i32,
        surface: ptr::null_mut(),
        done: ptr::null_mut(),
        post_game: false,
    })) as usize;
    // SAFETY: `gUserInterface` is the live UI thread
    let ui = crate::gamecpp::globals::get!(gUserInterface) as usize;
    crate::screens::editor_selt_direct::post(ui, 0x41b, cap, usize::from(plain));
}

pub(crate) fn post_cinematic_screen_shot() {
    uh_post_screen_shot(-1, true);
}

pub(crate) fn uim_capture_delete(capture: usize) {
    if capture != 0 {
        // SAFETY: `capture` was allocated by `uh_post_screen_shot`
        drop(unsafe { Box::from_raw(capture as *mut crate::gamecpp::render_to::ScreenCapture) });
    }
}

// ---- Rust-allocated UIForm family, UIManager, and EECBUIListBox (UI round 23) ----

/// Drops any Rust-allocated `UIForm` (`Plain`, `Shell`, `MainGame`, `ScenarioEditor`).
///
/// # Safety
/// `form` is NULL or a live form allocated by `ui_make`.
pub(crate) unsafe fn drop_form(form: *mut c_void) {
    if form.is_null() {
        return;
    }
    // SAFETY: every Rust-allocated form begins with `rust: Option<FormRef>`
    unsafe {
        let rust = direct::form(form);
        let kind = rust.as_ref().map_or(EeUiFormKind::Plain, |r| ee_ui_form_kind(r));
        ee_ui_form_virtual(form, EeUiFormSlot::Destroy, 0, 0, ptr::null_mut());
        if let Some(r) = rust {
            ee_ui_form_free(&r);
        }
        match kind {
            EeUiFormKind::Plain => drop(Box::from_raw(form as *mut RustPlainForm)),
            EeUiFormKind::Shell => drop(Box::from_raw(form as *mut RustShellForm)),
            EeUiFormKind::MainGame => {
                let mut boxed = Box::from_raw(form as *mut RustMainGameForm);
                for s in &mut boxed.strings {
                    s.free();
                }
            }
            EeUiFormKind::ScenarioEditor => {
                let mut boxed = Box::from_raw(form as *mut RustScenarioEditorForm);
                ee_sim::units::player_civ::ee_civ_free(&mut boxed.civ);
                boxed.civ.mName.as_obj().free();
                boxed.civ.mName = ee_sim::units::player_objects::UWideStringHandle::NONE;
            }
        }
    }
}

/// Allocates a `UIForm` (`new UIForm(manager, *data, true)`).
pub(crate) fn um_base_create_form(manager: usize, data: usize) -> usize {
    let form = Box::into_raw(Box::new(RustPlainForm { rust: None }));
    // SAFETY: `manager` and `data` are live pointers from `UIManager::CreateForm`
    unsafe {
        (*form).rust = Some(ee_ui_form_new_db(
            form.cast(),
            Some(ee_ui_form_host),
            manager as *mut c_void,
            data as *const c_void,
            true,
        ));
    }
    form as usize
}

/// Allocates an `EEUIShellForm` (`new EEUIShellForm(kind, args, controls, groups, manager, id, gdi)`).
///
/// # Safety
/// `manager` is a live `UIManager*`.
pub(crate) unsafe fn make_shell_form(
    manager: *mut c_void,
    kind: u32,
    args: &[i64],
    controls: u32,
    groups: u32,
    id: u32,
    gdi: bool,
) -> *mut c_void {
    let form =
        Box::into_raw(Box::new(RustShellForm { rust: None, shell: RustShellData { state: ptr::null_mut(), over: 0 } }));
    // SAFETY: `form` is freshly allocated and `manager` is live
    unsafe {
        let rust = ee_ui_form_new(form.cast(), Some(ee_ui_form_host), controls, groups, manager, id, gdi);
        ee_screens_shell_make(
            addr_of_mut!((*form).shell.state),
            addr_of_mut!((*form).shell.over),
            kind,
            form.cast(),
            args.as_ptr(),
            args.len() as u32,
        );
        ee_ui_form_set_kind(&rust, EeUiFormKind::Shell);
        (*form).rust = Some(rust);
    }
    form.cast()
}

/// Allocates an `EEUIFMainGame` (`new EEUIFMainGame(manager, *data)`).
pub(crate) fn um_new_main_game(manager: usize, data: usize) -> usize {
    // SAFETY: zeroed fields/objects match C++ value-initialization; strings initialized via `ee_uwstring_new`
    let form = Box::into_raw(Box::new(unsafe {
        RustMainGameForm {
            rust: None,
            fields: core::mem::zeroed(),
            objects: core::mem::zeroed(),
            strings: core::array::from_fn(|_| EeUWideStringObj { rec: ee_uwstring_new() }),
        }
    }));
    // SAFETY: `form`, `manager`, and `data` are live
    unsafe {
        let rust =
            ee_ui_form_new_db(form.cast(), Some(ee_ui_form_host), manager as *mut c_void, data as *const c_void, true);
        (*form).rust = Some(rust.clone());
        (*form).objects.mBuildWall = crate::screens::placement_ffi::ee_screens_wall_new(false);
        (*form).objects.mBuildGate = crate::screens::placement_ffi::ee_screens_gate_new(false);
        let wide = || EeUWideStringObj { rec: ee_uwstring_new() };
        let mut objects: crate::screens::hud_direct::EeScreensFormCallObjects = core::mem::zeroed();
        objects.mForm = form.cast();
        let mut call =
            crate::screens::hud_direct::FormCallHead { o: objects, text: wide(), name: wide(), chat: wide() };
        crate::screens::main_form_ffi::ee_screens_main_form_new(
            addr_of_mut!(call).cast(),
            &mut *addr_of_mut!((*form).fields),
        );
        call.text.free();
        call.name.free();
        call.chat.free();
        ee_ui_form_set_kind(&rust, EeUiFormKind::MainGame);
    }
    form as usize
}

/// Allocates an `EEUIFScenarioEditor` and stores it in `manager->mScenarioEditorForm`.
pub(crate) fn um_new_editor(manager: usize) {
    let form = Box::into_raw(Box::new(RustScenarioEditorForm {
        rust: None,
        civ: ee_sim::units::player_civ::EeGameCivFields::default(),
        se_rust: ptr::null_mut(),
    }));
    // SAFETY: `form` and `manager` are live
    unsafe {
        (*form).civ.mName = ee_sim::units::player_objects::UWideStringHandle::from_ptr(ee_uwstring_new());
        let rust = ee_ui_form_new(
            form.cast(),
            Some(ee_ui_form_host),
            1000,
            0xf,
            manager as *mut c_void,
            u32::MAX as u32,
            true,
        );
        (*form).rust = Some(rust.clone());
        crate::civilization::ee_gamecpp_civ_init(addr_of_mut!((*form).civ).cast());
        crate::screens::editor_form_ffi::ee_screens_sefm_construct(form.cast(), addr_of_mut!((*form).se_rust));
        ee_ui_form_set_kind(&rust, EeUiFormKind::ScenarioEditor);
        (*(manager as *mut RustUiManager)).fields.mScenarioEditorForm = form.cast();
    }
}

/// Deletes `manager->GetScenarioEditorForm()`.
pub(crate) fn um_delete_editor(manager: usize) {
    // SAFETY: `manager` is a live `RustUiManager`
    let editor = unsafe { (*(manager as *const RustUiManager)).fields.mScenarioEditorForm };
    // SAFETY: `editor` is NULL or a live `RustScenarioEditorForm`
    unsafe { drop_form(editor) };
}

/// Allocates a `UIManager` / `EEUIManager` (`new EEUIManager(rast, surfaces, screen, _)`).
///
/// # Safety
/// `rast` is the live `GERasterizer*`.
pub(crate) unsafe fn ui_manager_new(rast: *mut c_void, surfaces: u32, screen: u32) -> *mut c_void {
    // SAFETY: zeroed fields are initialized by `ee_screens_ui_manager_new`
    let mgr = Box::into_raw(Box::new(unsafe { RustUiManager { fields: core::mem::zeroed(), rust: None } }));
    // SAFETY: globals (`gSoundManager`, `gTexturePixelDepth`, `gResource`) and `rast` are live
    unsafe {
        let sound = crate::gamecpp::globals::get!(gSoundManager);
        let depth = *(crate::gamecpp::global_objects::gTexturePixelDepth.0 as *const u32);
        let res = crate::gamecpp::globals::get!(gResource);
        let rust = ee_ui_manager_new(mgr.cast(), Some(ee_ui_manager_host), rast, sound, surfaces, depth, res, screen);
        (*mgr).rust = Some(rust.clone());
        ee_ui_manager_start(&rust);
        crate::screens::ui_manager_ffi::ee_screens_ui_manager_new(addr_of_mut!((*mgr).fields));
    }
    mgr.cast()
}

/// Deletes a Rust-allocated `UIManager` (`delete gUIManager`).
///
/// # Safety
/// `mgr` is NULL or a live `RustUiManager` from `ui_manager_new`.
pub(crate) unsafe fn ui_manager_delete(mgr: *mut c_void) {
    if mgr.is_null() {
        return;
    }
    // SAFETY: `mgr` is a live `RustUiManager`
    unsafe {
        let m = mgr as *mut RustUiManager;
        drop_form((*m).fields.mScenarioEditorForm);
        crate::screens::ui_objects::ee_screens_ui_manager_fields_drop(&mut *addr_of_mut!((*m).fields));
        if let Some(rust) = (*m).rust.take() {
            ee_ui_manager_destroy(&rust);
        }
        drop(Box::from_raw(m));
    }
}

/// Allocates an `EECBUIListBox` directly in Rust (`UILBString` with `EeUiListKind::CivBuilder` + `ee_screens_cbb_construct`).
pub(crate) fn ct_new_cb_list_box(table: usize, form: usize) -> usize {
    // SAFETY: live `UIControlsTable` and scratch strings vector
    let d = table_data(table);
    let strings = crate::screens::ui15a_direct::um_strings_slot() as *const CppWideVec;
    let rect = scratch_um_rect();
    let lb = Box::into_raw(Box::new(unsafe { core::mem::zeroed::<RustLBString>() }));
    // SAFETY: freshly allocated `RustLBString` and live table/form/strings
    unsafe {
        init_lbstring_in_place::<RustLBString>(
            lb,
            d.fields.id as u32,
            strings.cast(),
            d.font,
            true,
            rect,
            form as *mut c_void,
            d.fields.form_index as u32,
            d.fields.border_thickness as u32,
            EeUiListKind::CivBuilder,
        );
        crate::screens::hud_bodies_ffi::ee_screens_cbb_construct(table, lb as usize, d.fields.start_checked);
    }
    lb as usize
}

// ---- WON front-end list boxes (Rooms / Games / Stat) ----

#[repr(C)]
struct WonRoomsLine {
    fields: ee_won_lobby::records::EeWonFrontRoomsFields,
    name: EeUWideStringObj,
    description: EeUWideStringObj,
}

#[repr(C)]
struct WonGamesLine {
    fields: ee_won_lobby::records::EeWonFrontGamesFields,
    name: EeUWideStringObj,
}

#[repr(C)]
struct WonStatLine {
    fields: ee_won_lobby::records::EeWonFrontStatFields,
    text: EeUWideStringObj,
}

extern "C" fn won_null_text(_: *const c_void) -> *const c_char {
    ptr::null()
}

extern "C" fn won_null_from_text(_: *const c_char) -> *mut c_void {
    ptr::null_mut()
}

extern "C" fn won_rooms_make() -> *mut c_void {
    Box::into_raw(Box::new(WonRoomsLine {
        fields: Default::default(),
        name: EeUWideStringObj { rec: ee_uwstring_new() },
        description: EeUWideStringObj { rec: ee_uwstring_new() },
    }))
    .cast()
}

unsafe extern "C" fn won_rooms_clone(line: *const c_void) -> *mut c_void {
    // SAFETY: `line` is a live `WonRoomsLine`
    let s = unsafe { &*(line as *const WonRoomsLine) };
    Box::into_raw(Box::new(WonRoomsLine {
        fields: s.fields,
        name: EeUWideStringObj { rec: unsafe { ee_uwstring_new_copy(s.name.rec) } },
        description: EeUWideStringObj { rec: unsafe { ee_uwstring_new_copy(s.description.rec) } },
    }))
    .cast()
}

unsafe extern "C" fn won_rooms_free(line: *mut c_void) {
    if !line.is_null() {
        // SAFETY: allocated by `won_rooms_make` or `won_rooms_clone`
        unsafe {
            let b = Box::from_raw(line as *mut WonRoomsLine);
            ee_uwstring_delete(b.name.rec);
            ee_uwstring_delete(b.description.rec);
        }
    }
}

unsafe extern "C" fn won_rooms_assign(to: *mut c_void, from: *const c_void) {
    // SAFETY: both are live `WonRoomsLine`s
    unsafe {
        let dst = &mut *(to as *mut WonRoomsLine);
        let src = &*(from as *const WonRoomsLine);
        dst.fields = src.fields;
        ee_uwstring_assign(dst.name.rec, src.name.rec);
        ee_uwstring_assign(dst.description.rec, src.description.rec);
    }
}

static WON_ROOMS_OPS: EeUiLineOps = EeUiLineOps {
    make: won_rooms_make,
    clone: won_rooms_clone,
    free: won_rooms_free,
    assign: won_rooms_assign,
    text: won_null_text,
    from_text: won_null_from_text,
    wide: false,
};

extern "C" fn won_games_make() -> *mut c_void {
    Box::into_raw(Box::new(WonGamesLine {
        fields: Default::default(),
        name: EeUWideStringObj { rec: ee_uwstring_new() },
    }))
    .cast()
}

unsafe extern "C" fn won_games_clone(line: *const c_void) -> *mut c_void {
    // SAFETY: `line` is a live `WonGamesLine`
    let s = unsafe { &*(line as *const WonGamesLine) };
    Box::into_raw(Box::new(WonGamesLine {
        fields: s.fields,
        name: EeUWideStringObj { rec: unsafe { ee_uwstring_new_copy(s.name.rec) } },
    }))
    .cast()
}

unsafe extern "C" fn won_games_free(line: *mut c_void) {
    if !line.is_null() {
        // SAFETY: allocated by `won_games_make` or `won_games_clone`
        unsafe {
            let b = Box::from_raw(line as *mut WonGamesLine);
            ee_uwstring_delete(b.name.rec);
        }
    }
}

unsafe extern "C" fn won_games_assign(to: *mut c_void, from: *const c_void) {
    // SAFETY: both are live `WonGamesLine`s
    unsafe {
        let dst = &mut *(to as *mut WonGamesLine);
        let src = &*(from as *const WonGamesLine);
        dst.fields = src.fields;
        ee_uwstring_assign(dst.name.rec, src.name.rec);
    }
}

static WON_GAMES_OPS: EeUiLineOps = EeUiLineOps {
    make: won_games_make,
    clone: won_games_clone,
    free: won_games_free,
    assign: won_games_assign,
    text: won_null_text,
    from_text: won_null_from_text,
    wide: false,
};

extern "C" fn won_stat_make() -> *mut c_void {
    Box::into_raw(Box::new(WonStatLine {
        fields: Default::default(),
        text: EeUWideStringObj { rec: ee_uwstring_new() },
    }))
    .cast()
}

unsafe extern "C" fn won_stat_clone(line: *const c_void) -> *mut c_void {
    // SAFETY: `line` is a live `WonStatLine`
    let s = unsafe { &*(line as *const WonStatLine) };
    Box::into_raw(Box::new(WonStatLine {
        fields: s.fields,
        text: EeUWideStringObj { rec: unsafe { ee_uwstring_new_copy(s.text.rec) } },
    }))
    .cast()
}

unsafe extern "C" fn won_stat_free(line: *mut c_void) {
    if !line.is_null() {
        // SAFETY: allocated by `won_stat_make` or `won_stat_clone`
        unsafe {
            let b = Box::from_raw(line as *mut WonStatLine);
            ee_uwstring_delete(b.text.rec);
        }
    }
}

unsafe extern "C" fn won_stat_assign(to: *mut c_void, from: *const c_void) {
    // SAFETY: both are live `WonStatLine`s
    unsafe {
        let dst = &mut *(to as *mut WonStatLine);
        let src = &*(from as *const WonStatLine);
        dst.fields = src.fields;
        ee_uwstring_assign(dst.text.rec, src.text.rec);
    }
}

static WON_STAT_OPS: EeUiLineOps = EeUiLineOps {
    make: won_stat_make,
    clone: won_stat_clone,
    free: won_stat_free,
    assign: won_stat_assign,
    text: won_null_text,
    from_text: won_null_from_text,
    wide: false,
};

/// Constructs a Rust-allocated WON front-end `UIListBox` (0 rooms, 1 games, 2 stat).
fn ct_new_won_box(kind: u32, table: usize, form: usize) -> usize {
    use ee_won_lobby::wonfront::{ee_won_front_call, EeWonFrontCall};
    // SAFETY: live `UIControlsTable`, font, form, and scratch rect
    unsafe {
        let d = table_data(table);
        let r = scratch_um_rect();
        let w = (r.right - r.left) as u32 as f32;
        let h = (r.bottom - r.top) as u32 as f32;
        let rect = UiRect::new(r.left, r.top, r.left + (w - 1.0), r.top + (h - 1.0));
        let line_height = ee_ge_font_value(counted(d.font as usize), EeGeFontValue::Height) as u32;
        let (ops, line_size, list_kind, ctor): (*const EeUiLineOps, usize, EeUiListKind, EeWonFrontCall) = match kind {
            0 => (
                &WON_ROOMS_OPS,
                core::mem::size_of::<WonRoomsLine>(),
                EeUiListKind::WonRooms,
                EeWonFrontCall::RoomsConstruct,
            ),
            1 => (
                &WON_GAMES_OPS,
                core::mem::size_of::<WonGamesLine>(),
                EeUiListKind::WonGames,
                EeWonFrontCall::GamesConstruct,
            ),
            _ => (
                &WON_STAT_OPS,
                core::mem::size_of::<WonStatLine>(),
                EeUiListKind::WonStat,
                EeWonFrontCall::StatConstruct,
            ),
        };
        let ctl = ee_ui_make_list_box_raw(
            d.fields.id as u32,
            ops,
            ptr::null(),
            0,
            line_size,
            line_height,
            false,
            rect,
            form as *mut c_void,
            d.fields.form_index as u32,
            d.fields.border_thickness as u32,
            list_kind,
        );
        ee_won_front_call(ctor, ctl, d.font as isize);
        ctl as usize
    }
}

pub(crate) fn ct_new_rooms_box(table: usize, form: usize) -> usize {
    ct_new_won_box(0, table, form)
}

pub(crate) fn ct_new_games_box(table: usize, form: usize) -> usize {
    ct_new_won_box(1, table, form)
}

pub(crate) fn ct_new_stat_box(table: usize, form: usize) -> usize {
    ct_new_won_box(2, table, form)
}
