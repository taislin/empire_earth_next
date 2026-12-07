//! The records C++ classes derive from or embed (the data records pass, docs/progress/headers.md "How to add a
//! record"). Their C declarations, and those of the types they name, go to `include/rust/won_gui/records.h`
//! (xtask split.rs), a header that declares no function, so a class header that includes only it is not rebuilt
//! by a change to a function. A record is listed here by a `pub use` of its definition, or defined here.
//!
//! The plain members of the WONGUI classes as `#[repr(C)]` records (the data records pass, R6 WON GUI round 42).
//!
//! Each record is a base of its C++ class (after the class's other bases), with the C++ members' names, so the C++
//! keeps its direct member access and the Rust objects read and write the fields typed, in place. This module
//! declares only types and constants (its header, `rust/won_gui/records.h`, has no functions): a class header
//! includes it without depending on any FFI change. The C++ asserts each record's offset in its class.
#![allow(non_snake_case)]

pub use crate::compobj::EeWonCompEventRec;
pub use crate::gfxrun::EeWonGraphics;
pub use crate::guidraw::EeWonDrawOp;
pub use crate::wmobj::EeWonWmEventRec;

/// The size of a C++ `Component` (RefCount's head and compmem.rs's block), which is also a `Container`'s and a
/// `LayoutPoint`'s (no members of their own): where a subclass's first member is.
pub const EE_WON_COMPONENT_SIZE: usize = 72;
/// The offset of `RootContainer::mWindow` (its first member).
pub const EE_WON_ROOT_WINDOW_AT: usize = 72;

/// Where the game's C++ classes keep the members Rust reads in place (R6 WON GUI round 46: the C++ registrations at
/// static initialisation went; the class headers assert each; gamehost.rs hands them to the objects in the game).
/// `ImageButton::mImages` (five `SmartPtr<Image>`, then `mStretch`).
pub const EE_WON_IMAGE_BUTTON_IMAGES_AT: usize = 80;
/// `ComboBox::mEdit` (then `mButton`, `mListBox`, `mListArea`: one SmartPtr each).
pub const EE_WON_COMBO_PARTS_AT: usize = 72;
/// `TextListItem::mText` (then `mFont` and `mImage`, one pointer each). RefCount's kind slot keeps this the same
/// on MSVC and Itanium.
pub const EE_WON_TEXT_ITEM_TEXT_AT: usize = 40;
/// `MenuItem::mSubMenu`.
pub const EE_WON_MENU_ITEM_SUB_MENU_AT: usize = 72;
/// `ListArea::mFont` (then `mSelColor`; `mSortFunc` at `EE_WON_LIST_AREA_SORT_FUNC_AT`).
pub const EE_WON_LIST_AREA_FONT_AT: usize = 144;
/// `ListArea::mItemToolTip` (held; made on the first item tip).
pub const EE_WON_LIST_AREA_TIP_AT: usize = 136;
/// `ListArea::mSortFunc`.
pub const EE_WON_LIST_AREA_SORT_FUNC_AT: usize = 168;
/// `ScrollArea::mViewport` (then `mBackground`).
pub const EE_WON_SCROLL_AREA_VIEWPORT_AT: usize = 72;
/// `ScrollArea::mPane`.
pub const EE_WON_SCROLL_AREA_PANE_AT: usize = 112;
/// `Font::mRust` (a Rust-made font, platfont.rs EeWonMadeFont: R6 WON round 52).
pub const EE_WON_FONT_RUST_AT: usize = 40;
/// `Font::mStyle` (then `mSize`; `mRust` after them).
pub const EE_WON_FONT_STYLE_AT: usize = EE_WON_FONT_RUST_AT - 8;
/// `ComponentListItem::mComponent`.
pub const EE_WON_COMP_ITEM_COMPONENT_AT: usize = 40;
/// `Background::mImage` (then `mComponent`).
pub const EE_WON_BACKGROUND_IMAGE_AT: usize = 16;
/// `ListAreaToolTip::mListArea` (then `mItem`).
pub const EE_WON_TIP_LIST_AREA_AT: usize = 72;
/// `InputBox::mText` (then `mIcon`, `mFont`, `mSelColor`, `mBackground` at +40, `mDisabledBackground` at +72).
pub const EE_WON_INPUT_TEXT_AT: usize = 88;
/// `Label::mWrappedText` (then `mBackground`).
pub const EE_WON_LABEL_TEXT_AT: usize = 72;
/// `MSButtonBase::mText`.
pub const EE_WON_MS_BUTTON_TEXT_AT: usize = 80;
/// `TextSegment::mText` (then `mColor`, `mFont`, `mLineBreak`; TextLink's `mPressed` at +32, `mDownColor` +36, `mNormalColor` +40).
pub const EE_WON_SEGMENT_TEXT_AT: usize = 16;
/// The chat's `ChatLink::mEnabled` (the lobby's TextLink: whether it can still be clicked, its `IsLink`).
pub const EE_WON_CHAT_LINK_ENABLED_AT: usize = 104;
/// `TextArea::mFont` (then `mLinkFont`, `mSelColor`).
pub const EE_WON_TEXT_AREA_FONT_AT: usize = 128;
/// `TabCtrl::mContainerLayout`.
pub const EE_WON_TAB_CONTAINER_LAYOUT_AT: usize = 72;
/// `BrowserComponent::mHTMLView`.
pub const EE_WON_BROWSER_VIEW_AT: usize = 72;
/// `Window::mDisplayContext` (held).
pub const EE_WON_WINDOW_CONTEXT_AT: usize = 32;
/// `Window::mManager` (then `mRoot`, `mFontMap`).
pub const EE_WON_WINDOW_MANAGER_AT: usize = EE_WON_WINDOW_CONTEXT_AT + 8;
/// `Window::mFontMap` (its `EeWonFontMap*`).
pub const EE_WON_WINDOW_FONT_MAP_AT: usize = EE_WON_WINDOW_CONTEXT_AT + 24;
/// `WindowManager::mColorScheme`.
pub const EE_WON_WM_SCHEME_AT: usize = 40;
/// `WindowManager::mImageDecoder` (its `EeWonImgDecoder*` the first word; R6 WON round 52)
pub const EE_WON_WM_DECODER_AT: usize = 48;
/// `ColorScheme::mColors`.
pub const EE_WON_SCHEME_COLORS_AT: usize = 16;

/// The offset of ListItem's record ([`EeWonListItemRec`]) in a C++ `ListItem` (after RefCount's vtable pointer,
/// count, and kind slot).
pub const EE_WON_LIST_ITEM_AT: usize = 16;

/// Which of the game's closed ListItem hierarchy an item is (`ListItem::mKind`, set by each class's constructor): the
/// game's list hosts answer an item's virtuals by it (itemobj.rs, R6 WON GUI round 43).
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EeWonListItemKind {
    /// `ListItem` itself (the default bodies)
    #[default]
    Base = 0,
    /// `TextListItem`
    Text,
    /// `RustRow` (a `ListItem` over a Rust row, rowobj.rs)
    RustRow,
    /// `RustTextRow` (a `TextListItem` over a Rust row)
    RustTextRow,
    /// `MenuItem` (a `TextListItem`)
    Menu,
    /// `ComponentListItem`
    Component,
    /// `TreeItem` (treeobj.rs's row)
    Tree,
    /// `MultiListItem` (multiobj.rs's row)
    MultiRow,
    /// the lobby's `NetworkAdapterListItem` (a `MultiListItem` with the adapter's host, [`EeWonAdapterItemRec`])
    NetAdapter,
}

/// ListItem's members (`class ListItem : public RefCount, public EeWonListItemRec`). `mKind` sits in the padding after
/// the two flags, so the record's size and its other offsets are the old ones.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonListItemRec {
    pub mSelected: bool,
    pub mSelectable: bool,
    pub mKind: EeWonListItemKind,
    pub mTop: i32,
    pub mWidth: i32,
    pub mHeight: i32,
}

/// The record of the game's list item `item` (a `ListItem*`).
pub fn list_item(item: isize) -> *mut EeWonListItemRec {
    (item as usize).wrapping_add(EE_WON_LIST_ITEM_AT) as *mut EeWonListItemRec
}

/// The size of a C++ `ListItem` (RefCount's 16 bytes and the record): the unit of the pointer difference RustRow's
/// Compare passes.
pub const EE_WON_LIST_ITEM_SIZE: usize = 32;

/// The offset of NetworkAdapterListItem's record ([`EeWonAdapterItemRec`]) in the lobby's `NetworkAdapterListItem`
/// (after MultiListItem's: ListItem's 32 bytes and its Rust row).
pub const EE_WON_ADAPTER_ITEM_AT: usize = 40;

/// NetworkAdapterListItem's member (`class NetworkAdapterListItem : public MultiListItem, public
/// EeWonAdapterItemRec`): the adapter's host address (a `long`, 32 bits on Windows; 0 the default adapter).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonAdapterItemRec {
    pub mHost: i32,
}

/// The record of the game's adapter row `item` (a `NetworkAdapterListItem*`).
pub fn adapter_item(item: isize) -> *mut EeWonAdapterItemRec {
    (item as usize).wrapping_add(EE_WON_ADAPTER_ITEM_AT) as *mut EeWonAdapterItemRec
}

/// The offset of Background's record ([`EeWonBackgroundRec`]) in a C++ `Background` (its only base, so first).
pub const EE_WON_BACKGROUND_AT: usize = 0;

/// Background's plain members (`class Background : public EeWonBackgroundRec`; the SmartPtrs `mImage` and
/// `mComponent` stay the class's).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonBackgroundRec {
    pub mColor: i32,
    pub mBorderColor: i32,
    pub mUseOffsets: bool,
    pub mStretchImage: bool,
    pub mWantGrabBG: bool,
}

/// The offset of InputBox's record ([`EeWonInputBoxRec`]) in a C++ `InputBox` (after Component's members).
pub const EE_WON_INPUT_BOX_AT: usize = 72;

/// InputBox's plain members (`class InputBox : public Component, public EeWonInputBoxRec`; its strings, SmartPtrs,
/// filter, selection colour and backgrounds stay the class's). `mTextColor` was an `unsigned long` (32 bits on
/// Windows).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonInputBoxRec {
    pub mUseDisabledColors: bool,
    pub mTextColor: u32,
    pub mDisabledTextColor: i32,
}

/// The record of the game's input box `me` (an `InputBox*`).
pub fn input_box(me: isize) -> *mut EeWonInputBoxRec {
    (me as usize).wrapping_add(EE_WON_INPUT_BOX_AT) as *mut EeWonInputBoxRec
}

/// The offset of TextListItem's record ([`EeWonTextListItemRec`]) in a C++ `TextListItem` (after ListItem's).
pub const EE_WON_TEXT_LIST_ITEM_AT: usize = 32;

/// TextListItem's plain member (`class TextListItem : public ListItem, public EeWonTextListItemRec`): `mColor`, a
/// C `long` (32 bits on Windows).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonTextListItemRec {
    pub mColor: i32,
}

/// The record of the game's text list item `item` (a `TextListItem*`).
pub fn text_list_item(item: isize) -> *mut EeWonTextListItemRec {
    (item as usize).wrapping_add(EE_WON_TEXT_LIST_ITEM_AT) as *mut EeWonTextListItemRec
}

/// The offset of MenuItem's record ([`EeWonMenuItemRec`]) in a C++ `MenuItem` (after TextListItem's).
pub const EE_WON_MENU_ITEM_AT: usize = 64;

/// MenuItem's plain members (`class MenuItem : public TextListItem, public EeWonMenuItemRec`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonMenuItemRec {
    pub mMenuId: i32,
    pub mDisabled: bool,
}

/// The record of the game's menu item `item` (a `MenuItem*`).
pub fn menu_item(item: isize) -> *mut EeWonMenuItemRec {
    (item as usize).wrapping_add(EE_WON_MENU_ITEM_AT) as *mut EeWonMenuItemRec
}

/// The offset of ComponentListItem's record ([`EeWonCompListItemRec`]) in a C++ `ComponentListItem` (after
/// ListItem's).
pub const EE_WON_COMP_LIST_ITEM_AT: usize = 32;

/// ComponentListItem's plain member (`class ComponentListItem : public ListItem, public EeWonCompListItemRec`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonCompListItemRec {
    pub mIsSizable: bool,
}

/// The record of the game's component list item `item` (a `ComponentListItem*`).
pub(crate) fn comp_list_item(item: isize) -> *mut EeWonCompListItemRec {
    (item as usize).wrapping_add(EE_WON_COMP_LIST_ITEM_AT) as *mut EeWonCompListItemRec
}

/// The offset of ListArea's record ([`EeWonListAreaRec`]) in a C++ `ListArea` (after ScrollArea's).
pub const EE_WON_LIST_AREA_AT: usize = 120;

/// ListArea's plain members (`class ListArea : public ScrollArea, public EeWonListAreaRec`): the text colour and the
/// Rust list (an `EeWonList*`, untyped here so the record's header needs no FFI header; ListArea's forwards cast it).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeWonListAreaRec {
    pub mTextColor: i32,
    pub mRust: *mut std::ffi::c_void,
}

/// The record of the game's list `list` (a `ListArea*`).
pub fn list_area(list: isize) -> *mut EeWonListAreaRec {
    (list as usize).wrapping_add(EE_WON_LIST_AREA_AT) as *mut EeWonListAreaRec
}

/// The offset of TextArea's record ([`EeWonTextAreaRec`]) in a C++ `TextArea` (after ScrollArea's).
pub const EE_WON_TEXT_AREA_AT: usize = 120;

/// TextArea's plain colours (`class TextArea : public ScrollArea, public EeWonTextAreaRec`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonTextAreaRec {
    pub mTextColor: i32,
    pub mLinkColor: i32,
}

/// The record of the game's text area `area` (a `TextArea*`).
pub fn text_area(area: isize) -> *mut EeWonTextAreaRec {
    (area as usize).wrapping_add(EE_WON_TEXT_AREA_AT) as *mut EeWonTextAreaRec
}

/// The record of the background `bg` (a `Background*`, the game's or a driver world's: both base it on the record).
pub fn background(bg: isize) -> *mut EeWonBackgroundRec {
    (bg as usize).wrapping_add(EE_WON_BACKGROUND_AT) as *mut EeWonBackgroundRec
}
