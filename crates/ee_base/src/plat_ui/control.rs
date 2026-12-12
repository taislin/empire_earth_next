//! Control kinds, font sizing policy and the shared control border palette.

/// Bevel shadow and highlight from the original game startup, in GE floating-point RGB.
pub const BEVEL_DARK: [f32; 3] = [0.34765625, 0.39453125, 0.390625];
pub const BEVEL_LIGHT: [f32; 3] = [0.69140625, 0.76171875, 0.7578125];

/// UI database control type (UIControlsTable::CreateControl; >= 1000: EEUIManager::CreateUserDefinedControl)
/// (the C++ `enum UIDbControlType`, UIControlsTable.h)
/// cbindgen:enum-class=false
#[repr(u32)]
#[allow(non_camel_case_types, clippy::enum_variant_names)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UIDbControlType {
    /// CreateBitmap (provisional name)
    kDbControlBitmap = 0,
    /// CreateButton: new UIButton (provisional name)
    kDbControlButton = 1,
    /// CreateCheckBox (provisional name)
    kDbControlCheckBox = 2,
    /// CreateComboBox: UIComboBox text box type 0 (an edit box) (provisional name)
    kDbControlEditableComboBox = 3,
    /// CreateComboBox: UIComboBox text box type 1 (a text label; db GS Video Card Combo Box) (provisional name)
    kDbControlComboBox = 4,
    /// CreateEditBox: UIEditBox numbers only + multi-line; text set from the number (provisional name)
    kDbControlNumberMultiLineEditBox = 5,
    /// CreateEditBox: UIEditBox numbers only, single line (provisional name)
    kDbControlNumberEditBox = 6,
    /// CreateEditBox: UIEditBox multi-line (db CE Campaign Descrip. Edit Box) (provisional name)
    kDbControlMultiLineEditBox = 7,
    /// CreateEditBox: UIEditBox single line (db Chat Text Edit Box) (provisional name)
    kDbControlEditBox = 8,
    /// CreateListBox: UILBString (provisional name)
    kDbControlListBox = 9,
    /// CreateListBox: UILBString with inAutoSelect (select on mouse over) (provisional name)
    kDbControlAutoSelectListBox = 10,
    /// CreateRadioButton (provisional name)
    kDbControlRadioButton = 11,
    /// CreateRadioButton with inIsPushButton (db: GS Video Tab, MPS Join By IP Tab) (provisional name)
    kDbControlRadioTab = 12,
    /// CreateStatusBar (provisional name)
    kDbControlStatusBar = 13,
    /// CreateScrollBar style 0 (provisional name)
    kDbControlHorizontalScrollBar = 14,
    /// CreateTextLabel: label type 0 (single line) (provisional name)
    kDbControlTextLabel = 15,
    /// CreateTextLabel: label type 1 (multi-line with scroll bar) (provisional name)
    kDbControlMultiLineTextLabel = 16,
    /// CreateSlider style 0 (provisional name)
    kDbControlHorizontalSlider = 0x11,
    /// CreateSlider style 1 (provisional name)
    kDbControlVerticalSlider = 0x12,
    /// CreateScrollBar style 1 (provisional name)
    kDbControlVerticalScrollBar = 0x13,
    /// CreateTextLabel single line, text = the number in the string-table field (db CB Civ Pts Left (#)) (provisional name)
    kDbControlNumberTextLabel = 0x14,
    /// CreateTextLabel multi-line, number text (provisional name)
    kDbControlNumberMultiLineTextLabel = 0x15,
    /// CreateFileListBox (provisional name)
    kDbControlFileListBox = 0x16,
    /// UIForm::Open takes it as mHelpTextLabel; single line (db Main Screen Tool Tips) (provisional name)
    kDbControlHelpTextLabel = 0x18,
    /// UIForm::Open help text label, multi-line (db GS Help Roll Over Text Display) (provisional name)
    kDbControlMultiLineHelpTextLabel = 0x19,
    /// CreateScrollingTextLabel: UITLScrolling (provisional name)
    kDbControlScrollingTextLabel = 0x1a,
    /// CreateButton: new UIBlinkingButton (provisional name)
    kDbControlBlinkingButton = 0x1b,
    /// CreateButton: new UIScalableButton (provisional name)
    kDbControlScalableButton = 0x1c,
    /// no control (the original's CreateMovie: UIMovie; movies left the game) (provisional name)
    kDbControlMovie = 0x1d,
    /// CreateGraph: new UILineGraph (provisional name)
    kDbControlLineGraph = 0x1e,
    /// CreateButton: new UIDualButton (provisional name)
    kDbControlDualButton = 0x1f,
    /// CreateFileComboBox: UIFileComboBox (provisional name)
    kDbControlFileComboBox = 0x20,
    /// CreateUserDefinedControl: new EEUIFMGStatusButton (RTTI)
    kDbControlStatusButton = 0x3e8,
    /// CreateUserDefinedControl: new EEUIMiniMap (RTTI)
    kDbControlMiniMap = 0x3e9,
    /// CreateUserDefinedControl: new EEUIFMGErrorLog (RTTI)
    kDbControlErrorLog = 0x3eb,
    /// CreateUserDefinedControl: new EEUIFMGAttribute (RTTI)
    kDbControlAttribute = 0x3ed,
    /// CreateUserDefinedControl: new EEUIFMGStatusBar (RTTI)
    kDbControlMainGameStatusBar = 0x3ee,
    /// CreateUserDefinedControl: new EEUICSelectUnits (RTTI)
    kDbControlSelectUnits = 0x3ef,
    /// CreateUserDefinedControl: new EEUICCommandUnits (RTTI)
    kDbControlCommandUnits = 0x3f0,
    /// CreateUserDefinedControl: new EEUICPortrait (RTTI)
    kDbControlPortrait = 0x3f1,
    /// CreateUserDefinedControl: new EEUICChatLine (RTTI)
    kDbControlChatLine = 0x3f2,
    /// CreateUserDefinedControl: new EECBUIListBox (RTTI)
    kDbControlCBListBox = 0x3f3,
    /// CreateUserDefinedControl: new EEUICWonNetStatBox (RTTI)
    kDbControlWonNetStatBox = 0x3f5,
    /// CreateUserDefinedControl: new EEUICUnitIconBar (RTTI)
    kDbControlUnitIconBar = 0x3f6,
    /// CreateUserDefinedControl: new EEUIBSavedGroup (RTTI)
    kDbControlSavedGroup = 0x3f7,
    /// CreateUserDefinedControl: new EEUIPGSLineGraph (RTTI)
    kDbControlPGSLineGraph = 0x3f8,
    /// CreateUserDefinedControl: new EEUICPing (RTTI)
    kDbControlPing = 0x3f9,
    /// CreateUserDefinedControl: new EEUICWonNetRoomsBox (RTTI)
    kDbControlWonNetRoomsBox = 0x3fa,
    /// CreateUserDefinedControl: new EEUICWonNetGamesBox (RTTI)
    kDbControlWonNetGamesBox = 0x3fb,
}

use UIDbControlType as T;

const EDITABLE_COMBO_BOX: u32 = T::kDbControlEditableComboBox as u32;
const COMBO_BOX: u32 = T::kDbControlComboBox as u32;
const NUMBER_MULTI_LINE_EDIT_BOX: u32 = T::kDbControlNumberMultiLineEditBox as u32;
const MULTI_LINE_EDIT_BOX: u32 = T::kDbControlMultiLineEditBox as u32;
const LIST_BOX: u32 = T::kDbControlListBox as u32;
const AUTO_SELECT_LIST_BOX: u32 = T::kDbControlAutoSelectListBox as u32;
const MULTI_LINE_TEXT_LABEL: u32 = T::kDbControlMultiLineTextLabel as u32;
const NUMBER_MULTI_LINE_TEXT_LABEL: u32 = T::kDbControlNumberMultiLineTextLabel as u32;
const FILE_LIST_BOX: u32 = T::kDbControlFileListBox as u32;
const MULTI_LINE_HELP_TEXT_LABEL: u32 = T::kDbControlMultiLineHelpTextLabel as u32;
const SCROLLING_TEXT_LABEL: u32 = T::kDbControlScrollingTextLabel as u32;

/// `SetupFont`: a scaled font's size follows the window (not the control) when asked, and always for the controls
/// with lines of text (combo boxes, multi-line edit boxes and labels, list boxes, the scrolling label).
pub fn font_scales_to_window(control_type: u32, scale_to_window: bool) -> bool {
    scale_to_window
        || matches!(
            control_type,
            EDITABLE_COMBO_BOX
                | COMBO_BOX
                | NUMBER_MULTI_LINE_EDIT_BOX
                | MULTI_LINE_EDIT_BOX
                | LIST_BOX
                | AUTO_SELECT_LIST_BOX
                | MULTI_LINE_TEXT_LABEL
                | NUMBER_MULTI_LINE_TEXT_LABEL
                | FILE_LIST_BOX
                | MULTI_LINE_HELP_TEXT_LABEL
                | SCROLLING_TEXT_LABEL
        )
}
