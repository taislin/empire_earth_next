//! WONGUI's component objects' one outward call table (R6 WON round 21): every C++ call a Rust component object
//! makes (its base class's virtuals and fields, the component's services, the fonts and segments it holds, the
//! Graphics) is one op code of a single host function, `ee_won_guicpp_call` in `WONGUI/WindowManager.cpp` (GuiHost.cpp until R6 WON GUI round 43). As the lobby
//! logic's table (`lobbyhost`), an op is a run of C++ statements with no decision between them, so the host stays a
//! switch of short cases and the Rust keeps every branch and the call order.
//!
//! The pointers the ops take and return (segments, the Graphics, a draw operation) are opaque here: Rust only
//! passes them back. A segment Rust holds carries a reference (`SegHold`), given back with `SegRelease`.
//!
//! The base class's fields are read and written through `Get` / `Set` (`EeWonGuiField`): the base class's own code
//! (ScrollArea's clamp, the scroller) reads and changes them between the Rust object's statements, so the Rust
//! keeps no copy.

use std::ffi::c_void;

/// The host: `(component, op, a, b, c, d) -> result`. `component` is the C++ object the Rust one belongs to.
pub type EeWonGuiHostFn =
    Option<fn(component: *mut c_void, op: EeWonGuiOp, a: isize, b: isize, c: isize, d: isize) -> isize>;

/// A base class field the Rust object reads or writes (`Get` / `Set`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EeWonGuiField {
    /// `mScrollArea.width`.
    ScrollWidth = 0,
    /// `mScrollArea.height`.
    ScrollHeight,
    /// `mVertOffset`.
    VertOffset,
    /// `mHorzOffset`.
    HorzOffset,
    /// `mTotalWidth`.
    TotalWidth,
    /// `mTotalHeight`.
    TotalHeight,
    /// `mExtraHeight`.
    ExtraHeight,
    /// `mUserHasScrolled` (0 or 1).
    UserHasScrolled,
    /// `mUpScrollAmount`.
    UpScrollAmount,
    /// `mDownScrollAmount`.
    DownScrollAmount,
    /// `Width()` (read only).
    Width,
    /// `Height()` (read only).
    Height,
    /// `mScrollArea.x`.
    ScrollX,
    /// `mScrollArea.y`.
    ScrollY,
    /// `mLeftScrollAmount`.
    LeftScrollAmount,
    /// `mRightScrollAmount`.
    RightScrollAmount,
    /// `mLeftPad`.
    LeftPad,
    /// `mTopPad`.
    TopPad,
    /// `mRightPad`.
    RightPad,
    /// `mBottomPad`.
    BottomPad,
}

/// The cursor `SetParentCursor` sets on the parent.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonGuiCursor {
    /// NULL (the parent's own).
    None = 0,
    /// `Cursor::GetStandardCursor(StandardCursor_Hand)`.
    Hand = 1,
    /// `Cursor::GetStandardCursor(StandardCursor_IBeam)`.
    IBeam = 2,
    /// `Cursor::GetStandardCursor(StandardCursor_NorthSouthEastWest)`.
    NorthSouthEastWest = 3,
    /// `Cursor::GetStandardCursor(StandardCursor_EastWest)`.
    EastWest = 4,
    /// `Cursor::GetStandardCursor(StandardCursor_NorthSouth)`.
    NorthSouth = 5,
}

/// The `Cursor*` a host op's cursor names (GuiHost.cpp's CursorOf until R6 WON GUI round 36): the standard
/// table's cursor of its kind (cursorobj.rs), NULL for `None`, an unknown value or a kind never set.
pub(crate) fn ee_won_gui_cursor(cursor: isize) -> isize {
    standard_cursor_kind(cursor).map_or(0, crate::cursorobj::ee_won_cursor_standard)
}

/// The StandardCursor a host op's cursor is (None for `None` and unknown values).
fn standard_cursor_kind(cursor: isize) -> Option<i32> {
    use crate::guienum::EeWonGuiStandardCursor as S;
    let kind = match cursor {
        x if x == EeWonGuiCursor::Hand as isize => S::StandardCursor_Hand,
        x if x == EeWonGuiCursor::IBeam as isize => S::StandardCursor_IBeam,
        x if x == EeWonGuiCursor::NorthSouthEastWest as isize => S::StandardCursor_NorthSouthEastWest,
        x if x == EeWonGuiCursor::EastWest as isize => S::StandardCursor_EastWest,
        x if x == EeWonGuiCursor::NorthSouth as isize => S::StandardCursor_NorthSouth,
        _ => return None,
    };
    Some(kind as i32)
}

/// The op codes. `a`..`d` are integers or pointers as each says.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonGuiOp {
    // ---- the base class (a ScrollArea for the text area)
    /// the field `a` (`EeWonGuiField`).
    Get = 1,
    /// the field `a` = `b`.
    Set,
    /// `ScrollArea::Virtual08()` (it calls the virtual AdjustPosition back).
    BaseSizeChanged,
    /// `ScrollArea::AdjustPosition(a != 0)`.
    BaseAdjustPosition,
    /// `ScrollArea::NotifyRootVisibility(a != 0)`.
    BaseNotifyRootVisibility,
    /// `ScrollArea::MouseDown(a, b, c)`.
    BaseMouseDown,
    /// `ScrollArea::MouseUp(a, b, c)`.
    BaseMouseUp,
    /// `ScrollArea::MouseExit()`.
    BaseMouseExit,
    /// `ScrollArea::MouseMove(a, b)`.
    BaseMouseMove,
    /// `ScrollArea::MouseEnter(a, b)`.
    BaseMouseEnter,
    /// `ScrollArea::MouseDrag(a, b)`.
    BaseMouseDrag,
    /// `ScrollArea::KeyDown(a)` (0 or 1).
    BaseKeyDown,
    /// `ScrollArea::KeyChar(a)` (0 or 1).
    BaseKeyChar,
    /// `ScrollTranslate(*a, *b)` (`a`, `b` point at i32s).
    ScrollTranslate,
    /// `Component::GotFocus()` (the input box's base).
    BaseGotFocus = 20,
    /// `Component::LostFocus()`.
    BaseLostFocus,
    /// `Component::Paint(*a)` (`a` the Graphics).
    BasePaint,
    // ---- the component
    /// `Invalidate()`.
    Invalidate = 30,
    /// `RequestTimer(a != 0)`.
    RequestTimer,
    /// `RequestFocus()`.
    RequestFocus,
    /// `GetMousePos(*a, *b)` (`a`, `b` point at i32s).
    GetMousePos,
    /// `GetKeyMod()`.
    KeyMod,
    /// `mParent->SetCursor(a)` (`EeWonGuiCursor`).
    SetParentCursor,
    /// the selection colours into `*a` (an `EeWonSelColor`).
    SelColor,
    /// `mLinkParam = a->GetLinkParam(); DeliverEvent(new TextLinkActivatedEvent(this, a), false)`.
    LinkActivated,
    /// the copied text (a GUIString the C++ object keeps) `.append(a->mText, b, c)`.
    SelTextAppend,
    /// the copied text `.append("\r\n")`.
    SelTextBreak,
    /// `Clipboard::Set(copied text)`, then the copied text emptied.
    SelTextCopy,
    /// `SetSize(a, b)`.
    SetSize = 45,
    /// `SetDefaultCursor(a)` (`EeWonGuiCursor`).
    SetDefaultCursor,
    /// `FireEvent(a, false)` (`EeWonGuiEvent`).
    FireEvent,
    /// `Clipboard::Set(text)`, the text `b` units (u32) at `a`.
    ClipboardSet,
    /// `Clipboard::Get()`'s units appended to the Rust buffer `a` with `ee_won_gui_sink_units`.
    ClipboardTake,
    // ---- a segment (`a` = its C++ object)
    /// `a->AddRef()`.
    SegHold = 60,
    /// `a->Release()`.
    SegRelease,
    /// `a->mLineBreak` (0 or 1).
    SegLineBreak,
    /// `a->GetLength()`.
    SegLength,
    /// `a->CalcDimensions()`'s measures into `*b` (three i32s: the text's width, the font's height and ascent).
    SegMeasure,
    /// `a->mFont->GetStringWidth(a->mText, b, c)`.
    SegStringWidth,
    /// `a->mFont->GetCharacterWidth(a->mText[b])`.
    SegCharWidth,
    /// `a`'s text units appended to the Rust buffer `b` with `ee_won_gui_sink_units`.
    SegTextTake,
    /// `a->IsLink()` (0 or 1).
    SegIsLink,
    /// `a->Pressed()`.
    SegPressed,
    /// `a->Released()` (0 or 1).
    SegReleased,
    /// `a->mColor`.
    SegColor,
    // ---- the Graphics
    /// executes the draw operation `*b` (an `EeWonDrawOp`) on the Graphics `a`, its font and string slots the
    /// segment `c`'s font and text (none when `c` is 0).
    Draw = 90,
    // ---- the input box (its font, icon, filter and the texts the C++ keeps for its readers)
    /// `mFont->GetHeight()`.
    FontHeight = 100,
    /// `mFont->GetCharacterWidth(a)`.
    FontCharWidth,
    /// `mFont->GetStringWidth(mText, a, b)` (both cast to unsigned short).
    TextWidth,
    /// `mFont->GetStringWidth(mText)`.
    TextWidthAll,
    /// `mFont->GetCharacterWidth(mText[a])`.
    TextCharWidth,
    /// `mFont->GetStringWidth(GUIString("M"))`.
    FontStringM,
    /// the C++ copy of a text (`a`: 0 the shown text `mText`, 1 the real one `GetText()`) = the `c` units (u32)
    /// at `b`.
    TextStore,
    /// `mInputFilter(this, s)` over the string `s` of the `b` units (u32) at `a`: 2 without a filter, else the
    /// filter's answer (0 or 1) with `s` after it appended to the Rust buffer `c`.
    Filter,
    /// `mIcon->mWidth`, or -1 without an icon.
    IconWidth,
    /// the C++ members of the paint into `*a` (an `EeWonInputPaint`: the disabled look, the icon and its height,
    /// the focus, the text colours, the font's height, the selection colours).
    PaintInputs,
    // ---- the label (its wrapped text and background)
    /// `mWrappedText->SetMaxWidth(a)`.
    WrapSetMaxWidth = 130,
    /// `mWrappedText->SetCentered(a != 0)`.
    WrapSetCentered,
    /// `mWrappedText->SetWrap(a != 0)`.
    WrapSetWrap,
    /// `mWrappedText->GetWidth()`.
    WrapWidth,
    /// `mWrappedText->GetHeight()`.
    WrapHeight,
    /// `mBackground.Paint(*a, 0, 0, b, c)`.
    PaintBackground,
    // ---- a container's children and events (`a` a child `Component*`, a `Button*` or a `ComponentEvent*`)
    /// `a->SetEnabled(b != 0)`.
    ChildSetEnabled = 150,
    /// `a->SetVisible(b != 0)`.
    ChildSetVisible,
    /// `a->SetPosSize(r.x, r.y, r.w, r.h)` with `r` the `EeWonRect4` at `b`.
    ChildSetPosSize,
    /// `a->IsVisible()` (0 or 1).
    ChildIsVisible,
    /// `a->Width()` (multiobj, splitobj; the others read compmem's block).
    ChildWidth,
    /// `a->Height()` (splitobj; the others read compmem's block).
    ChildHeight,
    /// `a->Left()` (multiobj, splitobj; the others read compmem's block).
    ChildLeft,
    /// `a->Top()` (splitobj; the others read compmem's block).
    ChildTop,
    /// `a->AddRef()` (a `SmartPtr` the Rust object keeps).
    ChildHold,
    /// `a->Release()`.
    ChildRelease,
    /// `a->ComponentFlagSet(b)` (0 or 1).
    ChildFlagSet,
    /// `a->SetComponentFlags(b, c != 0)`.
    ChildSetFlags,
    /// `a->GetDefaultCursor() != NULL` (0 or 1).
    ChildHasDefaultCursor,
    /// `a->SetDefaultCursor(b)` (`EeWonGuiCursor`).
    ChildSetDefaultCursor,
    /// `a->GetMouseChild()`.
    ChildMouseChild,
    /// `AddChild(a)`.
    AddChild,
    /// `mMouseChild`.
    MouseChild,
    /// `a->mControlId` (a button).
    ButtonControlId,
    /// `a->mControlId = b`.
    ButtonSetControlId,
    /// `a->SetCheck(b != 0, false)`.
    ButtonSetCheck,
    /// `a->IsChecked()` (0 or 1).
    ButtonIsChecked,
    /// a new `Component` laid over the container `a` (`Fn2F6140(c, 3, a, 0, 0, 0, 0, 0)`) and added to it
    /// (`AddChildEx(c, 0)`), the creator's reference gone (the container holds it).
    NewDragComponent,
    /// a new `Component` sized `a` x `a`, with the creator's reference (given back with `ChildRelease`).
    NewSizedComponent,
    /// `a->mType == ComponentEvent_ButtonPressed` (0 or 1).
    EventIsButtonPress,
    /// `a->GetControlId()`.
    EventControlId,
    /// `dynamic_cast<Button*>(a->mComponent)`.
    EventButton,
    /// `Container::HandleComponentEvent(a)`.
    BaseHandleEvent,
    // ---- a list (the C++ object's own virtuals, its scroll area and the item tool tip)
    /// `AdjustPosition(a != 0)` (virtual: a subclass's override).
    VirtAdjustPosition = 190,
    /// `Sort()` (virtual; 0 or 1).
    VirtSort,
    /// `NotifyMouseItemGone()` (virtual).
    VirtNotifyMouseItemGone,
    /// `ListSelChangedHook()` (virtual).
    VirtListSelChangedHook,
    /// `SetVertOffset(a)`.
    SetVertOffset,
    /// `OnBottom()` (0 or 1).
    OnBottom,
    /// `if (mFocusChild != NULL) { mFocusChild->LostFocus(); mFocusChild = NULL; }`.
    FocusChildLost,
    /// `GetRoot()->GetKeyMod()`.
    RootKeyMod,
    /// `SetCursor(GetDefaultCursor())`.
    SetCursorDefault,
    /// `GetViewport()`.
    GetViewport,
    /// the root's mouse point outside the list (`SetListFlags`: a window, a parent, and not `Contains`; 0 or 1).
    PointerOutside,
    /// `DeliverEvent(new ListItemClickedEvent(this, a, button, CheckDoubleClick(button), up, x, y), false)` with
    /// the `EeWonItemClick` at `b`.
    DeliverItemClicked,
    /// the item tool tip made when there is none, then `DoTip(a)`.
    TipShow,
    /// `if (mItemToolTip != NULL) mItemToolTip->DoTip(NULL)`.
    TipHide,
    /// `if (mItemToolTip != NULL) mItemToolTip->EndTip()`.
    TipEnd,
    /// `std::sort` of the `b` items at `a` with `LineSortPred(this, GetSortFunc(), c)`.
    SortItems,
    /// `std::lower_bound` of the item `c` in the `b` sorted items at `a` with `LineSortPred(this, GetSortFunc(), d)`.
    LowerBound,
    /// `LineSortPred(this, GetSortFunc(), c)(a, b)` (0 or 1).
    Less,
    // ---- a list item (`a` a `ListItem*`)
    /// `a->mTop`.
    ItemTop = 220,
    /// `a->mTop = b`.
    ItemSetTop,
    /// `a->mHeight`.
    ItemHeight,
    /// `a->mHeight = b`.
    ItemSetHeight,
    /// `a->mWidth`.
    ItemWidth,
    /// `a->mSelected` (0 or 1).
    ItemSelected,
    /// `a->mSelected = b != 0`.
    ItemSetSelected,
    /// `a->mSelectable` (0 or 1).
    ItemSelectable,
    /// `a->SetPos(0, b)`.
    ItemSetPos,
    /// `a->Contains(b, c)` (0 or 1).
    ItemContains,
    /// `a->CanSelect(this, b, c)` (0 or 1).
    ItemCanSelect,
    /// `a->CalcDimensions(this)`.
    ItemCalcDimensions,
    /// `a->SetViewport(this, b)` (`b` a `Container*` or NULL).
    ItemSetViewport,
    /// `a->Paint(*b, this)`.
    ItemPaint,
    /// `a->MouseEnter(this, b, c)`.
    ItemMouseEnter,
    /// `a->MouseExit(this)`.
    ItemMouseExit,
    /// `a->MouseMove(this, b, c)`.
    ItemMouseMove,
    /// `a->MouseDrag(this, b, c)`.
    ItemMouseDrag,
    /// `a->MouseDown(this, b, c, d)`.
    ItemMouseDown,
    /// `a->MouseUp(this, b, c, d)`.
    ItemMouseUp,
    /// `a->AddRef()` (the list's `SmartPtr`).
    ItemHold,
    /// `a->Release()`.
    ItemRelease,
    // ---- the multi-column list, its rows and header (`multiobj`)
    /// `a->Compare(b, this)` (a cell's own order).
    ItemCompare = 250,
    /// `((ListArea::SortFunc)a)(this, b, c)` (a column's sort function).
    CallSortFunc,
    /// `a->mWidth = b`.
    ItemSetWidth,
    /// `SetCursor(a)` (`EeWonGuiCursor`).
    SetCursor,
    /// `mCurrentCursor.get() == a` (`EeWonGuiCursor`; 0 or 1).
    CursorIs,
    /// `GetSelColor().GetBackgroundColor(*a)` (`a` the Graphics).
    SelBackground,
    /// a column's viewport: `v = new ScrollAreaViewport(this)` held by the column (`AddRef`), then
    /// `GetViewport()->AddChild(v)`; returns `v` (given back with `ChildRelease`).
    NewColumnViewport,
    /// `a->SetPos(b, c)`.
    ChildSetPos,
    /// `((MultiListHeader*)a)->NotifyColumnChange()`.
    HeaderNotify,
    /// `((MultiListHeader*)a)->SetSortColumn(b, c)`.
    HeaderSetSortColumn,
    /// `((MultiListItem*)a)->GetItem(b)`.
    RowCell,
    /// `((MultiListItem*)a)->SetItem(b, c)`.
    RowSetCell,
    /// `((MultiListArea*)a)->mMulti` (the Rust multi-column list of a header's list).
    MultiOf,
    /// `RemoveChild(a)`.
    RemoveChild,
    /// `a->mControlId` (multiobj; the others read compmem's block).
    ChildControlId,
    /// `a->mControlId = b`.
    ChildSetControlId,
    /// `a->Right()`.
    ChildRight,
    /// `a->GetDesiredSize(b[0], b[1])` (`b` points at two i32s).
    ChildDesiredSize,
    /// the event `a`'s component's ancestor whose parent is this container (`child = a->mComponent`, climbed while
    /// its parent is neither this nor NULL); 0 when the climb ends at NULL.
    EventChildUnder,
    // ---- the tree list and its rows (`treeobj`)
    /// `((TreeItem*)a)->mNode` (a row's Rust object).
    NodeOf = 280,
    /// a new `TreeItem` with the creator's reference (`AddRef`; given back with `ItemRelease`).
    NewTreeItem,
    /// `a->mSelectable = b != 0`.
    ItemSetSelectable,
    /// `a->SetPos(b, c)`.
    ItemSetPosXY,
    /// `a->mType` (a `ComponentEvent*`).
    EventType,
    /// `a->mComponent->mControlId`.
    EventCompControlId,
    /// `a->mComponent->Top()`.
    EventComponentTop,
    /// `CheckDoubleClick(a)` (0 or 1).
    CheckDoubleClick,
    /// `DeliverEvent(new TreeItemOpenedEvent(this, a), false)`.
    DeliverTreeOpened,
    // ---- the popup menu (`menuobj`; a submenu is a `PopupMenu*`)
    /// `GetRoot()->ClosePopup(a)`.
    ClosePopup = 300,
    /// `a->mComponent` (a `ComponentEvent*`).
    EventComponent,
    /// `a->GetSelItem()` (a submenu).
    MenuSelItem,
    /// `a->SetSelItem(b)` (a submenu; the event fired).
    MenuSetSelAt,
    /// `dynamic_cast<MenuItem*>(a)` (`a` a `ListItem*` or NULL).
    MenuItemOf,
    /// `a->mSubMenu.get()` (a `MenuItem*`).
    MenuItemSub,
    /// `a->mDisabled` (0 or 1).
    MenuItemDisabled,
    /// `ScrollUntranslate(*a, *b)` (`a`, `b` point at i32s).
    ScrollUntranslate,
    /// `LocalToRoot(*a, *b)` (`a`, `b` point at i32s).
    LocalToRoot,
    /// `a->Reset()` (a submenu).
    MenuReset,
    /// `GetRoot()->QueueEvent(new DoPopupEvent(PopupParams(a, d, this, b[0], b[1])))` with the avoided rectangle the
    /// `EeWonRect4` at `c` (`b` points at two i32s).
    QueueSubMenu,
    /// `LocalToRoot(a, b)`, then the root's `QueueEvent(new MouseEvent(InputEvent_MouseUp, a, b, GetKeyMod(), c))`.
    QueueMouseUp,
    /// `a->TryKeyDown(b)` (a submenu; 0 or 1).
    MenuTryKeyDown,
    // ---- the scroll bar (`barobj`; a part is a `Component*`)
    /// `a->SetSize(b, c)`.
    ChildSetSize = 320,
    /// `a->Invalidate()`.
    ChildInvalidate,
    /// `a->mParent == this` (0 or 1).
    ChildIsMine,
    /// `IsDisabled()` (0 or 1).
    IsDisabled,
    /// `new Button` (no reference: the caller holds it with `ChildHold`).
    NewButton,
    /// `((Button*)a)->SetButtonFlags(b, c != 0)`.
    ButtonSetFlags,
    /// `Container::AddedToParent()`.
    BaseAddedToParent,
    /// `Component::SetEnabled(a != 0)`.
    BaseSetEnabled,
    // ---- the scroller (`scrollerobj`; `a` the scroll area, a `ScrollArea*`, or a bar, a `Scrollbar*`)
    /// `((Scrollbar*)a)->mRust` (a bar's Rust object).
    BarOf = 340,
    /// `a->AddListener(new ComponentListenerComp(this))`.
    ListenTo,
    /// the area `a`'s field `b` (`EeWonGuiField`).
    AreaGet,
    /// the area `a`'s field `b` = `c`.
    AreaSet,
    /// `a->AdjustPosition(b != 0)` (virtual).
    AreaAdjustPosition,
    /// `a->RequestFocus()`.
    AreaRequestFocus,
    /// `a->MouseWheel(b)` (virtual; 0 or 1).
    AreaMouseWheel,
    /// `a->SetScroller(this)`.
    AreaSetScroller,
    /// `mFocusChild != NULL` (0 or 1).
    HasFocusChild,
    /// `Container::MouseWheel(a)` (0 or 1).
    BaseMouseWheel,
    /// `Component::HandleComponentEvent(a)`.
    ComponentHandleEvent,
    /// `Virtual08()` (virtual: a subclass's layout).
    VirtSizeChanged,
    /// `NotifyScrollChange(a != 0)` (virtual).
    VirtNotifyScrollChange,
    // ---- the scroll area (`paneobj`; `a` a `Scroller*` where it says)
    /// `((Scroller*)a)->NotifyScrollChange(b != 0)` (virtual).
    ScrollerNotify = 360,
    /// `((Scroller*)a)->SetScrollArea(this)`.
    ScrollerSetArea,
    /// `dynamic_cast<ScrollbarScroller*>((Scroller*)a)` (NULL for NULL).
    ScrollerAsBars,
    /// `new ScrollbarScroller` (no reference: the original's scroll area borrowed it).
    NewScrollbarScroller,
    /// `((ScrollbarScroller*)a)->SetScrollbar((Scrollbar*)b)`.
    ScrollerSetScrollbar,
    /// `ScrollSizeChanged()` (virtual).
    VirtScrollSizeChanged,
    /// `ScrollPaint(*a)` (virtual; `a` the Graphics).
    VirtScrollPaint,
    /// `Container::Paint(*a)`.
    ContainerPaint,
    /// `mBackground.Paint(*a, 0, 0, Width(), Height(), b, c)`.
    PaneBackground,
    // ---- the container (`ctobj`; `a` a `Component*` where it says, this container's own one included)
    /// `Component::X(...)` on this container (`a` an `EeWonCtVirt`, `b`, `c` its arguments; 0 or 1 where it answers).
    CtBase = 400,
    /// `a->X(...)` (virtual: `b` an `EeWonCtVirt`, `c`, `d` its arguments; 0 or 1 where it answers).
    CtChild,
    /// `a->MouseDown(b, c, d)`.
    CtChildMouseDown,
    /// `a->MouseUp(b, c, d)`.
    CtChildMouseUp,
    /// `mParent->X(this)` (`a` an `EeWonCtVirt`: SetFocusChild, AddTimerChild, ChildInvalidated, or SetCursor of the
    /// `Cursor*` `b`; 0 or 1 where it answers).
    CtParentCall,
    /// this container's own virtual (`a` an `EeWonCtVirt`: FindChildAt(b, c), SetCursor(b), TabFocus(b, c),
    /// RemoveChild(b), MouseMove(b, c); the answer where it has one).
    CtVirt,
    /// `a->mParent->RemoveChild(a)`.
    CtDetach,
    /// `a->mParent = b != 0 ? this : NULL`.
    CtSetParent,
    /// `a->mFocusId = b`.
    CtSetFocusId,
    /// `a->mInvalidState = b`.
    CtSetInvalidState,
    /// `mTimerFlags = a`.
    CtSetTimerFlags,
    /// `GetRootContainer()->AddBG((BackgroundGrabber*)a)`.
    CtAddBG,
    /// the child layout: `a` 0 `ExecuteInstructions(this)`, 1 `RemoveComponent(b)`, 2 `Clear()`, 3 the manager
    /// destroyed.
    CtLayout,
    /// `((Cursor*)a)->AddRef()` (the current cursor's `SmartPtr`).
    CtCursorHold,
    /// `((Cursor*)a)->Release()`.
    CtCursorRelease,
    /// `((Graphics*)a)->mColorScheme = (ColorScheme*)b`.
    CtSetScheme,
    // the container's pure reads
    /// `a->mComponentBits` (the Rust reads compmem's block: only the drivers' original statements send it).
    CtBits = 430,
    /// `a->mParent` (the Rust reads compmem's block: only the drivers' original statements send it).
    CtParentOf,
    /// `a->mTimerFlags` (the Rust reads compmem's block: only the drivers' original statements send it).
    CtTimerFlags,
    /// `a->mInvalidState` (the Rust reads compmem's block: only the drivers' original statements send it).
    CtInvalidState,
    /// `a->mFocusId` (the Rust reads compmem's block: only the drivers' original statements send it).
    CtFocusId,
    /// `a->Contains(b, c)` (0 or 1) (the Rust reads compmem's block: only the drivers' original statements send it).
    CtContains,
    /// `a->Intersects((Component*)b)` (0 or 1) (the Rust reads compmem's block: only the drivers' original statements send it).
    CtIntersects,
    /// `a->GetGrabBG()`.
    CtGrabBG,
    /// `a->GetOwnColorScheme()`.
    CtOwnScheme,
    /// `((Graphics*)a)->mColorScheme`.
    CtScheme,
    /// `GetRootContainer()` (as a `Component*`).
    CtRoot,
    /// `GetRoot()->mManager->mFocusWindow == GetRoot()` (0 or 1).
    CtRootFocused,
    /// `GetRoot()->mMouseIsInClientArea` (0 or 1).
    CtMouseInClient,
    /// `GetDefaultCursor()`.
    CtDefaultCursor,
    /// `WantFocus()` (0 or 1).
    CtWantFocus,
    /// `a->GetNextSibling(b != 0, c != 0)`.
    CtNextSibling,
    /// `dynamic_cast<Container*>(a)`'s Rust container (`EeWonContainer*`; 0 when `a` is no container).
    CtContainerOf,
    /// `((ScrollArea*)a)->IsRectVisible(*(WONRectangle*)b)` (0 or 1).
    VpAreaRectVisible,
    // ---- the dialog (`dialogobj`)
    /// `Button::SetDialogDefaultButton((Button*)b)` when `a`, else `Button::UnSetDialogDefaultButton((Button*)b)`.
    DlgDefaultButton = 460,
    /// `mParent->BringToTop(this)`.
    DlgBringToTop,
    /// `InvalidateRect(*(WONRectangle*)a)` (virtual; it may move the rectangle).
    DlgInvalidateRect,
    /// `GetRoot()->EndDialog(a, (Component*)b)`.
    DlgEndDialog,
    /// `((Button*)a)->Fn2F3440()` (the click).
    DlgClick,
    /// `GetRoot()->mManager->mModalComponent == this` (0 or 1; a pure read).
    DlgIsModal,
    /// `((Button*)a)->IsDefaultButton()` (0 or 1; a pure read).
    DlgIsDefault,
    /// `((Button*)a->mComponent)->mButtonFlags` (a `ComponentEvent*`; a pure read).
    DlgEventButtonFlags,
    // ---- the tab control and its bar (`tabobj`)
    /// `((Button*)a)->GetText() == *(const GUIString*)b` (0 or 1; a pure read).
    TabTextIs = 480,
    /// `AddLayoutPoint((LayoutPoint*)a)`.
    TabAddLayoutPoint,
    // ---- the combo box (`comboobj`; the parts are its C++ members: `mEdit`, `mButton`, `mListBox`, `mListArea`)
    /// the part `a` (0 the input box, 1 the button, 2 the list box, 3 the list area) as a `Component*` (a pure read).
    ComboPart = 490,
    /// `mListArea->InsertString(*(const GUIString*)a, b)` (the item).
    ComboInsertString,
    /// `mListArea->InsertItem((TextListItem*)a, b)`.
    ComboInsertItem,
    /// `SmartPtr<TextListItem> held = (TextListItem*)a;` (taken and released).
    ComboDropItem,
    /// `mListArea->DeleteItem(a)`.
    ComboDeleteItem,
    /// `mListArea->RefreshItem((TextListItem*)a)`.
    ComboRefreshItem,
    /// `mListArea->Clear(true)`.
    ComboListClear,
    /// `mListArea->GetSelItem()`.
    ComboSelItem,
    /// `mListArea->GetItemPos((ListItem*)a)`.
    ComboItemPos,
    /// `mListArea->SetSelItem(a, b != 0)`.
    ComboSetSel,
    /// `mListBox = (Scroller*)a`.
    ComboSetListBox,
    /// `((Scroller*)a)->GetScrollArea()` as a `Component*`.
    ComboBoxArea,
    /// `mListArea->SetScroller(mListBox)`.
    ComboSetScroller,
    /// `mListArea->SetListFlags(a, b != 0)`.
    ComboSetListFlags,
    /// the list area's `a`: 0 `GetRightPad()`, 1 `GetLeftPad()`, 2 `GetTotalWidth()`, 3 `GetTotalHeight()`.
    ComboListMetric,
    /// `mEdit->SetText(GUIString(""), a != 0)`.
    ComboEditClear,
    /// `mEdit->SetText(((TextListItem*)a)->mText, true)`.
    ComboEditItemText,
    /// `mEdit->SetText(*(const GUIString*)a, b != 0)`.
    ComboEditSetText,
    /// `mEdit->SetText(mUndoStr, true)`.
    ComboEditUndo,
    /// `mUndoStr = mEdit->GetText()`.
    ComboUndoSave,
    /// `mEdit->SelectRange(a, b)`.
    ComboEditSelect,
    /// `mEdit->SetAllowSelection(a != 0)`.
    ComboEditAllowSelection,
    /// `((TextListItem*)a)->mWidth`.
    ComboItemWidth,
    /// `((TextListItem*)a)->mText.length()`.
    ComboItemTextLength,
    /// `DeliverEvent(new ComboSelChangedEvent(this, (TextListItem*)a, b != 0), false)`.
    ComboDeliverSel,
    /// `mListArea->GetNumItems()`.
    ComboItemCount,
    /// `mListArea->GetItem(a)`.
    ComboItemAt,
    /// `((TextListItem*)a)->mText == *(const GUIString*)b`, or the input box's text when `b` is 0 (0 or 1).
    ComboItemTextIs,
    /// the list box opened as a popup below the combo box (`GetRoot()->OpenPopup(PopupParams(...))`).
    ComboOpenPopup,
    /// `mListArea->EnsureVisible((ListItem*)a)`.
    ComboEnsureVisible,
    /// `((ListItemClickedEvent*)a)->mButton`.
    ComboEventButton,
    /// `Relayout()`.
    ComboRelayout,
    /// `mListBox->AddListener(NULL)`.
    ComboUnlisten,
    // ---- the root container (`rootobj`; its window is the C++ member `mWindow`)
    /// `((Cursor*)a)->GetComponent(*(int*)b, *(int*)c)` (the cursor's component and hot spot; a pure read).
    RootCursorComponent = 530,
    /// `mWindow->mIsOneComponentWindow` (0 or 1; a pure read).
    RootOneComponentWindow,
    /// `mWindow->mMouseX`, `mMouseY` into `*(int*)a`, `*(int*)b` (a pure read).
    RootWindowMouse,
    /// `mWindow->GetRect(*(WONRectangle*)a, false)` (a pure read).
    RootWindowRect,
    /// `mWindow->SetPosSize(a, b, -1, -1)`.
    RootWindowSetPos,
    /// `a->GetMouseChild()` (virtual; a pure read).
    RootMouseChildOf,
    /// `GetColorScheme()` (a pure read).
    RootScheme,
    /// the grabber `a`'s drawing state into `*(EeWonRootGrab*)b` (a pure read).
    RootGrabberRead,
    /// `((BackgroundGrabber*)a)->Clear()`.
    RootGrabberClear,
    /// `((BackgroundGrabber*)a)->Clear(); a->mBGImage = NULL;`.
    RootGrabberDrop,
    /// `((NativeImage*)a)->AddRef()` (an image the background map holds).
    RootImageHold,
    /// `((NativeImage*)a)->Release()`.
    RootImageRelease,
    /// `((NativeImage*)a)->mWidth`, `mHeight` into `*(int*)b`, `*(int*)c` (a pure read).
    RootImageSize,
    /// `((Graphics*)a)->DrawImage((NativeImage*)b, q[0], .., q[5])` with `q` the six ints at `c` (x, y, source x,
    /// source y, width, height).
    RootDrawImage,
    /// `a->EnsureOnTopOf((Component*)b)` (the parent's `EnsureOnTopOf(b, a)`).
    RootEnsureOnTop,
    // ---- the button (`btnobj`; its click sound is the C++ member `mClickSound`)
    /// `dynamic_cast<Button*>(a)`'s Rust button (`EeWonButton*`; 0 when `a` is no button or NULL; a pure read).
    BtnOf = 550,
    /// `HandleActivate()` (virtual; 0 or 1).
    BtnHandleActivate,
    /// `SetTextHook(*(const GUIString*)a)` (virtual).
    BtnSetTextHook,
    /// `mClickSound.get() != NULL` (0 or 1; a pure read).
    BtnHasClickSound,
    /// `mClickSound->Play()`.
    BtnPlayClick,
    // ---- the child layouts (`layoutobj`; a component is a `Component*`, an instruction a
    // `ChildLayoutInstructionBase*`; the reads are `ChildLeft` .. `ChildHeight`, the moves `ChildSetPos`,
    // `ChildSetPosSize` and `ChildSetSize`, a layout point's reference `ChildHold` / `ChildRelease`)
    /// `a->mParent` (a `Component*`; a pure read) (the Rust reads compmem's block: only the drivers' original statements send it).
    LayParentOf = 560,
    /// `a->SetSizeAtLeast(b, c)`.
    LaySetSizeAtLeast,
    /// `a->AddRef()` (an instruction: the manager's `SmartPtr`).
    LayHold,
    /// `a->Release()` (an instruction; the last one deletes it, and its Rust object with it).
    LayRelease,
    // ---- the window (`winobj`; the receiver is the `Window*`, a window argument a `Window*`, a rectangle a
    // `WONRectangle*` the C++ fills)
    /// `WONTickCount()`.
    WinTick = 570,
    /// a root container method (`a` an `EeWonWinRoot`; `b`, `c`, `d` its arguments).
    WinRoot,
    /// one of the window's platform virtuals (`a` an `EeWonWinPlat`, `b` its argument).
    WinPlat,
    /// `SetPosSize(a, b, c, d)` (virtual).
    WinSetPosSize,
    /// `((Window*)a)->GetRect(*(WONRectangle*)b, c != 0)` (virtual).
    WinGetRect,
    /// `((Window*)a)->PlatformIsVisible()` (virtual; 0 or 1).
    WinIsVisible,
    /// `mManager->GetScreenRect(*(WONRectangle*)a)`.
    WinScreenRect,
    /// `mManager->AddWindow(this)`.
    WinAddToManager,
    /// CheckResize's image: a new offscreen image `a` x `b` with the old one drawn into it.
    WinNewOffscreen,
    /// `QueueEvent(new InputEvent(InputEvent_WindowClose))`.
    WinQueueClose,
    /// `((Window*)a)->CanClose()` (a child window; 0 or 1).
    WinCanClose,
    /// the allow-close function's answer (1 when there is none).
    WinAllowClose,
    /// the parent `a`'s child set: this window inserted (`b != 0`) or erased.
    WinChildSet,
    /// `Cursor::GetStandardCursor(StandardCursor_Arrow)`.
    WinStdArrow,
    /// `((Cursor*)a)->GetNative()`.
    WinCursorNative,
    // ---- the window manager (`wmobj`; the receiver is the `WindowManager*`, a component a `Component*`, a window
    // a `Window*`, a rectangle a `WONRectangle*`)
    /// `WONTickCount()`.
    WmTick = 590,
    /// a component's method (`a` an `EeWonWmComp`, `b` the component; `c`, `d` its arguments).
    WmComp,
    /// a window's method (`a` an `EeWonWmWin`, `b` the window; `c`, `d` its arguments).
    WmWin,
    /// `GetScreenRect(*(WONRectangle*)a)` (virtual).
    WmScreenRect,
    /// DoPopup's new popup window: `CreateNativeWindow()` held once (the Rust's reference), one-component, style
    /// 0x20, parent `a`, a popup, created at `*(WONRectangle*)b`.
    WmNewPopupWindow,
    /// `GetNextEvent()` (virtual).
    WmNextEvent,
    /// `AddRef()` on the manager.
    WmSelfHold,
    /// `Release()` on the manager.
    WmSelfRelease,
    /// not made since round 34 (the window set is the Rust manager's, `wmloop`); the number stays taken
    WmWindowAt,
    /// a cache's reference: `b` (an `EeWonWmRefKind` `a`) held (`c != 0`) or given back.
    WmRef,
    /// `mImageDecoder.Decode((DisplayContext*)a, path b of c bytes)` (a `NativeImage*` with one reference, or 0).
    WmDecode,
    /// `mImageDecoder.DecodeRaw(path a of b bytes)` (a `RawImage*` with one reference, or 0).
    WmDecodeRaw,
    /// `new DelayLoadImage(path a of b bytes, its width, its height)` with one reference, or 0 when the file's
    /// attributes cannot be read.
    WmDelayImage,
    /// `mDefaultWindow->GetFont(FontDescriptor("Tahoma", 0, 8))` (a `Font*` with one reference).
    WmDefaultWindowFont,
    /// a window event's field or method (`a` an `EeWonWmEvent`, `b` the `WindowEventBase*`; `c`, `d` its
    /// arguments; R6 WON round 34, `wmloop`).
    WmEvent = 604,
    /// the screen resolution hooks (virtual): `a` 0 `GetScreenResolutionHook(*(int*)b, *(int*)c)`, 1
    /// `SetScreenResolutionHook(b, c)`.
    WmResolution,
    /// `Signal()` (virtual; any thread: PostEvent's wake-up).
    WmSignal,
    // ---- the skins' button subclasses (R6 WON round 35: `msbtnobj`, the receiver the `MSButtonBase*`; the wrapped
    // text's calls are the label's `Wrap*` ops on `mText`, its paint the `Draw` op's text slot)
    /// a button's or component's method (`a` an `EeWonSkinBtn`; `b`, `c` its arguments).
    SkinBtn = 607,
    /// the check box's or radio button's painter function on the Graphics `a` (`b` an `EeWonMsBox`):
    /// `MSCheckbox::CheckboxPainter(*(Graphics*)a, this)` / `MSRadioButton::RadioPainter`.
    SkinBoxPainter,
    // ---- the WON skin's button (`wonbtnobj`; the receiver the `WONButton*`)
    /// a wrapped text's method (`a` an `EeWonWbText`, `b` the `WrappedText*`, `c` its argument).
    WbText,
    /// an image's method (`a` an `EeWonWbImage`, `b` the `Image*`).
    WbImage,
    /// a font's (`a` an `EeWonWbFont`, `b` the `Font*`).
    WbFont,
    /// `Button::CopyAttributes((Button*)a)`.
    WbBaseCopy,
    // ---- the skins' layouts (R6 WON round 37: `skinlay`; the receiver the composite control as a `Component*`)
    /// a layout's call (`a` an `EeWonSkinLay`; `b`, `c`, `d` its arguments).
    SkinLay = 620,
    // ---- the background grabber (`grabobj`; the receiver the C++ `BackgroundGrabber*`)
    /// a grabber's call out (`a` an `EeWonGrab`; `b`, `c`, `d` its arguments).
    Grab = 621,
    // ---- Component (R6 WON round 38: `compobj`; the receiver the op's `b`)
    /// a component's member, virtual method or service (`a` an `EeWonComp`; `b` the receiver, `c`, `d` its
    /// arguments).
    Comp = 622,
    // ---- the constructors' statements (R6 WONLobby round 30: `guictor`; the receiver the component constructed)
    /// `mTextColor = 0x8000000e` (the text area, input box and list area).
    CtorTextColor = 700,
    /// the class's named font: the text area's `SetFont(GetNamedFont("TextArea"))`, the input box's
    /// `mFont = GetNamedFont("InputBox")`, the label's `mWrappedText->SetFont(GetNamedFont("Label"))`, the list
    /// area's `mFont = GetNamedFont("ListArea")`.
    CtorFontNamed,
    /// `mLinkColor = 0x0000ff`.
    CtorLinkColor,
    /// `SetLinkFont(GetNamedFont("TextAreaLink"))`.
    CtorLinkFontNamed,
    /// `mLinkFont.get() == GetRoot()->GetWindowManager()->GetDefaultFont()` (0 or 1).
    CtorLinkFontIsDefault,
    /// `SetLinkFont(GetFont(the font's descriptor underlined))`.
    CtorLinkFontUnderline,
    /// `SetComponentFlags(a, true)`.
    CtorSetFlags,
    /// `SetPads(a, a, a, a)`.
    CtorPads,
    /// `Reset(false)`.
    CtorReset,
    /// `mDisabledTextColor = (int)0x80000006`.
    CtorDisabledTextColor,
    /// `mDisabledBackground.SetColor((int)0x80000001)`.
    CtorDisabledBackground,
    /// `mUseDisabledColors = true`.
    CtorUseDisabledColors,
    /// `mInputFilter = NULL`.
    CtorNoFilter,
    /// `mWrappedText = new WrappedText`.
    CtorWrapNew,
    /// `mBackground.SetColor(-1)`.
    CtorBackgroundNone,
    /// `mViewport = new ScrollAreaViewport(this)`.
    CtorViewportNew,
    /// `AddChild(mViewport.get())`.
    CtorAddViewport,
    /// `mSortFunc = NULL`.
    CtorNoSortFunc,
    /// `SetNumColumns(a)` (the multi-column list).
    CtorMultiColumns,
    /// `SetMultiListArea((MultiListArea*)a)` (the header).
    CtorHeaderArea,
    /// the popup menu's `SetFont(GetNamedFont("Menu"))`.
    CtorMenuFont,
    /// `SetListFlags(0x806, true)`.
    CtorMenuListFlags,
    /// `SetBackground(WONShellNew(EeWonShellKind::MsPopup))` (no step since R6 WON GUI round 49: PopupMenu's C++ constructor's).
    CtorMenuBackground,
    /// `mTextColor = 0x8000000c`.
    CtorMenuTextColor,
    /// `SetBorderPadding(4, 4, 4, 4)`.
    CtorMenuBorderPadding,
    // the text area's segments (guictor.rs)
    /// `new TextSegment`.
    SegNew,
    /// `Seg(a)->mText.mData = ((const GUIString*)b)->mData`.
    SegSetText,
    /// `Seg(a)->mColor = b`.
    SegSetColor,
    /// `Seg(a)->mFont = (Font*)b`.
    SegSetFont,
    /// `Seg(a)->mLineBreak = b != 0`.
    SegSetLineBreak,
    /// `AddSegment(Seg(a))`.
    AddSegmentOf,
    /// `NewGUIStringData(Clipboard::Get())`: the clipboard's text, a new text (no reference; guisplit.rs's
    /// ClipboardTake in the game: the original's local GUIString, R6 WON GUI round 39).
    ClipboardText = 800,
    /// `Clipboard::Set(*(const GUIString*)a)` (guisplit.rs's ClipboardSet).
    ClipboardSetText,
    /// `(a == 0 ? mText : mRealText) = *(const GUIString*)b` (guisplit.rs's TextStore).
    TextStoreText,
    /// `Seg(a)->mFont->GetStringWidth(Seg(a)->mText)`.
    SegFontStringWidth,
    /// `Seg(a)->mFont->GetHeight()`.
    SegFontHeight,
    /// `Seg(a)->mFont->GetAscent()`.
    SegFontAscent,
    /// the draw operation `b` on the Graphics `a` with the segment `c`'s font and text in the slots.
    TextDrawSeg,
    /// `mInputFilter != NULL` (0 or 1; the game: the Rust box's numeric flag).
    InputHasFilter = 820,
    /// `mInputFilter(this, *(GUIString*)a)` (0 or 1; guisplit.rs's Filter, the text Rust's; the game: NumericFilter).
    InputFilterText,
    /// `IsDisabled()` (0 or 1).
    InputDisabled,
    /// `mUseDisabledColors` (0 or 1).
    InputUseDisabledColors,
    /// `mIcon.get() != NULL` (0 or 1).
    InputHasIcon,
    /// `HasFocus()` (0 or 1).
    InputHasFocus,
    /// `(int)mTextColor`.
    InputTextColor,
    /// `mDisabledTextColor`.
    InputDisabledTextColor,
    /// `mIcon->GetHeight()`.
    InputIconHeight,
    /// `*(EeWonSelColor*)a = WONDrawSelOf(mSelColor)`.
    InputSelColor,
    /// the draw operation `b` on the Graphics `a` with the icon, the font and the text in the slots.
    InputDrawSlots,
    /// `mBackground.Paint(g, 0, 0, o.c, o.d, o.e, 0)` (`a` the Graphics, `b` the draw operation).
    InputPaintBack,
    /// `mDisabledBackground.Paint(g, 0, 0, o.c, o.d, o.e, 0)`.
    InputPaintDisabledBack,
    /// the draw operation `b` on the Graphics `a` with the wrapped text in the slots (the label).
    LabelDrawWrapped = 840,
    /// `new Component` (unheld).
    NewComponent = 850,
    /// `((Container*)a)->Fn2F6140(b, 3, a, 0, 0, 0, 0, 0)` (the splitter's drag handle laid over its container).
    ChildLayoutDrag,
    /// `((Container*)a)->AddChildEx(b, 0)`.
    ChildAddEx,
    /// `Comp(a)->mParent`.
    ParentOf,
    /// `dynamic_cast<MultiListHeader*>((Container*)a)`.
    AsHeader,
    /// `((MultiListHeader*)a)->DrawSortArrow()` (0 or 1).
    HeaderDrawsArrow,
    /// `((MultiListHeader*)a)->GetSortType(((MultiListHeader*)a)->GetColumnIndex(Comp(b)))`.
    HeaderSortTypeOf,
    /// `mItemToolTip.get() != NULL` (0 or 1).
    TipExists = 860,
    /// `mItemToolTip->EndTip()`.
    TipEndCall,
    /// `new ScrollAreaViewport(this)` (unheld).
    NewViewport,
    /// `GetViewport()->AddChild((ScrollAreaViewport*)a)`.
    ViewportAddChild,
    /// `new TreeItem` (unheld).
    NewTreeItemRaw,
    // the window's (winobj.rs ee_won_win_get_font, ee_won_win_create)
    // (900..908, the input events' fields, went: the events carry winobj.rs's record, R6 WON GUI round 37)
    /// `sHostFont = PlatformGetFont(*(const FontDescriptor*)a)` (the original's local SmartPtr).
    WinPlatformFont = 909,
    /// `sHostFont.get()`.
    WinHostFont,
    /// `((Font*)a)->AddRef()`.
    WinFontHold,
    /// `sHostFont = SmartPtr<Font>()` (the local's end).
    WinHostFontClear,
    /// `mIcon.get() != NULL` (0 or 1).
    WinHasIcon,
    /// `mIcon = mManager->mDefaultWindowIcon.get()`.
    WinIconDefault,
    // the window manager's (guisplit.rs wm_op)
    // (930..933, the mouse event's point, went with the events' fields: WmInputRec)
    /// `((Font*)a)->AddRef()`.
    WmFontHold = 934,
    /// `((Font*)a)->Release()`.
    WmFontRelease,
    /// `((RawImage*)a)->AddRef()`.
    WmRawHold,
    /// `((RawImage*)a)->Release()`.
    WmRawRelease,
    /// `((Image*)a)->AddRef()`.
    WmImageHold,
    /// `((Image*)a)->Release()`.
    WmImageRelease,
    /// `sHostImage = mImageDecoder.Decode((DisplayContext*)a, the path b of c bytes)` (the original's local SmartPtr).
    WmDecodeKeep,
    /// `sHostImage.get()`.
    WmHostImage,
    /// `sHostImage = SmartPtr<NativeImage>()`.
    WmHostImageClear,
    /// `sHostRaw = mImageDecoder.DecodeRaw(the path a of b bytes)`.
    WmDecodeRawKeep,
    /// `sHostRaw.get()`.
    WmHostRaw,
    /// `sHostRaw = SmartPtr<RawImage>()`.
    WmHostRawClear,
    /// `mImageDecoder.GetImageAttributes(the path a of b bytes, sHostAttr)` (0 or 1).
    WmImageAttributes,
    /// `new Image(ee_won_image_new_delay(WONImageHost, a, b, sHostAttr.mWidth, sHostAttr.mHeight))` (unheld).
    WmNewDelayImage,
    // ---- the statements of the cases R6 WON round 33 composes in guisplit.rs (the LAN game reaches none of them;
    // won_guisplit33_test checks them against the original cases)
    /// TextArea: `mLinkParam = ((TextSegment*)a)->GetLinkParam()`.
    TextSetLinkParam = 2001,
    /// TextArea: `DeliverEvent(new TextLinkActivatedEvent(this, (TextSegment*)a), false)`.
    TextDeliverLinkEvent,
    /// ListArea: `GetRoot()` (the window).
    ListRoot,
    /// `((Window*)a)->GetMouseX()`.
    WinMouseX,
    /// `((Window*)a)->GetMouseY()`.
    WinMouseY,
    /// ListArea: `mParent`.
    ListParent,
    /// `((Container*)a)->RootToChild(((int*)b)[0], ((int*)b)[1])`.
    ParentRootToChild,
    /// ListArea: `Contains(a, b)` (0 or 1).
    ListContains,
    /// ListArea: `mItemToolTip = new ListAreaToolTip(this)`.
    TipNew,
    /// ListArea: `mItemToolTip->DoTip((ListItem*)a)`.
    TipDo,
    /// ListArea: `sHostParams = PopupParams((PopupMenu*)a, b, this, c, d)` (QueueSubMenu's local).
    ParamsMake,
    /// `sHostParams.mAvoidRect = WONRectangle(the EeWonRect4 at a)`.
    ParamsAvoid,
    /// ListArea: `GetRoot()->QueueEvent(new DoPopupEvent(sHostParams))`.
    QueueDoPopup,
    /// ListArea: `LocalToRoot(((int*)a)[0], ((int*)a)[1])`.
    ListLocalToRoot,
    /// `((Window*)a)->QueueEvent(new MouseEvent(InputEvent_MouseUp, b, c, ((Window*)a)->GetKeyMod(), d))`.
    WinQueueMouseUp,
    /// `CreateNativeWindow()` (DoPopup's popup window, unheld).
    WmNativeWindowNew,
    /// `((Window*)a)->SetOneComponentWindow(true)`.
    WinSetOneComponent,
    /// `((Window*)a)->SetStyle(b)`.
    WinSetStyle,
    /// `((Window*)a)->SetParent((Window*)b)`.
    WinSetParent,
    /// `((Window*)a)->Create(*(const WONRectangle*)b)`.
    WinCreate,
    /// `sHostFont = GetDefaultWindow()->GetFont(FontDescriptor("Tahoma", 0, 8))` (the local SmartPtr).
    WmFontKeep,
    /// `sHostFont.get()`.
    WmHostFont,
    /// `sHostFont = SmartPtr<Font>()`.
    WmHostFontClear,
    /// `GetScreenResolutionHook(*(int*)a, *(int*)b)`.
    WmScreenResGet,
    /// `SetScreenResolutionHook(a, b)` (0 or 1).
    WmScreenResSet,
    // ---- R6 WON GUI round 36, the hosts' share (values 3400..3599)
    /// `t->AddSegment(((const GUIString*)a)->substr(b, c), d != 0)` (AddFormatedText's line, guitext.rs).
    TextAddPart = 3400,
    // ---- R6 WON GUI round 37, the host side's share (values 3800..3999)
    /// `&((WindowEventBase*)a)->mRec`: an event's record (wmobj.rs `EeWonWmEventRec`: the input record, winobj.rs
    /// `EeWonWinEvent`, first), which guisplit.rs reads and sets for the manager's `WmEvent` type, window, mouse,
    /// size, button and key cases and runs an input event's handler from.
    WmInputRec = 3800,
    // ---- R6 WON GUI round 35, the configs' and containers' share (values 3200..3399)
    /// TabCtrl's constructor: `new Container` (unheld, as a `Component*`).
    TabNewContainer = 3200,
    /// TabCtrl's constructor: `new TabBar((EeWonTabCtrl*)a)` (unheld, as a `Component*`).
    TabNewBar,
    /// `static_cast<TabBar*>((Component*)a)->mBar`.
    TabBarOf,
    /// TabCtrl's constructor: `mContainerLayout = new LayoutPoint` (the member holds it), as a `Component*`.
    TabNewPoint,
}

/// A wrapped text's method (`WbText`; `b` the text).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonWbText {
    /// `new WrappedText`, answered with one reference (the Rust's).
    New = 1,
    /// `AddRef()` (a `SmartPtr` the Rust holds).
    Hold,
    /// `Release()`.
    Release,
    /// `SetText(*(const GUIString*)c)`.
    SetText,
    /// `SetMaxWidth(c)`.
    SetMaxWidth,
    /// `SetWrap(c != 0)`.
    SetWrap,
    /// `SetCentered(c != 0)`.
    SetCentered,
    /// `SetFont((Font*)c)`.
    SetFont,
    /// `GetWidth()`.
    Width,
    /// `GetHeight()`.
    Height,
    /// `mFont.get()` (a pure read; not `Font`, which a driver renames with a macro).
    GetFont,
    /// `&GetText()` (a `const GUIString*`).
    Text,
}

impl EeWonWbText {
    pub(crate) fn from_u32(v: u32) -> Option<Self> {
        Some(match v {
            1 => Self::New,
            2 => Self::Hold,
            3 => Self::Release,
            4 => Self::SetText,
            5 => Self::SetMaxWidth,
            6 => Self::SetWrap,
            7 => Self::SetCentered,
            8 => Self::SetFont,
            9 => Self::Width,
            10 => Self::Height,
            11 => Self::GetFont,
            12 => Self::Text,
            _ => return None,
        })
    }
}

/// An image's method (`WbImage`; `b` the image).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonWbImage {
    /// `AddRef()`.
    Hold = 1,
    /// `Release()`.
    Release,
    /// `mWidth`.
    Width,
    /// `mHeight`.
    Height,
    /// `Duplicate()`, answered with the returned `SmartPtr`'s reference.
    Duplicate,
}

/// A font's (`WbFont`; `b` the font).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonWbFont {
    /// `WindowManager::GetDefaultWindowManager()->GetDefaultFont()` (raw).
    Default = 1,
    /// `AddRef()`.
    Hold,
    /// `Release()`.
    Release,
}

/// The button's and component's methods a skin button calls (`SkinBtn`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonSkinBtn {
    /// `IsDisabled()` (0 or 1).
    IsDisabled = 1,
    /// `HasFocus()` (0 or 1).
    HasFocus,
    /// `mParent` (a `Container*`; a pure read).
    Parent,
    /// `((Container*)b)->HasUsedDialogKeys()` (0 or 1).
    UsedDialogKeys,
    /// `IsPressed()` (0 or 1).
    IsPressed,
    /// `IsChecked()` (0 or 1).
    IsChecked,
    /// `SetComponentFlags(ComponentFlag_GrabBG, true)`.
    SetGrabBG,
    /// `SetComponentFlags(ComponentFlag_WantFocus, b != 0)`.
    SetWantFocus,
    /// `SetButtonFlags(b, c != 0)`.
    SetButtonFlags,
    /// `GetButtonFlags()`.
    ButtonFlags,
    /// `IsDefaultButton()` (0 or 1).
    IsDefaultButton,
    /// `((Component*)b)->ComponentFlagSet(c)` (0 or 1).
    FlagSet,
    /// `SetComponentFlags(b, true)`.
    SetFlag,
}

/// The virtuals a container calls on its children, on its parent, on itself and as `Component::X` (`CtBase`,
/// `CtChild`, `CtParentCall`, `CtVirt`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonCtVirt {
    NeedsPaint = 1,
    /// `PrePaint(*(Graphics*)arg)`.
    PrePaint,
    /// `Paint(*(Graphics*)arg)`.
    Paint,
    /// `EnableControlsById(*(const ControlIdSet*)arg1, arg2 != 0)`.
    EnableControlsById,
    NotifyRootVisibility,
    HitTest,
    MouseEnter,
    MouseExit,
    MouseMove,
    MouseDrag,
    MouseWheel,
    MouseHover,
    /// `HandleBroadcastEvent((ComponentEvent*)arg)`.
    HandleBroadcastEvent,
    AddedToParent,
    Invalidate,
    MarkInvalid,
    ClearGrabBG,
    TabFocus,
    KeyDown,
    KeyChar,
    KeyUp,
    CanClose,
    GotFocus,
    LostFocus,
    TimerEvent,
    /// `RequestTimer(arg != 0)` (not virtual).
    RequestTimer,
    /// `RequestFocus()` (not virtual).
    RequestFocus,
    /// `Virtual08()` (SizeChanged).
    SizeChanged,
    SetFocusChild,
    AddTimerChild,
    ChildInvalidated,
    /// `SetCursor((Cursor*)arg)`.
    SetCursor,
    FindChildAt,
    RemoveChild,
    /// `SetComponentFlags(ComponentFlag_HasFocus, true)` (not virtual).
    SetHasFocus,
}

/// The events a component object fires (`FireEvent`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonGuiEvent {
    /// `ComponentEvent_InputReturn`.
    InputReturn = 1,
    /// `ComponentEvent_InputTextChanged`.
    InputTextChanged = 2,
    /// `ComponentEvent_ListSelChanged`.
    ListSelChanged = 3,
    /// `ComponentEvent_Scroll`.
    Scroll = 4,
    /// `ComponentEvent_TabCtrlTabSelected`.
    TabCtrlTabSelected = 5,
    /// `ComponentEvent_ButtonPressed`.
    ButtonPressed = 6,
}

impl EeWonGuiEvent {
    pub fn from_u32(v: u32) -> Option<Self> {
        Some(match v {
            1 => Self::InputReturn,
            2 => Self::InputTextChanged,
            3 => Self::ListSelChanged,
            4 => Self::Scroll,
            5 => Self::TabCtrlTabSelected,
            6 => Self::ButtonPressed,
            _ => return None,
        })
    }
}

/// The `WindowEventType` a `FireEvent` op delivers (`ee/wonapi/WONEventTypes.h`): the host fires exactly this, so
/// no event code needs a case of its own in the C++ (round 23's lists fired every event but InputReturn as
/// InputTextChanged through such a switch). The goldens trace the type listeners receive through this function and
/// compare it with the original's enum.
pub fn ee_won_gui_event_type(event: EeWonGuiEvent) -> i32 {
    match event {
        EeWonGuiEvent::Scroll => 16,
        EeWonGuiEvent::InputReturn => 20,
        EeWonGuiEvent::InputTextChanged => 21,
        EeWonGuiEvent::ListSelChanged => 22,
        EeWonGuiEvent::TabCtrlTabSelected => 29,
        EeWonGuiEvent::ButtonPressed => 15,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_host_ops_cursor_is_the_standard_cursor_cursorof_named() {
        use super::{ee_won_gui_cursor, standard_cursor_kind, EeWonGuiCursor as C};
        // GuiHost.cpp's CursorOf: Hand, IBeam, NorthSouthEastWest, EastWest, NorthSouth by name (the SDK's
        // StandardCursor values 1, 2, 5, 3, 4), NULL otherwise
        assert_eq!(standard_cursor_kind(C::Hand as isize), Some(1));
        assert_eq!(standard_cursor_kind(C::IBeam as isize), Some(2));
        assert_eq!(standard_cursor_kind(C::NorthSouthEastWest as isize), Some(5));
        assert_eq!(standard_cursor_kind(C::EastWest as isize), Some(3));
        assert_eq!(standard_cursor_kind(C::NorthSouth as isize), Some(4));
        for other in [C::None as isize, -1, 6, 99] {
            assert_eq!(standard_cursor_kind(other), None);
            assert_eq!(ee_won_gui_cursor(other), 0);
        }
    }

    use super::*;

    #[test]
    fn event_types_are_the_original_enum() {
        // WindowEventType: 14 input events after None, then ButtonPressed (15), Scroll, TextLinkActivated,
        // HyperLinkActivated, HyperLinkOver, InputReturn (20), InputTextChanged, ListSelChanged
        assert_eq!(ee_won_gui_event_type(EeWonGuiEvent::Scroll), 16);
        assert_eq!(ee_won_gui_event_type(EeWonGuiEvent::InputReturn), 20);
        assert_eq!(ee_won_gui_event_type(EeWonGuiEvent::InputTextChanged), 21);
        assert_eq!(ee_won_gui_event_type(EeWonGuiEvent::ListSelChanged), 22);
        assert_eq!(ee_won_gui_event_type(EeWonGuiEvent::ButtonPressed), 15);
    }
}
